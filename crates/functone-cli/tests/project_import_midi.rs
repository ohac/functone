use functone_core::decode_wav;
use sha2::Digest;
use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
    sync::atomic::{AtomicUsize, Ordering},
};

const FORMAT1: &[u8] = include_bytes!("../../../examples/midi/format1_tempo_channels.mid");
const FORMAT1_GM: &[u8] = include_bytes!("../../../examples/midi/program_mapping_and_drums.mid");
const SUSTAIN_FORMAT0: &[u8] = include_bytes!("../../../examples/midi/sustain_format0.mid");
const SUSTAIN_FORMAT1: &[u8] = include_bytes!("../../../examples/midi/sustain_format1.mid");
const PITCH_BEND_FORMAT0: &[u8] =
    include_bytes!("../../../examples/midi/pitch_bend_format0_gm39.mid");
const PITCH_BEND_FORMAT1: &[u8] =
    include_bytes!("../../../examples/midi/pitch_bend_format1_gm39.mid");
const PITCH_BEND_SUSTAIN_FORMAT1: &[u8] =
    include_bytes!("../../../examples/midi/pitch_bend_sustain_format1_gm39.mid");
const EXPRESSION_FORMAT0: &[u8] = include_bytes!("../../../examples/midi/expression_format0.mid");
const EXPRESSION_FORMAT1: &[u8] = include_bytes!("../../../examples/midi/expression_format1.mid");
const EXPRESSION_SUSTAIN_FORMAT1: &[u8] =
    include_bytes!("../../../examples/midi/expression_sustain_format1.mid");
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

fn format0_with_pitch_range_rpn() -> Vec<u8> {
    let mut track = Vec::new();
    midi_event(0, &[0xc0, 38], &mut track);
    midi_event(0, &[0xb0, 101, 0], &mut track);
    midi_event(0, &[0xb0, 100, 0], &mut track);
    midi_event(0, &[0xb0, 6, 12], &mut track);
    midi_event(0, &[0xe0, 0, 80], &mut track);
    midi_event(0, &[0x90, 60, 100], &mut track);
    midi_event(480, &[0x80, 60, 0], &mut track);
    midi_event(0, &[0xff, 0x2f, 0], &mut track);
    let mut bytes = b"MThd".to_vec();
    bytes.extend(6u32.to_be_bytes());
    bytes.extend(0u16.to_be_bytes());
    bytes.extend(1u16.to_be_bytes());
    bytes.extend(480u16.to_be_bytes());
    midi_track(track, &mut bytes);
    bytes
}

fn format0_bends_quantizing_to_one_frame() -> Vec<u8> {
    let mut track = Vec::new();
    midi_event(0, &[0xc0, 38], &mut track);
    midi_event(0, &[0x90, 60, 100], &mut track);
    midi_event(1, &[0xe0, 0, 80], &mut track); // +0.5 semitone
    midi_event(1, &[0xe0, 0, 96], &mut track); // +1 semitone, same output frame
    midi_event(478, &[0x80, 60, 0], &mut track);
    midi_event(0, &[0xff, 0x2f, 0], &mut track);
    let mut bytes = b"MThd".to_vec();
    bytes.extend(6u32.to_be_bytes());
    bytes.extend(0u16.to_be_bytes());
    bytes.extend(1u16.to_be_bytes());
    bytes.extend(32_767u16.to_be_bytes());
    midi_track(track, &mut bytes);
    bytes
}

fn format0_expression_same_frame() -> Vec<u8> {
    let mut track = Vec::new();
    midi_event(0, &[0x90, 60, 100], &mut track);
    midi_event(0, &[0xb0, 7, 64], &mut track);
    midi_event(0, &[0xb0, 11, 64], &mut track);
    midi_event(480, &[0x80, 60, 0], &mut track);
    midi_event(0, &[0xff, 0x2f, 0], &mut track);
    let mut bytes = b"MThd".to_vec();
    bytes.extend(6u32.to_be_bytes());
    bytes.extend(0u16.to_be_bytes());
    bytes.extend(1u16.to_be_bytes());
    bytes.extend(32_767u16.to_be_bytes());
    midi_track(track, &mut bytes);
    bytes
}

fn format0_expression_change_count(changes: u32) -> Vec<u8> {
    let mut track = Vec::new();
    midi_event(0, &[0x90, 60, 100], &mut track);
    for index in 0..changes {
        midi_event(
            1,
            &[0xb0, 7, if index % 2 == 0 { 64 } else { 127 }],
            &mut track,
        );
    }
    midi_event(1, &[0x80, 60, 0], &mut track);
    midi_event(0, &[0xff, 0x2f, 0], &mut track);
    let mut bytes = b"MThd".to_vec();
    bytes.extend(6u32.to_be_bytes());
    bytes.extend(0u16.to_be_bytes());
    bytes.extend(1u16.to_be_bytes());
    bytes.extend(480u16.to_be_bytes());
    midi_track(track, &mut bytes);
    bytes
}

fn format0_channel9_expression() -> Vec<u8> {
    let mut track = Vec::new();
    midi_event(0, &[0xb9, 7, 0], &mut track);
    midi_event(0, &[0x99, 36, 100], &mut track);
    midi_event(120, &[0xb9, 11, 64], &mut track);
    midi_event(360, &[0x89, 36, 0], &mut track);
    midi_event(0, &[0xff, 0x2f, 0], &mut track);
    let mut bytes = b"MThd".to_vec();
    bytes.extend(6u32.to_be_bytes());
    bytes.extend(0u16.to_be_bytes());
    bytes.extend(1u16.to_be_bytes());
    bytes.extend(480u16.to_be_bytes());
    midi_track(track, &mut bytes);
    bytes
}

fn format0_expression_with_pitch_bend() -> Vec<u8> {
    let mut track = Vec::new();
    midi_event(0, &[0xc0, 38], &mut track);
    midi_event(0, &[0xb0, 7, 64], &mut track);
    midi_event(0, &[0x90, 60, 100], &mut track);
    midi_event(120, &[0xb0, 11, 64], &mut track);
    midi_event(120, &[0xe0, 0, 96], &mut track);
    midi_event(240, &[0x80, 60, 0], &mut track);
    midi_event(0, &[0xff, 0x2f, 0], &mut track);
    let mut bytes = b"MThd".to_vec();
    bytes.extend(6u32.to_be_bytes());
    bytes.extend(0u16.to_be_bytes());
    bytes.extend(1u16.to_be_bytes());
    bytes.extend(480u16.to_be_bytes());
    midi_track(track, &mut bytes);
    bytes
}

