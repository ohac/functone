use functone_core::{
    FrameCount, PcmFormat, Sample, SampleRate, WavInfo, decode_wav, encode_wav, inspect_wav,
};
use functone_dsp::{SineSpec, sine};
use functone_project::reader::{
    EarlyProjectSummary, inspect_early_project, read_early_graph_project,
    read_early_sequence_composition_project,
};
use sha2::{Digest, Sha256};
use std::{
    env,
    fmt::Write as _,
    fs,
    io::Read,
    path::{Path, PathBuf},
    process,
    time::Instant,
};

mod analyze;
mod capabilities;
mod examples;
mod formant_curve;
mod init;
mod operation_descriptors;
mod operations;
mod output;
mod persistent_sequence_cache;
mod play;
mod plugin;
mod plugin_data;
mod plugin_manager;
mod plugin_registry;
mod preset_catalog;
mod preset_preview;
mod profile;
mod project_edit;
mod project_export_midi;
mod project_import_midi;
mod project_inspection;
mod project_render;
mod project_timeline;
mod project_v3;
mod resource_limits;
mod sample_assets;
mod schema;
mod sequence_render;
mod stems;
mod stems_analysis;

use resource_limits::{ResourceLimits, ResourceProfile};

/// A validation failure that retains H.1 information when the Reader provides it.
#[derive(Debug)]
struct ValidationFailure {
    message: String,
    diagnostic: functone_project::Diagnostic,
}

impl ValidationFailure {
    fn reader(
        message: impl Into<String>,
        error: functone_project::reader::EarlyProjectReadError,
    ) -> Self {
        let mut diagnostic = error.diagnostic().clone();
        if diagnostic.severity == functone_project::Severity::Error {
            diagnostic
                .blocks
                .insert(functone_project::Operation::Render);
        }
        Self {
            message: message.into(),
            diagnostic,
        }
    }

    fn with_message(mut self, message: impl Into<String>) -> Self {
        self.message = message.into();
        self
    }

    fn generic(message: impl Into<String>) -> Self {
        message.into().into()
    }
}

impl From<String> for ValidationFailure {
    fn from(message: String) -> Self {
        let diagnostic = functone_project::Diagnostic::new(
            functone_project::Code::EarlyCliValidationFailed,
            functone_project::Stage::Semantic,
            message.clone(),
        )
        .with_block(functone_project::Operation::Render);
        Self {
            message,
            diagnostic,
        }
    }
}

impl From<&str> for ValidationFailure {
    fn from(message: &str) -> Self {
        message.to_owned().into()
    }
}

const DEFAULT_PROJECT: &str = "functone.json";
const DEFAULT_GRAPH: &str = "main";
const DEFAULT_OUTPUT_ID: &str = "audio";
const DEFAULT_WAV: &str = "functone.wav";

type ParsedInfoValidateOptions = (
    PathBuf,
    Option<String>,
    Option<String>,
    bool,
    ResourceLimits,
    std::collections::BTreeMap<String, PathBuf>,
);
type ParsedProjectOptions = (
    PathBuf,
    String,
    String,
    Option<PathBuf>,
    ResourceLimits,
    PcmFormat,
    bool,
    bool,
    Option<String>,
    bool,
    Option<String>,
    Option<String>,
    Option<PathBuf>,
    Option<u64>,
    std::collections::BTreeMap<String, PathBuf>,
    functone_plugin_host::InstrumentFuelPolicyV2,
);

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

fn diagnostic_json(message: &str, limits: &ResourceLimits) {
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
                "{{\"schema_version\":1,\"valid\":false,\"resource_profile\":{},\"resource_limits\":{},\"diagnostics\":[{{\"code\":\"resource_limit_exceeded\",\"severity\":\"error\",\"resource\":{},\"used\":{},\"limit\":{},\"message\":{}}}]}}",
                json_string(limits.profile.name()),
                resource_limits_json(limits),
                json_string(resource),
                used,
                limit,
                json_string(message)
            );
            return;
        }
    }
    println!(
        "{{\"schema_version\":1,\"valid\":false,\"resource_profile\":{},\"resource_limits\":{},\"diagnostics\":[{{\"code\":\"preflight_failed\",\"severity\":\"error\",\"message\":{}}}]}}",
        json_string(limits.profile.name()),
        resource_limits_json(limits),
        json_string(message)
    );
}

fn resource_failure_values(message: &str) -> Option<(&str, u64, u64, &'static str)> {
    let detail = message.strip_prefix("Resource limit exceeded: ")?;
    let resource = detail.split_whitespace().next()?.trim_end_matches(':');
    let (used, limit) = detail.split_once("requires ")?.1.split_once(" (limit ")?;
    let used = used.split_whitespace().next()?.parse::<u64>().ok()?;
    let limit = limit.split(')').next()?.parse::<u64>().ok()?;
    let unit = match resource {
        "expanded_notes" => "notes",
        "expanded_sample_placements" => "placements",
        "output_frames" | "renderer_output_frames_sum" => "frames",
        "cumulative_voice_graph_node_frames" => "node_frames",
        "intermediate_channel_frames" => "channel_frames",
        "harmonic_stack_partial_frames" => "partial_frames",
        "formant_frames" => "formant_frames",
        "maximum_gate_polyphony" => "voices",
        _ => "unknown",
    };
    Some((resource, used, limit, unit))
}

fn failed_resource_usage_json(message: &str, limits: &ResourceLimits) -> String {
    let failure = resource_failure_values(message);
    let mut descriptors = limits
        .entries()
        .iter()
        .map(|(id, limit, unit, _)| (*id, *limit, *unit))
        .collect::<Vec<_>>();
    descriptors.push((
        "expanded_sample_placements",
        limits.expanded_notes.min(32_768),
        "placements",
    ));
    let recognized = failure
        .is_some_and(|(failed_id, _, _, _)| descriptors.iter().any(|(id, _, _)| *id == failed_id));
    let entries = descriptors
        .iter()
        .map(|(id, limit, unit)| {
            if let Some((_, used, _, _)) = failure.filter(|(failed_id, _, _, _)| failed_id == id) {
                let ratio = if *limit == 0 {
                    "null".to_owned()
                } else {
                    format!("{:.8}", used as f64 / *limit as f64)
                };
                format!(
                    "{{\"id\":{},\"unit\":{},\"used\":{},\"limit\":{},\"remaining\":{},\"excess\":{},\"usage_ratio\":{},\"exceeded\":{},\"basis\":\"estimated\",\"availability\":\"available\"}}",
                    json_string(id), json_string(unit), used, limit,
                    limit.saturating_sub(used), used.saturating_sub(*limit), ratio,
                    used > *limit
                )
            } else {
                format!(
                    "{{\"id\":{},\"unit\":{},\"used\":null,\"limit\":{},\"remaining\":null,\"excess\":null,\"usage_ratio\":null,\"exceeded\":null,\"basis\":\"estimated\",\"availability\":\"not_computed\"}}",
                    json_string(id), json_string(unit), limit
                )
            }
        })
        .collect::<Vec<_>>()
        .join(",");
    let status = if recognized { "partial" } else { "unavailable" };
    format!(
        "{{\"resource_usage_version\":1,\"status\":{},\"resource_profile\":{},\"estimated\":true,\"measured\":false,\"resources\":[{}]}}",
        json_string(status),
        json_string(limits.profile.name()),
        entries
    )
}

fn diagnostic_value_json(value: &functone_project::DetailValue) -> String {
    use functone_project::DetailValue;
    match value {
        DetailValue::Null => "null".to_owned(),
        DetailValue::Bool(value) => value.to_string(),
        DetailValue::I64(value) => value.to_string(),
        DetailValue::U64(value) => value.to_string(),
        DetailValue::NumberToken(value) => value.clone(),
        DetailValue::String(value) => json_string(value),
        DetailValue::Array(values) => format!(
            "[{}]",
            values
                .iter()
                .map(diagnostic_value_json)
                .collect::<Vec<_>>()
                .join(",")
        ),
        DetailValue::Object(values) => format!(
            "{{{}}}",
            values
                .iter()
                .map(|(key, value)| format!(
                    "{}:{}",
                    json_string(key),
                    diagnostic_value_json(value)
                ))
                .collect::<Vec<_>>()
                .join(",")
        ),
        _ => "null".to_owned(),
    }
}

pub(crate) fn h1_diagnostic_json(
    diagnostic: &functone_project::Diagnostic,
    message: &str,
    source: Option<&str>,
) -> String {
    let pointer = diagnostic
        .location
        .as_ref()
        .and_then(|location| location.pointer.as_ref())
        .map(|pointer| json_string(&pointer.to_pointer_string()))
        .unwrap_or_else(|| "null".to_owned());
    let span = diagnostic
        .location
        .as_ref()
        .and_then(|location| location.source_span)
        .map(|span| {
            let positions = source.and_then(|source| span.positions(source));
            let (start_line, start_column, end_line, end_column) = positions.map_or(
                ("null".to_owned(), "null".to_owned(), "null".to_owned(), "null".to_owned()),
                |(start, end)| (
                    start.line.to_string(),
                    start.column.to_string(),
                    end.line.to_string(),
                    end.column.to_string(),
                ),
            );
            format!(
                "{{\"byte_start\":{},\"byte_end\":{},\"start_line\":{},\"start_column\":{},\"end_line\":{},\"end_column\":{}}}",
                span.start(), span.end(), start_line, start_column, end_line, end_column
            )
        })
        .unwrap_or_else(|| "null".to_owned());
    let details = format!(
        "{{{}}}",
        diagnostic
            .details
            .iter()
            .map(|(key, value)| format!("{}:{}", json_string(key), diagnostic_value_json(value)))
            .collect::<Vec<_>>()
            .join(",")
    );
    let blocks = format!(
        "[{}]",
        diagnostic
            .blocks
            .iter()
            .map(|operation| json_string(operation.id()))
            .collect::<Vec<_>>()
            .join(",")
    );
    format!(
        "{{\"code\":{},\"severity\":{},\"stage\":{},\"message\":{},\"pointer\":{},\"source_span\":{},\"details\":{},\"blocked_operations\":{}}}",
        json_string(diagnostic.code.id()),
        json_string(diagnostic.severity.id()),
        json_string(diagnostic.stage.id()),
        json_string(message),
        pointer,
        span,
        details,
        blocks
    )
}

