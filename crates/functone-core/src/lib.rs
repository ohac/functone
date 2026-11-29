//! Portable audio values, checked frame coordinates, and PCM conversion.

use core::fmt;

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
    let channels = u16::try_from(buffer.channel_count()).map_err(|_| WavError::InvalidChannels)?;
    let bits = match format {
        PcmFormat::Pcm16 => 16_u16,
        PcmFormat::Pcm24 => 24_u16,
    };
    let bytes_per_sample = (bits / 8) as usize;
    let data_len = buffer
        .frames
        .checked_mul(buffer.channel_count())
        .and_then(|n| n.checked_mul(bytes_per_sample))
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
    let mut out = Vec::with_capacity(data_len + 44);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&riff_len.to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16_u32.to_le_bytes());
    out.extend_from_slice(&1_u16.to_le_bytes());
    out.extend_from_slice(&channels.to_le_bytes());
    out.extend_from_slice(&rate.get().to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&block_align.to_le_bytes());
    out.extend_from_slice(&bits.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_u32.to_le_bytes());
    for frame in 0..buffer.frames {
        for channel in &buffer.channels {
            let sample = channel[frame];
            match format {
                PcmFormat::Pcm16 => out.extend_from_slice(&sample.to_pcm16().to_le_bytes()),
                PcmFormat::Pcm24 => {
                    let v = sample.to_pcm24();
                    let b = v.to_le_bytes();
                    out.extend_from_slice(&b[..3]);
                }
            }
        }
    }
    Ok(out)
}

/// Decodes PCM16/24 RIFF WAV bytes into planar samples.
pub fn decode_wav(bytes: &[u8]) -> Result<(AudioBuffer, SampleRate, PcmFormat), WavError> {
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
                u16::from_le_bytes(bytes[pos + 14..pos + 16].try_into().unwrap()),
            ));
        }
        if id == b"data" {
            data = Some(&bytes[pos..end]);
        }
        pos = end.checked_add(len & 1).ok_or(WavError::InvalidData)?;
    }
    let (encoding, channels, rate, bits) = fmt.ok_or(WavError::InvalidData)?;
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
    let stride = sample_bytes * channels as usize;
    if raw.len() % stride != 0 {
        return Err(WavError::InvalidData);
    }
    let frames = raw.len() / stride;
    let mut planes = vec![Vec::with_capacity(frames); channels as usize];
    for frame in 0..frames {
        for (ch, plane) in planes.iter_mut().enumerate() {
            let i = frame * stride + ch * sample_bytes;
            let s = if bits == 16 {
                Sample::from_pcm16(i16::from_le_bytes(raw[i..i + 2].try_into().unwrap()))
            } else {
                let x = [
                    raw[i],
                    raw[i + 1],
                    raw[i + 2],
                    if raw[i + 2] & 0x80 != 0 { 0xff } else { 0 },
                ];
                Sample::from_pcm24(i32::from_le_bytes(x)).ok_or(WavError::InvalidData)?
            };
            plane.push(s);
        }
    }
    Ok((
        AudioBuffer::from_channels(planes).map_err(|_| WavError::InvalidData)?,
        SampleRate::new(rate).ok_or(WavError::InvalidSampleRate)?,
        format,
    ))
}

pub fn inspect_wav(bytes: &[u8]) -> Result<WavInfo, WavError> {
    let (buffer, sample_rate, format) = decode_wav(bytes)?;
    Ok(WavInfo {
        sample_rate,
        channels: buffer.channel_count(),
        frames: buffer.frame_count(),
        format,
    })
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
    fn frame_ranges_are_half_open() {
        let r = FrameRange::new(FramePosition::new(-3), FramePosition::new(2)).unwrap();
        assert_eq!(r.count(), FrameCount::new(5));
        assert_eq!(r.start().get(), -3);
        assert_eq!(r.end().get(), 2);
        assert!(FrameRange::new(FramePosition::new(1), FramePosition::new(0)).is_none());
    }
}
