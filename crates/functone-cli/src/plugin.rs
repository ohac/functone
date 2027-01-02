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
    let Some(subcommand) = args.get(1).map(String::as_str) else {
        return Err("usage: functone plugin <inspect|test> BUNDLE [OPTIONS]".into());
    };
    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        println!(
            "Native WASM plugin commands\\n  functone plugin inspect BUNDLE [--json]\\n  functone plugin test BUNDLE --sample-rate HZ --frames N [--events FILE.json] [--seed N] [--plugin-block-frames N] [--plugin-fuel-per-call N] [--plugin-fuel-per-note N] [--plugin-fuel-total N] [-o OUTPUT.wav] [--plugin-diagnostics --json]  # Manifest v3 / ABI v2 Instrument\\nOnly strict Manifest v3 Bundles are accepted. Project v3 supports declared data bindings; standalone test rejects required data assets because it has no data-source option. Effects and Resonators are not standalone-testable. Inspect validates Manifest, Module structure, and declared Bundle data without Guest DSP. Fuel is an instruction budget, not a timeout."
        );
        return Ok(());
    }
    let bundle_path = args
        .get(2)
        .ok_or_else(|| "plugin bundle path is required".to_string())?;
    let json = args.iter().any(|arg| arg == "--json");
    let bundle = match functone_plugin_host::validate_bundle_v3(bundle_path) {
        Ok(bundle) => bundle,
        Err(error) if subcommand == "test" && json => {
            let mut report: serde_json::Value =
                serde_json::from_str(&crate::project_v2::failure_report(&error.to_string()))
                    .map_err(|e| e.to_string())?;
            if let Some(object) = report.as_object_mut() {
                object.remove("project_format_version");
                object.insert(
                    "code".into(),
                    standalone_failure_code(&error.to_string()).into(),
                );
                object.insert("stage".into(), "bundle_validation".into());
                object.insert("manifest_version".into(), serde_json::Value::Null);
                object.insert("abi_version".into(), serde_json::Value::Null);
            }
            println!("{report}");
            return Err("Plugin Test Bundle validation failed; see JSON report".into());
        }
        Err(error) => return Err(error.to_string()),
    };
    if subcommand == "test" {
        return run_v2_standalone_test(args, bundle_path, &bundle);
    }
    if subcommand != "inspect" {
        return Err(format!("unknown plugin command `{subcommand}`"));
    }
    if args.len() > 4 || args.iter().skip(3).any(|arg| arg != "--json") {
        return Err("unexpected plugin inspect option".into());
    }
    let runtime =
        functone_plugin_host::PluginRuntime::new(functone_plugin_host::PluginFuelLedger::default())
            .map_err(|error| format!("cannot initialize Plugin validator: {error}"))?;
    runtime
        .validate_module_structure_v2(&bundle)
        .map_err(|error| format!("ABI v2 Module structure is invalid: {error}"))?;
    crate::plugin_manager::read_v3_bundle_data_files(&bundle)?;
    let manifest = &bundle.manifest;
    let stereo = manifest
        .audio
        .inputs
        .iter()
        .chain(&manifest.audio.outputs)
        .any(|port| port.channel_count == 2);
    let executable = crate::project_v2::v2_capability_report(manifest, true);
    let report = serde_json::json!({
        "plugin_id": manifest.plugin_id, "plugin_version": manifest.plugin_version,
        "manifest_version": 3, "abi_version": 2, "kind": manifest.kind,
        "module": manifest.module, "module_sha256": bundle.module_sha256,
        "manifest_sha256": bundle.manifest_sha256, "audio": manifest.audio,
        "mono_capability": !stereo, "stereo_capability": stereo,
        "resources": manifest.resources, "parameters": manifest.parameters,
        "event_capabilities": manifest.events, "audio_input_capabilities": manifest.audio.inputs,
        "audio_output_capabilities": manifest.audio.outputs, "query_capabilities": manifest.queries,
        "asset_requirements": manifest.data_assets, "host_executability": executable["current_host"],
        "capability_executability": executable, "manifest_valid": true,
        "module_structure_valid": true, "guest_dsp_executed": false,
        "host_resource_limits": {"max_active_instrument_instances":16,"max_guest_memory_bytes_per_instance":67108864,"max_aggregate_guest_memory_bytes":268435456}
    });
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?
        );
    } else {
        println!(
            "{} v{} (Manifest v3, ABI v2, {:?})\\nModule structure and declared Bundle data are valid; Guest DSP was not executed.\\nStereo declared: {}",
            manifest.plugin_id, manifest.plugin_version, manifest.kind, stereo
        );
    }
    Ok(())
}

#[cfg(feature = "plugin-wasmtime")]
fn run_v2_standalone_test(
    args: &[String],
    bundle_path: &str,
    bundle: &functone_plugin_host::ValidatedBundleV3,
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
    bundle: &functone_plugin_host::ValidatedBundleV3,
) -> Result<(), String> {
    use std::path::{Path, PathBuf};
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
    if bundle.manifest.kind != functone_plugin_host::PluginKind::Instrument {
        return Err(format!(
            "ABI v2 {} Bundle {} v{} is recognized, but standalone test supports Instrument only",
            match bundle.manifest.kind {
                functone_plugin_host::PluginKind::Effect => "Effect",
                functone_plugin_host::PluginKind::Resonator => "Resonator",
                functone_plugin_host::PluginKind::Instrument => unreachable!(),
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
