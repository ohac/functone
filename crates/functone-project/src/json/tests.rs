use std::borrow::Cow;

use crate::diagnostic::SourceSpan;

use super::{JsonErrorKind, JsonLimits, Lexer, LimitKind, TokenKind, decode_json_string};

fn limits() -> JsonLimits {
    JsonLimits::default()
}

fn next(lexer: &mut Lexer<'_>) -> (TokenKind, String, SourceSpan) {
    let token = lexer.next_token().expect("token");
    (
        token.kind,
        token.lexeme(lexer.source()).unwrap().to_owned(),
        token.span,
    )
}

#[test]
fn lexer_yields_all_json_token_kinds_incrementally_with_exact_spans() {
    let source = " { } [ ] : , true false null \"text\" -0.0e+1 ";
    let mut lexer = Lexer::new(source.as_bytes(), limits()).unwrap();
    let expected = [
        (TokenKind::BeginObject, "{"),
        (TokenKind::EndObject, "}"),
        (TokenKind::BeginArray, "["),
        (TokenKind::EndArray, "]"),
        (TokenKind::Colon, ":"),
        (TokenKind::Comma, ","),
        (TokenKind::True, "true"),
        (TokenKind::False, "false"),
        (TokenKind::Null, "null"),
        (TokenKind::String, "\"text\""),
        (TokenKind::Number, "-0.0e+1"),
    ];
    for (kind, lexeme) in expected {
        let (actual_kind, actual_lexeme, span) = next(&mut lexer);
        assert_eq!(actual_kind, kind);
        assert_eq!(actual_lexeme, lexeme);
        assert_eq!(&source[span.start()..span.end()], lexeme);
    }
    let (kind, lexeme, span) = next(&mut lexer);
    assert_eq!(kind, TokenKind::Eof);
    assert!(lexeme.is_empty());
    assert_eq!(span.start(), source.len());
    assert_eq!(span.end(), source.len());
}

#[test]
fn lexer_accepts_only_the_four_json_whitespace_bytes() {
    let mut lexer = Lexer::new(b" \t\r\ntrue", limits()).unwrap();
    assert_eq!(next(&mut lexer).0, TokenKind::True);
    let mut lexer = Lexer::new("\u{00a0}true".as_bytes(), limits()).unwrap();
    assert_eq!(
        lexer.next_token().unwrap_err().kind,
        JsonErrorKind::UnexpectedCharacter
    );
    let mut lexer = Lexer::new("\u{2003}".as_bytes(), limits()).unwrap();
    assert_eq!(
        lexer.next_token().unwrap_err().kind,
        JsonErrorKind::UnexpectedCharacter
    );
}

#[test]
fn empty_input_and_whitespace_return_empty_eof_spans() {
    for source in ["", " \t\n\r"] {
        let mut lexer = Lexer::new(source.as_bytes(), limits()).unwrap();
        let token = lexer.next_token().unwrap();
        assert_eq!(token.kind, TokenKind::Eof);
        assert_eq!(token.span.start(), source.len());
        assert_eq!(token.span.end(), source.len());
    }
}

#[test]
fn lexer_is_incremental_and_does_not_claim_to_validate_document_grammar() {
    let mut lexer = Lexer::new(b"true false {\"a\" 1,}", limits()).unwrap();
    assert_eq!(next(&mut lexer).0, TokenKind::True);
    assert_eq!(next(&mut lexer).0, TokenKind::False);
    assert_eq!(next(&mut lexer).0, TokenKind::BeginObject);
    assert_eq!(next(&mut lexer).0, TokenKind::String);
    assert_eq!(next(&mut lexer).0, TokenKind::Number);
    assert_eq!(next(&mut lexer).0, TokenKind::Comma);
    assert_eq!(next(&mut lexer).0, TokenKind::EndObject);
    assert_eq!(next(&mut lexer).0, TokenKind::Eof);
}

#[test]
fn lexer_rejects_comments_json5_quotes_and_unknown_characters() {
    for source in ["// hi", "/* hi */", "'single'", "+1", "NaN", "Infinity"] {
        let mut lexer = Lexer::new(source.as_bytes(), limits()).unwrap();
        assert!(lexer.next_token().is_err(), "{source}");
    }
}

