use functone_project::FiniteF64;
use functone_project::model::{
    GraphId, GraphInstanceDefinition, LiteralValue, NodeDefinition, NodeId, NodeOutputRef,
    NoteField, OperationId, OutputPortId, ParameterId, PrimitiveInputBinding,
    PrimitiveNodeDefinition, SampleRendererDefinition, SequenceId, SequenceRendererDefinition,
    SequenceRendererMode, SignalBinding, StaticBinding, TypedLiteral, VoiceDefinition,
};
use std::collections::BTreeMap;

fn literal(value: TypedLiteral) -> StaticBinding {
    StaticBinding::Literal(LiteralValue::Typed(value))
}

fn node_output(node: &str, output: &str) -> SignalBinding {
    SignalBinding::NodeOutput(NodeOutputRef {
        node: node.parse::<NodeId>().unwrap(),
        port: output.parse::<OutputPortId>().unwrap(),
    })
}

fn primitive() -> PrimitiveNodeDefinition {
    let mut node = PrimitiveNodeDefinition::new(
        "not_registered_operation_candidate"
            .parse::<OperationId>()
            .unwrap(),
    );
    node.name = Some("primitive".to_owned());
    node.description = Some("primitive description".to_owned());
    node.parameters.insert(
        "amount".parse().unwrap(),
        literal(TypedLiteral::F64(FiniteF64::new(0.75).unwrap())),
    );
    node.parameters.insert(
        "forbidden_note_field".parse().unwrap(),
        StaticBinding::NoteField(NoteField::StartFrame),
    );
    node.inputs.insert(
        "audio".parse().unwrap(),
        PrimitiveInputBinding::Multiple(vec![
            node_output("osc", "audio"),
            node_output("osc", "audio"),
        ]),
    );
    node.inputs.insert(
        "forbidden_gate".parse().unwrap(),
        PrimitiveInputBinding::Single(SignalBinding::NoteGate),
    );
    node
}

fn graph_instance() -> GraphInstanceDefinition {
    let mut node = GraphInstanceDefinition::new("child_graph".parse::<GraphId>().unwrap());
    node.name = Some("instance".to_owned());
    node.description = Some("instance description".to_owned());
    node.arguments.insert(
        "child_gain".parse().unwrap(),
        StaticBinding::Parameter("parent_gain".parse::<ParameterId>().unwrap()),
    );
    node.inputs
        .insert("child_audio".parse().unwrap(), node_output("osc", "audio"));
    node
}

fn renderer() -> SequenceRendererDefinition {
    let mut voice = VoiceDefinition::new(
        "voice_graph".parse::<GraphId>().unwrap(),
        "audio".parse().unwrap(),
    );
    voice.arguments.insert(
        "voice_gain".parse().unwrap(),
        StaticBinding::NoteField(NoteField::Amplitude),
    );
    voice
        .inputs
        .insert("voice_audio".parse().unwrap(), node_output("osc", "audio"));
    let mut node = SequenceRendererDefinition::new(SequenceRendererMode::PerNote, voice);
    node.name = Some("renderer".to_owned());
    node.description = Some("renderer description".to_owned());
    node.sequence = Some(literal(TypedLiteral::SequenceRef(
        "missing_sequence".parse::<SequenceId>().unwrap(),
    )));
    node.transpose = literal(TypedLiteral::I64(5));
    node.repeat = StaticBinding::Parameter("parent_repeat".parse::<ParameterId>().unwrap());
    node.output_channels = None;
    node
}

fn sample_renderer() -> SampleRendererDefinition {
    let mut value = SampleRendererDefinition::new("sample_sequence".parse::<SequenceId>().unwrap());
    value.name = Some("sample renderer".to_owned());
    value.description = Some("sample renderer description".to_owned());
    value
}

