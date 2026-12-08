//! Strict, intentionally small Project Format v1 reader for the early Graph
//! rendering slice. This is not the complete Project Reader.

use std::{collections::BTreeMap, fmt, str::FromStr};

use crate::{
    JsonLimits,
    json::{
        parser::{JsonParseError, parse_json},
        value::{JsonDocument, JsonMember, JsonNodeId, JsonValue},
    },
    model::{
        GraphDefinition, GraphId, LiteralValue, NodeId, NodeOutputRef, OperationId,
        OutputPortDefinition, OutputPortId, PortType, PrimitiveNodeDefinition, ProjectDefaults,
        ProjectMetadata, ProjectSettings, SignalBinding, StaticBinding, TypedLiteral,
    },
    parse_u64_decimal,
    types::{FiniteF64, LogicalId},
};

/// Temporary limit for the early Graph-rendering Project subset.
pub const MAX_EARLY_GRAPH_NODES: usize = 256;
const MAX_EARLY_MIX_INPUTS: usize = 256;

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
}

impl EarlyProjectReadError {
    fn new(path: &str, reason: impl fmt::Display) -> Self {
        Self {
            message: format!("{path}: {reason}"),
        }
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

fn parse_error(error: JsonParseError) -> EarlyProjectReadError {
    EarlyProjectReadError::new("JSON", format!("parse failed ({:?})", error.kind))
}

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
    let operation = string(
        document,
        required(document, id, "op", path)?,
        &format!("{path}.op"),
    )?;
    if !matches!(operation.as_str(), "sine" | "gain" | "mix_matrix") {
        return Err(EarlyProjectReadError::new(
            &format!("{path}.op"),
            format!("unsupported Operation `{operation}`"),
        ));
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
        )?;
        node.parameters.insert(parameter_id, literal);
    }
    match operation.as_str() {
        "sine" => {
            require_parameter(&node, "frequency_hz", path)?;
            require_parameter(&node, "frames", path)?;
        }
        "gain" => {}
        "mix_matrix" => require_parameter(&node, "matrix", path)?,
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
            if input.key != "audio" || operation == "sine" {
                return Err(EarlyProjectReadError::new(
                    &format!("{path}.inputs.{}", input.key),
                    format!("unsupported `{}` input for `{operation}`", input.key),
                ));
            }
            let input_id =
                parse_id::<crate::model::InputPortId>(&input.key, &format!("{path}.inputs key"))?;
            let binding = if operation == "mix_matrix" {
                let values = array(document, input.value, &format!("{path}.inputs.audio"))?;
                if values.len() > MAX_EARLY_MIX_INPUTS {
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
                crate::model::PrimitiveInputBinding::Single(read_node_output_binding(
                    document,
                    input.value,
                    &format!("{path}.inputs.audio"),
                )?)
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
) -> Result<StaticBinding, EarlyProjectReadError> {
    let allowed = match operation {
        "sine" => matches!(
            parameter,
            "frequency_hz" | "amplitude" | "frames" | "phase_cycles"
        ),
        "gain" => parameter == "gain",
        "mix_matrix" => parameter == "matrix",
        _ => false,
    };
    if !allowed {
        return Err(EarlyProjectReadError::new(
            path,
            format!("unsupported `{operation}` Parameter `{parameter}`"),
        ));
    }
    fields(document, id, path, &["kind", "value", "parameter"])?;
    let kind = string(
        document,
        required(document, id, "kind", path)?,
        &format!("{path}.kind"),
    )?;
    if kind != "literal" {
        return Err(EarlyProjectReadError::new(
            path,
            "only literal Parameters are supported; Graph Parameter references are outside the early Graph subset",
        ));
    }
    if optional(document, id, "parameter").is_some() {
        return Err(EarlyProjectReadError::new(
            path,
            "a literal Binding cannot contain `parameter`",
        ));
    }
    let value_id = required(document, id, "value", path)?;
    let value = match (operation, parameter) {
        ("sine", "frames") => {
            let text = string(document, value_id, &format!("{path}.value"))?;
            let frames = parse_u64_decimal(&text)
                .map_err(|e| EarlyProjectReadError::new(&format!("{path}.value"), e))?;
            TypedLiteral::FrameCount(frames)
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
        return Err(EarlyProjectReadError::new(
            path,
            "only `node_output` bindings are supported",
        ));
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
        EarlyProjectReadError::new(path, format!("required field `{key}` is missing"))
    })
}

fn optional(document: &JsonDocument<'_>, object: JsonNodeId, key: &str) -> Option<JsonNodeId> {
    document.member(object, key).map(|member| member.value)
}

fn fields(
    document: &JsonDocument<'_>,
    id: JsonNodeId,
    path: &str,
    allowed: &[&str],
) -> Result<(), EarlyProjectReadError> {
    for member in object(document, id, path)? {
        if !allowed.contains(&member.key.as_ref()) {
            return Err(EarlyProjectReadError::new(
                &format!("{path}.{}", member.key),
                "unsupported field",
            ));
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
        _ => Err(EarlyProjectReadError::new(path, "expected an object")),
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
        _ => Err(EarlyProjectReadError::new(path, "expected an array")),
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
        _ => Err(EarlyProjectReadError::new(path, "expected a string")),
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
        _ => Err(EarlyProjectReadError::new(
            path,
            "expected a u32 JSON integer",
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
        _ => Err(EarlyProjectReadError::new(
            path,
            "expected a finite JSON number",
        )),
    }
}

fn parse_id<T>(value: &str, path: &str) -> Result<T, EarlyProjectReadError>
where
    T: FromStr,
    T::Err: fmt::Display,
{
    LogicalId::validate(value).map_err(|e| EarlyProjectReadError::new(path, e))?;
    T::from_str(value).map_err(|e| EarlyProjectReadError::new(path, e))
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