#[test]
fn literals_are_case_sensitive_and_reject_adjacent_non_delimiters() {
    for source in ["True", "FALSE", "NULL"] {
        let mut lexer = Lexer::new(source.as_bytes(), limits()).unwrap();
        assert!(lexer.next_token().is_err(), "{source}");
    }
    for source in ["truex", "false0", "null_", "tru"] {
        let mut lexer = Lexer::new(source.as_bytes(), limits()).unwrap();
        assert_eq!(
            lexer.next_token().unwrap_err().kind,
            JsonErrorKind::InvalidLiteral
        );
    }
    let mut lexer = Lexer::new(b"true false", limits()).unwrap();
    assert_eq!(next(&mut lexer).0, TokenKind::True);
    assert_eq!(next(&mut lexer).0, TokenKind::False);
}

#[test]
fn lexer_becomes_failed_after_a_fatal_error_and_does_not_recover() {
    let mut lexer = Lexer::new(b"?true", limits()).unwrap();
    assert_eq!(
        lexer.next_token().unwrap_err().kind,
        JsonErrorKind::UnexpectedCharacter
    );
    assert_eq!(
        lexer.next_token().unwrap_err().kind,
        JsonErrorKind::LexerAlreadyFailed
    );
}

#[test]
fn number_lexer_preserves_every_valid_requested_lexeme() {
    let values = [
        "0",
        "-0",
        "0.0",
        "-0.0",
        "1",
        "1.0",
        "1.00",
        "1e0",
        "1E0",
        "1E+00",
        "1e-00",
        "1.2300e+004",
        "9007199254740993",
        "9223372036854775807",
        "9223372036854775808",
        "-9223372036854775808",
        "-9223372036854775809",
        "18446744073709551615",
        "18446744073709551616",
        "1e400",
        "1e-400",
        "-1e-400",
        "5e-324",
        "1.7976931348623157e308",
    ];
    for value in values {
        let mut lexer = Lexer::new(value.as_bytes(), limits()).unwrap();
        let (kind, lexeme, span) = next(&mut lexer);
        assert_eq!(kind, TokenKind::Number, "{value}");
        assert_eq!(lexeme, value);
        assert_eq!(
            super::number::validate_number(value, limits().max_number_bytes),
            Ok(())
        );
        assert_eq!(span.end() - span.start(), value.len());
        assert_eq!(next(&mut lexer).0, TokenKind::Eof);
    }
}

#[test]
fn number_scanner_accepts_long_values_without_numeric_conversion() {
    let long_integer = "9".repeat(200);
    super::number::validate_number(&long_integer, limits().max_number_bytes).unwrap();
    let long_fraction = format!("0.{}", "1234567890".repeat(40));
    super::number::validate_number(&long_fraction, limits().max_number_bytes).unwrap();
    let long_exponent = format!("1e+{}", "9".repeat(120));
    super::number::validate_number(&long_exponent, limits().max_number_bytes).unwrap();
}

#[test]
fn number_scanner_rejects_malformed_forms_as_single_invalid_numbers() {
    for value in [
        "01",
        "-01",
        "+1",
        ".5",
        "1.",
        "1e",
        "1e+",
        "1e-",
        "-",
        "--1",
        "NaN",
        "Infinity",
        "-Infinity",
        "0x10",
        "1_000",
        "1abc",
        "1+2",
        "1..2",
        "00.1",
    ] {
        assert!(
            super::number::validate_number(value, limits().max_number_bytes).is_err(),
            "{value}"
        );
        if value.starts_with('-') || value.starts_with(|c: char| c.is_ascii_digit()) {
            let mut lexer = Lexer::new(value.as_bytes(), limits()).unwrap();
            assert_eq!(
                lexer.next_token().unwrap_err().kind,
                JsonErrorKind::InvalidNumber,
                "{value}"
            );
        }
    }
}

