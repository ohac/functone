#![no_std]
#![forbid(unsafe_code)]

//! Portable, allocation-bounded helpers for implementing Functone ABI v1
//! source plugins. This crate does not provide a runtime or operating-system
//! services. Export shims own their guest allocator and call these helpers on
//! checked byte slices.

extern crate alloc;

use alloc::{borrow::ToOwned, collections::BTreeSet, vec::Vec};
use functone_plugin_api::{
    CreateRequestV1, DestroyRequestV1, MAX_PROCESS_BLOCK_FRAMES, ParameterEntryV1,
    ParameterValueTypeV1, ProcessRequestV1, StatusV1, VoiceContextV1, checked_memory_range,
};

pub const MAX_PARAMETERS: u32 = 64;
pub const MAX_PARAMETER_ID_BYTES: u32 = 64;
pub const MAX_PARAMETER_STRING_BYTES: u32 = 4096;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ParameterValue<'a> {
    F64(f64),
    I64(i64),
    Bool(bool),
    String(&'a str),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Parameter<'a> {
    pub id: &'a str,
    pub value: ParameterValue<'a>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ParameterValueOwned {
    F64(f64),
    I64(i64),
    Bool(bool),
    String(alloc::string::String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct OwnedParameter {
    pub id: alloc::string::String,
    pub value: ParameterValueOwned,
}

/// Safe interface for reading a guest's checked linear-memory snapshot.
pub trait GuestMemory {
    fn len(&self) -> u64;
    fn is_empty(&self) -> bool {
        self.len() == 0
    }
    fn read(&self, ptr: u32, output: &mut [u8]) -> Result<(), SdkError>;
}

pub struct SliceMemory<'a>(pub &'a [u8]);
impl GuestMemory for SliceMemory<'_> {
    fn len(&self) -> u64 {
        self.0.len() as u64
    }
    fn read(&self, ptr: u32, output: &mut [u8]) -> Result<(), SdkError> {
        let len = u32::try_from(output.len()).map_err(|_| SdkError::InvalidEntry)?;
        let range = checked_memory_range(ptr, len, self.len()).ok_or(SdkError::InvalidEntry)?;
        output.copy_from_slice(&self.0[range]);
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SdkError {
    InvalidTable,
    InvalidEntry,
    DuplicateId,
    InvalidValue,
    InvalidRequest,
    InvalidAudioBuffer,
}

/// Decode a Create request and its Host-owned static parameter values.
pub fn decode_create_request<'a>(
    memory: &'a [u8],
    request_bytes: &[u8],
) -> Result<(CreateRequestV1, Vec<Parameter<'a>>), SdkError> {
    let request = CreateRequestV1::decode(request_bytes).map_err(|_| SdkError::InvalidRequest)?;
    let parameters = decode_parameters(memory, request.parameter_ptr, request.parameter_count)?;
    Ok((request, parameters))
}

/// Decode the fixed ABI v1 Destroy request record.
pub fn decode_destroy_request(request_bytes: &[u8]) -> Result<DestroyRequestV1, SdkError> {
    DestroyRequestV1::decode(request_bytes).map_err(|_| SdkError::InvalidRequest)
}

/// Decode the static Parameter Table carried with one Process call.
pub fn decode_process_parameters<'a>(
    memory: &'a [u8],
    request: &ProcessRequestV1,
) -> Result<Vec<Parameter<'a>>, SdkError> {
    decode_parameters(memory, request.parameter_ptr, request.parameter_count)
}

impl SdkError {
    pub const fn status(self) -> StatusV1 {
        match self {
            Self::InvalidTable | Self::InvalidEntry | Self::DuplicateId | Self::InvalidValue => {
                StatusV1::InvalidRequest
            }
            Self::InvalidRequest => StatusV1::InvalidRequest,
            Self::InvalidAudioBuffer => StatusV1::InvalidBuffer,
        }
    }
}

