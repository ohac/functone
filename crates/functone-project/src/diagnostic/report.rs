use super::location::{InstancePath, Location, RelatedLocation};
use super::{Code, Operation, Severity, Stage};
use core::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

/// JSON-compatible structured diagnostic value without floating-point coercion.
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
#[non_exhaustive]
pub enum DetailValue {
    Null,
    Bool(bool),
    I64(i64),
    U64(u64),
    /// A numeric token retained as text where its original spelling matters.
    NumberToken(String),
    String(String),
    Array(Vec<DetailValue>),
    Object(BTreeMap<String, DetailValue>),
}

pub type DiagnosticDetails = BTreeMap<String, DetailValue>;

/// Requested validation area. Empty output selection is explicit, not “all”.
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Default)]
#[non_exhaustive]
pub enum RequestedScope {
    #[default]
    Project,
    Targets(BTreeSet<String>),
    Outputs(BTreeSet<OutputRef>),
}

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct OutputRef {
    pub target: String,
    pub output: String,
}

impl OutputRef {
    pub fn new(target: impl Into<String>, output: impl Into<String>) -> Self {
        Self {
            target: target.into(),
            output: output.into(),
        }
    }
}

/// Whether a set of affected items is known or has not been resolved.
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
#[non_exhaustive]
pub enum ScopeSet<T> {
    Unknown,
    Known(BTreeSet<T>),
}

impl<T> Default for ScopeSet<T> {
    fn default() -> Self {
        Self::Unknown
    }
}

impl<T> ScopeSet<T> {
    pub fn known(items: impl IntoIterator<Item = T>) -> Self
    where
        T: Ord,
    {
        Self::Known(items.into_iter().collect())
    }

    pub fn is_unknown(&self) -> bool {
        matches!(self, Self::Unknown)
    }
}

/// Outputs are qualified by Target because Output IDs are Target-local.
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Default)]
pub struct AffectedScope {
    pub targets: ScopeSet<String>,
    pub outputs: ScopeSet<OutputRef>,
}

/// Target/output and an optional, partial instance hierarchy for this occurrence.
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Default)]
pub struct Context {
    pub target: Option<String>,
    pub output: Option<String>,
    pub instance_path: Option<InstancePath>,
}

/// One structured diagnostic. `severity` is the effective occurrence severity.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Diagnostic {
    pub code: Code,
    pub severity: Severity,
    pub stage: Stage,
    pub message: String,
    pub location: Option<Location>,
    pub related: Vec<RelatedLocation>,
    pub details: DiagnosticDetails,
    pub blocks: BTreeSet<Operation>,
    pub context: Context,
    pub affected: AffectedScope,
    pub suppressed: bool,
}

impl Diagnostic {
    pub fn new(code: Code, stage: Stage, message: impl Into<String>) -> Self {
        Self {
            code,
            severity: code.metadata().default_severity,
            stage,
            message: message.into(),
            location: None,
            related: Vec::new(),
            details: BTreeMap::new(),
            blocks: BTreeSet::new(),
            context: Context::default(),
            affected: AffectedScope::default(),
            suppressed: false,
        }
    }

    pub fn with_severity(mut self, severity: Severity) -> Self {
        self.severity = severity;
        self
    }

    pub fn with_location(mut self, location: Location) -> Self {
        self.location = Some(location);
        self
    }

    pub fn with_related(mut self, related: RelatedLocation) -> Self {
        self.related.push(related);
        self
    }

    pub fn with_detail(mut self, key: impl Into<String>, value: DetailValue) -> Self {
        self.details.insert(key.into(), value);
        self
    }

    pub fn with_block(mut self, operation: Operation) -> Self {
        self.blocks.insert(operation);
        self
    }

    /// Compare using stable, machine-relevant fields; human message text is excluded.
    pub fn deterministic_cmp(&self, other: &Self) -> Ordering {
        self.stage
            .cmp(&other.stage)
            .then_with(|| self.location.cmp(&other.location))
            .then_with(|| self.context.cmp(&other.context))
            .then_with(|| self.code.id().cmp(other.code.id()))
            .then_with(|| compare_related_locations(&self.related, &other.related))
            .then_with(|| self.details.cmp(&other.details))
            .then_with(|| self.severity.cmp(&other.severity))
            .then_with(|| self.blocks.cmp(&other.blocks))
            .then_with(|| self.affected.cmp(&other.affected))
            .then_with(|| self.suppressed.cmp(&other.suppressed))
    }
}

