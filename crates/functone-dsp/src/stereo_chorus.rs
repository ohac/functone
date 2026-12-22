//! Stereo chorus using independent left/right modulated fractional delays.

use functone_core::{AudioBuffer, SampleRate};

use crate::modulated_delay::{
    ModulatedDelayChannelPlan, ModulatedDelayError, ModulatedDelaySpec,
    modulated_delay_buffer_plan, render_modulated_delay_channel,
};

/// Parameters for a two-channel chorus with a phase-offset right LFO.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StereoChorusSpec {
    pub base_delay_seconds: f64,
    pub depth_seconds: f64,
    pub rate_hz: f64,
    pub phase_cycles: f64,
    /// Right-channel LFO offset in cycles, from zero through one.
    pub phase_offset_cycles: f64,
    pub mix: f64,
    pub sample_rate: SampleRate,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StereoChorusError {
    InvalidBaseDelay,
    InvalidDepth,
    InvalidRate,
    InvalidPhase,
    InvalidPhaseOffset,
    InvalidFeedback,
    InvalidMix,
    UnsupportedChannels,
    NonFinite,
    Allocation,
}

impl core::fmt::Display for StereoChorusError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for StereoChorusError {}

/// Converts the delay specification to the existing modulated-delay contract.
/// Feedback is deliberately fixed at zero for chorus.
fn delay_spec(spec: StereoChorusSpec, phase_cycles: f64) -> ModulatedDelaySpec {
    ModulatedDelaySpec {
        base_delay_seconds: spec.base_delay_seconds,
        depth_seconds: spec.depth_seconds,
        rate_hz: spec.rate_hz,
        phase_cycles,
        feedback: 0.0,
        mix: spec.mix,
        sample_rate: spec.sample_rate,
    }
}

/// Validates the shared delay-ring plan used by both chorus channels.
pub fn stereo_chorus_buffer_plan(
    spec: StereoChorusSpec,
) -> Result<super::ModulatedDelayBufferPlan, StereoChorusError> {
    if !spec.phase_offset_cycles.is_finite() || !(0.0..=1.0).contains(&spec.phase_offset_cycles) {
        return Err(StereoChorusError::InvalidPhaseOffset);
    }
    let plan = modulated_delay_buffer_plan(delay_spec(spec, spec.phase_cycles))
        .map_err(map_delay_error)?;
    Ok(plan)
}

/// Applies independently modulated left and right delays and always returns
/// two channels. Mono input is fed identically to both delay paths. The same
/// f64 ring storage is cleared and reused sequentially; there is no
/// cross-channel feedback or input-buffer copy. Each path uses the existing
/// Modulated Delay interpolation and dry/wet arithmetic and Q4.28 output.
pub fn stereo_chorus(
    input: &AudioBuffer,
    spec: StereoChorusSpec,
) -> Result<AudioBuffer, StereoChorusError> {
    let plan = stereo_chorus_buffer_plan(spec)?;
    let input_channels = input.channel_count();
    if !(1..=2).contains(&input_channels) {
        return Err(StereoChorusError::UnsupportedChannels);
    }

    let left_source = input
        .channel(0)
        .ok_or(StereoChorusError::UnsupportedChannels)?;
    let right_source = if input_channels == 1 {
        left_source
    } else {
        input
            .channel(1)
            .ok_or(StereoChorusError::UnsupportedChannels)?
    };

    // Dry-only is an exact channel-preserving conversion; it also avoids any
    // delay-ring allocation while still validating every parameter above.
    if spec.mix == 0.0 {
        let left = left_source.to_vec();
        let right = right_source.to_vec();
        return AudioBuffer::from_channels(vec![left, right])
            .map_err(|_| StereoChorusError::Allocation);
    }

    if input.frame_count() == 0 {
        return AudioBuffer::silence(2, 0).map_err(|_| StereoChorusError::Allocation);
    }

    let mut ring = Vec::new();
    ring.try_reserve_exact(plan.ring_frames)
        .map_err(|_| StereoChorusError::Allocation)?;
    ring.resize(plan.ring_frames, 0.0_f64);

    let rate = f64::from(spec.sample_rate.get());
    let min_delay_samples = (spec.base_delay_seconds - spec.depth_seconds) * rate;
    let max_delay_samples = (spec.base_delay_seconds + spec.depth_seconds) * rate;
    let initial_phase = spec.phase_cycles.rem_euclid(1.0);
    let dry_gain = 1.0 - spec.mix;
    let wet_gain = spec.mix;
    let left_spec = delay_spec(spec, initial_phase);
    let left = render_modulated_delay_channel(
        left_source,
        &mut ring,
        left_spec,
        ModulatedDelayChannelPlan {
            initial_phase,
            min_delay_samples,
            max_delay_samples,
            dry_gain,
            wet_gain,
        },
    )
    .map_err(map_delay_error)?;

    let right_phase = (initial_phase + spec.phase_offset_cycles).rem_euclid(1.0);
    let right_spec = delay_spec(spec, right_phase);
    let right = render_modulated_delay_channel(
        right_source,
        &mut ring,
        right_spec,
        ModulatedDelayChannelPlan {
            initial_phase: right_phase,
            min_delay_samples,
            max_delay_samples,
            dry_gain,
            wet_gain,
        },
    )
    .map_err(map_delay_error)?;

    AudioBuffer::from_channels(vec![left, right]).map_err(|_| StereoChorusError::Allocation)
}

