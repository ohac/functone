use std::{
    fs,
    path::PathBuf,
    process::Command,
    sync::atomic::{AtomicUsize, Ordering},
};

use functone_core::decode_wav;

const PROJECT: &str = include_str!("../../../examples/early_cli/wah_comparison_project.json");
static NEXT: AtomicUsize = AtomicUsize::new(0);

fn directory() -> PathBuf {
    let path = std::env::temp_dir().join(format!(
        "functone-mp12a-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir_all(&path).unwrap();
    path
}

fn run(cwd: &PathBuf, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_functone"))
        .current_dir(cwd)
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn wah_project_validates_renders_deterministically_and_supports_exact_range() {
    let cwd = directory();
    let project = cwd.join("project.json");
    fs::write(&project, PROJECT).unwrap();
    let project_arg = project.to_str().unwrap();
    let outputs = [
        "dry",
        "manual_wah",
        "auto_wah_up",
        "auto_wah_down",
        "lfo_wah",
    ];
    let mut decoded = Vec::new();
    for name in outputs {
        let validation = run(
            &cwd,
            &[
                "project",
                "validate",
                project_arg,
                "--profile",
                "standard",
                "--output",
                name,
                "--json",
            ],
        );
        assert!(
            validation.status.success(),
            "{name}: {}",
            String::from_utf8_lossy(&validation.stderr)
        );
        let first = cwd.join(format!("{name}.wav"));
        let second = cwd.join(format!("{name}-repeat.wav"));
        for path in [&first, &second] {
            let rendered = run(
                &cwd,
                &[
                    "project",
                    "render",
                    project_arg,
                    "--profile",
                    "standard",
                    "--output",
                    name,
                    "--stats",
                    "--json",
                    "-o",
                    path.to_str().unwrap(),
                ],
            );
            assert!(
                rendered.status.success(),
                "{name}: {}",
                String::from_utf8_lossy(&rendered.stderr)
            );
        }
        let first_bytes = fs::read(first).unwrap();
        assert_eq!(
            first_bytes,
            fs::read(second).unwrap(),
            "{name} is not deterministic"
        );
        let (audio, rate, _) = decode_wav(&first_bytes).unwrap();
        assert_eq!(rate.get(), 48_000);
        assert_eq!((audio.channel_count(), audio.frame_count()), (1, 205_714));
        decoded.push(audio);
    }
    assert_ne!(
        decoded[0], decoded[1],
        "manual wah should change the dry signal"
    );
    assert_ne!(
        decoded[0], decoded[2],
        "auto wah should change the dry signal"
    );
    assert_ne!(
        decoded[0], decoded[4],
        "LFO wah should change the dry signal"
    );

    let full = &decoded[4];
    let range_path = cwd.join("range.wav");
    let ranged = run(
        &cwd,
        &[
            "project",
            "render",
            project_arg,
            "--profile",
            "standard",
            "--output",
            "lfo_wah",
            "--range",
            "0.5s:1.5s",
            "-o",
            range_path.to_str().unwrap(),
        ],
    );
    assert!(
        ranged.status.success(),
        "{}",
        String::from_utf8_lossy(&ranged.stderr)
    );
    let (range, _, _) = decode_wav(&fs::read(range_path).unwrap()).unwrap();
    assert_eq!(
        range.channel(0).unwrap(),
        &full.channel(0).unwrap()[24_000..72_000]
    );

    let node_path = cwd.join("manual-node.wav");
    let node = run(
        &cwd,
        &[
            "render",
            project_arg,
            "--graph",
            "main",
            "--node",
            "manual_wah",
            "--port",
            "audio",
            "-o",
            node_path.to_str().unwrap(),
        ],
    );
    assert!(
        node.status.success(),
        "{}",
        String::from_utf8_lossy(&node.stderr)
    );
    assert_eq!(
        fs::read(node_path).unwrap(),
        fs::read(cwd.join("manual_wah.wav")).unwrap()
    );

    let request = cwd.join("stems-request.json");
    let stems = cwd.join("stems");
    fs::write(
        &request,
        r#"{"stem_request_version":1,"graph_id":"main","stems":[{"id":"manual","node_id":"manual_wah","port_id":"audio"}]}"#,
    ).unwrap();
    let stem = run(
        &cwd,
        &[
            "stems",
            "render",
            project_arg,
            "--request",
            request.to_str().unwrap(),
            "--output-dir",
            stems.to_str().unwrap(),
            "--profile",
            "standard",
        ],
    );
    assert!(
        stem.status.success(),
        "{}",
        String::from_utf8_lossy(&stem.stderr)
    );
    assert_eq!(
        fs::read(stems.join("manual.wav")).unwrap(),
        fs::read(cwd.join("manual_wah.wav")).unwrap()
    );
}

#[test]
fn wah_rejects_control_source_values_outside_normalized_range_in_preflight() {
    let cwd = directory();
    let invalid = PROJECT.replace("\"value\": 0.92", "\"value\": 1.2");
    let project = cwd.join("invalid.json");
    fs::write(&project, invalid).unwrap();
    let result = run(
        &cwd,
        &[
            "project",
            "validate",
            project.to_str().unwrap(),
            "--profile",
            "standard",
            "--output",
            "manual_wah",
            "--json",
        ],
    );
    assert!(!result.status.success());
    let diagnostic = String::from_utf8_lossy(&result.stdout);
    assert!(
        diagnostic.contains("Wah position Control Source")
            || String::from_utf8_lossy(&result.stderr).contains("Wah position Control Source")
    );
}
