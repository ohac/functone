#[cfg(feature = "plugin-wasmtime")]
use std::path::Path;
#[cfg(feature = "plugin-wasmtime")]
use std::sync::Arc;
use std::{collections::BTreeMap, path::PathBuf};

#[derive(Clone, Default)]
pub(crate) struct PluginAuthorization {
    #[cfg(feature = "plugin-wasmtime")]
    bundles: BTreeMap<String, Arc<functone_plugin_host::ValidatedBundle>>,
    #[cfg(feature = "plugin-wasmtime")]
    fuel_policy: functone_plugin_host::PluginFuelPolicy,
    #[cfg(feature = "plugin-wasmtime")]
    runtime: Option<functone_plugin_host::PluginRuntime>,
    fuel_ledger: functone_plugin_host::PluginFuelLedger,
}

#[derive(Clone)]
struct PluginSourceIdentity {
    id: String,
    version: String,
    sha256: String,
    sample_rate: u32,
    channel_count: u32,
}

impl PluginAuthorization {
    pub(crate) fn fuel_ledger(&self) -> functone_plugin_host::PluginFuelLedger {
        self.fuel_ledger.clone()
    }

    pub(crate) fn fuel_usage(&self) -> functone_plugin_host::PluginFuelUsage {
        self.fuel_ledger.snapshot()
    }
}

pub(crate) fn authorize_project(
    input: &[u8],
    graph_id: &str,
    output_id: &str,
    bundle_paths: &BTreeMap<String, PathBuf>,
) -> Result<PluginAuthorization, String> {
    authorize_project_with_policy(
        input,
        graph_id,
        output_id,
        bundle_paths,
        functone_plugin_host::PluginFuelPolicy::default(),
    )
}

pub(crate) fn authorize_project_with_policy(
    input: &[u8],
    graph_id: &str,
    output_id: &str,
    bundle_paths: &BTreeMap<String, PathBuf>,
    fuel_policy: functone_plugin_host::PluginFuelPolicy,
) -> Result<PluginAuthorization, String> {
    let fuel_policy = fuel_policy.validate().map_err(|error| error.to_string())?;
    #[cfg(not(feature = "plugin-wasmtime"))]
    let _ = fuel_policy;
    let summary = functone_project::reader::inspect_early_project(
        input,
        functone_project::JsonLimits::default(),
    )
    .map_err(|error| format!("cannot inspect Project for Plugin Sources: {error}"))?;
    let mut identities = Vec::new();
    #[cfg(feature = "plugin-wasmtime")]
    let mut parameter_sets = Vec::new();
    if summary.sequence_count > 0 || summary.sequence_renderer_count > 0 {
        let project = functone_project::reader::read_early_sequence_composition_project(
            input,
            functone_project::JsonLimits::default(),
            graph_id,
            output_id,
        )
        .map_err(|error| format!("cannot read Sequence Project for Plugin Sources: {error}"))?;
        for renderer in project.renderers.values() {
            let voice_graph = project
                .voice_graphs
                .get(&renderer.voice_graph)
                .ok_or_else(|| format!("Voice Graph `{}` is missing", renderer.voice_graph))?;
            for node in voice_graph.nodes.values() {
                if let functone_project::model::NodeDefinition::Primitive(node) = node {
                    if node.operation.as_str() == "plugin_source" {
                        let identity = read_plugin_source_identity(node)?;
                        #[cfg(feature = "plugin-wasmtime")]
                        parameter_sets.push((identity.id.clone(), node_parameter_values(node)?));
                        identities.push(identity);
                    }
                }
            }
        }
        for node in project.graph.nodes.values() {
            if matches!(node, functone_project::model::NodeDefinition::Primitive(node) if node.operation.as_str() == "plugin_source")
            {
                return Err(
                    "plugin_source is supported only inside a Sequence Renderer Voice Graph".into(),
                );
            }
        }
    }

    let mut required = BTreeMap::new();
    for identity in identities {
        if identity.sample_rate != summary.sample_rate.unwrap_or(0) {
            return Err(format!(
                "Plugin `{}` sample_rate {} does not match Project sample_rate {}",
                identity.id,
                identity.sample_rate,
                summary.sample_rate.unwrap_or(0)
            ));
        }
        if identity.channel_count != 1 {
            return Err(format!(
                "Plugin `{}` currently requires channel_count=1",
                identity.id
            ));
        }
        if !identity.sha256.bytes().all(|byte| byte.is_ascii_hexdigit())
            || identity.sha256.len() != 64
        {
            return Err(format!(
                "Plugin `{}` module_sha256 must contain 64 hexadecimal digits",
                identity.id
            ));
        }
        if let Some(previous) = required.insert(identity.id.clone(), identity.clone()) {
            if previous.version != identity.version
                || !previous.sha256.eq_ignore_ascii_case(&identity.sha256)
                || previous.channel_count != identity.channel_count
            {
                return Err(format!(
                    "Plugin `{}` has inconsistent identity or configuration across Voice Graphs",
                    identity.id
                ));
            }
        }
    }
    for id in bundle_paths.keys() {
        if !required.contains_key(id) {
            return Err(format!(
                "Plugin bundle `{id}` was supplied but is not referenced by the selected Project"
            ));
        }
    }
    if required.is_empty() {
        return Ok(PluginAuthorization {
            #[cfg(feature = "plugin-wasmtime")]
            fuel_policy,
            ..PluginAuthorization::default()
        });
    }
    // A configured Registry is authoritative configuration, not an optional
    // lookup hint. Validate it even when the caller also supplied an explicit
    // Bundle, so a malformed explicit setting is never silently ignored.
    let _ = crate::plugin_registry::read()?;
    #[cfg(not(feature = "plugin-wasmtime"))]
    {
        Err(
            "Project requires plugin_source, but plugin execution is disabled; rebuild with --features plugin-wasmtime".into(),
        )
    }
    #[cfg(feature = "plugin-wasmtime")]
    {
        let fuel_ledger = functone_plugin_host::PluginFuelLedger::default();
        let runtime = functone_plugin_host::PluginRuntime::new(fuel_ledger.clone())
            .map_err(|error| format!("cannot initialize Plugin Runtime: {error}"))?;
        let mut bundles = BTreeMap::new();
        for identity in required.values() {
            let path = if let Some(path) = bundle_paths.get(&identity.id) {
                path.clone()
            } else {
                let root = crate::plugin_manager::plugin_root()?;
                crate::plugin_manager::resolve(&root, &identity.id, &identity.version)?
            };
            let bundle = functone_plugin_host::validate_bundle(&path).map_err(|error| {
                format!("Plugin `{}` bundle validation failed: {error}", identity.id)
            })?;
            runtime
                .validate_module_structure(&bundle)
                .map_err(|error| {
                    format!("Plugin `{}` module validation failed: {error}", identity.id)
                })?;
            if bundle.manifest.kind != functone_plugin_host::PluginKind::Source
                || bundle.manifest.plugin_id != identity.id
                || bundle.manifest.plugin_version != identity.version
                || !bundle.module_sha256.eq_ignore_ascii_case(&identity.sha256)
            {
                return Err(format!(
                    "Plugin bundle identity mismatch for `{}`: Project requires version {} and SHA-256 {}; selected bundle is version {} and SHA-256 {}",
                    identity.id,
                    identity.version,
                    identity.sha256,
                    bundle.manifest.plugin_version,
                    bundle.module_sha256
                ));
            }
            if bundle.manifest.audio.outputs.len() != 1
                || !bundle.manifest.audio.outputs[0].channels.contains(&1)
                || !bundle.manifest.audio.inputs.is_empty()
            {
                return Err(format!(
                    "Plugin `{}` must declare no Audio inputs and one mono Source output",
                    identity.id
                ));
            }
            bundles.insert(identity.id.clone(), Arc::new(bundle));
        }
        for (id, values) in parameter_sets {
            let bundle = bundles
                .get(&id)
                .ok_or_else(|| format!("Plugin `{id}` bundle was not authorized"))?;
            functone_plugin_host::resolve_parameters(&bundle.manifest, &values)
                .map_err(|error| format!("Plugin `{id}` Parameter validation failed: {error}"))?;
        }
        Ok(PluginAuthorization {
            bundles,
            #[cfg(feature = "plugin-wasmtime")]
            fuel_policy,
            runtime: Some(runtime),
            fuel_ledger,
        })
    }
}

