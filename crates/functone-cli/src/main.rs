use functone_core::{
    FrameCount, PcmFormat, Sample, SampleRate, WavInfo, decode_wav, encode_wav, inspect_wav,
};
use functone_dsp::{SineSpec, sine};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process,
};

mod analyze;
mod capabilities;
mod formant_curve;
mod output;
mod play;
mod plugin;
mod plugin_data;
mod plugin_manager;
mod plugin_registry;
mod profile;
mod project_v3;
mod resource_limits;
mod stems;
mod stems_analysis;

use resource_limits::{ResourceLimits, ResourceProfile};

const DEFAULT_PROJECT: &str = "functone.json";
const DEFAULT_WAV: &str = "functone.wav";

fn limits_for_profile(profile: ResourceProfile) -> ResourceLimits {
    match profile {
        ResourceProfile::Standard => ResourceLimits::standard(),
        ResourceProfile::Large => ResourceLimits::large(),
        ResourceProfile::NativeAuthoring => ResourceLimits::native_authoring(),
        ResourceProfile::NativeLongform => ResourceLimits::native_longform(),
    }
}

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

pub(crate) fn main_json_string(value: &str) -> String {
    json_string(value)
}

fn lr_correlation_coefficient(audio: &functone_core::AudioBuffer) -> Option<f64> {
    if audio.channel_count() != 2 || audio.frame_count() < 2 {
        return None;
    }
    let left = audio.channel(0)?;
    let right = audio.channel(1)?;
    let scale = (1_u64 << 28) as f64;
    let count = audio.frame_count() as f64;
    let left_mean = left
        .iter()
        .map(|sample| sample.raw() as f64 / scale)
        .sum::<f64>()
        / count;
    let right_mean = right
        .iter()
        .map(|sample| sample.raw() as f64 / scale)
        .sum::<f64>()
        / count;
    let (mut covariance, mut left_variance, mut right_variance) = (0.0, 0.0, 0.0);
    for (left, right) in left.iter().zip(right) {
        let left_delta = left.raw() as f64 / scale - left_mean;
        let right_delta = right.raw() as f64 / scale - right_mean;
        covariance += left_delta * right_delta;
        left_variance += left_delta * left_delta;
        right_variance += right_delta * right_delta;
    }
    if left_variance == 0.0 || right_variance == 0.0 {
        return None;
    }
    let value = covariance / (left_variance.sqrt() * right_variance.sqrt());
    value.is_finite().then(|| value.clamp(-1.0, 1.0))
}

fn wav_stats_json(audio: &functone_core::AudioBuffer, info: WavInfo) -> String {
    let format = info.format;
    let denom = (1_u64 << 28) as f64;
    let mut channels = Vec::new();
    let mut full_scale = 0_u64;
    let mut zero_samples = 0_u64;
    let mut all_zero_frames = 0_u64;
    for frame in 0..audio.frame_count() {
        let mut all_zero = true;
        for channel in 0..audio.channel_count() {
            let raw = audio.channel(channel).expect("valid channel")[frame].raw();
            if raw != 0 {
                all_zero = false;
            }
        }
        if all_zero {
            all_zero_frames += 1;
        }
    }
    for channel in 0..audio.channel_count() {
        let samples = audio.channel(channel).expect("valid channel");
        let mut peak = 0_u64;
        let mut squares = 0.0_f64;
        for sample in samples {
            let raw = sample.raw();
            peak = peak.max(raw.unsigned_abs() as u64);
            squares += (raw as f64 / denom).powi(2);
            if raw == 0 {
                zero_samples += 1;
            }
            let encoded = match format {
                PcmFormat::Pcm16 => sample.to_pcm16() as i32,
                PcmFormat::Pcm24 => sample.to_pcm24(),
            };
            let minimum = -(1_i32 << (format.bits_per_sample() - 1));
            let maximum = (1_i32 << (format.bits_per_sample() - 1)) - 1;
            if encoded == minimum || encoded == maximum {
                full_scale += 1;
            }
        }
        let rms = if samples.is_empty() {
            0.0
        } else {
            (squares / samples.len() as f64).sqrt()
        };
        let peak_linear = peak as f64 / denom;
        channels.push((peak_linear, rms));
    }
    let peak_db = channels.iter().map(|v| v.0).fold(0.0_f64, f64::max);
    let rms_db = if audio.frame_count() == 0 {
        0.0
    } else {
        (channels.iter().map(|v| v.1 * v.1).sum::<f64>() / channels.len() as f64).sqrt()
    };
    let db = |v: f64| {
        if v == 0.0 {
            "null".to_owned()
        } else {
            format!("{:.8}", 20.0 * v.log10())
        }
    };
    let correlation = lr_correlation_coefficient(audio)
        .map_or_else(|| "null".to_owned(), |value| format!("{value:.8}"));
    let channels_json = channels.iter().enumerate().map(|(i, (peak, rms))| format!("{{\"channel\":{},\"sample_peak\":{peak:.8},\"rms\":{rms:.8},\"peak_dbfs\":{},\"rms_dbfs\":{}}}", i, db(*peak), db(*rms))).collect::<Vec<_>>().join(",");
    format!(
        "{{\"sample_rate\":{},\"channels\":{},\"frames\":{},\"duration_seconds\":{:.8},\"pcm_bits\":{},\"sample_peak_dbfs\":{},\"rms_dbfs\":{},\"full_scale_sample_count\":{},\"zero_sample_count\":{},\"all_channel_zero_frames\":{},\"lr_correlation_coefficient\":{},\"true_peak_measured\":false,\"channel_stats\":[{}]}}",
        info.sample_rate.get(),
        info.channels,
        info.frames,
        info.frames as f64 / f64::from(info.sample_rate.get()),
        info.format.bits_per_sample(),
        db(peak_db),
        db(rms_db),
        full_scale,
        zero_samples,
        all_zero_frames,
        correlation,
        channels_json
    )
}

