//! Liljencrants-Fant (LF) model glottal flow derivative mono source.
//!
//! Unlike [`crate::glottal_pulse`] (Rosenberg model), which synthesizes the
//! unipolar glottal volume velocity (flow) waveform itself, the LF model
//! synthesizes the bipolar **glottal flow derivative** `E(t) = U'(t)` with a
//! sharp negative excitation peak `-Ee` at glottal closure `t = te` and zero
//! net integral over each period.

use functone_core::{AudioBuffer, FrameCount, Sample, SampleRate};

/// Parameters for a Liljencrants-Fant (LF) glottal flow derivative source.
///
/// Unlike [`crate::GlottalPulseSpec`] (Rosenberg glottal flow), this source
/// emits the **glottal flow derivative** `E(t)`:
/// - Opening phase (`0 <= t < te`): `E(t) = E0 * exp(alpha * t) * sin(omega_g * t)`,
///   with `omega_g = π / tp` and `E0` determined from `E(te^-) = -Ee`.
/// - Return phase (`te <= t < T0`):
///   `E(t) = -(Ee / (epsilon * ta)) * (exp(-epsilon * (t - te)) - exp(-epsilon * (T0 - te)))`,
///   with `epsilon = 1 / ta`.
///
/// The exponential growth rate `alpha` is solved once per specification via
/// bisection from the zero-mean (area-balance) constraint over one period.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlottalPulseLfSpec {
    /// Fundamental pulse frequency in Hz (`T0 = 1 / frequency_hz`).
    /// Must be finite and in `(0, sample_rate / 2)`.
    pub frequency_hz: f64,
    /// Normalized time of the glottal flow peak `tp / T0` in `(0, 1)`.
    pub peak_phase: f64,
    /// Normalized glottal closure instant `te / T0`.
    /// Must satisfy `peak_phase < closure_phase < min(1.0, 2.0 * peak_phase)`
    /// so that `sin(π * closure_phase / peak_phase) < 0`.
    pub closure_phase: f64,
    /// Normalized return-phase time constant `ta / T0`, strictly positive (`> 0`).
    pub return_phase: f64,
    /// Negative derivative peak magnitude `Ee` at `t = te`, in signed Q4.28 storage.
    pub amplitude: Sample,
    /// Initial phase in cycles at frame zero. Must be finite.
    pub phase_cycles: f64,
    /// Number of output frames to generate.
    pub frames: FrameCount,
    /// Explicit sample rate for converting integer frame indices.
    pub sample_rate: SampleRate,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GlottalPulseLfError {
    InvalidFrequency,
    InvalidPeakPhase,
    InvalidClosurePhase,
    InvalidReturnPhase,
    InvalidPhase,
    SolverFailed,
    NonFinite,
    Allocation,
}

impl core::fmt::Display for GlottalPulseLfError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for GlottalPulseLfError {}

/// Normalized return-phase integral `I_return = (1 / (T0 * Ee)) * ∫_{te}^{T0} E(t) dt < 0`.
fn normalized_return_integral(closure_phase: f64, return_phase: f64) -> f64 {
    let delta = 1.0 - closure_phase;
    let gamma = delta / return_phase;
    // `1 - (1 + gamma) * exp(-gamma)` loses precision for tiny `gamma`; use Taylor series there.
    let bracket = if gamma < 1e-4 {
        let g2 = gamma * gamma;
        g2 * (0.5 - gamma * (1.0 / 3.0 - gamma * (0.125 - gamma / 30.0)))
    } else {
        1.0 - (1.0 + gamma) * (-gamma).exp()
    };
    -return_phase * bracket
}

/// Normalized opening-phase integral `I_open(alpha_norm) = (1 / (T0 * Ee)) * ∫_0^{te} E(t) dt`.
fn normalized_open_integral(
    alpha_norm: f64,
    omega_norm: f64,
    closure_phase: f64,
    sin_e: f64,
    cos_e: f64,
) -> f64 {
    let s_e = -sin_e;
    let denom = s_e * (alpha_norm * alpha_norm + omega_norm * omega_norm);
    let exp_term = (-alpha_norm * closure_phase).exp();
    (alpha_norm * sin_e - omega_norm * cos_e + omega_norm * exp_term) / denom
}

