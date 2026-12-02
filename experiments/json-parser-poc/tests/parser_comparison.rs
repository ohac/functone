use json_syntax::{Object, Parse, Value};
use serde::de::{MapAccess, Visitor};
use serde::{Deserialize, Deserializer};
use serde_json::Number;
use std::fmt;
use std::time::Instant;

const LEXICAL_NUMBERS: &[&str] = &[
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

fn syntax_number_token(token: &str) -> String {
    let (value, _) = Value::parse_str(token).expect("valid JSON number");
    match value {
        Value::Number(number) => number.to_string(),
        other => panic!("expected Number, got {other:?}"),
    }
}

fn syntax_keys_and_spans(source: &str) -> Vec<(String, (usize, usize))> {
    let (value, code_map) = Value::parse_str(source).expect("valid JSON object");
    let Value::Object(object) = value else {
        panic!("expected object")
    };
    object
        .iter_mapped(&code_map, 0)
        .map(|entry| {
            let key = entry.value.key.value.to_string();
            let span = code_map[entry.value.key.offset].span;
            (key, (span.start(), span.end()))
        })
        .collect()
}

fn syntax_spans_are_slices(source: &str) -> bool {
    let Ok((value, code_map)) = Value::parse_str(source) else {
        return false;
    };
    let _ = value;
    code_map
        .iter()
        .all(|(_, entry)| source.get(entry.span.start()..entry.span.end()).is_some())
}

#[test]
fn json_syntax_preserves_all_requested_numeric_lexemes() {
    for token in LEXICAL_NUMBERS {
        assert_eq!(syntax_number_token(token), *token, "{token}");
    }
    let long_integer = "9".repeat(256);
    assert_eq!(syntax_number_token(&long_integer), long_integer);

    let long_fraction = format!("0.{}", "1234567890".repeat(32));
    assert_eq!(syntax_number_token(&long_fraction), long_fraction);

    let long_exponent = format!("1e+{}", "7".repeat(64));
    assert_eq!(syntax_number_token(&long_exponent), long_exponent);

    let nested = r#"{"outer":[{"number":1.2300E+004}]}"#;
    let (value, _) = Value::parse_str(nested).unwrap();
    assert!(format!("{value:?}").contains("1.2300E+004"));
}

#[test]
fn serde_json_arbitrary_precision_is_not_a_lexical_round_trip() {
    let mut unequal = Vec::new();
    for token in LEXICAL_NUMBERS {
        let parsed: Number = serde_json::from_str(token).expect("valid JSON number");
        let displayed = parsed.to_string();
        if displayed != *token {
            unequal.push((*token, displayed));
        }
    }
    assert!(unequal.iter().any(|(input, _)| *input == "1E0"));

    assert!(!unequal.is_empty(), "the POC should preserve known losses");
    assert!(
        unequal.iter().any(|(input, _)| input.contains('E')),
        "expected an exponent spelling loss; got {unequal:?}"
    );

    let parsed: Number = serde_json::from_str("-0").unwrap();
    assert_eq!(parsed.to_string(), "-0");

    let parsed: Number = serde_json::from_str("1e400").unwrap();
    assert_eq!(parsed.to_string(), "1e+400");
}

#[test]
fn serde_json_value_collapses_duplicates_even_with_preserve_order() {
    for source in [
        r#"{"gain":1,"gain":2}"#,
        r#"{"gain":1,"\u0067ain":2}"#,
        r#"{"nodes":[{"id":"a","id":"b"}]}"#,
    ] {
        let value: serde_json::Value = serde_json::from_str(source).unwrap();
        if source.contains("nodes") {
            assert_eq!(value["nodes"][0].as_object().unwrap().len(), 1);
            assert_eq!(value["nodes"][0]["id"], "b");
        } else {
            assert_eq!(value.as_object().unwrap().len(), 1);
            assert_eq!(value["gain"], 2);
        }
    }
}

#[derive(Debug, PartialEq)]
struct InBandMap(Vec<(String, String)>);

impl<'de> Deserialize<'de> for InBandMap {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct MapVisitor;
        impl<'de> Visitor<'de> for MapVisitor {
            type Value = InBandMap;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a map-like value")
            }

            fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
            where
                A: MapAccess<'de>,
            {
                let mut entries = Vec::new();
                while let Some(entry) = map.next_entry::<String, String>()? {
                    entries.push(entry);
                }
                Ok(InBandMap(entries))
            }
        }
        deserializer.deserialize_any(MapVisitor)
    }
}

