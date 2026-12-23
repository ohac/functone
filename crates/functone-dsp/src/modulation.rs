//! Shared validation and deterministic sine-LFO calculations.

use functone_core::SampleRate;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ModulationError {
    InvalidRate,
    InvalidDepth,
    InvalidPhase,
    UnsupportedChannels,
    NonFinite,
    Allocation,
}

impl core::fmt::Display for ModulationError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for ModulationError {}

pub fn validate_modulation_parameters(
    rate_hz: f64,
    depth: f64,
    phase_cycles: f64,
    rate: SampleRate,
) -> Result<(), ModulationError> {
    if !rate_hz.is_finite() || rate_hz < 0.0 || rate_hz >= f64::from(rate.get()) * 0.5 {
        return Err(ModulationError::InvalidRate);
    }
    if !depth.is_finite() || !(0.0..=1.0).contains(&depth) {
        return Err(ModulationError::InvalidDepth);
    }
    if !phase_cycles.is_finite() {
        return Err(ModulationError::InvalidPhase);
    }
    Ok(())
}

pub(crate) fn sine(frame: usize, rate_hz: f64, phase_cycles: f64, rate: SampleRate) -> f64 {
    let phase = (phase_cycles.rem_euclid(1.0) + rate_hz * (frame as f64 / f64::from(rate.get())))
        .rem_euclid(1.0);
    (core::f64::consts::TAU * phase).sin()
}
