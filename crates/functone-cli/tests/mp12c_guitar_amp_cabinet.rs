use std::{
    fs,
    path::PathBuf,
    process::Command,
    sync::atomic::{AtomicUsize, Ordering},
};

use functone_core::decode_wav;

const PROJECT: &str = include_str!("../../../examples/early_cli/guitar_amp_cabinet_project.json");
static NEXT: AtomicUsize = AtomicUsize::new(0);

fn directory() -> PathBuf {
    let path = std::env::temp_dir().join(format!(
        "functone-mp12c-{}-{}",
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
fn guitar_amp_cabinet_project_validates_renders_and_supports_ranges_and_nodes() {
    let cwd = directory();
    let project_path = cwd.join("project.json");
    fs::write(&project_path, PROJECT).unwrap();
    let project = project_path.to_str().unwrap();

    for output in [
        "dry",
        "clean_amp_cabinet",
        "crunch_amp",
        "crunch_amp_cabinet",
        "high_gain_amp_cabinet",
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
        assert_eq!(
            bytes,
            fs::read(second).unwrap(),
            "{output} is not deterministic"
        );
        let (audio, rate, _) = decode_wav(&bytes).unwrap();
        assert_eq!(rate.get(), 48_000);
        assert_eq!(audio.channel_count(), 1);
        assert_eq!(audio.frame_count(), 205_714);
    }

    for output in [
        "clean_amp_cabinet",
        "crunch_amp",
        "crunch_amp_cabinet",
        "high_gain_amp_cabinet",
    ] {
        assert_ne!(
            fs::read(cwd.join("dry.wav")).unwrap(),
            fs::read(cwd.join(format!("{output}.wav"))).unwrap(),
            "{output} unexpectedly matches dry"
        );
    }

    let ranged_path = cwd.join("range.wav");
    let ranged = run(
        &cwd,
        &[
            "project",
            "render",
            project,
            "--output",
            "high_gain_amp_cabinet",
            "--range",
            "0.5s:1.5s",
            "-o",
            ranged_path.to_str().unwrap(),
        ],
    );
    assert!(
        ranged.status.success(),
        "{}",
        String::from_utf8_lossy(&ranged.stderr)
    );
    let (range, _, _) = decode_wav(&fs::read(ranged_path).unwrap()).unwrap();
    let (full, _, _) =
        decode_wav(&fs::read(cwd.join("high_gain_amp_cabinet.wav")).unwrap()).unwrap();
    assert_eq!(
        range.channel(0).unwrap(),
        &full.channel(0).unwrap()[24_000..72_000]
    );

    let node_path = cwd.join("amp-node.wav");
    let node = run(
        &cwd,
        &[
            "render",
            project,
            "--graph",
            "main",
            "--node",
            "crunch_amp",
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
        fs::read(cwd.join("crunch_amp.wav")).unwrap()
    );

    let request_path = cwd.join("request.json");
    fs::write(
        &request_path,
        r#"{"stem_request_version":1,"graph_id":"main","stems":[{"id":"cab","node_id":"crunch_amp_cabinet","port_id":"audio"}]}"#,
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
            request_path.to_str().unwrap(),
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
        fs::read(stem_dir.join("cab.wav")).unwrap(),
        fs::read(cwd.join("crunch_amp_cabinet.wav")).unwrap()
    );
}

#[test]
fn amp_and_cabinet_lower_inside_a_sequence_voice_graph() {
    let cwd = directory();
    let marker = "        }\n      },\n      \"outputs\": {";
    let position = PROJECT
        .rfind(marker)
        .expect("Voice Graph node/output boundary");
    let addition = r#"        },
        "amp": {
          "kind": "primitive",
          "op": "guitar_amp",
          "parameters": {
            "kind": {"kind":"literal","value":"tanh"},
            "drive": {"kind":"literal","value":3.0},
            "bass_db": {"kind":"literal","value":0.0},
            "mid_db": {"kind":"literal","value":1.0},
            "treble_db": {"kind":"literal","value":-1.0},
            "master_db": {"kind":"literal","value":-3.0},
            "oversample_factor": {"kind":"literal","value":2}
          },
          "inputs": {"audio":{"kind":"node_output","node":"instrument","port":"audio"}}
        },
        "cabinet": {
          "kind": "primitive",
          "op": "guitar_cabinet",
          "parameters": {
            "low_cut_hz": {"kind":"literal","value":80.0},
            "resonance_hz": {"kind":"literal","value":120.0},
            "resonance_gain_db": {"kind":"literal","value":2.0},
            "mid_hz": {"kind":"literal","value":2000.0},
            "mid_gain_db": {"kind":"literal","value":2.0},
            "high_cut_hz": {"kind":"literal","value":5000.0}
          },
          "inputs": {"audio":{"kind":"node_output","node":"amp","port":"audio"}}
        }
      },
      "outputs": {"#;
    let mut project = String::from(&PROJECT[..position]);
    project.push_str(addition);
    project.push_str(&PROJECT[position + marker.len()..]);
    let output_node = project.rfind("\"node\": \"instrument\"").unwrap();
    project.replace_range(
        output_node..output_node + "\"node\": \"instrument\"".len(),
        "\"node\": \"cabinet\"",
    );
    let path = cwd.join("voice-amp-cabinet.json");
    fs::write(&path, project).unwrap();
    let validation = run(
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
        validation.status.success(),
        "{}",
        String::from_utf8_lossy(&validation.stderr)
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
