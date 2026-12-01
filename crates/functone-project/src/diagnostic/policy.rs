use super::{Code, DefinitionElement, DefinitionKind, Diagnostic, Location, Severity};
use crate::types::LogicalId;
use core::fmt;
use std::collections::BTreeSet;

/// Logical scope to which a Diagnostic Code suppression rule applies.
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
#[non_exhaustive]
pub enum SuppressionScope {
    Project,
    Definition { kind: DefinitionKind, id: String },
    Node { graph: String, node: String },
    Target { target: String },
    Output { target: String, output: String },
}

/// One code and exact logical scope pair in an external Diagnostic Policy.
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct SuppressionRule {
    pub code: Code,
    pub scope: SuppressionScope,
}

impl SuppressionRule {
    pub fn new(code: Code, scope: SuppressionScope) -> Self {
        Self { code, scope }
    }
}

/// A malformed or disallowed external Diagnostic Policy rule.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum PolicyError {
    NonSuppressibleCode { code: Code },
    InvalidLogicalId { field: &'static str, value: String },
}

impl fmt::Display for PolicyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NonSuppressibleCode { code } => {
                write!(f, "diagnostic code '{code}' cannot be suppressed")
            }
            Self::InvalidLogicalId { field, value } => {
                write!(f, "invalid logical ID for {field}: '{value}'")
            }
        }
    }
}

impl std::error::Error for PolicyError {}

/// Validated, deterministic external rules for suppressing eligible Warnings.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct DiagnosticPolicy {
    rules: BTreeSet<SuppressionRule>,
}

impl DiagnosticPolicy {
    pub fn new(rules: impl IntoIterator<Item = SuppressionRule>) -> Result<Self, PolicyError> {
        let mut validated = BTreeSet::new();
        for rule in rules {
            if !rule.code.metadata().suppressible {
                return Err(PolicyError::NonSuppressibleCode { code: rule.code });
            }
            validate_scope(&rule.scope)?;
            validated.insert(rule);
        }
        Ok(Self { rules: validated })
    }

    pub fn rules(&self) -> impl Iterator<Item = &SuppressionRule> {
        self.rules.iter()
    }

    /// Apply policy without removing or changing the original Diagnostic.
    pub fn apply(&self, diagnostic: &mut Diagnostic) -> bool {
        diagnostic.suppressed = false;
        if diagnostic.severity != Severity::Warning
            || !diagnostic.blocks.is_empty()
            || !diagnostic.code.metadata().suppressible
        {
            return false;
        }
        let matched = self
            .rules
            .iter()
            .any(|rule| rule.code == diagnostic.code && scope_matches(&rule.scope, diagnostic));
        diagnostic.suppressed = matched;
        matched
    }
}

fn validate_scope(scope: &SuppressionScope) -> Result<(), PolicyError> {
    match scope {
        SuppressionScope::Project => Ok(()),
        SuppressionScope::Definition { id, .. } => validate_id("definition", id),
        SuppressionScope::Node { graph, node } => {
            validate_id("graph", graph)?;
            validate_id("node", node)
        }
        SuppressionScope::Target { target } => validate_id("target", target),
        SuppressionScope::Output { target, output } => {
            validate_id("target", target)?;
            validate_id("output", output)
        }
    }
}

fn validate_id(field: &'static str, value: &str) -> Result<(), PolicyError> {
    LogicalId::validate(value).map_err(|_| PolicyError::InvalidLogicalId {
        field,
        value: value.to_owned(),
    })
}

fn scope_matches(scope: &SuppressionScope, diagnostic: &Diagnostic) -> bool {
    match scope {
        SuppressionScope::Project => true,
        SuppressionScope::Definition { kind, id } => diagnostic
            .location
            .as_ref()
            .and_then(|location| location.definition.as_ref())
            .is_some_and(|definition| definition.kind == *kind && definition.id == *id),
        SuppressionScope::Node { graph, node } => {
            location_has_node(diagnostic.location.as_ref(), graph, node)
        }
        SuppressionScope::Target { target } => diagnostic
            .context
            .target
            .as_deref()
            .is_some_and(|actual| actual == target),
        SuppressionScope::Output { target, output } => {
            diagnostic.context.target.as_deref() == Some(target)
                && diagnostic.context.output.as_deref() == Some(output)
        }
    }
}

