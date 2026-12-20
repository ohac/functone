//! Owned Project Model types and identity primitives.
//!
//! The model is designed to retain representable semantic errors for later,
//! non-destructive validation. JSON syntax, type invariants, structural
//! validity, semantic validity and Runtime validity are separate concerns.
//! A value's type invariants do not imply complete Project validity. Model
//! values own their data and do not retain parser, source-map, catalog, report,
//! or Runtime state.
//!
//! Definitions use per-kind namespaces. Persistent references use typed IDs;
//! named definitions are represented by `BTreeMap<Id, Definition>`, with the
//! ID held only by the key. Ordered authored collections use `Vec` and retain
//! duplicates where validation must report them. Do not use this module for
//! Runtime IDs, indexes, or validation state.
//!
//! Project signal Ports use [`PortType`] and [`AnalysisKind`], independent of
//! the Runtime's signal vocabulary. Port compatibility is exact equality.
//!
//! A valid ID's lexical grammar is shared across all namespaces, but the Rust
//! types prevent accidental cross-namespace use:
//!
//! ```
//! use functone_project::model::{AssetId, GraphId};
//! use functone_project::LogicalId;
//! use std::collections::BTreeMap;
//!
//! let graph = GraphId::new(LogicalId::new("main_graph".to_owned()).unwrap());
//! let asset = AssetId::new(LogicalId::new("main_graph".to_owned()).unwrap());
//! let mut graphs = BTreeMap::new();
//! graphs.insert(graph.clone(), "graph definition");
//! assert_eq!(graphs.get("main_graph"), Some(&"graph definition"));
//! assert_eq!(graph.as_str(), asset.as_str());
//! ```
//!
//! A Graph ID cannot be supplied where an Asset ID is required:
//!
//! ```compile_fail
//! use functone_project::model::{AssetId, GraphId};
//! use functone_project::LogicalId;
//!
//! fn needs_asset(_: AssetId) {}
//! let graph = GraphId::new(LogicalId::new("main_graph".to_owned()).unwrap());
//! needs_asset(graph);
//! ```
//!
//! Port namespaces are distinct as well:
//!
//! ```compile_fail
//! use functone_project::model::{InputPortId, OutputPortId};
//! use functone_project::LogicalId;
//!
//! fn needs_input(_: InputPortId) {}
//! let output = OutputPortId::new(LogicalId::new("audio".to_owned()).unwrap());
//! needs_input(output);
//! ```
//!
//! Project-root metadata and settings are available without a placeholder
//! `Project` type:
//!
//! ```
//! use functone_project::model::{
//!     PROJECT_FORMAT_VERSION, ProjectDefaults, ProjectMetadata, ProjectSettings,
//! };
//!
//! let metadata = ProjectMetadata {
//!     name: Some("Sketch".to_owned()),
//!     ..ProjectMetadata::default()
//! };
//! let settings = ProjectSettings { sample_rate: 48_000 };
//! let defaults = ProjectDefaults::default();
//! assert_eq!(PROJECT_FORMAT_VERSION, 1);
//! assert!(!metadata.is_empty());
//! assert_eq!(settings.sample_rate, 48_000);
//! assert!(defaults.is_empty());
//! ```

mod asset;
mod asset_path;
mod binding;
mod builtin;
mod control;
mod file_hash;
mod graph;
mod id;
mod literal;
mod node;
mod parameter;
mod parameter_type;
mod pitch;
mod port;
mod port_type;
mod project;
mod reference;
mod sequence;
mod sequence_renderer;
mod tempo;
mod time;
mod tuning;

pub use asset::{AssetDefinition, AudioAssetFormat};
pub use asset_path::{AssetPath, AssetPathError, InvalidAssetPathComponent};
pub use binding::{NoteField, NoteFieldError, PrimitiveInputBinding, SignalBinding, StaticBinding};
pub use builtin::{
    BuiltinValue, CompressorKnee, FormantSynthFormant, FormantSynthKeyframe, SamplerLoop,
    SamplerRange, SinePartial,
};
pub use control::{ControlCurve, ControlDefinition, ControlInterpolation, ControlPoint};
pub use file_hash::{FileHash, FileHashError};
pub use graph::GraphDefinition;
pub use id::{
    AssetId, GraphId, InputPortId, NodeId, NoteEventId, OperationId, OutputPortId, ParameterId,
    SequenceId, SequenceInstanceId, TargetId, TargetOutputId, TempoMapId, TuningId,
};
pub use literal::{LiteralValue, TypedLiteral};
pub use node::{GraphInstanceDefinition, NodeDefinition, PrimitiveNodeDefinition};
pub use parameter::{ParameterConstraints, ParameterDefinition};
pub use parameter_type::{
    BuiltinType, BuiltinTypeError, EnumChoices, EnumChoicesError, ParameterType,
};
pub use pitch::{Pitch, Ratio};
pub use port::{InputPortDefinition, OutputPortDefinition};
pub use port_type::{AnalysisKind, AnalysisKindError, PortType};
pub use project::{PROJECT_FORMAT_VERSION, ProjectDefaults, ProjectMetadata, ProjectSettings};
pub use reference::NodeOutputRef;
pub use sequence::{
    AmplitudeRamp, NoteEvent, SequenceDefaults, SequenceDefinition, SequenceInstance, Swing,
    SwingSubdivision,
};
pub use sequence_renderer::{
    SampleRendererDefinition, SequenceRendererDefinition, SequenceRendererMode, VoiceDefinition,
};
pub use tempo::{TempoChange, TempoMapDefinition};
pub use time::{TimePosition, TimeRange};
pub use tuning::{TuningDefinition, TuningScale};

#[cfg(test)]
mod tests;
