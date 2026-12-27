#![no_std]
#![forbid(unsafe_code)]

//! Portable byte-level ABI definitions for external Functone WebAssembly
//! plugins. This crate does not load modules or perform file I/O.

use core::fmt;
use core::ops::Range;

/// Portable, fixed-width byte contract for the persistent Instrument ABI.
/// This is additive; the v1 types above retain their original layouts.
pub mod v2;

pub const ABI_VERSION_V1: u32 = 1;
pub const REQUEST_VERSION_V1: u32 = 1;
pub const CREATE_REQUEST_V1_BYTES: usize = 68;
pub const PROCESS_REQUEST_V1_BYTES: usize = 100;
pub const DESTROY_REQUEST_V1_BYTES: usize = 16;
pub const PARAMETER_ENTRY_V1_BYTES: usize = 24;
pub const MAX_PROCESS_BLOCK_FRAMES: u32 = 4096;
pub const MAX_CHANNELS: u32 = 2;
pub const MAX_PLUGIN_MEMORY_BYTES: usize = 64 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u32)]
pub enum ParameterValueTypeV1 {
    F64 = 1,
    I64 = 2,
    Bool = 3,
    Utf8 = 4,
}

pub fn parameter_value_type_tag(name: &str) -> Option<ParameterValueTypeV1> {
    match name {
        "f64" => Some(ParameterValueTypeV1::F64),
        "i64" => Some(ParameterValueTypeV1::I64),
        "bool" => Some(ParameterValueTypeV1::Bool),
        "string" => Some(ParameterValueTypeV1::Utf8),
        _ => None,
    }
}

/// Validate a guest-memory byte span without allowing `u32` offset addition to
/// wrap. The returned range is suitable for indexing a Host-side byte slice.
pub fn checked_memory_range(ptr: u32, len: u32, memory_bytes: u64) -> Option<Range<usize>> {
    let end = ptr.checked_add(len)?;
    if end as u64 > memory_bytes {
        return None;
    }
    Some(usize::try_from(ptr).ok()?..usize::try_from(end).ok()?)
}

/// Status values returned by `functone_process` and `functone_destroy`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u32)]
pub enum StatusV1 {
    Ok = 0,
    InvalidRequest = 1,
    Unsupported = 2,
    InvalidHandle = 3,
    InvalidBuffer = 4,
    ResourceLimit = 5,
    PluginError = 6,
}

