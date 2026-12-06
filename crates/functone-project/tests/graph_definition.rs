use functone_project::FiniteF64;
use functone_project::model::{
    AnalysisKind, GraphDefinition, GraphId, GraphInstanceDefinition, InputPortDefinition,
    InputPortId, LiteralValue, NodeDefinition, NodeId, NodeOutputRef, NoteField, OperationId,
    OutputPortDefinition, OutputPortId, ParameterDefinition, ParameterId, ParameterType, PortType,
    PrimitiveInputBinding, PrimitiveNodeDefinition, SequenceRendererDefinition,
    SequenceRendererMode, SignalBinding, StaticBinding, TypedLiteral, VoiceDefinition,
};
use std::collections::BTreeMap;

fn typed(value: TypedLiteral) -> StaticBinding {
    StaticBinding::Literal(LiteralValue::Typed(value))
}

fn node_output(node: &str, port: &str) -> SignalBinding {
    SignalBinding::NodeOutput(NodeOutputRef {
        node: node.parse::<NodeId>().unwrap(),
        port: port.parse::<OutputPortId>().unwrap(),
    })
}

fn primitive(op: &str) -> PrimitiveNodeDefinition {
    PrimitiveNodeDefinition::new(op.parse::<OperationId>().unwrap())
}

fn instance(graph: &str) -> GraphInstanceDefinition {
    GraphInstanceDefinition::new(graph.parse::<GraphId>().unwrap())
}

fn renderer(graph: &str, output: &str) -> SequenceRendererDefinition {
    SequenceRendererDefinition::new(
        SequenceRendererMode::PerNote,
        VoiceDefinition::new(
            graph.parse::<GraphId>().unwrap(),
            output.parse::<OutputPortId>().unwrap(),
        ),
    )
}

fn parameter(parameter_type: ParameterType) -> ParameterDefinition {
    ParameterDefinition::new(parameter_type)
}

#[test]
fn constructor_default_metadata_and_public_map_types_are_exact() {
    let graph = GraphDefinition::new();
    assert_eq!(graph.name, None);
    assert_eq!(graph.description, None);
    assert!(graph.parameters.is_empty());
    assert!(graph.inputs.is_empty());
    assert!(graph.nodes.is_empty());
    assert!(graph.outputs.is_empty());

    let defaulted = GraphDefinition::default();
    assert_eq!(defaulted.name, None);
    assert_eq!(defaulted.description, None);
    assert!(defaulted.parameters.is_empty());
    assert!(defaulted.inputs.is_empty());
    assert!(defaulted.nodes.is_empty());
    assert!(defaulted.outputs.is_empty());
    assert_eq!(graph, defaulted);
    let _: &BTreeMap<ParameterId, ParameterDefinition> = &graph.parameters;
    let _: &BTreeMap<InputPortId, InputPortDefinition> = &graph.inputs;
    let _: &BTreeMap<NodeId, NodeDefinition> = &graph.nodes;
    let _: &BTreeMap<OutputPortId, OutputPortDefinition> = &graph.outputs;

    let mut metadata = GraphDefinition::new();
    metadata.name = Some(String::new());
    metadata.description = Some("  声\n graph  ".to_owned());
    assert_eq!(metadata.name.as_deref(), Some(""));
    assert_eq!(metadata.description.as_deref(), Some("  声\n graph  "));
    metadata.name = None;
    assert_eq!(metadata.name, None);
}

#[test]
fn four_maps_use_independent_typed_namespaces_and_share_node_kinds() {
    let mut graph = GraphDefinition::new();
    let parameter_id: ParameterId = "gain".parse().unwrap();
    let input_id: InputPortId = "gain".parse().unwrap();
    let node_id: NodeId = "gain".parse().unwrap();
    let output_id: OutputPortId = "gain".parse().unwrap();
    let mut parameter_value = parameter(ParameterType::F64);
    parameter_value.default = Some(TypedLiteral::F64(FiniteF64::new(0.5).unwrap()));
    let input_value = InputPortDefinition::new(PortType::Audio);
    let mut prim = primitive("gain");
    prim.parameters.insert(
        "gain".parse().unwrap(),
        StaticBinding::Parameter(parameter_id.clone()),
    );
    prim.inputs.insert(
        "audio".parse().unwrap(),
        PrimitiveInputBinding::Single(SignalBinding::GraphInput(input_id.clone())),
    );
    let mut output_value = OutputPortDefinition::new(PortType::Audio);
    output_value.source = Some(node_output("gain", "gain"));

    graph
        .parameters
        .insert(parameter_id.clone(), parameter_value.clone());
    graph.inputs.insert(input_id.clone(), input_value.clone());
    graph.nodes.insert(node_id.clone(), prim.clone().into());
    graph
        .outputs
        .insert(output_id.clone(), output_value.clone());
    let instance_id: NodeId = "child".parse().unwrap();
    graph
        .nodes
        .insert(instance_id.clone(), instance("child_graph").into());
    let renderer_id: NodeId = "renderer".parse().unwrap();
    let mut voice_renderer = renderer("voice_graph", "audio");
    voice_renderer.voice.arguments.insert(
        "gain".parse().unwrap(),
        StaticBinding::NoteField(NoteField::Amplitude),
    );
    voice_renderer
        .voice
        .inputs
        .insert("audio".parse().unwrap(), node_output("gain", "gain"));
    graph
        .nodes
        .insert(renderer_id.clone(), voice_renderer.clone().into());

    assert_eq!(graph.parameters[&parameter_id], parameter_value);
    assert_eq!(graph.inputs[&input_id], input_value);
    assert_eq!(graph.outputs[&output_id], output_value);
    assert!(matches!(&graph.nodes[&node_id], NodeDefinition::Primitive(value) if value == &prim));
    assert!(
        matches!(&graph.nodes[&instance_id], NodeDefinition::GraphInstance(value) if value == &instance("child_graph"))
    );
    assert!(
        matches!(&graph.nodes[&renderer_id], NodeDefinition::SequenceRenderer(value) if value == &voice_renderer)
    );

    let old_parameter = graph
        .parameters
        .insert(parameter_id.clone(), parameter(ParameterType::I32))
        .unwrap();
    assert_eq!(old_parameter, parameter_value);
    let old_input = graph
        .inputs
        .insert(
            input_id.clone(),
            InputPortDefinition::new(PortType::Control),
        )
        .unwrap();
    assert_eq!(old_input, input_value);
    let old_node = graph
        .nodes
        .insert(node_id.clone(), primitive("replacement").into())
        .unwrap();
    assert!(matches!(old_node, NodeDefinition::Primitive(value) if value == prim));
    let old_output = graph
        .outputs
        .insert(
            output_id.clone(),
            OutputPortDefinition::new(PortType::Analysis(AnalysisKind::Peaks)),
        )
        .unwrap();
    assert_eq!(old_output, output_value);
    assert_eq!(
        graph.parameters[&parameter_id].parameter_type,
        ParameterType::I32
    );
    assert_eq!(graph.inputs[&input_id].port_type, PortType::Control);
    assert_eq!(graph.nodes[&node_id].kind_name(), "primitive");
    assert_eq!(
        graph.outputs[&output_id].port_type,
        PortType::Analysis(AnalysisKind::Peaks)
    );

    let copy_id: NodeId = "child_copy".parse().unwrap();
    graph
        .nodes
        .insert(copy_id.clone(), instance("child_graph").into());
    if let Some(NodeDefinition::GraphInstance(copy)) = graph.nodes.get_mut(&copy_id) {
        copy.name = Some("only copy".to_owned());
    }
    assert!(
        matches!(&graph.nodes[&copy_id], NodeDefinition::GraphInstance(value) if value.name.as_deref() == Some("only copy"))
    );
    assert_eq!(instance("child_graph").name, None);
    let moved_id: NodeId = "moved_child".parse().unwrap();
    let moved = graph.nodes.remove(&instance_id).unwrap();
    assert!(!graph.nodes.contains_key(&instance_id));
    graph.nodes.insert(moved_id.clone(), moved.clone());
    assert_eq!(graph.nodes.get(&moved_id), Some(&moved));
}