fn location_has_node(location: Option<&Location>, graph: &str, node: &str) -> bool {
    location
        .and_then(|location| location.definition.as_ref())
        .is_some_and(|definition| {
            definition.kind == DefinitionKind::Graph
                && definition.id == graph
                && definition
                    .elements
                    .iter()
                    .any(|element| matches!(element, DefinitionElement::Node(id) if id == node))
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagnostic::{DefinitionLocation, Operation, Stage};

    fn warning(code: Code) -> Diagnostic {
        Diagnostic::new(code, Stage::Semantic, "warning")
    }

    #[test]
    fn all_five_scopes_match_their_exact_coordinates() {
        let definition = DefinitionLocation::new(DefinitionKind::Graph, "sine_voice")
            .with_element(DefinitionElement::Node("alternate_filter".into()));
        let mut diagnostic =
            warning(Code::UnusedNode).with_location(Location::at_definition(definition));
        diagnostic.context.target = Some("performance".into());
        diagnostic.context.output = Some("master".into());

        let scopes = [
            SuppressionScope::Project,
            SuppressionScope::Definition {
                kind: DefinitionKind::Graph,
                id: "sine_voice".into(),
            },
            SuppressionScope::Node {
                graph: "sine_voice".into(),
                node: "alternate_filter".into(),
            },
            SuppressionScope::Target {
                target: "performance".into(),
            },
            SuppressionScope::Output {
                target: "performance".into(),
                output: "master".into(),
            },
        ];
        for scope in scopes {
            let policy =
                DiagnosticPolicy::new([SuppressionRule::new(Code::UnusedNode, scope)]).unwrap();
            let mut candidate = diagnostic.clone();
            assert!(policy.apply(&mut candidate));
            assert!(candidate.suppressed);
        }
    }

    #[test]
    fn scopes_do_not_match_other_locations_or_contexts() {
        let mut diagnostic = warning(Code::UnusedNode).with_location(Location::at_definition(
            DefinitionLocation::new(DefinitionKind::Graph, "voice"),
        ));
        diagnostic.context.target = Some("one".into());
        let policy = DiagnosticPolicy::new([
            SuppressionRule::new(
                Code::UnusedNode,
                SuppressionScope::Node {
                    graph: "voice".into(),
                    node: "n".into(),
                },
            ),
            SuppressionRule::new(
                Code::UnusedNode,
                SuppressionScope::Target {
                    target: "two".into(),
                },
            ),
        ])
        .unwrap();
        assert!(!policy.apply(&mut diagnostic));
        assert!(!diagnostic.suppressed);
    }

    #[test]
    fn only_nonblocking_registry_suppressible_warnings_are_hidden() {
        let policy = DiagnosticPolicy::new([SuppressionRule::new(
            Code::UnusedNode,
            SuppressionScope::Project,
        )])
        .unwrap();
        let mut eligible = warning(Code::UnusedNode);
        assert!(policy.apply(&mut eligible));
        assert!(eligible.suppressed);

        for severity in [Severity::Error, Severity::Info, Severity::Hint] {
            let mut blocked_by_severity = warning(Code::UnusedNode).with_severity(severity);
            assert!(!policy.apply(&mut blocked_by_severity));
            assert!(!blocked_by_severity.suppressed);
        }

        let mut blocking = warning(Code::UnusedNode).with_block(Operation::Render);
        assert!(!policy.apply(&mut blocking));
        assert!(!blocking.suppressed);
    }

    #[test]
    fn impossible_or_malformed_rules_are_policy_errors_not_project_diagnostics() {
        assert_eq!(
            DiagnosticPolicy::new([SuppressionRule::new(
                Code::PcmClipping,
                SuppressionScope::Project
            )]),
            Err(PolicyError::NonSuppressibleCode {
                code: Code::PcmClipping
            }),
        );
        assert_eq!(
            DiagnosticPolicy::new([SuppressionRule::new(
                Code::UnusedNode,
                SuppressionScope::Target {
                    target: "Bad".into()
                }
            )]),
            Err(PolicyError::InvalidLogicalId {
                field: "target",
                value: "Bad".into()
            }),
        );
    }

    #[test]
    fn policy_ids_use_the_shared_logical_id_grammar_without_changing_errors() {
        for value in ["a", "main", "a--b", "a__b", "track01"] {
            assert!(LogicalId::validate(value).is_ok());
            assert!(
                DiagnosticPolicy::new([SuppressionRule::new(
                    Code::UnusedNode,
                    SuppressionScope::Target {
                        target: value.to_owned(),
                    },
                )])
                .is_ok()
            );
        }
        for value in ["", "Main", "1main", "main.graph", "main\n", "メイン"] {
            assert!(LogicalId::validate(value).is_err());
            assert!(matches!(
                DiagnosticPolicy::new([SuppressionRule::new(
                    Code::UnusedNode,
                    SuppressionScope::Target {
                        target: value.to_owned(),
                    },
                )]),
                Err(PolicyError::InvalidLogicalId { value: rejected, .. }) if rejected == value
            ));
        }
    }

    #[test]
    fn pcm_clipping_warning_cannot_be_suppressed() {
        assert!(!Code::PcmClipping.metadata().suppressible);
        assert_eq!(
            Code::PcmClipping.metadata().default_severity,
            Severity::Warning
        );
    }
}
