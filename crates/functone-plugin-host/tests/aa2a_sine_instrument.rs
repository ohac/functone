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
    PluginRuntime, validate_bundle_v3,
};
use sha2::{Digest, Sha256};

const MODULE: &[u8] =
    include_bytes!("../../../plugins/sine-instrument-v2/bundle/sine-instrument-v2.wasm");
static TEMP_ID: AtomicU64 = AtomicU64::new(0);

struct TestBundle(PathBuf);
impl TestBundle {
    fn create() -> Self {
        let nonce = TEMP_ID.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("functone-aa2a-sine-{}-{nonce}", std::process::id()));
        fs::create_dir(&path).expect("create isolated test Bundle directory");
        fs::write(path.join("sine.wasm"), MODULE).expect("write test Guest module");
        let hash = hex(&Sha256::digest(MODULE));
        let manifest = format!(
            r#"{{"manifest_version":3,"plugin_id":"org.functone.sine-instrument-v2","plugin_version":"0.1.0","abi_version":2,"module":"sine.wasm","sha256":"{hash}","kind":"instrument","events":["note_on","note_off","reset"],"audio":{{"inputs":[],"outputs":[{{"id":"audio","channel_count":1,"channel_layout":"mono","sample_format":"q4_28_planar_i32_le"}}]}},"parameters":[],"queries":[],"resources":{{"guest_memory_bytes":4194304,"max_block_frames":4096,"max_events_per_block":64,"max_assets_bytes":0}},"data_assets":[]}}"#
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

fn note_on(note_id: u64, frequency_hz: f64, velocity: f64) -> Event {
    Event {
        sample_offset: 0,
        event_type: EventType::NoteOn,
        sequence: 0,
        note_id,
        payload0: frequency_hz.to_bits(),
        payload1: velocity.to_bits(),
        payload2: 0,
    }
}

#[test]
fn production_host_runs_sine_guest_with_reset_and_independent_instances() {
    let bundle_dir = TestBundle::create();
    let bundle = validate_bundle_v3(&bundle_dir.0).expect("validate v3 Guest Bundle");
    let runtime = PluginRuntime::new(PluginFuelLedger::default()).expect("create Production Host");
    let config = || InstrumentCreateConfigV2 {
        sample_rate_hz: 48_000,
        maximum_block_frames: 512,
        instance_seed: 77,
        parameters: PluginParameterSet::new(),
        assets: Vec::new(),
    };
    let policy = InstrumentFuelPolicyV2::default();
    let mut left = runtime
        .instantiate_instrument_v3(&bundle, config(), policy)
        .expect("Create first independent Instrument");
    let mut right = runtime
        .instantiate_instrument_v3(&bundle, config(), policy)
        .expect("Create second independent Instrument from cached Module");
    let mut reference = runtime
        .instantiate_instrument_v3(&bundle, config(), policy)
        .expect("Create reference Instrument");

    let on = note_on(1, 440.0, 0.75);
    let first = left.process(&[on], 256).expect("first Note On");
    assert!(first.iter().any(|sample| *sample != 0));
    assert_eq!(right.process(&[on], 256).unwrap(), first);
    reference.process(&[on], 256).unwrap();

    let second_voice = note_on(2, 660.0, 0.25);
    let changed = left
        .process(&[second_voice], 256)
        .expect("overlap second voice");
    assert_ne!(changed, first);
    let right_next = right
        .process(&[], 256)
        .expect("independent state continues");
    let reference_next = reference
        .process(&[], 256)
        .expect("reference state continues");
    assert_eq!(right_next, reference_next);
    assert_ne!(changed, right_next);

    left.reset()
        .expect("Reset Export resets Frame Clock and voices");
    assert_eq!(left.process(&[on], 256).unwrap(), first);

    let reset_then_note = [
        Event {
            sample_offset: 64,
            event_type: EventType::Reset,
            sequence: 0,
            note_id: 0,
            payload0: 0,
            payload1: 0,
            payload2: 0,
        },
        Event {
            sample_offset: 64,
            sequence: 1,
            ..note_on(3, 330.0, 0.5)
        },
    ];
    let reset_block = left.process(&reset_then_note, 128).unwrap();
    assert!(reset_block[..64].iter().any(|sample| *sample != 0));
    assert_ne!(reset_block[64..], [0; 64]);
    let fresh_note = note_on(3, 330.0, 0.5);

    let mut expected = runtime
        .instantiate_instrument_v3(&bundle, config(), policy)
        .expect("Create Reset Event comparison Instrument");
    let expected_started = expected.process(&[fresh_note], 64).unwrap();
    assert_eq!(reset_block[64..], expected_started);
    let after_event_reset = left.process(&[], 256).unwrap();
    let expected_after_reset = expected.process(&[], 256).unwrap();
    assert_eq!(after_event_reset, expected_after_reset);

    left.destroy().unwrap();
    right.destroy().unwrap();
    reference.destroy().unwrap();
    expected.destroy().unwrap();
}
