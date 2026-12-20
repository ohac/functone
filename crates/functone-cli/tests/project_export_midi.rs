use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
    sync::atomic::{AtomicUsize, Ordering},
};

use functone_core::SampleRate;
use functone_seq::{Rational, midi::import_smf_with_programs};

const MP6A: &[u8] = include_bytes!("../../../examples/midi/format1_tempo_channels.mid");
const MP6B: &[u8] = include_bytes!("../../../examples/midi/program_mapping_and_drums.mid");
const SUSTAIN_FORMAT0: &[u8] = include_bytes!("../../../examples/midi/sustain_format0.mid");
const SWING_PROJECT: &[u8] =
    include_bytes!("../../../examples/early_cli/mp3b_swing_amplitude_ramp_project.json");
const PER_NOTE_RELEASE: &[u8] =
    include_bytes!("../../../examples/authoring/gm_percussion_per_note_release.json");
const PER_NOTE_ENVELOPE: &[u8] =
    include_bytes!("../../../examples/authoring/gm_percussion_per_note_envelope.json");
const SINE_PITCH_CURVE: &[u8] = include_bytes!("../../../examples/authoring/sine_pitch_curve.json");
const FORMANT_CURVES: &[u8] =
    include_bytes!("../../../examples/authoring/formant_synth_note_formant_curves.json");
const AMPLITUDE_CURVE: &[u8] =
    include_bytes!("../../../examples/authoring/per_note_amplitude_curve.json");
const SAMPLE_WAV: &[u8] =
    include_bytes!("../../../examples/early_cli/one_shot/assets/generated_cymbal.wav");
static NEXT: AtomicUsize = AtomicUsize::new(0);

