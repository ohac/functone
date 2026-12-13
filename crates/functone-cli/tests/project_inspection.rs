use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
    sync::atomic::{AtomicUsize, Ordering},
};

const FREQUENCY: &str = include_str!("../../../examples/ai1c_trials/frequency_of_blue.json");
const ONE_SHOT: &str = include_str!("../../../examples/early_cli/tempo_map_one_shot_project.json");
static NEXT: AtomicUsize = AtomicUsize::new(0);

fn dir() -> PathBuf {
    let path = std::env::temp_dir().join(format!(
        "functone-ai3a-{}-{}",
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
fn project_graph_node_sequence_and_references_are_selective_and_read_only() {
    let cwd = dir();
    let path = cwd.join("song.json");
    fs::write(&path, FREQUENCY).unwrap();
    let original = fs::read(&path).unwrap();

    let project = cli(&cwd, &["project", "inspect", "song.json", "--json"]);
    assert!(project.status.success());
    let project = String::from_utf8(project.stdout).unwrap();
    assert!(project.contains("\"renderability\":\"not_assessed\""));
    assert!(project.contains("\"preflight_run\":false"));
    assert!(project.contains("\"sequences\":{\"count\":6"));

    let graph = cli(
        &cwd,
        &[
            "project",
            "inspect",
            "song.json",
            "--graph",
            "main",
            "--json",
        ],
    );
    assert!(graph.status.success());
    let graph = String::from_utf8(graph.stdout).unwrap();
    assert!(graph.contains("\"node_count\":5"));
    assert!(graph.contains("\"operation_id\":\"reverb\""));

    let node = cli(
        &cwd,
        &[
            "project",
            "inspect",
            "song.json",
            "--graph",
            "main",
            "--node",
            "room",
            "--json",
        ],
    );
    assert!(node.status.success());
    let node = String::from_utf8(node.stdout).unwrap();
    assert!(node.contains("\"pointer\":\"/graphs/main/nodes/room\""));
    assert!(node.contains("\"explicit_fields\""));

    let sequence = cli(
        &cwd,
        &[
            "project",
            "inspect",
            "song.json",
            "--sequence",
            "piano_phrase",
            "--json",
        ],
    );
    assert!(sequence.status.success());
    let sequence = String::from_utf8(sequence.stdout).unwrap();
    assert!(sequence.contains("/sequences/piano_phrase/notes/0"));
    assert!(!sequence.contains("occurrences"));

    let refs = cli(
        &cwd,
        &[
            "project",
            "references",
            "song.json",
            "--sequence",
            "piano_phrase",
            "--json",
        ],
    );
    assert!(refs.status.success());
    let refs = String::from_utf8(refs.stdout).unwrap();
    assert!(refs.contains("\"scope\":\"direct\""));
    assert!(refs.contains("\"reference_count\":4"));
    assert!(refs.contains("/sequences/piano_song/instances/0/sequence"));

    let renderer_ref = cli(
        &cwd,
        &[
            "project",
            "references",
            "song.json",
            "--sequence",
            "piano_song",
            "--json",
        ],
    );
    assert!(renderer_ref.status.success());
    let renderer_ref = String::from_utf8(renderer_ref.stdout).unwrap();
    assert!(renderer_ref.contains("\"reference_count\":1"));
    assert!(renderer_ref.contains("/graphs/main/nodes/piano/sequence/value"));

    let voice_ref = cli(
        &cwd,
        &[
            "project",
            "references",
            "song.json",
            "--graph",
            "piano_voice",
            "--json",
        ],
    );
    assert!(voice_ref.status.success());
    let voice_ref = String::from_utf8(voice_ref.stdout).unwrap();
    assert!(voice_ref.contains("\"reference_count\":1"));
    assert!(voice_ref.contains("/graphs/main/nodes/piano/voice/graph"));

    let node_refs = cli(
        &cwd,
        &[
            "project",
            "references",
            "song.json",
            "--node",
            "room",
            "--json",
        ],
    );
    assert!(node_refs.status.success());
    assert!(
        String::from_utf8(node_refs.stdout)
            .unwrap()
            .contains("/graphs/main/outputs/audio/source/node")
    );

    assert_eq!(fs::read(&path).unwrap(), original);
    assert!(!cwd.join("song.wav").exists());
    let _ = fs::remove_dir_all(cwd);
}

#[test]
fn inspection_can_read_unresolved_reference_and_large_repeat_without_preflight() {
    let cwd = dir();
    let changed = FREQUENCY.replace(
        "\"sequence\": \"piano_phrase\"",
        "\"sequence\": \"missing_phrase\"",
    );
    fs::write(cwd.join("broken.json"), changed).unwrap();

    let unresolved_validation = cli(&cwd, &["validate", "broken.json", "--json"]);
    assert_eq!(unresolved_validation.status.code(), Some(2));

    let large = FREQUENCY.replace("\"repeat\": 16", "\"repeat\": 1000000");
    fs::write(cwd.join("large.json"), large).unwrap();
    let validation = cli(&cwd, &["validate", "large.json", "--json"]);
    assert_eq!(validation.status.code(), Some(2));
    assert!(
        String::from_utf8(validation.stdout)
            .unwrap()
            .contains("resource_limit_exceeded")
    );

    let sequence = cli(
        &cwd,
        &[
            "project",
            "references",
            "broken.json",
            "--sequence",
            "missing_phrase",
            "--json",
        ],
    );
    assert!(sequence.status.success());
    let sequence = String::from_utf8(sequence.stdout).unwrap();
    assert!(sequence.contains("\"exists\":false"));
    assert!(sequence.contains("\"reference_count\":4"));

    let inspect = cli(&cwd, &["project", "inspect", "broken.json", "--json"]);
    assert!(inspect.status.success());
    let inspect = String::from_utf8(inspect.stdout).unwrap();
    assert!(inspect.contains("\"preflight_run\":false"));
    assert!(inspect.contains("\"status\":\"complete\""));

    let inspect_large = cli(&cwd, &["project", "inspect", "large.json", "--json"]);
    assert!(inspect_large.status.success());
    assert!(
        String::from_utf8(inspect_large.stdout)
            .unwrap()
            .contains("\"preflight_run\":false")
    );
    let _ = fs::remove_dir_all(cwd);
}

#[test]
fn sample_asset_references_point_to_sample_placement_definitions() {
    let cwd = dir();
    fs::write(cwd.join("song.json"), ONE_SHOT).unwrap();
    let refs = cli(
        &cwd,
        &[
            "project",
            "references",
            "song.json",
            "--asset",
            "cymbal",
            "--json",
        ],
    );
    assert!(refs.status.success());
    let report = String::from_utf8(refs.stdout).unwrap();
    assert!(report.contains("\"exists\":true"));
    assert!(report.contains("\"reference_count\":2"));
    assert!(report.contains("/sequences/pattern/samples/0/asset"));
    let _ = fs::remove_dir_all(cwd);
}

#[test]
fn common_embedded_projects_are_inspectable_without_preflight() {
    let cwd = dir();
    for id in ["minimal", "arrangement", "percussion", "afterglow"] {
        let project = cli(&cwd, &["examples", "show", id]);
        assert!(
            project.status.success(),
            "{id}: {}",
            String::from_utf8_lossy(&project.stderr)
        );
        let path = cwd.join(format!("{id}.json"));
        fs::write(&path, project.stdout).unwrap();
        let report = cli(
            &cwd,
            &["project", "inspect", path.to_str().unwrap(), "--json"],
        );
        assert!(
            report.status.success(),
            "{id}: {}",
            String::from_utf8_lossy(&report.stdout)
        );
        let report = String::from_utf8(report.stdout).unwrap();
        assert!(report.contains("\"preflight_run\":false"));
        assert!(report.contains("\"status\":\"complete\""));
    }
    let _ = fs::remove_dir_all(cwd);
}

#[test]
fn unknown_selection_and_ambiguous_option_combinations_are_explicit() {
    let cwd = dir();
    fs::write(cwd.join("song.json"), FREQUENCY).unwrap();
    let unknown = cli(
        &cwd,
        &[
            "project",
            "inspect",
            "song.json",
            "--graph",
            "missing",
            "--json",
        ],
    );
    assert_eq!(unknown.status.code(), Some(2));
    let stdout = String::from_utf8(unknown.stdout).unwrap();
    assert!(stdout.contains("\"status\":\"failed\""));

    let ambiguous = cli(
        &cwd,
        &[
            "project",
            "inspect",
            "song.json",
            "--graph",
            "main",
            "--sequence",
            "piano_phrase",
        ],
    );
    assert_eq!(ambiguous.status.code(), Some(2));

    let duplicate = cli(
        &cwd,
        &[
            "project",
            "inspect",
            "song.json",
            "--graph",
            "main",
            "--graph",
            "piano_voice",
        ],
    );
    assert_eq!(duplicate.status.code(), Some(2));
    let _ = fs::remove_dir_all(cwd);
}

#[test]
fn malformed_json_returns_a_structured_inspection_failure() {
    let cwd = dir();
    fs::write(cwd.join("broken.json"), b"{ \"format_version\": 1,").unwrap();
    let result = cli(&cwd, &["project", "inspect", "broken.json", "--json"]);
    assert_eq!(result.status.code(), Some(2));
    let report = String::from_utf8(result.stdout).unwrap();
    assert!(report.contains("\"inspection_report_version\":1"));
    assert!(report.contains("\"status\":\"failed\""));
    assert!(report.contains("\"source_span\":"));
    assert!(report.contains("\"code\":"));
    let _ = fs::remove_dir_all(cwd);
}
