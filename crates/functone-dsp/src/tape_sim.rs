//! Analog tape simulator effect combining wow/flutter delay modulation,
//! soft-clipping saturation, high-frequency rolloff, and tape hiss.
//!
//! Processing pipeline per channel:
//! 1. **Wow & flutter (modulated fractional delay)**: linear-interpolated
//!    fractional delay centered at `BASE_DELAY_SECONDS = 10 ms` (matching
//!    [`crate::modulated_delay`]). Delay modulation combines a `0.6 Hz` wow
//!    sine (`50%` weight), a `5.5 Hz` flutter sine (`25%` weight), and a
//!    seed-deterministic low-pass-filtered (`0.35 Hz`) SplitMix64 random drift
//!    (`25%` weight), scaled linearly by `wow_flutter_depth` up to `±3 ms`.
//!    All channels share the exact same transport modulation trajectory.
//! 2. **Tape saturation**: `tanh(x * drive)` without automatic gain
//!    compensation.
//! 3. **High-frequency rolloff**: [`crate::biquad`] (`BiquadKind::LowPass`,
//!    Butterworth `Q = 1 / sqrt(2)`) with cutoff mapped logarithmically from
//!    `brightness in [0.0, 1.0]` across `[3,000 Hz, 18,000 Hz]`
//!    (`cutoff_hz = min_hz * (max_hz / min_hz)^brightness`, clamped below
//!    `0.9 * nyquist` for low sample rates).
//! 4. **Tape hiss**: deterministic SplitMix64 white noise via
//!    [`crate::white_noise`] normalized to `[-1, 1)` and scaled linearly by
//!    `hiss_level * 0.05` (`-26 dBFS` peak at `hiss_level = 1.0`), added inside
//!    the wet path with an independent seed per channel.
//! 5. **Dry/wet mix**: `dry * (1.0 - mix) + wet * mix` (so `mix = 0.0` passes
//!    dry input untouched with no hiss).

use crate::{BiquadKind, BiquadSpec, ControlSignal, DynamicsError, biquad, white_noise};
use functone_core::{AudioBuffer, FrameCount, FramePosition, PositionedAudio, Sample, SampleRate};

/// Nominal tape-transport center delay in seconds (`10 ms`).
const BASE_DELAY_SECONDS: f64 = 0.010;
/// Peak wow/flutter delay excursion in seconds at `wow_flutter_depth = 1.0` (`±3 ms`).
const MAX_EXCURSION_SECONDS: f64 = 0.003;
/// Wow LFO frequency in Hz.
const WOW_RATE_HZ: f64 = 0.6;
/// Flutter LFO frequency in Hz.
const FLUTTER_RATE_HZ: f64 = 5.5;
/// One-pole smoothing cutoff in Hz for the random transport drift.
const DRIFT_CUTOFF_HZ: f64 = 0.35;
/// Minimum low-pass cutoff frequency in Hz (`brightness = 0.0`).
const BRIGHTNESS_MIN_HZ: f64 = 3_000.0;
/// Maximum low-pass cutoff frequency in Hz (`brightness = 1.0`).
const BRIGHTNESS_MAX_HZ: f64 = 18_000.0;
/// Peak tape-hiss linear amplitude at `hiss_level = 1.0` (`-26 dBFS`).
const MAX_HISS_AMPLITUDE: f64 = 0.05;

