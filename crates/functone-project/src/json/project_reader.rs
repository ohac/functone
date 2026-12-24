//! Strict, intentionally small Project Format v1 reader for the early Graph
//! rendering slice. This is not the complete Project Reader.

use std::{collections::BTreeMap, fmt, str::FromStr};

use crate::{
    Code, DetailValue, Diagnostic, JsonLimits, JsonPointer, Location, Rational, Stage,
    json::{
        parser::{JsonParseError, parse_json},
        value::{JsonDocument, JsonMember, JsonNodeId, JsonValue},
    },
    model::{
        AmplitudeRamp, AssetDefinition, AssetId, AssetPath, AudioAssetFormat, BuiltinValue,
        CompressorKnee, ControlCurve, ControlDefinition, ControlInterpolation, ControlPoint,
        FileHash, FormantSynthFormant, FormantSynthKeyframe, GraphDefinition, GraphId,
        LiteralValue, NodeId, NodeOutputRef, NoteEvent, NoteEventId, NoteField, OperationId,
        OutputPortDefinition, OutputPortId, ParameterDefinition, ParameterId, ParameterType, Pitch,
        PortType, PrimitiveNodeDefinition, ProjectDefaults, ProjectMetadata, ProjectSettings,
        Ratio, SampleRendererDefinition, SequenceDefinition, SequenceId, SequenceInstance,
        SequenceInstanceId, SequenceRendererDefinition, SequenceRendererMode, SignalBinding,
        StaticBinding, Swing, SwingSubdivision, TempoChange, TempoMapDefinition, TempoMapId,
        TuningDefinition, TuningId, TuningScale, TypedLiteral, VoiceDefinition,
    },
    parse_i64_decimal, parse_rational, parse_u64_decimal,
    types::{FiniteF64, LogicalId},
};

/// Temporary limit for the early Graph-rendering Project subset.
pub const MAX_EARLY_GRAPH_NODES: usize = 256;
/// Temporary limit on a frame-domain Control Curve's authored points.
pub const MAX_EARLY_CONTROL_POINTS: usize = 4096;
/// Temporary limit on an inline Control Samples signal.
pub const MAX_EARLY_CONTROL_SAMPLES: usize = 8_000_000;
/// Temporary cap on Project-wide Sequences accepted by Sequence rendering.
pub const MAX_EARLY_SEQUENCE_DEFINITIONS: usize = 256;
/// Temporary cap on Project-wide Graph Definitions in Sequence rendering.
pub const MAX_EARLY_SEQUENCE_GRAPHS: usize = 257;
/// Temporary cap on authored one-shot sample placements per Sequence.
pub const MAX_EARLY_SEQUENCE_SAMPLES: usize = 1024;
const MAX_EARLY_MIX_INPUTS: usize = 256;
/// Maximum Formants in one FormantSynth keyframe.
pub const MAX_EARLY_FORMANT_SYNTH_FORMANTS: usize = 32;
/// Maximum authored FormantSynth keyframes per node.
pub const MAX_EARLY_FORMANT_SYNTH_KEYFRAMES: usize = 256;

/// Early CLI Note Release overrides keyed by their authored Sequence and Note.
pub type EarlyNoteReleaseOverrides = BTreeMap<(SequenceId, NoteEventId), u64>;
/// Early CLI Note Attack overrides keyed by their authored Sequence and Note.
pub type EarlyNoteAttackOverrides = BTreeMap<(SequenceId, NoteEventId), u64>;
/// A rational Gate-relative pitch multiplier authored on a Note.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EarlyPitchCurvePoint {
    pub at_gate_fraction: Rational,
    pub ratio: FiniteF64,
    pub interpolation: ControlInterpolation,
}
/// Early CLI Note pitch curves keyed by their authored Sequence and Note.
pub type EarlyNotePitchCurves = BTreeMap<(SequenceId, NoteEventId), Vec<EarlyPitchCurvePoint>>;
/// A rational Gate-relative Formant snapshot authored on a Note.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EarlyFormantCurvePoint {
    pub at_gate_fraction: Rational,
    pub formants: Vec<FormantSynthFormant>,
}
/// Early CLI Note Formant curves keyed by their authored Sequence and Note.
pub type EarlyNoteFormantCurves = BTreeMap<(SequenceId, NoteEventId), Vec<EarlyFormantCurvePoint>>;
/// A rational Gate-relative linear amplitude multiplier authored on a Note.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EarlyAmplitudeCurvePoint {
    pub at_gate_fraction: Rational,
    pub gain: FiniteF64,
    pub interpolation: ControlInterpolation,
}
/// Early CLI Note amplitude curves keyed by their authored Sequence and Note.
pub type EarlyNoteAmplitudeCurves =
    BTreeMap<(SequenceId, NoteEventId), Vec<EarlyAmplitudeCurvePoint>>;
/// Maximum number of authored pitch-curve points on one Note.
pub const MAX_EARLY_NOTE_PITCH_CURVE_POINTS: usize = 256;
/// Maximum number of authored Formant Curve points on one Note.
pub const MAX_EARLY_NOTE_FORMANT_CURVE_POINTS: usize = 256;
/// Maximum number of authored amplitude-curve points on one Note.
pub const MAX_EARLY_NOTE_AMPLITUDE_CURVE_POINTS: usize = 256;

/// The Project fields retained by the early Graph-rendering reader.
///
/// This projection preserves root metadata, settings, defaults, and Graph
/// Definitions. Nonempty maps for other root definition kinds are rejected;
/// they are never silently discarded. It is not the complete Project Root
/// Model and does not assert that the whole document is renderable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EarlyGraphProject {
    /// Optional Project metadata, retained without normalization.
    pub metadata: ProjectMetadata,
    /// Required authored settings.
    pub settings: ProjectSettings,
    /// Optional authored tuning and tempo references.
    pub defaults: ProjectDefaults,
    /// Graphs read from the Project's external Graph ID map.
    pub graphs: BTreeMap<GraphId, GraphDefinition>,
}

/// A readable error from the restricted early Graph Project reader.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EarlyProjectReadError {
    message: String,
    diagnostic: Diagnostic,
}

/// Bounded structural information used by the native Early CLI `project info`.
/// This is an inspection projection, not proof that a Project is renderable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EarlyProjectSummary {
    pub format_version: u32,
    pub metadata: ProjectMetadata,
    pub sample_rate: Option<u32>,
    pub graphs: Vec<EarlyGraphSummary>,
    pub sequence_count: u64,
    pub sequence_instance_count: u64,
    pub authored_note_count: u64,
    pub tempo_map_count: u64,
    pub tuning_count: u64,
    pub sequence_renderer_count: u64,
    pub voice_graph_count: u64,
    pub operations: Vec<String>,
    pub preset_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EarlyGraphSummary {
    pub id: String,
    pub outputs: Vec<String>,
}

/// Read-only selection for the bounded Early CLI structure inspection report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EarlyInspectionSelection {
    Project,
    Graph {
        graph_id: String,
        node_id: Option<String>,
    },
    Sequence {
        sequence_id: String,
    },
    References {
        kind: EarlyReferenceKind,
        id: String,
    },
}

/// Definition kinds whose direct incoming references can be inspected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EarlyReferenceKind {
    Graph,
    Node,
    Sequence,
    Asset,
    TempoMap,
    Tuning,
}

impl EarlyReferenceKind {
    pub const fn id(self) -> &'static str {
        match self {
            Self::Graph => "graph",
            Self::Node => "node",
            Self::Sequence => "sequence",
            Self::Asset => "asset",
            Self::TempoMap => "tempo_map",
            Self::Tuning => "tuning",
        }
    }
}

/// Result of a single bounded, read-only structure query, encoded as a stable
/// Inspection Report JSON document. It does not run Preflight or rendering.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EarlyProjectInspectionReport {
    pub json: String,
}

/// Source location for an authored Note definition in the bounded Early CLI
/// subset. This is a Definition pointer; repeat expansion is intentionally
/// performed by the CLI renderer layer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EarlyNoteSourcePointer {
    pub sequence_id: String,
    pub note_id: String,
    pub pointer: String,
}

/// Return exact input JSON pointers for authored Note definitions without
/// lowering, Preflight, or rendering.
pub fn early_note_source_pointers(
    input: &[u8],
    limits: JsonLimits,
) -> Result<Vec<EarlyNoteSourcePointer>, EarlyProjectReadError> {
    let document = parse_json(input, limits).map_err(parse_error)?;
    let root = document.root();
    let sequences = required(&document, root, "sequences", "$")?;
    let sequences = object(&document, sequences, "$.sequences")?;
    let mut result = Vec::new();
    for sequence in sequences {
        let notes = optional(&document, sequence.value, "notes");
        let Some(notes) = notes else { continue };
        let values = match &document.node(notes).expect("parsed node").value {
            JsonValue::Array(values) => values,
            _ => {
                return Err(EarlyProjectReadError::new(
                    "$.sequences",
                    "notes must be an array",
                ));
            }
        };
        for (index, note) in values.iter().enumerate() {
            let note_id = document
                .member(*note, "id")
                .and_then(|member| document.node(member.value))
                .and_then(|node| match &node.value {
                    JsonValue::String(value) => Some(value.to_string()),
                    _ => None,
                });
            let Some(note_id) = note_id else {
                return Err(EarlyProjectReadError::new(
                    "$.sequences.notes",
                    "Note definition has no string ID",
                ));
            };
            result.push(EarlyNoteSourcePointer {
                sequence_id: sequence.key.to_string(),
                note_id,
                pointer: format!("/sequences/{}/notes/{index}", pointer_escape(&sequence.key)),
            });
        }
    }
    Ok(result)
}

/// Inspect one Project definition without running Preflight, lowering, or DSP.
/// The returned document is a versioned JSON report containing authored
/// definitions and direct references only; it never expands Sequence
/// occurrences.
pub fn inspect_early_project_report(
    input: &[u8],
    limits: JsonLimits,
    selection: EarlyInspectionSelection,
) -> Result<EarlyProjectInspectionReport, EarlyProjectReadError> {
    let summary = inspect_early_project(input, limits)?;
    let document = parse_json(input, limits).map_err(parse_error)?;
    let root = document.root();
    let report = match selection {
        EarlyInspectionSelection::Project => inspection_project_json(&document, root, &summary)?,
        EarlyInspectionSelection::Graph { graph_id, node_id } => {
            inspection_graph_json(&document, root, &graph_id, node_id.as_deref())?
        }
        EarlyInspectionSelection::Sequence { sequence_id } => {
            inspection_sequence_json(&document, root, &sequence_id)?
        }
        EarlyInspectionSelection::References { kind, id } => {
            inspection_references_json(&document, root, kind, &id)?
        }
    };
    Ok(EarlyProjectInspectionReport { json: report })
}

fn inspection_project_json(
    document: &JsonDocument<'_>,
    root: JsonNodeId,
    summary: &EarlyProjectSummary,
) -> Result<String, EarlyProjectReadError> {
    let definitions = ["graphs", "sequences", "assets", "tempo_maps", "tunings"]
        .iter()
        .map(|kind| inspection_definition_list(document, root, kind))
        .collect::<Result<Vec<_>, _>>()?;
    let settings = optional(document, root, "settings");
    let metadata = optional(document, root, "metadata");
    let defaults = optional(document, root, "defaults");
    Ok(format!(
        "{{\"inspection_report_version\":1,\"status\":\"complete\",\"renderability\":\"not_assessed\",\"preflight_run\":false,\"selection\":\"project\",\"project\":{{\"format_version\":{},\"metadata\":{},\"settings\":{},\"defaults\":{},\"definition_counts\":{{\"graphs\":{},\"sequences\":{},\"authored_notes\":{},\"instances\":{},\"tempo_maps\":{},\"tunings\":{},\"sequence_renderers\":{},\"voice_graphs\":{}}},\"definitions\":{{{}}}}}}}",
        summary.format_version,
        raw_or_null(document, metadata),
        raw_or_null(document, settings),
        raw_or_null(document, defaults),
        summary.graphs.len(),
        summary.sequence_count,
        summary.authored_note_count,
        summary.sequence_instance_count,
        summary.tempo_map_count,
        summary.tuning_count,
        summary.sequence_renderer_count,
        summary.voice_graph_count,
        definitions.join(",")
    ))
}

fn inspection_definition_list(
    document: &JsonDocument<'_>,
    root: JsonNodeId,
    kind: &str,
) -> Result<String, EarlyProjectReadError> {
    let entries = optional(document, root, kind)
        .map(|id| object(document, id, kind))
        .transpose()?
        .unwrap_or_default();
    let path = format!("/{kind}");
    let values = entries
        .iter()
        .map(|member| {
            format!(
                "{{\"id\":{},\"pointer\":{}}}",
                quote_json(&member.key),
                quote_json(&format!("{}/{}", path, pointer_escape(&member.key)))
            )
        })
        .collect::<Vec<_>>();
    Ok(format!(
        "\"{}\":{{\"count\":{},\"definitions\":[{}]}}",
        kind,
        values.len(),
        values.join(",")
    ))
}

fn inspection_graph_json(
    document: &JsonDocument<'_>,
    root: JsonNodeId,
    graph_id: &str,
    node_id: Option<&str>,
) -> Result<String, EarlyProjectReadError> {
    let graphs = optional(document, root, "graphs")
        .ok_or_else(|| EarlyProjectReadError::new("/graphs", "Graph definitions are missing"))?;
    let graph = document.member(graphs, graph_id).ok_or_else(|| {
        EarlyProjectReadError::new("/graphs", format!("unknown Graph `{graph_id}`"))
    })?;
    let graph_path = format!("/graphs/{}", pointer_escape(graph_id));
    let nodes = optional(document, graph.value, "nodes")
        .map(|id| object(document, id, "Graph nodes"))
        .transpose()?
        .unwrap_or_default();
    let inputs = optional(document, graph.value, "inputs")
        .map(|id| raw(document, id))
        .unwrap_or_else(|| "{}".to_owned());
    let outputs = optional(document, graph.value, "outputs")
        .map(|id| raw(document, id))
        .unwrap_or_else(|| "{}".to_owned());
    let node_summaries = nodes
        .iter()
        .map(|node| {
            let kind = optional(document, node.value, "kind")
                .map(|id| raw(document, id))
                .unwrap_or_else(|| "null".to_owned());
            let operation = optional(document, node.value, "op")
                .map(|id| format!(",\"operation_id\":{}", raw(document, id)))
                .unwrap_or_default();
            format!(
                "{{\"id\":{},\"kind\":{}{},\"pointer\":{}}}",
                quote_json(&node.key),
                kind,
                operation,
                quote_json(&format!(
                    "{}/nodes/{}",
                    graph_path,
                    pointer_escape(&node.key)
                ))
            )
        })
        .collect::<Vec<_>>();
    let selected_node = if let Some(node_id) = node_id {
        let node = nodes
            .iter()
            .find(|node| node.key == node_id)
            .ok_or_else(|| {
                EarlyProjectReadError::new(
                    "/graphs",
                    format!("unknown Node `{node_id}` in Graph `{graph_id}`"),
                )
            })?;
        let node_pointer = format!("{}/nodes/{}", graph_path, pointer_escape(node_id));
        let kind = optional(document, node.value, "kind")
            .map(|id| raw(document, id))
            .unwrap_or_else(|| "null".to_owned());
        let fields = object(document, node.value, "Node")?;
        let explicit = fields
            .iter()
            .filter(|field| field.key != "kind" && field.key != "id")
            .map(|field| format!("{}:{}", quote_json(&field.key), raw(document, field.value)))
            .collect::<Vec<_>>()
            .join(",");
        format!(
            ",\"selected_node\":{{\"id\":{},\"kind\":{},\"pointer\":{},\"explicit_fields\":{{{}}},\"definition\":{}}}",
            quote_json(node_id),
            kind,
            quote_json(&node_pointer),
            explicit,
            raw(document, node.value)
        )
    } else {
        String::new()
    };
    Ok(format!(
        "{{\"inspection_report_version\":1,\"status\":\"complete\",\"renderability\":\"not_assessed\",\"preflight_run\":false,\"selection\":{},\"graph\":{{\"id\":{},\"pointer\":{},\"inputs\":{},\"outputs\":{},\"node_count\":{},\"nodes\":[{}]{} }}}}",
        quote_json(if node_id.is_some() { "node" } else { "graph" }),
        quote_json(graph_id),
        quote_json(&graph_path),
        inputs,
        outputs,
        node_summaries.len(),
        node_summaries.join(","),
        selected_node
    ))
}

