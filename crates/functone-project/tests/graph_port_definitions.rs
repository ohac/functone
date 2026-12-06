use functone_project::FiniteF64;
use functone_project::model::{
    AnalysisKind, InputPortDefinition, InputPortId, LiteralValue, NodeOutputRef,
    OutputPortDefinition, OutputPortId, ParameterId, PortType, SignalBinding, StaticBinding,
    TypedLiteral,
};
use std::collections::BTreeMap;

fn f64_constant(value: f64) -> SignalBinding {
    SignalBinding::Constant(StaticBinding::Literal(LiteralValue::Typed(
        TypedLiteral::F64(FiniteF64::new(value).unwrap()),
    )))
}

#[test]
fn graph_port_constructors_metadata_and_equality_preserve_values() {
    for port_type in PortType::ALL {
        let input = InputPortDefinition::new(port_type);
        assert_eq!(input.port_type, port_type);
        assert_eq!(input.name, None);
        assert_eq!(input.description, None);
        assert_eq!(input.default, None);

        let output = OutputPortDefinition::new(port_type);
        assert_eq!(output.port_type, port_type);
        assert_eq!(output.name, None);
        assert_eq!(output.description, None);
        assert_eq!(output.source, None);
    }

    let input = InputPortDefinition::new(PortType::Control);
    assert_ne!(input, InputPortDefinition::new(PortType::Audio));
    for input in [
        InputPortDefinition {
            name: Some(String::new()),
            ..input.clone()
        },
        InputPortDefinition {
            description: Some(String::new()),
            ..input.clone()
        },
        InputPortDefinition {
            name: Some("入力".to_owned()),
            description: Some("line one\nline two ".to_owned()),
            ..input.clone()
        },
    ] {
        assert_ne!(input, InputPortDefinition::new(PortType::Control));
    }
    assert_ne!(
        InputPortDefinition::new(PortType::Control),
        InputPortDefinition {
            name: Some(String::new()),
            ..InputPortDefinition::new(PortType::Control)
        }
    );
    assert_ne!(
        InputPortDefinition::new(PortType::Control),
        InputPortDefinition {
            description: Some(String::new()),
            ..InputPortDefinition::new(PortType::Control)
        }
    );

    let output = OutputPortDefinition::new(PortType::Audio);
    assert_ne!(
        output,
        OutputPortDefinition {
            name: Some(String::new()),
            ..OutputPortDefinition::new(PortType::Audio)
        }
    );
    assert_ne!(
        OutputPortDefinition::new(PortType::Audio),
        OutputPortDefinition {
            description: Some(String::new()),
            ..OutputPortDefinition::new(PortType::Audio)
        }
    );
    assert_ne!(
        OutputPortDefinition::new(PortType::Analysis(AnalysisKind::Peaks)),
        OutputPortDefinition::new(PortType::Analysis(AnalysisKind::Levels))
    );
}

#[test]
fn graph_input_defaults_retain_binding_forms_and_edits() {
    let zero = f64_constant(0.0);
    let negative_zero = f64_constant(-0.0);
    let parameter = SignalBinding::Constant(StaticBinding::Parameter(
        "missing_parameter".parse::<ParameterId>().unwrap(),
    ));
    let note_field = SignalBinding::Constant(StaticBinding::NoteField(
        functone_project::model::NoteField::Amplitude,
    ));
    let wrong_literal = SignalBinding::Constant(StaticBinding::Literal(LiteralValue::Typed(
        TypedLiteral::I32(3),
    )));
    let bindings = [
        zero.clone(),
        negative_zero.clone(),
        parameter.clone(),
        note_field.clone(),
        wrong_literal.clone(),
        SignalBinding::GraphInput("missing_input".parse().unwrap()),
        SignalBinding::NodeOutput(NodeOutputRef {
            node: "missing_node".parse().unwrap(),
            port: "missing_output".parse().unwrap(),
        }),
        SignalBinding::NoteGate,
    ];

    let absent = InputPortDefinition::new(PortType::Control);
    for binding in &bindings {
        assert_ne!(absent.default.as_ref(), Some(binding));
        let definition = InputPortDefinition {
            default: Some(binding.clone()),
            ..InputPortDefinition::new(PortType::Control)
        };
        assert_eq!(definition.default.as_ref(), Some(binding));
        assert_ne!(definition, InputPortDefinition::new(PortType::Control));
    }
    assert_ne!(zero, negative_zero);

    let mut audio_default = InputPortDefinition {
        default: Some(f64_constant(1.25)),
        ..InputPortDefinition::new(PortType::Audio)
    };
    assert_eq!(audio_default.port_type, PortType::Audio);
    assert_eq!(audio_default.default, Some(f64_constant(1.25)));
    audio_default.port_type = PortType::Analysis(AnalysisKind::Spectrum);
    assert_eq!(audio_default.default, Some(f64_constant(1.25)));

    let original = InputPortDefinition {
        name: Some("gain".to_owned()),
        description: Some("authored".to_owned()),
        default: Some(zero.clone()),
        ..InputPortDefinition::new(PortType::Control)
    };
    let mut edited = original.clone();
    edited.port_type = PortType::Audio;
    edited.name.as_mut().unwrap().push_str(" edited");
    edited.description = Some("changed".to_owned());
    edited.default = Some(negative_zero.clone());
    assert_eq!(edited.port_type, PortType::Audio);
    assert_eq!(edited.name.as_deref(), Some("gain edited"));
    assert_eq!(edited.description.as_deref(), Some("changed"));
    assert_eq!(edited.default, Some(negative_zero));
    assert_eq!(original.port_type, PortType::Control);
    assert_eq!(original.name.as_deref(), Some("gain"));
    assert_eq!(original.description.as_deref(), Some("authored"));
    assert_eq!(original.default, Some(zero));
    assert_ne!(edited, original);

    edited.default = None;
    assert_eq!(edited.default, None);
    assert_eq!(original.default, Some(f64_constant(0.0)));
}

