use std::{path::PathBuf, process::Command};

fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../plugins/test-sine/bundle")
}

#[cfg(feature = "plugin-wasmtime")]
#[test]
fn plugin_cli_inspects_legacy_manifest_but_refuses_abi_v1_execution() {
    let inspect = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args(["plugin", "inspect"])
        .arg(fixture())
        .arg("--json")
        .output()
        .unwrap();
    assert!(
        inspect.status.success(),
        "{}",
        String::from_utf8_lossy(&inspect.stderr)
    );
    let report: serde_json::Value = serde_json::from_slice(&inspect.stdout).unwrap();
    assert_eq!(report["abi_version"], 1);
    assert_eq!(report["host_executability"]["supported"], false);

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
    assert!(
        String::from_utf8_lossy(&refused.stderr).contains("ABI v1 Plugin execution was retired")
    );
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