fn inspection_sequence_json(
    document: &JsonDocument<'_>,
    root: JsonNodeId,
    sequence_id: &str,
) -> Result<String, EarlyProjectReadError> {
    let sequences = optional(document, root, "sequences").ok_or_else(|| {
        EarlyProjectReadError::new("/sequences", "Sequence definitions are missing")
    })?;
    let sequence = document.member(sequences, sequence_id).ok_or_else(|| {
        EarlyProjectReadError::new("/sequences", format!("unknown Sequence `{sequence_id}`"))
    })?;
    let path = format!("/sequences/{}", pointer_escape(sequence_id));
    let mut fields = Vec::new();
    for key in ["length", "defaults"] {
        if let Some(id) = optional(document, sequence.value, key) {
            fields.push(format!("{}:{}", quote_json(key), raw(document, id)));
        }
    }
    for key in ["notes", "instances", "samples"] {
        if let Some(id) = optional(document, sequence.value, key) {
            let entries = match &document.node(id).expect("parsed node id").value {
                JsonValue::Array(items) => items
                    .iter()
                    .enumerate()
                    .map(|(index, item)| {
                        format!(
                            "{{\"pointer\":{},\"definition\":{}}}",
                            quote_json(&format!("{}/{key}/{index}", path)),
                            raw(document, *item)
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(","),
                _ => {
                    return Err(EarlyProjectReadError::new(
                        &path,
                        format!("Sequence `{key}` must be an array"),
                    ));
                }
            };
            fields.push(format!("{}:[{}]", quote_json(key), entries));
        }
    }
    Ok(format!(
        "{{\"inspection_report_version\":1,\"status\":\"complete\",\"renderability\":\"not_assessed\",\"preflight_run\":false,\"selection\":\"sequence\",\"sequence\":{{\"id\":{},\"pointer\":{},\"definition\":{{{}}}}}}}",
        quote_json(sequence_id),
        quote_json(&path),
        fields.join(",")
    ))
}

fn inspection_references_json(
    document: &JsonDocument<'_>,
    root: JsonNodeId,
    kind: EarlyReferenceKind,
    id: &str,
) -> Result<String, EarlyProjectReadError> {
    let root_key = match kind {
        EarlyReferenceKind::Graph | EarlyReferenceKind::Node => "graphs",
        EarlyReferenceKind::Sequence => "sequences",
        EarlyReferenceKind::Asset => "assets",
        EarlyReferenceKind::TempoMap => "tempo_maps",
        EarlyReferenceKind::Tuning => "tunings",
    };
    let definitions = optional(document, root, root_key)
        .map(|value| object(document, value, root_key))
        .transpose()?
        .unwrap_or_default();
    let exists = if kind == EarlyReferenceKind::Node {
        let matches = definitions
            .iter()
            .filter(|graph| {
                optional(document, graph.value, "nodes")
                    .and_then(|nodes| document.member(nodes, id))
                    .is_some()
            })
            .count();
        if matches > 1 {
            return Err(EarlyProjectReadError::new(
                "/graphs",
                format!("Node ID `{id}` is ambiguous across {matches} Graphs"),
            ));
        }
        matches == 1
    } else {
        definitions.iter().any(|entry| entry.key == id)
    };
    let mut refs = Vec::new();
    collect_direct_references(document, root, kind, id, "/", &mut refs)?;
    let reference_count = refs.len();
    let refs = refs.join(",");
    Ok(format!(
        "{{\"reference_report_version\":1,\"status\":\"complete\",\"scope\":\"direct\",\"target\":{{\"kind\":{},\"id\":{},\"exists\":{}}},\"references\":[{}],\"reference_count\":{}}}",
        quote_json(kind.id()),
        quote_json(id),
        exists,
        refs,
        reference_count
    ))
}

fn collect_direct_references(
    document: &JsonDocument<'_>,
    current: JsonNodeId,
    kind: EarlyReferenceKind,
    target: &str,
    pointer: &str,
    result: &mut Vec<String>,
) -> Result<(), EarlyProjectReadError> {
    let value = &document
        .node(current)
        .ok_or_else(|| EarlyProjectReadError::new(pointer, "invalid JSON node"))?
        .value;
    match value {
        JsonValue::Object(members) => {
            for member in members {
                let child_pointer = format!(
                    "{}/{}",
                    pointer.trim_end_matches('/'),
                    pointer_escape(&member.key)
                );
                let direct_key = match kind {
                    EarlyReferenceKind::Graph => {
                        member.key == "graph" || member.key == "voice_graph"
                    }
                    EarlyReferenceKind::Sequence => member.key == "sequence",
                    EarlyReferenceKind::Asset => member.key == "asset",
                    EarlyReferenceKind::TempoMap => member.key == "tempo_map",
                    EarlyReferenceKind::Tuning => member.key == "tuning",
                    EarlyReferenceKind::Node => member.key == "node",
                };
                let reference_value =
                    document
                        .node(member.value)
                        .and_then(|node| match &node.value {
                            JsonValue::String(value) => Some((value.as_ref(), false)),
                            JsonValue::Object(_)
                                if matches!(
                                    kind,
                                    EarlyReferenceKind::Sequence
                                        | EarlyReferenceKind::TempoMap
                                        | EarlyReferenceKind::Tuning
                                ) =>
                            {
                                let binding_kind = document
                                    .member(member.value, "kind")
                                    .and_then(|item| document.node(item.value));
                                let is_literal = matches!(
                                    binding_kind.map(|node| &node.value),
                                    Some(JsonValue::String(value)) if value.as_ref() == "literal"
                                );
                                if is_literal {
                                    document
                                        .member(member.value, "value")
                                        .and_then(|item| document.node(item.value))
                                        .and_then(|node| match &node.value {
                                            JsonValue::String(value) => {
                                                Some((value.as_ref(), true))
                                            }
                                            _ => None,
                                        })
                                } else {
                                    None
                                }
                            }
                            _ => None,
                        });
                let supported_pointer = reference_value.map(|(_, literal)| {
                    if literal {
                        format!("{child_pointer}/value")
                    } else {
                        child_pointer.clone()
                    }
                });
                if direct_key
                    && supported_pointer
                        .as_deref()
                        .is_some_and(|pointer| reference_path_is_supported(kind, pointer))
                    && reference_value.is_some_and(|(value, _)| value == target)
                {
                    let (reference_id, literal_binding) = reference_value.expect("checked above");
                    let source_pointer = if literal_binding {
                        format!("{child_pointer}/value")
                    } else {
                        child_pointer.clone()
                    };
                    result.push(format!("{{\"kind\":{},\"source_pointer\":{},\"source_definition_pointer\":{},\"target_id\":{}}}", quote_json(member.key.as_ref()), quote_json(&source_pointer), quote_json(pointer.trim_end_matches('/')), quote_json(reference_id)));
                }
                collect_direct_references(
                    document,
                    member.value,
                    kind,
                    target,
                    &child_pointer,
                    result,
                )?;
            }
        }
        JsonValue::Array(items) => {
            for (index, item) in items.iter().enumerate() {
                collect_direct_references(
                    document,
                    *item,
                    kind,
                    target,
                    &format!("{}/{index}", pointer.trim_end_matches('/')),
                    result,
                )?;
            }
        }
        _ => {}
    }
    Ok(())
}

fn reference_path_is_supported(kind: EarlyReferenceKind, pointer: &str) -> bool {
    let parts = pointer.split('/').skip(1).collect::<Vec<_>>();
    match kind {
        EarlyReferenceKind::Graph => {
            parts.len() == 6
                && parts[0] == "graphs"
                && parts[2] == "nodes"
                && parts[4] == "voice"
                && parts[5] == "graph"
        }
        EarlyReferenceKind::Sequence => {
            (parts.len() == 5
                && parts[0] == "sequences"
                && parts[2] == "instances"
                && parts[4] == "sequence")
                || (parts.len() == 6
                    && parts[0] == "graphs"
                    && parts[2] == "nodes"
                    && parts[4] == "sequence"
                    && parts[5] == "value")
        }
        EarlyReferenceKind::Asset => {
            parts.len() == 5
                && parts[0] == "sequences"
                && parts[2] == "samples"
                && parts[4] == "asset"
        }
        EarlyReferenceKind::TempoMap | EarlyReferenceKind::Tuning => {
            parts.len() == 6
                && parts[0] == "graphs"
                && parts[2] == "nodes"
                && parts[4]
                    == if kind == EarlyReferenceKind::TempoMap {
                        "tempo_map"
                    } else {
                        "tuning"
                    }
                && parts[5] == "value"
        }
        EarlyReferenceKind::Node => {
            (parts.len() == 6
                && parts[0] == "graphs"
                && parts[2] == "outputs"
                && parts[4] == "source"
                && parts[5] == "node")
                || (parts.len() >= 6
                    && parts[0] == "graphs"
                    && parts[2] == "nodes"
                    && parts[4] == "inputs"
                    && parts.last() == Some(&"node"))
        }
    }
}

fn raw_or_null(document: &JsonDocument<'_>, id: Option<JsonNodeId>) -> String {
    id.map(|id| raw(document, id))
        .unwrap_or_else(|| "null".to_owned())
}

fn raw(document: &JsonDocument<'_>, id: JsonNodeId) -> String {
    let node = document.node(id).expect("parser node id is valid");
    document.source()[node.span.start()..node.span.end()].to_owned()
}

fn pointer_escape(value: &str) -> String {
    value.replace('~', "~0").replace('/', "~1")
}

fn quote_json(value: &str) -> String {
    let mut result = String::from("\"");
    for ch in value.chars() {
        match ch {
            '"' => result.push_str("\\\""),
            '\\' => result.push_str("\\\\"),
            '\n' => result.push_str("\\n"),
            '\r' => result.push_str("\\r"),
            '\t' => result.push_str("\\t"),
            c if c < ' ' => result.push_str(&format!("\\u{:04x}", c as u32)),
            c => result.push(c),
        }
    }
    result.push('"');
    result
}

impl EarlyProjectReadError {
    fn new(path: &str, reason: impl fmt::Display) -> Self {
        let message = format!("{path}: {reason}");
        let diagnostic = Diagnostic::new(
            Code::EarlyCliValidationFailed,
            Stage::Structure,
            message.clone(),
        )
        .with_detail("reader_path", DetailValue::String(path.to_owned()));
        Self {
            message,
            diagnostic,
        }
    }

    fn with_diagnostic(mut self, diagnostic: Diagnostic) -> Self {
        self.diagnostic = diagnostic;
        self
    }

    /// Return the H.1 Diagnostic retained by this Early CLI reader failure.
    pub fn diagnostic(&self) -> &Diagnostic {
        &self.diagnostic
    }
}

impl fmt::Display for EarlyProjectReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for EarlyProjectReadError {}

/// Reads the supported Project Format v1 subset for one early-renderable Graph.
///
/// The standard bounded JSON parser is reused, including UTF-8, duplicate-key,
/// syntax and resource-limit checks. The accepted execution subset contains
/// one Graph containing `sine`, `gain`, and `mix_matrix` Primitive Nodes, no
/// Graph Parameters or Inputs, and Audio Outputs sourced from those Nodes.
/// Node inputs may be same-Graph Node Output bindings; `mix_matrix` accepts an
/// ordered `Multiple` Audio binding. Other root maps may be omitted or empty.
/// Metadata and defaults are retained. Unsupported nonempty maps, fields,
/// Nodes, Bindings, or Parameters return an error.
pub fn read_early_graph_project(
    input: &[u8],
    limits: JsonLimits,
) -> Result<EarlyGraphProject, EarlyProjectReadError> {
    let document = parse_json(input, limits).map_err(parse_error)?;
    read_project(&document)
}

/// Inspect bounded JSON structure without asserting that it is renderable.
pub fn inspect_early_project(
    input: &[u8],
    limits: JsonLimits,
) -> Result<EarlyProjectSummary, EarlyProjectReadError> {
    let document = parse_json(input, limits).map_err(parse_error)?;
    let root = document.root();
    let root_members = object(&document, root, "$")?;
    let version = u32_number(
        &document,
        required(&document, root, "format_version", "$")?,
        "$.format_version",
    )?;
    let metadata = optional(&document, root, "metadata")
        .map(|id| read_metadata(&document, id, "$.metadata"))
        .transpose()?
        .unwrap_or_default();
    let sample_rate = optional(&document, root, "settings")
        .map(|id| {
            optional(&document, id, "sample_rate")
                .map(|value| u32_number(&document, value, "$.settings.sample_rate"))
                .transpose()
        })
        .transpose()?
        .flatten();

    let graph_members = optional(&document, root, "graphs")
        .map(|id| object(&document, id, "$.graphs"))
        .transpose()?
        .unwrap_or_default();
    let mut graphs = Vec::with_capacity(graph_members.len());
    let mut sequence_renderer_count = 0_u64;
    let mut voice_graphs = std::collections::BTreeSet::new();
    let mut operations = std::collections::BTreeSet::new();
    let mut preset_ids = std::collections::BTreeSet::new();
    for graph in graph_members {
        let path = format!("$.graphs.{}", graph.key);
        let outputs = optional(&document, graph.value, "outputs")
            .map(|id| object(&document, id, &format!("{path}.outputs")))
            .transpose()?
            .unwrap_or_default()
            .iter()
            .map(|member| member.key.to_string())
            .collect();
        graphs.push(EarlyGraphSummary {
            id: graph.key.to_string(),
            outputs,
        });
        if let Some(nodes) = optional(&document, graph.value, "nodes") {
            for node in object(&document, nodes, &format!("{path}.nodes"))? {
                if optional(&document, node.value, "kind")
                    .map(|id| string(&document, id, "Node kind"))
                    .transpose()?
                    .as_deref()
                    == Some("sequence_renderer")
                {
                    sequence_renderer_count =
                        sequence_renderer_count.checked_add(1).ok_or_else(|| {
                            EarlyProjectReadError::new(&path, "Sequence Renderer count overflow")
                        })?;
                    if let Some(voice) = optional(&document, node.value, "voice") {
                        if let Some(id) = optional(&document, voice, "graph") {
                            voice_graphs.insert(string(&document, id, "Voice Graph ID")?);
                        }
                    }
                }
                collect_inspected_operations(
                    &document,
                    node.value,
                    &mut operations,
                    &mut preset_ids,
                );
            }
        }
    }

    let sequences = optional(&document, root, "sequences")
        .map(|id| object(&document, id, "$.sequences"))
        .transpose()?
        .unwrap_or_default();
    let mut sequence_instance_count = 0_u64;
    let mut authored_note_count = 0_u64;
    for sequence in sequences {
        if let Some(notes) = optional(&document, sequence.value, "notes") {
            authored_note_count = authored_note_count
                .checked_add(
                    u64::try_from(array_len(&document, notes, "Sequence notes")?).map_err(
                        |_| EarlyProjectReadError::new("$.sequences", "Note count exceeds u64"),
                    )?,
                )
                .ok_or_else(|| {
                    EarlyProjectReadError::new("$.sequences", "authored Note count overflow")
                })?;
        }
        if let Some(instances) = optional(&document, sequence.value, "instances") {
            sequence_instance_count = sequence_instance_count
                .checked_add(
                    u64::try_from(array_len(&document, instances, "Sequence instances")?).map_err(
                        |_| EarlyProjectReadError::new("$.sequences", "Instance count exceeds u64"),
                    )?,
                )
                .ok_or_else(|| {
                    EarlyProjectReadError::new("$.sequences", "Sequence Instance count overflow")
                })?;
        }
    }
    let map_len = |key: &str| -> Result<u64, EarlyProjectReadError> {
        optional(&document, root, key)
            .map(|id| object(&document, id, &format!("$.{key}")))
            .transpose()
            .map(|members| members.map_or(0, |members| members.len() as u64))
    };
    let _ = root_members;
    Ok(EarlyProjectSummary {
        format_version: version,
        metadata,
        sample_rate,
        graphs,
        sequence_count: sequences.len() as u64,
        sequence_instance_count,
        authored_note_count,
        tempo_map_count: map_len("tempo_maps")?,
        tuning_count: map_len("tunings")?,
        sequence_renderer_count,
        voice_graph_count: voice_graphs.len() as u64,
        operations: operations.into_iter().collect(),
        preset_ids: preset_ids.into_iter().collect(),
    })
}

fn array_len(
    document: &JsonDocument<'_>,
    id: JsonNodeId,
    path: &str,
) -> Result<usize, EarlyProjectReadError> {
    match &document
        .node(id)
        .ok_or_else(|| EarlyProjectReadError::new(path, "invalid JSON node"))?
        .value
    {
        JsonValue::Array(values) => Ok(values.len()),
        _ => Err(EarlyProjectReadError::new(path, "expected array")),
    }
}

fn collect_inspected_operations(
    document: &JsonDocument<'_>,
    id: JsonNodeId,
    operations: &mut std::collections::BTreeSet<String>,
    preset_ids: &mut std::collections::BTreeSet<String>,
) {
    let Some(node) = document.node(id) else {
        return;
    };
    let JsonValue::Object(members) = &node.value else {
        return;
    };
    for member in members {
        if member.key == "op" {
            if let Some(value) = document.node(member.value) {
                if let JsonValue::String(value) = &value.value {
                    operations.insert(value.to_string());
                }
            }
        }
        if member.key == "preset_id" {
            if let Some(value_id) = document
                .member(member.value, "value")
                .map(|value| value.value)
            {
                if let Some(value) = document.node(value_id) {
                    if let JsonValue::String(value) = &value.value {
                        preset_ids.insert(value.to_string());
                    }
                }
            }
        }
        collect_inspected_operations(document, member.value, operations, preset_ids);
    }
}

fn parse_error(error: JsonParseError) -> EarlyProjectReadError {
    EarlyProjectReadError::new("JSON", format!("parse failed ({:?})", error.kind))
        .with_diagnostic(error.diagnostic())
}

/// A deliberately narrow Project v1 projection for the first Sequence CLI.
///
/// It retains the authored musical definitions and the identifiers needed by
/// the CLI. It is not a complete Project Reader or a general Sequence
/// Renderer implementation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EarlySequenceProject {
    /// Optional Project metadata.
    pub metadata: ProjectMetadata,
    /// Required authored audio settings.
    pub settings: ProjectSettings,
    /// Selected Sequence and its map key.
    pub sequence_id: SequenceId,
    pub sequence: SequenceDefinition,
    /// Explicit twelve-division tuning selected by the Renderer.
    pub tuning_id: TuningId,
    pub tuning: TuningDefinition,
    /// Explicit fixed Tempo Map selected by the Renderer.
    pub tempo_map_id: TempoMapId,
    pub tempo_map: TempoMapDefinition,
    /// Graph containing the Sequence Renderer and its selected Output.
    pub graph_id: GraphId,
    pub output_id: OutputPortId,
    /// Referenced Voice Graph and selected public Output.
    pub voice_graph_id: GraphId,
    pub voice_output_id: OutputPortId,
    /// Voice Graph definition, limited to the early Sine/Gain/Mix subset.
    pub voice_graph: GraphDefinition,
    /// Per-Voice Parameter arguments evaluated from the current Note.
    pub voice_arguments: BTreeMap<ParameterId, StaticBinding>,
    /// Renderer amplitude scale.
    pub amplitude_scale: FiniteF64,
    /// Optional explicit frame-domain Attack and Release for the early Sine
    /// Voice wrapper. These are supplied through ordinary Voice Parameters.
    pub envelope: Option<EarlySequenceEnvelope>,
}

/// Project subset for composing multiple Sequence Renderer nodes in one Graph.
/// It remains a deliberately restricted projection, not a complete Project model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EarlySequenceCompositionProject {
    /// Project settings.
    pub settings: ProjectSettings,
    /// Sequence definitions keyed by their persistent IDs.
    pub sequences: BTreeMap<SequenceId, SequenceDefinition>,
    /// Optional per-note Release overrides authored by the Early CLI reader.
    /// The core Project Note model remains shared with other formats.
    pub note_release_frames: EarlyNoteReleaseOverrides,
    /// Optional per-note Attack overrides authored by the Early CLI reader.
    pub note_attack_frames: EarlyNoteAttackOverrides,
    /// Optional Gate-relative pitch curves authored by the Early CLI reader.
    pub note_pitch_curves: EarlyNotePitchCurves,
    /// Optional Gate-relative Formant curves authored on Notes.
    pub note_formant_curves: EarlyNoteFormantCurves,
    /// Optional Gate-relative amplitude curves authored on Notes.
    pub note_amplitude_curves: EarlyNoteAmplitudeCurves,
    /// Sample placements retained separately from pitch-bearing Note Events.
    pub sample_placements: BTreeMap<SequenceId, Vec<EarlySequenceSamplePlacement>>,
    /// Declared external Assets. File access and hash verification remain in
    /// the native CLI resolver.
    pub assets: BTreeMap<AssetId, AssetDefinition>,
    /// One shared twelve-division tuning.
    pub tuning_id: TuningId,
    /// Tuning definition.
    pub tuning: TuningDefinition,
    /// One shared fixed tempo map.
    pub tempo_map_id: TempoMapId,
    /// Tempo map definition.
    pub tempo_map: TempoMapDefinition,
    /// Selected top-level Graph and Output.
    pub graph_id: GraphId,
    /// Selected Graph Output ID.
    pub output_id: OutputPortId,
    /// Selected Graph definition, including Sequence Renderer nodes.
    pub graph: GraphDefinition,
    /// Voice Graph definitions referenced by renderers.
    pub voice_graphs: BTreeMap<GraphId, GraphDefinition>,
    /// Renderer execution configuration keyed by Node ID.
    pub renderers: BTreeMap<NodeId, EarlySequenceCompositionRenderer>,
    /// One-shot Sample Sequence renderer configurations.
    pub sample_renderers: BTreeMap<NodeId, EarlySequenceSampleRenderer>,
}

/// A one-shot external WAV placement in a Sample Sequence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EarlySequenceSamplePlacement {
    /// Nonnegative rational beat position relative to its containing Sequence.
    pub start: Rational,
    /// Project Asset reference; resolution is deferred until a render uses it.
    pub asset: AssetId,
}

/// Narrow Sample Renderer configuration retained by the Early CLI projection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EarlySequenceSampleRenderer {
    /// Sequence containing Sample placements and nested Sequence Instances.
    pub sequence: SequenceId,
    /// Optional display name retained as authored.
    pub name: Option<String>,
    /// Optional description retained as authored.
    pub description: Option<String>,
}

/// Narrow rendering fields retained for each top-level Sequence Renderer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EarlySequenceCompositionRenderer {
    /// Selected Sequence.
    pub sequence: SequenceId,
    /// Selected Voice Graph and output.
    pub voice_graph: GraphId,
    /// Voice Output ID.
    pub voice_output: OutputPortId,
    /// Per-note Voice arguments.
    pub voice_arguments: BTreeMap<ParameterId, StaticBinding>,
    /// Renderer amplitude scale.
    pub amplitude_scale: FiniteF64,
    /// Explicit output channel count. Early CLI supports mono or stereo.
    pub output_channels: u32,
    /// Optional legacy Early CLI envelope.
    pub envelope: Option<EarlySequenceEnvelope>,
}

/// Frame-domain envelope settings exposed by the narrow early Sine Voice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EarlySequenceEnvelope {
    /// Positive linear Attack duration in sample frames.
    pub attack_frames: u64,
    /// Positive linear Release duration after the Note Gate in sample frames.
    pub release_frames: u64,
}

struct EarlySequenceRenderer {
    sequence: SequenceId,
    tuning: TuningId,
    tempo_map: TempoMapId,
    voice_graph: GraphId,
    voice_output: OutputPortId,
    voice_arguments: BTreeMap<ParameterId, StaticBinding>,
    amplitude_scale: FiniteF64,
    output_channels: u32,
    envelope: Option<EarlySequenceEnvelope>,
}

/// Reads the Project v1 subset needed for a fixed-tempo Sequence with a
/// limited Sine/Gain/Mix Voice Graph, optionally including the paired early
/// frame-domain envelope arguments.
///
/// The reader uses the normal bounded JSON parser. It requires one Sequence,
/// one 12-division Tuning, one fixed Tempo Map, a Graph with one
/// `sequence_renderer`, and a separate Voice Graph whose typed Parameters
/// are supplied from literals or the current Note. Unsupported
/// nonempty maps, instances, bindings, or Graph structure are rejected.
pub fn read_early_sequence_project(
    input: &[u8],
    limits: JsonLimits,
) -> Result<EarlySequenceProject, EarlyProjectReadError> {
    let document = parse_json(input, limits).map_err(parse_error)?;
    let root = document.root();
    fields(
        &document,
        root,
        "$",
        &[
            "format_version",
            "metadata",
            "settings",
            "defaults",
            "tunings",
            "tempo_maps",
            "sequences",
            "assets",
            "graphs",
            "targets",
        ],
    )?;
    let version = u32_number(
        &document,
        required(&document, root, "format_version", "$")?,
        "$.format_version",
    )?;
    if version != 1 {
        return Err(EarlyProjectReadError::new(
            "$.format_version",
            format!("unsupported Project Format version {version}; this reader supports version 1"),
        ));
    }
    let metadata = optional(&document, root, "metadata")
        .map(|id| read_metadata(&document, id, "$.metadata"))
        .transpose()?
        .unwrap_or_default();
    let settings_id = required(&document, root, "settings", "$")?;
    fields(&document, settings_id, "$.settings", &["sample_rate"])?;
    let settings = ProjectSettings {
        sample_rate: u32_number(
            &document,
            required(&document, settings_id, "sample_rate", "$.settings")?,
            "$.settings.sample_rate",
        )?,
    };
    if settings.sample_rate == 0 {
        return Err(EarlyProjectReadError::new(
            "$.settings.sample_rate",
            "sample_rate must be positive for rendering",
        ));
    }
    if let Some(defaults) = optional(&document, root, "defaults") {
        require_empty_object(&document, defaults, "$.defaults")?;
    }
    for key in ["assets", "targets"] {
        if let Some(map) = optional(&document, root, key) {
            require_empty_object(&document, map, &format!("$.{key}"))?;
        }
    }

    let sequences = single_map_member(&document, root, "sequences")?;
    let sequence_id = parse_id::<SequenceId>(&sequences.key, "$.sequences key")?;
    let mut sample_placements = Vec::new();
    let sequence = read_early_sequence(
        &document,
        sequences.value,
        "$.sequences.<id>",
        &mut sample_placements,
        None,
    )?;
    if !sample_placements.is_empty() {
        return Err(EarlyProjectReadError::new(
            "$.sequences.<id>.samples",
            "one-shot Samples require the Sequence Composition reader",
        ));
    }
    let tunings = single_map_member(&document, root, "tunings")?;
    let tuning_id = parse_id::<TuningId>(&tunings.key, "$.tunings key")?;
    let tuning = read_early_tuning(&document, tunings.value, "$.tunings.<id>")?;
    let tempo_maps = single_map_member(&document, root, "tempo_maps")?;
    let tempo_map_id = parse_id::<TempoMapId>(&tempo_maps.key, "$.tempo_maps key")?;
    let tempo_map = read_early_tempo_map(&document, tempo_maps.value, "$.tempo_maps.<id>")?;

    let graphs_id = required(&document, root, "graphs", "$")?;
    let graphs = object(&document, graphs_id, "$.graphs")?;
    if graphs.len() != 2 {
        return Err(EarlyProjectReadError::new(
            "$.graphs",
            "the early Sequence renderer requires one render Graph and one Voice Graph",
        ));
    }
    let mut render_graph = None;
    let mut voice_graph = None;
    for graph in graphs {
        let graph_id = parse_id::<GraphId>(&graph.key, "$.graphs key")?;
        let path = format!("$.graphs.{}", graph.key);
        fields(
            &document,
            graph.value,
            &path,
            &[
                "name",
                "description",
                "parameters",
                "inputs",
                "nodes",
                "outputs",
            ],
        )?;
        let nodes_id = required(&document, graph.value, "nodes", &path)?;
        let nodes = object(&document, nodes_id, &format!("{path}.nodes"))?;
        let is_renderer = nodes.len() == 1
            && optional(&document, nodes[0].value, "kind")
                .and_then(|id| string(&document, id, "kind").ok())
                .as_deref()
                == Some("sequence_renderer");
        if is_renderer {
            if render_graph
                .replace((
                    graph_id,
                    graph.value,
                    graph.key.to_string(),
                    nodes[0].value,
                    nodes[0].key.to_string(),
                ))
                .is_some()
            {
                return Err(EarlyProjectReadError::new(
                    &path,
                    "only one Sequence Renderer Graph is supported",
                ));
            }
        } else if voice_graph
            .replace((graph_id, graph.value, graph.key.to_string()))
            .is_some()
        {
            return Err(EarlyProjectReadError::new(
                &path,
                "only one Voice Graph is supported",
            ));
        }
    }
    let (graph_id, graph_value, graph_name, renderer_value, renderer_name) = render_graph
        .ok_or_else(|| {
            EarlyProjectReadError::new("$.graphs", "no Sequence Renderer Graph found")
        })?;
    let (voice_graph_id, voice_graph_value, voice_graph_name) = voice_graph
        .ok_or_else(|| EarlyProjectReadError::new("$.graphs", "no Voice Graph found"))?;
    for key in ["parameters", "inputs"] {
        if let Some(map) = optional(&document, graph_value, key) {
            require_empty_object(&document, map, &format!("$.graphs.{graph_name}.{key}"))?;
        }
    }

    let renderer = read_early_renderer(
        &document,
        renderer_value,
        &format!("$.graphs.{graph_name}.nodes.{renderer_name}"),
    )?;
    if renderer.sequence != sequence_id {
        return Err(EarlyProjectReadError::new(
            "$.graphs.<renderer>.sequence",
            "Sequence reference does not resolve to the Project's Sequence",
        ));
    }
    if renderer.tuning != tuning_id {
        return Err(EarlyProjectReadError::new(
            "$.graphs.<renderer>.tuning",
            "Tuning reference does not resolve to the Project's Tuning",
        ));
    }
    if renderer.tempo_map != tempo_map_id {
        return Err(EarlyProjectReadError::new(
            "$.graphs.<renderer>.tempo_map",
            "Tempo Map reference does not resolve to the Project's Tempo Map",
        ));
    }
    if renderer.voice_graph != voice_graph_id {
        return Err(EarlyProjectReadError::new(
            "$.graphs.<renderer>.voice.graph",
            "Voice Graph reference does not resolve to the Project's Voice Graph",
        ));
    }
    let voice_graph = read_early_voice_graph(
        &document,
        voice_graph_value,
        &format!("$.graphs.{voice_graph_name}"),
        &renderer.voice_arguments,
    )?;

    let outputs_id = required(
        &document,
        graph_value,
        "outputs",
        &format!("$.graphs.{graph_name}"),
    )?;
    let outputs = object(
        &document,
        outputs_id,
        &format!("$.graphs.{graph_name}.outputs"),
    )?;
    if outputs.len() != 1 {
        return Err(EarlyProjectReadError::new(
            &format!("$.graphs.{graph_name}.outputs"),
            "the early Sequence renderer requires exactly one Graph Output",
        ));
    }
    let output_member = &outputs[0];
    let output_id = parse_id::<OutputPortId>(&output_member.key, "Graph Output ID")?;
    let output = read_audio_output(
        &document,
        output_member.value,
        &format!("$.graphs.{graph_name}.outputs.{}", output_member.key),
    )?;
    let Some(SignalBinding::NodeOutput(source)) = output.source else {
        return Err(EarlyProjectReadError::new(
            "$.graphs.<render>.outputs.<id>.source",
            "Graph Output must reference the Sequence Renderer Node",
        ));
    };
    if source.node.as_str() != renderer_name || source.port.as_str() != "audio" {
        return Err(EarlyProjectReadError::new(
            "$.graphs.<render>.outputs.<id>.source",
            "Graph Output must reference the Sequence Renderer audio Port",
        ));
    }

    Ok(EarlySequenceProject {
        metadata,
        settings,
        sequence_id,
        sequence,
        tuning_id,
        tuning,
        tempo_map_id,
        tempo_map,
        graph_id,
        output_id,
        voice_graph_id,
        voice_output_id: renderer.voice_output,
        voice_graph,
        voice_arguments: renderer.voice_arguments,
        amplitude_scale: renderer.amplitude_scale,
        envelope: renderer.envelope,
    })
}

