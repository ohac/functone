use functone_project::FiniteF64;
use functone_project::Rational;
use functone_project::model::{
    GraphId, LiteralValue, NodeId, NodeOutputRef, NoteField, OutputPortId, ParameterId,
    ParameterType, SequenceId, SequenceRendererDefinition, SequenceRendererMode, SignalBinding,
    StaticBinding, TempoMapId, TimePosition, TuningId, TypedLiteral, VoiceDefinition,
};
use functone_project::{JsonNumberToken, RawLiteral};
use std::collections::BTreeMap;

const SETTING_NAMES: [&str; 10] = [
    "sequence",
    "placement",
    "tuning",
    "tempo_map",
    "tempo_origin",
    "transpose",
    "time_scale",
    "amplitude_scale",
    "repeat",
    "output_channels",
];

fn literal(value: TypedLiteral) -> StaticBinding {
    StaticBinding::Literal(LiteralValue::Typed(value))
}

fn f64_literal(value: f64) -> StaticBinding {
    literal(TypedLiteral::F64(FiniteF64::new(value).unwrap()))
}

fn voice_with_bindings() -> VoiceDefinition {
    let mut arguments = BTreeMap::new();
    arguments.insert(
        "voice_gain".parse().unwrap(),
        StaticBinding::Parameter("parent_gain".parse::<ParameterId>().unwrap()),
    );
    arguments.insert(
        "voice_frames".parse().unwrap(),
        StaticBinding::NoteField(NoteField::DurationFrames),
    );

    let mut inputs = BTreeMap::new();
    inputs.insert("voice_gate".parse().unwrap(), SignalBinding::NoteGate);
    inputs.insert(
        "voice_frequency".parse().unwrap(),
        SignalBinding::Constant(StaticBinding::NoteField(NoteField::FrequencyHz)),
    );

    VoiceDefinition {
        graph: "voice_graph".parse().unwrap(),
        output: "audio_out".parse().unwrap(),
        arguments,
        inputs,
    }
}

fn renderer() -> SequenceRendererDefinition {
    let mut value =
        SequenceRendererDefinition::new(SequenceRendererMode::PerNote, voice_with_bindings());
    for name in SETTING_NAMES {
        set_setting(&mut value, name, literal(literal_value_for(name)));
    }
    value
}

fn literal_value_for(name: &str) -> TypedLiteral {
    match name {
        "sequence" => TypedLiteral::SequenceRef("sequence_a".parse::<SequenceId>().unwrap()),
        "placement" => {
            TypedLiteral::TimePosition(TimePosition::Seconds(Rational::new(3, 2).unwrap()))
        }
        "tuning" => TypedLiteral::TuningRef("tuning_a".parse::<TuningId>().unwrap()),
        "tempo_map" => TypedLiteral::TempoMapRef("tempo_a".parse::<TempoMapId>().unwrap()),
        "tempo_origin" => TypedLiteral::Rational(Rational::new(3, 2).unwrap()),
        "transpose" => TypedLiteral::I64(-3),
        "time_scale" => TypedLiteral::Rational(Rational::new(3, 2).unwrap()),
        "amplitude_scale" => TypedLiteral::F64(FiniteF64::new(0.25).unwrap()),
        "repeat" => TypedLiteral::U32(2),
        "output_channels" => TypedLiteral::U32(2),
        _ => panic!("unknown renderer setting {name}"),
    }
}

fn set_setting(value: &mut SequenceRendererDefinition, name: &str, binding: StaticBinding) {
    match name {
        "sequence" => value.sequence = Some(binding),
        "placement" => value.placement = binding,
        "tuning" => value.tuning = Some(binding),
        "tempo_map" => value.tempo_map = Some(binding),
        "tempo_origin" => value.tempo_origin = Some(binding),
        "transpose" => value.transpose = binding,
        "time_scale" => value.time_scale = binding,
        "amplitude_scale" => value.amplitude_scale = binding,
        "repeat" => value.repeat = binding,
        "output_channels" => value.output_channels = Some(binding),
        _ => panic!("unknown renderer setting {name}"),
    }
}