#[test]
fn passthrough_incomplete_and_unresolved_graph_values_are_retained() {
    let mut graph = GraphDefinition::new();
    let input: InputPortId = "audio_in".parse().unwrap();
    let output: OutputPortId = "audio_out".parse().unwrap();
    graph
        .inputs
        .insert(input.clone(), InputPortDefinition::new(PortType::Audio));
    graph.outputs.insert(
        output.clone(),
        OutputPortDefinition {
            port_type: PortType::Audio,
            name: None,
            description: None,
            source: Some(SignalBinding::GraphInput(input.clone())),
        },
    );
    assert!(graph.nodes.is_empty());
    assert_eq!(
        graph.outputs[&output].source,
        Some(SignalBinding::GraphInput(input))
    );

    let missing_param: ParameterId = "missing_parameter".parse().unwrap();
    let missing_input: InputPortId = "missing_input".parse().unwrap();
    let missing_node: NodeId = "missing_node".parse().unwrap();
    let missing_port: OutputPortId = "missing_port".parse().unwrap();
    let mut mismatched_parameter = parameter(ParameterType::F64);
    mismatched_parameter.default = Some(TypedLiteral::Bool(true));
    graph
        .parameters
        .insert("wrong_default".parse().unwrap(), mismatched_parameter);
    let mut forbidden_default = InputPortDefinition::new(PortType::Audio);
    forbidden_default.default = Some(SignalBinding::NoteGate);
    graph
        .inputs
        .insert("forbidden_default".parse().unwrap(), forbidden_default);
    let mut prim = primitive("lexically_valid_unknown_operation");
    prim.parameters.insert(
        "forbidden_note_field".parse().unwrap(),
        StaticBinding::NoteField(NoteField::StartFrame),
    );
    prim.parameters.insert(
        "gain".parse().unwrap(),
        StaticBinding::Parameter(missing_param.clone()),
    );
    prim.inputs.insert(
        "single".parse().unwrap(),
        PrimitiveInputBinding::Single(SignalBinding::GraphInput(missing_input.clone())),
    );
    prim.inputs.insert(
        "many".parse().unwrap(),
        PrimitiveInputBinding::Multiple(vec![
            node_output("missing_node", "missing_port"),
            node_output("missing_node", "missing_port"),
        ]),
    );
    prim.inputs.insert(
        "forbidden_gate".parse().unwrap(),
        PrimitiveInputBinding::Single(SignalBinding::NoteGate),
    );
    let prim_id: NodeId = "unresolved".parse().unwrap();
    graph.nodes.insert(prim_id.clone(), prim.into());
    graph.outputs.insert(
        "unconnected".parse().unwrap(),
        OutputPortDefinition::new(PortType::Control),
    );
    graph.outputs.insert(
        "control_constant".parse().unwrap(),
        OutputPortDefinition {
            port_type: PortType::Control,
            name: None,
            description: None,
            source: Some(SignalBinding::Constant(typed(TypedLiteral::F64(
                FiniteF64::new(0.5).unwrap(),
            )))),
        },
    );
    graph.outputs.insert(
        "analysis_source".parse().unwrap(),
        OutputPortDefinition {
            port_type: PortType::Analysis(AnalysisKind::Peaks),
            name: None,
            description: None,
            source: Some(node_output("unresolved", "peaks")),
        },
    );
    let mut renderer_value = renderer("unresolved_graph", "unresolved_output");
    renderer_value.sequence = None;
    renderer_value.placement = StaticBinding::NoteField(NoteField::StartFrame);
    renderer_value.amplitude_scale = typed(TypedLiteral::String("wrong type".to_owned()));
    renderer_value.output_channels = Some(typed(TypedLiteral::U32(0)));
    graph
        .nodes
        .insert("renderer".parse().unwrap(), renderer_value.into());
    assert_eq!(
        graph.outputs[&"unconnected".parse::<OutputPortId>().unwrap()].source,
        None
    );
    assert_eq!(
        graph.outputs[&"control_constant".parse::<OutputPortId>().unwrap()].source,
        Some(SignalBinding::Constant(typed(TypedLiteral::F64(
            FiniteF64::new(0.5).unwrap(),
        ))))
    );
    assert_eq!(
        graph.outputs[&"analysis_source".parse::<OutputPortId>().unwrap()].source,
        Some(node_output("unresolved", "peaks"))
    );
    assert!(
        matches!(&graph.nodes[&prim_id], NodeDefinition::Primitive(value)
        if value.operation.as_str() == "lexically_valid_unknown_operation"
            && value.parameters.get("gain") == Some(&StaticBinding::Parameter(missing_param))
            && value.parameters.get("forbidden_note_field") == Some(&StaticBinding::NoteField(NoteField::StartFrame))
            && value.inputs.get("single") == Some(&PrimitiveInputBinding::Single(SignalBinding::GraphInput(missing_input)))
            && value.inputs.get("forbidden_gate") == Some(&PrimitiveInputBinding::Single(SignalBinding::NoteGate))
            && matches!(value.inputs.get("many"), Some(PrimitiveInputBinding::Multiple(items)) if items.len() == 2 && items[0] == SignalBinding::NodeOutput(NodeOutputRef { node: missing_node.clone(), port: missing_port.clone() }) && items[1] == items[0]))
    );
    let mut forbidden_instance = instance("missing_child_graph");
    forbidden_instance.arguments.insert(
        "note_forbidden".parse().unwrap(),
        StaticBinding::NoteField(NoteField::FrequencyHz),
    );
    forbidden_instance
        .inputs
        .insert("gate_forbidden".parse().unwrap(), SignalBinding::NoteGate);
    graph.nodes.insert(
        "invalid_instance".parse().unwrap(),
        forbidden_instance.into(),
    );
    assert!(
        matches!(&graph.nodes[&"invalid_instance".parse::<NodeId>().unwrap()], NodeDefinition::GraphInstance(value)
        if value.graph.as_str() == "missing_child_graph"
            && value.arguments.get("note_forbidden") == Some(&StaticBinding::NoteField(NoteField::FrequencyHz))
            && value.inputs.get("gate_forbidden") == Some(&SignalBinding::NoteGate))
    );
    assert!(
        matches!(&graph.nodes[&"renderer".parse::<NodeId>().unwrap()], NodeDefinition::SequenceRenderer(value)
        if value.voice.graph.as_str() == "unresolved_graph" && value.voice.output.as_str() == "unresolved_output"
            && value.sequence.is_none() && value.output_channels == Some(typed(TypedLiteral::U32(0)))
            && value.placement == StaticBinding::NoteField(NoteField::StartFrame)
            && value.amplitude_scale == typed(TypedLiteral::String("wrong type".to_owned())))
    );
    assert_eq!(graph, graph.clone());
}