fn read_plugin_source_identity(
    node: &functone_project::model::PrimitiveNodeDefinition,
) -> Result<PluginSourceIdentity, String> {
    use functone_project::model::{LiteralValue, StaticBinding, TypedLiteral};
    let string_literal = |key: &str| -> Result<String, String> {
        match node.parameters.get(key) {
            Some(StaticBinding::Literal(LiteralValue::Typed(TypedLiteral::String(value)))) => {
                Ok(value.clone())
            }
            _ => Err(format!("plugin_source requires literal string `{key}`")),
        }
    };
    let u32_literal = |key: &str| -> Result<u32, String> {
        match node.parameters.get(key) {
            Some(StaticBinding::Literal(LiteralValue::Typed(TypedLiteral::U32(value)))) => {
                Ok(*value)
            }
            _ => Err(format!("plugin_source requires literal u32 `{key}`")),
        }
    };
    let _seed = match node.parameters.get("seed") {
        Some(StaticBinding::Literal(LiteralValue::Typed(TypedLiteral::U64(value)))) => *value,
        _ => return Err("plugin_source requires literal decimal-string u64 `seed`".into()),
    };
    for (key, field) in [
        (
            "frequency_hz",
            functone_project::model::NoteField::FrequencyHz,
        ),
        ("velocity", functone_project::model::NoteField::Amplitude),
        ("frames", functone_project::model::NoteField::GateFrames),
    ] {
        if !matches!(node.parameters.get(key), Some(StaticBinding::NoteField(actual)) if *actual == field)
        {
            return Err(format!(
                "plugin_source `{key}` must bind the matching Note Field"
            ));
        }
    }
    if !node.inputs.is_empty() {
        return Err("plugin_source must not have Audio inputs".into());
    }
    Ok(PluginSourceIdentity {
        id: string_literal("plugin_id")?,
        version: string_literal("plugin_version")?,
        sha256: string_literal("module_sha256")?,
        sample_rate: u32_literal("sample_rate")?,
        channel_count: u32_literal("channel_count")?,
    })
}

#[cfg(feature = "plugin-wasmtime")]
pub(crate) fn node_parameter_values(
    node: &functone_project::model::PrimitiveNodeDefinition,
) -> Result<functone_plugin_host::PluginParameterSet, String> {
    use functone_project::model::{LiteralValue, StaticBinding, TypedLiteral};
    let mut values = functone_plugin_host::PluginParameterSet::new();
    for (id, binding) in &node.parameters {
        if matches!(
            id.as_str(),
            "plugin_id"
                | "plugin_version"
                | "module_sha256"
                | "sample_rate"
                | "channel_count"
                | "seed"
                | "frequency_hz"
                | "velocity"
                | "frames"
        ) {
            continue;
        }
        let StaticBinding::Literal(LiteralValue::Typed(value)) = binding else {
            return Err(format!("Plugin Parameter `{id}` must be a static literal"));
        };
        let value = match value {
            TypedLiteral::F64(value) => {
                functone_plugin_host::PluginParameterValue::F64(value.get())
            }
            TypedLiteral::I64(value) => functone_plugin_host::PluginParameterValue::I64(*value),
            TypedLiteral::Bool(value) => functone_plugin_host::PluginParameterValue::Bool(*value),
            TypedLiteral::String(value) => {
                functone_plugin_host::PluginParameterValue::String(value.clone())
            }
            _ => {
                return Err(format!(
                    "Plugin Parameter `{id}` has an unsupported literal type"
                ));
            }
        };
        values.insert(id.as_str().to_owned(), value);
    }
    Ok(values)
}