/// Solves dimensionless `alpha_norm = alpha * T0` by bisection so that
/// `I_open(alpha_norm) + I_return == 0`.
fn solve_alpha_norm(
    omega_norm: f64,
    closure_phase: f64,
    return_phase: f64,
    sin_e: f64,
    cos_e: f64,
) -> Result<f64, GlottalPulseLfError> {
    let i_return = normalized_return_integral(closure_phase, return_phase);
    if !i_return.is_finite() || i_return >= 0.0 {
        return Err(GlottalPulseLfError::SolverFailed);
    }

    let residual = |alpha_norm: f64| -> f64 {
        normalized_open_integral(alpha_norm, omega_norm, closure_phase, sin_e, cos_e) + i_return
    };

    let f0 = residual(0.0);
    if !f0.is_finite() {
        return Err(GlottalPulseLfError::SolverFailed);
    }
    if f0 == 0.0 {
        return Ok(0.0);
    }

    // `residual(alpha_norm)` is strictly decreasing wherever `I_open >= 0`, with
    // limit +inf as alpha_norm -> -inf and limit `i_return < 0` as alpha_norm -> +inf.
    let (mut lo, mut hi) = if f0 > 0.0 {
        let mut upper = 1.0_f64;
        loop {
            let fu = residual(upper);
            if !fu.is_finite() {
                return Err(GlottalPulseLfError::SolverFailed);
            }
            if fu <= 0.0 {
                break (0.0, upper);
            }
            upper *= 2.0;
            if upper > 1e12 {
                return Err(GlottalPulseLfError::SolverFailed);
            }
        }
    } else {
        let min_alpha = -700.0 / closure_phase;
        let mut lower = -1.0_f64;
        loop {
            let clamped = lower.max(min_alpha);
            let fl = residual(clamped);
            if !fl.is_finite() {
                return Err(GlottalPulseLfError::SolverFailed);
            }
            if fl >= 0.0 {
                break (clamped, 0.0);
            }
            if clamped <= min_alpha {
                return Err(GlottalPulseLfError::SolverFailed);
            }
            lower *= 2.0;
        }
    };

    for _ in 0..100 {
        let mid = 0.5 * (lo + hi);
        if mid == lo || mid == hi {
            break;
        }
        let fm = residual(mid);
        if !fm.is_finite() {
            return Err(GlottalPulseLfError::SolverFailed);
        }
        if fm > 0.0 {
            lo = mid;
        } else {
            hi = mid;
        }
    }

    let alpha_norm = 0.5 * (lo + hi);
    if alpha_norm.is_finite() {
        Ok(alpha_norm)
    } else {
        Err(GlottalPulseLfError::SolverFailed)
    }
}

