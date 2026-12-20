//! Basic band-unlimited periodic oscillators using a fixed-width phase accumulator.

use crate::ControlSignal;
use functone_core::{AudioBuffer, FrameCount, FramePosition, Sample, SampleRate};

const PHASE_SCALE: f64 = 18_446_744_073_709_551_616.0; // 2^64
const PHASE32_SCALE: u64 = 1_u64 << 32;
const Q28: i128 = 1_i128 << 28;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
pub enum OscillatorWaveform {
    Triangle,
    Square,
    Sawtooth,
    Pulse,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OscillatorSpec {
    pub waveform: OscillatorWaveform,
    pub frequency_hz: f64,
    pub amplitude: Sample,
    pub frames: FrameCount,
    pub sample_rate: SampleRate,
    pub phase_cycles: f64,
    /// Required only for Pulse. `None` is required for other waveforms.
    pub duty_cycle: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ControlledOscillatorSpec {
    pub waveform: OscillatorWaveform,
    pub frames: FrameCount,
    pub sample_rate: SampleRate,
    pub phase_cycles: f64,
    /// Required only for Pulse. `None` is required for other waveforms.
    pub duty_cycle: Option<f64>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OscillatorError {
    InvalidFrequency,
    InvalidPhase,
    InvalidDutyCycle,
    InvalidAmplitude,
    Allocation,
}

/// Converts a valid positive frequency to the wrapping 64-bit phase increment.
/// Frequency is first rounded to Q32.32 Hz using ties-to-even; the integer
/// increment is then computed with integer ties-to-even division.
pub fn oscillator_phase_increment(frequency_hz: f64, sample_rate: SampleRate) -> Option<u64> {
    if !frequency_hz.is_finite() || frequency_hz <= 0.0 {
        return None;
    }
    let frequency_q32 = (frequency_hz * PHASE32_SCALE as f64).round_ties_even() as u64;
    if frequency_q32 == 0 {
        return None;
    }
    let numerator = (frequency_q32 as u128) << 32;
    let denominator = sample_rate.get() as u128;
    let quotient = numerator / denominator;
    let remainder = numerator % denominator;
    let twice_remainder = remainder * 2;
    let rounded =
        if twice_remainder > denominator || (twice_remainder == denominator && quotient & 1 != 0) {
            quotient + 1
        } else {
            quotient
        };
    u64::try_from(rounded)
        .ok()
        .filter(|increment| *increment > 0)
}

/// Converts pulse duty to the Q0.32 phase threshold used by the renderer.
/// Values that quantize to an always-low or always-high pulse are rejected.
pub fn oscillator_duty_threshold(duty_cycle: f64) -> Option<u64> {
    if !duty_cycle.is_finite() || duty_cycle <= 0.0 || duty_cycle >= 1.0 {
        return None;
    }
    let threshold = (duty_cycle * PHASE32_SCALE as f64).round_ties_even() as u64;
    (threshold > 0 && threshold < PHASE32_SCALE).then_some(threshold)
}

impl core::fmt::Display for OscillatorError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for OscillatorError {}

/// Generates a mono, bipolar basic oscillator. Frequency-to-phase conversion
/// uses f64 once; every frame thereafter is advanced with wrapping u64 integer
/// arithmetic, and the output is quantized with the core's Q4.28 contract.
pub fn oscillator(spec: OscillatorSpec) -> Result<AudioBuffer, OscillatorError> {
    let rate = f64::from(spec.sample_rate.get());
    if !spec.frequency_hz.is_finite() || spec.frequency_hz <= 0.0 || spec.frequency_hz >= rate / 2.0
    {
        return Err(OscillatorError::InvalidFrequency);
    }
    if !spec.phase_cycles.is_finite() {
        return Err(OscillatorError::InvalidPhase);
    }
    let duty_threshold = match (spec.waveform, spec.duty_cycle) {
        (OscillatorWaveform::Pulse, Some(duty)) => {
            oscillator_duty_threshold(duty).ok_or(OscillatorError::InvalidDutyCycle)?
        }
        (OscillatorWaveform::Pulse, _) => return Err(OscillatorError::InvalidDutyCycle),
        (_, None) => 0,
        (_, Some(_)) => return Err(OscillatorError::InvalidDutyCycle),
    };

    let frames = usize::try_from(spec.frames.get()).map_err(|_| OscillatorError::Allocation)?;
    let mut output = AudioBuffer::silence(1, frames).map_err(|_| OscillatorError::Allocation)?;
    let phase_fraction = spec.phase_cycles.rem_euclid(1.0);
    let phase_scaled = (phase_fraction * PHASE_SCALE).round_ties_even();
    let mut phase = if phase_scaled >= PHASE_SCALE {
        0
    } else {
        phase_scaled as u64
    };
    let increment = oscillator_phase_increment(spec.frequency_hz, spec.sample_rate)
        .ok_or(OscillatorError::InvalidFrequency)?;
    let samples = output.channel_mut(0).ok_or(OscillatorError::Allocation)?;
    for sample in samples {
        *sample = oscillator_sample(spec.waveform, phase, duty_threshold, spec.amplitude);
        phase = phase.wrapping_add(increment);
    }
    Ok(output)
}

/// Generates a mono oscillator from per-frame frequency and amplitude
/// controls. The phase accumulator, waveform equations, duty quantization,
/// and Q4.28 amplitude multiplication are the same as [`oscillator`]. Each
/// frame's frequency is converted with [`oscillator_phase_increment`], then
/// added to the prior phase; control-point boundaries never reset phase.
pub fn controlled_oscillator(
    frequency: &ControlSignal,
    amplitude: &ControlSignal,
    spec: ControlledOscillatorSpec,
) -> Result<AudioBuffer, OscillatorError> {
    if !spec.phase_cycles.is_finite() {
        return Err(OscillatorError::InvalidPhase);
    }
    let duty_threshold = match (spec.waveform, spec.duty_cycle) {
        (OscillatorWaveform::Pulse, Some(duty)) => {
            oscillator_duty_threshold(duty).ok_or(OscillatorError::InvalidDutyCycle)?
        }
        (OscillatorWaveform::Pulse, _) => return Err(OscillatorError::InvalidDutyCycle),
        (_, None) => 0,
        (_, Some(_)) => return Err(OscillatorError::InvalidDutyCycle),
    };

    let frames = usize::try_from(spec.frames.get()).map_err(|_| OscillatorError::Allocation)?;
    let mut output = AudioBuffer::silence(1, frames).map_err(|_| OscillatorError::Allocation)?;
    let phase_fraction = spec.phase_cycles.rem_euclid(1.0);
    let phase_scaled = (phase_fraction * PHASE_SCALE).round_ties_even();
    let mut phase = if phase_scaled >= PHASE_SCALE {
        0
    } else {
        phase_scaled as u64
    };
    let samples = output.channel_mut(0).ok_or(OscillatorError::Allocation)?;
    for (index, sample) in samples.iter_mut().enumerate() {
        let frame = i64::try_from(index).map_err(|_| OscillatorError::Allocation)?;
        let position = FramePosition::new(frame);
        let frequency_hz = frequency.value_at(position);
        let increment = oscillator_phase_increment(frequency_hz, spec.sample_rate)
            .filter(|_| frequency_hz < f64::from(spec.sample_rate.get()) / 2.0)
            .ok_or(OscillatorError::InvalidFrequency)?;
        let level = amplitude.value_at(position);
        let amplitude = Sample::from_f64(level).ok_or(OscillatorError::InvalidAmplitude)?;
        *sample = oscillator_sample(spec.waveform, phase, duty_threshold, amplitude);
        phase = phase.wrapping_add(increment);
    }
    Ok(output)
}

fn oscillator_sample(
    waveform: OscillatorWaveform,
    phase: u64,
    duty_threshold: u64,
    amplitude: Sample,
) -> Sample {
    let phase32 = phase >> 32;
    let unit = match waveform {
        OscillatorWaveform::Triangle => triangle_raw(phase32),
        OscillatorWaveform::Square => {
            if phase32 < PHASE32_SCALE / 2 {
                Q28
            } else {
                -Q28
            }
        }
        OscillatorWaveform::Sawtooth => -Q28 + round_div_even(phase32 as i128, 8),
        OscillatorWaveform::Pulse => {
            if phase32 < duty_threshold {
                Q28
            } else {
                -Q28
            }
        }
    };
    Sample::from_raw(unit as i32).saturating_mul(amplitude)
}

fn triangle_raw(phase: u64) -> i128 {
    if phase < PHASE32_SCALE / 2 {
        -Q28 + round_div_even(phase as i128, 4)
    } else {
        3 * Q28 - round_div_even(phase as i128, 4)
    }
}

fn round_div_even(numerator: i128, denominator: i128) -> i128 {
    let quotient = numerator / denominator;
    let remainder = numerator % denominator;
    let twice_remainder = remainder * 2;
    if twice_remainder > denominator || (twice_remainder == denominator && quotient & 1 != 0) {
        quotient + 1
    } else {
        quotient
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render(waveform: OscillatorWaveform, duty_cycle: Option<f64>) -> AudioBuffer {
        oscillator(OscillatorSpec {
            waveform,
            frequency_hz: 6_000.0,
            amplitude: Sample::ONE,
            frames: FrameCount::new(16),
            sample_rate: SampleRate::new(48_000).unwrap(),
            phase_cycles: 0.0,
            duty_cycle,
        })
        .unwrap()
    }

    #[test]
    fn phases_amplitudes_and_periods_follow_the_waveform_contract() {
        let triangle = render(OscillatorWaveform::Triangle, None);
        let triangle = triangle.channel(0).unwrap();
        assert_eq!(triangle[0], Sample::NEG_ONE);
        assert_eq!(triangle[2], Sample::SILENCE);
        assert_eq!(triangle[4], Sample::ONE);
        assert_eq!(triangle[6], Sample::SILENCE);
        assert_eq!(triangle[0], triangle[8]);

        let square = render(OscillatorWaveform::Square, None);
        let square = square.channel(0).unwrap();
        assert_eq!(&square[..4], &[Sample::ONE; 4]);
        assert_eq!(&square[4..8], &[Sample::NEG_ONE; 4]);
        assert_eq!(square[0], square[8]);

        let sawtooth = render(OscillatorWaveform::Sawtooth, None);
        assert_eq!(sawtooth.channel(0).unwrap()[0], Sample::NEG_ONE);
        assert_eq!(
            sawtooth.channel(0).unwrap()[2],
            Sample::from_f64(-0.5).unwrap()
        );
    }

    #[test]
    fn half_duty_pulse_equals_square_and_duty_changes_the_waveform() {
        let square = render(OscillatorWaveform::Square, None);
        let half_pulse = render(OscillatorWaveform::Pulse, Some(0.5));
        assert_eq!(square, half_pulse);
        let quarter_pulse = render(OscillatorWaveform::Pulse, Some(0.25));
        assert_ne!(square, quarter_pulse);
        assert_eq!(quarter_pulse.channel(0).unwrap()[0], Sample::ONE);
        assert_eq!(quarter_pulse.channel(0).unwrap()[2], Sample::NEG_ONE);
    }

    #[test]
    fn invalid_frequency_phase_and_duty_are_rejected() {
        let mut spec = OscillatorSpec {
            waveform: OscillatorWaveform::Pulse,
            frequency_hz: 1_000.0,
            amplitude: Sample::ONE,
            frames: FrameCount::new(8),
            sample_rate: SampleRate::new(48_000).unwrap(),
            phase_cycles: 0.0,
            duty_cycle: Some(0.5),
        };
        spec.duty_cycle = Some(0.0);
        assert_eq!(oscillator(spec), Err(OscillatorError::InvalidDutyCycle));
        spec.duty_cycle = None;
        assert_eq!(oscillator(spec), Err(OscillatorError::InvalidDutyCycle));
        spec.duty_cycle = Some(0.5);
        spec.waveform = OscillatorWaveform::Triangle;
        assert_eq!(oscillator(spec), Err(OscillatorError::InvalidDutyCycle));
        spec.duty_cycle = None;
        spec.frequency_hz = 24_000.0;
        assert_eq!(oscillator(spec), Err(OscillatorError::InvalidFrequency));
        spec.frequency_hz = 1_000.0;
        spec.phase_cycles = f64::NAN;
        assert_eq!(oscillator(spec), Err(OscillatorError::InvalidPhase));
    }

    #[test]
    fn constant_frequency_control_matches_fixed_oscillator_for_all_waveforms() {
        let rate = SampleRate::new(48_000).unwrap();
        let amplitude = Sample::from_f64(0.63).unwrap();
        let frequency = ControlSignal::constant(3_000.0).unwrap();
        let amplitude_control = ControlSignal::constant(amplitude.to_f64()).unwrap();
        for waveform in [
            OscillatorWaveform::Triangle,
            OscillatorWaveform::Square,
            OscillatorWaveform::Sawtooth,
            OscillatorWaveform::Pulse,
        ] {
            let duty_cycle = (waveform == OscillatorWaveform::Pulse).then_some(0.3125);
            let fixed = oscillator(OscillatorSpec {
                waveform,
                frequency_hz: 3_000.0,
                amplitude,
                frames: FrameCount::new(96),
                sample_rate: rate,
                phase_cycles: 0.125,
                duty_cycle,
            })
            .unwrap();
            let controlled = controlled_oscillator(
                &frequency,
                &amplitude_control,
                ControlledOscillatorSpec {
                    waveform,
                    frames: FrameCount::new(96),
                    sample_rate: rate,
                    phase_cycles: 0.125,
                    duty_cycle,
                },
            )
            .unwrap();
            assert_eq!(controlled, fixed, "{waveform:?}");
        }
    }

    #[test]
    fn controlled_frequency_changes_keep_integer_phase_continuous() {
        let rate = SampleRate::new(48_000).unwrap();
        let frequency = ControlSignal::curve(
            crate::Envelope::new(vec![
                crate::ControlPoint {
                    position: FramePosition::new(0),
                    value: 6_000.0,
                    interpolation: crate::Interpolation::Step,
                },
                crate::ControlPoint {
                    position: FramePosition::new(4),
                    value: 12_000.0,
                    interpolation: crate::Interpolation::Linear,
                },
            ])
            .unwrap(),
        );
        let amplitude = ControlSignal::constant(1.0).unwrap();
        for (waveform, duty_cycle, boundary_sample) in [
            (OscillatorWaveform::Triangle, None, Sample::ONE),
            (OscillatorWaveform::Square, None, Sample::NEG_ONE),
            (OscillatorWaveform::Sawtooth, None, Sample::SILENCE),
            (OscillatorWaveform::Pulse, Some(0.5), Sample::NEG_ONE),
        ] {
            let output = controlled_oscillator(
                &frequency,
                &amplitude,
                ControlledOscillatorSpec {
                    waveform,
                    frames: FrameCount::new(8),
                    sample_rate: rate,
                    phase_cycles: 0.0,
                    duty_cycle,
                },
            )
            .unwrap();
            assert_eq!(
                output.channel(0).unwrap()[4],
                boundary_sample,
                "{waveform:?}"
            );
        }
        for (waveform, duty_cycle, boundary_sample) in [
            (
                OscillatorWaveform::Triangle,
                None,
                Sample::from_f64(0.5).unwrap(),
            ),
            (OscillatorWaveform::Square, None, Sample::NEG_ONE),
            (
                OscillatorWaveform::Sawtooth,
                None,
                Sample::from_f64(0.25).unwrap(),
            ),
            (OscillatorWaveform::Pulse, Some(0.5), Sample::NEG_ONE),
        ] {
            let output = controlled_oscillator(
                &frequency,
                &amplitude,
                ControlledOscillatorSpec {
                    waveform,
                    frames: FrameCount::new(8),
                    sample_rate: rate,
                    phase_cycles: 0.125,
                    duty_cycle,
                },
            )
            .unwrap();
            assert_eq!(
                output.channel(0).unwrap()[4],
                boundary_sample,
                "{waveform:?}"
            );
        }
    }

    #[test]
    fn controlled_oscillator_rejects_unrepresentable_or_invalid_controls() {
        let rate = SampleRate::new(48_000).unwrap();
        let amplitude = ControlSignal::constant(1.0).unwrap();
        let spec = ControlledOscillatorSpec {
            waveform: OscillatorWaveform::Triangle,
            frames: FrameCount::new(4),
            sample_rate: rate,
            phase_cycles: 0.0,
            duty_cycle: None,
        };
        assert!(ControlSignal::constant(f64::NAN).is_err());
        assert!(ControlSignal::samples(FramePosition::new(0), vec![f64::INFINITY]).is_err());
        for hz in [0.0, 24_000.0, 1.0e-20] {
            assert_eq!(
                controlled_oscillator(&ControlSignal::constant(hz).unwrap(), &amplitude, spec),
                Err(OscillatorError::InvalidFrequency),
                "frequency={hz}"
            );
        }
        let valid_frequency = ControlSignal::constant(1_000.0).unwrap();
        assert_eq!(
            controlled_oscillator(
                &valid_frequency,
                &amplitude,
                ControlledOscillatorSpec {
                    phase_cycles: f64::INFINITY,
                    ..spec
                }
            ),
            Err(OscillatorError::InvalidPhase)
        );
        assert_eq!(
            controlled_oscillator(
                &valid_frequency,
                &amplitude,
                ControlledOscillatorSpec {
                    waveform: OscillatorWaveform::Pulse,
                    duty_cycle: Some(0.0),
                    ..spec
                }
            ),
            Err(OscillatorError::InvalidDutyCycle)
        );
    }
}
