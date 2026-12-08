use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
    sync::atomic::{AtomicUsize, Ordering},
};

use functone_core::{
    FrameCount, PcmFormat, Sample, SampleRate, decode_wav, encode_wav, inspect_wav,
};
use functone_dsp::{AudioGraph, AudioOp, SineSpec, sine};

const FIXTURE: &str = include_str!("../../../examples/early_cli/sine_project.json");
const GAIN_FIXTURE: &str = include_str!("../../../examples/early_cli/sine_gain_project.json");
const ADDITIVE_FIXTURE: &str = include_str!("../../../examples/early_cli/additive_project.json");
const CHORD_FIXTURE: &str = include_str!("../../../examples/early_cli/chord_project.json");
const SCALE_FIXTURE: &str = include_str!("../../../examples/early_cli/scale_project.json");
const ODE_TO_JOY_FIXTURE: &str =
    include_str!("../../../examples/early_cli/ode_to_joy_project.json");
static NEXT: AtomicUsize = AtomicUsize::new(0);

fn paths() -> (PathBuf, PathBuf) {
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let stem = format!("functone-e1-{}-{id}", std::process::id());
    let root = std::env::temp_dir();
    (
        root.join(format!("{stem}.json")),
        root.join(format!("{stem}.wav")),
    )
}

fn run(project: &std::path::Path, output: &std::path::Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_functone"))
        .args([
            "project",
            "render",
            project.to_str().unwrap(),
            "--graph",
            "main",
            "--output",
            "audio",
            "-o",
            output.to_str().unwrap(),
        ])
        .output()
        .unwrap()
}

fn run_invalid(contents: &str) -> (Output, Vec<u8>) {
    let (project, output) = paths();
    fs::write(&project, contents).unwrap();
    let sentinel = b"existing-output-must-survive".to_vec();
    fs::write(&output, &sentinel).unwrap();
    let result = run(&project, &output);
    let retained = fs::read(&output).unwrap();
    let _ = fs::remove_file(project);
    let _ = fs::remove_file(output);
    (result, retained)
}

fn render_contents(contents: &str) -> Vec<u8> {
    let (project, output) = paths();
    fs::write(&project, contents).unwrap();
    let result = run(&project, &output);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let bytes = fs::read(&output).unwrap();
    let _ = fs::remove_file(project);
    let _ = fs::remove_file(output);
    bytes
}

