//! Restricted Project Format v2 scheduler for persistent ABI v2 Instruments.
//! This is a separate reader and renderer; the v1 parser/runtime are untouched.
#![cfg_attr(
    not(feature = "plugin-wasmtime"),
    allow(dead_code, unused_assignments, unused_variables)
)]

use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Read,
    path::{Path, PathBuf},
    time::Instant,
};

use functone_core::{PcmFormat, SampleRate};
#[cfg(feature = "plugin-wasmtime")]
use functone_core::{Sample, encode_wav};
use serde::Deserialize;
use serde::de::{DeserializeSeed, MapAccess, SeqAccess, Visitor};
use sha2::{Digest, Sha256};

const MAX_PROJECT_BYTES: u64 = 16 * 1024 * 1024;
const MAX_VERSION_PROBE_BYTES: u64 = 64 * 1024 * 1024;
const MAX_NODES: usize = 16;
const MAX_EVENT_PRODUCERS: usize = 16;
const MAX_PROJECT_EVENTS: usize = 100_000;
const MAX_PROJECT_OUTPUTS: usize = 16;
const MAX_PARAMETERS_PER_INSTRUMENT: usize = 64;
const MAX_BLOCK: u64 = 4096;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ProjectV2 {
    format_version: u32,
    settings: SettingsV2,
    nodes: Vec<NodeV2>,
    connections: Vec<ConnectionV2>,
    #[serde(default)]
    audio_connections: Vec<AudioConnectionV2>,
    outputs: Vec<OutputV2>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ProjectV3 {
    format_version: u32,
    settings: SettingsV2,
    nodes: Vec<NodeV2>,
    connections: Vec<ConnectionV2>,
    #[serde(default)]
    audio_connections: Vec<AudioConnectionV2>,
    outputs: Vec<OutputV2>,
    #[serde(default)]
    data_bindings: Vec<InlineDataBindingV3>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct InlineDataBindingV3 {
    node_id: String,
    asset_id: String,
    #[serde(default)]
    encoding: Option<InlineDataEncodingV3>,
    #[serde(default)]
    payload: Option<String>,
    #[serde(default, deserialize_with = "deserialize_optional_file_source_v3")]
    source: Option<FileDataSourceV3>,
    #[serde(default, deserialize_with = "deserialize_optional_binding_hash")]
    sha256: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
enum FileDataSourceV3 {
    LocalFile { path: String },
    BundleFile { path: String },
}

fn deserialize_optional_file_source_v3<'de, D>(
    deserializer: D,
) -> Result<Option<FileDataSourceV3>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    FileDataSourceV3::deserialize(deserializer).map(Some)
}

fn deserialize_optional_binding_hash<'de, D>(deserializer: D) -> Result<Option<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    String::deserialize(deserializer).map(Some)
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
enum InlineDataEncodingV3 {
    Utf8,
    Base64,
}

const MAX_INLINE_ENCODED_BYTES: usize = 12 * 1024 * 1024;
const MAX_INLINE_BINDINGS: usize = 64;
const MAX_INLINE_TRANSIENT_BYTES: usize = 64 * 1024 * 1024;

#[derive(Deserialize)]
struct VersionProbe {
    format_version: u32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SettingsV2 {
    sample_rate: u32,
    output_frames: u64,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
enum NodeV2 {
    EventProducer {
        id: String,
        events: Vec<EventV2>,
    },
    PluginInstrument {
        id: String,
        plugin_id: String,
        plugin_version: String,
        module_sha256: String,
        seed: u64,
        #[serde(default)]
        parameters: Vec<ParameterV2>,
    },
    PluginAudio {
        id: String,
        plugin_id: String,
        plugin_version: String,
        module_sha256: String,
        seed: u64,
        #[serde(default)]
        parameters: Vec<ParameterV2>,
    },
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ParameterV2 {
    id: String,
    value: ParameterValueV2,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(untagged)]
enum ParameterValueV2 {
    Bool(bool),
    Integer(i64),
    Float(f64),
    String(String),
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct EventV2 {
    absolute_frame: u64,
    sequence: u32,
    event_type: String,
    #[serde(default)]
    note_id: u64,
    #[serde(default)]
    #[serde(deserialize_with = "present_value")]
    frequency_hz: Option<f64>,
    #[serde(default, deserialize_with = "present_value")]
    velocity: Option<f64>,
    #[serde(default, deserialize_with = "present_value")]
    intensity: Option<f64>,
    #[serde(default, deserialize_with = "present_value")]
    choke_class: Option<u32>,
    #[serde(default, deserialize_with = "present_value")]
    position: Option<f64>,
    #[serde(default, deserialize_with = "present_value")]
    ramp_frames: Option<u64>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct StandaloneEventSequenceV2 {
    events: Vec<EventV2>,
}

struct NoDuplicateKeys;

impl<'de> DeserializeSeed<'de> for NoDuplicateKeys {
    type Value = ();

    fn deserialize<D>(self, deserializer: D) -> Result<Self::Value, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        deserializer.deserialize_any(NoDuplicateKeyVisitor)
    }
}

struct NoDuplicateKeyVisitor;

impl<'de> Visitor<'de> for NoDuplicateKeyVisitor {
    type Value = ();

    fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("a JSON value without duplicate object keys")
    }

    fn visit_bool<E>(self, _value: bool) -> Result<Self::Value, E> {
        Ok(())
    }

    fn visit_i64<E>(self, _value: i64) -> Result<Self::Value, E> {
        Ok(())
    }

    fn visit_u64<E>(self, _value: u64) -> Result<Self::Value, E> {
        Ok(())
    }

    fn visit_f64<E>(self, _value: f64) -> Result<Self::Value, E> {
        Ok(())
    }

    fn visit_str<E>(self, _value: &str) -> Result<Self::Value, E> {
        Ok(())
    }

    fn visit_string<E>(self, _value: String) -> Result<Self::Value, E> {
        Ok(())
    }

    fn visit_unit<E>(self) -> Result<Self::Value, E> {
        Ok(())
    }

    fn visit_none<E>(self) -> Result<Self::Value, E> {
        Ok(())
    }

    fn visit_some<D>(self, deserializer: D) -> Result<Self::Value, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        NoDuplicateKeys.deserialize(deserializer)
    }

    fn visit_seq<A>(self, mut sequence: A) -> Result<Self::Value, A::Error>
    where
        A: SeqAccess<'de>,
    {
        while sequence.next_element_seed(NoDuplicateKeys)?.is_some() {}
        Ok(())
    }

    fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
    where
        A: MapAccess<'de>,
    {
        let mut keys = BTreeSet::new();
        while let Some(key) = map.next_key::<String>()? {
            if !keys.insert(key.clone()) {
                return Err(serde::de::Error::custom(format!(
                    "duplicate JSON object key `{key}`"
                )));
            }
            map.next_value_seed(NoDuplicateKeys)?;
        }
        Ok(())
    }
}

fn reject_duplicate_json_keys(bytes: &[u8]) -> Result<(), String> {
    let mut deserializer = serde_json::Deserializer::from_slice(bytes);
    NoDuplicateKeys
        .deserialize(&mut deserializer)
        .map_err(|error| format!("invalid standalone Event JSON: {error}"))?;
    deserializer
        .end()
        .map_err(|error| format!("invalid standalone Event JSON: {error}"))
}

// Missing fields use the default. An explicit JSON null is not a number.
fn present_value<'de, T: Deserialize<'de>, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<T>, D::Error> {
    T::deserialize(deserializer).map(Some)
}

fn decode_base64_bounded(input: &str, limit: usize) -> Result<Vec<u8>, String> {
    let encoded = input.as_bytes();
    let decoded_len = base64_decoded_size(input)?;
    if decoded_len == 0 || decoded_len > limit {
        return Err("Base64 decoded Data is empty or exceeds its size limit".into());
    }
    let mut output = Vec::new();
    output
        .try_reserve_exact(decoded_len)
        .map_err(|_| "cannot allocate bounded Base64 Data")?;
    for (group_index, chunk) in encoded.chunks_exact(4).enumerate() {
        let last = group_index + 1 == encoded.len() / 4;
        let a = base64_value(chunk[0]).ok_or("Base64 Data contains an invalid character")?;
        let b = base64_value(chunk[1]).ok_or("Base64 Data contains an invalid character")?;
        let c = if chunk[2] == b'=' {
            0
        } else {
            base64_value(chunk[2]).ok_or("Base64 Data contains an invalid character")?
        };
        let d = if chunk[3] == b'=' {
            0
        } else {
            base64_value(chunk[3]).ok_or("Base64 Data contains an invalid character")?
        };
        if (!last && chunk[3] == b'=')
            || (chunk[2] == b'=' && chunk[3] != b'=')
            || (chunk[2] == b'=' && b & 0x0f != 0)
            || (chunk[3] == b'=' && chunk[2] != b'=' && c & 0x03 != 0)
        {
            return Err("Base64 Data has non-canonical padding".into());
        }
        output.push((a << 2) | (b >> 4));
        if chunk[2] != b'=' {
            output.push((b << 4) | (c >> 2));
        }
        if chunk[3] != b'=' {
            output.push((c << 6) | d);
        }
    }
    if output.len() != decoded_len {
        return Err("Base64 decoded size mismatch".into());
    }
    Ok(output)
}

fn base64_decoded_size(input: &str) -> Result<usize, String> {
    let encoded = input.as_bytes();
    if encoded.len() > MAX_INLINE_ENCODED_BYTES || encoded.len() % 4 != 0 {
        return Err("Base64 Data has invalid length or exceeds the inline limit".into());
    }
    let padding = encoded
        .iter()
        .rev()
        .take_while(|byte| **byte == b'=')
        .count();
    if padding > 2 {
        return Err("Base64 Data has invalid padding".into());
    }
    encoded
        .len()
        .checked_div(4)
        .and_then(|groups| groups.checked_mul(3))
        .and_then(|bytes| bytes.checked_sub(padding))
        .ok_or_else(|| "Base64 decoded size overflow".to_owned())
}

fn decode_inline_payload(binding: &InlineDataBindingV3) -> Result<Vec<u8>, String> {
    let encoding = binding
        .encoding
        .ok_or("inline Data binding is missing its encoding")?;
    let text = binding
        .payload
        .as_deref()
        .ok_or("inline Data binding is missing its payload")?;
    let payload = match encoding {
        InlineDataEncodingV3::Utf8 => {
            let mut bytes = Vec::new();
            bytes
                .try_reserve_exact(text.len())
                .map_err(|_| "cannot allocate bounded UTF-8 Data")?;
            bytes.extend_from_slice(text.as_bytes());
            bytes
        }
        InlineDataEncodingV3::Base64 => decode_base64_bounded(text, MAX_INLINE_ENCODED_BYTES)?,
    };
    validate_binding_hash(binding, &payload)?;
    Ok(payload)
}

fn validate_binding_hash(binding: &InlineDataBindingV3, bytes: &[u8]) -> Result<(), String> {
    let actual = format!("{:x}", Sha256::digest(bytes));
    if binding
        .sha256
        .as_ref()
        .is_some_and(|expected| !expected.eq_ignore_ascii_case(&actual))
    {
        return Err(format!(
            "Data binding `{}` SHA-256 mismatch",
            binding.asset_id
        ));
    }
    Ok(())
}

fn base64_value(byte: u8) -> Option<u8> {
    match byte {
        b'A'..=b'Z' => Some(byte - b'A'),
        b'a'..=b'z' => Some(byte - b'a' + 26),
        b'0'..=b'9' => Some(byte - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ConnectionV2 {
    event_node: String,
    event_port: String,
    instrument_node: String,
    instrument_port: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct AudioConnectionV2 {
    source_node: String,
    source_port: String,
    target_node: String,
    target_port: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct OutputV2 {
    id: String,
    nodes: Vec<String>,
}

#[derive(Clone, Debug)]
struct ProducerV2 {
    events: Vec<EventV2>,
}

#[derive(Clone, Debug)]
struct InstrumentV2 {
    id: String,
    plugin_id: String,
    plugin_version: String,
    module_sha256: String,
    seed: u64,
    parameters: Vec<ParameterV2>,
    producer: String,
}

#[derive(Clone, Debug)]
struct AudioPluginV2 {
    id: String,
    plugin_id: String,
    plugin_version: String,
    module_sha256: String,
    seed: u64,
    parameters: Vec<ParameterV2>,
    input: String,
}

#[derive(Debug)]
struct ValidatedProjectV2 {
    format_version: u32,
    settings: SettingsV2,
    producers: BTreeMap<String, ProducerV2>,
    instruments: BTreeMap<String, InstrumentV2>,
    audio_plugins: BTreeMap<String, AudioPluginV2>,
    audio_order: Vec<String>,
    outputs: BTreeMap<String, Vec<String>>,
    data_bindings: BTreeMap<String, Vec<InlineDataBindingV3>>,
    local_data_root: Option<PathBuf>,
}

#[cfg(feature = "plugin-wasmtime")]
enum ProjectBundle {
    V2(Box<functone_plugin_host::ValidatedBundleV2>),
    V3(Box<functone_plugin_host::ValidatedBundleV3>),
}

#[cfg(feature = "plugin-wasmtime")]
impl ProjectBundle {
    fn manifest(&self) -> &functone_plugin_host::ManifestV2 {
        match self {
            Self::V2(bundle) => &bundle.manifest,
            Self::V3(bundle) => &bundle.abi_v2_bundle.manifest,
        }
    }

    fn validate_assets(
        &self,
        assets: &[functone_plugin_host::InstrumentAssetV2],
    ) -> Result<(), String> {
        match self {
            Self::V2(_) if assets.is_empty() => Ok(()),
            Self::V2(_) => Err("static Data bindings require an ABI v2 Manifest v3 bundle".into()),
            Self::V3(bundle) => functone_plugin_host::validate_create_assets_v3(bundle, assets)
                .map_err(|error| error.to_string()),
        }
    }

    fn create_identity(
        &self,
        assets: &[functone_plugin_host::InstrumentAssetV2],
    ) -> Option<String> {
        let Self::V3(bundle) = self else {
            return None;
        };
        let mut sorted = assets.iter().collect::<Vec<_>>();
        sorted.sort_by(|left, right| left.id.cmp(&right.id));
        let mut digest = Sha256::new();
        digest.update(bundle.manifest_sha256.as_bytes());
        digest.update(bundle.module_sha256.as_bytes());
        for asset in sorted {
            digest.update((asset.id.len() as u64).to_le_bytes());
            digest.update(asset.id.as_bytes());
            digest.update(asset.kind.to_le_bytes());
            digest.update(Sha256::digest(&asset.bytes));
        }
        Some(format!("{:x}", digest.finalize()))
    }

    fn assets(
        &self,
        bindings: &[InlineDataBindingV3],
        local_data_root: Option<&Path>,
    ) -> Result<Vec<functone_plugin_host::InstrumentAssetV2>, String> {
        match self {
            Self::V2(_) if !bindings.is_empty() => {
                Err("static Data bindings require an ABI v2 Manifest v3 bundle".into())
            }
            Self::V2(_) => Ok(Vec::new()),
            Self::V3(bundle) => {
                let mut result = Vec::new();
                let mut total_bytes = 0usize;
                let mut encoded_inline_bytes = 0usize;
                for binding in bindings {
                    let declaration = bundle
                        .manifest
                        .data_assets
                        .iter()
                        .find(|item| item.id == binding.asset_id)
                        .ok_or_else(|| {
                            format!(
                                "Node data binding `{}` is not declared by Manifest v3",
                                binding.asset_id
                            )
                        })?;
                    let remaining = (bundle.manifest.resources.max_assets_bytes as usize)
                        .min(functone_plugin_api::v2::MAX_ASSET_BYTES as usize)
                        .checked_sub(total_bytes)
                        .ok_or("Create Asset aggregate exceeds Manifest limit")?;
                    let bytes = match &binding.source {
                        None => {
                            encoded_inline_bytes = encoded_inline_bytes
                                .checked_add(binding.payload.as_ref().map_or(0, String::len))
                                .ok_or("inline encoded byte count overflow")?;
                            decode_inline_payload(binding)?
                        }
                        Some(FileDataSourceV3::LocalFile { path }) => {
                            let root = local_data_root.ok_or_else(|| {
                                format!(
                                    "Node file Data `{}` requires --plugin-data-root",
                                    binding.asset_id
                                )
                            })?;
                            let limit = remaining.min(declaration.max_bytes as usize);
                            crate::plugin_data::read_bounded_regular_file(root, path, limit)
                                .map_err(|error| {
                                    format!(
                                        "Node file Data `{}` could not be resolved: {error}",
                                        binding.asset_id
                                    )
                                })?
                        }
                        Some(FileDataSourceV3::BundleFile { path }) => {
                            let declared = declaration.bundle_file.as_deref().ok_or_else(|| {
                                format!(
                                    "Manifest data asset `{}` does not authorize a Bundle file",
                                    binding.asset_id
                                )
                            })?;
                            if declared != path {
                                return Err(format!(
                                    "Bundle file binding `{}` does not match the Manifest-authorized path",
                                    binding.asset_id
                                ));
                            }
                            let ProjectBundle::V3(bundle) = self else {
                                return Err("Bundle file data requires a Manifest v3 bundle".into());
                            };
                            let limit = remaining.min(declaration.max_bytes as usize);
                            crate::plugin_data::read_bounded_regular_file(
                                &bundle.root,
                                path,
                                limit,
                            )
                            .map_err(|error| {
                                format!(
                                    "Manifest Bundle file for data `{}` could not be resolved: {error}",
                                    binding.asset_id
                                )
                            })?
                        }
                    };
                    validate_binding_hash(binding, &bytes)?;
                    total_bytes = total_bytes
                        .checked_add(bytes.len())
                        .ok_or("Create Asset byte count overflow")?;
                    if total_bytes > bundle.manifest.resources.max_assets_bytes as usize
                        || total_bytes > functone_plugin_api::v2::MAX_ASSET_BYTES as usize
                        || bytes.len() > declaration.max_bytes as usize
                    {
                        return Err(format!(
                            "Create Data for Node asset `{}` exceeds Manifest or Host byte limits",
                            binding.asset_id
                        ));
                    }
                    result.push(functone_plugin_host::InstrumentAssetV2 {
                        id: binding.asset_id.clone(),
                        kind: declaration.kind,
                        bytes,
                    });
                }
                let transient = encoded_inline_bytes
                    .checked_add(
                        total_bytes
                            .checked_mul(3)
                            .ok_or("Create Data transient memory overflow")?,
                    )
                    .ok_or("Create Data transient memory overflow")?;
                if transient > MAX_INLINE_TRANSIENT_BYTES {
                    return Err(format!(
                        "Create Data transient memory estimate {transient} exceeds {MAX_INLINE_TRANSIENT_BYTES} bytes"
                    ));
                }
                Ok(result)
            }
        }
    }

    fn instantiate(
        &self,
        runtime: &functone_plugin_host::PluginRuntime,
        is_instrument: bool,
        config: functone_plugin_host::InstrumentCreateConfigV2,
        layout: functone_plugin_host::AudioChannelLayoutV2,
        fuel: functone_plugin_host::InstrumentFuelPolicyV2,
        budget_key: &str,
    ) -> Result<functone_plugin_host::InstrumentInstanceV2, functone_plugin_host::PluginError> {
        match self {
            Self::V2(bundle) if is_instrument => runtime
                .instantiate_instrument_v2_with_layout_and_budget_key(
                    bundle, config, layout, fuel, budget_key,
                ),
            Self::V2(bundle) => runtime.instantiate_audio_v2_with_layout_and_budget_key(
                bundle, config, layout, fuel, budget_key,
            ),
            Self::V3(bundle) if is_instrument => runtime
                .instantiate_instrument_v3_with_layout_and_budget_key(
                    bundle, config, layout, fuel, budget_key,
                ),
            Self::V3(bundle) => runtime.instantiate_audio_v3_with_layout_and_budget_key(
                bundle, config, layout, fuel, budget_key,
            ),
        }
    }
}

#[cfg(feature = "plugin-wasmtime")]
fn resolve_project_bundle(
    project: &ValidatedProjectV2,
    id: &str,
    plugin_id: &str,
    version: &str,
    module_sha256: &str,
    explicit: Option<&Path>,
) -> Result<ProjectBundle, String> {
    if project.format_version == 2 {
        return crate::plugin_manager::resolve_v2(
            &crate::plugin_manager::plugin_root()?,
            plugin_id,
            version,
            module_sha256,
            explicit,
        )
        .map(|bundle| ProjectBundle::V2(Box::new(bundle)));
    }
    match crate::plugin_manager::resolve_project_v3(
        &crate::plugin_manager::plugin_root()?,
        plugin_id,
        version,
        module_sha256,
        explicit,
    )? {
        functone_plugin_host::ValidatedBundleVersioned::V2(bundle) => {
            Ok(ProjectBundle::V2(Box::new(bundle)))
        }
        functone_plugin_host::ValidatedBundleVersioned::V3(bundle) => {
            let bindings = project
                .data_bindings
                .get(id)
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            if bindings.iter().any(|binding| {
                !bundle
                    .manifest
                    .data_assets
                    .iter()
                    .any(|item| item.id == binding.asset_id)
            }) {
                return Err(format!(
                    "Node `{id}` binds Data not declared by Manifest v3"
                ));
            }
            Ok(ProjectBundle::V3(bundle))
        }
        functone_plugin_host::ValidatedBundleVersioned::V1(_) => {
            Err("Project v3 does not support ABI v1 Plugin Bundles".into())
        }
    }
}

#[derive(Clone)]
struct OptionsV2 {
    format: PcmFormat,
    limits: crate::resource_limits::ResourceLimits,
    range: Option<String>,
    wav_path: Option<PathBuf>,
    json: bool,
    stats: bool,
    graph: String,
    output: String,
    node: Option<String>,
    port: Option<String>,
    local_data_root: Option<PathBuf>,
    plugin_block_frames: Option<u32>,
    plugin_diagnostics: bool,
}

#[derive(Default)]
struct RenderStatsV2 {
    events_processed: u64,
    process_calls: u64,
    instance_count: u64,
    memory_reservation: u64,
    fuel: Option<functone_plugin_host::PluginFuelUsage>,
    instrument_fuel: BTreeMap<String, functone_plugin_host::PluginFuelUsage>,
    module_cache_hit: u64,
    module_cache_miss: u64,
    requested_block_frames: Option<u32>,
    effective_block_frames: u32,
    manifest_limited_block_frames: bool,
    create_identity: BTreeMap<String, String>,
}

pub(crate) fn is_v2_file(path: &Path) -> Result<bool, String> {
    let metadata = fs::metadata(path)
        .map_err(|error| format!("cannot inspect Project `{}`: {error}", path.display()))?;
    if !metadata.is_file() {
        return Err(format!(
            "Project `{}` is not a regular file",
            path.display()
        ));
    }
    if metadata.len() > MAX_VERSION_PROBE_BYTES {
        return Err("Project exceeds the shared 64 MiB JSON input limit".into());
    }
    let mut file = fs::File::open(path)
        .map_err(|error| format!("cannot read Project `{}`: {error}", path.display()))?;
    let mut bytes = Vec::new();
    file.by_ref()
        .take(MAX_VERSION_PROBE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("cannot read Project `{}`: {error}", path.display()))?;
    if bytes.len() as u64 > MAX_VERSION_PROBE_BYTES {
        return Err("Project exceeds the shared 64 MiB JSON input limit".into());
    }
    let probe: VersionProbe = match serde_json::from_slice(&bytes) {
        Ok(value) => value,
        Err(_) => return Ok(false),
    };
    Ok(probe.format_version != 1)
}

fn read_limited(path: &Path) -> Result<Vec<u8>, String> {
    let mut file = fs::File::open(path)
        .map_err(|error| format!("cannot read Project `{}`: {error}", path.display()))?;
    let mut bytes = Vec::new();
    file.by_ref()
        .take(MAX_PROJECT_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("cannot read Project `{}`: {error}", path.display()))?;
    if bytes.len() as u64 > MAX_PROJECT_BYTES {
        return Err(format!(
            "Project exceeds the {MAX_PROJECT_BYTES} byte JSON input limit"
        ));
    }
    Ok(bytes)
}

fn parse_project(bytes: &[u8]) -> Result<ValidatedProjectV2, String> {
    if bytes.len() as u64 > MAX_PROJECT_BYTES {
        return Err("Project exceeds the 16 MiB JSON input limit".into());
    }
    let probe: VersionProbe =
        serde_json::from_slice(bytes).map_err(|error| format!("Project parser error: {error}"))?;
    let (project, data_bindings) = match probe.format_version {
        2 => {
            let project: ProjectV2 = serde_json::from_slice(bytes)
                .map_err(|error| format!("Project v2 parser error: {error}"))?;
            if project.format_version != 2 {
                return Err(format!(
                    "unsupported Project format_version {}; expected 2",
                    project.format_version
                ));
            }
            (project, Vec::new())
        }
        3 => {
            reject_duplicate_json_keys(bytes)?;
            let project: ProjectV3 = serde_json::from_slice(bytes)
                .map_err(|error| format!("Project v3 parser error: {error}"))?;
            if project.format_version != 3 {
                return Err("Project v3 format_version must be 3".into());
            }
            if project.data_bindings.len() > MAX_INLINE_BINDINGS {
                return Err(format!(
                    "Project v3 exceeds {MAX_INLINE_BINDINGS} inline Data bindings"
                ));
            }
            let common = ProjectV2 {
                format_version: 2,
                settings: project.settings,
                nodes: project.nodes,
                connections: project.connections,
                audio_connections: project.audio_connections,
                outputs: project.outputs,
            };
            (common, project.data_bindings)
        }
        version => {
            return Err(format!(
                "unsupported Project format_version {version}; expected 2 or 3"
            ));
        }
    };
    let format_version = probe.format_version;
    let mut resolved_bindings: BTreeMap<String, Vec<InlineDataBindingV3>> = BTreeMap::new();
    let mut binding_keys = BTreeSet::new();
    let mut encoded_bytes = 0usize;
    let mut decoded_bytes = 0usize;
    for binding in data_bindings {
        validate_id(&binding.node_id, "data binding node")?;
        validate_id(&binding.asset_id, "data asset")?;
        if !binding_keys.insert((binding.node_id.clone(), binding.asset_id.clone())) {
            return Err(format!(
                "duplicate Data binding for Node `{}` asset `{}`",
                binding.node_id, binding.asset_id
            ));
        }
        if let Some(hash) = &binding.sha256 {
            if hash.len() != 64 || !hash.bytes().all(|byte| byte.is_ascii_hexdigit()) {
                return Err(format!(
                    "Data binding `{}` has invalid sha256",
                    binding.asset_id
                ));
            }
        }
        let (payload_size, decoded_size) =
            match (&binding.source, &binding.encoding, &binding.payload) {
                (None, Some(InlineDataEncodingV3::Utf8), Some(payload)) => {
                    (payload.len(), payload.len())
                }
                (None, Some(InlineDataEncodingV3::Base64), Some(payload)) => {
                    (payload.len(), base64_decoded_size(payload)?)
                }
                (Some(FileDataSourceV3::LocalFile { path }), None, None)
                | (Some(FileDataSourceV3::BundleFile { path }), None, None) => {
                    crate::plugin_data::validate_relative_data_path(path)?;
                    (0, 0)
                }
                (None, _, _) => {
                    return Err("Data binding requires both encoding and payload".into());
                }
                (Some(_), _, _) => {
                    return Err(
                        "file Data binding cannot include inline encoding or payload".into(),
                    );
                }
            };
        encoded_bytes = encoded_bytes
            .checked_add(payload_size)
            .ok_or("inline encoded Data size overflow")?;
        if encoded_bytes > MAX_INLINE_ENCODED_BYTES {
            return Err(format!(
                "Project v3 encoded inline Data exceeds {MAX_INLINE_ENCODED_BYTES} bytes"
            ));
        }
        decoded_bytes = decoded_bytes
            .checked_add(decoded_size)
            .ok_or("inline decoded Data size overflow")?;
        if decoded_bytes > functone_plugin_api::v2::MAX_ASSET_BYTES as usize {
            return Err("Project v3 decoded inline Data exceeds 16 MiB aggregate limit".into());
        }
        if encoded_bytes
            .checked_add(
                decoded_bytes
                    .checked_mul(3)
                    .ok_or("inline decoded Data reservation overflow")?,
            )
            .ok_or("inline encoded/decoded Data size overflow")?
            > MAX_INLINE_TRANSIENT_BYTES
        {
            return Err(format!(
                "Project v3 encoded and decoded inline Data plus Host Create copies exceed the {MAX_INLINE_TRANSIENT_BYTES} byte transient-memory budget"
            ));
        }
        resolved_bindings
            .entry(binding.node_id.clone())
            .or_default()
            .push(binding);
    }
    for values in resolved_bindings.values_mut() {
        values.sort_by(|left, right| left.asset_id.cmp(&right.asset_id));
    }
    if !(8_000..=384_000).contains(&project.settings.sample_rate) {
        return Err("$.settings.sample_rate must be in 8000..=384000".into());
    }
    if project.settings.output_frames == 0 {
        return Err("$.settings.output_frames must be greater than zero".into());
    }
    let mut producers = BTreeMap::new();
    let mut instruments = BTreeMap::new();
    let mut audio_plugins = BTreeMap::new();
    let mut all_node_ids = BTreeSet::new();
    if project.nodes.len() > MAX_NODES {
        return Err(format!("Project v2 has more than {MAX_NODES} Nodes"));
    }
    if project.connections.len() > MAX_NODES * MAX_NODES {
        return Err("Project v2 exceeds the Connection count limit".into());
    }
    for node in project.nodes {
        match node {
            NodeV2::EventProducer { id, mut events } => {
                validate_id(&id, "event producer")?;
                if producers.len() >= MAX_EVENT_PRODUCERS {
                    return Err(format!(
                        "Project v2 exceeds {MAX_EVENT_PRODUCERS} Event Producers"
                    ));
                }
                if !all_node_ids.insert(id.clone()) {
                    return Err(format!("duplicate Project Node ID `{id}`"));
                }
                if events.len() > MAX_PROJECT_EVENTS {
                    return Err(format!(
                        "Event Producer `{id}` exceeds {MAX_PROJECT_EVENTS} Events"
                    ));
                }
                if events.iter().any(|event| event.event_type.len() > 32) {
                    return Err(format!(
                        "Event Producer `{id}` contains an Event Type longer than 32 bytes"
                    ));
                }
                events.sort_by_key(|event| (event.absolute_frame, event.sequence));
                let mut previous = None;
                let mut active_notes = BTreeSet::new();
                for event in &events {
                    if event.absolute_frame >= project.settings.output_frames {
                        return Err(format!(
                            "Event Producer `{id}` frame {} is outside output_frames {}",
                            event.absolute_frame, project.settings.output_frames
                        ));
                    }
                    let key = (event.absolute_frame, event.sequence);
                    if previous.is_some_and(|value| value >= key) {
                        return Err(format!(
                            "Event Producer `{id}` has duplicate (frame, sequence) at frame {} sequence {}",
                            event.absolute_frame, event.sequence
                        ));
                    }
                    previous = Some(key);
                    validate_event(event, &mut active_notes).map_err(|reason| {
                        format!(
                            "Event Producer `{id}` frame {} type `{}`: {reason}",
                            event.absolute_frame, event.event_type
                        )
                    })?;
                }
                producers.insert(id, ProducerV2 { events });
            }
            NodeV2::PluginInstrument {
                id,
                plugin_id,
                plugin_version,
                module_sha256,
                seed,
                parameters,
            } => {
                validate_id(&id, "instrument")?;
                validate_plugin_id(&plugin_id)?;
                validate_version(&plugin_version)?;
                if module_sha256.len() != 64
                    || !module_sha256.bytes().all(|byte| byte.is_ascii_hexdigit())
                {
                    return Err(format!(
                        "Instrument Node `{id}` has an invalid module_sha256"
                    ));
                }
                if !all_node_ids.insert(id.clone()) {
                    return Err(format!("duplicate Project Node ID `{id}`"));
                }
                if parameters.len() > MAX_PARAMETERS_PER_INSTRUMENT {
                    return Err(format!(
                        "Instrument Node `{id}` exceeds {MAX_PARAMETERS_PER_INSTRUMENT} static Parameters"
                    ));
                }
                let mut parameter_ids = BTreeSet::new();
                for parameter in &parameters {
                    validate_id(&parameter.id, "parameter")?;
                    if !parameter_ids.insert(parameter.id.clone()) {
                        return Err(format!(
                            "Instrument Node `{id}` has duplicate Parameter `{}`",
                            parameter.id
                        ));
                    }
                    match &parameter.value {
                        ParameterValueV2::Float(value) if !value.is_finite() => {
                            return Err(format!(
                                "Instrument Node `{id}` Parameter `{}` is not finite",
                                parameter.id
                            ));
                        }
                        ParameterValueV2::String(value) if value.len() > 4096 => {
                            return Err(format!(
                                "Instrument Node `{id}` Parameter `{}` exceeds 4096 bytes",
                                parameter.id
                            ));
                        }
                        _ => {}
                    }
                }
                instruments.insert(
                    id.clone(),
                    InstrumentV2 {
                        id,
                        plugin_id,
                        plugin_version,
                        module_sha256,
                        seed,
                        parameters,
                        producer: String::new(),
                    },
                );
            }
            NodeV2::PluginAudio {
                id,
                plugin_id,
                plugin_version,
                module_sha256,
                seed,
                parameters,
            } => {
                validate_id(&id, "audio Plugin")?;
                validate_plugin_id(&plugin_id)?;
                validate_version(&plugin_version)?;
                validate_module_hash(&id, &module_sha256)?;
                if !all_node_ids.insert(id.clone()) {
                    return Err(format!("duplicate Project Node ID `{id}`"));
                }
                validate_static_parameters(&id, &parameters)?;
                audio_plugins.insert(
                    id.clone(),
                    AudioPluginV2 {
                        id,
                        plugin_id,
                        plugin_version,
                        module_sha256,
                        seed,
                        parameters,
                        input: String::new(),
                    },
                );
            }
        }
    }
    if instruments.is_empty() || instruments.len() + audio_plugins.len() > 16 {
        return Err(
            "Project v2 requires at least one source Instrument and at most 16 audio Plugin Nodes"
                .into(),
        );
    }
    for node_id in resolved_bindings.keys() {
        if !instruments.contains_key(node_id) && !audio_plugins.contains_key(node_id) {
            return Err(format!(
                "Data binding references missing or non-Plugin Node `{node_id}`"
            ));
        }
    }
    let project_event_count = producers
        .values()
        .try_fold(0usize, |total, producer| {
            total.checked_add(producer.events.len())
        })
        .ok_or("Project v2 Event count overflow")?;
    if project_event_count > MAX_PROJECT_EVENTS {
        return Err(format!(
            "Project v2 exceeds the {MAX_PROJECT_EVENTS} Event limit"
        ));
    }
    let mut connected = BTreeSet::new();
    for connection in project.connections {
        if connection.event_port != "events" || connection.instrument_port != "events" {
            return Err(format!(
                "unsupported Event connection ports `{}` -> `{}`",
                connection.event_port, connection.instrument_port
            ));
        }
        if !producers.contains_key(&connection.event_node) {
            return Err(format!(
                "Event connection references missing or non-Producer Node `{}`",
                connection.event_node
            ));
        }
        let instrument = instruments
            .get_mut(&connection.instrument_node)
            .ok_or_else(|| {
                format!(
                    "Event connection references missing or non-Instrument Node `{}`",
                    connection.instrument_node
                )
            })?;
        if !connected.insert(connection.instrument_node.clone()) {
            return Err(format!(
                "Instrument Node `{}` has multiple Event Producer connections; v2 subset permits one",
                connection.instrument_node
            ));
        }
        instrument.producer = connection.event_node;
    }
    for instrument in instruments.values() {
        if instrument.producer.is_empty() {
            return Err(format!(
                "Instrument Node `{}` has no explicit Event Producer connection",
                instrument.id
            ));
        }
    }
    if project.audio_connections.len() > MAX_NODES * MAX_NODES {
        return Err("Project v2 exceeds the Audio Connection count limit".into());
    }
    let mut audio_children: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut audio_indegree: BTreeMap<String, usize> =
        audio_plugins.keys().map(|id| (id.clone(), 0)).collect();
    for connection in project.audio_connections {
        if connection.source_node == connection.target_node {
            return Err(format!(
                "Audio connection at Node `{}` forms a self-cycle",
                connection.source_node
            ));
        }
        if !instruments.contains_key(&connection.source_node)
            && !audio_plugins.contains_key(&connection.source_node)
        {
            return Err(format!(
                "Audio connection references missing or non-audio Node `{}`",
                connection.source_node
            ));
        }
        let source_port = if instruments.contains_key(&connection.source_node) {
            "audio"
        } else {
            "output"
        };
        if connection.source_port != source_port || connection.target_port != "input" {
            return Err(format!(
                "unsupported Audio connection ports `{}` -> `{}`; expected `{source_port}` -> `input`",
                connection.source_port, connection.target_port
            ));
        }
        let target = audio_plugins
            .get_mut(&connection.target_node)
            .ok_or_else(|| {
                format!(
                    "Audio connection target `{}` must be a plugin_audio Node",
                    connection.target_node
                )
            })?;
        if !target.input.is_empty() {
            return Err(format!(
                "Audio Plugin Node `{}` has multiple input connections; one input is supported",
                target.id
            ));
        }
        target.input = connection.source_node.clone();
        *audio_indegree
            .get_mut(&connection.target_node)
            .ok_or_else(|| format!("invalid audio target `{}`", connection.target_node))? += 1;
        audio_children
            .entry(connection.source_node)
            .or_default()
            .insert(connection.target_node);
    }
    for node in audio_plugins.values() {
        if node.input.is_empty() {
            return Err(format!(
                "Audio Plugin Node `{}` has no explicit Audio input connection",
                node.id
            ));
        }
    }
    let mut ready: BTreeSet<String> = instruments.keys().cloned().collect();
    let mut audio_order = Vec::with_capacity(instruments.len() + audio_plugins.len());
    while let Some(id) = ready.pop_first() {
        audio_order.push(id.clone());
        if let Some(children) = audio_children.get(&id) {
            for child in children {
                let degree = audio_indegree
                    .get_mut(child)
                    .ok_or_else(|| format!("invalid Audio connection target `{child}`"))?;
                *degree -= 1;
                if *degree == 0 {
                    ready.insert(child.clone());
                }
            }
        }
    }
    if audio_order.len() != instruments.len() + audio_plugins.len() {
        return Err("Audio connections contain a cycle".into());
    }
    if project.outputs.is_empty() || project.outputs.len() > MAX_PROJECT_OUTPUTS {
        return Err(format!(
            "Project v2 requires 1..={MAX_PROJECT_OUTPUTS} Outputs"
        ));
    }
    let mut outputs = BTreeMap::new();
    for output in project.outputs {
        validate_id(&output.id, "output")?;
        if output.nodes.is_empty() {
            return Err(format!("Output `{}` has no Nodes", output.id));
        }
        if output.nodes.len() > MAX_NODES {
            return Err(format!(
                "Output `{}` exceeds the Node count limit",
                output.id
            ));
        }
        let mut unique = BTreeSet::new();
        for node in &output.nodes {
            if !instruments.contains_key(node) && !audio_plugins.contains_key(node) {
                return Err(format!(
                    "Output `{}` references non-audio Node `{node}`",
                    output.id
                ));
            }
            if !unique.insert(node) {
                return Err(format!(
                    "Output `{}` references Node `{node}` more than once",
                    output.id
                ));
            }
        }
        if outputs.insert(output.id.clone(), output.nodes).is_some() {
            return Err(format!("duplicate Output ID `{}`", output.id));
        }
    }
    for node_id in resolved_bindings.keys() {
        if !instruments.contains_key(node_id) && !audio_plugins.contains_key(node_id) {
            return Err(format!(
                "Data binding references missing or non-Plugin Node `{node_id}`"
            ));
        }
    }
    Ok(ValidatedProjectV2 {
        format_version,
        settings: project.settings,
        producers,
        instruments,
        audio_plugins,
        audio_order,
        outputs,
        data_bindings: resolved_bindings,
        local_data_root: None,
    })
}

fn validate_event(event: &EventV2, active: &mut BTreeSet<u64>) -> Result<(), String> {
    let unused_payload = |allowed: &[&str]| {
        [
            "frequency_hz",
            "velocity",
            "intensity",
            "choke_class",
            "position",
            "ramp_frames",
        ]
        .into_iter()
        .find(|field| {
            let present = match *field {
                "frequency_hz" => event.frequency_hz.is_some(),
                "velocity" => event.velocity.is_some(),
                "intensity" => event.intensity.is_some(),
                "choke_class" => event.choke_class.is_some(),
                "position" => event.position.is_some(),
                "ramp_frames" => event.ramp_frames.is_some(),
                _ => false,
            };
            present && !allowed.contains(field)
        })
    };
    match event.event_type.as_str() {
        "note_on" => {
            if event.note_id == 0 || !active.insert(event.note_id) {
                return Err("Note On requires a new nonzero note_id".into());
            }
            if unused_payload(&["frequency_hz", "velocity"]).is_some() {
                return Err("Note On has unrelated payload fields".into());
            }
            let frequency = event.frequency_hz.ok_or("Note On requires frequency_hz")?;
            let velocity = event.velocity.ok_or("Note On requires velocity")?;
            if !frequency.is_finite() || !(0.0..=192_000.0).contains(&frequency) || frequency == 0.0
            {
                return Err("frequency_hz must be finite and in (0, 192000]".into());
            }
            if !velocity.is_finite() || !(0.0..=1.0).contains(&velocity) {
                return Err("velocity must be finite and in [0, 1]".into());
            }
        }
        "note_off" => {
            if event.note_id == 0 || !active.remove(&event.note_id) {
                return Err("Note Off references an inactive note_id".into());
            }
            if unused_payload(&[]).is_some() {
                return Err("Note Off has unexpected payload fields".into());
            }
        }
        "strike" => {
            let intensity = event.intensity.ok_or("Strike requires intensity")?;
            if event.note_id != 0 || unused_payload(&["intensity"]).is_some() {
                return Err("Strike has unsupported note ID or payload fields".into());
            }
            if !intensity.is_finite() || !(0.0..=1.0).contains(&intensity) {
                return Err("Strike intensity must be finite and in [0, 1]".into());
            }
        }
        "pedal" => {
            if event.note_id != 0 || unused_payload(&["position", "ramp_frames"]).is_some() {
                return Err("Pedal has unsupported note ID or payload fields".into());
            }
            let position = event.position.ok_or("Pedal requires position")?;
            if !position.is_finite() || !(0.0..=1.0).contains(&position) {
                return Err("Pedal position must be finite and in [0, 1]".into());
            }
            event
                .absolute_frame
                .checked_add(event.ramp_frames.unwrap_or(0))
                .ok_or("Pedal ramp end frame overflow")?;
        }
        "choke" => {
            if event.note_id != 0 || unused_payload(&["choke_class"]).is_some() {
                return Err("Choke has unsupported note ID or payload fields".into());
            }
            if event.choke_class.unwrap_or(0) != 0 {
                return Err("only Choke class 0 is supported".into());
            }
        }
        "all_notes_off" | "reset" => {
            if event.note_id != 0 || unused_payload(&[]).is_some() {
                return Err(format!(
                    "{} has unexpected payload fields",
                    event.event_type
                ));
            }
            active.clear();
        }
        other => return Err(format!("unsupported Event Type `{other}`")),
    }
    Ok(())
}

fn read_standalone_events(path: Option<&Path>, frames: u64) -> Result<Vec<EventV2>, String> {
    const MAX_EVENT_FILE_BYTES: u64 = 16 * 1024 * 1024;
    let Some(path) = path else {
        return Ok(Vec::new());
    };
    let metadata = fs::symlink_metadata(path)
        .map_err(|error| format!("cannot inspect Event File `{}`: {error}", path.display()))?;
    if !metadata.is_file() || metadata.file_type().is_symlink() {
        return Err("Event File must be a regular file, not a symlink".into());
    }
    if metadata.len() > MAX_EVENT_FILE_BYTES {
        return Err("Event File exceeds the 16 MiB limit".into());
    }
    let mut file = fs::File::open(path)
        .map_err(|error| format!("cannot read Event File `{}`: {error}", path.display()))?;
    let mut bytes = Vec::new();
    file.by_ref()
        .take(MAX_EVENT_FILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("cannot read Event File `{}`: {error}", path.display()))?;
    if bytes.len() as u64 > MAX_EVENT_FILE_BYTES {
        return Err("Event File exceeds the 16 MiB limit".into());
    }
    parse_standalone_event_bytes(&bytes, frames)
}

fn parse_standalone_event_bytes(bytes: &[u8], frames: u64) -> Result<Vec<EventV2>, String> {
    reject_duplicate_json_keys(bytes)?;
    let mut sequence: StandaloneEventSequenceV2 = serde_json::from_slice(bytes)
        .map_err(|error| format!("invalid standalone Event JSON: {error}"))?;
    if sequence.events.len() > MAX_PROJECT_EVENTS {
        return Err(format!("Event File exceeds {MAX_PROJECT_EVENTS} Events"));
    }
    if sequence
        .events
        .iter()
        .any(|event| event.event_type.len() > 32)
    {
        return Err("Event Type exceeds 32 bytes".into());
    }
    sequence
        .events
        .sort_by_key(|event| (event.absolute_frame, event.sequence));
    let mut previous = None;
    let mut active_notes = BTreeSet::new();
    for event in &sequence.events {
        if event.absolute_frame >= frames {
            return Err(format!(
                "Event frame {} is outside render frames {frames}",
                event.absolute_frame
            ));
        }
        let key = (event.absolute_frame, event.sequence);
        if previous.is_some_and(|value| value >= key) {
            return Err(format!(
                "duplicate (absolute_frame, sequence) at frame {} sequence {}",
                event.absolute_frame, event.sequence
            ));
        }
        previous = Some(key);
        if event.event_type == "all_notes_off" {
            return Err("standalone plugin test does not support `all_notes_off`".into());
        }
        validate_event(event, &mut active_notes).map_err(|reason| {
            format!(
                "Event at frame {} type `{}`: {reason}",
                event.absolute_frame, event.event_type
            )
        })?;
    }
    Ok(sequence.events)
}

#[cfg(feature = "plugin-wasmtime")]
pub(crate) struct StandaloneInstrumentTestConfig<'a> {
    pub(crate) sample_rate_hz: u32,
    pub(crate) frames: u64,
    pub(crate) events_path: Option<&'a Path>,
    pub(crate) seed: u64,
    pub(crate) requested_block_frames: Option<u32>,
    pub(crate) fuel: functone_plugin_host::InstrumentFuelPolicyV2,
    pub(crate) output_path: &'a Path,
    pub(crate) json: bool,
    pub(crate) plugin_diagnostics: bool,
}

#[cfg(feature = "plugin-wasmtime")]
pub(crate) fn render_standalone_instrument_test(
    bundle_path: &Path,
    bundle: &functone_plugin_host::ValidatedBundleV2,
    config: StandaloneInstrumentTestConfig<'_>,
) -> Result<(), String> {
    let StandaloneInstrumentTestConfig {
        sample_rate_hz,
        frames,
        events_path,
        seed,
        requested_block_frames,
        fuel,
        output_path,
        json,
        plugin_diagnostics,
    } = config;
    use functone_core::{PcmFormat, SampleRate, encode_wav};
    use std::time::Instant;

    fuel.validate().map_err(|error| error.to_string())?;
    if validate_runtime_contract(&bundle.manifest, "standalone_instrument")?
        != functone_plugin_host::AudioChannelLayoutV2::Mono
    {
        return Err(
            "Unsupported Capability: standalone ABI v2 Instrument test remains Mono-only".into(),
        );
    }
    let rate = SampleRate::new(sample_rate_hz).ok_or("sample rate must be in 8000..=384000")?;
    if !(8_000..=384_000).contains(&sample_rate_hz) {
        return Err("sample rate must be in 8000..=384000".into());
    }
    if frames == 0 || frames > 8_000_000 {
        return Err("frames must be in 1..=8000000 for the Standard resource profile".into());
    }
    let events = read_standalone_events(events_path, frames)?;
    let requested_ceiling = requested_block_frames.unwrap_or(MAX_BLOCK as u32);
    if !matches!(requested_ceiling, 256 | 512 | 1024 | 2048 | 4096) {
        return Err("plugin block frames must be one of 256, 512, 1024, 2048, or 4096".into());
    }
    let effective_block_frames = requested_ceiling.min(bundle.manifest.resources.max_block_frames);
    if effective_block_frames == 0 {
        return Err("Plugin Manifest has no usable Process block".into());
    }
    let calls = frames.div_ceil(u64::from(effective_block_frames));
    if calls > 1_000_000 {
        return Err(format!(
            "Resource limit exceeded: standalone test needs {calls} Process calls; limit is 1000000"
        ));
    }
    let mut current = 0_u64;
    while current < frames {
        let end = current
            .saturating_add(u64::from(effective_block_frames))
            .min(frames);
        let count = events.partition_point(|event| event.absolute_frame < end)
            - events.partition_point(|event| event.absolute_frame < current);
        if count > bundle.manifest.resources.max_events_per_block as usize {
            return Err(format!(
                "Resource limit exceeded: Event count in block [{current},{end}) exceeds Manifest limit {}",
                bundle.manifest.resources.max_events_per_block
            ));
        }
        current = end;
    }
    let limits = crate::limits_for_profile(crate::resource_limits::ResourceProfile::Standard);
    let buffer_frames = frames
        .checked_add(u64::from(effective_block_frames) * 2)
        .ok_or("standalone Host buffer resource count overflow")?;
    if buffer_frames > limits.intermediate_channel_frames {
        return Err(format!(
            "Resource limit exceeded: standalone Host buffers need {buffer_frames} channel-frames, limit {}",
            limits.intermediate_channel_frames
        ));
    }

    let producer_id = "standalone_events".to_owned();
    let instrument_id = "standalone_instrument".to_owned();
    let project = ValidatedProjectV2 {
        format_version: 2,
        settings: SettingsV2 {
            sample_rate: sample_rate_hz,
            output_frames: frames,
        },
        producers: BTreeMap::from([(
            producer_id.clone(),
            ProducerV2 {
                events: events.clone(),
            },
        )]),
        instruments: BTreeMap::from([(
            instrument_id.clone(),
            InstrumentV2 {
                id: instrument_id.clone(),
                plugin_id: bundle.manifest.plugin_id.clone(),
                plugin_version: bundle.manifest.plugin_version.clone(),
                module_sha256: bundle.module_sha256.clone(),
                seed,
                parameters: Vec::new(),
                producer: producer_id,
            },
        )]),
        audio_plugins: BTreeMap::new(),
        audio_order: vec![instrument_id.clone()],
        outputs: BTreeMap::from([("audio".to_owned(), vec![instrument_id.clone()])]),
        data_bindings: BTreeMap::new(),
        local_data_root: None,
    };
    let explicit = BTreeMap::from([(bundle.manifest.plugin_id.clone(), bundle_path.to_owned())]);
    let started = Instant::now();
    let rendered = render_target(
        &project,
        &[instrument_id.clone()],
        RenderTargetConfigV2 {
            rate,
            extent: frames,
            range: None,
            output_format: PcmFormat::Pcm24,
            explicit: &explicit,
            fuel,
            intermediate_channel_frame_limit: limits.intermediate_channel_frames,
            requested_block_frames,
            plugin_diagnostics,
        },
    )?;
    let wav = encode_wav(&rendered.audio, rate, PcmFormat::Pcm24)
        .map_err(|error| format!("WAV encoding failed: {error:?}"))?;
    crate::output::write_atomic_new(output_path, &wav)?;
    let usage = rendered.stats.fuel.as_ref();
    let fuel_report = fuel_json(usage)
        .parse::<serde_json::Value>()
        .map_err(|error| format!("cannot serialize Fuel report: {error}"))?;
    let report = serde_json::json!({
        "status": "success",
        "manifest_version": bundle.manifest.manifest_version,
        "abi_version": bundle.manifest.abi_version,
        "plugin_id": bundle.manifest.plugin_id,
        "plugin_version": bundle.manifest.plugin_version,
        "module_sha256": bundle.module_sha256,
        "render_frames": rendered.audio.frame_count(),
        "sample_rate": sample_rate_hz,
        "requested_block_frames": requested_block_frames,
        "effective_block_frames": rendered.stats.effective_block_frames,
        "requested_plugin_block_frames": requested_block_frames,
        "effective_plugin_block_frames": rendered.stats.effective_block_frames,
        "manifest_limited_block_frames": rendered.stats.manifest_limited_block_frames,
        "event_count": events.len(),
        "process_call_count": rendered.stats.process_calls,
        "instance_count": rendered.stats.instance_count,
        "guest_memory_reservation_bytes": rendered.stats.memory_reservation,
        "fuel_policy": {
            "per_call": fuel.per_call,
            "per_instrument": fuel.per_instrument,
            "per_project": fuel.per_project,
            "mode": fuel.policy_mode(),
            "explicit_per_call_override": fuel.process_fuel_per_frame.is_none(),
            "base_per_call": fuel.per_call,
            "process_fuel_per_frame": fuel.process_fuel_per_frame,
            "effective_max_process_call": fuel
                .effective_process_call_ceiling(rendered.stats.effective_block_frames)
                .map_err(|error| error.to_string())?,
            "hard_per_call_ceiling": functone_plugin_host::MAX_FUEL_PER_CALL,
            "effective_block_frames": rendered.stats.effective_block_frames
        },
        "lifecycle_fuel": usage,
        "fuel": fuel_report,
        "wav_sha256": hex_sha256(&wav),
        "wav_bytes": wav.len(),
        "output_path": output_path,
        "elapsed_ms": started.elapsed().as_secs_f64() * 1000.0
    });
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&report).map_err(|error| error.to_string())?
        );
    } else {
        println!(
            "Rendered ABI v2 Instrument {} v{}: {} frames at {} Hz to {} (SHA-256 {})",
            bundle.manifest.plugin_id,
            bundle.manifest.plugin_version,
            rendered.audio.frame_count(),
            sample_rate_hz,
            output_path.display(),
            hex_sha256(&wav)
        );
    }
    Ok(())
}

fn validate_id(id: &str, label: &str) -> Result<(), String> {
    if id.is_empty()
        || id.len() > 64
        || !id.is_ascii()
        || !id.bytes().enumerate().all(|(index, byte)| {
            byte.is_ascii_lowercase()
                || byte.is_ascii_digit()
                || (index > 0 && matches!(byte, b'_' | b'-' | b'.'))
        })
    {
        return Err(format!("invalid {label} ID `{id}`"));
    }
    Ok(())
}

fn validate_plugin_id(id: &str) -> Result<(), String> {
    if id.is_empty()
        || id.len() > 128
        || !id.is_ascii()
        || !id.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || b"._-".contains(&byte)
        })
    {
        return Err(format!("invalid Plugin ID `{id}`"));
    }
    Ok(())
}

fn validate_module_hash(node: &str, hash: &str) -> Result<(), String> {
    if hash.len() != 64 || !hash.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(format!("Plugin Node `{node}` has an invalid module_sha256"));
    }
    Ok(())
}

fn validate_static_parameters(id: &str, parameters: &[ParameterV2]) -> Result<(), String> {
    if parameters.len() > MAX_PARAMETERS_PER_INSTRUMENT {
        return Err(format!(
            "Plugin Node `{id}` exceeds {MAX_PARAMETERS_PER_INSTRUMENT} static Parameters"
        ));
    }
    let mut parameter_ids = BTreeSet::new();
    for parameter in parameters {
        validate_id(&parameter.id, "parameter")?;
        if !parameter_ids.insert(parameter.id.clone()) {
            return Err(format!(
                "Plugin Node `{id}` has duplicate Parameter `{}`",
                parameter.id
            ));
        }
        match &parameter.value {
            ParameterValueV2::Float(value) if !value.is_finite() => {
                return Err(format!(
                    "Plugin Node `{id}` Parameter `{}` is not finite",
                    parameter.id
                ));
            }
            ParameterValueV2::String(value) if value.len() > 4096 => {
                return Err(format!(
                    "Plugin Node `{id}` Parameter `{}` exceeds 4096 bytes",
                    parameter.id
                ));
            }
            _ => {}
        }
    }
    Ok(())
}

fn validate_version(version: &str) -> Result<(), String> {
    let parts: Vec<_> = version.split('.').collect();
    if parts.len() != 3
        || parts
            .iter()
            .any(|part| part.is_empty() || !part.bytes().all(|byte| byte.is_ascii_digit()))
    {
        return Err(format!("invalid Plugin version `{version}`"));
    }
    Ok(())
}

fn parse_options(
    rest: &[String],
) -> Result<
    (
        PathBuf,
        OptionsV2,
        BTreeMap<String, PathBuf>,
        functone_plugin_host::InstrumentFuelPolicyV2,
    ),
    String,
> {
    let mut input = None;
    let mut graph = "main".to_owned();
    let mut output = "audio".to_owned();
    let mut node = None;
    let mut port = None;
    let mut local_data_root = None;
    let mut wav = None;
    let mut format = PcmFormat::Pcm24;
    let mut profile = crate::resource_limits::ResourceProfile::Standard;
    let mut limits = crate::limits_for_profile(profile);
    let mut range = None;
    let mut json = false;
    let mut stats = false;
    let mut plugin_block_frames = None;
    let mut plugin_diagnostics = false;
    let mut bundles: BTreeMap<String, PathBuf> = BTreeMap::new();
    let mut fuel = functone_plugin_host::InstrumentFuelPolicyV2::default();
    let mut i = 0;
    while i < rest.len() {
        let arg = rest[i].as_str();
        if matches!(
            arg,
            "--graph"
                | "--output"
                | "--node"
                | "--port"
                | "-o"
                | "--format"
                | "--profile"
                | "--range"
                | "--limit"
                | "--plugin-bundle"
                | "--plugin-data-root"
                | "--plugin-fuel-per-call"
                | "--plugin-fuel-per-note"
                | "--plugin-fuel-total"
                | "--plugin-block-frames"
        ) {
            let value = rest
                .get(i + 1)
                .ok_or_else(|| format!("{arg} requires a value"))?;
            match arg {
                "--graph" => graph = value.clone(),
                "--output" => output = value.clone(),
                "--node" => node = Some(value.clone()),
                "--port" => port = Some(value.clone()),
                "-o" => wav = Some(PathBuf::from(value)),
                "--format" => {
                    format = match value.as_str() {
                        "pcm16" => PcmFormat::Pcm16,
                        "pcm24" => PcmFormat::Pcm24,
                        _ => return Err("--format must be pcm16 or pcm24".into()),
                    }
                }
                "--profile" => {
                    profile = crate::resource_limits::ResourceProfile::parse(value)?;
                    limits = crate::limits_for_profile(profile);
                }
                "--range" => {
                    if range.is_some() {
                        return Err("--range may only be specified once".into());
                    }
                    range = Some(value.clone());
                }
                "--limit" => {
                    let (key, raw) = value.split_once('=').ok_or("--limit expects KEY=VALUE")?;
                    let number = raw
                        .parse::<u64>()
                        .map_err(|_| "--limit value must be a u64")?;
                    limits.set_override(key, number)?;
                }
                "--plugin-bundle" => {
                    let (id, path) = value
                        .split_once('=')
                        .ok_or("--plugin-bundle expects PLUGIN_ID=PATH")?;
                    if id.is_empty()
                        || path.is_empty()
                        || bundles.insert(id.to_owned(), PathBuf::from(path)).is_some()
                    {
                        return Err("invalid or duplicate --plugin-bundle".into());
                    }
                }
                "--plugin-data-root" => {
                    if local_data_root.replace(PathBuf::from(value)).is_some() {
                        return Err("--plugin-data-root may only be specified once".into());
                    }
                }
                "--plugin-fuel-per-call" => {
                    fuel.per_call = parse_fuel(value, arg)?;
                    fuel.process_fuel_per_frame = None;
                }
                "--plugin-fuel-per-note" => fuel.per_instrument = parse_fuel(value, arg)?,
                "--plugin-fuel-total" => fuel.per_project = parse_fuel(value, arg)?,
                "--plugin-block-frames" => {
                    if plugin_block_frames.is_some() {
                        return Err("--plugin-block-frames may only be specified once".into());
                    }
                    plugin_block_frames = Some(parse_plugin_block_frames(value)?);
                }
                _ => unreachable!(),
            }
            i += 2;
        } else if arg == "--json" {
            json = true;
            i += 1;
        } else if arg == "--stats" {
            stats = true;
            i += 1;
        } else if arg == "--plugin-diagnostics" {
            if plugin_diagnostics {
                return Err("--plugin-diagnostics may only be specified once".into());
            }
            plugin_diagnostics = true;
            i += 1;
        } else if arg == "--preview" {
            return Err("Project v2 does not support Preview Range; use Exact Range".into());
        } else if arg.starts_with('-') {
            return Err(format!("unsupported Project v2 render option `{arg}`"));
        } else {
            if input.replace(PathBuf::from(arg)).is_some() {
                return Err("project render accepts one Project path".into());
            }
            i += 1;
        }
    }
    if node.is_some() != port.is_some() {
        return Err("Node Output requires both --node and --port".into());
    }
    fuel.validate().map_err(|error| error.to_string())?;
    let input = input.unwrap_or_else(|| PathBuf::from(crate::DEFAULT_PROJECT));
    Ok((
        input,
        OptionsV2 {
            format,
            limits,
            range,
            wav_path: wav,
            json,
            stats,
            graph,
            output,
            node,
            port,
            local_data_root,
            plugin_block_frames,
            plugin_diagnostics,
        },
        bundles,
        fuel,
    ))
}

fn parse_plugin_block_frames(value: &str) -> Result<u32, String> {
    if value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err("--plugin-block-frames must be one of 256, 512, 1024, 2048, or 4096".into());
    }
    let frames = value.parse::<u32>().map_err(|_| {
        "--plugin-block-frames must be one of 256, 512, 1024, 2048, or 4096".to_owned()
    })?;
    if matches!(frames, 256 | 512 | 1024 | 2048 | 4096) {
        Ok(frames)
    } else {
        Err("--plugin-block-frames must be one of 256, 512, 1024, 2048, or 4096".into())
    }
}

