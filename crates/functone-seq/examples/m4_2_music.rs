use functone_core::{
    FrameCount, FramePosition, PcmFormat, PositionedAudio, Sample, SampleRate, encode_wav,
};
use functone_dsp::{
    AdditiveSpec, AudioGraph, AudioOp, ControlPoint, ControlSignal, ControlledSineSpec, Envelope,
    FmSpec, Interpolation, PmSpec, SinePartial, mix,
};
use functone_seq::{
    BeatDuration, BeatPosition, Bpm, NoteEvent, NoteSequence, Pitch, Rational, RenderedSequence,
    RenderedVoice, TempoChange, TempoMap, Tuning,
};
use std::{env, fs, path::PathBuf};

fn r(numerator: i64, denominator: u64) -> Rational {
    Rational::new(numerator, denominator).expect("valid rational")
}

fn beat(numerator: i64, denominator: u64) -> BeatPosition {
    BeatPosition::new(r(numerator, denominator))
}

fn duration(numerator: i64, denominator: u64) -> BeatDuration {
    BeatDuration::new(r(numerator, denominator)).expect("positive duration")
}

fn note(start: (i64, u64), length: (i64, u64), gate: (i64, u64), pitch: Pitch) -> NoteEvent {
    NoteEvent::new(
        beat(start.0, start.1),
        duration(length.0, length.1),
        duration(gate.0, gate.1),
        pitch,
        0.14,
    )
    .expect("valid note")
}

#[derive(Clone, Copy)]
enum VoiceStyle {
    Sine,
    Additive,
    Fm,
    Pm,
}

