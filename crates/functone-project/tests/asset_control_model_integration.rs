use functone_project::model::{
    AssetDefinition, AssetId, AssetPath, AudioAssetFormat, BuiltinType, BuiltinValue, ControlCurve,
    ControlDefinition, ControlInterpolation, ControlPoint, FileHash, LiteralValue, NoteEvent,
    NoteEventId, ParameterType, Pitch, ProjectDefaults, ProjectSettings, Ratio, SequenceDefaults,
    SequenceDefinition, SequenceId, SignalBinding, StaticBinding, TempoChange, TempoMapDefinition,
    TempoMapId, TimePosition, TimeRange, TuningDefinition, TuningId, TuningScale, TypedLiteral,
};
use functone_project::{FiniteF64, Rational};
use std::collections::BTreeMap;

fn rational(numerator: i64, denominator: u64) -> Rational {
    Rational::new(numerator, denominator).unwrap()
}

fn finite(value: f64) -> FiniteF64 {
    FiniteF64::new(value).unwrap()
}

fn control_binding(control: ControlDefinition) -> StaticBinding {
    StaticBinding::Literal(LiteralValue::Typed(TypedLiteral::Builtin(
        BuiltinValue::ControlDefinition(Box::new(control)),
    )))
}

fn control_from_binding(binding: &StaticBinding) -> &ControlDefinition {
    match binding {
        StaticBinding::Literal(LiteralValue::Typed(TypedLiteral::Builtin(
            BuiltinValue::ControlDefinition(control),
        ))) => control,
        _ => panic!("expected a Control Definition binding"),
    }
}

fn control_from_binding_mut(binding: &mut StaticBinding) -> &mut ControlDefinition {
    match binding {
        StaticBinding::Literal(LiteralValue::Typed(TypedLiteral::Builtin(
            BuiltinValue::ControlDefinition(control),
        ))) => control,
        _ => panic!("expected a Control Definition binding"),
    }
}

