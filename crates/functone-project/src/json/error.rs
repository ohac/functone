use crate::diagnostic::SourceSpan;

/// Structured lexical/input error. Invalid UTF-8 has byte coordinates rather
/// than a SourceSpan because SourceSpan only describes valid UTF-8 text.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct JsonError {
    pub(super) kind: JsonErrorKind,
    pub(super) span: Option<SourceSpan>,
    pub(super) limit: Option<LimitExceeded>,
    pub(super) utf8: Option<Utf8ErrorInfo>,
}

impl JsonError {
    pub(super) fn at(kind: JsonErrorKind, source: &str, start: usize, end: usize) -> Self {
        Self {
            kind,
            span: SourceSpan::new(source, start, end),
            limit: None,
            utf8: None,
        }
    }

    pub(super) fn without_span(kind: JsonErrorKind) -> Self {
        Self {
            kind,
            span: None,
            limit: None,
            utf8: None,
        }
    }

    pub(super) fn resource(
        source: Option<&str>,
        span: Option<(usize, usize)>,
        kind: LimitKind,
        maximum: usize,
        observed: usize,
    ) -> Self {
        let source_span = source
            .zip(span)
            .and_then(|(source, (start, end))| SourceSpan::new(source, start, end));
        Self {
            kind: JsonErrorKind::ResourceLimitExceeded,
            span: source_span,
            limit: Some(LimitExceeded {
                kind,
                maximum,
                observed,
            }),
            utf8: None,
        }
    }

    pub(super) fn invalid_utf8(info: Utf8ErrorInfo) -> Self {
        Self {
            kind: JsonErrorKind::InvalidUtf8,
            span: None,
            limit: None,
            utf8: Some(info),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum JsonErrorKind {
    InvalidUtf8,
    UnexpectedBom,
    UnexpectedCharacter,
    UnexpectedEof,
    InvalidNumber,
    InvalidLiteral,
    InvalidString,
    InvalidEscape,
    InvalidUnicode,
    UnescapedControlCharacter,
    InvalidSpan,
    AllocationFailed,
    ResourceLimitExceeded,
    UnexpectedToken,
    TrailingContent,
    DuplicateKey,
    LexerAlreadyFailed,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum LimitKind {
    InputSize,
    NumberToken,
    StringToken,
    NestingDepth,
    NodeCount,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct LimitExceeded {
    pub(super) kind: LimitKind,
    pub(super) maximum: usize,
    /// At least `maximum + 1`; saturates only when the cap itself is usize::MAX.
    pub(super) observed: usize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Utf8ErrorInfo {
    pub(super) valid_up_to: usize,
    pub(super) error_len: Option<usize>,
}
