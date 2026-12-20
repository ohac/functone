#![forbid(unsafe_code)]

//! Portable Project Format support shared by native and WebAssembly callers.
//!
//! Provides the structured diagnostic foundation and validated Project base types.

pub mod diagnostic;

pub mod model;

pub mod types;

pub use json::limits::JsonLimits;

// The JSON arena and lexer remain crate-private. `reader` exposes only the
// bounded early-render Project projection, not parser implementation types.
#[allow(dead_code)]
pub(crate) mod json;

/// Bounded Project Format readers used by early integrations.
pub mod reader {
    pub use crate::json::project_reader::{
        EarlyAmplitudeCurvePoint, EarlyFormantCurvePoint, EarlyGraphProject, EarlyGraphSummary,
        EarlyInspectionSelection, EarlyNoteAmplitudeCurves, EarlyNoteSourcePointer,
        EarlyPitchCurvePoint, EarlyProjectInspectionReport, EarlyProjectReadError,
        EarlyProjectSummary, EarlyReferenceKind, EarlySequenceCompositionProject,
        EarlySequenceCompositionRenderer, EarlySequenceEnvelope, EarlySequenceProject,
        EarlySequenceSamplePlacement, EarlySequenceSampleRenderer, MAX_EARLY_GRAPH_NODES,
        MAX_EARLY_NOTE_AMPLITUDE_CURVE_POINTS, MAX_EARLY_SEQUENCE_DEFINITIONS,
        MAX_EARLY_SEQUENCE_GRAPHS, MAX_EARLY_SEQUENCE_NOTES, MAX_EARLY_SEQUENCE_SAMPLES,
        early_note_source_pointers, inspect_early_project, inspect_early_project_report,
        read_early_graph_project, read_early_sequence_composition_project,
        read_early_sequence_project,
    };
    pub use crate::json::semantic_edit::{
        EarlyProjectEdit, EarlyProjectEditRequest, EarlyProjectEditResult, EarlyStemManifest,
        EarlyStemManifestRecord, EarlyStemRequest, EarlyStemSelection, apply_early_project_edits,
        parse_early_project_edit_request, parse_early_stem_manifest, parse_early_stem_request,
    };
}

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
