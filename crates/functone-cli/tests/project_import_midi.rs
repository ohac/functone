use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
    sync::atomic::{AtomicUsize, Ordering},
};

const FORMAT1: &[u8] = include_bytes!("../../../examples/midi/format1_tempo_channels.mid");
static NEXT: AtomicUsize = AtomicUsize::new(0);

fn dir() -> PathBuf {
    let path = std::env::temp_dir().join(format!(
        "functone-midi-import-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir_all(&path).unwrap();
    path
}

fn cli(cwd: &PathBuf, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_functone"))
        .current_dir(cwd)
        .args(args)
        .output()
        .unwrap()
}

fn varlen(mut value: u32) -> Vec<u8> {
    let mut encoded = vec![(value & 0x7f) as u8];
    value >>= 7;
    while value != 0 {
        encoded.insert(0, ((value & 0x7f) as u8) | 0x80);
        value >>= 7;
    }
    encoded
}

fn format0() -> Vec<u8> {
    let mut track = Vec::new();
    track.extend(varlen(0));
    track.extend([0x90, 60, 100]);
    track.extend(varlen(240));
    track.extend([0x80, 60, 0]);
    track.extend(varlen(0));
    track.extend([0xff, 0x2f, 0]);
    let mut bytes = b"MThd".to_vec();
    bytes.extend(6u32.to_be_bytes());
    bytes.extend(0u16.to_be_bytes());
    bytes.extend(1u16.to_be_bytes());
    bytes.extend(480u16.to_be_bytes());
    bytes.extend(b"MTrk");
    bytes.extend((track.len() as u32).to_be_bytes());
    bytes.extend(track);
    bytes
}

#[test]
fn format1_import_is_deterministic_validatable_renderable_and_non_overwriting() {
    let cwd = dir();
    fs::write(cwd.join("source.mid"), FORMAT1).unwrap();
    let first = cli(
        &cwd,
        &[
            "project",
            "import-midi",
            "source.mid",
            "-o",
            "first.json",
            "--json",
        ],
    );
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    let summary = String::from_utf8(first.stdout).unwrap();
    assert!(summary.contains("\"parts\":2"), "{summary}");
    assert!(summary.contains("\"notes\":4"), "{summary}");
    let warnings = String::from_utf8_lossy(&first.stderr);
    assert!(warnings.contains("ProgramChange"), "{warnings}");
    assert!(warnings.contains("ControlChange"), "{warnings}");
    assert!(warnings.contains("PitchBend"), "{warnings}");

    let generated = fs::read(cwd.join("first.json")).unwrap();
    let project = String::from_utf8(generated.clone()).unwrap();
    assert!(project.contains("\"base_bpm\": \"120/1\""));
    assert!(project.contains("\"at\":\"1/1\",\"bpm\":\"150/1\""));
    assert!(project.contains("\"value\":\"60\""));
    assert!(project.contains("\"amplitude\":0.7874015748031497"));
    assert!(project.contains("\"voice\":{\"graph\":\"voice_track_1_channel_0\""));
    assert!(project.contains("\"voice\":{\"graph\":\"voice_track_2_channel_1\""));
    assert!(project.contains("\"program_number\": {\"kind\": \"literal\", \"value\": 1}"));

    let validate = cli(&cwd, &["validate", "first.json"]);
    assert!(
        validate.status.success(),
        "{}",
        String::from_utf8_lossy(&validate.stderr)
    );
    let render = cli(&cwd, &["render", "first.json", "-o", "first.wav"]);
    assert!(
        render.status.success(),
        "{}",
        String::from_utf8_lossy(&render.stderr)
    );
    let info = cli(&cwd, &["info", "first.wav", "--json"]);
    assert!(info.status.success());
    let info = String::from_utf8(info.stdout).unwrap();
    assert!(info.contains("\"sample_rate\":48000"), "{info}");
    assert!(info.contains("\"channels\":2"), "{info}");

    let second = cli(
        &cwd,
        &["project", "import-midi", "source.mid", "-o", "second.json"],
    );
    assert!(
        second.status.success(),
        "{}",
        String::from_utf8_lossy(&second.stderr)
    );
    assert_eq!(generated, fs::read(cwd.join("second.json")).unwrap());
    let render = cli(&cwd, &["render", "second.json", "-o", "second.wav"]);
    assert!(
        render.status.success(),
        "{}",
        String::from_utf8_lossy(&render.stderr)
    );
    assert_eq!(
        fs::read(cwd.join("first.wav")).unwrap(),
        fs::read(cwd.join("second.wav")).unwrap()
    );

    let overwrite = cli(
        &cwd,
        &["project", "import-midi", "source.mid", "-o", "first.json"],
    );
    assert!(!overwrite.status.success());
    assert_eq!(generated, fs::read(cwd.join("first.json")).unwrap());
    let _ = fs::remove_dir_all(cwd);
}

#[test]
fn format0_is_supported_and_malformed_smf_reports_an_error_without_output() {
    let cwd = dir();
    fs::write(cwd.join("format0.mid"), format0()).unwrap();
    let imported = cli(
        &cwd,
        &[
            "project",
            "import-midi",
            "format0.mid",
            "--output",
            "format0.json",
        ],
    );
    assert!(
        imported.status.success(),
        "{}",
        String::from_utf8_lossy(&imported.stderr)
    );
    let validate = cli(&cwd, &["validate", "format0.json"]);
    assert!(
        validate.status.success(),
        "{}",
        String::from_utf8_lossy(&validate.stderr)
    );

    let mut format2 = format0();
    format2[8..10].copy_from_slice(&2u16.to_be_bytes());
    fs::write(cwd.join("format2.mid"), format2).unwrap();
    let unsupported = cli(
        &cwd,
        &[
            "project",
            "import-midi",
            "format2.mid",
            "-o",
            "format2.json",
        ],
    );
    assert!(!unsupported.status.success());
    assert!(String::from_utf8_lossy(&unsupported.stderr).contains("UnsupportedFormat"));

    fs::write(cwd.join("broken.mid"), b"MThd\0").unwrap();
    let broken = cli(
        &cwd,
        &["project", "import-midi", "broken.mid", "-o", "broken.json"],
    );
    assert!(!broken.status.success());
    assert!(String::from_utf8_lossy(&broken.stderr).contains("MIDI import failed"));
    assert!(!cwd.join("broken.json").exists());
    let _ = fs::remove_dir_all(cwd);
}
