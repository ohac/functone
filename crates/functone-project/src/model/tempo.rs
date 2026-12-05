//! Project-owned Tempo Map definitions, separate from Runtime tempo maps.
//!
//! Tempo values are Rational quarter-note beats per minute. The authored
//! change order is retained for later validation; these types do not sort
//! changes, resolve BPM at a position, convert beats to seconds or frames, or
//! apply a sample rate. The map ID belongs to the containing definition map.
//!
//! A change applies from its absolute beat position onward. `base_bpm` applies
//! before the first change, which need not be at beat zero. Beat zero remains
//! absolute time zero; negative change positions are representable. With no
//! changes, the base BPM applies everywhere, and the last change continues
//! indefinitely.
//!
//! ```
//! use functone_project::model::{TempoChange, TempoMapDefinition};
//! use functone_project::Rational;
//!
//! let tempo = TempoMapDefinition {
//!     name: Some("Verse".to_owned()),
//!     description: None,
//!     base_bpm: Rational::new(120, 1).unwrap(),
//!     changes: vec![
//!         TempoChange {
//!             at: Rational::new(-4, 1).unwrap(),
//!             bpm: Rational::new(90, 1).unwrap(),
//!         },
//!         TempoChange {
//!             at: Rational::new(0, 1).unwrap(),
//!             bpm: Rational::new(120, 1).unwrap(),
//!         },
//!     ],
//! };
//! let copied_change = tempo.changes[0];
//! assert_eq!(copied_change.at, Rational::new(-4, 1).unwrap());
//! ```

use crate::types::Rational;

/// A Project Tempo Map's authored base tempo and ordered changes.
///
/// This named definition is keyed externally by `TempoMapId`; it intentionally
/// does not store an ID, sample rate, or resolved Runtime state. It derives
/// Model Equality and Clone like other named definitions and does not
/// implement `Hash`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TempoMapDefinition {
    /// Optional display name, preserved exactly as authored.
    pub name: Option<String>,
    /// Optional description, preserved exactly as authored.
    pub description: Option<String>,
    /// Quarter-note beats per minute before the first tempo change.
    pub base_bpm: Rational,
    /// Ordered authored changes; order, duplicates and redundant entries are
    /// retained for later validation.
    pub changes: Vec<TempoChange>,
}

/// A piecewise-constant tempo change at an absolute Rational beat position.
///
/// Its BPM applies from `at` until the next change, or indefinitely if there
/// is no later change. Negative positions are allowed. This value is only
/// data: it does not enforce positivity or strict ordering.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TempoChange {
    /// Absolute Rational beat position where the new BPM takes effect.
    pub at: Rational,
    /// Quarter-note beats per minute from this position onward.
    pub bpm: Rational,
}
