use std::{
    fs,
    path::PathBuf,
    process::Command,
    sync::atomic::{AtomicUsize, Ordering},
};

use functone_core::{FrameCount, PcmFormat, Sample, SampleRate, decode_wav, encode_wav};
use functone_dsp::{ModulatedDelaySpec, SineSpec, modulated_delay, sine};

const PROJECT: &str = include_str!("../../../examples/early_cli/modulated_delay_project.json");
static NEXT: AtomicUsize = AtomicUsize::new(0);

fn directory() -> PathBuf {
    let path = std::env::temp_dir().join(format!(
        "functone-mp11a-{}-{}",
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
fn example_outputs_validate_render_deterministically_and_keep_extent() {
    let cwd = directory();
    let project = cwd.join("project.json");
    fs::write(&project, PROJECT).unwrap();
    let path = project.to_str().unwrap();

    for output in ["dry", "chorus", "vibrato", "flanger"] {
        let validation = run(
            &cwd,
            &["project", "validate", path, "--output", output, "--json"],
        );
        assert!(
            validation.status.success(),
            "{output}: {}",
            String::from_utf8_lossy(&validation.stderr)
        );
        let wav = cwd.join(format!("{output}.wav"));
        let wav_path = wav.to_str().unwrap();
        let rendered = run(
            &cwd,
            &[
                "project", "render", path, "--output", output, "--format", "pcm24", "-o", wav_path,
            ],
        );
        assert!(
            rendered.status.success(),
            "{output}: {}",
            String::from_utf8_lossy(&rendered.stderr)
        );
        let first = fs::read(&wav).unwrap();
        let (audio, rate, format) = decode_wav(&first).unwrap();
        assert_eq!(rate, SampleRate::new(48_000).unwrap());
        assert_eq!(format, PcmFormat::Pcm24);
        assert_eq!(audio.channel_count(), 1);
        assert_eq!(audio.frame_count(), 72_000);

        fs::remove_file(&wav).unwrap();
        assert!(
            run(
                &cwd,
                &[
                    "project", "render", path, "--output", output, "--format", "pcm24", "-o",
                    wav_path,
                ],
            )
            .status
            .success()
        );
        assert_eq!(fs::read(&wav).unwrap(), first, "{output} rerender changed");

        if output == "chorus" {
            let (full, _, _) = decode_wav(&first).unwrap();
            let exact_wav = cwd.join("chorus-range.wav");
            let exact = run(
                &cwd,
                &[
                    "project",
                    "render",
                    path,
                    "--output",
                    "chorus",
                    "--range",
                    "0.25s:1s",
                    "-o",
                    exact_wav.to_str().unwrap(),
                ],
            );
            assert!(
                exact.status.success(),
                "{}",
                String::from_utf8_lossy(&exact.stderr)
            );
            let (range, _, _) = decode_wav(&fs::read(exact_wav).unwrap()).unwrap();
            assert_eq!(range.frame_count(), 36_000);
            assert_eq!(
                range.channel(0).unwrap(),
                &full.channel(0).unwrap()[12_000..48_000]
            );
        }
    }

    let dry = fs::read(cwd.join("dry.wav")).unwrap();
    for output in ["chorus", "vibrato", "flanger"] {
        assert_ne!(dry, fs::read(cwd.join(format!("{output}.wav"))).unwrap());
    }
    let listed = run(&cwd, &["examples", "list", "--json"]);
    assert!(listed.status.success());
    assert!(String::from_utf8_lossy(&listed.stdout).contains("modulated-delay"));
    let operation = run(&cwd, &["operations", "info", "modulated_delay", "--json"]);
    assert!(operation.status.success());
    let operation = String::from_utf8_lossy(&operation.stdout);
    assert!(operation.contains("\"sequence_voice\""));
    assert!(operation.contains("\"early_cli_supported\":true"));

    let flanger = fs::read(cwd.join("flanger.wav")).unwrap();
    let node_output = cwd.join("flanger-node.wav");
    let rendered_node = run(
        &cwd,
        &[
            "render",
            path,
            "--graph",
            "main",
            "--node",
            "flanger",
            "--port",
            "audio",
            "-o",
            node_output.to_str().unwrap(),
        ],
    );
    assert!(
        rendered_node.status.success(),
        "{}",
        String::from_utf8_lossy(&rendered_node.stderr)
    );
    assert_eq!(flanger, fs::read(&node_output).unwrap());

    let request = cwd.join("stem-request.json");
    let stem_dir = cwd.join("stem-output");
    fs::write(
        &request,
        r#"{"stem_request_version":1,"graph_id":"main","stems":[{"id":"flanger","node_id":"flanger","port_id":"audio"}]}"#,
    )
    .unwrap();
    let stems = run(
        &cwd,
        &[
            "stems",
            "render",
            path,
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
    assert_eq!(flanger, fs::read(stem_dir.join("flanger.wav")).unwrap());
    let _ = fs::remove_dir_all(cwd);
}

#[test]
fn project_operation_matches_dsp_and_preflight_rejects_oversized_ring() {
    let cwd = directory();
    let project = cwd.join("direct.json");
    let fixture = r#"{
      "format_version":1,"settings":{"sample_rate":48000},
      "graphs":{"main":{"parameters":{},"inputs":{},"nodes":{
        "source":{"kind":"primitive","op":"sine","parameters":{
          "frequency_hz":{"kind":"literal","value":440.0},
          "amplitude":{"kind":"literal","value":0.3},
          "frames":{"kind":"literal","value":"1200"},
          "phase_cycles":{"kind":"literal","value":0.125}},"inputs":{}},
        "effect":{"kind":"primitive","op":"modulated_delay","parameters":{
          "base_delay_seconds":{"kind":"literal","value":0.02},
          "depth_seconds":{"kind":"literal","value":0.002},
          "rate_hz":{"kind":"literal","value":0.8},
          "phase_cycles":{"kind":"literal","value":0.25},
          "feedback":{"kind":"literal","value":0.2},
          "mix":{"kind":"literal","value":0.4}},
          "inputs":{"audio":{"kind":"node_output","node":"source","port":"audio"}}}
      },"outputs":{"audio":{"type":{"kind":"audio"},"source":{"kind":"node_output","node":"effect","port":"audio"}}}}}
    }"#;
    fs::write(&project, fixture).unwrap();
    let wav = cwd.join("direct.wav");
    let output = run(
        &cwd,
        &[
            "project",
            "render",
            project.to_str().unwrap(),
            "-o",
            wav.to_str().unwrap(),
            "--format",
            "pcm24",
        ],
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let rendered_wav = fs::read(&wav).unwrap();
    let source = sine(SineSpec {
        frequency_hz: 440.0,
        amplitude: Sample::from_f64(0.3).unwrap(),
        frames: FrameCount::new(1200),
        phase_cycles: 0.125,
        sample_rate: SampleRate::new(48_000).unwrap(),
    })
    .unwrap();
    let expected = modulated_delay(
        &source,
        ModulatedDelaySpec {
            base_delay_seconds: 0.02,
            depth_seconds: 0.002,
            rate_hz: 0.8,
            phase_cycles: 0.25,
            feedback: 0.2,
            mix: 0.4,
            sample_rate: SampleRate::new(48_000).unwrap(),
        },
    )
    .unwrap();
    assert_eq!(
        encode_wav(
            &expected,
            SampleRate::new(48_000).unwrap(),
            PcmFormat::Pcm24
        )
        .unwrap(),
        rendered_wav
    );

    let oversized = fixture.replace("0.02", "30.0").replace(
        "\"mix\":{\"kind\":\"literal\",\"value\":0.4}",
        "\"mix\":{\"kind\":\"literal\",\"value\":0.0}",
    );
    fs::write(&project, oversized).unwrap();
    let rejected = run(
        &cwd,
        &["project", "validate", project.to_str().unwrap(), "--json"],
    );
    assert!(!rejected.status.success());
    assert!(String::from_utf8_lossy(&rejected.stderr).contains("ring-buffer"));
    let _ = fs::remove_dir_all(cwd);
}

#[test]
fn sequence_voice_graph_accepts_modulated_delay_effect() {
    let cwd = directory();
    let project = cwd.join("voice.json");
    let fixture = r#"{
      "format_version":1,"settings":{"sample_rate":48000},
      "tunings":{"twelve_tet":{"kind":"equal_divisions","reference_hz":440.0,"reference_degree":"69","period_ratio":{"kind":"rational","value":"2/1"},"divisions":12}},
      "tempo_maps":{"tempo":{"base_bpm":"120/1","changes":[]}},
      "sequences":{"line":{"length":"1/1","notes":[{"id":"e4","start":"0/1","duration":"1/2","gate":"1/2","pitch":{"kind":"degree","value":"64"},"amplitude":0.4}],"instances":[]}},
      "graphs":{
        "main":{"parameters":{},"inputs":{},"nodes":{"renderer":{"kind":"sequence_renderer","mode":"per_note","sequence":{"kind":"literal","value":"line"},"tuning":{"kind":"literal","value":"twelve_tet"},"tempo_map":{"kind":"literal","value":"tempo"},"output_channels":{"kind":"literal","value":1},"voice":{"graph":"voice","output":"audio","arguments":{"frequency_hz":{"kind":"note_field","field":"frequency_hz"},"amplitude":{"kind":"note_field","field":"amplitude"},"frames":{"kind":"note_field","field":"gate_frames"}},"inputs":{}}}},"outputs":{"audio":{"type":{"kind":"audio"},"source":{"kind":"node_output","node":"renderer","port":"audio"}}}},
        "voice":{"parameters":{"frequency_hz":{"type":{"kind":"f64"}},"amplitude":{"type":{"kind":"f64"}},"frames":{"type":{"kind":"frame_count"}}},"inputs":{},"nodes":{"tone":{"kind":"primitive","op":"sine","parameters":{"frequency_hz":{"kind":"parameter","parameter":"frequency_hz"},"amplitude":{"kind":"parameter","parameter":"amplitude"},"frames":{"kind":"parameter","parameter":"frames"},"phase_cycles":{"kind":"literal","value":0.0}},"inputs":{}},"chorus":{"kind":"primitive","op":"modulated_delay","parameters":{"base_delay_seconds":{"kind":"literal","value":0.02},"depth_seconds":{"kind":"literal","value":0.002},"rate_hz":{"kind":"literal","value":0.8},"phase_cycles":{"kind":"literal","value":0.0},"feedback":{"kind":"literal","value":0.0},"mix":{"kind":"literal","value":0.3}},"inputs":{"audio":{"kind":"node_output","node":"tone","port":"audio"}}}},"outputs":{"audio":{"type":{"kind":"audio"},"source":{"kind":"node_output","node":"chorus","port":"audio"}}}}
      }
    }"#;
    fs::write(&project, fixture).unwrap();
    let validated = run(
        &cwd,
        &["project", "validate", project.to_str().unwrap(), "--json"],
    );
    assert!(
        validated.status.success(),
        "{}",
        String::from_utf8_lossy(&validated.stderr)
    );
    let wav = cwd.join("voice.wav");
    let rendered = run(
        &cwd,
        &[
            "project",
            "render",
            project.to_str().unwrap(),
            "-o",
            wav.to_str().unwrap(),
        ],
    );
    assert!(
        rendered.status.success(),
        "{}",
        String::from_utf8_lossy(&rendered.stderr)
    );
    let (audio, _, _) = decode_wav(&fs::read(wav).unwrap()).unwrap();
    assert_eq!(audio.channel_count(), 1);
    assert_eq!(audio.frame_count(), 24_000);
    assert!(
        audio
            .channel(0)
            .unwrap()
            .iter()
            .any(|sample| sample.raw() != 0)
    );
    let _ = fs::remove_dir_all(cwd);
}
