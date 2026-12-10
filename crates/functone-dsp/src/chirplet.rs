//! Exponentially damped mono sine wave atom with linear frequency sweep (chirplet).

use functone_core::{AudioBuffer, FrameCount, Sample, SampleRate};

/// Parameters for an exponentially damped mono chirplet atom.
///
/// The instantaneous frequency sweeps linearly from `start_frequency_hz` to
/// `end_frequency_hz` across the atom duration `T = frames / sample_rate`
/// seconds. At frame index `n` (elapsed time `t = n / sample_rate`), the
/// analytic phase integral in cycles is:
/// `phase_cycles + start_frequency_hz * t + 0.5 * (end_frequency_hz - start_frequency_hz) * t * (n / frames)`
/// and the sample evaluates
/// `amplitude * exp(-damping_rate_per_second * t) * sin(2π * phase)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChirpletSpec {
    /// Initial instantaneous frequency in Hz. Must be finite and in `[0, sample_rate / 2)`.
    pub start_frequency_hz: f64,
    /// Final instantaneous frequency in Hz at `t = frames / sample_rate`.
    /// Must be finite and in `[0, sample_rate / 2)`.
    pub end_frequency_hz: f64,
    /// Exponential damping rate in reciprocal seconds (`s^-1`).
    /// Must be finite and non-negative (`0.0` yields an undamped chirp).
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
pub enum ChirpletError {
    InvalidFrequency,
    InvalidDampingRate,
    InvalidPhase,
    NonFinite,
    Allocation,
}

impl core::fmt::Display for ChirpletError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for ChirpletError {}

fn is_valid_frequency(frequency_hz: f64, nyquist: f64) -> bool {
    frequency_hz.is_finite() && frequency_hz >= 0.0 && frequency_hz < nyquist
}

