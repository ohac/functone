use std::{
    fmt::Write as _,
    fs,
    path::PathBuf,
    process::{Command, Output},
    sync::atomic::{AtomicUsize, Ordering},
};

use sha2::{Digest, Sha256};

const SINE: &str = include_str!("../../../examples/early_cli/sine_project.json");
const FREQUENCY: &str = include_str!("../../../examples/ai1c_trials/frequency_of_blue.json");
const DRUMS: &str = include_str!("../../../examples/early_cli/gm_percussion_sequence_project.json");
static NEXT: AtomicUsize = AtomicUsize::new(0);

fn dir() -> PathBuf {
    let path = std::env::temp_dir().join(format!(
        "functone-ai2b-{}-{}",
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

fn sha256(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut hex = String::with_capacity(64);
    for byte in digest {
        write!(&mut hex, "{byte:02x}").unwrap();
    }
    hex
}

#[test]
fn validate_json_reports_resource_headroom_for_frequency_of_blue() {
    let cwd = dir();
    fs::write(cwd.join("frequency.json"), FREQUENCY).unwrap();
    let report = cli(&cwd, &["validate", "frequency.json", "--json"]);
    assert!(
        report.status.success(),
        "{}",
        String::from_utf8_lossy(&report.stdout)
    );
    let report = String::from_utf8(report.stdout).unwrap();
    assert!(report.contains("\"resource_usage_version\":1"));
    assert!(report.contains("\"status\":\"complete\""));
    assert!(report.contains("\"id\":\"expanded_sample_placements\",\"unit\":\"placements\",\"used\":0,\"limit\":1024,\"remaining\":1024,\"excess\":0,\"usage_ratio\":0.00000000,\"exceeded\":false"));
    assert!(report.contains("\"id\":\"cumulative_voice_graph_node_frames\",\"unit\":\"node_frames\",\"used\":15849600,\"limit\":16000000,\"remaining\":150400,\"excess\":0,\"usage_ratio\":0.99060000,\"exceeded\":false"));
    assert!(report.contains("\"id\":\"intermediate_channel_frames\",\"unit\":\"channel_frames\",\"used\":15360000,\"limit\":16000000,\"remaining\":640000,\"excess\":0,\"usage_ratio\":0.96000000,\"exceeded\":false"));
    let _ = fs::remove_dir_all(cwd);
}

#[test]
fn graph_preflight_marks_unmeasured_resources_instead_of_zero() {
    let cwd = dir();
    fs::write(cwd.join("song.json"), SINE).unwrap();
    let report = cli(&cwd, &["validate", "song.json", "--json"]);
    assert!(report.status.success());
    let report = String::from_utf8(report.stdout).unwrap();
    assert!(report.contains("\"status\":\"partial\""));
    assert!(report.contains("\"id\":\"expanded_notes\",\"unit\":\"notes\",\"used\":null,\"limit\":1024,\"remaining\":null,\"excess\":null,\"usage_ratio\":null,\"exceeded\":null"));
    assert!(report.contains("\"availability\":\"not_computed\""));

    let at_limit = cli(
        &cwd,
        &[
            "validate",
            "song.json",
            "--limit",
            "output_frames=48000",
            "--json",
        ],
    );
    assert!(at_limit.status.success());
    let report = String::from_utf8(at_limit.stdout).unwrap();
    assert!(report.contains("\"id\":\"output_frames\",\"unit\":\"frames\",\"used\":48000,\"limit\":48000,\"remaining\":0,\"excess\":0,\"usage_ratio\":1.00000000,\"exceeded\":false"));
    let _ = fs::remove_dir_all(cwd);
}

#[test]
fn resource_failure_has_remaining_excess_and_preserves_existing_render_output() {
    let cwd = dir();
    fs::write(cwd.join("song.json"), SINE).unwrap();
    let rejected = cli(
        &cwd,
        &[
            "validate",
            "song.json",
            "--limit",
            "output_frames=1",
            "--json",
        ],
    );
    assert!(!rejected.status.success());
    let report = String::from_utf8(rejected.stdout).unwrap();
    assert!(report.contains("\"resource_usage_version\":1"));
    assert!(report.contains("\"used\":48000,\"limit\":1,\"remaining\":0,\"excess\":47999"));
    assert!(report.contains("\"usage_ratio\":48000.00000000"));
    assert!(
        report.contains("\"id\":\"renderer_output_frames_sum\",\"unit\":\"frames\",\"used\":null")
    );
    assert!(report.contains("\"availability\":\"not_computed\""));
    let zero_limit = cli(
        &cwd,
        &[
            "validate",
            "song.json",
            "--limit",
            "output_frames=0",
            "--json",
        ],
    );
    assert!(!zero_limit.status.success());
    assert!(String::from_utf8_lossy(&zero_limit.stdout)
        .contains("\"used\":48000,\"limit\":0,\"remaining\":0,\"excess\":48000,\"usage_ratio\":null,\"exceeded\":true"));

    fs::write(cwd.join("protected.wav"), b"keep this file").unwrap();
    let rejected = cli(
        &cwd,
        &[
            "render",
            "song.json",
            "--limit",
            "output_frames=1",
            "-o",
            "protected.wav",
            "--json",
        ],
    );
    assert!(!rejected.status.success());
    assert!(String::from_utf8_lossy(&rejected.stdout).contains("\"status\":\"failed\""));
    assert_eq!(
        fs::read(cwd.join("protected.wav")).unwrap(),
        b"keep this file"
    );
    let _ = fs::remove_dir_all(cwd);
}

#[test]
fn render_json_statistics_match_info_and_file_hash() {
    let cwd = dir();
    fs::write(cwd.join("song.json"), SINE).unwrap();
    let rendered = cli(
        &cwd,
        &[
            "render",
            "song.json",
            "--format",
            "pcm16",
            "--stats",
            "--json",
            "-o",
            "song.wav",
        ],
    );
    assert!(
        rendered.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&rendered.stderr)
    );
    let report = String::from_utf8(rendered.stdout).unwrap();
    assert!(report.contains("\"render_report_version\":1"));
    assert!(report.contains("\"status\":\"success\""));
    assert!(report.contains("\"frames\":48000"));
    assert!(report.contains("\"encoding\":\"PCM16\""));
    let wav = fs::read(cwd.join("song.wav")).unwrap();
    assert!(report.contains(&format!("\"sha256\":\"{}\"", sha256(&wav))));

    let info = cli(&cwd, &["info", "song.wav", "--stats", "--json"]);
    assert!(info.status.success());
    let info = String::from_utf8(info.stdout).unwrap();
    assert!(report.contains(&format!("\"statistics\":{}", info.trim())));

    fs::write(cwd.join("drums.json"), DRUMS).unwrap();
    let preview = cli(
        &cwd,
        &[
            "render",
            "drums.json",
            "--range",
            "0.1s:0.2s",
            "--preview",
            "--json",
            "-o",
            "preview.wav",
        ],
    );
    assert!(
        preview.status.success(),
        "{}",
        String::from_utf8_lossy(&preview.stderr)
    );
    let preview = String::from_utf8(preview.stdout).unwrap();
    assert!(preview.contains("\"mode\":\"preview\""));
    assert!(preview.contains("\"frames\":4800"));
    assert!(preview.contains("composition_effect_history_resets_at_range_start"));

    let exact = cli(
        &cwd,
        &[
            "render",
            "drums.json",
            "--range",
            "0.1s:0.2s",
            "--json",
            "-o",
            "exact.wav",
        ],
    );
    assert!(
        exact.status.success(),
        "{}",
        String::from_utf8_lossy(&exact.stderr)
    );
    let exact = String::from_utf8(exact.stdout).unwrap();
    assert!(exact.contains("\"mode\":\"exact_range\""));
    assert!(exact.contains("\"full_render_then_crop\":true"));

    let invalid = cli(&cwd, &["render", "song.json", "--range", "bad", "--json"]);
    assert!(!invalid.status.success());
    assert!(String::from_utf8_lossy(&invalid.stdout).contains("\"status\":\"failed\""));

    fs::write(cwd.join("bad.json"), "{ invalid").unwrap();
    let invalid_project = cli(&cwd, &["render", "bad.json", "--json"]);
    assert!(!invalid_project.status.success());
    let report = String::from_utf8(invalid_project.stdout).unwrap();
    assert!(report.contains("\"render_report_version\":1"));
    assert!(report.contains("\"status\":\"failed\""));
    assert!(report.contains("\"code\":\"invalid_json\""));
    let _ = fs::remove_dir_all(cwd);
}
