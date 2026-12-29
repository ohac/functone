#[cfg(feature = "plugin-wasmtime")]
use std::path::Path;
use std::{
    fs,
    path::PathBuf,
    process::Command,
    sync::atomic::{AtomicUsize, Ordering},
};

const PROJECT: &str = include_str!("../../../examples/early_cli/plugin_source_project.json");
#[cfg(feature = "plugin-wasmtime")]
const PARAMETER_PROJECT: &str =
    include_str!("../../../examples/early_cli/parameterized_plugin_source_project.json");
#[cfg(feature = "plugin-wasmtime")]
const PLUGIN_ID: &str = "org.functone.test-sine";
static NEXT: AtomicUsize = AtomicUsize::new(0);

fn root() -> PathBuf {
    let path = std::env::temp_dir().join(format!(
        "functone-mp13b-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir_all(&path).unwrap();
    path
}

fn bundle() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../plugins/test-sine/bundle")
}

#[cfg(feature = "plugin-wasmtime")]
fn parameter_bundle() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../plugins/parameter-sine/bundle")
}

fn run(args: &[String]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_functone"))
        .args(args)
        .env(
            "FUNCTONE_PLUGIN_DIR",
            std::env::temp_dir().join(format!("functone-mp13b-empty-store-{}", std::process::id())),
        )
        .output()
        .unwrap()
}

#[cfg(feature = "plugin-wasmtime")]
fn project_args(project: &Path) -> Vec<String> {
    vec![project.display().to_string()]
}

