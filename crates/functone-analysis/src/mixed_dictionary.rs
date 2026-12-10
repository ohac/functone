//! Mixed-dictionary Matching Pursuit supporting `DampedSine`, `GaborAtom`,
//! `ImpulseAtom`, and `Chirplet` atom families with per-family local
//! continuous refinement and generalized OMP amplitude/phase refit + pruning.

use crate::atom::{Atom, PlacedAtom, render_atoms};
use crate::matching_pursuit::{
    AnalysisError, DampedSineCandidate, DampedSineGridSpec, DampedSineRefiner, GOLDEN_INV,
    GridSpacing, LocalDampedSineRefiner, MatchingPursuitResult, build_axis_values, dot_basis,
    search_damped_sine_grid, solve_linear_system, solve_sin_cos_projection,
};
use functone_core::{AudioBuffer, FrameCount, Sample, SampleRate};
use functone_dsp::{ChirpletSpec, DampedSineSpec, GaborAtomSpec, ImpulseAtomSpec};

/// Coarse search grid specification for `GaborAtom` candidates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GaborGridSpec {
    /// Lowest candidate frequency in Hz (`0.0 <= min <= max < sample_rate / 2`).
    pub frequency_min_hz: f64,
    /// Highest candidate frequency in Hz (`min <= max < sample_rate / 2`).
    pub frequency_max_hz: f64,
    /// Number of candidate frequencies (`>= 1`).
    pub frequency_steps: usize,
    /// Spacing of candidate frequencies.
    pub frequency_spacing: GridSpacing,
    /// Smallest candidate Gaussian standard deviation in seconds (`> 0.0`).
    pub sigma_min_seconds: f64,
    /// Largest candidate Gaussian standard deviation in seconds (`>= min`).
    pub sigma_max_seconds: f64,
    /// Number of candidate `sigma` values (`>= 1`).
    pub sigma_steps: usize,
    /// Spacing of candidate `sigma` values.
    pub sigma_spacing: GridSpacing,
    /// Hop size in frames between candidate Gaussian center positions (`>= 1`).
    pub center_frame_hop: u64,
    /// Support half-width in multiples of `sigma` (`> 0.0`, e.g. `4.0` or `5.0`).
    pub support_sigmas: f64,
}

/// Coarse search grid specification for `ImpulseAtom` candidates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ImpulseGridSpec {
    /// Smallest candidate Gaussian pulse width in seconds (`> 0.0`).
    pub sigma_min_seconds: f64,
    /// Largest candidate Gaussian pulse width in seconds (`>= min`).
    pub sigma_max_seconds: f64,
    /// Number of candidate `sigma` values (`>= 1`).
    pub sigma_steps: usize,
    /// Spacing of candidate `sigma` values.
    pub sigma_spacing: GridSpacing,
    /// Hop size in frames between candidate pulse center positions (`>= 1`).
    pub center_frame_hop: u64,
    /// Support half-width in multiples of `sigma` (`> 0.0`, e.g. `5.0`).
    pub support_sigmas: f64,
}

/// Coarse search grid specification for linear-sweep `Chirplet` candidates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChirpletGridSpec {
    /// Lowest candidate start frequency in Hz (`> 0.0` when ratio grid is used; `< nyquist`).
    pub start_frequency_min_hz: f64,
    /// Highest candidate start frequency in Hz (`>= min`, `< nyquist`).
    pub start_frequency_max_hz: f64,
    /// Number of candidate start frequencies (`>= 1`).
    pub start_frequency_steps: usize,
    /// Spacing of candidate start frequencies.
    pub start_frequency_spacing: GridSpacing,
    /// Minimum `end_frequency_hz / start_frequency_hz` ratio (`> 0.0`), spaced logarithmically.
    pub freq_ratio_min: f64,
    /// Maximum `end_frequency_hz / start_frequency_hz` ratio (`>= min`), spaced logarithmically.
    pub freq_ratio_max: f64,
    /// Number of candidate frequency ratios (`>= 1`, logarithmically spaced).
    pub freq_ratio_steps: usize,
    /// Lowest candidate exponential damping rate in `s^-1` (`>= 0.0`).
    pub damping_min_per_second: f64,
    /// Highest candidate exponential damping rate in `s^-1` (`>= min`).
    pub damping_max_per_second: f64,
    /// Number of candidate damping rates (`>= 1`).
    pub damping_steps: usize,
    /// Spacing of candidate damping rates.
    pub damping_spacing: GridSpacing,
    /// Hop size in frames between candidate `start_frame` positions (`>= 1`).
    pub start_frame_hop: u64,
    /// Nominal duration of each candidate chirplet in frames (`>= 1`).
    pub atom_frames: FrameCount,
}

/// Selects which atom families participate in mixed-dictionary Matching Pursuit.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MixedDictionarySpec {
    pub damped_sine: Option<DampedSineGridSpec>,
    pub gabor: Option<GaborGridSpec>,
    pub impulse: Option<ImpulseGridSpec>,
    pub chirplet: Option<ChirpletGridSpec>,
}

/// Configuration for mixed-dictionary Matching Pursuit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MixedMatchingPursuitConfig {
    /// Maximum number of atoms to extract (`0` extracts no atoms).
    pub max_atoms: usize,
    /// Stopping threshold on `residual_energy / input_energy`, in `[0.0, 1.0]`.
    pub residual_energy_ratio_threshold: f64,
    /// Enabled atom families and their search grids (at least one must be `Some`).
    pub dictionary: MixedDictionarySpec,
    /// When `true`, performs generalized OMP least-squares refit of amplitudes
    /// (and phases for oscillatory families) across all selected atoms after
    /// each insertion, pruning atoms with `|amplitude| <= prune_amplitude_threshold`.
    pub refit_amplitudes: bool,
    /// Linear amplitude pruning threshold (`>= 0.0`) used when `refit_amplitudes` is `true`.
    pub prune_amplitude_threshold: f64,
}

/// Projected `GaborAtom` candidate.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GaborCandidate {
    /// Global start frame where the localized window begins.
    pub start_frame: u64,
    /// Window length in frames.
    pub frames: FrameCount,
    /// Global Gaussian center time in seconds (`start_frame / sample_rate + local_center`).
    pub global_center_seconds: f64,
    /// Local center time relative to `start_frame`, in seconds (`>= 0.0`).
    pub local_center_seconds: f64,
    /// Gaussian standard deviation in seconds (`> 0.0`).
    pub sigma_seconds: f64,
    /// Support half-width in multiples of `sigma`.
    pub support_sigmas: f64,
    /// Carrier frequency in Hz.
    pub frequency_hz: f64,
    /// Least-squares optimal linear amplitude (`>= 0.0`).
    pub amplitude: f64,
    /// Least-squares optimal initial phase at `start_frame`, in `[0.0, 1.0)`.
    pub phase_cycles: f64,
    /// Exact squared-norm energy reduction (`>= 0.0`).
    pub energy_reduction: f64,
}

/// Projected `ImpulseAtom` candidate (phase-free, signed amplitude).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ImpulseCandidate {
    /// Global start frame where the localized Gaussian window begins.
    pub start_frame: u64,
    /// Window length in frames.
    pub frames: FrameCount,
    /// Global Gaussian center time in seconds.
    pub global_center_seconds: f64,
    /// Local center time relative to `start_frame`, in seconds (`>= 0.0`).
    pub local_center_seconds: f64,
    /// Gaussian pulse width `sigma` in seconds (`> 0.0`).
    pub sigma_seconds: f64,
    /// Support half-width in multiples of `sigma`.
    pub support_sigmas: f64,
    /// Least-squares optimal signed linear amplitude.
    pub amplitude: f64,
    /// Exact squared-norm energy reduction (`>= 0.0`).
    pub energy_reduction: f64,
}

/// Projected `Chirplet` candidate.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChirpletCandidate {
    /// Frame offset where the chirplet starts.
    pub start_frame: u64,
    /// Rendered frame count of the chirplet.
    pub frames: FrameCount,
    /// Start frequency in Hz.
    pub start_frequency_hz: f64,
    /// End frequency in Hz at `t = frames / sample_rate`.
    pub end_frequency_hz: f64,
    /// Exponential damping rate in `s^-1`.
    pub damping_rate_per_second: f64,
    /// Least-squares optimal linear amplitude (`>= 0.0`).
    pub amplitude: f64,
    /// Least-squares optimal initial phase in cycles, normalized to `[0.0, 1.0)`.
    pub phase_cycles: f64,
    /// Exact squared-norm energy reduction (`>= 0.0`).
    pub energy_reduction: f64,
}

/// Winning candidate from any enabled atom family.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub enum MixedCandidate {
    DampedSine(DampedSineCandidate),
    Gabor(GaborCandidate),
    Impulse(ImpulseCandidate),
    Chirplet(ChirpletCandidate),
}

impl MixedCandidate {
    pub const fn energy_reduction(&self) -> f64 {
        match self {
            Self::DampedSine(c) => c.energy_reduction,
            Self::Gabor(c) => c.energy_reduction,
            Self::Impulse(c) => c.energy_reduction,
            Self::Chirplet(c) => c.energy_reduction,
        }
    }

    pub const fn start_frame(&self) -> u64 {
        match self {
            Self::DampedSine(c) => c.start_frame,
            Self::Gabor(c) => c.start_frame,
            Self::Impulse(c) => c.start_frame,
            Self::Chirplet(c) => c.start_frame,
        }
    }

    pub fn to_placed_atom(self, sample_rate: SampleRate) -> Result<PlacedAtom, AnalysisError> {
        match self {
            Self::DampedSine(c) => Ok(PlacedAtom {
                start_frame: c.start_frame,
                atom: Atom::DampedSine(c.to_spec(sample_rate)?),
            }),
            Self::Gabor(c) => {
                let amplitude = Sample::from_f64(c.amplitude).ok_or(AnalysisError::NonFinite)?;
                Ok(PlacedAtom {
                    start_frame: c.start_frame,
                    atom: Atom::GaborAtom(GaborAtomSpec {
                        frequency_hz: c.frequency_hz,
                        center_seconds: c.local_center_seconds,
                        sigma_seconds: c.sigma_seconds,
                        amplitude,
                        phase_cycles: c.phase_cycles,
                        frames: c.frames,
                        sample_rate,
                    }),
                })
            }
            Self::Impulse(c) => {
                let amplitude = Sample::from_f64(c.amplitude).ok_or(AnalysisError::NonFinite)?;
                Ok(PlacedAtom {
                    start_frame: c.start_frame,
                    atom: Atom::ImpulseAtom(ImpulseAtomSpec {
                        center_seconds: c.local_center_seconds,
                        sigma_seconds: c.sigma_seconds,
                        amplitude,
                        frames: c.frames,
                        sample_rate,
                    }),
                })
            }
            Self::Chirplet(c) => {
                let amplitude = Sample::from_f64(c.amplitude).ok_or(AnalysisError::NonFinite)?;
                Ok(PlacedAtom {
                    start_frame: c.start_frame,
                    atom: Atom::Chirplet(ChirpletSpec {
                        start_frequency_hz: c.start_frequency_hz,
                        end_frequency_hz: c.end_frequency_hz,
                        damping_rate_per_second: c.damping_rate_per_second,
                        amplitude,
                        phase_cycles: c.phase_cycles,
                        frames: c.frames,
                        sample_rate,
                    }),
                })
            }
        }
    }
}

