//! Project-owned sequence event and instance values.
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
//!     pan: None,
//! };
//!
//! note.pitch = Pitch::Hertz(FiniteF64::new(440.0).unwrap());
//! note.amplitude = FiniteF64::new(1.2).unwrap();
//! assert_eq!(note.id.as_str(), "note_1");
//! assert_eq!(note.start, Rational::new(-1, 4).unwrap());
//! ```
//!
//! Sequence instances have fixed defaults for omitted transforms. The
//! definition reference is a logical ID and is not resolved by construction:
//!
//! ```
//! use functone_project::model::{SequenceId, SequenceInstance, SequenceInstanceId};
//! use std::str::FromStr;
//!
//! let id = SequenceInstanceId::from_str("verse_use").unwrap();
//! let sequence = SequenceId::from_str("missing_verse").unwrap();
//! let mut instance = SequenceInstance::new(id, sequence);
//! assert_eq!(instance.start, SequenceInstance::DEFAULT_START);
//! assert_eq!(instance.repeat, SequenceInstance::DEFAULT_REPEAT);
//!
//! instance.transpose = -2;
//! instance.name = Some("  lower voice\n".to_owned());
//! let explicit = SequenceInstance {
//!     id: instance.id.clone(),
//!     sequence: instance.sequence.clone(),
//!     name: instance.name.clone(),
//!     description: None,
//!     start: SequenceInstance::DEFAULT_START,
//!     transpose: -2,
//!     time_scale: SequenceInstance::DEFAULT_TIME_SCALE,
//!     amplitude_scale: SequenceInstance::DEFAULT_AMPLITUDE_SCALE,
//!     repeat: SequenceInstance::DEFAULT_REPEAT,
//!     swing: None,
//!     amplitude_ramp: None,
//! };
//! assert_eq!(instance, explicit);
//! ```
//!
//! Sequence defaults keep optional musical-context references without
//! resolving them. Their scope is the definition when used as the top-level
//! sequence; a nested child does not replace that top-level context:
//!
//! ```
//! use functone_project::model::{SequenceDefaults, TempoMapId, TuningId};
//!
//! let mut defaults = SequenceDefaults::default();
//! assert!(defaults.is_empty());
//! defaults.tuning = Some("missing_tuning".parse::<TuningId>().unwrap());
//! defaults.tempo_map = Some("performance".parse::<TempoMapId>().unwrap());
//! assert!(!defaults.is_empty());
//! ```
//!
//! A Sequence Definition owns ordered Notes and child Instances, but its ID
//! belongs to the containing Project map:
//!
//! ```
//! use functone_project::model::{
//!     NoteEvent, NoteEventId, Pitch, SequenceDefinition, SequenceId,
//!     SequenceInstance, SequenceInstanceId,
//! };
//! use functone_project::{FiniteF64, Rational};
//!
//! let mut sequence = SequenceDefinition::new(Rational::new(4, 1).unwrap());
//! sequence.name = Some("Verse".to_owned());
//! sequence.notes.push(NoteEvent {
//!     id: "first_note".parse::<NoteEventId>().unwrap(),
//!     start: Rational::new(-1, 4).unwrap(),
//!     duration: Rational::one(),
//!     gate: Rational::one(),
//!     pitch: Pitch::Degree(0),
//!     amplitude: FiniteF64::ONE,
//!     pan: None,
//! });
//! sequence.instances.push(SequenceInstance::new(
//!     "child_use".parse::<SequenceInstanceId>().unwrap(),
//!     "child_sequence".parse::<SequenceId>().unwrap(),
//! ));
//! sequence.length = Rational::new(8, 1).unwrap();
//! assert_eq!(sequence.notes.len(), 1);
//! assert_eq!(sequence.instances.len(), 1);
//! ```

use crate::model::{NoteEventId, Pitch, SequenceId, SequenceInstanceId, TempoMapId, TuningId};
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
    /// Optional fixed stereo pan in [-1, 1], interpreted by compatible renderers.
    pub pan: Option<FiniteF64>,
}

/// Optional musical-context references belonging to a Sequence Definition.
///
/// This Project-owned Model retains optional references to a Tuning and a
/// Performance Tempo Map. IDs may be unresolved; this type does not resolve
/// either reference or select a fallback. When its Sequence Definition is
/// used as a top-level Sequence, these defaults are candidates in resolving
/// that rendering unit's musical context. When the definition is expanded as
/// a child, its own defaults are retained but are not independently applied
/// to replace the top-level Sequence's context.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SequenceDefaults {
    /// Optional Tuning reference.
    pub tuning: Option<TuningId>,
    /// Optional Performance Tempo Map reference, not a Placement Tempo Map.
    pub tempo_map: Option<TempoMapId>,
}

impl SequenceDefaults {
    /// Returns true only when neither reference is specified.
    ///
    /// This checks whether IDs are present, not whether they resolve.
    pub fn is_empty(&self) -> bool {
        self.tuning.is_none() && self.tempo_map.is_none()
    }
}

