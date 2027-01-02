//! Strict parser for the independent Stem Manifest v1 artifact.
//! This format is not an Engine Project format.

use super::{
    parser::parse_json,
    value::{JsonDocument, JsonNodeId, JsonValue},
};
use crate::JsonLimits;

/// Validated subset of a completed Stem Manifest v1 used by the analysis CLI.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StemManifest {
    pub project_sha256: String,
    pub graph_id: String,
    pub pcm_encoding: String,
    pub stems: Vec<StemManifestRecord>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StemManifestRecord {
    pub id: String,
    pub node_id: String,
    pub port_id: String,
    pub file: String,
    pub wav_sha256: String,
    pub file_size_bytes: u64,
    pub sample_rate: u32,
    pub channels: usize,
    pub native_frames: u64,
    pub origin_frame: u64,
    pub start_frame: u64,
    pub end_frame: u64,
    pub output_frames: u64,
    pub pcm_out_of_range_count: u64,
}

/// Parse the strict fields required to validate and analyze Stem Manifest v1.
/// Unknown fields are rejected so misspelled provenance cannot be ignored.
pub fn parse_stem_manifest(input: &[u8], limits: JsonLimits) -> Result<StemManifest, String> {
    let document = parse_json(input, limits)
        .map_err(|error| format!("invalid Stem Manifest JSON: {}", error.diagnostic().message))?;
    let root = document.root();
    expect_object(&document, root, "Stem Manifest")?;
    check_fields(
        &document,
        root,
        &[
            "stem_manifest_version",
            "project_sha256",
            "request_sha256",
            "graph_id",
            "render_mode",
            "resource_profile",
            "pcm_encoding",
            "range",
            "stems",
            "resource_usage",
            "plugin_fuel",
            "evaluation",
            "reconstruction",
            "diagnostics",
            "constraints",
        ],
        "Stem Manifest",
    )?;
    let version = field(&document, root, "stem_manifest_version")
        .ok_or("Stem Manifest is missing stem_manifest_version")?;
    if unsigned(&document, version, "stem_manifest_version")? != 1 {
        return Err("unsupported Stem Manifest version (expected 1)".into());
    }
    let project_sha256 = text(
        &document,
        field(&document, root, "project_sha256")
            .ok_or("Stem Manifest is missing project_sha256")?,
        "project_sha256",
    )?;
    if project_sha256.len() != 64 || !project_sha256.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err("Stem Manifest project_sha256 must be a 64-character SHA-256".into());
    }
    let request_sha256 = text(
        &document,
        field(&document, root, "request_sha256")
            .ok_or("Stem Manifest is missing request_sha256")?,
        "request_sha256",
    )?;
    if request_sha256.len() != 64 || !request_sha256.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err("Stem Manifest request_sha256 must be a 64-character SHA-256".into());
    }
    let graph_id = text(
        &document,
        field(&document, root, "graph_id").ok_or("Stem Manifest is missing graph_id")?,
        "graph_id",
    )?;
    if graph_id.is_empty() {
        return Err("Stem Manifest graph_id must not be empty".into());
    }
    let pcm_encoding = text(
        &document,
        field(&document, root, "pcm_encoding").ok_or("Stem Manifest is missing pcm_encoding")?,
        "pcm_encoding",
    )?;
    if !matches!(pcm_encoding.as_str(), "pcm16" | "pcm24") {
        return Err("Stem Manifest pcm_encoding must be pcm16 or pcm24".into());
    }
    let render_mode = text(
        &document,
        field(&document, root, "render_mode").ok_or("Stem Manifest is missing render_mode")?,
        "render_mode",
    )?;
    if !matches!(render_mode.as_str(), "full" | "exact_range") {
        return Err("Stem Manifest render_mode must be full or exact_range".into());
    }
    let profile = text(
        &document,
        field(&document, root, "resource_profile")
            .ok_or("Stem Manifest is missing resource_profile")?,
        "resource_profile",
    )?;
    if !matches!(profile.as_str(), "standard" | "large") {
        return Err("Stem Manifest resource_profile must be standard or large".into());
    }
    for key in ["resource_usage", "evaluation", "reconstruction"] {
        let value =
            field(&document, root, key).ok_or_else(|| format!("Stem Manifest is missing {key}"))?;
        expect_object(&document, value, key)?;
    }
    if let Some(plugin_fuel) = field(&document, root, "plugin_fuel") {
        expect_object(&document, plugin_fuel, "plugin_fuel")?;
        let allowed = [
            "total_consumed",
            "guest_call_count",
            "process_call_count",
            "instance_count",
            "create_fuel",
            "process_fuel",
            "reset_fuel",
            "destroy_fuel",
            "allocation_fuel",
            "other_fuel",
            "engine_creation_nanoseconds",
            "module_compile_nanoseconds",
            "instance_initialization_nanoseconds",
            "engine_creation_count",
            "module_compile_count",
            "module_cache_hits",
            "module_cache_misses",
            "module_cache_evictions",
            "module_cache_entries",
            "module_cache_bytes",
        ];
        let members = match &document
            .node(plugin_fuel)
            .ok_or("invalid plugin_fuel object")?
            .value
        {
            JsonValue::Object(members) => members,
            _ => unreachable!("expect_object checked plugin_fuel"),
        };
        for member in members {
            if !allowed.contains(&member.key.as_ref()) {
                return Err(format!("unknown plugin_fuel field `{}`", member.key));
            }
        }
        for key in allowed {
            if let Some(value) = field(&document, plugin_fuel, key) {
                unsigned(&document, value, &format!("plugin_fuel.{key}"))?;
            } else if !matches!(
                key,
                "reset_fuel"
                    | "engine_creation_count"
                    | "module_compile_count"
                    | "module_cache_hits"
                    | "module_cache_misses"
                    | "module_cache_evictions"
                    | "module_cache_entries"
                    | "module_cache_bytes"
            ) {
                return Err(format!("plugin_fuel is missing `{key}`"));
            }
        }
    }
    for key in ["diagnostics", "constraints"] {
        let value =
            field(&document, root, key).ok_or_else(|| format!("Stem Manifest is missing {key}"))?;
        if !matches!(
            document.node(value).map(|node| &node.value),
            Some(JsonValue::Array(_))
        ) {
            return Err(format!("Stem Manifest {key} must be an array"));
        }
    }
    let stems_id = field(&document, root, "stems").ok_or("Stem Manifest is missing stems")?;
    let JsonValue::Array(entries) = &document.node(stems_id).ok_or("invalid stems array")?.value
    else {
        return Err("Stem Manifest stems must be an array".into());
    };
    if entries.is_empty() || entries.len() > 32 {
        return Err("Stem Manifest must contain 1..=32 stems".into());
    }
    let mut stems = Vec::with_capacity(entries.len());
    let mut ids = std::collections::BTreeSet::new();
    for (index, entry) in entries.iter().enumerate() {
        let name = format!("stems[{index}]");
        expect_object(&document, *entry, &name)?;
        check_fields(
            &document,
            *entry,
            &[
                "id",
                "kind",
                "node_id",
                "port_id",
                "node_kind",
                "operation_id",
                "file",
                "wav_sha256",
                "file_size_bytes",
                "sample_rate",
                "channels",
                "native_frames",
                "origin_frame",
                "start_frame",
                "end_frame",
                "output_frames",
                "internal_sample_peak",
                "pcm_out_of_range_count",
                "statistics",
            ],
            &name,
        )?;
        let get_text = |key: &str| -> Result<String, String> {
            text(
                &document,
                field(&document, *entry, key).ok_or_else(|| format!("{name} is missing {key}"))?,
                key,
            )
        };
        let get_u64 = |key: &str| -> Result<u64, String> {
            unsigned(
                &document,
                field(&document, *entry, key).ok_or_else(|| format!("{name} is missing {key}"))?,
                key,
            )
        };
        if get_text("kind")? != "node_tap" {
            return Err(format!("{name}.kind must be node_tap"));
        }
        let id = get_text("id")?;
        if id.is_empty()
            || id.len() > 64
            || !id.is_ascii()
            || !id
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
            || !ids.insert(id.clone())
        {
            return Err(format!(
                "Stem Manifest has an invalid or duplicate Stem ID `{id}`"
            ));
        }
        if get_text("node_id")?.is_empty() || get_text("port_id")?.is_empty() {
            return Err(format!("{name} node_id and port_id must not be empty"));
        }
        let hash = get_text("wav_sha256")?;
        if hash.len() != 64 || !hash.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err(format!("{name}.wav_sha256 must be a 64-character SHA-256"));
        }
        let sample_rate = u32::try_from(get_u64("sample_rate")?)
            .map_err(|_| format!("{name}.sample_rate exceeds u32"))?;
        let channels = usize::try_from(get_u64("channels")?)
            .map_err(|_| format!("{name}.channels exceeds usize"))?;
        let native_frames = get_u64("native_frames")?;
        let origin_frame = get_u64("origin_frame")?;
        let start_frame = get_u64("start_frame")?;
        let end_frame = get_u64("end_frame")?;
        let output_frames = get_u64("output_frames")?;
        if sample_rate == 0
            || channels == 0
            || start_frame > end_frame
            || end_frame > native_frames
            || end_frame - start_frame != output_frames
        {
            return Err(format!(
                "{name} has inconsistent audio shape or frame range"
            ));
        }
        stems.push(StemManifestRecord {
            id,
            node_id: get_text("node_id")?,
            port_id: get_text("port_id")?,
            file: get_text("file")?,
            wav_sha256: hash,
            file_size_bytes: get_u64("file_size_bytes")?,
            sample_rate,
            channels,
            native_frames,
            origin_frame,
            start_frame,
            end_frame,
            output_frames,
            pcm_out_of_range_count: get_u64("pcm_out_of_range_count")?,
        });
    }
    Ok(StemManifest {
        project_sha256,
        graph_id,
        pcm_encoding,
        stems,
    })
}

