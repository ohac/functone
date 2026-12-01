#![forbid(unsafe_code)]

//! Portable Project Format support shared by native and WebAssembly callers.
//!
//! The initial implementation provides the structured diagnostic foundation.

pub mod diagnostic;

// H.2a.3 introduces the internal lexer. Parser and document types are added
// in H.2a.4; keep this staged implementation out of the public API meanwhile.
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
