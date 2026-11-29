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
    let mut tracks = Vec::with_capacity(smf.tracks.len());
    let mut diagnostics = Vec::new();
    let mut event_count = 0usize;
    for (track_index, track) in smf.tracks.iter().enumerate() {
        let mut tick = 0u64;
        let mut name = None;
        let mut queues: Vec<Vec<VecDeque<(u64, u8)>>> = (0..16)
            .map(|_| (0..128).map(|_| VecDeque::new()).collect())
            .collect();
        let mut notes = Vec::new();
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
                TrackEventKind::Midi {
                    channel,
                    message: MidiMessage::NoteOn { key, vel },
                } if vel.as_int() != 0 => {
                    queues[channel.as_int() as usize][key.as_int() as usize]
                        .push_back((tick, vel.as_int()));
                }
                TrackEventKind::Midi {
                    channel,
                    message: MidiMessage::NoteOn { key, .. },
                } => {
                    close_note(
                        &mut queues,
                        &mut notes,
                        track_index,
                        tick,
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
                        track_index,
                        tick,
                        ppq,
                        channel.as_int(),
                        key.as_int(),
                        vel.as_int(),
                        pitch_map,
                    )?;
                }
                TrackEventKind::Midi { channel, message } => {
                    let kind = match message {
                        MidiMessage::ProgramChange { .. } => MidiDiagnosticKind::ProgramChange,
                        MidiMessage::PitchBend { .. } => MidiDiagnosticKind::PitchBend,
                        MidiMessage::Controller { .. } => MidiDiagnosticKind::ControlChange,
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
    Ok(MidiSong {
        ppq,
        tracks,
        tempo,
        diagnostics,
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
    let ppq = options.ppq.unwrap_or(choose_ppq(song)?);
    if ppq == 0 || ppq > 32767 {
        return Err(MidiError::InvalidSequence);
    }
    let mut losses = Vec::new();
    let mut tracks = Vec::new();
    let base_us = tempo_us(song.tempo.base_bpm())?;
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
            losses.push(MidiLoss::Tempo {
                source_bpm: change.bpm.rational(),
                encoded_microseconds: us,
                bpm_error: 60_000_000.0 / f64::from(us)
                    - (change.bpm.rational().numerator() as f64
                        / change.bpm.rational().denominator() as f64),
            });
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
    queues: &mut [Vec<VecDeque<(u64, u8)>>],
    notes: &mut Vec<MidiNote>,
    track: usize,
    tick: u64,
    ppq: u16,
    channel: u8,
    key: u8,
    off_velocity: u8,
    pitch_map: ImportOptions,
) -> Result<(), MidiError> {
    let queue = &mut queues[channel as usize][key as usize];
    let Some((start, velocity)) = queue.pop_front() else {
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
    Ok(())
}

// Keep constructors imported in the public surface for callers building a song.
pub fn sequence(events: Vec<NoteEvent>) -> NoteSequence {
    NoteSequence::new(events)
}
