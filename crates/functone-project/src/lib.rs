#![forbid(unsafe_code)]

//! Portable Project Format support shared by native and WebAssembly callers.
//!
//! The initial implementation provides the structured diagnostic foundation.

pub mod diagnostic;

// H.2a implements private Lexer, Parser and borrowed JSON document types.
// Typed Project models and the Project Reader remain later stages.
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
