//! Greedy and OMP-refit Matching Pursuit decomposition over a `DampedSine`
//! dictionary with optional continuous local parameter refinement.

use crate::atom::{Atom, PlacedAtom, RenderError};
use functone_core::{AudioBuffer, FrameCount, Sample, SampleRate};
use functone_dsp::{DampedSineError, DampedSineSpec, damped_sine};

/// Golden ratio reciprocal `(sqrt(5) - 1) / 2` used for 1D golden-section search.
pub(crate) const GOLDEN_INV: f64 = 0.618_033_988_749_894_9;

/// Spacing mode for a 1D parameter search axis.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GridSpacing {
    /// Uniform arithmetic spacing between `min` and `max`.
    Linear,
    /// Uniform geometric spacing between strictly positive `min` and `max`.
    Logarithmic,
}

/// Configurable coarse grid parameters for the `DampedSine` dictionary.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DampedSineGridSpec {
    /// Lowest candidate frequency in Hz (`0.0 <= min <= max < sample_rate / 2`;
    /// must be `> 0.0` when `frequency_spacing == GridSpacing::Logarithmic`).
    pub frequency_min_hz: f64,
    /// Highest candidate frequency in Hz (`min <= max < sample_rate / 2`).
    pub frequency_max_hz: f64,
    /// Number of candidate frequencies (`>= 1`).
    pub frequency_steps: usize,
    /// Spacing of candidate frequencies across `[frequency_min_hz, frequency_max_hz]`.
    pub frequency_spacing: GridSpacing,
    /// Lowest candidate exponential damping rate in `s^-1` (`>= 0.0`;
    /// must be `> 0.0` when `damping_spacing == GridSpacing::Logarithmic`).
    pub damping_min_per_second: f64,
    /// Highest candidate exponential damping rate in `s^-1` (`>= min`).
    pub damping_max_per_second: f64,
    /// Number of candidate damping rates (`>= 1`).
    pub damping_steps: usize,
    /// Spacing of candidate damping rates across `[damping_min_per_second, damping_max_per_second]`.
    pub damping_spacing: GridSpacing,
    /// Hop size in frames between candidate `start_frame` positions (`>= 1`).
    pub start_frame_hop: u64,
    /// Nominal length of each candidate atom in frames (`>= 1`).
    /// Truncated at the buffer end when `start_frame + atom_frames` exceeds input length.
    pub atom_frames: FrameCount,
}

/// Configuration for Matching Pursuit with a `DampedSine` dictionary.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MatchingPursuitConfig {
    /// Maximum number of atoms to extract (`0` extracts no atoms).
    pub max_atoms: usize,
    /// Stopping threshold on `residual_energy / input_energy`, in `[0.0, 1.0]`.
    pub residual_energy_ratio_threshold: f64,
    /// Coarse dictionary grid specification.
    pub grid: DampedSineGridSpec,
    /// When `true`, performs OMP-style joint least-squares refit of amplitude
    /// and phase across all selected atoms after each insertion and prunes
    /// atoms whose refitted amplitude falls at or below
    /// `prune_amplitude_threshold`. When `false`, uses single-atom greedy
    /// subtraction.
    pub refit_amplitudes: bool,
    /// Linear amplitude pruning threshold (`>= 0.0`) used when
    /// `refit_amplitudes` is `true`.
    pub prune_amplitude_threshold: f64,
}

/// A projected `DampedSine` candidate evaluated against the current residual.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DampedSineCandidate {
    /// Frame offset where the candidate atom starts.
    pub start_frame: u64,
    /// Rendered frame count of the candidate atom.
    pub frames: FrameCount,
    /// Candidate oscillation frequency in Hz.
    pub frequency_hz: f64,
    /// Candidate exponential damping rate in `s^-1`.
    pub damping_rate_per_second: f64,
    /// Least-squares optimal linear amplitude (`>= 0.0`).
    pub amplitude: f64,
    /// Least-squares optimal initial phase in cycles, normalized to `[0.0, 1.0)`.
    pub phase_cycles: f64,
    /// Exact squared-norm energy reduction on the current residual (`>= 0.0`).
    pub energy_reduction: f64,
}

impl DampedSineCandidate {
    /// Converts this candidate into a [`DampedSineSpec`] at `sample_rate`,
    /// quantizing `amplitude` once to signed Q4.28.
    pub fn to_spec(self, sample_rate: SampleRate) -> Result<DampedSineSpec, AnalysisError> {
        let amplitude = Sample::from_f64(self.amplitude).ok_or(AnalysisError::NonFinite)?;
        Ok(DampedSineSpec {
            frequency_hz: self.frequency_hz,
            damping_rate_per_second: self.damping_rate_per_second,
            amplitude,
            phase_cycles: self.phase_cycles,
            frames: self.frames,
            sample_rate,
        })
    }
}

/// Optional local-refinement hook applied to the winning grid candidate on
/// each Matching Pursuit iteration before subtracting it from the residual.
///
/// [`NoopRefiner`] keeps the grid-search parameters unchanged.
/// [`LocalDampedSineRefiner`] performs convergence-based coordinate descent
/// over `(frequency_hz, damping_rate_per_second, start_frame)`.
pub trait DampedSineRefiner {
    fn refine(
        &self,
        residual: &[f64],
        sample_rate: SampleRate,
        candidate: DampedSineCandidate,
    ) -> DampedSineCandidate;
}

/// Pass-through refiner that performs pure grid search without local refinement.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoopRefiner;

impl DampedSineRefiner for NoopRefiner {
    fn refine(
        &self,
        _residual: &[f64],
        _sample_rate: SampleRate,
        candidate: DampedSineCandidate,
    ) -> DampedSineCandidate {
        candidate
    }
}

/// Configuration for [`LocalDampedSineRefiner`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LocalRefinerConfig {
    /// Relative frequency search half-width around the winning grid point (`> 0.0`).
    pub frequency_rel_span: f64,
    /// Minimum absolute frequency search half-width in Hz (`>= 0.0`).
    pub frequency_min_abs_span_hz: f64,
    /// Relative convergence tolerance on frequency (`> 0.0`).
    pub frequency_rel_tol: f64,
    /// Multiplicative damping search factor (`> 1.0`, searches `[d / factor, d * factor]`).
    pub damping_factor_span: f64,
    /// Minimum absolute damping search half-width in `s^-1` (`>= 0.0`).
    pub damping_min_abs_span: f64,
    /// Relative convergence tolerance on damping (`> 0.0`).
    pub damping_rel_tol: f64,
    /// Maximum start-frame offset explored around the grid winner (`0` disables start-frame search).
    pub start_frame_radius: u64,
    /// Relative energy-reduction improvement threshold below which coordinate descent stops (`> 0.0`).
    pub energy_rel_tol: f64,
}

