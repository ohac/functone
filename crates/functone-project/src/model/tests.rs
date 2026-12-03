use super::*;
use crate::types::LogicalIdError;
use crate::types::{FiniteF64, Rational};
use core::borrow::Borrow;
use core::str::FromStr;
use std::collections::{BTreeMap, HashSet};
use std::hash::{Hash, Hasher};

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