fn setting<'a>(value: &'a SequenceRendererDefinition, name: &str) -> Option<&'a StaticBinding> {
    match name {
        "sequence" => value.sequence.as_ref(),
        "placement" => Some(&value.placement),
        "tuning" => value.tuning.as_ref(),
        "tempo_map" => value.tempo_map.as_ref(),
        "tempo_origin" => value.tempo_origin.as_ref(),
        "transpose" => Some(&value.transpose),
        "time_scale" => Some(&value.time_scale),
        "amplitude_scale" => Some(&value.amplitude_scale),
        "repeat" => Some(&value.repeat),
        "output_channels" => value.output_channels.as_ref(),
        _ => panic!("unknown renderer setting {name}"),
    }
}

fn expected_type(name: &str) -> ParameterType {
    match name {
        "sequence" => ParameterType::SequenceRef,
        "placement" => ParameterType::TimePosition,
        "tuning" => ParameterType::TuningRef,
        "tempo_map" => ParameterType::TempoMapRef,
        "tempo_origin" | "time_scale" => ParameterType::Rational,
        "transpose" => ParameterType::I64,
        "amplitude_scale" => ParameterType::F64,
        "repeat" | "output_channels" => ParameterType::U32,
        _ => panic!("unknown renderer setting {name}"),
    }
}

fn note_output(node: &str, output: &str) -> SignalBinding {
    SignalBinding::NodeOutput(NodeOutputRef {
        node: node.parse::<NodeId>().unwrap(),
        port: output.parse::<OutputPortId>().unwrap(),
    })
}

#[test]
fn mode_constructor_and_fixed_defaults_have_exact_literal_shapes() {
    let voice = voice_with_bindings();
    let value = SequenceRendererDefinition::new(SequenceRendererMode::PerNote, voice.clone());

    assert_eq!(SequenceRendererMode::PerNote.as_str(), "per_note");
    assert_eq!(value.mode, SequenceRendererMode::PerNote);
    assert_eq!(value.voice, voice);
    assert_eq!(value.name, None);
    assert_eq!(value.description, None);
    assert_eq!(value.sequence, None);
    assert_eq!(value.tuning, None);
    assert_eq!(value.tempo_map, None);
    assert_eq!(value.tempo_origin, None);
    assert_eq!(value.output_channels, None);

    assert_eq!(
        value.placement,
        literal(TypedLiteral::TimePosition(TimePosition::Frame(0)))
    );
    assert_eq!(value.transpose, literal(TypedLiteral::I64(0)));
    assert_eq!(
        value.time_scale,
        literal(TypedLiteral::Rational(Rational::new(1, 1).unwrap()))
    );
    assert_eq!(
        value.amplitude_scale,
        literal(TypedLiteral::F64(FiniteF64::new(1.0).unwrap()))
    );
    assert_eq!(value.repeat, literal(TypedLiteral::U32(1)));

    let defaults = [
        ("placement", &value.placement),
        ("transpose", &value.transpose),
        ("time_scale", &value.time_scale),
        ("amplitude_scale", &value.amplitude_scale),
        ("repeat", &value.repeat),
    ];
    for (name, binding) in defaults {
        let StaticBinding::Literal(LiteralValue::Typed(typed)) = binding else {
            panic!("{name} default must be a typed literal");
        };
        assert!(typed.matches_type(&expected_type(name)));
    }

    let mut other_voice = voice;
    other_voice.graph = "another_voice".parse::<GraphId>().unwrap();
    assert_ne!(
        value,
        SequenceRendererDefinition::new(SequenceRendererMode::PerNote, other_voice)
    );
}