/// Optional local-refinement hook for mixed-dictionary candidates.
pub trait MixedAtomRefiner {
    fn refine(
        &self,
        residual: &[f64],
        sample_rate: SampleRate,
        candidate: MixedCandidate,
    ) -> MixedCandidate;
}

/// Pass-through mixed refiner that keeps grid-search candidates unchanged.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoopMixedRefiner;

impl MixedAtomRefiner for NoopMixedRefiner {
    fn refine(
        &self,
        _residual: &[f64],
        _sample_rate: SampleRate,
        candidate: MixedCandidate,
    ) -> MixedCandidate {
        candidate
    }
}

/// Computes localized window bounds `(start_frame, len, local_center_seconds)`
/// for a Gaussian atom centered at `global_center_seconds`.
fn gaussian_window_bounds(
    total_frames: usize,
    rate: f64,
    global_center_seconds: f64,
    sigma_seconds: f64,
    support_sigmas: f64,
) -> Option<(usize, usize, f64)> {
    if total_frames == 0
        || !global_center_seconds.is_finite()
        || global_center_seconds < 0.0
        || !sigma_seconds.is_finite()
        || sigma_seconds <= 0.0
        || !support_sigmas.is_finite()
        || support_sigmas <= 0.0
    {
        return None;
    }
    let half_s = support_sigmas * sigma_seconds;
    let start_s = (global_center_seconds - half_s).max(0.0);
    let start = (start_s * rate).floor() as usize;
    if start >= total_frames {
        return None;
    }
    let end = (((global_center_seconds + half_s) * rate).ceil() as usize + 1).min(total_frames);
    if end <= start {
        return None;
    }
    let local_center = (global_center_seconds - start as f64 / rate).max(0.0);
    Some((start, end - start, local_center))
}

/// Projects a single `GaborAtom` candidate onto `residual` via exact 2×2
/// least-squares `(amplitude, phase_cycles)` normal equations.
pub fn project_gabor_atom(
    residual: &[f64],
    sample_rate: SampleRate,
    global_center_seconds: f64,
    sigma_seconds: f64,
    support_sigmas: f64,
    frequency_hz: f64,
) -> Option<GaborCandidate> {
    let rate = sample_rate.get() as f64;
    if !frequency_hz.is_finite() || frequency_hz < 0.0 || frequency_hz >= rate / 2.0 {
        return None;
    }
    let (start, len, local_center) = gaussian_window_bounds(
        residual.len(),
        rate,
        global_center_seconds,
        sigma_seconds,
        support_sigmas,
    )?;

    let omega = core::f64::consts::TAU * (frequency_hz / rate);
    let (step_sin, step_cos) = omega.sin_cos();
    let inv_sigma = 1.0 / sigma_seconds;

    let mut ps = 0.0_f64;
    let mut pc = 0.0_f64;
    let mut g_ss = 0.0_f64;
    let mut g_cc = 0.0_f64;
    let mut g_sc = 0.0_f64;
    let mut cos_v = 1.0_f64;
    let mut sin_v = 0.0_f64;

    for (m, &r) in residual[start..start + len].iter().enumerate() {
        let t = m as f64 / rate;
        if m != 0 && (m & 1023) == 0 {
            let angle = core::f64::consts::TAU * (frequency_hz * t).rem_euclid(1.0);
            let (sv, cv) = angle.sin_cos();
            sin_v = sv;
            cos_v = cv;
        }
        let z = (t - local_center) * inv_sigma;
        let g = (-0.5 * z * z).exp();
        let s = g * sin_v;
        let c = g * cos_v;
        ps += r * s;
        pc += r * c;
        g_ss += s * s;
        g_cc += c * c;
        g_sc += s * c;

        let next_cos = cos_v * step_cos - sin_v * step_sin;
        let next_sin = cos_v * step_sin + sin_v * step_cos;
        cos_v = next_cos;
        sin_v = next_sin;
    }

    let (amplitude, phase_cycles, energy_reduction) =
        solve_sin_cos_projection(ps, pc, g_ss, g_cc, g_sc)?;

    Some(GaborCandidate {
        start_frame: start as u64,
        frames: FrameCount::new(len as u64),
        global_center_seconds,
        local_center_seconds: local_center,
        sigma_seconds,
        support_sigmas,
        frequency_hz,
        amplitude,
        phase_cycles,
        energy_reduction,
    })
}

/// Projects a single phase-free `ImpulseAtom` candidate onto `residual`,
/// returning a signed least-squares amplitude and positive energy reduction.
pub fn project_impulse_atom(
    residual: &[f64],
    sample_rate: SampleRate,
    global_center_seconds: f64,
    sigma_seconds: f64,
    support_sigmas: f64,
) -> Option<ImpulseCandidate> {
    let rate = sample_rate.get() as f64;
    let (start, len, local_center) = gaussian_window_bounds(
        residual.len(),
        rate,
        global_center_seconds,
        sigma_seconds,
        support_sigmas,
    )?;

    let inv_sigma = 1.0 / sigma_seconds;
    let mut dot = 0.0_f64;
    let mut norm2 = 0.0_f64;
    for (m, &r) in residual[start..start + len].iter().enumerate() {
        let t = m as f64 / rate;
        let z = (t - local_center) * inv_sigma;
        let g = (-0.5 * z * z).exp();
        dot += r * g;
        norm2 += g * g;
    }
    if !norm2.is_finite() || norm2 <= 1e-24 {
        return None;
    }
    let amplitude = dot / norm2;
    let energy_reduction = amplitude * dot;
    if !amplitude.is_finite()
        || amplitude == 0.0
        || !energy_reduction.is_finite()
        || energy_reduction <= 0.0
    {
        return None;
    }

    Some(ImpulseCandidate {
        start_frame: start as u64,
        frames: FrameCount::new(len as u64),
        global_center_seconds,
        local_center_seconds: local_center,
        sigma_seconds,
        support_sigmas,
        amplitude,
        energy_reduction,
    })
}

/// Projects a single linear-sweep `Chirplet` candidate onto `residual` using a
/// fast second-order complex phasor recurrence (with exact periodic resync).
pub fn project_chirplet(
    residual: &[f64],
    sample_rate: SampleRate,
    start_frame: u64,
    frames: FrameCount,
    start_frequency_hz: f64,
    end_frequency_hz: f64,
    damping_rate_per_second: f64,
) -> Option<ChirpletCandidate> {
    let rate = sample_rate.get() as f64;
    let nyquist = rate / 2.0;
    if !start_frequency_hz.is_finite()
        || start_frequency_hz < 0.0
        || start_frequency_hz >= nyquist
        || !end_frequency_hz.is_finite()
        || end_frequency_hz < 0.0
        || end_frequency_hz >= nyquist
        || !damping_rate_per_second.is_finite()
        || damping_rate_per_second < 0.0
    {
        return None;
    }
    let start = usize::try_from(start_frame).ok()?;
    let req_len = usize::try_from(frames.get()).ok()?;
    if start >= residual.len() || req_len == 0 {
        return None;
    }
    let len = req_len.min(residual.len() - start);
    let total_f = len as f64;
    let freq_delta = end_frequency_hz - start_frequency_hz;

    // Quadratic phase: theta(m) = omega_0 * m + 0.5 * gamma * m^2.
    // Step: delta_theta(m) = omega_0 + gamma * (m + 0.5).
    let decay_step = (-damping_rate_per_second / rate).exp();
    let omega_0 = core::f64::consts::TAU * (start_frequency_hz / rate);
    let gamma = core::f64::consts::TAU * (freq_delta / (total_f * rate));
    let (q_sin, q_cos) = gamma.sin_cos();

    let (d0_sin, d0_cos) = (omega_0 + 0.5 * gamma).sin_cos();
    let mut dr = decay_step * d0_cos;
    let mut di = decay_step * d0_sin;

    let mut c = 1.0_f64;
    let mut s = 0.0_f64;
    let mut ps = 0.0_f64;
    let mut pc = 0.0_f64;
    let mut g_ss = 0.0_f64;
    let mut g_cc = 0.0_f64;
    let mut g_sc = 0.0_f64;

    for (m, &r) in residual[start..start + len].iter().enumerate() {
        if m != 0 && (m & 1023) == 0 {
            let mf = m as f64;
            let t = mf / rate;
            let decay = (-damping_rate_per_second * t).exp();
            if decay < 1e-12 {
                break;
            }
            let cycles =
                (start_frequency_hz * t + 0.5 * freq_delta * t * (mf / total_f)).rem_euclid(1.0);
            let (sv, cv) = (core::f64::consts::TAU * cycles).sin_cos();
            c = decay * cv;
            s = decay * sv;

            let step_angle = (omega_0 + gamma * (mf + 0.5)).rem_euclid(core::f64::consts::TAU);
            let (ds, dc) = step_angle.sin_cos();
            dr = decay_step * dc;
            di = decay_step * ds;
        }
        ps += r * s;
        pc += r * c;
        g_ss += s * s;
        g_cc += c * c;
        g_sc += s * c;

        let next_c = c * dr - s * di;
        let next_s = c * di + s * dr;
        c = next_c;
        s = next_s;

        let next_dr = dr * q_cos - di * q_sin;
        let next_di = dr * q_sin + di * q_cos;
        dr = next_dr;
        di = next_di;
    }

    let (amplitude, phase_cycles, energy_reduction) =
        solve_sin_cos_projection(ps, pc, g_ss, g_cc, g_sc)?;

    Some(ChirpletCandidate {
        start_frame,
        frames: FrameCount::new(len as u64),
        start_frequency_hz,
        end_frequency_hz,
        damping_rate_per_second,
        amplitude,
        phase_cycles,
        energy_reduction,
    })
}

/// Fast inner product of `windowed[0..L]` with `(sin(omega*m), cos(omega*m))`
/// using backward Goertzel for `omega >= 0.05` and direct complex recurrence near DC.
fn sinusoid_dot_windowed(windowed: &[f64], omega: f64) -> (f64, f64) {
    let (sin_w, cos_w) = omega.sin_cos();
    if (0.05..=core::f64::consts::PI - 0.05).contains(&omega) {
        let coeff = 2.0 * cos_w;
        let mut s1 = 0.0_f64;
        let mut s2 = 0.0_f64;
        for &x in windowed.iter().rev() {
            let s0 = x + coeff * s1 - s2;
            s2 = s1;
            s1 = s0;
        }
        let pc = s1 - cos_w * s2;
        let ps = sin_w * s2;
        (ps, pc)
    } else {
        let mut ps = 0.0_f64;
        let mut pc = 0.0_f64;
        let mut c = 1.0_f64;
        let mut s = 0.0_f64;
        for &x in windowed {
            ps += x * s;
            pc += x * c;
            let nc = c * cos_w - s * sin_w;
            let ns = c * sin_w + s * cos_w;
            c = nc;
            s = ns;
        }
        (ps, pc)
    }
}

