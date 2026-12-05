//! Exponentially damped mono sine wave atom with exponential (geometric)
//! frequency sweep.
//!
//! Pairs with [`crate::chirplet`] (linear frequency sweep) as a Matching
//! Pursuit dictionary atom that sweeps more slowly through low frequencies and
//! faster through high frequencies (constant octave rate).
//!
//! # Analytic phase integral
//!
//! Across the rendered duration `T = frames / sample_rate` seconds, the
//! instantaneous frequency at elapsed time `t = n / sample_rate` is:
//! `f(t) = start_frequency_hz * (end_frequency_hz / start_frequency_hz)^(t / T)`.
//!
//! Letting `k = ln(end_frequency_hz / start_frequency_hz)`, the exact analytic
//! integral of `f(τ)` over `[0, t]` in cycles is:
//! - When `start_frequency_hz == end_frequency_hz`:
//!   `Φ(t) = phase_cycles + start_frequency_hz * t` (exact constant frequency,
//!   matching [`crate::damped_sine`] without passing through `0 / 0`).
//! - When `start_frequency_hz != end_frequency_hz`:
//!   `Φ(t) = phase_cycles + start_frequency_hz * T * ((end_frequency_hz / start_frequency_hz)^(t / T) - 1) / ln(end_frequency_hz / start_frequency_hz)`
//!   `= phase_cycles + start_frequency_hz * t * (exp(x) - 1) / x`,
//!   where `x = k * (t / T)`. For `|x| < 1e-8`, `(exp(x) - 1) / x` is evaluated
//!   via its Taylor series `1 + x * (0.5 + x / 6)` and otherwise via `x.exp_m1() / x`
//!   to avoid cancellation when `start_frequency_hz` and `end_frequency_hz` are
//!   very close.

use functone_core::{AudioBuffer, FrameCount, Sample, SampleRate};

/// Parameters for an exponentially damped mono exponential-sweep chirplet atom.
///
/// The instantaneous frequency sweeps geometrically from `start_frequency_hz`
/// to `end_frequency_hz` over `T = frames / sample_rate` seconds:
/// `f(t) = start_frequency_hz * (end_frequency_hz / start_frequency_hz)^(t / T)`.
/// At frame index `n`, the sample evaluates
/// `amplitude * exp(-damping_rate_per_second * t) * sin(2π * Φ(t))`
/// from the closed-form phase integral `Φ(t)` without phase accumulation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ExpChirpletSpec {
    /// Initial instantaneous frequency in Hz. Must be finite and in `(0, sample_rate / 2)`.
    pub start_frequency_hz: f64,
    /// Final instantaneous frequency in Hz at `t = frames / sample_rate`.
    /// Must be finite and in `(0, sample_rate / 2)`.
    pub end_frequency_hz: f64,
    /// Exponential damping rate in reciprocal seconds (`s^-1`).
    /// Must be finite and non-negative (`0.0` yields an undamped exponential chirp).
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
pub enum ExpChirpletError {
    InvalidFrequency,
    InvalidDampingRate,
    InvalidPhase,
    NonFinite,
    Allocation,
}

impl core::fmt::Display for ExpChirpletError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for ExpChirpletError {}

fn is_valid_frequency(frequency_hz: f64, nyquist: f64) -> bool {
    frequency_hz.is_finite() && frequency_hz > 0.0 && frequency_hz < nyquist
}

