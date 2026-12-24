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

fn run(args: &[String]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_functone"))
        .args(args)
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
    assert!(String::from_utf8_lossy(&missing.stderr).contains("explicitly authorized bundle"));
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
