//! Feedback delay effect with sinusoidal LFO modulation of fractional delay time.

use functone_core::{AudioBuffer, Sample, SampleRate};

/// Safety ceiling for the shared modulated-delay ring. At the limit this is
/// 8 MiB of f64 storage, reused sequentially for every input channel.
pub const MAX_MODULATED_DELAY_RING_FRAMES: usize = 1_048_576;

/// Exact auxiliary ring-buffer dimensions for [`modulated_delay`]. This is
/// not PCM channel-frame usage and excludes the output AudioBuffer.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ModulatedDelayBufferPlan {
    pub ring_frames: usize,
    pub buffer_bytes: u64,
}

/// Parameters for a multichannel LFO-modulated feedback delay effect.
///
/// Chorus, flanger, and vibrato behaviors are expressed through parameter
/// combinations rather than dedicated mode flags. At frame `n`, the delay time
/// is `base_delay_seconds + depth_seconds * sin(2π * (phase_cycles + rate_hz * n / sample_rate))`.
/// All channels share the LFO phase while maintaining independent delay lines.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ModulatedDelaySpec {
    /// Center delay time in seconds. Must be finite and satisfy
    /// `(base_delay_seconds - depth_seconds) * sample_rate >= 1.0`.
    pub base_delay_seconds: f64,
    /// Peak LFO delay excursion in seconds (`>= 0.0`).
    pub depth_seconds: f64,
    /// LFO frequency in Hz. Must be finite and in `[0, sample_rate / 2)`.
    pub rate_hz: f64,
    /// Initial LFO phase in cycles at frame zero. Must be finite.
    pub phase_cycles: f64,
    /// Feedback gain in `[0.0, 1.0)`.
    pub feedback: f64,
    /// Dry/wet mix in `[0.0, 1.0]` (`0.0` = dry only, `1.0` = wet only).
    pub mix: f64,
    /// Explicit sample rate used to convert seconds and LFO frequency to frames.
    pub sample_rate: SampleRate,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ModulatedDelayError {
    InvalidBaseDelay,
    InvalidDepth,
    InvalidRate,
    InvalidPhase,
    InvalidFeedback,
    InvalidMix,
    NonFinite,
    Allocation,
}

impl core::fmt::Display for ModulatedDelayError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for ModulatedDelayError {}

/// Validates a specification and returns the exact shared f64 delay-ring
/// dimensions used by [`modulated_delay`]. The finite ceiling is independent
/// of Project Resource Profile limits; it prevents a single pathological
/// delay from requesting an excessively large auxiliary allocation.
pub fn modulated_delay_buffer_plan(
    spec: ModulatedDelaySpec,
) -> Result<ModulatedDelayBufferPlan, ModulatedDelayError> {
    let rate = spec.sample_rate.get() as f64;
    if !spec.base_delay_seconds.is_finite() || spec.base_delay_seconds <= 0.0 {
        return Err(ModulatedDelayError::InvalidBaseDelay);
    }
    let base_samples = spec.base_delay_seconds * rate;
    if !base_samples.is_finite() || base_samples < 1.0 {
        return Err(ModulatedDelayError::InvalidBaseDelay);
    }
    if !spec.depth_seconds.is_finite() || spec.depth_seconds < 0.0 {
        return Err(ModulatedDelayError::InvalidDepth);
    }
    let min_delay_samples = (spec.base_delay_seconds - spec.depth_seconds) * rate;
    let max_delay_samples = (spec.base_delay_seconds + spec.depth_seconds) * rate;
    if !min_delay_samples.is_finite() || min_delay_samples < 1.0 || !max_delay_samples.is_finite() {
        return Err(ModulatedDelayError::InvalidDepth);
    }
    if !spec.rate_hz.is_finite() || spec.rate_hz < 0.0 || spec.rate_hz >= rate / 2.0 {
        return Err(ModulatedDelayError::InvalidRate);
    }
    if !spec.phase_cycles.is_finite() {
        return Err(ModulatedDelayError::InvalidPhase);
    }
    if !spec.feedback.is_finite() || spec.feedback < 0.0 || spec.feedback >= 1.0 {
        return Err(ModulatedDelayError::InvalidFeedback);
    }
    if !spec.mix.is_finite() || !(0.0..=1.0).contains(&spec.mix) {
        return Err(ModulatedDelayError::InvalidMix);
    }

    let max_int_delay_f = max_delay_samples.floor();
    if !max_int_delay_f.is_finite() || max_int_delay_f > usize::MAX as f64 {
        return Err(ModulatedDelayError::Allocation);
    }
    let ring_frames = (max_int_delay_f as usize)
        .checked_add(2)
        .ok_or(ModulatedDelayError::Allocation)?;
    if ring_frames > MAX_MODULATED_DELAY_RING_FRAMES {
        return Err(ModulatedDelayError::Allocation);
    }
    let bytes_per_frame =
        u64::try_from(core::mem::size_of::<f64>()).map_err(|_| ModulatedDelayError::Allocation)?;
    let buffer_bytes = u64::try_from(ring_frames)
        .map_err(|_| ModulatedDelayError::Allocation)?
        .checked_mul(bytes_per_frame)
        .ok_or(ModulatedDelayError::Allocation)?;
    Ok(ModulatedDelayBufferPlan {
        ring_frames,
        buffer_bytes,
    })
}