#[test]
fn asset_and_control_models_compose_without_runtime_resolution() {
    let h1 = FileHash::from_bytes([
        0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0xcd, 0xef, 0x10, 0x32, 0x54, 0x76, 0x98, 0xba, 0xdc,
        0xfe, 0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0xcd, 0xef, 0x10, 0x32, 0x54, 0x76, 0x98, 0xba,
        0xdc, 0xfe,
    ]);
    let mut assets = BTreeMap::<AssetId, AssetDefinition>::new();
    let mut guitar = AssetDefinition::audio(
        AssetPath::new("assets/guitar.wav").unwrap(),
        AudioAssetFormat::Wav,
    );
    let AssetDefinition::Audio {
        name,
        description,
        file_hash,
        ..
    } = &mut guitar;
    *name = Some("Guitar".to_owned());
    *description = Some("Main guitar take".to_owned());
    *file_hash = Some(h1);
    assets.insert("guitar".parse().unwrap(), guitar.clone());
    assets.insert("guitar_alias".parse().unwrap(), guitar.clone());
    let mut guitar_take2 = AssetDefinition::audio(
        AssetPath::new("assets/guitar_take2.wav").unwrap(),
        AudioAssetFormat::Wav,
    );
    let AssetDefinition::Audio { file_hash, .. } = &mut guitar_take2;
    *file_hash = Some(h1);
    assets.insert("guitar_take2".parse().unwrap(), guitar_take2.clone());
    let kick = AssetDefinition::audio(
        AssetPath::new("assets/kick.wav").unwrap(),
        AudioAssetFormat::Wav,
    );
    assets.insert("kick".parse().unwrap(), kick.clone());

    assert_eq!(assets.len(), 4);
    assert_eq!(
        assets[&"guitar".parse::<AssetId>().unwrap()],
        assets[&"guitar_alias".parse::<AssetId>().unwrap()]
    );
    assert_eq!(
        assets[&"guitar_take2".parse::<AssetId>().unwrap()],
        guitar_take2
    );
    assert_ne!(
        assets[&"guitar".parse::<AssetId>().unwrap()],
        assets[&"guitar_take2".parse::<AssetId>().unwrap()]
    );
    let (
        AssetDefinition::Audio {
            path: guitar_path,
            file_hash: guitar_hash,
            ..
        },
        AssetDefinition::Audio {
            path: take2_path,
            file_hash: take2_hash,
            ..
        },
    ) = (&guitar, &guitar_take2);
    assert_ne!(guitar_path, take2_path);
    assert_eq!(guitar_hash, take2_hash);
    assert!(matches!(
        &assets[&"kick".parse::<AssetId>().unwrap()],
        AssetDefinition::Audio {
            file_hash: None,
            ..
        }
    ));
    assert!(matches!(
        &assets[&"guitar".parse::<AssetId>().unwrap()],
        AssetDefinition::Audio {
            file_hash: Some(_),
            ..
        }
    ));
    let upper_hash: FileHash = h1
        .to_string()
        .to_ascii_uppercase()
        .replacen("SHA256:", "sha256:", 1)
        .parse()
        .unwrap();
    assert_eq!(h1, upper_hash);
    let mut differently_cased = guitar.clone();
    let AssetDefinition::Audio { file_hash, .. } = &mut differently_cased;
    *file_hash = Some(upper_hash);
    assert_eq!(guitar, differently_cased);
    let mut same_path_different_hash = guitar.clone();
    let AssetDefinition::Audio { file_hash, .. } = &mut same_path_different_hash;
    *file_hash = Some(FileHash::from_bytes([0x42; 32]));
    assert_ne!(guitar, same_path_different_hash);
    let zero_hash = FileHash::from_bytes([0; 32]);
    let mut explicit_zero = kick.clone();
    let AssetDefinition::Audio { file_hash, .. } = &mut explicit_zero;
    *file_hash = Some(zero_hash);
    assert_ne!(kick, explicit_zero);
    let mut empty_name = kick.clone();
    let AssetDefinition::Audio { name, .. } = &mut empty_name;
    *name = Some(String::new());
    assert_ne!(kick, empty_name);

    let ref_a = TypedLiteral::AssetRef("guitar".parse().unwrap());
    let ref_b = TypedLiteral::AssetRef("guitar".parse().unwrap());
    let ref_kick = TypedLiteral::AssetRef("kick".parse().unwrap());
    let unresolved_ref = TypedLiteral::AssetRef("missing_audio".parse().unwrap());
    let asset_ref_type = ParameterType::AssetRef;
    let asset_bindings = [
        StaticBinding::Literal(LiteralValue::Typed(ref_a.clone())),
        StaticBinding::Literal(LiteralValue::Typed(ref_b.clone())),
        StaticBinding::Literal(LiteralValue::Typed(ref_kick.clone())),
        StaticBinding::Literal(LiteralValue::Typed(unresolved_ref.clone())),
    ];
    for reference in [&ref_a, &ref_b, &ref_kick, &unresolved_ref] {
        assert!(reference.matches_type(&asset_ref_type));
        let literal = LiteralValue::Typed(reference.clone());
        assert_eq!(literal.as_typed(), Some(reference));
        let binding = StaticBinding::Literal(literal);
        assert_eq!(binding, binding.clone());
    }
    assert_eq!(asset_bindings, asset_bindings.clone());
    assert!(matches!(
        &asset_bindings[3],
        StaticBinding::Literal(LiteralValue::Typed(TypedLiteral::AssetRef(id)))
            if id.as_str() == "missing_audio"
    ));
    assert_eq!(ref_a, ref_b);
    assert_ne!(ref_a, unresolved_ref);
    assert!(assets.contains_key("guitar"));
    assert!(!assets.contains_key("missing_audio"));

    let main_tempo: TempoMapId = "main_tempo".parse().unwrap();
    let alternate_tempo: TempoMapId = "alternate_tempo".parse().unwrap();
    let missing_tempo: TempoMapId = "missing_tempo".parse().unwrap();
    let mut tempos = BTreeMap::new();
    tempos.insert(
        main_tempo.clone(),
        TempoMapDefinition {
            name: Some("Main".to_owned()),
            description: None,
            base_bpm: rational(120, 1),
            changes: vec![TempoChange {
                at: rational(2, 1),
                bpm: rational(60, 1),
            }],
        },
    );
    tempos.insert(
        alternate_tempo.clone(),
        TempoMapDefinition {
            name: Some("Alternate".to_owned()),
            description: None,
            base_bpm: rational(90, 1),
            changes: vec![],
        },
    );
    assert_eq!(tempos.len(), 2);

    let gain = ControlDefinition::Constant {
        value: finite(0.75),
    };
    let attack = ControlDefinition::Curve(ControlCurve::Frame {
        points: vec![
            ControlPoint {
                at: 0,
                value: finite(0.0),
                interpolation: ControlInterpolation::Linear,
            },
            ControlPoint {
                at: 240,
                value: finite(1.0),
                interpolation: ControlInterpolation::Linear,
            },
            ControlPoint {
                at: 960,
                value: finite(0.75),
                interpolation: ControlInterpolation::Step,
            },
        ],
    });
    let fade = ControlDefinition::Curve(ControlCurve::Seconds {
        points: vec![
            ControlPoint {
                at: rational(0, 1),
                value: finite(1.0),
                interpolation: ControlInterpolation::Step,
            },
            ControlPoint {
                at: rational(1, 2),
                value: finite(1.0),
                interpolation: ControlInterpolation::Linear,
            },
            ControlPoint {
                at: rational(1, 1),
                value: finite(0.0),
                interpolation: ControlInterpolation::Linear,
            },
        ],
    });
    let phrase_gain = ControlDefinition::Curve(ControlCurve::Beat {
        tempo_map: main_tempo.clone(),
        points: vec![
            ControlPoint {
                at: rational(0, 1),
                value: finite(0.5),
                interpolation: ControlInterpolation::Linear,
            },
            ControlPoint {
                at: rational(2, 1),
                value: finite(1.0),
                interpolation: ControlInterpolation::Step,
            },
            ControlPoint {
                at: rational(4, 1),
                value: finite(0.75),
                interpolation: ControlInterpolation::Linear,
            },
        ],
    });
    let modulation = ControlDefinition::Samples {
        start: -2,
        values: vec![
            finite(0.0),
            finite(-0.0),
            finite(0.5),
            finite(-0.5),
            finite(1.0),
        ],
    };
    let empty_curve = ControlDefinition::Curve(ControlCurve::Frame { points: vec![] });
    let unordered_curve = ControlDefinition::Curve(ControlCurve::Seconds {
        points: vec![
            ControlPoint {
                at: rational(1, 1),
                value: finite(1.0),
                interpolation: ControlInterpolation::Step,
            },
            ControlPoint {
                at: rational(0, 1),
                value: finite(0.0),
                interpolation: ControlInterpolation::Linear,
            },
        ],
    });
    let duplicate_curve = ControlDefinition::Curve(ControlCurve::Beat {
        tempo_map: main_tempo.clone(),
        points: vec![
            ControlPoint {
                at: rational(1, 1),
                value: finite(0.1),
                interpolation: ControlInterpolation::Step,
            },
            ControlPoint {
                at: rational(1, 1),
                value: finite(0.9),
                interpolation: ControlInterpolation::Linear,
            },
        ],
    });
    let missing_tempo_curve = ControlDefinition::Curve(ControlCurve::Beat {
        tempo_map: missing_tempo.clone(),
        points: vec![ControlPoint {
            at: rational(0, 1),
            value: finite(0.5),
            interpolation: ControlInterpolation::Step,
        }],
    });
    let overflow_samples = ControlDefinition::Samples {
        start: i64::MAX,
        values: vec![finite(1.0)],
    };
    let empty_samples = ControlDefinition::Samples {
        start: 5,
        values: vec![],
    };

    assert_eq!(
        gain,
        ControlDefinition::Constant {
            value: finite(0.75)
        }
    );
    assert!(
        matches!(&attack, ControlDefinition::Curve(ControlCurve::Frame { points }) if points.iter().map(|p| (p.at, p.interpolation)).collect::<Vec<_>>() == [(0, ControlInterpolation::Linear), (240, ControlInterpolation::Linear), (960, ControlInterpolation::Step)])
    );
    assert!(
        matches!(&fade, ControlDefinition::Curve(ControlCurve::Seconds { points }) if points[1].at == rational(1, 2) && points[2].interpolation == ControlInterpolation::Linear)
    );
    assert!(
        matches!(&phrase_gain, ControlDefinition::Curve(ControlCurve::Beat { tempo_map, points }) if tempo_map == &main_tempo && points.iter().map(|p| p.at).collect::<Vec<_>>() == [rational(0, 1), rational(2, 1), rational(4, 1)] && points[2].interpolation == ControlInterpolation::Linear)
    );
    assert!(
        matches!(&modulation, ControlDefinition::Samples { start: -2, values } if values.len() == 5 && values[1].to_bits() == (-0.0_f64).to_bits())
    );
    assert!(
        matches!(&empty_curve, ControlDefinition::Curve(ControlCurve::Frame { points }) if points.is_empty())
    );
    assert!(
        matches!(&unordered_curve, ControlDefinition::Curve(ControlCurve::Seconds { points }) if points[0].at > points[1].at)
    );
    assert!(
        matches!(&duplicate_curve, ControlDefinition::Curve(ControlCurve::Beat { points, .. }) if points[0].at == points[1].at)
    );
    assert!(
        matches!(&missing_tempo_curve, ControlDefinition::Curve(ControlCurve::Beat { tempo_map, .. }) if tempo_map == &missing_tempo)
    );
    assert!(
        matches!(&overflow_samples, ControlDefinition::Samples { start: i64::MAX, values } if values.len() == 1)
    );
    assert!(
        matches!(&empty_samples, ControlDefinition::Samples { start: 5, values } if values.is_empty())
    );
    assert_ne!(empty_curve, empty_samples);

    let project_settings = ProjectSettings {
        sample_rate: 48_000,
    };
    let project_defaults = ProjectDefaults {
        tuning: None,
        tempo_map: Some(alternate_tempo.clone()),
    };
    assert_ne!(missing_tempo, project_defaults.tempo_map.clone().unwrap());
    assert_eq!(project_settings.sample_rate, 48_000);
    let tuning_id: TuningId = "equal_like".parse().unwrap();
    let mut tunings = BTreeMap::new();
    tunings.insert(
        tuning_id,
        TuningDefinition {
            name: Some("Equal-like".to_owned()),
            description: None,
            reference_hz: finite(440.0),
            reference_degree: 0,
            period_ratio: Ratio::Rational(rational(2, 1)),
            scale: TuningScale::EqualDivisions { divisions: 12 },
        },
    );
    assert_eq!(tunings.len(), 1);

    let mut phrase = SequenceDefinition::new(rational(4, 1));
    phrase.name = Some("Phrase".to_owned());
    phrase.defaults = SequenceDefaults {
        tuning: Some("equal_like".parse().unwrap()),
        tempo_map: None,
    };
    for (index, pitch) in [0, 4, 7, 11].into_iter().enumerate() {
        phrase.notes.push(NoteEvent {
            id: format!("n{index}").parse::<NoteEventId>().unwrap(),
            start: rational(index as i64, 1),
            duration: rational(1, 1),
            gate: rational(1, 1),
            pitch: Pitch::Degree(pitch),
            amplitude: finite(0.8),

            pan: None,
        });
    }
    assert_eq!(phrase.notes.len(), 4);
    assert_eq!(phrase.length, rational(4, 1));
    assert_eq!(phrase.notes[3].pitch, Pitch::Degree(11));
    let mut sequences = BTreeMap::new();
    sequences.insert("phrase".parse::<SequenceId>().unwrap(), phrase.clone());
    assert_eq!(sequences.len(), 1);
    assert_eq!(sequences[&"phrase".parse::<SequenceId>().unwrap()], phrase);

    let time_range = TimeRange {
        start: TimePosition::Beat {
            tempo_map: main_tempo.clone(),
            value: rational(0, 1),
        },
        end: TimePosition::Beat {
            tempo_map: main_tempo.clone(),
            value: rational(4, 1),
        },
    };
    assert_eq!(time_range.start.kind_name(), "beat");
    assert_eq!(phrase.length, rational(4, 1));

    let controls = [
        gain.clone(),
        attack.clone(),
        fade.clone(),
        phrase_gain.clone(),
        modulation.clone(),
        empty_curve.clone(),
        unordered_curve.clone(),
        duplicate_curve.clone(),
        missing_tempo_curve.clone(),
        overflow_samples.clone(),
        empty_samples.clone(),
    ];
    let controls_before_settings_edit = controls.clone();
    let control_bindings: Vec<StaticBinding> =
        controls.iter().cloned().map(control_binding).collect();
    let control_type = ParameterType::Builtin(BuiltinType::ControlDefinition);
    for binding in &control_bindings {
        let literal = match binding {
            StaticBinding::Literal(LiteralValue::Typed(value)) => value,
            _ => panic!("expected typed control binding"),
        };
        assert!(literal.matches_type(&control_type));
        assert!(!literal.matches_type(&ParameterType::AssetRef));
        assert!(!literal.matches_type(&ParameterType::F64));
    }
    for (binding, expected) in control_bindings.iter().zip([
        &gain,
        &attack,
        &fade,
        &phrase_gain,
        &modulation,
        &empty_curve,
        &unordered_curve,
        &duplicate_curve,
        &missing_tempo_curve,
        &overflow_samples,
        &empty_samples,
    ]) {
        assert_eq!(control_from_binding(binding), expected);
    }
    let asset_literal = TypedLiteral::AssetRef("guitar".parse().unwrap());
    assert!(!asset_literal.matches_type(&control_type));
    let invalid_control_binding = control_bindings[6].clone();
    assert_eq!(invalid_control_binding, control_bindings[6]);
    let constant_signal = SignalBinding::Constant(StaticBinding::Literal(LiteralValue::Typed(
        TypedLiteral::F64(finite(0.75)),
    )));
    let note_gate = SignalBinding::NoteGate;
    assert_ne!(constant_signal, note_gate);
    assert_eq!(constant_signal.kind_name(), "constant");
    assert_eq!(note_gate.kind_name(), "note_gate");

    let beat_with_alternate = ControlDefinition::Curve(ControlCurve::Beat {
        tempo_map: alternate_tempo.clone(),
        points: match &phrase_gain {
            ControlDefinition::Curve(ControlCurve::Beat { points, .. }) => points.clone(),
            _ => unreachable!(),
        },
    });
    assert_ne!(phrase_gain, beat_with_alternate);
    assert_ne!(
        ControlDefinition::Constant { value: finite(0.0) },
        ControlDefinition::Constant {
            value: finite(-0.0)
        }
    );
    assert_ne!(
        ControlDefinition::Constant { value: finite(0.0) },
        empty_samples
    );
    assert_ne!(
        empty_samples,
        ControlDefinition::Samples {
            start: 6,
            values: vec![]
        }
    );
    assert_ne!(
        ControlDefinition::Curve(ControlCurve::Frame {
            points: vec![ControlPoint {
                at: 0,
                value: finite(1.0),
                interpolation: ControlInterpolation::Step
            }]
        }),
        ControlDefinition::Curve(ControlCurve::Seconds {
            points: vec![ControlPoint {
                at: rational(0, 1),
                value: finite(1.0),
                interpolation: ControlInterpolation::Step
            }]
        }),
    );
    assert_ne!(
        ControlDefinition::Curve(ControlCurve::Seconds {
            points: vec![
                ControlPoint {
                    at: rational(0, 1),
                    value: finite(1.0),
                    interpolation: ControlInterpolation::Step
                },
                ControlPoint {
                    at: rational(1, 1),
                    value: finite(0.0),
                    interpolation: ControlInterpolation::Linear
                }
            ]
        }),
        ControlDefinition::Curve(ControlCurve::Seconds {
            points: vec![
                ControlPoint {
                    at: rational(1, 1),
                    value: finite(0.0),
                    interpolation: ControlInterpolation::Linear
                },
                ControlPoint {
                    at: rational(0, 1),
                    value: finite(1.0),
                    interpolation: ControlInterpolation::Step
                }
            ]
        }),
    );
    assert_ne!(
        fade,
        ControlDefinition::Curve(ControlCurve::Seconds {
            points: vec![
                ControlPoint {
                    at: rational(0, 1),
                    value: finite(1.0),
                    interpolation: ControlInterpolation::Step
                },
                ControlPoint {
                    at: rational(1, 2),
                    value: finite(1.0),
                    interpolation: ControlInterpolation::Linear
                },
                ControlPoint {
                    at: rational(1, 1),
                    value: finite(0.0),
                    interpolation: ControlInterpolation::Step
                },
            ],
        })
    );

    let mut assets_clone = assets.clone();
    let AssetDefinition::Audio {
        name,
        path,
        file_hash,
        ..
    } = assets_clone.get_mut("guitar").unwrap();
    name.as_mut().unwrap().push_str(" edited");
    assert_eq!(name.as_deref(), Some("Guitar edited"));
    *path = AssetPath::new("assets/guitar_edited.wav").unwrap();
    assert_eq!(path.as_str(), "assets/guitar_edited.wav");
    assert_eq!(*file_hash, Some(h1));
    let edited_hash = FileHash::from_bytes([0x55; 32]);
    *file_hash = Some(edited_hash);
    assert_eq!(*file_hash, Some(edited_hash));
    assert_eq!(assets[&"guitar".parse::<AssetId>().unwrap()], guitar);
    assert_eq!(assets[&"guitar_alias".parse::<AssetId>().unwrap()], guitar);
    assert_eq!(
        assets_clone[&"guitar_alias".parse::<AssetId>().unwrap()],
        guitar
    );
    assert_ne!(assets_clone[&"guitar".parse::<AssetId>().unwrap()], guitar);
    assets_clone.remove("guitar");
    assert!(assets.contains_key("guitar"));
    assert!(!assets_clone.contains_key("guitar"));
    assert!(matches!(
        &asset_bindings[0],
        StaticBinding::Literal(LiteralValue::Typed(TypedLiteral::AssetRef(id)))
            if id.as_str() == "guitar" && assets.contains_key(id.as_str())
    ));
    assert!(matches!(
        &asset_bindings[3],
        StaticBinding::Literal(LiteralValue::Typed(TypedLiteral::AssetRef(id)))
            if id.as_str() == "missing_audio" && !assets_clone.contains_key(id.as_str())
    ));

    let original_bindings = control_bindings.clone();
    let mut edited_bindings = control_bindings.clone();
    match control_from_binding_mut(&mut edited_bindings[0]) {
        ControlDefinition::Constant { value } => *value = finite(0.5),
        _ => unreachable!(),
    }
    match control_from_binding_mut(&mut edited_bindings[1]) {
        ControlDefinition::Curve(ControlCurve::Frame { points }) => points[0].value = finite(0.25),
        _ => unreachable!(),
    }
    match control_from_binding_mut(&mut edited_bindings[2]) {
        ControlDefinition::Curve(ControlCurve::Seconds { points }) => points.push(ControlPoint {
            at: rational(2, 1),
            value: finite(0.25),
            interpolation: ControlInterpolation::Step,
        }),
        _ => unreachable!(),
    }
    match control_from_binding_mut(&mut edited_bindings[3]) {
        ControlDefinition::Curve(ControlCurve::Beat { tempo_map, .. }) => {
            *tempo_map = alternate_tempo.clone()
        }
        _ => unreachable!(),
    }
    match control_from_binding_mut(&mut edited_bindings[4]) {
        ControlDefinition::Samples { values, .. } => values[0] = finite(0.25),
        _ => unreachable!(),
    }
    assert_eq!(control_bindings, original_bindings);
    assert_ne!(edited_bindings, original_bindings);
    assert_eq!(
        control_from_binding(&edited_bindings[0]),
        &ControlDefinition::Constant { value: finite(0.5) }
    );
    assert_eq!(
        control_from_binding(&edited_bindings[1]),
        &ControlDefinition::Curve(ControlCurve::Frame {
            points: vec![
                ControlPoint {
                    at: 0,
                    value: finite(0.25),
                    interpolation: ControlInterpolation::Linear,
                },
                ControlPoint {
                    at: 240,
                    value: finite(1.0),
                    interpolation: ControlInterpolation::Linear,
                },
                ControlPoint {
                    at: 960,
                    value: finite(0.75),
                    interpolation: ControlInterpolation::Step,
                },
            ],
        })
    );
    assert_eq!(
        control_from_binding(&edited_bindings[2]),
        &ControlDefinition::Curve(ControlCurve::Seconds {
            points: vec![
                ControlPoint {
                    at: rational(0, 1),
                    value: finite(1.0),
                    interpolation: ControlInterpolation::Step,
                },
                ControlPoint {
                    at: rational(1, 2),
                    value: finite(1.0),
                    interpolation: ControlInterpolation::Linear,
                },
                ControlPoint {
                    at: rational(1, 1),
                    value: finite(0.0),
                    interpolation: ControlInterpolation::Linear,
                },
                ControlPoint {
                    at: rational(2, 1),
                    value: finite(0.25),
                    interpolation: ControlInterpolation::Step,
                },
            ],
        })
    );
    assert_eq!(
        control_from_binding(&edited_bindings[3]),
        &ControlDefinition::Curve(ControlCurve::Beat {
            tempo_map: alternate_tempo.clone(),
            points: match &phrase_gain {
                ControlDefinition::Curve(ControlCurve::Beat { points, .. }) => points.clone(),
                _ => unreachable!(),
            },
        })
    );
    assert_eq!(
        control_from_binding(&edited_bindings[4]),
        &ControlDefinition::Samples {
            start: -2,
            values: vec![
                finite(0.25),
                finite(-0.0),
                finite(0.5),
                finite(-0.5),
                finite(1.0),
            ],
        }
    );
    assert_eq!(&edited_bindings[5..], &original_bindings[5..]);
    assert_eq!(control_from_binding(&original_bindings[0]), &gain);

    let mut tempos_clone = tempos.clone();
    assert!(!tempos.contains_key(&missing_tempo));
    assert!(tempos_clone.contains_key(&main_tempo));
    tempos_clone.get_mut(&main_tempo).unwrap().base_bpm = rational(100, 1);
    assert_eq!(tempos[&main_tempo].base_bpm, rational(120, 1));
    tempos_clone.remove(&main_tempo);
    assert!(!tempos_clone.contains_key(&main_tempo));
    assert!(tempos.contains_key(&main_tempo));
    assert!(
        matches!(&phrase_gain, ControlDefinition::Curve(ControlCurve::Beat { tempo_map, .. }) if tempo_map == &main_tempo)
    );
    assert!(matches!(
        control_from_binding(&control_bindings[8]),
        ControlDefinition::Curve(ControlCurve::Beat { tempo_map, .. })
            if tempo_map == &missing_tempo && !tempos.contains_key(tempo_map)
    ));

    let mut changed_defaults = project_defaults.clone();
    changed_defaults.tempo_map = Some(main_tempo.clone());
    assert_eq!(project_defaults.tempo_map, Some(alternate_tempo.clone()));
    assert!(
        matches!(&phrase_gain, ControlDefinition::Curve(ControlCurve::Beat { tempo_map, .. }) if tempo_map == &main_tempo)
    );
    let mut settings_clone = project_settings.clone();
    settings_clone.sample_rate = 96_000;
    assert_eq!(project_settings.sample_rate, 48_000);
    assert_eq!(settings_clone.sample_rate, 96_000);
    assert_eq!(controls, controls_before_settings_edit);
    assert_eq!(control_bindings, original_bindings);
    assert_eq!(phrase.notes[0].start, rational(0, 1));
    assert!(
        matches!(&fade, ControlDefinition::Curve(ControlCurve::Seconds { points }) if points[1].at == rational(1, 2))
    );
    assert!(
        matches!(&phrase_gain, ControlDefinition::Curve(ControlCurve::Beat { tempo_map, points }) if tempo_map == &main_tempo && points[2].at == rational(4, 1))
    );
    assert!(
        matches!(&modulation, ControlDefinition::Samples { start: -2, values } if values[1].to_bits() == (-0.0_f64).to_bits())
    );

    // AC01-AC30: all values above are composed exclusively through public Model APIs;
    // this test deliberately performs no resolution, validation, lowering, or rendering.
}
