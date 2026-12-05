//! Exponentially damped mono sine wave atom with sinusoidal vibrato (periodic FM).
//!
//! Pairs with [`crate::damped_sine`], [`crate::chirplet`], [`crate::gabor_atom`],
//! and [`crate::harmonic_stack`] as a Matching Pursuit dictionary atom for
//! sustained or decaying tones with periodic pitch modulation.
//!
//! # Analytic phase integral
//!
//! Instantaneous frequency at elapsed time `t = n / sample_rate` is:
//! `f(t) = frequency_hz * (1 + vibrato_depth * sin(2π * vibrato_rate_hz * t + φ_v))`,
//! where `φ_v = 2π * vibrato_phase_cycles`.
//!
//! When `vibrato_rate_hz > 0` and `vibrato_depth > 0`, the exact analytic
//! integral of `f(τ)` over `[0, t]` in cycles is:
//! `Φ(t) = phase_cycles + frequency_hz * t + (frequency_hz * vibrato_depth / (2π * vibrato_rate_hz)) * (cos(φ_v) - cos(2π * vibrato_rate_hz * t + φ_v))`.
//!
//! Equivalently, using the identity
//! `cos(φ_v) - cos(φ_v + 2u) = 2 * sin(φ_v + u) * sin(u)` with
//! `u = π * vibrato_rate_hz * t`, the modulation phase term evaluates without
//! cancellation as
//! `(frequency_hz * vibrato_depth / (π * vibrato_rate_hz)) * sin(φ_v + u) * sin(u)`
//! (and `frequency_hz * vibrato_depth * t * sin(φ_v + u) * (1 - u^2 / 6)` for
//! `u < 1e-8`).
//!
//! When `vibrato_rate_hz == 0` or `vibrato_depth == 0`, vibrato modulation is
//! disabled and the output reduces identically to [`crate::damped_sine`].

use functone_core::{AudioBuffer, FrameCount, Sample, SampleRate};

/// Parameters for an exponentially damped mono vibrato sine atom.
///
/// Evaluates `amplitude * exp(-damping_rate_per_second * t) * sin(2π * Φ(t))`
/// analytically per frame without phase accumulation, where `Φ(t)` is the
/// closed-form integral of
/// `f(t) = frequency_hz * (1 + vibrato_depth * sin(2π * vibrato_rate_hz * t + 2π * vibrato_phase_cycles))`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VibratoAtomSpec {
    /// Center oscillation frequency in Hz. Must be finite and in `[0, sample_rate / 2)`.
    /// When vibrato is active (`vibrato_rate_hz > 0` and `vibrato_depth > 0`),
    /// peak instantaneous frequency `frequency_hz * (1 + vibrato_depth)` must
    /// also remain strictly below `sample_rate / 2`.
    pub frequency_hz: f64,
    /// Exponential damping rate in reciprocal seconds (`s^-1`).
    /// Must be finite and non-negative (`0.0` yields an undamped vibrato tone).
    pub damping_rate_per_second: f64,
    /// Vibrato LFO rate in Hz. Must be finite and non-negative.
    /// `0.0` disables vibrato regardless of `vibrato_depth` (matching [`crate::damped_sine`]).
    pub vibrato_rate_hz: f64,
    /// Relative vibrato depth in `[0.0, 1.0)`.
    /// Restricting to `< 1.0` keeps instantaneous frequency strictly positive
    /// whenever `frequency_hz > 0.0`.
    pub vibrato_depth: f64,
    /// Initial vibrato LFO phase in cycles at frame zero. Must be finite.
    pub vibrato_phase_cycles: f64,
    /// Initial linear peak amplitude in signed Q4.28 storage.
    pub amplitude: Sample,
    /// Initial carrier phase in cycles at frame zero. Must be finite.
    pub phase_cycles: f64,
    /// Number of output frames to generate.
    pub frames: FrameCount,
    /// Explicit sample rate for converting integer frame indices.
    pub sample_rate: SampleRate,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VibratoAtomError {
    InvalidFrequency,
    InvalidDampingRate,
    InvalidVibratoRate,
    InvalidVibratoDepth,
    InvalidVibratoPhase,
    InvalidPhase,
    NonFinite,
    Allocation,
}