#[cfg(feature = "plugin-wasmtime")]
pub(crate) fn render_source(
    authorization: &PluginAuthorization,
    plugin_id: &str,
    context: functone_plugin_host::VoiceContextV1,
    frames: u64,
    parameters: &functone_plugin_host::PluginParameterSet,
) -> Result<Vec<i32>, String> {
    let bundle = authorization
        .bundles
        .get(plugin_id)
        .ok_or_else(|| format!("Plugin `{plugin_id}` was not explicitly authorized"))?;
    if frames == 0 || frames > i64::MAX as u64 {
        return Err("Plugin Source frame count is outside the supported range".into());
    }
    let supplied: Vec<_> = parameters
        .iter()
        .map(|(id, value)| (id.clone(), value.clone()))
        .collect();
    let runtime = authorization
        .runtime
        .as_ref()
        .ok_or_else(|| "Plugin Runtime was not initialized".to_owned())?;
    let mut instance = runtime
        .instantiate(bundle, context, authorization.fuel_policy, &supplied)
        .map_err(|error| format!("Plugin `{plugin_id}` create failed: {error}"))?;
    let capacity =
        usize::try_from(frames).map_err(|_| "Plugin Source frame count exceeds usize")?;
    let mut samples = Vec::new();
    samples
        .try_reserve_exact(capacity)
        .map_err(|error| format!("Plugin Source output allocation failed: {error}"))?;
    let mut start = 0_u64;
    while start < frames {
        let count =
            (frames - start).min(functone_plugin_host::MAX_PROCESS_BLOCK_FRAMES as u64) as u32;
        samples.extend(
            instance
                .process_source_block(start, count)
                .map_err(|error| format!("Plugin `{plugin_id}` Process failed: {error}"))?,
        );
        start = start
            .checked_add(u64::from(count))
            .ok_or("Plugin Source block position overflow")?;
    }
    instance
        .destroy()
        .map_err(|error| format!("Plugin `{plugin_id}` Destroy failed: {error}"))?;
    Ok(samples)
}

pub fn run(args: &[String]) -> Result<(), String> {
    if args.get(1).is_some_and(|command| {
        matches!(
            command.as_str(),
            "install" | "list" | "info" | "verify" | "path" | "remove"
        )
    }) {
        return crate::plugin_manager::run(args);
    }
    #[cfg(feature = "plugin-wasmtime")]
    {
        run_enabled(args)
    }
    #[cfg(not(feature = "plugin-wasmtime"))]
    {
        let _ = args;
        Err("plugin support is disabled; install/list/info/verify/path/remove remain available, while inspect/test require a build with --features plugin-wasmtime".into())
    }
}

