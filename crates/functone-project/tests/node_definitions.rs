use functone_project::FiniteF64;
use functone_project::model::{
    GraphId, GraphInstanceDefinition, InputPortId, LiteralValue, NodeId, NodeOutputRef, NoteField,
    OperationId, OutputPortId, ParameterId, PrimitiveInputBinding, PrimitiveNodeDefinition,
    SignalBinding, StaticBinding, TypedLiteral,
};
use std::collections::BTreeMap;

fn f64_literal(value: f64) -> StaticBinding {
    StaticBinding::Literal(LiteralValue::Typed(TypedLiteral::F64(
        FiniteF64::new(value).unwrap(),
    )))
}

fn i32_literal(value: i32) -> StaticBinding {
    StaticBinding::Literal(LiteralValue::Typed(TypedLiteral::I32(value)))
}

fn node_output(node: &str, port: &str) -> SignalBinding {
    SignalBinding::NodeOutput(NodeOutputRef {
        node: node.parse::<NodeId>().unwrap(),
        port: port.parse::<OutputPortId>().unwrap(),
    })
}

fn primitive_base() -> PrimitiveNodeDefinition {
    let mut parameters = BTreeMap::new();
    parameters.insert("amount".parse().unwrap(), i32_literal(7));
    parameters.insert(
        "source_parameter".parse().unwrap(),
        StaticBinding::Parameter("parent_parameter".parse::<ParameterId>().unwrap()),
    );

    let mut inputs = BTreeMap::new();
    inputs.insert(
        "audio_group".parse().unwrap(),
        PrimitiveInputBinding::Multiple(vec![
            node_output("unresolved_source", "audio"),
            SignalBinding::GraphInput("unresolved_graph_input".parse().unwrap()),
            node_output("unresolved_source", "audio"),
        ]),
    );
    inputs.insert(
        "single".parse().unwrap(),
        PrimitiveInputBinding::Single(SignalBinding::Constant(f64_literal(0.25))),
    );

    PrimitiveNodeDefinition {
        operation: "gain".parse().unwrap(),
        name: Some("authored node".to_owned()),
        description: Some("authored description".to_owned()),
        parameters,
        inputs,
    }
}

fn graph_instance_base() -> GraphInstanceDefinition {
    let mut arguments = BTreeMap::new();
    arguments.insert(
        "child_gain".parse().unwrap(),
        StaticBinding::Parameter("parent_gain".parse::<ParameterId>().unwrap()),
    );
    arguments.insert("child_mode".parse().unwrap(), i32_literal(2));

    let mut inputs = BTreeMap::new();
    inputs.insert(
        "child_audio".parse().unwrap(),
        SignalBinding::GraphInput("parent_audio".parse().unwrap()),
    );
    inputs.insert(
        "child_control".parse().unwrap(),
        node_output("parent_node", "control_out"),
    );

    GraphInstanceDefinition {
        graph: "child_graph".parse().unwrap(),
        name: Some("instance".to_owned()),
        description: Some("instance description".to_owned()),
        arguments,
        inputs,
    }
}