fn wav_stats_human(audio: &functone_core::AudioBuffer, info: WavInfo) -> String {
    // The decoder input is the already-quantized WAV written by the exporter.
    let roundtrip = audio;
    let denom = (1_u64 << 28) as f64;
    let peak = (0..roundtrip.channel_count())
        .flat_map(|channel| roundtrip.channel(channel).expect("valid channel"))
        .map(|sample| sample.raw().unsigned_abs() as f64 / denom)
        .fold(0.0_f64, f64::max);
    let rms = if roundtrip.frame_count() == 0 || roundtrip.channel_count() == 0 {
        0.0
    } else {
        let squares = (0..roundtrip.channel_count())
            .flat_map(|channel| roundtrip.channel(channel).expect("valid channel"))
            .map(|sample| (sample.raw() as f64 / denom).powi(2))
            .sum::<f64>();
        (squares / (roundtrip.frame_count() * roundtrip.channel_count()) as f64).sqrt()
    };
    let peak_db = if peak == 0.0 {
        "null".into()
    } else {
        format!("{:.8}", 20.0 * peak.log10())
    };
    let rms_db = if rms == 0.0 {
        "null".into()
    } else {
        format!("{:.8}", 20.0 * rms.log10())
    };
    let correlation = lr_correlation_coefficient(roundtrip)
        .map_or_else(|| "null".to_owned(), |v| format!("{v:.8}"));
    let mut full_scale = 0_u64;
    let mut zeros = 0_u64;
    let mut all_zero = 0_u64;
    for frame in 0..roundtrip.frame_count() {
        let mut frame_zero = true;
        for channel in 0..roundtrip.channel_count() {
            let sample = roundtrip.channel(channel).expect("valid channel")[frame];
            frame_zero &= sample.raw() == 0;
            zeros += u64::from(sample.raw() == 0);
            let encoded = match info.format {
                PcmFormat::Pcm16 => sample.to_pcm16() as i32,
                PcmFormat::Pcm24 => sample.to_pcm24(),
            };
            let min = -(1_i32 << (info.format.bits_per_sample() - 1));
            let max = (1_i32 << (info.format.bits_per_sample() - 1)) - 1;
            full_scale += u64::from(encoded == min || encoded == max);
        }
        all_zero += u64::from(frame_zero);
    }
    format!(
        "sample peak: {peak:.8} ({peak_db} dBFS)\nRMS: {rms:.8} ({rms_db} dBFS)\nfull-scale samples: {full_scale}\nzero samples: {zeros}\nall-channel zero frames: {all_zero}\nL/R correlation coefficient: {correlation}\nTrue Peak: not measured"
    )
}

pub(crate) fn stats_for_wav_bytes(
    bytes: &[u8],
    path: &Path,
) -> Result<(functone_core::AudioBuffer, WavInfo, String), String> {
    let (audio, sample_rate, format) =
        decode_wav(bytes).map_err(|e| format!("invalid WAV `{}`: {e:?}", path.display()))?;
    let info = WavInfo {
        sample_rate,
        channels: audio.channel_count(),
        frames: audio.frame_count(),
        format,
    };
    let json = wav_stats_json(&audio, info);
    Ok((audio, info, json))
}

