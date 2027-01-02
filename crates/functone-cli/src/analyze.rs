use functone_analysis::loudness::{
    AnalysisResult as LoudnessTruePeakAnalysis, LoudnessResult, LoudnessStatus,
    MAX_TEMPORAL_LOUDNESS_RECORDS, MAX_TRUE_PEAK_WORK_ESTIMATE, SUPPORTED_SAMPLE_RATES,
    analyze as analyze_loudness_true_peak, estimate_temporal_rows, estimate_true_peak_work,
};
use functone_analysis::spectral::{
    BandPower, ChannelSpectrum, DEFAULT_FFT_SIZE, DEFAULT_PEAK_COUNT, MAX_FFT_SIZE, MAX_PEAK_COUNT,
    MIN_FFT_SIZE, SpectralAnalysis, SpectralError, SpectralExtras, SpectralFeatureAnalysis,
    SpectralFeatures, SpectralFluxSummary, SpectralOptions, SpectralPeak, TemporalChannelSpectrum,
    TemporalDetail, TemporalSpectrumAnalysis, TemporalSpectrumRow, analyze_spectral_extended,
    estimate_spectral_work, estimate_temporal_report,
};
use functone_analysis::time_domain::{
    AnalysisWindow, AudioStatistics, SignalStatistics, SilenceRegion, TimeDomainAnalysis,
    TimeDomainAnalysisError, analyze_time_domain,
};
use functone_core::{PcmFormat, WavInfo, decode_wav_range, inspect_wav};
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
    spectral: bool,
    fft_size: Option<usize>,
    fft_hop: Option<usize>,
    spectral_peaks: Option<usize>,
    spectrum_bins: bool,
    spectral_features: bool,
    spectral_window: Option<String>,
    spectral_detail: TemporalDetail,
    loudness: bool,
    true_peak: bool,
    loudness_step: Option<String>,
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
    spectral: Option<&'a SpectralAnalysis>,
    loudness_true_peak: Option<&'a LoudnessTruePeakAnalysis>,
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
    let spectral_requested = args.iter().any(|arg| arg == "--spectral");
    let loudness_requested = args.iter().any(|arg| arg == "--loudness");
    let true_peak_requested = args.iter().any(|arg| arg == "--true-peak");
    match parse_options(args).and_then(analyze_file) {
        Ok(report) => {
            println!("{report}");
            Ok(())
        }
        Err(error) => {
            if json {
                println!(
                    "{}",
                    failure_report(
                        &error,
                        spectral_requested,
                        loudness_requested,
                        true_peak_requested
                    )
                );
            }
            Err(error.message)
        }
    }
}