#[cfg(feature = "plugin-wasmtime")]
fn run_enabled(args: &[String]) -> Result<(), String> {
    use functone_core::{AudioBuffer, PcmFormat, Sample, SampleRate, encode_wav};
    use functone_plugin_host::VoiceContextV1;
    use functone_plugin_host::{
        PluginInstance, PluginKind, ValidatedBundleVersioned, validate_bundle_versioned,
        validate_module_structure,
    };
    use sha2::{Digest, Sha256};
    use std::path::PathBuf;

    let Some(subcommand) = args.get(1).map(String::as_str) else {
        return Err("usage: functone plugin <inspect|test> BUNDLE [OPTIONS]".into());
    };
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!(
            "Native WASM plugin commands\n  functone plugin inspect BUNDLE [--json]\n  functone plugin test BUNDLE --sample-rate HZ --frames N --frequency HZ --velocity 0..1 --seed N -o OUTPUT.wav [--fuel N] [--json]  # ABI v1 Source\n  functone plugin test BUNDLE --sample-rate HZ --frames N [--events FILE.json] [--seed N] [--plugin-block-frames N] [--plugin-fuel-per-call N] [--plugin-fuel-per-note N] [--plugin-fuel-total N] [-o OUTPUT.wav] [--plugin-diagnostics --json]  # ABI v2 Instrument\nABI v2 accepts Block Sizes 256/512/1024/2048/4096 and clamps to the Manifest maximum. Its default Create/Reset/Destroy/Alloc budget is 10M; Process uses 10M plus 2.5M per actual Process frame, capped at 1B. Explicit `--plugin-fuel-per-call` selects a fixed budget for all ABI v2 Guest calls. Instance and Project totals remain finite. Its Event File is a strict {{\"events\":[...]}} JSON object using Project v2 event fields. ABI v2 Effects and Resonators do not have a standalone test. `--plugin-diagnostics` requires `--json` and opts into bounded Fuel percentiles and Host-observed Linear Memory. JSON failures remain nonzero and include structured codes. Inspect recognizes Manifest/ABI v1 and v2 and validates v2 WASM structure without running Guest DSP. Standalone ABI v2 Instrument test supports Mono output only; the Production Host and Project v2 support Manifest-declared `mono` and `stereo_lr` Graph execution. ABI v1 `--fuel` remains the per-call Guest Fuel budget (default 10000000, finite range 1..=1000000000). Fuel is an instruction budget, not a timeout. Bundles are explicit directories containing plugin.json and the declared module."
        );
        return Ok(());
    }
    let bundle_path = args
        .get(2)
        .ok_or_else(|| "plugin bundle path is required".to_string())?;
    let json = args.iter().any(|arg| arg == "--json");
    let manifest_v2_hint = subcommand == "test"
        && json
        && functone_plugin_host::probe_bundle_manifest_version(bundle_path).ok() == Some(2);
    let bundle = match validate_bundle_versioned(bundle_path) {
        Err(error) if subcommand == "test" && json && manifest_v2_hint => {
            let mut report: serde_json::Value =
                serde_json::from_str(&crate::project_v2::failure_report(&error.to_string()))
                    .map_err(|parse_error| parse_error.to_string())?;
            if let Some(object) = report.as_object_mut() {
                object.remove("project_format_version");
                object.insert(
                    "code".into(),
                    standalone_failure_code(&error.to_string()).into(),
                );
                object.insert("stage".into(), "bundle_validation".into());
                object.insert("manifest_version".into(), 2.into());
                object.insert("abi_version".into(), serde_json::Value::Null);
            }
            println!("{report}");
            return Err("ABI v2 plugin test Bundle validation failed; see JSON report".into());
        }
        Err(error) => return Err(error.to_string()),
        Ok(bundle) => match bundle {
            ValidatedBundleVersioned::V1(bundle) => bundle,
            ValidatedBundleVersioned::V2(bundle) if subcommand == "test" => {
                return run_v2_standalone_test(args, bundle_path, &bundle);
            }
            ValidatedBundleVersioned::V2(bundle) => {
                if subcommand != "inspect" {
                    return Err(format!("unknown plugin command `{subcommand}`"));
                }
                if args.len() > 4 || args.iter().skip(3).any(|arg| arg != "--json") {
                    return Err("unexpected plugin inspect option".into());
                }
                let runtime = functone_plugin_host::PluginRuntime::new(
                    functone_plugin_host::PluginFuelLedger::default(),
                )
                .map_err(|error| format!("cannot initialize Plugin validator: {error}"))?;
                runtime
                    .validate_module_structure_v2(&bundle)
                    .map_err(|error| format!("ABI v2 Module structure is invalid: {error}"))?;
                let manifest = &bundle.manifest;
                let stereo_declared = manifest
                    .audio
                    .inputs
                    .iter()
                    .chain(&manifest.audio.outputs)
                    .any(|port| port.channel_count == 2);
                let mono_capability = manifest
                    .audio
                    .inputs
                    .iter()
                    .chain(&manifest.audio.outputs)
                    .all(|port| {
                        port.channel_count == 1
                            && port.channel_layout == "mono"
                            && port.sample_format == "q4_28_planar_i32_le"
                    });
                let mut capabilities = crate::project_v2::v2_capability_report(
                    manifest,
                    cfg!(feature = "plugin-wasmtime"),
                );
                capabilities["module_structure_validated"] = serde_json::Value::Bool(true);
                let host_supported = capabilities["current_host"]["port_contract_supported"]
                    .as_bool()
                    .unwrap_or(false);
                let report = serde_json::json!({
                    "plugin_id": manifest.plugin_id,
                    "plugin_version": manifest.plugin_version,
                    "manifest_version": manifest.manifest_version,
                    "abi_version": manifest.abi_version,
                    "kind": manifest.kind,
                    "module": manifest.module,
                    "module_sha256": bundle.module_sha256,
                    "manifest_sha256": bundle.manifest_sha256,
                    "audio": manifest.audio,
                    "mono_capability": mono_capability,
                    "stereo_capability": stereo_declared,
                    "resources": manifest.resources,
                    "host_resource_limits": {
                        "max_active_instrument_instances": functone_plugin_host::MAX_V2_ACTIVE_INSTRUMENTS,
                        "max_aggregate_guest_memory_bytes": functone_plugin_host::MAX_V2_AGGREGATE_MEMORY_BYTES,
                        "max_process_frames": functone_plugin_api::v2::MAX_FRAMES
                    },
                    "parameters": manifest.parameters,
                    "event_capabilities": manifest.events,
                    "audio_input_capabilities": manifest.audio.inputs,
                    "audio_output_capabilities": manifest.audio.outputs,
                    "query_capabilities": manifest.queries,
                    "asset_requirements": {"max_assets_bytes": manifest.resources.max_assets_bytes},
                    "host_executability": capabilities["current_host"].clone(),
                    "capability_executability": capabilities.clone(),
                    "manifest_valid": true,
                    "module_structure_valid": true,
                    "guest_dsp_executed": false,
                    "wasm_structure_validated": true
                });
                if json {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&report).map_err(|error| error.to_string())?
                    );
                } else {
                    println!(
                        "{} v{} (Manifest v{}, ABI v{}, {:?})\nWASM module verified: {}\nPorts: {} input(s), {} output(s)\nEvents: {}\nQueries: {}\nCurrent Host port contract supported: {}\nStandalone Test supported: {}\nProject v2 Renderer supported: {}\nStereo declared/executable: {}/false",
                        manifest.plugin_id,
                        manifest.plugin_version,
                        manifest.manifest_version,
                        manifest.abi_version,
                        manifest.kind,
                        bundle.module_sha256,
                        manifest.audio.inputs.len(),
                        manifest.audio.outputs.len(),
                        manifest.events.join(", "),
                        manifest.queries.join(", "),
                        host_supported,
                        capabilities["standalone_test"]["supported"],
                        capabilities["project_v2_renderer"]["supported"],
                        stereo_declared
                    );
                }
                return Ok(());
            }
            ValidatedBundleVersioned::V3(_bundle) if subcommand == "test" => {
                return Err(
                    "Manifest v3 Bundle is valid, but Standalone Test does not accept Project static data bindings; use Project v3 Validate/Render with the required data sources".into(),
                );
            }
            ValidatedBundleVersioned::V3(bundle) => {
                if subcommand != "inspect" {
                    return Err(format!("unknown plugin command `{subcommand}`"));
                }
                if args.len() > 4 || args.iter().skip(3).any(|arg| arg != "--json") {
                    return Err("unexpected plugin inspect option".into());
                }
                let runtime = functone_plugin_host::PluginRuntime::new(
                    functone_plugin_host::PluginFuelLedger::default(),
                )
                .map_err(|error| format!("cannot initialize Plugin validator: {error}"))?;
                runtime
                    .validate_module_structure_v2(&bundle.abi_v2_bundle)
                    .map_err(|error| format!("ABI v2 Module structure is invalid: {error}"))?;
                crate::plugin_manager::read_v3_bundle_data_files(&bundle)?;
                let manifest = &bundle.manifest;
                let report = serde_json::json!({
                    "plugin_id": manifest.plugin_id,
                    "plugin_version": manifest.plugin_version,
                    "manifest_version": 3,
                    "abi_version": manifest.abi_version,
                    "kind": manifest.kind,
                    "module": manifest.module,
                    "module_sha256": bundle.module_sha256,
                    "manifest_sha256": bundle.manifest_sha256,
                    "audio": manifest.audio,
                    "resources": manifest.resources,
                    "parameters": manifest.parameters,
                    "event_capabilities": manifest.events,
                    "query_capabilities": manifest.queries,
                    "data_assets": manifest.data_assets,
                    "manifest_valid": true,
                    "module_structure_valid": true,
                    "guest_dsp_executed": false,
                    "host_executability": {
                        "runtime_enabled": cfg!(feature = "plugin-wasmtime"),
                        "direct_instrument_api": cfg!(feature = "plugin-wasmtime"),
                        "project_v2_renderer": false,
                        "project_v3_renderer": cfg!(feature = "plugin-wasmtime"),
                        "standalone_test": false,
                        "reason": "Project v3 binds Manifest v3 data; standalone test does not accept Project data bindings"
                    }
                });
                if json {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&report).map_err(|error| error.to_string())?
                    );
                } else {
                    println!(
                        "{} v{} (Manifest v3, ABI v2, {:?})\nModule SHA-256: {}\nStatic data declarations: {}\nModule structure and declared Bundle data files valid; Guest DSP not executed. Project v3 supports inline and authorized file bindings; standalone test does not.",
                        manifest.plugin_id,
                        manifest.plugin_version,
                        manifest.kind,
                        bundle.module_sha256,
                        manifest.data_assets.len()
                    );
                }
                return Ok(());
            }
        },
    };
    validate_module_structure(&bundle).map_err(|e| e.to_string())?;
    match subcommand {
        "inspect" => {
            if args.len() > 4 || args.iter().skip(3).any(|a| a != "--json") {
                return Err("unexpected plugin inspect option".into());
            }
            let m = &bundle.manifest;
            if json {
                let parameters = m
                    .parameters
                    .iter()
                    .map(|parameter| {
                        let mut value = serde_json::json!({
                            "id": parameter.id,
                            "type": parameter.value_type,
                            "required": parameter.required,
                            "minimum": parameter.minimum,
                            "maximum": parameter.maximum,
                            "max_length": parameter.max_length,
                            "default": parameter.default,
                        });
                        if let Some(allowed_values) = &parameter.allowed_values {
                            value["allowed_values"] = serde_json::json!(allowed_values);
                        }
                        value
                    })
                    .collect::<Vec<_>>();
                let report = serde_json::json!({
                    "plugin_id": m.plugin_id,
                    "plugin_version": m.plugin_version,
                    "abi_version": m.abi_version,
                    "kind": if m.kind == PluginKind::Source { "source" } else { "effect" },
                    "module_sha256": bundle.module_sha256,
                    "manifest_capabilities": m.capabilities,
                    "audio": m.audio,
                    "parameters": parameters,
                    "wasm_compatible": true,
                    "host": {
                        "source_execution": m.kind == PluginKind::Source,
                        "effect_execution": false,
                        "static_parameters": true,
                        "parameter_automation": false,
                        "external_assets": false,
                        "imports": false,
                        "wasi": false,
                        "reproducibility": "impure"
                    }
                });
                println!("{}", report);
            } else {
                println!(
                    "{} v{} (ABI {}, {:?})\nWASM module verified: {}",
                    m.plugin_id, m.plugin_version, m.abi_version, m.kind, bundle.module_sha256
                );
            }
            Ok(())
        }
        "test" => {
            if args.iter().any(|arg| {
                matches!(
                    arg.as_str(),
                    "--events"
                        | "--plugin-block-frames"
                        | "--plugin-fuel-per-call"
                        | "--plugin-fuel-per-note"
                        | "--plugin-fuel-total"
                        | "--plugin-diagnostics"
                )
            }) {
                return Err(
                    "ABI v2-only plugin test option cannot be used with an ABI v1 Bundle".into(),
                );
            }
            if bundle.manifest.kind != PluginKind::Source {
                return Err("plugin test currently runs Source plugins only".into());
            }
            let mut rate = 48_000_u32;
            let mut frames = 48_000_u32;
            let mut frequency = 440.0_f64;
            let mut velocity = 1.0_f64;
            let mut seed = 0_u64;
            let mut fuel = functone_plugin_host::DEFAULT_FUEL_PER_CALL;
            let mut output: Option<PathBuf> = None;
            let mut i = 3;
            while i < args.len() {
                let name = &args[i];
                if name == "--json" {
                    i += 1;
                    continue;
                }
                let value = args
                    .get(i + 1)
                    .ok_or_else(|| format!("missing value for {name}"))?;
                match name.as_str() {
                    "--sample-rate" => rate = parse(value, name)?,
                    "--frames" => frames = parse(value, name)?,
                    "--frequency" => frequency = parse(value, name)?,
                    "--velocity" => velocity = parse(value, name)?,
                    "--seed" => seed = parse(value, name)?,
                    "--fuel" => fuel = parse(value, name)?,
                    "-o" | "--output" => output = Some(PathBuf::from(value)),
                    _ => return Err(format!("unknown plugin test option `{name}`")),
                }
                i += 2;
            }
            if frames == 0 || frames > 10_000_000 {
                return Err("frames must be in 1..=10000000".into());
            }
            if !frequency.is_finite() || frequency <= 0.0 || frequency >= rate as f64 / 2.0 {
                return Err("frequency must be finite, positive, and below Nyquist".into());
            }
            if !velocity.is_finite() || !(0.0..=1.0).contains(&velocity) {
                return Err("velocity must be finite and within 0..=1".into());
            }
            let output = output.ok_or_else(|| "-o OUTPUT.wav is required".to_string())?;
            let sample_rate =
                SampleRate::new(rate).ok_or_else(|| "sample rate must be positive".to_string())?;
            let context = VoiceContextV1 {
                sample_rate: rate,
                channel_count: 1,
                voice_start_frame: 0,
                seed,
                frequency_hz: frequency,
                velocity,
                gate_frames: frames as u64,
            };
            let fuel_policy = functone_plugin_host::PluginFuelPolicy {
                per_call: fuel,
                ..functone_plugin_host::PluginFuelPolicy::default()
            }
            .validate()
            .map_err(|error| error.to_string())?;
            let ledger = functone_plugin_host::PluginFuelLedger::default();
            let mut instance = PluginInstance::new_with_policy_and_parameters(
                &bundle,
                context,
                fuel_policy,
                ledger.clone(),
                &[],
            )
            .map_err(|e| e.to_string())?;
            let mut samples = Vec::with_capacity(frames as usize);
            let mut start = 0_u64;
            while start < frames as u64 {
                let count = ((frames as u64 - start)
                    .min(functone_plugin_host::MAX_PROCESS_BLOCK_FRAMES as u64))
                    as u32;
                samples.extend(
                    instance
                        .process_source_block(start, count)
                        .map_err(|e| e.to_string())?
                        .into_iter()
                        .map(Sample::from_raw),
                );
                start += count as u64;
            }
            instance.destroy().map_err(|e| e.to_string())?;
            let usage = ledger.snapshot();
            let buffer = AudioBuffer::from_channels(vec![samples])
                .map_err(|e| format!("invalid plugin audio: {e:?}"))?;
            let wav = encode_wav(&buffer, sample_rate, PcmFormat::Pcm24)
                .map_err(|e| format!("WAV encoding failed: {e:?}"))?;
            let hash = format!("{:x}", Sha256::digest(&wav));
            crate::output::write_atomic_new(&output, &wav)?;
            if json {
                println!(
                    "{{\"plugin_id\":\"{}\",\"sample_rate\":{},\"frames\":{},\"channels\":1,\"wav_bytes\":{},\"sha256\":\"{}\",\"output\":\"{}\",\"fuel_policy\":{{\"per_call\":{},\"per_note\":{},\"per_project\":{}}},\"fuel_usage\":{{\"total_consumed\":{},\"create\":{},\"process\":{},\"reset\":{},\"destroy\":{},\"allocation\":{},\"other\":{},\"calls\":{},\"process_calls\":{},\"instances\":{},\"engine_creation_nanoseconds\":{},\"module_compile_nanoseconds\":{},\"instance_initialization_nanoseconds\":{},\"engine_creation_count\":{},\"module_compile_count\":{},\"module_cache_hits\":{},\"module_cache_misses\":{},\"module_cache_evictions\":{},\"module_cache_entries\":{},\"module_cache_bytes\":{}}}}}",
                    escape(&bundle.manifest.plugin_id),
                    rate,
                    frames,
                    wav.len(),
                    hash,
                    escape(&output.display().to_string()),
                    fuel_policy.per_call,
                    fuel_policy.per_note,
                    fuel_policy.per_project,
                    usage.total_consumed,
                    usage.create_fuel,
                    usage.process_fuel,
                    usage.reset_fuel,
                    usage.destroy_fuel,
                    usage.allocation_fuel,
                    usage.other_fuel,
                    usage.guest_call_count,
                    usage.process_call_count,
                    usage.instance_count,
                    usage.engine_creation_nanoseconds,
                    usage.module_compile_nanoseconds,
                    usage.instance_initialization_nanoseconds,
                    usage.engine_creation_count,
                    usage.module_compile_count,
                    usage.module_cache_hits,
                    usage.module_cache_misses,
                    usage.module_cache_evictions,
                    usage.module_cache_entries,
                    usage.module_cache_bytes
                );
            } else {
                println!(
                    "Rendered {} frames at {rate} Hz to {} (SHA-256 {hash})",
                    frames,
                    output.display()
                );
            }
            Ok(())
        }
        _ => Err(format!(
            "unknown plugin command `{subcommand}`; expected inspect or test"
        )),
    }
}