/// Parameters for a multichannel analog tape simulator effect.
///
/// Output frame count matches `input.frame_count()`. Channels are processed
/// independently while sharing the same wow/flutter transport modulation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TapeSimSpec {
    /// Pre-saturation gain (`>= 0.0`). Saturation applies `tanh(x * drive)`
    /// without automatic level compensation.
    pub drive: f64,
    /// Wow/flutter modulation depth in `[0.0, 1.0]`, mapped linearly to
    /// `±3 ms` maximum delay excursion around the `10 ms` center delay.
    pub wow_flutter_depth: f64,
    /// High-frequency rolloff control in `[0.0, 1.0]`, mapped logarithmically
    /// to low-pass cutoff `[3,000 Hz, 18,000 Hz]`.
    pub brightness: f64,
    /// Wet-path tape hiss level in `[0.0, 1.0]`, mapped linearly to peak
    /// white-noise amplitude `[0.0, 0.05]`.
    pub hiss_level: f64,
    /// Dry/wet mix in `[0.0, 1.0]` (`dry * (1.0 - mix) + wet * mix`, with hiss
    /// included in `wet`).
    pub mix: f64,
    /// Explicit SplitMix64 seed governing wow/flutter initial phases, random
    /// transport drift, and per-channel tape hiss.
    pub seed: u64,
    /// Explicit sample rate.
    pub sample_rate: SampleRate,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TapeSimError {
    InvalidDrive,
    InvalidWowFlutterDepth,
    InvalidBrightness,
    InvalidHissLevel,
    InvalidMix,
    NonFinite,
    Allocation,
}

impl core::fmt::Display for TapeSimError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for TapeSimError {}

