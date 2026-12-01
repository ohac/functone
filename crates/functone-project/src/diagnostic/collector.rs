use super::Stage;
use super::policy::DiagnosticPolicy;
use super::report::{
    Diagnostic, DiagnosticSummary, PolicyApplication, RequestedScope, ValidationCompletion,
    ValidationReport,
};

pub const DEFAULT_DIAGNOSTIC_LIMIT: usize = 1_000;

/// Result of adding a diagnostic to the bounded detail list.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum DiagnosticRetention {
    Retained,
    ReplacedLargerEntry,
    OmittedByLimit,
    EquivalentDiagnosticAlreadyRetained,
}

/// Bounded, deterministic diagnostic collector with unbounded-result summaries.
///
/// At most `limit` detail records are retained. When full, the collector keeps
/// the lowest diagnostic keys under [`Diagnostic::deterministic_cmp`], so a
/// permutation of distinct diagnostics yields the same retained set. Diagnostics
/// equal under that comparator are semantically equivalent for ordering (their
/// human messages are intentionally ignored); the first such detail is retained.
pub struct DiagnosticCollector {
    limit: usize,
    diagnostics: Vec<Diagnostic>,
    summary: DiagnosticSummary,
    truncated: bool,
    checks: std::collections::BTreeMap<Stage, super::report::CheckStatus>,
    completion: ValidationCompletion,
    requested_scope: RequestedScope,
    policy: Option<DiagnosticPolicy>,
    policy_application: PolicyApplication,
}

impl Default for DiagnosticCollector {
    fn default() -> Self {
        Self::new(DEFAULT_DIAGNOSTIC_LIMIT)
    }
}

impl DiagnosticCollector {
    pub fn new(limit: usize) -> Self {
        Self::for_scope(limit, RequestedScope::Project)
    }

    pub fn for_scope(limit: usize, requested_scope: RequestedScope) -> Self {
        let report = ValidationReport::new(requested_scope.clone());
        Self {
            limit,
            diagnostics: Vec::new(),
            summary: DiagnosticSummary::default(),
            truncated: false,
            checks: report.checks,
            completion: ValidationCompletion::Incomplete,
            requested_scope,
            policy: None,
            policy_application: PolicyApplication::NotApplied,
        }
    }

    pub fn with_policy(mut self, policy: DiagnosticPolicy) -> Self {
        self.policy = Some(policy);
        self
    }

    pub const fn limit(&self) -> usize {
        self.limit
    }

    pub fn record_check(&mut self, stage: Stage, status: super::report::CheckStatus) {
        self.checks.insert(stage, status);
    }

    pub fn set_completion(&mut self, completion: ValidationCompletion) {
        self.completion = completion;
    }

    pub fn push(&mut self, mut diagnostic: Diagnostic) -> DiagnosticRetention {
        if let Some(policy) = &self.policy {
            self.policy_application = PolicyApplication::Applied;
            policy.apply(&mut diagnostic);
        }
        self.summary.observe(&diagnostic);

        let insertion = self
            .diagnostics
            .binary_search_by(|existing| existing.deterministic_cmp(&diagnostic));
        match insertion {
            Ok(_) => DiagnosticRetention::EquivalentDiagnosticAlreadyRetained,
            Err(index) if self.diagnostics.len() < self.limit => {
                self.diagnostics.insert(index, diagnostic);
                DiagnosticRetention::Retained
            }
            Err(_index) if self.limit == 0 => {
                self.truncated = true;
                self.summary.omit(diagnostic.severity);
                DiagnosticRetention::OmittedByLimit
            }
            Err(index) if index < self.limit => {
                self.diagnostics.insert(index, diagnostic);
                let removed = self
                    .diagnostics
                    .pop()
                    .expect("limit is positive and list is full");
                self.summary.omit(removed.severity);
                self.truncated = true;
                DiagnosticRetention::ReplacedLargerEntry
            }
            Err(_) => {
                self.truncated = true;
                self.summary.omit(diagnostic.severity);
                DiagnosticRetention::OmittedByLimit
            }
        }
    }

    pub fn diagnostics(&self) -> &[Diagnostic] {
        &self.diagnostics
    }

    pub const fn diagnostics_truncated(&self) -> bool {
        self.truncated
    }

    pub fn summary(&self) -> &DiagnosticSummary {
        &self.summary
    }

