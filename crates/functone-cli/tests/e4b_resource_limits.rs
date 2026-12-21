use std::{
    fs,
    path::PathBuf,
    process::Command,
    sync::atomic::{AtomicUsize, Ordering},
};

static NEXT: AtomicUsize = AtomicUsize::new(0);
const SINE: &str = include_str!("../../../examples/early_cli/sine_project.json");
const JAZZ_32: &str = include_str!("../../../examples/early_cli/jazz_demo_32bars_project.json");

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

#[test]
fn native_authoring_is_explicit_finite_and_keeps_short_render_identical() {
    let cwd = dir();
    fs::write(cwd.join("functone.json"), SINE).unwrap();

    let native_limits = cli(&cwd, &["limits", "--profile", "native_authoring", "--json"]);
    assert!(native_limits.status.success());
    let native_limits = String::from_utf8(native_limits.stdout).unwrap();
    assert!(native_limits.contains("\"profile\":\"native_authoring\""));
    assert!(native_limits.contains("\"id\":\"intermediate_channel_frames\",\"value\":512000000"));
    assert!(
        native_limits.contains("\"id\":\"cumulative_voice_graph_node_frames\",\"value\":128000000")
    );
    assert!(native_limits.contains("\"id\":\"output_frames\",\"value\":32000000"));

    let too_large = cli(
        &cwd,
        &[
            "limits",
            "--profile",
            "native_authoring",
            "--limit",
            "intermediate_channel_frames=512000001",
        ],
    );
    assert!(!too_large.status.success());

    for profile in ["standard", "large", "native_authoring"] {
        let validate = cli(&cwd, &["validate", "--profile", profile, "--json"]);
        assert!(
            validate.status.success(),
            "{profile}: {}",
            String::from_utf8_lossy(&validate.stdout)
        );
        let render = cli(
            &cwd,
            &[
                "render",
                "--profile",
                profile,
                "-o",
                &format!("{profile}.wav"),
            ],
        );
        assert!(
            render.status.success(),
            "{profile}: {}",
            String::from_utf8_lossy(&render.stderr)
        );
    }
    let standard = fs::read(cwd.join("standard.wav")).unwrap();
    assert_eq!(standard, fs::read(cwd.join("large.wav")).unwrap());
    assert_eq!(
        standard,
        fs::read(cwd.join("native_authoring.wav")).unwrap()
    );
    let _ = fs::remove_dir_all(cwd);
}

#[test]
fn native_longform_limits_are_explicit_finite_and_existing_profiles_remain_fixed() {
    let cwd = dir();
    let output = cli(&cwd, &["limits", "--profile", "native_longform", "--json"]);
    assert!(output.status.success());
    let output = String::from_utf8(output.stdout).unwrap();
    assert!(
        output.contains("\"profile\":\"native_longform\""),
        "{output}"
    );
    for (name, value) in [
        ("expanded_notes", 32_768),
        ("output_frames", 48_000_000),
        ("renderer_output_frames_sum", 256_000_000),
        ("cumulative_voice_graph_node_frames", 256_000_000),
        ("intermediate_channel_frames", 512_000_000),
        ("harmonic_stack_partial_frames", 512_000_000),
        ("formant_frames", 512_000_000),
        ("maximum_gate_polyphony", 128),
    ] {
        assert!(
            output.contains(&format!("\"id\":\"{name}\",\"value\":{value}")),
            "{name}: {output}"
        );
    }
    for profile in ["standard", "large", "native_authoring"] {
        let output = cli(&cwd, &["limits", "--profile", profile, "--json"]);
        assert!(output.status.success());
        assert!(
            String::from_utf8(output.stdout)
                .unwrap()
                .contains(&format!("\"profile\":\"{profile}\""))
        );
    }
    let project = cwd.join("jazz.json");
    fs::write(&project, JAZZ_32).unwrap();
    let output = cli(
        &cwd,
        &[
            "validate",
            "jazz.json",
            "--profile",
            "native_longform",
            "--json",
        ],
    );
    assert!(output.status.success());
    assert!(
        String::from_utf8(output.stdout)
            .unwrap()
            .contains("\"valid\":true")
    );
}

