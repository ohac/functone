use functone_core::{FrameCount, FramePosition, PcmFormat, Sample, SampleRate, encode_wav};
use functone_dsp::{
    AdditiveSpec, ControlPoint, ControlSignal, ControlledSineSpec, Envelope, FmSpec, Interpolation,
    PmSpec, SinePartial, additive_with_amplitude, control_gain, controlled_sine, fm_with_amplitude,
    gain, pm_with_amplitude, white_noise,
};
use std::{env, fs, path::PathBuf};

fn write(path: PathBuf, audio: &functone_core::AudioBuffer, rate: SampleRate) {
    let wav = encode_wav(audio, rate, PcmFormat::Pcm24).expect("encode PCM24 WAV");
    fs::write(path, wav).expect("write WAV file");
}

fn main() {
    let output_dir = env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("m4_1_output"));
    fs::create_dir_all(&output_dir).expect("create output directory");
    let rate = SampleRate::new(48_000).expect("valid sample rate");
    let frames = FrameCount::new(48_000);
    let envelope = ControlSignal::curve(
        Envelope::new(vec![
            ControlPoint {
                position: FramePosition::new(0),
                value: 0.0,
                interpolation: Interpolation::Linear,
            },
            ControlPoint {
                position: FramePosition::new(2_400),
                value: 1.0,
                interpolation: Interpolation::Linear,
            },
            ControlPoint {
                position: FramePosition::new(4_800),
                value: 0.65,
                interpolation: Interpolation::Linear,
            },
            ControlPoint {
                position: FramePosition::new(36_000),
                value: 0.65,
                interpolation: Interpolation::Linear,
            },
            ControlPoint {
                position: FramePosition::new(48_000),
                value: 0.0,
                interpolation: Interpolation::Step,
            },
        ])
        .expect("valid envelope"),
    );

    let sine_hz = ControlSignal::constant(440.5).expect("finite frequency");
    let sine = controlled_sine(
        &sine_hz,
        &envelope,
        ControlledSineSpec {
            frames,
            sample_rate: rate,
            phase_cycles: 0.0,
        },
    )
    .expect("render enveloped sine");
    write(output_dir.join("sine-envelope.wav"), &sine, rate);

    let additive_audio = additive_with_amplitude(
        &AdditiveSpec {
            partials: vec![
                SinePartial {
                    frequency_hz: 220.0,
                    amplitude: Sample::from_f64(0.42).expect("valid amplitude"),
                    phase_cycles: 0.0,
                },
                SinePartial {
                    frequency_hz: 330.5,
                    amplitude: Sample::from_f64(0.22).expect("valid amplitude"),
                    phase_cycles: 0.17,
                },
            ],
            frames,
            sample_rate: rate,
        },
        &envelope,
    )
    .expect("render additive source");
    write(output_dir.join("additive.wav"), &additive_audio, rate);

    let modulator = ControlSignal::samples(
        FramePosition::new(0),
        (0..48_000)
            .map(|frame| (core::f64::consts::TAU * 3.0 * frame as f64 / 48_000.0).sin())
            .collect(),
    )
    .expect("finite modulator samples");
    let fm_audio = fm_with_amplitude(
        &FmSpec {
            carrier_hz: 440.0,
            deviation_hz: 90.0,
            amplitude: Sample::ONE,
            frames,
            sample_rate: rate,
            phase_cycles: 0.0,
        },
        &modulator,
        &envelope,
    )
    .expect("render FM with envelope");
    write(output_dir.join("fm-envelope.wav"), &fm_audio, rate);

    let pm_audio = pm_with_amplitude(
        &PmSpec {
            carrier_hz: 440.0,
            depth_cycles: 0.35,
            amplitude: Sample::ONE,
            frames,
            sample_rate: rate,
            phase_cycles: 0.0,
        },
        &modulator,
        &envelope,
    )
    .expect("render PM with envelope");
    write(output_dir.join("pm-envelope.wav"), &pm_audio, rate);

    let noise = white_noise(0x4655_4e43_544f_4e45, frames).expect("render seeded noise");
    let attenuated_noise =
        gain(&noise, Sample::from_f64(0.05).expect("valid gain")).expect("attenuate noise");
    let enveloped_noise = control_gain(&attenuated_noise, FramePosition::new(0), &envelope)
        .expect("apply noise envelope");
    write(
        output_dir.join("white-noise-envelope.wav"),
        &enveloped_noise,
        rate,
    );
    eprintln!("Wrote five PCM24 examples to {}", output_dir.display());
}
