use std::{
    collections::BTreeMap,
    fmt::Write as _,
    fs,
    io::Read,
    path::{Path, PathBuf},
};

use functone_core::SampleRate;
use functone_project::JsonLimits;
use functone_seq::{
    Rational,
    midi::{MidiNote, MidiSong, import_smf},
};

use crate::{ResourceLimits, resource_limits::ResourceProfile, validate_selected_project};

pub(crate) fn run(args: &[String]) -> Result<(), String> {
    let mut input = None::<PathBuf>;
    let mut output = None::<PathBuf>;
    let mut sample_rate = 48_000u32;
    let mut profile = ResourceProfile::Standard;
    let mut json = false;
    let mut seen = std::collections::BTreeSet::new();
    let mut index = 2;
    while index < args.len() {
        match args[index].as_str() {
            "--help" | "-h" => {
                println!("{}", usage());
                return Ok(());
            }
            "--output" | "-o" | "--sample-rate" | "--profile" => {
                let option = args[index].as_str();
                let canonical_option = if option == "-o" { "--output" } else { option };
                if !seen.insert(canonical_option) {
                    return Err(format!("{option} may be specified once"));
                }
                let value = args
                    .get(index + 1)
                    .ok_or_else(|| format!("{option} requires a value"))?;
                match option {
                    "--output" | "-o" => output = Some(PathBuf::from(value)),
                    "--sample-rate" => {
                        sample_rate = value
                            .parse()
                            .map_err(|_| "--sample-rate must be a positive u32")?;
                        if sample_rate == 0 {
                            return Err("--sample-rate must be a positive u32".into());
                        }
                    }
                    "--profile" => profile = ResourceProfile::parse(value)?,
                    _ => unreachable!(),
                }
                index += 2;
            }
            "--json" => {
                if !json {
                    json = true;
                } else {
                    return Err("--json may be specified once".into());
                }
                index += 1;
            }
            option if option.starts_with('-') => {
                return Err(format!("unknown project import-midi option `{option}`"));
            }
            path => {
                if input.replace(PathBuf::from(path)).is_some() {
                    return Err("project import-midi accepts one MIDI input path".into());
                }
                index += 1;
            }
        }
    }
    let input = input.ok_or("project import-midi requires an input .mid/.midi path")?;
    let output = output.unwrap_or_else(|| input.with_extension("functone.json"));
    if same_path(&input, &output) {
        return Err("output Project path must differ from MIDI input".into());
    }
    if output.exists() {
        return Err(format!(
            "output `{}` already exists; refusing to overwrite it",
            output.display()
        ));
    }

    let max_bytes = JsonLimits::default().max_input_bytes;
    let file = fs::File::open(&input)
        .map_err(|error| format!("cannot read MIDI `{}`: {error}", input.display()))?;
    let mut bytes = Vec::new();
    file.take(max_bytes.saturating_add(1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("cannot read MIDI `{}`: {error}", input.display()))?;
    if bytes.len() > max_bytes {
        return Err(format!(
            "MIDI input exceeds the {max_bytes}-byte import limit"
        ));
    }
    let rate = SampleRate::new(sample_rate).ok_or("--sample-rate must be positive")?;
    let song =
        import_smf(&bytes, rate).map_err(|error| format!("MIDI import failed: {error:?}"))?;
    let project = project_json(&song, sample_rate)?;
    if project.len() > max_bytes {
        return Err(format!(
            "generated Project exceeds the {max_bytes}-byte Project input limit"
        ));
    }

    let limits = limits_for(profile);
    validate_selected_project(
        project.as_bytes(),
        &output.to_string_lossy(),
        "main",
        "audio",
        &limits,
    )
    .map_err(|error| {
        format!(
            "generated Project failed Early CLI validation: {}",
            error.message
        )
    })?;

    crate::output::write_atomic_new(&output, project.as_bytes())?;
    for diagnostic in &song.diagnostics {
        eprintln!(
            "warning: MIDI track {} tick {}: {:?} was not imported; the part uses the default GM piano",
            diagnostic.track, diagnostic.tick, diagnostic.kind
        );
    }
    if json {
        println!("{}", summary_json(&song, &output, sample_rate));
    } else {
        let note_count = song
            .tracks
            .iter()
            .map(|track| track.notes.len())
            .sum::<usize>();
        println!(
            "Imported {} MIDI note(s) in {} track/channel part(s) to {} ({} Hz, GM piano defaults).",
            note_count,
            part_count(&song),
            output.display(),
            sample_rate
        );
        if !song.diagnostics.is_empty() {
            println!(
                "{} unsupported MIDI event(s) were reported to stderr and omitted.",
                song.diagnostics.len()
            );
        }
    }
    Ok(())
}

pub(crate) fn usage() -> &'static str {
    "Convert a Standard MIDI File into a validated Early CLI Project v1.\nUsage: functone project import-midi INPUT.mid [-o PROJECT.json] [--sample-rate HZ] [--profile standard|large|native_authoring] [--json]\nSupports SMF Format 0/1 with PPQ timing. Each non-empty track/channel pair becomes a Sequence Renderer; all parts start with GM Acoustic Grand Piano and may be changed in the generated JSON. Program Change, Control Change, Pitch Bend, pressure, and SysEx are reported and omitted. Existing output files are never overwritten."
}

