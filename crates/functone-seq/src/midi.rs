//! Standard MIDI File import/export boundary. MIDI remains an interchange
//! representation; sequence time and pitch stay rational beats and Hertz.

use crate::{
    BeatDuration, BeatPosition, Bpm, NoteEvent, NoteSequence, Pitch, Rational, TempoChange,
    TempoMap,
};
use functone_core::SampleRate;
use midly::{
    Format, Header, MetaMessage, MidiMessage, Smf, Timing, TrackEventKind,
    num::{u4, u7, u15, u24, u28},
};
use std::collections::VecDeque;

pub const MAX_MIDI_EVENTS: usize = 2_000_000;

type NoteQueues = Vec<Vec<VecDeque<(u64, u8, usize)>>>;

#[derive(Clone, Debug, PartialEq)]
pub struct MidiNote {
    pub event: NoteEvent,
    pub track: usize,
    pub channel: u8,
    pub note_number: u8,
    pub velocity: u8,
    pub note_off_velocity: u8,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MidiTrack {
    pub name: Option<String>,
    pub notes: Vec<MidiNote>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MidiDiagnostic {
    pub track: usize,
    pub tick: u64,
    pub kind: MidiDiagnosticKind,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MidiDiagnosticKind {
    UnsupportedEvent,
    ProgramChange,
    PitchBend,
    ControlChange,
    Pressure,
    SysEx,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MidiSong {
    pub ppq: u16,
    pub tracks: Vec<MidiTrack>,
    pub tempo: TempoMap,
    pub diagnostics: Vec<MidiDiagnostic>,
}

/// A Program Change with the SMF source ordering needed to resolve channel
/// state across Format 1 tracks. `program_number` is MIDI's zero-based value.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MidiProgramChange {
    pub track: usize,
    pub tick: u64,
    pub event_index: usize,
    pub channel: u8,
    pub program_number: u8,
}

/// Source location and resolved channel Program for one imported Note. Entries
/// are aligned with `MidiSong::tracks[track].notes`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MidiNoteImportInfo {
    pub start_tick: u64,
    pub event_index: usize,
    pub program_number: u8,
}

/// Additional event information returned by the opt-in detailed importer.
/// MIDI Port metadata does not change channel routing; it is exposed so a
/// caller can diagnose files that violate the single-port import assumption.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MidiPortEvent {
    pub track: usize,
    pub tick: u64,
    pub event_index: usize,
    pub port: u8,
}

/// Controller details exposed by the detailed importer. Legacy
/// ControlChange diagnostics remain unchanged.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MidiControlChange {
    pub track: usize,
    pub tick: u64,
    pub event_index: usize,
    pub channel: u8,
    pub controller: u8,
    pub value: u8,
}

/// Pitch Bend event with its 14-bit raw value and absolute SMF ordering.
/// `value` ranges from 0 through 16383; center is 8192.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MidiPitchBend {
    pub track: usize,
    pub tick: u64,
    pub event_index: usize,
    pub channel: u8,
    pub value: u16,
}

/// Existing parsed song plus Program Change snapshots and MIDI Port metadata.
#[derive(Clone, Debug, PartialEq)]
pub struct MidiImport {
    pub song: MidiSong,
    pub program_changes: Vec<MidiProgramChange>,
    pub note_info: Vec<Vec<MidiNoteImportInfo>>,
    pub midi_port_events: Vec<MidiPortEvent>,
    pub control_changes: Vec<MidiControlChange>,
}

/// Physical Note Off location aligned with one decoded MIDI Note. This
/// additional type is returned by [`import_smf_with_sustain_details`] so the
/// original detailed import structs and APIs remain source-compatible.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MidiNoteEndInfo {
    pub tick: u64,
    pub event_index: usize,
}

/// Detailed import plus physical Note Off locations aligned per track.
#[derive(Clone, Debug, PartialEq)]
pub struct MidiImportWithNoteEnds {
    pub import: MidiImport,
    pub note_end_info: Vec<Vec<MidiNoteEndInfo>>,
}

