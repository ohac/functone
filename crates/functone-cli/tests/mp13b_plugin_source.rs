use std::{fs, path::PathBuf, process::Command};

const PROJECT: &str = include_str!("../../../examples/early_cli/plugin_source_project.json");

fn root() -> PathBuf {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let path = std::env::temp_dir().join(format!(
        "functone-aa3a-project-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    fs::create_dir_all(&path).unwrap();
    path
}

#[cfg(feature = "plugin-wasmtime")]
fn plugin_bundle() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../plugins/test-sine/bundle")
}

#[test]
#[cfg(feature = "plugin-wasmtime")]
fn retired_plugin_source_is_rejected_before_render_and_preserves_output() {
    let root = root();
    let project = root.join("project.json");
    let output = root.join("output.wav");
    fs::write(&project, PROJECT).unwrap();
    fs::write(&output, b"keep existing bytes").unwrap();
    let bundle = format!("org.functone.test-sine={}", plugin_bundle().display());
    let result = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args(["project", "render"])
        .arg(&project)
        .args(["--plugin-bundle", &bundle, "-o"])
        .arg(&output)
        .output()
        .unwrap();
    assert!(!result.status.success());
    let message = String::from_utf8_lossy(&result.stderr);
    assert!(
        message.contains("plugin_source requires the retired ABI v1 Runtime"),
        "{message}"
    );
    assert_eq!(fs::read(&output).unwrap(), b"keep existing bytes");
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn retired_plugin_source_is_rejected_during_validate_without_guest_execution() {
    let root = root();
    let project = root.join("project.json");
    fs::write(&project, PROJECT).unwrap();
    let result = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args(["project", "validate"])
        .arg(&project)
        .output()
        .unwrap();
    assert!(!result.status.success());
    assert!(
        String::from_utf8_lossy(&result.stderr)
            .contains("plugin_source requires the retired ABI v1 Runtime")
    );
    fs::remove_dir_all(root).unwrap();
}
