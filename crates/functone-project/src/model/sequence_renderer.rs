//! Sequence Renderer Mode, Definition, and Voice values.
//!
//! A [`VoiceDefinition`] is an internally owned part of a Sequence Renderer,
//! not a Node kind. It references an ordinary Graph and one of that Graph's
//! public Outputs. `graph` and `output` are required values; arguments and
//! inputs are maps keyed by the Voice Graph's public Parameter and Input IDs.
//!
//! Argument values use [`StaticBinding`]. Parameter references inside them
//! resolve in the Graph containing the Renderer, while `NoteField` values
//! read from the current Note Context. Input values use one [`SignalBinding`]
//! each: Graph Input and Node Output references resolve in the Renderer’s
//! containing Graph, and NoteGate is available only in this Voice Input
//! context. Constant inputs may use `frequency_hz` and `amplitude` NoteFields
//! under the Project Format contract. Other structurally representable but
//! disallowed forms are retained by this Model type; retention does not imply
//! Project Format validity.
//!
//! The selected Output must resolve to an Audio Output, but this value does
//! not own the referenced Graph or Output Definition and does not check its
//! existence, type, source, or renderability. Constructors do not resolve
//! references, apply defaults, evaluate bindings, or create Note Context
//! values.

use super::{
    GraphId, InputPortId, LiteralValue, OutputPortId, ParameterId, SequenceId, SignalBinding,
    StaticBinding, TimePosition, TypedLiteral,
};
use crate::{FiniteF64, Rational};
use std::collections::BTreeMap;

/// The supported Sequence Renderer execution mode.
///
/// `PerNote` is the Project Format tag `per_note`. The mode is explicit and
/// has no implicit constructor default; unknown future tags are not represented
/// by an opaque variant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SequenceRendererMode {
    /// Render the selected Voice Graph once for each expanded Note.
    PerNote,
}

impl SequenceRendererMode {
    /// Returns the exact Project Format tag for this mode.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::PerNote => "per_note",
        }
    }
}

/// A Sequence Renderer-owned configuration for rendering one ordinary Graph
/// as a per-note Voice.
///
/// This is not a standalone Node or a special Graph type. `graph` resolves
/// project-wide; `output` names an Output in that Voice Graph and is required
/// to be Audio once resolved. `arguments` keys name Voice Graph Parameters;
/// their [`StaticBinding`] values use the containing Renderer Graph's scope
/// for Parameter references and the current Note Context for NoteFields.
/// `inputs` keys name Voice Graph Inputs, while references inside their
/// [`SignalBinding`] values use the containing Renderer Graph. Each Input has
/// exactly one Signal Binding in this Model; Primitive multiple-input
/// bindings do not apply here.
///
/// All six [`NoteField`](super::NoteField) variants may be represented as
/// direct Argument values, subject to exact destination Parameter Type
/// matching. In a Constant Input, only `frequency_hz` and `amplitude` are
/// allowed by Project Format; [`SignalBinding::NoteGate`] is a separate
/// Binding allowed only in Voice Inputs. The common Binding types can retain
/// contextually disallowed values, which does not make those values valid for
/// a Project.
///
/// The Voice Graph and Output Definition are referenced, not owned. Changing
/// `graph` or `output` does not rewrite the other field or either map. This
/// type performs no resolution, validation, default application, Binding
/// evaluation, or rendering.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VoiceDefinition {
    /// Project-wide Graph Definition used as the Voice.
    pub graph: GraphId,
    /// Required selected public Output of the Voice Graph; it must resolve to Audio.
    pub output: OutputPortId,
    /// Voice Graph Parameter destinations to parent-Graph or Note Context values.
    pub arguments: BTreeMap<ParameterId, StaticBinding>,
    /// Voice Graph Input destinations to single signal Bindings in parent scope.
    pub inputs: BTreeMap<InputPortId, SignalBinding>,
}

impl VoiceDefinition {
    /// Creates a Voice reference with empty Argument and Input maps.
    ///
    /// This stores the required Graph and Output IDs without checking that
    /// either Definition exists, that the Output is Audio, or that the
    /// selected Output is renderable.
    pub fn new(graph: GraphId, output: OutputPortId) -> Self {
        Self {
            graph,
            output,
            arguments: BTreeMap::new(),
            inputs: BTreeMap::new(),
        }
    }
}

