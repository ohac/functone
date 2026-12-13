use std::{
    fs,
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
    let audio = AudioBuffer::from_channels(
        channels
            .into_iter()
            .map(|channel| channel.into_iter().map(Sample::from_raw).collect())
            .collect(),
    )
    .unwrap();
    let bytes = encode_wav(&audio, SampleRate::new(4).unwrap(), format).unwrap();
    fs::write(path, bytes).unwrap();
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
        )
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
