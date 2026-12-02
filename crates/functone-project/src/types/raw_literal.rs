use core::fmt;
use core::hash::Hash;
use std::collections::TryReserveError;
use std::slice;

use crate::diagnostic::{
    CheckStatus, Code, DetailValue, Diagnostic, Location, Operation, SourceSpan, Stage,
    ValidationCompletion,
};
use crate::json::value::{JsonDocument, JsonNodeId, JsonValue};
use crate::types::{JsonNumberRef, JsonNumberToken};

/// An owned JSON value for literals whose expected Project type is unresolved.
///
/// The arena is stored in canonical depth-first post-order. Object members use
/// decoded UTF-8 key order, while array elements retain their input order.
#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub struct RawLiteral {
    nodes: Vec<RawNode>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
struct RawNodeId(usize);

#[derive(Clone, Debug, Eq, PartialEq, Hash)]
enum RawNode {
    Null,
    Bool(bool),
    Number(JsonNumberToken),
    String(String),
    Array(Vec<RawNodeId>),
    Object(Vec<RawMember>),
}

#[derive(Clone, Debug, Eq, PartialEq, Hash)]
struct RawMember {
    key: String,
    value: RawNodeId,
}

/// JSON value category exposed by [`RawLiteralRef`].
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum RawLiteralKind {
    Null,
    Boolean,
    Number,
    String,
    Array,
    Object,
}

/// Failure while constructing or owning a [`RawLiteral`].
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum RawLiteralBuildError {
    /// An Object constructor received a repeated decoded key.
    DuplicateKey { key: String },
    /// A node count or node-index calculation exceeded `usize`.
    SizeOverflow,
    /// A fallible reservation failed.
    AllocationFailed,
    /// A configured cumulative RawLiteral conversion budget was exceeded.
    ResourceLimitExceeded {
        kind: RawLiteralLimitKind,
        maximum: usize,
        used: usize,
        requested: usize,
        observed: usize,
        span: Option<SourceSpan>,
    },
    /// An internal JSON Document reference was inconsistent.
    InvalidDocument,
}

impl fmt::Display for RawLiteralBuildError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateKey { key } => write!(f, "duplicate RawLiteral object key {key:?}"),
            Self::SizeOverflow => f.write_str("RawLiteral node count overflow"),
            Self::AllocationFailed => f.write_str("memory allocation for RawLiteral failed"),
            Self::ResourceLimitExceeded {
                kind,
                maximum,
                used,
                requested,
                observed,
                ..
            } => write!(
                f,
                "RawLiteral {kind} limit exceeded (used {used}, requested {requested}, observed at least {observed}, maximum {maximum})"
            ),
            Self::InvalidDocument => f.write_str("invalid internal JSON document"),
        }
    }
}

impl std::error::Error for RawLiteralBuildError {}

impl RawLiteralBuildError {
    /// Construction failures stop the current structural conversion; only a
    /// duplicate key is a conclusive input-shape rejection.
    pub const fn completion(&self) -> ValidationCompletion {
        match self {
            Self::DuplicateKey { .. } => ValidationCompletion::Complete,
            Self::SizeOverflow
            | Self::AllocationFailed
            | Self::ResourceLimitExceeded { .. }
            | Self::InvalidDocument => ValidationCompletion::Incomplete,
        }
    }

    pub const fn check_status(&self) -> CheckStatus {
        CheckStatus::Failed
    }

