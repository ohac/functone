//! Portable audio values, checked frame coordinates, and PCM conversion.

use core::fmt;
use core::ops::Range;
use sha2::{Digest, Sha256};
use std::io::Write;

pub type AudioHash = [u8; 32];
fn hash_prefix(domain: &[u8]) -> Sha256 {
    let mut h = Sha256::new();
    h.update((domain.len() as u32).to_le_bytes());
    h.update(domain);
    h
}
pub fn content_hash(audio: &AudioBuffer, sample_rate: SampleRate) -> AudioHash {
    let mut h = hash_prefix(b"functone/content");
    h.update(1_u32.to_le_bytes());
    h.update(sample_rate.get().to_le_bytes());
    h.update((audio.channel_count() as u32).to_le_bytes());
    h.update((audio.frame_count() as u64).to_le_bytes());
    for channel in &audio.channels {
        for sample in channel {
            h.update(sample.raw().to_le_bytes());
        }
    }
    h.finalize().into()
}
pub fn positioned_hash(audio: &PositionedAudio, sample_rate: SampleRate) -> AudioHash {
    let mut h = hash_prefix(b"functone/positioned");
    h.update(1_u32.to_le_bytes());
    h.update(content_hash(audio.buffer(), sample_rate));
    h.update(audio.start().get().to_le_bytes());
    h.finalize().into()
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DiffStats {
    pub exact: bool,
    pub compared_samples: u64,
    pub different_samples: u64,
    pub max_abs_error: u64,
    pub rms_error: f64,
    pub first_difference: Option<(FramePosition, usize)>,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DiffError {
    ShapeMismatch,
    AccumulatorOverflow,
}
pub fn audio_diff(
    a: &PositionedAudio,
    b: &PositionedAudio,
    rate_a: SampleRate,
    rate_b: SampleRate,
) -> Result<DiffStats, DiffError> {
    if rate_a != rate_b
        || a.start() != b.start()
        || a.buffer().channel_count() != b.buffer().channel_count()
        || a.buffer().frame_count() != b.buffer().frame_count()
    {
        return Err(DiffError::ShapeMismatch);
    }
    let mut count = 0_u64;
    let mut different = 0_u64;
    let mut max = 0_u64;
    let mut squares = 0_u128;
    let mut first = None;
    for ch in 0..a.buffer().channel_count() {
        let ac = a.buffer().channel(ch).unwrap();
        let bc = b.buffer().channel(ch).unwrap();
        for (i, (x, y)) in ac.iter().zip(bc).enumerate() {
            count += 1;
            let d = x.raw() as i64 - y.raw() as i64;
            let abs = d.unsigned_abs();
            if abs > 0 {
                different += 1;
                if first.is_none() {
                    first = Some((FramePosition::new(a.start().get() + i as i64), ch));
                }
            }
            max = max.max(abs);
            squares = squares
                .checked_add(
                    (d.unsigned_abs() as u128)
                        .checked_mul(d.unsigned_abs() as u128)
                        .ok_or(DiffError::AccumulatorOverflow)?,
                )
                .ok_or(DiffError::AccumulatorOverflow)?;
        }
    }
    let rms = if count == 0 {
        0.0
    } else {
        (squares as f64 / count as f64).sqrt()
    };
    Ok(DiffStats {
        exact: different == 0,
        compared_samples: count,
        different_samples: different,
        max_abs_error: max,
        rms_error: rms,
        first_difference: first,
    })
}
pub fn within_tolerance(stats: DiffStats, max_error: u64, rms_error: f64) -> bool {
    stats.max_abs_error <= max_error && stats.rms_error <= rms_error
}
pub fn null_audio(
    a: &PositionedAudio,
    b: &PositionedAudio,
    rate_a: SampleRate,
    rate_b: SampleRate,
) -> Result<PositionedAudio, DiffError> {
    audio_diff(a, b, rate_a, rate_b)?;
    let mut channels = Vec::new();
    for ch in 0..a.buffer().channel_count() {
        channels.push(
            a.buffer()
                .channel(ch)
                .unwrap()
                .iter()
                .zip(b.buffer().channel(ch).unwrap())
                .map(|(x, y)| {
                    Sample::from_raw(
                        (x.raw() as i64 - y.raw() as i64).clamp(i32::MIN as i64, i32::MAX as i64)
                            as i32,
                    )
                })
                .collect(),
        );
    }
    Ok(PositionedAudio::new(a.start(), AudioBuffer::from_channels(channels).unwrap()).unwrap())
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FrozenAudio {
    pub audio: PositionedAudio,
    pub sample_rate: SampleRate,
}
pub fn freeze(audio: &PositionedAudio, sample_rate: SampleRate) -> FrozenAudio {
    FrozenAudio {
        audio: audio.clone(),
        sample_rate,
    }
}

#[cfg(test)]
mod m3_tests {
    use super::*;
    #[test]
    fn hashes_are_shape_sensitive_and_position_is_separate() {
        let rate = SampleRate::new(48_000).unwrap();
        let b = AudioBuffer::from_channels(vec![vec![Sample::from_raw(1), Sample::from_raw(-2)]])
            .unwrap();
        let p = PositionedAudio::new(FramePosition::new(-4), b.clone()).unwrap();
        let h = content_hash(&b, rate);
        assert_eq!(h, content_hash(&b, rate));
        assert_ne!(
            h,
            content_hash(
                &AudioBuffer::from_channels(vec![vec![Sample::from_raw(2), Sample::from_raw(-2)]])
                    .unwrap(),
                rate
            )
        );
        assert_ne!(h, content_hash(&b, SampleRate::new(44_100).unwrap()));
        assert_ne!(
            positioned_hash(&p, rate),
            positioned_hash(
                &PositionedAudio::new(FramePosition::new(-3), b).unwrap(),
                rate
            )
        );
    }
    #[test]
    fn canonical_content_hash_known_vector() {
        let audio = AudioBuffer::silence(1, 1).unwrap();
        let rate = SampleRate::new(48_000).unwrap();
        assert_eq!(
            content_hash(&audio, rate),
            [
                0xaa, 0x72, 0x11, 0x2e, 0xc4, 0x76, 0xee, 0xf7, 0x06, 0xe2, 0x0e, 0x0c, 0x89, 0x83,
                0xcb, 0x97, 0xdb, 0xb0, 0xfc, 0xe0, 0x92, 0x3c, 0x11, 0xf3, 0xaa, 0x68, 0x87, 0x9d,
                0x2c, 0x9f, 0xd3, 0xbe
            ]
        );
    }
    #[test]
    fn diff_null_freeze_and_empty_contracts() {
        let rate = SampleRate::new(48_000).unwrap();
        let a = PositionedAudio::new(
            FramePosition::new(10),
            AudioBuffer::from_channels(vec![vec![Sample::ONE, Sample::ONE]]).unwrap(),
        )
        .unwrap();
        let b = PositionedAudio::new(
            FramePosition::new(10),
            AudioBuffer::from_channels(vec![vec![Sample::ONE, Sample::from_raw(0)]]).unwrap(),
        )
        .unwrap();
        let stats = audio_diff(&a, &b, rate, rate).unwrap();
        assert!(!stats.exact);
        assert_eq!(stats.compared_samples, 2);
        assert_eq!(stats.different_samples, 1);
        assert_eq!(stats.first_difference, Some((FramePosition::new(11), 0)));
        assert_eq!(stats.max_abs_error, Q28_SCALE as u64);
        assert!((stats.rms_error - (Q28_SCALE as f64 / 2.0_f64.sqrt())).abs() < 1e-6);
        assert_eq!(
            null_audio(&a, &b, rate, rate)
                .unwrap()
                .buffer()
                .channel(0)
                .unwrap()[0],
            Sample::SILENCE
        );
        let frozen = freeze(&a, rate);
        assert_eq!(frozen.audio, a);
        assert_eq!(frozen.sample_rate, rate);
        let high = PositionedAudio::new(
            FramePosition::new(0),
            AudioBuffer::from_channels(vec![vec![Sample::MAX]]).unwrap(),
        )
        .unwrap();
        let low = PositionedAudio::new(
            FramePosition::new(0),
            AudioBuffer::from_channels(vec![vec![Sample::MIN]]).unwrap(),
        )
        .unwrap();
        assert_eq!(
            null_audio(&high, &low, rate, rate)
                .unwrap()
                .buffer()
                .channel(0)
                .unwrap()[0],
            Sample::MAX
        );
        assert_eq!(
            audio_diff(&a, &b, rate, SampleRate::new(44_100).unwrap()),
            Err(DiffError::ShapeMismatch)
        );
        let empty =
            PositionedAudio::new(FramePosition::new(0), AudioBuffer::silence(1, 0).unwrap())
                .unwrap();
        let s = audio_diff(&empty, &empty, rate, rate).unwrap();
        assert!(s.exact);
        assert_eq!(s.rms_error, 0.0);
        assert_eq!(s.compared_samples, 0);
    }
}

pub const Q28_SCALE: i64 = 1_i64 << 28;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Ord, PartialOrd)]
pub struct Sample(i32);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NumericError {
    DivisionByZero,
}

impl Sample {
    pub const SILENCE: Self = Self(0);
    pub const ONE: Self = Self(Q28_SCALE as i32);
    pub const NEG_ONE: Self = Self(-(Q28_SCALE as i32));
    pub const MAX: Self = Self(i32::MAX);
    pub const MIN: Self = Self(i32::MIN);
    pub const fn from_raw(raw: i32) -> Self {
        Self(raw)
    }
    pub const fn raw(self) -> i32 {
        self.0
    }
    /// Quantizes a signed Q56 accumulator to Q4.28 once, using ties-to-even
    /// rounding and i32 saturation. Intended for exact multi-product sums.
    pub fn from_q56_accumulator(value: i128) -> Self {
        Self(saturate(round_div_even(value, Q28_SCALE as i128)))
    }
    pub fn from_f64(value: f64) -> Option<Self> {
        if !value.is_finite() {
            return None;
        }
        let scaled = round_ties_even_f64(value * Q28_SCALE as f64);
        Some(Self(scaled.clamp(i32::MIN as i128, i32::MAX as i128) as i32))
    }
    pub fn to_f64(self) -> f64 {
        self.0 as f64 / Q28_SCALE as f64
    }
    pub fn saturating_add(self, rhs: Self) -> Self {
        Self((self.0 as i64 + rhs.0 as i64).clamp(i32::MIN as i64, i32::MAX as i64) as i32)
    }
    pub fn saturating_sub(self, rhs: Self) -> Self {
        Self((self.0 as i64 - rhs.0 as i64).clamp(i32::MIN as i64, i32::MAX as i64) as i32)
    }
    pub fn saturating_mul(self, rhs: Self) -> Self {
        Self(saturate(round_div_even(
            self.0 as i128 * rhs.0 as i128,
            Q28_SCALE as i128,
        )))
    }
    pub fn checked_div(self, rhs: Self) -> Result<Self, NumericError> {
        if rhs.0 == 0 {
            return Err(NumericError::DivisionByZero);
        }
        Ok(Self(saturate(round_div_even(
            self.0 as i128 * Q28_SCALE as i128,
            rhs.0 as i128,
        ))))
    }
    pub fn from_pcm16(value: i16) -> Self {
        Self((value as i32) << 13)
    }
    pub fn from_pcm24(value: i32) -> Option<Self> {
        (-8_388_608..=8_388_607)
            .contains(&value)
            .then_some(Self(value * 32))
    }
    pub fn to_pcm16(self) -> i16 {
        round_div_even(self.0 as i128, 1 << 13).clamp(i16::MIN as i128, i16::MAX as i128) as i16
    }
    pub fn to_pcm24(self) -> i32 {
        round_div_even(self.0 as i128, 1 << 5).clamp(-8_388_608, 8_388_607) as i32
    }
}
fn saturate(v: i128) -> i32 {
    v.clamp(i32::MIN as i128, i32::MAX as i128) as i32
}
fn round_div_even(n: i128, d: i128) -> i128 {
    let q = n / d;
    let r = n % d;
    let twice = r.abs() * 2;
    let den = d.abs();
    if twice > den || (twice == den && q & 1 != 0) {
        q + if (n < 0) ^ (d < 0) { -1 } else { 1 }
    } else {
        q
    }
}
fn round_ties_even_f64(v: f64) -> i128 {
    let floor = v.floor();
    let frac = v - floor;
    if frac < 0.5 {
        floor as i128
    } else if frac > 0.5 {
        floor as i128 + 1
    } else if (floor as i128) & 1 == 0 {
        floor as i128
    } else {
        floor as i128 + 1
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FrameCount(u64);
impl FrameCount {
    pub const fn new(v: u64) -> Self {
        Self(v)
    }
    pub const fn get(self) -> u64 {
        self.0
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct FramePosition(i64);
impl FramePosition {
    pub const fn new(v: i64) -> Self {
        Self(v)
    }
    pub const fn get(self) -> i64 {
        self.0
    }
    pub fn checked_add(self, n: FrameCount) -> Option<Self> {
        i64::try_from(n.0)
            .ok()
            .and_then(|v| self.0.checked_add(v))
            .map(Self)
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FrameRange {
    start: FramePosition,
    end: FramePosition,
}
impl FrameRange {
    pub fn new(start: FramePosition, end: FramePosition) -> Option<Self> {
        (start <= end).then_some(Self { start, end })
    }
    pub const fn start(self) -> FramePosition {
        self.start
    }
    pub const fn end(self) -> FramePosition {
        self.end
    }
    pub fn count(self) -> FrameCount {
        FrameCount((self.end.0 as i128 - self.start.0 as i128) as u64)
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SampleRate(u32);
impl SampleRate {
    pub fn new(v: u32) -> Option<Self> {
        (v > 0).then_some(Self(v))
    }
    pub const fn get(self) -> u32 {
        self.0
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PcmFormat {
    Pcm16,
    Pcm24,
}
impl PcmFormat {
    pub const fn bits_per_sample(self) -> u16 {
        match self {
            Self::Pcm16 => 16,
            Self::Pcm24 => 24,
        }
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct WavInfo {
    pub sample_rate: SampleRate,
    pub channels: usize,
    pub frames: usize,
    pub format: PcmFormat,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum WavError {
    InvalidData,
    UnsupportedFormat,
    InvalidChannels,
    LengthOverflow,
    InvalidSampleRate,
    Io,
}
impl fmt::Display for WavError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for WavError {}

/// Encodes interleaved PCM WAV bytes. Channel mapping is never performed.
pub fn encode_wav(
    buffer: &AudioBuffer,
    rate: SampleRate,
    format: PcmFormat,
) -> Result<Vec<u8>, WavError> {
    encode_wav_range(buffer, rate, format, 0..buffer.frame_count())
}

/// Encodes a half-open frame range as a standalone PCM WAV.
pub fn encode_wav_range(
    buffer: &AudioBuffer,
    rate: SampleRate,
    format: PcmFormat,
    range: Range<usize>,
) -> Result<Vec<u8>, WavError> {
    let layout = wav_layout(buffer, rate, format, range.clone())?;
    let capacity = layout
        .data_len
        .checked_add(44)
        .ok_or(WavError::LengthOverflow)?;
    let mut out = Vec::new();
    out.reserve_exact(capacity);
    write_wav_range(&mut out, buffer, rate, format, range)?;
    Ok(out)
}

/// Writes an interleaved PCM WAV without requiring a payload-sized temporary buffer.
/// Channel mapping is never performed.
pub fn write_wav(
    writer: &mut impl Write,
    buffer: &AudioBuffer,
    rate: SampleRate,
    format: PcmFormat,
) -> Result<(), WavError> {
    write_wav_range(writer, buffer, rate, format, 0..buffer.frame_count())
}

/// Writes a half-open frame range as a standalone PCM WAV.
pub fn write_wav_range(
    writer: &mut impl Write,
    buffer: &AudioBuffer,
    rate: SampleRate,
    format: PcmFormat,
    range: Range<usize>,
) -> Result<(), WavError> {
    let layout = wav_layout(buffer, rate, format, range.clone())?;
    let WavLayout {
        channels,
        bits,
        data_u32,
        riff_len,
        block_align,
        byte_rate,
        ..
    } = layout;
    writer
        .write_all(b"RIFF")
        .and_then(|_| writer.write_all(&riff_len.to_le_bytes()))
        .and_then(|_| writer.write_all(b"WAVEfmt "))
        .and_then(|_| writer.write_all(&16_u32.to_le_bytes()))
        .and_then(|_| writer.write_all(&1_u16.to_le_bytes()))
        .and_then(|_| writer.write_all(&channels.to_le_bytes()))
        .and_then(|_| writer.write_all(&rate.get().to_le_bytes()))
        .and_then(|_| writer.write_all(&byte_rate.to_le_bytes()))
        .and_then(|_| writer.write_all(&block_align.to_le_bytes()))
        .and_then(|_| writer.write_all(&bits.to_le_bytes()))
        .and_then(|_| writer.write_all(b"data"))
        .and_then(|_| writer.write_all(&data_u32.to_le_bytes()))
        .map_err(|_| WavError::Io)?;
    let mut chunk = Vec::with_capacity(64 * 1024);
    for frame in range {
        for channel in &buffer.channels {
            let sample = channel[frame];
            match format {
                PcmFormat::Pcm16 => chunk.extend_from_slice(&sample.to_pcm16().to_le_bytes()),
                PcmFormat::Pcm24 => {
                    let v = sample.to_pcm24();
                    let b = v.to_le_bytes();
                    chunk.extend_from_slice(&b[..3]);
                }
            }
        }
        if chunk.len() >= 64 * 1024 {
            writer.write_all(&chunk).map_err(|_| WavError::Io)?;
            chunk.clear();
        }
    }
    writer.write_all(&chunk).map_err(|_| WavError::Io)
}

struct WavLayout {
    channels: u16,
    bits: u16,
    data_len: usize,
    data_u32: u32,
    riff_len: u32,
    block_align: u16,
    byte_rate: u32,
}

fn wav_layout(
    buffer: &AudioBuffer,
    rate: SampleRate,
    format: PcmFormat,
    range: Range<usize>,
) -> Result<WavLayout, WavError> {
    let channels = u16::try_from(buffer.channel_count()).map_err(|_| WavError::InvalidChannels)?;
    if range.start > range.end || range.end > buffer.frame_count() {
        return Err(WavError::InvalidData);
    }
    let bits = match format {
        PcmFormat::Pcm16 => 16_u16,
        PcmFormat::Pcm24 => 24_u16,
    };
    let bytes_per_sample = (bits / 8) as usize;
    let data_len = (range.end - range.start)
        .checked_mul(buffer.channel_count())
        .and_then(|samples| samples.checked_mul(bytes_per_sample))
        .ok_or(WavError::LengthOverflow)?;
    let data_u32 = u32::try_from(data_len).map_err(|_| WavError::LengthOverflow)?;
    let riff_len = data_u32.checked_add(36).ok_or(WavError::LengthOverflow)?;
    let block_align = channels
        .checked_mul(bits / 8)
        .ok_or(WavError::LengthOverflow)?;
    let byte_rate = rate
        .get()
        .checked_mul(block_align as u32)
        .ok_or(WavError::LengthOverflow)?;
    Ok(WavLayout {
        channels,
        bits,
        data_len,
        data_u32,
        riff_len,
        block_align,
        byte_rate,
    })
}

fn parse_wav(bytes: &[u8]) -> Result<(WavInfo, &[u8]), WavError> {
    if bytes.get(0..4) != Some(b"RIFF") || bytes.get(8..12) != Some(b"WAVE") {
        return Err(WavError::InvalidData);
    }
    let riff_size = u32::from_le_bytes(
        bytes
            .get(4..8)
            .ok_or(WavError::InvalidData)?
            .try_into()
            .map_err(|_| WavError::InvalidData)?,
    ) as usize;
    if riff_size.checked_add(8) != Some(bytes.len()) {
        return Err(WavError::InvalidData);
    }
    let mut pos = 12_usize;
    let mut fmt = None;
    let mut data = None;
    while pos.checked_add(8).filter(|&n| n <= bytes.len()).is_some() {
        let id = &bytes[pos..pos + 4];
        let len = u32::from_le_bytes(bytes[pos + 4..pos + 8].try_into().unwrap()) as usize;
        pos += 8;
        let end = pos
            .checked_add(len)
            .filter(|&n| n <= bytes.len())
            .ok_or(WavError::InvalidData)?;
        if id == b"fmt " {
            if len < 16 {
                return Err(WavError::InvalidData);
            }
            fmt = Some((
                u16::from_le_bytes(bytes[pos..pos + 2].try_into().unwrap()),
                u16::from_le_bytes(bytes[pos + 2..pos + 4].try_into().unwrap()),
                u32::from_le_bytes(bytes[pos + 4..pos + 8].try_into().unwrap()),
                u16::from_le_bytes(bytes[pos + 12..pos + 14].try_into().unwrap()),
                u16::from_le_bytes(bytes[pos + 14..pos + 16].try_into().unwrap()),
            ));
        }
        if id == b"data" {
            data = Some(&bytes[pos..end]);
        }
        pos = end.checked_add(len & 1).ok_or(WavError::InvalidData)?;
    }
    let (encoding, channels, rate, block_align, bits) = fmt.ok_or(WavError::InvalidData)?;
    let raw = data.ok_or(WavError::InvalidData)?;
    if encoding != 1 {
        return Err(WavError::UnsupportedFormat);
    }
    if channels == 0 {
        return Err(WavError::InvalidChannels);
    }
    let format = match bits {
        16 => PcmFormat::Pcm16,
        24 => PcmFormat::Pcm24,
        _ => return Err(WavError::UnsupportedFormat),
    };
    let sample_bytes = (bits / 8) as usize;
    let stride = sample_bytes
        .checked_mul(channels as usize)
        .ok_or(WavError::LengthOverflow)?;
    if usize::from(block_align) != stride {
        return Err(WavError::InvalidData);
    }
    if raw.len() % stride != 0 {
        return Err(WavError::InvalidData);
    }
    let frames = raw.len() / stride;
    Ok((
        WavInfo {
            sample_rate: SampleRate::new(rate).ok_or(WavError::InvalidSampleRate)?,
            channels: channels as usize,
            frames,
            format,
        },
        raw,
    ))
}

/// Decodes PCM16/24 RIFF WAV bytes into planar samples.
pub fn decode_wav(bytes: &[u8]) -> Result<(AudioBuffer, SampleRate, PcmFormat), WavError> {
    let (info, raw) = parse_wav(bytes)?;
    let total_frames = u64::try_from(info.frames).map_err(|_| WavError::LengthOverflow)?;
    decode_wav_range_from_parsed(info, raw, 0..total_frames)
}

/// Decodes only the selected half-open frame range from PCM16/24 RIFF WAV
/// bytes. The complete RIFF structure is still parsed and validated.
pub fn decode_wav_range(
    bytes: &[u8],
    range: Range<u64>,
) -> Result<(AudioBuffer, SampleRate, PcmFormat), WavError> {
    let (info, raw) = parse_wav(bytes)?;
    decode_wav_range_from_parsed(info, raw, range)
}

fn decode_wav_range_from_parsed(
    info: WavInfo,
    raw: &[u8],
    range: Range<u64>,
) -> Result<(AudioBuffer, SampleRate, PcmFormat), WavError> {
    let total_frames = u64::try_from(info.frames).map_err(|_| WavError::LengthOverflow)?;
    if range.start > range.end || range.end > total_frames {
        return Err(WavError::InvalidData);
    }
    let selected_frames =
        usize::try_from(range.end - range.start).map_err(|_| WavError::LengthOverflow)?;
    let start_frame = usize::try_from(range.start).map_err(|_| WavError::LengthOverflow)?;
    let sample_bytes = (info.format.bits_per_sample() / 8) as usize;
    let stride = sample_bytes
        .checked_mul(info.channels)
        .ok_or(WavError::LengthOverflow)?;
    let start_byte = start_frame
        .checked_mul(stride)
        .ok_or(WavError::LengthOverflow)?;
    let end_byte = start_byte
        .checked_add(
            selected_frames
                .checked_mul(stride)
                .ok_or(WavError::LengthOverflow)?,
        )
        .ok_or(WavError::LengthOverflow)?;
    if end_byte > raw.len() {
        return Err(WavError::InvalidData);
    }
    let mut planes: Vec<Vec<Sample>> = (0..info.channels)
        .map(|_| Vec::with_capacity(selected_frames))
        .collect();
    for frame in 0..selected_frames {
        for (ch, plane) in planes.iter_mut().enumerate() {
            let i = start_byte
                .checked_add(frame.checked_mul(stride).ok_or(WavError::LengthOverflow)?)
                .and_then(|offset| offset.checked_add(ch.checked_mul(sample_bytes)?))
                .ok_or(WavError::LengthOverflow)?;
            let sample_end = i
                .checked_add(sample_bytes)
                .ok_or(WavError::LengthOverflow)?;
            let sample = raw.get(i..sample_end).ok_or(WavError::InvalidData)?;
            let s = if info.format == PcmFormat::Pcm16 {
                Sample::from_pcm16(i16::from_le_bytes(
                    sample.try_into().map_err(|_| WavError::InvalidData)?,
                ))
            } else {
                let x = [
                    sample[0],
                    sample[1],
                    sample[2],
                    if sample[2] & 0x80 != 0 { 0xff } else { 0 },
                ];
                Sample::from_pcm24(i32::from_le_bytes(x)).ok_or(WavError::InvalidData)?
            };
            plane.push(s);
        }
    }
    Ok((
        AudioBuffer::from_channels(planes).map_err(|_| WavError::InvalidData)?,
        info.sample_rate,
        info.format,
    ))
}

pub fn inspect_wav(bytes: &[u8]) -> Result<WavInfo, WavError> {
    parse_wav(bytes).map(|(info, _)| info)
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum BufferError {
    NoChannels,
    UnequalChannelLengths,
    TooManyFrames,
}
impl fmt::Display for BufferError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for BufferError {}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AudioBuffer {
    channels: Vec<Vec<Sample>>,
    frames: usize,
}
impl AudioBuffer {
    pub fn silence(channels: usize, frames: usize) -> Result<Self, BufferError> {
        if channels == 0 {
            return Err(BufferError::NoChannels);
        }
        Ok(Self {
            channels: vec![vec![Sample::SILENCE; frames]; channels],
            frames,
        })
    }
    pub fn from_channels(channels: Vec<Vec<Sample>>) -> Result<Self, BufferError> {
        if channels.is_empty() {
            return Err(BufferError::NoChannels);
        }
        let frames = channels[0].len();
        if channels.iter().any(|c| c.len() != frames) {
            return Err(BufferError::UnequalChannelLengths);
        }
        Ok(Self { channels, frames })
    }
    pub fn channel_count(&self) -> usize {
        self.channels.len()
    }
    pub fn frame_count(&self) -> usize {
        self.frames
    }
    pub fn channel(&self, index: usize) -> Option<&[Sample]> {
        self.channels.get(index).map(Vec::as_slice)
    }
    pub fn channel_mut(&mut self, index: usize) -> Option<&mut [Sample]> {
        self.channels.get_mut(index).map(Vec::as_mut_slice)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PositionedAudio {
    start: FramePosition,
    buffer: AudioBuffer,
}
impl PositionedAudio {
    pub fn new(start: FramePosition, buffer: AudioBuffer) -> Option<Self> {
        start.checked_add(FrameCount(buffer.frames as u64))?;
        Some(Self { start, buffer })
    }
    pub fn start(&self) -> FramePosition {
        self.start
    }
    pub fn buffer(&self) -> &AudioBuffer {
        &self.buffer
    }
    /// Move an owned buffer to a new frame coordinate without copying it.
    pub fn with_start(self, start: FramePosition) -> Option<Self> {
        start.checked_add(FrameCount(self.buffer.frames as u64))?;
        Some(Self {
            start,
            buffer: self.buffer,
        })
    }
    pub fn sample_or_silence(&self, channel: usize, position: FramePosition) -> Sample {
        let offset = position.0 as i128 - self.start.0 as i128;
        if offset < 0 {
            return Sample::SILENCE;
        }
        self.buffer
            .channel(channel)
            .and_then(|c| c.get(offset as usize))
            .copied()
            .unwrap_or(Sample::SILENCE)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn q28_endpoints_and_saturation() {
        assert_eq!(Sample::ONE.raw(), 268435456);
        assert_eq!(Sample::NEG_ONE.raw(), -268435456);
        assert_eq!(Sample::MAX.raw(), i32::MAX);
        assert_eq!(Sample::MIN.raw(), i32::MIN);
        assert_eq!(Sample::MAX.saturating_add(Sample::ONE), Sample::MAX);
    }
    #[test]
    fn ties_even_positive_and_negative() {
        assert_eq!(round_div_even(5, 2), 2);
        assert_eq!(round_div_even(7, 2), 4);
        assert_eq!(round_div_even(-5, 2), -2);
        assert_eq!(round_div_even(-7, 2), -4);
    }
    #[test]
    fn pcm_round_trip() {
        for v in i16::MIN..=i16::MAX {
            assert_eq!(Sample::from_pcm16(v).to_pcm16(), v);
        }
        for v in [-8_388_608, -1, 0, 1, 8_388_607] {
            assert_eq!(Sample::from_pcm24(v).unwrap().to_pcm24(), v);
        }
    }
    #[test]
    fn buffer_shapes_and_positioned_zero_fill() {
        assert!(AudioBuffer::silence(0, 0).is_err());
        assert!(AudioBuffer::from_channels(vec![vec![Sample::SILENCE], vec![]]).is_err());
        let b = AudioBuffer::silence(2, 0).unwrap();
        assert_eq!(b.frame_count(), 0);
        let b = AudioBuffer::from_channels(vec![vec![Sample::ONE]]).unwrap();
        let p = PositionedAudio::new(FramePosition::new(-1), b).unwrap();
        assert_eq!(
            p.sample_or_silence(0, FramePosition::new(-2)),
            Sample::SILENCE
        );
        assert_eq!(p.sample_or_silence(0, FramePosition::new(-1)), Sample::ONE);
    }
    #[test]
    fn checked_frames_and_division() {
        assert_eq!(
            FramePosition::new(i64::MAX).checked_add(FrameCount::new(1)),
            None
        );
        assert!(Sample::ONE.checked_div(Sample::SILENCE).is_err());
    }
    #[test]
    fn wav_pcm16_and_pcm24_round_trip() {
        let b = AudioBuffer::from_channels(vec![
            vec![Sample::NEG_ONE, Sample::SILENCE, Sample::ONE],
            vec![Sample::ONE, Sample::SILENCE, Sample::NEG_ONE],
        ])
        .unwrap();
        let rate = SampleRate::new(44_100).unwrap();
        for format in [PcmFormat::Pcm16, PcmFormat::Pcm24] {
            let encoded = encode_wav(&b, rate, format).unwrap();
            let (decoded, decoded_rate, decoded_format) = decode_wav(&encoded).unwrap();
            assert_eq!(decoded_rate, rate);
            assert_eq!(decoded_format, format);
            assert_eq!(decoded.channel_count(), 2);
            assert_eq!(decoded.frame_count(), 3);
            let positive_one_quantized = match format {
                PcmFormat::Pcm16 => Sample::from_pcm16(i16::MAX),
                PcmFormat::Pcm24 => Sample::from_pcm24(8_388_607).unwrap(),
            };
            assert_eq!(
                decoded.channel(0).unwrap(),
                &[Sample::NEG_ONE, Sample::SILENCE, positive_one_quantized]
            );
        }
    }
    #[test]
    fn wav_saturates_internal_headroom_and_rejects_malformed_inputs() {
        let b = AudioBuffer::from_channels(vec![vec![Sample::MAX, Sample::MIN]]).unwrap();
        let encoded = encode_wav(&b, SampleRate::new(48_000).unwrap(), PcmFormat::Pcm16).unwrap();
        let (decoded, _, _) = decode_wav(&encoded).unwrap();
        assert_eq!(
            decoded.channel(0).unwrap(),
            &[Sample::from_pcm16(i16::MAX), Sample::NEG_ONE]
        );
        for bad in [&b""[..], &b"RIFF\0\0\0\0WAVE"[..], &encoded[..20]] {
            assert!(decode_wav(bad).is_err());
        }
        let mut unsupported = encoded.clone();
        unsupported[20] = 3;
        unsupported[21] = 0;
        assert!(decode_wav(&unsupported).is_err());
        let mut bad_size = encoded.clone();
        bad_size[4..8].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(decode_wav(&bad_size).is_err());
        let mut truncated = encoded.clone();
        truncated.pop();
        assert!(decode_wav(&truncated).is_err());
    }

    #[test]
    fn streaming_wav_encoder_matches_existing_bytes_and_range_crop() {
        let source = AudioBuffer::from_channels(vec![
            vec![
                Sample::MIN,
                Sample::NEG_ONE,
                Sample::SILENCE,
                Sample::ONE,
                Sample::MAX,
            ],
            vec![
                Sample::MAX,
                Sample::ONE,
                Sample::SILENCE,
                Sample::NEG_ONE,
                Sample::MIN,
            ],
        ])
        .unwrap();
        let rate = SampleRate::new(48_000).unwrap();
        for format in [PcmFormat::Pcm16, PcmFormat::Pcm24] {
            let expected = encode_wav(&source, rate, format).unwrap();
            let mut streamed = Vec::new();
            write_wav(&mut streamed, &source, rate, format).unwrap();
            assert_eq!(streamed, expected);
            let mut range_bytes = Vec::new();
            write_wav_range(&mut range_bytes, &source, rate, format, 1..4).unwrap();
            assert_eq!(
                encode_wav_range(&source, rate, format, 1..4).unwrap(),
                range_bytes
            );
            let (range_audio, decoded_rate, decoded_format) = decode_wav(&range_bytes).unwrap();
            let (full_audio, _, _) = decode_wav(&expected).unwrap();
            assert_eq!(decoded_rate, rate);
            assert_eq!(decoded_format, format);
            for channel in 0..2 {
                assert_eq!(
                    range_audio.channel(channel).unwrap(),
                    &full_audio.channel(channel).unwrap()[1..4]
                );
            }
        }
    }

    #[test]
    fn wav_range_decode_matches_full_decode_for_all_pcm_formats_and_shapes() {
        let cases = [
            vec![vec![
                Sample::MIN,
                Sample::NEG_ONE,
                Sample::SILENCE,
                Sample::ONE,
                Sample::MAX,
            ]],
            vec![
                vec![
                    Sample::MIN,
                    Sample::NEG_ONE,
                    Sample::SILENCE,
                    Sample::ONE,
                    Sample::MAX,
                ],
                vec![
                    Sample::MAX,
                    Sample::ONE,
                    Sample::SILENCE,
                    Sample::NEG_ONE,
                    Sample::MIN,
                ],
            ],
        ];
        for channels in cases {
            let source = AudioBuffer::from_channels(channels).unwrap();
            for format in [PcmFormat::Pcm16, PcmFormat::Pcm24] {
                let bytes = encode_wav(&source, SampleRate::new(48_000).unwrap(), format).unwrap();
                let (full, rate, decoded_format) = decode_wav(&bytes).unwrap();
                assert_eq!(rate.get(), 48_000);
                assert_eq!(decoded_format, format);
                for index_range in [0_usize..5, 0..2, 1..4, 4..5, 2..3] {
                    let range = u64::try_from(index_range.start).unwrap()
                        ..u64::try_from(index_range.end).unwrap();
                    let (partial, partial_rate, partial_format) =
                        decode_wav_range(&bytes, range.clone()).unwrap();
                    assert_eq!(partial_rate, rate);
                    assert_eq!(partial_format, format);
                    assert_eq!(partial.frame_count(), index_range.end - index_range.start);
                    for channel in 0..full.channel_count() {
                        assert_eq!(
                            partial.channel(channel).unwrap(),
                            &full.channel(channel).unwrap()[index_range.clone()]
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn wav_range_decode_validates_ranges_and_complete_chunk_structure() {
        let source = AudioBuffer::from_channels(vec![vec![Sample::NEG_ONE; 4]]).unwrap();
        let encoded =
            encode_wav(&source, SampleRate::new(48_000).unwrap(), PcmFormat::Pcm16).unwrap();
        assert!(decode_wav_range(&encoded, 2..2).unwrap().0.frame_count() == 0);
        for range in [Range { start: 1, end: 0 }, 0..5, u64::MAX..u64::MAX] {
            assert!(decode_wav_range(&encoded, range).is_err());
        }

        // A valid odd-sized unknown chunk with required padding precedes fmt/data.
        let mut chunks = Vec::new();
        chunks.extend_from_slice(b"RIFF\0\0\0\0WAVE");
        chunks.extend_from_slice(b"JUNK");
        chunks.extend_from_slice(&1_u32.to_le_bytes());
        chunks.push(7);
        chunks.push(0);
        chunks.extend_from_slice(&encoded[12..]);
        let riff_size = u32::try_from(chunks.len() - 8).unwrap();
        chunks[4..8].copy_from_slice(&riff_size.to_le_bytes());
        assert_eq!(
            decode_wav_range(&chunks, 1..3)
                .unwrap()
                .0
                .channel(0)
                .unwrap(),
            &decode_wav(&encoded).unwrap().0.channel(0).unwrap()[1..3]
        );

        // The entire RIFF structure remains validated even when corruption is
        // outside the requested sample interval.
        let mut malformed = chunks;
        malformed[16..20].copy_from_slice(&u32::MAX.to_le_bytes());
        let riff_size = u32::try_from(malformed.len() - 8).unwrap();
        malformed[4..8].copy_from_slice(&riff_size.to_le_bytes());
        assert!(decode_wav_range(&malformed, 0..1).is_err());

        let mut bad_block_align = encoded;
        bad_block_align[32..34].copy_from_slice(&1_u16.to_le_bytes());
        assert!(decode_wav_range(&bad_block_align, 0..1).is_err());
    }
    #[test]
    fn frame_ranges_are_half_open() {
        let r = FrameRange::new(FramePosition::new(-3), FramePosition::new(2)).unwrap();
        assert_eq!(r.count(), FrameCount::new(5));
        assert_eq!(r.start().get(), -3);
        assert_eq!(r.end().get(), 2);
        assert!(FrameRange::new(FramePosition::new(1), FramePosition::new(0)).is_none());
    }
}
