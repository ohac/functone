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

use super::{BuiltinType, ControlDefinition, TimeRange};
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

/// One formant resonator authored for the `formant_synth` Operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormantSynthFormant {
    /// Formant center frequency in hertz.
    pub frequency_hz: FiniteF64,
    /// Resonator bandwidth in hertz.
    pub bandwidth_hz: FiniteF64,
    /// Linear resonator output gain.
    pub amplitude: FiniteF64,
}

/// One FormantSynth snapshot at a voice-local frame offset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormantSynthKeyframe {
    /// Decimal frame offset from the beginning of the source.
    pub at_frame: u64,
    /// Ordered Formants; the count must match all other keyframes.
    pub formants: Vec<FormantSynthFormant>,
}

/// A tagged compressor knee policy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CompressorKnee {
    /// A hard knee.
    Hard,
    /// A soft knee with an authored width in decibels.
    Soft { width_db: FiniteF64 },
}

/// A typed value for one of the Project's closed built-in parameter types.
///
/// The larger `ControlDefinition` and `TimeRange` payloads are boxed to keep
/// the common Builtin value layout smaller. The other values are stored
/// directly. This representation is an implementation detail and is not a
/// stable serialized or ABI layout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BuiltinValue {
    /// A Project-owned control signal definition.
    ControlDefinition(Box<ControlDefinition>),
    /// A local half-open source range.
    SamplerRange(SamplerRange),
    /// A sampler loop policy.
    SamplerLoop(SamplerLoop),
    /// One sine partial.
    SinePartial(SinePartial),
    /// One FormantSynth Formant.
    FormantSynthFormant(FormantSynthFormant),
    /// One FormantSynth keyframe.
    FormantSynthKeyframe(FormantSynthKeyframe),
    /// A compressor knee policy.
    CompressorKnee(CompressorKnee),
    /// A half-open Project time range.
    TimeRange(Box<TimeRange>),
}

impl BuiltinValue {
    /// Returns the closed built-in type represented by this value.
    pub const fn builtin_type(&self) -> BuiltinType {
        match self {
            Self::ControlDefinition(_) => BuiltinType::ControlDefinition,
            Self::SamplerRange(_) => BuiltinType::SamplerRange,
            Self::SamplerLoop(_) => BuiltinType::SamplerLoop,
            Self::SinePartial(_) => BuiltinType::SinePartial,
            Self::FormantSynthFormant(_) => BuiltinType::FormantSynthFormant,
            Self::FormantSynthKeyframe(_) => BuiltinType::FormantSynthKeyframe,
            Self::CompressorKnee(_) => BuiltinType::CompressorKnee,
            Self::TimeRange(_) => BuiltinType::TimeRange,
        }
    }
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
