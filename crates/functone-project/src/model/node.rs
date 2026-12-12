//! Primitive, Graph Instance, and unified Node Definition values.
//!
//! The concrete structs correspond to Project Node kinds `primitive` and
//! `graph`; [`NodeDefinition`] unifies those with `sequence_renderer` and the
//! Early CLI `sample_renderer`
//! kind. Their `NodeId` and `kind` are supplied by the containing Graph's
//! `nodes` map key and this enum, respectively; neither is repeated in a
//! concrete value. Constructors preserve authored data and do not consult a
//! Catalog, resolve references, apply defaults, validate bindings, or create
//! outputs.
//!
//! A Primitive's `parameters` keys address Operation Catalog Parameters,
//! while `StaticBinding::Parameter` values inside them resolve in the
//! containing Graph. Its `inputs` keys address Operation Catalog input ports
//! and use the Primitive-only [`PrimitiveInputBinding`].
//!
//! A Graph Instance's `graph` refers to a Project-wide Graph Definition.
//! Its `arguments` and `inputs` keys address the referenced child Graph's
//! Parameter and public Input maps. Parameter or Graph Input references inside
//! those Bindings resolve in the containing parent Graph. Node Output
//! references also resolve in that parent Graph. The referenced Graph's
//! public outputs are derived from that Definition and are not copied here.
//! Map key namespaces are contextual and are not distinguished by additional
//! typed-ID wrappers.
//!
//! The public maps retain lexically valid unresolved IDs and contextual
//! mismatches. Such retention does not imply that every value is structurally
//! valid, saveable, or renderable under the Project Format.

use super::{
    GraphId, InputPortId, OperationId, ParameterId, PrimitiveInputBinding,
    SampleRendererDefinition, SequenceRendererDefinition, SignalBinding, StaticBinding,
};
use std::collections::BTreeMap;

/// A Project `primitive` Node that invokes an Operation Catalog entry.
///
/// `operation` is the stable Project Operation ID, not a Runtime `AudioOp`,
/// Runtime module identity, or Render Key. The `NodeId` is an external key in
/// the containing Graph's nodes map. `parameters` keys name Parameters of the
/// Operation; a `StaticBinding::Parameter` value refers to a Parameter in the
/// containing Graph. `inputs` keys name Operation input ports and values use
/// Primitive-only Single/Multiple storage. No Operation outputs or Catalog
/// declarations are duplicated in this struct.
///
/// The constructor performs no Catalog lookup, default completion, binding
/// evaluation, validation, or reference resolution. A lexically valid but
/// unknown Operation ID can be retained here, although an unknown operation
/// is a Project Format Structural Error and is not normally saveable. Editing
/// `operation` does not rewrite the metadata or either map.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrimitiveNodeDefinition {
    /// Stable Project Operation ID (the JSON `op` field).
    pub operation: OperationId,
    /// Optional descriptive name retained as authored.
    pub name: Option<String>,
    /// Optional description retained as authored.
    pub description: Option<String>,
    /// Operation Parameter names to static values/references.
    pub parameters: BTreeMap<ParameterId, StaticBinding>,
    /// Operation input names to Primitive Single/Multiple signal bindings.
    pub inputs: BTreeMap<InputPortId, PrimitiveInputBinding>,
}

impl PrimitiveNodeDefinition {
    /// Creates a Primitive Node with empty maps and no metadata.
    ///
    /// This does not check whether `operation` is known or populate the
    /// Operation's Parameters, Inputs, or Outputs.
    pub fn new(operation: OperationId) -> Self {
        Self {
            operation,
            name: None,
            description: None,
            parameters: BTreeMap::new(),
            inputs: BTreeMap::new(),
        }
    }
}

/// A Project `graph` Node that references another Graph Definition.
///
/// `graph` resolves against the Project-wide Graph map; the `NodeId` is an
/// external key in the containing Graph's nodes map. The `arguments` and
/// `inputs` map keys name destinations in the referenced child Graph, while
/// Parameter, Graph Input, and Node Output references inside their Bindings
/// use the parent/containing Graph scope. In particular, Arguments use
/// [`StaticBinding`] and Inputs use one [`SignalBinding`] each, not
/// [`PrimitiveInputBinding`].
///
/// The referenced Graph and its outputs are not owned or copied here. The
/// constructor does not resolve `graph`, populate maps from the child
/// interface, apply Parameter defaults, or validate Binding context. Editing
/// `graph` leaves all authored maps and metadata intact.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphInstanceDefinition {
    /// Project-wide Graph Definition reference (the JSON `graph` field).
    pub graph: GraphId,
    /// Optional descriptive name retained as authored.
    pub name: Option<String>,
    /// Optional description retained as authored.
    pub description: Option<String>,
    /// Child Graph Parameter destinations to parent-context static Bindings.
    pub arguments: BTreeMap<ParameterId, StaticBinding>,
    /// Child Graph Input destinations to parent-context signal Bindings.
    pub inputs: BTreeMap<InputPortId, SignalBinding>,
}

