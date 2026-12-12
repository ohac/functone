use functone_core::{FrameCount, PcmFormat, Sample, SampleRate, encode_wav, inspect_wav};
use functone_dsp::{SineSpec, sine};
use functone_project::reader::{EarlyProjectSummary, inspect_early_project};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process,
};

mod preset_catalog;
mod project_render;
mod sequence_render;

const DEFAULT_PROJECT: &str = "functone.json";
const DEFAULT_GRAPH: &str = "main";
const DEFAULT_OUTPUT_ID: &str = "audio";
const DEFAULT_WAV: &str = "functone.wav";

fn fail(message: impl ToString) -> String {
    message.to_string()
}

fn json_string(value: &str) -> String {
    let mut out = String::from("\"");
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            ch if ch < ' ' => out.push_str(&format!("\\u{:04x}", ch as u32)),
            ch => out.push(ch),
        }
    }
    out.push('"');
    out
}

fn diagnostic_json(message: &str) {
    if let Some(detail) = message.strip_prefix("Resource limit exceeded: ") {
        let resource = detail
            .split_whitespace()
            .next()
            .unwrap_or("resource")
            .trim_end_matches(':');
        if let Some((used, limit)) = detail
            .split_once("requires ")
            .and_then(|(_, rest)| rest.split_once(" (limit "))
        {
            let used = used.split_whitespace().next().unwrap_or(used);
            let used = used
                .parse::<u64>()
                .map_or_else(|_| "null".to_owned(), |number| number.to_string());
            let limit = limit.split(')').next().unwrap_or(limit);
            println!(
                "{{\"schema_version\":1,\"valid\":false,\"diagnostics\":[{{\"code\":\"resource_limit_exceeded\",\"severity\":\"error\",\"resource\":{},\"used\":{},\"limit\":{},\"message\":{}}}]}}",
                json_string(resource),
                used,
                limit,
                json_string(message)
            );
            return;
        }
    }
    println!(
        "{{\"schema_version\":1,\"valid\":false,\"diagnostics\":[{{\"code\":\"preflight_failed\",\"severity\":\"error\",\"message\":{}}}]}}",
        json_string(message)
    );
}

fn info(path: &Path, json: bool) -> Result<(), String> {
    let bytes = fs::read(path).map_err(|e| format!("cannot read WAV `{}`: {e}", path.display()))?;
    let info =
        inspect_wav(&bytes).map_err(|e| format!("invalid WAV `{}`: {e:?}", path.display()))?;
    if json {
        println!(
            "{{\"sample_rate\":{},\"channels\":{},\"frames\":{},\"pcm_bits\":{}}}",
            info.sample_rate.get(),
            info.channels,
            info.frames,
            info.format.bits_per_sample()
        );
    } else {
        println!(
            "sample rate: {} Hz\nchannels: {}\nframes: {}\nformat: PCM{}",
            info.sample_rate.get(),
            info.channels,
            info.frames,
            info.format.bits_per_sample()
        );
    }
    Ok(())
}

fn info_command(args: &[String]) -> Result<(), String> {
    let mut file = None;
    let mut json = false;
    for arg in args.iter().skip(1) {
        if arg == "--json" {
            json = true;
        } else if arg == "--help" || arg == "-h" {
            print_help("info");
            return Ok(());
        } else if arg.starts_with('-') {
            return Err(format!("unknown info option: {arg}"));
        } else if file.replace(PathBuf::from(arg)).is_some() {
            return Err("info accepts one WAV path".into());
        }
    }
    info(
        file.as_deref().unwrap_or_else(|| Path::new(DEFAULT_WAV)),
        json,
    )
}

