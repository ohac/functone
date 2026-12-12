use functone_core::{AudioBuffer, PcmFormat, Sample, SampleRate, encode_wav};
use std::{
    fs,
    path::PathBuf,
    process::Command,
    sync::atomic::{AtomicUsize, Ordering},
};

static NEXT: AtomicUsize = AtomicUsize::new(0);

fn dir() -> PathBuf {
    let path = std::env::temp_dir().join(format!(
        "functone-e4c-{}-{}",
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
fn init_templates_render_and_existing_project_is_protected() {
    for template in ["minimal", "piano", "jazz"] {
        let cwd = dir();
        let args = if template == "minimal" {
            vec!["init"]
        } else {
            vec!["init", "--template", template]
        };
        assert!(
            Command::new(env!("CARGO_BIN_EXE_functone"))
                .current_dir(&cwd)
                .args(&args)
                .status()
                .unwrap()
                .success()
        );
        let original = fs::read(cwd.join("functone.json")).unwrap();
        let validated = cli(&cwd, &["validate"]);
        assert!(
            validated.status.success(),
            "{template}: {}",
            String::from_utf8_lossy(&validated.stderr)
        );
        if template != "jazz" {
            assert!(cli(&cwd, &["render"]).status.success(), "{template}");
            let first_wav = fs::read(cwd.join("functone.wav")).unwrap();
            assert!(cli(&cwd, &["info", "--stats", "--json"]).status.success());
            assert!(cli(&cwd, &["render"]).status.success());
            assert_eq!(fs::read(cwd.join("functone.wav")).unwrap(), first_wav);
        }
        assert_eq!(fs::read(cwd.join("functone.json")).unwrap(), original);
        assert!(!cli(&cwd, &["init"]).status.success());
        assert_eq!(fs::read(cwd.join("functone.json")).unwrap(), original);
        let _ = fs::remove_dir_all(cwd);
    }
}

#[test]
fn previews_and_format_choices_produce_valid_pcm_wav() {
    let cwd = dir();
    for (id, name, format) in [
        ("gm:001", "gm-001.wav", "pcm24"),
        ("gm:025", "gm-025.wav", "pcm16"),
        ("gm:027", "gm-027.wav", "pcm24"),
        ("drum:038", "drum-038.wav", "pcm24"),
        (
            "effect:reverb_small_room",
            "effect-reverb_small_room.wav",
            "pcm24",
        ),
        (
            "effect:vocoder_talking_synth",
            "effect-vocoder_talking_synth.wav",
            "pcm24",
        ),
    ] {
        assert!(
            cli(&cwd, &["presets", "preview", id, "--format", format])
                .status
                .success(),
            "{id}"
        );
        assert!(
            cli(&cwd, &["info", name, "--stats", "--json"])
                .status
                .success()
        );
        if id == "gm:027" {
            let first = fs::read(cwd.join(name)).unwrap();
            assert!(
                cli(&cwd, &["presets", "preview", id, "--format", format])
                    .status
                    .success()
            );
            assert_eq!(fs::read(cwd.join(name)).unwrap(), first);
        }
    }
    assert!(
        !cli(&cwd, &["presets", "preview", "gm:999"])
            .status
            .success()
    );
    fs::write(cwd.join("protected.wav"), b"keep existing bytes").unwrap();
    assert!(
        !cli(
            &cwd,
            &[
                "presets",
                "preview",
                "gm:001",
                "-o",
                "protected.wav",
                "--limit",
                "output_frames=1",
            ],
        )
        .status
        .success()
    );
    assert_eq!(
        fs::read(cwd.join("protected.wav")).unwrap(),
        b"keep existing bytes"
    );

    let project = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/early_cli/sine_project.json");
    fs::copy(project, cwd.join("functone.json")).unwrap();
    assert!(cli(&cwd, &["render", "--format", "pcm16"]).status.success());
    let pcm16 = cli(&cwd, &["info", "--json"]);
    assert!(
        String::from_utf8(pcm16.stdout)
            .unwrap()
            .contains("\"pcm_bits\":16")
    );
    assert!(cli(&cwd, &["render", "--format", "pcm24"]).status.success());
    let pcm24 = cli(&cwd, &["info", "--json"]);
    assert!(
        String::from_utf8(pcm24.stdout)
            .unwrap()
            .contains("\"pcm_bits\":24")
    );
    let _ = fs::remove_dir_all(cwd);
}

#[test]
fn stats_use_pcm_full_scale_and_count_zero_frames_separately() {
    let cwd = dir();
    let audio = AudioBuffer::from_channels(vec![
        vec![
            Sample::from_pcm16(i16::MIN),
            Sample::from_pcm16(i16::MAX),
            Sample::from_pcm16(0),
        ],
        vec![
            Sample::from_pcm16(16_384),
            Sample::from_pcm16(0),
            Sample::from_pcm16(0),
        ],
    ])
    .unwrap();
    let wav = encode_wav(&audio, SampleRate::new(48_000).unwrap(), PcmFormat::Pcm16).unwrap();
    fs::write(cwd.join("known.wav"), wav).unwrap();
    let result = cli(&cwd, &["info", "known.wav", "--stats", "--json"]);
    assert!(result.status.success());
    let json = String::from_utf8(result.stdout).unwrap();
    assert!(json.contains("\"frames\":3"));
    assert!(json.contains("\"full_scale_sample_count\":2"));
    assert!(json.contains("\"zero_sample_count\":3"));
    assert!(json.contains("\"all_channel_zero_frames\":1"));
    assert!(json.contains("\"sample_peak_dbfs\":0.00000000"));
    assert!(json.contains("\"true_peak_measured\":false"));

    let silent = AudioBuffer::silence(1, 0).unwrap();
    let wav = encode_wav(&silent, SampleRate::new(48_000).unwrap(), PcmFormat::Pcm24).unwrap();
    fs::write(cwd.join("empty.wav"), wav).unwrap();
    let result = cli(&cwd, &["info", "empty.wav", "--stats", "--json"]);
    assert!(result.status.success());
    let json = String::from_utf8(result.stdout).unwrap();
    assert!(json.contains("\"frames\":0"));
    assert!(json.contains("\"sample_peak_dbfs\":null"));
    assert!(json.contains("\"rms_dbfs\":null"));

    let audio = AudioBuffer::from_channels(vec![vec![
        Sample::from_pcm24(-8_388_608).unwrap(),
        Sample::from_pcm24(8_388_607).unwrap(),
        Sample::from_pcm24(0).unwrap(),
    ]])
    .unwrap();
    let wav = encode_wav(&audio, SampleRate::new(48_000).unwrap(), PcmFormat::Pcm24).unwrap();
    fs::write(cwd.join("known24.wav"), &wav).unwrap();
    let result = cli(&cwd, &["info", "known24.wav", "--stats", "--json"]);
    assert!(result.status.success());
    let json = String::from_utf8(result.stdout).unwrap();
    assert!(json.contains("\"pcm_bits\":24"));
    assert!(json.contains("\"full_scale_sample_count\":2"));
    assert!(json.contains("\"zero_sample_count\":1"));
    let truncated = wav[..wav.len() - 1].to_vec();
    fs::write(cwd.join("truncated.wav"), truncated).unwrap();
    assert!(
        !cli(&cwd, &["info", "truncated.wav", "--stats"])
            .status
            .success()
    );

    let legacy = cli(&cwd, &["info", "known24.wav", "--json"]);
    assert!(legacy.status.success());
    assert!(
        !String::from_utf8(legacy.stdout)
            .unwrap()
            .contains("lr_correlation_coefficient")
    );
    let _ = fs::remove_dir_all(cwd);
}

#[test]
fn stereo_correlation_reports_pearson_values_and_null_for_undefined_inputs() {
    let cwd = dir();
    let left = [-12_000, -4_000, 4_000, 12_000];
    let orthogonal = [-4_000, 12_000, -12_000, 4_000];

    for (name, left, right, expected) in [
        ("in_phase", left.to_vec(), left.to_vec(), "1.00000000"),
        (
            "anti_phase",
            left.to_vec(),
            left.iter().map(|sample| -*sample).collect(),
            "-1.00000000",
        ),
        (
            "uncorrelated",
            left.to_vec(),
            orthogonal.to_vec(),
            "0.00000000",
        ),
    ] {
        let audio = AudioBuffer::from_channels(vec![
            left.iter()
                .map(|value| Sample::from_pcm16(*value))
                .collect(),
            right
                .iter()
                .map(|value| Sample::from_pcm16(*value))
                .collect(),
        ])
        .unwrap();
        let wav = encode_wav(&audio, SampleRate::new(48_000).unwrap(), PcmFormat::Pcm16).unwrap();
        let path = format!("{name}.wav");
        fs::write(cwd.join(&path), wav).unwrap();
        let output = cli(&cwd, &["info", &path, "--stats", "--json"]);
        assert!(output.status.success(), "{name}");
        let json = String::from_utf8(output.stdout).unwrap();
        assert!(
            json.contains(&format!("\"lr_correlation_coefficient\":{expected}")),
            "{json}"
        );
    }

    let constant = AudioBuffer::from_channels(vec![
        vec![4_000; 4].into_iter().map(Sample::from_pcm16).collect(),
        left.iter()
            .map(|value| Sample::from_pcm16(*value))
            .collect(),
    ])
    .unwrap();
    let silent = AudioBuffer::silence(2, 4).unwrap();
    let mono = AudioBuffer::from_channels(vec![
        left.iter()
            .map(|value| Sample::from_pcm16(*value))
            .collect(),
    ])
    .unwrap();
    for (name, audio) in [("constant", constant), ("silence", silent), ("mono", mono)] {
        let wav = encode_wav(&audio, SampleRate::new(48_000).unwrap(), PcmFormat::Pcm24).unwrap();
        let path = format!("{name}.wav");
        fs::write(cwd.join(&path), wav).unwrap();
        let output = cli(&cwd, &["info", &path, "--stats", "--json"]);
        assert!(output.status.success(), "{name}");
        let json = String::from_utf8(output.stdout).unwrap();
        assert!(
            json.contains("\"lr_correlation_coefficient\":null"),
            "{json}"
        );
    }
    let _ = fs::remove_dir_all(cwd);
}
