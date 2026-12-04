//! Exponentially damped mono sine wave atom.

use functone_core::{AudioBuffer, FrameCount, Sample, SampleRate};

/// Parameters for an exponentially damped mono sine wave atom.
///
/// At frame index `n` (with elapsed time `n / sample_rate`), the atom evaluates
/// `amplitude * exp(-damping_rate_per_second * n / sample_rate)
/// * sin(2π * (phase_cycles + frequency_hz * n / sample_rate))`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DampedSineSpec {
    /// Oscillation frequency in Hz. Must be finite and in `[0, sample_rate / 2)`.
    pub frequency_hz: f64,
    /// Exponential damping rate in reciprocal seconds (`s^-1`).
    /// Must be finite and non-negative (`0.0` yields an undamped sine).
    pub damping_rate_per_second: f64,
    /// Initial linear peak amplitude in signed Q4.28 storage.
    pub amplitude: Sample,
    /// Initial phase in cycles at frame zero. Must be finite.
    pub phase_cycles: f64,
    /// Number of output frames to generate.
    pub frames: FrameCount,
    /// Explicit sample rate for converting integer frame indices.
    pub sample_rate: SampleRate,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DampedSineError {
    InvalidFrequency,
    InvalidDampingRate,
    InvalidPhase,
    NonFinite,
    Allocation,
}

impl core::fmt::Display for DampedSineError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for DampedSineError {}