/// Authored configuration for the Project-layer `sequence_renderer` Node.
///
/// This is an orchestration definition, not a Runtime DSP Primitive. Every
/// setting is retained as a [`StaticBinding`] with its Project Format expected
/// type; no setting is evaluated or resolved here. `mode` and `voice` are
/// required. The five settings with fixed defaults are non-optional bindings
/// initialized by [`new`](Self::new); a future Reader normalizes an omitted
/// JSON value to that same literal Binding, and canonical output always emits
/// the retained Binding. `sequence` and `output_channels` have no default and
/// remain `None` when omitted, representing saveable semantic incompleteness
/// until a render requires them. `tuning`, `tempo_map`, and `tempo_origin` are
/// optional context-dependent selections and remain `None` until a Resolver
/// applies the sequence/project defaults or Tempo Origin rule.
///
/// Renderer-setting `StaticBinding::Parameter` references use the Graph
/// containing this Node. Sequence, Tuning, and Tempo Map literals refer
/// project-wide. The nested [`VoiceDefinition`] separately carries Voice
/// Graph destinations, parent-Graph references, and Note Context bindings.
/// `NoteField` is not allowed in Renderer settings. Explicit invalid values
/// are not replaced by fixed or inherited defaults. The common Model types
/// can retain contextually invalid values, but that does not make them valid
/// Project Format input.
///
/// The Node ID belongs to an enclosing Graph map and the `kind` tag is
/// represented by [`super::NodeDefinition`]. The fixed `audio` output and its definition are not
/// duplicated in this value. Construction and editing do not validate,
/// resolve references, apply contextual defaults, evaluate bindings, or
/// render a Sequence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SequenceRendererDefinition {
    /// Required execution mode; currently only `PerNote` is supported.
    pub mode: SequenceRendererMode,
    /// Optional human-readable name retained as authored.
    pub name: Option<String>,
    /// Optional description retained as authored.
    pub description: Option<String>,
    /// Sequence reference (`SequenceRef`); absent means no renderable Sequence is selected.
    pub sequence: Option<StaticBinding>,
    /// Placement (`TimePosition`), with fixed default `Frame(0)`.
    pub placement: StaticBinding,
    /// Optional Tuning reference (`TuningRef`), resolved from context if absent.
    pub tuning: Option<StaticBinding>,
    /// Optional performance Tempo Map reference (`TempoMapRef`), resolved from context if absent.
    pub tempo_map: Option<StaticBinding>,
    /// Optional Rational Tempo Origin, resolved contextually if absent.
    pub tempo_origin: Option<StaticBinding>,
    /// Transpose (`I64`), with fixed default `0`.
    pub transpose: StaticBinding,
    /// Time scale (`Rational`), with fixed default `1/1`.
    pub time_scale: StaticBinding,
    /// Amplitude scale (`F64`), with fixed default `1.0`.
    pub amplitude_scale: StaticBinding,
    /// Repeat count (`U32`), with fixed default `1`.
    pub repeat: StaticBinding,
    /// Optional output channel count (`U32`); it has no inferred default.
    pub output_channels: Option<StaticBinding>,
    /// Voice Graph and interface bindings owned by this Renderer.
    pub voice: VoiceDefinition,
}

/// A project-layer renderer that places the whole contents of a Sequence's
/// one-shot Sample Events on the audio timeline.
///
/// This renderer has no pitch, gate, Voice Graph, or per-event playback-rate
/// semantics. Its Sequence reference is resolved by the Project reader.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SampleRendererDefinition {
    /// Sequence containing one-shot Asset placements.
    pub sequence: SequenceId,
    /// Optional display name retained as authored.
    pub name: Option<String>,
    /// Optional description retained as authored.
    pub description: Option<String>,
}

impl SampleRendererDefinition {
    /// Creates a Sample Renderer reference without metadata.
    pub fn new(sequence: SequenceId) -> Self {
        Self {
            sequence,
            name: None,
            description: None,
        }
    }
}

impl SequenceRendererDefinition {
    /// Creates a Renderer with explicit mode/Voice and the Project Format's
    /// fixed defaults.
    ///
    /// `sequence`, `tuning`, `tempo_map`, `tempo_origin`, and
    /// `output_channels` begin unspecified. This does not create an empty
    /// Sequence, choose a channel count, apply Project/Sequence defaults, or
    /// resolve a context-dependent Tempo Origin. It also does not validate the
    /// Voice, its selected Output, or any Binding.
    pub fn new(mode: SequenceRendererMode, voice: VoiceDefinition) -> Self {
        Self {
            mode,
            name: None,
            description: None,
            sequence: None,
            placement: StaticBinding::Literal(LiteralValue::Typed(TypedLiteral::TimePosition(
                TimePosition::Frame(0),
            ))),
            tuning: None,
            tempo_map: None,
            tempo_origin: None,
            transpose: StaticBinding::Literal(LiteralValue::Typed(TypedLiteral::I64(0))),
            time_scale: StaticBinding::Literal(LiteralValue::Typed(TypedLiteral::Rational(
                Rational::one(),
            ))),
            amplitude_scale: StaticBinding::Literal(LiteralValue::Typed(TypedLiteral::F64(
                FiniteF64::ONE,
            ))),
            repeat: StaticBinding::Literal(LiteralValue::Typed(TypedLiteral::U32(1))),
            output_channels: None,
            voice,
        }
    }
}
