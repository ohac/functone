//! Liljencrants-Fant (LF) model glottal flow derivative mono source.
//!
//! Unlike [`crate::glottal_pulse`] (Rosenberg model), which synthesizes the
//! unipolar glottal volume velocity (flow) waveform itself, the LF model
//! synthesizes the bipolar **glottal flow derivative** `E(t) = U'(t)` with a
//! sharp negative excitation peak `-Ee` at glottal closure `t = te` and zero
//! net integral over each period.
//!
//! # `Rd` parameterization (Fant 1995)
//!
//! [`GlottalPulseLfRdSpec`] / [`glottal_pulse_lf_rd`] provides a single-parameter
//! voice-quality entry point using the global waveshape parameter `Rd` in
//! `[0.3, 2.7]` from G. Fant (1995), *"The LF-model revisited. Transformations
//! and frequency domain analysis"*, STL-QPSR 36(2-3), pp. 119-156:
//! - `Rd = 0.3`: pressed / tense phonation (sharp return, low open quotient).
//! - `Rd ≈ 1.0`: modal phonation.
//! - `Rd = 2.7`: breathy / lax phonation (slow return, high open quotient).
//!
//! `Rd` is mapped to intermediate R-parameters via Fant's statistical default
//! prediction equations:
//! - `Ra = (-1 + 4.8 * Rd) / 100`
//! - `Rk = (22.4 + 11.8 * Rd) / 100`
//! - `Rg = Rk * (0.5 + 1.2 * Rk) / (0.44 * Rd - 4 * Ra * (0.5 + 1.2 * Rk))`
//!
//! and then converted to [`GlottalPulseLfSpec`] phase ratios before delegating
//! synthesis to [`glottal_pulse_lf`]:
//! - `closure_phase = (1 + Rk) / (2 * Rg)`
//! - `peak_phase = closure_phase / (1 + Rk)`
//! - `return_phase = Ra`
//!
//! Because these equations are statistical default regressions, the effective
//! `Rd` measured back from the synthesized waveform may deviate slightly from
//! the requested `rd`. Spectrally, increasing `Rd` increases the low-frequency
//! harmonic tilt approximately following Fant's relation
//! `H1 - H2 ≈ -7.6 + 11.1 * Rd` (dB) on the glottal flow spectrum `U(f)` (and
//! `6.02 dB` lower on the flow derivative spectrum `E(f) = U'(f)` emitted by
//! this source, preserving the `+11.1 dB / Rd` slope).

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

/// Minimum supported Fant (1995) `Rd` parameter (pressed / tense phonation).
const LF_RD_MIN: f64 = 0.3;
/// Maximum supported Fant (1995) `Rd` parameter (breathy / lax phonation).
const LF_RD_MAX: f64 = 2.7;

/// Parameters for an `Rd`-parameterized Liljencrants-Fant (LF) glottal flow
/// derivative mono source.
///
/// Uses Fant's (1995) statistical default prediction equations to derive
/// `peak_phase`, `closure_phase`, and `return_phase` from a single voice-quality
/// parameter `rd` in `[0.3, 2.7]`:
/// - `0.3`: pressed / tense phonation
/// - `~1.0`: modal phonation
/// - `2.7`: breathy / lax phonation
///
/// The prediction formulas are statistical defaults, so the `Rd` measured back
/// from the resulting waveform may differ slightly from `rd`. Increasing `rd`
/// increases the first-to-second harmonic level difference approximately as
/// `H1 - H2 ≈ -7.6 + 11.1 * Rd` (dB) on the glottal flow spectrum (`6.02 dB`
/// lower on the flow derivative spectrum emitted here).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlottalPulseLfRdSpec {
    /// Fundamental pulse frequency in Hz (`T0 = 1 / frequency_hz`).
    /// Must be finite and in `(0, sample_rate / 2)`.
    pub frequency_hz: f64,
    /// Fant (1995) global waveshape parameter `Rd` in `[0.3, 2.7]`.
    pub rd: f64,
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
pub enum GlottalPulseLfRdError {
    InvalidFrequency,
    InvalidRd,
    InvalidPhase,
    SolverFailed,
    NonFinite,
    Allocation,
}

impl core::fmt::Display for GlottalPulseLfRdError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for GlottalPulseLfRdError {}

/// Intermediate Fant (1995) R-parameters derived from `Rd`.
#[derive(Clone, Copy, Debug, PartialEq)]
struct LfRParams {
    ra: f64,
    rk: f64,
    rg: f64,
}