/// Reads the bounded v1 subset used to compose multiple Sequence Renderers in
/// one ordinary Graph. Musical context is intentionally shared project-wide.
pub fn read_early_sequence_composition_project(
    input: &[u8],
    limits: JsonLimits,
    selected_graph: &str,
    selected_output: &str,
) -> Result<EarlySequenceCompositionProject, EarlyProjectReadError> {
    let document = parse_json(input, limits).map_err(parse_error)?;
    let root = document.root();
    fields(
        &document,
        root,
        "$",
        &[
            "format_version",
            "metadata",
            "settings",
            "defaults",
            "tunings",
            "tempo_maps",
            "sequences",
            "assets",
            "graphs",
            "targets",
        ],
    )?;
    let version = u32_number(
        &document,
        required(&document, root, "format_version", "$")?,
        "$.format_version",
    )?;
    if version != 1 {
        return Err(EarlyProjectReadError::new(
            "$.format_version",
            format!("unsupported Project Format version {version}; this reader supports version 1"),
        ));
    }
    let settings_id = required(&document, root, "settings", "$")?;
    fields(&document, settings_id, "$.settings", &["sample_rate"])?;
    let settings = ProjectSettings {
        sample_rate: u32_number(
            &document,
            required(&document, settings_id, "sample_rate", "$.settings")?,
            "$.settings.sample_rate",
        )?,
    };
    if settings.sample_rate == 0 {
        return Err(EarlyProjectReadError::new(
            "$.settings.sample_rate",
            "sample_rate must be positive for rendering",
        ));
    }
    for key in ["defaults", "targets"] {
        if let Some(value) = optional(&document, root, key) {
            require_empty_object(&document, value, &format!("$.{key}"))?;
        }
    }
    let assets = read_early_assets(&document, root)?;

    let sequences_value = required(&document, root, "sequences", "$")?;
    let sequence_members = object(&document, sequences_value, "$.sequences")?;
    if sequence_members.len() > MAX_EARLY_SEQUENCE_DEFINITIONS {
        return Err(EarlyProjectReadError::new(
            "$.sequences",
            format!(
                "Project exceeds the {MAX_EARLY_SEQUENCE_DEFINITIONS} Sequence Definition limit"
            ),
        ));
    }
    let mut sequences = BTreeMap::new();
    let mut sample_placements = BTreeMap::new();
    let mut note_release_frames = EarlyNoteReleaseOverrides::new();
    let mut note_attack_frames = EarlyNoteAttackOverrides::new();
    let mut note_pitch_curves = EarlyNotePitchCurves::new();
    let mut note_formant_curves = EarlyNoteFormantCurves::new();
    let mut note_amplitude_curves = EarlyNoteAmplitudeCurves::new();
    for member in sequence_members {
        let id = parse_id::<SequenceId>(&member.key, "$.sequences key")?;
        let mut placements = Vec::new();
        sequences.insert(
            id.clone(),
            read_early_sequence(
                &document,
                member.value,
                &format!("$.sequences.{}", member.key),
                &mut placements,
                Some((
                    &id,
                    &mut note_release_frames,
                    &mut note_attack_frames,
                    &mut note_pitch_curves,
                    &mut note_formant_curves,
                    &mut note_amplitude_curves,
                )),
            )?,
        );
        sample_placements.insert(id, placements);
    }
    if sequences.is_empty() {
        return Err(EarlyProjectReadError::new(
            "$.sequences",
            "at least one Sequence Definition is required",
        ));
    }
    let (tuning_member, tuning) = {
        let member = single_map_member(&document, root, "tunings")?;
        (
            parse_id::<TuningId>(&member.key, "$.tunings key")?,
            read_early_tuning(&document, member.value, "$.tunings.<id>")?,
        )
    };
    let (tempo_map_member, tempo_map) = {
        let member = single_map_member(&document, root, "tempo_maps")?;
        (
            parse_id::<TempoMapId>(&member.key, "$.tempo_maps key")?,
            read_early_tempo_map(&document, member.value, "$.tempo_maps.<id>")?,
        )
    };

    let graphs_value = required(&document, root, "graphs", "$")?;
    let graph_members = object(&document, graphs_value, "$.graphs")?;
    if graph_members.len() > MAX_EARLY_SEQUENCE_GRAPHS {
        return Err(EarlyProjectReadError::new(
            "$.graphs",
            format!("Project exceeds the {MAX_EARLY_SEQUENCE_GRAPHS} Graph Definition limit"),
        ));
    }
    let selected_graph_member = graph_members
        .iter()
        .find(|m| m.key == selected_graph)
        .ok_or_else(|| {
            EarlyProjectReadError::new(
                "$.graphs",
                format!("selected Graph `{selected_graph}` does not exist"),
            )
        })?;
    let graph_path = format!("$.graphs.{selected_graph}");
    fields(
        &document,
        selected_graph_member.value,
        &graph_path,
        &[
            "name",
            "description",
            "parameters",
            "inputs",
            "nodes",
            "outputs",
        ],
    )?;
    if let Some(parameters) = optional(&document, selected_graph_member.value, "parameters") {
        require_empty_object(&document, parameters, &format!("{graph_path}.parameters"))?;
    }
    if let Some(inputs) = optional(&document, selected_graph_member.value, "inputs") {
        require_empty_object(&document, inputs, &format!("{graph_path}.inputs"))?;
    }
    let node_members = object(
        &document,
        required(&document, selected_graph_member.value, "nodes", &graph_path)?,
        &format!("{graph_path}.nodes"),
    )?;
    if node_members.is_empty() || node_members.len() > MAX_EARLY_GRAPH_NODES {
        return Err(EarlyProjectReadError::new(
            &format!("{graph_path}.nodes"),
            format!("Graph requires 1 to {MAX_EARLY_GRAPH_NODES} Nodes"),
        ));
    }
    let mut nodes = BTreeMap::new();
    let mut renderers = BTreeMap::new();
    let mut sample_renderers = BTreeMap::new();
    let mut voice_graphs = BTreeMap::new();
    let mut total_voice_nodes = 0_usize;
    for member in node_members {
        let node_id = parse_id::<NodeId>(&member.key, &format!("{graph_path}.nodes key"))?;
        let path = format!("{graph_path}.nodes.{}", member.key);
        let node_kind = optional(&document, member.value, "kind")
            .map(|kind| string(&document, kind, "kind"))
            .transpose()?
            .unwrap_or_default();
        if node_kind == "sample_renderer" {
            let renderer = read_early_sample_renderer(&document, member.value, &path)?;
            if !sequences.contains_key(&renderer.sequence) {
                return Err(EarlyProjectReadError::new(
                    &format!("{path}.sequence"),
                    "Sample Renderer Sequence reference does not resolve",
                ));
            }
            let mut model_renderer = SampleRendererDefinition::new(renderer.sequence.clone());
            model_renderer.name = renderer.name.clone();
            model_renderer.description = renderer.description.clone();
            nodes.insert(node_id.clone(), model_renderer.into());
            sample_renderers.insert(node_id, renderer);
        } else if node_kind == "sequence_renderer" {
            let renderer = read_early_renderer(&document, member.value, &path)?;
            if !sequences.contains_key(&renderer.sequence) {
                return Err(EarlyProjectReadError::new(
                    &format!("{path}.sequence"),
                    "Sequence reference does not resolve",
                ));
            }
            if renderer.tuning != tuning_member {
                return Err(EarlyProjectReadError::new(
                    &format!("{path}.tuning"),
                    "renderer must use the Project's shared Tuning",
                ));
            }
            if renderer.tempo_map != tempo_map_member {
                return Err(EarlyProjectReadError::new(
                    &format!("{path}.tempo_map"),
                    "renderer must use the Project's shared Tempo Map",
                ));
            }
            let voice_member = graph_members
                .iter()
                .find(|g| g.key == renderer.voice_graph.as_str())
                .ok_or_else(|| {
                    EarlyProjectReadError::new(
                        &format!("{path}.voice.graph"),
                        "Voice Graph reference does not resolve",
                    )
                })?;
            if renderer.voice_graph.as_str() == selected_graph {
                return Err(EarlyProjectReadError::new(
                    &format!("{path}.voice.graph"),
                    "render Graph cannot also be a per-note Voice Graph",
                ));
            }
            let voice = read_early_voice_graph(
                &document,
                voice_member.value,
                &format!("$.graphs.{}", voice_member.key),
                &renderer.voice_arguments,
            )?;
            if !voice_graphs.contains_key(&renderer.voice_graph) {
                total_voice_nodes = total_voice_nodes
                    .checked_add(voice.nodes.len())
                    .ok_or_else(|| {
                        EarlyProjectReadError::new(
                            &path,
                            "aggregate Voice Graph Node count overflow",
                        )
                    })?;
                if total_voice_nodes > 1024 {
                    return Err(EarlyProjectReadError::new(
                        &path,
                        "Project exceeds the 1,024 aggregate Voice Graph Node limit",
                    ));
                }
            }
            if let Some(previous) = voice_graphs.insert(renderer.voice_graph.clone(), voice.clone())
            {
                if previous != voice {
                    return Err(EarlyProjectReadError::new(
                        &format!("{path}.voice.arguments"),
                        "shared Voice Graph arguments must resolve to the same definition",
                    ));
                }
            }
            let mut model_voice =
                VoiceDefinition::new(renderer.voice_graph.clone(), renderer.voice_output.clone());
            model_voice.arguments = renderer.voice_arguments.clone();
            let mut model_node =
                SequenceRendererDefinition::new(SequenceRendererMode::PerNote, model_voice);
            model_node.sequence = Some(StaticBinding::Literal(LiteralValue::Typed(
                TypedLiteral::SequenceRef(renderer.sequence.clone()),
            )));
            model_node.tuning = Some(StaticBinding::Literal(LiteralValue::Typed(
                TypedLiteral::TuningRef(renderer.tuning.clone()),
            )));
            model_node.tempo_map = Some(StaticBinding::Literal(LiteralValue::Typed(
                TypedLiteral::TempoMapRef(renderer.tempo_map.clone()),
            )));
            model_node.output_channels = Some(StaticBinding::Literal(LiteralValue::Typed(
                TypedLiteral::U32(renderer.output_channels),
            )));
            nodes.insert(node_id.clone(), model_node.into());
            renderers.insert(
                node_id,
                EarlySequenceCompositionRenderer {
                    sequence: renderer.sequence,
                    voice_graph: renderer.voice_graph,
                    voice_output: renderer.voice_output,
                    voice_arguments: renderer.voice_arguments,
                    amplitude_scale: renderer.amplitude_scale,
                    output_channels: renderer.output_channels,
                    envelope: renderer.envelope,
                },
            );
        } else {
            nodes.insert(
                node_id,
                read_early_node(&document, member.value, &path, false)?.into(),
            );
        }
    }
    for member in graph_members {
        if member.key == selected_graph
            || renderers
                .values()
                .any(|renderer| renderer.voice_graph.as_str() == member.key)
        {
            continue;
        }
        return Err(EarlyProjectReadError::new(
            &format!("$.graphs.{}", member.key),
            "unreferenced Graphs are outside the Early CLI subset",
        ));
    }
    validate_sequence_references(&sequences)?;

    let outputs_value = required(
        &document,
        selected_graph_member.value,
        "outputs",
        &graph_path,
    )?;
    let mut outputs = BTreeMap::new();
    for member in object(&document, outputs_value, &format!("{graph_path}.outputs"))? {
        let id = parse_id::<OutputPortId>(&member.key, &format!("{graph_path}.outputs key"))?;
        let output = read_audio_output(
            &document,
            member.value,
            &format!("{graph_path}.outputs.{}", member.key),
        )?;
        let Some(SignalBinding::NodeOutput(source)) = output.source.as_ref() else {
            return Err(EarlyProjectReadError::new(
                &format!("{graph_path}.outputs.{}.source", member.key),
                "only node_output Graph Outputs are supported",
            ));
        };
        if source.port.as_str() != "audio" || !nodes.contains_key(&source.node) {
            return Err(EarlyProjectReadError::new(
                &format!("{graph_path}.outputs.{}.source", member.key),
                "Graph Output references a missing Node or unsupported Port",
            ));
        }
        outputs.insert(id, output);
    }
    let output_id = parse_id::<OutputPortId>(selected_output, "selected Graph Output")?;
    if !outputs.contains_key(&output_id) {
        return Err(EarlyProjectReadError::new(
            &format!("{graph_path}.outputs"),
            format!("selected Output `{selected_output}` does not exist"),
        ));
    }
    let graph = GraphDefinition {
        name: optional(&document, selected_graph_member.value, "name")
            .map(|v| string(&document, v, &format!("{graph_path}.name")))
            .transpose()?,
        description: optional(&document, selected_graph_member.value, "description")
            .map(|v| string(&document, v, &format!("{graph_path}.description")))
            .transpose()?,
        parameters: BTreeMap::new(),
        inputs: BTreeMap::new(),
        nodes,
        outputs,
    };
    Ok(EarlySequenceCompositionProject {
        settings,
        sequences,
        note_release_frames,
        note_attack_frames,
        note_pitch_curves,
        note_formant_curves,
        note_amplitude_curves,
        sample_placements,
        assets,
        tuning_id: tuning_member,
        tuning,
        tempo_map_id: tempo_map_member,
        tempo_map,
        graph_id: parse_id(selected_graph, "selected Graph")?,
        output_id,
        graph,
        voice_graphs,
        renderers,
        sample_renderers,
    })
}

fn validate_sequence_references(
    sequences: &BTreeMap<SequenceId, SequenceDefinition>,
) -> Result<(), EarlyProjectReadError> {
    for sequence in sequences.values() {
        for instance in &sequence.instances {
            let Some(target) = sequences.get(&instance.sequence) else {
                return Err(EarlyProjectReadError::new(
                    "$.sequences.<id>.instances",
                    format!(
                        "Sequence Instance references missing Sequence `{}`",
                        instance.sequence
                    ),
                ));
            };
            if instance.repeat > 1 && target.length == Rational::zero() {
                return Err(EarlyProjectReadError::new(
                    "$.sequences.<id>.instances",
                    "a zero-length Sequence cannot be repeated",
                ));
            }
        }
    }
    fn visit(
        id: &SequenceId,
        sequences: &BTreeMap<SequenceId, SequenceDefinition>,
        path: &mut Vec<SequenceId>,
        complete: &mut std::collections::BTreeSet<SequenceId>,
    ) -> Result<(), EarlyProjectReadError> {
        if complete.contains(id) {
            return Ok(());
        }
        if path.len() >= 32 {
            return Err(EarlyProjectReadError::new(
                "$.sequences.<id>.instances",
                "Sequence Instance expansion exceeds depth limit 32",
            ));
        }
        if path.contains(id) {
            return Err(EarlyProjectReadError::new(
                "$.sequences.<id>.instances",
                format!("Sequence Instance cycle detected at `{id}`"),
            ));
        }
        path.push(id.clone());
        let definition = &sequences[id];
        for instance in &definition.instances {
            visit(&instance.sequence, sequences, path, complete)?;
        }
        path.pop();
        complete.insert(id.clone());
        Ok(())
    }
    let mut complete = std::collections::BTreeSet::new();
    for id in sequences.keys() {
        visit(id, sequences, &mut Vec::new(), &mut complete)?;
    }
    Ok(())
}

fn single_map_member<'a>(
    document: &'a JsonDocument<'_>,
    root: JsonNodeId,
    field: &str,
) -> Result<&'a JsonMember<'a>, EarlyProjectReadError> {
    let id = required(document, root, field, "$")?;
    let members = object(document, id, &format!("$.{field}"))?;
    if members.len() != 1 {
        return Err(EarlyProjectReadError::new(
            &format!("$.{field}"),
            "the early Sequence renderer requires exactly one definition",
        ));
    }
    Ok(&members[0])
}

fn read_early_assets(
    document: &JsonDocument<'_>,
    root: JsonNodeId,
) -> Result<BTreeMap<AssetId, AssetDefinition>, EarlyProjectReadError> {
    let Some(asset_map) = optional(document, root, "assets") else {
        return Ok(BTreeMap::new());
    };
    let members = object(document, asset_map, "$.assets")?;
    if members.len() > MAX_EARLY_SEQUENCE_DEFINITIONS {
        return Err(EarlyProjectReadError::new(
            "$.assets",
            "Project exceeds the 256 Asset Definition limit",
        ));
    }
    let mut assets = BTreeMap::new();
    for member in members {
        let path = format!("$.assets.{}", member.key);
        fields(
            document,
            member.value,
            &path,
            &["kind", "name", "description", "path", "format", "file_hash"],
        )?;
        let kind = string(
            document,
            required(document, member.value, "kind", &path)?,
            &format!("{path}.kind"),
        )?;
        if kind != "audio" {
            return Err(EarlyProjectReadError::new(
                &format!("{path}.kind"),
                "only audio Assets are supported by one-shot Sample rendering",
            ));
        }
        let asset_path = AssetPath::new(string(
            document,
            required(document, member.value, "path", &path)?,
            &format!("{path}.path"),
        )?)
        .map_err(|error| EarlyProjectReadError::new(&format!("{path}.path"), error))?;
        let format = string(
            document,
            required(document, member.value, "format", &path)?,
            &format!("{path}.format"),
        )?;
        if format != "wav" {
            return Err(EarlyProjectReadError::new(
                &format!("{path}.format"),
                "only the `wav` Asset format is supported",
            ));
        }
        let file_hash = optional(document, member.value, "file_hash")
            .map(|value| {
                let text = string(document, value, &format!("{path}.file_hash"))?;
                text.parse::<FileHash>().map_err(|error| {
                    EarlyProjectReadError::new(&format!("{path}.file_hash"), error)
                })
            })
            .transpose()?;
        let asset = AssetDefinition::Audio {
            name: optional(document, member.value, "name")
                .map(|value| string(document, value, &format!("{path}.name")))
                .transpose()?,
            description: optional(document, member.value, "description")
                .map(|value| string(document, value, &format!("{path}.description")))
                .transpose()?,
            path: asset_path,
            format: AudioAssetFormat::Wav,
            file_hash,
        };
        let id = parse_id::<AssetId>(&member.key, "$.assets key")?;
        assets.insert(id, asset);
    }
    Ok(assets)
}

