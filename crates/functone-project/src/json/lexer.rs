use crate::diagnostic::SourceSpan;

use super::{
    error::{JsonError, JsonErrorKind, LimitKind, Utf8ErrorInfo},
    limits::JsonLimits,
    number::scan_number,
    string::scan_string,
    token::{Token, TokenKind},
};

/// Incremental lexer over valid UTF-8 source. Input validation and size checks
/// happen before the lexer stores a `&str`.
#[derive(Debug)]
pub(super) struct Lexer<'a> {
    source: &'a str,
    cursor: usize,
    limits: JsonLimits,
    failed: bool,
}

impl<'a> Lexer<'a> {
    pub(super) fn new(bytes: &'a [u8], limits: JsonLimits) -> Result<Self, JsonError> {
        if bytes.len() > limits.max_input_bytes {
            return Err(JsonError::resource(
                None,
                None,
                LimitKind::InputSize,
                limits.max_input_bytes,
                bytes.len(),
            ));
        }
        let source = std::str::from_utf8(bytes).map_err(|error| {
            JsonError::invalid_utf8(Utf8ErrorInfo {
                valid_up_to: error.valid_up_to(),
                error_len: error.error_len(),
            })
        })?;
        if source.as_bytes().starts_with(&[0xEF, 0xBB, 0xBF]) {
            return Err(JsonError::at(JsonErrorKind::UnexpectedBom, source, 0, 3));
        }
        Ok(Self {
            source,
            cursor: 0,
            limits,
            failed: false,
        })
    }

    pub(super) fn source(&self) -> &'a str {
        self.source
    }

    pub(super) fn next_token(&mut self) -> Result<Token, JsonError> {
        if self.failed {
            return Err(JsonError::without_span(JsonErrorKind::LexerAlreadyFailed));
        }
        let result = self.read_token();
        if result.is_err() {
            self.failed = true;
        }
        result
    }

    fn read_token(&mut self) -> Result<Token, JsonError> {
        self.skip_whitespace();
        let start = self.cursor;
        let token = match self.source.as_bytes().get(self.cursor).copied() {
            None => return self.token(TokenKind::Eof, start, start),
            Some(b'{') => self.single(TokenKind::BeginObject),
            Some(b'}') => self.single(TokenKind::EndObject),
            Some(b'[') => self.single(TokenKind::BeginArray),
            Some(b']') => self.single(TokenKind::EndArray),
            Some(b':') => self.single(TokenKind::Colon),
            Some(b',') => self.single(TokenKind::Comma),
            Some(b'"') => {
                let (end, _) =
                    scan_string(self.source, start, self.limits.max_string_bytes, false)?;
                self.cursor = end;
                self.token(TokenKind::String, start, end)
            }
            Some(b'-' | b'0'..=b'9') => {
                let end = scan_number(self.source, start, self.limits.max_number_bytes)?;
                self.cursor = end;
                self.token(TokenKind::Number, start, end)
            }
            Some(b't') => self.literal(b"true", TokenKind::True),
            Some(b'f') => self.literal(b"false", TokenKind::False),
            Some(b'n') => self.literal(b"null", TokenKind::Null),
            Some(_) => {
                let end = next_char_end(self.source, start);
                Err(JsonError::at(
                    JsonErrorKind::UnexpectedCharacter,
                    self.source,
                    start,
                    end,
                ))
            }
        }?;
        Ok(token)
    }

    fn single(&mut self, kind: TokenKind) -> Result<Token, JsonError> {
        let start = self.cursor;
        self.cursor += 1;
        self.token(kind, start, self.cursor)
    }

    fn literal(&mut self, literal: &[u8], kind: TokenKind) -> Result<Token, JsonError> {
        let start = self.cursor;
        let end = start + literal.len();
        let source_bytes = self.source.as_bytes();
        if source_bytes.get(start..end) != Some(literal)
            || !at_token_boundary(source_bytes.get(end).copied())
        {
            return Err(JsonError::at(
                JsonErrorKind::InvalidLiteral,
                self.source,
                start,
                next_char_end(self.source, start),
            ));
        }
        self.cursor = end;
        self.token(kind, start, end)
    }

    fn skip_whitespace(&mut self) {
        while matches!(
            self.source.as_bytes().get(self.cursor),
            Some(b' ' | b'\t' | b'\n' | b'\r')
        ) {
            self.cursor += 1;
        }
    }

    fn token(&self, kind: TokenKind, start: usize, end: usize) -> Result<Token, JsonError> {
        SourceSpan::new(self.source, start, end)
            .map(|span| Token { kind, span })
            .ok_or_else(|| JsonError::at(JsonErrorKind::InvalidSpan, self.source, start, end))
    }
}

fn at_token_boundary(next: Option<u8>) -> bool {
    matches!(
        next,
        None | Some(b' ' | b'\t' | b'\n' | b'\r' | b',' | b']' | b'}' | b':' | b'[' | b'{')
    )
}

fn next_char_end(source: &str, offset: usize) -> usize {
    source
        .get(offset..)
        .and_then(|tail| tail.chars().next())
        .map_or(offset, |ch| offset + ch.len_utf8())
}
