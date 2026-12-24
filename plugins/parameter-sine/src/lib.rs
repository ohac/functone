use std::{
    sync::atomic::{AtomicU32, AtomicU64, AtomicU8, Ordering},
    vec::Vec,
};
use functone_plugin_api::{
    ABI_VERSION_V1, CREATE_REQUEST_V1_BYTES, CreateRequestV1, DESTROY_REQUEST_V1_BYTES,
    DestroyRequestV1, MAX_PROCESS_BLOCK_FRAMES, PROCESS_REQUEST_V1_BYTES, ProcessRequestV1,
    StatusV1,
};
use functone_plugin_sdk::{
    GuestMemory, OwnedParameter, Parameter, ParameterValue, ParameterValueOwned, SourcePlugin,
    decode_parameters_from, quantize_q4_28,
};

const MEMORY_BYTES: usize = 512 * 1024;
const ALLOCATIONS: usize = 64;
const ALLOC_START: u32 = 4096;
#[repr(align(16))]
struct GuestMemoryBytes([AtomicU8; MEMORY_BYTES]);
static MEMORY: GuestMemoryBytes = GuestMemoryBytes([const { AtomicU8::new(0) }; MEMORY_BYTES]);
static NEXT: AtomicU32 = AtomicU32::new(ALLOC_START);
static HANDLE: AtomicU32 = AtomicU32::new(1);
static ACTIVE_HANDLE: AtomicU32 = AtomicU32::new(0);
static ALLOCATION_DEPTH: AtomicU32 = AtomicU32::new(0);
static ALLOCATION_PREVIOUS: [AtomicU32; ALLOCATIONS] =
    [const { AtomicU32::new(0) }; ALLOCATIONS];
static ALLOCATION_POINTER: [AtomicU32; ALLOCATIONS] =
    [const { AtomicU32::new(0) }; ALLOCATIONS];
static ALLOCATION_SIZE: [AtomicU32; ALLOCATIONS] =
    [const { AtomicU32::new(0) }; ALLOCATIONS];
static ALLOCATION_ALIGN: [AtomicU32; ALLOCATIONS] =
    [const { AtomicU32::new(0) }; ALLOCATIONS];
static PARTIALS: AtomicU64 = AtomicU64::new(4);
static BRIGHTNESS: AtomicU64 = AtomicU64::new(0.5_f64.to_bits());
static INCLUDE_SECOND: AtomicU8 = AtomicU8::new(1);
static STYLE: AtomicU8 = AtomicU8::new(0);

#[no_mangle]
pub extern "C" fn functone_abi_version() -> u32 {
    ABI_VERSION_V1
}

#[no_mangle]
pub extern "C" fn functone_alloc(size: u32, align: u32) -> u32 {
    if align == 0 || !align.is_power_of_two() || align > 64 || size == 0 {
        return 0;
    }
    let depth = ALLOCATION_DEPTH.load(Ordering::Relaxed) as usize;
    if depth >= ALLOCATIONS {
        return 0;
    }
    let base = memory_base();
    let mut old = NEXT.load(Ordering::Relaxed);
    loop {
        let Some(aligned) = old.checked_add(align - 1).map(|value| value & !(align - 1)) else {
            return 0;
        };
        let Some(end) = aligned.checked_add(size) else {
            return 0;
        };
        if end as usize > MEMORY_BYTES {
            return 0;
        }
        let Some(absolute) = base.checked_add(aligned) else {
            return 0;
        };
        match NEXT.compare_exchange_weak(old, end, Ordering::Relaxed, Ordering::Relaxed) {
            Ok(_) => {
                ALLOCATION_PREVIOUS[depth].store(old, Ordering::Relaxed);
                ALLOCATION_POINTER[depth].store(absolute, Ordering::Relaxed);
                ALLOCATION_SIZE[depth].store(size, Ordering::Relaxed);
                ALLOCATION_ALIGN[depth].store(align, Ordering::Relaxed);
                ALLOCATION_DEPTH.store((depth + 1) as u32, Ordering::Relaxed);
                return absolute;
            }
            Err(now) => old = now,
        }
    }
}