#[test]
fn project_sine_wav_matches_runtime_and_direct_cli_and_is_repeatable() {
    let (project, output) = paths();
    fs::write(&project, FIXTURE).unwrap();
    let first = run(&project, &output);
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    let bytes = fs::read(&output).unwrap();
    let info = inspect_wav(&bytes).unwrap();
    assert_eq!(info.sample_rate, SampleRate::new(48_000).unwrap());
    assert_eq!(info.channels, 1);
    assert_eq!(info.frames, 48_000);
    assert_eq!(info.format, PcmFormat::Pcm24);

    let (decoded, rate, format) = decode_wav(&bytes).unwrap();
    let expected = sine(SineSpec {
        frequency_hz: 440.0,
        amplitude: Sample::from_f64(0.8).unwrap(),
        frames: FrameCount::new(48_000),
        sample_rate: SampleRate::new(48_000).unwrap(),
        phase_cycles: 0.0,
    })
    .unwrap();
    assert_eq!(rate, SampleRate::new(48_000).unwrap());
    assert_eq!(format, PcmFormat::Pcm24);
    let expected_wav = encode_wav(
        &expected,
        SampleRate::new(48_000).unwrap(),
        PcmFormat::Pcm24,
    )
    .unwrap();
    let (expected_pcm24, _, _) = decode_wav(&expected_wav).unwrap();
    assert_eq!(decoded, expected_pcm24);
    assert_eq!(bytes, expected_wav);

    assert!(run(&project, &output).status.success());
    assert_eq!(fs::read(&output).unwrap(), bytes);

    let direct = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args([
            "sine",
            "440",
            "0.8",
            "48000",
            "48000",
            output.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(direct.status.success());
    assert_eq!(fs::read(&output).unwrap(), bytes);
    let _ = fs::remove_file(project);
    let _ = fs::remove_file(output);
}

#[test]
fn reader_and_render_failures_are_nonzero_and_preserve_existing_output() {
    let invalids = [
        "{",
        &FIXTURE.replace("\"sample_rate\": 48000", "\"sample_rate\": 48000, \"sample_rate\": 48000"),
        &FIXTURE.replace("\"format_version\": 1", "\"format_version\": 2"),
        &FIXTURE.replace("\"frequency_hz\": {\n              \"kind\": \"literal\",\n              \"value\": 440.0\n            },\n            ", ""),
        &FIXTURE.replace("\"value\": \"48000\"", "\"value\": 48000"),
        &FIXTURE.replace("\"sample_rate\": 48000", "\"sample_rate\": 0"),
        &FIXTURE.replace("\"value\": \"48000\"", "\"value\": \"18446744073709551615\""),
        &FIXTURE.replace("\"node\": \"tone\"", "\"node\": \"missing\""),
        &FIXTURE.replace("\"port\": \"audio\"", "\"port\": \"missing\""),
        &FIXTURE.replace("\"op\": \"sine\"", "\"op\": \"unsupported\""),
        &FIXTURE.replace("\"kind\": \"literal\",\n              \"value\": 440.0", "\"kind\": \"parameter\",\n              \"parameter\": \"frequency\""),
        &FIXTURE.replace(
            "\"graphs\": {",
            "\"sequences\": {\"song\": {}},\n  \"graphs\": {",
        ),
    ];
    for input in invalids {
        let (result, retained) = run_invalid(input);
        assert!(!result.status.success());
        assert!(!String::from_utf8_lossy(&result.stderr).trim().is_empty());
        assert_eq!(retained, b"existing-output-must-survive");
    }
}

#[test]
fn absent_graph_output_and_file_errors_are_reported() {
    let (project, output) = paths();
    fs::write(&project, FIXTURE).unwrap();
    let missing_graph = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args([
            "project",
            "render",
            project.to_str().unwrap(),
            "--graph",
            "other",
            "--output",
            "audio",
            "-o",
            output.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(!missing_graph.status.success());
    assert!(!output.exists());
    let missing_output = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args([
            "project",
            "render",
            project.to_str().unwrap(),
            "--graph",
            "main",
            "--output",
            "other",
            "-o",
            output.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(!missing_output.status.success());
    assert!(!output.exists());
    let missing_input = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args([
            "project",
            "render",
            "missing.json",
            "--graph",
            "main",
            "--output",
            "audio",
            "-o",
            output.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(!missing_input.status.success());
    assert!(!output.exists());
    let bad_output = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args([
            "project",
            "render",
            project.to_str().unwrap(),
            "--graph",
            "main",
            "--output",
            "audio",
            "-o",
            "/no/such/directory/out.wav",
        ])
        .output()
        .unwrap();
    assert!(!bad_output.status.success());
    let _ = fs::remove_file(project);
}

#[test]
fn gain_additive_chord_and_fanout_render_with_runtime_semantics() {
    let rate = SampleRate::new(48_000).unwrap();
    let gain_bytes = render_contents(GAIN_FIXTURE);
    let mut gain_graph = AudioGraph::default();
    gain_graph
        .add_node(
            0,
            AudioOp::Sine(SineSpec {
                frequency_hz: 440.0,
                amplitude: Sample::from_f64(0.8).unwrap(),
                frames: FrameCount::new(48_000),
                sample_rate: rate,
                phase_cycles: 0.0,
            }),
            0,
            1,
        )
        .unwrap();
    gain_graph
        .add_node(1, AudioOp::Gain(Sample::from_f64(0.5).unwrap()), 1, 1)
        .unwrap();
    gain_graph.connect(0, 0, 1, 0).unwrap();
    let expected = encode_wav(
        gain_graph.render((1, 0)).unwrap().buffer(),
        rate,
        PcmFormat::Pcm24,
    )
    .unwrap();
    assert_eq!(gain_bytes, expected);

    let additive = render_contents(ADDITIVE_FIXTURE);
    assert_eq!(inspect_wav(&additive).unwrap().frames, 48_000);
    let mut additive_graph = AudioGraph::default();
    for (id, frequency, amplitude) in [(0, 440.0, 0.35), (1, 880.0, 0.2), (2, 1320.0, 0.1)] {
        additive_graph
            .add_node(
                id,
                AudioOp::Sine(SineSpec {
                    frequency_hz: frequency,
                    amplitude: Sample::from_f64(amplitude).unwrap(),
                    frames: FrameCount::new(48_000),
                    sample_rate: rate,
                    phase_cycles: 0.0,
                }),
                0,
                1,
            )
            .unwrap();
        additive_graph
            .add_node(id + 3, AudioOp::Gain(Sample::ONE), 1, 1)
            .unwrap();
        additive_graph.connect(id, 0, id + 3, 0).unwrap();
    }
    additive_graph
        .add_node(
            6,
            AudioOp::Mix {
                matrix: vec![vec![Sample::ONE; 3]],
            },
            3,
            1,
        )
        .unwrap();
    for (input, source) in [3, 4, 5].into_iter().enumerate() {
        additive_graph.connect(source, 0, 6, input as u32).unwrap();
    }
    let expected = encode_wav(
        additive_graph.render((6, 0)).unwrap().buffer(),
        rate,
        PcmFormat::Pcm24,
    )
    .unwrap();
    assert_eq!(additive, expected);
    assert_eq!(additive, render_contents(ADDITIVE_FIXTURE));

    let chord = render_contents(CHORD_FIXTURE);
    let chord_info = inspect_wav(&chord).unwrap();
    assert_eq!(chord_info.sample_rate, rate);
    assert_eq!(chord_info.channels, 1);
    assert_eq!(chord_info.frames, 48_000);
    assert_eq!(chord_info.format, PcmFormat::Pcm24);

    let fanout = fanout_project(&["tone", "right", "left"]);
    let fanout_reordered = fanout_project(&["left", "tone", "right"]);
    let fanout_bytes = render_contents(&fanout);
    assert_eq!(fanout_bytes, render_contents(&fanout_reordered));
}

fn fanout_project(order: &[&str]) -> String {
    let definitions = [
        (
            "tone",
            r#""tone":{"kind":"primitive","op":"sine","parameters":{"frequency_hz":{"kind":"literal","value":440.0},"frames":{"kind":"literal","value":"48000"},"amplitude":{"kind":"literal","value":0.2}}}"#,
        ),
        (
            "left",
            r#""left":{"kind":"primitive","op":"gain","parameters":{"gain":{"kind":"literal","value":0.5}},"inputs":{"audio":{"kind":"node_output","node":"tone","port":"audio"}}}"#,
        ),
        (
            "right",
            r#""right":{"kind":"primitive","op":"gain","parameters":{"gain":{"kind":"literal","value":0.25}},"inputs":{"audio":{"kind":"node_output","node":"tone","port":"audio"}}}"#,
        ),
    ];
    let nodes = order
        .iter()
        .map(|name| definitions.iter().find(|(key, _)| key == name).unwrap().1)
        .collect::<Vec<_>>()
        .join(",");
    format!(
        r#"{{"format_version":1,"settings":{{"sample_rate":48000}},"graphs":{{"main":{{"nodes":{{{nodes},"sum":{{"kind":"primitive","op":"mix_matrix","parameters":{{"matrix":{{"kind":"literal","value":[[1.0,1.0]]}}}},"inputs":{{"audio":[{{"kind":"node_output","node":"left","port":"audio"}},{{"kind":"node_output","node":"right","port":"audio"}}]}}}}}},"outputs":{{"audio":{{"type":{{"kind":"audio"}},"source":{{"kind":"node_output","node":"sum","port":"audio"}}}}}}}}}}}}"#
    )
}

#[test]
fn rejects_invalid_connections_cycles_and_aggregate_render_limits_without_truncating_output() {
    let cases = [
        ADDITIVE_FIXTURE.replace("\"node\": \"fundamental\"", "\"node\": \"missing\""),
        ADDITIVE_FIXTURE.replace("\"port\": \"audio\"", "\"port\": \"missing\""),
        ADDITIVE_FIXTURE.replace("\"value\": [[1.0, 1.0, 1.0]]", "\"value\": [[1.0]]"),
        ADDITIVE_FIXTURE.replace("\"value\": 0.35", "\"value\": 12.0"),
        ADDITIVE_FIXTURE.replace("\"op\": \"gain\"", "\"op\": \"not_supported\""),
        GAIN_FIXTURE.replace(
            "\"inputs\": {\n            \"audio\": {",
            "\"inputs\": {\n            \"audio\": [",
        ),
        r#"{"format_version":1,"settings":{"sample_rate":48000},"graphs":{"main":{"nodes":{"a":{"kind":"primitive","op":"gain","parameters":{},"inputs":{"audio":{"kind":"node_output","node":"b","port":"audio"}}},"b":{"kind":"primitive","op":"gain","parameters":{},"inputs":{"audio":{"kind":"node_output","node":"a","port":"audio"}}}},"outputs":{"audio":{"type":{"kind":"audio"},"source":{"kind":"node_output","node":"a","port":"audio"}}}}}}"#.to_owned(),
        r#"{"format_version":1,"settings":{"sample_rate":48000},"graphs":{"main":{"nodes":{"a":{"kind":"primitive","op":"sine","parameters":{"frequency_hz":{"kind":"literal","value":440.0},"frames":{"kind":"literal","value":"8000000"}}},"b":{"kind":"primitive","op":"sine","parameters":{"frequency_hz":{"kind":"literal","value":880.0},"frames":{"kind":"literal","value":"8000000"}}},"sum":{"kind":"primitive","op":"mix_matrix","parameters":{"matrix":{"kind":"literal","value":[[1.0,1.0]]}},"inputs":{"audio":[{"kind":"node_output","node":"a","port":"audio"},{"kind":"node_output","node":"b","port":"audio"}]}}},"outputs":{"audio":{"type":{"kind":"audio"},"source":{"kind":"node_output","node":"sum","port":"audio"}}}}}}"#.to_owned(),
    ];
    for input in cases {
        let (result, retained) = run_invalid(&input);
        assert!(!result.status.success(), "unexpected acceptance: {input}");
        assert!(!String::from_utf8_lossy(&result.stderr).trim().is_empty());
        assert_eq!(retained, b"existing-output-must-survive");
    }
}

#[test]
fn sequence_scale_and_ode_to_joy_render_expected_pitch_timing_and_repeatably() {
    let rate = SampleRate::new(48_000).unwrap();
    let scale = render_contents(SCALE_FIXTURE);
    let scale_info = inspect_wav(&scale).unwrap();
    assert_eq!(scale_info.sample_rate, rate);
    assert_eq!(scale_info.channels, 1);
    assert_eq!(scale_info.frames, 192_000);
    assert_eq!(scale_info.format, PcmFormat::Pcm24);
    let scale_notes = [
        (60, 24_000),
        (62, 24_000),
        (64, 24_000),
        (65, 24_000),
        (67, 24_000),
        (69, 24_000),
        (71, 24_000),
        (72, 24_000),
    ];
    assert_eq!(scale, expected_monophonic_sequence(&scale_notes, rate));
    assert_eq!(scale, render_contents(SCALE_FIXTURE));

    let ode = render_contents(ODE_TO_JOY_FIXTURE);
    let ode_info = inspect_wav(&ode).unwrap();
    assert_eq!(ode_info.sample_rate, rate);
    assert_eq!(ode_info.channels, 1);
    assert_eq!(ode_info.frames, 384_000);
    assert_eq!(ode_info.format, PcmFormat::Pcm24);
    let ode_notes = [
        (64, 24_000),
        (64, 24_000),
        (65, 24_000),
        (67, 24_000),
        (67, 24_000),
        (65, 24_000),
        (64, 24_000),
        (62, 24_000),
        (60, 24_000),
        (60, 24_000),
        (62, 24_000),
        (64, 24_000),
        (64, 36_000),
        (62, 12_000),
        (62, 48_000),
    ];
    assert_eq!(ode, expected_monophonic_sequence(&ode_notes, rate));
    assert_eq!(ode, render_contents(ODE_TO_JOY_FIXTURE));
}

fn expected_monophonic_sequence(notes: &[(i64, u64)], rate: SampleRate) -> Vec<u8> {
    let tuning = functone_seq::Tuning::equal_divisions(440.0, 69, 2.0, 12).unwrap();
    let mut samples = Vec::new();
    for (degree, frames) in notes {
        let audio = sine(SineSpec {
            frequency_hz: tuning.frequency_for_degree(*degree).unwrap(),
            amplitude: Sample::from_f64(0.18).unwrap(),
            frames: FrameCount::new(*frames),
            sample_rate: rate,
            phase_cycles: 0.0,
        })
        .unwrap();
        samples.extend_from_slice(audio.channel(0).unwrap());
    }
    encode_wav(
        &functone_core::AudioBuffer::from_channels(vec![samples]).unwrap(),
        rate,
        PcmFormat::Pcm24,
    )
    .unwrap()
}

#[test]
fn sequence_reader_rejects_invalid_music_and_preserves_existing_output() {
    let invalids = [
        SCALE_FIXTURE.replace("\"format_version\": 1", "\"format_version\": 2"),
        SCALE_FIXTURE.replace("\"duration\": \"1/1\"", "\"duration\": \"0/1\""),
        SCALE_FIXTURE.replace("\"kind\": \"degree\"", "\"kind\": \"midi\""),
        SCALE_FIXTURE.replace("\"base_bpm\": \"120/1\"", "\"base_bpm\": \"0/1\""),
        SCALE_FIXTURE.replace(
            "\"tuning\": { \"kind\": \"literal\", \"value\": \"twelve_tet\" }",
            "\"tuning\": { \"kind\": \"literal\", \"value\": \"missing_tuning\" }",
        ),
        SCALE_FIXTURE.replace("\"gate_frames\"", "\"duration_frames\""),
        SCALE_FIXTURE.replace("\"length\": \"8/1\"", "\"length\": \"1000/1\""),
        SCALE_FIXTURE.replace("\"start\": \"0/1\"", "\"start\": \"1000/1\""),
    ];
    for input in invalids {
        let (result, retained) = run_invalid(&input);
        assert!(!result.status.success(), "unexpected acceptance: {input}");
        assert!(!String::from_utf8_lossy(&result.stderr).trim().is_empty());
        assert_eq!(retained, b"existing-output-must-survive");
    }
}