/// Applies a sinusoidally modulated fractional feedback delay to every channel
/// independently with shared LFO phase.
///
/// Output channel count and frame count match `input`. The internal ring buffer
/// is sized for the maximum modulated delay `base_delay_seconds + depth_seconds`.
/// Floating-point LFO evaluation, linear interpolation, and dry/wet mixing
/// classify this operation as `Pure`. Each output sample is quantized once to
/// signed Q4.28 using ties-to-even rounding and saturation.
pub fn modulated_delay(
    input: &AudioBuffer,
    spec: ModulatedDelaySpec,
) -> Result<AudioBuffer, ModulatedDelayError> {
    let plan = modulated_delay_buffer_plan(spec)?;
    let rate = spec.sample_rate.get() as f64;
    let min_delay_samples = (spec.base_delay_seconds - spec.depth_seconds) * rate;
    let max_delay_samples = (spec.base_delay_seconds + spec.depth_seconds) * rate;
    let ring_len = plan.ring_frames;

    let channel_count = input.channel_count();
    let frames = input.frame_count();
    if frames == 0 {
        return AudioBuffer::silence(channel_count, 0).map_err(|_| ModulatedDelayError::Allocation);
    }

    let mut ring = Vec::new();
    ring.try_reserve_exact(ring_len)
        .map_err(|_| ModulatedDelayError::Allocation)?;
    ring.resize(ring_len, 0.0_f64);

    let mut channels = Vec::new();
    channels
        .try_reserve_exact(channel_count)
        .map_err(|_| ModulatedDelayError::Allocation)?;

    let initial_phase = spec.phase_cycles.rem_euclid(1.0);
    let dry_gain = 1.0 - spec.mix;
    let wet_gain = spec.mix;

    for channel_index in 0..channel_count {
        let source = input
            .channel(channel_index)
            .ok_or(ModulatedDelayError::Allocation)?;
        channels.push(render_modulated_delay_channel(
            source,
            &mut ring,
            spec,
            ModulatedDelayChannelPlan {
                initial_phase,
                min_delay_samples,
                max_delay_samples,
                dry_gain,
                wet_gain,
            },
        )?);
    }

    AudioBuffer::from_channels(channels).map_err(|_| ModulatedDelayError::Allocation)
}

pub(crate) struct ModulatedDelayChannelPlan {
    pub(crate) initial_phase: f64,
    pub(crate) min_delay_samples: f64,
    pub(crate) max_delay_samples: f64,
    pub(crate) dry_gain: f64,
    pub(crate) wet_gain: f64,
}