impl LocalRefinerConfig {
    /// Derives bracket spans automatically from a [`DampedSineGridSpec`] so
    /// the local search covers at least one full grid cell in frequency,
    /// damping, and start frame (`±start_frame_hop`).
    pub fn from_grid(grid: &DampedSineGridSpec) -> Self {
        let freq_rel_span = if grid.frequency_steps <= 1 {
            0.05
        } else {
            match grid.frequency_spacing {
                GridSpacing::Logarithmic if grid.frequency_min_hz > 0.0 => {
                    let ratio = (grid.frequency_max_hz / grid.frequency_min_hz)
                        .powf(1.0 / (grid.frequency_steps - 1) as f64);
                    ((ratio - 1.0) * 1.5).max(1e-3)
                }
                _ => {
                    let step = (grid.frequency_max_hz - grid.frequency_min_hz)
                        / (grid.frequency_steps - 1) as f64;
                    let mid = 0.5 * (grid.frequency_min_hz + grid.frequency_max_hz);
                    if mid > 0.0 {
                        ((step / mid) * 1.5).max(1e-3)
                    } else {
                        0.05
                    }
                }
            }
        };
        let freq_abs_span = if grid.frequency_steps <= 1 {
            1.0
        } else {
            match grid.frequency_spacing {
                GridSpacing::Linear => {
                    ((grid.frequency_max_hz - grid.frequency_min_hz)
                        / (grid.frequency_steps - 1) as f64)
                        * 1.25
                }
                GridSpacing::Logarithmic => 1.0,
            }
        };

        let damp_factor = if grid.damping_steps <= 1 {
            1.5
        } else {
            match grid.damping_spacing {
                GridSpacing::Logarithmic if grid.damping_min_per_second > 0.0 => {
                    let ratio = (grid.damping_max_per_second / grid.damping_min_per_second)
                        .powf(1.0 / (grid.damping_steps - 1) as f64);
                    (ratio * 1.25).max(1.2)
                }
                _ => 1.5,
            }
        };
        let damp_abs = if grid.damping_steps <= 1 {
            0.5
        } else {
            match grid.damping_spacing {
                GridSpacing::Linear => {
                    ((grid.damping_max_per_second - grid.damping_min_per_second)
                        / (grid.damping_steps - 1) as f64)
                        * 1.25
                }
                GridSpacing::Logarithmic => 0.25,
            }
        };

        Self {
            frequency_rel_span: freq_rel_span,
            frequency_min_abs_span_hz: freq_abs_span,
            frequency_rel_tol: 1e-4,
            damping_factor_span: damp_factor,
            damping_min_abs_span: damp_abs,
            damping_rel_tol: 1e-3,
            start_frame_radius: grid.start_frame_hop,
            energy_rel_tol: 1e-5,
        }
    }
}

/// Continuous coordinate-descent + golden-section local optimizer for
/// `DampedSine` candidates.
///
/// Refines `(frequency_hz, damping_rate_per_second, start_frame)` to maximize
/// exact least-squares projection energy onto the current residual, stopping
/// once relative improvement drops below `energy_rel_tol`. If refinement fails
/// to strictly improve over the input candidate, the original candidate is
/// returned unchanged.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LocalDampedSineRefiner {
    config: LocalRefinerConfig,
}

impl LocalDampedSineRefiner {
    /// Creates a new local refiner with explicit configuration.
    pub const fn new(config: LocalRefinerConfig) -> Self {
        Self { config }
    }

    /// Creates a local refiner whose initial search spans match `grid`.
    pub fn from_grid(grid: &DampedSineGridSpec) -> Self {
        Self::new(LocalRefinerConfig::from_grid(grid))
    }

    fn refine_frequency(
        &self,
        residual: &[f64],
        sample_rate: SampleRate,
        current: DampedSineCandidate,
        span_scale: f64,
    ) -> DampedSineCandidate {
        let nyquist = sample_rate.get() as f64 / 2.0;
        let half_span = ((current.frequency_hz * self.config.frequency_rel_span)
            .max(self.config.frequency_min_abs_span_hz))
            * span_scale;
        let f_lo = (current.frequency_hz - half_span).max(0.0);
        let f_hi = (current.frequency_hz + half_span).min(nyquist - 1e-6);
        if !(f_lo.is_finite() && f_hi.is_finite() && f_hi > f_lo) {
            return current;
        }

        let eval = |f: f64| {
            project_damped_sine(
                residual,
                sample_rate,
                current.start_frame,
                current.frames,
                f,
                current.damping_rate_per_second,
            )
        };

        // Mainlobe-aware coarse probe across [f_lo, f_hi] so narrow Lorentzian
        // peaks (FWHM ≈ damping / π) inside wide logarithmic grid cells are
        // reliably bracketed before golden-section refinement.
        let duration_s = (current.frames.get() as f64 / sample_rate.get() as f64).max(1e-6);
        let mainlobe_hz = (current.damping_rate_per_second / core::f64::consts::PI)
            .max(1.0 / duration_s)
            .max(0.25);
        let probe_count = (((f_hi - f_lo) / (0.5 * mainlobe_hz)).ceil() as usize).clamp(5, 65);
        let mut best = current;
        let mut best_probe_idx: Option<usize> = None;
        let step = (f_hi - f_lo) / (probe_count - 1) as f64;
        for i in 0..probe_count {
            let f = f_lo + step * i as f64;
            if let Some(cand) = eval(f) {
                if cand.energy_reduction > best.energy_reduction {
                    best = cand;
                    best_probe_idx = Some(i);
                }
            }
        }

        let (mut a, mut b) = if let Some(idx) = best_probe_idx {
            let left = if idx == 0 {
                f_lo
            } else {
                f_lo + step * (idx - 1) as f64
            };
            let right = if idx + 1 >= probe_count {
                f_hi
            } else {
                f_lo + step * (idx + 1) as f64
            };
            (left, right)
        } else {
            (
                (current.frequency_hz - step).max(f_lo),
                (current.frequency_hz + step).min(f_hi),
            )
        };

        let tol = (self.config.frequency_rel_tol * best.frequency_hz.max(1.0)).max(1e-6);
        let mut c = b - GOLDEN_INV * (b - a);
        let mut d = a + GOLDEN_INV * (b - a);
        let mut fc = eval(c);
        let mut fd = eval(d);
        if let Some(cand) = fc {
            if cand.energy_reduction > best.energy_reduction {
                best = cand;
            }
        }
        if let Some(cand) = fd {
            if cand.energy_reduction > best.energy_reduction {
                best = cand;
            }
        }

        while b - a > tol {
            let ec = fc.map_or(0.0, |v| v.energy_reduction);
            let ed = fd.map_or(0.0, |v| v.energy_reduction);
            let prev_span = b - a;
            if ec >= ed {
                b = d;
                d = c;
                fd = fc;
                c = b - GOLDEN_INV * (b - a);
                fc = eval(c);
                if let Some(cand) = fc {
                    if cand.energy_reduction > best.energy_reduction {
                        best = cand;
                    }
                }
            } else {
                a = c;
                c = d;
                fc = fd;
                d = a + GOLDEN_INV * (b - a);
                fd = eval(d);
                if let Some(cand) = fd {
                    if cand.energy_reduction > best.energy_reduction {
                        best = cand;
                    }
                }
            }
            if b - a >= prev_span {
                break;
            }
        }

        best
    }