impl GraphInstanceDefinition {
    /// Creates a Graph Instance with empty maps and no metadata.
    ///
    /// This stores the Project-wide Graph ID without checking that a
    /// Definition exists or importing any child interface values.
    pub fn new(graph: GraphId) -> Self {
        Self {
            graph,
            name: None,
            description: None,
            arguments: BTreeMap::new(),
            inputs: BTreeMap::new(),
        }
    }
}

/// One of the three closed Project Graph Node Definition kinds.
///
/// `Primitive` corresponds to JSON kind `primitive`, `GraphInstance` to
/// `graph`, `SequenceRenderer` to `sequence_renderer`, and `SampleRenderer` to
/// `sample_renderer`. A `NodeId` remains
/// the external key in the containing Graph's `nodes` map. The nested
/// [`super::VoiceDefinition`] inside a Sequence Renderer is not an independent
/// Node kind.
///
/// Each variant owns its existing concrete Definition without copying its
/// metadata or payload. [`Clone`] produces independently owned values and
/// derived equality compares the selected variant and its payload
/// structurally. `kind_name` returns the stable Project tag. The metadata
/// accessors borrow or edit the actual concrete Definition and do not
/// normalize its values.
///
/// This enum preserves the concrete types' distinction between Model
/// retention and Project Format validity. It performs no Catalog lookup,
/// reference resolution, validation, binding evaluation, or rendering.
///
/// ```
/// use functone_project::model::{NodeDefinition, PrimitiveNodeDefinition};
///
/// let mut node = NodeDefinition::from(PrimitiveNodeDefinition::new(
///     "gain".parse().unwrap(),
/// ));
/// assert_eq!(node.kind_name(), "primitive");
/// *node.name_mut() = Some("Lead Synth".to_owned());
/// assert_eq!(node.name(), Some("Lead Synth"));
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NodeDefinition {
    /// Operation Catalog-backed Node (`kind: "primitive"`).
    Primitive(PrimitiveNodeDefinition),
    /// Reference to another Graph (`kind: "graph"`).
    GraphInstance(GraphInstanceDefinition),
    /// Project-layer Sequence orchestration Node (`kind: "sequence_renderer"`).
    SequenceRenderer(SequenceRendererDefinition),
    /// A project-layer Sequence of one-shot Sample placements.
    SampleRenderer(SampleRendererDefinition),
}

impl NodeDefinition {
    /// Returns the exact Project Format `kind` tag for this variant.
    pub const fn kind_name(&self) -> &'static str {
        match self {
            Self::Primitive(_) => "primitive",
            Self::GraphInstance(_) => "graph",
            Self::SequenceRenderer(_) => "sequence_renderer",
            Self::SampleRenderer(_) => "sample_renderer",
        }
    }

    /// Borrows the authored Name from the concrete Definition, if present.
    ///
    /// This does not synthesize a display name from an Operation, Graph, or
    /// Node ID and does not normalize whitespace or empty strings.
    pub fn name(&self) -> Option<&str> {
        match self {
            Self::Primitive(node) => node.name.as_deref(),
            Self::GraphInstance(node) => node.name.as_deref(),
            Self::SequenceRenderer(node) => node.name.as_deref(),
            Self::SampleRenderer(node) => node.name.as_deref(),
        }
    }

    /// Borrows the authored Description from the concrete Definition, if present.
    pub fn description(&self) -> Option<&str> {
        match self {
            Self::Primitive(node) => node.description.as_deref(),
            Self::GraphInstance(node) => node.description.as_deref(),
            Self::SequenceRenderer(node) => node.description.as_deref(),
            Self::SampleRenderer(node) => node.description.as_deref(),
        }
    }

    /// Returns a mutable reference to the concrete Definition's Name field.
    ///
    /// Editing this field does not change the Description, kind, or payload.
    pub fn name_mut(&mut self) -> &mut Option<String> {
        match self {
            Self::Primitive(node) => &mut node.name,
            Self::GraphInstance(node) => &mut node.name,
            Self::SequenceRenderer(node) => &mut node.name,
            Self::SampleRenderer(node) => &mut node.name,
        }
    }

    /// Returns a mutable reference to the concrete Definition's Description field.
    ///
    /// Editing this field does not change the Name, kind, or payload.
    pub fn description_mut(&mut self) -> &mut Option<String> {
        match self {
            Self::Primitive(node) => &mut node.description,
            Self::GraphInstance(node) => &mut node.description,
            Self::SequenceRenderer(node) => &mut node.description,
            Self::SampleRenderer(node) => &mut node.description,
        }
    }
}

impl From<PrimitiveNodeDefinition> for NodeDefinition {
    fn from(value: PrimitiveNodeDefinition) -> Self {
        Self::Primitive(value)
    }
}

impl From<GraphInstanceDefinition> for NodeDefinition {
    fn from(value: GraphInstanceDefinition) -> Self {
        Self::GraphInstance(value)
    }
}

impl From<SequenceRendererDefinition> for NodeDefinition {
    fn from(value: SequenceRendererDefinition) -> Self {
        Self::SequenceRenderer(value)
    }
}

impl From<SampleRendererDefinition> for NodeDefinition {
    fn from(value: SampleRendererDefinition) -> Self {
        Self::SampleRenderer(value)
    }
}