fn format1_all_import_options() -> Vec<u8> {
    let mut bytes = b"MThd".to_vec();
    bytes.extend(6u32.to_be_bytes());
    bytes.extend(1u16.to_be_bytes());
    bytes.extend(3u16.to_be_bytes());
    bytes.extend(480u16.to_be_bytes());

    let mut conductor = Vec::new();
    midi_event(0, &[0xff, 0x51, 3, 0x07, 0xa1, 0x20], &mut conductor);
    midi_event(480, &[0xff, 0x51, 3, 0x0f, 0x42, 0x40], &mut conductor);
    midi_event(480, &[0xff, 0x2f, 0], &mut conductor);
    midi_track(conductor, &mut bytes);

    let mut notes = Vec::new();
    midi_event(0, &[0xc0, 38], &mut notes); // MIDI 38 -> GM Program 39.
    midi_event(0, &[0x90, 60, 96], &mut notes);
    midi_event(240, &[0xb0, 64, 127], &mut notes);
    midi_event(0, &[0xe0, 0, 96], &mut notes);
    midi_event(240, &[0x80, 60, 0], &mut notes);
    midi_event(480, &[0xb0, 64, 0], &mut notes);
    midi_event(0, &[0xff, 0x2f, 0], &mut notes);
    midi_track(notes, &mut bytes);

    let mut controllers = Vec::new();
    midi_event(120, &[0xb0, 7, 64], &mut controllers);
    midi_event(240, &[0xb0, 11, 64], &mut controllers);
    midi_event(240, &[0xb0, 7, 127], &mut controllers);
    midi_event(240, &[0xb0, 11, 127], &mut controllers);
    midi_event(120, &[0xff, 0x2f, 0], &mut controllers);
    midi_track(controllers, &mut bytes);
    bytes
}

fn format0_single_expression_controller(controller: u8, value: u8) -> Vec<u8> {
    let mut track = Vec::new();
    midi_event(0, &[0xb0, controller, value], &mut track);
    midi_event(0, &[0x90, 60, 100], &mut track);
    midi_event(480, &[0x80, 60, 0], &mut track);
    midi_event(0, &[0xff, 0x2f, 0], &mut track);
    let mut bytes = b"MThd".to_vec();
    bytes.extend(6u32.to_be_bytes());
    bytes.extend(0u16.to_be_bytes());
    bytes.extend(1u16.to_be_bytes());
    bytes.extend(480u16.to_be_bytes());
    midi_track(track, &mut bytes);
    bytes
}

fn format0_duplicate_notes_with_expression() -> Vec<u8> {
    let mut track = Vec::new();
    midi_event(0, &[0x90, 60, 100], &mut track);
    midi_event(120, &[0x90, 60, 80], &mut track);
    midi_event(0, &[0xb0, 7, 64], &mut track);
    midi_event(120, &[0x80, 60, 0], &mut track);
    midi_event(120, &[0x80, 60, 0], &mut track);
    midi_event(0, &[0xff, 0x2f, 0], &mut track);
    let mut bytes = b"MThd".to_vec();
    bytes.extend(6u32.to_be_bytes());
    bytes.extend(0u16.to_be_bytes());
    bytes.extend(1u16.to_be_bytes());
    bytes.extend(480u16.to_be_bytes());
    midi_track(track, &mut bytes);
    bytes
}

fn format0_expression_channel_isolation() -> Vec<u8> {
    let mut track = Vec::new();
    midi_event(0, &[0xb1, 7, 64], &mut track);
    midi_event(0, &[0x90, 60, 100], &mut track);
    midi_event(0, &[0x91, 65, 100], &mut track);
    midi_event(480, &[0x80, 60, 0], &mut track);
    midi_event(0, &[0x81, 65, 0], &mut track);
    midi_event(0, &[0xff, 0x2f, 0], &mut track);
    let mut bytes = b"MThd".to_vec();
    bytes.extend(6u32.to_be_bytes());
    bytes.extend(0u16.to_be_bytes());
    bytes.extend(1u16.to_be_bytes());
    bytes.extend(480u16.to_be_bytes());
    midi_track(track, &mut bytes);
    bytes
}

fn format0_sustain_without_release(pedal_off_tick: Option<u32>) -> Vec<u8> {
    let mut track = Vec::new();
    midi_event(0, &[0xb0, 64, 127], &mut track);
    midi_event(0, &[0x90, 60, 100], &mut track);
    midi_event(240, &[0x80, 60, 0], &mut track);
    if let Some(tick) = pedal_off_tick {
        midi_event(tick - 240, &[0xb0, 64, 0], &mut track);
    }
    midi_event(0, &[0xff, 0x2f, 0], &mut track);
    let mut bytes = b"MThd".to_vec();
    bytes.extend(6u32.to_be_bytes());
    bytes.extend(0u16.to_be_bytes());
    bytes.extend(1u16.to_be_bytes());
    bytes.extend(480u16.to_be_bytes());
    midi_track(track, &mut bytes);
    bytes
}

fn format0_sustain_exceeds_standard_output_limit() -> Vec<u8> {
    format0_sustain_without_release(Some(200_000))
}

fn format0_note_off_after_pedal_up() -> Vec<u8> {
    let mut track = Vec::new();
    midi_event(0, &[0xb0, 64, 127], &mut track);
    midi_event(0, &[0x90, 60, 100], &mut track);
    midi_event(240, &[0xb0, 64, 0], &mut track);
    midi_event(240, &[0x80, 60, 0], &mut track);
    midi_event(0, &[0xff, 0x2f, 0], &mut track);
    let mut bytes = b"MThd".to_vec();
    bytes.extend(6u32.to_be_bytes());
    bytes.extend(0u16.to_be_bytes());
    bytes.extend(1u16.to_be_bytes());
    bytes.extend(480u16.to_be_bytes());
    midi_track(track, &mut bytes);
    bytes
}

fn midi_event(delta: u32, message: &[u8], track: &mut Vec<u8>) {
    track.extend(varlen(delta));
    track.extend_from_slice(message);
}

fn midi_track(events: Vec<u8>, bytes: &mut Vec<u8>) {
    bytes.extend(b"MTrk");
    bytes.extend((events.len() as u32).to_be_bytes());
    bytes.extend(events);
}

