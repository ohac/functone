use std::borrow::Cow;
#[cfg(test)]
use std::cell::Cell;
use std::collections::BTreeMap;

#[cfg(test)]
use crate::diagnostic::{CheckStatus, ValidationCompletion};

use crate::diagnostic::{
    Code, DetailValue, Diagnostic, JsonPointer, Location, Operation, RelatedLocation, SourceSpan,
    Stage,
};
use crate::types::JsonNumberRef;

use super::{
    error::{JsonError, JsonErrorKind, LimitExceeded, LimitKind, Utf8ErrorInfo},
    lexer::Lexer,
    limits::JsonLimits,
    string::decode_json_string,
    token::{Token, TokenKind},
    value::{JsonDocument, JsonMember, JsonNode, JsonNodeId, JsonValue},
};

#[cfg(test)]
thread_local! {
    static POINTER_BUILDS: Cell<usize> = const { Cell::new(0) };
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct JsonParseError {
    pub(crate) kind: JsonErrorKind,
    pub(super) span: Option<SourceSpan>,
    pub(super) pointer: Option<JsonPointer>,
    pub(super) limit: Option<LimitExceeded>,
    pub(super) utf8: Option<Utf8ErrorInfo>,
    context: Option<Box<ParseErrorContext>>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct ParseErrorContext {
    duplicate_key: Option<String>,
    first_key_span: Option<SourceSpan>,
    expected_token: Option<TokenKind>,
    actual_token: Option<TokenKind>,
}

impl JsonParseError {
    fn from_lexer(error: JsonError, pointer: Option<JsonPointer>) -> Self {
        Self {
            kind: error.kind,
            span: error.span,
            pointer,
            limit: error.limit,
            utf8: error.utf8,
            context: None,
        }
    }

    fn parser(
        kind: JsonErrorKind,
        span: Option<SourceSpan>,
        pointer: JsonPointer,
        expected_token: Option<TokenKind>,
        actual_token: Option<TokenKind>,
    ) -> Self {
        Self {
            kind,
            span,
            pointer: Some(pointer),
            limit: None,
            utf8: None,
            context: (expected_token.is_some() || actual_token.is_some()).then(|| {
                Box::new(ParseErrorContext {
                    duplicate_key: None,
                    first_key_span: None,
                    expected_token,
                    actual_token,
                })
            }),
        }
    }

    fn duplicate(key: String, first: SourceSpan, second: SourceSpan, pointer: JsonPointer) -> Self {
        Self {
            kind: JsonErrorKind::DuplicateKey,
            span: Some(second),
            pointer: Some(pointer),
            limit: None,
            utf8: None,
            context: Some(Box::new(ParseErrorContext {
                duplicate_key: Some(key),
                first_key_span: Some(first),
                expected_token: None,
                actual_token: Some(TokenKind::String),
            })),
        }
    }

    #[cfg(test)]
    pub(super) fn check_status(&self) -> CheckStatus {
        CheckStatus::Failed
    }

    #[cfg(test)]
    pub(super) fn completion(&self) -> ValidationCompletion {
        match self.kind {
            JsonErrorKind::ResourceLimitExceeded | JsonErrorKind::AllocationFailed => {
                ValidationCompletion::Incomplete
            }
            _ => ValidationCompletion::Complete,
        }
    }

    pub(super) fn diagnostic(&self) -> Diagnostic {
        let code = match self.kind {
            JsonErrorKind::InvalidUtf8 => Code::InvalidUtf8,
            JsonErrorKind::DuplicateKey => Code::DuplicateKey,
            JsonErrorKind::ResourceLimitExceeded => Code::ResourceLimitExceeded,
            JsonErrorKind::AllocationFailed => Code::AllocationFailed,
            _ => Code::InvalidJson,
        };
        let mut diagnostic = Diagnostic::new(code, Stage::Parse, diagnostic_message(self.kind))
            .with_block(Operation::Load)
            .with_detail(
                "error_kind",
                DetailValue::String(error_kind_id(self.kind).to_owned()),
            );
        if let Some(pointer) = &self.pointer {
            let mut location = Location::at_pointer(pointer.clone());
            if let Some(span) = self.span {
                location = location.with_source_span(span);
            }
            diagnostic = diagnostic.with_location(location);
        } else if let Some(span) = self.span {
            diagnostic = diagnostic.with_location(Location::default().with_source_span(span));
        }
        if let Some(first) = self
            .context
            .as_deref()
            .and_then(|context| context.first_key_span)
        {
            let mut related = Location::default().with_source_span(first);
            if let Some(pointer) = &self.pointer {
                related.pointer = Some(pointer.clone());
            }
            diagnostic = diagnostic.with_related(
                RelatedLocation::new(related).with_message("First occurrence of this key."),
            );
        }
        if let Some(key) = self
            .context
            .as_deref()
            .and_then(|context| context.duplicate_key.as_ref())
        {
            diagnostic = diagnostic.with_detail("key", DetailValue::String(key.clone()));
        }
        if let Some(expected) = self
            .context
            .as_deref()
            .and_then(|context| context.expected_token)
        {
            diagnostic = diagnostic.with_detail(
                "expected_token",
                DetailValue::String(token_id(expected).to_owned()),
            );
        }
        if let Some(actual) = self
            .context
            .as_deref()
            .and_then(|context| context.actual_token)
        {
            diagnostic = diagnostic.with_detail(
                "actual_token",
                DetailValue::String(token_id(actual).to_owned()),
            );
        }
        if let Some(info) = self.utf8 {
            diagnostic =
                diagnostic.with_detail("byte_offset", DetailValue::U64(info.valid_up_to as u64));
            if let Some(length) = info.error_len {
                diagnostic =
                    diagnostic.with_detail("invalid_byte_length", DetailValue::U64(length as u64));
            } else {
                diagnostic =
                    diagnostic.with_detail("incomplete_utf8_sequence", DetailValue::Bool(true));
            }
        }
        if let Some(limit) = self.limit {
            diagnostic = diagnostic
                .with_detail(
                    "limit_kind",
                    DetailValue::String(limit_id(limit.kind).to_owned()),
                )
                .with_detail("limit", DetailValue::U64(limit.maximum as u64))
                .with_detail("observed_at_least", DetailValue::U64(limit.observed as u64));
        }
        diagnostic
    }
}

fn diagnostic_message(kind: JsonErrorKind) -> &'static str {
    match kind {
        JsonErrorKind::InvalidUtf8 => "Input is not valid UTF-8.",
        JsonErrorKind::UnexpectedBom => "A UTF-8 BOM is not permitted.",
        JsonErrorKind::UnexpectedCharacter | JsonErrorKind::InvalidLiteral => {
            "Input contains an invalid JSON token."
        }
        JsonErrorKind::UnexpectedEof => "Input ended before the JSON document was complete.",
        JsonErrorKind::InvalidNumber => "Input contains an invalid JSON number.",
        JsonErrorKind::InvalidString
        | JsonErrorKind::InvalidEscape
        | JsonErrorKind::InvalidUnicode
        | JsonErrorKind::UnescapedControlCharacter => "Input contains an invalid JSON string.",
        JsonErrorKind::InvalidSpan => "A JSON source span was invalid.",
        JsonErrorKind::AllocationFailed => "Memory allocation required for parsing failed.",
        JsonErrorKind::ResourceLimitExceeded => "A JSON parsing resource limit was exceeded.",
        JsonErrorKind::UnexpectedToken => "A JSON token appeared where it was not allowed.",
        JsonErrorKind::TrailingContent => "Content follows the root JSON value.",
        JsonErrorKind::DuplicateKey => "An object contains a duplicate decoded key.",
        JsonErrorKind::LexerAlreadyFailed => "JSON lexing stopped after a prior error.",
    }
}

fn error_kind_id(kind: JsonErrorKind) -> &'static str {
    match kind {
        JsonErrorKind::InvalidUtf8 => "invalid_utf8",
        JsonErrorKind::UnexpectedBom => "unexpected_bom",
        JsonErrorKind::UnexpectedCharacter => "unexpected_character",
        JsonErrorKind::UnexpectedEof => "unexpected_eof",
        JsonErrorKind::InvalidNumber => "invalid_number",
        JsonErrorKind::InvalidLiteral => "invalid_literal",
        JsonErrorKind::InvalidString => "invalid_string",
        JsonErrorKind::InvalidEscape => "invalid_escape",
        JsonErrorKind::InvalidUnicode => "invalid_unicode",
        JsonErrorKind::UnescapedControlCharacter => "unescaped_control_character",
        JsonErrorKind::InvalidSpan => "invalid_span",
        JsonErrorKind::AllocationFailed => "allocation_failed",
        JsonErrorKind::ResourceLimitExceeded => "resource_limit_exceeded",
        JsonErrorKind::UnexpectedToken => "unexpected_token",
        JsonErrorKind::TrailingContent => "trailing_content",
        JsonErrorKind::DuplicateKey => "duplicate_key",
        JsonErrorKind::LexerAlreadyFailed => "lexer_already_failed",
    }
}

