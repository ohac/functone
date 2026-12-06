use functone_project::FiniteF64;
use functone_project::model::{
    GraphId, InputPortId, LiteralValue, NodeId, NodeOutputRef, NoteField, OutputPortId,
    ParameterId, ParameterType, SignalBinding, StaticBinding, TypedLiteral, VoiceDefinition,
};
use std::collections::BTreeMap;

fn f64_literal(value: f64) -> StaticBinding {
    StaticBinding::Literal(LiteralValue::Typed(TypedLiteral::F64(
        FiniteF64::new(value).unwrap(),
    )))
}

fn node_output(node: &str, port: &str) -> SignalBinding {
    SignalBinding::NodeOutput(NodeOutputRef {
        node: node.parse::<NodeId>().unwrap(),
        port: port.parse::<OutputPortId>().unwrap(),
    })
}

fn voice_base() -> VoiceDefinition {
    let mut arguments = BTreeMap::new();
    arguments.insert(
        "voice_gain".parse().unwrap(),
        StaticBinding::Parameter("master_gain".parse::<ParameterId>().unwrap()),
    );
    arguments.insert("voice_mode".parse().unwrap(), f64_literal(0.75));
    arguments.insert(
        "voice_frequency".parse().unwrap(),
        StaticBinding::NoteField(NoteField::FrequencyHz),
    );

    let mut inputs = BTreeMap::new();
    inputs.insert(
        "frequency".parse().unwrap(),
        SignalBinding::Constant(StaticBinding::NoteField(NoteField::FrequencyHz)),
    );
    inputs.insert("gate".parse().unwrap(), SignalBinding::NoteGate);
    inputs.insert(
        "audio".parse().unwrap(),
        node_output("parent_source", "audio_out"),
    );
    inputs.insert(
        "control".parse().unwrap(),
        SignalBinding::GraphInput("parent_control".parse().unwrap()),
    );

    VoiceDefinition {
        graph: "voice_graph".parse().unwrap(),
        output: "voice_audio".parse().unwrap(),
        arguments,
        inputs,
    }
}

#[test]
fn voice_constructor_keeps_required_unresolved_ids_and_exact_public_map_types() {
    let graph: GraphId = "unresolved_voice_graph".parse().unwrap();
    let output: OutputPortId = "unresolved_voice_output".parse().unwrap();
    let voice = VoiceDefinition::new(graph.clone(), output.clone());

    assert_eq!(voice.graph, graph);
    assert_eq!(voice.output, output);
    assert!(voice.arguments.is_empty());
    assert!(voice.inputs.is_empty());

    let arguments: &BTreeMap<ParameterId, StaticBinding> = &voice.arguments;
    let inputs: &BTreeMap<InputPortId, SignalBinding> = &voice.inputs;
    assert!(arguments.is_empty());
    assert!(inputs.is_empty());
}