/// Evaluates Fant (1995) default prediction equations for `(Ra, Rk, Rg)` from
/// `rd` in `[0.3, 2.7]`.
fn rd_to_r_params(rd: f64) -> Result<LfRParams, GlottalPulseLfRdError> {
    if !rd.is_finite() || !(LF_RD_MIN..=LF_RD_MAX).contains(&rd) {
        return Err(GlottalPulseLfRdError::InvalidRd);
    }
    let ra = (-1.0 + 4.8 * rd) / 100.0;
    let rk = (22.4 + 11.8 * rd) / 100.0;
    let factor = 0.5 + 1.2 * rk;
    let denom = 0.44 * rd - 4.0 * ra * factor;
    if !denom.is_finite() || denom <= 0.0 {
        return Err(GlottalPulseLfRdError::InvalidRd);
    }
    let rg = (rk * factor) / denom;
    if !ra.is_finite() || !rk.is_finite() || !rg.is_finite() || ra <= 0.0 || rk <= 0.0 || rg <= 0.0
    {
        return Err(GlottalPulseLfRdError::InvalidRd);
    }
    Ok(LfRParams { ra, rk, rg })
}

impl GlottalPulseLfRdSpec {
    /// Converts this `Rd`-parameterized specification into an explicit phase-ratio
    /// [`GlottalPulseLfSpec`] via Fant's (1995) default prediction equations.
    pub fn to_lf_spec(self) -> Result<GlottalPulseLfSpec, GlottalPulseLfRdError> {
        let r = rd_to_r_params(self.rd)?;
        let closure_phase = (1.0 + r.rk) / (2.0 * r.rg);
        let peak_phase = closure_phase / (1.0 + r.rk);
        let return_phase = r.ra;
        Ok(GlottalPulseLfSpec {
            frequency_hz: self.frequency_hz,
            peak_phase,
            closure_phase,
            return_phase,
            amplitude: self.amplitude,
            phase_cycles: self.phase_cycles,
            frames: self.frames,
            sample_rate: self.sample_rate,
        })
    }
}

fn map_lf_error(err: GlottalPulseLfError) -> GlottalPulseLfRdError {
    match err {
        GlottalPulseLfError::InvalidFrequency => GlottalPulseLfRdError::InvalidFrequency,
        GlottalPulseLfError::InvalidPeakPhase
        | GlottalPulseLfError::InvalidClosurePhase
        | GlottalPulseLfError::InvalidReturnPhase => GlottalPulseLfRdError::InvalidRd,
        GlottalPulseLfError::InvalidPhase => GlottalPulseLfRdError::InvalidPhase,
        GlottalPulseLfError::SolverFailed => GlottalPulseLfRdError::SolverFailed,
        GlottalPulseLfError::NonFinite => GlottalPulseLfRdError::NonFinite,
        GlottalPulseLfError::Allocation => GlottalPulseLfRdError::Allocation,
    }
}