fn compare_related_locations(left: &[RelatedLocation], right: &[RelatedLocation]) -> Ordering {
    left.iter()
        .map(|related| &related.location)
        .cmp(right.iter().map(|related| &related.location))
}

/// Sort diagnostics by the shared deterministic comparator.
pub fn sort_diagnostics(diagnostics: &mut [Diagnostic]) {
    diagnostics.sort_by(Diagnostic::deterministic_cmp);
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
#[non_exhaustive]
pub enum CheckStatus {
    Passed,
    Failed,
    NotChecked,
    NotApplicable,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum ValidationCompletion {
    Complete,
    Incomplete,
}

#[derive(Clone, Debug, Eq, PartialEq, Default)]
pub struct DiagnosticSummary {
    /// Counts every observed Diagnostic, including details omitted by the limit.
    pub counts_by_severity: BTreeMap<Severity, u64>,
    pub omitted_by_severity: BTreeMap<Severity, u64>,
    pub blocked_operations: BTreeSet<Operation>,
    pub suppressed_count: u64,
    pub observed_count: u64,
}

impl DiagnosticSummary {
    pub fn count(&self, severity: Severity) -> u64 {
        self.counts_by_severity.get(&severity).copied().unwrap_or(0)
    }

    pub fn has_errors(&self) -> bool {
        self.count(Severity::Error) > 0
    }

    pub(super) fn observe(&mut self, diagnostic: &Diagnostic) {
        increment(&mut self.observed_count);
        increment(
            self.counts_by_severity
                .entry(diagnostic.severity)
                .or_default(),
        );
        if diagnostic.suppressed {
            increment(&mut self.suppressed_count);
        }
        self.blocked_operations
            .extend(diagnostic.blocks.iter().copied());
    }

    pub(super) fn omit(&mut self, severity: Severity) {
        increment(self.omitted_by_severity.entry(severity).or_default());
    }
}

fn increment(value: &mut u64) {
    *value = value.saturating_add(1);
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum PolicyApplication {
    NotApplied,
    Applied,
}

/// Structured result shell for future Project validation.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ValidationReport {
    pub requested_scope: RequestedScope,
    pub checks: BTreeMap<Stage, CheckStatus>,
    pub diagnostics: Vec<Diagnostic>,
    pub diagnostics_truncated: bool,
    pub completion: ValidationCompletion,
    pub policy_application: PolicyApplication,
    pub summary: DiagnosticSummary,
}

impl ValidationReport {
    pub fn new(requested_scope: RequestedScope) -> Self {
        Self {
            requested_scope,
            checks: Stage::ALL
                .into_iter()
                .map(|stage| (stage, CheckStatus::NotChecked))
                .collect(),
            diagnostics: Vec::new(),
            diagnostics_truncated: false,
            completion: ValidationCompletion::Incomplete,
            policy_application: PolicyApplication::NotApplied,
            summary: DiagnosticSummary::default(),
        }
    }

    pub fn set_check(&mut self, stage: Stage, status: CheckStatus) {
        self.checks.insert(stage, status);
    }

    pub fn set_completion(&mut self, completion: ValidationCompletion) {
        self.completion = completion;
    }

    pub fn blocked_operations(&self) -> &BTreeSet<Operation> {
        &self.summary.blocked_operations
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagnostic::{JsonPointer, RelatedLocation};

    #[test]
    fn severity_and_blocked_operations_are_independent() {
        let warning = Diagnostic::new(Code::UnconnectedInput, Stage::Semantic, "missing")
            .with_block(Operation::Render)
            .with_block(Operation::Export);
        let info = Diagnostic::new(Code::UnusedNode, Stage::Semantic, "unused")
            .with_severity(Severity::Info);
        assert_eq!(warning.severity, Severity::Warning);
        assert_eq!(warning.blocks.len(), 2);
        assert!(info.blocks.is_empty());
        assert_eq!(
            Code::UnusedNode.metadata().default_severity,
            Severity::Warning
        );
    }

    #[test]
    fn structured_details_and_locations_are_retained() {
        let pointer = JsonPointer::root().with_key("graphs").with_key("song");
        let location = Location::at_pointer(pointer.clone());
        let diagnostic = Diagnostic::new(Code::MissingReference, Stage::Semantic, "missing")
            .with_location(location.clone())
            .with_detail("reference_id", DetailValue::String("piano_voice".into()))
            .with_detail("large", DetailValue::U64(u64::MAX));
        assert_eq!(diagnostic.location, Some(location));
        assert_eq!(
            diagnostic.details["reference_id"],
            DetailValue::String("piano_voice".into())
        );
        assert_eq!(diagnostic.details["large"], DetailValue::U64(u64::MAX));
        assert_eq!(pointer.to_string(), "/graphs/song");
    }

    #[test]
    fn affected_scope_distinguishes_empty_from_unknown() {
        let empty = ScopeSet::<String>::known([]);
        assert_eq!(empty, ScopeSet::Known(BTreeSet::new()));
        assert!(ScopeSet::<String>::Unknown.is_unknown());
        assert_ne!(empty, ScopeSet::Unknown);
    }

    #[test]
    fn diagnostic_retains_context_and_affected_scope() {
        let target = "performance".to_owned();
        let output = OutputRef::new("performance", "master");
        let mut diagnostic = Diagnostic::new(Code::MissingReference, Stage::Semantic, "missing");
        diagnostic.context.target = Some(target.clone());
        diagnostic.context.output = Some("master".into());
        diagnostic.context.instance_path =
            Some(InstancePath(vec!["melody_b".into(), "oscillator".into()]));
        diagnostic.affected.targets = ScopeSet::known([target.clone()]);
        diagnostic.affected.outputs = ScopeSet::known([output.clone()]);
        assert_eq!(diagnostic.context.target.as_deref(), Some("performance"));
        assert_eq!(
            diagnostic
                .context
                .instance_path
                .as_ref()
                .unwrap()
                .segments(),
            &["melody_b", "oscillator"]
        );
        assert_eq!(diagnostic.affected.targets, ScopeSet::known([target]));
        assert_eq!(diagnostic.affected.outputs, ScopeSet::known([output]));
    }

    #[test]
    fn diagnostic_order_ignores_primary_and_related_human_messages() {
        let location = Location::at_pointer(JsonPointer::root().with_key("node"));
        let related_a =
            RelatedLocation::new(Location::at_pointer(JsonPointer::root().with_key("source")))
                .with_message("first wording");
        let related_b =
            RelatedLocation::new(Location::at_pointer(JsonPointer::root().with_key("source")))
                .with_message("different wording");
        let left = Diagnostic::new(Code::MissingReference, Stage::Semantic, "message A")
            .with_location(location.clone())
            .with_related(related_a);
        let right = Diagnostic::new(Code::MissingReference, Stage::Semantic, "message B")
            .with_location(location)
            .with_related(related_b);
        assert_eq!(left.deterministic_cmp(&right), Ordering::Equal);
    }

    #[test]
    fn validation_completion_and_stage_checks_are_independent() {
        let mut report = ValidationReport::new(RequestedScope::Project);
        report.set_check(Stage::Structure, CheckStatus::Passed);
        report.set_check(Stage::Semantic, CheckStatus::Failed);
        report.set_check(Stage::Runtime, CheckStatus::NotChecked);
        report.set_check(Stage::Export, CheckStatus::NotApplicable);
        report.set_completion(ValidationCompletion::Complete);
        assert_eq!(report.completion, ValidationCompletion::Complete);
        assert_eq!(report.checks[&Stage::Semantic], CheckStatus::Failed);
        assert_eq!(report.checks[&Stage::Runtime], CheckStatus::NotChecked);
        assert_eq!(report.checks[&Stage::Export], CheckStatus::NotApplicable);
    }

    #[test]
    fn policy_result_is_explicit() {
        let report = ValidationReport::new(RequestedScope::Project);
        assert_eq!(report.policy_application, PolicyApplication::NotApplied);
    }
}