#[test]
fn voice_arguments_retain_note_fields_and_parent_scope_bindings() {
    let mut voice = VoiceDefinition::new(
        "voice_graph".parse().unwrap(),
        "selected_output".parse().unwrap(),
    );
    let fields = [
        (
            "voice_frequency",
            NoteField::FrequencyHz,
            ParameterType::F64,
        ),
        ("voice_amplitude", NoteField::Amplitude, ParameterType::F64),
        (
            "voice_duration",
            NoteField::DurationFrames,
            ParameterType::FrameCount,
        ),
        (
            "voice_gate_frames",
            NoteField::GateFrames,
            ParameterType::FrameCount,
        ),
        (
            "voice_start",
            NoteField::StartFrame,
            ParameterType::FramePosition,
        ),
    ];

    for (destination, field, expected_type) in fields {
        voice.arguments.insert(
            destination.parse().unwrap(),
            StaticBinding::NoteField(field),
        );
        assert_eq!(field.parameter_type(), expected_type);
        assert_eq!(
            voice.arguments.get(destination),
            Some(&StaticBinding::NoteField(field))
        );
    }

    let destination: ParameterId = "voice_frequency".parse().unwrap();
    let parent_reference: ParameterId = "master_frequency".parse().unwrap();
    assert_ne!(destination, parent_reference);
    voice.arguments.insert(
        destination.clone(),
        StaticBinding::Parameter(parent_reference.clone()),
    );
    assert_eq!(
        voice.arguments.get(&destination),
        Some(&StaticBinding::Parameter(parent_reference.clone()))
    );
    assert_ne!(destination, parent_reference);
    assert_eq!(
        voice.arguments.get("voice_amplitude"),
        Some(&StaticBinding::NoteField(NoteField::Amplitude))
    );
    assert_eq!(
        voice.arguments.get("voice_duration"),
        Some(&StaticBinding::NoteField(NoteField::DurationFrames))
    );
    assert_eq!(
        voice.arguments.get("voice_gate_frames"),
        Some(&StaticBinding::NoteField(NoteField::GateFrames))
    );
    assert_eq!(
        voice.arguments.get("voice_start"),
        Some(&StaticBinding::NoteField(NoteField::StartFrame))
    );
    voice
        .arguments
        .insert("voice_literal".parse().unwrap(), f64_literal(0.5));
    assert_eq!(
        voice.arguments.get("voice_literal"),
        Some(&f64_literal(0.5))
    );
}

#[test]
fn voice_inputs_retain_allowed_and_contextually_disallowed_signal_forms() {
    let mut voice = voice_base();
    voice.inputs.insert(
        "amplitude".parse().unwrap(),
        SignalBinding::Constant(StaticBinding::NoteField(NoteField::Amplitude)),
    );
    assert_eq!(
        voice.inputs.get("frequency"),
        Some(&SignalBinding::Constant(StaticBinding::NoteField(
            NoteField::FrequencyHz
        )))
    );
    assert_eq!(
        voice.inputs.get("amplitude"),
        Some(&SignalBinding::Constant(StaticBinding::NoteField(
            NoteField::Amplitude
        )))
    );
    assert_eq!(voice.inputs.get("gate"), Some(&SignalBinding::NoteGate));

    for (destination, field) in [
        ("duration", NoteField::DurationFrames),
        ("gate_count", NoteField::GateFrames),
        ("start", NoteField::StartFrame),
    ] {
        let binding = SignalBinding::Constant(StaticBinding::NoteField(field));
        voice
            .inputs
            .insert(destination.parse().unwrap(), binding.clone());
        assert_eq!(voice.inputs.get(destination), Some(&binding));
    }

    let unresolved_node = node_output("missing_parent_node", "missing_port");
    voice.inputs.insert(
        "unresolved_output".parse().unwrap(),
        unresolved_node.clone(),
    );
    let unresolved_graph_input = SignalBinding::GraphInput("missing_parent_input".parse().unwrap());
    voice.inputs.insert(
        "unresolved_input".parse().unwrap(),
        unresolved_graph_input.clone(),
    );
    let constant_parameter = SignalBinding::Constant(StaticBinding::Parameter(
        "missing_parent_parameter".parse().unwrap(),
    ));
    voice.inputs.insert(
        "constant_parameter".parse().unwrap(),
        constant_parameter.clone(),
    );

    assert_eq!(
        voice.inputs.get("audio"),
        Some(&node_output("parent_source", "audio_out"))
    );
    assert_eq!(
        voice.inputs.get("control"),
        Some(&SignalBinding::GraphInput(
            "parent_control".parse().unwrap()
        ))
    );
    let voice_input_destination: InputPortId = "control".parse().unwrap();
    let parent_graph_input: InputPortId = "parent_control".parse().unwrap();
    assert_ne!(voice_input_destination, parent_graph_input);
    assert_eq!(
        voice.inputs.get("unresolved_output"),
        Some(&unresolved_node)
    );
    assert_eq!(
        voice.inputs.get("unresolved_input"),
        Some(&unresolved_graph_input)
    );
    assert_eq!(
        voice.inputs.get("constant_parameter"),
        Some(&constant_parameter)
    );

    if let Some(SignalBinding::NodeOutput(reference)) = voice.inputs.get("unresolved_output") {
        assert_eq!(reference.node.as_str(), "missing_parent_node");
        assert_eq!(reference.port.as_str(), "missing_port");
    } else {
        panic!("unresolved Node Output reference should be retained");
    }
}

