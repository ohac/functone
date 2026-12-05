//! Values associated with declared Project parameter types.
//!
//! Typed values retain their authored representation and can be checked
//! against an expected [`ParameterType`] without resolving references or
//! applying semantic constraints.
//!
//! ```
//! use functone_project::model::{
//!     BuiltinType, BuiltinValue, EnumChoices, ParameterType, TypedLiteral,
//! };
//! use functone_project::FiniteF64;
//!
//! let choices = EnumChoices::new(vec!["low".into(), "high".into()]).unwrap();
//! let selected = TypedLiteral::Enum("low".into());
//! assert!(selected.matches_type(&ParameterType::Enum(choices)));
//!
//! let values = TypedLiteral::Array(vec![
//!     TypedLiteral::I32(3),
//!     TypedLiteral::Array(vec![TypedLiteral::I32(5)]),
//! ]);
//! let expected = ParameterType::Array(Box::new(ParameterType::Array(Box::new(
//!     ParameterType::I32,
//! ))));
//! assert!(!values.matches_type(&expected)); // The outer array is mixed.
//! let nested = TypedLiteral::Array(vec![TypedLiteral::Array(vec![TypedLiteral::I32(5)])]);
//! assert!(nested.matches_type(&expected));
//!
//! let value = TypedLiteral::Builtin(BuiltinValue::SinePartial(
//!     functone_project::model::SinePartial {
//!         frequency_hz: FiniteF64::new(440.0).unwrap(),
//!         amplitude: FiniteF64::new(0.5).unwrap(),
//!         phase_cycles: FiniteF64::new(0.0).unwrap(),
//!     },
//! ));
//! assert!(value.matches_type(&ParameterType::Builtin(BuiltinType::SinePartial)));
//!
//! let control = TypedLiteral::Builtin(BuiltinValue::ControlDefinition(Box::new(
//!     functone_project::model::ControlDefinition::Constant {
//!         value: FiniteF64::new(0.25).unwrap(),
//!     },
//! )));
//! assert!(control.matches_type(&ParameterType::Builtin(BuiltinType::ControlDefinition)));
//! ```
//!
//! `LiteralValue` distinguishes typed and raw storage without implying
//! reference-resolution state. Its accessors only borrow the retained value:
//!
//! ```
//! use functone_project::model::{LiteralValue, TypedLiteral};
//! use functone_project::{JsonNumberToken, RawLiteral};
//!
//! let typed = LiteralValue::Typed(TypedLiteral::I32(7));
//! assert_eq!(typed.as_typed(), Some(&TypedLiteral::I32(7)));
//! assert!(typed.is_typed());
//!
//! let raw = RawLiteral::number(JsonNumberToken::new("1e0".to_owned()).unwrap()).unwrap();
//! let retained = LiteralValue::Raw(raw);
//! assert!(retained.is_raw());
//! assert_eq!(retained.as_raw().unwrap().root().as_number().unwrap().as_str(), "1e0");
//! ```
//!
//! Raw values cannot be nested in a typed array; each array element remains a
//! `TypedLiteral`:
//!
//! ```compile_fail
//! use functone_project::model::{LiteralValue, TypedLiteral};
//! use functone_project::{JsonNumberToken, RawLiteral};
//!
//! let raw = RawLiteral::number(JsonNumberToken::new("1".to_owned()).unwrap()).unwrap();
//! let raw_value = LiteralValue::Raw(raw);
//! let invalid = TypedLiteral::Array(vec![raw_value]);
//! ```

use super::{AssetId, BuiltinValue, ParameterType, SequenceId, TempoMapId, TimePosition, TuningId};
use crate::types::{FiniteF64, Rational, RawLiteral};
use core::cmp::Ordering;

/// An owned value corresponding to a Project [`ParameterType`].
///
/// Recursive arrays can be directly constructed at arbitrary depth. The
/// derived recursive operations, including [`Clone`], equality, Debug, Drop,
/// and [`TypedLiteral::matches_type`], do not promise stack safety for
/// unbounded depths. External JSON construction is expected to use the
/// configured parser resource limits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypedLiteral {
    /// Boolean value.
    Bool(bool),
    /// Signed 32-bit integer.
    I32(i32),
    /// Unsigned 32-bit integer.
    U32(u32),
    /// Signed 64-bit integer.
    I64(i64),
    /// Unsigned 64-bit integer.
    U64(u64),
    /// Finite binary64 value.
    F64(FiniteF64),
    /// Exact rational value.
    Rational(Rational),
    /// UTF-8 string.
    String(String),
    /// Ordered, recursively typed values.
    Array(Vec<TypedLiteral>),
    /// The selected Enum string only; declared choices live in the type.
    Enum(String),
    /// A value for a closed built-in type.
    Builtin(BuiltinValue),
    /// Semantic frame count.
    FrameCount(u64),
    /// Signed frame position.
    FramePosition(i64),
    /// Project sample rate.
    SampleRate(u32),
    /// Raw Q4.28 sample integer.
    Sample(i32),
    /// Asset reference, which may be unresolved.
    AssetRef(AssetId),
    /// Tuning reference, which may be unresolved.
    TuningRef(TuningId),
    /// Tempo Map reference, which may be unresolved.
    TempoMapRef(TempoMapId),
    /// Sequence reference, which may be unresolved.
    SequenceRef(SequenceId),
    /// Absolute time coordinate.
    TimePosition(TimePosition),
}

