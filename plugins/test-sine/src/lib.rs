#![no_std]

use core::sync::atomic::{AtomicU32, AtomicU8, Ordering};
use functone_plugin_api::{ABI_VERSION_V1, CREATE_REQUEST_V1_BYTES, PROCESS_REQUEST_V1_BYTES};

const MEMORY_BYTES: usize = 256 * 1024;
const ALLOC_START: u32 = 4096;
const Q28: f64 = 268_435_456.0;
#[repr(align(16))]
struct GuestMemory([AtomicU8; MEMORY_BYTES]);
static MEMORY: GuestMemory = GuestMemory([const { AtomicU8::new(0) }; MEMORY_BYTES]);
static NEXT: AtomicU32 = AtomicU32::new(ALLOC_START);
static HANDLE: AtomicU32 = AtomicU32::new(1);

#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    loop {
        core::hint::spin_loop();
    }
}

#[no_mangle]
pub extern "C" fn functone_abi_version() -> u32 {
    ABI_VERSION_V1
}

#[no_mangle]
pub extern "C" fn functone_alloc(size: u32, align: u32) -> u32 {
    if align == 0 || !align.is_power_of_two() || align > 64 || size == 0 {
        return 0;
    }
    let base = memory_base();
    let mut old = NEXT.load(Ordering::Relaxed);
    loop {
        let aligned = match old.checked_add(align - 1) {
            Some(v) => v & !(align - 1),
            None => return 0,
        };
        let end = match aligned.checked_add(size) {
            Some(v) => v,
            None => return 0,
        };
        if end as usize > MEMORY_BYTES {
            return 0;
        }
        let absolute = match base.checked_add(aligned) {
            Some(v) => v,
            None => return 0,
        };
        match NEXT.compare_exchange_weak(old, end, Ordering::Relaxed, Ordering::Relaxed) {
            Ok(_) => return absolute,
            Err(now) => old = now,
        }
    }
}

#[no_mangle]
pub extern "C" fn functone_dealloc(ptr: u32, size: u32, align: u32) -> u32 {
    if align == 0 || !align.is_power_of_two() || ptr % align != 0 || !range_ok(ptr, size) {
        return 1;
    }
    let Some(offset) = relative(ptr).and_then(|start| start.checked_add(size as usize)) else {
        return 1;
    };
    if NEXT.load(Ordering::Relaxed) == offset as u32 {
        NEXT.store((offset - size as usize) as u32, Ordering::Relaxed);
        0
    } else {
        1
    }
}

#[no_mangle]
pub extern "C" fn functone_create(ptr: u32, len: u32) -> u32 {
    if len as usize != CREATE_REQUEST_V1_BYTES || !range_ok(ptr, len) {
        return 0;
    }
    if read_u32(ptr) != 1
        || read_u32(ptr + 4) != 1
        || read_u32(ptr + 8) != CREATE_REQUEST_V1_BYTES as u32
    {
        return 0;
    }
    HANDLE.fetch_add(1, Ordering::Relaxed).max(1)
}

