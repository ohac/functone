use std::{
    fs,
    path::PathBuf,
    process::Command,
    sync::atomic::{AtomicUsize, Ordering},
};

use functone_core::{FrameCount, PcmFormat, SampleRate, decode_wav, encode_wav};
use functone_dsp::presets::gm::GmPresetId;
use functone_dsp::{AutoPanSpec, TremoloSpec, auto_pan, tremolo};

const PROJECT: &str = include_str!("../../../examples/early_cli/tremolo_auto_pan_project.json");
static NEXT: AtomicUsize = AtomicUsize::new(0);

fn directory() -> PathBuf {
    let path = std::env::temp_dir().join(format!(
        "functone-mp11c-{}-{}",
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
fn public_outputs_match_dsp_and_support_node_stem_range_and_rerender() {
    let cwd = directory();
    let project = cwd.join("project.json");
    fs::write(&project, PROJECT).unwrap();
    let project_arg = project.to_str().unwrap();
    let rate = SampleRate::new(48_000).unwrap();
    let source = GmPresetId::ElectricPiano1
        .render(220.0, 0.6, FrameCount::new(96_000), rate)
        .unwrap();
    let expected_tremolo = tremolo(
        &source,
        TremoloSpec {
            rate_hz: 4.0,
            depth: 0.5,
            phase_cycles: 0.0,
            sample_rate: rate,
        },
    )
    .unwrap();
    let expected_auto_pan = auto_pan(
        &source,
        AutoPanSpec {
            rate_hz: 0.5,
            depth: 0.8,
            phase_cycles: 0.0,
            sample_rate: rate,
        },
    )
    .unwrap();
    let expected = [
        ("dry", &source),
        ("tremolo", &expected_tremolo),
        ("auto_pan", &expected_auto_pan),
    ];
    for (output, audio) in expected {
        let validation = run(
            &cwd,
            &[
                "project",
                "validate",
                project_arg,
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
        let wav_path = cwd.join(format!("{output}.wav"));
        let render = run(
            &cwd,
            &[
                "project",
                "render",
                project_arg,
                "--output",
                output,
                "--stats",
                "--json",
                "-o",
                wav_path.to_str().unwrap(),
            ],
        );
        assert!(
            render.status.success(),
            "{output}: {}",
            String::from_utf8_lossy(&render.stderr)
        );
        let expected_wav = encode_wav(audio, rate, PcmFormat::Pcm24).unwrap();
        let actual_wav = fs::read(&wav_path).unwrap();
        assert_eq!(
            actual_wav, expected_wav,
            "{output} differs from direct DSP output"
        );
        let repeat = cwd.join(format!("{output}-repeat.wav"));
        assert!(
            run(
                &cwd,
                &[
                    "project",
                    "render",
                    project_arg,
                    "--output",
                    output,
                    "-o",
                    repeat.to_str().unwrap()
                ]
            )
            .status
            .success()
        );
        assert_eq!(actual_wav, fs::read(repeat).unwrap());
        let (decoded, decoded_rate, _) = decode_wav(&actual_wav).unwrap();
        assert_eq!(decoded_rate, rate);
        assert_eq!(
            (decoded.channel_count(), decoded.frame_count()),
            (audio.channel_count(), 96_000)
        );
    }

    let full = decode_wav(&fs::read(cwd.join("auto_pan.wav")).unwrap())
        .unwrap()
        .0;
    let range_path = cwd.join("range.wav");
    let range = run(
        &cwd,
        &[
            "project",
            "render",
            project_arg,
            "--output",
            "auto_pan",
            "--range",
            "0.25s:1.25s",
            "-o",
            range_path.to_str().unwrap(),
        ],
    );
    assert!(
        range.status.success(),
        "{}",
        String::from_utf8_lossy(&range.stderr)
    );
    let range_audio = decode_wav(&fs::read(range_path).unwrap()).unwrap().0;
    for channel in 0..2 {
        assert_eq!(
            range_audio.channel(channel).unwrap(),
            &full.channel(channel).unwrap()[12_000..60_000]
        );
    }

    let node_path = cwd.join("node.wav");
    assert!(
        run(
            &cwd,
            &[
                "project",
                "render",
                project_arg,
                "--graph",
                "main",
                "--node",
                "auto_pan",
                "--port",
                "audio",
                "-o",
                node_path.to_str().unwrap()
            ]
        )
        .status
        .success()
    );
    assert_eq!(
        fs::read(node_path).unwrap(),
        fs::read(cwd.join("auto_pan.wav")).unwrap()
    );
    let request = cwd.join("stems.json");
    fs::write(&request, r#"{"stem_request_version":1,"graph_id":"main","stems":[{"id":"auto","node_id":"auto_pan","port_id":"audio"}]}"#).unwrap();
    let stem_dir = cwd.join("stems");
    let stems = run(
        &cwd,
        &[
            "stems",
            "render",
            project_arg,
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
    assert_eq!(
        fs::read(stem_dir.join("auto.wav")).unwrap(),
        fs::read(cwd.join("auto_pan.wav")).unwrap()
    );
    let _ = fs::remove_dir_all(cwd);
}

#[test]
fn composed_graph_can_use_tremolo_in_voice_and_auto_pan_after_renderer() {
    let cwd = directory();
    let project = cwd.join("composed.json");
    let fixture = r#"{
      "format_version":1,"settings":{"sample_rate":48000},
      "tunings":{"twelve_tet":{"kind":"equal_divisions","name":"12-TET","reference_hz":440,"reference_degree":"69","period_ratio":{"kind":"rational","value":"2/1"},"divisions":12}},
      "tempo_maps":{"tempo":{"base_bpm":"120/1","changes":[]}},
      "sequences":{"song":{"length":"1/1","notes":[{"id":"a4","start":"0/1","duration":"1/1","gate":"9/10","pitch":{"kind":"degree","value":"69"},"amplitude":0.3}],"instances":[]}},
      "graphs":{"main":{"parameters":{},"inputs":{},"nodes":{"renderer":{"kind":"sequence_renderer","mode":"per_note","sequence":{"kind":"literal","value":"song"},"tuning":{"kind":"literal","value":"twelve_tet"},"tempo_map":{"kind":"literal","value":"tempo"},"output_channels":{"kind":"literal","value":2},"voice":{"graph":"voice","output":"audio","arguments":{"frequency_hz":{"kind":"note_field","field":"frequency_hz"},"amplitude":{"kind":"note_field","field":"amplitude"},"frames":{"kind":"note_field","field":"gate_frames"}},"inputs":{}}},"pan":{"kind":"primitive","op":"auto_pan","parameters":{"rate_hz":{"kind":"literal","value":0.5},"depth":{"kind":"literal","value":0.8},"phase_cycles":{"kind":"literal","value":0.0}},"inputs":{"audio":{"kind":"node_output","node":"renderer","port":"audio"}}}},"outputs":{"audio":{"type":{"kind":"audio"},"source":{"kind":"node_output","node":"pan","port":"audio"}}}},
      "voice":{"parameters":{"frequency_hz":{"type":{"kind":"f64"}},"amplitude":{"type":{"kind":"f64"}},"frames":{"type":{"kind":"frame_count"}}},"inputs":{},"nodes":{"sine":{"kind":"primitive","op":"sine","parameters":{"frequency_hz":{"kind":"parameter","parameter":"frequency_hz"},"amplitude":{"kind":"parameter","parameter":"amplitude"},"frames":{"kind":"parameter","parameter":"frames"}},"inputs":{}},"tremolo":{"kind":"primitive","op":"tremolo","parameters":{"rate_hz":{"kind":"literal","value":4.0},"depth":{"kind":"literal","value":0.5},"phase_cycles":{"kind":"literal","value":0.0}},"inputs":{"audio":{"kind":"node_output","node":"sine","port":"audio"}}},"voice_auto_pan":{"kind":"primitive","op":"auto_pan","parameters":{"rate_hz":{"kind":"literal","value":0.5},"depth":{"kind":"literal","value":0.8},"phase_cycles":{"kind":"literal","value":0.0}},"inputs":{"audio":{"kind":"node_output","node":"tremolo","port":"audio"}}}},"outputs":{"audio":{"type":{"kind":"audio"},"source":{"kind":"node_output","node":"voice_auto_pan","port":"audio"}}}}}
    }"#;
    fs::write(&project, fixture).unwrap();
    let path = project.to_str().unwrap();
    let validation = run(&cwd, &["validate", path, "--json"]);
    assert!(
        validation.status.success(),
        "{}",
        String::from_utf8_lossy(&validation.stderr)
    );
    let wav = cwd.join("result.wav");
    let rendered = run(&cwd, &["render", path, "-o", wav.to_str().unwrap()]);
    assert!(
        rendered.status.success(),
        "{}",
        String::from_utf8_lossy(&rendered.stderr)
    );
    let (audio, _, _) = decode_wav(&fs::read(wav).unwrap()).unwrap();
    assert_eq!(audio.channel_count(), 2);
    assert!(
        audio
            .channel(0)
            .unwrap()
            .iter()
            .any(|sample| sample.raw() != 0)
    );
    assert!(
        audio
            .channel(1)
            .unwrap()
            .iter()
            .any(|sample| sample.raw() != 0)
    );
    let _ = fs::remove_dir_all(cwd);
}

#[test]
fn operation_parameters_are_required_and_invalid_values_fail_preflight() {
    let cwd = directory();
    let invalid = cwd.join("invalid.json");
    let project = PROJECT.replace("\"value\": 0.5", "\"value\": 1.1");
    fs::write(&invalid, project).unwrap();
    let result = run(
        &cwd,
        &[
            "project",
            "validate",
            invalid.to_str().unwrap(),
            "--output",
            "dry",
            "--json",
        ],
    );
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stdout).contains("depth"));

    let missing = cwd.join("missing.json");
    let project = PROJECT.replace(
        "\"depth\": { \"kind\": \"literal\", \"value\": 0.5 },\n            \"phase_cycles\": { \"kind\": \"literal\", \"value\": 0.0 }",
        "\"depth\": { \"kind\": \"literal\", \"value\": 0.5 }",
    );
    fs::write(&missing, project).unwrap();
    let result = run(
        &cwd,
        &[
            "project",
            "validate",
            missing.to_str().unwrap(),
            "--output",
            "tremolo",
            "--json",
        ],
    );
    assert!(!result.status.success());
    let diagnostic = format!(
        "{}{}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(diagnostic.contains("phase_cycles"), "{diagnostic}");
    let _ = fs::remove_dir_all(cwd);
}

#[test]
fn auto_pan_rejects_more_than_two_channels_during_project_preflight() {
    let cwd = directory();
    let marker = "        \"auto_pan\": {\n          \"kind\": \"primitive\",\n          \"op\": \"auto_pan\",";
    let replacement = concat!(
        "        \"triple\": {\"kind\":\"primitive\",\"op\":\"mix_matrix\",",
        "\"parameters\":{\"matrix\":{\"kind\":\"literal\",\"value\":[[1.0],[1.0],[1.0]]}},",
        "\"inputs\":{\"audio\":[{\"kind\":\"node_output\",\"node\":\"electric_piano\",\"port\":\"audio\"}]}},\n",
        "        \"auto_pan\": {\n          \"kind\": \"primitive\",\n          \"op\": \"auto_pan\","
    );
    let with_triple = PROJECT.replacen(marker, replacement, 1);
    assert_ne!(with_triple, PROJECT);
    let auto_pan_start = with_triple.find("\"auto_pan\": {").unwrap();
    let (before, auto_pan) = with_triple.split_at(auto_pan_start);
    let auto_pan = auto_pan.replacen("\"node\": \"electric_piano\"", "\"node\": \"triple\"", 1);
    let project = cwd.join("too-many-channels.json");
    fs::write(&project, format!("{before}{auto_pan}")).unwrap();
    let result = run(
        &cwd,
        &[
            "project",
            "validate",
            project.to_str().unwrap(),
            "--output",
            "auto_pan",
            "--json",
        ],
    );
    assert!(!result.status.success());
    let diagnostic = format!(
        "{}{}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(diagnostic.contains("Mono or Stereo"), "{diagnostic}");
    let _ = fs::remove_dir_all(cwd);
}
