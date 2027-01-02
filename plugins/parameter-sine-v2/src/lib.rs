#![deny(unsafe_code)]
//! Minimal persistent polyphonic ABI v2 Instrument.
//!
//! Unsafe-free atomic guest memory keeps the export adapter bounded. The
//! portable ABI decoders and Q4.28 quantizer are shared with the Host SDK.

use std::sync::atomic::{AtomicU32, AtomicU8, Ordering};

use functone_plugin_api::v2 as api;
use functone_plugin_sdk::{
    decode_parameters_from, GuestMemory, OwnedParameter, ParameterValueOwned,
};

const ARENA_BYTES: usize = 1024 * 1024;
const MAX_ALLOCS: usize = 128;
const MAX_VOICES: usize = 32;
const MAX_EVENTS_PER_BLOCK: u32 = 64;
const HANDLE: u32 = 0x4141_3201;
const TAU: f64 = core::f64::consts::TAU;

#[repr(align(16))]
struct Arena([AtomicU8; ARENA_BYTES]);
static ARENA: Arena = Arena([const { AtomicU8::new(0) }; ARENA_BYTES]);
static NEXT: AtomicU32 = AtomicU32::new(4096);
static DEPTH: AtomicU32 = AtomicU32::new(0);
static PREVIOUS: [AtomicU32; MAX_ALLOCS] = [const { AtomicU32::new(0) }; MAX_ALLOCS];
static POINTER: [AtomicU32; MAX_ALLOCS] = [const { AtomicU32::new(0) }; MAX_ALLOCS];
static SIZE: [AtomicU32; MAX_ALLOCS] = [const { AtomicU32::new(0) }; MAX_ALLOCS];
static ALIGN: [AtomicU32; MAX_ALLOCS] = [const { AtomicU32::new(0) }; MAX_ALLOCS];
static ACTIVE: AtomicU32 = AtomicU32::new(0);
static SAMPLE_RATE: AtomicU32 = AtomicU32::new(0);
static MAX_BLOCK_FRAMES: AtomicU32 = AtomicU32::new(0);
static PARTIAL_COUNT: AtomicU32 = AtomicU32::new(0);
static BRIGHTNESS: AtomicU64Compat = AtomicU64Compat::new(0.5_f64.to_bits());
static INCLUDE_SECOND: AtomicU32 = AtomicU32::new(1);
static STYLE: AtomicU32 = AtomicU32::new(0);
static CLOCK_LO: AtomicU32 = AtomicU32::new(0);
static CLOCK_HI: AtomicU32 = AtomicU32::new(0);
static SEED_LO: AtomicU32 = AtomicU32::new(0);
static SEED_HI: AtomicU32 = AtomicU32::new(0);
static VOICE_IDS: [AtomicU32; MAX_VOICES] = [const { AtomicU32::new(0) }; MAX_VOICES];
static VOICE_ID_HI: [AtomicU32; MAX_VOICES] = [const { AtomicU32::new(0) }; MAX_VOICES];
static VOICE_FREQUENCY: [AtomicU64Compat; MAX_VOICES] =
    [const { AtomicU64Compat::new(0) }; MAX_VOICES];
static VOICE_VELOCITY: [AtomicU64Compat; MAX_VOICES] =
    [const { AtomicU64Compat::new(0) }; MAX_VOICES];
static VOICE_PHASE: [AtomicU64Compat; MAX_VOICES] = [const { AtomicU64Compat::new(0) }; MAX_VOICES];

// AtomicU64 is unavailable on a few wasm32 targets, so encode f64 values as
// two AtomicU32 words. Only the current Guest call mutates DSP state.
struct AtomicU64Compat {
    lo: AtomicU32,
    hi: AtomicU32,
}
impl AtomicU64Compat {
    const fn new(value: u64) -> Self {
        Self {
            lo: AtomicU32::new(value as u32),
            hi: AtomicU32::new((value >> 32) as u32),
        }
    }
    fn load(&self) -> u64 {
        self.lo.load(Ordering::Relaxed) as u64 | ((self.hi.load(Ordering::Relaxed) as u64) << 32)
    }
    fn store(&self, value: u64) {
        self.lo.store(value as u32, Ordering::Relaxed);
        self.hi.store((value >> 32) as u32, Ordering::Relaxed);
    }
}

