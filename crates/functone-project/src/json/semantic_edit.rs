//! Bounded semantic edits for the native Early CLI Project subset.

use super::{
    parser::parse_json,
    value::{JsonDocument, JsonNodeId, JsonValue},
};
use crate::{JsonLimits, Rational, parse_rational};

#[derive(Clone, Debug, PartialEq)]
pub enum EarlyProjectEdit {
    TransposeNotes {
        sequence_id: String,
        note_ids: Option<Vec<String>>,
        semitones: i64,
    },
    ScaleNoteAmplitude {
        sequence_id: String,
        note_ids: Option<Vec<String>>,
        factor: f64,
    },
    SetNotePan {
        sequence_id: String,
        note_ids: Option<Vec<String>>,
        pan: f64,
    },
    SetNoteReleaseFrames {
        sequence_id: String,
        note_ids: Option<Vec<String>>,
        release_frames: u64,
    },
    SetNoteAttackFrames {
        sequence_id: String,
        note_ids: Option<Vec<String>>,
        attack_frames: u64,
    },
    ShiftNotes {
        sequence_id: String,
        note_ids: Option<Vec<String>>,
        beats: Rational,
    },
    CloneSequence {
        sequence_id: String,
        new_sequence_id: String,
    },
    DetachInstance {
        parent_sequence_id: String,
        instance_id: String,
        new_sequence_id: String,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct EarlyProjectEditRequest {
    pub input_sha256: Option<String>,
    pub operations: Vec<EarlyProjectEdit>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EarlyProjectEditResult {
    pub action: String,
    pub target: String,
    pub selected_notes: usize,
    pub changed_notes: usize,
    pub note_ids: Vec<String>,
    pub generated_id: Option<String>,
}

/// A bounded CLI request for observing several top-level Audio Node Outputs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EarlyStemRequest {
    pub graph_id: String,
    pub stems: Vec<EarlyStemSelection>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EarlyStemSelection {
    pub id: String,
    pub node_id: String,
    pub port_id: String,
}

/// Validated subset of a completed Stem Manifest v1 used by the analysis CLI.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EarlyStemManifest {
    pub project_sha256: String,
    pub graph_id: String,
    pub pcm_encoding: String,
    pub stems: Vec<EarlyStemManifestRecord>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EarlyStemManifestRecord {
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
pub fn parse_early_stem_manifest(
    input: &[u8],
    limits: JsonLimits,
) -> Result<EarlyStemManifest, String> {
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
        stems.push(EarlyStemManifestRecord {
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
    Ok(EarlyStemManifest {
        project_sha256,
        graph_id,
        pcm_encoding,
        stems,
    })
}

/// Parse the strict Version 1 multi-output request. The Project format remains
/// independent; unknown request fields and duplicate JSON keys are rejected.
pub fn parse_early_stem_request(
    input: &[u8],
    limits: JsonLimits,
) -> Result<EarlyStemRequest, String> {
    let document = parse_json(input, limits)
        .map_err(|error| format!("invalid Stem Request JSON: {}", error.diagnostic().message))?;
    let root = document.root();
    expect_object(&document, root, "Stem Request")?;
    check_fields(
        &document,
        root,
        &["stem_request_version", "graph_id", "stems"],
        "Stem Request",
    )?;
    let version = field(&document, root, "stem_request_version")
        .ok_or("Stem Request is missing stem_request_version")?;
    if unsigned(&document, version, "stem_request_version")? != 1 {
        return Err("unsupported Stem Request version (expected 1)".into());
    }
    let graph_id = text(
        &document,
        field(&document, root, "graph_id").ok_or("Stem Request is missing graph_id")?,
        "graph_id",
    )?;
    let stems_id = field(&document, root, "stems").ok_or("Stem Request is missing stems")?;
    let JsonValue::Array(entries) = &document.node(stems_id).ok_or("invalid stems array")?.value
    else {
        return Err("stems must be an array".into());
    };
    if entries.is_empty() {
        return Err("stems must not be empty".into());
    }
    if entries.len() > 32 {
        return Err("Resource limit exceeded: stems requires 33 (limit 32)".into());
    }
    let mut stems = Vec::with_capacity(entries.len());
    for (index, entry) in entries.iter().enumerate() {
        expect_object(&document, *entry, &format!("stems[{index}]"))?;
        check_fields(
            &document,
            *entry,
            &["id", "node_id", "port_id"],
            &format!("stems[{index}]"),
        )?;
        stems.push(EarlyStemSelection {
            id: text(
                &document,
                field(&document, *entry, "id")
                    .ok_or_else(|| format!("stems[{index}] is missing id"))?,
                "stem id",
            )?,
            node_id: text(
                &document,
                field(&document, *entry, "node_id")
                    .ok_or_else(|| format!("stems[{index}] is missing node_id"))?,
                "node_id",
            )?,
            port_id: text(
                &document,
                field(&document, *entry, "port_id")
                    .ok_or_else(|| format!("stems[{index}] is missing port_id"))?,
                "port_id",
            )?,
        });
    }
    Ok(EarlyStemRequest { graph_id, stems })
}

/// Parse the deliberately small, versioned semantic Edit Request.
pub fn parse_early_project_edit_request(
    input: &[u8],
    limits: JsonLimits,
) -> Result<EarlyProjectEditRequest, String> {
    let document = parse_json(input, limits)
        .map_err(|error| format!("invalid Edit Request JSON: {}", error.diagnostic().message))?;
    let root = document.root();
    expect_object(&document, root, "Edit Request")?;
    check_fields(
        &document,
        root,
        &["edit_version", "input_sha256", "operations"],
        "Edit Request",
    )?;
    let version =
        field(&document, root, "edit_version").ok_or("Edit Request is missing edit_version")?;
    if unsigned(&document, version, "edit_version")? != 1 {
        return Err("unsupported Edit Request version (expected 1)".into());
    }
    let input_sha256 = field(&document, root, "input_sha256")
        .map(|id| text(&document, id, "input_sha256"))
        .transpose()?;
    if input_sha256
        .as_ref()
        .is_some_and(|hash| hash.len() != 64 || !hash.bytes().all(|byte| byte.is_ascii_hexdigit()))
    {
        return Err("input_sha256 must be a 64-character hexadecimal SHA-256".into());
    }
    let operations_id =
        field(&document, root, "operations").ok_or("Edit Request is missing operations")?;
    let JsonValue::Array(operation_ids) = &document
        .node(operations_id)
        .ok_or("invalid operations")?
        .value
    else {
        return Err("operations must be an array".into());
    };
    if operation_ids.is_empty() || operation_ids.len() > 256 {
        return Err("operations must contain between 1 and 256 entries".into());
    }
    let mut operations = Vec::with_capacity(operation_ids.len());
    for (index, id) in operation_ids.iter().enumerate() {
        operations.push(parse_operation(&document, *id, index)?);
    }
    Ok(EarlyProjectEditRequest {
        input_sha256,
        operations,
    })
}

/// Apply operations sequentially using source-span replacements. Untouched JSON
/// tokens and values are copied byte-for-byte from the current candidate.
pub fn apply_early_project_edits(
    input: &[u8],
    request: &EarlyProjectEditRequest,
    limits: JsonLimits,
    divisions: Option<u32>,
) -> Result<(Vec<u8>, Vec<EarlyProjectEditResult>), String> {
    let mut candidate = std::str::from_utf8(input)
        .map_err(|_| "Project JSON is not UTF-8")?
        .to_owned();
    let mut results = Vec::with_capacity(request.operations.len());
    for operation in &request.operations {
        let document = parse_json(candidate.as_bytes(), limits).map_err(|error| {
            format!(
                "cannot edit invalid Project JSON: {}",
                error.diagnostic().message
            )
        })?;
        let mut patches = Vec::new();
        let result = match operation {
            EarlyProjectEdit::TransposeNotes {
                sequence_id,
                note_ids,
                semitones,
            } => {
                if divisions != Some(12) {
                    return Err(
                        "transpose_notes requires an equal-division 12-tone Project Tuning".into(),
                    );
                }
                let selected = selected_note_members(&document, sequence_id, note_ids.as_deref())?;
                for (note_object, note_id) in &selected {
                    let pitch_id = field(&document, *note_object, "pitch")
                        .ok_or_else(|| format!("Note `{note_id}` is missing pitch"))?;
                    let pitch_kind = text(
                        &document,
                        field(&document, pitch_id, "kind").ok_or("Pitch is missing kind")?,
                        "pitch.kind",
                    )?;
                    if pitch_kind == "gm_percussion" {
                        return Err(format!(
                            "Note `{note_id}` is GM Percussion and cannot be transposed as a melodic pitch"
                        ));
                    }
                    if pitch_kind != "degree" {
                        return Err(format!(
                            "Note `{note_id}` uses `{pitch_kind}` Pitch; transpose_notes supports degree Pitch only"
                        ));
                    }
                    let value_id = field(&document, pitch_id, "value")
                        .ok_or("degree Pitch is missing value")?;
                    let old = text(&document, value_id, "pitch.value")?
                        .parse::<i64>()
                        .map_err(|_| "degree Pitch value must be a signed 64-bit decimal string")?;
                    let new = old
                        .checked_add(*semitones)
                        .ok_or("transpose_notes overflows the signed degree range")?;
                    replace_node(
                        &document,
                        value_id,
                        json_string(&new.to_string()),
                        &mut patches,
                    )?;
                }
                EarlyProjectEditResult {
                    action: "transpose_notes".into(),
                    target: sequence_id.clone(),
                    selected_notes: selected.len(),
                    changed_notes: selected.len(),
                    note_ids: selected.iter().map(|(_, id)| id.clone()).collect(),
                    generated_id: None,
                }
            }
            EarlyProjectEdit::ScaleNoteAmplitude {
                sequence_id,
                note_ids,
                factor,
            } => {
                if !factor.is_finite() || *factor < 0.0 {
                    return Err("scale_note_amplitude factor must be finite and nonnegative".into());
                }
                let selected = selected_note_members(&document, sequence_id, note_ids.as_deref())?;
                for (note_object, note_id) in &selected {
                    let value_id = field(&document, *note_object, "amplitude").ok_or_else(|| format!("Note `{note_id}` inherits amplitude; explicit materialization is not supported"))?;
                    let old = number_f64(&document, value_id, "Note amplitude")?;
                    let new = old * factor;
                    if !new.is_finite() || !(0.0..=1.0).contains(&new) {
                        return Err(format!(
                            "scaled amplitude for Note `{note_id}` is outside [0, 1]"
                        ));
                    }
                    replace_node(&document, value_id, new.to_string(), &mut patches)?;
                }
                EarlyProjectEditResult {
                    action: "scale_note_amplitude".into(),
                    target: sequence_id.clone(),
                    selected_notes: selected.len(),
                    changed_notes: selected.len(),
                    note_ids: selected.iter().map(|(_, id)| id.clone()).collect(),
                    generated_id: None,
                }
            }
            EarlyProjectEdit::SetNotePan {
                sequence_id,
                note_ids,
                pan,
            } => {
                if !pan.is_finite() || !(-1.0..=1.0).contains(pan) {
                    return Err("set_note_pan pan must be finite and in [-1, 1]".into());
                }
                let selected = selected_note_members(&document, sequence_id, note_ids.as_deref())?;
                for (note_object, _) in &selected {
                    set_object_field(
                        &document,
                        *note_object,
                        "pan",
                        pan.to_string(),
                        &mut patches,
                    )?;
                }
                EarlyProjectEditResult {
                    action: "set_note_pan".into(),
                    target: sequence_id.clone(),
                    selected_notes: selected.len(),
                    changed_notes: selected.len(),
                    note_ids: selected.iter().map(|(_, id)| id.clone()).collect(),
                    generated_id: None,
                }
            }
            EarlyProjectEdit::SetNoteReleaseFrames {
                sequence_id,
                note_ids,
                release_frames,
            } => {
                if *release_frames == 0 {
                    return Err("set_note_release_frames release_frames must be positive".into());
                }
                let selected = selected_note_members(&document, sequence_id, note_ids.as_deref())?;
                for (note_object, _) in &selected {
                    set_object_field(
                        &document,
                        *note_object,
                        "release_frames",
                        json_string(&release_frames.to_string()),
                        &mut patches,
                    )?;
                }
                EarlyProjectEditResult {
                    action: "set_note_release_frames".into(),
                    target: sequence_id.clone(),
                    selected_notes: selected.len(),
                    changed_notes: selected.len(),
                    note_ids: selected.iter().map(|(_, id)| id.clone()).collect(),
                    generated_id: None,
                }
            }
            EarlyProjectEdit::SetNoteAttackFrames {
                sequence_id,
                note_ids,
                attack_frames,
            } => {
                if *attack_frames == 0 {
                    return Err("set_note_attack_frames attack_frames must be positive".into());
                }
                let selected = selected_note_members(&document, sequence_id, note_ids.as_deref())?;
                for (note_object, _) in &selected {
                    set_object_field(
                        &document,
                        *note_object,
                        "attack_frames",
                        json_string(&attack_frames.to_string()),
                        &mut patches,
                    )?;
                }
                EarlyProjectEditResult {
                    action: "set_note_attack_frames".into(),
                    target: sequence_id.clone(),
                    selected_notes: selected.len(),
                    changed_notes: selected.len(),
                    note_ids: selected.iter().map(|(_, id)| id.clone()).collect(),
                    generated_id: None,
                }
            }
            EarlyProjectEdit::ShiftNotes {
                sequence_id,
                note_ids,
                beats,
            } => {
                let selected = selected_note_members(&document, sequence_id, note_ids.as_deref())?;
                for (note_object, note_id) in &selected {
                    let start_id = field(&document, *note_object, "start")
                        .ok_or_else(|| format!("Note `{note_id}` is missing start"))?;
                    let old_text = text(&document, start_id, "Note start")?;
                    let old = parse_rational(&old_text).map_err(|error| {
                        format!("Note `{note_id}` has invalid Rational start: {error}")
                    })?;
                    let new = old.checked_add(*beats).map_err(|_| {
                        format!("shift_notes overflows the start of Note `{note_id}`")
                    })?;
                    let encoded = format!("{}/{}", new.numerator(), new.denominator());
                    replace_node(&document, start_id, json_string(&encoded), &mut patches)?;
                }
                EarlyProjectEditResult {
                    action: "shift_notes".into(),
                    target: sequence_id.clone(),
                    selected_notes: selected.len(),
                    changed_notes: selected.len(),
                    note_ids: selected.iter().map(|(_, id)| id.clone()).collect(),
                    generated_id: None,
                }
            }
            EarlyProjectEdit::CloneSequence {
                sequence_id,
                new_sequence_id,
            } => {
                let sequence_id_node = find_definition(&document, "sequences", sequence_id)?
                    .ok_or_else(|| format!("unknown Sequence `{sequence_id}`"))?;
                if find_definition(&document, "sequences", new_sequence_id)?.is_some() {
                    return Err(format!("Sequence ID `{new_sequence_id}` already exists"));
                }
                insert_map_member(
                    &document,
                    "sequences",
                    new_sequence_id,
                    sequence_id_node,
                    &mut patches,
                )?;
                EarlyProjectEditResult {
                    action: "clone_sequence".into(),
                    target: sequence_id.clone(),
                    selected_notes: 0,
                    changed_notes: 0,
                    note_ids: Vec::new(),
                    generated_id: Some(new_sequence_id.clone()),
                }
            }
            EarlyProjectEdit::DetachInstance {
                parent_sequence_id,
                instance_id,
                new_sequence_id,
            } => {
                let (parent_id, instance) =
                    find_instance(&document, parent_sequence_id, instance_id)?;
                let child_id = text(
                    &document,
                    field(&document, instance, "sequence")
                        .ok_or("Sequence Instance is missing sequence")?,
                    "instance.sequence",
                )?;
                let child_node =
                    find_definition(&document, "sequences", &child_id)?.ok_or_else(|| {
                        format!("Sequence Instance references missing Sequence `{child_id}`")
                    })?;
                if find_definition(&document, "sequences", new_sequence_id)?.is_some() {
                    return Err(format!("Sequence ID `{new_sequence_id}` already exists"));
                }
                if sequence_incoming_reference_count(&document, parent_sequence_id)? != 1 {
                    return Err(format!(
                        "cannot detach Instance `{instance_id}` because parent Sequence `{parent_sequence_id}` is shared; clone and rewire its unique use first"
                    ));
                }
                insert_map_member(
                    &document,
                    "sequences",
                    new_sequence_id,
                    child_node,
                    &mut patches,
                )?;
                let child_ref = field(&document, instance, "sequence")
                    .ok_or("Sequence Instance is missing sequence")?;
                replace_node(
                    &document,
                    child_ref,
                    json_string(new_sequence_id),
                    &mut patches,
                )?;
                EarlyProjectEditResult {
                    action: "detach_instance".into(),
                    target: format!("{parent_id}/{instance_id}"),
                    selected_notes: 0,
                    changed_notes: 0,
                    note_ids: Vec::new(),
                    generated_id: Some(new_sequence_id.clone()),
                }
            }
        };
        candidate = apply_patches(&candidate, patches)?;
        results.push(result);
    }
    Ok((candidate.into_bytes(), results))
}

fn parse_operation(
    document: &JsonDocument<'_>,
    id: JsonNodeId,
    index: usize,
) -> Result<EarlyProjectEdit, String> {
    expect_object(document, id, "Edit operation")?;
    let action = text(
        document,
        field(document, id, "action")
            .ok_or_else(|| format!("operations[{index}] is missing action"))?,
        "action",
    )?;
    match action.as_str() {
        "transpose_notes"
        | "scale_note_amplitude"
        | "set_note_pan"
        | "set_note_attack_frames"
        | "set_note_release_frames"
        | "shift_notes" => {
            check_fields(
                document,
                id,
                &[
                    "action",
                    "selection",
                    if action == "transpose_notes" {
                        "semitones"
                    } else if action == "scale_note_amplitude" {
                        "factor"
                    } else if action == "set_note_pan" {
                        "pan"
                    } else if action == "set_note_release_frames" {
                        "release_frames"
                    } else if action == "set_note_attack_frames" {
                        "attack_frames"
                    } else {
                        "beats"
                    },
                ],
                "edit operation",
            )?;
            let selection_id =
                field(document, id, "selection").ok_or("note edit requires selection")?;
            expect_object(document, selection_id, "selection")?;
            check_fields(
                document,
                selection_id,
                &["kind", "sequence_id", "note_ids"],
                "selection",
            )?;
            let kind = field(document, selection_id, "kind")
                .map(|id| text(document, id, "selection.kind"))
                .transpose()?
                .unwrap_or_else(|| "definition".into());
            if kind != "definition" {
                return Err(
                    "Occurrence edits are not supported; selection.kind must be `definition`"
                        .into(),
                );
            }
            let sequence_id = text(
                document,
                field(document, selection_id, "sequence_id")
                    .ok_or("selection is missing sequence_id")?,
                "selection.sequence_id",
            )?;
            let note_ids = field(document, selection_id, "note_ids")
                .map(|id| string_array(document, id, "selection.note_ids"))
                .transpose()?;
            if let Some(ids) = &note_ids {
                let mut unique = std::collections::BTreeSet::new();
                if ids.iter().any(|id| !unique.insert(id)) {
                    return Err("note_ids must not contain duplicates".into());
                }
            }
            let arg = if action == "transpose_notes" {
                "semitones"
            } else if action == "scale_note_amplitude" {
                "factor"
            } else if action == "set_note_pan" {
                "pan"
            } else if action == "set_note_release_frames" {
                "release_frames"
            } else if action == "set_note_attack_frames" {
                "attack_frames"
            } else {
                "beats"
            };
            let value_id =
                field(document, id, arg).ok_or_else(|| format!("{action} is missing {arg}"))?;
            match action.as_str() {
                "transpose_notes" => Ok(EarlyProjectEdit::TransposeNotes {
                    sequence_id,
                    note_ids,
                    semitones: signed(document, value_id, arg)?,
                }),
                "scale_note_amplitude" => Ok(EarlyProjectEdit::ScaleNoteAmplitude {
                    sequence_id,
                    note_ids,
                    factor: number_f64(document, value_id, arg)?,
                }),
                "set_note_pan" => Ok(EarlyProjectEdit::SetNotePan {
                    sequence_id,
                    note_ids,
                    pan: number_f64(document, value_id, arg)?,
                }),
                "set_note_release_frames" => {
                    let release_frames = text(document, value_id, arg)?
                        .parse::<u64>()
                        .map_err(|_| "release_frames must be a positive u64 decimal string")?;
                    if release_frames == 0 {
                        return Err("release_frames must be positive".into());
                    }
                    Ok(EarlyProjectEdit::SetNoteReleaseFrames {
                        sequence_id,
                        note_ids,
                        release_frames,
                    })
                }
                "set_note_attack_frames" => {
                    let attack_frames = text(document, value_id, arg)?
                        .parse::<u64>()
                        .map_err(|_| "attack_frames must be a positive u64 decimal string")?;
                    if attack_frames == 0 {
                        return Err("attack_frames must be positive".into());
                    }
                    Ok(EarlyProjectEdit::SetNoteAttackFrames {
                        sequence_id,
                        note_ids,
                        attack_frames,
                    })
                }
                _ => Ok(EarlyProjectEdit::ShiftNotes {
                    sequence_id,
                    note_ids,
                    beats: parse_rational(&text(document, value_id, arg)?)
                        .map_err(|error| format!("beats must be a Rational string: {error}"))?,
                }),
            }
        }
        "clone_sequence" => {
            check_fields(
                document,
                id,
                &["action", "sequence_id", "new_sequence_id"],
                "clone_sequence",
            )?;
            Ok(EarlyProjectEdit::CloneSequence {
                sequence_id: text(
                    document,
                    field(document, id, "sequence_id")
                        .ok_or("clone_sequence is missing sequence_id")?,
                    "sequence_id",
                )?,
                new_sequence_id: text(
                    document,
                    field(document, id, "new_sequence_id")
                        .ok_or("clone_sequence is missing new_sequence_id")?,
                    "new_sequence_id",
                )?,
            })
        }
        "detach_instance" => {
            check_fields(
                document,
                id,
                &[
                    "action",
                    "parent_sequence_id",
                    "instance_id",
                    "new_sequence_id",
                ],
                "detach_instance",
            )?;
            Ok(EarlyProjectEdit::DetachInstance {
                parent_sequence_id: text(
                    document,
                    field(document, id, "parent_sequence_id")
                        .ok_or("detach_instance is missing parent_sequence_id")?,
                    "parent_sequence_id",
                )?,
                instance_id: text(
                    document,
                    field(document, id, "instance_id")
                        .ok_or("detach_instance is missing instance_id")?,
                    "instance_id",
                )?,
                new_sequence_id: text(
                    document,
                    field(document, id, "new_sequence_id")
                        .ok_or("detach_instance is missing new_sequence_id")?,
                    "new_sequence_id",
                )?,
            })
        }
        other => Err(format!("unknown edit action `{other}`")),
    }
}

fn selected_note_members(
    document: &JsonDocument<'_>,
    sequence_id: &str,
    note_ids: Option<&[String]>,
) -> Result<Vec<(JsonNodeId, String)>, String> {
    let sequence = find_definition(document, "sequences", sequence_id)?
        .ok_or_else(|| format!("unknown Sequence `{sequence_id}`"))?;
    let notes_id = field(document, sequence, "notes")
        .ok_or_else(|| format!("Sequence `{sequence_id}` has no notes array"))?;
    let JsonValue::Array(notes) = &document.node(notes_id).ok_or("invalid notes")?.value else {
        return Err("Sequence notes must be an array".into());
    };
    if note_ids.is_some_and(|ids| ids.is_empty()) {
        return Err("note_ids must not be empty; omit it to select every Note".into());
    }
    let mut selected = Vec::new();
    let mut found = std::collections::BTreeSet::new();
    for note in notes {
        let id = field(document, *note, "id").ok_or("Note is missing id")?;
        let note_id = text(document, id, "note.id")?;
        if note_ids.is_none_or(|ids| ids.iter().any(|candidate| candidate == &note_id)) {
            selected.push((*note, note_id.clone()));
            found.insert(note_id);
        }
    }
    if let Some(ids) = note_ids {
        let missing = ids
            .iter()
            .filter(|id| !found.contains(*id))
            .cloned()
            .collect::<Vec<_>>();
        if !missing.is_empty() {
            return Err(format!(
                "unknown Note ID(s) in Sequence `{sequence_id}`: {}",
                missing.join(", ")
            ));
        }
    }
    if selected.is_empty() {
        return Err(format!(
            "Selection contains no Notes in Sequence `{sequence_id}`"
        ));
    }
    Ok(selected)
}

fn find_instance(
    document: &JsonDocument<'_>,
    parent: &str,
    instance_id: &str,
) -> Result<(String, JsonNodeId), String> {
    let sequence = find_definition(document, "sequences", parent)?
        .ok_or_else(|| format!("unknown parent Sequence `{parent}`"))?;
    let instances =
        field(document, sequence, "instances").ok_or("Sequence has no instances array")?;
    let JsonValue::Array(values) = &document.node(instances).ok_or("invalid instances")?.value
    else {
        return Err("Sequence instances must be an array".into());
    };
    let owner = values
        .iter()
        .copied()
        .find(|value| {
            document.member(*value, "id").is_some_and(|id| {
                text(document, id.value, "instance.id").ok().as_deref() == Some(instance_id)
            })
        })
        .ok_or_else(|| format!("unknown Instance `{instance_id}` in Sequence `{parent}`"))?;
    Ok((parent.to_owned(), owner))
}

fn sequence_incoming_reference_count(
    document: &JsonDocument<'_>,
    sequence_id: &str,
) -> Result<usize, String> {
    let root = document.root();
    let sequences = field(document, root, "sequences").ok_or("Project is missing sequences")?;
    let mut count = 0usize;
    if let JsonValue::Object(defs) = &document.node(sequences).ok_or("invalid sequences")?.value {
        for def in defs {
            if let Some(instances) = field(document, def.value, "instances") {
                if let JsonValue::Array(items) =
                    &document.node(instances).ok_or("invalid instances")?.value
                {
                    for item in items {
                        if field(document, *item, "sequence").is_some_and(|id| {
                            text(document, id, "instance.sequence").ok().as_deref()
                                == Some(sequence_id)
                        }) {
                            count = count
                                .checked_add(1)
                                .ok_or("Sequence reference count overflow")?;
                        }
                    }
                }
            }
        }
    }
    if let Some(graphs) = field(document, root, "graphs") {
        if let JsonValue::Object(graph_defs) = &document.node(graphs).ok_or("invalid graphs")?.value
        {
            for graph in graph_defs {
                if let Some(nodes) = field(document, graph.value, "nodes") {
                    if let JsonValue::Object(node_defs) =
                        &document.node(nodes).ok_or("invalid nodes")?.value
                    {
                        for node in node_defs {
                            if let Some(kind) = field(document, node.value, "kind")
                                .and_then(|id| text(document, id, "kind").ok())
                            {
                                if kind == "sequence_renderer" || kind == "sample_renderer" {
                                    let selected = if kind == "sequence_renderer" {
                                        field(document, node.value, "sequence")
                                            .and_then(|id| field(document, id, "value"))
                                            .and_then(|id| {
                                                text(document, id, "sequence.value").ok()
                                            })
                                    } else {
                                        field(document, node.value, "sequence")
                                            .and_then(|id| text(document, id, "sequence").ok())
                                    };
                                    if selected.as_deref() == Some(sequence_id) {
                                        count = count
                                            .checked_add(1)
                                            .ok_or("Sequence reference count overflow")?;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    Ok(count)
}

fn find_definition(
    document: &JsonDocument<'_>,
    map: &str,
    id: &str,
) -> Result<Option<JsonNodeId>, String> {
    let root = document.root();
    let Some(map_id) = field(document, root, map) else {
        return Ok(None);
    };
    let JsonValue::Object(members) = &document.node(map_id).ok_or("invalid definition map")?.value
    else {
        return Err(format!("{map} must be an object"));
    };
    Ok(members
        .iter()
        .find(|member| member.key == id)
        .map(|member| member.value))
}
fn insert_map_member(
    document: &JsonDocument<'_>,
    map: &str,
    key: &str,
    value: JsonNodeId,
    patches: &mut Vec<Patch>,
) -> Result<(), String> {
    let map_id =
        field(document, document.root(), map).ok_or_else(|| format!("Project is missing {map}"))?;
    let JsonValue::Object(members) = &document.node(map_id).ok_or("invalid definition map")?.value
    else {
        return Err(format!("{map} must be an object"));
    };
    if members.iter().any(|member| member.key == key) {
        return Err(format!("{map} ID `{key}` already exists"));
    }
    let span = document.node(map_id).ok_or("invalid map")?.span;
    let pos = span.end().checked_sub(1).ok_or("invalid map span")?;
    let raw = document
        .source()
        .get(
            document
                .node(value)
                .ok_or("invalid definition")?
                .span
                .start()..document.node(value).ok_or("invalid definition")?.span.end(),
        )
        .ok_or("invalid definition span")?;
    let prefix = if members.is_empty() { "" } else { "," };
    patches.push(Patch {
        start: pos,
        end: pos,
        replacement: format!("{prefix}{}:{raw}", json_string(key)),
    });
    Ok(())
}

#[derive(Debug)]
struct Patch {
    start: usize,
    end: usize,
    replacement: String,
}
fn replace_node(
    document: &JsonDocument<'_>,
    id: JsonNodeId,
    replacement: String,
    patches: &mut Vec<Patch>,
) -> Result<(), String> {
    let span = document.node(id).ok_or("invalid source node")?.span;
    patches.push(Patch {
        start: span.start(),
        end: span.end(),
        replacement,
    });
    Ok(())
}
fn set_object_field(
    document: &JsonDocument<'_>,
    object: JsonNodeId,
    key: &str,
    replacement: String,
    patches: &mut Vec<Patch>,
) -> Result<(), String> {
    if let Some(id) = field(document, object, key) {
        return replace_node(document, id, replacement, patches);
    }
    let JsonValue::Object(members) = &document.node(object).ok_or("invalid object")?.value else {
        return Err("target must be an object".into());
    };
    let span = document.node(object).ok_or("invalid object")?.span;
    let pos = span.end().checked_sub(1).ok_or("invalid object span")?;
    let prefix = if members.is_empty() { "" } else { "," };
    patches.push(Patch {
        start: pos,
        end: pos,
        replacement: format!("{prefix}{}:{replacement}", json_string(key)),
    });
    Ok(())
}
fn apply_patches(source: &str, mut patches: Vec<Patch>) -> Result<String, String> {
    patches.sort_by(|a, b| b.start.cmp(&a.start).then_with(|| b.end.cmp(&a.end)));
    let mut previous = source.len();
    let mut output = source.to_owned();
    for patch in patches {
        if patch.end > previous || patch.start > patch.end || patch.end > output.len() {
            return Err("overlapping or invalid edit source spans".into());
        }
        output.replace_range(patch.start..patch.end, &patch.replacement);
        previous = patch.start;
    }
    Ok(output)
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
fn number_f64(document: &JsonDocument<'_>, id: JsonNodeId, name: &str) -> Result<f64, String> {
    match &document.node(id).ok_or("invalid value")?.value {
        JsonValue::Number(value) => {
            let parsed = value
                .as_str()
                .parse::<f64>()
                .map_err(|_| format!("{name} must be a finite number"))?;
            if parsed.is_finite() {
                Ok(parsed)
            } else {
                Err(format!("{name} must be finite"))
            }
        }
        _ => Err(format!("{name} must be a number")),
    }
}
fn signed(document: &JsonDocument<'_>, id: JsonNodeId, name: &str) -> Result<i64, String> {
    match &document.node(id).ok_or("invalid value")?.value {
        JsonValue::Number(value) => value
            .as_str()
            .parse::<i64>()
            .map_err(|_| format!("{name} must be a signed 64-bit integer")),
        _ => Err(format!("{name} must be an integer")),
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
fn string_array(
    document: &JsonDocument<'_>,
    id: JsonNodeId,
    name: &str,
) -> Result<Vec<String>, String> {
    let JsonValue::Array(values) = &document.node(id).ok_or("invalid array")?.value else {
        return Err(format!("{name} must be an array"));
    };
    values.iter().map(|id| text(document, *id, name)).collect()
}
fn json_string(value: &str) -> String {
    let mut output = String::from("\"");
    for ch in value.chars() {
        match ch {
            '"' => output.push_str("\\\""),
            '\\' => output.push_str("\\\\"),
            '\n' => output.push_str("\\n"),
            '\r' => output.push_str("\\r"),
            '\t' => output.push_str("\\t"),
            ch if ch < ' ' => output.push_str(&format!("\\u{:04x}", ch as u32)),
            ch => output.push(ch),
        }
    }
    output.push('"');
    output
}

#[cfg(test)]
mod stem_request_tests {
    use super::{parse_early_stem_manifest, parse_early_stem_request};
    use crate::JsonLimits;

    #[test]
    fn parses_strict_stem_request_and_rejects_duplicate_or_unknown_fields() {
        let request = br#"{"stem_request_version":1,"graph_id":"main","stems":[{"id":"piano","node_id":"room","port_id":"audio"}]}"#;
        let parsed = parse_early_stem_request(request, JsonLimits::default()).unwrap();
        assert_eq!(parsed.graph_id, "main");
        assert_eq!(parsed.stems.len(), 1);
        assert_eq!(parsed.stems[0].node_id, "room");

        let duplicate = br#"{"stem_request_version":1,"graph_id":"main","graph_id":"other","stems":[{"id":"p","node_id":"n","port_id":"audio"}]}"#;
        assert!(parse_early_stem_request(duplicate, JsonLimits::default()).is_err());
        let unknown = br#"{"stem_request_version":1,"graph_id":"main","stems":[],"extra":true}"#;
        assert!(parse_early_stem_request(unknown, JsonLimits::default()).is_err());
    }

    #[test]
    fn rejects_unsupported_versions_bad_types_and_empty_stem_arrays() {
        for request in [
            br#"{"stem_request_version":2,"graph_id":"main","stems":[{"id":"p","node_id":"n","port_id":"audio"}]}"#.as_slice(),
            br#"{"stem_request_version":1,"graph_id":"main","stems":[]}"#,
            br#"{"stem_request_version":"1","graph_id":"main","stems":[{"id":"p","node_id":"n","port_id":"audio"}]}"#,
        ] {
            assert!(parse_early_stem_request(request, JsonLimits::default()).is_err());
        }
    }

    #[test]
    fn validates_stem_manifest_shape_hash_and_duplicate_keys() {
        let manifest = br#"{"stem_manifest_version":1,"project_sha256":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","request_sha256":"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb","graph_id":"main","render_mode":"full","resource_profile":"standard","pcm_encoding":"pcm24","range":null,"stems":[{"id":"piano","kind":"node_tap","node_id":"piano","port_id":"audio","node_kind":"primitive","operation_id":"gain","file":"piano.wav","wav_sha256":"cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc","file_size_bytes":100,"sample_rate":48000,"channels":2,"native_frames":1000,"origin_frame":0,"start_frame":0,"end_frame":1000,"output_frames":1000,"internal_sample_peak":0.5,"pcm_out_of_range_count":0,"statistics":null}],"resource_usage":{},"evaluation":{"graph_lowerings":1,"cache_hits":0,"cache_misses":1,"cache_renders":1},"reconstruction":{"status":"not_guaranteed","reason":"arbitrary_node_taps"},"diagnostics":[],"constraints":[]}"#;
        let parsed = parse_early_stem_manifest(manifest, JsonLimits::default()).unwrap();
        assert_eq!(parsed.graph_id, "main");
        assert_eq!(parsed.pcm_encoding, "pcm24");
        assert_eq!(parsed.stems[0].output_frames, 1000);

        let duplicate = br#"{"stem_manifest_version":1,"stem_manifest_version":1}"#;
        assert!(parse_early_stem_manifest(duplicate, JsonLimits::default()).is_err());
        let mut bad_version = manifest.to_vec();
        let version_index = bad_version
            .windows(b"\"stem_manifest_version\":1".len())
            .position(|window| window == b"\"stem_manifest_version\":1")
            .unwrap();
        bad_version[version_index + b"\"stem_manifest_version\":".len()] = b'2';
        assert!(parse_early_stem_manifest(&bad_version, JsonLimits::default()).is_err());
    }
}