#[test]
fn variants_kind_tags_and_from_conversions_preserve_complete_payloads() {
    let primitive_value = primitive();
    let graph_value = graph_instance();
    let renderer_value = renderer();
    let sample_renderer_value = sample_renderer();

    let primitive_node = NodeDefinition::from(primitive_value.clone());
    let graph_node = NodeDefinition::from(graph_value.clone());
    let renderer_node = NodeDefinition::from(renderer_value.clone());
    let sample_renderer_node = NodeDefinition::from(sample_renderer_value.clone());

    assert_eq!(primitive_node.kind_name(), "primitive");
    assert_eq!(graph_node.kind_name(), "graph");
    assert_eq!(renderer_node.kind_name(), "sequence_renderer");
    assert_eq!(sample_renderer_node.kind_name(), "sample_renderer");
    assert!(
        matches!(&primitive_node, NodeDefinition::Primitive(value) if value == &primitive_value)
    );
    assert!(matches!(&graph_node, NodeDefinition::GraphInstance(value) if value == &graph_value));
    assert!(
        matches!(&renderer_node, NodeDefinition::SequenceRenderer(value) if value == &renderer_value)
    );
    assert!(
        matches!(&sample_renderer_node, NodeDefinition::SampleRenderer(value) if value == &sample_renderer_value)
    );
    assert!(matches!(&primitive_node, NodeDefinition::Primitive(value)
        if value.operation.as_str() == "not_registered_operation_candidate"
            && value.parameters.get("forbidden_note_field") == Some(&StaticBinding::NoteField(NoteField::StartFrame))
            && value.inputs.get("forbidden_gate") == Some(&PrimitiveInputBinding::Single(SignalBinding::NoteGate))));

    if let NodeDefinition::SequenceRenderer(value) = &renderer_node {
        assert_eq!(value.transpose, literal(TypedLiteral::I64(5)));
        assert_eq!(
            value.repeat,
            StaticBinding::Parameter("parent_repeat".parse().unwrap())
        );
        assert_eq!(
            value.sequence,
            Some(literal(TypedLiteral::SequenceRef(
                "missing_sequence".parse().unwrap()
            )))
        );
        assert_eq!(value.output_channels, None);
        assert_eq!(
            value.voice.arguments.get("voice_gain"),
            Some(&StaticBinding::NoteField(NoteField::Amplitude))
        );
        assert_eq!(
            value.voice.inputs.get("voice_audio"),
            Some(&node_output("osc", "audio"))
        );
    } else {
        panic!("expected SequenceRenderer variant");
    }

    let incomplete_renderer = NodeDefinition::from(SequenceRendererDefinition::new(
        SequenceRendererMode::PerNote,
        VoiceDefinition::new(
            "unresolved_voice".parse().unwrap(),
            "missing_output".parse().unwrap(),
        ),
    ));
    assert!(
        matches!(&incomplete_renderer, NodeDefinition::SequenceRenderer(value)
        if value.sequence.is_none() && value.output_channels.is_none())
    );

    let mut edited = primitive_node.clone();
    *edited.name_mut() = Some("after conversion".to_owned());
    assert_eq!(primitive_node.name(), Some("primitive"));
    assert_eq!(edited.name(), Some("after conversion"));
}