/// Generates one mono exponentially damped sine wave atom buffer.
///
/// Floating-point trigonometry and exponential evaluation classify this
/// operation as `Pure`. Each output sample is quantized once to signed Q4.28
/// using ties-to-even rounding and saturation.
pub fn damped_sine(spec: DampedSineSpec) -> Result<AudioBuffer, DampedSineError> {
    let rate = spec.sample_rate.get() as f64;
    if !spec.frequency_hz.is_finite() || spec.frequency_hz < 0.0 || spec.frequency_hz >= rate / 2.0
    {
        return Err(DampedSineError::InvalidFrequency);
    }
    if !spec.damping_rate_per_second.is_finite() || spec.damping_rate_per_second < 0.0 {
        return Err(DampedSineError::InvalidDampingRate);
    }
    if !spec.phase_cycles.is_finite() {
        return Err(DampedSineError::InvalidPhase);
    }

    let frames = usize::try_from(spec.frames.get()).map_err(|_| DampedSineError::Allocation)?;
    let mut channel = Vec::new();
    channel
        .try_reserve_exact(frames)
        .map_err(|_| DampedSineError::Allocation)?;

    let amplitude = spec.amplitude.to_f64();
    let initial_phase = spec.phase_cycles.rem_euclid(1.0);
    for n in 0..frames {
        let elapsed = n as f64 / rate;
        let decay = (-spec.damping_rate_per_second * elapsed).exp();
        let phase = (initial_phase + spec.frequency_hz * elapsed).rem_euclid(1.0);
        let value = amplitude * decay * (core::f64::consts::TAU * phase).sin();
        let sample = Sample::from_f64(value).ok_or(DampedSineError::NonFinite)?;
        channel.push(sample);
    }

    AudioBuffer::from_channels(vec![channel]).map_err(|_| DampedSineError::Allocation)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        AudioGraph, AudioOp, GraphError, MemoryRenderCache, Reproducibility, SineSpec, sine,
    };
    use functone_core::FramePosition;

    fn sample_rate() -> SampleRate {
        SampleRate::new(48_000).unwrap()
    }

    fn base_spec() -> DampedSineSpec {
        DampedSineSpec {
            frequency_hz: 440.0,
            damping_rate_per_second: 5.0,
            amplitude: Sample::ONE,
            phase_cycles: 0.25,
            frames: FrameCount::new(480),
            sample_rate: sample_rate(),
        }
    }

    #[test]
    fn zero_damping_matches_undamped_sine() {
        let rate = sample_rate();
        let frames = FrameCount::new(256);
        let damped = damped_sine(DampedSineSpec {
            frequency_hz: 440.5,
            damping_rate_per_second: 0.0,
            amplitude: Sample::from_f64(0.75).unwrap(),
            phase_cycles: 0.125,
            frames,
            sample_rate: rate,
        })
        .unwrap();
        let undamped = sine(SineSpec {
            frequency_hz: 440.5,
            amplitude: Sample::from_f64(0.75).unwrap(),
            frames,
            sample_rate: rate,
            phase_cycles: 0.125,
        })
        .unwrap();
        assert_eq!(damped.channel_count(), 1);
        assert_eq!(damped.frame_count(), 256);
        for (a, b) in damped
            .channel(0)
            .unwrap()
            .iter()
            .zip(undamped.channel(0).unwrap())
        {
            assert!((a.raw() as i64 - b.raw() as i64).abs() <= 1);
        }
    }

    #[test]
    fn exponential_decay_matches_analytic_envelope_and_phase() {
        let rate = SampleRate::new(1_000).unwrap();
        let spec = DampedSineSpec {
            frequency_hz: 0.0,
            damping_rate_per_second: 10.0,
            amplitude: Sample::ONE,
            phase_cycles: 0.25,
            frames: FrameCount::new(301),
            sample_rate: rate,
        };
        let buffer = damped_sine(spec).unwrap();
        let channel = buffer.channel(0).unwrap();
        assert_eq!(channel[0], Sample::ONE);
        // At n = 100, elapsed = 0.1 s, damping * elapsed = 1.0 => exp(-1).
        let expected_tau = (-1.0_f64).exp();
        assert!((channel[100].to_f64() - expected_tau).abs() < 1e-8);
        // At n = 200, elapsed = 0.2 s => exp(-2).
        assert!((channel[200].to_f64() - (-2.0_f64).exp()).abs() < 1e-8);
        // Strictly monotonically decaying envelope.
        assert!(channel.windows(2).all(|pair| pair[0].raw() > pair[1].raw()));
    }

    #[test]
    fn phase_wrapping_polarity_headroom_and_extreme_damping() {
        let rate = sample_rate();
        let at_quarter = damped_sine(DampedSineSpec {
            frequency_hz: 1_000.0,
            damping_rate_per_second: 12.0,
            amplitude: Sample::from_f64(2.5).unwrap(),
            phase_cycles: 0.25,
            frames: FrameCount::new(32),
            sample_rate: rate,
        })
        .unwrap();
        let wrapped = damped_sine(DampedSineSpec {
            frequency_hz: 1_000.0,
            damping_rate_per_second: 12.0,
            amplitude: Sample::from_f64(2.5).unwrap(),
            phase_cycles: -0.75,
            frames: FrameCount::new(32),
            sample_rate: rate,
        })
        .unwrap();
        assert_eq!(at_quarter, wrapped);
        assert_eq!(
            at_quarter.channel(0).unwrap()[0],
            Sample::from_f64(2.5).unwrap()
        );

        let inverted = damped_sine(DampedSineSpec {
            frequency_hz: 1_000.0,
            damping_rate_per_second: 12.0,
            amplitude: Sample::from_f64(-0.5).unwrap(),
            phase_cycles: 0.25,
            frames: FrameCount::new(1),
            sample_rate: rate,
        })
        .unwrap();
        assert_eq!(
            inverted.channel(0).unwrap()[0],
            Sample::from_f64(-0.5).unwrap()
        );

        // Sample::MIN (-8.0) * sin(3π/2 = -1.0) = +8.0 saturates to Sample::MAX.
        let saturated = damped_sine(DampedSineSpec {
            frequency_hz: 0.0,
            damping_rate_per_second: 0.0,
            amplitude: Sample::MIN,
            phase_cycles: 0.75,
            frames: FrameCount::new(1),
            sample_rate: rate,
        })
        .unwrap();
        assert_eq!(saturated.channel(0).unwrap()[0], Sample::MAX);

        // Huge finite damping decays immediately after frame 0 without non-finite errors.
        let instant = damped_sine(DampedSineSpec {
            frequency_hz: 440.0,
            damping_rate_per_second: f64::MAX,
            amplitude: Sample::ONE,
            phase_cycles: 0.25,
            frames: FrameCount::new(3),
            sample_rate: rate,
        })
        .unwrap();
        assert_eq!(
            instant.channel(0).unwrap(),
            &[Sample::ONE, Sample::SILENCE, Sample::SILENCE]
        );
    }

    #[test]
    fn zero_frames_succeeds_for_valid_spec_and_still_validates_parameters() {
        let mut spec = base_spec();
        spec.frames = FrameCount::new(0);
        let empty = damped_sine(spec).unwrap();
        assert_eq!(empty.channel_count(), 1);
        assert_eq!(empty.frame_count(), 0);

        spec.damping_rate_per_second = -1.0;
        assert_eq!(damped_sine(spec), Err(DampedSineError::InvalidDampingRate));
    }

    #[test]
    fn rejects_invalid_frequency_damping_and_phase() {
        let base = base_spec();
        for bad_freq in [
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            -0.1,
            24_000.0,
            48_000.0,
        ] {
            let mut spec = base;
            spec.frequency_hz = bad_freq;
            assert_eq!(damped_sine(spec), Err(DampedSineError::InvalidFrequency));
        }
        for bad_damping in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1e-9, -10.0] {
            let mut spec = base;
            spec.damping_rate_per_second = bad_damping;
            assert_eq!(damped_sine(spec), Err(DampedSineError::InvalidDampingRate));
        }
        for bad_phase in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let mut spec = base;
            spec.phase_cycles = bad_phase;
            assert_eq!(damped_sine(spec), Err(DampedSineError::InvalidPhase));
        }
    }

    #[test]
    fn graph_node_renders_is_pure_and_caches_by_all_parameters() {
        let spec = base_spec();
        let mut graph = AudioGraph::default();
        assert_eq!(
            graph.add_node(1, AudioOp::DampedSine(spec), 1, 1),
            Err(GraphError::InvalidPort)
        );
        graph.add_node(1, AudioOp::DampedSine(spec), 0, 1).unwrap();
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
        assert_eq!(uncached.buffer(), &damped_sine(spec).unwrap());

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

        // Changing environment invalidates Pure cache entry.
        let before_env = cache.stats().renders;
        graph
            .render_cached((1, 0), spec.sample_rate, "native-v2", &mut cache)
            .unwrap();
        assert_eq!(cache.stats().renders, before_env + 1);

        // Changing each parameter produces a distinct cache key and render.
        let mut variants = Vec::new();
        let mut s = spec;
        s.frequency_hz = 441.0;
        variants.push(s);
        let mut s = spec;
        s.damping_rate_per_second = 6.0;
        variants.push(s);
        let mut s = spec;
        s.amplitude = Sample::from_f64(0.5).unwrap();
        variants.push(s);
        let mut s = spec;
        s.phase_cycles = 0.5;
        variants.push(s);
        let mut s = spec;
        s.frames = FrameCount::new(481);
        variants.push(s);
        let mut s = spec;
        s.sample_rate = SampleRate::new(44_100).unwrap();
        variants.push(s);

        for variant in variants {
            let mut g = AudioGraph::default();
            g.add_node(1, AudioOp::DampedSine(variant), 0, 1).unwrap();
            let before = cache.stats().renders;
            let rendered = g
                .render_cached((1, 0), variant.sample_rate, "native-v1", &mut cache)
                .unwrap();
            assert_eq!(cache.stats().renders, before + 1);
            assert_ne!(*rendered, *cached);
        }

        // Invalid spec fails at graph render.
        let mut bad = spec;
        bad.damping_rate_per_second = -2.0;
        let mut bad_graph = AudioGraph::default();
        bad_graph
            .add_node(1, AudioOp::DampedSine(bad), 0, 1)
            .unwrap();
        assert_eq!(bad_graph.render((1, 0)), Err(GraphError::RenderFailure));
    }
}