pub(crate) fn render_modulated_delay_channel(
    source: &[Sample],
    ring: &mut [f64],
    spec: ModulatedDelaySpec,
    plan: ModulatedDelayChannelPlan,
) -> Result<Vec<Sample>, ModulatedDelayError> {
    let rate = spec.sample_rate.get() as f64;
    let ring_len = ring.len();
    let max_int_delay = ring_len - 2;
    let mut out_channel = Vec::new();
    out_channel
        .try_reserve_exact(source.len())
        .map_err(|_| ModulatedDelayError::Allocation)?;

    ring.fill(0.0_f64);
    let mut write_idx = 0_usize;

    for (frame_index, &sample) in source.iter().enumerate() {
        let phase =
            (plan.initial_phase + spec.rate_hz * (frame_index as f64 / rate)).rem_euclid(1.0);
        let lfo = (core::f64::consts::TAU * phase).sin();
        let delay_seconds = spec.base_delay_seconds + spec.depth_seconds * lfo;
        let delay_samples =
            (delay_seconds * rate).clamp(plan.min_delay_samples, plan.max_delay_samples);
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
        let dry = sample.to_f64();
        let fed = dry + spec.feedback * delayed;
        let value = plan.dry_gain * dry + plan.wet_gain * delayed;
        if !fed.is_finite() || !value.is_finite() {
            return Err(ModulatedDelayError::NonFinite);
        }

        ring[write_idx] = fed;
        write_idx = if write_idx + 1 < ring_len {
            write_idx + 1
        } else {
            0
        };

        out_channel.push(Sample::from_f64(value).ok_or(ModulatedDelayError::NonFinite)?);
    }
    Ok(out_channel)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        AudioGraph, AudioOp, DelaySpec, GraphError, MemoryRenderCache, Reproducibility, SineSpec,
        delay, sine,
    };
    use functone_core::{FrameCount, FramePosition, PositionedAudio};
    use std::sync::Arc;

    fn sample_rate() -> SampleRate {
        SampleRate::new(48_000).unwrap()
    }

    #[test]
    fn buffer_plan_uses_runtime_ring_formula_and_finite_ceiling() {
        let rate = sample_rate();
        let spec = ModulatedDelaySpec {
            base_delay_seconds: 0.020,
            depth_seconds: 0.002,
            rate_hz: 0.8,
            phase_cycles: 0.0,
            feedback: 0.0,
            mix: 0.3,
            sample_rate: rate,
        };
        let plan = modulated_delay_buffer_plan(spec).unwrap();
        assert_eq!(plan.ring_frames, 1_058);
        assert_eq!(
            plan.buffer_bytes,
            1_058 * core::mem::size_of::<f64>() as u64
        );

        let oversized = ModulatedDelaySpec {
            base_delay_seconds: (MAX_MODULATED_DELAY_RING_FRAMES as f64) / f64::from(rate.get()),
            depth_seconds: 0.0,
            ..spec
        };
        assert_eq!(
            modulated_delay_buffer_plan(oversized),
            Err(ModulatedDelayError::Allocation)
        );
    }

    fn test_tone(frames: u64) -> AudioBuffer {
        sine(SineSpec {
            frequency_hz: 440.0,
            amplitude: Sample::from_f64(0.5).unwrap(),
            frames: FrameCount::new(frames),
            sample_rate: sample_rate(),
            phase_cycles: 0.0,
        })
        .unwrap()
    }

    #[test]
    fn zero_depth_or_zero_rate_matches_fixed_delay() {
        let rate = sample_rate();
        let input = test_tone(1_024);
        let base_delay = 12.35 / rate.get() as f64;
        let fixed = delay(
            &input,
            DelaySpec {
                delay_seconds: base_delay,
                feedback: 0.45,
                mix: 0.6,
                sample_rate: rate,
            },
        )
        .unwrap();

        let zero_depth = modulated_delay(
            &input,
            ModulatedDelaySpec {
                base_delay_seconds: base_delay,
                depth_seconds: 0.0,
                rate_hz: 3.5,
                phase_cycles: 0.37,
                feedback: 0.45,
                mix: 0.6,
                sample_rate: rate,
            },
        )
        .unwrap();
        assert_eq!(zero_depth, fixed);

        let zero_rate = modulated_delay(
            &input,
            ModulatedDelaySpec {
                base_delay_seconds: base_delay,
                depth_seconds: 4.0 / rate.get() as f64,
                rate_hz: 0.0,
                phase_cycles: 0.0,
                feedback: 0.45,
                mix: 0.6,
                sample_rate: rate,
            },
        )
        .unwrap();
        assert_eq!(zero_rate, fixed);

        // With rate 0 and phase 0.25, LFO is constantly +1.0 => delay = base + depth.
        let depth = 4.0 / rate.get() as f64;
        let shifted_fixed = delay(
            &input,
            DelaySpec {
                delay_seconds: base_delay + depth,
                feedback: 0.45,
                mix: 0.6,
                sample_rate: rate,
            },
        )
        .unwrap();
        let zero_rate_quarter = modulated_delay(
            &input,
            ModulatedDelaySpec {
                base_delay_seconds: base_delay,
                depth_seconds: depth,
                rate_hz: 0.0,
                phase_cycles: 0.25,
                feedback: 0.45,
                mix: 0.6,
                sample_rate: rate,
            },
        )
        .unwrap();
        assert_eq!(zero_rate_quarter, shifted_fixed);
    }

    #[test]
    fn positive_depth_differs_from_fixed_delay_and_remains_bounded() {
        let rate = sample_rate();
        let input = test_tone(12_000);
        let base_delay = 0.005;
        let fixed = delay(
            &input,
            DelaySpec {
                delay_seconds: base_delay,
                feedback: 0.7,
                mix: 0.5,
                sample_rate: rate,
            },
        )
        .unwrap();
        let modulated = modulated_delay(
            &input,
            ModulatedDelaySpec {
                base_delay_seconds: base_delay,
                depth_seconds: 0.002,
                rate_hz: 2.0,
                phase_cycles: 0.0,
                feedback: 0.7,
                mix: 0.5,
                sample_rate: rate,
            },
        )
        .unwrap();

        assert_eq!(modulated.channel_count(), input.channel_count());
        assert_eq!(modulated.frame_count(), input.frame_count());
        assert_ne!(modulated, fixed);

        // Peak amplitude stays bounded well within Q4.28 headroom (input peak 0.5,
        // feedback 0.7 => worst-case geometric bound <= 0.5 / (1 - 0.7) < 1.7).
        let peak = modulated
            .channel(0)
            .unwrap()
            .iter()
            .map(|s| s.to_f64().abs())
            .fold(0.0_f64, f64::max);
        assert!(
            peak > 0.1,
            "expected audible modulated output, got peak {peak}"
        );
        assert!(
            peak < 2.0,
            "expected bounded amplitude without divergence, got peak {peak}"
        );
    }

    #[test]
    fn mix_zero_returns_dry_only_and_multichannel_shares_lfo_independently() {
        let rate = sample_rate();
        let tone = test_tone(512);
        let ch_data = tone.channel(0).unwrap().to_vec();
        let stereo_same =
            AudioBuffer::from_channels(vec![ch_data.clone(), ch_data.clone()]).unwrap();

        let dry = modulated_delay(
            &stereo_same,
            ModulatedDelaySpec {
                base_delay_seconds: 0.004,
                depth_seconds: 0.001,
                rate_hz: 1.5,
                phase_cycles: 0.1,
                feedback: 0.6,
                mix: 0.0,
                sample_rate: rate,
            },
        )
        .unwrap();
        assert_eq!(dry, stereo_same);

        // Identical channels with shared LFO produce identical wet outputs.
        let spec = ModulatedDelaySpec {
            base_delay_seconds: 0.004,
            depth_seconds: 0.001,
            rate_hz: 3.0,
            phase_cycles: 0.2,
            feedback: 0.5,
            mix: 1.0,
            sample_rate: rate,
        };
        let wet_same = modulated_delay(&stereo_same, spec).unwrap();
        assert_eq!(wet_same.channel(0).unwrap(), wet_same.channel(1).unwrap());

        // Independent channels do not bleed into a silent channel.
        let stereo_split =
            AudioBuffer::from_channels(vec![ch_data, vec![Sample::SILENCE; 512]]).unwrap();
        let wet_split = modulated_delay(&stereo_split, spec).unwrap();
        assert_eq!(wet_split.channel(0).unwrap(), wet_same.channel(0).unwrap());
        assert!(
            wet_split
                .channel(1)
                .unwrap()
                .iter()
                .all(|&s| s == Sample::SILENCE)
        );
    }

    #[test]
    fn rejects_invalid_parameters_including_excessive_depth_and_handles_empty_input() {
        let rate = sample_rate();
        let input = test_tone(64);
        let empty = AudioBuffer::silence(2, 0).unwrap();
        let valid = ModulatedDelaySpec {
            base_delay_seconds: 10.0 / rate.get() as f64,
            depth_seconds: 4.0 / rate.get() as f64,
            rate_hz: 1.5,
            phase_cycles: 0.0,
            feedback: 0.5,
            mix: 0.5,
            sample_rate: rate,
        };

        let empty_out = modulated_delay(&empty, valid).unwrap();
        assert_eq!(empty_out.channel_count(), 2);
        assert_eq!(empty_out.frame_count(), 0);

        for bad_base in [
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            -0.01,
            0.0,
            0.5 / rate.get() as f64,
        ] {
            let mut spec = valid;
            spec.base_delay_seconds = bad_base;
            assert_eq!(
                modulated_delay(&input, spec),
                Err(ModulatedDelayError::InvalidBaseDelay)
            );
            assert_eq!(
                modulated_delay(&empty, spec),
                Err(ModulatedDelayError::InvalidBaseDelay)
            );
        }

        // Depth negative, non-finite, or making (base - depth) < 1 frame.
        for bad_depth in [
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            -1e-9,
            9.5 / rate.get() as f64,
            10.0 / rate.get() as f64,
            15.0 / rate.get() as f64,
        ] {
            let mut spec = valid;
            spec.depth_seconds = bad_depth;
            assert_eq!(
                modulated_delay(&input, spec),
                Err(ModulatedDelayError::InvalidDepth)
            );
        }

        for bad_rate in [
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            -0.1,
            24_000.0,
            48_000.0,
        ] {
            let mut spec = valid;
            spec.rate_hz = bad_rate;
            assert_eq!(
                modulated_delay(&input, spec),
                Err(ModulatedDelayError::InvalidRate)
            );
        }

        for bad_phase in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let mut spec = valid;
            spec.phase_cycles = bad_phase;
            assert_eq!(
                modulated_delay(&input, spec),
                Err(ModulatedDelayError::InvalidPhase)
            );
        }

        for bad_feedback in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1e-9, 1.0, 1.5] {
            let mut spec = valid;
            spec.feedback = bad_feedback;
            assert_eq!(
                modulated_delay(&input, spec),
                Err(ModulatedDelayError::InvalidFeedback)
            );
        }

        for bad_mix in [
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            -1e-9,
            1.0 + 1e-9,
            2.0,
        ] {
            let mut spec = valid;
            spec.mix = bad_mix;
            assert_eq!(
                modulated_delay(&input, spec),
                Err(ModulatedDelayError::InvalidMix)
            );
        }
    }

    #[test]
    fn graph_node_preserves_position_is_pure_and_caches_by_all_parameters() {
        let rate = sample_rate();
        let spec = ModulatedDelaySpec {
            base_delay_seconds: 12.0 / rate.get() as f64,
            depth_seconds: 4.0 / rate.get() as f64,
            rate_hz: 2.5,
            phase_cycles: 0.1,
            feedback: 0.4,
            mix: 0.5,
            sample_rate: rate,
        };
        let source =
            Arc::new(PositionedAudio::new(FramePosition::new(-20), test_tone(256)).unwrap());

        let mut graph = AudioGraph::default();
        assert_eq!(
            graph.add_node(2, AudioOp::ModulatedDelay(spec), 0, 1),
            Err(GraphError::InvalidPort)
        );
        graph
            .add_node(1, AudioOp::Source(source.clone()), 0, 1)
            .unwrap();
        graph
            .add_node(2, AudioOp::ModulatedDelay(spec), 1, 1)
            .unwrap();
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
        assert_eq!(uncached.start(), FramePosition::new(-20));
        assert_eq!(
            uncached.buffer(),
            &modulated_delay(source.buffer(), spec).unwrap()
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
            ModulatedDelaySpec {
                base_delay_seconds: 14.0 / rate.get() as f64,
                ..spec
            },
            ModulatedDelaySpec {
                depth_seconds: 6.0 / rate.get() as f64,
                ..spec
            },
            ModulatedDelaySpec {
                rate_hz: 4.0,
                ..spec
            },
            ModulatedDelaySpec {
                phase_cycles: 0.4,
                ..spec
            },
            ModulatedDelaySpec {
                feedback: 0.6,
                ..spec
            },
            ModulatedDelaySpec { mix: 0.75, ..spec },
            ModulatedDelaySpec {
                sample_rate: SampleRate::new(44_100).unwrap(),
                ..spec
            },
        ];
        for variant in variants {
            let mut g = AudioGraph::default();
            g.add_node(1, AudioOp::Source(source.clone()), 0, 1)
                .unwrap();
            g.add_node(2, AudioOp::ModulatedDelay(variant), 1, 1)
                .unwrap();
            g.connect(1, 0, 2, 0).unwrap();
            let before = cache.stats().renders;
            let rendered = g
                .render_cached((2, 0), variant.sample_rate, "native-v1", &mut cache)
                .unwrap();
            assert!(cache.stats().renders > before);
            assert_ne!(*rendered, *cached);
        }

        let mut bad = spec;
        bad.depth_seconds = bad.base_delay_seconds;
        let mut bad_graph = AudioGraph::default();
        bad_graph
            .add_node(1, AudioOp::Source(source), 0, 1)
            .unwrap();
        bad_graph
            .add_node(2, AudioOp::ModulatedDelay(bad), 1, 1)
            .unwrap();
        bad_graph.connect(1, 0, 2, 0).unwrap();
        assert_eq!(bad_graph.render((2, 0)), Err(GraphError::RenderFailure));
    }
}
