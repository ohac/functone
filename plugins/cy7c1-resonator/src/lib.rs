#![no_std]
#![deny(unsafe_code)]
//! Synthetic ABI v2 Guest. Unsafe is confined to this export/linear-memory
//! adapter; the portable API and SDK remain `forbid(unsafe_code)`.
use core::mem::MaybeUninit;
use functone_plugin_api::v2 as api;

#[cfg(feature = "pedal-probe")]
mod pedal;

const ARENA_BYTES: usize = 1 << 20;
const MAX_ALLOCS: usize = 256;
#[repr(align(16))]
struct Arena([u8; ARENA_BYTES]);
static mut ARENA: Arena = Arena([0; ARENA_BYTES]);
static mut ALLOCS: [(u32, u32, u32, bool); MAX_ALLOCS] = [(0, 0, 0, false); MAX_ALLOCS];
static mut STATE: MaybeUninit<Instrument> = MaybeUninit::uninit();
static mut ACTIVE: bool = false;

#[derive(Clone, Copy)]
struct Mode {
    phase: f64,
    step: f64,
    amplitude: f64,
    decay: f64,
}
#[derive(Clone, Copy)]
struct Instrument {
    handle: u32,
    max_frames: u32,
    clock: u64,
    seed: u64,
    initial_seed: u64,
    modes: [Mode; 4],
    notes: [u64; 16],
    #[cfg(feature = "pedal-probe")]
    pedal: pedal::Pedal,
}

#[no_mangle]
#[allow(unsafe_code)]
pub extern "C" fn functone_abi_version() -> u32 {
    2
}

/// The bounded PoC allocator uses a 1 MiB arena and a 256-entry allocation
/// table. First-fit reuse is sufficient for the harness's short-lived spans.
#[no_mangle]
#[allow(unsafe_code)]
pub extern "C" fn functone_alloc(size: u32, align: u32) -> u32 {
    unsafe {
        if size == 0 || !align.is_power_of_two() || align > 64 {
            return 0;
        }
        let table = core::ptr::addr_of_mut!(ALLOCS).cast::<(u32, u32, u32, bool)>();
        let mut slot = None;
        for i in 0..MAX_ALLOCS {
            if !(*table.add(i)).3 {
                slot = Some(i);
                break;
            }
        }
        let Some(slot) = slot else { return 0 };
        let base = core::ptr::addr_of_mut!(ARENA.0) as *mut u8 as usize;
        let mut start = 8usize;
        loop {
            let aligned = (start + align as usize - 1) & !(align as usize - 1);
            let end = match aligned.checked_add(size as usize) {
                Some(v) => v,
                None => return 0,
            };
            if end > ARENA_BYTES {
                return 0;
            }
            let mut collision = None;
            for i in 0..MAX_ALLOCS {
                let a = *table.add(i);
                if !a.3 {
                    continue;
                }
                let a0 = (a.0 as usize).saturating_sub(base);
                let a1 = a0 + a.1 as usize;
                if aligned < a1 && end > a0 {
                    collision = Some(a1);
                    break;
                }
            }
            if let Some(next) = collision {
                start = next;
                continue;
            }
            let Some(address) = base
                .checked_add(aligned)
                .and_then(|v| u32::try_from(v).ok())
            else {
                return 0;
            };
            table.add(slot).write((address, size, align, true));
            return address;
        }
    }
}
#[no_mangle]
#[allow(unsafe_code)]
pub extern "C" fn functone_dealloc(ptr: u32, size: u32, align: u32) -> u32 {
    unsafe {
        if align == 0 || !align.is_power_of_two() {
            return api::Status::InvalidRequest as u32;
        }
        let table = core::ptr::addr_of_mut!(ALLOCS).cast::<(u32, u32, u32, bool)>();
        for i in 0..MAX_ALLOCS {
            let a = *table.add(i);
            if a.3 && a.0 == ptr && a.1 == size && a.2 == align {
                table.add(i).write((a.0, a.1, a.2, false));
                return api::Status::Ok as u32;
            }
        }
        api::Status::InvalidBuffer as u32
    }
}

