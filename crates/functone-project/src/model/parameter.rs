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

use super::TypedLiteral;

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
