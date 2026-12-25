use std::{
    fs,
    path::PathBuf,
    process::Command,
    sync::atomic::{AtomicUsize, Ordering},
};

static NEXT: AtomicUsize = AtomicUsize::new(0);

fn temp() -> PathBuf {
    let path = std::env::temp_dir().join(format!(
        "functone-plugin-manager-cli-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir(&path).unwrap();
    path
}

fn ride_bundle() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../plugins/ride-cymbal/bundle")
}

#[cfg(feature = "plugin-wasmtime")]
fn sine_bundle() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../plugins/test-sine/bundle")
}

fn run(root: &PathBuf, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_functone"))
        .args(args)
        .env("FUNCTONE_PLUGIN_DIR", root)
        .output()
        .unwrap()
}

#[test]
fn cli_manager_lifecycle_works_in_plugin_disabled_builds() {
    let root = temp();
    let source = ride_bundle();
    let installed = run(&root, &["plugin", "install", source.to_str().unwrap()]);
    assert!(
        installed.status.success(),
        "{}",
        String::from_utf8_lossy(&installed.stderr)
    );
    let listed = run(&root, &["plugin", "list", "--json"]);
    assert!(listed.status.success());
    let list: serde_json::Value = serde_json::from_slice(&listed.stdout).unwrap();
    assert_eq!(list[0]["id"], "org.functone.ride-cymbal");
    assert_eq!(list[0]["version"], "1.0.0");
    assert_eq!(list[0]["status"], "valid");
    let info = run(
        &root,
        &["plugin", "info", "org.functone.ride-cymbal", "--json"],
    );
    assert!(
        info.status.success(),
        "{}",
        String::from_utf8_lossy(&info.stderr)
    );
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&info.stdout).unwrap()["plugin_version"],
        "1.0.0"
    );
    let verify = run(
        &root,
        &["plugin", "verify", "org.functone.ride-cymbal", "--json"],
    );
    assert!(verify.status.success());
    let path = run(&root, &["plugin", "path", "org.functone.ride-cymbal"]);
    assert!(path.status.success());
    let remove = run(
        &root,
        &[
            "plugin",
            "remove",
            "org.functone.ride-cymbal",
            "--version",
            "1.0.0",
        ],
    );
    assert!(remove.status.success());
    #[cfg(not(feature = "plugin-wasmtime"))]
    {
        let execution = run(
            &root,
            &[
                "plugin",
                "test",
                source.to_str().unwrap(),
                "--frames",
                "32",
                "-o",
                root.join("out.wav").to_str().unwrap(),
            ],
        );
        assert!(!execution.status.success());
        assert!(String::from_utf8_lossy(&execution.stderr).contains("plugin support is disabled"));
    }
    let _ = fs::remove_dir_all(root);
}

#[cfg(feature = "plugin-wasmtime")]
#[test]
fn installed_bundle_is_resolved_for_project_validation_and_explicit_path_wins() {
    const PROJECT: &str = include_str!("../../../examples/early_cli/plugin_source_project.json");
    let root = temp();
    let project = root.join("project.json");
    fs::write(&project, PROJECT).unwrap();
    let install = run(
        &root,
        &["plugin", "install", sine_bundle().to_str().unwrap()],
    );
    assert!(
        install.status.success(),
        "{}",
        String::from_utf8_lossy(&install.stderr)
    );
    let validate = run(&root, &["project", "validate", project.to_str().unwrap()]);
    assert!(
        validate.status.success(),
        "{}",
        String::from_utf8_lossy(&validate.stderr)
    );
    let explicit = format!("org.functone.test-sine={}", sine_bundle().display());
    let validate_explicit = run(
        &root,
        &[
            "project",
            "validate",
            project.to_str().unwrap(),
            "--plugin-bundle",
            &explicit,
        ],
    );
    assert!(
        validate_explicit.status.success(),
        "{}",
        String::from_utf8_lossy(&validate_explicit.stderr)
    );

    let full = root.join("full.wav");
    let rendered = run(
        &root,
        &[
            "project",
            "render",
            project.to_str().unwrap(),
            "-o",
            full.to_str().unwrap(),
        ],
    );
    assert!(
        rendered.status.success(),
        "{}",
        String::from_utf8_lossy(&rendered.stderr)
    );
    let range = root.join("range.wav");
    let ranged = run(
        &root,
        &[
            "project",
            "render",
            project.to_str().unwrap(),
            "--range",
            "12000f:40000f",
            "-o",
            range.to_str().unwrap(),
        ],
    );
    assert!(
        ranged.status.success(),
        "{}",
        String::from_utf8_lossy(&ranged.stderr)
    );
    let node = root.join("node.wav");
    let node_render = run(
        &root,
        &[
            "project",
            "render",
            project.to_str().unwrap(),
            "--node",
            "voice",
            "--port",
            "audio",
            "-o",
            node.to_str().unwrap(),
        ],
    );
    assert!(
        node_render.status.success(),
        "{}",
        String::from_utf8_lossy(&node_render.stderr)
    );
    assert_eq!(fs::read(&full).unwrap(), fs::read(node).unwrap());

    let request = root.join("stems.json");
    let stem_dir = root.join("stems");
    fs::write(
        &request,
        r#"{"stem_request_version":1,"graph_id":"main","stems":[{"id":"voice","node_id":"voice","port_id":"audio"}]}"#,
    )
    .unwrap();
    let stems = run(
        &root,
        &[
            "stems",
            "render",
            project.to_str().unwrap(),
            "--request",
            request.to_str().unwrap(),
            "--output-dir",
            stem_dir.to_str().unwrap(),
        ],
    );
    assert!(
        stems.status.success(),
        "{}",
        String::from_utf8_lossy(&stems.stderr)
    );
    assert_eq!(
        fs::read(&full).unwrap(),
        fs::read(stem_dir.join("voice.wav")).unwrap()
    );

    let player = root.join("player.sh");
    fs::write(&player, "#!/bin/sh\ntest -f \"$1\"\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut permissions = fs::metadata(&player).unwrap().permissions();
        permissions.set_mode(0o700);
        fs::set_permissions(&player, permissions).unwrap();
    }
    let play = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args(["play", project.to_str().unwrap(), "--player"])
        .arg(&player)
        .arg("--play-cache-dir")
        .arg(root.join("play-cache"))
        .env("FUNCTONE_PLUGIN_DIR", &root)
        .output()
        .unwrap();
    assert!(
        play.status.success(),
        "{}",
        String::from_utf8_lossy(&play.stderr)
    );

    let mismatch = format!("org.functone.test-sine={}", ride_bundle().display());
    let refused = run(
        &root,
        &[
            "project",
            "validate",
            project.to_str().unwrap(),
            "--plugin-bundle",
            &mismatch,
        ],
    );
    assert!(!refused.status.success());
    assert!(String::from_utf8_lossy(&refused.stderr).contains("identity mismatch"));
    let _ = fs::remove_dir_all(root);
}