fn dir() -> PathBuf {
    let path = std::env::temp_dir().join(format!(
        "functone-midi-export-{}-{}",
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

fn multi_track_midi(count: u16) -> Vec<u8> {
    let mut bytes = b"MThd".to_vec();
    bytes.extend(6_u32.to_be_bytes());
    bytes.extend(1_u16.to_be_bytes());
    bytes.extend(count.to_be_bytes());
    bytes.extend(480_u16.to_be_bytes());
    for index in 0..count {
        let key = 48 + (index % 48) as u8;
        let track = [
            0, 0x90, key, 100, 0x81, 0x70, 0x80, key, 0, 0, 0xff, 0x2f, 0,
        ];
        bytes.extend(b"MTrk");
        bytes.extend((track.len() as u32).to_be_bytes());
        bytes.extend(track);
    }
    bytes
}

#[test]
fn mp6a_and_mp6b_import_projects_export_deterministically_and_reimport_semantically() {
    for (fixture, stem) in [(MP6A, "mp6a"), (MP6B, "mp6b")] {
        let cwd = dir();
        fs::write(cwd.join("source.mid"), fixture).unwrap();
        let imported = cli(
            &cwd,
            &[
                "project",
                "import-midi",
                "source.mid",
                "--gm",
                "-o",
                "project.json",
            ],
        );
        assert!(
            imported.status.success(),
            "{}",
            String::from_utf8_lossy(&imported.stderr)
        );
        let first = cli(
            &cwd,
            &[
                "project",
                "export-midi",
                "project.json",
                "-o",
                "first.mid",
                "--json",
            ],
        );
        assert!(
            first.status.success(),
            "{}",
            String::from_utf8_lossy(&first.stderr)
        );
        let first_summary = String::from_utf8(first.stdout).unwrap();
        assert!(
            first_summary.contains("\"audio_rendered\":false"),
            "{first_summary}"
        );
        assert!(first_summary.contains("\"format\":1"), "{first_summary}");
        let first_bytes = fs::read(cwd.join("first.mid")).unwrap();
        let second = cli(
            &cwd,
            &["project", "export-midi", "project.json", "-o", "second.mid"],
        );
        assert!(
            second.status.success(),
            "{}",
            String::from_utf8_lossy(&second.stderr)
        );
        assert_eq!(first_bytes, fs::read(cwd.join("second.mid")).unwrap());

        let rate = SampleRate::new(48_000).unwrap();
        let first_song = import_smf_with_programs(&first_bytes, rate).unwrap();
        assert!(
            !first_song.program_changes.is_empty(),
            "{stem}: GM Program Changes should be emitted"
        );
        assert_eq!(
            first_song
                .song
                .tracks
                .iter()
                .flat_map(|track| &track.notes)
                .filter(|note| note.channel == 9)
                .count(),
            if stem == "mp6b" { 2 } else { 0 },
            "{stem}: percussion must use MIDI Channel 10"
        );
        let project_again = cli(
            &cwd,
            &[
                "project",
                "import-midi",
                "first.mid",
                "--gm",
                "-o",
                "again.json",
            ],
        );
        assert!(
            project_again.status.success(),
            "{}",
            String::from_utf8_lossy(&project_again.stderr)
        );
        let validate = cli(&cwd, &["validate", "again.json"]);
        assert!(
            validate.status.success(),
            "{}",
            String::from_utf8_lossy(&validate.stderr)
        );
        let export_again = cli(
            &cwd,
            &["project", "export-midi", "again.json", "-o", "third.mid"],
        );
        assert!(
            export_again.status.success(),
            "{}",
            String::from_utf8_lossy(&export_again.stderr)
        );
        let third_song =
            import_smf_with_programs(&fs::read(cwd.join("third.mid")).unwrap(), rate).unwrap();
        assert_eq!(
            semantic_signature(&first_song),
            semantic_signature(&third_song),
            "{stem}: MIDI → Project → MIDI semantics"
        );
        assert_eq!(
            tempo_signature(&first_song),
            tempo_signature(&third_song),
            "{stem}: Tempo Map round-trip"
        );
        let _ = fs::remove_dir_all(cwd);
    }
}

#[test]
fn nested_repeat_swing_and_tempo_map_are_exported_after_sequence_expansion() {
    let cwd = dir();
    fs::create_dir_all(cwd.join("one_shot/assets")).unwrap();
    let swing_project = String::from_utf8(SWING_PROJECT.to_vec()).unwrap().replace(
        "\"id\": \"hat\", \"start\": \"1/1\"",
        "\"id\": \"hat\", \"start\": \"1/2\"",
    );
    fs::write(cwd.join("swing.json"), swing_project).unwrap();
    fs::write(cwd.join("one_shot/assets/generated_cymbal.wav"), SAMPLE_WAV).unwrap();
    let strict = cli(
        &cwd,
        &["project", "export-midi", "swing.json", "-o", "strict.mid"],
    );
    assert!(
        !strict.status.success(),
        "lossy Project features require explicit opt-in"
    );
    assert!(!cwd.join("strict.mid").exists());
    let exported = cli(
        &cwd,
        &[
            "project",
            "export-midi",
            "swing.json",
            "-o",
            "swing.mid",
            "--allow-time-quantization",
            "--allow-pitch-approximation",
            "--allow-lossy",
            "--json",
        ],
    );
    assert!(
        exported.status.success(),
        "{}",
        String::from_utf8_lossy(&exported.stderr)
    );
    let summary = String::from_utf8(exported.stdout).unwrap();
    assert!(summary.contains("\"note_count\":16"), "{summary}");
    assert!(summary.contains("not represented in MIDI"), "{summary}");
    let midi = import_smf_with_programs(
        &fs::read(cwd.join("swing.mid")).unwrap(),
        SampleRate::new(48_000).unwrap(),
    )
    .unwrap();
    let notes = midi
        .song
        .tracks
        .iter()
        .flat_map(|track| &track.notes)
        .collect::<Vec<_>>();
    assert_eq!(notes.len(), 16);
    assert!(notes.iter().all(|note| note.channel == 9));
    assert_eq!(midi.song.tempo.changes().len(), 4);
    assert!(
        notes
            .iter()
            .any(|note| note.event.start().rational().denominator() > 1)
    );
    let _ = fs::remove_dir_all(cwd);
}

#[test]
fn melodic_channel_allocator_uses_fifteen_non_drum_channels_and_rejects_more() {
    for count in [15_u16, 16_u16] {
        let cwd = dir();
        fs::write(cwd.join("source.mid"), multi_track_midi(count)).unwrap();
        let imported = cli(
            &cwd,
            &[
                "project",
                "import-midi",
                "source.mid",
                "--gm",
                "-o",
                "project.json",
            ],
        );
        assert!(
            imported.status.success(),
            "{}",
            String::from_utf8_lossy(&imported.stderr)
        );
        let exported = cli(
            &cwd,
            &[
                "project",
                "export-midi",
                "project.json",
                "-o",
                "output.mid",
                "--json",
            ],
        );
        if count == 15 {
            assert!(
                exported.status.success(),
                "{}",
                String::from_utf8_lossy(&exported.stderr)
            );
            let summary = String::from_utf8(exported.stdout).unwrap();
            assert!(summary.contains("\"channel\":15"), "{summary}");
            assert!(
                !summary.contains("\"channel\":9"),
                "melodic allocation must reserve Channel 10"
            );
        } else {
            assert!(!exported.status.success());
            assert!(String::from_utf8_lossy(&exported.stderr).contains("only 15 are available"));
            assert!(!cwd.join("output.mid").exists());
        }
        let _ = fs::remove_dir_all(cwd);
    }
}

#[test]
fn new_piano_project_exports_and_existing_outputs_are_protected() {
    let cwd = dir();
    let init = cli(&cwd, &["init", "--template", "piano"]);
    assert!(
        init.status.success(),
        "{}",
        String::from_utf8_lossy(&init.stderr)
    );
    let result = cli(
        &cwd,
        &[
            "project",
            "export-midi",
            "functone.json",
            "-o",
            "song.mid",
            "--allow-pitch-approximation",
            "--allow-lossy",
        ],
    );
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let bytes = fs::read(cwd.join("song.mid")).unwrap();
    assert_eq!(&bytes[..4], b"MThd");
    let overwrite = cli(
        &cwd,
        &["project", "export-midi", "functone.json", "-o", "song.mid"],
    );
    assert!(!overwrite.status.success());
    assert_eq!(bytes, fs::read(cwd.join("song.mid")).unwrap());
    let _ = fs::remove_dir_all(cwd);
}

#[test]
fn low_velocity_zero_and_lossy_features_require_explicit_handling() {
    let cwd = dir();
    fs::write(cwd.join("source.mid"), MP6A).unwrap();
    let imported = cli(
        &cwd,
        &["project", "import-midi", "source.mid", "-o", "project.json"],
    );
    assert!(imported.status.success());
    let json = fs::read_to_string(cwd.join("project.json")).unwrap();
    let low = json.replacen(
        "\"amplitude\":0.7874015748031497",
        "\"amplitude\":0.0001",
        1,
    );
    assert_ne!(json, low);
    fs::write(cwd.join("low.json"), low).unwrap();
    let result = cli(
        &cwd,
        &["project", "export-midi", "low.json", "-o", "low.mid"],
    );
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("velocity 0"));
    assert!(!cwd.join("low.mid").exists());

    let lossy = cli(
        &cwd,
        &[
            "project",
            "export-midi",
            "project.json",
            "-o",
            "lossy.mid",
            "--json",
        ],
    );
    assert!(
        lossy.status.success(),
        "{}",
        String::from_utf8_lossy(&lossy.stderr)
    );
    let _ = fs::remove_dir_all(cwd);
}

#[test]
fn exact_default_reports_timing_and_tempo_losses_before_publication() {
    let cwd = dir();
    fs::write(cwd.join("source.mid"), MP6A).unwrap();
    let imported = cli(
        &cwd,
        &[
            "project",
            "import-midi",
            "source.mid",
            "--gm",
            "-o",
            "project.json",
        ],
    );
    assert!(imported.status.success());
    let original = fs::read_to_string(cwd.join("project.json")).unwrap();
    let project = original
        .replacen("\"base_bpm\": \"120/1\"", "\"base_bpm\": \"137/1\"", 1)
        .replacen("\"start\":\"0/1\"", "\"start\":\"1/40000\"", 1);
    assert_ne!(original, project);
    fs::write(cwd.join("approx.json"), project).unwrap();
    let strict = cli(
        &cwd,
        &[
            "project",
            "export-midi",
            "approx.json",
            "-o",
            "strict.mid",
            "--json",
        ],
    );
    assert!(!strict.status.success());
    let report = String::from_utf8(strict.stdout).unwrap();
    assert!(report.contains("Timing"), "{report}");
    assert!(report.contains("Tempo"), "{report}");
    assert!(!cwd.join("strict.mid").exists());
    let allowed = cli(
        &cwd,
        &[
            "project",
            "export-midi",
            "approx.json",
            "-o",
            "allowed.mid",
            "--allow-time-quantization",
            "--allow-lossy",
            "--json",
        ],
    );
    assert!(
        allowed.status.success(),
        "{}",
        String::from_utf8_lossy(&allowed.stderr)
    );
    let report = String::from_utf8(allowed.stdout).unwrap();
    assert!(report.contains("\"ppq\":32767"), "{report}");
    assert!(report.contains("Timing"), "{report}");
    assert!(report.contains("Tempo"), "{report}");
    let _ = fs::remove_dir_all(cwd);
}

#[test]
fn pitch_curve_export_requires_existing_loss_opt_in_and_reports_the_curve() {
    let cwd = dir();
    let project = String::from_utf8(SINE_PITCH_CURVE.to_vec())
        .unwrap()
        .replace("\"transpose\": \"7\"", "\"transpose\": \"12\"");
    fs::write(cwd.join("curve.json"), project).unwrap();
    let rejected = cli(
        &cwd,
        &[
            "project",
            "export-midi",
            "curve.json",
            "-o",
            "curve.mid",
            "--json",
        ],
    );
    assert_eq!(rejected.status.code(), Some(2));
    let report = String::from_utf8(rejected.stdout).unwrap();
    assert!(
        report.contains("Pitch Curve is not represented in MIDI"),
        "{report}"
    );
    assert!(!cwd.join("curve.mid").exists());

    let accepted = cli(
        &cwd,
        &[
            "project",
            "export-midi",
            "curve.json",
            "-o",
            "curve.mid",
            "--allow-lossy",
            "--allow-time-quantization",
            "--allow-pitch-approximation",
            "--json",
        ],
    );
    assert!(
        accepted.status.success(),
        "{}",
        String::from_utf8_lossy(&accepted.stdout)
    );
    assert!(cwd.join("curve.mid").is_file());
    let _ = fs::remove_dir_all(cwd);
}

#[test]
fn formant_curve_export_reports_existing_loss_diagnostic() {
    let cwd = dir();
    fs::write(cwd.join("formants.json"), FORMANT_CURVES).unwrap();
    let rejected = cli(
        &cwd,
        &[
            "project",
            "export-midi",
            "formants.json",
            "-o",
            "formants.mid",
            "--json",
        ],
    );
    assert_eq!(rejected.status.code(), Some(2));
    let report = String::from_utf8(rejected.stdout).unwrap();
    assert!(
        report.contains("Formant Curve is not represented in MIDI"),
        "{report}"
    );
    assert!(!cwd.join("formants.mid").exists());
    let accepted = cli(
        &cwd,
        &[
            "project",
            "export-midi",
            "formants.json",
            "-o",
            "formants.mid",
            "--allow-lossy",
            "--allow-time-quantization",
            "--allow-pitch-approximation",
            "--json",
        ],
    );
    assert!(
        accepted.status.success(),
        "{}",
        String::from_utf8_lossy(&accepted.stdout)
    );
    let _ = fs::remove_dir_all(cwd);
}

#[test]
fn amplitude_curve_export_uses_existing_loss_opt_in() {
    let cwd = dir();
    fs::write(cwd.join("amplitude.json"), AMPLITUDE_CURVE).unwrap();
    let rejected = cli(
        &cwd,
        &[
            "project",
            "export-midi",
            "amplitude.json",
            "-o",
            "amplitude.mid",
            "--json",
        ],
    );
    assert_eq!(rejected.status.code(), Some(2));
    let report = String::from_utf8(rejected.stdout).unwrap();
    assert!(
        report.contains("Amplitude Curve is not represented in MIDI"),
        "{report}"
    );
    assert!(!cwd.join("amplitude.mid").exists());
    let accepted = cli(
        &cwd,
        &[
            "project",
            "export-midi",
            "amplitude.json",
            "-o",
            "amplitude.mid",
            "--allow-lossy",
            "--allow-time-quantization",
            "--allow-pitch-approximation",
            "--json",
        ],
    );
    assert!(
        accepted.status.success(),
        "{}",
        String::from_utf8_lossy(&accepted.stdout)
    );
    assert!(cwd.join("amplitude.mid").is_file());

    let step = String::from_utf8(AMPLITUDE_CURVE.to_vec())
        .unwrap()
        .replacen(
            "\"gain\": 0.3",
            "\"gain\": 0.3, \"interpolation\": \"step\"",
            1,
        );
    fs::write(cwd.join("step-amplitude.json"), step).unwrap();
    let step_rejected = cli(
        &cwd,
        &[
            "project",
            "export-midi",
            "step-amplitude.json",
            "-o",
            "step-amplitude.mid",
            "--json",
        ],
    );
    assert_eq!(step_rejected.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&step_rejected.stdout)
            .contains("Amplitude Curve is not represented in MIDI")
    );
    assert!(!cwd.join("step-amplitude.mid").exists());
    let step_allowed = cli(
        &cwd,
        &[
            "project",
            "export-midi",
            "step-amplitude.json",
            "-o",
            "step-amplitude.mid",
            "--allow-lossy",
            "--allow-time-quantization",
            "--allow-pitch-approximation",
            "--json",
        ],
    );
    assert!(
        step_allowed.status.success(),
        "{}",
        String::from_utf8_lossy(&step_allowed.stdout)
    );
    let _ = fs::remove_dir_all(cwd);
}

#[test]
fn sustain_imported_gate_exports_as_ordinary_note_off_without_restoring_pedal_data() {
    let cwd = dir();
    fs::write(cwd.join("sustain.mid"), SUSTAIN_FORMAT0).unwrap();
    let imported = cli(
        &cwd,
        &[
            "project",
            "import-midi",
            "sustain.mid",
            "--sustain",
            "-o",
            "sustain.json",
        ],
    );
    assert!(
        imported.status.success(),
        "{}",
        String::from_utf8_lossy(&imported.stderr)
    );
    let project = fs::read_to_string(cwd.join("sustain.json")).unwrap();
    assert!(project.contains("\"duration\":\"1/1\",\"gate\":\"1/1\""));
    let exported = cli(
        &cwd,
        &[
            "project",
            "export-midi",
            "sustain.json",
            "-o",
            "sustain-export.mid",
            "--json",
        ],
    );
    assert!(
        exported.status.success(),
        "{}",
        String::from_utf8_lossy(&exported.stdout)
    );
    let midi = import_smf_with_programs(
        &fs::read(cwd.join("sustain-export.mid")).unwrap(),
        SampleRate::new(48_000).unwrap(),
    )
    .unwrap();
    let signature = semantic_signature(&midi);
    assert_eq!(signature.len(), 1);
    assert_eq!(signature[0].1, 60);
    assert_eq!(signature[0].2, Rational::new(0, 1).unwrap());
    assert_eq!(signature[0].3, Rational::new(1, 1).unwrap());
    assert!(midi.control_changes.is_empty());
    fs::remove_dir_all(cwd).unwrap();
}

#[test]
fn per_note_release_is_reported_as_midi_loss_and_requires_opt_in() {
    let cwd = dir();
    fs::write(cwd.join("release.json"), PER_NOTE_RELEASE).unwrap();
    let strict = cli(
        &cwd,
        &[
            "project",
            "export-midi",
            "release.json",
            "-o",
            "strict.mid",
            "--json",
        ],
    );
    assert!(!strict.status.success());
    assert!(!cwd.join("strict.mid").exists());

    let lossy = cli(
        &cwd,
        &[
            "project",
            "export-midi",
            "release.json",
            "-o",
            "lossy.mid",
            "--allow-time-quantization",
            "--allow-pitch-approximation",
            "--allow-lossy",
            "--json",
        ],
    );
    assert!(
        lossy.status.success(),
        "{}",
        String::from_utf8_lossy(&lossy.stdout)
    );
    let report = String::from_utf8_lossy(&lossy.stdout);
    assert!(
        report.contains("release_frames override is not represented in MIDI"),
        "{report}"
    );
    assert!(cwd.join("lossy.mid").exists());
    fs::remove_dir_all(cwd).unwrap();
}

#[test]
fn per_note_attack_is_reported_as_midi_loss_and_requires_opt_in() {
    let cwd = dir();
    fs::write(cwd.join("envelope.json"), PER_NOTE_ENVELOPE).unwrap();
    let strict = cli(
        &cwd,
        &[
            "project",
            "export-midi",
            "envelope.json",
            "-o",
            "strict.mid",
            "--json",
        ],
    );
    assert!(!strict.status.success());
    assert!(!cwd.join("strict.mid").exists());
    let lossy = cli(
        &cwd,
        &[
            "project",
            "export-midi",
            "envelope.json",
            "-o",
            "lossy.mid",
            "--allow-time-quantization",
            "--allow-pitch-approximation",
            "--allow-lossy",
            "--json",
        ],
    );
    assert!(
        lossy.status.success(),
        "{}",
        String::from_utf8_lossy(&lossy.stdout)
    );
    let report = String::from_utf8_lossy(&lossy.stdout);
    assert!(
        report.contains("attack_frames override is not represented in MIDI"),
        "{report}"
    );
    assert!(cwd.join("lossy.mid").exists());
    fs::remove_dir_all(cwd).unwrap();
}

fn semantic_signature(
    imported: &functone_seq::midi::MidiImport,
) -> Vec<(u8, u8, Rational, Rational, u8, u8)> {
    let mut result = Vec::new();
    for (track_index, track) in imported.song.tracks.iter().enumerate() {
        let info = &imported.note_info[track_index];
        for (note, info) in track.notes.iter().zip(info) {
            result.push((
                note.channel,
                note.note_number,
                note.event.start().rational(),
                note.event.gate_duration().rational(),
                note.velocity,
                info.program_number,
            ));
        }
    }
    result.sort_unstable();
    result
}

fn tempo_signature(
    imported: &functone_seq::midi::MidiImport,
) -> (Rational, Vec<(Rational, Rational)>) {
    (
        imported.song.tempo.base_bpm().rational(),
        imported
            .song
            .tempo
            .changes()
            .iter()
            .map(|change| (change.at.rational(), change.bpm.rational()))
            .collect(),
    )
}