#[cfg(feature = "plugin-wasmtime")]
#[test]
fn sequence_plugin_source_requires_authorization_and_supports_render_ranges_nodes_stems_and_cache_skip()
 {
    use functone_core::decode_wav;

    let root = root();
    let project = root.join("project.json");
    fs::write(&project, PROJECT).unwrap();
    let bundle_arg = format!("{PLUGIN_ID}={}", bundle().display());

    let mut validate = vec!["project".into(), "validate".into()];
    validate.extend(project_args(&project));
    let missing = run(&validate);
    assert!(!missing.status.success());
    assert!(String::from_utf8_lossy(&missing.stderr).contains("is not installed"));
    validate.extend([
        "--plugin-bundle".into(),
        bundle_arg.clone(),
        "--json".into(),
    ]);
    let valid = run(&validate);
    assert!(
        valid.status.success(),
        "{}",
        String::from_utf8_lossy(&valid.stderr)
    );
    assert!(String::from_utf8_lossy(&valid.stdout).contains("\"audio_rendered\":false"));

    let mut bounded = vec!["project".into(), "validate".into()];
    bounded.extend(project_args(&project));
    bounded.extend([
        "--plugin-bundle".into(),
        bundle_arg.clone(),
        "--limit".into(),
        "output_frames=1".into(),
    ]);
    let over_limit = run(&bounded);
    assert!(!over_limit.status.success());
    assert!(String::from_utf8_lossy(&over_limit.stderr).contains("Resource limit exceeded"));

    let first = root.join("first.wav");
    let second = root.join("second.wav");
    let render = |output: &PathBuf, range: Option<&str>, cache: Option<&PathBuf>| {
        let mut args = vec!["project".into(), "render".into()];
        args.extend(project_args(&project));
        args.extend([
            "--plugin-bundle".into(),
            bundle_arg.clone(),
            "-o".into(),
            output.display().to_string(),
        ]);
        if let Some(range) = range {
            args.extend(["--range".into(), range.to_owned()]);
        }
        if let Some(cache) = cache {
            args.extend(["--cache-dir".into(), cache.display().to_string()]);
        }
        run(&args)
    };
    let a = render(&first, None, None);
    assert!(a.status.success(), "{}", String::from_utf8_lossy(&a.stderr));
    let b = render(&second, None, None);
    assert!(b.status.success(), "{}", String::from_utf8_lossy(&b.stderr));
    let full = fs::read(&first).unwrap();
    assert_eq!(full, fs::read(&second).unwrap());

    let range_path = root.join("range.wav");
    let ranged = render(&range_path, Some("12000f:40000f"), None);
    assert!(
        ranged.status.success(),
        "{}",
        String::from_utf8_lossy(&ranged.stderr)
    );
    let full_audio = decode_wav(&full).unwrap().0;
    let range_audio = decode_wav(&fs::read(range_path).unwrap()).unwrap().0;
    assert_eq!(range_audio.frame_count(), 28_000);
    for channel in 0..full_audio.channel_count() {
        assert_eq!(
            range_audio.channel(channel).unwrap(),
            &full_audio.channel(channel).unwrap()[12_000..40_000]
        );
    }

    let cache_dir = root.join("cache");
    let cached_path = root.join("cached.wav");
    let cached = render(&cached_path, None, Some(&cache_dir));
    assert!(
        cached.status.success(),
        "{}",
        String::from_utf8_lossy(&cached.stderr)
    );
    assert_eq!(full, fs::read(cached_path).unwrap());
    let cache_info = run(&[
        "cache".into(),
        "info".into(),
        "--cache-dir".into(),
        cache_dir.display().to_string(),
        "--json".into(),
    ]);
    assert!(cache_info.status.success());
    assert!(String::from_utf8_lossy(&cache_info.stdout).contains("\"entries\":0"));

    let node_path = root.join("node.wav");
    let node = run(&[
        "project".into(),
        "render".into(),
        project.display().to_string(),
        "--plugin-bundle".into(),
        bundle_arg.clone(),
        "--node".into(),
        "voice".into(),
        "--port".into(),
        "audio".into(),
        "-o".into(),
        node_path.display().to_string(),
    ]);
    assert!(
        node.status.success(),
        "{}",
        String::from_utf8_lossy(&node.stderr)
    );
    assert_eq!(full, fs::read(node_path).unwrap());

    let request = root.join("stems.json");
    let stem_dir = root.join("stems");
    fs::write(&request, r#"{"stem_request_version":1,"graph_id":"main","stems":[{"id":"voice","node_id":"voice","port_id":"audio"}]}"#).unwrap();
    let stems = run(&[
        "stems".into(),
        "render".into(),
        project.display().to_string(),
        "--request".into(),
        request.display().to_string(),
        "--output-dir".into(),
        stem_dir.display().to_string(),
        "--plugin-bundle".into(),
        bundle_arg,
        "--plugin-fuel-per-call".into(),
        "100000000".into(),
    ]);
    assert!(
        stems.status.success(),
        "{}",
        String::from_utf8_lossy(&stems.stderr)
    );
    assert_eq!(full, fs::read(stem_dir.join("voice.wav")).unwrap());

    let bad_hash_project = root.join("bad-hash.json");
    fs::write(
        &bad_hash_project,
        PROJECT.replace(
            "911bdb383bf0882b989e98713cf7a7931da38c3a52b8c09f1afa117de874c6eb",
            &"0".repeat(64),
        ),
    )
    .unwrap();
    let bad_hash = run(&[
        "project".into(),
        "validate".into(),
        bad_hash_project.display().to_string(),
        "--plugin-bundle".into(),
        format!("{PLUGIN_ID}={}", bundle().display()),
    ]);
    assert!(!bad_hash.status.success());
    assert!(String::from_utf8_lossy(&bad_hash.stderr).contains("identity mismatch"));

    let bad_version_project = root.join("bad-version.json");
    fs::write(
        &bad_version_project,
        PROJECT.replace(
            "\"plugin_version\": { \"kind\": \"literal\", \"value\": \"1.0.0\" }",
            "\"plugin_version\": { \"kind\": \"literal\", \"value\": \"9.0.0\" }",
        ),
    )
    .unwrap();
    let bad_version = run(&[
        "project".into(),
        "validate".into(),
        bad_version_project.display().to_string(),
        "--plugin-bundle".into(),
        format!("{PLUGIN_ID}={}", bundle().display()),
    ]);
    assert!(!bad_version.status.success());
    assert!(String::from_utf8_lossy(&bad_version.stderr).contains("identity mismatch"));
    fs::remove_dir_all(root).unwrap();
}

#[cfg(feature = "plugin-wasmtime")]
#[test]
fn project_render_reports_one_engine_and_compiled_module_for_multiple_notes() {
    let root = root();
    let project = root.join("project.json");
    let output = root.join("render.wav");
    fs::write(&project, PROJECT).unwrap();
    let result = run(&[
        "project".into(),
        "render".into(),
        project.display().to_string(),
        "--plugin-bundle".into(),
        format!("{PLUGIN_ID}={}", bundle().display()),
        "--json".into(),
        "-o".into(),
        output.display().to_string(),
    ]);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let report: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    let usage = &report["plugin_fuel"];
    assert_eq!(usage["engine_creation_count"], 1);
    assert_eq!(usage["module_compile_count"], 1);
    assert_eq!(usage["module_cache_misses"], 1);
    assert_eq!(usage["module_cache_hits"], 4);
    assert_eq!(usage["module_cache_entries"], 1);
    assert_eq!(usage["instance_count"], 4);
    assert!(usage["module_cache_bytes"].as_u64().unwrap() > 0);
    fs::remove_dir_all(root).unwrap();
}

#[cfg(feature = "plugin-wasmtime")]
#[test]
fn parameterized_plugin_parameters_discovery_render_node_stem_and_exact_range() {
    use functone_core::decode_wav;

    const PARAMETER_ID: &str = "org.functone.parameter-sine";
    let root = root();
    let project = root.join("project.json");
    fs::write(&project, PARAMETER_PROJECT).unwrap();
    let bundle_arg = format!("{PARAMETER_ID}={}", parameter_bundle().display());

    let inspect = run(&[
        "plugin".into(),
        "inspect".into(),
        parameter_bundle().display().to_string(),
        "--json".into(),
    ]);
    assert!(
        inspect.status.success(),
        "{}",
        String::from_utf8_lossy(&inspect.stderr)
    );
    let inspected: serde_json::Value = serde_json::from_slice(&inspect.stdout).unwrap();
    assert_eq!(inspected["host"]["static_parameters"], true);
    assert_eq!(inspected["host"]["parameter_automation"], false);
    assert_eq!(inspected["parameters"][0]["id"], "partial_count");
    assert!(inspected["parameters"][0].get("allowed_values").is_none());
    assert_eq!(inspected["parameters"][1]["default"], 0.5);
    let discovered_types: Vec<_> = inspected["parameters"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|parameter| parameter["type"].as_str())
        .collect();
    assert_eq!(discovered_types, ["i64", "f64", "bool", "string"]);

    let validate = run(&[
        "project".into(),
        "validate".into(),
        project.display().to_string(),
        "--plugin-bundle".into(),
        bundle_arg.clone(),
        "--json".into(),
    ]);
    assert!(
        validate.status.success(),
        "{}",
        String::from_utf8_lossy(&validate.stderr)
    );
    assert!(String::from_utf8_lossy(&validate.stdout).contains("\"audio_rendered\":false"));

    let mut multi: serde_json::Value = serde_json::from_str(PARAMETER_PROJECT).unwrap();
    let mut alternate_voice_graph = multi["graphs"]["plugin_voice"].clone();
    alternate_voice_graph["nodes"]["plugin"]["parameters"]["seed"]["value"] =
        serde_json::json!("27");
    alternate_voice_graph["nodes"]["plugin"]["parameters"]["partial_count"]["value"] =
        serde_json::json!(1);
    alternate_voice_graph["nodes"]["plugin"]["parameters"]["brightness"]["value"] =
        serde_json::json!(0.25);
    multi["graphs"]["plugin_voice_alt"] = alternate_voice_graph;
    let mut alternate_renderer = multi["graphs"]["main"]["nodes"]["voice"].clone();
    alternate_renderer["voice"]["graph"] = serde_json::json!("plugin_voice_alt");
    multi["graphs"]["main"]["nodes"]["voice_alt"] = alternate_renderer;
    multi["graphs"]["main"]["nodes"]["mix"] = serde_json::json!({
        "kind": "primitive",
        "op": "mix_matrix",
        "parameters": {"matrix": {"kind": "literal", "value": [[0.5, 0.5]]}},
        "inputs": {"audio": [
            {"kind": "node_output", "node": "voice", "port": "audio"},
            {"kind": "node_output", "node": "voice_alt", "port": "audio"}
        ]}
    });
    multi["graphs"]["main"]["outputs"]["audio"]["source"]["node"] = serde_json::json!("mix");
    let multi_project = root.join("multi-voice-graphs.json");
    fs::write(&multi_project, serde_json::to_vec_pretty(&multi).unwrap()).unwrap();
    let multi_validation = run(&[
        "project".into(),
        "validate".into(),
        multi_project.display().to_string(),
        "--plugin-bundle".into(),
        bundle_arg.clone(),
        "--json".into(),
    ]);
    assert!(
        multi_validation.status.success(),
        "{}",
        String::from_utf8_lossy(&multi_validation.stderr)
    );

    let render = |project: &Path, output: &Path| {
        run(&[
            "project".into(),
            "render".into(),
            project.display().to_string(),
            "--plugin-bundle".into(),
            bundle_arg.clone(),
            "-o".into(),
            output.display().to_string(),
        ])
    };
    let first = root.join("first.wav");
    let repeat = root.join("repeat.wav");
    let output = render(&project, &first);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let output = render(&project, &repeat);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let first_bytes = fs::read(&first).unwrap();
    assert_eq!(first_bytes, fs::read(&repeat).unwrap());

    let changed_project = root.join("changed.json");
    fs::write(
        &changed_project,
        PARAMETER_PROJECT.replace("\"value\": 0.7", "\"value\": 0.0"),
    )
    .unwrap();
    let changed = root.join("changed.wav");
    let output = render(&changed_project, &changed);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let changed_bytes = fs::read(&changed).unwrap();
    assert_ne!(first_bytes, changed_bytes);

    let full = decode_wav(&first_bytes).unwrap().0;
    let range = root.join("range.wav");
    let ranged = run(&[
        "project".into(),
        "render".into(),
        project.display().to_string(),
        "--plugin-bundle".into(),
        bundle_arg.clone(),
        "--range".into(),
        "12000f:40000f".into(),
        "-o".into(),
        range.display().to_string(),
    ]);
    assert!(
        ranged.status.success(),
        "{}",
        String::from_utf8_lossy(&ranged.stderr)
    );
    let range_audio = decode_wav(&fs::read(range).unwrap()).unwrap().0;
    for channel in 0..full.channel_count() {
        assert_eq!(
            range_audio.channel(channel).unwrap(),
            &full.channel(channel).unwrap()[12_000..40_000]
        );
    }

    let node = root.join("node.wav");
    let node_output = run(&[
        "project".into(),
        "render".into(),
        project.display().to_string(),
        "--plugin-bundle".into(),
        bundle_arg.clone(),
        "--node".into(),
        "voice".into(),
        "--port".into(),
        "audio".into(),
        "-o".into(),
        node.display().to_string(),
    ]);
    assert!(
        node_output.status.success(),
        "{}",
        String::from_utf8_lossy(&node_output.stderr)
    );
    assert_eq!(first_bytes, fs::read(node).unwrap());

    let request = root.join("stems.json");
    let stem_dir = root.join("stems");
    fs::write(&request, r#"{"stem_request_version":1,"graph_id":"main","stems":[{"id":"voice","node_id":"voice","port_id":"audio"}]}"#).unwrap();
    let stems = run(&[
        "stems".into(),
        "render".into(),
        project.display().to_string(),
        "--request".into(),
        request.display().to_string(),
        "--output-dir".into(),
        stem_dir.display().to_string(),
        "--plugin-bundle".into(),
        bundle_arg,
    ]);
    assert!(
        stems.status.success(),
        "{}",
        String::from_utf8_lossy(&stems.stderr)
    );
    assert_eq!(first_bytes, fs::read(stem_dir.join("voice.wav")).unwrap());
    let stem_manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(stem_dir.join("manifest.json")).unwrap()).unwrap();
    assert!(
        stem_manifest["plugin_fuel"]["total_consumed"]
            .as_u64()
            .unwrap()
            > 0
    );

    let invalid = root.join("invalid.json");
    fs::write(
        &invalid,
        PARAMETER_PROJECT.replace("\"value\": 2", "\"value\": 4"),
    )
    .unwrap();
    let invalid_output = run(&[
        "project".into(),
        "validate".into(),
        invalid.display().to_string(),
        "--plugin-bundle".into(),
        format!("{PARAMETER_ID}={}", parameter_bundle().display()),
    ]);
    assert!(!invalid_output.status.success());
    assert!(
        String::from_utf8_lossy(&invalid_output.stderr).contains("Parameter validation failed")
    );
    fs::remove_dir_all(root).unwrap();
}

#[cfg(feature = "plugin-wasmtime")]
#[test]
fn allowed_values_are_discovered_and_project_values_fail_before_render() {
    const PARAMETER_ID: &str = "org.functone.parameter-sine";
    let root = root();
    let bundle = root.join("bundle");
    fs::create_dir_all(&bundle).unwrap();
    fs::copy(
        parameter_bundle().join("parameter-sine.wasm"),
        bundle.join("parameter-sine.wasm"),
    )
    .unwrap();
    let mut manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(parameter_bundle().join("plugin.json")).unwrap()).unwrap();
    manifest["parameters"][0]["allowed_values"] = serde_json::json!([1, 2]);
    fs::write(
        bundle.join("plugin.json"),
        serde_json::to_vec_pretty(&manifest).unwrap(),
    )
    .unwrap();

    let inspect = run(&[
        "plugin".into(),
        "inspect".into(),
        bundle.display().to_string(),
        "--json".into(),
    ]);
    assert!(
        inspect.status.success(),
        "{}",
        String::from_utf8_lossy(&inspect.stderr)
    );
    let inspected: serde_json::Value = serde_json::from_slice(&inspect.stdout).unwrap();
    assert_eq!(
        inspected["parameters"][0]["allowed_values"],
        serde_json::json!([1, 2])
    );

    let installed = run(&[
        "plugin".into(),
        "install".into(),
        bundle.display().to_string(),
    ]);
    assert!(
        installed.status.success(),
        "{}",
        String::from_utf8_lossy(&installed.stderr)
    );
    let info = run(&[
        "plugin".into(),
        "info".into(),
        PARAMETER_ID.into(),
        "--json".into(),
    ]);
    assert!(info.status.success());
    let info: serde_json::Value = serde_json::from_slice(&info.stdout).unwrap();
    assert_eq!(
        info["parameters"][0]["allowed_values"],
        serde_json::json!([1, 2])
    );

    let mut project: serde_json::Value = serde_json::from_str(PARAMETER_PROJECT).unwrap();
    project["graphs"]["plugin_voice"]["nodes"]["plugin"]["parameters"]["partial_count"]["value"] =
        serde_json::json!(3);
    let project_path = root.join("invalid-parameter.json");
    fs::write(&project_path, serde_json::to_vec_pretty(&project).unwrap()).unwrap();
    let bundle_arg = format!("{PARAMETER_ID}={}", bundle.display());
    let validation = run(&[
        "project".into(),
        "validate".into(),
        project_path.display().to_string(),
        "--plugin-bundle".into(),
        bundle_arg.clone(),
        "--json".into(),
    ]);
    assert!(!validation.status.success());
    let diagnostic = format!(
        "{}{}",
        String::from_utf8_lossy(&validation.stdout),
        String::from_utf8_lossy(&validation.stderr)
    );
    assert!(diagnostic.contains("partial_count"), "{diagnostic}");
    assert!(diagnostic.contains("allowed values"), "{diagnostic}");
    assert!(diagnostic.contains("[1,2]"), "{diagnostic}");

    let output = root.join("protected.wav");
    fs::write(&output, b"existing-output").unwrap();
    let render = run(&[
        "project".into(),
        "render".into(),
        project_path.display().to_string(),
        "--plugin-bundle".into(),
        bundle_arg,
        "-o".into(),
        output.display().to_string(),
        "--json".into(),
    ]);
    assert!(!render.status.success());
    assert_eq!(fs::read(&output).unwrap(), b"existing-output");
    fs::remove_dir_all(root).unwrap();
}

