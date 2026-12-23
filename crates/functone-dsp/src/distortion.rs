//! Oversampled nonlinear distortion effect with sinc interpolation and tone control.
//!
//! Processing pipeline per channel:
//! 1. **Windowed-sinc upsampling** by `oversample_factor` (`1`, `2`, `4`, or `8`).
//! 2. **Drive and waveshaping** using the exact same odd transfer curves as
//!    [`crate::waveshaper`] (`WaveshaperKind::Tanh`, `HardClip`, `Cubic`):
//!    - `Tanh`: `tanh(x)`
//!    - `HardClip`: `x.clamp(-1.0, 1.0)`
//!    - `Cubic`: `x - x^3 / 3` on `[-1.0, 1.0]`, clamped to `±2/3` outside
//! 3. **Post-shaping tone low-pass** via [`crate::biquad`] (`BiquadKind::LowPass`,
//!    Butterworth `Q = 1 / sqrt(2)`) at the oversampled rate, with cutoff mapped
//!    logarithmically from `tone in [0.0, 1.0]`:
//!    `cutoff_hz = min_hz * (max_hz / min_hz)^tone`, where `min_hz = 1,000 Hz`
//!    and `max_hz = 18,000 Hz` (clamped below `0.9 * oversampled_nyquist` for
//!    low sample rates).
//! 4. **Windowed-sinc anti-aliasing downsampling** back to `sample_rate`.
//! 5. **Dry/wet mix**: `dry * (1.0 - mix) + wet * mix`.
//!
//! # Oversampling filter specification
//!
//! When `oversample_factor > 1`, both upsampling (polyphase) and downsampling
//! use a symmetric zero-phase FIR low-pass kernel spanning `24` base-rate zero
//! crossings on each side (`48 * oversample_factor + 1` oversampled taps:
//! 97 taps at 2×, 193 at 4×, 385 at 8×), weighted by a 4-term Blackman-Harris
//! window (`-92 dB` sidelobes) with normalized cutoff `0.46 * sample_rate`.
//! Symmetry around each output frame yields exact zero group delay between dry
//! and wet paths.

use crate::{BiquadKind, BiquadSpec, ControlSignal, DynamicsError, WaveshaperKind, biquad};
use functone_core::{AudioBuffer, FramePosition, PositionedAudio, Sample, SampleRate};

/// Half-width of the windowed-sinc kernel in base-rate samples.
const SINC_HALF_CROSSINGS: usize = 24;
/// Normalized low-pass cutoff as a fraction of the base sample rate (`< 0.5`).
const SINC_CUTOFF_RATIO: f64 = 0.46;
/// Minimum tone low-pass cutoff frequency in Hz (`tone = 0.0`).
const TONE_MIN_HZ: f64 = 1_000.0;
/// Maximum tone low-pass cutoff frequency in Hz (`tone = 1.0`).
const TONE_MAX_HZ: f64 = 18_000.0;
/// Combined payload ceiling for the shaped and tone-filtered oversampled
/// buffers. At 128 MiB this keeps one Drive node's auxiliary PCM allocation
/// bounded independently of the Project's ordinary channel-frame budget.
pub const MAX_DISTORTION_AUXILIARY_BYTES: u64 = 128 * 1024 * 1024;
const DISTORTION_OVERSAMPLED_BUFFER_COUNT: u64 = 2;

/// Checked dimensions for the two simultaneously live oversampled PCM buffers
/// and the small windowed-sinc kernels used by [`distortion`]. These auxiliary
/// bytes are distinct from ordinary graph PCM channel-frame accounting.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DistortionBufferPlan {
    pub oversampled_sample_rate: SampleRate,
    pub oversampled_frames_per_channel: usize,
    pub oversampled_samples_per_buffer: u64,
    pub oversampled_buffer_count: u64,
    pub oversampled_pcm_bytes: u64,
    pub kernel_f64_values: u64,
    pub kernel_metadata_bytes: u64,
    pub kernel_bytes: u64,
    pub auxiliary_bytes: u64,
}

