//! Project-owned musical pitch and frequency-ratio values.
//!
//! These types preserve the authored representation. They do not resolve a
//! Tuning, convert between degrees and Hertz, or impose musical validity
//! constraints. In particular, numeric comparison across `Ratio` variants is
//! a separate operation planned for H.3d.2.
//!
//! ```
//! use functone_project::model::{Pitch, Ratio};
//! use functone_project::{FiniteF64, Rational};
//!
//! let degree = Pitch::Degree(i64::MIN);
//! let frequency = Pitch::Hertz(FiniteF64::new(-0.0).unwrap());
//! let exact_ratio = Ratio::Rational(Rational::new(3, 2).unwrap());
//! let real_ratio = Ratio::Real(FiniteF64::new(1.5).unwrap());
//!
//! assert_ne!(degree, frequency);
//! assert_ne!(exact_ratio, real_ratio);
//! ```

use crate::types::{FiniteF64, Rational};

/// A Project pitch, retaining whether it was authored as a scale degree or
/// an absolute frequency.
///
/// Degree values are signed scale steps, not MIDI note numbers or semitones.
/// Hertz values retain every finite binary64 value, including zero, negative
/// values, signed zero, and subnormals. Musical validity is checked later.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Pitch {
    /// A signed scale degree, with no implied division or tuning.
    Degree(i64),
    /// An authored absolute frequency in Hertz.
    Hertz(FiniteF64),
}

/// A Project frequency ratio retaining its authored numeric representation.
///
/// `Rational` and `Real` are distinct Model variants even when they denote
/// the same mathematical value. Numeric comparison across variants is not
/// provided here; H.3d.2 owns that behavior. Hash is Rust collection support,
/// not a persistent content hash. Zero and negative ratios remain
/// representable for later semantic validation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Ratio {
    /// An exact normalized rational value.
    Rational(Rational),
    /// A finite binary64 value preserving its bit pattern.
    Real(FiniteF64),
}