#[cfg(feature = "plugin-wasmtime")]
#[test]
fn project_fuel_override_is_reported_and_failure_preserves_existing_output() {
    let root = root();
    let project = root.join("project.json");
    let output = root.join("existing.wav");
    fs::write(&project, PROJECT).unwrap();
    fs::write(&output, b"keep existing bytes").unwrap();
    let bundle_arg = format!("{PLUGIN_ID}={}", bundle().display());

    let failed = run(&[
        "project".into(),
        "render".into(),
        project.display().to_string(),
        "--plugin-bundle".into(),
        bundle_arg.clone(),
        "--plugin-fuel-total".into(),
        "1".into(),
        "--json".into(),
        "-o".into(),
        output.display().to_string(),
    ]);
    assert!(!failed.status.success());
    let failure: serde_json::Value = serde_json::from_slice(&failed.stdout).unwrap();
    assert_eq!(failure["diagnostics"][0]["code"], "plugin_fuel_exhausted");
    assert_eq!(failure["diagnostics"][0]["details"]["stage"], "abi_version");
    assert_eq!(fs::read(&output).unwrap(), b"keep existing bytes");

    let rendered = run(&[
        "project".into(),
        "render".into(),
        project.display().to_string(),
        "--plugin-bundle".into(),
        bundle_arg,
        "--plugin-fuel-per-call".into(),
        "100000000".into(),
        "--json".into(),
        "-o".into(),
        output.display().to_string(),
    ]);
    assert!(
        rendered.status.success(),
        "{}",
        String::from_utf8_lossy(&rendered.stderr)
    );
    let report: serde_json::Value = serde_json::from_slice(&rendered.stdout).unwrap();
    assert!(report["plugin_fuel"]["total_consumed"].as_u64().unwrap() > 0);
    assert!(report["plugin_fuel"]["create_fuel"].as_u64().unwrap() > 0);
    assert!(report["plugin_fuel"]["process_fuel"].as_u64().unwrap() > 0);
}

#[cfg(not(feature = "plugin-wasmtime"))]
#[test]
fn project_validation_rejects_plugin_source_when_runtime_feature_is_disabled() {
    let root = root();
    let project = root.join("project.json");
    fs::write(&project, PROJECT).unwrap();
    let output = run(&[
        "project".into(),
        "validate".into(),
        project.display().to_string(),
        "--plugin-bundle".into(),
        format!("org.functone.test-sine={}", bundle().display()),
    ]);
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("plugin execution is disabled"));
    fs::remove_dir_all(root).unwrap();
}