/// Parameters for a multichannel oversampled distortion effect.
///
/// Reuses [`WaveshaperKind`] (`Tanh`, `HardClip`, `Cubic`) with the exact same
/// shaping curve equations as [`crate::waveshaper`]. Output frame count always
/// matches `input.frame_count()`, and channels are processed independently.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DistortionSpec {
    /// Nonlinear shaping curve (`Tanh`, `HardClip`, or `Cubic`).
    pub kind: WaveshaperKind,
    /// Pre-shaping input gain (finite, `>= 0.0`).
    pub drive: f64,
    /// Post-shaping low-pass tone control in `[0.0, 1.0]` mapped logarithmically
    /// across `[1,000 Hz, 18,000 Hz]`.
    pub tone: f64,
    /// Dry/wet mix in `[0.0, 1.0]` (`dry * (1.0 - mix) + wet * mix`).
    pub mix: f64,
    /// Sinc oversampling factor: must be `1`, `2`, `4`, or `8`.
    pub oversample_factor: usize,
    /// Explicit base sample rate.
    pub sample_rate: SampleRate,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DistortionError {
    InvalidDrive,
    InvalidTone,
    InvalidMix,
    InvalidOversampleFactor,
    NonFinite,
    Allocation,
}

impl core::fmt::Display for DistortionError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for DistortionError {}

/// Matches [`crate::waveshaper`]'s exact odd transfer curves.
fn shape(kind: WaveshaperKind, x: f64) -> f64 {
    match kind {
        WaveshaperKind::Tanh => x.tanh(),
        WaveshaperKind::HardClip => x.clamp(-1.0, 1.0),
        WaveshaperKind::Cubic => {
            if x <= -1.0 {
                -2.0 / 3.0
            } else if x >= 1.0 {
                2.0 / 3.0
            } else {
                x - (x * x * x) / 3.0
            }
        }
    }
}

/// Validates a distortion configuration and reports the checked auxiliary
/// allocation dimensions used by the current renderer.
pub fn distortion_buffer_plan(
    spec: DistortionSpec,
    input_frames: usize,
    input_channels: usize,
) -> Result<DistortionBufferPlan, DistortionError> {
    if !spec.drive.is_finite() || spec.drive < 0.0 {
        return Err(DistortionError::InvalidDrive);
    }
    if !spec.tone.is_finite() || !(0.0..=1.0).contains(&spec.tone) {
        return Err(DistortionError::InvalidTone);
    }
    if !spec.mix.is_finite() || !(0.0..=1.0).contains(&spec.mix) {
        return Err(DistortionError::InvalidMix);
    }
    if !matches!(spec.oversample_factor, 1 | 2 | 4 | 8) {
        return Err(DistortionError::InvalidOversampleFactor);
    }

    let factor_u32 =
        u32::try_from(spec.oversample_factor).map_err(|_| DistortionError::Allocation)?;
    let oversampled_rate = spec
        .sample_rate
        .get()
        .checked_mul(factor_u32)
        .ok_or(DistortionError::Allocation)?;
    let oversampled_sample_rate =
        SampleRate::new(oversampled_rate).ok_or(DistortionError::Allocation)?;
    let oversampled_frames_per_channel = input_frames
        .checked_mul(spec.oversample_factor)
        .ok_or(DistortionError::Allocation)?;
    let max_isize = isize::MAX as usize;
    if input_frames > max_isize || oversampled_frames_per_channel > max_isize {
        return Err(DistortionError::Allocation);
    }

    let (oversampled_buffer_count, oversampled_samples_per_buffer, oversampled_pcm_bytes) =
        if input_frames == 0 || input_channels == 0 {
            (0, 0, 0)
        } else {
            let samples = input_channels
                .checked_mul(oversampled_frames_per_channel)
                .ok_or(DistortionError::Allocation)?;
            let samples_u64 = u64::try_from(samples).map_err(|_| DistortionError::Allocation)?;
            let all_samples = samples_u64
                .checked_mul(DISTORTION_OVERSAMPLED_BUFFER_COUNT)
                .ok_or(DistortionError::Allocation)?;
            let pcm_bytes = all_samples
                .checked_mul(
                    u64::try_from(core::mem::size_of::<Sample>())
                        .map_err(|_| DistortionError::Allocation)?,
                )
                .ok_or(DistortionError::Allocation)?;
            if pcm_bytes > isize::MAX as u64 {
                return Err(DistortionError::Allocation);
            }
            (DISTORTION_OVERSAMPLED_BUFFER_COUNT, samples_u64, pcm_bytes)
        };

    let kernel_f64_values =
        if spec.oversample_factor == 1 || input_frames == 0 || input_channels == 0 {
            0
        } else {
            let factor =
                u64::try_from(spec.oversample_factor).map_err(|_| DistortionError::Allocation)?;
            let decimation = 48_u64
                .checked_mul(factor)
                .and_then(|value| value.checked_add(1))
                .ok_or(DistortionError::Allocation)?;
            let polyphase = factor.checked_mul(49).ok_or(DistortionError::Allocation)?;
            decimation
                .checked_add(polyphase)
                .ok_or(DistortionError::Allocation)?
        };
    let kernel_bytes = kernel_f64_values
        .checked_mul(
            u64::try_from(core::mem::size_of::<f64>()).map_err(|_| DistortionError::Allocation)?,
        )
        .ok_or(DistortionError::Allocation)?;
    let kernel_metadata_bytes = if kernel_f64_values == 0 {
        0
    } else {
        u64::try_from(spec.oversample_factor)
            .map_err(|_| DistortionError::Allocation)?
            .checked_mul(
                u64::try_from(core::mem::size_of::<Vec<f64>>())
                    .map_err(|_| DistortionError::Allocation)?,
            )
            .ok_or(DistortionError::Allocation)?
    };
    let kernel_bytes = kernel_bytes
        .checked_add(kernel_metadata_bytes)
        .ok_or(DistortionError::Allocation)?;
    let auxiliary_bytes = oversampled_pcm_bytes
        .checked_add(kernel_bytes)
        .ok_or(DistortionError::Allocation)?;
    if auxiliary_bytes > MAX_DISTORTION_AUXILIARY_BYTES {
        return Err(DistortionError::Allocation);
    }

    Ok(DistortionBufferPlan {
        oversampled_sample_rate,
        oversampled_frames_per_channel,
        oversampled_samples_per_buffer,
        oversampled_buffer_count,
        oversampled_pcm_bytes,
        kernel_f64_values,
        kernel_metadata_bytes,
        kernel_bytes,
        auxiliary_bytes,
    })
}

