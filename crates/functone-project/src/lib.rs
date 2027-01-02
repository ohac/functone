#![forbid(unsafe_code)]

//! Portable Project Format support shared by native and WebAssembly callers.
//!
//! Provides the structured diagnostic foundation and validated Project base types.

pub mod diagnostic;

pub mod model;

pub mod types;

pub(crate) mod json;

// The JSON arena and lexer remain crate-private. The Stem Manifest is an
// independent artifact format and is not a Project reader.
pub mod stem_artifact {
    pub use crate::json::stem_artifact::{StemManifest, StemManifestRecord, parse_stem_manifest};
}

pub use json::limits::JsonLimits;

pub use diagnostic::{
    AffectedScope, CheckStatus, Code, Context, DefinitionElement, DefinitionKind,
    DefinitionLocation, DetailValue, Diagnostic, DiagnosticCollector, DiagnosticDetails,
    DiagnosticPolicy, DiagnosticRetention, DiagnosticSummary, InstancePath, JsonPointer, Location,
    Operation, OutputRef, PathSegment, PolicyApplication, PolicyError, RelatedLocation,
    RequestedScope, ScopeSet, Severity, SourcePosition, SourceSpan, Stage, SuppressionRule,
    SuppressionScope, ValidationCompletion, ValidationReport, sort_diagnostics,
};

pub use types::{
    FiniteF64, FloatError, IntegerError, JsonNumberRef, JsonNumberToken, LogicalId, LogicalIdError,
    NumberTokenError, Rational, RationalError, RationalParseError, RawLiteral,
    RawLiteralBuildError, RawLiteralKind, RawLiteralLimitKind, RawLiteralLimits, RawLiteralRef,
    parse_i64_decimal, parse_rational, parse_u64_decimal,
};
