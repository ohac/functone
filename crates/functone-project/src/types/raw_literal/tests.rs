use super::*;
use crate::json::limits::JsonLimits;
use crate::json::parser::parse_json;
use crate::types::{LogicalId, parse_rational, parse_u64_decimal};
use std::collections::HashSet;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::time::Instant;

use super::{
    RawLiteralBudget, RawLiteralLimitKind, RawLiteralLimits, raw_literal_from_json_with_budget,
};

fn parse_owned(input: &str) -> RawLiteral {
    let document = parse_json(input.as_bytes(), JsonLimits::default()).unwrap();
    raw_literal_from_json(&document, document.root()).unwrap()
}

fn hash(value: &impl Hash) -> u64 {
    let mut hasher = DefaultHasher::new();
    value.hash(&mut hasher);
    hasher.finish()
}

#[test]
fn all_scalar_kinds_are_owned_and_numbers_keep_their_lexemes() {
    assert_eq!(
        RawLiteral::null().unwrap().root().kind(),
        RawLiteralKind::Null
    );
    let boolean = RawLiteral::boolean(true).unwrap();
    assert_eq!(boolean.root().as_bool(), Some(true));
    assert_eq!(boolean.root().as_str(), None);
    let string = RawLiteral::string("日本語\0\n".to_owned()).unwrap();
    assert_eq!(string.root().as_str(), Some("日本語\0\n"));
    for lexeme in [
        "1",
        "1.0",
        "1.00",
        "1e0",
        "1E+00",
        "1.2300e+004",
        "0",
        "-0",
        "-0.0",
        "1e400",
        "1e-400",
        "9007199254740993",
        "18446744073709551616",
    ] {
        let value = RawLiteral::number(JsonNumberToken::new(lexeme.to_owned()).unwrap()).unwrap();
        assert_eq!(value.root().as_number().unwrap().as_str(), lexeme);
    }
    let long = format!("{}e+0001", "9".repeat(5_000));
    let long_raw = RawLiteral::number(JsonNumberToken::new(long.clone()).unwrap()).unwrap();
    assert_eq!(long_raw.root().as_number().unwrap().as_str(), long);
    assert_ne!(parse_owned("1"), parse_owned("1.0"));
    assert_ne!(parse_owned("0"), parse_owned("-0"));
}

