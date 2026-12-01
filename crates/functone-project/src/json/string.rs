use std::borrow::Cow;

use crate::diagnostic::SourceSpan;

use super::{JsonError, JsonErrorKind, LimitKind};

/// Validate and decode one complete JSON string token using the same scanner
/// used by the lexer. Unescaped strings borrow their contents from `source`.
pub(super) fn decode_json_string(
    source: &str,
    span: SourceSpan,
    maximum: usize,
) -> Result<Cow<'_, str>, JsonError> {
    if span.end() > source.len()
        || !source.is_char_boundary(span.start())
        || !source.is_char_boundary(span.end())
    {
        return Err(JsonError::without_span(JsonErrorKind::InvalidSpan));
    }
    let (end, decoded) = scan_string(source, span.start(), maximum, true)?;
    if end != span.end() {
        return Err(JsonError::at(
            JsonErrorKind::InvalidSpan,
            source,
            span.start(),
            span.end(),
        ));
    }
    decoded.ok_or_else(|| JsonError::without_span(JsonErrorKind::InvalidString))
}

/// Scan and validate a string token. `decode` false performs no allocation.
pub(super) fn scan_string(
    source: &str,
    start: usize,
    maximum: usize,
    decode: bool,
) -> Result<(usize, Option<Cow<'_, str>>), JsonError> {
    if source.as_bytes().get(start) != Some(&b'"') {
        return Err(JsonError::at(
            JsonErrorKind::InvalidString,
            source,
            start.min(source.len()),
            start.saturating_add(1).min(source.len()),
        ));
    }

    let bytes = source.as_bytes();
    let mut cursor = start + 1;
    let mut segment_start = cursor;
    let mut output: Option<String> = None;
    check_length(source, start, cursor, maximum)?;

    while cursor < bytes.len() {
        match bytes[cursor] {
            b'"' => {
                cursor += 1;
                check_length(source, start, cursor, maximum)?;
                let decoded = match output {
                    Some(mut output) => {
                        append(
                            &mut output,
                            &source[segment_start..cursor - 1],
                            source,
                            start,
                        )?;
                        Some(Cow::Owned(output))
                    }
                    None if decode => Some(Cow::Borrowed(&source[start + 1..cursor - 1])),
                    None => None,
                };
                return Ok((cursor, decoded));
            }
            b'\\' => {
                let escape_start = cursor;
                cursor += 1;
                check_length(source, start, cursor, maximum)?;
                if decode {
                    match &mut output {
                        Some(output) => {
                            append(output, &source[segment_start..escape_start], source, start)?
                        }
                        None => {
                            let mut allocated = String::new();
                            append(
                                &mut allocated,
                                &source[segment_start..escape_start],
                                source,
                                start,
                            )?;
                            output = Some(allocated);
                        }
                    }
                }
                let escape = bytes.get(cursor).copied().ok_or_else(|| {
                    JsonError::at(JsonErrorKind::UnexpectedEof, source, cursor, cursor)
                })?;
                if !escape.is_ascii() {
                    let escape_end = next_char_end(source, cursor);
                    check_length(source, start, escape_end, maximum)?;
                    return Err(JsonError::at(
                        JsonErrorKind::InvalidEscape,
                        source,
                        escape_start,
                        escape_end,
                    ));
                }
                cursor += 1;
                check_length(source, start, cursor, maximum)?;
                let decoded_char = match escape {
                    b'"' => Some('"'),
                    b'\\' => Some('\\'),
                    b'/' => Some('/'),
                    b'b' => Some('\u{0008}'),
                    b'f' => Some('\u{000c}'),
                    b'n' => Some('\n'),
                    b'r' => Some('\r'),
                    b't' => Some('\t'),
                    b'u' => {
                        let first = parse_hex_quad(source, &mut cursor, start, maximum)?;
                        let scalar = if (0xD800..=0xDBFF).contains(&first) {
                            if bytes.get(cursor..cursor.saturating_add(2)) != Some(b"\\u") {
                                return Err(JsonError::at(
                                    JsonErrorKind::InvalidUnicode,
                                    source,
                                    escape_start,
                                    cursor,
                                ));
                            }
                            cursor += 2;
                            check_length(source, start, cursor, maximum)?;
                            let second = parse_hex_quad(source, &mut cursor, start, maximum)?;
                            if !(0xDC00..=0xDFFF).contains(&second) {
                                return Err(JsonError::at(
                                    JsonErrorKind::InvalidUnicode,
                                    source,
                                    escape_start,
                                    cursor,
                                ));
                            }
                            0x10000 + (((first as u32 - 0xD800) << 10) | (second as u32 - 0xDC00))
                        } else if (0xDC00..=0xDFFF).contains(&first) {
                            return Err(JsonError::at(
                                JsonErrorKind::InvalidUnicode,
                                source,
                                escape_start,
                                cursor,
                            ));
                        } else {
                            first as u32
                        };
                        Some(char::from_u32(scalar).ok_or_else(|| {
                            JsonError::at(
                                JsonErrorKind::InvalidUnicode,
                                source,
                                escape_start,
                                cursor,
                            )
                        })?)
                    }
                    _ => {
                        let invalid_end = next_char_end(source, cursor - 1);
                        return Err(JsonError::at(
                            JsonErrorKind::InvalidEscape,
                            source,
                            escape_start,
                            invalid_end,
                        ));
                    }
                };
                if let (Some(output), Some(character)) = (&mut output, decoded_char) {
                    append_char(output, character, source, start)?;
                }
                segment_start = cursor;
            }
            byte if byte <= 0x1F => {
                return Err(JsonError::at(
                    JsonErrorKind::UnescapedControlCharacter,
                    source,
                    cursor,
                    cursor + 1,
                ));
            }
            byte if byte < 0x80 => {
                cursor += 1;
                check_length(source, start, cursor, maximum)?;
            }
            _ => {
                let character = source[cursor..].chars().next().ok_or_else(|| {
                    JsonError::at(JsonErrorKind::UnexpectedEof, source, cursor, cursor)
                })?;
                cursor += character.len_utf8();
                check_length(source, start, cursor, maximum)?;
            }
        }
    }

    Err(JsonError::at(
        JsonErrorKind::UnexpectedEof,
        source,
        source.len(),
        source.len(),
    ))
}

