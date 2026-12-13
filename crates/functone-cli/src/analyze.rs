use functone_analysis::time_domain::{
    AnalysisWindow, AudioStatistics, SignalStatistics, SilenceRegion, TimeDomainAnalysis,
    TimeDomainAnalysisError, analyze_time_domain,
};
use functone_core::{PcmFormat, WavInfo, decode_wav, inspect_wav};
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::Read,
    path::{Path, PathBuf},
};

const MAX_WAV_INPUT_BYTES: u64 = 64 * 1024 * 1024;
const MAX_ANALYSIS_CHANNEL_FRAMES: u64 = 16_000_000;
const MAX_ANALYSIS_CHANNELS: usize = 64;
const MAX_WINDOW_CHANNEL_RECORDS: usize = 32_768;

struct Options {
    path: PathBuf,
    range: Option<String>,
    window: Option<String>,
    silence_threshold_dbfs: f64,
    silence_threshold_text: String,
    minimum_duration: Option<String>,
}

#[derive(Debug)]
struct Failure {
    code: &'static str,
    message: String,
    resource: Option<(&'static str, u64, u64)>,
}

struct SuccessReportInput<'a> {
    path: &'a Path,
    sha256: &'a str,
    info: WavInfo,
    range: std::ops::Range<u64>,
    threshold_text: &'a str,
    minimum_text: &'a str,
    window_frames: Option<u64>,
    analysis: &'a TimeDomainAnalysis,
}

impl Failure {
    fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            resource: None,
        }
    }

    fn resource(resource: &'static str, used: u64, limit: u64) -> Self {
        Self {
            code: "analysis_resource_limit_exceeded",
            message: format!("Resource `{resource}` requires {used}; limit is {limit}"),
            resource: Some((resource, used, limit)),
        }
    }
}

impl From<String> for Failure {
    fn from(message: String) -> Self {
        Self::new("analysis_invalid_arguments", message)
    }
}

pub(crate) fn run(args: &[String]) -> Result<(), String> {
    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        print_help();
        return Ok(());
    }
    let json = args.iter().any(|arg| arg == "--json");
    match parse_options(args).and_then(analyze_file) {
        Ok(report) => {
            println!("{report}");
            Ok(())
        }
        Err(error) => {
            if json {
                println!("{}", failure_report(&error));
            }
            Err(error.message)
        }
    }
}

fn print_help() {
    println!(
        "Analyze a PCM16/PCM24 WAV without modifying it.\nUsage: functone analyze FILE [--range START:END] [--window LENGTH] [--silence-threshold-dbfs DB] [--min-silence-duration LENGTH] [--json]\nRange endpoints and lengths use decimal seconds (`1s`, `0.1s`) or integer frames (`48000f`). Ranges are half-open, use ties-to-even frame conversion, and must be inside the WAV. Windows are contiguous, non-overlapping, and the last may be shorter. Silence defaults: -60 dBFS and 100 ms."
    );
}

