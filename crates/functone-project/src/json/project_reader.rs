//! Strict, intentionally small Project Format v1 reader for the first Graph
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

/// The Project fields retained by the first Graph-rendering reader.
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

/// Reads the supported Project Format v1 subset for one Sine Graph.
///
/// The standard bounded JSON parser is reused, including UTF-8, duplicate-key,
/// syntax and resource-limit checks. The accepted execution subset contains
/// one Graph with one `sine` Primitive, no Graph Parameters or Inputs, and one
/// Audio Output sourced from that Primitive. Other root maps may be omitted or
/// empty. Metadata and defaults are retained. Unsupported nonempty maps,
/// fields, Nodes, Bindings, or Parameters return an error.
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

    let graphs_id = optional(document, root, "graphs")
        .ok_or_else(|| EarlyProjectReadError::new("$.graphs", "a Sine Graph is required"))?;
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
    if nodes.len() != 1 {
        return Err(EarlyProjectReadError::new(
            &format!("{path}.nodes"),
            "the early renderer requires exactly one Node",
        ));
    }
    let node_member = &nodes[0];
    let node_id = parse_id::<NodeId>(&node_member.key, &format!("{path}.nodes key"))?;
    let node = read_sine_node(
        document,
        node_member.value,
        &format!("{path}.nodes.{}", node_member.key),
    )?;

    let outputs_id = required(document, id, "outputs", path)?;
    let outputs = object(document, outputs_id, &format!("{path}.outputs"))?;
    if outputs.len() != 1 {
        return Err(EarlyProjectReadError::new(
            &format!("{path}.outputs"),
            "the early renderer requires exactly one Graph Output",
        ));
    }
    let output_member = &outputs[0];
    let output_id = parse_id::<OutputPortId>(&output_member.key, &format!("{path}.outputs key"))?;
    let output = read_audio_output(
        document,
        output_member.value,
        &format!("{path}.outputs.{}", output_member.key),
    )?;
    let SignalBinding::NodeOutput(source) = output.source.as_ref().ok_or_else(|| {
        EarlyProjectReadError::new(
            &format!("{path}.outputs.{}.source", output_member.key),
            "source is required for rendering",
        )
    })?
    else {
        return Err(EarlyProjectReadError::new(
            &format!("{path}.outputs.{}.source", output_member.key),
            "only a node_output source is supported",
        ));
    };
    if source.node != node_id || source.port.as_str() != "audio" {
        return Err(EarlyProjectReadError::new(
            &format!("{path}.outputs.{}.source", output_member.key),
            "source must reference the sole Sine Node's `audio` Output",
        ));
    }

    let mut graph = GraphDefinition::new();
    graph.name = name;
    graph.description = description;
    graph.nodes.insert(node_id, node.into());
    graph.outputs.insert(output_id, output);
    Ok(graph)
}

fn read_sine_node(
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
    if operation != "sine" {
        return Err(EarlyProjectReadError::new(
            &format!("{path}.op"),
            format!("unsupported Operation `{operation}`"),
        ));
    }
    let operation = parse_id::<OperationId>("sine", &format!("{path}.op"))?;
    let mut node = PrimitiveNodeDefinition::new(operation);
    node.name = optional(document, id, "name")
        .map(|v| string(document, v, &format!("{path}.name")))
        .transpose()?;
    node.description = optional(document, id, "description")
        .map(|v| string(document, v, &format!("{path}.description")))
        .transpose()?;
    let parameters_id = required(document, id, "parameters", path)?;
    let parameters = object(document, parameters_id, &format!("{path}.parameters"))?;
    for parameter in parameters {
        let parameter_id = parse_id::<crate::model::ParameterId>(
            &parameter.key,
            &format!("{path}.parameters key"),
        )?;
        let value_path = format!("{path}.parameters.{}", parameter.key);
        let literal = read_sine_parameter(document, parameter.value, &value_path, &parameter.key)?;
        node.parameters.insert(parameter_id, literal);
    }
    if !node.parameters.contains_key("frequency_hz") {
        return Err(EarlyProjectReadError::new(
            &format!("{path}.parameters.frequency_hz"),
            "required Sine Parameter is missing",
        ));
    }
    if !node.parameters.contains_key("frames") {
        return Err(EarlyProjectReadError::new(
            &format!("{path}.parameters.frames"),
            "required Sine Parameter is missing",
        ));
    }
    if let Some(inputs_id) = optional(document, id, "inputs") {
        require_empty_object(document, inputs_id, &format!("{path}.inputs"))?;
    }
    Ok(node)
}

fn read_sine_parameter(
    document: &JsonDocument<'_>,
    id: JsonNodeId,
    path: &str,
    parameter: &str,
) -> Result<StaticBinding, EarlyProjectReadError> {
    if !matches!(
        parameter,
        "frequency_hz" | "amplitude" | "frames" | "phase_cycles"
    ) {
        return Err(EarlyProjectReadError::new(
            path,
            format!("unsupported Sine Parameter `{parameter}`"),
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
            "only literal Sine Parameters are supported; Graph Parameter references are not in the E1 subset",
        ));
    }
    if optional(document, id, "parameter").is_some() {
        return Err(EarlyProjectReadError::new(
            path,
            "a literal Binding cannot contain `parameter`",
        ));
    }
    let value_id = required(document, id, "value", path)?;
    let value = match parameter {
        "frames" => {
            let text = string(document, value_id, &format!("{path}.value"))?;
            let frames = parse_u64_decimal(&text)
                .map_err(|e| EarlyProjectReadError::new(&format!("{path}.value"), e))?;
            TypedLiteral::FrameCount(frames)
        }
        _ => TypedLiteral::F64(f64_number(document, value_id, &format!("{path}.value"))?),
    };
    Ok(StaticBinding::Literal(LiteralValue::Typed(value)))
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
            "nonempty content is outside the early Sine Graph subset",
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
        let unsupported = FIXTURE.replace("\"op\": \"sine\"", "\"op\": \"gain\"");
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
}
