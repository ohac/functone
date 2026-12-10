//! The E3a/E3b fixed-tempo, single-Sine-Voice Project rendering path.

use functone_core::{
    FrameCount, FramePosition, PcmFormat, PositionedAudio, Sample, SampleRate, encode_wav,
};
use functone_dsp::{
    AudioGraph, AudioOp, ControlPoint, ControlSignal, Envelope, Interpolation, Reproducibility,
    SineSpec, control_gain, mix,
};
use functone_project::{
    JsonLimits,
    model::Pitch as ProjectPitch,
    reader::{EarlySequenceEnvelope, read_early_sequence_project},
};
use functone_seq::{
    BeatDuration, BeatPosition, Bpm, NoteEvent, NoteSequence, Pitch, Rational, RenderedVoice,
    TempoMap, Tuning,
};

/// CLI render-size cap, shared with the earlier Graph path's mono output cap.
const MAX_SEQUENCE_FRAMES: u64 = 8_000_000;
/// Bound temporary per-Voice buffers retained by `NoteSequence::render_with`.
const MAX_SEQUENCE_VOICE_FRAMES: u64 = 16_000_000;
/// Bound simultaneous Sine voices while retaining useful chord support.
const MAX_SEQUENCE_POLYPHONY: usize = 64;

pub(crate) fn render_project(
    input: &[u8],
    graph_name: &str,
    output_name: &str,
) -> Result<Vec<u8>, String> {
    let project = read_early_sequence_project(input, JsonLimits::default())
        .map_err(|error| format!("cannot read Sequence Project: {error}"))?;
    if project.graph_id.as_str() != graph_name {
        return Err(format!(
            "selected Graph `{graph_name}` is unsupported; this Project renders Graph `{}`",
            project.graph_id
        ));
    }
    if project.output_id.as_str() != output_name {
        return Err(format!(
            "selected Output `{output_name}` is unsupported; this Project renders Output `{}`",
            project.output_id
        ));
    }
    if project.voice_output_id.as_str() != "audio" {
        return Err("the early Sine Voice requires its `audio` Output".into());
    }

    let rate = SampleRate::new(project.settings.sample_rate)
        .ok_or_else(|| "settings.sample_rate must be positive".to_owned())?;
    let tuning = lower_tuning(&project.tuning)?;
    let tempo = TempoMap::new(
        rate,
        Bpm::new(project.tempo_map.base_bpm)
            .map_err(|error| format!("invalid Tempo Map: {error:?}"))?,
        Vec::new(),
    )
    .map_err(|error| format!("invalid Tempo Map: {error:?}"))?;
    let sequence = lower_sequence(&project.sequence.notes, project.amplitude_scale.get())?;
    let logical_frames = tempo
        .frames_between(
            BeatPosition::zero(),
            BeatPosition::new(project.sequence.length),
        )
        .map_err(|error| format!("Sequence length conversion failed: {error:?}"))?
        .get();
    if logical_frames > MAX_SEQUENCE_FRAMES {
        return Err(format!(
            "Sequence exceeds the E3a limit of {MAX_SEQUENCE_FRAMES} output frames"
        ));
    }

    let plans = sequence
        .plan(&tempo, &tuning)
        .map_err(|error| format!("Sequence planning failed: {error:?}"))?;
    preflight(&plans, project.envelope)?;
    let rendered = sequence
        .render_with(&tempo, &tuning, 1, |plan| {
            let amplitude = Sample::from_f64(plan.amplitude)
                .ok_or_else(|| "Note amplitude is outside the Q4.28 range".to_owned())?;
            if !plan.frequency_hz.is_finite()
                || plan.frequency_hz <= 0.0
                || plan.frequency_hz >= f64::from(rate.get()) / 2.0
            {
                return Err(format!(
                    "resolved Note frequency {} Hz is outside the supported range",
                    plan.frequency_hz
                ));
            }
            let gate_frames = plan.gate_duration_frames().get();
            if gate_frames == 0 {
                return Err("Note Gate rounds to zero sample frames at this tempo".to_owned());
            }
            let voice_frames = match project.envelope {
                Some(envelope) => gate_frames
                    .checked_add(envelope.release_frames)
                    .and_then(|frames| frames.checked_add(1))
                    .ok_or_else(|| "Sine Voice envelope frame count overflow".to_owned())?,
                None => gate_frames,
            };
            let frames = FrameCount::new(voice_frames);
            let mut voice = AudioGraph::default();
            voice
                .add_node(
                    0,
                    AudioOp::Sine(SineSpec {
                        frequency_hz: plan.frequency_hz,
                        amplitude,
                        frames,
                        sample_rate: rate,
                        phase_cycles: 0.0,
                    }),
                    0,
                    1,
                )
                .map_err(|error| format!("could not construct Sine Voice: {error:?}"))?;
            let audio = voice
                .render((0, 0))
                .map_err(|error| format!("Sine Voice render failed: {error:?}"))?;
            let audio_start = audio.start();
            let audio = if let Some(envelope) = project.envelope {
                let gate_end = i64::try_from(gate_frames)
                    .map_err(|_| "Sine Voice Gate exceeds the frame coordinate range".to_owned())?;
                let attack_end = i64::try_from(envelope.attack_frames)
                    .map_err(|_| "Envelope Attack exceeds the frame coordinate range".to_owned())?;
                let release_end = gate_end
                    .checked_add(i64::try_from(envelope.release_frames).map_err(|_| {
                        "Envelope Release exceeds the frame coordinate range".to_owned()
                    })?)
                    .ok_or_else(|| "Envelope Release frame position overflow".to_owned())?;
                let mut points = vec![ControlPoint {
                    position: FramePosition::new(0),
                    value: 0.0,
                    interpolation: Interpolation::Linear,
                }];
                points.push(ControlPoint {
                    position: FramePosition::new(attack_end),
                    value: 1.0,
                    interpolation: Interpolation::Linear,
                });
                if attack_end < gate_end {
                    points.push(ControlPoint {
                        position: FramePosition::new(gate_end),
                        value: 1.0,
                        interpolation: Interpolation::Linear,
                    });
                }
                points.push(ControlPoint {
                    position: FramePosition::new(release_end),
                    value: 0.0,
                    interpolation: Interpolation::Linear,
                });
                let curve = Envelope::new(points)
                    .map_err(|error| format!("could not construct Note Envelope: {error:?}"))?;
                let control = ControlSignal::curve(curve);
                control_gain(audio.buffer(), audio.start(), &control)
                    .map_err(|error| format!("Note Envelope application failed: {error:?}"))?
            } else {
                audio.buffer().clone()
            };
            Ok::<_, String>(RenderedVoice {
                audio: PositionedAudio::new(audio_start, audio)
                    .ok_or_else(|| "Sine Voice exceeds the frame coordinate range".to_owned())?,
                reproducibility: Reproducibility::Pure,
            })
        })
        .map_err(|error| format!("Sequence render failed: {error:?}"))?;

    let logical_frames = usize::try_from(logical_frames)
        .map_err(|_| "Sequence length exceeds the supported host range".to_owned())?;
    let logical_silence = PositionedAudio::new(
        FramePosition::new(0),
        functone_core::AudioBuffer::silence(1, logical_frames)
            .map_err(|error| format!("could not allocate Sequence extent: {error:?}"))?,
    )
    .ok_or_else(|| "Sequence extent exceeds the frame coordinate range".to_owned())?;
    let padded = mix(
        &[rendered.audio, logical_silence],
        &[vec![Sample::ONE, Sample::ONE]],
    )
    .map_err(|error| format!("Sequence extent mix failed: {error:?}"))?;
    if padded.start() != FramePosition::new(0) {
        return Err("early Sequence output must begin at frame zero".into());
    }
    if padded.buffer().frame_count() as u64 > MAX_SEQUENCE_FRAMES {
        return Err(format!(
            "rendered Sequence exceeds the E3a limit of {MAX_SEQUENCE_FRAMES} output frames"
        ));
    }
    encode_wav(padded.buffer(), rate, PcmFormat::Pcm24)
        .map_err(|error| format!("WAV encoding failed: {error:?}"))
}

