use functone_plugin_api::v2::{Event, EventType};
use functone_plugin_host::{
    InstrumentCreateConfigV2, InstrumentFuelPolicyV2, PluginFuelLedger, PluginParameterSet,
    PluginRuntime, validate_bundle_v3,
};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

static NEXT_BUNDLE: AtomicU64 = AtomicU64::new(0);

struct TemporaryBundle(PathBuf);

impl Drop for TemporaryBundle {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn bundle(module: &[u8]) -> Result<TemporaryBundle, String> {
    let serial = NEXT_BUNDLE.fetch_add(1, Ordering::Relaxed);
    let root = std::env::temp_dir().join(format!(
        "functone-cy7c2a-production-host-{}-{serial}",
        std::process::id()
    ));
    fs::create_dir(&root).map_err(|error| error.to_string())?;
    fs::write(root.join("module.wasm"), module).map_err(|error| error.to_string())?;
    let hash = format!("{:x}", Sha256::digest(module));
    let manifest = format!(
        r#"{{"manifest_version":3,"plugin_id":"org.functone.cy7c1.resonator","plugin_version":"0.2.0","abi_version":2,"module":"module.wasm","sha256":"{hash}","kind":"instrument","events":["note_on","note_off","strike","choke","reset","all_notes_off"],"audio":{{"inputs":[],"outputs":[{{"id":"audio","channel_count":1,"channel_layout":"mono","sample_format":"q4_28_planar_i32_le"}}]}},"parameters":[],"queries":[],"resources":{{"guest_memory_bytes":16777216,"max_block_frames":4096,"max_events_per_block":1024,"max_assets_bytes":0}},"data_assets":[]}}"#
    );
    fs::write(root.join("plugin.json"), manifest).map_err(|error| error.to_string())?;
    Ok(TemporaryBundle(root))
}

fn create_config(seed: u64) -> InstrumentCreateConfigV2 {
    InstrumentCreateConfigV2 {
        sample_rate_hz: 48_000,
        maximum_block_frames: 4096,
        instance_seed: seed,
        parameters: PluginParameterSet::new(),
        assets: Vec::new(),
    }
}

fn strike(offset: u32, sequence: u32, id: u64, intensity: f64) -> Event {
    Event {
        sample_offset: offset,
        event_type: EventType::Strike,
        sequence,
        note_id: id,
        payload0: intensity.to_bits(),
        payload1: 0,
        payload2: 0,
    }
}

fn note_on(offset: u32, id: u64) -> Event {
    Event {
        sample_offset: offset,
        event_type: EventType::NoteOn,
        sequence: 0,
        note_id: id,
        payload0: 440_f64.to_bits(),
        payload1: 0.8_f64.to_bits(),
        payload2: 0,
    }
}

fn process_sequence(
    runtime: &PluginRuntime,
    bundle: &functone_plugin_host::ValidatedBundleV3,
    block_size: u32,
) -> Result<Vec<i32>, String> {
    let mut instance = runtime
        .instantiate_instrument_v2(bundle, create_config(77), InstrumentFuelPolicyV2::default())
        .map_err(|error| error.to_string())?;
    let mut output = Vec::with_capacity(4096);
    let mut clock = 0_u32;
    while clock < 4096 {
        let frames = block_size.min(4096 - clock);
        let mut events = Vec::new();
        if clock == 0 {
            events.push(note_on(0, 1));
            events.push(strike(0, 1, 1, 0.9));
        }
        if clock <= 1024 && clock + frames > 1024 {
            events.push(strike(1024 - clock, 0, 2, 0.6));
        }
        output.extend(
            instance
                .process(&events, frames)
                .map_err(|e| e.to_string())?,
        );
        clock += frames;
    }
    instance.destroy().map_err(|error| error.to_string())?;
    Ok(output)
}

pub(super) fn verify(module_bytes: &[u8]) -> Result<String, String> {
    let bundle_root = bundle(module_bytes)?;
    let validated = validate_bundle_v3(&bundle_root.0).map_err(|error| error.to_string())?;
    let ledger = PluginFuelLedger::default();
    let runtime = PluginRuntime::new(ledger.clone()).map_err(|error| error.to_string())?;
    runtime
        .validate_module_structure_v2(&validated)
        .map_err(|error| error.to_string())?;

    let reference = process_sequence(&runtime, &validated, 64)?;
    for size in [1, 512, 2048, 4096] {
        assert_eq!(
            reference,
            process_sequence(&runtime, &validated, size)?,
            "Host block partition {size}"
        );
    }
    let stats = ledger.snapshot();
    assert_eq!(stats.module_compile_count, 1, "same Module was recompiled");
    assert!(
        stats.module_cache_hits >= 1,
        "compiled Module was not reused"
    );

    let mut left = runtime
        .instantiate_instrument_v2(
            &validated,
            create_config(42),
            InstrumentFuelPolicyV2::default(),
        )
        .map_err(|e| e.to_string())?;
    let mut right = runtime
        .instantiate_instrument_v2(
            &validated,
            create_config(42),
            InstrumentFuelPolicyV2::default(),
        )
        .map_err(|e| e.to_string())?;
    let first = left
        .process(&[note_on(0, 11), strike(0, 1, 11, 0.8)], 512)
        .map_err(|e| e.to_string())?;
    let untouched = right.process(&[], 512).map_err(|e| e.to_string())?;
    assert!(first.iter().any(|sample| *sample != 0));
    assert!(
        untouched.iter().all(|sample| *sample == 0),
        "Instrument state leaked between Stores"
    );
    let note_off = Event {
        sample_offset: 0,
        event_type: EventType::NoteOff,
        sequence: 0,
        note_id: 11,
        payload0: 0,
        payload1: 0,
        payload2: 0,
    };
    let tail = left.process(&[note_off], 512).map_err(|e| e.to_string())?;
    assert!(
        tail.iter().any(|sample| *sample != 0),
        "Note Off discarded the resonator tail"
    );
    right.destroy().map_err(|e| e.to_string())?;

    let mut quiet = runtime
        .instantiate_instrument_v2(
            &validated,
            create_config(77),
            InstrumentFuelPolicyV2::default(),
        )
        .map_err(|e| e.to_string())?;
    let mut choked = runtime
        .instantiate_instrument_v2(
            &validated,
            create_config(77),
            InstrumentFuelPolicyV2::default(),
        )
        .map_err(|e| e.to_string())?;
    for instance in [&mut quiet, &mut choked] {
        instance
            .process(&[strike(0, 0, 3, 0.8)], 512)
            .map_err(|e| e.to_string())?;
    }
    let unchoked = quiet.process(&[], 512).map_err(|e| e.to_string())?;
    let choke = Event {
        sample_offset: 0,
        event_type: EventType::Choke,
        sequence: 0,
        note_id: 0,
        payload0: 0,
        payload1: 0,
        payload2: 0,
    };
    let choked_pcm = choked.process(&[choke], 512).map_err(|e| e.to_string())?;
    let energy = |samples: &[i32]| {
        samples
            .iter()
            .map(|sample| (*sample as i64).abs())
            .sum::<i64>()
    };
    assert!(
        energy(&choked_pcm) < energy(&unchoked),
        "Choke did not reduce ringing state"
    );
    quiet.destroy().map_err(|e| e.to_string())?;
    choked.destroy().map_err(|e| e.to_string())?;

    let mut reset = runtime
        .instantiate_instrument_v2(
            &validated,
            create_config(77),
            InstrumentFuelPolicyV2::default(),
        )
        .map_err(|e| e.to_string())?;
    let _ = reset
        .process(&[strike(0, 0, 1, 0.7)], 256)
        .map_err(|e| e.to_string())?;
    reset.reset().map_err(|e| e.to_string())?;
    assert_eq!(
        reset.frame_clock(),
        0,
        "Reset Export did not reset the frame clock"
    );
    let mut fresh = runtime
        .instantiate_instrument_v2(
            &validated,
            create_config(77),
            InstrumentFuelPolicyV2::default(),
        )
        .map_err(|e| e.to_string())?;
    let reset_pcm = reset
        .process(&[strike(0, 0, 2, 0.7)], 256)
        .map_err(|e| e.to_string())?;
    let fresh_pcm = fresh
        .process(&[strike(0, 0, 2, 0.7)], 256)
        .map_err(|e| e.to_string())?;
    assert_eq!(
        reset_pcm, fresh_pcm,
        "Reset Export differs from a fresh Instrument"
    );
    let mut reset_event = runtime
        .instantiate_instrument_v2(
            &validated,
            create_config(77),
            InstrumentFuelPolicyV2::default(),
        )
        .map_err(|e| e.to_string())?;
    let _ = reset_event
        .process(&[strike(0, 0, 4, 0.7)], 256)
        .map_err(|e| e.to_string())?;
    let reset_at = Event {
        sample_offset: 0,
        event_type: EventType::Reset,
        sequence: 0,
        note_id: 0,
        payload0: 0,
        payload1: 0,
        payload2: 0,
    };
    let _ = reset_event
        .process(&[reset_at], 128)
        .map_err(|e| e.to_string())?;
    assert_eq!(
        reset_event.frame_clock(),
        384,
        "Reset Event changed the Host clock"
    );
    reset_event.destroy().map_err(|e| e.to_string())?;
    reset.destroy().map_err(|e| e.to_string())?;
    fresh.destroy().map_err(|e| e.to_string())?;
    left.destroy().map_err(|e| e.to_string())?;
    let mut pcm_bytes = Vec::with_capacity(reference.len() * 4);
    for sample in reference {
        pcm_bytes.extend_from_slice(&sample.to_le_bytes());
    }
    let pcm_sha256 = format!("{:x}", Sha256::digest(&pcm_bytes));
    let final_stats = ledger.snapshot();
    Ok(format!(
        "verified;pcm_sha256={pcm_sha256};module_compiles={};cache_hits={};guest_calls={};fuel={}",
        final_stats.module_compile_count,
        final_stats.module_cache_hits,
        final_stats.guest_call_count,
        final_stats.total_consumed
    ))
}