fn next_splitmix64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut word = *state;
    word = (word ^ (word >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    word = (word ^ (word >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    word ^= word >> 31;
    word
}

fn next_unit(state: &mut u64) -> f64 {
    (next_splitmix64(state) >> 11) as f64 * (1.0 / ((1_u64 << 53) as f64))
}

/// Applies analog tape simulation (wow/flutter, `tanh` saturation, low-pass
/// rolloff, wet-path hiss, and dry/wet mix) to `input`.
///
/// Output channel count and frame count match `input`. Channels share the
/// wow/flutter tape transport modulation while maintaining independent delay
/// lines, filters, and hiss streams. Floating-point modulation, filtering, and
/// saturation classify this operation as `Pure`. Each output sample is
/// quantized once to signed Q4.28 using ties-to-even rounding and saturation.
pub fn tape_sim(input: &AudioBuffer, spec: TapeSimSpec) -> Result<AudioBuffer, TapeSimError> {
    if !spec.drive.is_finite() || spec.drive < 0.0 {
        return Err(TapeSimError::InvalidDrive);
    }
    if !spec.wow_flutter_depth.is_finite() || !(0.0..=1.0).contains(&spec.wow_flutter_depth) {
        return Err(TapeSimError::InvalidWowFlutterDepth);
    }
    if !spec.brightness.is_finite() || !(0.0..=1.0).contains(&spec.brightness) {
        return Err(TapeSimError::InvalidBrightness);
    }
    if !spec.hiss_level.is_finite() || !(0.0..=1.0).contains(&spec.hiss_level) {
        return Err(TapeSimError::InvalidHissLevel);
    }
    if !spec.mix.is_finite() || !(0.0..=1.0).contains(&spec.mix) {
        return Err(TapeSimError::InvalidMix);
    }

    let channel_count = input.channel_count();
    let frames = input.frame_count();
    if frames == 0 {
        return AudioBuffer::silence(channel_count, 0).map_err(|_| TapeSimError::Allocation);
    }

    let rate = spec.sample_rate.get() as f64;
    let base_samples = (BASE_DELAY_SECONDS * rate).max(4.0);
    let max_excursion_samples = (MAX_EXCURSION_SECONDS * rate).min(base_samples - 1.0);
    let excursion_samples = max_excursion_samples * spec.wow_flutter_depth;
    let min_delay_samples = base_samples - excursion_samples;
    let max_delay_samples = base_samples + excursion_samples;

    let max_int_delay_f = max_delay_samples.floor();
    if !max_int_delay_f.is_finite() || max_int_delay_f > usize::MAX as f64 {
        return Err(TapeSimError::Allocation);
    }
    let max_int_delay = max_int_delay_f as usize;
    let ring_len = max_int_delay
        .checked_add(2)
        .ok_or(TapeSimError::Allocation)?;

    // Build shared tape-transport delay trajectory (wow + flutter + smooth random drift).
    let mut prng = spec.seed;
    let wow_phase_0 = next_unit(&mut prng);
    let flutter_phase_0 = next_unit(&mut prng);
    let drift_coeff = (-core::f64::consts::TAU * DRIFT_CUTOFF_HZ / rate).exp();
    let drift_step = 1.0 - drift_coeff;
    let drift_norm = ((1.0 + drift_coeff) / drift_step.max(1e-12)).sqrt();

    let mut delay_curve = Vec::new();
    delay_curve
        .try_reserve_exact(frames)
        .map_err(|_| TapeSimError::Allocation)?;
    let mut drift_state = 0.0_f64;

    for n in 0..frames {
        let delay = if spec.wow_flutter_depth == 0.0 {
            base_samples
        } else {
            let t = n as f64 / rate;
            let wow =
                (core::f64::consts::TAU * (wow_phase_0 + WOW_RATE_HZ * t).rem_euclid(1.0)).sin();
            let flutter = (core::f64::consts::TAU
                * (flutter_phase_0 + FLUTTER_RATE_HZ * t).rem_euclid(1.0))
            .sin();
            let white = 2.0 * next_unit(&mut prng) - 1.0;
            drift_state = drift_coeff * drift_state + drift_step * white;
            let drift = (drift_state * drift_norm).tanh();
            let mod_val = 0.50 * wow + 0.25 * flutter + 0.25 * drift;
            (base_samples + excursion_samples * mod_val).clamp(min_delay_samples, max_delay_samples)
        };
        delay_curve.push(delay);
    }

    // Stage 1 & 2: wow/flutter fractional delay + tanh saturation per channel.
    let mut ring = Vec::new();
    ring.try_reserve_exact(ring_len)
        .map_err(|_| TapeSimError::Allocation)?;
    ring.resize(ring_len, 0.0_f64);

    let mut saturated_channels = Vec::new();
    saturated_channels
        .try_reserve_exact(channel_count)
        .map_err(|_| TapeSimError::Allocation)?;

    for channel_index in 0..channel_count {
        let source = input
            .channel(channel_index)
            .ok_or(TapeSimError::Allocation)?;
        let mut sat_ch = Vec::new();
        sat_ch
            .try_reserve_exact(frames)
            .map_err(|_| TapeSimError::Allocation)?;

        ring.fill(0.0_f64);
        let mut write_idx = 0_usize;

        for (&sample, &delay_samples) in source.iter().zip(&delay_curve) {
            let int_delay_f = delay_samples.floor();
            let int_delay = (int_delay_f as usize).min(max_int_delay);
            let frac = (delay_samples - int_delay_f).clamp(0.0, 1.0);

            let idx_0 = if write_idx >= int_delay {
                write_idx - int_delay
            } else {
                write_idx + (ring_len - int_delay)
            };
            let idx_1 = if idx_0 > 0 { idx_0 - 1 } else { ring_len - 1 };

            let delayed = (1.0 - frac) * ring[idx_0] + frac * ring[idx_1];
            ring[write_idx] = sample.to_f64();
            write_idx = if write_idx + 1 < ring_len {
                write_idx + 1
            } else {
                0
            };

            let driven = delayed * spec.drive;
            if !driven.is_finite() {
                return Err(TapeSimError::NonFinite);
            }
            let shaped = driven.tanh();
            let quantized = Sample::from_f64(shaped).ok_or(TapeSimError::NonFinite)?;
            sat_ch.push(quantized);
        }

        saturated_channels.push(sat_ch);
    }

    // Stage 3: high-frequency rolloff via existing Biquad (LowPass).
    let nyquist = rate / 2.0;
    let max_hz = BRIGHTNESS_MAX_HZ.min(nyquist * 0.9);
    let min_hz = BRIGHTNESS_MIN_HZ.min(max_hz * 0.5);
    let cutoff_hz = min_hz * (max_hz / min_hz).powf(spec.brightness);

    let freq_ctrl = ControlSignal::constant(cutoff_hz).map_err(|_| TapeSimError::NonFinite)?;
    let q_ctrl = ControlSignal::constant(core::f64::consts::FRAC_1_SQRT_2)
        .map_err(|_| TapeSimError::NonFinite)?;
    let gain_ctrl = ControlSignal::constant(0.0).map_err(|_| TapeSimError::NonFinite)?;
    let slope_ctrl = ControlSignal::constant(1.0).map_err(|_| TapeSimError::NonFinite)?;

    let sat_buf =
        AudioBuffer::from_channels(saturated_channels).map_err(|_| TapeSimError::Allocation)?;
    let sat_pos =
        PositionedAudio::new(FramePosition::new(0), sat_buf).ok_or(TapeSimError::Allocation)?;
    let rolled_pos = biquad(
        &sat_pos,
        &freq_ctrl,
        &q_ctrl,
        &gain_ctrl,
        &slope_ctrl,
        BiquadSpec {
            kind: BiquadKind::LowPass,
            sample_rate: spec.sample_rate,
        },
    )
    .map_err(|err| match err {
        DynamicsError::InvalidParameter => TapeSimError::InvalidBrightness,
        DynamicsError::NonFinite => TapeSimError::NonFinite,
        DynamicsError::PositionOverflow | DynamicsError::Allocation => TapeSimError::Allocation,
    })?;
    let rolled_buf = rolled_pos.buffer();

    // Stage 4 & 5: add SplitMix64 tape hiss in wet path + dry/wet mix.
    let dry_gain = 1.0 - spec.mix;
    let wet_gain = spec.mix;
    let hiss_amp = spec.hiss_level * MAX_HISS_AMPLITUDE;
    // `white_noise` spans full signed i32 range => `Sample::to_f64()` spans [-8.0, 8.0).
    let hiss_scale = hiss_amp / 8.0;
    let frame_count = FrameCount::new(frames as u64);

    let mut out_channels = Vec::new();
    out_channels
        .try_reserve_exact(channel_count)
        .map_err(|_| TapeSimError::Allocation)?;

    for channel_index in 0..channel_count {
        let dry_src = input
            .channel(channel_index)
            .ok_or(TapeSimError::Allocation)?;
        let wet_src = rolled_buf
            .channel(channel_index)
            .ok_or(TapeSimError::Allocation)?;

        let hiss_buf = if hiss_amp > 0.0 {
            let mut ch_seed_state = spec
                .seed
                .wrapping_add((channel_index as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15))
                ^ 0xA5A5_5A5A_1234_5678;
            let ch_seed = next_splitmix64(&mut ch_seed_state);
            Some(white_noise(ch_seed, frame_count).map_err(|_| TapeSimError::Allocation)?)
        } else {
            None
        };
        let hiss_ch = hiss_buf.as_ref().and_then(|b| b.channel(0));

        let mut out_ch = Vec::new();
        out_ch
            .try_reserve_exact(frames)
            .map_err(|_| TapeSimError::Allocation)?;

        for n in 0..frames {
            let dry = dry_src[n].to_f64();
            let hiss = hiss_ch.map_or(0.0, |h| h[n].to_f64() * hiss_scale);
            let wet = wet_src[n].to_f64() + hiss;
            let value = dry_gain * dry + wet_gain * wet;
            if !wet.is_finite() || !value.is_finite() {
                return Err(TapeSimError::NonFinite);
            }
            let quantized = Sample::from_f64(value).ok_or(TapeSimError::NonFinite)?;
            out_ch.push(quantized);
        }

        out_channels.push(out_ch);
    }

    AudioBuffer::from_channels(out_channels).map_err(|_| TapeSimError::Allocation)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{AnalysisWindow, Measurement, level_statistics, spectrum};
    use crate::{
        AudioGraph, AudioOp, GraphError, MemoryRenderCache, Reproducibility, SineSpec, sine,
    };
    use functone_core::FrameRange;
    use std::sync::Arc;

    fn sample_rate() -> SampleRate {
        SampleRate::new(48_000).unwrap()
    }

    fn base_spec() -> TapeSimSpec {
        TapeSimSpec {
            drive: 2.0,
            wow_flutter_depth: 0.4,
            brightness: 0.7,
            hiss_level: 0.2,
            mix: 1.0,
            seed: 42,
            sample_rate: sample_rate(),
        }
    }

    fn rising_zero_crossing_intervals(samples: &[Sample]) -> Vec<f64> {
        let mut crossings = Vec::new();
        for (i, pair) in samples.windows(2).enumerate() {
            let a = pair[0].to_f64();
            let b = pair[1].to_f64();
            if a <= 0.0 && b > 0.0 {
                let frac = -a / (b - a);
                crossings.push(i as f64 + frac);
            }
        }
        crossings.windows(2).map(|w| w[1] - w[0]).collect()
    }

    #[test]
    fn same_seed_matches_bit_for_bit_and_different_seed_differs() {
        let rate = sample_rate();
        let input = sine(SineSpec {
            frequency_hz: 440.0,
            amplitude: Sample::from_f64(0.6).unwrap(),
            frames: FrameCount::new(8_000),
            sample_rate: rate,
            phase_cycles: 0.0,
        })
        .unwrap();

        let spec = base_spec();
        let first = tape_sim(&input, spec).unwrap();
        let second = tape_sim(&input, spec).unwrap();
        assert_eq!(first, second);

        let different = tape_sim(&input, TapeSimSpec { seed: 43, ..spec }).unwrap();
        assert_ne!(first, different);

        // Changing seed also alters wow/flutter trajectory even when hiss_level = 0.
        let no_hiss_a = tape_sim(
            &input,
            TapeSimSpec {
                hiss_level: 0.0,
                ..spec
            },
        )
        .unwrap();
        let no_hiss_b = tape_sim(
            &input,
            TapeSimSpec {
                hiss_level: 0.0,
                seed: 43,
                ..spec
            },
        )
        .unwrap();
        assert_ne!(no_hiss_a, no_hiss_b);
    }

    #[test]
    fn wow_flutter_varies_instantaneous_frequency_and_zero_depth_keeps_it_steady() {
        let rate = sample_rate();
        let frames = 48_000_u64;
        let input = sine(SineSpec {
            frequency_hz: 440.0,
            amplitude: Sample::from_f64(0.6).unwrap(),
            frames: FrameCount::new(frames),
            sample_rate: rate,
            phase_cycles: 0.0,
        })
        .unwrap();

        let steady_out = tape_sim(
            &input,
            TapeSimSpec {
                drive: 1.0,
                wow_flutter_depth: 0.0,
                brightness: 1.0,
                hiss_level: 0.0,
                mix: 1.0,
                seed: 7,
                sample_rate: rate,
            },
        )
        .unwrap();
        let steady_intervals =
            rising_zero_crossing_intervals(&steady_out.channel(0).unwrap()[4_000..44_000]);
        let steady_min = steady_intervals
            .iter()
            .copied()
            .fold(f64::INFINITY, f64::min);
        let steady_max = steady_intervals
            .iter()
            .copied()
            .fold(f64::NEG_INFINITY, f64::max);
        assert!(
            (steady_max - steady_min) < 0.05,
            "expected constant zero-crossing intervals at depth=0: spread={}",
            steady_max - steady_min
        );

        let mod_out = tape_sim(
            &input,
            TapeSimSpec {
                drive: 1.0,
                wow_flutter_depth: 1.0,
                brightness: 1.0,
                hiss_level: 0.0,
                mix: 1.0,
                seed: 7,
                sample_rate: rate,
            },
        )
        .unwrap();
        let mod_intervals =
            rising_zero_crossing_intervals(&mod_out.channel(0).unwrap()[4_000..44_000]);
        let mod_min = mod_intervals.iter().copied().fold(f64::INFINITY, f64::min);
        let mod_max = mod_intervals
            .iter()
            .copied()
            .fold(f64::NEG_INFINITY, f64::max);
        assert!(
            (mod_max - mod_min) > 1.0,
            "expected measurable period variation from wow/flutter: spread={}",
            mod_max - mod_min
        );

        // Stereo shared transport: identical stereo channels with hiss=0 match bit-for-bit.
        let stereo_same = AudioBuffer::from_channels(vec![
            input.channel(0).unwrap()[..4_096].to_vec(),
            input.channel(0).unwrap()[..4_096].to_vec(),
        ])
        .unwrap();
        let stereo_out = tape_sim(
            &stereo_same,
            TapeSimSpec {
                hiss_level: 0.0,
                ..base_spec()
            },
        )
        .unwrap();
        assert_eq!(
            stereo_out.channel(0).unwrap(),
            stereo_out.channel(1).unwrap()
        );
    }

    #[test]
    fn hiss_on_silence_respects_hiss_level_and_mix() {
        let rate = sample_rate();
        let silent = AudioBuffer::silence(2, 4_096).unwrap();

        // hiss_level = 0 on silent input produces exact silence.
        let no_hiss = tape_sim(
            &silent,
            TapeSimSpec {
                hiss_level: 0.0,
                mix: 1.0,
                ..base_spec()
            },
        )
        .unwrap();
        assert_eq!(no_hiss, silent);

        // hiss_level > 0 with mix = 0 also produces exact silence (hiss is in wet path).
        let dry_only = tape_sim(
            &silent,
            TapeSimSpec {
                hiss_level: 0.8,
                mix: 0.0,
                ..base_spec()
            },
        )
        .unwrap();
        assert_eq!(dry_only, silent);

        // hiss_level > 0 with mix > 0 outputs audible finite hiss only.
        let hiss_only = tape_sim(
            &silent,
            TapeSimSpec {
                hiss_level: 0.5,
                mix: 1.0,
                ..base_spec()
            },
        )
        .unwrap();
        assert_eq!(hiss_only.channel_count(), 2);
        assert_eq!(hiss_only.frame_count(), 4_096);
        let stats = level_statistics(
            &PositionedAudio::new(FramePosition::new(0), hiss_only.clone()).unwrap(),
            None,
        )
        .unwrap();
        for ch_stats in stats.channels.iter() {
            match ch_stats.rms_linear {
                Measurement::Finite(rms) => assert!(rms > 1e-3 && rms < 0.05),
                other => panic!("expected finite hiss RMS, got {other:?}"),
            }
        }
        // Stereo channels get independent hiss streams.
        assert_ne!(hiss_only.channel(0).unwrap(), hiss_only.channel(1).unwrap());

        // Non-silent stereo with mix = 0 returns exact dry input.
        let tone = sine(SineSpec {
            frequency_hz: 440.0,
            amplitude: Sample::from_f64(0.5).unwrap(),
            frames: FrameCount::new(512),
            sample_rate: rate,
            phase_cycles: 0.0,
        })
        .unwrap();
        let dry_tone = tape_sim(
            &tone,
            TapeSimSpec {
                mix: 0.0,
                ..base_spec()
            },
        )
        .unwrap();
        assert_eq!(dry_tone, tone);
    }

    #[test]
    fn higher_drive_increases_harmonics_and_brightness_controls_highs() {
        let rate = sample_rate();
        let fft_size = 16_384;
        let input = sine(SineSpec {
            frequency_hz: 440.0,
            amplitude: Sample::from_f64(0.7).unwrap(),
            frames: FrameCount::new(24_576),
            sample_rate: rate,
            phase_cycles: 0.0,
        })
        .unwrap();
        let range = FrameRange::new(
            FramePosition::new(4_096),
            FramePosition::new(4_096 + fft_size as i64),
        )
        .unwrap();
        let bin_hz = rate.get() as f64 / fft_size as f64;

        let harmonic_ratio = |drive, brightness| {
            let out = tape_sim(
                &input,
                TapeSimSpec {
                    drive,
                    wow_flutter_depth: 0.0,
                    brightness,
                    hiss_level: 0.0,
                    mix: 1.0,
                    seed: 1,
                    sample_rate: rate,
                },
            )
            .unwrap();
            let audio = PositionedAudio::new(FramePosition::new(0), out).unwrap();
            let spec_data = spectrum(
                &audio,
                rate,
                0,
                Some(range),
                fft_size,
                AnalysisWindow::PeriodicHann,
            )
            .unwrap();
            let f1_bin = (440.0 / bin_hz).round() as usize;
            let f3_bin = (1_320.0 / bin_hz).round() as usize;
            let f5_bin = (2_200.0 / bin_hz).round() as usize;
            let band_e = |center: usize| -> f64 {
                spec_data.magnitudes[center - 3..=center + 3]
                    .iter()
                    .map(|m| m * m)
                    .sum()
            };
            let high_e: f64 = spec_data.magnitudes[(4_500.0 / bin_hz) as usize..]
                .iter()
                .map(|m| m * m)
                .sum();
            ((band_e(f3_bin) + band_e(f5_bin)) / band_e(f1_bin), high_e)
        };

        let (low_thd, _) = harmonic_ratio(0.5, 1.0);
        let (high_thd, bright_high_e) = harmonic_ratio(6.0, 1.0);
        let (_, dark_high_e) = harmonic_ratio(6.0, 0.0);

        assert!(
            high_thd > low_thd * 10.0,
            "expected higher drive to add odd harmonics: high={high_thd}, low={low_thd}"
        );
        assert!(
            bright_high_e > dark_high_e * 3.0,
            "expected higher brightness to preserve more highs: bright={bright_high_e}, dark={dark_high_e}"
        );
    }

    #[test]
    fn preserves_frame_count_and_rejects_invalid_parameters() {
        let valid = base_spec();

        for frames in [0_usize, 1, 63, 2_048] {
            let buf = AudioBuffer::silence(2, frames).unwrap();
            let out = tape_sim(&buf, valid).unwrap();
            assert_eq!(out.channel_count(), 2);
            assert_eq!(out.frame_count(), frames);
        }

        let input = AudioBuffer::from_channels(vec![vec![Sample::ONE; 64]]).unwrap();
        let empty = AudioBuffer::silence(1, 0).unwrap();

        for bad_drive in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1e-9, -1.0] {
            let spec = TapeSimSpec {
                drive: bad_drive,
                ..valid
            };
            assert_eq!(tape_sim(&input, spec), Err(TapeSimError::InvalidDrive));
            assert_eq!(tape_sim(&empty, spec), Err(TapeSimError::InvalidDrive));
        }

        for bad_unit in [
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            -1e-9,
            1.0 + 1e-9,
        ] {
            assert_eq!(
                tape_sim(
                    &input,
                    TapeSimSpec {
                        wow_flutter_depth: bad_unit,
                        ..valid
                    }
                ),
                Err(TapeSimError::InvalidWowFlutterDepth)
            );
            assert_eq!(
                tape_sim(
                    &input,
                    TapeSimSpec {
                        brightness: bad_unit,
                        ..valid
                    }
                ),
                Err(TapeSimError::InvalidBrightness)
            );
            assert_eq!(
                tape_sim(
                    &input,
                    TapeSimSpec {
                        hiss_level: bad_unit,
                        ..valid
                    }
                ),
                Err(TapeSimError::InvalidHissLevel)
            );
            assert_eq!(
                tape_sim(
                    &input,
                    TapeSimSpec {
                        mix: bad_unit,
                        ..valid
                    }
                ),
                Err(TapeSimError::InvalidMix)
            );
        }
    }

    #[test]
    fn graph_node_preserves_position_is_pure_and_caches_by_all_parameters() {
        let rate = sample_rate();
        let tone = sine(SineSpec {
            frequency_hz: 440.0,
            amplitude: Sample::from_f64(0.6).unwrap(),
            frames: FrameCount::new(2_048),
            sample_rate: rate,
            phase_cycles: 0.0,
        })
        .unwrap();
        let source = Arc::new(PositionedAudio::new(FramePosition::new(-11), tone).unwrap());
        let spec = base_spec();

        let mut graph = AudioGraph::default();
        assert_eq!(
            graph.add_node(2, AudioOp::TapeSim(spec), 0, 1),
            Err(GraphError::InvalidPort)
        );
        assert_eq!(
            graph.add_node(2, AudioOp::TapeSim(spec), 2, 1),
            Err(GraphError::InvalidPort)
        );
        graph
            .add_node(1, AudioOp::Source(source.clone()), 0, 1)
            .unwrap();
        graph.add_node(2, AudioOp::TapeSim(spec), 1, 1).unwrap();
        graph.connect(1, 0, 2, 0).unwrap();

        assert_eq!(
            graph.intrinsic_reproducibility(2),
            Ok(Reproducibility::Pure)
        );
        assert_eq!(
            graph.effective_reproducibility((2, 0)),
            Ok(Reproducibility::Pure)
        );

        let uncached = graph.render((2, 0)).unwrap();
        assert_eq!(uncached.start(), FramePosition::new(-11));
        assert_eq!(uncached.buffer(), &tape_sim(source.buffer(), spec).unwrap());

        let mut cache = MemoryRenderCache::default();
        let cached = graph
            .render_cached((2, 0), rate, "native-v1", &mut cache)
            .unwrap();
        assert_eq!(*cached, *uncached);
        let again = graph
            .render_cached((2, 0), rate, "native-v1", &mut cache)
            .unwrap();
        assert_eq!(*again, *cached);
        assert_eq!(cache.stats().hits, 2);
        assert_eq!(cache.stats().renders, 2);

        let before_env = cache.stats().renders;
        graph
            .render_cached((2, 0), rate, "native-v2", &mut cache)
            .unwrap();
        assert_eq!(cache.stats().renders, before_env + 1);

        let variants = [
            TapeSimSpec { drive: 5.0, ..spec },
            TapeSimSpec {
                wow_flutter_depth: 0.9,
                ..spec
            },
            TapeSimSpec {
                brightness: 0.2,
                ..spec
            },
            TapeSimSpec {
                hiss_level: 0.6,
                ..spec
            },
            TapeSimSpec { mix: 0.5, ..spec },
            TapeSimSpec { seed: 99, ..spec },
            TapeSimSpec {
                sample_rate: SampleRate::new(44_100).unwrap(),
                ..spec
            },
        ];
        for variant in variants {
            let mut g = AudioGraph::default();
            g.add_node(1, AudioOp::Source(source.clone()), 0, 1)
                .unwrap();
            g.add_node(2, AudioOp::TapeSim(variant), 1, 1).unwrap();
            g.connect(1, 0, 2, 0).unwrap();
            let before = cache.stats().renders;
            let rendered = g
                .render_cached((2, 0), variant.sample_rate, "native-v1", &mut cache)
                .unwrap();
            assert!(cache.stats().renders > before);
            assert_ne!(*rendered, *cached);
        }

        let mut bad_graph = AudioGraph::default();
        bad_graph
            .add_node(1, AudioOp::Source(source), 0, 1)
            .unwrap();
        bad_graph
            .add_node(
                2,
                AudioOp::TapeSim(TapeSimSpec {
                    drive: -1.0,
                    ..spec
                }),
                1,
                1,
            )
            .unwrap();
        bad_graph.connect(1, 0, 2, 0).unwrap();
        assert_eq!(bad_graph.render((2, 0)), Err(GraphError::RenderFailure));
    }
}