fn sine_command(args: &[String]) -> Result<(), String> {
    let (frequency, amplitude, frames, rate, output) = if args.len() == 6
        && !args[1].starts_with("--")
    {
        (
            args[1].parse::<f64>().map_err(fail)?,
            Sample::from_f64(args[2].parse::<f64>().map_err(fail)?).ok_or("invalid amplitude")?,
            args[3].parse::<u64>().map_err(fail)?,
            args[4].parse::<u32>().map_err(fail)?,
            args[5].clone(),
        )
    } else {
        let (mut freq, mut amp, mut raw, mut count, mut sr, mut out) =
            (None, None, None, None, None, None);
        let mut i = 1;
        while i < args.len() {
            let key = args[i].as_str();
            if key == "--help" || key == "-h" {
                print_help("sine");
                return Ok(());
            }
            let value = args
                .get(i + 1)
                .ok_or_else(|| format!("missing value for {key}"))?;
            match key {
                "--frequency" => freq = Some(value.parse::<f64>().map_err(fail)?),
                "--amplitude" => amp = Some(value.parse::<f64>().map_err(fail)?),
                "--amplitude-raw" => raw = Some(value.parse::<i32>().map_err(fail)?),
                "--frames" => count = Some(value.parse::<u64>().map_err(fail)?),
                "--sample-rate" => sr = Some(value.parse::<u32>().map_err(fail)?),
                "--output" => out = Some(value.clone()),
                _ => return Err(format!("unknown option: {key}")),
            }
            i += 2;
        }
        if amp.is_some() && raw.is_some() {
            return Err("--amplitude and --amplitude-raw are mutually exclusive".into());
        }
        let amplitude = if let Some(v) = raw {
            Sample::from_raw(v)
        } else {
            let v = amp.ok_or("missing --amplitude or --amplitude-raw")?;
            if !v.is_finite() || !(-8.0..8.0).contains(&v) {
                return Err("amplitude must be finite and in [-8, 8)".into());
            }
            Sample::from_f64(v).ok_or("invalid amplitude")?
        };
        (
            freq.ok_or("missing --frequency")?,
            amplitude,
            count.ok_or("missing --frames")?,
            sr.ok_or("missing --sample-rate")?,
            out.ok_or("missing --output")?,
        )
    };
    if !frequency.is_finite() {
        return Err("frequency must be finite".into());
    }
    let rate = SampleRate::new(rate).ok_or("sample rate must be positive")?;
    let audio = sine(SineSpec {
        frequency_hz: frequency,
        amplitude,
        frames: FrameCount::new(frames),
        sample_rate: rate,
        phase_cycles: 0.0,
    })
    .map_err(|e| format!("{e:?}"))?;
    let wav = encode_wav(&audio, rate, PcmFormat::Pcm24).map_err(|e| format!("{e:?}"))?;
    fs::write(output, wav).map_err(fail)
}

fn project_command(args: &[String], alias: Option<&str>) -> Result<(), String> {
    let command = alias.or_else(|| args.get(1).map(String::as_str));
    match command {
        Some("render") => project_render_command(args, alias.is_some()),
        Some("info") => project_info_command(args, alias.is_some()),
        Some("validate") => project_validate_command(args, alias.is_some()),
        Some("--help" | "-h") => {
            print_help("project");
            Ok(())
        }
        _ => Err("unknown project command; use `functone project --help`".into()),
    }
}

fn command_arguments(args: &[String], alias: bool) -> &[String] {
    if alias { &args[1..] } else { &args[2..] }
}

fn project_render_command(args: &[String], alias: bool) -> Result<(), String> {
    let rest = command_arguments(args, alias);
    if rest.iter().any(|a| a == "--help" || a == "-h") {
        print_help("project render");
        return Ok(());
    }
    let (input, graph, output_id, wav) = parse_project_options(rest)?;
    let wav = wav.unwrap_or_else(|| input.with_extension("wav"));
    reject_same_file(&input, &wav)?;
    let bytes =
        fs::read(&input).map_err(|e| format!("cannot read Project `{}`: {e}", input.display()))?;
    if let Err(error) = validate_selected_project(&bytes, &graph, &output_id) {
        return Err(with_available_ids(&bytes, &graph, &output_id, error));
    }
    project_render::render_file(
        input.to_string_lossy().as_ref(),
        &graph,
        &output_id,
        wav.to_string_lossy().as_ref(),
    )
}

fn project_info_command(args: &[String], alias: bool) -> Result<(), String> {
    let rest = command_arguments(args, alias);
    if rest.iter().any(|a| a == "--help" || a == "-h") {
        print_help("project info");
        return Ok(());
    }
    let (input, graph, output, json) = parse_info_validate_options(rest)?;
    let bytes = match fs::read(&input) {
        Ok(value) => value,
        Err(error) => {
            let message = format!("cannot read Project `{}`: {error}", input.display());
            if json {
                diagnostic_json(&message);
            }
            return Err(message);
        }
    };
    let summary = match inspect_early_project(&bytes, functone_project::JsonLimits::default()) {
        Ok(value) => value,
        Err(error) => {
            let message = format!("cannot inspect Project: {error}");
            if json {
                diagnostic_json(&message);
            }
            return Err(message);
        }
    };
    let selected = if graph.is_some() || output.is_some() {
        let graph = graph.as_deref().unwrap_or(DEFAULT_GRAPH);
        let output = output.as_deref().unwrap_or(DEFAULT_OUTPUT_ID);
        match validate_selected_project(&bytes, graph, output) {
            Ok(plan) => Some(plan),
            Err(error) => {
                let message = with_available_ids(&bytes, graph, output, error);
                if json {
                    diagnostic_json(&message);
                }
                return Err(message);
            }
        }
    } else {
        None
    };
    if json {
        print_project_info_json(&summary, selected.as_ref());
    } else {
        print_project_info(&summary, selected.as_ref());
    }
    Ok(())
}

