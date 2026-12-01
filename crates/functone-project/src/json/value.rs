use std::borrow::Cow;

use crate::diagnostic::SourceSpan;
use crate::types::JsonNumberRef;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub(super) struct JsonNodeId(pub(super) usize);

impl JsonNodeId {
    pub(super) const fn index(self) -> usize {
        self.0
    }
}

#[derive(Debug)]
pub(super) struct JsonDocument<'a> {
    source: &'a str,
    nodes: Vec<JsonNode<'a>>,
    root: JsonNodeId,
}

impl<'a> JsonDocument<'a> {
    pub(super) fn new(source: &'a str, nodes: Vec<JsonNode<'a>>, root: JsonNodeId) -> Self {
        Self {
            source,
            nodes,
            root,
        }
    }

    pub(super) fn source(&self) -> &'a str {
        self.source
    }

    pub(super) const fn root(&self) -> JsonNodeId {
        self.root
    }

    pub(super) fn node(&self, id: JsonNodeId) -> Option<&JsonNode<'a>> {
        self.nodes.get(id.index())
    }

    pub(super) fn node_count(&self) -> usize {
        self.nodes.len()
    }

    pub(super) fn nodes(&self) -> &[JsonNode<'a>] {
        &self.nodes
    }

    pub(super) fn member<'d>(&'d self, id: JsonNodeId, key: &str) -> Option<&'d JsonMember<'a>> {
        match &self.node(id)?.value {
            JsonValue::Object(members) => members.iter().find(|member| member.key == key),
            _ => None,
        }
    }
}

#[derive(Debug)]
pub(super) struct JsonNode<'a> {
    pub(super) span: SourceSpan,
    pub(super) value: JsonValue<'a>,
}

#[derive(Debug)]
pub(super) enum JsonValue<'a> {
    Null,
    Bool(bool),
    Number(JsonNumberRef<'a>),
    String(Cow<'a, str>),
    Array(Vec<JsonNodeId>),
    Object(Vec<JsonMember<'a>>),
}

#[derive(Clone, Debug)]
pub(super) struct JsonMember<'a> {
    pub(super) key: Cow<'a, str>,
    pub(super) key_span: SourceSpan,
    pub(super) value: JsonNodeId,
}
