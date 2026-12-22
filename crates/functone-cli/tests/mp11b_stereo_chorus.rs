use std::{
    fs,
    path::PathBuf,
    process::Command,
    sync::atomic::{AtomicUsize, Ordering},
};

use functone_core::{PcmFormat, SampleRate, decode_wav};

const PROJECT: &str = include_str!("../../../examples/early_cli/stereo_chorus_project.json");
static NEXT: AtomicUsize = AtomicUsize::new(0);

fn directory() -> PathBuf {
    let path = std::env::temp_dir().join(format!(
        "functone-mp11b-{}-{}",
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

fn replace_node_value(project: &str, node: &str, parameter: &str, old: &str, new: &str) -> String {
    let node_start = project.find(&format!("\"{node}\"")).unwrap();
    let tail = &project[node_start..];
    let parameter_start = tail.find(&format!("\"{parameter}\"")).unwrap();
    let value_offset = tail[parameter_start..].find(old).unwrap();
    let value_start = node_start + parameter_start + value_offset;
    let mut result = project.to_owned();
    result.replace_range(value_start..value_start + old.len(), new);
    result
}

#[test]
fn public_project_validates_renders_stereo_and_matches_related_paths() {
    let cwd = directory();
    let project = cwd.join("project.json");
    fs::write(&project, PROJECT).unwrap();
    let project = project.to_str().unwrap();
    for output in [
        "dry",
        "mono_chorus",
        "stereo_phase_0",
        "stereo_phase_025",
        "stereo_phase_05",
    ] {
        let validation = run(
            &cwd,
            &["project", "validate", project, "--output", output, "--json"],
        );
        assert!(
            validation.status.success(),
            "{output}: {}",
            String::from_utf8_lossy(&validation.stderr)
        );
        let wav = cwd.join(format!("{output}.wav"));
        let wav_path = wav.to_str().unwrap();
        let render = run(
            &cwd,
            &[
                "project", "render", project, "--output", output, "--stats", "--json", "-o",
                wav_path,
            ],
        );
        assert!(
            render.status.success(),
            "{output}: {}",
            String::from_utf8_lossy(&render.stderr)
        );
        let bytes = fs::read(&wav).unwrap();
        let (audio, rate, format) = decode_wav(&bytes).unwrap();
        assert_eq!(rate, SampleRate::new(48_000).unwrap());
        assert_eq!(format, PcmFormat::Pcm24);
        assert_eq!((audio.channel_count(), audio.frame_count()), (2, 72_000));
        if output == "dry" {
            assert_eq!(audio.channel(0), audio.channel(1));
        }

        let repeat = cwd.join(format!("{output}-repeat.wav"));
        assert!(
            run(
                &cwd,
                &[
                    "project",
                    "render",
                    project,
                    "--output",
                    output,
                    "-o",
                    repeat.to_str().unwrap(),
                ],
            )
            .status
            .success()
        );
        assert_eq!(
            bytes,
            fs::read(repeat).unwrap(),
            "{output} changed on rerender"
        );

        if output == "mono_chorus" {
            fs::write(cwd.join("mono.wav"), bytes).unwrap();
        } else if output == "stereo_phase_0" {
            assert_eq!(bytes, fs::read(cwd.join("mono.wav")).unwrap());
        }
    }
    assert_ne!(
        fs::read(cwd.join("stereo_phase_025.wav")).unwrap(),
        fs::read(cwd.join("stereo_phase_05.wav")).unwrap()
    );

    let full_path = cwd.join("stereo_phase_025.wav");
    let (full, _, _) = decode_wav(&fs::read(&full_path).unwrap()).unwrap();
    let range_path = cwd.join("range.wav");
    let range = run(
        &cwd,
        &[
            "project",
            "render",
            project,
            "--output",
            "stereo_phase_025",
            "--range",
            "0.25s:1s",
            "-o",
            range_path.to_str().unwrap(),
        ],
    );
    assert!(
        range.status.success(),
        "{}",
        String::from_utf8_lossy(&range.stderr)
    );
    let (range_audio, _, _) = decode_wav(&fs::read(range_path).unwrap()).unwrap();
    assert_eq!(range_audio.channel_count(), 2);
    for channel in 0..2 {
        assert_eq!(
            range_audio.channel(channel).unwrap(),
            &full.channel(channel).unwrap()[12_000..48_000]
        );
    }

    let node = cwd.join("node.wav");
    let node_result = run(
        &cwd,
        &[
            "project",
            "render",
            project,
            "--graph",
            "main",
            "--node",
            "stereo_chorus_phase_025",
            "--port",
            "audio",
            "-o",
            node.to_str().unwrap(),
        ],
    );
    assert!(
        node_result.status.success(),
        "{}",
        String::from_utf8_lossy(&node_result.stderr)
    );
    assert_eq!(fs::read(node).unwrap(), fs::read(&full_path).unwrap());

    let request = cwd.join("stems.json");
    let stem_dir = cwd.join("stems");
    fs::write(
        &request,
        r#"{"stem_request_version":1,"graph_id":"main","stems":[{"id":"phase025","node_id":"stereo_chorus_phase_025","port_id":"audio"}]}"#,
    )
    .unwrap();
    let stems = run(
        &cwd,
        &[
            "stems",
            "render",
            project,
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
        fs::read(stem_dir.join("phase025.wav")).unwrap(),
        fs::read(full_path).unwrap()
    );
    let _ = fs::remove_dir_all(cwd);
}

#[test]
fn project_preflight_rejects_invalid_offset_and_oversized_ring_before_render() {
    let cwd = directory();
    let invalid = cwd.join("invalid.json");
    let invalid_project = replace_node_value(
        PROJECT,
        "stereo_chorus_phase_025",
        "phase_offset_cycles",
        "\"value\": 0.25",
        "\"value\": 1.25",
    );
    fs::write(&invalid, invalid_project).unwrap();
    let result = run(
        &cwd,
        &[
            "project",
            "validate",
            invalid.to_str().unwrap(),
            "--output",
            "stereo_phase_025",
            "--json",
        ],
    );
    assert!(!result.status.success());

    let oversized = cwd.join("oversized.json");
    let oversized_project = replace_node_value(
        PROJECT,
        "stereo_chorus_phase_025",
        "base_delay_seconds",
        "\"value\": 0.02",
        "\"value\": 30.0",
    );
    let oversized_project = replace_node_value(
        &oversized_project,
        "stereo_chorus_phase_025",
        "mix",
        "\"value\": 0.3",
        "\"value\": 0.0",
    );
    fs::write(&oversized, oversized_project).unwrap();
    let result = run(
        &cwd,
        &[
            "project",
            "validate",
            oversized.to_str().unwrap(),
            "--output",
            "stereo_phase_025",
            "--json",
        ],
    );
    assert!(!result.status.success());
    let _ = fs::remove_dir_all(cwd);
}

#[test]
fn stereo_chorus_voice_graph_validates_renders_and_infers_stereo_output() {
    let cwd = directory();
    let project = cwd.join("voice.json");
    let fixture = r#"{
      "format_version":1,"settings":{"sample_rate":48000},
      "tunings":{"twelve_tet":{"kind":"equal_divisions","name":"12-TET","reference_hz":440,"reference_degree":"69","period_ratio":{"kind":"rational","value":"2/1"},"divisions":12}},
      "tempo_maps":{"tempo":{"base_bpm":"120/1","changes":[]}},
      "sequences":{"song":{"length":"1/1","notes":[{"id":"a4","start":"0/1","duration":"1/1","gate":"9/10","pitch":{"kind":"degree","value":"69"},"amplitude":0.3}],"instances":[]}},
      "graphs":{
        "main":{"parameters":{},"inputs":{},"nodes":{"renderer":{"kind":"sequence_renderer","mode":"per_note","sequence":{"kind":"literal","value":"song"},"tuning":{"kind":"literal","value":"twelve_tet"},"tempo_map":{"kind":"literal","value":"tempo"},"output_channels":{"kind":"literal","value":2},"voice":{"graph":"voice","output":"audio","arguments":{"frequency_hz":{"kind":"note_field","field":"frequency_hz"},"amplitude":{"kind":"note_field","field":"amplitude"},"frames":{"kind":"note_field","field":"gate_frames"}},"inputs":{}}}},"outputs":{"audio":{"type":{"kind":"audio"},"source":{"kind":"node_output","node":"renderer","port":"audio"}}}},
        "voice":{"parameters":{"frequency_hz":{"type":{"kind":"f64"}},"amplitude":{"type":{"kind":"f64"}},"frames":{"type":{"kind":"frame_count"}}},"inputs":{},"nodes":{"tone":{"kind":"primitive","op":"sine","parameters":{"frequency_hz":{"kind":"parameter","parameter":"frequency_hz"},"amplitude":{"kind":"parameter","parameter":"amplitude"},"frames":{"kind":"parameter","parameter":"frames"}},"inputs":{}},"chorus":{"kind":"primitive","op":"stereo_chorus","parameters":{"base_delay_seconds":{"kind":"literal","value":0.02},"depth_seconds":{"kind":"literal","value":0.002},"rate_hz":{"kind":"literal","value":0.8},"phase_cycles":{"kind":"literal","value":0.0},"phase_offset_cycles":{"kind":"literal","value":0.25},"mix":{"kind":"literal","value":0.3}},"inputs":{"audio":{"kind":"node_output","node":"tone","port":"audio"}}}},"outputs":{"audio":{"type":{"kind":"audio"},"source":{"kind":"node_output","node":"chorus","port":"audio"}}}}
      }
    }"#;
    fs::write(&project, fixture).unwrap();
    let validation = run(
        &cwd,
        &["project", "validate", project.to_str().unwrap(), "--json"],
    );
    assert!(
        validation.status.success(),
        "{}",
        String::from_utf8_lossy(&validation.stderr)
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