fn project_validate_command(args: &[String], alias: bool) -> Result<(), String> {
    let rest = command_arguments(args, alias);
    if rest.iter().any(|a| a == "--help" || a == "-h") {
        print_help("project validate");
        return Ok(());
    }
    let (input, graph, output, json) = parse_info_validate_options(rest)?;
    let bytes = match fs::read(&input) {
        Ok(value) => value,
        Err(error) => {
            let message = format!("cannot read Project `{}`: {error}", input.display());
            if json {
                diagnostic_json(&message);
            }
            return Err(message);
        }
    };
    let graph = graph.unwrap_or_else(|| DEFAULT_GRAPH.to_owned());
    let output = output.unwrap_or_else(|| DEFAULT_OUTPUT_ID.to_owned());
    match validate_selected_project(&bytes, &graph, &output) {
        Ok(plan) => {
            if json {
                print_validation_json(&plan);
            } else {
                println!(
                    "Project is renderable by the current Early CLI subset. No audio was rendered."
                );
                print_preflight(&plan);
            }
            Ok(())
        }
        Err(error) => {
            let error = with_available_ids(&bytes, &graph, &output, error);
            if json {
                diagnostic_json(&error);
            }
            Err(error)
        }
    }
}

fn has_sequence_renderer(bytes: &[u8]) -> bool {
    inspect_early_project(bytes, functone_project::JsonLimits::default())
        .is_ok_and(|summary| summary.sequence_renderer_count > 0)
}

fn validate_selected_project(
    bytes: &[u8],
    graph: &str,
    output: &str,
) -> Result<sequence_render::PreflightSummary, String> {
    if has_sequence_renderer(bytes) {
        match sequence_render::validate_project(bytes, graph, output) {
            Ok(plan) => Ok(plan),
            Err(sequence_error) if sequence_error.starts_with("Resource limit exceeded:") => {
                Err(sequence_error)
            }
            Err(sequence_error) => project_render::validate_project(bytes, graph, output)
                .map_err(|graph_error| format!("{sequence_error}; Graph preflight: {graph_error}")),
        }
    } else {
        project_render::validate_project(bytes, graph, output)
    }
}

fn parse_project_options(
    rest: &[String],
) -> Result<(PathBuf, String, String, Option<PathBuf>), String> {
    let mut input = None;
    let mut graph = None;
    let mut output_id = None;
    let mut wav = None;
    let mut i = 0;
    while i < rest.len() {
        match rest[i].as_str() {
            "--graph" | "--output" | "-o" | "--output-file" => {
                let key = rest[i].as_str();
                let value = rest
                    .get(i + 1)
                    .ok_or_else(|| format!("missing value for {key}"))?;
                match key {
                    "--graph" => graph = Some(value.clone()),
                    "--output" => output_id = Some(value.clone()),
                    _ => wav = Some(PathBuf::from(value)),
                }
                i += 2;
            }
            option if option.starts_with('-') => {
                return Err(format!("unknown project render option: {option}"));
            }
            path => {
                if input.replace(PathBuf::from(path)).is_some() {
                    return Err("project render accepts one Project path".into());
                }
                i += 1;
            }
        }
    }
    Ok((
        input.unwrap_or_else(|| PathBuf::from(DEFAULT_PROJECT)),
        graph.unwrap_or_else(|| DEFAULT_GRAPH.to_owned()),
        output_id.unwrap_or_else(|| DEFAULT_OUTPUT_ID.to_owned()),
        wav,
    ))
}