    pub fn finish(mut self) -> ValidationReport {
        self.diagnostics.sort_by(Diagnostic::deterministic_cmp);
        ValidationReport {
            requested_scope: self.requested_scope,
            checks: self.checks,
            diagnostics: self.diagnostics,
            diagnostics_truncated: self.truncated,
            completion: self.completion,
            policy_application: self.policy_application,
            summary: self.summary,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagnostic::{
        Code, Diagnostic, Operation, PolicyError, Severity, Stage, SuppressionRule,
        SuppressionScope,
    };

    fn diagnostic(code: Code, stage: Stage, message: &str) -> Diagnostic {
        Diagnostic::new(code, stage, message)
    }

    #[test]
    fn default_and_custom_limits_retain_at_most_the_limit() {
        assert_eq!(DiagnosticCollector::default().limit(), 1_000);

        let mut under = DiagnosticCollector::new(3);
        assert_eq!(
            under.push(diagnostic(Code::InvalidId, Stage::Structure, "a")),
            DiagnosticRetention::Retained
        );
        assert!(!under.diagnostics_truncated());

        let mut exact = DiagnosticCollector::new(1);
        exact.push(diagnostic(Code::InvalidId, Stage::Structure, "a"));
        assert!(!exact.diagnostics_truncated());

        let mut over = DiagnosticCollector::new(1);
        over.push(diagnostic(Code::InvalidId, Stage::Structure, "a"));
        over.push(diagnostic(Code::UnknownField, Stage::Structure, "b"));
        assert!(over.diagnostics_truncated());
        assert_eq!(over.diagnostics().len(), 1);
        assert_eq!(over.summary().observed_count, 2);
    }

    #[test]
    fn zero_limit_keeps_summary_and_reports_truncation() {
        let mut collector = DiagnosticCollector::new(0);
        assert_eq!(
            collector.push(diagnostic(Code::UnknownField, Stage::Structure, "one")),
            DiagnosticRetention::OmittedByLimit
        );
        assert!(collector.diagnostics().is_empty());
        assert!(collector.diagnostics_truncated());
        assert_eq!(collector.summary().count(Severity::Error), 1);
        assert_eq!(collector.summary().omitted_by_severity[&Severity::Error], 1);
    }

    #[test]
    fn a_later_omitted_error_still_updates_error_and_blocker_summaries() {
        let mut collector = DiagnosticCollector::new(1);
        collector.push(diagnostic(Code::UnusedNode, Stage::Semantic, "warning"));
        let error = diagnostic(Code::DspExecutionFailed, Stage::Runtime, "failed")
            .with_block(Operation::Render)
            .with_block(Operation::Export);
        assert_eq!(collector.push(error), DiagnosticRetention::OmittedByLimit);
        collector.set_completion(ValidationCompletion::Complete);
        let report = collector.finish();
        assert_eq!(report.diagnostics.len(), 1);
        assert!(report.diagnostics_truncated);
        assert_eq!(report.completion, ValidationCompletion::Complete);
        assert_eq!(report.summary.count(Severity::Error), 1);
        assert!(report.summary.has_errors());
        assert!(
            report
                .summary
                .blocked_operations
                .contains(&Operation::Render)
        );
        assert!(
            report
                .summary
                .blocked_operations
                .contains(&Operation::Export)
        );
        assert_eq!(report.summary.omitted_by_severity[&Severity::Error], 1);
    }

    #[test]
    fn top_k_is_independent_of_input_order_for_distinct_keys() {
        let items = [
            diagnostic(Code::InvalidId, Stage::Structure, "z"),
            diagnostic(Code::UnknownField, Stage::Structure, "a"),
            diagnostic(Code::MissingReference, Stage::Semantic, "m"),
            diagnostic(Code::DuplicateKey, Stage::Parse, "d"),
        ];
        let mut first = DiagnosticCollector::new(2);
        for item in items.clone() {
            first.push(item);
        }
        let mut second = DiagnosticCollector::new(2);
        for item in items.into_iter().rev() {
            second.push(item);
        }
        let left = first.finish();
        let right = second.finish();
        assert_eq!(
            left.diagnostics.iter().map(|d| d.code).collect::<Vec<_>>(),
            right.diagnostics.iter().map(|d| d.code).collect::<Vec<_>>()
        );
        assert_eq!(left.diagnostics[0].code, Code::DuplicateKey);
        assert_eq!(left.diagnostics[1].code, Code::InvalidId);
    }

    #[test]
    fn array_indices_sort_numerically_and_message_is_not_a_sort_key() {
        let make = |index, message| {
            diagnostic(Code::MissingField, Stage::Structure, message).with_location(
                crate::diagnostic::Location::at_pointer(
                    crate::diagnostic::JsonPointer::root().with_index(index),
                ),
            )
        };
        let mut diagnostics = [make(10, "z"), make(2, "a"), make(1, "m")];
        super::super::report::sort_diagnostics(&mut diagnostics);
        assert_eq!(
            diagnostics[0]
                .location
                .as_ref()
                .unwrap()
                .pointer
                .as_ref()
                .unwrap()
                .to_string(),
            "/1"
        );
        assert_eq!(
            diagnostics[1]
                .location
                .as_ref()
                .unwrap()
                .pointer
                .as_ref()
                .unwrap()
                .to_string(),
            "/2"
        );
        assert_eq!(
            diagnostics[2]
                .location
                .as_ref()
                .unwrap()
                .pointer
                .as_ref()
                .unwrap()
                .to_string(),
            "/10"
        );
        assert_eq!(diagnostics[0].message, "m");
    }

    #[test]
    fn suppression_is_applied_before_bounded_retention_and_is_counted() {
        let policy = DiagnosticPolicy::new([SuppressionRule::new(
            Code::UnusedNode,
            SuppressionScope::Project,
        )])
        .unwrap();
        let mut collector = DiagnosticCollector::new(1).with_policy(policy);
        collector.push(diagnostic(Code::UnusedNode, Stage::Semantic, "quiet"));
        let report = collector.finish();
        assert!(report.diagnostics[0].suppressed);
        assert_eq!(report.summary.suppressed_count, 1);
        assert_eq!(report.policy_application, PolicyApplication::Applied);
    }

    #[test]
    fn suppressed_diagnostics_still_count_when_their_details_are_limited() {
        let policy = DiagnosticPolicy::new([SuppressionRule::new(
            Code::UnusedNode,
            SuppressionScope::Project,
        )])
        .unwrap();
        let mut collector = DiagnosticCollector::new(0).with_policy(policy);
        collector.push(diagnostic(Code::UnusedNode, Stage::Semantic, "unused"));
        let report = collector.finish();
        assert!(report.diagnostics_truncated);
        assert_eq!(report.summary.suppressed_count, 1);
        assert_eq!(report.summary.omitted_by_severity[&Severity::Warning], 1);
    }

    #[test]
    fn check_status_and_completion_are_caller_controlled_independently() {
        let mut collector = DiagnosticCollector::new(10);
        collector.record_check(Stage::Structure, super::super::report::CheckStatus::Passed);
        collector.record_check(Stage::Semantic, super::super::report::CheckStatus::Failed);
        collector.record_check(
            Stage::Runtime,
            super::super::report::CheckStatus::NotChecked,
        );
        collector.set_completion(ValidationCompletion::Complete);
        let report = collector.finish();
        assert_eq!(report.completion, ValidationCompletion::Complete);
        assert_eq!(
            report.checks[&Stage::Semantic],
            super::super::report::CheckStatus::Failed
        );
        assert_eq!(
            report.checks[&Stage::Runtime],
            super::super::report::CheckStatus::NotChecked
        );
    }

    #[test]
    fn invalid_policy_is_not_inserted_as_a_project_diagnostic() {
        let result = DiagnosticPolicy::new([SuppressionRule::new(
            Code::PcmClipping,
            SuppressionScope::Project,
        )]);
        assert_eq!(
            result,
            Err(PolicyError::NonSuppressibleCode {
                code: Code::PcmClipping
            })
        );
    }

    #[test]
    fn distinct_policy_scope_and_block_summaries_are_kept() {
        let mut collector = DiagnosticCollector::new(0);
        collector.push(
            diagnostic(Code::UnconnectedInput, Stage::Resolve, "missing")
                .with_block(Operation::Render),
        );
        let report = collector.finish();
        assert!(
            report
                .summary
                .blocked_operations
                .contains(&Operation::Render)
        );
        assert_eq!(report.summary.count(Severity::Warning), 1);
        assert_eq!(report.summary.omitted_by_severity[&Severity::Warning], 1);
    }
}