#[no_mangle]
#[allow(unsafe_code)]
pub extern "C" fn functone_abi_version() -> u32 {
    api::ABI_VERSION
}

#[no_mangle]
#[allow(unsafe_code)]
pub extern "C" fn functone_alloc(size: u32, align: u32) -> u32 {
    if size == 0 || align == 0 || !align.is_power_of_two() || align > 64 {
        return 0;
    }
    let depth = DEPTH.load(Ordering::Relaxed) as usize;
    if depth >= MAX_ALLOCS {
        return 0;
    }
    let base = memory_base();
    let mut old = NEXT.load(Ordering::Relaxed);
    loop {
        let Some(absolute) = base.checked_add(old) else {
            return 0;
        };
        let aligned_absolute = match absolute.checked_add(align - 1) {
            Some(value) => value & !(align - 1),
            None => return 0,
        };
        let Some(aligned) = aligned_absolute.checked_sub(base) else {
            return 0;
        };
        let Some(end) = aligned.checked_add(size) else {
            return 0;
        };
        if end as usize > ARENA_BYTES {
            return 0;
        }
        match NEXT.compare_exchange_weak(old, end, Ordering::Relaxed, Ordering::Relaxed) {
            Ok(_) => {
                PREVIOUS[depth].store(old, Ordering::Relaxed);
                POINTER[depth].store(aligned_absolute, Ordering::Relaxed);
                SIZE[depth].store(size, Ordering::Relaxed);
                ALIGN[depth].store(align, Ordering::Relaxed);
                DEPTH.store((depth + 1) as u32, Ordering::Relaxed);
                return aligned_absolute;
            }
            Err(now) => old = now,
        }
    }
}

#[no_mangle]
#[allow(unsafe_code)]
pub extern "C" fn functone_dealloc(ptr: u32, size: u32, align: u32) -> u32 {
    let depth = DEPTH.load(Ordering::Relaxed) as usize;
    if depth == 0 {
        return api::Status::InvalidBuffer as u32;
    }
    let index = depth - 1;
    if POINTER[index].load(Ordering::Relaxed) != ptr
        || SIZE[index].load(Ordering::Relaxed) != size
        || ALIGN[index].load(Ordering::Relaxed) != align
    {
        return api::Status::InvalidBuffer as u32;
    }
    NEXT.store(PREVIOUS[index].load(Ordering::Relaxed), Ordering::Relaxed);
    DEPTH.store(index as u32, Ordering::Relaxed);
    api::Status::Ok as u32
}

#[no_mangle]
#[allow(unsafe_code)]
pub extern "C" fn functone_v2_instrument_create(ptr: u32, len: u32) -> u32 {
    if ACTIVE.load(Ordering::Relaxed) != 0 || len as usize != api::CREATE_BYTES {
        return 0;
    }
    let mut raw = [0_u8; api::CREATE_BYTES];
    if !read_span(ptr, &mut raw) {
        return 0;
    }
    let Ok(request) = api::CreateRequest::decode(&raw) else {
        return 0;
    };
    if request.channel_count != 1
        || request.channel_layout != 1
        || request.asset_count != 0
        || request.sample_rate_hz == 0
        || request.maximum_block_frames == 0
        || request.maximum_block_frames > api::MAX_FRAMES
    {
        return 0;
    }
    let parameters = match decode_parameters_from(
        &ParameterMemory,
        request.parameter_table_ptr,
        request.parameter_count,
    ) {
        Ok(values) => values,
        Err(_) => return 0,
    };
    let Some(resolved) = resolve_parameters(&parameters) else {
        return 0;
    };
    clear_voices();
    SAMPLE_RATE.store(request.sample_rate_hz, Ordering::Relaxed);
    MAX_BLOCK_FRAMES.store(request.maximum_block_frames, Ordering::Relaxed);
    PARTIAL_COUNT.store(resolved.partial_count, Ordering::Relaxed);
    BRIGHTNESS.store(resolved.brightness.to_bits());
    INCLUDE_SECOND.store(u32::from(resolved.include_second), Ordering::Relaxed);
    STYLE.store(
        u32::from(resolved.style == SineStyle::Warm),
        Ordering::Relaxed,
    );
    CLOCK_LO.store(0, Ordering::Relaxed);
    CLOCK_HI.store(0, Ordering::Relaxed);
    SEED_LO.store(request.instance_seed as u32, Ordering::Relaxed);
    SEED_HI.store((request.instance_seed >> 32) as u32, Ordering::Relaxed);
    ACTIVE.store(HANDLE, Ordering::Relaxed);
    HANDLE
}