fn parse_info_validate_options(
    rest: &[String],
) -> Result<(PathBuf, Option<String>, Option<String>, bool), String> {
    let mut input = None;
    let mut graph = None;
    let mut output = None;
    let mut json = false;
    let mut i = 0;
    while i < rest.len() {
        match rest[i].as_str() {
            "--json" => {
                json = true;
                i += 1;
            }
            "--graph" | "--output" => {
                let key = rest[i].as_str();
                let value = rest
                    .get(i + 1)
                    .ok_or_else(|| format!("missing value for {key}"))?
                    .clone();
                if key == "--graph" {
                    graph = Some(value);
                } else {
                    output = Some(value);
                }
                i += 2;
            }
            option if option.starts_with('-') => {
                return Err(format!("unknown project option: {option}"));
            }
            path => {
                if input.replace(PathBuf::from(path)).is_some() {
                    return Err("project command accepts one Project path".into());
                }
                i += 1;
            }
        }
    }
    Ok((
        input.unwrap_or_else(|| PathBuf::from(DEFAULT_PROJECT)),
        graph,
        output,
        json,
    ))
}

fn reject_same_file(input: &Path, output: &Path) -> Result<(), String> {
    let same = input == output
        || match (fs::canonicalize(input), fs::canonicalize(output)) {
            (Ok(left), Ok(right)) => left == right,
            (Ok(left), Err(_)) => {
                output.file_name().and_then(|name| {
                    output
                        .parent()
                        .unwrap_or_else(|| Path::new("."))
                        .canonicalize()
                        .ok()
                        .map(|parent| parent.join(name))
                }) == Some(left)
            }
            _ => false,
        };
    if same {
        Err("input Project and output WAV must be different files".into())
    } else {
        Ok(())
    }
}