fn print_help() {
    println!(
        "Analyze a PCM16/PCM24 WAV without modifying it.\nUsage: functone analyze FILE [--range START:END] [--window LENGTH] [--silence-threshold-dbfs DB] [--min-silence-duration LENGTH] [--spectral [--fft-size N] [--fft-hop N] [--spectral-peaks N] [--spectrum-bins] [--spectral-features] [--spectral-window LENGTH [--spectral-detail compact|detailed]]] [--loudness [--loudness-step LENGTH]] [--true-peak] [--json]\nRange endpoints and lengths use decimal seconds (`1s`, `0.1s`) or integer frames (`48000f`). Ranges are half-open, use ties-to-even frame conversion, and must be inside the WAV. Time-domain --window, spectral --spectral-window, and loudness --loudness-step are independent. Loudness and True Peak support 44.1/48/88.2/96 kHz; Loudness requires mono or stereo."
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
    let mut spectral = false;
    let mut fft_size = None;
    let mut fft_hop = None;
    let mut spectral_peaks = None;
    let mut spectrum_bins = false;
    let mut spectral_features = false;
    let mut spectral_window = None;
    let mut spectral_detail = None;
    let mut loudness = false;
    let mut true_peak = false;
    let mut loudness_step = None;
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
            "--spectral" => {
                if spectral {
                    return Err(Failure::new(
                        "analysis_invalid_arguments",
                        "--spectral may only be specified once",
                    ));
                }
                spectral = true;
                i += 1;
            }
            "--fft-size" => {
                let value = option_value(args, i, "--fft-size")?;
                if fft_size
                    .replace(value.parse::<usize>().map_err(|_| {
                        Failure::new("analysis_invalid_fft_size", "FFT size must be an integer")
                    })?)
                    .is_some()
                {
                    return Err(Failure::new(
                        "analysis_invalid_arguments",
                        "--fft-size may only be specified once",
                    ));
                }
                i += 2;
            }
            "--fft-hop" => {
                let value = option_value(args, i, "--fft-hop")?;
                if fft_hop
                    .replace(value.parse::<usize>().map_err(|_| {
                        Failure::new("analysis_invalid_fft_hop", "FFT hop must be an integer")
                    })?)
                    .is_some()
                {
                    return Err(Failure::new(
                        "analysis_invalid_arguments",
                        "--fft-hop may only be specified once",
                    ));
                }
                i += 2;
            }
            "--spectral-peaks" => {
                let value = option_value(args, i, "--spectral-peaks")?;
                if spectral_peaks
                    .replace(value.parse::<usize>().map_err(|_| {
                        Failure::new(
                            "analysis_invalid_spectral_peak_count",
                            "spectral peak count must be an integer",
                        )
                    })?)
                    .is_some()
                {
                    return Err(Failure::new(
                        "analysis_invalid_arguments",
                        "--spectral-peaks may only be specified once",
                    ));
                }
                i += 2;
            }
            "--spectrum-bins" => {
                if spectrum_bins {
                    return Err(Failure::new(
                        "analysis_invalid_arguments",
                        "--spectrum-bins may only be specified once",
                    ));
                }
                spectrum_bins = true;
                i += 1;
            }
            "--spectral-features" => {
                if spectral_features {
                    return Err(Failure::new(
                        "analysis_invalid_arguments",
                        "--spectral-features may only be specified once",
                    ));
                }
                spectral_features = true;
                i += 1;
            }
            "--spectral-window" => {
                let value = option_value(args, i, "--spectral-window")?;
                if spectral_window.replace(value.to_owned()).is_some() {
                    return Err(Failure::new(
                        "analysis_invalid_arguments",
                        "--spectral-window may only be specified once",
                    ));
                }
                i += 2;
            }
            "--spectral-detail" => {
                let value = option_value(args, i, "--spectral-detail")?;
                let detail = match value {
                    "compact" => TemporalDetail::Compact,
                    "detailed" => TemporalDetail::Detailed,
                    _ => {
                        return Err(Failure::new(
                            "analysis_invalid_spectral_detail",
                            "spectral detail must be `compact` or `detailed`",
                        ));
                    }
                };
                if spectral_detail.replace(detail).is_some() {
                    return Err(Failure::new(
                        "analysis_invalid_arguments",
                        "--spectral-detail may only be specified once",
                    ));
                }
                i += 2;
            }
            "--loudness" => {
                if loudness {
                    return Err(Failure::new(
                        "analysis_invalid_arguments",
                        "--loudness may only be specified once",
                    ));
                }
                loudness = true;
                i += 1;
            }
            "--true-peak" => {
                if true_peak {
                    return Err(Failure::new(
                        "analysis_invalid_arguments",
                        "--true-peak may only be specified once",
                    ));
                }
                true_peak = true;
                i += 1;
            }
            "--loudness-step" => {
                let value = option_value(args, i, "--loudness-step")?;
                if loudness_step.replace(value.to_owned()).is_some() {
                    return Err(Failure::new(
                        "analysis_invalid_arguments",
                        "--loudness-step may only be specified once",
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
    let spectral_extras_requested = spectral_features || spectral_window.is_some();
    if !spectral
        && (fft_size.is_some()
            || fft_hop.is_some()
            || spectral_peaks.is_some()
            || spectrum_bins
            || spectral_extras_requested
            || spectral_detail.is_some())
    {
        return Err(Failure::new(
            "analysis_spectral_option_requires_spectral",
            "FFT options require --spectral",
        ));
    }
    if spectral_detail.is_some() && spectral_window.is_none() {
        return Err(Failure::new(
            "analysis_spectral_detail_requires_window",
            "--spectral-detail requires --spectral-window",
        ));
    }
    if loudness_step.is_some() && !loudness {
        return Err(Failure::new(
            "analysis_loudness_step_requires_loudness",
            "--loudness-step requires --loudness",
        ));
    }
    if fft_size.is_some_and(|size| {
        !(MIN_FFT_SIZE..=MAX_FFT_SIZE).contains(&size) || !size.is_power_of_two()
    }) {
        return Err(Failure::new(
            "analysis_invalid_fft_size",
            format!("FFT size must be a power of two from {MIN_FFT_SIZE} through {MAX_FFT_SIZE}"),
        ));
    }
    if spectral_peaks.is_some_and(|count| count > MAX_PEAK_COUNT) {
        return Err(Failure::new(
            "analysis_invalid_spectral_peak_count",
            format!("spectral peak count must be 0 through {MAX_PEAK_COUNT}"),
        ));
    }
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
        spectral,
        fft_size,
        fft_hop,
        spectral_peaks,
        spectrum_bins,
        spectral_features,
        spectral_window,
        spectral_detail: spectral_detail.unwrap_or(TemporalDetail::Compact),
        loudness,
        true_peak,
        loudness_step,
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
    let _phase = crate::profile::scope("wav_input_read");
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
    drop(_phase);
    analyze_bytes(options, &bytes)
}

/// Run the existing WAV analysis pipeline against already-read, bounded bytes.
/// This is shared by `analyze` and the stem analysis workflow so the latter
/// does not need to spawn one CLI process per artifact.
pub(crate) fn analyze_wav_bytes(
    path: &Path,
    bytes: &[u8],
    analysis_args: &[String],
) -> Result<String, String> {
    let mut args = vec!["analyze".to_owned(), path.to_string_lossy().into_owned()];
    args.extend(analysis_args.iter().cloned());
    let options = parse_options(&args).map_err(|failure| failure.message)?;
    analyze_bytes(options, bytes).map_err(|failure| failure.message)
}

/// Analyze an unencoded Q4.28 Node Tap. Values are passed straight to the
/// time-domain and spectral cores; no PCM clamp or normalization is applied.
#[cfg(test)]
pub(crate) fn analyze_internal_buffer(
    audio: &functone_core::AudioBuffer,
    sample_rate_hz: u32,
    origin_frame: u64,
    selected: std::ops::Range<u64>,
    options_args: &[String],
) -> Result<String, String> {
    if options_args.iter().any(|arg| {
        matches!(
            arg.as_str(),
            "--loudness" | "--true-peak" | "--loudness-step"
        )
    }) {
        return Err("internal_q4_28 Loudness and True Peak are unsupported: the current meter contract is validated for decoded PCM-range inputs; no clamping is performed".into());
    }
    if options_args.iter().any(|arg| arg == "--range") {
        return Err("stems render analysis uses the rendered output range; an additional analysis --range is not supported".into());
    }
    let mut args = vec!["analyze".to_owned(), "<internal-node-output>".to_owned()];
    args.extend(options_args.iter().cloned());
    let options = parse_options(&args).map_err(|e| e.message)?;
    let total_frames = audio.frame_count() as u64;
    let channels = audio.channel_count();
    if selected.start >= selected.end || selected.end > total_frames {
        return Err(format!(
            "internal analysis range [{}, {}) is outside the Node Output of {total_frames} frames",
            selected.start, selected.end
        ));
    }
    let frames = selected.end - selected.start;
    let channel_frames = frames
        .checked_mul(channels as u64)
        .ok_or("internal channel-frame count overflow")?;
    if channels > MAX_ANALYSIS_CHANNELS {
        return Err(format!(
            "Resource limit exceeded: analysis_channels requires {channels} (limit {MAX_ANALYSIS_CHANNELS})"
        ));
    }
    if channel_frames > MAX_ANALYSIS_CHANNEL_FRAMES {
        return Err(format!(
            "Resource limit exceeded: analysis_channel_frames requires {channel_frames} (limit {MAX_ANALYSIS_CHANNEL_FRAMES})"
        ));
    }
    let range = selected.clone();
    let window_frames = options
        .window
        .as_deref()
        .map(|v| crate::parse_range_endpoint(v, sample_rate_hz).map_err(|m| m.to_owned()))
        .transpose()?;
    if window_frames == Some(0) {
        return Err("window length resolves to zero frames".into());
    }
    let min_frames = options
        .minimum_duration
        .as_deref()
        .map(|v| parse_minimum_duration(v, sample_rate_hz).map_err(|e| e.message))
        .transpose()?
        .unwrap_or(u64::from(sample_rate_hz).div_ceil(10));
    let _phase = crate::profile::scope_units("time_domain_analysis", channel_frames);
    let analysis = analyze_time_domain(
        audio,
        PcmFormat::Pcm24,
        range.clone(),
        window_frames,
        options.silence_threshold_dbfs,
        min_frames,
    )
    .map_err(|e| analysis_failure(e).message)?;
    drop(_phase);
    let spectral = if options.spectral {
        let size = options.fft_size.unwrap_or(DEFAULT_FFT_SIZE);
        let spectral_options = SpectralOptions {
            fft_size: size,
            hop_frames: options.fft_hop.unwrap_or(size / 2),
            peak_count: options.spectral_peaks.unwrap_or(DEFAULT_PEAK_COUNT),
            include_bins: options.spectrum_bins,
        };
        let work = estimate_spectral_work(frames, sample_rate_hz, channels, spectral_options)
            .map_err(|error| spectral_failure(error).message)?;
        if work.work_estimate > 250_000_000 {
            return Err(format!(
                "Resource limit exceeded: spectral_work_estimate requires {} (limit 250000000)",
                work.work_estimate
            ));
        }
        if let Some(interval) = options.spectral_window.as_deref() {
            let interval = crate::parse_range_endpoint(interval, sample_rate_hz)?;
            if interval == 0 {
                return Err("spectral interval must resolve to at least one frame".into());
            }
            estimate_temporal_report(
                frames,
                channels,
                interval,
                work.fft_window_count,
                size,
                options.spectral_detail,
            )
            .map_err(|error| spectral_failure(error).message)?;
        }
        let _phase = crate::profile::scope_units("spectral_analysis", channel_frames);
        let result = Some(
            analyze_spectral_extended(
                audio,
                range.clone(),
                sample_rate_hz,
                spectral_options,
                SpectralExtras {
                    include_features: options.spectral_features
                        || options.spectral_window.is_some(),
                    temporal_interval_frames: options
                        .spectral_window
                        .as_deref()
                        .map(|v| crate::parse_range_endpoint(v, sample_rate_hz))
                        .transpose()
                        .map_err(|e| e.to_owned())?,
                    temporal_detail: options.spectral_detail,
                },
            )
            .map_err(|e| spectral_failure(e).message)?,
        );
        drop(_phase);
        result
    } else {
        None
    };
    let mut summary_json = audio_statistics_json(&analysis.statistics);
    let mut channels_json = channel_statistics_json(&analysis.statistics);
    replace_json_number_with_null(&mut summary_json, "full_scale_count");
    replace_json_number_with_null(&mut channels_json, "full_scale_count");
    let node_start = origin_frame
        .checked_add(selected.start)
        .ok_or("internal frame mapping overflow")?;
    let node_end = origin_frame
        .checked_add(selected.end)
        .ok_or("internal frame mapping overflow")?;
    let minimum_text = options
        .minimum_duration
        .as_deref()
        .unwrap_or("100ms (default)");
    let report = format!(
        "{{\"analysis_report_version\":1,\"status\":\"success\",\"analysis_domain\":\"internal_q4_28\",\"source\":{{\"kind\":\"internal_q4_28\",\"sample_rate\":{sample_rate_hz},\"channel_count\":{channels},\"total_frames\":{total_frames},\"origin_frame\":{origin_frame},\"wav_sha256\":null}},\"selection\":{{\"start_frame\":{},\"end_frame\":{},\"frame_count\":{frames},\"start_seconds\":{},\"end_seconds\":{}}},\"timeline_mapping\":{{\"node_start_frame\":{node_start},\"node_end_frame\":{node_end},\"half_open\":true}},\"method\":{{\"method_version\":1,\"sample_domain\":\"signed_q4_28_raw\",\"normalized_reference\":\"Q28_SCALE equals 1.0; values above 1.0 remain unclamped and may exceed 0 dBFS\",\"window_frames\":{},\"window_partition\":\"non-overlapping from range start; final partial window uses available frames without zero padding\",\"silence_threshold_dbfs\":{},\"silence_threshold_raw_q4_28\":{},\"silence_threshold_effective_linear\":{},\"silence_threshold_rounding\":\"nearest ties-to-even Q4.28 magnitude\",\"minimum_silence_duration_requested\":{},\"minimum_silence_frames\":{},\"full_scale_count\":null,\"full_scale_count_status\":\"not_applicable_without_pcm_encoding\"}},\"summary\":{},\"channels\":{},\"silence\":{{\"exact_regions\":{},\"threshold_regions\":{}}},\"windows\":{}{} ,\"diagnostics\":[]}}",
        selected.start,
        selected.end,
        json_number(selected.start as f64 / f64::from(sample_rate_hz)),
        json_number(selected.end as f64 / f64::from(sample_rate_hz)),
        window_frames.map_or_else(|| "null".into(), |v| v.to_string()),
        json_number(options.silence_threshold_dbfs),
        analysis.silence_threshold_raw,
        json_number(analysis.silence_threshold_linear),
        crate::json_string(minimum_text),
        analysis.minimum_silence_frames,
        summary_json,
        channels_json,
        regions_json(&analysis.exact_silence, sample_rate_hz),
        regions_json(&analysis.threshold_silence, sample_rate_hz),
        windows_json(&analysis.windows, sample_rate_hz),
        spectral.map_or_else(String::new, |value| format!(
            ",\"spectral\":{}",
            spectral_json(&value, sample_rate_hz)
        ))
    );
    // Keep a stable non-WAV source identity; the internal signal has no PCM
    // encoding or WAV content hash to report.
    if !(node_start as f64 / f64::from(sample_rate_hz)).is_finite() {
        return Err("internal frame mapping is not finite".into());
    }
    Ok(report)
}

#[cfg(test)]
fn replace_json_number_with_null(json: &mut String, key: &str) {
    let token = format!("\"{key}\":");
    let mut search = 0;
    while let Some(relative) = json[search..].find(&token) {
        let start = search + relative + token.len();
        let mut end = start;
        while end < json.len()
            && (json.as_bytes()[end].is_ascii_digit() || json.as_bytes()[end] == b'.')
        {
            end += 1;
        }
        json.replace_range(start..end, "null");
        search = start + 4;
    }
}

fn analyze_bytes(options: Options, bytes: &[u8]) -> Result<String, Failure> {
    if bytes.len() as u64 > MAX_WAV_INPUT_BYTES {
        return Err(Failure::resource(
            "wav_input_bytes",
            bytes.len() as u64,
            MAX_WAV_INPUT_BYTES,
        ));
    }
    let _phase = crate::profile::scope("wav_header_inspect");
    let info = inspect_wav(bytes).map_err(wav_failure)?;
    drop(_phase);
    if info.channels > MAX_ANALYSIS_CHANNELS {
        return Err(Failure::resource(
            "analysis_channels",
            info.channels as u64,
            MAX_ANALYSIS_CHANNELS as u64,
        ));
    }
    let total_frames = u64::try_from(info.frames).map_err(|_| {
        Failure::new(
            "analysis_resource_overflow",
            "WAV frame count exceeds the supported frame range",
        )
    })?;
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
    let selected_frames = range.end.checked_sub(range.start).ok_or_else(|| {
        Failure::new(
            "analysis_invalid_range",
            "analysis range arithmetic underflow",
        )
    })?;
    let channel_frames = selected_frames
        .checked_mul(u64::try_from(info.channels).map_err(|_| {
            Failure::new(
                "analysis_resource_overflow",
                "WAV channel count exceeds the supported range",
            )
        })?)
        .ok_or_else(|| {
            Failure::new(
                "analysis_resource_overflow",
                "selected WAV channel-frame count overflows",
            )
        })?;
    if channel_frames > MAX_ANALYSIS_CHANNEL_FRAMES {
        return Err(Failure::resource(
            "analysis_channel_frames",
            channel_frames,
            MAX_ANALYSIS_CHANNEL_FRAMES,
        ));
    }
    let loudness_step_frames = options
        .loudness_step
        .as_deref()
        .map(|value| {
            let frames = crate::parse_range_endpoint(value, sample_rate_hz)
                .map_err(|message| Failure::new("analysis_invalid_loudness_step", message))?;
            if frames == 0 {
                return Err(Failure::new(
                    "analysis_invalid_loudness_step",
                    "loudness step must resolve to a positive frame count",
                ));
            }
            Ok(frames)
        })
        .transpose()?;
    if (options.loudness || options.true_peak) && !SUPPORTED_SAMPLE_RATES.contains(&sample_rate_hz)
    {
        return Err(Failure::new(
            "analysis_unsupported_loudness_sample_rate",
            format!(
                "Loudness/True Peak support sample rates {SUPPORTED_SAMPLE_RATES:?}; WAV is {sample_rate_hz} Hz"
            ),
        ));
    }
    if options.loudness && !matches!(info.channels, 1 | 2) {
        return Err(Failure::new(
            "analysis_unsupported_loudness_channel_layout",
            "Loudness requires mono or stereo; multichannel WAV layout is not inferred",
        ));
    }
    if let Some(step) = loudness_step_frames {
        let range_frames = range.end - range.start;
        let rows = estimate_temporal_rows(range_frames, sample_rate_hz, Some(step))
            .map_err(loudness_failure)?;
        if rows > MAX_TEMPORAL_LOUDNESS_RECORDS {
            return Err(Failure::resource(
                "loudness_temporal_records",
                rows,
                MAX_TEMPORAL_LOUDNESS_RECORDS,
            ));
        }
    }
    if options.true_peak {
        let work = estimate_true_peak_work(range.end - range.start, info.channels, sample_rate_hz)
            .map_err(loudness_failure)?;
        if work > MAX_TRUE_PEAK_WORK_ESTIMATE {
            return Err(Failure::resource(
                "true_peak_work_estimate",
                work,
                MAX_TRUE_PEAK_WORK_ESTIMATE,
            ));
        }
    }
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
    let spectral_options = options.spectral.then(|| {
        let fft_size = options.fft_size.unwrap_or(DEFAULT_FFT_SIZE);
        SpectralOptions {
            fft_size,
            hop_frames: options.fft_hop.unwrap_or(fft_size / 2),
            peak_count: options.spectral_peaks.unwrap_or(DEFAULT_PEAK_COUNT),
            include_bins: options.spectrum_bins,
        }
    });
    let spectral_window_frames = options
        .spectral_window
        .as_deref()
        .map(|value| {
            let frames = crate::parse_range_endpoint(value, sample_rate_hz)
                .map_err(|message| Failure::new("analysis_invalid_spectral_window", message))?;
            if frames == 0 {
                return Err(Failure::new(
                    "analysis_invalid_spectral_window",
                    "spectral interval must resolve to at least one frame",
                ));
            }
            Ok(frames)
        })
        .transpose()?;
    let spectral_extras = SpectralExtras {
        include_features: options.spectral_features || spectral_window_frames.is_some(),
        temporal_interval_frames: spectral_window_frames,
        temporal_detail: options.spectral_detail,
    };
    if let Some(spectral_options) = spectral_options {
        let spectral_estimate = estimate_spectral_work(
            range.end - range.start,
            sample_rate_hz,
            info.channels,
            spectral_options,
        )
        .map_err(spectral_failure)?;
        if let Some(interval_frames) = spectral_window_frames {
            estimate_temporal_report(
                range.end - range.start,
                info.channels,
                interval_frames,
                spectral_estimate.fft_window_count,
                spectral_options.fft_size,
                options.spectral_detail,
            )
            .map_err(spectral_failure)?;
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
    let _phase = crate::profile::scope("wav_decode");
    let (audio, _, format) = decode_wav_range(bytes, range.clone()).map_err(wav_failure)?;
    drop(_phase);
    let _phase = crate::profile::scope_units("time_domain_analysis", channel_frames);
    let analysis = analyze_time_domain(
        &audio,
        format,
        0..selected_frames,
        window_frames,
        options.silence_threshold_dbfs,
        minimum_frames,
    )
    .map_err(analysis_failure)?;
    drop(_phase);
    let spectral_analysis = spectral_options
        .map(|spectral_options| {
            let _phase = crate::profile::scope_units("spectral_analysis", channel_frames);
            analyze_spectral_extended(
                &audio,
                0..selected_frames,
                sample_rate_hz,
                spectral_options,
                spectral_extras,
            )
            .map_err(spectral_failure)
        })
        .transpose()?;
    let loudness_true_peak = (options.loudness || options.true_peak)
        .then(|| {
            let _phase = crate::profile::scope_units("loudness_true_peak_analysis", channel_frames);
            analyze_loudness_true_peak(
                &audio,
                0..selected_frames,
                sample_rate_hz,
                options.loudness,
                options.true_peak,
                loudness_step_frames,
            )
            .map_err(loudness_failure)
        })
        .transpose()?;
    let analysis = shift_time_domain_frames(analysis, range.start)?;
    let spectral_analysis = spectral_analysis
        .map(|analysis| shift_spectral_frames(analysis, range.start))
        .transpose()?;
    let loudness_true_peak = loudness_true_peak
        .map(|analysis| shift_loudness_frames(analysis, range.start))
        .transpose()?;
    let _phase = crate::profile::scope_units("wav_sha256", bytes.len() as u64);
    let digest = format!("{:x}", Sha256::digest(bytes));
    drop(_phase);
    let _phase = crate::profile::scope("analysis_report_generation");
    let result = success_report(SuccessReportInput {
        path: &options.path,
        sha256: &digest,
        info,
        range,
        threshold_text: &options.silence_threshold_text,
        minimum_text: &minimum_duration_text,
        window_frames,
        analysis: &analysis,
        spectral: spectral_analysis.as_ref(),
        loudness_true_peak: loudness_true_peak.as_ref(),
    });
    drop(_phase);
    Ok(result)
}

/// Return the requested spectral work estimate and explicit-bin output size
/// before a batch analysis begins. Single-report limits remain enforced by the
/// existing analyzer.
pub(crate) fn spectral_batch_cost(
    frames: u64,
    sample_rate_hz: u32,
    channels: usize,
    args: &[String],
) -> Result<Option<(u64, u64)>, String> {
    if !args.iter().any(|arg| arg == "--spectral") {
        return Ok(None);
    }
    let value = |name: &str| {
        args.windows(2)
            .find(|pair| pair[0] == name)
            .map(|pair| pair[1].as_str())
    };
    let fft_size = value("--fft-size")
        .map(|raw| raw.parse::<usize>().map_err(|_| "invalid --fft-size"))
        .transpose()?
        .unwrap_or(DEFAULT_FFT_SIZE);
    let hop_frames = value("--fft-hop")
        .map(|raw| raw.parse::<usize>().map_err(|_| "invalid --fft-hop"))
        .transpose()?
        .unwrap_or(fft_size / 2);
    let options = SpectralOptions {
        fft_size,
        hop_frames,
        peak_count: value("--spectral-peaks")
            .map(|raw| raw.parse::<usize>().map_err(|_| "invalid --spectral-peaks"))
            .transpose()?
            .unwrap_or(DEFAULT_PEAK_COUNT),
        include_bins: args.iter().any(|arg| arg == "--spectrum-bins"),
    };
    let estimate = estimate_spectral_work(frames, sample_rate_hz, channels, options)
        .map_err(|error| spectral_failure(error).message)?;
    let output_bins = if options.include_bins {
        u64::try_from(options.fft_size / 2 + 1)
            .ok()
            .and_then(|bins| bins.checked_mul(channels as u64 + 1))
            .ok_or("spectrum output-bin estimate overflow")?
    } else {
        0
    };
    Ok(Some((estimate.work_estimate, output_bins)))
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

fn spectral_failure(error: SpectralError) -> Failure {
    match error {
        SpectralError::RangeOutOfBounds => Failure::new(
            "analysis_range_out_of_bounds",
            "spectral range is outside the WAV",
        ),
        SpectralError::InvalidFftSize => Failure::new(
            "analysis_invalid_fft_size",
            format!("FFT size must be a power of two from {MIN_FFT_SIZE} through {MAX_FFT_SIZE}"),
        ),
        SpectralError::InvalidHop => Failure::new(
            "analysis_invalid_fft_hop",
            "FFT hop must be between one quarter and one FFT size",
        ),
        SpectralError::InvalidPeakCount => Failure::new(
            "analysis_invalid_spectral_peak_count",
            format!("spectral peak count must be 0 through {MAX_PEAK_COUNT}"),
        ),
        SpectralError::TooManyFftWindows { used, limit } => {
            Failure::resource("spectral_fft_windows", used, limit)
        }
        SpectralError::TooMuchWork { used, limit } => {
            Failure::resource("spectral_work_estimate", used, limit)
        }
        SpectralError::TooManyOutputBins { used, limit } => {
            Failure::resource("spectral_output_bins", used, limit)
        }
        SpectralError::InvalidTemporalInterval => Failure::new(
            "analysis_invalid_spectral_window",
            "spectral interval must resolve to at least one frame",
        ),
        SpectralError::TooManyTemporalIntervals { used, limit } => {
            Failure::resource("spectral_temporal_intervals", used, limit)
        }
        SpectralError::TooManyTemporalChannelRecords { used, limit } => {
            Failure::resource("spectral_temporal_channel_records", used, limit)
        }
        SpectralError::TooManyTemporalNumericCells { used, limit } => {
            Failure::resource("spectral_temporal_numeric_cells", used, limit)
        }
        SpectralError::TooMuchTemporalWork { used, limit } => {
            Failure::resource("spectral_temporal_summary_work_estimate", used, limit)
        }
        SpectralError::ArithmeticOverflow => Failure::new(
            "analysis_resource_overflow",
            "spectral analysis dimensions overflow",
        ),
        SpectralError::NonFinitePower => Failure::new(
            "analysis_spectral_non_finite",
            "spectral calculation produced a non-finite value",
        ),
    }
}

fn loudness_failure(error: functone_analysis::loudness::AnalysisError) -> Failure {
    use functone_analysis::loudness::AnalysisError as E;
    match error {
        E::InvalidRange => Failure::new(
            "analysis_invalid_loudness_step",
            "loudness analysis range or step is invalid",
        ),
        E::InvalidSampleRate | E::UnsupportedSampleRate => Failure::new(
            "analysis_unsupported_loudness_sample_rate",
            "Loudness/True Peak support 44.1, 48, 88.2, and 96 kHz",
        ),
        E::InvalidChannelLayout => Failure::new(
            "analysis_unsupported_loudness_channel_layout",
            "Loudness requires mono or stereo; True Peak supports up to 64 independent channels",
        ),
        E::TooManyTemporalRecords { used, limit } => {
            Failure::resource("loudness_temporal_records", used, limit)
        }
        E::TooMuchTruePeakWork { used, limit } => {
            Failure::resource("true_peak_work_estimate", used, limit)
        }
        E::ArithmeticOverflow => Failure::new(
            "analysis_resource_overflow",
            "Loudness/True Peak dimensions overflow",
        ),
        E::MeterFailure => Failure::new(
            "analysis_loudness_meter_failure",
            "Loudness/True Peak meter could not process the selected audio",
        ),
        E::NonFiniteResult => Failure::new(
            "analysis_loudness_non_finite",
            "Loudness/True Peak calculation produced a non-finite value",
        ),
    }
}

fn add_frame_offset(frame: u64, offset: u64) -> Result<u64, Failure> {
    frame.checked_add(offset).ok_or_else(|| {
        Failure::new(
            "analysis_resource_overflow",
            "WAV-local frame coordinate overflows",
        )
    })
}

fn shift_signal_statistics(statistics: &mut SignalStatistics, offset: u64) -> Result<(), Failure> {
    if let Some(frame) = statistics.peak_frame {
        statistics.peak_frame = Some(add_frame_offset(frame, offset)?);
    }
    Ok(())
}

fn shift_audio_statistics(statistics: &mut AudioStatistics, offset: u64) -> Result<(), Failure> {
    shift_signal_statistics(&mut statistics.statistics, offset)?;
    for channel in &mut statistics.channels {
        shift_signal_statistics(&mut channel.statistics, offset)?;
    }
    Ok(())
}

fn shift_time_domain_frames(
    mut analysis: TimeDomainAnalysis,
    offset: u64,
) -> Result<TimeDomainAnalysis, Failure> {
    analysis.range.start = add_frame_offset(analysis.range.start, offset)?;
    analysis.range.end = add_frame_offset(analysis.range.end, offset)?;
    shift_audio_statistics(&mut analysis.statistics, offset)?;
    for region in analysis
        .exact_silence
        .iter_mut()
        .chain(analysis.threshold_silence.iter_mut())
    {
        region.start_frame = add_frame_offset(region.start_frame, offset)?;
        region.end_frame = add_frame_offset(region.end_frame, offset)?;
    }
    for window in &mut analysis.windows {
        window.start_frame = add_frame_offset(window.start_frame, offset)?;
        window.end_frame = add_frame_offset(window.end_frame, offset)?;
        shift_audio_statistics(&mut window.statistics, offset)?;
    }
    Ok(analysis)
}

fn shift_flux_frames(flux: &mut SpectralFluxSummary, offset: u64) -> Result<(), Failure> {
    if let Some(frame) = flux.maximum_frame {
        flux.maximum_frame = Some(add_frame_offset(frame, offset)?);
    }
    Ok(())
}

fn shift_spectral_frames(
    mut analysis: SpectralAnalysis,
    offset: u64,
) -> Result<SpectralAnalysis, Failure> {
    analysis.range.start = add_frame_offset(analysis.range.start, offset)?;
    analysis.range.end = add_frame_offset(analysis.range.end, offset)?;
    if let Some(frame) = analysis.coverage_start_frame {
        analysis.coverage_start_frame = Some(add_frame_offset(frame, offset)?);
    }
    if let Some(frame) = analysis.coverage_end_frame {
        analysis.coverage_end_frame = Some(add_frame_offset(frame, offset)?);
    }
    if let Some(features) = &mut analysis.features {
        shift_flux_frames(&mut features.flux, offset)?;
        for flux in &mut features.channel_flux {
            shift_flux_frames(flux, offset)?;
        }
    }
    if let Some(temporal) = &mut analysis.temporal {
        for row in &mut temporal.rows {
            row.start_frame = add_frame_offset(row.start_frame, offset)?;
            row.end_frame = add_frame_offset(row.end_frame, offset)?;
            if let Some(frame) = row.observed_start_frame {
                row.observed_start_frame = Some(add_frame_offset(frame, offset)?);
            }
            if let Some(frame) = row.observed_end_frame {
                row.observed_end_frame = Some(add_frame_offset(frame, offset)?);
            }
            shift_flux_frames(&mut row.flux, offset)?;
        }
    }
    Ok(analysis)
}

fn shift_loudness_frames(
    mut analysis: LoudnessTruePeakAnalysis,
    offset: u64,
) -> Result<LoudnessTruePeakAnalysis, Failure> {
    if let Some(loudness) = &mut analysis.loudness {
        if let Some(frame) = loudness.maximum_momentary_end_frame {
            loudness.maximum_momentary_end_frame = Some(add_frame_offset(frame, offset)?);
        }
        if let Some(frame) = loudness.maximum_short_term_end_frame {
            loudness.maximum_short_term_end_frame = Some(add_frame_offset(frame, offset)?);
        }
        if let Some(rows) = &mut loudness.temporal_rows {
            for row in rows {
                row.end_frame = add_frame_offset(row.end_frame, offset)?;
            }
        }
    }
    Ok(analysis)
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
        spectral,
        loudness_true_peak,
    } = report;
    let sample_rate = info.sample_rate.get();
    let start_seconds = range.start as f64 / f64::from(sample_rate);
    let end_seconds = range.end as f64 / f64::from(sample_rate);
    let stats = &analysis.statistics;
    format!(
        "{{\"analysis_report_version\":1,\"status\":\"success\",\"source\":{{\"kind\":\"wav\",\"path\":{},\"sha256\":{},\"sample_rate\":{},\"channel_count\":{},\"encoding\":{},\"total_frames\":{}}},\"selection\":{{\"start_frame\":{},\"end_frame\":{},\"frame_count\":{},\"start_seconds\":{},\"end_seconds\":{}}},\"method\":{{\"method_version\":1,\"sample_domain\":\"decoded_q4_28\",\"normalized_reference\":\"1.0 equals 0 dBFS; values above 1.0 are reported above 0 dBFS\",\"window_frames\":{},\"window_partition\":\"non-overlapping from range start; final partial window uses available frames without zero padding\",\"silence_threshold_dbfs\":{},\"silence_threshold_raw_q4_28\":{},\"silence_threshold_effective_linear\":{},\"silence_threshold_rounding\":\"nearest ties-to-even Q4.28 magnitude\",\"minimum_silence_duration_requested\":{},\"minimum_silence_frames\":{},\"minimum_silence_seconds_rounding\":\"ceil to avoid accepting a region shorter than requested\",\"silence_minimum_applies_to\":[\"exact\",\"threshold\"]}},\"summary\":{},\"channels\":{},\"silence\":{{\"exact_regions\":{},\"threshold_regions\":{}}},\"windows\":{}{}{} ,\"diagnostics\":[]}}",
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
        spectral.map_or_else(String::new, |value| format!(
            ",\"spectral\":{}",
            spectral_json(value, sample_rate)
        )),
        loudness_true_peak.map_or_else(String::new, |value| loudness_true_peak_json(
            value,
            sample_rate
        )),
    )
}

fn loudness_true_peak_json(result: &LoudnessTruePeakAnalysis, sample_rate: u32) -> String {
    let mut output = String::new();
    if let Some(loudness) = &result.loudness {
        output.push_str(&format!(
            ",\"loudness\":{}",
            loudness_json(loudness, sample_rate)
        ));
    }
    if let Some(true_peak) = &result.true_peak {
        let channels = true_peak.channels.iter().map(|channel| {
            format!(
                "{{\"channel\":{},\"true_peak\":{},\"true_peak_dbtp\":{},\"sample_peak\":{},\"sample_peak_dbfs\":{},\"true_peak_minus_sample_peak_db\":{}}}",
                channel.channel,
                json_number(channel.true_peak),
                json_optional(channel.true_peak_dbtp),
                json_number(channel.sample_peak),
                json_optional(channel.sample_peak_dbfs),
                json_optional(channel.true_peak_minus_sample_peak_db),
            )
        }).collect::<Vec<_>>().join(",");
        output.push_str(&format!(
            ",\"true_peak\":{{\"method\":{{\"method_version\":1,\"standard_reference\":\"ITU-R BS.1770-5 Annex 2 guidance; implementation-specific approximation\",\"implementation\":\"ebur128 0.1.11 custom 48-tap polyphase FIR; f32 interpolation coefficients and arithmetic\",\"oversampling_factor\":{},\"output_rate_hz\":{},\"sample_domain\":\"decoded_q4_28 normalized to 1.0 = 0 dBFS\",\"range_boundary\":\"selected range starts from zero filter state; no out-of-range samples; library-defined FIR edge handling\",\"peak_position\":\"not exposed by the meter\",\"limitation\":\"oversampled peak estimates the continuous-time peak and is not a mathematical guarantee\"}},\"summary\":{{\"true_peak\":{},\"true_peak_dbtp\":{},\"sample_peak\":{},\"sample_peak_dbfs\":{},\"true_peak_minus_sample_peak_db\":{}}},\"channels\":[{}]}}",
            true_peak.oversampling_factor,
            sample_rate.saturating_mul(u32::from(true_peak.oversampling_factor)),
            json_number(true_peak.maximum_true_peak),
            json_optional(true_peak.maximum_true_peak_dbtp),
            json_number(true_peak.maximum_sample_peak),
            json_optional(true_peak.maximum_sample_peak_dbfs),
            json_optional(true_peak.maximum_true_peak_minus_sample_peak_db),
            channels,
        ));
    }
    output
}

fn loudness_json(loudness: &LoudnessResult, sample_rate: u32) -> String {
    let mut output = format!(
        "{{\"method\":{{\"method_version\":1,\"standard_references\":[\"ITU-R BS.1770-5 Annex 1\",\"EBU Tech 3341 Version 4\"],\"meter\":\"ebur128 0.1.11\",\"sample_rate_hz\":{},\"channel_layout\":\"mono or stereo only; mono/stereo channels have weight 1\",\"sample_domain\":\"decoded_q4_28 normalized to 1.0 = 0 dBFS\",\"k_weighting\":\"ebur128 coefficient calculation for selected sample rate; filter state begins at zero at range start\",\"range_boundary\":\"range is measured independently; no samples outside selected half-open range\",\"integrated_block_frames\":{},\"integrated_hop_frames\":{},\"momentary_window_frames\":{},\"short_term_window_frames\":{},\"temporal_grid_frames\":{},\"temporal_grid_note\":\"100 ms measurement updates; maxima are sampled on this grid\"}},\"summary\":{{\"integrated_lufs\":{},\"integrated_status\":{},\"total_block_count\":{},\"maximum_momentary_lufs\":{},\"maximum_momentary_end_frame\":{},\"momentary_status\":{},\"momentary_measurement_count\":{},\"maximum_short_term_lufs\":{},\"maximum_short_term_end_frame\":{},\"short_term_status\":{},\"short_term_measurement_count\":{}}},\"gating\":{{\"absolute_gate_lufs\":-70,\"absolute_gate_pass_block_count\":null,\"absolute_gate_pass_count_status\":\"not exposed by selected meter API\",\"relative_gate_lu\":-10,\"relative_gate_lufs\":{},\"final_pass_block_count\":{},\"incomplete_final_block\":\"discarded by meter\"}}",
        sample_rate,
        sample_rate * 4 / 10,
        sample_rate / 10,
        sample_rate * 4 / 10,
        sample_rate * 3,
        sample_rate / 10,
        json_optional(loudness.integrated_lufs),
        crate::json_string(loudness.integrated_status.as_str()),
        loudness.total_block_count,
        json_optional(loudness.maximum_momentary_lufs),
        json_option(loudness.maximum_momentary_end_frame),
        crate::json_string(if loudness.momentary_measurement_count == 0 {
            LoudnessStatus::TooShort.as_str()
        } else if loudness.maximum_momentary_lufs.is_none() {
            LoudnessStatus::Silence.as_str()
        } else {
            LoudnessStatus::Measured.as_str()
        }),
        loudness.momentary_measurement_count,
        json_optional(loudness.maximum_short_term_lufs),
        json_option(loudness.maximum_short_term_end_frame),
        crate::json_string(if loudness.short_term_measurement_count == 0 {
            LoudnessStatus::TooShort.as_str()
        } else if loudness.maximum_short_term_lufs.is_none() {
            LoudnessStatus::Silence.as_str()
        } else {
            LoudnessStatus::Measured.as_str()
        }),
        loudness.short_term_measurement_count,
        json_optional(loudness.relative_gate_lufs),
        loudness
            .final_pass_block_count
            .map_or_else(|| "null".to_owned(), |count| count.to_string())
    );
    if let Some(rows) = &loudness.temporal_rows {
        let records = rows.iter().map(|row| format!(
            "{{\"end_frame\":{},\"momentary_lufs\":{},\"momentary_status\":{},\"short_term_lufs\":{},\"short_term_status\":{}}}",
            row.end_frame,
            json_optional(row.momentary_lufs),
            crate::json_string(row.momentary_status.as_str()),
            json_optional(row.short_term_lufs),
            crate::json_string(row.short_term_status.as_str()),
        )).collect::<Vec<_>>().join(",");
        output.push_str(&format!(
            ",\"temporal\":{{\"method\":\"100ms internal grid; output reports the latest grid measurement at each selected-relative step boundary\",\"step_frames\":{},\"rows\":[{}]}}",
            json_option(loudness.temporal_step_frames), records
        ));
    }
    output.push('}');
    output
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

fn spectral_json(spectrum: &SpectralAnalysis, sample_rate: u32) -> String {
    let total_dbfs = power_dbfs(spectrum.total_power);
    let mut output = format!(
        "{{\"method\":{{\"spectral_method_version\":1,\"fft_size\":{},\"hop_frames\":{},\"window_function\":\"periodic_hann w[n]=0.5-0.5*cos(2*pi*n/M), M=FFT size or observed length for a short range\",\"bin_spacing_hz\":{},\"sample_rate_hz\":{},\"bin_frequency_hz_formula\":\"bin_index * sample_rate_hz / fft_size\",\"spectrum_type\":\"one_sided_bin_power\",\"normalization\":\"c[k]*abs(X[k])^2/(fft_size*sum(window^2)); c=1 at DC/Nyquist, 2 otherwise\",\"detrend\":false,\"dc_removal\":false,\"aggregation\":\"linear power arithmetic mean across FFT windows; channel spectra arithmetic mean for overall\",\"sample_domain\":\"decoded_q4_28\",\"frequency_identification_note\":\"bin spacing is not a guarantee of frequency resolution\",\"fft_window_count\":{},\"work_estimate\":{},\"work_estimate_definition\":\"channel_count * fft_window_count * fft_size * log2(fft_size)\"}},\"coverage\":{{\"range_start_frame\":{},\"range_end_frame\":{},\"fft_window_count\":{},\"observed_frames\":{},\"coverage_start_frame\":{},\"coverage_end_frame\":{},\"uncovered_tail_frames\":{},\"padding_applied\":{},\"padding_frames\":{},\"short_range_window\":{}}},\"summary\":{{\"total_power\":{},\"total_power_dbfs\":{},\"bands\":{},\"dominant_peaks\":{}{} }},\"channels\":[{}]}}",
        spectrum.fft_size,
        spectrum.hop_frames,
        json_number(spectrum.bin_spacing_hz),
        sample_rate,
        spectrum.fft_window_count,
        spectrum.estimate.work_estimate,
        spectrum.range.start,
        spectrum.range.end,
        spectrum.fft_window_count,
        spectrum.observed_frames,
        json_option(spectrum.coverage_start_frame),
        json_option(spectrum.coverage_end_frame),
        spectrum.uncovered_tail_frames,
        if spectrum.padding_frames > 0 {
            "true"
        } else {
            "false"
        },
        spectrum.padding_frames,
        spectrum
            .short_range_window
            .map_or_else(|| "null".to_owned(), crate::json_string),
        json_optional(spectrum.total_power),
        json_optional(total_dbfs),
        bands_json(&spectrum.bands),
        peaks_json(&spectrum.dominant_peaks),
        if spectrum.include_bins_requested {
            format!(
                ",\"bin_power\":{}",
                spectrum
                    .bin_power
                    .as_ref()
                    .map_or_else(|| "null".to_owned(), |bins| bins_json(bins))
            )
        } else {
            String::new()
        },
        spectrum
            .channels
            .iter()
            .map(|channel| channel_spectrum_json(channel, spectrum.include_bins_requested))
            .collect::<Vec<_>>()
            .join(","),
    );
    let mut appended = false;
    if let Some(features) = &spectrum.features {
        output.pop();
        output.push_str(",\"features\":");
        output.push_str(&spectral_features_json(features));
        appended = true;
    }
    if let Some(temporal) = &spectrum.temporal {
        output.push_str(",\"temporal\":");
        output.push_str(&temporal_spectrum_json(temporal, sample_rate));
        appended = true;
    }
    if appended {
        output.push('}');
    }
    output
}

fn spectral_features_json(features: &SpectralFeatureAnalysis) -> String {
    format!(
        "{{\"method_version\":1,\"method\":{{\"weighting\":\"one_sided_bin_power\",\"feature_source\":\"average_spectrum; not an average of per-window features\",\"bins\":\"all bins including DC and Nyquist\",\"centroid\":\"sum(f*power)/sum(power), Hz\",\"bandwidth\":\"power-weighted population standard deviation around centroid, Hz\",\"rolloff_fractions\":[0.85,0.95],\"rolloff_interpolation\":\"none; first bin center meeting cumulative threshold\",\"flatness\":\"geometric_mean(bin_power)/arithmetic_mean(bin_power); any exact zero with positive total yields zero; all-zero or undefined yields null\",\"flux_method\":\"normalized_power_total_variation\",\"flux_definition\":\"0.5*sum(abs(q_current-q_previous)); q=bin_power/total_power\",\"flux_position\":\"center frame of the later FFT window: start+floor(observed_frames/2)\",\"zero_power_flux\":\"undefined; adjacent transition is counted undefined and is not skipped\",\"first_window_flux\":\"no transition; excluded from transition counts\"}},\"summary\":{{{},\"flux\":{}}},\"channels\":[{}]}}",
        features_values_json(&features.summary),
        flux_json(&features.flux),
        features
            .channels
            .iter()
            .zip(&features.channel_flux)
            .enumerate()
            .map(|(channel, (values, flux))| {
                format!(
                    "{{\"channel\":{channel},{},\"flux\":{}}}",
                    features_values_json(values),
                    flux_json(flux),
                )
            })
            .collect::<Vec<_>>()
            .join(","),
    )
}

fn features_values_json(features: &SpectralFeatures) -> String {
    format!(
        "\"centroid_hz\":{},\"bandwidth_hz\":{},\"rolloff_85_hz\":{},\"rolloff_95_hz\":{},\"flatness\":{}",
        json_optional(features.centroid_hz),
        json_optional(features.bandwidth_hz),
        json_optional(features.rolloff_85_hz),
        json_optional(features.rolloff_95_hz),
        json_optional(features.flatness),
    )
}

fn flux_json(flux: &SpectralFluxSummary) -> String {
    format!(
        "{{\"valid_transition_count\":{},\"undefined_transition_count\":{},\"mean\":{},\"maximum\":{},\"maximum_frame\":{}}}",
        flux.valid_transition_count,
        flux.undefined_transition_count,
        json_optional(flux.mean),
        json_optional(flux.maximum),
        json_option(flux.maximum_frame),
    )
}

fn temporal_spectrum_json(temporal: &TemporalSpectrumAnalysis, sample_rate: u32) -> String {
    let detail = match temporal.detail {
        TemporalDetail::Compact => "compact",
        TemporalDetail::Detailed => "detailed",
    };
    let columns = temporal_columns();
    let rows = match temporal.detail {
        TemporalDetail::Compact => temporal
            .rows
            .iter()
            .map(compact_temporal_row_json)
            .collect::<Vec<_>>()
            .join(","),
        TemporalDetail::Detailed => temporal
            .rows
            .iter()
            .map(detailed_temporal_row_json)
            .collect::<Vec<_>>()
            .join(","),
    };
    format!(
        "{{\"method_version\":1,\"method\":{{\"interval_frames\":{},\"interval_seconds\":{},\"assignment\":\"FFT window center belongs to half-open temporal interval\",\"window_center_frame\":\"observed_start+floor(observed_frame_count/2); zero-padding excluded\",\"coverage\":\"hull of observed sample ranges assigned to interval; may cross interval boundaries; null when no FFT window\",\"feature_aggregation\":\"linear per-bin power mean of assigned FFT windows, then features computed from that interval spectrum\",\"flux_method\":\"normalized_power_total_variation\",\"flux_transitions\":\"assigned by later FFT window center; history continues across interval boundaries; zero-power adjacent windows are undefined without skipping\",\"summary_work_estimate\":{},\"summary_work_estimate_definition\":\"min(interval_count, fft_window_count) * output_record_count * bin_count * 16 estimated bin passes; excludes FFT and per-window Flux\",\"band_order\":[\"below_20hz\",\"sub_bass\",\"bass\",\"low_mid\",\"mid\",\"upper_mid\",\"presence\",\"brilliance\",\"above_20khz\"]}},\"detail\":{},\"columns\":{},\"rows\":[{}]}}",
        temporal.interval_frames,
        json_number(temporal.interval_frames as f64 / f64::from(sample_rate)),
        temporal.summary_work_estimate,
        crate::json_string(detail),
        if temporal.detail == TemporalDetail::Compact {
            format!(
                "[{}]",
                columns
                    .iter()
                    .map(|column| crate::json_string(column))
                    .collect::<Vec<_>>()
                    .join(",")
            )
        } else {
            "[]".to_owned()
        },
        rows,
    )
}

fn temporal_columns() -> Vec<String> {
    let mut columns = [
        "start_frame",
        "end_frame",
        "fft_window_count",
        "observed_start_frame",
        "observed_end_frame",
        "total_power",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect::<Vec<_>>();
    for band in [
        "below_20hz",
        "sub_bass",
        "bass",
        "low_mid",
        "mid",
        "upper_mid",
        "presence",
        "brilliance",
        "above_20khz",
    ] {
        columns.push(format!("band.{band}.power"));
        columns.push(format!("band.{band}.power_ratio"));
    }
    columns.extend(
        [
            "centroid_hz",
            "bandwidth_hz",
            "rolloff_85_hz",
            "rolloff_95_hz",
            "flatness",
            "flux.valid_transition_count",
            "flux.undefined_transition_count",
            "flux.mean",
            "flux.maximum",
            "flux.maximum_frame",
        ]
        .into_iter()
        .map(str::to_owned),
    );
    columns
}

fn compact_temporal_row_json(row: &TemporalSpectrumRow) -> String {
    let mut values = vec![
        row.start_frame.to_string(),
        row.end_frame.to_string(),
        row.fft_window_count.to_string(),
        json_option(row.observed_start_frame),
        json_option(row.observed_end_frame),
        json_optional(row.total_power),
    ];
    for band in &row.bands {
        values.push(json_optional(band.power));
        values.push(json_optional(band.power_ratio));
    }
    values.extend([
        json_optional(row.features.centroid_hz),
        json_optional(row.features.bandwidth_hz),
        json_optional(row.features.rolloff_85_hz),
        json_optional(row.features.rolloff_95_hz),
        json_optional(row.features.flatness),
        row.flux.valid_transition_count.to_string(),
        row.flux.undefined_transition_count.to_string(),
        json_optional(row.flux.mean),
        json_optional(row.flux.maximum),
        json_option(row.flux.maximum_frame),
    ]);
    format!("[{}]", values.join(","))
}

fn detailed_temporal_row_json(row: &TemporalSpectrumRow) -> String {
    format!(
        "{{\"start_frame\":{},\"end_frame\":{},\"fft_window_count\":{},\"observed_start_frame\":{},\"observed_end_frame\":{},\"overall\":{},\"channels\":[{}]}}",
        row.start_frame,
        row.end_frame,
        row.fft_window_count,
        json_option(row.observed_start_frame),
        json_option(row.observed_end_frame),
        temporal_summary_json(row.total_power, &row.bands, &row.features, &row.flux),
        row.channels
            .iter()
            .map(temporal_channel_json)
            .collect::<Vec<_>>()
            .join(","),
    )
}

fn temporal_summary_json(
    total_power: Option<f64>,
    bands: &[BandPower],
    features: &SpectralFeatures,
    flux: &SpectralFluxSummary,
) -> String {
    format!(
        "{{\"total_power\":{},\"bands\":{},\"features\":{{{}}},\"flux\":{}}}",
        json_optional(total_power),
        bands_json(bands),
        features_values_json(features),
        flux_json(flux),
    )
}

fn temporal_channel_json(channel: &TemporalChannelSpectrum) -> String {
    format!(
        "{{\"channel\":{},\"total_power\":{},\"bands\":{},\"features\":{{{}}},\"flux\":{}}}",
        channel.channel,
        json_optional(channel.total_power),
        bands_json(&channel.bands),
        features_values_json(&channel.features),
        flux_json(&channel.flux),
    )
}

fn channel_spectrum_json(channel: &ChannelSpectrum, include_bins: bool) -> String {
    let mut output = format!(
        "{{\"channel\":{},\"total_power\":{},\"total_power_dbfs\":{},\"bands\":{},\"dominant_peaks\":{}",
        channel.channel,
        json_optional(channel.total_power),
        json_optional(power_dbfs(channel.total_power)),
        bands_json(&channel.bands),
        peaks_json(&channel.dominant_peaks),
    );
    if include_bins {
        output.push_str(&format!(
            ",\"bin_power\":{}",
            channel
                .bin_power
                .as_ref()
                .map_or_else(|| "null".to_owned(), |bins| bins_json(bins))
        ));
    }
    output.push('}');
    output
}

fn bands_json(bands: &[functone_analysis::spectral::BandPower]) -> String {
    format!("[{}]", bands.iter().map(|band| format!(
        "{{\"id\":{},\"nominal_lower_hz\":{},\"nominal_upper_hz\":{},\"effective_range_hz\":{},\"bin_count\":{},\"power\":{},\"power_dbfs\":{},\"power_ratio\":{},\"coverage\":{}}}",
        crate::json_string(band.id),
        band.lower_hz,
        json_option(band.upper_hz),
        match (band.effective_lower_hz, band.effective_upper_hz) {
            (Some(lower), Some(upper)) => format!("{{\"lower\":{},\"upper\":{}}}", json_number(lower), json_number(upper)),
            _ => "null".to_owned(),
        },
        band.bin_count,
        json_optional(band.power),
        json_optional(power_dbfs(band.power)),
        json_optional(band.power_ratio),
        crate::json_string(band.coverage),
    )).collect::<Vec<_>>().join(","))
}

fn peaks_json(peaks: &[SpectralPeak]) -> String {
    format!(
        "[{}]",
        peaks
            .iter()
            .map(|peak| format!(
                "{{\"bin_index\":{},\"frequency_hz\":{},\"power\":{},\"power_dbfs\":{}}}",
                peak.bin_index,
                json_number(peak.frequency_hz),
                json_number(peak.power),
                json_optional(power_dbfs(Some(peak.power))),
            ))
            .collect::<Vec<_>>()
            .join(",")
    )
}

fn bins_json(bins: &[f64]) -> String {
    format!(
        "[{}]",
        bins.iter()
            .map(|&value| json_number(value))
            .collect::<Vec<_>>()
            .join(",")
    )
}

fn power_dbfs(power: Option<f64>) -> Option<f64> {
    power
        .filter(|value| *value > 0.0 && value.is_finite())
        .map(|value| 10.0 * value.log10())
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

fn failure_report(
    error: &Failure,
    spectral_requested: bool,
    loudness_requested: bool,
    true_peak_requested: bool,
) -> String {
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
        "{{\"analysis_report_version\":1,\"status\":\"failed\",\"source\":null,\"selection\":null,\"method\":null,\"summary\":null,\"channels\":[],\"silence\":null,\"windows\":[]{}{}{} ,\"diagnostics\":[{{\"code\":{},\"severity\":\"error\",\"stage\":\"input\",\"message\":{},\"details\":{details}}}]}}",
        if spectral_requested {
            ",\"spectral\":null"
        } else {
            ""
        },
        if loudness_requested {
            ",\"loudness\":null"
        } else {
            ""
        },
        if true_peak_requested {
            ",\"true_peak\":null"
        } else {
            ""
        },
        crate::json_string(error.code),
        crate::json_string(&error.message),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use functone_core::{AudioBuffer, Q28_SCALE, Sample, SampleRate, decode_wav, encode_wav};

    #[test]
    fn minimum_duration_seconds_round_up_and_frame_counts_are_exact() {
        assert_eq!(parse_minimum_duration("0.000001s", 48_000).unwrap(), 1);
        assert_eq!(parse_minimum_duration("48000f", 48_000).unwrap(), 48_000);
        assert!(parse_minimum_duration("-1s", 48_000).is_err());
        assert!(parse_minimum_duration("1", 48_000).is_err());
    }

    #[test]
    fn internal_q4_28_analysis_keeps_values_above_pcm_range_unclamped() {
        let audio =
            AudioBuffer::from_channels(vec![vec![Sample::from_raw(Q28_SCALE as i32 * 2); 4]])
                .unwrap();
        let report = analyze_internal_buffer(&audio, 48_000, 0, 0..4, &[]).unwrap();
        assert!(report.contains("\"analysis_domain\":\"internal_q4_28\""));
        assert!(report.contains("\"maximum\":2"), "{report}");
        assert!(report.contains("\"peak_dbfs\":6.0205999133"), "{report}");
        assert!(report.contains("\"full_scale_count\":null"));
        assert!(analyze_internal_buffer(&audio, 48_000, 0, 0..4, &["--loudness".into()]).is_err());
    }

    #[test]
    fn bounded_decode_analysis_matches_full_decode_and_preserves_wav_local_frames() {
        let rate = 48_000;
        let frames = 144_000;
        let left: Vec<_> = (0..frames)
            .map(|frame| {
                let value = if !(48_000..132_000).contains(&frame) {
                    0.9
                } else {
                    0.35 * (2.0 * core::f64::consts::PI * 997.0 * frame as f64 / rate as f64).sin()
                };
                Sample::from_f64(value).unwrap()
            })
            .collect();
        let right: Vec<_> = left
            .iter()
            .enumerate()
            .map(|(frame, sample)| {
                if frame % 7 == 0 {
                    Sample::SILENCE
                } else {
                    *sample
                }
            })
            .collect();
        let source = AudioBuffer::from_channels(vec![left, right]).unwrap();
        let bytes = encode_wav(&source, SampleRate::new(rate).unwrap(), PcmFormat::Pcm16).unwrap();
        let (full, _, format) = decode_wav(&bytes).unwrap();
        let (partial, _, partial_format) = decode_wav_range(&bytes, 48_000..132_000).unwrap();
        assert_eq!(format, partial_format);

        let time_full =
            analyze_time_domain(&full, format, 48_000..132_000, Some(12_000), -60.0, 4_800)
                .unwrap();
        let time_partial =
            analyze_time_domain(&partial, format, 0..84_000, Some(12_000), -60.0, 4_800).unwrap();
        assert_eq!(
            shift_time_domain_frames(time_partial, 48_000).unwrap(),
            time_full
        );

        let spectral_options = SpectralOptions {
            fft_size: 2_048,
            hop_frames: 1_024,
            peak_count: 8,
            include_bins: true,
        };
        let extras = SpectralExtras {
            include_features: true,
            temporal_interval_frames: Some(12_000),
            temporal_detail: TemporalDetail::Compact,
        };
        let spectral_full =
            analyze_spectral_extended(&full, 48_000..132_000, rate, spectral_options, extras)
                .unwrap();
        let spectral_partial =
            analyze_spectral_extended(&partial, 0..84_000, rate, spectral_options, extras).unwrap();
        assert_eq!(
            shift_spectral_frames(spectral_partial, 48_000).unwrap(),
            spectral_full
        );

        let loudness_full =
            analyze_loudness_true_peak(&full, 48_000..132_000, rate, true, true, Some(4_800))
                .unwrap();
        let loudness_partial =
            analyze_loudness_true_peak(&partial, 0..84_000, rate, true, true, Some(4_800)).unwrap();
        assert_eq!(
            shift_loudness_frames(loudness_partial, 48_000).unwrap(),
            loudness_full
        );
    }
}