/// Exact Gram matrix `(G_ss, G_cc, G_sc)` for a Gaussian window `g_slice`
/// modulated at angular frequency `omega`.
fn gram_windowed_sinusoid(g_slice: &[f64], omega: f64) -> (f64, f64, f64) {
    let (sin_w, cos_w) = omega.sin_cos();
    let mut c = 1.0_f64;
    let mut s = 0.0_f64;
    let mut g_ss = 0.0_f64;
    let mut g_cc = 0.0_f64;
    let mut g_sc = 0.0_f64;
    for &g in g_slice {
        let gs = g * s;
        let gc = g * c;
        g_ss += gs * gs;
        g_cc += gc * gc;
        g_sc += gs * gc;
        let nc = c * cos_w - s * sin_w;
        let ns = c * sin_w + s * cos_w;
        c = nc;
        s = ns;
    }
    (g_ss, g_cc, g_sc)
}

fn search_gabor_grid(
    residual: &[f64],
    rate: f64,
    frequencies: &[f64],
    sigmas: &[f64],
    hop: usize,
    support_sigmas: f64,
) -> Option<GaborCandidate> {
    let total_frames = residual.len();
    let mut best: Option<GaborCandidate> = None;
    let mut windowed = Vec::new();

    for &sigma in sigmas {
        let half = (support_sigmas * sigma * rate).ceil().max(1.0) as usize;
        let full_len = 2 * half + 1;
        let inv_sigma = 1.0 / sigma;
        let mut kernel = Vec::with_capacity(full_len);
        for m in 0..full_len {
            let z = (m as f64 - half as f64) / rate * inv_sigma;
            kernel.push((-0.5 * z * z).exp());
        }

        // Precompute Gram matrices for full unclipped interior windows.
        let mut interior_grams = Vec::with_capacity(frequencies.len());
        let mut omegas = Vec::with_capacity(frequencies.len());
        for &freq in frequencies {
            let omega = core::f64::consts::TAU * (freq / rate);
            omegas.push(omega);
            interior_grams.push(gram_windowed_sinusoid(&kernel, omega));
        }

        let mut center = 0_usize;
        while center < total_frames {
            let start = center.saturating_sub(half);
            let end = center.saturating_add(half + 1).min(total_frames);
            let len = end - start;
            let k_offset = half - (center - start);
            let g_slice = &kernel[k_offset..k_offset + len];
            let is_interior = k_offset == 0 && len == full_len;

            windowed.clear();
            windowed.reserve(len);
            for (&r, &g) in residual[start..end].iter().zip(g_slice) {
                windowed.push(r * g);
            }

            let global_center_s = center as f64 / rate;
            let local_center_s = (center - start) as f64 / rate;

            for (f_idx, &freq) in frequencies.iter().enumerate() {
                let omega = omegas[f_idx];
                let (ps, pc) = sinusoid_dot_windowed(&windowed, omega);
                let (g_ss, g_cc, g_sc) = if is_interior {
                    interior_grams[f_idx]
                } else {
                    gram_windowed_sinusoid(g_slice, omega)
                };
                if let Some((amplitude, phase_cycles, energy_reduction)) =
                    solve_sin_cos_projection(ps, pc, g_ss, g_cc, g_sc)
                {
                    if best.is_none_or(|b| energy_reduction > b.energy_reduction) {
                        best = Some(GaborCandidate {
                            start_frame: start as u64,
                            frames: FrameCount::new(len as u64),
                            global_center_seconds: global_center_s,
                            local_center_seconds: local_center_s,
                            sigma_seconds: sigma,
                            support_sigmas,
                            frequency_hz: freq,
                            amplitude,
                            phase_cycles,
                            energy_reduction,
                        });
                    }
                }
            }

            match center.checked_add(hop) {
                Some(next) => center = next,
                None => break,
            }
        }
    }

    best
}

fn search_impulse_grid(
    residual: &[f64],
    rate: f64,
    sigmas: &[f64],
    hop: usize,
    support_sigmas: f64,
) -> Option<ImpulseCandidate> {
    let total_frames = residual.len();
    let mut best: Option<ImpulseCandidate> = None;

    for &sigma in sigmas {
        let half = (support_sigmas * sigma * rate).ceil().max(1.0) as usize;
        let full_len = 2 * half + 1;
        let inv_sigma = 1.0 / sigma;
        let mut kernel = Vec::with_capacity(full_len);
        let mut cum_g2 = Vec::with_capacity(full_len + 1);
        let mut acc_g2 = 0.0_f64;
        cum_g2.push(0.0);
        for m in 0..full_len {
            let z = (m as f64 - half as f64) / rate * inv_sigma;
            let g = (-0.5 * z * z).exp();
            kernel.push(g);
            acc_g2 += g * g;
            cum_g2.push(acc_g2);
        }

        let mut center = 0_usize;
        while center < total_frames {
            let start = center.saturating_sub(half);
            let end = center.saturating_add(half + 1).min(total_frames);
            let len = end - start;
            let k_offset = half - (center - start);
            let g_slice = &kernel[k_offset..k_offset + len];
            let norm2 = cum_g2[k_offset + len] - cum_g2[k_offset];

            if norm2 > 1e-24 {
                let mut dot = 0.0_f64;
                for (&r, &g) in residual[start..end].iter().zip(g_slice) {
                    dot += r * g;
                }
                let amplitude = dot / norm2;
                let energy_reduction = amplitude * dot;
                if amplitude.is_finite()
                    && amplitude != 0.0
                    && energy_reduction.is_finite()
                    && energy_reduction > 0.0
                    && best.is_none_or(|b| energy_reduction > b.energy_reduction)
                {
                    best = Some(ImpulseCandidate {
                        start_frame: start as u64,
                        frames: FrameCount::new(len as u64),
                        global_center_seconds: center as f64 / rate,
                        local_center_seconds: (center - start) as f64 / rate,
                        sigma_seconds: sigma,
                        support_sigmas,
                        amplitude,
                        energy_reduction,
                    });
                }
            }

            match center.checked_add(hop) {
                Some(next) => center = next,
                None => break,
            }
        }
    }

    best
}

#[allow(clippy::too_many_arguments)]
fn search_chirplet_grid(
    residual: &[f64],
    sample_rate: SampleRate,
    start_frequencies: &[f64],
    ratios: &[f64],
    dampings: &[f64],
    hop: usize,
    max_atom_len: usize,
) -> Option<ChirpletCandidate> {
    let total_frames = residual.len();
    let nyquist = sample_rate.get() as f64 / 2.0;
    let mut best: Option<ChirpletCandidate> = None;

    let mut start = 0_usize;
    while start < total_frames {
        let len = max_atom_len.min(total_frames - start);
        let frames = FrameCount::new(len as u64);
        for &f0 in start_frequencies {
            for &ratio in ratios {
                let f1 = f0 * ratio;
                if !f1.is_finite() || f1 >= nyquist {
                    continue;
                }
                for &damping in dampings {
                    if let Some(cand) = project_chirplet(
                        residual,
                        sample_rate,
                        start as u64,
                        frames,
                        f0,
                        f1,
                        damping,
                    ) {
                        if best.is_none_or(|b| cand.energy_reduction > b.energy_reduction) {
                            best = Some(cand);
                        }
                    }
                }
            }
        }
        match start.checked_add(hop) {
            Some(next) => start = next,
            None => break,
        }
    }

    best
}

/// 1D golden-section maximization on `[a, b]` with optional initial coarse probe.
fn golden_maximize<T: Copy, F: Fn(f64) -> Option<T>, E: Fn(&T) -> f64>(
    mut a: f64,
    mut b: f64,
    tol: f64,
    coarse_probes: usize,
    initial_best: T,
    eval: F,
    score: E,
) -> T {
    if !(a.is_finite() && b.is_finite() && b > a && tol > 0.0) {
        return initial_best;
    }
    let mut best = initial_best;
    if coarse_probes >= 3 {
        let step = (b - a) / (coarse_probes - 1) as f64;
        let mut best_idx: Option<usize> = None;
        for i in 0..coarse_probes {
            let x = a + step * i as f64;
            if let Some(c) = eval(x) {
                if score(&c) > score(&best) {
                    best = c;
                    best_idx = Some(i);
                }
            }
        }
        if let Some(idx) = best_idx {
            let left = if idx == 0 {
                a
            } else {
                a + step * (idx - 1) as f64
            };
            let right = if idx + 1 >= coarse_probes {
                b
            } else {
                a + step * (idx + 1) as f64
            };
            a = left;
            b = right;
        }
    }

    let mut c = b - GOLDEN_INV * (b - a);
    let mut d = a + GOLDEN_INV * (b - a);
    let mut fc = eval(c);
    let mut fd = eval(d);
    if let Some(v) = fc {
        if score(&v) > score(&best) {
            best = v;
        }
    }
    if let Some(v) = fd {
        if score(&v) > score(&best) {
            best = v;
        }
    }

    while b - a > tol {
        let prev = b - a;
        let ec = fc.as_ref().map_or(0.0, &score);
        let ed = fd.as_ref().map_or(0.0, &score);
        if ec >= ed {
            b = d;
            d = c;
            fd = fc;
            c = b - GOLDEN_INV * (b - a);
            fc = eval(c);
            if let Some(v) = fc {
                if score(&v) > score(&best) {
                    best = v;
                }
            }
        } else {
            a = c;
            c = d;
            fc = fd;
            d = a + GOLDEN_INV * (b - a);
            fd = eval(d);
            if let Some(v) = fd {
                if score(&v) > score(&best) {
                    best = v;
                }
            }
        }
        if b - a >= prev {
            break;
        }
    }
    best
}

/// Per-family local refiner configuration for `GaborAtom`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LocalGaborRefinerConfig {
    pub frequency_rel_span: f64,
    pub frequency_min_abs_span_hz: f64,
    pub frequency_rel_tol: f64,
    pub sigma_factor_span: f64,
    pub sigma_rel_tol: f64,
    pub center_radius_seconds: f64,
    pub center_tol_seconds: f64,
    pub energy_rel_tol: f64,
}