fn info(path: &Path, json: bool, stats: bool) -> Result<(), String> {
    let bytes = fs::read(path).map_err(|e| format!("cannot read WAV `{}`: {e}", path.display()))?;
    if stats {
        let (audio, info, stats_json) = stats_for_wav_bytes(&bytes, path)?;
        if json {
            println!("{stats_json}");
        } else {
            println!("{}", wav_stats_human(&audio, info));
        }
    } else {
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
    }
    Ok(())
}

fn info_command(args: &[String]) -> Result<(), String> {
    let mut file = None;
    let mut json = false;
    let mut stats = false;
    for arg in args.iter().skip(1) {
        if arg == "--json" {
            json = true;
        } else if arg == "--stats" {
            stats = true;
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
        stats,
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
    match alias.or_else(|| args.get(1).map(String::as_str)) {
        Some("render") => project_render_command(args, alias.is_some()),
        Some("validate") => project_validate_command(args, alias.is_some()),
        Some("--help" | "-h") => { print_help("project"); Ok(()) }
        Some("info" | "inspect" | "references" | "edit" | "import-midi" | "export-midi" | "timeline") => Err("this Project command belongs to the retired Project v1 interface; use Project v3 render/validate or an SDK tool".into()),
        _ => Err("unknown project command; use `functone project --help`".into()),
    }
}

fn command_arguments(args: &[String], alias: bool) -> &[String] {
    if alias { &args[1..] } else { &args[2..] }
}

pub(crate) fn project_render_command(args: &[String], alias: bool) -> Result<(), String> {
    project_v3::render_project(command_arguments(args, alias))
}

fn project_validate_command(args: &[String], alias: bool) -> Result<(), String> {
    project_v3::validate_project(command_arguments(args, alias))
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct FrameRange {
    pub start: u64,
    pub end: u64,
}

pub(crate) fn parse_frame_range(value: &str, sample_rate: u32) -> Result<FrameRange, String> {
    let (start, end) = value
        .split_once(':')
        .ok_or("--range expects START:END, using frame suffix `f` or seconds suffix `s`")?;
    let start = parse_range_endpoint(start, sample_rate)?;
    let end = parse_range_endpoint(end, sample_rate)?;
    if start >= end {
        return Err("--range must be a non-empty half-open interval with START < END".into());
    }
    Ok(FrameRange { start, end })
}

pub(crate) fn parse_range_endpoint(value: &str, sample_rate: u32) -> Result<u64, String> {
    if let Some(frames) = value.strip_suffix('f') {
        return frames
            .parse::<u64>()
            .map_err(|_| format!("invalid frame range endpoint `{value}`"));
    }
    let seconds = value
        .strip_suffix('s')
        .ok_or_else(|| format!("range endpoint `{value}` needs an `s` or `f` suffix"))?;
    if seconds.is_empty() || seconds.starts_with('-') || seconds.starts_with('+') {
        return Err(format!("invalid seconds range endpoint `{value}`"));
    }
    let (whole, fraction) = seconds.split_once('.').unwrap_or((seconds, ""));
    if whole.is_empty()
        || !whole.bytes().all(|b| b.is_ascii_digit())
        || fraction.len() > 9
        || !fraction.bytes().all(|b| b.is_ascii_digit())
    {
        return Err(format!("invalid seconds range endpoint `{value}`"));
    }
    let whole = whole
        .parse::<u128>()
        .map_err(|_| format!("seconds range endpoint `{value}` is too large"))?;
    let scale = 10_u128
        .checked_pow(fraction.len() as u32)
        .ok_or_else(|| format!("seconds range endpoint `{value}` is too precise"))?;
    let fraction = if fraction.is_empty() {
        0
    } else {
        fraction
            .parse::<u128>()
            .map_err(|_| format!("invalid seconds range endpoint `{value}`"))?
    };
    let numerator = whole
        .checked_mul(scale)
        .and_then(|n| n.checked_add(fraction))
        .and_then(|n| n.checked_mul(u128::from(sample_rate)))
        .ok_or_else(|| format!("seconds range endpoint `{value}` overflows frame arithmetic"))?;
    let mut frames = numerator / scale;
    let remainder = numerator % scale;
    if remainder * 2 > scale || (remainder * 2 == scale && frames % 2 == 1) {
        frames = frames.checked_add(1).ok_or_else(|| {
            format!("seconds range endpoint `{value}` overflows frame arithmetic")
        })?;
    }
    u64::try_from(frames)
        .map_err(|_| format!("seconds range endpoint `{value}` exceeds supported frame range"))
}

fn resource_limits_json(limits: &ResourceLimits) -> String {
    let configurable = limits
        .entries()
        .iter()
        .map(|(id, value, unit, configurable)| {
            format!(
                "{{\"id\":{},\"value\":{},\"unit\":{},\"configurable\":{configurable}}}",
                json_string(id),
                value,
                json_string(unit),
            )
        })
        .collect::<Vec<_>>();
    let fixed = [
        ("graph_nodes", 256_u64, "nodes"),
        ("graph_connections", 256_u64, "connections"),
        ("json_input_bytes", 16 * 1024 * 1024, "bytes"),
        ("json_depth", 128, "levels"),
        ("json_number_token_bytes", 4_096, "bytes"),
        ("json_string_token_bytes", 8 * 1024 * 1024, "bytes"),
        ("json_nodes", 1_000_000, "values"),
        ("sequence_definitions", 256, "definitions"),
        ("graph_definitions", 257, "definitions"),
        ("authored_notes_per_sequence", 1024, "notes"),
        ("sequence_items_per_definition", 1024, "items"),
        ("sequence_instance_depth", 32, "levels"),
        ("mix_output_channels", 16, "channels"),
        ("mix_coefficients_per_row", 256, "coefficients"),
        ("stem_request_bytes", 1_048_576, "bytes"),
        ("stem_count", 32, "stems"),
        ("stem_id_bytes", 64, "bytes"),
        ("stem_output_channel_frames", 64_000_000, "channel_frames"),
        ("stem_output_wav_bytes", 256 * 1024 * 1024, "bytes"),
        ("stem_analysis_manifest_bytes", 4 * 1024 * 1024, "bytes"),
        ("stem_analysis_json_bytes", 32 * 1024 * 1024, "bytes"),
        ("stem_analysis_channel_frames", 64_000_000, "channel_frames"),
        ("stem_analysis_spectral_work", 1_000_000_000, "work_units"),
        ("stem_analysis_spectrum_bins", 65_536, "bins"),
    ]
    .iter()
    .map(|(id, value, unit)| {
        format!(
            "{{\"id\":{},\"value\":{value},\"unit\":{},\"configurable\":false}}",
            json_string(id),
            json_string(unit),
        )
    });
    let entries = configurable
        .into_iter()
        .chain(fixed)
        .collect::<Vec<_>>()
        .join(",");
    let overrides = limits
        .entries()
        .iter()
        .filter(|(id, _, _, _)| limits.is_explicitly_overridden(id))
        .map(|(id, value, _, _)| format!("{}:{value}", json_string(id)))
        .collect::<Vec<_>>()
        .join(",");
    format!(
        "{{\"schema_version\":1,\"profile\":{},\"overrides\":{{{overrides}}},\"limits\":[{entries}]}}",
        json_string(limits.profile.name())
    )
}

fn print_effective_limits(limits: &ResourceLimits) {
    println!(
        "Resource Profile: {}; limits: {}",
        limits.profile.name(),
        limits
            .entries()
            .iter()
            .map(|(id, value, unit, _)| format!("{id}={value} {unit}"))
            .collect::<Vec<_>>()
            .join(", ")
    );
}

fn limits_command(args: &[String]) -> Result<(), String> {
    let mut limits = ResourceLimits::standard();
    let mut profile_seen = false;
    let mut json = false;
    let mut overrides = std::collections::BTreeMap::<String, u64>::new();
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--help" | "-h" => {
                println!(
                    "List effective execution budgets.\nUsage: functone limits [--profile standard|large|native_authoring|native_longform] [--limit KEY=VALUE]... [--json]"
                );
                return Ok(());
            }
            "--json" => {
                json = true;
                i += 1;
            }
            "--profile" => {
                let value = args.get(i + 1).ok_or("missing value for --profile")?;
                if profile_seen {
                    return Err("--profile may only be specified once".into());
                }
                limits = match ResourceProfile::parse(value)? {
                    ResourceProfile::Standard => ResourceLimits::standard(),
                    ResourceProfile::Large => ResourceLimits::large(),
                    ResourceProfile::NativeAuthoring => ResourceLimits::native_authoring(),
                    ResourceProfile::NativeLongform => ResourceLimits::native_longform(),
                };
                profile_seen = true;
                i += 2;
            }
            "--limit" => {
                let raw = args.get(i + 1).ok_or("missing value for --limit")?;
                let (key, value) = raw.split_once('=').ok_or("--limit expects KEY=VALUE")?;
                let value = value.parse::<u64>().map_err(|_| {
                    format!("Resource limit `{key}` must be a nonnegative u64 integer")
                })?;
                if overrides.insert(key.to_owned(), value).is_some() {
                    return Err(format!(
                        "Resource limit `{key}` was specified more than once"
                    ));
                }
                i += 2;
            }
            option => return Err(format!("unknown limits option: {option}")),
        }
    }
    for (key, value) in &overrides {
        limits.set_override(key, *value)?;
    }
    if json {
        println!("{}", resource_limits_json(&limits));
    } else {
        print_effective_limits(&limits);
    }
    Ok(())
}