#[cfg(feature = "plugin-wasmtime")]
fn run_v2_standalone_test(
    args: &[String],
    bundle_path: &str,
    bundle: &functone_plugin_host::ValidatedBundleV2,
) -> Result<(), String> {
    let json_requested = args.iter().any(|arg| arg == "--json");
    let result = run_v2_standalone_test_inner(args, bundle_path, bundle);
    match result {
        Ok(()) => Ok(()),
        Err(error) if json_requested => {
            let mut report: serde_json::Value =
                serde_json::from_str(&crate::project_v2::failure_report(&error))
                    .map_err(|parse_error| parse_error.to_string())?;
            let object = report
                .as_object_mut()
                .ok_or("standalone failure report must be a JSON object")?;
            object.remove("project_format_version");
            object.insert("code".into(), standalone_failure_code(&error).into());
            object.insert("plugin_id".into(), bundle.manifest.plugin_id.clone().into());
            object.insert(
                "plugin_version".into(),
                bundle.manifest.plugin_version.clone().into(),
            );
            object.insert(
                "manifest_version".into(),
                bundle.manifest.manifest_version.into(),
            );
            object.insert("abi_version".into(), bundle.manifest.abi_version.into());
            let stage = object
                .get("fuel_diagnostic")
                .and_then(|diagnostic| diagnostic.get("stage"))
                .and_then(serde_json::Value::as_str)
                .unwrap_or_else(|| standalone_failure_stage(&error));
            object.insert("stage".into(), stage.into());
            let effective_block_frames = option_value(args, "--plugin-block-frames")
                .and_then(|value| value.parse::<u32>().ok())
                .unwrap_or(functone_plugin_host::MAX_PROCESS_BLOCK_FRAMES)
                .min(bundle.manifest.resources.max_block_frames)
                .min(functone_plugin_host::MAX_PROCESS_BLOCK_FRAMES);
            object.insert(
                "fuel_policy".into(),
                standalone_fuel_policy_json(args, effective_block_frames),
            );
            object.insert(
                "requested_plugin_block_frames".into(),
                option_value(args, "--plugin-block-frames")
                    .and_then(|value| value.parse::<u32>().ok())
                    .map_or(serde_json::Value::Null, serde_json::Value::from),
            );
            object.insert(
                "effective_plugin_block_frames".into(),
                effective_block_frames.into(),
            );
            if let Some(diagnostic) = object.get("fuel_diagnostic") {
                let budget_kind = diagnostic["budget_kind"].clone();
                let block_start = diagnostic["process_block_start_frame"].clone();
                let frame_count = diagnostic["frame_count"].clone();
                object.insert("budget_kind".into(), budget_kind);
                object.insert("process_block_start_frame".into(), block_start);
                object.insert("frame_count".into(), frame_count);
            } else {
                object.insert("budget_kind".into(), serde_json::Value::Null);
                object.insert("process_block_start_frame".into(), serde_json::Value::Null);
                object.insert("frame_count".into(), serde_json::Value::Null);
            }
            println!("{report}");
            Err("ABI v2 standalone test failed; see JSON report".into())
        }
        Err(error) => Err(error),
    }
}

