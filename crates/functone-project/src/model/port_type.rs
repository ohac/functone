//! Project signal port types, independent of Runtime signal types.
//!
//! ```
//! use functone_project::model::{AnalysisKind, PortType};
//! use std::str::FromStr;
//!
//! let kind = AnalysisKind::from_str("spectrum").unwrap();
//! let port = PortType::Analysis(kind);
//! assert_eq!(port.kind_name(), "analysis");
//! assert_eq!(port.analysis_kind(), Some(AnalysisKind::Spectrum));
//! assert_eq!(port, PortType::Analysis(AnalysisKind::Spectrum));
//! ```

use core::fmt;
use core::str::FromStr;

/// A concrete Analysis subtype in the Project Format.
///
/// This is a Project Model vocabulary, intentionally separate from the
/// Runtime's analysis type. Operation-specific subsets belong to the
/// Operation Catalog.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AnalysisKind {
    /// Peak measurements.
    Peaks,
    /// Signal level measurements.
    Levels,
    /// Waveform reduction data.
    Waveform,
    /// Frequency spectrum data.
    Spectrum,
    /// Time-frequency spectrogram data.
    Spectrogram,
    /// Estimated noise floor.
    NoiseFloor,
    /// Estimated dynamic range.
    DynamicRange,
    /// Loudness measurements.
    Loudness,
    /// Peak-normalization result data.
    PeakNormalization,
}

impl AnalysisKind {
    /// All Analysis subtypes in the Project Format vocabulary.
    ///
    /// This list's order is not a persistent identifier or serialization order.
    pub const ALL: [Self; 9] = [
        Self::Peaks,
        Self::Levels,
        Self::Waveform,
        Self::Spectrum,
        Self::Spectrogram,
        Self::NoiseFloor,
        Self::DynamicRange,
        Self::Loudness,
        Self::PeakNormalization,
    ];

    /// The exact Project Format name for this Analysis subtype.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Peaks => "peaks",
            Self::Levels => "levels",
            Self::Waveform => "waveform",
            Self::Spectrum => "spectrum",
            Self::Spectrogram => "spectrogram",
            Self::NoiseFloor => "noise_floor",
            Self::DynamicRange => "dynamic_range",
            Self::Loudness => "loudness",
            Self::PeakNormalization => "peak_normalization",
        }
    }
}

impl fmt::Display for AnalysisKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for AnalysisKind {
    type Err = AnalysisKindError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::ALL
            .into_iter()
            .find(|kind| kind.as_str() == value)
            .ok_or(AnalysisKindError)
    }
}

/// An error returned when a string is not an exact Project Analysis name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AnalysisKindError;

impl fmt::Display for AnalysisKindError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("unknown Analysis kind name")
    }
}

impl std::error::Error for AnalysisKindError {}

/// A concrete signal kind carried by an individual Project Port.
///
/// Port compatibility is exact equality. This type does not encode
/// conditional port resolution, channel layout, Control units, or any other
/// signal attributes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PortType {
    /// Audio signal, with channel constraints defined elsewhere.
    Audio,
    /// Scalar Control signal, without a unit in its type identity.
    Control,
    /// Analysis signal with its required concrete subtype.
    Analysis(AnalysisKind),
}

impl PortType {
    /// All eleven concrete Project Port Types.
    ///
    /// This list's order is not a persistent identifier or serialization order.
    pub const ALL: [Self; 11] = [
        Self::Audio,
        Self::Control,
        Self::Analysis(AnalysisKind::Peaks),
        Self::Analysis(AnalysisKind::Levels),
        Self::Analysis(AnalysisKind::Waveform),
        Self::Analysis(AnalysisKind::Spectrum),
        Self::Analysis(AnalysisKind::Spectrogram),
        Self::Analysis(AnalysisKind::NoiseFloor),
        Self::Analysis(AnalysisKind::DynamicRange),
        Self::Analysis(AnalysisKind::Loudness),
        Self::Analysis(AnalysisKind::PeakNormalization),
    ];

    /// Returns the Project Format `kind` name.
    pub const fn kind_name(&self) -> &'static str {
        match self {
            Self::Audio => "audio",
            Self::Control => "control",
            Self::Analysis(_) => "analysis",
        }
    }

    /// Returns the concrete Analysis subtype, if this is an Analysis Port.
    pub const fn analysis_kind(&self) -> Option<AnalysisKind> {
        match self {
            Self::Analysis(kind) => Some(*kind),
            Self::Audio | Self::Control => None,
        }
    }
}