fn token_id(kind: TokenKind) -> &'static str {
    match kind {
        TokenKind::BeginObject => "begin_object",
        TokenKind::EndObject => "end_object",
        TokenKind::BeginArray => "begin_array",
        TokenKind::EndArray => "end_array",
        TokenKind::Colon => "colon",
        TokenKind::Comma => "comma",
        TokenKind::String => "string",
        TokenKind::Number => "number",
        TokenKind::True => "true",
        TokenKind::False => "false",
        TokenKind::Null => "null",
        TokenKind::Eof => "eof",
    }
}

fn limit_id(kind: LimitKind) -> &'static str {
    match kind {
        LimitKind::InputSize => "input_bytes",
        LimitKind::NumberToken => "number_bytes",
        LimitKind::StringToken => "string_bytes",
        LimitKind::NestingDepth => "nesting_depth",
        LimitKind::NodeCount => "node_count",
    }
}

#[derive(Clone, Debug)]
enum Frame<'a> {
    Object(ObjectFrame<'a>),
    Array(ArrayFrame),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ObjectState {
    KeyOrEnd,
    KeyAfterComma,
    Colon,
    Value,
    AwaitChild,
    CommaOrEnd,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ArrayState {
    ValueOrEnd,
    ValueAfterComma,
    AwaitChild,
    CommaOrEnd,
}

#[derive(Clone, Debug)]
struct PendingKey<'a> {
    key: Cow<'a, str>,
    span: SourceSpan,
}

#[derive(Clone, Debug)]
struct ObjectFrame<'a> {
    start: usize,
    path_segment: Option<PathPart>,
    state: ObjectState,
    pending: Option<PendingKey<'a>>,
    members: Vec<JsonMember<'a>>,
    seen: BTreeMap<Cow<'a, str>, SourceSpan>,
}

#[derive(Clone, Debug)]
struct ArrayFrame {
    start: usize,
    path_segment: Option<PathPart>,
    state: ArrayState,
    values: Vec<JsonNodeId>,
}

#[derive(Clone, Debug)]
enum PathPart {
    Key(String),
    Index(usize),
}

impl PathPart {
    fn append_to(&self, pointer: &mut JsonPointer) {
        match self {
            Self::Key(key) => pointer.push_key(key.clone()),
            Self::Index(index) => pointer.push_index(*index),
        }
    }
}

struct Parser<'a> {
    lexer: Lexer<'a>,
    source: &'a str,
    limits: JsonLimits,
    frames: Vec<Frame<'a>>,
    nodes: Vec<JsonNode<'a>>,
    consumed_nodes: usize,
    root: Option<JsonNodeId>,
}

pub(crate) fn parse_json(
    input: &[u8],
    limits: JsonLimits,
) -> Result<JsonDocument<'_>, JsonParseError> {
    let lexer = Lexer::new(input, limits).map_err(|error| {
        let pointer = (error.kind == JsonErrorKind::UnexpectedBom).then(JsonPointer::root);
        JsonParseError::from_lexer(error, pointer)
    })?;
    let source = lexer.source();
    Parser {
        lexer,
        source,
        limits,
        frames: Vec::new(),
        nodes: Vec::new(),
        consumed_nodes: 0,
        root: None,
    }
    .parse()
}

