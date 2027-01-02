use std::{
    fs,
    path::PathBuf,
    process::Command,
    sync::atomic::{AtomicUsize, Ordering},
};

static NEXT: AtomicUsize = AtomicUsize::new(0);

fn dir() -> PathBuf {
    let path = std::env::temp_dir().join(format!(
        "functone-e4b-{}-{}",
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
fn profile_and_override_values_are_stable_and_order_independent() {
    let cwd = dir();
    let standard = cli(&cwd, &["limits", "--json"]);
    assert!(standard.status.success());
    let standard = String::from_utf8(standard.stdout).unwrap();
    assert!(standard.contains("\"profile\":\"standard\""));
    assert!(standard.contains("\"id\":\"output_frames\",\"value\":8000000"));
    assert!(standard.contains("\"configurable\":false"));

    let large = cli(&cwd, &["limits", "--profile", "large", "--json"]);
    assert!(large.status.success());
    let large = String::from_utf8(large.stdout).unwrap();
    assert!(large.contains("\"profile\":\"large\""));
    assert!(large.contains("\"id\":\"expanded_notes\",\"value\":8192"));
    assert!(large.contains("\"id\":\"renderer_output_frames_sum\",\"value\":128000000"));

    let first = cli(
        &cwd,
        &[
            "limits",
            "--limit",
            "output_frames=48000000",
            "--profile",
            "large",
            "--json",
        ],
    );
    let second = cli(
        &cwd,
        &[
            "limits",
            "--profile",
            "large",
            "--limit",
            "output_frames=48000000",
            "--json",
        ],
    );
    assert!(first.status.success());
    assert!(second.status.success());
    assert_eq!(first.stdout, second.stdout);
    let output = String::from_utf8(first.stdout).unwrap();
    assert!(output.contains("\"overrides\":{\"output_frames\":48000000}"));
    assert!(output.contains("\"id\":\"output_frames\",\"value\":48000000"));

    let explicit_baseline = cli(
        &cwd,
        &[
            "limits",
            "--profile",
            "standard",
            "--limit",
            "output_frames=8000000",
            "--json",
        ],
    );
    assert!(explicit_baseline.status.success());
    let explicit_baseline = String::from_utf8(explicit_baseline.stdout).unwrap();
    assert!(explicit_baseline.contains("\"overrides\":{\"output_frames\":8000000}"));

    for args in [
        vec!["limits", "--profile", "fast"],
        vec!["limits", "--limit", "not_a_resource=1"],
        vec!["limits", "--limit", "output_frames=nope"],
        vec!["limits", "--limit", "output_frames=48000001"],
        vec!["limits", "--limit", "json_depth=1000"],
        vec![
            "limits",
            "--limit",
            "output_frames=1",
            "--limit",
            "output_frames=2",
        ],
    ] {
        let result = cli(&cwd, &args);
        assert!(!result.status.success(), "{args:?} unexpectedly succeeded");
    }
    let _ = fs::remove_dir_all(cwd);
}