/// Read a Host-owned ABI v1 parameter table from a guest-memory snapshot.
/// Every descriptor, UTF-8 ID, and value span is checked before indexing.
pub fn decode_parameters(
    memory: &[u8],
    table_ptr: u32,
    count: u32,
) -> Result<Vec<Parameter<'_>>, SdkError> {
    if count > MAX_PARAMETERS || (count == 0 && table_ptr != 0) {
        return Err(SdkError::InvalidTable);
    }
    if count == 0 {
        return Ok(Vec::new());
    }
    if table_ptr % 8 != 0 {
        return Err(SdkError::InvalidTable);
    }
    let table_bytes = count
        .checked_mul(functone_plugin_api::PARAMETER_ENTRY_V1_BYTES as u32)
        .ok_or(SdkError::InvalidTable)?;
    let table = checked_memory_range(table_ptr, table_bytes, memory.len() as u64)
        .ok_or(SdkError::InvalidTable)?;
    let mut result = Vec::new();
    result
        .try_reserve_exact(count as usize)
        .map_err(|_| SdkError::InvalidTable)?;
    let mut ids = BTreeSet::new();
    for bytes in memory[table].chunks_exact(functone_plugin_api::PARAMETER_ENTRY_V1_BYTES) {
        let entry = ParameterEntryV1::decode(bytes).map_err(|_| SdkError::InvalidEntry)?;
        if entry.reserved != 0
            || entry.id_len == 0
            || entry.id_len > MAX_PARAMETER_ID_BYTES
            || entry.id_ptr == 0
            || entry.value_ptr == 0
        {
            return Err(SdkError::InvalidEntry);
        }
        let id_range = checked_memory_range(entry.id_ptr, entry.id_len, memory.len() as u64)
            .ok_or(SdkError::InvalidEntry)?;
        let id = core::str::from_utf8(&memory[id_range]).map_err(|_| SdkError::InvalidEntry)?;
        if !valid_id(id) || !ids.insert(id) {
            return Err(SdkError::DuplicateId);
        }
        let tag = match entry.value_type {
            1 => ParameterValueTypeV1::F64,
            2 => ParameterValueTypeV1::I64,
            3 => ParameterValueTypeV1::Bool,
            4 => ParameterValueTypeV1::Utf8,
            _ => return Err(SdkError::InvalidValue),
        };
        let alignment = match tag {
            ParameterValueTypeV1::F64 | ParameterValueTypeV1::I64 => 8,
            ParameterValueTypeV1::Bool | ParameterValueTypeV1::Utf8 => 1,
        };
        if entry.value_ptr % alignment != 0 {
            return Err(SdkError::InvalidEntry);
        }
        let value_range =
            checked_memory_range(entry.value_ptr, entry.value_len, memory.len() as u64)
                .ok_or(SdkError::InvalidEntry)?;
        let bytes = &memory[value_range];
        let value = match tag {
            ParameterValueTypeV1::F64 if bytes.len() == 8 => {
                let value =
                    f64::from_le_bytes(bytes.try_into().map_err(|_| SdkError::InvalidValue)?);
                if !value.is_finite() {
                    return Err(SdkError::InvalidValue);
                }
                ParameterValue::F64(value)
            }
            ParameterValueTypeV1::I64 if bytes.len() == 8 => ParameterValue::I64(
                i64::from_le_bytes(bytes.try_into().map_err(|_| SdkError::InvalidValue)?),
            ),
            ParameterValueTypeV1::Bool if bytes.len() == 1 => match bytes[0] {
                0 => ParameterValue::Bool(false),
                1 => ParameterValue::Bool(true),
                _ => return Err(SdkError::InvalidValue),
            },
            ParameterValueTypeV1::Utf8 if bytes.len() <= MAX_PARAMETER_STRING_BYTES as usize => {
                ParameterValue::String(
                    core::str::from_utf8(bytes).map_err(|_| SdkError::InvalidValue)?,
                )
            }
            _ => return Err(SdkError::InvalidValue),
        };
        result.push(Parameter { id, value });
    }
    Ok(result)
}