fn parse_options(args: &[String]) -> Result<Options, Failure> {
    if args.first().map(String::as_str) != Some("analyze") {
        return Err(Failure::new(
            "analysis_invalid_arguments",
            "expected `analyze` command",
        ));
    }
    let mut path = None;
    let mut json = false;
    let mut range = None;
    let mut window = None;
    let mut silence_threshold = None;
    let mut minimum_duration = None;
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--json" => {
                if json {
                    return Err(Failure::new(
                        "analysis_invalid_arguments",
                        "--json may only be specified once",
                    ));
                }
                json = true;
                i += 1;
            }
            "--range" => {
                let value = option_value(args, i, "--range")?;
                if range.replace(value.to_owned()).is_some() {
                    return Err(Failure::new(
                        "analysis_invalid_arguments",
                        "--range may only be specified once",
                    ));
                }
                i += 2;
            }
            "--window" => {
                let value = option_value(args, i, "--window")?;
                if window.replace(value.to_owned()).is_some() {
                    return Err(Failure::new(
                        "analysis_invalid_arguments",
                        "--window may only be specified once",
                    ));
                }
                i += 2;
            }
            "--silence-threshold-dbfs" => {
                let value = option_value(args, i, "--silence-threshold-dbfs")?;
                if silence_threshold.replace(value.to_owned()).is_some() {
                    return Err(Failure::new(
                        "analysis_invalid_arguments",
                        "--silence-threshold-dbfs may only be specified once",
                    ));
                }
                i += 2;
            }
            "--min-silence-duration" => {
                let value = option_value(args, i, "--min-silence-duration")?;
                if minimum_duration.replace(value.to_owned()).is_some() {
                    return Err(Failure::new(
                        "analysis_invalid_arguments",
                        "--min-silence-duration may only be specified once",
                    ));
                }
                i += 2;
            }
            option if option.starts_with('-') => {
                return Err(Failure::new(
                    "analysis_invalid_arguments",
                    format!("unknown analyze option `{option}`"),
                ));
            }
            value => {
                if path.replace(PathBuf::from(value)).is_some() {
                    return Err(Failure::new(
                        "analysis_invalid_arguments",
                        "analyze accepts one WAV input path",
                    ));
                }
                i += 1;
            }
        }
    }
    let path = path.ok_or_else(|| {
        Failure::new(
            "analysis_invalid_arguments",
            "analyze requires a WAV input path",
        )
    })?;
    let silence_threshold_text = silence_threshold.unwrap_or_else(|| "-60".to_owned());
    let silence_threshold_dbfs = silence_threshold_text.parse::<f64>().map_err(|_| {
        Failure::new(
            "analysis_invalid_silence_threshold",
            "silence threshold must be a finite dBFS number at or below 0",
        )
    })?;
    if !silence_threshold_dbfs.is_finite() || silence_threshold_dbfs > 0.0 {
        return Err(Failure::new(
            "analysis_invalid_silence_threshold",
            "silence threshold must be a finite dBFS number at or below 0",
        ));
    }
    Ok(Options {
        path,
        range,
        window,
        silence_threshold_dbfs,
        silence_threshold_text,
        minimum_duration,
    })
}

fn option_value<'a>(args: &'a [String], index: usize, name: &str) -> Result<&'a str, Failure> {
    args.get(index + 1).map(String::as_str).ok_or_else(|| {
        Failure::new(
            "analysis_invalid_arguments",
            format!("{name} requires a value"),
        )
    })
}

