use functone_project::FiniteF64;
use functone_project::model::{
    InputPortId, LiteralValue, NodeId, NodeOutputRef, NoteField, OutputPortId, ParameterId,
    PrimitiveInputBinding, SignalBinding, StaticBinding, TypedLiteral,
};
use std::collections::BTreeMap;

fn node_output(node: &str, port: &str) -> SignalBinding {
    SignalBinding::NodeOutput(NodeOutputRef {
        node: node.parse::<NodeId>().unwrap(),
        port: port.parse::<OutputPortId>().unwrap(),
    })
}

fn graph_input(port: &str) -> SignalBinding {
    SignalBinding::GraphInput(port.parse::<InputPortId>().unwrap())
}

fn constant(value: FiniteF64) -> SignalBinding {
    SignalBinding::Constant(StaticBinding::Literal(LiteralValue::Typed(
        TypedLiteral::F64(value),
    )))
}

#[test]
fn primitive_input_binding_preserves_variant_order_duplicates_and_equality() {
    let a = node_output("unresolved_a", "out_a");
    let b = node_output("unresolved_b", "out_b");

    let single = PrimitiveInputBinding::Single(a.clone());
    assert!(matches!(
        &single,
        PrimitiveInputBinding::Single(binding) if binding == &a
    ));
    assert_eq!(single, PrimitiveInputBinding::Single(a.clone()));
    assert_ne!(single, PrimitiveInputBinding::Multiple(vec![a.clone()]));

    let empty = PrimitiveInputBinding::Multiple(Vec::new());
    assert!(matches!(&empty, PrimitiveInputBinding::Multiple(values) if values.is_empty()));
    assert_eq!(empty, PrimitiveInputBinding::Multiple(Vec::new()));
    assert_ne!(empty, PrimitiveInputBinding::Multiple(vec![a.clone()]));

    let ordered = PrimitiveInputBinding::Multiple(vec![a.clone(), b.clone(), a.clone()]);
    assert!(matches!(
        &ordered,
        PrimitiveInputBinding::Multiple(values)
            if values == &[a.clone(), b.clone(), a.clone()]
    ));
    assert_ne!(
        ordered,
        PrimitiveInputBinding::Multiple(vec![b.clone(), a.clone(), a.clone()])
    );
    assert_ne!(
        PrimitiveInputBinding::Multiple(vec![a.clone(), b.clone(), a.clone()]),
        PrimitiveInputBinding::Multiple(vec![a.clone(), a.clone(), b.clone()])
    );
    assert_ne!(
        PrimitiveInputBinding::Multiple(vec![a.clone(), a.clone()]),
        PrimitiveInputBinding::Multiple(vec![a.clone()])
    );
    assert_eq!(
        PrimitiveInputBinding::Multiple(vec![a.clone(), b.clone()]),
        PrimitiveInputBinding::Multiple(vec![a.clone(), b.clone()])
    );
}

#[test]
fn primitive_input_binding_inherits_signal_binding_equality_and_retains_invalid_contexts() {
    let unresolved = node_output("missing_node", "missing_output");
    assert!(matches!(
        &unresolved,
        SignalBinding::NodeOutput(NodeOutputRef { node, port })
            if node.as_str() == "missing_node" && port.as_str() == "missing_output"
    ));
    let unresolved_input = graph_input("missing_input");
    assert!(matches!(
        &unresolved_input,
        SignalBinding::GraphInput(port) if port.as_str() == "missing_input"
    ));

    let note_gate = SignalBinding::NoteGate;
    let note_field_constant =
        SignalBinding::Constant(StaticBinding::NoteField(NoteField::Amplitude));
    for binding in [note_gate.clone(), note_field_constant.clone()] {
        let single = PrimitiveInputBinding::Single(binding.clone());
        assert!(matches!(&single, PrimitiveInputBinding::Single(value) if value == &binding));
        let multiple = PrimitiveInputBinding::Multiple(vec![binding.clone()]);
        assert!(
            matches!(&multiple, PrimitiveInputBinding::Multiple(values) if values == &[binding])
        );
    }
    assert_ne!(
        PrimitiveInputBinding::Single(note_gate.clone()),
        PrimitiveInputBinding::Single(note_field_constant.clone())
    );

    let parameter_constant = SignalBinding::Constant(StaticBinding::Parameter(
        "parameter_a".parse::<ParameterId>().unwrap(),
    ));
    let another_parameter_constant = SignalBinding::Constant(StaticBinding::Parameter(
        "parameter_b".parse::<ParameterId>().unwrap(),
    ));
    assert_ne!(
        PrimitiveInputBinding::Single(parameter_constant.clone()),
        PrimitiveInputBinding::Single(another_parameter_constant)
    );

    assert_ne!(
        PrimitiveInputBinding::Single(constant(FiniteF64::new(0.0).unwrap())),
        PrimitiveInputBinding::Single(constant(FiniteF64::new(-0.0).unwrap()))
    );
    assert_ne!(
        PrimitiveInputBinding::Single(constant(FiniteF64::new(0.5).unwrap())),
        PrimitiveInputBinding::Single(constant(FiniteF64::new(0.75).unwrap()))
    );

    let multiple =
        PrimitiveInputBinding::Multiple(vec![unresolved.clone(), unresolved_input.clone()]);
    assert!(matches!(
        &multiple,
        PrimitiveInputBinding::Multiple(values)
            if values == &[unresolved, unresolved_input]
    ));
}

