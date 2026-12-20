use super::*;
use crate::types::LogicalIdError;
use crate::types::{FiniteF64, JsonNumberToken, Rational, RawLiteral};
use core::borrow::Borrow;
use core::str::FromStr;
use std::collections::{BTreeMap, HashSet};
use std::hash::{Hash, Hasher};

#[test]
fn project_pitch_retains_degree_and_finite_hertz_values() {
    use crate::model::Pitch;

    let degrees = [i64::MIN, -1, 0, 1, i64::MAX];
    for degree in degrees {
        assert_eq!(Pitch::Degree(degree), Pitch::Degree(degree));
    }

    let values = [440.0, -440.0, 0.0, -0.0, f64::from_bits(1), f64::MAX];
    for value in values {
        let finite = FiniteF64::new(value).unwrap();
        let pitch = Pitch::Hertz(finite);
        assert!(matches!(pitch, Pitch::Hertz(stored) if stored.to_bits() == value.to_bits()));
    }

    assert_ne!(Pitch::Hertz(FiniteF64::ONE), Pitch::Degree(1));
    assert_ne!(
        Pitch::Hertz(FiniteF64::ZERO),
        Pitch::Hertz(FiniteF64::NEG_ZERO)
    );
}

#[test]
fn tuning_definition_retains_named_and_scale_data() {
    use crate::model::{Ratio, TuningDefinition, TuningScale};

    let rational = |n, d| Ratio::Rational(Rational::new(n, d).unwrap());
    let real = |value| Ratio::Real(FiniteF64::new(value).unwrap());
    let definition = |reference_hz, reference_degree, period_ratio, scale| TuningDefinition {
        name: None,
        description: None,
        reference_hz: FiniteF64::new(reference_hz).unwrap(),
        reference_degree,
        period_ratio,
        scale,
    };

    let twelve_tet = definition(
        440.0,
        69,
        rational(2, 1),
        TuningScale::EqualDivisions { divisions: 12 },
    );
    let thirty_one_tet = definition(
        440.0,
        69,
        real(2.0),
        TuningScale::EqualDivisions { divisions: 31 },
    );
    let thirteen_steps_of_three = definition(
        261.6255653005986,
        0,
        rational(3, 1),
        TuningScale::EqualDivisions { divisions: 13 },
    );
    let just_major = definition(
        440.0,
        69,
        rational(2, 1),
        TuningScale::Ratios {
            ratios: vec![
                rational(1, 1),
                rational(9, 8),
                real(1.25),
                rational(4, 3),
                rational(3, 2),
                rational(5, 3),
                rational(15, 8),
            ],
        },
    );

    assert!(matches!(
        twelve_tet.scale,
        TuningScale::EqualDivisions { divisions: 12 }
    ));
    assert!(matches!(
        thirty_one_tet.scale,
        TuningScale::EqualDivisions { divisions: 31 }
    ));
    assert!(matches!(
        thirteen_steps_of_three.scale,
        TuningScale::EqualDivisions { divisions: 13 }
    ));
    assert!(matches!(
        TuningDefinition {
            scale: TuningScale::EqualDivisions { divisions: 0 },
            ..twelve_tet.clone()
        }
        .scale,
        TuningScale::EqualDivisions { divisions: 0 }
    ));
    assert!(matches!(
        TuningDefinition {
            scale: TuningScale::EqualDivisions {
                divisions: u32::MAX
            },
            ..twelve_tet.clone()
        }
        .scale,
        TuningScale::EqualDivisions {
            divisions: u32::MAX
        }
    ));
    assert!(matches!(just_major.scale, TuningScale::Ratios { ref ratios } if ratios.len() == 7));
    assert!(just_major.name.is_none());
    assert!(just_major.description.is_none());

    let named = TuningDefinition {
        name: Some("Just Major".to_owned()),
        description: Some("An authored scale".to_owned()),
        ..just_major
    };
    assert_eq!(named.name.as_deref(), Some("Just Major"));
    assert_eq!(named.description.as_deref(), Some("An authored scale"));
}

#[test]
fn tuning_definition_preserves_values_without_semantic_normalization() {
    use crate::model::{Ratio, TuningDefinition, TuningScale};

    let ratio = |n, d| Ratio::Rational(Rational::new(n, d).unwrap());
    let negative_zero = FiniteF64::NEG_ZERO;
    let unusual = TuningDefinition {
        name: Some(String::new()),
        description: Some("  authored\ntext  ".to_owned()),
        reference_hz: negative_zero,
        reference_degree: i64::MIN,
        period_ratio: ratio(-1, 2),
        scale: TuningScale::Ratios {
            ratios: vec![
                ratio(-3, 2),
                ratio(0, 1),
                ratio(3, 2),
                ratio(1, 1),
                ratio(3, 2),
                ratio(2, 1),
            ],
        },
    };
    assert_eq!(unusual.name.as_deref(), Some(""));
    assert_eq!(unusual.description.as_deref(), Some("  authored\ntext  "));
    assert_eq!(unusual.reference_hz.to_bits(), (-0.0_f64).to_bits());
    assert_eq!(unusual.reference_degree, i64::MIN);
    assert_eq!(unusual.period_ratio, ratio(-1, 2));
    let TuningScale::Ratios { ratios } = &unusual.scale else {
        panic!("ratio scale variant must be retained");
    };
    assert_eq!(
        ratios,
        &[
            ratio(-3, 2),
            ratio(0, 1),
            ratio(3, 2),
            ratio(1, 1),
            ratio(3, 2),
            ratio(2, 1)
        ]
    );

    let retained_values = [0.0, -440.0, -0.0, f64::from_bits(1), f64::MAX];
    for value in retained_values {
        let definition = TuningDefinition {
            reference_hz: FiniteF64::new(value).unwrap(),
            reference_degree: i64::MAX,
            period_ratio: ratio(0, 1),
            scale: TuningScale::EqualDivisions {
                divisions: if value.is_sign_negative() {
                    0
                } else {
                    u32::MAX
                },
            },
            name: None,
            description: None,
        };
        assert_eq!(definition.reference_hz.to_bits(), value.to_bits());
        assert_eq!(definition.reference_degree, i64::MAX);
        assert_eq!(definition.period_ratio, ratio(0, 1));
    }

    let empty = TuningDefinition {
        name: None,
        description: None,
        reference_hz: FiniteF64::ZERO,
        reference_degree: 0,
        period_ratio: ratio(1, 1),
        scale: TuningScale::Ratios { ratios: Vec::new() },
    };
    assert!(matches!(empty.scale, TuningScale::Ratios { ref ratios } if ratios.is_empty()));
}

#[test]
fn tuning_model_equality_preserves_authored_representation_and_order() {
    use crate::model::{Ratio, TuningDefinition, TuningScale};

    let exact = || Ratio::Rational(Rational::new(3, 2).unwrap());
    let real = || Ratio::Real(FiniteF64::new(1.5).unwrap());
    let base = TuningDefinition {
        name: None,
        description: None,
        reference_hz: FiniteF64::new(440.0).unwrap(),
        reference_degree: 69,
        period_ratio: exact(),
        scale: TuningScale::Ratios {
            ratios: vec![exact(), Ratio::Rational(Rational::new(5, 4).unwrap())],
        },
    };
    assert_eq!(base, base.clone());

    let empty_name = TuningDefinition {
        name: Some(String::new()),
        ..base.clone()
    };
    assert_ne!(base, empty_name);
    assert_ne!(
        base,
        TuningDefinition {
            name: Some("Scale".to_owned()),
            ..base.clone()
        }
    );
    assert_ne!(
        base,
        TuningDefinition {
            description: Some("Description".to_owned()),
            ..base.clone()
        }
    );
    assert_ne!(
        base,
        TuningDefinition {
            reference_degree: 70,
            ..base.clone()
        }
    );
    assert_ne!(
        base,
        TuningDefinition {
            period_ratio: real(),
            ..base.clone()
        }
    );
    assert_ne!(
        base,
        TuningDefinition {
            reference_hz: FiniteF64::NEG_ZERO,
            ..TuningDefinition {
                reference_hz: FiniteF64::ZERO,
                ..base.clone()
            }
        }
    );
    assert_ne!(
        base,
        TuningDefinition {
            scale: TuningScale::Ratios {
                ratios: vec![Ratio::Rational(Rational::new(5, 4).unwrap()), exact()],
            },
            ..base.clone()
        }
    );
    assert_ne!(
        base,
        TuningDefinition {
            scale: TuningScale::EqualDivisions { divisions: 2 },
            ..base.clone()
        }
    );

    let mut cloned = base.clone();
    cloned.name = Some("Edited clone".to_owned());
    if let TuningScale::Ratios { ratios } = &mut cloned.scale {
        ratios[0] = real();
    }
    assert!(base.name.is_none());
    assert!(matches!(&base.scale, TuningScale::Ratios { ratios } if ratios[0] == exact()));
    assert!(matches!(&cloned.scale, TuningScale::Ratios { ratios } if ratios[0] == real()));
}

#[test]
fn project_ratio_retains_variant_and_underlying_equality_contracts() {
    use crate::model::Ratio;

    let three_halves = Rational::new(3, 2).unwrap();
    let six_fourths = Rational::new(6, 4).unwrap();
    let exact = Ratio::Rational(three_halves);
    assert_eq!(exact, Ratio::Rational(six_fourths));
    assert_eq!(
        Ratio::Rational(Rational::zero()),
        Ratio::Rational(Rational::zero())
    );
    assert_eq!(
        Ratio::Rational(Rational::new(-3, 2).unwrap()),
        Ratio::Rational(Rational::new(-6, 4).unwrap())
    );
    assert_eq!(
        Ratio::Real(FiniteF64::new(-1.5).unwrap()),
        Ratio::Real(FiniteF64::new(-1.5).unwrap())
    );

    let real = Ratio::Real(FiniteF64::new(1.5).unwrap());
    assert_ne!(exact, real);
    assert_ne!(
        Ratio::Real(FiniteF64::ZERO),
        Ratio::Real(FiniteF64::NEG_ZERO)
    );
    assert_eq!(
        Ratio::Real(FiniteF64::NEG_ZERO),
        Ratio::Real(FiniteF64::NEG_ZERO)
    );

    let mut rational_hash_a = std::collections::hash_map::DefaultHasher::new();
    let mut rational_hash_b = std::collections::hash_map::DefaultHasher::new();
    Ratio::Rational(three_halves).hash(&mut rational_hash_a);
    Ratio::Rational(six_fourths).hash(&mut rational_hash_b);
    assert_eq!(rational_hash_a.finish(), rational_hash_b.finish());

    fn assert_copy<T: Copy>() {}
    assert_copy::<crate::model::Pitch>();
    assert_copy::<crate::model::Ratio>();
}

#[test]
fn project_pitch_and_ratio_equal_values_hash_equally_and_clone() {
    use crate::model::{Pitch, Ratio};

    fn hash<T: Hash>(value: &T) -> u64 {
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        value.hash(&mut hasher);
        hasher.finish()
    }

    let pitches = [
        Pitch::Degree(-42),
        Pitch::Hertz(FiniteF64::new(440.0).unwrap()),
    ];
    for value in pitches {
        assert_eq!(value, value.clone());
        assert_eq!(hash(&value), hash(&value.clone()));
    }

    let ratios = [
        Ratio::Rational(Rational::new(5, 4).unwrap()),
        Ratio::Real(FiniteF64::new(1.25).unwrap()),
    ];
    for value in ratios {
        assert_eq!(value, value.clone());
        assert_eq!(hash(&value), hash(&value.clone()));
    }
}

#[test]
fn ratio_numeric_comparison_handles_exact_and_mixed_values() {
    use crate::model::Ratio;
    use core::cmp::Ordering::{Equal, Greater, Less};

    let rational = |n, d| Ratio::Rational(Rational::new(n, d).unwrap());
    let real = |value| Ratio::Real(FiniteF64::new(value).unwrap());

    assert_eq!(rational(3, 2).numeric_cmp(&rational(6, 4)), Equal);
    assert_eq!(rational(-3, 2).numeric_cmp(&rational(-2, 1)), Greater);
    assert_eq!(real(1.25).numeric_cmp(&real(1.5)), Less);
    assert_eq!(rational(3, 2).numeric_cmp(&real(1.5)), Equal);
    assert_eq!(rational(1, 10).numeric_cmp(&real(0.1)), Less);
    assert_eq!(rational(1, 3).numeric_cmp(&real(1.0 / 3.0)), Greater);
    assert_eq!(
        real(0.0).numeric_cmp(&real(-0.0)),
        Equal,
        "signed zero is numerically equal"
    );
    assert_eq!(real(-0.0).numeric_cmp(&rational(0, 1)), Equal);

    let signs = [
        rational(-1, 1),
        real(-0.0),
        rational(0, 7),
        real(0.0),
        rational(1, 1),
    ];
    let expected = [
        [Equal, Less, Less, Less, Less],
        [Greater, Equal, Equal, Equal, Less],
        [Greater, Equal, Equal, Equal, Less],
        [Greater, Equal, Equal, Equal, Less],
        [Greater, Greater, Greater, Greater, Equal],
    ];
    for (left_index, left) in signs.iter().enumerate() {
        for (right_index, right) in signs.iter().enumerate() {
            assert_eq!(
                left.numeric_cmp(right),
                expected[left_index][right_index],
                "sign comparison matrix at ({left_index}, {right_index})"
            );
        }
    }
}

#[test]
fn ratio_numeric_comparison_covers_binary64_boundaries_and_shift_paths() {
    use crate::model::Ratio;
    use core::cmp::Ordering::{Equal, Greater, Less};

    let rational = |n, d| Ratio::Rational(Rational::new(n, d).unwrap());
    let bits = |value| Ratio::Real(FiniteF64::from_bits(value).unwrap());

    assert_eq!(
        rational(i64::MIN, 1).numeric_cmp(&bits(0xc3e0_0000_0000_0000)),
        Equal
    );
    assert_eq!(
        rational(i64::MAX, 1).numeric_cmp(&bits(0x43e0_0000_0000_0000)),
        Less
    );
    assert_eq!(
        rational((1_i64 << 53) + 1, 1_u64 << 53).numeric_cmp(&rational(1, 1)),
        Greater
    );
    assert_eq!(
        rational((1_i64 << 53) + 1, 1_u64 << 53).numeric_cmp(&bits(1.0_f64.to_bits())),
        Greater
    );
    assert_eq!(
        rational(i64::MAX, 1).numeric_cmp(&bits(((1_u64 << 62) as f64).to_bits())),
        Greater
    );

    let max_subnormal = bits(0x000f_ffff_ffff_ffff);
    let min_normal = bits(0x0010_0000_0000_0000);
    assert_eq!(max_subnormal.numeric_cmp(&min_normal), Less);
    assert_eq!(rational(0, 1).numeric_cmp(&bits(1)), Less);
    assert_eq!(
        rational(0, 1).numeric_cmp(&bits(0x8000_0000_0000_0001)),
        Greater
    );
    assert_eq!(
        rational(1, u64::MAX).numeric_cmp(&bits(1)),
        Greater,
        "1/u64::MAX is greater than the minimum positive subnormal"
    );
    assert_eq!(
        rational(-1, u64::MAX).numeric_cmp(&bits(0x8000_0000_0000_0001)),
        Less
    );
    assert_eq!(
        rational(i64::MAX, u64::MAX).numeric_cmp(&bits(f64::MAX.to_bits())),
        Less,
        "effective bit-length mismatch exits before shifting"
    );
    assert_eq!(
        rational(1_i64 << 62, 1).numeric_cmp(&bits(((1_u64 << 62) as f64).to_bits())),
        Equal,
        "the equal-effective-bit-length positive-shift path is exact"
    );

    let positive_min_subnormal = bits(1);
    let negative_min_subnormal = bits(0x8000_0000_0000_0001);
    let positive_max_finite = bits(f64::MAX.to_bits());
    let negative_max_finite = bits((-f64::MAX).to_bits());
    assert_eq!(positive_min_subnormal.numeric_cmp(&rational(0, 1)), Greater);
    assert_eq!(negative_min_subnormal.numeric_cmp(&rational(0, 1)), Less);
    assert_eq!(
        positive_max_finite.numeric_cmp(&rational(i64::MAX, 1)),
        Greater
    );
    assert_eq!(
        negative_max_finite.numeric_cmp(&rational(i64::MIN, 1)),
        Less
    );
}

#[test]
fn ratio_numeric_comparison_is_symmetric_transitive_and_distinct_from_model_equality() {
    use crate::model::Ratio;
    use core::cmp::Ordering::{Equal, Greater};
    use std::hash::{Hash, Hasher};

    let values = [
        Ratio::Rational(Rational::new(-3, 2).unwrap()),
        Ratio::Real(FiniteF64::new(-1.5).unwrap()),
        Ratio::Rational(Rational::zero()),
        Ratio::Real(FiniteF64::NEG_ZERO),
        Ratio::Real(FiniteF64::ZERO),
        Ratio::Rational(Rational::new(1, 3).unwrap()),
        Ratio::Real(FiniteF64::new(1.0 / 3.0).unwrap()),
        Ratio::Rational(Rational::new(1, 2).unwrap()),
        Ratio::Real(FiniteF64::new(0.5).unwrap()),
        Ratio::Rational(Rational::new(3, 2).unwrap()),
        Ratio::Real(FiniteF64::new(1.5).unwrap()),
    ];

    for left in &values {
        assert_eq!(left.numeric_cmp(left), Equal);
        for right in &values {
            assert_eq!(
                left.numeric_cmp(right),
                right.numeric_cmp(left).reverse(),
                "comparison direction symmetry"
            );
        }
    }
    for a in &values {
        for b in &values {
            for c in &values {
                if a.numeric_cmp(b) != Greater && b.numeric_cmp(c) != Greater {
                    assert_ne!(a.numeric_cmp(c), Greater, "comparison transitivity");
                }
            }
        }
    }

    for (left, right) in [
        (&values[0], &values[1]),
        (&values[2], &values[3]),
        (&values[2], &values[4]),
        (&values[7], &values[8]),
        (&values[9], &values[10]),
    ] {
        assert_eq!(left.numeric_cmp(right), Equal);
        for third in &values {
            assert_eq!(
                left.numeric_cmp(third),
                right.numeric_cmp(third),
                "numerically equal representations compare equally against third values"
            );
        }
    }

    let rational_three_halves = Ratio::Rational(Rational::new(3, 2).unwrap());
    let rational_six_fourths = Ratio::Rational(Rational::new(6, 4).unwrap());
    assert_eq!(rational_three_halves, rational_six_fourths);
    assert_eq!(
        rational_three_halves.numeric_cmp(&rational_six_fourths),
        Equal
    );

    let rational = Ratio::Rational(Rational::new(3, 2).unwrap());
    let real = Ratio::Real(FiniteF64::new(1.5).unwrap());
    assert_ne!(rational, real);
    assert_eq!(rational.numeric_cmp(&real), Equal);

    let plus_zero = Ratio::Real(FiniteF64::ZERO);
    let minus_zero = Ratio::Real(FiniteF64::NEG_ZERO);
    assert_ne!(plus_zero, minus_zero);
    assert_eq!(plus_zero.numeric_cmp(&minus_zero), Equal);

    fn hash<T: Hash>(value: &T) -> u64 {
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        value.hash(&mut hasher);
        hasher.finish()
    }
    assert_eq!(hash(&rational_three_halves), hash(&rational_six_fourths));
    assert_eq!(rational_three_halves.numeric_cmp(&rational), Equal);
}

fn assert_id_type<T>()
where
    T: Clone
        + core::fmt::Debug
        + core::fmt::Display
        + PartialEq
        + Eq
        + PartialOrd
        + Ord
        + Hash
        + AsRef<str>
        + Borrow<str>
        + From<crate::types::LogicalId>
        + FromStr<Err = LogicalIdError>
        + TryFrom<String, Error = LogicalIdError>,
{
}

macro_rules! check_id {
    ($id:ty) => {{
        assert_id_type::<$id>();

        let parsed = <$id>::from_str("main_graph").unwrap();
        assert_eq!(parsed.as_str(), "main_graph");
        assert_eq!(parsed.as_logical_id().as_str(), "main_graph");
        assert_eq!(parsed.as_ref(), "main_graph");
        assert_eq!(Borrow::<str>::borrow(&parsed), "main_graph");
        assert_eq!(parsed.to_string(), "main_graph");
        assert_eq!(parsed.clone(), parsed);

        let owned = <$id>::try_from("asset_1".to_owned()).unwrap();
        assert_eq!(owned.as_str(), "asset_1");
        let logical = owned.into_logical_id();
        let wrapped: $id = logical.clone().into();
        assert_eq!(wrapped.into_logical_id(), logical);

        assert!(matches!(
            <$id>::from_str("Main"),
            Err(LogicalIdError::InvalidFirstCharacter)
        ));
        assert!(matches!(
            <$id>::try_from("bad.id".to_owned()),
            Err(LogicalIdError::InvalidCharacter { byte_offset: 3 })
        ));
    }};
}

#[test]
fn all_typed_ids_share_the_logical_id_api_and_grammar() {
    check_id!(TuningId);
    check_id!(TempoMapId);
    check_id!(SequenceId);
    check_id!(AssetId);
    check_id!(GraphId);
    check_id!(TargetId);
    check_id!(NodeId);
    check_id!(ParameterId);
    check_id!(InputPortId);
    check_id!(OutputPortId);
    check_id!(NoteEventId);
    check_id!(SequenceInstanceId);
    check_id!(TargetOutputId);
    check_id!(OperationId);
}

#[test]
fn typed_ids_support_order_hash_and_borrowed_btree_lookup() {
    let mut map = BTreeMap::new();
    map.insert(GraphId::from_str("z_graph").unwrap(), 2);
    map.insert(GraphId::from_str("a_graph").unwrap(), 1);
    assert_eq!(map.get("a_graph"), Some(&1));
    assert_eq!(
        map.keys().map(GraphId::as_str).collect::<Vec<_>>(),
        ["a_graph", "z_graph"]
    );

    let first = GraphId::from_str("main_graph").unwrap();
    let same = GraphId::try_from("main_graph".to_owned()).unwrap();
    let mut set = HashSet::new();
    set.insert(first.clone());
    assert!(!set.insert(same));
    assert_eq!(first.cmp(&first), core::cmp::Ordering::Equal);

    let mut left = std::collections::hash_map::DefaultHasher::new();
    let mut right = std::collections::hash_map::DefaultHasher::new();
    first.hash(&mut left);
    first.clone().hash(&mut right);
    assert_eq!(left.finish(), right.finish());
}