#[test]
fn metadata_api_borrows_and_edits_each_concrete_payload_without_normalizing() {
    let metadata_absent = [
        NodeDefinition::from(PrimitiveNodeDefinition::new("missing_op".parse().unwrap())),
        NodeDefinition::from(GraphInstanceDefinition::new(
            "missing_graph".parse().unwrap(),
        )),
        NodeDefinition::from(SequenceRendererDefinition::new(
            SequenceRendererMode::PerNote,
            VoiceDefinition::new("voice".parse().unwrap(), "audio".parse().unwrap()),
        )),
        NodeDefinition::from(SampleRendererDefinition::new(
            "sample_sequence".parse().unwrap(),
        )),
    ];
    for node in metadata_absent {
        assert_eq!(node.name(), None);
        assert_eq!(node.description(), None);
    }

    let mut nodes = vec![
        NodeDefinition::from(primitive()),
        NodeDefinition::from(graph_instance()),
        NodeDefinition::from(renderer()),
        NodeDefinition::from(sample_renderer()),
    ];
    let authored = [
        (Some("primitive"), Some("primitive description")),
        (Some("instance"), Some("instance description")),
        (Some("renderer"), Some("renderer description")),
        (Some("sample renderer"), Some("sample renderer description")),
    ];

    for (index, node) in nodes.iter_mut().enumerate() {
        let before = node.clone();
        assert_eq!(node.name(), authored[index].0);
        assert_eq!(node.description(), authored[index].1);

        *node.name_mut() = Some("  声\n".to_owned());
        assert_eq!(node.name(), Some("  声\n"));
        assert_eq!(node.description(), authored[index].1);
        assert_concrete_metadata(node, Some("  声\n"), authored[index].1);
        assert_payload_eq_except_metadata(node, &before);

        *node.description_mut() = Some(String::new());
        assert_eq!(node.description(), Some(""));
        assert_eq!(node.name(), Some("  声\n"));
        assert_concrete_metadata(node, Some("  声\n"), Some(""));
        *node.name_mut() = Some("  ".to_owned());
        assert_eq!(node.name(), Some("  "));
        *node.description_mut() = Some("改行\n説明".to_owned());
        assert_eq!(node.description(), Some("改行\n説明"));
        assert_concrete_metadata(node, Some("  "), Some("改行\n説明"));

        *node.name_mut() = Some(String::new());
        *node.description_mut() = Some(" ".to_owned());
        assert_eq!(node.name(), Some(""));
        assert_eq!(node.description(), Some(" "));

        *node.name_mut() = None;
        *node.description_mut() = None;
        assert_eq!(node.name(), None);
        assert_eq!(node.description(), None);
        assert_concrete_metadata(node, None, None);
        assert_eq!(node.kind_name(), before.kind_name());
    }

    let empty_metadata = NodeDefinition::from(PrimitiveNodeDefinition {
        name: Some(String::new()),
        description: Some(" ".to_owned()),
        ..PrimitiveNodeDefinition::new("gain".parse().unwrap())
    });
    assert_eq!(empty_metadata.name(), Some(""));
    assert_eq!(empty_metadata.description(), Some(" "));
}

fn assert_concrete_metadata(node: &NodeDefinition, name: Option<&str>, description: Option<&str>) {
    match node {
        NodeDefinition::Primitive(value) => {
            assert_eq!(value.name.as_deref(), name);
            assert_eq!(value.description.as_deref(), description);
        }
        NodeDefinition::GraphInstance(value) => {
            assert_eq!(value.name.as_deref(), name);
            assert_eq!(value.description.as_deref(), description);
        }
        NodeDefinition::SequenceRenderer(value) => {
            assert_eq!(value.name.as_deref(), name);
            assert_eq!(value.description.as_deref(), description);
        }
        NodeDefinition::SampleRenderer(value) => {
            assert_eq!(value.name.as_deref(), name);
            assert_eq!(value.description.as_deref(), description);
        }
    }
}

fn assert_payload_eq_except_metadata(left: &NodeDefinition, right: &NodeDefinition) {
    match (left, right) {
        (NodeDefinition::Primitive(left), NodeDefinition::Primitive(right)) => {
            assert_eq!(left.operation, right.operation);
            assert_eq!(left.parameters, right.parameters);
            assert_eq!(left.inputs, right.inputs);
        }
        (NodeDefinition::GraphInstance(left), NodeDefinition::GraphInstance(right)) => {
            assert_eq!(left.graph, right.graph);
            assert_eq!(left.arguments, right.arguments);
            assert_eq!(left.inputs, right.inputs);
        }
        (NodeDefinition::SequenceRenderer(left), NodeDefinition::SequenceRenderer(right)) => {
            let mut left = left.clone();
            let mut right = right.clone();
            left.name = None;
            left.description = None;
            right.name = None;
            right.description = None;
            assert_eq!(left, right);
        }
        (NodeDefinition::SampleRenderer(left), NodeDefinition::SampleRenderer(right)) => {
            let mut left = left.clone();
            let mut right = right.clone();
            left.name = None;
            left.description = None;
            right.name = None;
            right.description = None;
            assert_eq!(left, right);
        }
        _ => panic!("metadata edit changed the Node variant"),
    }
}

