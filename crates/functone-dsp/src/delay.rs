//! Feedback delay effect with linearly interpolated fractional delay.

use functone_core::{AudioBuffer, Sample, SampleRate};

/// Parameters for a multichannel feedback delay effect.
///
/// Each channel is processed independently with an identical delay line of
/// `delay_seconds * sample_rate` frames (linearly interpolated when
/// fractional). At each frame `n`:
/// - `wet[n] = (1 - frac) * ring[n - M] + frac * ring[n - M - 1]`
/// - `ring[n] = dry[n] + feedback * wet[n]`
/// - `out[n] = (1 - mix) * dry[n] + mix * wet[n]`
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DelaySpec {
    /// Delay time in seconds. Must be finite and correspond to at least one
    /// sample frame (`delay_seconds * sample_rate >= 1.0`).
    pub delay_seconds: f64,
    /// Feedback gain in `[0.0, 1.0)`. `0.0` produces a single delayed repeat.
    pub feedback: f64,
    /// Dry/wet mix in `[0.0, 1.0]` (`0.0` = dry only, `1.0` = wet only).
    pub mix: f64,
    /// Explicit sample rate used to convert `delay_seconds` to sample frames.
    pub sample_rate: SampleRate,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DelayError {
    InvalidDelay,
    InvalidFeedback,
    InvalidMix,
    NonFinite,
    Allocation,
}

impl core::fmt::Display for DelayError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for DelayError {}

/// Applies a feedback delay with linearly interpolated fractional delay to
/// every channel independently.
///
/// Output channel count and frame count match `input`; callers that need
/// decay tails beyond the dry signal should pad `input` with silence.
/// Floating-point fractional interpolation and mixing classify this operation
/// as `Pure`. Each output sample is quantized once to signed Q4.28 using
/// ties-to-even rounding and saturation.
pub fn delay(input: &AudioBuffer, spec: DelaySpec) -> Result<AudioBuffer, DelayError> {
    if !spec.delay_seconds.is_finite() || spec.delay_seconds <= 0.0 {
        return Err(DelayError::InvalidDelay);
    }
    if !spec.feedback.is_finite() || spec.feedback < 0.0 || spec.feedback >= 1.0 {
        return Err(DelayError::InvalidFeedback);
    }
    if !spec.mix.is_finite() || !(0.0..=1.0).contains(&spec.mix) {
        return Err(DelayError::InvalidMix);
    }

    let rate = spec.sample_rate.get() as f64;
    let delay_samples = spec.delay_seconds * rate;
    if !delay_samples.is_finite() || delay_samples < 1.0 {
        return Err(DelayError::InvalidDelay);
    }

    let int_delay_f = delay_samples.floor();
    if int_delay_f > usize::MAX as f64 {
        return Err(DelayError::Allocation);
    }
    let int_delay = int_delay_f as usize;
    let ring_len = int_delay.checked_add(2).ok_or(DelayError::Allocation)?;
    let frac = (delay_samples - int_delay_f).clamp(0.0, 1.0);

    let channel_count = input.channel_count();
    let frames = input.frame_count();
    if frames == 0 {
        return AudioBuffer::silence(channel_count, 0).map_err(|_| DelayError::Allocation);
    }

    let mut ring = Vec::new();
    ring.try_reserve_exact(ring_len)
        .map_err(|_| DelayError::Allocation)?;
    ring.resize(ring_len, 0.0_f64);

    let mut channels = Vec::new();
    channels
        .try_reserve_exact(channel_count)
        .map_err(|_| DelayError::Allocation)?;

    let dry_gain = 1.0 - spec.mix;
    let wet_gain = spec.mix;

    for channel_index in 0..channel_count {
        let source = input.channel(channel_index).ok_or(DelayError::Allocation)?;
        let mut out_channel = Vec::new();
        out_channel
            .try_reserve_exact(frames)
            .map_err(|_| DelayError::Allocation)?;

        ring.fill(0.0_f64);
        let mut write_idx = 0_usize;

        for &sample in source {
            let idx_0 = if write_idx + 2 < ring_len {
                write_idx + 2
            } else {
                write_idx + 2 - ring_len
            };
            let idx_1 = if write_idx + 1 < ring_len {
                write_idx + 1
            } else {
                0
            };

            let delayed = (1.0 - frac) * ring[idx_0] + frac * ring[idx_1];
            let dry = sample.to_f64();
            let fed = dry + spec.feedback * delayed;
            let value = dry_gain * dry + wet_gain * delayed;
            if !fed.is_finite() || !value.is_finite() {
                return Err(DelayError::NonFinite);
            }

            ring[write_idx] = fed;
            write_idx = idx_1;

            let quantized = Sample::from_f64(value).ok_or(DelayError::NonFinite)?;
            out_channel.push(quantized);
        }

        channels.push(out_channel);
    }

    AudioBuffer::from_channels(channels).map_err(|_| DelayError::Allocation)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AudioGraph, AudioOp, GraphError, MemoryRenderCache, Reproducibility};
    use functone_core::{FramePosition, PositionedAudio};
    use std::sync::Arc;

    fn sample_rate() -> SampleRate {
        SampleRate::new(48_000).unwrap()
    }

    fn impulse(frames: usize) -> AudioBuffer {
        let mut ch = vec![Sample::SILENCE; frames];
        if !ch.is_empty() {
            ch[0] = Sample::ONE;
        }
        AudioBuffer::from_channels(vec![ch]).unwrap()
    }

    #[test]
    fn zero_feedback_emits_single_delayed_impulse_at_integer_and_fractional_positions() {
        let rate = sample_rate();
        let input = impulse(32);

        // Integer delay: exactly 10 frames.
        let int_out = delay(
            &input,
            DelaySpec {
                delay_seconds: 10.0 / rate.get() as f64,
                feedback: 0.0,
                mix: 1.0,
                sample_rate: rate,
            },
        )
        .unwrap();
        assert_eq!(int_out.channel_count(), 1);
        assert_eq!(int_out.frame_count(), 32);
        let ch = int_out.channel(0).unwrap();
        for (index, &sample) in ch.iter().enumerate() {
            if index == 10 {
                assert_eq!(sample, Sample::ONE);
            } else {
                assert_eq!(
                    sample,
                    Sample::SILENCE,
                    "unexpected signal at frame {index}"
                );
            }
        }

        // Fractional delay: 10.25 frames => 0.75 at frame 10, 0.25 at frame 11.
        let frac_out = delay(
            &input,
            DelaySpec {
                delay_seconds: 10.25 / rate.get() as f64,
                feedback: 0.0,
                mix: 1.0,
                sample_rate: rate,
            },
        )
        .unwrap();
        let ch = frac_out.channel(0).unwrap();
        assert_eq!(ch[10], Sample::from_f64(0.75).unwrap());
        assert_eq!(ch[11], Sample::from_f64(0.25).unwrap());
        for (index, &sample) in ch.iter().enumerate() {
            if index != 10 && index != 11 {
                assert_eq!(
                    sample,
                    Sample::SILENCE,
                    "unexpected signal at frame {index}"
                );
            }
        }
    }

    #[test]
    fn feedback_produces_decaying_repeats_and_higher_feedback_sustains_longer() {
        let rate = sample_rate();
        let input = impulse(64);

        let low_fb = delay(
            &input,
            DelaySpec {
                delay_seconds: 10.0 / rate.get() as f64,
                feedback: 0.5,
                mix: 1.0,
                sample_rate: rate,
            },
        )
        .unwrap();
        let ch = low_fb.channel(0).unwrap();
        assert_eq!(ch[0], Sample::SILENCE);
        assert_eq!(ch[10], Sample::ONE);
        assert_eq!(ch[20], Sample::from_f64(0.5).unwrap());
        assert_eq!(ch[30], Sample::from_f64(0.25).unwrap());
        assert_eq!(ch[40], Sample::from_f64(0.125).unwrap());
        assert_eq!(ch[50], Sample::from_f64(0.0625).unwrap());
        for (index, &sample) in ch.iter().enumerate() {
            if index == 0 || index % 10 != 0 {
                assert_eq!(sample, Sample::SILENCE);
            }
        }

        let high_fb = delay(
            &input,
            DelaySpec {
                delay_seconds: 10.0 / rate.get() as f64,
                feedback: 0.8,
                mix: 1.0,
                sample_rate: rate,
            },
        )
        .unwrap();
        let high_ch = high_fb.channel(0).unwrap();
        assert!(high_ch[50].raw() > ch[50].raw());
        assert!(high_ch[10].raw() > high_ch[20].raw());
        assert!(high_ch[20].raw() > high_ch[30].raw());
    }

    #[test]
    fn mix_zero_is_dry_only_and_mix_one_is_wet_only() {
        let rate = sample_rate();
        let input = impulse(32);

        let dry_only = delay(
            &input,
            DelaySpec {
                delay_seconds: 8.0 / rate.get() as f64,
                feedback: 0.6,
                mix: 0.0,
                sample_rate: rate,
            },
        )
        .unwrap();
        assert_eq!(dry_only, input);

        let wet_only = delay(
            &input,
            DelaySpec {
                delay_seconds: 8.0 / rate.get() as f64,
                feedback: 0.5,
                mix: 1.0,
                sample_rate: rate,
            },
        )
        .unwrap();
        let ch = wet_only.channel(0).unwrap();
        assert_eq!(ch[0], Sample::SILENCE);
        assert_eq!(ch[8], Sample::ONE);
        assert_eq!(ch[16], Sample::from_f64(0.5).unwrap());

        let half_mix = delay(
            &input,
            DelaySpec {
                delay_seconds: 8.0 / rate.get() as f64,
                feedback: 0.0,
                mix: 0.5,
                sample_rate: rate,
            },
        )
        .unwrap();
        let ch = half_mix.channel(0).unwrap();
        assert_eq!(ch[0], Sample::from_f64(0.5).unwrap());
        assert_eq!(ch[8], Sample::from_f64(0.5).unwrap());
    }

    #[test]
    fn multichannel_channels_are_processed_independently() {
        let rate = sample_rate();
        let mut left = vec![Sample::SILENCE; 24];
        let mut right = vec![Sample::SILENCE; 24];
        left[0] = Sample::ONE;
        right[3] = Sample::from_f64(-0.5).unwrap();
        let stereo = AudioBuffer::from_channels(vec![left, right]).unwrap();

        let out = delay(
            &stereo,
            DelaySpec {
                delay_seconds: 6.0 / rate.get() as f64,
                feedback: 0.5,
                mix: 1.0,
                sample_rate: rate,
            },
        )
        .unwrap();
        assert_eq!(out.channel_count(), 2);
        assert_eq!(out.frame_count(), 24);
        assert_eq!(out.channel(0).unwrap()[6], Sample::ONE);
        assert_eq!(out.channel(0).unwrap()[9], Sample::SILENCE);
        assert_eq!(out.channel(0).unwrap()[12], Sample::from_f64(0.5).unwrap());
        assert_eq!(out.channel(1).unwrap()[6], Sample::SILENCE);
        assert_eq!(out.channel(1).unwrap()[9], Sample::from_f64(-0.5).unwrap());
        assert_eq!(
            out.channel(1).unwrap()[15],
            Sample::from_f64(-0.25).unwrap()
        );
    }

    #[test]
    fn rejects_invalid_parameters_and_handles_empty_input() {
        let rate = sample_rate();
        let input = impulse(16);
        let valid = DelaySpec {
            delay_seconds: 4.0 / rate.get() as f64,
            feedback: 0.5,
            mix: 0.5,
            sample_rate: rate,
        };

        let empty = AudioBuffer::silence(2, 0).unwrap();
        let empty_out = delay(&empty, valid).unwrap();
        assert_eq!(empty_out.channel_count(), 2);
        assert_eq!(empty_out.frame_count(), 0);

        for bad_delay in [
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            -0.01,
            0.0,
            0.5 / rate.get() as f64,
        ] {
            let mut spec = valid;
            spec.delay_seconds = bad_delay;
            assert_eq!(delay(&input, spec), Err(DelayError::InvalidDelay));
            assert_eq!(delay(&empty, spec), Err(DelayError::InvalidDelay));
        }

        for bad_feedback in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1e-9, 1.0, 1.5] {
            let mut spec = valid;
            spec.feedback = bad_feedback;
            assert_eq!(delay(&input, spec), Err(DelayError::InvalidFeedback));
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
            assert_eq!(delay(&input, spec), Err(DelayError::InvalidMix));
        }
    }

    #[test]
    fn graph_node_preserves_position_is_pure_and_caches_by_all_parameters() {
        let rate = sample_rate();
        let spec = DelaySpec {
            delay_seconds: 5.5 / rate.get() as f64,
            feedback: 0.4,
            mix: 0.5,
            sample_rate: rate,
        };
        let source = Arc::new(PositionedAudio::new(FramePosition::new(-12), impulse(32)).unwrap());

        let mut graph = AudioGraph::default();
        assert_eq!(
            graph.add_node(2, AudioOp::Delay(spec), 0, 1),
            Err(GraphError::InvalidPort)
        );
        graph
            .add_node(1, AudioOp::Source(source.clone()), 0, 1)
            .unwrap();
        graph.add_node(2, AudioOp::Delay(spec), 1, 1).unwrap();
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
        assert_eq!(uncached.start(), FramePosition::new(-12));
        assert_eq!(uncached.buffer(), &delay(source.buffer(), spec).unwrap());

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

        // Changing environment invalidates Pure delay cache entry (Source is Exact so hits).
        let before_env = cache.stats().renders;
        graph
            .render_cached((2, 0), rate, "native-v2", &mut cache)
            .unwrap();
        assert_eq!(cache.stats().renders, before_env + 1);

        let mut variants = Vec::new();
        let mut s = spec;
        s.delay_seconds = 6.5 / rate.get() as f64;
        variants.push(s);
        let mut s = spec;
        s.feedback = 0.6;
        variants.push(s);
        let mut s = spec;
        s.mix = 0.75;
        variants.push(s);
        let mut s = spec;
        s.sample_rate = SampleRate::new(44_100).unwrap();
        variants.push(s);

        for variant in variants {
            let mut g = AudioGraph::default();
            g.add_node(1, AudioOp::Source(source.clone()), 0, 1)
                .unwrap();
            g.add_node(2, AudioOp::Delay(variant), 1, 1).unwrap();
            g.connect(1, 0, 2, 0).unwrap();
            let before = cache.stats().renders;
            let rendered = g
                .render_cached((2, 0), variant.sample_rate, "native-v1", &mut cache)
                .unwrap();
            assert!(cache.stats().renders > before);
            assert_ne!(*rendered, *cached);
        }

        let mut bad = spec;
        bad.feedback = 1.0;
        let mut bad_graph = AudioGraph::default();
        bad_graph
            .add_node(1, AudioOp::Source(source), 0, 1)
            .unwrap();
        bad_graph.add_node(2, AudioOp::Delay(bad), 1, 1).unwrap();
        bad_graph.connect(1, 0, 2, 0).unwrap();
        assert_eq!(bad_graph.render((2, 0)), Err(GraphError::RenderFailure));
    }
}
