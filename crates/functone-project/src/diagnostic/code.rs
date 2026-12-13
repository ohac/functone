use super::{Severity, Stage};
use core::fmt;

/// Metadata shared by every supported diagnostic code.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CodeMetadata {
    pub code: Code,
    pub id: &'static str,
    pub default_severity: Severity,
    pub suppressible: bool,
    pub stages: &'static [Stage],
    pub description: &'static str,
}

macro_rules! define_codes {
    ($( $variant:ident => ($id:literal, $severity:ident, $suppressible:literal,
        [$($stage:ident),+ $(,)?], $description:literal) ),+ $(,)?) => {
        /// Stable Project Diagnostic codes. New codes may be added in later releases.
        #[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
        #[non_exhaustive]
        pub enum Code { $($variant),+ }

        const REGISTRY: &[CodeMetadata] = &[
            $(CodeMetadata {
                code: Code::$variant,
                id: $id,
                default_severity: Severity::$severity,
                suppressible: $suppressible,
                stages: &[$(Stage::$stage),+],
                description: $description,
            }),+
        ];

        impl Code {
            pub const ALL: &'static [CodeMetadata] = REGISTRY;

            pub fn metadata(self) -> &'static CodeMetadata {
                // The enum and its only metadata entry are generated from one list.
                REGISTRY.iter().find(|entry| entry.code == self)
                    .expect("every Code variant has a registry entry")
            }

            pub const fn id(self) -> &'static str {
                match self { $(Self::$variant => $id),+ }
            }
        }
    }
}