impl LocalGaborRefinerConfig {
    pub fn from_grid(grid: &GaborGridSpec, sample_rate: SampleRate) -> Self {
        let freq_rel = if grid.frequency_steps <= 1 {
            0.05
        } else if grid.frequency_spacing == GridSpacing::Logarithmic && grid.frequency_min_hz > 0.0
        {
            let r = (grid.frequency_max_hz / grid.frequency_min_hz)
                .powf(1.0 / (grid.frequency_steps - 1) as f64);
            ((r - 1.0) * 1.5).max(1e-3)
        } else {
            let step =
                (grid.frequency_max_hz - grid.frequency_min_hz) / (grid.frequency_steps - 1) as f64;
            let mid = 0.5 * (grid.frequency_min_hz + grid.frequency_max_hz);
            if mid > 0.0 {
                ((step / mid) * 1.5).max(1e-3)
            } else {
                0.05
            }
        };
        let freq_abs = if grid.frequency_steps <= 1 {
            5.0
        } else if grid.frequency_spacing == GridSpacing::Linear {
            ((grid.frequency_max_hz - grid.frequency_min_hz) / (grid.frequency_steps - 1) as f64)
                * 1.25
        } else {
            5.0
        };
        let sigma_factor = if grid.sigma_steps <= 1 {
            1.5
        } else if grid.sigma_spacing == GridSpacing::Logarithmic {
            let r = (grid.sigma_max_seconds / grid.sigma_min_seconds)
                .powf(1.0 / (grid.sigma_steps - 1) as f64);
            (r * 1.25).max(1.2)
        } else {
            1.5
        };
        let hop_s = grid.center_frame_hop as f64 / sample_rate.get() as f64;
        Self {
            frequency_rel_span: freq_rel,
            frequency_min_abs_span_hz: freq_abs,
            frequency_rel_tol: 1e-4,
            sigma_factor_span: sigma_factor,
            sigma_rel_tol: 1e-3,
            center_radius_seconds: hop_s,
            center_tol_seconds: 0.5 / sample_rate.get() as f64,
            energy_rel_tol: 1e-5,
        }
    }
}

/// Per-family local refiner configuration for `ImpulseAtom`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LocalImpulseRefinerConfig {
    pub sigma_factor_span: f64,
    pub sigma_rel_tol: f64,
    pub center_radius_seconds: f64,
    pub center_tol_seconds: f64,
    pub energy_rel_tol: f64,
}

impl LocalImpulseRefinerConfig {
    pub fn from_grid(grid: &ImpulseGridSpec, sample_rate: SampleRate) -> Self {
        let sigma_factor = if grid.sigma_steps <= 1 {
            1.5
        } else if grid.sigma_spacing == GridSpacing::Logarithmic {
            let r = (grid.sigma_max_seconds / grid.sigma_min_seconds)
                .powf(1.0 / (grid.sigma_steps - 1) as f64);
            (r * 1.25).max(1.2)
        } else {
            1.5
        };
        let hop_s = grid.center_frame_hop as f64 / sample_rate.get() as f64;
        Self {
            sigma_factor_span: sigma_factor,
            sigma_rel_tol: 1e-3,
            center_radius_seconds: hop_s,
            center_tol_seconds: 0.25 / sample_rate.get() as f64,
            energy_rel_tol: 1e-5,
        }
    }
}

/// Per-family local refiner configuration for `Chirplet`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LocalChirpletRefinerConfig {
    pub frequency_rel_span: f64,
    pub frequency_min_abs_span_hz: f64,
    pub frequency_rel_tol: f64,
    pub damping_factor_span: f64,
    pub damping_min_abs_span: f64,
    pub damping_rel_tol: f64,
    pub start_frame_radius: u64,
    pub energy_rel_tol: f64,
}

impl LocalChirpletRefinerConfig {
    pub fn from_grid(grid: &ChirpletGridSpec) -> Self {
        let start_rel = if grid.start_frequency_steps <= 1 {
            0.15
        } else if grid.start_frequency_spacing == GridSpacing::Logarithmic
            && grid.start_frequency_min_hz > 0.0
        {
            let r = (grid.start_frequency_max_hz / grid.start_frequency_min_hz)
                .powf(1.0 / (grid.start_frequency_steps - 1) as f64);
            ((r - 1.0) * 1.5).max(0.05)
        } else {
            0.15
        };
        let ratio_rel = if grid.freq_ratio_steps <= 1 {
            0.2
        } else {
            let r = (grid.freq_ratio_max / grid.freq_ratio_min)
                .powf(1.0 / (grid.freq_ratio_steps - 1) as f64);
            ((r - 1.0) * 1.5).max(0.05)
        };
        let damp_factor = if grid.damping_steps <= 1 {
            1.5
        } else if grid.damping_spacing == GridSpacing::Logarithmic
            && grid.damping_min_per_second > 0.0
        {
            let r = (grid.damping_max_per_second / grid.damping_min_per_second)
                .powf(1.0 / (grid.damping_steps - 1) as f64);
            (r * 1.25).max(1.2)
        } else {
            1.5
        };
        Self {
            frequency_rel_span: start_rel.max(ratio_rel),
            frequency_min_abs_span_hz: 15.0,
            frequency_rel_tol: 1e-4,
            damping_factor_span: damp_factor,
            damping_min_abs_span: 0.5,
            damping_rel_tol: 1e-3,
            start_frame_radius: grid.start_frame_hop,
            energy_rel_tol: 1e-5,
        }
    }
}

/// Multi-family local continuous optimizer combining per-family coordinate
/// descent + golden-section refiners for `DampedSine`, `GaborAtom`,
/// `ImpulseAtom`, and `Chirplet`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LocalMixedRefiner {
    pub damped_sine: Option<LocalDampedSineRefiner>,
    pub gabor: Option<LocalGaborRefinerConfig>,
    pub impulse: Option<LocalImpulseRefinerConfig>,
    pub chirplet: Option<LocalChirpletRefinerConfig>,
}

impl LocalMixedRefiner {
    /// Builds a [`LocalMixedRefiner`] with search brackets derived from every
    /// enabled family in `dictionary`.
    pub fn from_dictionary(dictionary: &MixedDictionarySpec, sample_rate: SampleRate) -> Self {
        Self {
            damped_sine: dictionary
                .damped_sine
                .as_ref()
                .map(LocalDampedSineRefiner::from_grid),
            gabor: dictionary
                .gabor
                .as_ref()
                .map(|g| LocalGaborRefinerConfig::from_grid(g, sample_rate)),
            impulse: dictionary
                .impulse
                .as_ref()
                .map(|g| LocalImpulseRefinerConfig::from_grid(g, sample_rate)),
            chirplet: dictionary
                .chirplet
                .as_ref()
                .map(LocalChirpletRefinerConfig::from_grid),
        }
    }

    fn refine_gabor(
        cfg: LocalGaborRefinerConfig,
        residual: &[f64],
        sample_rate: SampleRate,
        candidate: GaborCandidate,
    ) -> GaborCandidate {
        let original = project_gabor_atom(
            residual,
            sample_rate,
            candidate.global_center_seconds,
            candidate.sigma_seconds,
            candidate.support_sigmas,
            candidate.frequency_hz,
        )
        .unwrap_or(candidate);

        let rate = sample_rate.get() as f64;
        let nyquist = rate / 2.0;
        let max_center = (residual.len().saturating_sub(1)) as f64 / rate;
        let mut best = original;
        let mut scale = 1.0_f64;

        loop {
            let prev = best.energy_reduction;

            // 1. Frequency refinement (mainlobe-aware probes + golden section).
            let half_f = ((best.frequency_hz * cfg.frequency_rel_span)
                .max(cfg.frequency_min_abs_span_hz))
                * scale;
            let f_lo = (best.frequency_hz - half_f).max(0.0);
            let f_hi = (best.frequency_hz + half_f).min(nyquist - 1e-6);
            let mainlobe_hz = (0.25 / best.sigma_seconds).max(0.5);
            let probes = (((f_hi - f_lo) / (0.5 * mainlobe_hz)).ceil() as usize).clamp(5, 49);
            let f_tol = (cfg.frequency_rel_tol * best.frequency_hz.max(1.0)).max(1e-5);
            let center_now = best.global_center_seconds;
            let sigma_now = best.sigma_seconds;
            let sup = best.support_sigmas;
            best = golden_maximize(
                f_lo,
                f_hi,
                f_tol,
                probes,
                best,
                |f| project_gabor_atom(residual, sample_rate, center_now, sigma_now, sup, f),
                |c| c.energy_reduction,
            );

            // 2. Sigma refinement.
            let factor = 1.0 + (cfg.sigma_factor_span - 1.0).max(0.0) * scale;
            let s_lo = (best.sigma_seconds / factor).max(1.0 / rate);
            let s_hi = best.sigma_seconds * factor;
            let s_tol = (cfg.sigma_rel_tol * best.sigma_seconds).max(1e-7);
            let freq_now = best.frequency_hz;
            let center_now = best.global_center_seconds;
            best = golden_maximize(
                s_lo,
                s_hi,
                s_tol,
                7,
                best,
                |s| project_gabor_atom(residual, sample_rate, center_now, s, sup, freq_now),
                |c| c.energy_reduction,
            );

            // 3. Center position refinement.
            let c_rad = cfg.center_radius_seconds * scale;
            if c_rad > cfg.center_tol_seconds {
                let c_lo = (best.global_center_seconds - c_rad).max(0.0);
                let c_hi = (best.global_center_seconds + c_rad).min(max_center);
                let c_probes =
                    (((c_hi - c_lo) / (0.5 * best.sigma_seconds)).ceil() as usize).clamp(5, 33);
                let freq_now = best.frequency_hz;
                let sigma_now = best.sigma_seconds;
                best = golden_maximize(
                    c_lo,
                    c_hi,
                    cfg.center_tol_seconds,
                    c_probes,
                    best,
                    |ct| project_gabor_atom(residual, sample_rate, ct, sigma_now, sup, freq_now),
                    |c| c.energy_reduction,
                );
            }

            let rel_gain = (best.energy_reduction - prev) / prev.max(1e-30);
            if !rel_gain.is_finite() || rel_gain <= cfg.energy_rel_tol {
                break;
            }
            scale = (scale * 0.5).max(0.125);
        }

        if best.energy_reduction > original.energy_reduction {
            best
        } else {
            original
        }
    }