    fn refine_damping(
        &self,
        residual: &[f64],
        sample_rate: SampleRate,
        current: DampedSineCandidate,
        span_scale: f64,
    ) -> DampedSineCandidate {
        let factor = 1.0 + (self.config.damping_factor_span - 1.0).max(0.0) * span_scale;
        let abs_span = self.config.damping_min_abs_span * span_scale;
        let d_lo = (current.damping_rate_per_second / factor)
            .min((current.damping_rate_per_second - abs_span).max(0.0))
            .max(0.0);
        let d_hi = (current.damping_rate_per_second * factor)
            .max(current.damping_rate_per_second + abs_span);
        if !(d_lo.is_finite() && d_hi.is_finite() && d_hi > d_lo) {
            return current;
        }

        let eval = |d: f64| {
            project_damped_sine(
                residual,
                sample_rate,
                current.start_frame,
                current.frames,
                current.frequency_hz,
                d,
            )
        };

        let mut best = current;
        let mut a = d_lo;
        let mut b = d_hi;
        let tol = (self.config.damping_rel_tol * best.damping_rate_per_second.max(0.1)).max(1e-5);
        let mut c = b - GOLDEN_INV * (b - a);
        let mut d = a + GOLDEN_INV * (b - a);
        let mut fc = eval(c);
        let mut fd = eval(d);
        if let Some(cand) = fc {
            if cand.energy_reduction > best.energy_reduction {
                best = cand;
            }
        }
        if let Some(cand) = fd {
            if cand.energy_reduction > best.energy_reduction {
                best = cand;
            }
        }

        while b - a > tol {
            let ec = fc.map_or(0.0, |v| v.energy_reduction);
            let ed = fd.map_or(0.0, |v| v.energy_reduction);
            let prev_span = b - a;
            if ec >= ed {
                b = d;
                d = c;
                fd = fc;
                c = b - GOLDEN_INV * (b - a);
                fc = eval(c);
                if let Some(cand) = fc {
                    if cand.energy_reduction > best.energy_reduction {
                        best = cand;
                    }
                }
            } else {
                a = c;
                c = d;
                fc = fd;
                d = a + GOLDEN_INV * (b - a);
                fd = eval(d);
                if let Some(cand) = fd {
                    if cand.energy_reduction > best.energy_reduction {
                        best = cand;
                    }
                }
            }
            if b - a >= prev_span {
                break;
            }
        }

        best
    }

    fn refine_start_frame(
        &self,
        residual: &[f64],
        sample_rate: SampleRate,
        current: DampedSineCandidate,
        extends_to_end: bool,
        nominal_frames: u64,
    ) -> DampedSineCandidate {
        let radius = self.config.start_frame_radius;
        if radius == 0 || residual.is_empty() {
            return current;
        }
        let total = residual.len() as u64;
        let s_lo = current.start_frame.saturating_sub(radius);
        let s_hi = current.start_frame.saturating_add(radius).min(total - 1);
        if s_lo >= s_hi {
            return current;
        }

        let eval = |s: u64| {
            let rem = total.saturating_sub(s);
            let len = if extends_to_end {
                rem
            } else {
                nominal_frames.min(rem)
            };
            project_damped_sine(
                residual,
                sample_rate,
                s,
                FrameCount::new(len),
                current.frequency_hz,
                current.damping_rate_per_second,
            )
        };

        let mut best = current;
        // Coarse integer scan across [s_lo, s_hi], followed by halving stride down to 1 frame.
        let mut stride = ((s_hi - s_lo) / 8).max(1);
        let mut probe = s_lo;
        loop {
            if let Some(cand) = eval(probe) {
                if cand.energy_reduction > best.energy_reduction {
                    best = cand;
                }
            }
            if probe >= s_hi {
                break;
            }
            probe = probe.saturating_add(stride).min(s_hi);
        }

        while stride > 0 {
            let center = best.start_frame;
            let left = center.saturating_sub(stride).max(s_lo);
            let right = center.saturating_add(stride).min(s_hi);
            let mut improved = false;
            for trial in [left, right] {
                if trial == center {
                    continue;
                }
                if let Some(cand) = eval(trial) {
                    if cand.energy_reduction > best.energy_reduction {
                        best = cand;
                        improved = true;
                    }
                }
            }
            if !improved {
                stride /= 2;
            }
        }

        best
    }
}

impl DampedSineRefiner for LocalDampedSineRefiner {
    fn refine(
        &self,
        residual: &[f64],
        sample_rate: SampleRate,
        candidate: DampedSineCandidate,
    ) -> DampedSineCandidate {
        let original = project_damped_sine(
            residual,
            sample_rate,
            candidate.start_frame,
            candidate.frames,
            candidate.frequency_hz,
            candidate.damping_rate_per_second,
        )
        .unwrap_or(candidate);

        let extends_to_end =
            original.start_frame.saturating_add(original.frames.get()) >= residual.len() as u64;
        let nominal_frames = original.frames.get();

        let mut best = original;
        let mut span_scale = 1.0_f64;

        loop {
            let prev_energy = best.energy_reduction;

            best = self.refine_frequency(residual, sample_rate, best, span_scale);
            best = self.refine_damping(residual, sample_rate, best, span_scale);
            best = self.refine_start_frame(
                residual,
                sample_rate,
                best,
                extends_to_end,
                nominal_frames,
            );

            let rel_gain = (best.energy_reduction - prev_energy) / prev_energy.max(1e-30);
            if !rel_gain.is_finite() || rel_gain <= self.config.energy_rel_tol {
                break;
            }
            span_scale = (span_scale * 0.5).max(0.125);
        }

        if best.energy_reduction > original.energy_reduction {
            best
        } else {
            original
        }
    }
}