#[cfg(feature = "plugin-wasmtime")]
fn run_v2_standalone_test_inner(
    args: &[String],
    bundle_path: &str,
    bundle: &functone_plugin_host::ValidatedBundleV2,
) -> Result<(), String> {
    let mut sample_rate = None;
    let mut frames = None;
    let mut events_path = None;
    let mut seed = 0_u64;
    let mut block_frames = None;
    let mut fuel = functone_plugin_host::InstrumentFuelPolicyV2::default();
    let mut output = None;
    let mut json = false;
    let mut plugin_diagnostics = false;
    let mut seen = std::collections::BTreeSet::new();
    let mut index = 3;
    while index < args.len() {
        let option = args[index].as_str();
        if matches!(option, "--frequency" | "--velocity" | "--fuel") {
            return Err(format!(
                "ABI v1-only option `{option}` cannot be used with an ABI v2 Bundle"
            ));
        }
        if option == "--json" {
            if json {
                return Err("--json may only be specified once".into());
            }
            json = true;
            index += 1;
            continue;
        }
        if option == "--plugin-diagnostics" {
            if plugin_diagnostics {
                return Err("--plugin-diagnostics may only be specified once".into());
            }
            plugin_diagnostics = true;
            index += 1;
            continue;
        }
        let value = args
            .get(index + 1)
            .ok_or_else(|| format!("missing value for {option}"))?;
        let key = if option == "--output" { "-o" } else { option };
        if !seen.insert(key) {
            return Err(format!("{option} may only be specified once"));
        }
        match option {
            "--sample-rate" => {
                if sample_rate.replace(parse(value, option)?).is_some() {
                    return Err("--sample-rate may only be specified once".into());
                }
            }
            "--frames" => {
                if frames.replace(parse(value, option)?).is_some() {
                    return Err("--frames may only be specified once".into());
                }
            }
            "--events" => {
                if events_path.replace(PathBuf::from(value)).is_some() {
                    return Err("--events may only be specified once".into());
                }
            }
            "--seed" => seed = parse(value, option)?,
            "--plugin-block-frames" => {
                if block_frames.is_some() {
                    return Err("--plugin-block-frames may only be specified once".into());
                }
                let parsed = parse::<u32>(value, option)?;
                if !matches!(parsed, 256 | 512 | 1024 | 2048 | 4096) {
                    return Err(
                        "--plugin-block-frames must be one of 256, 512, 1024, 2048, or 4096".into(),
                    );
                }
                block_frames = Some(parsed);
            }
            "--plugin-fuel-per-call" => {
                fuel.per_call = parse(value, option)?;
                fuel.process_fuel_per_frame = None;
            }
            "--plugin-fuel-per-note" => fuel.per_instrument = parse(value, option)?,
            "--plugin-fuel-total" => fuel.per_project = parse(value, option)?,
            "-o" | "--output" => {
                if output.replace(PathBuf::from(value)).is_some() {
                    return Err("output path may only be specified once".into());
                }
            }
            _ => return Err(format!("unknown ABI v2 plugin test option `{option}`")),
        }
        index += 2;
    }
    let sample_rate = sample_rate.ok_or("--sample-rate HZ is required for ABI v2 test")?;
    let frames = frames.ok_or("--frames N is required for ABI v2 test")?;
    let output = output.ok_or("-o OUTPUT.wav is required for ABI v2 test")?;
    if plugin_diagnostics && !json {
        return Err("--plugin-diagnostics requires --json".into());
    }
    if !(8_000..=384_000).contains(&sample_rate) {
        return Err("--sample-rate must be in 8000..=384000".into());
    }
    if frames == 0 || frames > 8_000_000 {
        return Err("--frames must be in 1..=8000000".into());
    }
    fuel.validate().map_err(|error| error.to_string())?;
    if bundle.manifest.kind != functone_plugin_host::PluginKindV2::Instrument {
        return Err(format!(
            "ABI v2 {} Bundle {} v{} is recognized, but standalone test supports Instrument only",
            match bundle.manifest.kind {
                functone_plugin_host::PluginKindV2::Effect => "Effect",
                functone_plugin_host::PluginKindV2::Resonator => "Resonator",
                functone_plugin_host::PluginKindV2::Instrument => unreachable!(),
            },
            bundle.manifest.plugin_id,
            bundle.manifest.plugin_version
        ));
    }
    crate::project_v2::render_standalone_instrument_test(
        Path::new(bundle_path),
        bundle,
        crate::project_v2::StandaloneInstrumentTestConfig {
            sample_rate_hz: sample_rate,
            frames,
            events_path: events_path.as_deref(),
            seed,
            requested_block_frames: block_frames,
            fuel,
            output_path: &output,
            json,
            plugin_diagnostics,
        },
    )
}