/// Generates one mono Liljencrants-Fant (LF) glottal flow derivative buffer
/// parameterized by Fant's (1995) `Rd` waveshape parameter.
///
/// Converts `spec` into [`GlottalPulseLfSpec`] via [`GlottalPulseLfRdSpec::to_lf_spec`]
/// and delegates waveform synthesis directly to [`glottal_pulse_lf`]. Floating-point
/// parameter conversion and evaluation classify this operation as `Pure`.
pub fn glottal_pulse_lf_rd(
    spec: GlottalPulseLfRdSpec,
) -> Result<AudioBuffer, GlottalPulseLfRdError> {
    let lf_spec = spec.to_lf_spec()?;
    glottal_pulse_lf(lf_spec).map_err(map_lf_error)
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

    fn base_rd_spec() -> GlottalPulseLfRdSpec {
        GlottalPulseLfRdSpec {
            frequency_hz: 120.0,
            rd: 1.0,
            amplitude: Sample::ONE,
            phase_cycles: 0.0,
            frames: FrameCount::new(400),
            sample_rate: sample_rate(),
        }
    }

    #[test]
    fn rd_conversion_matches_fant_1995_values_at_0_3_1_0_and_2_7() {
        let base = base_rd_spec();

        // Rd = 1.0 (modal): Ra = 0.038, Rk = 0.342, Rg ≈ 1.032284, closure ≈ 0.650015, peak ≈ 0.484363.
        let r_modal = rd_to_r_params(1.0).unwrap();
        let lf_modal = GlottalPulseLfRdSpec { rd: 1.0, ..base }
            .to_lf_spec()
            .unwrap();
        assert!((r_modal.ra - 0.038).abs() < 1e-12);
        assert!((r_modal.rk - 0.342).abs() < 1e-12);
        assert!((r_modal.rg - 1.032_284_416_907).abs() < 1e-9);
        assert!((lf_modal.return_phase - 0.038).abs() < 1e-12);
        assert!((lf_modal.closure_phase - 0.650).abs() < 1e-3);
        assert!((lf_modal.peak_phase - 0.484).abs() < 1e-3);

        // Rd = 0.3 (pressed): Ra = 0.0044, Rk = 0.2594, Rg ≈ 1.787661, closure ≈ 0.352248, peak ≈ 0.279695.
        let r_pressed = rd_to_r_params(0.3).unwrap();
        let lf_pressed = GlottalPulseLfRdSpec { rd: 0.3, ..base }
            .to_lf_spec()
            .unwrap();
        assert!((r_pressed.ra - 0.0044).abs() < 1e-12);
        assert!((r_pressed.rk - 0.2594).abs() < 1e-12);
        assert!((r_pressed.rg - 1.787_660_555_247).abs() < 1e-9);
        assert!((lf_pressed.return_phase - 0.0044).abs() < 1e-12);
        assert!((lf_pressed.closure_phase - 0.352_248).abs() < 1e-5);
        assert!((lf_pressed.peak_phase - 0.279_695).abs() < 1e-5);

        // Rd = 2.7 (breathy): Ra = 0.1196, Rk = 0.5426, Rg ≈ 0.980062, closure ≈ 0.786991, peak ≈ 0.510172.
        let r_breathy = rd_to_r_params(2.7).unwrap();
        let lf_breathy = GlottalPulseLfRdSpec { rd: 2.7, ..base }
            .to_lf_spec()
            .unwrap();
        assert!((r_breathy.ra - 0.1196).abs() < 1e-12);
        assert!((r_breathy.rk - 0.5426).abs() < 1e-12);
        assert!((r_breathy.rg - 0.980_062_142_758).abs() < 1e-9);
        assert!((lf_breathy.return_phase - 0.1196).abs() < 1e-12);
        assert!((lf_breathy.closure_phase - 0.786_991).abs() < 1e-5);
        assert!((lf_breathy.peak_phase - 0.510_172).abs() < 1e-5);
    }

    #[test]
    fn rd_output_matches_direct_glottal_pulse_lf_with_converted_phase_parameters() {
        let base = base_rd_spec();
        for rd in [0.3, 0.7, 1.0, 1.7, 2.7] {
            let rd_spec = GlottalPulseLfRdSpec {
                rd,
                frames: FrameCount::new(1_200),
                phase_cycles: 0.125,
                ..base
            };
            let direct_spec = rd_spec.to_lf_spec().unwrap();
            let from_rd = glottal_pulse_lf_rd(rd_spec).unwrap();
            let from_direct = glottal_pulse_lf(direct_spec).unwrap();
            assert_eq!(from_rd, from_direct);
        }
    }

    #[test]
    fn higher_rd_increases_h1_minus_h2_monotonically() {
        use crate::analysis::{AnalysisWindow, spectrum};
        use functone_core::PositionedAudio;

        let rate = sample_rate();
        let fft_size = 16_384_usize;
        // Exact bin fundamental: 40 cycles in 16,384 frames => 117.1875 Hz (zero leakage under rectangular window).
        let h1_bin = 40_usize;
        let h2_bin = 2 * h1_bin;
        let f0_hz = h1_bin as f64 * rate.get() as f64 / fft_size as f64;

        let rds = [0.3, 0.7, 1.0, 1.7, 2.7];
        let mut h1_minus_h2_db = Vec::with_capacity(rds.len());
        for rd in rds {
            let buf = glottal_pulse_lf_rd(GlottalPulseLfRdSpec {
                frequency_hz: f0_hz,
                rd,
                amplitude: Sample::ONE,
                phase_cycles: 0.0,
                frames: FrameCount::new(fft_size as u64),
                sample_rate: rate,
            })
            .unwrap();
            let audio = PositionedAudio::new(FramePosition::new(0), buf).unwrap();
            let spec_data =
                spectrum(&audio, rate, 0, None, fft_size, AnalysisWindow::Rectangular).unwrap();
            let h1 = spec_data.magnitudes[h1_bin];
            let h2 = spec_data.magnitudes[h2_bin];
            assert!(h1 > 0.0 && h2 > 0.0);
            h1_minus_h2_db.push(20.0 * (h1 / h2).log10());
        }

        for pair in h1_minus_h2_db.windows(2) {
            assert!(
                pair[1] > pair[0] + 2.0,
                "expected H1-H2 (dB) to increase strictly with Rd: {h1_minus_h2_db:?}"
            );
        }
        // Across Rd = 0.3..2.7 (delta = 2.4), Fant's slope ~11.1 dB/Rd predicts > 15 dB increase.
        let total_rise = h1_minus_h2_db.last().unwrap() - h1_minus_h2_db.first().unwrap();
        assert!(
            total_rise > 15.0,
            "expected large H1-H2 rise from Rd=0.3 to Rd=2.7, got {total_rise} dB ({h1_minus_h2_db:?})"
        );
    }

    #[test]
    fn rd_single_period_integral_is_near_zero_across_valid_range() {
        // 120 Hz at 48 kHz => exact 400-frame period.
        for rd in [0.3, 0.5, 0.8, 1.0, 1.4, 2.0, 2.7] {
            let buf = glottal_pulse_lf_rd(GlottalPulseLfRdSpec {
                rd,
                ..base_rd_spec()
            })
            .unwrap();
            let ch = buf.channel(0).unwrap();
            let mean: f64 = ch.iter().map(|s| s.to_f64()).sum::<f64>() / ch.len() as f64;
            assert!(
                mean.abs() < 2e-3,
                "expected near-zero period mean for Rd={rd}, got {mean}"
            );
        }
    }

    #[test]
    fn rd_zero_frames_and_invalid_parameters_are_validated() {
        let base = base_rd_spec();
        let mut empty_spec = base;
        empty_spec.frames = FrameCount::new(0);
        let empty = glottal_pulse_lf_rd(empty_spec).unwrap();
        assert_eq!(empty.channel_count(), 1);
        assert_eq!(empty.frame_count(), 0);

        empty_spec.rd = 0.2;
        assert_eq!(
            glottal_pulse_lf_rd(empty_spec),
            Err(GlottalPulseLfRdError::InvalidRd)
        );

        for bad_rd in [
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            -1.0,
            0.0,
            0.2999,
            2.7001,
            3.5,
        ] {
            let mut spec = base;
            spec.rd = bad_rd;
            assert_eq!(
                glottal_pulse_lf_rd(spec),
                Err(GlottalPulseLfRdError::InvalidRd)
            );
            assert_eq!(spec.to_lf_spec(), Err(GlottalPulseLfRdError::InvalidRd));
        }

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
                glottal_pulse_lf_rd(spec),
                Err(GlottalPulseLfRdError::InvalidFrequency)
            );
        }

        for bad_phase in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let mut spec = base;
            spec.phase_cycles = bad_phase;
            assert_eq!(
                glottal_pulse_lf_rd(spec),
                Err(GlottalPulseLfRdError::InvalidPhase)
            );
        }
    }

    #[test]
    fn rd_graph_node_renders_is_pure_and_caches_by_all_parameters() {
        let spec = base_rd_spec();
        let mut graph = AudioGraph::default();
        assert_eq!(
            graph.add_node(1, AudioOp::GlottalPulseLfRd(spec), 1, 1),
            Err(GraphError::InvalidPort)
        );
        graph
            .add_node(1, AudioOp::GlottalPulseLfRd(spec), 0, 1)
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
        assert_eq!(uncached.buffer(), &glottal_pulse_lf_rd(spec).unwrap());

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
            GlottalPulseLfRdSpec {
                frequency_hz: 150.0,
                ..spec
            },
            GlottalPulseLfRdSpec { rd: 1.5, ..spec },
            GlottalPulseLfRdSpec {
                amplitude: Sample::from_f64(0.5).unwrap(),
                ..spec
            },
            GlottalPulseLfRdSpec {
                phase_cycles: 0.25,
                ..spec
            },
            GlottalPulseLfRdSpec {
                frames: FrameCount::new(401),
                ..spec
            },
            GlottalPulseLfRdSpec {
                sample_rate: SampleRate::new(44_100).unwrap(),
                ..spec
            },
        ];
        for variant in variants {
            let mut g = AudioGraph::default();
            g.add_node(1, AudioOp::GlottalPulseLfRd(variant), 0, 1)
                .unwrap();
            let before = cache.stats().renders;
            let rendered = g
                .render_cached((1, 0), variant.sample_rate, "native-v1", &mut cache)
                .unwrap();
            assert_eq!(cache.stats().renders, before + 1);
            assert_ne!(*rendered, *cached);
        }

        let mut bad = spec;
        bad.rd = 3.0;
        let mut bad_graph = AudioGraph::default();
        bad_graph
            .add_node(1, AudioOp::GlottalPulseLfRd(bad), 0, 1)
            .unwrap();
        assert_eq!(bad_graph.render((1, 0)), Err(GraphError::RenderFailure));
    }
}