fn validation_failure_json(error: &ValidationFailure, source: &[u8], limits: &ResourceLimits) {
    let source_text = std::str::from_utf8(source).ok();
    let structured = h1_diagnostic_json(&error.diagnostic, &error.message, source_text);
    if let Some((resource, used, limit, unit)) = resource_failure_values(&error.message) {
        let ratio = if limit == 0 {
            "null".to_owned()
        } else {
            format!("{:.8}", used as f64 / limit as f64)
        };
        println!(
            "{{\"schema_version\":1,\"validation_report_version\":1,\"valid\":false,\"completion\":\"incomplete\",\"resource_profile\":{},\"resource_limits\":{},\"resource_usage\":{},\"diagnostics\":[{{\"code\":\"resource_limit_exceeded\",\"severity\":\"error\",\"resource\":{},\"used\":{},\"limit\":{},\"remaining\":{},\"excess\":{},\"usage_ratio\":{},\"unit\":{},\"message\":{},\"stage\":\"runtime\",\"pointer\":null,\"source_span\":null,\"details\":{{\"resource\":{},\"used\":{},\"limit\":{},\"remaining\":{},\"excess\":{},\"usage_ratio\":{},\"unit\":{},\"basis\":\"estimated\"}},\"blocked_operations\":[\"render\"]}}]}}",
            json_string(limits.profile.name()),
            resource_limits_json(limits),
            failed_resource_usage_json(&error.message, limits),
            json_string(resource),
            used,
            limit,
            limit.saturating_sub(used),
            used.saturating_sub(limit),
            ratio,
            json_string(unit),
            json_string(&error.message),
            json_string(resource),
            used,
            limit,
            limit.saturating_sub(used),
            used.saturating_sub(limit),
            ratio,
            json_string(unit)
        );
        return;
    }
    println!(
        "{{\"schema_version\":1,\"validation_report_version\":1,\"valid\":false,\"completion\":\"incomplete\",\"resource_profile\":{},\"resource_limits\":{},\"resource_usage\":{},\"diagnostics\":[{}]}}",
        json_string(limits.profile.name()),
        resource_limits_json(limits),
        failed_resource_usage_json(&error.message, limits),
        structured
    );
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
    let command = alias.or_else(|| args.get(1).map(String::as_str));
    match command {
        Some("render") => project_render_command(args, alias.is_some()),
        Some("info") => project_info_command(args, alias.is_some()),
        Some("validate") => project_validate_command(args, alias.is_some()),
        Some("inspect" | "references") => project_inspection::run(args),
        Some("edit") => project_edit::run(args),
        Some("import-midi") => project_import_midi::run(args),
        Some("export-midi") => project_export_midi::run(args),
        Some("timeline") => project_timeline::run(args),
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

pub(crate) fn project_render_command(args: &[String], alias: bool) -> Result<(), String> {
    let rest = command_arguments(args, alias);
    if rest.iter().any(|a| a == "--help" || a == "-h") {
        print_help("project render");
        return Ok(());
    }
    if project_v3::render_if_v3(rest)?.is_some() {
        return Ok(());
    }
    if rest.iter().any(|arg| arg == "--json") {
        return project_render_json_command(rest);
    }
    let (
        input,
        graph,
        output_id,
        wav,
        limits,
        format,
        stats,
        _,
        range_spec,
        preview,
        node,
        port,
        cache_dir,
        cache_max_bytes,
        plugin_bundles,
        plugin_fuel_policy,
    ) = parse_project_options(rest)?;
    if !plugin_bundles.is_empty()
        || plugin_fuel_policy != functone_plugin_host::InstrumentFuelPolicyV2::default()
    {
        let bytes = fs::read(&input)
            .map_err(|error| format!("cannot read Project `{}`: {error}", input.display()))?;
        if let Err(error) = validate_selected_project(
            &bytes,
            input.to_string_lossy().as_ref(),
            &graph,
            &output_id,
            &limits,
        ) {
            return Err(with_available_ids(
                &bytes,
                &graph,
                &output_id,
                error.message,
            ));
        }
        return Err("Plugin execution options require a Project v3 render target".into());
    }
    if node.is_some() || port.is_some() {
        return project_node_render_human(
            input,
            graph,
            output_id,
            wav,
            limits,
            format,
            stats,
            range_spec,
            preview,
            node,
            port,
            cache_dir,
            cache_max_bytes,
            plugin_bundles,
            plugin_fuel_policy,
        );
    }
    if preview && range_spec.is_none() {
        return Err("--preview requires --range START:END".into());
    }
    if preview && cache_dir.is_some() {
        return Err("--cache-dir is not supported with Preview Range".into());
    }
    let wav = wav.unwrap_or_else(|| input.with_extension("wav"));
    reject_same_file(&input, &wav)?;
    let _phase = profile::scope("project_file_read");
    let bytes =
        fs::read(&input).map_err(|e| format!("cannot read Project `{}`: {e}", input.display()))?;
    drop(_phase);
    let (plan, prepared_samples) = match validate_selected_project(
        &bytes,
        input.to_string_lossy().as_ref(),
        &graph,
        &output_id,
        &limits,
    ) {
        Ok(validation) => validation,
        Err(error) => {
            return Err(with_available_ids(
                &bytes,
                &graph,
                &output_id,
                error.message,
            ));
        }
    };
    let range = range_spec
        .as_deref()
        .map(|value| parse_frame_range(value, plan.sample_rate))
        .transpose()?;
    if let Some(range) = range {
        let output_frames = plan
            .output_frames
            .ok_or("selected Project has no finite output frame estimate")?;
        if range.end > output_frames {
            return Err(format!(
                "render range ends at frame {} beyond Project output extent {output_frames}",
                range.end
            ));
        }
    }
    let input_path = input.to_string_lossy();
    let wav_path = wav.to_string_lossy();
    project_render::render_file(project_render::RenderFileRequest {
        input: &bytes,
        input_path: input_path.as_ref(),
        graph_name: &graph,
        output_name: &output_id,
        wav_path: wav_path.as_ref(),
        limits: &limits,
        format,
        prepared_samples,
        range,
        preview,
        cache_dir,
        cache_max_bytes,
    })?;
    if let Some(range) = range {
        if preview {
            println!(
                "Preview Range rendered [{}, {}) frames. Note voices are evaluated from their authored onset; composition effects begin with empty history at the preview boundary.",
                range.start, range.end
            );
        } else {
            println!(
                "Exact Range rendered [{}, {}) frames from the full-render Q4.28 signal.",
                range.start, range.end
            );
        }
    }
    if stats {
        let info =
            inspect_wav(&fs::read(&wav).map_err(|error| {
                format!("cannot read rendered WAV `{}`: {error}", wav.display())
            })?)
            .map_err(|error| format!("invalid rendered WAV `{}`: {error:?}", wav.display()))?;
        println!(
            "Rendered {}: {:.3}s, {} frames, {} channel(s), PCM{}",
            wav.display(),
            info.frames as f64 / f64::from(info.sample_rate.get()),
            info.frames,
            info.channels,
            info.format.bits_per_sample()
        );
        info_command(&[
            "info".to_owned(),
            wav.to_string_lossy().into_owned(),
            "--stats".to_owned(),
        ])?;
    }
    Ok(())
}

fn sha256_file(path: &Path) -> Result<String, String> {
    let mut file = fs::File::open(path)
        .map_err(|error| format!("cannot read rendered WAV `{}`: {error}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buffer = [0_u8; 64 * 1024];
    loop {
        let count = file
            .read(&mut buffer)
            .map_err(|error| format!("cannot hash rendered WAV `{}`: {error}", path.display()))?;
        if count == 0 {
            break;
        }
        hasher.update(&buffer[..count]);
    }
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(64);
    for byte in digest {
        write!(&mut hex, "{byte:02x}").expect("writing to String cannot fail");
    }
    Ok(hex)
}

struct RenderFailureContext<'a> {
    input: Option<&'a Path>,
    graph: Option<&'a str>,
    output: Option<&'a str>,
    limits: &'a ResourceLimits,
    started: Instant,
    source: Option<&'a [u8]>,
    diagnostic: Option<&'a functone_project::Diagnostic>,
}

fn render_failure_json(message: &str, context: RenderFailureContext<'_>) {
    let RenderFailureContext {
        input,
        graph,
        output,
        limits,
        started,
        source,
        diagnostic,
    } = context;
    let diagnostic = if let Some(details) = plugin_fuel_diagnostic_json(message) {
        format!(
            "{{\"code\":\"plugin_fuel_exhausted\",\"severity\":\"error\",\"stage\":\"render\",\"message\":{},\"pointer\":null,\"source_span\":null,\"details\":{},\"blocked_operations\":[\"render\"]}}",
            json_string(message),
            details
        )
    } else if let Some((resource, used, limit, unit)) = resource_failure_values(message) {
        format!(
            "{{\"code\":\"resource_limit_exceeded\",\"severity\":\"error\",\"stage\":\"preflight\",\"message\":{},\"pointer\":null,\"source_span\":null,\"details\":{{\"resource\":{},\"used\":{},\"limit\":{},\"remaining\":{},\"excess\":{},\"usage_ratio\":{},\"unit\":{},\"basis\":\"estimated\"}},\"blocked_operations\":[\"render\"]}}",
            json_string(message),
            json_string(resource),
            used,
            limit,
            limit.saturating_sub(used),
            used.saturating_sub(limit),
            if limit == 0 {
                "null".to_owned()
            } else {
                format!("{:.8}", used as f64 / limit as f64)
            },
            json_string(unit),
        )
    } else if let Some(diagnostic) = diagnostic {
        h1_diagnostic_json(
            diagnostic,
            message,
            source.and_then(|bytes| std::str::from_utf8(bytes).ok()),
        )
    } else if let Some(source) = source {
        let failure = ValidationFailure::generic(message.to_owned());
        h1_diagnostic_json(
            &failure.diagnostic,
            message,
            std::str::from_utf8(source).ok(),
        )
    } else {
        let failure = ValidationFailure::generic(message.to_owned());
        h1_diagnostic_json(&failure.diagnostic, message, None)
    };
    let elapsed_ms = started.elapsed().as_secs_f64() * 1000.0;
    println!(
        "{{\"render_report_version\":1,\"status\":\"failed\",\"input\":{{\"project\":{}}},\"selection\":{{\"graph\":{},\"output\":{},\"resource_profile\":{}}},\"output\":null,\"mode\":null,\"range\":null,\"timing\":{{\"elapsed_ms\":{elapsed_ms:.3},\"scope\":\"CLI render command; excludes process and Nix launcher startup\"}},\"diagnostics\":[{}]}}",
        input.map_or_else(
            || "null".to_owned(),
            |path| json_string(&path.to_string_lossy())
        ),
        graph.map_or_else(|| "null".to_owned(), json_string),
        output.map_or_else(|| "null".to_owned(), json_string),
        json_string(limits.profile.name()),
        diagnostic
    );
}

fn plugin_fuel_diagnostic_json(message: &str) -> Option<String> {
    let marker = "PLUGIN_FUEL_DIAGNOSTIC=";
    let start = message.find(marker)? + marker.len();
    let value = message[start..].trim();
    let parsed: serde_json::Value = serde_json::from_str(value).ok()?;
    (parsed.get("code")?.as_str()? == "plugin_fuel_exhausted").then(|| parsed.to_string())
}

#[allow(clippy::too_many_arguments)]
fn project_node_render_human(
    input: PathBuf,
    graph: String,
    output_id: String,
    wav: Option<PathBuf>,
    limits: ResourceLimits,
    format: PcmFormat,
    stats: bool,
    range_spec: Option<String>,
    preview: bool,
    node: Option<String>,
    port: Option<String>,
    cache_dir: Option<PathBuf>,
    cache_max_bytes: Option<u64>,
    plugin_bundles: std::collections::BTreeMap<String, PathBuf>,
    plugin_fuel_policy: functone_plugin_host::InstrumentFuelPolicyV2,
) -> Result<(), String> {
    if !plugin_bundles.is_empty()
        || plugin_fuel_policy != functone_plugin_host::InstrumentFuelPolicyV2::default()
    {
        return Err("Plugin execution options require a Project v3 render target".into());
    }
    let wav = wav.ok_or("Node Output rendering requires an explicit -o WAV path")?;
    let node = node.ok_or("Node Output selection requires --node ID")?;
    let port = port.ok_or("Node Output selection requires --port ID")?;
    if preview {
        return Err("Node Output rendering does not support --preview".into());
    }
    reject_same_file(&input, &wav)?;
    let file = fs::File::open(&input)
        .map_err(|error| format!("cannot read Project `{}`: {error}", input.display()))?;
    let bytes = project_render::read_bounded_project(
        file,
        functone_project::JsonLimits::default().max_input_bytes,
        &input.to_string_lossy(),
    )?;
    let project_summary = inspect_early_project(&bytes, functone_project::JsonLimits::default())
        .map_err(|error| format!("cannot inspect Project: {error}"))?;
    let sample_rate = project_summary
        .sample_rate
        .ok_or("Project sample rate is unavailable")?;
    let range = range_spec
        .as_deref()
        .map(|value| parse_frame_range(value, sample_rate))
        .transpose()?;
    if project_summary.sequence_renderer_count > 0 {
        sequence_render::validate_node_output_and_samples(
            &bytes,
            input.to_string_lossy().as_ref(),
            &graph,
            &output_id,
            &node,
            &port,
            &limits,
        )?;
    } else {
        project_render::validate_node_output_project(&bytes, &graph, &node, &port, &limits)?;
    }
    let (rendered, _) = project_render::render_node_output(
        &bytes,
        input.to_string_lossy().as_ref(),
        &graph,
        &output_id,
        project_render::NodeOutputSelection {
            node_name: &node,
            port_name: &port,
        },
        &limits,
        format,
        range,
        cache_dir,
        cache_max_bytes,
    )?;
    output::write_atomic(&wav, &rendered)?;
    let info =
        inspect_wav(&rendered).map_err(|error| format!("invalid rendered WAV: {error:?}"))?;
    println!(
        "Rendered Node Output {graph}/{node}:{port} to {}: {} frames, {} channel(s), PCM{}",
        wav.display(),
        info.frames,
        info.channels,
        info.format.bits_per_sample()
    );
    if stats {
        info_command(&[
            "info".into(),
            wav.to_string_lossy().into_owned(),
            "--stats".into(),
        ])?;
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn project_node_render_json(
    input: PathBuf,
    graph: String,
    output_id: String,
    wav: Option<PathBuf>,
    limits: ResourceLimits,
    format: PcmFormat,
    stats: bool,
    range_spec: Option<String>,
    preview: bool,
    node: Option<String>,
    port: Option<String>,
    cache_dir: Option<PathBuf>,
    cache_max_bytes: Option<u64>,
    plugin_bundles: std::collections::BTreeMap<String, PathBuf>,
    plugin_fuel_policy: functone_plugin_host::InstrumentFuelPolicyV2,
    started: Instant,
) -> Result<(), String> {
    if !plugin_bundles.is_empty()
        || plugin_fuel_policy != functone_plugin_host::InstrumentFuelPolicyV2::default()
    {
        return node_render_failure(
            "Plugin execution options require a Project v3 render target",
            &input,
            &graph,
            node.as_deref().unwrap_or_default(),
            port.as_deref().unwrap_or_default(),
            &limits,
            started,
            None,
        );
    }
    let node = node.unwrap_or_default();
    let port = port.unwrap_or_default();
    let Some(wav) = wav else {
        return node_render_failure(
            "Node Output rendering requires an explicit -o WAV path",
            &input,
            &graph,
            &node,
            &port,
            &limits,
            started,
            None,
        );
    };
    let fail = |message: &str, source: Option<&[u8]>| {
        node_render_failure(
            message, &input, &graph, &node, &port, &limits, started, source,
        )
    };
    if preview {
        return fail("Node Output rendering does not support --preview", None);
    }
    if let Err(error) = reject_same_file(&input, &wav) {
        return fail(&error, None);
    }
    let bytes = match fs::File::open(&input)
        .map_err(|error| format!("cannot read Project `{}`: {error}", input.display()))
        .and_then(|file| {
            project_render::read_bounded_project(
                file,
                functone_project::JsonLimits::default().max_input_bytes,
                &input.to_string_lossy(),
            )
        }) {
        Ok(bytes) => bytes,
        Err(error) => {
            return fail(
                &format!("cannot read Project `{}`: {error}", input.display()),
                None,
            );
        }
    };
    let project_summary =
        match inspect_early_project(&bytes, functone_project::JsonLimits::default()) {
            Ok(value) => value,
            Err(error) => return fail(&format!("cannot inspect Project: {error}"), Some(&bytes)),
        };
    let Some(sample_rate) = project_summary.sample_rate else {
        return fail("Project sample rate is unavailable", Some(&bytes));
    };
    let range = match range_spec
        .as_deref()
        .map(|value| parse_frame_range(value, sample_rate))
        .transpose()
    {
        Ok(value) => value,
        Err(error) => return fail(&error, Some(&bytes)),
    };
    if project_summary.sequence_renderer_count > 0 {
        if let Err(error) = sequence_render::validate_node_output_and_samples(
            &bytes,
            input.to_string_lossy().as_ref(),
            &graph,
            &output_id,
            &node,
            &port,
            &limits,
        ) {
            return fail(&error, Some(&bytes));
        }
    } else if let Err(error) =
        project_render::validate_node_output_project(&bytes, &graph, &node, &port, &limits)
    {
        return fail(&error, Some(&bytes));
    }
    let (rendered, node_summary) = match project_render::render_node_output(
        &bytes,
        input.to_string_lossy().as_ref(),
        &graph,
        &output_id,
        project_render::NodeOutputSelection {
            node_name: &node,
            port_name: &port,
        },
        &limits,
        format,
        range,
        cache_dir,
        cache_max_bytes,
    ) {
        Ok(value) => value,
        Err(error) => return fail(&error, Some(&bytes)),
    };
    if let Err(error) = output::write_atomic(&wav, &rendered) {
        return fail(&error, Some(&bytes));
    }
    let file_hash = match sha256_file(&wav) {
        Ok(value) => value,
        Err(error) => return fail(&error, Some(&bytes)),
    };
    let wav_info = match inspect_wav(&rendered) {
        Ok(info) => info,
        Err(error) => return fail(&format!("invalid rendered WAV: {error:?}"), Some(&bytes)),
    };
    let stats_json = if stats {
        match stats_for_wav_bytes(&rendered, &wav) {
            Ok((_, _, json)) => Some(json),
            Err(error) => return fail(&error, Some(&bytes)),
        }
    } else {
        None
    };
    let mode = if range.is_some() {
        "exact_range"
    } else {
        "full"
    };
    let range_json = range.map_or_else(
        || format!("{{\"requested\":null,\"start_frame\":0,\"end_frame\":{},\"frames\":{},\"full_render_then_crop\":false}}", node_summary.native_frames, node_summary.native_frames),
        |resolved| format!("{{\"requested\":{},\"start_frame\":{},\"end_frame\":{},\"frames\":{},\"full_render_then_crop\":true}}", range_spec.as_deref().map_or_else(|| "null".to_owned(), json_string), resolved.start, resolved.end, resolved.end-resolved.start),
    );
    let elapsed_ms = started.elapsed().as_secs_f64() * 1000.0;
    let plugin_fuel = plugin_fuel_usage_json(&functone_plugin_host::PluginFuelUsage::default());
    let operation_json = node_summary
        .operation_id
        .as_deref()
        .map_or_else(|| "null".to_owned(), json_string);
    let node_json = format!(
        "{{\"node_kind\":{},\"operation_id\":{},\"sample_rate\":{},\"channels\":{},\"native_frames\":{},\"start_frame\":{},\"end_frame\":{},\"time_origin_frame\":0,\"time_origin_known\":true,\"internal_sample_peak\":{:.10},\"pcm_out_of_range_count\":{},\"pcm_out_of_range_basis\":\"ties_to_even_encoded_integer_before rail clamp\"}}",
        json_string(node_summary.node_kind),
        operation_json,
        node_summary.sample_rate,
        node_summary.channels,
        node_summary.native_frames,
        node_summary.start_frame,
        node_summary.end_frame,
        node_summary.internal_sample_peak,
        node_summary.pcm_out_of_range_count
    );
    println!(
        "{{\"render_report_version\":1,\"status\":\"success\",\"input\":{{\"project\":{}}},\"selection\":{{\"kind\":\"node_output\",\"graph_id\":{},\"node_id\":{},\"port_id\":{},\"resource_profile\":{}}},\"node_output\":{},\"output\":{{\"path\":{},\"sample_rate\":{},\"channels\":{},\"frames\":{},\"duration_seconds\":{:.8},\"encoding\":{},\"sha256\":{}}},\"mode\":{},\"range\":{},\"resource_usage\":{},\"plugin_fuel\":{},\"timing\":{{\"elapsed_ms\":{:.3},\"scope\":\"CLI render command; includes Project read, Preflight, render, WAV write, SHA-256 and optional statistics; excludes process and Nix launcher startup\"}},\"statistics\":{},\"constraints\":[\"Node Output is the original DAG signal with its required upstream dependencies; this is not Solo Render or Source Separation\",\"Node Output time origin is frame zero; downstream effects are excluded\"],\"diagnostics\":[]}}",
        json_string(&input.to_string_lossy()),
        json_string(&graph),
        json_string(&node),
        json_string(&port),
        json_string(limits.profile.name()),
        node_json,
        json_string(&wav.to_string_lossy()),
        wav_info.sample_rate.get(),
        wav_info.channels,
        wav_info.frames,
        wav_info.frames as f64 / f64::from(wav_info.sample_rate.get()),
        json_string(&format!("PCM{}", wav_info.format.bits_per_sample())),
        json_string(&file_hash),
        json_string(mode),
        range_json,
        node_summary.resource_usage_json,
        plugin_fuel,
        elapsed_ms,
        stats_json.unwrap_or_else(|| "null".into())
    );
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn node_render_failure(
    message: &str,
    input: &Path,
    graph: &str,
    node: &str,
    port: &str,
    limits: &ResourceLimits,
    started: Instant,
    source: Option<&[u8]>,
) -> Result<(), String> {
    let diagnostic = if let Some(details) = plugin_fuel_diagnostic_json(message) {
        format!(
            "{{\"code\":\"plugin_fuel_exhausted\",\"severity\":\"error\",\"stage\":\"node_render\",\"message\":{},\"pointer\":null,\"source_span\":null,\"details\":{},\"blocked_operations\":[\"render\"]}}",
            json_string(message),
            details
        )
    } else {
        let failure = ValidationFailure::generic(message.to_owned());
        h1_diagnostic_json(
            &failure.diagnostic,
            message,
            source.and_then(|bytes| std::str::from_utf8(bytes).ok()),
        )
    };
    let elapsed_ms = started.elapsed().as_secs_f64() * 1000.0;
    println!(
        "{{\"render_report_version\":1,\"status\":\"failed\",\"input\":{{\"project\":{}}},\"selection\":{{\"kind\":\"node_output\",\"graph_id\":{},\"node_id\":{},\"port_id\":{},\"resource_profile\":{}}},\"node_output\":null,\"output\":null,\"mode\":null,\"range\":null,\"resource_usage\":{},\"timing\":{{\"elapsed_ms\":{elapsed_ms:.3}}},\"statistics\":null,\"diagnostics\":[{}]}}",
        json_string(&input.to_string_lossy()),
        json_string(graph),
        json_string(node),
        json_string(port),
        json_string(limits.profile.name()),
        failed_resource_usage_json(message, limits),
        diagnostic
    );
    Err(message.to_owned())
}

fn project_render_json_command(rest: &[String]) -> Result<(), String> {
    let started = Instant::now();
    let (
        input,
        graph,
        output_id,
        wav,
        limits,
        format,
        stats,
        _json,
        range_spec,
        preview,
        node,
        port,
        cache_dir,
        cache_max_bytes,
        plugin_bundles,
        plugin_fuel_policy,
    ) = match parse_project_options(rest) {
        Ok(options) => options,
        Err(error) => {
            let limits = ResourceLimits::standard();
            render_failure_json(
                &error,
                RenderFailureContext {
                    input: None,
                    graph: None,
                    output: None,
                    limits: &limits,
                    started,
                    source: None,
                    diagnostic: None,
                },
            );
            return Err(error);
        }
    };
    if !plugin_bundles.is_empty()
        || plugin_fuel_policy != functone_plugin_host::InstrumentFuelPolicyV2::default()
    {
        if let Ok(bytes) = fs::read(&input) {
            if let Err(error) = validate_selected_project(
                &bytes,
                input.to_string_lossy().as_ref(),
                &graph,
                &output_id,
                &limits,
            ) {
                let message = with_available_ids(&bytes, &graph, &output_id, error.message);
                render_failure_json(
                    &message,
                    RenderFailureContext {
                        input: Some(&input),
                        graph: Some(&graph),
                        output: Some(&output_id),
                        limits: &limits,
                        started,
                        source: Some(&bytes),
                        diagnostic: None,
                    },
                );
                return Err(message);
            }
        }
        render_failure_json(
            "Plugin execution options require a Project v3 render target",
            RenderFailureContext {
                input: Some(&input),
                graph: Some(&graph),
                output: Some(&output_id),
                limits: &limits,
                started,
                source: None,
                diagnostic: None,
            },
        );
        return Err("Plugin execution options require a Project v3 render target".into());
    }
    if node.is_some() || port.is_some() {
        return project_node_render_json(
            input,
            graph,
            output_id,
            wav,
            limits,
            format,
            stats,
            range_spec,
            preview,
            node,
            port,
            cache_dir,
            cache_max_bytes,
            plugin_bundles,
            plugin_fuel_policy,
            started,
        );
    }
    let fail = |message: &str, source: Option<&[u8]>| {
        render_failure_json(
            message,
            RenderFailureContext {
                input: Some(&input),
                graph: Some(&graph),
                output: Some(&output_id),
                limits: &limits,
                started,
                source,
                diagnostic: None,
            },
        );
        Err(message.to_owned())
    };
    if preview && range_spec.is_none() {
        return fail("--preview requires --range START:END", None);
    }
    if preview && cache_dir.is_some() {
        return fail("--cache-dir is not supported with Preview Range", None);
    }
    let wav = wav.unwrap_or_else(|| input.with_extension("wav"));
    if let Err(error) = reject_same_file(&input, &wav) {
        return fail(&error, None);
    }
    let _phase = profile::scope("project_file_read");
    let bytes = match fs::read(&input) {
        Ok(bytes) => bytes,
        Err(error) => {
            return fail(
                &format!("cannot read Project `{}`: {error}", input.display()),
                None,
            );
        }
    };
    drop(_phase);
    let (plan, prepared_samples) = match validate_selected_project(
        &bytes,
        input.to_string_lossy().as_ref(),
        &graph,
        &output_id,
        &limits,
    ) {
        Ok(validation) => validation,
        Err(error) => {
            let message = with_available_ids(&bytes, &graph, &output_id, error.message.clone());
            render_failure_json(
                &message,
                RenderFailureContext {
                    input: Some(&input),
                    graph: Some(&graph),
                    output: Some(&output_id),
                    limits: &limits,
                    started,
                    source: Some(&bytes),
                    diagnostic: Some(&error.diagnostic),
                },
            );
            return Err(message);
        }
    };
    let range = match range_spec
        .as_deref()
        .map(|value| parse_frame_range(value, plan.sample_rate))
        .transpose()
    {
        Ok(range) => range,
        Err(error) => return fail(&error, Some(&bytes)),
    };
    if let Some(range) = range {
        let Some(output_frames) = plan.output_frames else {
            return fail(
                "selected Project has no finite output frame estimate",
                Some(&bytes),
            );
        };
        if range.end > output_frames {
            return fail(
                &format!(
                    "render range ends at frame {} beyond Project output extent {output_frames}",
                    range.end
                ),
                Some(&bytes),
            );
        }
    }
    let input_path = input.to_string_lossy();
    let wav_path = wav.to_string_lossy();
    if let Err(error) = project_render::render_file(project_render::RenderFileRequest {
        input: &bytes,
        input_path: input_path.as_ref(),
        graph_name: &graph,
        output_name: &output_id,
        wav_path: wav_path.as_ref(),
        limits: &limits,
        format,
        prepared_samples,
        range,
        preview,
        cache_dir,
        cache_max_bytes,
    }) {
        return fail(&error, Some(&bytes));
    }
    let file_hash = match sha256_file(&wav) {
        Ok(hash) => hash,
        Err(error) => return fail(&error, Some(&bytes)),
    };
    let frames = range
        .map(|range| range.end - range.start)
        .or(plan.output_frames);
    let frames_json = frames.map_or_else(|| "null".to_owned(), |frames| frames.to_string());
    let channels_json = plan
        .output_channels
        .map_or_else(|| "null".to_owned(), |channels| channels.to_string());
    let duration_json = frames.map_or_else(
        || "null".to_owned(),
        |frames| format!("{:.8}", frames as f64 / f64::from(plan.sample_rate)),
    );
    let mode = match (range, preview) {
        (None, _) => "full",
        (Some(_), true) => "preview",
        (Some(_), false) => "exact_range",
    };
    let range_json = range.map_or_else(
        || format!("{{\"start_frame\":0,\"end_frame\":{},\"frames\":{}}}", plan.output_frames.map_or_else(|| "null".to_owned(), |v| v.to_string()), plan.output_frames.map_or_else(|| "null".to_owned(), |v| v.to_string())),
        |range| format!("{{\"requested\":{},\"start_frame\":{},\"end_frame\":{},\"frames\":{},\"full_render_then_crop\":{}}}", range_spec.as_deref().map_or_else(|| "null".into(), json_string), range.start, range.end, range.end - range.start, !preview),
    );
    let stats_json = if stats {
        let rendered = match fs::read(&wav) {
            Ok(bytes) => bytes,
            Err(error) => {
                return fail(
                    &format!("cannot read rendered WAV `{}`: {error}", wav.display()),
                    Some(&bytes),
                );
            }
        };
        match stats_for_wav_bytes(&rendered, &wav) {
            Ok((_, _, json)) => Some(json),
            Err(error) => return fail(&error, Some(&bytes)),
        }
    } else {
        None
    };
    let constraints = if preview {
        "[\"composition_effect_history_resets_at_range_start\",\"Preview is not guaranteed to match the corresponding Full Render slice\"]"
    } else {
        "[]"
    };
    let plugin_fuel = plugin_fuel_usage_json(&functone_plugin_host::PluginFuelUsage::default());
    let elapsed_ms = started.elapsed().as_secs_f64() * 1000.0;
    println!(
        "{{\"render_report_version\":1,\"status\":\"success\",\"input\":{{\"project\":{}}},\"selection\":{{\"graph\":{},\"output\":{},\"resource_profile\":{}}},\"output\":{{\"path\":{},\"sample_rate\":{},\"channels\":{},\"frames\":{},\"duration_seconds\":{},\"encoding\":{},\"sha256\":{}}},\"mode\":{},\"range\":{},\"plugin_fuel\":{},\"timing\":{{\"elapsed_ms\":{elapsed_ms:.3},\"scope\":\"CLI render command; includes Project read, Preflight, render, WAV write, SHA-256 and optional statistics; excludes process and Nix launcher startup\"}},\"statistics\":{},\"constraints\":{},\"diagnostics\":[]}}",
        json_string(&input.to_string_lossy()),
        json_string(&graph),
        json_string(&output_id),
        json_string(limits.profile.name()),
        json_string(&wav.to_string_lossy()),
        plan.sample_rate,
        channels_json,
        frames_json,
        duration_json,
        json_string(&format!("PCM{}", format.bits_per_sample())),
        json_string(&file_hash),
        json_string(mode),
        range_json,
        plugin_fuel,
        stats_json.unwrap_or_else(|| "null".into()),
        constraints
    );
    Ok(())
}

fn plugin_fuel_usage_json(usage: &functone_plugin_host::PluginFuelUsage) -> String {
    format!(
        "{{\"total_consumed\":{},\"guest_call_count\":{},\"process_call_count\":{},\"instance_count\":{},\"create_fuel\":{},\"process_fuel\":{},\"reset_fuel\":{},\"destroy_fuel\":{},\"allocation_fuel\":{},\"other_fuel\":{},\"engine_creation_nanoseconds\":{},\"module_compile_nanoseconds\":{},\"instance_initialization_nanoseconds\":{},\"engine_creation_count\":{},\"module_compile_count\":{},\"module_cache_hits\":{},\"module_cache_misses\":{},\"module_cache_evictions\":{},\"module_cache_entries\":{},\"module_cache_bytes\":{}}}",
        usage.total_consumed,
        usage.guest_call_count,
        usage.process_call_count,
        usage.instance_count,
        usage.create_fuel,
        usage.process_fuel,
        usage.reset_fuel,
        usage.destroy_fuel,
        usage.allocation_fuel,
        usage.other_fuel,
        usage.engine_creation_nanoseconds,
        usage.module_compile_nanoseconds,
        usage.instance_initialization_nanoseconds,
        usage.engine_creation_count,
        usage.module_compile_count,
        usage.module_cache_hits,
        usage.module_cache_misses,
        usage.module_cache_evictions,
        usage.module_cache_entries,
        usage.module_cache_bytes
    )
}

fn project_info_command(args: &[String], alias: bool) -> Result<(), String> {
    let rest = command_arguments(args, alias);
    if rest.iter().any(|a| a == "--help" || a == "-h") {
        print_help("project info");
        return Ok(());
    }
    let (input, graph, output, json, limits, _plugin_bundles) = parse_info_validate_options(rest)?;
    let bytes = match fs::read(&input) {
        Ok(value) => value,
        Err(error) => {
            let message = format!("cannot read Project `{}`: {error}", input.display());
            if json {
                diagnostic_json(&message, &limits);
            }
            return Err(message);
        }
    };
    let summary = match inspect_early_project(&bytes, functone_project::JsonLimits::default()) {
        Ok(value) => value,
        Err(error) => {
            let message = format!("cannot inspect Project: {error}");
            if json {
                diagnostic_json(&message, &limits);
            }
            return Err(message);
        }
    };
    let selected = if graph.is_some() || output.is_some() {
        let graph = graph.as_deref().unwrap_or(DEFAULT_GRAPH);
        let output = output.as_deref().unwrap_or(DEFAULT_OUTPUT_ID);
        match validate_selected_project(
            &bytes,
            input.to_string_lossy().as_ref(),
            graph,
            output,
            &limits,
        ) {
            Ok((plan, _)) => Some(plan),
            Err(error) => {
                let message = with_available_ids(&bytes, graph, output, error.message);
                if json {
                    diagnostic_json(&message, &limits);
                }
                return Err(message);
            }
        }
    } else {
        None
    };
    if json {
        print_project_info_json(&summary, selected.as_ref(), &limits);
    } else {
        print_project_info(&summary, selected.as_ref(), &limits);
    }
    Ok(())
}

fn project_validate_command(args: &[String], alias: bool) -> Result<(), String> {
    let rest = command_arguments(args, alias);
    if rest.iter().any(|a| a == "--help" || a == "-h") {
        print_help("project validate");
        return Ok(());
    }
    if project_v3::validate_if_v3(rest)?.is_some() {
        return Ok(());
    }
    let (input, graph, output, json, limits, plugin_bundles) = parse_info_validate_options(rest)?;
    let bytes = match fs::read(&input) {
        Ok(value) => value,
        Err(error) => {
            let message = format!("cannot read Project `{}`: {error}", input.display());
            if json {
                diagnostic_json(&message, &limits);
            }
            return Err(message);
        }
    };
    let graph = graph.unwrap_or_else(|| DEFAULT_GRAPH.to_owned());
    let output = output.unwrap_or_else(|| DEFAULT_OUTPUT_ID.to_owned());
    if !plugin_bundles.is_empty() {
        if let Err(error) = validate_selected_project(
            &bytes,
            input.to_string_lossy().as_ref(),
            &graph,
            &output,
            &limits,
        ) {
            let message = with_available_ids(&bytes, &graph, &output, error.message);
            if json {
                diagnostic_json(&message, &limits);
            }
            return Err(message);
        }
        let message = "Plugin Bundle authorization requires a Project v3 render target";
        if json {
            diagnostic_json(message, &limits);
        }
        return Err(message.into());
    }
    match validate_selected_project(
        &bytes,
        input.to_string_lossy().as_ref(),
        &graph,
        &output,
        &limits,
    ) {
        Ok((plan, _)) => {
            if json {
                print_validation_json(&plan, &limits);
            } else {
                println!(
                    "Project is renderable by the current Early CLI subset. No audio was rendered."
                );
                print_preflight(&plan);
                print_effective_limits(&limits);
            }
            Ok(())
        }
        Err(error) => {
            let message = with_available_ids(&bytes, &graph, &output, error.message.clone());
            let error = error.with_message(message);
            if json {
                validation_failure_json(&error, &bytes, &limits);
            }
            Err(error.message)
        }
    }
}

fn validate_selected_project(
    bytes: &[u8],
    project_path: &str,
    graph: &str,
    output: &str,
    limits: &ResourceLimits,
) -> Result<
    (
        sequence_render::PreflightSummary,
        Option<sequence_render::PreparedSamples>,
    ),
    ValidationFailure,
> {
    match sequence_render::validate_project_and_samples(bytes, project_path, graph, output, limits)
    {
        Ok((plan, samples)) => Ok((plan, Some(samples))),
        Err(sequence_error) if sequence_error.starts_with("Resource limit exceeded:") => {
            Err(ValidationFailure::generic(sequence_error))
        }
        Err(sequence_error) => match project_render::validate_project(bytes, graph, output, limits)
        {
            Ok(plan) => Ok((plan, None)),
            Err(graph_error) if graph_error.starts_with("Resource limit exceeded:") => {
                Err(ValidationFailure::generic(graph_error))
            }
            Err(graph_error) => {
                let sequence_project =
                    inspect_early_project(bytes, functone_project::JsonLimits::default())
                        .is_ok_and(|summary| {
                            summary.sequence_count > 0 || summary.sequence_renderer_count > 0
                        });
                if sequence_project {
                    if let Err(reader_error) = read_early_sequence_composition_project(
                        bytes,
                        functone_project::JsonLimits::default(),
                        graph,
                        output,
                    ) {
                        if reader_error.diagnostic().code
                            != functone_project::Code::EarlyCliValidationFailed
                        {
                            return Err(ValidationFailure::reader(
                                format!("cannot read Sequence Project: {reader_error}"),
                                reader_error,
                            ));
                        }
                    }
                } else if let Err(reader_error) =
                    read_early_graph_project(bytes, functone_project::JsonLimits::default())
                {
                    if reader_error.diagnostic().code
                        != functone_project::Code::EarlyCliValidationFailed
                    {
                        return Err(ValidationFailure::reader(
                            format!("cannot read Project: {reader_error}"),
                            reader_error,
                        ));
                    }
                }
                Err(ValidationFailure::generic(format!(
                    "{sequence_error}; Graph preflight: {graph_error}"
                )))
            }
        },
    }
}

fn parse_project_options(rest: &[String]) -> Result<ParsedProjectOptions, String> {
    let mut input = None;
    let mut graph = None;
    let mut output_id = None;
    let mut node_id = None;
    let mut port_id = None;
    let mut cache_dir = None;
    let mut cache_max_bytes = None;
    let mut plugin_bundles = std::collections::BTreeMap::new();
    let mut plugin_fuel_policy = functone_plugin_host::InstrumentFuelPolicyV2::default();
    let mut seen_plugin_fuel = std::collections::BTreeSet::new();
    let mut wav = None;
    let mut format = PcmFormat::Pcm24;
    let mut stats = false;
    let mut json = false;
    let mut range = None;
    let mut preview = false;
    let mut profile = ResourceProfile::Standard;
    let mut seen_profile = false;
    let mut overrides = std::collections::BTreeMap::new();
    let mut i = 0;
    while i < rest.len() {
        match rest[i].as_str() {
            "--graph"
            | "--output"
            | "--node"
            | "--port"
            | "-o"
            | "--output-file"
            | "--format"
            | "--range"
            | "--cache-dir"
            | "--cache-max-bytes"
            | "--plugin-bundle"
            | "--plugin-fuel-per-call"
            | "--plugin-fuel-per-note"
            | "--plugin-fuel-total" => {
                let key = rest[i].as_str();
                let value = rest
                    .get(i + 1)
                    .ok_or_else(|| format!("missing value for {key}"))?;
                match key {
                    "--graph" => graph = Some(value.clone()),
                    "--output" => output_id = Some(value.clone()),
                    "--node" => node_id = Some(value.clone()),
                    "--port" => port_id = Some(value.clone()),
                    "--format" => format = parse_pcm_format(value)?,
                    "--range" => {
                        if range.replace(value.clone()).is_some() {
                            return Err("--range may only be specified once".into());
                        }
                    }
                    "--cache-dir" => {
                        if cache_dir.replace(PathBuf::from(value)).is_some() {
                            return Err("--cache-dir may only be specified once".into());
                        }
                    }
                    "--cache-max-bytes" => {
                        let parsed = value.parse::<u64>().map_err(|_| {
                            "--cache-max-bytes must be a nonnegative u64 integer".to_owned()
                        })?;
                        crate::persistent_sequence_cache::validate_configured_capacity(parsed)?;
                        if cache_max_bytes.replace(parsed).is_some() {
                            return Err("--cache-max-bytes may only be specified once".into());
                        }
                    }
                    "--plugin-bundle" => {
                        let (id, path) = value
                            .split_once('=')
                            .ok_or("--plugin-bundle expects PLUGIN_ID=PATH")?;
                        if id.is_empty() || path.is_empty() {
                            return Err("--plugin-bundle expects non-empty PLUGIN_ID=PATH".into());
                        }
                        if plugin_bundles
                            .insert(id.to_owned(), PathBuf::from(path))
                            .is_some()
                        {
                            return Err(format!(
                                "--plugin-bundle for `{id}` was specified more than once"
                            ));
                        }
                    }
                    "--plugin-fuel-per-call" | "--plugin-fuel-per-note" | "--plugin-fuel-total" => {
                        if !seen_plugin_fuel.insert(key.to_owned()) {
                            return Err(format!("{key} may only be specified once"));
                        }
                        let fuel = value
                            .parse::<u64>()
                            .map_err(|_| format!("{key} must be a positive u64 integer"))?;
                        match key {
                            "--plugin-fuel-per-call" => plugin_fuel_policy.per_call = fuel,
                            "--plugin-fuel-per-note" => plugin_fuel_policy.per_instrument = fuel,
                            _ => plugin_fuel_policy.per_project = fuel,
                        }
                    }
                    "-o" | "--output-file" => wav = Some(PathBuf::from(value)),
                    _ => {}
                }
                i += 2;
            }
            "--profile" => {
                let value = rest.get(i + 1).ok_or("missing value for --profile")?;
                if seen_profile {
                    return Err("--profile may only be specified once".into());
                }
                profile = ResourceProfile::parse(value)?;
                seen_profile = true;
                i += 2;
            }
            "--stats" => {
                if stats {
                    return Err("--stats may only be specified once".into());
                }
                stats = true;
                i += 1;
            }
            "--json" => {
                if json {
                    return Err("--json may only be specified once".into());
                }
                json = true;
                i += 1;
            }
            "--preview" => {
                if preview {
                    return Err("--preview may only be specified once".into());
                }
                preview = true;
                i += 1;
            }
            "--limit" => {
                let value = rest.get(i + 1).ok_or("missing value for --limit")?;
                let (key, raw) = value.split_once('=').ok_or("--limit expects KEY=VALUE")?;
                if overrides.contains_key(key) {
                    return Err(format!(
                        "Resource limit `{key}` was specified more than once"
                    ));
                }
                let parsed = raw.parse::<u64>().map_err(|_| {
                    format!("Resource limit `{key}` must be a nonnegative u64 integer")
                })?;
                overrides.insert(key.to_owned(), parsed);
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
    let mut limits = limits_for_profile(profile);
    for (key, value) in overrides {
        limits.set_override(&key, value)?;
    }
    plugin_fuel_policy
        .validate()
        .map_err(|error| error.to_string())?;
    if node_id.is_some() != port_id.is_some() {
        return Err("Node Output selection requires both --node ID and --port ID".into());
    }
    if node_id.is_some() && output_id.is_some() {
        return Err("--node/--port and Graph Output --output are mutually exclusive".into());
    }
    if node_id.is_some() && wav.is_none() {
        return Err("Node Output rendering requires an explicit -o WAV path".into());
    }
    if node_id.is_some() && preview {
        return Err("Node Output rendering does not support --preview".into());
    }
    if cache_max_bytes.is_some() && cache_dir.is_none() {
        return Err("--cache-max-bytes requires --cache-dir".into());
    }
    Ok((
        input.unwrap_or_else(|| PathBuf::from(DEFAULT_PROJECT)),
        graph.unwrap_or_else(|| DEFAULT_GRAPH.to_owned()),
        output_id.unwrap_or_else(|| DEFAULT_OUTPUT_ID.to_owned()),
        wav,
        limits,
        format,
        stats,
        json,
        range,
        preview,
        node_id,
        port_id,
        cache_dir,
        cache_max_bytes,
        plugin_bundles,
        plugin_fuel_policy,
    ))
}

pub(crate) fn parse_frame_range(
    value: &str,
    sample_rate: u32,
) -> Result<sequence_render::FrameRange, String> {
    let (start, end) = value
        .split_once(':')
        .ok_or("--range expects START:END, using frame suffix `f` or seconds suffix `s`")?;
    let start = parse_range_endpoint(start, sample_rate)?;
    let end = parse_range_endpoint(end, sample_rate)?;
    if start >= end {
        return Err("--range must be a non-empty half-open interval with START < END".into());
    }
    Ok(sequence_render::FrameRange { start, end })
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
        || !whole.bytes().all(|byte| byte.is_ascii_digit())
        || fraction.len() > 9
        || !fraction.bytes().all(|byte| byte.is_ascii_digit())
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

fn parse_pcm_format(value: &str) -> Result<PcmFormat, String> {
    match value {
        "pcm16" => Ok(PcmFormat::Pcm16),
        "pcm24" => Ok(PcmFormat::Pcm24),
        _ => Err(format!(
            "unsupported WAV format `{value}`; choose pcm16 or pcm24"
        )),
    }
}

fn parse_info_validate_options(rest: &[String]) -> Result<ParsedInfoValidateOptions, String> {
    let mut input = None;
    let mut graph = None;
    let mut output = None;
    let mut json = false;
    let mut profile = ResourceProfile::Standard;
    let mut seen_profile = false;
    let mut overrides = std::collections::BTreeMap::new();
    let mut plugin_bundles = std::collections::BTreeMap::new();
    let mut i = 0;
    while i < rest.len() {
        match rest[i].as_str() {
            "--json" => {
                json = true;
                i += 1;
            }
            "--profile" => {
                let value = rest.get(i + 1).ok_or("missing value for --profile")?;
                if seen_profile {
                    return Err("--profile may only be specified once".into());
                }
                profile = ResourceProfile::parse(value)?;
                seen_profile = true;
                i += 2;
            }
            "--limit" => {
                let value = rest.get(i + 1).ok_or("missing value for --limit")?;
                let (key, raw) = value.split_once('=').ok_or("--limit expects KEY=VALUE")?;
                if overrides.contains_key(key) {
                    return Err(format!(
                        "Resource limit `{key}` was specified more than once"
                    ));
                }
                let parsed = raw.parse::<u64>().map_err(|_| {
                    format!("Resource limit `{key}` must be a nonnegative u64 integer")
                })?;
                overrides.insert(key.to_owned(), parsed);
                i += 2;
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
            "--plugin-bundle" => {
                let value = rest.get(i + 1).ok_or("missing value for --plugin-bundle")?;
                let (id, path) = value
                    .split_once('=')
                    .ok_or("--plugin-bundle expects PLUGIN_ID=PATH")?;
                if id.is_empty() || path.is_empty() {
                    return Err("--plugin-bundle expects non-empty PLUGIN_ID=PATH".into());
                }
                if plugin_bundles
                    .insert(id.to_owned(), PathBuf::from(path))
                    .is_some()
                {
                    return Err(format!(
                        "--plugin-bundle for `{id}` was specified more than once"
                    ));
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
    let mut limits = limits_for_profile(profile);
    for (key, value) in overrides {
        limits.set_override(&key, value)?;
    }
    Ok((
        input.unwrap_or_else(|| PathBuf::from(DEFAULT_PROJECT)),
        graph,
        output,
        json,
        limits,
        plugin_bundles,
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
    limits: &ResourceLimits,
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
        print_effective_limits(limits);
    }
}

fn print_project_info_json(
    summary: &EarlyProjectSummary,
    selected: Option<&sequence_render::PreflightSummary>,
    limits: &ResourceLimits,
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
    let render_plan = selected
        .map(|plan| preflight_json(plan, limits))
        .unwrap_or_else(|| "null".to_owned());
    println!(
        "{{\"schema_version\":1,\"format_version\":{},\"metadata\":{{\"name\":{name},\"description\":{}}},\"sample_rate\":{sample_rate},\"graphs\":[{graphs}],\"sequence_count\":{},\"sequence_instance_count\":{},\"authored_note_count\":{},\"tempo_map_count\":{},\"tuning_count\":{},\"sequence_renderer_count\":{},\"voice_graph_count\":{},\"operations\":[{operations}],\"preset_ids\":[{presets}],\"resource_limits\":{},\"render_plan\":{render_plan}}}",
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
        summary.voice_graph_count,
        resource_limits_json(limits),
    );
}

fn print_preflight(plan: &sequence_render::PreflightSummary) {
    println!(
        "Render plan estimate: Notes {}, Sample placements {}, max gate polyphony {}, output {} frames x {} channels, renderer output frames {}, Voice Graph node-frames {}, intermediate channel-frames {}, HarmonicStack partial-frames {}, FormantSynth formant-frames {}",
        opt_display(plan.expanded_notes),
        opt_display(plan.expanded_sample_placements),
        opt_display(plan.maximum_gate_polyphony),
        plan.output_frames
            .map_or_else(|| "unknown".into(), |n| n.to_string()),
        plan.output_channels
            .map_or_else(|| "unknown".into(), |n| n.to_string()),
        opt_display(plan.renderer_output_frames),
        opt_display(plan.voice_graph_node_frames),
        plan.intermediate_channel_frames
            .map_or_else(|| "unknown".into(), |n| n.to_string()),
        opt_display(plan.harmonic_stack_partial_frames),
        opt_display(plan.formant_frames)
    );
}

fn preflight_json(plan: &sequence_render::PreflightSummary, limits: &ResourceLimits) -> String {
    let mut resources = Vec::new();
    if let Some(used) = plan.expanded_notes {
        resources.push(resource_json(
            "expanded_notes",
            used,
            limits.expanded_notes,
            "notes",
            "exact",
        ));
    }
    if let Some(used) = plan.expanded_sample_placements {
        resources.push(resource_json(
            "expanded_sample_placements",
            used,
            limits.expanded_notes,
            "placements",
            "exact",
        ));
    }
    if let Some(used) = plan.maximum_gate_polyphony {
        resources.push(resource_json(
            "maximum_gate_polyphony",
            used,
            limits.maximum_gate_polyphony,
            "voices",
            "exact",
        ));
    }
    if let Some(used) = plan.output_frames {
        resources.push(resource_json(
            "output_frames",
            used,
            limits.output_frames,
            "frames",
            "estimated",
        ));
    }
    if let Some(used) = plan.renderer_output_frames {
        resources.push(resource_json(
            "renderer_output_frames_sum",
            used,
            limits.renderer_output_frames_sum,
            "frames",
            "exact",
        ));
    }
    if let Some(used) = plan.voice_graph_node_frames {
        resources.push(resource_json(
            "cumulative_voice_graph_node_frames",
            used,
            limits.cumulative_voice_graph_node_frames,
            "node_frames",
            "exact",
        ));
    }
    if let Some(used) = plan.intermediate_channel_frames {
        resources.push(resource_json(
            "intermediate_channel_frames",
            used,
            limits.intermediate_channel_frames,
            "channel_frames",
            "estimated",
        ));
    }
    if let Some(used) = plan.harmonic_stack_partial_frames {
        resources.push(resource_json(
            "harmonic_stack_partial_frames",
            used,
            limits.harmonic_stack_partial_frames,
            "partial_frames",
            "estimated",
        ));
    }
    if let Some(used) = plan.formant_frames {
        resources.push(resource_json(
            "formant_frames",
            used,
            limits.formant_frames,
            "formant_frames",
            "estimated",
        ));
    }
    format!(
        "{{\"resource_profile\":{},\"sample_rate\":{},\"expanded_notes\":{},\"expanded_sample_placements\":{},\"maximum_gate_polyphony\":{},\"renderer_count\":{},\"voice_graph_count\":{},\"output_frames\":{},\"output_channels\":{},\"renderer_output_frames_sum\":{},\"cumulative_voice_graph_node_frames\":{},\"intermediate_channel_frames\":{},\"harmonic_stack_partial_frames\":{},\"formant_frames\":{},\"resource_limits\":{},\"resources\":[{}],\"audio_rendered\":false,\"estimates\":[\"frame counts are logical/channel-frame counts, not bytes or RSS\"]}}",
        json_string(limits.profile.name()),
        plan.sample_rate,
        opt_json(plan.expanded_notes),
        opt_json(plan.expanded_sample_placements),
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
        opt_json(plan.formant_frames),
        resource_limits_json(limits),
        resources.join(",")
    )
}

fn resource_usage_summary_json(
    plan: &sequence_render::PreflightSummary,
    limits: &ResourceLimits,
) -> String {
    let used = [
        ("expanded_notes", plan.expanded_notes),
        (
            "expanded_sample_placements",
            plan.expanded_sample_placements,
        ),
        ("output_frames", plan.output_frames),
        ("renderer_output_frames_sum", plan.renderer_output_frames),
        (
            "cumulative_voice_graph_node_frames",
            plan.voice_graph_node_frames,
        ),
        (
            "intermediate_channel_frames",
            plan.intermediate_channel_frames,
        ),
        (
            "harmonic_stack_partial_frames",
            plan.harmonic_stack_partial_frames,
        ),
        ("formant_frames", plan.formant_frames),
        ("maximum_gate_polyphony", plan.maximum_gate_polyphony),
    ];
    let mut descriptors = limits
        .entries()
        .iter()
        .map(|(id, limit, unit, _)| (*id, *limit, *unit))
        .collect::<Vec<_>>();
    // Sample placements use the existing expanded_notes budget, capped by the
    // fixed 32,768 placement ceiling in sample preflight.
    descriptors.push((
        "expanded_sample_placements",
        limits.expanded_notes.min(32_768),
        "placements",
    ));
    let entries = descriptors
        .iter()
        .map(|(id, limit, unit)| {
            let value = used
                .iter()
                .find(|(resource_id, _)| resource_id == id)
                .and_then(|(_, value)| *value);
            let basis = match *id {
                "output_frames" | "intermediate_channel_frames" | "harmonic_stack_partial_frames" | "formant_frames" => "estimated",
                _ => "exact",
            };
            let (used_json, remaining, excess, ratio, exceeded, availability) =
                match value {
                    Some(value) => {
                let remaining = limit.saturating_sub(value);
                let excess = value.saturating_sub(*limit);
                let ratio = if *limit == 0 {
                            "null".to_owned()
                        } else {
                            format!("{:.8}", value as f64 / *limit as f64)
                        };
                        (
                            value.to_string(),
                            remaining.to_string(),
                            excess.to_string(),
                            ratio,
                            (value > *limit).to_string(),
                            "available",
                        )
                    }
                    None => (
                        "null".to_owned(),
                        "null".to_owned(),
                        "null".to_owned(),
                        "null".to_owned(),
                        "null".to_owned(),
                        "not_computed",
                    ),
                };
            format!(
                "{{\"id\":{},\"unit\":{},\"used\":{},\"limit\":{},\"remaining\":{},\"excess\":{},\"usage_ratio\":{},\"exceeded\":{},\"basis\":{},\"availability\":{}}}",
                json_string(id),
                json_string(unit),
                used_json,
                limit,
                remaining,
                excess,
                ratio,
                exceeded,
                json_string(basis),
                json_string(availability),
            )
        })
        .collect::<Vec<_>>();
    let known = used.iter().filter(|(_, value)| value.is_some()).count();
    let status = if known == used.len() {
        "complete"
    } else if known == 0 {
        "unavailable"
    } else {
        "partial"
    };
    format!(
        "{{\"resource_usage_version\":1,\"status\":{},\"resource_profile\":{},\"estimated\":true,\"measured\":false,\"resources\":[{}]}}",
        json_string(status),
        json_string(limits.profile.name()),
        entries.join(",")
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

fn print_validation_json(plan: &sequence_render::PreflightSummary, limits: &ResourceLimits) {
    println!(
        "{{\"schema_version\":1,\"validation_report_version\":1,\"valid\":true,\"completion\":\"complete\",\"stage\":\"preflight\",\"diagnostics\":[],\"resource_usage\":{},\"render_plan\":{}}}",
        resource_usage_summary_json(plan, limits),
        preflight_json(plan, limits)
    );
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
        ("json_input_bytes", 64 * 1024 * 1024, "bytes"),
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
            "Project commands\nUsage: functone project <render|info|validate|inspect|references|timeline|edit|import-midi|export-midi> [FILE] [OPTIONS]\nDefaults: FILE=./functone.json, Graph=main, Output=audio. `info` reports counts and optional render preflight; `inspect` reads authored definitions without Preflight; `timeline` expands bounded Note occurrences without DSP and reports effective `attack_frames`, `release_frames`, resolved `pitch_curve`, `formant_curve`, and `amplitude_curve` points including their interpolation; `edit` applies versioned semantic Edit Requests to a new output Project, including `set_note_attack_frames` and `set_note_release_frames`; `import-midi` converts SMF Format 0/1 into a validated Project v1 (optional `--pitch-bend` imports a fixed ±2-semitone range on GM Program 39; optional `--expression` imports CC7/CC11 as Step Amplitude Curves); `export-midi` writes a Format 1 SMF without rendering audio.\nExamples: functone project info --json; functone project inspect song.json --sequence melody --json; functone project references song.json --sequence melody --json; functone project timeline song.json --range 8s:12s --json; functone project edit song.json --edits changes.json --dry-run --json; functone project import-midi song.mid --gm --sustain --pitch-bend --expression -o song.json; functone project export-midi song.json -o song.mid"
        }
        "project render" => {
            "Render a selected Project Graph Output or top-level Audio Node Output to WAV.\nUsage: functone project render [FILE] [--graph ID] [--output ID | --node ID --port ID] [-o WAV] [--format pcm16|pcm24] [--stats] [--json] [--plugin-diagnostics] [--range START:END] [--preview] [--plugin-block-frames 256|512|1024|2048|4096] [--plugin-data-root DIR] [--cache-dir DIR] [--cache-max-bytes N] [--plugin-bundle ID=PATH]... [--plugin-fuel-per-call N] [--plugin-fuel-per-note N] [--plugin-fuel-total N] [--profile standard|large|native_authoring|native_longform] [--limit KEY=VALUE]...\nDefaults: FILE=./functone.json, Graph=main, Output=audio, WAV=FILE with .wav extension (functone.wav when FILE is omitted), format=pcm24, Resource Profile=standard. ABI v2 Create/Reset/Destroy/Alloc use 10,000,000; Process uses a block-aware default of 10,000,000 plus 2,500,000 per actual Process frame, capped at 1,000,000,000. Explicit --plugin-fuel-per-call selects a fixed budget for all v2 Guest calls. Instance and Project totals remain finite. Stateful Projects use a common Process block size, by default the current Manifest-limited value up to 4096; `--plugin-block-frames` sets a finite Host ceiling and is clamped by selected Manifest limits. `--plugin-data-root DIR` explicitly authorizes relative local-file bindings in Project v3 for this operation; Project-selected paths cannot escape that root, and no files are read without this option. Bundle-file bindings must be declared and hash-pinned by Manifest v3. JSON summaries report requested/effective sizes and effective Fuel policy. `--plugin-diagnostics` opts into bounded Fuel percentiles and Host-observed Guest Linear Memory and emits JSON; Validate does not collect Guest DSP diagnostics. Explicit options are bounded by Host safety ceilings and apply to Full, Exact Range, Node Output, and Stem Render. Fuel is a deterministic instruction budget, not a wall-clock timeout. `--cache-dir` explicitly enables the bounded Native persistent Q4.28 Sequence Renderer cache; its directory limit defaults to 1 GiB, and `--cache-max-bytes` accepts at most 64 GiB. Validation and Resource Preflight always run. Cache statistics are reported separately on stderr. Cache is shared by full, Exact Range, Node Output, and Stem renders; Preview Range does not use persistent cache. `--plugin-bundle ID=PATH` selects a referenced WASM Plugin Bundle explicitly; otherwise a matching installed or PM5 registered Bundle is used. Explicit identity mismatch never falls back. Plugin execution requires a Native binary built with `plugin-wasmtime`. Node Output requires --graph, both --node and --port, an explicit -o WAV path, and supports Audio Port `audio` only. --json emits a versioned Render Summary. Range endpoints use exact decimal seconds (`45s:60s`) or frames (`2160000f:2880000f`); the interval is half-open. --range performs the full render through the range end and then crops the requested PCM.\nProject v3 is the sole stateful Engine Project format and supports Event and Audio Graph rendering with strict Manifest v3 static Data bindings from inline UTF-8/Base64 or explicitly authorized local/Bundle files. Project v2 is rejected and Project v1 remains on its legacy path until AA3c.2. File bytes are bounded, hashed, pinned before Guest Create, and passed through the existing ABI v2 Create Asset table. `--plugin-data-root` is required for local files. Bundle files must be named and SHA-256 pinned in the authenticated Manifest. Project v3 uses Full, Exact Range, Node, and Stem render paths. See docs/PROJECT_FORMAT_V3.md.\nExample: functone project render song-v3.json --plugin-data-root ./authorized-data --plugin-bundle org.example.fm=./fm.bundle --plugin-block-frames 1024 --stats --json"
        }
        "project info" => {
            "Inspect Project structure and, when selected, its preflight render plan.\nUsage: functone project info [FILE] [--graph ID] [--output ID] [--profile standard|large|native_authoring|native_longform] [--limit KEY=VALUE]... [--json]\nDefault FILE=./functone.json and Resource Profile=standard. Without Graph/Output selection, reports whole-project structure. `--json` emits machine-readable JSON."
        }
        "project validate" => {
            "Preflight-validate a selected Early CLI render without rendering audio.\nUsage: functone project validate [FILE] [--graph ID] [--output ID] [--plugin-block-frames 256|512|1024|2048|4096] [--plugin-data-root DIR] [--plugin-bundle ID=PATH]... [--profile standard|large|native_authoring|native_longform] [--limit KEY=VALUE]... [--json]\nDefaults: FILE=./functone.json, Graph=main, Output=audio, Resource Profile=standard. Project Format v1 legacy validation remains available; Project v2 is rejected. Project Format v3 validates Manifest v3 static Data and resolves authorized local/Bundle files, hashes and pins the bounded bytes, and validates Resource budgets without executing Guest DSP. `--plugin-data-root DIR` explicitly authorizes local relative files for this operation. Bundle file sources must match a Manifest-declared, SHA-256-pinned file. Explicit bundle mismatch fails without fallback; otherwise a matching local or PM5 Registry Bundle is used. Plugin execution requires a Native binary built with `plugin-wasmtime`."
        }
        "project import-midi" => project_import_midi::usage(),
        "project export-midi" => project_export_midi::usage(),
        "analyze" => {
            "Analyze a standalone PCM16/PCM24 WAV without modifying it.\nUsage: functone analyze FILE [--range START:END] [--window LENGTH] [--silence-threshold-dbfs DB] [--min-silence-duration LENGTH] [--spectral [--fft-size N] [--fft-hop N] [--spectral-peaks N] [--spectrum-bins] [--spectral-features] [--spectral-window LENGTH [--spectral-detail compact|detailed]]] [--json]\nRange endpoints and lengths accept decimal seconds (`8s`, `0.1s`) or integer frames (`48000f`). Ranges are half-open and must fit inside the WAV. Time-domain windows are non-overlapping from range start; the last may be shorter. Spectral FFT is opt-in; default size 4096 and half-size hop. `--window` and `--spectral-window` are independent."
        }
        "presets" => {
            "Inspect presets and generate IPA Formant Curves.\nUsage: functone presets list [--kind gm|percussion|source|effect] [--search TEXT] [--json]\n       functone presets info ID [--json]\n       functone presets preview ID [OPTIONS]\n       functone presets formant-curve --from source:IPA_PRESET --to source:IPA_PRESET [--transition-start RATIONAL] [--transition-end RATIONAL] --json\nDefaults: transition start=2/3, end=1/1. Outputs a JSON array for a Note formant_curve field. No project or file is modified."
        }
        "operations" => {
            "Inspect operations accepted by the Early CLI Project subset.\nUsage: functone operations list [--json]\n       functone operations info OPERATION [--json]"
        }
        "capabilities" => {
            "Describe implemented CLI capabilities.\nUsage: functone capabilities [--json]"
        }
        "schema" => {
            "Discover the supported Early CLI Project JSON Schema subset.\nUsage: functone schema list [--json]\n       functone schema project|graph|sequence"
        }
        "examples" => {
            "Discover and print complete embedded Project examples.\nUsage: functone examples list [--json]\n       functone examples show EXAMPLE-ID"
        }
        "init" => {
            "Create a renderable Project in the current directory.\nUsage: functone init [--template minimal|piano|jazz]\nDefault template: minimal; destination: ./functone.json. Existing files are protected."
        }
        "info" => {
            "Inspect WAV metadata and optional audio statistics.\nUsage: functone info [FILE] [--stats] [--json]\nDefault FILE=./functone.wav; stats report sample peak/RMS and counts; True Peak is not measured."
        }
        "render" => {
            "Alias for `functone project render`. Defaults to ./functone.json, Graph main, Output audio, PCM24, and the input filename with .wav extension. Use --format pcm16|pcm24, --stats, --json, `--cache-dir DIR [--cache-max-bytes N]`, `--plugin-bundle ID=PATH`, or --range START:END [--preview]."
        }
        "play" => {
            "Render a Project to a unique WAV in the playback cache and open it with a player.\nUsage: functone play [FILE] [--player COMMAND] [--play-cache-dir DIR] [--range START:END] [Render options]\n       functone play --cache-info [--play-cache-dir DIR]\n       functone play --cache-clear [--play-cache-dir DIR]\nDefaults: FILE=./functone.json, Graph=main, Output=audio, Resource Profile=standard. Player selection is --player, then FUNCTONE_PLAYER, then pw-play on Linux or afplay on macOS. Successful WAVs are retained after the player exits; every render gets a new file. --cache-info reports retained entries and bytes; --cache-clear deletes only recognized playback entries and may interrupt a player that still has a file open. Rendering uses the same implementation and options as `project render`; --json and explicit WAV output options are not supported."
        }
        "stems" => stems::usage(),
        "cache" => {
            "Manage the optional persistent Sequence Renderer cache.\nUsage: functone cache <info|prune|clear> --cache-dir DIR [--cache-max-bytes N] [--json]"
        }
        "validate" => {
            "Alias for `functone project validate`. Defaults to ./functone.json, Graph main, Output audio. Pass `--plugin-bundle ID=PATH` to authorize a referenced WASM Plugin Source in a feature-enabled Native build."
        }
        "limits" => {
            "Show effective Resource limits.\nUsage: functone limits [--profile standard|large|native_authoring|native_longform] [--limit KEY=VALUE]... [--json]"
        }
        "sine" => {
            "Render a standalone Sine to PCM24 WAV.\nUsage: functone sine HZ AMPLITUDE FRAMES RATE OUTPUT"
        }
        _ => {
            "Functone offline audio renderer\nUsage: functone <capabilities|schema|examples|init|render|play|stems|cache|plugin|validate|project|info|analyze|presets|operations|limits|sine> [OPTIONS]\n\nDefaults: Project ./functone.json; Graph main; Output audio; WAV output uses input filename with .wav extension; PCM24; info defaults to ./functone.wav. Resource Profile defaults to standard.\nQuick start: functone capabilities; functone examples show minimal; functone validate; functone render --stats; functone play; functone info --stats; functone analyze song.wav --window 1s --json.\nPersistent Sequence Renderer cache: add `--cache-dir DIR` to render, Node Output, Stem Render, or play; manage it with `functone cache info|prune|clear`.\nMIDI import: functone project import-midi song.mid --gm --sustain --pitch-bend --expression -o song.json. MIDI export: functone project export-midi song.json -o song.mid (strict by default; see the MIDI guide for explicit loss options).\nPlugin management: functone plugin install BUNDLE; functone plugin list; functone plugin verify ID. Native plugin smoke test: functone plugin inspect BUNDLE; functone plugin test BUNDLE --frames 48000 -o test.wav.\nTry `functone capabilities --help`, `functone schema --help`, `functone examples --help`, or `functone operations --help`."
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
        Some("analyze") => analyze::run(&args),
        Some("init") => init::run(&args),
        Some("capabilities") => capabilities::run(&args),
        Some("schema") => schema::run(&args),
        Some("examples") => examples::run(&args),
        Some("sine") => sine_command(&args),
        Some("stems") if args.get(1).is_some_and(|s| s == "analyze") => stems_analysis::run(&args),
        Some("stems") => stems::run(&args),
        Some("cache") => persistent_sequence_cache::run(&args),
        Some("plugin") => plugin::run(&args),
        Some("presets") if args.get(1).is_some_and(|s| s == "preview") => {
            preset_preview::run(&args)
        }
        Some("presets") if args.get(1).is_some_and(|s| s == "formant-curve") => {
            formant_curve::run(&args)
        }
        Some("presets") if args.iter().any(|a| a == "--help" || a == "-h") => {
            print_help("presets");
            Ok(())
        }
        Some("presets") => preset_catalog::run(&args),
        Some("operations") => operations::run(&args),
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

#[cfg(test)]
mod plugin_fuel_option_tests {
    use super::parse_project_options;

    fn parse(arguments: &[&str]) -> Result<super::ParsedProjectOptions, String> {
        let values = arguments
            .iter()
            .map(|value| (*value).to_owned())
            .collect::<Vec<_>>();
        parse_project_options(&values)
    }

    #[test]
    fn project_render_plugin_fuel_policy_defaults_and_overrides() {
        let defaults = parse(&[]).expect("defaults parse");
        assert_eq!(defaults.15.per_call, 10_000_000);

        let configured = parse(&[
            "--plugin-fuel-per-call",
            "100000000",
            "--plugin-fuel-per-note",
            "200000000",
            "--plugin-fuel-total",
            "300000000",
        ])
        .expect("configured policy parses");
        assert_eq!(configured.15.per_call, 100_000_000);
        assert_eq!(configured.15.per_instrument, 200_000_000);
        assert_eq!(configured.15.per_project, 300_000_000);
    }

    #[test]
    fn project_render_plugin_fuel_rejects_duplicate_and_malformed_options() {
        assert!(
            parse(&["--plugin-fuel-per-call", "1", "--plugin-fuel-per-call", "2"])
                .err()
                .expect("duplicate is rejected")
                .contains("may only be specified once")
        );
        assert!(
            parse(&["--plugin-fuel-total", "nope"])
                .err()
                .expect("malformed Fuel is rejected")
                .contains("positive u64")
        );
    }

    #[test]
    fn stateful_block_option_is_not_silently_accepted_by_legacy_cli_parser() {
        assert!(
            parse(&["--plugin-block-frames", "1024"])
                .err()
                .expect("v1 CLI parser must reject v2-only option")
                .contains("unknown project render option")
        );
    }
}