#[test]
fn all_settings_retain_typed_literals_parameter_bindings_mismatches_and_note_fields() {
    let mut typed_values =
        SequenceRendererDefinition::new(SequenceRendererMode::PerNote, voice_with_bindings());
    for name in SETTING_NAMES {
        let typed = literal_value_for(name);
        assert!(typed.matches_type(&expected_type(name)), "{name}");
        set_setting(&mut typed_values, name, literal(typed.clone()));
        assert_eq!(
            setting(&typed_values, name),
            Some(&literal(typed)),
            "{name}"
        );
    }

    let mut parameter_values =
        SequenceRendererDefinition::new(SequenceRendererMode::PerNote, voice_with_bindings());
    for name in SETTING_NAMES {
        let id: ParameterId = format!("parent_{name}").parse().unwrap();
        let binding = StaticBinding::Parameter(id.clone());
        set_setting(&mut parameter_values, name, binding.clone());
        assert_eq!(setting(&parameter_values, name), Some(&binding), "{name}");
        assert_eq!(id.as_str(), format!("parent_{name}"));
    }

    let mut mismatched_values =
        SequenceRendererDefinition::new(SequenceRendererMode::PerNote, voice_with_bindings());
    for name in SETTING_NAMES {
        let wrong = TypedLiteral::Bool(true);
        assert!(!wrong.matches_type(&expected_type(name)), "{name}");
        let binding = literal(wrong);
        set_setting(&mut mismatched_values, name, binding.clone());
        assert_eq!(setting(&mismatched_values, name), Some(&binding), "{name}");
    }

    let mut note_fields =
        SequenceRendererDefinition::new(SequenceRendererMode::PerNote, voice_with_bindings());
    for name in SETTING_NAMES {
        let binding = StaticBinding::NoteField(NoteField::StartFrame);
        set_setting(&mut note_fields, name, binding.clone());
        assert_eq!(setting(&note_fields, name), Some(&binding), "{name}");
    }
    assert_eq!(
        note_fields.sequence,
        Some(StaticBinding::NoteField(NoteField::StartFrame))
    );
    assert_eq!(
        note_fields.output_channels,
        Some(StaticBinding::NoteField(NoteField::StartFrame))
    );
    assert_ne!(
        note_fields.voice.arguments.get("voice_frames"),
        setting(&note_fields, "sequence")
    );
}

#[test]
fn raw_literals_retain_storage_form_and_references_remain_unresolved_values() {
    let raw = RawLiteral::number(JsonNumberToken::new("1e0".to_owned()).unwrap()).unwrap();
    let mut value =
        SequenceRendererDefinition::new(SequenceRendererMode::PerNote, voice_with_bindings());
    value.sequence = Some(StaticBinding::Literal(LiteralValue::Raw(raw.clone())));
    value.placement = StaticBinding::Literal(LiteralValue::Raw(raw.clone()));
    assert_eq!(
        value.sequence,
        Some(StaticBinding::Literal(LiteralValue::Raw(raw.clone())))
    );
    assert_eq!(
        value.placement,
        StaticBinding::Literal(LiteralValue::Raw(raw))
    );

    value.sequence = Some(literal(TypedLiteral::SequenceRef(
        "missing_sequence".parse::<SequenceId>().unwrap(),
    )));
    value.tuning = Some(literal(TypedLiteral::TuningRef(
        "missing_tuning".parse::<TuningId>().unwrap(),
    )));
    value.tempo_map = Some(literal(TypedLiteral::TempoMapRef(
        "missing_tempo".parse::<TempoMapId>().unwrap(),
    )));
    value.placement = literal(TypedLiteral::TimePosition(TimePosition::Beat {
        tempo_map: "placement_tempo".parse().unwrap(),
        value: Rational::new(7, 4).unwrap(),
    }));

    assert_eq!(
        value.sequence,
        Some(literal(TypedLiteral::SequenceRef(
            "missing_sequence".parse().unwrap()
        )))
    );
    assert_eq!(
        value.tuning,
        Some(literal(TypedLiteral::TuningRef(
            "missing_tuning".parse().unwrap()
        )))
    );
    assert_eq!(
        value.tempo_map,
        Some(literal(TypedLiteral::TempoMapRef(
            "missing_tempo".parse().unwrap()
        )))
    );
    assert_eq!(
        value.placement,
        literal(TypedLiteral::TimePosition(TimePosition::Beat {
            tempo_map: "placement_tempo".parse().unwrap(),
            value: Rational::new(7, 4).unwrap(),
        }))
    );
}