/// Decode a parameter table through a safe memory reader. Returned values own
/// their bytes, so a guest can release the Host table immediately after the
/// ABI call completes.
pub fn decode_parameters_from(
    memory: &impl GuestMemory,
    table_ptr: u32,
    count: u32,
) -> Result<Vec<OwnedParameter>, SdkError> {
    if count > MAX_PARAMETERS || (count == 0 && table_ptr != 0) {
        return Err(SdkError::InvalidTable);
    }
    if count == 0 {
        return Ok(Vec::new());
    }
    if table_ptr % 8 != 0 {
        return Err(SdkError::InvalidTable);
    }
    let table_len = count
        .checked_mul(functone_plugin_api::PARAMETER_ENTRY_V1_BYTES as u32)
        .ok_or(SdkError::InvalidTable)?;
    checked_memory_range(table_ptr, table_len, memory.len()).ok_or(SdkError::InvalidTable)?;
    let mut output = Vec::new();
    output
        .try_reserve_exact(count as usize)
        .map_err(|_| SdkError::InvalidTable)?;
    let mut ids = BTreeSet::new();
    for index in 0..count {
        let offset = index
            .checked_mul(functone_plugin_api::PARAMETER_ENTRY_V1_BYTES as u32)
            .and_then(|offset| table_ptr.checked_add(offset))
            .ok_or(SdkError::InvalidTable)?;
        let mut descriptor = [0_u8; functone_plugin_api::PARAMETER_ENTRY_V1_BYTES];
        memory.read(offset, &mut descriptor)?;
        let entry = ParameterEntryV1::decode(&descriptor).map_err(|_| SdkError::InvalidEntry)?;
        if entry.reserved != 0
            || entry.id_len == 0
            || entry.id_len > MAX_PARAMETER_ID_BYTES
            || entry.id_ptr == 0
            || entry.value_ptr == 0
        {
            return Err(SdkError::InvalidEntry);
        }
        let mut id_bytes = Vec::new();
        id_bytes
            .try_reserve_exact(entry.id_len as usize)
            .map_err(|_| SdkError::InvalidEntry)?;
        id_bytes.resize(entry.id_len as usize, 0);
        memory.read(entry.id_ptr, &mut id_bytes)?;
        let id = core::str::from_utf8(&id_bytes).map_err(|_| SdkError::InvalidEntry)?;
        if !valid_id(id) || !ids.insert(id.to_owned()) {
            return Err(SdkError::DuplicateId);
        }
        let tag = match entry.value_type {
            1 => ParameterValueTypeV1::F64,
            2 => ParameterValueTypeV1::I64,
            3 => ParameterValueTypeV1::Bool,
            4 => ParameterValueTypeV1::Utf8,
            _ => return Err(SdkError::InvalidValue),
        };
        let alignment = match tag {
            ParameterValueTypeV1::F64 | ParameterValueTypeV1::I64 => 8,
            ParameterValueTypeV1::Bool | ParameterValueTypeV1::Utf8 => 1,
        };
        if entry.value_ptr % alignment != 0
            || (tag == ParameterValueTypeV1::F64 && entry.value_len != 8)
            || (tag == ParameterValueTypeV1::I64 && entry.value_len != 8)
            || (tag == ParameterValueTypeV1::Bool && entry.value_len != 1)
            || (tag == ParameterValueTypeV1::Utf8 && entry.value_len > MAX_PARAMETER_STRING_BYTES)
        {
            return Err(SdkError::InvalidEntry);
        }
        let mut value_bytes = Vec::new();
        value_bytes
            .try_reserve_exact(entry.value_len as usize)
            .map_err(|_| SdkError::InvalidEntry)?;
        value_bytes.resize(entry.value_len as usize, 0);
        memory.read(entry.value_ptr, &mut value_bytes)?;
        let value = match tag {
            ParameterValueTypeV1::F64 => {
                let value = f64::from_le_bytes(
                    value_bytes
                        .as_slice()
                        .try_into()
                        .map_err(|_| SdkError::InvalidValue)?,
                );
                if !value.is_finite() {
                    return Err(SdkError::InvalidValue);
                }
                ParameterValueOwned::F64(value)
            }
            ParameterValueTypeV1::I64 => ParameterValueOwned::I64(i64::from_le_bytes(
                value_bytes
                    .as_slice()
                    .try_into()
                    .map_err(|_| SdkError::InvalidValue)?,
            )),
            ParameterValueTypeV1::Bool => match value_bytes[0] {
                0 => ParameterValueOwned::Bool(false),
                1 => ParameterValueOwned::Bool(true),
                _ => return Err(SdkError::InvalidValue),
            },
            ParameterValueTypeV1::Utf8 => ParameterValueOwned::String(
                core::str::from_utf8(&value_bytes)
                    .map_err(|_| SdkError::InvalidValue)?
                    .to_owned(),
            ),
        };
        output.push(OwnedParameter {
            id: id.to_owned(),
            value,
        });
    }
    Ok(output)
}