#[test]
fn primitive_node_construction_and_all_fields_are_retained_and_compared() {
    let operation: OperationId = "not_registered_candidate".parse().unwrap();
    let empty = PrimitiveNodeDefinition::new(operation.clone());
    assert_eq!(empty.operation, operation);
    assert_eq!(empty.name, None);
    assert_eq!(empty.description, None);
    assert!(empty.parameters.is_empty());
    assert!(empty.inputs.is_empty());
    let empty_group = PrimitiveNodeDefinition {
        inputs: BTreeMap::from([(
            "group".parse().unwrap(),
            PrimitiveInputBinding::Multiple(Vec::new()),
        )]),
        ..PrimitiveNodeDefinition::new("not_registered_candidate".parse().unwrap())
    };
    assert!(!empty_group.inputs.contains_key("missing"));
    assert_eq!(
        empty_group.inputs.get("group"),
        Some(&PrimitiveInputBinding::Multiple(Vec::new()))
    );

    let base = primitive_base();
    assert_eq!(base.operation.as_str(), "gain");
    assert_eq!(base.name.as_deref(), Some("authored node"));
    assert_eq!(base.description.as_deref(), Some("authored description"));
    assert_eq!(base.parameters.len(), 2);
    assert_eq!(base.parameters.get("amount"), Some(&i32_literal(7)));
    assert_eq!(
        base.parameters.get("source_parameter"),
        Some(&StaticBinding::Parameter(
            "parent_parameter".parse().unwrap()
        ))
    );
    assert_ne!(
        "source_parameter".parse::<ParameterId>().unwrap(),
        "parent_parameter".parse::<ParameterId>().unwrap()
    );
    assert_ne!(
        "audio_group".parse::<InputPortId>().unwrap(),
        "unresolved_graph_input".parse::<InputPortId>().unwrap()
    );
    assert_eq!(base.inputs.len(), 2);
    assert!(matches!(
        base.inputs.get("audio_group"),
        Some(PrimitiveInputBinding::Multiple(values))
            if values == &[
                node_output("unresolved_source", "audio"),
                SignalBinding::GraphInput("unresolved_graph_input".parse().unwrap()),
                node_output("unresolved_source", "audio"),
            ]
    ));
    assert!(matches!(
        base.inputs.get("single"),
        Some(PrimitiveInputBinding::Single(SignalBinding::Constant(_)))
    ));

    let changed_operation = PrimitiveNodeDefinition {
        operation: "sine".parse().unwrap(),
        ..base.clone()
    };
    let changed_name = PrimitiveNodeDefinition {
        name: Some("other".to_owned()),
        ..base.clone()
    };
    let changed_description = PrimitiveNodeDefinition {
        description: Some("other".to_owned()),
        ..base.clone()
    };
    let mut changed_parameters = base.clone();
    changed_parameters
        .parameters
        .insert("amount".parse().unwrap(), i32_literal(8));
    let mut changed_inputs = base.clone();
    changed_inputs.inputs.insert(
        "audio_group".parse().unwrap(),
        PrimitiveInputBinding::Multiple(vec![node_output("different", "audio")]),
    );

    assert_ne!(base, changed_operation);
    assert_ne!(base, changed_name);
    assert_ne!(base, changed_description);
    assert_ne!(base, changed_parameters);
    assert_ne!(base, changed_inputs);
}