/// Result of a Matching Pursuit decomposition.
#[derive(Clone, Debug, PartialEq)]
pub struct MatchingPursuitResult {
    /// Extracted atoms in selection order (after any pruning when refit is enabled).
    pub atoms: Vec<PlacedAtom>,
    /// Total squared L2 energy of the input signal (`∑ x[n]^2`).
    pub input_energy: f64,
    /// Remaining squared L2 energy of the residual after extraction (`∑ r[n]^2`).
    pub residual_energy: f64,
    /// Ratio `residual_energy / input_energy` (`0.0` when input is empty or silent).
    pub residual_energy_ratio: f64,
    /// Number of greedy atom-extraction iterations completed.
    pub iterations: usize,
}

impl MatchingPursuitResult {
    /// Returns the reconstruction SNR in dB (`10 * log10(input_energy / residual_energy)`),
    /// or `None` when `input_energy <= 0.0` or `residual_energy <= 0.0`.
    pub fn snr_db(&self) -> Option<f64> {
        if self.input_energy > 0.0 && self.residual_energy > 0.0 {
            Some(10.0 * (self.input_energy / self.residual_energy).log10())
        } else {
            None
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AnalysisError {
    UnsupportedChannelCount,
    EmptyDictionary,
    InvalidThreshold,
    InvalidPruneThreshold,
    InvalidFrequencyGrid,
    InvalidDampingGrid,
    InvalidSigmaGrid,
    InvalidRatioGrid,
    InvalidSupportSigmas,
    InvalidStartFrameHop,
    InvalidAtomFrames,
    DampedSine(DampedSineError),
    Render(RenderError),
    NonFinite,
    Allocation,
}

impl core::fmt::Display for AnalysisError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for AnalysisError {}

/// Closed-form 2×2 Gram matrix `(G_ss, G_cc, G_sc)` for the damped sine/cosine
/// basis `{e^{-αt} sin(2πft), e^{-αt} cos(2πft)}` over `len` frames in `O(1)`.
fn gram_damped_sine(
    frequency_hz: f64,
    damping_rate_per_second: f64,
    len: usize,
    rate: f64,
) -> (f64, f64, f64) {
    if len == 0 {
        return (0.0, 0.0, 0.0);
    }
    let lf = len as f64;
    let two_alpha_dt = 2.0 * damping_rate_per_second / rate;
    let rho = (-two_alpha_dt).exp();

    let s0 = if two_alpha_dt < 1e-12 {
        lf
    } else {
        let one_minus_rho = -(-two_alpha_dt).exp_m1();
        let one_minus_rho_l = -(-two_alpha_dt * lf).exp_m1();
        one_minus_rho_l / one_minus_rho
    };

    let two_omega = core::f64::consts::TAU * (2.0 * frequency_hz / rate).rem_euclid(1.0);
    let (sin_2w, cos_2w) = two_omega.sin_cos();
    let zr = rho * cos_2w;
    let zi = rho * sin_2w;
    let den_re = 1.0 - zr;
    let den_im = -zi;
    let den_mag2 = den_re * den_re + den_im * den_im;

    let (s2_re, s2_im) = if den_mag2 < 1e-24 {
        (lf, 0.0)
    } else {
        let rho_l = (-two_alpha_dt * lf).exp();
        let angle_l = core::f64::consts::TAU * (2.0 * frequency_hz * lf / rate).rem_euclid(1.0);
        let (sin_l, cos_l) = angle_l.sin_cos();
        let num_re = 1.0 - rho_l * cos_l;
        let num_im = -rho_l * sin_l;
        (
            (num_re * den_re + num_im * den_im) / den_mag2,
            (num_im * den_re - num_re * den_im) / den_mag2,
        )
    };

    (0.5 * (s0 - s2_re), 0.5 * (s0 + s2_re), 0.5 * s2_im)
}

/// Solves the 2×2 normal equations for projecting a residual onto
/// `span{decay * sin(2πft), decay * cos(2πft)}`.
///
/// Returns `(amplitude, phase_cycles, energy_reduction)` when the projection
/// yields a finite positive energy reduction.
pub(crate) fn solve_sin_cos_projection(
    ps: f64,
    pc: f64,
    g_ss: f64,
    g_cc: f64,
    g_sc: f64,
) -> Option<(f64, f64, f64)> {
    let trace = g_ss + g_cc;
    if !trace.is_finite() || trace <= 0.0 {
        return None;
    }

    let det = g_ss * g_cc - g_sc * g_sc;
    let (cs, cc) = if det > 1e-24 * trace * trace {
        ((g_cc * ps - g_sc * pc) / det, (g_ss * pc - g_sc * ps) / det)
    } else if g_cc >= g_ss && g_cc > 0.0 {
        (0.0, pc / g_cc)
    } else if g_ss > 0.0 {
        (ps / g_ss, 0.0)
    } else {
        return None;
    };

    if !cs.is_finite() || !cc.is_finite() {
        return None;
    }

    let energy_reduction = cs * ps + cc * pc;
    if !energy_reduction.is_finite() || energy_reduction <= 0.0 {
        return None;
    }

    let amplitude = cs.hypot(cc);
    if !amplitude.is_finite() || amplitude <= 0.0 {
        return None;
    }

    let phase_cycles = (cc.atan2(cs) / core::f64::consts::TAU).rem_euclid(1.0);
    if !phase_cycles.is_finite() {
        return None;
    }

    Some((amplitude, phase_cycles, energy_reduction))
}

/// Evaluates the exact least-squares `(amplitude, phase_cycles, energy_reduction)`
/// projection of a single `DampedSine` candidate onto `residual`.
///
/// Useful for implementing custom [`DampedSineRefiner`] local optimizers.
pub fn project_damped_sine(
    residual: &[f64],
    sample_rate: SampleRate,
    start_frame: u64,
    frames: FrameCount,
    frequency_hz: f64,
    damping_rate_per_second: f64,
) -> Option<DampedSineCandidate> {
    let rate = sample_rate.get() as f64;
    if !frequency_hz.is_finite()
        || frequency_hz < 0.0
        || frequency_hz >= rate / 2.0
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
    let slice = &residual[start..start + len];

    // Fast complex-step recurrence (periodic exact resync every 1024 frames)
    // paired with closed-form O(1) Gram matrix.
    let decay_step = (-damping_rate_per_second / rate).exp();
    let omega = core::f64::consts::TAU * (frequency_hz / rate);
    let (step_sin, step_cos) = omega.sin_cos();
    let lr = decay_step * step_cos;
    let li = decay_step * step_sin;

    let mut ps = 0.0_f64;
    let mut pc = 0.0_f64;
    let mut c = 1.0_f64;
    let mut s = 0.0_f64;

    for (m, &r) in slice.iter().enumerate() {
        if m != 0 && (m & 1023) == 0 {
            let t = m as f64 / rate;
            let decay = (-damping_rate_per_second * t).exp();
            if decay < 1e-12 {
                break;
            }
            let angle = core::f64::consts::TAU * (frequency_hz * t).rem_euclid(1.0);
            let (sin_v, cos_v) = angle.sin_cos();
            c = decay * cos_v;
            s = decay * sin_v;
        }
        ps += r * s;
        pc += r * c;
        let next_c = c * lr - s * li;
        let next_s = c * li + s * lr;
        c = next_c;
        s = next_s;
    }

    let (g_ss, g_cc, g_sc) = gram_damped_sine(frequency_hz, damping_rate_per_second, len, rate);
    let (amplitude, phase_cycles, energy_reduction) =
        solve_sin_cos_projection(ps, pc, g_ss, g_cc, g_sc)?;

    Some(DampedSineCandidate {
        start_frame,
        frames: FrameCount::new(len as u64),
        frequency_hz,
        damping_rate_per_second,
        amplitude,
        phase_cycles,
        energy_reduction,
    })
}

pub(crate) fn build_axis_values(
    min: f64,
    max: f64,
    steps: usize,
    spacing: GridSpacing,
    upper_exclusive: Option<f64>,
    err: AnalysisError,
) -> Result<Vec<f64>, AnalysisError> {
    if steps == 0 || !min.is_finite() || !max.is_finite() || min < 0.0 || min > max {
        return Err(err);
    }
    if let Some(limit) = upper_exclusive {
        if max >= limit {
            return Err(err);
        }
    }
    if spacing == GridSpacing::Logarithmic && min <= 0.0 {
        return Err(err);
    }

    let mut values = Vec::new();
    values
        .try_reserve_exact(steps)
        .map_err(|_| AnalysisError::Allocation)?;

    if steps == 1 {
        values.push(min);
        return Ok(values);
    }

    let denom = (steps - 1) as f64;
    for i in 0..steps {
        let v = if i == 0 {
            min
        } else if i == steps - 1 {
            max
        } else {
            let t = i as f64 / denom;
            match spacing {
                GridSpacing::Linear => min + (max - min) * t,
                GridSpacing::Logarithmic => min * (max / min).powf(t),
            }
        };
        if !v.is_finite() {
            return Err(err);
        }
        values.push(v);
    }
    Ok(values)
}

/// Searches all candidate `(start_frame, frequency, damping)` points on `residual`
/// in `O(F * D * N)` time using exact backward complex recurrence and `O(1)`
/// closed-form Gram matrices.
#[allow(clippy::too_many_arguments)]
pub(crate) fn search_damped_sine_grid(
    residual: &[f64],
    rate: f64,
    frequencies: &[f64],
    dampings: &[f64],
    hop: usize,
    max_template_len: usize,
    z_re: &mut [f64],
    z_im: &mut [f64],
) -> Option<DampedSineCandidate> {
    let total_frames = residual.len();
    let full_length = max_template_len >= total_frames;
    let mut best: Option<DampedSineCandidate> = None;

    for &freq in frequencies {
        let omega = core::f64::consts::TAU * (freq / rate);
        let (step_sin, step_cos) = omega.sin_cos();

        for &damping in dampings {
            let decay_step = (-damping / rate).exp();
            let lr = decay_step * step_cos;
            let li = decay_step * step_sin;

            if full_length {
                let mut re = 0.0_f64;
                let mut im = 0.0_f64;
                // Walk chunks of `hop` frames backward so `(re, im)` after each chunk
                // equals the exact inner product `(p_c, p_s)` at `chunk_start`.
                let mut chunk_end = total_frames;
                while chunk_end > 0 {
                    let chunk_start = ((chunk_end - 1) / hop) * hop;
                    for &x in residual[chunk_start..chunk_end].iter().rev() {
                        let next_re = x + re * lr - im * li;
                        let next_im = re * li + im * lr;
                        re = next_re;
                        im = next_im;
                    }
                    let len = total_frames - chunk_start;
                    let (g_ss, g_cc, g_sc) = gram_damped_sine(freq, damping, len, rate);
                    if let Some((amplitude, phase_cycles, energy_reduction)) =
                        solve_sin_cos_projection(im, re, g_ss, g_cc, g_sc)
                    {
                        if best.is_none_or(|b| {
                            energy_reduction > b.energy_reduction
                                || (energy_reduction == b.energy_reduction
                                    && (chunk_start as u64) < b.start_frame)
                        }) {
                            best = Some(DampedSineCandidate {
                                start_frame: chunk_start as u64,
                                frames: FrameCount::new(len as u64),
                                frequency_hz: freq,
                                damping_rate_per_second: damping,
                                amplitude,
                                phase_cycles,
                                energy_reduction,
                            });
                        }
                    }
                    chunk_end = chunk_start;
                }
            } else {
                // Compute full suffix recurrence once, then subtract shifted suffix for finite `L`.
                let mut re = 0.0_f64;
                let mut im = 0.0_f64;
                for idx in (0..total_frames).rev() {
                    let next_re = residual[idx] + re * lr - im * li;
                    let next_im = re * li + im * lr;
                    re = next_re;
                    im = next_im;
                    z_re[idx] = re;
                    z_im[idx] = im;
                }

                let len_f = max_template_len as f64;
                let decay_l = (-damping * len_f / rate).exp();
                let angle_l = core::f64::consts::TAU * (freq * len_f / rate).rem_euclid(1.0);
                let (sin_l, cos_l) = angle_l.sin_cos();
                let pow_re = decay_l * cos_l;
                let pow_im = decay_l * sin_l;
                let gram_full = gram_damped_sine(freq, damping, max_template_len, rate);

                let mut start = 0_usize;
                while start < total_frames {
                    let (pc, ps, len, (g_ss, g_cc, g_sc)) =
                        if start + max_template_len < total_frames {
                            let end = start + max_template_len;
                            let pc = z_re[start] - (pow_re * z_re[end] - pow_im * z_im[end]);
                            let ps = z_im[start] - (pow_re * z_im[end] + pow_im * z_re[end]);
                            (pc, ps, max_template_len, gram_full)
                        } else {
                            let len = total_frames - start;
                            (
                                z_re[start],
                                z_im[start],
                                len,
                                gram_damped_sine(freq, damping, len, rate),
                            )
                        };

                    if let Some((amplitude, phase_cycles, energy_reduction)) =
                        solve_sin_cos_projection(ps, pc, g_ss, g_cc, g_sc)
                    {
                        if best.is_none_or(|b| energy_reduction > b.energy_reduction) {
                            best = Some(DampedSineCandidate {
                                start_frame: start as u64,
                                frames: FrameCount::new(len as u64),
                                frequency_hz: freq,
                                damping_rate_per_second: damping,
                                amplitude,
                                phase_cycles,
                                energy_reduction,
                            });
                        }
                    }

                    match start.checked_add(hop) {
                        Some(next) => start = next,
                        None => break,
                    }
                }
            }
        }
    }

    best
}

/// Fixed geometry of a selected `DampedSine` atom (frequency, damping, start, length).
#[derive(Clone, Copy, Debug)]
struct SelectedAtomGeometry {
    start_frame: u64,
    frames: FrameCount,
    frequency_hz: f64,
    damping_rate_per_second: f64,
}

/// Precomputed sine/cosine basis pair for one selected atom on `[start..start + len)`.
struct AtomBasis {
    start: usize,
    sin_basis: Vec<f64>,
    cos_basis: Vec<f64>,
}

impl AtomBasis {
    fn build(
        geom: SelectedAtomGeometry,
        total_frames: usize,
        rate: f64,
    ) -> Result<Self, AnalysisError> {
        let start = usize::try_from(geom.start_frame).map_err(|_| AnalysisError::Allocation)?;
        let req_len = usize::try_from(geom.frames.get()).map_err(|_| AnalysisError::Allocation)?;
        let len = if start >= total_frames {
            0
        } else {
            req_len.min(total_frames - start)
        };
        let mut sin_basis = Vec::new();
        sin_basis
            .try_reserve_exact(len)
            .map_err(|_| AnalysisError::Allocation)?;
        let mut cos_basis = Vec::new();
        cos_basis
            .try_reserve_exact(len)
            .map_err(|_| AnalysisError::Allocation)?;

        for m in 0..len {
            let t = m as f64 / rate;
            let decay = (-geom.damping_rate_per_second * t).exp();
            let angle = core::f64::consts::TAU * (geom.frequency_hz * t).rem_euclid(1.0);
            let (s, c) = angle.sin_cos();
            sin_basis.push(decay * s);
            cos_basis.push(decay * c);
        }
        Ok(Self {
            start,
            sin_basis,
            cos_basis,
        })
    }

    fn end(&self) -> usize {
        self.start + self.sin_basis.len()
    }
}

pub(crate) fn dot_basis(a_start: usize, a: &[f64], b_start: usize, b: &[f64]) -> f64 {
    let lo = a_start.max(b_start);
    let hi = (a_start + a.len()).min(b_start + b.len());
    if lo >= hi {
        return 0.0;
    }
    let mut sum = 0.0_f64;
    for (&x, &y) in a[lo - a_start..hi - a_start]
        .iter()
        .zip(&b[lo - b_start..hi - b_start])
    {
        sum += x * y;
    }
    sum
}

/// Solves a dense `m × m` linear system `A x = b` via Gaussian elimination with
/// partial pivoting. Returns `None` if singular or non-finite.
pub(crate) fn solve_linear_system(mut a: Vec<f64>, mut b: Vec<f64>, m: usize) -> Option<Vec<f64>> {
    for col in 0..m {
        let mut pivot_row = col;
        let mut pivot_abs = a[col * m + col].abs();
        for row in (col + 1)..m {
            let v = a[row * m + col].abs();
            if v > pivot_abs {
                pivot_abs = v;
                pivot_row = row;
            }
        }
        if !pivot_abs.is_finite() || pivot_abs <= 1e-18 {
            return None;
        }
        if pivot_row != col {
            for k in col..m {
                a.swap(col * m + k, pivot_row * m + k);
            }
            b.swap(col, pivot_row);
        }

        let pivot = a[col * m + col];
        for row in (col + 1)..m {
            let factor = a[row * m + col] / pivot;
            a[row * m + col] = 0.0;
            for k in (col + 1)..m {
                a[row * m + k] -= factor * a[col * m + k];
            }
            b[row] -= factor * b[col];
        }
    }

    let mut x = vec![0.0_f64; m];
    for row in (0..m).rev() {
        let mut rhs = b[row];
        for k in (row + 1)..m {
            rhs -= a[row * m + k] * x[k];
        }
        let val = rhs / a[row * m + row];
        if !val.is_finite() {
            return None;
        }
        x[row] = val;
    }
    Some(x)
}

/// Solves joint least-squares `(amplitude, phase_cycles)` across all selected
/// atoms, returning `Vec<(f64, f64)>` (one `(amplitude, phase_cycles)` per atom).
fn solve_joint_amplitudes_and_phases(
    input: &[f64],
    bases: &[AtomBasis],
) -> Result<Option<Vec<(f64, f64)>>, AnalysisError> {
    let k = bases.len();
    let full_dim = 2 * k;
    let mut gram = vec![0.0_f64; full_dim * full_dim];
    let mut rhs = vec![0.0_f64; full_dim];

    for i in 0..k {
        let bi = &bases[i];
        let end_i = bi.end();
        let mut ps = 0.0_f64;
        let mut pc = 0.0_f64;
        for ((&x, &s), &c) in input[bi.start..end_i]
            .iter()
            .zip(&bi.sin_basis)
            .zip(&bi.cos_basis)
        {
            ps += x * s;
            pc += x * c;
        }
        rhs[2 * i] = ps;
        rhs[2 * i + 1] = pc;

        for j in i..k {
            let bj = &bases[j];
            let ss = dot_basis(bi.start, &bi.sin_basis, bj.start, &bj.sin_basis);
            let sc = dot_basis(bi.start, &bi.sin_basis, bj.start, &bj.cos_basis);
            let cs = if i == j {
                sc
            } else {
                dot_basis(bi.start, &bi.cos_basis, bj.start, &bj.sin_basis)
            };
            let cc = dot_basis(bi.start, &bi.cos_basis, bj.start, &bj.cos_basis);

            gram[(2 * i) * full_dim + (2 * j)] = ss;
            gram[(2 * i) * full_dim + (2 * j + 1)] = sc;
            gram[(2 * i + 1) * full_dim + (2 * j)] = cs;
            gram[(2 * i + 1) * full_dim + (2 * j + 1)] = cc;
            if i != j {
                gram[(2 * j) * full_dim + (2 * i)] = ss;
                gram[(2 * j + 1) * full_dim + (2 * i)] = sc;
                gram[(2 * j) * full_dim + (2 * i + 1)] = cs;
                gram[(2 * j + 1) * full_dim + (2 * i + 1)] = cc;
            }
        }
    }

    // Filter out identically zero basis columns (e.g., sin basis at f = 0 Hz).
    let active_cols: Vec<usize> = (0..full_dim)
        .filter(|&col| gram[col * full_dim + col] > 1e-24)
        .collect();
    let m = active_cols.len();
    if m == 0 {
        return Ok(Some(vec![(0.0, 0.0); k]));
    }

    let mut red_a = vec![0.0_f64; m * m];
    let mut red_b = vec![0.0_f64; m];
    for (r_idx, &orig_r) in active_cols.iter().enumerate() {
        red_b[r_idx] = rhs[orig_r];
        for (c_idx, &orig_c) in active_cols.iter().enumerate() {
            red_a[r_idx * m + c_idx] = gram[orig_r * full_dim + orig_c];
        }
    }

    let Some(sol_red) = solve_linear_system(red_a, red_b, m) else {
        return Ok(None);
    };

    let mut w = vec![0.0_f64; full_dim];
    for (&orig_idx, &val) in active_cols.iter().zip(&sol_red) {
        w[orig_idx] = val;
    }

    let mut out = Vec::with_capacity(k);
    for i in 0..k {
        let cs = w[2 * i];
        let cc = w[2 * i + 1];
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
    }
    Ok(Some(out))
}

/// Recomputes residual `input - ∑ render(atom)` and its exact squared energy.
fn recompute_residual_from_atoms(
    input: &[f64],
    atoms: &[PlacedAtom],
    residual: &mut [f64],
) -> Result<f64, AnalysisError> {
    residual.copy_from_slice(input);
    let total_frames = input.len();
    for placed in atoms {
        let Atom::DampedSine(spec) = placed.atom else {
            continue;
        };
        let buf = damped_sine(spec).map_err(AnalysisError::DampedSine)?;
        let ch = buf.channel(0).ok_or(AnalysisError::Allocation)?;
        let start = usize::try_from(placed.start_frame).map_err(|_| AnalysisError::Allocation)?;
        if start >= total_frames {
            continue;
        }
        let copy_len = ch.len().min(total_frames - start);
        for (r, &s) in residual[start..start + copy_len]
            .iter_mut()
            .zip(&ch[..copy_len])
        {
            *r -= s.to_f64();
        }
    }
    let energy: f64 = residual.iter().map(|&v| v * v).sum();
    Ok(energy)
}

fn validate_config(
    sample_rate: SampleRate,
    config: &MatchingPursuitConfig,
) -> Result<(Vec<f64>, Vec<f64>, usize, usize), AnalysisError> {
    if !config.residual_energy_ratio_threshold.is_finite()
        || !(0.0..=1.0).contains(&config.residual_energy_ratio_threshold)
    {
        return Err(AnalysisError::InvalidThreshold);
    }
    if !config.prune_amplitude_threshold.is_finite() || config.prune_amplitude_threshold < 0.0 {
        return Err(AnalysisError::InvalidPruneThreshold);
    }

    let nyquist = sample_rate.get() as f64 / 2.0;
    let frequencies = build_axis_values(
        config.grid.frequency_min_hz,
        config.grid.frequency_max_hz,
        config.grid.frequency_steps,
        config.grid.frequency_spacing,
        Some(nyquist),
        AnalysisError::InvalidFrequencyGrid,
    )?;
    let dampings = build_axis_values(
        config.grid.damping_min_per_second,
        config.grid.damping_max_per_second,
        config.grid.damping_steps,
        config.grid.damping_spacing,
        None,
        AnalysisError::InvalidDampingGrid,
    )?;

    if config.grid.start_frame_hop == 0 {
        return Err(AnalysisError::InvalidStartFrameHop);
    }
    let hop = usize::try_from(config.grid.start_frame_hop)
        .map_err(|_| AnalysisError::InvalidStartFrameHop)?;

    if config.grid.atom_frames.get() == 0 {
        return Err(AnalysisError::InvalidAtomFrames);
    }
    let atom_frames = usize::try_from(config.grid.atom_frames.get())
        .map_err(|_| AnalysisError::InvalidAtomFrames)?;

    Ok((frequencies, dampings, hop, atom_frames))
}

struct SubtractionEval {
    rendered: AudioBuffer,
    start: usize,
    copy_len: usize,
    old_slice_energy: f64,
    new_slice_energy: f64,
}

/// Evaluates the actual post-subtraction energy delta for one `DampedSineSpec`
/// quantized to Q4.28.
fn candidate_post_subtraction_energy(
    residual: &[f64],
    start_frame: u64,
    spec: DampedSineSpec,
) -> Result<Option<SubtractionEval>, AnalysisError> {
    let rendered = damped_sine(spec).map_err(AnalysisError::DampedSine)?;
    let rendered_ch = rendered.channel(0).ok_or(AnalysisError::Allocation)?;
    let start = usize::try_from(start_frame).map_err(|_| AnalysisError::Allocation)?;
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
    Ok(Some(SubtractionEval {
        rendered,
        start,
        copy_len,
        old_slice_energy,
        new_slice_energy,
    }))
}

/// Runs greedy Matching Pursuit over a coarse `DampedSine` dictionary using
/// exact 2D least-squares `(amplitude, phase_cycles)` projection and no local
/// continuous refinement.
pub fn matching_pursuit_damped_sine(
    input: &AudioBuffer,
    sample_rate: SampleRate,
    config: &MatchingPursuitConfig,
) -> Result<MatchingPursuitResult, AnalysisError> {
    matching_pursuit_damped_sine_with_refiner(input, sample_rate, config, &NoopRefiner)
}

/// Runs Matching Pursuit over a `DampedSine` dictionary, calling `refiner` on
/// each iteration's winning grid candidate and optionally performing OMP-style
/// joint amplitude/phase refit + pruning when `config.refit_amplitudes` is
/// `true`.
pub fn matching_pursuit_damped_sine_with_refiner<R: DampedSineRefiner>(
    input: &AudioBuffer,
    sample_rate: SampleRate,
    config: &MatchingPursuitConfig,
    refiner: &R,
) -> Result<MatchingPursuitResult, AnalysisError> {
    if input.channel_count() != 1 {
        return Err(AnalysisError::UnsupportedChannelCount);
    }

    let (frequencies, dampings, hop, atom_frames) = validate_config(sample_rate, config)?;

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
    for &sample in channel {
        let v = sample.to_f64();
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

    let mut residual = input_f64.clone();
    let rate = sample_rate.get() as f64;
    let max_template_len = atom_frames.min(total_frames);

    // Scratch buffers only needed when `atom_frames < total_frames`.
    let (mut z_re, mut z_im) = if max_template_len < total_frames {
        let mut zr = Vec::new();
        zr.try_reserve_exact(total_frames)
            .map_err(|_| AnalysisError::Allocation)?;
        zr.resize(total_frames, 0.0);
        let mut zi = Vec::new();
        zi.try_reserve_exact(total_frames)
            .map_err(|_| AnalysisError::Allocation)?;
        zi.resize(total_frames, 0.0);
        (zr, zi)
    } else {
        (Vec::new(), Vec::new())
    };

    let mut atoms: Vec<PlacedAtom> = Vec::new();
    let mut geometries: Vec<SelectedAtomGeometry> = Vec::new();
    let mut bases: Vec<AtomBasis> = Vec::new();
    let mut residual_energy = input_energy;
    let mut iterations = 0_usize;

    while atoms.len() < config.max_atoms && iterations < config.max_atoms.saturating_mul(4).max(1) {
        if residual_energy / input_energy <= config.residual_energy_ratio_threshold {
            break;
        }

        let Some(grid_winner) = search_damped_sine_grid(
            &residual,
            rate,
            &frequencies,
            &dampings,
            hop,
            max_template_len,
            &mut z_re,
            &mut z_im,
        ) else {
            break;
        };

        let refined = refiner.refine(&residual, sample_rate, grid_winner);

        // Guard against any refinement regression on the actual quantized residual:
        // compare refined vs grid_winner and keep whichever achieves lower residual energy.
        let refined_spec = refined.to_spec(sample_rate)?;
        let grid_spec = grid_winner.to_spec(sample_rate)?;
        let refined_eval =
            candidate_post_subtraction_energy(&residual, refined.start_frame, refined_spec)?;
        let grid_eval =
            candidate_post_subtraction_energy(&residual, grid_winner.start_frame, grid_spec)?;

        let (chosen_cand, chosen_spec, chosen_eval) = match (refined_eval, grid_eval) {
            (Some(re), Some(ge)) => {
                let r_delta = re.old_slice_energy - re.new_slice_energy;
                let g_delta = ge.old_slice_energy - ge.new_slice_energy;
                if r_delta >= g_delta {
                    (refined, refined_spec, re)
                } else {
                    (grid_winner, grid_spec, ge)
                }
            }
            (Some(re), None) => (refined, refined_spec, re),
            (None, Some(ge)) => (grid_winner, grid_spec, ge),
            (None, None) => break,
        };
        let SubtractionEval {
            rendered: chosen_buf,
            start,
            copy_len,
            old_slice_energy: old_e,
            new_slice_energy: new_e,
        } = chosen_eval;

        if new_e >= old_e {
            break;
        }

        if !config.refit_amplitudes {
            let rendered_ch = chosen_buf.channel(0).ok_or(AnalysisError::Allocation)?;
            for (r, &a) in residual[start..start + copy_len]
                .iter_mut()
                .zip(&rendered_ch[..copy_len])
            {
                *r -= a.to_f64();
            }
            residual_energy = (residual_energy - old_e + new_e).max(0.0);
            atoms.push(PlacedAtom {
                start_frame: chosen_cand.start_frame,
                atom: Atom::DampedSine(chosen_spec),
            });
            iterations += 1;
            continue;
        }

        // OMP-style joint least-squares amplitude/phase refit + pruning.
        let new_geom = SelectedAtomGeometry {
            start_frame: chosen_cand.start_frame,
            frames: chosen_cand.frames,
            frequency_hz: chosen_cand.frequency_hz,
            damping_rate_per_second: chosen_cand.damping_rate_per_second,
        };
        let new_basis = AtomBasis::build(new_geom, total_frames, rate)?;
        geometries.push(new_geom);
        bases.push(new_basis);

        let mut refit_succeeded = false;
        if let Some(params) = solve_joint_amplitudes_and_phases(&input_f64, &bases)? {
            // Identify atoms surviving the pruning threshold.
            let mut keep_indices = Vec::with_capacity(geometries.len());
            for (idx, &(amp, _)) in params.iter().enumerate() {
                let quant_amp = Sample::from_f64(amp).ok_or(AnalysisError::NonFinite)?;
                if amp > config.prune_amplitude_threshold && quant_amp != Sample::SILENCE {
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
                    pruned_bases.push(AtomBasis::build(geometries[idx], total_frames, rate)?);
                }
                let re_solved = solve_joint_amplitudes_and_phases(&input_f64, &pruned_bases)?;
                (pruned_geoms, Some(pruned_bases), re_solved)
            };

            if let Some(solved) = final_params {
                let mut candidate_atoms = Vec::with_capacity(final_geoms.len());
                for (geom, (amp, phase)) in final_geoms.iter().zip(solved) {
                    let amplitude = Sample::from_f64(amp).ok_or(AnalysisError::NonFinite)?;
                    candidate_atoms.push(PlacedAtom {
                        start_frame: geom.start_frame,
                        atom: Atom::DampedSine(DampedSineSpec {
                            frequency_hz: geom.frequency_hz,
                            damping_rate_per_second: geom.damping_rate_per_second,
                            amplitude,
                            phase_cycles: phase,
                            frames: geom.frames,
                            sample_rate,
                        }),
                    });
                }
                let mut trial_residual = vec![0.0_f64; total_frames];
                let trial_energy = recompute_residual_from_atoms(
                    &input_f64,
                    &candidate_atoms,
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
            // Fall back to greedy single-atom subtraction if joint refit was singular or did not improve.
            let rendered_ch = chosen_buf.channel(0).ok_or(AnalysisError::Allocation)?;
            for (r, &a) in residual[start..start + copy_len]
                .iter_mut()
                .zip(&rendered_ch[..copy_len])
            {
                *r -= a.to_f64();
            }
            residual_energy = (residual_energy - old_e + new_e).max(0.0);
            atoms.push(PlacedAtom {
                start_frame: chosen_cand.start_frame,
                atom: Atom::DampedSine(chosen_spec),
            });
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