fn sinc(x: f64) -> f64 {
    if x == 0.0 {
        1.0
    } else {
        let px = core::f64::consts::PI * x;
        px.sin() / px
    }
}

/// 4-term Blackman-Harris window for normalized coordinate `u` in `[0.0, 1.0]`.
fn blackman_harris(u: f64) -> f64 {
    let t = core::f64::consts::TAU * u;
    0.35875 - 0.48829 * t.cos() + 0.14128 * (2.0 * t).cos() - 0.01168 * (3.0 * t).cos()
}

/// Builds a symmetric zero-phase windowed-sinc kernel of length
/// `2 * SINC_HALF_CROSSINGS * factor + 1` normalized to unit sum for decimation,
/// plus `factor` per-phase sub-kernels normalized to unit sum for polyphase
/// upsampling.
fn build_sinc_kernels(factor: usize) -> Result<(Vec<f64>, Vec<Vec<f64>>), DistortionError> {
    let half_taps = SINC_HALF_CROSSINGS * factor;
    let total_taps = 2 * half_taps + 1;
    let span_f = (total_taps - 1) as f64;
    let cutoff_os = SINC_CUTOFF_RATIO / factor as f64;

    let mut decim_kernel = Vec::new();
    decim_kernel
        .try_reserve_exact(total_taps)
        .map_err(|_| DistortionError::Allocation)?;
    let mut sum = 0.0_f64;
    for k in 0..total_taps {
        let offset = k as f64 - half_taps as f64;
        let w = blackman_harris(k as f64 / span_f);
        let h = 2.0 * cutoff_os * sinc(2.0 * cutoff_os * offset) * w;
        decim_kernel.push(h);
        sum += h;
    }
    if sum == 0.0 || !sum.is_finite() {
        return Err(DistortionError::NonFinite);
    }
    for h in &mut decim_kernel {
        *h /= sum;
    }

    // Polyphase upsampling sub-kernels: phase `p` computes oversampled index `n * factor + p`
    // from base-rate samples `n - SINC_HALF_CROSSINGS ..= n + SINC_HALF_CROSSINGS`.
    let base_taps = 2 * SINC_HALF_CROSSINGS + 1;
    let half_base = SINC_HALF_CROSSINGS as f64;
    let mut polyphase = Vec::new();
    polyphase
        .try_reserve_exact(factor)
        .map_err(|_| DistortionError::Allocation)?;

    for phase in 0..factor {
        let mut sub = Vec::new();
        sub.try_reserve_exact(base_taps)
            .map_err(|_| DistortionError::Allocation)?;
        let frac = phase as f64 / factor as f64;
        let mut sub_sum = 0.0_f64;
        for m in 0..base_taps {
            let rel_base = (m as f64 - half_base) - frac;
            let u = (rel_base + half_base) / (2.0 * half_base);
            let h = if (0.0..=1.0).contains(&u) {
                let w = blackman_harris(u);
                2.0 * SINC_CUTOFF_RATIO * sinc(2.0 * SINC_CUTOFF_RATIO * rel_base) * w
            } else {
                0.0
            };
            sub.push(h);
            sub_sum += h;
        }
        if sub_sum == 0.0 || !sub_sum.is_finite() {
            return Err(DistortionError::NonFinite);
        }
        for h in &mut sub {
            *h /= sub_sum;
        }
        polyphase.push(sub);
    }

    Ok((decim_kernel, polyphase))
}

