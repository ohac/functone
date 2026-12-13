use std::{
    fs,
    path::PathBuf,
    process::Command,
    sync::atomic::{AtomicUsize, Ordering},
};

static NEXT: AtomicUsize = AtomicUsize::new(0);
const SINE: &str = include_str!("../../../examples/early_cli/sine_project.json");
const JAZZ: &str = include_str!("../../../examples/early_cli/jazz_demo_project.json");
const PERCUSSION: &str =
    include_str!("../../../examples/early_cli/gm_percussion_sequence_project.json");

fn dir() -> PathBuf {
    let path = std::env::temp_dir().join(format!(
        "functone-e4a-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir_all(&path).unwrap();
    path
}

fn cli(cwd: &PathBuf, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_functone"))
        .current_dir(cwd)
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn help_is_successful_for_the_e4a_command_surface() {
    let cwd = dir();
    for args in [
        vec!["--help"],
        vec!["project", "--help"],
        vec!["project", "render", "--help"],
        vec!["project", "info", "--help"],
        vec!["project", "validate", "--help"],
        vec!["presets", "--help"],
    ] {
        let output = cli(&cwd, &args);
        assert!(
            output.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(!output.stdout.is_empty());
    }
    let _ = fs::remove_dir_all(cwd);
}

#[test]
fn omitted_and_explicit_render_defaults_produce_identical_wav() {
    let cwd = dir();
    fs::write(cwd.join("functone.json"), SINE).unwrap();
    let default = cli(&cwd, &["render"]);
    assert!(
        default.status.success(),
        "{}",
        String::from_utf8_lossy(&default.stderr)
    );
    let explicit = cli(
        &cwd,
        &[
            "project",
            "render",
            "functone.json",
            "--graph",
            "main",
            "--output",
            "audio",
            "-o",
            "explicit.wav",
        ],
    );
    assert!(
        explicit.status.success(),
        "{}",
        String::from_utf8_lossy(&explicit.stderr)
    );
    assert_eq!(
        fs::read(cwd.join("functone.wav")).unwrap(),
        fs::read(cwd.join("explicit.wav")).unwrap()
    );
    let project_default = cli(&cwd, &["project", "render"]);
    assert!(project_default.status.success());
    assert_eq!(
        fs::read(cwd.join("functone.wav")).unwrap(),
        fs::read(cwd.join("explicit.wav")).unwrap()
    );
    let alias_named = cli(&cwd, &["render", "functone.json", "-o", "alias.wav"]);
    assert!(alias_named.status.success());
    assert_eq!(
        fs::read(cwd.join("alias.wav")).unwrap(),
        fs::read(cwd.join("explicit.wav")).unwrap()
    );

    fs::write(cwd.join("song.json"), SINE).unwrap();
    let named = cli(&cwd, &["render", "song.json"]);
    assert!(
        named.status.success(),
        "{}",
        String::from_utf8_lossy(&named.stderr)
    );
    assert!(cwd.join("song.wav").is_file());
    let _ = fs::remove_dir_all(cwd);
}

#[test]
fn project_info_validate_and_wav_info_use_documented_defaults() {
    let cwd = dir();
    fs::write(cwd.join("functone.json"), SINE).unwrap();
    for args in [vec!["project", "info"], vec!["project", "info", "--json"]] {
        let result = cli(&cwd, &args);
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
    }
    let report = cli(&cwd, &["validate", "--json"]);
    assert!(
        report.status.success(),
        "{}",
        String::from_utf8_lossy(&report.stderr)
    );
    let json = String::from_utf8(report.stdout).unwrap();
    assert!(json.contains("\"valid\":true"));
    assert!(json.contains("\"audio_rendered\":false"));
    assert!(
        !cwd.join("functone.wav").exists(),
        "validate must not render audio"
    );
    assert!(cli(&cwd, &["project", "validate"]).status.success());

    assert!(cli(&cwd, &["render"]).status.success());
    assert!(cli(&cwd, &["info", "--json"]).status.success());
    let _ = fs::remove_dir_all(cwd);
}

#[test]
fn project_summary_and_render_plan_report_p0_jazz_counts() {
    let cwd = dir();
    fs::write(cwd.join("functone.json"), JAZZ).unwrap();
    let info = cli(&cwd, &["project", "info", "--json"]);
    assert!(
        info.status.success(),
        "{}",
        String::from_utf8_lossy(&info.stderr)
    );
    let text = String::from_utf8(info.stdout).unwrap();
    assert!(text.contains("\"sequence_count\":15"));
    assert!(text.contains("\"sequence_instance_count\":15"));
    assert!(text.contains("\"authored_note_count\":152"));
    assert!(text.contains("\"sequence_renderer_count\":6"));
    assert!(text.contains("\"voice_graph_count\":6"));

    let validate = cli(&cwd, &["validate", "--json"]);
    let text = String::from_utf8(validate.stdout).unwrap();
    assert!(
        validate.status.success(),
        "{}",
        String::from_utf8_lossy(&validate.stderr)
    );
    assert!(text.contains("\"expanded_notes\":416"));
    assert!(text.contains("\"output_frames\":1536000"));
    assert!(text.contains("\"output_channels\":2"));
    assert!(text.contains("\"renderer_output_frames_sum\":9216000"));
    assert!(text.contains("\"cumulative_voice_graph_node_frames\":11750400"));
    assert!(text.contains("\"intermediate_channel_frames\":15360000"));
    assert!(text.contains("\"maximum_gate_polyphony\":10"));
    let _ = fs::remove_dir_all(cwd);
}

#[test]
fn oversized_p0_length_is_rejected_in_preflight_with_resource_details() {
    let cwd = dir();
    // The six rendered arrangement sequences span 64 beats (16 bars); doubling
    // their explicit lengths reconstructs the P0 32-bar request.
    let oversized = JAZZ.replace("\"length\": \"64/1\"", "\"length\": \"128/1\"");
    fs::write(cwd.join("functone.json"), oversized).unwrap();
    let result = cli(&cwd, &["validate", "--json"]);
    assert!(
        !result.status.success(),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
    let report = String::from_utf8(result.stdout).unwrap();
    assert!(
        report.contains("\"code\":\"resource_limit_exceeded\""),
        "{report}"
    );
    assert!(report.contains("\"validation_report_version\":1"));
    assert!(report.contains("\"completion\":\"incomplete\""));
    assert!(report.contains("\"details\":{\"resource\":"));
    assert!(report.contains("renderer_output_frames_sum"), "{report}");
    assert!(report.contains("\"used\":"), "{report}");
    assert!(report.contains("\"limit\":"), "{report}");
    assert!(!report.contains("\"audio_rendered\":true"));
    let _ = fs::remove_dir_all(cwd);
}

#[test]
fn validate_json_returns_h1_parser_and_reader_diagnostics_with_locations() {
    let cwd = dir();
    let malformed = "{\n  \"metadata\": {\"name\": \"音楽\"},,\n}";
    fs::write(cwd.join("broken.json"), malformed).unwrap();
    let parse = cli(&cwd, &["validate", "broken.json", "--json"]);
    assert_eq!(parse.status.code(), Some(2));
    let parse_json = String::from_utf8(parse.stdout).unwrap();
    assert!(
        parse_json.contains("\"validation_report_version\":1"),
        "{parse_json}"
    );
    assert!(
        parse_json.contains("\"completion\":\"incomplete\""),
        "{parse_json}"
    );
    assert!(
        parse_json.contains("\"code\":\"invalid_json\""),
        "{parse_json}"
    );
    assert!(parse_json.contains("\"stage\":\"parse\""), "{parse_json}");
    assert!(
        parse_json.contains("\"source_span\":{\"byte_start\":"),
        "{parse_json}"
    );

    fs::write(
        cwd.join("duplicate.json"),
        r#"{"format_version":1,"format_version":1}"#,
    )
    .unwrap();
    let duplicate = cli(&cwd, &["validate", "duplicate.json", "--json"]);
    assert_eq!(duplicate.status.code(), Some(2));
    let duplicate_json = String::from_utf8(duplicate.stdout).unwrap();
    assert!(
        duplicate_json.contains("\"code\":\"duplicate_key\""),
        "{duplicate_json}"
    );

    let invalid_note = PERCUSSION.replace("\"id\": \"kick\"", "\"id\": \"Bad ID\"");
    fs::write(cwd.join("bad-note.json"), invalid_note).unwrap();
    let note = cli(&cwd, &["validate", "bad-note.json", "--json"]);
    assert_eq!(note.status.code(), Some(2));
    let note_json = String::from_utf8(note.stdout).unwrap();
    assert!(note_json.contains("\"code\":\"invalid_id\""), "{note_json}");
    assert!(
        note_json.contains("\"pointer\":\"/sequences/beat/notes/0/id\""),
        "{note_json}"
    );
    assert!(note_json.contains("\"constraint\":"), "{note_json}");
    assert!(
        note_json.contains("\"source_span\":{\"byte_start\":"),
        "{note_json}"
    );
    assert!(
        note_json.contains("\"blocked_operations\":[\"render\"]"),
        "{note_json}"
    );

    let invalid_instance =
        PERCUSSION.replace("\"id\": \"beat_repeat\"", "\"id\": \"Bad Instance\"");
    fs::write(cwd.join("bad-instance.json"), invalid_instance).unwrap();
    let instance = cli(&cwd, &["validate", "bad-instance.json", "--json"]);
    assert_eq!(instance.status.code(), Some(2));
    let instance_json = String::from_utf8(instance.stdout).unwrap();
    assert!(
        instance_json.contains("\"code\":\"invalid_id\""),
        "{instance_json}"
    );
    assert!(
        instance_json.contains("\"pointer\":\"/sequences/song/instances/0/id\""),
        "{instance_json}"
    );

    let _ = fs::remove_dir_all(cwd);
}

#[test]
fn validate_json_structures_missing_fields_types_and_unknown_operations() {
    let cwd = dir();
    let missing = SINE.replace("\"sample_rate\": 48000", "");
    fs::write(cwd.join("missing.json"), missing).unwrap();
    let result = cli(&cwd, &["validate", "missing.json", "--json"]);
    let report = String::from_utf8(result.stdout).unwrap();
    assert_eq!(result.status.code(), Some(2));
    assert!(report.contains("\"code\":\"missing_field\""), "{report}");
    assert!(report.contains("\"pointer\":\"/settings\""), "{report}");
    assert!(
        report.contains("\"field_name\":\"sample_rate\""),
        "{report}"
    );

    let wrong_type = SINE.replace("\"sample_rate\": 48000", "\"sample_rate\": \"48000\"");
    fs::write(cwd.join("wrong-type.json"), wrong_type).unwrap();
    let result = cli(&cwd, &["validate", "wrong-type.json", "--json"]);
    let report = String::from_utf8(result.stdout).unwrap();
    assert_eq!(result.status.code(), Some(2));
    assert!(
        report.contains("\"code\":\"invalid_value_type\""),
        "{report}"
    );
    assert!(
        report.contains("\"pointer\":\"/settings/sample_rate\""),
        "{report}"
    );
    assert!(
        report.contains("\"expected_type\":\"u32 integer\""),
        "{report}"
    );
    assert!(report.contains("\"actual_type\":\"string\""), "{report}");

    let unknown_field = SINE.replace("sample_rate", "unknown_rate");
    fs::write(cwd.join("unknown-field.json"), unknown_field).unwrap();
    let result = cli(&cwd, &["validate", "unknown-field.json", "--json"]);
    let report = String::from_utf8(result.stdout).unwrap();
    assert_eq!(result.status.code(), Some(2));
    assert!(report.contains("\"code\":\"unknown_field\""), "{report}");
    assert!(
        report.contains("\"pointer\":\"/settings/unknown_rate\""),
        "{report}"
    );
    assert!(
        report.contains("\"field_name\":\"unknown_rate\""),
        "{report}"
    );

    let unknown_operation = SINE.replace("\"op\": \"sine\"", "\"op\": \"unknown_voice\"");
    fs::write(cwd.join("unknown-operation.json"), unknown_operation).unwrap();
    let result = cli(&cwd, &["validate", "unknown-operation.json", "--json"]);
    let report = String::from_utf8(result.stdout).unwrap();
    assert_eq!(result.status.code(), Some(2));
    assert!(
        report.contains("\"code\":\"unknown_operation\""),
        "{report}"
    );
    assert!(
        report.contains("\"operation_id\":\"unknown_voice\""),
        "{report}"
    );
    assert!(
        report.contains("\"pointer\":\"/graphs/main/nodes/tone/op\""),
        "{report}"
    );

    let invalid_binding = SINE.replacen("\"kind\": \"literal\"", "\"kind\": \"parameter\"", 1);
    fs::write(cwd.join("invalid-binding.json"), invalid_binding).unwrap();
    let result = cli(&cwd, &["validate", "invalid-binding.json", "--json"]);
    let report = String::from_utf8(result.stdout).unwrap();
    assert_eq!(result.status.code(), Some(2));
    assert!(
        report.contains("\"code\":\"invalid_binding_context\""),
        "{report}"
    );
    assert!(
        report.contains("/graphs/main/nodes/tone/parameters/frequency_hz/kind"),
        "{report}"
    );

    let unknown_parameter = SINE.replace("frequency_hz", "unknown_frequency");
    fs::write(cwd.join("unknown-parameter.json"), unknown_parameter).unwrap();
    let result = cli(&cwd, &["validate", "unknown-parameter.json", "--json"]);
    let report = String::from_utf8(result.stdout).unwrap();
    assert_eq!(result.status.code(), Some(2));
    assert!(
        report.contains("\"code\":\"unknown_parameter\""),
        "{report}"
    );
    assert!(
        report.contains("\"parameter_id\":\"unknown_frequency\""),
        "{report}"
    );

    let _ = fs::remove_dir_all(cwd);
}

#[test]
fn missing_defaults_and_same_input_output_are_diagnosed_without_damage() {
    let cwd = dir();
    let missing = cli(&cwd, &["render"]);
    assert!(!missing.status.success());
    assert!(String::from_utf8_lossy(&missing.stderr).contains("functone.json"));

    fs::write(cwd.join("functone.json"), SINE).unwrap();
    let sentinel = fs::read(cwd.join("functone.json")).unwrap();
    let same = cli(&cwd, &["render", "functone.json", "-o", "functone.json"]);
    assert!(!same.status.success());
    assert_eq!(fs::read(cwd.join("functone.json")).unwrap(), sentinel);

    let bad = cli(&cwd, &["render", "--graph", "missing"]);
    assert!(!bad.status.success());
    assert!(String::from_utf8_lossy(&bad.stderr).contains("available Graph IDs"));
    let _ = fs::remove_dir_all(cwd);
}

#[test]
fn explicit_graph_and_output_override_the_conventions() {
    let cwd = dir();
    let project = SINE
        .replace("\"main\"", "\"alternate\"")
        .replace("\"audio\": {", "\"sound\": {");
    fs::write(cwd.join("song.json"), project).unwrap();
    let result = cli(
        &cwd,
        &[
            "render",
            "song.json",
            "--graph",
            "alternate",
            "--output",
            "sound",
        ],
    );
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(cwd.join("song.wav").is_file());

    let bad = cli(
        &cwd,
        &[
            "render",
            "song.json",
            "--graph",
            "alternate",
            "--output",
            "missing",
        ],
    );
    assert!(!bad.status.success());
    assert!(String::from_utf8_lossy(&bad.stderr).contains("available Output IDs"));
    let _ = fs::remove_dir_all(cwd);
}
