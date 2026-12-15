use std::{
    fs,
    fs::File,
    io::Write,
    path::PathBuf,
    process::{Command, Output},
    sync::atomic::{AtomicUsize, Ordering},
};

use functone_core::{AudioBuffer, PcmFormat, Sample, SampleRate, encode_wav};
use sha2::{Digest, Sha256};

static NEXT: AtomicUsize = AtomicUsize::new(0);

fn dir() -> PathBuf {
    let path = std::env::temp_dir().join(format!(
        "functone-ai4a-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir_all(&path).unwrap();
    path
}

fn cli(cwd: &PathBuf, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_functone"))
        .current_dir(cwd)
        .args(args)
        .output()
        .unwrap()
}

fn save_wav(path: &PathBuf, channels: Vec<Vec<i32>>, format: PcmFormat) {
    save_wav_rate(path, channels, format, 4);
}

fn save_wav_rate(path: &PathBuf, channels: Vec<Vec<i32>>, format: PcmFormat, sample_rate: u32) {
    let audio = AudioBuffer::from_channels(
        channels
            .into_iter()
            .map(|channel| channel.into_iter().map(Sample::from_raw).collect())
            .collect(),
    )
    .unwrap();
    let bytes = encode_wav(&audio, SampleRate::new(sample_rate).unwrap(), format).unwrap();
    fs::write(path, bytes).unwrap();
}

fn write_long_pcm16_wav(path: &PathBuf, duration_seconds: u32) {
    let sample_rate = 48_000_u32;
    let frames = sample_rate * duration_seconds;
    let data_bytes = frames * 4;
    let mut file = File::create(path).unwrap();
    file.write_all(b"RIFF").unwrap();
    file.write_all(&(data_bytes + 36).to_le_bytes()).unwrap();
    file.write_all(b"WAVEfmt ").unwrap();
    file.write_all(&16_u32.to_le_bytes()).unwrap();
    file.write_all(&1_u16.to_le_bytes()).unwrap();
    file.write_all(&2_u16.to_le_bytes()).unwrap();
    file.write_all(&sample_rate.to_le_bytes()).unwrap();
    file.write_all(&(sample_rate * 4).to_le_bytes()).unwrap();
    file.write_all(&4_u16.to_le_bytes()).unwrap();
    file.write_all(&16_u16.to_le_bytes()).unwrap();
    file.write_all(b"data").unwrap();
    file.write_all(&data_bytes.to_le_bytes()).unwrap();

    let mut block = Vec::with_capacity(65_536 * 4);
    for frame in 0..65_536_u32 {
        let phase = (frame % 64) as i16 - 32;
        let left = phase * 700;
        let right = ((frame.wrapping_mul(7) % 63) as i16 - 31) * 600;
        block.extend_from_slice(&left.to_le_bytes());
        block.extend_from_slice(&right.to_le_bytes());
    }
    let mut remaining = frames;
    while remaining > 0 {
        let count = remaining.min(65_536);
        file.write_all(&block[..count as usize * 4]).unwrap();
        remaining -= count;
    }
}

fn write_pcm16_mono_sparse_wav(path: &PathBuf, frames: u32) {
    use std::io::{Seek, SeekFrom};

    let data_bytes = frames * 2;
    let mut file = File::create(path).unwrap();
    file.set_len(u64::from(data_bytes) + 44).unwrap();
    file.seek(SeekFrom::Start(0)).unwrap();
    file.write_all(b"RIFF").unwrap();
    file.write_all(&(data_bytes + 36).to_le_bytes()).unwrap();
    file.write_all(b"WAVEfmt ").unwrap();
    file.write_all(&16_u32.to_le_bytes()).unwrap();
    file.write_all(&1_u16.to_le_bytes()).unwrap();
    file.write_all(&1_u16.to_le_bytes()).unwrap();
    file.write_all(&48_000_u32.to_le_bytes()).unwrap();
    file.write_all(&96_000_u32.to_le_bytes()).unwrap();
    file.write_all(&2_u16.to_le_bytes()).unwrap();
    file.write_all(&16_u16.to_le_bytes()).unwrap();
    file.write_all(b"data").unwrap();
    file.write_all(&data_bytes.to_le_bytes()).unwrap();
}

fn write_pcm24_stereo_sparse_wav(path: &PathBuf, duration_seconds: u32) {
    use std::io::{Seek, SeekFrom};

    const SAMPLE_RATE: u32 = 48_000;
    let frames = SAMPLE_RATE * duration_seconds;
    let data_bytes = frames * 6;
    let mut file = File::create(path).unwrap();
    file.set_len(u64::from(data_bytes) + 44).unwrap();
    file.seek(SeekFrom::Start(0)).unwrap();
    file.write_all(b"RIFF").unwrap();
    file.write_all(&(data_bytes + 36).to_le_bytes()).unwrap();
    file.write_all(b"WAVEfmt ").unwrap();
    file.write_all(&16_u32.to_le_bytes()).unwrap();
    file.write_all(&1_u16.to_le_bytes()).unwrap();
    file.write_all(&2_u16.to_le_bytes()).unwrap();
    file.write_all(&SAMPLE_RATE.to_le_bytes()).unwrap();
    file.write_all(&(SAMPLE_RATE * 6).to_le_bytes()).unwrap();
    file.write_all(&6_u16.to_le_bytes()).unwrap();
    file.write_all(&24_u16.to_le_bytes()).unwrap();
    file.write_all(b"data").unwrap();
    file.write_all(&data_bytes.to_le_bytes()).unwrap();
}

#[test]
fn analyze_spectral_is_opt_in_reports_power_bands_peaks_bins_and_is_repeatable() {
    let cwd = dir();
    let values: Vec<_> = (0..256)
        .map(|index| {
            let value = 0.4 * (2.0 * core::f64::consts::PI * 16.0 * index as f64 / 256.0).sin();
            Sample::from_f64(value).unwrap().raw()
        })
        .collect();
    save_wav_rate(&cwd.join("tone.wav"), vec![values], PcmFormat::Pcm24, 4_096);
    let before = fs::read(cwd.join("tone.wav")).unwrap();

    let legacy = cli(&cwd, &["analyze", "tone.wav", "--json"]);
    assert!(legacy.status.success());
    let legacy_json = String::from_utf8(legacy.stdout).unwrap();
    assert!(!legacy_json.contains("\"spectral\""));

    let args = [
        "analyze",
        "tone.wav",
        "--window",
        "64f",
        "--spectral",
        "--fft-size",
        "256",
        "--fft-hop",
        "128",
        "--spectral-peaks",
        "4",
        "--spectrum-bins",
        "--json",
    ];
    let first = cli(&cwd, &args);
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    let report = String::from_utf8(first.stdout.clone()).unwrap();
    assert!(report.contains("\"spectral_method_version\":1"));
    assert!(report.contains("\"fft_size\":256"));
    assert!(report.contains("\"hop_frames\":128"));
    assert!(report.contains("\"fft_window_count\":1"));
    assert!(report.contains("\"bin_spacing_hz\":16"));
    assert!(report.contains("\"detrend\":false,\"dc_removal\":false"));
    assert!(report.contains("\"bin_index\":16,\"frequency_hz\":256"));
    assert!(report.contains("\"bin_power\":["));
    assert!(report.contains("\"bands\":["));
    let repeated = cli(&cwd, &args);
    assert_eq!(repeated.stdout, first.stdout);

    let missing_switch = cli(
        &cwd,
        &["analyze", "tone.wav", "--fft-size", "256", "--json"],
    );
    assert!(!missing_switch.status.success());
    assert!(
        String::from_utf8(missing_switch.stdout)
            .unwrap()
            .contains("analysis_spectral_option_requires_spectral")
    );
    assert_eq!(fs::read(cwd.join("tone.wav")).unwrap(), before);
    let _ = fs::remove_dir_all(cwd);
}

#[test]
fn loudness_true_peak_are_opt_in_versioned_and_support_temporal_measurements() {
    let cwd = dir();
    let values: Vec<_> = (0..48_000)
        .map(|index| {
            let phase = 2.0 * core::f64::consts::PI * 997.0 * index as f64 / 48_000.0;
            Sample::from_f64(0.5 * phase.sin()).unwrap().raw()
        })
        .collect();
    save_wav_rate(
        &cwd.join("tone.wav"),
        vec![values.clone()],
        PcmFormat::Pcm24,
        48_000,
    );
    save_wav_rate(
        &cwd.join("tone16.wav"),
        vec![values],
        PcmFormat::Pcm16,
        48_000,
    );
    let before = fs::read(cwd.join("tone.wav")).unwrap();

    let legacy = cli(&cwd, &["analyze", "tone.wav", "--json"]);
    assert!(legacy.status.success());
    let legacy = String::from_utf8(legacy.stdout).unwrap();
    assert!(!legacy.contains("\"loudness\""));
    assert!(!legacy.contains("\"true_peak\""));

    let measured = cli(
        &cwd,
        &[
            "analyze",
            "tone.wav",
            "--loudness",
            "--true-peak",
            "--loudness-step",
            "0.2s",
            "--json",
        ],
    );
    assert!(
        measured.status.success(),
        "{}",
        String::from_utf8_lossy(&measured.stderr)
    );
    let report = String::from_utf8(measured.stdout).unwrap();
    assert!(
        report.contains("\"loudness_method_version\"") || report.contains("\"method_version\":1")
    );
    assert!(report.contains("\"integrated_status\":\"measured\""));
    assert!(report.contains("\"total_block_count\":7"));
    assert!(report.contains("\"relative_gate_lufs\":"));
    assert!(report.contains("\"true_peak_dbtp\":"));
    assert!(report.contains("\"oversampling_factor\":4"));
    assert!(report.contains("\"step_frames\":9600"));
    assert!(report.contains("\"end_frame\":9600"));
    assert!(report.contains("\"end_frame\":48000"));
    assert_eq!(fs::read(cwd.join("tone.wav")).unwrap(), before);

    let pcm16 = cli(
        &cwd,
        &[
            "analyze",
            "tone16.wav",
            "--loudness",
            "--true-peak",
            "--json",
        ],
    );
    assert!(
        pcm16.status.success(),
        "{}",
        String::from_utf8_lossy(&pcm16.stderr)
    );
    let pcm16_report = String::from_utf8(pcm16.stdout).unwrap();
    assert!(pcm16_report.contains("\"encoding\":\"PCM16\""));
    assert!(pcm16_report.contains("\"integrated_lufs\":"));
    assert!(pcm16_report.contains("\"true_peak_dbtp\":"));

    for (args, diagnostic) in [
        (
            vec!["analyze", "tone.wav", "--loudness-step", "1s", "--json"],
            "analysis_loudness_step_requires_loudness",
        ),
        (
            vec![
                "analyze",
                "tone.wav",
                "--loudness",
                "--loudness-step",
                "0.15s",
                "--json",
            ],
            "analysis_invalid_loudness_step",
        ),
    ] {
        let output = cli(&cwd, &args);
        assert!(!output.status.success());
        let report = String::from_utf8(output.stdout).unwrap();
        assert!(report.contains(diagnostic), "{report}");
    }
    let _ = fs::remove_dir_all(cwd);
}

#[test]
fn spectral_features_and_temporal_spectrum_are_opt_in_and_detail_modes_agree() {
    let cwd = dir();
    let values: Vec<_> = (0..512)
        .map(|index| {
            let value = 0.4 * (2.0 * core::f64::consts::PI * 16.0 * index as f64 / 256.0).sin();
            Sample::from_f64(value).unwrap().raw()
        })
        .collect();
    save_wav_rate(&cwd.join("tone.wav"), vec![values], PcmFormat::Pcm24, 4_096);
    let before = fs::read(cwd.join("tone.wav")).unwrap();

    let base = cli(
        &cwd,
        &[
            "analyze",
            "tone.wav",
            "--spectral",
            "--fft-size",
            "256",
            "--fft-hop",
            "128",
            "--json",
        ],
    );
    assert!(
        base.status.success(),
        "{}",
        String::from_utf8_lossy(&base.stderr)
    );
    let base = String::from_utf8(base.stdout).unwrap();
    assert!(!base.contains("\"features\":"));
    assert!(!base.contains("\"temporal\":"));

    let features = cli(
        &cwd,
        &[
            "analyze",
            "tone.wav",
            "--spectral",
            "--fft-size",
            "256",
            "--fft-hop",
            "128",
            "--spectral-features",
            "--json",
        ],
    );
    assert!(
        features.status.success(),
        "{}",
        String::from_utf8_lossy(&features.stderr)
    );
    let features = String::from_utf8(features.stdout).unwrap();
    assert!(features.contains("\"method_version\":1"));
    assert!(features.contains("\"centroid_hz\":"));
    assert!(features.contains("\"flux_method\":\"normalized_power_total_variation\""));
    assert!(!features.contains("\"temporal\":"));

    let compact = cli(
        &cwd,
        &[
            "analyze",
            "tone.wav",
            "--spectral",
            "--fft-size",
            "256",
            "--fft-hop",
            "128",
            "--spectral-window",
            "128f",
            "--json",
        ],
    );
    assert!(
        compact.status.success(),
        "{}",
        String::from_utf8_lossy(&compact.stderr)
    );
    let compact = String::from_utf8(compact.stdout).unwrap();
    assert!(compact.contains("\"detail\":\"compact\""));
    assert!(compact.contains("\"columns\":["));
    assert!(compact.contains("\"rows\":[["));
    assert!(compact.contains("\"interval_frames\":128"));
    assert!(compact.contains("\"fft_window_count\":3"));

    let detailed = cli(
        &cwd,
        &[
            "analyze",
            "tone.wav",
            "--spectral",
            "--fft-size",
            "256",
            "--fft-hop",
            "128",
            "--spectral-window",
            "128f",
            "--spectral-detail",
            "detailed",
            "--json",
        ],
    );
    assert!(
        detailed.status.success(),
        "{}",
        String::from_utf8_lossy(&detailed.stderr)
    );
    let detailed = String::from_utf8(detailed.stdout).unwrap();
    assert!(detailed.contains("\"detail\":\"detailed\""));
    assert!(detailed.contains("\"channels\":[{"));
    assert!(detailed.contains("\"columns\":[]"));
    assert_eq!(
        compact_common_values(&compact),
        compact_common_values(&detailed)
    );

    let both_windows = cli(
        &cwd,
        &[
            "analyze",
            "tone.wav",
            "--window",
            "64f",
            "--spectral",
            "--fft-size",
            "256",
            "--fft-hop",
            "128",
            "--spectral-window",
            "128f",
            "--json",
        ],
    );
    assert!(
        both_windows.status.success(),
        "{}",
        String::from_utf8_lossy(&both_windows.stderr)
    );
    let both_windows = String::from_utf8(both_windows.stdout).unwrap();
    assert!(both_windows.contains("\"window_frames\":64"));
    assert!(both_windows.contains("\"interval_frames\":128"));

    for (args, code) in [
        (
            vec!["analyze", "tone.wav", "--spectral-window", "1s", "--json"],
            "analysis_spectral_option_requires_spectral",
        ),
        (
            vec![
                "analyze",
                "tone.wav",
                "--spectral-detail",
                "detailed",
                "--json",
            ],
            "analysis_spectral_option_requires_spectral",
        ),
        (
            vec![
                "analyze",
                "tone.wav",
                "--spectral",
                "--spectral-detail",
                "compact",
                "--json",
            ],
            "analysis_spectral_detail_requires_window",
        ),
    ] {
        let invalid = cli(&cwd, &args);
        assert!(!invalid.status.success());
        assert!(String::from_utf8(invalid.stdout).unwrap().contains(code));
    }
    assert_eq!(fs::read(cwd.join("tone.wav")).unwrap(), before);
    let _ = fs::remove_dir_all(cwd);
}

fn compact_common_values(json: &str) -> Vec<String> {
    // The compact rows are positional; feature values start after the frame,
    // coverage, total-power, and eighteen band-power cells.
    if json.contains("\"detail\":\"compact\"") {
        let temporal = json.find("\"temporal\":").unwrap();
        let rows = temporal + json[temporal..].find("\"rows\":[[").unwrap() + "\"rows\":[[".len();
        let end = rows + json[rows..].find(']').unwrap();
        let cells = json[rows..end].split(',').collect::<Vec<_>>();
        return cells[24..29]
            .iter()
            .map(|cell| (*cell).to_owned())
            .collect();
    }

    let temporal = json.find("\"temporal\":").unwrap();
    [
        "centroid_hz",
        "bandwidth_hz",
        "rolloff_85_hz",
        "rolloff_95_hz",
        "flatness",
    ]
    .iter()
    .map(|key| {
        let marker = format!("\"{key}\":");
        let value = temporal + json[temporal..].find(&marker).unwrap() + marker.len();
        json[value..].split([',', '}']).next().unwrap().to_owned()
    })
    .collect()
}

#[test]
fn analyze_reports_pcm24_stats_absolute_range_windows_and_silence() {
    let cwd = dir();
    let one = 1_i32 << 28;
    save_wav(
        &cwd.join("signal.wav"),
        vec![vec![0, one / 2, one, 0, 0, 0, -one]],
        PcmFormat::Pcm24,
    );
    let before = fs::read(cwd.join("signal.wav")).unwrap();
    let expected_hash = format!("{:x}", Sha256::digest(&before));
    let result = cli(
        &cwd,
        &[
            "analyze",
            "signal.wav",
            "--range",
            "1f:7f",
            "--window",
            "2f",
            "--min-silence-duration",
            "2f",
            "--json",
        ],
    );
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let json = String::from_utf8(result.stdout).unwrap();
    assert!(json.starts_with("{\"analysis_report_version\":1,\"status\":\"success\""));
    assert!(json.contains("\"encoding\":\"PCM24\""));
    assert!(json.contains(&format!("\"sha256\":\"{expected_hash}\"")));
    assert!(json.contains("\"start_frame\":1,\"end_frame\":7,\"frame_count\":6"));
    assert!(json.contains("\"window_frames\":2"));
    assert!(json.contains("\"peak_frame\":2"));
    assert!(
        json.contains(
            "\"exact_regions\":[{\"start_frame\":3,\"end_frame\":6,\"duration_frames\":3"
        ),
        "{json}"
    );
    let repeated = cli(
        &cwd,
        &[
            "analyze",
            "signal.wav",
            "--range",
            "1f:7f",
            "--window",
            "2f",
            "--min-silence-duration",
            "2f",
            "--json",
        ],
    );
    assert_eq!(repeated.stdout, json.as_bytes());
    assert_eq!(fs::read(cwd.join("signal.wav")).unwrap(), before);
    assert!(!cwd.join("signal.wav.analysis.json").exists());
    let _ = fs::remove_dir_all(cwd);
}

#[test]
fn analyze_accepts_pcm16_and_reports_json_errors_without_stdout_noise() {
    let cwd = dir();
    save_wav(
        &cwd.join("stereo.wav"),
        vec![
            vec![0, 1 << 27, 0, -(1 << 27)],
            vec![0, 1 << 27, 0, -(1 << 27)],
        ],
        PcmFormat::Pcm16,
    );
    let result = cli(
        &cwd,
        &["analyze", "stereo.wav", "--window", "0.5s", "--json"],
    );
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let json = String::from_utf8(result.stdout).unwrap();
    assert!(json.contains("\"encoding\":\"PCM16\""));
    assert!(json.contains("\"lr_correlation_coefficient\":1"));
    assert!(json.contains("\"window_count\":2") || json.matches("\"start_frame\"").count() >= 2);
    let spectral = cli(&cwd, &["analyze", "stereo.wav", "--spectral", "--json"]);
    assert!(spectral.status.success());
    assert!(
        String::from_utf8(spectral.stdout)
            .unwrap()
            .contains("\"spectral_method_version\":1")
    );

    let bad = cli(
        &cwd,
        &["analyze", "stereo.wav", "--range", "0s:2s", "--json"],
    );
    assert!(!bad.status.success());
    let stdout = String::from_utf8(bad.stdout).unwrap();
    assert!(stdout.starts_with("{\"analysis_report_version\":1,\"status\":\"failed\""));
    assert!(!stdout.contains("\nerror:"));
    assert!(stdout.contains("analysis_range_out_of_bounds"));
    let _ = fs::remove_dir_all(cwd);
}

#[test]
fn analyze_rejects_invalid_options_and_unsupported_encoding_in_json_mode() {
    let cwd = dir();
    fs::write(cwd.join("bad.wav"), b"not a wav").unwrap();
    save_wav(
        &cwd.join("good.wav"),
        vec![vec![0, 1 << 27]],
        PcmFormat::Pcm16,
    );
    let invalid = cli(&cwd, &["analyze", "good.wav", "--window", "0f", "--json"]);
    assert!(!invalid.status.success());
    assert!(
        String::from_utf8(invalid.stdout)
            .unwrap()
            .contains("analysis_invalid_window")
    );

    let invalid_wav = cli(&cwd, &["analyze", "bad.wav", "--json"]);
    assert!(!invalid_wav.status.success());
    let json = String::from_utf8(invalid_wav.stdout).unwrap();
    assert!(json.contains("analysis_invalid_wav"));

    let mut pcm32 = Vec::new();
    pcm32.extend_from_slice(b"RIFF");
    pcm32.extend_from_slice(&40_u32.to_le_bytes());
    pcm32.extend_from_slice(b"WAVEfmt ");
    pcm32.extend_from_slice(&16_u32.to_le_bytes());
    pcm32.extend_from_slice(&1_u16.to_le_bytes());
    pcm32.extend_from_slice(&1_u16.to_le_bytes());
    pcm32.extend_from_slice(&48_000_u32.to_le_bytes());
    pcm32.extend_from_slice(&192_000_u32.to_le_bytes());
    pcm32.extend_from_slice(&4_u16.to_le_bytes());
    pcm32.extend_from_slice(&32_u16.to_le_bytes());
    pcm32.extend_from_slice(b"data");
    pcm32.extend_from_slice(&4_u32.to_le_bytes());
    pcm32.extend_from_slice(&0_u32.to_le_bytes());
    fs::write(cwd.join("pcm32.wav"), pcm32).unwrap();
    let unsupported = cli(&cwd, &["analyze", "pcm32.wav", "--json"]);
    assert!(!unsupported.status.success());
    let json = String::from_utf8(unsupported.stdout).unwrap();
    assert!(json.contains("analysis_unsupported_wav"));
    let _ = fs::remove_dir_all(cwd);
}

#[test]
fn long_wav_ranges_are_limited_by_selected_frames_but_full_analysis_is_not() {
    let cwd = dir();
    for (duration, range, expected_total, expected_start, expected_frames, expected_channels) in [
        (
            180_u32,
            "176s:180s",
            8_640_000_u64,
            8_448_000_u64,
            192_000_u64,
            384_000_u64,
        ),
        (
            300_u32,
            "296s:300s",
            14_400_000_u64,
            14_208_000_u64,
            192_000_u64,
            384_000_u64,
        ),
    ] {
        let path = cwd.join(format!("long-{duration}.wav"));
        write_long_pcm16_wav(&path, duration);
        let expected_sha256 = format!("{:x}", Sha256::digest(fs::read(&path).unwrap()));
        let full = cli(
            &cwd,
            &[
                "analyze",
                path.file_name().unwrap().to_str().unwrap(),
                "--json",
            ],
        );
        assert!(!full.status.success());
        let full_report = String::from_utf8(full.stdout).unwrap();
        assert!(full_report.contains("\"resource\":\"analysis_channel_frames\""));
        assert!(full_report.contains(&format!("\"used\":{}", expected_total * 2)));

        let range_result = cli(
            &cwd,
            &[
                "analyze",
                path.file_name().unwrap().to_str().unwrap(),
                "--range",
                range,
                "--spectral",
                "--spectral-features",
                "--spectral-window",
                "0.1s",
                "--loudness",
                "--true-peak",
                "--json",
            ],
        );
        assert!(
            range_result.status.success(),
            "{}",
            String::from_utf8_lossy(&range_result.stdout)
        );
        let report = String::from_utf8(range_result.stdout).unwrap();
        assert!(report.contains(&format!("\"total_frames\":{expected_total}")));
        assert!(report.contains(&format!("\"sha256\":\"{expected_sha256}\"")));
        assert!(report.contains(&format!(
            "\"start_frame\":{expected_start},\"end_frame\":{expected_total},\"frame_count\":{expected_frames}"
        )));
        assert!(report.contains(&format!("\"sample_count\":{expected_channels}")));
        assert!(report.contains("\"spectral_method_version\":1"));
        assert!(report.contains("\"true_peak\":"));
        let _ = fs::remove_file(path);
    }
    let _ = fs::remove_dir_all(cwd);
}

#[test]
fn ten_minute_sparse_wav_still_obeys_whole_file_bytes_limit_for_ranges() {
    use std::io::{Seek, SeekFrom};

    const SAMPLE_RATE: u32 = 48_000;
    const FRAMES: u32 = SAMPLE_RATE * 600;
    const DATA_BYTES: u32 = FRAMES * 4;
    let cwd = dir();
    let path = cwd.join("ten-minutes.wav");
    let mut file = File::create(&path).unwrap();
    file.set_len(u64::from(DATA_BYTES) + 44).unwrap();
    file.seek(SeekFrom::Start(0)).unwrap();
    file.write_all(b"RIFF").unwrap();
    file.write_all(&(DATA_BYTES + 36).to_le_bytes()).unwrap();
    file.write_all(b"WAVEfmt ").unwrap();
    file.write_all(&16_u32.to_le_bytes()).unwrap();
    file.write_all(&1_u16.to_le_bytes()).unwrap();
    file.write_all(&2_u16.to_le_bytes()).unwrap();
    file.write_all(&SAMPLE_RATE.to_le_bytes()).unwrap();
    file.write_all(&(SAMPLE_RATE * 4).to_le_bytes()).unwrap();
    file.write_all(&4_u16.to_le_bytes()).unwrap();
    file.write_all(&16_u16.to_le_bytes()).unwrap();
    file.write_all(b"data").unwrap();
    file.write_all(&DATA_BYTES.to_le_bytes()).unwrap();
    drop(file);

    let result = cli(
        &cwd,
        &[
            "analyze",
            "ten-minutes.wav",
            "--range",
            "596s:600s",
            "--json",
        ],
    );
    assert!(!result.status.success());
    assert!(
        String::from_utf8(result.stdout)
            .unwrap()
            .contains("\"resource\":\"wav_input_bytes\"")
    );
    let _ = fs::remove_dir_all(cwd);
}

#[test]
fn selected_analysis_channel_frame_limit_accepts_exact_boundary_only() {
    const LIMIT: u32 = 16_000_000;
    let cwd = dir();
    let path = cwd.join("channel-frame-boundary.wav");
    write_pcm16_mono_sparse_wav(&path, LIMIT + 1);

    let selected = cli(
        &cwd,
        &[
            "analyze",
            "channel-frame-boundary.wav",
            "--range",
            "0f:16000000f",
            "--json",
        ],
    );
    assert!(
        selected.status.success(),
        "{}",
        String::from_utf8_lossy(&selected.stdout)
    );
    let report = String::from_utf8(selected.stdout).unwrap();
    assert!(report.contains("\"frame_count\":16000000"));
    assert!(report.contains("\"sample_count\":16000000"));

    let full = cli(&cwd, &["analyze", "channel-frame-boundary.wav", "--json"]);
    assert!(!full.status.success());
    let report = String::from_utf8(full.stdout).unwrap();
    assert!(report.contains("\"resource\":\"analysis_channel_frames\""));
    assert!(report.contains("\"used\":16000001"));
    let _ = fs::remove_dir_all(cwd);
}

#[test]
fn pcm24_range_decode_obeys_frame_and_whole_file_byte_limits() {
    let cwd = dir();
    let accepted_path = cwd.join("three-minutes-pcm24.wav");
    write_pcm24_stereo_sparse_wav(&accepted_path, 180);
    let accepted = cli(
        &cwd,
        &[
            "analyze",
            "three-minutes-pcm24.wav",
            "--range",
            "176s:180s",
            "--json",
        ],
    );
    assert!(
        accepted.status.success(),
        "{}",
        String::from_utf8_lossy(&accepted.stdout)
    );
    let report = String::from_utf8(accepted.stdout).unwrap();
    assert!(report.contains("\"encoding\":\"PCM24\""));
    assert!(report.contains("\"total_frames\":8640000"));
    assert!(
        report.contains("\"start_frame\":8448000,\"end_frame\":8640000,\"frame_count\":192000")
    );

    let rejected_path = cwd.join("four-minutes-pcm24.wav");
    write_pcm24_stereo_sparse_wav(&rejected_path, 240);
    let rejected = cli(
        &cwd,
        &[
            "analyze",
            "four-minutes-pcm24.wav",
            "--range",
            "236s:240s",
            "--json",
        ],
    );
    assert!(!rejected.status.success());
    assert!(
        String::from_utf8(rejected.stdout)
            .unwrap()
            .contains("\"resource\":\"wav_input_bytes\"")
    );
    let _ = fs::remove_dir_all(cwd);
}

#[test]
fn analyze_accepts_empty_wav_and_enforces_window_report_limit_without_truncating() {
    let cwd = dir();
    save_wav(&cwd.join("empty.wav"), vec![vec![]], PcmFormat::Pcm24);
    let empty = cli(&cwd, &["analyze", "empty.wav", "--json"]);
    assert!(
        empty.status.success(),
        "{}",
        String::from_utf8_lossy(&empty.stderr)
    );
    let report: String = String::from_utf8(empty.stdout).unwrap();
    assert!(report.contains("\"total_frames\":0"));
    assert!(report.contains("\"peak_dbfs\":null"));
    assert!(report.contains("\"windows\":[]"));
    let empty_spectrum = cli(
        &cwd,
        &[
            "analyze",
            "empty.wav",
            "--spectral",
            "--spectrum-bins",
            "--json",
        ],
    );
    assert!(empty_spectrum.status.success());
    let empty_spectrum = String::from_utf8(empty_spectrum.stdout).unwrap();
    assert!(empty_spectrum.contains("\"fft_window_count\":0"));
    assert!(empty_spectrum.contains("\"total_power\":null"));
    assert!(empty_spectrum.contains("\"bin_power\":null"));

    let samples = vec![0; 513];
    let channels = (0..64).map(|_| samples.clone()).collect();
    save_wav(&cwd.join("many_channels.wav"), channels, PcmFormat::Pcm16);
    let limited = cli(
        &cwd,
        &["analyze", "many_channels.wav", "--window", "1f", "--json"],
    );
    assert!(!limited.status.success());
    let report = String::from_utf8(limited.stdout).unwrap();
    assert!(report.contains("analysis_resource_limit_exceeded"));
    assert!(report.contains("analysis_window_channel_records"));
    let _ = fs::remove_dir_all(cwd);
}