    /// Convert to the shared Structural diagnostic vocabulary. Source spans
    /// and JSON Pointers are deliberately left to the future Reader.
    pub fn diagnostic(&self) -> Diagnostic {
        let (code, message) = match self {
            Self::DuplicateKey { .. } => (
                Code::DuplicateKey,
                "An object contains a duplicate decoded key.",
            ),
            Self::ResourceLimitExceeded { .. } => (
                Code::ResourceLimitExceeded,
                "A RawLiteral conversion resource limit was exceeded.",
            ),
            Self::AllocationFailed => (
                Code::AllocationFailed,
                "Memory allocation required for RawLiteral conversion failed.",
            ),
            Self::SizeOverflow | Self::InvalidDocument => (
                Code::InternalError,
                "RawLiteral conversion stopped because an internal processing invariant failed.",
            ),
        };
        let mut diagnostic = Diagnostic::new(code, Stage::Structure, message)
            .with_block(Operation::Load)
            .with_detail(
                "completion",
                DetailValue::String(
                    match self.completion() {
                        ValidationCompletion::Complete => "complete",
                        ValidationCompletion::Incomplete => "incomplete",
                    }
                    .to_owned(),
                ),
            );
        match self {
            Self::DuplicateKey { key } => {
                diagnostic = diagnostic.with_detail("key", DetailValue::String(key.clone()));
            }
            Self::ResourceLimitExceeded {
                kind,
                maximum,
                used,
                requested,
                observed,
                span,
            } => {
                diagnostic = diagnostic
                    .with_detail(
                        "limit_kind",
                        DetailValue::String(
                            match kind {
                                RawLiteralLimitKind::Nodes => "raw_literal_nodes",
                                RawLiteralLimitKind::TextBytes => "raw_literal_text_bytes",
                            }
                            .to_owned(),
                        ),
                    )
                    .with_detail("limit", DetailValue::U64(*maximum as u64))
                    .with_detail("used", DetailValue::U64(*used as u64))
                    .with_detail("requested", DetailValue::U64(*requested as u64))
                    .with_detail("observed_at_least", DetailValue::U64(*observed as u64));
                if let Some(span) = span {
                    diagnostic =
                        diagnostic.with_location(Location::default().with_source_span(*span));
                }
            }
            Self::SizeOverflow | Self::AllocationFailed | Self::InvalidDocument => {}
        }
        diagnostic
    }
}

impl From<TryReserveError> for RawLiteralBuildError {
    fn from(_: TryReserveError) -> Self {
        Self::AllocationFailed
    }
}

/// Kind of cumulative resource limit applied while converting JSON Values
/// into owned RawLiterals.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
#[non_exhaustive]
pub enum RawLiteralLimitKind {
    Nodes,
    TextBytes,
}

impl fmt::Display for RawLiteralLimitKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Nodes => "node",
            Self::TextBytes => "owned text byte",
        })
    }
}

/// Cumulative limits for JSON-to-owned RawLiteral conversion.
///
/// `max_total_text_bytes` counts number lexemes and decoded String/Object Key
/// bytes. It is a logical data budget, not a bound on heap usage or RSS.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RawLiteralLimits {
    pub max_total_nodes: usize,
    pub max_total_text_bytes: usize,
}

impl Default for RawLiteralLimits {
    fn default() -> Self {
        Self {
            max_total_nodes: 1_000_000,
            max_total_text_bytes: 64 * 1024 * 1024,
        }
    }
}

/// Transactional cumulative budget used by one higher-level read operation.
/// A failed conversion leaves previously committed usage unchanged.
#[derive(Clone, Debug)]
pub(crate) struct RawLiteralBudget {
    limits: RawLiteralLimits,
    used_nodes: usize,
    used_text_bytes: usize,
}

impl RawLiteralBudget {
    pub(crate) const fn new(limits: RawLiteralLimits) -> Self {
        Self {
            limits,
            used_nodes: 0,
            used_text_bytes: 0,
        }
    }

    #[allow(dead_code)] // The H.5 Reader consumes usage to form its report.
    pub(crate) const fn used(&self) -> (usize, usize) {
        (self.used_nodes, self.used_text_bytes)
    }

    fn begin(&self) -> RawLiteralBudgetTxn {
        RawLiteralBudgetTxn {
            limits: self.limits,
            committed_nodes: self.used_nodes,
            committed_text_bytes: self.used_text_bytes,
            nodes: 0,
            text_bytes: 0,
        }
    }
}

struct RawLiteralBudgetTxn {
    limits: RawLiteralLimits,
    committed_nodes: usize,
    committed_text_bytes: usize,
    nodes: usize,
    text_bytes: usize,
}

impl RawLiteralBudgetTxn {
    fn require_nodes(
        &self,
        additional: usize,
        span: Option<SourceSpan>,
    ) -> Result<(), RawLiteralBuildError> {
        check_budget(
            RawLiteralLimitKind::Nodes,
            self.committed_nodes,
            self.nodes,
            additional,
            self.limits.max_total_nodes,
            span,
        )
    }

    fn add_node(&mut self, span: Option<SourceSpan>) -> Result<(), RawLiteralBuildError> {
        self.require_nodes(1, span)?;
        self.nodes = self
            .nodes
            .checked_add(1)
            .ok_or(RawLiteralBuildError::SizeOverflow)?;
        Ok(())
    }