#[test]
fn variant_equality_clone_and_payload_edits_remain_structural_and_independent() {
    let primitive_node = NodeDefinition::from(primitive());
    let graph_node = NodeDefinition::from(graph_instance());
    let renderer_node = NodeDefinition::from(renderer());
    let sample_renderer_node = NodeDefinition::from(sample_renderer());
    assert_eq!(primitive_node, NodeDefinition::from(primitive()));
    assert_eq!(graph_node, NodeDefinition::from(graph_instance()));
    assert_eq!(renderer_node, NodeDefinition::from(renderer()));
    assert_eq!(
        sample_renderer_node,
        NodeDefinition::from(sample_renderer())
    );
    assert_ne!(primitive_node, graph_node);
    assert_ne!(primitive_node, renderer_node);
    assert_ne!(graph_node, renderer_node);
    assert_ne!(sample_renderer_node, renderer_node);

    let primitive_payload_changed = NodeDefinition::from(PrimitiveNodeDefinition {
        operation: "another_operation".parse().unwrap(),
        ..primitive()
    });
    let graph_payload_changed = NodeDefinition::from(GraphInstanceDefinition {
        graph: "another_graph".parse().unwrap(),
        ..graph_instance()
    });
    let renderer_payload_changed = NodeDefinition::from(SequenceRendererDefinition {
        repeat: literal(TypedLiteral::U32(9)),
        ..renderer()
    });
    assert_ne!(primitive_node, primitive_payload_changed);
    assert_ne!(graph_node, graph_payload_changed);
    assert_ne!(renderer_node, renderer_payload_changed);

    let mut primitive_clone = primitive_node.clone();
    if let NodeDefinition::Primitive(node) = &mut primitive_clone {
        node.operation = "sine".parse().unwrap();
        node.parameters
            .insert("amount".parse().unwrap(), literal(TypedLiteral::I32(9)));
        if let Some(PrimitiveInputBinding::Multiple(values)) = node.inputs.get_mut("audio") {
            values.reverse();
            values.push(SignalBinding::NoteGate);
        }
    }
    assert!(matches!(&primitive_clone, NodeDefinition::Primitive(node)
        if node.operation.as_str() == "sine"
            && node.parameters.get("amount") == Some(&literal(TypedLiteral::I32(9)))
            && matches!(node.inputs.get("audio"), Some(PrimitiveInputBinding::Multiple(values)) if values.len() == 3 && values.last() == Some(&SignalBinding::NoteGate))));
    assert_eq!(primitive_node, NodeDefinition::from(primitive()));

    let mut graph_clone = graph_node.clone();
    if let NodeDefinition::GraphInstance(node) = &mut graph_clone {
        node.graph = "another_graph".parse().unwrap();
        node.arguments
            .insert("child_gain".parse().unwrap(), literal(TypedLiteral::I32(4)));
        node.inputs
            .insert("child_audio".parse().unwrap(), SignalBinding::NoteGate);
    }
    assert!(matches!(&graph_clone, NodeDefinition::GraphInstance(node)
        if node.graph.as_str() == "another_graph"
            && node.arguments.get("child_gain") == Some(&literal(TypedLiteral::I32(4)))
            && node.inputs.get("child_audio") == Some(&SignalBinding::NoteGate)));
    assert_eq!(graph_node, NodeDefinition::from(graph_instance()));

    let mut renderer_clone = renderer_node.clone();
    if let NodeDefinition::SequenceRenderer(node) = &mut renderer_clone {
        node.sequence = Some(literal(TypedLiteral::SequenceRef(
            "other_sequence".parse().unwrap(),
        )));
        node.output_channels = Some(literal(TypedLiteral::U32(0)));
        node.repeat = literal(TypedLiteral::Bool(true));
        node.voice.graph = "other_voice".parse().unwrap();
        node.voice.arguments.insert(
            "voice_gain".parse().unwrap(),
            StaticBinding::Parameter("outer_gain".parse().unwrap()),
        );
        node.voice
            .inputs
            .insert("voice_audio".parse().unwrap(), SignalBinding::NoteGate);
    }
    assert!(
        matches!(&renderer_clone, NodeDefinition::SequenceRenderer(node)
        if node.sequence == Some(literal(TypedLiteral::SequenceRef("other_sequence".parse().unwrap())))
            && node.output_channels == Some(literal(TypedLiteral::U32(0)))
            && node.repeat == literal(TypedLiteral::Bool(true))
            && node.voice.graph.as_str() == "other_voice"
            && node.voice.arguments.get("voice_gain") == Some(&StaticBinding::Parameter("outer_gain".parse().unwrap()))
            && node.voice.inputs.get("voice_audio") == Some(&SignalBinding::NoteGate))
    );
    assert_eq!(renderer_node, NodeDefinition::from(renderer()));
}

