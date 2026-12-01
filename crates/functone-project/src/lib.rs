#![forbid(unsafe_code)]

//! Portable Project Format support shared by native and WebAssembly callers.
//!
//! The initial implementation provides the structured diagnostic foundation.

pub mod diagnostic;

pub mod types;

// H.2a implements private Lexer, Parser and borrowed JSON document types.
// The Project Data Model and Reader remain later stages.
#[allow(dead_code)]
mod json;

pub use diagnostic::{
    AffectedScope, CheckStatus, Code, Context, DefinitionElement, DefinitionKind,
    DefinitionLocation, DetailValue, Diagnostic, DiagnosticCollector, DiagnosticDetails,
    DiagnosticPolicy, DiagnosticRetention, DiagnosticSummary, InstancePath, JsonPointer, Location,
    Operation, OutputRef, PathSegment, PolicyApplication, PolicyError, RelatedLocation,
    RequestedScope, ScopeSet, Severity, SourcePosition, SourceSpan, Stage, SuppressionRule,
    SuppressionScope, ValidationCompletion, ValidationReport, sort_diagnostics,
};

pub use types::{
    IntegerError, JsonNumberRef, JsonNumberToken, LogicalId, LogicalIdError, NumberTokenError,
    parse_i64_decimal, parse_u64_decimal,
};