    fn require_text(
        &self,
        additional: usize,
        span: Option<SourceSpan>,
    ) -> Result<(), RawLiteralBuildError> {
        check_budget(
            RawLiteralLimitKind::TextBytes,
            self.committed_text_bytes,
            self.text_bytes,
            additional,
            self.limits.max_total_text_bytes,
            span,
        )
    }

    fn add_text(
        &mut self,
        additional: usize,
        span: Option<SourceSpan>,
    ) -> Result<(), RawLiteralBuildError> {
        self.require_text(additional, span)?;
        self.text_bytes = self
            .text_bytes
            .checked_add(additional)
            .ok_or(RawLiteralBuildError::SizeOverflow)?;
        Ok(())
    }

    fn commit(self, budget: &mut RawLiteralBudget) -> Result<(), RawLiteralBuildError> {
        // These were checked on every reservation; retain checked arithmetic
        // here so a future caller cannot turn accounting overflow into wrap.
        let used_nodes = budget
            .used_nodes
            .checked_add(self.nodes)
            .ok_or(RawLiteralBuildError::SizeOverflow)?;
        let used_text_bytes = budget
            .used_text_bytes
            .checked_add(self.text_bytes)
            .ok_or(RawLiteralBuildError::SizeOverflow)?;
        budget.used_nodes = used_nodes;
        budget.used_text_bytes = used_text_bytes;
        Ok(())
    }
}

fn check_budget(
    kind: RawLiteralLimitKind,
    committed: usize,
    pending: usize,
    additional: usize,
    maximum: usize,
    span: Option<SourceSpan>,
) -> Result<(), RawLiteralBuildError> {
    let Some(requested) = pending.checked_add(additional) else {
        return Err(RawLiteralBuildError::SizeOverflow);
    };
    let Some(used) = committed.checked_add(pending) else {
        return Err(RawLiteralBuildError::SizeOverflow);
    };
    let Some(total) = committed.checked_add(requested) else {
        return Err(RawLiteralBuildError::SizeOverflow);
    };
    if total > maximum {
        return Err(RawLiteralBuildError::ResourceLimitExceeded {
            kind,
            maximum,
            used,
            requested: additional,
            observed: total,
            span,
        });
    }
    Ok(())
}

/// Read-only borrowed access to one value in a [`RawLiteral`].
#[derive(Clone, Copy, Debug)]
pub struct RawLiteralRef<'a> {
    literal: &'a RawLiteral,
    id: RawNodeId,
}

/// Iterator over array elements in their stored order.
#[derive(Debug)]
pub struct RawArrayIter<'a> {
    literal: &'a RawLiteral,
    ids: slice::Iter<'a, RawNodeId>,
}

impl<'a> Iterator for RawArrayIter<'a> {
    type Item = RawLiteralRef<'a>;

    fn next(&mut self) -> Option<Self::Item> {
        self.ids.next().map(|id| RawLiteralRef {
            literal: self.literal,
            id: *id,
        })
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.ids.size_hint()
    }
}

impl ExactSizeIterator for RawArrayIter<'_> {}

/// Iterator over object members in decoded UTF-8 key order.
#[derive(Debug)]
pub struct RawObjectIter<'a> {
    literal: &'a RawLiteral,
    members: slice::Iter<'a, RawMember>,
}

impl<'a> Iterator for RawObjectIter<'a> {
    type Item = (&'a str, RawLiteralRef<'a>);

    fn next(&mut self) -> Option<Self::Item> {
        self.members.next().map(|member| {
            (
                member.key.as_str(),
                RawLiteralRef {
                    literal: self.literal,
                    id: member.value,
                },
            )
        })
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.members.size_hint()
    }
}

impl ExactSizeIterator for RawObjectIter<'_> {}

impl RawLiteral {
    /// Construct the JSON null value.
    pub fn null() -> Result<Self, RawLiteralBuildError> {
        Self::scalar(RawNode::Null)
    }

    /// Construct a JSON boolean value.
    pub fn boolean(value: bool) -> Result<Self, RawLiteralBuildError> {
        Self::scalar(RawNode::Bool(value))
    }

    /// Construct a JSON number from an already validated lexical token.
    pub fn number(value: JsonNumberToken) -> Result<Self, RawLiteralBuildError> {
        Self::scalar(RawNode::Number(value))
    }