fn same_path(input: &Path, output: &Path) -> bool {
    if input == output {
        return true;
    }
    match (input.canonicalize(), output.canonicalize()) {
        (Ok(input), Ok(output)) => input == output,
        _ => false,
    }
}

fn limits_for(profile: ResourceProfile) -> ResourceLimits {
    match profile {
        ResourceProfile::Standard => ResourceLimits::standard(),
        ResourceProfile::Large => ResourceLimits::large(),
        ResourceProfile::NativeAuthoring => ResourceLimits::native_authoring(),
    }
}

fn part_count(song: &MidiSong) -> usize {
    let mut parts = BTreeMap::<(usize, u8), ()>::new();
    for track in &song.tracks {
        for note in &track.notes {
            parts.insert((note.track, note.channel), ());
        }
    }
    parts.len()
}

fn project_json(song: &MidiSong, sample_rate: u32) -> Result<String, String> {
    let mut parts = BTreeMap::<(usize, u8), Vec<&MidiNote>>::new();
    for track in &song.tracks {
        for note in &track.notes {
            parts
                .entry((note.track, note.channel))
                .or_default()
                .push(note);
        }
    }
    if parts.is_empty() {
        return Err("MIDI contains no paired Note On/Note Off events".into());
    }
    if parts.len() + 1 > 256 {
        return Err("MIDI requires more than the Early CLI 256-node Graph limit".into());
    }

    let mut out = String::new();
    writeln!(
        out,
        "{{\n  \"format_version\": 1,\n  \"metadata\": {{\"name\": \"Imported MIDI\", \"description\": \"Generated deterministically by functone project import-midi. Edit each part's GM Voice Graph program_number after import.\"}},\n  \"settings\": {{\"sample_rate\": {sample_rate}}},"
    )
    .unwrap();
    out.push_str(
        "  \"tunings\": {\"twelve_tet\": {\"kind\": \"equal_divisions\", \"name\": \"12-TET A440\", \"reference_hz\": 440, \"reference_degree\": \"69\", \"period_ratio\": {\"kind\": \"rational\", \"value\": \"2/1\"}, \"divisions\": 12}},\n",
    );
    write!(
        out,
        "  \"tempo_maps\": {{\"midi_tempo\": {{\"base_bpm\": \"{}\", \"changes\": [",
        song.tempo.base_bpm().rational()
    )
    .unwrap();
    for (index, change) in song.tempo.changes().iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        write!(
            out,
            "{{\"at\":\"{}\",\"bpm\":\"{}\"}}",
            change.at.rational(),
            change.bpm.rational()
        )
        .unwrap();
    }
    out.push_str("]}},\n  \"sequences\": {\n");

    for (part_index, ((track_index, channel), notes)) in parts.iter().enumerate() {
        if part_index > 0 {
            out.push_str(",\n");
        }
        let sequence_id = part_id(*track_index, *channel);
        let end = notes.iter().try_fold(Rational::zero(), |end, note| {
            let note_end = note
                .event
                .start()
                .rational()
                .checked_add(note.event.note_duration().rational())
                .map_err(|error| format!("MIDI note endpoint overflow: {error:?}"))?;
            Ok::<_, String>(if note_end > end { note_end } else { end })
        })?;
        writeln!(
            out,
            "    \"{sequence_id}\": {{\"length\": \"{end}\", \"notes\": ["
        )
        .unwrap();
        let mut ordered = notes.clone();
        ordered.sort_by(|left, right| {
            left.event
                .start()
                .rational()
                .cmp(&right.event.start().rational())
                .then_with(|| left.note_number.cmp(&right.note_number))
        });
        for (note_index, note) in ordered.iter().enumerate() {
            if note_index > 0 {
                out.push_str(",\n");
            }
            let start = note.event.start().rational();
            let duration = note.event.note_duration().rational();
            let gate = note.event.gate_duration().rational();
            let amplitude = note.event.amplitude();
            if !amplitude.is_finite() || !(0.0..=1.0).contains(&amplitude) {
                return Err("MIDI velocity could not be represented as Project amplitude".into());
            }
            writeln!(
                out,
                "      {{\"id\":\"note_{note_index}\",\"start\":\"{start}\",\"duration\":\"{duration}\",\"gate\":\"{gate}\",\"pitch\":{{\"kind\":\"degree\",\"value\":\"{}\"}},\"amplitude\":{amplitude}}}",
                note.note_number
            )
            .unwrap();
        }
        out.push_str("    ], \"instances\": []}");
    }
    out.push_str("\n  },\n  \"graphs\": {\n    \"main\": {\"parameters\": {}, \"inputs\": {}, \"nodes\": {\n");
    for (part_index, (track_index, channel)) in parts.keys().enumerate() {
        if part_index > 0 {
            out.push_str(",\n");
        }
        let id = part_id(*track_index, *channel);
        let voice_id = format!("voice_{id}");
        writeln!(
            out,
            "      \"{id}\": {{\"kind\":\"sequence_renderer\",\"mode\":\"per_note\",\"sequence\":{{\"kind\":\"literal\",\"value\":\"{id}\"}},\"tuning\":{{\"kind\":\"literal\",\"value\":\"twelve_tet\"}},\"tempo_map\":{{\"kind\":\"literal\",\"value\":\"midi_tempo\"}},\"output_channels\":{{\"kind\":\"literal\",\"value\":1}},\"voice\":{{\"graph\":\"{voice_id}\",\"output\":\"audio\",\"arguments\":{{\"frequency_hz\":{{\"kind\":\"note_field\",\"field\":\"frequency_hz\"}},\"velocity\":{{\"kind\":\"note_field\",\"field\":\"amplitude\"}},\"frames\":{{\"kind\":\"note_field\",\"field\":\"gate_frames\"}}}},\"inputs\":{{}}}}}}"
        )
        .unwrap();
    }
    let part_names = parts
        .keys()
        .map(|(track, channel)| {
            format!(
                "\"kind\":\"node_output\",\"node\":\"{}\",\"port\":\"audio\"",
                part_id(*track, *channel)
            )
        })
        .collect::<Vec<_>>();
    let coefficient = 1.0;
    write!(
        out,
        ",\n      \"stereo_mix\": {{\"kind\":\"primitive\",\"op\":\"mix_matrix\",\"parameters\":{{\"matrix\":{{\"kind\":\"literal\",\"value\":[["
    )
    .unwrap();
    for row in 0..2 {
        if row > 0 {
            out.push_str("],[");
        }
        for input in 0..part_names.len() {
            if input > 0 {
                out.push(',');
            }
            write!(out, "{coefficient}").unwrap();
        }
    }
    out.push_str("]]}},\"inputs\":{\"audio\":[");
    for (index, reference) in part_names.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        write!(out, "{{{reference}}}").unwrap();
    }
    out.push_str("]}}\n    },\n    \"outputs\": {\"audio\": {\"type\": {\"kind\": \"audio\"}, \"source\": {\"kind\": \"node_output\", \"node\": \"stereo_mix\", \"port\": \"audio\"}}}\n    },\n");
    for (part_index, (track_index, channel)) in parts.keys().enumerate() {
        if part_index > 0 {
            out.push_str(",\n");
        }
        let voice_id = format!("voice_{}", part_id(*track_index, *channel));
        write!(
            out,
            "    \"{voice_id}\": {{\"parameters\": {{\"frequency_hz\": {{\"type\": {{\"kind\": \"f64\"}}}}, \"velocity\": {{\"type\": {{\"kind\": \"f64\"}}}}, \"frames\": {{\"type\": {{\"kind\": \"frame_count\"}}}}}}, \"inputs\": {{}}, \"nodes\": {{\"tone\": {{\"kind\": \"primitive\", \"op\": \"gm_instrument\", \"parameters\": {{\"program_number\": {{\"kind\": \"literal\", \"value\": 1}}, \"frequency_hz\": {{\"kind\": \"parameter\", \"parameter\": \"frequency_hz\"}}, \"velocity\": {{\"kind\": \"parameter\", \"parameter\": \"velocity\"}}, \"frames\": {{\"kind\": \"parameter\", \"parameter\": \"frames\"}}}}, \"inputs\": {{}}}}}}, \"outputs\": {{\"audio\": {{\"type\": {{\"kind\": \"audio\"}}, \"source\": {{\"kind\": \"node_output\", \"node\": \"tone\", \"port\": \"audio\"}}}}}}}}"
        )
        .unwrap();
    }
    out.push_str("\n  }\n}\n");
    Ok(out)
}

