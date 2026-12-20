use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
    sync::atomic::{AtomicUsize, Ordering},
};

use functone_core::{
    FrameCount, FramePosition, PcmFormat, PositionedAudio, Sample, SampleRate, decode_wav,
    encode_wav, inspect_wav,
};
use functone_dsp::{
    AudioGraph, AudioOp, ControlPoint, ControlSignal, Envelope, HarmonicStackSpec, Interpolation,
    Reproducibility, SineSpec, control_gain, harmonic_stack, sine,
};

const FIXTURE: &str = include_str!("../../../examples/early_cli/sine_project.json");
const GAIN_FIXTURE: &str = include_str!("../../../examples/early_cli/sine_gain_project.json");
const ADDITIVE_FIXTURE: &str = include_str!("../../../examples/early_cli/additive_project.json");
const CHORD_FIXTURE: &str = include_str!("../../../examples/early_cli/chord_project.json");
const SCALE_FIXTURE: &str = include_str!("../../../examples/early_cli/scale_project.json");
const ODE_TO_JOY_FIXTURE: &str =
    include_str!("../../../examples/early_cli/ode_to_joy_project.json");
const TWINKLE_FIXTURE: &str = include_str!("../../../examples/early_cli/twinkle_star_project.json");
const ADDITIVE_VOICE_FIXTURE: &str =
    include_str!("../../../examples/early_cli/additive_voice_project.json");
const BACH_PRELUDE_FIXTURE: &str =
    include_str!("../../../examples/early_cli/bach_prelude_846_project.json");
const MULTI_PART_FIXTURE: &str =
    include_str!("../../../examples/early_cli/multi_part_project.json");
const BACH_INVENTION_FIXTURE: &str =
    include_str!("../../../examples/early_cli/bach_invention_772_project.json");
const HARMONIC_STACK_FIXTURE: &str =
    include_str!("../../../examples/early_cli/harmonic_stack_project.json");
const HARMONIC_STACK_VOICE_FIXTURE: &str =
    include_str!("../../../examples/early_cli/harmonic_stack_voice_project.json");
const TWINKLE_GM_NYLON_FIXTURE: &str =
    include_str!("../../../examples/early_cli/twinkle_gm_nylon_project.json");
const GM_PERCUSSION_FIXTURE: &str =
    include_str!("../../../examples/early_cli/gm_percussion_project.json");
const GM_PERCUSSION_SEQUENCE_FIXTURE: &str =
    include_str!("../../../examples/early_cli/gm_percussion_sequence_project.json");
const GM_PERCUSSION_ENVELOPE_EXAMPLE: &str =
    include_str!("../../../examples/authoring/gm_percussion_envelope.json");
const GM_PERCUSSION_PER_NOTE_RELEASE_EXAMPLE: &str =
    include_str!("../../../examples/authoring/gm_percussion_per_note_release.json");
const GM_PERCUSSION_PER_NOTE_ENVELOPE_EXAMPLE: &str =
    include_str!("../../../examples/authoring/gm_percussion_per_note_envelope.json");
const GM_EP_ENVELOPE_EXAMPLE: &str =
    include_str!("../../../examples/authoring/gm_electric_piano_envelope.json");
const SINE_PITCH_CURVE_EXAMPLE: &str =
    include_str!("../../../examples/authoring/sine_pitch_curve.json");
const OSCILLATOR_PITCH_CURVES_EXAMPLE: &str =
    include_str!("../../../examples/authoring/oscillator_pitch_curves.json");
const HARMONIC_STACK_PITCH_CURVE_EXAMPLE: &str =
    include_str!("../../../examples/authoring/harmonic_stack_pitch_curve.json");
const GM_SYNTH_BASS_PITCH_CURVE_EXAMPLE: &str =
    include_str!("../../../examples/authoring/gm_synth_bass_pitch_curve.json");
const FORMANT_VOWEL_PITCH_CURVES_EXAMPLE: &str =
    include_str!("../../../examples/authoring/formant_vowel_pitch_curves.json");
const FORMANT_SYNTH_NOTE_FORMANT_CURVES_EXAMPLE: &str =
    include_str!("../../../examples/authoring/formant_synth_note_formant_curves.json");
const IPA_DIPHTHONG_FORMANT_CURVES_EXAMPLE: &str =
    include_str!("../../../examples/authoring/ipa_diphthong_formant_curves.json");
const IPA_VOCALISE_FORMANT_ARRANGEMENT: &str =
    include_str!("../../../examples/authoring/ipa_vocalise_formant_arrangement.json");
const PER_NOTE_AMPLITUDE_CURVE_EXAMPLE: &str =
    include_str!("../../../examples/authoring/per_note_amplitude_curve.json");
const PITCH_CURVE_MIXED_FREQUENCY_SOURCES: &str =
    include_str!("fixtures/pitch_curve_mixed_sine_oscillator.json");
const GM_PERCUSSION_ENVELOPE_CACHE_FIXTURE: &str =
    include_str!("fixtures/gm_percussion_envelope_cache_sharing.json");
const MP4B_STEREO_DRUM_FIXTURE: &str =
    include_str!("../../../examples/early_cli/mp4b_stereo_drum_kit.json");
const MP2A_EFFECTS_FIXTURE: &str =
    include_str!("../../../examples/early_cli/mp2a_effects_project.json");
const MP2B_EFFECTS_FIXTURE: &str =
    include_str!("../../../examples/early_cli/mp2b_delay_reverb_project.json");
const STEREO_FDN_REVERB_FIXTURE: &str =
    include_str!("../../../examples/early_cli/stereo_fdn_reverb_project.json");
const STEREO_FDN_EARLY_REFLECTIONS_FIXTURE: &str =
    include_str!("../../../examples/early_cli/stereo_fdn_reverb_early_reflections_project.json");
const MP2C_CHIPTUNE_FIXTURE: &str =
    include_str!("../../../examples/early_cli/mp2c_basic_oscillator_chiptune.json");
const MP2D_ONE_SHOT_FIXTURE: &str =
    include_str!("../../../examples/early_cli/one_shot/functone.json");
const MP2D_GENERATED_CYMBAL: &[u8] =
    include_bytes!("../../../examples/early_cli/one_shot/assets/generated_cymbal.wav");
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

fn replace_first_formant_curve(project: &str, replacement: &str) -> String {
    let key = "\"formant_curve\":";
    let key_start = project.find(key).expect("fixture has a Note Formant Curve");
    let start = project[key_start + key.len()..]
        .find('[')
        .map(|offset| key_start + key.len() + offset)
        .expect("Formant Curve is an array");
    let mut depth = 0_usize;
    let mut in_string = false;
    let mut escaped = false;
    for (offset, byte) in project.as_bytes()[start..].iter().copied().enumerate() {
        if in_string {
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == b'"' {
                in_string = false;
            }
            continue;
        }
        match byte {
            b'"' => in_string = true,
            b'[' => depth += 1,
            b']' => {
                depth -= 1;
                if depth == 0 {
                    let end = start + offset + 1;
                    return format!("{}{}{}", &project[..start], replacement, &project[end..]);
                }
            }
            _ => {}
        }
    }
    panic!("unterminated Formant Curve array");
}

fn json_value<'a>(source: &'a str, key: &str) -> &'a str {
    let marker = format!("\"{key}\":");
    source
        .split_once(&marker)
        .unwrap_or_else(|| panic!("missing {marker} in {source}"))
        .1
        .split([',', '}'])
        .next()
        .unwrap()
}