fn analyze_file(options: Options) -> Result<String, Failure> {
    let file = File::open(&options.path).map_err(|error| {
        Failure::new(
            "analysis_input_io_error",
            format!("cannot open WAV `{}`: {error}", options.path.display()),
        )
    })?;
    let file_length = file
        .metadata()
        .map_err(|error| {
            Failure::new(
                "analysis_input_io_error",
                format!("cannot inspect WAV `{}`: {error}", options.path.display()),
            )
        })?
        .len();
    if file_length > MAX_WAV_INPUT_BYTES {
        return Err(Failure::resource(
            "wav_input_bytes",
            file_length,
            MAX_WAV_INPUT_BYTES,
        ));
    }
    let capacity = usize::try_from(file_length)
        .map_err(|_| Failure::resource("wav_input_bytes", file_length, MAX_WAV_INPUT_BYTES))?;
    let mut bytes = Vec::with_capacity(capacity);
    file.take(MAX_WAV_INPUT_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| {
            Failure::new(
                "analysis_input_io_error",
                format!("cannot read WAV `{}`: {error}", options.path.display()),
            )
        })?;
    if bytes.len() as u64 > MAX_WAV_INPUT_BYTES {
        return Err(Failure::resource(
            "wav_input_bytes",
            bytes.len() as u64,
            MAX_WAV_INPUT_BYTES,
        ));
    }
    let info = inspect_wav(&bytes).map_err(wav_failure)?;
    if info.channels > MAX_ANALYSIS_CHANNELS {
        return Err(Failure::resource(
            "analysis_channels",
            info.channels as u64,
            MAX_ANALYSIS_CHANNELS as u64,
        ));
    }
    let channel_frames = u64::try_from(info.frames)
        .ok()
        .and_then(|frames| frames.checked_mul(info.channels as u64))
        .ok_or_else(|| {
            Failure::new(
                "analysis_resource_overflow",
                "WAV channel-frame count overflows",
            )
        })?;
    if channel_frames > MAX_ANALYSIS_CHANNEL_FRAMES {
        return Err(Failure::resource(
            "analysis_channel_frames",
            channel_frames,
            MAX_ANALYSIS_CHANNEL_FRAMES,
        ));
    }
    let total_frames = info.frames as u64;
    let sample_rate_hz = info.sample_rate.get();
    let range = match options.range.as_deref() {
        Some(spec) => {
            let parsed = crate::parse_frame_range(spec, sample_rate_hz)
                .map_err(|message| Failure::new("analysis_invalid_range", message))?;
            if parsed.end > total_frames {
                return Err(Failure::new(
                    "analysis_range_out_of_bounds",
                    format!(
                        "range ends at frame {}; WAV has {total_frames} frames",
                        parsed.end
                    ),
                ));
            }
            parsed.start..parsed.end
        }
        None => 0..total_frames,
    };
    let window_frames = options
        .window
        .as_deref()
        .map(|value| {
            let frames = crate::parse_range_endpoint(value, sample_rate_hz)
                .map_err(|message| Failure::new("analysis_invalid_window", message))?;
            if frames == 0 {
                return Err(Failure::new(
                    "analysis_invalid_window",
                    "window length resolves to zero frames",
                ));
            }
            Ok(frames)
        })
        .transpose()?;
    if let Some(window_frames) = window_frames {
        let range_frames = range.end - range.start;
        let window_count = if range_frames == 0 {
            0
        } else {
            1 + (range_frames - 1) / window_frames
        };
        let channel_records = usize::try_from(window_count)
            .ok()
            .and_then(|count| count.checked_mul(info.channels))
            .ok_or_else(|| {
                Failure::new(
                    "analysis_resource_overflow",
                    "window report dimensions overflow",
                )
            })?;
        if channel_records > MAX_WINDOW_CHANNEL_RECORDS {
            return Err(Failure::resource(
                "analysis_window_channel_records",
                channel_records as u64,
                MAX_WINDOW_CHANNEL_RECORDS as u64,
            ));
        }
    }
    let (minimum_frames, minimum_duration_text) = match options.minimum_duration.as_deref() {
        Some(value) => (
            parse_minimum_duration(value, sample_rate_hz)?,
            value.to_owned(),
        ),
        None => (
            u64::from(sample_rate_hz).div_ceil(10),
            "100ms (default)".to_owned(),
        ),
    };
    if minimum_frames == 0 {
        return Err(Failure::new(
            "analysis_invalid_silence_duration",
            "minimum silence duration must resolve to at least one frame",
        ));
    }
    // Header and requested-output limits are checked before the planar PCM allocation.
    let (audio, _, format) = decode_wav(&bytes).map_err(wav_failure)?;
    let analysis = analyze_time_domain(
        &audio,
        format,
        range.clone(),
        window_frames,
        options.silence_threshold_dbfs,
        minimum_frames,
    )
    .map_err(analysis_failure)?;
    let digest = format!("{:x}", Sha256::digest(&bytes));
    Ok(success_report(SuccessReportInput {
        path: &options.path,
        sha256: &digest,
        info,
        range,
        threshold_text: &options.silence_threshold_text,
        minimum_text: &minimum_duration_text,
        window_frames,
        analysis: &analysis,
    }))
}