fn parse_fuel(value: &str, option: &str) -> Result<u64, String> {
    value
        .parse::<u64>()
        .map_err(|_| format!("{option} must be a positive integer"))
}

pub(crate) fn render_if_v2(rest: &[String]) -> Result<Option<()>, String> {
    let path = discover_input(rest, crate::DEFAULT_PROJECT)?;
    if !is_v2_file(&path)? {
        return Ok(None);
    }
    let format_version = project_format_version(&path).unwrap_or(2);
    match render_command(rest) {
        Ok(()) => Ok(Some(())),
        Err(error)
            if rest
                .iter()
                .any(|arg| arg == "--json" || arg == "--plugin-diagnostics") =>
        {
            println!("{}", failure_report_version(&error, format_version));
            Err("Project v2 render failed; see JSON report".into())
        }
        Err(error) => Err(error),
    }
}

pub(crate) fn validate_if_v2(rest: &[String]) -> Result<Option<()>, String> {
    let path = discover_input(rest, crate::DEFAULT_PROJECT)?;
    if !is_v2_file(&path)? {
        return Ok(None);
    }
    let format_version = project_format_version(&path).unwrap_or(2);
    match validate_command(rest) {
        Ok(()) => Ok(Some(())),
        Err(error)
            if rest
                .iter()
                .any(|arg| arg == "--json" || arg == "--plugin-diagnostics") =>
        {
            println!("{}", failure_report_version(&error, format_version));
            Err("Project v2 validation failed; see JSON report".into())
        }
        Err(error) => Err(error),
    }
}

