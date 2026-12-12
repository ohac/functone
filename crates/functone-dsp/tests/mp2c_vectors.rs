use functone_core::{FrameCount, Sample, SampleRate};
use functone_dsp::{OscillatorSpec, OscillatorWaveform, oscillator};

/// Integer waveform vectors shared by native tests and the WASI smoke binary.
pub fn verify_mp2c_oscillator_vectors() {
    let rate = SampleRate::new(48_000).unwrap();
    let render = |waveform, duty_cycle| {
        oscillator(OscillatorSpec {
            waveform,
            frequency_hz: 6_000.0,
            amplitude: Sample::ONE,
            frames: FrameCount::new(8),
            sample_rate: rate,
            phase_cycles: 0.0,
            duty_cycle,
        })
        .unwrap()
    };
    let raws = |waveform, duty_cycle| {
        render(waveform, duty_cycle)
            .channel(0)
            .unwrap()
            .iter()
            .map(|sample| sample.raw())
            .collect::<Vec<_>>()
    };

    assert_eq!(
        raws(OscillatorWaveform::Triangle, None),
        [
            -(1 << 28),
            -(1 << 27),
            0,
            1 << 27,
            1 << 28,
            1 << 27,
            0,
            -(1 << 27)
        ]
    );
    assert_eq!(
        raws(OscillatorWaveform::Square, None),
        [
            1 << 28,
            1 << 28,
            1 << 28,
            1 << 28,
            -(1 << 28),
            -(1 << 28),
            -(1 << 28),
            -(1 << 28)
        ]
    );
    assert_eq!(
        raws(OscillatorWaveform::Sawtooth, None),
        [
            -(1 << 28),
            -(3 << 26),
            -(1 << 27),
            -(1 << 26),
            0,
            1 << 26,
            1 << 27,
            3 << 26
        ]
    );
    assert_eq!(
        raws(OscillatorWaveform::Pulse, Some(0.25)),
        [
            1 << 28,
            1 << 28,
            -(1 << 28),
            -(1 << 28),
            -(1 << 28),
            -(1 << 28),
            -(1 << 28),
            -(1 << 28)
        ]
    );
    assert_eq!(
        raws(OscillatorWaveform::Square, None),
        raws(OscillatorWaveform::Pulse, Some(0.5))
    );
}

#[test]
fn mp2c_oscillator_integer_vectors_are_stable() {
    verify_mp2c_oscillator_vectors();
}