fn read_early_sequence(
    document: &JsonDocument<'_>,
    id: JsonNodeId,
    path: &str,
    sample_placements: &mut Vec<EarlySequenceSamplePlacement>,
    mut note_frame_overrides: Option<(
        &SequenceId,
        &mut EarlyNoteReleaseOverrides,
        &mut EarlyNoteAttackOverrides,
        &mut EarlyNotePitchCurves,
        &mut EarlyNoteFormantCurves,
        &mut EarlyNoteAmplitudeCurves,
    )>,
) -> Result<SequenceDefinition, EarlyProjectReadError> {
    fields(
        document,
        id,
        path,
        &[
            "name",
            "description",
            "defaults",
            "length",
            "notes",
            "samples",
            "instances",
        ],
    )?;
    let length = rational_string(
        document,
        required(document, id, "length", path)?,
        &format!("{path}.length"),
    )?;
    if length.numerator() < 0 {
        return Err(EarlyProjectReadError::new(
            &format!("{path}.length"),
            "Sequence length must be nonnegative",
        ));
    }
    if let Some(defaults) = optional(document, id, "defaults") {
        require_empty_object(document, defaults, &format!("{path}.defaults"))?;
    }
    let instances = optional(document, id, "instances")
        .map(|value| array(document, value, &format!("{path}.instances")))
        .transpose()?
        .unwrap_or(&[]);
    let authored_notes = optional(document, id, "notes")
        .map(|notes| array(document, notes, &format!("{path}.notes")))
        .transpose()?
        .unwrap_or(&[]);
    let authored_samples = optional(document, id, "samples")
        .map(|samples| array(document, samples, &format!("{path}.samples")))
        .transpose()?
        .unwrap_or(&[]);
    if authored_notes.len().saturating_add(instances.len()) > MAX_EARLY_SEQUENCE_NOTES {
        return Err(EarlyProjectReadError::new(
            &format!("{path}.notes"),
            format!("Sequence exceeds the {MAX_EARLY_SEQUENCE_NOTES} Note limit"),
        ));
    }
    if authored_samples.len() > MAX_EARLY_SEQUENCE_SAMPLES {
        return Err(EarlyProjectReadError::new(
            &format!("{path}.samples"),
            format!("Sequence exceeds the {MAX_EARLY_SEQUENCE_SAMPLES} Sample placement limit"),
        ));
    }
    for (index, sample_id) in authored_samples.iter().enumerate() {
        let sample_path = format!("{path}.samples[{index}]");
        fields(document, *sample_id, &sample_path, &["asset", "start"])?;
        let asset = parse_id::<AssetId>(
            &string(
                document,
                required(document, *sample_id, "asset", &sample_path)?,
                &format!("{sample_path}.asset"),
            )?,
            &format!("{sample_path}.asset"),
        )?;
        let start = rational_string(
            document,
            required(document, *sample_id, "start", &sample_path)?,
            &format!("{sample_path}.start"),
        )?;
        if start.numerator() < 0 {
            return Err(EarlyProjectReadError::new(
                &format!("{sample_path}.start"),
                "negative Sample placements are outside the Early CLI output subset",
            ));
        }
        sample_placements.push(EarlySequenceSamplePlacement { start, asset });
    }
    let mut sequence = SequenceDefinition::new(length);
    sequence.name = optional(document, id, "name")
        .map(|v| string(document, v, &format!("{path}.name")))
        .transpose()?;
    sequence.description = optional(document, id, "description")
        .map(|v| string(document, v, &format!("{path}.description")))
        .transpose()?;
    let mut seen = std::collections::BTreeSet::new();
    for (index, note_id) in authored_notes.iter().enumerate() {
        let note_path = format!("{path}.notes[{index}]");
        fields(
            document,
            *note_id,
            &note_path,
            &[
                "id",
                "start",
                "duration",
                "gate",
                "pitch",
                "amplitude",
                "pan",
                "release_frames",
                "attack_frames",
                "pitch_curve",
                "formant_curve",
                "amplitude_curve",
            ],
        )?;
        let id_text = string(
            document,
            required(document, *note_id, "id", &note_path)?,
            &format!("{note_path}.id"),
        )?;
        let id_value = required(document, *note_id, "id", &note_path)?;
        let id =
            parse_id_at::<NoteEventId>(document, id_value, &id_text, &format!("{note_path}.id"))?;
        if !seen.insert(id.clone()) {
            return Err(duplicate_id_error(
                document,
                id_value,
                &format!("{note_path}.id"),
                &id_text,
                "note_event",
            ));
        }
        let start = rational_string(
            document,
            required(document, *note_id, "start", &note_path)?,
            &format!("{note_path}.start"),
        )?;
        if start.numerator() < 0 {
            return Err(EarlyProjectReadError::new(
                &format!("{note_path}.start"),
                "negative Note starts are outside the early audio-output subset",
            ));
        }
        let duration = rational_string(
            document,
            required(document, *note_id, "duration", &note_path)?,
            &format!("{note_path}.duration"),
        )?;
        let gate = rational_string(
            document,
            required(document, *note_id, "gate", &note_path)?,
            &format!("{note_path}.gate"),
        )?;
        if duration.numerator() <= 0 || gate.numerator() <= 0 || gate.cmp_checked(duration).is_gt()
        {
            return Err(EarlyProjectReadError::new(
                &note_path,
                "duration and gate must be positive and gate must not exceed duration",
            ));
        }
        let pitch = read_early_pitch(
            document,
            required(document, *note_id, "pitch", &note_path)?,
            &format!("{note_path}.pitch"),
        )?;
        let amplitude = f64_number(
            document,
            required(document, *note_id, "amplitude", &note_path)?,
            &format!("{note_path}.amplitude"),
        )?;
        let pan = optional(document, *note_id, "pan")
            .map(|value| f64_number(document, value, &format!("{note_path}.pan")))
            .transpose()?;
        if pan.is_some_and(|value| !(-1.0..=1.0).contains(&value.get())) {
            return Err(EarlyProjectReadError::new(
                &format!("{note_path}.pan"),
                "pan must be in [-1, 1]",
            ));
        }
        if let Some(value) = optional(document, *note_id, "release_frames") {
            let release_path = format!("{note_path}.release_frames");
            let release_text = string(document, value, &release_path)?;
            let release = parse_u64_decimal(&release_text)
                .map_err(|error| EarlyProjectReadError::new(&release_path, error))?;
            if release == 0 {
                return Err(EarlyProjectReadError::new(
                    &release_path,
                    "release_frames must be positive",
                ));
            }
            if let Some((sequence_id, overrides, _, _, _, _)) = note_frame_overrides.as_mut() {
                overrides.insert(((*sequence_id).clone(), id.clone()), release);
            } else {
                return Err(EarlyProjectReadError::new(
                    &release_path,
                    "per-note release_frames requires the Sequence Composition reader",
                ));
            }
        }
        if let Some(value) = optional(document, *note_id, "attack_frames") {
            let attack_path = format!("{note_path}.attack_frames");
            let attack_text = string(document, value, &attack_path)?;
            let attack = parse_u64_decimal(&attack_text)
                .map_err(|error| EarlyProjectReadError::new(&attack_path, error))?;
            if attack == 0 {
                return Err(EarlyProjectReadError::new(
                    &attack_path,
                    "attack_frames must be positive",
                ));
            }
            if let Some((sequence_id, _, overrides, _, _, _)) = note_frame_overrides.as_mut() {
                overrides.insert(((*sequence_id).clone(), id.clone()), attack);
            } else {
                return Err(EarlyProjectReadError::new(
                    &attack_path,
                    "per-note attack_frames requires the Sequence Composition reader",
                ));
            }
        }
        if let Some(value) = optional(document, *note_id, "pitch_curve") {
            let curve_path = format!("{note_path}.pitch_curve");
            let authored_points = array(document, value, &curve_path)?;
            if authored_points.is_empty()
                || authored_points.len() > MAX_EARLY_NOTE_PITCH_CURVE_POINTS
            {
                return Err(EarlyProjectReadError::new(
                    &curve_path,
                    format!(
                        "pitch_curve must contain between 1 and {MAX_EARLY_NOTE_PITCH_CURVE_POINTS} points"
                    ),
                ));
            }
            let mut points = Vec::with_capacity(authored_points.len());
            for (point_index, point_id) in authored_points.iter().enumerate() {
                let point_path = format!("{curve_path}[{point_index}]");
                fields(
                    document,
                    *point_id,
                    &point_path,
                    &["at_gate_fraction", "ratio", "interpolation"],
                )?;
                let fraction = rational_string(
                    document,
                    required(document, *point_id, "at_gate_fraction", &point_path)?,
                    &format!("{point_path}.at_gate_fraction"),
                )?;
                if fraction.numerator() < 0
                    || fraction.cmp_checked(Rational::one()).is_gt()
                    || (point_index == 0 && fraction != Rational::zero())
                    || points
                        .last()
                        .is_some_and(|previous: &EarlyPitchCurvePoint| {
                            previous.at_gate_fraction.cmp_checked(fraction).is_ge()
                        })
                {
                    return Err(EarlyProjectReadError::new(
                        &format!("{point_path}.at_gate_fraction"),
                        "pitch_curve fractions must start at 0/1 and be strictly increasing within [0/1, 1/1]",
                    ));
                }
                let ratio = f64_number(
                    document,
                    required(document, *point_id, "ratio", &point_path)?,
                    &format!("{point_path}.ratio"),
                )?;
                if ratio.get() <= 0.0 {
                    return Err(EarlyProjectReadError::new(
                        &format!("{point_path}.ratio"),
                        "pitch_curve ratio must be finite and positive",
                    ));
                }
                let interpolation = optional(document, *point_id, "interpolation")
                    .map(|value| {
                        let interpolation_path = format!("{point_path}.interpolation");
                        match string(document, value, &interpolation_path)?.as_str() {
                            "linear" => Ok(ControlInterpolation::Linear),
                            "step" => Ok(ControlInterpolation::Step),
                            _ => Err(EarlyProjectReadError::new(
                                &interpolation_path,
                                "pitch_curve interpolation must be `linear` or `step`",
                            )),
                        }
                    })
                    .transpose()?
                    .unwrap_or(ControlInterpolation::Linear);
                points.push(EarlyPitchCurvePoint {
                    at_gate_fraction: fraction,
                    ratio,
                    interpolation,
                });
            }
            if let Some((sequence_id, _, _, curves, _, _)) = note_frame_overrides.as_mut() {
                curves.insert(((*sequence_id).clone(), id.clone()), points);
            } else {
                return Err(EarlyProjectReadError::new(
                    &curve_path,
                    "pitch_curve requires the Sequence Composition reader",
                ));
            }
        }
        if let Some(value) = optional(document, *note_id, "formant_curve") {
            let curve_path = format!("{note_path}.formant_curve");
            let authored_points = array(document, value, &curve_path)?;
            if authored_points.is_empty()
                || authored_points.len() > MAX_EARLY_NOTE_FORMANT_CURVE_POINTS
            {
                return Err(EarlyProjectReadError::new(
                    &curve_path,
                    format!(
                        "formant_curve must contain between 1 and {MAX_EARLY_NOTE_FORMANT_CURVE_POINTS} points"
                    ),
                ));
            }
            let mut points = Vec::with_capacity(authored_points.len());
            let mut expected_formant_count = None;
            for (point_index, point_id) in authored_points.iter().enumerate() {
                let point_path = format!("{curve_path}[{point_index}]");
                fields(
                    document,
                    *point_id,
                    &point_path,
                    &["at_gate_fraction", "formants"],
                )?;
                let fraction = rational_string(
                    document,
                    required(document, *point_id, "at_gate_fraction", &point_path)?,
                    &format!("{point_path}.at_gate_fraction"),
                )?;
                if fraction.numerator() < 0
                    || fraction.cmp_checked(Rational::one()).is_gt()
                    || (point_index == 0 && fraction != Rational::zero())
                    || points
                        .last()
                        .is_some_and(|previous: &EarlyFormantCurvePoint| {
                            previous.at_gate_fraction.cmp_checked(fraction).is_ge()
                        })
                {
                    return Err(EarlyProjectReadError::new(
                        &format!("{point_path}.at_gate_fraction"),
                        "formant_curve fractions must start at 0/1 and be strictly increasing within [0/1, 1/1]",
                    ));
                }
                let formants = read_formant_synth_formants(
                    document,
                    required(document, *point_id, "formants", &point_path)?,
                    &format!("{point_path}.formants"),
                )?;
                if expected_formant_count.is_some_and(|count| count != formants.len()) {
                    return Err(EarlyProjectReadError::new(
                        &format!("{point_path}.formants"),
                        "all formant_curve points must contain the same number of Formants",
                    ));
                }
                expected_formant_count = Some(formants.len());
                points.push(EarlyFormantCurvePoint {
                    at_gate_fraction: fraction,
                    formants,
                });
            }
            if let Some((sequence_id, _, _, _, curves, _)) = note_frame_overrides.as_mut() {
                curves.insert(((*sequence_id).clone(), id.clone()), points);
            } else {
                return Err(EarlyProjectReadError::new(
                    &curve_path,
                    "formant_curve requires the Sequence Composition reader",
                ));
            }
        }
        if let Some(value) = optional(document, *note_id, "amplitude_curve") {
            let curve_path = format!("{note_path}.amplitude_curve");
            let authored_points = array(document, value, &curve_path)?;
            if authored_points.is_empty()
                || authored_points.len() > MAX_EARLY_NOTE_AMPLITUDE_CURVE_POINTS
            {
                return Err(EarlyProjectReadError::new(
                    &curve_path,
                    format!(
                        "amplitude_curve must contain between 1 and {MAX_EARLY_NOTE_AMPLITUDE_CURVE_POINTS} points"
                    ),
                ));
            }
            let mut points = Vec::with_capacity(authored_points.len());
            for (point_index, point_id) in authored_points.iter().enumerate() {
                let point_path = format!("{curve_path}[{point_index}]");
                fields(
                    document,
                    *point_id,
                    &point_path,
                    &["at_gate_fraction", "gain", "interpolation"],
                )?;
                let fraction = rational_string(
                    document,
                    required(document, *point_id, "at_gate_fraction", &point_path)?,
                    &format!("{point_path}.at_gate_fraction"),
                )?;
                if fraction.numerator() < 0
                    || fraction.cmp_checked(Rational::one()).is_gt()
                    || (point_index == 0 && fraction != Rational::zero())
                    || points
                        .last()
                        .is_some_and(|previous: &EarlyAmplitudeCurvePoint| {
                            previous.at_gate_fraction.cmp_checked(fraction).is_ge()
                        })
                {
                    return Err(EarlyProjectReadError::new(
                        &format!("{point_path}.at_gate_fraction"),
                        "amplitude_curve fractions must start at 0/1 and be strictly increasing within [0/1, 1/1]",
                    ));
                }
                let gain = f64_number(
                    document,
                    required(document, *point_id, "gain", &point_path)?,
                    &format!("{point_path}.gain"),
                )?;
                if gain.get() < 0.0 {
                    return Err(EarlyProjectReadError::new(
                        &format!("{point_path}.gain"),
                        "amplitude_curve gain must be nonnegative and finite",
                    ));
                }
                let interpolation = optional(document, *point_id, "interpolation")
                    .map(|value| {
                        string(document, value, &format!("{point_path}.interpolation")).and_then(
                            |value| match value.as_str() {
                                "linear" => Ok(ControlInterpolation::Linear),
                                "step" => Ok(ControlInterpolation::Step),
                                _ => Err(EarlyProjectReadError::new(
                                    &format!("{point_path}.interpolation"),
                                    "amplitude_curve interpolation must be `linear` or `step`",
                                )),
                            },
                        )
                    })
                    .transpose()?
                    .unwrap_or(ControlInterpolation::Linear);
                points.push(EarlyAmplitudeCurvePoint {
                    at_gate_fraction: fraction,
                    gain,
                    interpolation,
                });
            }
            if let Some((sequence_id, _, _, _, _, curves)) = note_frame_overrides.as_mut() {
                curves.insert(((*sequence_id).clone(), id.clone()), points);
            } else {
                return Err(EarlyProjectReadError::new(
                    &curve_path,
                    "amplitude_curve requires the Sequence Composition reader",
                ));
            }
        }
        sequence.notes.push(NoteEvent {
            id,
            start,
            duration,
            gate,
            pitch,
            amplitude,
            pan,
        });
    }
    let mut seen_instances = std::collections::BTreeSet::new();
    for (index, instance_id) in instances.iter().enumerate() {
        let instance_path = format!("{path}.instances[{index}]");
        fields(
            document,
            *instance_id,
            &instance_path,
            &[
                "id",
                "sequence",
                "name",
                "description",
                "start",
                "transpose",
                "time_scale",
                "amplitude_scale",
                "repeat",
                "swing",
                "amplitude_ramp",
            ],
        )?;
        let id_value = required(document, *instance_id, "id", &instance_path)?;
        let id_text = string(document, id_value, &format!("{instance_path}.id"))?;
        let id = parse_id_at::<SequenceInstanceId>(
            document,
            id_value,
            &id_text,
            &format!("{instance_path}.id"),
        )?;
        if !seen_instances.insert(id.clone()) {
            return Err(duplicate_id_error(
                document,
                id_value,
                &format!("{instance_path}.id"),
                &id_text,
                "sequence_instance",
            ));
        }
        let sequence_id = parse_id::<SequenceId>(
            &string(
                document,
                required(document, *instance_id, "sequence", &instance_path)?,
                &format!("{instance_path}.sequence"),
            )?,
            &format!("{instance_path}.sequence"),
        )?;
        let start = optional(document, *instance_id, "start")
            .map(|value| rational_string(document, value, &format!("{instance_path}.start")))
            .transpose()?
            .unwrap_or(SequenceInstance::DEFAULT_START);
        let transpose = optional(document, *instance_id, "transpose")
            .map(|value| {
                string(document, value, &format!("{instance_path}.transpose")).and_then(|value| {
                    parse_i64_decimal(&value).map_err(|e| {
                        EarlyProjectReadError::new(&format!("{instance_path}.transpose"), e)
                    })
                })
            })
            .transpose()?
            .unwrap_or(SequenceInstance::DEFAULT_TRANSPOSE);
        let time_scale = optional(document, *instance_id, "time_scale")
            .map(|value| rational_string(document, value, &format!("{instance_path}.time_scale")))
            .transpose()?
            .unwrap_or(SequenceInstance::DEFAULT_TIME_SCALE);
        let amplitude_scale = optional(document, *instance_id, "amplitude_scale")
            .map(|value| f64_number(document, value, &format!("{instance_path}.amplitude_scale")))
            .transpose()?
            .unwrap_or(SequenceInstance::DEFAULT_AMPLITUDE_SCALE);
        let repeat = optional(document, *instance_id, "repeat")
            .map(|value| u32_number(document, value, &format!("{instance_path}.repeat")))
            .transpose()?
            .unwrap_or(SequenceInstance::DEFAULT_REPEAT);
        let swing = optional(document, *instance_id, "swing")
            .map(|value| read_early_swing(document, value, &format!("{instance_path}.swing")))
            .transpose()?;
        let amplitude_ramp = optional(document, *instance_id, "amplitude_ramp")
            .map(|value| {
                read_early_amplitude_ramp(
                    document,
                    value,
                    &format!("{instance_path}.amplitude_ramp"),
                )
            })
            .transpose()?;
        if start.numerator() < 0 || time_scale.numerator() <= 0 || repeat == 0 {
            return Err(EarlyProjectReadError::new(
                &instance_path,
                "Instance start must be nonnegative, time_scale and repeat must be positive",
            ));
        }
        sequence.instances.push(SequenceInstance {
            id,
            sequence: sequence_id,
            name: optional(document, *instance_id, "name")
                .map(|value| string(document, value, &format!("{instance_path}.name")))
                .transpose()?,
            description: optional(document, *instance_id, "description")
                .map(|value| string(document, value, &format!("{instance_path}.description")))
                .transpose()?,
            start,
            transpose,
            time_scale,
            amplitude_scale,
            repeat,
            swing,
            amplitude_ramp,
        });
    }
    Ok(sequence)
}

fn read_early_swing(
    document: &JsonDocument<'_>,
    id: JsonNodeId,
    path: &str,
) -> Result<Swing, EarlyProjectReadError> {
    fields(document, id, path, &["subdivision", "ratio"])?;
    let subdivision = match string(
        document,
        required(document, id, "subdivision", path)?,
        &format!("{path}.subdivision"),
    )?
    .as_str()
    {
        "eighth" => SwingSubdivision::Eighth,
        "sixteenth" => SwingSubdivision::Sixteenth,
        other => {
            return Err(EarlyProjectReadError::new(
                &format!("{path}.subdivision"),
                format!("unsupported Swing subdivision `{other}`"),
            ));
        }
    };
    let ratio = rational_string(
        document,
        required(document, id, "ratio", path)?,
        &format!("{path}.ratio"),
    )?;
    if ratio.cmp_checked(Rational::new(1, 2).expect("nonzero denominator"))
        == std::cmp::Ordering::Less
        || ratio.cmp_checked(Rational::one()) != std::cmp::Ordering::Less
    {
        return Err(EarlyProjectReadError::new(
            &format!("{path}.ratio"),
            "Swing ratio must satisfy 1/2 <= ratio < 1",
        ));
    }
    Ok(Swing { subdivision, ratio })
}

fn read_early_amplitude_ramp(
    document: &JsonDocument<'_>,
    id: JsonNodeId,
    path: &str,
) -> Result<AmplitudeRamp, EarlyProjectReadError> {
    fields(document, id, path, &["start", "end"])?;
    Ok(AmplitudeRamp {
        start: f64_number(
            document,
            required(document, id, "start", path)?,
            &format!("{path}.start"),
        )?,
        end: f64_number(
            document,
            required(document, id, "end", path)?,
            &format!("{path}.end"),
        )?,
    })
}

fn read_early_pitch(
    document: &JsonDocument<'_>,
    id: JsonNodeId,
    path: &str,
) -> Result<Pitch, EarlyProjectReadError> {
    fields(document, id, path, &["kind", "value"])?;
    let kind = string(
        document,
        required(document, id, "kind", path)?,
        &format!("{path}.kind"),
    )?;
    let value = required(document, id, "value", path)?;
    match kind.as_str() {
        "degree" => {
            let text = string(document, value, &format!("{path}.value"))?;
            let degree = parse_i64_decimal(&text)
                .map_err(|e| EarlyProjectReadError::new(&format!("{path}.value"), e))?;
            Ok(Pitch::Degree(degree))
        }
        "hertz" => {
            let frequency = f64_number(document, value, &format!("{path}.value"))?;
            if frequency.get() <= 0.0 {
                return Err(EarlyProjectReadError::new(
                    &format!("{path}.value"),
                    "Hertz pitch must be positive",
                ));
            }
            Ok(Pitch::Hertz(frequency))
        }
        "gm_percussion" => {
            let number = u32_number(document, value, &format!("{path}.value"))?;
            let number = u8::try_from(number).map_err(|_| {
                EarlyProjectReadError::new(
                    &format!("{path}.value"),
                    "GM percussion note number must be between 35 and 81",
                )
            })?;
            if !(35..=81).contains(&number) {
                return Err(EarlyProjectReadError::new(
                    &format!("{path}.value"),
                    "GM percussion note number must be between 35 and 81",
                ));
            }
            Ok(Pitch::GmPercussion(number))
        }
        "note_name" => {
            let text = string(document, value, &format!("{path}.value"))?;
            let degree = parse_note_name(&text).ok_or_else(|| {
                EarlyProjectReadError::new(
                    &format!("{path}.value"),
                    "note name must be A-G, optional # or b, and octave -1..9 (resulting degree 0..127)",
                )
            })?;
            Ok(Pitch::Degree(degree))
        }
        other => Err(EarlyProjectReadError::new(
            &format!("{path}.kind"),
            format!("unsupported Pitch kind `{other}`"),
        )),
    }
}

/// Parse scientific pitch notation using the conventional MIDI semitone index
/// (C4 = 60). This only creates a Project degree; the selected 12-EDO Tuning
/// remains responsible for converting that degree to frequency.
fn parse_note_name(value: &str) -> Option<i64> {
    let bytes = value.as_bytes();
    if bytes.len() < 2 {
        return None;
    }
    let letter = bytes[0].to_ascii_uppercase();
    let natural = match letter {
        b'C' => 0_i64,
        b'D' => 2,
        b'E' => 4,
        b'F' => 5,
        b'G' => 7,
        b'A' => 9,
        b'B' => 11,
        _ => return None,
    };
    let (accidental, octave_start) = match bytes.get(1) {
        Some(b'#') => (1_i64, 2),
        Some(b'b') => (-1_i64, 2),
        _ => (0_i64, 1),
    };
    let octave_text = value.get(octave_start..)?;
    let octave = octave_text.parse::<i64>().ok()?;
    if !(-1..=9).contains(&octave) {
        return None;
    }
    let degree = octave
        .checked_add(1)?
        .checked_mul(12)?
        .checked_add(natural)?
        .checked_add(accidental)?;
    (0..=127).contains(&degree).then_some(degree)
}

fn read_early_tuning(
    document: &JsonDocument<'_>,
    id: JsonNodeId,
    path: &str,
) -> Result<TuningDefinition, EarlyProjectReadError> {
    fields(
        document,
        id,
        path,
        &[
            "kind",
            "name",
            "description",
            "reference_hz",
            "reference_degree",
            "period_ratio",
            "divisions",
        ],
    )?;
    let kind = string(
        document,
        required(document, id, "kind", path)?,
        &format!("{path}.kind"),
    )?;
    if kind != "equal_divisions" {
        return Err(EarlyProjectReadError::new(
            &format!("{path}.kind"),
            "only an equal_divisions Tuning is supported",
        ));
    }
    let reference_hz = f64_number(
        document,
        required(document, id, "reference_hz", path)?,
        &format!("{path}.reference_hz"),
    )?;
    if reference_hz.get() <= 0.0 {
        return Err(EarlyProjectReadError::new(
            &format!("{path}.reference_hz"),
            "reference_hz must be positive",
        ));
    }
    let degree_text = string(
        document,
        required(document, id, "reference_degree", path)?,
        &format!("{path}.reference_degree"),
    )?;
    let reference_degree = parse_i64_decimal(&degree_text)
        .map_err(|e| EarlyProjectReadError::new(&format!("{path}.reference_degree"), e))?;
    let period = read_early_ratio(
        document,
        required(document, id, "period_ratio", path)?,
        &format!("{path}.period_ratio"),
    )?;
    let divisions = u32_number(
        document,
        required(document, id, "divisions", path)?,
        &format!("{path}.divisions"),
    )?;
    if period
        != Ratio::Rational(Rational::new(2, 1).map_err(|e| EarlyProjectReadError::new(path, e))?)
        || divisions != 12
    {
        return Err(EarlyProjectReadError::new(
            path,
            "the early renderer supports 12 equal divisions of an octave",
        ));
    }
    Ok(TuningDefinition {
        name: optional(document, id, "name")
            .map(|v| string(document, v, &format!("{path}.name")))
            .transpose()?,
        description: optional(document, id, "description")
            .map(|v| string(document, v, &format!("{path}.description")))
            .transpose()?,
        reference_hz,
        reference_degree,
        period_ratio: period,
        scale: TuningScale::EqualDivisions { divisions },
    })
}

