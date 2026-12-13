use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
    sync::atomic::{AtomicUsize, Ordering},
};

const TEMPO: &str = include_str!("../../../examples/early_cli/tempo_map_discovery_project.json");
const ARRANGEMENT: &str = include_str!("../../../examples/early_cli/multi_part_project.json");
const PERCUSSION: &str =
    include_str!("../../../examples/early_cli/gm_percussion_sequence_project.json");
static NEXT: AtomicUsize = AtomicUsize::new(0);

fn dir() -> PathBuf {
    let path = std::env::temp_dir().join(format!(
        "functone-ai3c-{}-{}",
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
fn note_edit_batch_dry_run_then_atomic_output_is_semantic_and_source_is_unchanged() {
    let cwd = dir();
    fs::write(cwd.join("source.json"), TEMPO).unwrap();
    let request = r#"{"edit_version":1,"operations":[{"action":"transpose_notes","selection":{"kind":"definition","sequence_id":"melody","note_ids":["c4"]},"semitones":2},{"action":"scale_note_amplitude","selection":{"sequence_id":"melody","note_ids":["c4"]},"factor":1.1},{"action":"shift_notes","selection":{"sequence_id":"melody","note_ids":["c4"]},"beats":"1/4"}]}"#;
    fs::write(cwd.join("edits.json"), request).unwrap();
    let original = fs::read(cwd.join("source.json")).unwrap();
    let dry = cli(
        &cwd,
        &[
            "project",
            "edit",
            "source.json",
            "--edits",
            "edits.json",
            "--output",
            "candidate.json",
            "--dry-run",
            "--json",
        ],
    );
    assert!(
        dry.status.success(),
        "{}",
        String::from_utf8_lossy(&dry.stderr)
    );
    let report = String::from_utf8(dry.stdout).unwrap();
    assert!(report.contains("\"status\":\"success\""), "{report}");
    assert!(report.contains("\"dry_run\":true"));
    assert!(report.contains("\"saved\":false"));
    assert!(report.contains("\"selected_notes\":1"));
    assert!(report.contains("\"note_ids\":[\"c4\"]"));
    assert!(report.contains("\"parameters\":{\"semitones\":2}"));
    assert!(!cwd.join("candidate.json").exists());

    let save = cli(
        &cwd,
        &[
            "project",
            "edit",
            "source.json",
            "--edits",
            "edits.json",
            "--output",
            "candidate.json",
            "--json",
        ],
    );
    assert!(
        save.status.success(),
        "{}",
        String::from_utf8_lossy(&save.stderr)
    );
    assert!(
        String::from_utf8(save.stdout)
            .unwrap()
            .contains("\"saved\":true")
    );
    assert_eq!(fs::read(cwd.join("source.json")).unwrap(), original);
    let candidate = fs::read_to_string(cwd.join("candidate.json")).unwrap();
    assert!(candidate.contains("\"value\": \"62\""));
    assert!(candidate.contains("\"start\": \"1/4\""));
    assert!(candidate.contains("\"amplitude\": 0.275"));
    assert!(candidate.contains("\"id\": \"e4\""));
    let valid = cli(&cwd, &["validate", "candidate.json", "--json"]);
    assert!(
        valid.status.success(),
        "{}",
        String::from_utf8_lossy(&valid.stdout)
    );
    let timeline = cli(
        &cwd,
        &[
            "project",
            "timeline",
            "candidate.json",
            "--sequence",
            "melody",
            "--all",
            "--json",
        ],
    );
    assert!(
        String::from_utf8(timeline.stdout)
            .unwrap()
            .contains("\"start_frame\":6000")
    );

    let protected = cli(
        &cwd,
        &[
            "project",
            "edit",
            "source.json",
            "--edits",
            "edits.json",
            "--output",
            "candidate.json",
            "--json",
        ],
    );
    assert!(
        String::from_utf8(protected.stdout)
            .unwrap()
            .contains("already exists")
    );
    assert!(!protected.status.success());
    assert_eq!(
        fs::read_to_string(cwd.join("candidate.json")).unwrap(),
        candidate
    );
    let _ = fs::remove_dir_all(cwd);
}

#[test]
fn pan_is_supported_on_stereo_notes_and_occurrence_edits_are_rejected() {
    let cwd = dir();
    let stereo = TEMPO.replace(
        "\"output_channels\": { \"kind\": \"literal\", \"value\": 1 }",
        "\"output_channels\": { \"kind\": \"literal\", \"value\": 2 }",
    );
    fs::write(cwd.join("source.json"), stereo).unwrap();
    fs::write(cwd.join("pan.json"), r#"{"edit_version":1,"operations":[{"action":"set_note_pan","selection":{"sequence_id":"melody","note_ids":["c4"]},"pan":-0.4}]}"#).unwrap();
    let result = cli(
        &cwd,
        &[
            "project",
            "edit",
            "source.json",
            "--edits",
            "pan.json",
            "--output",
            "panned.json",
            "--json",
        ],
    );
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stdout)
    );
    let panned = fs::read_to_string(cwd.join("panned.json")).unwrap();
    assert!(panned.contains("\"pan\":-0.4"));

    fs::write(cwd.join("occurrence.json"), r#"{"edit_version":1,"operations":[{"action":"set_note_pan","selection":{"kind":"occurrence","sequence_id":"melody","note_ids":["c4"]},"pan":0.2}]}"#).unwrap();
    let rejected = cli(
        &cwd,
        &[
            "project",
            "edit",
            "source.json",
            "--edits",
            "occurrence.json",
            "--dry-run",
            "--json",
        ],
    );
    let rejected_report = String::from_utf8(rejected.stdout).unwrap();
    assert!(!rejected.status.success());
    assert!(
        rejected_report.contains("Occurrence edits are not supported"),
        "stdout={rejected_report} stderr={}",
        String::from_utf8_lossy(&rejected.stderr)
    );
    let _ = fs::remove_dir_all(cwd);
}

#[test]
fn sequence_clone_and_instance_detach_preserve_rendered_audio() {
    let cwd = dir();
    fs::write(cwd.join("source.json"), ARRANGEMENT).unwrap();
    fs::write(cwd.join("edits.json"), r#"{"edit_version":1,"operations":[{"action":"clone_sequence","sequence_id":"phrase","new_sequence_id":"phrase_copy"},{"action":"detach_instance","parent_sequence_id":"song","instance_id":"phrase_a","new_sequence_id":"phrase_a_detached"}]}"#).unwrap();
    let before = cli(&cwd, &["render", "source.json", "-o", "before.wav"]);
    assert!(
        before.status.success(),
        "{}",
        String::from_utf8_lossy(&before.stderr)
    );
    let edit = cli(
        &cwd,
        &[
            "project",
            "edit",
            "source.json",
            "--edits",
            "edits.json",
            "--output",
            "detached.json",
            "--json",
        ],
    );
    assert!(
        edit.status.success(),
        "{}",
        String::from_utf8_lossy(&edit.stdout)
    );
    let json = fs::read_to_string(cwd.join("detached.json")).unwrap();
    assert!(json.contains("\"phrase_copy\""));
    assert!(json.contains("\"phrase_a_detached\""));
    assert!(json.contains("\"phrase_a_detached\""));
    let after = cli(&cwd, &["render", "detached.json", "-o", "after.wav"]);
    assert!(
        after.status.success(),
        "{}",
        String::from_utf8_lossy(&after.stderr)
    );
    assert_eq!(
        fs::read(cwd.join("before.wav")).unwrap(),
        fs::read(cwd.join("after.wav")).unwrap()
    );
    let _ = fs::remove_dir_all(cwd);
}

#[test]
fn failed_batch_and_stale_input_hash_do_not_publish_output() {
    let cwd = dir();
    fs::write(cwd.join("source.json"), TEMPO).unwrap();
    fs::write(cwd.join("bad.json"), r#"{"edit_version":1,"operations":[{"action":"shift_notes","selection":{"sequence_id":"melody","note_ids":["c4"]},"beats":"1/2"},{"action":"set_note_pan","selection":{"sequence_id":"melody","note_ids":["missing"]},"pan":0.5}]}"#).unwrap();
    let failed = cli(
        &cwd,
        &[
            "project",
            "edit",
            "source.json",
            "--edits",
            "bad.json",
            "--output",
            "should-not-exist.json",
            "--json",
        ],
    );
    assert!(
        String::from_utf8(failed.stdout)
            .unwrap()
            .contains("\"saved\":false")
    );
    assert!(!failed.status.success());
    assert!(!cwd.join("should-not-exist.json").exists());
    fs::write(cwd.join("stale.json"), r#"{"edit_version":1,"input_sha256":"0000000000000000000000000000000000000000000000000000000000000000","operations":[{"action":"clone_sequence","sequence_id":"melody","new_sequence_id":"copy"}]}"#).unwrap();
    let stale = cli(
        &cwd,
        &[
            "project",
            "edit",
            "source.json",
            "--edits",
            "stale.json",
            "--dry-run",
            "--json",
        ],
    );
    assert!(!stale.status.success());
    assert!(
        String::from_utf8(stale.stdout)
            .unwrap()
            .contains("input_hash_mismatch")
    );
    fs::write(
        cwd.join("unknown.json"),
        r#"{"edit_version":1,"operations":[{"action":"mystery"}]}"#,
    )
    .unwrap();
    let unknown = cli(
        &cwd,
        &[
            "project",
            "edit",
            "source.json",
            "--edits",
            "unknown.json",
            "--dry-run",
            "--json",
        ],
    );
    assert!(!unknown.status.success());
    let unknown_report = String::from_utf8(unknown.stdout).unwrap();
    assert!(unknown_report.starts_with('{'));
    assert!(unknown_report.contains("\"status\":\"failed\""));
    assert!(unknown_report.contains("\"code\":\"edit_request_invalid\""));
    let _ = fs::remove_dir_all(cwd);
}

#[test]
fn rejects_out_of_range_pan_and_melodic_transpose_of_gm_percussion() {
    let cwd = dir();
    fs::write(
        cwd.join("stereo.json"),
        TEMPO.replace(
            "\"output_channels\": { \"kind\": \"literal\", \"value\": 1 }",
            "\"output_channels\": { \"kind\": \"literal\", \"value\": 2 }",
        ),
    )
    .unwrap();
    fs::write(cwd.join("bad_pan.json"), r#"{"edit_version":1,"operations":[{"action":"set_note_pan","selection":{"sequence_id":"melody","note_ids":["c4"]},"pan":1.01}]}"#).unwrap();
    let pan = cli(
        &cwd,
        &[
            "project",
            "edit",
            "stereo.json",
            "--edits",
            "bad_pan.json",
            "--dry-run",
            "--json",
        ],
    );
    assert!(!pan.status.success());
    assert!(
        String::from_utf8(pan.stdout)
            .unwrap()
            .contains("set_note_pan pan must be finite and in [-1, 1]")
    );

    fs::write(cwd.join("drums.json"), PERCUSSION).unwrap();
    fs::write(cwd.join("transpose_drum.json"), r#"{"edit_version":1,"operations":[{"action":"transpose_notes","selection":{"sequence_id":"beat","note_ids":["kick"]},"semitones":1}]}"#).unwrap();
    let percussion = cli(
        &cwd,
        &[
            "project",
            "edit",
            "drums.json",
            "--edits",
            "transpose_drum.json",
            "--dry-run",
            "--json",
        ],
    );
    assert!(!percussion.status.success());
    assert!(
        String::from_utf8(percussion.stdout)
            .unwrap()
            .contains("GM Percussion")
    );
    let _ = fs::remove_dir_all(cwd);
}
