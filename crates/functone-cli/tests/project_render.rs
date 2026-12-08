use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
    sync::atomic::{AtomicUsize, Ordering},
};

use functone_core::{
    FrameCount, PcmFormat, Sample, SampleRate, decode_wav, encode_wav, inspect_wav,
};
use functone_dsp::{SineSpec, sine};

const FIXTURE: &str = include_str!("../../../examples/early_cli/sine_project.json");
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
