mod code;
mod collector;
mod location;
mod policy;
mod report;

pub use code::{Code, CodeMetadata};
pub use collector::{DEFAULT_DIAGNOSTIC_LIMIT, DiagnosticCollector, DiagnosticRetention};
pub use location::{
    DefinitionElement, DefinitionKind, DefinitionLocation, InstancePath, JsonPointer, Location,
    PathSegment, RelatedLocation, SourcePosition, SourceSpan,
};
pub use policy::{DiagnosticPolicy, PolicyError, SuppressionRule, SuppressionScope};
pub use report::{
    AffectedScope, CheckStatus, Context, DetailValue, Diagnostic, DiagnosticDetails,
    DiagnosticSummary, OutputRef, PolicyApplication, RequestedScope, ScopeSet,
    ValidationCompletion, ValidationReport, sort_diagnostics,
};

use core::fmt;

/// A deterministic, ordered set of operations directly blocked by a diagnostic.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
#[non_exhaustive]
pub enum Operation {
    Load,
    Save,
    Render,
    Export,
    Publish,
}

impl Operation {
    pub const fn id(self) -> &'static str {
        match self {
            Self::Load => "load",
            Self::Save => "save",
            Self::Render => "render",
            Self::Export => "export",
            Self::Publish => "publish",
        }
    }
}

/// Diagnostic severity. Severity does not by itself determine operation success.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
#[non_exhaustive]
pub enum Severity {
    Error,
    Warning,
    Info,
    Hint,
}

impl Severity {
    pub const fn id(self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Warning => "warning",
            Self::Info => "info",
            Self::Hint => "hint",
        }
    }
}

/// Validation stage that discovered a diagnostic.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
#[non_exhaustive]
pub enum Stage {
    Parse,
    Structure,
    Semantic,
    Resolve,
    Runtime,
    Export,
    Publish,
}

impl Stage {
    pub const ALL: [Self; 7] = [
        Self::Parse,
        Self::Structure,
        Self::Semantic,
        Self::Resolve,
        Self::Runtime,
        Self::Export,
        Self::Publish,
    ];

    pub const fn id(self) -> &'static str {
        match self {
            Self::Parse => "parse",
            Self::Structure => "structure",
            Self::Semantic => "semantic",
            Self::Resolve => "resolve",
            Self::Runtime => "runtime",
            Self::Export => "export",
            Self::Publish => "publish",
        }
    }
}

impl fmt::Display for Operation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.id())
    }
}

impl fmt::Display for Severity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.id())
    }
}

impl fmt::Display for Stage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.id())
    }
}