#[test]
fn voice_clone_edits_are_independent_and_graph_or_output_changes_keep_bindings() {
    let original = voice_base();
    let mut edited = original.clone();
    assert_eq!(edited, original);

    edited.graph = "replacement_graph".parse().unwrap();
    assert_eq!(edited.graph.as_str(), "replacement_graph");
    assert_eq!(edited.output.as_str(), "voice_audio");
    assert_eq!(edited.arguments, original.arguments);
    assert_eq!(edited.inputs, original.inputs);

    edited.output = "replacement_output".parse().unwrap();
    assert_eq!(edited.output.as_str(), "replacement_output");
    assert_eq!(edited.graph.as_str(), "replacement_graph");
    assert_eq!(edited.arguments, original.arguments);
    assert_eq!(edited.inputs, original.inputs);

    edited
        .arguments
        .insert("voice_gain".parse().unwrap(), f64_literal(0.25));
    assert_eq!(edited.arguments.get("voice_gain"), Some(&f64_literal(0.25)));
    edited.arguments.insert(
        "new_argument".parse().unwrap(),
        StaticBinding::NoteField(NoteField::StartFrame),
    );
    assert_eq!(
        edited.arguments.get("new_argument"),
        Some(&StaticBinding::NoteField(NoteField::StartFrame))
    );
    assert!(edited.arguments.remove("voice_mode").is_some());
    assert!(!edited.arguments.contains_key("voice_mode"));

    edited.inputs.insert(
        "gate".parse().unwrap(),
        node_output("replacement_node", "replacement_port"),
    );
    assert_eq!(
        edited.inputs.get("gate"),
        Some(&node_output("replacement_node", "replacement_port"))
    );
    edited
        .inputs
        .insert("new_input".parse().unwrap(), SignalBinding::NoteGate);
    assert_eq!(
        edited.inputs.get("new_input"),
        Some(&SignalBinding::NoteGate)
    );
    assert!(edited.inputs.remove("audio").is_some());
    assert!(!edited.inputs.contains_key("audio"));
    assert_eq!(
        edited.inputs.get("frequency"),
        original.inputs.get("frequency")
    );

    assert_eq!(original.graph.as_str(), "voice_graph");
    assert_eq!(original.output.as_str(), "voice_audio");
    assert_eq!(
        original.arguments.get("voice_gain"),
        Some(&StaticBinding::Parameter("master_gain".parse().unwrap()))
    );
    assert_eq!(
        original.arguments.get("voice_mode"),
        Some(&f64_literal(0.75))
    );
    assert_eq!(
        original.arguments.get("voice_frequency"),
        Some(&StaticBinding::NoteField(NoteField::FrequencyHz))
    );
    assert_eq!(original.inputs.get("gate"), Some(&SignalBinding::NoteGate));
    assert_eq!(
        original.inputs.get("audio"),
        Some(&node_output("parent_source", "audio_out"))
    );
    assert_eq!(
        original.inputs.get("frequency"),
        Some(&SignalBinding::Constant(StaticBinding::NoteField(
            NoteField::FrequencyHz
        )))
    );
    assert_eq!(original.arguments.len(), 3);
    assert_eq!(original.inputs.len(), 4);
    assert_ne!(edited, original);
}

