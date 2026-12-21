//! Export a validated Early CLI Sequence Project to Standard MIDI File.

use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};

use functone_core::SampleRate;
use functone_project::JsonLimits;
use functone_seq::{
    Rational,
    midi::{
        ExportOptions, MidiImport, MidiLoss,
        export_smf_with_track_programs_and_tempo_approximation, import_smf_with_programs,
    },
};

use crate::{
    ResourceLimits, resource_limits::ResourceProfile, sequence_render::PreparedMidiExport,
};

#[derive(Clone, Copy, Default)]
struct Options {
    allow_time_quantization: bool,
    allow_pitch_approximation: bool,
    allow_lossy: bool,
}

pub(crate) fn run(args: &[String]) -> Result<(), String> {
    let mut input = None::<PathBuf>;
    let mut output = None::<PathBuf>;
    let mut profile = ResourceProfile::Standard;
    let mut json = false;
    let mut options = Options::default();
    let mut seen = std::collections::BTreeSet::new();
    let mut index = 2;
    while index < args.len() {
        match args[index].as_str() {
            "--help" | "-h" => {
                println!("{}", usage());
                return Ok(());
            }
            "-o" | "--output" | "--profile" => {
                let option = args[index].as_str();
                let canonical = match option {
                    "-o" | "--output" => "--output",
                    "--profile" => "--profile",
                    _ => unreachable!(),
                };
                if !seen.insert(canonical) {
                    return Err(format!("{option} may be specified once"));
                }
                let value = args
                    .get(index + 1)
                    .ok_or_else(|| format!("{option} requires a value"))?;
                match option {
                    "-o" | "--output" => output = Some(PathBuf::from(value)),
                    "--profile" => profile = ResourceProfile::parse(value)?,
                    _ => unreachable!(),
                }
                index += 2;
            }
            "--allow-time-quantization" => {
                set_flag(
                    &mut seen,
                    "--allow-time-quantization",
                    &mut options.allow_time_quantization,
                )?;
                index += 1;
            }
            "--allow-pitch-approximation" => {
                set_flag(
                    &mut seen,
                    "--allow-pitch-approximation",
                    &mut options.allow_pitch_approximation,
                )?;
                index += 1;
            }
            "--allow-lossy" => {
                set_flag(&mut seen, "--allow-lossy", &mut options.allow_lossy)?;
                index += 1;
            }
            "--json" => {
                set_flag(&mut seen, "--json", &mut json)?;
                index += 1;
            }
            option if option.starts_with('-') => {
                return Err(format!("unknown project export-midi option `{option}`"));
            }
            path => {
                if input.replace(PathBuf::from(path)).is_some() {
                    return Err("project export-midi accepts one Project path".into());
                }
                index += 1;
            }
        }
    }
    let input = input.ok_or("project export-midi requires a Project JSON path")?;
    let output = output.unwrap_or_else(|| input.with_extension("mid"));
    if same_file(&input, &output) {
        return Err("MIDI output path must differ from the Project input".into());
    }
    if output.exists() {
        return Err(format!(
            "output `{}` already exists; refusing to overwrite it",
            output.display()
        ));
    }
    let max_bytes = JsonLimits::default().max_input_bytes;
    let file = fs::File::open(&input)
        .map_err(|error| format!("cannot read Project `{}`: {error}", input.display()))?;
    let mut bytes = Vec::new();
    file.take(max_bytes.saturating_add(1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("cannot read Project `{}`: {error}", input.display()))?;
    if bytes.len() > max_bytes {
        return Err(format!(
            "Project input exceeds the {max_bytes}-byte JSON limit"
        ));
    }
    let limits = match profile {
        ResourceProfile::Standard => ResourceLimits::standard(),
        ResourceProfile::Large => ResourceLimits::large(),
        ResourceProfile::NativeAuthoring => ResourceLimits::native_authoring(),
        ResourceProfile::NativeLongform => ResourceLimits::native_longform(),
    };
    let prepared = match crate::sequence_render::prepare_midi_export(
        &bytes,
        &input.to_string_lossy(),
        "main",
        "audio",
        &limits,
    ) {
        Ok(prepared) => prepared,
        Err(error) => {
            if json {
                println!(
                    "{{\"status\":\"error\",\"resource_profile\":{},\"message\":{}}}",
                    q(limits.profile.name()),
                    q(&error)
                );
            }
            return Err(error);
        }
    };
    if prepared.song.tracks.is_empty() {
        let message = if prepared.losses.is_empty() {
            "Project contains no note-bearing Sequence Renderers; no MIDI was written".to_owned()
        } else {
            format!(
                "Project contains no note-bearing Sequence Renderers; unrepresented data: {}; no MIDI was written",
                prepared.losses.join("; ")
            )
        };
        if json {
            println!(
                "{{\"status\":\"error\",\"resource_profile\":{},\"losses\":[{}],\"message\":{}}}",
                q(limits.profile.name()),
                strings(&prepared.losses),
                q(&message)
            );
        }
        return Err(message);
    }
    let encoded = match export_smf_with_track_programs_and_tempo_approximation(
        &prepared.song,
        &prepared.track_programs,
        ExportOptions {
            ppq: None,
            // Collect the complete MidiLoss report first, then enforce each
            // explicit user opt-in below instead of hiding the reason behind
            // the encoder's strict InvalidSequence error.
            allow_time_quantization: true,
            allow_pitch_approximation: true,
        },
        true,
    ) {
        Ok(encoded) => encoded,
        Err(error) => {
            let message = format!(
                "MIDI export failed: {error:?}; use --allow-time-quantization and/or --allow-pitch-approximation only when those losses are acceptable"
            );
            if json {
                println!(
                    "{{\"status\":\"error\",\"resource_profile\":{},\"message\":{}}}",
                    q(limits.profile.name()),
                    q(&message)
                );
            }
            return Err(message);
        }
    };
    if !options.allow_lossy && !prepared.losses.is_empty() {
        let message = format!(
            "Project contains MIDI-unrepresentable features: {}; rerun with --allow-lossy to accept these losses",
            prepared.losses.join("; ")
        );
        if json {
            println!(
                "{{\"status\":\"error\",\"resource_profile\":{},\"losses\":[{}],\"message\":{}}}",
                q(limits.profile.name()),
                strings(&prepared.losses),
                q(&message)
            );
        }
        return Err(message);
    }
    let disallowed = encoded
        .losses
        .iter()
        .filter(|loss| !loss_allowed(loss, options))
        .collect::<Vec<_>>();
    if !disallowed.is_empty() {
        let message = format!(
            "MIDI conversion is not exact: {}; opt into only the required approximation or loss options",
            disallowed
                .iter()
                .map(|loss| format!("{loss:?}"))
                .collect::<Vec<_>>()
                .join("; ")
        );
        if json {
            println!(
                "{{\"status\":\"error\",\"resource_profile\":{},\"midi_losses\":[{}],\"message\":{}}}",
                q(limits.profile.name()),
                midi_losses(&encoded.losses),
                q(&message)
            );
        }
        return Err(message);
    }
    let rate = SampleRate::new(prepared.sample_rate).ok_or("invalid Project sample rate")?;
    let imported = match import_smf_with_programs(&encoded.bytes, rate) {
        Ok(imported) => imported,
        Err(error) => {
            let message = format!("internal MIDI round-trip validation failed: {error:?}");
            if json {
                println!(
                    "{{\"status\":\"error\",\"resource_profile\":{},\"message\":{}}}",
                    q(limits.profile.name()),
                    q(&message)
                );
            }
            return Err(message);
        }
    };
    if let Err(message) = validate_roundtrip(&prepared, &imported, encoded.ppq) {
        if json {
            println!(
                "{{\"status\":\"error\",\"resource_profile\":{},\"message\":{}}}",
                q(limits.profile.name()),
                q(&message)
            );
        }
        return Err(message);
    }
    crate::output::write_atomic_new(&output, &encoded.bytes)?;
    let digest = sha256(&encoded.bytes);
    if json {
        println!(
            "{{\"midi_export_version\":1,\"status\":\"written\",\"input\":{},\"output\":{},\"format\":1,\"ppq\":{},\"resource_profile\":{},\"audio_rendered\":false,\"sha256\":{},\"note_count\":{},\"parts\":[{}],\"losses\":[{}],\"midi_losses\":[{}]}}",
            q(&input.display().to_string()),
            q(&output.display().to_string()),
            encoded.ppq,
            q(limits.profile.name()),
            q(&digest),
            prepared
                .song
                .tracks
                .iter()
                .map(|track| track.notes.len())
                .sum::<usize>(),
            parts_json(&prepared),
            strings(&prepared.losses),
            midi_losses(&encoded.losses)
        );
    } else {
        println!(
            "Wrote Format 1 MIDI `{}` ({} notes, PPQ {}, SHA-256 {}). No audio was rendered.",
            output.display(),
            prepared
                .song
                .tracks
                .iter()
                .map(|track| track.notes.len())
                .sum::<usize>(),
            encoded.ppq,
            digest
        );
        for loss in &prepared.losses {
            eprintln!("warning: {loss}");
        }
        for loss in &encoded.losses {
            eprintln!("warning: {loss:?}");
        }
    }
    Ok(())
}

fn validate_roundtrip(
    prepared: &PreparedMidiExport,
    imported: &MidiImport,
    ppq: u16,
) -> Result<(), String> {
    type Signature = (usize, u8, u8, u64, u64, u8);
    let mut expected = Vec::<Signature>::new();
    for (track_index, track) in prepared.song.tracks.iter().enumerate() {
        for note in &track.notes {
            let start = tick(note.event.start().rational(), ppq)?;
            let end_beat = note
                .event
                .start()
                .rational()
                .checked_add(note.event.gate_duration().rational())
                .map_err(|_| "MIDI Gate endpoint overflow")?;
            let end = tick(end_beat, ppq)?;
            expected.push((
                track_index + 1,
                note.channel,
                note.note_number,
                start,
                end,
                note.velocity,
            ));
        }
    }
    let mut actual = Vec::<Signature>::new();
    for (track_index, track) in imported.song.tracks.iter().enumerate() {
        for note in &track.notes {
            let start = tick(note.event.start().rational(), ppq)?;
            let end = tick(
                note.event
                    .start()
                    .rational()
                    .checked_add(note.event.gate_duration().rational())
                    .map_err(|_| "reimported Gate endpoint overflow")?,
                ppq,
            )?;
            actual.push((
                track_index,
                note.channel,
                note.note_number,
                start,
                end,
                note.velocity,
            ));
        }
    }
    expected.sort_unstable();
    actual.sort_unstable();
    if expected != actual {
        return Err("MIDI FIFO re-import changed one or more Note onset/Gate pairings; no output was written".into());
    }
    for (track_index, program) in prepared.track_programs.iter().enumerate() {
        let Some(program) = program else { continue };
        let info = imported
            .note_info
            .get(track_index + 1)
            .ok_or("MIDI re-import omitted an instrument track")?;
        if info.len() != imported.song.tracks[track_index + 1].notes.len()
            || info.iter().any(|note| note.program_number != *program)
        {
            return Err(
                "MIDI Program Change state did not survive re-import; no output was written".into(),
            );
        }
    }
    Ok(())
}

fn tick(beat: Rational, ppq: u16) -> Result<u64, String> {
    let numerator = i128::from(beat.numerator())
        .checked_mul(i128::from(ppq))
        .ok_or("MIDI tick overflow")?;
    let denominator = i128::from(beat.denominator());
    let whole = numerator / denominator;
    let remainder = numerator % denominator;
    let up = remainder * 2 > denominator || (remainder * 2 == denominator && whole % 2 != 0);
    u64::try_from(if up { whole + 1 } else { whole })
        .map_err(|_| "MIDI tick exceeds supported range".into())
}

fn loss_allowed(loss: &MidiLoss, options: Options) -> bool {
    match loss {
        MidiLoss::Timing { .. } => options.allow_time_quantization,
        MidiLoss::Pitch { .. } | MidiLoss::Velocity { .. } => options.allow_pitch_approximation,
        MidiLoss::Tempo { .. } | MidiLoss::NoteDurationNotRepresented { .. } => options.allow_lossy,
    }
}

fn parts_json(prepared: &PreparedMidiExport) -> String {
    prepared.parts.iter().map(|part| {
        let midi_program = part.program_number.map_or("null".to_owned(), |value| value.to_string());
        let gm_program = part.program_number.map_or("null".to_owned(), |value| (u16::from(value) + 1).to_string());
        format!(
        "{{\"renderer\":{},\"kind\":{},\"channel\":{},\"midi_program_number\":{},\"gm_program_number\":{},\"notes\":{}}}",
        q(&part.renderer_id), q(part.kind), part.channel,
        midi_program, gm_program, part.notes.len())
    })
        .collect::<Vec<_>>().join(",")
}

fn midi_losses(losses: &[MidiLoss]) -> String {
    losses
        .iter()
        .map(|loss| match loss {
            MidiLoss::Timing { track, source_beat, encoded_beat } => format!(
                "{{\"kind\":\"Timing\",\"track\":{track},\"source_beat\":{},\"encoded_beat\":{}}}",
                q(&source_beat.to_string()), q(&encoded_beat.to_string())
            ),
            MidiLoss::Pitch { track, source_hz, note_number, cents_error } => format!(
                "{{\"kind\":\"Pitch\",\"track\":{track},\"source_hz\":{source_hz},\"note_number\":{note_number},\"cents_error\":{cents_error}}}"
            ),
            MidiLoss::Velocity { track, source, encoded, linear_error } => format!(
                "{{\"kind\":\"Velocity\",\"track\":{track},\"source\":{source},\"encoded\":{encoded},\"linear_error\":{linear_error}}}"
            ),
            MidiLoss::Tempo { source_bpm, encoded_microseconds, bpm_error } => format!(
                "{{\"kind\":\"Tempo\",\"source_bpm\":{},\"encoded_microseconds\":{encoded_microseconds},\"bpm_error\":{bpm_error}}}",
                q(&source_bpm.to_string())
            ),
            MidiLoss::NoteDurationNotRepresented { track } => format!(
                "{{\"kind\":\"NoteDurationNotRepresented\",\"track\":{track}}}"
            ),
        })
        .collect::<Vec<_>>()
        .join(",")
}

fn strings(values: &[String]) -> String {
    values
        .iter()
        .map(|value| q(value))
        .collect::<Vec<_>>()
        .join(",")
}

fn sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    use std::fmt::Write;
    let digest = Sha256::digest(bytes);
    let mut output = String::with_capacity(digest.len() * 2);
    for byte in digest {
        let _ = write!(output, "{byte:02x}");
    }
    output
}