#[no_mangle]
pub extern "C" fn functone_dealloc(ptr: u32, size: u32, align: u32) -> u32 {
    if align == 0 || !align.is_power_of_two() || ptr % align != 0 || !range_ok(ptr, size) {
        return StatusV1::InvalidBuffer as u32;
    }
    if ALLOCATION_DEPTH.load(Ordering::Relaxed) == 0 {
        return StatusV1::InvalidBuffer as u32;
    }
    let index = ALLOCATION_DEPTH.load(Ordering::Relaxed) as usize - 1;
    if ALLOCATION_POINTER[index].load(Ordering::Relaxed) != ptr
        || ALLOCATION_SIZE[index].load(Ordering::Relaxed) != size
        || ALLOCATION_ALIGN[index].load(Ordering::Relaxed) != align
    {
        return StatusV1::InvalidBuffer as u32;
    }
    NEXT.store(ALLOCATION_PREVIOUS[index].load(Ordering::Relaxed), Ordering::Relaxed);
    ALLOCATION_DEPTH.store(index as u32, Ordering::Relaxed);
    StatusV1::Ok as u32
}

#[no_mangle]
pub extern "C" fn functone_create(ptr: u32, len: u32) -> u32 {
    if len as usize != CREATE_REQUEST_V1_BYTES || !range_ok(ptr, len) {
        return 0;
    }
    let mut request_bytes = [0_u8; CREATE_REQUEST_V1_BYTES];
    if !read_span(ptr, &mut request_bytes) {
        return 0;
    }
    let Ok(request) = CreateRequestV1::decode(&request_bytes) else {
        return 0;
    };
    let parameters = match decode_parameters_from(&PARAMETER_MEMORY, request.parameter_ptr, request.parameter_count) {
        Ok(values) => values,
        Err(_) => return 0,
    };
    let borrowed = borrow_parameters(&parameters);
    let state = match ParameterSine::create(request.context, &borrowed) {
        Ok(state) => state,
        Err(_) => return 0,
    };
    PARTIALS.store(state.partials as u64, Ordering::Relaxed);
    BRIGHTNESS.store(state.brightness.to_bits(), Ordering::Relaxed);
    INCLUDE_SECOND.store(u8::from(state.include_second), Ordering::Relaxed);
    STYLE.store(u8::from(state.style == "warm"), Ordering::Relaxed);
    let handle = HANDLE.fetch_add(1, Ordering::Relaxed).max(1);
    ACTIVE_HANDLE.store(handle, Ordering::Relaxed);
    handle
}

#[no_mangle]
pub extern "C" fn functone_process(ptr: u32, len: u32) -> u32 {
    if len as usize != PROCESS_REQUEST_V1_BYTES || !range_ok(ptr, len) {
        return StatusV1::InvalidRequest as u32;
    }
    let mut request_bytes = [0_u8; PROCESS_REQUEST_V1_BYTES];
    if !read_span(ptr, &mut request_bytes) {
        return StatusV1::InvalidRequest as u32;
    }
    let Ok(request) = ProcessRequestV1::decode(&request_bytes) else {
        return StatusV1::InvalidRequest as u32;
    };
    if request.handle == 0
        || request.handle != ACTIVE_HANDLE.load(Ordering::Relaxed)
        || request.frame_count == 0
        || request.frame_count > MAX_PROCESS_BLOCK_FRAMES
        || request.output_len_bytes != request.frame_count.saturating_mul(4)
        || !range_ok(request.output_ptr, request.output_len_bytes)
    {
        return StatusV1::InvalidBuffer as u32;
    }
    let parameters = match decode_parameters_from(&PARAMETER_MEMORY, request.parameter_ptr, request.parameter_count) {
        Ok(values) => values,
        Err(error) => return error.status() as u32,
    };
    let borrowed = borrow_parameters(&parameters);
    let mut state = ParameterSineState {
        partials: PARTIALS.load(Ordering::Relaxed) as i64,
        brightness: f64::from_bits(BRIGHTNESS.load(Ordering::Relaxed)),
        include_second: INCLUDE_SECOND.load(Ordering::Relaxed) != 0,
        style: if STYLE.load(Ordering::Relaxed) == 0 { "bright" } else { "warm" }.into(),
    };
    let mut output = [0_i32; MAX_PROCESS_BLOCK_FRAMES as usize];
    if ParameterSine::process(
        &mut state,
        request.context,
        request.start_frame,
        &borrowed,
        &mut output[..request.frame_count as usize],
    )
    .is_err()
    {
        return StatusV1::PluginError as u32;
    }
    for (index, sample) in output[..request.frame_count as usize].iter().enumerate() {
        write_u32(request.output_ptr + (index as u32) * 4, *sample as u32);
    }
    StatusV1::Ok as u32
}