#[test]
fn node_self_and_mutual_cycles_are_stored_as_logical_references() {
    let mut self_graph = GraphDefinition::new();
    let self_id: NodeId = "self".parse().unwrap();
    let self_port: OutputPortId = "out".parse().unwrap();
    let mut self_node = primitive("self_cycle");
    self_node.inputs.insert(
        "in".parse().unwrap(),
        PrimitiveInputBinding::Single(SignalBinding::NodeOutput(NodeOutputRef {
            node: self_id.clone(),
            port: self_port.clone(),
        })),
    );
    self_graph.nodes.insert(self_id.clone(), self_node.into());
    assert!(
        matches!(&self_graph.nodes[&self_id], NodeDefinition::Primitive(node)
        if node.inputs.get("in") == Some(&PrimitiveInputBinding::Single(SignalBinding::NodeOutput(NodeOutputRef { node: self_id.clone(), port: self_port.clone() })) ))
    );
    assert_eq!(self_graph, self_graph.clone());

    let mut graph = GraphDefinition::new();
    let a: NodeId = "a".parse().unwrap();
    let b: NodeId = "b".parse().unwrap();
    let a_port: OutputPortId = "a_out".parse().unwrap();
    let b_port: OutputPortId = "b_out".parse().unwrap();
    let mut a_node = primitive("a_op");
    a_node.inputs.insert(
        "in".parse().unwrap(),
        PrimitiveInputBinding::Single(SignalBinding::NodeOutput(NodeOutputRef {
            node: b.clone(),
            port: b_port.clone(),
        })),
    );
    let mut b_node = primitive("b_op");
    b_node.inputs.insert(
        "in".parse().unwrap(),
        PrimitiveInputBinding::Single(SignalBinding::NodeOutput(NodeOutputRef {
            node: a.clone(),
            port: a_port.clone(),
        })),
    );
    graph.nodes.insert(a.clone(), a_node.into());
    graph.nodes.insert(b.clone(), b_node.into());
    assert!(matches!(&graph.nodes[&a], NodeDefinition::Primitive(node)
        if node.inputs.get("in") == Some(&PrimitiveInputBinding::Single(SignalBinding::NodeOutput(NodeOutputRef { node: b.clone(), port: b_port.clone() })) )));
    assert!(matches!(&graph.nodes[&b], NodeDefinition::Primitive(node)
        if node.inputs.get("in") == Some(&PrimitiveInputBinding::Single(SignalBinding::NodeOutput(NodeOutputRef { node: a.clone(), port: a_port.clone() })) )));
    let mut cloned = graph.clone();
    assert_eq!(graph, cloned);
    if let Some(NodeDefinition::Primitive(node)) = cloned.nodes.get_mut(&a) {
        node.inputs.insert(
            "in".parse().unwrap(),
            PrimitiveInputBinding::Single(node_output("b", "changed")),
        );
    }
    assert_ne!(graph, cloned);
    assert!(matches!(&graph.nodes[&a], NodeDefinition::Primitive(node)
        if node.inputs.get("in") == Some(&PrimitiveInputBinding::Single(SignalBinding::NodeOutput(NodeOutputRef { node: b, port: b_port })) )));
}