fn print_help(command: &str) {
    let text = match command {
        "project" => {
            "Project v3 commands\nUsage: functone project <render|validate> [FILE] [OPTIONS]\nProject v3 is the sole Engine Project format. Project v1/v2 and legacy editing, timeline, MIDI conversion, and inspection commands are retired."
        }
        "project render" => {
            "Render a Project v3 Audio output or Node Output to WAV.\nUsage: functone project render [FILE] [--graph ID] [--output ID | --node ID --port ID] [-o WAV] [--format pcm16|pcm24] [--stats] [--json] [--plugin-diagnostics] [--range START:END] [--plugin-block-frames 256|512|1024|2048|4096] [--plugin-data-root DIR] [--plugin-bundle ID=PATH]... [--plugin-fuel-per-call N] [--plugin-fuel-per-note N] [--plugin-fuel-total N] [--profile PROFILE] [--limit KEY=VALUE]...\nProject v3 is the only accepted format. Exact Range reconstructs state from frame 0."
        }
        "project validate" => {
            "Validate and preflight Project v3 without executing Guest DSP.\nUsage: functone project validate [FILE] [--graph ID] [--output ID] [--plugin-block-frames FRAMES] [--plugin-data-root DIR] [--plugin-bundle ID=PATH]... [--profile PROFILE] [--limit KEY=VALUE]... [--json]"
        }
        "analyze" => {
            "Analyze a standalone PCM16/PCM24 WAV. Usage: functone analyze FILE [--range START:END] [--window LENGTH] [--spectral] [--json]"
        }
        "stems" => stems::usage(),
        "validate" => "Alias for Project v3 validation: functone validate [FILE] [OPTIONS]",
        "render" => "Alias for Project v3 render: functone render [FILE] [OPTIONS]",
        "play" => {
            "Render a Project v3 file to a playback cache. Usage: functone play [FILE] [--player COMMAND] [--range START:END] [Render options]"
        }
        "capabilities" => {
            "Describe the current Project v3 Engine and independent CLI capabilities. Usage: functone capabilities [--json]"
        }
        "limits" => {
            "Show effective Resource limits. Usage: functone limits [--profile PROFILE] [--limit KEY=VALUE]... [--json]"
        }
        "sine" => {
            "Render a standalone Sine to PCM24 WAV. Usage: functone sine HZ AMPLITUDE FRAMES RATE OUTPUT"
        }
        _ => {
            "Functone offline audio renderer\nUsage: functone <project|render|validate|play|stems|plugin|info|analyze|sine|presets formant-curve|capabilities|limits> [OPTIONS]\nProject v3 is the sole Engine Project format. WAV analysis and standalone synthesis remain independent utilities."
        }
    };
    println!("{text}");
}