fn q(value: &str) -> String {
    let mut out = String::from("\"");
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn set_flag(
    seen: &mut std::collections::BTreeSet<&'static str>,
    key: &'static str,
    value: &mut bool,
) -> Result<(), String> {
    if !seen.insert(key) {
        return Err(format!("{key} may be specified once"));
    }
    *value = true;
    Ok(())
}

fn same_file(input: &Path, output: &Path) -> bool {
    if input == output {
        return true;
    }
    input
        .canonicalize()
        .ok()
        .zip(output.canonicalize().ok())
        .is_some_and(|(a, b)| a == b)
}

pub(crate) fn usage() -> &'static str {
    "Convert a validated Early CLI Project to Standard MIDI File Format 1 without rendering audio.\nUsage: functone project export-midi PROJECT.json [-o OUTPUT.mid] [--profile standard|large|native_authoring|native_longform] [--allow-time-quantization] [--allow-pitch-approximation] [--allow-lossy] [--json]\nStrict by default. --allow-time-quantization and --allow-pitch-approximation opt into the existing MIDI encoder approximations; --allow-lossy accepts Project features MIDI cannot represent (DSP, envelopes, per-note Pitch Curves, pan, samples, or Duration distinct from Gate). Output is never overwritten."
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sequence_render::PreparedMidiExport;
    use functone_seq::{
        BeatDuration, BeatPosition, Bpm, NoteEvent, Pitch, TempoMap,
        midi::{MidiNote, MidiSong, MidiTrack},
    };

    #[test]
    fn overlapping_same_key_with_non_fifo_gates_is_rejected() {
        let note = |start: i64, duration: Rational, gate: Rational| MidiNote {
            event: NoteEvent::new(
                BeatPosition::new(Rational::new(start, 1).unwrap()),
                BeatDuration::new(duration).unwrap(),
                BeatDuration::new(gate).unwrap(),
                Pitch::Hertz(440.0),
                f64::from(102_u8) / 127.0,
            )
            .unwrap(),
            track: 0,
            channel: 0,
            note_number: 69,
            velocity: 102,
            note_off_velocity: 0,
        };
        let tempo = TempoMap::new(
            SampleRate::new(48_000).unwrap(),
            Bpm::new(Rational::new(120, 1).unwrap()).unwrap(),
            Vec::new(),
        )
        .unwrap();
        let prepared = PreparedMidiExport {
            song: MidiSong {
                ppq: 480,
                tracks: vec![MidiTrack {
                    name: None,
                    notes: vec![
                        note(
                            0,
                            Rational::new(3, 1).unwrap(),
                            Rational::new(2, 1).unwrap(),
                        ),
                        note(
                            1,
                            Rational::new(1, 1).unwrap(),
                            Rational::new(1, 2).unwrap(),
                        ),
                    ],
                }],
                tempo,
                diagnostics: Vec::new(),
            },
            sample_rate: 48_000,
            track_programs: vec![Some(0)],
            parts: Vec::new(),
            losses: Vec::new(),
        };
        let encoded = functone_seq::midi::export_smf_with_track_programs(
            &prepared.song,
            &prepared.track_programs,
            ExportOptions::default(),
        )
        .unwrap();
        let imported =
            import_smf_with_programs(&encoded.bytes, SampleRate::new(48_000).unwrap()).unwrap();
        assert!(
            validate_roundtrip(&prepared, &imported, encoded.ppq)
                .unwrap_err()
                .contains("FIFO")
        );
    }
}