#[test]
fn graph_self_and_mutual_cycles_use_external_graph_id_map() {
    let graph_id: GraphId = "recursive".parse().unwrap();
    let mut self_graph = GraphDefinition::new();
    self_graph.nodes.insert(
        "self_instance".parse().unwrap(),
        NodeDefinition::from(instance("recursive")),
    );
    let mut definitions = BTreeMap::new();
    definitions.insert(graph_id.clone(), self_graph);
    assert!(
        matches!(&definitions[&graph_id].nodes[&"self_instance".parse::<NodeId>().unwrap()], NodeDefinition::GraphInstance(value) if value.graph == graph_id)
    );
    assert_eq!(definitions, definitions.clone());

    let a: GraphId = "graph_a".parse().unwrap();
    let b: GraphId = "graph_b".parse().unwrap();
    let mut graph_a = GraphDefinition::new();
    graph_a.nodes.insert(
        "to_b".parse().unwrap(),
        NodeDefinition::from(instance("graph_b")),
    );
    let mut graph_b = GraphDefinition::new();
    graph_b.nodes.insert(
        "to_a".parse().unwrap(),
        NodeDefinition::from(instance("graph_a")),
    );
    let mut pair = BTreeMap::new();
    pair.insert(a.clone(), graph_a);
    pair.insert(b.clone(), graph_b);
    assert!(
        matches!(&pair[&a].nodes[&"to_b".parse::<NodeId>().unwrap()], NodeDefinition::GraphInstance(value) if value.graph == b)
    );
    assert!(
        matches!(&pair[&b].nodes[&"to_a".parse::<NodeId>().unwrap()], NodeDefinition::GraphInstance(value) if value.graph == a)
    );
    let clone = pair.clone();
    assert_eq!(pair, clone);
    let removed = pair.remove(&"graph_a".parse::<GraphId>().unwrap()).unwrap();
    assert_eq!(removed, clone[&"graph_a".parse::<GraphId>().unwrap()]);
    assert_eq!(
        pair[&"graph_b".parse::<GraphId>().unwrap()],
        clone[&"graph_b".parse::<GraphId>().unwrap()]
    );
}