fn parse_minimum_duration(value: &str, sample_rate: u32) -> Result<u64, Failure> {
    if let Some(frames) = value.strip_suffix('f') {
        let frames = frames.parse::<u64>().map_err(|_| {
            Failure::new(
                "analysis_invalid_silence_duration",
                "frame duration must be a nonnegative integer",
            )
        })?;
        return Ok(frames);
    }
    let seconds = value.strip_suffix('s').ok_or_else(|| {
        Failure::new(
            "analysis_invalid_silence_duration",
            "duration requires an `s` or `f` suffix",
        )
    })?;
    let (whole, fraction) = seconds.split_once('.').unwrap_or((seconds, ""));
    if whole.is_empty()
        || whole.starts_with(['-', '+'])
        || !whole.bytes().all(|byte| byte.is_ascii_digit())
        || fraction.len() > 9
        || !fraction.bytes().all(|byte| byte.is_ascii_digit())
    {
        return Err(Failure::new(
            "analysis_invalid_silence_duration",
            format!("invalid duration `{value}`"),
        ));
    }
    let scale = 10_u128.checked_pow(fraction.len() as u32).ok_or_else(|| {
        Failure::new(
            "analysis_invalid_silence_duration",
            "duration precision is too large",
        )
    })?;
    let whole = whole
        .parse::<u128>()
        .map_err(|_| Failure::new("analysis_invalid_silence_duration", "duration is too large"))?;
    let fraction = if fraction.is_empty() {
        0
    } else {
        fraction.parse::<u128>().map_err(|_| {
            Failure::new(
                "analysis_invalid_silence_duration",
                "invalid fractional duration",
            )
        })?
    };
    let numerator = whole
        .checked_mul(scale)
        .and_then(|v| v.checked_add(fraction))
        .and_then(|v| v.checked_mul(u128::from(sample_rate)))
        .ok_or_else(|| {
            Failure::new(
                "analysis_invalid_silence_duration",
                "duration overflows frame arithmetic",
            )
        })?;
    let frames = numerator.div_ceil(scale);
    u64::try_from(frames).map_err(|_| {
        Failure::new(
            "analysis_invalid_silence_duration",
            "duration exceeds supported frame range",
        )
    })
}

fn wav_failure(error: functone_core::WavError) -> Failure {
    match error {
        functone_core::WavError::UnsupportedFormat => Failure::new(
            "analysis_unsupported_wav",
            format!("unsupported WAV encoding: {error}"),
        ),
        _ => Failure::new(
            "analysis_invalid_wav",
            format!("invalid WAV input: {error}"),
        ),
    }
}

fn analysis_failure(error: TimeDomainAnalysisError) -> Failure {
    match error {
        TimeDomainAnalysisError::RangeOutOfBounds => Failure::new(
            "analysis_range_out_of_bounds",
            "analysis range is outside the WAV",
        ),
        TimeDomainAnalysisError::InvalidWindowLength => {
            Failure::new("analysis_invalid_window", "window length must be positive")
        }
        TimeDomainAnalysisError::InvalidSilenceThreshold => Failure::new(
            "analysis_invalid_silence_threshold",
            "silence threshold must be finite and at or below 0 dBFS",
        ),
        TimeDomainAnalysisError::InvalidMinimumSilenceDuration => Failure::new(
            "analysis_invalid_silence_duration",
            "minimum silence duration must be positive",
        ),
        TimeDomainAnalysisError::TooManyWindows => {
            Failure::resource("analysis_windows", 4_097, 4_096)
        }
        TimeDomainAnalysisError::TooManyExactSilenceRegions => {
            Failure::resource("exact_silence_regions", 4_097, 4_096)
        }
        TimeDomainAnalysisError::TooManyThresholdSilenceRegions => {
            Failure::resource("threshold_silence_regions", 4_097, 4_096)
        }
        TimeDomainAnalysisError::ArithmeticOverflow => Failure::new(
            "analysis_resource_overflow",
            "time-domain analysis arithmetic overflow",
        ),
    }
}