#[test]
fn optional_settings_transitions_and_zero_values_remain_distinct() {
    let mut value =
        SequenceRendererDefinition::new(SequenceRendererMode::PerNote, voice_with_bindings());
    let some_settings = [
        "sequence",
        "tuning",
        "tempo_map",
        "tempo_origin",
        "output_channels",
    ];
    for name in some_settings {
        let first = literal(literal_value_for(name));
        set_setting(&mut value, name, first.clone());
        assert_eq!(setting(&value, name), Some(&first), "{name} literal");

        let reference: ParameterId = format!("selected_{name}").parse().unwrap();
        let second = StaticBinding::Parameter(reference);
        set_setting(&mut value, name, second.clone());
        assert_eq!(setting(&value, name), Some(&second), "{name} parameter");

        set_optional_none(&mut value, name);
        assert_eq!(setting(&value, name), None, "{name} None");
    }

    let none_channels =
        SequenceRendererDefinition::new(SequenceRendererMode::PerNote, voice_with_bindings());
    let mut zero_channels = none_channels.clone();
    zero_channels.output_channels = Some(literal(TypedLiteral::U32(0)));
    let one_channel = SequenceRendererDefinition {
        output_channels: Some(literal(TypedLiteral::U32(1))),
        ..none_channels.clone()
    };
    let two_channels = SequenceRendererDefinition {
        output_channels: Some(literal(TypedLiteral::U32(2))),
        ..none_channels.clone()
    };
    assert_eq!(none_channels.output_channels, None);
    assert_eq!(
        zero_channels.output_channels,
        Some(literal(TypedLiteral::U32(0)))
    );
    assert_eq!(
        one_channel.output_channels,
        Some(literal(TypedLiteral::U32(1)))
    );
    assert_eq!(
        two_channels.output_channels,
        Some(literal(TypedLiteral::U32(2)))
    );
    assert_ne!(none_channels, zero_channels);
    assert_ne!(zero_channels, one_channel);
    assert_ne!(one_channel, two_channels);

    let omitted_origin =
        SequenceRendererDefinition::new(SequenceRendererMode::PerNote, voice_with_bindings());
    let explicit_zero_origin = SequenceRendererDefinition {
        tempo_origin: Some(literal(TypedLiteral::Rational(Rational::zero()))),
        ..omitted_origin.clone()
    };
    assert_eq!(omitted_origin.tempo_origin, None);
    assert_eq!(
        explicit_zero_origin.tempo_origin,
        Some(literal(TypedLiteral::Rational(
            Rational::new(0, 1).unwrap()
        )))
    );
    assert_ne!(omitted_origin, explicit_zero_origin);
}

fn set_optional_none(value: &mut SequenceRendererDefinition, name: &str) {
    match name {
        "sequence" => value.sequence = None,
        "tuning" => value.tuning = None,
        "tempo_map" => value.tempo_map = None,
        "tempo_origin" => value.tempo_origin = None,
        "output_channels" => value.output_channels = None,
        _ => panic!("{name} is not optional"),
    }
}