#[test]
fn serde_arbitrary_precision_in_band_marker_is_ambiguous_to_generic_visitors() {
    let number: InBandMap = serde_json::from_str("1e400").unwrap();
    let object: InBandMap =
        serde_json::from_str(r#"{"$serde_json::private::Number":"1e+400"}"#).unwrap();
    assert_eq!(number, object);
}

#[test]
fn serde_raw_value_preserves_a_value_slice_but_not_structural_locations() {
    use serde_json::value::RawValue;
    let source = r#"{"n":-0,"nested":{"n":1E+00},"text":"x"}"#;
    let raw: &RawValue = serde_json::from_str(source).unwrap();
    assert_eq!(raw.get(), source);
}

#[test]
fn json_syntax_preserves_order_duplicates_and_decoded_key_spans() {
    let source =
        r#"{"gain":1,"\u0067ain":2,"あ":3,"\u3042":4,"😀":5,"\uD83D\uDE00":6,"":7,"0":8,"gain":9}"#;
    let keys = syntax_keys_and_spans(source);

    assert_eq!(
        keys.iter().map(|(key, _)| key.as_str()).collect::<Vec<_>>(),
        ["gain", "gain", "あ", "あ", "😀", "😀", "", "0", "gain"]
    );
    for (key, (start, end)) in &keys {
        let token = &source[*start..*end];
        assert!(token.starts_with('"') && token.ends_with('"'));
        assert!(!key.is_empty() || token == "\"\"");
    }
    assert_eq!(keys.iter().filter(|(key, _)| key == "gain").count(), 3);
}

#[test]
fn json_syntax_does_not_normalize_case_or_unicode_normalization() {
    let source = r#"{"A":1,"a":2,"é":3,"e\u0301":4}"#;
    let keys = syntax_keys_and_spans(source);
    assert_eq!(
        keys.iter().map(|(key, _)| key.as_str()).collect::<Vec<_>>(),
        ["A", "a", "é", "e\u{301}"]
    );
}

#[test]
fn numeric_looking_strings_remain_distinct_from_numbers() {
    let (value, _) = Value::parse_str(r#"["1",1,"-0",-0]"#).unwrap();
    let Value::Array(values) = value else {
        panic!()
    };
    assert!(matches!(values[0], Value::String(_)));
    assert!(matches!(values[1], Value::Number(_)));
    assert!(matches!(values[2], Value::String(_)));
    assert!(matches!(values[3], Value::Number(_)));
}

#[test]
fn nested_duplicates_are_retained_and_can_be_located() {
    let source = r#"{"graphs":{"main":{"nodes":[{"id":"a","id":"b"}]}}}"#;
    let (value, code_map) = Value::parse_str(source).unwrap();
    let Value::Object(root) = value else { panic!() };
    assert_eq!(root.len(), 1);
    assert!(syntax_spans_are_slices(source));
    let rendered = format!("{root:?}");
    assert!(rendered.contains("id") && rendered.contains("a") && rendered.contains("b"));
    assert!(code_map.len() > 10);
}

#[test]
fn json_syntax_accepts_special_looking_key_as_ordinary_json_key() {
    let source = r#"{"$serde_json::private::Number":"123","$serde_json::private::RawValue":"x"}"#;
    let (value, _) = Value::parse_str(source).unwrap();
    let Value::Object(object) = value else {
        panic!()
    };
    assert_eq!(object.len(), 2);
    assert_eq!(
        object.iter().next().unwrap().key.as_str(),
        "$serde_json::private::Number"
    );
}

#[test]
fn json_syntax_reports_byte_spans_for_values_and_keys() {
    let source = "{\r\n  \"名前\": \"あ\",\r\n  \"number\": -0.0,\n  \"\\u0067ain\": 1E+00\n}";
    let (value, map) = Value::parse_str(source).unwrap();
    assert!(syntax_spans_are_slices(source));
    let Value::Object(object) = value else {
        panic!()
    };
    let mapped = object.iter_mapped(&map, 0).collect::<Vec<_>>();
    let key_token = |index: usize| {
        let span = map[mapped[index].value.key.offset].span;
        &source[span.start()..span.end()]
    };
    assert_eq!(key_token(0), "\"名前\"");
    assert_eq!(key_token(2), "\"\\u0067ain\"");
    let value_span = map[mapped[0].value.value.offset].span;
    assert_eq!(&source[value_span.start()..value_span.end()], "\"あ\"");
}

#[test]
fn json_syntax_is_strict_for_json_grammar_and_root_scalars_remain_json() {
    for invalid in [
        "01",
        "-01",
        "+1",
        ".5",
        "1.",
        "1e",
        "1e+",
        "NaN",
        "Infinity",
        "-Infinity",
        "/*comment*/1",
        "//comment\n1",
        "[1,]",
        "{'a':1}",
        "{a:1}",
        r#""\q""#,
        "\"unterminated",
        "{",
        "[",
        "1 2",
        "1x",
        "",
        " \n\t",
        "\u{000b}1",
    ] {
        assert!(Value::parse_str(invalid).is_err(), "accepted {invalid:?}");
    }
    for scalar in ["null", "false", "42", "\"ok\""] {
        assert!(
            Value::parse_str(scalar).is_ok(),
            "rejected JSON scalar {scalar}"
        );
    }
}

#[test]
fn unicode_escape_and_utf8_rules_are_strict() {
    for valid in [r#""あ""#, r#""\u3042""#, r#""\uD83D\uDE00""#] {
        assert!(Value::parse_str(valid).is_ok(), "rejected {valid}");
    }
    for invalid in [
        r#""\uD83D""#,
        r#""\uDE00""#,
        r#""\uD83D\u0041""#,
        r#""\x20""#,
        "\"line\nfeed\"",
    ] {
        assert!(Value::parse_str(invalid).is_err(), "accepted {invalid:?}");
    }
    assert!(Value::parse_str("\u{feff}null").is_err());
}

#[test]
fn utf8_prevalidation_reports_byte_error_details_without_source_span() {
    for (bytes, valid_up_to, error_len) in [
        (&[0xff][..], 0, Some(1)),
        (&[0xe2, 0x28, 0xa1][..], 0, Some(1)),
        (&[0xc0, 0xaf][..], 0, Some(1)),
        (&[0xed, 0xa0, 0x80][..], 0, Some(1)),
        (&[b'"', 0xe3, 0x81][..], 1, None),
    ] {
        let error = std::str::from_utf8(bytes).unwrap_err();
        assert_eq!(error.valid_up_to(), valid_up_to);
        assert_eq!(error.error_len(), error_len);
    }
    let bytes = vec![b'{', b'"', b'x', b'"', b':', 0xff, b'}'];
    let error = std::str::from_utf8(&bytes).unwrap_err();
    assert_eq!(error.valid_up_to(), 5);
}

#[test]
fn json_syntax_slice_parser_reports_invalid_utf8_byte_position() {
    let bytes = [b'{', b'"', b'x', b'"', b':', 0xff, b'}'];
    let error = Value::parse_slice(&bytes).unwrap_err();
    assert_eq!(error.position(), 5);
}

#[test]
fn serde_json_from_slice_rejects_invalid_utf8() {
    let bytes = [b'"', 0xed, 0xa0, 0x80, b'"'];
    assert!(serde_json::from_slice::<serde_json::Value>(&bytes).is_err());
}

#[test]
fn json_syntax_has_no_native_depth_limit_but_parsing_is_iterative() {
    for depth in [127, 128, 129, 512] {
        let source = format!("{}0{}", "[".repeat(depth), "]".repeat(depth));
        assert!(Value::parse_str(&source).is_ok(), "rejected depth {depth}");
    }
}

#[test]
fn serde_json_is_strict_and_has_its_own_fixed_recursion_limit() {
    for invalid in [
        "01", "-01", "+1", ".5", "1.", "1e", "1e+", "NaN", "Infinity", "/*c*/1", "[1,]", "{'a':1}",
        "{a:1}", "1 2", "", " \n\t",
    ] {
        assert!(
            serde_json::from_str::<serde_json::Value>(invalid).is_err(),
            "accepted {invalid:?}"
        );
    }
    assert!(serde_json::from_str::<serde_json::Value>("\u{feff}null").is_err());
    for depth in [127, 128, 129, 512] {
        let source = format!("{}0{}", "[".repeat(depth), "]".repeat(depth));
        let result = serde_json::from_str::<serde_json::Value>(&source);
        if depth <= 127 {
            assert!(result.is_ok(), "rejected depth {depth}");
        } else {
            assert!(result.is_err(), "accepted depth {depth}");
        }
    }
}

#[test]
fn json_syntax_node_count_is_only_available_after_tree_construction() {
    let source = "[0,1,{\"x\":[true,null]}]";
    let (value, _) = Value::parse_str(source).unwrap();
    assert_eq!(value.volume(), 7);
}

#[test]
fn json_syntax_does_not_enforce_a_number_token_limit_during_parse() {
    let token = "9".repeat(4097);
    let (value, _) = Value::parse_str(&token).unwrap();
    let Value::Number(number) = value else {
        panic!()
    };
    assert_eq!(number.to_string().len(), 4097);
}

#[test]
fn source_size_can_be_rejected_before_either_candidate_is_invoked() {
    fn within_limit(source: &str, limit: usize) -> bool {
        source.len() <= limit
    }

    let source = "null";
    assert!(within_limit(source, source.len()));
    assert!(!within_limit(source, source.len() - 1));
}

#[test]
fn json_syntax_parser_errors_have_byte_positions() {
    let source = "{\n  \"x\": \"\\q\"\n}";
    let error = Value::parse_str(source).unwrap_err();
    assert!(error.position() > 0);
}

#[test]
fn object_helper_keeps_ordered_duplicate_entries() {
    let object = Object::from_vec(vec![
        json_syntax::object::Entry::new("a".into(), Value::Null),
        json_syntax::object::Entry::new("a".into(), Value::Boolean(true)),
    ]);
    assert_eq!(object.entries().len(), 2);
}

#[test]
#[ignore = "H.2f comparison timing; run explicitly in release mode"]
fn h2f_candidate_parser_timing_fixture() {
    let mut source = String::with_capacity(6_800_000);
    source.push('[');
    for index in 0..100_000usize {
        if index != 0 {
            source.push(',');
        }
        source.push_str(&format!(
            "{{\"id\":\"note{index}\",\"start\":{index},\"duration\":\"1/4\",\"velocity\":1.0,\"active\":true}}"
        ));
    }
    source.push(']');
    for round in 0..3 {
        let start = Instant::now();
        let (value, _code_map) = Value::parse_str(&source).unwrap();
        let syntax_elapsed = start.elapsed();
        let syntax_nodes = value.volume();
        drop(value);

        let start = Instant::now();
        let value: serde_json::Value = serde_json::from_str(&source).unwrap();
        let serde_elapsed = start.elapsed();
        assert!(value.is_array());
        eprintln!(
            "H2F_CANDIDATE round={round} fixture=event_like_100k input_bytes={} json_syntax_nodes={syntax_nodes} json_syntax_us={} serde_json_us={}",
            source.len(),
            syntax_elapsed.as_micros(),
            serde_elapsed.as_micros(),
        );
        drop(value);
    }
}