fn success_report(report: SuccessReportInput<'_>) -> String {
    let SuccessReportInput {
        path,
        sha256,
        info,
        range,
        threshold_text,
        minimum_text,
        window_frames,
        analysis,
    } = report;
    let sample_rate = info.sample_rate.get();
    let start_seconds = range.start as f64 / f64::from(sample_rate);
    let end_seconds = range.end as f64 / f64::from(sample_rate);
    let stats = &analysis.statistics;
    format!(
        "{{\"analysis_report_version\":1,\"status\":\"success\",\"source\":{{\"kind\":\"wav\",\"path\":{},\"sha256\":{},\"sample_rate\":{},\"channel_count\":{},\"encoding\":{},\"total_frames\":{}}},\"selection\":{{\"start_frame\":{},\"end_frame\":{},\"frame_count\":{},\"start_seconds\":{},\"end_seconds\":{}}},\"method\":{{\"method_version\":1,\"sample_domain\":\"decoded_q4_28\",\"normalized_reference\":\"1.0 equals 0 dBFS; values above 1.0 are reported above 0 dBFS\",\"window_frames\":{},\"window_partition\":\"non-overlapping from range start; final partial window uses available frames without zero padding\",\"silence_threshold_dbfs\":{},\"silence_threshold_raw_q4_28\":{},\"silence_threshold_effective_linear\":{},\"silence_threshold_rounding\":\"nearest ties-to-even Q4.28 magnitude\",\"minimum_silence_duration_requested\":{},\"minimum_silence_frames\":{},\"minimum_silence_seconds_rounding\":\"ceil to avoid accepting a region shorter than requested\",\"silence_minimum_applies_to\":[\"exact\",\"threshold\"]}},\"summary\":{},\"channels\":{},\"silence\":{{\"exact_regions\":{},\"threshold_regions\":{}}},\"windows\":{},\"diagnostics\":[]}}",
        crate::json_string(&path.to_string_lossy()),
        crate::json_string(sha256),
        info.sample_rate.get(),
        info.channels,
        crate::json_string(match info.format {
            PcmFormat::Pcm16 => "PCM16",
            PcmFormat::Pcm24 => "PCM24",
        }),
        info.frames,
        range.start,
        range.end,
        range.end - range.start,
        json_number(start_seconds),
        json_number(end_seconds),
        window_frames.map_or_else(|| "null".to_owned(), |value| value.to_string()),
        json_number(threshold_text.parse::<f64>().unwrap_or(-60.0)),
        analysis.silence_threshold_raw,
        json_number(analysis.silence_threshold_linear),
        crate::json_string(minimum_text),
        analysis.minimum_silence_frames,
        audio_statistics_json(stats),
        channel_statistics_json(stats),
        regions_json(&analysis.exact_silence, sample_rate),
        regions_json(&analysis.threshold_silence, sample_rate),
        windows_json(&analysis.windows, sample_rate),
    )
}

fn audio_statistics_json(stats: &AudioStatistics) -> String {
    format!(
        "{{\"frame_count\":{},\"sample_count\":{},\"statistics\":{},\"lr_correlation_coefficient\":{},\"lr_rms_balance_db\":{}}}",
        stats.frame_count,
        stats.sample_count,
        signal_statistics_json(&stats.statistics),
        json_optional(stats.lr_correlation_coefficient),
        json_optional(stats.lr_rms_balance_db),
    )
}

fn channel_statistics_json(stats: &AudioStatistics) -> String {
    format!(
        "[{}]",
        stats
            .channels
            .iter()
            .map(|channel| format!(
                "{{\"channel\":{},\"statistics\":{}}}",
                channel.channel,
                signal_statistics_json(&channel.statistics)
            ))
            .collect::<Vec<_>>()
            .join(",")
    )
}