impl<'a> Parser<'a> {
    fn parse(mut self) -> Result<JsonDocument<'a>, JsonParseError> {
        loop {
            if let Some(root) = self.root {
                let token = self.next(PointerTarget::Root)?;
                if token.kind != TokenKind::Eof {
                    return Err(JsonParseError::parser(
                        JsonErrorKind::TrailingContent,
                        Some(token.span),
                        JsonPointer::root(),
                        Some(TokenKind::Eof),
                        Some(token.kind),
                    ));
                }
                debug_assert!(self.frames.is_empty());
                debug_assert_eq!(self.nodes.len(), self.consumed_nodes);
                return Ok(JsonDocument::new(self.source, self.nodes, root));
            }

            if self.frames.is_empty() {
                let token = self.next(PointerTarget::Root)?;
                self.begin_value(token)?;
                continue;
            }

            let Some(state) = self.current_state() else {
                return Err(JsonParseError::parser(
                    JsonErrorKind::UnexpectedToken,
                    None,
                    JsonPointer::root(),
                    None,
                    None,
                ));
            };
            let token = self.next(PointerTarget::Current)?;
            match state {
                FrameState::Object(ObjectState::KeyOrEnd) => {
                    if token.kind == TokenKind::EndObject {
                        self.close_object(token)?;
                    } else if token.kind == TokenKind::String {
                        self.read_object_key(token)?;
                    } else {
                        return Err(unexpected(
                            token,
                            self.pointer_for_state(),
                            Some(TokenKind::String),
                        ));
                    }
                }
                FrameState::Object(ObjectState::KeyAfterComma) => {
                    if token.kind == TokenKind::String {
                        self.read_object_key(token)?;
                    } else {
                        return Err(unexpected(
                            token,
                            self.pointer_for_state(),
                            Some(TokenKind::String),
                        ));
                    }
                }
                FrameState::Object(ObjectState::Colon) => {
                    if token.kind == TokenKind::Colon {
                        self.set_object_state(ObjectState::Value);
                    } else {
                        return Err(unexpected(
                            token,
                            self.pointer_for_state(),
                            Some(TokenKind::Colon),
                        ));
                    }
                }
                FrameState::Object(ObjectState::Value) => self.begin_value(token)?,
                FrameState::Object(ObjectState::AwaitChild) => {
                    return Err(unexpected(token, self.pointer_for_state(), None));
                }
                FrameState::Object(ObjectState::CommaOrEnd) => match token.kind {
                    TokenKind::Comma => self.set_object_state(ObjectState::KeyAfterComma),
                    TokenKind::EndObject => self.close_object(token)?,
                    _ => {
                        return Err(unexpected(
                            token,
                            self.pointer_for_state(),
                            Some(TokenKind::Comma),
                        ));
                    }
                },
                FrameState::Array(ArrayState::ValueOrEnd) => {
                    if token.kind == TokenKind::EndArray {
                        self.close_array(token)?;
                    } else {
                        self.begin_value(token)?;
                    }
                }
                FrameState::Array(ArrayState::ValueAfterComma) => self.begin_value(token)?,
                FrameState::Array(ArrayState::AwaitChild) => {
                    return Err(unexpected(token, self.pointer_for_state(), None));
                }
                FrameState::Array(ArrayState::CommaOrEnd) => match token.kind {
                    TokenKind::Comma => self.set_array_state(ArrayState::ValueAfterComma),
                    TokenKind::EndArray => self.close_array(token)?,
                    _ => {
                        return Err(unexpected(
                            token,
                            self.pointer_for_state(),
                            Some(TokenKind::Comma),
                        ));
                    }
                },
            }
        }
    }

    fn begin_value(&mut self, token: Token) -> Result<(), JsonParseError> {
        if !matches!(
            token.kind,
            TokenKind::Null
                | TokenKind::True
                | TokenKind::False
                | TokenKind::Number
                | TokenKind::String
                | TokenKind::BeginObject
                | TokenKind::BeginArray
        ) {
            let pointer = self.pointer_for_state();
            return Err(unexpected(token, pointer, None));
        }
        if let Some(parent) = self.frames.last_mut() {
            match parent {
                Frame::Object(frame) => frame.state = ObjectState::AwaitChild,
                Frame::Array(frame) => frame.state = ArrayState::AwaitChild,
            }
        }
        self.consume_node(token.span)?;
        match token.kind {
            TokenKind::Null => self.complete_scalar(JsonValue::Null, token.span),
            TokenKind::True => self.complete_scalar(JsonValue::Bool(true), token.span),
            TokenKind::False => self.complete_scalar(JsonValue::Bool(false), token.span),
            TokenKind::Number => {
                let lexeme = token.lexeme(self.source).ok_or_else(|| {
                    self.parser_error(
                        JsonErrorKind::InvalidSpan,
                        token.span,
                        None,
                        Some(token.kind),
                    )
                })?;
                self.complete_scalar(
                    JsonValue::Number(JsonNumberRef::from_validated(lexeme)),
                    token.span,
                )
            }
            TokenKind::String => {
                let value =
                    decode_json_string(self.source, token.span, self.limits.max_string_bytes)
                        .map_err(|error| {
                            JsonParseError::from_lexer(error, Some(self.pointer_for_state()))
                        })?;
                self.complete_scalar(JsonValue::String(value), token.span)
            }
            TokenKind::BeginObject => self.open_object(token),
            TokenKind::BeginArray => self.open_array(token),
            _ => Err(unexpected(token, self.pointer_for_state(), None)),
        }
    }

    fn consume_node(&mut self, span: SourceSpan) -> Result<(), JsonParseError> {
        if self.consumed_nodes >= self.limits.max_nodes {
            return Err(JsonParseError::from_lexer(
                JsonError::resource(
                    Some(self.source),
                    Some((span.start(), span.end())),
                    LimitKind::NodeCount,
                    self.limits.max_nodes,
                    self.consumed_nodes.saturating_add(1),
                ),
                Some(self.pointer_for_state()),
            ));
        }
        self.consumed_nodes = self.consumed_nodes.checked_add(1).ok_or_else(|| {
            JsonParseError::from_lexer(
                JsonError::resource(
                    Some(self.source),
                    Some((span.start(), span.end())),
                    LimitKind::NodeCount,
                    self.limits.max_nodes,
                    usize::MAX,
                ),
                Some(self.pointer_for_state()),
            )
        })?;
        Ok(())
    }

    fn open_object(&mut self, token: Token) -> Result<(), JsonParseError> {
        self.check_depth(token.span)?;
        let path_segment = self.take_child_path_segment();
        self.frames
            .try_reserve(1)
            .map_err(|_| self.allocation_error(token.span))?;
        if let Some(parent) = self.frames.last_mut() {
            match parent {
                Frame::Object(frame) => frame.state = ObjectState::AwaitChild,
                Frame::Array(frame) => frame.state = ArrayState::AwaitChild,
            }
        }
        self.frames.push(Frame::Object(ObjectFrame {
            start: token.span.start(),
            path_segment,
            state: ObjectState::KeyOrEnd,
            pending: None,
            members: Vec::new(),
            seen: BTreeMap::new(),
        }));
        Ok(())
    }

    fn open_array(&mut self, token: Token) -> Result<(), JsonParseError> {
        self.check_depth(token.span)?;
        let path_segment = self.take_child_path_segment();
        self.frames
            .try_reserve(1)
            .map_err(|_| self.allocation_error(token.span))?;
        if let Some(parent) = self.frames.last_mut() {
            match parent {
                Frame::Object(frame) => frame.state = ObjectState::AwaitChild,
                Frame::Array(frame) => frame.state = ArrayState::AwaitChild,
            }
        }
        self.frames.push(Frame::Array(ArrayFrame {
            start: token.span.start(),
            path_segment,
            state: ArrayState::ValueOrEnd,
            values: Vec::new(),
        }));
        Ok(())
    }

    fn check_depth(&self, span: SourceSpan) -> Result<(), JsonParseError> {
        let observed = self.frames.len().saturating_add(1);
        if observed > self.limits.max_depth {
            return Err(JsonParseError::from_lexer(
                JsonError::resource(
                    Some(self.source),
                    Some((span.start(), span.end())),
                    LimitKind::NestingDepth,
                    self.limits.max_depth,
                    observed,
                ),
                Some(self.pointer_for_state()),
            ));
        }
        Ok(())
    }

    fn read_object_key(&mut self, token: Token) -> Result<(), JsonParseError> {
        if self.consumed_nodes >= self.limits.max_nodes {
            return Err(JsonParseError::from_lexer(
                JsonError::resource(
                    Some(self.source),
                    Some((token.span.start(), token.span.end())),
                    LimitKind::NodeCount,
                    self.limits.max_nodes,
                    self.consumed_nodes.saturating_add(1),
                ),
                Some(self.pointer_for_state()),
            ));
        }
        let key = decode_json_string(self.source, token.span, self.limits.max_string_bytes)
            .map_err(|error| JsonParseError::from_lexer(error, Some(self.pointer_for_state())))?;
        let Some(Frame::Object(frame)) = self.frames.last_mut() else {
            return Err(unexpected(
                token,
                self.pointer_for_state(),
                Some(TokenKind::String),
            ));
        };
        if let Some(first) = frame.seen.get(key.as_ref()).copied() {
            let mut pointer = self.pointer_for_state();
            pointer.push_key(key.to_string());
            return Err(JsonParseError::duplicate(
                key.into_owned(),
                first,
                token.span,
                pointer,
            ));
        }
        frame.seen.insert(key.clone(), token.span);
        frame.pending = Some(PendingKey {
            key,
            span: token.span,
        });
        frame.state = ObjectState::Colon;
        Ok(())
    }

    fn close_object(&mut self, token: Token) -> Result<(), JsonParseError> {
        let Some(Frame::Object(frame)) = self.frames.pop() else {
            return Err(unexpected(token, JsonPointer::root(), None));
        };
        let span = SourceSpan::new(self.source, frame.start, token.span.end())
            .ok_or_else(|| self.parser_error(JsonErrorKind::InvalidSpan, token.span, None, None))?;
        let id = self.push_node(
            JsonNode {
                span,
                value: JsonValue::Object(frame.members),
            },
            token.span,
        )?;
        self.complete(id)
    }

    fn close_array(&mut self, token: Token) -> Result<(), JsonParseError> {
        let Some(Frame::Array(frame)) = self.frames.pop() else {
            return Err(unexpected(token, JsonPointer::root(), None));
        };
        let span = SourceSpan::new(self.source, frame.start, token.span.end())
            .ok_or_else(|| self.parser_error(JsonErrorKind::InvalidSpan, token.span, None, None))?;
        let id = self.push_node(
            JsonNode {
                span,
                value: JsonValue::Array(frame.values),
            },
            token.span,
        )?;
        self.complete(id)
    }

    fn complete_scalar(
        &mut self,
        value: JsonValue<'a>,
        span: SourceSpan,
    ) -> Result<(), JsonParseError> {
        let id = self.push_node(JsonNode { span, value }, span)?;
        self.complete(id)
    }

    fn push_node(
        &mut self,
        node: JsonNode<'a>,
        span: SourceSpan,
    ) -> Result<JsonNodeId, JsonParseError> {
        self.nodes
            .try_reserve(1)
            .map_err(|_| self.allocation_error(span))?;
        let id = JsonNodeId(self.nodes.len());
        self.nodes.push(node);
        Ok(id)
    }

    fn complete(&mut self, id: JsonNodeId) -> Result<(), JsonParseError> {
        let child_span = self.nodes[id.index()].span;
        let invalid_parent = self.frames.last().is_some_and(|parent| match parent {
            Frame::Object(frame) => {
                frame.state != ObjectState::AwaitChild || frame.pending.is_none()
            }
            Frame::Array(frame) => frame.state != ArrayState::AwaitChild,
        });
        if invalid_parent {
            return Err(JsonParseError::parser(
                JsonErrorKind::UnexpectedToken,
                Some(child_span),
                self.pointer_for_state(),
                None,
                None,
            ));
        }

        let reserve_failed = match self.frames.last_mut() {
            Some(Frame::Object(frame)) => frame.members.try_reserve(1).is_err(),
            Some(Frame::Array(frame)) => frame.values.try_reserve(1).is_err(),
            None => false,
        };
        if reserve_failed {
            return Err(allocation_error(child_span, self.pointer_for_state()));
        }

        let pending = if matches!(self.frames.last(), Some(Frame::Object(_))) {
            match self.frames.last_mut() {
                Some(Frame::Object(frame)) => frame.pending.take(),
                _ => None,
            }
        } else {
            None
        };
        if matches!(self.frames.last(), Some(Frame::Object(_))) && pending.is_none() {
            return Err(JsonParseError::parser(
                JsonErrorKind::UnexpectedToken,
                Some(child_span),
                self.pointer_for_state(),
                Some(TokenKind::String),
                None,
            ));
        }

        if let Some(Frame::Object(frame)) = self.frames.last_mut() {
            if let Some(pending) = pending {
                frame.members.push(JsonMember {
                    key: pending.key,
                    key_span: pending.span,
                    value: id,
                });
                frame.state = ObjectState::CommaOrEnd;
            }
        } else if let Some(Frame::Array(frame)) = self.frames.last_mut() {
            frame.values.push(id);
            frame.state = ArrayState::CommaOrEnd;
        } else if self.root.replace(id).is_some() {
            return Err(self.parser_error(
                JsonErrorKind::TrailingContent,
                self.nodes[id.index()].span,
                Some(JsonPointer::root()),
                None,
            ));
        }
        Ok(())
    }

    fn take_child_path_segment(&mut self) -> Option<PathPart> {
        match self.frames.last_mut()? {
            Frame::Object(frame) => frame
                .pending
                .as_ref()
                .map(|key| PathPart::Key(key.key.to_string())),
            Frame::Array(frame) => Some(PathPart::Index(frame.values.len())),
        }
    }

    fn current_state(&self) -> Option<FrameState> {
        Some(match self.frames.last()? {
            Frame::Object(frame) => FrameState::Object(frame.state),
            Frame::Array(frame) => FrameState::Array(frame.state),
        })
    }

    fn set_object_state(&mut self, state: ObjectState) {
        if let Some(Frame::Object(frame)) = self.frames.last_mut() {
            frame.state = state;
        }
    }

    fn set_array_state(&mut self, state: ArrayState) {
        if let Some(Frame::Array(frame)) = self.frames.last_mut() {
            frame.state = state;
        }
    }

    fn pointer_for_state(&self) -> JsonPointer {
        #[cfg(test)]
        POINTER_BUILDS.with(|builds| builds.set(builds.get() + 1));

        let mut pointer = JsonPointer::root();
        for frame in &self.frames {
            match frame {
                Frame::Object(frame) => {
                    if let Some(segment) = &frame.path_segment {
                        segment.append_to(&mut pointer);
                    }
                }
                Frame::Array(frame) => {
                    if let Some(segment) = &frame.path_segment {
                        segment.append_to(&mut pointer);
                    }
                }
            }
        }
        if let Some(frame) = self.frames.last() {
            match frame {
                Frame::Object(frame) => match frame.state {
                    ObjectState::Colon | ObjectState::Value | ObjectState::AwaitChild => {
                        if let Some(key) = &frame.pending {
                            pointer.push_key(key.key.to_string());
                        }
                    }
                    _ => {}
                },
                Frame::Array(frame) => match frame.state {
                    ArrayState::ValueOrEnd
                    | ArrayState::ValueAfterComma
                    | ArrayState::AwaitChild => {
                        pointer.push_index(frame.values.len());
                    }
                    _ => {}
                },
            }
        }
        pointer
    }

    fn next(&mut self, target: PointerTarget) -> Result<Token, JsonParseError> {
        match self.lexer.next_token() {
            Ok(token) => Ok(token),
            Err(error) => {
                let pointer = match target {
                    PointerTarget::Root => JsonPointer::root(),
                    PointerTarget::Current => self.pointer_for_state(),
                };
                Err(JsonParseError::from_lexer(error, Some(pointer)))
            }
        }
    }

    fn allocation_error(&self, span: SourceSpan) -> JsonParseError {
        allocation_error(span, self.pointer_for_state())
    }

    fn parser_error(
        &self,
        kind: JsonErrorKind,
        span: SourceSpan,
        pointer: Option<JsonPointer>,
        actual: Option<TokenKind>,
    ) -> JsonParseError {
        JsonParseError::parser(
            kind,
            Some(span),
            pointer.unwrap_or_else(|| self.pointer_for_state()),
            None,
            actual,
        )
    }
}