    fn refine_impulse(
        cfg: LocalImpulseRefinerConfig,
        residual: &[f64],
        sample_rate: SampleRate,
        candidate: ImpulseCandidate,
    ) -> ImpulseCandidate {
        let original = project_impulse_atom(
            residual,
            sample_rate,
            candidate.global_center_seconds,
            candidate.sigma_seconds,
            candidate.support_sigmas,
        )
        .unwrap_or(candidate);

        let rate = sample_rate.get() as f64;
        let max_center = (residual.len().saturating_sub(1)) as f64 / rate;
        let sup = original.support_sigmas;
        let mut best = original;
        let mut scale = 1.0_f64;

        loop {
            let prev = best.energy_reduction;

            // 1. Center position refinement (probe spacing <= 0.5 * sigma so sharp clicks are captured).
            let c_rad = cfg.center_radius_seconds.max(2.0 * best.sigma_seconds) * scale;
            if c_rad > cfg.center_tol_seconds {
                let c_lo = (best.global_center_seconds - c_rad).max(0.0);
                let c_hi = (best.global_center_seconds + c_rad).min(max_center);
                let probes =
                    (((c_hi - c_lo) / (0.5 * best.sigma_seconds)).ceil() as usize).clamp(5, 49);
                let sigma_now = best.sigma_seconds;
                best = golden_maximize(
                    c_lo,
                    c_hi,
                    cfg.center_tol_seconds,
                    probes,
                    best,
                    |ct| project_impulse_atom(residual, sample_rate, ct, sigma_now, sup),
                    |c| c.energy_reduction,
                );
            }

            // 2. Sigma refinement.
            let factor = 1.0 + (cfg.sigma_factor_span - 1.0).max(0.0) * scale;
            let s_lo = (best.sigma_seconds / factor).max(0.25 / rate);
            let s_hi = best.sigma_seconds * factor;
            let s_tol = (cfg.sigma_rel_tol * best.sigma_seconds).max(1e-8);
            let center_now = best.global_center_seconds;
            best = golden_maximize(
                s_lo,
                s_hi,
                s_tol,
                9,
                best,
                |s| project_impulse_atom(residual, sample_rate, center_now, s, sup),
                |c| c.energy_reduction,
            );

            let rel_gain = (best.energy_reduction - prev) / prev.max(1e-30);
            if !rel_gain.is_finite() || rel_gain <= cfg.energy_rel_tol {
                break;
            }
            scale = (scale * 0.5).max(0.125);
        }

        if best.energy_reduction > original.energy_reduction {
            best
        } else {
            original
        }
    }

    fn refine_chirplet(
        cfg: LocalChirpletRefinerConfig,
        residual: &[f64],
        sample_rate: SampleRate,
        candidate: ChirpletCandidate,
    ) -> ChirpletCandidate {
        let original = project_chirplet(
            residual,
            sample_rate,
            candidate.start_frame,
            candidate.frames,
            candidate.start_frequency_hz,
            candidate.end_frequency_hz,
            candidate.damping_rate_per_second,
        )
        .unwrap_or(candidate);

        let rate = sample_rate.get() as f64;
        let nyquist = rate / 2.0;
        let total = residual.len() as u64;
        let extends_to_end = original.start_frame.saturating_add(original.frames.get()) >= total;
        let nominal_frames = original.frames.get();

        let mut best = original;
        let mut scale = 1.0_f64;

        loop {
            let prev = best.energy_reduction;
            let dur_s = (best.frames.get() as f64 / rate).max(1e-6);
            let mainlobe_hz = (best.damping_rate_per_second / core::f64::consts::PI)
                .max(1.0 / dur_s)
                .max(1.0);

            // 1. Start frequency refinement (holding end frequency fixed).
            let half_f0 = ((best.start_frequency_hz * cfg.frequency_rel_span)
                .max(cfg.frequency_min_abs_span_hz))
                * scale;
            let f0_lo = (best.start_frequency_hz - half_f0).max(0.0);
            let f0_hi = (best.start_frequency_hz + half_f0).min(nyquist - 1e-6);
            let probes_0 = (((f0_hi - f0_lo) / mainlobe_hz).ceil() as usize).clamp(7, 25);
            let f0_tol = (cfg.frequency_rel_tol * best.start_frequency_hz.max(1.0)).max(1e-4);
            let s0 = best.start_frame;
            let fr0 = best.frames;
            let f1_now = best.end_frequency_hz;
            let d_now = best.damping_rate_per_second;
            best = golden_maximize(
                f0_lo,
                f0_hi,
                f0_tol,
                probes_0,
                best,
                |f0| project_chirplet(residual, sample_rate, s0, fr0, f0, f1_now, d_now),
                |c| c.energy_reduction,
            );

            // 2. End frequency refinement (holding start frequency fixed).
            let half_f1 = ((best.end_frequency_hz * cfg.frequency_rel_span)
                .max(cfg.frequency_min_abs_span_hz))
                * scale;
            let f1_lo = (best.end_frequency_hz - half_f1).max(0.0);
            let f1_hi = (best.end_frequency_hz + half_f1).min(nyquist - 1e-6);
            let probes_1 = (((f1_hi - f1_lo) / mainlobe_hz).ceil() as usize).clamp(7, 25);
            let f1_tol = (cfg.frequency_rel_tol * best.end_frequency_hz.max(1.0)).max(1e-4);
            let f0_now = best.start_frequency_hz;
            let d_now = best.damping_rate_per_second;
            best = golden_maximize(
                f1_lo,
                f1_hi,
                f1_tol,
                probes_1,
                best,
                |f1| project_chirplet(residual, sample_rate, s0, fr0, f0_now, f1, d_now),
                |c| c.energy_reduction,
            );

            // 3. Joint frequency shift `(f0 + delta, f1 + delta)` to avoid diagonal ridge stall.
            let max_shift_down = best.start_frequency_hz.min(best.end_frequency_hz);
            let max_shift_up = (nyquist - 1e-6 - best.start_frequency_hz)
                .min(nyquist - 1e-6 - best.end_frequency_hz)
                .max(0.0);
            let shift_span = half_f0.min(half_f1);
            let sh_lo = -shift_span.min(max_shift_down);
            let sh_hi = shift_span.min(max_shift_up);
            if sh_hi > sh_lo + f0_tol {
                let f0_base = best.start_frequency_hz;
                let f1_base = best.end_frequency_hz;
                let d_now = best.damping_rate_per_second;
                best = golden_maximize(
                    sh_lo,
                    sh_hi,
                    f0_tol,
                    9,
                    best,
                    |delta| {
                        project_chirplet(
                            residual,
                            sample_rate,
                            s0,
                            fr0,
                            f0_base + delta,
                            f1_base + delta,
                            d_now,
                        )
                    },
                    |c| c.energy_reduction,
                );
            }

            // 4. Damping rate refinement.
            let dfactor = 1.0 + (cfg.damping_factor_span - 1.0).max(0.0) * scale;
            let d_lo = (best.damping_rate_per_second / dfactor)
                .min((best.damping_rate_per_second - cfg.damping_min_abs_span * scale).max(0.0))
                .max(0.0);
            let d_hi = (best.damping_rate_per_second * dfactor)
                .max(best.damping_rate_per_second + cfg.damping_min_abs_span * scale);
            let d_tol = (cfg.damping_rel_tol * best.damping_rate_per_second.max(0.1)).max(1e-4);
            let f0_now = best.start_frequency_hz;
            let f1_now = best.end_frequency_hz;
            best = golden_maximize(
                d_lo,
                d_hi,
                d_tol,
                7,
                best,
                |d| project_chirplet(residual, sample_rate, s0, fr0, f0_now, f1_now, d),
                |c| c.energy_reduction,
            );

            // 5. Start-frame refinement sliding along the instantaneous chirp frequency line.
            if cfg.start_frame_radius > 0 && total > 1 {
                let s_cur = best.start_frame;
                let f0_cur = best.start_frequency_hz;
                let f1_cur = best.end_frequency_hz;
                let d_cur = best.damping_rate_per_second;
                let dur_cur = (best.frames.get() as f64 / rate).max(1e-6);
                let slope_hz_per_s = (f1_cur - f0_cur) / dur_cur;

                let eval_start = |s: u64| {
                    let rem = total.saturating_sub(s);
                    let len = if extends_to_end {
                        rem
                    } else {
                        nominal_frames.min(rem)
                    };
                    if len == 0 {
                        return None;
                    }
                    let dt = (s as f64 - s_cur as f64) / rate;
                    let f0_shifted = f0_cur + slope_hz_per_s * dt;
                    let f1_shifted = if extends_to_end {
                        f1_cur
                    } else {
                        f0_shifted + slope_hz_per_s * (len as f64 / rate)
                    };
                    if f0_shifted < 0.0
                        || f0_shifted >= nyquist
                        || f1_shifted < 0.0
                        || f1_shifted >= nyquist
                    {
                        return None;
                    }
                    project_chirplet(
                        residual,
                        sample_rate,
                        s,
                        FrameCount::new(len),
                        f0_shifted,
                        f1_shifted,
                        d_cur,
                    )
                };

                // Allow walking multiple hops along the chirp trajectory while energy improves.
                let mut stride = cfg.start_frame_radius.max(1);
                loop {
                    let center = best.start_frame;
                    let left = center.saturating_sub(stride);
                    let right = center.saturating_add(stride).min(total - 1);
                    let mut improved = false;
                    for trial in [left, right] {
                        if trial == center {
                            continue;
                        }
                        if let Some(c) = eval_start(trial) {
                            if c.energy_reduction > best.energy_reduction {
                                best = c;
                                improved = true;
                            }
                        }
                    }
                    if !improved {
                        if stride <= 1 {
                            break;
                        }
                        stride /= 2;
                    }
                }
            }

            let rel_gain = (best.energy_reduction - prev) / prev.max(1e-30);
            if !rel_gain.is_finite() || rel_gain <= cfg.energy_rel_tol {
                break;
            }
            scale = (scale * 0.5).max(0.125);
        }

        if best.energy_reduction > original.energy_reduction {
            best
        } else {
            original
        }
    }
}

impl MixedAtomRefiner for LocalMixedRefiner {
    fn refine(
        &self,
        residual: &[f64],
        sample_rate: SampleRate,
        candidate: MixedCandidate,
    ) -> MixedCandidate {
        match candidate {
            MixedCandidate::DampedSine(c) => match &self.damped_sine {
                Some(r) => MixedCandidate::DampedSine(r.refine(residual, sample_rate, c)),
                None => MixedCandidate::DampedSine(c),
            },
            MixedCandidate::Gabor(c) => match self.gabor {
                Some(cfg) => {
                    MixedCandidate::Gabor(Self::refine_gabor(cfg, residual, sample_rate, c))
                }
                None => MixedCandidate::Gabor(c),
            },
            MixedCandidate::Impulse(c) => match self.impulse {
                Some(cfg) => {
                    MixedCandidate::Impulse(Self::refine_impulse(cfg, residual, sample_rate, c))
                }
                None => MixedCandidate::Impulse(c),
            },
            MixedCandidate::Chirplet(c) => match self.chirplet {
                Some(cfg) => {
                    MixedCandidate::Chirplet(Self::refine_chirplet(cfg, residual, sample_rate, c))
                }
                None => MixedCandidate::Chirplet(c),
            },
        }
    }
}

/// Fixed geometry of a selected atom of any family for generalized OMP refit.
#[derive(Clone, Copy, Debug)]
enum SelectedMixedGeometry {
    DampedSine {
        start_frame: u64,
        frames: FrameCount,
        frequency_hz: f64,
        damping_rate_per_second: f64,
    },
    Gabor {
        start_frame: u64,
        frames: FrameCount,
        local_center_seconds: f64,
        sigma_seconds: f64,
        frequency_hz: f64,
    },
    Impulse {
        start_frame: u64,
        frames: FrameCount,
        local_center_seconds: f64,
        sigma_seconds: f64,
    },
    Chirplet {
        start_frame: u64,
        frames: FrameCount,
        start_frequency_hz: f64,
        end_frequency_hz: f64,
        damping_rate_per_second: f64,
    },
}