#[no_mangle]
#[allow(unsafe_code)]
pub extern "C" fn functone_v2_process(ptr: u32, len: u32) -> u32 {
    if len as usize != api::PROCESS_BYTES {
        return api::Status::InvalidRequest as u32;
    }
    let mut raw = [0_u8; api::PROCESS_BYTES];
    if !read_span(ptr, &mut raw) {
        return api::Status::InvalidRequest as u32;
    }
    let Ok(request) = api::ProcessRequest::decode(&raw) else {
        return api::Status::InvalidRequest as u32;
    };
    if ACTIVE.load(Ordering::Relaxed) != request.instrument_handle {
        return api::Status::InvalidHandle as u32;
    }
    if request.frame_count > MAX_BLOCK_FRAMES.load(Ordering::Relaxed) {
        return api::Status::ResourceLimit as u32;
    }
    if request.input_port_count != 0 || request.output_port_count != 1 {
        return api::Status::InvalidBuffer as u32;
    }
    if request.block_start_frame != clock()
        || request
            .block_start_frame
            .checked_add(request.frame_count as u64)
            .is_none()
    {
        return api::Status::InvalidRequest as u32;
    }

    let event_bytes_len = match request.event_count.checked_mul(api::EVENT_BYTES as u32) {
        Some(value) if request.event_count <= MAX_EVENTS_PER_BLOCK => value,
        _ => return api::Status::ResourceLimit as u32,
    };
    let mut event_bytes = [0_u8; (MAX_EVENTS_PER_BLOCK as usize) * api::EVENT_BYTES];
    if event_bytes_len > 0
        && !read_span(
            request.event_table_ptr,
            &mut event_bytes[..event_bytes_len as usize],
        )
    {
        return api::Status::InvalidBuffer as u32;
    }
    let events = match functone_plugin_sdk::v2::decode_event_batch(
        &event_bytes[..event_bytes_len as usize],
        request.event_count,
        request.frame_count,
    ) {
        Ok(events) => events,
        Err(_) => return api::Status::InvalidBuffer as u32,
    };

    let mut descriptor_bytes = [0_u8; api::BUFFER_BYTES];
    if !read_span(request.output_buffer_table_ptr, &mut descriptor_bytes) {
        return api::Status::InvalidBuffer as u32;
    }
    let Ok(descriptor) = api::BufferDescriptor::decode(&descriptor_bytes) else {
        return api::Status::InvalidBuffer as u32;
    };
    let Some(memory_end) = memory_base().checked_add(ARENA_BYTES as u32) else {
        return api::Status::InvalidBuffer as u32;
    };
    if descriptor.port_ordinal != 0
        || descriptor.channel_count != 1
        || descriptor.channel_layout != 1
        || descriptor
            .validate_frames(request.frame_count, memory_end as u64)
            .is_err()
    {
        return api::Status::InvalidBuffer as u32;
    }

    let sample_rate = SAMPLE_RATE.load(Ordering::Relaxed);
    if sample_rate == 0 {
        return api::Status::InvalidRequest as u32;
    }
    // ABI v2 Parameters are Static: Create resolves and stores them once.
    // Process does not inspect a Parameter Table and Reset never clears them.
    let partial_count = PARTIAL_COUNT.load(Ordering::Relaxed);
    let brightness = f64::from_bits(BRIGHTNESS.load());
    let include_second = INCLUDE_SECOND.load(Ordering::Relaxed) != 0;
    let style = if STYLE.load(Ordering::Relaxed) == 0 {
        SineStyle::Bright
    } else {
        SineStyle::Warm
    };
    let mut samples = [0_i32; api::MAX_FRAMES as usize];
    let mut event_index = 0usize;
    for (frame_index, sample) in samples[..request.frame_count as usize]
        .iter_mut()
        .enumerate()
    {
        while let Some(event) = events.get(event_index) {
            if event.sample_offset as usize != frame_index {
                break;
            }
            let status = apply_event(*event, sample_rate);
            if status != api::Status::Ok {
                return status as u32;
            }
            event_index += 1;
        }
        let mut mixed = 0.0_f64;
        for index in 0..MAX_VOICES {
            let id = voice_id(index);
            if id == 0 {
                continue;
            }
            let phase = f64::from_bits(VOICE_PHASE[index].load());
            let frequency = f64::from_bits(VOICE_FREQUENCY[index].load());
            let velocity = f64::from_bits(VOICE_VELOCITY[index].load());
            let mut value = fast_sine(phase);
            let fundamental = f64::from_bits(VOICE_FREQUENCY[index].load());
            let second_is_below_nyquist = fundamental * 2.0 < f64::from(sample_rate) * 0.5;
            if partial_count == 2 && include_second && second_is_below_nyquist {
                let style_gain = match style {
                    SineStyle::Bright => 0.5,
                    SineStyle::Warm => 0.35,
                };
                value += brightness * style_gain * fast_sine(phase * 2.0);
            }
            mixed += value * velocity * 0.45;
            let next = (phase + frequency * TAU / f64::from(sample_rate)) % TAU;
            VOICE_PHASE[index].store(next.to_bits());
        }
        *sample = match functone_plugin_sdk::quantize_q4_28(mixed) {
            Ok(value) => value,
            Err(_) => return api::Status::PluginError as u32,
        };
    }

    let mut output = [0_u8; (api::MAX_FRAMES as usize) * 4];
    if functone_plugin_sdk::v2::write_q4_28_le(
        &samples[..request.frame_count as usize],
        &mut output[..request.frame_count as usize * 4],
    )
    .is_err()
        || !write_span(
            descriptor.data_ptr,
            &output[..request.frame_count as usize * 4],
        )
    {
        return api::Status::InvalidBuffer as u32;
    }
    set_clock(clock() + request.frame_count as u64);
    api::Status::Ok as u32
}