fn lower_tuning(definition: &functone_project::model::TuningDefinition) -> Result<Tuning, String> {
    let divisions = match definition.scale {
        functone_project::model::TuningScale::EqualDivisions { divisions: 12 } => 12,
        _ => return Err("only twelve-division equal temperament is supported".into()),
    };
    if definition.period_ratio
        != functone_project::model::Ratio::Rational(
            Rational::new(2, 1).map_err(|error| format!("invalid octave Ratio: {error}"))?,
        )
    {
        return Err("the early Sine Voice requires an octave Tuning period".into());
    }
    Tuning::equal_divisions(
        definition.reference_hz.get(),
        definition.reference_degree,
        2.0,
        divisions,
    )
    .map_err(|error| format!("Tuning conversion failed: {error:?}"))
}

fn lower_sequence(
    authored: &[functone_project::model::NoteEvent],
    amplitude_scale: f64,
) -> Result<NoteSequence, String> {
    if !amplitude_scale.is_finite() {
        return Err("Sequence Renderer amplitude_scale must be finite".into());
    }
    let events = authored
        .iter()
        .map(|note| {
            let pitch = match note.pitch {
                ProjectPitch::Degree(degree) => Pitch::ScaleDegree(degree),
                ProjectPitch::Hertz(hertz) => Pitch::Hertz(hertz.get()),
            };
            let amplitude = note.amplitude.get() * amplitude_scale;
            if !amplitude.is_finite() {
                return Err(format!(
                    "Note `{}` amplitude overflows after Renderer scaling",
                    note.id
                ));
            }
            NoteEvent::new(
                BeatPosition::new(note.start),
                BeatDuration::new(note.duration).map_err(|error| {
                    format!("Note `{}` duration is invalid: {error:?}", note.id)
                })?,
                BeatDuration::new(note.gate)
                    .map_err(|error| format!("Note `{}` gate is invalid: {error:?}", note.id))?,
                pitch,
                amplitude,
            )
            .map_err(|error| format!("Note `{}` is invalid: {error:?}", note.id))
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(NoteSequence::new(events))
}

fn preflight(
    plans: &[functone_seq::ScheduledNote],
    envelope: Option<EarlySequenceEnvelope>,
) -> Result<(), String> {
    if plans.is_empty() {
        return Err("Sequence has no renderable Notes".into());
    }
    let mut total_voice_frames = 0_u64;
    let mut edges = Vec::with_capacity(plans.len().saturating_mul(2));
    for plan in plans {
        let gate_frames = plan.gate_duration_frames().get();
        let frames = match envelope {
            Some(envelope) => {
                if envelope.attack_frames > gate_frames {
                    return Err("Envelope Attack must not exceed a Note Gate".into());
                }
                gate_frames
                    .checked_add(envelope.release_frames)
                    .and_then(|frames| frames.checked_add(1))
                    .ok_or_else(|| "total Voice frame count overflow".to_owned())?
            }
            None => gate_frames,
        };
        if frames == 0 || frames > MAX_SEQUENCE_FRAMES {
            return Err("a Note Voice has an unsupported rendered frame count".into());
        }
        let gate_end = u64::try_from(plan.gate_end_frame.get())
            .map_err(|_| "a Note has a negative Gate end frame".to_owned())?;
        let voice_end = gate_end
            .checked_add(envelope.map_or(0, |value| value.release_frames))
            .and_then(|end| end.checked_add(u64::from(envelope.is_some())))
            .ok_or_else(|| "Sequence Voice end frame overflow".to_owned())?;
        if voice_end > MAX_SEQUENCE_FRAMES {
            return Err(format!(
                "a Note Voice ends beyond the E3a limit of {MAX_SEQUENCE_FRAMES} output frames"
            ));
        }
        total_voice_frames = total_voice_frames
            .checked_add(frames)
            .ok_or_else(|| "total Sequence voice frames overflow".to_owned())?;
        if total_voice_frames > MAX_SEQUENCE_VOICE_FRAMES {
            return Err(format!(
                "Sequence exceeds the E3a limit of {MAX_SEQUENCE_VOICE_FRAMES} cumulative Voice frames"
            ));
        }
        edges.push((plan.start_frame.get(), 1_i8));
        let voice_end = plan
            .gate_end_frame
            .get()
            .checked_add(
                i64::try_from(envelope.map_or(0, |value| value.release_frames)).map_err(|_| {
                    "Envelope Release exceeds the frame coordinate range".to_owned()
                })?,
            )
            .and_then(|end| end.checked_add(i64::from(envelope.is_some())))
            .ok_or_else(|| "Sequence Voice end frame overflow".to_owned())?;
        edges.push((voice_end, -1_i8));
    }
    edges.sort_unstable();
    let mut active = 0_usize;
    let mut peak = 0_usize;
    for (_, change) in edges {
        if change < 0 {
            active = active
                .checked_sub(1)
                .ok_or_else(|| "Sequence Gate intervals are inconsistent".to_owned())?;
        } else {
            active = active
                .checked_add(1)
                .ok_or_else(|| "Sequence polyphony count overflow".to_owned())?;
            peak = peak.max(active);
            if peak > MAX_SEQUENCE_POLYPHONY {
                return Err(format!(
                    "Sequence exceeds the E3a limit of {MAX_SEQUENCE_POLYPHONY} simultaneous Notes"
                ));
            }
        }
    }
    Ok(())
}
