use functone_project::model::{
    ParameterDefinition, ParameterId, ParameterType, StaticBinding, TypedLiteral,
};
use std::collections::BTreeMap;

#[test]
fn parameter_definition_ids_and_bindings_remain_independent() {
    let first_id: ParameterId = "first".parse().unwrap();
    let second_id: ParameterId = "second".parse().unwrap();
    let definition = ParameterDefinition {
        default: Some(TypedLiteral::I32(0)),
        ..ParameterDefinition::new(ParameterType::I32)
    };

    let mut definitions = BTreeMap::new();
    definitions.insert(first_id.clone(), definition.clone());
    definitions.insert(second_id.clone(), definition.clone());
    assert_eq!(definitions.len(), 2);
    assert_eq!(definitions.get(&first_id), Some(&definition));
    assert_eq!(definitions.get(&second_id), Some(&definition));

    let first_binding = StaticBinding::Parameter(first_id.clone());
    let second_binding = StaticBinding::Parameter(second_id.clone());
    assert_ne!(first_binding, second_binding);

    definitions.get_mut(&first_id).unwrap().parameter_type = ParameterType::F64;
    let edited = definitions.get(&first_id).unwrap();
    assert_eq!(edited.parameter_type, ParameterType::F64);
    assert_eq!(edited.default, Some(TypedLiteral::I32(0)));
    assert!(
        !edited
            .default
            .as_ref()
            .unwrap()
            .matches_type(&edited.parameter_type)
    );
    assert_eq!(first_binding, StaticBinding::Parameter(first_id.clone()));
    assert_eq!(second_binding, StaticBinding::Parameter(second_id.clone()));
    assert_eq!(definitions.get(&second_id), Some(&definition));

    definitions.remove(&first_id);
    assert!(!definitions.contains_key(&first_id));
    assert_eq!(first_binding, StaticBinding::Parameter(first_id));
    assert_eq!(second_binding, StaticBinding::Parameter(second_id.clone()));
    assert_eq!(definitions.get(&second_id), Some(&definition));
}