impl SelectedMixedGeometry {
    fn from_candidate(cand: MixedCandidate) -> Self {
        match cand {
            MixedCandidate::DampedSine(c) => Self::DampedSine {
                start_frame: c.start_frame,
                frames: c.frames,
                frequency_hz: c.frequency_hz,
                damping_rate_per_second: c.damping_rate_per_second,
            },
            MixedCandidate::Gabor(c) => Self::Gabor {
                start_frame: c.start_frame,
                frames: c.frames,
                local_center_seconds: c.local_center_seconds,
                sigma_seconds: c.sigma_seconds,
                frequency_hz: c.frequency_hz,
            },
            MixedCandidate::Impulse(c) => Self::Impulse {
                start_frame: c.start_frame,
                frames: c.frames,
                local_center_seconds: c.local_center_seconds,
                sigma_seconds: c.sigma_seconds,
            },
            MixedCandidate::Chirplet(c) => Self::Chirplet {
                start_frame: c.start_frame,
                frames: c.frames,
                start_frequency_hz: c.start_frequency_hz,
                end_frequency_hz: c.end_frequency_hz,
                damping_rate_per_second: c.damping_rate_per_second,
            },
        }
    }

    fn to_placed_atom(
        self,
        amplitude: f64,
        phase_cycles: f64,
        sample_rate: SampleRate,
    ) -> Result<PlacedAtom, AnalysisError> {
        let amp = Sample::from_f64(amplitude).ok_or(AnalysisError::NonFinite)?;
        Ok(match self {
            Self::DampedSine {
                start_frame,
                frames,
                frequency_hz,
                damping_rate_per_second,
            } => PlacedAtom {
                start_frame,
                atom: Atom::DampedSine(DampedSineSpec {
                    frequency_hz,
                    damping_rate_per_second,
                    amplitude: amp,
                    phase_cycles,
                    frames,
                    sample_rate,
                }),
            },
            Self::Gabor {
                start_frame,
                frames,
                local_center_seconds,
                sigma_seconds,
                frequency_hz,
            } => PlacedAtom {
                start_frame,
                atom: Atom::GaborAtom(GaborAtomSpec {
                    frequency_hz,
                    center_seconds: local_center_seconds,
                    sigma_seconds,
                    amplitude: amp,
                    phase_cycles,
                    frames,
                    sample_rate,
                }),
            },
            Self::Impulse {
                start_frame,
                frames,
                local_center_seconds,
                sigma_seconds,
            } => PlacedAtom {
                start_frame,
                atom: Atom::ImpulseAtom(ImpulseAtomSpec {
                    center_seconds: local_center_seconds,
                    sigma_seconds,
                    amplitude: amp,
                    frames,
                    sample_rate,
                }),
            },
            Self::Chirplet {
                start_frame,
                frames,
                start_frequency_hz,
                end_frequency_hz,
                damping_rate_per_second,
            } => PlacedAtom {
                start_frame,
                atom: Atom::Chirplet(ChirpletSpec {
                    start_frequency_hz,
                    end_frequency_hz,
                    damping_rate_per_second,
                    amplitude: amp,
                    phase_cycles,
                    frames,
                    sample_rate,
                }),
            },
        })
    }
}

/// One basis column `(start, samples)` for generalized OMP normal equations.
struct BasisColumn {
    start: usize,
    samples: Vec<f64>,
}

/// Basis representation for one selected mixed atom (either 1 or 2 columns).
enum MixedAtomBasis {
    /// Phase-free 1D basis (`ImpulseAtom`).
    Single(BasisColumn),
    /// Quadrature 2D basis (`DampedSine`, `GaborAtom`, `Chirplet`): `(sin, cos)`.
    Quadrature(BasisColumn, BasisColumn),
}

impl MixedAtomBasis {
    fn build(
        geom: SelectedMixedGeometry,
        total_frames: usize,
        rate: f64,
    ) -> Result<Self, AnalysisError> {
        match geom {
            SelectedMixedGeometry::DampedSine {
                start_frame,
                frames,
                frequency_hz,
                damping_rate_per_second,
            } => {
                let start = usize::try_from(start_frame).map_err(|_| AnalysisError::Allocation)?;
                let req = usize::try_from(frames.get()).map_err(|_| AnalysisError::Allocation)?;
                let len = if start >= total_frames {
                    0
                } else {
                    req.min(total_frames - start)
                };
                let mut sin_v = Vec::with_capacity(len);
                let mut cos_v = Vec::with_capacity(len);
                for m in 0..len {
                    let t = m as f64 / rate;
                    let decay = (-damping_rate_per_second * t).exp();
                    let (s, c) =
                        (core::f64::consts::TAU * (frequency_hz * t).rem_euclid(1.0)).sin_cos();
                    sin_v.push(decay * s);
                    cos_v.push(decay * c);
                }
                Ok(Self::Quadrature(
                    BasisColumn {
                        start,
                        samples: sin_v,
                    },
                    BasisColumn {
                        start,
                        samples: cos_v,
                    },
                ))
            }
            SelectedMixedGeometry::Gabor {
                start_frame,
                frames,
                local_center_seconds,
                sigma_seconds,
                frequency_hz,
            } => {
                let start = usize::try_from(start_frame).map_err(|_| AnalysisError::Allocation)?;
                let req = usize::try_from(frames.get()).map_err(|_| AnalysisError::Allocation)?;
                let len = if start >= total_frames {
                    0
                } else {
                    req.min(total_frames - start)
                };
                let mut sin_v = Vec::with_capacity(len);
                let mut cos_v = Vec::with_capacity(len);
                for m in 0..len {
                    let t = m as f64 / rate;
                    let z = (t - local_center_seconds) / sigma_seconds;
                    let g = (-0.5 * z * z).exp();
                    let (s, c) =
                        (core::f64::consts::TAU * (frequency_hz * t).rem_euclid(1.0)).sin_cos();
                    sin_v.push(g * s);
                    cos_v.push(g * c);
                }
                Ok(Self::Quadrature(
                    BasisColumn {
                        start,
                        samples: sin_v,
                    },
                    BasisColumn {
                        start,
                        samples: cos_v,
                    },
                ))
            }
            SelectedMixedGeometry::Impulse {
                start_frame,
                frames,
                local_center_seconds,
                sigma_seconds,
            } => {
                let start = usize::try_from(start_frame).map_err(|_| AnalysisError::Allocation)?;
                let req = usize::try_from(frames.get()).map_err(|_| AnalysisError::Allocation)?;
                let len = if start >= total_frames {
                    0
                } else {
                    req.min(total_frames - start)
                };
                let mut g_v = Vec::with_capacity(len);
                for m in 0..len {
                    let t = m as f64 / rate;
                    let z = (t - local_center_seconds) / sigma_seconds;
                    g_v.push((-0.5 * z * z).exp());
                }
                Ok(Self::Single(BasisColumn {
                    start,
                    samples: g_v,
                }))
            }
            SelectedMixedGeometry::Chirplet {
                start_frame,
                frames,
                start_frequency_hz,
                end_frequency_hz,
                damping_rate_per_second,
            } => {
                let start = usize::try_from(start_frame).map_err(|_| AnalysisError::Allocation)?;
                let req = usize::try_from(frames.get()).map_err(|_| AnalysisError::Allocation)?;
                let len = if start >= total_frames {
                    0
                } else {
                    req.min(total_frames - start)
                };
                let total_f = frames.get() as f64;
                let freq_delta = end_frequency_hz - start_frequency_hz;
                let mut sin_v = Vec::with_capacity(len);
                let mut cos_v = Vec::with_capacity(len);
                for m in 0..len {
                    let mf = m as f64;
                    let t = mf / rate;
                    let decay = (-damping_rate_per_second * t).exp();
                    let cycles = (start_frequency_hz * t + 0.5 * freq_delta * t * (mf / total_f))
                        .rem_euclid(1.0);
                    let (s, c) = (core::f64::consts::TAU * cycles).sin_cos();
                    sin_v.push(decay * s);
                    cos_v.push(decay * c);
                }
                Ok(Self::Quadrature(
                    BasisColumn {
                        start,
                        samples: sin_v,
                    },
                    BasisColumn {
                        start,
                        samples: cos_v,
                    },
                ))
            }
        }
    }
}

/// Solves joint least-squares `(amplitude, phase_cycles)` across any mixture
/// of 1D (`ImpulseAtom`) and 2D (`DampedSine`/`GaborAtom`/`Chirplet`) bases.
fn solve_joint_mixed(
    input: &[f64],
    bases: &[MixedAtomBasis],
) -> Result<Option<Vec<(f64, f64)>>, AnalysisError> {
    let mut cols: Vec<&BasisColumn> = Vec::new();
    let mut atom_col_spans: Vec<(usize, bool)> = Vec::with_capacity(bases.len());
    for basis in bases {
        let start_col = cols.len();
        match basis {
            MixedAtomBasis::Single(c) => {
                cols.push(c);
                atom_col_spans.push((start_col, false));
            }
            MixedAtomBasis::Quadrature(s, c) => {
                cols.push(s);
                cols.push(c);
                atom_col_spans.push((start_col, true));
            }
        }
    }

    let dim = cols.len();
    let mut gram = vec![0.0_f64; dim * dim];
    let mut rhs = vec![0.0_f64; dim];

    for i in 0..dim {
        let ci = cols[i];
        let mut r_dot = 0.0_f64;
        for (&x, &b) in input[ci.start..ci.start + ci.samples.len()]
            .iter()
            .zip(&ci.samples)
        {
            r_dot += x * b;
        }
        rhs[i] = r_dot;
        for j in i..dim {
            let cj = cols[j];
            let g = dot_basis(ci.start, &ci.samples, cj.start, &cj.samples);
            gram[i * dim + j] = g;
            gram[j * dim + i] = g;
        }
    }

    let active_cols: Vec<usize> = (0..dim)
        .filter(|&col| gram[col * dim + col] > 1e-24)
        .collect();
    let m = active_cols.len();
    if m == 0 {
        return Ok(Some(vec![(0.0, 0.0); bases.len()]));
    }

    let mut red_a = vec![0.0_f64; m * m];
    let mut red_b = vec![0.0_f64; m];
    for (r_idx, &orig_r) in active_cols.iter().enumerate() {
        red_b[r_idx] = rhs[orig_r];
        for (c_idx, &orig_c) in active_cols.iter().enumerate() {
            red_a[r_idx * m + c_idx] = gram[orig_r * dim + orig_c];
        }
    }

    let Some(sol_red) = solve_linear_system(red_a, red_b, m) else {
        return Ok(None);
    };

    let mut w = vec![0.0_f64; dim];
    for (&orig_idx, &val) in active_cols.iter().zip(&sol_red) {
        w[orig_idx] = val;
    }

    let mut out = Vec::with_capacity(bases.len());
    for &(col0, is_quad) in &atom_col_spans {
        if is_quad {
            let cs = w[col0];
            let cc = w[col0 + 1];
            let amp = cs.hypot(cc);
            let phase = if amp > 0.0 {
                (cc.atan2(cs) / core::f64::consts::TAU).rem_euclid(1.0)
            } else {
                0.0
            };
            if !amp.is_finite() || !phase.is_finite() {
                return Err(AnalysisError::NonFinite);
            }
            out.push((amp, phase));
        } else {
            let amp = w[col0];
            if !amp.is_finite() {
                return Err(AnalysisError::NonFinite);
            }
            out.push((amp, 0.0));
        }
    }
    Ok(Some(out))
}