fn run() -> Result<(), String> {
    let args: Vec<String> = env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("--version" | "-V") => { println!("functone {}", env!("CARGO_PKG_VERSION")); Ok(()) }
        Some("--help" | "-h") | None => { print_help("main"); Ok(()) }
        Some("info") => info_command(&args),
        Some("analyze") => analyze::run(&args),
        Some("capabilities") => capabilities::run(&args),
        Some("sine") => sine_command(&args),
        Some("stems") if args.get(1).is_some_and(|s| s == "analyze") => stems_analysis::run(&args),
        Some("stems") => stems::run(&args),
        Some("plugin") => plugin::run(&args),
        Some("presets") if args.get(1).is_some_and(|s| s == "formant-curve") => formant_curve::run(&args),
        Some("presets") => Err("only `presets formant-curve` is available; preset catalog and preview belong to the retired Project interface".into()),
        Some("limits") => limits_command(&args),
        Some("project") => project_command(&args, None),
        Some("render") => project_command(&args, Some("render")),
        Some("play") => play::run(&args),
        Some("validate") => project_command(&args, Some("validate")),
        Some(other) => Err(format!("unknown command `{other}`; run `functone --help`")),
    }
}

fn main() {
    profile::initialize();
    let result = run();
    if let Err(error) = result.as_ref() {
        eprintln!("functone: {error}");
    }
    #[cfg(feature = "render-profiling")]
    if let Err(error) = profile::write_profile(functone_dsp::profiling_snapshot_json()) {
        eprintln!("functone profiling output: {error}");
    }
    if result.is_err() {
        process::exit(2);
    }
}
