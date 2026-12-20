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
    BeatDuration, NoteEvent, Rational,
    midi::{
        MidiImport, MidiImportWithNoteEnds, MidiNote, MidiNoteImportInfo, import_smf_with_programs,
        import_smf_with_sustain_details,
    },
};

use crate::{ResourceLimits, resource_limits::ResourceProfile, validate_selected_project};

pub(crate) fn run(args: &[String]) -> Result<(), String> {
    let mut input = None::<PathBuf>;
    let mut output = None::<PathBuf>;
    let mut sample_rate = 48_000u32;
    let mut profile = ResourceProfile::Standard;
    let mut json = false;
    let mut use_gm_programs = false;
    let mut use_sustain = false;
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
            "--gm" => {
                if use_gm_programs {
                    return Err("--gm may be specified once".into());
                }
                use_gm_programs = true;
                index += 1;
            }
            "--sustain" => {
                if use_sustain {
                    return Err("--sustain may be specified once".into());
                }
                use_sustain = true;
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
    let (imported, sustain_extended_notes) = if use_sustain {
        let details = import_smf_with_sustain_details(&bytes, rate)
            .map_err(|error| format!("MIDI import failed: {error:?}"))?;
        if details
            .import
            .midi_port_events
            .iter()
            .any(|event| event.port != 0)
        {
            return Err(
                "MIDI sustain import cannot resolve channel state across nonzero MIDI Port metadata; no Project was written"
                    .into(),
            );
        }
        apply_sustain(details, use_gm_programs)?
    } else {
        (
            import_smf_with_programs(&bytes, rate)
                .map_err(|error| format!("MIDI import failed: {error:?}"))?,
            0,
        )
    };
    let project = project_json(&imported, sample_rate, use_gm_programs)?;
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
    for diagnostic in &imported.song.diagnostics {
        if (use_gm_programs
            && diagnostic.kind == functone_seq::midi::MidiDiagnosticKind::ProgramChange)
            || ((use_gm_programs || use_sustain)
                && diagnostic.kind == functone_seq::midi::MidiDiagnosticKind::ControlChange)
        {
            continue;
        }
        if use_gm_programs {
            eprintln!(
                "warning: MIDI track {} tick {}: {:?} was not applied",
                diagnostic.track, diagnostic.tick, diagnostic.kind
            );
        } else {
            eprintln!(
                "warning: MIDI track {} tick {}: {:?} was not imported; the part uses the default GM piano",
                diagnostic.track, diagnostic.tick, diagnostic.kind
            );
        }
    }
    if use_gm_programs || use_sustain {
        for event in &imported.control_changes {
            if use_sustain && event.controller == 64 {
                continue;
            }
            let label = match event.controller {
                0 | 32 => "Bank Select",
                64 => "Sustain Pedal",
                120 => "All Sound Off",
                121 => "Reset All Controllers",
                123 => "All Notes Off",
                _ => "Control Change",
            };
            eprintln!(
                "warning: MIDI track {} tick {}: {label} controller {} on channel {} (value {}) was not applied",
                event.track, event.tick, event.controller, event.channel, event.value
            );
        }
        if use_gm_programs {
            for change in imported
                .program_changes
                .iter()
                .filter(|change| change.channel == 9)
            {
                eprintln!(
                    "warning: MIDI track {} tick {}: Program Change on Channel 10 does not select a drum kit; GM percussion note numbers are used",
                    change.track, change.tick
                );
            }
            if imported
                .midi_port_events
                .iter()
                .any(|event| event.port != 0)
            {
                eprintln!(
                    "warning: MIDI Port metadata is unsupported; import assumes a single MIDI Port"
                );
            }
        }
    }
    if json {
        println!(
            "{}",
            summary_json(
                &imported,
                &output,
                sample_rate,
                use_gm_programs,
                use_sustain,
                sustain_extended_notes,
            )?
        );
    } else {
        let note_count = imported
            .song
            .tracks
            .iter()
            .map(|track| track.notes.len())
            .sum::<usize>();
        let mapping = if use_gm_programs {
            "GM Program mapping enabled"
        } else {
            "GM piano defaults"
        };
        println!(
            "Imported {} MIDI note(s) in {} part(s) to {} ({} Hz, {mapping}).",
            note_count,
            part_count(&imported, use_gm_programs),
            output.display(),
            sample_rate
        );
        let base_unsupported_count = imported
            .song
            .diagnostics
            .iter()
            .filter(|diagnostic| {
                !(use_gm_programs
                    && diagnostic.kind == functone_seq::midi::MidiDiagnosticKind::ProgramChange)
                    && !((use_gm_programs || use_sustain)
                        && diagnostic.kind == functone_seq::midi::MidiDiagnosticKind::ControlChange)
            })
            .count();
        let unsupported_count = base_unsupported_count
            + if use_gm_programs || use_sustain {
                imported
                    .control_changes
                    .iter()
                    .filter(|event| !(use_sustain && event.controller == 64))
                    .count()
                    + imported
                        .midi_port_events
                        .iter()
                        .filter(|event| event.port != 0)
                        .count()
                    + if use_gm_programs {
                        imported
                            .program_changes
                            .iter()
                            .filter(|change| change.channel == 9)
                            .count()
                    } else {
                        0
                    }
            } else {
                0
            };
        if unsupported_count > 0 {
            println!(
                "{} unsupported MIDI event(s) were reported to stderr and omitted.",
                unsupported_count
            );
        }
        if use_sustain {
            println!(
                "Sustain Pedal import applied; {sustain_extended_notes} Note(s) were extended."
            );
        }
    }
    Ok(())
}

pub(crate) fn usage() -> &'static str {
    "Convert a Standard MIDI File into a validated Early CLI Project v1.\nUsage: functone project import-midi INPUT.mid [-o PROJECT.json] [--gm] [--sustain] [--sample-rate HZ] [--profile standard|large|native_authoring] [--json]\nSupports SMF Format 0/1 with PPQ timing. Each non-empty track/channel/GM Program part becomes a Sequence Renderer. Without --gm, the MP6a behavior is retained and all parts use GM Acoustic Grand Piano. With --gm, Program Change is applied at each Note On (default MIDI Program 0); MIDI Program 0..127 maps to Functone GM Program 1..128. Channel 10 uses GM percussion note numbers 35..81. With --sustain, CC64 values 64..127 hold released Notes until pedal-off; pedal extension changes rendered Note duration and does not model damper resonance or half-pedaling. Bank Select, other Control Change, Pitch Bend, pressure, SysEx and unsupported MIDI Port routing are diagnosed. Existing output files are never overwritten."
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

#[derive(Clone, Copy)]
enum SustainEventKind {
    NoteOff { track: usize, note_index: usize },
    Pedal { channel: u8, value: u8 },
}

#[derive(Clone, Copy)]
struct SustainEvent {
    tick: u64,
    track: usize,
    event_index: usize,
    kind: SustainEventKind,
}

fn apply_sustain(
    details: MidiImportWithNoteEnds,
    use_gm_programs: bool,
) -> Result<(MidiImport, usize), String> {
    if details.note_end_info.len() != details.import.song.tracks.len()
        || details.import.note_info.len() != details.import.song.tracks.len()
    {
        return Err("MIDI importer returned inconsistent Note timing metadata".into());
    }
    let mut events = Vec::new();
    for (track_index, track) in details.import.song.tracks.iter().enumerate() {
        let ends = &details.note_end_info[track_index];
        if details.import.note_info[track_index].len() != track.notes.len()
            || ends.len() != track.notes.len()
        {
            return Err("MIDI importer returned inconsistent Note timing metadata".into());
        }
        for (note_index, end) in ends.iter().enumerate() {
            events.push(SustainEvent {
                tick: end.tick,
                track: track_index,
                event_index: end.event_index,
                kind: SustainEventKind::NoteOff {
                    track: track_index,
                    note_index,
                },
            });
        }
    }
    for control in details
        .import
        .control_changes
        .iter()
        .filter(|event| event.controller == 64)
    {
        events.push(SustainEvent {
            tick: control.tick,
            track: control.track,
            event_index: control.event_index,
            kind: SustainEventKind::Pedal {
                channel: control.channel,
                value: control.value,
            },
        });
    }
    events.sort_by_key(|event| (event.tick, event.track, event.event_index));

    let mut pedal_on = [false; 16];
    let mut pending = (0..16)
        .map(|_| Vec::<(usize, usize)>::new())
        .collect::<Vec<_>>();
    let mut effective_end_ticks = details
        .note_end_info
        .iter()
        .map(|track| track.iter().map(|end| end.tick).collect::<Vec<_>>())
        .collect::<Vec<_>>();
    for event in events {
        match event.kind {
            SustainEventKind::NoteOff { track, note_index } => {
                let note = &details.import.song.tracks[track].notes[note_index];
                if !(use_gm_programs && note.channel == 9) && pedal_on[usize::from(note.channel)] {
                    pending[usize::from(note.channel)].push((track, note_index));
                }
            }
            SustainEventKind::Pedal { channel, value } => {
                let channel_index = usize::from(channel);
                let next_on = value >= 64;
                let previous_on = pedal_on[channel_index];
                pedal_on[channel_index] = next_on;
                if previous_on && !next_on {
                    for (track, note_index) in pending[channel_index].drain(..) {
                        effective_end_ticks[track][note_index] = event.tick;
                    }
                }
            }
        }
    }
    for channel in 0..16 {
        if pedal_on[channel] && !pending[channel].is_empty() {
            return Err(format!(
                "MIDI Sustain Pedal remains on at end of file on channel {channel}; {} released Note(s) have no pedal-off endpoint, so no Project was written",
                pending[channel].len()
            ));
        }
    }

    let note_info = details.import.note_info.clone();
    let note_end_info = details.note_end_info.clone();
    let mut imported = details.import;
    let ppq = u64::from(imported.song.ppq);
    let mut extended_note_count = 0;
    for (track_index, track) in imported.song.tracks.iter_mut().enumerate() {
        for (note_index, note) in track.notes.iter_mut().enumerate() {
            let original_end = note_end_info[track_index][note_index].tick;
            let effective_end = effective_end_ticks[track_index][note_index];
            if effective_end <= original_end {
                continue;
            }
            let start_tick = note_info[track_index][note_index].start_tick;
            let duration_ticks = effective_end
                .checked_sub(start_tick)
                .ok_or("Sustain-extended Note endpoint precedes its start")?;
            if duration_ticks == 0 {
                return Err("Sustain-extended Note has zero duration".into());
            }
            let duration = BeatDuration::new(
                Rational::new(
                    i64::try_from(duration_ticks)
                        .map_err(|_| "Sustain-extended Note duration exceeds supported range")?,
                    ppq,
                )
                .map_err(|error| format!("Sustain-extended Note duration overflow: {error:?}"))?,
            )
            .map_err(|error| format!("Invalid Sustain-extended Note duration: {error:?}"))?;
            note.event = NoteEvent::new(
                note.event.start(),
                duration,
                duration,
                note.event.pitch(),
                note.event.amplitude(),
            )
            .map_err(|error| format!("Invalid Sustain-extended Note: {error:?}"))?;
            extended_note_count += 1;
        }
    }
    Ok((imported, extended_note_count))
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
struct PartKey {
    track: usize,
    channel: u8,
    /// None denotes the fixed GM Percussion voice on MIDI Channel 10.
    program: Option<u8>,
}

type PartNotes<'a> = BTreeMap<PartKey, Vec<(&'a MidiNote, MidiNoteImportInfo)>>;

fn collect_parts(imported: &MidiImport, use_gm_programs: bool) -> Result<PartNotes<'_>, String> {
    let mut parts = BTreeMap::<PartKey, Vec<(&MidiNote, MidiNoteImportInfo)>>::new();
    for (track_index, track) in imported.song.tracks.iter().enumerate() {
        let note_info = imported
            .note_info
            .get(track_index)
            .ok_or("MIDI importer returned inconsistent Note metadata")?;
        if note_info.len() != track.notes.len() {
            return Err("MIDI importer returned inconsistent Note metadata".into());
        }
        for (note, info) in track.notes.iter().zip(note_info.iter().copied()) {
            let percussion = use_gm_programs && note.channel == 9;
            if percussion && !(35..=81).contains(&note.note_number) {
                return Err(format!(
                    "MIDI percussion note {} at track {} tick {} is outside the supported GM range 35..=81; no Project was written",
                    note.note_number, note.track, info.start_tick
                ));
            }
            let program = if percussion {
                None
            } else if use_gm_programs {
                Some(info.program_number)
            } else {
                // Preserve MP6a's generated Project exactly when --gm is absent.
                Some(0)
            };
            parts
                .entry(PartKey {
                    track: note.track,
                    channel: note.channel,
                    program,
                })
                .or_default()
                .push((note, info));
        }
    }
    if parts.len() + 1 > 256 {
        return Err("MIDI requires more than the Early CLI 256-node Graph limit".into());
    }
    Ok(parts)
}