impl TypedLiteral {
    /// Compares numeric values when both literals have the same numeric
    /// variant.
    ///
    /// Different variants, including a primitive and a semantic type with
    /// the same Rust representation, are not compared. For `F64`, this uses
    /// mathematical numeric comparison, so signed zero compares as
    /// [`Ordering::Equal`]. This does not imply [`Eq`]: `FiniteF64` preserves
    /// its bit pattern, so positive and negative zero remain distinct Model
    /// values.
    pub fn numeric_cmp(&self, other: &Self) -> Option<Ordering> {
        match (self, other) {
            (Self::I32(left), Self::I32(right)) => Some(left.cmp(right)),
            (Self::U32(left), Self::U32(right)) => Some(left.cmp(right)),
            (Self::I64(left), Self::I64(right)) => Some(left.cmp(right)),
            (Self::U64(left), Self::U64(right)) => Some(left.cmp(right)),
            (Self::F64(left), Self::F64(right)) => Some(left.numeric_cmp(*right)),
            (Self::Rational(left), Self::Rational(right)) => Some(left.cmp(right)),
            (Self::FrameCount(left), Self::FrameCount(right)) => Some(left.cmp(right)),
            (Self::FramePosition(left), Self::FramePosition(right)) => Some(left.cmp(right)),
            (Self::SampleRate(left), Self::SampleRate(right)) => Some(left.cmp(right)),
            (Self::Sample(left), Self::Sample(right)) => Some(left.cmp(right)),
            _ => None,
        }
    }

    /// Returns whether this value has the structure declared by `expected`.
    ///
    /// This checks type compatibility only. It does not validate value ranges,
    /// operation constraints, references, or runtime representability.
    pub fn matches_type(&self, expected: &ParameterType) -> bool {
        match self {
            Self::Bool(_) => matches!(expected, ParameterType::Bool),
            Self::I32(_) => matches!(expected, ParameterType::I32),
            Self::U32(_) => matches!(expected, ParameterType::U32),
            Self::I64(_) => matches!(expected, ParameterType::I64),
            Self::U64(_) => matches!(expected, ParameterType::U64),
            Self::F64(_) => matches!(expected, ParameterType::F64),
            Self::Rational(_) => matches!(expected, ParameterType::Rational),
            Self::String(_) => matches!(expected, ParameterType::String),
            Self::Array(values) => match expected {
                ParameterType::Array(element_type) => {
                    values.iter().all(|value| value.matches_type(element_type))
                }
                _ => false,
            },
            Self::Enum(value) => match expected {
                ParameterType::Enum(choices) => choices.contains(value),
                _ => false,
            },
            Self::Builtin(value) => match expected {
                ParameterType::Builtin(expected_type) => value.builtin_type() == *expected_type,
                _ => false,
            },
            Self::FrameCount(_) => matches!(expected, ParameterType::FrameCount),
            Self::FramePosition(_) => matches!(expected, ParameterType::FramePosition),
            Self::SampleRate(_) => matches!(expected, ParameterType::SampleRate),
            Self::Sample(_) => matches!(expected, ParameterType::Sample),
            Self::AssetRef(_) => matches!(expected, ParameterType::AssetRef),
            Self::TuningRef(_) => matches!(expected, ParameterType::TuningRef),
            Self::TempoMapRef(_) => matches!(expected, ParameterType::TempoMapRef),
            Self::SequenceRef(_) => matches!(expected, ParameterType::SequenceRef),
            Self::TimePosition(_) => matches!(expected, ParameterType::TimePosition),
        }
    }
}

/// A literal value whose retained representation is typed or raw.
///
/// This tag describes storage form only; it does not indicate whether
/// references are resolved or whether a Raw value has since acquired an
/// expected type. See [`RawLiteral`] for the preservation guarantees on raw
/// JSON values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LiteralValue {
    /// A value interpreted as a known Project parameter type.
    Typed(TypedLiteral),
    /// An owned JSON value retained where its expected type is unresolved.
    Raw(RawLiteral),
}

impl LiteralValue {
    /// Borrow the typed value, if this literal is stored in typed form.
    pub const fn as_typed(&self) -> Option<&TypedLiteral> {
        match self {
            Self::Typed(value) => Some(value),
            Self::Raw(_) => None,
        }
    }

    /// Borrow the raw JSON value, if this literal is stored in raw form.
    pub const fn as_raw(&self) -> Option<&RawLiteral> {
        match self {
            Self::Typed(_) => None,
            Self::Raw(value) => Some(value),
        }
    }

    /// Whether this value is currently retained as a `TypedLiteral`.
    pub const fn is_typed(&self) -> bool {
        matches!(self, Self::Typed(_))
    }

    /// Whether this value is currently retained as a `RawLiteral`.
    pub const fn is_raw(&self) -> bool {
        matches!(self, Self::Raw(_))
    }
}