#[derive(Clone, Copy)]
enum FrameState {
    Object(ObjectState),
    Array(ArrayState),
}

#[derive(Clone, Copy)]
enum PointerTarget {
    Root,
    Current,
}

fn unexpected(token: Token, pointer: JsonPointer, expected: Option<TokenKind>) -> JsonParseError {
    let kind = if token.kind == TokenKind::Eof {
        JsonErrorKind::UnexpectedEof
    } else {
        JsonErrorKind::UnexpectedToken
    };
    JsonParseError::parser(kind, Some(token.span), pointer, expected, Some(token.kind))
}

fn allocation_error(span: SourceSpan, pointer: JsonPointer) -> JsonParseError {
    JsonParseError::parser(
        JsonErrorKind::AllocationFailed,
        Some(span),
        pointer,
        None,
        None,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{FiniteF64, FloatError};
    use crate::{RationalParseError, parse_rational};

    fn reset_pointer_build_count() {
        POINTER_BUILDS.with(|builds| builds.set(0));
    }

    fn pointer_build_count() -> usize {
        POINTER_BUILDS.with(Cell::get)
    }

    fn parse(text: &str) -> Result<JsonDocument<'_>, JsonParseError> {
        parse_json(text.as_bytes(), JsonLimits::default())
    }

    fn value<'d, 's>(doc: &'d JsonDocument<'s>, id: JsonNodeId) -> &'d JsonValue<'s> {
        &doc.node(id).unwrap().value
    }

    fn assert_invariants(doc: &JsonDocument<'_>) {
        assert!(!doc.nodes().is_empty());
        assert_eq!(doc.root().index(), doc.nodes().len() - 1);
        let mut parents = vec![0_u8; doc.nodes().len()];
        for (parent_index, node) in doc.nodes().iter().enumerate() {
            match &node.value {
                JsonValue::Array(children) => {
                    for child in children {
                        assert!(child.index() < parent_index);
                        parents[child.index()] += 1;
                        let child_node = doc.node(child.to_owned()).unwrap();
                        assert!(node.span.start() <= child_node.span.start());
                        assert!(node.span.end() >= child_node.span.end());
                    }
                }
                JsonValue::Object(members) => {
                    let mut keys = std::collections::BTreeSet::new();
                    for member in members {
                        assert!(keys.insert(member.key.as_ref()));
                        assert!(member.value.index() < parent_index);
                        parents[member.value.index()] += 1;
                        let child_node = doc.node(member.value).unwrap();
                        assert!(node.span.start() <= child_node.span.start());
                        assert!(node.span.end() >= child_node.span.end());
                        assert!(node.span.start() <= member.key_span.start());
                        assert!(node.span.end() >= member.key_span.end());
                    }
                }
                _ => {}
            }
        }
        assert_eq!(parents[doc.root().index()], 0);
        assert!(
            parents[..doc.root().index()]
                .iter()
                .all(|count| *count == 1)
        );
    }

    #[test]
    fn project_float_conversion_uses_parsed_number_tokens_without_changing_spans() {
        let text = r#"{"normal":0.1,"negative_zero":-0,"subnormal":5e-324,"underflow":-1e-400,"overflow":1e400}"#;
        let doc = parse(text).unwrap();
        let JsonValue::Object(members) = value(&doc, doc.root()) else {
            panic!()
        };
        for (key, expected) in [
            ("normal", Ok(0x3fb9_9999_9999_999a)),
            ("negative_zero", Ok(0x8000_0000_0000_0000)),
            ("subnormal", Ok(1)),
            ("underflow", Ok(0x8000_0000_0000_0000)),
            ("overflow", Err(FloatError::Overflow)),
        ] {
            let member = members.iter().find(|member| member.key == key).unwrap();
            let node = doc.node(member.value).unwrap();
            let JsonValue::Number(number) = &node.value else {
                panic!()
            };
            assert_eq!(number.as_str(), &text[node.span.start()..node.span.end()]);
            assert_eq!(
                number.to_finite_f64().map(FiniteF64::to_bits),
                expected,
                "{key}"
            );
        }

        let oversized = format!("1{}e-5000", "0".repeat(5_000));
        assert!(parse(&oversized).is_err());
    }

    #[test]
    fn rational_conversion_uses_decoded_json_strings_and_preserves_source_spans() {
        let text = r#"{"half":"1/2","unreduced":"6/8","negative":"-3/4","zero":"0/5","escaped":"\u0031\u002f\u0032","escaped_slash":"1\/2","leading_zero":"\u0030\u0031/2","escaped_zero_denominator":"1/\u0030","negative_denominator":"1/\u002d2","invalid":"1/0","overflow":"9223372036854775808/2"}"#;
        let doc = parse(text).unwrap();
        let JsonValue::Object(members) = value(&doc, doc.root()) else {
            panic!()
        };
        let cases = [
            ("half", Ok("1/2")),
            ("unreduced", Ok("3/4")),
            ("negative", Ok("-3/4")),
            ("zero", Ok("0/1")),
            ("escaped", Ok("1/2")),
            ("escaped_slash", Ok("1/2")),
            (
                "leading_zero",
                Err(RationalParseError::Numerator(
                    crate::IntegerError::InvalidSyntax,
                )),
            ),
            (
                "escaped_zero_denominator",
                Err(RationalParseError::ZeroDenominator),
            ),
            (
                "negative_denominator",
                Err(RationalParseError::Denominator(
                    crate::IntegerError::NegativeUnsigned,
                )),
            ),
            ("invalid", Err(RationalParseError::ZeroDenominator)),
            (
                "overflow",
                Err(RationalParseError::Numerator(
                    crate::IntegerError::OutOfRange,
                )),
            ),
        ];
        for (key, expected) in cases {
            let member = members.iter().find(|member| member.key == key).unwrap();
            let node = doc.node(member.value).unwrap();
            let JsonValue::String(decoded) = &node.value else {
                panic!()
            };
            assert!(node.span.start() < node.span.end());
            let result = parse_rational(decoded.as_ref()).map(|value| value.to_string());
            match expected {
                Ok(expected) => assert_eq!(result, Ok(expected.to_owned()), "{key}"),
                Err(expected) => assert_eq!(result, Err(expected), "{key}"),
            }
        }
    }

    #[test]
    fn parses_every_json_root_kind_and_borrows_source() {
        for (text, expected) in [
            ("null", "null"),
            ("true", "true"),
            ("42", "42"),
            ("\"example\"", "\"example\""),
            ("[]", "[]"),
            ("{}", "{}"),
        ] {
            let doc = parse(text).unwrap();
            let node = doc.node(doc.root()).unwrap();
            assert_eq!(&text[node.span.start()..node.span.end()], expected);
            assert_eq!(doc.source(), text);
            assert_invariants(&doc);
        }
    }

    #[test]
    fn parses_mixed_nested_values_post_order_and_preserves_member_order() {
        let text = r#" {"b": [true, {"x": -0.0}], "a": "é"} "#;
        let doc = parse(text).unwrap();
        assert_invariants(&doc);
        let root = doc.root();
        let JsonValue::Object(members) = value(&doc, root) else {
            panic!()
        };
        assert_eq!(
            members.iter().map(|m| m.key.as_ref()).collect::<Vec<_>>(),
            ["b", "a"]
        );
        assert!(members[0].value.index() < members[1].value.index());
        let JsonValue::Array(items) = value(&doc, members[0].value) else {
            panic!()
        };
        let JsonValue::Object(nested) = value(&doc, items[1]) else {
            panic!()
        };
        let JsonValue::Number(number) = value(&doc, nested[0].value) else {
            panic!()
        };
        assert_eq!(number.as_str(), "-0.0");
    }

    #[test]
    fn maintains_scalar_and_container_spans() {
        let text = "{\r\n  \"名前\": [\"\", 1E+00]\n}";
        let doc = parse(text).unwrap();
        assert_invariants(&doc);
        let JsonValue::Object(members) = value(&doc, doc.root()) else {
            panic!()
        };
        assert_eq!(
            &text[members[0].key_span.start()..members[0].key_span.end()],
            "\"名前\""
        );
        let JsonValue::Array(items) = value(&doc, members[0].value) else {
            panic!()
        };
        let number = doc.node(items[1]).unwrap();
        assert_eq!(&text[number.span.start()..number.span.end()], "1E+00");
    }

    #[test]
    fn decoded_keys_and_values_are_available_and_lookup_is_linear() {
        let doc = parse(r#"{"g\u0061in":"\uD83D\uDE00","":"x","0":0}"#).unwrap();
        let JsonValue::Object(members) = value(&doc, doc.root()) else {
            panic!()
        };
        assert_eq!(members[0].key, "gain");
        assert_eq!(members[1].key, "");
        assert_eq!(members[2].key, "0");
        assert!(
            matches!(doc.member(doc.root(), "gain").map(|m| &doc.node(m.value).unwrap().value), Some(JsonValue::String(Cow::Owned(s))) if s == "😀")
        );
    }

    #[test]
    fn escape_free_strings_borrow_and_escaped_strings_own() {
        let text = r#"["é","a\nb"]"#;
        let doc = parse(text).unwrap();
        let JsonValue::Array(items) = value(&doc, doc.root()) else {
            panic!()
        };
        assert!(matches!(
            value(&doc, items[0]),
            JsonValue::String(Cow::Borrowed("é"))
        ));
        assert!(matches!(value(&doc, items[1]), JsonValue::String(Cow::Owned(s)) if s == "a\nb"));
    }

    #[test]
    fn rejects_invalid_documents_and_trailing_commas() {
        for text in [
            "",
            "  ",
            "true false",
            "null x",
            "{]",
            "[}",
            "{\"a\" 1}",
            "{\"a\":1,}",
            "[1,]",
            "[1 2]",
            "{\"a\":1 \"b\":2}",
            "{\"a\":",
            "[1",
            "{\"a\":1",
            "]",
            "}",
        ] {
            assert!(parse(text).is_err(), "accepted {text:?}");
        }
    }

    #[test]
    fn root_trailing_content_has_root_pointer() {
        let error = parse("null true").unwrap_err();
        assert_eq!(error.kind, JsonErrorKind::TrailingContent);
        assert_eq!(error.pointer, Some(JsonPointer::root()));
    }

    #[test]
    fn detects_decoded_duplicate_keys_before_reading_the_value() {
        for text in [
            r#"{"gain":1,"\u0067ain":not-json}"#,
            r#"{"😀":1,"\uD83D\uDE00":not-json}"#,
            r#"{"":0,"":not-json}"#,
            r#"{"a":{"x":1,"x":false}}"#,
            r#"[{"x":1,"x":2}]"#,
        ] {
            let error = parse(text).unwrap_err();
            assert_eq!(error.kind, JsonErrorKind::DuplicateKey);
            assert!(error.context.as_ref().unwrap().duplicate_key.is_some());
            assert!(error.context.as_ref().unwrap().first_key_span.is_some());
            assert!(error.span.is_some());
        }
        let text = r#"{"a":1,"a":2,"a":3}"#;
        let error = parse(text).unwrap_err();
        assert_eq!(
            error.span.unwrap().start(),
            5 + text[5..].find("\"a\"").unwrap()
        );
    }

    #[test]
    fn duplicate_diagnostic_points_to_second_key_and_relates_first() {
        let error = parse(r#"{"x":0,"x":1}"#).unwrap_err();
        let diagnostic = error.diagnostic();
        assert_eq!(diagnostic.code, Code::DuplicateKey);
        assert_eq!(diagnostic.stage, Stage::Parse);
        assert!(
            diagnostic
                .code
                .metadata()
                .stages
                .contains(&diagnostic.stage)
        );
        assert_eq!(diagnostic.severity, crate::diagnostic::Severity::Error);
        assert!(!diagnostic.code.metadata().suppressible);
        assert_eq!(error.completion(), ValidationCompletion::Complete);
        assert!(diagnostic.blocks.contains(&Operation::Load));
        let location = diagnostic.location.unwrap();
        assert_eq!(location.pointer.unwrap().to_string(), "/x");
        assert_eq!(location.source_span, error.span);
        assert_eq!(diagnostic.related.len(), 1);
        assert_eq!(
            diagnostic.related[0].location.source_span,
            error.context.as_ref().unwrap().first_key_span
        );
    }

    #[test]
    fn duplicate_comparison_is_exact_and_object_local() {
        assert!(parse(r#"{"a":1,"nested":{"a":2}}"#).is_ok());
        assert!(parse(r#"{"A":1,"a":2}"#).is_ok());
        assert!(parse("{\"é\":1,\"e\\u0301\":2}").is_ok());
        assert!(parse(r#"{"$serde_json::private::Number":"123"}"#).is_ok());
        assert_eq!(
            parse(r#"{"a":1,"\u0061":2}"#).unwrap_err().kind,
            JsonErrorKind::DuplicateKey
        );
    }

    #[test]
    fn duplicate_key_error_pointer_escapes_object_key() {
        let error = parse(r#"{"a~/b":1,"a~/b":2}"#).unwrap_err();
        assert_eq!(error.pointer.unwrap().to_string(), "/a~0~1b");
    }

    #[test]
    fn reports_pointer_for_nested_lexer_errors() {
        let error = parse(r#"{"graphs":{"main":{"nodes":[{"gain":1e+}]}}}"#).unwrap_err();
        assert_eq!(error.kind, JsonErrorKind::InvalidNumber);
        assert_eq!(
            error.pointer.unwrap().to_string(),
            "/graphs/main/nodes/0/gain"
        );
        let error = parse(r#"{"a":[1,?]}"#).unwrap_err();
        assert_eq!(error.pointer.unwrap().to_string(), "/a/1");
    }

    #[test]
    fn normal_deep_parse_does_not_construct_complete_pointers() {
        let long_key = "k".repeat(16 * 1024);
        let mut deep = "0".to_owned();
        for _ in 0..96 {
            deep = format!("[{deep}]");
        }
        let many = (0..256).map(|_| "0").collect::<Vec<_>>().join(",");
        let source = format!(r#"{{"{long_key}":[{{"deep":{deep},"many":[{many}]}}]}}"#);

        reset_pointer_build_count();
        let document = parse(&source).unwrap();
        assert!(document.node_count() > 350);
        assert_eq!(pointer_build_count(), 0);
    }

    #[test]
    fn deep_lexer_and_parser_errors_still_build_the_full_pointer() {
        let depth = 72;
        let prefix = "[".repeat(depth);
        let suffix = "]".repeat(depth);
        let expected_value_path = "/0".repeat(depth);
        let expected_container_path = "/0".repeat(depth - 1);

        let lexer_error = parse(&format!("{prefix}1e+{suffix}")).unwrap_err();
        assert_eq!(
            lexer_error.pointer.unwrap().to_string(),
            expected_value_path
        );

        let parser_error = parse(&format!("{prefix}0 1{suffix}")).unwrap_err();
        assert_eq!(parser_error.kind, JsonErrorKind::UnexpectedToken);
        assert_eq!(
            parser_error.pointer.unwrap().to_string(),
            expected_container_path
        );
    }

    #[test]
    fn deep_duplicate_and_limit_errors_preserve_locations() {
        let depth = 48;
        let prefix = r#"{"x":"#.repeat(depth - 1);
        let suffix = "}".repeat(depth);
        let duplicate = parse(&format!(r#"{prefix}{{"k":0,"k":1}}{suffix}"#)).unwrap_err();
        assert_eq!(
            duplicate.pointer.as_ref().unwrap().to_string(),
            format!("{}{}", "/x".repeat(depth - 1), "/k")
        );
        let diagnostic = duplicate.diagnostic();
        assert_eq!(
            diagnostic.location.as_ref().unwrap().source_span,
            duplicate.span
        );
        assert_eq!(
            diagnostic.related[0].location.source_span,
            duplicate.context.as_ref().unwrap().first_key_span
        );

        let depth_limit = 12;
        let input = format!(
            "{}0{}",
            "[".repeat(depth_limit + 1),
            "]".repeat(depth_limit + 1)
        );
        let limits = JsonLimits {
            max_depth: depth_limit,
            ..JsonLimits::default()
        };
        let error = parse_json(input.as_bytes(), limits).unwrap_err();
        assert_eq!(error.pointer.unwrap().to_string(), "/0".repeat(depth_limit));
        assert_eq!(error.span.unwrap().start(), depth_limit);

        let input = format!("{}0{}", "[".repeat(depth_limit), "]".repeat(depth_limit));
        let limits = JsonLimits {
            max_nodes: depth_limit,
            ..JsonLimits::default()
        };
        let error = parse_json(input.as_bytes(), limits).unwrap_err();
        assert_eq!(error.pointer.unwrap().to_string(), "/0".repeat(depth_limit));
        assert_eq!(error.span.unwrap().start(), depth_limit);
    }

    #[test]
    fn allocation_failure_error_conversion_remains_structured() {
        let source = "[]";
        let span = SourceSpan::new(source, 0, 1).unwrap();
        let error = allocation_error(span, JsonPointer::root());
        let diagnostic = error.diagnostic();
        assert_eq!(diagnostic.code, Code::AllocationFailed);
        assert_eq!(diagnostic.stage, Stage::Parse);
        assert!(diagnostic.blocks.contains(&Operation::Load));
        assert_eq!(error.completion(), ValidationCompletion::Incomplete);
    }

    #[test]
    fn parsed_number_tokens_reuse_lexer_validation_and_decoded_strings_convert_strictly() {
        let doc = parse(
            r#"{"small":2147483647,"negative_zero":-0,"wide":"\u0031\u0032\u0033","negative_wide":"\u002d42","bad_wide":"\u0030\u0031","id":"\u006dain","bad_id":"\u004dain"}"#,
        )
        .unwrap();
        let root = doc.root();
        let JsonValue::Object(members) = value(&doc, root) else {
            panic!()
        };
        let small = members.iter().find(|member| member.key == "small").unwrap();
        let JsonValue::Number(number) = value(&doc, small.value) else {
            panic!()
        };
        assert_eq!(number.as_str(), "2147483647");
        assert_eq!(number.to_i32(), Ok(i32::MAX));
        assert_eq!(doc.node(small.value).unwrap().span.start(), 9);

        let negative_zero = members
            .iter()
            .find(|member| member.key == "negative_zero")
            .unwrap();
        let JsonValue::Number(number) = value(&doc, negative_zero.value) else {
            panic!()
        };
        assert_eq!(number.as_str(), "-0");
        assert_eq!(number.to_i32(), Err(crate::IntegerError::NegativeZero));

        let wide = members.iter().find(|member| member.key == "wide").unwrap();
        let JsonValue::String(wide) = value(&doc, wide.value) else {
            panic!()
        };
        assert_eq!(crate::parse_u64_decimal(wide), Ok(123));

        let negative_wide = members
            .iter()
            .find(|member| member.key == "negative_wide")
            .unwrap();
        let JsonValue::String(negative_wide) = value(&doc, negative_wide.value) else {
            panic!()
        };
        assert_eq!(crate::parse_i64_decimal(negative_wide), Ok(-42));

        let bad_wide = members
            .iter()
            .find(|member| member.key == "bad_wide")
            .unwrap();
        let JsonValue::String(bad_wide) = value(&doc, bad_wide.value) else {
            panic!()
        };
        assert_eq!(
            crate::parse_u64_decimal(bad_wide),
            Err(crate::IntegerError::InvalidSyntax)
        );

        let id = members.iter().find(|member| member.key == "id").unwrap();
        let JsonValue::String(id) = value(&doc, id.value) else {
            panic!()
        };
        assert_eq!(
            crate::LogicalId::new(id.to_string()).unwrap().as_str(),
            "main"
        );

        let bad_id = members
            .iter()
            .find(|member| member.key == "bad_id")
            .unwrap();
        let JsonValue::String(bad_id) = value(&doc, bad_id.value) else {
            panic!()
        };
        assert_eq!(
            crate::LogicalId::new(bad_id.to_string()),
            Err(crate::LogicalIdError::InvalidFirstCharacter)
        );

        let too_long = "9".repeat(JsonLimits::default().max_number_bytes + 1);
        let token = crate::JsonNumberToken::new(too_long.clone()).unwrap();
        assert_eq!(token.as_str(), too_long);
        let error = parse(&too_long).unwrap_err();
        assert_eq!(error.kind, JsonErrorKind::ResourceLimitExceeded);
    }

    #[test]
    fn colon_errors_point_at_pending_key_and_separator_errors_at_container() {
        let error = parse(r#"{"name" 1}"#).unwrap_err();
        assert_eq!(error.pointer.unwrap().to_string(), "/name");
        let error = parse(r#"[1 2]"#).unwrap_err();
        assert_eq!(error.pointer.unwrap().to_string(), "");
    }

    #[test]
    fn depth_limit_counts_open_containers_and_allows_exact_limit() {
        let limits = JsonLimits {
            max_depth: 2,
            ..JsonLimits::default()
        };
        assert!(parse_json(b"{\"a\":[]}", limits).is_ok());
        let error = parse_json(b"{\"a\":[[]]}", limits).unwrap_err();
        assert_eq!(error.limit.unwrap().kind, LimitKind::NestingDepth);
        assert_eq!(error.completion(), ValidationCompletion::Incomplete);
        let mut zero = limits;
        zero.max_depth = 0;
        assert!(parse_json(b"42", zero).is_ok());
        assert_eq!(
            parse_json(b"{}", zero).unwrap_err().limit.unwrap().maximum,
            0
        );
    }

    #[test]
    fn node_budget_counts_open_containers_at_value_start_only() {
        let mut limits = JsonLimits {
            max_nodes: 4,
            ..JsonLimits::default()
        };
        let doc = parse_json(br#"{"a":1,"b":[true]}"#, limits).unwrap();
        assert_eq!(doc.node_count(), 4);
        assert_invariants(&doc);
        limits.max_nodes = 3;
        let error = parse_json(br#"{"a":1,"b":[true]}"#, limits).unwrap_err();
        assert_eq!(error.limit.unwrap().kind, LimitKind::NodeCount);
        assert_eq!(error.completion(), ValidationCompletion::Incomplete);
        assert!(parse_json(b"{}", limits).is_ok());
        limits.max_nodes = 0;
        assert_eq!(
            parse_json(b"42", limits)
                .unwrap_err()
                .limit
                .unwrap()
                .maximum,
            0
        );
        assert!(parse_json(b"[]", limits).is_err());
    }

    #[test]
    fn nodes_consumed_by_unfinished_containers_are_not_reused() {
        let limits = JsonLimits {
            max_nodes: 3,
            ..JsonLimits::default()
        };
        let error = parse_json(b"[[[0]]]", limits).unwrap_err();
        assert_eq!(error.limit.unwrap().kind, LimitKind::NodeCount);
        assert_eq!(error.span.unwrap().start(), 3);
    }

    #[test]
    fn syntax_failures_are_complete_but_limits_are_incomplete() {
        assert_eq!(
            parse("[1,]").unwrap_err().completion(),
            ValidationCompletion::Complete
        );
        assert_eq!(
            parse("[").unwrap_err().completion(),
            ValidationCompletion::Complete
        );
        assert_eq!(
            parse("\"\"\"").unwrap_err().completion(),
            ValidationCompletion::Complete
        );
        assert_eq!(
            parse("\u{FEFF}null").unwrap_err().completion(),
            ValidationCompletion::Complete
        );
        assert_eq!(parse("null").unwrap().root().index(), 0);
    }

    #[test]
    fn parser_errors_convert_to_structured_diagnostics() {
        let error = parse("[1,]").unwrap_err();
        let diagnostic = error.diagnostic();
        assert_eq!(diagnostic.code, Code::InvalidJson);
        assert_eq!(diagnostic.stage, Stage::Parse);
        assert!(diagnostic.blocks.contains(&Operation::Load));
        assert_eq!(error.check_status(), CheckStatus::Failed);
        assert!(!diagnostic.suppressed);
    }

    #[test]
    fn resource_and_utf8_failures_keep_structured_diagnostic_details() {
        let limits = JsonLimits {
            max_depth: 0,
            ..JsonLimits::default()
        };
        let error = parse_json(b"[]", limits).unwrap_err();
        let diagnostic = error.diagnostic();
        assert_eq!(diagnostic.code, Code::ResourceLimitExceeded);
        assert_eq!(diagnostic.stage, Stage::Parse);
        assert_eq!(
            diagnostic.details["limit_kind"],
            DetailValue::String("nesting_depth".into())
        );
        assert_eq!(error.completion(), ValidationCompletion::Incomplete);

        let error = parse_json(&[0xFF], JsonLimits::default()).unwrap_err();
        let diagnostic = error.diagnostic();
        assert_eq!(diagnostic.code, Code::InvalidUtf8);
        assert!(diagnostic.location.is_none());
        assert_eq!(diagnostic.details["byte_offset"], DetailValue::U64(0));
        assert_eq!(error.completion(), ValidationCompletion::Complete);
    }

    #[test]
    fn randomized_bytes_and_deep_failures_do_not_panic() {
        let mut state = 0x5eed_u64;
        for length in 0..96 {
            for _ in 0..64 {
                let mut bytes = vec![0; length];
                for byte in &mut bytes {
                    state ^= state << 13;
                    state ^= state >> 7;
                    state ^= state << 17;
                    *byte = state as u8;
                }
                let _ = parse_json(&bytes, JsonLimits::default());
            }
        }
        let deep = format!("{}0{}", "[".repeat(10_000), "]".repeat(10_000));
        let limits = JsonLimits {
            max_depth: 64,
            ..JsonLimits::default()
        };
        assert_eq!(
            parse_json(deep.as_bytes(), limits)
                .unwrap_err()
                .limit
                .unwrap()
                .kind,
            LimitKind::NestingDepth
        );
    }

    #[test]
    fn optional_json_test_suite_corpus() {
        use std::path::Path;
        let Ok(root) = std::env::var("FUNCTONE_JSON_TEST_SUITE") else {
            return;
        };
        let directory = Path::new(&root).join("test_parsing");
        let mut files = std::fs::read_dir(directory)
            .unwrap()
            .map(Result::unwrap)
            .filter(|entry| entry.path().is_file())
            .collect::<Vec<_>>();
        files.sort_by_key(|entry| entry.file_name());
        let mut y_count = 0;
        let mut n_count = 0;
        let mut i_count = 0;
        let mut y_mismatches = Vec::new();
        let mut specified_differences = Vec::new();
        let mut n_mismatches = Vec::new();
        let mut i_accepted = 0;
        let mut i_rejected = 0;
        for entry in files {
            let name = entry.file_name().to_string_lossy().into_owned();
            let Some(class) = name.as_bytes().first().copied() else {
                continue;
            };
            let bytes = std::fs::read(entry.path()).unwrap();
            let result = parse_json(&bytes, JsonLimits::default());
            match class {
                b'y' => {
                    y_count += 1;
                    if let Err(error) = result {
                        if error.kind == JsonErrorKind::DuplicateKey
                            && matches!(
                                name.as_str(),
                                "y_object_duplicated_key.json"
                                    | "y_object_duplicated_key_and_value.json"
                            )
                        {
                            specified_differences.push(name);
                        } else {
                            y_mismatches.push(format!("{name}: {:?}", error.kind));
                        }
                    }
                }
                b'n' => {
                    n_count += 1;
                    if result.is_ok() {
                        n_mismatches.push(name);
                    }
                }
                b'i' => {
                    i_count += 1;
                    if result.is_ok() {
                        i_accepted += 1;
                    } else {
                        i_rejected += 1;
                    }
                }
                _ => {}
            }
        }
        eprintln!("JSONTestSuite classes: y={y_count}, n={n_count}, i={i_count}");
        eprintln!("Functone-specified y differences: {y_mismatches:?}");
        eprintln!("Expected strict-duplicate differences: {specified_differences:?}");
        eprintln!("Implementation-defined cases: accepted={i_accepted}, rejected={i_rejected}");
        eprintln!("Accepted n cases (unexpected): {n_mismatches:?}");
        assert!(
            y_mismatches.is_empty(),
            "unexpected rejection of valid cases"
        );
        assert!(n_mismatches.is_empty(), "accepted invalid cases");
    }
}

#[cfg(test)]
mod h2f_transcript_tests {
    use super::*;

    #[test]
    fn parser_resource_limit_result_has_a_stable_cross_target_transcript() {
        fn feed(digest: &mut u64, bytes: &[u8]) {
            for byte in bytes {
                *digest ^= u64::from(*byte);
                *digest = digest.wrapping_mul(0x0000_0100_0000_01b3);
            }
        }
        fn u64_field(digest: &mut u64, value: usize) {
            feed(digest, &u64::try_from(value).unwrap().to_le_bytes());
        }
        fn bytes_field(digest: &mut u64, bytes: &[u8]) {
            u64_field(digest, bytes.len());
            feed(digest, bytes);
        }

        let source = b"null";
        let limits = JsonLimits {
            max_nodes: 0,
            ..JsonLimits::default()
        };
        let error = parse_json(source, limits).unwrap_err();
        assert_eq!(error.kind, JsonErrorKind::ResourceLimitExceeded);
        assert_eq!(error.check_status(), CheckStatus::Failed);
        assert_eq!(error.completion(), ValidationCompletion::Incomplete);
        let limit = error.limit.unwrap();
        assert_eq!(limit.kind, LimitKind::NodeCount);
        assert_eq!((limit.maximum, limit.observed), (0, 1));
        let diagnostic = error.diagnostic();
        assert_eq!(diagnostic.code, Code::ResourceLimitExceeded);
        assert_eq!(diagnostic.stage, Stage::Parse);
        assert_eq!(diagnostic.blocks, [Operation::Load].into());
        assert_eq!(
            diagnostic
                .location
                .as_ref()
                .and_then(|location| location.pointer.as_ref())
                .unwrap()
                .segments()
                .len(),
            0
        );

        let mut digest = 0xcbf2_9ce4_8422_2325_u64;
        feed(&mut digest, &[0x20]);
        bytes_field(&mut digest, source);
        bytes_field(&mut digest, diagnostic.code.id().as_bytes());
        feed(&mut digest, &[0]); // Parse Stage.
        feed(&mut digest, &[1]); // Failed.
        feed(&mut digest, &[1]); // Incomplete.
        feed(&mut digest, &[1]); // LimitKind::NodeCount.
        u64_field(&mut digest, limit.maximum);
        u64_field(&mut digest, limit.observed);
        match error.span {
            Some(span) => {
                feed(&mut digest, &[1]);
                u64_field(&mut digest, span.start());
                u64_field(&mut digest, span.end());
            }
            None => feed(&mut digest, &[0]),
        }
        let pointer = error.pointer.as_ref().unwrap();
        feed(&mut digest, &[1]); // Pointer is present.
        u64_field(&mut digest, pointer.segments().len());
        assert_eq!(digest, 0xd0b8_76a9_0f8f_173d);
    }
}
