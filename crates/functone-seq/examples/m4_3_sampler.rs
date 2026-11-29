use functone_core::{
    AudioBuffer, FrameCount, FramePosition, PcmFormat, Sample, SampleRate, decode_wav, encode_wav,
};
use functone_dsp::{
    ControlPoint, ControlSignal, Envelope, Interpolation, Reproducibility, SamplerInterpolation,
    SamplerLoop, SamplerRange, SamplerSpec, SineSpec, sampler, sine,
};
use functone_seq::{
    BeatDuration, BeatPosition, Bpm, NoteEvent, NoteSequence, Pitch, Rational, RenderedVoice,
    TempoMap, Tuning,
};
use std::{env, fs, path::PathBuf};

const OUTPUT_RATE: u32 = 48_000;
const REFERENCE_HZ: f64 = 220.0;

fn sample_rate(value: u32) -> SampleRate {
    SampleRate::new(value).expect("positive sample rate")
}

fn beat(numerator: i64, denominator: u64) -> BeatPosition {
    BeatPosition::new(Rational::new(numerator, denominator).expect("valid beat"))
}

fn duration(numerator: i64, denominator: u64) -> BeatDuration {
    BeatDuration::new(Rational::new(numerator, denominator).expect("valid duration"))
        .expect("positive duration")
}

fn output_frames_for(source: &AudioBuffer, source_rate: SampleRate, speed: f64) -> u64 {
    let seconds = source.frame_count() as f64 / source_rate.get() as f64 / speed.abs();
    (seconds * OUTPUT_RATE as f64).ceil() as u64
}

fn sampler_spec(
    source_rate: SampleRate,
    source_range: SamplerRange,
    initial_position: f64,
    frames: u64,
    interpolation: SamplerInterpolation,
    loop_mode: SamplerLoop,
) -> SamplerSpec {
    SamplerSpec {
        source_range,
        initial_position,
        output_start: FramePosition::new(0),
        output_frames: FrameCount::new(frames),
        source_rate,
        output_rate: sample_rate(OUTPUT_RATE),
        interpolation,
        loop_mode,
    }
}

fn render(
    source: &AudioBuffer,
    rate: &ControlSignal,
    amplitude: &ControlSignal,
    spec: SamplerSpec,
) -> functone_core::PositionedAudio {
    sampler(source, rate, amplitude, spec).expect("sampler render succeeds")
}

fn save(path: &std::path::Path, audio: &functone_core::PositionedAudio) {
    let wav = encode_wav(audio.buffer(), sample_rate(OUTPUT_RATE), PcmFormat::Pcm24)
        .expect("encode PCM24 WAV");
    fs::write(path, wav).expect("write example WAV");
}

fn load_source(path: Option<PathBuf>) -> (AudioBuffer, SampleRate) {
    if let Some(path) = path {
        let bytes = fs::read(path).expect("read source WAV");
        let (audio, rate, _) = decode_wav(&bytes).expect("decode PCM16/PCM24 source WAV");
        assert!(audio.frame_count() > 0, "source WAV must contain frames");
        return (audio, rate);
    }
    let rate = sample_rate(OUTPUT_RATE);
    let audio = sine(SineSpec {
        frequency_hz: REFERENCE_HZ,
        amplitude: Sample::from_f64(0.8).expect("finite amplitude"),
        frames: FrameCount::new(u64::from(OUTPUT_RATE) / 2),
        sample_rate: rate,
        phase_cycles: 0.0,
    })
    .expect("generate built-in sample source");
    (audio, rate)
}

fn sequenced_sample(
    source: &AudioBuffer,
    source_rate: SampleRate,
) -> functone_core::PositionedAudio {
    let output_rate = sample_rate(OUTPUT_RATE);
    let tempo = TempoMap::new(
        output_rate,
        Bpm::new(Rational::new(120, 1).expect("valid BPM ratio")).expect("positive BPM"),
        vec![],
    )
    .expect("valid tempo map");
    let tuning = Tuning::equal_divisions(REFERENCE_HZ, 0, 2.0, 12).expect("12-tone tuning");
    let events = [0, 2, 4, 7].map(|degree| {
        NoteEvent::new(
            beat(i64::from(degree / 2), 1),
            duration(1, 1),
            duration(3, 4),
            Pitch::ScaleDegree(i64::from(degree)),
            0.8,
        )
        .expect("valid sampler note")
    });
    let sequence = NoteSequence::new(events.into());
    let source_range = SamplerRange::new(0, source.frame_count() as u64).expect("valid range");
    sequence
        .render_with(&tempo, &tuning, source.channel_count(), |note| {
            let gate = note.gate_duration_frames().get();
            let release = u64::from(OUTPUT_RATE) / 8;
            let frames = gate
                .checked_add(release)
                .ok_or(functone_dsp::GraphError::RenderFailure)?;
            let end = i64::try_from(frames).map_err(|_| functone_dsp::GraphError::RenderFailure)?;
            let gate_at =
                i64::try_from(gate).map_err(|_| functone_dsp::GraphError::RenderFailure)?;
            let attack = (u64::from(OUTPUT_RATE) / 200).max(1);
            let envelope = ControlSignal::curve(
                Envelope::new(vec![
                    ControlPoint {
                        position: FramePosition::new(0),
                        value: 0.0,
                        interpolation: Interpolation::Linear,
                    },
                    ControlPoint {
                        position: FramePosition::new(attack as i64),
                        value: note.amplitude,
                        interpolation: Interpolation::Linear,
                    },
                    ControlPoint {
                        position: FramePosition::new(gate_at),
                        value: note.amplitude,
                        interpolation: Interpolation::Linear,
                    },
                    ControlPoint {
                        position: FramePosition::new(end),
                        value: 0.0,
                        interpolation: Interpolation::Step,
                    },
                ])
                .map_err(|_| functone_dsp::GraphError::RenderFailure)?,
            );
            let playback_rate = ControlSignal::constant(note.frequency_hz / REFERENCE_HZ)
                .map_err(|_| functone_dsp::GraphError::RenderFailure)?;
            let audio = sampler(
                source,
                &playback_rate,
                &envelope,
                SamplerSpec {
                    source_range,
                    initial_position: 0.0,
                    output_start: FramePosition::new(0),
                    output_frames: FrameCount::new(frames),
                    source_rate,
                    output_rate,
                    interpolation: SamplerInterpolation::Linear,
                    loop_mode: SamplerLoop::OneShot,
                },
            )
            .map_err(|_| functone_dsp::GraphError::RenderFailure)?;
            Ok::<RenderedVoice, functone_dsp::GraphError>(RenderedVoice {
                audio,
                reproducibility: Reproducibility::Pure,
            })
        })
        .expect("render polyphonic sampler sequence")
        .audio
}

