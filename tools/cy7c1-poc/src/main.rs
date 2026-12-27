use functone_plugin_api::v2 as abi;
use std::{
    env, fs,
    sync::atomic::{AtomicU64, Ordering},
    time::Instant,
};
mod production_host;
use wasmtime::{Config, Engine, Instance, Module, Store, StoreLimits, StoreLimitsBuilder};

const CALL_FUEL: u64 = 10_000_000;
const INSTRUMENT_FUEL: u64 = 1_000_000_000;
const PROJECT_FUEL: u64 = 10_000_000_000;
static TOTAL_FUEL: AtomicU64 = AtomicU64::new(0);
static MAX_CALL: AtomicU64 = AtomicU64::new(0);
struct StoreData {
    limits: StoreLimits,
}
struct Guest {
    store: Store<StoreData>,
    instance: Instance,
    next: u64,
    next_clock: u64,
    fuel_used: u64,
    process_calls: u64,
    event_count: u64,
}
impl Guest {
    fn new(engine: &Engine, module: &Module, seed: u64) -> Result<Self, String> {
        let limits = StoreLimitsBuilder::new()
            .memory_size(64 * 1024 * 1024)
            .table_elements(10_000)
            .instances(1)
            .memories(1)
            .tables(1)
            .build();
        let mut store = Store::new(engine, StoreData { limits });
        store.limiter(|s| &mut s.limits);
        store.set_fuel(CALL_FUEL).map_err(err)?;
        let instance = Instance::new(&mut store, module, &[]).map_err(err)?;
        let mut g = Self {
            store,
            instance,
            next: 1,
            next_clock: 0,
            fuel_used: 0,
            process_calls: 0,
            event_count: 0,
        };
        let abi_fn = g
            .instance
            .get_typed_func::<(), u32>(&mut g.store, "functone_abi_version")
            .map_err(err)?;
        if abi_fn.call(&mut g.store, ()).map_err(err)? != 2 {
            return Err("guest ABI version mismatch".into());
        }
        let request = abi::CreateRequest {
            sample_rate_hz: 48_000,
            maximum_block_frames: 4096,
            channel_count: 1,
            channel_layout: 1,
            instance_seed: seed,
            parameter_table_ptr: 0,
            parameter_count: 0,
            asset_table_ptr: 0,
            asset_count: 0,
        }
        .encode();
        let p = g.alloc(request.len() as u32, 8)?;
        g.write(p, &request)?;
        g.store.set_fuel(CALL_FUEL).map_err(err)?;
        let create = g
            .instance
            .get_typed_func::<(u32, u32), u32>(&mut g.store, "functone_v2_instrument_create")
            .map_err(err)?;
        let h = create
            .call(&mut g.store, (p, request.len() as u32))
            .map_err(err)?;
        g.charge()?;
        if h == 0 {
            return Err("create failed".into());
        }
        g.next = h as u64;
        g.free(p, request.len() as u32, 8)?;
        Ok(g)
    }
    fn alloc(&mut self, size: u32, align: u32) -> Result<u32, String> {
        self.store.set_fuel(CALL_FUEL).map_err(err)?;
        let f = self
            .instance
            .get_typed_func::<(u32, u32), u32>(&mut self.store, "functone_alloc")
            .map_err(err)?;
        let p = f.call(&mut self.store, (size, align)).map_err(err)?;
        self.charge()?;
        if p == 0 {
            return Err("guest allocator rejected bounded allocation".into());
        }
        Ok(p)
    }
    fn free(&mut self, p: u32, size: u32, align: u32) -> Result<(), String> {
        self.store.set_fuel(CALL_FUEL).map_err(err)?;
        let f = self
            .instance
            .get_typed_func::<(u32, u32, u32), u32>(&mut self.store, "functone_dealloc")
            .map_err(err)?;
        let status = f.call(&mut self.store, (p, size, align)).map_err(err)?;
        self.charge()?;
        if status != 0 {
            return Err("guest dealloc rejected matching allocation".into());
        }
        Ok(())
    }
    fn write(&mut self, p: u32, b: &[u8]) -> Result<(), String> {
        self.instance
            .get_memory(&mut self.store, "memory")
            .ok_or("memory export missing")?
            .write(&mut self.store, p as usize, b)
            .map_err(err)
    }
    fn read(&mut self, p: u32, b: &mut [u8]) -> Result<(), String> {
        self.instance
            .get_memory(&mut self.store, "memory")
            .ok_or("memory export missing")?
            .read(&self.store, p as usize, b)
            .map_err(err)
    }
    fn alloc_and_write(&mut self, b: &[u8], align: u32) -> Result<u32, String> {
        let p = self.alloc(b.len() as u32, align)?;
        self.write(p, b)?;
        Ok(p)
    }
    fn process(&mut self, events: &[abi::Event], frames: u32) -> Result<Vec<i32>, String> {
        if frames == 0 || frames > abi::MAX_FRAMES || events.len() > abi::MAX_EVENTS as usize {
            return Err("PoC process frame/event limit exceeded".into());
        }
        self.process_calls = self
            .process_calls
            .checked_add(1)
            .ok_or("process call counter overflow")?;
        self.event_count = self
            .event_count
            .checked_add(events.len() as u64)
            .ok_or("event counter overflow")?;
        if self.process_calls > 1_000_000 || self.event_count > 1_000_000 {
            return Err("PoC call/event budget exhausted".into());
        }
        let ev: Vec<u8> = events.iter().flat_map(|e| e.encode()).collect();
        let ep = if ev.is_empty() {
            0
        } else {
            self.alloc_and_write(&ev, 8)?
        };
        let dp = self.alloc(abi::BUFFER_BYTES as u32, 8)?;
        let out_bytes = frames.checked_mul(4).ok_or("frames overflow")?;
        let outp = self.alloc(out_bytes, 4)?;
        let desc = abi::BufferDescriptor {
            port_ordinal: 0,
            channel_count: 1,
            channel_layout: 1,
            sample_format: 1,
            data_ptr: outp,
            data_len_bytes: out_bytes,
        }
        .encode();
        self.write(dp, &desc)?;
        let req = abi::ProcessRequest {
            instrument_handle: self.next as u32,
            block_start_frame: self.clock(),
            frame_count: frames,
            event_table_ptr: ep,
            event_count: events.len() as u32,
            input_buffer_table_ptr: 0,
            input_port_count: 0,
            output_buffer_table_ptr: dp,
            output_port_count: 1,
        }
        .encode();
        let rp = self.alloc_and_write(&req, 8)?;
        self.store.set_fuel(CALL_FUEL).map_err(err)?;
        let f = self
            .instance
            .get_typed_func::<(u32, u32), u32>(&mut self.store, "functone_v2_process")
            .map_err(err)?;
        let status = f
            .call(&mut self.store, (rp, req.len() as u32))
            .map_err(err)?;
        self.charge()?;
        if status != 0 {
            return Err(format!("process status {status}"));
        }
        let mut raw = vec![0; out_bytes as usize];
        self.read(outp, &mut raw)?;
        let samples = raw
            .chunks_exact(4)
            .map(|b| i32::from_le_bytes(b.try_into().unwrap()))
            .collect();
        self.free(rp, req.len() as u32, 8)?;
        self.free(dp, abi::BUFFER_BYTES as u32, 8)?;
        self.free(outp, out_bytes, 4)?;
        if ep != 0 {
            self.free(ep, ev.len() as u32, 8)?
        }
        self.next_clock = self
            .next_clock
            .checked_add(frames as u64)
            .ok_or("frame clock overflow")?;
        if self.fuel_used > INSTRUMENT_FUEL {
            return Err("instrument cumulative fuel budget exhausted".into());
        }
        Ok(samples)
    }
    fn clock(&mut self) -> u64 {
        self.next_clock
    }
    fn charge(&mut self) -> Result<(), String> {
        let remaining = self.store.get_fuel().map_err(err)?;
        let consumed = CALL_FUEL.saturating_sub(remaining);
        MAX_CALL.fetch_max(consumed, Ordering::Relaxed);
        self.fuel_used = self
            .fuel_used
            .checked_add(consumed)
            .ok_or("fuel accounting overflow")?;
        if self.fuel_used > INSTRUMENT_FUEL {
            return Err("instrument cumulative fuel budget exhausted".into());
        }
        let total = TOTAL_FUEL
            .fetch_add(consumed, Ordering::Relaxed)
            .checked_add(consumed)
            .ok_or("project fuel accounting overflow")?;
        if total > PROJECT_FUEL {
            return Err("PoC cumulative project Fuel budget exhausted".into());
        }
        Ok(())
    }
    fn reset(&mut self) -> Result<(), String> {
        let req = abi::HandleRequest {
            instrument_handle: self.next as u32,
            flags: 0,
        }
        .encode(false);
        let p = self.alloc_and_write(&req, 8)?;
        self.store.set_fuel(CALL_FUEL).map_err(err)?;
        let f = self
            .instance
            .get_typed_func::<(u32, u32), u32>(&mut self.store, "functone_v2_reset")
            .map_err(err)?;
        let r = f
            .call(&mut self.store, (p, req.len() as u32))
            .map_err(err)?;
        self.charge()?;
        self.free(p, req.len() as u32, 8)?;
        if r != 0 {
            return Err(format!("reset status {r}"));
        }
        self.next_clock = 0;
        Ok(())
    }
    fn destroy(&mut self) -> Result<(), String> {
        let req = abi::HandleRequest {
            instrument_handle: self.next as u32,
            flags: 0,
        }
        .encode(true);
        let p = self.alloc_and_write(&req, 8)?;
        self.store.set_fuel(CALL_FUEL).map_err(err)?;
        let f = self
            .instance
            .get_typed_func::<(u32, u32), u32>(&mut self.store, "functone_v2_instrument_destroy")
            .map_err(err)?;
        let r = f
            .call(&mut self.store, (p, req.len() as u32))
            .map_err(err)?;
        self.charge()?;
        self.free(p, req.len() as u32, 8)?;
        if r != 0 {
            return Err(format!("destroy status {r}"));
        }
        Ok(())
    }
}
fn err(e: impl core::fmt::Display) -> String {
    e.to_string()
}
fn check_module(module: &Module) -> Result<(), String> {
    if module.imports().next().is_some() {
        return Err("imports are forbidden".into());
    }
    for e in module.exports() {
        if let wasmtime::ExternType::Memory(t) = e.ty() {
            if t.minimum() > 1024 || t.maximum().is_some_and(|m| m > 1024) {
                return Err("memory exceeds 64 MiB".into());
            }
        }
        if let wasmtime::ExternType::Table(t) = e.ty() {
            if t.minimum() > 10_000 || t.maximum().is_some_and(|m| m > 10_000) {
                return Err("table exceeds 10k".into());
            }
        }
    }
    Ok(())
}
fn render_partitioned(
    engine: &Engine,
    module: &Module,
    seed: u64,
    partition: u32,
    second_strike: bool,
) -> Result<Vec<i32>, String> {
    let mut g = Guest::new(engine, module, seed)?;
    let total = 4096;
    let mut result = Vec::new();
    let mut clock = 0;
    while clock < total {
        let n = partition.min(total - clock);
        let mut events = Vec::new();
        if clock == 0 {
            events.push(strike(0, 0, 1, 0.9));
        }
        if second_strike && clock <= 1024 && clock + n > 1024 {
            events.push(strike(1024 - clock, 0, 2, 0.6));
        }
        if !second_strike && clock <= 512 && clock + n > 512 {
            events.push(api_reset(512 - clock, 1));
        }
        let block = g.process(&events, n)?;
        result.extend(block);
        clock += n;
    }
    g.destroy()?;
    Ok(result)
}
fn strike(offset: u32, sequence: u32, note: u64, intensity: f64) -> abi::Event {
    abi::Event {
        sample_offset: offset,
        event_type: abi::EventType::Strike,
        sequence,
        note_id: note,
        payload0: intensity.to_bits(),
        payload1: 0,
        payload2: 0,
    }
}
fn api_reset(offset: u32, sequence: u32) -> abi::Event {
    abi::Event {
        sample_offset: offset,
        event_type: abi::EventType::Reset,
        sequence,
        note_id: 0,
        payload0: 0,
        payload1: 0,
        payload2: 0,
    }
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    TOTAL_FUEL.store(0, Ordering::Relaxed);
    MAX_CALL.store(0, Ordering::Relaxed);
    let path = env::args()
        .nth(1)
        .ok_or("usage: functone-cy7c1-poc GUEST.wasm")?;
    let bytes = fs::read(path)?;
    if bytes.len() > 32 * 1024 * 1024 {
        return Err("module exceeds 32 MiB".into());
    }
    let mut c = Config::new();
    c.consume_fuel(true);
    let engine = Engine::new(&c)?;
    let start = Instant::now();
    let module = Module::new(&engine, &bytes)?;
    check_module(&module)?;
    let compile = start.elapsed();
    let a = render_partitioned(&engine, &module, 77, 1, true)?;
    for size in [64, 512, 2048, 4096] {
        let b = render_partitioned(&engine, &module, 77, size, true)?;
        assert_eq!(a, b, "partition {size} differs");
    }
    for size in [1, 64, 2048, 4096] {
        let b = render_partitioned(&engine, &module, 77, size, false)?;
        assert_eq!(
            b,
            render_partitioned(&engine, &module, 77, 512, false)?,
            "Reset event partition {size} differs"
        );
    }
    let same_frame = render_same_frame(&engine, &module)?;
    assert!(
        same_frame.iter().any(|x| *x != 0),
        "same-frame ordered events did not process"
    );
    let different = render_partitioned(&engine, &module, 78, 512, true)?;
    assert_ne!(a, different, "different seed did not affect excitation");
    let one = render_partitioned(&engine, &module, 77, 512, false)?;
    assert_ne!(a, one, "second strike did not affect ringing state");
    let independent_a = render_strike_at(&engine, &module, 77, 0, 0.9)?;
    let independent_b = render_strike_at(&engine, &module, 77, 1024, 0.6)?;
    let independently_summed: Vec<i32> = independent_a
        .iter()
        .zip(independent_b)
        .map(|(x, y)| (*x as i64 + y as i64).clamp(i32::MIN as i64, i32::MAX as i64) as i32)
        .collect();
    assert_ne!(
        a, independently_summed,
        "persistent instance must couple strikes through its existing modal state"
    );
    let checksum = sha256(&a);
    let mut g1 = Guest::new(&engine, &module, 77)?;
    let mut g2 = Guest::new(&engine, &module, 77)?;
    let ev = [strike(0, 0, 1, 0.8)];
    let x = g1.process(&ev, 512)?;
    let y = g2.process(&ev, 512)?;
    assert_eq!(x, y, "fresh instances differ");
    g1.reset()?;
    let reset = g1.process(&ev, 512)?;
    assert_eq!(
        reset, x,
        "reset export did not restore post-create output and frame clock"
    );
    let mut tail = Guest::new(&engine, &module, 77)?;
    let on = [
        abi::Event {
            sample_offset: 0,
            event_type: abi::EventType::NoteOn,
            sequence: 0,
            note_id: 9,
            payload0: 440_f64.to_bits(),
            payload1: 0.8_f64.to_bits(),
            payload2: 0,
        },
        strike(0, 1, 9, 0.8),
    ];
    tail.process(&on, 512)?;
    let off = [abi::Event {
        sample_offset: 0,
        event_type: abi::EventType::NoteOff,
        sequence: 0,
        note_id: 9,
        payload0: 0,
        payload1: 0,
        payload2: 0,
    }];
    let after_off = tail.process(&off, 512)?;
    assert!(
        after_off.iter().any(|v| *v != 0),
        "Note Off cleared resonator tail"
    );
    tail.destroy()?;
    assert!(
        choke_reduces_tail(&engine, &module)?,
        "Choke did not reduce ringing state"
    );
    assert!(
        invalid_guest_pointer(&engine, &module)?,
        "Guest accepted an out-of-bounds Event pointer"
    );
    g1.destroy()?;
    g2.destroy()?;
    resource_probe(&engine)?;
    let after_trap = render_partitioned(&engine, &module, 77, 512, true)?;
    assert_eq!(
        a, after_trap,
        "trap probe affected a later independent Instrument"
    );
    let host_result = production_host::verify(&bytes)?;
    println!(
        "CY7c.1 PoC OK: module={} bytes compile={:?} frames={} sha256={} partitions=1,64,512,2048,4096 independent_stores=2 persistent_strikes=verified max_call_fuel={} project_fuel={} production_host={}",
        bytes.len(),
        compile,
        a.len(),
        checksum,
        MAX_CALL.load(Ordering::Relaxed),
        TOTAL_FUEL.load(Ordering::Relaxed),
        host_result
    );
    Ok(())
}
fn render_strike_at(
    engine: &Engine,
    module: &Module,
    seed: u64,
    at: u32,
    intensity: f64,
) -> Result<Vec<i32>, String> {
    let mut g = Guest::new(engine, module, seed)?;
    let mut out = Vec::new();
    if at > 0 {
        out.extend(g.process(&[], at)?)
    }
    out.extend(g.process(&[strike(0, 0, 1, intensity)], 4096 - at)?);
    g.destroy()?;
    Ok(out)
}
fn render_same_frame(engine: &Engine, module: &Module) -> Result<Vec<i32>, String> {
    let mut g = Guest::new(engine, module, 77)?;
    let events = [strike(0, 0, 1, 0.4), strike(0, 1, 2, 0.6)];
    let output = g.process(&events, 128)?;
    g.destroy()?;
    Ok(output)
}
fn choke_reduces_tail(engine: &Engine, module: &Module) -> Result<bool, String> {
    let mut a = Guest::new(engine, module, 77)?;
    let mut b = Guest::new(engine, module, 77)?;
    let hit = [strike(0, 0, 1, 0.8)];
    a.process(&hit, 512)?;
    b.process(&hit, 512)?;
    let quiet = a.process(&[], 512)?;
    let choked = b.process(
        &[abi::Event {
            sample_offset: 0,
            event_type: abi::EventType::Choke,
            sequence: 0,
            note_id: 0,
            payload0: 0,
            payload1: 0,
            payload2: 0,
        }],
        512,
    )?;
    let energy = |v: &[i32]| v.iter().map(|s| (*s as i64).abs()).sum::<i64>();
    a.destroy()?;
    b.destroy()?;
    Ok(energy(&choked) < energy(&quiet))
}
fn invalid_guest_pointer(engine: &Engine, module: &Module) -> Result<bool, String> {
    let mut g = Guest::new(engine, module, 77)?;
    let desc_ptr = g.alloc(abi::BUFFER_BYTES as u32, 8)?;
    let output_ptr = g.alloc(4, 4)?;
    let desc = abi::BufferDescriptor {
        port_ordinal: 0,
        channel_count: 1,
        channel_layout: 1,
        sample_format: 1,
        data_ptr: output_ptr,
        data_len_bytes: 4,
    }
    .encode();
    g.write(desc_ptr, &desc)?;
    let request = abi::ProcessRequest {
        instrument_handle: g.next as u32,
        block_start_frame: 0,
        frame_count: 1,
        event_table_ptr: 0xffff_fff8,
        event_count: 1,
        input_buffer_table_ptr: 0,
        input_port_count: 0,
        output_buffer_table_ptr: desc_ptr,
        output_port_count: 1,
    }
    .encode();
    let rp = g.alloc_and_write(&request, 8)?;
    g.store.set_fuel(CALL_FUEL).map_err(err)?;
    let f = g
        .instance
        .get_typed_func::<(u32, u32), u32>(&mut g.store, "functone_v2_process")
        .map_err(err)?;
    let status = f
        .call(&mut g.store, (rp, request.len() as u32))
        .map_err(err)?;
    g.charge()?;
    Ok(status == abi::Status::InvalidBuffer as u32)
}
fn resource_probe(engine: &Engine) -> Result<(), String> {
    let fuel_wat = wat::parse_str("(module (func (export \"burn\") (loop br 0)))").map_err(err)?;
    let fuel_module = Module::new(engine, &fuel_wat).map_err(err)?;
    let mut s = Store::new(
        engine,
        StoreData {
            limits: StoreLimitsBuilder::new()
                .memory_size(64 * 1024 * 1024)
                .table_elements(10_000)
                .instances(1)
                .memories(1)
                .tables(1)
                .build(),
        },
    );
    s.limiter(|x| &mut x.limits);
    s.set_fuel(10_000).map_err(err)?;
    let i = Instance::new(&mut s, &fuel_module, &[]).map_err(err)?;
    let burn = i.get_typed_func::<(), ()>(&mut s, "burn").map_err(err)?;
    assert!(
        burn.call(&mut s, ()).is_err(),
        "fuel exhaustion did not trap"
    );
    let trap_wat = wat::parse_str("(module (func (export \"trap\") unreachable))").map_err(err)?;
    let trap_module = Module::new(engine, &trap_wat).map_err(err)?;
    let mut trapped = Store::new(
        engine,
        StoreData {
            limits: StoreLimitsBuilder::new()
                .memory_size(64 * 1024 * 1024)
                .table_elements(10_000)
                .instances(1)
                .memories(1)
                .tables(1)
                .build(),
        },
    );
    trapped.limiter(|x| &mut x.limits);
    trapped.set_fuel(10_000).map_err(err)?;
    let ti = Instance::new(&mut trapped, &trap_module, &[]).map_err(err)?;
    let tf = ti
        .get_typed_func::<(), ()>(&mut trapped, "trap")
        .map_err(err)?;
    assert!(
        tf.call(&mut trapped, ()).is_err(),
        "intentional trap did not fail"
    );
    Ok(())
}
fn sha256(samples: &[i32]) -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    for s in samples {
        h.update(s.to_le_bytes())
    }
    format!("{:x}", h.finalize())
}