/// Detailed import for ordered Pitch Bend conversion. Note ends are included
/// so a caller can combine Pitch Bend with duration-based Sustain handling.
#[derive(Clone, Debug, PartialEq)]
pub struct MidiImportWithPitchBends {
    pub import: MidiImport,
    pub note_end_info: Vec<Vec<MidiNoteEndInfo>>,
    pub pitch_bends: Vec<MidiPitchBend>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ExportOptions {
    /// None chooses the smallest PPQ (LCM of event denominators) up to 32767.
    pub ppq: Option<u16>,
    pub allow_time_quantization: bool,
    pub allow_pitch_approximation: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum MidiLoss {
    Timing {
        track: usize,
        source_beat: Rational,
        encoded_beat: Rational,
    },
    Pitch {
        track: usize,
        source_hz: f64,
        note_number: u8,
        cents_error: f64,
    },
    Velocity {
        track: usize,
        source: f64,
        encoded: u8,
        linear_error: f64,
    },
    Tempo {
        source_bpm: Rational,
        encoded_microseconds: u32,
        bpm_error: f64,
    },
    NoteDurationNotRepresented {
        track: usize,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct ExportedSmf {
    pub bytes: Vec<u8>,
    pub ppq: u16,
    pub losses: Vec<MidiLoss>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ImportOptions {
    pub reference_note: u8,
    pub reference_hz: f64,
}
impl Default for ImportOptions {
    fn default() -> Self {
        Self {
            reference_note: 69,
            reference_hz: 440.0,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MidiError {
    Parse,
    UnsupportedFormat,
    UnsupportedTiming,
    InvalidTempo,
    TooManyEvents,
    UnmatchedNoteOn { track: usize, channel: u8, key: u8 },
    UnmatchedNoteOff { track: usize, channel: u8, key: u8 },
    InvalidSequence,
    Encode,
}

/// Decode Format 0/1 PPQ SMF. Repeated same-key note-ons pair FIFO within
/// each track/channel. Velocity-zero Note On is a Note Off.
pub fn import_smf(bytes: &[u8], sample_rate: SampleRate) -> Result<MidiSong, MidiError> {
    import_smf_with_options(bytes, sample_rate, ImportOptions::default())
}

pub fn import_smf_with_options(
    bytes: &[u8],
    sample_rate: SampleRate,
    pitch_map: ImportOptions,
) -> Result<MidiSong, MidiError> {
    import_smf_internal(bytes, sample_rate, pitch_map, false, false, false)
        .map(|details| details.import.song)
}

/// Decode Format 0/1 PPQ SMF and resolve the channel Program active at each
/// Note On. Program state is shared across tracks and same-tick events are
/// ordered by `(tick, track index, event index)`. MIDI's default Program is 0.
pub fn import_smf_with_programs(
    bytes: &[u8],
    sample_rate: SampleRate,
) -> Result<MidiImport, MidiError> {
    import_smf_with_programs_and_options(bytes, sample_rate, ImportOptions::default())
}

/// Detailed variant of [`import_smf_with_options`]. The original importer API
/// and `MidiSong` data model remain unchanged.
pub fn import_smf_with_programs_and_options(
    bytes: &[u8],
    sample_rate: SampleRate,
    pitch_map: ImportOptions,
) -> Result<MidiImport, MidiError> {
    import_smf_internal(bytes, sample_rate, pitch_map, true, false, false)
        .map(|details| details.import)
}

/// Decode Format 0/1 PPQ SMF with Program, Controller, and physical Note Off
/// details aligned to the imported Notes. Existing import return types are
/// unchanged; this API supports consumers that need ordered sustain handling.
pub fn import_smf_with_sustain_details(
    bytes: &[u8],
    sample_rate: SampleRate,
) -> Result<MidiImportWithNoteEnds, MidiError> {
    import_smf_with_sustain_details_and_options(bytes, sample_rate, ImportOptions::default())
}

/// Options variant of [`import_smf_with_sustain_details`].
pub fn import_smf_with_sustain_details_and_options(
    bytes: &[u8],
    sample_rate: SampleRate,
    pitch_map: ImportOptions,
) -> Result<MidiImportWithNoteEnds, MidiError> {
    import_smf_internal(bytes, sample_rate, pitch_map, true, true, false).map(|details| {
        MidiImportWithNoteEnds {
            import: details.import,
            note_end_info: details.note_end_info,
        }
    })
}

/// Decode SMF Format 0/1 and retain ordered Pitch Bend events with FIFO-paired
/// Note Off locations. Existing importer APIs and return types are unchanged.
pub fn import_smf_with_pitch_bends(
    bytes: &[u8],
    sample_rate: SampleRate,
) -> Result<MidiImportWithPitchBends, MidiError> {
    import_smf_with_pitch_bends_and_options(bytes, sample_rate, ImportOptions::default())
}

/// Options variant of [`import_smf_with_pitch_bends`].
pub fn import_smf_with_pitch_bends_and_options(
    bytes: &[u8],
    sample_rate: SampleRate,
    pitch_map: ImportOptions,
) -> Result<MidiImportWithPitchBends, MidiError> {
    import_smf_internal(bytes, sample_rate, pitch_map, true, true, true)
}

fn import_smf_internal(
    bytes: &[u8],
    sample_rate: SampleRate,
    pitch_map: ImportOptions,
    include_program_details: bool,
    include_note_end_details: bool,
    include_pitch_bend_details: bool,
) -> Result<MidiImportWithPitchBends, MidiError> {
    if !pitch_map.reference_hz.is_finite() || pitch_map.reference_hz <= 0.0 {
        return Err(MidiError::InvalidSequence);
    }
    let smf = Smf::parse(bytes).map_err(|_| MidiError::Parse)?;
    if !matches!(smf.header.format, Format::SingleTrack | Format::Parallel) {
        return Err(MidiError::UnsupportedFormat);
    }
    let ppq = match smf.header.timing {
        Timing::Metrical(value) if value.as_int() > 0 => value.as_int(),
        _ => return Err(MidiError::UnsupportedTiming),
    };
    let mut tempo_events = Vec::<(u64, usize, usize, u32)>::new();
    let mut program_changes = Vec::<MidiProgramChange>::new();
    let mut midi_port_events = Vec::<MidiPortEvent>::new();
    let mut control_changes = Vec::<MidiControlChange>::new();
    let mut pitch_bends = Vec::<MidiPitchBend>::new();
    let mut tracks = Vec::with_capacity(smf.tracks.len());
    let mut note_end_info = if include_note_end_details {
        Vec::<Vec<MidiNoteEndInfo>>::with_capacity(smf.tracks.len())
    } else {
        Vec::new()
    };
    let mut note_origins = if include_program_details {
        Vec::<Vec<(u64, usize)>>::with_capacity(smf.tracks.len())
    } else {
        Vec::new()
    };
    let mut diagnostics = Vec::new();
    let mut event_count = 0usize;
    for (track_index, track) in smf.tracks.iter().enumerate() {
        let mut tick = 0u64;
        let mut name = None;
        let mut queues: Vec<Vec<VecDeque<(u64, u8, usize)>>> = (0..16)
            .map(|_| (0..128).map(|_| VecDeque::new()).collect())
            .collect();
        let mut notes = Vec::new();
        let mut note_origins_for_track = Vec::new();
        let mut note_end_info_for_track = Vec::new();
        for (event_index, event) in track.iter().enumerate() {
            event_count += 1;
            if event_count > MAX_MIDI_EVENTS {
                return Err(MidiError::TooManyEvents);
            }
            tick = tick
                .checked_add(u64::from(event.delta.as_int()))
                .ok_or(MidiError::TooManyEvents)?;
            match event.kind {
                TrackEventKind::Meta(MetaMessage::Tempo(us)) => {
                    let us = us.as_int();
                    if us == 0 {
                        return Err(MidiError::InvalidTempo);
                    }
                    tempo_events.push((tick, track_index, event_index, us));
                }
                TrackEventKind::Meta(MetaMessage::TrackName(text)) => {
                    name = Some(String::from_utf8_lossy(text).into_owned())
                }
                TrackEventKind::Meta(MetaMessage::MidiPort(port)) => {
                    if include_program_details {
                        midi_port_events.push(MidiPortEvent {
                            track: track_index,
                            tick,
                            event_index,
                            port: port.as_int(),
                        });
                    }
                }
                TrackEventKind::Midi {
                    channel,
                    message: MidiMessage::NoteOn { key, vel },
                } if vel.as_int() != 0 => {
                    queues[channel.as_int() as usize][key.as_int() as usize].push_back((
                        tick,
                        vel.as_int(),
                        event_index,
                    ));
                }
                TrackEventKind::Midi {
                    channel,
                    message: MidiMessage::NoteOn { key, .. },
                } => {
                    close_note(
                        &mut queues,
                        &mut notes,
                        include_program_details.then_some(&mut note_origins_for_track),
                        include_note_end_details.then_some(&mut note_end_info_for_track),
                        track_index,
                        tick,
                        event_index,
                        ppq,
                        channel.as_int(),
                        key.as_int(),
                        0,
                        pitch_map,
                    )?;
                }
                TrackEventKind::Midi {
                    channel,
                    message: MidiMessage::NoteOff { key, vel },
                } => {
                    close_note(
                        &mut queues,
                        &mut notes,
                        include_program_details.then_some(&mut note_origins_for_track),
                        include_note_end_details.then_some(&mut note_end_info_for_track),
                        track_index,
                        tick,
                        event_index,
                        ppq,
                        channel.as_int(),
                        key.as_int(),
                        vel.as_int(),
                        pitch_map,
                    )?;
                }
                TrackEventKind::Midi {
                    channel,
                    message: MidiMessage::ProgramChange { program },
                } => {
                    if include_program_details {
                        program_changes.push(MidiProgramChange {
                            track: track_index,
                            tick,
                            event_index,
                            channel: channel.as_int(),
                            program_number: program.as_int(),
                        });
                    }
                    diagnostics.push(MidiDiagnostic {
                        track: track_index,
                        tick,
                        kind: MidiDiagnosticKind::ProgramChange,
                    });
                }
                TrackEventKind::Midi {
                    channel,
                    message: MidiMessage::Controller { controller, value },
                } => {
                    if include_program_details {
                        control_changes.push(MidiControlChange {
                            track: track_index,
                            tick,
                            event_index,
                            channel: channel.as_int(),
                            controller: controller.as_int(),
                            value: value.as_int(),
                        });
                    }
                    diagnostics.push(MidiDiagnostic {
                        track: track_index,
                        tick,
                        kind: MidiDiagnosticKind::ControlChange,
                    });
                }
                TrackEventKind::Midi {
                    channel,
                    message: MidiMessage::PitchBend { bend },
                } => {
                    if include_pitch_bend_details {
                        pitch_bends.push(MidiPitchBend {
                            track: track_index,
                            tick,
                            event_index,
                            channel: channel.as_int(),
                            value: u16::try_from(i32::from(bend.as_int()) + 8192)
                                .map_err(|_| MidiError::InvalidSequence)?,
                        });
                    }
                    diagnostics.push(MidiDiagnostic {
                        track: track_index,
                        tick,
                        kind: MidiDiagnosticKind::PitchBend,
                    });
                }
                TrackEventKind::Midi { channel, message } => {
                    let kind = match message {
                        MidiMessage::ChannelAftertouch { .. } | MidiMessage::Aftertouch { .. } => {
                            MidiDiagnosticKind::Pressure
                        }
                        _ => MidiDiagnosticKind::UnsupportedEvent,
                    };
                    diagnostics.push(MidiDiagnostic {
                        track: track_index,
                        tick,
                        kind,
                    });
                    let _ = channel;
                }
                TrackEventKind::SysEx(_) | TrackEventKind::Escape(_) => {
                    diagnostics.push(MidiDiagnostic {
                        track: track_index,
                        tick,
                        kind: MidiDiagnosticKind::SysEx,
                    })
                }
                _ => {}
            }
        }
        for (channel, keys) in queues.iter().enumerate() {
            for (key, pending) in keys.iter().enumerate() {
                if !pending.is_empty() {
                    return Err(MidiError::UnmatchedNoteOn {
                        track: track_index,
                        channel: channel as u8,
                        key: key as u8,
                    });
                }
            }
        }
        if include_program_details {
            note_origins.push(note_origins_for_track);
        }
        if include_note_end_details {
            note_end_info.push(note_end_info_for_track);
        }
        tracks.push(MidiTrack { name, notes });
    }
    tempo_events.sort_by_key(|&(tick, track, order, _)| (tick, track, order));
    let mut changes = Vec::new();
    let mut base = Bpm::new(Rational::new(120, 1).unwrap()).unwrap();
    for (tick, _, _, us) in tempo_events {
        let bpm = Bpm::new(
            Rational::new(60_000_000, u64::from(us)).map_err(|_| MidiError::InvalidTempo)?,
        )
        .map_err(|_| MidiError::InvalidTempo)?;
        let at = BeatPosition::new(
            Rational::new(
                i64::try_from(tick).map_err(|_| MidiError::TooManyEvents)?,
                u64::from(ppq),
            )
            .map_err(|_| MidiError::InvalidSequence)?,
        );
        if tick == 0 {
            base = bpm;
        } else if changes
            .last()
            .is_some_and(|c: &TempoChange| c.at.rational() == at.rational())
        {
            *changes.last_mut().unwrap() = TempoChange { at, bpm };
        } else {
            changes.push(TempoChange { at, bpm });
        }
    }
    let tempo =
        TempoMap::new(sample_rate, base, changes).map_err(|_| MidiError::InvalidSequence)?;
    let note_info = if include_program_details {
        program_changes.sort_by_key(|change| (change.tick, change.track, change.event_index));
        let mut changes_by_channel: [Vec<MidiProgramChange>; 16] =
            std::array::from_fn(|_| Vec::new());
        for change in &program_changes {
            changes_by_channel[usize::from(change.channel)].push(*change);
        }
        tracks
            .iter()
            .enumerate()
            .map(|(track, midi_track)| {
                midi_track
                    .notes
                    .iter()
                    .zip(&note_origins[track])
                    .map(|(note, &(start_tick, event_index))| {
                        let key = (start_tick, track, event_index);
                        let channel_changes = &changes_by_channel[usize::from(note.channel)];
                        let active = channel_changes.partition_point(|change| {
                            (change.tick, change.track, change.event_index) <= key
                        });
                        MidiNoteImportInfo {
                            start_tick,
                            event_index,
                            program_number: active
                                .checked_sub(1)
                                .map(|index| channel_changes[index].program_number)
                                .unwrap_or(0),
                        }
                    })
                    .collect()
            })
            .collect()
    } else {
        Vec::new()
    };
    Ok(MidiImportWithPitchBends {
        import: MidiImport {
            song: MidiSong {
                ppq,
                tracks,
                tempo,
                diagnostics,
            },
            program_changes,
            note_info,
            midi_port_events,
            control_changes,
        },
        note_end_info,
        pitch_bends,
    })
}

/// Minimal deterministic Format 1 export for rationally-timed notes. This
/// initial API accepts only default A440 twelve-tone pitches and exact ticks.
pub fn export_smf(song: &MidiSong) -> Result<Vec<u8>, MidiError> {
    Ok(export_smf_with_options(
        song,
        ExportOptions {
            ppq: Some(song.ppq),
            ..ExportOptions::default()
        },
    )?
    .bytes)
}

pub fn export_smf_with_options(
    song: &MidiSong,
    options: ExportOptions,
) -> Result<ExportedSmf, MidiError> {
    export_smf_with_track_programs(song, &vec![None; song.tracks.len()], options)
}

/// Export a Format 1 SMF and optionally write a zero-based GM Program Change
/// at tick zero for each supplied MIDI track. `None` leaves the channel's
/// default program unchanged (used for percussion channel 10).
pub fn export_smf_with_track_programs(
    song: &MidiSong,
    track_programs: &[Option<u8>],
    options: ExportOptions,
) -> Result<ExportedSmf, MidiError> {
    export_smf_with_track_programs_and_tempo_approximation(song, track_programs, options, false)
}

/// Variant of [`export_smf_with_track_programs`] that can encode a base tempo
/// whose microseconds-per-quarter value is not integral, reporting the rounded
/// value through `MidiLoss::Tempo`. Existing strict API behavior is unchanged.
pub fn export_smf_with_track_programs_and_tempo_approximation(
    song: &MidiSong,
    track_programs: &[Option<u8>],
    options: ExportOptions,
    allow_base_tempo_approximation: bool,
) -> Result<ExportedSmf, MidiError> {
    if track_programs.len() != song.tracks.len() {
        return Err(MidiError::InvalidSequence);
    }
    if song
        .tracks
        .iter()
        .zip(track_programs)
        .any(|(track, program)| {
            program.is_some()
                && track.notes.first().is_none_or(|first| {
                    track.notes.iter().any(|note| note.channel != first.channel)
                })
        })
    {
        return Err(MidiError::InvalidSequence);
    }
    let ppq = match options.ppq {
        Some(ppq) => ppq,
        None => match choose_ppq(song) {
            Ok(ppq) => ppq,
            Err(MidiError::InvalidSequence) if options.allow_time_quantization => 32767,
            Err(error) => return Err(error),
        },
    };
    if ppq == 0 || ppq > 32767 {
        return Err(MidiError::InvalidSequence);
    }
    let mut losses = Vec::new();
    let mut tracks = Vec::new();
    let base_us = match tempo_us(song.tempo.base_bpm()) {
        Ok(value) => value,
        Err(MidiError::InvalidTempo) if allow_base_tempo_approximation => {
            let encoded = tempo_us_approx(song.tempo.base_bpm())?;
            losses.push(tempo_loss(song.tempo.base_bpm(), encoded));
            encoded
        }
        Err(error) => return Err(error),
    };
    let mut tempos = vec![(0u64, base_us)];
    for change in song.tempo.changes() {
        let (tick, encoded) = beat_tick(
            change.at.rational(),
            ppq,
            options.allow_time_quantization,
            &mut losses,
            0,
        )?;
        let us = tempo_us_approx(change.bpm)?;
        if us != tempo_us(change.bpm).unwrap_or(u32::MAX) {
            losses.push(tempo_loss(change.bpm, us));
        }
        let _ = encoded;
        tempos.push((tick, us));
    }
    tempos.sort_by_key(|entry| entry.0);
    let mut conductor = Vec::new();
    let mut last_tick = 0;
    for (tick, us) in tempos {
        let delta = tick
            .checked_sub(last_tick)
            .ok_or(MidiError::InvalidSequence)?;
        if delta > 0x0fff_ffff {
            return Err(MidiError::TooManyEvents);
        }
        last_tick = tick;
        conductor.push(midly::TrackEvent {
            delta: u28::new(delta as u32),
            kind: TrackEventKind::Meta(MetaMessage::Tempo(u24::new(us))),
        });
    }
    conductor.push(midly::TrackEvent {
        delta: u28::new(0),
        kind: TrackEventKind::Meta(MetaMessage::EndOfTrack),
    });
    tracks.push(conductor);
    for (track_index, track) in song.tracks.iter().enumerate() {
        let mut events: Vec<(u64, bool, u8, u8, u8)> = Vec::new();
        for note in &track.notes {
            if note.event.note_duration().rational() != note.event.gate_duration().rational() {
                losses.push(MidiLoss::NoteDurationNotRepresented { track: track_index });
            }
            let (start, _) = beat_tick(
                note.event.start().rational(),
                ppq,
                options.allow_time_quantization,
                &mut losses,
                track_index,
            )?;
            let end_beat = note
                .event
                .start()
                .rational()
                .checked_add(note.event.gate_duration().rational())
                .map_err(|_| MidiError::InvalidSequence)?;
            let (end, _) = beat_tick(
                end_beat,
                ppq,
                options.allow_time_quantization,
                &mut losses,
                track_index,
            )?;
            if end <= start {
                return Err(MidiError::InvalidSequence);
            }
            let source_hz = match note.event.pitch() {
                Pitch::Hertz(hz) => hz,
                Pitch::ScaleDegree(_) => return Err(MidiError::InvalidSequence),
            };
            let midi_float = 69.0 + 12.0 * (source_hz / 440.0).log2();
            let nearest = midi_float.round_ties_even();
            if !(0.0..=127.0).contains(&nearest) {
                return Err(MidiError::InvalidSequence);
            }
            let semitone_error = midi_float - nearest;
            if semitone_error.abs() > 1e-9 && !options.allow_pitch_approximation {
                return Err(MidiError::InvalidSequence);
            }
            let key = nearest as u8;
            if semitone_error.abs() > 1e-9 {
                losses.push(MidiLoss::Pitch {
                    track: track_index,
                    source_hz,
                    note_number: key,
                    cents_error: semitone_error * 100.0,
                });
            }
            let source_amp = note.event.amplitude();
            let velocity = (source_amp.clamp(0.0, 1.0) * 127.0).round_ties_even() as u8;
            if (source_amp - f64::from(velocity) / 127.0).abs() > 1e-12 {
                if !options.allow_pitch_approximation {
                    return Err(MidiError::InvalidSequence);
                }
                losses.push(MidiLoss::Velocity {
                    track: track_index,
                    source: source_amp,
                    encoded: velocity,
                    linear_error: f64::from(velocity) / 127.0 - source_amp,
                });
            }
            events.push((start, true, note.channel, key, velocity));
            events.push((end, false, note.channel, key, note.note_off_velocity));
        }
        events.sort_by_key(|&(tick, on, ch, key, _)| (tick, on, ch, key)); // off(false) first
        let mut previous = 0u64;
        let mut out = Vec::new();
        if let Some(program) = track_programs[track_index] {
            let channel = track
                .notes
                .first()
                .map(|note| note.channel)
                .ok_or(MidiError::InvalidSequence)?;
            out.push(midly::TrackEvent {
                delta: u28::new(0),
                kind: TrackEventKind::Midi {
                    channel: u4::new(channel),
                    message: MidiMessage::ProgramChange {
                        program: u7::new(program),
                    },
                },
            });
        }
        for (tick, on, channel, key, velocity) in events {
            let delta = tick
                .checked_sub(previous)
                .ok_or(MidiError::InvalidSequence)?;
            if delta > 0x0fff_ffff {
                return Err(MidiError::TooManyEvents);
            }
            previous = tick;
            let message = if on {
                MidiMessage::NoteOn {
                    key: u7::new(key),
                    vel: u7::new(velocity),
                }
            } else {
                MidiMessage::NoteOff {
                    key: u7::new(key),
                    vel: u7::new(velocity),
                }
            };
            out.push(midly::TrackEvent {
                delta: u28::new(delta as u32),
                kind: TrackEventKind::Midi {
                    channel: u4::new(channel),
                    message,
                },
            });
        }
        out.push(midly::TrackEvent {
            delta: u28::new(0),
            kind: TrackEventKind::Meta(MetaMessage::EndOfTrack),
        });
        tracks.push(out);
    }
    let smf = Smf {
        header: Header::new(Format::Parallel, Timing::Metrical(u15::new(ppq))),
        tracks,
    };
    let mut bytes = Vec::new();
    smf.write_std(&mut bytes).map_err(|_| MidiError::Encode)?;
    Ok(ExportedSmf { bytes, ppq, losses })
}

fn tempo_loss(bpm: Bpm, encoded_microseconds: u32) -> MidiLoss {
    MidiLoss::Tempo {
        source_bpm: bpm.rational(),
        encoded_microseconds,
        bpm_error: 60_000_000.0 / f64::from(encoded_microseconds)
            - (bpm.rational().numerator() as f64 / bpm.rational().denominator() as f64),
    }
}

fn choose_ppq(song: &MidiSong) -> Result<u16, MidiError> {
    let mut lcm = 1u64;
    let mut add = |r: Rational| -> Result<(), MidiError> {
        let d = r.denominator();
        let g = gcd(lcm, d);
        lcm = lcm
            .checked_div(g)
            .and_then(|v| v.checked_mul(d))
            .ok_or(MidiError::InvalidSequence)?;
        if lcm > 32767 {
            return Err(MidiError::InvalidSequence);
        }
        Ok(())
    };
    for track in &song.tracks {
        for note in &track.notes {
            add(note.event.start().rational())?;
            add(note
                .event
                .start()
                .rational()
                .checked_add(note.event.gate_duration().rational())
                .map_err(|_| MidiError::InvalidSequence)?)?;
        }
    }
    for c in song.tempo.changes() {
        add(c.at.rational())?;
    }
    Ok(lcm as u16)
}
fn gcd(mut a: u64, mut b: u64) -> u64 {
    while b != 0 {
        let r = a % b;
        a = b;
        b = r;
    }
    a
}
fn beat_tick(
    r: Rational,
    ppq: u16,
    quantize: bool,
    losses: &mut Vec<MidiLoss>,
    track: usize,
) -> Result<(u64, Rational), MidiError> {
    if r.numerator() < 0 {
        return Err(MidiError::InvalidSequence);
    }
    let num = i128::from(r.numerator())
        .checked_mul(i128::from(ppq))
        .ok_or(MidiError::TooManyEvents)?;
    let den = i128::from(r.denominator());
    let q = num / den;
    let rem = num % den;
    let tick = if rem == 0 {
        q
    } else {
        if !quantize {
            return Err(MidiError::InvalidSequence);
        }
        let up = rem * 2 > den || (rem * 2 == den && q % 2 != 0);
        let rounded = if up { q + 1 } else { q };
        let tick = u64::try_from(rounded).map_err(|_| MidiError::TooManyEvents)?;
        let encoded = Rational::new(
            i64::try_from(tick).map_err(|_| MidiError::TooManyEvents)?,
            u64::from(ppq),
        )
        .map_err(|_| MidiError::InvalidSequence)?;
        losses.push(MidiLoss::Timing {
            track,
            source_beat: r,
            encoded_beat: encoded,
        });
        return Ok((tick, encoded));
    };
    let tick = u64::try_from(tick).map_err(|_| MidiError::TooManyEvents)?;
    Ok((tick, r))
}
fn tempo_us_approx(bpm: Bpm) -> Result<u32, MidiError> {
    let n = bpm.rational().denominator() as f64 * 60_000_000.0 / bpm.rational().numerator() as f64;
    if !n.is_finite() || n < 1.0 || n > 0xff_ffff as f64 {
        return Err(MidiError::InvalidTempo);
    }
    Ok(n.round_ties_even() as u32)
}

fn tempo_us(bpm: Bpm) -> Result<u32, MidiError> {
    let numerator = i128::from(bpm.rational().denominator())
        .checked_mul(60_000_000)
        .ok_or(MidiError::InvalidTempo)?;
    let denominator = i128::from(bpm.rational().numerator());
    if denominator <= 0 || numerator % denominator != 0 {
        return Err(MidiError::InvalidTempo);
    }
    let us = u32::try_from(numerator / denominator).map_err(|_| MidiError::InvalidTempo)?;
    if us == 0 || us > 0x00ff_ffff {
        return Err(MidiError::InvalidTempo);
    }
    Ok(us)
}

#[cfg(test)]
#[allow(clippy::items_after_test_module)]
mod tests {
    use super::*;
    use midly::{
        TrackEvent, TrackEventKind,
        num::{u4, u7, u15},
    };

    fn bytes() -> Vec<u8> {
        let track = vec![
            TrackEvent {
                delta: u28::new(0),
                kind: TrackEventKind::Meta(MetaMessage::Tempo(u24::new(500_000))),
            },
            TrackEvent {
                delta: u28::new(0),
                kind: TrackEventKind::Midi {
                    channel: u4::new(0),
                    message: MidiMessage::NoteOn {
                        key: u7::new(69),
                        vel: u7::new(100),
                    },
                },
            },
            TrackEvent {
                delta: u28::new(80),
                kind: TrackEventKind::Midi {
                    channel: u4::new(0),
                    message: MidiMessage::NoteOn {
                        key: u7::new(69),
                        vel: u7::new(90),
                    },
                },
            },
            TrackEvent {
                delta: u28::new(80),
                kind: TrackEventKind::Midi {
                    channel: u4::new(0),
                    message: MidiMessage::NoteOn {
                        key: u7::new(69),
                        vel: u7::new(0),
                    },
                },
            },
            TrackEvent {
                delta: u28::new(80),
                kind: TrackEventKind::Midi {
                    channel: u4::new(0),
                    message: MidiMessage::NoteOff {
                        key: u7::new(69),
                        vel: u7::new(64),
                    },
                },
            },
            TrackEvent {
                delta: u28::new(0),
                kind: TrackEventKind::Meta(MetaMessage::EndOfTrack),
            },
        ];
        let smf = Smf {
            header: Header::new(Format::SingleTrack, Timing::Metrical(u15::new(480))),
            tracks: vec![track],
        };
        let mut out = Vec::new();
        smf.write_std(&mut out).unwrap();
        out
    }

    #[test]
    fn detailed_pitch_bend_import_keeps_raw_values_and_absolute_order() {
        let details = import_smf_with_pitch_bends(
            include_bytes!("../../../examples/midi/pitch_bend_format1_gm39.mid"),
            SampleRate::new(48_000).unwrap(),
        )
        .unwrap();
        assert_eq!(details.pitch_bends.len(), 3);
        assert_eq!(
            details
                .pitch_bends
                .iter()
                .map(|bend| (bend.track, bend.tick, bend.channel, bend.value))
                .collect::<Vec<_>>(),
            [(0, 0, 0, 10_240), (0, 240, 0, 12_288), (0, 480, 0, 8_192)]
        );
        assert!(details.pitch_bends.windows(2).all(|pair| {
            (pair[0].tick, pair[0].track, pair[0].event_index)
                < (pair[1].tick, pair[1].track, pair[1].event_index)
        }));
    }

    fn program_state_bytes() -> Vec<u8> {
        let channel = u4::new(0);
        let notes = vec![
            TrackEvent {
                delta: u28::new(0),
                kind: TrackEventKind::Midi {
                    channel,
                    message: MidiMessage::NoteOn {
                        key: u7::new(60),
                        vel: u7::new(100),
                    },
                },
            },
            TrackEvent {
                delta: u28::new(0),
                kind: TrackEventKind::Midi {
                    channel,
                    message: MidiMessage::NoteOn {
                        key: u7::new(65),
                        vel: u7::new(80),
                    },
                },
            },
            TrackEvent {
                delta: u28::new(240),
                kind: TrackEventKind::Midi {
                    channel,
                    message: MidiMessage::NoteOff {
                        key: u7::new(60),
                        vel: u7::new(0),
                    },
                },
            },
            TrackEvent {
                delta: u28::new(0),
                kind: TrackEventKind::Midi {
                    channel,
                    message: MidiMessage::NoteOn {
                        key: u7::new(62),
                        vel: u7::new(90),
                    },
                },
            },
            TrackEvent {
                delta: u28::new(240),
                kind: TrackEventKind::Midi {
                    channel,
                    message: MidiMessage::NoteOff {
                        key: u7::new(62),
                        vel: u7::new(0),
                    },
                },
            },
            TrackEvent {
                delta: u28::new(0),
                kind: TrackEventKind::Midi {
                    channel,
                    message: MidiMessage::ProgramChange {
                        program: u7::new(127),
                    },
                },
            },
            TrackEvent {
                delta: u28::new(0),
                kind: TrackEventKind::Midi {
                    channel,
                    message: MidiMessage::NoteOn {
                        key: u7::new(64),
                        vel: u7::new(90),
                    },
                },
            },
            TrackEvent {
                delta: u28::new(240),
                kind: TrackEventKind::Midi {
                    channel,
                    message: MidiMessage::NoteOff {
                        key: u7::new(64),
                        vel: u7::new(0),
                    },
                },
            },
            TrackEvent {
                delta: u28::new(0),
                kind: TrackEventKind::Midi {
                    channel,
                    message: MidiMessage::NoteOff {
                        key: u7::new(65),
                        vel: u7::new(0),
                    },
                },
            },
            TrackEvent {
                delta: u28::new(0),
                kind: TrackEventKind::Midi {
                    channel,
                    message: MidiMessage::NoteOn {
                        key: u7::new(67),
                        vel: u7::new(100),
                    },
                },
            },
            TrackEvent {
                delta: u28::new(240),
                kind: TrackEventKind::Midi {
                    channel,
                    message: MidiMessage::NoteOff {
                        key: u7::new(67),
                        vel: u7::new(0),
                    },
                },
            },
            TrackEvent {
                delta: u28::new(0),
                kind: TrackEventKind::Meta(MetaMessage::EndOfTrack),
            },
        ];
        let mut changes = vec![
            TrackEvent {
                delta: u28::new(0),
                kind: TrackEventKind::Midi {
                    channel,
                    message: MidiMessage::ProgramChange {
                        program: u7::new(127),
                    },
                },
            },
            TrackEvent {
                delta: u28::new(240),
                kind: TrackEventKind::Midi {
                    channel,
                    message: MidiMessage::ProgramChange {
                        program: u7::new(0),
                    },
                },
            },
            TrackEvent {
                delta: u28::new(0),
                kind: TrackEventKind::Midi {
                    channel,
                    message: MidiMessage::NoteOn {
                        key: u7::new(61),
                        vel: u7::new(88),
                    },
                },
            },
            TrackEvent {
                delta: u28::new(240),
                kind: TrackEventKind::Midi {
                    channel,
                    message: MidiMessage::NoteOff {
                        key: u7::new(61),
                        vel: u7::new(0),
                    },
                },
            },
            TrackEvent {
                delta: u28::new(0),
                kind: TrackEventKind::Midi {
                    channel,
                    message: MidiMessage::ProgramChange {
                        program: u7::new(127),
                    },
                },
            },
            TrackEvent {
                delta: u28::new(240),
                kind: TrackEventKind::Midi {
                    channel,
                    message: MidiMessage::ProgramChange {
                        program: u7::new(0),
                    },
                },
            },
        ];
        changes.push(TrackEvent {
            delta: u28::new(0),
            kind: TrackEventKind::Meta(MetaMessage::EndOfTrack),
        });
        // The Format 1 state test deliberately keeps each track's own order.
        let smf = Smf {
            header: Header::new(Format::Parallel, Timing::Metrical(u15::new(480))),
            tracks: vec![notes, changes],
        };
        let mut out = Vec::new();
        smf.write_std(&mut out).unwrap();
        out
    }

    #[test]
    fn detailed_import_resolves_global_format1_program_state_at_note_on_order() {
        let imported =
            import_smf_with_programs(&program_state_bytes(), SampleRate::new(48_000).unwrap())
                .unwrap();
        let notes = &imported.song.tracks[0].notes;
        let info = &imported.note_info[0];
        assert_eq!(notes.len(), 5);
        assert_eq!(
            notes
                .iter()
                .map(|note| note.note_number)
                .collect::<Vec<_>>(),
            [60, 62, 64, 65, 67]
        );
        // Track 0 sorts before track 1 at equal ticks. The same-tick program
        // event therefore affects later note-ons, but not earlier ones.
        assert_eq!(
            info.iter()
                .map(|info| info.program_number)
                .collect::<Vec<_>>(),
            [0, 127, 127, 0, 127]
        );
        assert_eq!(
            info.iter().map(|info| info.start_tick).collect::<Vec<_>>(),
            [0, 240, 480, 0, 720]
        );
        assert_eq!(
            imported
                .program_changes
                .iter()
                .map(|event| (
                    event.tick,
                    event.track,
                    event.event_index,
                    event.program_number
                ))
                .collect::<Vec<_>>(),
            [
                (0, 1, 0, 127),
                (240, 1, 1, 0),
                (480, 0, 5, 127),
                (480, 1, 4, 127),
                (720, 1, 5, 0)
            ]
        );
        // The key-65 Note starts with Program 0 and remains there while a
        // later Program Change occurs before its Note Off.
        assert_eq!(info[3].program_number, 0);
        assert_eq!(imported.song.tracks[1].notes[0].note_number, 61);
        assert_eq!(imported.note_info[1][0].program_number, 0);

        let sustain_details = import_smf_with_sustain_details(
            &program_state_bytes(),
            SampleRate::new(48_000).unwrap(),
        )
        .unwrap();
        assert_eq!(
            sustain_details.note_end_info[0]
                .iter()
                .map(|end| (end.tick, end.event_index))
                .collect::<Vec<_>>(),
            [(240, 2), (480, 4), (720, 7), (720, 8), (960, 10)]
        );
        assert_eq!(
            sustain_details.note_end_info[1]
                .iter()
                .map(|end| (end.tick, end.event_index))
                .collect::<Vec<_>>(),
            [(480, 3)]
        );
    }
    #[test]
    fn imports_ppq_velocity_zero_and_pairs_duplicates_fifo() {
        let song = import_smf(&bytes(), SampleRate::new(48_000).unwrap()).unwrap();
        assert_eq!(song.ppq, 480);
        assert_eq!(song.tracks[0].notes.len(), 2);
        assert_eq!(song.tracks[0].notes[0].event.amplitude(), 100.0 / 127.0);
        assert_eq!(
            song.tracks[0].notes[0].event.start().rational(),
            Rational::zero()
        );
        assert_eq!(
            song.tracks[0].notes[1].event.start().rational(),
            Rational::new(1, 6).unwrap()
        );
        assert_eq!(
            song.tempo.base_bpm().rational(),
            Rational::new(120, 1).unwrap()
        );
    }
    #[test]
    fn export_import_export_is_deterministic_and_semantic() {
        let imported = import_smf(&bytes(), SampleRate::new(48_000).unwrap()).unwrap();
        let a = export_smf(&imported).unwrap();
        let b = export_smf(&imported).unwrap();
        assert_eq!(a, b);
        let again = import_smf(&a, SampleRate::new(48_000).unwrap()).unwrap();
        assert_eq!(again.tracks[1].notes.len(), 2);
        assert_eq!(
            again.tracks[1].notes[0].event.start(),
            imported.tracks[0].notes[0].event.start()
        );
        assert_eq!(
            again.tracks[1].notes[1].event.pitch(),
            imported.tracks[0].notes[1].event.pitch()
        );
    }
    #[test]
    fn malformed_and_unmatched_events_fail_explicitly() {
        assert_eq!(
            import_smf(b"broken", SampleRate::new(48_000).unwrap()),
            Err(MidiError::Parse)
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn close_note(
    queues: &mut NoteQueues,
    notes: &mut Vec<MidiNote>,
    note_origins: Option<&mut Vec<(u64, usize)>>,
    note_end_info: Option<&mut Vec<MidiNoteEndInfo>>,
    track: usize,
    tick: u64,
    event_index: usize,
    ppq: u16,
    channel: u8,
    key: u8,
    off_velocity: u8,
    pitch_map: ImportOptions,
) -> Result<(), MidiError> {
    let queue = &mut queues[channel as usize][key as usize];
    let Some((start, velocity, start_event_index)) = queue.pop_front() else {
        return Err(MidiError::UnmatchedNoteOff {
            track,
            channel,
            key,
        });
    };
    if tick <= start {
        return Err(MidiError::InvalidSequence);
    }
    let position = BeatPosition::new(
        Rational::new(
            i64::try_from(start).map_err(|_| MidiError::TooManyEvents)?,
            u64::from(ppq),
        )
        .map_err(|_| MidiError::InvalidSequence)?,
    );
    let duration = BeatDuration::new(
        Rational::new(
            i64::try_from(tick - start).map_err(|_| MidiError::TooManyEvents)?,
            u64::from(ppq),
        )
        .map_err(|_| MidiError::InvalidSequence)?,
    )
    .map_err(|_| MidiError::InvalidSequence)?;
    let pitch = Pitch::Hertz(
        pitch_map.reference_hz
            * 2.0f64.powf((f64::from(key) - f64::from(pitch_map.reference_note)) / 12.0),
    );
    let event = NoteEvent::new(
        position,
        duration,
        duration,
        pitch,
        f64::from(velocity) / 127.0,
    )
    .map_err(|_| MidiError::InvalidSequence)?;
    notes.push(MidiNote {
        event,
        track,
        channel,
        note_number: key,
        velocity,
        note_off_velocity: off_velocity,
    });
    if let Some(note_origins) = note_origins {
        note_origins.push((start, start_event_index));
    }
    if let Some(note_end_info) = note_end_info {
        note_end_info.push(MidiNoteEndInfo { tick, event_index });
    }
    Ok(())
}

// Keep constructors imported in the public surface for callers building a song.
pub fn sequence(events: Vec<NoteEvent>) -> NoteSequence {
    NoteSequence::new(events)
}
