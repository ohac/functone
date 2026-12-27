#![no_std]
#![deny(unsafe_code)]

// `allow(unsafe_code)` is confined to the bounded Guest allocator and the
// exported pointer-to-slice ABI boundary below. DSP arithmetic stays safe.

use core::{
    alloc::{GlobalAlloc, Layout},
    mem::MaybeUninit,
};
use functone_plugin_api::v2 as api;
use functone_plugin_sdk::v2::FeedbackDelay;

const ARENA_BYTES: usize = 1 << 16;
const MAX_ALLOCS: usize = 16;
#[repr(align(16))]
struct Arena([u8; ARENA_BYTES]);
static mut ARENA: Arena = Arena([0; ARENA_BYTES]);
static mut ALLOCS: [(u32, u32, u32, bool); MAX_ALLOCS] = [(0, 0, 0, false); MAX_ALLOCS];
static mut STATE: MaybeUninit<State> = MaybeUninit::uninit();
static mut ACTIVE: bool = false;

/// The Guest export path uses only fixed state and byte slices. SDK helpers
/// which allocate Vecs are linked but not called by this fixture.
struct NoGlobalAlloc;
#[global_allocator]
static GLOBAL_ALLOCATOR: NoGlobalAlloc = NoGlobalAlloc;
#[allow(unsafe_code)]
unsafe impl GlobalAlloc for NoGlobalAlloc {
    unsafe fn alloc(&self, _layout: Layout) -> *mut u8 {
        core::ptr::null_mut()
    }
    unsafe fn dealloc(&self, _ptr: *mut u8, _layout: Layout) {}
}

#[panic_handler]
fn panic(_info: &core::panic::PanicInfo<'_>) -> ! {
    loop {}
}

struct State {
    handle: u32,
    clock: u64,
    max_frames: u32,
    delay: FeedbackDelay,
}

#[no_mangle]
#[allow(unsafe_code)]
pub extern "C" fn functone_abi_version() -> u32 {
    2
}