    /// Construct a JSON string without changing its decoded contents.
    pub fn string(value: String) -> Result<Self, RawLiteralBuildError> {
        Self::scalar(RawNode::String(value))
    }

    fn scalar(node: RawNode) -> Result<Self, RawLiteralBuildError> {
        let mut nodes = Vec::new();
        nodes.try_reserve_exact(1)?;
        nodes.push(node);
        Ok(Self { nodes })
    }

    /// Combine values into an array, retaining their order.
    ///
    /// Child arenas are consumed and their node IDs are rebased. Repeatedly
    /// wrapping a growing value can therefore copy increasingly large arenas;
    /// parsed documents use a direct single-pass conversion instead.
    pub fn array(values: Vec<Self>) -> Result<Self, RawLiteralBuildError> {
        let total = checked_node_total(values.iter().map(|value| value.nodes.len()))?;
        let mut nodes = Vec::new();
        nodes.try_reserve_exact(total)?;
        let mut elements = Vec::new();
        elements.try_reserve_exact(values.len())?;
        for value in values {
            let offset = nodes.len();
            let root = checked_node_offset(
                offset,
                value
                    .nodes
                    .len()
                    .checked_sub(1)
                    .ok_or(RawLiteralBuildError::InvalidDocument)?,
            )?;
            elements.push(RawNodeId(root));
            append_rebased(&mut nodes, value.nodes, offset)?;
        }
        nodes.push(RawNode::Array(elements));
        Ok(Self { nodes })
    }

    /// Combine decoded object members, rejecting duplicate keys and sorting
    /// them by UTF-8 byte order before post-order arena construction.
    ///
    /// Child arenas are consumed and their node IDs are rebased. Repeatedly
    /// wrapping a growing value can therefore copy increasingly large arenas;
    /// parsed documents use a direct single-pass conversion instead.
    pub fn object(mut members: Vec<(String, Self)>) -> Result<Self, RawLiteralBuildError> {
        members.sort_unstable_by(|left, right| left.0.cmp(&right.0));
        for pair in members.windows(2) {
            if pair[0].0 == pair[1].0 {
                return Err(RawLiteralBuildError::DuplicateKey {
                    key: try_clone_str(&pair[0].0)?,
                });
            }
        }
        let total = checked_node_total(members.iter().map(|(_, value)| value.nodes.len()))?;
        let mut nodes = Vec::new();
        nodes.try_reserve_exact(total)?;
        let mut output = Vec::new();
        output.try_reserve_exact(members.len())?;
        for (key, value) in members {
            let offset = nodes.len();
            let root = checked_node_offset(
                offset,
                value
                    .nodes
                    .len()
                    .checked_sub(1)
                    .ok_or(RawLiteralBuildError::InvalidDocument)?,
            )?;
            output.push(RawMember {
                key,
                value: RawNodeId(root),
            });
            append_rebased(&mut nodes, value.nodes, offset)?;
        }
        nodes.push(RawNode::Object(output));
        Ok(Self { nodes })
    }