#[cfg(feature = "plugin-wasmtime")]
fn option_value<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.windows(2)
        .find(|pair| pair[0] == name)
        .map(|pair| pair[1].as_str())
}

#[cfg(feature = "plugin-wasmtime")]
fn standalone_fuel_policy_json(args: &[String], effective_block_frames: u32) -> serde_json::Value {
    let defaults = functone_plugin_host::InstrumentFuelPolicyV2::default();
    let mut policy = defaults;
    if let Some(value) =
        option_value(args, "--plugin-fuel-per-call").and_then(|value| value.parse::<u64>().ok())
    {
        policy.per_call = value;
        policy.process_fuel_per_frame = None;
    }
    if let Some(value) =
        option_value(args, "--plugin-fuel-per-note").and_then(|value| value.parse::<u64>().ok())
    {
        policy.per_instrument = value;
    }
    if let Some(value) =
        option_value(args, "--plugin-fuel-total").and_then(|value| value.parse::<u64>().ok())
    {
        policy.per_project = value;
    }
    serde_json::json!({
        "per_call": policy.per_call,
        "per_instrument": policy.per_instrument,
        "per_project": policy.per_project,
        "mode": policy.policy_mode(),
        "explicit_per_call_override": policy.process_fuel_per_frame.is_none(),
        "base_per_call": policy.per_call,
        "process_fuel_per_frame": policy.process_fuel_per_frame,
        "effective_block_frames": effective_block_frames,
        "effective_max_process_call": policy.effective_process_call_ceiling(effective_block_frames).ok(),
        "hard_per_call_ceiling": functone_plugin_host::MAX_FUEL_PER_CALL
    })
}