fn part_count(imported: &MidiImport, use_gm_programs: bool) -> usize {
    collect_parts(imported, use_gm_programs).map_or(0, |parts| parts.len())
}

fn part_id(key: PartKey, use_gm_programs: bool) -> String {
    let base = format!("track_{}_channel_{}", key.track, key.channel);
    match (use_gm_programs, key.program) {
        (true, Some(program)) => format!("{base}_program_{}", u16::from(program) + 1),
        _ => base,
    }
}

fn project_json(
    imported: &MidiImport,
    sample_rate: u32,
    use_gm_programs: bool,
) -> Result<String, String> {
    let song = &imported.song;
    let parts = collect_parts(imported, use_gm_programs)?;
    if parts.is_empty() {
        return Err("MIDI contains no paired Note On/Note Off events".into());
    }
    let mut out = String::new();
    let description = if use_gm_programs {
        "Generated deterministically by functone project import-midi --gm. Melodic parts use the MIDI Program active at each Note On; Channel 10 uses GM percussion."
    } else {
        "Generated deterministically by functone project import-midi. Edit each part's GM Voice Graph program_number after import."
    };
    writeln!(
        out,
        "{{\n  \"format_version\": 1,\n  \"metadata\": {{\"name\": \"Imported MIDI\", \"description\": \"{description}\"}},\n  \"settings\": {{\"sample_rate\": {sample_rate}}},"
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

    for (part_index, (key, notes)) in parts.iter().enumerate() {
        if part_index > 0 {
            out.push_str(",\n");
        }
        let sequence_id = part_id(*key, use_gm_programs);
        let end = notes.iter().try_fold(Rational::zero(), |end, (note, _)| {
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
            left.0
                .event
                .start()
                .rational()
                .cmp(&right.0.event.start().rational())
                .then_with(|| left.0.note_number.cmp(&right.0.note_number))
        });
        for (note_index, (note, _info)) in ordered.iter().enumerate() {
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
            let pitch = if use_gm_programs && key.channel == 9 {
                format!(
                    "{{\"kind\":\"gm_percussion\",\"value\":{}}}",
                    note.note_number
                )
            } else {
                format!("{{\"kind\":\"degree\",\"value\":\"{}\"}}", note.note_number)
            };
            writeln!(
                out,
                "      {{\"id\":\"note_{note_index}\",\"start\":\"{start}\",\"duration\":\"{duration}\",\"gate\":\"{gate}\",\"pitch\":{pitch},\"amplitude\":{amplitude}}}"
            )
            .unwrap();
        }
        out.push_str("    ], \"instances\": []}");
    }
    out.push_str("\n  },\n  \"graphs\": {\n    \"main\": {\"parameters\": {}, \"inputs\": {}, \"nodes\": {\n");
    for (part_index, key) in parts.keys().enumerate() {
        if part_index > 0 {
            out.push_str(",\n");
        }
        let id = part_id(*key, use_gm_programs);
        let voice_id = format!("voice_{id}");
        if use_gm_programs && key.channel == 9 {
            write!(
                out,
                "      \"{id}\": {{\"kind\":\"sequence_renderer\",\"mode\":\"per_note\",\"sequence\":{{\"kind\":\"literal\",\"value\":\"{id}\"}},\"tuning\":{{\"kind\":\"literal\",\"value\":\"twelve_tet\"}},\"tempo_map\":{{\"kind\":\"literal\",\"value\":\"midi_tempo\"}},\"output_channels\":{{\"kind\":\"literal\",\"value\":1}},\"voice\":{{\"graph\":\"{voice_id}\",\"output\":\"audio\",\"arguments\":{{\"note_number\":{{\"kind\":\"note_field\",\"field\":\"gm_percussion_note_number\"}},\"velocity\":{{\"kind\":\"note_field\",\"field\":\"amplitude\"}},\"frames\":{{\"kind\":\"note_field\",\"field\":\"gate_frames\"}}}},\"inputs\":{{}}}}}}"
            )
            .unwrap();
        } else {
            write!(
                out,
                "      \"{id}\": {{\"kind\":\"sequence_renderer\",\"mode\":\"per_note\",\"sequence\":{{\"kind\":\"literal\",\"value\":\"{id}\"}},\"tuning\":{{\"kind\":\"literal\",\"value\":\"twelve_tet\"}},\"tempo_map\":{{\"kind\":\"literal\",\"value\":\"midi_tempo\"}},\"output_channels\":{{\"kind\":\"literal\",\"value\":1}},\"voice\":{{\"graph\":\"{voice_id}\",\"output\":\"audio\",\"arguments\":{{\"frequency_hz\":{{\"kind\":\"note_field\",\"field\":\"frequency_hz\"}},\"velocity\":{{\"kind\":\"note_field\",\"field\":\"amplitude\"}},\"frames\":{{\"kind\":\"note_field\",\"field\":\"gate_frames\"}}}},\"inputs\":{{}}}}}}"
            )
            .unwrap();
        }
        out.push('\n');
    }
    let part_names = parts
        .keys()
        .map(|key| {
            format!(
                "\"kind\":\"node_output\",\"node\":\"{}\",\"port\":\"audio\"",
                part_id(*key, use_gm_programs)
            )
        })
        .collect::<Vec<_>>();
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
            write!(out, "1").unwrap();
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
    for (part_index, key) in parts.keys().enumerate() {
        if part_index > 0 {
            out.push_str(",\n");
        }
        let id = part_id(*key, use_gm_programs);
        let voice_id = format!("voice_{id}");
        if use_gm_programs && key.channel == 9 {
            write!(
                out,
                "    \"{voice_id}\": {{\"parameters\": {{\"note_number\": {{\"type\": {{\"kind\": \"u32\"}}}}, \"velocity\": {{\"type\": {{\"kind\": \"f64\"}}}}, \"frames\": {{\"type\": {{\"kind\": \"frame_count\"}}}}}}, \"inputs\": {{}}, \"nodes\": {{\"hit\": {{\"kind\": \"primitive\", \"op\": \"gm_percussion\", \"parameters\": {{\"note_number\": {{\"kind\": \"parameter\", \"parameter\": \"note_number\"}}, \"velocity\": {{\"kind\": \"parameter\", \"parameter\": \"velocity\"}}, \"frames\": {{\"kind\": \"parameter\", \"parameter\": \"frames\"}}}}, \"inputs\": {{}}}}}}, \"outputs\": {{\"audio\": {{\"type\": {{\"kind\": \"audio\"}}, \"source\": {{\"kind\": \"node_output\", \"node\": \"hit\", \"port\": \"audio\"}}}}}}}}"
            )
            .unwrap();
        } else {
            let gm_program_number = u16::from(key.program.unwrap_or(0)) + 1;
            write!(
                out,
                "    \"{voice_id}\": {{\"parameters\": {{\"frequency_hz\": {{\"type\": {{\"kind\": \"f64\"}}}}, \"velocity\": {{\"type\": {{\"kind\": \"f64\"}}}}, \"frames\": {{\"type\": {{\"kind\": \"frame_count\"}}}}}}, \"inputs\": {{}}, \"nodes\": {{\"tone\": {{\"kind\": \"primitive\", \"op\": \"gm_instrument\", \"parameters\": {{\"program_number\": {{\"kind\": \"literal\", \"value\": {gm_program_number}}}, \"frequency_hz\": {{\"kind\": \"parameter\", \"parameter\": \"frequency_hz\"}}, \"velocity\": {{\"kind\": \"parameter\", \"parameter\": \"velocity\"}}, \"frames\": {{\"kind\": \"parameter\", \"parameter\": \"frames\"}}}}, \"inputs\": {{}}}}}}, \"outputs\": {{\"audio\": {{\"type\": {{\"kind\": \"audio\"}}, \"source\": {{\"kind\": \"node_output\", \"node\": \"tone\", \"port\": \"audio\"}}}}}}}}"
            )
            .unwrap();
        }
    }
    out.push_str("\n  }\n}\n");
    Ok(out)
}

fn summary_json(
    imported: &MidiImport,
    output: &Path,
    sample_rate: u32,
    use_gm_programs: bool,
    use_sustain: bool,
    sustain_extended_notes: usize,
) -> Result<String, String> {
    let song = &imported.song;
    let parts = collect_parts(imported, use_gm_programs)?;
    let mut diagnostics = String::new();
    for diagnostic in song.diagnostics.iter().filter(|diagnostic| {
        !(use_gm_programs
            && diagnostic.kind == functone_seq::midi::MidiDiagnosticKind::ProgramChange)
            && !((use_gm_programs || use_sustain)
                && diagnostic.kind == functone_seq::midi::MidiDiagnosticKind::ControlChange)
    }) {
        if !diagnostics.is_empty() {
            diagnostics.push(',');
        }
        write!(
            diagnostics,
            "{{\"track\":{},\"tick\":{},\"kind\":\"{:?}\"}}",
            diagnostic.track, diagnostic.tick, diagnostic.kind
        )
        .unwrap();
    }
    if use_gm_programs || use_sustain {
        for event in &imported.control_changes {
            if use_sustain && event.controller == 64 {
                continue;
            }
            if !diagnostics.is_empty() {
                diagnostics.push(',');
            }
            let kind = match event.controller {
                0 | 32 => "BankSelectUnsupported",
                64 => "SustainPedalUnsupported",
                120 => "AllSoundOffUnsupported",
                121 => "ResetAllControllersUnsupported",
                123 => "AllNotesOffUnsupported",
                _ => "ControlChangeUnsupported",
            };
            write!(
                diagnostics,
                "{{\"track\":{},\"tick\":{},\"kind\":\"{kind}\",\"channel\":{},\"controller\":{},\"value\":{}}}",
                event.track, event.tick, event.channel, event.controller, event.value
            )
            .unwrap();
        }
        if use_gm_programs {
            for event in imported
                .midi_port_events
                .iter()
                .filter(|event| event.port != 0)
            {
                if !diagnostics.is_empty() {
                    diagnostics.push(',');
                }
                write!(
                    diagnostics,
                    "{{\"track\":{},\"tick\":{},\"kind\":\"MidiPortUnsupported\",\"port\":{}}}",
                    event.track, event.tick, event.port
                )
                .unwrap();
            }
            for change in imported
                .program_changes
                .iter()
                .filter(|change| change.channel == 9)
            {
                if !diagnostics.is_empty() {
                    diagnostics.push(',');
                }
                write!(
                    diagnostics,
                    "{{\"track\":{},\"tick\":{},\"kind\":\"ProgramChangeIgnoredOnChannel10\"}}",
                    change.track, change.tick
                )
                .unwrap();
            }
        }
    }
    let mut assignments = String::new();
    let mut note_count = 0usize;
    for (index, (key, notes)) in parts.iter().enumerate() {
        if index > 0 {
            assignments.push(',');
        }
        note_count += notes.len();
        let id = part_id(*key, use_gm_programs);
        if let Some(program) = key.program {
            write!(
                assignments,
                "{{\"id\":{},\"track\":{},\"channel\":{},\"kind\":\"gm_instrument\",\"midi_program_number\":{},\"gm_program_number\":{},\"notes\":{}}}",
                json_string(&id),
                key.track,
                key.channel,
                program,
                u16::from(program) + 1,
                notes.len()
            )
            .unwrap();
        } else {
            write!(
                assignments,
                "{{\"id\":{},\"track\":{},\"channel\":{},\"kind\":\"gm_percussion\",\"note_range\":\"35..=81\",\"notes\":{}}}",
                json_string(&id),
                key.track,
                key.channel,
                notes.len()
            )
            .unwrap();
        }
    }
    let sustain_summary = if use_sustain {
        format!(",\"sustain_applied\":true,\"sustain_extended_notes\":{sustain_extended_notes}")
    } else {
        String::new()
    };
    Ok(format!(
        "{{\"format_version\":1,\"output\":{},\"sample_rate\":{},\"parts\":{},\"notes\":{},\"gm_mapping_enabled\":{}{sustain_summary},\"part_assignments\":[{}],\"diagnostics\":[{}]}}",
        json_string(&output.to_string_lossy()),
        sample_rate,
        parts.len(),
        note_count,
        use_gm_programs,
        assignments,
        diagnostics
    ))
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

    #[test]
    fn project_json_groups_track_channels_and_preserves_rational_notes_and_tempo() {
        let sample_rate = SampleRate::new(48_000).unwrap();
        let imported = import_smf_with_programs(
            include_bytes!("../../../examples/midi/format1_tempo_channels.mid"),
            sample_rate,
        )
        .unwrap();
        let generated = project_json(&imported, 48_000, false).unwrap();
        assert_eq!(generated, project_json(&imported, 48_000, false).unwrap());
        assert!(generated.contains("\"at\":\"1/1\",\"bpm\":\"150/1\""));
        assert!(generated.contains("track_1_channel_0"));
        assert!(generated.contains("track_2_channel_1"));
        assert!(generated.contains("\"value\":\"60\""));
        assert!(generated.contains("\"program_number\": {\"kind\": \"literal\", \"value\": 1}"));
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
        let imported = import_smf_with_programs(
            include_bytes!("../../../examples/midi/format1_tempo_channels.mid"),
            SampleRate::new(48_000).unwrap(),
        )
        .unwrap();
        let summary = summary_json(
            &imported,
            Path::new("song \"one\".json"),
            48_000,
            false,
            false,
            0,
        )
        .unwrap();
        assert!(summary.contains("song \\\"one\\\".json"));
        assert!(summary.contains("ProgramChange"));
        assert!(summary.contains("\"part_assignments\""));
    }
}
