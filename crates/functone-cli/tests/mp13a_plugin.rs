use std::{path::PathBuf, process::Command};

fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../plugins/test-sine/bundle")
}

#[cfg(feature = "plugin-wasmtime")]
#[test]
fn plugin_cli_rejects_legacy_manifest_without_touching_output() {
    let inspect = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args(["plugin", "inspect"])
        .arg(fixture())
        .arg("--json")
        .output()
        .unwrap();
    assert!(!inspect.status.success());
    let inspect_error = String::from_utf8_lossy(&inspect.stderr);
    assert!(inspect_error.contains("Manifest"), "{inspect_error}");

    let output = std::env::temp_dir().join(format!("functone-aa3a-{}.wav", std::process::id()));
    std::fs::write(&output, b"preserve me").unwrap();
    let refused = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args(["plugin", "test"])
        .arg(fixture())
        .args([
            "--sample-rate",
            "48000",
            "--frames",
            "8192",
            "--frequency",
            "440",
            "--velocity",
            "0.8",
            "--seed",
            "123",
            "--json",
            "-o",
        ])
        .arg(&output)
        .output()
        .unwrap();
    assert!(!refused.status.success());
    assert!(!refused.stderr.is_empty());
    assert_eq!(std::fs::read(&output).unwrap(), b"preserve me");
    let _ = std::fs::remove_file(output);
}

#[cfg(not(feature = "plugin-wasmtime"))]
#[test]
fn default_cli_keeps_plugin_runtime_disabled() {
    let output = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args(["plugin", "inspect"])
        .arg(fixture())
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("plugin support is disabled"));
    let test = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args(["plugin", "test"])
        .arg(fixture())
        .output()
        .unwrap();
    assert!(!test.status.success());
    assert!(String::from_utf8_lossy(&test.stderr).contains("plugin support is disabled"));
}