#[no_mangle]
pub extern "C" fn functone_process(ptr: u32, len: u32) -> u32 {
    if len as usize != PROCESS_REQUEST_V1_BYTES || !range_ok(ptr, len) {
        return 1;
    }
    if read_u32(ptr) != 1
        || read_u32(ptr + 4) != 1
        || read_u32(ptr + 8) != PROCESS_REQUEST_V1_BYTES as u32
    {
        return 1;
    }
    let handle = read_u32(ptr + 12);
    let sample_rate = read_u32(ptr + 16);
    let channels = read_u32(ptr + 20);
    let frequency = f64::from_bits(read_u64(ptr + 40));
    let velocity = f64::from_bits(read_u64(ptr + 48));
    let start = read_u64(ptr + 64);
    let frames = read_u32(ptr + 72);
    let input_len = read_u32(ptr + 80);
    let output_ptr = read_u32(ptr + 84);
    let output_len = read_u32(ptr + 88);
    let expected = match frames.checked_mul(4) {
        Some(n) => n,
        None => return 4,
    };
    if handle == 0
        || sample_rate == 0
        || channels != 1
        || frames == 0
        || frames > 4096
        || input_len != 0
        || output_len != expected
        || !range_ok(output_ptr, output_len)
        || !frequency.is_finite()
        || frequency <= 0.0
        || frequency >= sample_rate as f64 / 2.0
        || !velocity.is_finite()
        || !(0.0..=1.0).contains(&velocity)
    {
        return 4;
    }
    let mut frame = 0_u32;
    while frame < frames {
        let absolute = match start.checked_add(frame as u64) {
            Some(v) => v,
            None => return 1,
        };
        let cycles = absolute as f64 * frequency / sample_rate as f64;
        let phase = cycles - (cycles as u64 as f64);
        let value = sine_cycles(phase) * velocity;
        let sample = round_ties_even(value * Q28).clamp(i32::MIN as i64, i32::MAX as i64) as i32;
        write_u32(output_ptr + frame * 4, sample as u32);
        frame += 1;
    }
    0
}

#[no_mangle]
pub extern "C" fn functone_destroy(ptr: u32, len: u32) -> u32 {
    if len != 16
        || !range_ok(ptr, len)
        || read_u32(ptr) != 1
        || read_u32(ptr + 4) != 1
        || read_u32(ptr + 8) != 16
    {
        return 1;
    }
    if read_u32(ptr + 12) == 0 {
        3
    } else {
        0
    }
}

fn memory_base() -> u32 {
    core::ptr::addr_of!(MEMORY.0) as u32
}
fn relative(ptr: u32) -> Option<usize> {
    ptr.checked_sub(memory_base()).map(|v| v as usize)
}
fn range_ok(ptr: u32, len: u32) -> bool {
    relative(ptr)
        .and_then(|start| start.checked_add(len as usize))
        .is_some_and(|end| end <= MEMORY_BYTES)
}
fn read_u32(ptr: u32) -> u32 {
    u32::from_le_bytes([
        read_byte(ptr),
        read_byte(ptr + 1),
        read_byte(ptr + 2),
        read_byte(ptr + 3),
    ])
}
fn read_u64(ptr: u32) -> u64 {
    (read_u32(ptr) as u64) | ((read_u32(ptr + 4) as u64) << 32)
}
fn write_u32(ptr: u32, value: u32) {
    for (offset, byte) in value.to_le_bytes().into_iter().enumerate() {
        write_byte(ptr + offset as u32, byte);
    }
}
fn read_byte(ptr: u32) -> u8 {
    MEMORY.0[relative(ptr).unwrap_or(0)].load(Ordering::Relaxed)
}
fn write_byte(ptr: u32, byte: u8) {
    if let Some(index) = relative(ptr).filter(|i| *i < MEMORY_BYTES) {
        MEMORY.0[index].store(byte, Ordering::Relaxed);
    }
}

fn sine_cycles(phase: f64) -> f64 {
    let mut x = phase * 2.0 * core::f64::consts::PI;
    if x > core::f64::consts::PI {
        x -= 2.0 * core::f64::consts::PI;
    }
    let x2 = x * x;
    x * (1.0 - x2 / 6.0 + x2 * x2 / 120.0 - x2 * x2 * x2 / 5040.0 + x2 * x2 * x2 * x2 / 362880.0)
}

fn round_ties_even(value: f64) -> i64 {
    let truncated = value as i64;
    let (floor, fraction) = if value < truncated as f64 {
        (truncated - 1, value - (truncated - 1) as f64)
    } else {
        (truncated, value - truncated as f64)
    };
    if fraction < 0.5 {
        floor as i64
    } else if fraction > 0.5 {
        floor as i64 + 1
    } else {
        let base = floor as i64;
        if base & 1 == 0 {
            base
        } else {
            base + 1
        }
    }
}
