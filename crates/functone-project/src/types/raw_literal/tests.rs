use super::*;
use crate::json::limits::JsonLimits;
use crate::json::parser::parse_json;
use crate::types::{LogicalId, parse_rational, parse_u64_decimal};
use std::collections::HashSet;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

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
