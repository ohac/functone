//! Deterministic sine-wave amplitude modulation.

use functone_core::{AudioBuffer, Sample, SampleRate};

use crate::modulation::{ModulationError, sine, validate_modulation_parameters};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TremoloSpec {
    pub rate_hz: f64,
    pub depth: f64,
    pub phase_cycles: f64,
    pub sample_rate: SampleRate,
}

/// Applies a shared, non-boosting gain LFO to all input channels.
pub fn tremolo(input: &AudioBuffer, spec: TremoloSpec) -> Result<AudioBuffer, ModulationError> {
    validate_modulation_parameters(
        spec.rate_hz,
        spec.depth,
        spec.phase_cycles,
        spec.sample_rate,
    )?;
    if spec.depth == 0.0 {
        return Ok(input.clone());
    }

    let mut channels = Vec::new();
    channels
        .try_reserve_exact(input.channel_count())
        .map_err(|_| ModulationError::Allocation)?;
    for channel_index in 0..input.channel_count() {
        let source = input
            .channel(channel_index)
            .ok_or(ModulationError::Allocation)?;
        let mut output = Vec::new();
        output
            .try_reserve_exact(source.len())
            .map_err(|_| ModulationError::Allocation)?;
        for (frame, sample) in source.iter().enumerate() {
            let s = sine(frame, spec.rate_hz, spec.phase_cycles, spec.sample_rate);
            let gain = 1.0 - spec.depth * (1.0 - s) * 0.5;
            let value = sample.to_f64() * gain;
            output.push(Sample::from_f64(value).ok_or(ModulationError::NonFinite)?);
        }
        channels.push(output);
    }
    AudioBuffer::from_channels(channels).map_err(|_| ModulationError::Allocation)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AudioGraph, AudioOp, MemoryRenderCache};
    use functone_core::{FramePosition, PositionedAudio, Sample};
    use std::sync::Arc;

    fn rate() -> SampleRate {
        SampleRate::new(48_000).unwrap()
    }

    fn input(channels: Vec<Vec<Sample>>) -> AudioBuffer {
        AudioBuffer::from_channels(channels).unwrap()
    }

    #[test]
    fn gain_depth_period_and_shared_stereo_modulation_match_contract() {
        let source = Sample::from_f64(0.8).unwrap();
        let audio = input(vec![vec![source; 4], vec![source; 4]]);
        let output = tremolo(
            &audio,
            TremoloSpec {
                rate_hz: 12_000.0,
                depth: 1.0,
                phase_cycles: 0.0,
                sample_rate: rate(),
            },
        )
        .unwrap();
        let left = output.channel(0).unwrap();
        let right = output.channel(1).unwrap();
        assert_eq!(left[0].raw(), source.raw() / 2); // s=0: midpoint of the gain range.
        assert_eq!(left[1], source); // s=1: gain maximum.
        assert_eq!(left[2].raw(), source.raw() / 2); // s=0.
        assert_eq!(left[3].raw(), 0); // s=-1: gain minimum.
        assert_eq!(left, right);
    }

    #[test]
    fn depth_zero_is_exact_and_rate_zero_uses_the_given_phase() {
        let source = Sample::from_f64(0.625).unwrap();
        let audio = input(vec![vec![source; 3]]);
        let unchanged = tremolo(
            &audio,
            TremoloSpec {
                rate_hz: 0.0,
                depth: 0.0,
                phase_cycles: f64::MAX,
                sample_rate: rate(),
            },
        )
        .unwrap();
        assert_eq!(unchanged, audio);

        let static_output = tremolo(
            &audio,
            TremoloSpec {
                rate_hz: 0.0,
                depth: 1.0,
                phase_cycles: 0.75,
                sample_rate: rate(),
            },
        )
        .unwrap();
        assert!(
            static_output
                .channel(0)
                .unwrap()
                .iter()
                .all(|&sample| sample.raw() == 0)
        );
    }

    #[test]
    fn rejects_invalid_parameters_and_preserves_empty_shape() {
        let empty = input(vec![Vec::new(), Vec::new()]);
        for spec in [
            TremoloSpec {
                rate_hz: -1.0,
                depth: 0.5,
                phase_cycles: 0.0,
                sample_rate: rate(),
            },
            TremoloSpec {
                rate_hz: f64::from(rate().get()) * 0.5,
                depth: 0.5,
                phase_cycles: 0.0,
                sample_rate: rate(),
            },
            TremoloSpec {
                rate_hz: 0.0,
                depth: 1.1,
                phase_cycles: 0.0,
                sample_rate: rate(),
            },
            TremoloSpec {
                rate_hz: 0.0,
                depth: 0.5,
                phase_cycles: f64::NAN,
                sample_rate: rate(),
            },
        ] {
            assert!(tremolo(&empty, spec).is_err());
        }
        assert_eq!(
            tremolo(
                &empty,
                TremoloSpec {
                    rate_hz: 0.0,
                    depth: 0.5,
                    phase_cycles: 0.0,
                    sample_rate: rate()
                }
            )
            .unwrap()
            .channel_count(),
            2
        );
    }

    #[test]
    fn graph_preserves_position_and_cache_key_tracks_every_parameter() {
        fn render(spec: TremoloSpec, cache: &mut MemoryRenderCache) {
            let source = input(vec![vec![Sample::ONE; 16]]);
            let positioned =
                Arc::new(PositionedAudio::new(FramePosition::new(321), source).unwrap());
            let mut graph = AudioGraph::default();
            graph
                .add_node(1, AudioOp::Source(positioned), 0, 1)
                .unwrap();
            graph.add_node(2, AudioOp::Tremolo(spec), 1, 1).unwrap();
            graph.connect(1, 0, 2, 0).unwrap();
            let output = graph
                .render_cached((2, 0), spec.sample_rate, "native", cache)
                .unwrap();
            assert_eq!(output.start(), FramePosition::new(321));
            assert_eq!(output.buffer().channel_count(), 1);
        }

        let base = TremoloSpec {
            rate_hz: 4.0,
            depth: 0.5,
            phase_cycles: 0.0,
            sample_rate: rate(),
        };
        let mut cache = MemoryRenderCache::default();
        render(base, &mut cache);
        for changed in [
            TremoloSpec {
                rate_hz: 3.0,
                ..base
            },
            TremoloSpec {
                depth: 0.75,
                ..base
            },
            TremoloSpec {
                phase_cycles: 0.25,
                ..base
            },
            TremoloSpec {
                sample_rate: SampleRate::new(44_100).unwrap(),
                ..base
            },
        ] {
            render(changed, &mut cache);
        }
        assert_eq!(cache.stats().misses, 7);
        assert_eq!(cache.stats().hits, 3);
    }
}
