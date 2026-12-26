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
}

impl std::fmt::Display for PluginError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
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
    use std::sync::atomic::{AtomicBool, Ordering};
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

    struct State {
        limits: StoreLimits,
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
        fuel_per_call: u64,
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
            if fuel_per_call == 0 {
                return Err(PluginError::Resource("fuel must be positive".into()));
            }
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
            let engine = configured_engine()?;
            let module = Module::new(&engine, &bundle.module_bytes)
                .map_err(|e| PluginError::Module(e.to_string()))?;
            if module.imports().next().is_some() {
                return Err(PluginError::Module("plugin imports are forbidden".into()));
            }
            check_wasm_exports(&module)?;
            let mut store = Store::new(
                &engine,
                State {
                    limits: StoreLimitsBuilder::new()
                        .memory_size(MAX_PLUGIN_MEMORY_BYTES)
                        .memories(1)
                        .instances(1)
                        .tables(1)
                        .table_elements(10_000)
                        .build(),
                },
            );
            store.limiter(|s| &mut s.limits);
            store
                .set_fuel(fuel_per_call)
                .map_err(|e| PluginError::Runtime(e.to_string()))?;
            let linker = Linker::new(&engine);
            let instance = linker
                .instantiate(&mut store, &module)
                .map_err(|e| PluginError::Runtime(e.to_string()))?;
            let memory = instance
                .get_memory(&mut store, "memory")
                .ok_or_else(|| PluginError::Module("memory export has wrong type".into()))?;
            let abi = instance
                .get_typed_func::<(), i32>(&mut store, "functone_abi_version")
                .map_err(|e| PluginError::Module(e.to_string()))?;
            store
                .set_fuel(fuel_per_call)
                .map_err(|e| PluginError::Runtime(e.to_string()))?;
            if abi
                .call(&mut store, ())
                .map_err(|e| PluginError::Runtime(e.to_string()))? as u32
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
                allocate_parameter_table(&mut store, &memory, &alloc, &parameters, fuel_per_call)?;
            let req = CreateRequestV1 {
                context,
                parameter_ptr: parameter_allocation.as_ref().map_or(0, |value| value.ptr),
                parameter_count: parameter_allocation.as_ref().map_or(0, |value| value.count),
            }
            .encode();
            let ptr = call_alloc(&mut store, &memory, &alloc, req.len(), 8, fuel_per_call)?;
            memory
                .write(&mut store, ptr, &req)
                .map_err(|e| PluginError::Runtime(e.to_string()))?;
            store
                .set_fuel(fuel_per_call)
                .map_err(|e| PluginError::Runtime(e.to_string()))?;
            let handle_result = create
                .call(&mut store, (ptr as i32, req.len() as i32))
                .map_err(|e| PluginError::Runtime(e.to_string()));
            let free_request = free(&mut store, &dealloc, ptr, req.len(), 8, fuel_per_call);
            let free_parameters =
                free_parameter_table(&mut store, &dealloc, parameter_allocation, fuel_per_call);
            let handle = handle_result? as u32;
            free_request?;
            free_parameters?;
            if handle == 0 {
                return Err(PluginError::Runtime(
                    "functone_create returned invalid handle".into(),
                ));
            }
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
                fuel_per_call,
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
                self.fuel_per_call,
            ) {
                Ok(value) => value,
                Err(error) => {
                    if matches!(&error, PluginError::Runtime(_)) {
                        self.poisoned = true;
                    }
                    return Err(error);
                }
            };
            let req_ptr = match call_alloc(
                &mut self.store,
                &self.memory,
                &self.alloc,
                PROCESS_REQUEST_V1_BYTES,
                8,
                self.fuel_per_call,
            ) {
                Ok(ptr) => ptr,
                Err(error) => {
                    let _ = free_parameter_table(
                        &mut self.store,
                        &self.dealloc,
                        parameter_allocation,
                        self.fuel_per_call,
                    );
                    if matches!(&error, PluginError::Runtime(_)) {
                        self.poisoned = true;
                    }
                    return Err(error);
                }
            };
            let ptr = match call_alloc(
                &mut self.store,
                &self.memory,
                &self.alloc,
                len,
                4,
                self.fuel_per_call,
            ) {
                Ok(p) => p,
                Err(e) => {
                    let _ = free(
                        &mut self.store,
                        &self.dealloc,
                        req_ptr,
                        PROCESS_REQUEST_V1_BYTES,
                        8,
                        self.fuel_per_call,
                    );
                    let _ = free_parameter_table(
                        &mut self.store,
                        &self.dealloc,
                        parameter_allocation,
                        self.fuel_per_call,
                    );
                    if matches!(&e, PluginError::Runtime(_)) {
                        self.poisoned = true;
                    }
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
                self.store
                    .set_fuel(self.fuel_per_call)
                    .map_err(|e| PluginError::Runtime(e.to_string()))?;
                let status = self
                    .process
                    .call(&mut self.store, (req_ptr as i32, req.len() as i32))
                    .map_err(|e| {
                        self.poisoned = true;
                        PluginError::Runtime(e.to_string())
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
            let free_out = free(
                &mut self.store,
                &self.dealloc,
                ptr,
                len,
                4,
                self.fuel_per_call,
            );
            let free_req = free(
                &mut self.store,
                &self.dealloc,
                req_ptr,
                PROCESS_REQUEST_V1_BYTES,
                8,
                self.fuel_per_call,
            );
            let free_parameters = free_parameter_table(
                &mut self.store,
                &self.dealloc,
                parameter_allocation,
                self.fuel_per_call,
            );
            if free_out.is_err() || free_req.is_err() || free_parameters.is_err() {
                self.poisoned = true;
                return Err(free_out
                    .err()
                    .or_else(|| free_req.err())
                    .or_else(|| free_parameters.err())
                    .unwrap());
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
                self.fuel_per_call,
            )?;
            self.memory
                .write(&mut self.store, ptr, &req)
                .map_err(|e| PluginError::Runtime(e.to_string()))?;
            self.store
                .set_fuel(self.fuel_per_call)
                .map_err(|e| PluginError::Runtime(e.to_string()))?;
            let status = self
                .destroy
                .call(&mut self.store, (ptr as i32, req.len() as i32))
                .map_err(|e| PluginError::Runtime(e.to_string()))?;
            free(
                &mut self.store,
                &self.dealloc,
                ptr,
                req.len(),
                8,
                self.fuel_per_call,
            )?;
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
        fuel: u64,
    ) -> Result<usize, PluginError> {
        let size = i32::try_from(size)
            .map_err(|_| PluginError::Resource("allocation too large".into()))?;
        store
            .set_fuel(fuel)
            .map_err(|e| PluginError::Runtime(e.to_string()))?;
        let ptr = alloc
            .call(&mut *store, (size, align as i32))
            .map_err(|e| PluginError::Runtime(e.to_string()))?;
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
        fuel: u64,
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
        let ptr = call_alloc(store, memory, alloc, bytes.len(), 8, fuel)?;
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
        fuel: u64,
    ) -> Result<(), PluginError> {
        if let Some(allocation) = allocation {
            free(
                store,
                dealloc,
                allocation.ptr as usize,
                allocation.len,
                8,
                fuel,
            )?;
        }
        Ok(())
    }
    fn free(
        store: &mut Store<State>,
        dealloc: &wasmtime::TypedFunc<(i32, i32, i32), i32>,
        ptr: usize,
        size: usize,
        align: usize,
        fuel: u64,
    ) -> Result<(), PluginError> {
        store
            .set_fuel(fuel)
            .map_err(|e| PluginError::Runtime(e.to_string()))?;
        let status = dealloc
            .call(store, (ptr as i32, size as i32, align as i32))
            .map_err(|e| PluginError::Runtime(e.to_string()))?;
        if status == 0 {
            Ok(())
        } else {
            Err(PluginError::Runtime(format!(
                "guest dealloc status {status}"
            )))
        }
    }

    pub use PluginInstance as PublicPluginInstance;
}

#[cfg(feature = "wasmtime")]
pub use runtime::PublicPluginInstance as PluginInstance;

pub fn validate_module_structure(_bundle: &ValidatedBundle) -> Result<(), PluginError> {
    #[cfg(feature = "wasmtime")]
    {
        use wasmtime::{Config, Engine, Module};
        let mut config = Config::new();
        config.consume_fuel(true);
        let engine = Engine::new(&config).map_err(|e| PluginError::Runtime(e.to_string()))?;
        let module = Module::new(&engine, &_bundle.module_bytes)
            .map_err(|e| PluginError::Module(e.to_string()))?;
        if module.imports().next().is_some() {
            return Err(PluginError::Module("plugin imports are forbidden".into()));
        }
        check_wasm_exports(&module)?;
        Ok(())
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
        let _guard = TEST_INSTANCE_LOCK.lock().unwrap();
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
    fn parameterized_wasm_source_receives_static_values_and_is_block_invariant() {
        let _guard = TEST_INSTANCE_LOCK.lock().unwrap();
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
        let _guard = TEST_INSTANCE_LOCK.lock().unwrap();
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
        let _guard = TEST_INSTANCE_LOCK.lock().unwrap();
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
        let mut bad = PluginInstance::new(&bundle, context(), 1000).unwrap();
        assert!(bad.process_source_block(0, 16).is_err());
        assert!(
            bad.process_source_block(16, 16)
                .unwrap_err()
                .to_string()
                .contains("poisoned")
        );
        drop(bad);
        let good = fixture();
        let mut independent = PluginInstance::new(&good, context(), DEFAULT_FUEL_PER_CALL).unwrap();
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
    fn memory_limit_rejects_oversized_guest_memory() {
        let _guard = TEST_INSTANCE_LOCK.lock().unwrap();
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