#[test]
fn primitive_node_clone_edits_are_independent_and_operation_changes_do_not_rewrite_maps() {
    let original = primitive_base();
    let mut edited = original.clone();

    edited.operation = "sine".parse().unwrap();
    edited.name.as_mut().unwrap().push_str(" edited");
    edited.description = Some("new description".to_owned());
    edited
        .parameters
        .insert("amount".parse().unwrap(), i32_literal(9));
    edited.parameters.remove("source_parameter");
    edited
        .parameters
        .insert("added_parameter".parse().unwrap(), f64_literal(0.5));

    let group_id: InputPortId = "audio_group".parse().unwrap();
    if let Some(PrimitiveInputBinding::Multiple(values)) = edited.inputs.get_mut(&group_id) {
        values.swap(0, 1);
        values[1] = node_output("replacement_source", "out");
    }
    edited.inputs.remove("single");
    edited.inputs.insert(
        "added_input".parse().unwrap(),
        PrimitiveInputBinding::Single(SignalBinding::NoteGate),
    );

    assert_eq!(edited.operation.as_str(), "sine");
    assert_eq!(edited.name.as_deref(), Some("authored node edited"));
    assert_eq!(edited.description.as_deref(), Some("new description"));
    assert_eq!(edited.parameters.len(), 2);
    assert_eq!(edited.parameters.get("amount"), Some(&i32_literal(9)));
    assert_eq!(
        edited.parameters.get("added_parameter"),
        Some(&f64_literal(0.5))
    );
    assert!(!edited.parameters.contains_key("source_parameter"));
    assert!(matches!(
        edited.inputs.get(&group_id),
        Some(PrimitiveInputBinding::Multiple(values))
            if values == &[
                SignalBinding::GraphInput("unresolved_graph_input".parse().unwrap()),
                node_output("replacement_source", "out"),
                node_output("unresolved_source", "audio"),
            ]
    ));
    assert!(!edited.inputs.contains_key("single"));
    assert_eq!(
        edited.inputs.get("added_input"),
        Some(&PrimitiveInputBinding::Single(SignalBinding::NoteGate))
    );

    assert_eq!(original.operation.as_str(), "gain");
    assert_eq!(original.name.as_deref(), Some("authored node"));
    assert_eq!(
        original.description.as_deref(),
        Some("authored description")
    );
    assert_eq!(original.parameters.get("amount"), Some(&i32_literal(7)));
    assert_eq!(
        original.parameters.get("source_parameter"),
        Some(&StaticBinding::Parameter(
            "parent_parameter".parse().unwrap()
        ))
    );
    assert_eq!(original.parameters.len(), 2);
    assert!(matches!(
        original.inputs.get(&group_id),
        Some(PrimitiveInputBinding::Multiple(values))
            if values == &[
                node_output("unresolved_source", "audio"),
                SignalBinding::GraphInput("unresolved_graph_input".parse().unwrap()),
                node_output("unresolved_source", "audio"),
            ]
    ));
    assert_eq!(
        original.inputs.get("single"),
        Some(&PrimitiveInputBinding::Single(SignalBinding::Constant(
            f64_literal(0.25)
        )))
    );
    assert_eq!(original.inputs.len(), 2);
    assert_ne!(edited, original);
}

#[test]
fn graph_instance_construction_scopes_bindings_and_equality_are_preserved() {
    let unresolved_graph: GraphId = "missing_graph".parse().unwrap();
    let empty = GraphInstanceDefinition::new(unresolved_graph.clone());
    assert_eq!(empty.graph, unresolved_graph);
    assert_eq!(empty.name, None);
    assert_eq!(empty.description, None);
    assert!(empty.arguments.is_empty());
    assert!(empty.inputs.is_empty());

    let base = graph_instance_base();
    assert_eq!(base.graph.as_str(), "child_graph");
    assert_eq!(
        base.arguments.get("child_gain"),
        Some(&StaticBinding::Parameter("parent_gain".parse().unwrap()))
    );
    assert_eq!(base.arguments.get("child_mode"), Some(&i32_literal(2)));
    assert_eq!(
        base.inputs.get("child_audio"),
        Some(&SignalBinding::GraphInput("parent_audio".parse().unwrap()))
    );
    assert_eq!(
        base.inputs.get("child_control"),
        Some(&node_output("parent_node", "control_out"))
    );

    let typed_inputs: BTreeMap<InputPortId, SignalBinding> = base.inputs.clone();
    assert_eq!(typed_inputs, base.inputs);

    let parameter_destination: ParameterId = "child_gain".parse().unwrap();
    let parent_parameter: ParameterId = "parent_gain".parse().unwrap();
    assert_ne!(parameter_destination, parent_parameter);
    let input_destination: InputPortId = "child_audio".parse().unwrap();
    let parent_input: InputPortId = "parent_audio".parse().unwrap();
    assert_ne!(input_destination, parent_input);
    assert_eq!(base.graph.as_str(), "child_graph");
    assert_eq!(
        base.inputs.get("child_control"),
        Some(&node_output("parent_node", "control_out"))
    );

    let changed_graph = GraphInstanceDefinition {
        graph: "another_graph".parse().unwrap(),
        ..base.clone()
    };
    let changed_name = GraphInstanceDefinition {
        name: Some("other".to_owned()),
        ..base.clone()
    };
    let changed_description = GraphInstanceDefinition {
        description: Some("other".to_owned()),
        ..base.clone()
    };
    let mut changed_arguments = base.clone();
    changed_arguments
        .arguments
        .insert("child_mode".parse().unwrap(), i32_literal(3));
    let mut changed_inputs = base.clone();
    changed_inputs.inputs.insert(
        "child_audio".parse().unwrap(),
        SignalBinding::GraphInput("different_parent_input".parse().unwrap()),
    );

    assert_ne!(base, changed_graph);
    assert_ne!(base, changed_name);
    assert_ne!(base, changed_description);
    assert_ne!(base, changed_arguments);
    assert_ne!(base, changed_inputs);
}