#[test]
fn edits_do_not_resolve_context_or_replace_explicit_invalid_values() {
    let mut no_origin = renderer();
    no_origin.tempo_origin = None;
    no_origin.placement = literal(TypedLiteral::TimePosition(TimePosition::Beat {
        tempo_map: "placement_one".parse().unwrap(),
        value: Rational::new(2, 1).unwrap(),
    }));
    assert_eq!(no_origin.tempo_origin, None);

    let mut explicit_origin = renderer();
    explicit_origin.tempo_origin = Some(literal(TypedLiteral::Rational(
        Rational::new(5, 3).unwrap(),
    )));
    let origin_before = explicit_origin.tempo_origin.clone();
    explicit_origin.placement = literal(TypedLiteral::TimePosition(TimePosition::Frame(8)));
    assert_eq!(explicit_origin.tempo_origin, origin_before);

    let origin_before_map_change = explicit_origin.tempo_origin.clone();
    explicit_origin.tempo_map = Some(literal(TypedLiteral::TempoMapRef(
        "another_tempo".parse().unwrap(),
    )));
    assert_eq!(explicit_origin.tempo_origin, origin_before_map_change);
    assert_eq!(
        explicit_origin.placement,
        literal(TypedLiteral::TimePosition(TimePosition::Frame(8)))
    );

    let before = renderer();
    let mut sequence_changed = before.clone();
    sequence_changed.sequence = Some(literal(TypedLiteral::SequenceRef(
        "another_sequence".parse().unwrap(),
    )));
    assert_eq!(
        sequence_changed.sequence,
        Some(literal(TypedLiteral::SequenceRef(
            "another_sequence".parse().unwrap()
        )))
    );
    assert_eq!(sequence_changed.mode, before.mode);
    assert_eq!(sequence_changed.name, before.name);
    assert_eq!(sequence_changed.description, before.description);
    assert_eq!(sequence_changed.placement, before.placement);
    assert_eq!(sequence_changed.tuning, before.tuning);
    assert_eq!(sequence_changed.tempo_map, before.tempo_map);
    assert_eq!(sequence_changed.tempo_origin, before.tempo_origin);
    assert_eq!(sequence_changed.transpose, before.transpose);
    assert_eq!(sequence_changed.time_scale, before.time_scale);
    assert_eq!(sequence_changed.amplitude_scale, before.amplitude_scale);
    assert_eq!(sequence_changed.repeat, before.repeat);
    assert_eq!(sequence_changed.output_channels, before.output_channels);
    assert_eq!(sequence_changed.voice, before.voice);

    let mut fixed_defaults_changed =
        SequenceRendererDefinition::new(SequenceRendererMode::PerNote, voice_with_bindings());
    for name in [
        "placement",
        "transpose",
        "time_scale",
        "amplitude_scale",
        "repeat",
    ] {
        let binding = StaticBinding::Parameter(format!("parent_{name}").parse().unwrap());
        set_setting(&mut fixed_defaults_changed, name, binding.clone());
        assert_eq!(
            setting(&fixed_defaults_changed, name),
            Some(&binding),
            "{name}"
        );
    }

    let mut invalid_explicit =
        SequenceRendererDefinition::new(SequenceRendererMode::PerNote, voice_with_bindings());
    invalid_explicit.repeat = literal(TypedLiteral::Bool(false));
    invalid_explicit.sequence = Some(StaticBinding::NoteField(NoteField::Amplitude));
    assert_eq!(invalid_explicit.repeat, literal(TypedLiteral::Bool(false)));
    assert_eq!(
        invalid_explicit.sequence,
        Some(StaticBinding::NoteField(NoteField::Amplitude))
    );
    invalid_explicit.placement = literal(TypedLiteral::I64(7));
    assert_eq!(invalid_explicit.placement, literal(TypedLiteral::I64(7)));
}

