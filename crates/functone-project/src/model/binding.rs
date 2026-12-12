//! Static bindings that supply literal values, Parameters, or current-Note fields.
//!
//! Static means that the binding supplies a value for a Parameter evaluation;
//! a `NoteField` may produce a different value for each Voice Instance. These
//! bindings do not carry their expected type or resolution context.
//!
//! ```
//! use functone_project::model::{
//!     LiteralValue, NoteField, ParameterType, StaticBinding, TypedLiteral,
//! };
//! use functone_project::FiniteF64;
//! use std::str::FromStr;
//!
//! let frequency = StaticBinding::Literal(LiteralValue::Typed(
//!     TypedLiteral::F64(FiniteF64::new(440.0).unwrap()),
//! ));
//! assert_eq!(frequency.kind_name(), "literal");
//!
//! let parameter = StaticBinding::Parameter(
//!     "frequency".parse().unwrap(),
//! );
//! assert_eq!(parameter.kind_name(), "parameter");
//!
//! let note_field = NoteField::from_str("duration_frames").unwrap();
//! assert!(note_field.parameter_type().same_type_as(&ParameterType::FrameCount));
//! assert_eq!(StaticBinding::NoteField(note_field).kind_name(), "note_field");
//! ```
//!
//! Signal bindings are a separate tagged vocabulary. They retain reference IDs
//! and static sources, not Runtime signals:
//!
//! ```
//! use functone_project::model::{
//!     InputPortId, LiteralValue, NodeId, NodeOutputRef, NoteField, OutputPortId,
//!     SignalBinding, StaticBinding, TypedLiteral,
//! };
//! use functone_project::FiniteF64;
//! use std::str::FromStr;
//!
//! let node_output = SignalBinding::NodeOutput(NodeOutputRef {
//!     node: NodeId::from_str("oscillator").unwrap(),
//!     port: OutputPortId::from_str("audio").unwrap(),
//! });
//! let graph_input = SignalBinding::GraphInput(InputPortId::from_str("audio_in").unwrap());
//! let constant = SignalBinding::Constant(StaticBinding::Literal(LiteralValue::Typed(
//!     TypedLiteral::F64(FiniteF64::new(0.8).unwrap()),
//! )));
//! let note_gate = SignalBinding::NoteGate;
//! assert_eq!(node_output.kind_name(), "node_output");
//! assert_eq!(graph_input.kind_name(), "graph_input");
//! assert_eq!(constant.kind_name(), "constant");
//! assert_eq!(note_gate.kind_name(), "note_gate");
//! assert_eq!(note_gate.clone(), SignalBinding::NoteGate);
//! let _ = StaticBinding::NoteField(NoteField::Amplitude);
//! ```
//!
//! A Signal Binding cannot be nested as a Constant's Static Binding:
//!
//! ```compile_fail
//! use functone_project::model::SignalBinding;
//!
//! let invalid = SignalBinding::Constant(SignalBinding::NoteGate);
//! ```
//!
//! A Graph Input reference takes an input-port ID, not an output-port ID:
//!
//! ```compile_fail
//! use functone_project::model::{OutputPortId, SignalBinding};
//! use std::str::FromStr;
//!
//! let invalid = SignalBinding::GraphInput(OutputPortId::from_str("audio").unwrap());
//! ```
//!
//! The two binding families do not implicitly convert into one another:
//!
//! ```compile_fail
//! use functone_project::model::{SignalBinding, StaticBinding};
//!
//! fn requires_static(_: StaticBinding) {}
//! requires_static(SignalBinding::NoteGate);
//! ```
//!
//! ```compile_fail
//! use functone_project::model::{SignalBinding, StaticBinding};
//!
//! fn requires_signal(_: SignalBinding) {}
//! requires_signal(StaticBinding::NoteField(
//!     functone_project::model::NoteField::Amplitude,
//! ));
//! ```

use super::{InputPortId, LiteralValue, NodeOutputRef, ParameterId, ParameterType};
use core::fmt;
use core::str::FromStr;

/// A static source of a Parameter value.
///
/// `Static` describes the kind of value supply, not a guarantee that the value
/// is constant across an entire Project. A [`NoteField`] can vary for each
/// current Note in a Sequence Renderer Voice. The expected `ParameterType`,
/// Graph scope, resolution state, and resolved value are supplied by the use
/// site and are not stored here.
///
/// Raw literals remain valid only at Project Format positions where the
/// expected type is unavailable. A known-type decoding error must not fall
/// back to `LiteralValue::Raw`; structural and saveability checks are separate
/// from construction of this common Model enum.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StaticBinding {
    /// An owned typed or permitted unresolved raw literal.
    Literal(LiteralValue),
    /// A Parameter reference resolved in the binding's source Graph context.
    Parameter(ParameterId),
    /// An attribute of the currently planned Note, in a Voice context.
    NoteField(NoteField),
}

impl StaticBinding {
    /// Returns the Project Format `kind` tag for this binding form.
    pub const fn kind_name(&self) -> &'static str {
        match self {
            Self::Literal(_) => "literal",
            Self::Parameter(_) => "parameter",
            Self::NoteField(_) => "note_field",
        }
    }
}