#[test]
fn graph_instance_clone_edits_are_independent_and_keep_parent_child_ids_separate() {
    let original = graph_instance_base();
    let mut edited = original.clone();

    edited.graph = "alternate_child".parse().unwrap();
    edited.name.as_mut().unwrap().push_str(" edited");
    edited.description = Some("changed description".to_owned());
    edited
        .arguments
        .insert("child_gain".parse().unwrap(), f64_literal(0.75));
    edited.arguments.remove("child_mode");
    edited
        .arguments
        .insert("new_child_parameter".parse().unwrap(), i32_literal(4));
    edited.inputs.insert(
        "child_audio".parse().unwrap(),
        SignalBinding::Constant(f64_literal(0.2)),
    );
    edited.inputs.remove("child_control");
    edited.inputs.insert(
        "new_child_input".parse().unwrap(),
        SignalBinding::GraphInput("parent_sidechain".parse().unwrap()),
    );

    assert_eq!(edited.graph.as_str(), "alternate_child");
    assert_eq!(edited.name.as_deref(), Some("instance edited"));
    assert_eq!(edited.description.as_deref(), Some("changed description"));
    assert_eq!(edited.arguments.len(), 2);
    assert_eq!(edited.arguments.get("child_gain"), Some(&f64_literal(0.75)));
    assert_eq!(
        edited.arguments.get("new_child_parameter"),
        Some(&i32_literal(4))
    );
    assert!(!edited.arguments.contains_key("child_mode"));
    assert_eq!(
        edited.inputs.get("child_audio"),
        Some(&SignalBinding::Constant(f64_literal(0.2)))
    );
    assert_eq!(
        edited.inputs.get("new_child_input"),
        Some(&SignalBinding::GraphInput(
            "parent_sidechain".parse().unwrap()
        ))
    );
    assert!(!edited.inputs.contains_key("child_control"));

    assert_eq!(original.graph.as_str(), "child_graph");
    assert_eq!(original.name.as_deref(), Some("instance"));
    assert_eq!(
        original.description.as_deref(),
        Some("instance description")
    );
    assert_eq!(
        original.arguments.get("child_gain"),
        Some(&StaticBinding::Parameter("parent_gain".parse().unwrap()))
    );
    assert_eq!(original.arguments.get("child_mode"), Some(&i32_literal(2)));
    assert_eq!(original.arguments.len(), 2);
    assert_eq!(
        original.inputs.get("child_audio"),
        Some(&SignalBinding::GraphInput("parent_audio".parse().unwrap()))
    );
    assert_eq!(
        original.inputs.get("child_control"),
        Some(&node_output("parent_node", "control_out"))
    );
    assert_eq!(original.inputs.len(), 2);
    assert_ne!(edited, original);
}