#[test]
fn namespaces_are_independent_and_unknown_but_well_formed_ids_are_representable() {
    let graph = GraphId::from_str("shared_name").unwrap();
    let asset = AssetId::from_str("shared_name").unwrap();
    assert_eq!(graph.as_str(), asset.as_str());

    // Typed IDs express syntax and namespace only: references may be dangling,
    // and Catalog membership is not part of OperationId's invariant.
    assert_eq!(
        GraphId::from_str("missing_graph").unwrap().as_str(),
        "missing_graph"
    );
    assert_eq!(
        OperationId::from_str("future_operation").unwrap().as_str(),
        "future_operation"
    );
}

#[test]
fn project_format_version_and_root_types_are_public_from_model() {
    assert_eq!(PROJECT_FORMAT_VERSION, 1);
    let metadata = ProjectMetadata::default();
    let settings = ProjectSettings {
        sample_rate: 48_000,
    };
    let defaults = ProjectDefaults::default();
    assert!(metadata.is_empty());
    assert_eq!(settings.sample_rate, 48_000);
    assert!(defaults.is_empty());
}

#[test]
fn project_metadata_distinguishes_unspecified_empty_and_exact_strings() {
    let empty = ProjectMetadata::default();
    assert_eq!(empty.name, None);
    assert_eq!(empty.description, None);
    assert!(empty.is_empty());

    let specified_empty = ProjectMetadata {
        name: Some(String::new()),
        description: None,
    };
    assert!(!specified_empty.is_empty());
    assert_eq!(specified_empty.name.as_deref(), Some(""));

    let name_only = ProjectMetadata {
        name: Some("Name".to_owned()),
        description: None,
    };
    let description_only = ProjectMetadata {
        name: None,
        description: Some("Description".to_owned()),
    };
    assert!(!name_only.is_empty());
    assert!(!description_only.is_empty());

    let composed = "é".to_owned();
    let decomposed = "e\u{301}".to_owned();
    assert_ne!(composed, decomposed);
    let exact = ProjectMetadata {
        name: Some("  Sketch\n".to_owned()),
        description: Some("説明\r\n with spaces  ".to_owned()),
    };
    assert_eq!(exact.name.as_deref(), Some("  Sketch\n"));
    assert_eq!(exact.description.as_deref(), Some("説明\r\n with spaces  "));

    let clone = exact.clone();
    assert_eq!(exact, clone);
    let mut edited = clone;
    edited.name.as_mut().unwrap().push('!');
    assert_ne!(exact, edited);
    assert_eq!(exact.name.as_deref(), Some("  Sketch\n"));

    assert_ne!(
        ProjectMetadata {
            name: Some(composed),
            description: None,
        },
        ProjectMetadata {
            name: Some(decomposed),
            description: None,
        }
    );
}

#[test]
fn project_settings_preserve_any_u32_sample_rate_including_semantic_errors() {
    let ordinary = ProjectSettings {
        sample_rate: 48_000,
    };
    let invalid_for_runtime = ProjectSettings { sample_rate: 0 };
    let upper_bound = ProjectSettings {
        sample_rate: u32::MAX,
    };
    assert_eq!(ordinary.sample_rate, 48_000);
    assert_eq!(invalid_for_runtime.sample_rate, 0);
    assert_eq!(upper_bound.sample_rate, u32::MAX);
    assert_ne!(ordinary, invalid_for_runtime);
    assert_eq!(ordinary.clone(), ordinary);
}

#[test]
fn project_defaults_preserve_independent_and_unresolved_typed_references() {
    let empty = ProjectDefaults::default();
    assert_eq!(empty.tuning, None);
    assert_eq!(empty.tempo_map, None);
    assert!(empty.is_empty());

    let tuning_only = ProjectDefaults {
        tuning: Some(TuningId::from_str("missing_tuning").unwrap()),
        tempo_map: None,
    };
    assert!(!tuning_only.is_empty());

    let tempo_only = ProjectDefaults {
        tuning: None,
        tempo_map: Some(TempoMapId::from_str("missing_tempo_map").unwrap()),
    };
    assert!(!tempo_only.is_empty());

    let both = ProjectDefaults {
        tuning: tuning_only.tuning.clone(),
        tempo_map: tempo_only.tempo_map.clone(),
    };
    assert!(!both.is_empty());
    assert_eq!(both.clone(), both);

    let mut edited = both.clone();
    edited.tuning = None;
    assert_ne!(edited, both);
    assert_eq!(both.tuning, tuning_only.tuning);
}

#[test]
fn time_position_preserves_coordinate_kind_values_and_unresolved_tempo_maps() {
    let frame_min = TimePosition::Frame(i64::MIN);
    let frame_zero = TimePosition::Frame(0);
    let frame_max = TimePosition::Frame(i64::MAX);
    assert_eq!(frame_min.kind_name(), "frame");
    assert_eq!(frame_zero.kind_name(), "frame");
    assert_eq!(frame_max.kind_name(), "frame");
    assert_ne!(
        frame_zero,
        TimePosition::Seconds(Rational::new(0, 1).unwrap())
    );

    let negative_seconds = TimePosition::Seconds(Rational::new(-3, 4).unwrap());
    assert_eq!(negative_seconds.kind_name(), "seconds");
    assert_eq!(negative_seconds.clone(), negative_seconds);

    let beat = TimePosition::Beat {
        tempo_map: TempoMapId::from_str("missing_tempo_map").unwrap(),
        value: Rational::new(-7, 3).unwrap(),
    };
    assert_eq!(beat.kind_name(), "beat");
    assert_eq!(beat.clone(), beat);
    assert_ne!(
        beat,
        TimePosition::Beat {
            tempo_map: TempoMapId::from_str("another_map").unwrap(),
            value: Rational::new(-7, 3).unwrap(),
        }
    );
}

#[test]
fn time_range_keeps_unvalidated_endpoints_and_allows_independent_editing() {
    let range = TimeRange {
        start: TimePosition::Beat {
            tempo_map: TempoMapId::from_str("map_a").unwrap(),
            value: Rational::new(9, 1).unwrap(),
        },
        end: TimePosition::Frame(-12),
    };
    let mut changed = range.clone();
    changed.end = TimePosition::Seconds(Rational::new(-5, 2).unwrap());
    assert_ne!(range, changed);
    assert_eq!(range.end, TimePosition::Frame(-12));

    let same_endpoint = TimeRange {
        start: TimePosition::Frame(3),
        end: TimePosition::Frame(3),
    };
    let reversed = TimeRange {
        start: TimePosition::Frame(10),
        end: TimePosition::Frame(2),
    };
    let different_maps = TimeRange {
        start: TimePosition::Beat {
            tempo_map: TempoMapId::from_str("map_a").unwrap(),
            value: Rational::new(0, 1).unwrap(),
        },
        end: TimePosition::Beat {
            tempo_map: TempoMapId::from_str("map_b").unwrap(),
            value: Rational::new(-1, 2).unwrap(),
        },
    };
    assert_eq!(same_endpoint.start, same_endpoint.end);
    assert!(matches!(reversed.start, TimePosition::Frame(10)));
    assert_ne!(different_maps.start, different_maps.end);
}

#[test]
fn sampler_range_preserves_empty_reversed_and_boundary_ranges() {
    let ordinary = SamplerRange { start: 2, end: 8 };
    assert_eq!(ordinary.clone(), ordinary);
    assert_ne!(ordinary, SamplerRange { start: 2, end: 9 });
    assert_eq!(SamplerRange { start: 5, end: 5 }.start, 5);
    assert_eq!(SamplerRange { start: 9, end: 1 }.end, 1);
    assert_eq!(
        SamplerRange {
            start: u64::MAX,
            end: u64::MAX
        }
        .start,
        u64::MAX
    );
}

#[test]
fn sampler_loop_tags_are_distinct_and_keep_unvalidated_ranges() {
    let empty_range = SamplerRange { start: 3, end: 3 };
    let one_shot = SamplerLoop::OneShot;
    let forward = SamplerLoop::Forward {
        range: empty_range.clone(),
    };
    let ping_pong = SamplerLoop::PingPong { range: empty_range };
    assert_eq!(one_shot.kind_name(), "one_shot");
    assert_eq!(forward.kind_name(), "forward");
    assert_eq!(ping_pong.kind_name(), "ping_pong");
    assert_ne!(forward, ping_pong);
    assert_eq!(forward.clone(), forward);

    let reversed = SamplerLoop::Forward {
        range: SamplerRange { start: 20, end: 4 },
    };
    assert!(matches!(reversed, SamplerLoop::Forward { .. }));
}

#[test]
fn sine_partial_preserves_finite_values_without_runtime_normalization() {
    let partial = SinePartial {
        frequency_hz: FiniteF64::new(-440.0).unwrap(),
        amplitude: FiniteF64::new(1.0e100).unwrap(),
        phase_cycles: FiniteF64::new(1.5).unwrap(),
    };
    assert_eq!(partial.frequency_hz.get(), -440.0);
    assert_eq!(partial.amplitude.get(), 1.0e100);
    assert_eq!(partial.phase_cycles.get(), 1.5);
    assert_eq!(partial.clone(), partial);

    let positive_zero = SinePartial {
        frequency_hz: FiniteF64::new(0.0).unwrap(),
        amplitude: FiniteF64::new(-2.0).unwrap(),
        phase_cycles: FiniteF64::new(0.0).unwrap(),
    };
    let negative_zero = SinePartial {
        phase_cycles: FiniteF64::new(-0.0).unwrap(),
        ..positive_zero.clone()
    };
    assert_ne!(positive_zero, negative_zero);
    assert_eq!(positive_zero.phase_cycles.to_bits(), 0x0000_0000_0000_0000);
    assert_eq!(negative_zero.phase_cycles.to_bits(), 0x8000_0000_0000_0000);
}

#[test]
fn compressor_knee_keeps_soft_zero_and_negative_width_distinct_from_hard() {
    let hard = CompressorKnee::Hard;
    let soft_zero = CompressorKnee::Soft {
        width_db: FiniteF64::new(0.0).unwrap(),
    };
    let soft_negative = CompressorKnee::Soft {
        width_db: FiniteF64::new(-3.0).unwrap(),
    };
    let soft_negative_zero = CompressorKnee::Soft {
        width_db: FiniteF64::new(-0.0).unwrap(),
    };
    assert_eq!(hard.kind_name(), "hard");
    assert_eq!(soft_zero.kind_name(), "soft");
    assert_eq!(soft_negative.kind_name(), "soft");
    assert_ne!(hard, soft_zero);
    assert_ne!(soft_zero, soft_negative_zero);
    assert_eq!(soft_negative.clone(), soft_negative);
}

#[test]
fn control_definition_variants_preserve_values_and_tags() {
    let positive_zero = ControlDefinition::Constant {
        value: FiniteF64::new(0.0).unwrap(),
    };
    let negative_zero = ControlDefinition::Constant {
        value: FiniteF64::new(-0.0).unwrap(),
    };
    let negative = ControlDefinition::Constant {
        value: FiniteF64::new(-3.5).unwrap(),
    };
    let greater_than_one = ControlDefinition::Constant {
        value: FiniteF64::new(440.0).unwrap(),
    };
    assert_eq!(positive_zero.kind_name(), "constant");
    assert_ne!(positive_zero, negative_zero);
    assert_eq!(negative.clone(), negative);
    assert_eq!(greater_than_one, greater_than_one.clone());
    assert!(matches!(
        &negative,
        ControlDefinition::Constant { value } if value.get() == -3.5
    ));
    assert!(matches!(
        &greater_than_one,
        ControlDefinition::Constant { value } if value.get() == 440.0
    ));

    let curve = ControlDefinition::Curve(ControlCurve::Frame { points: vec![] });
    let samples = ControlDefinition::Samples {
        start: 0,
        values: vec![],
    };
    assert_eq!(curve.kind_name(), "curve");
    assert_eq!(samples.kind_name(), "samples");
    assert_ne!(positive_zero, curve);
    assert_ne!(positive_zero, samples);
    assert_ne!(curve, samples);
}

#[test]
fn control_curves_keep_coordinate_kind_order_duplicates_and_unresolved_maps() {
    fn point<T>(at: T, value: f64, interpolation: ControlInterpolation) -> ControlPoint<T> {
        ControlPoint {
            at,
            value: FiniteF64::new(value).unwrap(),
            interpolation,
        }
    }
    let frame_points = vec![
        point(i64::MAX, 1.0, ControlInterpolation::Step),
        point(i64::MIN, -1.0, ControlInterpolation::Linear),
        point(i64::MIN, 0.5, ControlInterpolation::Step),
    ];
    let frame = ControlCurve::Frame {
        points: frame_points.clone(),
    };
    assert_eq!(frame.time_kind_name(), "frame");
    assert_eq!(
        frame,
        ControlCurve::Frame {
            points: frame_points
        }
    );
    assert_ne!(frame, ControlCurve::Seconds { points: vec![] });

    let seconds = ControlCurve::Seconds {
        points: vec![
            point(
                Rational::new(-1, 3).unwrap(),
                -0.25,
                ControlInterpolation::Linear,
            ),
            point(
                Rational::new(1, 2).unwrap(),
                0.75,
                ControlInterpolation::Step,
            ),
        ],
    };
    assert_eq!(seconds.time_kind_name(), "seconds");
    let empty_seconds = ControlCurve::Seconds { points: vec![] };
    let single_seconds = ControlCurve::Seconds {
        points: vec![point(
            Rational::new(5, 7).unwrap(),
            2.0,
            ControlInterpolation::Linear,
        )],
    };
    assert_ne!(empty_seconds, single_seconds);

    let beat_a = ControlCurve::Beat {
        tempo_map: TempoMapId::from_str("missing_tempo_map").unwrap(),
        points: vec![point(
            Rational::new(-7, 4).unwrap(),
            1.5,
            ControlInterpolation::Linear,
        )],
    };
    let beat_b = ControlCurve::Beat {
        tempo_map: TempoMapId::from_str("another_missing_map").unwrap(),
        points: vec![point(
            Rational::new(-7, 4).unwrap(),
            1.5,
            ControlInterpolation::Linear,
        )],
    };
    assert_eq!(beat_a.time_kind_name(), "beat");
    assert_ne!(beat_a, beat_b);
}

#[test]
fn control_point_interpolation_is_copied_and_last_point_tag_is_preserved() {
    let step = ControlInterpolation::Step;
    let copied = step;
    assert_eq!(copied.as_str(), "step");
    let linear = ControlInterpolation::Linear;
    assert_eq!(linear.as_str(), "linear");
    assert_ne!(step, linear);

    let make_curve = |last_interpolation| ControlCurve::Frame {
        points: vec![
            ControlPoint {
                at: 0_i64,
                value: FiniteF64::new(0.0).unwrap(),
                interpolation: ControlInterpolation::Linear,
            },
            ControlPoint {
                at: 10_i64,
                value: FiniteF64::new(1.0).unwrap(),
                interpolation: last_interpolation,
            },
        ],
    };
    assert_ne!(make_curve(step), make_curve(linear));

    let one_point = ControlCurve::Frame {
        points: vec![ControlPoint {
            at: -1_i64,
            value: FiniteF64::new(0.25).unwrap(),
            interpolation: copied,
        }],
    };
    assert!(matches!(one_point, ControlCurve::Frame { points } if points[0].interpolation == step));
}

#[test]
fn samples_keep_start_empty_state_order_and_signed_zero() {
    let empty_negative_start = ControlDefinition::Samples {
        start: i64::MIN,
        values: vec![],
    };
    let empty_other_start = ControlDefinition::Samples {
        start: i64::MAX,
        values: vec![],
    };
    assert_ne!(empty_negative_start, empty_other_start);
    assert!(matches!(
        &empty_negative_start,
        ControlDefinition::Samples { start: i64::MIN, values } if values.is_empty()
    ));

    let samples = ControlDefinition::Samples {
        start: i64::MAX,
        values: vec![
            FiniteF64::new(0.0).unwrap(),
            FiniteF64::new(-0.0).unwrap(),
            FiniteF64::new(2.0).unwrap(),
        ],
    };
    assert!(matches!(
        &samples,
        ControlDefinition::Samples { start: i64::MAX, values }
            if values[0].to_bits() == 0
                && values[1].to_bits() == 0x8000_0000_0000_0000
                && values[2].get() == 2.0
    ));
    assert_eq!(samples.clone(), samples);
}

#[test]
fn control_model_keeps_empty_curves_and_sample_range_boundaries() {
    let empty_frame = ControlCurve::Frame { points: vec![] };
    let empty_seconds = ControlCurve::Seconds { points: vec![] };
    let empty_beat = ControlCurve::Beat {
        tempo_map: TempoMapId::from_str("unresolved_tempo").unwrap(),
        points: vec![],
    };
    assert!(matches!(empty_frame, ControlCurve::Frame { points } if points.is_empty()));
    assert!(matches!(empty_seconds, ControlCurve::Seconds { points } if points.is_empty()));
    assert!(matches!(empty_beat, ControlCurve::Beat { points, .. } if points.is_empty()));

    let make_point = |at| ControlPoint {
        at,
        value: FiniteF64::ONE,
        interpolation: ControlInterpolation::Step,
    };
    let seconds = ControlCurve::Seconds {
        points: vec![
            make_point(Rational::new(2, 1).unwrap()),
            make_point(Rational::new(1, 1).unwrap()),
            make_point(Rational::new(1, 1).unwrap()),
        ],
    };
    assert!(matches!(seconds, ControlCurve::Seconds { points }
        if points[0].at == Rational::new(2, 1).unwrap()
            && points[1].at == Rational::new(1, 1).unwrap()
            && points[2].at == Rational::new(1, 1).unwrap()));
    let beat = ControlCurve::Beat {
        tempo_map: TempoMapId::from_str("unresolved_tempo").unwrap(),
        points: vec![
            make_point(Rational::new(2, 1).unwrap()),
            make_point(Rational::new(1, 1).unwrap()),
            make_point(Rational::new(1, 1).unwrap()),
        ],
    };
    assert!(matches!(beat, ControlCurve::Beat { points, .. }
        if points[0].at == Rational::new(2, 1).unwrap()
            && points[1].at == Rational::new(1, 1).unwrap()
            && points[2].at == Rational::new(1, 1).unwrap()));
    let mut edited_beat = ControlCurve::Beat {
        tempo_map: TempoMapId::from_str("tempo_a").unwrap(),
        points: vec![],
    };
    let original_beat = edited_beat.clone();
    if let ControlCurve::Beat { tempo_map, .. } = &mut edited_beat {
        *tempo_map = TempoMapId::from_str("tempo_b").unwrap();
    }
    assert_ne!(original_beat, edited_beat);
    assert!(matches!(original_beat, ControlCurve::Beat { tempo_map, .. }
        if tempo_map.as_str() == "tempo_a"));

    for value in [f64::from_bits(1), -f64::from_bits(1), f64::MAX, -f64::MAX] {
        let retained = ControlDefinition::Constant {
            value: FiniteF64::new(value).unwrap(),
        };
        assert!(
            matches!(retained, ControlDefinition::Constant { value: stored }
            if stored.to_bits() == value.to_bits())
        );
    }

    let samples = [
        (-100, 3),
        (0, 0),
        (i64::MIN, 1),
        (i64::MAX, 0),
        (i64::MAX - 1, 1),
        (i64::MAX - 1, 2),
        (i64::MAX, 1),
    ];
    for (start, len) in samples {
        let definition = ControlDefinition::Samples {
            start,
            values: vec![FiniteF64::ONE; len],
        };
        assert!(
            matches!(definition, ControlDefinition::Samples { start: actual, values }
            if actual == start && values.len() == len)
        );
    }
}

#[test]
fn cloned_control_curve_and_samples_can_be_edited_independently() {
    let curve = ControlDefinition::Curve(ControlCurve::Frame {
        points: vec![ControlPoint {
            at: 0_i64,
            value: FiniteF64::new(0.0).unwrap(),
            interpolation: ControlInterpolation::Step,
        }],
    });
    let mut edited_curve = curve.clone();
    if let ControlDefinition::Curve(ControlCurve::Frame { points }) = &mut edited_curve {
        points[0].at = 12;
        points[0].value = FiniteF64::new(1.0).unwrap();
    } else {
        unreachable!("the test value is a frame Curve");
    }
    assert_ne!(curve, edited_curve);
    assert!(matches!(
        curve,
        ControlDefinition::Curve(ControlCurve::Frame { points }) if points[0].at == 0
    ));

    let samples = ControlDefinition::Samples {
        start: -2,
        values: vec![FiniteF64::new(0.25).unwrap()],
    };
    let mut edited_samples = samples.clone();
    if let ControlDefinition::Samples { values, .. } = &mut edited_samples {
        values.push(FiniteF64::new(0.75).unwrap());
        values[0] = FiniteF64::new(-0.25).unwrap();
    } else {
        unreachable!("the test value is Samples");
    }
    assert_ne!(samples, edited_samples);
    assert!(matches!(
        samples,
        ControlDefinition::Samples { start: -2, values } if values.len() == 1
    ));
}

fn typed_literal_fixtures() -> Vec<(&'static str, ParameterType, TypedLiteral)> {
    let enum_choices = || EnumChoices::new(vec!["selected".into()]).unwrap();
    vec![
        ("bool", ParameterType::Bool, TypedLiteral::Bool(true)),
        ("i32", ParameterType::I32, TypedLiteral::I32(-3)),
        ("u32", ParameterType::U32, TypedLiteral::U32(3)),
        ("i64", ParameterType::I64, TypedLiteral::I64(-4)),
        ("u64", ParameterType::U64, TypedLiteral::U64(4)),
        (
            "f64",
            ParameterType::F64,
            TypedLiteral::F64(FiniteF64::new(1.25).unwrap()),
        ),
        (
            "rational",
            ParameterType::Rational,
            TypedLiteral::Rational(Rational::new(3, 2).unwrap()),
        ),
        (
            "string",
            ParameterType::String,
            TypedLiteral::String("text".into()),
        ),
        (
            "array",
            ParameterType::Array(Box::new(ParameterType::I32)),
            TypedLiteral::Array(vec![TypedLiteral::I32(1), TypedLiteral::I32(2)]),
        ),
        (
            "enum",
            ParameterType::Enum(enum_choices()),
            TypedLiteral::Enum("selected".into()),
        ),
        (
            "builtin",
            ParameterType::Builtin(BuiltinType::ControlDefinition),
            TypedLiteral::Builtin(BuiltinValue::ControlDefinition(Box::new(
                ControlDefinition::Constant {
                    value: FiniteF64::new(0.5).unwrap(),
                },
            ))),
        ),
        (
            "frame_count",
            ParameterType::FrameCount,
            TypedLiteral::FrameCount(10),
        ),
        (
            "frame_position",
            ParameterType::FramePosition,
            TypedLiteral::FramePosition(-10),
        ),
        (
            "sample_rate",
            ParameterType::SampleRate,
            TypedLiteral::SampleRate(48_000),
        ),
        (
            "sample",
            ParameterType::Sample,
            TypedLiteral::Sample(i32::MIN),
        ),
        (
            "asset_ref",
            ParameterType::AssetRef,
            TypedLiteral::AssetRef(AssetId::from_str("missing_asset").unwrap()),
        ),
        (
            "tuning_ref",
            ParameterType::TuningRef,
            TypedLiteral::TuningRef(TuningId::from_str("missing_tuning").unwrap()),
        ),
        (
            "tempo_map_ref",
            ParameterType::TempoMapRef,
            TypedLiteral::TempoMapRef(TempoMapId::from_str("missing_tempo").unwrap()),
        ),
        (
            "sequence_ref",
            ParameterType::SequenceRef,
            TypedLiteral::SequenceRef(SequenceId::from_str("missing_sequence").unwrap()),
        ),
        (
            "time_position",
            ParameterType::TimePosition,
            TypedLiteral::TimePosition(TimePosition::Beat {
                tempo_map: TempoMapId::from_str("missing_tempo").unwrap(),
                value: Rational::new(1, 3).unwrap(),
            }),
        ),
    ]
}