fn parse_hex_quad(
    source: &str,
    cursor: &mut usize,
    token_start: usize,
    maximum: usize,
) -> Result<u16, JsonError> {
    let bytes = source.as_bytes();
    let start = *cursor;
    let mut value = 0u16;
    for _ in 0..4 {
        let digit = bytes
            .get(*cursor)
            .copied()
            .ok_or_else(|| JsonError::at(JsonErrorKind::UnexpectedEof, source, *cursor, *cursor))?;
        let nibble = match digit {
            b'0'..=b'9' => digit - b'0',
            b'a'..=b'f' => digit - b'a' + 10,
            b'A'..=b'F' => digit - b'A' + 10,
            _ => {
                let invalid_end = next_char_end(source, *cursor);
                return Err(JsonError::at(
                    JsonErrorKind::InvalidUnicode,
                    source,
                    *cursor,
                    invalid_end,
                ));
            }
        };
        value = (value << 4) | u16::from(nibble);
        *cursor += 1;
        check_length(source, token_start, *cursor, maximum)?;
    }
    if *cursor - start != 4 {
        return Err(JsonError::at(
            JsonErrorKind::InvalidUnicode,
            source,
            start,
            *cursor,
        ));
    }
    Ok(value)
}

fn check_length(
    source: &str,
    start: usize,
    cursor: usize,
    maximum: usize,
) -> Result<(), JsonError> {
    let length = cursor - start;
    if length > maximum {
        return Err(JsonError::resource(
            Some(source),
            Some((start, cursor)),
            LimitKind::StringToken,
            maximum,
            length,
        ));
    }
    Ok(())
}

fn append(output: &mut String, text: &str, source: &str, start: usize) -> Result<(), JsonError> {
    output
        .try_reserve(text.len())
        .map_err(|_| JsonError::at(JsonErrorKind::AllocationFailed, source, start, start))?;
    output.push_str(text);
    Ok(())
}

fn append_char(
    output: &mut String,
    character: char,
    source: &str,
    start: usize,
) -> Result<(), JsonError> {
    output
        .try_reserve(character.len_utf8())
        .map_err(|_| JsonError::at(JsonErrorKind::AllocationFailed, source, start, start))?;
    output.push(character);
    Ok(())
}

fn next_char_end(source: &str, offset: usize) -> usize {
    source
        .get(offset..)
        .and_then(|tail| tail.chars().next())
        .map_or(offset, |character| offset + character.len_utf8())
}
