#![cfg(feature = "wasmtime")]

use std::{
    fmt::Write as _,
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

use functone_plugin_api::v2::{Event, EventType};
use functone_plugin_host::{
    InstrumentCreateConfigV2, InstrumentFuelPolicyV2, PluginFuelLedger, PluginParameterSet,
    PluginParameterValue, PluginRuntime, validate_bundle_v3,
};
use sha2::{Digest, Sha256};

const MODULE: &[u8] =
    include_bytes!("../../../plugins/parameter-sine-v2/bundle/parameter-sine-v2.wasm");
static TEMP_ID: AtomicU64 = AtomicU64::new(0);

struct TestBundle(PathBuf);
impl TestBundle {
    fn create() -> Self {
        let nonce = TEMP_ID.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "functone-aa2b-parameter-sine-{}-{nonce}",
            std::process::id()
        ));
        fs::create_dir(&path).expect("create isolated Bundle directory");
        fs::write(path.join("parameter.wasm"), MODULE).expect("write test Guest module");
        let hash = hex(&Sha256::digest(MODULE));
        let manifest = format!(
            r#"{{"manifest_version":3,"plugin_id":"org.functone.parameter-sine-v2","plugin_version":"0.1.0","abi_version":2,"module":"parameter.wasm","sha256":"{hash}","kind":"instrument","events":["note_on","note_off","reset"],"audio":{{"inputs":[],"outputs":[{{"id":"audio","channel_count":1,"channel_layout":"mono","sample_format":"q4_28_planar_i32_le"}}]}},"parameters":[{{"id":"partial_count","value_type":"i64","required":true,"minimum":1,"maximum":2}},{{"id":"brightness","value_type":"f64","required":false,"minimum":0.0,"maximum":1.0,"default":0.5}},{{"id":"include_second","value_type":"bool","required":false,"default":true}},{{"id":"style","value_type":"string","required":false,"max_length":16,"default":"bright","allowed_values":["bright","warm"]}}],"queries":[],"resources":{{"guest_memory_bytes":4194304,"max_block_frames":4096,"max_events_per_block":64,"max_assets_bytes":0}},"data_assets":[]}}"#
        );
        fs::write(path.join("plugin.json"), manifest).expect("write test Manifest");
        Self(path)
    }
}
impl Drop for TestBundle {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn hex(bytes: &[u8]) -> String {
    let mut encoded = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        write!(&mut encoded, "{byte:02x}").expect("writing to String cannot fail");
    }
    encoded
}

fn parameters(brightness: Option<f64>, style: Option<&str>) -> PluginParameterSet {
    let mut values = PluginParameterSet::new();
    values.insert("partial_count".into(), PluginParameterValue::I64(2));
    if let Some(value) = brightness {
        values.insert("brightness".into(), PluginParameterValue::F64(value));
    }
    if let Some(value) = style {
        values.insert("style".into(), PluginParameterValue::String(value.into()));
    }
    values
}

fn config(parameters: PluginParameterSet, seed: u64) -> InstrumentCreateConfigV2 {
    InstrumentCreateConfigV2 {
        sample_rate_hz: 48_000,
        maximum_block_frames: 512,
        instance_seed: seed,
        parameters,
        assets: Vec::new(),
    }
}

fn note_on(note_id: u64) -> Event {
    Event {
        sample_offset: 0,
        event_type: EventType::NoteOn,
        sequence: 0,
        note_id,
        payload0: 375.0_f64.to_bits(),
        payload1: 0.8_f64.to_bits(),
        payload2: 0,
    }
}

#[test]
fn production_host_resolves_static_parameters_once_and_preserves_them_across_reset() {
    let directory = TestBundle::create();
    let bundle = validate_bundle_v3(&directory.0).expect("validate Manifest v3 Bundle");
    let runtime = PluginRuntime::new(PluginFuelLedger::default()).expect("create Host Runtime");
    let policy = InstrumentFuelPolicyV2::default();

    let mut defaulted = runtime
        .instantiate_instrument_v3(&bundle, config(parameters(None, None), 44), policy)
        .expect("Host supplies optional defaults");
    let mut explicit = runtime
        .instantiate_instrument_v3(
            &bundle,
            config(parameters(Some(0.5), Some("bright")), 44),
            policy,
        )
        .expect("explicit values match defaults");
    assert_eq!(
        defaulted.process(&[note_on(1)], 512).unwrap(),
        explicit.process(&[note_on(1)], 512).unwrap()
    );

    defaulted.reset().expect("Reset Export succeeds");
    explicit.reset().expect("Reset Export succeeds");
    assert_eq!(
        defaulted.process(&[note_on(2)], 512).unwrap(),
        explicit.process(&[note_on(2)], 512).unwrap()
    );

    let mut warm = runtime
        .instantiate_instrument_v3(
            &bundle,
            config(parameters(Some(0.5), Some("warm")), 44),
            policy,
        )
        .expect("second allowed style");
    let warm_audio = warm.process(&[note_on(3)], 512).unwrap();
    explicit.reset().unwrap();
    let bright_audio = explicit.process(&[note_on(3)], 512).unwrap();
    assert_ne!(warm_audio, bright_audio);

    let mut bad = parameters(None, Some("dark"));
    bad.insert("partial_count".into(), PluginParameterValue::I64(2));
    assert!(
        runtime
            .instantiate_instrument_v3(&bundle, config(bad, 44), policy)
            .is_err()
    );
    let missing_required = PluginParameterSet::new();
    assert!(
        runtime
            .instantiate_instrument_v3(&bundle, config(missing_required, 44), policy)
            .is_err()
    );

    defaulted.destroy().unwrap();
    explicit.destroy().unwrap();
    warm.destroy().unwrap();
}