#[test]
fn graph_output_sources_clone_equality_and_external_ids_are_independent() {
    let unresolved_node = SignalBinding::NodeOutput(NodeOutputRef {
        node: "missing_node".parse().unwrap(),
        port: "missing_output".parse().unwrap(),
    });
    let unresolved_input = SignalBinding::GraphInput("missing_input".parse().unwrap());
    let sources = [
        unresolved_node.clone(),
        unresolved_input.clone(),
        f64_constant(0.75),
        SignalBinding::NoteGate,
    ];

    let output = OutputPortDefinition::new(PortType::Audio);
    for source in &sources {
        let definition = OutputPortDefinition {
            source: Some(source.clone()),
            ..OutputPortDefinition::new(PortType::Audio)
        };
        assert_eq!(definition.source.as_ref(), Some(source));
        assert_ne!(definition, output);
    }
    assert_eq!(output.source, None);
    assert_ne!(
        output,
        OutputPortDefinition {
            source: Some(unresolved_node.clone()),
            ..OutputPortDefinition::new(PortType::Audio)
        }
    );

    let named = OutputPortDefinition {
        name: Some("main".to_owned()),
        description: Some("primary output".to_owned()),
        source: Some(unresolved_node.clone()),
        ..OutputPortDefinition::new(PortType::Audio)
    };
    assert_ne!(
        named,
        OutputPortDefinition {
            port_type: PortType::Control,
            ..named.clone()
        }
    );
    assert_ne!(
        named,
        OutputPortDefinition {
            name: Some("other".to_owned()),
            ..named.clone()
        }
    );
    assert_ne!(
        named,
        OutputPortDefinition {
            description: Some("other".to_owned()),
            ..named.clone()
        }
    );
    assert_ne!(
        named,
        OutputPortDefinition {
            source: Some(unresolved_input.clone()),
            ..named.clone()
        }
    );

    let mut edited = named.clone();
    if let Some(SignalBinding::NodeOutput(reference)) = &mut edited.source {
        reference.node = "edited_node".parse().unwrap();
        reference.port = "edited_port".parse().unwrap();
    }
    edited.port_type = PortType::Analysis(AnalysisKind::Peaks);
    edited.name.as_mut().unwrap().push_str(" edited");
    edited.description = None;
    assert!(matches!(
        edited.source,
        Some(SignalBinding::NodeOutput(NodeOutputRef { ref node, ref port }))
            if node.as_str() == "edited_node" && port.as_str() == "edited_port"
    ));
    assert_eq!(edited.port_type, PortType::Analysis(AnalysisKind::Peaks));
    assert_eq!(edited.name.as_deref(), Some("main edited"));
    assert_eq!(edited.description, None);
    assert_eq!(named.port_type, PortType::Audio);
    assert_eq!(named.name.as_deref(), Some("main"));
    assert_eq!(named.description.as_deref(), Some("primary output"));
    assert_eq!(named.source, Some(unresolved_node.clone()));
    edited.source = None;
    assert_eq!(edited.source, None);
    assert_eq!(named.source, Some(unresolved_node.clone()));

    let input_id: InputPortId = "input".parse().unwrap();
    let output_id: OutputPortId = "output".parse().unwrap();
    let mut inputs = BTreeMap::new();
    let mut outputs = BTreeMap::new();
    inputs.insert(
        input_id.clone(),
        InputPortDefinition::new(PortType::Control),
    );
    outputs.insert(
        output_id.clone(),
        OutputPortDefinition::new(PortType::Audio),
    );
    assert_eq!(inputs.len(), 1);
    assert_eq!(outputs.len(), 1);
    assert!(inputs.contains_key(&input_id));
    assert!(outputs.contains_key(&output_id));

    let same_input = InputPortDefinition::new(PortType::Control);
    inputs.insert("alias".parse().unwrap(), same_input.clone());
    assert_eq!(inputs.get("input"), Some(&same_input));
    assert_eq!(inputs.get("alias"), Some(&same_input));
    inputs.get_mut(&input_id).unwrap().name = Some("edited input".to_owned());
    assert_eq!(
        inputs.get("input").unwrap().name.as_deref(),
        Some("edited input")
    );
    assert!(inputs.contains_key(&input_id));

    let reference = SignalBinding::GraphInput(input_id.clone());
    assert_eq!(reference, SignalBinding::GraphInput(input_id.clone()));
    inputs.remove(&input_id);
    assert!(!inputs.contains_key(&input_id));
    assert_eq!(reference, SignalBinding::GraphInput(input_id));
    let output_reference = SignalBinding::NodeOutput(NodeOutputRef {
        node: "node".parse().unwrap(),
        port: output_id.clone(),
    });
    outputs.get_mut(&output_id).unwrap().description = Some("edited output".to_owned());
    assert!(outputs.contains_key(&output_id));
    assert_eq!(
        output_reference,
        SignalBinding::NodeOutput(NodeOutputRef {
            node: "node".parse().unwrap(),
            port: output_id.clone(),
        })
    );
    outputs.remove(&output_id);
    assert!(!outputs.contains_key(&output_id));
    assert_eq!(
        output_reference,
        SignalBinding::NodeOutput(NodeOutputRef {
            node: "node".parse().unwrap(),
            port: output_id,
        })
    );
}
