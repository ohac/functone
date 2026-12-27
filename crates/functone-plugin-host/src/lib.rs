#![forbid(unsafe_code)]

//! Native validation and execution adapter for explicitly selected plugin bundles.

#[cfg(feature = "wasmtime")]
use functone_plugin_api::ParameterValueTypeV1;
use functone_plugin_api::{ABI_VERSION_V1, MAX_CHANNELS, parameter_value_type_tag};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    io::Read,
    path::{Component, Path, PathBuf},
};

pub const MAX_MANIFEST_BYTES: usize = 64 * 1024;
pub const MAX_MODULE_BYTES: usize = 32 * 1024 * 1024;
pub const DEFAULT_FUEL_PER_CALL: u64 = 10_000_000;
/// Hard safety ceiling for one Guest export call. Projects can opt into this
/// range explicitly; a Plugin cannot raise its own policy.
pub const MAX_FUEL_PER_CALL: u64 = 1_000_000_000;
pub const DEFAULT_FUEL_PER_NOTE: u64 = 1_000_000_000_000;
pub const DEFAULT_FUEL_PER_PROJECT: u64 = 10_000_000_000_000;
pub const MAX_FUEL_PER_NOTE: u64 = 10_000_000_000_000;
pub const MAX_FUEL_PER_PROJECT: u64 = 100_000_000_000_000;
/// Maximum number of compiled Plugin Modules retained by one render-local runtime.
pub const MAX_COMPILED_MODULE_CACHE_ENTRIES: usize = 4;
/// Maximum aggregate original WASM byte weight retained by one runtime.
pub const MAX_COMPILED_MODULE_CACHE_BYTES: usize = 64 * 1024 * 1024;
// Keep each untrusted Guest call well below the public ABI's 4096-frame cap.
// The ABI ceiling remains 4096; this is an internal fuel-safety dispatch size.
#[cfg(feature = "wasmtime")]
const HOST_PROCESS_BLOCK_FRAMES: u32 = 2048;
pub const MAX_PLUGIN_PARAMETERS: usize = 64;
pub const MAX_PLUGIN_PARAMETER_STRING_BYTES: usize = 4096;
#[cfg(feature = "wasmtime")]
use functone_plugin_api::{MAX_PLUGIN_MEMORY_BYTES, ProcessRequestV1};
pub use functone_plugin_api::{MAX_PROCESS_BLOCK_FRAMES, VoiceContextV1};

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ManifestV1 {
    pub manifest_version: u32,
    pub plugin_id: String,
    pub plugin_version: String,
    pub abi_version: u32,
    pub module: String,
    pub sha256: String,
    pub kind: PluginKind,
    pub reproducibility: String,
    pub audio: AudioPorts,
    pub parameters: Vec<ParameterSchema>,
    pub capabilities: Vec<String>,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum PluginKind {
    Source,
    Effect,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct AudioPorts {
    pub inputs: Vec<AudioPort>,
    pub outputs: Vec<AudioPort>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct AudioPort {
    pub id: String,
    pub channels: Vec<u32>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ParameterSchema {
    pub id: String,
    pub value_type: String,
    pub required: bool,
    #[serde(default)]
    pub minimum: Option<serde_json::Number>,
    #[serde(default)]
    pub maximum: Option<serde_json::Number>,
    #[serde(default)]
    pub max_length: Option<usize>,
    #[serde(default)]
    pub default: Option<serde_json::Value>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum PluginParameterValue {
    F64(f64),
    I64(i64),
    Bool(bool),
    String(String),
}

pub type PluginParameterSet = std::collections::BTreeMap<String, PluginParameterValue>;

#[derive(Clone, Debug)]
pub struct ValidatedBundle {
    pub root: PathBuf,
    pub manifest: ManifestV1,
    /// SHA-256 of the exact Manifest bytes parsed by `validate_bundle`.
    pub manifest_sha256: String,
    pub module_bytes: Vec<u8>,
    pub module_sha256: String,
}

#[derive(Debug)]
pub enum PluginError {
    Io(std::io::Error),
    Manifest(String),
    Module(String),
    Runtime(String),
    Resource(String),
    FuelExhausted(Box<PluginFuelDiagnostic>),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PluginFuelPolicy {
    pub per_call: u64,
    pub per_note: u64,
    pub per_project: u64,
}

impl PluginFuelPolicy {
    pub fn validate(self) -> Result<Self, PluginError> {
        if self.per_call == 0 || self.per_call > MAX_FUEL_PER_CALL {
            return Err(PluginError::Resource(format!(
                "plugin fuel per call must be in 1..={MAX_FUEL_PER_CALL}"
            )));
        }
        if self.per_note == 0 || self.per_note > MAX_FUEL_PER_NOTE {
            return Err(PluginError::Resource(format!(
                "plugin fuel per Note must be in 1..={MAX_FUEL_PER_NOTE}"
            )));
        }
        if self.per_project == 0 || self.per_project > MAX_FUEL_PER_PROJECT {
            return Err(PluginError::Resource(format!(
                "plugin fuel per Project render must be in 1..={MAX_FUEL_PER_PROJECT}"
            )));
        }
        Ok(self)
    }
}

impl Default for PluginFuelPolicy {
    fn default() -> Self {
        Self {
            per_call: DEFAULT_FUEL_PER_CALL,
            per_note: DEFAULT_FUEL_PER_NOTE,
            per_project: DEFAULT_FUEL_PER_PROJECT,
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct PluginFuelUsage {
    pub total_consumed: u64,
    pub guest_call_count: u64,
    pub process_call_count: u64,
    pub instance_count: u64,
    pub create_fuel: u64,
    pub process_fuel: u64,
    pub destroy_fuel: u64,
    pub allocation_fuel: u64,
    pub other_fuel: u64,
    pub engine_creation_nanoseconds: u64,
    pub module_compile_nanoseconds: u64,
    pub instance_initialization_nanoseconds: u64,
    pub engine_creation_count: u64,
    pub module_compile_count: u64,
    pub module_cache_hits: u64,
    pub module_cache_misses: u64,
    pub module_cache_evictions: u64,
    pub module_cache_entries: u64,
    pub module_cache_bytes: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PluginFuelDiagnostic {
    pub code: &'static str,
    pub plugin_id: String,
    pub plugin_version: String,
    pub stage: String,
    pub configured_fuel_per_call: u64,
    pub available_fuel_for_call: u64,
    pub consumed_fuel: u64,
    pub note_fuel_consumed: u64,
    pub note_fuel_limit: u64,
    pub project_fuel_consumed: u64,
    pub project_fuel_limit: u64,
    pub frame_count: Option<u32>,
    pub voice_start_frame: u64,
    pub frequency_hz: f64,
    pub remediation: String,
}

impl PluginError {
    pub fn fuel_diagnostic(&self) -> Option<&PluginFuelDiagnostic> {
        match self {
            Self::FuelExhausted(diagnostic) => Some(diagnostic.as_ref()),
            _ => None,
        }
    }
}

#[derive(Clone, Default)]
pub struct PluginFuelLedger {
    inner: std::sync::Arc<std::sync::Mutex<PluginFuelUsage>>,
}

impl PluginFuelLedger {
    pub fn snapshot(&self) -> PluginFuelUsage {
        self.inner
            .lock()
            .map(|usage| usage.clone())
            .unwrap_or_default()
    }

    #[cfg(feature = "wasmtime")]
    fn record_instance(&self) -> Result<(), PluginError> {
        let mut usage = self
            .inner
            .lock()
            .map_err(|_| PluginError::Runtime("Plugin Fuel ledger was poisoned".into()))?;
        usage.instance_count = usage
            .instance_count
            .checked_add(1)
            .ok_or_else(|| PluginError::Resource("Plugin instance counter overflow".into()))?;
        Ok(())
    }

    #[cfg(feature = "wasmtime")]
    fn record_timing(&self, stage: &str, nanoseconds: u64) -> Result<(), PluginError> {
        let mut usage = self
            .inner
            .lock()
            .map_err(|_| PluginError::Runtime("Plugin Fuel ledger was poisoned".into()))?;
        let counter = match stage {
            "engine" => &mut usage.engine_creation_nanoseconds,
            "module" => &mut usage.module_compile_nanoseconds,
            _ => &mut usage.instance_initialization_nanoseconds,
        };
        *counter = counter
            .checked_add(nanoseconds)
            .ok_or_else(|| PluginError::Resource("Plugin timing counter overflow".into()))?;
        Ok(())
    }

    #[cfg(feature = "wasmtime")]
    fn record_module_cache(
        &self,
        event: &str,
        entries: usize,
        bytes: usize,
    ) -> Result<(), PluginError> {
        let mut usage = self
            .inner
            .lock()
            .map_err(|_| PluginError::Runtime("Plugin Fuel ledger was poisoned".into()))?;
        match event {
            "hit" => usage.module_cache_hits = usage.module_cache_hits.saturating_add(1),
            "miss" => usage.module_cache_misses = usage.module_cache_misses.saturating_add(1),
            "compile" => usage.module_compile_count = usage.module_compile_count.saturating_add(1),
            "eviction" => {
                usage.module_cache_evictions = usage.module_cache_evictions.saturating_add(1)
            }
            "state" => {}
            _ => return Err(PluginError::Runtime("invalid Module Cache event".into())),
        }
        usage.module_cache_entries = entries as u64;
        usage.module_cache_bytes = bytes as u64;
        Ok(())
    }

    #[cfg(feature = "wasmtime")]
    fn record_engine_creation(&self) -> Result<(), PluginError> {
        let mut usage = self
            .inner
            .lock()
            .map_err(|_| PluginError::Runtime("Plugin Fuel ledger was poisoned".into()))?;
        usage.engine_creation_count = usage.engine_creation_count.saturating_add(1);
        Ok(())
    }

    #[cfg(feature = "wasmtime")]
    fn record(&self, stage: &str, fuel: u64) -> Result<u64, PluginError> {
        let mut usage = self
            .inner
            .lock()
            .map_err(|_| PluginError::Runtime("Plugin Fuel ledger was poisoned".into()))?;
        usage.total_consumed = usage
            .total_consumed
            .checked_add(fuel)
            .ok_or_else(|| PluginError::Resource("Project Fuel counter overflow".into()))?;
        usage.guest_call_count = usage
            .guest_call_count
            .checked_add(1)
            .ok_or_else(|| PluginError::Resource("Project Guest call counter overflow".into()))?;
        if stage == "process" {
            usage.process_call_count =
                usage.process_call_count.checked_add(1).ok_or_else(|| {
                    PluginError::Resource("Project Process call counter overflow".into())
                })?;
        }
        let bucket = match stage {
            "create" => &mut usage.create_fuel,
            "process" => &mut usage.process_fuel,
            "destroy" => &mut usage.destroy_fuel,
            "alloc" | "dealloc" => &mut usage.allocation_fuel,
            _ => &mut usage.other_fuel,
        };
        *bucket = bucket
            .checked_add(fuel)
            .ok_or_else(|| PluginError::Resource("Plugin Fuel stage counter overflow".into()))?;
        Ok(usage.total_consumed)
    }
}

impl std::fmt::Display for PluginError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::FuelExhausted(diagnostic) => write!(
                f,
                "plugin fuel exhausted during {} for {} v{};PLUGIN_FUEL_DIAGNOSTIC={}",
                diagnostic.stage,
                diagnostic.plugin_id,
                diagnostic.plugin_version,
                serde_json::to_string(diagnostic).unwrap_or_else(|_| "{}".into())
            ),
            _ => write!(f, "{self:?}"),
        }
    }
}
impl std::error::Error for PluginError {}
impl From<std::io::Error> for PluginError {
    fn from(value: std::io::Error) -> Self {
        Self::Io(value)
    }
}

fn valid_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && value.bytes().enumerate().all(|(i, b)| {
            b.is_ascii_lowercase()
                || b.is_ascii_digit()
                || (i > 0 && matches!(b, b'.' | b'_' | b'-'))
        })
}

fn valid_version(value: &str) -> bool {
    let mut parts = value.split('.');
    (0..3).all(|_| {
        parts
            .next()
            .is_some_and(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
    }) && parts.next().is_none()
}

pub fn validate_bundle(path: impl AsRef<Path>) -> Result<ValidatedBundle, PluginError> {
    let supplied_root = path.as_ref();
    let root_meta = std::fs::symlink_metadata(supplied_root)?;
    if !root_meta.is_dir() || root_meta.file_type().is_symlink() {
        return Err(PluginError::Manifest(
            "bundle path must be a directory, not a symlink".into(),
        ));
    }
    let root = supplied_root.canonicalize()?;
    let manifest_path = root.join("plugin.json");
    let manifest_meta = std::fs::symlink_metadata(&manifest_path)?;
    if !manifest_meta.is_file() || manifest_meta.file_type().is_symlink() {
        return Err(PluginError::Manifest(
            "plugin.json must be a regular file".into(),
        ));
    }
    if manifest_meta.len() > MAX_MANIFEST_BYTES as u64 {
        return Err(PluginError::Resource("manifest exceeds 64 KiB".into()));
    }
    let bytes = read_bounded(&manifest_path, MAX_MANIFEST_BYTES)?;
    let manifest_sha256 = format!("{:x}", Sha256::digest(&bytes));
    let manifest: ManifestV1 =
        serde_json::from_slice(&bytes).map_err(|e| PluginError::Manifest(e.to_string()))?;
    if manifest.manifest_version != 1 {
        return Err(PluginError::Manifest("unsupported manifest_version".into()));
    }
    if manifest.abi_version != ABI_VERSION_V1 {
        return Err(PluginError::Manifest("unsupported abi_version".into()));
    }
    if !valid_id(&manifest.plugin_id) || !valid_version(&manifest.plugin_version) {
        return Err(PluginError::Manifest("invalid plugin id or version".into()));
    }
    if !matches!(
        manifest.reproducibility.as_str(),
        "exact" | "pure" | "impure"
    ) {
        return Err(PluginError::Manifest(
            "invalid reproducibility value".into(),
        ));
    }
    if manifest.module.is_empty() {
        return Err(PluginError::Manifest("module path is empty".into()));
    }
    let rel = Path::new(&manifest.module);
    if rel.components().any(|c| !matches!(c, Component::Normal(_))) {
        return Err(PluginError::Manifest(
            "module must be a safe bundle-relative path".into(),
        ));
    }
    if manifest.sha256.len() != 64 || !manifest.sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(PluginError::Manifest("sha256 must be 64 hex digits".into()));
    }
    check_unique_ids(
        manifest
            .audio
            .inputs
            .iter()
            .map(|p| p.id.as_str())
            .chain(manifest.audio.outputs.iter().map(|p| p.id.as_str())),
        "port",
    )?;
    check_unique_ids(
        manifest.parameters.iter().map(|p| p.id.as_str()),
        "parameter",
    )?;
    if manifest.parameters.len() > MAX_PLUGIN_PARAMETERS {
        return Err(PluginError::Resource(
            "Manifest declares more than 64 Parameters".into(),
        ));
    }
    for p in manifest
        .audio
        .inputs
        .iter()
        .chain(manifest.audio.outputs.iter())
    {
        if !valid_id(&p.id)
            || p.channels.is_empty()
            || p.channels.iter().any(|c| *c == 0 || *c > MAX_CHANNELS)
        {
            return Err(PluginError::Manifest("invalid audio port".into()));
        }
    }
    for p in &manifest.parameters {
        if !valid_id(&p.id)
            || parameter_value_type_tag(&p.value_type).is_none()
            || validate_parameter_schema(p).is_err()
        {
            return Err(PluginError::Manifest("invalid parameter schema".into()));
        }
    }
    if manifest.capabilities.iter().any(|c| !valid_id(c)) {
        return Err(PluginError::Manifest("invalid capability id".into()));
    }
    if manifest.kind == PluginKind::Source
        && (!manifest.audio.inputs.is_empty() || manifest.audio.outputs.len() != 1)
    {
        return Err(PluginError::Manifest(
            "source requires no audio inputs and exactly one output".into(),
        ));
    }
    if manifest.kind == PluginKind::Effect
        && (manifest.audio.inputs.len() != 1 || manifest.audio.outputs.len() != 1)
    {
        return Err(PluginError::Manifest(
            "effect requires exactly one audio input and output".into(),
        ));
    }
    let module_path = root.join(rel);
    let module_meta = std::fs::symlink_metadata(&module_path)?;
    if !module_meta.is_file() || module_meta.file_type().is_symlink() {
        return Err(PluginError::Manifest(
            "module must be a regular bundle file, not a symlink".into(),
        ));
    }
    let resolved_module_path = module_path.canonicalize()?;
    if !resolved_module_path.starts_with(&root) {
        return Err(PluginError::Manifest(
            "module resolves outside bundle root".into(),
        ));
    }
    let module_meta = std::fs::metadata(&resolved_module_path)?;
    if !module_meta.is_file() || module_meta.len() > MAX_MODULE_BYTES as u64 {
        return Err(PluginError::Resource(
            "module must be a regular file no larger than 32 MiB".into(),
        ));
    }
    let module_bytes = read_bounded(&resolved_module_path, MAX_MODULE_BYTES)?;
    let module_sha256 = format!("{:x}", Sha256::digest(&module_bytes));
    if !module_sha256.eq_ignore_ascii_case(&manifest.sha256) {
        return Err(PluginError::Manifest("module SHA-256 mismatch".into()));
    }
    Ok(ValidatedBundle {
        root,
        manifest,
        manifest_sha256,
        module_bytes,
        module_sha256,
    })
}

fn validate_parameter_schema(schema: &ParameterSchema) -> Result<(), String> {
    if schema
        .max_length
        .is_some_and(|length| length > MAX_PLUGIN_PARAMETER_STRING_BYTES)
    {
        return Err("string max_length exceeds 4096 bytes".into());
    }
    match schema.value_type.as_str() {
        "f64" => {
            if schema.max_length.is_some() {
                return Err("numeric parameter cannot declare max_length".into());
            }
            let minimum = schema
                .minimum
                .as_ref()
                .map(|number| {
                    number
                        .as_f64()
                        .filter(|value| value.is_finite())
                        .ok_or_else(|| "minimum must be finite f64".to_owned())
                })
                .transpose()?;
            let maximum = schema
                .maximum
                .as_ref()
                .map(|number| {
                    number
                        .as_f64()
                        .filter(|value| value.is_finite())
                        .ok_or_else(|| "maximum must be finite f64".to_owned())
                })
                .transpose()?;
            if minimum
                .zip(maximum)
                .is_some_and(|(minimum, maximum)| minimum > maximum)
            {
                return Err("minimum must not exceed maximum".into());
            }
            if schema.default.is_some() {
                let value = json_parameter_value(schema, schema.default.as_ref().unwrap())?;
                validate_parameter_value(schema, &value)?;
            }
        }
        "i64" => {
            if schema.max_length.is_some() {
                return Err("numeric parameter cannot declare max_length".into());
            }
            if schema
                .minimum
                .as_ref()
                .is_some_and(|value| value.as_i64().is_none())
                || schema
                    .maximum
                    .as_ref()
                    .is_some_and(|value| value.as_i64().is_none())
            {
                return Err("integer minimum and maximum must be i64".into());
            }
            if schema
                .minimum
                .as_ref()
                .and_then(serde_json::Number::as_i64)
                .zip(schema.maximum.as_ref().and_then(serde_json::Number::as_i64))
                .is_some_and(|(minimum, maximum)| minimum > maximum)
            {
                return Err("minimum must not exceed maximum".into());
            }
            if schema.default.is_some() {
                let value = json_parameter_value(schema, schema.default.as_ref().unwrap())?;
                validate_parameter_value(schema, &value)?;
            }
        }
        "bool" => {
            if schema.minimum.is_some() || schema.maximum.is_some() || schema.max_length.is_some() {
                return Err("bool parameter cannot declare numeric or string constraints".into());
            }
            if schema
                .default
                .as_ref()
                .is_some_and(|value| !value.is_boolean())
            {
                return Err("bool default must be a boolean".into());
            }
        }
        "string" => {
            if schema.minimum.is_some() || schema.maximum.is_some() {
                return Err("string parameter cannot declare numeric constraints".into());
            }
            if schema
                .default
                .as_ref()
                .is_some_and(|value| !value.is_string())
            {
                return Err("string default must be a string".into());
            }
            if let Some(value) = schema.default.as_ref().and_then(serde_json::Value::as_str) {
                validate_parameter_value(schema, &PluginParameterValue::String(value.to_owned()))?;
            }
        }
        _ => return Err("unsupported parameter type".into()),
    }
    Ok(())
}

fn json_parameter_value(
    schema: &ParameterSchema,
    value: &serde_json::Value,
) -> Result<PluginParameterValue, String> {
    match schema.value_type.as_str() {
        "f64" => value
            .as_f64()
            .filter(|number| number.is_finite())
            .map(PluginParameterValue::F64)
            .ok_or_else(|| format!("parameter `{}` default must be finite f64", schema.id)),
        "i64" => value
            .as_i64()
            .map(PluginParameterValue::I64)
            .ok_or_else(|| format!("parameter `{}` default must be i64", schema.id)),
        "bool" => value
            .as_bool()
            .map(PluginParameterValue::Bool)
            .ok_or_else(|| format!("parameter `{}` default must be bool", schema.id)),
        "string" => value
            .as_str()
            .map(|text| PluginParameterValue::String(text.to_owned()))
            .ok_or_else(|| format!("parameter `{}` default must be string", schema.id)),
        _ => Err(format!("parameter `{}` has unsupported type", schema.id)),
    }
}

fn validate_parameter_value(
    schema: &ParameterSchema,
    value: &PluginParameterValue,
) -> Result<(), String> {
    match (schema.value_type.as_str(), value) {
        ("f64", PluginParameterValue::F64(value)) if value.is_finite() => {
            if schema
                .minimum
                .as_ref()
                .and_then(serde_json::Number::as_f64)
                .is_some_and(|min| *value < min)
                || schema
                    .maximum
                    .as_ref()
                    .and_then(serde_json::Number::as_f64)
                    .is_some_and(|max| *value > max)
            {
                return Err(format!(
                    "parameter `{}` is outside its finite f64 range",
                    schema.id
                ));
            }
        }
        ("i64", PluginParameterValue::I64(value)) => {
            if schema
                .minimum
                .as_ref()
                .and_then(serde_json::Number::as_i64)
                .is_some_and(|min| *value < min)
                || schema
                    .maximum
                    .as_ref()
                    .and_then(serde_json::Number::as_i64)
                    .is_some_and(|max| *value > max)
            {
                return Err(format!(
                    "parameter `{}` is outside its i64 range",
                    schema.id
                ));
            }
        }
        ("bool", PluginParameterValue::Bool(_)) => {}
        ("string", PluginParameterValue::String(value)) => {
            let maximum = schema
                .max_length
                .unwrap_or(MAX_PLUGIN_PARAMETER_STRING_BYTES);
            if value.len() > maximum {
                return Err(format!(
                    "parameter `{}` exceeds its {maximum}-byte string limit",
                    schema.id
                ));
            }
        }
        _ => {
            return Err(format!(
                "parameter `{}` has the wrong type or a non-finite value",
                schema.id
            ));
        }
    }
    Ok(())
}

pub fn resolve_parameters(
    manifest: &ManifestV1,
    supplied: &PluginParameterSet,
) -> Result<Vec<(String, PluginParameterValue)>, PluginError> {
    if manifest.parameters.len() > MAX_PLUGIN_PARAMETERS {
        return Err(PluginError::Resource(
            "Manifest declares more than 64 parameters".into(),
        ));
    }
    for id in supplied.keys() {
        if !manifest.parameters.iter().any(|schema| schema.id == *id) {
            return Err(PluginError::Manifest(format!(
                "unknown Plugin Parameter `{id}`"
            )));
        }
    }
    let mut values = Vec::new();
    values
        .try_reserve_exact(manifest.parameters.len())
        .map_err(|_| PluginError::Resource("cannot allocate Plugin Parameter values".into()))?;
    for schema in &manifest.parameters {
        let value = match supplied.get(&schema.id) {
            Some(value) => value.clone(),
            None => match &schema.default {
                Some(default) => {
                    json_parameter_value(schema, default).map_err(PluginError::Manifest)?
                }
                None if schema.required => {
                    return Err(PluginError::Manifest(format!(
                        "required Plugin Parameter `{}` is missing",
                        schema.id
                    )));
                }
                None => continue,
            },
        };
        validate_parameter_value(schema, &value).map_err(PluginError::Manifest)?;
        values.push((schema.id.clone(), value));
    }
    Ok(values)
}

fn read_bounded(path: &Path, limit: usize) -> Result<Vec<u8>, PluginError> {
    let file = std::fs::File::open(path)?;
    let mut bytes = Vec::new();
    file.take((limit as u64).saturating_add(1))
        .read_to_end(&mut bytes)?;
    if bytes.len() > limit {
        return Err(PluginError::Resource(format!(
            "file exceeds {limit} byte limit"
        )));
    }
    Ok(bytes)
}

fn check_unique_ids<'a>(ids: impl Iterator<Item = &'a str>, what: &str) -> Result<(), PluginError> {
    let mut seen = std::collections::BTreeSet::new();
    for id in ids {
        if !valid_id(id) || !seen.insert(id) {
            return Err(PluginError::Manifest(format!(
                "invalid or duplicate {what} id"
            )));
        }
    }
    Ok(())
}

#[cfg(feature = "wasmtime")]
mod runtime {
    use super::*;
    use functone_plugin_api::{
        CreateRequestV1, DESTROY_REQUEST_V1_BYTES, DestroyRequestV1, PROCESS_REQUEST_V1_BYTES,
        ParameterEntryV1, checked_memory_range,
    };
    use std::time::Instant;
    use std::{
        collections::{BTreeMap, VecDeque},
        sync::atomic::{AtomicBool, Ordering},
    };
    use wasmtime::{
        Config, Engine, Linker, Memory, Module, Store, StoreLimits, StoreLimitsBuilder,
    };

    static ACTIVE_INSTANCE: AtomicBool = AtomicBool::new(false);
    struct InstancePermit;
    impl InstancePermit {
        fn acquire() -> Result<Self, PluginError> {
            ACTIVE_INSTANCE
                .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
                .map(|_| Self)
                .map_err(|_| {
                    PluginError::Resource(
                        "only one plugin instance may be active in this host".into(),
                    )
                })
        }
    }
    impl Drop for InstancePermit {
        fn drop(&mut self) {
            ACTIVE_INSTANCE.store(false, Ordering::Release);
        }
    }

    struct FuelState {
        policy: PluginFuelPolicy,
        ledger: PluginFuelLedger,
        note_consumed: u64,
        plugin_id: String,
        plugin_version: String,
        voice_start_frame: u64,
        frequency_hz: f64,
    }

    impl FuelState {
        fn available(&self) -> u64 {
            let project = self.ledger.snapshot().total_consumed;
            self.policy
                .per_call
                .min(self.policy.per_note.saturating_sub(self.note_consumed))
                .min(self.policy.per_project.saturating_sub(project))
        }

        fn record(&mut self, stage: &str, fuel: u64) -> Result<u64, PluginError> {
            self.note_consumed = self
                .note_consumed
                .checked_add(fuel)
                .ok_or_else(|| PluginError::Resource("Note Fuel counter overflow".into()))?;
            self.ledger.record(stage, fuel)
        }

        fn diagnostic(
            &self,
            stage: &str,
            available_fuel_for_call: u64,
            consumed_fuel: u64,
            frame_count: Option<u32>,
        ) -> PluginFuelDiagnostic {
            PluginFuelDiagnostic {
                code: "plugin_fuel_exhausted",
                plugin_id: self.plugin_id.clone(),
                plugin_version: self.plugin_version.clone(),
                stage: stage.to_owned(),
                configured_fuel_per_call: self.policy.per_call,
                available_fuel_for_call,
                consumed_fuel,
                note_fuel_consumed: self.note_consumed,
                note_fuel_limit: self.policy.per_note,
                project_fuel_consumed: self.ledger.snapshot().total_consumed,
                project_fuel_limit: self.policy.per_project,
                frame_count,
                voice_start_frame: self.voice_start_frame,
                frequency_hz: self.frequency_hz,
                remediation: "raise --plugin-fuel-per-call and, if needed, --plugin-fuel-per-note or --plugin-fuel-total within their documented safety ceilings".into(),
            }
        }
    }

    struct State {
        limits: StoreLimits,
        fuel: FuelState,
    }

    #[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
    struct ModuleCacheKey {
        module_sha256: String,
        manifest_sha256: String,
        abi_version: u32,
        engine_fingerprint: String,
    }

    struct CachedModule {
        module: std::sync::Arc<Module>,
        wasm_bytes: usize,
    }

    #[derive(Default)]
    struct CompiledModuleCache {
        entries: BTreeMap<ModuleCacheKey, CachedModule>,
        insertion_order: VecDeque<ModuleCacheKey>,
        wasm_bytes: usize,
    }

    struct RuntimeInner {
        engine: Engine,
        engine_fingerprint: String,
        cache: std::sync::Mutex<CompiledModuleCache>,
        ledger: PluginFuelLedger,
    }

    /// Render-local Wasmtime Engine and bounded compiled-Module cache.
    ///
    /// Every PluginInstance still receives a separate Store, Instance, Memory,
    /// allocator state and DSP state. Only immutable compiled code is shared.
    #[derive(Clone)]
    pub struct PluginRuntime {
        inner: std::sync::Arc<RuntimeInner>,
    }

    impl PluginRuntime {
        pub fn new(ledger: PluginFuelLedger) -> Result<Self, PluginError> {
            let started = Instant::now();
            let engine = configured_engine()?;
            ledger.record_engine_creation()?;
            ledger.record_timing(
                "engine",
                started.elapsed().as_nanos().min(u64::MAX as u128) as u64,
            )?;
            // Fuel is enabled in the Engine. The numeric Fuel budget is Store-
            // local and therefore cannot leak between cached Modules or Notes.
            let engine_fingerprint = format!(
                "functone-host-{};wasmtime-31.0.0;abi-{};consume-fuel=true;simd=wasmtime-default;target={}-{};imports=none;memory-limit={}",
                env!("CARGO_PKG_VERSION"),
                ABI_VERSION_V1,
                std::env::consts::OS,
                std::env::consts::ARCH,
                MAX_PLUGIN_MEMORY_BYTES,
            );
            Ok(Self {
                inner: std::sync::Arc::new(RuntimeInner {
                    engine,
                    engine_fingerprint,
                    cache: std::sync::Mutex::new(CompiledModuleCache::default()),
                    ledger,
                }),
            })
        }

        fn module(&self, bundle: &ValidatedBundle) -> Result<std::sync::Arc<Module>, PluginError> {
            let actual_hash = format!("{:x}", Sha256::digest(&bundle.module_bytes));
            if !actual_hash.eq_ignore_ascii_case(&bundle.module_sha256)
                || !actual_hash.eq_ignore_ascii_case(&bundle.manifest.sha256)
            {
                return Err(PluginError::Module(
                    "verified Module hash changed before runtime use".into(),
                ));
            }
            if bundle.manifest.abi_version != ABI_VERSION_V1 {
                return Err(PluginError::Module("guest ABI version mismatch".into()));
            }
            let key = ModuleCacheKey {
                module_sha256: actual_hash,
                manifest_sha256: bundle.manifest_sha256.to_ascii_lowercase(),
                abi_version: bundle.manifest.abi_version,
                engine_fingerprint: self.inner.engine_fingerprint.clone(),
            };
            let mut cache = self
                .inner
                .cache
                .lock()
                .map_err(|_| PluginError::Runtime("Plugin Module Cache was poisoned".into()))?;
            if let Some(entry) = cache.entries.get(&key) {
                self.inner.ledger.record_module_cache(
                    "hit",
                    cache.entries.len(),
                    cache.wasm_bytes,
                )?;
                return Ok(entry.module.clone());
            }
            self.inner
                .ledger
                .record_module_cache("miss", cache.entries.len(), cache.wasm_bytes)?;
            self.inner.ledger.record_module_cache(
                "compile",
                cache.entries.len(),
                cache.wasm_bytes,
            )?;
            let started = Instant::now();
            let module = Module::new(&self.inner.engine, &bundle.module_bytes)
                .map_err(|error| PluginError::Module(error.to_string()))?;
            self.inner.ledger.record_timing(
                "module",
                started.elapsed().as_nanos().min(u64::MAX as u128) as u64,
            )?;
            if module.imports().next().is_some() {
                return Err(PluginError::Module("plugin imports are forbidden".into()));
            }
            check_wasm_exports(&module)?;
            let module = std::sync::Arc::new(module);
            let wasm_bytes = bundle.module_bytes.len();
            while !cache.entries.is_empty()
                && (cache.entries.len() >= MAX_COMPILED_MODULE_CACHE_ENTRIES
                    || cache.wasm_bytes.saturating_add(wasm_bytes)
                        > MAX_COMPILED_MODULE_CACHE_BYTES)
            {
                if let Some(oldest) = cache.insertion_order.pop_front() {
                    if let Some(removed) = cache.entries.remove(&oldest) {
                        cache.wasm_bytes = cache.wasm_bytes.saturating_sub(removed.wasm_bytes);
                    }
                    self.inner.ledger.record_module_cache(
                        "eviction",
                        cache.entries.len(),
                        cache.wasm_bytes,
                    )?;
                }
            }
            if wasm_bytes <= MAX_COMPILED_MODULE_CACHE_BYTES {
                cache.wasm_bytes = cache.wasm_bytes.saturating_add(wasm_bytes);
                cache.insertion_order.push_back(key.clone());
                cache.entries.insert(
                    key,
                    CachedModule {
                        module: module.clone(),
                        wasm_bytes,
                    },
                );
            }
            self.inner.ledger.record_module_cache(
                "state",
                cache.entries.len(),
                cache.wasm_bytes,
            )?;
            Ok(module)
        }

        pub fn validate_module_structure(
            &self,
            bundle: &ValidatedBundle,
        ) -> Result<(), PluginError> {
            self.module(bundle).map(|_| ())
        }

        pub fn instantiate(
            &self,
            bundle: &ValidatedBundle,
            context: VoiceContextV1,
            policy: PluginFuelPolicy,
            parameters: &[(String, PluginParameterValue)],
        ) -> Result<PluginInstance, PluginError> {
            PluginInstance::new_with_runtime(self, bundle, context, policy, parameters)
        }
    }

    fn call_guest<T>(
        store: &mut Store<State>,
        stage: &str,
        frames: Option<u32>,
        call: impl FnOnce(&mut Store<State>) -> wasmtime::Result<T>,
    ) -> Result<T, PluginError> {
        let available = store.data().fuel.available();
        if available == 0 {
            let diagnostic = store.data().fuel.diagnostic(stage, 0, 0, frames);
            return Err(PluginError::FuelExhausted(Box::new(diagnostic)));
        }
        store
            .set_fuel(available)
            .map_err(|error| PluginError::Runtime(error.to_string()))?;
        let result = call(store);
        let remaining = store.get_fuel().unwrap_or(0);
        let consumed = available.saturating_sub(remaining);
        store.data_mut().fuel.record(stage, consumed)?;
        match result {
            Ok(value) => Ok(value),
            Err(error)
                if error.downcast_ref::<wasmtime::Trap>() == Some(&wasmtime::Trap::OutOfFuel)
                    || error.to_string().to_ascii_lowercase().contains("fuel") =>
            {
                let diagnostic = store
                    .data()
                    .fuel
                    .diagnostic(stage, available, consumed, frames);
                Err(PluginError::FuelExhausted(Box::new(diagnostic)))
            }
            Err(error) => Err(PluginError::Runtime(error.to_string())),
        }
    }
    pub struct PluginInstance {
        _permit: InstancePermit,
        store: Store<State>,
        memory: Memory,
        process: wasmtime::TypedFunc<(i32, i32), i32>,
        destroy: wasmtime::TypedFunc<(i32, i32), i32>,
        alloc: wasmtime::TypedFunc<(i32, i32), i32>,
        dealloc: wasmtime::TypedFunc<(i32, i32, i32), i32>,
        handle: u32,
        context: VoiceContextV1,
        parameters: Vec<(String, PluginParameterValue)>,
        fuel_policy: PluginFuelPolicy,
        fuel_ledger: PluginFuelLedger,
        poisoned: bool,
    }

    fn configured_engine() -> Result<Engine, PluginError> {
        let mut c = Config::new();
        c.consume_fuel(true);
        Engine::new(&c).map_err(|e| PluginError::Runtime(e.to_string()))
    }

    impl PluginInstance {
        pub fn new(
            bundle: &ValidatedBundle,
            context: VoiceContextV1,
            fuel_per_call: u64,
        ) -> Result<Self, PluginError> {
            Self::new_with_parameters(bundle, context, fuel_per_call, &[])
        }

        pub fn new_with_parameters(
            bundle: &ValidatedBundle,
            context: VoiceContextV1,
            fuel_per_call: u64,
            parameters: &[(String, PluginParameterValue)],
        ) -> Result<Self, PluginError> {
            Self::new_with_policy_and_parameters(
                bundle,
                context,
                PluginFuelPolicy {
                    per_call: fuel_per_call,
                    ..PluginFuelPolicy::default()
                },
                PluginFuelLedger::default(),
                parameters,
            )
        }

        pub fn new_with_policy_and_parameters(
            bundle: &ValidatedBundle,
            context: VoiceContextV1,
            policy: PluginFuelPolicy,
            ledger: PluginFuelLedger,
            parameters: &[(String, PluginParameterValue)],
        ) -> Result<Self, PluginError> {
            let runtime = PluginRuntime::new(ledger)?;
            runtime.instantiate(bundle, context, policy, parameters)
        }

        fn new_with_runtime(
            runtime: &PluginRuntime,
            bundle: &ValidatedBundle,
            context: VoiceContextV1,
            policy: PluginFuelPolicy,
            parameters: &[(String, PluginParameterValue)],
        ) -> Result<Self, PluginError> {
            let permit = InstancePermit::acquire()?;
            if bundle.manifest.kind != PluginKind::Source {
                return Err(PluginError::Manifest(
                    "MP13a runtime supports Source plugins only".into(),
                ));
            }
            if !bundle.manifest.audio.outputs[0].channels.contains(&1) {
                return Err(PluginError::Manifest(
                    "Source does not declare the mono channel layout required by plugin test"
                        .into(),
                ));
            }
            let policy = policy.validate()?;
            let mut supplied = PluginParameterSet::new();
            for (id, value) in parameters {
                if supplied.insert(id.clone(), value.clone()).is_some() {
                    return Err(PluginError::Manifest(format!(
                        "duplicate Plugin Parameter `{id}`"
                    )));
                }
            }
            let parameters = resolve_parameters(&bundle.manifest, &supplied)?;
            if context.sample_rate == 0
                || context.channel_count != 1
                || !context.frequency_hz.is_finite()
                || context.frequency_hz <= 0.0
                || !context.velocity.is_finite()
                || !(0.0..=1.0).contains(&context.velocity)
            {
                return Err(PluginError::Resource("invalid source voice context".into()));
            }
            let module = runtime.module(bundle)?;
            let engine = &runtime.inner.engine;
            let instance_started = Instant::now();
            let mut store = Store::new(
                engine,
                State {
                    limits: StoreLimitsBuilder::new()
                        .memory_size(MAX_PLUGIN_MEMORY_BYTES)
                        .memories(1)
                        .instances(1)
                        .tables(1)
                        .table_elements(10_000)
                        .build(),
                    fuel: FuelState {
                        policy,
                        ledger: runtime.inner.ledger.clone(),
                        note_consumed: 0,
                        plugin_id: bundle.manifest.plugin_id.clone(),
                        plugin_version: bundle.manifest.plugin_version.clone(),
                        voice_start_frame: context.voice_start_frame,
                        frequency_hz: context.frequency_hz,
                    },
                },
            );
            store.limiter(|s| &mut s.limits);
            let linker = Linker::new(engine);
            let instance = call_guest(&mut store, "instantiate", None, |store| {
                linker.instantiate(store, &module)
            })?;
            let memory = instance
                .get_memory(&mut store, "memory")
                .ok_or_else(|| PluginError::Module("memory export has wrong type".into()))?;
            let abi = instance
                .get_typed_func::<(), i32>(&mut store, "functone_abi_version")
                .map_err(|e| PluginError::Module(e.to_string()))?;
            if call_guest(&mut store, "abi_version", None, |store| abi.call(store, ()))? as u32
                != ABI_VERSION_V1
            {
                return Err(PluginError::Module("guest ABI version mismatch".into()));
            }
            let alloc = instance
                .get_typed_func::<(i32, i32), i32>(&mut store, "functone_alloc")
                .map_err(|e| PluginError::Module(e.to_string()))?;
            let dealloc = instance
                .get_typed_func::<(i32, i32, i32), i32>(&mut store, "functone_dealloc")
                .map_err(|e| PluginError::Module(e.to_string()))?;
            let create = instance
                .get_typed_func::<(i32, i32), i32>(&mut store, "functone_create")
                .map_err(|e| PluginError::Module(e.to_string()))?;
            let process = instance
                .get_typed_func::<(i32, i32), i32>(&mut store, "functone_process")
                .map_err(|e| PluginError::Module(e.to_string()))?;
            let destroy = instance
                .get_typed_func::<(i32, i32), i32>(&mut store, "functone_destroy")
                .map_err(|e| PluginError::Module(e.to_string()))?;
            let parameter_allocation =
                allocate_parameter_table(&mut store, &memory, &alloc, &parameters)?;
            let req = CreateRequestV1 {
                context,
                parameter_ptr: parameter_allocation.as_ref().map_or(0, |value| value.ptr),
                parameter_count: parameter_allocation.as_ref().map_or(0, |value| value.count),
            }
            .encode();
            let ptr = call_alloc(&mut store, &memory, &alloc, req.len(), 8)?;
            memory
                .write(&mut store, ptr, &req)
                .map_err(|e| PluginError::Runtime(e.to_string()))?;
            let handle_result = call_guest(&mut store, "create", None, |store| {
                create.call(store, (ptr as i32, req.len() as i32))
            });
            // A trapped Guest call invalidates this Store. Calling dealloc after
            // that trap can execute corrupted Guest state and mask the original
            // Create failure with a second, misleading Dealloc trap.
            let handle = handle_result? as u32;
            free(&mut store, &dealloc, ptr, req.len(), 8)?;
            free_parameter_table(&mut store, &dealloc, parameter_allocation)?;
            if handle == 0 {
                return Err(PluginError::Runtime(
                    "functone_create returned invalid handle".into(),
                ));
            }
            runtime.inner.ledger.record_instance()?;
            runtime.inner.ledger.record_timing(
                "instance",
                instance_started.elapsed().as_nanos().min(u64::MAX as u128) as u64,
            )?;
            Ok(Self {
                _permit: permit,
                store,
                memory,
                process,
                destroy,
                alloc,
                dealloc,
                handle,
                context,
                parameters,
                fuel_policy: policy,
                fuel_ledger: runtime.inner.ledger.clone(),
                poisoned: false,
            })
        }

        pub fn process_source_block(
            &mut self,
            start_frame: u64,
            frames: u32,
        ) -> Result<Vec<i32>, PluginError> {
            if self.poisoned {
                return Err(PluginError::Runtime(
                    "plugin instance is poisoned after a previous trap".into(),
                ));
            }
            if frames == 0 || frames > MAX_PROCESS_BLOCK_FRAMES {
                return Err(PluginError::Resource(
                    "process block must be 1..=4096 frames".into(),
                ));
            }
            if frames <= HOST_PROCESS_BLOCK_FRAMES {
                return self.process_source_chunk(start_frame, frames);
            }
            let mut output = Vec::new();
            output
                .try_reserve_exact(frames as usize)
                .map_err(|_| PluginError::Resource("cannot allocate Process output".into()))?;
            let mut offset = 0_u32;
            while offset < frames {
                let count = (frames - offset).min(HOST_PROCESS_BLOCK_FRAMES);
                let block_start = start_frame
                    .checked_add(offset as u64)
                    .ok_or_else(|| PluginError::Resource("Process frame offset overflow".into()))?;
                output.extend(self.process_source_chunk(block_start, count)?);
                offset += count;
            }
            Ok(output)
        }

        pub fn fuel_usage(&self) -> PluginFuelUsage {
            self.fuel_ledger.snapshot()
        }

        pub fn fuel_policy(&self) -> PluginFuelPolicy {
            self.fuel_policy
        }

        fn process_source_chunk(
            &mut self,
            start_frame: u64,
            frames: u32,
        ) -> Result<Vec<i32>, PluginError> {
            if self.poisoned {
                return Err(PluginError::Runtime(
                    "plugin instance is poisoned after a previous trap".into(),
                ));
            }
            if frames == 0 || frames > MAX_PROCESS_BLOCK_FRAMES {
                return Err(PluginError::Resource(
                    "process block must be 1..=4096 frames".into(),
                ));
            }
            let len = usize::try_from(frames)
                .ok()
                .and_then(|n| n.checked_mul(4))
                .ok_or_else(|| PluginError::Resource("output length overflow".into()))?;
            let parameter_allocation = match allocate_parameter_table(
                &mut self.store,
                &self.memory,
                &self.alloc,
                &self.parameters,
            ) {
                Ok(value) => value,
                Err(error) => {
                    self.poisoned = true;
                    return Err(error);
                }
            };
            let req_ptr = match call_alloc(
                &mut self.store,
                &self.memory,
                &self.alloc,
                PROCESS_REQUEST_V1_BYTES,
                8,
            ) {
                Ok(ptr) => ptr,
                Err(error) => {
                    self.poisoned = true;
                    return Err(error);
                }
            };
            let ptr = match call_alloc(&mut self.store, &self.memory, &self.alloc, len, 4) {
                Ok(p) => p,
                Err(e) => {
                    self.poisoned = true;
                    return Err(e);
                }
            };
            let req = ProcessRequestV1 {
                handle: self.handle,
                context: self.context,
                start_frame,
                frame_count: frames,
                input_ptr: 0,
                input_len_bytes: 0,
                output_ptr: ptr as u32,
                output_len_bytes: len as u32,
                parameter_ptr: parameter_allocation.as_ref().map_or(0, |value| value.ptr),
                parameter_count: parameter_allocation.as_ref().map_or(0, |value| value.count),
            }
            .encode();
            let result = (|| {
                self.memory
                    .write(&mut self.store, req_ptr, &req)
                    .map_err(|e| {
                        self.poisoned = true;
                        PluginError::Runtime(e.to_string())
                    })?;
                let status = call_guest(&mut self.store, "process", Some(frames), |store| {
                    self.process.call(store, (req_ptr as i32, req.len() as i32))
                })
                .inspect_err(|_| {
                    self.poisoned = true;
                })?;
                if status != 0 {
                    self.poisoned = true;
                    return Err(PluginError::Runtime(format!(
                        "plugin process status {status}"
                    )));
                }
                let mut out = vec![0; len];
                self.memory.read(&self.store, ptr, &mut out).map_err(|e| {
                    self.poisoned = true;
                    PluginError::Runtime(e.to_string())
                })?;
                Ok(out
                    .chunks_exact(4)
                    .map(|b| i32::from_le_bytes([b[0], b[1], b[2], b[3]]))
                    .collect())
            })();
            // The Store and its Guest heap are discarded with this Instance.
            // Do not enter Guest dealloc after Process has trapped or returned
            // an invalid result; preserve the first failure as the diagnostic.
            if self.poisoned {
                return result;
            }
            if let Err(error) = free(&mut self.store, &self.dealloc, ptr, len, 4) {
                self.poisoned = true;
                return Err(error);
            }
            if let Err(error) = free(
                &mut self.store,
                &self.dealloc,
                req_ptr,
                PROCESS_REQUEST_V1_BYTES,
                8,
            ) {
                self.poisoned = true;
                return Err(error);
            }
            if let Err(error) =
                free_parameter_table(&mut self.store, &self.dealloc, parameter_allocation)
            {
                self.poisoned = true;
                return Err(error);
            }
            result
        }

        pub fn destroy(mut self) -> Result<(), PluginError> {
            if self.poisoned {
                return Err(PluginError::Runtime(
                    "cannot destroy poisoned instance".into(),
                ));
            }
            let req = DestroyRequestV1 {
                handle: self.handle,
            }
            .encode();
            let ptr = call_alloc(
                &mut self.store,
                &self.memory,
                &self.alloc,
                DESTROY_REQUEST_V1_BYTES,
                8,
            )?;
            self.memory
                .write(&mut self.store, ptr, &req)
                .map_err(|e| PluginError::Runtime(e.to_string()))?;
            let status = call_guest(&mut self.store, "destroy", None, |store| {
                self.destroy.call(store, (ptr as i32, req.len() as i32))
            })?;
            free(&mut self.store, &self.dealloc, ptr, req.len(), 8)?;
            if status == 0 {
                Ok(())
            } else {
                Err(PluginError::Runtime(format!(
                    "plugin destroy status {status}"
                )))
            }
        }
    }

    fn call_alloc(
        store: &mut Store<State>,
        memory: &Memory,
        alloc: &wasmtime::TypedFunc<(i32, i32), i32>,
        size: usize,
        align: usize,
    ) -> Result<usize, PluginError> {
        let size = i32::try_from(size)
            .map_err(|_| PluginError::Resource("allocation too large".into()))?;
        let ptr = call_guest(store, "alloc", None, |store| {
            alloc.call(store, (size, align as i32))
        })?;
        let ptr = u32::try_from(ptr)
            .map_err(|_| PluginError::Runtime("guest allocation failed".into()))?;
        if ptr == 0 {
            return Err(PluginError::Resource(
                "guest allocation was rejected".into(),
            ));
        }
        let align = u32::try_from(align)
            .map_err(|_| PluginError::Resource("allocation alignment is too large".into()))?;
        if align == 0 || !align.is_power_of_two() || ptr % align != 0 {
            return Err(PluginError::Runtime(
                "guest allocation violated requested alignment".into(),
            ));
        }
        let size = u32::try_from(size)
            .map_err(|_| PluginError::Resource("allocation too large".into()))?;
        let available = memory.data_size(&*store) as u64;
        checked_memory_range(ptr, size, available).ok_or_else(|| {
            PluginError::Runtime("guest allocation lies outside linear memory".into())
        })?;
        Ok(ptr as usize)
    }

    struct ParameterAllocation {
        ptr: u32,
        len: usize,
        count: u32,
    }

    fn allocate_parameter_table(
        store: &mut Store<State>,
        memory: &Memory,
        alloc: &wasmtime::TypedFunc<(i32, i32), i32>,
        parameters: &[(String, PluginParameterValue)],
    ) -> Result<Option<ParameterAllocation>, PluginError> {
        if parameters.is_empty() {
            return Ok(None);
        }
        if parameters.len() > MAX_PLUGIN_PARAMETERS {
            return Err(PluginError::Resource(
                "Plugin Parameter Table exceeds 64 entries".into(),
            ));
        }
        let count = u32::try_from(parameters.len())
            .map_err(|_| PluginError::Resource("Plugin Parameter count exceeds u32".into()))?;
        let table_len = parameters
            .len()
            .checked_mul(functone_plugin_api::PARAMETER_ENTRY_V1_BYTES)
            .ok_or_else(|| {
                PluginError::Resource("Plugin Parameter Table length overflow".into())
            })?;
        let mut bytes = Vec::new();
        bytes
            .try_reserve_exact(table_len.saturating_add(parameters.len() * 80))
            .map_err(|error| {
                PluginError::Resource(format!("cannot allocate Plugin Parameter Table: {error}"))
            })?;
        bytes.resize(table_len, 0);
        let mut entries = Vec::new();
        entries
            .try_reserve_exact(parameters.len())
            .map_err(|error| {
                PluginError::Resource(format!(
                    "cannot allocate Plugin Parameter descriptors: {error}"
                ))
            })?;
        for (id, value) in parameters {
            if id.is_empty() || id.len() > 64 || id.len() > u32::MAX as usize {
                return Err(PluginError::Manifest(
                    "Plugin Parameter ID is outside the ABI limit".into(),
                ));
            }
            let id_offset = append_aligned(&mut bytes, id.as_bytes(), 1)?;
            let (tag, encoded, alignment) = match value {
                PluginParameterValue::F64(value) if value.is_finite() => (
                    ParameterValueTypeV1::F64 as u32,
                    value.to_le_bytes().to_vec(),
                    8,
                ),
                PluginParameterValue::I64(value) => (
                    ParameterValueTypeV1::I64 as u32,
                    value.to_le_bytes().to_vec(),
                    8,
                ),
                PluginParameterValue::Bool(value) => {
                    (ParameterValueTypeV1::Bool as u32, vec![u8::from(*value)], 1)
                }
                PluginParameterValue::String(value)
                    if value.len() <= MAX_PLUGIN_PARAMETER_STRING_BYTES =>
                {
                    (
                        ParameterValueTypeV1::Utf8 as u32,
                        value.as_bytes().to_vec(),
                        1,
                    )
                }
                _ => {
                    return Err(PluginError::Manifest(format!(
                        "Plugin Parameter `{id}` has an invalid or oversized value"
                    )));
                }
            };
            let value_offset = append_aligned(&mut bytes, &encoded, alignment)?;
            entries.push((id_offset, id.len(), tag, value_offset, encoded.len()));
        }
        let padded_len = bytes
            .len()
            .checked_add(7)
            .map(|length| length & !7)
            .ok_or_else(|| PluginError::Resource("Parameter Table padding overflow".into()))?;
        bytes.resize(padded_len, 0);
        let ptr = call_alloc(store, memory, alloc, bytes.len(), 8)?;
        for (index, (id_offset, id_len, tag, value_offset, value_len)) in
            entries.into_iter().enumerate()
        {
            let entry = ParameterEntryV1 {
                id_ptr: checked_guest_offset(ptr, id_offset)?,
                id_len: u32::try_from(id_len)
                    .map_err(|_| PluginError::Resource("Parameter ID length exceeds u32".into()))?,
                value_type: tag,
                value_ptr: checked_guest_offset(ptr, value_offset)?,
                value_len: u32::try_from(value_len).map_err(|_| {
                    PluginError::Resource("Parameter value length exceeds u32".into())
                })?,
                reserved: 0,
            }
            .encode();
            let start = index * functone_plugin_api::PARAMETER_ENTRY_V1_BYTES;
            bytes[start..start + entry.len()].copy_from_slice(&entry);
        }
        memory.write(store, ptr as usize, &bytes).map_err(|error| {
            PluginError::Runtime(format!("cannot write Plugin Parameter Table: {error}"))
        })?;
        Ok(Some(ParameterAllocation {
            ptr: u32::try_from(ptr)
                .map_err(|_| PluginError::Runtime("Parameter Table pointer exceeds u32".into()))?,
            len: bytes.len(),
            count,
        }))
    }

    fn append_aligned(
        bytes: &mut Vec<u8>,
        value: &[u8],
        alignment: usize,
    ) -> Result<usize, PluginError> {
        let aligned = bytes
            .len()
            .checked_add(alignment - 1)
            .map(|length| length & !(alignment - 1))
            .ok_or_else(|| {
                PluginError::Resource("Plugin Parameter Table alignment overflow".into())
            })?;
        let end = aligned
            .checked_add(value.len())
            .ok_or_else(|| PluginError::Resource("Plugin Parameter Table size overflow".into()))?;
        bytes
            .try_reserve(end.saturating_sub(bytes.len()))
            .map_err(|error| {
                PluginError::Resource(format!("cannot grow Plugin Parameter Table: {error}"))
            })?;
        bytes.resize(aligned, 0);
        let start = bytes.len();
        bytes.extend_from_slice(value);
        Ok(start)
    }

    fn checked_guest_offset(base: usize, offset: usize) -> Result<u32, PluginError> {
        let base = u32::try_from(base).map_err(|_| {
            PluginError::Resource("Plugin Parameter Table pointer exceeds u32".into())
        })?;
        let offset = u32::try_from(offset).map_err(|_| {
            PluginError::Resource("Plugin Parameter Table offset exceeds u32".into())
        })?;
        base.checked_add(offset)
            .ok_or_else(|| PluginError::Resource("Plugin Parameter Table pointer overflow".into()))
    }

    fn free_parameter_table(
        store: &mut Store<State>,
        dealloc: &wasmtime::TypedFunc<(i32, i32, i32), i32>,
        allocation: Option<ParameterAllocation>,
    ) -> Result<(), PluginError> {
        if let Some(allocation) = allocation {
            free(store, dealloc, allocation.ptr as usize, allocation.len, 8)?;
        }
        Ok(())
    }
    fn free(
        store: &mut Store<State>,
        dealloc: &wasmtime::TypedFunc<(i32, i32, i32), i32>,
        ptr: usize,
        size: usize,
        align: usize,
    ) -> Result<(), PluginError> {
        let status = call_guest(store, "dealloc", None, |store| {
            dealloc.call(store, (ptr as i32, size as i32, align as i32))
        })?;
        if status == 0 {
            Ok(())
        } else {
            Err(PluginError::Runtime(format!(
                "guest dealloc status {status}"
            )))
        }
    }

    pub use PluginInstance as PublicPluginInstance;
    pub use PluginRuntime as PublicPluginRuntime;
}

#[cfg(feature = "wasmtime")]
pub use runtime::{PublicPluginInstance as PluginInstance, PublicPluginRuntime as PluginRuntime};

pub fn validate_module_structure(_bundle: &ValidatedBundle) -> Result<(), PluginError> {
    #[cfg(feature = "wasmtime")]
    {
        PluginRuntime::new(PluginFuelLedger::default())?.validate_module_structure(_bundle)
    }
    #[cfg(not(feature = "wasmtime"))]
    {
        let _ = _bundle;
        Err(PluginError::Runtime(
            "Wasmtime support is disabled in this build".into(),
        ))
    }
}

#[cfg(all(test, feature = "wasmtime"))]
mod tests {
    use super::*;
    static TEST_INSTANCE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn fixture() -> ValidatedBundle {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/test-sine/bundle");
        validate_bundle(path).expect("checked-in WASM fixture is valid")
    }
    fn parameter_fixture() -> ValidatedBundle {
        let path =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/parameter-sine/bundle");
        validate_bundle(path).expect("checked-in parameterized WASM fixture is valid")
    }
    fn context() -> VoiceContextV1 {
        VoiceContextV1 {
            sample_rate: 48_000,
            channel_count: 1,
            voice_start_frame: 123,
            seed: 9,
            frequency_hz: 440.0,
            velocity: 0.8,
            gate_frames: 4096,
        }
    }

    #[test]
    fn real_wasm_source_is_deterministic_across_block_partitions() {
        let _guard = TEST_INSTANCE_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let bundle = fixture();
        let mut one = PluginInstance::new(&bundle, context(), DEFAULT_FUEL_PER_CALL).unwrap();
        assert!(PluginInstance::new(&bundle, context(), DEFAULT_FUEL_PER_CALL).is_err());
        let expected = one.process_source_block(0, 4096).unwrap();
        one.destroy().unwrap();
        let mut many = PluginInstance::new(&bundle, context(), DEFAULT_FUEL_PER_CALL).unwrap();
        let actual: Vec<i32> = (0..4)
            .flat_map(|block| many.process_source_block(block * 1024, 1024).unwrap())
            .collect();
        many.destroy().unwrap();
        assert_eq!(expected, actual);
        assert!(expected.iter().any(|sample| *sample != 0));
    }

    #[test]
    fn render_runtime_reuses_module_but_keeps_parameter_and_voice_state_isolated() {
        let _guard = TEST_INSTANCE_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let bundle = parameter_fixture();
        let ledger = PluginFuelLedger::default();
        let runtime = PluginRuntime::new(ledger.clone()).unwrap();
        let mut first_parameters = PluginParameterSet::new();
        first_parameters.insert("partial_count".into(), PluginParameterValue::I64(2));
        first_parameters.insert("brightness".into(), PluginParameterValue::F64(0.7));
        let first_parameters = resolve_parameters(&bundle.manifest, &first_parameters).unwrap();
        let first = {
            let mut instance = runtime
                .instantiate(
                    &bundle,
                    context(),
                    PluginFuelPolicy::default(),
                    &first_parameters,
                )
                .unwrap();
            let audio = instance.process_source_block(0, 4096).unwrap();
            instance.destroy().unwrap();
            audio
        };
        let mut changed_parameters = PluginParameterSet::new();
        changed_parameters.insert("partial_count".into(), PluginParameterValue::I64(1));
        let changed_parameters = resolve_parameters(&bundle.manifest, &changed_parameters).unwrap();
        let changed = {
            let mut instance = runtime
                .instantiate(
                    &bundle,
                    context(),
                    PluginFuelPolicy::default(),
                    &changed_parameters,
                )
                .unwrap();
            let audio = instance.process_source_block(0, 4096).unwrap();
            instance.destroy().unwrap();
            audio
        };
        let repeated = {
            let mut instance = runtime
                .instantiate(
                    &bundle,
                    context(),
                    PluginFuelPolicy::default(),
                    &first_parameters,
                )
                .unwrap();
            let audio = instance.process_source_block(0, 4096).unwrap();
            instance.destroy().unwrap();
            audio
        };
        let uncached = {
            let mut instance = PluginInstance::new_with_parameters(
                &bundle,
                context(),
                DEFAULT_FUEL_PER_CALL,
                &first_parameters,
            )
            .unwrap();
            let audio = instance.process_source_block(0, 4096).unwrap();
            instance.destroy().unwrap();
            audio
        };
        assert_ne!(first, changed);
        assert_eq!(first, repeated);
        assert_eq!(first, uncached);
        let usage = ledger.snapshot();
        assert_eq!(usage.engine_creation_count, 1);
        assert_eq!(usage.module_compile_count, 1);
        assert_eq!(usage.module_cache_misses, 1);
        assert_eq!(usage.module_cache_hits, 2);
        assert_eq!(usage.module_cache_entries, 1);
        assert_eq!(usage.module_cache_bytes, bundle.module_bytes.len() as u64);
        assert_eq!(usage.instance_count, 3);
    }

    #[test]
    fn parameterized_wasm_source_receives_static_values_and_is_block_invariant() {
        let _guard = TEST_INSTANCE_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let bundle = parameter_fixture();
        validate_module_structure(&bundle).unwrap();
        let mut supplied = PluginParameterSet::new();
        supplied.insert("partial_count".into(), PluginParameterValue::I64(2));
        supplied.insert("brightness".into(), PluginParameterValue::F64(0.7));
        let resolved = resolve_parameters(&bundle.manifest, &supplied).unwrap();
        let mut one = PluginInstance::new_with_parameters(
            &bundle,
            context(),
            DEFAULT_FUEL_PER_CALL,
            &resolved,
        )
        .unwrap();
        let expected = one.process_source_block(0, 4096).unwrap();
        one.destroy().unwrap();

        let mut many = PluginInstance::new_with_parameters(
            &bundle,
            context(),
            DEFAULT_FUEL_PER_CALL,
            &resolved,
        )
        .unwrap();
        let mut actual = many.process_source_block(0, 1024).unwrap();
        actual.extend(many.process_source_block(1024, 3072).unwrap());
        many.destroy().unwrap();
        assert_eq!(expected, actual);

        let mut changed = PluginParameterSet::new();
        changed.insert("partial_count".into(), PluginParameterValue::I64(1));
        let changed = resolve_parameters(&bundle.manifest, &changed).unwrap();
        let mut other = PluginInstance::new_with_parameters(
            &bundle,
            context(),
            DEFAULT_FUEL_PER_CALL,
            &changed,
        )
        .unwrap();
        let other_audio = other.process_source_block(0, 4096).unwrap();
        other.destroy().unwrap();
        assert_ne!(expected, other_audio);

        let mut invalid = PluginParameterSet::new();
        invalid.insert("partial_count".into(), PluginParameterValue::I64(3));
        assert!(resolve_parameters(&bundle.manifest, &invalid).is_err());
        invalid.clear();
        invalid.insert("missing".into(), PluginParameterValue::Bool(false));
        assert!(resolve_parameters(&bundle.manifest, &invalid).is_err());
    }

    #[test]
    fn manifest_rejects_unknown_duplicate_and_hash_mismatch() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/test-sine/bundle");
        let text = std::fs::read_to_string(path.join("plugin.json")).unwrap();
        assert!(
            serde_json::from_str::<ManifestV1>(&text.replace(
                "\"abi_version\": 1,",
                "\"abi_version\": 1,\n  \"surprise\": true,"
            ))
            .is_err()
        );
        assert!(
            serde_json::from_str::<ManifestV1>(&text.replace(
                "\"abi_version\": 1,",
                "\"abi_version\": 1,\n  \"abi_version\": 1,"
            ))
            .is_err()
        );
        let bundle = fixture();
        let root = temporary_bundle(&bundle.module_bytes, "hash");
        let manifest_path = root.join("plugin.json");
        let manifest = std::fs::read_to_string(&manifest_path).unwrap();
        let actual_hash = format!("{:x}", Sha256::digest(&bundle.module_bytes));
        std::fs::write(
            &manifest_path,
            manifest.replace(&actual_hash, &"00".repeat(32)),
        )
        .unwrap();
        assert!(validate_bundle(&root).is_err());
        let _ = std::fs::remove_dir_all(root);
    }

    #[cfg(unix)]
    #[test]
    fn module_symlink_is_rejected_before_hashing() {
        use std::os::unix::fs::symlink;

        let bundle = fixture();
        let root = temporary_bundle(&bundle.module_bytes, "symlink");
        let external = root.with_extension("external.wasm");
        std::fs::write(&external, &bundle.module_bytes).unwrap();
        std::fs::remove_file(root.join("plugin.wasm")).unwrap();
        symlink(&external, root.join("plugin.wasm")).unwrap();
        assert!(validate_bundle(&root).is_err());
        let _ = std::fs::remove_file(external);
        let _ = std::fs::remove_dir_all(root);
    }

    fn temporary_bundle(wasm: &[u8], id: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("functone-mp13a-{id}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("plugin.wasm"), wasm).unwrap();
        let hash = format!("{:x}", Sha256::digest(wasm));
        let manifest = format!(
            r#"{{"manifest_version":1,"plugin_id":"test.{id}","plugin_version":"1.0.0","abi_version":1,"module":"plugin.wasm","sha256":"{hash}","kind":"source","reproducibility":"pure","audio":{{"inputs":[],"outputs":[{{"id":"audio","channels":[1]}}]}},"parameters":[],"capabilities":["source"]}}"#
        );
        std::fs::write(root.join("plugin.json"), manifest).unwrap();
        root
    }

    #[test]
    fn modules_with_imports_are_rejected() {
        let imported =
            wat::parse_str(r#"(module (import "env" "f" (func)) (memory (export "memory") 1))"#)
                .unwrap();
        let root = temporary_bundle(&imported, "import");
        let bundle = validate_bundle(&root).unwrap();
        assert!(
            validate_module_structure(&bundle)
                .unwrap_err()
                .to_string()
                .contains("imports are forbidden")
        );
        let _ = std::fs::remove_dir_all(root);

        let missing = wat::parse_str(
            r#"(module (memory (export "memory") 1)
          (func (export "functone_abi_version") (result i32) i32.const 1)
          (func (export "functone_alloc") (param i32 i32) (result i32) i32.const 1024)
          (func (export "functone_dealloc") (param i32 i32 i32) (result i32) i32.const 0)
          (func (export "functone_create") (param i32 i32) (result i32) i32.const 1)
          (func (export "functone_destroy") (param i32 i32) (result i32) i32.const 0))"#,
        )
        .unwrap();
        let root = temporary_bundle(&missing, "missing");
        let bundle = validate_bundle(&root).unwrap();
        assert!(
            validate_module_structure(&bundle)
                .unwrap_err()
                .to_string()
                .contains("functone_process")
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn abi_version_and_bad_guest_allocation_are_rejected() {
        let _guard = TEST_INSTANCE_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let version = wat::parse_str(
            r#"(module (memory (export "memory") 1)
          (func (export "functone_abi_version") (result i32) i32.const 2)
          (func (export "functone_alloc") (param i32 i32) (result i32) i32.const 1024)
          (func (export "functone_dealloc") (param i32 i32 i32) (result i32) i32.const 0)
          (func (export "functone_create") (param i32 i32) (result i32) i32.const 1)
          (func (export "functone_process") (param i32 i32) (result i32) i32.const 0)
          (func (export "functone_destroy") (param i32 i32) (result i32) i32.const 0))"#,
        )
        .unwrap();
        let root = temporary_bundle(&version, "version");
        let bundle = validate_bundle(&root).unwrap();
        assert!(
            PluginInstance::new(&bundle, context(), DEFAULT_FUEL_PER_CALL)
                .err()
                .unwrap()
                .to_string()
                .contains("guest ABI version mismatch")
        );
        let _ = std::fs::remove_dir_all(root);

        let bad_pointer = wat::parse_str(
            r#"(module (memory (export "memory") 1)
          (func (export "functone_abi_version") (result i32) i32.const 1)
          (func (export "functone_alloc") (param i32 i32) (result i32) i32.const 65530)
          (func (export "functone_dealloc") (param i32 i32 i32) (result i32) i32.const 0)
          (func (export "functone_create") (param i32 i32) (result i32) i32.const 1)
          (func (export "functone_process") (param i32 i32) (result i32) i32.const 0)
          (func (export "functone_destroy") (param i32 i32) (result i32) i32.const 0))"#,
        )
        .unwrap();
        let root = temporary_bundle(&bad_pointer, "badalloc");
        let bundle = validate_bundle(&root).unwrap();
        assert!(PluginInstance::new(&bundle, context(), DEFAULT_FUEL_PER_CALL).is_err());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn fuel_trap_poisons_only_the_plugin_instance() {
        let _guard = TEST_INSTANCE_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let wasm = wat::parse_str(r#"(module
          (memory (export "memory") 1)
          (func (export "functone_abi_version") (result i32) i32.const 1)
          (func (export "functone_alloc") (param i32 i32) (result i32) i32.const 1024)
          (func (export "functone_dealloc") (param i32 i32 i32) (result i32) i32.const 0)
          (func (export "functone_create") (param i32 i32) (result i32) i32.const 1)
          (func (export "functone_process") (param i32 i32) (result i32) (loop $l br $l) i32.const 0)
          (func (export "functone_destroy") (param i32 i32) (result i32) i32.const 0))"#).unwrap();
        let root = temporary_bundle(&wasm, "fuel");
        let bundle = validate_bundle(&root).unwrap();
        let ledger = PluginFuelLedger::default();
        let runtime = PluginRuntime::new(ledger).unwrap();
        let mut bad = runtime
            .instantiate(
                &bundle,
                context(),
                PluginFuelPolicy {
                    per_call: 1000,
                    ..PluginFuelPolicy::default()
                },
                &[],
            )
            .unwrap();
        let error = bad.process_source_block(0, 16).unwrap_err();
        assert_eq!(
            error.fuel_diagnostic().map(|value| value.stage.as_str()),
            Some("process"),
            "{error:?}"
        );
        assert!(
            bad.process_source_block(16, 16)
                .unwrap_err()
                .to_string()
                .contains("poisoned")
        );
        drop(bad);
        let good = fixture();
        let mut independent = runtime
            .instantiate(&good, context(), PluginFuelPolicy::default(), &[])
            .unwrap();
        assert!(
            independent
                .process_source_block(0, 16)
                .unwrap()
                .iter()
                .any(|v| *v != 0)
        );
        independent.destroy().unwrap();
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn render_module_cache_has_finite_entry_and_wasm_byte_limits() {
        let _guard = TEST_INSTANCE_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let wasm = wat::parse_str(
            r#"(module
              (memory (export "memory") 1)
              (func (export "functone_abi_version") (result i32) i32.const 1)
              (func (export "functone_alloc") (param i32 i32) (result i32) i32.const 1024)
              (func (export "functone_dealloc") (param i32 i32 i32) (result i32) i32.const 0)
              (func (export "functone_create") (param i32 i32) (result i32) i32.const 1)
              (func (export "functone_process") (param i32 i32) (result i32) i32.const 0)
              (func (export "functone_destroy") (param i32 i32) (result i32) i32.const 0))"#,
        )
        .unwrap();
        let ledger = PluginFuelLedger::default();
        let runtime = PluginRuntime::new(ledger.clone()).unwrap();
        let mut roots = Vec::new();
        for index in 0..=MAX_COMPILED_MODULE_CACHE_ENTRIES {
            let root = temporary_bundle(&wasm, &format!("cache-{index}"));
            let bundle = validate_bundle(&root).unwrap();
            runtime.validate_module_structure(&bundle).unwrap();
            roots.push(root);
        }
        let usage = ledger.snapshot();
        assert_eq!(usage.module_compile_count, 5);
        assert_eq!(usage.module_cache_misses, 5);
        assert_eq!(usage.module_cache_evictions, 1);
        assert_eq!(
            usage.module_cache_entries,
            MAX_COMPILED_MODULE_CACHE_ENTRIES as u64
        );
        assert!(usage.module_cache_bytes <= MAX_COMPILED_MODULE_CACHE_BYTES as u64);
        for root in roots {
            let _ = std::fs::remove_dir_all(root);
        }
    }

    #[test]
    fn process_failure_is_not_masked_by_a_later_dealloc_trap() {
        let _guard = TEST_INSTANCE_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let wasm = wat::parse_str(
            r#"(module
              (memory (export "memory") 1)
              (func (export "functone_abi_version") (result i32) i32.const 1)
              (func (export "functone_alloc") (param i32 i32) (result i32) i32.const 1024)
              (func (export "functone_dealloc") (param i32 i32 i32) (result i32)
                local.get 1 i32.const 64 i32.eq if unreachable end
                i32.const 0)
              (func (export "functone_create") (param i32 i32) (result i32) i32.const 1)
              (func (export "functone_process") (param i32 i32) (result i32) i32.const 17)
              (func (export "functone_destroy") (param i32 i32) (result i32) i32.const 0))"#,
        )
        .unwrap();
        let root = temporary_bundle(&wasm, "deallocmask");
        let bundle = validate_bundle(&root).unwrap();
        let mut instance = PluginInstance::new(&bundle, context(), DEFAULT_FUEL_PER_CALL).unwrap();
        let error = instance.process_source_block(0, 16).unwrap_err();
        assert!(
            error.to_string().contains("plugin process status 17"),
            "{error}"
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn fuel_policy_is_bounded_and_reports_actual_export_usage() {
        let _guard = TEST_INSTANCE_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        assert_eq!(PluginFuelPolicy::default().per_call, DEFAULT_FUEL_PER_CALL);
        assert!(
            PluginFuelPolicy {
                per_call: 0,
                ..PluginFuelPolicy::default()
            }
            .validate()
            .is_err()
        );
        assert!(
            PluginFuelPolicy {
                per_call: MAX_FUEL_PER_CALL + 1,
                ..PluginFuelPolicy::default()
            }
            .validate()
            .is_err()
        );
        let bundle = fixture();
        let ledger = PluginFuelLedger::default();
        let mut instance = PluginInstance::new_with_policy_and_parameters(
            &bundle,
            context(),
            PluginFuelPolicy::default(),
            ledger.clone(),
            &[],
        )
        .unwrap();
        instance.process_source_block(0, 128).unwrap();
        instance.destroy().unwrap();
        let usage = ledger.snapshot();
        assert_eq!(usage.instance_count, 1);
        assert_eq!(usage.process_call_count, 1);
        assert!(usage.create_fuel > 0);
        assert!(usage.process_fuel > 0);
        assert!(usage.destroy_fuel > 0);
        assert!(usage.allocation_fuel > 0);
        assert_eq!(
            usage.total_consumed,
            usage.create_fuel
                + usage.process_fuel
                + usage.destroy_fuel
                + usage.allocation_fuel
                + usage.other_fuel
        );
        assert!(usage.module_compile_nanoseconds > 0);
        assert!(usage.instance_initialization_nanoseconds > 0);
    }

    #[test]
    fn project_fuel_budget_is_cumulative_across_plugin_instances() {
        let _guard = TEST_INSTANCE_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let bundle = fixture();
        let ledger = PluginFuelLedger::default();
        let policy = PluginFuelPolicy {
            per_project: 1,
            ..PluginFuelPolicy::default()
        };
        let error = match PluginInstance::new_with_policy_and_parameters(
            &bundle,
            context(),
            policy,
            ledger.clone(),
            &[],
        ) {
            Ok(_) => panic!("one Fuel cannot cover the first Guest allocation"),
            Err(error) => error,
        };
        let diagnostic = error
            .fuel_diagnostic()
            .expect("Fuel exhaustion is classified");
        assert_eq!(diagnostic.project_fuel_limit, 1);
        assert_eq!(diagnostic.stage, "abi_version");
        assert!(diagnostic.consumed_fuel <= 1);
        assert!(ledger.snapshot().total_consumed <= 1);
    }

    #[test]
    fn memory_limit_rejects_oversized_guest_memory() {
        let _guard = TEST_INSTANCE_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let wasm = wat::parse_str(
            r#"(module (memory (export "memory") 1025)
          (func (export "functone_abi_version") (result i32) i32.const 1)
          (func (export "functone_alloc") (param i32 i32) (result i32) i32.const 1024)
          (func (export "functone_dealloc") (param i32 i32 i32) (result i32) i32.const 0)
          (func (export "functone_create") (param i32 i32) (result i32) i32.const 1)
          (func (export "functone_process") (param i32 i32) (result i32) i32.const 0)
          (func (export "functone_destroy") (param i32 i32) (result i32) i32.const 0))"#,
        )
        .unwrap();
        let root = temporary_bundle(&wasm, "memory");
        let bundle = validate_bundle(&root).unwrap();
        assert!(PluginInstance::new(&bundle, context(), DEFAULT_FUEL_PER_CALL).is_err());
        let _ = std::fs::remove_dir_all(root);
    }
}

#[cfg(feature = "wasmtime")]
fn check_wasm_exports(module: &wasmtime::Module) -> Result<(), PluginError> {
    use wasmtime::{ExternType, ValType};
    if !matches!(module.get_export("memory"), Some(ExternType::Memory(ref ty)) if !ty.is_64() && !ty.is_shared())
    {
        return Err(PluginError::Module(
            "missing or invalid memory export".into(),
        ));
    }
    for (name, params, results) in [
        ("functone_abi_version", 0, 1),
        ("functone_alloc", 2, 1),
        ("functone_dealloc", 3, 1),
        ("functone_create", 2, 1),
        ("functone_process", 2, 1),
        ("functone_destroy", 2, 1),
    ] {
        let ty = match module.get_export(name) {
            Some(ExternType::Func(ty)) => ty,
            _ => {
                return Err(PluginError::Module(format!(
                    "missing or invalid function export {name}"
                )));
            }
        };
        if ty.params().count() != params
            || ty.results().count() != results
            || ty.params().any(|p| !matches!(p, ValType::I32))
            || ty.results().any(|r| !matches!(r, ValType::I32))
        {
            return Err(PluginError::Module(format!(
                "wrong function signature for {name}"
            )));
        }
    }
    Ok(())
}
