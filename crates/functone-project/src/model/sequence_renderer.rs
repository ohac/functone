//! Sequence Renderer Voice Definition values.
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

use super::{GraphId, InputPortId, OutputPortId, ParameterId, SignalBinding, StaticBinding};
use std::collections::BTreeMap;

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
/// All five [`NoteField`](super::NoteField) variants may be represented as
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