#[no_mangle]
#[allow(unsafe_code)]
pub extern "C" fn functone_alloc(size: u32, align: u32) -> u32 {
    unsafe {
        if size == 0 || !align.is_power_of_two() || align > 64 {
            return 0;
        }
        let table = core::ptr::addr_of_mut!(ALLOCS).cast::<(u32, u32, u32, bool)>();
        let mut slot = None;
        for index in 0..MAX_ALLOCS {
            if !(*table.add(index)).3 {
                slot = Some(index);
                break;
            }
        }
        let Some(slot) = slot else {
            return 0;
        };
        let base = core::ptr::addr_of_mut!(ARENA.0) as *mut u8 as usize;
        let mut start = 8usize;
        loop {
            let aligned = (start + align as usize - 1) & !(align as usize - 1);
            let Some(end) = aligned.checked_add(size as usize) else {
                return 0;
            };
            if end > ARENA_BYTES {
                return 0;
            }
            let mut collision = None;
            for index in 0..MAX_ALLOCS {
                let item = *table.add(index);
                if item.3 {
                    let low = (item.0 as usize).saturating_sub(base);
                    let high = low + item.1 as usize;
                    if aligned < high && end > low {
                        collision = Some(high);
                        break;
                    }
                }
            }
            if let Some(next) = collision {
                start = next;
                continue;
            }
            let Some(address) = base
                .checked_add(aligned)
                .and_then(|p| u32::try_from(p).ok())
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
        for index in 0..MAX_ALLOCS {
            let item = *table.add(index);
            if item.3 && item.0 == ptr && item.1 == size && item.2 == align {
                table.add(index).write((item.0, item.1, item.2, false));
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
        let Ok(request) = api::CreateRequest::decode(bytes) else {
            return 0;
        };
        if request.channel_count != 1
            || request.channel_layout != 1
            || request.parameter_count != 0
            || request.asset_count != 0
        {
            return 0;
        }
        let handle = 0x43593735;
        core::ptr::addr_of_mut!(STATE).cast::<State>().write(State {
            handle,
            clock: 0,
            max_frames: request.maximum_block_frames,
            delay: FeedbackDelay::default(),
        });
        ACTIVE = true;
        handle
    }
}

#[no_mangle]
#[allow(unsafe_code)]
pub extern "C" fn functone_v2_process(ptr: u32, len: u32) -> u32 {
    unsafe {
        if ptr % 8 != 0 {
            return api::Status::InvalidRequest as u32;
        }
        let Some(request_bytes) = span(ptr, len) else {
            return api::Status::InvalidRequest as u32;
        };
        let Ok(request) = api::ProcessRequest::decode(request_bytes) else {
            return api::Status::InvalidRequest as u32;
        };
        if !ACTIVE {
            return api::Status::InvalidHandle as u32;
        }
        let state = &mut *core::ptr::addr_of_mut!(STATE).cast::<State>();
        if request.instrument_handle != state.handle || request.block_start_frame != state.clock {
            return api::Status::InvalidHandle as u32;
        }
        if request.frame_count > state.max_frames
            || request.input_port_count != 1
            || request.output_port_count != 1
        {
            return api::Status::ResourceLimit as u32;
        }
        let Some(next_clock) = state.clock.checked_add(request.frame_count as u64) else {
            return api::Status::InvalidRequest as u32;
        };
        let Some(input_table) = span(request.input_buffer_table_ptr, api::BUFFER_BYTES as u32)
        else {
            return api::Status::InvalidBuffer as u32;
        };
        let Some(output_table) = span(request.output_buffer_table_ptr, api::BUFFER_BYTES as u32)
        else {
            return api::Status::InvalidBuffer as u32;
        };
        let Ok(input_desc) = api::BufferDescriptor::decode(input_table) else {
            return api::Status::InvalidBuffer as u32;
        };
        let Ok(output_desc) = api::BufferDescriptor::decode(output_table) else {
            return api::Status::InvalidBuffer as u32;
        };
        if input_desc.port_ordinal != 0
            || output_desc.port_ordinal != 0
            || input_desc.channel_count != 1
            || output_desc.channel_count != 1
            || input_desc.channel_layout != 1
            || output_desc.channel_layout != 1
            || input_desc.sample_format != 1
            || output_desc.sample_format != 1
        {
            return api::Status::InvalidBuffer as u32;
        }
        let Ok(input_range) = input_desc.validate_frames(request.frame_count, u32::MAX as u64)
        else {
            return api::Status::InvalidBuffer as u32;
        };
        let Ok(output_range) = output_desc.validate_frames(request.frame_count, u32::MAX as u64)
        else {
            return api::Status::InvalidBuffer as u32;
        };
        if overlaps(
            ptr,
            len,
            request.input_buffer_table_ptr,
            api::BUFFER_BYTES as u32,
        ) || overlaps(
            ptr,
            len,
            request.output_buffer_table_ptr,
            api::BUFFER_BYTES as u32,
        ) || overlaps(
            input_desc.data_ptr,
            input_desc.data_len_bytes,
            output_desc.data_ptr,
            output_desc.data_len_bytes,
        ) || overlaps(
            request.input_buffer_table_ptr,
            api::BUFFER_BYTES as u32,
            input_desc.data_ptr,
            input_desc.data_len_bytes,
        ) || overlaps(
            request.output_buffer_table_ptr,
            api::BUFFER_BYTES as u32,
            output_desc.data_ptr,
            output_desc.data_len_bytes,
        ) {
            return api::Status::InvalidBuffer as u32;
        }
        let Some(input) = span(input_desc.data_ptr, input_desc.data_len_bytes) else {
            return api::Status::InvalidBuffer as u32;
        };
        let Some(output) = span_mut(output_desc.data_ptr, output_desc.data_len_bytes) else {
            return api::Status::InvalidBuffer as u32;
        };
        if input_range.len() != input.len() || output_range.len() != output.len() {
            return api::Status::InvalidBuffer as u32;
        }
        let event_len = match request.event_count.checked_mul(api::EVENT_BYTES as u32) {
            Some(value) => value,
            None => return api::Status::ResourceLimit as u32,
        };
        let empty = [];
        let events = if request.event_count == 0 {
            &empty[..]
        } else {
            let Some(bytes) = span(request.event_table_ptr, event_len) else {
                return api::Status::InvalidBuffer as u32;
            };
            bytes
        };
        if request.event_count > 0
            && (overlaps(ptr, len, request.event_table_ptr, event_len)
                || overlaps(
                    request.input_buffer_table_ptr,
                    api::BUFFER_BYTES as u32,
                    request.event_table_ptr,
                    event_len,
                )
                || overlaps(
                    request.output_buffer_table_ptr,
                    api::BUFFER_BYTES as u32,
                    request.event_table_ptr,
                    event_len,
                )
                || overlaps(
                    input_desc.data_ptr,
                    input_desc.data_len_bytes,
                    request.event_table_ptr,
                    event_len,
                )
                || overlaps(
                    output_desc.data_ptr,
                    output_desc.data_len_bytes,
                    request.event_table_ptr,
                    event_len,
                ))
        {
            return api::Status::InvalidBuffer as u32;
        }
        let mut previous_key = None;
        for record in events.chunks_exact(api::EVENT_BYTES) {
            let Ok(event) = api::Event::decode(record) else {
                return api::Status::InvalidBuffer as u32;
            };
            let key = (event.sample_offset, event.sequence);
            if event.event_type != api::EventType::Reset
                || event.sample_offset >= request.frame_count
                || previous_key.is_some_and(|old| old >= key)
            {
                return api::Status::InvalidBuffer as u32;
            }
            previous_key = Some(key);
        }
        let mut event_index = 0usize;
        for frame in 0..request.frame_count {
            while event_index < events.len() / api::EVENT_BYTES {
                let begin = event_index * api::EVENT_BYTES;
                let Ok(event) = api::Event::decode(&events[begin..begin + api::EVENT_BYTES]) else {
                    return api::Status::InvalidBuffer as u32;
                };
                if event.sample_offset != frame {
                    break;
                }
                if event.event_type == api::EventType::Reset {
                    state.delay.reset();
                }
                event_index += 1;
            }
            let offset = frame as usize * 4;
            let sample = i32::from_le_bytes([
                input[offset],
                input[offset + 1],
                input[offset + 2],
                input[offset + 3],
            ]);
            output[offset..offset + 4].copy_from_slice(&state.delay.process(sample).to_le_bytes());
        }
        state.clock = next_clock;
        api::Status::Ok as u32
    }
}

#[no_mangle]
#[allow(unsafe_code)]
pub extern "C" fn functone_v2_reset(ptr: u32, len: u32) -> u32 {
    unsafe {
        if !ACTIVE || ptr % 8 != 0 || len as usize != api::RESET_BYTES {
            return api::Status::InvalidRequest as u32;
        }
        let Some(bytes) = span(ptr, len) else {
            return api::Status::InvalidRequest as u32;
        };
        let Ok(request) = api::HandleRequest::decode(bytes, false) else {
            return api::Status::InvalidRequest as u32;
        };
        let state = &mut *core::ptr::addr_of_mut!(STATE).cast::<State>();
        if request.instrument_handle != state.handle {
            return api::Status::InvalidHandle as u32;
        }
        state.clock = 0;
        state.delay.reset();
        api::Status::Ok as u32
    }
}

#[no_mangle]
#[allow(unsafe_code)]
pub extern "C" fn functone_v2_instrument_destroy(ptr: u32, len: u32) -> u32 {
    unsafe {
        if !ACTIVE || ptr % 8 != 0 || len as usize != api::DESTROY_BYTES {
            return api::Status::InvalidRequest as u32;
        }
        let Some(bytes) = span(ptr, len) else {
            return api::Status::InvalidRequest as u32;
        };
        let Ok(request) = api::HandleRequest::decode(bytes, true) else {
            return api::Status::InvalidRequest as u32;
        };
        let state = &mut *core::ptr::addr_of_mut!(STATE).cast::<State>();
        if request.instrument_handle != state.handle {
            return api::Status::InvalidHandle as u32;
        }
        ACTIVE = false;
        api::Status::Ok as u32
    }
}

fn overlaps(a: u32, alen: u32, b: u32, blen: u32) -> bool {
    let a0 = a as u64;
    let b0 = b as u64;
    a0 < b0 + blen as u64 && b0 < a0 + alen as u64
}
#[allow(unsafe_code)]
unsafe fn span(ptr: u32, len: u32) -> Option<&'static [u8]> {
    let base = core::ptr::addr_of_mut!(ARENA.0) as *mut u8 as usize;
    let offset = (ptr as usize).checked_sub(base)?;
    let end = offset.checked_add(len as usize)?;
    if ptr == 0 || end > ARENA_BYTES {
        return None;
    }
    Some(core::slice::from_raw_parts(ptr as *const u8, len as usize))
}
#[allow(unsafe_code)]
unsafe fn span_mut(ptr: u32, len: u32) -> Option<&'static mut [u8]> {
    let base = core::ptr::addr_of_mut!(ARENA.0) as *mut u8 as usize;
    let offset = (ptr as usize).checked_sub(base)?;
    let end = offset.checked_add(len as usize)?;
    if ptr == 0 || end > ARENA_BYTES {
        return None;
    }
    Some(core::slice::from_raw_parts_mut(
        ptr as *mut u8,
        len as usize,
    ))
}