/// A Project-owned, instrument- and DSP-independent Sequence Definition.
///
/// The definition's own `SequenceId` is held by its containing Project map,
/// not duplicated here. `length` is the explicit logical extent in beats,
/// with a quarter note equal to one; it is not inferred from events and does
/// not clip them. `notes` and `instances` retain their authored Vec order.
/// This value performs no semantic validation, reference resolution, length
/// calculation, or hierarchical expansion.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SequenceDefinition {
    /// Optional author-provided display name, retained verbatim.
    pub name: Option<String>,
    /// Optional author-provided description, retained verbatim.
    pub description: Option<String>,
    /// Optional Tuning and Performance Tempo Map references for this
    /// definition when used as a top-level Sequence.
    pub defaults: SequenceDefaults,
    /// Explicit logical extent in quarter-note beats; not a clipping bound.
    pub length: Rational,
    /// Authored Note Events in retained order.
    pub notes: Vec<NoteEvent>,
    /// Authored child Sequence Instances in retained order.
    pub instances: Vec<SequenceInstance>,
}

/// Swingable subdivision pair for a Sequence Instance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SwingSubdivision {
    /// Swing two eighth notes within each quarter-note beat.
    Eighth,
    /// Swing two sixteenth notes within each eighth-note beat.
    Sixteenth,
}

/// Rational long-subdivision share for an Instance-local Swing transform.
///
/// `ratio` is the fraction of each pair assigned to its first subdivision;
/// semantic validation requires `1/2 <= ratio < 1`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Swing {
    pub subdivision: SwingSubdivision,
    pub ratio: Rational,
}

/// Linear multiplier applied to Note amplitudes across one Instance use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct AmplitudeRamp {
    pub start: FiniteF64,
    pub end: FiniteF64,
}

impl SequenceDefinition {
    /// Creates a Sequence Definition with the required length and no optional
    /// metadata, defaults, Notes, or child Instances.
    ///
    /// The supplied `length` is retained as-is, including zero or negative
    /// values. Validation is a separate concern.
    pub fn new(length: Rational) -> Self {
        Self {
            name: None,
            description: None,
            defaults: SequenceDefaults::default(),
            length,
            notes: Vec::new(),
            instances: Vec::new(),
        }
    }
}

/// An authored child Sequence placement and its fixed transforms.
///
/// This Project-owned value stores only the referenced `SequenceId`; it does
/// not resolve or copy the referenced definition, detect cycles, apply
/// transforms, or perform semantic validation. `start` is a parent-relative
/// beat position where a quarter note is one. `transpose` is a signed scale
/// degree offset (not semitones or MIDI notes), `time_scale` multiplies
/// musical positions and lengths, `amplitude_scale` is a finite multiplier,
/// and `repeat` is the requested repetition count. Representable values such
/// as nonpositive time scales or a zero repeat count are retained for later
/// validation.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SequenceInstance {
    /// Persistent identity within the containing Sequence Definition.
    pub id: SequenceInstanceId,
    /// Logical ID of the referenced Sequence Definition.
    pub sequence: SequenceId,
    /// Optional author-provided display name, retained verbatim.
    pub name: Option<String>,
    /// Optional author-provided description, retained verbatim.
    pub description: Option<String>,
    /// Placement in parent-relative quarter-note beats.
    pub start: Rational,
    /// Signed Scale Degree offset applied to descendant Degree pitches.
    pub transpose: i64,
    /// Positive musical-time multiplier when semantically valid.
    pub time_scale: Rational,
    /// Finite amplitude multiplier, retained without clamping.
    pub amplitude_scale: FiniteF64,
    /// Repetition count; a positive value is required semantically.
    pub repeat: u32,
    /// Optional rational Swing transform applied to descendant event times.
    pub swing: Option<Swing>,
    /// Optional linear Note-amplitude multiplier across the full repeated use.
    pub amplitude_ramp: Option<AmplitudeRamp>,
}

impl SequenceInstance {
    /// Fixed Project Format default for an omitted `start` field.
    pub const DEFAULT_START: Rational = Rational::zero();
    /// Fixed Project Format default for an omitted `transpose` field.
    pub const DEFAULT_TRANSPOSE: i64 = 0;
    /// Fixed Project Format default for an omitted `time_scale` field.
    pub const DEFAULT_TIME_SCALE: Rational = Rational::one();
    /// Fixed Project Format default for an omitted `amplitude_scale` field.
    pub const DEFAULT_AMPLITUDE_SCALE: FiniteF64 = FiniteF64::ONE;
    /// Fixed Project Format default for an omitted `repeat` field.
    pub const DEFAULT_REPEAT: u32 = 1;

    /// Creates an instance with the given persistent IDs and format defaults.
    ///
    /// IDs are retained verbatim. This does not check whether `sequence`
    /// resolves or whether the defaulted values are valid in a larger model.
    pub fn new(id: SequenceInstanceId, sequence: SequenceId) -> Self {
        Self {
            id,
            sequence,
            name: None,
            description: None,
            start: Self::DEFAULT_START,
            transpose: Self::DEFAULT_TRANSPOSE,
            time_scale: Self::DEFAULT_TIME_SCALE,
            amplitude_scale: Self::DEFAULT_AMPLITUDE_SCALE,
            repeat: Self::DEFAULT_REPEAT,
            swing: None,
            amplitude_ramp: None,
        }
    }
}