#[test]
fn clone_edits_all_settings_metadata_and_owned_voice_independently() {
    let original = renderer();
    let mut edited = original.clone();
    assert_eq!(edited, original);

    for name in SETTING_NAMES {
        let binding = StaticBinding::Parameter(format!("clone_{name}").parse().unwrap());
        set_setting(&mut edited, name, binding.clone());
        assert_eq!(setting(&edited, name), Some(&binding), "edited {name}");
    }
    edited.name = Some("  声の一部\n".to_owned());
    edited.description = Some(String::new());
    assert_eq!(edited.name.as_deref(), Some("  声の一部\n"));
    assert_eq!(edited.description.as_deref(), Some(""));

    edited.voice.graph = "edited_voice_graph".parse().unwrap();
    edited.voice.output = "edited_audio".parse().unwrap();
    edited.voice.arguments.insert(
        "voice_gain".parse().unwrap(),
        literal(TypedLiteral::F64(FiniteF64::new(0.8).unwrap())),
    );
    edited.voice.arguments.insert(
        "new_voice_argument".parse().unwrap(),
        StaticBinding::NoteField(NoteField::Amplitude),
    );
    assert!(edited.voice.arguments.remove("voice_frames").is_some());
    edited.voice.inputs.insert(
        "voice_gate".parse().unwrap(),
        note_output("outer_node", "outer_gate"),
    );
    edited.voice.inputs.insert(
        "new_voice_input".parse().unwrap(),
        SignalBinding::GraphInput("outer_input".parse().unwrap()),
    );
    assert!(edited.voice.inputs.remove("voice_frequency").is_some());

    assert_eq!(edited.voice.graph.as_str(), "edited_voice_graph");
    assert_eq!(edited.voice.output.as_str(), "edited_audio");
    assert_eq!(
        edited.voice.arguments.get("voice_gain"),
        Some(&literal(TypedLiteral::F64(FiniteF64::new(0.8).unwrap())))
    );
    assert_eq!(
        edited.voice.arguments.get("new_voice_argument"),
        Some(&StaticBinding::NoteField(NoteField::Amplitude))
    );
    assert!(!edited.voice.arguments.contains_key("voice_frames"));
    assert_eq!(
        edited.voice.inputs.get("voice_gate"),
        Some(&note_output("outer_node", "outer_gate"))
    );
    assert_eq!(
        edited.voice.inputs.get("new_voice_input"),
        Some(&SignalBinding::GraphInput("outer_input".parse().unwrap()))
    );
    assert!(!edited.voice.inputs.contains_key("voice_frequency"));

    assert_eq!(original.name, None);
    assert_eq!(original.description, None);
    for name in SETTING_NAMES {
        assert_eq!(
            setting(&original, name),
            Some(&literal(literal_value_for(name))),
            "original {name}"
        );
    }
    assert_eq!(original.voice.graph.as_str(), "voice_graph");
    assert_eq!(original.voice.output.as_str(), "audio_out");
    assert_eq!(
        original.voice.arguments.get("voice_gain"),
        Some(&StaticBinding::Parameter("parent_gain".parse().unwrap()))
    );
    assert_eq!(
        original.voice.arguments.get("voice_frames"),
        Some(&StaticBinding::NoteField(NoteField::DurationFrames))
    );
    assert_eq!(
        original.voice.inputs.get("voice_gate"),
        Some(&SignalBinding::NoteGate)
    );
    assert_eq!(
        original.voice.inputs.get("voice_frequency"),
        Some(&SignalBinding::Constant(StaticBinding::NoteField(
            NoteField::FrequencyHz
        )))
    );
    assert_eq!(original.voice.arguments.len(), 2);
    assert_eq!(original.voice.inputs.len(), 2);
    assert_ne!(edited, original);
}