fn gm_format1(drum_note: u8) -> Vec<u8> {
    let mut bytes = b"MThd".to_vec();
    bytes.extend(6u32.to_be_bytes());
    bytes.extend(1u16.to_be_bytes());
    bytes.extend(3u16.to_be_bytes());
    bytes.extend(480u16.to_be_bytes());

    let mut melody = Vec::new();
    midi_event(0, &[0xc0, 0], &mut melody); // MIDI Program 0 -> GM 1
    midi_event(0, &[0x90, 60, 100], &mut melody);
    midi_event(240, &[0x80, 60, 0], &mut melody);
    midi_event(0, &[0x90, 62, 90], &mut melody); // sees track 1 Program 29
    midi_event(240, &[0x80, 62, 0], &mut melody);
    midi_event(0, &[0xc0, 127], &mut melody); // same-tick ordering, track 0 first
    midi_event(0, &[0x90, 64, 90], &mut melody); // MIDI Program 127 -> GM 128
    midi_event(240, &[0x80, 64, 0], &mut melody);
    midi_event(0, &[0x90, 67, 90], &mut melody); // held across track 1's Program 0
    midi_event(240, &[0x80, 67, 0], &mut melody);
    midi_event(0, &[0xff, 0x2f, 0], &mut melody);
    midi_track(melody, &mut bytes);

    let mut programs = Vec::new();
    midi_event(0, &[0xb0, 0, 0], &mut programs); // Bank Select MSB is diagnosed
    midi_event(0, &[0xb0, 64, 127], &mut programs); // Sustain is diagnosed
    midi_event(0, &[0xc0, 29], &mut programs);
    midi_event(240, &[0xc0, 0], &mut programs);
    midi_event(240, &[0xc0, 0], &mut programs);
    midi_event(0, &[0xff, 0x2f, 0], &mut programs);
    midi_track(programs, &mut bytes);

    let mut drums = Vec::new();
    midi_event(0, &[0xc9, 5], &mut drums); // Program Change does not select a kit
    midi_event(0, &[0x99, drum_note, 100], &mut drums);
    midi_event(120, &[0x89, drum_note, 0], &mut drums);
    midi_event(120, &[0x99, 81, 80], &mut drums);
    midi_event(120, &[0x89, 81, 0], &mut drums);
    midi_event(0, &[0xff, 0x2f, 0], &mut drums);
    midi_track(drums, &mut bytes);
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
    assert_eq!(
        format!("{:x}", sha2::Sha256::digest(&generated)),
        "aa86effa2c597cc7cb477fb35b65787a80c247c8b1c073496d06d60fb26d4cc4",
        "MP6a no-option Project bytes must remain unchanged"
    );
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
    assert_eq!(
        format!(
            "{:x}",
            sha2::Sha256::digest(fs::read(cwd.join("first.wav")).unwrap())
        ),
        "aa1b729b3337351aac2242d4ad7facaaa4f46bc865d87d5f14be6a1b40bbd020",
        "MP6a no-option WAV bytes must remain unchanged"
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
fn pitch_bend_import_supports_format0_and_shared_format1_channel_state() {
    for (index, bytes) in [PITCH_BEND_FORMAT0, PITCH_BEND_FORMAT1]
        .into_iter()
        .enumerate()
    {
        let cwd = dir();
        fs::write(cwd.join("source.mid"), bytes).unwrap();
        let first = cli(
            &cwd,
            &[
                "project",
                "import-midi",
                "source.mid",
                "--gm",
                "--pitch-bend",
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
        let json = fs::read(cwd.join("first.json")).unwrap();
        let text = String::from_utf8(json.clone()).unwrap();
        assert!(text.contains("\"pitch_curve\":["), "{text}");
        assert!(text.contains("\"interpolation\":\"step\""), "{text}");
        if index == 1 {
            assert!(text.contains("\"at\":\"1/2\",\"bpm\":\"60/1\""), "{text}");
            assert!(text.contains("\"at_gate_fraction\":\"1/7\""), "{text}");
            assert!(text.contains("\"at_gate_fraction\":\"3/7\""), "{text}");
        }
        let summary = String::from_utf8(first.stdout.clone()).unwrap();
        assert!(summary.contains("\"pitch_bend_range_semitones\":2"));
        assert!(summary.contains("\"gm_program_number\":39"));
        let validate = cli(&cwd, &["validate", "first.json"]);
        assert!(
            validate.status.success(),
            "{}",
            String::from_utf8_lossy(&validate.stderr)
        );
        let timeline = cli(
            &cwd,
            &["project", "timeline", "first.json", "--all", "--json"],
        );
        assert!(
            timeline.status.success(),
            "{}",
            String::from_utf8_lossy(&timeline.stderr)
        );
        assert!(String::from_utf8_lossy(&timeline.stdout).contains("\"interpolation\":\"step\""));
        let render = cli(&cwd, &["render", "first.json", "-o", "first.wav"]);
        assert!(
            render.status.success(),
            "{}",
            String::from_utf8_lossy(&render.stderr)
        );
        let range = cli(
            &cwd,
            &[
                "render",
                "first.json",
                "-o",
                "range.wav",
                "--range",
                "0s:1s",
            ],
        );
        assert!(
            range.status.success(),
            "{}",
            String::from_utf8_lossy(&range.stderr)
        );
        let (full_audio, _, _) = decode_wav(&fs::read(cwd.join("first.wav")).unwrap()).unwrap();
        let (range_audio, _, _) = decode_wav(&fs::read(cwd.join("range.wav")).unwrap()).unwrap();
        assert_eq!(range_audio.frame_count(), 48_000);
        for channel in 0..full_audio.channel_count() {
            assert_eq!(
                range_audio.channel(channel).unwrap(),
                &full_audio.channel(channel).unwrap()[..48_000]
            );
        }
        let second = cli(
            &cwd,
            &[
                "project",
                "import-midi",
                "source.mid",
                "--gm",
                "--pitch-bend",
                "-o",
                "second.json",
            ],
        );
        assert!(
            second.status.success(),
            "{}",
            String::from_utf8_lossy(&second.stderr)
        );
        assert_eq!(json, fs::read(cwd.join("second.json")).unwrap());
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
        assert!(index < 2);
    }
}

#[test]
fn pitch_bend_extends_through_sustain_and_rejects_non_pitch_capable_programs() {
    let cwd = dir();
    fs::write(cwd.join("source.mid"), PITCH_BEND_SUSTAIN_FORMAT1).unwrap();
    let output = cli(
        &cwd,
        &[
            "project",
            "import-midi",
            "source.mid",
            "--gm",
            "--sustain",
            "--pitch-bend",
            "-o",
            "sustained.json",
            "--json",
        ],
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let text = fs::read_to_string(cwd.join("sustained.json")).unwrap();
    let summary = String::from_utf8(output.stdout).unwrap();
    assert!(
        summary.contains("\"sustain_extended_notes\":1"),
        "{summary}"
    );
    assert!(text.contains("\"at_gate_fraction\":\"3/7\""), "{text}");
    assert!(summary.contains("\"pitch_bent_notes\":1"));

    // MIDI Program 0 maps to GM 1, which deliberately has no variable-pitch support.
    let mut unsupported = PITCH_BEND_FORMAT0.to_vec();
    let program_event = unsupported
        .windows(2)
        .position(|w| w == [0xc0, 38])
        .unwrap();
    unsupported[program_event + 1] = 0;
    fs::write(cwd.join("unsupported.mid"), unsupported).unwrap();
    let output = cli(
        &cwd,
        &[
            "project",
            "import-midi",
            "unsupported.mid",
            "--gm",
            "--pitch-bend",
            "-o",
            "unsupported.json",
        ],
    );
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("only GM Program 39"));
    assert!(!cwd.join("unsupported.json").exists());

    fs::write(cwd.join("default-piano.mid"), PITCH_BEND_FORMAT0).unwrap();
    let output = cli(
        &cwd,
        &[
            "project",
            "import-midi",
            "default-piano.mid",
            "--pitch-bend",
            "-o",
            "default-piano.json",
        ],
    );
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("GM Program 1"));
    assert!(!cwd.join("default-piano.json").exists());
}

#[test]
fn pitch_bend_rejects_rpn_range_changes_and_ignores_channel_ten_percussion() {
    let cwd = dir();
    fs::write(cwd.join("rpn.mid"), format0_with_pitch_range_rpn()).unwrap();
    let output = cli(
        &cwd,
        &[
            "project",
            "import-midi",
            "rpn.mid",
            "--gm",
            "--pitch-bend",
            "-o",
            "rpn.json",
        ],
    );
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("fixed ±2 semitone range"));
    assert!(!cwd.join("rpn.json").exists());

    let mut percussion = PITCH_BEND_FORMAT0.to_vec();
    let program = percussion
        .windows(2)
        .position(|pair| pair == [0xc0, 38])
        .unwrap();
    percussion[program] = 0xc9;
    // Rewrite the channel nibble on all event statuses, leaving meta data intact.
    for byte in &mut percussion {
        *byte = match *byte {
            0xe0 => 0xe9,
            0x90 => 0x99,
            0x80 => 0x89,
            value => value,
        };
    }
    fs::write(cwd.join("percussion.mid"), percussion).unwrap();
    let output = cli(
        &cwd,
        &[
            "project",
            "import-midi",
            "percussion.mid",
            "--gm",
            "--pitch-bend",
            "-o",
            "percussion.json",
        ],
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        String::from_utf8_lossy(&output.stderr)
            .contains("Pitch Bend on Channel 10 is ignored for GM percussion")
    );
    let project = fs::read_to_string(cwd.join("percussion.json")).unwrap();
    assert!(!project.contains("pitch_curve"));
}

#[test]
fn pitch_bend_collapses_same_frame_events_to_the_last_ordered_value() {
    let cwd = dir();
    fs::write(
        cwd.join("collision.mid"),
        format0_bends_quantizing_to_one_frame(),
    )
    .unwrap();
    let output = cli(
        &cwd,
        &[
            "project",
            "import-midi",
            "collision.mid",
            "--gm",
            "--pitch-bend",
            "-o",
            "collision.json",
            "--json",
        ],
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(String::from_utf8_lossy(&output.stderr).contains("shared a converted frame"));
    let summary = String::from_utf8(output.stdout).unwrap();
    assert!(summary.contains("\"pitch_bend_collapsed_frame_events\":1"));
    let project = fs::read_to_string(cwd.join("collision.json")).unwrap();
    assert!(project.contains("\"ratio\":1.059470565633113"), "{project}");
    assert!(
        !project.contains("\"ratio\":1.029305865927671"),
        "{project}"
    );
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

    let gm = cli(
        &cwd,
        &[
            "project",
            "import-midi",
            "format0.mid",
            "--gm",
            "-o",
            "format0-gm.json",
            "--json",
        ],
    );
    assert!(
        gm.status.success(),
        "{}",
        String::from_utf8_lossy(&gm.stderr)
    );
    let gm_summary = String::from_utf8(gm.stdout).unwrap();
    assert!(gm_summary.contains("\"gm_mapping_enabled\":true"));
    assert!(gm_summary.contains("\"midi_program_number\":0,\"gm_program_number\":1"));
    let validate = cli(&cwd, &["validate", "format0-gm.json"]);
    assert!(
        validate.status.success(),
        "{}",
        String::from_utf8_lossy(&validate.stderr)
    );
    let render = cli(&cwd, &["render", "format0-gm.json", "-o", "format0-gm.wav"]);
    assert!(
        render.status.success(),
        "{}",
        String::from_utf8_lossy(&render.stderr)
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

#[test]
fn gm_option_maps_program_state_and_channel_ten_percussion_deterministically() {
    let cwd = dir();
    fs::write(cwd.join("gm.mid"), FORMAT1_GM).unwrap();
    let imported = cli(
        &cwd,
        &[
            "project",
            "import-midi",
            "gm.mid",
            "--gm",
            "-o",
            "gm.json",
            "--json",
        ],
    );
    assert!(
        imported.status.success(),
        "{}",
        String::from_utf8_lossy(&imported.stderr)
    );
    let summary = String::from_utf8(imported.stdout).unwrap();
    assert!(summary.contains("\"midi_program_number\":0,\"gm_program_number\":1"));
    assert!(summary.contains("\"midi_program_number\":29,\"gm_program_number\":30"));
    assert!(summary.contains("\"midi_program_number\":127,\"gm_program_number\":128"));
    assert!(summary.contains("\"kind\":\"gm_percussion\""));
    assert!(summary.contains("\"gm_mapping_enabled\":true"));
    assert!(summary.contains("\"kind\":\"MidiPortUnsupported\",\"port\":1"));
    assert!(String::from_utf8_lossy(&imported.stderr).contains("single MIDI Port"));

    let project = fs::read(cwd.join("gm.json")).unwrap();
    let json = String::from_utf8(project.clone()).unwrap();
    assert!(json.contains("\"track_0_channel_0_program_1\""));
    assert!(json.contains("\"track_0_channel_0_program_30\""));
    assert!(json.contains("\"track_0_channel_0_program_128\""));
    assert!(json.contains("\"kind\":\"gm_percussion\",\"value\":35"));
    assert!(json.contains("\"kind\":\"gm_percussion\",\"value\":81"));
    assert!(json.contains("\"field\":\"gm_percussion_note_number\""));
    let validate = cli(&cwd, &["validate", "gm.json"]);
    assert!(
        validate.status.success(),
        "{}",
        String::from_utf8_lossy(&validate.stderr)
    );
    let first = cli(&cwd, &["render", "gm.json", "-o", "gm.wav"]);
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    let first_wav = fs::read(cwd.join("gm.wav")).unwrap();

    let second = cli(
        &cwd,
        &[
            "project",
            "import-midi",
            "gm.mid",
            "--gm",
            "-o",
            "gm-again.json",
        ],
    );
    assert!(second.status.success());
    assert_eq!(project, fs::read(cwd.join("gm-again.json")).unwrap());
    let second = cli(&cwd, &["render", "gm-again.json", "-o", "gm-again.wav"]);
    assert!(second.status.success());
    assert_eq!(first_wav, fs::read(cwd.join("gm-again.wav")).unwrap());

    fs::write(cwd.join("diagnostics.mid"), gm_format1(35)).unwrap();
    let diagnostics = cli(
        &cwd,
        &[
            "project",
            "import-midi",
            "diagnostics.mid",
            "--gm",
            "-o",
            "diagnostics.json",
            "--json",
        ],
    );
    assert!(diagnostics.status.success());
    let diagnostics_summary = String::from_utf8(diagnostics.stdout).unwrap();
    assert!(diagnostics_summary.contains("\"kind\":\"BankSelectUnsupported\""));
    assert!(diagnostics_summary.contains("\"kind\":\"SustainPedalUnsupported\""));
    assert!(diagnostics_summary.contains("\"kind\":\"ProgramChangeIgnoredOnChannel10\""));
    let warnings = String::from_utf8_lossy(&diagnostics.stderr);
    assert!(warnings.contains("Bank Select"));
    assert!(warnings.contains("Sustain Pedal"));
    assert!(warnings.contains("does not select a drum kit"));

    fs::write(cwd.join("controls.mid"), FORMAT1).unwrap();
    let controls = cli(
        &cwd,
        &[
            "project",
            "import-midi",
            "controls.mid",
            "--gm",
            "-o",
            "controls.json",
            "--json",
        ],
    );
    assert!(controls.status.success());
    let controls_summary = String::from_utf8(controls.stdout).unwrap();
    assert!(controls_summary.contains("\"kind\":\"ControlChangeUnsupported\""));
    assert!(controls_summary.contains("\"kind\":\"PitchBend\""));
    assert!(
        controls_summary.contains("track_1_channel_0_program_5"),
        "{controls_summary}"
    );
    assert!(
        controls_summary.contains("track_2_channel_1_program_1"),
        "{controls_summary}"
    );
    let _ = fs::remove_dir_all(cwd);
}

#[test]
fn gm_percussion_out_of_range_is_diagnosed_and_no_project_is_written() {
    let cwd = dir();
    for (note, output) in [(34, "too-low.json"), (82, "too-high.json")] {
        fs::write(cwd.join("bad-drum.mid"), gm_format1(note)).unwrap();
        let rejected = cli(
            &cwd,
            &[
                "project",
                "import-midi",
                "bad-drum.mid",
                "--gm",
                "-o",
                output,
            ],
        );
        assert!(!rejected.status.success());
        assert!(
            String::from_utf8_lossy(&rejected.stderr)
                .contains("outside the supported GM range 35..=81")
        );
        assert!(!cwd.join(output).exists());
    }
    let _ = fs::remove_dir_all(cwd);
}

#[test]
fn sustain_import_handles_format0_format1_channels_fifo_order_tempo_and_diagnostics() {
    let cwd = dir();
    fs::write(cwd.join("sustain0.mid"), SUSTAIN_FORMAT0).unwrap();
    let format0 = cli(
        &cwd,
        &[
            "project",
            "import-midi",
            "sustain0.mid",
            "--sustain",
            "-o",
            "sustain0.json",
            "--json",
        ],
    );
    assert!(
        format0.status.success(),
        "{}",
        String::from_utf8_lossy(&format0.stderr)
    );
    let format0_summary = String::from_utf8(format0.stdout).unwrap();
    assert!(format0_summary.contains("\"sustain_applied\":true"));
    assert!(format0_summary.contains("\"sustain_extended_notes\":1"));
    assert!(!format0_summary.contains("SustainPedalUnsupported"));
    let format0_project = fs::read(cwd.join("sustain0.json")).unwrap();
    let format0_text = String::from_utf8(format0_project.clone()).unwrap();
    assert!(format0_text.contains("\"length\": \"1/1\""));
    assert!(format0_text.contains("\"duration\":\"1/1\",\"gate\":\"1/1\""));
    assert!(cli(&cwd, &["validate", "sustain0.json"]).status.success());
    for output in ["sustain0.wav", "sustain0-again.wav"] {
        let rendered = cli(&cwd, &["render", "sustain0.json", "-o", output]);
        assert!(
            rendered.status.success(),
            "{}",
            String::from_utf8_lossy(&rendered.stderr)
        );
    }
    assert_eq!(
        fs::read(cwd.join("sustain0.wav")).unwrap(),
        fs::read(cwd.join("sustain0-again.wav")).unwrap()
    );

    fs::write(cwd.join("sustain1.mid"), SUSTAIN_FORMAT1).unwrap();
    let format1 = cli(
        &cwd,
        &[
            "project",
            "import-midi",
            "sustain1.mid",
            "--gm",
            "--sustain",
            "-o",
            "sustain1.json",
            "--json",
        ],
    );
    assert!(
        format1.status.success(),
        "{}",
        String::from_utf8_lossy(&format1.stderr)
    );
    let summary = String::from_utf8(format1.stdout).unwrap();
    assert!(summary.contains("\"sustain_applied\":true"), "{summary}");
    assert!(
        summary.contains("\"sustain_extended_notes\":4"),
        "{summary}"
    );
    assert!(!summary.contains("SustainPedalUnsupported"), "{summary}");
    assert!(summary.contains("AllSoundOffUnsupported"), "{summary}");
    assert!(
        summary.contains("ResetAllControllersUnsupported"),
        "{summary}"
    );
    assert!(summary.contains("AllNotesOffUnsupported"), "{summary}");
    assert!(summary.contains("\"gm_program_number\":5"), "{summary}");
    assert!(summary.contains("\"gm_program_number\":30"), "{summary}");
    let project = fs::read(cwd.join("sustain1.json")).unwrap();
    let project_text = String::from_utf8(project).unwrap();
    assert!(project_text.contains("\"at\":\"1/2\",\"bpm\":\"150/1\""));
    assert!(project_text.contains("\"track_1_channel_0_program_5\": {\"length\": \"1/1\""));
    assert!(project_text.contains("\"track_1_channel_0_program_30\": {\"length\": \"3/2\""));
    assert!(project_text.contains("\"duration\":\"3/4\",\"gate\":\"3/4\""));
    assert!(project_text.contains("\"duration\":\"7/8\",\"gate\":\"7/8\""));
    assert!(project_text.contains("\"duration\":\"2/3\",\"gate\":\"2/3\""));
    assert!(project_text.contains("\"duration\":\"1/8\",\"gate\":\"1/8\""));
    assert!(project_text.contains("\"track_1_channel_9\": {\"length\": \"1/2\""));
    assert!(cli(&cwd, &["validate", "sustain1.json"]).status.success());
    let first = cli(&cwd, &["render", "sustain1.json", "-o", "sustain1.wav"]);
    let second = cli(
        &cwd,
        &["render", "sustain1.json", "-o", "sustain1-again.wav"],
    );
    assert!(first.status.success());
    assert!(second.status.success());
    assert_eq!(
        fs::read(cwd.join("sustain1.wav")).unwrap(),
        fs::read(cwd.join("sustain1-again.wav")).unwrap()
    );
    let repeated = cli(
        &cwd,
        &[
            "project",
            "import-midi",
            "sustain1.mid",
            "--gm",
            "--sustain",
            "-o",
            "sustain1-again.json",
        ],
    );
    assert!(repeated.status.success());
    assert_eq!(
        fs::read(cwd.join("sustain1.json")).unwrap(),
        fs::read(cwd.join("sustain1-again.json")).unwrap()
    );

    fs::write(
        cwd.join("held-through-pedal-off.mid"),
        format0_note_off_after_pedal_up(),
    )
    .unwrap();
    let held = cli(
        &cwd,
        &[
            "project",
            "import-midi",
            "held-through-pedal-off.mid",
            "--sustain",
            "-o",
            "held-through-pedal-off.json",
            "--json",
        ],
    );
    assert!(held.status.success());
    let held_summary = String::from_utf8(held.stdout).unwrap();
    assert!(held_summary.contains("\"sustain_extended_notes\":0"));
    let held_project = fs::read_to_string(cwd.join("held-through-pedal-off.json")).unwrap();
    assert!(held_project.contains("\"duration\":\"1/1\",\"gate\":\"1/1\""));

    fs::write(cwd.join("ported.mid"), FORMAT1_GM).unwrap();
    let ported = cli(
        &cwd,
        &[
            "project",
            "import-midi",
            "ported.mid",
            "--sustain",
            "-o",
            "ported-sustain.json",
        ],
    );
    assert!(!ported.status.success());
    assert!(String::from_utf8_lossy(&ported.stderr).contains("nonzero MIDI Port"));
    assert!(!cwd.join("ported-sustain.json").exists());

    fs::write(
        cwd.join("unreleased.mid"),
        format0_sustain_without_release(None),
    )
    .unwrap();
    let unreleased = cli(
        &cwd,
        &[
            "project",
            "import-midi",
            "unreleased.mid",
            "--sustain",
            "-o",
            "unreleased.json",
        ],
    );
    assert!(!unreleased.status.success());
    assert!(String::from_utf8_lossy(&unreleased.stderr).contains("remains on at end of file"));
    assert!(!cwd.join("unreleased.json").exists());

    fs::write(
        cwd.join("too-long.mid"),
        format0_sustain_exceeds_standard_output_limit(),
    )
    .unwrap();
    let over_limit = cli(
        &cwd,
        &[
            "project",
            "import-midi",
            "too-long.mid",
            "--sustain",
            "-o",
            "too-long.json",
        ],
    );
    assert!(!over_limit.status.success());
    assert!(String::from_utf8_lossy(&over_limit.stderr).contains("output_frames requires"));
    assert!(!cwd.join("too-long.json").exists());
    let _ = fs::remove_dir_all(cwd);
}

#[test]
fn expression_import_maps_cc7_cc11_by_channel_through_tempo_and_sustain() {
    let cwd = dir();
    fs::write(cwd.join("expression0.mid"), EXPRESSION_FORMAT0).unwrap();
    let first = cli(
        &cwd,
        &[
            "project",
            "import-midi",
            "expression0.mid",
            "--expression",
            "-o",
            "expression0.json",
            "--json",
        ],
    );
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    let summary = String::from_utf8(first.stdout).unwrap();
    assert!(summary.contains("\"expression_applied\":true"), "{summary}");
    assert!(
        summary.contains("\"expression_curved_notes\":1"),
        "{summary}"
    );
    assert!(!summary.contains("ChannelVolumeUnsupported"), "{summary}");
    assert!(
        summary.contains("ResetAllControllersUnsupported"),
        "{summary}"
    );
    let project = fs::read_to_string(cwd.join("expression0.json")).unwrap();
    assert!(
        project.contains(
            "\"at_gate_fraction\":\"0/1\",\"gain\":0.50393700787401574,\"interpolation\":\"step\""
        ),
        "{project}"
    );
    assert!(project.contains(
        "\"at_gate_fraction\":\"1/4\",\"gain\":0.25395250790501583,\"interpolation\":\"step\""
    ));
    assert!(project.contains(
        "\"at_gate_fraction\":\"1/2\",\"gain\":0.50393700787401574,\"interpolation\":\"step\""
    ));
    assert_eq!(project.matches("\"at_gate_fraction\"").count(), 3);
    let validate = cli(&cwd, &["validate", "expression0.json", "--json"]);
    assert!(
        validate.status.success(),
        "{}",
        String::from_utf8_lossy(&validate.stdout)
    );
    let first_render = cli(
        &cwd,
        &["render", "expression0.json", "-o", "expression0.wav"],
    );
    assert!(
        first_render.status.success(),
        "{}",
        String::from_utf8_lossy(&first_render.stderr)
    );
    let original_wav = fs::read(cwd.join("expression0.wav")).unwrap();
    let rerender = cli(
        &cwd,
        &["render", "expression0.json", "-o", "expression0-again.wav"],
    );
    assert!(rerender.status.success());
    assert_eq!(
        original_wav,
        fs::read(cwd.join("expression0-again.wav")).unwrap()
    );
    let range = cli(
        &cwd,
        &[
            "render",
            "expression0.json",
            "--range",
            "5000f:15000f",
            "-o",
            "expression0-range.wav",
        ],
    );
    assert!(
        range.status.success(),
        "{}",
        String::from_utf8_lossy(&range.stderr)
    );
    let whole = decode_wav(&original_wav).unwrap().0;
    let ranged = decode_wav(&fs::read(cwd.join("expression0-range.wav")).unwrap())
        .unwrap()
        .0;
    for channel in 0..whole.channel_count() {
        assert_eq!(
            ranged.channel(channel).unwrap(),
            &whole.channel(channel).unwrap()[5_000..15_000]
        );
    }
    let repeated_import = cli(
        &cwd,
        &[
            "project",
            "import-midi",
            "expression0.mid",
            "--expression",
            "-o",
            "expression0-repeat.json",
        ],
    );
    assert!(repeated_import.status.success());
    assert_eq!(
        fs::read(cwd.join("expression0.json")).unwrap(),
        fs::read(cwd.join("expression0-repeat.json")).unwrap()
    );

    fs::write(cwd.join("expression1.mid"), EXPRESSION_FORMAT1).unwrap();
    let format1 = cli(
        &cwd,
        &[
            "project",
            "import-midi",
            "expression1.mid",
            "--gm",
            "--expression",
            "-o",
            "expression1.json",
            "--json",
        ],
    );
    assert!(
        format1.status.success(),
        "{}",
        String::from_utf8_lossy(&format1.stderr)
    );
    let format1_project = fs::read_to_string(cwd.join("expression1.json")).unwrap();
    assert!(format1_project.contains("\"duration\":\"1/1\",\"gate\":\"1/1\""));
    assert!(format1_project.contains("\"at_gate_fraction\":\"0/1\",\"gain\":0.50393700787401574"));
    assert!(format1_project.contains("\"at_gate_fraction\":\"1/3\",\"gain\":0.25395250790501583"));
    assert!(
        cli(&cwd, &["validate", "expression1.json"])
            .status
            .success()
    );

    fs::write(
        cwd.join("expression-sustain.mid"),
        EXPRESSION_SUSTAIN_FORMAT1,
    )
    .unwrap();
    let sustained = cli(
        &cwd,
        &[
            "project",
            "import-midi",
            "expression-sustain.mid",
            "--sustain",
            "--expression",
            "-o",
            "expression-sustain.json",
            "--json",
        ],
    );
    assert!(
        sustained.status.success(),
        "{}",
        String::from_utf8_lossy(&sustained.stderr)
    );
    let sustained_project = fs::read_to_string(cwd.join("expression-sustain.json")).unwrap();
    assert!(sustained_project.contains("\"duration\":\"2/1\",\"gate\":\"2/1\""));
    assert!(
        sustained_project.contains("\"at_gate_fraction\":\"3/4\",\"gain\":0.50393700787401574")
    );
    assert!(
        cli(&cwd, &["validate", "expression-sustain.json"])
            .status
            .success()
    );
    fs::remove_dir_all(cwd).unwrap();
}

#[test]
fn midi_import_all_supported_options_compose_with_shared_format1_state() {
    let cwd = dir();
    fs::write(cwd.join("combined.mid"), format1_all_import_options()).unwrap();
    let imported = cli(
        &cwd,
        &[
            "project",
            "import-midi",
            "combined.mid",
            "--gm",
            "--sustain",
            "--pitch-bend",
            "--expression",
            "-o",
            "combined.json",
            "--json",
        ],
    );
    assert!(
        imported.status.success(),
        "{}",
        String::from_utf8_lossy(&imported.stderr)
    );
    let summary = String::from_utf8(imported.stdout).unwrap();
    assert!(summary.contains("\"sustain_applied\":true"), "{summary}");
    assert!(summary.contains("\"pitch_bend_applied\":true"), "{summary}");
    assert!(summary.contains("\"expression_applied\":true"), "{summary}");
    let project = fs::read_to_string(cwd.join("combined.json")).unwrap();
    assert!(project.contains("\"program_number\": {\"kind\": \"literal\", \"value\": 39}"));
    assert!(project.contains("\"duration\":\"2/1\",\"gate\":\"2/1\""));
    assert!(project.contains("\"pitch_curve\":["));
    assert!(project.contains("\"amplitude_curve\":["));
    assert!(cli(&cwd, &["validate", "combined.json"]).status.success());
    let render = cli(&cwd, &["render", "combined.json", "-o", "combined.wav"]);
    assert!(
        render.status.success(),
        "{}",
        String::from_utf8_lossy(&render.stderr)
    );
    let rerender = cli(
        &cwd,
        &["render", "combined.json", "-o", "combined-again.wav"],
    );
    assert!(rerender.status.success());
    assert_eq!(
        fs::read(cwd.join("combined.wav")).unwrap(),
        fs::read(cwd.join("combined-again.wav")).unwrap()
    );
    fs::remove_dir_all(cwd).unwrap();
}

#[test]
fn expression_import_covers_percussion_pitch_bend_collisions_and_point_limit() {
    let cwd = dir();
    fs::write(cwd.join("drum.mid"), format0_channel9_expression()).unwrap();
    let drum = cli(
        &cwd,
        &[
            "project",
            "import-midi",
            "drum.mid",
            "--gm",
            "--expression",
            "-o",
            "drum.json",
            "--json",
        ],
    );
    assert!(
        drum.status.success(),
        "{}",
        String::from_utf8_lossy(&drum.stderr)
    );
    let drum_project = fs::read_to_string(cwd.join("drum.json")).unwrap();
    assert!(drum_project.contains("\"kind\":\"gm_percussion\""));
    assert!(
        drum_project.contains(
            "\"at_gate_fraction\":\"0/1\",\"gain\":0.00000000000000000,\"interpolation\":\"step\""
        ),
        "{drum_project}"
    );
    assert!(cli(&cwd, &["validate", "drum.json"]).status.success());
    assert!(
        cli(&cwd, &["render", "drum.json", "-o", "drum.wav"])
            .status
            .success()
    );

    fs::write(
        cwd.join("combined.mid"),
        format0_expression_with_pitch_bend(),
    )
    .unwrap();
    let combined = cli(
        &cwd,
        &[
            "project",
            "import-midi",
            "combined.mid",
            "--gm",
            "--pitch-bend",
            "--expression",
            "-o",
            "combined.json",
        ],
    );
    assert!(
        combined.status.success(),
        "{}",
        String::from_utf8_lossy(&combined.stderr)
    );
    let combined_project = fs::read_to_string(cwd.join("combined.json")).unwrap();
    assert!(combined_project.contains("\"pitch_curve\":["));
    assert!(combined_project.contains("\"amplitude_curve\":["));
    assert!(cli(&cwd, &["validate", "combined.json"]).status.success());

    fs::write(cwd.join("same-frame.mid"), format0_expression_same_frame()).unwrap();
    let same_frame = cli(
        &cwd,
        &[
            "project",
            "import-midi",
            "same-frame.mid",
            "--expression",
            "-o",
            "same-frame.json",
            "--json",
        ],
    );
    assert!(
        same_frame.status.success(),
        "{}",
        String::from_utf8_lossy(&same_frame.stderr)
    );
    assert!(
        String::from_utf8_lossy(&same_frame.stdout)
            .contains("\"expression_collapsed_frame_events\":1")
    );
    let same_frame_project = fs::read_to_string(cwd.join("same-frame.json")).unwrap();
    assert!(same_frame_project.contains("\"amplitude_curve\":[{\"at_gate_fraction\":\"0/1\",\"gain\":0.25395250790501583,\"interpolation\":\"step\"}]"));

    for (changes, should_succeed) in [(255, true), (256, false)] {
        fs::write(
            cwd.join("many-events.mid"),
            format0_expression_change_count(changes),
        )
        .unwrap();
        let result = cli(
            &cwd,
            &[
                "project",
                "import-midi",
                "many-events.mid",
                "--expression",
                "-o",
                "many-events.json",
            ],
        );
        assert_eq!(
            result.status.success(),
            should_succeed,
            "{changes} events: {}",
            String::from_utf8_lossy(&result.stderr)
        );
        if should_succeed {
            let imported = fs::read_to_string(cwd.join("many-events.json")).unwrap();
            assert_eq!(imported.matches("\"at_gate_fraction\"").count(), 256);
            fs::remove_file(cwd.join("many-events.json")).unwrap();
        } else {
            assert!(
                String::from_utf8_lossy(&result.stderr)
                    .contains("more than 256 Amplitude Curve points")
            );
            assert!(!cwd.join("many-events.json").exists());
        }
    }
    fs::remove_dir_all(cwd).unwrap();
}

#[test]
fn expression_import_defaults_isolates_channels_and_preserves_duplicate_note_state() {
    let cwd = dir();
    fs::write(cwd.join("unity.mid"), format0()).unwrap();
    let unity = cli(
        &cwd,
        &[
            "project",
            "import-midi",
            "unity.mid",
            "--expression",
            "-o",
            "unity.json",
            "--json",
        ],
    );
    assert!(
        unity.status.success(),
        "{}",
        String::from_utf8_lossy(&unity.stderr)
    );
    let unity_summary = String::from_utf8(unity.stdout).unwrap();
    assert!(unity_summary.contains("\"expression_curved_notes\":0"));
    assert!(
        !fs::read_to_string(cwd.join("unity.json"))
            .unwrap()
            .contains("amplitude_curve")
    );

    for (name, controller) in [("cc7", 7), ("cc11", 11)] {
        fs::write(
            cwd.join(format!("{name}.mid")),
            format0_single_expression_controller(controller, 64),
        )
        .unwrap();
        let single = cli(
            &cwd,
            &[
                "project",
                "import-midi",
                &format!("{name}.mid"),
                "--expression",
                "-o",
                &format!("{name}.json"),
                "--json",
            ],
        );
        assert!(
            single.status.success(),
            "{}",
            String::from_utf8_lossy(&single.stderr)
        );
        assert!(
            fs::read_to_string(cwd.join(format!("{name}.json")))
                .unwrap()
                .contains("amplitude_curve")
        );
        assert!(
            fs::read_to_string(cwd.join(format!("{name}.json")))
                .unwrap()
                .contains("\"gain\":0.50393700787401574")
        );
    }

    fs::write(
        cwd.join("channels.mid"),
        format0_expression_channel_isolation(),
    )
    .unwrap();
    let channels = cli(
        &cwd,
        &[
            "project",
            "import-midi",
            "channels.mid",
            "--expression",
            "-o",
            "channels.json",
            "--json",
        ],
    );
    assert!(
        channels.status.success(),
        "{}",
        String::from_utf8_lossy(&channels.stderr)
    );
    let channels_summary = String::from_utf8(channels.stdout).unwrap();
    assert!(channels_summary.contains("\"expression_curved_notes\":1"));
    let channels_project = fs::read_to_string(cwd.join("channels.json")).unwrap();
    assert_eq!(channels_project.matches("\"amplitude_curve\":[").count(), 1);
    assert!(channels_project.contains("track_0_channel_1"));

    fs::write(
        cwd.join("duplicates.mid"),
        format0_duplicate_notes_with_expression(),
    )
    .unwrap();
    let duplicates = cli(
        &cwd,
        &[
            "project",
            "import-midi",
            "duplicates.mid",
            "--expression",
            "-o",
            "duplicates.json",
            "--json",
        ],
    );
    assert!(
        duplicates.status.success(),
        "{}",
        String::from_utf8_lossy(&duplicates.stderr)
    );
    let duplicates_summary = String::from_utf8(duplicates.stdout).unwrap();
    assert!(duplicates_summary.contains("\"expression_curved_notes\":2"));
    let duplicates_project = fs::read_to_string(cwd.join("duplicates.json")).unwrap();
    assert_eq!(
        duplicates_project.matches("\"amplitude_curve\":[").count(),
        2
    );

    for (name, controller, diagnostic) in [
        ("volume-lsb", 39, "ChannelVolumeLsbUnsupported"),
        ("expression-lsb", 43, "ExpressionLsbUnsupported"),
    ] {
        fs::write(
            cwd.join(format!("{name}.mid")),
            format0_single_expression_controller(controller, 64),
        )
        .unwrap();
        let lsb_result = cli(
            &cwd,
            &[
                "project",
                "import-midi",
                &format!("{name}.mid"),
                "--expression",
                "-o",
                &format!("{name}.json"),
                "--json",
            ],
        );
        assert!(lsb_result.status.success());
        let lsb_summary = String::from_utf8(lsb_result.stdout).unwrap();
        assert!(lsb_summary.contains(diagnostic));
        assert!(lsb_summary.contains("\"expression_curved_notes\":0"));
    }

    fs::write(cwd.join("ported.mid"), FORMAT1_GM).unwrap();
    let ported = cli(
        &cwd,
        &[
            "project",
            "import-midi",
            "ported.mid",
            "--expression",
            "-o",
            "ported-expression.json",
        ],
    );
    assert!(!ported.status.success());
    assert!(String::from_utf8_lossy(&ported.stderr).contains("nonzero MIDI Port"));
    assert!(!cwd.join("ported-expression.json").exists());
    fs::remove_dir_all(cwd).unwrap();
}