#[no_mangle]
#[allow(unsafe_code)]
pub extern "C" fn functone_v2_reset(ptr: u32, len: u32) -> u32 {
    let mut raw = [0_u8; api::RESET_BYTES];
    if len as usize != raw.len() || !read_span(ptr, &mut raw) {
        return api::Status::InvalidRequest as u32;
    }
    let Ok(request) = functone_plugin_sdk::v2::decode_reset(&raw) else {
        return api::Status::InvalidRequest as u32;
    };
    if ACTIVE.load(Ordering::Relaxed) != request.instrument_handle {
        return api::Status::InvalidHandle as u32;
    }
    clear_voices();
    set_clock(0);
    api::Status::Ok as u32
}

#[no_mangle]
#[allow(unsafe_code)]
pub extern "C" fn functone_v2_instrument_destroy(ptr: u32, len: u32) -> u32 {
    let mut raw = [0_u8; api::DESTROY_BYTES];
    if len as usize != raw.len() || !read_span(ptr, &mut raw) {
        return api::Status::InvalidRequest as u32;
    }
    let Ok(request) = functone_plugin_sdk::v2::decode_destroy(&raw) else {
        return api::Status::InvalidRequest as u32;
    };
    if ACTIVE.load(Ordering::Relaxed) != request.instrument_handle {
        return api::Status::InvalidHandle as u32;
    }
    clear_voices();
    ACTIVE.store(0, Ordering::Relaxed);
    SAMPLE_RATE.store(0, Ordering::Relaxed);
    MAX_BLOCK_FRAMES.store(0, Ordering::Relaxed);
    api::Status::Ok as u32
}

