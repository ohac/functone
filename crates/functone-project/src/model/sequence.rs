//! Project-owned sequence event values.
//!
//! These authored values are separate from Runtime events. Relative time
//! fields use quarter-note beats (`1/1` is one quarter note); semantic checks
//! such as positive duration, valid pitch, and gate bounds belong to later
//! validation stages.
//!
//! A `NoteEvent` can be built and edited through its public fields:
//!
//! ```
//! use functone_project::model::{NoteEvent, NoteEventId, Pitch};
//! use functone_project::{FiniteF64, LogicalId, Rational};
//!
//! let mut note = NoteEvent {
//!     id: NoteEventId::new(LogicalId::new("note_1".to_owned()).unwrap()),
//!     start: Rational::new(-1, 4).unwrap(),
//!     duration: Rational::new(1, 1).unwrap(),
//!     gate: Rational::new(3, 4).unwrap(),
//!     pitch: Pitch::Degree(0),
//!     amplitude: FiniteF64::new(0.8).unwrap(),
//! };
//!
//! note.pitch = Pitch::Hertz(FiniteF64::new(440.0).unwrap());
//! note.amplitude = FiniteF64::new(1.2).unwrap();
//! assert_eq!(note.id.as_str(), "note_1");
//! assert_eq!(note.start, Rational::new(-1, 4).unwrap());
//! ```

use crate::model::{NoteEventId, Pitch};
use crate::{FiniteF64, Rational};

/// An authored Note Event in the Project Model.
///
/// `start`, `duration`, and `gate` are relative beat values measured with a
/// quarter note equal to one. The model preserves each field independently,
/// including representable values that violate musical constraints. It does
/// not resolve tuning, calculate an end position, normalize values, or map to
/// the Runtime's Note Event type; those checks and conversions belong to later
/// stages.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct NoteEvent {
    /// Persistent identity within the containing Sequence Definition.
    pub id: NoteEventId,
    /// Relative start position in quarter-note beats.
    pub start: Rational,
    /// Authored note duration in quarter-note beats.
    pub duration: Rational,
    /// Authored gate length in quarter-note beats.
    pub gate: Rational,
    /// Authored scale degree or absolute Hertz pitch.
    pub pitch: Pitch,
    /// Finite linear amplitude, retained without clamping or quantization.
    pub amplitude: FiniteF64,
}