fn render_voice(
    plan: functone_seq::ScheduledNote,
    style: VoiceStyle,
    rate: SampleRate,
) -> Result<RenderedVoice, functone_dsp::GraphError> {
    let release = u64::from(rate.get()) / 5;
    let frames = plan
        .gate_duration_frames()
        .get()
        .checked_add(release)
        .ok_or(functone_dsp::GraphError::RenderFailure)?;
    let attack = (u64::from(rate.get()) / 200).max(1);
    let decay = (u64::from(rate.get()) / 80).max(attack + 1);
    let gate = plan.gate_duration_frames().get();
    if gate <= decay {
        return Err(functone_dsp::GraphError::RenderFailure);
    }
    let amplitude = ControlSignal::curve(
        Envelope::new(vec![
            ControlPoint {
                position: FramePosition::new(0),
                value: 0.0,
                interpolation: Interpolation::Linear,
            },
            ControlPoint {
                position: FramePosition::new(attack as i64),
                value: plan.amplitude,
                interpolation: Interpolation::Linear,
            },
            ControlPoint {
                position: FramePosition::new(decay as i64),
                value: plan.amplitude * 0.72,
                interpolation: Interpolation::Step,
            },
            ControlPoint {
                position: FramePosition::new(gate as i64),
                value: plan.amplitude * 0.72,
                interpolation: Interpolation::Linear,
            },
            ControlPoint {
                position: FramePosition::new(frames as i64),
                value: 0.0,
                interpolation: Interpolation::Step,
            },
        ])
        .map_err(|_| functone_dsp::GraphError::RenderFailure)?,
    );
    let amplitude_id = 1;
    let mut graph = AudioGraph::default();
    graph
        .add_node(amplitude_id, AudioOp::ControlSource(amplitude), 0, 1)
        .map_err(|_| functone_dsp::GraphError::RenderFailure)?;
    let output_id = 10;
    match style {
        VoiceStyle::Sine => {
            graph
                .add_node(
                    2,
                    AudioOp::ControlSource(
                        ControlSignal::constant(plan.frequency_hz)
                            .map_err(|_| functone_dsp::GraphError::RenderFailure)?,
                    ),
                    0,
                    1,
                )
                .map_err(|_| functone_dsp::GraphError::RenderFailure)?;
            graph
                .add_node(
                    output_id,
                    AudioOp::ControlledSine(ControlledSineSpec {
                        frames: FrameCount::new(frames),
                        sample_rate: rate,
                        phase_cycles: 0.0,
                    }),
                    2,
                    1,
                )
                .map_err(|_| functone_dsp::GraphError::RenderFailure)?;
            graph
                .connect(2, 0, output_id, 0)
                .map_err(|_| functone_dsp::GraphError::RenderFailure)?;
            graph
                .connect(amplitude_id, 0, output_id, 1)
                .map_err(|_| functone_dsp::GraphError::RenderFailure)?;
        }
        VoiceStyle::Additive => {
            graph
                .add_node(
                    output_id,
                    AudioOp::Additive(AdditiveSpec {
                        partials: vec![
                            SinePartial {
                                frequency_hz: plan.frequency_hz,
                                amplitude: Sample::from_f64(0.7).expect("valid partial level"),
                                phase_cycles: 0.0,
                            },
                            SinePartial {
                                frequency_hz: plan.frequency_hz * 2.0,
                                amplitude: Sample::from_f64(0.2).expect("valid partial level"),
                                phase_cycles: 0.0,
                            },
                        ],
                        frames: FrameCount::new(frames),
                        sample_rate: rate,
                    }),
                    1,
                    1,
                )
                .map_err(|_| functone_dsp::GraphError::RenderFailure)?;
            graph
                .connect(amplitude_id, 0, output_id, 0)
                .map_err(|_| functone_dsp::GraphError::RenderFailure)?;
        }
        VoiceStyle::Fm | VoiceStyle::Pm => {
            graph
                .add_node(
                    2,
                    AudioOp::ControlSource(
                        ControlSignal::samples(
                            FramePosition::new(0),
                            (0..usize::try_from(frames)
                                .map_err(|_| functone_dsp::GraphError::RenderFailure)?)
                                .map(|index| {
                                    (core::f64::consts::TAU * 4.0 * index as f64
                                        / f64::from(rate.get()))
                                    .sin()
                                })
                                .collect(),
                        )
                        .map_err(|_| functone_dsp::GraphError::RenderFailure)?,
                    ),
                    0,
                    1,
                )
                .map_err(|_| functone_dsp::GraphError::RenderFailure)?;
            let op = match style {
                VoiceStyle::Fm => AudioOp::Fm(FmSpec {
                    carrier_hz: plan.frequency_hz,
                    deviation_hz: 18.0,
                    amplitude: Sample::ONE,
                    frames: FrameCount::new(frames),
                    sample_rate: rate,
                    phase_cycles: 0.0,
                }),
                VoiceStyle::Pm => AudioOp::Pm(PmSpec {
                    carrier_hz: plan.frequency_hz,
                    depth_cycles: 0.12,
                    amplitude: Sample::ONE,
                    frames: FrameCount::new(frames),
                    sample_rate: rate,
                    phase_cycles: 0.0,
                }),
                _ => unreachable!(),
            };
            graph
                .add_node(output_id, op, 2, 1)
                .map_err(|_| functone_dsp::GraphError::RenderFailure)?;
            graph
                .connect(2, 0, output_id, 0)
                .map_err(|_| functone_dsp::GraphError::RenderFailure)?;
            graph
                .connect(amplitude_id, 0, output_id, 1)
                .map_err(|_| functone_dsp::GraphError::RenderFailure)?;
        }
    }
    let reproducibility = graph
        .effective_reproducibility((output_id, 0))
        .map_err(|_| functone_dsp::GraphError::RenderFailure)?;
    let audio = graph
        .render((output_id, 0))
        .map_err(|_| functone_dsp::GraphError::RenderFailure)?;
    let audio = PositionedAudio::new(FramePosition::new(0), audio.buffer().clone())
        .ok_or(functone_dsp::GraphError::RenderFailure)?;
    Ok(RenderedVoice {
        audio,
        reproducibility,
    })
}

fn render_sequence(
    sequence: &NoteSequence,
    tempo: &TempoMap,
    tuning: &Tuning,
    style: VoiceStyle,
    rate: SampleRate,
) -> RenderedSequence {
    sequence
        .render_with(tempo, tuning, 1, |plan| render_voice(plan, style, rate))
        .expect("render note sequence")
}