#[test]
fn deleting_definitions_keeps_parameter_input_node_output_and_graph_references() {
    let mut graph = GraphDefinition::new();
    let parameter_id: ParameterId = "shared".parse().unwrap();
    let input_id: InputPortId = "source".parse().unwrap();
    let producer_id: NodeId = "producer".parse().unwrap();
    let producer_port: OutputPortId = "audio".parse().unwrap();
    let public_output: OutputPortId = "public".parse().unwrap();
    graph
        .parameters
        .insert(parameter_id.clone(), parameter(ParameterType::F64));
    graph
        .inputs
        .insert(input_id.clone(), InputPortDefinition::new(PortType::Audio));
    graph.nodes.insert(
        producer_id.clone(),
        NodeDefinition::from(primitive("source_op")),
    );

    let mut primitive_consumer = primitive("consumer_op");
    primitive_consumer.parameters.insert(
        "gain".parse().unwrap(),
        StaticBinding::Parameter(parameter_id.clone()),
    );
    primitive_consumer.inputs.insert(
        "audio".parse().unwrap(),
        PrimitiveInputBinding::Single(node_output("producer", "audio")),
    );
    primitive_consumer.inputs.insert(
        "graph_input".parse().unwrap(),
        PrimitiveInputBinding::Single(SignalBinding::GraphInput(input_id.clone())),
    );
    let primitive_consumer_id: NodeId = "primitive_consumer".parse().unwrap();
    graph
        .nodes
        .insert(primitive_consumer_id.clone(), primitive_consumer.into());

    let mut graph_consumer = instance("child_graph");
    graph_consumer.arguments.insert(
        "gain".parse().unwrap(),
        StaticBinding::Parameter(parameter_id.clone()),
    );
    graph_consumer.inputs.insert(
        "audio".parse().unwrap(),
        SignalBinding::GraphInput(input_id.clone()),
    );
    graph_consumer.inputs.insert(
        "producer_audio".parse().unwrap(),
        node_output("producer", "audio"),
    );
    let graph_consumer_id: NodeId = "graph_consumer".parse().unwrap();
    graph
        .nodes
        .insert(graph_consumer_id.clone(), graph_consumer.into());

    let mut voice_consumer = renderer("voice_graph", "voice_audio");
    voice_consumer.voice.arguments.insert(
        "gain".parse().unwrap(),
        StaticBinding::Parameter(parameter_id.clone()),
    );
    voice_consumer.voice.inputs.insert(
        "audio".parse().unwrap(),
        SignalBinding::GraphInput(input_id.clone()),
    );
    voice_consumer.voice.inputs.insert(
        "producer_audio".parse().unwrap(),
        node_output("producer", "audio"),
    );
    voice_consumer.voice.inputs.insert(
        "constant".parse().unwrap(),
        SignalBinding::Constant(StaticBinding::Parameter(parameter_id.clone())),
    );
    voice_consumer.repeat = StaticBinding::Parameter(parameter_id.clone());
    let voice_consumer_id: NodeId = "voice_consumer".parse().unwrap();
    graph
        .nodes
        .insert(voice_consumer_id.clone(), voice_consumer.into());
    graph.outputs.insert(
        public_output.clone(),
        OutputPortDefinition {
            port_type: PortType::Audio,
            name: None,
            description: None,
            source: Some(node_output("producer", "audio")),
        },
    );

    let deleted_parameter = graph.parameters.remove(&parameter_id).unwrap();
    assert_eq!(deleted_parameter.parameter_type, ParameterType::F64);
    assert!(!graph.parameters.contains_key(&parameter_id));
    assert!(
        matches!(&graph.nodes[&primitive_consumer_id], NodeDefinition::Primitive(node)
        if node.parameters.get("gain") == Some(&StaticBinding::Parameter(parameter_id.clone())))
    );
    assert!(
        matches!(&graph.nodes[&graph_consumer_id], NodeDefinition::GraphInstance(node)
        if node.arguments.get("gain") == Some(&StaticBinding::Parameter(parameter_id.clone())))
    );
    assert!(
        matches!(&graph.nodes[&voice_consumer_id], NodeDefinition::SequenceRenderer(node)
        if node.voice.arguments.get("gain") == Some(&StaticBinding::Parameter(parameter_id.clone()))
            && node.repeat == StaticBinding::Parameter(parameter_id.clone())
            && node.voice.inputs.get("constant") == Some(&SignalBinding::Constant(StaticBinding::Parameter(parameter_id.clone()))))
    );

    let deleted_input = graph.inputs.remove(&input_id).unwrap();
    assert_eq!(deleted_input.port_type, PortType::Audio);
    assert!(!graph.inputs.contains_key(&input_id));
    assert!(
        matches!(&graph.nodes[&graph_consumer_id], NodeDefinition::GraphInstance(node)
        if node.inputs.get("audio") == Some(&SignalBinding::GraphInput(input_id.clone()))
            && node.inputs.get("producer_audio") == Some(&node_output("producer", "audio")))
    );
    assert!(
        matches!(&graph.nodes[&voice_consumer_id], NodeDefinition::SequenceRenderer(node)
        if node.voice.inputs.get("audio") == Some(&SignalBinding::GraphInput(input_id.clone()))
            && node.voice.inputs.get("producer_audio") == Some(&node_output("producer", "audio")))
    );

    let deleted_node = graph.nodes.remove(&producer_id).unwrap();
    assert!(
        matches!(deleted_node, NodeDefinition::Primitive(node) if node == primitive("source_op"))
    );
    assert!(!graph.nodes.contains_key(&producer_id));
    assert!(
        matches!(&graph.nodes[&primitive_consumer_id], NodeDefinition::Primitive(node)
        if node.inputs.get("audio") == Some(&PrimitiveInputBinding::Single(node_output("producer", "audio")))
            && node.inputs.get("graph_input") == Some(&PrimitiveInputBinding::Single(SignalBinding::GraphInput(input_id.clone()))))
    );
    assert!(
        matches!(&graph.nodes[&graph_consumer_id], NodeDefinition::GraphInstance(node)
        if node.inputs.get("producer_audio") == Some(&node_output("producer", "audio")))
    );
    assert!(
        matches!(&graph.nodes[&voice_consumer_id], NodeDefinition::SequenceRenderer(node)
        if node.voice.inputs.get("producer_audio") == Some(&node_output("producer", "audio")))
    );
    assert_eq!(
        graph.outputs[&public_output].source,
        Some(node_output("producer", "audio"))
    );

    let mut child = GraphDefinition::new();
    let child_output: OutputPortId = "audio".parse().unwrap();
    child.outputs.insert(
        child_output.clone(),
        OutputPortDefinition {
            port_type: PortType::Audio,
            name: None,
            description: None,
            source: None,
        },
    );
    let child_saved = child.clone();
    let parent_id: GraphId = "parent".parse().unwrap();
    let child_id: GraphId = "child_graph".parse().unwrap();
    let mut parent = GraphDefinition::new();
    let mut graph_node = instance("child_graph");
    graph_node
        .inputs
        .insert("input".parse().unwrap(), node_output("outer", "audio"));
    let graph_node_id: NodeId = "graph_node".parse().unwrap();
    parent
        .nodes
        .insert(graph_node_id.clone(), graph_node.into());
    parent.nodes.insert(
        "voice_node".parse().unwrap(),
        NodeDefinition::from(renderer("child_graph", "audio")),
    );
    parent.nodes.insert(
        "output_consumer".parse().unwrap(),
        NodeDefinition::from(primitive("consumer")),
    );
    if let Some(NodeDefinition::Primitive(node)) = parent
        .nodes
        .get_mut(&"output_consumer".parse::<NodeId>().unwrap())
    {
        node.inputs.insert(
            "audio".parse().unwrap(),
            PrimitiveInputBinding::Single(node_output("graph_node", "audio")),
        );
    }
    let parent_saved = parent.clone();
    let mut graph_map = BTreeMap::new();
    graph_map.insert(parent_id.clone(), parent);
    graph_map.insert(child_id.clone(), child);

    let deleted_output = graph_map
        .get_mut(&child_id)
        .unwrap()
        .outputs
        .remove(&child_output)
        .unwrap();
    assert_eq!(deleted_output, child_saved.outputs[&child_output]);
    assert!(!graph_map[&child_id].outputs.contains_key(&child_output));
    assert_eq!(graph_map[&parent_id], parent_saved);
    assert!(
        matches!(&graph_map[&parent_id].nodes[&"output_consumer".parse::<NodeId>().unwrap()], NodeDefinition::Primitive(node)
        if node.inputs.get("audio") == Some(&PrimitiveInputBinding::Single(node_output("graph_node", "audio"))))
    );
    assert!(
        matches!(&graph_map[&parent_id].nodes[&"voice_node".parse::<NodeId>().unwrap()], NodeDefinition::SequenceRenderer(node)
        if node.voice.graph == child_id && node.voice.output == child_output)
    );

    let deleted_graph = graph_map.remove(&child_id).unwrap();
    assert!(deleted_graph.outputs.is_empty());
    assert!(!graph_map.contains_key(&child_id));
    assert_eq!(graph_map[&parent_id], parent_saved);
    assert!(
        matches!(&graph_map[&parent_id].nodes[&graph_node_id], NodeDefinition::GraphInstance(node)
        if node.graph == child_id)
    );
    assert!(
        matches!(&graph_map[&parent_id].nodes[&"voice_node".parse::<NodeId>().unwrap()], NodeDefinition::SequenceRenderer(node)
        if node.voice.graph == child_id && node.voice.output == child_output)
    );
    let _ = producer_port;
}