fn builtin_value_fixtures() -> Vec<(BuiltinType, BuiltinValue)> {
    vec![
        (
            BuiltinType::ControlDefinition,
            BuiltinValue::ControlDefinition(Box::new(ControlDefinition::Constant {
                value: FiniteF64::new(0.5).unwrap(),
            })),
        ),
        (
            BuiltinType::SamplerRange,
            BuiltinValue::SamplerRange(SamplerRange { start: 5, end: 1 }),
        ),
        (
            BuiltinType::SamplerLoop,
            BuiltinValue::SamplerLoop(SamplerLoop::OneShot),
        ),
        (
            BuiltinType::SinePartial,
            BuiltinValue::SinePartial(SinePartial {
                frequency_hz: FiniteF64::new(-1.0).unwrap(),
                amplitude: FiniteF64::new(2.0).unwrap(),
                phase_cycles: FiniteF64::new(-0.0).unwrap(),
            }),
        ),
        (
            BuiltinType::FormantSynthFormant,
            BuiltinValue::FormantSynthFormant(FormantSynthFormant {
                frequency_hz: FiniteF64::new(730.0).unwrap(),
                bandwidth_hz: FiniteF64::new(80.0).unwrap(),
                amplitude: FiniteF64::new(0.2).unwrap(),
            }),
        ),
        (
            BuiltinType::FormantSynthKeyframe,
            BuiltinValue::FormantSynthKeyframe(FormantSynthKeyframe {
                at_frame: 12,
                formants: vec![FormantSynthFormant {
                    frequency_hz: FiniteF64::new(730.0).unwrap(),
                    bandwidth_hz: FiniteF64::new(80.0).unwrap(),
                    amplitude: FiniteF64::new(0.2).unwrap(),
                }],
            }),
        ),
        (
            BuiltinType::CompressorKnee,
            BuiltinValue::CompressorKnee(CompressorKnee::Soft {
                width_db: FiniteF64::new(-2.0).unwrap(),
            }),
        ),
        (
            BuiltinType::TimeRange,
            BuiltinValue::TimeRange(Box::new(TimeRange {
                start: TimePosition::Frame(10),
                end: TimePosition::Frame(-10),
            })),
        ),
    ]
}

#[test]
fn typed_literal_matches_exactly_one_of_all_twenty_parameter_types() {
    let fixtures = typed_literal_fixtures();
    assert_eq!(fixtures.len(), 20);

    for (literal_index, (literal_name, _, literal)) in fixtures.iter().enumerate() {
        for (type_index, (type_name, parameter_type, _)) in fixtures.iter().enumerate() {
            assert_eq!(
                literal.matches_type(parameter_type),
                literal_index == type_index,
                "literal {literal_name} against ParameterType {type_name}"
            );
        }
    }

    for (_, parameter_type, _) in &fixtures {
        assert!(parameter_type.same_type_as(parameter_type));
    }
}

#[test]
fn builtin_values_match_exactly_one_of_all_eight_builtin_types() {
    let fixtures = builtin_value_fixtures();
    assert_eq!(fixtures.len(), 8);

    for (value_index, (value_type, value)) in fixtures.iter().enumerate() {
        assert_eq!(value.builtin_type(), *value_type);
        for (type_index, (expected_type, _)) in fixtures.iter().enumerate() {
            let literal = TypedLiteral::Builtin(value.clone());
            let expected = ParameterType::Builtin(*expected_type);
            assert_eq!(
                literal.matches_type(&expected),
                value_index == type_index,
                "BuiltinValue {value_type:?} against BuiltinType {expected_type:?}"
            );
        }
    }
}

#[test]
fn enum_literal_membership_is_exact_and_independent_of_choice_order() {
    let choices = EnumChoices::new(vec!["".into(), "Étage".into(), "a ".into()]).unwrap();
    let same_choices_reordered =
        EnumChoices::new(vec!["a ".into(), "".into(), "Étage".into()]).unwrap();

    for (value, expected) in [
        ("", true),
        ("Étage", true),
        ("a ", true),
        ("a", false),
        ("étage", false),
    ] {
        assert_eq!(
            TypedLiteral::Enum(value.into()).matches_type(&ParameterType::Enum(choices.clone())),
            expected,
            "Enum value {value:?}"
        );
        assert_eq!(
            TypedLiteral::Enum(value.into())
                .matches_type(&ParameterType::Enum(same_choices_reordered.clone())),
            expected,
            "reordered Enum choices for {value:?}"
        );
    }

    let composed = TypedLiteral::Enum("é".into());
    let decomposed_choices =
        ParameterType::Enum(EnumChoices::new(vec!["e\u{301}".into()]).unwrap());
    assert!(!composed.matches_type(&decomposed_choices));
    assert!(
        !TypedLiteral::String("Étage".into()).matches_type(&ParameterType::Enum(choices.clone()))
    );
    assert!(!TypedLiteral::Enum("Étage".into()).matches_type(&ParameterType::String));
}

#[test]
fn arrays_recurse_over_every_element_and_empty_arrays_match_any_array_type() {
    let choices = EnumChoices::new(vec!["a".into(), "b".into()]).unwrap();
    let empty = TypedLiteral::Array(vec![]);
    for element_type in [
        ParameterType::I32,
        ParameterType::Enum(choices.clone()),
        ParameterType::Builtin(BuiltinType::TimeRange),
        ParameterType::Array(Box::new(ParameterType::F64)),
    ] {
        assert!(empty.matches_type(&ParameterType::Array(Box::new(element_type))));
    }
    assert!(!empty.matches_type(&ParameterType::I32));

    let matching_nested = TypedLiteral::Array(vec![
        TypedLiteral::Array(vec![]),
        TypedLiteral::Array(vec![TypedLiteral::I32(1), TypedLiteral::I32(2)]),
    ]);
    let nested_type =
        ParameterType::Array(Box::new(ParameterType::Array(Box::new(ParameterType::I32))));
    assert!(matching_nested.matches_type(&nested_type));

    let mixed = TypedLiteral::Array(vec![TypedLiteral::I32(1), TypedLiteral::U32(2)]);
    assert!(!mixed.matches_type(&ParameterType::Array(Box::new(ParameterType::I32))));
    assert!(!mixed.matches_type(&ParameterType::I32));

    let enums = TypedLiteral::Array(vec![TypedLiteral::Enum("a".into())]);
    assert!(
        enums.matches_type(&ParameterType::Array(Box::new(ParameterType::Enum(
            choices,
        ))))
    );

    let builtins = TypedLiteral::Array(vec![TypedLiteral::Builtin(
        builtin_value_fixtures().pop().unwrap().1,
    )]);
    assert!(
        builtins.matches_type(&ParameterType::Array(Box::new(ParameterType::Builtin(
            BuiltinType::TimeRange
        ),)))
    );
    assert!(
        !matching_nested.matches_type(&ParameterType::Array(Box::new(ParameterType::Array(
            Box::new(ParameterType::Array(Box::new(ParameterType::I32)))
        ),)))
    );
}

#[test]
fn type_matching_does_not_apply_semantic_or_reference_validation() {
    let missing_tempo = TempoMapId::from_str("missing_tempo").unwrap();
    let cases = [
        (TypedLiteral::SampleRate(0), ParameterType::SampleRate),
        (
            TypedLiteral::AssetRef(AssetId::from_str("missing_asset").unwrap()),
            ParameterType::AssetRef,
        ),
        (
            TypedLiteral::TuningRef(TuningId::from_str("missing_tuning").unwrap()),
            ParameterType::TuningRef,
        ),
        (
            TypedLiteral::TempoMapRef(missing_tempo.clone()),
            ParameterType::TempoMapRef,
        ),
        (
            TypedLiteral::SequenceRef(SequenceId::from_str("missing_sequence").unwrap()),
            ParameterType::SequenceRef,
        ),
        (
            TypedLiteral::TimePosition(TimePosition::Beat {
                tempo_map: missing_tempo.clone(),
                value: Rational::new(-3, 2).unwrap(),
            }),
            ParameterType::TimePosition,
        ),
        (
            TypedLiteral::Builtin(BuiltinValue::SamplerRange(SamplerRange {
                start: 8,
                end: 2,
            })),
            ParameterType::Builtin(BuiltinType::SamplerRange),
        ),
        (
            TypedLiteral::Builtin(BuiltinValue::ControlDefinition(Box::new(
                ControlDefinition::Curve(ControlCurve::Frame { points: vec![] }),
            ))),
            ParameterType::Builtin(BuiltinType::ControlDefinition),
        ),
        (
            TypedLiteral::Builtin(BuiltinValue::CompressorKnee(CompressorKnee::Soft {
                width_db: FiniteF64::new(-1.0).unwrap(),
            })),
            ParameterType::Builtin(BuiltinType::CompressorKnee),
        ),
        (
            TypedLiteral::Builtin(BuiltinValue::TimeRange(Box::new(TimeRange {
                start: TimePosition::Frame(10),
                end: TimePosition::Seconds(Rational::new(-1, 2).unwrap()),
            }))),
            ParameterType::Builtin(BuiltinType::TimeRange),
        ),
        (
            TypedLiteral::Builtin(BuiltinValue::ControlDefinition(Box::new(
                ControlDefinition::Samples {
                    start: i64::MAX,
                    values: vec![FiniteF64::ONE, FiniteF64::NEG_ZERO],
                },
            ))),
            ParameterType::Builtin(BuiltinType::ControlDefinition),
        ),
    ];
    for (literal, expected) in cases {
        assert!(
            literal.matches_type(&expected),
            "{literal:?} should match {expected:?}"
        );
    }
}

#[test]
fn model_equality_and_clone_preserve_variant_identity_and_owned_data() {
    assert_ne!(
        TypedLiteral::F64(FiniteF64::ZERO),
        TypedLiteral::F64(FiniteF64::NEG_ZERO)
    );
    assert_eq!(
        TypedLiteral::F64(FiniteF64::ONE),
        TypedLiteral::F64(FiniteF64::new(1e0).unwrap())
    );
    assert_eq!(
        TypedLiteral::Rational(Rational::new(1, 2).unwrap()),
        TypedLiteral::Rational(Rational::new(2, 4).unwrap())
    );
    assert_ne!(
        TypedLiteral::Enum("a".into()),
        TypedLiteral::String("a".into())
    );
    assert_ne!(TypedLiteral::I32(1), TypedLiteral::Sample(1));
    assert_ne!(TypedLiteral::U64(10), TypedLiteral::FrameCount(10));
    assert_ne!(
        TypedLiteral::TimePosition(TimePosition::Frame(0)),
        TypedLiteral::TimePosition(TimePosition::Seconds(Rational::new(0, 1).unwrap()))
    );

    let first_box = BuiltinValue::ControlDefinition(Box::new(ControlDefinition::Samples {
        start: 0,
        values: vec![FiniteF64::ZERO],
    }));
    let second_box = BuiltinValue::ControlDefinition(Box::new(ControlDefinition::Samples {
        start: 0,
        values: vec![FiniteF64::ZERO],
    }));
    assert_eq!(first_box, second_box);
    let first_range = BuiltinValue::TimeRange(Box::new(TimeRange {
        start: TimePosition::Frame(0),
        end: TimePosition::Frame(4),
    }));
    let second_range = BuiltinValue::TimeRange(Box::new(TimeRange {
        start: TimePosition::Frame(0),
        end: TimePosition::Frame(4),
    }));
    assert_eq!(first_range, second_range);
    assert_ne!(
        TypedLiteral::Array(vec![TypedLiteral::I32(1), TypedLiteral::I32(2)]),
        TypedLiteral::Array(vec![TypedLiteral::I32(2), TypedLiteral::I32(1)])
    );

    let original = TypedLiteral::Array(vec![
        TypedLiteral::I32(1),
        TypedLiteral::Builtin(BuiltinValue::ControlDefinition(Box::new(
            ControlDefinition::Samples {
                start: 0,
                values: vec![FiniteF64::ZERO],
            },
        ))),
        TypedLiteral::Builtin(BuiltinValue::TimeRange(Box::new(TimeRange {
            start: TimePosition::Frame(0),
            end: TimePosition::Frame(1),
        }))),
    ]);
    let mut clone = original.clone();
    if let TypedLiteral::Array(values) = &mut clone {
        values[0] = TypedLiteral::I32(2);
        if let TypedLiteral::Builtin(BuiltinValue::ControlDefinition(control)) = &mut values[1] {
            if let ControlDefinition::Samples { values, .. } = control.as_mut() {
                values[0] = FiniteF64::ONE;
            }
        }
        if let TypedLiteral::Builtin(BuiltinValue::TimeRange(range)) = &mut values[2] {
            range.end = TimePosition::Frame(2);
        }
    }
    assert_ne!(original, clone);
    assert!(matches!(&original, TypedLiteral::Array(values) if values[0] == TypedLiteral::I32(1)));
    assert!(matches!(
        &original,
        TypedLiteral::Array(values)
            if matches!(&values[1], TypedLiteral::Builtin(BuiltinValue::ControlDefinition(control))
                if matches!(control.as_ref(), ControlDefinition::Samples { values, .. } if values[0] == FiniteF64::ZERO))
    ));

    let curve = TypedLiteral::Builtin(BuiltinValue::ControlDefinition(Box::new(
        ControlDefinition::Curve(ControlCurve::Frame {
            points: vec![ControlPoint {
                at: 3_i64,
                value: FiniteF64::new(0.25).unwrap(),
                interpolation: ControlInterpolation::Linear,
            }],
        }),
    )));
    let mut curve_clone = curve.clone();
    if let TypedLiteral::Builtin(BuiltinValue::ControlDefinition(control)) = &mut curve_clone {
        if let ControlDefinition::Curve(ControlCurve::Frame { points }) = control.as_mut() {
            points[0].at = 9;
            points[0].value = FiniteF64::new(0.75).unwrap();
        }
    }
    assert_ne!(curve, curve_clone);
    assert!(matches!(
        &curve,
        TypedLiteral::Builtin(BuiltinValue::ControlDefinition(control))
            if matches!(control.as_ref(), ControlDefinition::Curve(ControlCurve::Frame { points })
                if points[0].at == 3 && points[0].value == FiniteF64::new(0.25).unwrap())
    ));
}

fn raw_number(lexeme: &str) -> RawLiteral {
    RawLiteral::number(JsonNumberToken::new(lexeme.to_owned()).unwrap()).unwrap()
}

#[test]
fn literal_value_accessors_borrow_and_distinguish_storage_form() {
    let typed = LiteralValue::Typed(TypedLiteral::AssetRef(
        AssetId::from_str("missing_asset").unwrap(),
    ));
    assert!(typed.is_typed());
    assert!(!typed.is_raw());
    let typed_ref = typed.as_typed().unwrap();
    assert!(core::ptr::eq(
        typed_ref,
        match &typed {
            LiteralValue::Typed(value) => value,
            LiteralValue::Raw(_) => unreachable!(),
        }
    ));
    assert!(typed.as_raw().is_none());

    let raw = LiteralValue::Raw(raw_number("1e0"));
    assert!(raw.is_raw());
    assert!(!raw.is_typed());
    let raw_ref = raw.as_raw().unwrap();
    assert!(core::ptr::eq(
        raw_ref,
        match &raw {
            LiteralValue::Raw(value) => value,
            LiteralValue::Typed(_) => unreachable!(),
        }
    ));
    assert_eq!(raw_ref.root().as_number().unwrap().as_str(), "1e0");
    assert!(raw.as_typed().is_none());
}

#[test]
fn literal_value_equality_preserves_variant_and_underlying_representation() {
    let typed = LiteralValue::Typed(TypedLiteral::F64(FiniteF64::ONE));
    assert_eq!(
        typed,
        LiteralValue::Typed(TypedLiteral::F64(FiniteF64::ONE))
    );
    assert_ne!(typed, LiteralValue::Raw(raw_number("1.0")));
    assert_ne!(
        LiteralValue::Typed(TypedLiteral::F64(FiniteF64::ZERO)),
        LiteralValue::Typed(TypedLiteral::F64(FiniteF64::NEG_ZERO)),
    );

    for (left, right) in [("1", "1.0"), ("1.0", "1e0"), ("0", "-0")] {
        assert_ne!(
            LiteralValue::Raw(raw_number(left)),
            LiteralValue::Raw(raw_number(right))
        );
    }

    let array_a = RawLiteral::array(vec![raw_number("1"), raw_number("2")]).unwrap();
    let array_b = RawLiteral::array(vec![raw_number("2"), raw_number("1")]).unwrap();
    assert_ne!(LiteralValue::Raw(array_a), LiteralValue::Raw(array_b));

    let object_a = RawLiteral::object(vec![
        ("z".to_owned(), raw_number("1")),
        ("a".to_owned(), raw_number("2")),
    ])
    .unwrap();
    let object_b = RawLiteral::object(vec![
        ("a".to_owned(), raw_number("2")),
        ("z".to_owned(), raw_number("1")),
    ])
    .unwrap();
    assert_eq!(LiteralValue::Raw(object_a), LiteralValue::Raw(object_b));
}

#[test]
fn literal_value_clone_owns_independent_typed_and_raw_data() {
    let original = LiteralValue::Typed(TypedLiteral::Array(vec![
        TypedLiteral::I32(1),
        TypedLiteral::Builtin(BuiltinValue::ControlDefinition(Box::new(
            ControlDefinition::Samples {
                start: 0,
                values: vec![FiniteF64::ZERO],
            },
        ))),
    ]));
    let mut cloned = original.clone();
    if let LiteralValue::Typed(TypedLiteral::Array(values)) = &mut cloned {
        values[0] = TypedLiteral::I32(2);
        if let TypedLiteral::Builtin(BuiltinValue::ControlDefinition(control)) = &mut values[1] {
            if let ControlDefinition::Samples { values, .. } = control.as_mut() {
                values[0] = FiniteF64::ONE;
            }
        }
    }
    assert_ne!(original, cloned);
    assert!(matches!(
        &original,
        LiteralValue::Typed(TypedLiteral::Array(values))
            if values[0] == TypedLiteral::I32(1)
                && matches!(&values[1], TypedLiteral::Builtin(BuiltinValue::ControlDefinition(control))
                    if matches!(control.as_ref(), ControlDefinition::Samples { values, .. }
                        if values[0] == FiniteF64::ZERO))
    ));

    let raw = LiteralValue::Raw(
        RawLiteral::object(vec![("number".to_owned(), raw_number("1e0"))]).unwrap(),
    );
    let mut raw_clone = raw.clone();
    assert_eq!(raw, raw_clone);
    raw_clone = LiteralValue::Typed(TypedLiteral::Bool(true));
    assert_ne!(raw, raw_clone);
    assert_eq!(
        raw.as_raw()
            .unwrap()
            .root()
            .get("number")
            .unwrap()
            .as_number()
            .unwrap()
            .as_str(),
        "1e0"
    );
}

#[test]
fn analysis_kinds_have_exact_names_and_a_complete_unique_vocabulary() {
    let expected = [
        (AnalysisKind::Peaks, "peaks"),
        (AnalysisKind::Levels, "levels"),
        (AnalysisKind::Waveform, "waveform"),
        (AnalysisKind::Spectrum, "spectrum"),
        (AnalysisKind::Spectrogram, "spectrogram"),
        (AnalysisKind::NoiseFloor, "noise_floor"),
        (AnalysisKind::DynamicRange, "dynamic_range"),
        (AnalysisKind::Loudness, "loudness"),
        (AnalysisKind::PeakNormalization, "peak_normalization"),
    ];
    assert_eq!(AnalysisKind::ALL.len(), expected.len());
    assert_eq!(
        AnalysisKind::ALL.as_slice(),
        &expected.map(|(kind, _)| kind)
    );

    let mut unique = HashSet::new();
    for (kind, name) in expected {
        assert!(unique.insert(kind), "duplicate AnalysisKind {kind:?}");
        assert_eq!(kind.as_str(), name);
        assert_eq!(kind.to_string(), name);
        assert_eq!(AnalysisKind::from_str(name), Ok(kind));
        assert_eq!(AnalysisKind::from_str(kind.as_str()), Ok(kind));
        assert_eq!(kind, AnalysisKind::from_str(name).unwrap());
    }
}

#[test]
fn analysis_kind_names_are_parsed_without_normalization_or_aliases() {
    for invalid in [
        "unknown",
        "",
        "Spectrum",
        "Noise_Floor",
        " spectrum",
        "spectrum ",
        "spectrum\n",
        "noise-floor",
        "analysis/spectrum",
    ] {
        assert_eq!(
            AnalysisKind::from_str(invalid),
            Err(AnalysisKindError),
            "{invalid:?}"
        );
    }

    fn assert_error_trait<T: std::error::Error>() {}
    assert_error_trait::<AnalysisKindError>();
    assert_eq!(AnalysisKindError.to_string(), "unknown Analysis kind name");
}