fn part_id(track: usize, channel: u8) -> String {
    format!("track_{track}_channel_{channel}")
}

fn summary_json(song: &MidiSong, output: &Path, sample_rate: u32) -> String {
    let mut diagnostics = String::new();
    for (index, diagnostic) in song.diagnostics.iter().enumerate() {
        if index > 0 {
            diagnostics.push(',');
        }
        write!(
            diagnostics,
            "{{\"track\":{},\"tick\":{},\"kind\":\"{:?}\"}}",
            diagnostic.track, diagnostic.tick, diagnostic.kind
        )
        .unwrap();
    }
    format!(
        "{{\"format_version\":1,\"output\":{},\"sample_rate\":{},\"parts\":{},\"notes\":{},\"diagnostics\":[{}]}}",
        json_string(&output.to_string_lossy()),
        sample_rate,
        part_count(song),
        song.tracks
            .iter()
            .map(|track| track.notes.len())
            .sum::<usize>(),
        diagnostics
    )
}

fn json_string(value: &str) -> String {
    let mut out = String::from("\"");
    for character in value.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c < ' ' => write!(out, "\\u{:04x}", c as u32).unwrap(),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use functone_seq::midi::MidiDiagnosticKind;
    use functone_seq::{BeatDuration, BeatPosition, Bpm, Rational, TempoChange, TempoMap};

    #[test]
    fn project_json_groups_track_channels_and_preserves_rational_notes_and_tempo() {
        let sample_rate = SampleRate::new(48_000).unwrap();
        let tempo = TempoMap::new(
            sample_rate,
            Bpm::new(Rational::new(120, 1).unwrap()).unwrap(),
            vec![TempoChange {
                at: BeatPosition::new(Rational::new(4, 1).unwrap()),
                bpm: Bpm::new(Rational::new(90, 1).unwrap()).unwrap(),
            }],
        )
        .unwrap();
        let note = |start, duration, amplitude| {
            functone_seq::NoteEvent::new(
                BeatPosition::new(Rational::new(start, 2).unwrap()),
                BeatDuration::new(Rational::new(duration, 2).unwrap()).unwrap(),
                BeatDuration::new(Rational::new(duration, 2).unwrap()).unwrap(),
                functone_seq::Pitch::Hertz(440.0),
                amplitude,
            )
            .unwrap()
        };
        let song = MidiSong {
            ppq: 480,
            tracks: vec![
                functone_seq::midi::MidiTrack {
                    name: None,
                    notes: vec![
                        MidiNote {
                            event: note(0, 1, 100.0 / 127.0),
                            track: 0,
                            channel: 0,
                            note_number: 60,
                            velocity: 100,
                            note_off_velocity: 0,
                        },
                        MidiNote {
                            event: note(0, 1, 90.0 / 127.0),
                            track: 0,
                            channel: 1,
                            note_number: 64,
                            velocity: 90,
                            note_off_velocity: 0,
                        },
                    ],
                },
                functone_seq::midi::MidiTrack {
                    name: None,
                    notes: vec![MidiNote {
                        event: note(2, 2, 80.0 / 127.0),
                        track: 1,
                        channel: 0,
                        note_number: 67,
                        velocity: 80,
                        note_off_velocity: 0,
                    }],
                },
            ],
            tempo,
            diagnostics: Vec::new(),
        };
        let generated = project_json(&song, 48_000).unwrap();
        assert_eq!(generated, project_json(&song, 48_000).unwrap());
        assert!(generated.contains("\"at\":\"4/1\",\"bpm\":\"90/1\""));
        assert!(generated.contains("track_0_channel_0"));
        assert!(generated.contains("track_0_channel_1"));
        assert!(generated.contains("track_1_channel_0"));
        assert!(generated.contains("\"value\":\"60\""));
        crate::validate_selected_project(
            generated.as_bytes(),
            "generated-midi.json",
            "main",
            "audio",
            &ResourceLimits::standard(),
        )
        .unwrap();
    }

    #[test]
    fn json_summary_escapes_paths_and_reports_existing_midi_diagnostics() {
        let song = MidiSong {
            ppq: 480,
            tracks: Vec::new(),
            tempo: TempoMap::new(
                SampleRate::new(48_000).unwrap(),
                Bpm::new(Rational::new(120, 1).unwrap()).unwrap(),
                Vec::new(),
            )
            .unwrap(),
            diagnostics: vec![functone_seq::midi::MidiDiagnostic {
                track: 1,
                tick: 120,
                kind: MidiDiagnosticKind::ProgramChange,
            }],
        };
        let summary = summary_json(&song, Path::new("song \"one\".json"), 48_000);
        assert!(summary.contains("song \\\"one\\\".json"));
        assert!(summary.contains("ProgramChange"));
    }
}