fn with_available_ids(bytes: &[u8], graph: &str, output: &str, message: String) -> String {
    if let Ok(summary) = inspect_early_project(bytes, functone_project::JsonLimits::default()) {
        let graph_ids = summary
            .graphs
            .iter()
            .map(|g| g.id.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        let selected_graph = summary.graphs.iter().find(|g| g.id == graph);
        if selected_graph.is_none() {
            return format!("{message}; available Graph IDs: [{}]", graph_ids);
        }
        let outputs = selected_graph.map(|g| &g.outputs);
        if !outputs.is_some_and(|ids| ids.iter().any(|id| id == output)) {
            return format!(
                "{message}; available Output IDs for Graph `{graph}`: [{}]",
                outputs.map_or_else(String::new, |ids| ids.join(", "))
            );
        }
    }
    message
}

fn print_project_info(
    summary: &EarlyProjectSummary,
    selected: Option<&sequence_render::PreflightSummary>,
) {
    println!("Project Format v{}", summary.format_version);
    if let Some(name) = &summary.metadata.name {
        println!("name: {name}");
    }
    if let Some(rate) = summary.sample_rate {
        println!("sample rate: {rate} Hz");
    }
    println!(
        "Graphs: {}",
        summary
            .graphs
            .iter()
            .map(|g| format!("{} [{}]", g.id, g.outputs.join(", ")))
            .collect::<Vec<_>>()
            .join("; ")
    );
    println!(
        "Sequences: {}; Instances: {}; authored Notes: {}; Tempo Maps: {}; Tunings: {}",
        summary.sequence_count,
        summary.sequence_instance_count,
        summary.authored_note_count,
        summary.tempo_map_count,
        summary.tuning_count
    );
    println!(
        "Sequence Renderers: {}; Voice Graphs: {}; Operations: [{}]; Presets: [{}]",
        summary.sequence_renderer_count,
        summary.voice_graph_count,
        summary.operations.join(", "),
        summary.preset_ids.join(", ")
    );
    if let Some(plan) = selected {
        print_preflight(plan);
    }
}

fn print_project_info_json(
    summary: &EarlyProjectSummary,
    selected: Option<&sequence_render::PreflightSummary>,
) {
    let graphs = summary
        .graphs
        .iter()
        .map(|g| {
            format!(
                "{{\"id\":{},\"outputs\":[{}]}}",
                json_string(&g.id),
                g.outputs
                    .iter()
                    .map(|o| json_string(o))
                    .collect::<Vec<_>>()
                    .join(",")
            )
        })
        .collect::<Vec<_>>()
        .join(",");
    let operations = summary
        .operations
        .iter()
        .map(|s| json_string(s))
        .collect::<Vec<_>>()
        .join(",");
    let presets = summary
        .preset_ids
        .iter()
        .map(|s| json_string(s))
        .collect::<Vec<_>>()
        .join(",");
    let name = summary
        .metadata
        .name
        .as_ref()
        .map(|s| json_string(s))
        .unwrap_or_else(|| "null".into());
    let sample_rate = summary
        .sample_rate
        .map_or_else(|| "null".into(), |n| n.to_string());
    print!(
        "{{\"schema_version\":1,\"format_version\":{},\"metadata\":{{\"name\":{name},\"description\":{}}},\"sample_rate\":{sample_rate},\"graphs\":[{graphs}],\"sequence_count\":{},\"sequence_instance_count\":{},\"authored_note_count\":{},\"tempo_map_count\":{},\"tuning_count\":{},\"sequence_renderer_count\":{},\"voice_graph_count\":{},\"operations\":[{operations}],\"preset_ids\":[{presets}],\"render_plan\":",
        summary.format_version,
        summary
            .metadata
            .description
            .as_ref()
            .map(|s| json_string(s))
            .unwrap_or_else(|| "null".into()),
        summary.sequence_count,
        summary.sequence_instance_count,
        summary.authored_note_count,
        summary.tempo_map_count,
        summary.tuning_count,
        summary.sequence_renderer_count,
        summary.voice_graph_count
    );
    match selected {
        Some(plan) => print!("{}", preflight_json(plan)),
        None => print!("null"),
    }
    println!("}}");
}

fn print_preflight(plan: &sequence_render::PreflightSummary) {
    println!(
        "Render plan estimate: Notes {}, max gate polyphony {}, output {} frames x {} channels, renderer output frames {}, Voice Graph node-frames {}, intermediate channel-frames {}, HarmonicStack partial-frames {}",
        opt_display(plan.expanded_notes),
        opt_display(plan.maximum_gate_polyphony),
        plan.output_frames
            .map_or_else(|| "unknown".into(), |n| n.to_string()),
        plan.output_channels
            .map_or_else(|| "unknown".into(), |n| n.to_string()),
        opt_display(plan.renderer_output_frames),
        opt_display(plan.voice_graph_node_frames),
        plan.intermediate_channel_frames
            .map_or_else(|| "unknown".into(), |n| n.to_string()),
        opt_display(plan.harmonic_stack_partial_frames)
    );
}

fn preflight_json(plan: &sequence_render::PreflightSummary) -> String {
    let mut resources = Vec::new();
    if let Some(used) = plan.expanded_notes {
        resources.push(resource_json(
            "expanded_notes",
            used,
            1024,
            "notes",
            "exact",
        ));
    }
    if let Some(used) = plan.maximum_gate_polyphony {
        resources.push(resource_json(
            "maximum_gate_polyphony",
            used,
            64,
            "voices",
            "exact",
        ));
    }
    if let Some(used) = plan.output_frames {
        resources.push(resource_json(
            "output_frames",
            used,
            8_000_000,
            "frames",
            "estimated",
        ));
    }
    if let Some(used) = plan.renderer_output_frames {
        resources.push(resource_json(
            "renderer_output_frames_sum",
            used,
            16_000_000,
            "frames",
            "exact",
        ));
    }
    if let Some(used) = plan.voice_graph_node_frames {
        resources.push(resource_json(
            "cumulative_voice_graph_node_frames",
            used,
            16_000_000,
            "node_frames",
            "exact",
        ));
    }
    if let Some(used) = plan.intermediate_channel_frames {
        resources.push(resource_json(
            "intermediate_channel_frames",
            used,
            16_000_000,
            "channel_frames",
            "estimated",
        ));
    }
    if let Some(used) = plan.harmonic_stack_partial_frames {
        resources.push(resource_json(
            "harmonic_stack_partial_frames",
            used,
            32_000_000,
            "partial_frames",
            "estimated",
        ));
    }
    format!(
        "{{\"sample_rate\":{},\"expanded_notes\":{},\"maximum_gate_polyphony\":{},\"renderer_count\":{},\"voice_graph_count\":{},\"output_frames\":{},\"output_channels\":{},\"renderer_output_frames_sum\":{},\"cumulative_voice_graph_node_frames\":{},\"intermediate_channel_frames\":{},\"harmonic_stack_partial_frames\":{},\"resources\":[{}],\"audio_rendered\":false,\"estimates\":[\"frame counts are logical/channel-frame counts, not bytes or RSS\"]}}",
        plan.sample_rate,
        opt_json(plan.expanded_notes),
        opt_json(plan.maximum_gate_polyphony),
        opt_json(plan.renderer_count),
        opt_json(plan.voice_graph_count),
        plan.output_frames
            .map_or_else(|| "null".into(), |v| v.to_string()),
        plan.output_channels
            .map_or_else(|| "null".into(), |v| v.to_string()),
        opt_json(plan.renderer_output_frames),
        opt_json(plan.voice_graph_node_frames),
        plan.intermediate_channel_frames
            .map_or_else(|| "null".into(), |v| v.to_string()),
        opt_json(plan.harmonic_stack_partial_frames),
        resources.join(",")
    )
}

fn opt_json(value: Option<u64>) -> String {
    value.map_or_else(|| "null".into(), |n| n.to_string())
}
fn opt_display(value: Option<u64>) -> String {
    value.map_or_else(|| "unknown".into(), |n| n.to_string())
}
fn resource_json(id: &str, used: u64, limit: u64, unit: &str, basis: &str) -> String {
    format!(
        "{{\"id\":{},\"used\":{},\"limit\":{},\"unit\":{},\"basis\":{},\"exceeded\":{}}}",
        json_string(id),
        used,
        limit,
        json_string(unit),
        json_string(basis),
        used > limit
    )
}

fn print_validation_json(plan: &sequence_render::PreflightSummary) {
    println!(
        "{{\"schema_version\":1,\"valid\":true,\"stage\":\"preflight\",\"diagnostics\":[],\"render_plan\":{}}}",
        preflight_json(plan)
    );
}

fn print_help(command: &str) {
    let text = match command {
        "project" => {
            "Project commands\nUsage: functone project <render|info|validate> [FILE] [OPTIONS]\nDefaults: FILE=./functone.json, Graph=main, Output=audio. `info` without selection reports whole-project structure.\nExamples: functone render; functone project info --json; functone validate --json"
        }
        "project render" => {
            "Render a selected Project Graph Output to PCM24 WAV.\nUsage: functone project render [FILE] [--graph ID] [--output ID] [-o WAV]\nDefaults: FILE=./functone.json, Graph=main, Output=audio, WAV=FILE with .wav extension (functone.wav when FILE is omitted). Sample rate comes from the Project.\nExample: functone render song.json -o song.wav"
        }
        "project info" => {
            "Inspect Project structure and, when selected, its preflight render plan.\nUsage: functone project info [FILE] [--graph ID] [--output ID] [--json]\nDefault FILE=./functone.json. Without Graph/Output selection, reports whole-project structure. `--json` emits machine-readable JSON."
        }
        "project validate" => {
            "Preflight-validate a selected Early CLI render without rendering audio.\nUsage: functone project validate [FILE] [--graph ID] [--output ID] [--json]\nDefaults: FILE=./functone.json, Graph=main, Output=audio. Successful preflight does not guarantee runtime DSP success."
        }
        "presets" => {
            "Inspect available presets.\nUsage: functone presets <list|info> [ID] [--json]"
        }
        "info" => {
            "Inspect WAV metadata.\nUsage: functone info [FILE] [--json]\nDefault FILE=./functone.wav."
        }
        "render" => {
            "Alias for `functone project render`. Defaults to ./functone.json, Graph main, Output audio, and the input filename with .wav extension."
        }
        "validate" => {
            "Alias for `functone project validate`. Defaults to ./functone.json, Graph main, Output audio."
        }
        "sine" => {
            "Render a standalone Sine to PCM24 WAV.\nUsage: functone sine HZ AMPLITUDE FRAMES RATE OUTPUT"
        }
        _ => {
            "Functone offline audio renderer\nUsage: functone <render|validate|project|info|presets|sine> [OPTIONS]\n\nDefaults: Project ./functone.json; Graph main; Output audio; WAV output uses the input filename with .wav extension; WAV info defaults to ./functone.wav.\nTry `functone render`, `functone project info --json`, or `functone validate --json`.\nRun `functone project --help` for Project commands."
        }
    };
    println!("{text}");
}

fn run() -> Result<(), String> {
    let args: Vec<String> = env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("--version" | "-V") => {
            println!("functone {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        Some("--help" | "-h") | None => {
            print_help("main");
            Ok(())
        }
        Some("info") => info_command(&args),
        Some("sine") => sine_command(&args),
        Some("presets") if args.iter().any(|a| a == "--help" || a == "-h") => {
            print_help("presets");
            Ok(())
        }
        Some("presets") => preset_catalog::run(&args),
        Some("project") => project_command(&args, None),
        Some("render") => project_command(&args, Some("render")),
        Some("validate") => project_command(&args, Some("validate")),
        Some(other) => Err(format!("unknown command `{other}`; run `functone --help`")),
    }
}

fn main() {
    if let Err(error) = run() {
        eprintln!("functone: {error}");
        process::exit(2);
    }
}
