use std::{
    fs,
    path::PathBuf,
    process::Command,
    sync::atomic::{AtomicUsize, Ordering},
};

const PROJECT: &str = include_str!("../../../examples/early_cli/sine_gain_project.json");
const COMPOSITION: &str = include_str!("../../../examples/early_cli/multi_part_project.json");
static NEXT: AtomicUsize = AtomicUsize::new(0);

fn root() -> PathBuf {
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!("functone-stems-{}-{id}", std::process::id()));
    fs::create_dir(&path).unwrap();
    path
}

fn cli(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_functone"))
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn multi_output_matches_independent_node_taps_and_publishes_manifest_last_contract() {
    let root = root();
    let project = root.join("song.json");
    let request = root.join("request.json");
    let output = root.join("stems");
    fs::write(&project, PROJECT).unwrap();
    fs::write(
        &request,
        r#"{"stem_request_version":1,"graph_id":"main","stems":[{"id":"source","node_id":"tone","port_id":"audio"},{"id":"level","node_id":"level","port_id":"audio"},{"id":"source-copy","node_id":"tone","port_id":"audio"}]}"#,
    )
    .unwrap();
    let rendered = cli(&[
        "stems",
        "render",
        project.to_str().unwrap(),
        "--request",
        request.to_str().unwrap(),
        "--output-dir",
        output.to_str().unwrap(),
        "--stats",
        "--json",
    ]);
    assert!(
        rendered.status.success(),
        "{}",
        String::from_utf8_lossy(&rendered.stderr)
    );
    let report = String::from_utf8(rendered.stdout).unwrap();
    assert!(
        report.contains("\"stems_render_report_version\":1"),
        "{report}"
    );
    assert!(report.contains("\"stem_count\":3"), "{report}");
    assert!(report.contains("\"statistics\":"), "{report}");
    let manifest = fs::read_to_string(output.join("manifest.json")).unwrap();
    assert!(manifest.contains("\"reconstruction\":{\"status\":\"not_guaranteed\""));
    assert!(manifest.contains("\"kind\":\"node_tap\""));
    for (id, node) in [("source", "tone"), ("level", "level")] {
        let independent = root.join(format!("{id}-independent.wav"));
        let result = cli(&[
            "render",
            project.to_str().unwrap(),
            "--graph",
            "main",
            "--node",
            node,
            "--port",
            "audio",
            "-o",
            independent.to_str().unwrap(),
            "--format",
            "pcm24",
        ]);
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        assert_eq!(
            fs::read(output.join(format!("{id}.wav"))).unwrap(),
            fs::read(&independent).unwrap()
        );
    }
    assert_eq!(
        fs::read(output.join("source.wav")).unwrap(),
        fs::read(output.join("source-copy.wav")).unwrap()
    );
    assert_eq!(fs::read(&project).unwrap(), PROJECT.as_bytes());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn invalid_request_and_existing_output_are_rejected_without_replacement() {
    let root = root();
    let project = root.join("song.json");
    let request = root.join("request.json");
    let output = root.join("existing");
    fs::write(&project, PROJECT).unwrap();
    fs::create_dir(&output).unwrap();
    fs::write(output.join("keep"), b"untouched").unwrap();
    fs::write(&request, r#"{"stem_request_version":1,"graph_id":"main","stems":[{"id":"../escape","node_id":"tone","port_id":"audio"}]}"#).unwrap();
    let result = cli(&[
        "stems",
        "render",
        project.to_str().unwrap(),
        "--request",
        request.to_str().unwrap(),
        "--output-dir",
        output.to_str().unwrap(),
        "--json",
    ]);
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stdout).contains("\"status\":\"failed\""));
    assert_eq!(fs::read(output.join("keep")).unwrap(), b"untouched");
    let collision_request = root.join("collision.json");
    let collision_output = root.join("collision-stems");
    fs::write(
        &collision_request,
        r#"{"stem_request_version":1,"graph_id":"main","stems":[{"id":"Kick","node_id":"tone","port_id":"audio"},{"id":"kick","node_id":"level","port_id":"audio"}]}"#,
    )
    .unwrap();
    let collision = cli(&[
        "stems",
        "render",
        project.to_str().unwrap(),
        "--request",
        collision_request.to_str().unwrap(),
        "--output-dir",
        collision_output.to_str().unwrap(),
        "--json",
    ]);
    assert!(!collision.status.success());
    assert!(!collision_output.exists());
    let preview_output = root.join("preview-stems");
    fs::write(
        &request,
        r#"{"stem_request_version":1,"graph_id":"main","stems":[{"id":"valid","node_id":"tone","port_id":"audio"}]}"#,
    )
    .unwrap();
    let preview = cli(&[
        "stems",
        "render",
        project.to_str().unwrap(),
        "--request",
        request.to_str().unwrap(),
        "--output-dir",
        preview_output.to_str().unwrap(),
        "--preview",
        "--json",
    ]);
    assert!(!preview.status.success());
    assert!(String::from_utf8_lossy(&preview.stdout).contains("does not support --preview"));
    assert!(!preview_output.exists());
    assert_eq!(fs::read(&project).unwrap(), PROJECT.as_bytes());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn sequence_composition_roots_share_preparation_and_exact_range_matches_independent_taps() {
    let root = root();
    let project = root.join("composition.json");
    let request = root.join("request.json");
    let full = root.join("full");
    let ranged = root.join("range");
    fs::write(&project, COMPOSITION).unwrap();
    fs::write(
        &request,
        r#"{"stem_request_version":1,"graph_id":"main","stems":[{"id":"lead","node_id":"lead","port_id":"audio"},{"id":"bass","node_id":"bass","port_id":"audio"},{"id":"mix","node_id":"stereo","port_id":"audio"}]}"#,
    )
    .unwrap();
    let full_result = cli(&[
        "stems",
        "render",
        project.to_str().unwrap(),
        "--request",
        request.to_str().unwrap(),
        "--output-dir",
        full.to_str().unwrap(),
        "--json",
    ]);
    assert!(
        full_result.status.success(),
        "{}",
        String::from_utf8_lossy(&full_result.stderr)
    );
    let full_manifest = fs::read_to_string(full.join("manifest.json")).unwrap();
    assert!(full_manifest.contains("\"evaluation\":{\"graph_lowerings\":1"));
    let cache_hits = full_manifest
        .split("\"cache_hits\":")
        .nth(1)
        .unwrap()
        .split(',')
        .next()
        .unwrap()
        .parse::<u64>()
        .unwrap();
    assert!(
        cache_hits > 0,
        "shared upstream results should hit the Runtime cache: {full_manifest}"
    );
    let range_result = cli(&[
        "stems",
        "render",
        project.to_str().unwrap(),
        "--request",
        request.to_str().unwrap(),
        "--output-dir",
        ranged.to_str().unwrap(),
        "--range",
        "0f:100f",
        "--json",
    ]);
    assert!(
        range_result.status.success(),
        "{}",
        String::from_utf8_lossy(&range_result.stderr)
    );
    for (id, node) in [("lead", "lead"), ("bass", "bass"), ("mix", "stereo")] {
        let independent = root.join(format!("{id}-range.wav"));
        let result = cli(&[
            "render",
            project.to_str().unwrap(),
            "--graph",
            "main",
            "--node",
            node,
            "--port",
            "audio",
            "-o",
            independent.to_str().unwrap(),
            "--range",
            "0f:100f",
        ]);
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        assert_eq!(
            fs::read(ranged.join(format!("{id}.wav"))).unwrap(),
            fs::read(independent).unwrap()
        );
    }
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn sample_renderer_root_is_available_with_its_asset_dependency() {
    let root = root();
    let request = root.join("sample-request.json");
    let output = root.join("sample-stems");
    let project = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/early_cli/one_shot/functone.json");
    fs::write(
        &request,
        r#"{"stem_request_version":1,"graph_id":"main","stems":[{"id":"sample","node_id":"cymbal_samples","port_id":"audio"},{"id":"drums","node_id":"gm_drums","port_id":"audio"}]}"#,
    )
    .unwrap();
    let result = cli(&[
        "stems",
        "render",
        project.to_str().unwrap(),
        "--request",
        request.to_str().unwrap(),
        "--output-dir",
        output.to_str().unwrap(),
        "--json",
    ]);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(output.join("sample.wav").is_file());
    assert!(output.join("drums.wav").is_file());
    let manifest = fs::read_to_string(output.join("manifest.json")).unwrap();
    assert!(manifest.contains("\"node_id\":\"cymbal_samples\""));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn stem_schema_and_capabilities_are_discoverable() {
    let schema = cli(&["schema", "stem-request"]);
    assert!(schema.status.success());
    assert!(String::from_utf8_lossy(&schema.stdout).contains("\"stem_request_version\""));
    let list = cli(&["schema", "list", "--json"]);
    assert!(String::from_utf8_lossy(&list.stdout).contains("stem-request"));
    let capabilities = cli(&["capabilities", "--json"]);
    assert!(String::from_utf8_lossy(&capabilities.stdout).contains("multi_output_node_tap_render"));
}
