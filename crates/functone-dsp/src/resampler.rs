//! Simple varispeed linear-interpolation resampler effect.
//!
//! This is a simple, non-band-limited resampler without an anti-aliasing
//! low-pass filter: speeding up playback (`ratio > 1.0`) skips source frames
//! and may alias high-frequency content, matching the documented behavior of
//! [`crate::sampler`].

use functone_core::{AudioBuffer, Sample};

/// Parameters for a simple varispeed linear-interpolation resampler.
///
/// Output sample `n` reads source position `p = n * ratio` using linear
/// interpolation (treating missing taps past the end of the buffer as silence,
/// matching [`crate::sampler`]'s One Shot linear interpolation). No
/// anti-aliasing low-pass filter is applied.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ResamplerSpec {
    /// Playback-speed multiplier (finite and strictly positive, `> 0.0`).
    /// `ratio > 1.0` plays faster, shorter, and higher in pitch;
    /// `ratio < 1.0` plays slower, longer, and lower in pitch.
    pub ratio: f64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ResamplerError {
    InvalidRatio,
    NonFinite,
    Allocation,
}

impl core::fmt::Display for ResamplerError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for ResamplerError {}

/// Resamples every channel independently at constant speed multiplier `spec.ratio`
/// using linear interpolation without anti-aliasing filtering.
///
/// For empty input (`0` frames), returns an empty buffer with the same channel
/// count. For non-empty input, output length is
/// `floor(input.frame_count() / ratio).max(1)`. Floating-point position
/// calculation and linear interpolation classify this operation as `Pure`.
/// Each output sample is quantized once to signed Q4.28 using ties-to-even
/// rounding and saturation.
pub fn resampler(input: &AudioBuffer, spec: ResamplerSpec) -> Result<AudioBuffer, ResamplerError> {
    if !spec.ratio.is_finite() || spec.ratio <= 0.0 {
        return Err(ResamplerError::InvalidRatio);
    }

    let channel_count = input.channel_count();
    let input_frames = input.frame_count();
    if input_frames == 0 {
        return AudioBuffer::silence(channel_count, 0).map_err(|_| ResamplerError::Allocation);
    }

    let out_frames_f = (input_frames as f64 / spec.ratio).floor();
    if !out_frames_f.is_finite() || out_frames_f > usize::MAX as f64 {
        return Err(ResamplerError::Allocation);
    }
    let out_frames = (out_frames_f as usize).max(1);

    let mut channels = Vec::new();
    channels
        .try_reserve_exact(channel_count)
        .map_err(|_| ResamplerError::Allocation)?;

    let q28 = Sample::ONE.raw() as f64;

    for channel_index in 0..channel_count {
        let source = input
            .channel(channel_index)
            .ok_or(ResamplerError::Allocation)?;
        let mut out_channel = Vec::new();
        out_channel
            .try_reserve_exact(out_frames)
            .map_err(|_| ResamplerError::Allocation)?;

        for n in 0..out_frames {
            let p = n as f64 * spec.ratio;
            if !p.is_finite() || p < 0.0 {
                return Err(ResamplerError::NonFinite);
            }
            let left_f = p.floor();
            let fraction = p - left_f;
            let a = if left_f <= usize::MAX as f64 {
                source.get(left_f as usize).map_or(0, |sample| sample.raw()) as f64
            } else {
                0.0
            };
            let b = if left_f <= usize::MAX as f64 {
                (left_f as usize)
                    .checked_add(1)
                    .and_then(|idx| source.get(idx))
                    .map_or(0, |sample| sample.raw()) as f64
            } else {
                0.0
            };
            let raw = a + (b - a) * fraction;
            if !raw.is_finite() {
                return Err(ResamplerError::NonFinite);
            }
            let sample = Sample::from_f64(raw / q28).ok_or(ResamplerError::NonFinite)?;
            out_channel.push(sample);
        }

        channels.push(out_channel);
    }

    AudioBuffer::from_channels(channels).map_err(|_| ResamplerError::Allocation)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        AudioGraph, AudioOp, GraphError, MemoryRenderCache, Reproducibility, SineSpec, sine,
    };
    use functone_core::{FrameCount, FramePosition, PositionedAudio, SampleRate};
    use std::sync::Arc;

    fn sample_rate() -> SampleRate {
        SampleRate::new(48_000).unwrap()
    }

    fn zero_crossing_rate(samples: &[Sample]) -> f64 {
        let crossings = samples
            .windows(2)
            .filter(|pair| {
                let a = pair[0].raw();
                let b = pair[1].raw();
                (a <= 0 && b > 0) || (a >= 0 && b < 0)
            })
            .count();
        crossings as f64 / samples.len() as f64
    }

    #[test]
    fn unity_ratio_matches_input_bit_for_bit_across_channels() {
        let stereo = AudioBuffer::from_channels(vec![
            vec![
                Sample::MIN,
                Sample::NEG_ONE,
                Sample::SILENCE,
                Sample::ONE,
                Sample::MAX,
            ],
            vec![
                Sample::from_raw(-123_456),
                Sample::from_raw(7),
                Sample::from_raw(999_999),
                Sample::from_raw(-1),
                Sample::from_raw(42),
            ],
        ])
        .unwrap();

        let out = resampler(&stereo, ResamplerSpec { ratio: 1.0 }).unwrap();
        assert_eq!(out, stereo);
    }

    #[test]
    fn double_and_half_ratios_scale_length_and_zero_crossing_frequency() {
        let rate = sample_rate();
        let tone = sine(SineSpec {
            frequency_hz: 400.0,
            amplitude: Sample::from_f64(0.8).unwrap(),
            frames: FrameCount::new(4_800),
            sample_rate: rate,
            phase_cycles: 0.0,
        })
        .unwrap();
        let base_zcr = zero_crossing_rate(tone.channel(0).unwrap());

        let fast = resampler(&tone, ResamplerSpec { ratio: 2.0 }).unwrap();
        assert_eq!(fast.channel_count(), 1);
        assert_eq!(fast.frame_count(), 2_400);
        let fast_zcr = zero_crossing_rate(fast.channel(0).unwrap());
        assert!(
            ((fast_zcr / base_zcr) - 2.0).abs() < 0.02,
            "expected ~2x zero-crossing rate at ratio=2.0: base={base_zcr}, fast={fast_zcr}"
        );

        let slow = resampler(&tone, ResamplerSpec { ratio: 0.5 }).unwrap();
        assert_eq!(slow.channel_count(), 1);
        assert_eq!(slow.frame_count(), 9_600);
        let slow_zcr = zero_crossing_rate(slow.channel(0).unwrap());
        assert!(
            ((slow_zcr / base_zcr) - 0.5).abs() < 0.02,
            "expected ~0.5x zero-crossing rate at ratio=0.5: base={base_zcr}, slow={slow_zcr}"
        );
    }

    #[test]
    fn tail_interpolation_and_extreme_ratios_stay_in_bounds_and_finite() {
        let input = AudioBuffer::from_channels(vec![vec![
            Sample::from_raw(100),
            Sample::from_raw(200),
            Sample::from_raw(400),
        ]])
        .unwrap();

        // ratio = 0.5 => out_frames = 6; p = 0.0, 0.5, 1.0, 1.5, 2.0, 2.5.
        // At p = 2.5, right tap (index 3) is out of range => silence (0), so 0.5 * 400 = 200.
        let slow = resampler(&input, ResamplerSpec { ratio: 0.5 }).unwrap();
        assert_eq!(
            slow.channel(0).unwrap(),
            &[100, 150, 200, 300, 400, 200].map(Sample::from_raw)
        );

        // Non-integer ratio near end of buffer.
        let fractional = resampler(&input, ResamplerSpec { ratio: 0.7 }).unwrap();
        assert_eq!(fractional.frame_count(), 4);

        // Very large ratio on non-empty input clamps output length to at least 1 frame.
        let tiny = resampler(&input, ResamplerSpec { ratio: 1_000.0 }).unwrap();
        assert_eq!(tiny.frame_count(), 1);
        assert_eq!(tiny.channel(0).unwrap(), &[Sample::from_raw(100)]);

        // Multichannel independence.
        let stereo = AudioBuffer::from_channels(vec![
            vec![Sample::from_raw(100), Sample::from_raw(200)],
            vec![Sample::SILENCE, Sample::SILENCE],
        ])
        .unwrap();
        let stereo_out = resampler(&stereo, ResamplerSpec { ratio: 0.5 }).unwrap();
        assert_eq!(stereo_out.channel_count(), 2);
        assert_eq!(stereo_out.frame_count(), 4);
        assert!(
            stereo_out
                .channel(1)
                .unwrap()
                .iter()
                .all(|&s| s == Sample::SILENCE)
        );
    }

    #[test]
    fn rejects_invalid_ratio_and_handles_empty_input() {
        let input = AudioBuffer::from_channels(vec![vec![Sample::ONE; 8]]).unwrap();
        let empty = AudioBuffer::silence(2, 0).unwrap();

        let empty_out = resampler(&empty, ResamplerSpec { ratio: 2.0 }).unwrap();
        assert_eq!(empty_out.channel_count(), 2);
        assert_eq!(empty_out.frame_count(), 0);

        for bad_ratio in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -2.0, -1e-9, 0.0] {
            assert_eq!(
                resampler(&input, ResamplerSpec { ratio: bad_ratio }),
                Err(ResamplerError::InvalidRatio)
            );
            assert_eq!(
                resampler(&empty, ResamplerSpec { ratio: bad_ratio }),
                Err(ResamplerError::InvalidRatio)
            );
        }
    }

    #[test]
    fn graph_node_preserves_position_is_pure_and_caches_by_ratio() {
        let rate = sample_rate();
        let source = Arc::new(
            PositionedAudio::new(
                FramePosition::new(-14),
                AudioBuffer::from_channels(vec![vec![
                    Sample::from_f64(0.2).unwrap(),
                    Sample::from_f64(0.6).unwrap(),
                    Sample::from_f64(-0.4).unwrap(),
                    Sample::from_f64(-0.8).unwrap(),
                ]])
                .unwrap(),
            )
            .unwrap(),
        );
        let spec = ResamplerSpec { ratio: 0.5 };

        let mut graph = AudioGraph::default();
        assert_eq!(
            graph.add_node(2, AudioOp::Resampler(spec), 0, 1),
            Err(GraphError::InvalidPort)
        );
        graph
            .add_node(1, AudioOp::Source(source.clone()), 0, 1)
            .unwrap();
        graph.add_node(2, AudioOp::Resampler(spec), 1, 1).unwrap();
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
        assert_eq!(uncached.start(), FramePosition::new(-14));
        assert_eq!(
            uncached.buffer(),
            &resampler(source.buffer(), spec).unwrap()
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

        let mut g_changed = AudioGraph::default();
        g_changed
            .add_node(1, AudioOp::Source(source.clone()), 0, 1)
            .unwrap();
        g_changed
            .add_node(2, AudioOp::Resampler(ResamplerSpec { ratio: 1.5 }), 1, 1)
            .unwrap();
        g_changed.connect(1, 0, 2, 0).unwrap();
        let before_ratio = cache.stats().renders;
        let rendered = g_changed
            .render_cached((2, 0), rate, "native-v1", &mut cache)
            .unwrap();
        assert_eq!(cache.stats().renders, before_ratio + 1);
        assert_ne!(*rendered, *cached);

        let mut bad_graph = AudioGraph::default();
        bad_graph
            .add_node(1, AudioOp::Source(source), 0, 1)
            .unwrap();
        bad_graph
            .add_node(2, AudioOp::Resampler(ResamplerSpec { ratio: 0.0 }), 1, 1)
            .unwrap();
        bad_graph.connect(1, 0, 2, 0).unwrap();
        assert_eq!(bad_graph.render((2, 0)), Err(GraphError::RenderFailure));
    }
}