#[test]
fn heterogeneous_node_map_keeps_external_ids_references_and_replacements_independent() {
    let mut nodes = BTreeMap::new();
    let osc: NodeId = "osc".parse().unwrap();
    let effect: NodeId = "effect".parse().unwrap();
    let melody: NodeId = "melody".parse().unwrap();
    nodes.insert(melody.clone(), NodeDefinition::from(renderer()));
    nodes.insert(effect.clone(), NodeDefinition::from(graph_instance()));
    nodes.insert(osc.clone(), NodeDefinition::from(primitive()));

    assert!(matches!(
        nodes.get(&osc),
        Some(NodeDefinition::Primitive(_))
    ));
    assert!(matches!(
        nodes.get(&effect),
        Some(NodeDefinition::GraphInstance(_))
    ));
    assert!(matches!(
        nodes.get(&melody),
        Some(NodeDefinition::SequenceRenderer(_))
    ));
    let osc_copy: NodeId = "osc_copy".parse().unwrap();
    let same_content_other_id = nodes.get(&osc).unwrap().clone();
    nodes.insert(osc_copy.clone(), same_content_other_id);
    if let Some(NodeDefinition::Primitive(node)) = nodes.get_mut(&osc_copy) {
        node.name = Some("separate edit".to_owned());
    }
    assert_eq!(nodes.get(&osc), Some(&NodeDefinition::from(primitive())));
    assert!(
        matches!(nodes.get(&osc_copy), Some(NodeDefinition::Primitive(node))
        if node.name.as_deref() == Some("separate edit"))
    );

    let reverse_order = BTreeMap::from([
        (melody.clone(), NodeDefinition::from(renderer())),
        (effect.clone(), NodeDefinition::from(graph_instance())),
        (osc.clone(), NodeDefinition::from(primitive())),
    ]);
    let original_order = BTreeMap::from([
        (osc.clone(), NodeDefinition::from(primitive())),
        (effect.clone(), NodeDefinition::from(graph_instance())),
        (melody.clone(), NodeDefinition::from(renderer())),
    ]);
    assert_eq!(original_order, reverse_order);

    let removed_osc = nodes.remove(&osc).unwrap();
    assert_eq!(removed_osc, NodeDefinition::from(primitive()));
    assert!(!nodes.contains_key(&osc));
    assert!(
        matches!(nodes.get(&effect), Some(NodeDefinition::GraphInstance(node))
        if node.inputs.get("child_audio") == Some(&node_output("osc", "audio")))
    );
    assert!(
        matches!(nodes.get(&melody), Some(NodeDefinition::SequenceRenderer(node))
        if node.voice.inputs.get("voice_audio") == Some(&node_output("osc", "audio")))
    );

    let old_effect = nodes
        .insert(
            effect.clone(),
            NodeDefinition::from(PrimitiveNodeDefinition {
                operation: "gain".parse().unwrap(),
                ..primitive()
            }),
        )
        .unwrap();
    assert!(matches!(old_effect, NodeDefinition::GraphInstance(node)
        if node.graph.as_str() == "child_graph"
            && node.name.as_deref() == Some("instance")
            && node.description.as_deref() == Some("instance description")
            && node.arguments.get("child_gain") == Some(&StaticBinding::Parameter("parent_gain".parse().unwrap()))
            && node.inputs.get("child_audio") == Some(&node_output("osc", "audio"))));
    assert!(
        matches!(nodes.get(&effect), Some(NodeDefinition::Primitive(node))
        if node.operation.as_str() == "gain" && node.name.as_deref() == Some("primitive"))
    );
    assert!(
        matches!(nodes.get(&melody), Some(NodeDefinition::SequenceRenderer(node))
        if node.voice.inputs.get("voice_audio") == Some(&node_output("osc", "audio")))
    );
}