fn signal_statistics_json(stats: &SignalStatistics) -> String {
    format!(
        "{{\"sample_count\":{},\"minimum_raw_q4_28\":{},\"maximum_raw_q4_28\":{},\"minimum\":{},\"maximum\":{},\"absolute_peak_raw_q4_28\":{},\"peak\":{},\"peak_dbfs\":{},\"peak_frame\":{},\"peak_channel\":{},\"rms\":{},\"rms_dbfs\":{},\"dc_offset\":{},\"crest_factor\":{},\"crest_factor_db\":{},\"full_scale_count\":{}}}",
        stats.sample_count,
        json_option(stats.minimum_raw),
        json_option(stats.maximum_raw),
        json_optional(stats.minimum),
        json_optional(stats.maximum),
        json_option(stats.absolute_peak_raw),
        json_optional(stats.peak),
        json_optional(stats.peak_dbfs),
        json_option(stats.peak_frame),
        json_option(stats.peak_channel),
        json_optional(stats.rms),
        json_optional(stats.rms_dbfs),
        json_optional(stats.dc_offset),
        json_optional(stats.crest_factor),
        json_optional(stats.crest_factor_db),
        stats.full_scale_count,
    )
}

fn regions_json(regions: &[SilenceRegion], sample_rate: u32) -> String {
    format!("[{}]", regions.iter().map(|region| format!(
        "{{\"start_frame\":{},\"end_frame\":{},\"duration_frames\":{},\"start_seconds\":{},\"end_seconds\":{},\"duration_seconds\":{}}}",
        region.start_frame,
        region.end_frame,
        region.end_frame - region.start_frame,
        json_number(region.start_frame as f64 / f64::from(sample_rate)),
        json_number(region.end_frame as f64 / f64::from(sample_rate)),
        json_number((region.end_frame - region.start_frame) as f64 / f64::from(sample_rate)),
    )).collect::<Vec<_>>().join(","))
}

fn windows_json(windows: &[AnalysisWindow], sample_rate: u32) -> String {
    format!("[{}]", windows.iter().map(|window| format!(
        "{{\"start_frame\":{},\"end_frame\":{},\"frame_count\":{},\"start_seconds\":{},\"end_seconds\":{},\"statistics\":{},\"channels\":{}}}",
        window.start_frame,
        window.end_frame,
        window.end_frame - window.start_frame,
        json_number(window.start_frame as f64 / f64::from(sample_rate)),
        json_number(window.end_frame as f64 / f64::from(sample_rate)),
        audio_statistics_json(&window.statistics),
        channel_statistics_json(&window.statistics),
    )).collect::<Vec<_>>().join(","))
}

fn json_option<T: ToString>(value: Option<T>) -> String {
    value.map_or_else(|| "null".to_owned(), |value| value.to_string())
}

fn json_optional(value: Option<f64>) -> String {
    value
        .filter(|value| value.is_finite())
        .map_or_else(|| "null".to_owned(), json_number)
}

fn json_number(value: f64) -> String {
    if !value.is_finite() {
        return "null".to_owned();
    }
    let mut text = format!("{value:.10}");
    while text.contains('.') && text.ends_with('0') {
        text.pop();
    }
    if text.ends_with('.') {
        text.pop();
    }
    text
}

fn failure_report(error: &Failure) -> String {
    let details = match error.resource {
        Some((resource, used, limit)) => format!(
            "{{\"resource\":{},\"used\":{},\"limit\":{}}}",
            crate::json_string(resource),
            used,
            limit,
        ),
        None => "{}".to_owned(),
    };
    format!(
        "{{\"analysis_report_version\":1,\"status\":\"failed\",\"source\":null,\"selection\":null,\"method\":null,\"summary\":null,\"channels\":[],\"silence\":null,\"windows\":[],\"diagnostics\":[{{\"code\":{},\"severity\":\"error\",\"stage\":\"input\",\"message\":{},\"details\":{details}}}]}}",
        crate::json_string(error.code),
        crate::json_string(&error.message),
    )
}

#[cfg(test)]
mod tests {
    use super::parse_minimum_duration;

    #[test]
    fn minimum_duration_seconds_round_up_and_frame_counts_are_exact() {
        assert_eq!(parse_minimum_duration("0.000001s", 48_000).unwrap(), 1);
        assert_eq!(parse_minimum_duration("48000f", 48_000).unwrap(), 48_000);
        assert!(parse_minimum_duration("-1s", 48_000).is_err());
        assert!(parse_minimum_duration("1", 48_000).is_err());
    }
}