pub(crate) fn failure_report(message: &str) -> String {
    failure_report_version(message, 2)
}

fn project_format_version(path: &Path) -> Option<u32> {
    let bytes = read_limited(path).ok()?;
    serde_json::from_slice::<VersionProbe>(&bytes)
        .ok()
        .map(|probe| probe.format_version)
}

fn failure_report_version(message: &str, format_version: u32) -> String {
    let (message_without_execution, execution_diagnostics) = message
        .split_once(";PLUGIN_EXECUTION_DIAGNOSTICS=")
        .map_or((message, None), |(plain, json)| (plain, Some(json)));
    let (plain_message, fuel_diagnostic) = message_without_execution
        .split_once(";PLUGIN_FUEL_DIAGNOSTIC=")
        .map_or((message_without_execution, None), |(plain, json)| {
            (plain, Some(json))
        });
    let lower = plain_message.to_ascii_lowercase();
    let code = if fuel_diagnostic.is_some() {
        "plugin_fuel_exhausted"
    } else if lower.contains("fuel") {
        "fuel_exhaustion"
    } else if lower.contains("memory") || lower.contains("resource limit") {
        "resource_limit"
    } else if lower.contains("bundle")
        || lower.contains("sha-256")
        || lower.contains("plugin store")
    {
        "bundle_authorization"
    } else if lower.contains("capability") || lower.contains("unsupported abi") {
        "unsupported_capability"
    } else if lower.contains("trap") || lower.contains("guest") {
        "guest_failure"
    } else if lower.contains("connection") || lower.contains("node") || lower.contains("event") {
        "graph_or_event_validation"
    } else {
        "project_validation"
    };
    let diagnostic = fuel_diagnostic
        .filter(|json| serde_json::from_str::<serde_json::Value>(json).is_ok())
        .map_or_else(String::new, |json| format!(",\"fuel_diagnostic\":{json}"));
    let execution = execution_diagnostics
        .filter(|json| serde_json::from_str::<serde_json::Value>(json).is_ok())
        .map_or_else(String::new, |json| {
            format!(",\"plugin_execution_diagnostics\":{json}")
        });
    format!(
        "{{\"project_format_version\":{},\"status\":\"error\",\"code\":{},\"message\":{}{}{}}}",
        format_version,
        q(code),
        q(plain_message),
        diagnostic,
        execution
    )
}

fn discover_input(args: &[String], default: &str) -> Result<PathBuf, String> {
    let value_options = [
        "--graph",
        "--output",
        "--node",
        "--port",
        "-o",
        "--format",
        "--profile",
        "--range",
        "--limit",
        "--plugin-bundle",
        "--plugin-data-root",
        "--plugin-fuel-per-call",
        "--plugin-fuel-per-note",
        "--plugin-fuel-total",
        "--plugin-block-frames",
        "--cache-dir",
        "--cache-max-bytes",
        "--output-dir",
    ];
    let mut input = None;
    let mut i = 0;
    while i < args.len() {
        if value_options.contains(&args[i].as_str()) {
            i += 2;
            continue;
        }
        if args[i].starts_with('-') {
            i += 1;
            continue;
        }
        if input.replace(PathBuf::from(&args[i])).is_some() {
            return Err("project render accepts one Project path".into());
        }
        i += 1;
    }
    Ok(input.unwrap_or_else(|| PathBuf::from(default)))
}

fn render_command(rest: &[String]) -> Result<(), String> {
    let started = Instant::now();
    let (input, options, bundles, fuel) = parse_options(rest)?;
    if options.graph != "main" {
        return Err("Project v2 supports Graph `main` only".into());
    }
    let bytes = read_limited(&input)?;
    let mut project = parse_project(&bytes)?;
    if options.local_data_root.is_some() && project.format_version != 3 {
        return Err("--plugin-data-root is only valid for Project Format v3 Data bindings".into());
    }
    project.local_data_root = options.local_data_root.clone();
    let rate =
        SampleRate::new(project.settings.sample_rate).ok_or("invalid Project sample rate")?;
    let range = options
        .range
        .as_deref()
        .map(|spec| crate::parse_frame_range(spec, rate.get()))
        .transpose()?
        .map(|range| (range.start, range.end));
    if let Some((start, end)) = range {
        if end > project.settings.output_frames || start >= end {
            return Err("Exact Range is outside Project v2 output_frames".into());
        }
    }
    let extent = range.map_or(project.settings.output_frames, |(_, end)| end);
    if extent > options.limits.output_frames {
        return Err(format!(
            "Resource limit exceeded: Project v2 state reconstruction requires {extent} frames, limit {}",
            options.limits.output_frames
        ));
    }
    let targets = if let Some(node) = options.node.as_ref() {
        vec![node.clone()]
    } else {
        project
            .outputs
            .get(&options.output)
            .cloned()
            .ok_or_else(|| format!("Project v2 Output `{}` does not exist", options.output))?
    };
    if let Some(node) = options.node.as_ref() {
        if !project.instruments.contains_key(node) && !project.audio_plugins.contains_key(node) {
            return Err(format!("Node Output audio Node `{node}` does not exist"));
        }
        let expected_port = if project.instruments.contains_key(node) {
            "audio"
        } else {
            "output"
        };
        if options.port.as_deref() != Some(expected_port) {
            return Err(format!(
                "Node Output for `{node}` requires port `{expected_port}`"
            ));
        }
    }
    #[cfg(not(feature = "plugin-wasmtime"))]
    {
        let _ = (project, bundles, fuel, rate, started);
        Err(
            "Project Format v2 Plugin execution requires a Native build with `plugin-wasmtime`"
                .into(),
        )
    }
    #[cfg(feature = "plugin-wasmtime")]
    {
        let rendered = render_target(
            &project,
            &targets,
            RenderTargetConfigV2 {
                rate,
                extent,
                range,
                output_format: options.format,
                explicit: &bundles,
                fuel,
                intermediate_channel_frame_limit: options.limits.intermediate_channel_frames,
                requested_block_frames: options.plugin_block_frames,
                plugin_diagnostics: options.plugin_diagnostics,
            },
        )?;
        let wav = encode_wav(&rendered.audio, rate, options.format)
            .map_err(|error| format!("WAV encoding failed: {error:?}"))?;
        let output_channels = rendered.audio.channel_count();
        let output_path = options
            .node
            .as_ref()
            .map_or_else(|| input.with_extension("wav"), |_| PathBuf::from(""));
        // `-o` is explicitly required for Node Output; normal render defaults to the input `.wav`.
        let output_path = if options.node.is_some() {
            options
                .wav_path
                .clone()
                .ok_or("Node Output requires -o WAV")?
        } else {
            options.wav_path.clone().unwrap_or(output_path)
        };
        crate::output::write_atomic(&output_path, &wav)?;
        let wav_hash = hex_sha256(&wav);
        if options.json || options.plugin_diagnostics {
            println!(
                "{}",
                success_report(
                    &project,
                    &rendered.stats,
                    RenderReportV2 {
                        path: &output_path,
                        hash: &wav_hash,
                        frames: rendered.audio.frame_count(),
                        channels: output_channels,
                        rate: rate.get(),
                        elapsed_ms: started.elapsed().as_secs_f64() * 1000.0,
                        fuel_policy: fuel,
                        requested_block_frames: rendered.stats.requested_block_frames,
                        effective_block_frames: rendered.stats.effective_block_frames,
                        manifest_limited_block_frames: rendered.stats.manifest_limited_block_frames,
                    },
                )
            );
        } else {
            println!(
                "Rendered Project v2 to {}: {} frames, {} channel PCM{}",
                output_path.display(),
                rendered.audio.frame_count(),
                output_channels,
                options.format.bits_per_sample()
            );
        }
        if options.stats {
            eprintln!(
                "Project v2 render: {} frames, sha256={wav_hash}",
                rendered.audio.frame_count()
            );
        }
        Ok(())
    }
}

struct RenderedV2 {
    audio: functone_core::AudioBuffer,
    stats: RenderStatsV2,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct NodeAudioBlockV2 {
    channels: u32,
    frames: u32,
    /// Planar Q4.28 samples: every frame of channel 0, then channel 1.
    samples: Vec<i32>,
}

impl NodeAudioBlockV2 {
    fn validate(&self) -> Result<(), String> {
        let expected = usize::try_from(self.frames)
            .ok()
            .and_then(|frames| frames.checked_mul(self.channels as usize))
            .ok_or("Project v2 Node audio block size overflow")?;
        if !matches!(self.channels, 1 | 2) || self.samples.len() != expected {
            return Err(format!(
                "Invalid Guest Output: expected {expected} planar samples for {} channels and {} frames, got {}",
                self.channels,
                self.frames,
                self.samples.len()
            ));
        }
        Ok(())
    }

    fn channel(&self, channel: u32) -> Result<&[i32], String> {
        if channel >= self.channels {
            return Err("Project v2 Node audio channel is out of range".into());
        }
        let frames = self.frames as usize;
        let start = (channel as usize)
            .checked_mul(frames)
            .ok_or("Project v2 Node audio offset overflow")?;
        let end = start
            .checked_add(frames)
            .ok_or("Project v2 Node audio end overflow")?;
        self.samples
            .get(start..end)
            .ok_or_else(|| "Project v2 Node audio plane is incomplete".into())
    }
}

fn mix_node_audio_blocks(
    targets: &[String],
    block_outputs: &BTreeMap<String, NodeAudioBlockV2>,
    channels: u32,
    frames: u32,
) -> Result<NodeAudioBlockV2, String> {
    if !matches!(channels, 1 | 2) {
        return Err("Unsupported Project v2 output mix channel count".into());
    }
    let sample_count = usize::try_from(frames)
        .ok()
        .and_then(|frame_count| frame_count.checked_mul(channels as usize))
        .ok_or("Project v2 output mix size overflow")?;
    let mut mixed = vec![0_i64; sample_count];
    for target in targets {
        let block = block_outputs
            .get(target)
            .ok_or_else(|| format!("audio target `{target}` was not scheduled"))?;
        if block.channels != channels || block.frames != frames {
            return Err(format!(
                "Output root `{target}` changed channel/frame shape"
            ));
        }
        for (sum, sample) in mixed.iter_mut().zip(&block.samples) {
            *sum = sum
                .checked_add(i64::from(*sample))
                .ok_or("Project v2 output mix accumulation overflow")?;
        }
    }
    Ok(NodeAudioBlockV2 {
        channels,
        frames,
        samples: mixed
            .into_iter()
            .map(|sample| sample.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32)
            .collect(),
    })
}

#[cfg(test)]
fn project_v2_audio_buffer_frames(
    capture_frames: u64,
    block_frames: u32,
    scheduled_nodes: usize,
) -> Result<u64, String> {
    let block_buffers = u64::from(block_frames)
        .checked_mul(scheduled_nodes.saturating_add(1) as u64)
        .ok_or("Project v2 block buffer resource count overflow")?;
    capture_frames
        .checked_add(block_buffers)
        .ok_or_else(|| "Project v2 host audio buffer resource count overflow".into())
}

fn project_v2_audio_buffer_channel_frames(
    capture_frames: u64,
    block_frames: u32,
    scheduled_node_channels: &[u32],
    target_channels: u32,
) -> Result<u64, String> {
    if !matches!(target_channels, 1 | 2)
        || scheduled_node_channels
            .iter()
            .any(|channels| !matches!(channels, 1 | 2))
    {
        return Err("Unsupported Project v2 audio channel count".into());
    }
    let retained = capture_frames
        .checked_mul(u64::from(target_channels))
        .ok_or("Project v2 retained audio channel-frame count overflow")?;
    let scheduled_channels = scheduled_node_channels
        .iter()
        .try_fold(u64::from(target_channels), |sum, channels| {
            sum.checked_add(u64::from(*channels))
        })
        .ok_or("Project v2 block channel count overflow")?;
    let block = u64::from(block_frames)
        .checked_mul(scheduled_channels)
        .ok_or("Project v2 block channel-frame count overflow")?;
    retained
        .checked_add(block)
        .ok_or_else(|| "Project v2 Host audio channel-frame count overflow".into())
}

fn project_v2_wav_data_bytes(frames: u64, channels: u32, format: PcmFormat) -> Result<u64, String> {
    if !matches!(channels, 1 | 2) {
        return Err("Unsupported Project v2 WAV channel count".into());
    }
    frames
        .checked_mul(u64::from(channels))
        .and_then(|channel_frames| {
            channel_frames.checked_mul(u64::from(format.bits_per_sample() / 8))
        })
        .ok_or_else(|| "Project v2 WAV data byte count overflow".into())
}

fn audio_dependency_order(
    project: &ValidatedProjectV2,
    targets: &[String],
) -> Result<Vec<String>, String> {
    fn add_ancestors(
        project: &ValidatedProjectV2,
        node: &str,
        needed: &mut BTreeSet<String>,
    ) -> Result<(), String> {
        if !project.instruments.contains_key(node) && !project.audio_plugins.contains_key(node) {
            return Err(format!("missing audio Node `{node}`"));
        }
        if !needed.insert(node.to_owned()) {
            return Ok(());
        }
        if let Some(plugin) = project.audio_plugins.get(node) {
            add_ancestors(project, &plugin.input, needed)?;
        }
        Ok(())
    }

    let mut needed = BTreeSet::new();
    for target in targets {
        add_ancestors(project, target, &mut needed)?;
    }
    Ok(project
        .audio_order
        .iter()
        .filter(|id| needed.contains(*id))
        .cloned()
        .collect())
}

#[cfg(feature = "plugin-wasmtime")]
struct RenderTargetConfigV2<'a> {
    rate: SampleRate,
    extent: u64,
    range: Option<(u64, u64)>,
    output_format: PcmFormat,
    explicit: &'a BTreeMap<String, PathBuf>,
    fuel: functone_plugin_host::InstrumentFuelPolicyV2,
    intermediate_channel_frame_limit: u64,
    requested_block_frames: Option<u32>,
    plugin_diagnostics: bool,
}

#[cfg(feature = "plugin-wasmtime")]
fn render_target(
    project: &ValidatedProjectV2,
    targets: &[String],
    config: RenderTargetConfigV2<'_>,
) -> Result<RenderedV2, String> {
    let RenderTargetConfigV2 {
        rate,
        extent,
        range,
        output_format,
        explicit,
        fuel,
        intermediate_channel_frame_limit,
        requested_block_frames,
        plugin_diagnostics,
    } = config;
    let ledger = functone_plugin_host::PluginFuelLedger::with_diagnostics(plugin_diagnostics);
    let runtime = functone_plugin_host::PluginRuntime::new(ledger.clone())
        .map_err(|e| format!("Wasmtime Engine setup failed: {e}"))?;
    render_graph_target(
        project,
        targets,
        RenderGraphContext {
            rate,
            extent,
            range,
            output_format,
            explicit,
            fuel,
            intermediate_channel_frame_limit,
            requested_block_frames,
            resolved_assets: None,
            runtime: &runtime,
            ledger: &ledger,
        },
    )
    .map_err(|error| {
        if plugin_diagnostics {
            let usage = ledger.snapshot();
            format!(
                "{error};PLUGIN_EXECUTION_DIAGNOSTICS={}",
                execution_diagnostics_json(usage.diagnostics.as_ref(), usage.total_consumed)
            )
        } else {
            error
        }
    })
}

#[cfg(feature = "plugin-wasmtime")]
struct RenderGraphContext<'a> {
    rate: SampleRate,
    extent: u64,
    range: Option<(u64, u64)>,
    output_format: PcmFormat,
    explicit: &'a BTreeMap<String, PathBuf>,
    fuel: functone_plugin_host::InstrumentFuelPolicyV2,
    intermediate_channel_frame_limit: u64,
    requested_block_frames: Option<u32>,
    resolved_assets: Option<&'a BTreeMap<String, Vec<functone_plugin_host::InstrumentAssetV2>>>,
    runtime: &'a functone_plugin_host::PluginRuntime,
    ledger: &'a functone_plugin_host::PluginFuelLedger,
}

#[cfg(feature = "plugin-wasmtime")]
fn render_graph_target(
    project: &ValidatedProjectV2,
    targets: &[String],
    context: RenderGraphContext<'_>,
) -> Result<RenderedV2, String> {
    use functone_plugin_host::{AudioChannelLayoutV2, InstrumentInstanceV2};

    let RenderGraphContext {
        rate,
        extent,
        range,
        output_format,
        explicit,
        fuel,
        intermediate_channel_frame_limit,
        requested_block_frames,
        resolved_assets,
        runtime,
        ledger,
    } = context;

    struct PreparedNode {
        id: String,
        producer: Option<String>,
        input: Option<String>,
        bundle: ProjectBundle,
        instance: InstrumentInstanceV2,
        layout: AudioChannelLayoutV2,
    }

    let render_start_fuel = ledger.snapshot();
    let ordered = audio_dependency_order(project, targets)?;
    let mut specs = Vec::with_capacity(ordered.len());
    let mut node_layouts = BTreeMap::new();
    let mut create_identity = BTreeMap::new();
    let mut memory_reservation = 0u64;
    let mut aggregate_create_data_bytes = 0usize;
    let mut aggregate_inline_encoded_bytes = 0usize;
    let requested_ceiling = requested_block_frames.unwrap_or(MAX_BLOCK as u32);
    let mut scheduler_block = requested_ceiling.min(MAX_BLOCK as u32);
    for id in &ordered {
        let (plugin_id, plugin_version, module_sha256, seed, parameters, producer, input) =
            if let Some(node) = project.instruments.get(id) {
                (
                    &node.plugin_id,
                    &node.plugin_version,
                    &node.module_sha256,
                    node.seed,
                    &node.parameters,
                    Some(node.producer.as_str()),
                    None,
                )
            } else {
                let node = project
                    .audio_plugins
                    .get(id)
                    .ok_or_else(|| format!("missing Plugin Node `{id}`"))?;
                (
                    &node.plugin_id,
                    &node.plugin_version,
                    &node.module_sha256,
                    node.seed,
                    &node.parameters,
                    None,
                    Some(node.input.as_str()),
                )
            };
        let path = explicit.get(plugin_id).map(PathBuf::as_path);
        let bundle =
            resolve_project_bundle(project, id, plugin_id, plugin_version, module_sha256, path)?;
        let manifest = bundle.manifest();
        let values = parameter_values(parameters)?;
        let layout = if producer.is_some() {
            validate_runtime_contract(manifest, id)?
        } else {
            validate_audio_runtime_contract(manifest, id)?
        };
        if let Some(source) = input.as_ref() {
            let source_layout = node_layouts
                .get(*source)
                .copied()
                .ok_or_else(|| format!("Audio graph has no channel shape for source `{source}`"))?;
            if source_layout != layout {
                return Err(format!(
                    "Audio connection `{source}` -> `{id}` has incompatible channel layouts ({source_layout:?} -> {layout:?}); automatic conversion is unsupported"
                ));
            }
        }
        node_layouts.insert(id.clone(), layout);
        runtime
            .validate_module_structure_v2(match &bundle {
                ProjectBundle::V2(b) => b.as_ref(),
                ProjectBundle::V3(b) => &b.abi_v2_bundle,
            })
            .map_err(|error| format!("Module Structure Error at Node `{id}`: {error}"))?;
        validate_parameters(&manifest.parameters, &values)
            .map_err(|error| format!("Node `{id}` Parameters: {error}"))?;
        if let Some(producer_id) = producer {
            for event in &project.producers[producer_id].events {
                let name = event.event_type.as_str();
                if !bundle
                    .manifest()
                    .events
                    .iter()
                    .any(|declared| declared == name)
                {
                    return Err(format!(
                        "Node `{id}` Event at frame {} type `{name}` is not declared by Plugin",
                        event.absolute_frame
                    ));
                }
            }
        }
        let assets = if let Some(resolved) = resolved_assets {
            resolved
                .get(id)
                .cloned()
                .ok_or_else(|| format!("Node `{id}` has no pre-resolved Create Data"))?
        } else {
            bundle.assets(
                project
                    .data_bindings
                    .get(id)
                    .map(Vec::as_slice)
                    .unwrap_or(&[]),
                project.local_data_root.as_deref(),
            )?
        };
        bundle
            .validate_assets(&assets)
            .map_err(|error| format!("Node `{id}` Create Data: {error}"))?;
        aggregate_create_data_bytes = aggregate_create_data_bytes
            .checked_add(
                assets
                    .iter()
                    .try_fold(0usize, |total, asset| total.checked_add(asset.bytes.len()))
                    .ok_or("Project Create Data byte count overflow")?,
            )
            .ok_or("Project Create Data byte count overflow")?;
        aggregate_inline_encoded_bytes = aggregate_inline_encoded_bytes
            .checked_add(
                project
                    .data_bindings
                    .get(id)
                    .into_iter()
                    .flatten()
                    .map(|binding| binding.payload.as_ref().map_or(0, String::len))
                    .try_fold(0usize, |total, bytes| total.checked_add(bytes))
                    .ok_or("Project encoded Data byte count overflow")?,
            )
            .ok_or("Project encoded Data byte count overflow")?;
        let transient = aggregate_create_data_bytes
            .checked_mul(3)
            .and_then(|copies| copies.checked_add(aggregate_inline_encoded_bytes))
            .ok_or("Project Create Data transient memory overflow")?;
        if transient > MAX_INLINE_TRANSIENT_BYTES {
            return Err(format!(
                "Project Create Data transient memory estimate {transient} exceeds {MAX_INLINE_TRANSIENT_BYTES} bytes"
            ));
        }
        if let Some(identity) = bundle.create_identity(&assets) {
            create_identity.insert(id.clone(), identity);
        }
        memory_reservation = memory_reservation
            .checked_add(manifest.resources.guest_memory_bytes as u64)
            .ok_or("Guest memory reservation overflow")?;
        scheduler_block = scheduler_block.min(manifest.resources.max_block_frames);
        specs.push((
            id.clone(),
            producer.map(str::to_owned),
            input.map(str::to_owned),
            seed,
            bundle,
            values,
            layout,
            assets,
        ));
    }
    if memory_reservation > 256 * 1024 * 1024 {
        return Err(format!(
            "Resource limit exceeded: selected Plugin Nodes reserve {memory_reservation} Guest Memory bytes; limit is 268435456"
        ));
    }
    if scheduler_block == 0 {
        return Err("Resource limit: Plugin Manifest has no usable Process block".into());
    }
    let target_layout = targets
        .first()
        .and_then(|target| node_layouts.get(target))
        .copied()
        .ok_or("Project v2 Output has no channel shape")?;
    if targets
        .iter()
        .any(|target| node_layouts.get(target).copied() != Some(target_layout))
    {
        return Err("Project v2 Output roots have incompatible channel layouts".into());
    }
    let manifest_limited_block_frames = scheduler_block < requested_ceiling;
    // Account for the retained render output, each scheduled Node's block
    // output, and the temporary Output mix buffer before allocating any Guest
    // Instance. The mix buffer uses i64, so counting it as one frame per
    // sample is conservative with respect to the profile's frame budget.
    let capture_frames = extent.saturating_sub(range.map_or(0, |value| value.0));
    let node_channels = ordered
        .iter()
        .map(|id| {
            node_layouts
                .get(id)
                .copied()
                .ok_or_else(|| format!("Project v2 Node `{id}` has no channel shape"))
                .map(AudioChannelLayoutV2::count)
        })
        .collect::<Result<Vec<_>, _>>()?;
    let host_audio_frames = project_v2_audio_buffer_channel_frames(
        capture_frames,
        scheduler_block,
        &node_channels,
        target_layout.count(),
    )?;
    if host_audio_frames > intermediate_channel_frame_limit {
        return Err(format!(
            "Resource limit exceeded: Project v2 Host audio buffers require {host_audio_frames} channel-frames (limit {intermediate_channel_frame_limit})"
        ));
    }
    let output_frames = extent.saturating_sub(range.map_or(0, |value| value.0));
    let output_bytes =
        project_v2_wav_data_bytes(output_frames, target_layout.count(), output_format)?;
    if output_bytes > 256 * 1024 * 1024 {
        return Err(format!(
            "Resource limit exceeded: Project v2 WAV data needs {output_bytes} bytes; limit is 268435456"
        ));
    }
    let estimated_calls = extent
        .div_ceil(u64::from(scheduler_block))
        .checked_mul(specs.len() as u64)
        .ok_or("Project v2 Process call count overflow")?;
    if estimated_calls > 1_000_000 {
        return Err(format!(
            "Resource limit exceeded: Project v2 needs {estimated_calls} Process calls; limit is 1000000"
        ));
    }
    for (node_id, producer_id, _, _, bundle, _, _, _) in &specs {
        let Some(producer_id) = producer_id else {
            continue;
        };
        let events = &project.producers[producer_id].events;
        let mut current = 0u64;
        while current < extent {
            let end = current
                .saturating_add(u64::from(scheduler_block))
                .min(extent);
            let first = events.partition_point(|event| event.absolute_frame < current);
            let last = events.partition_point(|event| event.absolute_frame < end);
            if last - first > bundle.manifest().resources.max_events_per_block as usize {
                return Err(format!(
                    "Resource limit exceeded: Node `{node_id}` has too many Events in block [{current},{end})"
                ));
            }
            current = end;
        }
    }
    // All selected Bundle identities, capabilities, static parameters, Module
    // structure and aggregate resource costs are checked before the first Guest
    // Create call.
    let mut stats = RenderStatsV2 {
        memory_reservation,
        requested_block_frames,
        effective_block_frames: scheduler_block,
        manifest_limited_block_frames,
        create_identity,
        ..RenderStatsV2::default()
    };
    let mut prepared = Vec::with_capacity(specs.len());
    for (id, producer_id, input, seed, bundle, values, layout, assets) in specs {
        let config = functone_plugin_host::InstrumentCreateConfigV2 {
            sample_rate_hz: rate.get(),
            maximum_block_frames: scheduler_block,
            instance_seed: seed,
            parameters: values,
            assets,
        };
        let fuel_before = ledger.snapshot();
        let create_result =
            bundle.instantiate(runtime, producer_id.is_some(), config, layout, fuel, &id);
        let instance = create_result.map_err(|error| {
            format!(
                "Plugin Node `{id}` Create failed: {}",
                plugin_error_for_node(error, &id)
            )
        })?;
        let fuel_after = ledger.snapshot();
        stats
            .instrument_fuel
            .insert(id.clone(), fuel_usage_delta(&fuel_before, &fuel_after));
        prepared.push(PreparedNode {
            id,
            producer: producer_id,
            input,
            bundle,
            instance,
            layout,
        });
    }
    let start_capture = range.map_or(0, |value| value.0);
    let capture_frames = extent.saturating_sub(start_capture);
    let capture_capacity = usize::try_from(capture_frames)
        .map_err(|_| "capture frame count does not fit host memory")?;
    let mut output_channels = Vec::new();
    output_channels
        .try_reserve_exact(target_layout.count() as usize)
        .map_err(|_| "cannot allocate Project v2 output channel table")?;
    for _ in 0..target_layout.count() {
        let mut output = Vec::new();
        output
            .try_reserve_exact(capture_capacity)
            .map_err(|_| "cannot allocate Project v2 output")?;
        output_channels.push(output);
    }
    let mut current = 0_u64;
    while current < extent {
        let block_frames = (extent - current).min(u64::from(scheduler_block)) as u32;
        let block_end = current + u64::from(block_frames);
        let mut block_outputs: BTreeMap<String, NodeAudioBlockV2> = BTreeMap::new();
        for node in &mut prepared {
            let events = if let Some(producer_id) = &node.producer {
                project.producers[producer_id]
                    .events
                    .iter()
                    .filter(|event| {
                        event.absolute_frame >= current && event.absolute_frame < block_end
                    })
                    .map(|event| event_to_abi(event, current))
                    .collect::<Result<Vec<_>, _>>()?
            } else {
                Vec::new()
            };
            if events.len() > node.bundle.manifest().resources.max_events_per_block as usize {
                return Err(format!(
                    "Resource limit exceeded: Node `{}` Event count in block [{current},{block_end}) exceeds Manifest limit",
                    node.id
                ));
            }
            let input = node
                .input
                .as_ref()
                .map(|source| {
                    block_outputs
                        .get(source)
                        .map(|block| block.samples.as_slice())
                        .ok_or_else(|| {
                        format!(
                            "Audio graph scheduler has no block output from `{source}` for `{}`",
                            node.id
                        )
                    })
                })
                .transpose()?;
            let fuel_before = ledger.snapshot();
            let samples = node
                .instance
                .process_with_input(input, &events, block_frames)
                .map_err(|error| {
                    format!(
                        "Plugin Node `{}` Process failed at frame {current}: {}",
                        node.id,
                        plugin_error_for_node(error, &node.id)
                    )
                })?;
            let fuel_after = ledger.snapshot();
            accumulate_fuel_usage(
                stats.instrument_fuel.entry(node.id.clone()).or_default(),
                &fuel_before,
                &fuel_after,
            );
            let expected_samples = (block_frames as usize)
                .checked_mul(node.layout.count() as usize)
                .ok_or("Project v2 Guest output size overflow")?;
            if samples.len() != expected_samples {
                return Err(format!(
                    "Invalid Guest Output at frame {current}: expected {expected_samples} planar samples ({} channels, {block_frames} frames), got {}",
                    node.layout.count(),
                    samples.len()
                ));
            }
            let block = NodeAudioBlockV2 {
                channels: node.layout.count(),
                frames: block_frames,
                samples,
            };
            block.validate()?;
            block_outputs.insert(node.id.clone(), block);
            stats.events_processed += events.len() as u64;
            stats.process_calls += 1;
        }
        let keep_start = start_capture.max(current);
        let keep_end = extent.min(block_end);
        let mixed =
            mix_node_audio_blocks(targets, &block_outputs, target_layout.count(), block_frames)?;
        for (channel, output) in output_channels.iter_mut().enumerate() {
            let channel = mixed.channel(channel as u32)?;
            for frame in keep_start..keep_end {
                output.push(channel[(frame - current) as usize]);
            }
        }
        current = block_end;
    }
    stats.instance_count = prepared.len() as u64;
    for node in &mut prepared {
        let fuel_before = ledger.snapshot();
        node.instance.destroy().map_err(|error| {
            format!(
                "Plugin Node `{}` Destroy failed: {}",
                node.id,
                plugin_error_for_node(error, &node.id)
            )
        })?;
        let fuel_after = ledger.snapshot();
        accumulate_fuel_usage(
            stats.instrument_fuel.entry(node.id.clone()).or_default(),
            &fuel_before,
            &fuel_after,
        );
        stats
            .instrument_fuel
            .insert(node.id.clone(), node.instance.fuel_usage());
    }
    stats.fuel = Some(fuel_usage_delta(&render_start_fuel, &ledger.snapshot()));
    stats.module_cache_hit = stats
        .fuel
        .as_ref()
        .map_or(0, |value| value.module_cache_hits);
    stats.module_cache_miss = stats
        .fuel
        .as_ref()
        .map_or(0, |value| value.module_cache_misses);
    let audio = functone_core::AudioBuffer::from_channels(
        output_channels
            .into_iter()
            .map(|channel| channel.into_iter().map(Sample::from_raw).collect())
            .collect(),
    )
    .map_err(|error| format!("cannot construct Project v2 output: {error:?}"))?;
    Ok(RenderedV2 { audio, stats })
}