fn read_early_ratio(
    document: &JsonDocument<'_>,
    id: JsonNodeId,
    path: &str,
) -> Result<Ratio, EarlyProjectReadError> {
    fields(document, id, path, &["kind", "value"])?;
    let kind = string(
        document,
        required(document, id, "kind", path)?,
        &format!("{path}.kind"),
    )?;
    let value_id = required(document, id, "value", path)?;
    match kind.as_str() {
        "rational" => Ok(Ratio::Rational(rational_string(
            document,
            value_id,
            &format!("{path}.value"),
        )?)),
        "real" => Ok(Ratio::Real(f64_number(
            document,
            value_id,
            &format!("{path}.value"),
        )?)),
        other => Err(EarlyProjectReadError::new(
            &format!("{path}.kind"),
            format!("unsupported Ratio kind `{other}`"),
        )),
    }
}

fn read_early_tempo_map(
    document: &JsonDocument<'_>,
    id: JsonNodeId,
    path: &str,
) -> Result<TempoMapDefinition, EarlyProjectReadError> {
    fields(
        document,
        id,
        path,
        &["name", "description", "base_bpm", "changes"],
    )?;
    let base_bpm = rational_string(
        document,
        required(document, id, "base_bpm", path)?,
        &format!("{path}.base_bpm"),
    )?;
    if base_bpm.numerator() <= 0 {
        return Err(EarlyProjectReadError::new(
            &format!("{path}.base_bpm"),
            "base_bpm must be positive",
        ));
    }
    let changes = optional(document, id, "changes")
        .map(|v| array(document, v, &format!("{path}.changes")))
        .transpose()?
        .unwrap_or(&[]);
    let mut parsed_changes = Vec::with_capacity(changes.len());
    for (index, change) in changes.iter().enumerate() {
        let change_path = format!("{path}.changes[{index}]");
        fields(document, *change, &change_path, &["at", "bpm"])?;
        let at = rational_string(
            document,
            required(document, *change, "at", &change_path)?,
            &format!("{change_path}.at"),
        )?;
        let bpm = rational_string(
            document,
            required(document, *change, "bpm", &change_path)?,
            &format!("{change_path}.bpm"),
        )?;
        if bpm.numerator() <= 0 {
            return Err(EarlyProjectReadError::new(
                &format!("{change_path}.bpm"),
                "bpm must be positive",
            ));
        }
        if parsed_changes
            .last()
            .is_some_and(|previous: &TempoChange| previous.at.cmp_checked(at).is_ge())
        {
            return Err(EarlyProjectReadError::new(
                &format!("{change_path}.at"),
                "Tempo Map change positions must be strictly increasing",
            ));
        }
        parsed_changes.push(TempoChange { at, bpm });
    }
    Ok(TempoMapDefinition {
        name: optional(document, id, "name")
            .map(|v| string(document, v, &format!("{path}.name")))
            .transpose()?,
        description: optional(document, id, "description")
            .map(|v| string(document, v, &format!("{path}.description")))
            .transpose()?,
        base_bpm,
        changes: parsed_changes,
    })
}

fn rational_string(
    document: &JsonDocument<'_>,
    id: JsonNodeId,
    path: &str,
) -> Result<Rational, EarlyProjectReadError> {
    let text = string(document, id, path)?;
    parse_rational(&text).map_err(|e| EarlyProjectReadError::new(path, e))
}

fn read_early_sample_renderer(
    document: &JsonDocument<'_>,
    id: JsonNodeId,
    path: &str,
) -> Result<EarlySequenceSampleRenderer, EarlyProjectReadError> {
    fields(
        document,
        id,
        path,
        &["kind", "name", "description", "sequence"],
    )?;
    if string(
        document,
        required(document, id, "kind", path)?,
        &format!("{path}.kind"),
    )? != "sample_renderer"
    {
        return Err(EarlyProjectReadError::new(
            &format!("{path}.kind"),
            "expected sample_renderer",
        ));
    }
    let sequence = parse_id::<SequenceId>(
        &string(
            document,
            required(document, id, "sequence", path)?,
            &format!("{path}.sequence"),
        )?,
        &format!("{path}.sequence"),
    )?;
    Ok(EarlySequenceSampleRenderer {
        sequence,
        name: optional(document, id, "name")
            .map(|value| string(document, value, &format!("{path}.name")))
            .transpose()?,
        description: optional(document, id, "description")
            .map(|value| string(document, value, &format!("{path}.description")))
            .transpose()?,
    })
}

fn read_early_renderer(
    document: &JsonDocument<'_>,
    id: JsonNodeId,
    path: &str,
) -> Result<EarlySequenceRenderer, EarlyProjectReadError> {
    fields(
        document,
        id,
        path,
        &[
            "kind",
            "mode",
            "name",
            "description",
            "sequence",
            "placement",
            "tuning",
            "tempo_map",
            "tempo_origin",
            "transpose",
            "time_scale",
            "amplitude_scale",
            "repeat",
            "output_channels",
            "voice",
        ],
    )?;
    if string(
        document,
        required(document, id, "kind", path)?,
        &format!("{path}.kind"),
    )? != "sequence_renderer"
        || string(
            document,
            required(document, id, "mode", path)?,
            &format!("{path}.mode"),
        )? != "per_note"
    {
        return Err(EarlyProjectReadError::new(
            path,
            "only a per_note Sequence Renderer is supported",
        ));
    }
    let sequence = parse_id::<SequenceId>(
        &literal_string(
            document,
            required(document, id, "sequence", path)?,
            &format!("{path}.sequence"),
        )?,
        &format!("{path}.sequence"),
    )?;
    let tuning = parse_id::<TuningId>(
        &literal_string(
            document,
            required(document, id, "tuning", path)?,
            &format!("{path}.tuning"),
        )?,
        &format!("{path}.tuning"),
    )?;
    let tempo_map = parse_id::<TempoMapId>(
        &literal_string(
            document,
            required(document, id, "tempo_map", path)?,
            &format!("{path}.tempo_map"),
        )?,
        &format!("{path}.tempo_map"),
    )?;
    if let Some(value) = optional(document, id, "placement") {
        let value = literal_value(document, value, &format!("{path}.placement"))?;
        fields(
            document,
            value,
            &format!("{path}.placement.value"),
            &["kind", "value"],
        )?;
        if string(document, required(document, value, "kind", path)?, path)? != "frame"
            || string(document, required(document, value, "value", path)?, path)? != "0"
        {
            return Err(EarlyProjectReadError::new(
                &format!("{path}.placement"),
                "only frame-zero Placement is supported",
            ));
        }
    }
    if let Some(value) = optional(document, id, "tempo_origin") {
        if rational_string(
            document,
            literal_value(document, value, &format!("{path}.tempo_origin"))?,
            &format!("{path}.tempo_origin.value"),
        )? != Rational::zero()
        {
            return Err(EarlyProjectReadError::new(
                &format!("{path}.tempo_origin"),
                "only zero Tempo Origin is supported",
            ));
        }
    }
    if let Some(value) = optional(document, id, "transpose") {
        let value = string(
            document,
            literal_value(document, value, &format!("{path}.transpose"))?,
            &format!("{path}.transpose.value"),
        )?;
        let transpose = parse_i64_decimal(&value).map_err(|error| {
            EarlyProjectReadError::new(&format!("{path}.transpose.value"), error)
        })?;
        if transpose != 0 {
            return Err(EarlyProjectReadError::new(
                &format!("{path}.transpose"),
                "only the default value 0 is supported",
            ));
        }
    }
    if let Some(value) = optional(document, id, "time_scale") {
        let value = rational_string(
            document,
            literal_value(document, value, &format!("{path}.time_scale"))?,
            &format!("{path}.time_scale.value"),
        )?;
        if value.numerator() != 1 || value.denominator() != 1 {
            return Err(EarlyProjectReadError::new(
                &format!("{path}.time_scale"),
                "only the default value 1/1 is supported",
            ));
        }
    }
    if let Some(value) = optional(document, id, "repeat") {
        let value = u32_number(
            document,
            literal_value(document, value, &format!("{path}.repeat"))?,
            &format!("{path}.repeat.value"),
        )?;
        if value != 1 {
            return Err(EarlyProjectReadError::new(
                &format!("{path}.repeat"),
                "only the default value 1 is supported",
            ));
        }
    }
    let amplitude_scale = optional(document, id, "amplitude_scale")
        .map(|value| {
            f64_number(
                document,
                literal_value(document, value, &format!("{path}.amplitude_scale"))?,
                &format!("{path}.amplitude_scale.value"),
            )
        })
        .transpose()?
        .unwrap_or(FiniteF64::ONE);
    let channels = u32_number(
        document,
        literal_value(
            document,
            required(document, id, "output_channels", path)?,
            &format!("{path}.output_channels"),
        )?,
        &format!("{path}.output_channels.value"),
    )?;
    if !matches!(channels, 1 | 2) {
        return Err(EarlyProjectReadError::new(
            &format!("{path}.output_channels"),
            "the early Sequence Renderer supports one or two output channels",
        ));
    }
    let voice = required(document, id, "voice", path)?;
    fields(
        document,
        voice,
        &format!("{path}.voice"),
        &["graph", "output", "arguments", "inputs"],
    )?;
    let voice_graph = parse_id::<GraphId>(
        &string(
            document,
            required(document, voice, "graph", path)?,
            &format!("{path}.voice.graph"),
        )?,
        &format!("{path}.voice.graph"),
    )?;
    let voice_output = parse_id::<OutputPortId>(
        &string(
            document,
            required(document, voice, "output", path)?,
            &format!("{path}.voice.output"),
        )?,
        &format!("{path}.voice.output"),
    )?;
    let arguments = object(
        document,
        required(document, voice, "arguments", path)?,
        &format!("{path}.voice.arguments"),
    )?;
    let mut voice_arguments = BTreeMap::new();
    for argument in arguments {
        let parameter =
            parse_id::<ParameterId>(&argument.key, &format!("{path}.voice.arguments key"))?;
        let value_path = format!("{path}.voice.arguments.{}", argument.key);
        let binding = read_voice_argument(document, argument.value, &value_path)?;
        voice_arguments.insert(parameter, binding);
    }
    let attack = arguments
        .iter()
        .find(|member| member.key == "envelope_attack_frames");
    let release = arguments
        .iter()
        .find(|member| member.key == "envelope_release_frames");
    let envelope = match (attack, release) {
        (Some(attack), Some(release)) => Some(EarlySequenceEnvelope {
            attack_frames: read_envelope_frame_argument(
                document,
                attack.value,
                &format!("{path}.voice.arguments.envelope_attack_frames"),
            )?,
            release_frames: read_envelope_frame_argument(
                document,
                release.value,
                &format!("{path}.voice.arguments.envelope_release_frames"),
            )?,
        }),
        (None, None) => None,
        _ => {
            return Err(EarlyProjectReadError::new(
                &format!("{path}.voice.arguments"),
                "envelope_attack_frames and envelope_release_frames must be specified together",
            ));
        }
    };
    require_empty_object(
        document,
        required(document, voice, "inputs", path)?,
        &format!("{path}.voice.inputs"),
    )?;
    Ok(EarlySequenceRenderer {
        sequence,
        tuning,
        tempo_map,
        voice_graph,
        voice_output,
        voice_arguments,
        amplitude_scale,
        output_channels: channels,
        envelope,
    })
}

fn read_envelope_frame_argument(
    document: &JsonDocument<'_>,
    id: JsonNodeId,
    path: &str,
) -> Result<u64, EarlyProjectReadError> {
    let value = literal_value(document, id, path)?;
    let text = string(document, value, &format!("{path}.value"))?;
    let frames = parse_u64_decimal(&text)
        .map_err(|error| EarlyProjectReadError::new(&format!("{path}.value"), error))?;
    if frames == 0 {
        return Err(EarlyProjectReadError::new(
            &format!("{path}.value"),
            "explicit envelope Attack and Release must be positive frame counts",
        ));
    }
    Ok(frames)
}

fn read_voice_argument(
    document: &JsonDocument<'_>,
    id: JsonNodeId,
    path: &str,
) -> Result<StaticBinding, EarlyProjectReadError> {
    let kind = string(
        document,
        required(document, id, "kind", path)?,
        &format!("{path}.kind"),
    )?;
    match kind.as_str() {
        "note_field" => {
            fields(document, id, path, &["kind", "field"])?;
            let field = string(
                document,
                required(document, id, "field", path)?,
                &format!("{path}.field"),
            )?;
            let field = NoteField::from_str(&field)
                .map_err(|error| EarlyProjectReadError::new(&format!("{path}.field"), error))?;
            Ok(StaticBinding::NoteField(field))
        }
        "literal" => {
            fields(document, id, path, &["kind", "value"])?;
            let value = required(document, id, "value", path)?;
            let literal = match document.node(value).map(|node| &node.value) {
                Some(JsonValue::String(text)) => {
                    let frames = parse_u64_decimal(text).map_err(|error| {
                        EarlyProjectReadError::new(&format!("{path}.value"), error)
                    })?;
                    TypedLiteral::FrameCount(frames)
                }
                _ => TypedLiteral::F64(f64_number(document, value, &format!("{path}.value"))?),
            };
            Ok(StaticBinding::Literal(LiteralValue::Typed(literal)))
        }
        _ => Err(EarlyProjectReadError::new(
            &format!("{path}.kind"),
            "Voice arguments support only literal and note_field bindings",
        )),
    }
}

fn literal_value(
    document: &JsonDocument<'_>,
    id: JsonNodeId,
    path: &str,
) -> Result<JsonNodeId, EarlyProjectReadError> {
    fields(document, id, path, &["kind", "value"])?;
    if string(
        document,
        required(document, id, "kind", path)?,
        &format!("{path}.kind"),
    )? != "literal"
    {
        return Err(EarlyProjectReadError::new(
            path,
            "only literal Renderer settings are supported",
        ));
    }
    required(document, id, "value", path)
}

fn literal_string(
    document: &JsonDocument<'_>,
    id: JsonNodeId,
    path: &str,
) -> Result<String, EarlyProjectReadError> {
    string(
        document,
        literal_value(document, id, path)?,
        &format!("{path}.value"),
    )
}

fn read_early_voice_graph(
    document: &JsonDocument<'_>,
    graph: JsonNodeId,
    path: &str,
    arguments: &BTreeMap<ParameterId, StaticBinding>,
) -> Result<GraphDefinition, EarlyProjectReadError> {
    fields(
        document,
        graph,
        path,
        &[
            "name",
            "description",
            "parameters",
            "inputs",
            "nodes",
            "outputs",
        ],
    )?;
    require_empty_object(
        document,
        required(document, graph, "inputs", path)?,
        &format!("{path}.inputs"),
    )?;
    let parameters = object(
        document,
        required(document, graph, "parameters", path)?,
        &format!("{path}.parameters"),
    )?;
    let mut parsed_parameters = BTreeMap::new();
    for member in parameters {
        let parameter_id = parse_id::<ParameterId>(&member.key, &format!("{path}.parameters key"))?;
        let parameter_path = format!("{path}.parameters.{}", member.key);
        let definition = read_early_voice_parameter(document, member.value, &parameter_path)?;
        parsed_parameters.insert(parameter_id, definition);
    }
    if parsed_parameters.len() != arguments.len()
        || parsed_parameters
            .keys()
            .any(|id| !arguments.contains_key(id))
    {
        return Err(EarlyProjectReadError::new(
            &format!("{path}.parameters"),
            "Voice Arguments must supply every declared Voice Parameter exactly once",
        ));
    }
    for (id, binding) in arguments {
        let definition = &parsed_parameters[id];
        let matches = match binding {
            StaticBinding::Literal(LiteralValue::Typed(value)) => {
                value.matches_type(&definition.parameter_type)
            }
            StaticBinding::NoteField(field) => field
                .parameter_type()
                .same_type_as(&definition.parameter_type),
            _ => false,
        };
        if !matches {
            return Err(EarlyProjectReadError::new(
                &format!("{path}.arguments.{id}"),
                "Voice Argument type does not match its declared Parameter",
            ));
        }
    }
    for (parameter, required_field) in [
        ("frequency_hz", NoteField::FrequencyHz),
        ("amplitude", NoteField::Amplitude),
        ("frames", NoteField::GateFrames),
    ] {
        if parsed_parameters.contains_key(parameter) {
            let parameter_id =
                parse_id::<ParameterId>(parameter, &format!("{path}.parameters key"))?;
            if arguments.get(&parameter_id) != Some(&StaticBinding::NoteField(required_field)) {
                return Err(EarlyProjectReadError::new(
                    &format!("{path}.arguments.{parameter}"),
                    format!(
                        "the established `{parameter}` Voice Parameter must use Note Field `{}`",
                        required_field.as_str()
                    ),
                ));
            }
        }
    }
    let nodes = object(
        document,
        required(document, graph, "nodes", path)?,
        &format!("{path}.nodes"),
    )?;
    if nodes.is_empty() || nodes.len() > MAX_EARLY_GRAPH_NODES {
        return Err(EarlyProjectReadError::new(
            &format!("{path}.nodes"),
            format!("Voice Graph requires between 1 and {MAX_EARLY_GRAPH_NODES} Nodes"),
        ));
    }
    let mut parsed_nodes = BTreeMap::new();
    for member in nodes {
        let node_id = parse_id::<NodeId>(&member.key, &format!("{path}.nodes key"))?;
        let node_path = format!("{path}.nodes.{}", member.key);
        let node = read_early_node(document, member.value, &node_path, true)?;
        validate_voice_node_parameters(&node, &parsed_parameters, &node_path)?;
        parsed_nodes.insert(node_id, node.into());
    }
    let outputs = object(
        document,
        required(document, graph, "outputs", path)?,
        &format!("{path}.outputs"),
    )?;
    if outputs.is_empty() {
        return Err(EarlyProjectReadError::new(
            &format!("{path}.outputs"),
            "Voice Graph requires at least one Audio Output",
        ));
    }
    let mut parsed_outputs = BTreeMap::new();
    for member in outputs {
        let output_id = parse_id::<OutputPortId>(&member.key, &format!("{path}.outputs key"))?;
        let output_path = format!("{path}.outputs.{}", member.key);
        let output = read_audio_output(document, member.value, &output_path)?;
        let Some(SignalBinding::NodeOutput(source)) = output.source.as_ref() else {
            return Err(EarlyProjectReadError::new(
                &format!("{output_path}.source"),
                "Voice Output must reference a Node Output",
            ));
        };
        if source.port.as_str() != "audio" || !parsed_nodes.contains_key(&source.node) {
            return Err(EarlyProjectReadError::new(
                &format!("{output_path}.source"),
                "Voice Output references a missing Node or unsupported Port",
            ));
        }
        parsed_outputs.insert(output_id, output);
    }
    let mut result = GraphDefinition::new();
    result.name = optional(document, graph, "name")
        .map(|id| string(document, id, &format!("{path}.name")))
        .transpose()?;
    result.description = optional(document, graph, "description")
        .map(|id| string(document, id, &format!("{path}.description")))
        .transpose()?;
    result.parameters = parsed_parameters;
    result.nodes = parsed_nodes;
    result.outputs = parsed_outputs;
    Ok(result)
}

fn read_early_voice_parameter(
    document: &JsonDocument<'_>,
    id: JsonNodeId,
    path: &str,
) -> Result<ParameterDefinition, EarlyProjectReadError> {
    fields(
        document,
        id,
        path,
        &[
            "type",
            "name",
            "description",
            "unit",
            "constraints",
            "default",
        ],
    )?;
    let type_id = required(document, id, "type", path)?;
    fields(document, type_id, &format!("{path}.type"), &["kind"])?;
    let kind = string(
        document,
        required(document, type_id, "kind", path)?,
        &format!("{path}.type.kind"),
    )?;
    let parameter_type = match kind.as_str() {
        "f64" => ParameterType::F64,
        "u32" => ParameterType::U32,
        "u64" => ParameterType::U64,
        "string" => ParameterType::String,
        "frame_count" => ParameterType::FrameCount,
        _ => {
            return Err(EarlyProjectReadError::new(
                &format!("{path}.type"),
                "early Voice Parameters support only f64, u32, u64, string, and frame_count",
            ));
        }
    };
    if optional(document, id, "constraints").is_some()
        || optional(document, id, "default").is_some()
    {
        return Err(EarlyProjectReadError::new(
            path,
            "Voice Parameter defaults and constraints are outside the early subset",
        ));
    }
    Ok(ParameterDefinition {
        parameter_type,
        name: optional(document, id, "name")
            .map(|v| string(document, v, &format!("{path}.name")))
            .transpose()?,
        description: optional(document, id, "description")
            .map(|v| string(document, v, &format!("{path}.description")))
            .transpose()?,
        unit: optional(document, id, "unit")
            .map(|v| string(document, v, &format!("{path}.unit")))
            .transpose()?,
        constraints: Default::default(),
        default: None,
    })
}