fn main() {
    let mut args = env::args_os().skip(1);
    let output_dir = args
        .next()
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("m4_3_output"));
    let input_path = args.next().map(PathBuf::from);
    fs::create_dir_all(&output_dir).expect("create output directory");

    let (source, source_rate) = load_source(input_path);
    let range = SamplerRange::new(0, source.frame_count() as u64).expect("valid source range");
    let one_x = output_frames_for(&source, source_rate, 1.0);
    for (name, speed) in [("1x", 1.0), ("half", 0.5), ("double", 2.0)] {
        let audio = render(
            &source,
            &ControlSignal::constant(speed).expect("finite speed"),
            &ControlSignal::constant(0.7).expect("finite amplitude"),
            sampler_spec(
                source_rate,
                range,
                0.0,
                output_frames_for(&source, source_rate, speed),
                SamplerInterpolation::Linear,
                SamplerLoop::OneShot,
            ),
        );
        save(&output_dir.join(format!("sampler_{name}.wav")), &audio);
    }
    let reverse = render(
        &source,
        &ControlSignal::constant(-1.0).expect("finite reverse speed"),
        &ControlSignal::constant(0.7).expect("finite amplitude"),
        sampler_spec(
            source_rate,
            range,
            (source.frame_count() - 1) as f64,
            one_x,
            SamplerInterpolation::NearestNeighbor,
            SamplerLoop::OneShot,
        ),
    );
    save(&output_dir.join("sampler_reverse.wav"), &reverse);

    for (name, mode) in [
        ("forward", SamplerLoop::Forward(range)),
        ("ping_pong", SamplerLoop::PingPong(range)),
    ] {
        let audio = render(
            &source,
            &ControlSignal::constant(1.0).expect("finite speed"),
            &ControlSignal::constant(0.7).expect("finite amplitude"),
            sampler_spec(
                source_rate,
                range,
                0.0,
                u64::from(OUTPUT_RATE),
                SamplerInterpolation::Linear,
                mode,
            ),
        );
        save(&output_dir.join(format!("sampler_{name}_loop.wav")), &audio);
    }

    let controlled_rate = ControlSignal::curve(
        Envelope::new(vec![
            ControlPoint {
                position: FramePosition::new(0),
                value: 0.5,
                interpolation: Interpolation::Linear,
            },
            ControlPoint {
                position: FramePosition::new(OUTPUT_RATE as i64),
                value: 1.5,
                interpolation: Interpolation::Step,
            },
        ])
        .expect("valid playback-rate envelope"),
    );
    let amplitude = ControlSignal::curve(
        Envelope::new(vec![
            ControlPoint {
                position: FramePosition::new(0),
                value: 0.0,
                interpolation: Interpolation::Linear,
            },
            ControlPoint {
                position: FramePosition::new(OUTPUT_RATE as i64 / 20),
                value: 0.7,
                interpolation: Interpolation::Linear,
            },
            ControlPoint {
                position: FramePosition::new(OUTPUT_RATE as i64),
                value: 0.0,
                interpolation: Interpolation::Step,
            },
        ])
        .expect("valid amplitude envelope"),
    );
    let controlled = render(
        &source,
        &controlled_rate,
        &amplitude,
        sampler_spec(
            source_rate,
            range,
            0.0,
            u64::from(OUTPUT_RATE),
            SamplerInterpolation::Linear,
            SamplerLoop::OneShot,
        ),
    );
    save(
        &output_dir.join("sampler_controlled_envelope.wav"),
        &controlled,
    );

    let sequence = sequenced_sample(&source, source_rate);
    save(&output_dir.join("sampler_sequence.wav"), &sequence);
    eprintln!("M4.3 sampler WAVs written to {}", output_dir.display());
}
