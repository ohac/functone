use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicUsize, Ordering},
};

static NEXT: AtomicUsize = AtomicUsize::new(0);

fn temp() -> PathBuf {
    let path = std::env::temp_dir().join(format!(
        "functone-plugin-manager-cli-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir(&path).unwrap();
    path
}

fn ride_bundle() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../plugins/ride-cymbal/bundle")
}

#[cfg(feature = "plugin-wasmtime")]
fn sine_bundle() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../plugins/test-sine/bundle")
}

fn run(root: &PathBuf, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_functone"))
        .args(args)
        .env("FUNCTONE_PLUGIN_DIR", root)
        .env_remove("FUNCTONE_PLUGIN_REGISTRY")
        .output()
        .unwrap()
}

fn synthetic_v2_bundle(root: &Path, kind: &str) -> PathBuf {
    let path = root.join(format!("bundle-{kind}"));
    fs::create_dir(&path).unwrap();
    let wasm = wat::parse_str(
        r#"(module
          (memory (export "memory") 1)
          (func (export "functone_abi_version") (result i32) i32.const 2)
          (func (export "functone_alloc") (param i32 i32) (result i32) i32.const 1024)
          (func (export "functone_dealloc") (param i32 i32 i32) (result i32) i32.const 0)
          (func (export "functone_v2_instrument_create") (param i32 i32) (result i32) i32.const 1)
          (func (export "functone_v2_process") (param i32 i32) (result i32) i32.const 0)
          (func (export "functone_v2_reset") (param i32 i32) (result i32) i32.const 0)
          (func (export "functone_v2_instrument_destroy") (param i32 i32) (result i32) i32.const 0))"#,
    )
    .unwrap();
    let hash = format!("{:x}", Sha256::digest(&wasm));
    fs::write(path.join("module.wasm"), &wasm).unwrap();
    let (inputs, events, output_id) = if kind == "instrument" {
        (
            serde_json::json!([]),
            serde_json::json!(["strike", "reset"]),
            "audio",
        )
    } else {
        (
            serde_json::json!([{"id":"input","channel_count":1,"channel_layout":"mono","sample_format":"q4_28_planar_i32_le"}]),
            serde_json::json!(["reset"]),
            "output",
        )
    };
    let manifest = serde_json::json!({
        "manifest_version": 2,
        "plugin_id": format!("org.test.discovery-{kind}"),
        "plugin_version": "1.0.0",
        "abi_version": 2,
        "module": "module.wasm",
        "sha256": hash,
        "kind": kind,
        "events": events,
        "audio": {
            "inputs": inputs,
            "outputs": [{"id":output_id,"channel_count":1,"channel_layout":"mono","sample_format":"q4_28_planar_i32_le"}]
        },
        "parameters": [],
        "queries": ["state_query"],
        "resources": {"guest_memory_bytes":65536,"max_block_frames":4096,"max_events_per_block":1024,"max_assets_bytes":0}
    });
    fs::write(
        path.join("plugin.json"),
        serde_json::to_vec(&manifest).unwrap(),
    )
    .unwrap();
    path
}

