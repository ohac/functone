use std::{
    fs,
    path::PathBuf,
    process::Command,
    sync::atomic::{AtomicUsize, Ordering},
};

use functone_core::decode_wav;

const PROJECT: &str = include_str!("../../../examples/early_cli/drive_effects_project.json");
static NEXT: AtomicUsize = AtomicUsize::new(0);

fn directory() -> PathBuf {
    let path = std::env::temp_dir().join(format!(
        "functone-mp12b-{}-{}",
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
fn drive_project_validates_renders_deterministically_and_supports_node_stem_and_range() {
    let cwd = directory();
    let project_path = cwd.join("project.json");
    fs::write(&project_path, PROJECT).unwrap();
    let project = project_path.to_str().unwrap();
    for output in [
        "dry",
        "saturation",
        "overdrive",
        "distortion",
        "explicit_preset_settings",
        "distortion_preset",
    ] {
        let validation = run(
            &cwd,
            &[
                "project",
                "validate",
                project,
                "--profile",
                "standard",
                "--output",
                output,
                "--json",
            ],
        );
        assert!(
            validation.status.success(),
            "{output}: {}",
            String::from_utf8_lossy(&validation.stderr)
        );
        let first = cwd.join(format!("{output}.wav"));
        let second = cwd.join(format!("{output}-repeat.wav"));
        for path in [&first, &second] {
            let rendered = run(
                &cwd,
                &[
                    "project",
                    "render",
                    project,
                    "--profile",
                    "standard",
                    "--output",
                    output,
                    "--stats",
                    "--json",
                    "-o",
                    path.to_str().unwrap(),
                ],
            );
            assert!(
                rendered.status.success(),
                "{output}: {}",
                String::from_utf8_lossy(&rendered.stderr)
            );
        }
        let bytes = fs::read(&first).unwrap();
        assert_eq!(bytes, fs::read(&second).unwrap(), "{output} changed");
        let (audio, _, _) = decode_wav(&bytes).unwrap();
        assert_eq!(audio.channel_count(), 1);
        assert_eq!(audio.frame_count(), 205_714);
        if output != "dry" {
            assert_ne!(bytes, fs::read(cwd.join("dry.wav")).unwrap());
        }
    }
    assert_eq!(
        fs::read(cwd.join("explicit_preset_settings.wav")).unwrap(),
        fs::read(cwd.join("distortion_preset.wav")).unwrap(),
        "the legacy Distortion preset and equivalent explicit Operation differ"
    );

    let dry_mix_project = PROJECT.replace("\"value\": 0.65", "\"value\": 0.0");
    let dry_mix_path = cwd.join("dry-mix.json");
    fs::write(&dry_mix_path, dry_mix_project).unwrap();
    let shaped = cwd.join("mix-zero.wav");
    let dry_mix = run(
        &cwd,
        &[
            "project",
            "render",
            dry_mix_path.to_str().unwrap(),
            "--output",
            "saturation",
            "-o",
            shaped.to_str().unwrap(),
        ],
    );
    assert!(
        dry_mix.status.success(),
        "{}",
        String::from_utf8_lossy(&dry_mix.stderr)
    );
    assert_eq!(
        fs::read(shaped).unwrap(),
        fs::read(cwd.join("dry.wav")).unwrap()
    );

    let range_path = cwd.join("range.wav");
    let ranged = run(
        &cwd,
        &[
            "project",
            "render",
            project,
            "--output",
            "distortion",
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
    let (full, _, _) = decode_wav(&fs::read(cwd.join("distortion.wav")).unwrap()).unwrap();
    assert_eq!(
        range.channel(0).unwrap(),
        &full.channel(0).unwrap()[24_000..72_000]
    );

    let node_path = cwd.join("node.wav");
    let node = run(
        &cwd,
        &[
            "render",
            project,
            "--graph",
            "main",
            "--node",
            "overdrive",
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
        fs::read(cwd.join("overdrive.wav")).unwrap()
    );

    let request = cwd.join("request.json");
    fs::write(
        &request,
        r#"{"stem_request_version":1,"graph_id":"main","stems":[{"id":"sat","node_id":"saturation","port_id":"audio"}]}"#,
    )
    .unwrap();
    let stem_dir = cwd.join("stems");
    let stem = run(
        &cwd,
        &[
            "stems",
            "render",
            project,
            "--request",
            request.to_str().unwrap(),
            "--output-dir",
            stem_dir.to_str().unwrap(),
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
        fs::read(stem_dir.join("sat.wav")).unwrap(),
        fs::read(cwd.join("saturation.wav")).unwrap()
    );
}

#[test]
fn drive_operations_reject_invalid_and_oversized_specs_during_preflight() {
    let cwd = directory();
    for project in [
        PROJECT.replace("\"value\": 11.0", "\"value\": -1.0"),
        PROJECT.replace("\"value\": 8", "\"value\": 3"),
    ] {
        let path = cwd.join(format!(
            "invalid-{}.json",
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::write(&path, project).unwrap();
        let result = run(
            &cwd,
            &["project", "validate", path.to_str().unwrap(), "--json"],
        );
        assert!(!result.status.success());
    }

    let oversized = PROJECT.replacen("\"length\": \"8/1\"", "\"length\": \"1000/1\"", 1);
    let path = cwd.join("oversized.json");
    fs::write(&path, oversized).unwrap();
    let result = run(
        &cwd,
        &[
            "project",
            "validate",
            path.to_str().unwrap(),
            "--profile",
            "native_longform",
            "--json",
        ],
    );
    assert!(!result.status.success());
}

#[test]
fn distortion_is_available_in_a_sequence_voice_graph() {
    let cwd = directory();
    let marker = "        }\n      },\n      \"outputs\": {";
    let position = PROJECT
        .rfind(marker)
        .expect("Voice Graph node/output boundary");
    let replacement = r#"        },
        "drive": {
          "kind": "primitive",
          "op": "distortion",
          "parameters": {
            "kind": {"kind":"literal","value":"tanh"},
            "drive": {"kind":"literal","value":4.0},
            "tone": {"kind":"literal","value":0.65},
            "mix": {"kind":"literal","value":0.7},
            "oversample_factor": {"kind":"literal","value":4}
          },
          "inputs": {"audio":{"kind":"node_output","node":"instrument","port":"audio"}}
        }
      },
      "outputs": {"#;
    let mut project = String::from(&PROJECT[..position]);
    project.push_str(replacement);
    project.push_str(&PROJECT[position + marker.len()..]);
    let output = project.rfind("\"node\": \"instrument\"").unwrap();
    project.replace_range(
        output..output + "\"node\": \"instrument\"".len(),
        "\"node\": \"drive\"",
    );
    let path = cwd.join("voice-drive.json");
    fs::write(&path, project).unwrap();
    let result = run(
        &cwd,
        &[
            "project",
            "validate",
            path.to_str().unwrap(),
            "--profile",
            "standard",
            "--json",
        ],
    );
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let rendered = run(
        &cwd,
        &[
            "project",
            "render",
            path.to_str().unwrap(),
            "--profile",
            "standard",
            "--output",
            "dry",
            "-o",
            cwd.join("voice.wav").to_str().unwrap(),
        ],
    );
    assert!(
        rendered.status.success(),
        "{}",
        String::from_utf8_lossy(&rendered.stderr)
    );
}
