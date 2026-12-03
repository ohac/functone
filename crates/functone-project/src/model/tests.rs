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