#[cfg(feature = "plugin-wasmtime")]
fn plugin_error_for_node(error: functone_plugin_host::PluginError, node_id: &str) -> String {
    match error {
        functone_plugin_host::PluginError::FuelExhausted(mut diagnostic) => {
            diagnostic.node_id = Some(node_id.to_owned());
            functone_plugin_host::PluginError::FuelExhausted(diagnostic).to_string()
        }
        other => other.to_string(),
    }
}

#[cfg(feature = "plugin-wasmtime")]
fn parameter_values(
    parameters: &[ParameterV2],
) -> Result<functone_plugin_host::PluginParameterSet, String> {
    let mut result = BTreeMap::new();
    for parameter in parameters {
        let value = match &parameter.value {
            ParameterValueV2::Bool(value) => {
                functone_plugin_host::PluginParameterValue::Bool(*value)
            }
            ParameterValueV2::Integer(value) => {
                functone_plugin_host::PluginParameterValue::I64(*value)
            }
            ParameterValueV2::Float(value) => {
                functone_plugin_host::PluginParameterValue::F64(*value)
            }
            ParameterValueV2::String(value) => {
                functone_plugin_host::PluginParameterValue::String(value.clone())
            }
        };
        if result.insert(parameter.id.clone(), value).is_some() {
            return Err(format!("duplicate Parameter `{}`", parameter.id));
        }
    }
    Ok(result)
}

fn event_to_abi(
    event: &EventV2,
    block_start: u64,
) -> Result<functone_plugin_api::v2::Event, String> {
    let sample_offset = u32::try_from(
        event
            .absolute_frame
            .checked_sub(block_start)
            .ok_or("Event precedes current Process block")?,
    )
    .map_err(|_| "Event offset overflow")?;
    let (event_type, payload0, payload1) = match event.event_type.as_str() {
        "note_on" => (
            functone_plugin_api::v2::EventType::NoteOn,
            event.frequency_hz.ok_or("missing frequency_hz")?.to_bits(),
            event.velocity.ok_or("missing velocity")?.to_bits(),
        ),
        "note_off" => (functone_plugin_api::v2::EventType::NoteOff, 0, 0),
        "strike" => (
            functone_plugin_api::v2::EventType::Strike,
            event.intensity.ok_or("missing intensity")?.to_bits(),
            0,
        ),
        "pedal" => (
            functone_plugin_api::v2::EventType::Pedal,
            event.position.ok_or("missing position")?.to_bits(),
            event.ramp_frames.unwrap_or(0),
        ),
        "choke" => (
            functone_plugin_api::v2::EventType::Choke,
            event.choke_class.unwrap_or(0) as u64,
            0,
        ),
        "all_notes_off" => (functone_plugin_api::v2::EventType::AllNotesOff, 0, 0),
        "reset" => (functone_plugin_api::v2::EventType::Reset, 0, 0),
        other => return Err(format!("unsupported Event Type `{other}`")),
    };
    Ok(functone_plugin_api::v2::Event {
        sample_offset,
        event_type,
        sequence: event.sequence,
        note_id: event.note_id,
        payload0,
        payload1,
        payload2: 0,
    })
}

pub(crate) fn v2_capability_report(
    manifest: &functone_plugin_host::ManifestV2,
    runtime_enabled: bool,
) -> serde_json::Value {
    const PROJECT_EVENTS: &[&str] = &[
        "note_on",
        "note_off",
        "strike",
        "choke",
        "pedal",
        "all_notes_off",
        "reset",
    ];
    const STANDALONE_EVENTS: &[&str] =
        &["note_on", "note_off", "strike", "choke", "pedal", "reset"];
    let contract = match manifest.kind {
        functone_plugin_host::PluginKindV2::Instrument => {
            validate_runtime_contract(manifest, "inspect")
        }
        functone_plugin_host::PluginKindV2::Effect
        | functone_plugin_host::PluginKindV2::Resonator => {
            validate_audio_runtime_contract(manifest, "inspect")
        }
    };
    let standalone_contract = if manifest.kind == functone_plugin_host::PluginKindV2::Instrument {
        match validate_runtime_contract(manifest, "inspect") {
            Ok(functone_plugin_host::AudioChannelLayoutV2::Mono) => Ok(()),
            Ok(functone_plugin_host::AudioChannelLayoutV2::Stereo) => {
                Err("Standalone Test currently supports Mono Instrument output only".to_owned())
            }
            Err(error) => Err(error),
        }
    } else {
        Err("Standalone Test runs Instrument Bundles only".to_owned())
    };
    let project_unsupported_events = manifest
        .events
        .iter()
        .filter(|event| !PROJECT_EVENTS.contains(&event.as_str()))
        .cloned()
        .collect::<Vec<_>>();
    let standalone_unsupported_events = manifest
        .events
        .iter()
        .filter(|event| !STANDALONE_EVENTS.contains(&event.as_str()))
        .cloned()
        .collect::<Vec<_>>();
    let stereo_declared = manifest
        .audio
        .inputs
        .iter()
        .chain(&manifest.audio.outputs)
        .any(|port| port.channel_count == 2);
    let stereo_port = |port: &functone_plugin_host::AudioPortV2| {
        port.channel_count == 2
            && port.channel_layout == "stereo_lr"
            && port.sample_format == "q4_28_planar_i32_le"
    };
    let direct_stereo_shape_supported = match manifest.kind {
        functone_plugin_host::PluginKindV2::Instrument => {
            manifest.audio.inputs.is_empty()
                && manifest.audio.outputs.len() == 1
                && stereo_port(&manifest.audio.outputs[0])
        }
        functone_plugin_host::PluginKindV2::Effect
        | functone_plugin_host::PluginKindV2::Resonator => {
            manifest.audio.inputs.len() == 1
                && manifest.audio.outputs.len() == 1
                && stereo_port(&manifest.audio.inputs[0])
                && stereo_port(&manifest.audio.outputs[0])
        }
    };
    let contract_layout = contract.as_ref().ok().copied();
    let contract_reason = contract.err();
    let standalone_reason = standalone_contract.err();
    let shape_supported = contract_reason.is_none();
    let standalone_supported = standalone_reason.is_none();
    let project_events_supported = project_unsupported_events.is_empty();
    let standalone_events_supported = standalone_unsupported_events.is_empty();
    let project_reason = contract_reason.clone().or_else(|| {
        (!project_events_supported).then(|| {
            format!(
                "Project v2 does not support declared Events: {}",
                project_unsupported_events.join(", ")
            )
        })
    });
    let standalone_reason = standalone_reason.or_else(|| {
        (!standalone_events_supported).then(|| {
            format!(
                "Standalone test does not support declared Events: {}",
                standalone_unsupported_events.join(", ")
            )
        })
    });
    let current_host_supported = shape_supported && project_events_supported;
    let stereo_graph_supported = project_events_supported
        && contract_layout == Some(functone_plugin_host::AudioChannelLayoutV2::Stereo);
    let project_reason = project_reason.or_else(|| {
        (contract_layout == Some(functone_plugin_host::AudioChannelLayoutV2::Stereo)).then(|| {
            "Stereo Project v2 graph processing and public rendering are supported".to_owned()
        })
    });
    let standalone_host_supported = standalone_supported && standalone_events_supported;
    serde_json::json!({
        "manifest_valid": true,
        "module_structure_validated": false,
        "current_host": {
            "supported": current_host_supported && runtime_enabled,
            "supported_by_current_host": current_host_supported && runtime_enabled,
            "runtime_enabled": runtime_enabled,
            "port_contract_supported": shape_supported,
            "stereo_declared": stereo_declared,
            "stereo_executable": runtime_enabled && direct_stereo_shape_supported,
            "reason": project_reason.clone().unwrap_or_else(|| "declared Mono Q4.28 port and Event contracts are supported".to_owned())
        },
        "direct_production_host_api": {
            "supported": runtime_enabled && (shape_supported || direct_stereo_shape_supported),
            "mono_supported": runtime_enabled && shape_supported,
            "stereo_supported": runtime_enabled && direct_stereo_shape_supported,
            "persistent_instance": true,
            "project_v2_renderer_uses_stereo": runtime_enabled && stereo_graph_supported,
            "standalone_test_uses_stereo": false
        },
        "standalone_test": {
            "supported": standalone_host_supported && runtime_enabled,
            "runtime_enabled": runtime_enabled,
            "port_contract_supported": standalone_supported,
            "supported_events": manifest.events.iter().filter(|event| STANDALONE_EVENTS.contains(&event.as_str())).collect::<Vec<_>>(),
            "unsupported_events": standalone_unsupported_events,
            "reason": standalone_reason
        },
        "project_v2_renderer": {
            "supported": (current_host_supported || stereo_graph_supported) && runtime_enabled,
            "runtime_enabled": runtime_enabled,
            "port_contract_supported": shape_supported,
            "stereo_graph_supported": stereo_graph_supported && runtime_enabled,
            "public_stereo_render_supported": stereo_graph_supported && runtime_enabled,
            "unsupported_events": project_unsupported_events,
            "reason": project_reason
        },
        "stereo_declared": stereo_declared,
        "stereo_executable": runtime_enabled && direct_stereo_shape_supported,
        "external_assets_executable": false,
        "asset_byte_limit": manifest.resources.max_assets_bytes,
        "guest_dsp_executed": false
    })
}

fn validate_runtime_contract(
    manifest: &functone_plugin_host::ManifestV2,
    node: &str,
) -> Result<functone_plugin_host::AudioChannelLayoutV2, String> {
    use functone_plugin_host::PluginKindV2;
    if manifest.kind != PluginKindV2::Instrument
        || !manifest.audio.inputs.is_empty()
        || manifest.audio.outputs.len() != 1
        || manifest.audio.outputs[0].id != "audio"
    {
        return Err(format!(
            "Unsupported ABI / Capability at Node `{node}`: Project v2 requires an inputless Instrument with one `audio` Q4.28 output"
        ));
    }
    manifest_layout(&manifest.audio.outputs[0], node, "output")
}

fn validate_audio_runtime_contract(
    manifest: &functone_plugin_host::ManifestV2,
    node: &str,
) -> Result<functone_plugin_host::AudioChannelLayoutV2, String> {
    if !matches!(
        manifest.kind,
        functone_plugin_host::PluginKindV2::Effect | functone_plugin_host::PluginKindV2::Resonator
    ) || manifest.audio.inputs.len() != 1
        || manifest.audio.outputs.len() != 1
        || manifest.audio.inputs[0].id != "input"
        || manifest.audio.outputs[0].id != "output"
    {
        return Err(format!(
            "Unsupported ABI / Capability at Node `{node}`: Project v2 Audio Plugin requires one Q4.28 `input` and one `output` port"
        ));
    }
    let input = manifest_layout(&manifest.audio.inputs[0], node, "input")?;
    let output = manifest_layout(&manifest.audio.outputs[0], node, "output")?;
    if input != output {
        return Err(format!(
            "Unsupported Capability at Node `{node}`: Audio Plugin input/output channel layouts differ"
        ));
    }
    Ok(input)
}

fn manifest_layout(
    port: &functone_plugin_host::AudioPortV2,
    node: &str,
    direction: &str,
) -> Result<functone_plugin_host::AudioChannelLayoutV2, String> {
    use functone_plugin_host::AudioChannelLayoutV2 as Layout;
    if port.sample_format != "q4_28_planar_i32_le" {
        return Err(format!(
            "Unsupported Capability at Node `{node}`: {direction} port `{}` is not planar Q4.28 i32 LE",
            port.id
        ));
    }
    match (port.channel_count, port.channel_layout.as_str()) {
        (1, "mono") => Ok(Layout::Mono),
        (2, "stereo_lr") => Ok(Layout::Stereo),
        _ => Err(format!(
            "Unsupported Capability at Node `{node}`: {direction} port `{}` has unsupported channel shape {} / `{}`",
            port.id, port.channel_count, port.channel_layout
        )),
    }
}

fn hex_sha256(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for byte in digest {
        use std::fmt::Write;
        let _ = write!(out, "{byte:02x}");
    }
    out
}

fn data_identity_field(stats: &RenderStatsV2, node_id: &str) -> String {
    stats
        .create_identity
        .get(node_id)
        .map(|hash| format!(",\"create_identity_sha256\":{}", q(hash)))
        .unwrap_or_default()
}

struct RenderReportV2<'a> {
    path: &'a Path,
    hash: &'a str,
    frames: usize,
    channels: usize,
    rate: u32,
    elapsed_ms: f64,
    fuel_policy: functone_plugin_host::InstrumentFuelPolicyV2,
    requested_block_frames: Option<u32>,
    effective_block_frames: u32,
    manifest_limited_block_frames: bool,
}

fn success_report(
    project: &ValidatedProjectV2,
    stats: &RenderStatsV2,
    report: RenderReportV2<'_>,
) -> String {
    let RenderReportV2 {
        path,
        hash,
        frames,
        channels,
        rate,
        elapsed_ms,
        fuel_policy,
        requested_block_frames,
        effective_block_frames,
        manifest_limited_block_frames,
    } = report;
    let mut plugins: Vec<String> = project
        .instruments
        .values()
        .map(|node| {
            format!(
                "{{\"node_id\":{},\"kind\":\"instrument\",\"plugin_id\":{},\"plugin_version\":{},\"module_sha256\":{}{}}}",
                q(&node.id),
                q(&node.plugin_id),
                q(&node.plugin_version),
                q(&node.module_sha256),
                data_identity_field(stats, &node.id)
            )
        })
        .collect();
    plugins.extend(project.audio_plugins.values().map(|node| {
        format!(
            "{{\"node_id\":{},\"kind\":\"audio_plugin\",\"plugin_id\":{},\"plugin_version\":{},\"module_sha256\":{}{}}}",
            q(&node.id),
            q(&node.plugin_id),
            q(&node.plugin_version),
            q(&node.module_sha256),
            data_identity_field(stats, &node.id)
        )
    }));
    let plugins = plugins.join(",");
    let instrument_fuel = stats
        .instrument_fuel
        .iter()
        .map(|(node_id, usage)| {
            let (plugin_id, plugin_version) = project
                .instruments
                .get(node_id)
                .map(|node| (node.plugin_id.as_str(), node.plugin_version.as_str()))
                .or_else(|| {
                    project
                        .audio_plugins
                        .get(node_id)
                        .map(|node| (node.plugin_id.as_str(), node.plugin_version.as_str()))
                })
                .unwrap_or(("", ""));
            format!(
                "{{\"node_id\":{},\"plugin_id\":{},\"plugin_version\":{},\"instance_count\":{},\"total_consumed\":{},\"create_fuel\":{},\"process_fuel\":{},\"reset_fuel\":{},\"destroy_fuel\":{},\"allocation_fuel\":{},\"other_fuel\":{},\"guest_call_count\":{},\"process_call_count\":{},\"diagnostics\":{}}}",
                q(node_id),
                q(plugin_id),
                q(plugin_version),
                usage.instance_count,
                usage.total_consumed,
                usage.create_fuel,
                usage.process_fuel,
                usage.reset_fuel,
                usage.destroy_fuel,
                usage.allocation_fuel,
                usage.other_fuel,
                usage.guest_call_count,
                usage.process_call_count,
                execution_diagnostics_json(usage.diagnostics.as_ref(), usage.total_consumed)
            )
        })
        .collect::<Vec<_>>()
        .join(",");
    format!(
        "{{\"project_format_version\":{},\"status\":\"success\",\"plugins\":[{plugins}],\"events_processed\":{},\"process_calls\":{},\"instance_count\":{},\"guest_memory_reservation_bytes\":{},\"module_cache_hits\":{},\"module_cache_misses\":{},\"requested_plugin_block_frames\":{},\"effective_plugin_block_frames\":{},\"manifest_limited_plugin_block_frames\":{},\"fuel_policy\":{{\"per_call\":{},\"per_instrument\":{},\"per_project\":{},\"mode\":{},\"explicit_per_call_override\":{},\"base_per_call\":{},\"process_fuel_per_frame\":{},\"effective_max_process_call\":{},\"hard_per_call_ceiling\":{}}},\"fuel\":{},\"instrument_fuel\":[{instrument_fuel}],\"render_frames\":{frames},\"channels\":{channels},\"sample_rate\":{rate},\"wav_path\":{},\"wav_sha256\":{},\"elapsed_ms\":{elapsed_ms:.3}}}",
        project.format_version,
        stats.events_processed,
        stats.process_calls,
        stats.instance_count,
        stats.memory_reservation,
        stats.module_cache_hit,
        stats.module_cache_miss,
        requested_block_frames.map_or_else(|| "null".to_owned(), |value| value.to_string()),
        effective_block_frames,
        manifest_limited_block_frames,
        fuel_policy.per_call,
        fuel_policy.per_instrument,
        fuel_policy.per_project,
        q(fuel_policy.policy_mode()),
        fuel_policy.process_fuel_per_frame.is_none(),
        fuel_policy.per_call,
        fuel_policy
            .process_fuel_per_frame
            .map_or_else(|| "null".to_owned(), |value| value.to_string()),
        fuel_policy
            .effective_process_call_ceiling(effective_block_frames)
            .unwrap_or(0),
        functone_plugin_host::MAX_FUEL_PER_CALL,
        fuel_json(stats.fuel.as_ref()),
        q(&path.to_string_lossy()),
        q(hash)
    )
}
pub(crate) fn fuel_json(fuel: Option<&functone_plugin_host::PluginFuelUsage>) -> String {
    match fuel {
        Some(f) => format!(
            "{{\"total_consumed\":{},\"create_fuel\":{},\"process_fuel\":{},\"reset_fuel\":{},\"destroy_fuel\":{},\"allocation_fuel\":{},\"other_fuel\":{},\"guest_call_count\":{},\"process_call_count\":{},\"engine_creation_nanoseconds\":{},\"module_compile_nanoseconds\":{},\"instance_initialization_nanoseconds\":{},\"engine_creation_count\":{},\"module_compile_count\":{},\"module_cache_hits\":{},\"module_cache_misses\":{},\"diagnostics\":{}}}",
            f.total_consumed,
            f.create_fuel,
            f.process_fuel,
            f.reset_fuel,
            f.destroy_fuel,
            f.allocation_fuel,
            f.other_fuel,
            f.guest_call_count,
            f.process_call_count,
            f.engine_creation_nanoseconds,
            f.module_compile_nanoseconds,
            f.instance_initialization_nanoseconds,
            f.engine_creation_count,
            f.module_compile_count,
            f.module_cache_hits,
            f.module_cache_misses,
            execution_diagnostics_json(f.diagnostics.as_ref(), f.total_consumed)
        ),
        None => "null".into(),
    }
}

fn execution_diagnostics_json(
    diagnostics: Option<&functone_plugin_host::PluginExecutionDiagnostics>,
    total_guest_fuel: u64,
) -> String {
    let Some(value) = diagnostics else {
        return "null".into();
    };
    let mean = (value.successful_process_calls > 0)
        .then(|| value.process_fuel_total as f64 / value.successful_process_calls as f64);
    let process_fuel_per_frame = (value.processed_frames > 0)
        .then(|| value.process_fuel_total as f64 / value.processed_frames as f64);
    let total_fuel_per_frame = (value.processed_frames > 0)
        .then(|| total_guest_fuel as f64 / value.processed_frames as f64);
    let percentile = |basis_points| {
        value
            .percentile_estimate(basis_points)
            .map(|estimate| {
                format!(
                    "{{\"nearest_rank\":{},\"lower_bound\":{},\"upper_bound\":{},\"estimate\":{}}}",
                    estimate.nearest_rank,
                    estimate.lower_bound,
                    estimate.upper_bound,
                    estimate.estimate
                )
            })
            .unwrap_or_else(|| "null".into())
    };
    let histogram = value
        .process_fuel_histogram
        .iter()
        .map(u64::to_string)
        .collect::<Vec<_>>()
        .join(",");
    format!(
        "{{\"process_attempts\":{},\"failed_process_calls\":{},\"successful_process_calls\":{},\"processed_frames\":{},\"processed_channel_frames\":{},\"process_fuel_min\":{},\"process_fuel_max\":{},\"process_fuel_total\":{},\"process_fuel_mean\":{},\"process_fuel_per_processed_frame\":{},\"total_guest_fuel_per_processed_frame\":{},\"process_fuel_median\":{},\"process_fuel_p95\":{},\"process_fuel_p99\":{},\"process_fuel_histogram\":[{}],\"percentile_method\":\"nearest_rank_log2_bucket_upper_bound\",\"process_guest_elapsed_nanoseconds\":{},\"manifest_reserved_guest_memory_bytes\":{},\"initial_committed_linear_memory_bytes\":{},\"maximum_observed_linear_memory_bytes\":{},\"final_linear_memory_bytes\":{},\"project_peak_aggregate_linear_memory_bytes\":{},\"histogram_storage_bytes\":{}}}",
        value.process_attempts,
        value.failed_process_calls,
        value.successful_process_calls,
        value.processed_frames,
        value.processed_channel_frames,
        value
            .process_fuel_min
            .map_or_else(|| "null".into(), |v| v.to_string()),
        value
            .process_fuel_max
            .map_or_else(|| "null".into(), |v| v.to_string()),
        value.process_fuel_total,
        mean.map_or_else(|| "null".into(), |v| format!("{v:.3}")),
        process_fuel_per_frame.map_or_else(|| "null".into(), |v| format!("{v:.3}")),
        total_fuel_per_frame.map_or_else(|| "null".into(), |v| format!("{v:.3}")),
        percentile(5_000),
        percentile(9_500),
        percentile(9_900),
        histogram,
        value.process_guest_elapsed_nanoseconds,
        value.manifest_reserved_guest_memory_bytes,
        value
            .initial_committed_linear_memory_bytes
            .map_or_else(|| "null".into(), |v| v.to_string()),
        value
            .maximum_observed_linear_memory_bytes
            .map_or_else(|| "null".into(), |v| v.to_string()),
        value
            .final_linear_memory_bytes
            .map_or_else(|| "null".into(), |v| v.to_string()),
        value.project_peak_aggregate_linear_memory_bytes,
        value.histogram_storage_bytes
    )
}

#[cfg(feature = "plugin-wasmtime")]
fn accumulate_fuel_usage(
    total: &mut functone_plugin_host::PluginFuelUsage,
    before: &functone_plugin_host::PluginFuelUsage,
    after: &functone_plugin_host::PluginFuelUsage,
) {
    total.total_consumed = total
        .total_consumed
        .saturating_add(after.total_consumed.saturating_sub(before.total_consumed));
    total.create_fuel = total
        .create_fuel
        .saturating_add(after.create_fuel.saturating_sub(before.create_fuel));
    total.process_fuel = total
        .process_fuel
        .saturating_add(after.process_fuel.saturating_sub(before.process_fuel));
    total.reset_fuel = total
        .reset_fuel
        .saturating_add(after.reset_fuel.saturating_sub(before.reset_fuel));
    total.destroy_fuel = total
        .destroy_fuel
        .saturating_add(after.destroy_fuel.saturating_sub(before.destroy_fuel));
    total.guest_call_count = total.guest_call_count.saturating_add(
        after
            .guest_call_count
            .saturating_sub(before.guest_call_count),
    );
    total.process_call_count = total.process_call_count.saturating_add(
        after
            .process_call_count
            .saturating_sub(before.process_call_count),
    );
    total.instance_count = total
        .instance_count
        .saturating_add(after.instance_count.saturating_sub(before.instance_count));
    total.allocation_fuel = total
        .allocation_fuel
        .saturating_add(after.allocation_fuel.saturating_sub(before.allocation_fuel));
    total.other_fuel = total
        .other_fuel
        .saturating_add(after.other_fuel.saturating_sub(before.other_fuel));
    total.engine_creation_nanoseconds = total.engine_creation_nanoseconds.saturating_add(
        after
            .engine_creation_nanoseconds
            .saturating_sub(before.engine_creation_nanoseconds),
    );
    total.module_compile_nanoseconds = total.module_compile_nanoseconds.saturating_add(
        after
            .module_compile_nanoseconds
            .saturating_sub(before.module_compile_nanoseconds),
    );
    total.instance_initialization_nanoseconds =
        total.instance_initialization_nanoseconds.saturating_add(
            after
                .instance_initialization_nanoseconds
                .saturating_sub(before.instance_initialization_nanoseconds),
        );
    total.engine_creation_count = total.engine_creation_count.saturating_add(
        after
            .engine_creation_count
            .saturating_sub(before.engine_creation_count),
    );
    total.module_compile_count = total.module_compile_count.saturating_add(
        after
            .module_compile_count
            .saturating_sub(before.module_compile_count),
    );
    total.module_cache_hits = total.module_cache_hits.saturating_add(
        after
            .module_cache_hits
            .saturating_sub(before.module_cache_hits),
    );
    total.module_cache_misses = total.module_cache_misses.saturating_add(
        after
            .module_cache_misses
            .saturating_sub(before.module_cache_misses),
    );
}

#[cfg(feature = "plugin-wasmtime")]
fn fuel_usage_delta(
    before: &functone_plugin_host::PluginFuelUsage,
    after: &functone_plugin_host::PluginFuelUsage,
) -> functone_plugin_host::PluginFuelUsage {
    let mut delta = functone_plugin_host::PluginFuelUsage::default();
    accumulate_fuel_usage(&mut delta, before, after);
    if let (Some(before_diagnostics), Some(after_diagnostics)) =
        (before.diagnostics.as_ref(), after.diagnostics.as_ref())
    {
        if before_diagnostics.process_fuel_histogram.len() != 65
            || after_diagnostics.process_fuel_histogram.len() != 65
        {
            // Fuel totals remain valid, but never emit or merge a malformed
            // histogram into a render summary.
            return delta;
        }
        let mut diagnostics = after_diagnostics.clone();
        diagnostics.process_attempts = after_diagnostics
            .process_attempts
            .saturating_sub(before_diagnostics.process_attempts);
        diagnostics.failed_process_calls = after_diagnostics
            .failed_process_calls
            .saturating_sub(before_diagnostics.failed_process_calls);
        diagnostics.successful_process_calls = after_diagnostics
            .successful_process_calls
            .saturating_sub(before_diagnostics.successful_process_calls);
        diagnostics.processed_frames = after_diagnostics
            .processed_frames
            .saturating_sub(before_diagnostics.processed_frames);
        diagnostics.processed_channel_frames = after_diagnostics
            .processed_channel_frames
            .saturating_sub(before_diagnostics.processed_channel_frames);
        diagnostics.process_fuel_total = after_diagnostics
            .process_fuel_total
            .saturating_sub(before_diagnostics.process_fuel_total);
        diagnostics.process_guest_elapsed_nanoseconds = after_diagnostics
            .process_guest_elapsed_nanoseconds
            .saturating_sub(before_diagnostics.process_guest_elapsed_nanoseconds);
        for (bucket, before_count) in diagnostics
            .process_fuel_histogram
            .iter_mut()
            .zip(&before_diagnostics.process_fuel_histogram)
        {
            *bucket = bucket.saturating_sub(*before_count);
        }
        // A fresh render ledger can preserve exact observed extrema. For a
        // slice taken after earlier calls, the bounded histogram cannot
        // reconstruct exact extrema for just this slice, so report them as
        // unavailable instead of replacing them with bucket boundaries.
        let fresh_ledger = before_diagnostics.successful_process_calls == 0;
        diagnostics.process_fuel_min = fresh_ledger
            .then_some(after_diagnostics.process_fuel_min)
            .flatten();
        diagnostics.process_fuel_max = fresh_ledger
            .then_some(after_diagnostics.process_fuel_max)
            .flatten();
        delta.diagnostics = Some(diagnostics);
    }
    delta
}

fn q(value: &str) -> String {
    serde_json::to_string(value).unwrap_or_else(|_| "\"\"".into())
}

