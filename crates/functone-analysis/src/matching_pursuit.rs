//! Greedy Matching Pursuit decomposition over a `DampedSine` dictionary.

use crate::atom::{Atom, PlacedAtom};
use functone_core::{AudioBuffer, FrameCount, Sample, SampleRate};
use functone_dsp::{DampedSineError, DampedSineSpec, damped_sine};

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
/// The default [`NoopRefiner`] keeps the grid-search parameters unchanged.
/// Continuous local optimizers (for example over `(frequency_hz,
/// damping_rate_per_second)`) can implement this trait and call
/// [`project_damped_sine`] without modifying the greedy Matching Pursuit loop.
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

/// Result of a Matching Pursuit decomposition.
#[derive(Clone, Debug, PartialEq)]
pub struct MatchingPursuitResult {
    /// Extracted atoms in greedy selection order.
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
    InvalidThreshold,
    InvalidFrequencyGrid,
    InvalidDampingGrid,
    InvalidStartFrameHop,
    InvalidAtomFrames,
    DampedSine(DampedSineError),
    NonFinite,
    Allocation,
}

impl core::fmt::Display for AnalysisError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for AnalysisError {}

/// Solves the 2×2 normal equations for projecting a residual onto
/// `span{decay * sin(2πft), decay * cos(2πft)}`.
///
/// Returns `(amplitude, phase_cycles, energy_reduction)` when the projection
/// yields a finite positive energy reduction.
fn solve_sin_cos_projection(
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

    let mut ps = 0.0_f64;
    let mut pc = 0.0_f64;
    let mut g_ss = 0.0_f64;
    let mut g_cc = 0.0_f64;
    let mut g_sc = 0.0_f64;

    for (m, &r) in slice.iter().enumerate() {
        let t = m as f64 / rate;
        let decay = (-damping_rate_per_second * t).exp();
        let angle = core::f64::consts::TAU * (frequency_hz * t).rem_euclid(1.0);
        let (sin_v, cos_v) = angle.sin_cos();
        let s = decay * sin_v;
        let c = decay * cos_v;
        ps += r * s;
        pc += r * c;
        g_ss += s * s;
        g_cc += c * c;
        g_sc += s * c;
    }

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

fn build_axis_values(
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

struct DampedSineTemplate {
    frequency_hz: f64,
    damping_rate_per_second: f64,
    sin_basis: Vec<f64>,
    cos_basis: Vec<f64>,
    cum_ss: Vec<f64>,
    cum_cc: Vec<f64>,
    cum_sc: Vec<f64>,
}

impl DampedSineTemplate {
    fn build(
        frequency_hz: f64,
        damping_rate_per_second: f64,
        max_len: usize,
        rate: f64,
    ) -> Result<Self, AnalysisError> {
        let mut sin_basis = Vec::new();
        sin_basis
            .try_reserve_exact(max_len)
            .map_err(|_| AnalysisError::Allocation)?;
        let mut cos_basis = Vec::new();
        cos_basis
            .try_reserve_exact(max_len)
            .map_err(|_| AnalysisError::Allocation)?;
        let mut cum_ss = Vec::new();
        cum_ss
            .try_reserve_exact(max_len + 1)
            .map_err(|_| AnalysisError::Allocation)?;
        let mut cum_cc = Vec::new();
        cum_cc
            .try_reserve_exact(max_len + 1)
            .map_err(|_| AnalysisError::Allocation)?;
        let mut cum_sc = Vec::new();
        cum_sc
            .try_reserve_exact(max_len + 1)
            .map_err(|_| AnalysisError::Allocation)?;

        let mut ss = 0.0_f64;
        let mut cc = 0.0_f64;
        let mut sc = 0.0_f64;
        cum_ss.push(0.0);
        cum_cc.push(0.0);
        cum_sc.push(0.0);

        for m in 0..max_len {
            let t = m as f64 / rate;
            let decay = (-damping_rate_per_second * t).exp();
            let angle = core::f64::consts::TAU * (frequency_hz * t).rem_euclid(1.0);
            let (sin_v, cos_v) = angle.sin_cos();
            let s = decay * sin_v;
            let c = decay * cos_v;
            sin_basis.push(s);
            cos_basis.push(c);
            ss += s * s;
            cc += c * c;
            sc += s * c;
            cum_ss.push(ss);
            cum_cc.push(cc);
            cum_sc.push(sc);
        }

        Ok(Self {
            frequency_hz,
            damping_rate_per_second,
            sin_basis,
            cos_basis,
            cum_ss,
            cum_cc,
            cum_sc,
        })
    }

    fn project_slice(&self, start_frame: u64, slice: &[f64]) -> Option<DampedSineCandidate> {
        let len = slice.len();
        if len == 0 || len > self.sin_basis.len() {
            return None;
        }
        let mut ps = 0.0_f64;
        let mut pc = 0.0_f64;
        for ((&r, &s), &c) in slice
            .iter()
            .zip(&self.sin_basis[..len])
            .zip(&self.cos_basis[..len])
        {
            ps += r * s;
            pc += r * c;
        }
        let (amplitude, phase_cycles, energy_reduction) =
            solve_sin_cos_projection(ps, pc, self.cum_ss[len], self.cum_cc[len], self.cum_sc[len])?;
        Some(DampedSineCandidate {
            start_frame,
            frames: FrameCount::new(len as u64),
            frequency_hz: self.frequency_hz,
            damping_rate_per_second: self.damping_rate_per_second,
            amplitude,
            phase_cycles,
            energy_reduction,
        })
    }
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

/// Runs greedy Matching Pursuit over a coarse `DampedSine` dictionary, calling
/// `refiner` on each iteration's winning grid candidate before rendering and
/// subtracting it from the residual.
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
    let mut residual = Vec::new();
    residual
        .try_reserve_exact(total_frames)
        .map_err(|_| AnalysisError::Allocation)?;
    let mut input_energy = 0.0_f64;
    for &sample in channel {
        let v = sample.to_f64();
        input_energy += v * v;
        residual.push(v);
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
    let max_template_len = atom_frames.min(total_frames);
    let template_count = frequencies
        .len()
        .checked_mul(dampings.len())
        .ok_or(AnalysisError::Allocation)?;
    let mut templates = Vec::new();
    templates
        .try_reserve_exact(template_count)
        .map_err(|_| AnalysisError::Allocation)?;
    for &freq in &frequencies {
        for &damping in &dampings {
            templates.push(DampedSineTemplate::build(
                freq,
                damping,
                max_template_len,
                rate,
            )?);
        }
    }

    let mut atoms = Vec::new();
    let mut residual_energy = input_energy;
    let mut iterations = 0_usize;

    while atoms.len() < config.max_atoms {
        if residual_energy / input_energy <= config.residual_energy_ratio_threshold {
            break;
        }

        let mut best: Option<DampedSineCandidate> = None;
        let mut start = 0_usize;
        while start < total_frames {
            let len = max_template_len.min(total_frames - start);
            let slice = &residual[start..start + len];
            for template in &templates {
                if let Some(cand) = template.project_slice(start as u64, slice) {
                    if best.is_none_or(|b| cand.energy_reduction > b.energy_reduction) {
                        best = Some(cand);
                    }
                }
            }
            match start.checked_add(hop) {
                Some(next) => start = next,
                None => break,
            }
        }

        let Some(grid_winner) = best else {
            break;
        };

        let refined = refiner.refine(&residual, sample_rate, grid_winner);
        let spec = refined.to_spec(sample_rate)?;
        let rendered = damped_sine(spec).map_err(AnalysisError::DampedSine)?;
        let rendered_ch = rendered.channel(0).ok_or(AnalysisError::Allocation)?;

        let start = usize::try_from(refined.start_frame).map_err(|_| AnalysisError::Allocation)?;
        if start >= total_frames {
            break;
        }
        let copy_len = rendered_ch.len().min(total_frames - start);

        // Compute exact post-subtraction energy delta on the affected slice first.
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
        if new_slice_energy >= old_slice_energy {
            break;
        }

        for (r, &a) in residual[start..start + copy_len]
            .iter_mut()
            .zip(&rendered_ch[..copy_len])
        {
            *r -= a.to_f64();
        }
        residual_energy = (residual_energy - old_slice_energy + new_slice_energy).max(0.0);
        atoms.push(PlacedAtom {
            start_frame: refined.start_frame,
            atom: Atom::DampedSine(spec),
        });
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
