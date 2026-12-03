//! Simple structured Project built-in values.
//!
//! ```
//! use functone_project::model::{CompressorKnee, SamplerLoop, SamplerRange, SinePartial};
//! use functone_project::FiniteF64;
//!
//! let loop_mode = SamplerLoop::Forward {
//!     range: SamplerRange { start: 100, end: 500 },
//! };
//! let partial = SinePartial {
//!     frequency_hz: FiniteF64::new(440.0).unwrap(),
//!     amplitude: FiniteF64::new(0.5).unwrap(),
//!     phase_cycles: FiniteF64::new(0.0).unwrap(),
//! };
//! let knee = CompressorKnee::Soft {
//!     width_db: FiniteF64::new(6.0).unwrap(),
//! };
//! assert_eq!(loop_mode.kind_name(), "forward");
//! assert_eq!(partial.phase_cycles.to_bits(), 0);
//! assert_eq!(knee.kind_name(), "soft");
//! ```

use crate::types::FiniteF64;

/// A local half-open frame range inside a sampler's source buffer.
///
/// Bounds are retained as authored. Source-length and ordering checks belong
/// to later validation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SamplerRange {
    /// Inclusive local frame index.
    pub start: u64,
    /// Exclusive local frame index.
    pub end: u64,
}

/// A tagged sampler loop policy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SamplerLoop {
    /// Play once without looping.
    OneShot,
    /// Repeat the given source range forward.
    Forward { range: SamplerRange },
    /// Repeat the given source range forward and backward.
    PingPong { range: SamplerRange },
}

impl SamplerLoop {
    /// Returns the tagged Project Format name for this loop policy.
    pub const fn kind_name(&self) -> &'static str {
        match self {
            Self::OneShot => "one_shot",
            Self::Forward { .. } => "forward",
            Self::PingPong { .. } => "ping_pong",
        }
    }
}

/// One authored sine partial for an additive operation.
///
/// Values are finite but are otherwise retained exactly, including signed
/// zero and phases outside one cycle. Frequency, amplitude and phase checks
/// are operation-specific validation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SinePartial {
    /// Frequency in hertz.
    pub frequency_hz: FiniteF64,
    /// Linear amplitude.
    pub amplitude: FiniteF64,
    /// Phase in cycles.
    pub phase_cycles: FiniteF64,
}

/// A tagged compressor knee policy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CompressorKnee {
    /// A hard knee.
    Hard,
    /// A soft knee with an authored width in decibels.
    Soft { width_db: FiniteF64 },
}

impl CompressorKnee {
    /// Returns the tagged Project Format name for this knee policy.
    pub const fn kind_name(&self) -> &'static str {
        match self {
            Self::Hard => "hard",
            Self::Soft { .. } => "soft",
        }
    }
}