#[no_mangle]
#[allow(unsafe_code)]
pub extern "C" fn functone_v2_instrument_create(ptr: u32, len: u32) -> u32 {
    unsafe {
        if ACTIVE || ptr % 8 != 0 {
            return 0;
        }
        let Some(bytes) = span(ptr, len) else {
            return 0;
        };
        let Ok(req) = api::CreateRequest::decode(bytes) else {
            return 0;
        };
        if req.parameter_count != 0 || req.asset_count != 0 {
            return 0;
        }
        let mode_freq = [173.0, 271.0, 389.0, 523.0];
        let mut modes = [Mode {
            phase: 0.0,
            step: 0.0,
            amplitude: 0.0,
            decay: 0.0,
        }; 4];
        for (m, f) in modes.iter_mut().zip(mode_freq) {
            m.step = f * core::f64::consts::TAU / req.sample_rate_hz as f64;
            m.decay = 1.0 - 1.0 / (req.sample_rate_hz as f64 * 1.8);
        }
        core::ptr::addr_of_mut!(STATE)
            .cast::<Instrument>()
            .write(Instrument {
                handle: 0x43593731,
                max_frames: req.maximum_block_frames,
                clock: 0,
                seed: req.instance_seed,
                initial_seed: req.instance_seed,
                modes,
                notes: [0; 16],
                #[cfg(feature = "pedal-probe")]
                pedal: pedal::Pedal::default(),
            });
        ACTIVE = true;
        0x43593731
    }
}