struct PreparedDampedSine {
    frequencies: Vec<f64>,
    dampings: Vec<f64>,
    hop: usize,
    atom_frames: usize,
}

struct PreparedGabor {
    frequencies: Vec<f64>,
    sigmas: Vec<f64>,
    hop: usize,
    support_sigmas: f64,
}

struct PreparedImpulse {
    sigmas: Vec<f64>,
    hop: usize,
    support_sigmas: f64,
}

struct PreparedChirplet {
    start_frequencies: Vec<f64>,
    ratios: Vec<f64>,
    dampings: Vec<f64>,
    hop: usize,
    atom_frames: usize,
}

struct PreparedDictionary {
    damped_sine: Option<PreparedDampedSine>,
    gabor: Option<PreparedGabor>,
    impulse: Option<PreparedImpulse>,
    chirplet: Option<PreparedChirplet>,
}

fn validate_mixed_config(
    sample_rate: SampleRate,
    config: &MixedMatchingPursuitConfig,
) -> Result<PreparedDictionary, AnalysisError> {
    if !config.residual_energy_ratio_threshold.is_finite()
        || !(0.0..=1.0).contains(&config.residual_energy_ratio_threshold)
    {
        return Err(AnalysisError::InvalidThreshold);
    }
    if !config.prune_amplitude_threshold.is_finite() || config.prune_amplitude_threshold < 0.0 {
        return Err(AnalysisError::InvalidPruneThreshold);
    }

    let dict = &config.dictionary;
    if dict.damped_sine.is_none()
        && dict.gabor.is_none()
        && dict.impulse.is_none()
        && dict.chirplet.is_none()
    {
        return Err(AnalysisError::EmptyDictionary);
    }

    let nyquist = sample_rate.get() as f64 / 2.0;

    let damped_sine = if let Some(g) = dict.damped_sine {
        let frequencies = build_axis_values(
            g.frequency_min_hz,
            g.frequency_max_hz,
            g.frequency_steps,
            g.frequency_spacing,
            Some(nyquist),
            AnalysisError::InvalidFrequencyGrid,
        )?;
        let dampings = build_axis_values(
            g.damping_min_per_second,
            g.damping_max_per_second,
            g.damping_steps,
            g.damping_spacing,
            None,
            AnalysisError::InvalidDampingGrid,
        )?;
        if g.start_frame_hop == 0 {
            return Err(AnalysisError::InvalidStartFrameHop);
        }
        let hop =
            usize::try_from(g.start_frame_hop).map_err(|_| AnalysisError::InvalidStartFrameHop)?;
        if g.atom_frames.get() == 0 {
            return Err(AnalysisError::InvalidAtomFrames);
        }
        let atom_frames =
            usize::try_from(g.atom_frames.get()).map_err(|_| AnalysisError::InvalidAtomFrames)?;
        Some(PreparedDampedSine {
            frequencies,
            dampings,
            hop,
            atom_frames,
        })
    } else {
        None
    };

    let gabor = if let Some(g) = dict.gabor {
        let frequencies = build_axis_values(
            g.frequency_min_hz,
            g.frequency_max_hz,
            g.frequency_steps,
            g.frequency_spacing,
            Some(nyquist),
            AnalysisError::InvalidFrequencyGrid,
        )?;
        if g.sigma_min_seconds <= 0.0 {
            return Err(AnalysisError::InvalidSigmaGrid);
        }
        let sigmas = build_axis_values(
            g.sigma_min_seconds,
            g.sigma_max_seconds,
            g.sigma_steps,
            g.sigma_spacing,
            None,
            AnalysisError::InvalidSigmaGrid,
        )?;
        if g.center_frame_hop == 0 {
            return Err(AnalysisError::InvalidStartFrameHop);
        }
        let hop =
            usize::try_from(g.center_frame_hop).map_err(|_| AnalysisError::InvalidStartFrameHop)?;
        if !g.support_sigmas.is_finite() || g.support_sigmas <= 0.0 {
            return Err(AnalysisError::InvalidSupportSigmas);
        }
        Some(PreparedGabor {
            frequencies,
            sigmas,
            hop,
            support_sigmas: g.support_sigmas,
        })
    } else {
        None
    };

    let impulse = if let Some(g) = dict.impulse {
        if g.sigma_min_seconds <= 0.0 {
            return Err(AnalysisError::InvalidSigmaGrid);
        }
        let sigmas = build_axis_values(
            g.sigma_min_seconds,
            g.sigma_max_seconds,
            g.sigma_steps,
            g.sigma_spacing,
            None,
            AnalysisError::InvalidSigmaGrid,
        )?;
        if g.center_frame_hop == 0 {
            return Err(AnalysisError::InvalidStartFrameHop);
        }
        let hop =
            usize::try_from(g.center_frame_hop).map_err(|_| AnalysisError::InvalidStartFrameHop)?;
        if !g.support_sigmas.is_finite() || g.support_sigmas <= 0.0 {
            return Err(AnalysisError::InvalidSupportSigmas);
        }
        Some(PreparedImpulse {
            sigmas,
            hop,
            support_sigmas: g.support_sigmas,
        })
    } else {
        None
    };

    let chirplet = if let Some(g) = dict.chirplet {
        let start_frequencies = build_axis_values(
            g.start_frequency_min_hz,
            g.start_frequency_max_hz,
            g.start_frequency_steps,
            g.start_frequency_spacing,
            Some(nyquist),
            AnalysisError::InvalidFrequencyGrid,
        )?;
        let ratios = build_axis_values(
            g.freq_ratio_min,
            g.freq_ratio_max,
            g.freq_ratio_steps,
            GridSpacing::Logarithmic,
            None,
            AnalysisError::InvalidRatioGrid,
        )?;
        let dampings = build_axis_values(
            g.damping_min_per_second,
            g.damping_max_per_second,
            g.damping_steps,
            g.damping_spacing,
            None,
            AnalysisError::InvalidDampingGrid,
        )?;
        if g.start_frame_hop == 0 {
            return Err(AnalysisError::InvalidStartFrameHop);
        }
        let hop =
            usize::try_from(g.start_frame_hop).map_err(|_| AnalysisError::InvalidStartFrameHop)?;
        if g.atom_frames.get() == 0 {
            return Err(AnalysisError::InvalidAtomFrames);
        }
        let atom_frames =
            usize::try_from(g.atom_frames.get()).map_err(|_| AnalysisError::InvalidAtomFrames)?;
        Some(PreparedChirplet {
            start_frequencies,
            ratios,
            dampings,
            hop,
            atom_frames,
        })
    } else {
        None
    };

    Ok(PreparedDictionary {
        damped_sine,
        gabor,
        impulse,
        chirplet,
    })
}

struct MixedSubtractionEval {
    placed: PlacedAtom,
    rendered: AudioBuffer,
    start: usize,
    copy_len: usize,
    old_slice_energy: f64,
    new_slice_energy: f64,
}

fn eval_mixed_candidate_subtraction(
    residual: &[f64],
    sample_rate: SampleRate,
    cand: MixedCandidate,
) -> Result<Option<MixedSubtractionEval>, AnalysisError> {
    let placed = cand.to_placed_atom(sample_rate)?;
    let rendered = placed.atom.render().map_err(AnalysisError::Render)?;
    let rendered_ch = rendered.channel(0).ok_or(AnalysisError::Allocation)?;
    let start = usize::try_from(placed.start_frame).map_err(|_| AnalysisError::Allocation)?;
    if start >= residual.len() {
        return Ok(None);
    }
    let copy_len = rendered_ch.len().min(residual.len() - start);
    let mut old_slice_energy = 0.0_f64;
    let mut new_slice_energy = 0.0_f64;
    for (&r, &a) in residual[start..start + copy_len]
        .iter()
        .zip(&rendered_ch[..copy_len])
    {
        let diff = r - a.to_f64();
        old_slice_energy += r * r;
        new_slice_energy += diff * diff;
    }
    Ok(Some(MixedSubtractionEval {
        placed,
        rendered,
        start,
        copy_len,
        old_slice_energy,
        new_slice_energy,
    }))
}

fn recompute_mixed_residual(
    input: &[f64],
    atoms: &[PlacedAtom],
    sample_rate: SampleRate,
    residual: &mut [f64],
) -> Result<f64, AnalysisError> {
    let total_frames = input.len();
    let rendered = render_atoms(atoms, FrameCount::new(total_frames as u64), sample_rate)
        .map_err(AnalysisError::Render)?;
    let r_ch = rendered.channel(0).ok_or(AnalysisError::Allocation)?;
    let mut energy = 0.0_f64;
    for ((dst, &orig), &syn) in residual.iter_mut().zip(input).zip(r_ch) {
        let diff = orig - syn.to_f64();
        *dst = diff;
        energy += diff * diff;
    }
    Ok(energy)
}

/// Runs mixed-dictionary Matching Pursuit without local refinement.
pub fn matching_pursuit_mixed(
    input: &AudioBuffer,
    sample_rate: SampleRate,
    config: &MixedMatchingPursuitConfig,
) -> Result<MatchingPursuitResult, AnalysisError> {
    matching_pursuit_mixed_with_refiner(input, sample_rate, config, &NoopMixedRefiner)
}