#[test]
fn voice_equality_compares_each_field_and_map_contents_but_not_map_order() {
    let base = voice_base();
    let different_graph = VoiceDefinition {
        graph: "another_graph".parse().unwrap(),
        ..base.clone()
    };
    let different_output = VoiceDefinition {
        output: "another_output".parse().unwrap(),
        ..base.clone()
    };
    let mut different_arguments = base.clone();
    different_arguments
        .arguments
        .insert("voice_mode".parse().unwrap(), f64_literal(0.5));
    let mut different_inputs = base.clone();
    different_inputs
        .inputs
        .insert("gate".parse().unwrap(), node_output("parent_node", "gate"));
    assert_ne!(base, different_graph);
    assert_ne!(base, different_output);
    assert_ne!(base, different_arguments);
    assert_ne!(base, different_inputs);

    let mut arguments_forward = BTreeMap::new();
    arguments_forward.insert("a".parse().unwrap(), f64_literal(0.1));
    arguments_forward.insert(
        "b".parse().unwrap(),
        StaticBinding::NoteField(NoteField::Amplitude),
    );
    let mut arguments_reverse = BTreeMap::new();
    arguments_reverse.insert(
        "b".parse().unwrap(),
        StaticBinding::NoteField(NoteField::Amplitude),
    );
    arguments_reverse.insert("a".parse().unwrap(), f64_literal(0.1));

    let mut inputs_forward = BTreeMap::new();
    inputs_forward.insert("a".parse().unwrap(), SignalBinding::NoteGate);
    inputs_forward.insert(
        "b".parse().unwrap(),
        SignalBinding::Constant(StaticBinding::NoteField(NoteField::FrequencyHz)),
    );
    let mut inputs_reverse = BTreeMap::new();
    inputs_reverse.insert(
        "b".parse().unwrap(),
        SignalBinding::Constant(StaticBinding::NoteField(NoteField::FrequencyHz)),
    );
    inputs_reverse.insert("a".parse().unwrap(), SignalBinding::NoteGate);
    let forward = VoiceDefinition {
        arguments: arguments_forward,
        inputs: inputs_forward,
        ..base.clone()
    };
    let reverse = VoiceDefinition {
        arguments: arguments_reverse,
        inputs: inputs_reverse,
        ..base.clone()
    };
    assert_eq!(forward, reverse);

    let mut different_argument_key = forward.clone();
    different_argument_key.arguments.remove("a");
    different_argument_key
        .arguments
        .insert("other".parse().unwrap(), f64_literal(0.1));
    assert_ne!(forward, different_argument_key);
    let mut different_input_key = forward.clone();
    different_input_key.inputs.remove("a");
    different_input_key
        .inputs
        .insert("other".parse().unwrap(), SignalBinding::NoteGate);
    assert_ne!(forward, different_input_key);
    let mut shorter_arguments = forward.clone();
    shorter_arguments.arguments.remove("a");
    assert_ne!(forward, shorter_arguments);
    let mut shorter_inputs = forward.clone();
    shorter_inputs.inputs.remove("a");
    assert_ne!(forward, shorter_inputs);

    let mut other_note_field = forward.clone();
    other_note_field.arguments.insert(
        "b".parse().unwrap(),
        StaticBinding::NoteField(NoteField::FrequencyHz),
    );
    assert_ne!(forward, other_note_field);
    let mut literal_instead_of_note_field = forward.clone();
    literal_instead_of_note_field
        .arguments
        .insert("b".parse().unwrap(), f64_literal(0.0));
    assert_ne!(forward, literal_instead_of_note_field);
    let mut other_signal = forward.clone();
    other_signal.inputs.insert(
        "a".parse().unwrap(),
        SignalBinding::GraphInput("parent_input".parse().unwrap()),
    );
    assert_ne!(forward, other_signal);
    let mut other_constant_field = forward.clone();
    other_constant_field.inputs.insert(
        "b".parse().unwrap(),
        SignalBinding::Constant(StaticBinding::NoteField(NoteField::Amplitude)),
    );
    assert_ne!(forward, other_constant_field);
}
