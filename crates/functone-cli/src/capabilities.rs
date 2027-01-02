//! Current CLI capability discovery.

pub(crate) fn run(args: &[String]) -> Result<(), String> {
    let args = args
        .strip_prefix(&["capabilities".to_owned()])
        .unwrap_or(args);
    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        println!(
            "Describe current Project v3 Engine and independent WAV/Plugin capabilities. Usage: functone capabilities [--json]"
        );
        return Ok(());
    }
    let json = args.iter().any(|arg| arg == "--json");
    if args.iter().any(|arg| arg != "--json") {
        return Err("capabilities accepts only --json".into());
    }
    if json {
        println!(
            "{{\"capabilities_version\":2,\"project_format\":{{\"supported_versions\":[3],\"standard\":3}},\"plugin_runtime\":{{\"abi_version\":2,\"manifest_version\":3,\"native_wasmtime\":{},\"tiny_supported\":false}},\"rendering\":{{\"full\":true,\"node_output\":true,\"stems\":true,\"exact_range\":true,\"mono\":true,\"stereo\":true}},\"independent_tools\":[\"wav_info\",\"wav_analysis\",\"standalone_sine\",\"plugin_management\",\"standalone_instrument_test\"],\"retired\":[\"project_v1\",\"project_v2\",\"abi_v1\",\"legacy_project_editing\",\"legacy_midi_project_conversion\"]}}",
            cfg!(feature = "plugin-wasmtime")
        );
    } else {
        println!(
            "Project v3 Engine; Plugin ABI v2 / Manifest v3; Native Wasmtime: {}; Tiny Plugin execution: unavailable; Stereo and mono Full/Node/Stem/Exact Range rendering supported.",
            cfg!(feature = "plugin-wasmtime")
        );
    }
    Ok(())
}