define_codes! {
    InvalidJson => ("invalid_json", Error, false, [Parse], "The input is not valid JSON."),
    InvalidUtf8 => ("invalid_utf8", Error, false, [Parse], "The input is not valid UTF-8."),
    DuplicateKey => ("duplicate_key", Error, false, [Parse, Structure], "An object contains a duplicate key."),
    MissingFormatVersion => ("missing_format_version", Error, false, [Structure], "The required format_version field is missing."),
    InvalidFormatVersion => ("invalid_format_version", Error, false, [Structure], "The format_version value is malformed or out of range."),
    UnsupportedFormatVersion => ("unsupported_format_version", Error, false, [Structure], "The Project Format version is not supported."),
    MissingField => ("missing_field", Error, false, [Structure], "A structurally required field is missing."),
    UnknownField => ("unknown_field", Error, false, [Structure], "The Project contains an unknown field."),
    UnknownNodeKind => ("unknown_node_kind", Error, false, [Structure], "The Node kind is unknown."),
    UnknownOperation => ("unknown_operation", Error, false, [Structure], "The Operation ID is unknown."),
    UnknownParameter => ("unknown_parameter", Error, false, [Structure], "The Parameter name is unknown for this Operation."),
    UnknownInputPort => ("unknown_input_port", Error, false, [Structure], "The Input Port name is unknown for this Operation."),
    UnknownVariant => ("unknown_variant", Error, false, [Structure], "The tagged value variant is unknown."),
    InvalidId => ("invalid_id", Error, false, [Structure], "A logical ID has invalid syntax."),
    InvalidInteger => ("invalid_integer", Error, false, [Parse, Structure], "An integer token or value is invalid."),
    InvalidRational => ("invalid_rational", Error, false, [Parse, Structure], "A Rational value is malformed or out of range."),
    InvalidFloat => ("invalid_float", Error, false, [Parse, Structure], "A finite f64 value cannot be represented."),
    InvalidValueType => ("invalid_value_type", Error, false, [Structure], "A value has the wrong structural type."),
    InvalidBindingContext => ("invalid_binding_context", Error, false, [Structure], "A Binding kind is not allowed in this context."),
    MissingReference => ("missing_reference", Error, false, [Semantic, Resolve], "A referenced definition or element does not exist."),
    ReferenceKindMismatch => ("reference_kind_mismatch", Error, false, [Semantic, Resolve], "A reference resolves to a different kind."),
    ParameterTypeMismatch => ("parameter_type_mismatch", Error, false, [Semantic, Resolve], "A Parameter value has the wrong type."),
    PortTypeMismatch => ("port_type_mismatch", Error, false, [Semantic, Resolve], "Connected Ports have incompatible types."),
    UnboundParameter => ("unbound_parameter", Warning, false, [Resolve], "A required Parameter has no effective value."),
    UnconnectedInput => ("unconnected_input", Warning, false, [Semantic, Resolve], "A required Input is not connected."),
    UnconnectedOutput => ("unconnected_output", Warning, true, [Semantic], "A public Output has no source."),
    CyclicDependency => ("cyclic_dependency", Error, false, [Semantic, Resolve], "A selected dependency contains a cycle."),
    RecursiveGraph => ("recursive_graph", Error, false, [Semantic, Resolve], "Graph Definitions contain recursive references."),
    RecursiveSequence => ("recursive_sequence", Error, false, [Semantic, Resolve], "Sequence Definitions contain recursive references."),
    DuplicateId => ("duplicate_id", Error, false, [Semantic], "An ordered collection contains a duplicate logical ID."),
    ValueOutOfRange => ("value_out_of_range", Error, false, [Semantic, Resolve, Runtime], "A value is outside its allowed range."),
    InvalidParameterCombination => ("invalid_parameter_combination", Error, false, [Semantic, Resolve], "Parameters violate a joint constraint."),
    InactiveParameter => ("inactive_parameter", Error, false, [Semantic], "A known Parameter is inactive for the selected condition."),
    InactiveInputPort => ("inactive_input_port", Error, false, [Semantic], "A known Input Port is inactive for the selected condition."),
    UnresolvedPortType => ("unresolved_port_type", Error, false, [Semantic, Resolve], "A Port type cannot be resolved."),
    InvalidMatrixShape => ("invalid_matrix_shape", Error, false, [Semantic, Runtime], "A Mix Matrix shape does not match its inputs."),
    EarlyCliValidationFailed => ("early_cli_validation_failed", Error, false, [Parse, Structure, Semantic, Resolve, Runtime], "The Project could not be validated by the bounded Early CLI reader or preflight."),
    AssetNotFound => ("asset_not_found", Error, false, [Runtime], "An Asset file is missing."),
    AssetHashMismatch => ("asset_hash_mismatch", Error, false, [Runtime], "An Asset File Hash does not match."),
    ResourceLimitExceeded => ("resource_limit_exceeded", Error, false, [Parse, Structure, Runtime], "A resource limit was exceeded."),
    AllocationFailed => ("allocation_failed", Error, false, [Parse, Structure], "A required memory allocation failed."),
    InternalError => ("internal_error", Error, false, [Parse, Structure, Semantic, Resolve, Runtime, Export, Publish], "An internal invariant or processing error occurred."),
    DspExecutionFailed => ("dsp_execution_failed", Error, false, [Runtime], "A DSP operation failed during execution."),
    PcmClipping => ("pcm_clipping", Warning, false, [Export], "Audio samples exceed the selected PCM range."),
    ArtifactWriteFailed => ("artifact_write_failed", Error, false, [Publish], "Writing an Artifact failed."),
    UnusedNode => ("unused_node", Warning, true, [Semantic], "A Node is not used by any Graph Output."),
    UnusedGraph => ("unused_graph", Warning, true, [Semantic], "A Graph Definition is not referenced."),
    UnusedSequence => ("unused_sequence", Warning, true, [Semantic], "A Sequence Definition is not referenced."),
    UnusedAsset => ("unused_asset", Warning, true, [Semantic], "An Asset is not referenced."),
    UnusedParameter => ("unused_parameter", Warning, true, [Semantic], "A public Parameter is not used."),
    UnusedInput => ("unused_input", Warning, true, [Semantic], "A public Input is not used."),
    DeprecatedOperation => ("deprecated_operation", Warning, true, [Semantic], "The Operation is deprecated."),
    NonportablePath => ("nonportable_path", Warning, true, [Semantic], "A path may not be portable."),
    DiagnosticLimitReached => ("diagnostic_limit_reached", Info, false, [Parse, Structure, Semantic, Resolve, Runtime, Export, Publish], "Diagnostic details were omitted after reaching the configured limit."),
}

impl fmt::Display for Code {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.id())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn registry_codes_and_ids_are_unique_and_complete() {
        let all = Code::ALL;
        assert!(!all.is_empty());
        assert_eq!(all.len(), Code::ALL.len());
        let ids = all.iter().map(|item| item.id).collect::<BTreeSet<_>>();
        assert_eq!(ids.len(), all.len());
        for entry in all {
            assert_eq!(entry.code.id(), entry.id);
            assert!(!entry.id.is_empty());
            assert!(
                entry
                    .id
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
            );
            assert!(!entry.stages.is_empty());
            assert!(!entry.description.is_empty());
            if entry.suppressible {
                assert_eq!(entry.default_severity, Severity::Warning);
            }
        }
    }

    #[test]
    fn a_diagnostic_can_override_registry_default_severity() {
        let diagnostic =
            super::super::Diagnostic::new(Code::UnusedNode, Stage::Semantic, "not used")
                .with_severity(Severity::Error);
        assert_eq!(
            Code::UnusedNode.metadata().default_severity,
            Severity::Warning
        );
        assert_eq!(diagnostic.severity, Severity::Error);
    }
}