fn validate_voice_node_parameters(
    node: &PrimitiveNodeDefinition,
    parameters: &BTreeMap<ParameterId, ParameterDefinition>,
    path: &str,
) -> Result<(), EarlyProjectReadError> {
    for (name, binding) in &node.parameters {
        if node.operation.as_str() == "plugin_source"
            && !matches!(
                name.as_str(),
                "plugin_id"
                    | "plugin_version"
                    | "module_sha256"
                    | "sample_rate"
                    | "channel_count"
                    | "seed"
                    | "frequency_hz"
                    | "velocity"
                    | "frames"
            )
        {
            if matches!(
                binding,
                StaticBinding::Literal(LiteralValue::Typed(
                    TypedLiteral::F64(_)
                        | TypedLiteral::I64(_)
                        | TypedLiteral::Bool(_)
                        | TypedLiteral::String(_)
                ))
            ) {
                continue;
            }
            return Err(EarlyProjectReadError::new(
                &format!("{path}.parameters.{name}"),
                "Plugin Parameter values must be static f64, i64, bool, or string literals",
            ));
        }
        let expected = match (node.operation.as_str(), name.as_str()) {
            ("sine", "frequency_hz" | "amplitude" | "phase_cycles")
            | ("gain", "gain" | "gain_db") => Some(ParameterType::F64),
            ("sine", "frames") => Some(ParameterType::FrameCount),
            ("oscillator", "frequency_hz" | "amplitude") => Some(ParameterType::F64),
            ("oscillator", "phase_cycles" | "duty_cycle") => Some(ParameterType::F64),
            ("oscillator", "frames") => Some(ParameterType::FrameCount),
            ("oscillator", "waveform") => None,
            (
                "harmonic_stack",
                "frequency_hz" | "rolloff" | "decay_rate_per_second" | "amplitude" | "phase_cycles",
            ) => Some(ParameterType::F64),
            ("harmonic_stack", "partials") => Some(ParameterType::U32),
            ("harmonic_stack", "frames") => Some(ParameterType::FrameCount),
            (
                "formant_synth",
                "frequency_hz" | "amplitude" | "open_quotient" | "skew" | "vibrato_rate_hz"
                | "vibrato_depth",
            ) => Some(ParameterType::F64),
            ("formant_synth", "frames") => Some(ParameterType::FrameCount),
            ("formant_synth", "keyframes") => Some(ParameterType::Array(Box::new(
                ParameterType::Builtin(crate::model::BuiltinType::FormantSynthKeyframe),
            ))),
            ("source_preset", "preset_id") => Some(ParameterType::String),
            ("source_preset", "frequency_hz") => Some(ParameterType::F64),
            ("source_preset", "frames") => Some(ParameterType::FrameCount),
            ("gm_instrument", "program_number") => Some(ParameterType::U32),
            ("gm_instrument", "model_version") => Some(ParameterType::U32),
            ("gm_instrument", "frequency_hz" | "velocity") => Some(ParameterType::F64),
            ("gm_instrument", "frames") => Some(ParameterType::FrameCount),
            ("gm_percussion", "note_number") => Some(ParameterType::U32),
            ("gm_percussion", "velocity") => Some(ParameterType::F64),
            ("gm_percussion", "frames") => Some(ParameterType::FrameCount),
            ("plugin_source", "plugin_id" | "plugin_version" | "module_sha256") => {
                Some(ParameterType::String)
            }
            ("plugin_source", "sample_rate" | "channel_count") => Some(ParameterType::U32),
            ("plugin_source", "seed") => Some(ParameterType::U64),
            ("plugin_source", "frequency_hz" | "velocity") => Some(ParameterType::F64),
            ("plugin_source", "frames") => Some(ParameterType::FrameCount),
            (
                "stereo_fdn_reverb",
                "decay_seconds"
                | "damping"
                | "size"
                | "mix"
                | "width"
                | "predelay_seconds"
                | "early_reflections_mix",
            ) => Some(ParameterType::F64),
            (
                "modulated_delay",
                "base_delay_seconds" | "depth_seconds" | "rate_hz" | "phase_cycles" | "feedback"
                | "mix",
            ) => Some(ParameterType::F64),
            (
                "stereo_chorus",
                "base_delay_seconds"
                | "depth_seconds"
                | "rate_hz"
                | "phase_cycles"
                | "phase_offset_cycles"
                | "mix",
            ) => Some(ParameterType::F64),
            ("tremolo" | "auto_pan", "rate_hz" | "depth" | "phase_cycles") => {
                Some(ParameterType::F64)
            }
            ("wah", "min_frequency_hz" | "max_frequency_hz" | "q" | "mix")
            | (
                "auto_wah",
                "min_frequency_hz" | "max_frequency_hz" | "q" | "mix" | "attack_seconds"
                | "release_seconds" | "envelope_low_dbfs" | "envelope_high_dbfs",
            )
            | (
                "lfo_wah",
                "min_frequency_hz" | "max_frequency_hz" | "q" | "mix" | "rate_hz" | "phase_cycles",
            ) => Some(ParameterType::F64),
            ("waveshaper", "drive" | "mix") => Some(ParameterType::F64),
            ("waveshaper", "kind") => Some(ParameterType::String),
            ("distortion", "drive" | "tone" | "mix") => Some(ParameterType::F64),
            ("distortion", "oversample_factor") => Some(ParameterType::U32),
            ("distortion", "kind") => Some(ParameterType::String),
            ("guitar_amp", "drive" | "bass_db" | "mid_db" | "treble_db" | "master_db") => {
                Some(ParameterType::F64)
            }
            ("guitar_amp", "oversample_factor") => Some(ParameterType::U32),
            ("guitar_amp", "kind") => Some(ParameterType::String),
            (
                "guitar_cabinet",
                "low_cut_hz" | "resonance_hz" | "resonance_gain_db" | "mid_hz" | "mid_gain_db"
                | "high_cut_hz",
            ) => Some(ParameterType::F64),
            ("auto_wah", "sweep_direction") => Some(ParameterType::String),
            ("control_source", "definition") => Some(ParameterType::Builtin(
                crate::model::BuiltinType::ControlDefinition,
            )),
            ("effect_preset", "preset_id") => Some(ParameterType::String),
            ("mix_matrix", "matrix") => None,
            _ => {
                return Err(EarlyProjectReadError::new(
                    &format!("{path}.parameters.{name}"),
                    "unsupported Voice Operation Parameter",
                ));
            }
        };
        if let StaticBinding::Parameter(parameter) = binding {
            let declared = parameters.get(parameter).ok_or_else(|| {
                EarlyProjectReadError::new(
                    &format!("{path}.parameters.{name}"),
                    format!("unresolved Voice Graph Parameter `{parameter}`"),
                )
            })?;
            if expected
                .as_ref()
                .is_none_or(|expected| !expected.same_type_as(&declared.parameter_type))
            {
                return Err(EarlyProjectReadError::new(
                    &format!("{path}.parameters.{name}"),
                    "Graph Parameter type is not supported at this Operation Parameter",
                ));
            }
        } else if let StaticBinding::NoteField(field) = binding {
            if expected
                .as_ref()
                .is_none_or(|expected| !expected.same_type_as(&field.parameter_type()))
            {
                return Err(EarlyProjectReadError::new(
                    &format!("{path}.parameters.{name}"),
                    "Note Field type does not match this Operation Parameter",
                ));
            }
        }
    }
    Ok(())
}

/// Temporary E3a limit for authored Note Events.
pub const MAX_EARLY_SEQUENCE_NOTES: usize = 1024;

fn read_project(document: &JsonDocument<'_>) -> Result<EarlyGraphProject, EarlyProjectReadError> {
    let root = document.root();
    fields(
        document,
        root,
        "$",
        &[
            "format_version",
            "metadata",
            "settings",
            "defaults",
            "tunings",
            "tempo_maps",
            "sequences",
            "assets",
            "graphs",
            "targets",
        ],
    )?;
    let version = u32_number(
        document,
        required(document, root, "format_version", "$")?,
        "$.format_version",
    )?;
    if version != 1 {
        return Err(EarlyProjectReadError::new(
            "$.format_version",
            format!("unsupported Project Format version {version}; this reader supports version 1"),
        ));
    }

    let metadata = optional(document, root, "metadata")
        .map(|id| read_metadata(document, id, "$.metadata"))
        .transpose()?
        .unwrap_or_default();
    let settings_id = required(document, root, "settings", "$")?;
    fields(document, settings_id, "$.settings", &["sample_rate"])?;
    let settings = ProjectSettings {
        sample_rate: u32_number(
            document,
            required(document, settings_id, "sample_rate", "$.settings")?,
            "$.settings.sample_rate",
        )?,
    };
    let defaults = optional(document, root, "defaults")
        .map(|id| read_defaults(document, id))
        .transpose()?
        .unwrap_or_default();

    for key in ["tunings", "tempo_maps", "sequences", "assets", "targets"] {
        if let Some(id) = optional(document, root, key) {
            require_empty_object(document, id, &format!("$.{key}"))?;
        }
    }

    let graphs_id = optional(document, root, "graphs").ok_or_else(|| {
        EarlyProjectReadError::new("$.graphs", "an early-renderable Graph is required")
    })?;
    let graph_members = object(document, graphs_id, "$.graphs")?;
    if graph_members.len() != 1 {
        return Err(EarlyProjectReadError::new(
            "$.graphs",
            "the early renderer requires exactly one Graph",
        ));
    }
    let mut graphs = BTreeMap::new();
    for member in graph_members {
        let id = parse_id::<GraphId>(&member.key, "$.graphs key")?;
        graphs.insert(
            id,
            read_graph(document, member.value, &format!("$.graphs.{}", member.key))?,
        );
    }
    Ok(EarlyGraphProject {
        metadata,
        settings,
        defaults,
        graphs,
    })
}

fn read_metadata(
    document: &JsonDocument<'_>,
    id: JsonNodeId,
    path: &str,
) -> Result<ProjectMetadata, EarlyProjectReadError> {
    fields(document, id, path, &["name", "description"])?;
    Ok(ProjectMetadata {
        name: optional(document, id, "name")
            .map(|value| string(document, value, &format!("{path}.name")))
            .transpose()?,
        description: optional(document, id, "description")
            .map(|value| string(document, value, &format!("{path}.description")))
            .transpose()?,
    })
}

fn read_defaults(
    document: &JsonDocument<'_>,
    id: JsonNodeId,
) -> Result<ProjectDefaults, EarlyProjectReadError> {
    fields(document, id, "$.defaults", &["tuning", "tempo_map"])?;
    Ok(ProjectDefaults {
        tuning: optional(document, id, "tuning")
            .map(|value| {
                string(document, value, "$.defaults.tuning")
                    .and_then(|v| parse_id(&v, "$.defaults.tuning"))
            })
            .transpose()?,
        tempo_map: optional(document, id, "tempo_map")
            .map(|value| {
                string(document, value, "$.defaults.tempo_map")
                    .and_then(|v| parse_id(&v, "$.defaults.tempo_map"))
            })
            .transpose()?,
    })
}

fn read_graph(
    document: &JsonDocument<'_>,
    id: JsonNodeId,
    path: &str,
) -> Result<GraphDefinition, EarlyProjectReadError> {
    fields(
        document,
        id,
        path,
        &[
            "name",
            "description",
            "parameters",
            "inputs",
            "nodes",
            "outputs",
        ],
    )?;
    let name = optional(document, id, "name")
        .map(|v| string(document, v, &format!("{path}.name")))
        .transpose()?;
    let description = optional(document, id, "description")
        .map(|v| string(document, v, &format!("{path}.description")))
        .transpose()?;
    for key in ["parameters", "inputs"] {
        if let Some(map) = optional(document, id, key) {
            require_empty_object(document, map, &format!("{path}.{key}"))?;
        }
    }
    let nodes_id = required(document, id, "nodes", path)?;
    let nodes = object(document, nodes_id, &format!("{path}.nodes"))?;
    if nodes.len() > MAX_EARLY_GRAPH_NODES {
        return Err(EarlyProjectReadError::new(
            &format!("{path}.nodes"),
            format!("early Graph exceeds the {MAX_EARLY_GRAPH_NODES} Node limit"),
        ));
    }
    if nodes.is_empty() {
        return Err(EarlyProjectReadError::new(
            &format!("{path}.nodes"),
            "the early renderer requires at least one Node",
        ));
    }
    let mut parsed_nodes = BTreeMap::new();
    for node_member in nodes {
        let node_id = parse_id::<NodeId>(&node_member.key, &format!("{path}.nodes key"))?;
        let node = read_early_node(
            document,
            node_member.value,
            &format!("{path}.nodes.{}", node_member.key),
            false,
        )?;
        parsed_nodes.insert(node_id, node.into());
    }

    let outputs_id = required(document, id, "outputs", path)?;
    let outputs = object(document, outputs_id, &format!("{path}.outputs"))?;
    if outputs.is_empty() {
        return Err(EarlyProjectReadError::new(
            &format!("{path}.outputs"),
            "the early renderer requires at least one Graph Output",
        ));
    }
    let mut parsed_outputs = BTreeMap::new();
    for output_member in outputs {
        let output_id =
            parse_id::<OutputPortId>(&output_member.key, &format!("{path}.outputs key"))?;
        let output = read_audio_output(
            document,
            output_member.value,
            &format!("{path}.outputs.{}", output_member.key),
        )?;
        parsed_outputs.insert(output_id, output);
    }
    for (output_id, output) in &parsed_outputs {
        let source_path = format!("{path}.outputs.{output_id}.source");
        let Some(SignalBinding::NodeOutput(source)) = output.source.as_ref() else {
            return Err(EarlyProjectReadError::new(
                &source_path,
                "only a node_output source is supported for early rendering",
            ));
        };
        if source.port.as_str() != "audio" || !parsed_nodes.contains_key(&source.node) {
            return Err(EarlyProjectReadError::new(
                &source_path,
                format!(
                    "source references a missing Node or unsupported Output Port ({}:{})",
                    source.node, source.port
                ),
            ));
        }
    }

    let mut graph = GraphDefinition::new();
    graph.name = name;
    graph.description = description;
    graph.nodes = parsed_nodes;
    graph.outputs = parsed_outputs;
    Ok(graph)
}