impl StatusV1 {
    pub const fn from_raw(value: u32) -> Option<Self> {
        match value {
            0 => Some(Self::Ok),
            1 => Some(Self::InvalidRequest),
            2 => Some(Self::Unsupported),
            3 => Some(Self::InvalidHandle),
            4 => Some(Self::InvalidBuffer),
            5 => Some(Self::ResourceLimit),
            6 => Some(Self::PluginError),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VoiceContextV1 {
    pub sample_rate: u32,
    pub channel_count: u32,
    pub voice_start_frame: u64,
    pub seed: u64,
    pub frequency_hz: f64,
    pub velocity: f64,
    pub gate_frames: u64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CreateRequestV1 {
    pub context: VoiceContextV1,
    pub parameter_ptr: u32,
    pub parameter_count: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ProcessRequestV1 {
    pub handle: u32,
    pub context: VoiceContextV1,
    /// Start of this block relative to the voice's start frame.
    pub start_frame: u64,
    pub frame_count: u32,
    pub input_ptr: u32,
    pub input_len_bytes: u32,
    pub output_ptr: u32,
    pub output_len_bytes: u32,
    pub parameter_ptr: u32,
    pub parameter_count: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DestroyRequestV1 {
    pub handle: u32,
}

/// One 24-byte descriptor in a Process/Create parameter table. Values are
/// little-endian byte strings in guest memory; `value_type` is defined by the
/// Manifest parameter schema. The Host owns ID and value bytes for the call.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ParameterEntryV1 {
    pub id_ptr: u32,
    pub id_len: u32,
    pub value_type: u32,
    pub value_ptr: u32,
    pub value_len: u32,
    pub reserved: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DecodeError {
    WrongSize,
    AbiVersion,
    RequestVersion,
    RequestLength,
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}

impl CreateRequestV1 {
    pub fn encode(self) -> [u8; CREATE_REQUEST_V1_BYTES] {
        let mut out = [0; CREATE_REQUEST_V1_BYTES];
        write_header(&mut out, CREATE_REQUEST_V1_BYTES);
        write_context(&mut out[12..60], self.context);
        put_u32(&mut out[60..64], self.parameter_ptr);
        put_u32(&mut out[64..68], self.parameter_count);
        out
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, DecodeError> {
        check_header(bytes, CREATE_REQUEST_V1_BYTES)?;
        Ok(Self {
            context: read_context(&bytes[12..60]),
            parameter_ptr: get_u32(&bytes[60..64]),
            parameter_count: get_u32(&bytes[64..68]),
        })
    }
}

impl ProcessRequestV1 {
    pub fn encode(self) -> [u8; PROCESS_REQUEST_V1_BYTES] {
        let mut out = [0; PROCESS_REQUEST_V1_BYTES];
        write_header(&mut out, PROCESS_REQUEST_V1_BYTES);
        put_u32(&mut out[12..16], self.handle);
        write_context(&mut out[16..64], self.context);
        put_u64(&mut out[64..72], self.start_frame);
        put_u32(&mut out[72..76], self.frame_count);
        put_u32(&mut out[76..80], self.input_ptr);
        put_u32(&mut out[80..84], self.input_len_bytes);
        put_u32(&mut out[84..88], self.output_ptr);
        put_u32(&mut out[88..92], self.output_len_bytes);
        put_u32(&mut out[92..96], self.parameter_ptr);
        put_u32(&mut out[96..100], self.parameter_count);
        out
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, DecodeError> {
        check_header(bytes, PROCESS_REQUEST_V1_BYTES)?;
        Ok(Self {
            handle: get_u32(&bytes[12..16]),
            context: read_context(&bytes[16..64]),
            start_frame: get_u64(&bytes[64..72]),
            frame_count: get_u32(&bytes[72..76]),
            input_ptr: get_u32(&bytes[76..80]),
            input_len_bytes: get_u32(&bytes[80..84]),
            output_ptr: get_u32(&bytes[84..88]),
            output_len_bytes: get_u32(&bytes[88..92]),
            parameter_ptr: get_u32(&bytes[92..96]),
            parameter_count: get_u32(&bytes[96..100]),
        })
    }
}

impl DestroyRequestV1 {
    pub fn encode(self) -> [u8; DESTROY_REQUEST_V1_BYTES] {
        let mut out = [0; DESTROY_REQUEST_V1_BYTES];
        write_header(&mut out, DESTROY_REQUEST_V1_BYTES);
        put_u32(&mut out[12..16], self.handle);
        out
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, DecodeError> {
        check_header(bytes, DESTROY_REQUEST_V1_BYTES)?;
        Ok(Self {
            handle: get_u32(&bytes[12..16]),
        })
    }
}

impl ParameterEntryV1 {
    pub fn encode(self) -> [u8; PARAMETER_ENTRY_V1_BYTES] {
        let mut out = [0; PARAMETER_ENTRY_V1_BYTES];
        put_u32(&mut out[0..4], self.id_ptr);
        put_u32(&mut out[4..8], self.id_len);
        put_u32(&mut out[8..12], self.value_type);
        put_u32(&mut out[12..16], self.value_ptr);
        put_u32(&mut out[16..20], self.value_len);
        put_u32(&mut out[20..24], self.reserved);
        out
    }

    /// Decode one fixed-width little-endian parameter descriptor.
    pub fn decode(bytes: &[u8]) -> Result<Self, DecodeError> {
        if bytes.len() != PARAMETER_ENTRY_V1_BYTES {
            return Err(DecodeError::WrongSize);
        }
        Ok(Self {
            id_ptr: get_u32(&bytes[0..4]),
            id_len: get_u32(&bytes[4..8]),
            value_type: get_u32(&bytes[8..12]),
            value_ptr: get_u32(&bytes[12..16]),
            value_len: get_u32(&bytes[16..20]),
            reserved: get_u32(&bytes[20..24]),
        })
    }
}

fn write_header(out: &mut [u8], size: usize) {
    put_u32(&mut out[0..4], ABI_VERSION_V1);
    put_u32(&mut out[4..8], REQUEST_VERSION_V1);
    put_u32(&mut out[8..12], size as u32);
}

fn check_header(bytes: &[u8], size: usize) -> Result<(), DecodeError> {
    if bytes.len() != size {
        return Err(DecodeError::WrongSize);
    }
    if get_u32(&bytes[0..4]) != ABI_VERSION_V1 {
        return Err(DecodeError::AbiVersion);
    }
    if get_u32(&bytes[4..8]) != REQUEST_VERSION_V1 {
        return Err(DecodeError::RequestVersion);
    }
    if get_u32(&bytes[8..12]) != size as u32 {
        return Err(DecodeError::RequestLength);
    }
    Ok(())
}

fn write_context(out: &mut [u8], context: VoiceContextV1) {
    put_u32(&mut out[0..4], context.sample_rate);
    put_u32(&mut out[4..8], context.channel_count);
    put_u64(&mut out[8..16], context.voice_start_frame);
    put_u64(&mut out[16..24], context.seed);
    put_u64(&mut out[24..32], context.frequency_hz.to_bits());
    put_u64(&mut out[32..40], context.velocity.to_bits());
    put_u64(&mut out[40..48], context.gate_frames);
}

fn read_context(bytes: &[u8]) -> VoiceContextV1 {
    VoiceContextV1 {
        sample_rate: get_u32(&bytes[0..4]),
        channel_count: get_u32(&bytes[4..8]),
        voice_start_frame: get_u64(&bytes[8..16]),
        seed: get_u64(&bytes[16..24]),
        frequency_hz: f64::from_bits(get_u64(&bytes[24..32])),
        velocity: f64::from_bits(get_u64(&bytes[32..40])),
        gate_frames: get_u64(&bytes[40..48]),
    }
}

fn put_u32(out: &mut [u8], value: u32) {
    out.copy_from_slice(&value.to_le_bytes());
}
fn put_u64(out: &mut [u8], value: u64) {
    out.copy_from_slice(&value.to_le_bytes());
}
fn get_u32(bytes: &[u8]) -> u32 {
    u32::from_le_bytes(bytes.try_into().expect("fixed ABI field width"))
}
fn get_u64(bytes: &[u8]) -> u64 {
    u64::from_le_bytes(bytes.try_into().expect("fixed ABI field width"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn process_request_is_fixed_little_endian_and_round_trips() {
        let request = ProcessRequestV1 {
            handle: 7,
            context: VoiceContextV1 {
                sample_rate: 48_000,
                channel_count: 1,
                voice_start_frame: 99,
                seed: 123,
                frequency_hz: 440.5,
                velocity: 0.75,
                gate_frames: 96_000,
            },
            start_frame: 4096,
            frame_count: 3,
            input_ptr: 0,
            input_len_bytes: 0,
            output_ptr: 1024,
            output_len_bytes: 12,
            parameter_ptr: 0,
            parameter_count: 0,
        };
        let bytes = request.encode();
        assert_eq!(&bytes[0..4], &1_u32.to_le_bytes());
        assert_eq!(&bytes[8..12], &100_u32.to_le_bytes());
        assert_eq!(ProcessRequestV1::decode(&bytes).unwrap(), request);
    }

    #[test]
    fn request_versions_and_sizes_are_rejected() {
        let mut bytes = DestroyRequestV1 { handle: 1 }.encode();
        bytes[4] = 2;
        assert_eq!(
            DestroyRequestV1::decode(&bytes),
            Err(DecodeError::RequestVersion)
        );
        assert_eq!(
            DestroyRequestV1::decode(&bytes[..8]),
            Err(DecodeError::WrongSize)
        );
    }

    #[test]
    fn memory_spans_reject_overflow_and_out_of_bounds() {
        assert_eq!(checked_memory_range(16, 8, 64), Some(16..24));
        assert_eq!(checked_memory_range(u32::MAX - 3, 8, u64::MAX), None);
        assert_eq!(checked_memory_range(60, 8, 64), None);
    }
}
