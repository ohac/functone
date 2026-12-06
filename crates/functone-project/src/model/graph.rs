//! Project-owned Graph Definition and its typed interface/node maps.
//!
//! A [`GraphDefinition`] is one declarative Project Graph, not a Runtime Graph.
//! Its `GraphId` is the key in the containing Project's graph map and is not
//! stored in the value. Parameter, Input Port, Node, and Output Port maps use
//! their existing independent typed-ID namespaces. Nodes of all three kinds
//! share one `NodeId` map.
//!
//! Connections are retained by the existing Binding fields on Nodes and Graph
//! Outputs; this type has no separate connection list. The maps independently
//! own their Definitions. Validly typed unresolved references and cyclic
//! references can be retained, and removing a Definition does not rewrite
//! other references. Model retention does not establish Project Format
//! validity, saveability, or renderability. This type does not resolve,
//! validate, expand, or create a Runtime Graph.
//!
//! ```
//! use functone_project::model::{GraphDefinition, NodeDefinition, PrimitiveNodeDefinition};
//! use std::collections::BTreeMap;
//!
//! let mut graph = GraphDefinition::new();
//! let nodes: &BTreeMap<_, NodeDefinition> = &graph.nodes;
//! assert!(nodes.is_empty());
//! graph.nodes.insert("osc".parse().unwrap(), PrimitiveNodeDefinition::new("sine".parse().unwrap()).into());
//! assert_eq!(graph.nodes.len(), 1);
//! ```

use super::{
    InputPortDefinition, InputPortId, NodeDefinition, NodeId, OutputPortDefinition, OutputPortId,
    ParameterDefinition, ParameterId,
};
use std::collections::BTreeMap;

/// One Project-layer Graph Definition.
///
/// The optional metadata and four maps correspond to the Graph object fields
/// in Project Format. A Graph ID is held externally as the containing
/// Project's `BTreeMap<GraphId, GraphDefinition>` key. `parameters`, `inputs`,
/// `nodes`, and `outputs` use separate `ParameterId`, `InputPortId`, `NodeId`,
/// and `OutputPortId` namespaces. Graph Instance and Sequence Renderer nodes
/// refer to other Graphs by `GraphId`; they do not recursively own those
/// Definitions.
///
/// The default and [`new`](Self::new) value is an empty Graph with no metadata
/// and four empty maps. Project JSON may omit any of these maps; a future
/// Reader normalizes omission and explicit empty maps to this same value, and
/// canonical output emits all four maps. This Model constructor does not read
/// JSON or implement that normalization or serialization rule.
///
/// Connections live in existing `SignalBinding`, `PrimitiveInputBinding`,
/// and Graph Output `source` values rather than in an independent connection
/// collection. All maps own their values independently. Unresolved IDs,
/// incomplete Graphs, and cycles can be retained; deleting or replacing a map
/// entry does not repair references elsewhere. This does not make every
/// retained value structurally valid or renderable. No validation, reference
/// resolution, cycle detection, Graph expansion, or Runtime Graph creation is
/// performed here.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct GraphDefinition {
    /// Optional Graph display name, retained exactly as authored.
    pub name: Option<String>,
    /// Optional Graph description, retained exactly as authored.
    pub description: Option<String>,
    /// Graph Parameters keyed by their Graph-local IDs.
    pub parameters: BTreeMap<ParameterId, ParameterDefinition>,
    /// Public Graph signal Inputs keyed by their Graph-local IDs.
    pub inputs: BTreeMap<InputPortId, InputPortDefinition>,
    /// All Primitive, Graph Instance, and Sequence Renderer Nodes in one map.
    pub nodes: BTreeMap<NodeId, NodeDefinition>,
    /// Public Graph signal Outputs keyed by their Graph-local IDs.
    pub outputs: BTreeMap<OutputPortId, OutputPortDefinition>,
}

impl GraphDefinition {
    /// Creates an empty Graph Definition.
    ///
    /// This is equivalent to [`Default::default`]. It does not create a Graph
    /// ID, metadata, interface ports, Parameters, Nodes, or Runtime state.
    pub fn new() -> Self {
        Self::default()
    }
}