/// Decode a Process request and validate its bounded planar Q4.28 buffers.
pub fn decode_process_request(
    memory: &[u8],
    request_bytes: &[u8],
) -> Result<(ProcessRequestV1, Vec<i32>), SdkError> {
    let request = ProcessRequestV1::decode(request_bytes).map_err(|_| SdkError::InvalidRequest)?;
    if request.frame_count == 0 || request.frame_count > MAX_PROCESS_BLOCK_FRAMES {
        return Err(SdkError::InvalidRequest);
    }
    if request.input_len_bytes != 0 {
        return Err(SdkError::InvalidAudioBuffer);
    }
    let expected = request
        .frame_count
        .checked_mul(4)
        .ok_or(SdkError::InvalidAudioBuffer)?;
    if request.output_len_bytes != expected || request.output_ptr % 4 != 0 {
        return Err(SdkError::InvalidAudioBuffer);
    }
    let range = checked_memory_range(request.output_ptr, expected, memory.len() as u64)
        .ok_or(SdkError::InvalidAudioBuffer)?;
    // This view is copied into a caller-owned sample buffer; no alignment cast
    // is used, so guest-memory byte alignment does not become Rust alignment.
    let bytes = &memory[range];
    let mut samples = Vec::new();
    samples
        .try_reserve_exact(request.frame_count as usize)
        .map_err(|_| SdkError::InvalidAudioBuffer)?;
    for chunk in bytes.chunks_exact(4) {
        samples.push(i32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]));
    }
    Ok((request, samples))
}

/// Write planar Q4.28 samples at a validated guest-memory offset.
pub fn write_q4_28(memory: &mut [u8], ptr: u32, samples: &[i32]) -> Result<(), SdkError> {
    let byte_len = samples
        .len()
        .checked_mul(4)
        .and_then(|len| u32::try_from(len).ok())
        .ok_or(SdkError::InvalidAudioBuffer)?;
    let range = checked_memory_range(ptr, byte_len, memory.len() as u64)
        .ok_or(SdkError::InvalidAudioBuffer)?;
    for (chunk, sample) in memory[range].chunks_exact_mut(4).zip(samples) {
        chunk.copy_from_slice(&sample.to_le_bytes());
    }
    Ok(())
}

/// Convert a finite linear sample to signed Q4.28 using ties-to-even and
/// saturation at the representable i32 endpoints.
pub fn quantize_q4_28(value: f64) -> Result<i32, SdkError> {
    if !value.is_finite() {
        return Err(SdkError::InvalidValue);
    }
    let scaled = value * 268_435_456.0;
    if scaled <= i32::MIN as f64 {
        return Ok(i32::MIN);
    }
    if scaled >= i32::MAX as f64 {
        return Ok(i32::MAX);
    }
    let scaled = round_ties_even(scaled);
    Ok(scaled.clamp(i32::MIN as f64, i32::MAX as f64) as i32)
}

fn round_ties_even(value: f64) -> f64 {
    // The caller clamps the scaled value to the i32 range before reaching
    // this helper, so a truncating integer cast is exact and bounded here.
    let truncated = value as i64;
    let fraction = value - truncated as f64;
    if fraction.abs() < 0.5 {
        truncated as f64
    } else if fraction.abs() > 0.5 {
        (truncated + fraction.signum() as i64) as f64
    } else if truncated & 1 == 0 {
        truncated as f64
    } else {
        (truncated + fraction.signum() as i64) as f64
    }
}

/// Implement this trait for a Source's per-Instance state.
///
/// The Host sends the same resolved static parameter values at Create and on
/// every Process call. Parameter automation is not available in ABI v1.
pub trait SourcePlugin {
    type State;

