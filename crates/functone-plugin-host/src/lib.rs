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
pub const MAX_V2_ACTIVE_INSTRUMENTS: usize = 16;
pub const MAX_V2_INSTANCE_MEMORY_BYTES: u32 = 64 * 1024 * 1024;
pub const MAX_V2_AGGREGATE_MEMORY_BYTES: u32 = 256 * 1024 * 1024;
pub const MAX_V2_PROJECT_EVENTS: u64 = 1_000_000;
pub const MAX_V2_PROJECT_PROCESS_CALLS: u64 = 1_000_000;
pub const MAX_V2_ASSET_COUNT: usize = 64;
pub const DEFAULT_FUEL_PER_CALL: u64 = 10_000_000;
/// Empirical ABI v2 default: the observed piano 256-frame Process maximum
/// (569,940,711 Fuel) is 2,226,331 Fuel/frame. The policy uses a rounded-up
/// 2,500,000 Fuel/frame allowance plus the existing 10M call base, then
/// clamps to the unchanged 1B hard ceiling. This is not a universal cost
/// guarantee; callers can choose an explicit fixed per-call budget.
pub const DEFAULT_V2_PROCESS_FUEL_PER_FRAME: u64 = 2_500_000;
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
#[cfg(feature = "wasmtime")]
const MAX_V2_FUEL_BUDGET_KEYS: usize = 1024;
// Keep each untrusted Guest call well below the public ABI's 4096-frame cap.
// The ABI ceiling remains 4096; this is an internal fuel-safety dispatch size.
#[cfg(feature = "wasmtime")]
const HOST_PROCESS_BLOCK_FRAMES: u32 = 2048;
pub const MAX_PLUGIN_PARAMETERS: usize = 64;
pub const MAX_PLUGIN_PARAMETER_STRING_BYTES: usize = 4096;
/// Bound each enumerated parameter domain so Manifest validation and runtime
/// diagnostics remain finite even for untrusted Bundles.
pub const MAX_PLUGIN_PARAMETER_ALLOWED_VALUES: usize = 64;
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

/// Strict Manifest v2. This schema is intentionally separate from Manifest v1:
/// the same JSON cannot select a different guest ABI implicitly.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ManifestV2 {
    pub manifest_version: u32,
    pub plugin_id: String,
    pub plugin_version: String,
    pub abi_version: u32,
    pub module: String,
    pub sha256: String,
    pub kind: PluginKindV2,
    pub events: Vec<String>,
    pub audio: AudioPortsV2,
    pub parameters: Vec<ParameterSchema>,
    pub queries: Vec<String>,
    pub resources: ResourceRequirementsV2,
}

/// Manifest v3 adds static Create-time data declarations while retaining ABI
/// v2's existing wire records. It is deliberately a separate strict schema.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ManifestV3 {
    pub manifest_version: u32,
    pub plugin_id: String,
    pub plugin_version: String,
    pub abi_version: u32,
    pub module: String,
    pub sha256: String,
    pub kind: PluginKindV2,
    pub events: Vec<String>,
    pub audio: AudioPortsV2,
    pub parameters: Vec<ParameterSchema>,
    pub queries: Vec<String>,
    pub resources: ResourceRequirementsV2,
    pub data_assets: Vec<StaticDataDeclarationV3>,
}

#[derive(Clone, Debug, Deserialize, Serialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct StaticDataDeclarationV3 {
    pub id: String,
    pub name: String,
    pub kind: u32,
    pub media_type: String,
    pub format: String,
    pub format_version: u32,
    pub required: bool,
    pub max_bytes: u32,
    /// Optional immutable file shipped inside the authenticated Bundle.
    /// The file must be SHA-256-pinned by `sha256`.
    #[serde(
        default,
        deserialize_with = "deserialize_optional_non_null_string",
        skip_serializing_if = "Option::is_none"
    )]
    pub bundle_file: Option<String>,
    #[serde(
        default,
        deserialize_with = "deserialize_optional_non_null_string",
        skip_serializing_if = "Option::is_none"
    )]
    pub sha256: Option<String>,
}

fn deserialize_optional_non_null_string<'de, D>(deserializer: D) -> Result<Option<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    String::deserialize(deserializer).map(Some)
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum PluginKindV2 {
    Instrument,
    Effect,
    Resonator,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct AudioPortsV2 {
    pub inputs: Vec<AudioPortV2>,
    pub outputs: Vec<AudioPortV2>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct AudioPortV2 {
    pub id: String,
    pub channel_count: u32,
    pub channel_layout: String,
    pub sample_format: String,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ResourceRequirementsV2 {
    /// Guest linear-memory ceiling reserved for one Instrument Store.
    pub guest_memory_bytes: u32,
    pub max_block_frames: u32,
    pub max_events_per_block: u32,
    pub max_assets_bytes: u32,
}

#[derive(Clone, Debug)]
pub struct ValidatedBundleV2 {
    pub root: PathBuf,
    pub manifest: ManifestV2,
    pub manifest_sha256: String,
    pub module_bytes: Vec<u8>,
    pub module_sha256: String,
}

#[derive(Clone, Debug)]
pub struct ValidatedBundleV3 {
    pub root: PathBuf,
    pub manifest: ManifestV3,
    pub manifest_sha256: String,
    pub module_sha256: String,
    /// ABI v2-compatible validated module data, shared with the existing
    /// Runtime APIs without copying the module byte buffer.
    pub abi_v2_bundle: ValidatedBundleV2,
}

impl ValidatedBundleV3 {
    #[cfg(feature = "wasmtime")]
    fn abi_v2_view(&self) -> &ValidatedBundleV2 {
        &self.abi_v2_bundle
    }
}

/// A cryptographically and structurally validated Bundle whose Manifest
/// version was selected explicitly from its bounded `plugin.json` header.
#[derive(Clone, Debug)]
pub enum ValidatedBundleVersioned {
    V1(ValidatedBundle),
    V2(ValidatedBundleV2),
    V3(Box<ValidatedBundleV3>),
}

#[derive(Deserialize)]
struct ManifestVersionHeader {
    manifest_version: u32,
}

/// Detects Manifest v1/v2/v3 using the same bounded, no-symlink Bundle boundary
/// as the full validators, then dispatches exactly once. A validation failure
/// never retries the other schema.
pub fn validate_bundle_versioned(
    path: impl AsRef<Path>,
) -> Result<ValidatedBundleVersioned, PluginError> {
    let path = path.as_ref();
    match probe_bundle_manifest_version(path)? {
        1 => validate_bundle(path).map(ValidatedBundleVersioned::V1),
        2 => validate_bundle_v2(path).map(ValidatedBundleVersioned::V2),
        3 => validate_bundle_v3(path)
            .map(Box::new)
            .map(ValidatedBundleVersioned::V3),
        version => Err(PluginError::Manifest(format!(
            "unsupported manifest_version {version}"
        ))),
    }
}

/// Reads only the bounded, non-symlink Manifest header and returns its declared
/// version. This is a dispatch hint; callers must still run the full matching
/// Bundle validator before trusting any Manifest content.
pub fn probe_bundle_manifest_version(path: impl AsRef<Path>) -> Result<u32, PluginError> {
    let path = path.as_ref();
    let root_meta = std::fs::symlink_metadata(path)?;
    if !root_meta.is_dir() || root_meta.file_type().is_symlink() {
        return Err(PluginError::Manifest(
            "bundle path must be a directory, not a symlink".into(),
        ));
    }
    let root = path.canonicalize()?;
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
    let header: ManifestVersionHeader = serde_json::from_slice(&bytes).map_err(|error| {
        PluginError::Manifest(format!("invalid manifest version header: {error}"))
    })?;
    Ok(header.manifest_version)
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
    /// Optional finite domain for parameters whose valid values are discrete.
    /// Missing fields remain omitted when serialized for compatibility.
    #[serde(
        default,
        deserialize_with = "deserialize_allowed_values",
        skip_serializing_if = "Option::is_none"
    )]
    pub allowed_values: Option<Vec<serde_json::Value>>,
}

fn deserialize_allowed_values<'de, D>(
    deserializer: D,
) -> Result<Option<Vec<serde_json::Value>>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    // Deserialize a Vec directly so explicit JSON null is rejected instead of
    // being conflated with an absent optional field.
    Vec::<serde_json::Value>::deserialize(deserializer).map(Some)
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

/// ABI v2 budgets are scoped to an Instrument rather than a Note. The same
/// finite Host ceilings used by v1 remain in force.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct InstrumentFuelPolicyV2 {
    pub per_call: u64,
    pub per_instrument: u64,
    pub per_project: u64,
    /// `Some` enables the bounded default Process budget `per_call + frames *
    /// coefficient`; lifecycle calls retain `per_call`. `None` makes every
    /// Guest call use the fixed `per_call` budget (used by explicit CLI
    /// overrides to preserve their absolute meaning).
    pub process_fuel_per_frame: Option<u64>,
}

impl Default for InstrumentFuelPolicyV2 {
    fn default() -> Self {
        Self {
            per_call: DEFAULT_FUEL_PER_CALL,
            per_instrument: DEFAULT_FUEL_PER_NOTE,
            per_project: DEFAULT_FUEL_PER_PROJECT,
            process_fuel_per_frame: Some(DEFAULT_V2_PROCESS_FUEL_PER_FRAME),
        }
    }
}

impl InstrumentFuelPolicyV2 {
    pub fn validate(self) -> Result<Self, PluginError> {
        PluginFuelPolicy {
            per_call: self.per_call,
            per_note: self.per_instrument,
            per_project: self.per_project,
        }
        .validate()?;
        if self.process_fuel_per_frame == Some(0)
            || self
                .process_fuel_per_frame
                .is_some_and(|coefficient| coefficient > MAX_FUEL_PER_CALL)
        {
            return Err(PluginError::Resource(format!(
                "ABI v2 Process Fuel-per-frame coefficient must be in 1..={MAX_FUEL_PER_CALL}"
            )));
        }
        Ok(self)
    }

    pub fn policy_mode(self) -> &'static str {
        if self.process_fuel_per_frame.is_some() {
            "block_aware_default"
        } else {
            "explicit_fixed"
        }
    }

    pub fn effective_process_call_ceiling(self, frames: u32) -> Result<u64, PluginError> {
        let Some(coefficient) = self.process_fuel_per_frame else {
            return Ok(self.per_call);
        };
        let frame_allowance = u64::from(frames)
            .checked_mul(coefficient)
            .ok_or_else(|| PluginError::Resource("Process Fuel budget overflow".into()))?;
        let budget = self
            .per_call
            .checked_add(frame_allowance)
            .ok_or_else(|| PluginError::Resource("Process Fuel budget overflow".into()))?;
        Ok(budget.min(MAX_FUEL_PER_CALL))
    }
}

#[derive(Clone, Debug)]
pub struct InstrumentCreateConfigV2 {
    pub sample_rate_hz: u32,
    pub maximum_block_frames: u32,
    pub instance_seed: u64,
    pub parameters: PluginParameterSet,
    pub assets: Vec<InstrumentAssetV2>,
}

/// Audio layout selected for an ABI v2 Host Instance. This is Host API
/// metadata; the ABI Create Request continues to carry its existing numeric
/// channel count/layout fields.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AudioChannelLayoutV2 {
    Mono,
    Stereo,
}

impl AudioChannelLayoutV2 {
    pub const fn count(self) -> u32 {
        match self {
            Self::Mono => 1,
            Self::Stereo => 2,
        }
    }

    #[cfg(feature = "wasmtime")]
    const fn abi_layout(self) -> u32 {
        self.count()
    }
}

#[cfg(feature = "wasmtime")]
fn port_matches_layout(port: &AudioPortV2, layout: AudioChannelLayoutV2) -> bool {
    port.channel_count == layout.count()
        && port.channel_layout
            == match layout {
                AudioChannelLayoutV2::Mono => "mono",
                AudioChannelLayoutV2::Stereo => "stereo_lr",
            }
        && port.sample_format == "q4_28_planar_i32_le"
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct InstrumentAssetV2 {
    pub id: String,
    pub kind: u32,
    pub bytes: Vec<u8>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, Eq, PartialEq)]
pub struct InstrumentProjectUsageV2 {
    pub active_instances: u32,
    pub reserved_guest_memory_bytes: u32,
    pub process_calls: u64,
    pub event_count: u64,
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

#[cfg(feature = "wasmtime")]
fn record_fuel_usage(
    usage: &mut PluginFuelUsage,
    stage: &str,
    fuel: u64,
    process_frames: Option<(u32, u32)>,
    process_elapsed_nanoseconds: u64,
    process_completed: bool,
) -> Result<(), PluginError> {
    let add = |counter: &mut u64, amount, name: &str| -> Result<(), PluginError> {
        *counter = counter
            .checked_add(amount)
            .ok_or_else(|| PluginError::Resource(format!("{name} Fuel counter overflow")))?;
        Ok(())
    };
    add(&mut usage.total_consumed, fuel, "Guest total")?;
    add(&mut usage.guest_call_count, 1, "Guest call")?;
    if stage == "process" {
        add(&mut usage.process_call_count, 1, "Process call")?;
    }
    let counter = match stage {
        "create" => (&mut usage.create_fuel, "Create"),
        "process" => (&mut usage.process_fuel, "Process"),
        "reset" => (&mut usage.reset_fuel, "Reset"),
        "destroy" => (&mut usage.destroy_fuel, "Destroy"),
        "alloc" | "dealloc" => (&mut usage.allocation_fuel, "Allocation"),
        _ => (&mut usage.other_fuel, "Other"),
    };
    add(counter.0, fuel, counter.1)?;
    if stage == "process" && process_completed {
        if let Some(diagnostics) = &mut usage.diagnostics {
            diagnostics.record_process(
                fuel,
                process_frames.map(|(frames, _)| frames).ok_or_else(|| {
                    PluginError::Runtime("Process diagnostic is missing Frame Count".into())
                })?,
                process_frames.map_or(1, |(_, channels)| channels),
                process_elapsed_nanoseconds,
            )?;
        }
    } else if stage == "process" {
        if let Some(diagnostics) = &mut usage.diagnostics {
            diagnostics.record_failed_process(process_elapsed_nanoseconds)?;
        }
    }
    Ok(())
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
    /// Fuel used by the ABI v2 Reset export. Reset Events remain Process Fuel.
    #[serde(default)]
    pub reset_fuel: u64,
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
    /// Present only when detailed diagnostics were enabled for this render.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diagnostics: Option<PluginExecutionDiagnostics>,
}

/// Bounded, opt-in runtime measurements. The histogram has exactly 65
/// log2 buckets and never stores individual Process samples.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PluginExecutionDiagnostics {
    pub process_attempts: u64,
    pub failed_process_calls: u64,
    pub successful_process_calls: u64,
    pub processed_frames: u64,
    /// Sum of `frames * channel_count`; distinct from timeline frames.
    #[serde(default)]
    pub processed_channel_frames: u64,
    pub process_fuel_min: Option<u64>,
    pub process_fuel_max: Option<u64>,
    pub process_fuel_total: u64,
    /// Bucket 0 is zero; bucket i in 1..=64 covers [2^(i-1), 2^i-1].
    #[serde(
        default = "empty_process_fuel_histogram",
        deserialize_with = "deserialize_process_fuel_histogram"
    )]
    pub process_fuel_histogram: Vec<u64>,
    /// Host elapsed time around Process export calls, including call overhead.
    pub process_guest_elapsed_nanoseconds: u64,
    pub manifest_reserved_guest_memory_bytes: u64,
    pub initial_committed_linear_memory_bytes: Option<u64>,
    pub maximum_observed_linear_memory_bytes: Option<u64>,
    pub final_linear_memory_bytes: Option<u64>,
    /// Peak sum of simultaneously live Guest Linear Memories in this ledger.
    pub project_peak_aggregate_linear_memory_bytes: u64,
    /// Exact histogram counter payload, excluding allocator and map overhead.
    pub histogram_storage_bytes: u64,
}

const PROCESS_FUEL_HISTOGRAM_BUCKETS: usize = 65;

fn empty_process_fuel_histogram() -> Vec<u64> {
    vec![0; PROCESS_FUEL_HISTOGRAM_BUCKETS]
}

fn deserialize_process_fuel_histogram<'de, D>(deserializer: D) -> Result<Vec<u64>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    use serde::de::Error as _;

    let histogram = Vec::<u64>::deserialize(deserializer)?;
    if histogram.len() != PROCESS_FUEL_HISTOGRAM_BUCKETS {
        return Err(D::Error::custom(format!(
            "Process Fuel histogram must contain exactly {PROCESS_FUEL_HISTOGRAM_BUCKETS} buckets"
        )));
    }
    Ok(histogram)
}

impl Default for PluginExecutionDiagnostics {
    fn default() -> Self {
        Self {
            process_attempts: 0,
            failed_process_calls: 0,
            successful_process_calls: 0,
            processed_frames: 0,
            processed_channel_frames: 0,
            process_fuel_min: None,
            process_fuel_max: None,
            process_fuel_total: 0,
            process_fuel_histogram: empty_process_fuel_histogram(),
            process_guest_elapsed_nanoseconds: 0,
            manifest_reserved_guest_memory_bytes: 0,
            initial_committed_linear_memory_bytes: None,
            maximum_observed_linear_memory_bytes: None,
            final_linear_memory_bytes: None,
            project_peak_aggregate_linear_memory_bytes: 0,
            histogram_storage_bytes: PROCESS_FUEL_HISTOGRAM_BUCKETS as u64
                * std::mem::size_of::<u64>() as u64,
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, Eq, PartialEq)]
pub struct FuelPercentileEstimate {
    pub percentile_basis_points: u16,
    pub nearest_rank: u64,
    pub lower_bound: u64,
    pub upper_bound: u64,
    /// Reports the bucket upper bound. The true sample is within the bounds.
    pub estimate: u64,
}

impl PluginExecutionDiagnostics {
    fn new() -> Self {
        Self::default()
    }

    #[cfg(feature = "wasmtime")]
    fn record_process(
        &mut self,
        fuel: u64,
        frames: u32,
        channel_count: u32,
        elapsed_nanoseconds: u64,
    ) -> Result<(), PluginError> {
        let bucket = fuel_histogram_bucket(fuel);
        let count = self
            .process_fuel_histogram
            .get_mut(bucket)
            .ok_or_else(|| PluginError::Runtime("Fuel histogram shape is invalid".into()))?;
        *count = count
            .checked_add(1)
            .ok_or_else(|| PluginError::Resource("Process Fuel histogram overflow".into()))?;
        self.process_attempts = self
            .process_attempts
            .checked_add(1)
            .ok_or_else(|| PluginError::Resource("Process attempt counter overflow".into()))?;
        self.successful_process_calls = self
            .successful_process_calls
            .checked_add(1)
            .ok_or_else(|| PluginError::Resource("Process diagnostic count overflow".into()))?;
        self.processed_frames = self
            .processed_frames
            .checked_add(u64::from(frames))
            .ok_or_else(|| PluginError::Resource("Processed frame counter overflow".into()))?;
        let channel_frames = u64::from(frames)
            .checked_mul(u64::from(channel_count))
            .ok_or_else(|| PluginError::Resource("Processed channel-frame overflow".into()))?;
        self.processed_channel_frames = self
            .processed_channel_frames
            .checked_add(channel_frames)
            .ok_or_else(|| {
            PluginError::Resource("Processed channel-frame total overflow".into())
        })?;
        self.process_fuel_total = self
            .process_fuel_total
            .checked_add(fuel)
            .ok_or_else(|| PluginError::Resource("Process diagnostic Fuel overflow".into()))?;
        self.process_guest_elapsed_nanoseconds = self
            .process_guest_elapsed_nanoseconds
            .checked_add(elapsed_nanoseconds)
            .ok_or_else(|| PluginError::Resource("Process elapsed counter overflow".into()))?;
        self.process_fuel_min = Some(self.process_fuel_min.map_or(fuel, |value| value.min(fuel)));
        self.process_fuel_max = Some(self.process_fuel_max.map_or(fuel, |value| value.max(fuel)));
        Ok(())
    }

    #[cfg(feature = "wasmtime")]
    fn record_failed_process(&mut self, elapsed_nanoseconds: u64) -> Result<(), PluginError> {
        self.process_attempts = self
            .process_attempts
            .checked_add(1)
            .ok_or_else(|| PluginError::Resource("Process attempt counter overflow".into()))?;
        self.failed_process_calls = self
            .failed_process_calls
            .checked_add(1)
            .ok_or_else(|| PluginError::Resource("Failed Process counter overflow".into()))?;
        self.process_guest_elapsed_nanoseconds = self
            .process_guest_elapsed_nanoseconds
            .checked_add(elapsed_nanoseconds)
            .ok_or_else(|| PluginError::Resource("Process elapsed counter overflow".into()))?;
        Ok(())
    }

    pub fn percentile_estimate(&self, basis_points: u16) -> Option<FuelPercentileEstimate> {
        if !matches!(basis_points, 5_000 | 9_500 | 9_900)
            || self.successful_process_calls == 0
            || self.process_fuel_histogram.len() != PROCESS_FUEL_HISTOGRAM_BUCKETS
        {
            return None;
        }
        let rank = self
            .successful_process_calls
            .saturating_mul(u64::from(basis_points))
            .div_ceil(10_000)
            .max(1);
        let mut cumulative = 0_u64;
        for (bucket, count) in self.process_fuel_histogram.iter().copied().enumerate() {
            cumulative = cumulative.saturating_add(count);
            if cumulative >= rank {
                let (lower_bound, upper_bound) = fuel_histogram_bounds(bucket);
                return Some(FuelPercentileEstimate {
                    percentile_basis_points: basis_points,
                    nearest_rank: rank,
                    lower_bound,
                    upper_bound,
                    estimate: upper_bound,
                });
            }
        }
        None
    }
}

#[cfg(feature = "wasmtime")]
fn fuel_histogram_bucket(fuel: u64) -> usize {
    if fuel == 0 {
        0
    } else {
        (u64::BITS - fuel.leading_zeros()) as usize
    }
}

fn fuel_histogram_bounds(bucket: usize) -> (u64, u64) {
    match bucket {
        0 => (0, 0),
        1..=63 => {
            let lower = 1_u64 << (bucket - 1);
            (lower, lower.saturating_mul(2).saturating_sub(1))
        }
        64 => (1_u64 << 63, u64::MAX),
        _ => (u64::MAX, u64::MAX),
    }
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
    /// ABI v2 policy details; omitted from ABI v1 diagnostics.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effective_fuel_per_call: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub policy_mode: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub explicit_per_call_override: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub process_fuel_per_frame: Option<u64>,
    /// ABI v2 additions. Omitted from ABI v1 diagnostics to retain their shape.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub budget_kind: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instance_fuel_consumed: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instance_fuel_limit: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub node_id: Option<String>,
    /// Start frame of the failed Process block, never an inferred sample offset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub process_block_start_frame: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guest_call_location: Option<String>,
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
    inner: std::sync::Arc<std::sync::Mutex<PluginFuelLedgerState>>,
}

#[derive(Default)]
struct PluginFuelLedgerState {
    usage: PluginFuelUsage,
    #[cfg(feature = "wasmtime")]
    v2_instrument_fuel: std::collections::BTreeMap<String, u64>,
    #[cfg(feature = "wasmtime")]
    v2_instrument_usage: std::collections::BTreeMap<String, PluginFuelUsage>,
    #[cfg(feature = "wasmtime")]
    active_v2_memory: std::collections::BTreeMap<String, u64>,
    #[cfg(feature = "wasmtime")]
    next_unkeyed_v2_instance: u64,
    #[cfg(feature = "wasmtime")]
    next_v2_memory_instance: u64,
}

impl PluginFuelLedger {
    /// Creates a render-local ledger. Detailed histogram and Linear Memory
    /// observation remain disabled unless explicitly requested by the caller.
    pub fn with_diagnostics(enabled: bool) -> Self {
        let mut state = PluginFuelLedgerState::default();
        if enabled {
            state.usage.diagnostics = Some(PluginExecutionDiagnostics::new());
        }
        Self {
            inner: std::sync::Arc::new(std::sync::Mutex::new(state)),
        }
    }

    pub fn diagnostics_enabled(&self) -> bool {
        self.inner
            .lock()
            .map(|state| state.usage.diagnostics.is_some())
            .unwrap_or(false)
    }

    pub fn snapshot(&self) -> PluginFuelUsage {
        self.inner
            .lock()
            .map(|state| state.usage.clone())
            .unwrap_or_default()
    }

    #[cfg(feature = "wasmtime")]
    fn v2_instrument_fuel(&self, key: &str) -> Result<u64, PluginError> {
        let state = self
            .inner
            .lock()
            .map_err(|_| PluginError::Runtime("Plugin Fuel ledger was poisoned".into()))?;
        Ok(state.v2_instrument_fuel.get(key).copied().unwrap_or(0))
    }