fn map_delay_error(error: ModulatedDelayError) -> StereoChorusError {
    match error {
        ModulatedDelayError::InvalidBaseDelay => StereoChorusError::InvalidBaseDelay,
        ModulatedDelayError::InvalidDepth => StereoChorusError::InvalidDepth,
        ModulatedDelayError::InvalidRate => StereoChorusError::InvalidRate,
        ModulatedDelayError::InvalidPhase => StereoChorusError::InvalidPhase,
        ModulatedDelayError::InvalidFeedback => StereoChorusError::InvalidFeedback,
        ModulatedDelayError::InvalidMix => StereoChorusError::InvalidMix,
        ModulatedDelayError::NonFinite => StereoChorusError::NonFinite,
        ModulatedDelayError::Allocation => StereoChorusError::Allocation,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AudioGraph, AudioOp, MemoryRenderCache, ModulatedDelaySpec, modulated_delay};
    use functone_core::{FramePosition, PositionedAudio, Sample};

    fn rate() -> SampleRate {
        SampleRate::new(48_000).unwrap()
    }

    fn spec() -> StereoChorusSpec {
        StereoChorusSpec {
            base_delay_seconds: 0.020,
            depth_seconds: 0.002,
            rate_hz: 0.8,
            phase_cycles: 0.0,
            phase_offset_cycles: 0.25,
            mix: 0.30,
            sample_rate: rate(),
        }
    }

    fn mono(values: &[f64]) -> AudioBuffer {
        AudioBuffer::from_channels(vec![
            values
                .iter()
                .map(|&value| Sample::from_f64(value).unwrap())
                .collect(),
        ])
        .unwrap()
    }

    #[test]
    fn mono_and_stereo_always_return_stereo_with_preserved_frames() {
        let input = mono(&[0.25, -0.25, 0.5, 0.0]);
        let output = stereo_chorus(&input, spec()).unwrap();
        assert_eq!(output.channel_count(), 2);
        assert_eq!(output.frame_count(), input.frame_count());

        let stereo = AudioBuffer::from_channels(vec![
            input.channel(0).unwrap().to_vec(),
            vec![
                Sample::from_f64(-0.1).unwrap(),
                Sample::from_f64(0.2).unwrap(),
                Sample::from_f64(0.3).unwrap(),
                Sample::from_f64(-0.4).unwrap(),
            ],
        ])
        .unwrap();
        let output = stereo_chorus(&stereo, spec()).unwrap();
        assert_eq!(output.channel_count(), 2);
        assert_eq!(output.frame_count(), stereo.frame_count());
    }

    #[test]
    fn three_or_more_input_channels_are_rejected() {
        let input = AudioBuffer::from_channels(vec![vec![Sample::SILENCE; 4]; 3]).unwrap();
        assert!(matches!(
            stereo_chorus(&input, spec()),
            Err(StereoChorusError::UnsupportedChannels)
        ));
    }

    #[test]
    fn mix_zero_duplicates_mono_and_preserves_stereo_samples_exactly() {
        let input = mono(&[0.125, -0.25, 0.5]);
        let output = stereo_chorus(&input, StereoChorusSpec { mix: 0.0, ..spec() }).unwrap();
        assert_eq!(output.channel(0).unwrap(), input.channel(0).unwrap());
        assert_eq!(output.channel(1).unwrap(), input.channel(0).unwrap());

        let stereo = AudioBuffer::from_channels(vec![
            input.channel(0).unwrap().to_vec(),
            vec![Sample::from_f64(-0.125).unwrap(); 3],
        ])
        .unwrap();
        let output = stereo_chorus(&stereo, StereoChorusSpec { mix: 0.0, ..spec() }).unwrap();
        assert_eq!(output.channel(0).unwrap(), stereo.channel(0).unwrap());
        assert_eq!(output.channel(1).unwrap(), stereo.channel(1).unwrap());
    }

    #[test]
    fn zero_offset_matches_modulated_delay_for_mono_and_stereo_inputs() {
        let input = mono(&[0.25, -0.25, 0.5, 0.0, 0.1]);
        let chorus = stereo_chorus(
            &input,
            StereoChorusSpec {
                phase_offset_cycles: 0.0,
                ..spec()
            },
        )
        .unwrap();
        assert_eq!(chorus.channel(0).unwrap(), chorus.channel(1).unwrap());
        let direct = modulated_delay(
            &input,
            ModulatedDelaySpec {
                base_delay_seconds: spec().base_delay_seconds,
                depth_seconds: spec().depth_seconds,
                rate_hz: spec().rate_hz,
                phase_cycles: spec().phase_cycles,
                feedback: 0.0,
                mix: spec().mix,
                sample_rate: rate(),
            },
        )
        .unwrap();
        assert_eq!(chorus.channel(0).unwrap(), direct.channel(0).unwrap());
        assert_eq!(chorus.channel(1).unwrap(), direct.channel(0).unwrap());

        let stereo = AudioBuffer::from_channels(vec![
            input.channel(0).unwrap().to_vec(),
            vec![Sample::from_f64(-0.1).unwrap(); input.frame_count()],
        ])
        .unwrap();
        let chorus = stereo_chorus(
            &stereo,
            StereoChorusSpec {
                phase_offset_cycles: 0.0,
                ..spec()
            },
        )
        .unwrap();
        let direct = modulated_delay(
            &stereo,
            ModulatedDelaySpec {
                base_delay_seconds: spec().base_delay_seconds,
                depth_seconds: spec().depth_seconds,
                rate_hz: spec().rate_hz,
                phase_cycles: spec().phase_cycles,
                feedback: 0.0,
                mix: spec().mix,
                sample_rate: rate(),
            },
        )
        .unwrap();
        assert_eq!(chorus, direct);
    }

    #[test]
    fn stereo_paths_do_not_crossfeed_and_phase_offset_changes_only_delay_motion() {
        let left_only = AudioBuffer::from_channels(vec![
            vec![Sample::from_f64(0.25).unwrap(); 12_000],
            vec![Sample::SILENCE; 12_000],
        ])
        .unwrap();
        let output = stereo_chorus(&left_only, spec()).unwrap();
        assert!(
            output
                .channel(1)
                .unwrap()
                .iter()
                .all(|sample| *sample == Sample::SILENCE)
        );

        let mono_input = mono(&vec![0.25; 12_000]);
        let same_phase = stereo_chorus(
            &mono_input,
            StereoChorusSpec {
                phase_offset_cycles: 0.0,
                ..spec()
            },
        )
        .unwrap();
        let opposite = stereo_chorus(
            &mono_input,
            StereoChorusSpec {
                phase_offset_cycles: 0.5,
                ..spec()
            },
        )
        .unwrap();
        assert_eq!(
            same_phase.channel(0).unwrap(),
            same_phase.channel(1).unwrap()
        );
        assert_ne!(opposite.channel(0).unwrap(), opposite.channel(1).unwrap());
    }

    #[test]
    fn zero_depth_ignores_phase_offset_and_invalid_or_large_specs_are_rejected() {
        let input = mono(&[0.25; 64]);
        let output = stereo_chorus(
            &input,
            StereoChorusSpec {
                depth_seconds: 0.0,
                ..spec()
            },
        )
        .unwrap();
        assert_eq!(output.channel(0).unwrap(), output.channel(1).unwrap());
        assert!(matches!(
            stereo_chorus(
                &input,
                StereoChorusSpec {
                    phase_offset_cycles: f64::NAN,
                    ..spec()
                }
            ),
            Err(StereoChorusError::InvalidPhaseOffset)
        ));
        assert!(matches!(
            stereo_chorus(
                &input,
                StereoChorusSpec {
                    phase_offset_cycles: 1.01,
                    ..spec()
                }
            ),
            Err(StereoChorusError::InvalidPhaseOffset)
        ));
        assert!(matches!(
            stereo_chorus(
                &input,
                StereoChorusSpec {
                    base_delay_seconds: 30.0,
                    mix: 0.0,
                    ..spec()
                }
            ),
            Err(StereoChorusError::Allocation)
        ));

        let silent = mono(&[0.0; 64]);
        let output = stereo_chorus(&silent, spec()).unwrap();
        assert!((0..output.channel_count()).all(|channel| {
            output
                .channel(channel)
                .unwrap()
                .iter()
                .all(|sample| *sample == Sample::SILENCE)
        }));
        let empty = AudioBuffer::silence(1, 0).unwrap();
        let output = stereo_chorus(&empty, spec()).unwrap();
        assert_eq!((output.channel_count(), output.frame_count()), (2, 0));

        let boundary = StereoChorusSpec {
            base_delay_seconds: (crate::MAX_MODULATED_DELAY_RING_FRAMES - 2) as f64
                / f64::from(rate().get()),
            depth_seconds: 0.0,
            ..spec()
        };
        assert_eq!(
            stereo_chorus_buffer_plan(boundary).unwrap().ring_frames,
            crate::MAX_MODULATED_DELAY_RING_FRAMES
        );
    }

    #[test]
    fn every_parameter_and_sample_rate_participates_in_graph_render_cache_key() {
        fn render(spec: StereoChorusSpec, cache: &mut MemoryRenderCache) {
            let source = AudioBuffer::from_channels(vec![vec![Sample::SILENCE; 32]]).unwrap();
            let mut graph = AudioGraph::default();
            graph
                .add_node(
                    1,
                    AudioOp::Source(std::sync::Arc::new(
                        PositionedAudio::new(FramePosition::new(0), source).unwrap(),
                    )),
                    0,
                    1,
                )
                .unwrap();
            graph
                .add_node(2, AudioOp::StereoChorus(spec), 1, 1)
                .unwrap();
            graph.connect(1, 0, 2, 0).unwrap();
            graph
                .render_cached((2, 0), spec.sample_rate, "native", cache)
                .unwrap();
        }

        let base = spec();
        let mut cache = MemoryRenderCache::default();
        render(base, &mut cache);
        for changed in [
            StereoChorusSpec {
                base_delay_seconds: 0.021,
                ..base
            },
            StereoChorusSpec {
                depth_seconds: 0.001,
                ..base
            },
            StereoChorusSpec {
                rate_hz: 0.9,
                ..base
            },
            StereoChorusSpec {
                phase_cycles: 0.1,
                ..base
            },
            StereoChorusSpec {
                phase_offset_cycles: 0.5,
                ..base
            },
            StereoChorusSpec { mix: 0.4, ..base },
            StereoChorusSpec {
                sample_rate: SampleRate::new(44_100).unwrap(),
                ..base
            },
        ] {
            render(changed, &mut cache);
        }
        // Six effect-only changes retain the source entry; a sample-rate
        // change invalidates both source and effect entries.
        assert_eq!(cache.stats().misses, 10);
        assert_eq!(cache.stats().hits, 6);
    }
}