pub(crate) fn validate_command(rest: &[String]) -> Result<(), String> {
    let (input, options, bundles, fuel) = parse_options(rest)?;
    if options.graph != "main" {
        return Err("Project v2 supports Graph `main` only".into());
    }
    let bytes = read_limited(&input)?;
    let mut project = parse_project(&bytes)?;
    if options.local_data_root.is_some() && project.format_version != 3 {
        return Err("--plugin-data-root is only valid for Project Format v3 Data bindings".into());
    }
    project.local_data_root = options.local_data_root.clone();
    if project.settings.output_frames > options.limits.output_frames {
        return Err("Resource Limit: Project v2 output_frames exceeds the selected profile".into());
    }
    let validation_range = options
        .range
        .as_deref()
        .map(|spec| crate::parse_frame_range(spec, project.settings.sample_rate))
        .transpose()?;
    if validation_range
        .is_some_and(|range| range.end > project.settings.output_frames || range.start >= range.end)
    {
        return Err("Exact Range is outside Project v2 output_frames".into());
    }
    let targets = if let Some(node) = options.node.as_ref() {
        let expected_port = if project.instruments.contains_key(node) {
            "audio"
        } else if project.audio_plugins.contains_key(node) {
            "output"
        } else {
            return Err(format!("Node Output audio Node `{node}` does not exist"));
        };
        if options.port.as_deref() != Some(expected_port) {
            return Err(format!(
                "Node Output for `{node}` requires port `{expected_port}`"
            ));
        }
        vec![node.clone()]
    } else {
        project
            .outputs
            .get(&options.output)
            .cloned()
            .ok_or_else(|| format!("Project v2 Output `{}` does not exist", options.output))?
    };
    let selected_order = audio_dependency_order(&project, &targets)?;
    #[cfg(not(feature = "plugin-wasmtime"))]
    {
        let _ = (
            project,
            bundles,
            fuel,
            validation_range,
            targets,
            selected_order,
        );
        Err(
            "Project Format v2 Plugin validation requires a Native build with `plugin-wasmtime`"
                .into(),
        )
    }
    #[cfg(feature = "plugin-wasmtime")]
    {
        let runtime = functone_plugin_host::PluginRuntime::new(
            functone_plugin_host::PluginFuelLedger::default(),
        )
        .map_err(|error| error.to_string())?;
        let mut memory = 0u64;
        let mut aggregate_create_data_bytes = 0usize;
        let mut aggregate_inline_encoded_bytes = 0usize;
        let mut minimum_block = MAX_BLOCK as u32;
        let mut node_layouts = BTreeMap::new();
        let selected_nodes = selected_order.iter().collect::<BTreeSet<_>>();
        for node in project.instruments.values() {
            let bundle = resolve_project_bundle(
                &project,
                &node.id,
                &node.plugin_id,
                &node.plugin_version,
                &node.module_sha256,
                bundles.get(&node.plugin_id).map(PathBuf::as_path),
            )?;
            let manifest = bundle.manifest();
            let layout = validate_runtime_contract(manifest, &node.id)?;
            node_layouts.insert(node.id.clone(), layout);
            runtime
                .validate_module_structure_v2(match &bundle {
                    ProjectBundle::V2(b) => b,
                    ProjectBundle::V3(b) => &b.abi_v2_bundle,
                })
                .map_err(|error| {
                    format!("Module Structure Error at Node `{}`: {error}", node.id)
                })?;
            let values = parameter_values(&node.parameters)?;
            validate_parameters(&manifest.parameters, &values)
                .map_err(|error| format!("Node `{}` Parameters: {error}", node.id))?;
            let assets = bundle.assets(
                project
                    .data_bindings
                    .get(&node.id)
                    .map(Vec::as_slice)
                    .unwrap_or(&[]),
                project.local_data_root.as_deref(),
            )?;
            bundle
                .validate_assets(&assets)
                .map_err(|error| format!("Node `{}` Create Data: {error}", node.id))?;
            add_project_data_reservation(
                &mut aggregate_create_data_bytes,
                &mut aggregate_inline_encoded_bytes,
                &assets,
                project
                    .data_bindings
                    .get(&node.id)
                    .map(Vec::as_slice)
                    .unwrap_or(&[]),
            )?;
            let producer = &project.producers[&node.producer];
            for event in &producer.events {
                if !bundle
                    .manifest()
                    .events
                    .iter()
                    .any(|declared| declared == &event.event_type)
                {
                    return Err(format!(
                        "Node `{}` Event at frame {} is not declared by Plugin",
                        node.id, event.absolute_frame
                    ));
                }
            }
            let block = u64::from(manifest.resources.max_block_frames.min(4096));
            if block == 0 {
                return Err(format!(
                    "Resource Limit: Node `{}` has a zero Process block limit",
                    node.id
                ));
            }
            for start in (0..project.settings.output_frames).step_by(block as usize) {
                let end = start.saturating_add(block);
                let first = producer
                    .events
                    .partition_point(|event| event.absolute_frame < start);
                let last = producer
                    .events
                    .partition_point(|event| event.absolute_frame < end);
                let events_in_block = last - first;
                if events_in_block > manifest.resources.max_events_per_block as usize {
                    return Err(format!(
                        "Resource Limit: Node `{}` has {events_in_block} Events in block starting at frame {start}, above the Manifest limit",
                        node.id
                    ));
                }
            }
            if selected_nodes.contains(&node.id) {
                memory = memory
                    .checked_add(manifest.resources.guest_memory_bytes as u64)
                    .ok_or("Guest Memory reservation overflow")?;
                minimum_block = minimum_block.min(manifest.resources.max_block_frames);
            }
        }
        for node in project.audio_plugins.values() {
            let bundle = resolve_project_bundle(
                &project,
                &node.id,
                &node.plugin_id,
                &node.plugin_version,
                &node.module_sha256,
                bundles.get(&node.plugin_id).map(PathBuf::as_path),
            )?;
            let manifest = bundle.manifest();
            let layout = validate_audio_runtime_contract(manifest, &node.id)?;
            node_layouts.insert(node.id.clone(), layout);
            runtime
                .validate_module_structure_v2(match &bundle {
                    ProjectBundle::V2(b) => b,
                    ProjectBundle::V3(b) => &b.abi_v2_bundle,
                })
                .map_err(|error| {
                    format!("Module Structure Error at Node `{}`: {error}", node.id)
                })?;
            let values = parameter_values(&node.parameters)?;
            validate_parameters(&manifest.parameters, &values)
                .map_err(|error| format!("Node `{}` Parameters: {error}", node.id))?;
            let assets = bundle.assets(
                project
                    .data_bindings
                    .get(&node.id)
                    .map(Vec::as_slice)
                    .unwrap_or(&[]),
                project.local_data_root.as_deref(),
            )?;
            bundle
                .validate_assets(&assets)
                .map_err(|error| format!("Node `{}` Create Data: {error}", node.id))?;
            add_project_data_reservation(
                &mut aggregate_create_data_bytes,
                &mut aggregate_inline_encoded_bytes,
                &assets,
                project
                    .data_bindings
                    .get(&node.id)
                    .map(Vec::as_slice)
                    .unwrap_or(&[]),
            )?;
            if selected_nodes.contains(&node.id) {
                memory = memory
                    .checked_add(manifest.resources.guest_memory_bytes as u64)
                    .ok_or("Guest Memory reservation overflow")?;
                minimum_block = minimum_block.min(manifest.resources.max_block_frames);
            }
        }
        for node in project.audio_plugins.values() {
            let source_layout = node_layouts.get(&node.input).copied().ok_or_else(|| {
                format!(
                    "Audio connection `{}` -> `{}` has no resolved source channel shape",
                    node.input, node.id
                )
            })?;
            let target_layout = node_layouts
                .get(&node.id)
                .copied()
                .ok_or_else(|| format!("Audio Node `{}` has no resolved channel shape", node.id))?;
            if source_layout != target_layout {
                return Err(format!(
                    "Audio connection `{}` -> `{}` has incompatible channel layouts ({source_layout:?} -> {target_layout:?}); automatic conversion is unsupported",
                    node.input, node.id
                ));
            }
        }
        let target_layout = targets
            .first()
            .and_then(|target| node_layouts.get(target))
            .copied()
            .ok_or("Project v2 Output has no resolved channel shape")?;
        if targets
            .iter()
            .any(|target| node_layouts.get(target).copied() != Some(target_layout))
        {
            return Err("Project v2 Output roots have incompatible channel layouts".into());
        }
        let selected_extent =
            validation_range.map_or(project.settings.output_frames, |range| range.end);
        let requested_ceiling = options.plugin_block_frames.unwrap_or(MAX_BLOCK as u32);
        minimum_block = minimum_block.min(requested_ceiling);
        let manifest_limited = minimum_block < requested_ceiling;
        let selected_capture =
            selected_extent.saturating_sub(validation_range.map_or(0, |range| range.start));
        let selected_channels = selected_order
            .iter()
            .map(|id| {
                node_layouts
                    .get(id)
                    .copied()
                    .ok_or_else(|| format!("Project v2 Node `{id}` has no resolved channel shape"))
                    .map(functone_plugin_host::AudioChannelLayoutV2::count)
            })
            .collect::<Result<Vec<_>, _>>()?;
        let host_audio_frames = project_v2_audio_buffer_channel_frames(
            selected_capture,
            minimum_block,
            &selected_channels,
            target_layout.count(),
        )?;
        if host_audio_frames > options.limits.intermediate_channel_frames {
            return Err(format!(
                "Resource Limit: Project v2 Host audio buffers require {host_audio_frames} channel-frames, above profile limit {}",
                options.limits.intermediate_channel_frames
            ));
        }
        let output_bytes =
            project_v2_wav_data_bytes(selected_capture, target_layout.count(), options.format)?;
        if output_bytes > 256 * 1024 * 1024 {
            return Err(format!(
                "Resource limit: Project v2 WAV data needs {output_bytes} bytes; limit is 268435456"
            ));
        }
        let calls = project
            .settings
            .output_frames
            .div_ceil(u64::from(minimum_block))
            .checked_mul(selected_order.len() as u64)
            .ok_or("Process call count overflow")?;
        if memory > 256 * 1024 * 1024 || selected_order.len() > 16 || calls > 1_000_000 {
            return Err(
                "Resource Limit: Project v2 Instrument memory/count/Process budget exceeded".into(),
            );
        }
        if options.json || options.plugin_diagnostics {
            println!(
                "{{\"project_format_version\":{},\"status\":\"success\",\"guest_dsp_executed\":false,\"plugin_diagnostics_requested\":{},\"plugin_dsp_diagnostics_collected\":false,\"instrument_count\":{},\"audio_plugin_count\":{},\"event_count\":{},\"guest_memory_reservation_bytes\":{},\"host_audio_channel_frames_estimate\":{host_audio_frames},\"target_channel_count\":{},\"graph_stereo_supported\":true,\"public_stereo_render_supported\":{},\"process_calls_estimate\":{calls},\"requested_plugin_block_frames\":{},\"effective_plugin_block_frames\":{},\"manifest_limited_plugin_block_frames\":{manifest_limited},\"fuel_policy\":{{\"per_call\":{},\"per_instrument\":{},\"per_project\":{},\"mode\":{},\"explicit_per_call_override\":{},\"base_per_call\":{},\"process_fuel_per_frame\":{},\"effective_max_process_call\":{},\"hard_per_call_ceiling\":{}}}}}",
                project.format_version,
                options.plugin_diagnostics,
                project.instruments.len(),
                project.audio_plugins.len(),
                project
                    .producers
                    .values()
                    .map(|item| item.events.len())
                    .sum::<usize>(),
                memory,
                target_layout.count(),
                target_layout == functone_plugin_host::AudioChannelLayoutV2::Stereo,
                options
                    .plugin_block_frames
                    .map_or_else(|| "null".to_owned(), |value| value.to_string()),
                minimum_block,
                fuel.per_call,
                fuel.per_instrument,
                fuel.per_project,
                q(fuel.policy_mode()),
                fuel.process_fuel_per_frame.is_none(),
                fuel.per_call,
                fuel.process_fuel_per_frame
                    .map_or_else(|| "null".to_owned(), |value| value.to_string()),
                fuel.effective_process_call_ceiling(minimum_block)
                    .unwrap_or(0),
                functone_plugin_host::MAX_FUEL_PER_CALL
            );
        } else if target_layout == functone_plugin_host::AudioChannelLayoutV2::Stereo {
            println!(
                "Project Format v2 Stereo graph is valid; public Stereo render is pending CY7c.6c.3. No Guest DSP was executed."
            );
        } else {
            println!("Project Format v2 is valid; no Guest DSP was executed.");
        }
        Ok(())
    }
}

fn validate_parameters(
    schemas: &[functone_plugin_host::ParameterSchema],
    values: &functone_plugin_host::PluginParameterSet,
) -> Result<(), String> {
    functone_plugin_host::validate_parameter_set(schemas, values)
}

#[cfg(feature = "plugin-wasmtime")]
fn add_project_data_reservation(
    total_decoded: &mut usize,
    total_encoded_inline: &mut usize,
    assets: &[functone_plugin_host::InstrumentAssetV2],
    bindings: &[InlineDataBindingV3],
) -> Result<(), String> {
    let decoded = assets
        .iter()
        .try_fold(0usize, |sum, asset| sum.checked_add(asset.bytes.len()))
        .ok_or("Project Create Data byte count overflow")?;
    *total_decoded = total_decoded
        .checked_add(decoded)
        .ok_or("Project Create Data byte count overflow")?;
    let encoded = bindings
        .iter()
        .try_fold(0usize, |sum, binding| {
            sum.checked_add(binding.payload.as_ref().map_or(0, String::len))
        })
        .ok_or("Project encoded Data byte count overflow")?;
    *total_encoded_inline = total_encoded_inline
        .checked_add(encoded)
        .ok_or("Project encoded Data byte count overflow")?;
    let transient = total_decoded
        .checked_mul(3)
        .and_then(|copies| copies.checked_add(*total_encoded_inline))
        .ok_or("Project Create Data transient memory overflow")?;
    if transient > MAX_INLINE_TRANSIENT_BYTES {
        return Err(format!(
            "Project Create Data transient memory estimate {transient} exceeds {MAX_INLINE_TRANSIENT_BYTES} bytes"
        ));
    }
    Ok(())
}

pub(crate) fn render_stems_if_v2(args: &[String]) -> Result<Option<()>, String> {
    if args.get(1).map(String::as_str) != Some("render") {
        return Ok(None);
    }
    // Stem render requires FILE as its first operand. Do not parse the v1
    // options here: their value operands (for example --request FILE) are
    // owned by the v1 Stem parser and are not Project paths.
    let Some(path) = args.get(2).filter(|value| !value.starts_with('-')) else {
        return Ok(None);
    };
    let path = PathBuf::from(path);
    if !is_v2_file(&path)? {
        return Ok(None);
    }
    match render_stems_v2(args) {
        Ok(()) => Ok(Some(())),
        Err(error)
            if args
                .iter()
                .any(|arg| arg == "--json" || arg == "--plugin-diagnostics") =>
        {
            println!("{}", failure_report(&error));
            Err("Project v2 Stem render failed; see JSON report".into())
        }
        Err(error) => Err(error),
    }
}