/// Applies oversampled nonlinear distortion with tone control to every channel
/// independently.
///
/// Pipeline: windowed-sinc upsampling -> `drive` & `WaveshaperKind` shaping ->
/// logarithmic-cutoff `BiquadKind::LowPass` tone filter -> windowed-sinc
/// downsampling -> dry/wet mix. Output channel count and frame count match
/// `input`. Floating-point filtering and shaping classify this operation as
/// `Pure`. Each output sample is quantized once to signed Q4.28 using
/// ties-to-even rounding and saturation.
pub fn distortion(
    input: &AudioBuffer,
    spec: DistortionSpec,
) -> Result<AudioBuffer, DistortionError> {
    let plan = distortion_buffer_plan(spec, input.frame_count(), input.channel_count())?;
    let factor = spec.oversample_factor;
    let os_sample_rate = plan.oversampled_sample_rate;

    let channel_count = input.channel_count();
    let frames = input.frame_count();
    if frames == 0 {
        return AudioBuffer::silence(channel_count, 0).map_err(|_| DistortionError::Allocation);
    }

    let os_frames = plan.oversampled_frames_per_channel;

    let (decim_kernel, polyphase) = if factor > 1 {
        build_sinc_kernels(factor)?
    } else {
        (Vec::new(), Vec::new())
    };

    // Logarithmic tone cutoff mapping: 1,000 Hz (tone = 0) -> 18,000 Hz (tone = 1),
    // clamped strictly below 0.9 * oversampled_nyquist for low sample rates.
    let os_nyquist = os_sample_rate.get() as f64 / 2.0;
    let max_hz = TONE_MAX_HZ.min(os_nyquist * 0.9);
    let min_hz = TONE_MIN_HZ.min(max_hz * 0.5);
    let cutoff_hz = min_hz * (max_hz / min_hz).powf(spec.tone);

    let freq_ctrl = ControlSignal::constant(cutoff_hz).map_err(|_| DistortionError::NonFinite)?;
    let q_ctrl = ControlSignal::constant(core::f64::consts::FRAC_1_SQRT_2)
        .map_err(|_| DistortionError::NonFinite)?;
    let gain_ctrl = ControlSignal::constant(0.0).map_err(|_| DistortionError::NonFinite)?;
    let slope_ctrl = ControlSignal::constant(1.0).map_err(|_| DistortionError::NonFinite)?;
    let lp_spec = BiquadSpec {
        kind: BiquadKind::LowPass,
        sample_rate: os_sample_rate,
    };

    // Stage 1 & 2: upsample (if factor > 1) and apply drive + nonlinear shaping per channel.
    let mut shaped_os_channels = Vec::new();
    shaped_os_channels
        .try_reserve_exact(channel_count)
        .map_err(|_| DistortionError::Allocation)?;

    let half_base = SINC_HALF_CROSSINGS as isize;
    let frames_i = isize::try_from(frames).map_err(|_| DistortionError::Allocation)?;

    for channel_index in 0..channel_count {
        let source = input
            .channel(channel_index)
            .ok_or(DistortionError::Allocation)?;
        let mut shaped_os = Vec::new();
        shaped_os
            .try_reserve_exact(os_frames)
            .map_err(|_| DistortionError::Allocation)?;

        if factor == 1 {
            for &s in source {
                let driven = s.to_f64() * spec.drive;
                if !driven.is_finite() {
                    return Err(DistortionError::NonFinite);
                }
                let y = shape(spec.kind, driven);
                let sample = Sample::from_f64(y).ok_or(DistortionError::NonFinite)?;
                shaped_os.push(sample);
            }
        } else {
            for n in 0..frames {
                let n_i = n as isize;
                for sub in &polyphase {
                    let mut acc = 0.0_f64;
                    for (m, &coeff) in sub.iter().enumerate() {
                        let src_idx = n_i + m as isize - half_base;
                        if src_idx >= 0 && src_idx < frames_i {
                            acc += source[src_idx as usize].to_f64() * coeff;
                        }
                    }
                    let driven = acc * spec.drive;
                    if !driven.is_finite() {
                        return Err(DistortionError::NonFinite);
                    }
                    let y = shape(spec.kind, driven);
                    let sample = Sample::from_f64(y).ok_or(DistortionError::NonFinite)?;
                    shaped_os.push(sample);
                }
            }
        }

        shaped_os_channels.push(shaped_os);
    }

    // Stage 3: post-shaping tone low-pass via existing Biquad (LowPass).
    let shaped_buf =
        AudioBuffer::from_channels(shaped_os_channels).map_err(|_| DistortionError::Allocation)?;
    let shaped_pos = PositionedAudio::new(FramePosition::new(0), shaped_buf)
        .ok_or(DistortionError::Allocation)?;
    let toned_pos = biquad(
        &shaped_pos,
        &freq_ctrl,
        &q_ctrl,
        &gain_ctrl,
        &slope_ctrl,
        lp_spec,
    )
    .map_err(|err| match err {
        DynamicsError::InvalidParameter => DistortionError::InvalidTone,
        DynamicsError::NonFinite => DistortionError::NonFinite,
        DynamicsError::PositionOverflow | DynamicsError::Allocation => DistortionError::Allocation,
    })?;
    let toned_buf = toned_pos.buffer();

    // Stage 4 & 5: zero-phase sinc decimation (if factor > 1) and dry/wet mix.
    let dry_gain = 1.0 - spec.mix;
    let wet_gain = spec.mix;
    let half_decim = (SINC_HALF_CROSSINGS * factor) as isize;
    let os_frames_i = isize::try_from(os_frames).map_err(|_| DistortionError::Allocation)?;

    let mut out_channels = Vec::new();
    out_channels
        .try_reserve_exact(channel_count)
        .map_err(|_| DistortionError::Allocation)?;

    for channel_index in 0..channel_count {
        let dry_src = input
            .channel(channel_index)
            .ok_or(DistortionError::Allocation)?;
        let wet_src = toned_buf
            .channel(channel_index)
            .ok_or(DistortionError::Allocation)?;

        let mut out_ch = Vec::new();
        out_ch
            .try_reserve_exact(frames)
            .map_err(|_| DistortionError::Allocation)?;

        for (n, &dry_sample) in dry_src.iter().enumerate() {
            let wet = if factor == 1 {
                wet_src[n].to_f64()
            } else {
                let center = (n * factor) as isize;
                let mut acc = 0.0_f64;
                for (k, &coeff) in decim_kernel.iter().enumerate() {
                    let idx = center + k as isize - half_decim;
                    if idx >= 0 && idx < os_frames_i {
                        acc += wet_src[idx as usize].to_f64() * coeff;
                    }
                }
                acc
            };
            let value = dry_gain * dry_sample.to_f64() + wet_gain * wet;
            if !wet.is_finite() || !value.is_finite() {
                return Err(DistortionError::NonFinite);
            }
            let quantized = Sample::from_f64(value).ok_or(DistortionError::NonFinite)?;
            out_ch.push(quantized);
        }

        out_channels.push(out_ch);
    }

    AudioBuffer::from_channels(out_channels).map_err(|_| DistortionError::Allocation)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{AnalysisWindow, spectrum};
    use crate::{
        AudioGraph, AudioOp, GraphError, MemoryRenderCache, Reproducibility, SineSpec,
        WaveshaperSpec, sine, waveshaper,
    };
    use functone_core::{FrameCount, FrameRange};
    use std::sync::Arc;

    fn sample_rate() -> SampleRate {
        SampleRate::new(48_000).unwrap()
    }

    fn base_spec() -> DistortionSpec {
        DistortionSpec {
            kind: WaveshaperKind::Tanh,
            drive: 4.0,
            tone: 0.7,
            mix: 1.0,
            oversample_factor: 4,
            sample_rate: sample_rate(),
        }
    }

    #[test]
    fn buffer_plan_matches_all_live_oversampled_buffers_and_kernels() {
        for factor in [1, 2, 4, 8] {
            let plan = distortion_buffer_plan(
                DistortionSpec {
                    oversample_factor: factor,
                    ..base_spec()
                },
                1_000,
                2,
            )
            .unwrap();
            assert_eq!(plan.oversampled_frames_per_channel, 1_000 * factor);
            assert_eq!(plan.oversampled_buffer_count, 2);
            assert_eq!(
                plan.oversampled_pcm_bytes,
                1_000_u64 * factor as u64 * 2 * 2 * core::mem::size_of::<Sample>() as u64
            );
            if factor == 1 {
                assert_eq!(plan.kernel_f64_values, 0);
            } else {
                assert_eq!(
                    plan.kernel_f64_values,
                    48 * factor as u64 + 1 + factor as u64 * 49
                );
            }
            assert_eq!(
                plan.auxiliary_bytes,
                plan.oversampled_pcm_bytes + plan.kernel_bytes
            );
            assert_eq!(
                plan.kernel_bytes,
                plan.kernel_f64_values * core::mem::size_of::<f64>() as u64
                    + plan.kernel_metadata_bytes
            );
            assert!(plan.auxiliary_bytes <= MAX_DISTORTION_AUXILIARY_BYTES);
        }
    }

    #[test]
    fn buffer_plan_rejects_oversized_auxiliary_storage_before_render() {
        let error = distortion_buffer_plan(
            DistortionSpec {
                oversample_factor: 8,
                ..base_spec()
            },
            2_100_000,
            1,
        )
        .unwrap_err();
        assert_eq!(error, DistortionError::Allocation);

        let boundary_frames = ((MAX_DISTORTION_AUXILIARY_BYTES
            - (48 * 8 + 1 + 8 * 49) * core::mem::size_of::<f64>() as u64
            - 8 * core::mem::size_of::<Vec<f64>>() as u64)
            / (8 * 2 * core::mem::size_of::<Sample>() as u64))
            as usize;
        let boundary = distortion_buffer_plan(
            DistortionSpec {
                oversample_factor: 8,
                ..base_spec()
            },
            boundary_frames,
            1,
        )
        .unwrap();
        assert!(boundary.auxiliary_bytes <= MAX_DISTORTION_AUXILIARY_BYTES);
        assert_eq!(
            distortion_buffer_plan(
                DistortionSpec {
                    oversample_factor: 8,
                    ..base_spec()
                },
                boundary_frames + 1,
                1,
            ),
            Err(DistortionError::Allocation)
        );
    }

    #[test]
    fn buffer_plan_checks_rate_and_frame_overflow_and_validates_empty_input() {
        let invalid = DistortionSpec {
            sample_rate: SampleRate::new(u32::MAX).unwrap(),
            oversample_factor: 8,
            ..base_spec()
        };
        assert_eq!(
            distortion_buffer_plan(invalid, 0, 0),
            Err(DistortionError::Allocation)
        );
        assert_eq!(
            distortion_buffer_plan(
                DistortionSpec {
                    oversample_factor: 3,
                    ..base_spec()
                },
                0,
                0
            ),
            Err(DistortionError::InvalidOversampleFactor)
        );
        assert!(
            distortion_buffer_plan(base_spec(), 0, 2)
                .unwrap()
                .auxiliary_bytes
                == 0
        );
    }

    #[test]
    fn oversampling_8x_reduces_inharmonic_aliasing_energy_compared_to_1x() {
        let rate = sample_rate();
        let fft_size = 16_384;
        // Exact bin 1031 (~3020.5 Hz): does not divide fft_size, so folded aliases land on
        // distinct non-harmonic bins rather than overlapping integer harmonics.
        let fund_bin = 1_031_usize;
        let frequency_hz = fund_bin as f64 * rate.get() as f64 / fft_size as f64;
        let total_frames = 24_576_u64;

        let input = sine(SineSpec {
            frequency_hz,
            amplitude: Sample::from_f64(0.9).unwrap(),
            frames: FrameCount::new(total_frames),
            sample_rate: rate,
            phase_cycles: 0.0,
        })
        .unwrap();

        let inharmonic_energy = |oversample_factor| {
            let out = distortion(
                &input,
                DistortionSpec {
                    kind: WaveshaperKind::HardClip,
                    drive: 10.0,
                    tone: 1.0,
                    mix: 1.0,
                    oversample_factor,
                    sample_rate: rate,
                },
            )
            .unwrap();
            let audio = PositionedAudio::new(FramePosition::new(0), out).unwrap();
            let range = FrameRange::new(
                FramePosition::new(4_096),
                FramePosition::new(4_096 + fft_size as i64),
            )
            .unwrap();
            let spec_data = spectrum(
                &audio,
                rate,
                0,
                Some(range),
                fft_size,
                AnalysisWindow::PeriodicHann,
            )
            .unwrap();

            // Sum energy outside a ±4-bin guard band around every integer harmonic of `fund_bin`.
            spec_data
                .magnitudes
                .iter()
                .enumerate()
                .skip(1)
                .filter(|&(bin, _)| {
                    let rem = bin % fund_bin;
                    rem > 4 && (fund_bin - rem) > 4
                })
                .map(|(_, &m)| m * m)
                .sum::<f64>()
        };

        let alias_1x = inharmonic_energy(1);
        let alias_8x = inharmonic_energy(8);
        assert!(
            alias_8x < alias_1x * 0.05,
            "expected 8x oversampling to dramatically reduce inharmonic aliasing: 8x={alias_8x}, 1x={alias_1x}"
        );
    }

    #[test]
    fn higher_tone_increases_high_frequency_energy() {
        let rate = sample_rate();
        let fft_size = 16_384;
        let input = sine(SineSpec {
            frequency_hz: 440.0,
            amplitude: Sample::from_f64(0.8).unwrap(),
            frames: FrameCount::new(24_576),
            sample_rate: rate,
            phase_cycles: 0.0,
        })
        .unwrap();

        let high_band_energy = |tone| {
            let out = distortion(
                &input,
                DistortionSpec {
                    kind: WaveshaperKind::HardClip,
                    drive: 8.0,
                    tone,
                    mix: 1.0,
                    oversample_factor: 4,
                    sample_rate: rate,
                },
            )
            .unwrap();
            let audio = PositionedAudio::new(FramePosition::new(0), out).unwrap();
            let range = FrameRange::new(
                FramePosition::new(4_096),
                FramePosition::new(4_096 + fft_size as i64),
            )
            .unwrap();
            let spec_data = spectrum(
                &audio,
                rate,
                0,
                Some(range),
                fft_size,
                AnalysisWindow::PeriodicHann,
            )
            .unwrap();
            let start_bin = (3_000.0 * fft_size as f64 / rate.get() as f64) as usize;
            spec_data.magnitudes[start_bin..]
                .iter()
                .map(|m| m * m)
                .sum::<f64>()
        };

        let dark = high_band_energy(0.0);
        let bright = high_band_energy(1.0);
        assert!(
            bright > dark * 10.0,
            "expected higher tone to increase high-frequency energy: bright={bright}, dark={dark}"
        );
    }

    #[test]
    fn oversample_1x_with_max_tone_matches_waveshaper_closely() {
        let rate = sample_rate();
        let input = sine(SineSpec {
            frequency_hz: 220.0,
            amplitude: Sample::from_f64(0.6).unwrap(),
            frames: FrameCount::new(4_096),
            sample_rate: rate,
            phase_cycles: 0.0,
        })
        .unwrap();

        for kind in [
            WaveshaperKind::Tanh,
            WaveshaperKind::HardClip,
            WaveshaperKind::Cubic,
        ] {
            let ws = waveshaper(
                &input,
                WaveshaperSpec {
                    kind,
                    drive: 2.5,
                    mix: 1.0,
                },
            )
            .unwrap();
            let dist = distortion(
                &input,
                DistortionSpec {
                    kind,
                    drive: 2.5,
                    tone: 1.0,
                    mix: 1.0,
                    oversample_factor: 1,
                    sample_rate: rate,
                },
            )
            .unwrap();
            assert_eq!(dist.frame_count(), ws.frame_count());

            // Compare steady-state RMS and normalized waveform correlation.
            let ws_slice = &ws.channel(0).unwrap()[256..];
            let dist_slice = &dist.channel(0).unwrap()[256..];
            let ws_e: f64 = ws_slice.iter().map(|s| s.to_f64().powi(2)).sum();
            let dist_e: f64 = dist_slice.iter().map(|s| s.to_f64().powi(2)).sum();
            let dot: f64 = ws_slice
                .iter()
                .zip(dist_slice)
                .map(|(a, b)| a.to_f64() * b.to_f64())
                .sum();
            let corr = dot / (ws_e * dist_e).sqrt();
            let rms_ratio = (dist_e / ws_e).sqrt();
            assert!(
                corr > 0.99 && (rms_ratio - 1.0).abs() < 0.02,
                "{kind:?}: expected 1x max-tone distortion close to waveshaper (corr={corr}, rms_ratio={rms_ratio})"
            );
        }
    }

    #[test]
    fn preserves_frame_count_silence_dry_mix_and_multichannel_independence() {
        let rate = sample_rate();
        let spec = base_spec();

        for frames in [0_usize, 1, 63, 1_024] {
            let silent = AudioBuffer::silence(2, frames).unwrap();
            for factor in [1, 2, 4, 8] {
                let out = distortion(
                    &silent,
                    DistortionSpec {
                        oversample_factor: factor,
                        ..spec
                    },
                )
                .unwrap();
                assert_eq!(out.channel_count(), 2);
                assert_eq!(out.frame_count(), frames);
                assert_eq!(out, silent);
            }
        }

        let tone = sine(SineSpec {
            frequency_hz: 440.0,
            amplitude: Sample::from_f64(0.7).unwrap(),
            frames: FrameCount::new(1_024),
            sample_rate: rate,
            phase_cycles: 0.0,
        })
        .unwrap();
        let silence_ch = vec![Sample::SILENCE; 1_024];
        let stereo =
            AudioBuffer::from_channels(vec![tone.channel(0).unwrap().to_vec(), silence_ch.clone()])
                .unwrap();

        let dry = distortion(&stereo, DistortionSpec { mix: 0.0, ..spec }).unwrap();
        assert_eq!(dry, stereo);

        let stereo_out = distortion(&stereo, spec).unwrap();
        let mono_out = distortion(&tone, spec).unwrap();
        assert_eq!(stereo_out.channel(0).unwrap(), mono_out.channel(0).unwrap());
        assert_eq!(stereo_out.channel(1).unwrap(), silence_ch.as_slice());
    }

    #[test]
    fn rejects_invalid_parameters() {
        let input = AudioBuffer::from_channels(vec![vec![Sample::ONE; 64]]).unwrap();
        let empty = AudioBuffer::silence(1, 0).unwrap();
        let valid = base_spec();

        for bad_drive in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1e-9, -1.0] {
            let spec = DistortionSpec {
                drive: bad_drive,
                ..valid
            };
            assert_eq!(distortion(&input, spec), Err(DistortionError::InvalidDrive));
            assert_eq!(distortion(&empty, spec), Err(DistortionError::InvalidDrive));
        }

        for bad_tone in [
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            -1e-9,
            1.0 + 1e-9,
        ] {
            let spec = DistortionSpec {
                tone: bad_tone,
                ..valid
            };
            assert_eq!(distortion(&input, spec), Err(DistortionError::InvalidTone));
        }

        for bad_mix in [
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            -1e-9,
            1.0 + 1e-9,
        ] {
            let spec = DistortionSpec {
                mix: bad_mix,
                ..valid
            };
            assert_eq!(distortion(&input, spec), Err(DistortionError::InvalidMix));
        }

        for bad_factor in [0, 3, 5, 6, 7, 16, 32] {
            let spec = DistortionSpec {
                oversample_factor: bad_factor,
                ..valid
            };
            assert_eq!(
                distortion(&input, spec),
                Err(DistortionError::InvalidOversampleFactor)
            );
            assert_eq!(
                distortion(&empty, spec),
                Err(DistortionError::InvalidOversampleFactor)
            );
        }
    }

    #[test]
    fn graph_node_preserves_position_is_pure_and_caches_by_all_parameters() {
        let rate = sample_rate();
        let tone = sine(SineSpec {
            frequency_hz: 1_000.0,
            amplitude: Sample::from_f64(0.8).unwrap(),
            frames: FrameCount::new(512),
            sample_rate: rate,
            phase_cycles: 0.0,
        })
        .unwrap();
        let source = Arc::new(PositionedAudio::new(FramePosition::new(-9), tone).unwrap());
        let spec = DistortionSpec {
            kind: WaveshaperKind::Tanh,
            drive: 4.0,
            tone: 0.6,
            mix: 0.8,
            oversample_factor: 2,
            sample_rate: rate,
        };

        let mut graph = AudioGraph::default();
        assert_eq!(
            graph.add_node(2, AudioOp::Distortion(spec), 0, 1),
            Err(GraphError::InvalidPort)
        );
        assert_eq!(
            graph.add_node(2, AudioOp::Distortion(spec), 2, 1),
            Err(GraphError::InvalidPort)
        );
        graph
            .add_node(1, AudioOp::Source(source.clone()), 0, 1)
            .unwrap();
        graph.add_node(2, AudioOp::Distortion(spec), 1, 1).unwrap();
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
        assert_eq!(uncached.start(), FramePosition::new(-9));
        assert_eq!(
            uncached.buffer(),
            &distortion(source.buffer(), spec).unwrap()
        );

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
            DistortionSpec {
                kind: WaveshaperKind::HardClip,
                ..spec
            },
            DistortionSpec {
                kind: WaveshaperKind::Cubic,
                ..spec
            },
            DistortionSpec { drive: 8.0, ..spec },
            DistortionSpec { tone: 0.2, ..spec },
            DistortionSpec { mix: 0.4, ..spec },
            DistortionSpec {
                oversample_factor: 4,
                ..spec
            },
            DistortionSpec {
                sample_rate: SampleRate::new(44_100).unwrap(),
                ..spec
            },
        ];
        for variant in variants {
            let mut g = AudioGraph::default();
            g.add_node(1, AudioOp::Source(source.clone()), 0, 1)
                .unwrap();
            g.add_node(2, AudioOp::Distortion(variant), 1, 1).unwrap();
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
                AudioOp::Distortion(DistortionSpec {
                    oversample_factor: 3,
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