#[no_mangle]
pub extern "C" fn functone_destroy(ptr: u32, len: u32) -> u32 {
    if len as usize != DESTROY_REQUEST_V1_BYTES || !range_ok(ptr, len) {
        return StatusV1::InvalidRequest as u32;
    }
    let mut request_bytes = [0_u8; DESTROY_REQUEST_V1_BYTES];
    if !read_span(ptr, &mut request_bytes) {
        return StatusV1::InvalidRequest as u32;
    }
    let Ok(request) = DestroyRequestV1::decode(&request_bytes) else {
        return StatusV1::InvalidRequest as u32;
    };
    if request.handle == 0 || request.handle != ACTIVE_HANDLE.load(Ordering::Relaxed) {
        StatusV1::InvalidHandle as u32
    } else {
        ACTIVE_HANDLE.store(0, Ordering::Relaxed);
        StatusV1::Ok as u32
    }
}

struct ParameterMemory;
static PARAMETER_MEMORY: ParameterMemory = ParameterMemory;
impl GuestMemory for ParameterMemory {
    fn len(&self) -> u64 {
        (memory_base() as u64).saturating_add(MEMORY_BYTES as u64)
    }

    fn read(&self, ptr: u32, output: &mut [u8]) -> Result<(), functone_plugin_sdk::SdkError> {
        let len = u32::try_from(output.len()).map_err(|_| functone_plugin_sdk::SdkError::InvalidEntry)?;
        if !range_ok(ptr, len) {
            return Err(functone_plugin_sdk::SdkError::InvalidEntry);
        }
        for (index, byte) in output.iter_mut().enumerate() {
            *byte = read_byte(ptr + index as u32);
        }
        Ok(())
    }
}

struct ParameterSine;
struct ParameterSineState {
    partials: i64,
    brightness: f64,
    include_second: bool,
    style: String,
}

impl SourcePlugin for ParameterSine {
    type State = ParameterSineState;