fn main() {
    let output = env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("m4_2_music.wav"));
    let rate = SampleRate::new(48_000).expect("valid sample rate");
    let tempo = TempoMap::new(
        rate,
        Bpm::new(r(120, 1)).expect("positive BPM"),
        vec![
            TempoChange {
                at: beat(8, 1),
                bpm: Bpm::new(r(96, 1)).expect("positive BPM"),
            },
            TempoChange {
                at: beat(12, 1),
                bpm: Bpm::new(r(112, 1)).expect("positive BPM"),
            },
        ],
    )
    .expect("valid tempo map");
    let twelve_tet = Tuning::equal_divisions(440.0, 0, 2.0, 12).expect("12-TET");
    let just =
        Tuning::new(440.0, 0, vec![1.0, 5.0 / 4.0, 3.0 / 2.0], 2.0).expect("just-ratio triad");
    let tritave = Tuning::equal_divisions(220.0, 0, 3.0, 13).expect("13 equal steps in a tritave");

    // A scale arpeggio, then a polyphonic chord.
    let mut twelve_events = vec![
        note((0, 1), (1, 2), (3, 8), Pitch::ScaleDegree(0)),
        note((1, 2), (1, 2), (3, 8), Pitch::ScaleDegree(2)),
        note((1, 1), (1, 2), (3, 8), Pitch::ScaleDegree(4)),
        note((3, 2), (1, 2), (3, 8), Pitch::ScaleDegree(7)),
        note((2, 1), (2, 1), (3, 2), Pitch::ScaleDegree(0)),
        note((2, 1), (2, 1), (3, 2), Pitch::ScaleDegree(4)),
        note((2, 1), (2, 1), (3, 2), Pitch::ScaleDegree(7)),
    ];

    // Triplets and septuplets use exact rational subdivisions, not a PPQ grid.
    for (index, degree) in [0, 2, 4, 7, 9, 11].into_iter().enumerate() {
        twelve_events.push(note(
            (12 + index as i64, 3),
            (1, 3),
            (1, 4),
            Pitch::ScaleDegree(degree),
        ));
    }
    for (index, degree) in [0, 2, 4, 5, 7, 9, 11].into_iter().enumerate() {
        twelve_events.push(note(
            (42 + index as i64, 7),
            (1, 7),
            (1, 10),
            Pitch::ScaleDegree(degree),
        ));
    }
    // 12-TET chord after the first tempo change.
    for degree in [0, 4, 7] {
        twelve_events.push(note((9, 1), (1, 1), (3, 4), Pitch::ScaleDegree(degree)));
    }
    // A fixed frequency bypasses any tuning lookup.
    twelve_events.push(note((15, 1), (1, 1), (3, 4), Pitch::Hertz(523.25)));
    let twelve = render_sequence(
        &NoteSequence::new(twelve_events),
        &tempo,
        &twelve_tet,
        VoiceStyle::Sine,
        rate,
    );

    let just_events = [0, 1, 2]
        .into_iter()
        .map(|degree| note((10, 1), (2, 1), (3, 2), Pitch::ScaleDegree(degree)))
        .collect();
    let just_audio = render_sequence(
        &NoteSequence::new(just_events),
        &tempo,
        &just,
        VoiceStyle::Additive,
        rate,
    );

    let tritave_events = [0, 4, 8, 12]
        .into_iter()
        .map(|degree| note((13, 1), (1, 1), (3, 4), Pitch::ScaleDegree(degree)))
        .collect();
    let tritave_audio = render_sequence(
        &NoteSequence::new(tritave_events),
        &tempo,
        &tritave,
        VoiceStyle::Pm,
        rate,
    );

    // One short FM phrase demonstrates another M4.1 voice in the same timeline.
    let fm_events = [0, 2, 4]
        .into_iter()
        .map(|degree| note((14, 1), (1, 2), (3, 8), Pitch::ScaleDegree(degree)))
        .collect();
    let fm_audio = render_sequence(
        &NoteSequence::new(fm_events),
        &tempo,
        &twelve_tet,
        VoiceStyle::Fm,
        rate,
    );

    let voices = [twelve, just_audio, tritave_audio, fm_audio];
    let sequence_reproducibility = voices
        .iter()
        .map(|voice| voice.reproducibility)
        .max()
        .expect("at least one rendered sequence");
    let voice_audio: Vec<_> = voices.iter().map(|voice| voice.audio.clone()).collect();
    let columns = voice_audio.len();
    let mut matrix = vec![vec![Sample::SILENCE; columns]];
    matrix[0].fill(Sample::ONE);
    let output_audio = mix(&voice_audio, &matrix).expect("mix tuning and voice examples");
    let wav = encode_wav(output_audio.buffer(), rate, PcmFormat::Pcm24).expect("encode PCM24");
    fs::write(&output, wav).expect("write output WAV");
    eprintln!(
        "Wrote M4.2 sequencing example ({sequence_reproducibility:?}) to {}",
        output.display()
    );
}