    fn create(
        context: VoiceContextV1,
        parameters: &[Parameter<'_>],
    ) -> Result<Self::State, StatusV1>;

    fn process(
        state: &mut Self::State,
        context: VoiceContextV1,
        start_frame: u64,
        parameters: &[Parameter<'_>],
        output: &mut [i32],
    ) -> Result<(), StatusV1>;

    fn destroy(_state: Self::State) -> Result<(), StatusV1> {
        Ok(())
    }
}

fn valid_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= MAX_PARAMETER_ID_BYTES as usize
        && value.bytes().enumerate().all(|(index, byte)| {
            byte.is_ascii_lowercase()
                || byte.is_ascii_digit()
                || (index > 0 && matches!(byte, b'.' | b'_' | b'-'))
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;
    use functone_plugin_api::{PARAMETER_ENTRY_V1_BYTES, ParameterEntryV1};

    #[test]
    fn parameter_table_checks_alignment_spans_types_and_utf8() {
        let mut memory = vec![0_u8; 256];
        memory[64..88].copy_from_slice(
            &ParameterEntryV1 {
                id_ptr: 120,
                id_len: 3,
                value_type: 1,
                value_ptr: 128,
                value_len: 8,
                reserved: 0,
            }
            .encode(),
        );
        memory[120..123].copy_from_slice(b"mix");
        memory[128..136].copy_from_slice(&0.75_f64.to_le_bytes());
        let values = decode_parameters(&memory, 64, 1).unwrap();
        assert_eq!(values[0].id, "mix");
        assert_eq!(values[0].value, ParameterValue::F64(0.75));
        assert_eq!(
            decode_parameters(&memory, 65, 1),
            Err(SdkError::InvalidTable)
        );
        assert_eq!(PARAMETER_ENTRY_V1_BYTES, 24);
    }

    #[test]
    fn parameter_table_decodes_every_v1_value_type_and_rejects_duplicate_ids() {
        let mut memory = vec![0_u8; 512];
        let entries = [
            ("gain", 1, 320, 8, 160),
            ("count", 2, 328, 8, 168),
            ("enabled", 3, 336, 1, 176),
            ("mode", 4, 337, 4, 184),
        ];
        for (index, (id, kind, value_ptr, value_len, id_ptr)) in entries.into_iter().enumerate() {
            let descriptor = ParameterEntryV1 {
                id_ptr,
                id_len: id.len() as u32,
                value_type: kind,
                value_ptr,
                value_len,
                reserved: 0,
            };
            let start = 64 + index * PARAMETER_ENTRY_V1_BYTES;
            memory[start..start + PARAMETER_ENTRY_V1_BYTES].copy_from_slice(&descriptor.encode());
            memory[id_ptr as usize..id_ptr as usize + id.len()].copy_from_slice(id.as_bytes());
        }
        memory[320..328].copy_from_slice(&0.25_f64.to_le_bytes());
        memory[328..336].copy_from_slice(&7_i64.to_le_bytes());
        memory[336] = 1;
        memory[337..341].copy_from_slice(b"warm");
        let values = decode_parameters(&memory, 64, 4).unwrap();
        assert_eq!(values[0].value, ParameterValue::F64(0.25));
        assert_eq!(values[1].value, ParameterValue::I64(7));
        assert_eq!(values[2].value, ParameterValue::Bool(true));
        assert_eq!(values[3].value, ParameterValue::String("warm"));

        let mut duplicate = memory;
        let second = 64 + PARAMETER_ENTRY_V1_BYTES;
        duplicate[second..second + 4].copy_from_slice(&160_u32.to_le_bytes());
        assert_eq!(
            decode_parameters(&duplicate, 64, 4),
            Err(SdkError::DuplicateId)
        );
    }

    #[test]
    fn q4_28_quantization_uses_ties_to_even_and_saturation() {
        assert_eq!(quantize_q4_28(0.5 / 268_435_456.0), Ok(0));
        assert_eq!(quantize_q4_28(1.5 / 268_435_456.0), Ok(2));
        assert_eq!(quantize_q4_28(-1.5 / 268_435_456.0), Ok(-2));
        assert_eq!(quantize_q4_28(f64::INFINITY), Err(SdkError::InvalidValue));
        assert_eq!(quantize_q4_28(100.0), Ok(i32::MAX));
    }

    #[test]
    fn destroy_request_uses_the_shared_abi_record() {
        let bytes = DestroyRequestV1 { handle: 42 }.encode();
        assert_eq!(decode_destroy_request(&bytes).unwrap().handle, 42);
        assert_eq!(
            decode_destroy_request(&bytes[..8]),
            Err(SdkError::InvalidRequest)
        );
    }
}