#[test]
fn port_types_cover_audio_control_and_each_analysis_subtype_once() {
    assert_eq!(PortType::ALL.len(), 11);
    let unique = PortType::ALL.into_iter().collect::<HashSet<_>>();
    assert_eq!(unique.len(), PortType::ALL.len());
    assert!(unique.contains(&PortType::Audio));
    assert!(unique.contains(&PortType::Control));
    assert_eq!(
        PortType::ALL
            .iter()
            .filter_map(PortType::analysis_kind)
            .collect::<HashSet<_>>(),
        AnalysisKind::ALL.into_iter().collect::<HashSet<_>>()
    );

    for kind in AnalysisKind::ALL {
        let matches = PortType::ALL
            .iter()
            .filter(|port| port.analysis_kind() == Some(kind))
            .count();
        assert_eq!(matches, 1, "{kind:?} must occur once in PortType::ALL");
    }

    assert_eq!(PortType::Audio.kind_name(), "audio");
    assert_eq!(PortType::Audio.analysis_kind(), None);
    assert_eq!(PortType::Control.kind_name(), "control");
    assert_eq!(PortType::Control.analysis_kind(), None);
    for port in PortType::ALL {
        if let PortType::Analysis(kind) = port {
            assert_eq!(port.kind_name(), "analysis");
            assert_eq!(port.analysis_kind(), Some(kind));
        }
    }
}

#[test]
fn port_type_equality_is_exact_for_all_121_pairs() {
    let ports = PortType::ALL;
    for (source_index, source) in ports.iter().enumerate() {
        for (destination_index, destination) in ports.iter().enumerate() {
            let expected_equal = source_index == destination_index;
            assert_eq!(
                source == destination,
                expected_equal,
                "{} to {}",
                source_label(*source),
                source_label(*destination)
            );
        }
    }
}

fn source_label(port: PortType) -> String {
    match port {
        PortType::Audio => "audio".to_owned(),
        PortType::Control => "control".to_owned(),
        PortType::Analysis(kind) => format!("analysis/{}", kind.as_str()),
    }
}

#[test]
fn port_and_analysis_types_are_copy_hashable_and_equal_values_hash_equally() {
    fn assert_traits<T: Copy + Clone + Eq + Hash>() {}
    assert_traits::<AnalysisKind>();
    assert_traits::<PortType>();

    fn hash<T: Hash>(value: &T) -> u64 {
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        value.hash(&mut hasher);
        hasher.finish()
    }

    let kind = AnalysisKind::Spectrum;
    let copied_kind = kind;
    assert_eq!(kind, copied_kind);
    let equal_kind = AnalysisKind::from_str(kind.as_str()).unwrap();
    assert_eq!(kind, equal_kind);
    assert_eq!(hash(&kind), hash(&equal_kind));
    let port = PortType::Analysis(kind);
    let copied_port = port;
    assert_eq!(port, copied_port);
    let equal_port = PortType::Analysis(equal_kind);
    assert_eq!(port, equal_port);
    assert_eq!(hash(&port), hash(&equal_port));
}

#[test]
fn node_output_reference_keeps_typed_ids_and_allows_unresolved_targets() {
    let reference = NodeOutputRef {
        node: NodeId::from_str("missing_node").unwrap(),
        port: OutputPortId::from_str("missing_port").unwrap(),
    };
    assert_eq!(reference.node.as_str(), "missing_node");
    assert_eq!(reference.port.as_str(), "missing_port");
}

#[test]
fn node_output_reference_equality_compares_both_id_fields_only() {
    let reference = NodeOutputRef {
        node: NodeId::from_str("oscillator").unwrap(),
        port: OutputPortId::from_str("audio").unwrap(),
    };
    let same_pair = NodeOutputRef {
        node: NodeId::try_from("oscillator".to_owned()).unwrap(),
        port: OutputPortId::try_from("audio".to_owned()).unwrap(),
    };
    assert_eq!(reference, same_pair);
    assert_ne!(
        reference,
        NodeOutputRef {
            node: NodeId::from_str("oscillator").unwrap(),
            port: OutputPortId::from_str("control").unwrap(),
        }
    );
    assert_ne!(
        reference,
        NodeOutputRef {
            node: NodeId::from_str("filter").unwrap(),
            port: OutputPortId::from_str("audio").unwrap(),
        }
    );
    assert_ne!(
        reference,
        NodeOutputRef {
            node: NodeId::from_str("filter").unwrap(),
            port: OutputPortId::from_str("control").unwrap(),
        }
    );
}

#[test]
fn node_output_reference_clone_hash_and_set_use_owned_id_pair() {
    let original = NodeOutputRef {
        node: NodeId::from_str("oscillator").unwrap(),
        port: OutputPortId::from_str("audio").unwrap(),
    };
    let mut cloned = original.clone();
    cloned.node = NodeId::from_str("filter").unwrap();
    cloned.port = OutputPortId::from_str("control").unwrap();
    assert_ne!(original, cloned);
    assert_eq!(original.node.as_str(), "oscillator");
    assert_eq!(original.port.as_str(), "audio");

    let equal = NodeOutputRef {
        node: NodeId::from_str("oscillator").unwrap(),
        port: OutputPortId::from_str("audio").unwrap(),
    };
    let mut set = HashSet::new();
    assert!(set.insert(original));
    assert!(!set.insert(equal));
    assert_eq!(set.len(), 1);
}

#[test]
fn note_fields_have_exact_names_and_round_trip_strictly() {
    let expected = [
        (NoteField::FrequencyHz, "frequency_hz"),
        (NoteField::Amplitude, "amplitude"),
        (NoteField::DurationFrames, "duration_frames"),
        (NoteField::GateFrames, "gate_frames"),
        (NoteField::StartFrame, "start_frame"),
        (
            NoteField::GmPercussionNoteNumber,
            "gm_percussion_note_number",
        ),
    ];
    assert_eq!(NoteField::ALL.len(), expected.len());
    assert_eq!(NoteField::ALL, expected.map(|(field, _)| field));
    assert_eq!(
        NoteField::ALL.iter().copied().collect::<HashSet<_>>().len(),
        6
    );

    for (field, name) in expected {
        assert_eq!(field.as_str(), name);
        assert_eq!(field.to_string(), name);
        assert_eq!(NoteField::from_str(name), Ok(field));
        assert_eq!(field, field.clone());
    }

    for invalid in [
        "",
        "unknown",
        "FrequencyHz",
        "Frequency_Hz",
        " frequency_hz",
        "frequency_hz ",
        "frequency_hz\n",
        "frequency-hz",
        "note_field/frequency_hz",
        "frequency",
        "velocity",
        "pitch",
        "note_id",
    ] {
        assert!(
            NoteField::from_str(invalid).is_err(),
            "accepted {invalid:?}"
        );
    }

    assert_eq!(NoteFieldError.to_string(), "unknown Note Field name");
    fn assert_error<E: std::error::Error>() {}
    assert_error::<NoteFieldError>();
}

#[test]
fn note_fields_have_fixed_semantic_parameter_types() {
    let expected = [
        (NoteField::FrequencyHz, ParameterType::F64),
        (NoteField::Amplitude, ParameterType::F64),
        (NoteField::DurationFrames, ParameterType::FrameCount),
        (NoteField::GateFrames, ParameterType::FrameCount),
        (NoteField::StartFrame, ParameterType::FramePosition),
        (NoteField::GmPercussionNoteNumber, ParameterType::U32),
    ];

    for (field, parameter_type) in expected {
        assert!(field.parameter_type().same_type_as(&parameter_type));
    }
}

#[test]
fn note_field_type_mapping_matches_only_its_declared_types() {
    let parameter_types = vec![
        ParameterType::Bool,
        ParameterType::I32,
        ParameterType::U32,
        ParameterType::I64,
        ParameterType::U64,
        ParameterType::F64,
        ParameterType::Rational,
        ParameterType::String,
        ParameterType::Array(Box::new(ParameterType::I32)),
        ParameterType::Enum(EnumChoices::new(vec!["a".into()]).unwrap()),
        ParameterType::Builtin(BuiltinType::SamplerRange),
        ParameterType::FrameCount,
        ParameterType::FramePosition,
        ParameterType::SampleRate,
        ParameterType::Sample,
        ParameterType::AssetRef,
        ParameterType::TuningRef,
        ParameterType::TempoMapRef,
        ParameterType::SequenceRef,
        ParameterType::TimePosition,
    ];
    let cases = [
        (NoteField::FrequencyHz, 5),
        (NoteField::Amplitude, 5),
        (NoteField::DurationFrames, 11),
        (NoteField::GateFrames, 11),
        (NoteField::StartFrame, 12),
        (NoteField::GmPercussionNoteNumber, 2),
    ];

    for (field, accepted_index) in cases {
        for (index, expected) in parameter_types.iter().enumerate() {
            let matches = field.parameter_type().same_type_as(expected);
            assert_eq!(
                matches,
                index == accepted_index,
                "unexpected type match for {field:?} with {expected:?}"
            );
        }
    }
}

#[test]
fn static_binding_has_three_explicit_kinds_and_accepts_contextual_values() {
    let typed = StaticBinding::Literal(LiteralValue::Typed(TypedLiteral::F64(
        FiniteF64::new(440.0).unwrap(),
    )));
    let raw = StaticBinding::Literal(LiteralValue::Raw(
        RawLiteral::number(JsonNumberToken::new("1e0".to_owned()).unwrap()).unwrap(),
    ));
    let unresolved_parameter = StaticBinding::Parameter(ParameterId::from_str("missing").unwrap());
    let note_fields = NoteField::ALL.map(StaticBinding::NoteField);

    assert_eq!(typed.kind_name(), "literal");
    assert_eq!(raw.kind_name(), "literal");
    assert_eq!(unresolved_parameter.kind_name(), "parameter");
    assert!(
        note_fields
            .iter()
            .all(|binding| binding.kind_name() == "note_field")
    );
    assert_ne!(typed, raw);
}

#[test]
fn static_binding_model_equality_preserves_variant_and_literal_identity() {
    let literal = StaticBinding::Literal(LiteralValue::Typed(TypedLiteral::I32(7)));
    assert_eq!(
        literal,
        StaticBinding::Literal(LiteralValue::Typed(TypedLiteral::I32(7)))
    );
    assert_ne!(
        literal,
        StaticBinding::Parameter(ParameterId::from_str("p").unwrap())
    );
    assert_ne!(literal, StaticBinding::NoteField(NoteField::DurationFrames));

    let parameter = StaticBinding::Parameter(ParameterId::from_str("gain").unwrap());
    assert_eq!(
        parameter,
        StaticBinding::Parameter(ParameterId::from_str("gain").unwrap())
    );
    assert_ne!(
        parameter,
        StaticBinding::Parameter(ParameterId::from_str("volume").unwrap())
    );
    assert_ne!(parameter, StaticBinding::NoteField(NoteField::Amplitude));

    assert_eq!(
        StaticBinding::NoteField(NoteField::DurationFrames),
        StaticBinding::NoteField(NoteField::DurationFrames)
    );
    assert_ne!(
        StaticBinding::NoteField(NoteField::DurationFrames),
        StaticBinding::NoteField(NoteField::GateFrames)
    );

    let positive_zero = StaticBinding::Literal(LiteralValue::Typed(TypedLiteral::F64(
        FiniteF64::new(0.0).unwrap(),
    )));
    let negative_zero = StaticBinding::Literal(LiteralValue::Typed(TypedLiteral::F64(
        FiniteF64::new(-0.0).unwrap(),
    )));
    assert_ne!(positive_zero, negative_zero);

    let raw = |number: &str| {
        StaticBinding::Literal(LiteralValue::Raw(
            RawLiteral::number(JsonNumberToken::new(number.to_owned()).unwrap()).unwrap(),
        ))
    };
    assert_ne!(raw("1"), raw("1.0"));
    assert_ne!(raw("1.0"), raw("1e0"));
    assert_ne!(raw("0"), raw("-0"));
}

#[test]
fn static_binding_clone_keeps_owned_literal_and_reference_data_independent() {
    let array = StaticBinding::Literal(LiteralValue::Typed(TypedLiteral::Array(vec![
        TypedLiteral::I32(1),
    ])));
    let mut cloned_array = array.clone();
    if let StaticBinding::Literal(LiteralValue::Typed(TypedLiteral::Array(values))) =
        &mut cloned_array
    {
        values[0] = TypedLiteral::I32(2);
    } else {
        panic!("expected cloned typed array");
    }
    assert_ne!(array, cloned_array);

    let finite = FiniteF64::new(0.5).unwrap();
    let builtin = StaticBinding::Literal(LiteralValue::Typed(TypedLiteral::Builtin(
        BuiltinValue::ControlDefinition(Box::new(ControlDefinition::Samples {
            start: 0,
            values: vec![finite],
        })),
    )));
    let mut cloned_builtin = builtin.clone();
    if let StaticBinding::Literal(LiteralValue::Typed(TypedLiteral::Builtin(
        BuiltinValue::ControlDefinition(definition),
    ))) = &mut cloned_builtin
    {
        if let ControlDefinition::Samples { values, .. } = definition.as_mut() {
            values[0] = FiniteF64::new(0.75).unwrap();
        } else {
            panic!("expected cloned Samples definition");
        }
    } else {
        panic!("expected cloned ControlDefinition");
    }
    assert_ne!(builtin, cloned_builtin);

    let raw = StaticBinding::Literal(LiteralValue::Raw(
        RawLiteral::number(JsonNumberToken::new("2.00e0".to_owned()).unwrap()).unwrap(),
    ));
    let cloned_raw = raw.clone();
    assert_eq!(raw, cloned_raw);

    let parameter = StaticBinding::Parameter(ParameterId::from_str("source").unwrap());
    let mut cloned_parameter = parameter.clone();
    assert_eq!(parameter, cloned_parameter);
    cloned_parameter = StaticBinding::Parameter(ParameterId::from_str("other").unwrap());
    assert_ne!(parameter, cloned_parameter);

    let original_note_field = StaticBinding::NoteField(NoteField::Amplitude);
    let mut cloned_variant = original_note_field.clone();
    assert_eq!(original_note_field, cloned_variant);
    cloned_variant = StaticBinding::Literal(LiteralValue::Typed(TypedLiteral::F64(finite)));
    assert!(original_note_field.kind_name() == "note_field");
    assert!(cloned_variant.kind_name() == "literal");

    if let StaticBinding::Literal(LiteralValue::Typed(TypedLiteral::Array(values))) = &array {
        assert_eq!(values, &[TypedLiteral::I32(1)]);
    }
    if let StaticBinding::Literal(LiteralValue::Typed(TypedLiteral::Builtin(
        BuiltinValue::ControlDefinition(definition),
    ))) = &builtin
    {
        if let ControlDefinition::Samples { values, .. } = definition.as_ref() {
            assert_eq!(values, &[finite]);
        }
    }
}

#[test]
fn note_field_is_copy_hashable_and_exported_with_static_binding_types() {
    fn assert_copy<T: Copy>() {}
    assert_copy::<NoteField>();

    for field in NoteField::ALL {
        let copied = field;
        assert_eq!(copied, field.clone());
        let mut copied_hasher = std::collections::hash_map::DefaultHasher::new();
        let mut field_hasher = std::collections::hash_map::DefaultHasher::new();
        copied.hash(&mut copied_hasher);
        field.hash(&mut field_hasher);
        assert_eq!(copied_hasher.finish(), field_hasher.finish());
    }
}

#[test]
fn signal_binding_constructs_all_four_kinds_with_exact_tags() {
    let node_output = SignalBinding::NodeOutput(NodeOutputRef {
        node: NodeId::from_str("missing_node").unwrap(),
        port: OutputPortId::from_str("missing_output").unwrap(),
    });
    let graph_input = SignalBinding::GraphInput(InputPortId::from_str("missing_input").unwrap());
    let constant = SignalBinding::Constant(StaticBinding::Literal(LiteralValue::Typed(
        TypedLiteral::F64(FiniteF64::new(0.8).unwrap()),
    )));
    let note_gate = SignalBinding::NoteGate;

    let cases = [
        (node_output, "node_output"),
        (graph_input, "graph_input"),
        (constant, "constant"),
        (note_gate, "note_gate"),
    ];
    for (binding, expected_name) in cases {
        assert_eq!(binding.kind_name(), expected_name);
    }
}

#[test]
fn signal_binding_constant_wraps_every_static_binding_form() {
    let f64_literal = StaticBinding::Literal(LiteralValue::Typed(TypedLiteral::F64(
        FiniteF64::new(440.0).unwrap(),
    )));
    let parameter = StaticBinding::Parameter(ParameterId::from_str("missing_parameter").unwrap());
    let frequency = StaticBinding::NoteField(NoteField::FrequencyHz);
    let amplitude = StaticBinding::NoteField(NoteField::Amplitude);

    for static_binding in [f64_literal.clone(), parameter.clone(), frequency, amplitude] {
        let signal = SignalBinding::Constant(static_binding);
        assert_eq!(signal.kind_name(), "constant");
        assert!(matches!(signal, SignalBinding::Constant(_)));
    }

    // Shared Model representation also permits structurally invalid contexts;
    // construction here does not assert that these are valid Constant values.
    let non_f64 = SignalBinding::Constant(StaticBinding::Literal(LiteralValue::Typed(
        TypedLiteral::I32(1),
    )));
    let raw = SignalBinding::Constant(StaticBinding::Literal(LiteralValue::Raw(
        RawLiteral::number(JsonNumberToken::new("1e0".to_owned()).unwrap()).unwrap(),
    )));
    let frame_count = SignalBinding::Constant(StaticBinding::NoteField(NoteField::DurationFrames));
    let gate_frames = SignalBinding::Constant(StaticBinding::NoteField(NoteField::GateFrames));
    let start_frame = SignalBinding::Constant(StaticBinding::NoteField(NoteField::StartFrame));

    assert!(matches!(non_f64, SignalBinding::Constant(_)));
    assert!(matches!(raw, SignalBinding::Constant(_)));
    assert!(matches!(frame_count, SignalBinding::Constant(_)));
    assert!(matches!(gate_frames, SignalBinding::Constant(_)));
    assert!(matches!(start_frame, SignalBinding::Constant(_)));

    assert!(TypedLiteral::F64(FiniteF64::new(-3.5).unwrap()).matches_type(&ParameterType::F64));
    assert!(!TypedLiteral::I32(1).matches_type(&ParameterType::F64));
    for field in [NoteField::FrequencyHz, NoteField::Amplitude] {
        assert!(field.parameter_type().same_type_as(&ParameterType::F64));
    }
    for field in [
        NoteField::DurationFrames,
        NoteField::GateFrames,
        NoteField::StartFrame,
    ] {
        assert!(!field.parameter_type().same_type_as(&ParameterType::F64));
    }
    assert_eq!(parameter.kind_name(), "parameter");
    assert_eq!(f64_literal.kind_name(), "literal");
}

#[test]
fn signal_binding_equality_compares_variant_and_retained_payload() {
    let variants = [
        SignalBinding::NodeOutput(NodeOutputRef {
            node: NodeId::from_str("node").unwrap(),
            port: OutputPortId::from_str("out").unwrap(),
        }),
        SignalBinding::GraphInput(InputPortId::from_str("input").unwrap()),
        SignalBinding::Constant(StaticBinding::NoteField(NoteField::Amplitude)),
        SignalBinding::NoteGate,
    ];
    for (left_index, left) in variants.iter().enumerate() {
        for (right_index, right) in variants.iter().enumerate() {
            assert_eq!(
                left == right,
                left_index == right_index,
                "variant equality mismatch at {left_index} × {right_index}"
            );
        }
    }

    let output = |node: &str, port: &str| {
        SignalBinding::NodeOutput(NodeOutputRef {
            node: NodeId::from_str(node).unwrap(),
            port: OutputPortId::from_str(port).unwrap(),
        })
    };
    assert_eq!(output("n", "p"), output("n", "p"));
    assert_ne!(output("n", "p"), output("other", "p"));
    assert_ne!(output("n", "p"), output("n", "other"));

    assert_eq!(
        SignalBinding::GraphInput(InputPortId::from_str("in").unwrap()),
        SignalBinding::GraphInput(InputPortId::from_str("in").unwrap())
    );
    assert_ne!(
        SignalBinding::GraphInput(InputPortId::from_str("in").unwrap()),
        SignalBinding::GraphInput(InputPortId::from_str("other").unwrap())
    );

    let raw = |number: &str| {
        SignalBinding::Constant(StaticBinding::Literal(LiteralValue::Raw(
            RawLiteral::number(JsonNumberToken::new(number.to_owned()).unwrap()).unwrap(),
        )))
    };
    assert_ne!(raw("1"), raw("1.0"));
    assert_ne!(raw("1.0"), raw("1e0"));
    assert_ne!(
        SignalBinding::Constant(StaticBinding::Literal(LiteralValue::Typed(
            TypedLiteral::F64(FiniteF64::new(0.0).unwrap()),
        ))),
        SignalBinding::Constant(StaticBinding::Literal(LiteralValue::Typed(
            TypedLiteral::F64(FiniteF64::new(-0.0).unwrap()),
        )))
    );

    assert_eq!(SignalBinding::NoteGate, SignalBinding::NoteGate);
    assert_ne!(
        SignalBinding::NoteGate,
        SignalBinding::Constant(StaticBinding::Literal(LiteralValue::Typed(
            TypedLiteral::F64(FiniteF64::ZERO),
        )))
    );
}

