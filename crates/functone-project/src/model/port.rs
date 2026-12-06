//! Public Graph input and output port definitions.
//!
//! These values describe a user Graph's fixed public interface. They are
//! separate from Operation Catalog port declarations. IDs belong to the
//! containing Graph's maps, not to these values. Constructors retain the
//! supplied values without checking binding context, resolving references,
//! or validating the Project.
//!
//! Graph Input defaults are stored with the common [`SignalBinding`] type so
//! edits can be retained without adding a second binding vocabulary. The
//! Project Format only permits a Control input default that is a Constant
//! containing a literal F64 value. Other representable bindings remain
//! invalid at that use site and require later structural validation. No
//! default is synthesized for Audio or Analysis inputs.
//!
//! An Output source is optional. `None` represents the known unconnected
//! Output state, which is saveable but semantically incomplete. Canonical
//! Project output omits its `source` field. A present binding is retained but
//! is not resolved or checked against the declared port type here.
//!
//! ```
//! use functone_project::model::{
//!     InputPortDefinition, OutputPortDefinition, PortType, SignalBinding,
//! };
//!
//! let input = InputPortDefinition::new(PortType::Control);
//! assert!(input.default.is_none());
//!
//! let output = OutputPortDefinition::new(PortType::Audio);
//! assert!(output.source.is_none());
//! let _ = SignalBinding::NoteGate; // A representable value is not necessarily valid at every use site.
//! ```

use super::{PortType, SignalBinding};

/// A public input in a Graph Definition.
///
/// The `InputPortId` is stored as the key in the containing Graph's inputs
/// map. `default` is retained as a `SignalBinding`; the current Project Format
/// permits only a Control input with a Constant containing a literal F64
/// Static Binding. This struct does not enforce that contextual rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InputPortDefinition {
    /// The declared signal type, including any Analysis subtype.
    pub port_type: PortType,
    /// Optional display name, retained exactly as supplied.
    pub name: Option<String>,
    /// Optional description, retained exactly as supplied.
    pub description: Option<String>,
    /// Optional authored Graph Input default; no value is synthesized.
    pub default: Option<SignalBinding>,
}

impl InputPortDefinition {
    /// Creates a public Graph input with no metadata or default.
    ///
    /// This constructor performs no binding validation, type checking,
    /// reference resolution, or default evaluation.
    pub const fn new(port_type: PortType) -> Self {
        Self {
            port_type,
            name: None,
            description: None,
            default: None,
        }
    }
}

/// A public output in a Graph Definition.
///
/// The `OutputPortId` is stored as the key in the containing Graph's outputs
/// map. `source: None` is a known, saveable unconnected Output and receives a
/// Semantic Error under the Project Format. When present, a source retains a
/// common `SignalBinding`; this struct does not check its context, resolve its
/// references, or compare its eventual type with `port_type`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutputPortDefinition {
    /// The declared signal type, including any Analysis subtype.
    pub port_type: PortType,
    /// Optional display name, retained exactly as supplied.
    pub name: Option<String>,
    /// Optional description, retained exactly as supplied.
    pub description: Option<String>,
    /// Optional authored source; `None` represents an unconnected Output.
    pub source: Option<SignalBinding>,
}

impl OutputPortDefinition {
    /// Creates a public Graph output with no metadata or source.
    ///
    /// `None` is retained as the Project Format's saveable incomplete-output
    /// state. This constructor performs no binding validation, reference
    /// resolution, or port-type checking.
    pub const fn new(port_type: PortType) -> Self {
        Self {
            port_type,
            name: None,
            description: None,
            source: None,
        }
    }
}