#[test]
fn primitive_input_binding_clone_edits_are_independent() {
    let original_single = PrimitiveInputBinding::Single(node_output("source", "audio"));
    let mut edited_single = original_single.clone();
    if let PrimitiveInputBinding::Single(binding) = &mut edited_single {
        *binding = graph_input("replacement");
    }
    assert_eq!(
        edited_single,
        PrimitiveInputBinding::Single(graph_input("replacement"))
    );
    assert_eq!(
        original_single,
        PrimitiveInputBinding::Single(node_output("source", "audio"))
    );

    let original_multiple = PrimitiveInputBinding::Multiple(vec![
        node_output("a", "out"),
        node_output("b", "out"),
        node_output("a", "out"),
    ]);
    let mut edited_multiple = original_multiple.clone();

    if let PrimitiveInputBinding::Multiple(values) = &mut edited_multiple {
        values.swap(0, 1);
    }
    assert!(matches!(
        &edited_multiple,
        PrimitiveInputBinding::Multiple(values)
            if values == &[node_output("b", "out"), node_output("a", "out"), node_output("a", "out")]
    ));
    assert!(matches!(
        &original_multiple,
        PrimitiveInputBinding::Multiple(values)
            if values == &[node_output("a", "out"), node_output("b", "out"), node_output("a", "out")]
    ));

    if let PrimitiveInputBinding::Multiple(values) = &mut edited_multiple {
        values[1] = graph_input("new_input");
    }
    assert!(matches!(
        &edited_multiple,
        PrimitiveInputBinding::Multiple(values)
            if values == &[node_output("b", "out"), graph_input("new_input"), node_output("a", "out")]
    ));
    assert!(matches!(
        &original_multiple,
        PrimitiveInputBinding::Multiple(values)
            if values == &[node_output("a", "out"), node_output("b", "out"), node_output("a", "out")]
    ));

    if let PrimitiveInputBinding::Multiple(values) = &mut edited_multiple {
        values.push(graph_input("added_input"));
    }
    assert!(matches!(
        &edited_multiple,
        PrimitiveInputBinding::Multiple(values) if values.len() == 4 && values[3] == graph_input("added_input")
    ));
    assert!(matches!(
        &original_multiple,
        PrimitiveInputBinding::Multiple(values) if values.len() == 3
    ));

    if let PrimitiveInputBinding::Multiple(values) = &mut edited_multiple {
        let removed = values.remove(1);
        assert_eq!(removed, graph_input("new_input"));
    }
    assert!(matches!(
        &edited_multiple,
        PrimitiveInputBinding::Multiple(values)
            if values == &[node_output("b", "out"), node_output("a", "out"), graph_input("added_input")]
    ));
    assert!(matches!(
        &original_multiple,
        PrimitiveInputBinding::Multiple(values)
            if values == &[node_output("a", "out"), node_output("b", "out"), node_output("a", "out")]
    ));
}

#[test]
fn primitive_input_binding_maps_distinguish_missing_and_empty_and_own_values() {
    let first_id: InputPortId = "first".parse().unwrap();
    let second_id: InputPortId = "second".parse().unwrap();
    let mut inputs = BTreeMap::new();

    assert!(!inputs.contains_key(&first_id));
    inputs.insert(
        first_id.clone(),
        PrimitiveInputBinding::Multiple(Vec::new()),
    );
    assert!(inputs.contains_key(&first_id));
    assert_eq!(
        inputs.get(&first_id),
        Some(&PrimitiveInputBinding::Multiple(Vec::new()))
    );

    let shared = PrimitiveInputBinding::Multiple(vec![node_output("source", "audio")]);
    inputs.insert(first_id.clone(), shared.clone());
    inputs.insert(second_id.clone(), shared.clone());
    if let Some(PrimitiveInputBinding::Multiple(values)) = inputs.get_mut(&first_id) {
        values[0] = graph_input("replacement");
    }
    assert_eq!(
        inputs.get(&first_id),
        Some(&PrimitiveInputBinding::Multiple(vec![graph_input(
            "replacement"
        )]))
    );
    assert_eq!(inputs.get(&second_id), Some(&shared));

    let separately_owned_reference = node_output("deleted_node", "deleted_output");
    inputs.insert(
        first_id.clone(),
        PrimitiveInputBinding::Single(separately_owned_reference.clone()),
    );
    inputs.remove(&first_id);
    assert!(!inputs.contains_key(&first_id));
    assert_eq!(
        separately_owned_reference,
        node_output("deleted_node", "deleted_output")
    );

    inputs.insert(
        first_id.clone(),
        PrimitiveInputBinding::Single(node_output("old_node", "out")),
    );
    let retained_reference = node_output("old_node", "out");
    inputs.insert(
        first_id.clone(),
        PrimitiveInputBinding::Single(node_output("new_node", "out")),
    );
    assert_eq!(retained_reference, node_output("old_node", "out"));
    assert_eq!(
        inputs.get(&first_id),
        Some(&PrimitiveInputBinding::Single(node_output(
            "new_node", "out"
        )))
    );
}