#[test]
fn primitive_and_graph_instance_retain_contextually_forbidden_bindings() {
    let mut primitive = PrimitiveNodeDefinition::new("gain".parse().unwrap());
    primitive.parameters.insert(
        "direct_note_field".parse().unwrap(),
        StaticBinding::NoteField(NoteField::Amplitude),
    );
    primitive.inputs.insert(
        "note_gate".parse().unwrap(),
        PrimitiveInputBinding::Single(SignalBinding::NoteGate),
    );
    primitive.inputs.insert(
        "constant_note_field".parse().unwrap(),
        PrimitiveInputBinding::Multiple(vec![SignalBinding::Constant(StaticBinding::NoteField(
            NoteField::FrequencyHz,
        ))]),
    );
    assert_eq!(
        primitive.parameters.get("direct_note_field"),
        Some(&StaticBinding::NoteField(NoteField::Amplitude))
    );
    assert_eq!(
        primitive.inputs.get("note_gate"),
        Some(&PrimitiveInputBinding::Single(SignalBinding::NoteGate))
    );
    assert_eq!(
        primitive.inputs.get("constant_note_field"),
        Some(&PrimitiveInputBinding::Multiple(vec![
            SignalBinding::Constant(StaticBinding::NoteField(NoteField::FrequencyHz),)
        ]))
    );

    let mut instance = graph_instance_base();
    instance.arguments.insert(
        "forbidden_note_field".parse().unwrap(),
        StaticBinding::NoteField(NoteField::Amplitude),
    );
    instance.inputs.insert(
        "forbidden_note_gate".parse().unwrap(),
        SignalBinding::NoteGate,
    );
    instance.inputs.insert(
        "forbidden_constant_note_field".parse().unwrap(),
        SignalBinding::Constant(StaticBinding::NoteField(NoteField::Amplitude)),
    );
    assert_eq!(
        instance.arguments.get("forbidden_note_field"),
        Some(&StaticBinding::NoteField(NoteField::Amplitude))
    );
    assert_eq!(
        instance.inputs.get("forbidden_note_gate"),
        Some(&SignalBinding::NoteGate)
    );
    assert_eq!(
        instance.inputs.get("forbidden_constant_note_field"),
        Some(&SignalBinding::Constant(StaticBinding::NoteField(
            NoteField::Amplitude,
        )))
    );
}

