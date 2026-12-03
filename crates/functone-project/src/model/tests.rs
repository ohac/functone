use super::*;
use crate::types::LogicalIdError;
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
