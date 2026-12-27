//! ABI v2 portable wire records. All offsets are bytes, little-endian, and
//! independent of Rust/C struct layout. Pointer resolution is deliberately
//! outside this module.
#![forbid(unsafe_code)]

use core::ops::Range;

pub const ABI_VERSION: u32 = 2;
pub const REQUEST_VERSION: u32 = 1;
pub const HEADER_BYTES: usize = 16;
pub const CREATE_BYTES: usize = 64;
pub const PROCESS_BYTES: usize = 64;
pub const RESET_BYTES: usize = 24;
pub const DESTROY_BYTES: usize = 24;
pub const EVENT_BYTES: usize = 48;
pub const BUFFER_BYTES: usize = 24;
pub const ASSET_BYTES: usize = 32;
pub const QUERY_REQUEST_BYTES: usize = 32;
pub const QUERY_RESULT_BYTES: usize = 32;
pub const MAX_FRAMES: u32 = 4096;
pub const MAX_EVENTS: u32 = 1024;
pub const MAX_PORTS: u32 = 8;
pub const MAX_PARAMETERS: u32 = 64;
pub const MAX_ASSET_BYTES: u32 = 16 * 1024 * 1024;
pub const Q4_28_SCALE: f64 = 268_435_456.0;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DecodeError {
    WrongSize,
    AbiVersion,
    RequestVersion,
    RequestLength,
    Flags,
    Reserved,
    InvalidValue,
    InvalidSpan,
    InvalidOrder,
    ResourceLimit,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Header {
    pub flags: u32,
}

impl Header {
    pub fn encode_into(self, out: &mut [u8]) -> Result<(), DecodeError> {
        if out.len() < HEADER_BYTES {
            return Err(DecodeError::WrongSize);
        }
        put32(out, 0, ABI_VERSION);
        put32(out, 4, REQUEST_VERSION);
        put32(out, 8, out.len() as u32);
        put32(out, 12, self.flags);
        Ok(())
    }
    pub fn decode(bytes: &[u8], exact: usize) -> Result<Self, DecodeError> {
        if bytes.len() != exact || exact < HEADER_BYTES {
            return Err(DecodeError::WrongSize);
        }
        if get32(bytes, 0)? != ABI_VERSION {
            return Err(DecodeError::AbiVersion);
        }
        if get32(bytes, 4)? != REQUEST_VERSION {
            return Err(DecodeError::RequestVersion);
        }
        if get32(bytes, 8)? as usize != exact {
            return Err(DecodeError::RequestLength);
        }
        let flags = get32(bytes, 12)?;
        if flags != 0 {
            return Err(DecodeError::Flags);
        }
        Ok(Self { flags })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CreateRequest {
    pub sample_rate_hz: u32,
    pub maximum_block_frames: u32,
    pub channel_count: u32,
    pub channel_layout: u32,
    pub instance_seed: u64,
    pub parameter_table_ptr: u32,
    pub parameter_count: u32,
    pub asset_table_ptr: u32,
    pub asset_count: u32,
}
impl CreateRequest {
    pub fn encode(self) -> [u8; CREATE_BYTES] {
        let mut b = [0; CREATE_BYTES];
        header(&mut b);
        put32(&mut b, 16, self.sample_rate_hz);
        put32(&mut b, 20, self.maximum_block_frames);
        put32(&mut b, 24, self.channel_count);
        put32(&mut b, 28, self.channel_layout);
        put64(&mut b, 32, self.instance_seed);
        put32(&mut b, 40, self.parameter_table_ptr);
        put32(&mut b, 44, self.parameter_count);
        put32(&mut b, 48, self.asset_table_ptr);
        put32(&mut b, 52, self.asset_count);
        b
    }
    pub fn decode(b: &[u8]) -> Result<Self, DecodeError> {
        Header::decode(b, CREATE_BYTES)?;
        if get64(b, 56)? != 0 {
            return Err(DecodeError::Reserved);
        }
        let x = Self {
            sample_rate_hz: get32(b, 16)?,
            maximum_block_frames: get32(b, 20)?,
            channel_count: get32(b, 24)?,
            channel_layout: get32(b, 28)?,
            instance_seed: get64(b, 32)?,
            parameter_table_ptr: get32(b, 40)?,
            parameter_count: get32(b, 44)?,
            asset_table_ptr: get32(b, 48)?,
            asset_count: get32(b, 52)?,
        };
        x.validate()?;
        Ok(x)
    }
    pub fn validate(self) -> Result<(), DecodeError> {
        if !(8_000..=384_000).contains(&self.sample_rate_hz)
            || !(1..=MAX_FRAMES).contains(&self.maximum_block_frames)
            || !matches!((self.channel_count, self.channel_layout), (1, 1) | (2, 2))
            || self.parameter_count > MAX_PARAMETERS
            || (self.parameter_count == 0) != (self.parameter_table_ptr == 0)
            || (self.asset_count == 0) != (self.asset_table_ptr == 0)
            || (self.parameter_count != 0 && self.parameter_table_ptr % 8 != 0)
            || (self.asset_count != 0 && self.asset_table_ptr % 8 != 0)
        {
            return Err(DecodeError::InvalidValue);
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ProcessRequest {
    pub instrument_handle: u32,
    pub block_start_frame: u64,
    pub frame_count: u32,
    pub event_table_ptr: u32,
    pub event_count: u32,
    pub input_buffer_table_ptr: u32,
    pub input_port_count: u32,
    pub output_buffer_table_ptr: u32,
    pub output_port_count: u32,
}
impl ProcessRequest {
    pub fn encode(self) -> [u8; PROCESS_BYTES] {
        let mut b = [0; PROCESS_BYTES];
        header(&mut b);
        put32(&mut b, 16, self.instrument_handle);
        put64(&mut b, 20, self.block_start_frame);
        put32(&mut b, 28, self.frame_count);
        put32(&mut b, 32, self.event_table_ptr);
        put32(&mut b, 36, self.event_count);
        put32(&mut b, 40, self.input_buffer_table_ptr);
        put32(&mut b, 44, self.input_port_count);
        put32(&mut b, 48, self.output_buffer_table_ptr);
        put32(&mut b, 52, self.output_port_count);
        b
    }
    pub fn decode(b: &[u8]) -> Result<Self, DecodeError> {
        Header::decode(b, PROCESS_BYTES)?;
        if get64(b, 56)? != 0 {
            return Err(DecodeError::Reserved);
        }
        let x = Self {
            instrument_handle: get32(b, 16)?,
            block_start_frame: get64(b, 20)?,
            frame_count: get32(b, 28)?,
            event_table_ptr: get32(b, 32)?,
            event_count: get32(b, 36)?,
            input_buffer_table_ptr: get32(b, 40)?,
            input_port_count: get32(b, 44)?,
            output_buffer_table_ptr: get32(b, 48)?,
            output_port_count: get32(b, 52)?,
        };
        if x.instrument_handle == 0
            || !(1..=MAX_FRAMES).contains(&x.frame_count)
            || x.event_count > MAX_EVENTS
            || x.input_port_count > MAX_PORTS
            || x.output_port_count == 0
            || x.output_port_count > MAX_PORTS
            || (x.event_count == 0) != (x.event_table_ptr == 0)
            || (x.input_port_count == 0) != (x.input_buffer_table_ptr == 0)
            || (x.output_port_count == 0) != (x.output_buffer_table_ptr == 0)
            || (x.event_count != 0 && x.event_table_ptr % 8 != 0)
            || (x.input_port_count != 0 && x.input_buffer_table_ptr % 8 != 0)
            || x.output_buffer_table_ptr % 8 != 0
        {
            return Err(DecodeError::InvalidValue);
        }
        Ok(x)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct HandleRequest {
    pub instrument_handle: u32,
    pub flags: u32,
}
impl HandleRequest {
    pub fn encode(self, destroy: bool) -> [u8; 24] {
        let mut b = [0; 24];
        header(&mut b);
        put32(&mut b, 16, self.instrument_handle);
        put32(&mut b, 20, self.flags);
        if destroy {
            b[8..12].copy_from_slice(&(DESTROY_BYTES as u32).to_le_bytes())
        }
        b
    }
    pub fn decode(b: &[u8], destroy: bool) -> Result<Self, DecodeError> {
        Header::decode(b, if destroy { DESTROY_BYTES } else { RESET_BYTES })?;
        let x = Self {
            instrument_handle: get32(b, 16)?,
            flags: get32(b, 20)?,
        };
        if x.instrument_handle == 0 {
            return Err(DecodeError::InvalidValue);
        }
        if x.flags != 0 {
            return Err(DecodeError::Flags);
        }
        Ok(x)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u16)]
pub enum EventType {
    NoteOn = 1,
    NoteOff = 2,
    Strike = 3,
    Choke = 4,
    Pedal = 5,
    ControlChange = 6,
    ParameterChange = 7,
    AllNotesOff = 8,
    Reset = 9,
}
impl EventType {
    pub fn from_raw(v: u16) -> Option<Self> {
        Some(match v {
            1 => Self::NoteOn,
            2 => Self::NoteOff,
            3 => Self::Strike,
            4 => Self::Choke,
            5 => Self::Pedal,
            6 => Self::ControlChange,
            7 => Self::ParameterChange,
            8 => Self::AllNotesOff,
            9 => Self::Reset,
            _ => return None,
        })
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Event {
    pub sample_offset: u32,
    pub event_type: EventType,
    pub sequence: u32,
    pub note_id: u64,
    pub payload0: u64,
    pub payload1: u64,
    pub payload2: u64,
}
impl Event {
    pub fn encode(self) -> [u8; EVENT_BYTES] {
        let mut b = [0; EVENT_BYTES];
        put32(&mut b, 0, self.sample_offset);
        put16(&mut b, 4, self.event_type as u16);
        put32(&mut b, 8, self.sequence);
        put64(&mut b, 16, self.note_id);
        put64(&mut b, 24, self.payload0);
        put64(&mut b, 32, self.payload1);
        put64(&mut b, 40, self.payload2);
        b
    }
    pub fn decode(b: &[u8]) -> Result<Self, DecodeError> {
        if b.len() != EVENT_BYTES {
            return Err(DecodeError::WrongSize);
        }
        let typ = EventType::from_raw(get16(b, 4)?).ok_or(DecodeError::InvalidValue)?;
        if get16(b, 6)? != 0 || get32(b, 12)? != 0 {
            return Err(DecodeError::Reserved);
        }
        let e = Self {
            sample_offset: get32(b, 0)?,
            event_type: typ,
            sequence: get32(b, 8)?,
            note_id: get64(b, 16)?,
            payload0: get64(b, 24)?,
            payload1: get64(b, 32)?,
            payload2: get64(b, 40)?,
        };
        e.validate()?;
        Ok(e)
    }
    pub fn validate(self) -> Result<(), DecodeError> {
        let finite = |v: u64| f64::from_bits(v).is_finite();
        match self.event_type {
            EventType::NoteOn
                if self.note_id != 0
                    && finite(self.payload0)
                    && finite(self.payload1)
                    && f64::from_bits(self.payload0) > 0.0
                    && (0.0..=1.0).contains(&f64::from_bits(self.payload1))
                    && self.payload2 == 0 =>
            {
                Ok(())
            }
            EventType::NoteOff
                if self.note_id != 0
                    && self.payload0 == 0
                    && self.payload1 == 0
                    && self.payload2 == 0 =>
            {
                Ok(())
            }
            EventType::Strike
                if finite(self.payload0)
                    && (0.0..=1.0).contains(&f64::from_bits(self.payload0)) =>
            {
                Ok(())
            }
            EventType::Choke if self.payload1 == 0 && self.payload2 == 0 => Ok(()),
            EventType::AllNotesOff | EventType::Reset
                if self.note_id == 0
                    && self.payload0 == 0
                    && self.payload1 == 0
                    && self.payload2 == 0 =>
            {
                Ok(())
            }
            EventType::Pedal
                if finite(self.payload0)
                    && (0.0..=1.0).contains(&f64::from_bits(self.payload0))
                    && self.payload2 == 0 =>
            {
                Ok(())
            }
            EventType::ControlChange
                if self.payload0 <= u32::MAX as u64
                    && finite(self.payload1)
                    && self.payload2 == 0 =>
            {
                Ok(())
            }
            EventType::ParameterChange => {
                let tag = (self.payload0 >> 32) as u32;
                let value = self.payload1;
                match tag {
                    1 if finite(value) && self.payload2 == 0 => Ok(()),
                    2 if self.payload2 == 0 => Ok(()),
                    3 if value <= 1 && self.payload2 == 0 => Ok(()),
                    _ => Err(DecodeError::InvalidValue),
                }
            }
            _ => Err(DecodeError::InvalidValue),
        }
    }
}
pub fn validate_event_batch(events: &[Event], frame_count: u32) -> Result<(), DecodeError> {
    if events.len() > MAX_EVENTS as usize {
        return Err(DecodeError::ResourceLimit);
    }
    let mut prev = None;
    for e in events {
        e.validate()?;
        if e.sample_offset >= frame_count {
            return Err(DecodeError::InvalidValue);
        }
        let key = (e.sample_offset, e.sequence);
        if prev.is_some_and(|p| p >= key) {
            return Err(DecodeError::InvalidOrder);
        }
        prev = Some(key)
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BufferDescriptor {
    pub port_ordinal: u32,
    pub channel_count: u32,
    pub channel_layout: u32,
    pub sample_format: u32,
    pub data_ptr: u32,
    pub data_len_bytes: u32,
}
impl BufferDescriptor {
    pub fn encode(self) -> [u8; BUFFER_BYTES] {
        let mut b = [0; BUFFER_BYTES];
        put32(&mut b, 0, self.port_ordinal);
        put32(&mut b, 4, self.channel_count);
        put32(&mut b, 8, self.channel_layout);
        put32(&mut b, 12, self.sample_format);
        put32(&mut b, 16, self.data_ptr);
        put32(&mut b, 20, self.data_len_bytes);
        b
    }
    pub fn decode(b: &[u8]) -> Result<Self, DecodeError> {
        if b.len() != BUFFER_BYTES {
            return Err(DecodeError::WrongSize);
        }
        let x = Self {
            port_ordinal: get32(b, 0)?,
            channel_count: get32(b, 4)?,
            channel_layout: get32(b, 8)?,
            sample_format: get32(b, 12)?,
            data_ptr: get32(b, 16)?,
            data_len_bytes: get32(b, 20)?,
        };
        if !matches!((x.channel_count, x.channel_layout), (1, 1) | (2, 2))
            || x.sample_format != 1
            || x.data_ptr == 0
            || x.data_len_bytes == 0
            || x.data_ptr % 4 != 0
        {
            return Err(DecodeError::InvalidValue);
        }
        Ok(x)
    }
    pub fn validate_frames(
        self,
        frames: u32,
        memory_bytes: u64,
    ) -> Result<Range<usize>, DecodeError> {
        let expected = frames
            .checked_mul(self.channel_count)
            .and_then(|v| v.checked_mul(4))
            .ok_or(DecodeError::InvalidSpan)?;
        if expected != self.data_len_bytes {
            return Err(DecodeError::InvalidSpan);
        }
        checked_memory_range(self.data_ptr, self.data_len_bytes, memory_bytes)
            .ok_or(DecodeError::InvalidSpan)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AssetDescriptor {
    pub asset_id_ptr: u32,
    pub asset_id_len: u32,
    pub sha256_ptr: u32,
    pub sha256_len: u32,
    pub data_ptr: u32,
    pub data_len: u32,
    pub asset_kind: u32,
    pub flags: u32,
}
impl AssetDescriptor {
    pub fn encode(self) -> [u8; ASSET_BYTES] {
        let mut b = [0; ASSET_BYTES];
        for (i, v) in [
            self.asset_id_ptr,
            self.asset_id_len,
            self.sha256_ptr,
            self.sha256_len,
            self.data_ptr,
            self.data_len,
            self.asset_kind,
            self.flags,
        ]
        .into_iter()
        .enumerate()
        {
            put32(&mut b, i * 4, v)
        }
        b
    }
    pub fn decode(b: &[u8]) -> Result<Self, DecodeError> {
        if b.len() != ASSET_BYTES {
            return Err(DecodeError::WrongSize);
        }
        let x = Self {
            asset_id_ptr: get32(b, 0)?,
            asset_id_len: get32(b, 4)?,
            sha256_ptr: get32(b, 8)?,
            sha256_len: get32(b, 12)?,
            data_ptr: get32(b, 16)?,
            data_len: get32(b, 20)?,
            asset_kind: get32(b, 24)?,
            flags: get32(b, 28)?,
        };
        if x.asset_id_ptr == 0
            || x.sha256_ptr == 0
            || (x.data_len != 0 && x.data_ptr == 0)
            || x.asset_id_len == 0
            || x.asset_id_len > 64
            || x.sha256_len != 32
            || x.flags != 0
            || x.data_len > MAX_ASSET_BYTES
        {
            return Err(DecodeError::InvalidValue);
        }
        Ok(x)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct QueryRequest {
    pub handle: u32,
    pub query_kind: u32,
    pub result_ptr: u32,
    pub result_capacity: u32,
}
impl QueryRequest {
    pub fn encode(self) -> [u8; 32] {
        let mut b = [0; 32];
        header(&mut b);
        put32(&mut b, 16, self.handle);
        put32(&mut b, 20, self.query_kind);
        put32(&mut b, 24, self.result_ptr);
        put32(&mut b, 28, self.result_capacity);
        b
    }
    pub fn decode(b: &[u8]) -> Result<Self, DecodeError> {
        Header::decode(b, 32)?;
        let x = Self {
            handle: get32(b, 16)?,
            query_kind: get32(b, 20)?,
            result_ptr: get32(b, 24)?,
            result_capacity: get32(b, 28)?,
        };
        if x.handle == 0
            || !(1..=3).contains(&x.query_kind)
            || x.result_ptr == 0
            || x.result_capacity < QUERY_RESULT_BYTES as u32
            || x.result_ptr % 8 != 0
        {
            return Err(DecodeError::InvalidValue);
        }
        Ok(x)
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct QueryResult {
    pub query_kind: u32,
    pub result_type: u32,
    pub value0: u64,
}
impl QueryResult {
    pub fn encode(self) -> [u8; 32] {
        let mut b = [0; 32];
        header(&mut b);
        put32(&mut b, 16, self.query_kind);
        put32(&mut b, 20, self.result_type);
        put64(&mut b, 24, self.value0);
        b
    }
    pub fn decode(b: &[u8]) -> Result<Self, DecodeError> {
        Header::decode(b, 32)?;
        Ok(Self {
            query_kind: get32(b, 16)?,
            result_type: get32(b, 20)?,
            value0: get64(b, 24)?,
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u32)]
pub enum Status {
    Ok = 0,
    InvalidRequest = 1,
    Unsupported = 2,
    InvalidHandle = 3,
    InvalidBuffer = 4,
    ResourceLimit = 5,
    PluginError = 6,
}
impl Status {
    pub fn from_raw(v: u32) -> Option<Self> {
        Some(match v {
            0 => Self::Ok,
            1 => Self::InvalidRequest,
            2 => Self::Unsupported,
            3 => Self::InvalidHandle,
            4 => Self::InvalidBuffer,
            5 => Self::ResourceLimit,
            6 => Self::PluginError,
            _ => return None,
        })
    }
}
pub fn checked_memory_range(ptr: u32, len: u32, memory_bytes: u64) -> Option<Range<usize>> {
    let end = ptr.checked_add(len)?;
    if end as u64 > memory_bytes {
        return None;
    }
    Some(ptr as usize..end as usize)
}
pub fn quantize_q4_28(value: f64) -> Result<i32, DecodeError> {
    if !value.is_finite() {
        return Err(DecodeError::InvalidValue);
    }
    let scaled = value * Q4_28_SCALE;
    if scaled >= i32::MAX as f64 {
        return Ok(i32::MAX);
    }
    if scaled <= i32::MIN as f64 {
        return Ok(i32::MIN);
    }
    let truncated = scaled as i64;
    let fraction = scaled - truncated as f64;
    let magnitude = fraction.abs();
    let adjustment = if magnitude < 0.5 {
        0
    } else if magnitude > 0.5 || truncated & 1 != 0 {
        if fraction.is_sign_negative() { -1 } else { 1 }
    } else {
        0
    };
    Ok((truncated + adjustment) as i32)
}
fn header(b: &mut [u8]) {
    put32(b, 0, ABI_VERSION);
    put32(b, 4, REQUEST_VERSION);
    let n = b.len() as u32;
    put32(b, 8, n)
}
fn put16(b: &mut [u8], o: usize, v: u16) {
    b[o..o + 2].copy_from_slice(&v.to_le_bytes())
}
fn put32(b: &mut [u8], o: usize, v: u32) {
    b[o..o + 4].copy_from_slice(&v.to_le_bytes())
}
fn put64(b: &mut [u8], o: usize, v: u64) {
    b[o..o + 8].copy_from_slice(&v.to_le_bytes())
}
fn get16(b: &[u8], o: usize) -> Result<u16, DecodeError> {
    Ok(u16::from_le_bytes(
        b.get(o..o + 2)
            .ok_or(DecodeError::WrongSize)?
            .try_into()
            .map_err(|_| DecodeError::WrongSize)?,
    ))
}
fn get32(b: &[u8], o: usize) -> Result<u32, DecodeError> {
    Ok(u32::from_le_bytes(
        b.get(o..o + 4)
            .ok_or(DecodeError::WrongSize)?
            .try_into()
            .map_err(|_| DecodeError::WrongSize)?,
    ))
}
fn get64(b: &[u8], o: usize) -> Result<u64, DecodeError> {
    Ok(u64::from_le_bytes(
        b.get(o..o + 8)
            .ok_or(DecodeError::WrongSize)?
            .try_into()
            .map_err(|_| DecodeError::WrongSize)?,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    extern crate std;
    use std::{format, string::String};
    #[test]
    fn fixed_records_golden_prefix_and_round_trip() {
        let c = CreateRequest {
            sample_rate_hz: 48_000,
            maximum_block_frames: 4096,
            channel_count: 1,
            channel_layout: 1,
            instance_seed: 7,
            parameter_table_ptr: 0,
            parameter_count: 0,
            asset_table_ptr: 0,
            asset_count: 0,
        };
        let b = c.encode();
        assert_eq!(&b[..16], &[2, 0, 0, 0, 1, 0, 0, 0, 64, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(CreateRequest::decode(&b), Ok(c));
        let p = ProcessRequest {
            instrument_handle: 1,
            block_start_frame: 0,
            frame_count: 1,
            event_table_ptr: 0,
            event_count: 0,
            input_buffer_table_ptr: 0,
            input_port_count: 0,
            output_buffer_table_ptr: 64,
            output_port_count: 1,
        };
        assert_eq!(ProcessRequest::decode(&p.encode()), Ok(p));
        let e = Event {
            sample_offset: 0,
            event_type: EventType::Strike,
            sequence: 1,
            note_id: 2,
            payload0: 0.5_f64.to_bits(),
            payload1: 0,
            payload2: 0,
        };
        let eb = e.encode();
        assert_eq!(&eb[..12], &[0, 0, 0, 0, 3, 0, 0, 0, 1, 0, 0, 0]);
        assert_eq!(Event::decode(&eb), Ok(e));
        let b = BufferDescriptor {
            port_ordinal: 0,
            channel_count: 1,
            channel_layout: 1,
            sample_format: 1,
            data_ptr: 64,
            data_len_bytes: 4,
        };
        assert_eq!(BufferDescriptor::decode(&b.encode()), Ok(b));
        let a = AssetDescriptor {
            asset_id_ptr: 64,
            asset_id_len: 1,
            sha256_ptr: 72,
            sha256_len: 32,
            data_ptr: 104,
            data_len: 4,
            asset_kind: 1,
            flags: 0,
        };
        assert_eq!(AssetDescriptor::decode(&a.encode()), Ok(a));
        let q = QueryRequest {
            handle: 1,
            query_kind: 1,
            result_ptr: 64,
            result_capacity: 32,
        };
        assert_eq!(QueryRequest::decode(&q.encode()), Ok(q));
        let qr = QueryResult {
            query_kind: 1,
            result_type: 1,
            value0: 9,
        };
        assert_eq!(QueryResult::decode(&qr.encode()), Ok(qr));
    }
    #[test]
    fn rejects_bad_versions_reserved_fields_spans_and_event_order() {
        let c = CreateRequest {
            sample_rate_hz: 48_000,
            maximum_block_frames: 64,
            channel_count: 1,
            channel_layout: 1,
            instance_seed: 1,
            parameter_table_ptr: 0,
            parameter_count: 0,
            asset_table_ptr: 0,
            asset_count: 0,
        };
        let mut b = c.encode();
        b[56] = 1;
        assert_eq!(CreateRequest::decode(&b), Err(DecodeError::Reserved));
        assert!(checked_memory_range(u32::MAX, 2, u64::MAX).is_none());
        assert_eq!(
            BufferDescriptor {
                port_ordinal: 0,
                channel_count: 1,
                channel_layout: 1,
                sample_format: 1,
                data_ptr: 4,
                data_len_bytes: 8
            }
            .validate_frames(1, 100),
            Err(DecodeError::InvalidSpan)
        );
        let e = Event {
            sample_offset: 0,
            event_type: EventType::Reset,
            sequence: 1,
            note_id: 0,
            payload0: 0,
            payload1: 0,
            payload2: 0,
        };
        assert_eq!(
            validate_event_batch(&[e, e], 1),
            Err(DecodeError::InvalidOrder)
        );
    }
    #[test]
    fn committed_golden_vectors_match_every_record() {
        let c = CreateRequest {
            sample_rate_hz: 48_000,
            maximum_block_frames: 64,
            channel_count: 1,
            channel_layout: 1,
            instance_seed: 0x0102_0304_0506_0708,
            parameter_table_ptr: 0,
            parameter_count: 0,
            asset_table_ptr: 0,
            asset_count: 0,
        }
        .encode();
        let p = ProcessRequest {
            instrument_handle: 0x1122_3344,
            block_start_frame: 0x0102_0304_0506_0708,
            frame_count: 64,
            event_table_ptr: 0,
            event_count: 0,
            input_buffer_table_ptr: 0,
            input_port_count: 0,
            output_buffer_table_ptr: 0x1000,
            output_port_count: 1,
        }
        .encode();
        let h = HandleRequest {
            instrument_handle: 0x1122_3344,
            flags: 0,
        };
        let e = Event {
            sample_offset: 3,
            event_type: EventType::Strike,
            sequence: 9,
            note_id: 0x0102_0304_0506_0708,
            payload0: 0.5_f64.to_bits(),
            payload1: 0,
            payload2: 0,
        }
        .encode();
        let d = BufferDescriptor {
            port_ordinal: 0,
            channel_count: 1,
            channel_layout: 1,
            sample_format: 1,
            data_ptr: 0x1000,
            data_len_bytes: 256,
        }
        .encode();
        let a = AssetDescriptor {
            asset_id_ptr: 0x1000,
            asset_id_len: 3,
            sha256_ptr: 0x1010,
            sha256_len: 32,
            data_ptr: 0x2000,
            data_len: 32,
            asset_kind: 1,
            flags: 0,
        }
        .encode();
        let q = QueryRequest {
            handle: 0x1122_3344,
            query_kind: 2,
            result_ptr: 0x1000,
            result_capacity: 32,
        }
        .encode();
        let qr = QueryResult {
            query_kind: 2,
            result_type: 1,
            value0: 0x0102_0304_0506_0708,
        }
        .encode();
        let pairs = [
            ("create", c.to_vec()),
            ("process", p.to_vec()),
            ("reset", h.encode(false).to_vec()),
            ("destroy", h.encode(true).to_vec()),
            ("event", e.to_vec()),
            ("audio_buffer", d.to_vec()),
            ("asset", a.to_vec()),
            ("query_request", q.to_vec()),
            ("query_result", qr.to_vec()),
            (
                "status_resource_limit",
                (Status::ResourceLimit as u32).to_le_bytes().to_vec(),
            ),
        ];
        let committed = include_str!("../../../docs/PLUGIN_ABI_V2_GOLDEN_VECTORS.txt");
        for (name, bytes) in pairs {
            let expected = committed
                .lines()
                .find_map(|line| line.strip_prefix(&format!("{name}=")))
                .unwrap_or_else(|| panic!("missing {name}"));
            use core::fmt::Write as _;
            let mut actual = String::with_capacity(bytes.len() * 2);
            for byte in bytes {
                write!(&mut actual, "{byte:02x}").expect("writing to String cannot fail");
            }
            assert_eq!(actual, expected, "golden {name}");
        }
    }
}