#[test]
fn signal_binding_clone_keeps_references_and_constant_payloads_independent() {
    let node_output = SignalBinding::NodeOutput(NodeOutputRef {
        node: NodeId::from_str("oscillator").unwrap(),
        port: OutputPortId::from_str("audio").unwrap(),
    });
    let mut cloned_output = node_output.clone();
    if let SignalBinding::NodeOutput(reference) = &mut cloned_output {
        reference.node = NodeId::from_str("filter").unwrap();
        reference.port = OutputPortId::from_str("other").unwrap();
    }
    assert_ne!(node_output, cloned_output);
    assert!(matches!(
        &node_output,
        SignalBinding::NodeOutput(NodeOutputRef { node, port })
            if node.as_str() == "oscillator" && port.as_str() == "audio"
    ));

    let graph_input = SignalBinding::GraphInput(InputPortId::from_str("audio_in").unwrap());
    let mut cloned_input = graph_input.clone();
    assert_eq!(graph_input, cloned_input);
    cloned_input = SignalBinding::GraphInput(InputPortId::from_str("other_input").unwrap());
    assert_ne!(graph_input, cloned_input);
    assert!(matches!(&graph_input, SignalBinding::GraphInput(id) if id.as_str() == "audio_in"));

    let parameter_binding = SignalBinding::Constant(StaticBinding::Parameter(
        ParameterId::from_str("gain").unwrap(),
    ));
    let mut cloned_parameter = parameter_binding.clone();
    assert_eq!(parameter_binding, cloned_parameter);
    cloned_parameter = SignalBinding::Constant(StaticBinding::Parameter(
        ParameterId::from_str("other_gain").unwrap(),
    ));
    assert_ne!(parameter_binding, cloned_parameter);

    let mut array_binding = SignalBinding::Constant(StaticBinding::Literal(LiteralValue::Typed(
        TypedLiteral::Array(vec![TypedLiteral::I32(1)]),
    )));
    let mut cloned_array = array_binding.clone();
    if let SignalBinding::Constant(StaticBinding::Literal(LiteralValue::Typed(
        TypedLiteral::Array(values),
    ))) = &mut cloned_array
    {
        values[0] = TypedLiteral::I32(2);
    }
    assert_ne!(array_binding, cloned_array);

    let finite = FiniteF64::new(0.5).unwrap();
    let mut builtin_binding = SignalBinding::Constant(StaticBinding::Literal(LiteralValue::Typed(
        TypedLiteral::Builtin(BuiltinValue::ControlDefinition(Box::new(
            ControlDefinition::Samples {
                start: 0,
                values: vec![finite],
            },
        ))),
    )));
    let mut cloned_builtin = builtin_binding.clone();
    if let SignalBinding::Constant(StaticBinding::Literal(LiteralValue::Typed(
        TypedLiteral::Builtin(BuiltinValue::ControlDefinition(definition)),
    ))) = &mut cloned_builtin
    {
        if let ControlDefinition::Samples { values, .. } = definition.as_mut() {
            values[0] = FiniteF64::new(0.75).unwrap();
        }
    }
    assert_ne!(builtin_binding, cloned_builtin);

    let raw_binding = SignalBinding::Constant(StaticBinding::Literal(LiteralValue::Raw(
        RawLiteral::number(JsonNumberToken::new("1.00e0".to_owned()).unwrap()).unwrap(),
    )));
    assert_eq!(raw_binding, raw_binding.clone());

    array_binding = SignalBinding::NoteGate;
    builtin_binding = SignalBinding::NoteGate;
    assert_eq!(array_binding.kind_name(), "note_gate");
    assert_eq!(builtin_binding.kind_name(), "note_gate");
    assert_eq!(parameter_binding.kind_name(), "constant");
    assert_eq!(graph_input.kind_name(), "graph_input");
}

