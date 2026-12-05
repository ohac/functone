//! Project-owned Tuning definitions, retained independently from Runtime Tunings.
//!
//! The Rust `scale` field maps to the existing flat Project Format `kind`
//! union. These values preserve authored data and do not perform semantic
//! validation, degree resolution, equal-division expansion, or Runtime
//! conversion. The Tuning ID belongs to the containing definition map key.
//!
//! ```
//! use functone_project::model::{Ratio, TuningDefinition, TuningScale};
//! use functone_project::{FiniteF64, Rational};
//!
//! let tuning = TuningDefinition {
//!     name: Some("12-TET".to_owned()),
//!     description: None,
//!     reference_hz: FiniteF64::new(440.0).unwrap(),
//!     reference_degree: 69,
//!     period_ratio: Ratio::Rational(Rational::new(2, 1).unwrap()),
//!     scale: TuningScale::EqualDivisions { divisions: 12 },
//! };
//! assert_eq!(tuning.name.as_deref(), Some("12-TET"));
//! ```
//!
//! `TuningScale` keeps the two authored forms separate. A ratio scale retains
//! order and each `Ratio` variant exactly; it is not sorted or expanded.

use super::Ratio;
use crate::types::FiniteF64;

/// A Project Tuning definition with shared reference data and one scale form.
///
/// Fields remain directly editable so structurally or semantically invalid
/// states can be retained for later validation. No defaults are inferred.
/// This type deliberately does not implement `Hash`, consistent with other
/// named Project definitions such as `ParameterDefinition`. The definition
/// ID is owned by the surrounding map key. This trait choice does not define
/// or constrain any persistent content-hash scheme.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TuningDefinition {
    /// Optional human-facing name, preserved exactly as authored.
    pub name: Option<String>,
    /// Optional descriptive text, preserved exactly as authored.
    pub description: Option<String>,
    /// Authored finite reference frequency in Hertz.
    pub reference_hz: FiniteF64,
    /// Signed scale degree associated with `reference_hz`.
    pub reference_degree: i64,
    /// Authored ratio between adjacent periods.
    pub period_ratio: Ratio,
    /// The mutually exclusive scale representation (`kind` in JSON).
    pub scale: TuningScale,
}

/// One of the Project Format's mutually exclusive Tuning scale forms.
///
/// This enum maps to the existing flat JSON tagged union; it does not add a
/// serialized `scale` field. Semantic constraints are validated later.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TuningScale {
    /// A compact equal-division declaration; no ratio list is generated here.
    EqualDivisions { divisions: u32 },
    /// An explicitly authored, ordered sequence of within-period ratios.
    Ratios { ratios: Vec<Ratio> },
}