    fn create(
        context: functone_plugin_api::VoiceContextV1,
        parameters: &[Parameter<'_>],
    ) -> Result<Self::State, StatusV1> {
        if context.sample_rate == 0
            || context.frequency_hz <= 0.0
            || context.frequency_hz >= context.sample_rate as f64 / 2.0
            || !context.velocity.is_finite()
            || !(0.0..=1.0).contains(&context.velocity)
        {
            return Err(StatusV1::InvalidRequest);
        }
        let mut partials = None;
        let mut brightness = None;
        let mut include_second = None;
        let mut style = None;
        for parameter in parameters {
            match (parameter.id, parameter.value) {
                ("partial_count", ParameterValue::I64(value)) => partials = Some(value),
                ("brightness", ParameterValue::F64(value)) => brightness = Some(value),
                ("include_second", ParameterValue::Bool(value)) => include_second = Some(value),
                ("style", ParameterValue::String(value)) => style = Some(value.to_owned()),
                _ => return Err(StatusV1::InvalidRequest),
            }
        }
        let partials = partials.ok_or(StatusV1::InvalidRequest)?;
        let brightness = brightness.ok_or(StatusV1::InvalidRequest)?;
        let include_second = include_second.unwrap_or(true);
        let style = style.unwrap_or_else(|| "bright".into());
        if !(1..=2).contains(&partials) || !(0.0..=1.0).contains(&brightness) {
            return Err(StatusV1::InvalidRequest);
        }
        if !matches!(style.as_str(), "bright" | "warm") {
            return Err(StatusV1::InvalidRequest);
        }
        Ok(ParameterSineState { partials, brightness, include_second, style })
    }

    fn process(
        state: &mut Self::State,
        context: functone_plugin_api::VoiceContextV1,
        start_frame: u64,
        parameters: &[Parameter<'_>],
        output: &mut [i32],
    ) -> Result<(), StatusV1> {
        let mut block_partials = None;
        let mut block_brightness = None;
        let mut block_include_second = None;
        let mut block_style = None;
        for parameter in parameters {
            match (parameter.id, parameter.value) {
                ("partial_count", ParameterValue::I64(value)) => block_partials = Some(value),
                ("brightness", ParameterValue::F64(value)) => block_brightness = Some(value),
                ("include_second", ParameterValue::Bool(value)) => block_include_second = Some(value),
                ("style", ParameterValue::String(value)) => block_style = Some(value),
                _ => return Err(StatusV1::InvalidRequest),
            }
        }
        if block_partials != Some(state.partials)
            || block_brightness != Some(state.brightness)
            || block_include_second != Some(state.include_second)
            || block_style != Some(state.style.as_str())
        {
            return Err(StatusV1::InvalidRequest);
        }
        for (index, output_sample) in output.iter_mut().enumerate() {
            let frame = start_frame
                .checked_add(index as u64)
                .ok_or(StatusV1::InvalidRequest)?;
            let phase = (frame as f64 * context.frequency_hz / context.sample_rate as f64).fract();
            let radians = phase * core::f64::consts::TAU;
            let mut value = radians.sin();
            if state.partials == 2 && state.include_second {
                let style_gain = if state.style == "warm" { 0.35 } else { 0.5 };
                value += state.brightness * style_gain * (radians * 2.0).sin();
            }
            *output_sample = quantize_q4_28(value * context.velocity * 0.45)
                .map_err(|_| StatusV1::PluginError)?;
        }
        Ok(())
    }
}

fn borrow_parameters(values: &[OwnedParameter]) -> Vec<Parameter<'_>> {
    values
        .iter()
        .map(|parameter| Parameter {
            id: &parameter.id,
            value: match &parameter.value {
                ParameterValueOwned::F64(value) => ParameterValue::F64(*value),
                ParameterValueOwned::I64(value) => ParameterValue::I64(*value),
                ParameterValueOwned::Bool(value) => ParameterValue::Bool(*value),
                ParameterValueOwned::String(value) => ParameterValue::String(value),
            },
        })
        .collect()
}

fn memory_base() -> u32 {
    core::ptr::addr_of!(MEMORY.0) as u32
}
fn relative(ptr: u32) -> Option<usize> {
    ptr.checked_sub(memory_base()).map(|value| value as usize)
}
fn range_ok(ptr: u32, len: u32) -> bool {
    relative(ptr)
        .and_then(|start| start.checked_add(len as usize))
        .is_some_and(|end| end <= MEMORY_BYTES)
}
fn read_span(ptr: u32, output: &mut [u8]) -> bool {
    u32::try_from(output.len()).is_ok_and(|len| range_ok(ptr, len))
        && output
            .iter_mut()
            .enumerate()
            .all(|(index, byte)| {
                *byte = read_byte(ptr + index as u32);
                true
            })
}
fn read_byte(ptr: u32) -> u8 {
    relative(ptr)
        .filter(|index| *index < MEMORY_BYTES)
        .map_or(0, |index| MEMORY.0[index].load(Ordering::Relaxed))
}
fn write_u32(ptr: u32, value: u32) {
    if range_ok(ptr, 4) {
        if let Some(start) = relative(ptr) {
            for (index, byte) in value.to_le_bytes().into_iter().enumerate() {
                MEMORY.0[start + index].store(byte, Ordering::Relaxed);
            }
        }
    }
}
