//! Offline-only reverse reverb (pre-reverb swell) effect.
//!
//! Because this effect reverses the entire input buffer in time before applying
//! reverberation and reverses the result back, reverberation swells *before*
//! each dry event (non-causal pre-reverb). This requires access to future
//! samples and therefore cannot be realized in a causal realtime audio engine;
//! it is strictly an offline effect.

use crate::{ReverbError, ReverbSpec, reverb, reverse};
use functone_core::{AudioBuffer, SampleRate};

/// Parameters for an offline-only multichannel reverse reverb (pre-reverb).
///
/// Parameter semantics and valid ranges match [`ReverbSpec`]:
/// - `room_size`: `[0.0, 1.0]`
/// - `damping`: `[0.0, 1.0]`
/// - `mix`: `[0.0, 1.0]` (`dry * (1.0 - mix) + processed * mix`)
/// - `sample_rate`: explicit sample rate used by [`crate::reverb`]
///
/// This is an offline-only, non-causal effect that cannot be realized in
/// realtime.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ReverseReverbSpec {
    /// Comb-filter feedback amount in `[0.0, 1.0]`, matching [`ReverbSpec::room_size`].
    pub room_size: f64,
    /// Comb-loop low-pass damping amount in `[0.0, 1.0]`, matching [`ReverbSpec::damping`].
    pub damping: f64,
    /// Dry/wet mix in `[0.0, 1.0]` (`0.0` = dry only, `1.0` = wet only).
    pub mix: f64,
    /// Explicit sample rate passed to [`crate::reverb`].
    pub sample_rate: SampleRate,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReverseReverbError {
    InvalidRoomSize,
    InvalidDamping,
    InvalidMix,
    NonFinite,
    Allocation,
}

impl core::fmt::Display for ReverseReverbError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for ReverseReverbError {}