#[no_mangle]
#[allow(unsafe_code)]
pub extern "C" fn functone_v2_process(ptr: u32, len: u32) -> u32 {
    unsafe {
        if ptr % 8 != 0 {
            return api::Status::InvalidRequest as u32;
        }
        let Some(bytes) = span(ptr, len) else {
            return api::Status::InvalidRequest as u32;
        };
        let Ok(req) = api::ProcessRequest::decode(bytes) else {
            return api::Status::InvalidRequest as u32;
        };
        if !ACTIVE {
            return api::Status::InvalidHandle as u32;
        }
        let s = &mut *core::ptr::addr_of_mut!(STATE).cast::<Instrument>();
        if req.instrument_handle != s.handle || req.block_start_frame != s.clock {
            return api::Status::InvalidHandle as u32;
        }
        if req.frame_count > s.max_frames {
            return api::Status::ResourceLimit as u32;
        }
        if req
            .block_start_frame
            .checked_add(req.frame_count as u64)
            .is_none()
        {
            return api::Status::InvalidRequest as u32;
        }
        let event_len = match req.event_count.checked_mul(api::EVENT_BYTES as u32) {
            Some(n) => n,
            None => return api::Status::ResourceLimit as u32,
        };
        let empty_events = [];
        let event_bytes = if req.event_count == 0 {
            &empty_events[..]
        } else {
            if req.event_table_ptr % 8 != 0 || overlap(ptr, len, req.event_table_ptr, event_len) {
                return api::Status::InvalidBuffer as u32;
            }
            let Some(b) = span(req.event_table_ptr, event_len) else {
                return api::Status::InvalidBuffer as u32;
            };
            b
        };
        let mut previous = None;
        for record in event_bytes.chunks_exact(api::EVENT_BYTES) {
            let Ok(event) = api::Event::decode(record) else {
                return api::Status::InvalidBuffer as u32;
            };
            let key = (event.sample_offset, event.sequence);
            if event.sample_offset >= req.frame_count || previous.is_some_and(|p| p >= key) {
                return api::Status::InvalidBuffer as u32;
            }
            previous = Some(key)
        }
        if req.output_port_count != 1 {
            return api::Status::InvalidBuffer as u32;
        }
        if req.output_buffer_table_ptr % 8 != 0
            || overlap(
                ptr,
                len,
                req.output_buffer_table_ptr,
                api::BUFFER_BYTES as u32,
            )
            || (req.event_count > 0
                && overlap(
                    req.event_table_ptr,
                    event_len,
                    req.output_buffer_table_ptr,
                    api::BUFFER_BYTES as u32,
                ))
        {
            return api::Status::InvalidBuffer as u32;
        }
        let Some(desc_bytes) = span(req.output_buffer_table_ptr, api::BUFFER_BYTES as u32) else {
            return api::Status::InvalidBuffer as u32;
        };
        let Ok(desc) = api::BufferDescriptor::decode(desc_bytes) else {
            return api::Status::InvalidBuffer as u32;
        };
        if desc
            .validate_frames(req.frame_count, u32::MAX as u64)
            .is_err()
            || desc.port_ordinal != 0
            || overlap(ptr, len, desc.data_ptr, desc.data_len_bytes)
            || overlap(
                req.output_buffer_table_ptr,
                api::BUFFER_BYTES as u32,
                desc.data_ptr,
                desc.data_len_bytes,
            )
            || (req.event_count > 0
                && overlap(
                    req.event_table_ptr,
                    event_len,
                    desc.data_ptr,
                    desc.data_len_bytes,
                ))
        {
            return api::Status::InvalidBuffer as u32;
        }
        let Some(output) = span(desc.data_ptr, desc.data_len_bytes) else {
            return api::Status::InvalidBuffer as u32;
        };
        let mut event_index = 0usize;
        for frame in 0..req.frame_count {
            while event_index < req.event_count as usize {
                let start = event_index * api::EVENT_BYTES;
                let Ok(event) = api::Event::decode(&event_bytes[start..start + api::EVENT_BYTES])
                else {
                    return api::Status::InvalidBuffer as u32;
                };
                if event.sample_offset != frame {
                    break;
                }
                if let Err(status) = apply_event(s, event) {
                    return status as u32;
                }
                event_index += 1
            }
            #[cfg(feature = "pedal-probe")]
            let value = s.pedal.sample();
            #[cfg(not(feature = "pedal-probe"))]
            let value = {
                let mut value = 0.0;
                let modal_energy = s.modes.iter().map(|m| m.amplitude).sum::<f64>();
                for m in &mut s.modes {
                    value += m.amplitude * fast_sin(m.phase);
                    m.phase =
                        (m.phase + m.step + 0.20 * m.amplitude * (modal_energy - m.amplitude))
                            % core::f64::consts::TAU;
                    m.amplitude *= m.decay;
                }
                value
            };
            let q = api::quantize_q4_28(value).unwrap_or(0);
            let i = frame as usize * 4;
            output[i..i + 4].copy_from_slice(&q.to_le_bytes());
        }
        s.clock = s.clock.saturating_add(req.frame_count as u64);
        api::Status::Ok as u32
    }
}

#[no_mangle]
#[allow(unsafe_code)]
pub extern "C" fn functone_v2_reset(ptr: u32, len: u32) -> u32 {
    unsafe {
        if ptr % 8 != 0 {
            return 1;
        }
        let Some(b) = span(ptr, len) else { return 1 };
        let Ok(r) = api::HandleRequest::decode(b, false) else {
            return 1;
        };
        if !ACTIVE {
            return 3;
        }
        let s = &mut *core::ptr::addr_of_mut!(STATE).cast::<Instrument>();
        if r.instrument_handle != s.handle {
            return 3;
        }
        reset_state(s, true);
        0
    }
}
#[no_mangle]
#[allow(unsafe_code)]
pub extern "C" fn functone_v2_instrument_destroy(ptr: u32, len: u32) -> u32 {
    unsafe {
        if ptr % 8 != 0 {
            return 1;
        }
        let Some(b) = span(ptr, len) else { return 1 };
        let Ok(r) = api::HandleRequest::decode(b, true) else {
            return 1;
        };
        if !ACTIVE {
            return 3;
        }
        if core::ptr::addr_of!(STATE)
            .cast::<Instrument>()
            .read()
            .handle
            != r.instrument_handle
        {
            return 3;
        }
        ACTIVE = false;
        0
    }
}