/// Generates one mono Liljencrants-Fant (LF) glottal flow derivative buffer.
///
/// Phase is evaluated analytically per frame without accumulation. `alpha` and
/// `E0` are solved once per call from the zero-integral and `E(te^-) = -Ee`
/// constraints. Floating-point evaluation classifies this operation as `Pure`.
/// Each output sample is quantized once to signed Q4.28 using ties-to-even
/// rounding and saturation.
pub fn glottal_pulse_lf(spec: GlottalPulseLfSpec) -> Result<AudioBuffer, GlottalPulseLfError> {
    let rate = spec.sample_rate.get() as f64;
    if !spec.frequency_hz.is_finite() || spec.frequency_hz <= 0.0 || spec.frequency_hz >= rate / 2.0
    {
        return Err(GlottalPulseLfError::InvalidFrequency);
    }
    if !spec.peak_phase.is_finite() || spec.peak_phase <= 0.0 || spec.peak_phase >= 1.0 {
        return Err(GlottalPulseLfError::InvalidPeakPhase);
    }
    if !spec.closure_phase.is_finite()
        || spec.closure_phase <= spec.peak_phase
        || spec.closure_phase >= 1.0
        || spec.closure_phase >= 2.0 * spec.peak_phase
    {
        return Err(GlottalPulseLfError::InvalidClosurePhase);
    }
    if !spec.return_phase.is_finite() || spec.return_phase <= 0.0 {
        return Err(GlottalPulseLfError::InvalidReturnPhase);
    }
    if !spec.phase_cycles.is_finite() {
        return Err(GlottalPulseLfError::InvalidPhase);
    }

    let omega_norm = core::f64::consts::PI / spec.peak_phase;
    let angle_e = omega_norm * spec.closure_phase;
    let sin_e = angle_e.sin();
    let cos_e = angle_e.cos();
    if !sin_e.is_finite() || sin_e >= 0.0 || !cos_e.is_finite() {
        return Err(GlottalPulseLfError::InvalidClosurePhase);
    }

    let alpha_norm = solve_alpha_norm(
        omega_norm,
        spec.closure_phase,
        spec.return_phase,
        sin_e,
        cos_e,
    )?;

    let frames = usize::try_from(spec.frames.get()).map_err(|_| GlottalPulseLfError::Allocation)?;
    if frames == 0 {
        return AudioBuffer::silence(1, 0).map_err(|_| GlottalPulseLfError::Allocation);
    }

    let mut channel = Vec::new();
    channel
        .try_reserve_exact(frames)
        .map_err(|_| GlottalPulseLfError::Allocation)?;

    let ee = spec.amplitude.to_f64();
    let s_e = -sin_e;
    let initial_phase = spec.phase_cycles.rem_euclid(1.0);
    let end_exp = (-((1.0 - spec.closure_phase) / spec.return_phase)).exp();

    for n in 0..frames {
        let elapsed = n as f64 / rate;
        let p = (initial_phase + spec.frequency_hz * elapsed).rem_euclid(1.0);
        let value = if p < spec.closure_phase {
            // Equivalent to E0 * exp(alpha * t) * sin(omega_g * t) with E0 = -Ee / (exp(alpha * te) * sin(omega_g * te)).
            ee * (alpha_norm * (p - spec.closure_phase)).exp() * (omega_norm * p).sin() / s_e
        } else {
            // With epsilon = 1 / ta, epsilon * ta == 1.
            -ee * (-((p - spec.closure_phase) / spec.return_phase)).exp() + ee * end_exp
        };
        if !value.is_finite() {
            return Err(GlottalPulseLfError::NonFinite);
        }
        let sample = Sample::from_f64(value).ok_or(GlottalPulseLfError::NonFinite)?;
        channel.push(sample);
    }

    AudioBuffer::from_channels(vec![channel]).map_err(|_| GlottalPulseLfError::Allocation)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AudioGraph, AudioOp, GraphError, MemoryRenderCache, Reproducibility};
    use functone_core::FramePosition;

    fn sample_rate() -> SampleRate {
        SampleRate::new(48_000).unwrap()
    }

    fn base_spec() -> GlottalPulseLfSpec {
        GlottalPulseLfSpec {
            frequency_hz: 120.0,
            peak_phase: 0.40,
            closure_phase: 0.55,
            return_phase: 0.03,
            amplitude: Sample::ONE,
            phase_cycles: 0.0,
            frames: FrameCount::new(400),
            sample_rate: sample_rate(),
        }
    }

    #[test]
    fn single_period_integral_is_near_zero_for_positive_and_negative_alpha_regimes() {
        // 120 Hz at 48 kHz => exact 400-frame period.
        for (peak_phase, closure_phase, return_phase) in [
            (0.40, 0.55, 0.03),
            (0.35, 0.45, 0.015),
            (0.50, 0.70, 0.12),
            (0.40, 0.65, 0.50),
        ] {
            let buf = glottal_pulse_lf(GlottalPulseLfSpec {
                frequency_hz: 120.0,
                peak_phase,
                closure_phase,
                return_phase,
                amplitude: Sample::ONE,
                phase_cycles: 0.0,
                frames: FrameCount::new(400),
                sample_rate: sample_rate(),
            })
            .unwrap();
            let ch = buf.channel(0).unwrap();
            let mean: f64 = ch.iter().map(|s| s.to_f64()).sum::<f64>() / ch.len() as f64;
            assert!(
                mean.abs() < 2e-3,
                "expected near-zero period mean for ({peak_phase}, {closure_phase}, {return_phase}), got {mean}"
            );
        }
    }

    #[test]
    fn negative_peak_appears_at_closure_phase_with_amplitude_magnitude() {
        let spec = base_spec();
        let buf = glottal_pulse_lf(spec).unwrap();
        let ch = buf.channel(0).unwrap();

        // Period is 400 frames; closure_phase = 0.55 => frame 220.
        let (min_idx, min_sample) = ch.iter().enumerate().min_by_key(|(_, s)| s.raw()).unwrap();
        let expected_idx = (spec.closure_phase * 400.0).round() as usize;
        assert!(
            min_idx.abs_diff(expected_idx) <= 1,
            "expected negative peak near frame {expected_idx}, got {min_idx}"
        );
        assert!(
            (min_sample.to_f64() + spec.amplitude.to_f64()).abs() < 0.05,
            "expected negative peak near -{}, got {}",
            spec.amplitude.to_f64(),
            min_sample.to_f64()
        );

        // Positive opening lobe exists before peak_phase (frame 160).
        assert!(ch[1..160].iter().any(|s| s.to_f64() > 0.1));
    }

    #[test]
    fn larger_return_phase_decays_more_gently_after_closure() {
        let fast_return = glottal_pulse_lf(GlottalPulseLfSpec {
            return_phase: 0.015,
            ..base_spec()
        })
        .unwrap();
        let slow_return = glottal_pulse_lf(GlottalPulseLfSpec {
            return_phase: 0.12,
            ..base_spec()
        })
        .unwrap();

        let fast_ch = fast_return.channel(0).unwrap();
        let slow_ch = slow_return.channel(0).unwrap();
        // Closure is at frame 220; inspect 20 frames later (frame 240, delta_p = 0.05).
        let probe = 240;
        let fast_ratio = fast_ch[probe].to_f64().abs() / fast_ch[220].to_f64().abs();
        let slow_ratio = slow_ch[probe].to_f64().abs() / slow_ch[220].to_f64().abs();
        assert!(
            slow_ratio > fast_ratio * 5.0,
            "expected gentler return decay with larger return_phase: slow_ratio={slow_ratio}, fast_ratio={fast_ratio}"
        );
    }

    #[test]
    fn cycle_count_matches_frequency_and_frame_count() {
        let rate = sample_rate();
        // 150 Hz over 48,000 frames (1 s) => 150 cycles.
        let buf = glottal_pulse_lf(GlottalPulseLfSpec {
            frequency_hz: 150.0,
            frames: FrameCount::new(48_000),
            sample_rate: rate,
            ..base_spec()
        })
        .unwrap();
        let ch = buf.channel(0).unwrap();
        // Count negative-going zero crossings across the closure downward transition (1 per cycle).
        let neg_crossings = ch
            .windows(2)
            .filter(|pair| pair[0].raw() > 0 && pair[1].raw() <= 0)
            .count();
        assert_eq!(neg_crossings, 150);

        // Non-integer period: 137.5 Hz over 0.4 s (19,200 frames) => 55 cycles.
        let buf_frac = glottal_pulse_lf(GlottalPulseLfSpec {
            frequency_hz: 137.5,
            frames: FrameCount::new(19_200),
            sample_rate: rate,
            ..base_spec()
        })
        .unwrap();
        let frac_crossings = buf_frac
            .channel(0)
            .unwrap()
            .windows(2)
            .filter(|pair| pair[0].raw() > 0 && pair[1].raw() <= 0)
            .count();
        assert_eq!(frac_crossings, 55);
    }

    #[test]
    fn zero_frames_and_invalid_parameters_are_validated() {
        let base = base_spec();
        let mut empty_spec = base;
        empty_spec.frames = FrameCount::new(0);
        let empty = glottal_pulse_lf(empty_spec).unwrap();
        assert_eq!(empty.channel_count(), 1);
        assert_eq!(empty.frame_count(), 0);

        empty_spec.closure_phase = empty_spec.peak_phase;
        assert_eq!(
            glottal_pulse_lf(empty_spec),
            Err(GlottalPulseLfError::InvalidClosurePhase)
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
            let mut spec = base;
            spec.frequency_hz = bad_freq;
            assert_eq!(
                glottal_pulse_lf(spec),
                Err(GlottalPulseLfError::InvalidFrequency)
            );
        }

        for bad_peak in [
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            -0.1,
            0.0,
            1.0,
            1.5,
        ] {
            let mut spec = base;
            spec.peak_phase = bad_peak;
            assert_eq!(
                glottal_pulse_lf(spec),
                Err(GlottalPulseLfError::InvalidPeakPhase)
            );
        }

        // closure_phase <= peak_phase, >= 1.0, or >= 2 * peak_phase.
        for bad_closure in [
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            0.2,
            0.40,
            0.80,
            0.90,
            1.0,
        ] {
            let mut spec = base;
            spec.closure_phase = bad_closure;
            assert_eq!(
                glottal_pulse_lf(spec),
                Err(GlottalPulseLfError::InvalidClosurePhase)
            );
        }

        for bad_return in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -0.1, 0.0] {
            let mut spec = base;
            spec.return_phase = bad_return;
            assert_eq!(
                glottal_pulse_lf(spec),
                Err(GlottalPulseLfError::InvalidReturnPhase)
            );
        }

        for bad_phase in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let mut spec = base;
            spec.phase_cycles = bad_phase;
            assert_eq!(
                glottal_pulse_lf(spec),
                Err(GlottalPulseLfError::InvalidPhase)
            );
        }
    }

    #[test]
    fn graph_node_renders_is_pure_and_caches_by_all_parameters() {
        let spec = base_spec();
        let mut graph = AudioGraph::default();
        assert_eq!(
            graph.add_node(1, AudioOp::GlottalPulseLf(spec), 1, 1),
            Err(GraphError::InvalidPort)
        );
        graph
            .add_node(1, AudioOp::GlottalPulseLf(spec), 0, 1)
            .unwrap();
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
        assert_eq!(uncached.buffer(), &glottal_pulse_lf(spec).unwrap());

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
            GlottalPulseLfSpec {
                frequency_hz: 150.0,
                ..spec
            },
            GlottalPulseLfSpec {
                peak_phase: 0.42,
                ..spec
            },
            GlottalPulseLfSpec {
                closure_phase: 0.60,
                ..spec
            },
            GlottalPulseLfSpec {
                return_phase: 0.05,
                ..spec
            },
            GlottalPulseLfSpec {
                amplitude: Sample::from_f64(0.5).unwrap(),
                ..spec
            },
            GlottalPulseLfSpec {
                phase_cycles: 0.25,
                ..spec
            },
            GlottalPulseLfSpec {
                frames: FrameCount::new(401),
                ..spec
            },
            GlottalPulseLfSpec {
                sample_rate: SampleRate::new(44_100).unwrap(),
                ..spec
            },
        ];
        for variant in variants {
            let mut g = AudioGraph::default();
            g.add_node(1, AudioOp::GlottalPulseLf(variant), 0, 1)
                .unwrap();
            let before = cache.stats().renders;
            let rendered = g
                .render_cached((1, 0), variant.sample_rate, "native-v1", &mut cache)
                .unwrap();
            assert_eq!(cache.stats().renders, before + 1);
            assert_ne!(*rendered, *cached);
        }

        let mut bad = spec;
        bad.closure_phase = bad.peak_phase;
        let mut bad_graph = AudioGraph::default();
        bad_graph
            .add_node(1, AudioOp::GlottalPulseLf(bad), 0, 1)
            .unwrap();
        assert_eq!(bad_graph.render((1, 0)), Err(GraphError::RenderFailure));
    }
}