impl core::fmt::Display for VibratoAtomError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for VibratoAtomError {}

/// Generates one mono exponentially damped sine wave atom with sinusoidal vibrato.
///
/// Phase is computed analytically per frame from the closed-form integral of
/// the instantaneous frequency without accumulation. Floating-point
/// trigonometry and exponential evaluation classify this operation as `Pure`.
/// Each output sample is quantized once to signed Q4.28 using ties-to-even
/// rounding and saturation.
pub fn vibrato_atom(spec: VibratoAtomSpec) -> Result<AudioBuffer, VibratoAtomError> {
    let rate = spec.sample_rate.get() as f64;
    let nyquist = rate / 2.0;

    if !spec.frequency_hz.is_finite() || spec.frequency_hz < 0.0 || spec.frequency_hz >= nyquist {
        return Err(VibratoAtomError::InvalidFrequency);
    }
    if !spec.damping_rate_per_second.is_finite() || spec.damping_rate_per_second < 0.0 {
        return Err(VibratoAtomError::InvalidDampingRate);
    }
    if !spec.vibrato_rate_hz.is_finite() || spec.vibrato_rate_hz < 0.0 {
        return Err(VibratoAtomError::InvalidVibratoRate);
    }
    if !spec.vibrato_depth.is_finite() || spec.vibrato_depth < 0.0 || spec.vibrato_depth >= 1.0 {
        return Err(VibratoAtomError::InvalidVibratoDepth);
    }
    if !spec.vibrato_phase_cycles.is_finite() {
        return Err(VibratoAtomError::InvalidVibratoPhase);
    }
    if !spec.phase_cycles.is_finite() {
        return Err(VibratoAtomError::InvalidPhase);
    }

    let vibrato_active = spec.vibrato_rate_hz > 0.0 && spec.vibrato_depth > 0.0;
    if vibrato_active && spec.frequency_hz * (1.0 + spec.vibrato_depth) >= nyquist {
        return Err(VibratoAtomError::InvalidFrequency);
    }

    let frames = usize::try_from(spec.frames.get()).map_err(|_| VibratoAtomError::Allocation)?;
    if frames == 0 {
        return AudioBuffer::silence(1, 0).map_err(|_| VibratoAtomError::Allocation);
    }

    let mut channel = Vec::new();
    channel
        .try_reserve_exact(frames)
        .map_err(|_| VibratoAtomError::Allocation)?;

    let amplitude = spec.amplitude.to_f64();
    let initial_phase = spec.phase_cycles.rem_euclid(1.0);
    let phi_v = core::f64::consts::TAU * spec.vibrato_phase_cycles.rem_euclid(1.0);
    let mod_scale = if vibrato_active {
        (spec.frequency_hz * spec.vibrato_depth) / (core::f64::consts::PI * spec.vibrato_rate_hz)
    } else {
        0.0
    };

    for n in 0..frames {
        let t = n as f64 / rate;
        let decay = (-spec.damping_rate_per_second * t).exp();
        let phase = if vibrato_active {
            let half_cycles = spec.vibrato_rate_hz * t;
            let u = core::f64::consts::PI * half_cycles;
            let u_wrapped = core::f64::consts::PI * half_cycles.rem_euclid(2.0);
            let vibrato_cycles = if u < 1e-8 {
                spec.frequency_hz
                    * spec.vibrato_depth
                    * t
                    * (phi_v + u_wrapped).sin()
                    * (1.0 - (u * u) / 6.0)
            } else {
                mod_scale * (phi_v + u_wrapped).sin() * u_wrapped.sin()
            };
            (initial_phase + spec.frequency_hz * t + vibrato_cycles).rem_euclid(1.0)
        } else {
            (initial_phase + spec.frequency_hz * t).rem_euclid(1.0)
        };
        let value = amplitude * decay * (core::f64::consts::TAU * phase).sin();
        if !value.is_finite() {
            return Err(VibratoAtomError::NonFinite);
        }
        let sample = Sample::from_f64(value).ok_or(VibratoAtomError::NonFinite)?;
        channel.push(sample);
    }

    AudioBuffer::from_channels(vec![channel]).map_err(|_| VibratoAtomError::Allocation)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        AudioGraph, AudioOp, DampedSineSpec, GraphError, MemoryRenderCache, Reproducibility,
        damped_sine,
    };
    use functone_core::FramePosition;

    fn sample_rate() -> SampleRate {
        SampleRate::new(48_000).unwrap()
    }

    fn base_spec() -> VibratoAtomSpec {
        VibratoAtomSpec {
            frequency_hz: 440.0,
            damping_rate_per_second: 2.0,
            vibrato_rate_hz: 5.0,
            vibrato_depth: 0.06,
            vibrato_phase_cycles: 0.0,
            amplitude: Sample::ONE,
            phase_cycles: 0.0,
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

    #[test]
    fn zero_depth_or_zero_rate_matches_damped_sine_bit_for_bit() {
        let rate = sample_rate();
        let damped_spec = DampedSineSpec {
            frequency_hz: 440.0,
            damping_rate_per_second: 3.5,
            amplitude: Sample::from_f64(0.75).unwrap(),
            phase_cycles: 0.25,
            frames: FrameCount::new(2_048),
            sample_rate: rate,
        };
        let expected = damped_sine(damped_spec).unwrap();

        // vibrato_depth == 0.0 with non-zero vibrato_rate_hz
        let zero_depth = vibrato_atom(VibratoAtomSpec {
            frequency_hz: damped_spec.frequency_hz,
            damping_rate_per_second: damped_spec.damping_rate_per_second,
            vibrato_rate_hz: 6.0,
            vibrato_depth: 0.0,
            vibrato_phase_cycles: 0.37,
            amplitude: damped_spec.amplitude,
            phase_cycles: damped_spec.phase_cycles,
            frames: damped_spec.frames,
            sample_rate: rate,
        })
        .unwrap();
        assert_eq!(zero_depth, expected);

        // vibrato_rate_hz == 0.0 with non-zero vibrato_depth
        let zero_rate = vibrato_atom(VibratoAtomSpec {
            frequency_hz: damped_spec.frequency_hz,
            damping_rate_per_second: damped_spec.damping_rate_per_second,
            vibrato_rate_hz: 0.0,
            vibrato_depth: 0.5,
            vibrato_phase_cycles: 0.25,
            amplitude: damped_spec.amplitude,
            phase_cycles: damped_spec.phase_cycles,
            frames: damped_spec.frames,
            sample_rate: rate,
        })
        .unwrap();
        assert_eq!(zero_rate, expected);
    }

    #[test]
    fn average_frequency_over_integer_vibrato_periods_matches_center_frequency() {
        let rate = sample_rate();
        let f0 = 440.0;
        let vib_rate = 5.0; // 0.2 s period => 1.0 s = 5 exact vibrato periods.
        // Include 2 extra frames so the upward zero crossing at t = 1.0 s (frame 48,000) is captured.
        let one_second_frames = rate.get() as usize;
        let frames = one_second_frames + 2;

        for vib_phase in [0.0, 0.17, 0.5, 0.83] {
            let buf = vibrato_atom(VibratoAtomSpec {
                frequency_hz: f0,
                damping_rate_per_second: 0.0,
                vibrato_rate_hz: vib_rate,
                vibrato_depth: 0.08,
                vibrato_phase_cycles: vib_phase,
                amplitude: Sample::ONE,
                phase_cycles: 0.0,
                frames: FrameCount::new(frames as u64),
                sample_rate: rate,
            })
            .unwrap();
            let crossings = upward_zero_crossings(buf.channel(0).unwrap());
            // Frame 0 is crossing #0, and t = 1.0 s (exact 5 vibrato periods) is crossing #440.
            assert_eq!(crossings.len(), 441);
            let elapsed_seconds = (crossings[440] - crossings[0]) / rate.get() as f64;
            let avg_hz = 440.0 / elapsed_seconds;
            assert!(
                (avg_hz - f0).abs() < 1e-3,
                "expected average frequency ~{f0} Hz over exact 5 vibrato periods for vib_phase={vib_phase}, got {avg_hz} Hz"
            );
        }
    }

    #[test]
    fn zero_crossing_intervals_oscillate_with_vibrato_depth_and_rate() {
        let rate = sample_rate();
        let f0 = 440.0;
        let depth = 0.10;
        let vib_rate = 5.0; // period = 9,600 frames
        let buf = vibrato_atom(VibratoAtomSpec {
            frequency_hz: f0,
            damping_rate_per_second: 0.0,
            vibrato_rate_hz: vib_rate,
            vibrato_depth: depth,
            vibrato_phase_cycles: 0.0,
            amplitude: Sample::ONE,
            phase_cycles: 0.0,
            frames: FrameCount::new(rate.get() as u64), // 1.0 s = 5 vibrato periods
            sample_rate: rate,
        })
        .unwrap();

        let crossings = upward_zero_crossings(buf.channel(0).unwrap());
        let intervals: Vec<f64> = crossings.windows(2).map(|w| w[1] - w[0]).collect();

        let min_interval = intervals.iter().copied().fold(f64::INFINITY, f64::min);
        let max_interval = intervals.iter().copied().fold(0.0_f64, f64::max);

        let expected_min = rate.get() as f64 / (f0 * (1.0 + depth));
        let expected_max = rate.get() as f64 / (f0 * (1.0 - depth));
        assert!(
            (min_interval - expected_min).abs() < 0.5,
            "expected min interval ~{expected_min} frames, got {min_interval}"
        );
        assert!(
            (max_interval - expected_max).abs() < 0.5,
            "expected max interval ~{expected_max} frames, got {max_interval}"
        );
        assert!(
            max_interval / min_interval > 1.18,
            "expected clear interval modulation: min={min_interval}, max={max_interval}"
        );

        // Verify interval pattern repeats after one vibrato period (9,600 frames).
        let vib_period_frames = rate.get() as f64 / vib_rate;
        let interval_near = |target_frame: f64| {
            let idx = crossings
                .iter()
                .enumerate()
                .take(intervals.len())
                .min_by(|(_, a), (_, b)| {
                    ((*a - target_frame).abs()).total_cmp(&((*b - target_frame).abs()))
                })
                .unwrap()
                .0;
            intervals[idx]
        };
        // Quarter vibrato period (sin = +1 => highest freq => shortest interval).
        let q1 = interval_near(0.25 * vib_period_frames);
        let q1_next = interval_near(1.25 * vib_period_frames);
        // Three-quarter vibrato period (sin = -1 => lowest freq => longest interval).
        let q3 = interval_near(0.75 * vib_period_frames);
        let q3_next = interval_near(1.75 * vib_period_frames);
        assert!((q1 - q1_next).abs() < 0.5);
        assert!((q3 - q3_next).abs() < 0.5);
        assert!(q3 > q1 * 1.18);
    }

    #[test]
    fn zero_frames_tiny_rate_and_invalid_parameters_are_validated() {
        let base = base_spec();

        // Tiny positive vibrato rate exercises Taylor branch without NaN/Inf.
        let tiny_rate = vibrato_atom(VibratoAtomSpec {
            vibrato_rate_hz: f64::MIN_POSITIVE,
            frames: FrameCount::new(64),
            ..base
        })
        .unwrap();
        assert_eq!(tiny_rate.frame_count(), 64);

        // Zero frames succeeds for valid spec and still validates invalid parameters.
        let mut empty_spec = base;
        empty_spec.frames = FrameCount::new(0);
        let empty = vibrato_atom(empty_spec).unwrap();
        assert_eq!(empty.channel_count(), 1);
        assert_eq!(empty.frame_count(), 0);

        empty_spec.vibrato_depth = 1.0;
        assert_eq!(
            vibrato_atom(empty_spec),
            Err(VibratoAtomError::InvalidVibratoDepth)
        );

        for bad_freq in [
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            -1.0,
            24_000.0,
            48_000.0,
        ] {
            let mut spec = base;
            spec.frequency_hz = bad_freq;
            assert_eq!(vibrato_atom(spec), Err(VibratoAtomError::InvalidFrequency));
        }

        // Peak instantaneous frequency exceeding Nyquist while vibrato is active is rejected.
        assert_eq!(
            vibrato_atom(VibratoAtomSpec {
                frequency_hz: 20_000.0,
                vibrato_rate_hz: 5.0,
                vibrato_depth: 0.25, // peak = 25,000 Hz >= 24,000 Hz
                ..base
            }),
            Err(VibratoAtomError::InvalidFrequency)
        );

        for bad_damping in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1e-9, -5.0] {
            let mut spec = base;
            spec.damping_rate_per_second = bad_damping;
            assert_eq!(
                vibrato_atom(spec),
                Err(VibratoAtomError::InvalidDampingRate)
            );
        }

        for bad_rate in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1e-9, -3.0] {
            let mut spec = base;
            spec.vibrato_rate_hz = bad_rate;
            assert_eq!(
                vibrato_atom(spec),
                Err(VibratoAtomError::InvalidVibratoRate)
            );
        }

        for bad_depth in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -0.1, 1.0, 1.5] {
            let mut spec = base;
            spec.vibrato_depth = bad_depth;
            assert_eq!(
                vibrato_atom(spec),
                Err(VibratoAtomError::InvalidVibratoDepth)
            );
        }

        for bad_vphase in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let mut spec = base;
            spec.vibrato_phase_cycles = bad_vphase;
            assert_eq!(
                vibrato_atom(spec),
                Err(VibratoAtomError::InvalidVibratoPhase)
            );
        }

        for bad_phase in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let mut spec = base;
            spec.phase_cycles = bad_phase;
            assert_eq!(vibrato_atom(spec), Err(VibratoAtomError::InvalidPhase));
        }
    }

    #[test]
    fn graph_node_renders_is_pure_and_caches_by_all_parameters() {
        let spec = VibratoAtomSpec {
            frames: FrameCount::new(512),
            ..base_spec()
        };
        let mut graph = AudioGraph::default();
        assert_eq!(
            graph.add_node(1, AudioOp::VibratoAtom(spec), 1, 1),
            Err(GraphError::InvalidPort)
        );
        graph.add_node(1, AudioOp::VibratoAtom(spec), 0, 1).unwrap();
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
        assert_eq!(uncached.buffer(), &vibrato_atom(spec).unwrap());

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
            VibratoAtomSpec {
                frequency_hz: 441.0,
                ..spec
            },
            VibratoAtomSpec {
                damping_rate_per_second: 3.0,
                ..spec
            },
            VibratoAtomSpec {
                vibrato_rate_hz: 6.0,
                ..spec
            },
            VibratoAtomSpec {
                vibrato_depth: 0.08,
                ..spec
            },
            VibratoAtomSpec {
                vibrato_phase_cycles: 0.25,
                ..spec
            },
            VibratoAtomSpec {
                amplitude: Sample::from_f64(0.5).unwrap(),
                ..spec
            },
            VibratoAtomSpec {
                phase_cycles: 0.25,
                ..spec
            },
            VibratoAtomSpec {
                frames: FrameCount::new(513),
                ..spec
            },
            VibratoAtomSpec {
                sample_rate: SampleRate::new(44_100).unwrap(),
                ..spec
            },
        ];
        for variant in variants {
            let mut g = AudioGraph::default();
            g.add_node(1, AudioOp::VibratoAtom(variant), 0, 1).unwrap();
            let before = cache.stats().renders;
            let rendered = g
                .render_cached((1, 0), variant.sample_rate, "native-v1", &mut cache)
                .unwrap();
            assert_eq!(cache.stats().renders, before + 1);
            assert_ne!(*rendered, *cached);
        }

        let mut bad = spec;
        bad.vibrato_depth = 1.0;
        let mut bad_graph = AudioGraph::default();
        bad_graph
            .add_node(1, AudioOp::VibratoAtom(bad), 0, 1)
            .unwrap();
        assert_eq!(bad_graph.render((1, 0)), Err(GraphError::RenderFailure));
    }
}