/// Applies offline-only reverse reverb (pre-reverb) to every channel
/// independently.
///
/// Processing consists of three stages reusing existing DSP components:
/// 1. Time-reverse `input` via [`crate::reverse`].
/// 2. Apply [`crate::reverb`] with the corresponding [`ReverbSpec`] parameters.
/// 3. Time-reverse the result back via [`crate::reverse`].
///
/// Because reverberation is computed on the time-reversed buffer, tails appear
/// as swells preceding the original sound—an inherently non-causal, offline-only
/// effect that cannot be realized in realtime. Output channel count and frame
/// count match `input`, and floating-point reverb processing classifies this
/// operation as `Pure`.
pub fn reverse_reverb(
    input: &AudioBuffer,
    spec: ReverseReverbSpec,
) -> Result<AudioBuffer, ReverseReverbError> {
    if !spec.room_size.is_finite() || !(0.0..=1.0).contains(&spec.room_size) {
        return Err(ReverseReverbError::InvalidRoomSize);
    }
    if !spec.damping.is_finite() || !(0.0..=1.0).contains(&spec.damping) {
        return Err(ReverseReverbError::InvalidDamping);
    }
    if !spec.mix.is_finite() || !(0.0..=1.0).contains(&spec.mix) {
        return Err(ReverseReverbError::InvalidMix);
    }

    if input.frame_count() == 0 {
        return AudioBuffer::silence(input.channel_count(), 0)
            .map_err(|_| ReverseReverbError::Allocation);
    }

    let reversed = reverse(input).map_err(|_| ReverseReverbError::Allocation)?;
    let reverbed = reverb(
        &reversed,
        ReverbSpec {
            room_size: spec.room_size,
            damping: spec.damping,
            mix: spec.mix,
            sample_rate: spec.sample_rate,
        },
    )
    .map_err(|err| match err {
        ReverbError::InvalidRoomSize => ReverseReverbError::InvalidRoomSize,
        ReverbError::InvalidDamping => ReverseReverbError::InvalidDamping,
        ReverbError::InvalidMix => ReverseReverbError::InvalidMix,
        ReverbError::NonFinite => ReverseReverbError::NonFinite,
        ReverbError::Allocation => ReverseReverbError::Allocation,
    })?;
    reverse(&reverbed).map_err(|_| ReverseReverbError::Allocation)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{Measurement, level_statistics};
    use crate::{AudioGraph, AudioOp, GraphError, MemoryRenderCache, Reproducibility};
    use functone_core::{FramePosition, FrameRange, PositionedAudio, Sample};
    use std::sync::Arc;

    fn sample_rate() -> SampleRate {
        SampleRate::new(48_000).unwrap()
    }

    fn impulse_at(frames: usize, position: usize) -> AudioBuffer {
        let mut ch = vec![Sample::SILENCE; frames];
        ch[position] = Sample::ONE;
        AudioBuffer::from_channels(vec![ch]).unwrap()
    }

    fn rms_linear(audio: &PositionedAudio, range: FrameRange) -> f64 {
        let stats = level_statistics(audio, Some(range)).unwrap();
        match stats.channels[0].rms_linear {
            Measurement::Finite(value) => value,
            other => panic!("expected finite RMS, got {other:?}"),
        }
    }

    #[test]
    fn late_impulse_produces_pre_impulse_swell_and_post_impulse_silence() {
        let rate = sample_rate();
        let frames = 48_000_usize;
        let impulse_pos = 40_000_usize;
        let input = impulse_at(frames, impulse_pos);

        let output = reverse_reverb(
            &input,
            ReverseReverbSpec {
                room_size: 0.75,
                damping: 0.3,
                mix: 1.0,
                sample_rate: rate,
            },
        )
        .unwrap();
        assert_eq!(output.channel_count(), 1);
        assert_eq!(output.frame_count(), frames);

        // Post-impulse region must remain exact silence (non-causal tail precedes impulse only).
        assert!(
            output.channel(0).unwrap()[impulse_pos + 1..]
                .iter()
                .all(|&s| s == Sample::SILENCE),
            "expected silence after the late impulse"
        );

        // Pre-impulse region must exhibit growing (swelling) energy approaching the impulse.
        let positioned = PositionedAudio::new(FramePosition::new(0), output).unwrap();
        let far_pre =
            FrameRange::new(FramePosition::new(2_000), FramePosition::new(14_000)).unwrap();
        let near_pre =
            FrameRange::new(FramePosition::new(26_000), FramePosition::new(38_000)).unwrap();
        let far_rms = rms_linear(&positioned, far_pre);
        let near_rms = rms_linear(&positioned, near_pre);

        assert!(
            far_rms > 0.0,
            "expected pre-reverb energy far before impulse, got {far_rms}"
        );
        assert!(
            near_rms > 1e-3,
            "expected strong pre-reverb swell near impulse, got {near_rms}"
        );
        assert!(
            near_rms > far_rms,
            "expected pre-reverb to swell toward impulse: far={far_rms}, near={near_rms}"
        );
    }

    #[test]
    fn silence_returns_silence_mix_zero_returns_input_and_channels_are_independent() {
        let rate = sample_rate();
        let spec = ReverseReverbSpec {
            room_size: 0.8,
            damping: 0.4,
            mix: 0.7,
            sample_rate: rate,
        };

        // Silent inputs of various lengths stay exact silence and preserve frame counts.
        for frames in [0_usize, 1, 127, 4_096] {
            let silent = AudioBuffer::silence(2, frames).unwrap();
            let out = reverse_reverb(&silent, spec).unwrap();
            assert_eq!(out.channel_count(), 2);
            assert_eq!(out.frame_count(), frames);
            assert_eq!(out, silent);
        }

        // mix = 0.0 returns input unchanged bit-for-bit.
        let mut left = vec![Sample::SILENCE; 4_096];
        left[3_500] = Sample::ONE;
        left[1_234] = Sample::from_f64(-0.5).unwrap();
        let right = vec![Sample::SILENCE; 4_096];
        let stereo = AudioBuffer::from_channels(vec![left, right]).unwrap();

        let dry = reverse_reverb(
            &stereo,
            ReverseReverbSpec {
                room_size: 0.85,
                damping: 0.25,
                mix: 0.0,
                sample_rate: rate,
            },
        )
        .unwrap();
        assert_eq!(dry, stereo);

        // Multichannel independence and determinism.
        let wet_a = reverse_reverb(&stereo, ReverseReverbSpec { mix: 1.0, ..spec }).unwrap();
        let wet_b = reverse_reverb(&stereo, ReverseReverbSpec { mix: 1.0, ..spec }).unwrap();
        assert_eq!(wet_a, wet_b);
        assert_eq!(wet_a.frame_count(), stereo.frame_count());
        assert!(
            wet_a
                .channel(0)
                .unwrap()
                .iter()
                .any(|&s| s != Sample::SILENCE)
        );
        assert!(
            wet_a
                .channel(1)
                .unwrap()
                .iter()
                .all(|&s| s == Sample::SILENCE)
        );
    }

    #[test]
    fn rejects_invalid_parameters() {
        let rate = sample_rate();
        let input = impulse_at(64, 50);
        let empty = AudioBuffer::silence(2, 0).unwrap();
        let valid = ReverseReverbSpec {
            room_size: 0.5,
            damping: 0.5,
            mix: 0.5,
            sample_rate: rate,
        };

        for bad_room in [
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            -1e-9,
            1.0 + 1e-9,
            2.0,
        ] {
            let spec = ReverseReverbSpec {
                room_size: bad_room,
                ..valid
            };
            assert_eq!(
                reverse_reverb(&input, spec),
                Err(ReverseReverbError::InvalidRoomSize)
            );
            assert_eq!(
                reverse_reverb(&empty, spec),
                Err(ReverseReverbError::InvalidRoomSize)
            );
        }

        for bad_damping in [
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            -1e-9,
            1.0 + 1e-9,
            2.0,
        ] {
            let spec = ReverseReverbSpec {
                damping: bad_damping,
                ..valid
            };
            assert_eq!(
                reverse_reverb(&input, spec),
                Err(ReverseReverbError::InvalidDamping)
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
            let spec = ReverseReverbSpec {
                mix: bad_mix,
                ..valid
            };
            assert_eq!(
                reverse_reverb(&input, spec),
                Err(ReverseReverbError::InvalidMix)
            );
        }
    }

    #[test]
    fn graph_node_preserves_position_is_pure_and_caches_by_all_parameters() {
        let rate = sample_rate();
        let spec = ReverseReverbSpec {
            room_size: 0.6,
            damping: 0.3,
            mix: 0.5,
            sample_rate: rate,
        };
        let source = Arc::new(
            PositionedAudio::new(FramePosition::new(-20), impulse_at(4_096, 3_800)).unwrap(),
        );

        let mut graph = AudioGraph::default();
        assert_eq!(
            graph.add_node(2, AudioOp::ReverseReverb(spec), 0, 1),
            Err(GraphError::InvalidPort)
        );
        assert_eq!(
            graph.add_node(2, AudioOp::ReverseReverb(spec), 2, 1),
            Err(GraphError::InvalidPort)
        );
        graph
            .add_node(1, AudioOp::Source(source.clone()), 0, 1)
            .unwrap();
        graph
            .add_node(2, AudioOp::ReverseReverb(spec), 1, 1)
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
            &reverse_reverb(source.buffer(), spec).unwrap()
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
            ReverseReverbSpec {
                room_size: 0.85,
                ..spec
            },
            ReverseReverbSpec {
                damping: 0.75,
                ..spec
            },
            ReverseReverbSpec { mix: 0.8, ..spec },
            ReverseReverbSpec {
                sample_rate: SampleRate::new(44_100).unwrap(),
                ..spec
            },
        ];
        for variant in variants {
            let mut g = AudioGraph::default();
            g.add_node(1, AudioOp::Source(source.clone()), 0, 1)
                .unwrap();
            g.add_node(2, AudioOp::ReverseReverb(variant), 1, 1)
                .unwrap();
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
                AudioOp::ReverseReverb(ReverseReverbSpec {
                    room_size: 1.5,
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