/// Generates one mono exponentially damped exponential-sweep chirplet atom buffer.
///
/// Phase is computed analytically per frame from the closed-form integral of
/// the exponentially swept instantaneous frequency without accumulation. When
/// `start_frequency_hz == end_frequency_hz`, a direct constant-frequency path
/// is used to avoid `0 / 0` and match [`crate::damped_sine`]. Floating-point
/// trigonometry, logarithm, and exponential evaluation classify this operation
/// as `Pure`. Each output sample is quantized once to signed Q4.28 using
/// ties-to-even rounding and saturation.
pub fn exp_chirplet(spec: ExpChirpletSpec) -> Result<AudioBuffer, ExpChirpletError> {
    let rate = spec.sample_rate.get() as f64;
    let nyquist = rate / 2.0;
    if !is_valid_frequency(spec.start_frequency_hz, nyquist)
        || !is_valid_frequency(spec.end_frequency_hz, nyquist)
    {
        return Err(ExpChirpletError::InvalidFrequency);
    }
    if !spec.damping_rate_per_second.is_finite() || spec.damping_rate_per_second < 0.0 {
        return Err(ExpChirpletError::InvalidDampingRate);
    }
    if !spec.phase_cycles.is_finite() {
        return Err(ExpChirpletError::InvalidPhase);
    }

    let frames = usize::try_from(spec.frames.get()).map_err(|_| ExpChirpletError::Allocation)?;
    if frames == 0 {
        return AudioBuffer::silence(1, 0).map_err(|_| ExpChirpletError::Allocation);
    }

    let mut channel = Vec::new();
    channel
        .try_reserve_exact(frames)
        .map_err(|_| ExpChirpletError::Allocation)?;

    let amplitude = spec.amplitude.to_f64();
    let initial_phase = spec.phase_cycles.rem_euclid(1.0);
    let constant_freq = spec.start_frequency_hz == spec.end_frequency_hz;
    let log_ratio = if constant_freq {
        0.0
    } else {
        (spec.end_frequency_hz / spec.start_frequency_hz).ln()
    };
    let total_frames = frames as f64;

    for n in 0..frames {
        let elapsed = n as f64 / rate;
        let decay = (-spec.damping_rate_per_second * elapsed).exp();
        let cycles = if constant_freq {
            spec.start_frequency_hz * elapsed
        } else {
            let x = log_ratio * (n as f64 / total_frames);
            let scale = if x.abs() < 1e-8 {
                1.0 + x * (0.5 + x / 6.0)
            } else {
                x.exp_m1() / x
            };
            spec.start_frequency_hz * elapsed * scale
        };
        let phase = (initial_phase + cycles).rem_euclid(1.0);
        let value = amplitude * decay * (core::f64::consts::TAU * phase).sin();
        if !value.is_finite() {
            return Err(ExpChirpletError::NonFinite);
        }
        let sample = Sample::from_f64(value).ok_or(ExpChirpletError::NonFinite)?;
        channel.push(sample);
    }

    AudioBuffer::from_channels(vec![channel]).map_err(|_| ExpChirpletError::Allocation)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{Measurement, level_statistics};
    use crate::{
        AudioGraph, AudioOp, DampedSineSpec, GraphError, MemoryRenderCache, Reproducibility,
        damped_sine,
    };
    use functone_core::{FramePosition, FrameRange, PositionedAudio};

    fn sample_rate() -> SampleRate {
        SampleRate::new(48_000).unwrap()
    }

    fn base_spec() -> ExpChirpletSpec {
        ExpChirpletSpec {
            start_frequency_hz: 200.0,
            end_frequency_hz: 800.0,
            damping_rate_per_second: 3.0,
            amplitude: Sample::ONE,
            phase_cycles: 0.25,
            frames: FrameCount::new(4_800),
            sample_rate: sample_rate(),
        }
    }

    /// Returns linearly interpolated frame positions of upward zero crossings.
    fn upward_zero_crossings(samples: &[Sample]) -> Vec<f64> {
        let mut crossings = Vec::new();
        for i in 0..samples.len().saturating_sub(1) {
            let a = samples[i].to_f64();
            let b = samples[i + 1].to_f64();
            if a <= 0.0 && b > 0.0 {
                let frac = -a / (b - a);
                crossings.push(i as f64 + frac);
            }
        }
        crossings
    }

    /// Estimates instantaneous frequency in Hz from the upward zero-crossing
    /// interval whose midpoint is closest to `target_frame`.
    fn local_frequency_hz(samples: &[Sample], rate: SampleRate, target_frame: f64) -> f64 {
        let crossings = upward_zero_crossings(samples);
        assert!(crossings.len() >= 2);
        let period_frames = crossings
            .windows(2)
            .min_by(|a, b| {
                let mid_a = 0.5 * (a[0] + a[1]);
                let mid_b = 0.5 * (b[0] + b[1]);
                (mid_a - target_frame)
                    .abs()
                    .total_cmp(&(mid_b - target_frame).abs())
            })
            .map(|pair| pair[1] - pair[0])
            .unwrap();
        rate.get() as f64 / period_frames
    }

    #[test]
    fn constant_frequency_matches_damped_sine_bit_for_bit() {
        let rate = sample_rate();
        for (freq, damping, phase) in [
            (440.5, 6.5, 0.125),
            (220.0, 0.0, 0.25),
            (1_000.0, 12.0, -0.3),
        ] {
            let exp_buf = exp_chirplet(ExpChirpletSpec {
                start_frequency_hz: freq,
                end_frequency_hz: freq,
                damping_rate_per_second: damping,
                amplitude: Sample::from_f64(0.8).unwrap(),
                phase_cycles: phase,
                frames: FrameCount::new(1_024),
                sample_rate: rate,
            })
            .unwrap();
            let damped_buf = damped_sine(DampedSineSpec {
                frequency_hz: freq,
                damping_rate_per_second: damping,
                amplitude: Sample::from_f64(0.8).unwrap(),
                phase_cycles: phase,
                frames: FrameCount::new(1_024),
                sample_rate: rate,
            })
            .unwrap();
            assert_eq!(exp_buf, damped_buf);
        }

        // Nearly-equal start and end exercises the Taylor branch cleanly without instability.
        let near_const = exp_chirplet(ExpChirpletSpec {
            start_frequency_hz: 440.0,
            end_frequency_hz: 440.0 + 1e-9,
            damping_rate_per_second: 2.0,
            amplitude: Sample::ONE,
            phase_cycles: 0.0,
            frames: FrameCount::new(512),
            sample_rate: rate,
        })
        .unwrap();
        let exact_const = exp_chirplet(ExpChirpletSpec {
            start_frequency_hz: 440.0,
            end_frequency_hz: 440.0,
            damping_rate_per_second: 2.0,
            amplitude: Sample::ONE,
            phase_cycles: 0.0,
            frames: FrameCount::new(512),
            sample_rate: rate,
        })
        .unwrap();
        for (a, b) in near_const
            .channel(0)
            .unwrap()
            .iter()
            .zip(exact_const.channel(0).unwrap())
        {
            assert!((a.raw() as i64 - b.raw() as i64).abs() <= 2);
        }
    }

    #[test]
    fn midpoint_matches_geometric_mean_and_end_approaches_end_frequency() {
        let rate = sample_rate();
        let total_frames = 48_000_usize; // 1.0 s

        // Upward sweep: 200 Hz -> 800 Hz.
        // Geometric mean = sqrt(200 * 800) = 400 Hz (arithmetic mean would be 500 Hz).
        let up = exp_chirplet(ExpChirpletSpec {
            start_frequency_hz: 200.0,
            end_frequency_hz: 800.0,
            damping_rate_per_second: 0.0,
            amplitude: Sample::ONE,
            phase_cycles: 0.0,
            frames: FrameCount::new(total_frames as u64),
            sample_rate: rate,
        })
        .unwrap();
        let up_ch = up.channel(0).unwrap();

        let up_mid_hz = local_frequency_hz(up_ch, rate, 0.5 * total_frames as f64);
        let up_end_hz = local_frequency_hz(up_ch, rate, (total_frames - 200) as f64);
        assert!(
            (up_mid_hz - 400.0).abs() < 4.0,
            "expected upward midpoint near geometric mean 400 Hz (not arithmetic 500 Hz), got {up_mid_hz} Hz"
        );
        assert!(
            (up_end_hz - 800.0).abs() < 12.0,
            "expected upward end frequency near 800 Hz, got {up_end_hz} Hz"
        );

        // Downward sweep: 800 Hz -> 200 Hz (midpoint also geometric mean 400 Hz, end ~200 Hz).
        let down = exp_chirplet(ExpChirpletSpec {
            start_frequency_hz: 800.0,
            end_frequency_hz: 200.0,
            damping_rate_per_second: 0.0,
            amplitude: Sample::ONE,
            phase_cycles: 0.0,
            frames: FrameCount::new(total_frames as u64),
            sample_rate: rate,
        })
        .unwrap();
        let down_ch = down.channel(0).unwrap();

        let down_mid_hz = local_frequency_hz(down_ch, rate, 0.5 * total_frames as f64);
        let down_end_hz = local_frequency_hz(down_ch, rate, (total_frames - 400) as f64);
        assert!(
            (down_mid_hz - 400.0).abs() < 4.0,
            "expected downward midpoint near geometric mean 400 Hz, got {down_mid_hz} Hz"
        );
        assert!(
            (down_end_hz - 200.0).abs() < 8.0,
            "expected downward end frequency near 200 Hz, got {down_end_hz} Hz"
        );

        // Exponential damping decays amplitude in second half compared to first half.
        let damped = exp_chirplet(ExpChirpletSpec {
            damping_rate_per_second: 4.0,
            frames: FrameCount::new(24_000),
            ..base_spec()
        })
        .unwrap();
        let audio = PositionedAudio::new(FramePosition::new(0), damped).unwrap();
        let rms = |start: i64, end: i64| {
            let stats = level_statistics(
                &audio,
                Some(FrameRange::new(FramePosition::new(start), FramePosition::new(end)).unwrap()),
            )
            .unwrap();
            match stats.channels[0].rms_linear {
                Measurement::Finite(v) => v,
                other => panic!("expected finite RMS, got {other:?}"),
            }
        };
        assert!(rms(12_000, 24_000) < rms(0, 12_000) * 0.5);
    }

    #[test]
    fn zero_frames_and_invalid_parameters_are_validated() {
        let base = base_spec();
        let mut empty_spec = base;
        empty_spec.frames = FrameCount::new(0);
        let empty = exp_chirplet(empty_spec).unwrap();
        assert_eq!(empty.channel_count(), 1);
        assert_eq!(empty.frame_count(), 0);

        empty_spec.start_frequency_hz = 0.0;
        assert_eq!(
            exp_chirplet(empty_spec),
            Err(ExpChirpletError::InvalidFrequency)
        );

        for bad_freq in [
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            -10.0,
            0.0,
            24_000.0,
            48_000.0,
        ] {
            let mut spec_start = base;
            spec_start.start_frequency_hz = bad_freq;
            assert_eq!(
                exp_chirplet(spec_start),
                Err(ExpChirpletError::InvalidFrequency)
            );

            let mut spec_end = base;
            spec_end.end_frequency_hz = bad_freq;
            assert_eq!(
                exp_chirplet(spec_end),
                Err(ExpChirpletError::InvalidFrequency)
            );
        }

        for bad_damping in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1e-9, -5.0] {
            let mut spec = base;
            spec.damping_rate_per_second = bad_damping;
            assert_eq!(
                exp_chirplet(spec),
                Err(ExpChirpletError::InvalidDampingRate)
            );
        }

        for bad_phase in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let mut spec = base;
            spec.phase_cycles = bad_phase;
            assert_eq!(exp_chirplet(spec), Err(ExpChirpletError::InvalidPhase));
        }
    }

    #[test]
    fn graph_node_renders_is_pure_and_caches_by_all_parameters() {
        let spec = ExpChirpletSpec {
            frames: FrameCount::new(512),
            ..base_spec()
        };
        let mut graph = AudioGraph::default();
        assert_eq!(
            graph.add_node(1, AudioOp::ExpChirplet(spec), 1, 1),
            Err(GraphError::InvalidPort)
        );
        graph.add_node(1, AudioOp::ExpChirplet(spec), 0, 1).unwrap();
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
        assert_eq!(uncached.buffer(), &exp_chirplet(spec).unwrap());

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
            ExpChirpletSpec {
                start_frequency_hz: 210.0,
                ..spec
            },
            ExpChirpletSpec {
                end_frequency_hz: 820.0,
                ..spec
            },
            ExpChirpletSpec {
                damping_rate_per_second: 5.0,
                ..spec
            },
            ExpChirpletSpec {
                amplitude: Sample::from_f64(0.5).unwrap(),
                ..spec
            },
            ExpChirpletSpec {
                phase_cycles: 0.5,
                ..spec
            },
            ExpChirpletSpec {
                frames: FrameCount::new(513),
                ..spec
            },
            ExpChirpletSpec {
                sample_rate: SampleRate::new(44_100).unwrap(),
                ..spec
            },
        ];
        for variant in variants {
            let mut g = AudioGraph::default();
            g.add_node(1, AudioOp::ExpChirplet(variant), 0, 1).unwrap();
            let before = cache.stats().renders;
            let rendered = g
                .render_cached((1, 0), variant.sample_rate, "native-v1", &mut cache)
                .unwrap();
            assert_eq!(cache.stats().renders, before + 1);
            assert_ne!(*rendered, *cached);
        }

        let mut bad = spec;
        bad.start_frequency_hz = 0.0;
        let mut bad_graph = AudioGraph::default();
        bad_graph
            .add_node(1, AudioOp::ExpChirplet(bad), 0, 1)
            .unwrap();
        assert_eq!(bad_graph.render((1, 0)), Err(GraphError::RenderFailure));
    }
}