#[test]
fn standalone_number_validation_requires_the_entire_input() {
    for input in ["1 ", " 1", "1,", "1true", "1\n"] {
        assert!(
            super::number::validate_number(input, limits().max_number_bytes).is_err(),
            "{input:?}"
        );
    }
    super::number::validate_number("-0", limits().max_number_bytes).unwrap();
}

#[test]
fn standalone_number_validation_uses_the_same_length_limited_scanner() {
    assert!(super::number::validate_number("123", 3).is_ok());
    let error = super::number::validate_number("123", 2).unwrap_err();
    assert_eq!(error.kind, JsonErrorKind::ResourceLimitExceeded);
    assert_eq!(error.limit.unwrap().kind, LimitKind::NumberToken);
}

#[test]
fn number_token_span_includes_sign_fraction_and_exponent() {
    let source = "[  -1.2300E+004 ]";
    let mut lexer = Lexer::new(source.as_bytes(), limits()).unwrap();
    assert_eq!(next(&mut lexer).0, TokenKind::BeginArray);
    let (kind, lexeme, span) = next(&mut lexer);
    assert_eq!(kind, TokenKind::Number);
    assert_eq!(lexeme, "-1.2300E+004");
    assert_eq!(&source[span.start()..span.end()], "-1.2300E+004");
}

#[test]
fn string_decoder_borrows_unescaped_empty_ascii_and_unicode_strings() {
    for (source, expected) in [("\"\"", ""), ("\"hello\"", "hello"), ("\"音楽\"", "音楽")] {
        let span = SourceSpan::new(source, 0, source.len()).unwrap();
        let decoded = decode_json_string(source, span, 100).unwrap();
        assert!(matches!(decoded, Cow::Borrowed(_)));
        assert_eq!(decoded, expected);
    }
}

#[test]
fn string_decoder_handles_every_simple_escape_and_control_escape() {
    let source = r#""\"\\\/\b\f\n\r\t\u0000""#;
    let span = SourceSpan::new(source, 0, source.len()).unwrap();
    let decoded = decode_json_string(source, span, 100).unwrap();
    assert_eq!(decoded, "\"\\/\u{0008}\u{000c}\n\r\t\0");
    assert!(matches!(decoded, Cow::Owned(_)));
}

#[test]
fn string_decoder_decodes_bmp_and_surrogate_pair_without_normalization() {
    let source = r#""\u3042\uD83D\uDE00e\u0301""#;
    let span = SourceSpan::new(source, 0, source.len()).unwrap();
    let decoded = decode_json_string(source, span, 100).unwrap();
    assert_eq!(decoded, "あ😀e\u{301}");
    assert_ne!(decoded, "あ😀é");
}

#[test]
fn string_decoder_accepts_direct_unicode_and_feff_inside_strings() {
    let source = "\"é😀\u{feff}\"";
    let span = SourceSpan::new(source, 0, source.len()).unwrap();
    assert_eq!(
        decode_json_string(source, span, 100).unwrap(),
        "é😀\u{feff}"
    );
}

#[test]
fn string_decoder_rejects_invalid_escapes_controls_and_unicode() {
    let invalid = [
        r#""\x41""#,
        r#""\v""#,
        r#""\0""#,
        r#""\U00000041""#,
        r#""\u12""#,
        r#""\u12xz""#,
        r#""\uD800""#,
        r#""\uDC00""#,
        r#""\uD800\u0041""#,
        r#""\uD800\uD800""#,
        r#""\uD800\u""#,
        r#""\é""#,
        r#""\u00é0""#,
        "\"bare\nline\"",
        "\"nul\0byte\"",
        "\"unterminated",
        "\"trailing\\",
    ];
    for source in invalid {
        let result = SourceSpan::new(source, 0, source.len())
            .ok_or(())
            .and_then(|span| {
                decode_json_string(source, span, limits().max_string_bytes).map_err(|_| ())
            });
        assert!(result.is_err(), "{source:?}");
        let mut lexer = Lexer::new(source.as_bytes(), limits()).unwrap();
        let error = lexer.next_token().unwrap_err();
        assert!(
            error
                .span
                .is_none_or(|span| source.get(span.start()..span.end()).is_some()),
            "non-boundary span for {source:?}: {error:?}"
        );
    }
}