    #[cfg(feature = "wasmtime")]
    fn observe_v2_memory(
        &self,
        budget_key: &str,
        memory_key: &str,
        reserved_bytes: u64,
        committed_bytes: u64,
        initial: bool,
    ) -> Result<(), PluginError> {
        let mut state = self
            .inner
            .lock()
            .map_err(|_| PluginError::Runtime("Plugin Fuel ledger was poisoned".into()))?;
        if state.usage.diagnostics.is_none() {
            return Ok(());
        }
        if !state.v2_instrument_usage.contains_key(budget_key)
            && state.v2_instrument_usage.len() >= MAX_V2_FUEL_BUDGET_KEYS
        {
            return Err(PluginError::Resource(format!(
                "v2 Instrument diagnostics key limit {MAX_V2_FUEL_BUDGET_KEYS} exceeded"
            )));
        }
        let instance_usage = state
            .v2_instrument_usage
            .entry(budget_key.to_owned())
            .or_insert_with(|| PluginFuelUsage {
                diagnostics: Some(PluginExecutionDiagnostics::new()),
                ..PluginFuelUsage::default()
            });
        let instance_diagnostics = instance_usage
            .diagnostics
            .get_or_insert_with(PluginExecutionDiagnostics::new);
        if initial {
            instance_diagnostics.manifest_reserved_guest_memory_bytes = instance_diagnostics
                .manifest_reserved_guest_memory_bytes
                .checked_add(reserved_bytes)
                .ok_or_else(|| PluginError::Resource("Guest Memory reservation overflow".into()))?;
            let initial_total = instance_diagnostics
                .initial_committed_linear_memory_bytes
                .unwrap_or(0)
                .checked_add(committed_bytes)
                .ok_or_else(|| {
                    PluginError::Resource("Initial Linear Memory total overflow".into())
                })?;
            instance_diagnostics.initial_committed_linear_memory_bytes = Some(initial_total);
        }
        instance_diagnostics.final_linear_memory_bytes = Some(committed_bytes);
        instance_diagnostics.maximum_observed_linear_memory_bytes = Some(
            instance_diagnostics
                .maximum_observed_linear_memory_bytes
                .map_or(committed_bytes, |maximum| maximum.max(committed_bytes)),
        );
        state
            .active_v2_memory
            .insert(memory_key.to_owned(), committed_bytes);
        let aggregate = state
            .active_v2_memory
            .values()
            .try_fold(0_u64, |total, value| {
                total
                    .checked_add(*value)
                    .ok_or_else(|| PluginError::Resource("Aggregate Linear Memory overflow".into()))
            })?;
        let active_total = state
            .active_v2_memory
            .values()
            .try_fold(0_u64, |total, value| {
                total
                    .checked_add(*value)
                    .ok_or_else(|| PluginError::Resource("Linear Memory total overflow".into()))
            })?;
        let reserved_total = state
            .v2_instrument_usage
            .values()
            .filter_map(|usage| usage.diagnostics.as_ref())
            .try_fold(0_u64, |total, usage| {
                total
                    .checked_add(usage.manifest_reserved_guest_memory_bytes)
                    .ok_or_else(|| {
                        PluginError::Resource("Guest Memory reservation overflow".into())
                    })
            })?;
        let initial_total = state
            .v2_instrument_usage
            .values()
            .filter_map(|usage| usage.diagnostics.as_ref())
            .filter_map(|usage| usage.initial_committed_linear_memory_bytes)
            .try_fold(0_u64, |total, value| {
                total.checked_add(value).ok_or_else(|| {
                    PluginError::Resource("Initial Linear Memory total overflow".into())
                })
            })?;
        let maximum_single = state
            .v2_instrument_usage
            .values()
            .filter_map(|usage| usage.diagnostics.as_ref())
            .filter_map(|usage| usage.maximum_observed_linear_memory_bytes)
            .max();
        let histogram_storage_bytes =
            65 * std::mem::size_of::<u64>() as u64 * (state.v2_instrument_usage.len() as u64 + 1);
        let project_diagnostics = state
            .usage
            .diagnostics
            .as_mut()
            .expect("detailed diagnostics presence checked above");
        project_diagnostics.project_peak_aggregate_linear_memory_bytes = project_diagnostics
            .project_peak_aggregate_linear_memory_bytes
            .max(aggregate);
        project_diagnostics.initial_committed_linear_memory_bytes = Some(initial_total);
        project_diagnostics.final_linear_memory_bytes = Some(active_total);
        project_diagnostics.maximum_observed_linear_memory_bytes = maximum_single;
        project_diagnostics.manifest_reserved_guest_memory_bytes = reserved_total;
        project_diagnostics.histogram_storage_bytes = histogram_storage_bytes;
        Ok(())
    }

    #[cfg(feature = "wasmtime")]
    fn release_v2_memory(&self, key: &str) {
        if let Ok(mut state) = self.inner.lock() {
            state.active_v2_memory.remove(key);
            let active_total = state
                .active_v2_memory
                .values()
                .fold(0_u64, |total, value| total.saturating_add(*value));
            if let Some(diagnostics) = &mut state.usage.diagnostics {
                diagnostics.final_linear_memory_bytes = Some(active_total);
            }
        }
    }

    #[cfg(feature = "wasmtime")]
    fn next_v2_instrument_key(&self) -> Result<String, PluginError> {
        let mut state = self
            .inner
            .lock()
            .map_err(|_| PluginError::Runtime("Plugin Fuel ledger was poisoned".into()))?;
        let serial = state.next_unkeyed_v2_instance;
        state.next_unkeyed_v2_instance = serial
            .checked_add(1)
            .ok_or_else(|| PluginError::Resource("v2 Instrument key counter overflow".into()))?;
        Ok(format!("__v2_instance_{serial}"))
    }

    #[cfg(feature = "wasmtime")]
    fn next_v2_memory_key(&self) -> Result<String, PluginError> {
        let mut state = self
            .inner
            .lock()
            .map_err(|_| PluginError::Runtime("Plugin Fuel ledger was poisoned".into()))?;
        let serial = state.next_v2_memory_instance;
        state.next_v2_memory_instance = serial
            .checked_add(1)
            .ok_or_else(|| PluginError::Resource("v2 Memory instance key overflow".into()))?;
        Ok(format!("__v2_memory_{serial}"))
    }

    #[cfg(feature = "wasmtime")]
    fn record_instance(&self, v2_instrument_key: Option<&str>) -> Result<(), PluginError> {
        let mut state = self
            .inner
            .lock()
            .map_err(|_| PluginError::Runtime("Plugin Fuel ledger was poisoned".into()))?;
        state.usage.instance_count = state
            .usage
            .instance_count
            .checked_add(1)
            .ok_or_else(|| PluginError::Resource("Plugin instance counter overflow".into()))?;
        if let Some(key) = v2_instrument_key {
            let detailed = state.usage.diagnostics.is_some();
            let usage = state
                .v2_instrument_usage
                .entry(key.to_owned())
                .or_insert_with(|| PluginFuelUsage {
                    diagnostics: detailed.then(PluginExecutionDiagnostics::new),
                    ..PluginFuelUsage::default()
                });
            usage.instance_count = usage
                .instance_count
                .checked_add(1)
                .ok_or_else(|| PluginError::Resource("Instance count overflow".into()))?;
        }
        Ok(())
    }

    #[cfg(feature = "wasmtime")]
    fn record_timing(&self, stage: &str, nanoseconds: u64) -> Result<(), PluginError> {
        let mut state = self
            .inner
            .lock()
            .map_err(|_| PluginError::Runtime("Plugin Fuel ledger was poisoned".into()))?;
        let counter = match stage {
            "engine" => &mut state.usage.engine_creation_nanoseconds,
            "module" => &mut state.usage.module_compile_nanoseconds,
            _ => &mut state.usage.instance_initialization_nanoseconds,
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
        let mut state = self
            .inner
            .lock()
            .map_err(|_| PluginError::Runtime("Plugin Fuel ledger was poisoned".into()))?;
        match event {
            "hit" => {
                state.usage.module_cache_hits = state.usage.module_cache_hits.saturating_add(1)
            }
            "miss" => {
                state.usage.module_cache_misses = state.usage.module_cache_misses.saturating_add(1)
            }
            "compile" => {
                state.usage.module_compile_count =
                    state.usage.module_compile_count.saturating_add(1)
            }
            "eviction" => {
                state.usage.module_cache_evictions =
                    state.usage.module_cache_evictions.saturating_add(1)
            }
            "state" => {}
            _ => return Err(PluginError::Runtime("invalid Module Cache event".into())),
        }
        state.usage.module_cache_entries = entries as u64;
        state.usage.module_cache_bytes = bytes as u64;
        Ok(())
    }

    #[cfg(feature = "wasmtime")]
    fn record_engine_creation(&self) -> Result<(), PluginError> {
        let mut state = self
            .inner
            .lock()
            .map_err(|_| PluginError::Runtime("Plugin Fuel ledger was poisoned".into()))?;
        state.usage.engine_creation_count = state.usage.engine_creation_count.saturating_add(1);
        Ok(())
    }

    #[cfg(feature = "wasmtime")]
    fn record(
        &self,
        stage: &str,
        fuel: u64,
        v2_instrument_key: Option<&str>,
        process_frames: Option<(u32, u32)>,
        process_elapsed_nanoseconds: u64,
        process_completed: bool,
    ) -> Result<u64, PluginError> {
        let mut state = self
            .inner
            .lock()
            .map_err(|_| PluginError::Runtime("Plugin Fuel ledger was poisoned".into()))?;
        if v2_instrument_key.is_some_and(|key| {
            !state.v2_instrument_fuel.contains_key(key)
                && state.v2_instrument_fuel.len() >= MAX_V2_FUEL_BUDGET_KEYS
        }) {
            return Err(PluginError::Resource(format!(
                "v2 Instrument Fuel key limit {MAX_V2_FUEL_BUDGET_KEYS} exceeded"
            )));
        }
        let mut project_usage = state.usage.clone();
        record_fuel_usage(
            &mut project_usage,
            stage,
            fuel,
            process_frames,
            process_elapsed_nanoseconds,
            process_completed,
        )?;
        let node_usage = if let Some(key) = v2_instrument_key {
            let mut usage = state
                .v2_instrument_usage
                .get(key)
                .cloned()
                .unwrap_or_else(|| PluginFuelUsage {
                    diagnostics: state
                        .usage
                        .diagnostics
                        .as_ref()
                        .map(|_| PluginExecutionDiagnostics::new()),
                    ..PluginFuelUsage::default()
                });
            record_fuel_usage(
                &mut usage,
                stage,
                fuel,
                process_frames,
                process_elapsed_nanoseconds,
                process_completed,
            )?;
            Some((key.to_owned(), usage))
        } else {
            None
        };
        let instrument_total = if let Some(key) = v2_instrument_key {
            Some(
                state
                    .v2_instrument_fuel
                    .get(key)
                    .copied()
                    .unwrap_or(0)
                    .checked_add(fuel)
                    .ok_or_else(|| {
                        PluginError::Resource("v2 Instrument Fuel counter overflow".into())
                    })?,
            )
        } else {
            None
        };
        state.usage = project_usage;
        if let Some((key, usage)) = node_usage {
            state.v2_instrument_usage.insert(key, usage);
        }
        if let (Some(key), Some(value)) = (v2_instrument_key, instrument_total) {
            state.v2_instrument_fuel.insert(key.to_owned(), value);
        }
        Ok(state.usage.total_consumed)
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
        if !valid_id(&p.id) || parameter_value_type_tag(&p.value_type).is_none() {
            return Err(PluginError::Manifest("invalid parameter schema".into()));
        }
        validate_parameter_schema(p).map_err(|error| {
            PluginError::Manifest(format!("invalid parameter schema `{}`: {error}", p.id))
        })?;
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

/// Reads and validates a strict ABI v2 bundle without instantiating or running
/// its Guest. This is separate from `validate_bundle`, which remains Manifest
/// v1-only for compatibility.
pub fn validate_bundle_v2(path: impl AsRef<Path>) -> Result<ValidatedBundleV2, PluginError> {
    let supplied_root = path.as_ref();
    let root_meta = std::fs::symlink_metadata(supplied_root)?;
    if !root_meta.is_dir() || root_meta.file_type().is_symlink() {
        return Err(PluginError::Manifest(
            "v2 bundle path must be a directory, not a symlink".into(),
        ));
    }
    let root = supplied_root.canonicalize()?;
    let manifest_path = root.join("plugin.json");
    let manifest_meta = std::fs::symlink_metadata(&manifest_path)?;
    if !manifest_meta.is_file() || manifest_meta.file_type().is_symlink() {
        return Err(PluginError::Manifest(
            "v2 plugin.json must be a regular file".into(),
        ));
    }
    if manifest_meta.len() > MAX_MANIFEST_BYTES as u64 {
        return Err(PluginError::Resource("v2 manifest exceeds 64 KiB".into()));
    }
    let bytes = read_bounded(&manifest_path, MAX_MANIFEST_BYTES)?;
    let manifest_sha256 = format!("{:x}", Sha256::digest(&bytes));
    let manifest: ManifestV2 =
        serde_json::from_slice(&bytes).map_err(|error| PluginError::Manifest(error.to_string()))?;
    validate_v2_bundle_parts(root, manifest, manifest_sha256)
}

fn validate_v2_bundle_parts(
    root: PathBuf,
    manifest: ManifestV2,
    manifest_sha256: String,
) -> Result<ValidatedBundleV2, PluginError> {
    if manifest.manifest_version != 2 {
        return Err(PluginError::Manifest(
            "unsupported manifest_version for ABI v2 bundle".into(),
        ));
    }
    if manifest.abi_version != functone_plugin_api::v2::ABI_VERSION {
        return Err(PluginError::Manifest(
            "unsupported abi_version for Manifest v2".into(),
        ));
    }
    if !valid_id(&manifest.plugin_id) || !valid_version(&manifest.plugin_version) {
        return Err(PluginError::Manifest(
            "invalid v2 plugin id or version".into(),
        ));
    }
    if manifest.module.is_empty() {
        return Err(PluginError::Manifest("v2 module path is empty".into()));
    }
    let rel = Path::new(&manifest.module);
    if rel
        .components()
        .any(|component| !matches!(component, Component::Normal(_)))
    {
        return Err(PluginError::Manifest(
            "v2 module must be a safe bundle-relative path".into(),
        ));
    }
    if manifest.sha256.len() != 64 || !manifest.sha256.bytes().all(|byte| byte.is_ascii_hexdigit())
    {
        return Err(PluginError::Manifest(
            "v2 module sha256 must be 64 hex digits".into(),
        ));
    }
    if manifest.parameters.len() > MAX_PLUGIN_PARAMETERS {
        return Err(PluginError::Resource(
            "v2 Manifest declares more than 64 Parameters".into(),
        ));
    }
    check_unique_ids(
        manifest
            .audio
            .inputs
            .iter()
            .map(|port| port.id.as_str())
            .chain(manifest.audio.outputs.iter().map(|port| port.id.as_str())),
        "v2 port",
    )?;
    check_unique_ids(
        manifest
            .parameters
            .iter()
            .map(|parameter| parameter.id.as_str()),
        "v2 parameter",
    )?;
    check_unique_ids(manifest.events.iter().map(String::as_str), "v2 event")?;
    check_unique_ids(manifest.queries.iter().map(String::as_str), "v2 query")?;
    const EVENT_NAMES: &[&str] = &[
        "note_on",
        "note_off",
        "strike",
        "choke",
        "pedal",
        "control_change",
        "parameter_change",
        "all_notes_off",
        "reset",
    ];
    const QUERY_NAMES: &[&str] = &["state_query", "latency_query", "tail_query"];
    if manifest
        .events
        .iter()
        .any(|event| !EVENT_NAMES.contains(&event.as_str()))
        || manifest
            .queries
            .iter()
            .any(|query| !QUERY_NAMES.contains(&query.as_str()))
    {
        return Err(PluginError::Manifest(
            "v2 Manifest declares an unknown event or query capability".into(),
        ));
    }
    for port in manifest.audio.inputs.iter().chain(&manifest.audio.outputs) {
        if !valid_id(&port.id)
            || !matches!(
                (port.channel_count, port.channel_layout.as_str()),
                (1, "mono") | (2, "stereo_lr")
            )
            || port.sample_format != "q4_28_planar_i32_le"
        {
            return Err(PluginError::Manifest("invalid v2 audio port schema".into()));
        }
    }
    for parameter in &manifest.parameters {
        if !valid_id(&parameter.id) || parameter_value_type_tag(&parameter.value_type).is_none() {
            return Err(PluginError::Manifest("invalid v2 parameter schema".into()));
        }
        validate_parameter_schema(parameter).map_err(|error| {
            PluginError::Manifest(format!(
                "invalid v2 parameter schema `{}`: {error}",
                parameter.id
            ))
        })?;
    }
    let resource = manifest.resources;
    if resource.guest_memory_bytes == 0
        || resource.guest_memory_bytes > MAX_V2_INSTANCE_MEMORY_BYTES
        || resource.max_block_frames == 0
        || resource.max_block_frames > functone_plugin_api::v2::MAX_FRAMES
        || resource.max_events_per_block == 0
        || resource.max_events_per_block > functone_plugin_api::v2::MAX_EVENTS
        || resource.max_assets_bytes > functone_plugin_api::v2::MAX_ASSET_BYTES
    {
        return Err(PluginError::Resource(
            "v2 Manifest resource requirements exceed Host limits".into(),
        ));
    }
    let module_path = root.join(rel);
    let module_meta = std::fs::symlink_metadata(&module_path)?;
    if !module_meta.is_file() || module_meta.file_type().is_symlink() {
        return Err(PluginError::Manifest(
            "v2 module must be a regular bundle file, not a symlink".into(),
        ));
    }
    let resolved = module_path.canonicalize()?;
    if !resolved.starts_with(&root) {
        return Err(PluginError::Manifest(
            "v2 module resolves outside bundle root".into(),
        ));
    }
    let metadata = std::fs::metadata(&resolved)?;
    if !metadata.is_file() || metadata.len() > MAX_MODULE_BYTES as u64 {
        return Err(PluginError::Resource(
            "v2 module must be a regular file no larger than 32 MiB".into(),
        ));
    }
    let module_bytes = read_bounded(&resolved, MAX_MODULE_BYTES)?;
    let module_sha256 = format!("{:x}", Sha256::digest(&module_bytes));
    if !module_sha256.eq_ignore_ascii_case(&manifest.sha256) {
        return Err(PluginError::Manifest("v2 module SHA-256 mismatch".into()));
    }
    Ok(ValidatedBundleV2 {
        root,
        manifest,
        manifest_sha256,
        module_bytes,
        module_sha256,
    })
}

/// Validates an ABI v2 bundle using the strict Manifest v3 static-data schema.
/// The Create wire contract remains ABI v2 request version 1.
pub fn validate_bundle_v3(path: impl AsRef<Path>) -> Result<ValidatedBundleV3, PluginError> {
    let supplied_root = path.as_ref();
    let root_meta = std::fs::symlink_metadata(supplied_root)?;
    if !root_meta.is_dir() || root_meta.file_type().is_symlink() {
        return Err(PluginError::Manifest(
            "v3 bundle path must be a directory, not a symlink".into(),
        ));
    }
    let root = supplied_root.canonicalize()?;
    let manifest_path = root.join("plugin.json");
    let manifest_meta = std::fs::symlink_metadata(&manifest_path)?;
    if !manifest_meta.is_file() || manifest_meta.file_type().is_symlink() {
        return Err(PluginError::Manifest(
            "v3 plugin.json must be a regular file".into(),
        ));
    }
    if manifest_meta.len() > MAX_MANIFEST_BYTES as u64 {
        return Err(PluginError::Resource("v3 manifest exceeds 64 KiB".into()));
    }
    let bytes = read_bounded(&manifest_path, MAX_MANIFEST_BYTES)?;
    let manifest_sha256 = format!("{:x}", Sha256::digest(&bytes));
    let manifest: ManifestV3 =
        serde_json::from_slice(&bytes).map_err(|error| PluginError::Manifest(error.to_string()))?;
    if manifest.manifest_version != 3 {
        return Err(PluginError::Manifest(
            "unsupported manifest_version for ABI v2 bundle".into(),
        ));
    }
    if manifest.abi_version != functone_plugin_api::v2::ABI_VERSION {
        return Err(PluginError::Manifest(
            "unsupported abi_version for Manifest v3".into(),
        ));
    }
    validate_static_data_declarations_v3(&manifest)?;
    for declaration in &manifest.data_assets {
        if declaration
            .bundle_file
            .as_deref()
            .is_some_and(|path| path == "plugin.json" || path == manifest.module)
        {
            return Err(PluginError::Manifest(format!(
                "v3 data asset `{}` bundle_file must be distinct from plugin.json and the Module",
                declaration.id
            )));
        }
    }
    let common = ManifestV2 {
        manifest_version: 2,
        plugin_id: manifest.plugin_id.clone(),
        plugin_version: manifest.plugin_version.clone(),
        abi_version: manifest.abi_version,
        module: manifest.module.clone(),
        sha256: manifest.sha256.clone(),
        kind: manifest.kind,
        events: manifest.events.clone(),
        audio: manifest.audio.clone(),
        parameters: manifest.parameters.clone(),
        queries: manifest.queries.clone(),
        resources: manifest.resources,
    };
    let validated = validate_v2_bundle_parts(root, common, manifest_sha256.clone())?;
    Ok(ValidatedBundleV3 {
        root: validated.root.clone(),
        manifest,
        manifest_sha256,
        module_sha256: validated.module_sha256.clone(),
        abi_v2_bundle: validated,
    })
}

fn validate_static_data_declarations_v3(manifest: &ManifestV3) -> Result<(), PluginError> {
    if manifest.data_assets.len() > MAX_V2_ASSET_COUNT {
        return Err(PluginError::Resource(format!(
            "v3 Manifest declares more than {MAX_V2_ASSET_COUNT} data assets"
        )));
    }
    check_unique_ids(
        manifest.data_assets.iter().map(|asset| asset.id.as_str()),
        "v3 data id",
    )?;
    let mut names = std::collections::BTreeSet::new();
    for asset in &manifest.data_assets {
        if !names.insert(asset.name.as_str()) {
            return Err(PluginError::Manifest(format!(
                "duplicate v3 data name `{}`",
                asset.name
            )));
        }
    }
    let mut declared_max_bytes = 0_u32;
    for asset in &manifest.data_assets {
        if !valid_id(&asset.id)
            || !valid_data_name(&asset.name)
            || asset.kind == 0
            || asset.media_type.len() > 127
            || !valid_media_type(&asset.media_type)
            || !valid_id(&asset.format)
            || asset.format_version == 0
        {
            return Err(PluginError::Manifest(format!(
                "invalid v3 static data declaration `{}`",
                asset.id
            )));
        }
        if let Some(path) = &asset.bundle_file {
            validate_bundle_data_path(path).map_err(|error| {
                PluginError::Manifest(format!(
                    "v3 data asset `{}` has invalid bundle_file: {error}",
                    asset.id
                ))
            })?;
            if asset.sha256.is_none() {
                return Err(PluginError::Manifest(format!(
                    "v3 data asset `{}` bundle_file requires a SHA-256 pin",
                    asset.id
                )));
            }
        }
        if let Some(hash) = &asset.sha256 {
            if hash.len() != 64 || !hash.bytes().all(|byte| byte.is_ascii_hexdigit()) {
                return Err(PluginError::Manifest(format!(
                    "v3 data asset `{}` sha256 must be 64 hex digits",
                    asset.id
                )));
            }
        }
        declared_max_bytes = declared_max_bytes
            .checked_add(asset.max_bytes)
            .ok_or_else(|| PluginError::Resource("v3 declared data byte sum overflow".into()))?;
    }
    if declared_max_bytes > manifest.resources.max_assets_bytes {
        return Err(PluginError::Resource(format!(
            "v3 data declaration maxima total {declared_max_bytes} bytes, exceeding resources.max_assets_bytes {}",
            manifest.resources.max_assets_bytes
        )));
    }
    Ok(())
}

fn validate_bundle_data_path(path: &str) -> Result<(), String> {
    if path.is_empty() || path.len() > 4096 || path.contains('\\') || path.contains('\0') {
        return Err("must be a nonempty portable relative path under 4096 bytes".into());
    }
    if Path::new(path).is_absolute()
        || Path::new(path)
            .components()
            .any(|part| !matches!(part, Component::Normal(_)))
        || path
            .split('/')
            .any(|part| part.is_empty() || part == "." || part == ".." || part.contains(':'))
    {
        return Err("must contain only normal relative path components".into());
    }
    Ok(())
}

fn valid_media_type(value: &str) -> bool {
    let Some((kind, subtype)) = value.split_once('/') else {
        return false;
    };
    !kind.is_empty()
        && !subtype.is_empty()
        && !subtype.contains('/')
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"!#$&^_.+-/".contains(&byte))
}

fn valid_data_name(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value.trim() == value
        && !value.chars().any(char::is_control)
}

/// Checks the complete Host-provided Create Asset set against Manifest v3.
/// The byte digest is calculated by the Host and compared before Guest Create.
pub fn validate_create_assets_v3(
    bundle: &ValidatedBundleV3,
    assets: &[InstrumentAssetV2],
) -> Result<(), PluginError> {
    if assets.len() > MAX_V2_ASSET_COUNT {
        return Err(PluginError::Resource(format!(
            "v3 Create Asset count exceeds {MAX_V2_ASSET_COUNT}"
        )));
    }
    let mut supplied = std::collections::BTreeMap::new();
    let mut total = 0_u32;
    for asset in assets {
        if !valid_id(&asset.id) || supplied.insert(asset.id.as_str(), asset).is_some() {
            return Err(PluginError::Manifest(
                "v3 Create Asset IDs must be unique safe identifiers".into(),
            ));
        }
        total =
            total
                .checked_add(u32::try_from(asset.bytes.len()).map_err(|_| {
                    PluginError::Resource("v3 Create Asset exceeds u32 bytes".into())
                })?)
                .ok_or_else(|| PluginError::Resource("v3 Create Asset byte sum overflow".into()))?;
    }
    if total > bundle.manifest.resources.max_assets_bytes
        || total > functone_plugin_api::v2::MAX_ASSET_BYTES
    {
        return Err(PluginError::Resource(
            "v3 Create Asset bytes exceed Manifest/Host limit".into(),
        ));
    }
    for asset in &bundle.manifest.data_assets {
        match supplied.get(asset.id.as_str()) {
            None if asset.required => {
                return Err(PluginError::Manifest(format!(
                    "missing required data asset `{}`",
                    asset.id
                )));
            }
            None => {}
            Some(provided) => {
                if provided.kind != asset.kind {
                    return Err(PluginError::Manifest(format!(
                        "data asset `{}` has kind {}, expected {}",
                        asset.id, provided.kind, asset.kind
                    )));
                }
                if provided.bytes.len() > asset.max_bytes as usize {
                    return Err(PluginError::Resource(format!(
                        "data asset `{}` is {} bytes, exceeding declared maximum {}",
                        asset.id,
                        provided.bytes.len(),
                        asset.max_bytes
                    )));
                }
                if let Some(expected) = &asset.sha256 {
                    let actual = format!("{:x}", Sha256::digest(&provided.bytes));
                    if !actual.eq_ignore_ascii_case(expected) {
                        return Err(PluginError::Manifest(format!(
                            "data asset `{}` SHA-256 mismatch",
                            asset.id
                        )));
                    }
                }
            }
        }
    }
    if let Some(extra) = supplied.keys().find(|id| {
        !bundle
            .manifest
            .data_assets
            .iter()
            .any(|item| item.id == **id)
    }) {
        return Err(PluginError::Manifest(format!(
            "undeclared Create data asset `{extra}`"
        )));
    }
    Ok(())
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

    if let Some(allowed_values) = &schema.allowed_values {
        if allowed_values.is_empty() {
            return Err("allowed_values must not be empty".into());
        }
        if allowed_values.len() > MAX_PLUGIN_PARAMETER_ALLOWED_VALUES {
            return Err(format!(
                "allowed_values exceeds the {}-value limit",
                MAX_PLUGIN_PARAMETER_ALLOWED_VALUES
            ));
        }
        let mut parsed = Vec::with_capacity(allowed_values.len());
        for raw in allowed_values {
            let value = json_parameter_value(schema, raw).map_err(|_| {
                format!(
                    "allowed_values entries must have the exact {} type",
                    schema.value_type
                )
            })?;
            validate_parameter_constraints(schema, &value)
                .map_err(|error| format!("allowed_values entry is invalid: {error}"))?;
            if parsed.iter().any(|existing| existing == &value) {
                return Err("allowed_values must not contain duplicate values".into());
            }
            parsed.push(value);
        }
    }
    if let Some(default) = &schema.default {
        let value = json_parameter_value(schema, default)?;
        validate_parameter_value(schema, &value)?;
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

fn validate_parameter_constraints(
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

/// Validates a typed value against the Manifest schema before any Guest Create
/// call. The value is never coerced between JSON/Parameter types.
pub fn validate_parameter_value(
    schema: &ParameterSchema,
    value: &PluginParameterValue,
) -> Result<(), String> {
    if let Err(error) = validate_parameter_constraints(schema, value) {
        if schema.allowed_values.is_some() {
            return Err(format_allowed_value_error(schema, value, &error));
        }
        return Err(error);
    }
    let Some(allowed_values) = &schema.allowed_values else {
        return Ok(());
    };
    let is_allowed = allowed_values
        .iter()
        .any(|raw| json_parameter_value(schema, raw).is_ok_and(|candidate| &candidate == value));
    if is_allowed {
        return Ok(());
    }
    Err(format_allowed_value_error(
        schema,
        value,
        "value is not in the declared finite domain",
    ))
}

fn format_allowed_value_error(
    schema: &ParameterSchema,
    value: &PluginParameterValue,
    reason: &str,
) -> String {
    let specified = parameter_value_display(value);
    let allowed_values = schema.allowed_values.as_deref().unwrap_or_default();
    format!(
        "invalid parameter `{}`: {}; allowed values: {} ({reason})",
        schema.id,
        specified,
        serde_json::to_string(allowed_values).unwrap_or_else(|_| "[]".into())
    )
}

fn parameter_value_display(value: &PluginParameterValue) -> String {
    match value {
        PluginParameterValue::F64(number) if !number.is_finite() => return number.to_string(),
        _ => {}
    }
    let specified = parameter_value_json(value);
    serde_json::to_string(&specified).unwrap_or_else(|_| "<value>".into())
}

fn parameter_value_json(value: &PluginParameterValue) -> serde_json::Value {
    match value {
        PluginParameterValue::F64(value) => serde_json::Number::from_f64(*value)
            .map(serde_json::Value::Number)
            .unwrap_or(serde_json::Value::Null),
        PluginParameterValue::I64(value) => (*value).into(),
        PluginParameterValue::Bool(value) => (*value).into(),
        PluginParameterValue::String(value) => value.clone().into(),
    }
}

/// Validates a complete supplied static parameter set against either Manifest
/// version. Defaults are applied by the Guest Create resolver; this check
/// rejects unknown IDs, missing required values without defaults, and invalid
/// provided values without executing Guest DSP.
pub fn validate_parameter_set(
    schemas: &[ParameterSchema],
    supplied: &PluginParameterSet,
) -> Result<(), String> {
    if schemas.len() > MAX_PLUGIN_PARAMETERS {
        return Err("Manifest declares more than 64 parameters".into());
    }
    for id in supplied.keys() {
        if !schemas.iter().any(|schema| schema.id == *id) {
            return Err(format!("unknown Plugin Parameter `{id}`"));
        }
    }
    for schema in schemas {
        match supplied.get(&schema.id) {
            Some(value) => validate_parameter_value(schema, value)?,
            None if schema.required && schema.default.is_none() => {
                return Err(format!("missing required `{}`", schema.id));
            }
            None => {}
        }
    }
    Ok(())
}

#[cfg(test)]
mod parameter_schema_tests {
    use super::*;

    fn schema(json: &str) -> Result<ParameterSchema, serde_json::Error> {
        serde_json::from_str(json)
    }

    #[test]
    fn allowed_values_accept_all_parameter_types_without_coercion() {
        let cases = [
            (
                r#"{"id":"preset","value_type":"string","required":false,"allowed_values":["kit","maple"],"default":"kit"}"#,
                PluginParameterValue::String("maple".into()),
            ),
            (
                r#"{"id":"count","value_type":"i64","required":false,"minimum":1,"maximum":4,"allowed_values":[1,2,4],"default":2}"#,
                PluginParameterValue::I64(4),
            ),
            (
                r#"{"id":"gain","value_type":"f64","required":false,"minimum":0.0,"maximum":1.0,"allowed_values":[0.25,0.5],"default":0.5}"#,
                PluginParameterValue::F64(0.25),
            ),
            (
                r#"{"id":"enabled","value_type":"bool","required":false,"allowed_values":[true,false],"default":true}"#,
                PluginParameterValue::Bool(false),
            ),
        ];
        for (json, value) in cases {
            let schema = schema(json).unwrap();
            validate_parameter_schema(&schema).unwrap();
            validate_parameter_value(&schema, &value).unwrap();
        }
    }

    #[test]
    fn allowed_values_reject_malformed_domains_and_inconsistent_defaults() {
        for json in [
            r#"{"id":"p","value_type":"string","required":false,"allowed_values":[]}"#,
            r#"{"id":"p","value_type":"string","required":false,"allowed_values":null}"#,
            r#"{"id":"p","value_type":"string","required":false,"allowed_values":[null]}"#,
            r#"{"id":"p","value_type":"string","required":false,"allowed_values":["x",1]}"#,
            r#"{"id":"p","value_type":"string","required":false,"allowed_values":["x","x"]}"#,
            r#"{"id":"p","value_type":"f64","required":false,"allowed_values":[1e999]}"#,
            r#"{"id":"p","value_type":"i64","required":false,"allowed_values":[1],"default":2}"#,
            r#"{"id":"p","value_type":"i64","required":false,"minimum":2,"allowed_values":[1]}"#,
            r#"{"id":"p","value_type":"i64","required":false,"maximum":1,"allowed_values":[2]}"#,
            r#"{"id":"p","value_type":"string","required":false,"max_length":2,"allowed_values":["long"]}"#,
            r#"{"id":"p","value_type":"string","required":false,"allowed_values":["x"],"extra":true}"#,
        ] {
            if let Ok(parsed) = schema(json) {
                assert!(validate_parameter_schema(&parsed).is_err(), "{json}");
            }
        }
    }

    #[test]
    fn allowed_values_are_bounded_and_runtime_error_is_actionable() {
        let values = (0..=MAX_PLUGIN_PARAMETER_ALLOWED_VALUES)
            .map(|value| value.to_string())
            .collect::<Vec<_>>()
            .join(",");
        let too_many = schema(&format!(
            "{{\"id\":\"preset\",\"value_type\":\"i64\",\"required\":false,\"allowed_values\":[{values}]}}"
        ))
        .unwrap();
        assert!(validate_parameter_schema(&too_many).is_err());

        let schema = schema(
            r#"{"id":"preset","value_type":"string","required":false,"allowed_values":["kit","maple"]}"#,
        )
        .unwrap();
        let error = validate_parameter_value(&schema, &PluginParameterValue::String("jazz".into()))
            .unwrap_err();
        assert!(error.contains("preset"));
        assert!(error.contains("\"jazz\""));
        assert!(error.contains("[\"kit\",\"maple\"]"));
        assert!(validate_parameter_value(&schema, &PluginParameterValue::I64(1)).is_err());
    }

    #[test]
    fn absent_allowed_values_omits_serialized_field() {
        let schema =
            schema(r#"{"id":"gain","value_type":"f64","required":false,"default":0.5}"#).unwrap();
        assert!(validate_parameter_schema(&schema).is_ok());
        assert!(
            serde_json::to_value(schema)
                .unwrap()
                .get("allowed_values")
                .is_none()
        );
    }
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
        v2_process_fuel_per_frame: Option<u64>,
        ledger: PluginFuelLedger,
        note_consumed: u64,
        local_usage: PluginFuelUsage,
        v2_instrument_key: Option<String>,
        v2_memory_key: Option<String>,
        process_block_start_frame: Option<u64>,
        process_block_frame_count: Option<u32>,
        process_channel_count: u32,
        plugin_id: String,
        plugin_version: String,
        voice_start_frame: u64,
        frequency_hz: f64,
        memory_reserved_bytes: Option<u64>,
    }

    impl FuelState {
        fn effective_call_ceiling(
            &self,
            stage: &str,
            frames: Option<u32>,
        ) -> Result<u64, PluginError> {
            if stage == "process" {
                if let (Some(coefficient), Some(frames)) = (self.v2_process_fuel_per_frame, frames)
                {
                    let frame_allowance =
                        u64::from(frames).checked_mul(coefficient).ok_or_else(|| {
                            PluginError::Resource("Process Fuel budget overflow".into())
                        })?;
                    return self
                        .policy
                        .per_call
                        .checked_add(frame_allowance)
                        .map(|budget| budget.min(MAX_FUEL_PER_CALL))
                        .ok_or_else(|| {
                            PluginError::Resource("Process Fuel budget overflow".into())
                        });
                }
            }
            Ok(self.policy.per_call)
        }

        fn available(&self, stage: &str, frames: Option<u32>) -> Result<u64, PluginError> {
            let project = self.ledger.snapshot().total_consumed;
            Ok(self
                .effective_call_ceiling(stage, frames)?
                .min(self.policy.per_note.saturating_sub(self.note_consumed))
                .min(self.policy.per_project.saturating_sub(project)))
        }

        fn record(
            &mut self,
            stage: &str,
            fuel: u64,
            process_frames: Option<u32>,
            process_elapsed_nanoseconds: u64,
            process_completed: bool,
        ) -> Result<u64, PluginError> {
            let next_note_consumed = self
                .note_consumed
                .checked_add(fuel)
                .ok_or_else(|| PluginError::Resource("Note Fuel counter overflow".into()))?;
            let mut next_local_usage = self.local_usage.clone();
            record_fuel_usage(
                &mut next_local_usage,
                stage,
                fuel,
                process_frames.map(|frames| (frames, self.process_channel_count)),
                process_elapsed_nanoseconds,
                process_completed,
            )?;
            let total = self.ledger.record(
                stage,
                fuel,
                self.v2_instrument_key.as_deref(),
                process_frames.map(|frames| (frames, self.process_channel_count)),
                process_elapsed_nanoseconds,
                process_completed,
            )?;
            self.note_consumed = next_note_consumed;
            self.local_usage = next_local_usage;
            Ok(total)
        }

        fn diagnostic(
            &self,
            stage: &str,
            available_fuel_for_call: u64,
            consumed_fuel: u64,
            frame_count: Option<u32>,
            budget_kind: &str,
            effective_fuel_per_call: u64,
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
                frame_count: frame_count.or(self.process_block_frame_count),
                voice_start_frame: self.voice_start_frame,
                frequency_hz: self.frequency_hz,
                remediation: if budget_kind == "per_call"
                    && effective_fuel_per_call == MAX_FUEL_PER_CALL
                {
                    "the per-call hard ceiling was reached; a smaller --plugin-block-frames value may reduce per-call work (and lowers the effective budget under the block-aware default), but success is not guaranteed. A larger per-call value is not accepted".into()
                } else if self.v2_instrument_key.is_some()
                    && self.v2_process_fuel_per_frame.is_some()
                    && stage == "process"
                {
                    "the block-aware Process budget is finite; a smaller --plugin-block-frames value may reduce the call budget and per-call work, but success is not guaranteed. An explicit --plugin-fuel-per-call uses a fixed budget".into()
                } else {
                    "raise the explicit --plugin-fuel-per-call and, if needed, --plugin-fuel-per-note or --plugin-fuel-total only within documented safety ceilings".into()
                },
                effective_fuel_per_call: self
                    .v2_instrument_key
                    .as_ref()
                    .map(|_| effective_fuel_per_call),
                policy_mode: self.v2_instrument_key.as_ref().map(|_| {
                    if self.v2_process_fuel_per_frame.is_some() {
                        "block_aware_default".to_owned()
                    } else {
                        "explicit_fixed".to_owned()
                    }
                }),
                explicit_per_call_override: self
                    .v2_instrument_key
                    .as_ref()
                    .map(|_| self.v2_process_fuel_per_frame.is_none()),
                process_fuel_per_frame: self
                    .v2_instrument_key
                    .as_ref()
                    .and(self.v2_process_fuel_per_frame),
                budget_kind: self
                    .v2_instrument_key
                    .as_ref()
                    .map(|_| budget_kind.to_owned()),
                instance_fuel_consumed: self.v2_instrument_key.as_ref().map(|_| self.note_consumed),
                instance_fuel_limit: self
                    .v2_instrument_key
                    .as_ref()
                    .map(|_| self.policy.per_note),
                node_id: None,
                process_block_start_frame: self.process_block_start_frame,
                guest_call_location: self.v2_instrument_key.as_ref().map(|_| stage.to_owned()),
            }
        }

        fn limiting_budget_kind(
            &self,
            stage: &str,
            frames: Option<u32>,
        ) -> Result<&'static str, PluginError> {
            let call_limit = self.effective_call_ceiling(stage, frames)?;
            let project_remaining = self
                .policy
                .per_project
                .saturating_sub(self.ledger.snapshot().total_consumed);
            let instance_remaining = self.policy.per_note.saturating_sub(self.note_consumed);
            // Stable tie order: per-call, then per-Instrument, then Project.
            if call_limit <= instance_remaining && call_limit <= project_remaining {
                Ok("per_call")
            } else if instance_remaining <= project_remaining {
                Ok("per_instrument")
            } else {
                Ok("per_project")
            }
        }
    }

    struct State {
        limits: StoreLimits,
        fuel: FuelState,
        memory: Option<Memory>,
    }

    impl Drop for State {
        fn drop(&mut self) {
            if let Some(key) = self.fuel.v2_memory_key.as_deref() {
                self.fuel.ledger.release_v2_memory(key);
            }
        }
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
        v2_resources: std::sync::Mutex<InstrumentProjectUsageV2>,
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
                "functone-host-{};wasmtime-31.0.0;consume-fuel=true;simd=wasmtime-default;target={}-{};imports=none;memory-limit={}",
                env!("CARGO_PKG_VERSION"),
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
                    v2_resources: std::sync::Mutex::new(InstrumentProjectUsageV2::default()),
                }),
            })
        }

