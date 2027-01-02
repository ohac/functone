use super::{JsonError, JsonErrorKind, LimitKind};

/// Check that `input` consists of exactly one RFC 8259 number token under a
/// caller-provided byte cap. The lexer uses the same scanner implementation.
#[cfg(test)]
pub(super) fn validate_number(input: &str, maximum: usize) -> Result<(), JsonError> {
    let end = scan_number(input, 0, maximum)?;
    if end != input.len() {
        return Err(JsonError::at(
            JsonErrorKind::InvalidNumber,
            input,
            end,
            next_char_end(input, end),
        ));
    }
    Ok(())
}

/// Validate one complete JSON number lexeme without applying a parser resource
/// limit. The parser and public number-token types share `scan_number` so the
/// grammar cannot diverge.
pub(crate) fn is_valid_number_lexeme(input: &str) -> bool {
    scan_number(input, 0, usize::MAX).is_ok_and(|end| end == input.len())
}

pub(super) fn scan_number(source: &str, start: usize, maximum: usize) -> Result<usize, JsonError> {
    let bytes = source.as_bytes();
    let mut cursor = start;

    if bytes.get(cursor) == Some(&b'-') {
        cursor += 1;
        check_length(source, start, cursor, maximum)?;
    }

    match bytes.get(cursor).copied() {
        Some(b'0') => {
            cursor += 1;
            check_length(source, start, cursor, maximum)?;
            if bytes.get(cursor).is_some_and(u8::is_ascii_digit) {
                return Err(JsonError::at(
                    JsonErrorKind::InvalidNumber,
                    source,
                    start,
                    cursor + 1,
                ));
            }
        }
        Some(b'1'..=b'9') => {
            cursor += 1;
            check_length(source, start, cursor, maximum)?;
            while bytes.get(cursor).is_some_and(u8::is_ascii_digit) {
                cursor += 1;
                check_length(source, start, cursor, maximum)?;
            }
        }
        _ => return Err(number_error(source, start, cursor)),
    }

    if bytes.get(cursor) == Some(&b'.') {
        cursor += 1;
        check_length(source, start, cursor, maximum)?;
        if !bytes.get(cursor).is_some_and(u8::is_ascii_digit) {
            return Err(number_error(source, start, cursor));
        }
        while bytes.get(cursor).is_some_and(u8::is_ascii_digit) {
            cursor += 1;
            check_length(source, start, cursor, maximum)?;
        }
    }

    if matches!(bytes.get(cursor), Some(b'e' | b'E')) {
        cursor += 1;
        check_length(source, start, cursor, maximum)?;
        if matches!(bytes.get(cursor), Some(b'+' | b'-')) {
            cursor += 1;
            check_length(source, start, cursor, maximum)?;
        }
        if !bytes.get(cursor).is_some_and(u8::is_ascii_digit) {
            return Err(number_error(source, start, cursor));
        }
        while bytes.get(cursor).is_some_and(u8::is_ascii_digit) {
            cursor += 1;
            check_length(source, start, cursor, maximum)?;
        }
    }

    if !at_token_boundary(bytes.get(cursor).copied()) {
        return Err(JsonError::at(
            JsonErrorKind::InvalidNumber,
            source,
            start,
            next_char_end(source, cursor),
        ));
    }

    Ok(cursor)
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
            LimitKind::NumberToken,
            maximum,
            length,
        ));
    }
    Ok(())
}

fn number_error(source: &str, start: usize, cursor: usize) -> JsonError {
    let end = next_char_end(source, cursor);
    JsonError::at(JsonErrorKind::InvalidNumber, source, start, end.max(start))
}

fn next_char_end(source: &str, offset: usize) -> usize {
    source
        .get(offset..)
        .and_then(|tail| tail.chars().next())
        .map_or(offset, |ch| offset + ch.len_utf8())
}

fn at_token_boundary(next: Option<u8>) -> bool {
    matches!(
        next,
        None | Some(b' ' | b'\t' | b'\n' | b'\r' | b',' | b']' | b'}' | b':' | b'[' | b'{')
    )
}