#[test]
fn decoder_rejects_invalid_or_non_string_spans_without_panicking() {
    let source = "\"ok\"";
    let invalid = SourceSpan::new("longer", 5, 6).unwrap();
    assert_eq!(
        decode_json_string(source, invalid, 100).unwrap_err().kind,
        JsonErrorKind::InvalidSpan
    );
    let partial = SourceSpan::new(source, 0, 2).unwrap();
    assert_eq!(
        decode_json_string(source, partial, 100).unwrap_err().kind,
        JsonErrorKind::InvalidSpan
    );
    let non_string = SourceSpan::new("123", 0, 3).unwrap();
    assert_eq!(
        decode_json_string("123", non_string, 100).unwrap_err().kind,
        JsonErrorKind::InvalidString
    );
}

#[test]
fn lexer_checks_string_byte_span_including_quotes_and_escapes() {
    let source = "[\"é\",\"\\u3042\"]";
    let mut lexer = Lexer::new(source.as_bytes(), limits()).unwrap();
    assert_eq!(next(&mut lexer).0, TokenKind::BeginArray);
    let (_, raw, span) = next(&mut lexer);
    assert_eq!(raw, "\"é\"");
    assert_eq!(span.end() - span.start(), 4);
    assert_eq!(decode_json_string(source, span, 100).unwrap(), "é");
    assert_eq!(next(&mut lexer).0, TokenKind::Comma);
    let (_, raw, span) = next(&mut lexer);
    assert_eq!(raw, r#""\u3042""#);
    assert_eq!(span.end() - span.start(), 8);
    assert_eq!(decode_json_string(source, span, 100).unwrap(), "あ");
}

#[test]
fn lexer_rejects_bom_but_allows_feff_inside_a_string() {
    let mut bom = vec![0xEF, 0xBB, 0xBF];
    bom.extend_from_slice(b"null");
    let error = Lexer::new(&bom, limits()).unwrap_err();
    assert_eq!(error.kind, JsonErrorKind::UnexpectedBom);
    assert_eq!(error.span.unwrap().start(), 0);
    let mut lexer = Lexer::new("\"\u{feff}\"".as_bytes(), limits()).unwrap();
    let token = lexer.next_token().unwrap();
    assert_eq!(
        decode_json_string(lexer.source(), token.span, 20).unwrap(),
        "\u{feff}"
    );
}

#[test]
fn invalid_utf8_reports_byte_offset_and_optional_error_length_without_span() {
    for (bytes, valid_up_to, error_len) in [
        (&[0xFF][..], 0, Some(1)),
        (&[0xC3, 0x28][..], 0, Some(1)),
        (&[0xC0, 0xAF][..], 0, Some(1)),
        (&[0xE2, 0x82][..], 0, None),
        (&[0xED, 0xA0, 0x80][..], 0, Some(1)),
        (&[b'a', 0xFF][..], 1, Some(1)),
    ] {
        let error = Lexer::new(bytes, limits()).unwrap_err();
        assert_eq!(error.kind, JsonErrorKind::InvalidUtf8);
        assert!(error.span.is_none());
        let info = error.utf8.unwrap();
        assert_eq!(info.valid_up_to, valid_up_to);
        assert_eq!(info.error_len, error_len);
    }
}

#[test]
fn input_limit_is_checked_before_utf8_and_before_source_creation() {
    let mut configuration = limits();
    configuration.max_input_bytes = 1;
    let error = Lexer::new(&[0xFF, 0xFE], configuration).unwrap_err();
    assert_eq!(error.kind, JsonErrorKind::ResourceLimitExceeded);
    let limit = error.limit.unwrap();
    assert_eq!(limit.kind, LimitKind::InputSize);
    assert_eq!(limit.maximum, 1);
    assert_eq!(limit.observed, 2);
    assert!(error.utf8.is_none());
}

#[test]
fn input_limit_accepts_exact_boundary_and_zero_for_empty_input() {
    let mut configuration = limits();
    configuration.max_input_bytes = 4;
    assert!(Lexer::new(b"null", configuration).is_ok());
    configuration.max_input_bytes = 0;
    assert!(Lexer::new(b"", configuration).is_ok());
    let error = Lexer::new(b" ", configuration).unwrap_err();
    assert_eq!(error.limit.unwrap().maximum, 0);
}

#[test]
fn number_limit_is_enforced_while_scanning_and_stops_at_first_excess_byte() {
    let source = format!("{}{}", "9".repeat(1_000_000), "x".repeat(1_000_000));
    let mut configuration = limits();
    configuration.max_number_bytes = 8;
    let mut lexer = Lexer::new(source.as_bytes(), configuration).unwrap();
    let error = lexer.next_token().unwrap_err();
    let limit = error.limit.unwrap();
    assert_eq!(limit.kind, LimitKind::NumberToken);
    assert_eq!(limit.maximum, 8);
    assert_eq!(limit.observed, 9);
    assert_eq!(error.span.unwrap().end(), 9);
}

#[test]
fn number_limit_boundaries_and_zero_are_exact() {
    let mut configuration = limits();
    configuration.max_number_bytes = 3;
    let mut lexer = Lexer::new(b"123", configuration).unwrap();
    assert_eq!(next(&mut lexer).0, TokenKind::Number);
    configuration.max_number_bytes = 2;
    let mut lexer = Lexer::new(b"123", configuration).unwrap();
    assert_eq!(lexer.next_token().unwrap_err().limit.unwrap().observed, 3);
    configuration.max_number_bytes = 0;
    let mut lexer = Lexer::new(b"0", configuration).unwrap();
    let error = lexer.next_token().unwrap_err();
    assert_eq!(error.limit.unwrap().kind, LimitKind::NumberToken);
}

#[test]
fn number_limit_is_separate_from_invalid_number_errors() {
    let mut configuration = limits();
    configuration.max_number_bytes = 20;
    let mut lexer = Lexer::new(b"01", configuration).unwrap();
    let error = lexer.next_token().unwrap_err();
    assert_eq!(error.kind, JsonErrorKind::InvalidNumber);
    assert!(error.limit.is_none());
    configuration.max_number_bytes = 1;
    let mut lexer = Lexer::new(b"12", configuration).unwrap();
    let error = lexer.next_token().unwrap_err();
    assert_eq!(error.kind, JsonErrorKind::ResourceLimitExceeded);
    assert_eq!(error.limit.unwrap().kind, LimitKind::NumberToken);
}

#[test]
fn string_limit_counts_raw_utf8_bytes_quotes_and_escape_spelling_during_scan() {
    let mut configuration = limits();
    configuration.max_string_bytes = 4;
    let mut lexer = Lexer::new("\"é\"".as_bytes(), configuration).unwrap();
    assert_eq!(next(&mut lexer).0, TokenKind::String);
    configuration.max_string_bytes = 3;
    let mut lexer = Lexer::new("\"é\"".as_bytes(), configuration).unwrap();
    let error = lexer.next_token().unwrap_err();
    assert_eq!(error.limit.unwrap().observed, 4);
    configuration.max_string_bytes = 8;
    let mut lexer = Lexer::new(br#""\u3042""#, configuration).unwrap();
    assert_eq!(next(&mut lexer).0, TokenKind::String);
    configuration.max_string_bytes = 7;
    let mut lexer = Lexer::new(br#""\u3042""#, configuration).unwrap();
    assert_eq!(lexer.next_token().unwrap_err().limit.unwrap().observed, 8);
}

#[test]
fn string_limit_checks_zero_and_stops_before_scanning_the_long_tail() {
    let source = format!("\"{}{}", "a".repeat(1_000_000), "\\x".repeat(1_000_000));
    let mut configuration = limits();
    configuration.max_string_bytes = 10;
    let mut lexer = Lexer::new(source.as_bytes(), configuration).unwrap();
    let error = lexer.next_token().unwrap_err();
    let limit = error.limit.unwrap();
    assert_eq!(limit.kind, LimitKind::StringToken);
    assert_eq!(limit.maximum, 10);
    assert_eq!(limit.observed, 11);
    assert_eq!(error.span.unwrap().end(), 11);

    configuration.max_string_bytes = 0;
    let mut lexer = Lexer::new(b"\"\"", configuration).unwrap();
    assert_eq!(lexer.next_token().unwrap_err().limit.unwrap().observed, 1);
}

#[test]
fn string_limit_fails_before_constructing_an_oversized_decode_result() {
    let source = format!("\"{}\\n\"", "x".repeat(100));
    let span = SourceSpan::new(&source, 0, source.len()).unwrap();
    let error = decode_json_string(&source, span, 16).unwrap_err();
    assert_eq!(error.kind, JsonErrorKind::ResourceLimitExceeded);
    assert_eq!(error.limit.unwrap().kind, LimitKind::StringToken);
}

#[test]
fn multibyte_invalid_escape_limit_error_uses_a_valid_utf8_span() {
    let source = r#""\é""#;
    let mut configuration = limits();
    configuration.max_string_bytes = 2;
    let mut lexer = Lexer::new(source.as_bytes(), configuration).unwrap();
    let error = lexer.next_token().unwrap_err();
    assert_eq!(error.kind, JsonErrorKind::ResourceLimitExceeded);
    let span = error.span.unwrap();
    assert!(source.is_char_boundary(span.start()));
    assert!(source.is_char_boundary(span.end()));
    assert_eq!(span.end(), 4);
}

#[test]
fn resource_defaults_are_present_but_depth_and_node_limits_are_not_applied_here() {
    let defaults = JsonLimits::default();
    assert_eq!(defaults.max_input_bytes, 64 * 1024 * 1024);
    assert_eq!(defaults.max_depth, 128);
    assert_eq!(defaults.max_number_bytes, 4_096);
    assert_eq!(defaults.max_string_bytes, 8 * 1024 * 1024);
    assert_eq!(defaults.max_nodes, 1_000_000);
}

#[test]
fn invalid_utf8_and_utf8_escape_failures_are_distinct() {
    assert_eq!(
        Lexer::new(&[0x22, 0xFF, 0x22], limits()).unwrap_err().kind,
        JsonErrorKind::InvalidUtf8
    );
    let source = r#""\uD800""#;
    let mut lexer = Lexer::new(source.as_bytes(), limits()).unwrap();
    assert_eq!(
        lexer.next_token().unwrap_err().kind,
        JsonErrorKind::InvalidUnicode
    );
}

#[test]
fn deterministic_arbitrary_bytes_never_panic() {
    let mut state = 0x9E37_79B9_u32;
    for length in 0..96 {
        let mut bytes = Vec::with_capacity(length);
        for _ in 0..length {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            bytes.push(state as u8);
        }
        let result = std::panic::catch_unwind(|| {
            let Ok(mut lexer) = Lexer::new(&bytes, limits()) else {
                return;
            };
            for _ in 0..=bytes.len() + 1 {
                match lexer.next_token() {
                    Ok(token) if token.kind == TokenKind::Eof => return,
                    Ok(_) => {}
                    Err(_) => return,
                }
            }
        });
        assert!(
            result.is_ok(),
            "panic for generated bytes at length {length}"
        );
    }
}

#[test]
fn malformed_utf8_and_json_escape_families_are_rejected_without_panic() {
    let invalid_utf8 = [
        vec![0x80],
        vec![0xC0, 0xAF],
        vec![0xE2, 0x82],
        vec![0xF0, 0x9F, 0x98],
        vec![0xED, 0xA0, 0x80],
    ];
    for bytes in invalid_utf8 {
        assert!(Lexer::new(&bytes, limits()).is_err());
    }
    for suffix in ["\\", "\\u", "\\u0", "\\u00", "\\u000", "\\uD800", "\\uDFFF"] {
        let source = format!("\"{suffix}\"");
        let mut lexer = Lexer::new(source.as_bytes(), limits()).unwrap();
        assert!(lexer.next_token().is_err(), "{source:?}");
    }
}