#[test]
fn standard_and_large_validate_the_same_project_with_identical_audio_semantics() {
    let cwd = dir();
    fs::write(cwd.join("functone.json"), SINE).unwrap();
    let standard = cli(&cwd, &["validate", "--json"]);
    let explicit_standard = cli(&cwd, &["validate", "--profile", "standard", "--json"]);
    let large = cli(&cwd, &["validate", "--profile", "large", "--json"]);
    assert!(standard.status.success());
    assert!(explicit_standard.status.success());
    assert!(large.status.success());
    assert_ne!(
        standard.stdout, large.stdout,
        "reports include effective limits"
    );
    for report in [&standard.stdout, &explicit_standard.stdout, &large.stdout] {
        let report = String::from_utf8_lossy(report);
        assert!(report.contains("\"output_frames\":48000"));
        assert!(report.contains("\"audio_rendered\":false"));
    }

    let default_render = cli(&cwd, &["render", "-o", "standard.wav"]);
    let large_render = cli(&cwd, &["render", "--profile", "large", "-o", "large.wav"]);
    assert!(default_render.status.success());
    assert!(large_render.status.success());
    assert_eq!(
        fs::read(cwd.join("standard.wav")).unwrap(),
        fs::read(cwd.join("large.wav")).unwrap(),
        "resource settings must not alter successful audio"
    );
    let _ = fs::remove_dir_all(cwd);
}

#[test]
fn individual_limit_override_is_used_by_preflight() {
    let cwd = dir();
    let enlarged = SINE.replace("\"value\": \"48000\"", "\"value\": \"8000001\"");
    fs::write(cwd.join("large-sine.json"), enlarged).unwrap();
    let rejected = cli(&cwd, &["validate", "large-sine.json", "--json"]);
    assert!(!rejected.status.success());
    assert!(
        String::from_utf8(rejected.stdout)
            .unwrap()
            .contains("\"resource\":\"output_frames\"")
    );

    let accepted = cli(
        &cwd,
        &[
            "validate",
            "large-sine.json",
            "--limit",
            "output_frames=8000001",
            "--json",
        ],
    );
    assert!(
        accepted.status.success(),
        "{}",
        String::from_utf8_lossy(&accepted.stdout)
    );
    let report = String::from_utf8(accepted.stdout).unwrap();
    assert!(report.contains("\"output_frames\":8000001"));
    assert!(report.contains("\"overrides\":{\"output_frames\":8000001}"));
    let _ = fs::remove_dir_all(cwd);
}

#[test]
fn large_profile_preflights_32_bars_and_standard_rejects_without_truncating_output() {
    let cwd = dir();
    fs::write(cwd.join("functone.json"), JAZZ_32).unwrap();
    let standard = cli(&cwd, &["validate", "--json"]);
    assert!(!standard.status.success());
    let standard_json = String::from_utf8(standard.stdout).unwrap();
    assert!(standard_json.contains("\"profile\":\"standard\""));
    assert!(standard_json.contains("\"code\":\"resource_limit_exceeded\""));
    assert!(standard_json.contains("\"resource\":"));
    assert!(standard_json.contains("\"used\":"));
    assert!(standard_json.contains("\"limit\":"));
    assert!(!cwd.join("functone.wav").exists());

    let sentinel = b"keep existing output";
    fs::write(cwd.join("protected.wav"), sentinel).unwrap();
    let failed_render = cli(&cwd, &["render", "-o", "protected.wav"]);
    assert!(!failed_render.status.success());
    assert_eq!(fs::read(cwd.join("protected.wav")).unwrap(), sentinel);

    let large = cli(&cwd, &["validate", "--profile", "large", "--json"]);
    assert!(
        large.status.success(),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&large.stdout),
        String::from_utf8_lossy(&large.stderr)
    );
    let report = String::from_utf8(large.stdout).unwrap();
    assert!(report.contains("\"profile\":\"large\""));
    assert!(report.contains("\"output_frames\":3072000"));
    assert!(report.contains("\"renderer_output_frames_sum\":18432000"));
    assert!(report.contains("\"cumulative_voice_graph_node_frames\":23500800"));
    assert!(report.contains("\"intermediate_channel_frames\":30720000"));
    assert!(report.contains("\"audio_rendered\":false"));

    let limited_notes = cli(
        &cwd,
        &[
            "validate",
            "--profile",
            "large",
            "--limit",
            "expanded_notes=500",
            "--json",
        ],
    );
    assert!(!limited_notes.status.success());
    let report = String::from_utf8(limited_notes.stdout).unwrap();
    assert!(report.contains("\"resource\":\"expanded_notes\""));
    assert!(report.contains("\"used\":501"));
    assert!(report.contains("\"limit\":500"));
    let _ = fs::remove_dir_all(cwd);
}