fn read_early_node(
    document: &JsonDocument<'_>,
    id: JsonNodeId,
    path: &str,
    allow_parameter_bindings: bool,
) -> Result<PrimitiveNodeDefinition, EarlyProjectReadError> {
    fields(
        document,
        id,
        path,
        &["kind", "op", "name", "description", "parameters", "inputs"],
    )?;
    let kind = string(
        document,
        required(document, id, "kind", path)?,
        &format!("{path}.kind"),
    )?;
    if kind != "primitive" {
        return Err(EarlyProjectReadError::new(
            &format!("{path}.kind"),
            "only Primitive Nodes are supported",
        ));
    }
    let operation_node = required(document, id, "op", path)?;
    let operation = string(document, operation_node, &format!("{path}.op"))?;
    if !matches!(
        operation.as_str(),
        "noise"
            | "sine"
            | "oscillator"
            | "harmonic_stack"
            | "formant_synth"
            | "source_preset"
            | "gm_instrument"
            | "gm_percussion"
            | "plugin_source"
            | "effect_preset"
            | "gain"
            | "pan_mono"
            | "stereo_balance"
            | "mix_matrix"
            | "biquad"
            | "compressor"
            | "limiter"
            | "delay"
            | "modulated_delay"
            | "stereo_chorus"
            | "tremolo"
            | "auto_pan"
            | "wah"
            | "auto_wah"
            | "lfo_wah"
            | "waveshaper"
            | "distortion"
            | "guitar_amp"
            | "guitar_cabinet"
            | "control_source"
            | "reverb"
            | "fdn_reverb"
            | "stereo_fdn_reverb"
            | "audio_pad"
    ) {
        let message = format!("{path}.op: unsupported Operation `{operation}`");
        let diagnostic = Diagnostic::new(Code::UnknownOperation, Stage::Structure, message)
            .with_location(node_location(document, operation_node, None))
            .with_detail("operation_id", DetailValue::String(operation.clone()));
        return Err(EarlyProjectReadError::new(
            &format!("{path}.op"),
            format!("unsupported Operation `{operation}`"),
        )
        .with_diagnostic(diagnostic));
    }
    let operation_id = parse_id::<OperationId>(&operation, &format!("{path}.op"))?;
    let mut node = PrimitiveNodeDefinition::new(operation_id);
    node.name = optional(document, id, "name")
        .map(|v| string(document, v, &format!("{path}.name")))
        .transpose()?;
    node.description = optional(document, id, "description")
        .map(|v| string(document, v, &format!("{path}.description")))
        .transpose()?;
    let parameters = optional(document, id, "parameters")
        .map(|parameters_id| object(document, parameters_id, &format!("{path}.parameters")))
        .transpose()?
        .unwrap_or(&[]);
    for parameter in parameters {
        let parameter_id = parse_id::<crate::model::ParameterId>(
            &parameter.key,
            &format!("{path}.parameters key"),
        )?;
        let value_path = format!("{path}.parameters.{}", parameter.key);
        let literal = read_early_parameter(
            document,
            parameter.value,
            &value_path,
            &operation,
            &parameter.key,
            allow_parameter_bindings,
        )?;
        node.parameters.insert(parameter_id, literal);
    }
    match operation.as_str() {
        "noise" => {
            require_parameter(&node, "seed", path)?;
            require_parameter(&node, "frames", path)?;
        }
        "sine" => {
            require_parameter(&node, "frequency_hz", path)?;
            require_parameter(&node, "frames", path)?;
        }
        "harmonic_stack" => {
            for name in [
                "frequency_hz",
                "partials",
                "rolloff",
                "decay_rate_per_second",
                "amplitude",
                "phase_cycles",
                "frames",
            ] {
                require_parameter(&node, name, path)?;
            }
        }
        "formant_synth" => {
            for name in [
                "frequency_hz",
                "amplitude",
                "open_quotient",
                "skew",
                "frames",
                "keyframes",
                "vibrato_rate_hz",
                "vibrato_depth",
            ] {
                require_parameter(&node, name, path)?;
            }
        }
        "oscillator" => {
            require_parameter(&node, "waveform", path)?;
            require_parameter(&node, "frequency_hz", path)?;
            require_parameter(&node, "frames", path)?;
        }
        "source_preset" => {
            for name in ["preset_id", "frequency_hz", "frames"] {
                require_parameter(&node, name, path)?;
            }
        }
        "gm_instrument" => {
            for name in ["program_number", "frequency_hz", "frames"] {
                require_parameter(&node, name, path)?;
            }
            if !allow_parameter_bindings {
                require_parameter(&node, "velocity", path)?;
            }
        }
        "gm_percussion" => {
            for name in ["note_number", "frames"] {
                require_parameter(&node, name, path)?;
            }
            if !allow_parameter_bindings {
                require_parameter(&node, "velocity", path)?;
            }
        }
        "plugin_source" => {
            for name in [
                "plugin_id",
                "plugin_version",
                "module_sha256",
                "sample_rate",
                "channel_count",
                "seed",
                "frequency_hz",
                "velocity",
                "frames",
            ] {
                require_parameter(&node, name, path)?;
            }
        }
        "effect_preset" => require_parameter(&node, "preset_id", path)?,
        "gain" => {}
        "pan_mono" | "stereo_balance" => {}
        "mix_matrix" => require_parameter(&node, "matrix", path)?,
        "biquad" => {
            require_parameter(&node, "kind", path)?;
        }
        "compressor" => {
            for name in ["ratio", "attack", "release"] {
                require_parameter(&node, name, path)?;
            }
        }
        "limiter" => {
            for name in ["ceiling_dbfs", "release"] {
                require_parameter(&node, name, path)?;
            }
        }
        "delay" => {
            for name in ["delay_seconds", "feedback", "mix"] {
                require_parameter(&node, name, path)?;
            }
        }
        "modulated_delay" => {
            for name in [
                "base_delay_seconds",
                "depth_seconds",
                "rate_hz",
                "phase_cycles",
                "feedback",
                "mix",
            ] {
                require_parameter(&node, name, path)?;
            }
        }
        "stereo_chorus" => {
            for name in [
                "base_delay_seconds",
                "depth_seconds",
                "rate_hz",
                "phase_cycles",
                "phase_offset_cycles",
                "mix",
            ] {
                require_parameter(&node, name, path)?;
            }
        }
        "tremolo" | "auto_pan" => {
            for name in ["rate_hz", "depth", "phase_cycles"] {
                require_parameter(&node, name, path)?;
            }
        }
        "wah" => {
            for name in ["min_frequency_hz", "max_frequency_hz", "q", "mix"] {
                require_parameter(&node, name, path)?;
            }
        }
        "auto_wah" => {
            for name in [
                "min_frequency_hz",
                "max_frequency_hz",
                "q",
                "mix",
                "attack_seconds",
                "release_seconds",
                "envelope_low_dbfs",
                "envelope_high_dbfs",
                "sweep_direction",
            ] {
                require_parameter(&node, name, path)?;
            }
        }
        "lfo_wah" => {
            for name in [
                "min_frequency_hz",
                "max_frequency_hz",
                "q",
                "mix",
                "rate_hz",
                "phase_cycles",
            ] {
                require_parameter(&node, name, path)?;
            }
        }
        "waveshaper" => {
            for name in ["kind", "drive", "mix"] {
                require_parameter(&node, name, path)?;
            }
        }
        "distortion" => {
            for name in ["kind", "drive", "tone", "mix", "oversample_factor"] {
                require_parameter(&node, name, path)?;
            }
        }
        "guitar_amp" => {
            for name in [
                "kind",
                "drive",
                "bass_db",
                "mid_db",
                "treble_db",
                "master_db",
                "oversample_factor",
            ] {
                require_parameter(&node, name, path)?;
            }
        }
        "guitar_cabinet" => {
            for name in [
                "low_cut_hz",
                "resonance_hz",
                "resonance_gain_db",
                "mid_hz",
                "mid_gain_db",
                "high_cut_hz",
            ] {
                require_parameter(&node, name, path)?;
            }
        }
        "control_source" => require_parameter(&node, "definition", path)?,
        "reverb" => {
            for name in ["room_size", "damping", "mix"] {
                require_parameter(&node, name, path)?;
            }
        }
        "fdn_reverb" => {
            for name in ["decay_seconds", "damping", "size", "mix"] {
                require_parameter(&node, name, path)?;
            }
        }
        "stereo_fdn_reverb" => {
            for name in [
                "decay_seconds",
                "damping",
                "size",
                "mix",
                "width",
                "predelay_seconds",
            ] {
                require_parameter(&node, name, path)?;
            }
            if node.parameters.contains_key("early_reflections_mix") {
                require_parameter(&node, "early_reflections_mix", path)?;
            }
        }
        "audio_pad" => require_parameter(&node, "tail_frames", path)?,
        other => {
            return Err(EarlyProjectReadError::new(
                &format!("{path}.op"),
                format!("unsupported Operation `{other}`"),
            ));
        }
    }
    if let Some(inputs_id) = optional(document, id, "inputs") {
        let inputs = object(document, inputs_id, &format!("{path}.inputs"))?;
        for input in inputs {
            let valid_input = match operation.as_str() {
                "biquad" => matches!(
                    input.key.as_ref(),
                    "audio" | "frequency_hz" | "q" | "gain_db" | "slope"
                ),
                "compressor" => matches!(
                    input.key.as_ref(),
                    "audio" | "sidechain" | "threshold_dbfs" | "makeup_db"
                ),
                "wah" => matches!(input.key.as_ref(), "audio" | "position"),
                _ => input.key == "audio",
            };
            if !valid_input
                || matches!(
                    operation.as_str(),
                    "noise"
                        | "sine"
                        | "oscillator"
                        | "harmonic_stack"
                        | "formant_synth"
                        | "source_preset"
                        | "gm_instrument"
                        | "gm_percussion"
                        | "control_source"
                )
            {
                return Err(EarlyProjectReadError::new(
                    &format!("{path}.inputs.{}", input.key),
                    format!("unsupported `{}` input for `{operation}`", input.key),
                ));
            }
            let input_id =
                parse_id::<crate::model::InputPortId>(&input.key, &format!("{path}.inputs key"))?;
            let is_vocoder_preset = operation == "effect_preset"
                && matches!(
                    node.parameters.get("preset_id"),
                    Some(StaticBinding::Literal(LiteralValue::Typed(
                        TypedLiteral::String(id) | TypedLiteral::Enum(id)
                    ))) if id == "vocoder_talking_synth"
                );
            let binding = if operation == "mix_matrix" || is_vocoder_preset {
                let values = array(document, input.value, &format!("{path}.inputs.audio"))?;
                if is_vocoder_preset && values.len() != 2 {
                    return Err(EarlyProjectReadError::new(
                        &format!("{path}.inputs.audio"),
                        "Vocoder Effect Preset requires exactly two ordered audio inputs",
                    ));
                }
                if operation == "mix_matrix" && values.len() > MAX_EARLY_MIX_INPUTS {
                    return Err(EarlyProjectReadError::new(
                        &format!("{path}.inputs.audio"),
                        format!("Mix input exceeds the {MAX_EARLY_MIX_INPUTS} binding limit"),
                    ));
                }
                let bindings = values
                    .iter()
                    .map(|value| {
                        read_node_output_binding(document, *value, &format!("{path}.inputs.audio"))
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                crate::model::PrimitiveInputBinding::Multiple(bindings)
            } else {
                let input_path = format!("{path}.inputs.{}", input.key);
                let binding = if (matches!(operation.as_str(), "biquad" | "compressor")
                    && input.key != "audio"
                    && input.key != "sidechain")
                    || (operation == "wah"
                        && input.key == "position"
                        && string(
                            document,
                            required(document, input.value, "kind", &input_path)?,
                            &format!("{input_path}.kind"),
                        )? == "constant")
                {
                    read_control_input_binding(document, input.value, &input_path)?
                } else {
                    read_node_output_binding(document, input.value, &input_path)?
                };
                crate::model::PrimitiveInputBinding::Single(binding)
            };
            node.inputs.insert(input_id, binding);
        }
    }
    Ok(node)
}

fn read_early_parameter(
    document: &JsonDocument<'_>,
    id: JsonNodeId,
    path: &str,
    operation: &str,
    parameter: &str,
    allow_parameter_bindings: bool,
) -> Result<StaticBinding, EarlyProjectReadError> {
    if operation == "plugin_source"
        && !matches!(
            parameter,
            "plugin_id"
                | "plugin_version"
                | "module_sha256"
                | "sample_rate"
                | "channel_count"
                | "seed"
                | "frequency_hz"
                | "velocity"
                | "frames"
        )
    {
        return read_plugin_static_parameter(document, id, path);
    }
    let allowed = match operation {
        "noise" => matches!(parameter, "seed" | "frames"),
        "sine" => matches!(
            parameter,
            "frequency_hz" | "amplitude" | "frames" | "phase_cycles"
        ),
        "oscillator" => matches!(
            parameter,
            "waveform" | "frequency_hz" | "amplitude" | "frames" | "phase_cycles" | "duty_cycle"
        ),
        "harmonic_stack" => matches!(
            parameter,
            "frequency_hz"
                | "partials"
                | "rolloff"
                | "decay_rate_per_second"
                | "amplitude"
                | "phase_cycles"
                | "frames"
        ),
        "formant_synth" => matches!(
            parameter,
            "frequency_hz"
                | "amplitude"
                | "open_quotient"
                | "skew"
                | "frames"
                | "keyframes"
                | "vibrato_rate_hz"
                | "vibrato_depth"
        ),
        "source_preset" => matches!(parameter, "preset_id" | "frequency_hz" | "frames"),
        "gm_instrument" => matches!(
            parameter,
            "program_number" | "model_version" | "frequency_hz" | "velocity" | "frames"
        ),
        "gm_percussion" => matches!(parameter, "note_number" | "velocity" | "frames"),
        "plugin_source" => matches!(
            parameter,
            "plugin_id"
                | "plugin_version"
                | "module_sha256"
                | "sample_rate"
                | "channel_count"
                | "seed"
                | "frequency_hz"
                | "velocity"
                | "frames"
        ),
        "effect_preset" => parameter == "preset_id",
        "gain" => matches!(parameter, "gain" | "gain_db"),
        "pan_mono" => parameter == "pan",
        "stereo_balance" => parameter == "balance",
        "mix_matrix" => parameter == "matrix",
        "biquad" => matches!(parameter, "kind"),
        "compressor" => matches!(
            parameter,
            "ratio" | "attack" | "release" | "knee" | "lookahead" | "external_sidechain"
        ),
        "limiter" => matches!(parameter, "ceiling_dbfs" | "lookahead" | "release"),
        "delay" => matches!(parameter, "delay_seconds" | "feedback" | "mix"),
        "modulated_delay" => matches!(
            parameter,
            "base_delay_seconds"
                | "depth_seconds"
                | "rate_hz"
                | "phase_cycles"
                | "feedback"
                | "mix"
        ),
        "stereo_chorus" => matches!(
            parameter,
            "base_delay_seconds"
                | "depth_seconds"
                | "rate_hz"
                | "phase_cycles"
                | "phase_offset_cycles"
                | "mix"
        ),
        "tremolo" | "auto_pan" => matches!(parameter, "rate_hz" | "depth" | "phase_cycles"),
        "wah" => matches!(
            parameter,
            "min_frequency_hz" | "max_frequency_hz" | "q" | "mix"
        ),
        "auto_wah" => matches!(
            parameter,
            "min_frequency_hz"
                | "max_frequency_hz"
                | "q"
                | "mix"
                | "attack_seconds"
                | "release_seconds"
                | "envelope_low_dbfs"
                | "envelope_high_dbfs"
                | "sweep_direction"
        ),
        "lfo_wah" => matches!(
            parameter,
            "min_frequency_hz" | "max_frequency_hz" | "q" | "mix" | "rate_hz" | "phase_cycles"
        ),
        "waveshaper" => matches!(parameter, "kind" | "drive" | "mix"),
        "distortion" => matches!(
            parameter,
            "kind" | "drive" | "tone" | "mix" | "oversample_factor"
        ),
        "guitar_amp" => matches!(
            parameter,
            "kind"
                | "drive"
                | "bass_db"
                | "mid_db"
                | "treble_db"
                | "master_db"
                | "oversample_factor"
        ),
        "guitar_cabinet" => matches!(
            parameter,
            "low_cut_hz"
                | "resonance_hz"
                | "resonance_gain_db"
                | "mid_hz"
                | "mid_gain_db"
                | "high_cut_hz"
        ),
        "control_source" => parameter == "definition",
        "reverb" => matches!(parameter, "room_size" | "damping" | "mix"),
        "fdn_reverb" => matches!(parameter, "decay_seconds" | "damping" | "size" | "mix"),
        "stereo_fdn_reverb" => matches!(
            parameter,
            "decay_seconds"
                | "damping"
                | "size"
                | "mix"
                | "width"
                | "predelay_seconds"
                | "early_reflections_mix"
        ),
        "audio_pad" => parameter == "tail_frames",
        _ => false,
    };
    if !allowed {
        let message = format!("{path}: unsupported `{operation}` Parameter `{parameter}`");
        let diagnostic = Diagnostic::new(Code::UnknownParameter, Stage::Structure, message)
            .with_location(node_location(document, id, None))
            .with_detail("operation_id", DetailValue::String(operation.to_owned()))
            .with_detail("parameter_id", DetailValue::String(parameter.to_owned()));
        return Err(EarlyProjectReadError::new(
            path,
            format!("unsupported `{operation}` Parameter `{parameter}`"),
        )
        .with_diagnostic(diagnostic));
    }
    fields(document, id, path, &["kind", "value", "parameter", "field"])?;
    let kind_node = required(document, id, "kind", path)?;
    let kind = string(document, kind_node, &format!("{path}.kind"))?;
    if kind == "parameter" {
        if !allow_parameter_bindings
            || operation == "mix_matrix"
            || (operation == "harmonic_stack"
                && !matches!(parameter, "frequency_hz" | "amplitude" | "frames"))
            || (operation == "source_preset" && !matches!(parameter, "frequency_hz" | "frames"))
            || (operation == "gm_instrument"
                && !matches!(parameter, "frequency_hz" | "velocity" | "frames"))
            || (operation == "gm_percussion"
                && !matches!(parameter, "note_number" | "velocity" | "frames"))
            || (operation == "plugin_source"
                && !matches!(parameter, "frequency_hz" | "velocity" | "frames"))
            || (operation == "oscillator"
                && !matches!(parameter, "frequency_hz" | "amplitude" | "frames"))
            || (operation == "formant_synth"
                && !matches!(parameter, "frequency_hz" | "amplitude" | "frames"))
            || operation == "noise"
            || operation == "effect_preset"
            || matches!(
                operation,
                "biquad"
                    | "compressor"
                    | "limiter"
                    | "delay"
                    | "modulated_delay"
                    | "stereo_chorus"
                    | "tremolo"
                    | "auto_pan"
                    | "reverb"
                    | "fdn_reverb"
                    | "stereo_fdn_reverb"
                    | "audio_pad"
            )
        {
            return Err(binding_context_error(
                document,
                kind_node,
                path,
                &kind,
                operation,
                parameter,
                "Graph Parameter references are supported only by early Voice scalar Parameters",
            ));
        }
        fields(document, id, path, &["kind", "parameter"])?;
        let parameter = string(
            document,
            required(document, id, "parameter", path)?,
            &format!("{path}.parameter"),
        )?;
        return Ok(StaticBinding::Parameter(parse_id(
            &parameter,
            &format!("{path}.parameter"),
        )?));
    }
    if kind == "note_field" {
        if !allow_parameter_bindings
            || operation == "mix_matrix"
            || (operation == "harmonic_stack"
                && !matches!(parameter, "frequency_hz" | "amplitude" | "frames"))
            || (operation == "source_preset" && !matches!(parameter, "frequency_hz" | "frames"))
            || (operation == "gm_instrument"
                && !matches!(parameter, "frequency_hz" | "velocity" | "frames"))
            || (operation == "gm_percussion"
                && !matches!(parameter, "note_number" | "velocity" | "frames"))
            || (operation == "plugin_source"
                && !matches!(parameter, "frequency_hz" | "velocity" | "frames"))
            || (operation == "oscillator"
                && !matches!(parameter, "frequency_hz" | "amplitude" | "frames"))
            || (operation == "formant_synth"
                && !matches!(parameter, "frequency_hz" | "amplitude" | "frames"))
            || operation == "noise"
            || operation == "effect_preset"
            || matches!(
                operation,
                "biquad"
                    | "compressor"
                    | "limiter"
                    | "delay"
                    | "modulated_delay"
                    | "stereo_chorus"
                    | "tremolo"
                    | "auto_pan"
                    | "reverb"
                    | "fdn_reverb"
                    | "stereo_fdn_reverb"
                    | "audio_pad"
            )
        {
            return Err(binding_context_error(
                document,
                kind_node,
                path,
                &kind,
                operation,
                parameter,
                "Note Field bindings are supported only by early Voice scalar Parameters",
            ));
        }
        fields(document, id, path, &["kind", "field"])?;
        let field = string(
            document,
            required(document, id, "field", path)?,
            &format!("{path}.field"),
        )?;
        return Ok(StaticBinding::NoteField(
            NoteField::from_str(&field)
                .map_err(|error| EarlyProjectReadError::new(&format!("{path}.field"), error))?,
        ));
    }
    if kind != "literal" {
        let message = format!(
            "{path}.kind: only literal Parameters are supported; `{kind}` is outside this Early CLI context"
        );
        let diagnostic = Diagnostic::new(Code::UnknownVariant, Stage::Structure, message)
            .with_location(node_location(document, kind_node, None))
            .with_detail("variant", DetailValue::String(kind.clone()))
            .with_detail(
                "context",
                DetailValue::String("parameter_binding".to_owned()),
            );
        return Err(EarlyProjectReadError::new(
            path,
            "only literal Parameters are supported; Graph Parameter references are outside the early Graph subset",
        )
        .with_diagnostic(diagnostic));
    }
    if optional(document, id, "parameter").is_some() {
        let message = format!("{path}: a literal Binding cannot contain `parameter`");
        let diagnostic =
            Diagnostic::new(Code::InvalidParameterCombination, Stage::Structure, message)
                .with_location(node_location(document, id, None))
                .with_detail("operation_id", DetailValue::String(operation.to_owned()))
                .with_detail("parameter_id", DetailValue::String(parameter.to_owned()));
        return Err(EarlyProjectReadError::new(
            path,
            "a literal Binding cannot contain `parameter`",
        )
        .with_diagnostic(diagnostic));
    }
    let value_id = required(document, id, "value", path)?;
    let value = match (operation, parameter) {
        (
            "noise" | "sine" | "oscillator" | "harmonic_stack" | "formant_synth" | "source_preset"
            | "gm_instrument" | "gm_percussion" | "plugin_source",
            "frames",
        ) => {
            let text = string(document, value_id, &format!("{path}.value"))?;
            let frames = parse_u64_decimal(&text)
                .map_err(|e| EarlyProjectReadError::new(&format!("{path}.value"), e))?;
            TypedLiteral::FrameCount(frames)
        }
        ("harmonic_stack", "partials") => {
            TypedLiteral::U32(u32_number(document, value_id, &format!("{path}.value"))?)
        }
        ("control_source", "definition") => {
            TypedLiteral::Builtin(BuiltinValue::ControlDefinition(Box::new(
                read_control_definition(document, value_id, &format!("{path}.value"))?,
            )))
        }
        ("formant_synth", "keyframes") => {
            let keyframes = array(document, value_id, &format!("{path}.value"))?;
            if keyframes.len() > MAX_EARLY_FORMANT_SYNTH_KEYFRAMES {
                return Err(EarlyProjectReadError::new(
                    &format!("{path}.value"),
                    format!(
                        "FormantSynth keyframes exceed the {MAX_EARLY_FORMANT_SYNTH_KEYFRAMES}-keyframe structural limit"
                    ),
                ));
            }
            TypedLiteral::Array(
                keyframes
                    .iter()
                    .enumerate()
                    .map(|(index, keyframe)| {
                        read_formant_synth_keyframe(
                            document,
                            *keyframe,
                            &format!("{path}.value[{index}]"),
                        )
                        .map(|value| {
                            TypedLiteral::Builtin(BuiltinValue::FormantSynthKeyframe(value))
                        })
                    })
                    .collect::<Result<Vec<_>, _>>()?,
            )
        }
        ("noise", "seed") => {
            let text = string(document, value_id, &format!("{path}.value"))?;
            TypedLiteral::U64(
                parse_u64_decimal(&text)
                    .map_err(|e| EarlyProjectReadError::new(&format!("{path}.value"), e))?,
            )
        }
        ("plugin_source", "seed") => {
            let text = string(document, value_id, &format!("{path}.value"))?;
            TypedLiteral::U64(
                parse_u64_decimal(&text)
                    .map_err(|e| EarlyProjectReadError::new(&format!("{path}.value"), e))?,
            )
        }
        ("plugin_source", "sample_rate" | "channel_count") => {
            TypedLiteral::U32(u32_number(document, value_id, &format!("{path}.value"))?)
        }
        ("gm_instrument", "program_number") => {
            TypedLiteral::U32(u32_number(document, value_id, &format!("{path}.value"))?)
        }
        ("gm_instrument", "model_version") => {
            TypedLiteral::U32(u32_number(document, value_id, &format!("{path}.value"))?)
        }
        ("gm_percussion", "note_number") => {
            TypedLiteral::U32(u32_number(document, value_id, &format!("{path}.value"))?)
        }
        ("distortion", "oversample_factor") => {
            TypedLiteral::U32(u32_number(document, value_id, &format!("{path}.value"))?)
        }
        ("guitar_amp", "oversample_factor") => {
            TypedLiteral::U32(u32_number(document, value_id, &format!("{path}.value"))?)
        }
        ("compressor", "attack" | "release" | "lookahead")
        | ("limiter", "release" | "lookahead") => {
            let text = string(document, value_id, &format!("{path}.value"))?;
            TypedLiteral::FrameCount(
                parse_u64_decimal(&text)
                    .map_err(|e| EarlyProjectReadError::new(&format!("{path}.value"), e))?,
            )
        }
        ("audio_pad", "tail_frames") => {
            let text = string(document, value_id, &format!("{path}.value"))?;
            TypedLiteral::FrameCount(
                parse_u64_decimal(&text)
                    .map_err(|e| EarlyProjectReadError::new(&format!("{path}.value"), e))?,
            )
        }
        ("compressor", "external_sidechain") => {
            TypedLiteral::Bool(boolean(document, value_id, &format!("{path}.value"))?)
        }
        ("biquad", "kind")
        | ("oscillator", "waveform")
        | ("auto_wah", "sweep_direction")
        | ("waveshaper" | "distortion" | "guitar_amp", "kind") => {
            TypedLiteral::Enum(string(document, value_id, &format!("{path}.value"))?.to_owned())
        }
        ("compressor", "knee") => TypedLiteral::Builtin(BuiltinValue::CompressorKnee(
            read_compressor_knee(document, value_id, &format!("{path}.value"))?,
        )),
        ("source_preset" | "effect_preset", "preset_id") => {
            TypedLiteral::String(string(document, value_id, &format!("{path}.value"))?.to_owned())
        }
        ("plugin_source", "plugin_id" | "plugin_version" | "module_sha256") => {
            TypedLiteral::String(string(document, value_id, &format!("{path}.value"))?.to_owned())
        }
        ("mix_matrix", "matrix") => {
            let rows = array(document, value_id, &format!("{path}.value"))?;
            if rows.len() > 16 {
                return Err(EarlyProjectReadError::new(
                    &format!("{path}.value"),
                    "Mix Matrix exceeds the early renderer's 16 output-channel limit",
                ));
            }
            let mut matrix = Vec::with_capacity(rows.len());
            for (row_index, row_id) in rows.iter().enumerate() {
                let row_path = format!("{path}.value[{row_index}]");
                let columns = array(document, *row_id, &row_path)?;
                if columns.len() > 256 {
                    return Err(EarlyProjectReadError::new(
                        &row_path,
                        "Mix Matrix exceeds the early renderer's 256 coefficient-per-row limit",
                    ));
                }
                let values = columns
                    .iter()
                    .map(|column| f64_number(document, *column, &row_path).map(TypedLiteral::F64))
                    .collect::<Result<Vec<_>, _>>()?;
                matrix.push(TypedLiteral::Array(values));
            }
            TypedLiteral::Array(matrix)
        }
        _ => TypedLiteral::F64(f64_number(document, value_id, &format!("{path}.value"))?),
    };
    Ok(StaticBinding::Literal(LiteralValue::Typed(value)))
}

fn read_plugin_static_parameter(
    document: &JsonDocument<'_>,
    id: JsonNodeId,
    path: &str,
) -> Result<StaticBinding, EarlyProjectReadError> {
    fields(document, id, path, &["kind", "value"])?;
    let kind = string(
        document,
        required(document, id, "kind", path)?,
        &format!("{path}.kind"),
    )?;
    if kind != "literal" {
        return Err(EarlyProjectReadError::new(
            path,
            "Plugin Parameter values must be static literals in MP13c",
        ));
    }
    let value_id = required(document, id, "value", path)?;
    let value = match &document
        .node(value_id)
        .ok_or_else(|| EarlyProjectReadError::new(path, "invalid JSON node"))?
        .value
    {
        JsonValue::Bool(value) => TypedLiteral::Bool(*value),
        JsonValue::String(value) => TypedLiteral::String(value.to_string()),
        JsonValue::Number(value) => match value.as_str().parse::<i64>() {
            Ok(value) => TypedLiteral::I64(value),
            Err(_) => TypedLiteral::F64(f64_number(document, value_id, &format!("{path}.value"))?),
        },
        other => {
            return Err(type_mismatch(
                document,
                value_id,
                &format!("{path}.value"),
                "finite number, i64, boolean, or string",
                json_type(other),
            ));
        }
    };
    Ok(StaticBinding::Literal(LiteralValue::Typed(value)))
}

fn require_parameter(
    node: &PrimitiveNodeDefinition,
    name: &str,
    path: &str,
) -> Result<(), EarlyProjectReadError> {
    if node.parameters.contains_key(name) {
        Ok(())
    } else {
        Err(EarlyProjectReadError::new(
            &format!("{path}.parameters.{name}"),
            format!("required `{name}` Parameter is missing"),
        ))
    }
}

fn binding_context_error(
    document: &JsonDocument<'_>,
    kind_node: JsonNodeId,
    path: &str,
    binding_kind: &str,
    operation: &str,
    parameter: &str,
    reason: &str,
) -> EarlyProjectReadError {
    let message = format!("{path}.kind: {reason}");
    let diagnostic = Diagnostic::new(Code::InvalidBindingContext, Stage::Structure, message)
        .with_location(node_location(document, kind_node, None))
        .with_detail("binding_kind", DetailValue::String(binding_kind.to_owned()))
        .with_detail("operation_id", DetailValue::String(operation.to_owned()))
        .with_detail("parameter_id", DetailValue::String(parameter.to_owned()));
    EarlyProjectReadError::new(path, reason).with_diagnostic(diagnostic)
}

fn read_node_output_binding(
    document: &JsonDocument<'_>,
    id: JsonNodeId,
    path: &str,
) -> Result<SignalBinding, EarlyProjectReadError> {
    fields(document, id, path, &["kind", "node", "port"])?;
    let kind = string(
        document,
        required(document, id, "kind", path)?,
        &format!("{path}.kind"),
    )?;
    if kind != "node_output" {
        let kind_node = required(document, id, "kind", path)?;
        let message = format!("{path}: only `node_output` bindings are supported");
        let diagnostic = Diagnostic::new(Code::InvalidBindingContext, Stage::Structure, message)
            .with_location(node_location(document, kind_node, None))
            .with_detail("binding_kind", DetailValue::String(kind));
        return Err(
            EarlyProjectReadError::new(path, "only `node_output` bindings are supported")
                .with_diagnostic(diagnostic),
        );
    }
    let node = string(
        document,
        required(document, id, "node", path)?,
        &format!("{path}.node"),
    )?;
    let port = string(
        document,
        required(document, id, "port", path)?,
        &format!("{path}.port"),
    )?;
    Ok(SignalBinding::NodeOutput(NodeOutputRef {
        node: parse_id(&node, &format!("{path}.node"))?,
        port: parse_id(&port, &format!("{path}.port"))?,
    }))
}

fn read_control_input_binding(
    document: &JsonDocument<'_>,
    id: JsonNodeId,
    path: &str,
) -> Result<SignalBinding, EarlyProjectReadError> {
    fields(document, id, path, &["kind", "value"])?;
    if string(
        document,
        required(document, id, "kind", path)?,
        &format!("{path}.kind"),
    )? != "constant"
    {
        return Err(EarlyProjectReadError::new(
            path,
            "only constant Control bindings are supported for these Operation inputs",
        ));
    }
    let value = required(document, id, "value", path)?;
    fields(
        document,
        value,
        &format!("{path}.value"),
        &["kind", "value"],
    )?;
    if string(
        document,
        required(document, value, "kind", path)?,
        &format!("{path}.value.kind"),
    )? != "literal"
    {
        return Err(EarlyProjectReadError::new(
            path,
            "Control constant value must be an f64 literal",
        ));
    }
    let number = f64_number(
        document,
        required(document, value, "value", path)?,
        &format!("{path}.value.value"),
    )?;
    Ok(SignalBinding::Constant(StaticBinding::Literal(
        LiteralValue::Typed(TypedLiteral::F64(number)),
    )))
}

fn read_control_definition(
    document: &JsonDocument<'_>,
    id: JsonNodeId,
    path: &str,
) -> Result<ControlDefinition, EarlyProjectReadError> {
    let kind = string(
        document,
        required(document, id, "kind", path)?,
        &format!("{path}.kind"),
    )?;
    match kind.as_str() {
        "constant" => {
            fields(document, id, path, &["kind", "value"])?;
            let value_id = required(document, id, "value", path)?;
            let value = f64_number(document, value_id, &format!("{path}.value"))?;
            Ok(ControlDefinition::Constant { value })
        }
        "samples" => {
            fields(document, id, path, &["kind", "start", "values"])?;
            let start_text = string(
                document,
                required(document, id, "start", path)?,
                &format!("{path}.start"),
            )?;
            let start = parse_i64_decimal(&start_text)
                .map_err(|error| EarlyProjectReadError::new(&format!("{path}.start"), error))?;
            let values_id = required(document, id, "values", path)?;
            let values = array(document, values_id, &format!("{path}.values"))?;
            if values.len() > MAX_EARLY_CONTROL_SAMPLES {
                return Err(EarlyProjectReadError::new(
                    &format!("{path}.values"),
                    format!("Control Samples exceed {MAX_EARLY_CONTROL_SAMPLES} values"),
                ));
            }
            let values = values
                .iter()
                .enumerate()
                .map(|(index, value_id)| {
                    let value =
                        f64_number(document, *value_id, &format!("{path}.values[{index}]"))?;
                    Ok(value)
                })
                .collect::<Result<Vec<_>, _>>()?;
            start
                .checked_add(i64::try_from(values.len()).map_err(|_| {
                    EarlyProjectReadError::new(
                        &format!("{path}.values"),
                        "Control sample extent exceeds i64",
                    )
                })?)
                .ok_or_else(|| {
                    EarlyProjectReadError::new(
                        &format!("{path}.values"),
                        "Control sample extent overflows i64",
                    )
                })?;
            Ok(ControlDefinition::Samples { start, values })
        }
        "curve" => {
            fields(document, id, path, &["kind", "time", "points"])?;
            let time_id = required(document, id, "time", path)?;
            fields(document, time_id, &format!("{path}.time"), &["kind"])?;
            let time_kind = string(
                document,
                required(document, time_id, "kind", path)?,
                &format!("{path}.time.kind"),
            )?;
            if time_kind != "frame" {
                return Err(EarlyProjectReadError::new(
                    &format!("{path}.time.kind"),
                    "Early CLI control_source currently supports frame-domain Control Curves",
                ));
            }
            let points_id = required(document, id, "points", path)?;
            let points = array(document, points_id, &format!("{path}.points"))?;
            if points.is_empty() || points.len() > MAX_EARLY_CONTROL_POINTS {
                return Err(EarlyProjectReadError::new(
                    &format!("{path}.points"),
                    format!("Control Curve requires 1..={MAX_EARLY_CONTROL_POINTS} points"),
                ));
            }
            let mut parsed = Vec::with_capacity(points.len());
            for (index, point_id) in points.iter().enumerate() {
                let point_path = format!("{path}.points[{index}]");
                fields(
                    document,
                    *point_id,
                    &point_path,
                    &["at", "value", "interpolation"],
                )?;
                let at_text = string(
                    document,
                    required(document, *point_id, "at", &point_path)?,
                    &format!("{point_path}.at"),
                )?;
                let at = parse_i64_decimal(&at_text).map_err(|error| {
                    EarlyProjectReadError::new(&format!("{point_path}.at"), error)
                })?;
                if parsed
                    .last()
                    .is_some_and(|previous: &ControlPoint<i64>| previous.at >= at)
                {
                    return Err(EarlyProjectReadError::new(
                        &format!("{point_path}.at"),
                        "Control Curve frames must be strictly increasing",
                    ));
                }
                let value_id = required(document, *point_id, "value", &point_path)?;
                let value = f64_number(document, value_id, &format!("{point_path}.value"))?;
                let interpolation = match string(
                    document,
                    required(document, *point_id, "interpolation", &point_path)?,
                    &format!("{point_path}.interpolation"),
                )?
                .as_str()
                {
                    "step" => ControlInterpolation::Step,
                    "linear" => ControlInterpolation::Linear,
                    other => {
                        return Err(EarlyProjectReadError::new(
                            &format!("{point_path}.interpolation"),
                            format!("unsupported Control interpolation `{other}`"),
                        ));
                    }
                };
                parsed.push(ControlPoint {
                    at,
                    value,
                    interpolation,
                });
            }
            Ok(ControlDefinition::Curve(ControlCurve::Frame {
                points: parsed,
            }))
        }
        other => Err(EarlyProjectReadError::new(
            &format!("{path}.kind"),
            format!("unsupported Control Definition `{other}`"),
        )),
    }
}

fn read_formant_synth_keyframe(
    document: &JsonDocument<'_>,
    id: JsonNodeId,
    path: &str,
) -> Result<FormantSynthKeyframe, EarlyProjectReadError> {
    fields(document, id, path, &["at_frame", "formants"])?;
    let at_frame_path = format!("{path}.at_frame");
    let at_frame_text = string(
        document,
        required(document, id, "at_frame", path)?,
        &at_frame_path,
    )?;
    let at_frame = parse_u64_decimal(&at_frame_text)
        .map_err(|error| EarlyProjectReadError::new(&at_frame_path, error))?;
    let formants = read_formant_synth_formants(
        document,
        required(document, id, "formants", path)?,
        &format!("{path}.formants"),
    )?;
    Ok(FormantSynthKeyframe { at_frame, formants })
}

fn read_formant_synth_formants(
    document: &JsonDocument<'_>,
    formants_value: JsonNodeId,
    formants_path: &str,
) -> Result<Vec<FormantSynthFormant>, EarlyProjectReadError> {
    let formants = array(document, formants_value, formants_path)?;
    if formants.is_empty() || formants.len() > MAX_EARLY_FORMANT_SYNTH_FORMANTS {
        return Err(EarlyProjectReadError::new(
            formants_path,
            format!(
                "FormantSynth keyframe must contain 1..={MAX_EARLY_FORMANT_SYNTH_FORMANTS} Formants"
            ),
        ));
    }
    let formants = formants
        .iter()
        .enumerate()
        .map(|(index, formant_id)| {
            let formant_path = format!("{formants_path}[{index}]");
            fields(
                document,
                *formant_id,
                &formant_path,
                &["frequency_hz", "bandwidth_hz", "amplitude"],
            )?;
            let read_finite = |name: &str| {
                let value_path = format!("{formant_path}.{name}");
                f64_number(
                    document,
                    required(document, *formant_id, name, &formant_path)?,
                    &value_path,
                )
            };
            Ok(FormantSynthFormant {
                frequency_hz: read_finite("frequency_hz")?,
                bandwidth_hz: read_finite("bandwidth_hz")?,
                amplitude: read_finite("amplitude")?,
            })
        })
        .collect::<Result<Vec<_>, EarlyProjectReadError>>()?;
    Ok(formants)
}

fn read_compressor_knee(
    document: &JsonDocument<'_>,
    id: JsonNodeId,
    path: &str,
) -> Result<CompressorKnee, EarlyProjectReadError> {
    let kind = string(
        document,
        required(document, id, "kind", path)?,
        &format!("{path}.kind"),
    )?;
    match kind.as_str() {
        "hard" => {
            fields(document, id, path, &["kind"])?;
            Ok(CompressorKnee::Hard)
        }
        "soft" => {
            fields(document, id, path, &["kind", "width_db"])?;
            let width_db = f64_number(
                document,
                required(document, id, "width_db", path)?,
                &format!("{path}.width_db"),
            )?;
            Ok(CompressorKnee::Soft { width_db })
        }
        _ => Err(EarlyProjectReadError::new(
            path,
            "compressor_knee kind must be `hard` or `soft`",
        )),
    }
}

fn read_audio_output(
    document: &JsonDocument<'_>,
    id: JsonNodeId,
    path: &str,
) -> Result<OutputPortDefinition, EarlyProjectReadError> {
    fields(
        document,
        id,
        path,
        &["type", "name", "description", "source"],
    )?;
    let type_id = required(document, id, "type", path)?;
    fields(document, type_id, &format!("{path}.type"), &["kind"])?;
    let kind = string(
        document,
        required(document, type_id, "kind", &format!("{path}.type"))?,
        &format!("{path}.type.kind"),
    )?;
    if kind != "audio" {
        return Err(EarlyProjectReadError::new(
            &format!("{path}.type.kind"),
            "only Audio Outputs are supported",
        ));
    }
    let mut output = OutputPortDefinition::new(PortType::Audio);
    output.name = optional(document, id, "name")
        .map(|v| string(document, v, &format!("{path}.name")))
        .transpose()?;
    output.description = optional(document, id, "description")
        .map(|v| string(document, v, &format!("{path}.description")))
        .transpose()?;
    let source_id = required(document, id, "source", path)?;
    fields(
        document,
        source_id,
        &format!("{path}.source"),
        &["kind", "node", "port"],
    )?;
    let source_kind = string(
        document,
        required(document, source_id, "kind", &format!("{path}.source"))?,
        &format!("{path}.source.kind"),
    )?;
    if source_kind != "node_output" {
        return Err(EarlyProjectReadError::new(
            &format!("{path}.source.kind"),
            "only `node_output` is supported",
        ));
    }
    let node = string(
        document,
        required(document, source_id, "node", &format!("{path}.source"))?,
        &format!("{path}.source.node"),
    )?;
    let port = string(
        document,
        required(document, source_id, "port", &format!("{path}.source"))?,
        &format!("{path}.source.port"),
    )?;
    output.source = Some(SignalBinding::NodeOutput(NodeOutputRef {
        node: parse_id(&node, &format!("{path}.source.node"))?,
        port: parse_id(&port, &format!("{path}.source.port"))?,
    }));
    Ok(output)
}

fn required(
    document: &JsonDocument<'_>,
    object: JsonNodeId,
    key: &str,
    path: &str,
) -> Result<JsonNodeId, EarlyProjectReadError> {
    optional(document, object, key).ok_or_else(|| {
        let message = format!("{path}: required field `{key}` is missing");
        let diagnostic = Diagnostic::new(Code::MissingField, Stage::Structure, message.clone())
            .with_location(node_location(document, object, None))
            .with_detail("field_name", DetailValue::String(key.to_owned()));
        EarlyProjectReadError::new(path, format!("required field `{key}` is missing"))
            .with_diagnostic(diagnostic)
    })
}

fn optional(document: &JsonDocument<'_>, object: JsonNodeId, key: &str) -> Option<JsonNodeId> {
    document.member(object, key).map(|member| member.value)
}

fn type_mismatch(
    document: &JsonDocument<'_>,
    id: JsonNodeId,
    path: &str,
    expected: &str,
    actual: &str,
) -> EarlyProjectReadError {
    let message = format!("{path}: expected {expected}, found {actual}");
    let diagnostic = Diagnostic::new(Code::InvalidValueType, Stage::Structure, message)
        .with_location(node_location(document, id, None))
        .with_detail("expected_type", DetailValue::String(expected.to_owned()))
        .with_detail("actual_type", DetailValue::String(actual.to_owned()));
    EarlyProjectReadError::new(path, format!("expected {expected}, found {actual}"))
        .with_diagnostic(diagnostic)
}

fn json_type(value: &JsonValue<'_>) -> &'static str {
    match value {
        JsonValue::Null => "null",
        JsonValue::Bool(_) => "boolean",
        JsonValue::Number(_) => "number",
        JsonValue::String(_) => "string",
        JsonValue::Array(_) => "array",
        JsonValue::Object(_) => "object",
    }
}

fn node_location(
    document: &JsonDocument<'_>,
    id: JsonNodeId,
    source_span: Option<crate::SourceSpan>,
) -> Location {
    let mut location = pointer_for_node(document, id)
        .map(Location::at_pointer)
        .unwrap_or_default();
    if let Some(span) = source_span.or_else(|| document.node(id).map(|node| node.span)) {
        location = location.with_source_span(span);
    }
    location
}

fn pointer_for_node(document: &JsonDocument<'_>, target: JsonNodeId) -> Option<JsonPointer> {
    fn visit(
        document: &JsonDocument<'_>,
        current: JsonNodeId,
        target: JsonNodeId,
        pointer: JsonPointer,
    ) -> Option<JsonPointer> {
        if current == target {
            return Some(pointer);
        }
        match &document.node(current)?.value {
            JsonValue::Object(members) => members.iter().find_map(|member| {
                visit(
                    document,
                    member.value,
                    target,
                    pointer.clone().with_key(member.key.to_string()),
                )
            }),
            JsonValue::Array(values) => values.iter().enumerate().find_map(|(index, value)| {
                visit(document, *value, target, pointer.clone().with_index(index))
            }),
            _ => None,
        }
    }
    visit(document, document.root(), target, JsonPointer::root())
}

fn fields(
    document: &JsonDocument<'_>,
    id: JsonNodeId,
    path: &str,
    allowed: &[&str],
) -> Result<(), EarlyProjectReadError> {
    for member in object(document, id, path)? {
        if !allowed.contains(&member.key.as_ref()) {
            let member_path = format!("{path}.{}", member.key);
            let message = format!("{member_path}: unsupported field");
            let diagnostic = Diagnostic::new(Code::UnknownField, Stage::Structure, message)
                .with_location(node_location(document, member.value, Some(member.key_span)))
                .with_detail("field_name", DetailValue::String(member.key.to_string()));
            return Err(
                EarlyProjectReadError::new(&member_path, "unsupported field")
                    .with_diagnostic(diagnostic),
            );
        }
    }
    Ok(())
}

fn object<'doc, 'source>(
    document: &'doc JsonDocument<'source>,
    id: JsonNodeId,
    path: &str,
) -> Result<&'doc [JsonMember<'source>], EarlyProjectReadError> {
    match &document
        .node(id)
        .ok_or_else(|| EarlyProjectReadError::new(path, "invalid JSON node"))?
        .value
    {
        JsonValue::Object(members) => Ok(members),
        value => Err(type_mismatch(
            document,
            id,
            path,
            "object",
            json_type(value),
        )),
    }
}

fn array<'doc>(
    document: &'doc JsonDocument<'_>,
    id: JsonNodeId,
    path: &str,
) -> Result<&'doc [JsonNodeId], EarlyProjectReadError> {
    match &document
        .node(id)
        .ok_or_else(|| EarlyProjectReadError::new(path, "invalid JSON node"))?
        .value
    {
        JsonValue::Array(values) => Ok(values),
        value => Err(type_mismatch(document, id, path, "array", json_type(value))),
    }
}