fn apply_event(event: api::Event, sample_rate: u32) -> api::Status {
    match event.event_type {
        api::EventType::NoteOn => {
            if event.note_id == 0
                || voice_index(event.note_id).is_some()
                || !f64::from_bits(event.payload0).is_finite()
                || !(0.0..f64::from(sample_rate) / 2.0).contains(&f64::from_bits(event.payload0))
                || !f64::from_bits(event.payload1).is_finite()
                || !(0.0..=1.0).contains(&f64::from_bits(event.payload1))
            {
                return api::Status::InvalidRequest;
            }
            let Some(index) = (0..MAX_VOICES).find(|index| voice_id(*index) == 0) else {
                return api::Status::ResourceLimit;
            };
            let seed = u64::from(SEED_LO.load(Ordering::Relaxed))
                | (u64::from(SEED_HI.load(Ordering::Relaxed)) << 32);
            VOICE_ID_HI[index].store((event.note_id >> 32) as u32, Ordering::Relaxed);
            VOICE_FREQUENCY[index].store(event.payload0);
            VOICE_VELOCITY[index].store(event.payload1);
            VOICE_PHASE[index].store(initial_phase(seed, event.note_id).to_bits());
            VOICE_IDS[index].store(event.note_id as u32, Ordering::Relaxed);
            api::Status::Ok
        }
        api::EventType::NoteOff => {
            let Some(index) = voice_index(event.note_id) else {
                return api::Status::InvalidRequest;
            };
            VOICE_IDS[index].store(0, Ordering::Relaxed);
            VOICE_ID_HI[index].store(0, Ordering::Relaxed);
            VOICE_FREQUENCY[index].store(0);
            VOICE_VELOCITY[index].store(0);
            VOICE_PHASE[index].store(0);
            api::Status::Ok
        }
        api::EventType::Reset => {
            clear_voices();
            api::Status::Ok
        }
        _ => api::Status::Unsupported,
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum SineStyle {
    Bright,
    Warm,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct StaticParameters {
    partial_count: u32,
    brightness: f64,
    include_second: bool,
    style: SineStyle,
}

fn resolve_parameters(values: &[OwnedParameter]) -> Option<StaticParameters> {
    let mut partial_count = None;
    let mut brightness = None;
    let mut include_second = None;
    let mut style = None;
    for parameter in values {
        match (parameter.id.as_str(), &parameter.value) {
            ("partial_count", ParameterValueOwned::I64(value))
                if partial_count.is_none() && (1..=2).contains(value) =>
            {
                partial_count = Some(*value as u32);
            }
            ("brightness", ParameterValueOwned::F64(value))
                if brightness.is_none() && value.is_finite() && (0.0..=1.0).contains(value) =>
            {
                brightness = Some(*value);
            }
            ("include_second", ParameterValueOwned::Bool(value)) if include_second.is_none() => {
                include_second = Some(*value);
            }
            ("style", ParameterValueOwned::String(value))
                if style.is_none() && value.len() <= 16 =>
            {
                style = Some(match value.as_str() {
                    "bright" => SineStyle::Bright,
                    "warm" => SineStyle::Warm,
                    _ => return None,
                });
            }
            _ => return None,
        }
    }
    Some(StaticParameters {
        partial_count: partial_count?,
        brightness: brightness.unwrap_or(0.5),
        include_second: include_second.unwrap_or(true),
        style: style.unwrap_or(SineStyle::Bright),
    })
}

struct ParameterMemory;
impl GuestMemory for ParameterMemory {
    fn len(&self) -> u64 {
        u64::from(memory_base()).saturating_add(ARENA_BYTES as u64)
    }

    fn read(&self, ptr: u32, out: &mut [u8]) -> Result<(), functone_plugin_sdk::SdkError> {
        let Some(span) = range(ptr, out.len()) else {
            return Err(functone_plugin_sdk::SdkError::InvalidEntry);
        };
        for (target, source) in out.iter_mut().zip(&ARENA.0[span]) {
            *target = source.load(Ordering::Relaxed);
        }
        Ok(())
    }
}

fn voice_id(index: usize) -> u64 {
    u64::from(VOICE_IDS[index].load(Ordering::Relaxed))
        | (u64::from(VOICE_ID_HI[index].load(Ordering::Relaxed)) << 32)
}
fn voice_index(note_id: u64) -> Option<usize> {
    (0..MAX_VOICES).find(|index| voice_id(*index) == note_id)
}
fn clear_voices() {
    for index in 0..MAX_VOICES {
        VOICE_IDS[index].store(0, Ordering::Relaxed);
        VOICE_ID_HI[index].store(0, Ordering::Relaxed);
        VOICE_FREQUENCY[index].store(0);
        VOICE_VELOCITY[index].store(0);
        VOICE_PHASE[index].store(0);
    }
}
fn initial_phase(seed: u64, note_id: u64) -> f64 {
    let mut value = seed ^ note_id.wrapping_mul(0x9e37_79b9_7f4a_7c15);
    value ^= value >> 30;
    value = value.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    value ^= value >> 27;
    value = value.wrapping_mul(0x94d0_49bb_1331_11eb);
    value ^= value >> 31;
    (value as f64 / u64::MAX as f64) * TAU
}
fn fast_sine(phase: f64) -> f64 {
    let phase = phase % TAU;
    let quarter = core::f64::consts::FRAC_PI_2;
    let (x, sign) = if phase < quarter {
        (phase, 1.0)
    } else if phase < core::f64::consts::PI {
        (core::f64::consts::PI - phase, 1.0)
    } else if phase < 3.0 * quarter {
        (phase - core::f64::consts::PI, -1.0)
    } else {
        (TAU - phase, -1.0)
    };
    let x2 = x * x;
    sign * x * (1.0 - x2 / 6.0 + x2 * x2 / 120.0 - x2 * x2 * x2 / 5040.0)
}
fn clock() -> u64 {
    u64::from(CLOCK_LO.load(Ordering::Relaxed))
        | (u64::from(CLOCK_HI.load(Ordering::Relaxed)) << 32)
}
fn set_clock(value: u64) {
    CLOCK_LO.store(value as u32, Ordering::Relaxed);
    CLOCK_HI.store((value >> 32) as u32, Ordering::Relaxed);
}
fn memory_base() -> u32 {
    core::ptr::addr_of!(ARENA.0) as *const AtomicU8 as u32
}
fn range(ptr: u32, len: usize) -> Option<core::ops::Range<usize>> {
    let start = ptr.checked_sub(memory_base())? as usize;
    let end = start.checked_add(len)?;
    (end <= ARENA_BYTES).then_some(start..end)
}
fn read_span(ptr: u32, out: &mut [u8]) -> bool {
    let Some(span) = range(ptr, out.len()) else {
        return false;
    };
    for (target, source) in out.iter_mut().zip(&ARENA.0[span]) {
        *target = source.load(Ordering::Relaxed);
    }
    true
}
fn write_span(ptr: u32, bytes: &[u8]) -> bool {
    let Some(span) = range(ptr, bytes.len()) else {
        return false;
    };
    for (target, value) in ARENA.0[span].iter().zip(bytes) {
        target.store(*value, Ordering::Relaxed);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parameter(id: &str, value: ParameterValueOwned) -> OwnedParameter {
        OwnedParameter {
            id: id.into(),
            value,
        }
    }

    #[test]
    fn create_resolution_requires_partial_count_and_applies_optional_defaults() {
        assert!(resolve_parameters(&[]).is_none());
        let resolved =
            resolve_parameters(&[parameter("partial_count", ParameterValueOwned::I64(2))]).unwrap();
        assert_eq!(
            resolved,
            StaticParameters {
                partial_count: 2,
                brightness: 0.5,
                include_second: true,
                style: SineStyle::Bright,
            }
        );
    }

    #[test]
    fn create_resolution_accepts_exact_types_and_domain_values() {
        let resolved = resolve_parameters(&[
            parameter("partial_count", ParameterValueOwned::I64(1)),
            parameter("brightness", ParameterValueOwned::F64(1.0)),
            parameter("include_second", ParameterValueOwned::Bool(false)),
            parameter("style", ParameterValueOwned::String("warm".into())),
        ])
        .unwrap();
        assert_eq!(resolved.partial_count, 1);
        assert_eq!(resolved.brightness, 1.0);
        assert!(!resolved.include_second);
        assert_eq!(resolved.style, SineStyle::Warm);
    }

    #[test]
    fn create_resolution_rejects_wrong_type_range_unknown_and_disallowed_style() {
        for values in [
            vec![parameter("partial_count", ParameterValueOwned::I64(0))],
            vec![parameter("partial_count", ParameterValueOwned::I64(3))],
            vec![
                parameter("partial_count", ParameterValueOwned::I64(1)),
                parameter("brightness", ParameterValueOwned::F64(f64::NAN)),
            ],
            vec![
                parameter("partial_count", ParameterValueOwned::I64(1)),
                parameter("brightness", ParameterValueOwned::F64(1.01)),
            ],
            vec![
                parameter("partial_count", ParameterValueOwned::I64(1)),
                parameter("include_second", ParameterValueOwned::I64(1)),
            ],
            vec![
                parameter("partial_count", ParameterValueOwned::I64(1)),
                parameter("style", ParameterValueOwned::String("other".into())),
            ],
            vec![
                parameter("partial_count", ParameterValueOwned::I64(1)),
                parameter("unknown", ParameterValueOwned::Bool(true)),
            ],
            vec![
                parameter("partial_count", ParameterValueOwned::I64(1)),
                parameter("partial_count", ParameterValueOwned::I64(2)),
            ],
        ] {
            assert!(resolve_parameters(&values).is_none());
        }
    }
}