#[test]
fn clone_edits_all_maps_independently_and_preserves_original_values() {
    let mut original = GraphDefinition::new();
    original.name = Some("original".to_owned());
    original.description = Some("description".to_owned());
    let p_a: ParameterId = "p_a".parse().unwrap();
    let p_b: ParameterId = "p_b".parse().unwrap();
    original
        .parameters
        .insert(p_a.clone(), parameter(ParameterType::F64));
    original
        .parameters
        .insert(p_b.clone(), parameter(ParameterType::I32));
    let i_a: InputPortId = "i_a".parse().unwrap();
    let i_b: InputPortId = "i_b".parse().unwrap();
    let mut input_default = InputPortDefinition::new(PortType::Control);
    input_default.default = Some(SignalBinding::Constant(typed(TypedLiteral::F64(
        FiniteF64::new(0.25).unwrap(),
    ))));
    original.inputs.insert(i_a.clone(), input_default);
    original
        .inputs
        .insert(i_b.clone(), InputPortDefinition::new(PortType::Audio));
    let n_a: NodeId = "n_a".parse().unwrap();
    let n_b: NodeId = "n_b".parse().unwrap();
    let n_c: NodeId = "n_c".parse().unwrap();
    let mut prim = primitive("gain");
    prim.parameters.insert(
        "gain".parse().unwrap(),
        StaticBinding::Parameter(p_a.clone()),
    );
    prim.inputs.insert(
        "audio".parse().unwrap(),
        PrimitiveInputBinding::Multiple(vec![
            node_output("n_b", "audio"),
            node_output("n_c", "audio"),
        ]),
    );
    original.nodes.insert(n_a.clone(), prim.into());
    let mut graph_node = instance("child");
    graph_node
        .arguments
        .insert("x".parse().unwrap(), StaticBinding::Parameter(p_b.clone()));
    original.nodes.insert(n_b.clone(), graph_node.into());
    let mut render_node = renderer("voice", "out");
    render_node.sequence = Some(typed(TypedLiteral::SequenceRef(
        "sequence".parse().unwrap(),
    )));
    render_node.repeat = StaticBinding::Parameter(p_a.clone());
    render_node.voice.arguments.insert(
        "voice_gain".parse().unwrap(),
        StaticBinding::NoteField(NoteField::Amplitude),
    );
    render_node
        .voice
        .inputs
        .insert("voice_input".parse().unwrap(), node_output("n_a", "audio"));
    original.nodes.insert(n_c.clone(), render_node.into());
    let o_a: OutputPortId = "o_a".parse().unwrap();
    let o_b: OutputPortId = "o_b".parse().unwrap();
    original.outputs.insert(
        o_a.clone(),
        OutputPortDefinition {
            port_type: PortType::Audio,
            name: None,
            description: None,
            source: Some(node_output("n_a", "audio")),
        },
    );
    original.outputs.insert(
        o_b.clone(),
        OutputPortDefinition::new(PortType::Analysis(AnalysisKind::Peaks)),
    );
    let saved = original.clone();
    assert_eq!(original, saved);

    let mut clone = original.clone();
    clone.name = Some(" clone 音\n ".to_owned());
    clone.description = None;
    assert_eq!(clone.name.as_deref(), Some(" clone 音\n "));
    assert_eq!(clone.description, None);
    assert_eq!(original.name.as_deref(), Some("original"));
    assert_eq!(original.description.as_deref(), Some("description"));

    clone
        .parameters
        .insert("added".parse().unwrap(), parameter(ParameterType::Bool));
    clone
        .parameters
        .insert(p_a.clone(), parameter(ParameterType::U32));
    assert_eq!(clone.parameters[&p_a].parameter_type, ParameterType::U32);
    assert_eq!(clone.parameters[&p_b].parameter_type, ParameterType::I32);
    assert!(clone.parameters.remove(&p_b).is_some());
    assert!(!clone.parameters.contains_key(&p_b));

    clone.inputs.insert(
        "added".parse().unwrap(),
        InputPortDefinition::new(PortType::Analysis(AnalysisKind::Levels)),
    );
    clone.inputs.get_mut(&i_a).unwrap().port_type = PortType::Audio;
    assert_eq!(
        clone.inputs[&i_a].default,
        Some(SignalBinding::Constant(typed(TypedLiteral::F64(
            FiniteF64::new(0.25).unwrap()
        ))))
    );
    assert_eq!(clone.inputs[&i_b].port_type, PortType::Audio);
    assert!(clone.inputs.remove(&i_b).is_some());
    assert!(!clone.inputs.contains_key(&i_b));

    let added_node: NodeId = "added".parse().unwrap();
    clone
        .nodes
        .insert(added_node.clone(), NodeDefinition::from(primitive("extra")));
    if let Some(NodeDefinition::Primitive(node)) = clone.nodes.get_mut(&n_a) {
        node.name = Some("edited".to_owned());
        node.parameters.insert(
            "gain".parse().unwrap(),
            typed(TypedLiteral::F64(FiniteF64::new(0.75).unwrap())),
        );
        if let Some(PrimitiveInputBinding::Multiple(bindings)) = node.inputs.get_mut("audio") {
            bindings.reverse();
        }
    }
    assert!(matches!(&clone.nodes[&n_a], NodeDefinition::Primitive(node)
        if node.name.as_deref() == Some("edited")
            && node.parameters.get("gain") == Some(&typed(TypedLiteral::F64(FiniteF64::new(0.75).unwrap())))
            && matches!(node.inputs.get("audio"), Some(PrimitiveInputBinding::Multiple(bindings)) if bindings[0] == node_output("n_c", "audio"))));
    if let Some(NodeDefinition::GraphInstance(node)) = clone.nodes.get_mut(&n_b) {
        node.name = Some("edited child".to_owned());
        node.arguments.insert(
            "x".parse().unwrap(),
            StaticBinding::NoteField(NoteField::StartFrame),
        );
        node.inputs
            .insert("input".parse().unwrap(), SignalBinding::NoteGate);
    }
    assert!(
        matches!(&clone.nodes[&n_b], NodeDefinition::GraphInstance(node)
            if node.name.as_deref() == Some("edited child")
                && node.arguments.get("x") == Some(&StaticBinding::NoteField(NoteField::StartFrame))
                && node.inputs.get("input") == Some(&SignalBinding::NoteGate))
    );
    if let Some(NodeDefinition::SequenceRenderer(node)) = clone.nodes.get_mut(&n_c) {
        node.repeat = typed(TypedLiteral::U32(4));
        node.sequence = None;
        node.output_channels = Some(typed(TypedLiteral::U32(2)));
        node.voice.graph = "voice2".parse().unwrap();
        node.voice.output = "out2".parse().unwrap();
        node.voice.arguments.insert(
            "extra".parse().unwrap(),
            StaticBinding::Parameter("outer".parse().unwrap()),
        );
        node.voice
            .inputs
            .insert("extra".parse().unwrap(), SignalBinding::NoteGate);
    }
    assert!(
        matches!(&clone.nodes[&n_c], NodeDefinition::SequenceRenderer(node)
        if node.repeat == typed(TypedLiteral::U32(4)) && node.sequence.is_none()
            && node.output_channels == Some(typed(TypedLiteral::U32(2)))
            && node.voice.graph.as_str() == "voice2" && node.voice.output.as_str() == "out2"
            && node.voice.arguments.get("extra") == Some(&StaticBinding::Parameter("outer".parse().unwrap()))
            && node.voice.inputs.get("extra") == Some(&SignalBinding::NoteGate)
            && node.voice.arguments.get("voice_gain") == Some(&StaticBinding::NoteField(NoteField::Amplitude)))
    );
    assert!(clone.nodes.remove(&n_b).is_some());
    assert!(!clone.nodes.contains_key(&n_b));
    let old_node = clone
        .nodes
        .insert(
            n_a.clone(),
            NodeDefinition::from(instance("replacement_graph")),
        )
        .unwrap();
    assert!(matches!(old_node, NodeDefinition::Primitive(node)
        if node.name.as_deref() == Some("edited")
            && node.parameters.get("gain") == Some(&typed(TypedLiteral::F64(FiniteF64::new(0.75).unwrap())))));
    assert!(
        matches!(&clone.nodes[&n_a], NodeDefinition::GraphInstance(node) if node.graph.as_str() == "replacement_graph")
    );
    assert_eq!(clone.nodes[&n_a].name(), None);
    assert!(
        matches!(&clone.nodes[&n_c], NodeDefinition::SequenceRenderer(node)
        if node.voice.inputs.get("voice_input") == Some(&node_output("n_a", "audio")))
    );

    clone.outputs.insert(
        "added".parse().unwrap(),
        OutputPortDefinition::new(PortType::Control),
    );
    clone.outputs.get_mut(&o_a).unwrap().source = None;
    assert_eq!(clone.outputs[&o_a].source, None);
    assert_eq!(
        clone.outputs[&o_b].port_type,
        PortType::Analysis(AnalysisKind::Peaks)
    );
    assert!(clone.outputs.remove(&o_b).is_some());
    assert!(!clone.outputs.contains_key(&o_b));

    assert_eq!(original, saved);
    assert!(original.parameters.contains_key(&p_b));
    assert!(original.inputs.contains_key(&i_b));
    assert!(original.nodes.contains_key(&n_b));
    assert!(original.outputs.contains_key(&o_b));
    assert!(
        matches!(&original.nodes[&n_a], NodeDefinition::Primitive(node)
        if matches!(node.inputs.get("audio"), Some(PrimitiveInputBinding::Multiple(bindings)) if bindings[0] == node_output("n_b", "audio")))
    );
    if let NodeDefinition::SequenceRenderer(node) = &original.nodes[&n_c] {
        assert_eq!(node.repeat, StaticBinding::Parameter(p_a.clone()));
        assert_eq!(
            node.sequence,
            Some(typed(TypedLiteral::SequenceRef(
                "sequence".parse().unwrap()
            )))
        );
        assert_eq!(node.voice.graph.as_str(), "voice");
        assert_eq!(node.voice.output.as_str(), "out");
        assert_eq!(
            node.voice.inputs.get("voice_input"),
            Some(&node_output("n_a", "audio"))
        );
    } else {
        panic!("expected original Sequence Renderer");
    }
}