        fn module(&self, bundle: &ValidatedBundle) -> Result<std::sync::Arc<Module>, PluginError> {
            if bundle.manifest.abi_version != ABI_VERSION_V1 {
                return Err(PluginError::Module("guest ABI version mismatch".into()));
            }
            self.module_for(
                &bundle.module_bytes,
                &bundle.module_sha256,
                &bundle.manifest.sha256,
                bundle.manifest_sha256.as_str(),
                bundle.manifest.abi_version,
            )
        }

        fn module_v2(
            &self,
            bundle: &ValidatedBundleV2,
        ) -> Result<std::sync::Arc<Module>, PluginError> {
            if bundle.manifest.abi_version != functone_plugin_api::v2::ABI_VERSION
                || bundle.manifest.manifest_version != 2
            {
                return Err(PluginError::Module(
                    "guest ABI/Manifest v2 version mismatch".into(),
                ));
            }
            self.module_for(
                &bundle.module_bytes,
                &bundle.module_sha256,
                &bundle.manifest.sha256,
                bundle.manifest_sha256.as_str(),
                bundle.manifest.abi_version,
            )
        }

        fn module_for(
            &self,
            module_bytes: &[u8],
            module_sha256: &str,
            manifest_module_sha256: &str,
            manifest_sha256: &str,
            abi_version: u32,
        ) -> Result<std::sync::Arc<Module>, PluginError> {
            let actual_hash = format!("{:x}", Sha256::digest(module_bytes));
            if !actual_hash.eq_ignore_ascii_case(module_sha256)
                || !actual_hash.eq_ignore_ascii_case(manifest_module_sha256)
            {
                return Err(PluginError::Module(
                    "verified Module hash changed before runtime use".into(),
                ));
            }
            let key = ModuleCacheKey {
                module_sha256: actual_hash,
                manifest_sha256: manifest_sha256.to_ascii_lowercase(),
                abi_version,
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
            let module = Module::new(&self.inner.engine, module_bytes)
                .map_err(|error| PluginError::Module(error.to_string()))?;
            self.inner.ledger.record_timing(
                "module",
                started.elapsed().as_nanos().min(u64::MAX as u128) as u64,
            )?;
            if module.imports().next().is_some() {
                return Err(PluginError::Module("plugin imports are forbidden".into()));
            }
            if abi_version == ABI_VERSION_V1 {
                check_wasm_exports(&module)?;
            } else if abi_version == functone_plugin_api::v2::ABI_VERSION {
                check_wasm_exports_v2(&module)?;
            } else {
                return Err(PluginError::Module("unsupported guest ABI version".into()));
            }
            let module = std::sync::Arc::new(module);
            let wasm_bytes = module_bytes.len();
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

        pub fn validate_module_structure_v2(
            &self,
            bundle: &ValidatedBundleV2,
        ) -> Result<(), PluginError> {
            self.module_v2(bundle).map(|_| ())
        }

        pub fn instrument_usage_v2(&self) -> InstrumentProjectUsageV2 {
            self.inner
                .v2_resources
                .lock()
                .map(|usage| usage.clone())
                .unwrap_or_default()
        }

        pub fn instantiate_instrument_v2(
            &self,
            bundle: &ValidatedBundleV2,
            config: InstrumentCreateConfigV2,
            policy: InstrumentFuelPolicyV2,
        ) -> Result<InstrumentInstanceV2, PluginError> {
            InstrumentInstanceV2::new(
                self,
                bundle,
                config,
                AudioChannelLayoutV2::Mono,
                policy,
                None,
            )
        }

        /// Instantiates a Manifest v3 Instrument through the unchanged ABI v2
        /// Create record after validating its static Asset set.
        pub fn instantiate_instrument_v3(
            &self,
            bundle: &ValidatedBundleV3,
            config: InstrumentCreateConfigV2,
            policy: InstrumentFuelPolicyV2,
        ) -> Result<InstrumentInstanceV2, PluginError> {
            validate_create_assets_v3(bundle, &config.assets)?;
            self.instantiate_instrument_v2(bundle.abi_v2_view(), config, policy)
        }

        pub fn instantiate_instrument_v3_with_layout(
            &self,
            bundle: &ValidatedBundleV3,
            config: InstrumentCreateConfigV2,
            layout: AudioChannelLayoutV2,
            policy: InstrumentFuelPolicyV2,
        ) -> Result<InstrumentInstanceV2, PluginError> {
            validate_create_assets_v3(bundle, &config.assets)?;
            self.instantiate_instrument_v2_with_layout(bundle.abi_v2_view(), config, layout, policy)
        }

        pub fn instantiate_instrument_v3_with_layout_and_budget_key(
            &self,
            bundle: &ValidatedBundleV3,
            config: InstrumentCreateConfigV2,
            layout: AudioChannelLayoutV2,
            policy: InstrumentFuelPolicyV2,
            budget_key: &str,
        ) -> Result<InstrumentInstanceV2, PluginError> {
            validate_create_assets_v3(bundle, &config.assets)?;
            self.instantiate_instrument_v2_with_layout_and_budget_key(
                bundle.abi_v2_view(),
                config,
                layout,
                policy,
                budget_key,
            )
        }

        /// Instantiates an inputless v2 Instrument using the requested planar
        /// Q4.28 output layout. The existing Mono method remains unchanged.
        pub fn instantiate_instrument_v2_with_layout(
            &self,
            bundle: &ValidatedBundleV2,
            config: InstrumentCreateConfigV2,
            layout: AudioChannelLayoutV2,
            policy: InstrumentFuelPolicyV2,
        ) -> Result<InstrumentInstanceV2, PluginError> {
            InstrumentInstanceV2::new(self, bundle, config, layout, policy, None)
        }

        /// Instantiate with a stable Host-side Fuel identity. Project v2 uses
        /// the Node ID so a destroy/re-create cannot replenish its budget.
        pub fn instantiate_instrument_v2_with_budget_key(
            &self,
            bundle: &ValidatedBundleV2,
            config: InstrumentCreateConfigV2,
            policy: InstrumentFuelPolicyV2,
            budget_key: &str,
        ) -> Result<InstrumentInstanceV2, PluginError> {
            InstrumentInstanceV2::new(
                self,
                bundle,
                config,
                AudioChannelLayoutV2::Mono,
                policy,
                Some(budget_key),
            )
        }

        pub fn instantiate_instrument_v2_with_layout_and_budget_key(
            &self,
            bundle: &ValidatedBundleV2,
            config: InstrumentCreateConfigV2,
            layout: AudioChannelLayoutV2,
            policy: InstrumentFuelPolicyV2,
            budget_key: &str,
        ) -> Result<InstrumentInstanceV2, PluginError> {
            InstrumentInstanceV2::new(self, bundle, config, layout, policy, Some(budget_key))
        }

        /// Instantiates an ABI v2 Effect or Resonator with one Mono Q4.28 input
        /// and one Mono Q4.28 output. The same Engine, Module cache, Store
        /// limits, Fuel ledger, and aggregate Instance accounting are used as
        /// for Instruments.
        pub fn instantiate_audio_v2(
            &self,
            bundle: &ValidatedBundleV2,
            config: InstrumentCreateConfigV2,
            policy: InstrumentFuelPolicyV2,
        ) -> Result<InstrumentInstanceV2, PluginError> {
            InstrumentInstanceV2::new_audio(
                self,
                bundle,
                config,
                AudioChannelLayoutV2::Mono,
                policy,
                None,
            )
        }

        /// Instantiates a Manifest v3 Effect/Resonator after declaration
        /// checks, reusing the ABI v2 Runtime and Create wire record.
        pub fn instantiate_audio_v3(
            &self,
            bundle: &ValidatedBundleV3,
            config: InstrumentCreateConfigV2,
            policy: InstrumentFuelPolicyV2,
        ) -> Result<InstrumentInstanceV2, PluginError> {
            validate_create_assets_v3(bundle, &config.assets)?;
            self.instantiate_audio_v2(bundle.abi_v2_view(), config, policy)
        }

        pub fn instantiate_audio_v3_with_layout(
            &self,
            bundle: &ValidatedBundleV3,
            config: InstrumentCreateConfigV2,
            layout: AudioChannelLayoutV2,
            policy: InstrumentFuelPolicyV2,
        ) -> Result<InstrumentInstanceV2, PluginError> {
            validate_create_assets_v3(bundle, &config.assets)?;
            self.instantiate_audio_v2_with_layout(bundle.abi_v2_view(), config, layout, policy)
        }

        pub fn instantiate_audio_v3_with_layout_and_budget_key(
            &self,
            bundle: &ValidatedBundleV3,
            config: InstrumentCreateConfigV2,
            layout: AudioChannelLayoutV2,
            policy: InstrumentFuelPolicyV2,
            budget_key: &str,
        ) -> Result<InstrumentInstanceV2, PluginError> {
            validate_create_assets_v3(bundle, &config.assets)?;
            self.instantiate_audio_v2_with_layout_and_budget_key(
                bundle.abi_v2_view(),
                config,
                layout,
                policy,
                budget_key,
            )
        }

        /// Instantiates an ABI v2 Effect or Resonator with one matching Mono
        /// or Stereo planar Q4.28 input/output pair.
        pub fn instantiate_audio_v2_with_layout(
            &self,
            bundle: &ValidatedBundleV2,
            config: InstrumentCreateConfigV2,
            layout: AudioChannelLayoutV2,
            policy: InstrumentFuelPolicyV2,
        ) -> Result<InstrumentInstanceV2, PluginError> {
            InstrumentInstanceV2::new_audio(self, bundle, config, layout, policy, None)
        }

        /// Audio counterpart to `instantiate_instrument_v2_with_budget_key`.
        pub fn instantiate_audio_v2_with_budget_key(
            &self,
            bundle: &ValidatedBundleV2,
            config: InstrumentCreateConfigV2,
            policy: InstrumentFuelPolicyV2,
            budget_key: &str,
        ) -> Result<InstrumentInstanceV2, PluginError> {
            InstrumentInstanceV2::new_audio(
                self,
                bundle,
                config,
                AudioChannelLayoutV2::Mono,
                policy,
                Some(budget_key),
            )
        }

        pub fn instantiate_audio_v2_with_layout_and_budget_key(
            &self,
            bundle: &ValidatedBundleV2,
            config: InstrumentCreateConfigV2,
            layout: AudioChannelLayoutV2,
            policy: InstrumentFuelPolicyV2,
            budget_key: &str,
        ) -> Result<InstrumentInstanceV2, PluginError> {
            InstrumentInstanceV2::new_audio(self, bundle, config, layout, policy, Some(budget_key))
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
        let effective_call_ceiling = store.data().fuel.effective_call_ceiling(stage, frames)?;
        let available = store.data().fuel.available(stage, frames)?;
        if available == 0 {
            let fuel = &store.data().fuel;
            let budget_kind = fuel.limiting_budget_kind(stage, frames)?;
            let diagnostic =
                fuel.diagnostic(stage, 0, 0, frames, budget_kind, effective_call_ceiling);
            return Err(PluginError::FuelExhausted(Box::new(diagnostic)));
        }
        let budget_kind = {
            let fuel = &store.data().fuel;
            fuel.limiting_budget_kind(stage, frames)?
        };
        store
            .set_fuel(available)
            .map_err(|error| PluginError::Runtime(error.to_string()))?;
        let detailed_process = stage == "process"
            && store.data().fuel.v2_instrument_key.is_some()
            && store.data().fuel.ledger.diagnostics_enabled();
        let process_started = detailed_process.then(Instant::now);
        let result = call(store);
        let process_elapsed_nanoseconds = process_started
            .map(|started| started.elapsed().as_nanos().min(u64::MAX as u128) as u64)
            .unwrap_or(0);
        let remaining = store.get_fuel().unwrap_or(0);
        let consumed = available.saturating_sub(remaining);
        store.data_mut().fuel.record(
            stage,
            consumed,
            frames,
            process_elapsed_nanoseconds,
            result.is_ok(),
        )?;
        if !matches!(stage, "alloc" | "dealloc" | "abi_version") {
            observe_current_guest_memory(store, false)?;
        }
        match result {
            Ok(value) => Ok(value),
            Err(error)
                if error.downcast_ref::<wasmtime::Trap>() == Some(&wasmtime::Trap::OutOfFuel)
                    || error.to_string().to_ascii_lowercase().contains("fuel") =>
            {
                let diagnostic = store.data().fuel.diagnostic(
                    stage,
                    available,
                    consumed,
                    frames,
                    budget_kind,
                    effective_call_ceiling,
                );
                Err(PluginError::FuelExhausted(Box::new(diagnostic)))
            }
            Err(error) => Err(PluginError::Runtime(error.to_string())),
        }
    }

    fn observe_current_guest_memory(
        store: &mut Store<State>,
        initial: bool,
    ) -> Result<(), PluginError> {
        if store.data().fuel.v2_instrument_key.is_none()
            || !store.data().fuel.ledger.diagnostics_enabled()
        {
            return Ok(());
        }
        let (budget_key, memory_key, reserved_bytes, memory, ledger, diagnostics_enabled) = {
            let state = store.data();
            (
                state.fuel.v2_instrument_key.clone(),
                state.fuel.v2_memory_key.clone(),
                state.fuel.memory_reserved_bytes,
                state.memory,
                state.fuel.ledger.clone(),
                state.fuel.ledger.diagnostics_enabled(),
            )
        };
        let (Some(budget_key), Some(memory_key), Some(reserved_bytes), Some(memory)) =
            (budget_key, memory_key, reserved_bytes, memory)
        else {
            return Ok(());
        };
        debug_assert!(diagnostics_enabled);
        let committed_bytes = memory.data_size(&*store) as u64;
        if let Some(diagnostics) = &mut store.data_mut().fuel.local_usage.diagnostics {
            diagnostics.manifest_reserved_guest_memory_bytes = reserved_bytes;
            if initial && diagnostics.initial_committed_linear_memory_bytes.is_none() {
                diagnostics.initial_committed_linear_memory_bytes = Some(committed_bytes);
            }
            diagnostics.final_linear_memory_bytes = Some(committed_bytes);
            diagnostics.maximum_observed_linear_memory_bytes = Some(
                diagnostics
                    .maximum_observed_linear_memory_bytes
                    .map_or(committed_bytes, |maximum| maximum.max(committed_bytes)),
            );
            diagnostics.histogram_storage_bytes = 65 * std::mem::size_of::<u64>() as u64;
        }
        ledger.observe_v2_memory(
            &budget_key,
            &memory_key,
            reserved_bytes,
            committed_bytes,
            initial,
        )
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
                        v2_process_fuel_per_frame: None,
                        ledger: runtime.inner.ledger.clone(),
                        note_consumed: 0,
                        local_usage: PluginFuelUsage::default(),
                        v2_instrument_key: None,
                        v2_memory_key: None,
                        process_block_start_frame: None,
                        process_block_frame_count: None,
                        process_channel_count: 1,
                        plugin_id: bundle.manifest.plugin_id.clone(),
                        plugin_version: bundle.manifest.plugin_version.clone(),
                        voice_start_frame: context.voice_start_frame,
                        frequency_hz: context.frequency_hz,
                        memory_reserved_bytes: None,
                    },
                    memory: None,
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
            runtime.inner.ledger.record_instance(None)?;
            store.data_mut().fuel.local_usage.instance_count = 1;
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

    struct InstrumentPermitV2 {
        inner: std::sync::Arc<RuntimeInner>,
        reserved_memory_bytes: u32,
    }

    impl InstrumentPermitV2 {
        fn acquire(
            inner: std::sync::Arc<RuntimeInner>,
            reserved_memory_bytes: u32,
        ) -> Result<Self, PluginError> {
            let mut usage = inner
                .v2_resources
                .lock()
                .map_err(|_| PluginError::Runtime("v2 Resource ledger was poisoned".into()))?;
            let next_active = usage
                .active_instances
                .checked_add(1)
                .ok_or_else(|| PluginError::Resource("v2 active Instance count overflow".into()))?;
            let next_memory = usage
                .reserved_guest_memory_bytes
                .checked_add(reserved_memory_bytes)
                .ok_or_else(|| PluginError::Resource("v2 Memory reservation overflow".into()))?;
            if next_active as usize > MAX_V2_ACTIVE_INSTRUMENTS {
                return Err(PluginError::Resource(format!(
                    "ABI v2 supports at most {MAX_V2_ACTIVE_INSTRUMENTS} active Instruments"
                )));
            }
            if next_memory > MAX_V2_AGGREGATE_MEMORY_BYTES {
                return Err(PluginError::Resource(format!(
                    "ABI v2 aggregate Guest Memory reservation exceeds {MAX_V2_AGGREGATE_MEMORY_BYTES} bytes"
                )));
            }
            usage.active_instances = next_active;
            usage.reserved_guest_memory_bytes = next_memory;
            drop(usage);
            Ok(Self {
                inner,
                reserved_memory_bytes,
            })
        }
    }

    impl Drop for InstrumentPermitV2 {
        fn drop(&mut self) {
            if let Ok(mut usage) = self.inner.v2_resources.lock() {
                usage.active_instances = usage.active_instances.saturating_sub(1);
                usage.reserved_guest_memory_bytes = usage
                    .reserved_guest_memory_bytes
                    .saturating_sub(self.reserved_memory_bytes);
            }
        }
    }

    /// A persistent ABI v2 Instrument. Every value owns its own Store, Guest
    /// Memory and DSP state; only its compiled Module is shared by the Runtime.
    pub struct InstrumentInstanceV2 {
        _permit: InstrumentPermitV2,
        store: Store<State>,
        memory: Memory,
        alloc: wasmtime::TypedFunc<(i32, i32), i32>,
        dealloc: wasmtime::TypedFunc<(i32, i32, i32), i32>,
        process: wasmtime::TypedFunc<(i32, i32), i32>,
        reset_export: wasmtime::TypedFunc<(i32, i32), i32>,
        destroy_export: wasmtime::TypedFunc<(i32, i32), i32>,
        query_export: Option<wasmtime::TypedFunc<(i32, i32), i32>>,
        handle: u32,
        frame_clock: u64,
        manifest: ManifestV2,
        parameters: Vec<(String, PluginParameterValue)>,
        active_notes: std::collections::BTreeSet<u64>,
        fuel_policy: InstrumentFuelPolicyV2,
        poisoned: bool,
        destroyed: bool,
        has_audio_input: bool,
        channel_layout: AudioChannelLayoutV2,
    }

    impl PluginRuntime {
        fn reserve_v2(&self, memory_bytes: u32) -> Result<InstrumentPermitV2, PluginError> {
            InstrumentPermitV2::acquire(self.inner.clone(), memory_bytes)
        }
    }

    impl InstrumentInstanceV2 {
        fn new(
            runtime: &PluginRuntime,
            bundle: &ValidatedBundleV2,
            config: InstrumentCreateConfigV2,
            channel_layout: AudioChannelLayoutV2,
            policy: InstrumentFuelPolicyV2,
            budget_key: Option<&str>,
        ) -> Result<Self, PluginError> {
            if bundle.manifest.kind != PluginKindV2::Instrument {
                return Err(PluginError::Module(
                    "ABI v2 Production Host currently executes Instrument kind only; Effect/Resonator are unsupported".into(),
                ));
            }
            if !bundle.manifest.audio.inputs.is_empty() {
                return Err(PluginError::Module(
                    "ABI v2 Instrument with Audio Input is not implemented".into(),
                ));
            }
            if bundle.manifest.audio.outputs.len() != 1
                || !port_matches_layout(&bundle.manifest.audio.outputs[0], channel_layout)
            {
                return Err(PluginError::Module(
                    "ABI v2 Instrument output does not match the requested Mono/Stereo Q4.28 layout".into(),
                ));
            }
            Self::new_inner(
                runtime,
                bundle,
                config,
                channel_layout,
                policy,
                false,
                budget_key,
            )
        }

        fn new_audio(
            runtime: &PluginRuntime,
            bundle: &ValidatedBundleV2,
            config: InstrumentCreateConfigV2,
            channel_layout: AudioChannelLayoutV2,
            policy: InstrumentFuelPolicyV2,
            budget_key: Option<&str>,
        ) -> Result<Self, PluginError> {
            if !matches!(
                bundle.manifest.kind,
                PluginKindV2::Effect | PluginKindV2::Resonator
            ) || bundle.manifest.audio.inputs.len() != 1
                || bundle.manifest.audio.outputs.len() != 1
                || !port_matches_layout(&bundle.manifest.audio.inputs[0], channel_layout)
                || !port_matches_layout(&bundle.manifest.audio.outputs[0], channel_layout)
            {
                return Err(PluginError::Module(
                    "ABI v2 audio runtime requires Effect/Resonator with one input and output matching the requested Mono/Stereo Q4.28 layout".into(),
                ));
            }
            Self::new_inner(
                runtime,
                bundle,
                config,
                channel_layout,
                policy,
                true,
                budget_key,
            )
        }

        fn new_inner(
            runtime: &PluginRuntime,
            bundle: &ValidatedBundleV2,
            config: InstrumentCreateConfigV2,
            channel_layout: AudioChannelLayoutV2,
            policy: InstrumentFuelPolicyV2,
            has_audio_input: bool,
            budget_key: Option<&str>,
        ) -> Result<Self, PluginError> {
            policy.validate()?;
            if !(8_000..=384_000).contains(&config.sample_rate_hz)
                || config.maximum_block_frames == 0
                || config.maximum_block_frames > bundle.manifest.resources.max_block_frames
            {
                return Err(PluginError::Resource(
                    "invalid v2 Create configuration".into(),
                ));
            }
            let channel_count = channel_layout.count();
            let compatibility_manifest = ManifestV1 {
                manifest_version: 1,
                plugin_id: bundle.manifest.plugin_id.clone(),
                plugin_version: bundle.manifest.plugin_version.clone(),
                abi_version: ABI_VERSION_V1,
                module: bundle.manifest.module.clone(),
                sha256: bundle.manifest.sha256.clone(),
                kind: PluginKind::Source,
                reproducibility: "impure".into(),
                audio: AudioPorts {
                    inputs: Vec::new(),
                    outputs: bundle
                        .manifest
                        .audio
                        .outputs
                        .iter()
                        .map(|port| AudioPort {
                            id: port.id.clone(),
                            channels: vec![port.channel_count],
                        })
                        .collect(),
                },
                parameters: bundle.manifest.parameters.clone(),
                capabilities: Vec::new(),
            };
            let parameters = resolve_parameters(&compatibility_manifest, &config.parameters)?;
            let module = runtime.module_v2(bundle)?;
            let permit = runtime.reserve_v2(bundle.manifest.resources.guest_memory_bytes)?;
            let instrument_key = match budget_key {
                Some(key)
                    if !key.is_empty()
                        && key.len() <= 128
                        && key
                            .bytes()
                            .all(|byte| byte.is_ascii_alphanumeric() || b"._-".contains(&byte)) =>
                {
                    key.to_owned()
                }
                Some(_) => {
                    return Err(PluginError::Resource(
                        "v2 Instrument Fuel budget key must be 1..=128 byte ASCII identifier"
                            .into(),
                    ));
                }
                None => runtime.inner.ledger.next_v2_instrument_key()?,
            };
            let memory_key = runtime.inner.ledger.next_v2_memory_key()?;
            let previous_instrument_fuel =
                runtime.inner.ledger.v2_instrument_fuel(&instrument_key)?;
            let instance_started = Instant::now();
            let plugin_policy = PluginFuelPolicy {
                per_call: policy.per_call,
                per_note: policy.per_instrument,
                per_project: policy.per_project,
            };
            let mut store = Store::new(
                &runtime.inner.engine,
                State {
                    limits: StoreLimitsBuilder::new()
                        .memory_size(bundle.manifest.resources.guest_memory_bytes as usize)
                        .memories(1)
                        .instances(1)
                        .tables(1)
                        .table_elements(10_000)
                        .build(),
                    fuel: FuelState {
                        policy: plugin_policy,
                        v2_process_fuel_per_frame: policy.process_fuel_per_frame,
                        ledger: runtime.inner.ledger.clone(),
                        note_consumed: previous_instrument_fuel,
                        local_usage: if runtime.inner.ledger.diagnostics_enabled() {
                            PluginFuelUsage {
                                diagnostics: Some(PluginExecutionDiagnostics::new()),
                                ..PluginFuelUsage::default()
                            }
                        } else {
                            PluginFuelUsage::default()
                        },
                        v2_instrument_key: Some(instrument_key.clone()),
                        v2_memory_key: Some(memory_key),
                        process_block_start_frame: None,
                        process_block_frame_count: None,
                        process_channel_count: channel_count,
                        plugin_id: bundle.manifest.plugin_id.clone(),
                        plugin_version: bundle.manifest.plugin_version.clone(),
                        voice_start_frame: 0,
                        frequency_hz: 0.0,
                        memory_reserved_bytes: Some(u64::from(
                            bundle.manifest.resources.guest_memory_bytes,
                        )),
                    },
                    memory: None,
                },
            );
            store.limiter(|state| &mut state.limits);
            let linker = Linker::new(&runtime.inner.engine);
            let instance = call_guest(&mut store, "instantiate", None, |store| {
                linker.instantiate(store, &module)
            })?;
            let memory = instance
                .get_memory(&mut store, "memory")
                .ok_or_else(|| PluginError::Module("missing v2 Guest Memory".into()))?;
            store.data_mut().memory = Some(memory);
            check_v2_memory(
                &memory,
                &store,
                bundle.manifest.resources.guest_memory_bytes,
            )?;
            observe_current_guest_memory(&mut store, true)?;
            let abi = instance
                .get_typed_func::<(), i32>(&mut store, "functone_abi_version")
                .map_err(|error| PluginError::Module(error.to_string()))?;
            let abi_version =
                call_guest(&mut store, "abi_version", None, |store| abi.call(store, ()))? as u32;
            if abi_version != functone_plugin_api::v2::ABI_VERSION {
                return Err(PluginError::Module(format!(
                    "ABI v2 module reports ABI version {abi_version}"
                )));
            }
            let alloc = instance
                .get_typed_func::<(i32, i32), i32>(&mut store, "functone_alloc")
                .map_err(|error| PluginError::Module(error.to_string()))?;
            let dealloc = instance
                .get_typed_func::<(i32, i32, i32), i32>(&mut store, "functone_dealloc")
                .map_err(|error| PluginError::Module(error.to_string()))?;
            let create = instance
                .get_typed_func::<(i32, i32), i32>(&mut store, "functone_v2_instrument_create")
                .map_err(|error| PluginError::Module(error.to_string()))?;
            let process = instance
                .get_typed_func::<(i32, i32), i32>(&mut store, "functone_v2_process")
                .map_err(|error| PluginError::Module(error.to_string()))?;
            let reset_export = instance
                .get_typed_func::<(i32, i32), i32>(&mut store, "functone_v2_reset")
                .map_err(|error| PluginError::Module(error.to_string()))?;
            let destroy_export = instance
                .get_typed_func::<(i32, i32), i32>(&mut store, "functone_v2_instrument_destroy")
                .map_err(|error| PluginError::Module(error.to_string()))?;
            let query_export = if bundle.manifest.queries.is_empty() {
                None
            } else {
                Some(
                    instance
                        .get_typed_func::<(i32, i32), i32>(&mut store, "functone_v2_query")
                        .map_err(|error| {
                            PluginError::Module(format!(
                                "Manifest declares query capability but export is unavailable: {error}"
                            ))
                        })?,
                )
            };
            let mut parameter_allocation =
                allocate_parameter_table(&mut store, &memory, &alloc, &parameters)?;
            let mut asset_allocation = allocate_asset_table(
                &mut store,
                &memory,
                &alloc,
                &config.assets,
                bundle.manifest.resources.max_assets_bytes,
            )?;
            let request = functone_plugin_api::v2::CreateRequest {
                sample_rate_hz: config.sample_rate_hz,
                maximum_block_frames: config.maximum_block_frames,
                channel_count,
                channel_layout: channel_layout.abi_layout(),
                instance_seed: config.instance_seed,
                parameter_table_ptr: parameter_allocation.as_ref().map_or(0, |value| value.ptr),
                parameter_count: parameter_allocation.as_ref().map_or(0, |value| value.count),
                asset_table_ptr: asset_allocation.as_ref().map_or(0, |value| value.ptr),
                asset_count: asset_allocation.as_ref().map_or(0, |value| value.count),
            }
            .encode();
            let request_ptr = call_alloc(&mut store, &memory, &alloc, request.len(), 8)?;
            let mut create_spans = vec![(request_ptr, request.len())];
            if let Some(parameters) = parameter_allocation.as_ref() {
                create_spans.push((parameters.ptr as usize, parameters.len));
            }
            if let Some(assets) = asset_allocation.as_ref() {
                create_spans.push((assets.ptr as usize, assets.len));
            }
            ensure_disjoint_guest_spans(&create_spans)?;
            memory
                .write(&mut store, request_ptr, &request)
                .map_err(|error| PluginError::Runtime(error.to_string()))?;
            let handle = call_guest(&mut store, "create", None, |store| {
                create.call(store, (request_ptr as i32, request.len() as i32))
            })? as u32;
            free(&mut store, &dealloc, request_ptr, request.len(), 8)?;
            free_parameter_table(&mut store, &dealloc, parameter_allocation.take())?;
            free_asset_table(&mut store, &dealloc, asset_allocation.take())?;
            check_v2_memory(
                &memory,
                &store,
                bundle.manifest.resources.guest_memory_bytes,
            )?;
            if handle == 0 {
                return Err(PluginError::Runtime(
                    "ABI v2 instrument_create returned handle 0".into(),
                ));
            }
            runtime
                .inner
                .ledger
                .record_instance(Some(&instrument_key))?;
            store.data_mut().fuel.local_usage.instance_count = 1;
            runtime.inner.ledger.record_timing(
                "instance",
                instance_started.elapsed().as_nanos().min(u64::MAX as u128) as u64,
            )?;
            Ok(Self {
                _permit: permit,
                store,
                memory,
                alloc,
                dealloc,
                process,
                reset_export,
                destroy_export,
                query_export,
                handle,
                frame_clock: 0,
                manifest: bundle.manifest.clone(),
                parameters,
                active_notes: std::collections::BTreeSet::new(),
                fuel_policy: policy,
                poisoned: false,
                destroyed: false,
                has_audio_input,
                channel_layout,
            })
        }

        pub fn process(
            &mut self,
            events: &[functone_plugin_api::v2::Event],
            frames: u32,
        ) -> Result<Vec<i32>, PluginError> {
            self.process_with_input(None, events, frames)
        }

        /// Processes one block. Audio samples are copied as little-endian
        /// planar Q4.28 i32 into an isolated Guest allocation. The caller's
        /// slice is never exposed to Guest memory and cannot be modified.
        pub fn process_with_input(
            &mut self,
            input: Option<&[i32]>,
            events: &[functone_plugin_api::v2::Event],
            frames: u32,
        ) -> Result<Vec<i32>, PluginError> {
            if self.poisoned || self.destroyed {
                return Err(PluginError::Runtime(
                    "v2 Instrument is poisoned or destroyed".into(),
                ));
            }
            if frames == 0 || frames > self.manifest.resources.max_block_frames {
                return Err(PluginError::Resource(
                    "v2 Process frame count exceeds Manifest limit".into(),
                ));
            }
            let channel_count = self.channel_layout.count() as usize;
            let channel_samples = (frames as usize)
                .checked_mul(channel_count)
                .ok_or_else(|| PluginError::Resource("v2 channel-frame count overflow".into()))?;
            match (self.has_audio_input, input) {
                (true, Some(samples)) if samples.len() == channel_samples => {}
                (true, Some(_)) => {
                    return Err(PluginError::Runtime(
                        "v2 Audio Input planar channel-frame count mismatch".into(),
                    ));
                }
                (true, None) => {
                    return Err(PluginError::Runtime("v2 Audio Input is required".into()));
                }
                (false, None) => {}
                (false, Some(_)) => {
                    return Err(PluginError::Runtime(
                        "v2 Instrument does not accept Audio Input".into(),
                    ));
                }
            }
            if events.len() > self.manifest.resources.max_events_per_block as usize
                || events.len() > functone_plugin_api::v2::MAX_EVENTS as usize
            {
                return Err(PluginError::Resource(
                    "v2 Event count exceeds Manifest/Host limit".into(),
                ));
            }
            let next_clock = self
                .frame_clock
                .checked_add(frames as u64)
                .ok_or_else(|| PluginError::Resource("v2 Process frame clock overflow".into()))?;
            let mut event_bytes = Vec::new();
            event_bytes
                .try_reserve_exact(
                    events
                        .len()
                        .saturating_mul(functone_plugin_api::v2::EVENT_BYTES),
                )
                .map_err(|error| {
                    PluginError::Resource(format!("cannot allocate v2 Events: {error}"))
                })?;
            for event in events {
                event_bytes.extend_from_slice(&event.encode());
            }
            let decoded = functone_plugin_sdk::v2::decode_event_batch(
                &event_bytes,
                u32::try_from(events.len())
                    .map_err(|_| PluginError::Resource("v2 event count exceeds u32".into()))?,
                frames,
            )
            .map_err(|error| PluginError::Runtime(format!("invalid v2 Event batch: {error:?}")))?;
            if decoded.len() > self.manifest.resources.max_events_per_block as usize {
                return Err(PluginError::Resource(
                    "v2 Event count exceeds Manifest limit".into(),
                ));
            }
            let mut next_notes = self.active_notes.clone();
            let mut next_parameters = self.parameters.clone();
            for event in &decoded {
                let name = v2_event_name(event.event_type);
                if !self.manifest.events.iter().any(|declared| declared == name) {
                    return Err(PluginError::Runtime(format!(
                        "v2 Plugin did not declare Event `{name}`"
                    )));
                }
                match event.event_type {
                    functone_plugin_api::v2::EventType::NoteOn => {
                        if event.note_id == 0 || !next_notes.insert(event.note_id) {
                            return Err(PluginError::Runtime(
                                "duplicate or invalid v2 Note ID".into(),
                            ));
                        }
                    }
                    functone_plugin_api::v2::EventType::NoteOff => {
                        if !next_notes.remove(&event.note_id) {
                            return Err(PluginError::Runtime(
                                "v2 Note Off references an inactive Note ID".into(),
                            ));
                        }
                    }
                    functone_plugin_api::v2::EventType::AllNotesOff
                    | functone_plugin_api::v2::EventType::Reset => next_notes.clear(),
                    functone_plugin_api::v2::EventType::Strike => {
                        if event.payload1 != 0 || event.payload2 != 0 {
                            return Err(PluginError::Runtime(
                                "unsupported v2 Strike articulation".into(),
                            ));
                        }
                    }
                    functone_plugin_api::v2::EventType::Choke => {
                        if event.payload0 != 0 {
                            return Err(PluginError::Runtime(
                                "unsupported v2 Choke class; Host currently accepts class 0 only"
                                    .into(),
                            ));
                        }
                    }
                    functone_plugin_api::v2::EventType::ControlChange => {
                        return Err(PluginError::Runtime(
                            "Control Change has no schema in Manifest v2 request version 1".into(),
                        ));
                    }
                    functone_plugin_api::v2::EventType::ParameterChange => {
                        validate_parameter_change(
                            &self.manifest.parameters,
                            &mut next_parameters,
                            *event,
                        )?;
                    }
                    _ => {}
                }
            }
            self.charge_project_block(decoded.len() as u64)?;
            self.poisoned = true;
            self.store.data_mut().fuel.process_block_start_frame = Some(self.frame_clock);
            self.store.data_mut().fuel.process_block_frame_count = Some(frames);
            self.store.data_mut().fuel.process_channel_count = self.channel_layout.count();
            let output = (|| {
                let output_len = (frames as usize)
                    .checked_mul(channel_count)
                    .and_then(|value| value.checked_mul(4))
                    .ok_or_else(|| PluginError::Resource("v2 output byte count overflow".into()))?;
                let input_len = if self.has_audio_input { output_len } else { 0 };
                let input_ptr = if self.has_audio_input {
                    call_alloc(&mut self.store, &self.memory, &self.alloc, input_len, 4)?
                } else {
                    0
                };
                let output_ptr =
                    call_alloc(&mut self.store, &self.memory, &self.alloc, output_len, 4)?;
                let descriptor_ptr = call_alloc(
                    &mut self.store,
                    &self.memory,
                    &self.alloc,
                    functone_plugin_api::v2::BUFFER_BYTES,
                    8,
                )?;
                let input_descriptor_ptr = if self.has_audio_input {
                    call_alloc(
                        &mut self.store,
                        &self.memory,
                        &self.alloc,
                        functone_plugin_api::v2::BUFFER_BYTES,
                        8,
                    )?
                } else {
                    0
                };
                let event_ptr = if event_bytes.is_empty() {
                    0
                } else {
                    call_alloc(
                        &mut self.store,
                        &self.memory,
                        &self.alloc,
                        event_bytes.len(),
                        8,
                    )?
                };
                let request_ptr = call_alloc(
                    &mut self.store,
                    &self.memory,
                    &self.alloc,
                    functone_plugin_api::v2::PROCESS_BYTES,
                    8,
                )?;
                let mut spans = vec![
                    (output_ptr, output_len),
                    (descriptor_ptr, functone_plugin_api::v2::BUFFER_BYTES),
                    (request_ptr, functone_plugin_api::v2::PROCESS_BYTES),
                ];
                if input_ptr != 0 {
                    spans.push((input_ptr, input_len));
                    spans.push((input_descriptor_ptr, functone_plugin_api::v2::BUFFER_BYTES));
                }
                if event_ptr != 0 {
                    spans.push((event_ptr, event_bytes.len()));
                }
                ensure_disjoint_guest_spans(&spans)?;
                let zeroes = vec![0_u8; output_len];
                if let Some(samples) = input {
                    let mut input_bytes = Vec::new();
                    input_bytes.try_reserve_exact(input_len).map_err(|error| {
                        PluginError::Resource(format!("cannot allocate Host Audio Input: {error}"))
                    })?;
                    for sample in samples {
                        input_bytes.extend_from_slice(&sample.to_le_bytes());
                    }
                    self.memory
                        .write(&mut self.store, input_ptr, &input_bytes)
                        .map_err(|error| PluginError::Runtime(error.to_string()))?;
                }
                self.memory
                    .write(&mut self.store, output_ptr, &zeroes)
                    .map_err(|error| PluginError::Runtime(error.to_string()))?;
                if event_ptr != 0 {
                    self.memory
                        .write(&mut self.store, event_ptr, &event_bytes)
                        .map_err(|error| PluginError::Runtime(error.to_string()))?;
                }
                let descriptor = functone_plugin_api::v2::BufferDescriptor {
                    port_ordinal: 0,
                    channel_count: self.channel_layout.count(),
                    channel_layout: self.channel_layout.abi_layout(),
                    sample_format: 1,
                    data_ptr: u32::try_from(output_ptr).map_err(|_| {
                        PluginError::Resource("v2 output pointer exceeds u32".into())
                    })?,
                    data_len_bytes: u32::try_from(output_len).map_err(|_| {
                        PluginError::Resource("v2 output length exceeds u32".into())
                    })?,
                }
                .encode();
                let input_descriptor = functone_plugin_api::v2::BufferDescriptor {
                    port_ordinal: 0,
                    channel_count: self.channel_layout.count(),
                    channel_layout: self.channel_layout.abi_layout(),
                    sample_format: 1,
                    data_ptr: u32::try_from(input_ptr).map_err(|_| {
                        PluginError::Resource("v2 input pointer exceeds u32".into())
                    })?,
                    data_len_bytes: u32::try_from(input_len)
                        .map_err(|_| PluginError::Resource("v2 input length exceeds u32".into()))?,
                }
                .encode();
                if self.has_audio_input {
                    functone_plugin_api::v2::BufferDescriptor::decode(&input_descriptor)
                        .and_then(|descriptor| {
                            descriptor
                                .validate_frames(frames, self.memory.data_size(&self.store) as u64)
                        })
                        .map_err(|error| {
                            PluginError::Resource(format!(
                                "invalid Host-created v2 input span: {error:?}"
                            ))
                        })?;
                }
                functone_plugin_api::v2::BufferDescriptor::decode(&descriptor)
                    .and_then(|descriptor| {
                        descriptor
                            .validate_frames(frames, self.memory.data_size(&self.store) as u64)
                    })
                    .map_err(|error| {
                        PluginError::Resource(format!(
                            "invalid Host-created v2 output span: {error:?}"
                        ))
                    })?;
                let input_descriptor_ptr = if self.has_audio_input {
                    self.memory
                        .write(&mut self.store, input_descriptor_ptr, &input_descriptor)
                        .map_err(|error| PluginError::Runtime(error.to_string()))?;
                    input_descriptor_ptr
                } else {
                    0
                };
                self.memory
                    .write(&mut self.store, descriptor_ptr, &descriptor)
                    .map_err(|error| PluginError::Runtime(error.to_string()))?;
                let request = functone_plugin_api::v2::ProcessRequest {
                    instrument_handle: self.handle,
                    block_start_frame: self.frame_clock,
                    frame_count: frames,
                    event_table_ptr: event_ptr as u32,
                    event_count: decoded.len() as u32,
                    input_buffer_table_ptr: input_descriptor_ptr as u32,
                    input_port_count: u32::from(self.has_audio_input),
                    output_buffer_table_ptr: descriptor_ptr as u32,
                    output_port_count: 1,
                }
                .encode();
                self.memory
                    .write(&mut self.store, request_ptr, &request)
                    .map_err(|error| PluginError::Runtime(error.to_string()))?;
                let status = call_guest(&mut self.store, "process", Some(frames), |store| {
                    self.process
                        .call(store, (request_ptr as i32, request.len() as i32))
                })? as u32;
                check_v2_status(status, "process")?;
                check_v2_memory(
                    &self.memory,
                    &self.store,
                    self.manifest.resources.guest_memory_bytes,
                )?;
                if self.has_audio_input {
                    let mut returned_input_bytes = [0; functone_plugin_api::v2::BUFFER_BYTES];
                    self.memory
                        .read(&self.store, input_descriptor_ptr, &mut returned_input_bytes)
                        .map_err(|error| PluginError::Runtime(error.to_string()))?;
                    let returned_input =
                        functone_plugin_api::v2::BufferDescriptor::decode(&returned_input_bytes)
                            .map_err(|error| {
                                PluginError::Runtime(format!(
                                    "invalid v2 input descriptor: {error:?}"
                                ))
                            })?;
                    returned_input
                        .validate_frames(frames, self.memory.data_size(&self.store) as u64)
                        .map_err(|error| {
                            PluginError::Runtime(format!("invalid v2 input span: {error:?}"))
                        })?;
                    if returned_input
                        != (functone_plugin_api::v2::BufferDescriptor {
                            port_ordinal: 0,
                            channel_count: self.channel_layout.count(),
                            channel_layout: self.channel_layout.abi_layout(),
                            sample_format: 1,
                            data_ptr: input_ptr as u32,
                            data_len_bytes: input_len as u32,
                        })
                    {
                        return Err(PluginError::Runtime(
                            "v2 Guest changed the declared input Buffer".into(),
                        ));
                    }
                }
                let mut descriptor_bytes = [0; functone_plugin_api::v2::BUFFER_BYTES];
                self.memory
                    .read(&self.store, descriptor_ptr, &mut descriptor_bytes)
                    .map_err(|error| PluginError::Runtime(error.to_string()))?;
                let returned = functone_plugin_api::v2::BufferDescriptor::decode(&descriptor_bytes)
                    .map_err(|error| {
                        PluginError::Runtime(format!("invalid v2 output descriptor: {error:?}"))
                    })?;
                let output_range = returned
                    .validate_frames(frames, self.memory.data_size(&self.store) as u64)
                    .map_err(|error| {
                        PluginError::Runtime(format!("invalid v2 output span: {error:?}"))
                    })?;
                if returned.port_ordinal != 0
                    || returned.channel_count != self.channel_layout.count()
                    || returned.channel_layout != self.channel_layout.abi_layout()
                    || returned.sample_format != 1
                    || returned.data_ptr as usize != output_ptr
                    || returned.data_len_bytes as usize != output_len
                {
                    return Err(PluginError::Runtime(
                        "v2 Guest changed the declared output Buffer".into(),
                    ));
                }
                let bytes = self
                    .memory
                    .data(&self.store)
                    .get(output_range)
                    .ok_or_else(|| {
                        PluginError::Runtime("v2 output changed outside Guest Memory".into())
                    })?;
                let samples = functone_plugin_sdk::v2::read_q4_28_le(bytes).map_err(|error| {
                    PluginError::Runtime(format!("invalid v2 output PCM: {error:?}"))
                })?;
                free(
                    &mut self.store,
                    &self.dealloc,
                    request_ptr,
                    functone_plugin_api::v2::PROCESS_BYTES,
                    8,
                )?;
                if self.has_audio_input {
                    free(
                        &mut self.store,
                        &self.dealloc,
                        input_descriptor_ptr,
                        functone_plugin_api::v2::BUFFER_BYTES,
                        8,
                    )?;
                    free(&mut self.store, &self.dealloc, input_ptr, input_len, 4)?;
                }
                if event_ptr != 0 {
                    free(
                        &mut self.store,
                        &self.dealloc,
                        event_ptr,
                        event_bytes.len(),
                        8,
                    )?;
                }
                free(
                    &mut self.store,
                    &self.dealloc,
                    descriptor_ptr,
                    functone_plugin_api::v2::BUFFER_BYTES,
                    8,
                )?;
                free(&mut self.store, &self.dealloc, output_ptr, output_len, 4)?;
                Ok(samples)
            })();
            match output {
                Ok(samples) => {
                    self.active_notes = next_notes;
                    self.parameters = next_parameters;
                    self.frame_clock = next_clock;
                    self.store.data_mut().fuel.process_block_start_frame = None;
                    self.store.data_mut().fuel.process_block_frame_count = None;
                    self.store.data_mut().fuel.process_channel_count = 1;
                    self.poisoned = false;
                    Ok(samples)
                }
                Err(error) => Err(error),
            }
        }

        fn charge_project_block(&self, event_count: u64) -> Result<(), PluginError> {
            let mut usage = self
                ._permit
                .inner
                .v2_resources
                .lock()
                .map_err(|_| PluginError::Runtime("v2 Resource ledger was poisoned".into()))?;
            let calls = usage
                .process_calls
                .checked_add(1)
                .ok_or_else(|| PluginError::Resource("v2 Process call counter overflow".into()))?;
            let events = usage
                .event_count
                .checked_add(event_count)
                .ok_or_else(|| PluginError::Resource("v2 Event count overflow".into()))?;
            if calls > MAX_V2_PROJECT_PROCESS_CALLS || events > MAX_V2_PROJECT_EVENTS {
                return Err(PluginError::Resource(
                    "v2 Project Process/Event budget exceeded".into(),
                ));
            }
            usage.process_calls = calls;
            usage.event_count = events;
            Ok(())
        }

        pub fn reset(&mut self) -> Result<(), PluginError> {
            if self.poisoned || self.destroyed {
                return Err(PluginError::Runtime(
                    "v2 Instrument is poisoned or destroyed".into(),
                ));
            }
            self.poisoned = true;
            let result = (|| {
                let request = functone_plugin_api::v2::HandleRequest {
                    instrument_handle: self.handle,
                    flags: 0,
                }
                .encode(false);
                let ptr = call_alloc(&mut self.store, &self.memory, &self.alloc, request.len(), 8)?;
                self.memory
                    .write(&mut self.store, ptr, &request)
                    .map_err(|error| PluginError::Runtime(error.to_string()))?;
                let status = call_guest(&mut self.store, "reset", None, |store| {
                    self.reset_export
                        .call(store, (ptr as i32, request.len() as i32))
                })? as u32;
                check_v2_status(status, "reset")?;
                free(&mut self.store, &self.dealloc, ptr, request.len(), 8)?;
                Ok(())
            })();
            if result.is_ok() {
                self.frame_clock = 0;
                self.active_notes.clear();
                self.poisoned = false;
            }
            result
        }

        pub fn query(
            &mut self,
            query_kind: u32,
        ) -> Result<functone_plugin_api::v2::QueryResult, PluginError> {
            if self.poisoned || self.destroyed {
                return Err(PluginError::Runtime(
                    "v2 Instrument is poisoned or destroyed".into(),
                ));
            }
            let capability = match query_kind {
                1 => "state_query",
                2 => "latency_query",
                3 => "tail_query",
                _ => return Err(PluginError::Runtime("unsupported v2 query kind".into())),
            };
            if !self
                .manifest
                .queries
                .iter()
                .any(|query| query == capability)
            {
                return Err(PluginError::Runtime(
                    "v2 query is not declared by Manifest".into(),
                ));
            }
            let query = self
                .query_export
                .as_ref()
                .ok_or_else(|| PluginError::Module("v2 query export unavailable".into()))?;
            let capability = match query_kind {
                1 => "state_query",
                2 => "latency_query",
                3 => "tail_query",
                _ => return Err(PluginError::Runtime("invalid v2 query kind".into())),
            };
            if !self
                .manifest
                .queries
                .iter()
                .any(|declared| declared == capability)
            {
                return Err(PluginError::Runtime(format!(
                    "v2 Plugin did not declare query capability `{capability}`"
                )));
            }
            self.poisoned = true;
            let result = (|| {
                let result_ptr = call_alloc(
                    &mut self.store,
                    &self.memory,
                    &self.alloc,
                    functone_plugin_api::v2::QUERY_RESULT_BYTES,
                    8,
                )?;
                let request = functone_plugin_api::v2::QueryRequest {
                    handle: self.handle,
                    query_kind,
                    result_ptr: result_ptr as u32,
                    result_capacity: functone_plugin_api::v2::QUERY_RESULT_BYTES as u32,
                }
                .encode();
                let request_ptr =
                    call_alloc(&mut self.store, &self.memory, &self.alloc, request.len(), 8)?;
                ensure_disjoint_guest_spans(&[
                    (result_ptr, functone_plugin_api::v2::QUERY_RESULT_BYTES),
                    (request_ptr, request.len()),
                ])?;
                self.memory
                    .write(
                        &mut self.store,
                        result_ptr,
                        &[0; functone_plugin_api::v2::QUERY_RESULT_BYTES],
                    )
                    .map_err(|error| PluginError::Runtime(error.to_string()))?;
                self.memory
                    .write(&mut self.store, request_ptr, &request)
                    .map_err(|error| PluginError::Runtime(error.to_string()))?;
                let status = call_guest(&mut self.store, "query", None, |store| {
                    query.call(store, (request_ptr as i32, request.len() as i32))
                })? as u32;
                check_v2_status(status, "query")?;
                check_v2_memory(
                    &self.memory,
                    &self.store,
                    self.manifest.resources.guest_memory_bytes,
                )?;
                let mut bytes = [0; functone_plugin_api::v2::QUERY_RESULT_BYTES];
                self.memory
                    .read(&self.store, result_ptr, &mut bytes)
                    .map_err(|error| PluginError::Runtime(error.to_string()))?;
                let decoded =
                    functone_plugin_api::v2::QueryResult::decode(&bytes).map_err(|error| {
                        PluginError::Runtime(format!("invalid v2 Query Result: {error:?}"))
                    })?;
                if decoded.query_kind != query_kind {
                    return Err(PluginError::Runtime("v2 Query Result kind mismatch".into()));
                }
                free(
                    &mut self.store,
                    &self.dealloc,
                    request_ptr,
                    request.len(),
                    8,
                )?;
                free(
                    &mut self.store,
                    &self.dealloc,
                    result_ptr,
                    functone_plugin_api::v2::QUERY_RESULT_BYTES,
                    8,
                )?;
                Ok(decoded)
            })();
            if result.is_ok() {
                self.poisoned = false;
            }
            result
        }

        pub fn frame_clock(&self) -> u64 {
            self.frame_clock
        }

        pub fn channel_layout(&self) -> AudioChannelLayoutV2 {
            self.channel_layout
        }
        pub fn is_poisoned(&self) -> bool {
            self.poisoned
        }
        pub fn fuel_usage(&self) -> PluginFuelUsage {
            self.store.data().fuel.local_usage.clone()
        }
        pub fn fuel_policy(&self) -> InstrumentFuelPolicyV2 {
            self.fuel_policy
        }
        pub fn resource_usage(&self) -> InstrumentProjectUsageV2 {
            self._permit
                .inner
                .v2_resources
                .lock()
                .map(|usage| usage.clone())
                .unwrap_or_default()
        }

        pub fn destroy(&mut self) -> Result<(), PluginError> {
            if self.destroyed {
                return Err(PluginError::Runtime(
                    "v2 Instrument already destroyed".into(),
                ));
            }
            if self.poisoned {
                self.destroyed = true;
                return Err(PluginError::Runtime(
                    "v2 Instrument is poisoned; Guest destroy was skipped".into(),
                ));
            }
            self.poisoned = true;
            let result = (|| {
                let request = functone_plugin_api::v2::HandleRequest {
                    instrument_handle: self.handle,
                    flags: 0,
                }
                .encode(true);
                let ptr = call_alloc(&mut self.store, &self.memory, &self.alloc, request.len(), 8)?;
                self.memory
                    .write(&mut self.store, ptr, &request)
                    .map_err(|error| PluginError::Runtime(error.to_string()))?;
                let status = call_guest(&mut self.store, "destroy", None, |store| {
                    self.destroy_export
                        .call(store, (ptr as i32, request.len() as i32))
                })? as u32;
                check_v2_status(status, "destroy")?;
                free(&mut self.store, &self.dealloc, ptr, request.len(), 8)?;
                Ok(())
            })();
            self.destroyed = true;
            result
        }
    }

    fn check_v2_memory(
        memory: &Memory,
        store: &Store<State>,
        declared_limit: u32,
    ) -> Result<(), PluginError> {
        if memory.data_size(store) > declared_limit as usize {
            return Err(PluginError::Resource(
                "v2 Guest Memory exceeded its Manifest reservation".into(),
            ));
        }
        Ok(())
    }

    fn check_v2_status(status: u32, stage: &str) -> Result<(), PluginError> {
        if status == functone_plugin_api::v2::Status::Ok as u32 {
            return Ok(());
        }
        Err(PluginError::Runtime(format!(
            "ABI v2 {stage} returned status {status}"
        )))
    }

    fn v2_event_name(event: functone_plugin_api::v2::EventType) -> &'static str {
        use functone_plugin_api::v2::EventType::*;
        match event {
            NoteOn => "note_on",
            NoteOff => "note_off",
            Strike => "strike",
            Choke => "choke",
            Pedal => "pedal",
            ControlChange => "control_change",
            ParameterChange => "parameter_change",
            AllNotesOff => "all_notes_off",
            Reset => "reset",
        }
    }

    fn validate_parameter_change(
        schemas: &[ParameterSchema],
        current: &mut Vec<(String, PluginParameterValue)>,
        event: functone_plugin_api::v2::Event,
    ) -> Result<(), PluginError> {
        let ordinal = event.payload0 as u32 as usize;
        let tag = (event.payload0 >> 32) as u32;
        let schema = schemas
            .get(ordinal)
            .ok_or_else(|| PluginError::Runtime("v2 Parameter Change ordinal is invalid".into()))?;
        if parameter_value_type_tag(&schema.value_type).map(|value_type| value_type as u32)
            != Some(tag)
        {
            return Err(PluginError::Runtime(
                "v2 Parameter Change type does not match Manifest".into(),
            ));
        }
        let value = match schema.value_type.as_str() {
            "f64" => PluginParameterValue::F64(f64::from_bits(event.payload1)),
            "i64" => PluginParameterValue::I64(event.payload1 as i64),
            "bool" if event.payload1 <= 1 => PluginParameterValue::Bool(event.payload1 == 1),
            "string" => {
                return Err(PluginError::Runtime(
                    "string Parameter Change is unsupported in ABI v2".into(),
                ));
            }
            _ => return Err(PluginError::Runtime("invalid v2 Parameter type".into())),
        };
        validate_parameter_value(schema, &value).map_err(PluginError::Manifest)?;
        if let Some((_, old)) = current.iter_mut().find(|(id, _)| id == &schema.id) {
            *old = value;
        } else {
            current.push((schema.id.clone(), value));
        }
        Ok(())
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

    struct AssetAllocation {
        ptr: u32,
        len: usize,
        count: u32,
    }

    fn allocate_asset_table(
        store: &mut Store<State>,
        memory: &Memory,
        alloc: &wasmtime::TypedFunc<(i32, i32), i32>,
        assets: &[InstrumentAssetV2],
        manifest_max_bytes: u32,
    ) -> Result<Option<AssetAllocation>, PluginError> {
        if assets.is_empty() {
            return Ok(None);
        }
        if assets.len() > MAX_V2_ASSET_COUNT {
            return Err(PluginError::Resource(format!(
                "v2 Asset count exceeds {MAX_V2_ASSET_COUNT}"
            )));
        }
        let mut ids = std::collections::BTreeSet::new();
        let mut total = 0_u32;
        for asset in assets {
            if asset.id.is_empty()
                || asset.id.len() > 64
                || !asset
                    .id
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"._-".contains(&byte))
                || !ids.insert(asset.id.as_str())
            {
                return Err(PluginError::Manifest(
                    "v2 Asset IDs must be unique 1..=64 byte ASCII identifiers".into(),
                ));
            }
            let len = u32::try_from(asset.bytes.len())
                .map_err(|_| PluginError::Resource("v2 Asset exceeds u32 bytes".into()))?;
            total = total
                .checked_add(len)
                .filter(|bytes| {
                    *bytes <= manifest_max_bytes
                        && *bytes <= functone_plugin_api::v2::MAX_ASSET_BYTES
                })
                .ok_or_else(|| {
                    PluginError::Resource("v2 Asset bytes exceed Manifest/Host limit".into())
                })?;
        }
        let table_len = assets
            .len()
            .checked_mul(functone_plugin_api::v2::ASSET_BYTES)
            .ok_or_else(|| PluginError::Resource("v2 Asset table size overflow".into()))?;
        let mut bytes = Vec::new();
        bytes.try_reserve_exact(table_len).map_err(|error| {
            PluginError::Resource(format!("cannot allocate v2 Asset table: {error}"))
        })?;
        bytes.resize(table_len, 0);
        let mut entries = Vec::new();
        entries.try_reserve_exact(assets.len()).map_err(|error| {
            PluginError::Resource(format!("cannot allocate v2 Asset descriptors: {error}"))
        })?;
        for asset in assets {
            let id_offset = append_aligned(&mut bytes, asset.id.as_bytes(), 1)?;
            let digest = Sha256::digest(&asset.bytes);
            let hash_offset = append_aligned(&mut bytes, &digest, 1)?;
            let data_offset = if asset.bytes.is_empty() {
                None
            } else {
                Some(append_aligned(&mut bytes, &asset.bytes, 1)?)
            };
            entries.push((id_offset, asset.id.len(), hash_offset, data_offset, asset));
        }
        let padded_len = bytes
            .len()
            .checked_add(7)
            .map(|length| length & !7)
            .ok_or_else(|| PluginError::Resource("v2 Asset table padding overflow".into()))?;
        bytes.resize(padded_len, 0);
        let ptr = call_alloc(store, memory, alloc, bytes.len(), 8)?;
        for (index, (id_offset, id_len, hash_offset, data_offset, asset)) in
            entries.into_iter().enumerate()
        {
            let descriptor = functone_plugin_api::v2::AssetDescriptor {
                asset_id_ptr: checked_guest_offset(ptr, id_offset)?,
                asset_id_len: u32::try_from(id_len)
                    .map_err(|_| PluginError::Resource("v2 Asset ID too long".into()))?,
                sha256_ptr: checked_guest_offset(ptr, hash_offset)?,
                sha256_len: 32,
                data_ptr: data_offset.map_or(Ok(0), |offset| checked_guest_offset(ptr, offset))?,
                data_len: u32::try_from(asset.bytes.len())
                    .map_err(|_| PluginError::Resource("v2 Asset too large".into()))?,
                asset_kind: asset.kind,
                flags: 0,
            }
            .encode();
            let start = index * functone_plugin_api::v2::ASSET_BYTES;
            bytes[start..start + descriptor.len()].copy_from_slice(&descriptor);
        }
        memory.write(store, ptr, &bytes).map_err(|error| {
            PluginError::Runtime(format!("cannot write v2 Asset table: {error}"))
        })?;
        Ok(Some(AssetAllocation {
            ptr: u32::try_from(ptr)
                .map_err(|_| PluginError::Runtime("v2 Asset table pointer exceeds u32".into()))?,
            len: bytes.len(),
            count: u32::try_from(assets.len())
                .map_err(|_| PluginError::Resource("v2 Asset count exceeds u32".into()))?,
        }))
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

    fn free_asset_table(
        store: &mut Store<State>,
        dealloc: &wasmtime::TypedFunc<(i32, i32, i32), i32>,
        allocation: Option<AssetAllocation>,
    ) -> Result<(), PluginError> {
        if let Some(allocation) = allocation {
            free(store, dealloc, allocation.ptr as usize, allocation.len, 8)?;
        }
        Ok(())
    }

    fn ensure_disjoint_guest_spans(spans: &[(usize, usize)]) -> Result<(), PluginError> {
        let mut ranges = Vec::new();
        ranges.try_reserve_exact(spans.len()).map_err(|error| {
            PluginError::Resource(format!("cannot validate Guest allocation spans: {error}"))
        })?;
        for (start, len) in spans {
            let end = start
                .checked_add(*len)
                .ok_or_else(|| PluginError::Runtime("Guest allocation span overflow".into()))?;
            if *start == 0 || *len == 0 {
                return Err(PluginError::Runtime(
                    "Guest returned an empty allocation span".into(),
                ));
            }
            if ranges
                .iter()
                .any(|(old_start, old_end)| *start < *old_end && end > *old_start)
            {
                return Err(PluginError::Runtime(
                    "Guest allocations overlap Host request, Event, or audio buffers".into(),
                ));
            }
            ranges.push((*start, end));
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
pub use runtime::{
    InstrumentInstanceV2, PublicPluginInstance as PluginInstance,
    PublicPluginRuntime as PluginRuntime,
};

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

    fn temporary_v2_bundle(wasm: &[u8], id: &str, memory_bytes: u32) -> PathBuf {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let serial = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "functone-cy7c2a-{id}-{}-{serial}",
            std::process::id()
        ));
        std::fs::create_dir(&root).unwrap();
        std::fs::write(root.join("plugin.wasm"), wasm).unwrap();
        let hash = format!("{:x}", Sha256::digest(wasm));
        let manifest = format!(
            r#"{{"manifest_version":2,"plugin_id":"org.functone.test.{id}","plugin_version":"1.0.0","abi_version":2,"module":"plugin.wasm","sha256":"{hash}","kind":"instrument","events":["note_on","note_off","strike","choke","reset","all_notes_off"],"audio":{{"inputs":[],"outputs":[{{"id":"audio","channel_count":1,"channel_layout":"mono","sample_format":"q4_28_planar_i32_le"}}]}},"parameters":[],"queries":[],"resources":{{"guest_memory_bytes":{memory_bytes},"max_block_frames":4096,"max_events_per_block":1024,"max_assets_bytes":0}}}}"#
        );
        std::fs::write(root.join("plugin.json"), manifest).unwrap();
        root
    }

    fn v2_test_guest(process_body: &str, memory_pages: u32) -> Vec<u8> {
        v2_test_guest_with_lifecycle(
            "i32.const 123",
            process_body,
            "i32.const 0",
            "i32.const 0",
            memory_pages,
        )
    }

    fn temporary_v3_bundle(
        wasm: &[u8],
        id: &str,
        data_assets: serde_json::Value,
        max_assets_bytes: u32,
    ) -> PathBuf {
        let root = temporary_v2_bundle(wasm, id, 64 * 1024);
        let path = root.join("plugin.json");
        let mut manifest: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        manifest["manifest_version"] = serde_json::json!(3);
        manifest["resources"]["max_assets_bytes"] = serde_json::json!(max_assets_bytes);
        manifest["data_assets"] = data_assets;
        std::fs::write(path, serde_json::to_vec(&manifest).unwrap()).unwrap();
        root
    }

    fn sample_data_declaration(
        id: &str,
        name: &str,
        kind: u32,
        required: bool,
        max_bytes: u32,
        sha256: Option<String>,
    ) -> serde_json::Value {
        let mut declaration = serde_json::json!({
            "id": id,
            "name": name,
            "kind": kind,
            "media_type": "application/octet-stream",
            "format": "test_blob",
            "format_version": 1,
            "required": required,
            "max_bytes": max_bytes
        });
        if let Some(sha256) = sha256 {
            declaration["sha256"] = serde_json::json!(sha256);
        }
        declaration
    }

    fn v2_test_guest_with_memory_grow() -> Vec<u8> {
        wat::parse_str(
            r#"(module
              (memory (export "memory") 1 2)
              (global $heap (mut i32) (i32.const 1024))
              (func (export "functone_abi_version") (result i32) i32.const 2)
              (func (export "functone_alloc") (param $size i32) (param $align i32) (result i32) (local $ptr i32)
                global.get $heap local.get $align i32.const 1 i32.sub i32.add
                local.get $align i32.const 1 i32.sub i32.const -1 i32.xor i32.and
                local.tee $ptr local.get $size i32.add global.set $heap local.get $ptr)
              (func (export "functone_dealloc") (param i32 i32 i32) (result i32) i32.const 0)
              (func (export "functone_v2_instrument_create") (param i32 i32) (result i32) i32.const 123)
              (func (export "functone_v2_process") (param i32 i32) (result i32) i32.const 1 memory.grow drop i32.const 0)
              (func (export "functone_v2_reset") (param i32 i32) (result i32) i32.const 0)
              (func (export "functone_v2_instrument_destroy") (param i32 i32) (result i32) i32.const 0))"#,
        )
        .unwrap()
    }

    #[test]
    fn process_fuel_histogram_percentiles_are_bounded_and_nearest_rank() {
        let mut diagnostics = PluginExecutionDiagnostics::new();
        assert_eq!(diagnostics.percentile_estimate(5_000), None);
        for fuel in [0, 4, 5, 5] {
            diagnostics.record_process(fuel, 8, 1, 2).unwrap();
        }
        assert_eq!(diagnostics.process_fuel_min, Some(0));
        assert_eq!(diagnostics.process_fuel_max, Some(5));
        assert_eq!(diagnostics.process_fuel_total, 14);
        assert_eq!(diagnostics.processed_frames, 32);
        assert_eq!(diagnostics.process_fuel_histogram.len(), 65);
        assert_eq!(
            diagnostics.percentile_estimate(5_000).unwrap().nearest_rank,
            2
        );
        assert_eq!(
            diagnostics.percentile_estimate(9_500).unwrap().nearest_rank,
            4
        );
        assert_eq!(
            diagnostics.percentile_estimate(9_900).unwrap().nearest_rank,
            4
        );
        assert!(diagnostics.percentile_estimate(9_000).is_none());
        let mut upper = PluginExecutionDiagnostics::new();
        upper.record_process(u64::MAX, 1, 1, 1).unwrap();
        assert_eq!(
            upper.percentile_estimate(9_900).unwrap().upper_bound,
            u64::MAX
        );
    }

    #[test]
    fn detailed_v2_diagnostics_observe_memory_growth_and_simultaneous_instances() {
        let wasm = v2_test_guest_with_memory_grow();
        let root = temporary_v2_bundle(&wasm, "diagnostics-memory-growth", 128 * 1024);
        let bundle = validate_bundle_v2(&root).unwrap();
        let ledger = PluginFuelLedger::with_diagnostics(true);
        let runtime = PluginRuntime::new(ledger.clone()).unwrap();
        let mut first = runtime
            .instantiate_instrument_v2_with_budget_key(
                &bundle,
                v2_create_config(),
                InstrumentFuelPolicyV2::default(),
                "shared-node",
            )
            .unwrap();
        let mut second = runtime
            .instantiate_instrument_v2_with_budget_key(
                &bundle,
                v2_create_config(),
                InstrumentFuelPolicyV2::default(),
                "shared-node",
            )
            .unwrap();
        assert_eq!(
            ledger
                .snapshot()
                .diagnostics
                .as_ref()
                .unwrap()
                .project_peak_aggregate_linear_memory_bytes,
            2 * 65_536
        );
        assert_eq!(
            ledger
                .snapshot()
                .diagnostics
                .as_ref()
                .unwrap()
                .manifest_reserved_guest_memory_bytes,
            2 * 128 * 1024
        );
        assert_eq!(
            ledger.inner.lock().unwrap().v2_instrument_usage["shared-node"].instance_count,
            2
        );
        first.process(&[], 16).unwrap();
        let grown = first.fuel_usage().diagnostics.unwrap();
        assert_eq!(grown.initial_committed_linear_memory_bytes, Some(65_536));
        assert_eq!(grown.maximum_observed_linear_memory_bytes, Some(131_072));
        assert_eq!(grown.final_linear_memory_bytes, Some(131_072));
        assert_eq!(grown.successful_process_calls, 1);
        assert_eq!(grown.processed_frames, 16);
        let project = ledger.snapshot().diagnostics.unwrap();
        assert_eq!(
            project.project_peak_aggregate_linear_memory_bytes,
            131_072 + 65_536
        );
        assert_eq!(project.processed_frames, 16);
        first.destroy().unwrap();
        second.destroy().unwrap();
        drop(first);
        drop(second);
        assert_eq!(
            ledger
                .snapshot()
                .diagnostics
                .unwrap()
                .final_linear_memory_bytes,
            Some(0)
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn detailed_diagnostics_do_not_change_process_pcm_or_fuel() {
        let wasm = v2_test_guest("i32.const 0", 1);
        let root = temporary_v2_bundle(&wasm, "diagnostics-transparent", 64 * 1024);
        let bundle = validate_bundle_v2(&root).unwrap();
        let render = |enabled| {
            let ledger = PluginFuelLedger::with_diagnostics(enabled);
            let runtime = PluginRuntime::new(ledger.clone()).unwrap();
            let mut instance = runtime
                .instantiate_instrument_v2(
                    &bundle,
                    v2_create_config(),
                    InstrumentFuelPolicyV2::default(),
                )
                .unwrap();
            let pcm = instance.process(&[], 64).unwrap();
            instance.destroy().unwrap();
            (pcm, instance.fuel_usage())
        };
        let (plain_pcm, plain_usage) = render(false);
        let (detailed_pcm, detailed_usage) = render(true);
        assert_eq!(plain_pcm, detailed_pcm);
        assert_eq!(plain_usage.total_consumed, detailed_usage.total_consumed);
        assert!(plain_usage.diagnostics.is_none());
        let detailed = detailed_usage.diagnostics.unwrap();
        assert_eq!(detailed.successful_process_calls, 1);
        assert_eq!(detailed.processed_frames, 64);
        assert_eq!(detailed.process_fuel_total, detailed_usage.process_fuel);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn detailed_diagnostics_record_failed_process_without_inventing_frames() {
        let wasm = v2_test_guest(
            "(local $i i32) i32.const 0 local.set $i loop $burn local.get $i i32.const 1 i32.add local.tee $i i32.const 5000000 i32.lt_u br_if $burn end i32.const 0",
            1,
        );
        let root = temporary_v2_bundle(&wasm, "diagnostics-process-trap", 64 * 1024);
        let bundle = validate_bundle_v2(&root).unwrap();
        let ledger = PluginFuelLedger::with_diagnostics(true);
        let runtime = PluginRuntime::new(ledger.clone()).unwrap();
        let mut instance = runtime
            .instantiate_instrument_v2(
                &bundle,
                v2_create_config(),
                InstrumentFuelPolicyV2 {
                    process_fuel_per_frame: None,
                    ..InstrumentFuelPolicyV2::default()
                },
            )
            .unwrap();
        assert!(instance.process(&[], 64).is_err());
        let usage = instance.fuel_usage();
        let diagnostics = usage.diagnostics.unwrap();
        assert_eq!(diagnostics.process_attempts, 1);
        assert_eq!(diagnostics.failed_process_calls, 1);
        assert_eq!(diagnostics.successful_process_calls, 0);
        assert_eq!(diagnostics.processed_frames, 0);
        assert_eq!(diagnostics.process_fuel_total, 0);
        assert!(usage.process_fuel > 0, "actual Trap Fuel should be counted");
        assert!(instance.is_poisoned());
        let _ = std::fs::remove_dir_all(root);
    }

    fn v2_test_guest_with_lifecycle(
        create_body: &str,
        process_body: &str,
        reset_body: &str,
        destroy_body: &str,
        memory_pages: u32,
    ) -> Vec<u8> {
        wat::parse_str(format!(
            r#"(module
              (memory (export "memory") {memory_pages})
              (global $heap (mut i32) (i32.const 1024))
              (global $process_count (mut i32) (i32.const 0))
              (func (export "functone_abi_version") (result i32) i32.const 2)
              (func (export "functone_alloc") (param $size i32) (param $align i32) (result i32) (local $ptr i32)
                global.get $heap local.get $align i32.const 1 i32.sub i32.add
                local.get $align i32.const 1 i32.sub i32.const -1 i32.xor i32.and
                local.tee $ptr local.get $size i32.add global.set $heap local.get $ptr)
              (func (export "functone_dealloc") (param i32 i32 i32) (result i32) i32.const 0)
              (func (export "functone_v2_instrument_create") (param i32 i32) (result i32) {create_body})
              (func (export "functone_v2_process") (param i32 i32) (result i32) {process_body})
              (func (export "functone_v2_reset") (param i32 i32) (result i32) {reset_body})
              (func (export "functone_v2_instrument_destroy") (param i32 i32) (result i32) {destroy_body}))"#
        ))
        .unwrap()
    }

    fn v2_create_config() -> InstrumentCreateConfigV2 {
        InstrumentCreateConfigV2 {
            sample_rate_hz: 48_000,
            maximum_block_frames: 4096,
            instance_seed: 77,
            parameters: PluginParameterSet::new(),
            assets: Vec::new(),
        }
    }

    fn temporary_v2_audio_bundle(wasm: &[u8], id: &str, kind: &str) -> PathBuf {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let serial = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "functone-cy7c5a-{id}-{}-{serial}",
            std::process::id()
        ));
        std::fs::create_dir(&root).unwrap();
        std::fs::write(root.join("plugin.wasm"), wasm).unwrap();
        let hash = format!("{:x}", Sha256::digest(wasm));
        let manifest = format!(
            r#"{{"manifest_version":2,"plugin_id":"org.functone.test.{id}","plugin_version":"1.0.0","abi_version":2,"module":"plugin.wasm","sha256":"{hash}","kind":"{kind}","events":["reset"],"audio":{{"inputs":[{{"id":"in","channel_count":1,"channel_layout":"mono","sample_format":"q4_28_planar_i32_le"}}],"outputs":[{{"id":"out","channel_count":1,"channel_layout":"mono","sample_format":"q4_28_planar_i32_le"}}]}},"parameters":[],"queries":[],"resources":{{"guest_memory_bytes":4194304,"max_block_frames":4096,"max_events_per_block":1024,"max_assets_bytes":0}}}}"#
        );
        std::fs::write(root.join("plugin.json"), manifest).unwrap();
        root
    }

    fn temporary_v2_stereo_bundle(wasm: &[u8], id: &str, kind: &str) -> PathBuf {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let serial = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "functone-cy7c6c1-{id}-{}-{serial}",
            std::process::id()
        ));
        std::fs::create_dir(&root).unwrap();
        std::fs::write(root.join("plugin.wasm"), wasm).unwrap();
        let hash = format!("{:x}", Sha256::digest(wasm));
        let input = if kind == "instrument" {
            String::new()
        } else {
            r#"{"id":"in","channel_count":2,"channel_layout":"stereo_lr","sample_format":"q4_28_planar_i32_le"}"#.into()
        };
        let inputs = if input.is_empty() {
            "[]".to_string()
        } else {
            format!("[{input}]")
        };
        let manifest = format!(
            r#"{{"manifest_version":2,"plugin_id":"org.functone.test.{id}","plugin_version":"1.0.0","abi_version":2,"module":"plugin.wasm","sha256":"{hash}","kind":"{kind}","events":["reset"],"audio":{{"inputs":{inputs},"outputs":[{{"id":"out","channel_count":2,"channel_layout":"stereo_lr","sample_format":"q4_28_planar_i32_le"}}]}},"parameters":[],"queries":[],"resources":{{"guest_memory_bytes":4194304,"max_block_frames":4096,"max_events_per_block":1024,"max_assets_bytes":0}}}}"#
        );
        std::fs::write(root.join("plugin.json"), manifest).unwrap();
        root
    }

    fn v2_stereo_guest(effect: bool) -> Vec<u8> {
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
                local.get $output local.get $index i32.const 4 i32.mul i32.add
                  local.get $left local.get $right i32.const 2 i32.div_s i32.add i32.store
                local.get $output local.get $frames i32.const 4 i32.mul i32.add local.get $index i32.const 4 i32.mul i32.add
                  local.get $right local.get $left i32.const 2 i32.div_s i32.sub i32.store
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
                local.get $output local.get $index i32.const 4 i32.mul i32.add
                  local.get $start local.get $index i32.add i32.const 100 i32.add i32.store
                local.get $output local.get $frames i32.const 4 i32.mul i32.add local.get $index i32.const 4 i32.mul i32.add
                  local.get $start local.get $index i32.add i32.const 10000 i32.add i32.store
                local.get $index i32.const 1 i32.add local.set $index br $samples
              end end i32.const 0)"#
        };
        let wat = format!(
            r#"(module
              (memory (export "memory") 64)
              (global $heap (mut i32) (i32.const 1024))
              (func (export "functone_abi_version") (result i32) i32.const 2)
              (func (export "functone_alloc") (param $size i32) (param $align i32) (result i32) (local $ptr i32)
                global.get $heap local.get $align i32.const 1 i32.sub i32.add
                local.get $align i32.const 1 i32.sub i32.const -1 i32.xor i32.and
                local.tee $ptr local.get $size i32.add global.set $heap local.get $ptr)
              (func (export "functone_dealloc") (param i32 i32 i32) (result i32) i32.const 0)
              (func (export "functone_v2_instrument_create") (param $req i32) (param i32) (result i32)
                local.get $req i32.load offset=24 i32.const 2 i32.ne
                if i32.const 0 return end
                local.get $req i32.load offset=28 i32.const 2 i32.ne
                if i32.const 0 return end i32.const 71)
              {process}
              (func (export "functone_v2_reset") (param i32 i32) (result i32) i32.const 0)
              (func (export "functone_v2_instrument_destroy") (param i32 i32) (result i32) i32.const 0))"#
        );
        wat::parse_str(wat).unwrap()
    }

    #[test]
    fn cy7c6c1_stereo_instrument_is_persistent_planar_and_partition_invariant() {
        let wasm = v2_stereo_guest(false);
        let root = temporary_v2_stereo_bundle(&wasm, "stereo-instrument", "instrument");
        let bundle = validate_bundle_v2(&root).unwrap();
        let mut hashes = std::collections::BTreeSet::new();
        let expected = (0..8192_i32)
            .map(|frame| 100 + frame)
            .chain((0..8192_i32).map(|frame| 10_000 + frame))
            .collect::<Vec<_>>();
        for block_frames in [256_u32, 512, 1024, 2048, 4096] {
            let ledger = PluginFuelLedger::default();
            let runtime = PluginRuntime::new(ledger).unwrap();
            let mut config = v2_create_config();
            config.maximum_block_frames = block_frames;
            let mut instance = runtime
                .instantiate_instrument_v2_with_layout(
                    &bundle,
                    config,
                    AudioChannelLayoutV2::Stereo,
                    InstrumentFuelPolicyV2::default(),
                )
                .unwrap();
            assert_eq!(instance.channel_layout(), AudioChannelLayoutV2::Stereo);
            let mut left = Vec::new();
            let mut right = Vec::new();
            let mut frame = 0_u64;
            while frame < 8192 {
                let count = (8192 - frame).min(u64::from(block_frames)) as u32;
                let block_end = frame + u64::from(count);
                let events = [256_u64, 512, 4096]
                    .into_iter()
                    .filter(|event_frame| *event_frame >= frame && *event_frame < block_end)
                    .map(|event_frame| functone_plugin_api::v2::Event {
                        sample_offset: (event_frame - frame) as u32,
                        event_type: functone_plugin_api::v2::EventType::Reset,
                        sequence: 0,
                        note_id: 0,
                        payload0: 0,
                        payload1: 0,
                        payload2: 0,
                    })
                    .collect::<Vec<_>>();
                let block = instance.process(&events, count).unwrap();
                left.extend_from_slice(&block[..count as usize]);
                right.extend_from_slice(&block[count as usize..]);
                frame += u64::from(count);
            }
            let output = left.into_iter().chain(right).collect::<Vec<_>>();
            assert_eq!(output, expected);
            assert_eq!(instance.frame_clock(), 8192);
            let bytes = output
                .iter()
                .flat_map(|sample| sample.to_le_bytes())
                .collect::<Vec<_>>();
            hashes.insert(format!("{:x}", Sha256::digest(bytes)));
            instance.reset().unwrap();
            assert_eq!(instance.frame_clock(), 0);
            assert_eq!(
                instance.process(&[], 4).unwrap(),
                vec![100, 101, 102, 103, 10_000, 10_001, 10_002, 10_003]
            );
            instance.destroy().unwrap();
        }
        assert_eq!(hashes.len(), 1);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn cy7c6c1_stereo_audio_effect_preserves_planar_order_and_input() {
        let wasm = v2_stereo_guest(true);
        let root = temporary_v2_stereo_bundle(&wasm, "stereo-effect", "effect");
        let bundle = validate_bundle_v2(&root).unwrap();
        let runtime = PluginRuntime::new(PluginFuelLedger::default()).unwrap();
        let mut plugin = runtime
            .instantiate_audio_v2_with_layout(
                &bundle,
                v2_create_config(),
                AudioChannelLayoutV2::Stereo,
                InstrumentFuelPolicyV2::default(),
            )
            .unwrap();
        let input = vec![2, 4, 6, 10, 12, 14];
        let before = input.clone();
        let output = plugin.process_with_input(Some(&input), &[], 3).unwrap();
        assert_eq!(output, vec![7, 10, 13, 9, 10, 11]);
        assert_eq!(input, before, "Guest writes must not mutate Host input");
        assert_eq!(plugin.frame_clock(), 3);
        assert!(
            plugin
                .process_with_input(Some(&input[..3]), &[], 3)
                .is_err()
        );
        plugin.destroy().unwrap();

        assert!(plugin.process_with_input(Some(&input), &[], 3).is_err());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn cy7c6c1_stereo_requires_manifest_shape_and_diagnostics_do_not_change_audio_or_fuel() {
        let wasm = v2_stereo_guest(true);
        let root = temporary_v2_stereo_bundle(&wasm, "stereo-shape", "effect");
        let bundle = validate_bundle_v2(&root).unwrap();
        let mono_runtime = PluginRuntime::new(PluginFuelLedger::default()).unwrap();
        assert!(
            mono_runtime
                .instantiate_audio_v2(
                    &bundle,
                    v2_create_config(),
                    InstrumentFuelPolicyV2::default()
                )
                .is_err()
        );

        let mismatched_root = temporary_v2_stereo_bundle(&wasm, "stereo-mismatch", "effect");
        let manifest_path = mismatched_root.join("plugin.json");
        let mut manifest: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&manifest_path).unwrap()).unwrap();
        manifest["audio"]["inputs"][0]["channel_count"] = 1.into();
        manifest["audio"]["inputs"][0]["channel_layout"] = "mono".into();
        std::fs::write(&manifest_path, serde_json::to_vec(&manifest).unwrap()).unwrap();
        let mismatched = validate_bundle_v2(&mismatched_root).unwrap();
        let mismatch_ledger = PluginFuelLedger::default();
        let mismatch_runtime = PluginRuntime::new(mismatch_ledger.clone()).unwrap();
        assert!(
            mismatch_runtime
                .instantiate_audio_v2_with_layout(
                    &mismatched,
                    v2_create_config(),
                    AudioChannelLayoutV2::Stereo,
                    InstrumentFuelPolicyV2::default()
                )
                .is_err()
        );
        assert_eq!(mismatch_ledger.snapshot().create_fuel, 0);
        let _ = std::fs::remove_dir_all(mismatched_root);

        let mut runs = Vec::new();
        for detailed in [false, true] {
            let ledger = PluginFuelLedger::with_diagnostics(detailed);
            let runtime = PluginRuntime::new(ledger.clone()).unwrap();
            let mut plugin = runtime
                .instantiate_audio_v2_with_layout(
                    &bundle,
                    v2_create_config(),
                    AudioChannelLayoutV2::Stereo,
                    InstrumentFuelPolicyV2::default(),
                )
                .unwrap();
            let input = vec![1 << 20, 2 << 20, 3 << 20, 9 << 20, 10 << 20, 11 << 20];
            let output = plugin.process_with_input(Some(&input), &[], 3).unwrap();
            plugin.destroy().unwrap();
            runs.push((output, ledger.snapshot()));
        }
        assert_eq!(runs[0].0, runs[1].0);
        assert_eq!(runs[0].1.total_consumed, runs[1].1.total_consumed);
        let diagnostics = runs[1].1.diagnostics.as_ref().unwrap();
        assert_eq!(diagnostics.processed_frames, 3);
        assert_eq!(diagnostics.processed_channel_frames, 6);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn cy7c6c1_mono_api_rejects_stereo_create_before_guest_create() {
        let wasm = v2_stereo_guest(false);
        let root = temporary_v2_stereo_bundle(&wasm, "stereo-mono-reject", "instrument");
        let bundle = validate_bundle_v2(&root).unwrap();
        let ledger = PluginFuelLedger::default();
        let runtime = PluginRuntime::new(ledger.clone()).unwrap();
        assert!(
            runtime
                .instantiate_instrument_v2(
                    &bundle,
                    v2_create_config(),
                    InstrumentFuelPolicyV2::default()
                )
                .is_err()
        );
        assert_eq!(ledger.snapshot().create_fuel, 0);
        let _ = std::fs::remove_dir_all(root);
    }

    fn v2_feedback_audio_guest(tamper_input_descriptor: bool) -> Vec<u8> {
        let wat = r#"(module
              (memory (export "memory") 64)
              (global $heap (mut i32) (i32.const 1024))
              (global $clock (mut i64) (i64.const 0))
              (global $delay (mut i32) (i32.const 0))
              (func (export "functone_abi_version") (result i32) i32.const 2)
              (func (export "functone_alloc") (param $size i32) (param $align i32) (result i32) (local $ptr i32)
                global.get $heap local.get $align i32.const 1 i32.sub i32.add
                local.get $align i32.const 1 i32.sub i32.const -1 i32.xor i32.and
                local.tee $ptr local.get $size i32.add global.set $heap local.get $ptr)
              (func (export "functone_dealloc") (param i32 i32 i32) (result i32) i32.const 0)
              (func (export "functone_v2_instrument_create") (param i32 i32) (result i32)
                i32.const 0 global.set $delay i64.const 0 global.set $clock i32.const 71)
              (func (export "functone_v2_process") (param $req i32) (param i32) (result i32)
                (local $count i32) (local $input i32) (local $output i32) (local $index i32) (local $x i32)
                (local $event_ptr i32) (local $event_count i32) (local $event_i i32)
                local.get $req i32.load offset=20 i64.extend_i32_u global.get $clock i64.ne
                if i32.const 3 return end
                local.get $req i32.load offset=28 local.set $count
                local.get $req i32.load offset=32 local.set $event_ptr
                local.get $req i32.load offset=36 local.set $event_count
                local.get $req i32.load offset=40 i32.load offset=16 local.set $input
                local.get $req i32.load offset=48 i32.load offset=16 local.set $output
                i32.const 0 local.set $index
                block $done loop $samples
                  local.get $index local.get $count i32.ge_u br_if $done
                  i32.const 0 local.set $event_i
                  block $events_done loop $events
                    local.get $event_i local.get $event_count i32.ge_u br_if $events_done
                    local.get $event_ptr local.get $event_i i32.const 48 i32.mul i32.add
                    local.tee $x i32.load
                    local.get $index i32.eq
                    if
                      local.get $x i32.load16_u offset=4 i32.const 9 i32.eq
                      if i32.const 0 global.set $delay end
                    end
                    local.get $event_i i32.const 1 i32.add local.set $event_i br $events
                  end end
                  local.get $input local.get $index i32.const 4 i32.mul i32.add i32.load local.set $x
                  local.get $output local.get $index i32.const 4 i32.mul i32.add
                    local.get $x global.get $delay i32.const 2 i32.div_s i32.add i32.store
                  local.get $output local.get $index i32.const 4 i32.mul i32.add i32.load global.set $delay
                  local.get $index i32.const 1 i32.add local.set $index br $samples
                end end
                global.get $clock local.get $count i64.extend_i32_u i64.add global.set $clock
                __TAMPER__
                i32.const 0)
              (func (export "functone_v2_reset") (param i32 i32) (result i32)
                i32.const 0 global.set $delay i64.const 0 global.set $clock i32.const 0)
              (func (export "functone_v2_instrument_destroy") (param i32 i32) (result i32) i32.const 0))"#;
        let tamper = if tamper_input_descriptor {
            "local.get $req i32.load offset=40 i32.const 2 i32.store"
        } else {
            ""
        };
        let wat = wat.replace("__TAMPER__", tamper);
        let wasm = wat::parse_str(wat).unwrap();
        #[cfg(feature = "wasmtime")]
        wasmtime::Module::new(&wasmtime::Engine::default(), &wasm).unwrap();
        wasm
    }

    fn feedback_reference(
        input: &[i32],
        state: &mut functone_plugin_sdk::v2::FeedbackDelay,
    ) -> Vec<i32> {
        input.iter().map(|sample| state.process(*sample)).collect()
    }

    #[test]
    fn cy7c5a_mono_audio_input_is_stateful_exact_and_partition_invariant() {
        let wasm = v2_feedback_audio_guest(false);
        let root = temporary_v2_audio_bundle(&wasm, "effect", "effect");
        let effect = validate_bundle_v2(&root).unwrap();
        let ledger = PluginFuelLedger::default();
        let runtime = PluginRuntime::new(ledger.clone()).unwrap();
        let invalid_ports_root = temporary_v2_audio_bundle(&wasm, "extra-input", "effect");
        let invalid_manifest_path = invalid_ports_root.join("plugin.json");
        let mut invalid_manifest: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&invalid_manifest_path).unwrap()).unwrap();
        let input_port = invalid_manifest["audio"]["inputs"][0].clone();
        let mut second_input = input_port;
        second_input["id"] = serde_json::Value::String("side".into());
        invalid_manifest["audio"]["inputs"]
            .as_array_mut()
            .unwrap()
            .push(second_input);
        std::fs::write(
            &invalid_manifest_path,
            serde_json::to_vec(&invalid_manifest).unwrap(),
        )
        .unwrap();
        let invalid_ports = validate_bundle_v2(&invalid_ports_root).unwrap();
        assert!(
            runtime
                .instantiate_audio_v2(
                    &invalid_ports,
                    v2_create_config(),
                    InstrumentFuelPolicyV2::default()
                )
                .is_err()
        );
        let _ = std::fs::remove_dir_all(invalid_ports_root);
        let mut plugin = runtime
            .instantiate_audio_v2(
                &effect,
                v2_create_config(),
                InstrumentFuelPolicyV2::default(),
            )
            .unwrap();
        assert!(plugin.process(&[], 8).is_err());
        assert!(plugin.process_with_input(Some(&[0; 7]), &[], 8).is_err());
        let mut input = vec![0; 4096];
        input[0] = 1 << 28;
        let input_before = input.clone();
        let mut reference = functone_plugin_sdk::v2::FeedbackDelay::default();
        let expected = feedback_reference(&input, &mut reference);
        let actual = plugin.process_with_input(Some(&input), &[], 4096).unwrap();
        assert_eq!(actual, expected);
        let raw_pcm = actual
            .iter()
            .flat_map(|sample| sample.to_le_bytes())
            .collect::<Vec<_>>();
        assert_eq!(
            format!("{:x}", Sha256::digest(&raw_pcm)),
            "088f5aef63228a3f8749ad46b40c16182f6ce1a44c9bc08603072db847cf9680"
        );
        assert_eq!(input, input_before);
        assert!(actual[1] != 0, "feedback tail vanished with silent input");
        plugin.reset().unwrap();
        assert_eq!(plugin.frame_clock(), 0);
        let mut reset_reference = functone_plugin_sdk::v2::FeedbackDelay::default();
        assert_eq!(
            plugin
                .process_with_input(Some(&input[..64]), &[], 64)
                .unwrap(),
            feedback_reference(&input[..64], &mut reset_reference)
        );
        plugin.destroy().unwrap();
        drop(plugin);

        let mut event_instance = runtime
            .instantiate_audio_v2(
                &effect,
                v2_create_config(),
                InstrumentFuelPolicyV2::default(),
            )
            .unwrap();
        let mut event_state = functone_plugin_sdk::v2::FeedbackDelay::default();
        let first_input = [1 << 28; 8];
        assert_eq!(
            event_instance
                .process_with_input(Some(&first_input), &[], 8)
                .unwrap(),
            feedback_reference(&first_input, &mut event_state)
        );
        let reset_event = functone_plugin_api::v2::Event {
            sample_offset: 4,
            event_type: functone_plugin_api::v2::EventType::Reset,
            sequence: 0,
            note_id: 0,
            payload0: 0,
            payload1: 0,
            payload2: 0,
        };
        let silent = [0; 8];
        let mut expected_after_event = Vec::new();
        for (index, sample) in silent.iter().enumerate() {
            if index == 4 {
                event_state.reset();
            }
            expected_after_event.push(event_state.process(*sample));
        }
        assert_eq!(
            event_instance
                .process_with_input(Some(&silent), &[reset_event], 8)
                .unwrap(),
            expected_after_event
        );
        assert_eq!(event_instance.frame_clock(), 16, "Reset Event keeps clock");
        event_instance.destroy().unwrap();
        drop(event_instance);

        let resonator_root = temporary_v2_audio_bundle(&wasm, "resonator", "resonator");
        let resonator = validate_bundle_v2(&resonator_root).unwrap();
        let mut resonator_instance = runtime
            .instantiate_audio_v2(
                &resonator,
                v2_create_config(),
                InstrumentFuelPolicyV2::default(),
            )
            .unwrap();
        let expected_resonator = feedback_reference(
            &input[..64],
            &mut functone_plugin_sdk::v2::FeedbackDelay::default(),
        );
        assert_eq!(
            resonator_instance
                .process_with_input(Some(&input[..64]), &[], 64)
                .unwrap(),
            expected_resonator
        );
        resonator_instance.destroy().unwrap();
        drop(resonator_instance);
        let _ = std::fs::remove_dir_all(resonator_root);

        for block_size in [1_u32, 64, 512, 2048, 4096] {
            let mut partitioned = runtime
                .instantiate_audio_v2(
                    &effect,
                    v2_create_config(),
                    InstrumentFuelPolicyV2::default(),
                )
                .unwrap();
            let mut state = functone_plugin_sdk::v2::FeedbackDelay::default();
            let mut offset = 0;
            let mut output = Vec::new();
            while offset < input.len() {
                let end = (offset + block_size as usize).min(input.len());
                output.extend(
                    partitioned
                        .process_with_input(Some(&input[offset..end]), &[], (end - offset) as u32)
                        .unwrap(),
                );
                let _reference_partition = feedback_reference(&input[offset..end], &mut state);
                offset = end;
            }
            assert_eq!(output, expected, "block size {block_size}");
            partitioned.destroy().unwrap();
            drop(partitioned);
        }
        assert!(ledger.snapshot().process_fuel > 0);
        assert_eq!(runtime.instrument_usage_v2().active_instances, 0);

        let bad_wasm = v2_feedback_audio_guest(true);
        let bad_root = temporary_v2_audio_bundle(&bad_wasm, "bad-input-desc", "effect");
        let bad_bundle = validate_bundle_v2(&bad_root).unwrap();
        let mut poisoned = runtime
            .instantiate_audio_v2(
                &bad_bundle,
                v2_create_config(),
                InstrumentFuelPolicyV2::default(),
            )
            .unwrap();
        assert!(
            poisoned
                .process_with_input(Some(&input[..64]), &[], 64)
                .is_err()
        );
        assert!(poisoned.reset().is_err());
        drop(poisoned);
        let mut survivor = runtime
            .instantiate_audio_v2(
                &effect,
                v2_create_config(),
                InstrumentFuelPolicyV2::default(),
            )
            .unwrap();
        assert_eq!(
            survivor
                .process_with_input(Some(&input[..64]), &[], 64)
                .unwrap(),
            feedback_reference(
                &input[..64],
                &mut functone_plugin_sdk::v2::FeedbackDelay::default()
            )
        );
        survivor.destroy().unwrap();
        drop(survivor);
        assert_eq!(runtime.instrument_usage_v2().active_instances, 0);
        let _ = std::fs::remove_dir_all(bad_root);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn cy7c5a_standalone_sdk_guest_bundle_runs_as_effect_and_resonator() {
        let bundle_path =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/cy7c5a-audio-probe/bundle");
        let effect = validate_bundle_v2(&bundle_path).unwrap();
        let ledger = PluginFuelLedger::default();
        let runtime = PluginRuntime::new(ledger.clone()).unwrap();
        runtime.validate_module_structure_v2(&effect).unwrap();
        let mut instance = runtime
            .instantiate_audio_v2(
                &effect,
                v2_create_config(),
                InstrumentFuelPolicyV2::default(),
            )
            .unwrap();
        let mut input = vec![0; 1024];
        input[0] = 1 << 28;
        let mut reference = functone_plugin_sdk::v2::FeedbackDelay::default();
        let expected = feedback_reference(&input, &mut reference);
        let first = instance
            .process_with_input(Some(&input[..64]), &[], 64)
            .unwrap();
        let second = instance
            .process_with_input(Some(&input[64..]), &[], 960)
            .unwrap();
        assert_eq!(
            first.into_iter().chain(second).collect::<Vec<_>>(),
            expected
        );
        let reset_event = functone_plugin_api::v2::Event {
            sample_offset: 0,
            event_type: functone_plugin_api::v2::EventType::Reset,
            sequence: 0,
            note_id: 0,
            payload0: 0,
            payload1: 0,
            payload2: 0,
        };
        assert_eq!(
            instance
                .process_with_input(Some(&[0; 64]), &[reset_event], 64)
                .unwrap(),
            vec![0; 64]
        );
        assert_eq!(instance.frame_clock(), 1088, "Reset Event preserves clock");
        instance.destroy().unwrap();
        drop(instance);

        let resonator_root =
            temporary_v2_audio_bundle(&effect.module_bytes, "standalone-resonator", "resonator");
        let resonator = validate_bundle_v2(&resonator_root).unwrap();
        let mut instance = runtime
            .instantiate_audio_v2(
                &resonator,
                v2_create_config(),
                InstrumentFuelPolicyV2::default(),
            )
            .unwrap();
        assert_eq!(
            instance
                .process_with_input(Some(&input), &[], 1024)
                .unwrap(),
            expected
        );
        instance.destroy().unwrap();
        drop(instance);
        let usage = ledger.snapshot();
        eprintln!(
            "cy7c5a guest module_bytes={} compile_ns={} module_compiles={} create_fuel={} process_fuel={} destroy_fuel={} cache_hits={} reserved_guest_memory_bytes={}",
            effect.module_bytes.len(),
            usage.module_compile_nanoseconds,
            usage.module_compile_count,
            usage.create_fuel,
            usage.process_fuel,
            usage.destroy_fuel,
            usage.module_cache_hits,
            runtime.instrument_usage_v2().reserved_guest_memory_bytes,
        );
        assert!(usage.process_fuel > 0);
        assert!(usage.module_cache_hits > 0);
        let _ = std::fs::remove_dir_all(resonator_root);
    }

    #[test]
    fn v2_manifest_validation_is_separate_strict_and_hash_checked() {
        let wasm = v2_test_guest("i32.const 0", 1);
        let root = temporary_v2_bundle(&wasm, "strict", 64 * 1024);
        let bundle = validate_bundle_v2(&root).unwrap();
        assert_eq!(bundle.manifest.manifest_version, 2);
        assert_eq!(bundle.manifest.abi_version, 2);
        assert!(
            validate_bundle(&root).is_err(),
            "v1 parser accepted v2 Manifest"
        );
        let manifest_path = root.join("plugin.json");
        let original = std::fs::read_to_string(&manifest_path).unwrap();
        std::fs::write(
            &manifest_path,
            original.replace("\"abi_version\":2", "\"abi_version\":1"),
        )
        .unwrap();
        assert!(validate_bundle_v2(&root).is_err());
        std::fs::write(
            &manifest_path,
            original.replace("\"events\":[", "\"events\":[\"note_on\", "),
        )
        .unwrap();
        assert!(
            validate_bundle_v2(&root).is_err(),
            "duplicate Event was accepted"
        );
        let runtime = PluginRuntime::new(PluginFuelLedger::default()).unwrap();
        let effect_manifest = original.replace("\"kind\":\"instrument\"", "\"kind\":\"effect\"");
        std::fs::write(&manifest_path, effect_manifest).unwrap();
        let effect = validate_bundle_v2(&root).unwrap();
        assert!(
            runtime
                .instantiate_instrument_v2(
                    &effect,
                    v2_create_config(),
                    InstrumentFuelPolicyV2::default()
                )
                .is_err()
        );
        let audio_input_manifest = original.replace(
            "\"inputs\":[]",
            "\"inputs\":[{\"id\":\"input\",\"channel_count\":1,\"channel_layout\":\"mono\",\"sample_format\":\"q4_28_planar_i32_le\"}]",
        );
        std::fs::write(&manifest_path, audio_input_manifest).unwrap();
        let input_bundle = validate_bundle_v2(&root).unwrap();
        assert!(
            runtime
                .instantiate_instrument_v2(
                    &input_bundle,
                    v2_create_config(),
                    InstrumentFuelPolicyV2::default()
                )
                .is_err()
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn manifest_v3_validates_declarations_and_reuses_abi_v2_guest_asset_transfer() {
        let _guard = TEST_INSTANCE_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let wasm = v2_test_guest_with_lifecycle(
            r#"local.get 0 i32.load offset=48 i32.load offset=16 i32.load8_u i32.const 42 i32.eq
               if (result i32) i32.const 123 else i32.const 0 end"#,
            "i32.const 0",
            "i32.const 0",
            "i32.const 0",
            1,
        );
        let data = [42_u8];
        let digest = format!("{:x}", Sha256::digest(data));
        let root = temporary_v3_bundle(
            &wasm,
            "static-data-valid",
            serde_json::json!([
                sample_data_declaration(
                    "patch",
                    "Primary Patch",
                    17,
                    true,
                    8,
                    Some(digest.clone())
                ),
                sample_data_declaration("patch-extra", "Alternate Patch", 17, false, 8, None)
            ]),
            16,
        );
        let bundle = validate_bundle_versioned(&root).unwrap();
        let ValidatedBundleVersioned::V3(bundle) = bundle else {
            panic!("expected Manifest v3 dispatch");
        };
        assert_eq!(bundle.manifest.abi_version, 2);
        assert_eq!(bundle.manifest.data_assets.len(), 2);
        assert_eq!(bundle.abi_v2_bundle.module_bytes, wasm);

        let runtime = PluginRuntime::new(PluginFuelLedger::default()).unwrap();
        let mut config = v2_create_config();
        config.assets.push(InstrumentAssetV2 {
            id: "patch".into(),
            kind: 17,
            bytes: data.to_vec(),
        });
        validate_create_assets_v3(&bundle, &config.assets).unwrap();
        let mut instance = runtime
            .instantiate_instrument_v3(&bundle, config, InstrumentFuelPolicyV2::default())
            .unwrap();
        assert_eq!(instance.process(&[], 64).unwrap(), vec![0; 64]);
        instance.destroy().unwrap();

        // Asset kind is a category, not a unique key. Distinct declared IDs
        // may share it; identity and binding are by stable ID.
        let empty_optional = [
            InstrumentAssetV2 {
                id: "patch".into(),
                kind: 17,
                bytes: data.to_vec(),
            },
            InstrumentAssetV2 {
                id: "patch-extra".into(),
                kind: 17,
                bytes: Vec::new(),
            },
        ];
        validate_create_assets_v3(&bundle, &empty_optional).unwrap();
        assert!(validate_create_assets_v3(&bundle, &[]).is_err());
        let duplicate_ids = [
            InstrumentAssetV2 {
                id: "patch".into(),
                kind: 17,
                bytes: data.to_vec(),
            },
            InstrumentAssetV2 {
                id: "patch".into(),
                kind: 17,
                bytes: data.to_vec(),
            },
        ];
        assert!(
            validate_create_assets_v3(&bundle, &duplicate_ids)
                .unwrap_err()
                .to_string()
                .contains("unique safe identifiers")
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn manifest_v3_rejects_invalid_declarations_and_create_asset_sets_before_guest() {
        let _guard = TEST_INSTANCE_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let wasm = v2_test_guest_with_lifecycle(
            "unreachable i32.const 123",
            "i32.const 0",
            "i32.const 0",
            "i32.const 0",
            1,
        );
        let valid_decl = sample_data_declaration("patch", "Primary Patch", 7, true, 8, None);
        let bad_manifests = [
            (
                serde_json::json!([
                    valid_decl.clone(),
                    sample_data_declaration("patch", "Second", 8, false, 8, None)
                ]),
                16,
                "duplicate v3 data id",
            ),
            (
                serde_json::json!([
                    valid_decl.clone(),
                    sample_data_declaration("other", "Primary Patch", 8, false, 8, None)
                ]),
                16,
                "duplicate v3 data name",
            ),
            (
                serde_json::json!([sample_data_declaration(
                    "patch",
                    "Primary Patch",
                    7,
                    true,
                    9,
                    None
                )]),
                8,
                "exceeding resources.max_assets_bytes",
            ),
            (
                serde_json::json!([{
                    "id":"patch", "name":"Primary Patch", "kind":7,
                    "media_type":"bad", "format":"test_blob", "format_version":1,
                    "required":true, "max_bytes":8
                }]),
                8,
                "invalid v3 static data declaration",
            ),
            (
                serde_json::json!([{
                    "id":"patch", "name":"Primary Patch", "kind":7,
                    "media_type":"application/octet-stream", "format":"test_blob",
                    "format_version":1, "required":true, "max_bytes":8,
                    "unexpected":true
                }]),
                8,
                "unknown field",
            ),
            (
                serde_json::Value::Array(vec![valid_decl.clone(); MAX_V2_ASSET_COUNT + 1]),
                8 * (MAX_V2_ASSET_COUNT as u32 + 1),
                "more than 64 data assets",
            ),
            (
                serde_json::json!([{
                    "id":"patch", "name":"Primary Patch", "kind":7,
                    "media_type":"application/octet-stream", "format":"test_blob",
                    "format_version":1, "required":true, "max_bytes":8,
                    "sha256":"not-a-sha256"
                }]),
                8,
                "sha256 must be 64 hex digits",
            ),
            (
                serde_json::json!([{
                    "id":"patch", "name":"Primary Patch", "kind":7,
                    "media_type":"application/octet-stream", "format":"test_blob",
                    "format_version":1, "required":true, "max_bytes":8,
                    "sha256":null
                }]),
                8,
                "invalid type: null",
            ),
            (
                serde_json::json!([{
                    "id":"patch", "name":"Primary Patch", "kind":7,
                    "media_type":"application/octet-stream", "format":"fm graph",
                    "format_version":1, "required":true, "max_bytes":8
                }]),
                8,
                "invalid v3 static data declaration",
            ),
            (
                serde_json::json!([{
                    "id":"patch", "name":"Primary Patch", "kind":7,
                    "media_type":"application/octet-stream", "format":"test_blob",
                    "format_version":1, "required":true, "max_bytes":8,
                    "bundle_file":"../escape.bin", "sha256":"00".repeat(32)
                }]),
                8,
                "invalid bundle_file",
            ),
            (
                serde_json::json!([{
                    "id":"patch", "name":"Primary Patch", "kind":7,
                    "media_type":"application/octet-stream", "format":"test_blob",
                    "format_version":1, "required":true, "max_bytes":8,
                    "bundle_file":"C:/outside.bin", "sha256":"00".repeat(32)
                }]),
                8,
                "invalid bundle_file",
            ),
            (
                serde_json::json!([{
                    "id":"patch", "name":"Primary Patch", "kind":7,
                    "media_type":"application/octet-stream", "format":"test_blob",
                    "format_version":1, "required":true, "max_bytes":8,
                    "bundle_file":"plugin.wasm", "sha256":"00".repeat(32)
                }]),
                8,
                "must be distinct from plugin.json and the Module",
            ),
            (
                serde_json::json!([{
                    "id":"patch", "name":"Primary Patch", "kind":7,
                    "media_type":"application/octet-stream", "format":"test_blob",
                    "format_version":1, "required":true, "max_bytes":8,
                    "bundle_file":"data/patch.bin"
                }]),
                8,
                "bundle_file requires a SHA-256 pin",
            ),
            (
                serde_json::json!([{
                    "id":"patch", "name":"Primary Patch", "kind":7,
                    "media_type":"application/octet-stream", "format":"test_blob",
                    "format_version":1, "required":true, "max_bytes":8,
                    "bundle_file":null
                }]),
                8,
                "invalid type",
            ),
        ];
        for (index, (declarations, max_bytes, expected)) in bad_manifests.into_iter().enumerate() {
            let root = temporary_v3_bundle(
                &wasm,
                &format!("static-data-invalid-{index}"),
                declarations,
                max_bytes,
            );
            let error = validate_bundle_v3(&root).unwrap_err().to_string();
            assert!(error.contains(expected), "expected {expected}: {error}");
            let _ = std::fs::remove_dir_all(root);
        }

        let schema_root = temporary_v3_bundle(
            &wasm,
            "static-data-version-contract",
            serde_json::json!([]),
            0,
        );
        let schema_path = schema_root.join("plugin.json");
        let original: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&schema_path).unwrap()).unwrap();
        let mut wrong_abi = original.clone();
        wrong_abi["abi_version"] = serde_json::json!(1);
        std::fs::write(&schema_path, serde_json::to_vec(&wrong_abi).unwrap()).unwrap();
        assert!(
            validate_bundle_v3(&schema_root)
                .unwrap_err()
                .to_string()
                .contains("unsupported abi_version")
        );
        let mut missing_data_assets = original;
        missing_data_assets
            .as_object_mut()
            .unwrap()
            .remove("data_assets");
        std::fs::write(
            &schema_path,
            serde_json::to_vec(&missing_data_assets).unwrap(),
        )
        .unwrap();
        assert!(
            validate_bundle_v3(&schema_root)
                .unwrap_err()
                .to_string()
                .contains("missing field `data_assets`")
        );
        let _ = std::fs::remove_dir_all(schema_root);

        let root = temporary_v3_bundle(
            &wasm,
            "static-data-before-create",
            serde_json::json!([valid_decl]),
            8,
        );
        let bundle = validate_bundle_v3(&root).unwrap();
        let ledger = PluginFuelLedger::default();
        let runtime = PluginRuntime::new(ledger.clone()).unwrap();
        let result = runtime.instantiate_instrument_v3(
            &bundle,
            v2_create_config(),
            InstrumentFuelPolicyV2::default(),
        );
        let error = match result {
            Err(error) => error.to_string(),
            Ok(_) => panic!("missing required data should reject before Create"),
        };
        assert!(
            error.contains("missing required data asset `patch`"),
            "{error}"
        );
        assert_eq!(
            ledger.snapshot().create_fuel,
            0,
            "Create must not be called"
        );

        let null_hash_root = temporary_v3_bundle(
            &wasm,
            "static-data-null-hash",
            serde_json::json!([{
                "id":"patch", "name":"Primary Patch", "kind":7,
                "media_type":"application/octet-stream", "format":"test_blob",
                "format_version":1, "required":true, "max_bytes":8, "sha256":null
            }]),
            8,
        );
        assert!(validate_bundle_v3(&null_hash_root).is_err());
        let _ = std::fs::remove_dir_all(null_hash_root);

        for asset in [
            InstrumentAssetV2 {
                id: "patch".into(),
                kind: 8,
                bytes: vec![1],
            },
            InstrumentAssetV2 {
                id: "patch".into(),
                kind: 7,
                bytes: vec![0; 9],
            },
        ] {
            let error = validate_create_assets_v3(&bundle, &[asset])
                .unwrap_err()
                .to_string();
            assert!(
                error.contains("kind")
                    || error.contains("exceeding")
                    || error.contains("exceed Manifest")
                    || error.contains("undeclared"),
                "{error}"
            );
        }
        let extra = [
            InstrumentAssetV2 {
                id: "patch".into(),
                kind: 7,
                bytes: vec![1],
            },
            InstrumentAssetV2 {
                id: "extra".into(),
                kind: 7,
                bytes: vec![1],
            },
        ];
        assert!(
            validate_create_assets_v3(&bundle, &extra)
                .unwrap_err()
                .to_string()
                .contains("undeclared Create data asset")
        );

        let digest = format!("{:x}", Sha256::digest([42_u8]));
        let hash_root = temporary_v3_bundle(
            &wasm,
            "static-data-hash-mismatch",
            serde_json::json!([sample_data_declaration(
                "patch",
                "Primary Patch",
                7,
                true,
                8,
                Some(digest)
            )]),
            8,
        );
        let hash_bundle = validate_bundle_v3(&hash_root).unwrap();
        let wrong_hash = [InstrumentAssetV2 {
            id: "patch".into(),
            kind: 7,
            bytes: vec![41],
        }];
        assert!(
            validate_create_assets_v3(&hash_bundle, &wrong_hash)
                .unwrap_err()
                .to_string()
                .contains("SHA-256 mismatch")
        );
        let _ = std::fs::remove_dir_all(hash_root);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn manifest_v3_dispatch_rejects_unknown_version_and_keeps_v1_v2_strict() {
        let wasm = v2_test_guest("i32.const 0", 1);
        let v1_root = temporary_bundle(&wasm, "pd1-v1-compat");
        let v2_root = temporary_v2_bundle(&wasm, "pd1-v2-compat", 64 * 1024);
        assert!(matches!(
            validate_bundle_versioned(&v1_root).unwrap(),
            ValidatedBundleVersioned::V1(_)
        ));
        assert!(matches!(
            validate_bundle_versioned(&v2_root).unwrap(),
            ValidatedBundleVersioned::V2(_)
        ));
        let manifest_path = v2_root.join("plugin.json");
        let original = std::fs::read_to_string(&manifest_path).unwrap();
        let json = original.replace("\"manifest_version\":2", "\"manifest_version\":4");
        std::fs::write(&manifest_path, json).unwrap();
        let error = validate_bundle_versioned(&v2_root).unwrap_err().to_string();
        assert!(error.contains("unsupported manifest_version"), "{error}");
        std::fs::write(&manifest_path, original).unwrap();
        let _ = std::fs::remove_dir_all(v1_root);
        let _ = std::fs::remove_dir_all(v2_root);
    }

    #[test]
    fn manifest_v3_create_trap_and_fuel_exhaustion_keep_existing_runtime_contract() {
        let _guard = TEST_INSTANCE_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let infinite_create = v2_test_guest_with_lifecycle(
            "(loop br 0) i32.const 123",
            "i32.const 0",
            "i32.const 0",
            "i32.const 0",
            1,
        );
        let root = temporary_v3_bundle(
            &infinite_create,
            "static-data-create-fuel",
            serde_json::json!([sample_data_declaration("patch", "Patch", 4, true, 4, None)]),
            4,
        );
        let bundle = validate_bundle_v3(&root).unwrap();
        let ledger = PluginFuelLedger::default();
        let runtime = PluginRuntime::new(ledger.clone()).unwrap();
        let mut config = v2_create_config();
        config.assets.push(InstrumentAssetV2 {
            id: "patch".into(),
            kind: 4,
            bytes: vec![7],
        });
        let policy = InstrumentFuelPolicyV2 {
            per_call: 20_000,
            per_instrument: 1_000_000,
            per_project: 2_000_000,
            process_fuel_per_frame: None,
        };
        let error = match runtime.instantiate_instrument_v3(&bundle, config, policy) {
            Err(error) => error,
            Ok(_) => panic!("infinite v3 Create must exhaust its normal Fuel budget"),
        };
        assert_eq!(error.fuel_diagnostic().unwrap().stage, "create");
        assert_eq!(ledger.snapshot().create_fuel, policy.per_call);
        assert_eq!(runtime.instrument_usage_v2().active_instances, 0);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn v2_allowed_parameter_is_rejected_before_guest_create() {
        let wasm = v2_test_guest_with_lifecycle(
            "unreachable",
            "i32.const 0",
            "i32.const 0",
            "i32.const 0",
            1,
        );
        let root = temporary_v2_bundle(&wasm, "allowed-parameter-before-create", 64 * 1024);
        let manifest_path = root.join("plugin.json");
        let manifest = std::fs::read_to_string(&manifest_path).unwrap();
        let manifest = manifest.replace(
            "\"parameters\":[]",
            "\"parameters\":[{\"id\":\"preset\",\"value_type\":\"string\",\"required\":false,\"default\":\"kit\",\"allowed_values\":[\"kit\",\"maple\"]}]",
        );
        std::fs::write(&manifest_path, manifest).unwrap();
        let bundle = validate_bundle_v2(&root).unwrap();
        let mut config = v2_create_config();
        config
            .parameters
            .insert("preset".into(), PluginParameterValue::String("jazz".into()));
        let runtime = PluginRuntime::new(PluginFuelLedger::default()).unwrap();
        let error = runtime
            .instantiate_instrument_v2(&bundle, config, InstrumentFuelPolicyV2::default())
            .err()
            .expect("invalid parameter must fail before Guest Create");
        let diagnostic = error.to_string();
        assert!(diagnostic.contains("preset"), "{diagnostic}");
        assert!(diagnostic.contains("jazz"), "{diagnostic}");
        assert!(
            diagnostic.contains("kit") && diagnostic.contains("maple"),
            "{diagnostic}"
        );
        assert!(!diagnostic.contains("unreachable"), "{diagnostic}");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn versioned_bundle_validation_dispatches_once_and_rejects_bad_headers() {
        let wasm = v2_test_guest("i32.const 0", 1);
        let v1_root = temporary_bundle(&wasm, "version-dispatch-v1");
        let v2_root = temporary_v2_bundle(&wasm, "version-dispatch-v2", 64 * 1024);
        assert!(matches!(
            validate_bundle_versioned(&v1_root).unwrap(),
            ValidatedBundleVersioned::V1(_)
        ));
        assert!(matches!(
            validate_bundle_versioned(&v2_root).unwrap(),
            ValidatedBundleVersioned::V2(_)
        ));

        let manifest = v2_root.join("plugin.json");
        let original = std::fs::read_to_string(&manifest).unwrap();
        for (json, expected) in [
            (
                original.replace("\"manifest_version\":2", "\"manifest_version\":4"),
                "unsupported manifest_version 4",
            ),
            (
                original.replace("\"manifest_version\":2", "\"manifest_version\":\"2\""),
                "invalid manifest version header",
            ),
            (
                original.replace("\"manifest_version\":2,", ""),
                "missing field `manifest_version`",
            ),
            (
                original.replacen(
                    "\"manifest_version\":2",
                    "\"manifest_version\":2,\"manifest_version\":2",
                    1,
                ),
                "duplicate field `manifest_version`",
            ),
        ] {
            std::fs::write(&manifest, json).unwrap();
            let error = validate_bundle_versioned(&v2_root).unwrap_err().to_string();
            assert!(error.contains(expected), "{expected}: {error}");
        }
        std::fs::write(&manifest, original).unwrap();
        let _ = std::fs::remove_dir_all(v1_root);
        let _ = std::fs::remove_dir_all(v2_root);
    }

    #[test]
    fn v2_host_persists_instances_reuses_module_and_accounts_reserved_memory() {
        let wasm = v2_test_guest("i32.const 0", 1);
        let root = temporary_v2_bundle(&wasm, "multi", 16 * 1024 * 1024);
        let bundle = validate_bundle_v2(&root).unwrap();
        let ledger = PluginFuelLedger::default();
        let runtime = PluginRuntime::new(ledger.clone()).unwrap();
        runtime.validate_module_structure_v2(&bundle).unwrap();
        let mut a = runtime
            .instantiate_instrument_v2(
                &bundle,
                v2_create_config(),
                InstrumentFuelPolicyV2::default(),
            )
            .unwrap();
        let mut b = runtime
            .instantiate_instrument_v2(
                &bundle,
                v2_create_config(),
                InstrumentFuelPolicyV2::default(),
            )
            .unwrap();
        assert_eq!(runtime.instrument_usage_v2().active_instances, 2);
        assert_eq!(
            runtime.instrument_usage_v2().reserved_guest_memory_bytes,
            32 * 1024 * 1024
        );
        let hit = ledger.snapshot();
        assert_eq!(hit.module_compile_count, 1);
        assert!(hit.module_cache_hits >= 1);
        let strike = functone_plugin_api::v2::Event {
            sample_offset: 0,
            event_type: functone_plugin_api::v2::EventType::Strike,
            sequence: 0,
            note_id: 1,
            payload0: 0.8_f64.to_bits(),
            payload1: 0,
            payload2: 0,
        };
        a.process(&[strike], 64).unwrap();
        assert_eq!(a.frame_clock(), 64);
        assert_eq!(b.frame_clock(), 0);
        a.reset().unwrap();
        assert_eq!(a.frame_clock(), 0);
        a.destroy().unwrap();
        b.destroy().unwrap();
        drop((a, b));
        assert_eq!(runtime.instrument_usage_v2().active_instances, 0);
        assert_eq!(runtime.instrument_usage_v2().reserved_guest_memory_bytes, 0);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn v2_block_aware_default_scales_by_actual_frames_and_explicit_limit_is_fixed() {
        let _guard = TEST_INSTANCE_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let default = InstrumentFuelPolicyV2::default();
        assert_eq!(default.per_call, DEFAULT_FUEL_PER_CALL);
        assert_eq!(default.process_fuel_per_frame, Some(2_500_000));
        assert_eq!(
            default.effective_process_call_ceiling(0).unwrap(),
            10_000_000
        );
        assert_eq!(
            default.effective_process_call_ceiling(1).unwrap(),
            12_500_000
        );
        assert_eq!(
            default.effective_process_call_ceiling(256).unwrap(),
            650_000_000
        );
        assert_eq!(
            default.effective_process_call_ceiling(4096).unwrap(),
            MAX_FUEL_PER_CALL
        );
        assert_eq!(
            default.effective_process_call_ceiling(u32::MAX).unwrap(),
            MAX_FUEL_PER_CALL
        );
        assert!(
            InstrumentFuelPolicyV2 {
                process_fuel_per_frame: Some(0),
                ..default
            }
            .validate()
            .is_err()
        );
        assert!(
            InstrumentFuelPolicyV2 {
                process_fuel_per_frame: Some(MAX_FUEL_PER_CALL + 1),
                ..default
            }
            .validate()
            .is_err()
        );

        let wasm = v2_test_guest(
            "(local $remaining i32) i32.const 4000000 local.set $remaining (loop $burn local.get $remaining i32.const 1 i32.sub local.tee $remaining br_if $burn) i32.const 0",
            1,
        );
        let root = temporary_v2_bundle(&wasm, "frame-fuel", 4 * 1024 * 1024);
        let bundle = validate_bundle_v2(&root).unwrap();

        let default_ledger = PluginFuelLedger::default();
        let runtime = PluginRuntime::new(default_ledger.clone()).unwrap();
        let mut automatic = runtime
            .instantiate_instrument_v2(&bundle, v2_create_config(), default)
            .unwrap();
        automatic.process(&[], 8).unwrap();
        automatic.destroy().unwrap();
        let default_usage = default_ledger.snapshot();
        assert_eq!(default_usage.process_call_count, 1);
        assert!(default_usage.process_fuel > 10_000_000);
        assert!(default_usage.process_fuel <= default.effective_process_call_ceiling(8).unwrap());

        let fixed_ledger = PluginFuelLedger::default();
        let fixed_runtime = PluginRuntime::new(fixed_ledger.clone()).unwrap();
        let fixed = InstrumentFuelPolicyV2 {
            process_fuel_per_frame: None,
            ..default
        };
        let mut explicit = fixed_runtime
            .instantiate_instrument_v2(&bundle, v2_create_config(), fixed)
            .unwrap();
        let error = explicit.process(&[], 8).unwrap_err();
        let diagnostic = error.fuel_diagnostic().expect("Fuel diagnostic");
        assert_eq!(diagnostic.budget_kind.as_deref(), Some("per_call"));
        assert_eq!(
            diagnostic.effective_fuel_per_call,
            Some(DEFAULT_FUEL_PER_CALL)
        );
        assert_eq!(diagnostic.policy_mode.as_deref(), Some("explicit_fixed"));
        assert_eq!(diagnostic.explicit_per_call_override, Some(true));
        assert!(diagnostic.process_fuel_per_frame.is_none());
        assert_eq!(fixed_ledger.snapshot().process_call_count, 1);
        drop(explicit);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn v2_host_rejects_memory_overcommit_and_poisoned_guest_does_not_block_other_instances() {
        let too_large_memory = v2_test_guest("i32.const 0", 2);
        let root = temporary_v2_bundle(&too_large_memory, "memory", 64 * 1024);
        let bundle = validate_bundle_v2(&root).unwrap();
        let runtime = PluginRuntime::new(PluginFuelLedger::default()).unwrap();
        assert!(
            runtime
                .instantiate_instrument_v2(
                    &bundle,
                    v2_create_config(),
                    InstrumentFuelPolicyV2::default()
                )
                .is_err()
        );
        let _ = std::fs::remove_dir_all(root);

        let trapping = v2_test_guest("unreachable", 1);
        let trap_root = temporary_v2_bundle(&trapping, "trap", 64 * 1024);
        let trapped_bundle = validate_bundle_v2(&trap_root).unwrap();
        let good = v2_test_guest("i32.const 0", 1);
        let good_root = temporary_v2_bundle(&good, "good", 64 * 1024);
        let good_bundle = validate_bundle_v2(&good_root).unwrap();
        let runtime = PluginRuntime::new(PluginFuelLedger::default()).unwrap();
        let mut bad = runtime
            .instantiate_instrument_v2(
                &trapped_bundle,
                v2_create_config(),
                InstrumentFuelPolicyV2::default(),
            )
            .unwrap();
        assert!(bad.process(&[], 16).is_err());
        assert!(bad.is_poisoned());
        let mut independent = runtime
            .instantiate_instrument_v2(
                &good_bundle,
                v2_create_config(),
                InstrumentFuelPolicyV2::default(),
            )
            .unwrap();
        assert_eq!(independent.process(&[], 16).unwrap(), vec![0; 16]);
        independent.destroy().unwrap();
        drop(bad);
        let _ = std::fs::remove_dir_all(trap_root);
        let _ = std::fs::remove_dir_all(good_root);

        let bad_status_wasm = v2_test_guest("i32.const 99", 1);
        let bad_status_root = temporary_v2_bundle(&bad_status_wasm, "bad-status", 64 * 1024);
        let bad_status_bundle = validate_bundle_v2(&bad_status_root).unwrap();
        let mut bad_status = runtime
            .instantiate_instrument_v2(
                &bad_status_bundle,
                v2_create_config(),
                InstrumentFuelPolicyV2::default(),
            )
            .unwrap();
        assert!(bad_status.process(&[], 16).is_err());
        assert!(bad_status.is_poisoned());
        drop(bad_status);
        let _ = std::fs::remove_dir_all(bad_status_root);
    }

    #[test]
    fn v2_fuel_exhaustion_poisoning_and_independent_instance_survival() {
        let burn = v2_test_guest(
            "global.get $process_count i32.const 1 i32.add global.set $process_count global.get $process_count i32.const 1 i32.gt_s if (loop br 0) end i32.const 0",
            1,
        );
        let burn_root = temporary_v2_bundle(&burn, "fuel-burn", 64 * 1024);
        let burn_bundle = validate_bundle_v2(&burn_root).unwrap();
        let good = v2_test_guest("i32.const 0", 1);
        let good_root = temporary_v2_bundle(&good, "after-fuel", 64 * 1024);
        let good_bundle = validate_bundle_v2(&good_root).unwrap();
        let runtime = PluginRuntime::new(PluginFuelLedger::default()).unwrap();
        let policy = InstrumentFuelPolicyV2 {
            per_call: 50_000,
            per_instrument: 10_000_000,
            per_project: 20_000_000,
            process_fuel_per_frame: None,
        };
        let mut burning = runtime
            .instantiate_instrument_v2(&burn_bundle, v2_create_config(), policy)
            .unwrap();
        assert_eq!(burning.process(&[], 16).unwrap(), vec![0; 16]);
        let error = burning.process(&[], 32).unwrap_err();
        assert!(
            error.fuel_diagnostic().is_some(),
            "Fuel failure lost classification: {error}"
        );
        assert_eq!(error.fuel_diagnostic().unwrap().stage, "process");
        let diagnostic = error.fuel_diagnostic().unwrap();
        assert_eq!(diagnostic.budget_kind.as_deref(), Some("per_call"));
        assert_eq!(diagnostic.process_block_start_frame, Some(16));
        assert_eq!(diagnostic.frame_count, Some(32));
        assert_eq!(diagnostic.guest_call_location.as_deref(), Some("process"));
        assert_eq!(diagnostic.instance_fuel_limit, Some(policy.per_instrument));
        assert!(burning.is_poisoned());
        assert!(
            burning.process(&[], 16).is_err(),
            "poisoned Guest was reused"
        );
        let mut independent = runtime
            .instantiate_instrument_v2(
                &good_bundle,
                v2_create_config(),
                InstrumentFuelPolicyV2::default(),
            )
            .unwrap();
        assert_eq!(independent.process(&[], 16).unwrap(), vec![0; 16]);
        independent.destroy().unwrap();
        drop(burning);
        let _ = std::fs::remove_dir_all(burn_root);
        let _ = std::fs::remove_dir_all(good_root);
    }

    #[test]
    fn v2_lifecycle_fuel_is_partitioned_and_reset_event_is_process_fuel() {
        let wasm = v2_test_guest("i32.const 0", 1);
        let root = temporary_v2_bundle(&wasm, "lifecycle-accounting", 64 * 1024);
        let bundle = validate_bundle_v2(&root).unwrap();
        let ledger = PluginFuelLedger::default();
        let runtime = PluginRuntime::new(ledger.clone()).unwrap();
        let mut instance = runtime
            .instantiate_instrument_v2(
                &bundle,
                v2_create_config(),
                InstrumentFuelPolicyV2::default(),
            )
            .unwrap();
        let reset_event = functone_plugin_api::v2::Event {
            sample_offset: 0,
            event_type: functone_plugin_api::v2::EventType::Reset,
            sequence: 0,
            note_id: 0,
            payload0: 0,
            payload1: 0,
            payload2: 0,
        };
        instance.process(&[reset_event], 16).unwrap();
        instance.reset().unwrap();
        instance.destroy().unwrap();

        let usage = instance.fuel_usage();
        assert!(usage.create_fuel > 0);
        assert!(usage.process_fuel > 0);
        assert!(usage.reset_fuel > 0);
        assert!(usage.destroy_fuel > 0);
        assert!(usage.allocation_fuel > 0);
        assert!(usage.other_fuel > 0, "Module start/version calls are Other");
        assert_eq!(
            usage.total_consumed,
            usage.create_fuel
                + usage.process_fuel
                + usage.reset_fuel
                + usage.destroy_fuel
                + usage.allocation_fuel
                + usage.other_fuel
        );
        assert_eq!(ledger.snapshot().total_consumed, usage.total_consumed);
        assert_eq!(ledger.snapshot().reset_fuel, usage.reset_fuel);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn v2_lifecycle_exhaustion_is_classified_and_trap_consumption_is_counted() {
        let policy = InstrumentFuelPolicyV2 {
            per_call: 20_000,
            per_instrument: 1_000_000,
            per_project: 2_000_000,
            process_fuel_per_frame: None,
        };

        let create_wasm = v2_test_guest_with_lifecycle(
            "(loop br 0) i32.const 123",
            "i32.const 0",
            "i32.const 0",
            "i32.const 0",
            1,
        );
        let create_root = temporary_v2_bundle(&create_wasm, "create-fuel-exhaustion", 64 * 1024);
        let create_bundle = validate_bundle_v2(&create_root).unwrap();
        let create_ledger = PluginFuelLedger::default();
        let create_runtime = PluginRuntime::new(create_ledger.clone()).unwrap();
        let create_error = match create_runtime.instantiate_instrument_v2(
            &create_bundle,
            v2_create_config(),
            policy,
        ) {
            Err(error) => error,
            Ok(_) => panic!("infinite Create must exhaust Fuel"),
        };
        let create_diagnostic = create_error.fuel_diagnostic().unwrap();
        assert_eq!(create_diagnostic.stage, "create");
        assert_eq!(create_diagnostic.budget_kind.as_deref(), Some("per_call"));
        assert_eq!(create_ledger.snapshot().create_fuel, 20_000);
        assert_eq!(
            create_ledger.snapshot().total_consumed,
            create_ledger.snapshot().create_fuel
                + create_ledger.snapshot().process_fuel
                + create_ledger.snapshot().reset_fuel
                + create_ledger.snapshot().destroy_fuel
                + create_ledger.snapshot().allocation_fuel
                + create_ledger.snapshot().other_fuel
        );

        let reset_wasm = v2_test_guest_with_lifecycle(
            "i32.const 123",
            "i32.const 0",
            "(loop br 0) i32.const 0",
            "i32.const 0",
            1,
        );
        let reset_root = temporary_v2_bundle(&reset_wasm, "reset-fuel-exhaustion", 64 * 1024);
        let reset_bundle = validate_bundle_v2(&reset_root).unwrap();
        let reset_ledger = PluginFuelLedger::default();
        let reset_runtime = PluginRuntime::new(reset_ledger.clone()).unwrap();
        let mut reset_instance = reset_runtime
            .instantiate_instrument_v2(&reset_bundle, v2_create_config(), policy)
            .unwrap();
        let reset_error = reset_instance.reset().unwrap_err();
        let reset_diagnostic = reset_error.fuel_diagnostic().unwrap();
        assert_eq!(reset_diagnostic.stage, "reset");
        assert_eq!(reset_diagnostic.budget_kind.as_deref(), Some("per_call"));
        assert!(reset_instance.is_poisoned());
        assert_eq!(reset_ledger.snapshot().reset_fuel, policy.per_call);
        assert_eq!(reset_ledger.snapshot().destroy_fuel, 0);

        let destroy_wasm = v2_test_guest_with_lifecycle(
            "i32.const 123",
            "i32.const 0",
            "i32.const 0",
            "(loop br 0) i32.const 0",
            1,
        );
        let destroy_root = temporary_v2_bundle(&destroy_wasm, "destroy-fuel-exhaustion", 64 * 1024);
        let destroy_bundle = validate_bundle_v2(&destroy_root).unwrap();
        let destroy_ledger = PluginFuelLedger::default();
        let destroy_runtime = PluginRuntime::new(destroy_ledger.clone()).unwrap();
        let mut destroy_instance = destroy_runtime
            .instantiate_instrument_v2(&destroy_bundle, v2_create_config(), policy)
            .unwrap();
        let destroy_error = destroy_instance.destroy().unwrap_err();
        let destroy_diagnostic = destroy_error.fuel_diagnostic().unwrap();
        assert_eq!(destroy_diagnostic.stage, "destroy");
        assert_eq!(destroy_diagnostic.budget_kind.as_deref(), Some("per_call"));
        assert_eq!(destroy_ledger.snapshot().destroy_fuel, policy.per_call);

        let _ = std::fs::remove_dir_all(create_root);
        let _ = std::fs::remove_dir_all(reset_root);
        let _ = std::fs::remove_dir_all(destroy_root);
    }

    #[test]
    fn v2_recreate_does_not_refill_instrument_or_project_budget() {
        let wasm = v2_test_guest("i32.const 0", 1);
        let root = temporary_v2_bundle(&wasm, "recreate-budget", 64 * 1024);
        let bundle = validate_bundle_v2(&root).unwrap();

        let instrument_ledger = PluginFuelLedger::default();
        let instrument_runtime = PluginRuntime::new(instrument_ledger.clone()).unwrap();
        let config = v2_create_config();
        let mut first = instrument_runtime
            .instantiate_instrument_v2_with_budget_key(
                &bundle,
                config.clone(),
                InstrumentFuelPolicyV2::default(),
                "same-node",
            )
            .unwrap();
        first.process(&[], 16).unwrap();
        first.destroy().unwrap();
        let instrument_limit = instrument_ledger.snapshot().total_consumed;
        let instrument_policy = InstrumentFuelPolicyV2 {
            per_call: 1_000_000,
            per_instrument: instrument_limit,
            per_project: 10_000_000,
            process_fuel_per_frame: None,
        };
        let recreated = match instrument_runtime.instantiate_instrument_v2_with_budget_key(
            &bundle,
            config.clone(),
            instrument_policy,
            "same-node",
        ) {
            Err(error) => error,
            Ok(_) => panic!("re-created Node must not replenish Instrument Fuel"),
        };
        let diagnostic = recreated.fuel_diagnostic().unwrap();
        assert_eq!(diagnostic.budget_kind.as_deref(), Some("per_instrument"));
        assert_eq!(diagnostic.instance_fuel_consumed, Some(instrument_limit));

        let project_ledger = PluginFuelLedger::default();
        let project_runtime = PluginRuntime::new(project_ledger.clone()).unwrap();
        let mut first = project_runtime
            .instantiate_instrument_v2_with_budget_key(
                &bundle,
                config.clone(),
                InstrumentFuelPolicyV2::default(),
                "project-node",
            )
            .unwrap();
        first.process(&[], 16).unwrap();
        first.destroy().unwrap();
        let project_limit = project_ledger.snapshot().total_consumed;
        let project_policy = InstrumentFuelPolicyV2 {
            per_call: 1_000_000,
            per_instrument: 10_000_000,
            per_project: project_limit,
            process_fuel_per_frame: None,
        };
        let recreated = match project_runtime.instantiate_instrument_v2_with_budget_key(
            &bundle,
            config,
            project_policy,
            "project-node",
        ) {
            Err(error) => error,
            Ok(_) => panic!("re-created Node must not replenish Project Fuel"),
        };
        let diagnostic = recreated.fuel_diagnostic().unwrap();
        assert_eq!(diagnostic.budget_kind.as_deref(), Some("per_project"));
        assert_eq!(diagnostic.project_fuel_consumed, project_limit);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn v2_fuel_budget_key_limit_rejects_without_partial_accounting() {
        let ledger = PluginFuelLedger::default();
        for index in 0..MAX_V2_FUEL_BUDGET_KEYS {
            ledger
                .record("create", 1, Some(&format!("node-{index}")), None, 0, true)
                .unwrap();
        }
        let before = ledger.snapshot();
        let error = ledger
            .record("process", 17, Some("overflow-node"), Some((1, 1)), 0, true)
            .unwrap_err();
        assert!(error.to_string().contains("Fuel key limit"));
        let after = ledger.snapshot();
        assert_eq!(after.total_consumed, before.total_consumed);
        assert_eq!(after.guest_call_count, before.guest_call_count);
        assert_eq!(after.process_call_count, before.process_call_count);
        assert_eq!(after.process_fuel, before.process_fuel);
    }

    #[test]
    fn v2_invalid_output_pointer_poisons_instance_and_event_validation_precedes_guest() {
        let overwrite_descriptor = v2_test_guest(
            "local.get 0 i32.load offset=48 i32.const -1 i32.store offset=16 i32.const 0",
            1,
        );
        let output_root = temporary_v2_bundle(&overwrite_descriptor, "bad-output", 64 * 1024);
        let bundle = validate_bundle_v2(&output_root).unwrap();
        let runtime = PluginRuntime::new(PluginFuelLedger::default()).unwrap();
        let mut bad = runtime
            .instantiate_instrument_v2(
                &bundle,
                v2_create_config(),
                InstrumentFuelPolicyV2::default(),
            )
            .unwrap();
        let error = bad.process(&[], 16).unwrap_err();
        assert!(
            error.to_string().contains("output descriptor"),
            "unexpected v2 invalid-output error: {error}"
        );
        assert!(bad.is_poisoned());
        drop(bad);
        let _ = std::fs::remove_dir_all(output_root);

        let wasm = v2_test_guest("i32.const 0", 1);
        let root = temporary_v2_bundle(&wasm, "bad-event", 64 * 1024);
        let bundle = validate_bundle_v2(&root).unwrap();
        let mut instance = runtime
            .instantiate_instrument_v2(
                &bundle,
                v2_create_config(),
                InstrumentFuelPolicyV2::default(),
            )
            .unwrap();
        let invalid = functone_plugin_api::v2::Event {
            sample_offset: 16,
            event_type: functone_plugin_api::v2::EventType::Strike,
            sequence: 0,
            note_id: 1,
            payload0: 0.5_f64.to_bits(),
            payload1: 0,
            payload2: 0,
        };
        assert!(instance.process(&[invalid], 16).is_err());
        assert!(
            !instance.is_poisoned(),
            "pre-call Event rejection poisoned Guest"
        );
        let unsupported_choke = functone_plugin_api::v2::Event {
            sample_offset: 0,
            event_type: functone_plugin_api::v2::EventType::Choke,
            sequence: 0,
            note_id: 0,
            payload0: 1,
            payload1: 0,
            payload2: 0,
        };
        assert!(instance.process(&[unsupported_choke], 16).is_err());
        assert!(!instance.is_poisoned());
        instance.process(&[], 16).unwrap();
        instance.destroy().unwrap();
        let _ = std::fs::remove_dir_all(root);

        let overlapping = wat::parse_str(
            r#"(module
                (memory (export "memory") 1)
                (func (export "functone_abi_version") (result i32) i32.const 2)
                (func (export "functone_alloc") (param i32 i32) (result i32) i32.const 1024)
                (func (export "functone_dealloc") (param i32 i32 i32) (result i32) i32.const 0)
                (func (export "functone_v2_instrument_create") (param i32 i32) (result i32) i32.const 123)
                (func (export "functone_v2_process") (param i32 i32) (result i32) i32.const 0)
                (func (export "functone_v2_reset") (param i32 i32) (result i32) i32.const 0)
                (func (export "functone_v2_instrument_destroy") (param i32 i32) (result i32) i32.const 0))"#,
        )
        .unwrap();
        let overlap_root = temporary_v2_bundle(&overlapping, "overlap", 64 * 1024);
        let overlap_bundle = validate_bundle_v2(&overlap_root).unwrap();
        let mut overlap_instance = runtime
            .instantiate_instrument_v2(
                &overlap_bundle,
                v2_create_config(),
                InstrumentFuelPolicyV2::default(),
            )
            .unwrap();
        let error = overlap_instance.process(&[], 16).unwrap_err();
        assert!(error.to_string().contains("overlap"));
        assert!(overlap_instance.is_poisoned());
        drop(overlap_instance);
        let _ = std::fs::remove_dir_all(overlap_root);
    }

    #[test]
    fn v2_active_instance_and_aggregate_memory_reservations_are_bounded() {
        let wasm = v2_test_guest("i32.const 0", 1);
        let reservation = MAX_V2_AGGREGATE_MEMORY_BYTES / MAX_V2_ACTIVE_INSTRUMENTS as u32;
        let root = temporary_v2_bundle(&wasm, "active-cap", reservation);
        let bundle = validate_bundle_v2(&root).unwrap();
        let runtime = PluginRuntime::new(PluginFuelLedger::default()).unwrap();
        let mut active = Vec::new();
        for _ in 0..MAX_V2_ACTIVE_INSTRUMENTS {
            active.push(
                runtime
                    .instantiate_instrument_v2(
                        &bundle,
                        v2_create_config(),
                        InstrumentFuelPolicyV2::default(),
                    )
                    .unwrap(),
            );
        }
        assert_eq!(active.len(), MAX_V2_ACTIVE_INSTRUMENTS);
        assert_eq!(
            runtime.instrument_usage_v2().reserved_guest_memory_bytes,
            MAX_V2_AGGREGATE_MEMORY_BYTES
        );
        assert!(
            runtime
                .instantiate_instrument_v2(
                    &bundle,
                    v2_create_config(),
                    InstrumentFuelPolicyV2::default()
                )
                .is_err()
        );
        assert_eq!(
            runtime.instrument_usage_v2().active_instances as usize,
            MAX_V2_ACTIVE_INSTRUMENTS
        );
        drop(active);
        assert_eq!(runtime.instrument_usage_v2().reserved_guest_memory_bytes, 0);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn v2_create_assets_are_bounded_hashed_and_validated_before_guest_call() {
        let wasm = v2_test_guest("i32.const 0", 1);
        let root = temporary_v2_bundle(&wasm, "assets", 64 * 1024);
        let manifest_path = root.join("plugin.json");
        let manifest = std::fs::read_to_string(&manifest_path).unwrap();
        std::fs::write(
            &manifest_path,
            manifest.replace("\"max_assets_bytes\":0", "\"max_assets_bytes\":1024"),
        )
        .unwrap();
        let bundle = validate_bundle_v2(&root).unwrap();
        let runtime = PluginRuntime::new(PluginFuelLedger::default()).unwrap();
        let mut config = v2_create_config();
        config.assets.push(InstrumentAssetV2 {
            id: "mode-bank".into(),
            kind: 1,
            bytes: vec![1, 2, 3, 4],
        });
        let mut instance = runtime
            .instantiate_instrument_v2(&bundle, config.clone(), InstrumentFuelPolicyV2::default())
            .unwrap();
        assert_eq!(instance.process(&[], 16).unwrap(), vec![0; 16]);
        instance.destroy().unwrap();
        config.assets.push(InstrumentAssetV2 {
            id: "mode-bank".into(),
            kind: 1,
            bytes: Vec::new(),
        });
        assert!(
            runtime
                .instantiate_instrument_v2(&bundle, config, InstrumentFuelPolicyV2::default())
                .is_err()
        );
        let _ = std::fs::remove_dir_all(root);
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

#[cfg(feature = "wasmtime")]
fn check_wasm_exports_v2(module: &wasmtime::Module) -> Result<(), PluginError> {
    use wasmtime::{ExternType, ValType};
    if !matches!(module.get_export("memory"), Some(ExternType::Memory(ref ty)) if !ty.is_64() && !ty.is_shared())
    {
        return Err(PluginError::Module(
            "missing or invalid v2 memory export".into(),
        ));
    }
    for (name, params, results) in [
        ("functone_abi_version", 0, 1),
        ("functone_alloc", 2, 1),
        ("functone_dealloc", 3, 1),
        ("functone_v2_instrument_create", 2, 1),
        ("functone_v2_process", 2, 1),
        ("functone_v2_reset", 2, 1),
        ("functone_v2_instrument_destroy", 2, 1),
    ] {
        let ty = match module.get_export(name) {
            Some(ExternType::Func(ty)) => ty,
            _ => {
                return Err(PluginError::Module(format!(
                    "missing or invalid v2 function export {name}"
                )));
            }
        };
        if ty.params().count() != params
            || ty.results().count() != results
            || ty.params().any(|value| !matches!(value, ValType::I32))
            || ty.results().any(|value| !matches!(value, ValType::I32))
        {
            return Err(PluginError::Module(format!(
                "wrong v2 function signature for {name}"
            )));
        }
    }
    if module.get_export("functone_v2_query").is_some() {
        let Some(ExternType::Func(ty)) = module.get_export("functone_v2_query") else {
            return Err(PluginError::Module("invalid v2 query export".into()));
        };
        if ty.params().count() != 2
            || ty.results().count() != 1
            || ty.params().any(|value| !matches!(value, ValType::I32))
            || ty.results().any(|value| !matches!(value, ValType::I32))
        {
            return Err(PluginError::Module("wrong v2 query signature".into()));
        }
    }
    Ok(())
}