#[test]
fn node_output_render_matches_graph_output_and_exact_range_is_pcm_slice() {
    let (project, node_wav) = paths();
    let final_wav = node_wav.with_extension("final.wav");
    let range_wav = node_wav.with_extension("range.wav");
    fs::write(&project, FIXTURE).unwrap();

    let node = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args([
            "render",
            project.to_str().unwrap(),
            "--graph",
            "main",
            "--node",
            "tone",
            "--port",
            "audio",
            "-o",
            node_wav.to_str().unwrap(),
            "--stats",
            "--json",
        ])
        .output()
        .unwrap();
    assert!(
        node.status.success(),
        "{}",
        String::from_utf8_lossy(&node.stderr)
    );
    let report = String::from_utf8(node.stdout).unwrap();
    assert!(report.contains("\"kind\":\"node_output\""), "{report}");
    assert!(report.contains("\"node_id\":\"tone\""), "{report}");
    assert!(report.contains("\"operation_id\":\"sine\""), "{report}");
    assert!(report.contains("\"internal_sample_peak\":"), "{report}");
    assert!(report.contains("\"pcm_out_of_range_count\":0"), "{report}");
    assert!(report.contains("\"statistics\":{"), "{report}");

    let final_output = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args([
            "project",
            "render",
            project.to_str().unwrap(),
            "--graph",
            "main",
            "--output",
            "audio",
            "-o",
            final_wav.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        final_output.status.success(),
        "{}",
        String::from_utf8_lossy(&final_output.stderr)
    );
    assert_eq!(fs::read(&node_wav).unwrap(), fs::read(&final_wav).unwrap());

    let range = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args([
            "render",
            project.to_str().unwrap(),
            "--graph",
            "main",
            "--node",
            "tone",
            "--port",
            "audio",
            "--range",
            "480f:960f",
            "-o",
            range_wav.to_str().unwrap(),
            "--json",
        ])
        .output()
        .unwrap();
    assert!(
        range.status.success(),
        "{}",
        String::from_utf8_lossy(&range.stderr)
    );
    let (whole, rate, format) = decode_wav(&fs::read(&node_wav).unwrap()).unwrap();
    let (slice, _, _) = decode_wav(&fs::read(&range_wav).unwrap()).unwrap();
    assert_eq!(slice.frame_count(), 480);
    assert_eq!(
        slice.channel(0).unwrap(),
        &whole.channel(0).unwrap()[480..960]
    );
    assert_eq!(rate, SampleRate::new(48_000).unwrap());
    assert_eq!(format, PcmFormat::Pcm24);

    let sentinel = b"existing output retained";
    fs::write(&range_wav, sentinel).unwrap();
    let rejected = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args([
            "render",
            project.to_str().unwrap(),
            "--graph",
            "main",
            "--node",
            "tone",
            "--port",
            "control",
            "-o",
            range_wav.to_str().unwrap(),
            "--json",
        ])
        .output()
        .unwrap();
    assert!(!rejected.status.success());
    assert!(String::from_utf8_lossy(&rejected.stdout).contains("\"status\":\"failed\""));
    assert_eq!(fs::read(&range_wav).unwrap(), sentinel);

    for path in [project, node_wav, final_wav, range_wav] {
        let _ = fs::remove_file(path);
    }
}

#[test]
fn node_output_render_observes_pre_and_post_gain_roots() {
    let (project, source_wav) = paths();
    let level_wav = source_wav.with_extension("level.wav");
    fs::write(&project, GAIN_FIXTURE).unwrap();

    for (node, output) in [("tone", &source_wav), ("level", &level_wav)] {
        let rendered = Command::new(env!("CARGO_BIN_EXE_functone"))
            .args([
                "render",
                project.to_str().unwrap(),
                "--graph",
                "main",
                "--node",
                node,
                "--port",
                "audio",
                "-o",
                output.to_str().unwrap(),
            ])
            .output()
            .unwrap();
        assert!(
            rendered.status.success(),
            "{}",
            String::from_utf8_lossy(&rendered.stderr)
        );
    }

    let (source, _, _) = decode_wav(&fs::read(&source_wav).unwrap()).unwrap();
    let (level, _, _) = decode_wav(&fs::read(&level_wav).unwrap()).unwrap();
    assert_eq!(source.frame_count(), 48_000);
    assert_eq!(level.frame_count(), source.frame_count());
    let source_peak = source
        .channel(0)
        .unwrap()
        .iter()
        .map(|sample| sample.raw().unsigned_abs())
        .max()
        .unwrap();
    let level_peak = level
        .channel(0)
        .unwrap()
        .iter()
        .map(|sample| sample.raw().unsigned_abs())
        .max()
        .unwrap();
    assert!(level_peak.abs_diff(source_peak / 2) <= 2);
    assert_ne!(source.channel(0).unwrap(), level.channel(0).unwrap());

    for path in [project, source_wav, level_wav] {
        let _ = fs::remove_file(path);
    }
}

#[test]
fn node_output_report_counts_internal_samples_outside_pcm_rails() {
    let (project, output) = paths();
    let over_range = GAIN_FIXTURE.replace("\"value\": 0.5", "\"value\": 1.5");
    assert_ne!(over_range, GAIN_FIXTURE);
    fs::write(&project, over_range).unwrap();
    let rendered = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args([
            "render",
            project.to_str().unwrap(),
            "--graph",
            "main",
            "--node",
            "level",
            "--port",
            "audio",
            "--format",
            "pcm16",
            "-o",
            output.to_str().unwrap(),
            "--json",
        ])
        .output()
        .unwrap();
    assert!(
        rendered.status.success(),
        "{}",
        String::from_utf8_lossy(&rendered.stderr)
    );
    let report = String::from_utf8(rendered.stdout).unwrap();
    assert!(report.contains("\"internal_sample_peak\":1."), "{report}");
    let count = report
        .split("\"pcm_out_of_range_count\":")
        .nth(1)
        .unwrap()
        .split(',')
        .next()
        .unwrap()
        .parse::<u64>()
        .unwrap();
    assert!(count > 0, "{report}");
    let (audio, _, format) = decode_wav(&fs::read(&output).unwrap()).unwrap();
    assert_eq!(format, PcmFormat::Pcm16);
    assert!(
        audio
            .channel(0)
            .unwrap()
            .iter()
            .any(|sample| sample.raw() == i16::MAX as i32 * (1 << 13))
    );
    for path in [project, output] {
        let _ = fs::remove_file(path);
    }
}

#[test]
fn node_output_render_supports_sequence_renderer_and_effect_nodes() {
    let (project, renderer_wav) = paths();
    let effect_wav = renderer_wav.with_extension("effect.wav");
    fs::write(&project, MP2A_EFFECTS_FIXTURE).unwrap();

    for (node, output) in [("drums", &renderer_wav), ("eq", &effect_wav)] {
        let rendered = Command::new(env!("CARGO_BIN_EXE_functone"))
            .args([
                "render",
                project.to_str().unwrap(),
                "--graph",
                "main",
                "--node",
                node,
                "--port",
                "audio",
                "-o",
                output.to_str().unwrap(),
                "--json",
            ])
            .output()
            .unwrap();
        assert!(
            rendered.status.success(),
            "{}",
            String::from_utf8_lossy(&rendered.stderr)
        );
        let report = String::from_utf8(rendered.stdout).unwrap();
        assert!(report.contains("\"status\":\"success\""), "{report}");
        assert!(report.contains("\"channels\":1"), "{report}");
        assert!(report.contains("\"native_frames\":96000"), "{report}");
        if node == "drums" {
            assert!(report.contains("\"node_kind\":\"sequence_renderer\""));
        } else {
            assert!(report.contains("\"operation_id\":\"biquad\""));
        }
    }

    let (renderer, _, _) = decode_wav(&fs::read(&renderer_wav).unwrap()).unwrap();
    let (effect, _, _) = decode_wav(&fs::read(&effect_wav).unwrap()).unwrap();
    assert_eq!(renderer.channel_count(), 1);
    assert_eq!(effect.channel_count(), 1);
    assert_eq!(renderer.frame_count(), 96_000);
    assert_eq!(effect.frame_count(), 96_000);

    for path in [project, renderer_wav, effect_wav] {
        let _ = fs::remove_file(path);
    }
}

#[test]
fn node_output_render_preserves_external_sidechain_dependency() {
    let (project, node_wav) = paths();
    let graph_wav = node_wav.with_extension("graph.wav");
    let fixture = MP2A_EFFECTS_FIXTURE
        .replace(
            "\"ratio\": {",
            "\"external_sidechain\": {\"kind\": \"literal\", \"value\": true},\n            \"ratio\": {",
        )
        .replace(
            "\"node\": \"eq\",\n              \"port\": \"audio\"\n            },",
            "\"node\": \"eq\",\n              \"port\": \"audio\"\n            },\n            \"sidechain\": {\n              \"kind\": \"node_output\",\n              \"node\": \"drums\",\n              \"port\": \"audio\"\n            },",
        )
        .replace(
            "\"node\": \"limit\",\n            \"port\": \"audio\"",
            "\"node\": \"compress\",\n            \"port\": \"audio\"",
        );
    assert!(fixture.contains("\"external_sidechain\": {\"kind\": \"literal\", \"value\": true}"));
    assert!(fixture.contains("\"sidechain\": {"));
    fs::write(&project, fixture).unwrap();

    let node_render = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args([
            "render",
            project.to_str().unwrap(),
            "--graph",
            "main",
            "--node",
            "compress",
            "--port",
            "audio",
            "-o",
            node_wav.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        node_render.status.success(),
        "{}",
        String::from_utf8_lossy(&node_render.stderr)
    );
    let graph_render = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args([
            "project",
            "render",
            project.to_str().unwrap(),
            "--graph",
            "main",
            "--output",
            "audio",
            "-o",
            graph_wav.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        graph_render.status.success(),
        "{}",
        String::from_utf8_lossy(&graph_render.stderr)
    );
    assert_eq!(fs::read(&node_wav).unwrap(), fs::read(&graph_wav).unwrap());

    for path in [project, node_wav, graph_wav] {
        let _ = fs::remove_file(path);
    }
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

fn sample_fixture_paths() -> (PathBuf, PathBuf, PathBuf) {
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let root = std::env::temp_dir().join(format!("functone-mp2d-{}-{id}", std::process::id()));
    fs::create_dir_all(root.join("assets")).unwrap();
    let project = root.join("song.json");
    let output = root.join("render.wav");
    fs::write(
        root.join("assets/generated_cymbal.wav"),
        MP2D_GENERATED_CYMBAL,
    )
    .unwrap();
    (root, project, output)
}

#[test]
fn one_shot_wav_assets_are_project_relative_repeatable_and_hash_checked() {
    let (root, project, output) = sample_fixture_paths();
    fs::write(&project, MP2D_ONE_SHOT_FIXTURE).unwrap();
    let validation = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args(["project", "validate", project.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        validation.status.success(),
        "{}",
        String::from_utf8_lossy(&validation.stderr)
    );
    assert!(String::from_utf8_lossy(&validation.stdout).contains("No audio was rendered"));
    let first = run(&project, &output);
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    let first_wav = fs::read(&output).unwrap();
    let info = inspect_wav(&first_wav).unwrap();
    assert_eq!(info.sample_rate.get(), 48_000);
    assert_eq!(info.channels, 1);
    assert_eq!(info.frames, 192_000);
    let (audio, _, format) = decode_wav(&first_wav).unwrap();
    assert_eq!(format, PcmFormat::Pcm24);
    let channel = audio.channel(0).unwrap();
    assert!(
        channel[12_000..21_600]
            .iter()
            .any(|sample| *sample != Sample::SILENCE)
    );
    assert!(
        channel[108_000..117_600]
            .iter()
            .any(|sample| *sample != Sample::SILENCE)
    );
    assert!(
        channel[21_600..24_000]
            .iter()
            .all(|sample| *sample == Sample::SILENCE)
    );
    let second = run(&project, &output);
    assert!(
        second.status.success(),
        "{}",
        String::from_utf8_lossy(&second.stderr)
    );
    assert_eq!(fs::read(&output).unwrap(), first_wav);

    let mismatch = MP2D_ONE_SHOT_FIXTURE.replace(
        "caa8c94b81eeff65d25f04ce8cc08f6fa75ee4b8af903805baf9f820b16552cf",
        "0000000000000000000000000000000000000000000000000000000000000000",
    );
    fs::write(&project, mismatch).unwrap();
    let sentinel = b"keep existing output";
    fs::write(&output, sentinel).unwrap();
    let failed = run(&project, &output);
    assert!(!failed.status.success());
    assert!(String::from_utf8_lossy(&failed.stderr).contains("SHA-256"));
    assert_eq!(fs::read(&output).unwrap(), sentinel);

    fs::write(&project, MP2D_ONE_SHOT_FIXTURE).unwrap();
    fs::remove_file(root.join("assets/generated_cymbal.wav")).unwrap();
    fs::write(&output, sentinel).unwrap();
    let missing = run(&project, &output);
    assert!(!missing.status.success());
    assert!(String::from_utf8_lossy(&missing.stderr).contains("cannot resolve Asset"));
    assert_eq!(fs::read(&output).unwrap(), sentinel);

    let without_hash = MP2D_ONE_SHOT_FIXTURE.replace(
        ",\n      \"file_hash\": \"sha256:caa8c94b81eeff65d25f04ce8cc08f6fa75ee4b8af903805baf9f820b16552cf\"",
        "",
    );
    fs::write(&project, &without_hash).unwrap();
    fs::write(root.join("assets/generated_cymbal.wav"), b"not a WAV").unwrap();
    fs::write(&output, sentinel).unwrap();
    let malformed = run(&project, &output);
    assert!(!malformed.status.success());
    assert!(String::from_utf8_lossy(&malformed.stderr).contains("supported PCM16/PCM24 WAV"));
    assert_eq!(fs::read(&output).unwrap(), sentinel);

    fs::write(
        root.join("assets/generated_cymbal.wav"),
        MP2D_GENERATED_CYMBAL,
    )
    .unwrap();
    fs::write(&project, &without_hash).unwrap();
    let no_hash = run(&project, &output);
    assert!(
        no_hash.status.success(),
        "{}",
        String::from_utf8_lossy(&no_hash.stderr)
    );
    assert_eq!(
        inspect_wav(&fs::read(&output).unwrap()).unwrap().frames,
        192_000
    );

    let wrong_rate =
        MP2D_ONE_SHOT_FIXTURE.replacen("\"sample_rate\": 48000", "\"sample_rate\": 44100", 1);
    fs::write(&project, wrong_rate).unwrap();
    fs::write(&output, sentinel).unwrap();
    let mismatched_rate = run(&project, &output);
    assert!(!mismatched_rate.status.success());
    assert!(
        String::from_utf8_lossy(&mismatched_rate.stderr)
            .contains("does not match Project sample rate")
    );
    assert_eq!(fs::read(&output).unwrap(), sentinel);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn swing_and_amplitude_ramp_transform_repeated_sample_placements() {
    let (root, project, output) = sample_fixture_paths();
    // Keep the sample renderer as the output so each sample's peak can be
    // measured independently of the GM drum renderer in the example.
    let sample_only = MP2D_ONE_SHOT_FIXTURE.replace(
        "\"node\": \"drum_and_sample_mix\"",
        "\"node\": \"cymbal_samples\"",
    );
    let straight = sample_only.replace(
        "\"repeat\": 2 }",
        "\"repeat\": 2, \"swing\": { \"subdivision\": \"eighth\", \"ratio\": \"1/2\" } }",
    );
    fs::write(&project, &sample_only).unwrap();
    let baseline = run(&project, &output);
    assert!(
        baseline.status.success(),
        "{}",
        String::from_utf8_lossy(&baseline.stderr)
    );
    let baseline_wav = fs::read(&output).unwrap();
    assert_eq!(inspect_wav(&baseline_wav).unwrap().frames, 192_000);

    fs::write(&project, straight).unwrap();
    let straight_render = run(&project, &output);
    assert!(
        straight_render.status.success(),
        "{}",
        String::from_utf8_lossy(&straight_render.stderr)
    );
    assert_eq!(fs::read(&output).unwrap(), baseline_wav);

    let swung = sample_only.replace(
        "\"repeat\": 2 }",
        "\"repeat\": 2, \"swing\": { \"subdivision\": \"eighth\", \"ratio\": \"2/3\" } }",
    );
    fs::write(&project, &swung).unwrap();
    let validation = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args(["project", "validate", project.to_str().unwrap(), "--json"])
        .output()
        .unwrap();
    assert!(
        validation.status.success(),
        "{}",
        String::from_utf8_lossy(&validation.stderr)
    );
    assert!(String::from_utf8_lossy(&validation.stdout).contains("\"output_frames\":192000"));
    let rendered = run(&project, &output);
    assert!(
        rendered.status.success(),
        "{}",
        String::from_utf8_lossy(&rendered.stderr)
    );
    let (swung_audio, _, _) = decode_wav(&fs::read(&output).unwrap()).unwrap();
    let channel = swung_audio.channel(0).unwrap();
    for start in [16_000, 64_000, 112_000, 160_000] {
        assert!(
            channel[start..start + 4_000]
                .iter()
                .any(|sample| *sample != Sample::SILENCE)
        );
    }
    for start in [12_000, 60_000, 108_000, 156_000] {
        assert!(
            channel[start..start + 4_000]
                .iter()
                .all(|sample| *sample == Sample::SILENCE)
        );
    }
    let tempo_swung = swung
        .replace(
            "\"length\": \"8/1\", \"notes\": [], \"instances\": [",
            "\"length\": \"16/1\", \"notes\": [], \"instances\": [",
        )
        .replace("\"repeat\": 2, \"swing\"", "\"repeat\": 4, \"swing\"")
        .replace(
            r#""base_bpm": "120/1", "changes": []"#,
            r#""base_bpm": "120/1", "changes": [
          { "at": "4/1", "bpm": "144/1" },
          { "at": "8/1", "bpm": "96/1" },
          { "at": "12/1", "bpm": "80/1" },
          { "at": "14/1", "bpm": "60/1" }
        ]"#,
        );
    fs::write(&project, &tempo_swung).unwrap();
    let rendered_tempo_swing = run(&project, &output);
    assert!(
        rendered_tempo_swing.status.success(),
        "{}",
        String::from_utf8_lossy(&rendered_tempo_swing.stderr)
    );
    let (tempo_swung_audio, _, _) = decode_wav(&fs::read(&output).unwrap()).unwrap();
    assert_eq!(tempo_swung_audio.frame_count(), 464_000);
    let tempo_swung_channel = tempo_swung_audio.channel(0).unwrap();
    for start in [
        16_000, 64_000, 109_333, 149_333, 196_000, 256_000, 320_000, 400_000,
    ] {
        assert!(
            tempo_swung_channel[start..start + 9_600]
                .iter()
                .any(|sample| *sample != Sample::SILENCE),
            "expected swung Sample at frame {start}"
        );
    }
    let note_at_sample_beat = tempo_swung
        .replace(
            "\"id\": \"hat\", \"start\": \"1/1\"",
            "\"id\": \"hat\", \"start\": \"1/2\"",
        )
        .replace("\"node\": \"cymbal_samples\"", "\"node\": \"gm_drums\"");
    fs::write(&project, note_at_sample_beat).unwrap();
    let note_render = run(&project, &output);
    assert!(
        note_render.status.success(),
        "{}",
        String::from_utf8_lossy(&note_render.stderr)
    );
    let (note_audio, _, _) = decode_wav(&fs::read(&output).unwrap()).unwrap();
    assert!(
        note_audio.channel(0).unwrap()[16_000..16_100]
            .iter()
            .any(|sample| *sample != Sample::SILENCE)
    );
    let straight_with_tempo = tempo_swung.replace(
        ", \"swing\": { \"subdivision\": \"eighth\", \"ratio\": \"2/3\" }",
        "",
    );
    fs::write(&project, &straight_with_tempo).unwrap();
    let straight_tempo_render = run(&project, &output);
    assert!(
        straight_tempo_render.status.success(),
        "{}",
        String::from_utf8_lossy(&straight_tempo_render.stderr)
    );
    let (straight_tempo_audio, _, _) = decode_wav(&fs::read(&output).unwrap()).unwrap();
    let tempo_ramped = tempo_swung.replace(
        "\"ratio\": \"2/3\" } }",
        "\"ratio\": \"2/3\" }, \"amplitude_ramp\": { \"start\": 0.35, \"end\": 0.9 } }",
    );
    fs::write(&project, &tempo_ramped).unwrap();
    let tempo_ramped_render = run(&project, &output);
    assert!(
        tempo_ramped_render.status.success(),
        "{}",
        String::from_utf8_lossy(&tempo_ramped_render.stderr)
    );
    let (tempo_ramped_audio, _, _) = decode_wav(&fs::read(&output).unwrap()).unwrap();
    for (start, base_start, expected) in [
        (16_000, 12_000, 0.372_916_666_666_666_7),
        (64_000, 60_000, 0.441_666_666_666_666_65),
        (109_333, 106_000, 0.510_416_666_666_666_6),
        (149_333, 146_000, 0.579_166_666_666_666_7),
        (196_000, 191_000, 0.647_916_666_666_666_7),
        (256_000, 251_000, 0.716_666_666_666_666_7),
        (320_000, 314_000, 0.785_416_666_666_666_7),
        (400_000, 392_000, 0.854_166_666_666_666_6),
    ] {
        let peak = |audio: &functone_core::AudioBuffer, onset| {
            audio.channel(0).unwrap()[onset..onset + 9_600]
                .iter()
                .map(|sample| sample.to_f64().abs())
                .fold(0.0_f64, f64::max)
        };
        let ratio = peak(&tempo_ramped_audio, start) / peak(&straight_tempo_audio, base_start);
        assert!(
            (ratio - expected).abs() < 0.000_01,
            "expected swung ramp {expected} at frame {start}, got {ratio}"
        );
    }

    let ramped = sample_only.replace(
        "\"repeat\": 2 }",
        "\"repeat\": 2, \"amplitude_ramp\": { \"start\": 0.3, \"end\": 1.0 } }",
    );
    fs::write(&project, &sample_only).unwrap();
    let base_render = run(&project, &output);
    assert!(
        base_render.status.success(),
        "{}",
        String::from_utf8_lossy(&base_render.stderr)
    );
    let (base_audio, _, _) = decode_wav(&fs::read(&output).unwrap()).unwrap();
    fs::write(&project, &ramped).unwrap();
    let ramp_render = run(&project, &output);
    assert!(
        ramp_render.status.success(),
        "{}",
        String::from_utf8_lossy(&ramp_render.stderr)
    );
    let (ramp_audio, _, _) = decode_wav(&fs::read(&output).unwrap()).unwrap();
    for (start, expected) in [
        (12_000, 0.34375),
        (60_000, 0.51875),
        (108_000, 0.69375),
        (156_000, 0.86875),
    ] {
        let peak = |audio: &functone_core::AudioBuffer| {
            audio.channel(0).unwrap()[start..start + 9_600]
                .iter()
                .map(|sample| sample.to_f64().abs())
                .fold(0.0_f64, f64::max)
        };
        let ratio = peak(&ramp_audio) / peak(&base_audio);
        assert!(
            (ratio - expected).abs() < 0.000_01,
            "expected {expected}, got {ratio}"
        );
    }
    let repeated = run(&project, &output);
    assert!(
        repeated.status.success(),
        "{}",
        String::from_utf8_lossy(&repeated.stderr)
    );
    let repeated_wav = fs::read(&output).unwrap();
    fs::write(&project, &ramped).unwrap();
    let again = run(&project, &output);
    assert!(
        again.status.success(),
        "{}",
        String::from_utf8_lossy(&again.stderr)
    );
    assert_eq!(fs::read(&output).unwrap(), repeated_wav);
    for invalid in [
        sample_only.replace(
            "\"repeat\": 2 }",
            "\"repeat\": 2, \"swing\": { \"subdivision\": \"eighth\", \"ratio\": \"1/3\" } }",
        ),
        sample_only.replace(
            "\"repeat\": 2 }",
            "\"repeat\": 2, \"swing\": { \"subdivision\": \"sextuplet\", \"ratio\": \"2/3\" } }",
        ),
        sample_only.replace(
            "\"repeat\": 2 }",
            "\"repeat\": 2, \"swing\": { \"subdivision\": \"eighth\", \"ratio\": 0.666 } }",
        ),
        sample_only.replace(
            "\"repeat\": 2 }",
            "\"repeat\": 2, \"amplitude_ramp\": { \"start\": 1e999, \"end\": 1.0 } }",
        ),
        sample_only.replace(
            "\"repeat\": 2 }",
            "\"repeat\": 2, \"amplitude_ramp\": { \"start\": \"0.3\", \"end\": 1.0 } }",
        ),
        sample_only
            .replace(
                "\"repeat\": 2 }",
                "\"repeat\": 2, \"amplitude_ramp\": { \"start\": 1e308, \"end\": 1e308 } }",
            )
            .replace(
                "\"repeat\": 2, \"amplitude_ramp\"",
                "\"repeat\": 2, \"amplitude_scale\": 2.0, \"amplitude_ramp\"",
            ),
    ] {
        fs::write(&project, invalid).unwrap();
        let sentinel = b"preserve output on MP3b errors";
        fs::write(&output, sentinel).unwrap();
        let failed = run(&project, &output);
        assert!(!failed.status.success());
        assert_eq!(fs::read(&output).unwrap(), sentinel);
    }
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn one_shot_sample_renderer_preserves_stereo_and_full_asset_extent() {
    use sha2::{Digest, Sha256};

    let (root, project, output) = sample_fixture_paths();
    let rate = SampleRate::new(48_000).unwrap();
    let left = (0..128)
        .map(|index| Sample::from_f64((index as f64 / 128.0) * 0.3).unwrap())
        .collect::<Vec<_>>();
    let right = left
        .iter()
        .map(|sample| Sample::from_raw(-sample.raw()))
        .collect();
    let stereo = functone_core::AudioBuffer::from_channels(vec![left, right]).unwrap();
    let sample_wav = encode_wav(&stereo, rate, PcmFormat::Pcm24).unwrap();
    let hash = Sha256::digest(&sample_wav);
    let mut hash_text = String::with_capacity(64);
    for byte in hash {
        use std::fmt::Write as _;
        write!(&mut hash_text, "{byte:02x}").unwrap();
    }
    fs::write(root.join("assets/generated_cymbal.wav"), sample_wav).unwrap();
    let project_text = format!(
        r#"{{
  "format_version": 1,
  "settings": {{ "sample_rate": 48000 }},
  "assets": {{ "stereo": {{ "kind": "audio", "path": "assets/generated_cymbal.wav", "format": "wav", "file_hash": "sha256:{hash_text}" }} }},
  "tunings": {{ "twelve_tet": {{ "kind": "equal_divisions", "reference_hz": 440.0, "reference_degree": "69", "period_ratio": {{ "kind": "rational", "value": "2/1" }}, "divisions": 12 }} }},
  "tempo_maps": {{ "tempo": {{ "base_bpm": "137/1", "changes": [] }} }},
  "sequences": {{ "hits": {{ "length": "1/1", "notes": [], "samples": [{{ "asset": "stereo", "start": "1/3" }}], "instances": [] }} }},
  "graphs": {{ "main": {{ "nodes": {{ "sample": {{ "kind": "sample_renderer", "sequence": "hits" }} }}, "outputs": {{ "audio": {{ "type": {{ "kind": "audio" }}, "source": {{ "kind": "node_output", "node": "sample", "port": "audio" }} }} }} }} }}
}}"#
    );
    fs::write(&project, project_text).unwrap();
    let result = run(&project, &output);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let wav = fs::read(&output).unwrap();
    let info = inspect_wav(&wav).unwrap();
    assert_eq!(info.channels, 2);
    assert_eq!(info.frames, 21_022);
    let (audio, _, format) = decode_wav(&wav).unwrap();
    assert_eq!(format, PcmFormat::Pcm24);
    assert!(
        audio.channel(0).unwrap()[7_007..7_135]
            .iter()
            .any(|sample| *sample != Sample::SILENCE)
    );
    assert!(
        audio.channel(1).unwrap()[7_007..7_135]
            .iter()
            .any(|sample| *sample != Sample::SILENCE)
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn tempo_changes_drive_note_and_sample_timing_with_one_absolute_map() {
    let (root, project, output) = sample_fixture_paths();
    let fixture = MP2D_ONE_SHOT_FIXTURE.replace(
        r#""base_bpm": "120/1", "changes": []"#,
        r#""base_bpm": "120/1", "changes": [
          { "at": "2/1", "bpm": "60/1" },
          { "at": "4/1", "bpm": "180/1" }
        ]"#,
    );
    fs::write(&project, fixture).unwrap();
    let validation = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args(["project", "validate", project.to_str().unwrap(), "--json"])
        .output()
        .unwrap();
    assert!(
        validation.status.success(),
        "{}",
        String::from_utf8_lossy(&validation.stderr)
    );
    let plan = String::from_utf8_lossy(&validation.stdout);
    assert!(plan.contains("\"output_frames\":208000"), "{plan}");
    assert!(plan.contains("\"expanded_sample_placements\":4"), "{plan}");

    let rendered = run(&project, &output);
    assert!(
        rendered.status.success(),
        "{}",
        String::from_utf8_lossy(&rendered.stderr)
    );
    let wav = fs::read(&output).unwrap();
    let info = inspect_wav(&wav).unwrap();
    assert_eq!(info.frames, 208_000);
    assert_eq!(info.channels, 1);
    let (audio, _, _) = decode_wav(&wav).unwrap();
    let mono = audio.channel(0).unwrap();
    // The first two sample placements are at 1/2 (12,000 frames) and
    // 5/2 (72,000 frames). The latter crosses the 2-beat change at 60 BPM.
    for start in [12_000, 72_000, 152_000, 184_000] {
        assert!(
            mono[start..start + 9_600]
                .iter()
                .any(|sample| *sample != Sample::SILENCE),
            "no Sample audio found at expected frame {start}"
        );
    }
    let rerendered = run(&project, &output);
    assert!(rerendered.status.success());
    assert_eq!(fs::read(&output).unwrap(), wav);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn rational_tempo_changes_map_a_crossing_note_by_absolute_endpoints() {
    let mut fixture = ADDITIVE_VOICE_FIXTURE
        .replace("\"length\": \"4/1\"", "\"length\": \"3/2\"")
        .replace(
            "\"changes\": []",
            "\"changes\": [{\"at\":\"3/2\",\"bpm\":\"90/1\"},{\"at\":\"7/3\",\"bpm\":\"180/1\"}]",
        );
    let notes_start = fixture.find("\"notes\": [").unwrap() + "\"notes\": [".len();
    let notes_end = fixture[notes_start..].find("\n      ]").unwrap() + notes_start;
    fixture.replace_range(
        notes_start..notes_end,
        r#"
        { "id": "crossing", "start": "3/2", "duration": "1/1", "gate": "1/1", "pitch": { "kind": "degree", "value": "60" }, "amplitude": 0.18 }"#,
    );
    let wav = render_contents(&fixture);
    let info = inspect_wav(&wav).unwrap();
    // Gate endpoint maps to frame 65,333; the fixture's 2,400-frame Release
    // and explicit zero endpoint extend the rendered part to frame 67,734.
    assert_eq!(info.frames, 67_734);
    let (audio, _, _) = decode_wav(&wav).unwrap();
    let samples = audio.channel(0).unwrap();
    assert!(
        samples[..36_000]
            .iter()
            .all(|sample| *sample == Sample::SILENCE)
    );
    assert!(
        samples[36_000..]
            .iter()
            .any(|sample| *sample != Sample::SILENCE)
    );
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
fn mp2a_biquad_compressor_limiter_project_is_repeatable_and_preserves_extent() {
    let first = render_contents(MP2A_EFFECTS_FIXTURE);
    let second = render_contents(MP2A_EFFECTS_FIXTURE);
    assert_eq!(first, second);
    let info = inspect_wav(&first).unwrap();
    assert_eq!(info.sample_rate, SampleRate::new(48_000).unwrap());
    assert_eq!(info.channels, 1);
    assert_eq!(info.frames, 96_000);
    assert_eq!(info.format, PcmFormat::Pcm24);
    let (audio, _, _) = decode_wav(&first).unwrap();
    let peak = audio
        .channel(0)
        .unwrap()
        .iter()
        .map(|sample| sample.to_f64().abs())
        .fold(0.0, f64::max);
    assert!(
        peak > 0.8 && peak <= 1.0,
        "effect-chain sample peak was {peak}"
    );

    let invalid = MP2A_EFFECTS_FIXTURE.replace("6000.0", "24000.0");
    let (result, retained) = run_invalid(&invalid);
    assert!(!result.status.success());
    assert_eq!(retained, b"existing-output-must-survive");
}

#[test]
fn mp2a_filter_kinds_and_control_parameters_are_project_selectable() {
    let baseline = render_contents(MP2A_EFFECTS_FIXTURE);
    for kind in [
        "low_pass",
        "high_pass",
        "band_pass",
        "notch",
        "peaking",
        "low_shelf",
        "high_shelf",
        "all_pass",
    ] {
        let project = MP2A_EFFECTS_FIXTURE.replace("low_pass", kind);
        assert_eq!(
            inspect_wav(&render_contents(&project)).unwrap().frames,
            96_000,
            "{kind}"
        );
    }
    let low_cutoff = MP2A_EFFECTS_FIXTURE.replace("6000.0", "600.0");
    assert_ne!(
        baseline,
        render_contents(&low_cutoff),
        "Biquad frequency Control must affect audio"
    );
    let heavier_compression = MP2A_EFFECTS_FIXTURE.replace("-12.0", "-50.0");
    assert_ne!(
        baseline,
        render_contents(&heavier_compression),
        "Compressor threshold Control must affect audio"
    );
    let soft_knee = MP2A_EFFECTS_FIXTURE.replace(
        "\"kind\": \"hard\"",
        "\"kind\": \"soft\", \"width_db\": 6.0",
    );
    assert_eq!(
        inspect_wav(&render_contents(&soft_knee)).unwrap().frames,
        96_000
    );
    let invalid_knee = MP2A_EFFECTS_FIXTURE.replace(
        "\"kind\": \"hard\"",
        "\"kind\": \"soft\", \"width_db\": 0.0",
    );
    assert!(!run_invalid(&invalid_knee).0.status.success());
    let lower_ceiling = MP2A_EFFECTS_FIXTURE.replace("-1.0", "-6.0");
    assert_ne!(
        baseline,
        render_contents(&lower_ceiling),
        "Limiter ceiling must affect audio"
    );

    let sidechain = MP2A_EFFECTS_FIXTURE
        .replacen("\"release\": {\n              \"kind\": \"literal\",\n              \"value\": \"4800\"\n            },", "\"release\": {\n              \"kind\": \"literal\",\n              \"value\": \"4800\"\n            },\n            \"external_sidechain\": { \"kind\": \"literal\", \"value\": true },", 1)
        .replacen("\"threshold_dbfs\": {", "\"sidechain\": { \"kind\": \"node_output\", \"node\": \"drums\", \"port\": \"audio\" },\n            \"threshold_dbfs\": {", 1);
    assert_eq!(
        inspect_wav(&render_contents(&sidechain)).unwrap().frames,
        96_000
    );
}

#[test]
fn mp2a_effects_preserve_stereo_channels_and_reject_invalid_control_ports() {
    let stereo = MP2A_EFFECTS_FIXTURE
        .replace(
            "        \"eq\": {",
            "        \"stereo\": {\n          \"kind\": \"primitive\", \"op\": \"mix_matrix\",\n          \"parameters\": { \"matrix\": { \"kind\": \"literal\", \"value\": [[1.0], [0.5]] } },\n          \"inputs\": { \"audio\": [{ \"kind\": \"node_output\", \"node\": \"drums\", \"port\": \"audio\" }] }\n        },\n        \"eq\": {",
        )
        .replacen("\"node\": \"drums\",\n              \"port\": \"audio\"", "\"node\": \"stereo\",\n              \"port\": \"audio\"", 1);
    let stereo_wav = render_contents(&stereo);
    let stereo_info = inspect_wav(&stereo_wav).unwrap();
    assert_eq!(stereo_info.channels, 2);
    assert_eq!(stereo_info.frames, 96_000);

    let wrong_control =
        MP2A_EFFECTS_FIXTURE.replacen("\"kind\": \"constant\"", "\"kind\": \"node_output\"", 1);
    let (result, retained) = run_invalid(&wrong_control);
    assert!(!result.status.success());
    assert_eq!(retained, b"existing-output-must-survive");

    let sidechain_without_enable = MP2A_EFFECTS_FIXTURE.replacen(
        "\"threshold_dbfs\": {",
        "\"sidechain\": { \"kind\": \"node_output\", \"node\": \"drums\", \"port\": \"audio\" },\n            \"threshold_dbfs\": {",
        1,
    );
    let (result, retained) = run_invalid(&sidechain_without_enable);
    assert!(!result.status.success());
    assert_eq!(retained, b"existing-output-must-survive");
}

#[test]
fn mp2b_delay_reverb_and_fdn_preserve_extent_and_render_explicit_tail() {
    let first = render_contents(MP2B_EFFECTS_FIXTURE);
    let second = render_contents(MP2B_EFFECTS_FIXTURE);
    assert_eq!(first, second);
    let info = inspect_wav(&first).unwrap();
    assert_eq!(info.sample_rate, SampleRate::new(48_000).unwrap());
    assert_eq!(info.channels, 1);
    assert_eq!(info.frames, 288_000);
    assert_eq!(info.format, PcmFormat::Pcm24);
    let (audio, _, _) = decode_wav(&first).unwrap();
    assert!(
        audio.channel(0).unwrap()[96_000..]
            .iter()
            .any(|sample| *sample != Sample::SILENCE)
    );

    let no_tail = MP2B_EFFECTS_FIXTURE.replace("\"value\": \"192000\"", "\"value\": \"0\"");
    let no_tail_wav = render_contents(&no_tail);
    assert_eq!(inspect_wav(&no_tail_wav).unwrap().frames, 96_000);
    assert_ne!(first, no_tail_wav);

    let wetter_delay = MP2B_EFFECTS_FIXTURE.replacen("\"value\": 0.25", "\"value\": 0.75", 1);
    assert_ne!(first, render_contents(&wetter_delay));
    let longer_hall = MP2B_EFFECTS_FIXTURE.replacen("\"value\": 1.2", "\"value\": 2.4", 1);
    assert_ne!(first, render_contents(&longer_hall));
}

#[test]
fn mp2b_rejects_bad_parameters_overflow_and_resource_excess_without_output_damage() {
    for (index, invalid) in [
        MP2B_EFFECTS_FIXTURE.replace(
            "\"room_size\": {\n              \"kind\": \"literal\",\n              \"value\": 0.35",
            "\"room_size\": {\n              \"kind\": \"literal\",\n              \"value\": 1.1",
        ),
        MP2B_EFFECTS_FIXTURE.replace(
            "\"feedback\": {\n              \"kind\": \"literal\",\n              \"value\": 0.35",
            "\"feedback\": {\n              \"kind\": \"literal\",\n              \"value\": 1.1",
        ),
        MP2B_EFFECTS_FIXTURE.replace(
            "\"delay_seconds\": {\n              \"kind\": \"literal\",\n              \"value\": 0.25",
            "\"delay_seconds\": {\n              \"kind\": \"literal\",\n              \"value\": \"0.25\"",
        ),
        MP2B_EFFECTS_FIXTURE.replace(
            "\"value\": \"192000\"",
            "\"value\": \"18446744073709551615\"",
        ),
        MP2B_EFFECTS_FIXTURE.replace("\"value\": \"192000\"", "\"value\": \"8000000\""),
    ]
    .into_iter()
    .enumerate()
    {
        let (result, retained) = run_invalid(&invalid);
        assert!(
            !result.status.success(),
            "invalid case {index} unexpectedly succeeded"
        );
        assert_eq!(retained, b"existing-output-must-survive");
    }
}

fn oscillator_project(waveform: &str, duty: Option<f64>) -> String {
    let mut project = FIXTURE
        .replacen("\"op\": \"sine\"", "\"op\": \"oscillator\"", 1)
        .replacen(
            "\"parameters\": {\n            \"frequency_hz\"",
            &format!(
                "\"parameters\": {{\n            \"waveform\": {{ \"kind\": \"literal\", \"value\": \"{waveform}\" }},\n            \"frequency_hz\""
            ),
            1,
        );
    if let Some(duty) = duty {
        project = project.replacen(
            "\"frequency_hz\": {",
            &format!(
                "\"duty_cycle\": {{ \"kind\": \"literal\", \"value\": {duty} }},\n            \"frequency_hz\": {{"
            ),
            1,
        );
    }
    project
}

#[test]
fn mp2c_waveform_operations_and_seeded_noise_render_through_the_project_reader() {
    let mut outputs = Vec::new();
    for waveform in ["triangle", "square", "sawtooth", "pulse"] {
        let project = oscillator_project(waveform, (waveform == "pulse").then_some(0.25));
        let first = render_contents(&project);
        assert_eq!(first, render_contents(&project));
        let info = inspect_wav(&first).unwrap();
        assert_eq!(info.sample_rate, SampleRate::new(48_000).unwrap());
        assert_eq!(info.channels, 1);
        assert_eq!(info.frames, 48_000);
        assert_eq!(info.format, PcmFormat::Pcm24);
        outputs.push(first);
    }
    assert!(outputs.windows(2).all(|pair| pair[0] != pair[1]));

    let square = oscillator_project("square", None);
    let half_pulse = oscillator_project("pulse", Some(0.5));
    assert_eq!(render_contents(&square), render_contents(&half_pulse));
    let quarter_pulse = oscillator_project("pulse", Some(0.25));
    let three_quarter_pulse = oscillator_project("pulse", Some(0.75));
    assert_ne!(
        render_contents(&quarter_pulse),
        render_contents(&three_quarter_pulse)
    );

    let noise = r#"{"format_version":1,"settings":{"sample_rate":48000},"graphs":{"main":{"parameters":{},"inputs":{},"nodes":{"noise":{"kind":"primitive","op":"noise","parameters":{"seed":{"kind":"literal","value":"42"},"frames":{"kind":"literal","value":"48000"}},"inputs":{}}},"outputs":{"audio":{"type":{"kind":"audio"},"source":{"kind":"node_output","node":"noise","port":"audio"}}}}}}"#;
    assert_eq!(render_contents(noise), render_contents(noise));
    assert_ne!(
        render_contents(noise),
        render_contents(&noise.replace("\"value\":\"42\"", "\"value\":\"43\""))
    );
}

#[test]
fn mp2c_chiptune_voice_binding_repeat_and_invalid_values_are_preflighted() {
    let first = render_contents(MP2C_CHIPTUNE_FIXTURE);
    assert_eq!(first, render_contents(MP2C_CHIPTUNE_FIXTURE));
    let info = inspect_wav(&first).unwrap();
    assert_eq!(info.sample_rate, SampleRate::new(48_000).unwrap());
    assert_eq!(info.channels, 1);
    assert_eq!(info.frames, 96_000);
    assert_eq!(info.format, PcmFormat::Pcm24);
    let (audio, _, _) = decode_wav(&first).unwrap();
    assert!(
        audio
            .channel(0)
            .unwrap()
            .iter()
            .any(|sample| *sample != Sample::SILENCE)
    );

    let invalids = [
        oscillator_project("square", Some(0.25)),
        oscillator_project("unknown", None),
        oscillator_project("pulse", Some(1.0)),
        oscillator_project("triangle", None).replace("\"value\": 440.0", "\"value\": 24000.0"),
        oscillator_project("triangle", None).replace("\"value\": 440.0", "\"value\": 0.0000000000001"),
        oscillator_project("triangle", None)
            .replace("\"value\": \"48000\"", "\"value\": \"8000001\""),
        MP2C_CHIPTUNE_FIXTURE.replace(
            "\"frequency_hz\": {\n              \"kind\": \"parameter\",\n              \"parameter\": \"frequency_hz\"",
            "\"frequency_hz\": {\n              \"kind\": \"parameter\",\n              \"parameter\": \"frames\"",
        ),
        MP2C_CHIPTUNE_FIXTURE.replace(
            "\"waveform\": {\n              \"kind\": \"literal\",\n              \"value\": \"triangle\"",
            "\"waveform\": {\n              \"kind\": \"parameter\",\n              \"parameter\": \"frequency_hz\"",
        ),
    ];
    for invalid in invalids {
        let (result, retained) = run_invalid(&invalid);
        assert!(!result.status.success());
        assert_eq!(retained, b"existing-output-must-survive");
    }
}

#[test]
fn multi_sequence_composition_renders_shared_voices_as_stereo_deterministically() {
    let first = render_contents(MULTI_PART_FIXTURE);
    let second = render_contents(MULTI_PART_FIXTURE);
    assert_eq!(first, second);
    let info = inspect_wav(&first).unwrap();
    assert_eq!(info.sample_rate, SampleRate::new(48_000).unwrap());
    assert_eq!(info.channels, 2);
    assert_eq!(info.frames, 192_000);
    assert_eq!(info.format, PcmFormat::Pcm24);
    let (audio, _, _) = decode_wav(&first).unwrap();
    assert_ne!(audio.channel(0).unwrap(), audio.channel(1).unwrap());
}

#[test]
fn bach_invention_excerpt_renders_two_voices_with_independent_tails() {
    let bytes = render_contents(BACH_INVENTION_FIXTURE);
    assert_eq!(bytes, render_contents(BACH_INVENTION_FIXTURE));
    let info = inspect_wav(&bytes).unwrap();
    assert_eq!(info.sample_rate, SampleRate::new(48_000).unwrap());
    assert_eq!(info.channels, 2);
    assert_eq!(info.frames, 480_301);
    assert_eq!(info.format, PcmFormat::Pcm24);
    let (audio, _, _) = decode_wav(&bytes).unwrap();
    assert_ne!(audio.channel(0).unwrap(), audio.channel(1).unwrap());
}

#[test]
fn gm_timbre_renders_the_same_sequence_and_catalog_is_machine_readable() {
    let nylon = render_contents(TWINKLE_GM_NYLON_FIXTURE);
    assert_eq!(nylon, render_contents(TWINKLE_GM_NYLON_FIXTURE));
    let info = inspect_wav(&nylon).unwrap();
    assert_eq!(info.sample_rate, SampleRate::new(48_000).unwrap());
    assert_eq!(info.channels, 1);
    assert_eq!(info.format, PcmFormat::Pcm24);

    let piano_fixture = TWINKLE_GM_NYLON_FIXTURE.replace("\"value\": 25", "\"value\": 1");
    let piano = render_contents(&piano_fixture);
    assert_ne!(
        nylon, piano,
        "same sequence should expose the selected timbre"
    );

    let catalog = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args(["presets", "list", "--json"])
        .output()
        .unwrap();
    assert!(catalog.status.success());
    let catalog = String::from_utf8(catalog.stdout).unwrap();
    assert!(catalog.starts_with('[') && catalog.ends_with("]\n"));
    assert!(catalog.contains("\"id\":\"gm:025\""));
    assert!(catalog.contains("\"id\":\"drum:081\""));
    assert!(catalog.contains("\"id\":\"source:karplus_nylon\""));
    let detail = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args(["presets", "info", "gm:025", "--json"])
        .output()
        .unwrap();
    assert!(detail.status.success());
    assert!(String::from_utf8_lossy(&detail.stdout).contains("\"program_number\":25"));
}

#[test]
fn source_and_effect_presets_use_the_project_graph_path() {
    let nylon = GAIN_FIXTURE
        .replace("\"op\": \"sine\"", "\"op\": \"source_preset\"")
        .replace(
            "\"frequency_hz\": { \"kind\": \"literal\", \"value\": 440.0 },",
            "\"preset_id\": { \"kind\": \"literal\", \"value\": \"karplus_nylon\" }, \"frequency_hz\": { \"kind\": \"literal\", \"value\": 440.0 },",
        )
        .replace("\"amplitude\": { \"kind\": \"literal\", \"value\": 0.8 },", "");
    // The existing downstream Gain and graph routing remain unchanged.
    let source = render_contents(&nylon);
    assert_eq!(inspect_wav(&source).unwrap().frames, 48_000);
    assert_eq!(source, render_contents(&nylon));

    for id in [
        "karplus_nylon",
        "karplus_steel",
        "harmonic_piano",
        "damped_bell",
        "formant_vowel_a",
        "formant_vowel_i",
        "formant_vowel_u",
        "formant_vowel_e",
        "formant_vowel_o",
        "ipa_vowel_i",
        "ipa_vowel_small_i",
        "ipa_vowel_e",
        "ipa_vowel_epsilon",
        "ipa_vowel_ash",
        "ipa_vowel_script_a",
        "ipa_vowel_open_o",
        "ipa_vowel_o",
        "ipa_vowel_upsilon",
        "ipa_vowel_u",
        "ipa_vowel_wedge",
        "ipa_vowel_schwa",
        "ipa_vowel_rhotic_schwa",
        "glottal_lf_pressed",
        "glottal_lf_modal",
        "glottal_lf_breathy",
        "bowed_string_standard",
    ] {
        let project = nylon.replace("karplus_nylon", id);
        let rendered = render_contents(&project);
        assert_eq!(inspect_wav(&rendered).unwrap().frames, 48_000, "{id}");
    }

    let effect_ids = [
        "reverb_small_room",
        "reverb_hall",
        "fdn_reverb_natural_hall",
        "tape_subtle",
        "tape_worn",
        "distortion_light_drive",
        "distortion_heavy",
        "rotary_slow",
        "rotary_fast",
        "vocoder_talking_synth",
        "stereo_fdn_reverb_small_room",
        "stereo_fdn_reverb_chamber",
        "stereo_fdn_reverb_hall",
        "stereo_fdn_reverb_plate_style",
    ];
    for id in effect_ids {
        let mut project = GAIN_FIXTURE
            .replace("\"op\": \"gain\"", "\"op\": \"effect_preset\"")
            .replace(
                "\"gain\": { \"kind\": \"literal\", \"value\": 0.5 }",
                &format!("\"preset_id\": {{ \"kind\": \"literal\", \"value\": \"{id}\" }}"),
            );
        if id == "vocoder_talking_synth" {
            project = project.replace(
                "\"audio\": { \"kind\": \"node_output\", \"node\": \"tone\", \"port\": \"audio\" }",
                "\"audio\": [{ \"kind\": \"node_output\", \"node\": \"tone\", \"port\": \"audio\" }, { \"kind\": \"node_output\", \"node\": \"tone\", \"port\": \"audio\" }]",
            );
        }
        let rendered = render_contents(&project);
        let info = inspect_wav(&rendered).unwrap();
        assert_eq!(info.frames, 48_000, "{id}");
        let expected_channels = if id.starts_with("stereo_fdn_reverb_") {
            2
        } else {
            1
        };
        assert_eq!(info.channels, expected_channels, "{id}");
    }
}

#[test]
fn gm_percussion_project_operation_generates_pcm24_wav() {
    let bytes = render_contents(GM_PERCUSSION_FIXTURE);
    let info = inspect_wav(&bytes).unwrap();
    assert_eq!(info.sample_rate, SampleRate::new(48_000).unwrap());
    assert_eq!(info.channels, 1);
    assert_eq!(info.frames, 4_800);
    assert_eq!(info.format, PcmFormat::Pcm24);
    let (audio, _, _) = decode_wav(&bytes).unwrap();
    assert!(
        audio
            .channel(0)
            .unwrap()
            .iter()
            .any(|sample| *sample != Sample::from_raw(0))
    );
}

#[test]
fn sequence_renderer_selects_all_gm_percussion_notes_and_preserves_transform_contracts() {
    let baseline = render_contents(GM_PERCUSSION_SEQUENCE_FIXTURE);
    let info = inspect_wav(&baseline).unwrap();
    assert_eq!(info.sample_rate, SampleRate::new(48_000).unwrap());
    assert_eq!(info.channels, 1);
    assert_eq!(info.frames, 96_000);
    assert_eq!(info.format, PcmFormat::Pcm24);
    let (audio, _, _) = decode_wav(&baseline).unwrap();
    assert!(
        audio
            .channel(0)
            .unwrap()
            .iter()
            .any(|sample| *sample != Sample::SILENCE)
    );
    assert_eq!(render_contents(GM_PERCUSSION_SEQUENCE_FIXTURE), baseline);

    // Each Catalog entry is selected by a real Sequence Voice render.
    for number in 35..=81 {
        let project = GM_PERCUSSION_SEQUENCE_FIXTURE.replace(
            "\"kind\": \"gm_percussion\", \"value\": 36",
            &format!("\"kind\": \"gm_percussion\", \"value\": {number}"),
        );
        let rendered = render_contents(&project);
        assert_eq!(inspect_wav(&rendered).unwrap().frames, 96_000, "{number}");
    }

    let zero_transpose = GM_PERCUSSION_SEQUENCE_FIXTURE
        .replace("\"repeat\": 2 }", "\"repeat\": 2, \"transpose\": \"0\" }");
    assert_eq!(render_contents(&zero_transpose), baseline);
    let nonzero_transpose = GM_PERCUSSION_SEQUENCE_FIXTURE
        .replace("\"repeat\": 2 }", "\"repeat\": 2, \"transpose\": \"1\" }");
    let (failed, _) = run_invalid(&nonzero_transpose);
    assert!(!failed.status.success());

    let changed_velocity =
        GM_PERCUSSION_SEQUENCE_FIXTURE.replace("\"amplitude\": 0.9", "\"amplitude\": 0.25");
    assert_ne!(render_contents(&changed_velocity), baseline);
    let changed_id =
        GM_PERCUSSION_SEQUENCE_FIXTURE.replace("\"id\": \"kick\"", "\"id\": \"renamed_kick\"");
    assert_eq!(render_contents(&changed_id), baseline);

    for invalid in [
        GM_PERCUSSION_SEQUENCE_FIXTURE.replace(
            "\"kind\": \"gm_percussion\", \"value\": 36",
            "\"kind\": \"gm_percussion\", \"value\": 82",
        ),
        GM_PERCUSSION_SEQUENCE_FIXTURE.replace(
            "\"field\": \"gm_percussion_note_number\"",
            "\"field\": \"gate_frames\"",
        ),
        GM_PERCUSSION_SEQUENCE_FIXTURE.replace(
            "\"kind\": \"gm_percussion\", \"value\": 36",
            "\"kind\": \"hertz\", \"value\": 440.0",
        ),
        GM_PERCUSSION_SEQUENCE_FIXTURE.replace("\"repeat\": 2 }", "\"repeat\": 512 }"),
    ] {
        let (failed, retained) = run_invalid(&invalid);
        assert!(!failed.status.success());
        assert_eq!(retained, b"existing-output-must-survive");
    }

    let frequency_voice_for_drum = TWINKLE_GM_NYLON_FIXTURE.replace(
        "\"pitch\": {\n            \"kind\": \"degree\",\n            \"value\": \"60\"\n          }",
        "\"pitch\": {\n            \"kind\": \"gm_percussion\",\n            \"value\": 38\n          }",
    );
    let (failed, retained) = run_invalid(&frequency_voice_for_drum);
    assert!(!failed.status.success());
    assert_eq!(retained, b"existing-output-must-survive");
}

#[test]
fn gm_percussion_gate_bound_envelopes_extend_sources_without_changing_unenveloped_output() {
    let baseline = render_contents(GM_PERCUSSION_SEQUENCE_FIXTURE);

    for release in [280_u64, 4_800] {
        let enveloped = gm_percussion_envelope_fixture(release);
        let rendered = render_contents(&enveloped);
        let info = inspect_wav(&rendered).unwrap();
        assert_eq!(info.sample_rate, SampleRate::new(48_000).unwrap());
        assert_eq!(info.channels, 1);
        // Both tested release tails remain inside the 4-beat logical sequence.
        assert_eq!(info.frames, 96_000);
        assert_eq!(render_contents(&enveloped), rendered);
        assert_ne!(rendered, baseline);
    }

    // A literal that happens to equal one Note's Gate is not a Gate binding
    // and must not receive the implicit extent expansion.
    let literal = gm_percussion_envelope_fixture(280)
        .replace(
            "\"frames\": { \"kind\": \"parameter\", \"parameter\": \"frames\" }",
            "\"frames\": { \"kind\": \"literal\", \"value\": \"12000\" }",
        )
        .replace(
            "\"kind\": \"gm_percussion\", \"value\": 38",
            "\"kind\": \"gm_percussion\", \"value\": 36",
        )
        .replace(
            "\"kind\": \"gm_percussion\", \"value\": 42",
            "\"kind\": \"gm_percussion\", \"value\": 36",
        )
        .replace(
            "\"kind\": \"gm_percussion\", \"value\": 46",
            "\"kind\": \"gm_percussion\", \"value\": 36",
        );
    let (failed, _) = run_invalid(&literal);
    assert!(!failed.status.success());
    let diagnostic = format!(
        "{}{}",
        String::from_utf8_lossy(&failed.stdout),
        String::from_utf8_lossy(&failed.stderr)
    );
    assert!(
        diagnostic.contains("frame count does not match Voice extent"),
        "{diagnostic}"
    );

    // A different NoteField is not promoted even if its value equals Gate for
    // this fixture. The recognized binding remains specifically gate_frames.
    let unrelated = gm_percussion_envelope_fixture(280).replace(
        "\"field\": \"gate_frames\"",
        "\"field\": \"duration_frames\"",
    );
    let (failed, _) = run_invalid(&unrelated);
    assert!(!failed.status.success());
    let diagnostic = format!(
        "{}{}",
        String::from_utf8_lossy(&failed.stdout),
        String::from_utf8_lossy(&failed.stderr)
    );
    assert!(
        diagnostic
            .contains("established `frames` Voice Parameter must use Note Field `gate_frames`"),
        "{diagnostic}"
    );

    // Exercise every supported GM Percussion preset with the explicit paired
    // envelope. The source key includes the resolved extended frame count.
    let enveloped = gm_percussion_envelope_fixture(280);
    for number in 35..=81 {
        let project = enveloped.replace(
            "\"kind\": \"gm_percussion\", \"value\": 36",
            &format!("\"kind\": \"gm_percussion\", \"value\": {number}"),
        );
        let rendered = render_contents(&project);
        assert_eq!(inspect_wav(&rendered).unwrap().frames, 96_000, "{number}");
    }
}

#[test]
fn gm_percussion_envelope_exact_range_matches_full_crop_across_release_tail() {
    let (project, full_wav) = paths();
    let exact_wav = full_wav.with_extension("exact.wav");
    let preview_wav = full_wav.with_extension("preview.wav");
    let release_only_wav = full_wav.with_extension("release-only.wav");
    let endpoint_wav = full_wav.with_extension("endpoint.wav");
    let fixture = gm_percussion_envelope_fixture(4_800);
    fs::write(&project, &fixture).unwrap();
    let full = run(&project, &full_wav);
    assert!(
        full.status.success(),
        "{}",
        String::from_utf8_lossy(&full.stderr)
    );

    let exact = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args([
            "render",
            project.to_str().unwrap(),
            "--range",
            "11900f:12400f",
            "-o",
            exact_wav.to_str().unwrap(),
            "--json",
        ])
        .output()
        .unwrap();
    assert!(
        exact.status.success(),
        "{}",
        String::from_utf8_lossy(&exact.stderr)
    );
    let preview = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args([
            "render",
            project.to_str().unwrap(),
            "--range",
            "11900f:12400f",
            "--preview",
            "-o",
            preview_wav.to_str().unwrap(),
            "--json",
        ])
        .output()
        .unwrap();
    assert!(
        preview.status.success(),
        "{}",
        String::from_utf8_lossy(&preview.stderr)
    );

    let (whole, _, _) = decode_wav(&fs::read(&full_wav).unwrap()).unwrap();
    let (slice, _, _) = decode_wav(&fs::read(&exact_wav).unwrap()).unwrap();
    assert_eq!(slice.frame_count(), 500);
    assert_eq!(
        slice.channel(0).unwrap(),
        &whole.channel(0).unwrap()[11_900..12_400]
    );
    let (preview_audio, _, _) = decode_wav(&fs::read(&preview_wav).unwrap()).unwrap();
    assert_eq!(preview_audio.frame_count(), 500);

    // A range can begin after Gate end and still obtain the Voice's Release
    // because Exact Range uses the full-render-then-crop path.
    let release_only = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args([
            "render",
            project.to_str().unwrap(),
            "--range",
            "12001f:16799f",
            "-o",
            release_only_wav.to_str().unwrap(),
            "--json",
        ])
        .output()
        .unwrap();
    assert!(
        release_only.status.success(),
        "{}",
        String::from_utf8_lossy(&release_only.stderr)
    );
    let (release_audio, _, _) = decode_wav(&fs::read(&release_only_wav).unwrap()).unwrap();
    assert_eq!(release_audio.frame_count(), 4_798);
    assert!(
        release_audio
            .channel(0)
            .unwrap()
            .iter()
            .any(|s| *s != Sample::SILENCE)
    );
    assert_eq!(
        release_audio.channel(0).unwrap(),
        &whole.channel(0).unwrap()[12_001..16_799]
    );

    // Include the final zero endpoint at G + R. The half-open range must end
    // after that frame to include it.
    let endpoint = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args([
            "render",
            project.to_str().unwrap(),
            "--range",
            "16799f:16801f",
            "-o",
            endpoint_wav.to_str().unwrap(),
            "--json",
        ])
        .output()
        .unwrap();
    assert!(
        endpoint.status.success(),
        "{}",
        String::from_utf8_lossy(&endpoint.stderr)
    );
    let (endpoint_audio, _, _) = decode_wav(&fs::read(&endpoint_wav).unwrap()).unwrap();
    assert_eq!(endpoint_audio.frame_count(), 2);
    assert_eq!(
        endpoint_audio.channel(0).unwrap(),
        &whole.channel(0).unwrap()[16_799..16_801]
    );
    assert_eq!(endpoint_audio.channel(0).unwrap()[1], Sample::SILENCE);

    // The final open-hat Voice ends after the 4-beat logical Sequence. The
    // Composition output includes that tail and its final per-Voice endpoint.
    let extended = render_contents(&gm_percussion_envelope_fixture(12_000));
    let (extended_audio, _, _) = decode_wav(&extended).unwrap();
    assert_eq!(extended_audio.frame_count(), 102_001);
    assert_eq!(extended_audio.channel(0).unwrap()[102_000], Sample::SILENCE);

    for path in [
        project,
        full_wav,
        exact_wav,
        preview_wav,
        release_only_wav,
        endpoint_wav,
    ] {
        let _ = fs::remove_file(path);
    }
}

#[test]
fn public_gm_percussion_envelope_example_validates_and_renders_repeatably() {
    let (project, output) = paths();
    let repeated = output.with_extension("repeat.wav");
    fs::write(&project, GM_PERCUSSION_ENVELOPE_EXAMPLE).unwrap();

    let validation = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args(["project", "validate", project.to_str().unwrap(), "--json"])
        .output()
        .unwrap();
    assert!(
        validation.status.success(),
        "{}",
        String::from_utf8_lossy(&validation.stdout)
    );
    let report = String::from_utf8(validation.stdout).unwrap();
    assert!(report.contains("\"expanded_notes\":10"));
    assert!(report.contains("\"cumulative_voice_graph_node_frames\":108010"));
    assert!(report.contains("\"audio_rendered\":false"));

    let first = run(&project, &output);
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    let second = run(&project, &repeated);
    assert!(
        second.status.success(),
        "{}",
        String::from_utf8_lossy(&second.stderr)
    );
    let bytes = fs::read(&output).unwrap();
    assert_eq!(bytes, fs::read(&repeated).unwrap());
    let (audio, _, format) = decode_wav(&bytes).unwrap();
    assert_eq!(format, PcmFormat::Pcm24);
    assert_eq!(
        inspect_wav(&bytes).unwrap().sample_rate,
        SampleRate::new(48_000).unwrap()
    );
    assert_eq!(audio.frame_count(), 96_000);
    assert!(
        audio
            .channel(0)
            .unwrap()
            .iter()
            .any(|sample| *sample != Sample::SILENCE)
    );

    let _ = fs::remove_file(project);
    let _ = fs::remove_file(output);
    let _ = fs::remove_file(repeated);
}

#[test]
fn stereo_fdn_reverb_project_preflights_and_renders_stereo_with_explicit_tail() {
    let (project, output) = paths();
    let repeated = output.with_extension("repeat.wav");
    let exact = output.with_extension("exact.wav");
    fs::write(&project, STEREO_FDN_REVERB_FIXTURE).unwrap();

    let validation = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args(["project", "validate", project.to_str().unwrap(), "--json"])
        .output()
        .unwrap();
    assert!(
        validation.status.success(),
        "{}",
        String::from_utf8_lossy(&validation.stdout)
    );
    let report = String::from_utf8(validation.stdout).unwrap();
    assert!(report.contains("\"output_channels\":2"), "{report}");
    assert!(report.contains("\"output_frames\":72000"), "{report}");
    assert!(report.contains("\"audio_rendered\":false"), "{report}");

    let first = run(&project, &output);
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    let second = run(&project, &repeated);
    assert!(
        second.status.success(),
        "{}",
        String::from_utf8_lossy(&second.stderr)
    );
    let bytes = fs::read(&output).unwrap();
    assert_eq!(bytes, fs::read(&repeated).unwrap());
    let (audio, _, format) = decode_wav(&bytes).unwrap();
    assert_eq!(format, PcmFormat::Pcm24);
    assert_eq!(audio.channel_count(), 2);
    assert_eq!(audio.frame_count(), 72_000);
    assert!(
        audio
            .channel(1)
            .unwrap()
            .iter()
            .any(|sample| *sample != Sample::SILENCE)
    );

    let range = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args([
            "render",
            project.to_str().unwrap(),
            "--graph",
            "main",
            "--node",
            "room",
            "--port",
            "audio",
            "--range",
            "48000f:72000f",
            "-o",
            exact.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        range.status.success(),
        "{}",
        String::from_utf8_lossy(&range.stderr)
    );
    let (exact_audio, _, _) = decode_wav(&fs::read(&exact).unwrap()).unwrap();
    assert_eq!(exact_audio.frame_count(), 24_000);
    for channel in 0..2 {
        assert_eq!(
            exact_audio.channel(channel).unwrap(),
            &audio.channel(channel).unwrap()[48_000..72_000]
        );
    }

    let analysis = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args(["analyze", output.to_str().unwrap(), "--json"])
        .output()
        .unwrap();
    assert!(
        analysis.status.success(),
        "{}",
        String::from_utf8_lossy(&analysis.stderr)
    );
    assert!(String::from_utf8_lossy(&analysis.stdout).contains("\"channel_count\":2"));

    for path in [project, output, repeated, exact] {
        let _ = fs::remove_file(path);
    }
}

#[test]
fn stereo_fdn_effect_presets_match_explicit_operation_parameters() {
    let presets = [
        (
            "stereo_fdn_reverb_small_room",
            "0.7,0.55,0.25,0.22,0.75,0.006,0.45",
        ),
        (
            "stereo_fdn_reverb_chamber",
            "1.3,0.42,0.5,0.28,0.85,0.012,0.35",
        ),
        ("stereo_fdn_reverb_hall", "2.4,0.35,0.8,0.28,1.0,0.022,0.2"),
        (
            "stereo_fdn_reverb_plate_style",
            "1.8,0.22,0.65,0.25,0.95,0.01,0.1",
        ),
    ];
    for (preset, values) in presets {
        let values = values.split(',').collect::<Vec<_>>();
        let [decay, damping, size, mix, width, predelay, early] = values.as_slice() else {
            panic!("expected seven explicit Stereo FDN parameters");
        };
        let project = |operation: &str, parameters: &str| {
            let template = r#"{
              "format_version":1,
              "settings":{"sample_rate":48000},
              "graphs":{"main":{
                "nodes":{
                  "source":{"kind":"primitive","op":"sine","parameters":{"frequency_hz":{"kind":"literal","value":220.0},"amplitude":{"kind":"literal","value":0.35},"frames":{"kind":"literal","value":"4800"}},"inputs":{}},
                  "pad":{"kind":"primitive","op":"audio_pad","parameters":{"tail_frames":{"kind":"literal","value":"12000"}},"inputs":{"audio":{"kind":"node_output","node":"source","port":"audio"}}},
                  "fx":{"kind":"primitive","op":"OPERATION","parameters":{PARAMETERS},"inputs":{"audio":{"kind":"node_output","node":"pad","port":"audio"}}}
                },
                "outputs":{"audio":{"type":{"kind":"audio"},"source":{"kind":"node_output","node":"fx","port":"audio"}}}
              }}
            }"#;
            template
                .replace("OPERATION", operation)
                .replace("{PARAMETERS}", &format!("{{{parameters}}}"))
        };
        let preset_project = project(
            "effect_preset",
            &format!("\"preset_id\":{{\"kind\":\"literal\",\"value\":\"{preset}\"}}"),
        );
        let explicit_project = project(
            "stereo_fdn_reverb",
            &format!(
                "\"decay_seconds\":{{\"kind\":\"literal\",\"value\":{decay}}},\
                 \"damping\":{{\"kind\":\"literal\",\"value\":{damping}}},\
                 \"size\":{{\"kind\":\"literal\",\"value\":{size}}},\
                 \"mix\":{{\"kind\":\"literal\",\"value\":{mix}}},\
                 \"width\":{{\"kind\":\"literal\",\"value\":{width}}},\
                 \"predelay_seconds\":{{\"kind\":\"literal\",\"value\":{predelay}}},\
                 \"early_reflections_mix\":{{\"kind\":\"literal\",\"value\":{early}}}"
            ),
        );
        let preset_wav = render_contents(&preset_project);
        let explicit_wav = render_contents(&explicit_project);
        let info = inspect_wav(&preset_wav).unwrap();
        assert_eq!(info.channels, 2, "{preset}");
        assert_eq!(info.frames, 16_800, "{preset}");
        assert_eq!(info.format, PcmFormat::Pcm24, "{preset}");
        assert_eq!(preset_wav, explicit_wav, "{preset}");
        assert_eq!(preset_wav, render_contents(&preset_project), "{preset}");
    }
}

#[test]
fn stereo_fdn_early_reflections_project_is_deterministic_and_keeps_zero_compatible() {
    let (project, output) = paths();
    let repeated = output.with_extension("repeat.wav");
    fs::write(&project, STEREO_FDN_EARLY_REFLECTIONS_FIXTURE).unwrap();
    let validation = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args(["project", "validate", project.to_str().unwrap(), "--json"])
        .output()
        .unwrap();
    assert!(
        validation.status.success(),
        "{}",
        String::from_utf8_lossy(&validation.stdout)
    );
    let first = run(&project, &output);
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    let second = run(&project, &repeated);
    assert!(
        second.status.success(),
        "{}",
        String::from_utf8_lossy(&second.stderr)
    );
    let bytes = fs::read(&output).unwrap();
    assert_eq!(bytes, fs::read(&repeated).unwrap());
    let (audio, _, format) = decode_wav(&bytes).unwrap();
    assert_eq!(format, PcmFormat::Pcm24);
    assert_eq!(audio.channel_count(), 2);
    assert_eq!(audio.frame_count(), 72_000);
    assert!(
        audio
            .channel(0)
            .unwrap()
            .iter()
            .any(|sample| *sample != Sample::SILENCE)
    );
    assert!(
        audio
            .channel(1)
            .unwrap()
            .iter()
            .any(|sample| *sample != Sample::SILENCE)
    );

    let exact = output.with_extension("exact.wav");
    let range = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args([
            "render",
            project.to_str().unwrap(),
            "--graph",
            "main",
            "--node",
            "room",
            "--port",
            "audio",
            "--range",
            "48000f:72000f",
            "-o",
            exact.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        range.status.success(),
        "{}",
        String::from_utf8_lossy(&range.stderr)
    );
    let (exact_audio, _, _) = decode_wav(&fs::read(&exact).unwrap()).unwrap();
    for channel in 0..2 {
        assert_eq!(
            exact_audio.channel(channel).unwrap(),
            &audio.channel(channel).unwrap()[48_000..72_000]
        );
    }

    let zero_project = project.with_extension("zero.json");
    let zero_output = output.with_extension("zero.wav");
    let zero = STEREO_FDN_EARLY_REFLECTIONS_FIXTURE.replace(
        "\"early_reflections_mix\": { \"kind\": \"literal\", \"value\": 0.3 }",
        "\"early_reflections_mix\": { \"kind\": \"literal\", \"value\": 0.0 }",
    );
    fs::write(&zero_project, zero).unwrap();
    assert!(run(&zero_project, &zero_output).status.success());
    let base_project = project.with_extension("base.json");
    let base_output = output.with_extension("base.wav");
    fs::write(&base_project, STEREO_FDN_REVERB_FIXTURE).unwrap();
    assert!(run(&base_project, &base_output).status.success());
    assert_eq!(
        fs::read(&zero_output).unwrap(),
        fs::read(&base_output).unwrap()
    );

    let analysis = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args(["analyze", output.to_str().unwrap(), "--json"])
        .output()
        .unwrap();
    assert!(analysis.status.success());
    assert!(String::from_utf8_lossy(&analysis.stdout).contains("\"channel_count\":2"));
    for path in [
        project,
        output,
        repeated,
        exact,
        zero_project,
        zero_output,
        base_project,
        base_output,
    ] {
        let _ = fs::remove_file(path);
    }
}

#[test]
fn stereo_fdn_reverb_rejects_missing_invalid_and_unknown_parameters_before_render() {
    let invalid_projects = [
        STEREO_FDN_REVERB_FIXTURE.replace(
            "\"value\": 0.45",
            "\"value\": 1.0",
        ),
        STEREO_FDN_REVERB_FIXTURE.replace(
            "            \"width\": { \"kind\": \"literal\", \"value\": 0.8 },\n",
            "",
        ),
        STEREO_FDN_REVERB_FIXTURE.replace(
            "            \"width\": { \"kind\": \"literal\", \"value\": 0.8 },",
            "            \"width\": { \"kind\": \"literal\", \"value\": 0.8 },\n            \"unknown\": { \"kind\": \"literal\", \"value\": 1.0 },",
        ),
        STEREO_FDN_EARLY_REFLECTIONS_FIXTURE.replace(
            "\"early_reflections_mix\": { \"kind\": \"literal\", \"value\": 0.3 }",
            "\"early_reflections_mix\": { \"kind\": \"literal\", \"value\": 1.1 }",
        ),
        STEREO_FDN_EARLY_REFLECTIONS_FIXTURE.replace(
            "\"early_reflections_mix\": { \"kind\": \"literal\", \"value\": 0.3 }",
            "\"early_reflections_mix\": { \"kind\": \"literal\", \"value\": \"0.3\" }",
        ),
        STEREO_FDN_REVERB_FIXTURE.replace(
            "\"node\": \"tail_pad\"",
            "\"node\": \"missing_node\"",
        ),
    ];

    for (index, contents) in invalid_projects.iter().enumerate() {
        let (project, output) = paths();
        fs::write(&project, contents).unwrap();
        let validation = Command::new(env!("CARGO_BIN_EXE_functone"))
            .args(["project", "validate", project.to_str().unwrap(), "--json"])
            .output()
            .unwrap();
        assert!(
            !validation.status.success(),
            "invalid Stereo FDN case {index} unexpectedly validated"
        );
        assert!(
            !output.exists(),
            "validation created an audio output for case {index}"
        );
        let _ = fs::remove_file(project);
    }
}

#[test]
fn stereo_fdn_preset_is_allowed_after_a_pitch_curve_voice_source() {
    let mut fixture = SINE_PITCH_CURVE_EXAMPLE.replace(
        "\"output_channels\": { \"kind\": \"literal\", \"value\": 1 },",
        "\"output_channels\": { \"kind\": \"literal\", \"value\": 2 },",
    );
    let graph_close = fixture
        .rfind("      },\n      \"outputs\": {")
        .expect("sine Voice Graph node map and outputs");
    fixture.insert_str(
        graph_close,
        concat!(
            ",\n        \"room\": {\n",
            "          \"kind\": \"primitive\",\n",
            "          \"op\": \"effect_preset\",\n",
            "          \"parameters\": { \"preset_id\": { \"kind\": \"literal\", \"value\": \"stereo_fdn_reverb_small_room\" } },\n",
            "          \"inputs\": { \"audio\": { \"kind\": \"node_output\", \"node\": \"tone\", \"port\": \"audio\" } }\n",
            "        }\n"
        ),
    );
    let outputs = fixture.rfind("\"outputs\": {").unwrap();
    let output_source = fixture[outputs..]
        .find("\"node\": \"tone\"")
        .map(|offset| outputs + offset)
        .expect("sine Voice Graph Output source");
    fixture.replace_range(
        output_source..output_source + "\"node\": \"tone\"".len(),
        "\"node\": \"room\"",
    );

    let (project, output) = paths();
    fs::write(&project, fixture).unwrap();
    let validation = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args(["project", "validate", project.to_str().unwrap(), "--json"])
        .output()
        .unwrap();
    assert!(
        validation.status.success(),
        "{}",
        String::from_utf8_lossy(&validation.stdout)
    );
    let rendered = run(&project, &output);
    assert!(
        rendered.status.success(),
        "{}",
        String::from_utf8_lossy(&rendered.stderr)
    );
    let (audio, _, _) = decode_wav(&fs::read(&output).unwrap()).unwrap();
    assert_eq!(audio.channel_count(), 2);
    assert!(audio.frame_count() > 0);
    fs::remove_file(project).unwrap();
    fs::remove_file(output).unwrap();
}

#[test]
fn stereo_fdn_preset_preflights_after_a_composed_sequence_graph() {
    let mut fixture = MULTI_PART_FIXTURE.to_owned();
    let output = fixture
        .find("\"outputs\": { \"audio\": { \"type\": { \"kind\": \"audio\" }, \"source\": { \"kind\": \"node_output\", \"node\": \"stereo\"")
        .expect("main composed graph output");
    let graph_close = fixture[..output]
        .rfind("      },\n")
        .expect("composed graph node map and outputs");
    fixture.insert_str(
        graph_close,
        concat!(
            ",\n        \"room\": {\n",
            "          \"kind\": \"primitive\",\n",
            "          \"op\": \"effect_preset\",\n",
            "          \"parameters\": { \"preset_id\": { \"kind\": \"literal\", \"value\": \"stereo_fdn_reverb_small_room\" } },\n",
            "          \"inputs\": { \"audio\": { \"kind\": \"node_output\", \"node\": \"stereo\", \"port\": \"audio\" } }\n",
            "        }\n"
        ),
    );
    let main_output = fixture
        .find("\"outputs\": { \"audio\": { \"type\": { \"kind\": \"audio\" }, \"source\": { \"kind\": \"node_output\", \"node\": \"stereo\"")
        .unwrap();
    let source_node = fixture[main_output..]
        .find("\"node\": \"stereo\"")
        .map(|offset| main_output + offset)
        .unwrap();
    fixture.replace_range(
        source_node..source_node + "\"node\": \"stereo\"".len(),
        "\"node\": \"room\"",
    );

    let (project, output) = paths();
    fs::write(&project, fixture).unwrap();
    let validation = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args(["project", "validate", project.to_str().unwrap(), "--json"])
        .output()
        .unwrap();
    assert!(
        validation.status.success(),
        "{}",
        String::from_utf8_lossy(&validation.stdout)
    );
    let rendered = run(&project, &output);
    assert!(
        rendered.status.success(),
        "{}",
        String::from_utf8_lossy(&rendered.stderr)
    );
    let (audio, _, _) = decode_wav(&fs::read(&output).unwrap()).unwrap();
    assert_eq!(audio.channel_count(), 2);
    assert!(audio.frame_count() > 0);
    fs::remove_file(project).unwrap();
    fs::remove_file(output).unwrap();
}

#[test]
fn per_note_release_overrides_inherit_renderer_defaults_and_survive_repeat_expansion() {
    let (project, output) = paths();
    let second = output.with_extension("second.wav");
    let range = output.with_extension("range.wav");
    fs::write(&project, GM_PERCUSSION_PER_NOTE_RELEASE_EXAMPLE).unwrap();

    let validation = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args(["project", "validate", project.to_str().unwrap(), "--json"])
        .output()
        .unwrap();
    assert!(
        validation.status.success(),
        "{}",
        String::from_utf8_lossy(&validation.stdout)
    );
    let report = String::from_utf8(validation.stdout).unwrap();
    assert!(report.contains("\"expanded_notes\":10"));
    assert!(report.contains(
        "\"id\":\"cumulative_voice_graph_node_frames\",\"unit\":\"node_frames\",\"used\":116970"
    ));

    for (limit, succeeds) in [("116970", true), ("116969", false)] {
        let bounded = Command::new(env!("CARGO_BIN_EXE_functone"))
            .args([
                "project",
                "validate",
                project.to_str().unwrap(),
                "--limit",
                &format!("cumulative_voice_graph_node_frames={limit}"),
                "--json",
            ])
            .output()
            .unwrap();
        assert_eq!(
            bounded.status.success(),
            succeeds,
            "limit={limit}: {}",
            String::from_utf8_lossy(&bounded.stdout)
        );
        if !succeeds {
            let diagnostic = format!(
                "{}{}",
                String::from_utf8_lossy(&bounded.stdout),
                String::from_utf8_lossy(&bounded.stderr)
            );
            assert!(diagnostic.contains("cumulative_voice_graph_node_frames"));
        }
    }

    let timeline = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args([
            "project",
            "timeline",
            project.to_str().unwrap(),
            "--all",
            "--json",
        ])
        .output()
        .unwrap();
    assert!(
        timeline.status.success(),
        "{}",
        String::from_utf8_lossy(&timeline.stdout)
    );
    let timeline = String::from_utf8(timeline.stdout).unwrap();
    assert!(timeline.contains("\"release_frames\":480"));
    assert!(timeline.contains("\"release_frames\":1200"));
    assert!(timeline.contains("\"release_frames\":2400"));

    for destination in [&output, &second] {
        let rendered = run(&project, destination);
        assert!(
            rendered.status.success(),
            "{}",
            String::from_utf8_lossy(&rendered.stderr)
        );
    }
    let bytes = fs::read(&output).unwrap();
    assert_eq!(bytes, fs::read(&second).unwrap());
    assert_ne!(bytes, render_contents(GM_PERCUSSION_ENVELOPE_EXAMPLE));

    let exact = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args([
            "render",
            project.to_str().unwrap(),
            "--range",
            "0f:24000f",
            "-o",
            range.to_str().unwrap(),
            "--json",
        ])
        .output()
        .unwrap();
    assert!(
        exact.status.success(),
        "{}",
        String::from_utf8_lossy(&exact.stderr)
    );
    let (full_audio, _, _) = decode_wav(&bytes).unwrap();
    let (range_audio, _, _) = decode_wav(&fs::read(&range).unwrap()).unwrap();
    assert_eq!(
        range_audio.channel(0).unwrap(),
        &full_audio.channel(0).unwrap()[..24_000]
    );

    let without_envelope = GM_PERCUSSION_SEQUENCE_FIXTURE.replace(
        "\"id\": \"kick\",",
        "\"id\": \"kick\", \"release_frames\": \"480\",",
    );
    let (failed, _) = run_invalid(&without_envelope);
    assert!(!failed.status.success());
    let diagnostic = format!(
        "{}{}",
        String::from_utf8_lossy(&failed.stdout),
        String::from_utf8_lossy(&failed.stderr)
    );
    assert!(
        diagnostic.contains("requires a Sequence Renderer Attack/Release Envelope"),
        "{diagnostic}"
    );

    let zero = GM_PERCUSSION_PER_NOTE_RELEASE_EXAMPLE
        .replace("\"release_frames\": \"480\"", "\"release_frames\": \"0\"");
    let (failed, _) = run_invalid(&zero);
    assert!(!failed.status.success());
    let diagnostic = format!(
        "{}{}",
        String::from_utf8_lossy(&failed.stdout),
        String::from_utf8_lossy(&failed.stderr)
    );
    assert!(
        diagnostic.contains("release_frames must be positive"),
        "{diagnostic}"
    );

    for path in [project, output, second, range] {
        let _ = fs::remove_file(path);
    }
}

#[test]
fn per_note_release_override_applies_to_gm_instrument_and_sine_voice_sources() {
    for (source, note_id, release) in [
        (GM_EP_ENVELOPE_EXAMPLE, "melody-1_1", "2400"),
        (TWINKLE_FIXTURE, "melody-1_1", "600"),
    ] {
        let overridden = source.replace(
            &format!("\"id\": \"{note_id}\","),
            &format!("\"id\": \"{note_id}\", \"release_frames\": \"{release}\","),
        );
        assert_ne!(overridden, source);
        let baseline = render_contents(source);
        let first = render_contents(&overridden);
        assert_ne!(first, baseline);
        assert_eq!(render_contents(&overridden), first);
        let (project, _) = paths();
        fs::write(&project, &overridden).unwrap();
        let timeline = Command::new(env!("CARGO_BIN_EXE_functone"))
            .args([
                "project",
                "timeline",
                project.to_str().unwrap(),
                "--all",
                "--json",
            ])
            .output()
            .unwrap();
        assert!(timeline.status.success());
        assert!(
            String::from_utf8_lossy(&timeline.stdout)
                .contains(&format!("\"release_frames\":{release}"))
        );
        let _ = fs::remove_file(project);
    }
}

#[test]
fn per_note_attack_and_release_overrides_compose_validate_and_survive_swing_repeat() {
    let (project, output) = paths();
    let repeated = output.with_extension("repeat.wav");
    let range = output.with_extension("range.wav");
    fs::write(&project, GM_PERCUSSION_PER_NOTE_ENVELOPE_EXAMPLE).unwrap();

    let validation = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args(["project", "validate", project.to_str().unwrap(), "--json"])
        .output()
        .unwrap();
    assert!(
        validation.status.success(),
        "{}",
        String::from_utf8_lossy(&validation.stdout)
    );
    let report = String::from_utf8(validation.stdout).unwrap();
    assert!(report.contains("\"expanded_notes\":10"));
    assert!(report.contains(
        "\"id\":\"cumulative_voice_graph_node_frames\",\"unit\":\"node_frames\",\"used\":116970"
    ));

    let timeline = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args([
            "project",
            "timeline",
            project.to_str().unwrap(),
            "--all",
            "--json",
        ])
        .output()
        .unwrap();
    assert!(timeline.status.success());
    let timeline = String::from_utf8(timeline.stdout).unwrap();
    assert!(timeline.contains("\"attack_frames\":6,\"release_frames\":480"));
    assert!(timeline.contains("\"attack_frames\":24,\"release_frames\":1200"));
    assert!(timeline.contains("\"attack_frames\":12,\"release_frames\":2400"));
    assert!(timeline.contains("\"attack_frames\":12,\"release_frames\":1200"));

    for destination in [&output, &repeated] {
        let rendered = run(&project, destination);
        assert!(
            rendered.status.success(),
            "{}",
            String::from_utf8_lossy(&rendered.stderr)
        );
    }
    let bytes = fs::read(&output).unwrap();
    assert_eq!(bytes, fs::read(&repeated).unwrap());
    assert_ne!(
        bytes,
        render_contents(GM_PERCUSSION_PER_NOTE_RELEASE_EXAMPLE)
    );

    let exact = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args([
            "render",
            project.to_str().unwrap(),
            "--range",
            "0f:24000f",
            "-o",
            range.to_str().unwrap(),
            "--json",
        ])
        .output()
        .unwrap();
    assert!(
        exact.status.success(),
        "{}",
        String::from_utf8_lossy(&exact.stderr)
    );
    let (full_audio, _, _) = decode_wav(&bytes).unwrap();
    let (range_audio, _, _) = decode_wav(&fs::read(&range).unwrap()).unwrap();
    assert_eq!(
        range_audio.channel(0).unwrap(),
        &full_audio.channel(0).unwrap()[..24_000]
    );

    let no_envelope = GM_PERCUSSION_SEQUENCE_FIXTURE.replace(
        "\"id\": \"kick\",",
        "\"id\": \"kick\", \"attack_frames\": \"12\",",
    );
    let (failed, _) = run_invalid(&no_envelope);
    assert!(!failed.status.success());
    assert!(
        format!(
            "{}{}",
            String::from_utf8_lossy(&failed.stdout),
            String::from_utf8_lossy(&failed.stderr)
        )
        .contains("attack_frames requires a Sequence Renderer Attack/Release Envelope")
    );

    let zero = GM_PERCUSSION_PER_NOTE_ENVELOPE_EXAMPLE
        .replace("\"attack_frames\": \"6\"", "\"attack_frames\": \"0\"");
    let (failed, _) = run_invalid(&zero);
    assert!(!failed.status.success());
    assert!(
        format!(
            "{}{}",
            String::from_utf8_lossy(&failed.stdout),
            String::from_utf8_lossy(&failed.stderr)
        )
        .contains("attack_frames must be positive")
    );

    for path in [project, output, repeated, range] {
        let _ = fs::remove_file(path);
    }
}

#[test]
fn per_note_attack_equal_to_gate_is_valid_and_excess_is_rejected_but_can_override_default() {
    let (project, _) = paths();
    let unswung = GM_PERCUSSION_PER_NOTE_ENVELOPE_EXAMPLE.replace(
        "\"repeat\": 2,\n          \"swing\": {\n            \"subdivision\": \"sixteenth\",\n            \"ratio\": \"2/3\"\n          }",
        "\"repeat\": 2",
    );
    let at_gate = unswung.replace("\"attack_frames\": \"24\"", "\"attack_frames\": \"6000\"");
    fs::write(&project, &at_gate).unwrap();
    let accepted = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args(["project", "validate", project.to_str().unwrap(), "--json"])
        .output()
        .unwrap();
    assert!(
        accepted.status.success(),
        "{}",
        String::from_utf8_lossy(&accepted.stdout)
    );

    let beyond_gate = at_gate.replace("\"attack_frames\": \"6000\"", "\"attack_frames\": \"6001\"");
    fs::write(&project, &beyond_gate).unwrap();
    let rejected = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args(["project", "validate", project.to_str().unwrap(), "--json"])
        .output()
        .unwrap();
    assert!(!rejected.status.success());
    assert!(
        format!(
            "{}{}",
            String::from_utf8_lossy(&rejected.stdout),
            String::from_utf8_lossy(&rejected.stderr)
        )
        .contains("Envelope Attack must not exceed a Note Gate")
    );

    let mut long_default = unswung.replace("\"value\": \"12\"", "\"value\": \"6001\"");
    long_default = long_default.replace(
        "\"id\": \"hat_open\",\n          \"start\": \"3/2\",\n          \"duration\": \"1/4\",\n          \"gate\": \"1/4\"",
        "\"id\": \"hat_open\",\n          \"start\": \"3/2\",\n          \"duration\": \"1/2\",\n          \"gate\": \"1/2\"",
    );
    fs::write(&project, &long_default).unwrap();
    let repaired = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args(["project", "validate", project.to_str().unwrap(), "--json"])
        .output()
        .unwrap();
    assert!(
        repaired.status.success(),
        "{}",
        String::from_utf8_lossy(&repaired.stdout)
    );

    let _ = fs::remove_file(project);
}

#[test]
fn gm_percussion_cache_shares_raw_source_across_independent_envelopes() {
    let (project, output) = paths();
    let profile = output.with_extension("profile.json");
    let request = output.with_extension("request.json");
    let stems = output.with_extension("stems");
    fs::write(&project, GM_PERCUSSION_ENVELOPE_CACHE_FIXTURE).unwrap();
    fs::write(
        &request,
        r#"{"stem_request_version":1,"graph_id":"main","stems":[
          {"id":"short_voice","node_id":"short_voice","port_id":"audio"},
          {"id":"long_gate_voice","node_id":"long_gate_voice","port_id":"audio"},
          {"id":"slow_attack_voice","node_id":"slow_attack_voice","port_id":"audio"}]}
        "#,
    )
    .unwrap();

    let validation = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args(["project", "validate", project.to_str().unwrap(), "--json"])
        .output()
        .unwrap();
    assert!(
        validation.status.success(),
        "{}",
        String::from_utf8_lossy(&validation.stdout)
    );

    let mut render = Command::new(env!("CARGO_BIN_EXE_functone"));
    render.args([
        "render",
        project.to_str().unwrap(),
        "--json",
        "-o",
        output.to_str().unwrap(),
    ]);
    render.env("FUNCTONE_PROFILE_PATH", &profile);
    let rendered = render.output().unwrap();
    assert!(
        rendered.status.success(),
        "{}",
        String::from_utf8_lossy(&rendered.stderr)
    );
    assert!(fs::read(&output).unwrap().iter().any(|byte| *byte != 0));

    #[cfg(feature = "render-profiling")]
    {
        let profile = fs::read_to_string(&profile).unwrap();
        assert!(
            profile.contains("\"name\":\"gm_source_percussion_hits\",\"calls\":1,\"units\":2"),
            "expected two source-cache hits across the three renderer envelopes: {profile}"
        );
        assert!(
            profile.contains("\"name\":\"gm_source_percussion_generated\",\"calls\":1,\"units\":1"),
            "expected one raw Source generation for the shared key: {profile}"
        );
    }

    let stem_report = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args([
            "stems",
            "render",
            project.to_str().unwrap(),
            "--request",
            request.to_str().unwrap(),
            "--output-dir",
            stems.to_str().unwrap(),
            "--json",
        ])
        .output()
        .unwrap();
    assert!(
        stem_report.status.success(),
        "{}",
        String::from_utf8_lossy(&stem_report.stdout)
    );
    let short = fs::read(stems.join("short_voice.wav")).unwrap();
    let long = fs::read(stems.join("long_gate_voice.wav")).unwrap();
    let slow_attack = fs::read(stems.join("slow_attack_voice.wav")).unwrap();
    assert_ne!(
        short, long,
        "Gate/Release envelope curves remain independent"
    );
    assert_ne!(short, slow_attack, "Attack curves remain independent");
    assert_eq!(inspect_wav(&short).unwrap().frames, 24_000);

    let _ = fs::remove_file(project);
    let _ = fs::remove_file(output);
    let _ = fs::remove_file(profile);
    let _ = fs::remove_file(request);
    let _ = fs::remove_dir_all(stems);
}

#[test]
fn gm_percussion_release_extent_is_checked_at_resource_limit_boundary() {
    let (project, output) = paths();
    fs::write(&project, gm_percussion_envelope_fixture(280)).unwrap();
    let binary = env!("CARGO_BIN_EXE_functone");

    let at_boundary = Command::new(binary)
        .args([
            "project",
            "validate",
            project.to_str().unwrap(),
            "--profile",
            "large",
            "--limit",
            "cumulative_voice_graph_node_frames=74248",
            "--json",
        ])
        .output()
        .unwrap();
    assert!(
        at_boundary.status.success(),
        "{}",
        String::from_utf8_lossy(&at_boundary.stdout)
    );
    let report = String::from_utf8(at_boundary.stdout).unwrap();
    assert!(report.contains("\"id\":\"cumulative_voice_graph_node_frames\",\"unit\":\"node_frames\",\"used\":74248,\"limit\":74248"));
    assert!(report.contains("\"audio_rendered\":false"));

    let below_boundary = Command::new(binary)
        .args([
            "project",
            "validate",
            project.to_str().unwrap(),
            "--profile",
            "large",
            "--limit",
            "cumulative_voice_graph_node_frames=74247",
            "--json",
        ])
        .output()
        .unwrap();
    assert!(!below_boundary.status.success());
    let report = String::from_utf8(below_boundary.stdout).unwrap();
    assert!(report.contains("\"code\":\"resource_limit_exceeded\""));
    assert!(report.contains("\"resource\":\"cumulative_voice_graph_node_frames\""));
    assert!(!output.exists(), "validation must not create a WAV");

    let _ = fs::remove_file(project);
}

fn gm_percussion_envelope_fixture(release_frames: u64) -> String {
    GM_PERCUSSION_SEQUENCE_FIXTURE
        .replace(
            "\"frames\": { \"kind\": \"note_field\", \"field\": \"gate_frames\" }",
            &format!(
                "\"frames\": {{ \"kind\": \"note_field\", \"field\": \"gate_frames\" }}, \"envelope_attack_frames\": {{ \"kind\": \"literal\", \"value\": \"12\" }}, \"envelope_release_frames\": {{ \"kind\": \"literal\", \"value\": \"{release_frames}\" }}"
            ),
        )
        .replace(
            "\"frames\": { \"type\": { \"kind\": \"frame_count\" } }",
            "\"frames\": { \"type\": { \"kind\": \"frame_count\" } }, \"envelope_attack_frames\": { \"type\": { \"kind\": \"frame_count\" } }, \"envelope_release_frames\": { \"type\": { \"kind\": \"frame_count\" } }",
        )
}

#[test]
fn sequence_renderer_pans_each_mono_note_into_explicit_stereo_output() {
    let rendered = render_contents(MP4B_STEREO_DRUM_FIXTURE);
    let info = inspect_wav(&rendered).unwrap();
    assert_eq!(info.channels, 2);
    assert_eq!(info.frames, 138_000);
    let (audio, _, format) = decode_wav(&rendered).unwrap();
    assert_eq!(format, PcmFormat::Pcm24);
    let left = audio.channel(0).unwrap();
    let right = audio.channel(1).unwrap();
    assert!(left.iter().any(|sample| *sample != Sample::SILENCE));
    assert!(right.iter().any(|sample| *sample != Sample::SILENCE));
    assert_ne!(left, right);
    assert_eq!(render_contents(MP4B_STEREO_DRUM_FIXTURE), rendered);

    let hard_left = MP4B_STEREO_DRUM_FIXTURE
        .replace(
            "\"amplitude\": 0.9 }",
            "\"amplitude\": 0.9, \"pan\": -1.0 }",
        )
        .replace(
            "\"amplitude\": 0.76 }",
            "\"amplitude\": 0.76, \"pan\": -1.0 }",
        )
        .replace("\"pan\": -0.4", "\"pan\": -1.0")
        .replace("\"pan\": 0.6", "\"pan\": -1.0")
        .replace("\"pan\": -0.6", "\"pan\": -1.0")
        .replace("\"pan\": -0.3", "\"pan\": -1.0");
    let (hard_left_audio, _, _) = decode_wav(&render_contents(&hard_left)).unwrap();
    assert!(
        hard_left_audio
            .channel(0)
            .unwrap()
            .iter()
            .any(|sample| *sample != Sample::SILENCE)
    );
    assert!(
        hard_left_audio
            .channel(1)
            .unwrap()
            .iter()
            .all(|sample| *sample == Sample::SILENCE)
    );

    let centered = MP4B_STEREO_DRUM_FIXTURE
        .replace("\"amplitude\": 0.9 }", "\"amplitude\": 0.9, \"pan\": 0.0 }")
        .replace("\"pan\": -0.4", "\"pan\": 0.0")
        .replace("\"pan\": 0.6", "\"pan\": 0.0")
        .replace("\"pan\": -0.6", "\"pan\": 0.0")
        .replace("\"pan\": -0.3", "\"pan\": 0.0");
    let (centered_audio, _, _) = decode_wav(&render_contents(&centered)).unwrap();
    assert_eq!(
        centered_audio.channel(0).unwrap(),
        centered_audio.channel(1).unwrap()
    );

    let mono_pan = GM_PERCUSSION_SEQUENCE_FIXTURE
        .replace("\"amplitude\": 0.9", "\"amplitude\": 0.9, \"pan\": -0.5");
    let (failed, retained) = run_invalid(&mono_pan);
    assert!(!failed.status.success());
    assert_eq!(retained, b"existing-output-must-survive");

    for invalid in [
        MP4B_STEREO_DRUM_FIXTURE.replace("\"pan\": -0.4", "\"pan\": 1.01"),
        MP4B_STEREO_DRUM_FIXTURE.replace("\"pan\": -0.4", "\"pan\": \"left\""),
    ] {
        let (failed, retained) = run_invalid(&invalid);
        assert!(!failed.status.success());
        assert_eq!(retained, b"existing-output-must-survive");
    }
}

#[test]
fn invalid_preset_ids_and_gm_ranges_fail_without_truncating_output() {
    let invalids = [
        TWINKLE_GM_NYLON_FIXTURE.replace("\"value\": 25", "\"value\": 129"),
        GM_PERCUSSION_FIXTURE.replace("\"value\": 38", "\"value\": 82"),
        GAIN_FIXTURE
            .replace("\"op\": \"sine\"", "\"op\": \"source_preset\"")
            .replace(
                "\"frequency_hz\": { \"kind\": \"literal\", \"value\": 440.0 },",
                "\"preset_id\": { \"kind\": \"literal\", \"value\": \"missing_preset\" }, \"frequency_hz\": { \"kind\": \"literal\", \"value\": 440.0 },",
            )
            .replace("\"amplitude\": { \"kind\": \"literal\", \"value\": 0.8 },", ""),
        GAIN_FIXTURE
            .replace("\"op\": \"gain\"", "\"op\": \"effect_preset\"")
            .replace(
                "\"gain\": { \"kind\": \"literal\", \"value\": 0.5 }",
                "\"preset_id\": { \"kind\": \"literal\", \"value\": \"missing_effect\" }",
            ),
        GM_PERCUSSION_FIXTURE.replace("\"value\": 0.8", "\"value\": 2.0"),
    ];
    for project in invalids {
        let (result, retained) = run_invalid(&project);
        assert!(!result.status.success());
        assert!(!String::from_utf8_lossy(&result.stderr).trim().is_empty());
        assert_eq!(retained, b"existing-output-must-survive");
    }
}

#[test]
fn sequence_instance_cycles_fail_before_overwriting_output() {
    let cyclic = MULTI_PART_FIXTURE.replace("\"sequence\": \"phrase\"", "\"sequence\": \"song\"");
    let (result, retained) = run_invalid(&cyclic);
    assert!(!result.status.success());
    assert_eq!(retained, b"existing-output-must-survive");
    assert!(
        String::from_utf8_lossy(&result.stderr).contains("cycle"),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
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

#[test]
fn sequence_polyphony_envelope_tails_and_twinkle_are_rendered_deterministically() {
    let bytes = render_contents(TWINKLE_FIXTURE);
    let info = inspect_wav(&bytes).unwrap();
    assert_eq!(info.sample_rate, SampleRate::new(48_000).unwrap());
    assert_eq!(info.channels, 1);
    assert_eq!(info.frames, 770_401);
    assert_eq!(info.format, PcmFormat::Pcm24);
    assert_eq!(render_contents(TWINKLE_FIXTURE), bytes);

    let (decoded, rate, format) = decode_wav(&bytes).unwrap();
    assert_eq!(rate, SampleRate::new(48_000).unwrap());
    assert_eq!(format, PcmFormat::Pcm24);
    let samples = decoded.channel(0).unwrap();
    assert_eq!(samples.first(), Some(&Sample::SILENCE));
    assert_eq!(samples.last(), Some(&Sample::SILENCE));
    assert!(samples.iter().any(|sample| *sample != Sample::SILENCE));
    assert!(samples.iter().all(|sample| sample.to_f64().abs() < 1.0));
}

#[test]
fn multi_node_voice_graph_tracks_notes_and_is_independent_of_json_node_order() {
    let bytes = render_contents(ADDITIVE_VOICE_FIXTURE);
    let info = inspect_wav(&bytes).unwrap();
    assert_eq!(info.sample_rate, SampleRate::new(48_000).unwrap());
    assert_eq!(info.channels, 1);
    assert_eq!(info.frames, 96_001);
    assert_eq!(info.format, PcmFormat::Pcm24);
    let (decoded, _, _) = decode_wav(&bytes).unwrap();
    let samples = decoded.channel(0).unwrap();
    assert!(samples.iter().all(|sample| sample.to_f64().abs() < 1.0));
    for (start, frequency_hz) in [
        (0, 261.625_565),
        (24_000, 329.627_557),
        (48_000, 391.995_436),
        (72_000, 523.251_131),
    ] {
        let window = &samples[start + 1_000..start + 6_000];
        assert!(component_magnitude(window, frequency_hz) > 0.08);
        assert!(component_magnitude(window, 660.0) > 0.015);
    }
    let quieter = ADDITIVE_VOICE_FIXTURE.replacen("\"amplitude\": 0.16", "\"amplitude\": 0.08", 1);
    let quieter_bytes = render_contents(&quieter);
    let (quieter_audio, _, _) = decode_wav(&quieter_bytes).unwrap();
    let original_level = component_magnitude(&samples[1_000..6_000], 261.625_565);
    let quieter_level = component_magnitude(
        &quieter_audio.channel(0).unwrap()[1_000..6_000],
        261.625_565,
    );
    assert!((0.45..0.55).contains(&(quieter_level / original_level)));

    let reordered = reorder_voice_node_entries(ADDITIVE_VOICE_FIXTURE);
    assert_eq!(render_contents(&reordered), bytes);
    assert_eq!(render_contents(ADDITIVE_VOICE_FIXTURE), bytes);

    let cyclic = ADDITIVE_VOICE_FIXTURE.replace("\"node\": \"layer_gain\"", "\"node\": \"sum\"");
    let (result, retained) = run_invalid(&cyclic);
    assert!(!result.status.success());
    assert_eq!(retained, b"existing-output-must-survive");
}

#[test]
fn bach_prelude_voice_graph_fixture_renders_repeatably() {
    let bytes = render_contents(BACH_PRELUDE_FIXTURE);
    let info = inspect_wav(&bytes).unwrap();
    assert_eq!(info.sample_rate, SampleRate::new(48_000).unwrap());
    assert_eq!(info.channels, 1);
    assert_eq!(info.frames, 385_801);
    assert_eq!(info.format, PcmFormat::Pcm24);
    assert_eq!(render_contents(BACH_PRELUDE_FIXTURE), bytes);
}

#[test]
fn harmonic_stack_project_matches_runtime_and_is_repeatable() {
    let bytes = render_contents(HARMONIC_STACK_FIXTURE);
    let info = inspect_wav(&bytes).unwrap();
    let rate = SampleRate::new(48_000).unwrap();
    assert_eq!(info.sample_rate, rate);
    assert_eq!(info.channels, 1);
    assert_eq!(info.frames, 48_000);
    assert_eq!(info.format, PcmFormat::Pcm24);
    let expected = harmonic_stack(HarmonicStackSpec {
        frequency_hz: 440.0,
        partials: 12,
        rolloff: 1.0,
        decay_rate_per_second: 0.25,
        amplitude: Sample::from_f64(0.1).unwrap(),
        phase_cycles: 0.0,
        frames: FrameCount::new(48_000),
        sample_rate: rate,
    })
    .unwrap();
    let expected = encode_wav(&expected, rate, PcmFormat::Pcm24).unwrap();
    assert_eq!(bytes, expected);
    assert_eq!(bytes, render_contents(HARMONIC_STACK_FIXTURE));
}

#[test]
fn harmonic_stack_rejects_invalid_values_and_partial_frame_budget() {
    let invalids = [
        HARMONIC_STACK_FIXTURE.replace("\"value\": 440.0", "\"value\": 24000.0"),
        HARMONIC_STACK_FIXTURE.replace("\"value\": 12", "\"value\": 65"),
        HARMONIC_STACK_FIXTURE.replace("\"value\": 1.0", "\"value\": -1.0"),
        HARMONIC_STACK_FIXTURE.replace("\"value\": \"48000\"", "\"value\": \"8000001\""),
        HARMONIC_STACK_FIXTURE
            .replace("\"value\": 12", "\"value\": 5")
            .replace("\"value\": \"48000\"", "\"value\": \"8000000\""),
    ];
    for invalid in invalids {
        let (result, retained) = run_invalid(&invalid);
        assert!(!result.status.success());
        assert!(!String::from_utf8_lossy(&result.stderr).trim().is_empty());
        assert_eq!(retained, b"existing-output-must-survive");
    }
}

#[test]
fn harmonic_stack_voice_tracks_note_frequency_and_renders_sequence_repeatably() {
    let bytes = render_contents(HARMONIC_STACK_VOICE_FIXTURE);
    let info = inspect_wav(&bytes).unwrap();
    assert_eq!(info.sample_rate, SampleRate::new(48_000).unwrap());
    assert_eq!(info.channels, 1);
    assert_eq!(info.frames, 385_801);
    assert_eq!(info.format, PcmFormat::Pcm24);
    assert_eq!(bytes, render_contents(HARMONIC_STACK_VOICE_FIXTURE));

    let (audio, _, _) = decode_wav(&bytes).unwrap();
    let samples = audio.channel(0).unwrap();
    assert!(samples.iter().all(|sample| sample.to_f64().abs() < 1.0));
    for (start, frequency_hz) in [(18_000, 261.625_565), (24_000, 329.627_557)] {
        let window = &samples[start + 500..start + 5_500];
        assert!(
            component_magnitude(window, frequency_hz) > 0.035,
            "fundamental magnitude: {}",
            component_magnitude(window, frequency_hz)
        );
        let fundamental = component_magnitude(window, frequency_hz);
        let off_pitch = component_magnitude(window, frequency_hz + 25.0);
        assert!(
            fundamental > off_pitch * 2.0,
            "{frequency_hz}: {fundamental} vs {off_pitch}"
        );
        assert!(component_magnitude(window, frequency_hz * 2.0) > 0.012);
        assert!(component_magnitude(window, frequency_hz * 3.0) > 0.006);
    }
}

fn component_magnitude(samples: &[Sample], frequency_hz: f64) -> f64 {
    let rate = 48_000.0;
    let (real, imaginary) =
        samples
            .iter()
            .enumerate()
            .fold((0.0, 0.0), |(real, imaginary), (index, sample)| {
                let angle = std::f64::consts::TAU * frequency_hz * index as f64 / rate;
                (
                    real + sample.to_f64() * angle.cos(),
                    imaginary - sample.to_f64() * angle.sin(),
                )
            });
    2.0 * real.hypot(imaginary) / samples.len() as f64
}

fn reorder_voice_node_entries(input: &str) -> String {
    let voice_start = input.find("\"sine_voice\"").unwrap();
    let nodes_marker = input[voice_start..].find("\"nodes\": {").unwrap() + voice_start;
    let open = input[nodes_marker..].find('{').unwrap() + nodes_marker;
    let mut depth = 0_i32;
    let mut quoted = false;
    let mut escaped = false;
    let mut close = None;
    for (offset, byte) in input.as_bytes()[open..].iter().copied().enumerate() {
        if quoted {
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == b'"' {
                quoted = false;
            }
            continue;
        }
        match byte {
            b'"' => quoted = true,
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    close = Some(open + offset);
                    break;
                }
            }
            _ => {}
        }
    }
    let close = close.unwrap();
    let inner = &input[open + 1..close];
    let lines = inner.lines().collect::<Vec<_>>();
    let mut entries = Vec::<String>::new();
    let mut current = None::<Vec<&str>>;
    for line in lines {
        if line.starts_with("        \"") && line.ends_with("\": {") {
            if let Some(current) = current.take() {
                entries.push(current.join("\n"));
            }
            current = Some(vec![line]);
        } else if let Some(current) = &mut current {
            current.push(line);
        }
    }
    if let Some(current) = current {
        entries.push(current.join("\n"));
    }
    entries.reverse();
    let entries = entries
        .into_iter()
        .map(|entry| entry.trim_end().trim_end_matches(',').to_owned())
        .collect::<Vec<_>>();
    let body = entries.join(",\n");
    let replacement = format!("{{\n{body}\n      }}");
    format!("{}{}{}", &input[..open], replacement, &input[close + 1..])
}

#[test]
fn sequence_polyphony_preserves_rests_and_rejects_invalid_envelopes() {
    let fixture = short_polyphony_fixture();
    let bytes = render_contents(&fixture);
    let info = inspect_wav(&bytes).unwrap();
    assert_eq!(info.frames, 96_001);
    let (decoded, _, _) = decode_wav(&bytes).unwrap();
    let samples = decoded.channel(0).unwrap();
    assert_eq!(bytes, expected_short_polyphony());
    assert!(
        samples[24_000..36_000]
            .iter()
            .any(|sample| *sample != Sample::SILENCE)
    );
    assert!(
        samples[48_000..72_000]
            .iter()
            .all(|sample| *sample == Sample::SILENCE)
    );
    assert!(
        samples[72_000..]
            .iter()
            .any(|sample| *sample != Sample::SILENCE)
    );
    assert_eq!(samples[0], Sample::SILENCE);
    let tuning = functone_seq::Tuning::equal_divisions(440.0, 69, 2.0, 12).unwrap();
    let un_enveloped = sine(SineSpec {
        frequency_hz: tuning.frequency_for_degree(60).unwrap(),
        amplitude: Sample::from_f64(0.3).unwrap(),
        frames: FrameCount::new(240),
        sample_rate: SampleRate::new(48_000).unwrap(),
        phase_cycles: 0.0,
    })
    .unwrap();
    assert!(samples[1].to_f64().abs() < un_enveloped.channel(0).unwrap()[1].to_f64().abs());
    assert!(
        samples[45_600..48_000]
            .iter()
            .any(|sample| *sample != Sample::SILENCE)
    );
    assert!(samples[47_999].to_f64().abs() < 0.001);

    let louder = fixture.replacen("\"amplitude\": 0.2", "\"amplitude\": 0.4", 1);
    let louder_bytes = render_contents(&louder);
    let (louder_decoded, _, _) = decode_wav(&louder_bytes).unwrap();
    let original_peak = samples[40_000..45_000]
        .iter()
        .map(|sample| sample.to_f64().abs())
        .fold(0.0_f64, f64::max);
    let louder_peak = louder_decoded.channel(0).unwrap()[40_000..45_000]
        .iter()
        .map(|sample| sample.to_f64().abs())
        .fold(0.0_f64, f64::max);
    assert!(louder_peak > original_peak * 1.9);

    let invalid_zero_attack = fixture.replacen("\"value\": \"240\"", "\"value\": \"0\"", 1);
    let (result, retained) = run_invalid(&invalid_zero_attack);
    assert!(!result.status.success());
    assert_eq!(retained, b"existing-output-must-survive");

    let invalid_attack = fixture.replace("\"value\": \"240\"", "\"value\": \"30000\"");
    let (result, retained) = run_invalid(&invalid_attack);
    assert!(!result.status.success());
    assert_eq!(retained, b"existing-output-must-survive");
}

fn short_polyphony_fixture() -> String {
    let mut fixture = TWINKLE_FIXTURE.to_owned();
    fixture = fixture.replace("\"length\": \"32/1\"", "\"length\": \"4/1\"");
    let notes_start = fixture.find("\"notes\": [").unwrap() + "\"notes\": [".len();
    let notes_end = fixture[notes_start..].find("\n      ]").unwrap() + notes_start;
    fixture.replace_range(
        notes_start..notes_end,
        r#"
        { "id": "long", "start": "0/1", "duration": "2/1", "gate": "3/2", "pitch": { "kind": "degree", "value": "60" }, "amplitude": 0.3 },
        { "id": "overlap", "start": "1/1", "duration": "1/1", "gate": "9/10", "pitch": { "kind": "degree", "value": "64" }, "amplitude": 0.2 },
        { "id": "after-rest", "start": "3/1", "duration": "1/1", "gate": "9/10", "pitch": { "kind": "degree", "value": "67" }, "amplitude": 0.2 }
"#,
    );
    fixture
}

fn expected_short_polyphony() -> Vec<u8> {
    use functone_seq::{BeatDuration, BeatPosition, Bpm, NoteEvent, NoteSequence, Pitch, Rational};

    let rate = SampleRate::new(48_000).unwrap();
    let tuning = functone_seq::Tuning::equal_divisions(440.0, 69, 2.0, 12).unwrap();
    let tempo = functone_seq::TempoMap::new(
        rate,
        Bpm::new(Rational::new(120, 1).unwrap()).unwrap(),
        Vec::new(),
    )
    .unwrap();
    let notes = [
        (0, 2, Rational::new(3, 2).unwrap(), 60, 0.3),
        (1, 1, Rational::new(9, 10).unwrap(), 64, 0.2),
        (3, 1, Rational::new(9, 10).unwrap(), 67, 0.2),
    ]
    .into_iter()
    .map(|(start, duration, gate, degree, amplitude)| {
        NoteEvent::new(
            BeatPosition::new(Rational::new(start, 1).unwrap()),
            BeatDuration::new(Rational::new(duration, 1).unwrap()).unwrap(),
            BeatDuration::new(gate).unwrap(),
            Pitch::ScaleDegree(degree),
            amplitude,
        )
        .unwrap()
    })
    .collect();
    let rendered = NoteSequence::new(notes)
        .render_with(&tempo, &tuning, 1, |plan| {
            let gate_frames = plan.gate_duration_frames().get();
            let frames = FrameCount::new(gate_frames + 2_401);
            let raw = sine(SineSpec {
                frequency_hz: plan.frequency_hz,
                amplitude: Sample::from_f64(plan.amplitude).unwrap(),
                frames,
                sample_rate: rate,
                phase_cycles: 0.0,
            })
            .unwrap();
            let gate_end = i64::try_from(gate_frames).unwrap();
            let envelope = ControlSignal::curve(
                Envelope::new(vec![
                    ControlPoint {
                        position: FramePosition::new(0),
                        value: 0.0,
                        interpolation: Interpolation::Linear,
                    },
                    ControlPoint {
                        position: FramePosition::new(240),
                        value: 1.0,
                        interpolation: Interpolation::Linear,
                    },
                    ControlPoint {
                        position: FramePosition::new(gate_end),
                        value: 1.0,
                        interpolation: Interpolation::Linear,
                    },
                    ControlPoint {
                        position: FramePosition::new(gate_end + 2_400),
                        value: 0.0,
                        interpolation: Interpolation::Linear,
                    },
                ])
                .unwrap(),
            );
            let audio = control_gain(&raw, FramePosition::new(0), &envelope).unwrap();
            Ok::<_, String>(functone_seq::RenderedVoice {
                audio: PositionedAudio::new(FramePosition::new(0), audio).unwrap(),
                reproducibility: Reproducibility::Pure,
            })
        })
        .unwrap();
    encode_wav(rendered.audio.buffer(), rate, PcmFormat::Pcm24).unwrap()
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
            "\"changes\": []",
            "\"changes\": [{\"at\":\"2/1\",\"bpm\":\"90/1\"},{\"at\":\"1/1\",\"bpm\":\"100/1\"}]",
        ),
        SCALE_FIXTURE.replace(
            "\"changes\": []",
            "\"changes\": [{\"at\":\"2/1\",\"bpm\":\"0/1\"}]",
        ),
        SCALE_FIXTURE.replace(
            "\"changes\": []",
            "\"changes\": [{\"at\":\"2/1\",\"bpm\":\"90/1\"},{\"at\":\"2/1\",\"bpm\":\"100/1\"}]",
        ),
        SCALE_FIXTURE.replace(
            "\"changes\": []",
            "\"changes\": [{\"at\":\"2/1\",\"bpm\":\"1/1000000000\"}]",
        ),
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

#[test]
fn per_note_sine_pitch_curve_is_deterministic_ranged_and_strictly_validated() {
    let (project, output) = paths();
    fs::write(&project, SINE_PITCH_CURVE_EXAMPLE).unwrap();
    let validation = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args(["project", "validate", project.to_str().unwrap(), "--json"])
        .output()
        .unwrap();
    assert!(
        validation.status.success(),
        "{}",
        String::from_utf8_lossy(&validation.stderr)
    );
    let timeline = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args([
            "project",
            "timeline",
            project.to_str().unwrap(),
            "--all",
            "--json",
        ])
        .output()
        .unwrap();
    assert!(
        timeline.status.success(),
        "{}",
        String::from_utf8_lossy(&timeline.stderr)
    );
    let timeline = String::from_utf8(timeline.stdout).unwrap();
    assert!(timeline.contains("\"note_id\":\"bent_c4\""));
    assert!(timeline.contains("\"note_id\":\"independent_d4_bend\""));
    // The half-beat note is swung to 2/3 beat (16,000 frames), overlapping
    // the first curve note while keeping an independent curve of its own.
    assert!(timeline.contains("\"effective_start_beat\":\"2/3\",\"duration_beats\":\"1/1\",\"gate_beats\":\"2/3\",\"start_frame\":16000"));
    let first = run(&project, &output);
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    let whole = fs::read(&output).unwrap();
    let (whole_audio, rate, format) = decode_wav(&whole).unwrap();
    assert_eq!(rate, SampleRate::new(48_000).unwrap());
    assert_eq!(format, PcmFormat::Pcm24);
    assert_eq!(whole_audio.frame_count(), 288_000);

    let second = run(&project, &output);
    assert!(
        second.status.success(),
        "{}",
        String::from_utf8_lossy(&second.stderr)
    );
    assert_eq!(fs::read(&output).unwrap(), whole);

    let range = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args([
            "project",
            "render",
            project.to_str().unwrap(),
            "--graph",
            "main",
            "--output",
            "audio",
            "--range",
            "6000f:24000f",
            "-o",
            output.with_extension("range.wav").to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        range.status.success(),
        "{}",
        String::from_utf8_lossy(&range.stderr)
    );
    let (ranged, _, _) =
        decode_wav(&fs::read(output.with_extension("range.wav")).unwrap()).unwrap();
    assert_eq!(ranged.frame_count(), 18_000);
    assert_eq!(
        ranged.channel(0).unwrap(),
        &whole_audio.channel(0).unwrap()[6_000..24_000]
    );

    let altered_curve = SINE_PITCH_CURVE_EXAMPLE.replace("1.0594630943592953", "1.1");
    assert_ne!(render_contents(&altered_curve), whole);

    let invalids = [
        SINE_PITCH_CURVE_EXAMPLE.replace(
            "\"at_gate_fraction\": \"0/1\"",
            "\"at_gate_fraction\": \"1/4\"",
        ),
        SINE_PITCH_CURVE_EXAMPLE.replace(
            "\"at_gate_fraction\": \"1/3\"",
            "\"at_gate_fraction\": \"2/3\"",
        ),
        SINE_PITCH_CURVE_EXAMPLE.replace("\"ratio\": 1.0", "\"ratio\": 0.0"),
        SINE_PITCH_CURVE_EXAMPLE.replace(
            "\"at_gate_fraction\": \"1/3\"",
            "\"at_gate_fraction\": \"1/100000\"",
        ),
        SINE_PITCH_CURVE_EXAMPLE.replace(
            "\"kind\": \"note_field\", \"field\": \"frequency_hz\"",
            "\"kind\": \"literal\", \"value\": 440.0",
        ),
        SINE_PITCH_CURVE_EXAMPLE.replace(
            "\"kind\": \"degree\", \"value\": \"60\"",
            "\"kind\": \"gm_percussion\", \"value\": 36",
        ),
        SINE_PITCH_CURVE_EXAMPLE.replace("\"ratio\": 1.0594630943592953", "\"ratio\": 200.0"),
    ];
    for invalid in invalids {
        let (result, retained) = run_invalid(&invalid);
        assert!(!result.status.success(), "unexpected acceptance: {invalid}");
        assert!(!String::from_utf8_lossy(&result.stderr).trim().is_empty());
        assert_eq!(retained, b"existing-output-must-survive");
    }
    let _ = fs::remove_file(project);
    let _ = fs::remove_file(&output);
    let _ = fs::remove_file(output.with_extension("range.wav"));
}

#[test]
fn per_note_oscillator_pitch_curves_cover_all_waveforms_and_match_exact_ranges() {
    let (project, output) = paths();
    fs::write(&project, OSCILLATOR_PITCH_CURVES_EXAMPLE).unwrap();
    let validation = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args(["project", "validate", project.to_str().unwrap(), "--json"])
        .output()
        .unwrap();
    assert!(
        validation.status.success(),
        "{}",
        String::from_utf8_lossy(&validation.stderr)
    );

    let mut hashes = Vec::new();
    for output_id in ["audio", "square", "sawtooth", "pulse"] {
        let wav = output.with_file_name(format!("oscillator-{output_id}.wav"));
        let rendered = Command::new(env!("CARGO_BIN_EXE_functone"))
            .args([
                "project",
                "render",
                project.to_str().unwrap(),
                "--output",
                output_id,
                "-o",
                wav.to_str().unwrap(),
            ])
            .output()
            .unwrap();
        assert!(
            rendered.status.success(),
            "{output_id}: {}",
            String::from_utf8_lossy(&rendered.stderr)
        );
        let whole_bytes = fs::read(&wav).unwrap();
        let (whole, sample_rate, format) = decode_wav(&whole_bytes).unwrap();
        assert_eq!(sample_rate, SampleRate::new(48_000).unwrap());
        assert_eq!(format, PcmFormat::Pcm24);
        assert_eq!(whole.frame_count(), 288_000);
        hashes.push(functone_core::content_hash(&whole, sample_rate));

        let repeated = Command::new(env!("CARGO_BIN_EXE_functone"))
            .args([
                "project",
                "render",
                project.to_str().unwrap(),
                "--output",
                output_id,
                "-o",
                wav.to_str().unwrap(),
            ])
            .output()
            .unwrap();
        assert!(repeated.status.success());
        assert_eq!(fs::read(&wav).unwrap(), whole_bytes);

        let range_path = wav.with_extension("range.wav");
        let range = Command::new(env!("CARGO_BIN_EXE_functone"))
            .args([
                "project",
                "render",
                project.to_str().unwrap(),
                "--output",
                output_id,
                "--range",
                "6000f:24000f",
                "-o",
                range_path.to_str().unwrap(),
            ])
            .output()
            .unwrap();
        assert!(range.status.success());
        let (ranged, _, _) = decode_wav(&fs::read(&range_path).unwrap()).unwrap();
        assert_eq!(
            ranged.channel(0).unwrap(),
            &whole.channel(0).unwrap()[6_000..24_000]
        );
        let _ = fs::remove_file(wav);
        let _ = fs::remove_file(range_path);
    }
    assert_eq!(hashes.len(), 4);
    assert!(hashes.windows(2).all(|pair| pair[0] != pair[1]));

    let fixed_frequency = OSCILLATOR_PITCH_CURVES_EXAMPLE.replace(
        "\"kind\": \"note_field\",\n                \"field\": \"frequency_hz\"",
        "\"kind\": \"literal\",\n                \"value\": 440.0",
    );
    let (result, retained) = run_invalid(&fixed_frequency);
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("Note Field `frequency_hz`"));
    assert_eq!(retained, b"existing-output-must-survive");

    let nyquist = OSCILLATOR_PITCH_CURVES_EXAMPLE
        .replace("\"ratio\": 1.0594630943592953", "\"ratio\": 200.0");
    let (result, retained) = run_invalid(&nyquist);
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("outside (0, Nyquist)"));
    assert_eq!(retained, b"existing-output-must-survive");

    let unresolved_frequency = OSCILLATOR_PITCH_CURVES_EXAMPLE.replace(
        "\"reference_hz\": 440.0",
        "\"reference_hz\": 0.00000000000000000001",
    );
    let (result, retained) = run_invalid(&unresolved_frequency);
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("phase accumulator resolution"));
    assert_eq!(retained, b"existing-output-must-survive");

    let _ = fs::remove_file(project);
    let _ = fs::remove_file(output);
}

#[test]
fn pitch_curve_voice_graph_can_mix_note_frequency_sine_oscillator_and_harmonic_stack_sources() {
    let (project, output) = paths();
    fs::write(&project, PITCH_CURVE_MIXED_FREQUENCY_SOURCES).unwrap();
    let first = run(&project, &output);
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    let bytes = fs::read(&output).unwrap();
    let (whole, rate, format) = decode_wav(&bytes).unwrap();
    assert_eq!(rate, SampleRate::new(48_000).unwrap());
    assert_eq!(format, PcmFormat::Pcm24);
    let second = run(&project, &output);
    assert!(second.status.success());
    assert_eq!(fs::read(&output).unwrap(), bytes);

    let range_path = output.with_extension("mixed-range.wav");
    let range = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args([
            "project",
            "render",
            project.to_str().unwrap(),
            "--range",
            "6000f:24000f",
            "-o",
            range_path.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(range.status.success());
    let (ranged, _, _) = decode_wav(&fs::read(&range_path).unwrap()).unwrap();
    assert_eq!(
        ranged.channel(0).unwrap(),
        &whole.channel(0).unwrap()[6_000..24_000]
    );

    let _ = fs::remove_file(project);
    let _ = fs::remove_file(output);
    let _ = fs::remove_file(range_path);
}

#[test]
fn harmonic_stack_pitch_curve_is_deterministic_nyquist_safe_and_exactly_ranged() {
    let (project, output) = paths();
    fs::write(&project, HARMONIC_STACK_PITCH_CURVE_EXAMPLE).unwrap();
    let validation = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args(["project", "validate", project.to_str().unwrap(), "--json"])
        .output()
        .unwrap();
    assert!(
        validation.status.success(),
        "{}",
        String::from_utf8_lossy(&validation.stderr)
    );
    let report = String::from_utf8(validation.stdout).unwrap();
    assert!(report.contains("\"valid\":true"));
    assert!(report.contains("\"audio_rendered\":false"));
    assert!(report.contains("\"harmonic_stack_partial_frames\":3379328"));

    let first = run(&project, &output);
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    let bytes = fs::read(&output).unwrap();
    let (whole, sample_rate, format) = decode_wav(&bytes).unwrap();
    assert_eq!(sample_rate, SampleRate::new(48_000).unwrap());
    assert_eq!(format, PcmFormat::Pcm24);
    assert_eq!(whole.frame_count(), 96_000);
    assert!(
        whole
            .channel(0)
            .unwrap()
            .iter()
            .any(|sample| *sample != Sample::SILENCE)
    );

    let repeated = run(&project, &output);
    assert!(repeated.status.success());
    assert_eq!(fs::read(&output).unwrap(), bytes);

    let range_path = output.with_extension("range.wav");
    let range = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args([
            "project",
            "render",
            project.to_str().unwrap(),
            "--range",
            "6000f:24000f",
            "-o",
            range_path.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(range.status.success());
    let (ranged, _, _) = decode_wav(&fs::read(&range_path).unwrap()).unwrap();
    assert_eq!(
        ranged.channel(0).unwrap(),
        &whole.channel(0).unwrap()[6_000..24_000]
    );

    let boundary_path = output.with_extension("resource-boundary.wav");
    let boundary = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args([
            "project",
            "render",
            project.to_str().unwrap(),
            "--limit",
            "harmonic_stack_partial_frames=3379328",
            "-o",
            boundary_path.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(boundary.status.success());
    assert_eq!(fs::read(&boundary_path).unwrap(), bytes);
    let over_limit_path = output.with_extension("over-resource-limit.wav");
    fs::write(&over_limit_path, b"existing-output-must-survive").unwrap();
    let over_limit = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args([
            "project",
            "render",
            project.to_str().unwrap(),
            "--limit",
            "harmonic_stack_partial_frames=3379327",
            "-o",
            over_limit_path.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(!over_limit.status.success());
    assert!(
        String::from_utf8_lossy(&over_limit.stderr)
            .contains("harmonic_stack_partial_frames requires 3379328 (limit 3379327)")
    );
    assert_eq!(
        fs::read(&over_limit_path).unwrap(),
        b"existing-output-must-survive"
    );

    let nyquist = HARMONIC_STACK_PITCH_CURVE_EXAMPLE.replace("\"ratio\": 1.5", "\"ratio\": 200.0");
    let (invalid, retained) = run_invalid(&nyquist);
    assert!(!invalid.status.success());
    assert!(String::from_utf8_lossy(&invalid.stderr).contains("outside (0, Nyquist)"));
    assert_eq!(retained, b"existing-output-must-survive");

    let fixed_frequency = HARMONIC_STACK_PITCH_CURVE_EXAMPLE.replace(
        "\"kind\": \"note_field\",\n                \"field\": \"frequency_hz\"",
        "\"kind\": \"literal\",\n                \"value\": 440.0",
    );
    let (unsupported, retained) = run_invalid(&fixed_frequency);
    assert!(!unsupported.status.success());
    assert!(String::from_utf8_lossy(&unsupported.stderr).contains("Note Field `frequency_hz`"));
    assert_eq!(retained, b"existing-output-must-survive");

    for path in [project, output, range_path, boundary_path, over_limit_path] {
        let _ = fs::remove_file(path);
    }
}

#[test]
fn gm_synth_bass_1_pitch_curve_is_deterministic_cached_by_curve_and_resource_accounted() {
    let (project, output) = paths();
    fs::write(&project, GM_SYNTH_BASS_PITCH_CURVE_EXAMPLE).unwrap();
    let validation = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args(["project", "validate", project.to_str().unwrap(), "--json"])
        .output()
        .unwrap();
    assert!(
        validation.status.success(),
        "{}",
        String::from_utf8_lossy(&validation.stderr)
    );
    let report = String::from_utf8(validation.stdout).unwrap();
    assert!(report.contains("\"valid\":true"));
    assert!(report.contains("\"audio_rendered\":false"));
    assert!(report.contains("\"expanded_notes\":3"));
    assert!(report.contains("\"harmonic_stack_partial_frames\":1267248"));

    let first = run(&project, &output);
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    let bytes = fs::read(&output).unwrap();
    let (whole, rate, format) = decode_wav(&bytes).unwrap();
    assert_eq!(rate, SampleRate::new(48_000).unwrap());
    assert_eq!(format, PcmFormat::Pcm24);
    assert_eq!(whole.frame_count(), 192_000);
    assert!(
        whole
            .channel(0)
            .unwrap()
            .iter()
            .any(|sample| *sample != Sample::SILENCE)
    );
    let repeated = run(&project, &output);
    assert!(repeated.status.success());
    assert_eq!(fs::read(&output).unwrap(), bytes);

    #[cfg(feature = "render-profiling")]
    {
        let profile_path = output.with_extension("gm-pitch-profile.json");
        let profiled_output = output.with_extension("gm-pitch-profile.wav");
        let mut render = Command::new(env!("CARGO_BIN_EXE_functone"));
        render.args([
            "project",
            "render",
            project.to_str().unwrap(),
            "--json",
            "-o",
            profiled_output.to_str().unwrap(),
        ]);
        render.env("FUNCTONE_PROFILE_PATH", &profile_path);
        let profiled = render.output().unwrap();
        assert!(
            profiled.status.success(),
            "{}",
            String::from_utf8_lossy(&profiled.stderr)
        );
        let profile = fs::read_to_string(&profile_path).unwrap();
        assert!(
            profile.contains("\"name\":\"gm_source_melodic_hits\",\"calls\":1,\"units\":1"),
            "identical repeated curves should hit the GM Source Cache: {profile}"
        );
        assert!(
            profile.contains("\"name\":\"gm_source_melodic_misses\",\"calls\":1,\"units\":2"),
            "the repeated transposed curve should miss while the duplicate curve hits: {profile}"
        );
        assert_eq!(fs::read(&profiled_output).unwrap(), bytes);
        let _ = fs::remove_file(profile_path);
        let _ = fs::remove_file(profiled_output);
    }

    let range_path = output.with_extension("pitch-curve-range.wav");
    let range = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args([
            "project",
            "render",
            project.to_str().unwrap(),
            "--range",
            "36000f:84000f",
            "-o",
            range_path.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        range.status.success(),
        "{}",
        String::from_utf8_lossy(&range.stderr)
    );
    let (ranged, _, _) = decode_wav(&fs::read(&range_path).unwrap()).unwrap();
    assert_eq!(
        ranged.channel(0).unwrap(),
        &whole.channel(0).unwrap()[36_000..84_000]
    );

    let exact_limit_path = output.with_extension("pitch-curve-limit.wav");
    let exact_limit = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args([
            "project",
            "render",
            project.to_str().unwrap(),
            "--limit",
            "harmonic_stack_partial_frames=1267248",
            "-o",
            exact_limit_path.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        exact_limit.status.success(),
        "{}",
        String::from_utf8_lossy(&exact_limit.stderr)
    );
    assert_eq!(fs::read(&exact_limit_path).unwrap(), bytes);
    let over_limit_path = output.with_extension("pitch-curve-over-limit.wav");
    fs::write(&over_limit_path, b"preserve-on-resource-failure").unwrap();
    let over_limit = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args([
            "project",
            "render",
            project.to_str().unwrap(),
            "--limit",
            "harmonic_stack_partial_frames=1267247",
            "-o",
            over_limit_path.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(!over_limit.status.success());
    assert!(
        String::from_utf8_lossy(&over_limit.stderr)
            .contains("harmonic_stack_partial_frames requires 1267248 (limit 1267247)")
    );
    assert_eq!(
        fs::read(&over_limit_path).unwrap(),
        b"preserve-on-resource-failure"
    );

    let unsupported =
        GM_SYNTH_BASS_PITCH_CURVE_EXAMPLE.replace("\"value\": 39\n", "\"value\": 38\n");
    let (unsupported, retained) = run_invalid(&unsupported);
    assert!(!unsupported.status.success());
    assert!(
        String::from_utf8_lossy(&unsupported.stderr)
            .contains("Pitch Curve is not supported by GM Instrument Program 38")
    );
    assert_eq!(retained, b"existing-output-must-survive");

    let nyquist = GM_SYNTH_BASS_PITCH_CURVE_EXAMPLE.replace("\"ratio\": 1.5", "\"ratio\": 200.0");
    let (invalid_frequency, retained) = run_invalid(&nyquist);
    assert!(!invalid_frequency.status.success());
    assert!(
        String::from_utf8_lossy(&invalid_frequency.stderr)
            .contains("Pitch Curve frequency is outside (0, Nyquist)")
    );
    assert_eq!(retained, b"existing-output-must-survive");

    for path in [
        project,
        output,
        range_path,
        exact_limit_path,
        over_limit_path,
    ] {
        let _ = fs::remove_file(path);
    }
}

#[test]
fn five_formant_vowel_pitch_curves_render_deterministically_and_reject_other_presets() {
    let (project, output) = paths();
    fs::write(&project, FORMANT_VOWEL_PITCH_CURVES_EXAMPLE).unwrap();
    let validation = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args(["project", "validate", project.to_str().unwrap(), "--json"])
        .output()
        .unwrap();
    assert!(
        validation.status.success(),
        "{}",
        String::from_utf8_lossy(&validation.stderr)
    );
    let report = String::from_utf8(validation.stdout).unwrap();
    assert!(report.contains("\"valid\":true"));
    assert!(report.contains("\"audio_rendered\":false"));
    assert!(report.contains("\"expanded_notes\":6"));

    let first = run(&project, &output);
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    let bytes = fs::read(&output).unwrap();
    let (whole, rate, format) = decode_wav(&bytes).unwrap();
    assert_eq!(rate, SampleRate::new(48_000).unwrap());
    assert_eq!(format, PcmFormat::Pcm24);
    assert_eq!(whole.channel_count(), 1);
    assert_eq!(whole.frame_count(), 168_000);
    assert!(
        whole
            .channel(0)
            .unwrap()
            .iter()
            .any(|sample| *sample != Sample::SILENCE)
    );
    let repeated = run(&project, &output);
    assert!(repeated.status.success());
    assert_eq!(fs::read(&output).unwrap(), bytes);

    // The shared NoteField-controlled FormantSynth lowering also handles the
    // IPA catalog source while retaining its per-Note F0 curve.
    let ipa_project = FORMANT_VOWEL_PITCH_CURVES_EXAMPLE.replace(
        "\"value\": \"formant_vowel_a\"",
        "\"value\": \"ipa_vowel_schwa\"",
    );
    fs::write(&project, &ipa_project).unwrap();
    let ipa_validation = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args(["project", "validate", project.to_str().unwrap(), "--json"])
        .output()
        .unwrap();
    assert!(
        ipa_validation.status.success(),
        "{}",
        String::from_utf8_lossy(&ipa_validation.stderr)
    );
    assert!(String::from_utf8_lossy(&ipa_validation.stdout).contains("\"valid\":true"));
    assert!(run(&project, &output).status.success());
    let ipa_render = fs::read(&output).unwrap();
    let (ipa_whole, _, _) = decode_wav(&ipa_render).unwrap();
    let repeat = output.with_extension("ipa-repeat.wav");
    assert!(run(&project, &repeat).status.success());
    assert_eq!(ipa_render, fs::read(&repeat).unwrap());

    let range_path = output.with_extension("formant-pitch-range.wav");
    let range = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args([
            "project",
            "render",
            project.to_str().unwrap(),
            "--range",
            "12000f:156000f",
            "-o",
            range_path.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        range.status.success(),
        "{}",
        String::from_utf8_lossy(&range.stderr)
    );
    let (ranged, _, _) = decode_wav(&fs::read(&range_path).unwrap()).unwrap();
    assert_eq!(
        ranged.channel(0).unwrap(),
        &ipa_whole.channel(0).unwrap()[12_000..156_000]
    );

    let unsupported = FORMANT_VOWEL_PITCH_CURVES_EXAMPLE.replace(
        "\"value\": \"formant_vowel_a\"",
        "\"value\": \"glottal_lf_modal\"",
    );
    let (unsupported, retained) = run_invalid(&unsupported);
    assert!(!unsupported.status.success());
    assert!(
        String::from_utf8_lossy(&unsupported.stderr)
            .contains("Pitch Curve is not supported by Source Preset `glottal_lf_modal`")
    );
    assert_eq!(retained, b"existing-output-must-survive");

    let nyquist = FORMANT_VOWEL_PITCH_CURVES_EXAMPLE.replace("\"ratio\": 1.16", "\"ratio\": 240.0");
    let (invalid_frequency, retained) = run_invalid(&nyquist);
    assert!(!invalid_frequency.status.success());
    assert!(String::from_utf8_lossy(&invalid_frequency.stderr).contains("outside (0, Nyquist)"));
    assert_eq!(retained, b"existing-output-must-survive");

    let _ = fs::remove_file(project);
    let _ = fs::remove_file(output);
    let _ = fs::remove_file(range_path);
    let _ = fs::remove_file(repeat);
}

#[test]
fn ipa_diphthong_formant_curves_example_validates_and_renders_deterministically() {
    let (project, output) = paths();
    fs::write(&project, IPA_DIPHTHONG_FORMANT_CURVES_EXAMPLE).unwrap();
    let validation = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args([
            "project",
            "validate",
            project.to_str().unwrap(),
            "--profile",
            "standard",
            "--json",
        ])
        .output()
        .unwrap();
    assert!(
        validation.status.success(),
        "{}",
        String::from_utf8_lossy(&validation.stderr)
    );
    let report = String::from_utf8(validation.stdout).unwrap();
    assert!(report.contains("\"valid\":true"));
    assert!(report.contains("\"expanded_notes\":5"));
    let first = run(&project, &output);
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    let bytes = fs::read(&output).unwrap();
    let generated = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args([
            "presets",
            "formant-curve",
            "--from",
            "source:ipa_vowel_script_a",
            "--to",
            "source:ipa_vowel_small_i",
            "--json",
        ])
        .output()
        .unwrap();
    assert!(generated.status.success());
    let generated_project = project.with_extension("generated.json");
    fs::write(
        &generated_project,
        replace_first_formant_curve(
            IPA_DIPHTHONG_FORMANT_CURVES_EXAMPLE,
            std::str::from_utf8(&generated.stdout).unwrap().trim(),
        ),
    )
    .unwrap();
    let generated_output = output.with_extension("generated.wav");
    let generated_render = run(&generated_project, &generated_output);
    assert!(
        generated_render.status.success(),
        "{}",
        String::from_utf8_lossy(&generated_render.stderr)
    );
    assert_eq!(bytes, fs::read(&generated_output).unwrap());
    let (audio, rate, format) = decode_wav(&bytes).unwrap();
    assert_eq!(rate, SampleRate::new(48_000).unwrap());
    assert_eq!(format, PcmFormat::Pcm24);
    assert_eq!(audio.channel_count(), 1);
    assert_eq!(audio.frame_count(), 120_000);
    assert!(
        audio
            .channel(0)
            .unwrap()
            .iter()
            .any(|sample| *sample != Sample::SILENCE)
    );
    let repeat = output.with_extension("repeat.wav");
    let repeated = run(&project, &repeat);
    assert!(repeated.status.success());
    assert_eq!(bytes, fs::read(&repeat).unwrap());
    let range = output.with_extension("range.wav");
    let ranged = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args([
            "project",
            "render",
            project.to_str().unwrap(),
            "--range",
            "12000f:108000f",
            "-o",
            range.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        ranged.status.success(),
        "{}",
        String::from_utf8_lossy(&ranged.stderr)
    );
    let (cropped, _, _) = decode_wav(&fs::read(&range).unwrap()).unwrap();
    for channel in 0..audio.channel_count() {
        assert_eq!(
            cropped.channel(channel).unwrap(),
            &audio.channel(channel).unwrap()[12_000..108_000]
        );
    }
    for path in [
        project,
        generated_project,
        output,
        generated_output,
        repeat,
        range,
    ] {
        let _ = fs::remove_file(path);
    }
}

#[test]
fn ipa_vocalise_arrangement_validates_renders_and_crops_exactly() {
    let (project, output) = paths();
    fs::write(&project, IPA_VOCALISE_FORMANT_ARRANGEMENT).unwrap();
    let validation = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args([
            "project",
            "validate",
            project.to_str().unwrap(),
            "--profile",
            "standard",
            "--json",
        ])
        .output()
        .unwrap();
    assert!(
        validation.status.success(),
        "{}",
        String::from_utf8_lossy(&validation.stderr)
    );
    let report = String::from_utf8(validation.stdout).unwrap();
    assert!(report.contains("\"valid\":true"));
    assert!(report.contains("\"resource_profile\":\"standard\""));
    assert!(report.contains("\"id\":\"expanded_notes\",\"unit\":\"notes\",\"used\":48"));
    assert!(
        report.contains("\"id\":\"formant_frames\",\"unit\":\"formant_frames\",\"used\":2678472")
    );

    let first = run(&project, &output);
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    let bytes = fs::read(&output).unwrap();
    let repeat = output.with_extension("repeat.wav");
    assert!(run(&project, &repeat).status.success());
    assert_eq!(bytes, fs::read(&repeat).unwrap());
    let (audio, rate, format) = decode_wav(&bytes).unwrap();
    assert_eq!(rate, SampleRate::new(48_000).unwrap());
    assert_eq!(format, PcmFormat::Pcm24);
    assert_eq!(audio.channel_count(), 2);
    assert_eq!(audio.frame_count(), 843_601);
    assert!((0..audio.channel_count()).any(|channel| {
        audio
            .channel(channel)
            .unwrap()
            .iter()
            .any(|sample| *sample != Sample::SILENCE)
    }));

    let range = output.with_extension("range.wav");
    let ranged = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args([
            "project",
            "render",
            project.to_str().unwrap(),
            "--range",
            "6s:10s",
            "-o",
            range.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        ranged.status.success(),
        "{}",
        String::from_utf8_lossy(&ranged.stderr)
    );
    let (cropped, _, _) = decode_wav(&fs::read(&range).unwrap()).unwrap();
    for channel in 0..audio.channel_count() {
        assert_eq!(
            cropped.channel(channel).unwrap(),
            &audio.channel(channel).unwrap()[288_000..480_000]
        );
    }

    for path in [project, output, repeat, range] {
        let _ = fs::remove_file(path);
    }
}

#[test]
fn per_note_formant_curves_override_voice_keyframes_validate_and_render_exactly() {
    let (project, output) = paths();
    fs::write(&project, FORMANT_SYNTH_NOTE_FORMANT_CURVES_EXAMPLE).unwrap();
    let validation = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args(["project", "validate", project.to_str().unwrap(), "--json"])
        .output()
        .unwrap();
    assert!(
        validation.status.success(),
        "{}",
        String::from_utf8_lossy(&validation.stderr)
    );
    let report = String::from_utf8(validation.stdout).unwrap();
    assert!(report.contains("\"valid\":true"));
    assert!(report.contains("\"expanded_notes\":6"));
    assert!(report.contains("\"formant_frames\":463218"));

    let timeline = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args([
            "project",
            "timeline",
            project.to_str().unwrap(),
            "--all",
            "--json",
        ])
        .output()
        .unwrap();
    assert!(timeline.status.success());
    let timeline = String::from_utf8(timeline.stdout).unwrap();
    assert!(
        timeline.contains("\"formant_curve\":[{\"at_gate_fraction\":\"0/1\",\"frame_offset\":0")
    );
    assert!(
        timeline
            .contains("\"frame_offset\":21000,\"formants\":[{\"frequency_hz\":270.000000000000")
    );
    assert!(timeline.contains("\"frame_offset\":18000"));
    assert!(timeline.contains("\"formant_curve\":null"));
    assert!(timeline.contains("\"instance_id\":\"transposed_swing\""));
    let tie_case = FORMANT_SYNTH_NOTE_FORMANT_CURVES_EXAMPLE.replacen(
        "\"at_gate_fraction\": \"1/1\", \"formants\": [",
        "\"at_gate_fraction\": \"3/42000\", \"formants\": [",
        1,
    );
    fs::write(project.with_extension("tie.json"), &tie_case).unwrap();
    let tie = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args([
            "project",
            "timeline",
            project.with_extension("tie.json").to_str().unwrap(),
            "--all",
            "--json",
        ])
        .output()
        .unwrap();
    assert!(
        tie.status.success(),
        "{}",
        String::from_utf8_lossy(&tie.stderr)
    );
    assert!(
        String::from_utf8_lossy(&tie.stdout)
            .contains("\"at_gate_fraction\":\"1/14000\",\"frame_offset\":2")
    );

    let first = run(&project, &output);
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    let wav = fs::read(&output).unwrap();
    let (whole, rate, format) = decode_wav(&wav).unwrap();
    assert_eq!(rate, SampleRate::new(48_000).unwrap());
    assert_eq!(format, PcmFormat::Pcm24);
    assert_eq!(whole.frame_count(), 162_000);
    assert!(
        whole
            .channel(0)
            .unwrap()
            .iter()
            .any(|sample| *sample != Sample::SILENCE)
    );
    let info = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args(["info", output.to_str().unwrap(), "--stats", "--json"])
        .output()
        .unwrap();
    assert!(info.status.success());
    let info = String::from_utf8(info.stdout).unwrap();
    assert!(info.contains("\"full_scale_sample_count\":0"));
    assert!(info.contains("\"lr_correlation_coefficient\":"));
    let repeated = run(&project, &output);
    assert!(repeated.status.success());
    assert_eq!(fs::read(&output).unwrap(), wav);

    let range_path = output.with_extension("formant-curve-range.wav");
    let range = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args([
            "project",
            "render",
            project.to_str().unwrap(),
            "--range",
            "12000f:60000f",
            "-o",
            range_path.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        range.status.success(),
        "{}",
        String::from_utf8_lossy(&range.stderr)
    );
    let (ranged, _, _) = decode_wav(&fs::read(&range_path).unwrap()).unwrap();
    assert_eq!(
        ranged.channel(0).unwrap(),
        &whole.channel(0).unwrap()[12_000..60_000]
    );

    let first_two = "{ \"frequency_hz\": 2290.0, \"bandwidth_hz\": 110.0, \"amplitude\": 0.55 },\n              { \"frequency_hz\": 3010.0, \"bandwidth_hz\": 180.0, \"amplitude\": 0.22 }";
    let (before, after) = FORMANT_SYNTH_NOTE_FORMANT_CURVES_EXAMPLE
        .rsplit_once(first_two)
        .expect("second vowel curve contains its 3-Formant snapshot");
    let fewer_formants = format!(
        "{before}{{ \"frequency_hz\": 2290.0, \"bandwidth_hz\": 110.0, \"amplitude\": 0.55 }}{after}"
    )
    .replace(
        "{ \"frequency_hz\": 980.0, \"bandwidth_hz\": 100.0, \"amplitude\": 0.52 },\n              { \"frequency_hz\": 2500.0, \"bandwidth_hz\": 160.0, \"amplitude\": 0.24 }",
        "{ \"frequency_hz\": 980.0, \"bandwidth_hz\": 100.0, \"amplitude\": 0.52 }",
    );
    let fewer_path = project.with_extension("fewer-formants.json");
    fs::write(&fewer_path, fewer_formants).unwrap();
    let fewer_validation = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args([
            "project",
            "validate",
            fewer_path.to_str().unwrap(),
            "--json",
        ])
        .output()
        .unwrap();
    assert!(
        fewer_validation.status.success(),
        "{}",
        String::from_utf8_lossy(&fewer_validation.stderr)
    );
    let fewer_report = String::from_utf8_lossy(&fewer_validation.stdout);
    assert!(fewer_report.contains("\"formant_frames\":415416"));
    let fewer_output = output.with_extension("fewer-formants.wav");
    let fewer_render = run(&fewer_path, &fewer_output);
    assert!(
        fewer_render.status.success(),
        "{}",
        String::from_utf8_lossy(&fewer_render.stderr)
    );
    let fewer_wav = fs::read(&fewer_output).unwrap();
    assert_eq!(
        decode_wav(&fewer_wav).unwrap().0.frame_count(),
        whole.frame_count()
    );

    let collision = FORMANT_SYNTH_NOTE_FORMANT_CURVES_EXAMPLE.replacen(
        "\"at_gate_fraction\": \"1/1\", \"formants\": [",
        "\"at_gate_fraction\": \"1/100000\", \"formants\": [",
        1,
    );
    let (invalid, retained) = run_invalid(&collision);
    assert!(!invalid.status.success());
    assert!(
        String::from_utf8_lossy(&invalid.stderr)
            .contains("Formant Curve points collapse to the same frame")
    );
    assert_eq!(retained, b"existing-output-must-survive");

    let wrong_count = FORMANT_SYNTH_NOTE_FORMANT_CURVES_EXAMPLE.replacen(
        "{ \"frequency_hz\": 3010.0, \"bandwidth_hz\": 180.0, \"amplitude\": 0.22 }",
        "{ \"frequency_hz\": 3010.0, \"bandwidth_hz\": 180.0, \"amplitude\": 0.22 }, { \"frequency_hz\": 3500.0, \"bandwidth_hz\": 200.0, \"amplitude\": 0.1 }",
        1,
    );
    let (invalid, retained) = run_invalid(&wrong_count);
    assert!(!invalid.status.success());
    assert!(
        String::from_utf8_lossy(&invalid.stderr)
            .contains("all formant_curve points must contain the same number of Formants")
    );
    assert_eq!(retained, b"existing-output-must-survive");

    let no_target = SINE_PITCH_CURVE_EXAMPLE.replace(
        "\"amplitude\": 0.22,",
        "\"amplitude\": 0.22, \"formant_curve\": [{\"at_gate_fraction\":\"0/1\",\"formants\":[{\"frequency_hz\":700.0,\"bandwidth_hz\":90.0,\"amplitude\":0.8}]}],",
    );
    let (invalid, retained) = run_invalid(&no_target);
    assert!(!invalid.status.success());
    assert!(
        String::from_utf8_lossy(&invalid.stderr)
            .contains("Formant Curve requires exactly one formant_synth Voice Node")
    );
    assert_eq!(retained, b"existing-output-must-survive");
    for path in [
        project.clone(),
        output,
        range_path,
        project.with_extension("tie.json"),
        fewer_path,
        fewer_output,
    ] {
        let _ = fs::remove_file(path);
    }
}

#[test]
fn per_note_amplitude_curves_are_gate_relative_resource_accounted_and_exactly_ranged() {
    let (project, output) = paths();
    fs::write(&project, PER_NOTE_AMPLITUDE_CURVE_EXAMPLE).unwrap();
    let validation = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args(["project", "validate", project.to_str().unwrap(), "--json"])
        .output()
        .unwrap();
    assert!(
        validation.status.success(),
        "{}",
        String::from_utf8_lossy(&validation.stdout)
    );
    let report = String::from_utf8(validation.stdout).unwrap();
    assert!(report.contains("\"valid\":true"), "{report}");
    assert!(report.contains("\"expanded_notes\":9"), "{report}");

    let timeline = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args([
            "project",
            "timeline",
            project.to_str().unwrap(),
            "--all",
            "--json",
        ])
        .output()
        .unwrap();
    assert!(timeline.status.success());
    let timeline = String::from_utf8(timeline.stdout).unwrap();
    assert!(timeline.contains("\"amplitude_curve\":[{\"at_gate_fraction\":\"0/1\",\"frame_offset\":0,\"gain\":0.300000000000"));
    assert!(timeline.contains("\"frame_offset\":10500,\"gain\":1.000000000000"));
    assert!(timeline.contains("\"interpolation\":\"linear\""));
    assert!(timeline.contains("\"amplitude_curve\":null"));
    assert!(timeline.contains("\"instance_id\":\"transposed_swing\""));

    let first = run(&project, &output);
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    let wav = fs::read(&output).unwrap();
    let (whole, rate, format) = decode_wav(&wav).unwrap();
    assert_eq!(rate, SampleRate::new(48_000).unwrap());
    assert_eq!(format, PcmFormat::Pcm24);
    assert_eq!(whole.channel_count(), 2);
    assert!(
        whole
            .channel(0)
            .unwrap()
            .iter()
            .any(|sample| *sample != Sample::SILENCE)
    );
    let repeated = run(&project, &output);
    assert!(repeated.status.success());
    assert_eq!(fs::read(&output).unwrap(), wav);

    let range_path = output.with_extension("amplitude-range.wav");
    let range = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args([
            "project",
            "render",
            project.to_str().unwrap(),
            "--range",
            "12000f:60000f",
            "-o",
            range_path.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        range.status.success(),
        "{}",
        String::from_utf8_lossy(&range.stderr)
    );
    let (ranged, _, _) = decode_wav(&fs::read(&range_path).unwrap()).unwrap();
    for channel in 0..2 {
        assert_eq!(
            ranged.channel(channel).unwrap(),
            &whole.channel(channel).unwrap()[12_000..60_000]
        );
    }

    let source = FORMANT_SYNTH_NOTE_FORMANT_CURVES_EXAMPLE;
    let source_path = project.with_extension("source.json");
    let source_output = output.with_extension("source.wav");
    fs::write(&source_path, source).unwrap();
    assert!(run(&source_path, &source_output).status.success());
    let source_audio = decode_wav(&fs::read(&source_output).unwrap()).unwrap().0;
    let unity = source.replacen(
        "\"amplitude\": 0.02,",
        "\"amplitude\": 0.02, \"amplitude_curve\": [{\"at_gate_fraction\":\"0/1\",\"gain\":1.0}],",
        1,
    );
    fs::write(&source_path, unity).unwrap();
    assert!(run(&source_path, &source_output).status.success());
    let unity_audio = decode_wav(&fs::read(&source_output).unwrap()).unwrap().0;
    assert_eq!(
        unity_audio, source_audio,
        "unity Curve must be PCM-identical"
    );

    let half = source.replacen(
        "\"amplitude\": 0.02,",
        "\"amplitude\": 0.02, \"amplitude_curve\": [{\"at_gate_fraction\":\"0/1\",\"gain\":0.5}],",
        1,
    );
    fs::write(&source_path, half).unwrap();
    assert!(run(&source_path, &source_output).status.success());
    let half_audio = decode_wav(&fs::read(&source_output).unwrap()).unwrap().0;
    for frame in 4_000..18_000 {
        let original = source_audio.channel(0).unwrap()[frame];
        let actual = half_audio.channel(0).unwrap()[frame];
        let expected = Sample::from_f64(original.to_f64() * 0.5).unwrap();
        assert!(
            actual.raw().abs_diff(expected.raw()) <= 16,
            "PCM24 half-gain mismatch at frame {frame}: actual={actual:?}, expected={expected:?}"
        );
    }
    let original_release = source_audio.channel(0).unwrap()[22_000];
    let actual_release = half_audio.channel(0).unwrap()[22_000];
    let expected_release = Sample::from_f64(original_release.to_f64() * 0.5).unwrap();
    assert!(actual_release.raw().abs_diff(expected_release.raw()) <= 16);

    let ramp = source.replacen(
        "\"amplitude\": 0.02,",
        "\"amplitude\": 0.02, \"amplitude_curve\": [{\"at_gate_fraction\":\"0/1\",\"gain\":0.0},{\"at_gate_fraction\":\"1/1\",\"gain\":1.0}],",
        1,
    );
    fs::write(&source_path, &ramp).unwrap();
    assert!(run(&source_path, &source_output).status.success());
    let ramp_audio = decode_wav(&fs::read(&source_output).unwrap()).unwrap().0;
    for frame in [4_000, 10_500, 18_000] {
        let original = source_audio.channel(0).unwrap()[frame];
        let actual = ramp_audio.channel(0).unwrap()[frame];
        let gain = frame as f64 / 21_000.0;
        let expected = Sample::from_f64(original.to_f64() * gain).unwrap();
        assert!(actual.raw().abs_diff(expected.raw()) <= 16);
    }

    let explicit_linear = ramp.replacen(
        "\"gain\":0.0",
        "\"gain\":0.0,\"interpolation\":\"linear\"",
        1,
    );
    fs::write(&source_path, explicit_linear).unwrap();
    assert!(run(&source_path, &source_output).status.success());
    let explicit_linear_audio = decode_wav(&fs::read(&source_output).unwrap()).unwrap().0;
    assert_eq!(explicit_linear_audio, ramp_audio);

    let step = source.replacen(
        "\"amplitude\": 0.02,",
        "\"amplitude\": 0.02, \"amplitude_curve\": [{\"at_gate_fraction\":\"0/1\",\"gain\":0.5,\"interpolation\":\"step\"},{\"at_gate_fraction\":\"1/2\",\"gain\":1.0,\"interpolation\":\"step\"},{\"at_gate_fraction\":\"1/1\",\"gain\":1.0}],",
        1,
    );
    fs::write(&source_path, step).unwrap();
    assert!(run(&source_path, &source_output).status.success());
    let step_audio = decode_wav(&fs::read(&source_output).unwrap()).unwrap().0;
    for frame in [4_000, 9_000] {
        let original = source_audio.channel(0).unwrap()[frame];
        let actual = step_audio.channel(0).unwrap()[frame];
        let expected = Sample::from_f64(original.to_f64() * 0.5).unwrap();
        assert!(actual.raw().abs_diff(expected.raw()) <= 16);
    }
    for frame in [12_000, 18_000, 22_000] {
        assert_eq!(
            step_audio.channel(0).unwrap()[frame],
            source_audio.channel(0).unwrap()[frame],
            "step Amplitude Curve must hold the next value through Release at frame {frame}"
        );
    }

    let zero = source.replacen(
        "\"amplitude\": 0.02,",
        "\"amplitude\": 0.02, \"amplitude_curve\": [{\"at_gate_fraction\":\"0/1\",\"gain\":0.0}],",
        1,
    );
    fs::write(&source_path, zero).unwrap();
    assert!(run(&source_path, &source_output).status.success());
    let zero_audio = decode_wav(&fs::read(&source_output).unwrap()).unwrap().0;
    assert!(
        zero_audio.channel(0).unwrap()[..23_401]
            .iter()
            .all(|sample| *sample == Sample::SILENCE)
    );

    let collision = source.replacen(
        "\"amplitude\": 0.02,",
        "\"amplitude\": 0.02, \"amplitude_curve\": [{\"at_gate_fraction\":\"0/1\",\"gain\":0.3},{\"at_gate_fraction\":\"1/100000\",\"gain\":0.8}],",
        1,
    );
    let (invalid, retained) = run_invalid(&collision);
    assert!(!invalid.status.success());
    assert!(String::from_utf8_lossy(&invalid.stderr).contains("Amplitude Curve points collapse"));
    assert_eq!(retained, b"existing-output-must-survive");
    let tie = source.replacen(
        "\"amplitude\": 0.02,",
        "\"amplitude\": 0.02, \"amplitude_curve\": [{\"at_gate_fraction\":\"0/1\",\"gain\":0.2},{\"at_gate_fraction\":\"1/14000\",\"gain\":0.8}],",
        1,
    );
    fs::write(&source_path, tie).unwrap();
    let tie_timeline = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args([
            "project",
            "timeline",
            source_path.to_str().unwrap(),
            "--all",
            "--json",
        ])
        .output()
        .unwrap();
    assert!(tie_timeline.status.success());
    assert!(
        String::from_utf8_lossy(&tie_timeline.stdout).contains(
            "\"at_gate_fraction\":\"1/14000\",\"frame_offset\":2,\"gain\":0.800000000000"
        )
    );
    let negative = source.replacen(
        "\"amplitude\": 0.02,",
        "\"amplitude\": 0.02, \"amplitude_curve\": [{\"at_gate_fraction\":\"0/1\",\"gain\":-0.1}],",
        1,
    );
    let (invalid, _) = run_invalid(&negative);
    assert!(!invalid.status.success());
    assert!(String::from_utf8_lossy(&invalid.stderr).contains("gain must be nonnegative"));
    let invalid_interpolation = source.replacen(
        "\"amplitude\": 0.02,",
        "\"amplitude\": 0.02, \"amplitude_curve\": [{\"at_gate_fraction\":\"0/1\",\"gain\":0.5,\"interpolation\":\"smooth\"}],",
        1,
    );
    let (invalid, _) = run_invalid(&invalid_interpolation);
    assert!(!invalid.status.success());
    assert!(
        String::from_utf8_lossy(&invalid.stderr)
            .contains("interpolation must be `linear` or `step`")
    );
    let bad_fraction = source.replacen(
        "\"amplitude\": 0.02,",
        "\"amplitude\": 0.02, \"amplitude_curve\": [{\"at_gate_fraction\":\"1/2\",\"gain\":0.5}],",
        1,
    );
    let (invalid, _) = run_invalid(&bad_fraction);
    assert!(!invalid.status.success());
    assert!(String::from_utf8_lossy(&invalid.stderr).contains("fractions must start at 0/1"));
    let many_points = (0..257)
        .map(|_| r#"{"at_gate_fraction":"0/1","gain":1.0}"#)
        .collect::<Vec<_>>()
        .join(",");
    let too_many = source.replacen(
        "\"amplitude\": 0.02,",
        &format!("\"amplitude\": 0.02, \"amplitude_curve\": [{many_points}],"),
        1,
    );
    let (invalid, _) = run_invalid(&too_many);
    assert!(!invalid.status.success());
    assert!(String::from_utf8_lossy(&invalid.stderr).contains("between 1 and 256 points"));

    let resource_path = project.with_extension("resource.json");
    fs::write(&resource_path, source).unwrap();
    let resource_base = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args([
            "project",
            "validate",
            resource_path.to_str().unwrap(),
            "--json",
        ])
        .output()
        .unwrap();
    assert!(resource_base.status.success());
    let base_text = String::from_utf8(resource_base.stdout).unwrap();
    let base_intermediate: u64 = json_value(&base_text, "intermediate_channel_frames")
        .parse()
        .unwrap();
    let one_curve = source.replacen(
        "\"amplitude\": 0.02,",
        "\"amplitude\": 0.02, \"amplitude_curve\": [{\"at_gate_fraction\":\"0/1\",\"gain\":0.5}],",
        1,
    );
    fs::write(&resource_path, one_curve).unwrap();
    let resource_curve = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args([
            "project",
            "validate",
            resource_path.to_str().unwrap(),
            "--json",
        ])
        .output()
        .unwrap();
    assert!(resource_curve.status.success());
    let curved_text = String::from_utf8(resource_curve.stdout).unwrap();
    let curved_intermediate: u64 = json_value(&curved_text, "intermediate_channel_frames")
        .parse()
        .unwrap();
    // The first Phrase Note is used twice, with the second occurrence under
    // the fixture's tempo/swing transform, so both complete Voice extents are
    // charged to the planned intermediate channel-frame total.
    assert_eq!(curved_intermediate - base_intermediate, 53_302);
}