#[test]
fn equality_covers_every_field_and_all_map_order_and_value_contracts() {
    let base = GraphDefinition::new();
    let mut changed = base.clone();
    changed.name = Some(String::new());
    assert_ne!(base, changed);
    let mut changed = base.clone();
    changed.description = Some(" ".to_owned());
    assert_ne!(base, changed);
    let mut changed = base.clone();
    changed
        .parameters
        .insert("p".parse().unwrap(), parameter(ParameterType::F64));
    assert_ne!(base, changed);
    let mut changed = base.clone();
    changed.inputs.insert(
        "i".parse().unwrap(),
        InputPortDefinition::new(PortType::Audio),
    );
    assert_ne!(base, changed);
    let mut changed = base.clone();
    changed
        .nodes
        .insert("n".parse().unwrap(), NodeDefinition::from(primitive("op")));
    assert_ne!(base, changed);
    let mut changed = base.clone();
    changed.outputs.insert(
        "o".parse().unwrap(),
        OutputPortDefinition::new(PortType::Audio),
    );
    assert_ne!(base, changed);

    let mut left = GraphDefinition::new();
    let mut right = GraphDefinition::new();
    for key in ["a", "b"] {
        left.parameters
            .insert(key.parse().unwrap(), parameter(ParameterType::F64));
    }
    for key in ["b", "a"] {
        right
            .parameters
            .insert(key.parse().unwrap(), parameter(ParameterType::F64));
    }
    for key in ["a", "b"] {
        left.inputs.insert(
            key.parse().unwrap(),
            InputPortDefinition::new(PortType::Audio),
        );
    }
    for key in ["b", "a"] {
        right.inputs.insert(
            key.parse().unwrap(),
            InputPortDefinition::new(PortType::Audio),
        );
    }
    for key in ["a", "b"] {
        left.nodes
            .insert(key.parse().unwrap(), NodeDefinition::from(primitive("op")));
    }
    for key in ["b", "a"] {
        right
            .nodes
            .insert(key.parse().unwrap(), NodeDefinition::from(primitive("op")));
    }
    for key in ["a", "b"] {
        left.outputs.insert(
            key.parse().unwrap(),
            OutputPortDefinition::new(PortType::Audio),
        );
    }
    for key in ["b", "a"] {
        right.outputs.insert(
            key.parse().unwrap(),
            OutputPortDefinition::new(PortType::Audio),
        );
    }
    assert_eq!(left, right);

    let mut key_diff = left.clone();
    let value = key_diff
        .parameters
        .remove(&"a".parse::<ParameterId>().unwrap())
        .unwrap();
    key_diff.parameters.insert("c".parse().unwrap(), value);
    assert_ne!(left, key_diff);
    let mut value_diff = left.clone();
    value_diff
        .parameters
        .insert("a".parse().unwrap(), parameter(ParameterType::I32));
    assert_ne!(left, value_diff);
    let mut count_diff = left.clone();
    count_diff
        .parameters
        .remove(&"b".parse::<ParameterId>().unwrap());
    assert_ne!(left, count_diff);
    let mut input_diff = left.clone();
    input_diff
        .inputs
        .get_mut(&"a".parse::<InputPortId>().unwrap())
        .unwrap()
        .port_type = PortType::Control;
    assert_ne!(left, input_diff);
    let mut input_key_diff = left.clone();
    let moved_input = input_key_diff
        .inputs
        .remove(&"a".parse::<InputPortId>().unwrap())
        .unwrap();
    input_key_diff
        .inputs
        .insert("c".parse().unwrap(), moved_input);
    assert_ne!(left, input_key_diff);
    let mut input_count_diff = left.clone();
    input_count_diff
        .inputs
        .remove(&"b".parse::<InputPortId>().unwrap());
    assert_ne!(left, input_count_diff);
    let mut node_diff = left.clone();
    node_diff.nodes.insert(
        "a".parse().unwrap(),
        NodeDefinition::from(instance("child")),
    );
    assert_ne!(left, node_diff);
    let mut node_key_diff = left.clone();
    let moved_node = node_key_diff
        .nodes
        .remove(&"a".parse::<NodeId>().unwrap())
        .unwrap();
    node_key_diff.nodes.insert("c".parse().unwrap(), moved_node);
    assert_ne!(left, node_key_diff);
    let mut node_count_diff = left.clone();
    node_count_diff
        .nodes
        .remove(&"b".parse::<NodeId>().unwrap());
    assert_ne!(left, node_count_diff);
    let mut output_diff = left.clone();
    output_diff
        .outputs
        .get_mut(&"a".parse::<OutputPortId>().unwrap())
        .unwrap()
        .source = Some(SignalBinding::GraphInput("in".parse().unwrap()));
    assert_ne!(left, output_diff);
    let mut output_key_diff = left.clone();
    let moved_output = output_key_diff
        .outputs
        .remove(&"a".parse::<OutputPortId>().unwrap())
        .unwrap();
    output_key_diff
        .outputs
        .insert("c".parse().unwrap(), moved_output);
    assert_ne!(left, output_key_diff);
    let mut output_count_diff = left.clone();
    output_count_diff
        .outputs
        .remove(&"b".parse::<OutputPortId>().unwrap());
    assert_ne!(left, output_count_diff);

    let mut single = GraphDefinition::new();
    let mut multiple = GraphDefinition::new();
    let a = node_output("a", "audio");
    let b = node_output("b", "audio");
    let mut one = primitive("op");
    one.inputs.insert(
        "in".parse().unwrap(),
        PrimitiveInputBinding::Single(a.clone()),
    );
    let mut many = primitive("op");
    many.inputs.insert(
        "in".parse().unwrap(),
        PrimitiveInputBinding::Multiple(vec![a.clone()]),
    );
    single.nodes.insert("n".parse().unwrap(), one.into());
    multiple.nodes.insert("n".parse().unwrap(), many.into());
    assert_ne!(single, multiple);
    let mut ordered_a = primitive("op");
    ordered_a.inputs.insert(
        "in".parse().unwrap(),
        PrimitiveInputBinding::Multiple(vec![a.clone(), b.clone(), a.clone()]),
    );
    let mut ordered_b = primitive("op");
    ordered_b.inputs.insert(
        "in".parse().unwrap(),
        PrimitiveInputBinding::Multiple(vec![b, a.clone(), a]),
    );
    let mut graph_a = GraphDefinition::new();
    graph_a.nodes.insert("n".parse().unwrap(), ordered_a.into());
    let mut graph_b = GraphDefinition::new();
    graph_b.nodes.insert("n".parse().unwrap(), ordered_b.into());
    assert_ne!(graph_a, graph_b);

    let mut renderer_none = GraphDefinition::new();
    renderer_none.nodes.insert(
        "renderer".parse().unwrap(),
        NodeDefinition::from(renderer("voice", "audio")),
    );
    let mut renderer_sequence = GraphDefinition::new();
    let mut renderer_with_sequence = renderer("voice", "audio");
    renderer_with_sequence.sequence = Some(typed(TypedLiteral::SequenceRef(
        "sequence".parse().unwrap(),
    )));
    renderer_sequence.nodes.insert(
        "renderer".parse().unwrap(),
        NodeDefinition::from(renderer_with_sequence),
    );
    assert_ne!(renderer_none, renderer_sequence);
    let mut renderer_voice_binding = GraphDefinition::new();
    let mut renderer_with_voice_binding = renderer("voice", "audio");
    renderer_with_voice_binding.voice.arguments.insert(
        "gain".parse().unwrap(),
        StaticBinding::NoteField(NoteField::Amplitude),
    );
    renderer_voice_binding.nodes.insert(
        "renderer".parse().unwrap(),
        NodeDefinition::from(renderer_with_voice_binding),
    );
    assert_ne!(renderer_none, renderer_voice_binding);

    let id_a: GraphId = "same_content_a".parse().unwrap();
    let id_b: GraphId = "same_content_b".parse().unwrap();
    let def_a = GraphDefinition::new();
    let def_b = GraphDefinition::new();
    assert_eq!(def_a, def_b);
    assert_ne!(id_a, id_b);
    let mut map_a = BTreeMap::new();
    map_a.insert(id_a.clone(), def_a.clone());
    map_a.insert(id_b.clone(), def_b.clone());
    let mut map_b = BTreeMap::new();
    map_b.insert(id_b.clone(), def_b);
    map_b.insert(id_a.clone(), def_a);
    assert_eq!(map_a, map_b);
    map_b.remove(&id_a);
    assert_ne!(map_a, map_b);
    map_b.insert("different_key".parse().unwrap(), GraphDefinition::new());
    assert_ne!(map_a, map_b);
}
