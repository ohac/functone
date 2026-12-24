#[cfg(feature = "plugin-wasmtime")]
use sha2::{Digest, Sha256};
use std::{path::PathBuf, process::Command};

fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../plugins/test-sine/bundle")
}
#[cfg(feature = "plugin-wasmtime")]
fn output_path(label: &str) -> PathBuf {
    std::env::temp_dir().join(format!("functone-mp13a-{label}-{}.wav", std::process::id()))
}

#[cfg(feature = "plugin-wasmtime")]
#[test]
fn plugin_cli_inspects_runs_deterministically_and_preserves_existing_output() {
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
    assert!(
        String::from_utf8(inspect.stdout)
            .unwrap()
            .contains("org.functone.test-sine")
    );

    let a = output_path("cli-a");
    let b = output_path("cli-b");
    let args = [
        "plugin",
        "test",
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
    ];
    let first = Command::new(env!("CARGO_BIN_EXE_functone"))
        .arg(args[0])
        .arg(args[1])
        .arg(fixture())
        .args(&args[2..])
        .arg(&a)
        .output()
        .unwrap();
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    let second = Command::new(env!("CARGO_BIN_EXE_functone"))
        .arg(args[0])
        .arg(args[1])
        .arg(fixture())
        .args(&args[2..])
        .arg(&b)
        .output()
        .unwrap();
    assert!(
        second.status.success(),
        "{}",
        String::from_utf8_lossy(&second.stderr)
    );
    let first_bytes = std::fs::read(&a).unwrap();
    let second_bytes = std::fs::read(&b).unwrap();
    assert_eq!(first_bytes, second_bytes);
    assert_eq!(Sha256::digest(&first_bytes), Sha256::digest(&second_bytes));
    assert!(first_bytes.len() > 44);

    let again = Command::new(env!("CARGO_BIN_EXE_functone"))
        .arg(args[0])
        .arg(args[1])
        .arg(fixture())
        .args(&args[2..])
        .arg(&a)
        .output()
        .unwrap();
    assert!(!again.status.success());
    assert_eq!(first_bytes, std::fs::read(&a).unwrap());
    let _ = std::fs::remove_file(a);
    let _ = std::fs::remove_file(b);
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
}
