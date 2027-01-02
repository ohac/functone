#![no_std]
#![forbid(unsafe_code)]

//! Portable byte-level definitions shared by the current Functone Plugin ABI.
//! This crate does not load modules or perform file I/O.

use core::ops::Range;

/// Portable, fixed-width byte contract for the persistent Instrument ABI.
pub mod v2;

/// The 24-byte Parameter descriptor used by ABI v2 Create tables.
///
/// The historical type name is retained because it identifies the established
/// wire record used by existing ABI v2 Guest binaries. Renaming it is a source
/// compatibility task; changing its byte layout is not permitted here.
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

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DecodeError {
    WrongSize,
}

/// One fixed-width little-endian ABI v2 Parameter table descriptor.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ParameterEntryV1 {
    pub id_ptr: u32,
    pub id_len: u32,
    pub value_type: u32,
    pub value_ptr: u32,
    pub value_len: u32,
    pub reserved: u32,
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

fn put_u32(out: &mut [u8], value: u32) {
    out.copy_from_slice(&value.to_le_bytes());
}

fn get_u32(bytes: &[u8]) -> u32 {
    u32::from_le_bytes(bytes.try_into().expect("fixed ABI field width"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_parameter_entry_keeps_abi_v2_wire_layout() {
        let entry = ParameterEntryV1 {
            id_ptr: 0x0102_0304,
            id_len: 5,
            value_type: 1,
            value_ptr: 0x1112_1314,
            value_len: 8,
            reserved: 0,
        };
        let bytes = entry.encode();
        assert_eq!(&bytes[0..4], &0x0102_0304_u32.to_le_bytes());
        assert_eq!(ParameterEntryV1::decode(&bytes), Ok(entry));
        assert_eq!(bytes.len(), 24);
    }

    #[test]
    fn memory_spans_reject_overflow_and_out_of_bounds() {
        assert_eq!(checked_memory_range(16, 8, 64), Some(16..24));
        assert!(checked_memory_range(u32::MAX - 3, 8, u64::MAX).is_none());
        assert!(checked_memory_range(60, 8, 64).is_none());
    }
}
