use std::borrow::Cow;

use crate::diagnostic::SourceSpan;
use crate::types::JsonNumberRef;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub(crate) struct JsonNodeId(pub(crate) usize);

impl JsonNodeId {
    pub(crate) const fn index(self) -> usize {
        self.0
    }
}

#[derive(Debug)]
pub(crate) struct JsonDocument<'a> {
    #[cfg(test)]
    source: &'a str,
    nodes: Vec<JsonNode<'a>>,
    root: JsonNodeId,
}

impl<'a> JsonDocument<'a> {
    pub(crate) fn new(source: &'a str, nodes: Vec<JsonNode<'a>>, root: JsonNodeId) -> Self {
        #[cfg(not(test))]
        let _ = source;
        Self {
            #[cfg(test)]
            source,
            nodes,
            root,
        }
    }

    #[cfg(test)]
    pub(crate) fn source(&self) -> &'a str {
        self.source
    }

    pub(crate) const fn root(&self) -> JsonNodeId {
        self.root
    }

    pub(crate) fn node(&self, id: JsonNodeId) -> Option<&JsonNode<'a>> {
        self.nodes.get(id.index())
    }

    #[cfg(test)]
    pub(super) fn node_count(&self) -> usize {
        self.nodes.len()
    }

    #[cfg(test)]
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
pub(crate) struct JsonNode<'a> {
    pub(crate) span: SourceSpan,
    pub(crate) value: JsonValue<'a>,
}

#[derive(Debug)]
pub(crate) enum JsonValue<'a> {
    Null,
    Bool(bool),
    Number(JsonNumberRef<'a>),
    String(Cow<'a, str>),
    Array(Vec<JsonNodeId>),
    Object(Vec<JsonMember<'a>>),
}

#[derive(Clone, Debug)]
pub(crate) struct JsonMember<'a> {
    pub(crate) key: Cow<'a, str>,
    pub(crate) key_span: SourceSpan,
    pub(crate) value: JsonNodeId,
}
