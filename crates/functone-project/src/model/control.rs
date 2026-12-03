//! Owned Control Definition data for the Project model.
//!
//! Curves encode their coordinate system in the enum variant. Beat curves
//! keep one explicit tempo-map ID for all their points.
//!
//! ```
//! use functone_project::model::{
//!     ControlCurve, ControlDefinition, ControlInterpolation, ControlPoint,
//! };
//! use functone_project::{FiniteF64, Rational};
//!
//! let curve = ControlDefinition::Curve(ControlCurve::Beat {
//!     tempo_map: "main_tempo".parse().unwrap(),
//!     points: vec![
//!         ControlPoint {
//!             at: Rational::new(0, 1).unwrap(),
//!             value: FiniteF64::new(0.0).unwrap(),
//!             interpolation: ControlInterpolation::Linear,
//!         },
//!         ControlPoint {
//!             at: Rational::new(4, 1).unwrap(),
//!             value: FiniteF64::new(1.0).unwrap(),
//!             interpolation: ControlInterpolation::Step,
//!         },
//!     ],
//! });
//! assert_eq!(curve.kind_name(), "curve");
//! ```
//!
//! A Frame curve cannot contain Rational-positioned points:
//!
//! ```compile_fail
//! use functone_project::model::{ControlCurve, ControlInterpolation, ControlPoint};
//! use functone_project::{FiniteF64, Rational};
//!
//! let point = ControlPoint {
//!     at: Rational::new(1, 1).unwrap(),
//!     value: FiniteF64::new(0.5).unwrap(),
//!     interpolation: ControlInterpolation::Linear,
//! };
//! let _curve = ControlCurve::Frame { points: vec![point] };
//! ```
//!
//! A Seconds curve cannot contain frame-positioned points:
//!
//! ```compile_fail
//! use functone_project::model::{ControlCurve, ControlInterpolation, ControlPoint};
//! use functone_project::FiniteF64;
//!
//! let point = ControlPoint {
//!     at: 1_i64,
//!     value: FiniteF64::new(0.5).unwrap(),
//!     interpolation: ControlInterpolation::Step,
//! };
//! let _curve = ControlCurve::Seconds { points: vec![point] };
//! ```
//!
//! A Beat curve requires its tempo-map ID:
//!
//! ```compile_fail
//! use functone_project::model::{ControlCurve, ControlPoint};
//! use functone_project::Rational;
//!
//! let _curve = ControlCurve::Beat {
//!     points: vec![ControlPoint {
//!         at: Rational::new(0, 1).unwrap(),
//!         value: functone_project::FiniteF64::new(0.0).unwrap(),
//!         interpolation: functone_project::model::ControlInterpolation::Step,
//!     }],
//! };
//! ```

use super::TempoMapId;
use crate::types::{FiniteF64, Rational};

/// A Project Control Definition retained as authored data.
///
/// This type does not evaluate a signal, resolve time coordinates, or apply
/// operation-specific value constraints.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ControlDefinition {
    /// A finite scalar returned at every frame by later Runtime lowering.
    Constant { value: FiniteF64 },
    /// A curve with an explicit coordinate system.
    Curve(ControlCurve),
    /// Consecutive frame values with an absolute starting frame.
    Samples { start: i64, values: Vec<FiniteF64> },
}

impl ControlDefinition {
    /// Returns the tagged Project Format name for this definition.
    pub const fn kind_name(&self) -> &'static str {
        match self {
            Self::Constant { .. } => "constant",
            Self::Curve(_) => "curve",
            Self::Samples { .. } => "samples",
        }
    }
}

/// A Curve whose points all use one explicit time-coordinate system.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ControlCurve {
    /// Signed absolute frame positions.
    Frame { points: Vec<ControlPoint<i64>> },
    /// Rational absolute seconds positions.
    Seconds { points: Vec<ControlPoint<Rational>> },
    /// Rational absolute beat positions under one required Tempo Map.
    Beat {
        tempo_map: TempoMapId,
        points: Vec<ControlPoint<Rational>>,
    },
}

impl ControlCurve {
    /// Returns the coordinate-kind name used by the Project Format `time` tag.
    pub const fn time_kind_name(&self) -> &'static str {
        match self {
            Self::Frame { .. } => "frame",
            Self::Seconds { .. } => "seconds",
            Self::Beat { .. } => "beat",
        }
    }
}

/// A Control Curve point with a generic position coordinate and finite value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ControlPoint<T> {
    /// Position in the coordinate system selected by the containing Curve.
    pub at: T,
    /// Finite scalar value at this point.
    pub value: FiniteF64,
    /// Interpolation from this point toward the next point.
    pub interpolation: ControlInterpolation,
}

/// The interpolation tag stored on each Control Curve point.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlInterpolation {
    /// Hold this point's value until the next point.
    Step,
    /// Interpolate linearly after positions are resolved to frames.
    Linear,
}

impl ControlInterpolation {
    /// Returns the exact Project Format spelling of this interpolation tag.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Step => "step",
            Self::Linear => "linear",
        }
    }
}