#[test]
fn parser_and_public_construction_have_identical_normalized_arenas() {
    let parsed = parse_owned(r#"{"z":1.00E+00,"a":"\u0041","b":[3,2,1]}"#);
    let one = RawLiteral::number(JsonNumberToken::new("1.00E+00".into()).unwrap()).unwrap();
    let a = RawLiteral::string("A".into()).unwrap();
    let b = RawLiteral::array(
        ["3", "2", "1"]
            .into_iter()
            .map(|number| RawLiteral::number(JsonNumberToken::new(number.into()).unwrap()).unwrap())
            .collect(),
    )
    .unwrap();
    let constructed =
        RawLiteral::object(vec![("z".into(), one), ("a".into(), a), ("b".into(), b)]).unwrap();
    assert_eq!(parsed, constructed);
    assert_eq!(parsed.nodes, constructed.nodes);
    assert_eq!(parsed.node_count(), 7);

    let reversed = parse_owned(r#"{"b":[3,2,1],"a":"A","z":1.00E+00}"#);
    assert_eq!(parsed, reversed);
    assert_eq!(parsed.nodes, reversed.nodes);
    assert_eq!(
        parsed
            .root()
            .as_object()
            .unwrap()
            .map(|(key, _)| key)
            .collect::<Vec<_>>(),
        ["a", "b", "z"]
    );
    let array = parse_owned("[null,false,1,\"x\",[],{}]");
    assert_eq!(array.root().array_len(), Some(6));
    assert_eq!(
        array.root().get_index(0).unwrap().kind(),
        RawLiteralKind::Null
    );
    assert_eq!(
        array.root().get_index(5).unwrap().kind(),
        RawLiteralKind::Object
    );
    assert!(array.root().get_index(6).is_none());
}

#[test]
fn object_order_is_decoded_utf8_order_and_duplicate_construction_fails() {
    let value = RawLiteral::object(
        [
            "z", "a", "é", "A", "あ", "item2", "item10", "", "a/b", "a~b", "123",
        ]
        .into_iter()
        .map(|key| (key.to_owned(), RawLiteral::boolean(true).unwrap()))
        .collect(),
    )
    .unwrap();
    let keys = value
        .root()
        .as_object()
        .unwrap()
        .map(|(key, _)| key)
        .collect::<Vec<_>>();
    let mut expected = keys.clone();
    expected.sort_unstable();
    assert_eq!(keys, expected);
    let unicode_order = RawLiteral::object(vec![
        ("\u{10000}".into(), RawLiteral::null().unwrap()),
        ("\u{e000}".into(), RawLiteral::null().unwrap()),
    ])
    .unwrap();
    assert_eq!(
        unicode_order
            .root()
            .as_object()
            .unwrap()
            .map(|(key, _)| key)
            .collect::<Vec<_>>(),
        ["\u{e000}", "\u{10000}"]
    );
    assert_eq!(value.root().get("a/b").unwrap().as_bool(), Some(true));
    assert!(value.root().get("missing").is_none());
    assert_eq!(
        RawLiteral::object(vec![
            ("x".into(), RawLiteral::null().unwrap()),
            ("x".into(), RawLiteral::boolean(false).unwrap()),
        ]),
        Err(RawLiteralBuildError::DuplicateKey { key: "x".into() })
    );
    let control_key =
        RawLiteral::object(vec![("\0\n".into(), RawLiteral::null().unwrap())]).unwrap();
    assert_eq!(
        control_key.root().get("\0\n").unwrap().kind(),
        RawLiteralKind::Null
    );
}

#[test]
fn equality_and_hash_follow_structure_but_keep_number_lexemes() {
    let pairs = [
        (r#"{"a":1,"b":2}"#, r#"{"b":2,"a":1}"#, true),
        (r#"{"x":{"a":1,"b":2}}"#, r#"{"x":{"b":2,"a":1}}"#, true),
        (r#""A""#, r#""\u0041""#, true),
        ("[1,2]", "[2,1]", false),
        ("1", "1.0", false),
        (r#""2/4""#, r#""1/2""#, false),
        ("{}", "[]", false),
        ("null", "false", false),
    ];
    for (left, right, equal) in pairs {
        let left = parse_owned(left);
        let right = parse_owned(right);
        assert_eq!(left == right, equal, "{left:?} vs {right:?}");
        if equal {
            assert_eq!(hash(&left), hash(&right));
        }
    }
    let a = parse_owned(r#"{"a":1,"b":2}"#);
    let b = parse_owned(r#"{"b":2,"a":1}"#);
    assert_eq!(HashSet::from([a, b]).len(), 1);
}

#[test]
fn subtree_conversion_is_owned_and_excludes_unrelated_document_nodes() {
    fn convert_and_drop() -> RawLiteral {
        let input =
            String::from(r#"{"first":[8,9],"second":{"z":1.00E+00,"a":"\u0041"},"third":false}"#);
        let document = parse_json(input.as_bytes(), JsonLimits::default()).unwrap();
        let root = document.root();
        let object = document.node(root).unwrap();
        let JsonValue::Object(members) = &object.value else {
            panic!("fixture object")
        };
        let second = members
            .iter()
            .find(|member| member.key == "second")
            .unwrap()
            .value;
        raw_literal_from_json(&document, second).unwrap()
    }
    let subtree = convert_and_drop();
    assert_eq!(subtree.node_count(), 3);
    let root = subtree.root();
    assert_eq!(root.get("a").unwrap().as_str(), Some("A"));
    assert_eq!(
        root.get("z").unwrap().as_number().unwrap().as_str(),
        "1.00E+00"
    );
    let clone = subtree.clone();
    assert_eq!(subtree, clone);
    assert_eq!(hash(&subtree), hash(&clone));
    assert_eq!(format!("{subtree:?}"), format!("{clone:?}"));
}

#[test]
fn parser_rejects_duplicate_keys_before_raw_literal_conversion() {
    let error = parse_json(br#"{"x":1,"\u0078":2}"#, JsonLimits::default()).unwrap_err();
    assert_eq!(error.kind, crate::json::error::JsonErrorKind::DuplicateKey);
}

#[test]
fn raw_literal_budget_counts_nodes_and_decoded_owned_text_transactionally() {
    let input = r#"{"a": 1.00, "b": "あ"}"#;
    let document = parse_json(input.as_bytes(), JsonLimits::default()).unwrap();
    let mut budget = RawLiteralBudget::new(RawLiteralLimits {
        max_total_nodes: 3,
        max_total_text_bytes: 9,
    });
    let literal =
        raw_literal_from_json_with_budget(&document, document.root(), &mut budget).unwrap();
    assert_eq!(literal.node_count(), 3);
    assert_eq!(budget.used(), (3, 9));
    assert_eq!(
        RawLiteralLimits::default(),
        RawLiteralLimits {
            max_total_nodes: 1_000_000,
            max_total_text_bytes: 64 * 1024 * 1024,
        }
    );
}

#[test]
fn raw_literal_budget_failures_roll_back_and_can_be_reused() {
    let document = parse_json(r#"{"a":1}"#.as_bytes(), JsonLimits::default()).unwrap();
    let mut budget = RawLiteralBudget::new(RawLiteralLimits {
        max_total_nodes: 5,
        max_total_text_bytes: 2,
    });
    raw_literal_from_json_with_budget(&document, document.root(), &mut budget).unwrap();
    assert_eq!(budget.used(), (2, 2));

    let long_text = parse_json(r#""long""#.as_bytes(), JsonLimits::default()).unwrap();
    let long_text_span = long_text.node(long_text.root()).unwrap().span;
    let error =
        raw_literal_from_json_with_budget(&long_text, long_text.root(), &mut budget).unwrap_err();
    assert_eq!(
        error,
        RawLiteralBuildError::ResourceLimitExceeded {
            kind: RawLiteralLimitKind::TextBytes,
            maximum: 2,
            used: 2,
            requested: 4,
            observed: 6,
            span: Some(long_text_span),
        }
    );
    assert_eq!(budget.used(), (2, 2));
    assert_eq!(error.completion(), ValidationCompletion::Incomplete);
    assert_eq!(error.check_status(), CheckStatus::Failed);
    let diagnostic = error.diagnostic();
    assert_eq!(diagnostic.code, Code::ResourceLimitExceeded);
    assert_eq!(diagnostic.stage, Stage::Structure);
    assert_eq!(
        diagnostic.location.unwrap().source_span,
        Some(long_text_span)
    );
    assert!(!diagnostic.suppressed);
    assert_eq!(diagnostic.blocks, [Operation::Load].into());
    assert_eq!(budget.used(), (2, 2));

    let boolean = parse_json(b"true", JsonLimits::default()).unwrap();
    raw_literal_from_json_with_budget(&boolean, boolean.root(), &mut budget).unwrap();
    assert_eq!(budget.used(), (3, 2));
}

#[test]
fn raw_literal_node_budget_rejects_wide_children_before_scheduling_them() {
    let source = format!("[{}]", (0..100).map(|_| "0").collect::<Vec<_>>().join(","));
    let document = parse_json(source.as_bytes(), JsonLimits::default()).unwrap();
    let root_span = document.node(document.root()).unwrap().span;
    let mut budget = RawLiteralBudget::new(RawLiteralLimits {
        max_total_nodes: 10,
        max_total_text_bytes: usize::MAX,
    });
    let error =
        raw_literal_from_json_with_budget(&document, document.root(), &mut budget).unwrap_err();
    assert_eq!(
        error,
        RawLiteralBuildError::ResourceLimitExceeded {
            kind: RawLiteralLimitKind::Nodes,
            maximum: 10,
            used: 1,
            requested: 100,
            observed: 101,
            span: Some(root_span),
        }
    );
    assert_eq!(budget.used(), (0, 0));
}

#[test]
fn raw_literal_resource_errors_map_to_incomplete_non_suppressible_diagnostics() {
    let error = RawLiteralBuildError::AllocationFailed;
    assert_eq!(error.completion(), ValidationCompletion::Incomplete);
    assert_eq!(error.diagnostic().code, Code::AllocationFailed);
    assert!(!Code::AllocationFailed.metadata().suppressible);

    let syntax = RawLiteralBuildError::DuplicateKey { key: "x".into() };
    assert_eq!(syntax.completion(), ValidationCompletion::Complete);
    assert_eq!(syntax.diagnostic().code, Code::DuplicateKey);
    assert_eq!(
        RawLiteralBuildError::InvalidDocument.diagnostic().code,
        Code::InternalError
    );

    let resource = RawLiteralBuildError::ResourceLimitExceeded {
        kind: RawLiteralLimitKind::Nodes,
        maximum: 0,
        used: 0,
        requested: 1,
        observed: 1,
        span: None,
    };
    assert!(!Code::ResourceLimitExceeded.metadata().suppressible);
    let diagnostic = resource.diagnostic();
    assert_eq!(
        diagnostic.details.get("limit_kind"),
        Some(&DetailValue::String("raw_literal_nodes".into()))
    );
    assert_eq!(
        diagnostic.details.get("observed_at_least"),
        Some(&DetailValue::U64(1))
    );
    assert!(diagnostic.location.is_none());
    let mut collector = crate::diagnostic::DiagnosticCollector::new(0);
    collector.record_check(Stage::Structure, CheckStatus::Failed);
    collector.set_completion(ValidationCompletion::Incomplete);
    collector.push(diagnostic);
    let report = collector.finish();
    assert!(report.diagnostics.is_empty());
    assert!(report.diagnostics_truncated);
    assert!(report.summary.has_errors());
    assert!(report.summary.blocked_operations.contains(&Operation::Load));
    assert_eq!(
        report.checks.get(&Stage::Structure),
        Some(&CheckStatus::Failed)
    );
    assert_eq!(report.completion, ValidationCompletion::Incomplete);
}

#[test]
fn raw_literal_build_error_diagnostics_match_registry_stages_and_keep_error_contracts() {
    let cases = [
        (
            RawLiteralBuildError::DuplicateKey { key: "x".into() },
            ValidationCompletion::Complete,
        ),
        (
            RawLiteralBuildError::SizeOverflow,
            ValidationCompletion::Incomplete,
        ),
        (
            RawLiteralBuildError::AllocationFailed,
            ValidationCompletion::Incomplete,
        ),
        (
            RawLiteralBuildError::ResourceLimitExceeded {
                kind: RawLiteralLimitKind::Nodes,
                maximum: 0,
                used: 0,
                requested: 1,
                observed: 1,
                span: None,
            },
            ValidationCompletion::Incomplete,
        ),
        (
            RawLiteralBuildError::InvalidDocument,
            ValidationCompletion::Incomplete,
        ),
    ];

    for (error, expected_completion) in cases {
        let diagnostic = error.diagnostic();
        let metadata = diagnostic.code.metadata();
        assert!(metadata.stages.contains(&diagnostic.stage));
        assert_eq!(diagnostic.stage, Stage::Structure);
        assert_eq!(diagnostic.severity, crate::diagnostic::Severity::Error);
        assert!(!metadata.suppressible);
        assert_eq!(error.check_status(), CheckStatus::Failed);
        assert_eq!(error.completion(), expected_completion);
    }
}

#[test]
fn h2a_through_h2f_base_types_work_together_without_mutating_raw_values() {
    let source = r#"{
        "integer": 48000,
        "long_integer": "18446744073709551615",
        "float": -0.0,
        "rational": "6/8",
        "id": "main_graph",
        "raw": {"z": 1e400, "a": "\u0041", "b": [1.0, -0, "2/4"]}
    }"#;
    let value = parse_owned(source);
    let before = value.clone();
    let root = value.root();
    assert_eq!(
        root.get("integer").unwrap().as_number().unwrap().to_u32(),
        Ok(48_000)
    );
    assert_eq!(
        parse_u64_decimal(root.get("long_integer").unwrap().as_str().unwrap()),
        Ok(u64::MAX)
    );
    assert_eq!(
        root.get("float")
            .unwrap()
            .as_number()
            .unwrap()
            .to_finite_f64()
            .unwrap()
            .to_bits(),
        0x8000_0000_0000_0000
    );
    assert_eq!(
        parse_rational(root.get("rational").unwrap().as_str().unwrap())
            .unwrap()
            .to_string(),
        "3/4"
    );
    assert_eq!(
        LogicalId::new(root.get("id").unwrap().as_str().unwrap().to_owned())
            .unwrap()
            .as_str(),
        "main_graph"
    );

    let raw = root.get("raw").unwrap();
    let z = raw.get("z").unwrap().as_number().unwrap();
    assert_eq!(z.as_str(), "1e400");
    assert!(matches!(
        z.to_finite_f64(),
        Err(crate::types::FloatError::Overflow)
    ));
    assert_eq!(raw.get("a").unwrap().as_str(), Some("A"));
    let items = raw.get("b").unwrap();
    assert_eq!(
        items.get_index(0).unwrap().as_number().unwrap().as_str(),
        "1.0"
    );
    assert_eq!(
        items.get_index(1).unwrap().as_number().unwrap().as_str(),
        "-0"
    );
    assert_eq!(items.get_index(2).unwrap().as_str(), Some("2/4"));
    assert_eq!(value, before);
}

#[test]
#[ignore = "H.2f performance measurement; run explicitly in a fresh process"]
fn h2f_measure_project_json_and_raw_conversion() {
    let source = include_str!("../../../../../examples/morning_sketch/project.json");
    measure_case("morning_sketch", source);

    for count in [1_000usize, 10_000, 100_000] {
        let source = synthetic_events(count);
        measure_case(&format!("event_like_{count}"), &source);
    }

    let long_ascii = format!("\"{}\"", "x".repeat(7 * 1024 * 1024));
    measure_case("string_ascii_7m", &long_ascii);
    let escaped = format!("\"{}\"", "\\u0041".repeat(1_000_000));
    measure_case("string_escaped_1m", &escaped);
    let mut deep = "0".to_owned();
    for _ in 0..128 {
        deep = format!("[{deep}]");
    }
    measure_case("depth_128", &deep);

    let wide_array = format!(
        "[{}]",
        (0..100_000).map(|_| "0").collect::<Vec<_>>().join(",")
    );
    measure_case("wide_array_100k", &wide_array);

    let wide_object = format!(
        "{{{}}}",
        (0..100_000)
            .map(|index| format!("\"k{index:06}\":0"))
            .collect::<Vec<_>>()
            .join(",")
    );
    measure_case("wide_object_100k", &wide_object);
}

#[test]
fn h2f_limits_and_transaction_outcomes_have_a_stable_cross_target_transcript() {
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

    let mut digest = 0xcbf2_9ce4_8422_2325_u64;
    let defaults = JsonLimits::default();
    feed(&mut digest, &[0x10]);
    for value in [
        defaults.max_input_bytes,
        defaults.max_depth,
        defaults.max_number_bytes,
        defaults.max_string_bytes,
        defaults.max_nodes,
    ] {
        u64_field(&mut digest, value);
    }

    let first = parse_json(r#"{"n":1}"#.as_bytes(), defaults).unwrap();
    let mut budget = RawLiteralBudget::new(RawLiteralLimits {
        max_total_nodes: 3,
        max_total_text_bytes: 4,
    });
    let raw = raw_literal_from_json_with_budget(&first, first.root(), &mut budget).unwrap();
    feed(&mut digest, &[0x11]);
    u64_field(&mut digest, raw.node_count());
    u64_field(&mut digest, budget.used().0);
    u64_field(&mut digest, budget.used().1);
    bytes_field(&mut digest, b"n");
    bytes_field(&mut digest, b"1");

    let too_wide = parse_json(b"[\"long\"]", defaults).unwrap();
    let too_wide_span = too_wide.node(too_wide.root()).unwrap().span;
    let error =
        raw_literal_from_json_with_budget(&too_wide, too_wide.root(), &mut budget).unwrap_err();
    assert_eq!(budget.used(), (2, 2));
    let diagnostic = error.diagnostic();
    assert_eq!(
        diagnostic.location.as_ref().unwrap().source_span,
        Some(too_wide_span)
    );
    feed(&mut digest, &[0x12]);
    bytes_field(&mut digest, diagnostic.code.id().as_bytes());
    feed(&mut digest, &[1]); // Structure Stage.
    feed(&mut digest, &[1]); // Failed.
    feed(&mut digest, &[1]); // Incomplete.
    assert_eq!(
        error,
        RawLiteralBuildError::ResourceLimitExceeded {
            kind: RawLiteralLimitKind::Nodes,
            maximum: 3,
            used: 3,
            requested: 1,
            observed: 4,
            span: Some(too_wide_span),
        }
    );
    if let RawLiteralBuildError::ResourceLimitExceeded {
        kind,
        maximum,
        used,
        requested,
        observed,
        span,
    } = error
    {
        feed(
            &mut digest,
            &[match kind {
                RawLiteralLimitKind::Nodes => 1,
                RawLiteralLimitKind::TextBytes => 2,
            }],
        );
        for value in [maximum, used, requested, observed] {
            u64_field(&mut digest, value);
        }
        match span {
            Some(span) => {
                feed(&mut digest, &[1]);
                u64_field(&mut digest, span.start());
                u64_field(&mut digest, span.end());
            }
            None => feed(&mut digest, &[0]),
        }
        feed(&mut digest, &[0]); // No JSON Pointer is built for RawLiteral.
    } else {
        unreachable!();
    }

    let final_value = parse_json(br#""x""#, defaults).unwrap();
    let final_raw =
        raw_literal_from_json_with_budget(&final_value, final_value.root(), &mut budget).unwrap();
    assert_eq!(final_raw.root().as_str(), Some("x"));
    assert_eq!(budget.used(), (3, 3));
    feed(&mut digest, &[0x13]);
    u64_field(&mut digest, budget.used().0);
    u64_field(&mut digest, budget.used().1);
    eprintln!("H2F_TRANSCRIPT={digest:016x}");
    assert_eq!(digest, 0x3e33_2434_5c6c_7a48);
}

#[test]
#[ignore = "H.2f parser-only RSS sample; run in a fresh process"]
fn h2f_measure_event_like_100k_parser_only_rss() {
    let source = synthetic_events(100_000);
    let started = Instant::now();
    let document = parse_json(source.as_bytes(), JsonLimits::default()).unwrap();
    assert!(document.node(document.root()).is_some());
    eprintln!(
        "H2F_RSS fixture=event_like_100k mode=parser_only input_bytes={} expected_nodes=600001 parse_us={}",
        source.len(),
        started.elapsed().as_micros(),
    );
    std::hint::black_box(document);
}

#[test]
#[ignore = "H.2f parser plus RawLiteral RSS sample; run in a fresh process"]
fn h2f_measure_event_like_100k_parser_and_raw_rss() {
    let source = synthetic_events(100_000);
    let started = Instant::now();
    let document = parse_json(source.as_bytes(), JsonLimits::default()).unwrap();
    let parse_elapsed = started.elapsed();
    let started = Instant::now();
    let mut budget = RawLiteralBudget::new(RawLiteralLimits::default());
    let literal =
        raw_literal_from_json_with_budget(&document, document.root(), &mut budget).unwrap();
    assert_eq!(literal.node_count(), 600_001);
    eprintln!(
        "H2F_RSS fixture=event_like_100k mode=parser_plus_raw input_bytes={} nodes={} owned_text_bytes={} parse_us={} raw_us={}",
        source.len(),
        budget.used().0,
        budget.used().1,
        parse_elapsed.as_micros(),
        started.elapsed().as_micros(),
    );
    std::hint::black_box((&source, &document, &literal));
}

fn synthetic_events(count: usize) -> String {
    let mut source = String::with_capacity(count.saturating_mul(68).saturating_add(2));
    source.push('[');
    for index in 0..count {
        if index != 0 {
            source.push(',');
        }
        source.push_str(&format!(
            "{{\"id\":\"note{index}\",\"start\":{index},\"duration\":\"1/4\",\"velocity\":1.0,\"active\":true}}"
        ));
    }
    source.push(']');
    source
}

fn measure_case(name: &str, source: &str) {
    let started = Instant::now();
    let document = parse_json(source.as_bytes(), JsonLimits::default()).unwrap();
    let parse_elapsed = started.elapsed();
    let started = Instant::now();
    let mut budget = RawLiteralBudget::new(RawLiteralLimits::default());
    let raw = raw_literal_from_json_with_budget(&document, document.root(), &mut budget).unwrap();
    let conversion_elapsed = started.elapsed();
    let nodes = raw.node_count();
    assert_eq!(nodes, budget.used().0);
    let max_depth = json_container_depth(source);
    eprintln!(
        "H2F_MEASURE fixture={name} input_bytes={} nodes={nodes} max_depth={max_depth} parse_us={} raw_us={} raw_nodes={} raw_text_bytes={}",
        source.len(),
        parse_elapsed.as_micros(),
        conversion_elapsed.as_micros(),
        budget.used().0,
        budget.used().1,
    );
}

fn json_container_depth(source: &str) -> usize {
    let (mut depth, mut maximum, mut quoted, mut escaped) = (0usize, 0usize, false, false);
    for byte in source.bytes() {
        if quoted {
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == b'"' {
                quoted = false;
            }
        } else {
            match byte {
                b'"' => quoted = true,
                b'[' | b'{' => {
                    depth += 1;
                    maximum = maximum.max(depth);
                }
                b']' | b'}' => depth -= 1,
                _ => {}
            }
        }
    }
    maximum
}

fn assert_arena_invariants(value: &RawLiteral) {
    assert!(!value.nodes.is_empty());
    let root = value.nodes.len() - 1;
    let mut parents = vec![0_usize; value.nodes.len()];
    let mut todo = vec![root];
    let mut visited = vec![false; value.nodes.len()];
    while let Some(id) = todo.pop() {
        assert!(id < value.nodes.len());
        assert!(!visited[id], "node visited twice or cycle");
        visited[id] = true;
        let mut check_child = |child: RawNodeId| {
            assert!(child.0 < id, "not post-order");
            parents[child.0] += 1;
            todo.push(child.0);
        };
        match &value.nodes[id] {
            RawNode::Array(children) => {
                for child in children.iter().rev() {
                    check_child(*child);
                }
            }
            RawNode::Object(members) => {
                assert!(members.windows(2).all(|p| p[0].key < p[1].key));
                for member in members.iter().rev() {
                    check_child(member.value);
                }
            }
            RawNode::Number(number) => assert_eq!(
                JsonNumberRef::new(number.as_str()).unwrap().as_str(),
                number.as_str()
            ),
            _ => {}
        }
    }
    assert!(visited.into_iter().all(|seen| seen));
    assert_eq!(parents[root], 0);
    assert!(parents[..root].iter().all(|parents| *parents == 1));

    // Recompute canonical DFS post-order and ensure every arena slot follows it.
    let mut stack = vec![(root, false)];
    let mut postorder = Vec::with_capacity(value.nodes.len());
    while let Some((id, expanded)) = stack.pop() {
        if expanded {
            postorder.push(id);
            continue;
        }
        stack.push((id, true));
        match &value.nodes[id] {
            RawNode::Array(children) => {
                for child in children.iter().rev() {
                    stack.push((child.0, false));
                }
            }
            RawNode::Object(members) => {
                for member in members.iter().rev() {
                    stack.push((member.value.0, false));
                }
            }
            _ => {}
        }
    }
    assert_eq!(postorder, (0..value.nodes.len()).collect::<Vec<_>>());
}

#[test]
fn arena_is_canonical_and_all_nodes_have_one_parent() {
    let values = [
        parse_owned(r#"{"z":[true,null],"a":{"y":-0,"x":1e400}}"#),
        parse_owned(r#"{"a":{"x":1e400,"y":-0},"z":[true,null]}"#),
        RawLiteral::array(vec![
            RawLiteral::null().unwrap(),
            RawLiteral::boolean(false).unwrap(),
        ])
        .unwrap(),
    ];
    for value in &values {
        assert_arena_invariants(value);
    }
    assert_eq!(values[0].nodes, values[1].nodes);
}

#[test]
fn raw_literal_refs_connect_to_existing_types_without_mutating_source() {
    let literal = parse_owned(
        r#"{"integer":123,"float":1.00E+00,"negative_zero":-0,"overflow":1e400,"rational":"2/4","u64":"18446744073709551615","id":"main_graph"}"#,
    );
    let root = literal.root();
    assert_eq!(
        root.get("integer").unwrap().as_number().unwrap().to_i32(),
        Ok(123)
    );
    assert_eq!(
        root.get("float")
            .unwrap()
            .as_number()
            .unwrap()
            .to_finite_f64()
            .unwrap()
            .get(),
        1.0
    );
    assert_eq!(
        root.get("negative_zero")
            .unwrap()
            .as_number()
            .unwrap()
            .to_finite_f64()
            .unwrap()
            .to_bits(),
        0x8000_0000_0000_0000
    );
    assert_eq!(
        root.get("overflow")
            .unwrap()
            .as_number()
            .unwrap()
            .to_finite_f64(),
        Err(crate::types::FloatError::Overflow)
    );
    assert_eq!(
        parse_rational(root.get("rational").unwrap().as_str().unwrap())
            .unwrap()
            .to_string(),
        "1/2"
    );
    assert_eq!(
        parse_u64_decimal(root.get("u64").unwrap().as_str().unwrap()),
        Ok(u64::MAX)
    );
    assert_eq!(
        LogicalId::new(root.get("id").unwrap().as_str().unwrap().to_owned())
            .unwrap()
            .as_str(),
        "main_graph"
    );
    assert_eq!(
        root.get("float").unwrap().as_number().unwrap().as_str(),
        "1.00E+00"
    );
    assert_eq!(
        root.get("negative_zero")
            .unwrap()
            .as_number()
            .unwrap()
            .as_str(),
        "-0"
    );
    assert_eq!(
        root.get("overflow").unwrap().as_number().unwrap().as_str(),
        "1e400"
    );
    assert_eq!(root.get("rational").unwrap().as_str(), Some("2/4"));
}

#[test]
fn deep_arena_operations_are_iterative_and_flat() {
    const DEPTH: usize = 3_000;
    let mut source = String::new();
    for index in 0..DEPTH {
        if index % 2 == 0 {
            source.push('[');
        } else {
            source.push_str("{\"k\":");
        }
    }
    source.push('0');
    for index in (0..DEPTH).rev() {
        source.push(if index % 2 == 0 { ']' } else { '}' });
    }
    let limits = JsonLimits {
        max_depth: DEPTH,
        max_nodes: DEPTH + 1,
        ..JsonLimits::default()
    };
    let document = parse_json(source.as_bytes(), limits).unwrap();
    let deep = raw_literal_from_json(&document, document.root()).unwrap();
    assert_eq!(deep.node_count(), DEPTH + 1);
    assert_arena_invariants(&deep);
    let mut leaf = deep.root();
    for index in 0..DEPTH {
        leaf = if index % 2 == 0 {
            leaf.get_index(0).unwrap()
        } else {
            leaf.get("k").unwrap()
        };
    }
    assert_eq!(leaf.as_number().unwrap().as_str(), "0");
    let clone = deep.clone();
    assert_eq!(deep, clone);
    let _ = hash(&deep);
    let debug = format!("{deep:?}");
    assert!(!debug.is_empty());
    drop(clone);
    drop(deep);
}

#[test]
fn capacity_math_reports_overflow_without_allocating_large_buffers() {
    assert_eq!(
        checked_node_total([usize::MAX]),
        Err(RawLiteralBuildError::SizeOverflow)
    );
    assert_eq!(
        checked_node_offset(usize::MAX, 1),
        Err(RawLiteralBuildError::SizeOverflow)
    );
    assert_eq!(checked_node_offset(4, 3), Ok(7));
}

#[test]
fn deterministic_object_permutations_normalize_to_one_arena() {
    const SEED: u64 = 0x7261_776c_6974_6572;
    let baseline = parse_owned(r#"{"a":1.0,"b":[1,2,3],"c":{"x":false,"y":null}}"#);
    let mut seed = SEED;
    for _ in 0..256 {
        let mut order = [0, 1, 2];
        for i in (1..order.len()).rev() {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            order.swap(i, (seed as usize) % (i + 1));
        }
        let keys = ["a", "b", "c"];
        let json = format!(
            "{{{}}}",
            order
                .iter()
                .map(|index| match keys[*index] {
                    "a" => "\"a\":1.0".to_owned(),
                    "b" => "\"b\":[1,2,3]".to_owned(),
                    _ => "\"c\":{\"y\":null,\"x\":false}".to_owned(),
                })
                .collect::<Vec<_>>()
                .join(",")
        );
        let value = parse_owned(&json);
        assert_eq!(value, baseline);
        assert_eq!(value.nodes, baseline.nodes);
    }
}

#[test]
fn native_wasi_raw_literal_transcript_is_stable() {
    fn feed(digest: &mut u64, bytes: &[u8]) {
        for byte in bytes {
            *digest ^= u64::from(*byte);
            *digest = digest.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    fn bytes(digest: &mut u64, value: &[u8]) {
        feed(digest, &u64::try_from(value.len()).unwrap().to_le_bytes());
        feed(digest, value);
    }
    fn node(digest: &mut u64, node: &RawNode) {
        match node {
            RawNode::Null => feed(digest, &[0]),
            RawNode::Bool(value) => feed(digest, &[1, u8::from(*value)]),
            RawNode::Number(value) => {
                feed(digest, &[2]);
                bytes(digest, value.as_str().as_bytes());
            }
            RawNode::String(value) => {
                feed(digest, &[3]);
                bytes(digest, value.as_bytes());
            }
            RawNode::Array(children) => {
                feed(digest, &[4]);
                feed(
                    digest,
                    &u64::try_from(children.len()).unwrap().to_le_bytes(),
                );
                for child in children {
                    feed(digest, &u64::try_from(child.0).unwrap().to_le_bytes());
                }
            }
            RawNode::Object(members) => {
                feed(digest, &[5]);
                feed(digest, &u64::try_from(members.len()).unwrap().to_le_bytes());
                for member in members {
                    bytes(digest, member.key.as_bytes());
                    feed(
                        digest,
                        &u64::try_from(member.value.0).unwrap().to_le_bytes(),
                    );
                }
            }
        }
    }
    let cases = [
        r#"{"z":1.00E+00,"a":"\u0041","b":[3,2,1]}"#,
        r#"{"b":[3,2,1],"a":"A","z":1.00E+00}"#,
        r#"[null,true,false,-0,1e400,"text",{}]"#,
        r#"{"item10":1,"item2":2,"あ":3,"é":4,"A":5}"#,
    ];
    let mut digest = 0xcbf2_9ce4_8422_2325_u64;
    feed(
        &mut digest,
        &u64::try_from(cases.len()).unwrap().to_le_bytes(),
    );
    for input in cases {
        bytes(&mut digest, input.as_bytes());
        let value = parse_owned(input);
        feed(&mut digest, &[0]); // Successfully parsed and normalized.
        feed(
            &mut digest,
            &u64::try_from(value.nodes.len()).unwrap().to_le_bytes(),
        );
        for node_value in &value.nodes {
            node(&mut digest, node_value);
        }
    }
    bytes(&mut digest, b"api:duplicate-key");
    match RawLiteral::object(vec![
        ("x".into(), RawLiteral::null().unwrap()),
        ("x".into(), RawLiteral::boolean(false).unwrap()),
    ]) {
        Err(RawLiteralBuildError::DuplicateKey { key }) => {
            feed(&mut digest, &[0xff, 1]);
            bytes(&mut digest, key.as_bytes());
        }
        _ => panic!("expected duplicate-key build error"),
    }
    assert_eq!(digest, 0x1b09_fb21_b227_57a3);
}