#[test]
fn node_maps_use_external_ids_and_model_equality_preserves_map_and_input_order_rules() {
    let mut parameters_a = BTreeMap::new();
    parameters_a.insert("a".parse().unwrap(), i32_literal(1));
    parameters_a.insert("b".parse().unwrap(), i32_literal(2));
    let mut parameters_b = BTreeMap::new();
    parameters_b.insert("b".parse().unwrap(), i32_literal(2));
    parameters_b.insert("a".parse().unwrap(), i32_literal(1));

    let mut inputs_a = BTreeMap::new();
    inputs_a.insert(
        "group".parse().unwrap(),
        PrimitiveInputBinding::Multiple(vec![node_output("x", "out"), node_output("y", "out")]),
    );
    let mut inputs_b = BTreeMap::new();
    inputs_b.insert(
        "group".parse().unwrap(),
        PrimitiveInputBinding::Multiple(vec![node_output("x", "out"), node_output("y", "out")]),
    );
    let primitive_a = PrimitiveNodeDefinition {
        operation: "mix_matrix".parse().unwrap(),
        parameters: parameters_a,
        inputs: inputs_a,
        ..PrimitiveNodeDefinition::new("mix_matrix".parse().unwrap())
    };
    let primitive_b = PrimitiveNodeDefinition {
        operation: "mix_matrix".parse().unwrap(),
        parameters: parameters_b,
        inputs: inputs_b,
        ..PrimitiveNodeDefinition::new("mix_matrix".parse().unwrap())
    };
    assert_eq!(primitive_a, primitive_b);

    let primitive_order_changed = PrimitiveNodeDefinition {
        inputs: BTreeMap::from([(
            "group".parse().unwrap(),
            PrimitiveInputBinding::Multiple(vec![node_output("y", "out"), node_output("x", "out")]),
        )]),
        ..primitive_a.clone()
    };
    assert_ne!(primitive_a, primitive_order_changed);

    let mut arguments_forward = BTreeMap::new();
    arguments_forward.insert("x".parse().unwrap(), i32_literal(1));
    arguments_forward.insert("y".parse().unwrap(), i32_literal(2));
    let mut arguments_reverse = BTreeMap::new();
    arguments_reverse.insert("y".parse().unwrap(), i32_literal(2));
    arguments_reverse.insert("x".parse().unwrap(), i32_literal(1));
    let mut graph_inputs_forward = BTreeMap::new();
    graph_inputs_forward.insert("x".parse().unwrap(), graph_input_for_test("left"));
    graph_inputs_forward.insert("y".parse().unwrap(), graph_input_for_test("right"));
    let mut graph_inputs_reverse = BTreeMap::new();
    graph_inputs_reverse.insert("y".parse().unwrap(), graph_input_for_test("right"));
    graph_inputs_reverse.insert("x".parse().unwrap(), graph_input_for_test("left"));
    let instance_forward = GraphInstanceDefinition {
        arguments: arguments_forward,
        inputs: graph_inputs_forward,
        ..GraphInstanceDefinition::new("child".parse().unwrap())
    };
    let instance_reverse = GraphInstanceDefinition {
        arguments: arguments_reverse,
        inputs: graph_inputs_reverse,
        ..GraphInstanceDefinition::new("child".parse().unwrap())
    };
    assert_eq!(instance_forward, instance_reverse);

    let first_id: NodeId = "first".parse().unwrap();
    let second_id: NodeId = "second".parse().unwrap();
    let mut primitive_nodes_a = BTreeMap::new();
    primitive_nodes_a.insert(first_id.clone(), primitive_a.clone());
    primitive_nodes_a.insert(second_id.clone(), primitive_a.clone());
    let mut primitive_nodes_b = BTreeMap::new();
    primitive_nodes_b.insert(second_id.clone(), primitive_a.clone());
    primitive_nodes_b.insert(first_id.clone(), primitive_a.clone());
    assert_eq!(primitive_nodes_a, primitive_nodes_b);
    assert_eq!(primitive_nodes_a.len(), 2);
    primitive_nodes_a.get_mut(&first_id).unwrap().name = Some("edited".to_owned());
    assert_eq!(
        primitive_nodes_a.get(&first_id).unwrap().name.as_deref(),
        Some("edited")
    );
    assert_eq!(primitive_nodes_a.get(&second_id), Some(&primitive_a));

    let mut instances_a = BTreeMap::new();
    instances_a.insert(first_id.clone(), instance_forward.clone());
    instances_a.insert(second_id.clone(), instance_forward.clone());
    let mut instances_b = BTreeMap::new();
    instances_b.insert(second_id.clone(), instance_forward.clone());
    instances_b.insert(first_id.clone(), instance_forward.clone());
    assert_eq!(instances_a, instances_b);
    assert_eq!(instances_a.len(), 2);

    let producer_id: NodeId = "producer".parse().unwrap();
    let consumer_id: NodeId = "consumer".parse().unwrap();
    let producer = PrimitiveNodeDefinition::new("sine".parse().unwrap());
    let reference = node_output("producer", "audio");
    let consumer = PrimitiveNodeDefinition {
        inputs: BTreeMap::from([(
            "audio".parse().unwrap(),
            PrimitiveInputBinding::Single(reference.clone()),
        )]),
        ..PrimitiveNodeDefinition::new("gain".parse().unwrap())
    };
    let mut nodes = BTreeMap::new();
    nodes.insert(producer_id.clone(), producer.clone());
    nodes.insert(consumer_id.clone(), consumer);
    assert_eq!(nodes.remove(&producer_id), Some(producer));
    assert!(!nodes.contains_key(&producer_id));
    assert_eq!(
        nodes.get(&consumer_id).unwrap().inputs.get("audio"),
        Some(&PrimitiveInputBinding::Single(reference.clone()))
    );
    assert_eq!(reference, node_output("producer", "audio"));
}

fn graph_input_for_test(port: &str) -> SignalBinding {
    SignalBinding::GraphInput(port.parse::<InputPortId>().unwrap())
}