#[cfg(feature = "plugin-wasmtime")]
fn standalone_failure_stage(error: &str) -> &'static str {
    let lower = error.to_ascii_lowercase();
    if lower.contains("standalone test supports") || lower.contains("requires an inputless") {
        "capability_validation"
    } else if lower.contains("create failed") || lower.contains("create export") {
        "create"
    } else if lower.contains("process failed") || lower.contains("process export") {
        "process"
    } else if lower.contains("destroy failed") || lower.contains("destroy export") {
        "destroy"
    } else if lower.contains("reset") {
        "reset"
    } else if lower.contains("bundle") || lower.contains("manifest") {
        "bundle_validation"
    } else if lower.contains("event") {
        "event_validation"
    } else if lower.contains("resource") || lower.contains("fuel") {
        "resource_preflight"
    } else {
        "preflight"
    }
}

#[cfg(feature = "plugin-wasmtime")]
fn standalone_failure_code(error: &str) -> &'static str {
    if error.contains("PLUGIN_FUEL_DIAGNOSTIC=") {
        return "plugin_fuel_exhausted";
    }
    let lower = error.to_ascii_lowercase();
    if lower.contains("standalone test supports") || lower.contains("requires an inputless") {
        "unsupported_capability"
    } else if lower.contains("manifest") || lower.contains("bundle") || lower.contains("sha-256") {
        "bundle_invalid"
    } else if lower.contains("module structure") || lower.contains("wasm") {
        "module_invalid"
    } else if lower.contains("unsupported")
        || lower.contains("requires an inputless")
        || lower.contains("instrument only")
    {
        "unsupported_capability"
    } else if lower.contains("memory") || lower.contains("resource limit") {
        "resource_limit"
    } else if lower.contains("invalid output") {
        "invalid_guest_output"
    } else if lower.contains("trap") || lower.contains("guest") {
        "guest_trap"
    } else if lower.contains("fuel") {
        "fuel_exhausted"
    } else {
        "input_invalid"
    }
}

#[cfg(feature = "plugin-wasmtime")]
fn parse<T: std::str::FromStr>(value: &str, name: &str) -> Result<T, String> {
    value
        .parse()
        .map_err(|_| format!("invalid value for {name}: {value}"))
}

#[cfg(feature = "plugin-wasmtime")]
fn escape(value: &str) -> String {
    let mut out = String::new();
    for c in value.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c <= '\u{1f}' => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}
