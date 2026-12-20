//! Harmonic damped-sine stack mono atom.
//!
//! Pairs with [`crate::damped_sine`] and [`crate::gabor_atom`] as a sparse
//! Matching Pursuit dictionary atom representing a complete harmonic partial
//! series with shared initial phase and partial-order-proportional exponential
//! decay. Shares the parameter conventions of [`crate::inharmonic_additive`]
//! with fixed harmonic tuning (`B = 0`) plus an explicit shared `phase_cycles`.
//!
//! Each partial `n` in `1..=partials` is evaluated analytically per frame
//! without accumulation:
//! - Frequency: `f_n = n * frequency_hz`
//! - Amplitude: `amplitude / n^rolloff`
//! - Decay rate: `decay_rate_per_second * n`
//! - Phase: `2π * (phase_cycles + f_n * t)`
//!
//! Any partial whose frequency `f_n` reaches or exceeds the Nyquist frequency
//! (`sample_rate / 2`) is silently omitted rather than returning an error. If
//! every partial exceeds Nyquist, the output is exact silence.

use crate::ControlSignal;
use functone_core::{AudioBuffer, FrameCount, FramePosition, Sample, SampleRate};

/// Parameters for a harmonic damped-sine stack mono atom.
///
/// Sums `partials` harmonic exponentially damped sine waves (`n = 1..=partials`)
/// with frequencies `n * frequency_hz`, initial amplitudes `amplitude / n^rolloff`,
/// exponential decay rates `decay_rate_per_second * n`, and shared initial phase
/// `phase_cycles`. Partials at or above Nyquist (`sample_rate / 2`) are silently
/// omitted without error.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HarmonicStackSpec {
    /// Fundamental frequency `f0` in Hz. Must be finite and `> 0.0`.
    pub frequency_hz: f64,
    /// Number of harmonic partials (`>= 1`, indexed `n = 1..=partials`).
    pub partials: usize,
    /// Spectral amplitude rolloff exponent (finite, `>= 0.0`): partial `n` has
    /// initial amplitude `amplitude / n^rolloff`.
    pub rolloff: f64,
    /// Base exponential decay rate in reciprocal seconds (`s^-1`, finite and
    /// `>= 0.0`). Partial `n` decays at `decay_rate_per_second * n`.
    pub decay_rate_per_second: f64,
    /// Base linear amplitude (partial 1 initial peak) in signed Q4.28 storage.
    pub amplitude: Sample,
    /// Shared initial phase in cycles at frame zero for all partials. Must be finite.
    pub phase_cycles: f64,
    /// Number of mono output frames to generate.
    pub frames: FrameCount,
    /// Explicit sample rate for converting integer frame indices.
    pub sample_rate: SampleRate,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ControlledHarmonicStackSpec {
    pub partials: usize,
    pub rolloff: f64,
    pub decay_rate_per_second: f64,
    pub amplitude: Sample,
    pub phase_cycles: f64,
    pub frames: FrameCount,
    pub sample_rate: SampleRate,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HarmonicStackError {
    InvalidFrequency,
    InvalidPartials,
    InvalidRolloff,
    InvalidDecayRate,
    InvalidPhase,
    NonFinite,
    Allocation,
}

impl core::fmt::Display for HarmonicStackError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for HarmonicStackError {}

struct ActivePartial {
    frequency_hz: f64,
    amplitude: f64,
    decay_rate: f64,
}

/// Generates one mono buffer by summing harmonic exponentially damped sine
/// partials analytically per frame.
///
/// Partials with `n * frequency_hz >= sample_rate / 2` are silently omitted;
/// if all partials exceed Nyquist, exact silence of length `spec.frames` is
/// returned. Floating-point trigonometry, powers, and exponentials classify
/// this operation as `Pure`. Each output sample is quantized once to signed
/// Q4.28 using ties-to-even rounding and saturation.
pub fn harmonic_stack(spec: HarmonicStackSpec) -> Result<AudioBuffer, HarmonicStackError> {
    if !spec.frequency_hz.is_finite() || spec.frequency_hz <= 0.0 {
        return Err(HarmonicStackError::InvalidFrequency);
    }
    if spec.partials == 0 {
        return Err(HarmonicStackError::InvalidPartials);
    }
    if !spec.rolloff.is_finite() || spec.rolloff < 0.0 {
        return Err(HarmonicStackError::InvalidRolloff);
    }
    if !spec.decay_rate_per_second.is_finite() || spec.decay_rate_per_second < 0.0 {
        return Err(HarmonicStackError::InvalidDecayRate);
    }
    if !spec.phase_cycles.is_finite() {
        return Err(HarmonicStackError::InvalidPhase);
    }

    let frames = usize::try_from(spec.frames.get()).map_err(|_| HarmonicStackError::Allocation)?;
    if frames == 0 {
        return AudioBuffer::silence(1, 0).map_err(|_| HarmonicStackError::Allocation);
    }

    let rate = spec.sample_rate.get() as f64;
    let nyquist = rate / 2.0;
    let base_amp = spec.amplitude.to_f64();

    // Build active harmonic partials strictly below Nyquist; stop early as f_n increases with n.
    let mut active = Vec::new();
    for k in 1..=spec.partials {
        let kf = k as f64;
        let freq = kf * spec.frequency_hz;
        if !freq.is_finite() || freq >= nyquist {
            break;
        }
        let amp = base_amp / kf.powf(spec.rolloff);
        let decay = spec.decay_rate_per_second * kf;
        if !amp.is_finite() || !decay.is_finite() {
            return Err(HarmonicStackError::NonFinite);
        }
        active
            .try_reserve(1)
            .map_err(|_| HarmonicStackError::Allocation)?;
        active.push(ActivePartial {
            frequency_hz: freq,
            amplitude: amp,
            decay_rate: decay,
        });
    }

    if active.is_empty() {
        return AudioBuffer::silence(1, frames).map_err(|_| HarmonicStackError::Allocation);
    }

    let mut channel = Vec::new();
    channel
        .try_reserve_exact(frames)
        .map_err(|_| HarmonicStackError::Allocation)?;

    let initial_phase = spec.phase_cycles.rem_euclid(1.0);
    for n in 0..frames {
        let elapsed = n as f64 / rate;
        let mut sum = 0.0_f64;
        for partial in &active {
            let decay = (-partial.decay_rate * elapsed).exp();
            let phase = (initial_phase + partial.frequency_hz * elapsed).rem_euclid(1.0);
            sum += partial.amplitude * decay * (core::f64::consts::TAU * phase).sin();
        }
        if !sum.is_finite() {
            return Err(HarmonicStackError::NonFinite);
        }
        let sample = Sample::from_f64(sum).ok_or(HarmonicStackError::NonFinite)?;
        channel.push(sample);
    }

    AudioBuffer::from_channels(vec![channel]).map_err(|_| HarmonicStackError::Allocation)
}

/// Generates a harmonic stack whose fundamental follows a frame-indexed
/// frequency control. One integrated fundamental phase is shared by all
/// partials, so partial `k` uses `initial_phase + k * fundamental_phase`.
/// The active partial set is selected once from the maximum fundamental over
/// the complete output extent and remains fixed through the end of the Voice.
///
/// A constant frequency delegates to [`harmonic_stack`] to preserve its
/// existing sample output exactly. Variable controls use floating-point
/// accumulation and retain the existing Pure reproducibility classification.
pub fn controlled_harmonic_stack(
    frequency: &ControlSignal,
    spec: ControlledHarmonicStackSpec,
) -> Result<AudioBuffer, HarmonicStackError> {
    if spec.partials == 0 {
        return Err(HarmonicStackError::InvalidPartials);
    }
    if !spec.rolloff.is_finite() || spec.rolloff < 0.0 {
        return Err(HarmonicStackError::InvalidRolloff);
    }
    if !spec.decay_rate_per_second.is_finite() || spec.decay_rate_per_second < 0.0 {
        return Err(HarmonicStackError::InvalidDecayRate);
    }
    if !spec.phase_cycles.is_finite() {
        return Err(HarmonicStackError::InvalidPhase);
    }

    if let Some(frequency_hz) = frequency.constant_value() {
        return harmonic_stack(HarmonicStackSpec {
            frequency_hz,
            partials: spec.partials,
            rolloff: spec.rolloff,
            decay_rate_per_second: spec.decay_rate_per_second,
            amplitude: spec.amplitude,
            phase_cycles: spec.phase_cycles,
            frames: spec.frames,
            sample_rate: spec.sample_rate,
        });
    }

    let frames = usize::try_from(spec.frames.get()).map_err(|_| HarmonicStackError::Allocation)?;
    let rate = f64::from(spec.sample_rate.get());
    let nyquist = rate / 2.0;
    let mut maximum_frequency_hz = 0.0_f64;
    for frame in 0..frames.max(1) {
        let frame = i64::try_from(frame).map_err(|_| HarmonicStackError::Allocation)?;
        let frequency_hz = frequency.value_at(FramePosition::new(frame));
        if !frequency_hz.is_finite() || frequency_hz <= 0.0 || frequency_hz >= nyquist {
            return Err(HarmonicStackError::InvalidFrequency);
        }
        maximum_frequency_hz = maximum_frequency_hz.max(frequency_hz);
    }
    if frames == 0 {
        return AudioBuffer::silence(1, 0).map_err(|_| HarmonicStackError::Allocation);
    }

    let base_amp = spec.amplitude.to_f64();
    let mut active = Vec::new();
    for order in 1..=spec.partials {
        let order_f64 = order as f64;
        if order_f64 * maximum_frequency_hz >= nyquist {
            break;
        }
        let amplitude = base_amp / order_f64.powf(spec.rolloff);
        let decay_rate = spec.decay_rate_per_second * order_f64;
        if !amplitude.is_finite() || !decay_rate.is_finite() {
            return Err(HarmonicStackError::NonFinite);
        }
        active
            .try_reserve(1)
            .map_err(|_| HarmonicStackError::Allocation)?;
        active.push((order_f64, amplitude, decay_rate));
    }

    let mut channel = Vec::new();
    channel
        .try_reserve_exact(frames)
        .map_err(|_| HarmonicStackError::Allocation)?;
    let initial_phase = spec.phase_cycles.rem_euclid(1.0);
    let mut fundamental_phase = 0.0_f64;
    for frame in 0..frames {
        let frame_position =
            FramePosition::new(i64::try_from(frame).map_err(|_| HarmonicStackError::Allocation)?);
        let frequency_hz = frequency.value_at(frame_position);
        let elapsed = frame as f64 / rate;
        let mut sum = 0.0_f64;
        for (order, amplitude, decay_rate) in &active {
            let decay = (-decay_rate * elapsed).exp();
            let phase = (initial_phase + order * fundamental_phase).rem_euclid(1.0);
            sum += amplitude * decay * (core::f64::consts::TAU * phase).sin();
        }
        if !sum.is_finite() {
            return Err(HarmonicStackError::NonFinite);
        }
        channel.push(Sample::from_f64(sum).ok_or(HarmonicStackError::NonFinite)?);
        fundamental_phase = (fundamental_phase + frequency_hz / rate).rem_euclid(1.0);
    }

    AudioBuffer::from_channels(vec![channel]).map_err(|_| HarmonicStackError::Allocation)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{AnalysisWindow, Measurement, level_statistics, spectrum};
    use crate::{
        AudioGraph, AudioOp, ControlPoint, DampedSineSpec, Envelope, GraphError, MemoryRenderCache,
        Reproducibility, damped_sine,
    };
    use functone_core::{FramePosition, FrameRange, PositionedAudio};

    fn sample_rate() -> SampleRate {
        SampleRate::new(48_000).unwrap()
    }

    fn base_spec() -> HarmonicStackSpec {
        HarmonicStackSpec {
            frequency_hz: 220.0,
            partials: 8,
            rolloff: 1.0,
            decay_rate_per_second: 1.5,
            amplitude: Sample::from_f64(0.3).unwrap(),
            phase_cycles: 0.0,
            frames: FrameCount::new(16_384),
            sample_rate: sample_rate(),
        }
    }

    fn window_rms(audio: &PositionedAudio, start: i64, end: i64) -> f64 {
        let range = FrameRange::new(FramePosition::new(start), FramePosition::new(end)).unwrap();
        let stats = level_statistics(audio, Some(range)).unwrap();
        match stats.channels[0].rms_linear {
            Measurement::Finite(v) => v,
            other => panic!("expected finite RMS, got {other:?}"),
        }
    }

    #[test]
    fn spectrum_has_harmonic_peaks_matching_rolloff_ratio() {
        let rate = sample_rate();
        let fft_size = 16_384_usize;
        // Exact integer bin fundamental: bin 40 => 117.1875 Hz (zero leakage under rectangular window).
        let base_bin = 40_usize;
        let f0_hz = base_bin as f64 * rate.get() as f64 / fft_size as f64;

        for rolloff in [1.0_f64, 1.5] {
            let partials = 8_usize;
            let buf = harmonic_stack(HarmonicStackSpec {
                frequency_hz: f0_hz,
                partials,
                rolloff,
                decay_rate_per_second: 0.0,
                amplitude: Sample::from_f64(0.25).unwrap(),
                phase_cycles: 0.125,
                frames: FrameCount::new(fft_size as u64),
                sample_rate: rate,
            })
            .unwrap();
            let audio = PositionedAudio::new(FramePosition::new(0), buf).unwrap();
            let spec_data =
                spectrum(&audio, rate, 0, None, fft_size, AnalysisWindow::Rectangular).unwrap();

            let h1_mag = spec_data.magnitudes[base_bin];
            assert!(h1_mag > 0.1);
            for n in 1..=partials {
                let bin = n * base_bin;
                let mag = spec_data.magnitudes[bin];
                // Local maximum strictly at the harmonic bin.
                assert!(mag > spec_data.magnitudes[bin - 1] * 100.0);
                assert!(mag > spec_data.magnitudes[bin + 1] * 100.0);

                let expected_ratio = 1.0 / (n as f64).powf(rolloff);
                let actual_ratio = mag / h1_mag;
                assert!(
                    (actual_ratio - expected_ratio).abs() < 1e-3,
                    "rolloff={rolloff}, partial={n}: expected ratio {expected_ratio}, got {actual_ratio}"
                );
            }

            // No unexpected peak at the (partials + 1)-th harmonic.
            let next_bin = (partials + 1) * base_bin;
            assert!(spec_data.magnitudes[next_bin] < h1_mag * 1e-4);
        }
    }

    #[test]
    fn second_half_rms_is_smaller_than_first_half_and_higher_partials_decay_faster() {
        let rate = sample_rate();
        let total_frames = 24_000_i64; // 0.5 s
        let buf = harmonic_stack(HarmonicStackSpec {
            frequency_hz: 220.0,
            partials: 6,
            rolloff: 0.8,
            decay_rate_per_second: 3.0,
            amplitude: Sample::from_f64(0.25).unwrap(),
            phase_cycles: 0.0,
            frames: FrameCount::new(total_frames as u64),
            sample_rate: rate,
        })
        .unwrap();
        let audio = PositionedAudio::new(FramePosition::new(0), buf).unwrap();

        let rms_first = window_rms(&audio, 0, total_frames / 2);
        let rms_second = window_rms(&audio, total_frames / 2, total_frames);
        assert!(
            rms_second < rms_first * 0.5,
            "expected clear decay in second half: first={rms_first}, second={rms_second}"
        );

        // Higher partial decays faster than partial 1 (decay = decay_rate * n).
        let fft_size = 8_192_usize;
        let bin_hz = rate.get() as f64 / fft_size as f64;
        let early = spectrum(
            &audio,
            rate,
            0,
            Some(
                FrameRange::new(FramePosition::new(0), FramePosition::new(fft_size as i64))
                    .unwrap(),
            ),
            fft_size,
            AnalysisWindow::PeriodicHann,
        )
        .unwrap();
        let late = spectrum(
            &audio,
            rate,
            0,
            Some(
                FrameRange::new(
                    FramePosition::new(12_000),
                    FramePosition::new(12_000 + fft_size as i64),
                )
                .unwrap(),
            ),
            fft_size,
            AnalysisWindow::PeriodicHann,
        )
        .unwrap();
        let peak_near = |s: &crate::analysis::SpectrumData, hz: f64| {
            let center = (hz / bin_hz).round() as usize;
            s.magnitudes[center - 4..=center + 4]
                .iter()
                .copied()
                .fold(0.0_f64, f64::max)
        };
        let p1_ratio = peak_near(&late, 220.0) / peak_near(&early, 220.0);
        let p6_ratio = peak_near(&late, 1_320.0) / peak_near(&early, 1_320.0);
        assert!(
            p6_ratio < p1_ratio * 0.25,
            "expected partial 6 to decay much faster than partial 1: p1_ratio={p1_ratio}, p6_ratio={p6_ratio}"
        );
    }

    #[test]
    fn single_partial_matches_damped_sine_bit_for_bit() {
        let rate = sample_rate();
        for (phase_cycles, rolloff) in [(0.0, 1.0), (0.25, 2.5), (-0.375, 0.0)] {
            let stack_spec = HarmonicStackSpec {
                frequency_hz: 330.0,
                partials: 1,
                rolloff,
                decay_rate_per_second: 4.5,
                amplitude: Sample::from_f64(0.6).unwrap(),
                phase_cycles,
                frames: FrameCount::new(1_024),
                sample_rate: rate,
            };
            let stack_buf = harmonic_stack(stack_spec).unwrap();
            let damped_buf = damped_sine(DampedSineSpec {
                frequency_hz: stack_spec.frequency_hz,
                damping_rate_per_second: stack_spec.decay_rate_per_second,
                amplitude: stack_spec.amplitude,
                phase_cycles: stack_spec.phase_cycles,
                frames: stack_spec.frames,
                sample_rate: rate,
            })
            .unwrap();
            assert_eq!(stack_buf, damped_buf);
        }
    }

    #[test]
    fn omits_above_nyquist_partials_and_validates_invalid_parameters() {
        let base = base_spec();

        // Many partials crossing Nyquist are silently omitted without error.
        let high_partials = harmonic_stack(HarmonicStackSpec {
            frequency_hz: 440.0,
            partials: 500,
            frames: FrameCount::new(1_024),
            ..base
        })
        .unwrap();
        assert_eq!(high_partials.frame_count(), 1_024);
        assert!(
            high_partials
                .channel(0)
                .unwrap()
                .iter()
                .any(|&s| s != Sample::SILENCE)
        );

        // Fundamental at or above Nyquist yields exact silence.
        let silent = harmonic_stack(HarmonicStackSpec {
            frequency_hz: 24_000.0,
            partials: 4,
            frames: FrameCount::new(256),
            ..base
        })
        .unwrap();
        assert_eq!(silent, AudioBuffer::silence(1, 256).unwrap());

        // Zero frames succeeds for valid spec and still validates invalid parameters.
        let mut empty_spec = base;
        empty_spec.frames = FrameCount::new(0);
        let empty = harmonic_stack(empty_spec).unwrap();
        assert_eq!(empty.channel_count(), 1);
        assert_eq!(empty.frame_count(), 0);

        empty_spec.partials = 0;
        assert_eq!(
            harmonic_stack(empty_spec),
            Err(HarmonicStackError::InvalidPartials)
        );

        for bad_freq in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -10.0, 0.0] {
            let mut spec = base;
            spec.frequency_hz = bad_freq;
            assert_eq!(
                harmonic_stack(spec),
                Err(HarmonicStackError::InvalidFrequency)
            );
        }

        let mut zero_partials = base;
        zero_partials.partials = 0;
        assert_eq!(
            harmonic_stack(zero_partials),
            Err(HarmonicStackError::InvalidPartials)
        );

        for bad_rolloff in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1e-9, -1.0] {
            let mut spec = base;
            spec.rolloff = bad_rolloff;
            assert_eq!(
                harmonic_stack(spec),
                Err(HarmonicStackError::InvalidRolloff)
            );
        }

        for bad_decay in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1e-9, -2.0] {
            let mut spec = base;
            spec.decay_rate_per_second = bad_decay;
            assert_eq!(
                harmonic_stack(spec),
                Err(HarmonicStackError::InvalidDecayRate)
            );
        }

        for bad_phase in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let mut spec = base;
            spec.phase_cycles = bad_phase;
            assert_eq!(harmonic_stack(spec), Err(HarmonicStackError::InvalidPhase));
        }
    }

    #[test]
    fn constant_frequency_control_is_byte_identical_to_fixed_harmonic_stack() {
        let spec = HarmonicStackSpec {
            frequency_hz: 731.25,
            partials: 9,
            rolloff: 1.35,
            decay_rate_per_second: 0.27,
            amplitude: Sample::from_f64(0.61).unwrap(),
            phase_cycles: 0.317,
            frames: FrameCount::new(2_048),
            sample_rate: SampleRate::new(48_000).unwrap(),
        };
        let controlled = controlled_harmonic_stack(
            &ControlSignal::constant(spec.frequency_hz).unwrap(),
            ControlledHarmonicStackSpec {
                partials: spec.partials,
                rolloff: spec.rolloff,
                decay_rate_per_second: spec.decay_rate_per_second,
                amplitude: spec.amplitude,
                phase_cycles: spec.phase_cycles,
                frames: spec.frames,
                sample_rate: spec.sample_rate,
            },
        )
        .unwrap();
        assert_eq!(controlled, harmonic_stack(spec).unwrap());
    }

    #[test]
    fn variable_frequency_integrates_one_fundamental_phase_for_all_partials() {
        let sample_rate = SampleRate::new(1_000).unwrap();
        let frequency = ControlSignal::curve(
            Envelope::new(vec![
                ControlPoint {
                    position: FramePosition::new(0),
                    value: 100.0,
                    interpolation: crate::Interpolation::Linear,
                },
                ControlPoint {
                    position: FramePosition::new(4),
                    value: 200.0,
                    interpolation: crate::Interpolation::Linear,
                },
            ])
            .unwrap(),
        );
        let spec = ControlledHarmonicStackSpec {
            partials: 2,
            rolloff: 0.8,
            decay_rate_per_second: 0.3,
            amplitude: Sample::from_f64(0.4).unwrap(),
            phase_cycles: 0.23,
            frames: FrameCount::new(12),
            sample_rate,
        };
        let audio = controlled_harmonic_stack(&frequency, spec).unwrap();
        let samples = audio.channel(0).unwrap();
        let initial_phase = spec.phase_cycles.rem_euclid(1.0);
        let mut fundamental_phase = 0.0_f64;
        for (frame, actual) in samples.iter().enumerate() {
            let position = FramePosition::new(i64::try_from(frame).unwrap());
            let frequency_hz = frequency.value_at(position);
            let elapsed = frame as f64 / f64::from(sample_rate.get());
            let expected = (1..=2)
                .map(|order| {
                    let order_f64 = order as f64;
                    let phase = (initial_phase + order_f64 * fundamental_phase).rem_euclid(1.0);
                    spec.amplitude.to_f64() / order_f64.powf(spec.rolloff)
                        * (-spec.decay_rate_per_second * order_f64 * elapsed).exp()
                        * (core::f64::consts::TAU * phase).sin()
                })
                .sum::<f64>();
            assert_eq!(*actual, Sample::from_f64(expected).unwrap());
            fundamental_phase =
                (fundamental_phase + frequency_hz / f64::from(sample_rate.get())).rem_euclid(1.0);
        }
    }

    #[test]
    fn descending_curve_keeps_shared_phase_initialization_rolloff_and_decay() {
        let sample_rate = SampleRate::new(1_000).unwrap();
        let frequency = ControlSignal::curve(
            Envelope::new(vec![
                ControlPoint {
                    position: FramePosition::new(0),
                    value: 240.0,
                    interpolation: crate::Interpolation::Linear,
                },
                ControlPoint {
                    position: FramePosition::new(8),
                    value: 80.0,
                    interpolation: crate::Interpolation::Linear,
                },
            ])
            .unwrap(),
        );
        let spec = ControlledHarmonicStackSpec {
            partials: 3,
            rolloff: 1.2,
            decay_rate_per_second: 0.7,
            amplitude: Sample::from_f64(0.35).unwrap(),
            phase_cycles: 0.41,
            frames: FrameCount::new(16),
            sample_rate,
        };
        let audio = controlled_harmonic_stack(&frequency, spec).unwrap();
        let samples = audio.channel(0).unwrap();
        let mut fundamental_phase = 0.0_f64;
        for (frame, actual) in samples.iter().enumerate() {
            let frame_position = FramePosition::new(i64::try_from(frame).unwrap());
            let frequency_hz = frequency.value_at(frame_position);
            let elapsed = frame as f64 / f64::from(sample_rate.get());
            // The active partial set is fixed from the maximum fundamental
            // (240 Hz): the third partial would reach 720 Hz, above Nyquist.
            let expected = (1..=2)
                .map(|order| {
                    let order_f64 = order as f64;
                    let phase = (spec.phase_cycles.rem_euclid(1.0) + order_f64 * fundamental_phase)
                        .rem_euclid(1.0);
                    spec.amplitude.to_f64() / order_f64.powf(spec.rolloff)
                        * (-spec.decay_rate_per_second * order_f64 * elapsed).exp()
                        * (core::f64::consts::TAU * phase).sin()
                })
                .sum::<f64>();
            assert_eq!(*actual, Sample::from_f64(expected).unwrap());
            fundamental_phase =
                (fundamental_phase + frequency_hz / f64::from(sample_rate.get())).rem_euclid(1.0);
        }
    }

    #[test]
    fn nyquist_partial_set_uses_the_whole_control_extent_and_excludes_equal_nyquist() {
        let sample_rate = SampleRate::new(48_000).unwrap();
        let frequency = ControlSignal::curve(
            Envelope::new(vec![
                ControlPoint {
                    position: FramePosition::new(0),
                    value: 1_000.0,
                    interpolation: crate::Interpolation::Linear,
                },
                ControlPoint {
                    position: FramePosition::new(8),
                    value: 12_000.0,
                    interpolation: crate::Interpolation::Linear,
                },
            ])
            .unwrap(),
        );
        let spec = ControlledHarmonicStackSpec {
            partials: 16,
            rolloff: 0.0,
            decay_rate_per_second: 0.0,
            amplitude: Sample::from_f64(0.3).unwrap(),
            phase_cycles: 0.11,
            frames: FrameCount::new(16),
            sample_rate,
        };
        let all_requested = controlled_harmonic_stack(&frequency, spec).unwrap();
        let fundamental_only = controlled_harmonic_stack(
            &frequency,
            ControlledHarmonicStackSpec {
                partials: 1,
                ..spec
            },
        )
        .unwrap();
        assert_eq!(all_requested, fundamental_only);
    }

    #[test]
    fn controlled_harmonic_stack_rejects_invalid_frequency_in_rendered_extent() {
        for invalid_frequency in [0.0, -1.0, 500.0] {
            let frequency =
                ControlSignal::samples(FramePosition::new(0), vec![100.0, invalid_frequency])
                    .unwrap();
            let result = controlled_harmonic_stack(
                &frequency,
                ControlledHarmonicStackSpec {
                    partials: 4,
                    rolloff: 1.0,
                    decay_rate_per_second: 0.0,
                    amplitude: Sample::from_f64(0.3).unwrap(),
                    phase_cycles: 0.0,
                    frames: FrameCount::new(2),
                    sample_rate: SampleRate::new(1_000).unwrap(),
                },
            );
            assert_eq!(result, Err(HarmonicStackError::InvalidFrequency));
        }
    }

    #[test]
    fn graph_node_renders_is_pure_and_caches_by_all_parameters() {
        let spec = HarmonicStackSpec {
            frames: FrameCount::new(512),
            ..base_spec()
        };
        let mut graph = AudioGraph::default();
        assert_eq!(
            graph.add_node(1, AudioOp::HarmonicStack(spec), 1, 1),
            Err(GraphError::InvalidPort)
        );
        graph
            .add_node(1, AudioOp::HarmonicStack(spec), 0, 1)
            .unwrap();
        assert_eq!(
            graph.intrinsic_reproducibility(1),
            Ok(Reproducibility::Pure)
        );
        assert_eq!(
            graph.effective_reproducibility((1, 0)),
            Ok(Reproducibility::Pure)
        );

        let uncached = graph.render((1, 0)).unwrap();
        assert_eq!(uncached.start(), FramePosition::new(0));
        assert_eq!(uncached.buffer(), &harmonic_stack(spec).unwrap());

        let mut cache = MemoryRenderCache::default();
        let cached = graph
            .render_cached((1, 0), spec.sample_rate, "native-v1", &mut cache)
            .unwrap();
        assert_eq!(*cached, *uncached);
        let again = graph
            .render_cached((1, 0), spec.sample_rate, "native-v1", &mut cache)
            .unwrap();
        assert_eq!(*again, *cached);
        assert_eq!(cache.stats().hits, 1);
        assert_eq!(cache.stats().renders, 1);

        let before_env = cache.stats().renders;
        graph
            .render_cached((1, 0), spec.sample_rate, "native-v2", &mut cache)
            .unwrap();
        assert_eq!(cache.stats().renders, before_env + 1);

        let variants = [
            HarmonicStackSpec {
                frequency_hz: 221.0,
                ..spec
            },
            HarmonicStackSpec {
                partials: 6,
                ..spec
            },
            HarmonicStackSpec {
                rolloff: 1.5,
                ..spec
            },
            HarmonicStackSpec {
                decay_rate_per_second: 2.0,
                ..spec
            },
            HarmonicStackSpec {
                amplitude: Sample::from_f64(0.2).unwrap(),
                ..spec
            },
            HarmonicStackSpec {
                phase_cycles: 0.25,
                ..spec
            },
            HarmonicStackSpec {
                frames: FrameCount::new(513),
                ..spec
            },
            HarmonicStackSpec {
                sample_rate: SampleRate::new(44_100).unwrap(),
                ..spec
            },
        ];
        for variant in variants {
            let mut g = AudioGraph::default();
            g.add_node(1, AudioOp::HarmonicStack(variant), 0, 1)
                .unwrap();
            let before = cache.stats().renders;
            let rendered = g
                .render_cached((1, 0), variant.sample_rate, "native-v1", &mut cache)
                .unwrap();
            assert_eq!(cache.stats().renders, before + 1);
            assert_ne!(*rendered, *cached);
        }

        let mut bad = spec;
        bad.partials = 0;
        let mut bad_graph = AudioGraph::default();
        bad_graph
            .add_node(1, AudioOp::HarmonicStack(bad), 0, 1)
            .unwrap();
        assert_eq!(bad_graph.render((1, 0)), Err(GraphError::RenderFailure));
    }
}
