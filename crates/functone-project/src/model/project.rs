use super::{TempoMapId, TuningId};

/// Project Format version represented by this crate's Project Model.
///
/// The JSON `format_version` field remains required. This constant identifies
/// the model contract; it is not a mutable field on a Project value.
pub const PROJECT_FORMAT_VERSION: u32 = 1;

/// Optional human-facing Project metadata.
///
/// `None` and `Some(String::new())` are distinct states. Strings are retained
/// exactly as supplied, including whitespace, line breaks and Unicode form.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ProjectMetadata {
    pub name: Option<String>,
    pub description: Option<String>,
}

impl ProjectMetadata {
    /// Returns true only when both metadata fields are unspecified.
    pub fn is_empty(&self) -> bool {
        self.name.is_none() && self.description.is_none()
    }
}

/// Required Project audio settings.
///
/// This stores the authored Project value. It intentionally does not enforce
/// Runtime sample-rate validity; even zero is representable for validation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectSettings {
    pub sample_rate: u32,
}

/// Optional typed references used as Project-wide defaults.
///
/// These IDs need not resolve when this value is constructed. Resolving them
/// or applying fallback values belongs to later validation and resolution.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ProjectDefaults {
    pub tuning: Option<TuningId>,
    pub tempo_map: Option<TempoMapId>,
}

impl ProjectDefaults {
    /// Returns true only when neither default reference is specified.
    pub fn is_empty(&self) -> bool {
        self.tuning.is_none() && self.tempo_map.is_none()
    }
}