    /// Return a read-only view of the root value.
    pub fn root(&self) -> RawLiteralRef<'_> {
        RawLiteralRef {
            literal: self,
            id: RawNodeId(self.nodes.len() - 1),
        }
    }

    /// Number of nodes in the flat post-order arena.
    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    /// The H.5 Project Reader will use this internal conversion entry point.
    #[allow(dead_code)]
    pub(crate) fn from_json_subtree(
        document: &JsonDocument<'_>,
        root: JsonNodeId,
    ) -> Result<Self, RawLiteralBuildError> {
        let mut budget = RawLiteralBudget::new(RawLiteralLimits::default());
        Self::from_json_subtree_with_budget(document, root, &mut budget)
    }

    pub(crate) fn from_json_subtree_with_budget(
        document: &JsonDocument<'_>,
        root: JsonNodeId,
        budget: &mut RawLiteralBudget,
    ) -> Result<Self, RawLiteralBuildError> {
        enum Task {
            Visit(JsonNodeId),
            FinishArray(usize),
            FinishObject(Vec<String>),
        }

        let mut transaction = budget.begin();
        let mut tasks = Vec::new();
        tasks.try_reserve(1)?;
        tasks.push(Task::Visit(root));
        let mut completed = Vec::<RawNodeId>::new();
        let mut nodes = Vec::<RawNode>::new();

        while let Some(task) = tasks.pop() {
            match task {
                Task::Visit(id) => {
                    let node = document
                        .node(id)
                        .ok_or(RawLiteralBuildError::InvalidDocument)?;
                    transaction.add_node(Some(node.span))?;
                    match &node.value {
                        JsonValue::Null => push_node(&mut nodes, &mut completed, RawNode::Null)?,
                        JsonValue::Bool(value) => {
                            push_node(&mut nodes, &mut completed, RawNode::Bool(*value))?
                        }
                        JsonValue::Number(value) => {
                            transaction.add_text(value.as_str().len(), Some(node.span))?;
                            let number = JsonNumberToken::try_from_validated(*value)?;
                            push_node(&mut nodes, &mut completed, RawNode::Number(number))?;
                        }
                        JsonValue::String(value) => {
                            transaction.add_text(value.len(), Some(node.span))?;
                            let string = try_clone_str(value.as_ref())?;
                            push_node(&mut nodes, &mut completed, RawNode::String(string))?;
                        }
                        JsonValue::Array(children) => {
                            transaction.require_nodes(children.len(), Some(node.span))?;
                            tasks.try_reserve(
                                children
                                    .len()
                                    .checked_add(1)
                                    .ok_or(RawLiteralBuildError::SizeOverflow)?,
                            )?;
                            tasks.push(Task::FinishArray(children.len()));
                            for child in children.iter().rev() {
                                tasks.push(Task::Visit(*child));
                            }
                        }
                        JsonValue::Object(members) => {
                            transaction.require_nodes(members.len(), Some(node.span))?;
                            let mut order = Vec::new();
                            order.try_reserve_exact(members.len())?;
                            order.extend(0..members.len());
                            order.sort_unstable_by(|left, right| {
                                members[*left].key.cmp(&members[*right].key)
                            });
                            let mut keys = Vec::new();
                            for index in order.iter().copied() {
                                transaction.add_text(
                                    members[index].key.len(),
                                    Some(members[index].key_span),
                                )?;
                            }
                            keys.try_reserve_exact(members.len())?;
                            for index in order.iter().copied() {
                                keys.push(try_clone_str(members[index].key.as_ref())?);
                            }
                            tasks.try_reserve(
                                members
                                    .len()
                                    .checked_add(1)
                                    .ok_or(RawLiteralBuildError::SizeOverflow)?,
                            )?;
                            tasks.push(Task::FinishObject(keys));
                            for index in order.into_iter().rev() {
                                tasks.push(Task::Visit(members[index].value));
                            }
                        }
                    }
                }
                Task::FinishArray(count) => {
                    let mut children = Vec::new();
                    children.try_reserve_exact(count)?;
                    for _ in 0..count {
                        children.push(
                            completed
                                .pop()
                                .ok_or(RawLiteralBuildError::InvalidDocument)?,
                        );
                    }
                    children.reverse();
                    push_node(&mut nodes, &mut completed, RawNode::Array(children))?;
                }
                Task::FinishObject(keys) => {
                    let mut members = Vec::new();
                    members.try_reserve_exact(keys.len())?;
                    for key in keys.into_iter().rev() {
                        let value = completed
                            .pop()
                            .ok_or(RawLiteralBuildError::InvalidDocument)?;
                        members.push(RawMember { key, value });
                    }
                    members.reverse();
                    push_node(&mut nodes, &mut completed, RawNode::Object(members))?;
                }
            }
        }
        if completed.len() != 1 || completed[0].0.checked_add(1) != Some(nodes.len()) {
            return Err(RawLiteralBuildError::InvalidDocument);
        }
        transaction.commit(budget)?;
        Ok(Self { nodes })
    }
}

fn push_node(
    nodes: &mut Vec<RawNode>,
    completed: &mut Vec<RawNodeId>,
    node: RawNode,
) -> Result<(), RawLiteralBuildError> {
    nodes.try_reserve(1)?;
    completed.try_reserve(1)?;
    let id = RawNodeId(nodes.len());
    nodes.push(node);
    completed.push(id);
    Ok(())
}

fn checked_node_total(
    child_lengths: impl IntoIterator<Item = usize>,
) -> Result<usize, RawLiteralBuildError> {
    child_lengths.into_iter().try_fold(1_usize, |sum, length| {
        sum.checked_add(length)
            .ok_or(RawLiteralBuildError::SizeOverflow)
    })
}