/// Generates one mono exponentially damped chirplet atom buffer.
///
/// Phase is computed per frame from the closed-form quadratic integral of the
/// linearly swept instantaneous frequency without phase accumulation.
/// Floating-point trigonometry and exponential evaluation classify this
/// operation as `Pure`. Each output sample is quantized once to signed Q4.28
/// using ties-to-even rounding and saturation.
pub fn chirplet(spec: ChirpletSpec) -> Result<AudioBuffer, ChirpletError> {
    let rate = spec.sample_rate.get() as f64;
    let nyquist = rate / 2.0;
    if !is_valid_frequency(spec.start_frequency_hz, nyquist)
        || !is_valid_frequency(spec.end_frequency_hz, nyquist)
    {
        return Err(ChirpletError::InvalidFrequency);
    }
    if !spec.damping_rate_per_second.is_finite() || spec.damping_rate_per_second < 0.0 {
        return Err(ChirpletError::InvalidDampingRate);
    }
    if !spec.phase_cycles.is_finite() {
        return Err(ChirpletError::InvalidPhase);
    }

    let frames = usize::try_from(spec.frames.get()).map_err(|_| ChirpletError::Allocation)?;
    if frames == 0 {
        return AudioBuffer::silence(1, 0).map_err(|_| ChirpletError::Allocation);
    }

    let mut channel = Vec::new();
    channel
        .try_reserve_exact(frames)
        .map_err(|_| ChirpletError::Allocation)?;

    let amplitude = spec.amplitude.to_f64();
    let initial_phase = spec.phase_cycles.rem_euclid(1.0);
    let freq_delta = spec.end_frequency_hz - spec.start_frequency_hz;
    let total_frames = frames as f64;

    for n in 0..frames {
        let elapsed = n as f64 / rate;
        let decay = (-spec.damping_rate_per_second * elapsed).exp();
        let cycles = spec.start_frequency_hz * elapsed
            + 0.5 * freq_delta * elapsed * (n as f64 / total_frames);
        let phase = (initial_phase + cycles).rem_euclid(1.0);
        let value = amplitude * decay * (core::f64::consts::TAU * phase).sin();
        let sample = Sample::from_f64(value).ok_or(ChirpletError::NonFinite)?;
        channel.push(sample);
    }

    AudioBuffer::from_channels(vec![channel]).map_err(|_| ChirpletError::Allocation)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        AudioGraph, AudioOp, DampedSineSpec, GraphError, MemoryRenderCache, Reproducibility,
        SineSpec, damped_sine, sine,
    };
    use functone_core::FramePosition;

    fn sample_rate() -> SampleRate {
        SampleRate::new(48_000).unwrap()
    }

    fn base_spec() -> ChirpletSpec {
        ChirpletSpec {
            start_frequency_hz: 220.0,
            end_frequency_hz: 880.0,
            damping_rate_per_second: 4.0,
            amplitude: Sample::ONE,
            phase_cycles: 0.25,
            frames: FrameCount::new(4_800),
            sample_rate: sample_rate(),
        }
    }

    fn average_zero_crossing_interval(samples: &[Sample]) -> f64 {
        let crossings: Vec<usize> = samples
            .windows(2)
            .enumerate()
            .filter_map(|(index, pair)| {
                let a = pair[0].raw();
                let b = pair[1].raw();
                ((a <= 0 && b > 0) || (a >= 0 && b < 0)).then_some(index)
            })
            .collect();
        assert!(
            crossings.len() >= 2,
            "expected at least 2 zero crossings, got {}",
            crossings.len()
        );
        let total_span = crossings.last().unwrap() - crossings.first().unwrap();
        total_span as f64 / (crossings.len() - 1) as f64
    }

    #[test]
    fn constant_frequency_matches_damped_sine() {
        let rate = sample_rate();
        let frames = FrameCount::new(512);
        let chirp = chirplet(ChirpletSpec {
            start_frequency_hz: 440.5,
            end_frequency_hz: 440.5,
            damping_rate_per_second: 6.5,
            amplitude: Sample::from_f64(0.8).unwrap(),
            phase_cycles: 0.125,
            frames,
            sample_rate: rate,
        })
        .unwrap();
        let damped = damped_sine(DampedSineSpec {
            frequency_hz: 440.5,
            damping_rate_per_second: 6.5,
            amplitude: Sample::from_f64(0.8).unwrap(),
            phase_cycles: 0.125,
            frames,
            sample_rate: rate,
        })
        .unwrap();

        assert_eq!(chirp.channel_count(), 1);
        assert_eq!(chirp.frame_count(), 512);
        for (a, b) in chirp
            .channel(0)
            .unwrap()
            .iter()
            .zip(damped.channel(0).unwrap())
        {
            assert!((a.raw() as i64 - b.raw() as i64).abs() <= 1);
        }
    }

    #[test]
    fn upward_sweep_narrows_zero_crossings_and_downward_sweep_widens_them() {
        let rate = sample_rate();
        let frames = 9_600;
        let mid = frames / 2;

        let upward = chirplet(ChirpletSpec {
            start_frequency_hz: 200.0,
            end_frequency_hz: 1_200.0,
            damping_rate_per_second: 1.0,
            amplitude: Sample::ONE,
            phase_cycles: 0.0,
            frames: FrameCount::new(frames as u64),
            sample_rate: rate,
        })
        .unwrap();
        let up_ch = upward.channel(0).unwrap();
        let up_first_half = average_zero_crossing_interval(&up_ch[..mid]);
        let up_second_half = average_zero_crossing_interval(&up_ch[mid..]);
        assert!(
            up_second_half < up_first_half * 0.6,
            "expected narrower intervals in second half for upward sweep: first={up_first_half}, second={up_second_half}"
        );

        let downward = chirplet(ChirpletSpec {
            start_frequency_hz: 1_200.0,
            end_frequency_hz: 200.0,
            damping_rate_per_second: 1.0,
            amplitude: Sample::ONE,
            phase_cycles: 0.0,
            frames: FrameCount::new(frames as u64),
            sample_rate: rate,
        })
        .unwrap();
        let down_ch = downward.channel(0).unwrap();
        let down_first_half = average_zero_crossing_interval(&down_ch[..mid]);
        let down_second_half = average_zero_crossing_interval(&down_ch[mid..]);
        assert!(
            down_second_half > down_first_half * 1.5,
            "expected wider intervals in second half for downward sweep: first={down_first_half}, second={down_second_half}"
        );
    }

    #[test]
    fn zero_damping_and_zero_sweep_matches_sine() {
        let rate = sample_rate();
        let frames = FrameCount::new(256);
        let chirp = chirplet(ChirpletSpec {
            start_frequency_hz: 440.5,
            end_frequency_hz: 440.5,
            damping_rate_per_second: 0.0,
            amplitude: Sample::from_f64(0.75).unwrap(),
            phase_cycles: 0.125,
            frames,
            sample_rate: rate,
        })
        .unwrap();
        let plain = sine(SineSpec {
            frequency_hz: 440.5,
            amplitude: Sample::from_f64(0.75).unwrap(),
            frames,
            sample_rate: rate,
            phase_cycles: 0.125,
        })
        .unwrap();

        for (a, b) in chirp
            .channel(0)
            .unwrap()
            .iter()
            .zip(plain.channel(0).unwrap())
        {
            assert!((a.raw() as i64 - b.raw() as i64).abs() <= 1);
        }
    }

    #[test]
    fn zero_frames_and_invalid_parameters_are_validated() {
        let base = base_spec();
        let mut empty_spec = base;
        empty_spec.frames = FrameCount::new(0);
        let empty = chirplet(empty_spec).unwrap();
        assert_eq!(empty.channel_count(), 1);
        assert_eq!(empty.frame_count(), 0);

        empty_spec.damping_rate_per_second = -1.0;
        assert_eq!(chirplet(empty_spec), Err(ChirpletError::InvalidDampingRate));

        for bad_freq in [
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            -0.1,
            24_000.0,
            48_000.0,
        ] {
            let mut spec = base;
            spec.start_frequency_hz = bad_freq;
            assert_eq!(chirplet(spec), Err(ChirpletError::InvalidFrequency));

            let mut spec = base;
            spec.end_frequency_hz = bad_freq;
            assert_eq!(chirplet(spec), Err(ChirpletError::InvalidFrequency));
        }

        for bad_damping in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1e-9, -10.0] {
            let mut spec = base;
            spec.damping_rate_per_second = bad_damping;
            assert_eq!(chirplet(spec), Err(ChirpletError::InvalidDampingRate));
        }

        for bad_phase in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let mut spec = base;
            spec.phase_cycles = bad_phase;
            assert_eq!(chirplet(spec), Err(ChirpletError::InvalidPhase));
        }
    }

    #[test]
    fn graph_node_renders_is_pure_and_caches_by_all_parameters() {
        let mut spec = base_spec();
        spec.frames = FrameCount::new(480);
        let mut graph = AudioGraph::default();
        assert_eq!(
            graph.add_node(1, AudioOp::Chirplet(spec), 1, 1),
            Err(GraphError::InvalidPort)
        );
        graph.add_node(1, AudioOp::Chirplet(spec), 0, 1).unwrap();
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
        assert_eq!(uncached.buffer(), &chirplet(spec).unwrap());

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

        let before_env = cache.stats().renders;
        graph
            .render_cached((1, 0), spec.sample_rate, "native-v2", &mut cache)
            .unwrap();
        assert_eq!(cache.stats().renders, before_env + 1);

        let variants = [
            ChirpletSpec {
                start_frequency_hz: 240.0,
                ..spec
            },
            ChirpletSpec {
                end_frequency_hz: 900.0,
                ..spec
            },
            ChirpletSpec {
                damping_rate_per_second: 6.0,
                ..spec
            },
            ChirpletSpec {
                amplitude: Sample::from_f64(0.5).unwrap(),
                ..spec
            },
            ChirpletSpec {
                phase_cycles: 0.5,
                ..spec
            },
            ChirpletSpec {
                frames: FrameCount::new(481),
                ..spec
            },
            ChirpletSpec {
                sample_rate: SampleRate::new(44_100).unwrap(),
                ..spec
            },
        ];
        for variant in variants {
            let mut g = AudioGraph::default();
            g.add_node(1, AudioOp::Chirplet(variant), 0, 1).unwrap();
            let before = cache.stats().renders;
            let rendered = g
                .render_cached((1, 0), variant.sample_rate, "native-v1", &mut cache)
                .unwrap();
            assert_eq!(cache.stats().renders, before + 1);
            assert_ne!(*rendered, *cached);
        }

        let mut bad = spec;
        bad.end_frequency_hz = -1.0;
        let mut bad_graph = AudioGraph::default();
        bad_graph.add_node(1, AudioOp::Chirplet(bad), 0, 1).unwrap();
        assert_eq!(bad_graph.render((1, 0)), Err(GraphError::RenderFailure));
    }
}