fn parameter_type_literal_representatives() -> Vec<(&'static str, ParameterType, TypedLiteral, bool)>
{
    vec![
        ("Bool", ParameterType::Bool, TypedLiteral::Bool(true), false),
        ("I32", ParameterType::I32, TypedLiteral::I32(1), true),
        ("U32", ParameterType::U32, TypedLiteral::U32(1), true),
        ("I64", ParameterType::I64, TypedLiteral::I64(1), true),
        ("U64", ParameterType::U64, TypedLiteral::U64(1), true),
        (
            "F64",
            ParameterType::F64,
            TypedLiteral::F64(FiniteF64::ONE),
            true,
        ),
        (
            "Rational",
            ParameterType::Rational,
            TypedLiteral::Rational(Rational::one()),
            true,
        ),
        (
            "String",
            ParameterType::String,
            TypedLiteral::String("value".to_owned()),
            false,
        ),
        (
            "Array<I32>",
            ParameterType::Array(Box::new(ParameterType::I32)),
            TypedLiteral::Array(vec![TypedLiteral::I32(1)]),
            false,
        ),
        (
            "Enum",
            ParameterType::Enum(EnumChoices::new(vec!["one".to_owned()]).unwrap()),
            TypedLiteral::Enum("one".to_owned()),
            false,
        ),
        (
            "Builtin",
            ParameterType::Builtin(BuiltinType::SamplerRange),
            TypedLiteral::Builtin(BuiltinValue::SamplerRange(SamplerRange {
                start: 0,
                end: 1,
            })),
            false,
        ),
        (
            "FrameCount",
            ParameterType::FrameCount,
            TypedLiteral::FrameCount(1),
            true,
        ),
        (
            "FramePosition",
            ParameterType::FramePosition,
            TypedLiteral::FramePosition(1),
            true,
        ),
        (
            "SampleRate",
            ParameterType::SampleRate,
            TypedLiteral::SampleRate(1),
            true,
        ),
        (
            "Sample",
            ParameterType::Sample,
            TypedLiteral::Sample(1),
            true,
        ),
        (
            "AssetRef",
            ParameterType::AssetRef,
            TypedLiteral::AssetRef(AssetId::from_str("asset").unwrap()),
            false,
        ),
        (
            "TuningRef",
            ParameterType::TuningRef,
            TypedLiteral::TuningRef(TuningId::from_str("tuning").unwrap()),
            false,
        ),
        (
            "TempoMapRef",
            ParameterType::TempoMapRef,
            TypedLiteral::TempoMapRef(TempoMapId::from_str("tempo").unwrap()),
            false,
        ),
        (
            "SequenceRef",
            ParameterType::SequenceRef,
            TypedLiteral::SequenceRef(SequenceId::from_str("sequence").unwrap()),
            false,
        ),
        (
            "TimePosition",
            ParameterType::TimePosition,
            TypedLiteral::TimePosition(TimePosition::Frame(1)),
            false,
        ),
    ]
}

#[test]
fn parameter_type_numeric_classification_covers_all_twenty_variants() {
    let representatives = parameter_type_literal_representatives();
    assert_eq!(representatives.len(), 20);

    for (name, parameter_type, literal, expected_numeric) in &representatives {
        assert_eq!(
            parameter_type.is_numeric(),
            *expected_numeric,
            "unexpected numeric classification for {name}"
        );
        assert_eq!(
            literal.numeric_cmp(literal).is_some(),
            *expected_numeric,
            "numeric comparison availability disagrees for {name}"
        );
    }
    assert_eq!(
        representatives
            .iter()
            .filter(|(_, _, _, numeric)| *numeric)
            .count(),
        10
    );
    assert_eq!(
        representatives
            .iter()
            .filter(|(_, _, _, numeric)| !*numeric)
            .count(),
        10
    );

    let nested_numeric_array = ParameterType::Array(Box::new(ParameterType::F64));
    assert!(!nested_numeric_array.is_numeric());
}

#[test]
fn typed_literal_numeric_comparison_matrix_allows_only_same_numeric_variant() {
    let representatives = parameter_type_literal_representatives();
    let mut compared = 0;
    let mut comparable = 0;

    for (left_name, _, left, left_numeric) in &representatives {
        for (right_name, _, right, right_numeric) in &representatives {
            let expected_comparable = left_name == right_name && *left_numeric && *right_numeric;
            let actual = left.numeric_cmp(right);
            assert_eq!(
                actual.is_some(),
                expected_comparable,
                "unexpected numeric comparison for {left_name} × {right_name}"
            );
            if expected_comparable {
                assert_eq!(actual, Some(core::cmp::Ordering::Equal));
                comparable += 1;
            }
            compared += 1;
        }
    }

    assert_eq!(compared, 400);
    assert_eq!(comparable, 10);
    assert_eq!(compared - comparable, 390);
}

#[test]
fn typed_literal_numeric_comparison_orders_integer_boundaries_without_casts() {
    macro_rules! check_integer_order {
        ($min:expr, $zero:expr, $one:expr, $max:expr) => {{
            assert_ne!($min.numeric_cmp(&$zero), Some(core::cmp::Ordering::Greater));
            assert_eq!($zero.numeric_cmp(&$one), Some(core::cmp::Ordering::Less));
            assert_eq!($one.numeric_cmp(&$max), Some(core::cmp::Ordering::Less));
            assert_eq!($max.numeric_cmp(&$max), Some(core::cmp::Ordering::Equal));
        }};
    }

    check_integer_order!(
        TypedLiteral::I32(i32::MIN),
        TypedLiteral::I32(0),
        TypedLiteral::I32(1),
        TypedLiteral::I32(i32::MAX)
    );
    check_integer_order!(
        TypedLiteral::U32(0),
        TypedLiteral::U32(0),
        TypedLiteral::U32(1),
        TypedLiteral::U32(u32::MAX)
    );
    check_integer_order!(
        TypedLiteral::I64(i64::MIN),
        TypedLiteral::I64(0),
        TypedLiteral::I64(1),
        TypedLiteral::I64(i64::MAX)
    );
    check_integer_order!(
        TypedLiteral::U64(0),
        TypedLiteral::U64(0),
        TypedLiteral::U64(1),
        TypedLiteral::U64(u64::MAX)
    );
    check_integer_order!(
        TypedLiteral::FrameCount(0),
        TypedLiteral::FrameCount(0),
        TypedLiteral::FrameCount(1),
        TypedLiteral::FrameCount(u64::MAX)
    );
    check_integer_order!(
        TypedLiteral::FramePosition(i64::MIN),
        TypedLiteral::FramePosition(0),
        TypedLiteral::FramePosition(1),
        TypedLiteral::FramePosition(i64::MAX)
    );
    check_integer_order!(
        TypedLiteral::SampleRate(0),
        TypedLiteral::SampleRate(0),
        TypedLiteral::SampleRate(1),
        TypedLiteral::SampleRate(u32::MAX)
    );
    check_integer_order!(
        TypedLiteral::Sample(i32::MIN),
        TypedLiteral::Sample(0),
        TypedLiteral::Sample(1),
        TypedLiteral::Sample(i32::MAX)
    );

    assert_eq!(
        TypedLiteral::SampleRate(0).numeric_cmp(&TypedLiteral::SampleRate(48_000)),
        Some(core::cmp::Ordering::Less)
    );
    assert_eq!(
        TypedLiteral::FrameCount(12).numeric_cmp(&TypedLiteral::FrameCount(12)),
        Some(core::cmp::Ordering::Equal)
    );
    assert_eq!(
        TypedLiteral::I64(100).numeric_cmp(&TypedLiteral::FramePosition(100)),
        None
    );
}

#[test]
fn typed_literal_numeric_comparison_uses_finite_f64_numeric_order() {
    let positive_zero = TypedLiteral::F64(FiniteF64::ZERO);
    let negative_zero = TypedLiteral::F64(FiniteF64::NEG_ZERO);
    assert_ne!(positive_zero, negative_zero);
    assert_eq!(
        positive_zero.numeric_cmp(&negative_zero),
        Some(core::cmp::Ordering::Equal)
    );

    let positive_subnormal = TypedLiteral::F64(FiniteF64::from_bits(1).unwrap());
    let negative_subnormal = TypedLiteral::F64(FiniteF64::from_bits((1_u64 << 63) | 1).unwrap());
    assert_eq!(
        negative_subnormal.numeric_cmp(&negative_zero),
        Some(core::cmp::Ordering::Less)
    );
    assert_eq!(
        positive_zero.numeric_cmp(&positive_subnormal),
        Some(core::cmp::Ordering::Less)
    );

    let smallest = TypedLiteral::F64(FiniteF64::new(-f64::MAX).unwrap());
    let largest = TypedLiteral::F64(FiniteF64::new(f64::MAX).unwrap());
    assert_eq!(
        smallest.numeric_cmp(&largest),
        Some(core::cmp::Ordering::Less)
    );

    let one = TypedLiteral::F64(FiniteF64::ONE);
    let next = TypedLiteral::F64(FiniteF64::from_bits(1.0_f64.to_bits() + 1).unwrap());
    assert_eq!(one.numeric_cmp(&next), Some(core::cmp::Ordering::Less));
    assert_eq!(next.numeric_cmp(&one), Some(core::cmp::Ordering::Greater));
}

#[test]
fn typed_literal_numeric_comparison_uses_exact_rational_ordering() {
    let negative = TypedLiteral::Rational(Rational::new(-1, 3).unwrap());
    let zero = TypedLiteral::Rational(Rational::zero());
    let positive = TypedLiteral::Rational(Rational::new(1, 3).unwrap());
    assert_eq!(negative.numeric_cmp(&zero), Some(core::cmp::Ordering::Less));
    assert_eq!(zero.numeric_cmp(&positive), Some(core::cmp::Ordering::Less));
    assert_eq!(
        TypedLiteral::Rational(Rational::new(1, 2).unwrap())
            .numeric_cmp(&TypedLiteral::Rational(Rational::new(2, 4).unwrap())),
        Some(core::cmp::Ordering::Equal)
    );

    let exact_lower = TypedLiteral::Rational(Rational::new(9_007_199_254_740_992, 1).unwrap());
    let exact_higher = TypedLiteral::Rational(Rational::new(9_007_199_254_740_993, 1).unwrap());
    assert_eq!(
        exact_lower.numeric_cmp(&exact_higher),
        Some(core::cmp::Ordering::Less)
    );
    assert_eq!(
        FiniteF64::new(9_007_199_254_740_992.0)
            .unwrap()
            .numeric_cmp(FiniteF64::new(9_007_199_254_740_993.0).unwrap()),
        core::cmp::Ordering::Equal
    );
    assert_eq!(
        TypedLiteral::Rational(Rational::new(i64::MIN, 1).unwrap())
            .numeric_cmp(&TypedLiteral::Rational(Rational::new(i64::MAX, 1).unwrap())),
        Some(core::cmp::Ordering::Less)
    );

    let denominator = u64::MAX;
    let signed_min_edge = TypedLiteral::Rational(Rational::new(i64::MIN, denominator).unwrap());
    let signed_min_next = TypedLiteral::Rational(Rational::new(i64::MIN + 1, denominator).unwrap());
    assert_eq!(
        signed_min_edge.numeric_cmp(&signed_min_next),
        Some(core::cmp::Ordering::Less)
    );

    let closest_below_one_a =
        TypedLiteral::Rational(Rational::new(i64::MAX - 1, denominator).unwrap());
    let closest_below_one_b =
        TypedLiteral::Rational(Rational::new(i64::MAX - 2, denominator - 1).unwrap());
    assert_eq!(
        closest_below_one_a.numeric_cmp(&closest_below_one_b),
        Some(core::cmp::Ordering::Greater)
    );

    let small_denominator = TypedLiteral::Rational(Rational::new(1, denominator - 1).unwrap());
    let large_denominator = TypedLiteral::Rational(Rational::new(1, denominator).unwrap());
    assert_eq!(
        large_denominator.numeric_cmp(&small_denominator),
        Some(core::cmp::Ordering::Less)
    );
}

#[test]
fn numeric_comparison_obeys_ordering_laws_within_each_numeric_variant() {
    let integer_sets = [
        vec![
            TypedLiteral::I32(i32::MIN),
            TypedLiteral::I32(0),
            TypedLiteral::I32(i32::MAX),
        ],
        vec![
            TypedLiteral::U32(0),
            TypedLiteral::U32(1),
            TypedLiteral::U32(u32::MAX),
        ],
        vec![
            TypedLiteral::I64(i64::MIN),
            TypedLiteral::I64(0),
            TypedLiteral::I64(i64::MAX),
        ],
        vec![
            TypedLiteral::U64(0),
            TypedLiteral::U64(1),
            TypedLiteral::U64(u64::MAX),
        ],
        vec![
            TypedLiteral::FrameCount(0),
            TypedLiteral::FrameCount(1),
            TypedLiteral::FrameCount(u64::MAX),
        ],
        vec![
            TypedLiteral::FramePosition(i64::MIN),
            TypedLiteral::FramePosition(0),
            TypedLiteral::FramePosition(i64::MAX),
        ],
        vec![
            TypedLiteral::SampleRate(0),
            TypedLiteral::SampleRate(1),
            TypedLiteral::SampleRate(u32::MAX),
        ],
        vec![
            TypedLiteral::Sample(i32::MIN),
            TypedLiteral::Sample(0),
            TypedLiteral::Sample(i32::MAX),
        ],
        vec![
            TypedLiteral::F64(FiniteF64::new(-1.0).unwrap()),
            TypedLiteral::F64(FiniteF64::ZERO),
            TypedLiteral::F64(FiniteF64::ONE),
        ],
        vec![
            TypedLiteral::Rational(Rational::new(-1, 1).unwrap()),
            TypedLiteral::Rational(Rational::zero()),
            TypedLiteral::Rational(Rational::one()),
        ],
    ];

    for values in integer_sets {
        for a in &values {
            assert_eq!(a.numeric_cmp(a), Some(core::cmp::Ordering::Equal));
            for b in &values {
                let ab = a.numeric_cmp(b).unwrap();
                let ba = b.numeric_cmp(a).unwrap();
                assert_eq!(ab, ba.reverse());
            }
        }
        for triple in values.windows(3) {
            let a_le_b = triple[0].numeric_cmp(&triple[1]).unwrap() != core::cmp::Ordering::Greater;
            let b_le_c = triple[1].numeric_cmp(&triple[2]).unwrap() != core::cmp::Ordering::Greater;
            if a_le_b && b_le_c {
                assert_ne!(
                    triple[0].numeric_cmp(&triple[2]),
                    Some(core::cmp::Ordering::Greater)
                );
            }
        }
    }

    assert_eq!(
        TypedLiteral::I32(1).numeric_cmp(&TypedLiteral::Sample(1)),
        None
    );
    assert_eq!(
        TypedLiteral::U32(48_000).numeric_cmp(&TypedLiteral::SampleRate(48_000)),
        None
    );
    assert_eq!(
        TypedLiteral::U64(100).numeric_cmp(&TypedLiteral::FrameCount(100)),
        None
    );
}

#[test]
fn parameter_constraints_default_and_empty_state_depend_only_on_bounds() {
    let defaulted = ParameterConstraints::default();
    assert_eq!(defaulted.min, None);
    assert_eq!(defaulted.max, None);
    assert!(defaulted.is_empty());

    let min_only = ParameterConstraints {
        min: Some(TypedLiteral::I32(1)),
        max: None,
    };
    let max_only = ParameterConstraints {
        min: None,
        max: Some(TypedLiteral::I32(5)),
    };
    let both = ParameterConstraints {
        min: Some(TypedLiteral::I32(1)),
        max: Some(TypedLiteral::I32(5)),
    };
    let fixed = ParameterConstraints {
        min: Some(TypedLiteral::I32(7)),
        max: Some(TypedLiteral::I32(7)),
    };
    assert!(!min_only.is_empty());
    assert!(!max_only.is_empty());
    assert!(!both.is_empty());
    assert!(!fixed.is_empty());
}

#[test]
fn parameter_constraints_preserve_inconsistent_bounds_and_model_equality() {
    let reversed = ParameterConstraints {
        min: Some(TypedLiteral::I32(10)),
        max: Some(TypedLiteral::I32(2)),
    };
    assert!(!reversed.is_empty());
    assert_eq!(reversed.min, Some(TypedLiteral::I32(10)));
    assert_eq!(reversed.max, Some(TypedLiteral::I32(2)));

    let mismatched_types = ParameterConstraints {
        min: Some(TypedLiteral::I32(1)),
        max: Some(TypedLiteral::U32(2)),
    };
    let non_numeric_min = ParameterConstraints {
        min: Some(TypedLiteral::String("lower".to_owned())),
        max: None,
    };
    let non_numeric_max = ParameterConstraints {
        min: None,
        max: Some(TypedLiteral::Bool(true)),
    };
    assert!(!mismatched_types.is_empty());
    assert!(!non_numeric_min.is_empty());
    assert!(!non_numeric_max.is_empty());

    let signed_zero = ParameterConstraints {
        min: Some(TypedLiteral::F64(FiniteF64::ZERO)),
        max: Some(TypedLiteral::F64(FiniteF64::NEG_ZERO)),
    };
    assert_eq!(
        signed_zero
            .min
            .as_ref()
            .unwrap()
            .numeric_cmp(signed_zero.max.as_ref().unwrap()),
        Some(core::cmp::Ordering::Equal)
    );
    assert_ne!(signed_zero.min, signed_zero.max);

    assert_eq!(
        ParameterConstraints {
            min: Some(TypedLiteral::Rational(Rational::new(1, 2).unwrap())),
            max: None,
        },
        ParameterConstraints {
            min: Some(TypedLiteral::Rational(Rational::new(2, 4).unwrap())),
            max: None,
        }
    );
    assert_ne!(ParameterConstraints::default(), min_zero_constraint());
    assert_ne!(
        ParameterConstraints {
            min: Some(TypedLiteral::I32(1)),
            max: Some(TypedLiteral::I32(3)),
        },
        ParameterConstraints {
            min: Some(TypedLiteral::I32(3)),
            max: Some(TypedLiteral::I32(1)),
        }
    );
}

fn min_zero_constraint() -> ParameterConstraints {
    ParameterConstraints {
        min: Some(TypedLiteral::I32(0)),
        max: None,
    }
}

#[test]
fn parameter_constraints_clone_keeps_owned_bounds_independent() {
    let original = ParameterConstraints {
        min: Some(TypedLiteral::String("lower".to_owned())),
        max: Some(TypedLiteral::Array(vec![TypedLiteral::I32(9)])),
    };
    let mut cloned = original.clone();
    assert_eq!(original, cloned);

    cloned.min = Some(TypedLiteral::String("edited".to_owned()));
    cloned.max = None;
    assert_ne!(original, cloned);
    assert_eq!(original.min, Some(TypedLiteral::String("lower".to_owned())));
    assert_eq!(
        original.max,
        Some(TypedLiteral::Array(vec![TypedLiteral::I32(9)]))
    );
}

#[test]
fn parameter_definition_new_is_const_and_initializes_all_optional_fields() {
    const DEFINITION: ParameterDefinition = ParameterDefinition::new(ParameterType::Bool);
    assert_eq!(DEFINITION.parameter_type, ParameterType::Bool);
    assert_eq!(DEFINITION.name, None);
    assert_eq!(DEFINITION.description, None);
    assert_eq!(DEFINITION.unit, None);
    assert!(DEFINITION.constraints.is_empty());
    assert_eq!(DEFINITION.default, None);

    for (name, parameter_type, _, _) in parameter_type_literal_representatives() {
        let definition = ParameterDefinition::new(parameter_type.clone());
        assert_eq!(definition.parameter_type, parameter_type, "{name}");
        assert!(definition.constraints.is_empty(), "{name}");
        assert!(definition.default.is_none(), "{name}");
    }
}

#[test]
fn parameter_definition_public_fields_retain_metadata_and_authored_values() {
    let metadata = [
        String::new(),
        " Frequency ".to_owned(),
        "line one\nline two".to_owned(),
        "周波数".to_owned(),
        "é".to_owned(),
        "e\u{301}".to_owned(),
    ];
    for value in metadata {
        let definition = ParameterDefinition {
            parameter_type: ParameterType::U32,
            name: Some(value.clone()),
            description: Some(value.clone()),
            unit: Some(value.clone()),
            constraints: ParameterConstraints::default(),
            default: Some(TypedLiteral::U32(0)),
        };
        assert_eq!(definition.name.as_deref(), Some(value.as_str()));
        assert_eq!(definition.description.as_deref(), Some(value.as_str()));
        assert_eq!(definition.unit.as_deref(), Some(value.as_str()));
        assert_eq!(definition.default, Some(TypedLiteral::U32(0)));
    }

    let none = ParameterDefinition::new(ParameterType::String);
    let empty = ParameterDefinition {
        name: Some(String::new()),
        ..ParameterDefinition::new(ParameterType::String)
    };
    assert_ne!(none, empty);
    let empty_metadata = ParameterDefinition {
        name: Some(String::new()),
        description: Some(String::new()),
        unit: Some(String::new()),
        ..ParameterDefinition::new(ParameterType::String)
    };
    for definition in [
        ParameterDefinition {
            name: None,
            ..empty_metadata.clone()
        },
        ParameterDefinition {
            description: None,
            ..empty_metadata.clone()
        },
        ParameterDefinition {
            unit: None,
            ..empty_metadata.clone()
        },
    ] {
        assert_ne!(empty_metadata, definition);
    }

    let rich = ParameterDefinition {
        parameter_type: ParameterType::U32,
        name: Some("Input".to_owned()),
        description: Some("A value".to_owned()),
        unit: Some("frames".to_owned()),
        constraints: ParameterConstraints {
            min: Some(TypedLiteral::U32(1)),
            max: Some(TypedLiteral::U32(10)),
        },
        default: Some(TypedLiteral::U32(5)),
    };
    assert_eq!(rich.parameter_type, ParameterType::U32);
    assert_eq!(rich.name.as_deref(), Some("Input"));
    assert_eq!(rich.description.as_deref(), Some("A value"));
    assert_eq!(rich.unit.as_deref(), Some("frames"));
    assert!(!rich.constraints.is_empty());
    assert_eq!(rich.default, Some(TypedLiteral::U32(5)));
}

#[test]
fn parameter_definition_accepts_all_typed_literal_variants_as_authored_defaults() {
    for (name, parameter_type, literal, _) in parameter_type_literal_representatives() {
        let definition = ParameterDefinition {
            default: Some(literal.clone()),
            ..ParameterDefinition::new(parameter_type.clone())
        };
        assert_eq!(definition.default, Some(literal.clone()), "{name}");
        assert!(
            definition
                .default
                .as_ref()
                .unwrap()
                .matches_type(&parameter_type),
            "representative Default for {name} should match"
        );
    }

    let zero = ParameterDefinition {
        parameter_type: ParameterType::I32,
        default: Some(TypedLiteral::I32(0)),
        ..ParameterDefinition::new(ParameterType::I32)
    };
    let absent = ParameterDefinition::new(ParameterType::I32);
    assert_ne!(zero, absent);

    for literal in [
        TypedLiteral::Bool(false),
        TypedLiteral::String(String::new()),
        TypedLiteral::Array(Vec::new()),
        TypedLiteral::F64(FiniteF64::ZERO),
        TypedLiteral::F64(FiniteF64::NEG_ZERO),
    ] {
        let parameter_type = match &literal {
            TypedLiteral::Bool(_) => ParameterType::Bool,
            TypedLiteral::String(_) => ParameterType::String,
            TypedLiteral::Array(_) => ParameterType::Array(Box::new(ParameterType::I32)),
            TypedLiteral::F64(_) => ParameterType::F64,
            _ => unreachable!(),
        };
        let definition = ParameterDefinition {
            default: Some(literal.clone()),
            ..ParameterDefinition::new(parameter_type)
        };
        assert_eq!(definition.default, Some(literal));
    }

    let unresolved_asset = AssetId::from_str("missing_asset").unwrap();
    let definition = ParameterDefinition {
        default: Some(TypedLiteral::AssetRef(unresolved_asset.clone())),
        ..ParameterDefinition::new(ParameterType::AssetRef)
    };
    assert_eq!(
        definition.default,
        Some(TypedLiteral::AssetRef(unresolved_asset))
    );
}

#[test]
fn parameter_definition_reuses_constraints_in_all_four_bound_states() {
    let states = [
        ParameterConstraints::default(),
        ParameterConstraints {
            min: Some(TypedLiteral::U32(1)),
            max: None,
        },
        ParameterConstraints {
            min: None,
            max: Some(TypedLiteral::U32(9)),
        },
        ParameterConstraints {
            min: Some(TypedLiteral::U32(1)),
            max: Some(TypedLiteral::U32(9)),
        },
    ];
    for constraints in states {
        let definition = ParameterDefinition {
            constraints: constraints.clone(),
            ..ParameterDefinition::new(ParameterType::U32)
        };
        assert_eq!(definition.constraints, constraints);
        assert_eq!(definition.constraints.is_empty(), constraints.is_empty());
    }

    let non_numeric_empty = ParameterDefinition {
        constraints: ParameterConstraints::default(),
        ..ParameterDefinition::new(ParameterType::Bool)
    };
    assert!(non_numeric_empty.constraints.is_empty());
}

#[test]
fn parameter_definition_type_edits_preserve_incompatible_authored_data() {
    let mut definition = ParameterDefinition {
        parameter_type: ParameterType::U32,
        name: Some("count".to_owned()),
        description: Some("Unmodified metadata".to_owned()),
        unit: Some("items".to_owned()),
        constraints: ParameterConstraints {
            min: Some(TypedLiteral::U32(1)),
            max: Some(TypedLiteral::U32(8)),
        },
        default: Some(TypedLiteral::U32(4)),
    };
    definition.parameter_type = ParameterType::F64;
    assert_eq!(definition.parameter_type, ParameterType::F64);
    assert_eq!(definition.default, Some(TypedLiteral::U32(4)));
    assert_eq!(definition.constraints.min, Some(TypedLiteral::U32(1)));
    assert_eq!(definition.constraints.max, Some(TypedLiteral::U32(8)));
    assert_eq!(definition.name.as_deref(), Some("count"));
    assert_eq!(
        definition.description.as_deref(),
        Some("Unmodified metadata")
    );
    assert_eq!(definition.unit.as_deref(), Some("items"));
    assert!(
        !definition
            .default
            .as_ref()
            .unwrap()
            .matches_type(&definition.parameter_type)
    );

    let choices_a = EnumChoices::new(vec!["a".to_owned(), "b".to_owned()]).unwrap();
    let mut enum_definition = ParameterDefinition {
        default: Some(TypedLiteral::Enum("b".to_owned())),
        ..ParameterDefinition::new(ParameterType::Enum(choices_a))
    };
    enum_definition.parameter_type =
        ParameterType::Enum(EnumChoices::new(vec!["a".to_owned()]).unwrap());
    assert_eq!(
        enum_definition.default,
        Some(TypedLiteral::Enum("b".to_owned()))
    );
    assert!(
        !enum_definition
            .default
            .as_ref()
            .unwrap()
            .matches_type(&enum_definition.parameter_type)
    );

    let mut array_definition = ParameterDefinition {
        default: Some(TypedLiteral::Array(vec![TypedLiteral::I32(1)])),
        ..ParameterDefinition::new(ParameterType::Array(Box::new(ParameterType::I32)))
    };
    array_definition.parameter_type = ParameterType::Array(Box::new(ParameterType::String));
    assert_eq!(
        array_definition.default,
        Some(TypedLiteral::Array(vec![TypedLiteral::I32(1)]))
    );
    assert!(
        !array_definition
            .default
            .as_ref()
            .unwrap()
            .matches_type(&array_definition.parameter_type)
    );
}

#[test]
fn parameter_definition_preserves_structurally_and_semantically_invalid_states() {
    let mismatched_default = ParameterDefinition {
        default: Some(TypedLiteral::String("wrong type".to_owned())),
        ..ParameterDefinition::new(ParameterType::I32)
    };
    let mismatched_constraints = ParameterDefinition {
        constraints: ParameterConstraints {
            min: Some(TypedLiteral::U32(10)),
            max: Some(TypedLiteral::U32(2)),
        },
        ..ParameterDefinition::new(ParameterType::I32)
    };
    let non_numeric_bounds = ParameterDefinition {
        constraints: ParameterConstraints {
            min: Some(TypedLiteral::Bool(false)),
            max: None,
        },
        ..ParameterDefinition::new(ParameterType::Bool)
    };
    let out_of_range_default = ParameterDefinition {
        constraints: ParameterConstraints {
            min: Some(TypedLiteral::I32(5)),
            max: Some(TypedLiteral::I32(10)),
        },
        default: Some(TypedLiteral::I32(1)),
        ..ParameterDefinition::new(ParameterType::I32)
    };
    for definition in [
        mismatched_default,
        mismatched_constraints,
        non_numeric_bounds,
        out_of_range_default,
    ] {
        assert_eq!(definition.clone(), definition);
    }

    let unresolved_references = [
        (
            ParameterType::TuningRef,
            TypedLiteral::TuningRef(TuningId::from_str("missing_tuning").unwrap()),
        ),
        (
            ParameterType::TempoMapRef,
            TypedLiteral::TempoMapRef(TempoMapId::from_str("missing_tempo").unwrap()),
        ),
        (
            ParameterType::SequenceRef,
            TypedLiteral::SequenceRef(SequenceId::from_str("missing_sequence").unwrap()),
        ),
    ];
    for (parameter_type, default) in unresolved_references {
        let definition = ParameterDefinition {
            default: Some(default.clone()),
            ..ParameterDefinition::new(parameter_type)
        };
        assert_eq!(definition.default, Some(default));
    }
}

#[test]
fn parameter_definition_equality_includes_each_field_and_authored_order() {
    let base = ParameterDefinition {
        parameter_type: ParameterType::Enum(
            EnumChoices::new(vec!["a".to_owned(), "b".to_owned()]).unwrap(),
        ),
        name: Some("name".to_owned()),
        description: Some("description".to_owned()),
        unit: Some("unit".to_owned()),
        constraints: ParameterConstraints::default(),
        default: Some(TypedLiteral::Enum("a".to_owned())),
    };
    assert_eq!(base.clone(), base);
    assert_ne!(
        base,
        ParameterDefinition {
            parameter_type: ParameterType::Enum(
                EnumChoices::new(vec!["b".to_owned(), "a".to_owned()]).unwrap(),
            ),
            ..base.clone()
        }
    );
    let ordered_a = ParameterDefinition::new(ParameterType::Enum(
        EnumChoices::new(vec!["a".to_owned(), "b".to_owned()]).unwrap(),
    ));
    let ordered_b = ParameterDefinition::new(ParameterType::Enum(
        EnumChoices::new(vec!["b".to_owned(), "a".to_owned()]).unwrap(),
    ));
    assert!(
        ordered_a
            .parameter_type
            .same_type_as(&ordered_b.parameter_type)
    );
    assert_ne!(ordered_a, ordered_b);

    let variants = [
        ParameterDefinition {
            parameter_type: ParameterType::I64,
            ..base.clone()
        },
        ParameterDefinition {
            name: None,
            ..base.clone()
        },
        ParameterDefinition {
            description: None,
            ..base.clone()
        },
        ParameterDefinition {
            unit: None,
            ..base.clone()
        },
        ParameterDefinition {
            constraints: ParameterConstraints {
                min: Some(TypedLiteral::I32(0)),
                max: None,
            },
            ..base.clone()
        },
        ParameterDefinition {
            default: None,
            ..base.clone()
        },
    ];
    for definition in variants {
        assert_ne!(base, definition);
    }

    let positive_zero = ParameterDefinition {
        parameter_type: ParameterType::F64,
        default: Some(TypedLiteral::F64(FiniteF64::ZERO)),
        ..ParameterDefinition::new(ParameterType::F64)
    };
    let negative_zero = ParameterDefinition {
        default: Some(TypedLiteral::F64(FiniteF64::NEG_ZERO)),
        ..positive_zero.clone()
    };
    assert_ne!(positive_zero, negative_zero);
}

#[test]
fn parameter_definition_clone_copies_owned_fields_independently() {
    let original = ParameterDefinition {
        parameter_type: ParameterType::Array(Box::new(ParameterType::Builtin(
            BuiltinType::ControlDefinition,
        ))),
        name: Some("authored".to_owned()),
        description: Some("details".to_owned()),
        unit: Some("unit".to_owned()),
        constraints: ParameterConstraints {
            min: Some(TypedLiteral::I32(1)),
            max: Some(TypedLiteral::I32(4)),
        },
        default: Some(TypedLiteral::Array(vec![TypedLiteral::Builtin(
            BuiltinValue::ControlDefinition(Box::new(ControlDefinition::Constant {
                value: FiniteF64::ONE,
            })),
        )])),
    };
    let mut clone = original.clone();
    assert_eq!(original, clone);

    clone.name.as_mut().unwrap().push_str(" edited");
    clone.description = None;
    clone.unit = Some("changed".to_owned());
    clone.parameter_type = ParameterType::Bool;
    clone.constraints.min = None;
    clone.constraints.max = Some(TypedLiteral::I32(20));
    if let Some(TypedLiteral::Array(values)) = clone.default.as_mut() {
        if let TypedLiteral::Builtin(BuiltinValue::ControlDefinition(control)) = &mut values[0] {
            if let ControlDefinition::Constant { value } = control.as_mut() {
                *value = FiniteF64::new(2.0).unwrap();
            }
        }
    }

    assert_eq!(original.name.as_deref(), Some("authored"));
    assert_eq!(original.description.as_deref(), Some("details"));
    assert_eq!(original.unit.as_deref(), Some("unit"));
    assert_eq!(
        original.parameter_type,
        ParameterType::Array(Box::new(ParameterType::Builtin(
            BuiltinType::ControlDefinition
        )))
    );
    assert_eq!(original.constraints.min, Some(TypedLiteral::I32(1)));
    assert_eq!(original.constraints.max, Some(TypedLiteral::I32(4)));
    assert_eq!(
        original.default,
        Some(TypedLiteral::Array(vec![TypedLiteral::Builtin(
            BuiltinValue::ControlDefinition(Box::new(ControlDefinition::Constant {
                value: FiniteF64::ONE,
            })),
        )]))
    );
}

#[test]
fn tempo_map_definition_retains_authored_changes_and_rational_values() {
    use crate::model::{TempoChange, TempoMapDefinition};

    let changes = vec![
        TempoChange {
            at: Rational::new(3, 2).unwrap(),
            bpm: Rational::new(121, 2).unwrap(),
        },
        TempoChange {
            at: Rational::new(-1, 2).unwrap(),
            bpm: Rational::new(0, 1).unwrap(),
        },
        TempoChange {
            at: Rational::zero(),
            bpm: Rational::new(-60, 1).unwrap(),
        },
        TempoChange {
            at: Rational::new(3, 2).unwrap(),
            bpm: Rational::new(121, 2).unwrap(),
        },
        TempoChange {
            at: Rational::new(4, 1).unwrap(),
            bpm: Rational::new(121, 2).unwrap(),
        },
    ];
    let definition = TempoMapDefinition {
        name: Some(String::new()),
        description: Some("  authored\nmap  ".to_owned()),
        base_bpm: Rational::new(-120, 1).unwrap(),
        changes: changes.clone(),
    };

    assert_eq!(definition.name.as_deref(), Some(""));
    assert_eq!(definition.description.as_deref(), Some("  authored\nmap  "));
    assert_eq!(definition.base_bpm, Rational::new(-120, 1).unwrap());
    assert_eq!(definition.changes, changes);
    assert_eq!(definition.changes[0].at, Rational::new(3, 2).unwrap());
    assert_eq!(definition.changes[1].at, Rational::new(-1, 2).unwrap());
    assert_eq!(definition.changes[2].at, Rational::zero());
    assert_eq!(definition.changes[0], definition.changes[3]);
    assert_eq!(definition.changes[3].bpm, definition.changes[4].bpm);

    let fixed = TempoMapDefinition {
        name: None,
        description: None,
        base_bpm: Rational::new(120, 1).unwrap(),
        changes: Vec::new(),
    };
    assert!(fixed.changes.is_empty());
    assert_ne!(fixed.name, Some(String::new()));
}

#[test]
fn tempo_map_definition_preserves_rational_extremes_and_invalid_values() {
    use crate::model::{TempoChange, TempoMapDefinition};

    let minimum = Rational::new(i64::MIN, u64::MAX).unwrap();
    let maximum = Rational::new(i64::MAX, u64::MAX).unwrap();
    let definition = TempoMapDefinition {
        name: None,
        description: None,
        base_bpm: minimum,
        changes: vec![
            TempoChange {
                at: minimum,
                bpm: Rational::zero(),
            },
            TempoChange {
                at: maximum,
                bpm: Rational::new(-1, u64::MAX).unwrap(),
            },
        ],
    };

    assert_eq!(definition.base_bpm, minimum);
    assert_eq!(definition.changes[0].at, minimum);
    assert_eq!(definition.changes[0].bpm, Rational::zero());
    assert_eq!(definition.changes[1].at, maximum);
    assert_eq!(
        definition.changes[1].bpm,
        Rational::new(-1, u64::MAX).unwrap()
    );
}

#[test]
fn tempo_model_equality_and_clone_preserve_order_and_authored_fields() {
    use crate::model::{TempoChange, TempoMapDefinition};

    let first = TempoChange {
        at: Rational::new(-1, 2).unwrap(),
        bpm: Rational::new(90, 1).unwrap(),
    };
    let second = TempoChange {
        at: Rational::new(3, 2).unwrap(),
        bpm: Rational::new(120, 1).unwrap(),
    };
    let base = TempoMapDefinition {
        name: None,
        description: None,
        base_bpm: Rational::new(100, 1).unwrap(),
        changes: vec![first, second],
    };
    assert_eq!(base, base.clone());
    assert_ne!(
        base,
        TempoMapDefinition {
            name: Some(String::new()),
            ..base.clone()
        }
    );
    assert_ne!(
        base,
        TempoMapDefinition {
            name: Some("Name".to_owned()),
            ..base.clone()
        }
    );
    assert_ne!(
        base,
        TempoMapDefinition {
            description: Some("Description".to_owned()),
            ..base.clone()
        }
    );
    assert_ne!(
        base,
        TempoMapDefinition {
            base_bpm: Rational::new(101, 1).unwrap(),
            ..base.clone()
        }
    );

    let mut different_at = base.clone();
    different_at.changes[0].at = Rational::new(-3, 2).unwrap();
    assert_ne!(base, different_at);

    let mut different_bpm = base.clone();
    different_bpm.changes[0].bpm = Rational::new(91, 1).unwrap();
    assert_ne!(base, different_bpm);

    let reversed = TempoMapDefinition {
        changes: vec![second, first],
        ..base.clone()
    };
    assert_ne!(base, reversed);

    let with_redundant_change = TempoMapDefinition {
        changes: vec![first, second, second],
        ..base.clone()
    };
    assert_ne!(base, with_redundant_change);

    let equivalent_rational = TempoMapDefinition {
        base_bpm: Rational::new(200, 2).unwrap(),
        changes: vec![
            TempoChange {
                at: Rational::new(-2, 4).unwrap(),
                bpm: Rational::new(180, 2).unwrap(),
            },
            TempoChange {
                at: Rational::new(6, 4).unwrap(),
                bpm: Rational::new(240, 2).unwrap(),
            },
        ],
        ..base.clone()
    };
    assert_eq!(base, equivalent_rational);

    let mut clone = base.clone();
    clone.name = Some("Edited clone".to_owned());
    clone.changes[0].bpm = Rational::new(60, 1).unwrap();
    clone.changes.push(TempoChange {
        at: Rational::new(8, 1).unwrap(),
        bpm: Rational::new(80, 1).unwrap(),
    });
    assert!(base.name.is_none());
    assert_eq!(base.changes.len(), 2);
    assert_eq!(base.changes[0].bpm, Rational::new(90, 1).unwrap());
}

#[test]
fn tempo_change_copy_hash_and_rational_equality_contracts_hold() {
    use crate::model::TempoChange;
    use core::hash::{Hash, Hasher};
    use std::collections::hash_map::DefaultHasher;

    fn assert_copy<T: Copy>() {}
    fn hash<T: Hash>(value: &T) -> u64 {
        let mut hasher = DefaultHasher::new();
        value.hash(&mut hasher);
        hasher.finish()
    }

    assert_copy::<TempoChange>();
    let reduced = TempoChange {
        at: Rational::new(-1, 2).unwrap(),
        bpm: Rational::new(120, 1).unwrap(),
    };
    let equivalent = TempoChange {
        at: Rational::new(-2, 4).unwrap(),
        bpm: Rational::new(240, 2).unwrap(),
    };
    assert_eq!(reduced, equivalent);
    assert_eq!(hash(&reduced), hash(&equivalent));

    let copied = reduced;
    assert_eq!(copied, reduced);
}

#[test]
fn note_event_retains_authored_fields_without_semantic_normalization() {
    let id: NoteEventId = "note_1".parse().unwrap();
    let degree_note = NoteEvent {
        id: id.clone(),
        start: Rational::new(-3, 2).unwrap(),
        duration: Rational::new(1, 1).unwrap(),
        gate: Rational::new(3, 2).unwrap(),
        pitch: Pitch::Degree(7),
        amplitude: FiniteF64::new(-0.25).unwrap(),

        pan: None,
    };
    assert_eq!(degree_note.start, Rational::new(-3, 2).unwrap());
    assert_eq!(degree_note.duration, Rational::one());
    assert_eq!(degree_note.gate, Rational::new(3, 2).unwrap());
    assert_eq!(degree_note.pitch, Pitch::Degree(7));

    let mut hertz_note = NoteEvent {
        id: id.clone(),
        start: Rational::zero(),
        duration: Rational::zero(),
        gate: Rational::new(-1, 1).unwrap(),
        pitch: Pitch::Hertz(FiniteF64::new(-440.0).unwrap()),
        amplitude: FiniteF64::new(1.5).unwrap(),

        pan: None,
    };
    assert_eq!(
        hertz_note.pitch,
        Pitch::Hertz(FiniteF64::new(-440.0).unwrap())
    );
    assert_eq!(hertz_note.duration, Rational::zero());
    assert_eq!(hertz_note.gate, Rational::new(-1, 1).unwrap());

    hertz_note.pitch = Pitch::Hertz(FiniteF64::ZERO);
    hertz_note.duration = Rational::new(-2, 1).unwrap();
    hertz_note.gate = Rational::new(4, 1).unwrap();
    assert_eq!(hertz_note.id, id);
    assert_eq!(hertz_note.pitch, Pitch::Hertz(FiniteF64::ZERO));
    assert_eq!(hertz_note.duration, Rational::new(-2, 1).unwrap());
    assert_eq!(hertz_note.gate, Rational::new(4, 1).unwrap());

    let overflowing_end = NoteEvent {
        id: "note_overflow".parse().unwrap(),
        start: Rational::new(i64::MAX, 1).unwrap(),
        duration: Rational::new(i64::MAX, 1).unwrap(),
        gate: Rational::zero(),
        pitch: Pitch::Degree(0),
        amplitude: FiniteF64::ZERO,

        pan: None,
    };
    assert_eq!(overflowing_end.start.numerator(), i64::MAX);
    assert_eq!(overflowing_end.duration.numerator(), i64::MAX);
}

#[test]
fn note_event_retains_pitch_rational_and_amplitude_boundaries() {
    let id: NoteEventId = "note_bounds".parse().unwrap();
    for degree in [i64::MIN, i64::MAX] {
        let note = NoteEvent {
            id: id.clone(),
            start: Rational::zero(),
            duration: Rational::one(),
            gate: Rational::one(),
            pitch: Pitch::Degree(degree),
            amplitude: FiniteF64::ZERO,

            pan: None,
        };
        assert_eq!(note.pitch, Pitch::Degree(degree));
    }

    let rational_bounds = [
        Rational::new(i64::MIN, 1).unwrap(),
        Rational::new(i64::MAX, u64::MAX).unwrap(),
        Rational::new(i64::MAX, 1).unwrap(),
    ];
    for (index, value) in rational_bounds.into_iter().enumerate() {
        let note = NoteEvent {
            id: id.clone(),
            start: value,
            duration: Rational::one(),
            gate: Rational::one(),
            pitch: Pitch::Degree(index as i64),
            amplitude: FiniteF64::ZERO,

            pan: None,
        };
        assert_eq!(note.start, value);
    }

    let amplitudes = [
        -2.0,
        0.0,
        -0.0,
        1.5,
        f64::from_bits(1),
        f64::from_bits(0x8000_0000_0000_0001),
        f64::MAX,
        -f64::MAX,
    ];
    for value in amplitudes {
        let note = NoteEvent {
            id: id.clone(),
            start: Rational::zero(),
            duration: Rational::one(),
            gate: Rational::one(),
            pitch: Pitch::Degree(0),
            amplitude: FiniteF64::new(value).unwrap(),

            pan: None,
        };
        assert_eq!(note.amplitude.to_bits(), value.to_bits());
    }

    let positive_zero = NoteEvent {
        id: id.clone(),
        start: Rational::zero(),
        duration: Rational::one(),
        gate: Rational::one(),
        pitch: Pitch::Degree(0),
        amplitude: FiniteF64::ZERO,

        pan: None,
    };
    let negative_zero = NoteEvent {
        amplitude: FiniteF64::NEG_ZERO,
        ..positive_zero.clone()
    };
    assert_ne!(positive_zero, negative_zero);
}

#[test]
fn note_event_model_equality_hash_and_clone_follow_all_fields() {
    fn hash<T: Hash>(value: &T) -> u64 {
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        value.hash(&mut hasher);
        hasher.finish()
    }

    let base = NoteEvent {
        id: "note_equal".parse().unwrap(),
        start: Rational::new(1, 2).unwrap(),
        duration: Rational::new(2, 1).unwrap(),
        gate: Rational::new(3, 2).unwrap(),
        pitch: Pitch::Degree(12),
        amplitude: FiniteF64::new(0.75).unwrap(),

        pan: None,
    };
    let clone = base.clone();
    assert_eq!(base, clone);
    assert_eq!(hash(&base), hash(&clone));

    let variants = [
        NoteEvent {
            id: "other_id".parse().unwrap(),
            ..base.clone()
        },
        NoteEvent {
            start: Rational::new(3, 4).unwrap(),
            ..base.clone()
        },
        NoteEvent {
            duration: Rational::one(),
            ..base.clone()
        },
        NoteEvent {
            gate: Rational::one(),
            ..base.clone()
        },
        NoteEvent {
            pitch: Pitch::Degree(13),
            ..base.clone()
        },
        NoteEvent {
            amplitude: FiniteF64::ONE,
            ..base.clone()
        },
        NoteEvent {
            pan: Some(FiniteF64::new(-0.4).unwrap()),
            ..base.clone()
        },
    ];
    for changed in variants {
        assert_ne!(base, changed);
    }

    let rational_equivalent = NoteEvent {
        start: Rational::new(2, 4).unwrap(),
        ..base.clone()
    };
    assert_eq!(base, rational_equivalent);

    let mut edited_clone = clone;
    edited_clone.id = "edited_id".parse().unwrap();
    edited_clone.pitch = Pitch::Hertz(FiniteF64::new(220.0).unwrap());
    edited_clone.amplitude = FiniteF64::NEG_ZERO;
    assert_eq!(base.id.as_str(), "note_equal");
    assert_eq!(base.pitch, Pitch::Degree(12));
    assert_eq!(base.amplitude.to_bits(), 0.75_f64.to_bits());
}

#[test]
fn sequence_instance_constructor_and_fixed_defaults_match_the_format() {
    let id: SequenceInstanceId = "instance_1".parse().unwrap();
    let sequence: SequenceId = "missing_sequence".parse().unwrap();
    let instance = SequenceInstance::new(id.clone(), sequence.clone());

    assert_eq!(SequenceInstance::DEFAULT_START, Rational::zero());
    assert_eq!(SequenceInstance::DEFAULT_TRANSPOSE, 0);
    assert_eq!(SequenceInstance::DEFAULT_TIME_SCALE, Rational::one());
    assert_eq!(SequenceInstance::DEFAULT_AMPLITUDE_SCALE, FiniteF64::ONE);
    assert_eq!(SequenceInstance::DEFAULT_REPEAT, 1);
    assert_eq!(instance.id, id);
    assert_eq!(instance.sequence, sequence);
    assert!(instance.name.is_none());
    assert!(instance.description.is_none());
    assert_eq!(instance.start, SequenceInstance::DEFAULT_START);
    assert_eq!(instance.transpose, SequenceInstance::DEFAULT_TRANSPOSE);
    assert_eq!(instance.time_scale, SequenceInstance::DEFAULT_TIME_SCALE);
    assert_eq!(
        instance.amplitude_scale,
        SequenceInstance::DEFAULT_AMPLITUDE_SCALE
    );
    assert_eq!(instance.repeat, SequenceInstance::DEFAULT_REPEAT);

    let explicit_defaults = SequenceInstance {
        id: instance.id.clone(),
        sequence: instance.sequence.clone(),
        name: None,
        description: None,
        start: Rational::zero(),
        transpose: 0,
        time_scale: Rational::one(),
        amplitude_scale: FiniteF64::ONE,
        repeat: 1,
        swing: None,
        amplitude_ramp: None,
    };
    assert_eq!(instance, explicit_defaults);
}

#[test]
fn sequence_instance_retains_ids_metadata_and_transforms_verbatim() {
    let id: SequenceInstanceId = "instance_1".parse().unwrap();
    let sequence: SequenceId = "unresolved_sequence".parse().unwrap();
    let mut instance = SequenceInstance::new(id.clone(), sequence.clone());
    assert_eq!(instance.sequence.as_str(), "unresolved_sequence");

    // Instance identity and referenced-definition identity are independent.
    let other_reference = SequenceInstance {
        sequence: "another_sequence".parse().unwrap(),
        ..instance.clone()
    };
    let other_instance_id = SequenceInstance {
        id: "instance_2".parse().unwrap(),
        ..instance.clone()
    };
    assert_ne!(instance, other_reference);
    assert_ne!(instance, other_instance_id);

    instance.name = Some("".to_owned());
    assert_eq!(instance.name.as_deref(), Some(""));
    instance.description = Some("音楽 / 𝄞\n".to_owned());
    assert_eq!(instance.description.as_deref(), Some("音楽 / 𝄞\n"));
    instance.name = Some("  upper voice\r\n ".to_owned());
    assert_eq!(instance.name.as_deref(), Some("  upper voice\r\n "));
    instance.start = Rational::new(-3, 2).unwrap();
    instance.transpose = i64::MIN;
    instance.time_scale = Rational::new(-2, 3).unwrap();
    instance.amplitude_scale = FiniteF64::new(-2.5).unwrap();
    instance.repeat = 0;

    assert_eq!(instance.id, id);
    assert_eq!(instance.sequence, sequence);
    assert_eq!(instance.start, Rational::new(-3, 2).unwrap());
    assert_eq!(instance.transpose, i64::MIN);
    assert_eq!(instance.time_scale, Rational::new(-2, 3).unwrap());
    assert_eq!(instance.amplitude_scale.get(), -2.5);
    assert_eq!(instance.repeat, 0);
}

#[test]
fn sequence_instance_retains_transform_boundaries_and_semantic_errors() {
    let id: SequenceInstanceId = "instance_bounds".parse().unwrap();
    let sequence: SequenceId = "seq_bounds".parse().unwrap();
    let amplitude_values = [
        -1.0,
        0.0,
        -0.0,
        2.0,
        f64::from_bits(1),
        f64::from_bits(0x8000_0000_0000_0001),
        f64::MAX,
        -f64::MAX,
    ];

    for start in [
        Rational::new(-1, 1).unwrap(),
        Rational::zero(),
        Rational::one(),
        Rational::new(i64::MIN, 1).unwrap(),
        Rational::new(i64::MAX, u64::MAX).unwrap(),
        Rational::new(i64::MAX, 1).unwrap(),
    ] {
        let instance = SequenceInstance {
            id: id.clone(),
            sequence: sequence.clone(),
            name: None,
            description: None,
            start,
            transpose: i64::MAX,
            time_scale: Rational::one(),
            amplitude_scale: FiniteF64::ONE,
            repeat: u32::MAX,
            swing: None,
            amplitude_ramp: None,
        };
        assert_eq!(instance.start, start);
    }

    for transpose in [i64::MIN, i64::MAX] {
        assert_eq!(
            SequenceInstance {
                transpose,
                ..SequenceInstance::new(id.clone(), sequence.clone())
            }
            .transpose,
            transpose
        );
    }

    for time_scale in [
        Rational::new(2, 3).unwrap(),
        Rational::zero(),
        Rational::new(-1, 2).unwrap(),
        Rational::new(i64::MIN, 1).unwrap(),
        Rational::new(i64::MAX, u64::MAX).unwrap(),
    ] {
        let instance = SequenceInstance {
            time_scale,
            ..SequenceInstance::new(id.clone(), sequence.clone())
        };
        assert_eq!(instance.time_scale, time_scale);
    }

    for value in amplitude_values {
        let instance = SequenceInstance {
            amplitude_scale: FiniteF64::new(value).unwrap(),
            ..SequenceInstance::new(id.clone(), sequence.clone())
        };
        assert_eq!(instance.amplitude_scale.to_bits(), value.to_bits());
    }
    let positive_zero = SequenceInstance::new(id.clone(), sequence.clone());
    let negative_zero = SequenceInstance {
        amplitude_scale: FiniteF64::NEG_ZERO,
        ..positive_zero.clone()
    };
    assert_ne!(positive_zero, negative_zero);

    for repeat in [0, 1, 2, u32::MAX] {
        let instance = SequenceInstance {
            repeat,
            ..SequenceInstance::new(id.clone(), sequence.clone())
        };
        assert_eq!(instance.repeat, repeat);
    }

    // This combination is stored without applying transforms or doing the
    // Rational arithmetic that a later expansion may find unrepresentable.
    let potential_overflow = SequenceInstance {
        start: Rational::new(i64::MAX, 1).unwrap(),
        time_scale: Rational::new(i64::MAX, 1).unwrap(),
        transpose: i64::MAX,
        amplitude_scale: FiniteF64::new(f64::MAX).unwrap(),
        repeat: u32::MAX,
        ..SequenceInstance::new(id, sequence)
    };
    assert_eq!(potential_overflow.start.numerator(), i64::MAX);
    assert_eq!(potential_overflow.time_scale.numerator(), i64::MAX);
    assert_eq!(potential_overflow.repeat, u32::MAX);
}

#[test]
fn sequence_instance_model_equality_hash_and_clone_follow_all_fields() {
    fn hash<T: Hash>(value: &T) -> u64 {
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        value.hash(&mut hasher);
        hasher.finish()
    }

    let base = SequenceInstance {
        id: "instance_eq".parse().unwrap(),
        sequence: "seq_eq".parse().unwrap(),
        name: Some("Name".to_owned()),
        description: Some("Description".to_owned()),
        start: Rational::new(1, 2).unwrap(),
        transpose: -4,
        time_scale: Rational::new(3, 2).unwrap(),
        amplitude_scale: FiniteF64::new(0.75).unwrap(),
        repeat: 3,
        swing: None,
        amplitude_ramp: None,
    };
    let clone = base.clone();
    assert_eq!(base, clone);
    assert_eq!(hash(&base), hash(&clone));

    let changed = [
        SequenceInstance {
            id: "different_id".parse().unwrap(),
            ..base.clone()
        },
        SequenceInstance {
            sequence: "different_sequence".parse().unwrap(),
            ..base.clone()
        },
        SequenceInstance {
            name: None,
            ..base.clone()
        },
        SequenceInstance {
            description: None,
            ..base.clone()
        },
        SequenceInstance {
            start: Rational::new(2, 3).unwrap(),
            ..base.clone()
        },
        SequenceInstance {
            transpose: 4,
            ..base.clone()
        },
        SequenceInstance {
            time_scale: Rational::new(2, 3).unwrap(),
            ..base.clone()
        },
        SequenceInstance {
            amplitude_scale: FiniteF64::new(0.5).unwrap(),
            ..base.clone()
        },
        SequenceInstance {
            repeat: 4,
            ..base.clone()
        },
    ];
    for value in changed {
        assert_ne!(base, value);
    }

    assert_ne!(
        SequenceInstance {
            name: None,
            ..base.clone()
        },
        SequenceInstance {
            name: Some(String::new()),
            ..base.clone()
        }
    );
    let rational_equivalent = SequenceInstance {
        start: Rational::new(2, 4).unwrap(),
        time_scale: Rational::new(6, 4).unwrap(),
        ..base.clone()
    };
    assert_eq!(base, rational_equivalent);

    let mut edited_clone = clone;
    edited_clone.name.as_mut().unwrap().push_str(" clone");
    edited_clone.description = Some("Edited description".to_owned());
    edited_clone.start = Rational::new(-1, 1).unwrap();
    edited_clone.repeat = 0;
    assert_eq!(base.name.as_deref(), Some("Name"));
    assert_eq!(base.description.as_deref(), Some("Description"));
    assert_eq!(base.start, Rational::new(1, 2).unwrap());
    assert_eq!(base.repeat, 3);
}

#[test]
fn sequence_defaults_default_and_empty_reflect_only_reference_presence() {
    let empty = SequenceDefaults::default();
    let explicit_empty = SequenceDefaults {
        tuning: None,
        tempo_map: None,
    };
    assert!(empty.is_empty());
    assert_eq!(empty, explicit_empty);

    let tuning_only = SequenceDefaults {
        tuning: Some("missing_tuning".parse().unwrap()),
        tempo_map: None,
    };
    assert!(!tuning_only.is_empty());
    let tempo_only = SequenceDefaults {
        tuning: None,
        tempo_map: Some("missing_tempo".parse().unwrap()),
    };
    assert!(!tempo_only.is_empty());
    let both = SequenceDefaults {
        tuning: tuning_only.tuning.clone(),
        tempo_map: tempo_only.tempo_map.clone(),
    };
    assert!(!both.is_empty());

    let mut edited = empty;
    edited.tuning = tuning_only.tuning.clone();
    assert!(!edited.is_empty());
    edited.tuning = None;
    edited.tempo_map = tempo_only.tempo_map.clone();
    assert!(!edited.is_empty());
    edited.tempo_map = None;
    assert!(edited.is_empty());
}

#[test]
fn sequence_defaults_preserve_independent_unresolved_typed_references() {
    let tuning: TuningId = "shared_spelling".parse().unwrap();
    let tempo_map: TempoMapId = "shared_spelling".parse().unwrap();
    let defaults = SequenceDefaults {
        tuning: Some(tuning.clone()),
        tempo_map: Some(tempo_map.clone()),
    };

    assert_eq!(
        defaults.tuning.as_ref().unwrap().as_str(),
        "shared_spelling"
    );
    assert_eq!(
        defaults.tempo_map.as_ref().unwrap().as_str(),
        "shared_spelling"
    );

    // Changing one reference leaves the other reference intact.
    let mut changed_tuning = defaults.clone();
    changed_tuning.tuning = Some("another_tuning".parse().unwrap());
    assert_eq!(changed_tuning.tempo_map, Some(tempo_map.clone()));
    assert_ne!(changed_tuning, defaults);
    let mut changed_tempo = defaults.clone();
    changed_tempo.tempo_map = Some("another_tempo".parse().unwrap());
    assert_eq!(changed_tempo.tuning, Some(tuning));
    assert_ne!(changed_tempo, defaults);

    // Unspecified and explicitly unresolved are distinct authored states.
    assert_ne!(
        SequenceDefaults::default(),
        SequenceDefaults {
            tuning: Some("not_defined".parse().unwrap()),
            tempo_map: None,
        }
    );
}

#[test]
fn sequence_defaults_equality_and_clone_follow_authored_references() {
    let defaults = SequenceDefaults {
        tuning: Some("tuning_one".parse().unwrap()),
        tempo_map: Some("tempo_one".parse().unwrap()),
    };
    let clone = defaults.clone();
    assert_eq!(defaults, clone);

    let different_tuning = SequenceDefaults {
        tuning: Some("tuning_two".parse().unwrap()),
        ..defaults.clone()
    };
    assert_ne!(defaults, different_tuning);
    let different_tempo = SequenceDefaults {
        tempo_map: Some("tempo_two".parse().unwrap()),
        ..defaults.clone()
    };
    assert_ne!(defaults, different_tempo);

    let mut edited_clone = clone;
    edited_clone.tuning = None;
    edited_clone.tempo_map = None;
    assert_eq!(defaults.tuning.as_ref().unwrap().as_str(), "tuning_one");
    assert_eq!(defaults.tempo_map.as_ref().unwrap().as_str(), "tempo_one");
    assert!(!defaults.is_empty());
    assert!(edited_clone.is_empty());
}

#[test]
fn sequence_definition_constructor_and_literal_follow_the_project_model() {
    let length = Rational::new(4, 1).unwrap();
    let mut sequence = SequenceDefinition::new(length);
    assert_eq!(sequence.length, length);
    assert!(sequence.name.is_none());
    assert!(sequence.description.is_none());
    assert!(sequence.defaults.is_empty());
    assert!(sequence.notes.is_empty());
    assert!(sequence.instances.is_empty());

    let explicit = SequenceDefinition {
        name: None,
        description: None,
        defaults: SequenceDefaults::default(),
        length,
        notes: Vec::new(),
        instances: Vec::new(),
    };
    assert_eq!(sequence, explicit);

    sequence.name = Some("Verse".to_owned());
    sequence.defaults.tuning = Some("missing_tuning".parse().unwrap());
    sequence.notes.push(NoteEvent {
        id: "intro_note".parse().unwrap(),
        start: Rational::new(-1, 4).unwrap(),
        duration: Rational::one(),
        gate: Rational::new(3, 2).unwrap(),
        pitch: Pitch::Degree(0),
        amplitude: FiniteF64::ONE,

        pan: None,
    });
    sequence.instances.push(SequenceInstance::new(
        "child_use".parse().unwrap(),
        "missing_child".parse().unwrap(),
    ));
    assert_eq!(sequence.name.as_deref(), Some("Verse"));
    assert_eq!(
        sequence.defaults.tuning.as_ref().unwrap().as_str(),
        "missing_tuning"
    );
    assert_eq!(sequence.notes.len(), 1);
    assert_eq!(sequence.instances.len(), 1);

    for value in [
        Rational::one(),
        Rational::zero(),
        Rational::new(-1, 1).unwrap(),
    ] {
        assert_eq!(SequenceDefinition::new(value).length, value);
    }
    assert_eq!(
        SequenceDefinition::new(Rational::new(i64::MIN, 1).unwrap())
            .length
            .numerator(),
        i64::MIN
    );
    assert_eq!(
        SequenceDefinition::new(Rational::new(i64::MAX, u64::MAX).unwrap()).length,
        Rational::new(i64::MAX, u64::MAX).unwrap()
    );
}

#[test]
fn sequence_definition_length_and_events_remain_independent() {
    let note = |id: &str, start, duration, gate| NoteEvent {
        id: id.parse().unwrap(),
        start: Rational::new(start, 1).unwrap(),
        duration: Rational::new(duration, 1).unwrap(),
        gate: Rational::new(gate, 1).unwrap(),
        pitch: Pitch::Hertz(FiniteF64::ZERO),
        amplitude: FiniteF64::ZERO,

        pan: None,
    };
    let mut sequence = SequenceDefinition::new(Rational::zero());
    sequence.notes = vec![note("negative_start", -1, 2, 3), note("past_end", 4, 3, 0)];
    let mut outside_instance = SequenceInstance::new(
        "outside".parse().unwrap(),
        "unresolved_sequence".parse().unwrap(),
    );
    outside_instance.start = Rational::new(9, 1).unwrap();
    outside_instance.repeat = 0;
    sequence.instances.push(outside_instance);

    let original_notes = sequence.notes.clone();
    let original_instances = sequence.instances.clone();
    assert_eq!(sequence.length, Rational::zero());
    assert_eq!(sequence.notes[0].start, Rational::new(-1, 1).unwrap());
    assert_eq!(sequence.notes[0].gate, Rational::new(3, 1).unwrap());
    assert_eq!(sequence.notes[1].start, Rational::new(4, 1).unwrap());
    assert_eq!(sequence.instances[0].start, Rational::new(9, 1).unwrap());

    sequence.length = Rational::one();
    assert_eq!(sequence.notes, original_notes);
    assert_eq!(sequence.instances, original_instances);
    sequence.notes.push(note("at_zero_length", 20, -2, -3));
    sequence.instances.push(SequenceInstance::new(
        "second_outside".parse().unwrap(),
        "unresolved_sequence".parse().unwrap(),
    ));
    assert_eq!(sequence.length, Rational::one());

    let zero_length_with_note = SequenceDefinition {
        length: Rational::zero(),
        notes: vec![note("zero_length_note", 0, 1, 1)],
        ..SequenceDefinition::new(Rational::zero())
    };
    assert_eq!(zero_length_with_note.notes.len(), 1);
    assert_eq!(zero_length_with_note.length, Rational::zero());
}

#[test]
fn sequence_definition_retains_note_instance_order_and_duplicate_ids() {
    let note = |id: &str, start| NoteEvent {
        id: id.parse().unwrap(),
        start: Rational::new(start, 1).unwrap(),
        duration: Rational::one(),
        gate: Rational::one(),
        pitch: Pitch::Degree(0),
        amplitude: FiniteF64::ONE,

        pan: None,
    };
    let instance = |id: &str, sequence: &str, start| {
        let mut instance = SequenceInstance::new(id.parse().unwrap(), sequence.parse().unwrap());
        instance.start = Rational::new(start, 1).unwrap();
        instance
    };
    let sequence = SequenceDefinition {
        name: None,
        description: None,
        defaults: SequenceDefaults::default(),
        length: Rational::new(8, 1).unwrap(),
        notes: vec![
            note("same_note_id", 3),
            note("same_note_id", 1),
            note("other_note", 1),
            note("shared_text", 2),
        ],
        instances: vec![
            instance("same_instance_id", "missing_sequence", 4),
            instance("same_instance_id", "missing_sequence", 1),
            instance("third_instance", "missing_sequence", 1),
            instance("shared_text", "missing_sequence", 2),
        ],
    };

    assert_eq!(
        sequence
            .notes
            .iter()
            .map(|note| (note.id.as_str(), note.start.numerator()))
            .collect::<Vec<_>>(),
        [
            ("same_note_id", 3),
            ("same_note_id", 1),
            ("other_note", 1),
            ("shared_text", 2),
        ]
    );
    assert_eq!(
        sequence
            .instances
            .iter()
            .map(|instance| (instance.id.as_str(), instance.start.numerator()))
            .collect::<Vec<_>>(),
        [
            ("same_instance_id", 4),
            ("same_instance_id", 1),
            ("third_instance", 1),
            ("shared_text", 2),
        ]
    );
    assert_eq!(
        sequence.notes[3].id.as_str(),
        sequence.instances[3].id.as_str()
    );
    assert!(
        sequence
            .instances
            .iter()
            .all(|instance| instance.sequence.as_str() == "missing_sequence")
    );
}

#[test]
fn sequence_definition_retains_metadata_and_sequence_defaults() {
    let base = SequenceDefinition::new(Rational::zero());
    let empty_name = SequenceDefinition {
        name: Some(String::new()),
        ..base.clone()
    };
    assert_ne!(base, empty_name);
    let empty_description = SequenceDefinition {
        description: Some(String::new()),
        ..base.clone()
    };
    assert_ne!(base, empty_description);

    let unicode = SequenceDefinition {
        name: Some("音楽 🎵".to_owned()),
        description: Some("  line one\nline two\r\n".to_owned()),
        ..base
    };
    assert_eq!(unicode.name.as_deref(), Some("音楽 🎵"));
    assert_eq!(
        unicode.description.as_deref(),
        Some("  line one\nline two\r\n")
    );

    let defaults = SequenceDefaults {
        tuning: Some("unresolved_tuning".parse().unwrap()),
        tempo_map: Some("unresolved_tempo".parse().unwrap()),
    };
    let sequence = SequenceDefinition {
        defaults: defaults.clone(),
        ..SequenceDefinition::new(Rational::one())
    };
    assert_eq!(sequence.defaults, defaults);
    assert_eq!(
        sequence.defaults.tuning.as_ref().unwrap().as_str(),
        "unresolved_tuning"
    );
    assert_eq!(
        sequence.defaults.tempo_map.as_ref().unwrap().as_str(),
        "unresolved_tempo"
    );
}

#[test]
fn sequence_definition_equality_capacity_and_clone_follow_model_contents() {
    fn make_note(id: &str, start: i64) -> NoteEvent {
        NoteEvent {
            id: id.parse().unwrap(),
            start: Rational::new(start, 1).unwrap(),
            duration: Rational::one(),
            gate: Rational::one(),
            pitch: Pitch::Degree(start),
            amplitude: FiniteF64::ONE,
            pan: None,
        }
    }
    fn make_instance(id: &str, sequence: &str, start: i64) -> SequenceInstance {
        let mut value = SequenceInstance::new(id.parse().unwrap(), sequence.parse().unwrap());
        value.start = Rational::new(start, 1).unwrap();
        value
    }

    let base = SequenceDefinition {
        name: Some("Sequence".to_owned()),
        description: Some("Description".to_owned()),
        defaults: SequenceDefaults {
            tuning: Some("tuning".parse().unwrap()),
            tempo_map: Some("tempo".parse().unwrap()),
        },
        length: Rational::new(4, 1).unwrap(),
        notes: vec![make_note("note_a", 1), make_note("note_b", 2)],
        instances: vec![
            make_instance("instance_a", "child_a", 1),
            make_instance("instance_b", "child_b", 2),
        ],
    };
    let clone = base.clone();
    assert_eq!(base, clone);

    let changed = [
        SequenceDefinition {
            name: None,
            ..base.clone()
        },
        SequenceDefinition {
            description: None,
            ..base.clone()
        },
        SequenceDefinition {
            defaults: SequenceDefaults::default(),
            ..base.clone()
        },
        SequenceDefinition {
            length: Rational::new(5, 1).unwrap(),
            ..base.clone()
        },
        SequenceDefinition {
            notes: vec![make_note("different", 1), make_note("note_b", 2)],
            ..base.clone()
        },
        SequenceDefinition {
            instances: vec![
                make_instance("different", "child_a", 1),
                make_instance("instance_b", "child_b", 2),
            ],
            ..base.clone()
        },
    ];
    for value in changed {
        assert_ne!(base, value);
    }

    let reversed_notes = SequenceDefinition {
        notes: vec![base.notes[1].clone(), base.notes[0].clone()],
        ..base.clone()
    };
    assert_ne!(base, reversed_notes);
    let reversed_instances = SequenceDefinition {
        instances: vec![base.instances[1].clone(), base.instances[0].clone()],
        ..base.clone()
    };
    assert_ne!(base, reversed_instances);

    let mut low_capacity = SequenceDefinition::new(Rational::one());
    let mut high_capacity = SequenceDefinition::new(Rational::one());
    low_capacity.name = Some(String::with_capacity(8));
    low_capacity.name.as_mut().unwrap().push_str("same");
    high_capacity.name = Some(String::with_capacity(128));
    high_capacity.name.as_mut().unwrap().push_str("same");
    low_capacity.notes = Vec::with_capacity(1);
    high_capacity.notes = Vec::with_capacity(8);
    low_capacity.notes.push(make_note("capacity_note", 0));
    high_capacity.notes.push(make_note("capacity_note", 0));
    assert_ne!(
        low_capacity.name.as_ref().unwrap().capacity(),
        high_capacity.name.as_ref().unwrap().capacity()
    );
    assert_ne!(
        low_capacity.notes.capacity(),
        high_capacity.notes.capacity()
    );
    assert_eq!(low_capacity, high_capacity);

    let mut edited = clone;
    assert_eq!(edited.notes[0].id, base.notes[0].id);
    assert_eq!(edited.instances[0].id, base.instances[0].id);
    edited.name.as_mut().unwrap().push_str(" edited");
    edited.description = Some("Edited".to_owned());
    edited.defaults.tuning = None;
    edited.notes[0].pitch = Pitch::Hertz(FiniteF64::new(440.0).unwrap());
    edited.instances[0].name = Some("edited instance".to_owned());
    edited.notes.push(make_note("new_note", 3));
    edited
        .instances
        .push(make_instance("new_instance", "child_c", 3));
    assert_eq!(base.name.as_deref(), Some("Sequence"));
    assert_eq!(base.description.as_deref(), Some("Description"));
    assert_eq!(base.defaults.tuning.as_ref().unwrap().as_str(), "tuning");
    assert_eq!(base.notes.len(), 2);
    assert_eq!(base.notes[0].pitch, Pitch::Degree(1));
    assert_eq!(base.instances.len(), 2);
    assert!(base.instances[0].name.is_none());
}

#[test]
fn sequence_definition_hierarchy_patterns_are_id_references_not_owned_cycles() {
    fn definition(instances: &[(&str, &str)], note_ids: &[&str]) -> SequenceDefinition {
        let mut value = SequenceDefinition::new(Rational::one());
        value.notes = note_ids
            .iter()
            .map(|id| NoteEvent {
                id: (*id).parse().unwrap(),
                start: Rational::zero(),
                duration: Rational::one(),
                gate: Rational::one(),
                pitch: Pitch::Degree(0),
                amplitude: FiniteF64::ONE,

                pan: None,
            })
            .collect();
        value.instances = instances
            .iter()
            .map(|(id, sequence)| {
                SequenceInstance::new(id.parse().unwrap(), sequence.parse().unwrap())
            })
            .collect();
        value
    }
    fn key(id: &str) -> SequenceId {
        id.parse().unwrap()
    }

    let mut song = definition(&[("phrase_use", "phrase")], &[]);
    let phrase = definition(&[], &["phrase_note"]);
    let mut map = BTreeMap::new();
    map.insert(key("song"), song.clone());
    map.insert(key("phrase"), phrase.clone());
    assert_eq!(map[&key("song")].instances[0].sequence, key("phrase"));
    assert_eq!(
        map.get(&map[&key("song")].instances[0].sequence),
        Some(&phrase)
    );

    // One definition can be reused by independent instances with independent transforms.
    song.instances = ["use_one", "use_two", "use_three"]
        .into_iter()
        .map(|id| SequenceInstance::new(id.parse().unwrap(), key("phrase")))
        .collect();
    song.instances[0].start = Rational::new(-1, 2).unwrap();
    song.instances[0].transpose = 3;
    song.instances[0].repeat = 2;
    song.instances[1].time_scale = Rational::new(3, 2).unwrap();
    song.instances[1].amplitude_scale = FiniteF64::new(0.5).unwrap();
    song.instances[2].start = Rational::new(7, 1).unwrap();
    assert_eq!(song.instances.len(), 3);
    assert!(
        song.instances
            .iter()
            .all(|instance| instance.sequence == key("phrase"))
    );
    assert_eq!(song.instances[0].transpose, 3);
    assert_eq!(song.instances[1].time_scale, Rational::new(3, 2).unwrap());
    assert_eq!(
        song.instances[1].amplitude_scale,
        FiniteF64::new(0.5).unwrap()
    );
    assert_eq!(song.instances[2].start, Rational::new(7, 1).unwrap());

    // Four levels are represented by IDs; definitions do not recursively own each other.
    let chain = BTreeMap::from([
        (key("song"), definition(&[("verse_use", "verse")], &[])),
        (key("verse"), definition(&[("phrase_use", "phrase")], &[])),
        (key("phrase"), definition(&[("motif_use", "motif")], &[])),
        (key("motif"), definition(&[], &["motif_note"])),
    ]);
    let mut current = key("song");
    let mut chain_ids = vec![current.clone()];
    for _ in 0..3 {
        current = chain[&current].instances[0].sequence.clone();
        chain_ids.push(current.clone());
    }
    assert_eq!(chain_ids, ["song", "verse", "phrase", "motif"].map(key));

    // Diamond sharing stores phrase once and references it from both branches.
    let diamond = BTreeMap::from([
        (
            key("song"),
            definition(&[("verse_use", "verse"), ("chorus_use", "chorus")], &[]),
        ),
        (
            key("verse"),
            definition(&[("phrase_from_verse", "phrase")], &[]),
        ),
        (
            key("chorus"),
            definition(&[("phrase_from_chorus", "phrase")], &[]),
        ),
        (key("phrase"), phrase.clone()),
    ]);
    assert_eq!(diamond.len(), 4);
    assert_eq!(diamond[&key("verse")].instances[0].sequence, key("phrase"));
    assert_eq!(diamond[&key("chorus")].instances[0].sequence, key("phrase"));

    // Self-reference, an indirect cycle, a dangling edge, and an unused node all remain stored.
    let self_cycle = BTreeMap::from([(key("self"), definition(&[("self_use", "self")], &[]))]);
    let indirect_cycle = BTreeMap::from([
        (key("cycle_a"), definition(&[("a_to_b", "cycle_b")], &[])),
        (key("cycle_b"), definition(&[("b_to_c", "cycle_c")], &[])),
        (key("cycle_c"), definition(&[("c_to_a", "cycle_a")], &[])),
    ]);
    let unresolved_and_unused = BTreeMap::from([
        (key("root"), definition(&[("missing_use", "missing")], &[])),
        (key("unused"), definition(&[], &["unused_note"])),
    ]);
    assert_eq!(self_cycle[&key("self")].instances[0].sequence, key("self"));
    assert_eq!(
        indirect_cycle[&key("cycle_c")].instances[0].sequence,
        key("cycle_a")
    );
    assert!(
        !unresolved_and_unused
            .contains_key(&unresolved_and_unused[&key("root")].instances[0].sequence)
    );
    assert!(unresolved_and_unused.contains_key(&key("unused")));

    let cycle_clone = indirect_cycle.clone();
    assert_eq!(cycle_clone, indirect_cycle);
    let debug = format!("{cycle_clone:?}");
    assert!(debug.contains("cycle_a"));
    let mut edited_cycle = cycle_clone;
    edited_cycle.get_mut(&key("cycle_c")).unwrap().instances[0].sequence = key("cycle_d");
    assert_ne!(edited_cycle, indirect_cycle);
    drop(edited_cycle);
    drop(indirect_cycle);
    drop(self_cycle);
}

#[test]
fn sequence_definition_ids_defaults_and_references_are_independent_across_map_entries() {
    fn definition(note_id: &str, instance_id: &str) -> SequenceDefinition {
        SequenceDefinition {
            notes: vec![NoteEvent {
                id: note_id.parse().unwrap(),
                start: Rational::zero(),
                duration: Rational::one(),
                gate: Rational::one(),
                pitch: Pitch::Degree(0),
                amplitude: FiniteF64::ONE,

                pan: None,
            }],
            instances: vec![SequenceInstance::new(
                instance_id.parse().unwrap(),
                "target".parse().unwrap(),
            )],
            ..SequenceDefinition::new(Rational::one())
        }
    }
    fn key(id: &str) -> SequenceId {
        id.parse().unwrap()
    }

    let mut map = BTreeMap::from([
        (key("left"), definition("shared_note", "shared_instance")),
        (key("right"), definition("shared_note", "shared_instance")),
        (key("target"), definition("target_note", "target_instance")),
    ]);
    assert_eq!(map[&key("left")], map[&key("right")]);
    assert_eq!(map.len(), 3);

    let original_reference = map[&key("left")].instances[0].clone();
    let left_definition_before = map[&key("left")].clone();
    map.get_mut(&key("target")).unwrap().notes[0].pitch = Pitch::Degree(12);
    assert_eq!(map[&key("left")].instances[0], original_reference);
    assert_eq!(map[&key("left")], left_definition_before);
    assert_ne!(map, {
        let mut before = map.clone();
        before.get_mut(&key("target")).unwrap().notes[0].pitch = Pitch::Degree(0);
        before
    });

    map.remove(&key("target"));
    assert_eq!(map[&key("left")].instances[0].sequence, key("target"));
    map.get_mut(&key("left")).unwrap().instances[0].sequence = key("right");
    let moved = map.remove(&key("right")).unwrap();
    map.insert(key("renamed"), moved);
    assert!(map.contains_key(&key("renamed")));
    assert_eq!(map[&key("left")].instances[0].sequence, key("right"));

    let mut duplicate_ids = definition("duplicate_note", "duplicate_instance");
    duplicate_ids.notes.push(duplicate_ids.notes[0].clone());
    duplicate_ids
        .instances
        .push(duplicate_ids.instances[0].clone());
    map.insert(key("duplicates"), duplicate_ids);
    assert_eq!(map[&key("duplicates")].notes.len(), 2);
    assert_eq!(map[&key("duplicates")].instances.len(), 2);

    let mut defaults = BTreeMap::from([
        (key("song"), SequenceDefinition::new(Rational::one())),
        (key("verse"), SequenceDefinition::new(Rational::one())),
        (key("chorus"), SequenceDefinition::new(Rational::one())),
        (key("phrase"), SequenceDefinition::new(Rational::one())),
    ]);
    defaults.get_mut(&key("song")).unwrap().defaults = SequenceDefaults {
        tuning: Some("t19tet".parse().unwrap()),
        tempo_map: Some("slow".parse().unwrap()),
    };
    defaults.get_mut(&key("verse")).unwrap().defaults = SequenceDefaults {
        tuning: Some("t12tet".parse().unwrap()),
        tempo_map: Some("fast".parse().unwrap()),
    };
    defaults.get_mut(&key("chorus")).unwrap().defaults = SequenceDefaults {
        tuning: None,
        tempo_map: Some("normal".parse().unwrap()),
    };
    defaults.get_mut(&key("phrase")).unwrap().defaults = SequenceDefaults {
        tuning: Some("tjust_intonation".parse().unwrap()),
        tempo_map: None,
    };
    let verse_defaults = defaults[&key("verse")].defaults.clone();
    defaults.get_mut(&key("song")).unwrap().defaults.tuning = None;
    assert_eq!(defaults[&key("verse")].defaults, verse_defaults);
    assert_eq!(defaults[&key("phrase")].defaults.tempo_map, None);
    assert_eq!(defaults[&key("chorus")].defaults.tuning, None);
}

#[test]
fn sequence_instance_repeat_does_not_expand_owned_model_storage() {
    let phrase_id: SequenceId = "phrase".parse().unwrap();
    let mut phrase = SequenceDefinition::new(Rational::one());
    phrase.notes = Vec::with_capacity(2);
    phrase.notes.push(NoteEvent {
        id: "n0000000".parse().unwrap(),
        start: Rational::zero(),
        duration: Rational::one(),
        gate: Rational::one(),
        pitch: Pitch::Degree(0),
        amplitude: FiniteF64::ONE,

        pan: None,
    });
    let mut song = SequenceDefinition::new(Rational::one());
    song.instances = Vec::with_capacity(1);
    song.instances.push(SequenceInstance::new(
        "i0000000".parse().unwrap(),
        phrase_id.clone(),
    ));
    assert_eq!(song.instances[0].repeat, 1);
    let mut definitions = BTreeMap::from([(phrase_id, phrase), ("song".parse().unwrap(), song)]);
    let phrase_key: SequenceId = "phrase".parse().unwrap();
    let song_key: SequenceId = "song".parse().unwrap();

    let (note_count, note_capacity, instance_count, instance_capacity) = {
        let phrase = &definitions[&phrase_key];
        let song = &definitions[&song_key];
        (
            phrase.notes.len(),
            phrase.notes.capacity(),
            song.instances.len(),
            song.instances.capacity(),
        )
    };
    definitions.get_mut(&song_key).unwrap().instances[0].repeat = u32::MAX;

    let phrase = &definitions[&phrase_key];
    let song = &definitions[&song_key];
    assert_eq!(song.instances[0].repeat, u32::MAX);
    assert_eq!(song.instances[0].sequence, "phrase".parse().unwrap());
    assert_eq!(phrase.notes.len(), note_count);
    assert_eq!(phrase.notes.capacity(), note_capacity);
    assert_eq!(song.instances.len(), instance_count);
    assert_eq!(song.instances.capacity(), instance_capacity);
    assert_eq!(definitions.len(), 2);
}

#[test]
fn sequence_provenance_fields_distinguish_shared_repeat_occurrences() {
    // This fixture records the explicit coordinates described by the format;
    // it deliberately does not implement a resolver or provenance generator.
    let mut definitions = BTreeMap::from([
        (
            "song".parse::<SequenceId>().unwrap(),
            SequenceDefinition {
                instances: vec![
                    SequenceInstance {
                        repeat: 2,
                        ..SequenceInstance::new(
                            "verse_use".parse().unwrap(),
                            "verse".parse().unwrap(),
                        )
                    },
                    SequenceInstance {
                        repeat: 2,
                        ..SequenceInstance::new(
                            "chorus_use".parse().unwrap(),
                            "chorus".parse().unwrap(),
                        )
                    },
                ],
                ..SequenceDefinition::new(Rational::one())
            },
        ),
        (
            "verse".parse().unwrap(),
            SequenceDefinition {
                instances: vec![SequenceInstance {
                    repeat: 3,
                    ..SequenceInstance::new(
                        "phrase_from_verse".parse().unwrap(),
                        "phrase".parse().unwrap(),
                    )
                }],
                ..SequenceDefinition::new(Rational::one())
            },
        ),
        (
            "chorus".parse().unwrap(),
            SequenceDefinition {
                instances: vec![SequenceInstance {
                    repeat: 3,
                    ..SequenceInstance::new(
                        "phrase_from_chorus".parse().unwrap(),
                        "phrase".parse().unwrap(),
                    )
                }],
                ..SequenceDefinition::new(Rational::one())
            },
        ),
        (
            "phrase".parse().unwrap(),
            SequenceDefinition {
                notes: vec![NoteEvent {
                    id: "n1".parse().unwrap(),
                    start: Rational::zero(),
                    duration: Rational::one(),
                    gate: Rational::one(),
                    pitch: Pitch::Degree(0),
                    amplitude: FiniteF64::ONE,

                    pan: None,
                }],
                ..SequenceDefinition::new(Rational::one())
            },
        ),
    ]);
    let root = "song".parse::<SequenceId>().unwrap();
    let source = "phrase".parse::<SequenceId>().unwrap();
    assert!(definitions.contains_key(&root));
    assert_eq!(definitions[&source].notes[0].id.as_str(), "n1");

    let verse_occurrence = (
        root.as_str(),
        source.as_str(),
        "n1",
        ["verse_use", "phrase_from_verse"],
        [0, 1],
    );
    let chorus_occurrence = (
        root.as_str(),
        source.as_str(),
        "n1",
        ["chorus_use", "phrase_from_chorus"],
        [0, 1],
    );
    assert_ne!(verse_occurrence, chorus_occurrence);
    let next_phrase_repeat = (
        root.as_str(),
        source.as_str(),
        "n1",
        ["verse_use", "phrase_from_verse"],
        [0, 2],
    );
    assert_ne!(verse_occurrence, next_phrase_repeat);

    let top_level_note_provenance: (&str, &str, &str, [&str; 0], [u32; 0]) = (
        root.as_str(),
        root.as_str(),
        "root_note",
        [],
        [] as [u32; 0],
    );
    assert_eq!(top_level_note_provenance.3.len(), 0);
    assert_eq!(top_level_note_provenance.4.len(), 0);
    definitions.get_mut(&root).unwrap().notes.push(NoteEvent {
        id: "root_note".parse().unwrap(),
        start: Rational::zero(),
        duration: Rational::one(),
        gate: Rational::one(),
        pitch: Pitch::Degree(1),
        amplitude: FiniteF64::ONE,

        pan: None,
    });
    assert_eq!(definitions[&root].notes[0].id.as_str(), "root_note");
}