/// A source from which a signal is supplied to a Port.
///
/// This stores the binding form only. It does not own Audio, Control, or
/// Analysis runtime data, nor does it retain an expected `PortType`, Graph
/// scope, resolution result, or source location. `Constant` explicitly
/// supplies a Control signal from a `StaticBinding` whose expected type is
/// always `F64`; `NoteGate` also supplies a Control signal in the permitted
/// current-Note Voice context. The common enum can represent contextually
/// invalid combinations for later structural validation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SignalBinding {
    /// A Node's output, resolved in the source Graph's local scope.
    NodeOutput(NodeOutputRef),
    /// A public Graph input, resolved in the source Graph's local scope.
    GraphInput(InputPortId),
    /// A time-invariant Control supplied by an F64 static value.
    Constant(StaticBinding),
    /// The current Note's Voice-local Gate Control.
    NoteGate,
}

/// One or more signal sources assigned to a Primitive Node input.
///
/// `Single` and `Multiple` are distinct Project structures. A `Multiple`
/// retains its order, duplicate bindings, and empty or one-element forms.
/// An unspecified input is represented by an absent key in the enclosing
/// `BTreeMap<InputPortId, PrimitiveInputBinding>`, not by a variant here.
///
/// This is a storage type only: it does not check an Operation Catalog's
/// expected shape, arity, type, or conditional-port rules. It is specific to
/// Primitive Node inputs; Graph Instance and Voice inputs and Graph Output
/// sources continue to use [`SignalBinding`] directly. The number of bindings
/// is not the number of Audio channels they may produce. Being representable
/// by this Rust type does not imply that a value is valid in every Project
/// Format use site.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PrimitiveInputBinding {
    /// A single source binding.
    Single(SignalBinding),
    /// An ordered group of source bindings, possibly empty or containing duplicates.
    Multiple(Vec<SignalBinding>),
}

impl SignalBinding {
    /// Returns the Project Format `kind` tag for this signal source.
    pub const fn kind_name(&self) -> &'static str {
        match self {
            Self::NodeOutput(_) => "node_output",
            Self::GraphInput(_) => "graph_input",
            Self::Constant(_) => "constant",
            Self::NoteGate => "note_gate",
        }
    }
}

/// A typed attribute supplied by a Sequence Renderer for the current Note.
///
/// This names the attribute, not a particular Note Event. Its value is
/// resolved by the enclosing Sequence Renderer context. `StartFrame` is the
/// absolute position on the common frame timeline; it is not Voice-local zero.
/// `FrequencyHz` is resolved from Note pitch and the selected Tuning, without
/// an implicit 12-TET or A440 default. `Amplitude` includes the hierarchy and
/// Renderer amplitude scales specified by Project Format.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NoteField {
    /// Resolved positive frequency in hertz; type `f64`.
    FrequencyHz,
    /// Note amplitude after hierarchy and Renderer scales; type `f64`.
    Amplitude,
    /// Note duration in frames (`note_end_frame - start_frame`); type `frame_count`.
    DurationFrames,
    /// Note Gate duration in frames (`gate_end_frame - start_frame`); type `frame_count`.
    GateFrames,
    /// Absolute onset on the common frame timeline; type `frame_position`.
    StartFrame,
    /// GM percussion note number (35 through 81); type `u32`.
    GmPercussionNoteNumber,
}

impl NoteField {
    /// All Note Fields in the Project Format vocabulary.
    pub const ALL: [Self; 6] = [
        Self::FrequencyHz,
        Self::Amplitude,
        Self::DurationFrames,
        Self::GateFrames,
        Self::StartFrame,
        Self::GmPercussionNoteNumber,
    ];

    /// Returns the exact Project Format field name.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::FrequencyHz => "frequency_hz",
            Self::Amplitude => "amplitude",
            Self::DurationFrames => "duration_frames",
            Self::GateFrames => "gate_frames",
            Self::StartFrame => "start_frame",
            Self::GmPercussionNoteNumber => "gm_percussion_note_number",
        }
    }

    /// Returns the fixed Parameter Type of this field.
    ///
    /// This identifies the field's declared type only. It does not resolve a
    /// Note, validate its use context, or compute the field value.
    pub const fn parameter_type(self) -> ParameterType {
        match self {
            Self::FrequencyHz | Self::Amplitude => ParameterType::F64,
            Self::DurationFrames | Self::GateFrames => ParameterType::FrameCount,
            Self::StartFrame => ParameterType::FramePosition,
            Self::GmPercussionNoteNumber => ParameterType::U32,
        }
    }
}

impl fmt::Display for NoteField {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for NoteField {
    type Err = NoteFieldError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::ALL
            .into_iter()
            .find(|field| field.as_str() == value)
            .ok_or(NoteFieldError)
    }
}

/// An error returned when a string is not an exact Project Note Field name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoteFieldError;

impl fmt::Display for NoteFieldError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("unknown Note Field name")
    }
}

impl std::error::Error for NoteFieldError {}