#[test]
fn v2_allowed_values_are_preserved_by_info_and_inspect_json() {
    let root = temp();
    let bundle = synthetic_v2_bundle(&root, "instrument");
    let manifest_path = bundle.join("plugin.json");
    let mut manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(&manifest_path).unwrap()).unwrap();
    manifest["parameters"] = serde_json::json!([{
        "id":"preset",
        "value_type":"string",
        "required":false,
        "default":"kit",
        "allowed_values":["kit","maple"]
    }]);
    fs::write(
        &manifest_path,
        serde_json::to_vec_pretty(&manifest).unwrap(),
    )
    .unwrap();

    let installed = run(&root, &["plugin", "install", bundle.to_str().unwrap()]);
    assert!(
        installed.status.success(),
        "{}",
        String::from_utf8_lossy(&installed.stderr)
    );
    let info = run(
        &root,
        &["plugin", "info", "org.test.discovery-instrument", "--json"],
    );
    assert!(info.status.success());
    let info: serde_json::Value = serde_json::from_slice(&info.stdout).unwrap();
    assert_eq!(
        info["parameters"][0]["allowed_values"],
        serde_json::json!(["kit", "maple"])
    );

    #[cfg(feature = "plugin-wasmtime")]
    {
        let inspected = run(
            &root,
            &["plugin", "inspect", bundle.to_str().unwrap(), "--json"],
        );
        assert!(
            inspected.status.success(),
            "{}",
            String::from_utf8_lossy(&inspected.stderr)
        );
        let inspected: serde_json::Value = serde_json::from_slice(&inspected.stdout).unwrap();
        assert_eq!(
            inspected["parameters"][0]["allowed_values"],
            serde_json::json!(["kit", "maple"])
        );
    }
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn v3_static_data_manifest_is_discovered_installed_and_reported() {
    let root = temp();
    let bundle = synthetic_v2_bundle(&root, "effect");
    let manifest_path = bundle.join("plugin.json");
    let mut manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(&manifest_path).unwrap()).unwrap();
    manifest["manifest_version"] = serde_json::json!(3);
    manifest["resources"]["max_assets_bytes"] = serde_json::json!(8);
    fs::create_dir(bundle.join("data")).unwrap();
    fs::write(bundle.join("data/patch.bin"), b"bytes").unwrap();
    manifest["data_assets"] = serde_json::json!([{
        "id":"patch",
        "name":"Default Patch",
        "kind":17,
        "media_type":"application/octet-stream",
        "format":"fm_patch",
        "format_version":1,
        "required":true,
        "max_bytes":8,
        "bundle_file":"data/patch.bin",
        "sha256":format!("{:x}", Sha256::digest(b"bytes"))
    }]);
    fs::write(
        &manifest_path,
        serde_json::to_vec_pretty(&manifest).unwrap(),
    )
    .unwrap();

    #[cfg(feature = "plugin-wasmtime")]
    {
        let inspected = run(
            &root,
            &["plugin", "inspect", bundle.to_str().unwrap(), "--json"],
        );
        assert!(
            inspected.status.success(),
            "{}",
            String::from_utf8_lossy(&inspected.stderr)
        );
        let inspected: serde_json::Value = serde_json::from_slice(&inspected.stdout).unwrap();
        assert_eq!(inspected["manifest_version"], 3);
        assert_eq!(inspected["data_assets"][0]["id"], "patch");
        assert_eq!(inspected["guest_dsp_executed"], false);
        assert_eq!(inspected["host_executability"]["project_v3_renderer"], true);
        assert_eq!(
            inspected["host_executability"]["project_v2_renderer"],
            false
        );
    }

    let installed = run(&root, &["plugin", "install", bundle.to_str().unwrap()]);
    assert!(
        installed.status.success(),
        "{}",
        String::from_utf8_lossy(&installed.stderr)
    );
    let listed = run(&root, &["plugin", "list", "--json"]);
    assert!(listed.status.success());
    let listed: serde_json::Value = serde_json::from_slice(&listed.stdout).unwrap();
    assert_eq!(listed[0]["manifest_version"], 3);
    assert_eq!(listed[0]["abi_version"], 2);
    assert_eq!(listed[0]["kind"], "effect");
    assert_eq!(listed[0]["status"], "valid");
    let installed_data = root
        .join("org.test.discovery-effect")
        .join("1.0.0/data/patch.bin");
    assert_eq!(fs::read(installed_data).unwrap(), b"bytes");

    let info = run(
        &root,
        &["plugin", "info", "org.test.discovery-effect", "--json"],
    );
    assert!(info.status.success());
    let info: serde_json::Value = serde_json::from_slice(&info.stdout).unwrap();
    assert_eq!(info["manifest_version"], 3);
    assert_eq!(info["data_assets"][0]["id"], "patch");
    assert_eq!(info["guest_dsp_executed"], false);
    assert_eq!(info["host_executability"]["project_v2_renderer"], false);
    assert_eq!(
        info["host_executability"]["project_v3_renderer"],
        cfg!(feature = "plugin-wasmtime")
    );

    let verified = run(
        &root,
        &["plugin", "verify", "org.test.discovery-effect", "--json"],
    );
    assert!(verified.status.success());
    let verified: serde_json::Value = serde_json::from_slice(&verified.stdout).unwrap();
    assert_eq!(verified["manifest_version"], 3);
    assert_eq!(
        verified["verification_scope"],
        "manifest_module_and_bundle_data_hash_integrity"
    );
    assert_eq!(verified["data_declarations"][0]["id"], "patch");
    assert_eq!(verified["guest_dsp_executed"], false);

    #[cfg(feature = "plugin-wasmtime")]
    {
        let unsupported_test = run(
            &root,
            &["plugin", "test", bundle.to_str().unwrap(), "--json"],
        );
        assert!(!unsupported_test.status.success());
        assert!(String::from_utf8_lossy(&unsupported_test.stderr).contains("Manifest v3"));
    }
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn cli_manager_lifecycle_works_in_plugin_disabled_builds() {
    let root = temp();
    let source = ride_bundle();
    let installed = run(&root, &["plugin", "install", source.to_str().unwrap()]);
    assert!(
        installed.status.success(),
        "{}",
        String::from_utf8_lossy(&installed.stderr)
    );
    let listed = run(&root, &["plugin", "list", "--json"]);
    assert!(listed.status.success());
    let list: serde_json::Value = serde_json::from_slice(&listed.stdout).unwrap();
    assert_eq!(list[0]["id"], "org.functone.ride-cymbal");
    assert_eq!(list[0]["version"], "1.0.0");
    assert_eq!(list[0]["status"], "valid");
    let info = run(
        &root,
        &["plugin", "info", "org.functone.ride-cymbal", "--json"],
    );
    assert!(
        info.status.success(),
        "{}",
        String::from_utf8_lossy(&info.stderr)
    );
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&info.stdout).unwrap()["plugin_version"],
        "1.0.0"
    );
    let verify = run(
        &root,
        &["plugin", "verify", "org.functone.ride-cymbal", "--json"],
    );
    assert!(verify.status.success());
    let path = run(&root, &["plugin", "path", "org.functone.ride-cymbal"]);
    assert!(path.status.success());
    let remove = run(
        &root,
        &[
            "plugin",
            "remove",
            "org.functone.ride-cymbal",
            "--version",
            "1.0.0",
        ],
    );
    assert!(remove.status.success());
    #[cfg(not(feature = "plugin-wasmtime"))]
    {
        let execution = run(
            &root,
            &[
                "plugin",
                "test",
                source.to_str().unwrap(),
                "--frames",
                "32",
                "-o",
                root.join("out.wav").to_str().unwrap(),
            ],
        );
        assert!(!execution.status.success());
        assert!(String::from_utf8_lossy(&execution.stderr).contains("plugin support is disabled"));
    }
    let _ = fs::remove_dir_all(root);
}