fn field(document: &JsonDocument<'_>, object: JsonNodeId, key: &str) -> Option<JsonNodeId> {
    document.member(object, key).map(|member| member.value)
}
fn expect_object(document: &JsonDocument<'_>, id: JsonNodeId, name: &str) -> Result<(), String> {
    if matches!(
        document.node(id).map(|node| &node.value),
        Some(JsonValue::Object(_))
    ) {
        Ok(())
    } else {
        Err(format!("{name} must be an object"))
    }
}
fn check_fields(
    document: &JsonDocument<'_>,
    id: JsonNodeId,
    allowed: &[&str],
    name: &str,
) -> Result<(), String> {
    let JsonValue::Object(members) = &document.node(id).ok_or("invalid object")?.value else {
        return Err(format!("{name} must be an object"));
    };
    for member in members {
        if !allowed.contains(&member.key.as_ref()) {
            return Err(format!("unknown {name} field `{}`", member.key));
        }
    }
    Ok(())
}
fn text(document: &JsonDocument<'_>, id: JsonNodeId, name: &str) -> Result<String, String> {
    match &document.node(id).ok_or("invalid value")?.value {
        JsonValue::String(value) => Ok(value.to_string()),
        _ => Err(format!("{name} must be a string")),
    }
}
fn unsigned(document: &JsonDocument<'_>, id: JsonNodeId, name: &str) -> Result<u64, String> {
    match &document.node(id).ok_or("invalid value")?.value {
        JsonValue::Number(value) => value
            .as_str()
            .parse::<u64>()
            .map_err(|_| format!("{name} must be an unsigned integer")),
        _ => Err(format!("{name} must be an integer")),
    }
}