fn checked_node_offset(offset: usize, child_id: usize) -> Result<usize, RawLiteralBuildError> {
    offset
        .checked_add(child_id)
        .ok_or(RawLiteralBuildError::SizeOverflow)
}

fn append_rebased(
    output: &mut Vec<RawNode>,
    nodes: Vec<RawNode>,
    offset: usize,
) -> Result<(), RawLiteralBuildError> {
    for mut node in nodes {
        match &mut node {
            RawNode::Array(children) => {
                for child in children {
                    child.0 = checked_node_offset(offset, child.0)?;
                }
            }
            RawNode::Object(members) => {
                for member in members {
                    member.value.0 = checked_node_offset(offset, member.value.0)?;
                }
            }
            RawNode::Null | RawNode::Bool(_) | RawNode::Number(_) | RawNode::String(_) => {}
        }
        output.push(node);
    }
    Ok(())
}

fn try_clone_str(value: &str) -> Result<String, RawLiteralBuildError> {
    let mut output = String::new();
    output.try_reserve_exact(value.len())?;
    output.push_str(value);
    Ok(output)
}

impl<'a> RawLiteralRef<'a> {
    fn node(self) -> &'a RawNode {
        &self.literal.nodes[self.id.0]
    }

    pub fn kind(self) -> RawLiteralKind {
        match self.node() {
            RawNode::Null => RawLiteralKind::Null,
            RawNode::Bool(_) => RawLiteralKind::Boolean,
            RawNode::Number(_) => RawLiteralKind::Number,
            RawNode::String(_) => RawLiteralKind::String,
            RawNode::Array(_) => RawLiteralKind::Array,
            RawNode::Object(_) => RawLiteralKind::Object,
        }
    }

    pub fn as_bool(self) -> Option<bool> {
        match self.node() {
            RawNode::Bool(value) => Some(*value),
            _ => None,
        }
    }

    pub fn as_number(self) -> Option<JsonNumberRef<'a>> {
        match self.node() {
            RawNode::Number(value) => Some(value.as_number_ref()),
            _ => None,
        }
    }

    pub fn as_str(self) -> Option<&'a str> {
        match self.node() {
            RawNode::String(value) => Some(value),
            _ => None,
        }
    }

    pub fn as_array(self) -> Option<RawArrayIter<'a>> {
        match self.node() {
            RawNode::Array(values) => Some(RawArrayIter {
                literal: self.literal,
                ids: values.iter(),
            }),
            _ => None,
        }
    }

    pub fn array_len(self) -> Option<usize> {
        match self.node() {
            RawNode::Array(values) => Some(values.len()),
            _ => None,
        }
    }

    pub fn get_index(self, index: usize) -> Option<RawLiteralRef<'a>> {
        match self.node() {
            RawNode::Array(values) => values.get(index).map(|id| RawLiteralRef {
                literal: self.literal,
                id: *id,
            }),
            _ => None,
        }
    }

    pub fn as_object(self) -> Option<RawObjectIter<'a>> {
        match self.node() {
            RawNode::Object(members) => Some(RawObjectIter {
                literal: self.literal,
                members: members.iter(),
            }),
            _ => None,
        }
    }

    pub fn object_len(self) -> Option<usize> {
        match self.node() {
            RawNode::Object(members) => Some(members.len()),
            _ => None,
        }
    }

    pub fn get(self, key: &str) -> Option<RawLiteralRef<'a>> {
        let RawNode::Object(members) = self.node() else {
            return None;
        };
        let index = members
            .binary_search_by(|member| member.key.as_str().cmp(key))
            .ok()?;
        Some(RawLiteralRef {
            literal: self.literal,
            id: members[index].value,
        })
    }
}

/// Internal JSON-to-owned conversion used by H.2e tests and the future Reader.
#[allow(dead_code)]
pub(crate) fn raw_literal_from_json(
    document: &JsonDocument<'_>,
    root: JsonNodeId,
) -> Result<RawLiteral, RawLiteralBuildError> {
    RawLiteral::from_json_subtree(document, root)
}

#[allow(dead_code)] // Reserved for the H.5 Reader's shared per-read budget.
pub(crate) fn raw_literal_from_json_with_budget(
    document: &JsonDocument<'_>,
    root: JsonNodeId,
    budget: &mut RawLiteralBudget,
) -> Result<RawLiteral, RawLiteralBuildError> {
    RawLiteral::from_json_subtree_with_budget(document, root, budget)
}

#[cfg(test)]
mod tests;