#[test]
fn abi_v2_local_discovery_supports_all_kinds_without_execution() {
    let root = temp();
    let mut bundles = Vec::new();
    for kind in ["instrument", "effect", "resonator"] {
        let bundle = synthetic_v2_bundle(&root, kind);
        let installed = run(&root, &["plugin", "install", bundle.to_str().unwrap()]);
        assert!(
            installed.status.success(),
            "{}",
            String::from_utf8_lossy(&installed.stderr)
        );
        bundles.push((kind, bundle));
    }
    let stereo_bundle = root.join("bundle-effect-stereo");
    fs::create_dir(&stereo_bundle).unwrap();
    fs::copy(
        bundles[1].1.join("module.wasm"),
        stereo_bundle.join("module.wasm"),
    )
    .unwrap();
    let mut stereo_manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(bundles[1].1.join("plugin.json")).unwrap()).unwrap();
    stereo_manifest["plugin_id"] = "org.test.discovery-stereo-effect".into();
    for ports_key in ["inputs", "outputs"] {
        for port in stereo_manifest["audio"][ports_key].as_array_mut().unwrap() {
            port["channel_count"] = 2.into();
            port["channel_layout"] = "stereo_lr".into();
        }
    }
    fs::write(
        stereo_bundle.join("plugin.json"),
        serde_json::to_vec(&stereo_manifest).unwrap(),
    )
    .unwrap();
    let stereo_install = run(
        &root,
        &["plugin", "install", stereo_bundle.to_str().unwrap()],
    );
    assert!(
        stereo_install.status.success(),
        "{}",
        String::from_utf8_lossy(&stereo_install.stderr)
    );
    let listed = run(&root, &["plugin", "list", "--json"]);
    assert!(
        listed.status.success(),
        "{}",
        String::from_utf8_lossy(&listed.stderr)
    );
    let list: serde_json::Value = serde_json::from_slice(&listed.stdout).unwrap();
    for kind in ["instrument", "effect", "resonator"] {
        let record = list
            .as_array()
            .unwrap()
            .iter()
            .find(|record| record["kind"] == kind)
            .unwrap();
        assert_eq!(record["manifest_version"], 2);
        assert_eq!(record["abi_version"], 2);
        assert_eq!(record["status"], "valid");
        assert_eq!(record["origin"], "local");
    }
    let plain_list = run(&root, &["plugin", "list"]);
    assert!(plain_list.status.success());
    let plain_list = String::from_utf8(plain_list.stdout).unwrap();
    assert!(plain_list.contains("Manifest v2 / ABI v2  instrument"));
    assert!(plain_list.contains("Manifest v2 / ABI v2  effect"));
    assert!(plain_list.contains("Manifest v2 / ABI v2  resonator"));
    for kind in ["instrument", "effect", "resonator"] {
        let id = format!("org.test.discovery-{kind}");
        let info = run(&root, &["plugin", "info", &id, "--json"]);
        assert!(
            info.status.success(),
            "{}",
            String::from_utf8_lossy(&info.stderr)
        );
        let info: serde_json::Value = serde_json::from_slice(&info.stdout).unwrap();
        assert_eq!(info["manifest_version"], 2);
        assert_eq!(info["kind"], kind);
        assert_eq!(info["origin"], "local");
        assert_eq!(info["host_executability"]["stereo_executable"], false);
        assert_eq!(info["capability_executability"]["manifest_valid"], true);
        assert_eq!(
            info["capability_executability"]["module_structure_validated"],
            false
        );
        assert_eq!(
            info["capability_executability"]["current_host"]["port_contract_supported"],
            true
        );
        assert_eq!(
            info["capability_executability"]["current_host"]["supported"],
            info["capability_executability"]["current_host"]["runtime_enabled"]
        );
        assert_eq!(
            info["capability_executability"]["standalone_test"]["supported"],
            kind == "instrument"
                && info["capability_executability"]["standalone_test"]["runtime_enabled"]
                    .as_bool()
                    .unwrap()
        );
        assert_eq!(
            info["capability_executability"]["project_v2_renderer"]["supported"],
            info["capability_executability"]["project_v2_renderer"]["runtime_enabled"]
        );
        let verified = run(&root, &["plugin", "verify", &id, "--json"]);
        assert!(
            verified.status.success(),
            "{}",
            String::from_utf8_lossy(&verified.stderr)
        );
        let verified: serde_json::Value = serde_json::from_slice(&verified.stdout).unwrap();
        assert_eq!(verified["manifest_version"], 2);
        assert_eq!(verified["kind"], kind);
        assert_eq!(verified["valid"], true);
        assert_eq!(
            verified["verification_scope"],
            "manifest_and_module_hash_integrity"
        );
        assert_eq!(verified["module_structure_validated"], false);
        assert_eq!(verified["guest_dsp_executed"], false);
        assert_eq!(
            verified["capability_executability"]["standalone_test"]["supported"],
            kind == "instrument"
                && verified["capability_executability"]["standalone_test"]["runtime_enabled"]
                    .as_bool()
                    .unwrap()
        );
    }
    let stereo_info = run(
        &root,
        &[
            "plugin",
            "info",
            "org.test.discovery-stereo-effect",
            "--json",
        ],
    );
    assert!(stereo_info.status.success());
    let stereo_info: serde_json::Value = serde_json::from_slice(&stereo_info.stdout).unwrap();
    assert_eq!(stereo_info["host_executability"]["stereo_declared"], true);
    assert_eq!(
        stereo_info["host_executability"]["stereo_executable"],
        cfg!(feature = "plugin-wasmtime")
    );
    assert_eq!(
        stereo_info["host_executability"]["supported_by_current_host"],
        cfg!(feature = "plugin-wasmtime")
    );
    assert_eq!(
        stereo_info["host_executability"]["direct_production_host_api"]["stereo_supported"],
        cfg!(feature = "plugin-wasmtime")
    );
    assert_eq!(
        stereo_info["capability_executability"]["project_v2_renderer"]["supported"],
        cfg!(feature = "plugin-wasmtime")
    );
    assert_eq!(
        stereo_info["capability_executability"]["project_v2_renderer"]["stereo_graph_supported"],
        cfg!(feature = "plugin-wasmtime")
    );
    assert_eq!(
        stereo_info["capability_executability"]["standalone_test"]["supported"],
        false
    );
    assert_eq!(
        stereo_info["host_resource_limits"]["max_active_instrument_instances"],
        16
    );
    let unknown_bundle = synthetic_v2_bundle(&root, "unknown-version");
    let manifest_path = unknown_bundle.join("plugin.json");
    let manifest = fs::read_to_string(&manifest_path).unwrap();
    fs::write(
        &manifest_path,
        manifest.replace("\"manifest_version\":2", "\"manifest_version\":4"),
    )
    .unwrap();
    let unknown = run(
        &root,
        &["plugin", "install", unknown_bundle.to_str().unwrap()],
    );
    assert!(!unknown.status.success());
    assert!(String::from_utf8_lossy(&unknown.stderr).contains("unsupported manifest_version 4"));
    let invalid_store = root.join("org.test.discovery-unknown-version/1.0.0");
    fs::create_dir_all(&invalid_store).unwrap();
    fs::copy(
        unknown_bundle.join("plugin.json"),
        invalid_store.join("plugin.json"),
    )
    .unwrap();
    fs::copy(
        unknown_bundle.join("module.wasm"),
        invalid_store.join("module.wasm"),
    )
    .unwrap();
    let listed = run(&root, &["plugin", "list", "--json"]);
    assert!(listed.status.success());
    let list: serde_json::Value = serde_json::from_slice(&listed.stdout).unwrap();
    let invalid = list
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["id"] == "org.test.discovery-unknown-version")
        .unwrap();
    assert!(
        invalid["status"]
            .as_str()
            .unwrap()
            .contains("unsupported manifest_version 4")
    );
    assert_eq!(invalid["manifest_version"], serde_json::Value::Null);
    #[cfg(feature = "plugin-wasmtime")]
    {
        for (kind, bundle) in &bundles {
            let inspected = run(
                &root,
                &["plugin", "inspect", bundle.to_str().unwrap(), "--json"],
            );
            assert!(
                inspected.status.success(),
                "{}",
                String::from_utf8_lossy(&inspected.stderr)
            );
            let inspected: serde_json::Value = serde_json::from_slice(&inspected.stdout).unwrap();
            assert_eq!(inspected["manifest_version"], 2);
            assert_eq!(inspected["manifest_valid"], true);
            assert_eq!(inspected["module_structure_valid"], true);
            assert_eq!(inspected["kind"], *kind);
            assert_eq!(inspected["guest_dsp_executed"], false);
            assert_eq!(
                inspected["host_executability"]["supported_by_current_host"],
                true
            );
            assert_eq!(
                inspected["capability_executability"]["standalone_test"]["supported"],
                *kind == "instrument"
            );
            assert_eq!(
                inspected["capability_executability"]["project_v2_renderer"]["supported"],
                true
            );
            assert_eq!(
                inspected["host_resource_limits"]["max_active_instrument_instances"],
                16
            );
            assert!(inspected.get("resources").is_some());
            assert!(inspected.get("event_capabilities").is_some());
            assert!(inspected.get("audio_input_capabilities").is_some());
            assert!(inspected.get("audio_output_capabilities").is_some());
        }
        let stereo_inspect = run(
            &root,
            &[
                "plugin",
                "inspect",
                stereo_bundle.to_str().unwrap(),
                "--json",
            ],
        );
        assert!(stereo_inspect.status.success());
        let stereo_inspect: serde_json::Value =
            serde_json::from_slice(&stereo_inspect.stdout).unwrap();
        assert_eq!(stereo_inspect["stereo_capability"], true);
        assert_eq!(
            stereo_inspect["host_executability"]["stereo_executable"],
            true
        );
        assert_eq!(
            stereo_inspect["host_executability"]["supported_by_current_host"],
            true
        );
        assert_eq!(
            stereo_inspect["capability_executability"]["direct_production_host_api"]["stereo_supported"],
            true
        );
        assert_eq!(
            stereo_inspect["capability_executability"]["project_v2_renderer"]["supported"],
            true
        );
        assert_eq!(
            stereo_inspect["capability_executability"]["project_v2_renderer"]["stereo_graph_supported"],
            true
        );
        assert_eq!(
            stereo_inspect["capability_executability"]["standalone_test"]["supported"],
            false
        );
        let tested = run(
            &root,
            &[
                "plugin",
                "test",
                bundles[0].1.to_str().unwrap(),
                "--frames",
                "1",
                "-o",
                root.join("unused.wav").to_str().unwrap(),
            ],
        );
        assert!(!tested.status.success());
        assert!(
            String::from_utf8_lossy(&tested.stderr)
                .contains("--sample-rate HZ is required for ABI v2 test")
        );
    }
    let _ = fs::remove_dir_all(root);
}

