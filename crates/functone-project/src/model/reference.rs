//! Composite logical references used by Project bindings.
//!
//! A `NodeOutputRef` is resolved in the containing Graph scope supplied by
//! the use site. Equal reference values identify the same ID pair, but do not
//! prove that they resolve to the same definition in different Graph scopes.
//! Missing Node and Port definitions can still be retained by this Model type.
//!
//! ```
//! use functone_project::model::{NodeId, NodeOutputRef, OutputPortId};
//! use std::str::FromStr;
//!
//! let reference = NodeOutputRef {
//!     node: NodeId::from_str("oscillator").unwrap(),
//!     port: OutputPortId::from_str("audio").unwrap(),
//! };
//! assert_eq!(reference.node.as_str(), "oscillator");
//! assert_eq!(reference.port.as_str(), "audio");
//! ```
//!
//! The `port` field requires an output-port ID, not an input-port ID:
//!
//! ```compile_fail
//! use functone_project::model::{NodeId, NodeOutputRef, InputPortId};
//! use std::str::FromStr;
//!
//! let reference = NodeOutputRef {
//!     node: NodeId::from_str("oscillator").unwrap(),
//!     port: InputPortId::from_str("audio").unwrap(),
//! };
//! ```
//!
//! The `node` field requires a node ID, not a Graph definition ID:
//!
//! ```compile_fail
//! use functone_project::model::{GraphId, NodeOutputRef, OutputPortId};
//! use std::str::FromStr;
//!
//! let reference = NodeOutputRef {
//!     node: GraphId::from_str("main_graph").unwrap(),
//!     port: OutputPortId::from_str("audio").unwrap(),
//! };
//! ```

use super::{NodeId, OutputPortId};

/// A reference to one Node output in the containing Graph's local scope.
///
/// The value owns only the logical IDs. It retains no Graph ID, resolution
/// result, target definition, source location, or Runtime identifier. Its
/// equality compares the ID pair and does not imply that the reference is
/// resolved or that equal values used in different Graph scopes have the same
/// target.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct NodeOutputRef {
    /// Node ID interpreted in the containing Graph scope.
    pub node: NodeId,
    /// Output Port ID interpreted on that Node.
    pub port: OutputPortId,
}