fn require_empty_object(
    document: &JsonDocument<'_>,
    id: JsonNodeId,
    path: &str,
) -> Result<(), EarlyProjectReadError> {
    if object(document, id, path)?.is_empty() {
        Ok(())
    } else {
        Err(EarlyProjectReadError::new(
            path,
            "nonempty content is outside the early Graph subset",
        ))
    }
}

fn string(
    document: &JsonDocument<'_>,
    id: JsonNodeId,
    path: &str,
) -> Result<String, EarlyProjectReadError> {
    match &document
        .node(id)
        .ok_or_else(|| EarlyProjectReadError::new(path, "invalid JSON node"))?
        .value
    {
        JsonValue::String(value) => Ok(value.to_string()),
        value => Err(type_mismatch(
            document,
            id,
            path,
            "string",
            json_type(value),
        )),
    }
}

fn boolean(
    document: &JsonDocument<'_>,
    id: JsonNodeId,
    path: &str,
) -> Result<bool, EarlyProjectReadError> {
    match &document
        .node(id)
        .ok_or_else(|| EarlyProjectReadError::new(path, "invalid JSON node"))?
        .value
    {
        JsonValue::Bool(value) => Ok(*value),
        value => Err(type_mismatch(
            document,
            id,
            path,
            "boolean",
            json_type(value),
        )),
    }
}

fn u32_number(
    document: &JsonDocument<'_>,
    id: JsonNodeId,
    path: &str,
) -> Result<u32, EarlyProjectReadError> {
    match &document
        .node(id)
        .ok_or_else(|| EarlyProjectReadError::new(path, "invalid JSON node"))?
        .value
    {
        JsonValue::Number(value) => value
            .to_u32()
            .map_err(|e| EarlyProjectReadError::new(path, e)),
        value => Err(type_mismatch(
            document,
            id,
            path,
            "u32 integer",
            json_type(value),
        )),
    }
}

fn f64_number(
    document: &JsonDocument<'_>,
    id: JsonNodeId,
    path: &str,
) -> Result<FiniteF64, EarlyProjectReadError> {
    match &document
        .node(id)
        .ok_or_else(|| EarlyProjectReadError::new(path, "invalid JSON node"))?
        .value
    {
        JsonValue::Number(value) => value
            .to_finite_f64()
            .map_err(|e| EarlyProjectReadError::new(path, e)),
        value => Err(type_mismatch(
            document,
            id,
            path,
            "finite number",
            json_type(value),
        )),
    }
}

fn parse_id<T>(value: &str, path: &str) -> Result<T, EarlyProjectReadError>
where
    T: FromStr,
    T::Err: fmt::Display,
{
    LogicalId::validate(value).map_err(|error| invalid_id_error(path, value, None, error))?;
    T::from_str(value).map_err(|error| invalid_id_error(path, value, None, error))
}

fn parse_id_at<T>(
    document: &JsonDocument<'_>,
    value_node: JsonNodeId,
    value: &str,
    path: &str,
) -> Result<T, EarlyProjectReadError>
where
    T: FromStr,
    T::Err: fmt::Display,
{
    LogicalId::validate(value).map_err(|error| {
        invalid_id_error(
            path,
            value,
            Some(node_location(document, value_node, None)),
            error,
        )
    })?;
    T::from_str(value).map_err(|error| {
        invalid_id_error(
            path,
            value,
            Some(node_location(document, value_node, None)),
            error,
        )
    })
}

fn invalid_id_error(
    path: &str,
    value: &str,
    location: Option<Location>,
    error: impl fmt::Display,
) -> EarlyProjectReadError {
    let reason = error.to_string();
    let message = format!("{path}: {reason}");
    let mut diagnostic = Diagnostic::new(Code::InvalidId, Stage::Structure, message.clone())
        .with_detail("value", DetailValue::String(value.to_owned()))
        .with_detail(
            "constraint",
            DetailValue::String(
                "must be a nonempty ASCII identifier beginning with a lowercase letter and continuing with lowercase letters, digits, '_' or '-'".to_owned(),
            ),
        );
    if let Some(location) = location {
        diagnostic = diagnostic.with_location(location);
    }
    EarlyProjectReadError::new(path, reason).with_diagnostic(diagnostic)
}

fn duplicate_id_error(
    document: &JsonDocument<'_>,
    value_node: JsonNodeId,
    path: &str,
    value: &str,
    id_kind: &str,
) -> EarlyProjectReadError {
    let message = format!("{path}: duplicate {id_kind} ID");
    let diagnostic = Diagnostic::new(Code::DuplicateId, Stage::Structure, message)
        .with_location(node_location(document, value_node, None))
        .with_detail("id_kind", DetailValue::String(id_kind.to_owned()))
        .with_detail("value", DetailValue::String(value.to_owned()));
    EarlyProjectReadError::new(path, format!("duplicate {id_kind} ID")).with_diagnostic(diagnostic)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::NodeDefinition;

    const FIXTURE: &str = r#"{
      "format_version": 1,
      "settings": { "sample_rate": 48000 },
      "graphs": {
        "main": {
          "nodes": {
            "tone": {
              "kind": "primitive",
              "op": "sine",
              "parameters": {
                "frequency_hz": { "kind": "literal", "value": 440.0 },
                "frames": { "kind": "literal", "value": "48000" },
                "amplitude": { "kind": "literal", "value": 0.8 }
              },
              "inputs": {}
            }
          },
          "outputs": {
            "audio": {
              "type": { "kind": "audio" },
              "source": { "kind": "node_output", "node": "tone", "port": "audio" }
            }
          }
        }
      }
    }"#;

    #[test]
    fn reads_v1_sine_graph_into_existing_model_types() {
        let project = read_early_graph_project(FIXTURE.as_bytes(), JsonLimits::default()).unwrap();
        assert_eq!(project.settings.sample_rate, 48_000);
        assert_eq!(project.graphs.len(), 1);
        let graph = &project.graphs[&"main".parse::<GraphId>().unwrap()];
        assert_eq!(graph.nodes.len(), 1);
        assert_eq!(graph.outputs.len(), 1);
        let NodeDefinition::Primitive(node) = &graph.nodes[&"tone".parse::<NodeId>().unwrap()]
        else {
            panic!("expected the parsed Sine Primitive");
        };
        assert_eq!(node.operation.as_str(), "sine");
        assert_eq!(node.parameters.len(), 3);
    }

    #[test]
    fn note_name_parser_uses_c4_60_and_enharmonic_semitones() {
        assert_eq!(parse_note_name("C4"), Some(60));
        assert_eq!(parse_note_name("g4"), Some(67));
        assert_eq!(parse_note_name("F#4"), Some(66));
        assert_eq!(parse_note_name("Gb4"), Some(66));
        assert_eq!(parse_note_name("B#3"), Some(60));
        assert_eq!(parse_note_name("Cb4"), Some(59));
        assert_eq!(parse_note_name("C-1"), Some(0));
        assert_eq!(parse_note_name("G9"), Some(127));
        assert_eq!(parse_note_name("C10"), None);
        assert_eq!(parse_note_name("C##4"), None);
        assert_eq!(parse_note_name("H4"), None);
    }

    #[test]
    fn rejects_duplicate_keys_and_unsupported_project_content() {
        let duplicate = FIXTURE.replace(
            "\"sample_rate\": 48000",
            "\"sample_rate\": 48000, \"sample_rate\": 48000",
        );
        assert!(read_early_graph_project(duplicate.as_bytes(), JsonLimits::default()).is_err());
        let unsupported = FIXTURE.replace("\"op\": \"sine\"", "\"op\": \"unsupported\"");
        assert!(
            read_early_graph_project(unsupported.as_bytes(), JsonLimits::default())
                .unwrap_err()
                .to_string()
                .contains("unsupported Operation")
        );
    }

    #[test]
    fn preserves_configured_json_resource_limits() {
        let limits = JsonLimits {
            max_input_bytes: 4,
            ..JsonLimits::default()
        };
        let error = read_early_graph_project(FIXTURE.as_bytes(), limits).unwrap_err();
        assert!(error.to_string().contains("ResourceLimitExceeded"));
    }

    #[test]
    fn accepts_omitted_empty_graph_and_primitive_input_maps() {
        let input = FIXTURE.replace("\"inputs\": {},\n", "");
        let project = read_early_graph_project(input.as_bytes(), JsonLimits::default()).unwrap();
        assert_eq!(project.graphs.len(), 1);
        let graph = project.graphs.values().next().unwrap();
        assert!(graph.inputs.is_empty());
        let NodeDefinition::Primitive(node) = graph.nodes.values().next().unwrap() else {
            panic!("expected the parsed Sine Primitive");
        };
        assert!(node.inputs.is_empty());
    }

    #[test]
    fn rejects_graphs_over_the_early_node_limit_before_model_lowering() {
        let nodes = (0..=MAX_EARLY_GRAPH_NODES)
            .map(|index| {
                format!(
                    r#""n{index}":{{"kind":"primitive","op":"sine","parameters":{{"frequency_hz":{{"kind":"literal","value":440.0}},"frames":{{"kind":"literal","value":"1"}}}}}}"#
                )
            })
            .collect::<Vec<_>>()
            .join(",");
        let project = format!(
            r#"{{"format_version":1,"settings":{{"sample_rate":48000}},"graphs":{{"main":{{"nodes":{{{nodes}}},"outputs":{{"audio":{{"type":{{"kind":"audio"}},"source":{{"kind":"node_output","node":"n0","port":"audio"}}}}}}}}}}}}"#
        );
        let error =
            read_early_graph_project(project.as_bytes(), JsonLimits::default()).unwrap_err();
        assert!(error.to_string().contains("256 Node limit"));
    }
}