fn apply_event(s: &mut Instrument, e: api::Event) -> Result<(), api::Status> {
    match e.event_type {
        api::EventType::NoteOn => {
            if s.notes.contains(&e.note_id) {
                return Err(api::Status::InvalidRequest);
            }
            if let Some(n) = s.notes.iter_mut().find(|n| **n == 0) {
                *n = e.note_id;
            } else {
                return Err(api::Status::ResourceLimit);
            }
        }
        api::EventType::NoteOff => {
            if let Some(n) = s.notes.iter_mut().find(|n| **n == e.note_id) {
                *n = 0;
            } else {
                return Err(api::Status::InvalidRequest);
            }
        }
        #[cfg(feature = "pedal-probe")]
        api::EventType::Pedal => s.pedal.set(f64::from_bits(e.payload0), e.payload1),
        #[cfg(feature = "pedal-probe")]
        api::EventType::Strike => s.pedal.strike(f64::from_bits(e.payload0)),
        #[cfg(not(feature = "pedal-probe"))]
        api::EventType::Strike => {
            let intensity = f64::from_bits(e.payload0);
            for (i, m) in s.modes.iter_mut().enumerate() {
                let seeded = ((s.seed.rotate_left((i * 11) as u32)
                    ^ e.note_id.wrapping_add(e.sequence as u64))
                    & 255) as f64
                    / 255.0;
                m.amplitude += intensity * (0.10 + seeded * 0.025) / (i as f64 + 1.0)
            }
        }
        api::EventType::Choke => {
            for m in &mut s.modes {
                m.amplitude *= 0.08
            }
        }
        api::EventType::Reset => reset_state(s, false),
        api::EventType::AllNotesOff => s.notes = [0; 16],
        _ => {}
    }
    Ok(())
}
fn reset_state(s: &mut Instrument, reset_clock: bool) {
    for m in &mut s.modes {
        m.phase = 0.0;
        m.amplitude = 0.0
    }
    #[cfg(feature = "pedal-probe")]
    {
        s.pedal = pedal::Pedal::default();
    }
    s.notes = [0; 16];
    s.seed = s.initial_seed;
    if reset_clock {
        s.clock = 0
    }
}
#[cfg(not(feature = "pedal-probe"))]
fn fast_sin(mut x: f64) -> f64 {
    if x > core::f64::consts::PI {
        x -= core::f64::consts::TAU
    }
    let x2 = x * x;
    x * (1.0 - x2 / 6.0 + x2 * x2 / 120.0 - x2 * x2 * x2 / 5040.0)
}
fn overlap(a: u32, alen: u32, b: u32, blen: u32) -> bool {
    let Some(aend) = a.checked_add(alen) else {
        return true;
    };
    let Some(bend) = b.checked_add(blen) else {
        return true;
    };
    alen != 0 && blen != 0 && a < bend && b < aend
}
#[allow(unsafe_code)]
unsafe fn span(ptr: u32, len: u32) -> Option<&'static mut [u8]> {
    if ptr == 0 || len == 0 {
        return None;
    }
    let base = core::ptr::addr_of_mut!(ARENA.0) as *mut u8 as usize;
    let offset = (ptr as usize).checked_sub(base)?;
    let end = offset.checked_add(len as usize)?;
    if end > ARENA_BYTES {
        return None;
    }
    let base = core::ptr::addr_of_mut!(ARENA.0).cast::<u8>();
    Some(core::slice::from_raw_parts_mut(
        base.add(offset),
        len as usize,
    ))
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    loop {}
}
