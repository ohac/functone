//! Deterministic sine-wave panning for Mono and Stereo signals.

use functone_core::{AudioBuffer, Sample, SampleRate};

use crate::modulation::{ModulationError, sine, validate_modulation_parameters};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AutoPanSpec {
    pub rate_hz: f64,
    pub depth: f64,
    pub phase_cycles: f64,
    pub sample_rate: SampleRate,
}

/// Applies equal-power panning to Mono or attenuation-only auto balance to Stereo.
pub fn auto_pan(input: &AudioBuffer, spec: AutoPanSpec) -> Result<AudioBuffer, ModulationError> {
    validate_modulation_parameters(
        spec.rate_hz,
        spec.depth,
        spec.phase_cycles,
        spec.sample_rate,
    )?;
    let channels = input.channel_count();
    if !(1..=2).contains(&channels) {
        return Err(ModulationError::UnsupportedChannels);
    }
    let left_source = input
        .channel(0)
        .ok_or(ModulationError::UnsupportedChannels)?;
    let right_source = if channels == 1 {
        None
    } else {
        Some(
            input
                .channel(1)
                .ok_or(ModulationError::UnsupportedChannels)?,
        )
    };
    let mut left = Vec::new();
    let mut right = Vec::new();
    left.try_reserve_exact(input.frame_count())
        .map_err(|_| ModulationError::Allocation)?;
    right
        .try_reserve_exact(input.frame_count())
        .map_err(|_| ModulationError::Allocation)?;

    for frame in 0..input.frame_count() {
        let s = sine(frame, spec.rate_hz, spec.phase_cycles, spec.sample_rate);
        let pan = spec.depth * s;
        if let Some(right_source) = right_source {
            let left_gain = 1.0 - pan.max(0.0);
            let right_gain = 1.0 + pan.min(0.0);
            left.push(
                Sample::from_f64(left_source[frame].to_f64() * left_gain)
                    .ok_or(ModulationError::NonFinite)?,
            );
            right.push(
                Sample::from_f64(right_source[frame].to_f64() * right_gain)
                    .ok_or(ModulationError::NonFinite)?,
            );
        } else {
            let left_gain = ((1.0 - pan) * 0.5).sqrt();
            let right_gain = ((1.0 + pan) * 0.5).sqrt();
            let sample = left_source[frame].to_f64();
            left.push(Sample::from_f64(sample * left_gain).ok_or(ModulationError::NonFinite)?);
            right.push(Sample::from_f64(sample * right_gain).ok_or(ModulationError::NonFinite)?);
        }
    }
    AudioBuffer::from_channels(vec![left, right]).map_err(|_| ModulationError::Allocation)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AudioGraph, AudioOp, MemoryRenderCache};
    use functone_core::{FramePosition, PositionedAudio};
    use std::sync::Arc;

    fn rate() -> SampleRate {
        SampleRate::new(48_000).unwrap()
    }
    fn mono(samples: &[f64]) -> AudioBuffer {
        AudioBuffer::from_channels(vec![
            samples
                .iter()
                .map(|&v| Sample::from_f64(v).unwrap())
                .collect(),
        ])
        .unwrap()
    }
    fn stereo(left: &[f64], right: &[f64]) -> AudioBuffer {
        AudioBuffer::from_channels(vec![
            left.iter().map(|&v| Sample::from_f64(v).unwrap()).collect(),
            right
                .iter()
                .map(|&v| Sample::from_f64(v).unwrap())
                .collect(),
        ])
        .unwrap()
    }
    fn spec(phase_cycles: f64, depth: f64) -> AutoPanSpec {
        AutoPanSpec {
            rate_hz: 12_000.0,
            depth,
            phase_cycles,
            sample_rate: rate(),
        }
    }

    #[test]
    fn mono_uses_equal_power_center_and_left_right_extremes() {
        let source = mono(&[1.0; 4]);
        let output = auto_pan(&source, spec(0.0, 1.0)).unwrap();
        let left = output.channel(0).unwrap();
        let right = output.channel(1).unwrap();
        assert!((left[0].to_f64() - 2.0_f64.sqrt().recip()).abs() < 2.0e-8); // center
        assert_eq!(left[1].raw(), 0); // hard right
        assert_eq!(right[1], Sample::ONE);
        assert_eq!(left[2], right[2]); // center
        assert_eq!(left[3], Sample::ONE); // hard left
        assert_eq!(right[3].raw(), 0);
    }

    #[test]
    fn stereo_auto_balance_attenuates_only_and_never_crossfeeds() {
        let source = stereo(&[0.5; 4], &[0.25; 4]);
        let output = auto_pan(&source, spec(0.0, 1.0)).unwrap();
        assert_eq!(output.channel(0).unwrap()[1].raw(), 0); // pan right attenuates left only
        assert_eq!(output.channel(1).unwrap()[1], source.channel(1).unwrap()[1]);
        assert_eq!(output.channel(0).unwrap()[3], source.channel(0).unwrap()[3]);
        assert_eq!(output.channel(1).unwrap()[3].raw(), 0);
    }

    #[test]
    fn depth_zero_is_equal_power_for_mono_and_bit_exact_stereo() {
        let mono_input = mono(&[0.5, -0.5]);
        let mono_output = auto_pan(&mono_input, spec(0.25, 0.0)).unwrap();
        assert_eq!(
            mono_output.channel(0).unwrap(),
            mono_output.channel(1).unwrap()
        );
        assert!(
            (mono_output.channel(0).unwrap()[0].to_f64() - 0.5 / 2.0_f64.sqrt()).abs() < 2.0e-8
        );
        let stereo_input = stereo(&[0.5, -0.2], &[0.1, -0.4]);
        assert_eq!(
            auto_pan(&stereo_input, spec(0.25, 0.0)).unwrap(),
            stereo_input
        );
    }

    #[test]
    fn zero_rate_holds_the_requested_static_pan_phase() {
        let input = mono(&[0.5, 0.25]);
        let right = auto_pan(
            &input,
            AutoPanSpec {
                rate_hz: 0.0,
                depth: 1.0,
                phase_cycles: 0.25,
                sample_rate: rate(),
            },
        )
        .unwrap();
        assert!(
            right
                .channel(0)
                .unwrap()
                .iter()
                .all(|sample| sample.raw() == 0)
        );
        assert_eq!(right.channel(1).unwrap(), input.channel(0).unwrap());

        let left = auto_pan(
            &input,
            AutoPanSpec {
                phase_cycles: 0.75,
                ..AutoPanSpec {
                    rate_hz: 0.0,
                    depth: 1.0,
                    phase_cycles: 0.0,
                    sample_rate: rate(),
                }
            },
        )
        .unwrap();
        assert_eq!(left.channel(0).unwrap(), input.channel(0).unwrap());
        assert!(
            left.channel(1)
                .unwrap()
                .iter()
                .all(|sample| sample.raw() == 0)
        );
    }

    #[test]
    fn empty_silent_and_one_sided_stereo_keep_contract() {
        let empty = stereo(&[], &[]);
        let output = auto_pan(&empty, spec(0.0, 0.5)).unwrap();
        assert_eq!(output.channel_count(), 2);
        assert_eq!(output.frame_count(), 0);
        let one_sided = stereo(&[0.2, 0.3], &[0.0, 0.0]);
        let result = auto_pan(&one_sided, spec(0.2, 0.5)).unwrap();
        assert!(
            result
                .channel(1)
                .unwrap()
                .iter()
                .all(|sample| sample.raw() == 0)
        );
    }

    #[test]
    fn rejects_three_channels_and_invalid_parameters() {
        let triple = AudioBuffer::from_channels(vec![
            vec![Sample::ONE],
            vec![Sample::ONE],
            vec![Sample::ONE],
        ])
        .unwrap();
        let valid = spec(0.0, 0.5);
        assert_eq!(
            auto_pan(&triple, valid),
            Err(ModulationError::UnsupportedChannels)
        );
        for invalid in [
            AutoPanSpec {
                rate_hz: -0.01,
                ..valid
            },
            AutoPanSpec {
                rate_hz: f64::from(rate().get()) / 2.0,
                ..valid
            },
            AutoPanSpec {
                depth: f64::NAN,
                ..valid
            },
            AutoPanSpec {
                depth: -0.1,
                ..valid
            },
            AutoPanSpec {
                phase_cycles: f64::INFINITY,
                ..valid
            },
        ] {
            assert!(auto_pan(&mono(&[1.0]), invalid).is_err());
        }
    }

    #[test]
    fn graph_preserves_position_and_cache_key_tracks_every_parameter() {
        fn render(spec: AutoPanSpec, cache: &mut MemoryRenderCache) {
            let positioned =
                Arc::new(PositionedAudio::new(FramePosition::new(987), mono(&[0.25; 16])).unwrap());
            let mut graph = AudioGraph::default();
            graph
                .add_node(1, AudioOp::Source(positioned), 0, 1)
                .unwrap();
            graph.add_node(2, AudioOp::AutoPan(spec), 1, 1).unwrap();
            graph.connect(1, 0, 2, 0).unwrap();
            let output = graph
                .render_cached((2, 0), spec.sample_rate, "native", cache)
                .unwrap();
            assert_eq!(output.start(), FramePosition::new(987));
            assert_eq!(output.buffer().channel_count(), 2);
        }

        let base = spec(0.0, 0.8);
        let mut cache = MemoryRenderCache::default();
        render(base, &mut cache);
        for changed in [
            AutoPanSpec {
                rate_hz: 0.7,
                ..base
            },
            AutoPanSpec { depth: 0.5, ..base },
            AutoPanSpec {
                phase_cycles: 0.25,
                ..base
            },
            AutoPanSpec {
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