#[cfg(feature = "plugin-wasmtime")]
#[test]
fn installed_bundle_is_resolved_for_project_validation_and_explicit_path_wins() {
    const PROJECT: &str = include_str!("../../../examples/early_cli/plugin_source_project.json");
    let root = temp();
    let project = root.join("project.json");
    fs::write(&project, PROJECT).unwrap();
    let install = run(
        &root,
        &["plugin", "install", sine_bundle().to_str().unwrap()],
    );
    assert!(
        install.status.success(),
        "{}",
        String::from_utf8_lossy(&install.stderr)
    );
    let validate = run(&root, &["project", "validate", project.to_str().unwrap()]);
    assert!(
        validate.status.success(),
        "{}",
        String::from_utf8_lossy(&validate.stderr)
    );
    let explicit = format!("org.functone.test-sine={}", sine_bundle().display());
    let validate_explicit = run(
        &root,
        &[
            "project",
            "validate",
            project.to_str().unwrap(),
            "--plugin-bundle",
            &explicit,
        ],
    );
    assert!(
        validate_explicit.status.success(),
        "{}",
        String::from_utf8_lossy(&validate_explicit.stderr)
    );

    let full = root.join("full.wav");
    let rendered = run(
        &root,
        &[
            "project",
            "render",
            project.to_str().unwrap(),
            "-o",
            full.to_str().unwrap(),
        ],
    );
    assert!(
        rendered.status.success(),
        "{}",
        String::from_utf8_lossy(&rendered.stderr)
    );
    let range = root.join("range.wav");
    let ranged = run(
        &root,
        &[
            "project",
            "render",
            project.to_str().unwrap(),
            "--range",
            "12000f:40000f",
            "-o",
            range.to_str().unwrap(),
        ],
    );
    assert!(
        ranged.status.success(),
        "{}",
        String::from_utf8_lossy(&ranged.stderr)
    );
    let node = root.join("node.wav");
    let node_render = run(
        &root,
        &[
            "project",
            "render",
            project.to_str().unwrap(),
            "--node",
            "voice",
            "--port",
            "audio",
            "-o",
            node.to_str().unwrap(),
        ],
    );
    assert!(
        node_render.status.success(),
        "{}",
        String::from_utf8_lossy(&node_render.stderr)
    );
    assert_eq!(fs::read(&full).unwrap(), fs::read(node).unwrap());

    let request = root.join("stems.json");
    let stem_dir = root.join("stems");
    fs::write(
        &request,
        r#"{"stem_request_version":1,"graph_id":"main","stems":[{"id":"voice","node_id":"voice","port_id":"audio"}]}"#,
    )
    .unwrap();
    let stems = run(
        &root,
        &[
            "stems",
            "render",
            project.to_str().unwrap(),
            "--request",
            request.to_str().unwrap(),
            "--output-dir",
            stem_dir.to_str().unwrap(),
        ],
    );
    assert!(
        stems.status.success(),
        "{}",
        String::from_utf8_lossy(&stems.stderr)
    );
    assert_eq!(
        fs::read(&full).unwrap(),
        fs::read(stem_dir.join("voice.wav")).unwrap()
    );

    let player = root.join("player.sh");
    fs::write(&player, "#!/bin/sh\ntest -f \"$1\"\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut permissions = fs::metadata(&player).unwrap().permissions();
        permissions.set_mode(0o700);
        fs::set_permissions(&player, permissions).unwrap();
    }
    let play = Command::new(env!("CARGO_BIN_EXE_functone"))
        .args(["play", project.to_str().unwrap(), "--player"])
        .arg(&player)
        .arg("--play-cache-dir")
        .arg(root.join("play-cache"))
        .env("FUNCTONE_PLUGIN_DIR", &root)
        .output()
        .unwrap();
    assert!(
        play.status.success(),
        "{}",
        String::from_utf8_lossy(&play.stderr)
    );

    let mismatch = format!("org.functone.test-sine={}", ride_bundle().display());
    let refused = run(
        &root,
        &[
            "project",
            "validate",
            project.to_str().unwrap(),
            "--plugin-bundle",
            &mismatch,
        ],
    );
    assert!(!refused.status.success());
    assert!(String::from_utf8_lossy(&refused.stderr).contains("identity mismatch"));
    let _ = fs::remove_dir_all(root);
}