#[test]
fn equality_compares_each_field_and_existing_binding_and_voice_contracts() {
    let base = renderer();
    let variants = [
        SequenceRendererDefinition {
            name: Some("renderer".to_owned()),
            ..base.clone()
        },
        SequenceRendererDefinition {
            description: Some("description".to_owned()),
            ..base.clone()
        },
        SequenceRendererDefinition {
            sequence: Some(literal(TypedLiteral::SequenceRef(
                "other_sequence".parse().unwrap(),
            ))),
            ..base.clone()
        },
        SequenceRendererDefinition {
            placement: literal(TypedLiteral::TimePosition(TimePosition::Frame(0))),
            ..base.clone()
        },
        SequenceRendererDefinition {
            tuning: Some(literal(TypedLiteral::TuningRef(
                "other_tuning".parse().unwrap(),
            ))),
            ..base.clone()
        },
        SequenceRendererDefinition {
            tempo_map: Some(literal(TypedLiteral::TempoMapRef(
                "other_tempo".parse().unwrap(),
            ))),
            ..base.clone()
        },
        SequenceRendererDefinition {
            tempo_origin: Some(literal(TypedLiteral::Rational(Rational::zero()))),
            ..base.clone()
        },
        SequenceRendererDefinition {
            transpose: literal(TypedLiteral::I64(0)),
            ..base.clone()
        },
        SequenceRendererDefinition {
            time_scale: literal(TypedLiteral::Rational(Rational::one())),
            ..base.clone()
        },
        SequenceRendererDefinition {
            amplitude_scale: f64_literal(0.0),
            ..base.clone()
        },
        SequenceRendererDefinition {
            repeat: literal(TypedLiteral::U32(1)),
            ..base.clone()
        },
        SequenceRendererDefinition {
            output_channels: Some(literal(TypedLiteral::U32(0))),
            ..base.clone()
        },
    ];
    for variant in variants {
        assert_ne!(base, variant);
    }
    let voice_changed = SequenceRendererDefinition {
        voice: VoiceDefinition {
            graph: "different_voice".parse().unwrap(),
            ..base.voice.clone()
        },
        ..base.clone()
    };
    assert_ne!(base, voice_changed);

    let mut signed_zero = base.clone();
    signed_zero.amplitude_scale = f64_literal(-0.0);
    let mut positive_zero = base.clone();
    positive_zero.amplitude_scale = f64_literal(0.0);
    assert_ne!(signed_zero, positive_zero);

    let mut different_voice_output = base.clone();
    different_voice_output.voice.output = "another_output".parse().unwrap();
    assert_ne!(base, different_voice_output);
    let mut different_voice_argument = base.clone();
    different_voice_argument.voice.arguments.insert(
        "voice_frames".parse().unwrap(),
        StaticBinding::NoteField(NoteField::GateFrames),
    );
    assert_ne!(base, different_voice_argument);
    let mut different_voice_input = base.clone();
    different_voice_input.voice.inputs.insert(
        "voice_gate".parse().unwrap(),
        SignalBinding::GraphInput("gate_source".parse().unwrap()),
    );
    assert_ne!(base, different_voice_input);

    let mut args_forward = BTreeMap::new();
    args_forward.insert(
        "a".parse().unwrap(),
        StaticBinding::NoteField(NoteField::Amplitude),
    );
    args_forward.insert(
        "b".parse().unwrap(),
        StaticBinding::Parameter("parent_b".parse().unwrap()),
    );
    let mut args_reverse = BTreeMap::new();
    args_reverse.insert(
        "b".parse().unwrap(),
        StaticBinding::Parameter("parent_b".parse().unwrap()),
    );
    args_reverse.insert(
        "a".parse().unwrap(),
        StaticBinding::NoteField(NoteField::Amplitude),
    );
    let mut inputs_forward = BTreeMap::new();
    inputs_forward.insert("a".parse().unwrap(), SignalBinding::NoteGate);
    inputs_forward.insert(
        "b".parse().unwrap(),
        SignalBinding::GraphInput("parent_b".parse().unwrap()),
    );
    let mut inputs_reverse = BTreeMap::new();
    inputs_reverse.insert(
        "b".parse().unwrap(),
        SignalBinding::GraphInput("parent_b".parse().unwrap()),
    );
    inputs_reverse.insert("a".parse().unwrap(), SignalBinding::NoteGate);
    let voice_forward = VoiceDefinition {
        arguments: args_forward,
        inputs: inputs_forward,
        ..base.voice.clone()
    };
    let voice_reverse = VoiceDefinition {
        arguments: args_reverse,
        inputs: inputs_reverse,
        ..base.voice.clone()
    };
    assert_eq!(
        SequenceRendererDefinition {
            voice: voice_forward,
            ..base.clone()
        },
        SequenceRendererDefinition {
            voice: voice_reverse,
            ..base.clone()
        }
    );

    let frame_zero = literal(TypedLiteral::TimePosition(TimePosition::Frame(0)));
    let seconds_zero = literal(TypedLiteral::TimePosition(TimePosition::Seconds(
        Rational::zero(),
    )));
    assert_ne!(frame_zero, seconds_zero);
    let typed_literal = literal(TypedLiteral::I32(1));
    let raw_literal = StaticBinding::Literal(LiteralValue::Raw(
        RawLiteral::number(JsonNumberToken::new("1".to_owned()).unwrap()).unwrap(),
    ));
    assert_ne!(typed_literal, raw_literal);
    assert_ne!(literal(TypedLiteral::U32(1)), literal(TypedLiteral::I64(1)));
    assert_eq!(SequenceRendererMode::PerNote, SequenceRendererMode::PerNote);
}
