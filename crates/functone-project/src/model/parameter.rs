//! Numeric constraints for Graph Parameters.
//!
//! Constraints retain typed inclusive bounds. Their type compatibility and
//! semantic range are validated later, without changing the stored values.
//!
//! ```
//! use functone_project::model::{ParameterConstraints, ParameterType, TypedLiteral};
//!
//! let constraints = ParameterConstraints {
//!     min: Some(TypedLiteral::I32(2)),
//!     max: Some(TypedLiteral::I32(8)),
//! };
//! assert!(!constraints.is_empty());
//! assert!(ParameterType::I32.is_numeric());
//! assert_eq!(TypedLiteral::I32(3).numeric_cmp(&TypedLiteral::I32(8)), Some(core::cmp::Ordering::Less));
//! assert_eq!(TypedLiteral::I32(3), TypedLiteral::I32(3));
//! ```
//!
//! Numeric comparison is distinct from Model equality: F64 positive and
//! negative zero compare numerically equal while remaining unequal values.
//!
//! ```
//! use functone_project::model::TypedLiteral;
//! use functone_project::FiniteF64;
//! use core::cmp::Ordering;
//!
//! let positive_zero = TypedLiteral::F64(FiniteF64::ZERO);
//! let negative_zero = TypedLiteral::F64(FiniteF64::NEG_ZERO);
//! assert_ne!(positive_zero, negative_zero);
//! assert_eq!(positive_zero.numeric_cmp(&negative_zero), Some(Ordering::Equal));
//! ```
//!
//! A Graph Parameter definition owns its declared type, optional descriptive
//! metadata, numeric constraints, and typed default. The Parameter ID belongs
//! to the containing map key, not this value.
//!
//! ```
//! use functone_project::model::{ParameterConstraints, ParameterDefinition, ParameterType, TypedLiteral};
//!
//! const FREQUENCY: ParameterDefinition = ParameterDefinition::new(ParameterType::F64);
//! assert_eq!(FREQUENCY.parameter_type, ParameterType::F64);
//! assert!(FREQUENCY.name.is_none());
//! assert!(FREQUENCY.constraints.is_empty());
//! assert!(FREQUENCY.default.is_none());
//!
//! let mut frequency = ParameterDefinition::new(ParameterType::F64);
//! frequency.name = Some("Frequency".to_owned());
//! frequency.unit = Some("Hz".to_owned());
//! frequency.constraints = ParameterConstraints {
//!     min: Some(TypedLiteral::F64(functone_project::FiniteF64::new(20.0).unwrap())),
//!     max: None,
//! };
//! frequency.default = Some(TypedLiteral::F64(functone_project::FiniteF64::new(440.0).unwrap()));
//! assert!(frequency.default.as_ref().unwrap().matches_type(&frequency.parameter_type));
//! ```
//!
//! Defaults are `TypedLiteral`s. Raw values and bindings cannot be stored in
//! this field because they have distinct Model types.
//!
//! ```compile_fail
//! use functone_project::model::{ParameterDefinition, ParameterType};
//! use functone_project::{JsonNumberToken, RawLiteral};
//!
//! let raw = RawLiteral::number(JsonNumberToken::new("1".to_owned()).unwrap()).unwrap();
//! let _definition = ParameterDefinition {
//!     parameter_type: ParameterType::I32,
//!     name: None,
//!     description: None,
//!     unit: None,
//!     constraints: Default::default(),
//!     default: Some(raw),
//! };
//! ```
//!
//! ```compile_fail
//! use functone_project::model::{LiteralValue, ParameterDefinition, ParameterType, TypedLiteral};
//!
//! let _definition = ParameterDefinition {
//!     parameter_type: ParameterType::I32,
//!     name: None,
//!     description: None,
//!     unit: None,
//!     constraints: Default::default(),
//!     default: Some(LiteralValue::Typed(TypedLiteral::I32(1))),
//! };
//! ```
//!
//! ```compile_fail
//! use functone_project::model::{ParameterDefinition, ParameterType, StaticBinding};
//!
//! let _definition = ParameterDefinition {
//!     parameter_type: ParameterType::I32,
//!     name: None,
//!     description: None,
//!     unit: None,
//!     constraints: Default::default(),
//!     default: Some(StaticBinding::NoteField(
//!         functone_project::model::NoteField::Amplitude,
//!     )),
//! };
//! ```
//!
//! ```compile_fail
//! use functone_project::model::{ParameterDefinition, ParameterType, SignalBinding};
//!
//! let _definition = ParameterDefinition {
//!     parameter_type: ParameterType::I32,
//!     name: None,
//!     description: None,
//!     unit: None,
//!     constraints: Default::default(),
//!     default: Some(SignalBinding::NoteGate),
//! };
//! ```

use super::{ParameterType, TypedLiteral};

/// Optional inclusive numeric bounds for a Graph Parameter.
///
/// This Model value preserves even mismatched or reversed bounds for later
/// structural and semantic validation. It does not clamp or normalize them.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ParameterConstraints {
    /// Inclusive lower bound, if specified.
    pub min: Option<TypedLiteral>,
    /// Inclusive upper bound, if specified.
    pub max: Option<TypedLiteral>,
}

impl ParameterConstraints {
    /// Returns whether neither numeric bound was specified.
    pub const fn is_empty(&self) -> bool {
        self.min.is_none() && self.max.is_none()
    }
}

/// A Graph Parameter's authored declaration.
///
/// The Parameter ID is held by the containing definition map's key. This
/// value does not resolve defaults or references and preserves metadata and
/// structurally inconsistent edits for later validation. Operation Parameter
/// definitions have separate Catalog-owned rules.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParameterDefinition {
    /// Declared value type (serialized as `type`).
    pub parameter_type: ParameterType,
    /// Optional display name, retained exactly as authored.
    pub name: Option<String>,
    /// Optional descriptive text, retained exactly as authored.
    pub description: Option<String>,
    /// Optional descriptive unit; it does not convert values.
    pub unit: Option<String>,
    /// Inclusive numeric bounds. Empty constraints are retained as all `None`.
    pub constraints: ParameterConstraints,
    /// Optional direct typed default, distinct from an omitted value.
    pub default: Option<TypedLiteral>,
}

impl ParameterDefinition {
    /// Creates a Graph Parameter declaration with no optional fields set.
    ///
    /// This constructor does not validate the type, constraints, metadata, or
    /// later edits to the public fields.
    pub const fn new(parameter_type: ParameterType) -> Self {
        Self {
            parameter_type,
            name: None,
            description: None,
            unit: None,
            constraints: ParameterConstraints {
                min: None,
                max: None,
            },
            default: None,
        }
    }
}
