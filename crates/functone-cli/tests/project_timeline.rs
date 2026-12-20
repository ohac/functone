use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
    sync::atomic::{AtomicUsize, Ordering},
};

const FREQUENCY: &str = include_str!("../../../examples/ai1c_trials/frequency_of_blue.json");
const TEMPO: &str = include_str!("../../../examples/early_cli/tempo_map_discovery_project.json");
const SAMPLES: &str = include_str!("../../../examples/early_cli/tempo_map_one_shot_project.json");
const SINE_PITCH_CURVE: &str = include_str!("../../../examples/authoring/sine_pitch_curve.json");
static NEXT: AtomicUsize = AtomicUsize::new(0);

fn dir() -> PathBuf {
    let path = std::env::temp_dir().join(format!(
        "functone-ai3b-{}-{}",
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

#[test]
fn timeline_summary_and_occurrences_retain_source_and_repeat_path() {
    let cwd = dir();
    let path = cwd.join("song.json");
    fs::write(&path, FREQUENCY).unwrap();
    let before = fs::read(&path).unwrap();
    let summary = cli(&cwd, &["project", "timeline", "song.json", "--json"]);
    assert!(summary.status.success());
    let summary = String::from_utf8(summary.stdout).unwrap();
    assert!(summary.contains("\"expanded_note_count\":456"));
    assert!(summary.contains("\"logical_sequence_end_frame\":1536000"));
    assert!(summary.contains("\"audio_rendered\":false"));
    let bass = cli(
        &cwd,
        &[
            "project",
            "timeline",
            "song.json",
            "--range",
            "8s:12s",
            "--renderer",
            "bass",
            "--json",
        ],
    );
    assert!(bass.status.success());
    let bass = String::from_utf8(bass.stdout).unwrap();
    assert!(bass.contains("\"repeat_index\":4"));
    assert!(bass.contains("\"json_pointer\":\"/sequences/bass_phrase/notes/0\""));
    assert!(bass.contains("\"start_frame\":384000"));
    assert!(bass.contains("\"authored_relative_start_beat\":\"0/1\""));
    assert!(bass.contains("\"effective_start_beat\":\"16/1\""));
    assert_eq!(fs::read(&path).unwrap(), before);
    assert!(!cwd.join("song.wav").exists());
    let _ = fs::remove_dir_all(cwd);
}

#[test]
fn timeline_supports_rational_beat_ranges_onset_and_explicit_truncation() {
    let cwd = dir();
    fs::write(cwd.join("song.json"), FREQUENCY).unwrap();
    let beat = cli(
        &cwd,
        &[
            "project",
            "timeline",
            "song.json",
            "--beats",
            "16:17",
            "--renderer",
            "bass",
            "--match",
            "onset",
            "--limit",
            "1",
            "--json",
        ],
    );
    assert!(beat.status.success());
    let beat = String::from_utf8(beat.stdout).unwrap();
    assert!(beat.contains("\"basis\":\"post_swing_musical_beats\""));
    assert!(beat.contains("\"truncated\":true"));
    assert!(beat.contains("\"status\":\"partial\""));
    assert!(beat.contains("\"matching_occurrence_count\":2"));
    assert!(beat.contains("\"occurrence_limit\":1"));
    let unknown = cli(
        &cwd,
        &[
            "project",
            "timeline",
            "song.json",
            "--renderer",
            "missing",
            "--json",
        ],
    );
    assert_eq!(unknown.status.code(), Some(2));
    assert!(
        String::from_utf8(unknown.stdout)
            .unwrap()
            .contains("timeline_unavailable")
    );
    let _ = fs::remove_dir_all(cwd);
}

#[test]
fn timeline_resource_excess_fails_without_expanding_unbounded_repeat() {
    let cwd = dir();
    let huge = FREQUENCY.replace("\"repeat\": 16", "\"repeat\": 1000000");
    fs::write(cwd.join("song.json"), huge).unwrap();
    let result = cli(
        &cwd,
        &[
            "project",
            "timeline",
            "song.json",
            "--renderer",
            "bass",
            "--all",
            "--json",
        ],
    );
    assert_eq!(result.status.code(), Some(2));
    assert!(
        String::from_utf8(result.stdout)
            .unwrap()
            .contains("timeline_unavailable")
    );
    assert!(!cwd.join("song.wav").exists());
    let _ = fs::remove_dir_all(cwd);
}

#[test]
fn timeline_reports_expanded_pitch_curve_frames_frequency_and_transpose() {
    let cwd = dir();
    fs::write(cwd.join("song.json"), SINE_PITCH_CURVE).unwrap();
    let result = cli(
        &cwd,
        &["project", "timeline", "song.json", "--all", "--json"],
    );
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let report = String::from_utf8(result.stdout).unwrap();
    assert!(report.contains("\"pitch_curve\":[{\"at_gate_fraction\":\"0/1\",\"frame_offset\":0"));
    assert!(report.contains("\"frame_offset\":8333"));
    assert!(report.contains("\"frame_offset\":16667"));
    assert!(report.contains("\"frame_offset\":25000"));
    assert!(report.contains("\"frequency_hz\":415.304697579945"));
    assert!(report.contains("\"repeat_index\":1"));
    assert!(report.contains("\"parent_sequence_id\":\"arrangement\",\"instance_id\":\"phrase_b\""));
    assert!(report.contains("\"frequency_hz\":391.995435981749"));

    let tie_case = SINE_PITCH_CURVE
        .replace("\"gate\": \"3/4\"", "\"gate\": \"1/1\"")
        .replace(
            "\"at_gate_fraction\": \"1/3\"",
            "\"at_gate_fraction\": \"1/9600\"",
        );
    fs::write(cwd.join("tie.json"), tie_case).unwrap();
    let tie = cli(
        &cwd,
        &["project", "timeline", "tie.json", "--all", "--json"],
    );
    assert!(
        tie.status.success(),
        "{}",
        String::from_utf8_lossy(&tie.stderr)
    );
    assert!(
        String::from_utf8(tie.stdout)
            .unwrap()
            .contains("\"frame_offset\":2")
    );
    let _ = fs::remove_dir_all(cwd);
}

#[test]
fn timeline_uses_the_renderers_piecewise_tempo_map_frame_positions() {
    let cwd = dir();
    fs::write(cwd.join("song.json"), TEMPO).unwrap();
    let result = cli(
        &cwd,
        &["project", "timeline", "song.json", "--all", "--json"],
    );
    assert!(result.status.success());
    let report = String::from_utf8(result.stdout).unwrap();
    assert!(report.contains("\"logical_sequence_end_frame\":112000"));
    assert!(report.contains("\"note_id\":\"c4\""));
    assert!(report.contains("\"note_id\":\"c4\",\"json_pointer\":\"/sequences/melody/notes/0\""));
    assert!(report.contains("\"authored_relative_start_beat\":\"0/1\",\"effective_start_beat\":\"0/1\",\"duration_beats\":\"1/1\",\"gate_beats\":\"9/10\",\"start_frame\":0"));
    assert!(report.contains("\"note_id\":\"e4\",\"json_pointer\":\"/sequences/melody/notes/1\""));
    assert!(report.contains("\"authored_relative_start_beat\":\"1/1\",\"effective_start_beat\":\"1/1\",\"duration_beats\":\"1/1\",\"gate_beats\":\"9/10\",\"start_frame\":24000"));
    assert!(report.contains("\"note_id\":\"c5\",\"json_pointer\":\"/sequences/melody/notes/3\""));
    assert!(report.contains("\"authored_relative_start_beat\":\"3/1\",\"effective_start_beat\":\"3/1\",\"duration_beats\":\"1/1\",\"gate_beats\":\"9/10\",\"start_frame\":80000"));
    let _ = fs::remove_dir_all(cwd);
}

#[test]
fn timeline_explicitly_rejects_sample_renderers_and_reports_malformed_json() {
    let cwd = dir();
    fs::write(cwd.join("song.json"), SAMPLES).unwrap();
    let sample_renderer = cli(
        &cwd,
        &[
            "project",
            "timeline",
            "song.json",
            "--renderer",
            "cymbal_samples",
            "--json",
        ],
    );
    assert_eq!(sample_renderer.status.code(), Some(2));
    let sample_report = String::from_utf8(sample_renderer.stdout).unwrap();
    assert!(sample_report.contains("timeline_unavailable"));
    assert!(sample_report.contains("Sample Renderer `cymbal_samples` is not included"));

    fs::write(cwd.join("broken.json"), "{\"format_version\":").unwrap();
    let broken = cli(&cwd, &["project", "timeline", "broken.json", "--json"]);
    assert_eq!(broken.status.code(), Some(2));
    let broken_report = String::from_utf8(broken.stdout).unwrap();
    assert!(broken_report.contains("timeline_unavailable"));
    assert!(!cwd.join("song.wav").exists());
    assert!(!cwd.join("broken.wav").exists());
    let _ = fs::remove_dir_all(cwd);
}