fn render_stems_v2(args: &[String]) -> Result<(), String> {
    let project_path = args
        .get(2)
        .filter(|value| !value.starts_with('-'))
        .map(PathBuf::from)
        .ok_or("Project v2 Stem Render requires an input Project path")?;
    let bytes = read_limited(&project_path)?;
    let mut project = parse_project(&bytes)?;
    let mut output_dir = None;
    let mut format = PcmFormat::Pcm24;
    let mut range = None;
    let mut bundles: BTreeMap<String, PathBuf> = BTreeMap::new();
    let mut local_data_root = None;
    let mut fuel = functone_plugin_host::InstrumentFuelPolicyV2::default();
    let mut limits = crate::limits_for_profile(crate::resource_limits::ResourceProfile::Standard);
    let mut json = false;
    let mut plugin_block_frames = None;
    let mut plugin_diagnostics = false;
    let mut i = 2;
    while i < args.len() {
        let arg = args[i].as_str();
        if matches!(
            arg,
            "--output-dir"
                | "--format"
                | "--range"
                | "--plugin-bundle"
                | "--plugin-data-root"
                | "--plugin-fuel-per-call"
                | "--plugin-fuel-per-note"
                | "--plugin-fuel-total"
                | "--plugin-block-frames"
                | "--profile"
                | "--limit"
        ) {
            let value = args
                .get(i + 1)
                .ok_or_else(|| format!("{arg} requires a value"))?;
            match arg {
                "--output-dir" => output_dir = Some(PathBuf::from(value)),
                "--format" => {
                    format = match value.as_str() {
                        "pcm16" => PcmFormat::Pcm16,
                        "pcm24" => PcmFormat::Pcm24,
                        _ => return Err("--format must be pcm16 or pcm24".into()),
                    }
                }
                "--range" => range = Some(value.clone()),
                "--plugin-bundle" => {
                    let (id, path) = value
                        .split_once('=')
                        .ok_or("--plugin-bundle expects ID=PATH")?;
                    if id.is_empty()
                        || path.is_empty()
                        || bundles.insert(id.into(), PathBuf::from(path)).is_some()
                    {
                        return Err("invalid or duplicate --plugin-bundle".into());
                    }
                }
                "--plugin-data-root" => {
                    if local_data_root.replace(PathBuf::from(value)).is_some() {
                        return Err("--plugin-data-root may only be specified once".into());
                    }
                }
                "--plugin-fuel-per-call" => {
                    fuel.per_call = parse_fuel(value, arg)?;
                    fuel.process_fuel_per_frame = None;
                }
                "--plugin-fuel-per-note" => fuel.per_instrument = parse_fuel(value, arg)?,
                "--plugin-fuel-total" => fuel.per_project = parse_fuel(value, arg)?,
                "--plugin-block-frames" => {
                    if plugin_block_frames.is_some() {
                        return Err("--plugin-block-frames may only be specified once".into());
                    }
                    plugin_block_frames = Some(parse_plugin_block_frames(value)?);
                }
                "--profile" => {
                    limits = crate::limits_for_profile(
                        crate::resource_limits::ResourceProfile::parse(value)?,
                    )
                }
                "--limit" => {
                    let (key, raw) = value.split_once('=').ok_or("--limit expects KEY=VALUE")?;
                    limits.set_override(
                        key,
                        raw.parse::<u64>()
                            .map_err(|_| "--limit value must be a u64")?,
                    )?;
                }
                _ => unreachable!(),
            }
            i += 2;
        } else if arg == "--json" {
            json = true;
            i += 1;
        } else if arg == "--stats" {
            i += 1;
        } else if arg == "--plugin-diagnostics" {
            if plugin_diagnostics {
                return Err("--plugin-diagnostics may only be specified once".into());
            }
            plugin_diagnostics = true;
            i += 1;
        } else if arg.starts_with('-') {
            return Err(format!("unsupported Project v2 Stem option `{arg}`"));
        } else {
            i += 1;
        }
    }
    if local_data_root.is_some() && project.format_version != 3 {
        return Err("--plugin-data-root is only valid for Project Format v3 Data bindings".into());
    }
    project.local_data_root = local_data_root;
    fuel.validate().map_err(|error| error.to_string())?;
    let output_dir =
        output_dir.ok_or("Project v2 Stem Render requires --output-dir NEW_DIRECTORY")?;
    #[cfg(not(feature = "plugin-wasmtime"))]
    {
        let _ = (project, bundles, fuel, format, range);
        Err("Project Format v2 Stem Render requires `plugin-wasmtime`".into())
    }
    #[cfg(feature = "plugin-wasmtime")]
    {
        let started = Instant::now();
        let rate = SampleRate::new(project.settings.sample_rate).ok_or("invalid sample rate")?;
        let range = range
            .map(|spec| crate::parse_frame_range(&spec, rate.get()))
            .transpose()?;
        let range = range.map(|range| (range.start, range.end));
        let extent = range.map_or(project.settings.output_frames, |(_, end)| end);
        if extent > limits.output_frames {
            return Err(format!(
                "Resource limit: Project v2 Stem render requires {extent} frames, limit {}",
                limits.output_frames
            ));
        }
        let requested_ceiling = plugin_block_frames.unwrap_or(MAX_BLOCK as u32);
        let parent = output_dir.parent().unwrap_or(Path::new("."));
        fs::create_dir_all(parent)
            .map_err(|error| format!("cannot create Stem parent: {error}"))?;
        match fs::symlink_metadata(&output_dir) {
            Ok(_) => {
                return Err(format!(
                    "Stem output directory `{}` already exists",
                    output_dir.display()
                ));
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(format!("cannot inspect Stem output path: {error}")),
        }
        let stage = parent.join(format!(
            ".cy7c2b-stems-{}-{}",
            std::process::id(),
            started_id()
        ));
        fs::create_dir(&stage)
            .map_err(|error| format!("cannot create Stem staging directory: {error}"))?;
        let mut report = None;
        let result: Result<(), String> = (|| {
            let ledger =
                functone_plugin_host::PluginFuelLedger::with_diagnostics(plugin_diagnostics);
            let runtime = functone_plugin_host::PluginRuntime::new(ledger.clone())
                .map_err(|error| error.to_string())?;
            use functone_plugin_host::AudioChannelLayoutV2;
            let mut node_layouts = BTreeMap::new();
            let mut node_resources = BTreeMap::new();
            let mut resolved_assets = BTreeMap::new();
            let mut aggregate_create_data_bytes = 0usize;
            let mut aggregate_inline_encoded_bytes = 0usize;
            for node in project.instruments.values() {
                let bundle = resolve_project_bundle(
                    &project,
                    &node.id,
                    &node.plugin_id,
                    &node.plugin_version,
                    &node.module_sha256,
                    bundles.get(&node.plugin_id).map(PathBuf::as_path),
                )?;
                let manifest = bundle.manifest();
                let layout = validate_runtime_contract(manifest, &node.id)?;
                node_layouts.insert(node.id.clone(), layout);
                runtime
                    .validate_module_structure_v2(match &bundle {
                        ProjectBundle::V2(b) => b,
                        ProjectBundle::V3(b) => &b.abi_v2_bundle,
                    })
                    .map_err(|error| {
                        format!("Module Structure Error at Node `{}`: {error}", node.id)
                    })?;
                let parameters = parameter_values(&node.parameters)?;
                validate_parameters(&manifest.parameters, &parameters)
                    .map_err(|error| format!("Node `{}` Parameters: {error}", node.id))?;
                let assets = bundle.assets(
                    project
                        .data_bindings
                        .get(&node.id)
                        .map(Vec::as_slice)
                        .unwrap_or(&[]),
                    project.local_data_root.as_deref(),
                )?;
                bundle
                    .validate_assets(&assets)
                    .map_err(|error| format!("Node `{}` Create Data: {error}", node.id))?;
                add_project_data_reservation(
                    &mut aggregate_create_data_bytes,
                    &mut aggregate_inline_encoded_bytes,
                    &assets,
                    project
                        .data_bindings
                        .get(&node.id)
                        .map(Vec::as_slice)
                        .unwrap_or(&[]),
                )?;
                resolved_assets.insert(node.id.clone(), assets);
                for event in &project.producers[&node.producer].events {
                    if !bundle
                        .manifest()
                        .events
                        .iter()
                        .any(|name| name == &event.event_type)
                    {
                        return Err(format!(
                            "Node `{}` Event at frame {} is not declared by Plugin",
                            node.id, event.absolute_frame
                        ));
                    }
                }
                node_resources.insert(
                    node.id.clone(),
                    (
                        manifest.resources.guest_memory_bytes,
                        manifest.resources.max_block_frames,
                        manifest.resources.max_events_per_block,
                    ),
                );
            }
            for node in project.audio_plugins.values() {
                let bundle = resolve_project_bundle(
                    &project,
                    &node.id,
                    &node.plugin_id,
                    &node.plugin_version,
                    &node.module_sha256,
                    bundles.get(&node.plugin_id).map(PathBuf::as_path),
                )?;
                let manifest = bundle.manifest();
                let layout = validate_audio_runtime_contract(manifest, &node.id)?;
                node_layouts.insert(node.id.clone(), layout);
                runtime
                    .validate_module_structure_v2(match &bundle {
                        ProjectBundle::V2(b) => b,
                        ProjectBundle::V3(b) => &b.abi_v2_bundle,
                    })
                    .map_err(|error| {
                        format!("Module Structure Error at Node `{}`: {error}", node.id)
                    })?;
                let parameters = parameter_values(&node.parameters)?;
                validate_parameters(&manifest.parameters, &parameters)
                    .map_err(|error| format!("Node `{}` Parameters: {error}", node.id))?;
                let assets = bundle.assets(
                    project
                        .data_bindings
                        .get(&node.id)
                        .map(Vec::as_slice)
                        .unwrap_or(&[]),
                    project.local_data_root.as_deref(),
                )?;
                bundle
                    .validate_assets(&assets)
                    .map_err(|error| format!("Node `{}` Create Data: {error}", node.id))?;
                add_project_data_reservation(
                    &mut aggregate_create_data_bytes,
                    &mut aggregate_inline_encoded_bytes,
                    &assets,
                    project
                        .data_bindings
                        .get(&node.id)
                        .map(Vec::as_slice)
                        .unwrap_or(&[]),
                )?;
                resolved_assets.insert(node.id.clone(), assets);
                node_resources.insert(
                    node.id.clone(),
                    (
                        manifest.resources.guest_memory_bytes,
                        manifest.resources.max_block_frames,
                        manifest.resources.max_events_per_block,
                    ),
                );
            }
            for node in project.audio_plugins.values() {
                let source_layout = node_layouts.get(&node.input).copied().ok_or_else(|| {
                    format!(
                        "Audio connection `{}` -> `{}` has no channel layout",
                        node.input, node.id
                    )
                })?;
                let target_layout = node_layouts
                    .get(&node.id)
                    .copied()
                    .ok_or_else(|| format!("Audio Node `{}` has no channel layout", node.id))?;
                if source_layout != target_layout {
                    return Err(format!(
                        "Audio connection `{}` -> `{}` has incompatible channel layouts ({source_layout:?} -> {target_layout:?}); automatic conversion is unsupported",
                        node.input, node.id
                    ));
                }
            }
            let output_frames = extent.saturating_sub(range.map_or(0, |value| value.0));
            let mut total_stem_channel_frames = 0_u64;
            let mut total_stem_wav_bytes = 0_u64;
            let mut aggregate_calls = 0_u64;
            for target in &project.audio_order {
                let closure = audio_dependency_order(&project, std::slice::from_ref(target))?;
                if closure.len() > 16 {
                    return Err(format!(
                        "Resource limit: Project v2 Stem target `{target}` exceeds 16 active Plugin Instances"
                    ));
                }
                let target_layout = node_layouts
                    .get(target)
                    .copied()
                    .ok_or_else(|| format!("Stem target `{target}` has no channel layout"))?;
                let mut block = requested_ceiling.min(MAX_BLOCK as u32);
                let mut target_memory = 0_u64;
                for node_id in &closure {
                    let (memory, max_block, max_events) = node_resources
                        .get(node_id)
                        .copied()
                        .ok_or_else(|| format!("Stem Node `{node_id}` has no Resource Manifest"))?;
                    target_memory = target_memory
                        .checked_add(u64::from(memory))
                        .ok_or("Guest Memory reservation overflow")?;
                    block = block.min(max_block);
                    if let Some(instrument) = project.instruments.get(node_id) {
                        let events = &project.producers[&instrument.producer].events;
                        let mut current = 0_u64;
                        while current < extent {
                            let end = current.saturating_add(u64::from(block.max(1))).min(extent);
                            let first =
                                events.partition_point(|event| event.absolute_frame < current);
                            let last = events.partition_point(|event| event.absolute_frame < end);
                            if last - first > max_events as usize {
                                return Err(format!(
                                    "Resource limit: Stem Node `{node_id}` Event count in block [{current},{end}) exceeds Manifest limit {max_events}"
                                ));
                            }
                            current = end;
                        }
                    }
                }
                if block == 0 {
                    return Err(format!(
                        "Resource limit: Stem target `{target}` has no usable Process block"
                    ));
                }
                if target_memory > 256 * 1024 * 1024 {
                    return Err(format!(
                        "Resource limit: Stem target `{target}` reserves {target_memory} Guest Memory bytes; limit is 268435456"
                    ));
                }
                let closure_channels = closure
                    .iter()
                    .map(|node_id| {
                        node_layouts
                            .get(node_id)
                            .copied()
                            .map(AudioChannelLayoutV2::count)
                            .ok_or_else(|| format!("Stem Node `{node_id}` has no channel layout"))
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                let buffer_channel_frames = project_v2_audio_buffer_channel_frames(
                    output_frames,
                    block,
                    &closure_channels,
                    target_layout.count(),
                )?;
                if buffer_channel_frames > limits.intermediate_channel_frames {
                    return Err(format!(
                        "Resource limit: Stem target `{target}` Host buffers require {buffer_channel_frames} channel-frames, limit {}",
                        limits.intermediate_channel_frames
                    ));
                }
                total_stem_channel_frames = total_stem_channel_frames
                    .checked_add(
                        output_frames
                            .checked_mul(u64::from(target_layout.count()))
                            .ok_or("Project v2 Stem channel-frame overflow")?,
                    )
                    .ok_or("Project v2 Stem channel-frame total overflow")?;
                let wav_data_bytes =
                    project_v2_wav_data_bytes(output_frames, target_layout.count(), format)?;
                total_stem_wav_bytes = total_stem_wav_bytes
                    .checked_add(wav_data_bytes)
                    .and_then(|bytes| bytes.checked_add(44))
                    .ok_or("Project v2 Stem output byte count overflow")?;
                aggregate_calls = aggregate_calls
                    .checked_add(
                        extent
                            .div_ceil(u64::from(block))
                            .checked_mul(closure.len() as u64)
                            .ok_or("Project v2 Stem Process call count overflow")?,
                    )
                    .ok_or("Project v2 Stem aggregate Process call overflow")?;
            }
            if total_stem_channel_frames > limits.intermediate_channel_frames {
                return Err(
                    "Resource limit: Project v2 Stem channel frames exceed the selected profile"
                        .into(),
                );
            }
            if total_stem_wav_bytes > 256 * 1024 * 1024 {
                return Err("Resource limit: Project v2 Stem WAV data exceeds 256 MiB".into());
            }
            if aggregate_calls > 1_000_000 {
                return Err(format!(
                    "Resource limit: Project v2 Stem render requires {aggregate_calls} Process calls; limit is 1000000"
                ));
            }
            let mut records = Vec::new();
            let mut instrument_fuel_records = Vec::new();
            let mut total_events = 0u64;
            let mut total_instances = 0u64;
            let mut memory_reservation = 0u64;
            let mut minimum_block = requested_ceiling;
            let mut manifest_limited = false;
            for node_id in &project.audio_order {
                let rendered = render_graph_target(
                    &project,
                    std::slice::from_ref(node_id),
                    RenderGraphContext {
                        rate,
                        extent,
                        range,
                        output_format: format,
                        explicit: &bundles,
                        fuel,
                        intermediate_channel_frame_limit: limits.intermediate_channel_frames,
                        requested_block_frames: Some(requested_ceiling),
                        resolved_assets: Some(&resolved_assets),
                        runtime: &runtime,
                        ledger: &ledger,
                    },
                )
                .map_err(|error| {
                    if plugin_diagnostics {
                        let usage = ledger.snapshot();
                        format!(
                            "{error};PLUGIN_EXECUTION_DIAGNOSTICS={}",
                            execution_diagnostics_json(
                                usage.diagnostics.as_ref(),
                                usage.total_consumed
                            )
                        )
                    } else {
                        error
                    }
                })?;
                let wav = encode_wav(&rendered.audio, rate, format)
                    .map_err(|error| format!("WAV encode: {error:?}"))?;
                minimum_block = minimum_block.min(rendered.stats.effective_block_frames);
                manifest_limited |= rendered.stats.manifest_limited_block_frames;
                let file = format!("{node_id}.wav");
                fs::write(stage.join(&file), &wav)
                    .map_err(|error| format!("cannot write staged Stem: {error}"))?;
                total_events = total_events
                    .checked_add(rendered.stats.events_processed)
                    .ok_or("Project Event count overflow")?;
                memory_reservation = memory_reservation
                    .checked_add(rendered.stats.memory_reservation)
                    .ok_or("Guest Memory reservation overflow")?;
                total_instances = total_instances
                    .checked_add(rendered.stats.instance_count)
                    .ok_or("Project Instance count overflow")?;
                for (fuel_node_id, usage) in &rendered.stats.instrument_fuel {
                    instrument_fuel_records.push(format!(
                        "{{\"stem_node_id\":{},\"node_id\":{},\"total_consumed\":{},\"create_fuel\":{},\"process_fuel\":{},\"reset_fuel\":{},\"destroy_fuel\":{},\"allocation_fuel\":{},\"other_fuel\":{},\"diagnostics\":{}}}",
                        q(node_id),
                        q(fuel_node_id),
                        usage.total_consumed,
                        usage.create_fuel,
                        usage.process_fuel,
                        usage.reset_fuel,
                        usage.destroy_fuel,
                        usage.allocation_fuel,
                        usage.other_fuel,
                        execution_diagnostics_json(usage.diagnostics.as_ref(), usage.total_consumed)
                    ));
                }
                let channels = rendered.audio.channel_count();
                let pcm_format = match format {
                    PcmFormat::Pcm16 => "pcm16",
                    PcmFormat::Pcm24 => "pcm24",
                };
                records.push(format!("{{\"id\":{},\"node_id\":{},\"file\":{},\"sha256\":{},\"frames\":{},\"channels\":{channels},\"pcm_format\":{},\"bytes\":{}}}",q(node_id),q(node_id),q(&file),q(&hex_sha256(&wav)),rendered.audio.frame_count(),q(pcm_format),wav.len()));
            }
            let manifest = format!(
                "{{\"stem_manifest_version\":2,\"project_format_version\":{},\"sample_rate\":{},\"stems\":[{}]}}",
                project.format_version,
                rate.get(),
                records.join(",")
            );
            fs::write(stage.join("manifest.json"), manifest)
                .map_err(|error| format!("cannot write Stem Manifest: {error}"))?;
            let fuel_usage = ledger.snapshot();
            fs::rename(&stage, &output_dir)
                .map_err(|error| format!("cannot publish Stem directory: {error}"))?;
            report = Some(format!(
                "{{\"project_format_version\":{},\"status\":\"success\",\"plugin_diagnostics_enabled\":{},\"events_processed\":{total_events},\"process_calls\":{},\"instance_count\":{},\"guest_memory_reservation_bytes\":{memory_reservation},\"requested_plugin_block_frames\":{},\"effective_plugin_block_frames\":{},\"manifest_limited_plugin_block_frames\":{manifest_limited},\"fuel_policy\":{{\"per_call\":{},\"per_instrument\":{},\"per_project\":{},\"mode\":{},\"explicit_per_call_override\":{},\"base_per_call\":{},\"process_fuel_per_frame\":{},\"effective_max_process_call\":{},\"hard_per_call_ceiling\":{}}},\"fuel_total_consumed\":{},\"fuel\":{},\"instrument_fuel\":[{}],\"module_cache_hits\":{},\"module_cache_misses\":{},\"render_frames_per_stem\":{},\"sample_rate\":{},\"elapsed_ms\":{:.3},\"stems\":[{}]}}",
                project.format_version,
                plugin_diagnostics,
                fuel_usage.process_call_count,
                total_instances,
                plugin_block_frames.map_or_else(|| "null".to_owned(), |value| value.to_string()),
                minimum_block,
                fuel.per_call,
                fuel.per_instrument,
                fuel.per_project,
                q(fuel.policy_mode()),
                fuel.process_fuel_per_frame.is_none(),
                fuel.per_call,
                fuel.process_fuel_per_frame
                    .map_or_else(|| "null".to_owned(), |value| value.to_string()),
                fuel.effective_process_call_ceiling(minimum_block)
                    .unwrap_or(0),
                functone_plugin_host::MAX_FUEL_PER_CALL,
                fuel_usage.total_consumed,
                fuel_json(Some(&fuel_usage)),
                instrument_fuel_records.join(","),
                fuel_usage.module_cache_hits,
                fuel_usage.module_cache_misses,
                extent.saturating_sub(range.map_or(0, |value| value.0)),
                rate.get(),
                started.elapsed().as_secs_f64() * 1000.0,
                records.join(",")
            ));
            Ok(())
        })();
        if result.is_err() {
            let _ = fs::remove_dir_all(&stage);
        }
        result?;
        if json || plugin_diagnostics {
            println!("{}", report.unwrap_or_else(|| "{}".into()));
        } else {
            println!("Rendered Project v2 Stems to {}", output_dir.display());
        }
        Ok(())
    }
}

fn started_id() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
    use super::*;
    const PROJECT: &str = r#"{"format_version":2,"settings":{"sample_rate":48000,"output_frames":10000},"nodes":[{"type":"event_producer","id":"events","events":[{"absolute_frame":5,"sequence":1,"event_type":"strike","intensity":0.7},{"absolute_frame":0,"sequence":0,"event_type":"note_on","note_id":1,"frequency_hz":440,"velocity":0.8},{"absolute_frame":100,"sequence":2,"event_type":"note_off","note_id":1}]},{"type":"plugin_instrument","id":"ride","plugin_id":"org.example.ride","plugin_version":"1.0.0","module_sha256":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","seed":5}],"connections":[{"event_node":"events","event_port":"events","instrument_node":"ride","instrument_port":"events"}],"outputs":[{"id":"audio","nodes":["ride"]}]}"#;

    fn audio_graph_project() -> serde_json::Value {
        let mut project: serde_json::Value = serde_json::from_str(PROJECT).unwrap();
        project["nodes"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::json!({
                "type": "plugin_audio",
                "id": "feedback",
                "plugin_id": "org.example.feedback",
                "plugin_version": "1.0.0",
                "module_sha256": "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
                "seed": 6,
                "parameters": []
            }));
        project["audio_connections"] = serde_json::json!([{
            "source_node": "ride",
            "source_port": "audio",
            "target_node": "feedback",
            "target_port": "input"
        }]);
        project["outputs"][0]["nodes"] = serde_json::json!(["feedback"]);
        project
    }
    #[test]
    fn strict_v2_reader_orders_events_and_rejects_bad_graph_and_duplicates() {
        let project = parse_project(PROJECT.as_bytes()).unwrap();
        assert_eq!(project.producers["events"].events[0].absolute_frame, 0);
        assert!(
            parse_project(
                PROJECT
                    .replace(
                        "\"instrument_port\":\"events\"",
                        "\"instrument_port\":\"audio\""
                    )
                    .as_bytes()
            )
            .is_err()
        );
        assert!(
            parse_project(
                PROJECT
                    .replace(
                        "\"format_version\":2",
                        "\"format_version\":2,\"format_version\":2"
                    )
                    .as_bytes()
            )
            .is_err()
        );
    }

    #[test]
    fn project_v3_inline_data_is_strict_bounded_and_hash_checked() {
        let mut value: serde_json::Value = serde_json::from_str(PROJECT).unwrap();
        value["format_version"] = serde_json::json!(3);
        value["data_bindings"] = serde_json::json!([{
            "node_id":"ride", "asset_id":"patch", "encoding":"utf8",
            "payload":"operators=4;ratio=2.0"
        }]);
        value["data_bindings"][0]["sha256"] = serde_json::Value::Null;
        assert!(parse_project(&serde_json::to_vec(&value).unwrap()).is_err());
        value["data_bindings"][0]
            .as_object_mut()
            .unwrap()
            .remove("sha256");
        value["data_bindings"][0]["payload"] = serde_json::json!("");
        let empty = parse_project(&serde_json::to_vec(&value).unwrap()).unwrap();
        let empty_bytes = decode_inline_payload(&empty.data_bindings["ride"][0]).unwrap();
        assert!(empty_bytes.is_empty());
        assert_eq!(
            hex_sha256(&empty_bytes),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        value["data_bindings"][0]["sha256"] =
            serde_json::json!("e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        let empty_with_hash = parse_project(&serde_json::to_vec(&value).unwrap()).unwrap();
        assert!(
            decode_inline_payload(&empty_with_hash.data_bindings["ride"][0])
                .unwrap()
                .is_empty()
        );
        value["data_bindings"][0]
            .as_object_mut()
            .unwrap()
            .remove("sha256");
        value["data_bindings"][0]["payload"] = serde_json::json!("operators=4;ratio=2.0");
        let project = parse_project(&serde_json::to_vec(&value).unwrap()).unwrap();
        assert_eq!(project.format_version, 3);
        let binding = &project.data_bindings["ride"][0];
        assert_eq!(binding.payload.as_deref(), Some("operators=4;ratio=2.0"));
        assert_eq!(
            hex_sha256(&decode_inline_payload(binding).unwrap()),
            hex_sha256(b"operators=4;ratio=2.0")
        );

        value["data_bindings"][0]["sha256"] = serde_json::json!("00".repeat(32));
        let wrong_hash = parse_project(&serde_json::to_vec(&value).unwrap()).unwrap();
        assert!(
            decode_inline_payload(&wrong_hash.data_bindings["ride"][0])
                .unwrap_err()
                .contains("SHA-256 mismatch")
        );

        value["data_bindings"][0]
            .as_object_mut()
            .unwrap()
            .remove("sha256");
        value["data_bindings"][0]["encoding"] = serde_json::json!("base64");
        value["data_bindings"][0]["payload"] = serde_json::json!("AQID");
        let binary = parse_project(&serde_json::to_vec(&value).unwrap()).unwrap();
        assert_eq!(
            decode_inline_payload(&binary.data_bindings["ride"][0]).unwrap(),
            [1, 2, 3]
        );
        for invalid in ["A===", "AQ=Z", "AQID!", "AB=="] {
            value["data_bindings"][0]["payload"] = serde_json::json!(invalid);
            let rejected = parse_project(&serde_json::to_vec(&value).unwrap())
                .map(|project| decode_inline_payload(&project.data_bindings["ride"][0]).is_err())
                .unwrap_or(true);
            assert!(rejected, "accepted {invalid}");
        }
        value["data_bindings"][0] = serde_json::json!({
            "node_id":"ride", "asset_id":"patch",
            "source":{"type":"local_file","path":"../outside.bin"}
        });
        assert!(parse_project(&serde_json::to_vec(&value).unwrap()).is_err());
        value["data_bindings"][0] = serde_json::json!({
            "node_id":"ride", "asset_id":"patch",
            "source":{"type":"local_file","path":"patch.bin"},
            "encoding":"utf8", "payload":"ambiguous"
        });
        assert!(parse_project(&serde_json::to_vec(&value).unwrap()).is_err());
        value["data_bindings"][0] = serde_json::json!({
            "node_id":"ride", "asset_id":"patch", "source":null,
            "encoding":"utf8", "payload":"A"
        });
        assert!(parse_project(&serde_json::to_vec(&value).unwrap()).is_err());
        value["data_bindings"][0] = serde_json::json!({
            "node_id":"ride", "asset_id":"patch",
            "source":{"type":"local_file","path":"patch.bin"}, "extra":true
        });
        assert!(parse_project(&serde_json::to_vec(&value).unwrap()).is_err());
        value["data_bindings"][0] = serde_json::json!({
            "node_id":"ride", "asset_id":"patch", "encoding":"utf8", "payload":"AQID"
        });
        value["data_bindings"][0]["payload"] = serde_json::json!("AQID");
        let duplicate_binding = value["data_bindings"][0].clone();
        value["data_bindings"]
            .as_array_mut()
            .unwrap()
            .push(duplicate_binding);
        assert!(
            parse_project(&serde_json::to_vec(&value).unwrap())
                .unwrap_err()
                .contains("duplicate Data binding")
        );
        let mut dangling = serde_json::from_str::<serde_json::Value>(PROJECT).unwrap();
        dangling["format_version"] = serde_json::json!(3);
        dangling["data_bindings"] = serde_json::json!([{
            "node_id":"missing", "asset_id":"patch", "source":{"type":"local_file","path":"patch.bin"}
        }]);
        assert!(
            parse_project(&serde_json::to_vec(&dangling).unwrap())
                .unwrap_err()
                .contains("missing or non-Plugin Node")
        );
    }

    #[test]
    fn project_versions_and_duplicate_keys_are_rejected_without_changing_v2() {
        let mut value: serde_json::Value = serde_json::from_str(PROJECT).unwrap();
        value["format_version"] = serde_json::json!(3);
        value["data_bindings"] = serde_json::json!([]);
        value["unexpected"] = serde_json::json!(true);
        assert!(
            parse_project(&serde_json::to_vec(&value).unwrap())
                .unwrap_err()
                .contains("unknown field")
        );
        let mut v2_with_binding: serde_json::Value = serde_json::from_str(PROJECT).unwrap();
        v2_with_binding["data_bindings"] = serde_json::json!([]);
        assert!(parse_project(&serde_json::to_vec(&v2_with_binding).unwrap()).is_err());
        let duplicate = PROJECT.replace(
            "\"format_version\":2",
            "\"format_version\":3,\"format_version\":3",
        );
        assert!(parse_project(duplicate.as_bytes()).is_err());
        let mut unsupported: serde_json::Value = serde_json::from_str(PROJECT).unwrap();
        unsupported["format_version"] = serde_json::json!(4);
        assert!(
            parse_project(&serde_json::to_vec(&unsupported).unwrap())
                .unwrap_err()
                .contains("expected 2 or 3")
        );
    }

    #[test]
    fn strict_base64_decoder_enforces_canonical_padding_and_bounds() {
        assert_eq!(decode_base64_bounded("YQ==", 4).unwrap(), b"a");
        assert_eq!(decode_base64_bounded("YWI=", 4).unwrap(), b"ab");
        assert!(decode_base64_bounded("YQ==", 0).is_err());
        assert!(decode_base64_bounded("YQ", 4).is_err());
        assert!(decode_base64_bounded("YR==", 4).is_err());
    }

    #[cfg(feature = "plugin-wasmtime")]
    fn static_data_guest() -> Vec<u8> {
        wat::parse_str(r#"(module
          (memory (export "memory") 8)
          (global $heap (mut i32) (i32.const 1024))
          (global $level (mut i32) (i32.const 0))
          (func (export "functone_abi_version") (result i32) i32.const 2)
          (func (export "functone_alloc") (param $size i32) (param $align i32) (result i32) (local $ptr i32)
            global.get $heap local.get $align i32.const 1 i32.sub i32.add
            local.get $align i32.const 1 i32.sub i32.const -1 i32.xor i32.and
            local.tee $ptr local.get $size i32.add global.set $heap local.get $ptr)
          (func (export "functone_dealloc") (param i32 i32 i32) (result i32) i32.const 0)
          (func (export "functone_v2_instrument_create") (param $req i32) (param i32) (result i32)
            local.get $req i32.load offset=48 i32.load offset=16 i32.load8_u global.set $level i32.const 77)
          (func (export "functone_v2_process") (param $req i32) (param i32) (result i32)
            (local $index i32) (local $frames i32) (local $output i32)
            local.get $req i32.load offset=28 local.set $frames
            local.get $req i32.load offset=48 i32.load offset=16 local.set $output
            i32.const 0 local.set $index
            block $done loop $samples
              local.get $index local.get $frames i32.ge_u br_if $done
              local.get $output local.get $index i32.const 4 i32.mul i32.add global.get $level i32.store
              local.get $index i32.const 1 i32.add local.set $index br $samples
            end end i32.const 0)
          (func (export "functone_v2_reset") (param i32 i32) (result i32) i32.const 0)
          (func (export "functone_v2_instrument_destroy") (param i32 i32) (result i32) i32.const 0))"#).unwrap()
    }

    #[cfg(feature = "plugin-wasmtime")]
    fn static_data_bundle() -> (PathBuf, String) {
        use sha2::{Digest, Sha256};
        let root = std::env::temp_dir().join(format!(
            "functone-pd2a-{}-{}",
            std::process::id(),
            started_id()
        ));
        fs::create_dir(&root).unwrap();
        let wasm = static_data_guest();
        fs::write(root.join("plugin.wasm"), &wasm).unwrap();
        let module_hash = format!("{:x}", Sha256::digest(&wasm));
        let manifest = format!(
            r#"{{"manifest_version":3,"plugin_id":"org.functone.test.static-data","plugin_version":"1.0.0","abi_version":2,"module":"plugin.wasm","sha256":"{module_hash}","kind":"instrument","events":["strike"],"audio":{{"inputs":[],"outputs":[{{"id":"audio","channel_count":1,"channel_layout":"mono","sample_format":"q4_28_planar_i32_le"}}]}},"parameters":[],"queries":[],"resources":{{"guest_memory_bytes":4194304,"max_block_frames":4096,"max_events_per_block":16,"max_assets_bytes":1024}},"data_assets":[{{"id":"patch","name":"Patch","kind":17,"media_type":"text/plain","format":"fm_patch","format_version":1,"required":true,"max_bytes":64}}]}}"#
        );
        fs::write(root.join("plugin.json"), manifest).unwrap();
        (root, module_hash)
    }

    #[cfg(feature = "plugin-wasmtime")]
    fn static_data_bundle_with_file(bytes: &[u8]) -> (PathBuf, String) {
        use sha2::{Digest, Sha256};
        let (root, module_hash) = static_data_bundle();
        fs::create_dir(root.join("data")).unwrap();
        fs::write(root.join("data/patch.bin"), bytes).unwrap();
        let manifest_path = root.join("plugin.json");
        let mut manifest: serde_json::Value =
            serde_json::from_slice(&fs::read(&manifest_path).unwrap()).unwrap();
        manifest["resources"]["max_assets_bytes"] = serde_json::json!(64);
        manifest["data_assets"][0]["max_bytes"] = serde_json::json!(64);
        manifest["data_assets"][0]["bundle_file"] = serde_json::json!("data/patch.bin");
        manifest["data_assets"][0]["sha256"] =
            serde_json::json!(format!("{:x}", Sha256::digest(bytes)));
        fs::write(&manifest_path, serde_json::to_vec(&manifest).unwrap()).unwrap();
        (root, module_hash)
    }

    #[cfg(feature = "plugin-wasmtime")]
    fn static_data_project(module_hash: &str, payload: &str) -> ValidatedProjectV2 {
        let value = serde_json::json!({
            "format_version": 3,
            "settings": {"sample_rate": 48000, "output_frames": 96},
            "nodes": [
                {"type":"event_producer","id":"events","events":[]},
                {"type":"plugin_instrument","id":"fm","plugin_id":"org.functone.test.static-data","plugin_version":"1.0.0","module_sha256":module_hash,"seed":9}
            ],
            "connections":[{"event_node":"events","event_port":"events","instrument_node":"fm","instrument_port":"events"}],
            "outputs":[{"id":"audio","nodes":["fm"]}],
            "data_bindings":[{"node_id":"fm","asset_id":"patch","encoding":"utf8","payload":payload}]
        });
        parse_project(&serde_json::to_vec(&value).unwrap()).unwrap()
    }

    #[cfg(feature = "plugin-wasmtime")]
    #[test]
    fn project_v3_static_data_reaches_guest_and_all_scheduler_ranges_reuse_identity() {
        use functone_core::SampleRate;
        let (bundle_path, module_hash) = static_data_bundle();
        let explicit = BTreeMap::from([(
            "org.functone.test.static-data".to_owned(),
            bundle_path.clone(),
        )]);
        let project_a = static_data_project(&module_hash, "A");
        let project_a_repeat = static_data_project(&module_hash, "A");
        let project_b = static_data_project(&module_hash, "B");
        let render =
            |project: &ValidatedProjectV2, range: Option<(u64, u64)>, diagnostics: bool| {
                render_target(
                    project,
                    &["fm".to_owned()],
                    RenderTargetConfigV2 {
                        rate: SampleRate::new(48000).unwrap(),
                        extent: range.map_or(96, |(_, end)| end),
                        range,
                        output_format: PcmFormat::Pcm24,
                        explicit: &explicit,
                        fuel: functone_plugin_host::InstrumentFuelPolicyV2::default(),
                        intermediate_channel_frame_limit: 1_000_000,
                        requested_block_frames: Some(256),
                        plugin_diagnostics: diagnostics,
                    },
                )
                .unwrap()
            };
        let a_render = render(&project_a, None, false);
        let a = &a_render.audio;
        let repeat = render(&project_a_repeat, None, false);
        let b_render = render(&project_b, None, false);
        assert_eq!(a.channel(0), repeat.audio.channel(0));
        assert_ne!(a.channel(0), b_render.audio.channel(0));
        let range = render(&project_a, Some((16, 48)), false);
        assert_eq!(
            range.audio.channel(0).unwrap(),
            &a.channel(0).unwrap()[16..48]
        );
        let with_diagnostics = render(&project_a, None, true);
        assert_eq!(a.channel(0), with_diagnostics.audio.channel(0));
        assert_eq!(
            a_render.stats.fuel.as_ref().unwrap().total_consumed,
            with_diagnostics.stats.fuel.as_ref().unwrap().total_consumed
        );
        assert!(data_identity_field(&a_render.stats, "fm").contains("create_identity_sha256"));
        assert_ne!(
            a_render.stats.create_identity["fm"],
            b_render.stats.create_identity["fm"]
        );

        let expected_pcm24 =
            encode_wav(a, SampleRate::new(48000).unwrap(), PcmFormat::Pcm24).unwrap();
        let expected_pcm16 =
            encode_wav(a, SampleRate::new(48000).unwrap(), PcmFormat::Pcm16).unwrap();
        assert_ne!(expected_pcm24.len(), expected_pcm16.len());
        let project_file =
            std::env::temp_dir().join(format!("functone-pd2a-{}-project.json", started_id()));
        let stems_dir = std::env::temp_dir().join(format!("functone-pd2a-{}-stems", started_id()));
        let source = serde_json::json!({
            "format_version": 3, "settings":{"sample_rate":48000,"output_frames":96},
            "nodes":[{"type":"event_producer","id":"events","events":[]},{"type":"plugin_instrument","id":"fm","plugin_id":"org.functone.test.static-data","plugin_version":"1.0.0","module_sha256":module_hash,"seed":9}],
            "connections":[{"event_node":"events","event_port":"events","instrument_node":"fm","instrument_port":"events"}],
            "outputs":[{"id":"audio","nodes":["fm"]}],
            "data_bindings":[{"node_id":"fm","asset_id":"patch","encoding":"utf8","payload":"A"}]
        });
        fs::write(&project_file, serde_json::to_vec(&source).unwrap()).unwrap();
        let full_path =
            std::env::temp_dir().join(format!("functone-pd2a-{}-full.wav", started_id()));
        let repeat_path =
            std::env::temp_dir().join(format!("functone-pd2a-{}-repeat.wav", started_id()));
        let node_path =
            std::env::temp_dir().join(format!("functone-pd2a-{}-node.wav", started_id()));
        let range_path =
            std::env::temp_dir().join(format!("functone-pd2a-{}-range.wav", started_id()));
        let bundle_arg = format!("org.functone.test.static-data={}", bundle_path.display());
        let render_args = |output: &Path, extra: &[&str]| {
            let mut args = vec![project_file.display().to_string()];
            args.extend(extra.iter().map(|value| (*value).to_owned()));
            args.extend([
                "--plugin-bundle".into(),
                bundle_arg.clone(),
                "-o".into(),
                output.display().to_string(),
            ]);
            args
        };
        render_command(&render_args(&full_path, &[])).unwrap();
        render_command(&render_args(&repeat_path, &[])).unwrap();
        render_command(&render_args(
            &node_path,
            &["--node", "fm", "--port", "audio"],
        ))
        .unwrap();
        render_command(&render_args(&range_path, &["--range", "16f:48f"])).unwrap();
        let full_bytes = fs::read(&full_path).unwrap();
        assert_eq!(fs::read(&repeat_path).unwrap(), full_bytes);
        assert_eq!(fs::read(&node_path).unwrap(), full_bytes);
        let ranged_audio = render(&project_a, Some((16, 48)), false).audio;
        assert_eq!(
            fs::read(&range_path).unwrap(),
            encode_wav(
                &ranged_audio,
                SampleRate::new(48000).unwrap(),
                PcmFormat::Pcm24
            )
            .unwrap()
        );
        validate_command(&[
            project_file.display().to_string(),
            "--plugin-bundle".into(),
            format!("org.functone.test.static-data={}", bundle_path.display()),
            "--json".into(),
        ])
        .unwrap();
        render_stems_v2(&[
            "stems".into(),
            "render".into(),
            project_file.display().to_string(),
            "--output-dir".into(),
            stems_dir.display().to_string(),
            "--plugin-bundle".into(),
            format!("org.functone.test.static-data={}", bundle_path.display()),
            "--json".into(),
        ])
        .unwrap();
        assert_eq!(fs::read(stems_dir.join("fm.wav")).unwrap(), expected_pcm24);
        let stem_manifest: serde_json::Value =
            serde_json::from_slice(&fs::read(stems_dir.join("manifest.json")).unwrap()).unwrap();
        assert_eq!(stem_manifest["project_format_version"], 3);
        let _ = fs::remove_dir_all(stems_dir);

        let missing_path =
            std::env::temp_dir().join(format!("functone-pd2a-{}-missing.json", started_id()));
        let missing_project = serde_json::json!({
            "format_version": 3, "settings":{"sample_rate":48000,"output_frames":96},
            "nodes":[{"type":"event_producer","id":"events","events":[]},{"type":"plugin_instrument","id":"fm","plugin_id":"org.functone.test.static-data","plugin_version":"1.0.0","module_sha256":module_hash,"seed":9}],
            "connections":[{"event_node":"events","event_port":"events","instrument_node":"fm","instrument_port":"events"}],
            "outputs":[{"id":"audio","nodes":["fm"]}], "data_bindings":[]
        });
        fs::write(&missing_path, serde_json::to_vec(&missing_project).unwrap()).unwrap();
        let error = validate_command(&[
            missing_path.display().to_string(),
            "--plugin-bundle".into(),
            format!("org.functone.test.static-data={}", bundle_path.display()),
        ])
        .unwrap_err();
        assert!(error.contains("missing required data asset `patch`"));
        let protected_output =
            std::env::temp_dir().join(format!("functone-pd2a-{}-protected.wav", started_id()));
        fs::write(&protected_output, b"existing output").unwrap();
        assert!(
            render_command(&[
                missing_path.display().to_string(),
                "--plugin-bundle".into(),
                bundle_arg,
                "-o".into(),
                protected_output.display().to_string(),
            ])
            .is_err()
        );
        assert_eq!(fs::read(&protected_output).unwrap(), b"existing output");
        let _ = fs::remove_file(missing_path);
        for path in [
            full_path,
            repeat_path,
            node_path,
            range_path,
            protected_output,
        ] {
            let _ = fs::remove_file(path);
        }
        let _ = fs::remove_file(project_file);

        let local_root = std::env::temp_dir().join(format!(
            "functone-pd2b-cli-data-{}-{}",
            std::process::id(),
            started_id()
        ));
        fs::create_dir(&local_root).unwrap();
        fs::write(local_root.join("patch.txt"), b"A").unwrap();
        let local_project_path =
            std::env::temp_dir().join(format!("functone-pd2b-cli-project-{}.json", started_id()));
        let local_project_json = serde_json::json!({
            "format_version": 3,
            "settings": {"sample_rate": 48000, "output_frames": 96},
            "nodes": [
                {"type":"event_producer","id":"events","events":[]},
                {"type":"plugin_instrument","id":"fm","plugin_id":"org.functone.test.static-data","plugin_version":"1.0.0","module_sha256":module_hash,"seed":9}
            ],
            "connections":[{"event_node":"events","event_port":"events","instrument_node":"fm","instrument_port":"events"}],
            "outputs":[{"id":"audio","nodes":["fm"]}],
            "data_bindings":[{"node_id":"fm","asset_id":"patch","source":{"type":"local_file","path":"patch.txt"}}]
        });
        fs::write(
            &local_project_path,
            serde_json::to_vec(&local_project_json).unwrap(),
        )
        .unwrap();
        let local_bundle_arg = format!("org.functone.test.static-data={}", bundle_path.display());
        let local_root_arg = local_root.display().to_string();
        validate_command(&[
            local_project_path.display().to_string(),
            "--plugin-data-root".into(),
            local_root_arg.clone(),
            "--plugin-bundle".into(),
            local_bundle_arg.clone(),
            "--json".into(),
        ])
        .unwrap();
        let local_full =
            std::env::temp_dir().join(format!("functone-pd2b-full-{}.wav", started_id()));
        let local_repeat =
            std::env::temp_dir().join(format!("functone-pd2b-repeat-{}.wav", started_id()));
        let local_node =
            std::env::temp_dir().join(format!("functone-pd2b-node-{}.wav", started_id()));
        let local_range =
            std::env::temp_dir().join(format!("functone-pd2b-range-{}.wav", started_id()));
        let local_pcm16 =
            std::env::temp_dir().join(format!("functone-pd2b-pcm16-{}.wav", started_id()));
        let local_render = |output: &Path, extra: &[&str]| {
            let mut args = vec![local_project_path.display().to_string()];
            args.extend(extra.iter().map(|value| (*value).to_owned()));
            args.extend([
                "--plugin-data-root".into(),
                local_root_arg.clone(),
                "--plugin-bundle".into(),
                local_bundle_arg.clone(),
                "-o".into(),
                output.display().to_string(),
            ]);
            render_command(&args)
        };
        local_render(&local_full, &[]).unwrap();
        local_render(&local_repeat, &[]).unwrap();
        local_render(&local_node, &["--node", "fm", "--port", "audio"]).unwrap();
        local_render(&local_range, &["--range", "16f:48f"]).unwrap();
        local_render(&local_pcm16, &["--format", "pcm16"]).unwrap();
        let local_full_bytes = fs::read(&local_full).unwrap();
        assert_eq!(local_full_bytes, full_bytes);
        assert_eq!(fs::read(&local_repeat).unwrap(), local_full_bytes);
        assert_eq!(fs::read(&local_node).unwrap(), local_full_bytes);
        assert_eq!(
            fs::read(&local_range).unwrap(),
            encode_wav(
                &render(&project_a, Some((16, 48)), false).audio,
                SampleRate::new(48000).unwrap(),
                PcmFormat::Pcm24,
            )
            .unwrap()
        );
        assert_eq!(fs::read(&local_pcm16).unwrap(), expected_pcm16);

        let (shipped_bundle_path, shipped_module_hash) = static_data_bundle_with_file(b"A");
        assert_eq!(shipped_module_hash, module_hash);
        let shipped_bundle_arg = format!(
            "org.functone.test.static-data={}",
            shipped_bundle_path.display()
        );
        let bundle_project_path = std::env::temp_dir().join(format!(
            "functone-pd2b-bundle-project-{}.json",
            started_id()
        ));
        let bundle_project_json = serde_json::json!({
            "format_version": 3,
            "settings": {"sample_rate": 48000, "output_frames": 96},
            "nodes": [
                {"type":"event_producer","id":"events","events":[]},
                {"type":"plugin_instrument","id":"fm","plugin_id":"org.functone.test.static-data","plugin_version":"1.0.0","module_sha256":module_hash,"seed":9}
            ],
            "connections":[{"event_node":"events","event_port":"events","instrument_node":"fm","instrument_port":"events"}],
            "outputs":[{"id":"audio","nodes":["fm"]}],
            "data_bindings":[{"node_id":"fm","asset_id":"patch","source":{"type":"bundle_file","path":"data/patch.bin"}}]
        });
        fs::write(
            &bundle_project_path,
            serde_json::to_vec(&bundle_project_json).unwrap(),
        )
        .unwrap();
        let bundle_file_output =
            std::env::temp_dir().join(format!("functone-pd2b-bundle-{}.wav", started_id()));
        render_command(&[
            bundle_project_path.display().to_string(),
            "--plugin-bundle".into(),
            shipped_bundle_arg,
            "-o".into(),
            bundle_file_output.display().to_string(),
        ])
        .unwrap();
        assert_eq!(fs::read(&bundle_file_output).unwrap(), full_bytes);
        let local_stems =
            std::env::temp_dir().join(format!("functone-pd2b-stems-{}", started_id()));
        render_stems_v2(&[
            "stems".into(),
            "render".into(),
            local_project_path.display().to_string(),
            "--output-dir".into(),
            local_stems.display().to_string(),
            "--plugin-data-root".into(),
            local_root_arg,
            "--plugin-bundle".into(),
            local_bundle_arg,
            "--json".into(),
        ])
        .unwrap();
        assert_eq!(
            fs::read(local_stems.join("fm.wav")).unwrap(),
            local_full_bytes
        );
        let _ = fs::remove_dir_all(local_root);
        let _ = fs::remove_dir_all(local_stems);
        for path in [
            local_project_path,
            local_full,
            local_repeat,
            local_node,
            local_range,
            local_pcm16,
            bundle_project_path,
            bundle_file_output,
        ] {
            let _ = fs::remove_file(path);
        }
        let _ = fs::remove_dir_all(shipped_bundle_path);

        let stereo_path =
            std::env::temp_dir().join(format!("functone-pd2a-{}-stereo", started_id()));
        fs::create_dir(&stereo_path).unwrap();
        fs::copy(
            bundle_path.join("plugin.wasm"),
            stereo_path.join("plugin.wasm"),
        )
        .unwrap();
        let stereo_manifest = fs::read_to_string(bundle_path.join("plugin.json"))
            .unwrap()
            .replace("\"channel_count\":1", "\"channel_count\":2")
            .replace(
                "\"channel_layout\":\"mono\"",
                "\"channel_layout\":\"stereo_lr\"",
            );
        fs::write(stereo_path.join("plugin.json"), stereo_manifest).unwrap();
        let stereo_explicit = BTreeMap::from([(
            "org.functone.test.static-data".to_owned(),
            stereo_path.clone(),
        )]);
        let stereo = render_target(
            &project_a,
            &["fm".to_owned()],
            RenderTargetConfigV2 {
                rate: SampleRate::new(48000).unwrap(),
                extent: 96,
                range: None,
                output_format: PcmFormat::Pcm24,
                explicit: &stereo_explicit,
                fuel: functone_plugin_host::InstrumentFuelPolicyV2::default(),
                intermediate_channel_frame_limit: 1_000_000,
                requested_block_frames: Some(256),
                plugin_diagnostics: false,
            },
        )
        .unwrap();
        assert_eq!(stereo.audio.channel_count(), 2);
        assert_eq!(stereo.audio.channel(0), a.channel(0));
        assert!(
            stereo
                .audio
                .channel(1)
                .unwrap()
                .iter()
                .all(|sample| *sample == functone_core::Sample::SILENCE)
        );
        let _ = fs::remove_dir_all(stereo_path);
        let _ = fs::remove_dir_all(bundle_path);
    }

    #[cfg(feature = "plugin-wasmtime")]
    #[test]
    fn project_v3_file_sources_are_authorized_pinned_and_content_identical() {
        use sha2::{Digest, Sha256};

        let bytes = b"same patch bytes";
        let (bundle_path, module_hash) = static_data_bundle_with_file(bytes);
        let checked = functone_plugin_host::validate_bundle_v3(&bundle_path).unwrap();
        let bundle = ProjectBundle::V3(Box::new(checked));
        let local_root = std::env::temp_dir().join(format!(
            "functone-pd2b-local-{}-{}",
            std::process::id(),
            started_id()
        ));
        fs::create_dir_all(local_root.join("patches")).unwrap();
        fs::write(local_root.join("patches/patch.bin"), bytes).unwrap();
        let mut project_value: serde_json::Value = serde_json::from_str(PROJECT).unwrap();
        project_value["format_version"] = serde_json::json!(3);
        project_value["data_bindings"] = serde_json::json!([
            {"node_id":"ride", "asset_id":"patch", "encoding":"utf8", "payload":"same patch bytes"}
        ]);
        let inline_project = parse_project(&serde_json::to_vec(&project_value).unwrap()).unwrap();
        project_value["data_bindings"] = serde_json::json!([
            {"node_id":"ride", "asset_id":"patch", "source":{"type":"local_file","path":"patches/patch.bin"}}
        ]);
        let local_project = parse_project(&serde_json::to_vec(&project_value).unwrap()).unwrap();
        project_value["data_bindings"] = serde_json::json!([
            {"node_id":"ride", "asset_id":"patch", "source":{"type":"bundle_file","path":"data/patch.bin"}}
        ]);
        let bundle_project = parse_project(&serde_json::to_vec(&project_value).unwrap()).unwrap();

        let inline = bundle
            .assets(&inline_project.data_bindings["ride"], None)
            .unwrap();
        let local = bundle
            .assets(&local_project.data_bindings["ride"], Some(&local_root))
            .unwrap();
        let shipped = bundle
            .assets(&bundle_project.data_bindings["ride"], None)
            .unwrap();
        assert_eq!(inline[0].bytes, bytes);
        assert_eq!(local[0].bytes, bytes);
        assert_eq!(shipped[0].bytes, bytes);
        assert_eq!(
            bundle.create_identity(&inline),
            bundle.create_identity(&local)
        );
        assert_eq!(
            bundle.create_identity(&inline),
            bundle.create_identity(&shipped)
        );
        let different = vec![functone_plugin_host::InstrumentAssetV2 {
            id: "patch".into(),
            kind: 17,
            bytes: b"other bytes".to_vec(),
        }];
        assert_ne!(
            bundle.create_identity(&inline),
            bundle.create_identity(&different)
        );
        let checked_for_manager = functone_plugin_host::validate_bundle_v3(&bundle_path).unwrap();
        assert_eq!(
            crate::plugin_manager::read_v3_bundle_data_files(&checked_for_manager).unwrap()[0].1,
            bytes
        );
        fs::write(
            bundle_path.join("data/patch.bin"),
            b"modified after Manifest validation",
        )
        .unwrap();
        let checked_after_change = functone_plugin_host::validate_bundle_v3(&bundle_path).unwrap();
        assert!(
            crate::plugin_manager::read_v3_bundle_data_files(&checked_after_change)
                .unwrap_err()
                .contains("SHA-256 does not match Manifest")
        );

        let expected = format!("{:x}", Sha256::digest(bytes));
        project_value["data_bindings"][0]["source"] =
            serde_json::json!({"type":"local_file","path":"patches/patch.bin"});
        project_value["data_bindings"][0]["sha256"] = serde_json::json!(expected);
        let expected_project = parse_project(&serde_json::to_vec(&project_value).unwrap()).unwrap();
        assert!(
            bundle
                .assets(&expected_project.data_bindings["ride"], Some(&local_root))
                .is_ok()
        );
        project_value["data_bindings"][0]["sha256"] = serde_json::json!("00".repeat(32));
        let wrong_hash = parse_project(&serde_json::to_vec(&project_value).unwrap()).unwrap();
        assert!(
            bundle
                .assets(&wrong_hash.data_bindings["ride"], Some(&local_root))
                .unwrap_err()
                .contains("SHA-256 mismatch")
        );

        fs::remove_dir_all(local_root).unwrap();
        fs::remove_dir_all(bundle_path).unwrap();
        let _ = module_hash;
    }

    #[cfg(feature = "plugin-wasmtime")]
    #[test]
    fn project_v3_empty_present_asset_is_valid_when_manifest_allows_zero_bytes() {
        let (root, _) = static_data_bundle();
        let manifest_path = root.join("plugin.json");
        let mut manifest: serde_json::Value =
            serde_json::from_slice(&fs::read(&manifest_path).unwrap()).unwrap();
        manifest["resources"]["max_assets_bytes"] = serde_json::json!(0);
        manifest["data_assets"][0]["max_bytes"] = serde_json::json!(0);
        fs::write(&manifest_path, serde_json::to_vec(&manifest).unwrap()).unwrap();
        let bundle = ProjectBundle::V3(Box::new(
            functone_plugin_host::validate_bundle_v3(&root).unwrap(),
        ));
        let mut value: serde_json::Value = serde_json::from_str(PROJECT).unwrap();
        value["format_version"] = serde_json::json!(3);
        value["data_bindings"] = serde_json::json!([
            {"node_id":"ride", "asset_id":"patch", "encoding":"utf8", "payload":""}
        ]);
        let project = parse_project(&serde_json::to_vec(&value).unwrap()).unwrap();
        let assets = bundle.assets(&project.data_bindings["ride"], None).unwrap();
        assert_eq!(assets.len(), 1, "present-empty differs from missing");
        assert!(assets[0].bytes.is_empty());
        bundle.validate_assets(&assets).unwrap();
        assert!(bundle.create_identity(&assets).is_some());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn standalone_event_files_are_strict_sorted_bounded_and_lifecycle_checked() {
        let events = parse_standalone_event_bytes(
            br#"{"events":[{"absolute_frame":20,"sequence":1,"event_type":"note_off","note_id":9},{"absolute_frame":0,"sequence":0,"event_type":"note_on","note_id":9,"frequency_hz":440,"velocity":0.8}]}"#,
            100,
        )
        .unwrap();
        assert_eq!(
            events
                .iter()
                .map(|event| event.absolute_frame)
                .collect::<Vec<_>>(),
            [0, 20]
        );
        assert!(
            parse_standalone_event_bytes(br#"{"events":[],"events":[]}"#, 100)
                .unwrap_err()
                .contains("duplicate JSON object key")
        );
        assert!(parse_standalone_event_bytes(
            br#"{"events":[{"absolute_frame":0,"absolute_frame":1,"sequence":0,"event_type":"strike","intensity":0.5}]}"#,
            100
        )
        .unwrap_err()
        .contains("duplicate JSON object key"));
        assert!(parse_standalone_event_bytes(
            br#"{"events":[{"absolute_frame":0,"sequence":0,"event_type":"strike","intensity":0.5},{"absolute_frame":0,"sequence":0,"event_type":"choke"}]}"#,
            100
        )
        .unwrap_err()
        .contains("duplicate (absolute_frame, sequence)"));
        assert!(parse_standalone_event_bytes(
            br#"{"events":[{"absolute_frame":0,"sequence":0,"event_type":"strike","intensity":0.5,"other":1}]}"#,
            100
        )
        .unwrap_err()
        .contains("unknown field"));
        assert!(parse_standalone_event_bytes(
            br#"{"events":[{"absolute_frame":0,"sequence":0,"event_type":"strike","intensity":null}]}"#,
            100
        )
        .is_err());
        assert!(parse_standalone_event_bytes(
            br#"{"events":[{"absolute_frame":0,"sequence":0,"event_type":"parameter_change"}]}"#,
            100
        )
        .unwrap_err()
        .contains("unsupported Event Type"));
        assert!(
            parse_standalone_event_bytes(
                br#"{"events":[{"absolute_frame":0,"sequence":0,"event_type":"all_notes_off"}]}"#,
                100
            )
            .unwrap_err()
            .contains("does not support `all_notes_off`")
        );
        assert!(parse_standalone_event_bytes(
            br#"{"events":[{"absolute_frame":100,"sequence":0,"event_type":"strike","intensity":0.5}]}"#,
            100
        )
        .unwrap_err()
        .contains("outside render frames"));
        assert!(parse_standalone_event_bytes(
            br#"{"events":[{"absolute_frame":0,"sequence":0,"event_type":"note_off","note_id":9}]}"#,
            100
        )
        .unwrap_err()
        .contains("inactive note_id"));
    }

    #[test]
    fn audio_graph_requires_explicit_mono_input_edges_and_has_deterministic_order() {
        let mut value = audio_graph_project();
        let project = parse_project(&serde_json::to_vec(&value).unwrap()).unwrap();
        assert_eq!(project.audio_order, ["ride", "feedback"]);
        assert_eq!(project.audio_plugins["feedback"].input, "ride");

        value["audio_connections"] = serde_json::json!([]);
        assert!(
            parse_project(&serde_json::to_vec(&value).unwrap())
                .unwrap_err()
                .contains("no explicit Audio input connection")
        );

        let mut value = audio_graph_project();
        value["audio_connections"][0]["source_port"] = serde_json::json!("input");
        assert!(
            parse_project(&serde_json::to_vec(&value).unwrap())
                .unwrap_err()
                .contains("unsupported Audio connection ports")
        );
    }

    #[test]
    fn audio_graph_rejects_multiple_inputs_and_cycles() {
        let mut value = audio_graph_project();
        value["nodes"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::json!({
                "type": "plugin_audio",
                "id": "second",
                "plugin_id": "org.example.feedback",
                "plugin_version": "1.0.0",
                "module_sha256": "cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc",
                "seed": 7,
                "parameters": []
            }));
        value["audio_connections"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::json!({
                "source_node": "ride",
                "source_port": "audio",
                "target_node": "feedback",
                "target_port": "input"
            }));
        assert!(
            parse_project(&serde_json::to_vec(&value).unwrap())
                .unwrap_err()
                .contains("multiple input connections")
        );

        let mut cycle = audio_graph_project();
        cycle["nodes"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::json!({
                "type": "plugin_audio",
                "id": "second",
                "plugin_id": "org.example.feedback",
                "plugin_version": "1.0.0",
                "module_sha256": "cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc",
                "seed": 7,
                "parameters": []
            }));
        cycle["audio_connections"] = serde_json::json!([
            {"source_node":"second","source_port":"output","target_node":"feedback","target_port":"input"},
            {"source_node":"feedback","source_port":"output","target_node":"second","target_port":"input"}
        ]);
        assert!(
            parse_project(&serde_json::to_vec(&cycle).unwrap())
                .unwrap_err()
                .contains("contain a cycle")
        );
    }
    #[test]
    fn preflight_rejects_note_lifecycle_and_event_payload_errors() {
        let text = PROJECT.replace(
            "\"event_type\":\"note_off\",\"note_id\":1",
            "\"event_type\":\"note_off\",\"note_id\":2",
        );
        assert!(
            parse_project(text.as_bytes())
                .unwrap_err()
                .contains("inactive note_id")
        );
    }

    #[test]
    fn unsupported_versions_unknown_fields_and_empty_extents_are_rejected() {
        assert!(
            parse_project(
                PROJECT
                    .replace("\"format_version\":2", "\"format_version\":4")
                    .as_bytes()
            )
            .unwrap_err()
            .contains("expected 2 or 3")
        );
        assert!(
            parse_project(
                PROJECT
                    .replace(
                        "\"sample_rate\":48000",
                        "\"sample_rate\":48000,\"unknown\":true"
                    )
                    .as_bytes()
            )
            .is_err()
        );
        assert!(
            parse_project(
                PROJECT
                    .replace("\"output_frames\":10000", "\"output_frames\":0")
                    .as_bytes()
            )
            .unwrap_err()
            .contains("greater than zero")
        );
    }

    #[test]
    fn plugin_block_frame_option_is_finite_and_unambiguous() {
        for valid in ["256", "512", "1024", "2048", "4096"] {
            assert_eq!(parse_plugin_block_frames(valid).unwrap().to_string(), valid);
        }
        for invalid in [
            "0",
            "1",
            "255",
            "257",
            "8192",
            "-1",
            "+256",
            "256x",
            "4294967296",
        ] {
            assert!(parse_plugin_block_frames(invalid).is_err(), "{invalid}");
        }
        assert!(
            parse_options(&["--plugin-block-frames".into()])
                .err()
                .unwrap()
                .contains("requires a value")
        );
        assert!(
            parse_options(&[
                "--plugin-block-frames".into(),
                "256".into(),
                "--plugin-block-frames".into(),
                "512".into(),
            ])
            .err()
            .unwrap()
            .contains("only be specified once")
        );
    }

    #[test]
    fn v2_default_uses_block_aware_fuel_and_explicit_per_call_is_fixed() {
        let (_, _, _, default) = parse_options(&[]).unwrap();
        assert_eq!(default.policy_mode(), "block_aware_default");
        assert_eq!(default.process_fuel_per_frame, Some(2_500_000));
        let (_, _, _, explicit) =
            parse_options(&["--plugin-fuel-per-call".into(), "100000000".into()]).unwrap();
        assert_eq!(explicit.per_call, 100_000_000);
        assert_eq!(explicit.policy_mode(), "explicit_fixed");
        assert_eq!(explicit.process_fuel_per_frame, None);
        assert_eq!(
            explicit.effective_process_call_ceiling(4096).unwrap(),
            100_000_000
        );
    }

    #[test]
    fn plugin_diagnostics_flag_is_valueless_explicit_and_json_serializable() {
        let (_, options, _, _) = parse_options(&["--plugin-diagnostics".into()]).unwrap();
        assert!(options.plugin_diagnostics);
        assert!(
            parse_options(&["--plugin-diagnostics".into(), "--plugin-diagnostics".into()])
                .err()
                .unwrap()
                .contains("only be specified once")
        );
        let details = functone_plugin_host::PluginExecutionDiagnostics {
            process_fuel_histogram: vec![0; 65],
            ..Default::default()
        };
        let report = execution_diagnostics_json(Some(&details), 0);
        let decoded: serde_json::Value = serde_json::from_str(&report).unwrap();
        assert_eq!(decoded["process_fuel_p95"], serde_json::Value::Null);
        assert_eq!(
            decoded["process_fuel_histogram"].as_array().unwrap().len(),
            65
        );
    }

    #[cfg(feature = "plugin-wasmtime")]
    #[test]
    fn malformed_process_histograms_are_rejected_and_never_merged() {
        let default_diagnostics = functone_plugin_host::PluginExecutionDiagnostics::default();
        assert_eq!(default_diagnostics.process_fuel_histogram.len(), 65);
        let short = format!(
            "{{\"process_fuel_histogram\":{},\"process_attempts\":0}}",
            serde_json::to_string(&vec![0_u64; 64]).unwrap()
        );
        assert!(
            serde_json::from_str::<functone_plugin_host::PluginExecutionDiagnostics>(&short)
                .is_err()
        );
        let long = format!(
            "{{\"process_fuel_histogram\":{},\"process_attempts\":0}}",
            serde_json::to_string(&vec![0_u64; 66]).unwrap()
        );
        assert!(
            serde_json::from_str::<functone_plugin_host::PluginExecutionDiagnostics>(&long)
                .is_err()
        );

        let before = functone_plugin_host::PluginFuelUsage {
            diagnostics: Some(functone_plugin_host::PluginExecutionDiagnostics {
                process_fuel_histogram: vec![0; 64],
                ..Default::default()
            }),
            ..Default::default()
        };
        let mut after = before.clone();
        after.total_consumed = 5;
        let delta = fuel_usage_delta(&before, &after);
        assert_eq!(delta.total_consumed, 5);
        assert!(delta.diagnostics.is_none());
    }

    #[cfg(feature = "plugin-wasmtime")]
    #[test]
    fn process_fuel_extrema_remain_exact_when_available() {
        let before = functone_plugin_host::PluginFuelUsage {
            diagnostics: Some(Default::default()),
            ..Default::default()
        };
        let mut after = before.clone();
        let diagnostics = after.diagnostics.as_mut().unwrap();
        diagnostics.process_attempts = 2;
        diagnostics.successful_process_calls = 2;
        diagnostics.process_fuel_total = 1_290;
        diagnostics.process_fuel_min = Some(513);
        diagnostics.process_fuel_max = Some(777);
        diagnostics.process_fuel_histogram[10] = 2;
        let exact_delta = fuel_usage_delta(&before, &after);
        let exact = exact_delta.diagnostics.unwrap();
        assert_eq!(exact.process_fuel_min, Some(513));
        assert_eq!(exact.process_fuel_max, Some(777));

        let mut later = after.clone();
        let diagnostics = later.diagnostics.as_mut().unwrap();
        diagnostics.process_attempts = 3;
        diagnostics.successful_process_calls = 3;
        diagnostics.process_fuel_total = 1_805;
        diagnostics.process_fuel_min = Some(505);
        diagnostics.process_fuel_max = Some(777);
        diagnostics.process_fuel_histogram[9] += 1;
        let partial_delta = fuel_usage_delta(&after, &later);
        let partial = partial_delta.diagnostics.unwrap();
        assert_eq!(partial.successful_process_calls, 1);
        assert_eq!(partial.process_fuel_min, None);
        assert_eq!(partial.process_fuel_max, None);
    }

    #[test]
    fn fuel_failure_report_keeps_structured_v2_diagnostic() {
        let message = "plugin fuel exhausted during process for org.test.instrument v1.0;PLUGIN_FUEL_DIAGNOSTIC={\"code\":\"plugin_fuel_exhausted\",\"node_id\":\"voice-1\",\"budget_kind\":\"per_call\",\"process_block_start_frame\":512,\"frame_count\":256}";
        let report: serde_json::Value = serde_json::from_str(&failure_report(message)).unwrap();
        assert_eq!(report["code"], "plugin_fuel_exhausted");
        assert_eq!(report["fuel_diagnostic"]["node_id"], "voice-1");
        assert_eq!(report["fuel_diagnostic"]["process_block_start_frame"], 512);
        assert_eq!(report["fuel_diagnostic"]["frame_count"], 256);
        assert!(
            !report["message"]
                .as_str()
                .unwrap()
                .contains("PLUGIN_FUEL_DIAGNOSTIC")
        );
    }

    #[test]
    fn execution_failure_report_keeps_observed_diagnostics() {
        let message = "plugin execution failed;PLUGIN_EXECUTION_DIAGNOSTICS={\"process_attempts\":3,\"failed_process_calls\":1}";
        let report: serde_json::Value = serde_json::from_str(&failure_report(message)).unwrap();
        assert_eq!(report["code"], "project_validation");
        assert_eq!(
            report["plugin_execution_diagnostics"]["process_attempts"],
            3
        );
        assert_eq!(
            report["plugin_execution_diagnostics"]["failed_process_calls"],
            1
        );
    }

    #[cfg(feature = "plugin-wasmtime")]
    #[test]
    fn render_fuel_delta_keeps_engine_module_and_instance_timings() {
        let before = functone_plugin_host::PluginFuelUsage {
            engine_creation_nanoseconds: 5,
            module_compile_nanoseconds: 11,
            instance_initialization_nanoseconds: 17,
            ..Default::default()
        };
        let after = functone_plugin_host::PluginFuelUsage {
            engine_creation_nanoseconds: 23,
            module_compile_nanoseconds: 41,
            instance_initialization_nanoseconds: 59,
            ..Default::default()
        };
        let delta = fuel_usage_delta(&before, &after);
        assert_eq!(delta.engine_creation_nanoseconds, 18);
        assert_eq!(delta.module_compile_nanoseconds, 30);
        assert_eq!(delta.instance_initialization_nanoseconds, 42);
    }

    #[test]
    fn audio_graph_buffer_budget_counts_capture_nodes_and_output_mix() {
        assert_eq!(
            project_v2_audio_buffer_frames(10_000, 512, 3).unwrap(),
            12_048
        );
        assert!(project_v2_audio_buffer_frames(u64::MAX, 1, 1).is_err());
        assert!(project_v2_audio_buffer_frames(0, u32::MAX, usize::MAX).is_err());
    }

    #[test]
    fn output_mix_accumulates_stereo_roots_wide_and_saturates_once_per_channel() {
        let blocks = BTreeMap::from([
            (
                "a".to_owned(),
                NodeAudioBlockV2 {
                    channels: 2,
                    frames: 1,
                    samples: vec![i32::MAX, i32::MIN],
                },
            ),
            (
                "b".to_owned(),
                NodeAudioBlockV2 {
                    channels: 2,
                    frames: 1,
                    samples: vec![i32::MAX, i32::MIN],
                },
            ),
            (
                "c".to_owned(),
                NodeAudioBlockV2 {
                    channels: 2,
                    frames: 1,
                    samples: vec![-i32::MAX, i32::MAX],
                },
            ),
        ]);
        let forward =
            mix_node_audio_blocks(&["a".into(), "b".into(), "c".into()], &blocks, 2, 1).unwrap();
        let reverse =
            mix_node_audio_blocks(&["c".into(), "b".into(), "a".into()], &blocks, 2, 1).unwrap();
        assert_eq!(forward.samples, vec![i32::MAX, i32::MIN]);
        assert_eq!(reverse, forward);
    }

    #[cfg(feature = "plugin-wasmtime")]
    fn stereo_graph_bundle(id: &str, kind: &str, wasm: &[u8], max_block: u32) -> (PathBuf, String) {
        use sha2::{Digest, Sha256};
        let root = std::env::temp_dir().join(format!(
            "functone-cy7c6c2-{id}-{}-{}",
            std::process::id(),
            started_id()
        ));
        fs::create_dir(&root).unwrap();
        fs::write(root.join("plugin.wasm"), wasm).unwrap();
        let hash = format!("{:x}", Sha256::digest(wasm));
        let inputs = if kind == "instrument" {
            "[]".to_owned()
        } else {
            r#"[{"id":"input","channel_count":2,"channel_layout":"stereo_lr","sample_format":"q4_28_planar_i32_le"}]"#.to_owned()
        };
        let manifest = format!(
            r#"{{"manifest_version":2,"plugin_id":"org.functone.test.{id}","plugin_version":"1.0.0","abi_version":2,"module":"plugin.wasm","sha256":"{hash}","kind":"{kind}","events":["strike","reset"],"audio":{{"inputs":{inputs},"outputs":[{{"id":"{output}","channel_count":2,"channel_layout":"stereo_lr","sample_format":"q4_28_planar_i32_le"}}]}},"parameters":[],"queries":[],"resources":{{"guest_memory_bytes":4194304,"max_block_frames":{max_block},"max_events_per_block":64,"max_assets_bytes":0}}}}"#,
            output = if kind == "instrument" {
                "audio"
            } else {
                "output"
            }
        );
        fs::write(root.join("plugin.json"), manifest).unwrap();
        (root, hash)
    }

    #[cfg(feature = "plugin-wasmtime")]
    fn stereo_graph_guest(effect: bool) -> Vec<u8> {
        let process = if effect {
            r#"(func (export "functone_v2_process") (param $req i32) (param i32) (result i32)
              (local $frames i32) (local $index i32) (local $input i32) (local $output i32)
              (local $left i32) (local $right i32)
              local.get $req i32.load offset=28 local.set $frames
              local.get $req i32.load offset=40 i32.load offset=16 local.set $input
              local.get $req i32.load offset=48 i32.load offset=16 local.set $output
              i32.const 0 local.set $index
              block $done loop $samples
                local.get $index local.get $frames i32.ge_u br_if $done
                local.get $input local.get $index i32.const 4 i32.mul i32.add i32.load local.set $left
                local.get $input local.get $frames i32.const 4 i32.mul i32.add local.get $index i32.const 4 i32.mul i32.add i32.load local.set $right
                local.get $output local.get $index i32.const 4 i32.mul i32.add local.get $left local.get $right i32.add i32.store
                local.get $output local.get $frames i32.const 4 i32.mul i32.add local.get $index i32.const 4 i32.mul i32.add local.get $right local.get $left i32.sub i32.store
                local.get $index i32.const 1 i32.add local.set $index br $samples
              end end i32.const 0)"#
        } else {
            r#"(func (export "functone_v2_process") (param $req i32) (param i32) (result i32)
              (local $frames i32) (local $index i32) (local $start i32) (local $output i32)
              local.get $req i32.load offset=28 local.set $frames
              local.get $req i64.load offset=20 i32.wrap_i64 local.set $start
              local.get $req i32.load offset=48 i32.load offset=16 local.set $output
              i32.const 0 local.set $index
              block $done loop $samples
                local.get $index local.get $frames i32.ge_u br_if $done
                local.get $output local.get $index i32.const 4 i32.mul i32.add local.get $start local.get $index i32.add i32.const 100 i32.add i32.store
                local.get $output local.get $frames i32.const 4 i32.mul i32.add local.get $index i32.const 4 i32.mul i32.add local.get $start local.get $index i32.add i32.const 1000 i32.add i32.store
                local.get $index i32.const 1 i32.add local.set $index br $samples
              end end i32.const 0)"#
        };
        wat::parse_str(format!(
            r#"(module
              (memory (export "memory") 8)
              (global $heap (mut i32) (i32.const 1024))
              (func (export "functone_abi_version") (result i32) i32.const 2)
              (func (export "functone_alloc") (param $size i32) (param $align i32) (result i32) (local $ptr i32)
                global.get $heap local.get $align i32.const 1 i32.sub i32.add
                local.get $align i32.const 1 i32.sub i32.const -1 i32.xor i32.and
                local.tee $ptr local.get $size i32.add global.set $heap local.get $ptr)
              (func (export "functone_dealloc") (param i32 i32 i32) (result i32) i32.const 0)
              (func (export "functone_v2_instrument_create") (param i32) (param i32) (result i32) i32.const 71)
              {process}
              (func (export "functone_v2_reset") (param i32) (param i32) (result i32) i32.const 0)
              (func (export "functone_v2_instrument_destroy") (param i32) (param i32) (result i32) i32.const 0))"#
        ))
        .unwrap()
    }

    #[cfg(feature = "plugin-wasmtime")]
    fn mono_graph_guest() -> Vec<u8> {
        wat::parse_str(
            r#"(module
              (memory (export "memory") 8)
              (global $heap (mut i32) (i32.const 1024))
              (func (export "functone_abi_version") (result i32) i32.const 2)
              (func (export "functone_alloc") (param $size i32) (param $align i32) (result i32) (local $ptr i32)
                global.get $heap local.get $align i32.const 1 i32.sub i32.add
                local.get $align i32.const 1 i32.sub i32.const -1 i32.xor i32.and
                local.tee $ptr local.get $size i32.add global.set $heap local.get $ptr)
              (func (export "functone_dealloc") (param i32 i32 i32) (result i32) i32.const 0)
              (func (export "functone_v2_instrument_create") (param i32) (param i32) (result i32) i32.const 71)
              (func (export "functone_v2_process") (param $req i32) (param i32) (result i32)
                (local $frames i32) (local $index i32) (local $output i32)
                local.get $req i32.load offset=28 local.set $frames
                local.get $req i32.load offset=48 i32.load offset=16 local.set $output
                i32.const 0 local.set $index
                block $done loop $samples
                  local.get $index local.get $frames i32.ge_u br_if $done
                  local.get $output local.get $index i32.const 4 i32.mul i32.add
                    i32.const 77 i32.store
                  local.get $index i32.const 1 i32.add local.set $index br $samples
                end end i32.const 0)
              (func (export "functone_v2_reset") (param i32) (param i32) (result i32) i32.const 0)
              (func (export "functone_v2_instrument_destroy") (param i32) (param i32) (result i32) i32.const 0))"#,
        )
        .unwrap()
    }

    #[cfg(feature = "plugin-wasmtime")]
    fn stereo_graph_fixture(
        instrument: (&str, &str),
        effects: &[(&str, &str, &str, &str)],
        targets: &[&str],
    ) -> ValidatedProjectV2 {
        let nodes = effects
            .iter()
            .map(|(node, plugin, hash, _)| {
                serde_json::json!({
                    "type": "plugin_audio", "id": node,
                    "plugin_id": plugin, "plugin_version": "1.0.0",
                    "module_sha256": hash, "seed": 5, "parameters": []
                })
            })
            .chain(std::iter::once(serde_json::json!({
                "type": "event_producer", "id": "events", "events": [
                    {"absolute_frame":0,"sequence":0,"event_type":"strike","intensity":0.8},
                    {"absolute_frame":256,"sequence":0,"event_type":"reset"},
                    {"absolute_frame":512,"sequence":0,"event_type":"strike","intensity":0.4}
                ]
            })))
            .chain(std::iter::once(serde_json::json!({
                "type": "plugin_instrument", "id": "instrument",
                "plugin_id": instrument.0, "plugin_version": "1.0.0",
                "module_sha256": instrument.1, "seed": 1, "parameters": []
            })))
            .collect::<Vec<_>>();
        let mut audio_connections = Vec::new();
        for (node, _, _, source) in effects {
            audio_connections.push(serde_json::json!({
                "source_node": source,
                "source_port": if *source == "instrument" { "audio" } else { "output" },
                "target_node": node, "target_port": "input"
            }));
        }
        let value = serde_json::json!({
            "format_version": 2,
            "settings": {"sample_rate": 48000, "output_frames": 8192},
            "nodes": nodes,
            "connections": [{"event_node":"events","event_port":"events","instrument_node":"instrument","instrument_port":"events"}],
            "audio_connections": audio_connections,
            "outputs": [{"id":"audio","nodes":targets}]
        });
        parse_project(&serde_json::to_vec(&value).unwrap()).unwrap()
    }

    #[cfg(feature = "plugin-wasmtime")]
    #[test]
    fn cy7c6c3_stereo_roots_mix_and_audio_graph_fanout_are_block_invariant() {
        use functone_plugin_host::{InstrumentFuelPolicyV2, PluginFuelLedger, PluginRuntime};
        let instrument_wasm = stereo_graph_guest(false);
        let effect_wasm = stereo_graph_guest(true);
        let instrument_bundle =
            stereo_graph_bundle("graph-instrument", "instrument", &instrument_wasm, 4096);
        let effect_bundle = stereo_graph_bundle("graph-effect", "effect", &effect_wasm, 2048);
        let resonator_bundle =
            stereo_graph_bundle("graph-resonator", "resonator", &effect_wasm, 4096);
        let explicit = BTreeMap::from([
            (
                "org.functone.test.graph-instrument".into(),
                instrument_bundle.0.clone(),
            ),
            (
                "org.functone.test.graph-effect".into(),
                effect_bundle.0.clone(),
            ),
            (
                "org.functone.test.graph-resonator".into(),
                resonator_bundle.0.clone(),
            ),
        ]);
        let project = stereo_graph_fixture(
            ("org.functone.test.graph-instrument", &instrument_bundle.1),
            &[
                (
                    "effect",
                    "org.functone.test.graph-effect",
                    &effect_bundle.1,
                    "instrument",
                ),
                (
                    "resonator",
                    "org.functone.test.graph-resonator",
                    &resonator_bundle.1,
                    "instrument",
                ),
                (
                    "effect-two",
                    "org.functone.test.graph-effect",
                    &effect_bundle.1,
                    "instrument",
                ),
            ],
            &["effect", "resonator"],
        );
        let project_three = stereo_graph_fixture(
            ("org.functone.test.graph-instrument", &instrument_bundle.1),
            &[
                (
                    "effect",
                    "org.functone.test.graph-effect",
                    &effect_bundle.1,
                    "instrument",
                ),
                (
                    "resonator",
                    "org.functone.test.graph-resonator",
                    &resonator_bundle.1,
                    "instrument",
                ),
                (
                    "effect-two",
                    "org.functone.test.graph-effect",
                    &effect_bundle.1,
                    "instrument",
                ),
            ],
            &["effect", "resonator", "effect-two"],
        );
        let targets = vec!["effect".to_owned(), "resonator".to_owned()];
        let expected_left = (0..8192_i32)
            .map(|frame| 2 * (1100 + 2 * frame))
            .collect::<Vec<_>>();
        let expected_right = vec![1800; 8192];
        let single_root = {
            let ledger = PluginFuelLedger::default();
            let runtime = PluginRuntime::new(ledger.clone()).unwrap();
            render_graph_target(
                &project,
                &["effect".into()],
                RenderGraphContext {
                    rate: SampleRate::new(48_000).unwrap(),
                    extent: 8192,
                    range: None,
                    output_format: PcmFormat::Pcm24,
                    explicit: &explicit,
                    fuel: InstrumentFuelPolicyV2::default(),
                    intermediate_channel_frame_limit: u64::MAX,
                    requested_block_frames: Some(1024),
                    resolved_assets: None,
                    runtime: &runtime,
                    ledger: &ledger,
                },
            )
            .unwrap()
        };
        assert_eq!(single_root.audio.channel_count(), 2);
        assert_eq!(
            single_root.audio.channel(0).unwrap(),
            (0..8192_i32)
                .map(|frame| Sample::from_raw(1100 + 2 * frame))
                .collect::<Vec<_>>()
        );
        assert_eq!(
            single_root.audio.channel(1).unwrap(),
            &vec![Sample::from_raw(900); 8192]
        );
        for (format, bits) in [(PcmFormat::Pcm16, 16_u16), (PcmFormat::Pcm24, 24_u16)] {
            let wav = functone_core::encode_wav(
                &single_root.audio,
                SampleRate::new(48_000).unwrap(),
                format,
            )
            .unwrap();
            assert_eq!(u16::from_le_bytes([wav[22], wav[23]]), 2);
            assert_eq!(u16::from_le_bytes([wav[34], wav[35]]), bits);
        }
        let exact = {
            let ledger = PluginFuelLedger::default();
            let runtime = PluginRuntime::new(ledger.clone()).unwrap();
            render_graph_target(
                &project,
                &targets,
                RenderGraphContext {
                    rate: SampleRate::new(48_000).unwrap(),
                    extent: 6000,
                    range: Some((257, 6000)),
                    output_format: PcmFormat::Pcm24,
                    explicit: &explicit,
                    fuel: InstrumentFuelPolicyV2::default(),
                    intermediate_channel_frame_limit: u64::MAX,
                    requested_block_frames: Some(512),
                    resolved_assets: None,
                    runtime: &runtime,
                    ledger: &ledger,
                },
            )
            .unwrap()
        };
        assert_eq!(
            exact.audio.channel(0).unwrap(),
            &expected_left[257..6000]
                .iter()
                .map(|v| Sample::from_raw(*v))
                .collect::<Vec<_>>()
        );
        assert_eq!(
            exact.audio.channel(1).unwrap(),
            &expected_right[257..6000]
                .iter()
                .map(|v| Sample::from_raw(*v))
                .collect::<Vec<_>>()
        );
        let mut reference = None;
        for block in [256, 512, 1024, 2048, 4096] {
            let ledger = PluginFuelLedger::with_diagnostics(true);
            let runtime = PluginRuntime::new(ledger.clone()).unwrap();
            let rendered = render_graph_target(
                &project,
                &targets,
                RenderGraphContext {
                    rate: SampleRate::new(48_000).unwrap(),
                    extent: 8192,
                    range: None,
                    output_format: PcmFormat::Pcm24,
                    explicit: &explicit,
                    fuel: InstrumentFuelPolicyV2::default(),
                    intermediate_channel_frame_limit: u64::MAX,
                    requested_block_frames: Some(block),
                    resolved_assets: None,
                    runtime: &runtime,
                    ledger: &ledger,
                },
            )
            .unwrap();
            assert_eq!(rendered.audio.channel_count(), 2);
            assert_eq!(
                rendered.audio.channel(0).unwrap(),
                expected_left
                    .iter()
                    .map(|v| Sample::from_raw(*v))
                    .collect::<Vec<_>>()
            );
            assert_eq!(
                rendered.audio.channel(1).unwrap(),
                expected_right
                    .iter()
                    .map(|v| Sample::from_raw(*v))
                    .collect::<Vec<_>>()
            );
            // Instrument + both fan-out branches execute once per block.
            let effective = block.min(2048);
            assert_eq!(
                rendered.stats.process_calls,
                3 * 8192_u64.div_ceil(u64::from(effective))
            );
            assert_eq!(rendered.stats.effective_block_frames, effective);
            let diagnostics = rendered.stats.fuel.unwrap().diagnostics.unwrap();
            assert_eq!(diagnostics.processed_frames, 8192 * 3);
            assert_eq!(diagnostics.processed_channel_frames, 8192 * 2 * 3);
            let output = [
                rendered
                    .audio
                    .channel(0)
                    .unwrap()
                    .iter()
                    .flat_map(|s| s.raw().to_le_bytes())
                    .collect::<Vec<_>>(),
                rendered
                    .audio
                    .channel(1)
                    .unwrap()
                    .iter()
                    .flat_map(|s| s.raw().to_le_bytes())
                    .collect::<Vec<_>>(),
            ];
            if let Some(previous) = &reference {
                assert_eq!(previous, &output);
            } else {
                reference = Some(output);
            }
        }
        let three_targets = vec!["effect".into(), "resonator".into(), "effect-two".into()];
        let three = {
            let ledger = PluginFuelLedger::default();
            let runtime = PluginRuntime::new(ledger.clone()).unwrap();
            render_graph_target(
                &project_three,
                &three_targets,
                RenderGraphContext {
                    rate: SampleRate::new(48_000).unwrap(),
                    extent: 8192,
                    range: None,
                    output_format: PcmFormat::Pcm24,
                    explicit: &explicit,
                    fuel: InstrumentFuelPolicyV2::default(),
                    intermediate_channel_frame_limit: u64::MAX,
                    requested_block_frames: Some(512),
                    resolved_assets: None,
                    runtime: &runtime,
                    ledger: &ledger,
                },
            )
            .unwrap()
        };
        assert_eq!(
            three.audio.channel(0).unwrap(),
            (0..8192_i32)
                .map(|frame| Sample::from_raw(3 * (1100 + 2 * frame)))
                .collect::<Vec<_>>()
        );
        assert_eq!(
            three.audio.channel(1).unwrap(),
            &vec![Sample::from_raw(2700); 8192]
        );
        let reversed = {
            let ledger = PluginFuelLedger::default();
            let runtime = PluginRuntime::new(ledger.clone()).unwrap();
            render_graph_target(
                &project,
                &["resonator".into(), "effect".into()],
                RenderGraphContext {
                    rate: SampleRate::new(48_000).unwrap(),
                    extent: 8192,
                    range: None,
                    output_format: PcmFormat::Pcm24,
                    explicit: &explicit,
                    fuel: InstrumentFuelPolicyV2::default(),
                    intermediate_channel_frame_limit: u64::MAX,
                    requested_block_frames: Some(1024),
                    resolved_assets: None,
                    runtime: &runtime,
                    ledger: &ledger,
                },
            )
            .unwrap()
        };
        assert_eq!(
            reversed.audio.channel(0).unwrap(),
            &expected_left
                .iter()
                .map(|value| Sample::from_raw(*value))
                .collect::<Vec<_>>()
        );
        assert_eq!(
            reversed.audio.channel(1).unwrap(),
            &expected_right
                .iter()
                .map(|value| Sample::from_raw(*value))
                .collect::<Vec<_>>()
        );
        let mut diagnostics_results = Vec::new();
        for diagnostics_enabled in [false, true] {
            let ledger = PluginFuelLedger::with_diagnostics(diagnostics_enabled);
            let runtime = PluginRuntime::new(ledger.clone()).unwrap();
            let rendered = render_graph_target(
                &project,
                &targets,
                RenderGraphContext {
                    rate: SampleRate::new(48_000).unwrap(),
                    extent: 8192,
                    range: None,
                    output_format: PcmFormat::Pcm24,
                    explicit: &explicit,
                    fuel: InstrumentFuelPolicyV2::default(),
                    intermediate_channel_frame_limit: u64::MAX,
                    requested_block_frames: Some(1024),
                    resolved_assets: None,
                    runtime: &runtime,
                    ledger: &ledger,
                },
            )
            .unwrap();
            diagnostics_results.push((
                rendered
                    .audio
                    .channel(0)
                    .unwrap()
                    .iter()
                    .map(|s| s.raw())
                    .collect::<Vec<_>>(),
                rendered
                    .audio
                    .channel(1)
                    .unwrap()
                    .iter()
                    .map(|s| s.raw())
                    .collect::<Vec<_>>(),
                rendered.stats.fuel.unwrap(),
            ));
        }
        assert_eq!(diagnostics_results[0].0, diagnostics_results[1].0);
        assert_eq!(diagnostics_results[0].1, diagnostics_results[1].1);
        assert_eq!(
            diagnostics_results[0].2.total_consumed,
            diagnostics_results[1].2.total_consumed
        );
        for bundle in [&instrument_bundle.0, &effect_bundle.0, &resonator_bundle.0] {
            let _ = fs::remove_dir_all(bundle);
        }
    }

    #[cfg(feature = "plugin-wasmtime")]
    #[test]
    fn cy7c6c3_project_v2_stems_keep_mono_and_stereo_channel_shapes() {
        let stereo_wasm = stereo_graph_guest(false);
        let stereo_bundle =
            stereo_graph_bundle("mixed-stem-stereo", "instrument", &stereo_wasm, 4096);
        let mono_wasm = mono_graph_guest();
        let mono_bundle = stereo_graph_bundle("mixed-stem-mono", "instrument", &mono_wasm, 4096);
        let mono_manifest_path = mono_bundle.0.join("plugin.json");
        let mut mono_manifest: serde_json::Value =
            serde_json::from_slice(&fs::read(&mono_manifest_path).unwrap()).unwrap();
        for port in mono_manifest["audio"]["outputs"].as_array_mut().unwrap() {
            port["channel_count"] = serde_json::json!(1);
            port["channel_layout"] = serde_json::json!("mono");
        }
        fs::write(
            &mono_manifest_path,
            serde_json::to_vec(&mono_manifest).unwrap(),
        )
        .unwrap();

        let project = serde_json::json!({
            "format_version": 2,
            "settings": {"sample_rate": 48000, "output_frames": 1024},
            "nodes": [
                {"type":"event_producer","id":"stereo-events","events":[]},
                {"type":"plugin_instrument","id":"stereo-node","plugin_id":"org.functone.test.mixed-stem-stereo","plugin_version":"1.0.0","module_sha256":stereo_bundle.1,"seed":1,"parameters":[]},
                {"type":"event_producer","id":"mono-events","events":[]},
                {"type":"plugin_instrument","id":"mono-node","plugin_id":"org.functone.test.mixed-stem-mono","plugin_version":"1.0.0","module_sha256":mono_bundle.1,"seed":2,"parameters":[]}
            ],
            "connections": [
                {"event_node":"stereo-events","event_port":"events","instrument_node":"stereo-node","instrument_port":"events"},
                {"event_node":"mono-events","event_port":"events","instrument_node":"mono-node","instrument_port":"events"}
            ],
            "audio_connections": [],
            "outputs": [{"id":"audio","nodes":["stereo-node","mono-node"]}]
        });
        let root = std::env::temp_dir().join(format!(
            "functone-cy7c6c3-mixed-stems-{}-{}",
            std::process::id(),
            started_id()
        ));
        fs::create_dir(&root).unwrap();
        let project_path = root.join("project.json");
        let output_dir = root.join("stems");
        fs::write(&project_path, serde_json::to_vec(&project).unwrap()).unwrap();
        let parsed = parse_project(&fs::read(&project_path).unwrap()).unwrap();
        let explicit = BTreeMap::from([
            (
                "org.functone.test.mixed-stem-stereo".into(),
                stereo_bundle.0.clone(),
            ),
            (
                "org.functone.test.mixed-stem-mono".into(),
                mono_bundle.0.clone(),
            ),
        ]);
        let ledger = functone_plugin_host::PluginFuelLedger::default();
        let runtime = functone_plugin_host::PluginRuntime::new(ledger.clone()).unwrap();
        let mixed_root_error = render_graph_target(
            &parsed,
            &["stereo-node".into(), "mono-node".into()],
            RenderGraphContext {
                rate: SampleRate::new(48_000).unwrap(),
                extent: 1024,
                range: None,
                output_format: PcmFormat::Pcm24,
                explicit: &explicit,
                fuel: functone_plugin_host::InstrumentFuelPolicyV2::default(),
                intermediate_channel_frame_limit: u64::MAX,
                requested_block_frames: Some(256),
                resolved_assets: None,
                runtime: &runtime,
                ledger: &ledger,
            },
        )
        .err()
        .unwrap();
        assert!(mixed_root_error.contains("incompatible channel layouts"));
        assert_eq!(ledger.snapshot().total_consumed, 0);
        let args = [
            "stems".to_owned(),
            "render".to_owned(),
            project_path.display().to_string(),
            "--output-dir".to_owned(),
            output_dir.display().to_string(),
            "--plugin-bundle".to_owned(),
            format!(
                "org.functone.test.mixed-stem-stereo={}",
                stereo_bundle.0.display()
            ),
            "--plugin-bundle".to_owned(),
            format!(
                "org.functone.test.mixed-stem-mono={}",
                mono_bundle.0.display()
            ),
            "--plugin-block-frames".to_owned(),
            "256".to_owned(),
            "--json".to_owned(),
        ];
        render_stems_v2(&args).unwrap();
        let manifest: serde_json::Value =
            serde_json::from_slice(&fs::read(output_dir.join("manifest.json")).unwrap()).unwrap();
        assert_eq!(manifest["stems"].as_array().unwrap().len(), 2);
        let stereo_record = manifest["stems"]
            .as_array()
            .unwrap()
            .iter()
            .find(|stem| stem["node_id"] == "stereo-node")
            .unwrap();
        let mono_record = manifest["stems"]
            .as_array()
            .unwrap()
            .iter()
            .find(|stem| stem["node_id"] == "mono-node")
            .unwrap();
        assert_eq!(stereo_record["channels"], 2);
        assert_eq!(mono_record["channels"], 1);
        assert_eq!(stereo_record["pcm_format"], "pcm24");
        assert_eq!(mono_record["pcm_format"], "pcm24");
        let stereo_wav = fs::read(output_dir.join("stereo-node.wav")).unwrap();
        let mono_wav = fs::read(output_dir.join("mono-node.wav")).unwrap();
        assert_eq!(u16::from_le_bytes([stereo_wav[22], stereo_wav[23]]), 2);
        assert_eq!(u16::from_le_bytes([mono_wav[22], mono_wav[23]]), 1);
        for (node_id, node_wav) in [
            ("mono-node", mono_wav.as_slice()),
            ("stereo-node", stereo_wav.as_slice()),
        ] {
            let stem_wav_bytes = node_wav;
            let ledger = functone_plugin_host::PluginFuelLedger::default();
            let runtime = functone_plugin_host::PluginRuntime::new(ledger.clone()).unwrap();
            let rendered = render_graph_target(
                &parsed,
                &[node_id.to_owned()],
                RenderGraphContext {
                    rate: SampleRate::new(48_000).unwrap(),
                    extent: 1024,
                    range: None,
                    output_format: PcmFormat::Pcm24,
                    explicit: &explicit,
                    fuel: functone_plugin_host::InstrumentFuelPolicyV2::default(),
                    intermediate_channel_frame_limit: u64::MAX,
                    requested_block_frames: Some(256),
                    resolved_assets: None,
                    runtime: &runtime,
                    ledger: &ledger,
                },
            )
            .unwrap();
            let rendered_wav = functone_core::encode_wav(
                &rendered.audio,
                SampleRate::new(48_000).unwrap(),
                PcmFormat::Pcm24,
            )
            .unwrap();
            assert_eq!(rendered_wav, stem_wav_bytes);
        }
        let _ = fs::remove_dir_all(root);
        let _ = fs::remove_dir_all(&stereo_bundle.0);
        let _ = fs::remove_dir_all(&mono_bundle.0);
    }

    #[cfg(feature = "plugin-wasmtime")]
    #[test]
    fn cy7c6c2_stereo_effect_chain_preserves_planar_channel_order() {
        use functone_plugin_host::{InstrumentFuelPolicyV2, PluginFuelLedger, PluginRuntime};
        let instrument_wasm = stereo_graph_guest(false);
        let effect_wasm = stereo_graph_guest(true);
        let instrument =
            stereo_graph_bundle("chain-instrument", "instrument", &instrument_wasm, 4096);
        let effect = stereo_graph_bundle("chain-effect", "effect", &effect_wasm, 4096);
        let effect_two = stereo_graph_bundle("chain-effect-two", "effect", &effect_wasm, 4096);
        let explicit = BTreeMap::from([
            (
                "org.functone.test.chain-instrument".into(),
                instrument.0.clone(),
            ),
            ("org.functone.test.chain-effect".into(), effect.0.clone()),
            (
                "org.functone.test.chain-effect-two".into(),
                effect_two.0.clone(),
            ),
        ]);
        let project = stereo_graph_fixture(
            ("org.functone.test.chain-instrument", &instrument.1),
            &[
                (
                    "effect",
                    "org.functone.test.chain-effect",
                    &effect.1,
                    "instrument",
                ),
                (
                    "effect-two",
                    "org.functone.test.chain-effect-two",
                    &effect_two.1,
                    "effect",
                ),
            ],
            &["effect-two"],
        );
        let mut hashes = BTreeSet::new();
        for block in [256, 512, 1024, 2048, 4096] {
            let ledger = PluginFuelLedger::default();
            let runtime = PluginRuntime::new(ledger.clone()).unwrap();
            let rendered = render_graph_target(
                &project,
                &["effect-two".to_owned()],
                RenderGraphContext {
                    rate: SampleRate::new(48_000).unwrap(),
                    extent: 8192,
                    range: None,
                    output_format: PcmFormat::Pcm24,
                    explicit: &explicit,
                    fuel: InstrumentFuelPolicyV2::default(),
                    intermediate_channel_frame_limit: u64::MAX,
                    requested_block_frames: Some(block),
                    resolved_assets: None,
                    runtime: &runtime,
                    ledger: &ledger,
                },
            )
            .unwrap();
            let left = rendered.audio.channel(0).unwrap();
            let right = rendered.audio.channel(1).unwrap();
            for frame in 0..8192_i32 {
                assert_eq!(left[frame as usize].raw(), 2000 + 2 * frame);
                assert_eq!(right[frame as usize].raw(), -200 - 2 * frame);
            }
            let hash = left
                .iter()
                .chain(right)
                .flat_map(|sample| sample.raw().to_le_bytes())
                .collect::<Vec<_>>();
            hashes.insert(hex_sha256(&hash));
        }
        assert_eq!(hashes.len(), 1);
        for bundle in [&instrument.0, &effect.0, &effect_two.0] {
            let _ = fs::remove_dir_all(bundle);
        }
    }

    #[cfg(feature = "plugin-wasmtime")]
    #[test]
    fn cy7c6c2_channel_mismatch_fails_before_create_and_resource_estimate_counts_channels() {
        use functone_plugin_host::{InstrumentFuelPolicyV2, PluginFuelLedger, PluginRuntime};
        let instrument_wasm = stereo_graph_guest(false);
        let effect_wasm = stereo_graph_guest(true);
        let instrument =
            stereo_graph_bundle("mismatch-instrument", "instrument", &instrument_wasm, 4096);
        let mono_effect = stereo_graph_bundle("mismatch-effect", "effect", &effect_wasm, 4096);
        let manifest_path = mono_effect.0.join("plugin.json");
        let mut manifest: serde_json::Value =
            serde_json::from_slice(&fs::read(&manifest_path).unwrap()).unwrap();
        for ports in ["inputs", "outputs"] {
            for port in manifest["audio"][ports].as_array_mut().unwrap() {
                port["channel_count"] = serde_json::json!(1);
                port["channel_layout"] = serde_json::json!("mono");
            }
        }
        fs::write(&manifest_path, serde_json::to_vec(&manifest).unwrap()).unwrap();
        let explicit = BTreeMap::from([
            (
                "org.functone.test.mismatch-instrument".into(),
                instrument.0.clone(),
            ),
            (
                "org.functone.test.mismatch-effect".into(),
                mono_effect.0.clone(),
            ),
        ]);
        let project = stereo_graph_fixture(
            ("org.functone.test.mismatch-instrument", &instrument.1),
            &[(
                "effect",
                "org.functone.test.mismatch-effect",
                &mono_effect.1,
                "instrument",
            )],
            &["effect"],
        );
        let ledger = PluginFuelLedger::default();
        let runtime = PluginRuntime::new(ledger.clone()).unwrap();
        let error = render_graph_target(
            &project,
            &["effect".into()],
            RenderGraphContext {
                rate: SampleRate::new(48_000).unwrap(),
                extent: 8192,
                range: None,
                output_format: PcmFormat::Pcm24,
                explicit: &explicit,
                fuel: InstrumentFuelPolicyV2::default(),
                intermediate_channel_frame_limit: u64::MAX,
                requested_block_frames: Some(512),
                resolved_assets: None,
                runtime: &runtime,
                ledger: &ledger,
            },
        )
        .err()
        .expect("channel mismatch must be rejected before Create");
        assert!(error.contains("incompatible channel layouts"));
        assert_eq!(ledger.snapshot().total_consumed, 0);
        assert_eq!(
            project_v2_audio_buffer_channel_frames(100, 512, &[2, 2, 1], 2).unwrap(),
            100 * 2 + 512 * (2 + 2 + 1 + 2)
        );
        assert!(project_v2_audio_buffer_channel_frames(u64::MAX, 4096, &[2], 2).is_err());
        for bundle in [&instrument.0, &mono_effect.0] {
            let _ = fs::remove_dir_all(bundle);
        }
    }

    #[test]
    fn same_frame_events_are_ordered_by_sequence_and_boundary_offset_is_zero() {
        let text = PROJECT.replace(
            "{\"absolute_frame\":5,\"sequence\":1,\"event_type\":\"strike\",\"intensity\":0.7}",
            "{\"absolute_frame\":5,\"sequence\":1,\"event_type\":\"strike\",\"intensity\":0.7},{\"absolute_frame\":5,\"sequence\":0,\"event_type\":\"strike\",\"intensity\":0.2}",
        );
        let project = parse_project(text.as_bytes()).unwrap();
        let events = &project.producers["events"].events;
        let same_frame: Vec<_> = events
            .iter()
            .filter(|event| event.absolute_frame == 5)
            .collect();
        assert_eq!(
            same_frame
                .iter()
                .map(|event| event.sequence)
                .collect::<Vec<_>>(),
            [0, 1]
        );
        let boundary = event_to_abi(same_frame[0], 5).unwrap();
        assert_eq!(boundary.sample_offset, 0);
        assert!(
            parse_project(
                text.replace(
                    "\"sequence\":0,\"event_type\":\"strike\"",
                    "\"sequence\":1,\"event_type\":\"strike\""
                )
                .as_bytes()
            )
            .unwrap_err()
            .contains("duplicate (frame, sequence)")
        );
    }

    #[test]
    fn every_instrument_requires_one_explicit_event_connection() {
        let text = PROJECT.replace("\"connections\":[{\"event_node\":\"events\",\"event_port\":\"events\",\"instrument_node\":\"ride\",\"instrument_port\":\"events\"}]", "\"connections\":[]");
        assert!(
            parse_project(text.as_bytes())
                .unwrap_err()
                .contains("no explicit Event Producer connection")
        );
    }
    fn pedal_project(fields: &str) -> String {
        PROJECT.replace(
            r#""event_type":"strike","intensity":0.7"#,
            &format!(r#""event_type":"pedal",{fields}"#),
        )
    }

    #[test]
    fn pedal_wire_payload_and_frame_limits() {
        for (fields, frames) in [
            (r#""position":0.75"#, 0),
            (r#""position":0.75,"ramp_frames":2400"#, 2400),
            (
                r#""position":0.75,"ramp_frames":18446744073709551610"#,
                u64::MAX - 5,
            ),
        ] {
            let p = parse_project(pedal_project(fields).as_bytes()).unwrap();
            let e = event_to_abi(&p.producers["events"].events[1], 5).unwrap();
            assert_eq!(e.event_type, functone_plugin_api::v2::EventType::Pedal);
            assert_eq!((e.sample_offset, e.sequence, e.note_id), (0, 1, 0));
            assert_eq!(
                (e.payload0, e.payload1, e.payload2),
                (0.75_f64.to_bits(), frames, 0)
            );
            assert_eq!(e.encode().len(), 48);
        }
    }

    #[test]
    fn pedal_validation_is_strict() {
        for fields in [
            r#""position":-0.1"#,
            r#""position":1.1"#,
            r#""position":1e400"#,
            r#""position":NaN"#,
            r#""position":Infinity"#,
            r#""position":null"#,
            r#""ramp_frames":1"#,
            r#""position":0,"ramp_frames":null"#,
            r#""position":0,"ramp_frames":-1"#,
            r#""position":0,"ramp_frames":1.5"#,
            r#""position":0,"ramp_frames":"1""#,
            r#""position":0,"ramp_frames":18446744073709551616"#,
            r#""position":0,"ramp_frames":18446744073709551611"#,
            r#""position":0,"note_id":1"#,
            r#""position":0,"intensity":1"#,
            r#""position":0,"position":1"#,
        ] {
            assert!(
                parse_project(pedal_project(fields).as_bytes()).is_err(),
                "{fields}"
            );
        }
        for extra in [r#""position":0"#, r#""ramp_frames":0"#] {
            let p = PROJECT.replace(r#""intensity":0.7"#, &format!(r#""intensity":0.7,{extra}"#));
            assert!(parse_project(p.as_bytes()).is_err());
        }
    }
    // Run by scripts/test-cy7c4a.py with a freshly built, hash-bound Guest.
    #[cfg(feature = "plugin-wasmtime")]
    #[test]
    #[ignore = "requires the pedal-probe WASM Bundle"]
    fn pedal_production_q4_28() {
        let root = PathBuf::from(std::env::var_os("PEDAL_FIXTURE").unwrap());
        let project = parse_project(&fs::read(root.join("project.json")).unwrap()).unwrap();
        let rate = SampleRate::new(project.settings.sample_rate).unwrap();
        let length = project.settings.output_frames;
        let targets = &project.outputs["audio"];
        let expected: Vec<_> = (0..length)
            .map(|frame| {
                let t = frame as f64;
                // Closed form of the fixture, including the interrupted ramp and
                // the Strike that observes 0.5 between two steps at frame 4096.
                let value = match frame {
                    0..64 => 0.25,
                    64..2048 => 0.25 + 0.75 * (t - 64.) / 4096.,
                    2048..3072 => (0.25 + 0.75 * 1984. / 4096.) * (3072. - t) / 1024.,
                    3072..4096 | 6144..6200 => 0.,
                    4096 => 1.25,
                    4097..6144 => 1.25 - 0.625 * (t - 4097.) / 3000.,
                    _ => (t - 6200.) / 5000.,
                };
                Sample::from_raw(functone_plugin_api::v2::quantize_q4_28(value * 0.25).unwrap())
            })
            .collect();
        let mut hash = Sha256::new();
        for sample in &expected {
            hash.update(sample.raw().to_le_bytes());
        }
        println!("Q4.28 LE SHA-256 {:x}", hash.finalize());
        for block in [256, 512, 1024, 2048, 4096] {
            let explicit = BTreeMap::from([(
                "org.functone.pedal-probe".into(),
                root.join(block.to_string()),
            )]);
            let full = render_target(
                &project,
                targets,
                RenderTargetConfigV2 {
                    rate,
                    extent: length,
                    range: None,
                    output_format: PcmFormat::Pcm24,
                    explicit: &explicit,
                    fuel: Default::default(),
                    intermediate_channel_frame_limit: u64::MAX,
                    requested_block_frames: Some(block),
                    plugin_diagnostics: false,
                },
            )
            .unwrap();
            assert_eq!(full.stats.events_processed, 9);
            assert_eq!(full.stats.process_calls, length.div_ceil(u64::from(block)));
            assert_eq!(full.audio.channel(0).unwrap(), expected);
            println!(
                "block {block}, fuel {}",
                full.stats.fuel.unwrap().total_consumed
            );
            let range = Some((777, 7001));
            let exact = render_target(
                &project,
                targets,
                RenderTargetConfigV2 {
                    rate,
                    extent: 7001,
                    range,
                    output_format: PcmFormat::Pcm24,
                    explicit: &explicit,
                    fuel: Default::default(),
                    intermediate_channel_frame_limit: u64::MAX,
                    requested_block_frames: Some(block),
                    plugin_diagnostics: false,
                },
            )
            .unwrap();
            assert_eq!(exact.audio.channel(0).unwrap(), &expected[777..7001]);
            let ledger = functone_plugin_host::PluginFuelLedger::default();
            let runtime = functone_plugin_host::PluginRuntime::new(ledger.clone()).unwrap();
            let stem = render_graph_target(
                &project,
                &["probe".to_owned()],
                RenderGraphContext {
                    rate,
                    extent: length,
                    range: None,
                    output_format: PcmFormat::Pcm24,
                    explicit: &explicit,
                    fuel: Default::default(),
                    intermediate_channel_frame_limit: u64::MAX,
                    requested_block_frames: Some(block),
                    resolved_assets: None,
                    runtime: &runtime,
                    ledger: &ledger,
                },
            )
            .unwrap();
            assert_eq!(stem.audio.channel(0).unwrap(), expected);
        }
    }
}