/// Runs mixed-dictionary Matching Pursuit across all enabled atom families
/// (`DampedSine`, `GaborAtom`, `ImpulseAtom`, `Chirplet`), competing all
/// families on each greedy iteration, applying `refiner`, and optionally
/// performing generalized OMP amplitude/phase refit and pruning.
pub fn matching_pursuit_mixed_with_refiner<R: MixedAtomRefiner>(
    input: &AudioBuffer,
    sample_rate: SampleRate,
    config: &MixedMatchingPursuitConfig,
    refiner: &R,
) -> Result<MatchingPursuitResult, AnalysisError> {
    if input.channel_count() != 1 {
        return Err(AnalysisError::UnsupportedChannelCount);
    }
    let prepared = validate_mixed_config(sample_rate, config)?;

    let total_frames = input.frame_count();
    if total_frames == 0 {
        return Ok(MatchingPursuitResult {
            atoms: Vec::new(),
            input_energy: 0.0,
            residual_energy: 0.0,
            residual_energy_ratio: 0.0,
            iterations: 0,
        });
    }

    let channel = input.channel(0).ok_or(AnalysisError::Allocation)?;
    let mut input_f64 = Vec::new();
    input_f64
        .try_reserve_exact(total_frames)
        .map_err(|_| AnalysisError::Allocation)?;
    let mut input_energy = 0.0_f64;
    for &s in channel {
        let v = s.to_f64();
        input_energy += v * v;
        input_f64.push(v);
    }

    if input_energy == 0.0 || config.max_atoms == 0 {
        return Ok(MatchingPursuitResult {
            atoms: Vec::new(),
            input_energy,
            residual_energy: input_energy,
            residual_energy_ratio: if input_energy == 0.0 { 0.0 } else { 1.0 },
            iterations: 0,
        });
    }

    let rate = sample_rate.get() as f64;
    let mut residual = input_f64.clone();
    let needs_ds_scratch = prepared
        .damped_sine
        .as_ref()
        .is_some_and(|ds| ds.atom_frames < total_frames);
    let (mut z_re, mut z_im) = if needs_ds_scratch {
        (vec![0.0_f64; total_frames], vec![0.0_f64; total_frames])
    } else {
        (Vec::new(), Vec::new())
    };

    let mut atoms: Vec<PlacedAtom> = Vec::new();
    let mut geometries: Vec<SelectedMixedGeometry> = Vec::new();
    let mut bases: Vec<MixedAtomBasis> = Vec::new();
    let mut residual_energy = input_energy;
    let mut iterations = 0_usize;

    while atoms.len() < config.max_atoms && iterations < config.max_atoms.saturating_mul(4).max(1) {
        if residual_energy / input_energy <= config.residual_energy_ratio_threshold {
            break;
        }

        // Evaluate each enabled atom family's grid winner, refine each family
        // champion so coarse-grid discretization does not bias cross-family
        // selection, and pick the single highest actual energy reduction.
        let mut family_winners: Vec<MixedCandidate> = Vec::with_capacity(4);

        if let Some(ds) = &prepared.damped_sine {
            if let Some(c) = search_damped_sine_grid(
                &residual,
                rate,
                &ds.frequencies,
                &ds.dampings,
                ds.hop,
                ds.atom_frames.min(total_frames),
                &mut z_re,
                &mut z_im,
            ) {
                family_winners.push(MixedCandidate::DampedSine(c));
            }
        }
        if let Some(gb) = &prepared.gabor {
            if let Some(c) = search_gabor_grid(
                &residual,
                rate,
                &gb.frequencies,
                &gb.sigmas,
                gb.hop,
                gb.support_sigmas,
            ) {
                family_winners.push(MixedCandidate::Gabor(c));
            }
        }
        if let Some(imp) = &prepared.impulse {
            if let Some(c) =
                search_impulse_grid(&residual, rate, &imp.sigmas, imp.hop, imp.support_sigmas)
            {
                family_winners.push(MixedCandidate::Impulse(c));
            }
        }
        if let Some(ch) = &prepared.chirplet {
            if let Some(c) = search_chirplet_grid(
                &residual,
                sample_rate,
                &ch.start_frequencies,
                &ch.ratios,
                &ch.dampings,
                ch.hop,
                ch.atom_frames.min(total_frames),
            ) {
                family_winners.push(MixedCandidate::Chirplet(c));
            }
        }

        let mut refined_family_results: Vec<(MixedCandidate, MixedSubtractionEval)> =
            Vec::with_capacity(family_winners.len());
        for grid_winner in family_winners {
            let refined = refiner.refine(&residual, sample_rate, grid_winner);

            let refined_eval = eval_mixed_candidate_subtraction(&residual, sample_rate, refined)?;
            let grid_eval = eval_mixed_candidate_subtraction(&residual, sample_rate, grid_winner)?;

            let family_best = match (refined_eval, grid_eval) {
                (Some(re), Some(ge)) => {
                    let r_delta = re.old_slice_energy - re.new_slice_energy;
                    let g_delta = ge.old_slice_energy - ge.new_slice_energy;
                    if r_delta >= g_delta {
                        Some((refined, re))
                    } else {
                        Some((grid_winner, ge))
                    }
                }
                (Some(re), None) => Some((refined, re)),
                (None, Some(ge)) => Some((grid_winner, ge)),
                (None, None) => None,
            };

            if let Some((cand, ev)) = family_best {
                if ev.old_slice_energy > ev.new_slice_energy {
                    refined_family_results.push((cand, ev));
                }
            }
        }

        // Parsimony tie-breaking for nested families: `DampedSine` is the zero-sweep
        // special case of `Chirplet`, so a `Chirplet` must explain at least 1% more
        // residual energy than a competing `DampedSine` (including a `DampedSine`
        // projected at a near-constant-frequency `Chirplet`'s midpoint) to justify
        // its extra frequency parameter.
        if prepared.damped_sine.is_some() {
            if let Some(ch) = refined_family_results.iter().find_map(|(c, _)| match *c {
                MixedCandidate::Chirplet(ch) => Some(ch),
                _ => None,
            }) {
                let max_f = ch.start_frequency_hz.max(ch.end_frequency_hz).max(1.0);
                if (ch.end_frequency_hz - ch.start_frequency_hz).abs() / max_f < 0.02 {
                    let mid_f = 0.5 * (ch.start_frequency_hz + ch.end_frequency_hz);
                    if let Some(ds_cand) = crate::matching_pursuit::project_damped_sine(
                        &residual,
                        sample_rate,
                        ch.start_frame,
                        ch.frames,
                        mid_f,
                        ch.damping_rate_per_second,
                    ) {
                        let ds_refined = refiner.refine(
                            &residual,
                            sample_rate,
                            MixedCandidate::DampedSine(ds_cand),
                        );
                        if let Some(ds_ev) =
                            eval_mixed_candidate_subtraction(&residual, sample_rate, ds_refined)?
                        {
                            if ds_ev.old_slice_energy > ds_ev.new_slice_energy {
                                refined_family_results.push((ds_refined, ds_ev));
                            }
                        }
                    }
                }
            }
        }

        let damped_delta = refined_family_results
            .iter()
            .filter(|(c, _)| matches!(c, MixedCandidate::DampedSine(_)))
            .map(|(_, ev)| ev.old_slice_energy - ev.new_slice_energy)
            .fold(None, |acc: Option<f64>, v| {
                Some(acc.map_or(v, |prev| prev.max(v)))
            });

        let mut overall_best: Option<(MixedCandidate, MixedSubtractionEval)> = None;
        for (cand, ev) in refined_family_results {
            let delta = ev.old_slice_energy - ev.new_slice_energy;
            if matches!(cand, MixedCandidate::Chirplet(_)) {
                if let Some(ds_delta) = damped_delta {
                    if delta <= ds_delta * 1.01 {
                        continue;
                    }
                }
            }
            if overall_best.as_ref().is_none_or(|(_, best_ev)| {
                delta > (best_ev.old_slice_energy - best_ev.new_slice_energy)
            }) {
                overall_best = Some((cand, ev));
            }
        }

        let Some((chosen_cand, chosen_eval)) = overall_best else {
            break;
        };

        if !config.refit_amplitudes {
            let rendered_ch = chosen_eval
                .rendered
                .channel(0)
                .ok_or(AnalysisError::Allocation)?;
            for (r, &a) in residual[chosen_eval.start..chosen_eval.start + chosen_eval.copy_len]
                .iter_mut()
                .zip(&rendered_ch[..chosen_eval.copy_len])
            {
                *r -= a.to_f64();
            }
            residual_energy = (residual_energy - chosen_eval.old_slice_energy
                + chosen_eval.new_slice_energy)
                .max(0.0);
            atoms.push(chosen_eval.placed);
            iterations += 1;
            continue;
        }

        // Generalized OMP refit + pruning across mixed atom families.
        let new_geom = SelectedMixedGeometry::from_candidate(chosen_cand);
        let new_basis = MixedAtomBasis::build(new_geom, total_frames, rate)?;
        geometries.push(new_geom);
        bases.push(new_basis);

        let mut refit_succeeded = false;
        if let Some(params) = solve_joint_mixed(&input_f64, &bases)? {
            let mut keep_indices = Vec::with_capacity(geometries.len());
            for (idx, &(amp, _)) in params.iter().enumerate() {
                let quant_amp = Sample::from_f64(amp).ok_or(AnalysisError::NonFinite)?;
                if amp.abs() > config.prune_amplitude_threshold && quant_amp != Sample::SILENCE {
                    keep_indices.push(idx);
                }
            }

            let (final_geoms, final_bases, final_params) = if keep_indices.len() == geometries.len()
            {
                (geometries.clone(), None, Some(params))
            } else if keep_indices.is_empty() {
                (Vec::new(), Some(Vec::new()), Some(Vec::new()))
            } else {
                let mut pruned_geoms = Vec::with_capacity(keep_indices.len());
                let mut pruned_bases = Vec::with_capacity(keep_indices.len());
                for &idx in &keep_indices {
                    pruned_geoms.push(geometries[idx]);
                    pruned_bases.push(MixedAtomBasis::build(geometries[idx], total_frames, rate)?);
                }
                let re_solved = solve_joint_mixed(&input_f64, &pruned_bases)?;
                (pruned_geoms, Some(pruned_bases), re_solved)
            };

            if let Some(solved) = final_params {
                let mut candidate_atoms = Vec::with_capacity(final_geoms.len());
                for (geom, (amp, phase)) in final_geoms.iter().zip(solved) {
                    candidate_atoms.push(geom.to_placed_atom(amp, phase, sample_rate)?);
                }
                let mut trial_residual = vec![0.0_f64; total_frames];
                let trial_energy = recompute_mixed_residual(
                    &input_f64,
                    &candidate_atoms,
                    sample_rate,
                    &mut trial_residual,
                )?;
                if trial_energy < residual_energy {
                    residual = trial_residual;
                    residual_energy = trial_energy;
                    atoms = candidate_atoms;
                    geometries = final_geoms;
                    if let Some(pb) = final_bases {
                        bases = pb;
                    }
                    refit_succeeded = true;
                }
            }
        }

        if !refit_succeeded {
            let rendered_ch = chosen_eval
                .rendered
                .channel(0)
                .ok_or(AnalysisError::Allocation)?;
            for (r, &a) in residual[chosen_eval.start..chosen_eval.start + chosen_eval.copy_len]
                .iter_mut()
                .zip(&rendered_ch[..chosen_eval.copy_len])
            {
                *r -= a.to_f64();
            }
            residual_energy = (residual_energy - chosen_eval.old_slice_energy
                + chosen_eval.new_slice_energy)
                .max(0.0);
            atoms.push(chosen_eval.placed);
        }
        iterations += 1;
    }

    Ok(MatchingPursuitResult {
        atoms,
        input_energy,
        residual_energy,
        residual_energy_ratio: residual_energy / input_energy,
        iterations,
    })
}
