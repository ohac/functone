//! Portable offline analysis over positioned, immutable audio.

use functone_core::{
    AudioHash, FramePosition, FrameRange, PositionedAudio, Q28_SCALE, Sample, SampleRate,
};
use rustfft::{FftPlanner, num_complex::Complex};
use sha2::{Digest, Sha256};
use std::sync::Arc;

pub const MAX_FFT_SIZE: usize = 65_536;
pub const MAX_SPECTROGRAM_WINDOWS: usize = 65_536;
pub const MAX_ANALYSIS_CHANNELS: usize = 64;
pub const MAX_ANALYSIS_VALUES: usize = 4_194_304;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum AnalysisKind {
    Peaks,
    Levels,
    Waveform,
    Spectrum,
    Spectrogram,
    NoiseFloor,
    DynamicRange,
    Loudness,
    PeakNormalization,
}

impl AnalysisKind {
    pub const fn tag(self) -> u8 {
        match self {
            Self::Peaks => 0,
            Self::Levels => 1,
            Self::Waveform => 2,
            Self::Spectrum => 3,
            Self::Spectrogram => 4,
            Self::NoiseFloor => 5,
            Self::DynamicRange => 6,
            Self::Loudness => 7,
            Self::PeakNormalization => 8,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AnalysisError {
    InvalidRange,
    InvalidChannel,
    InvalidBinSize,
    InvalidFftSize,
    TooManyChannels,
    TooManyFrames,
    TooManyWindows,
    TooManyValues,
    PositionOverflow,
    Allocation,
    InvalidHopSize,
    InvalidChannelLayout,
    InvalidSampleRate,
    InvalidNormalizationTarget,
    TypeMismatch,
    MissingValue,
    NonFiniteResult,
}

impl core::fmt::Display for AnalysisError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for AnalysisError {}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Measurement {
    Finite(f64),
    NegativeInfinity,
    Unavailable,
    NotMeasured,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PeakChannelStats {
    pub minimum: Option<Sample>,
    pub maximum: Option<Sample>,
    pub maximum_absolute_raw: Option<u64>,
    pub first_peak_frame: Option<FramePosition>,
    pub above_nominal_full_scale_samples: u64,
    pub internal_min_endpoint_samples: u64,
    pub internal_max_endpoint_samples: u64,
    pub pcm16_saturation_samples: u64,
    pub pcm24_saturation_samples: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PeakStatistics {
    /// None means the selected range did not intersect an actual input frame.
    pub actual_range: Option<FrameRange>,
    pub frames_per_channel: u64,
    pub channels: Arc<[PeakChannelStats]>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LevelChannelStats {
    pub sample_count: u64,
    /// Arithmetic mean and RMS in raw Q4.28 integer units.
    pub mean_raw: Measurement,
    pub rms_raw: Measurement,
    /// Normalized linear values use Q4.28 1.0 as unity.
    pub peak_linear: Measurement,
    pub dc_linear: Measurement,
    pub rms_linear: Measurement,
    pub peak_dbfs: Measurement,
    pub rms_dbfs: Measurement,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LevelStatistics {
    pub actual_range: Option<FrameRange>,
    pub channels: Arc<[LevelChannelStats]>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct WaveformBin {
    pub range: FrameRange,
    pub minimum: Sample,
    pub maximum: Sample,
}

#[derive(Clone, Debug, PartialEq)]
pub struct WaveformData {
    pub channel: usize,
    pub requested_range: Option<FrameRange>,
    pub actual_range: Option<FrameRange>,
    pub bins: Arc<[WaveformBin]>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AnalysisWindow {
    Rectangular,
    PeriodicHann,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SpectrumData {
    pub sample_rate: SampleRate,
    pub channel: usize,
    pub fft_size: usize,
    pub window: AnalysisWindow,
    pub actual_range: Option<FrameRange>,
    /// One-sided normalized linear magnitude, indexed by frequency bin.
    pub magnitudes: Arc<[f64]>,
}

impl SpectrumData {
    pub fn frequency_hz(&self, bin: usize) -> Option<f64> {
        (bin < self.magnitudes.len())
            .then(|| bin as f64 * f64::from(self.sample_rate.get()) / self.fft_size as f64)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SpectrogramData {
    pub sample_rate: SampleRate,
    pub channel: usize,
    pub fft_size: usize,
    pub hop_size: u64,
    pub window: AnalysisWindow,
    pub actual_range: Option<FrameRange>,
    /// Absolute frame coordinate of each window's first frame.
    pub window_starts: Arc<[FramePosition]>,
    /// Channel-major (one channel), then window-major, then frequency-bin.
    pub magnitudes: Arc<[f64]>,
    pub bins_per_window: usize,
}

impl SpectrogramData {
    pub fn frequency_hz(&self, bin: usize) -> Option<f64> {
        (bin < self.bins_per_window)
            .then(|| bin as f64 * f64::from(self.sample_rate.get()) / self.fft_size as f64)
    }
    pub fn window_center(&self, index: usize) -> Option<FramePosition> {
        self.window_starts
            .get(index)
            .and_then(|start| start.get().checked_add((self.fft_size / 2) as i64))
            .map(FramePosition::new)
    }
    pub fn magnitude(&self, window: usize, bin: usize) -> Option<f64> {
        if window >= self.window_starts.len() || bin >= self.bins_per_window {
            return None;
        }
        self.magnitudes
            .get(window.checked_mul(self.bins_per_window)?.checked_add(bin)?)
            .copied()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct AmplitudeDistributionBlock {
    pub range: FrameRange,
    pub sample_count: u64,
    pub percentile_10_linear: Measurement,
    pub percentile_95_linear: Measurement,
    pub noise_floor_dbfs: Measurement,
    pub dynamic_range_ratio: Measurement,
    pub dynamic_range_db: Measurement,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AmplitudeDistributionData {
    pub sample_rate: SampleRate,
    pub channels: Arc<[Arc<[AmplitudeDistributionBlock]>]>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LoudnessLayout {
    Mono,
    Stereo,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LoudnessPoint {
    /// Exclusive end of the complete window, in absolute sample frames.
    pub window_end: FramePosition,
    pub value_lufs: Measurement,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LoudnessData {
    pub actual_range: Option<FrameRange>,
    pub layout: LoudnessLayout,
    pub integrated_lufs: Measurement,
    pub momentary: Arc<[LoudnessPoint]>,
    pub short_term: Arc<[LoudnessPoint]>,
    pub loudness_range_lu: Measurement,
    /// EBU Tech 3341 notes that LRA is not stable in the first 60 seconds.
    pub loudness_range_stable: bool,
    pub true_peak_dbtp: Measurement,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PeakNormalizationInfo {
    pub source_peak_absolute_raw: u64,
    pub target_peak: Sample,
    pub scale_numerator: i32,
    pub scale_denominator: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum AnalysisData {
    Peaks(PeakStatistics),
    Levels(LevelStatistics),
    Waveform(WaveformData),
    Spectrum(SpectrumData),
    Spectrogram(SpectrogramData),
    NoiseFloor(AmplitudeDistributionData),
    DynamicRange(AmplitudeDistributionData),
    Loudness(LoudnessData),
    PeakNormalization(PeakNormalizationInfo),
}

impl AnalysisData {
    pub const fn kind(&self) -> AnalysisKind {
        match self {
            Self::Peaks(_) => AnalysisKind::Peaks,
            Self::Levels(_) => AnalysisKind::Levels,
            Self::Waveform(_) => AnalysisKind::Waveform,
            Self::Spectrum(_) => AnalysisKind::Spectrum,
            Self::Spectrogram(_) => AnalysisKind::Spectrogram,
            Self::NoiseFloor(_) => AnalysisKind::NoiseFloor,
            Self::DynamicRange(_) => AnalysisKind::DynamicRange,
            Self::Loudness(_) => AnalysisKind::Loudness,
            Self::PeakNormalization(_) => AnalysisKind::PeakNormalization,
        }
    }

    /// Hashes a stable, tagged, little-endian representation, not Rust layout.
    pub fn canonical_hash(&self) -> AudioHash {
        let mut h = Sha256::new();
        h.update(b"functone/analysis-result\0");
        h.update(1_u32.to_le_bytes());
        h.update([self.kind().tag()]);
        match self {
            Self::Peaks(data) => {
                put_range(&mut h, data.actual_range);
                h.update(data.frames_per_channel.to_le_bytes());
                h.update((data.channels.len() as u64).to_le_bytes());
                for channel in data.channels.iter() {
                    for sample in [channel.minimum, channel.maximum] {
                        h.update(sample.map_or(0, |v| v.raw()).to_le_bytes());
                        h.update([u8::from(sample.is_some())]);
                    }
                    h.update(channel.maximum_absolute_raw.unwrap_or(0).to_le_bytes());
                    match channel.first_peak_frame {
                        Some(position) => {
                            h.update([1]);
                            h.update(position.get().to_le_bytes());
                        }
                        None => h.update([0]),
                    }
                    for count in [
                        channel.above_nominal_full_scale_samples,
                        channel.internal_min_endpoint_samples,
                        channel.internal_max_endpoint_samples,
                        channel.pcm16_saturation_samples,
                        channel.pcm24_saturation_samples,
                    ] {
                        h.update(count.to_le_bytes());
                    }
                }
            }
            Self::Levels(data) => {
                put_range(&mut h, data.actual_range);
                h.update((data.channels.len() as u64).to_le_bytes());
                for channel in data.channels.iter() {
                    h.update(channel.sample_count.to_le_bytes());
                    for value in [
                        channel.mean_raw,
                        channel.rms_raw,
                        channel.peak_linear,
                        channel.dc_linear,
                        channel.rms_linear,
                        channel.peak_dbfs,
                        channel.rms_dbfs,
                    ] {
                        put_measurement(&mut h, value);
                    }
                }
            }
            Self::Waveform(data) => {
                h.update((data.channel as u64).to_le_bytes());
                put_range(&mut h, data.requested_range);
                put_range(&mut h, data.actual_range);
                h.update((data.bins.len() as u64).to_le_bytes());
                for bin in data.bins.iter() {
                    put_range(&mut h, Some(bin.range));
                    h.update(bin.minimum.raw().to_le_bytes());
                    h.update(bin.maximum.raw().to_le_bytes());
                }
            }
            Self::Spectrum(data) => {
                h.update(data.sample_rate.get().to_le_bytes());
                h.update((data.channel as u64).to_le_bytes());
                h.update((data.fft_size as u64).to_le_bytes());
                h.update([window_tag(data.window)]);
                put_range(&mut h, data.actual_range);
                put_floats(&mut h, &data.magnitudes);
            }
            Self::Spectrogram(data) => {
                h.update(data.sample_rate.get().to_le_bytes());
                h.update((data.channel as u64).to_le_bytes());
                h.update((data.fft_size as u64).to_le_bytes());
                h.update(data.hop_size.to_le_bytes());
                h.update([window_tag(data.window)]);
                put_range(&mut h, data.actual_range);
                h.update((data.window_starts.len() as u64).to_le_bytes());
                for start in data.window_starts.iter() {
                    h.update(start.get().to_le_bytes());
                }
                put_floats(&mut h, &data.magnitudes);
            }
            Self::NoiseFloor(data) | Self::DynamicRange(data) => {
                put_distribution_hash(&mut h, data);
            }
            Self::Loudness(data) => {
                put_range(&mut h, data.actual_range);
                h.update([match data.layout {
                    LoudnessLayout::Mono => 0,
                    LoudnessLayout::Stereo => 1,
                }]);
                put_measurement(&mut h, data.integrated_lufs);
                put_loudness_points(&mut h, &data.momentary);
                put_loudness_points(&mut h, &data.short_term);
                put_measurement(&mut h, data.loudness_range_lu);
                h.update([u8::from(data.loudness_range_stable)]);
                put_measurement(&mut h, data.true_peak_dbtp);
            }
            Self::PeakNormalization(data) => {
                h.update(data.source_peak_absolute_raw.to_le_bytes());
                h.update(data.target_peak.raw().to_le_bytes());
                h.update(data.scale_numerator.to_le_bytes());
                h.update(data.scale_denominator.to_le_bytes());
            }
        }
        h.finalize().into()
    }
}

fn put_range(h: &mut Sha256, range: Option<FrameRange>) {
    match range {
        Some(range) => {
            h.update([1]);
            h.update(range.start().get().to_le_bytes());
            h.update(range.end().get().to_le_bytes());
        }
        None => h.update([0]),
    }
}
fn put_measurement(h: &mut Sha256, value: Measurement) {
    match value {
        Measurement::Finite(v) => {
            h.update([0]);
            h.update(v.to_bits().to_le_bytes());
        }
        Measurement::NegativeInfinity => h.update([1]),
        Measurement::Unavailable => h.update([2]),
        Measurement::NotMeasured => h.update([3]),
    }
}
fn put_floats(h: &mut Sha256, values: &[f64]) {
    h.update((values.len() as u64).to_le_bytes());
    for value in values {
        h.update(value.to_bits().to_le_bytes());
    }
}
fn put_loudness_points(h: &mut Sha256, values: &[LoudnessPoint]) {
    h.update((values.len() as u64).to_le_bytes());
    for value in values {
        h.update(value.window_end.get().to_le_bytes());
        put_measurement(h, value.value_lufs);
    }
}
fn put_distribution_hash(h: &mut Sha256, data: &AmplitudeDistributionData) {
    h.update(data.sample_rate.get().to_le_bytes());
    h.update((data.channels.len() as u64).to_le_bytes());
    for channel in data.channels.iter() {
        h.update((channel.len() as u64).to_le_bytes());
        for block in channel.iter() {
            put_range(h, Some(block.range));
            h.update(block.sample_count.to_le_bytes());
            for value in [
                block.percentile_10_linear,
                block.percentile_95_linear,
                block.noise_floor_dbfs,
                block.dynamic_range_ratio,
                block.dynamic_range_db,
            ] {
                put_measurement(h, value);
            }
        }
    }
}
fn window_tag(window: AnalysisWindow) -> u8 {
    match window {
        AnalysisWindow::Rectangular => 0,
        AnalysisWindow::PeriodicHann => 1,
    }
}

fn input_range(audio: &PositionedAudio) -> Result<FrameRange, AnalysisError> {
    let start = audio.start();
    let frames =
        u64::try_from(audio.buffer().frame_count()).map_err(|_| AnalysisError::TooManyFrames)?;
    let end = start
        .checked_add(functone_core::FrameCount::new(frames))
        .ok_or(AnalysisError::PositionOverflow)?;
    FrameRange::new(start, end).ok_or(AnalysisError::InvalidRange)
}
fn selected_range(
    audio: &PositionedAudio,
    requested: Option<FrameRange>,
) -> Result<Option<FrameRange>, AnalysisError> {
    let input = input_range(audio)?;
    let scope = requested.unwrap_or(input);
    if scope.start() > scope.end() {
        return Err(AnalysisError::InvalidRange);
    }
    let start = scope.start().max(input.start());
    let end = scope.end().min(input.end());
    if start >= end {
        Ok(None)
    } else {
        Ok(FrameRange::new(start, end))
    }
}
fn sample_at(audio: &PositionedAudio, channel: usize, frame: FramePosition) -> Sample {
    let index = frame.get() as i128 - audio.start().get() as i128;
    usize::try_from(index)
        .ok()
        .and_then(|i| audio.buffer().channel(channel)?.get(i).copied())
        .unwrap_or(Sample::SILENCE)
}
fn selected_sample_count(range: Option<FrameRange>) -> u64 {
    range.map_or(0, |r| r.count().get())
}
fn dbfs(magnitude: f64) -> Measurement {
    if magnitude == 0.0 {
        Measurement::NegativeInfinity
    } else if magnitude.is_finite() && magnitude > 0.0 {
        Measurement::Finite(20.0 * magnitude.log10())
    } else {
        Measurement::Unavailable
    }
}
fn try_vec<T>(capacity: usize) -> Result<Vec<T>, AnalysisError> {
    let mut values = Vec::new();
    values
        .try_reserve_exact(capacity)
        .map_err(|_| AnalysisError::Allocation)?;
    Ok(values)
}

pub fn peak_statistics(
    audio: &PositionedAudio,
    requested: Option<FrameRange>,
) -> Result<PeakStatistics, AnalysisError> {
    check_channels(audio)?;
    let range = selected_range(audio, requested)?;
    let frames = selected_sample_count(range);
    let mut channels = try_vec(audio.buffer().channel_count())?;
    for channel in 0..audio.buffer().channel_count() {
        let (mut min, mut max, mut max_abs, mut peak_frame) = (None, None, None, None);
        let (mut above_full, mut min_end, mut max_end, mut sat16, mut sat24) =
            (0_u64, 0_u64, 0_u64, 0_u64, 0_u64);
        if let Some(range) = range {
            let samples = audio
                .buffer()
                .channel(channel)
                .ok_or(AnalysisError::InvalidChannel)?;
            let offset = usize::try_from(range.start().get() as i128 - audio.start().get() as i128)
                .map_err(|_| AnalysisError::PositionOverflow)?;
            let len =
                usize::try_from(range.count().get()).map_err(|_| AnalysisError::TooManyFrames)?;
            let end = offset
                .checked_add(len)
                .ok_or(AnalysisError::TooManyFrames)?;
            let slice = samples
                .get(offset..end)
                .ok_or(AnalysisError::InvalidRange)?;
            for (index, sample) in slice.iter().copied().enumerate() {
                min = Some(min.map_or(sample, |v: Sample| v.min(sample)));
                max = Some(max.map_or(sample, |v: Sample| v.max(sample)));
                let absolute = sample.raw().unsigned_abs() as u64;
                if max_abs.is_none_or(|v| absolute > v) {
                    max_abs = Some(absolute);
                    let pos = range
                        .start()
                        .get()
                        .checked_add(index as i64)
                        .ok_or(AnalysisError::PositionOverflow)?;
                    peak_frame = Some(FramePosition::new(pos));
                }
                above_full += u64::from(absolute > Q28_SCALE as u64);
                min_end += u64::from(sample.raw() == i32::MIN);
                max_end += u64::from(sample.raw() == i32::MAX);
                sat16 += u64::from(pcm_saturation(sample, 16));
                sat24 += u64::from(pcm_saturation(sample, 24));
            }
        }
        channels.push(PeakChannelStats {
            minimum: min,
            maximum: max,
            maximum_absolute_raw: max_abs,
            first_peak_frame: peak_frame,
            above_nominal_full_scale_samples: above_full,
            internal_min_endpoint_samples: min_end,
            internal_max_endpoint_samples: max_end,
            pcm16_saturation_samples: sat16,
            pcm24_saturation_samples: sat24,
        });
    }
    Ok(PeakStatistics {
        actual_range: range,
        frames_per_channel: frames,
        channels: channels.into(),
    })
}

fn pcm_saturation(sample: Sample, bits: u32) -> bool {
    let shift = if bits == 16 { 13 } else { 5 };
    let (min, max) = if bits == 16 {
        (i16::MIN as i128, i16::MAX as i128)
    } else {
        (-8_388_608_i128, 8_388_607_i128)
    };
    let raw = sample.raw() as i128;
    let d = 1_i128 << shift;
    let q = raw / d;
    let rem = raw % d;
    let twice = rem.abs() * 2;
    let rounded = if twice > d || (twice == d && q & 1 != 0) {
        q + if raw < 0 { -1 } else { 1 }
    } else {
        q
    };
    rounded < min || rounded > max
}

pub fn level_statistics(
    audio: &PositionedAudio,
    requested: Option<FrameRange>,
) -> Result<LevelStatistics, AnalysisError> {
    check_channels(audio)?;
    let range = selected_range(audio, requested)?;
    let count = selected_sample_count(range);
    let mut channels = try_vec(audio.buffer().channel_count())?;
    for channel in 0..audio.buffer().channel_count() {
        let mut sum = 0_i128;
        let mut squares = 0_u128;
        let mut peak = 0_u64;
        if let Some(range) = range {
            let samples = audio
                .buffer()
                .channel(channel)
                .ok_or(AnalysisError::InvalidChannel)?;
            let offset = usize::try_from(range.start().get() as i128 - audio.start().get() as i128)
                .map_err(|_| AnalysisError::PositionOverflow)?;
            let len = usize::try_from(count).map_err(|_| AnalysisError::TooManyFrames)?;
            let end = offset
                .checked_add(len)
                .ok_or(AnalysisError::TooManyFrames)?;
            for sample in samples
                .get(offset..end)
                .ok_or(AnalysisError::InvalidRange)?
            {
                let raw = i128::from(sample.raw());
                sum = sum.checked_add(raw).ok_or(AnalysisError::TooManyFrames)?;
                let abs = sample.raw().unsigned_abs() as u128;
                peak = peak.max(abs as u64);
                squares = squares
                    .checked_add(abs.checked_mul(abs).ok_or(AnalysisError::TooManyFrames)?)
                    .ok_or(AnalysisError::TooManyFrames)?;
            }
        }
        let (mean_raw, rms_raw, peak_linear, dc_linear, rms_linear, peak_dbfs, rms_dbfs) =
            if count == 0 {
                (
                    Measurement::Unavailable,
                    Measurement::Unavailable,
                    Measurement::Unavailable,
                    Measurement::Unavailable,
                    Measurement::Unavailable,
                    Measurement::Unavailable,
                    Measurement::Unavailable,
                )
            } else {
                let mean = sum as f64 / count as f64;
                let rms = ((squares as f64) / count as f64).sqrt();
                let peak_value = peak as f64 / Q28_SCALE as f64;
                let dc = mean / Q28_SCALE as f64;
                let rms_value = rms / Q28_SCALE as f64;
                (
                    Measurement::Finite(mean),
                    Measurement::Finite(rms),
                    Measurement::Finite(peak_value),
                    Measurement::Finite(dc),
                    Measurement::Finite(rms_value),
                    dbfs(peak_value),
                    dbfs(rms_value),
                )
            };
        channels.push(LevelChannelStats {
            sample_count: count,
            mean_raw,
            rms_raw,
            peak_linear,
            dc_linear,
            rms_linear,
            peak_dbfs,
            rms_dbfs,
        });
    }
    Ok(LevelStatistics {
        actual_range: range,
        channels: channels.into(),
    })
}

pub fn waveform_reduce(
    audio: &PositionedAudio,
    channel: usize,
    requested: Option<FrameRange>,
    bin_frames: u64,
) -> Result<WaveformData, AnalysisError> {
    check_channels(audio)?;
    if channel >= audio.buffer().channel_count() {
        return Err(AnalysisError::InvalidChannel);
    }
    if bin_frames == 0 {
        return Err(AnalysisError::InvalidBinSize);
    }
    let range = selected_range(audio, requested)?;
    let count = selected_sample_count(range);
    let bins_len = if count == 0 {
        0
    } else {
        usize::try_from((count - 1) / bin_frames + 1).map_err(|_| AnalysisError::TooManyValues)?
    };
    if bins_len > MAX_ANALYSIS_VALUES {
        return Err(AnalysisError::TooManyValues);
    }
    let mut bins = try_vec(bins_len)?;
    if let Some(range) = range {
        let mut start = range.start().get();
        while start < range.end().get() {
            let end = (start as i128 + bin_frames as i128).min(range.end().get() as i128) as i64;
            let first = sample_at(audio, channel, FramePosition::new(start));
            let mut min = first;
            let mut max = first;
            for pos in (start + 1)..end {
                let s = sample_at(audio, channel, FramePosition::new(pos));
                min = min.min(s);
                max = max.max(s);
            }
            bins.push(WaveformBin {
                range: FrameRange::new(FramePosition::new(start), FramePosition::new(end))
                    .ok_or(AnalysisError::InvalidRange)?,
                minimum: min,
                maximum: max,
            });
            start = end;
        }
    }
    Ok(WaveformData {
        channel,
        requested_range: requested,
        actual_range: range,
        bins: bins.into(),
    })
}

pub fn spectrum(
    audio: &PositionedAudio,
    sample_rate: SampleRate,
    channel: usize,
    requested: Option<FrameRange>,
    fft_size: usize,
    window: AnalysisWindow,
) -> Result<SpectrumData, AnalysisError> {
    check_channels(audio)?;
    if channel >= audio.buffer().channel_count() {
        return Err(AnalysisError::InvalidChannel);
    }
    validate_fft_size(fft_size)?;
    let range = selected_range(audio, requested)?;
    let frames = selected_sample_count(range);
    if frames > fft_size as u64 {
        return Err(AnalysisError::TooManyFrames);
    }
    let magnitudes = fft_window(audio, channel, range, fft_size, window)?;
    Ok(SpectrumData {
        sample_rate,
        channel,
        fft_size,
        window,
        actual_range: range,
        magnitudes: magnitudes.into(),
    })
}

pub fn spectrogram(
    audio: &PositionedAudio,
    sample_rate: SampleRate,
    channel: usize,
    requested: Option<FrameRange>,
    fft_size: usize,
    hop_size: u64,
    window: AnalysisWindow,
) -> Result<SpectrogramData, AnalysisError> {
    check_channels(audio)?;
    if channel >= audio.buffer().channel_count() {
        return Err(AnalysisError::InvalidChannel);
    }
    validate_fft_size(fft_size)?;
    if hop_size == 0 {
        return Err(AnalysisError::InvalidHopSize);
    }
    let range = selected_range(audio, requested)?;
    let count = selected_sample_count(range);
    let windows = if count == 0 {
        0
    } else {
        (count - 1) / hop_size + 1
    };
    let windows = usize::try_from(windows).map_err(|_| AnalysisError::TooManyWindows)?;
    if windows > MAX_SPECTROGRAM_WINDOWS {
        return Err(AnalysisError::TooManyWindows);
    }
    let bins = fft_size / 2 + 1;
    let values_len = windows
        .checked_mul(bins)
        .ok_or(AnalysisError::TooManyValues)?;
    if values_len > MAX_ANALYSIS_VALUES {
        return Err(AnalysisError::TooManyValues);
    }
    let mut starts = try_vec(windows)?;
    let mut output = try_vec(values_len)?;
    if let Some(range) = range {
        let mut planner = FftPlanner::<f64>::new();
        let fft = planner.plan_fft_forward(fft_size);
        let weights = make_window(fft_size, window)?;
        let scale = weights.iter().sum::<f64>();
        if !scale.is_finite() || scale <= 0.0 {
            return Err(AnalysisError::NonFiniteResult);
        }
        let mut offset = 0_u64;
        while offset < range.count().get() {
            let pos = range
                .start()
                .get()
                .checked_add(i64::try_from(offset).map_err(|_| AnalysisError::PositionOverflow)?)
                .ok_or(AnalysisError::PositionOverflow)?;
            starts.push(FramePosition::new(pos));
            let mags = fft_window_with(
                audio,
                channel,
                FramePosition::new(pos),
                Some(range.end()),
                fft_size,
                FftWindowContext {
                    weights: &weights,
                    coherent_gain: scale,
                    fft: &*fft,
                },
            )?;
            output.extend_from_slice(&mags);
            if range.count().get() - offset <= hop_size {
                break;
            }
            offset = offset
                .checked_add(hop_size)
                .ok_or(AnalysisError::PositionOverflow)?;
        }
    }
    Ok(SpectrogramData {
        sample_rate,
        channel,
        fft_size,
        hop_size,
        window,
        actual_range: range,
        window_starts: starts.into(),
        magnitudes: output.into(),
        bins_per_window: bins,
    })
}

fn validate_fft_size(fft_size: usize) -> Result<(), AnalysisError> {
    if !(2..=MAX_FFT_SIZE).contains(&fft_size) {
        return Err(AnalysisError::InvalidFftSize);
    }
    Ok(())
}
fn check_channels(audio: &PositionedAudio) -> Result<(), AnalysisError> {
    if audio.buffer().channel_count() > MAX_ANALYSIS_CHANNELS {
        return Err(AnalysisError::TooManyChannels);
    }
    Ok(())
}
fn make_window(size: usize, window: AnalysisWindow) -> Result<Vec<f64>, AnalysisError> {
    let mut values = try_vec(size)?;
    for n in 0..size {
        let value = match window {
            AnalysisWindow::Rectangular => 1.0,
            AnalysisWindow::PeriodicHann => {
                0.5 - 0.5 * (2.0 * std::f64::consts::PI * n as f64 / size as f64).cos()
            }
        };
        values.push(value);
    }
    Ok(values)
}
fn fft_window(
    audio: &PositionedAudio,
    channel: usize,
    range: Option<FrameRange>,
    size: usize,
    window: AnalysisWindow,
) -> Result<Vec<f64>, AnalysisError> {
    let weights = make_window(size, window)?;
    let scale = weights.iter().sum::<f64>();
    let mut planner = FftPlanner::<f64>::new();
    let fft = planner.plan_fft_forward(size);
    let start = range.map_or(audio.start(), FrameRange::start);
    let end = range.map(FrameRange::end).or(Some(start));
    fft_window_with(
        audio,
        channel,
        start,
        end,
        size,
        FftWindowContext {
            weights: &weights,
            coherent_gain: scale,
            fft: &*fft,
        },
    )
}
struct FftWindowContext<'a> {
    weights: &'a [f64],
    coherent_gain: f64,
    fft: &'a dyn rustfft::Fft<f64>,
}
fn fft_window_with(
    audio: &PositionedAudio,
    channel: usize,
    start: FramePosition,
    selected_end: Option<FramePosition>,
    size: usize,
    context: FftWindowContext<'_>,
) -> Result<Vec<f64>, AnalysisError> {
    let mut data = try_vec(size)?;
    for (i, weight) in context.weights.iter().copied().enumerate() {
        let pos = match start.get().checked_add(i as i64) {
            Some(p) => FramePosition::new(p),
            None => return Err(AnalysisError::PositionOverflow),
        };
        let sample = if selected_end.is_some_and(|end| pos >= end) {
            Sample::SILENCE
        } else {
            sample_at(audio, channel, pos)
        };
        data.push(Complex::new(sample.to_f64() * weight, 0.0));
    }
    context.fft.process(&mut data);
    let mut bins = try_vec(size / 2 + 1)?;
    for (k, value) in data.iter().take(size / 2 + 1).enumerate() {
        let mut magnitude = value.norm() / context.coherent_gain;
        if k != 0 && !(size % 2 == 0 && k == size / 2) {
            magnitude *= 2.0;
        }
        if !magnitude.is_finite() {
            return Err(AnalysisError::NonFiniteResult);
        }
        bins.push(magnitude);
    }
    Ok(bins)
}

pub fn amplitude_distribution(
    audio: &PositionedAudio,
    sample_rate: SampleRate,
    requested: Option<FrameRange>,
) -> Result<AmplitudeDistributionData, AnalysisError> {
    check_channels(audio)?;
    let range = selected_range(audio, requested)?;
    let block_frames = u64::from(sample_rate.get());
    let count = selected_sample_count(range);
    if count > MAX_ANALYSIS_VALUES as u64 {
        return Err(AnalysisError::TooManyFrames);
    }
    let blocks_per_channel = if count == 0 {
        0
    } else {
        (count - 1) / block_frames + 1
    };
    if blocks_per_channel
        .checked_mul(audio.buffer().channel_count() as u64)
        .ok_or(AnalysisError::TooManyValues)?
        > MAX_ANALYSIS_VALUES as u64
    {
        return Err(AnalysisError::TooManyValues);
    }
    let mut channels = try_vec(audio.buffer().channel_count())?;
    for channel in 0..audio.buffer().channel_count() {
        let mut blocks = try_vec(
            usize::try_from(blocks_per_channel).map_err(|_| AnalysisError::TooManyValues)?,
        )?;
        if let Some(range) = range {
            let mut offset = 0_u64;
            while offset < count {
                let len = block_frames.min(count - offset);
                let start = range
                    .start()
                    .get()
                    .checked_add(
                        i64::try_from(offset).map_err(|_| AnalysisError::PositionOverflow)?,
                    )
                    .ok_or(AnalysisError::PositionOverflow)?;
                let end = start
                    .checked_add(i64::try_from(len).map_err(|_| AnalysisError::PositionOverflow)?)
                    .ok_or(AnalysisError::PositionOverflow)?;
                let mut magnitudes =
                    try_vec(usize::try_from(len).map_err(|_| AnalysisError::TooManyFrames)?)?;
                for p in start..end {
                    magnitudes.push(
                        sample_at(audio, channel, FramePosition::new(p))
                            .to_f64()
                            .abs(),
                    );
                }
                magnitudes.sort_by(f64::total_cmp);
                let p10 = percentile_nearest_rank(&magnitudes, 10);
                let p95 = percentile_nearest_rank(&magnitudes, 95);
                let all_zero = p95 == 0.0;
                let floor_db = dbfs(p10);
                let ratio = if p10 > 0.0 {
                    Measurement::Finite(p95 / p10)
                } else {
                    Measurement::Unavailable
                };
                let db = if p10 > 0.0 {
                    Measurement::Finite(20.0 * (p95 / p10).log10())
                } else {
                    Measurement::Unavailable
                };
                blocks.push(AmplitudeDistributionBlock {
                    range: FrameRange::new(FramePosition::new(start), FramePosition::new(end))
                        .ok_or(AnalysisError::InvalidRange)?,
                    sample_count: len,
                    percentile_10_linear: Measurement::Finite(p10),
                    percentile_95_linear: if all_zero {
                        Measurement::Finite(0.0)
                    } else {
                        Measurement::Finite(p95)
                    },
                    noise_floor_dbfs: floor_db,
                    dynamic_range_ratio: ratio,
                    dynamic_range_db: db,
                });
                offset = offset
                    .checked_add(len)
                    .ok_or(AnalysisError::PositionOverflow)?;
            }
        }
        channels.push(Arc::<[AmplitudeDistributionBlock]>::from(blocks));
    }
    Ok(AmplitudeDistributionData {
        sample_rate,
        channels: channels.into(),
    })
}
fn percentile_nearest_rank(sorted: &[f64], percentile: usize) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let rank = (percentile * sorted.len()).div_ceil(100).max(1);
    sorted[rank - 1]
}

fn round_div_even(numerator: i128, denominator: i128) -> i128 {
    let q = numerator / denominator;
    let remainder = numerator % denominator;
    let twice = remainder.abs() * 2;
    if twice > denominator || (twice == denominator && q & 1 != 0) {
        q + if numerator < 0 { -1 } else { 1 }
    } else {
        q
    }
}

pub fn peak_normalize(
    audio: &PositionedAudio,
    target_peak: Sample,
) -> Result<(PositionedAudio, PeakNormalizationInfo), AnalysisError> {
    check_channels(audio)?;
    if target_peak.raw() <= 0 {
        return Err(AnalysisError::InvalidNormalizationTarget);
    }
    let mut peak = 0_u64;
    for channel in 0..audio.buffer().channel_count() {
        for sample in audio
            .buffer()
            .channel(channel)
            .ok_or(AnalysisError::InvalidChannel)?
        {
            peak = peak.max(sample.raw().unsigned_abs() as u64);
        }
    }
    let mut channels = try_vec(audio.buffer().channel_count())?;
    for input in 0..audio.buffer().channel_count() {
        let source = audio
            .buffer()
            .channel(input)
            .ok_or(AnalysisError::InvalidChannel)?;
        let mut output = try_vec(source.len())?;
        for sample in source {
            let raw = if peak == 0 {
                i128::from(sample.raw())
            } else {
                round_div_even(
                    i128::from(sample.raw()) * i128::from(target_peak.raw()),
                    i128::from(peak),
                )
            };
            output.push(Sample::from_raw(
                raw.clamp(i32::MIN as i128, i32::MAX as i128) as i32,
            ));
        }
        channels.push(output);
    }
    let normalized = PositionedAudio::new(
        audio.start(),
        functone_core::AudioBuffer::from_channels(channels)
            .map_err(|_| AnalysisError::Allocation)?,
    )
    .ok_or(AnalysisError::PositionOverflow)?;
    Ok((
        normalized,
        PeakNormalizationInfo {
            source_peak_absolute_raw: peak,
            target_peak,
            scale_numerator: if peak == 0 { 1 } else { target_peak.raw() },
            scale_denominator: if peak == 0 { 1 } else { peak },
        },
    ))
}

fn map_range_frames(
    audio: &PositionedAudio,
    requested: Option<FrameRange>,
) -> Result<(Option<FrameRange>, u64), AnalysisError> {
    let range = selected_range(audio, requested)?;
    Ok((range, selected_sample_count(range)))
}

pub fn loudness(
    audio: &PositionedAudio,
    sample_rate: SampleRate,
    requested: Option<FrameRange>,
    layout: LoudnessLayout,
) -> Result<LoudnessData, AnalysisError> {
    check_channels(audio)?;
    let expected_channels = match layout {
        LoudnessLayout::Mono => 1,
        LoudnessLayout::Stereo => 2,
    };
    if audio.buffer().channel_count() != expected_channels {
        return Err(AnalysisError::InvalidChannelLayout);
    }
    let (range, frames) = map_range_frames(audio, requested)?;
    let frames_usize = usize::try_from(frames).map_err(|_| AnalysisError::TooManyFrames)?;
    if frames_usize
        .checked_mul(expected_channels)
        .ok_or(AnalysisError::TooManyValues)?
        > MAX_ANALYSIS_VALUES
    {
        return Err(AnalysisError::TooManyValues);
    }
    let fs = f64::from(sample_rate.get());
    let rate_u64 = u64::from(sample_rate.get());
    let momentary_n = usize::try_from(round_unsigned_ratio_even(rate_u64 * 2, 5))
        .map_err(|_| AnalysisError::TooManyFrames)?
        .max(1);
    let short_n = usize::try_from(
        rate_u64
            .checked_mul(3)
            .ok_or(AnalysisError::TooManyFrames)?,
    )
    .map_err(|_| AnalysisError::TooManyFrames)?
    .max(1);
    let hop = usize::try_from(round_unsigned_ratio_even(rate_u64, 10))
        .map_err(|_| AnalysisError::TooManyFrames)?
        .max(1);
    let mut weighted = try_vec(frames_usize)?;
    if let Some(range) = range {
        let (shelf, highpass) = k_weighting_coefficients(fs)?;
        let mut states = [[FilterState::default(); 2]; 2];
        for offset in 0..frames_usize {
            let absolute = range
                .start()
                .get()
                .checked_add(offset as i64)
                .ok_or(AnalysisError::PositionOverflow)?;
            let mut energy = 0.0;
            for (channel, state) in states.iter_mut().enumerate().take(expected_channels) {
                let input = sample_at(audio, channel, FramePosition::new(absolute)).to_f64();
                let first = state[0].process(input, shelf);
                let second = state[1].process(first, highpass);
                energy += second * second;
            }
            if !energy.is_finite() {
                return Err(AnalysisError::NonFiniteResult);
            }
            weighted.push(energy);
        }
    }
    let momentary = loudness_curve(&weighted, momentary_n, hop, range)?;
    let short_term = loudness_curve(&weighted, short_n, hop, range)?;
    let integrated_blocks = block_energies(&weighted, momentary_n, hop);
    let integrated = integrated_loudness(&integrated_blocks);
    let lra_blocks = block_energies(&weighted, short_n, hop);
    let lra = loudness_range(&lra_blocks);
    Ok(LoudnessData {
        actual_range: range,
        layout,
        integrated_lufs: integrated,
        momentary: momentary.into(),
        short_term: short_term.into(),
        loudness_range_lu: lra,
        loudness_range_stable: frames >= rate_u64.saturating_mul(60),
        true_peak_dbtp: Measurement::NotMeasured,
    })
}

fn round_unsigned_ratio_even(numerator: u64, denominator: u64) -> u64 {
    let quotient = numerator / denominator;
    let remainder = numerator % denominator;
    match remainder.saturating_mul(2).cmp(&denominator) {
        core::cmp::Ordering::Greater => quotient + 1,
        core::cmp::Ordering::Equal if quotient % 2 == 1 => quotient + 1,
        _ => quotient,
    }
}

#[derive(Clone, Copy, Default)]
struct FilterState {
    x1: f64,
    x2: f64,
    y1: f64,
    y2: f64,
}
#[derive(Clone, Copy)]
struct Coefficients {
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
}
impl FilterState {
    fn process(&mut self, x: f64, c: Coefficients) -> f64 {
        let y = c.b0 * x + c.b1 * self.x1 + c.b2 * self.x2 - c.a1 * self.y1 - c.a2 * self.y2;
        self.x2 = self.x1;
        self.x1 = x;
        self.y2 = self.y1;
        self.y1 = y;
        y
    }
}
fn k_weighting_coefficients(fs: f64) -> Result<(Coefficients, Coefficients), AnalysisError> {
    let shelf = rbj_high_shelf(fs, 1681.974450955533, 3.999843853973347, 0.7071752369554196)?;
    let highpass = rbj_highpass(fs, 38.13547087602444, 0.5003270373238773)?;
    Ok((shelf, highpass))
}
fn rbj_highpass(fs: f64, f0: f64, q: f64) -> Result<Coefficients, AnalysisError> {
    if !fs.is_finite() || f0 <= 0.0 || f0 >= fs * 0.5 {
        return Err(AnalysisError::InvalidSampleRate);
    }
    let w = 2.0 * std::f64::consts::PI * f0 / fs;
    let alpha = w.sin() / (2.0 * q);
    let a0 = 1.0 + alpha;
    Ok(Coefficients {
        b0: (1.0 + w.cos()) / (2.0 * a0),
        b1: -(1.0 + w.cos()) / a0,
        b2: (1.0 + w.cos()) / (2.0 * a0),
        a1: -2.0 * w.cos() / a0,
        a2: (1.0 - alpha) / a0,
    })
}
fn rbj_high_shelf(
    fs: f64,
    f0: f64,
    gain_db: f64,
    slope: f64,
) -> Result<Coefficients, AnalysisError> {
    if !fs.is_finite() || f0 <= 0.0 || f0 >= fs * 0.5 {
        return Err(AnalysisError::InvalidSampleRate);
    }
    let a = 10.0_f64.powf(gain_db / 40.0);
    let w = 2.0 * std::f64::consts::PI * f0 / fs;
    let cw = w.cos();
    let sw = w.sin();
    let alpha = sw * 0.5 * (((a + 1.0 / a) * (1.0 / slope - 1.0) + 2.0).max(0.0)).sqrt();
    let beta = 2.0 * a.sqrt() * alpha;
    let a0 = (a + 1.0) - (a - 1.0) * cw + beta;
    let c = Coefficients {
        b0: a * ((a + 1.0) + (a - 1.0) * cw + beta) / a0,
        b1: -2.0 * a * ((a - 1.0) + (a + 1.0) * cw) / a0,
        b2: a * ((a + 1.0) + (a - 1.0) * cw - beta) / a0,
        a1: 2.0 * ((a - 1.0) - (a + 1.0) * cw) / a0,
        a2: ((a + 1.0) - (a - 1.0) * cw - beta) / a0,
    };
    if [c.b0, c.b1, c.b2, c.a1, c.a2].iter().all(|v| v.is_finite()) {
        Ok(c)
    } else {
        Err(AnalysisError::NonFiniteResult)
    }
}
fn block_energies(values: &[f64], block_size: usize, hop: usize) -> Vec<f64> {
    if values.len() < block_size {
        return Vec::new();
    }
    let mut output = Vec::with_capacity((values.len() - block_size) / hop + 1);
    let mut start = 0;
    while start + block_size <= values.len() {
        output.push(values[start..start + block_size].iter().sum::<f64>() / block_size as f64);
        start += hop;
    }
    output
}
fn energy_lufs(energy: f64) -> Measurement {
    if energy <= 0.0 {
        Measurement::NegativeInfinity
    } else {
        Measurement::Finite(-0.691 + 10.0 * energy.log10())
    }
}
fn loudness_curve(
    values: &[f64],
    size: usize,
    hop: usize,
    range: Option<FrameRange>,
) -> Result<Vec<LoudnessPoint>, AnalysisError> {
    let Some(range) = range else {
        return Ok(Vec::new());
    };
    let energies = block_energies(values, size, hop);
    let mut output = try_vec(energies.len())?;
    for (index, energy) in energies.into_iter().enumerate() {
        let offset = index
            .checked_mul(hop)
            .and_then(|v| v.checked_add(size))
            .ok_or(AnalysisError::PositionOverflow)?;
        let end = range
            .start()
            .get()
            .checked_add(i64::try_from(offset).map_err(|_| AnalysisError::PositionOverflow)?)
            .ok_or(AnalysisError::PositionOverflow)?;
        output.push(LoudnessPoint {
            window_end: FramePosition::new(end),
            value_lufs: energy_lufs(energy),
        });
    }
    Ok(output)
}
fn integrated_loudness(blocks: &[f64]) -> Measurement {
    if blocks.is_empty() {
        return Measurement::Unavailable;
    }
    let threshold = 10.0_f64.powf((-70.0 + 0.691) / 10.0);
    let absolute: Vec<_> = blocks.iter().copied().filter(|e| *e > threshold).collect();
    if absolute.is_empty() {
        return Measurement::NegativeInfinity;
    }
    let abs_mean = absolute.iter().sum::<f64>() / absolute.len() as f64;
    let relative_threshold = abs_mean * 10.0_f64.powf(-10.0 / 10.0);
    let gated: Vec<_> = absolute
        .into_iter()
        .filter(|e| *e > relative_threshold)
        .collect();
    if gated.is_empty() {
        Measurement::NegativeInfinity
    } else {
        energy_lufs(gated.iter().sum::<f64>() / gated.len() as f64)
    }
}
fn loudness_range(blocks: &[f64]) -> Measurement {
    if blocks.is_empty() {
        return Measurement::Unavailable;
    }
    let abs_gate = 10.0_f64.powf((-70.0 + 0.691) / 10.0);
    let absolute: Vec<_> = blocks.iter().copied().filter(|e| *e > abs_gate).collect();
    if absolute.is_empty() {
        return Measurement::NegativeInfinity;
    }
    let base = absolute.iter().sum::<f64>() / absolute.len() as f64;
    let relative_gate = base * 10.0_f64.powf(-20.0 / 10.0);
    let mut levels: Vec<f64> = absolute
        .into_iter()
        .filter(|e| *e > relative_gate)
        .map(|e| -0.691 + 10.0 * e.log10())
        .collect();
    if levels.len() < 2 {
        return Measurement::Unavailable;
    }
    levels.sort_by(f64::total_cmp);
    let low = percentile_nearest_rank(&levels, 10);
    let high = percentile_nearest_rank(&levels, 95);
    Measurement::Finite(high - low)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AnalysisControlField {
    PeakLinear,
    RmsLinear,
    DcLinear,
}

#[derive(Clone, Debug, PartialEq)]
pub enum AnalysisNodeSpec {
    Peaks {
        range: Option<FrameRange>,
    },
    Levels {
        range: Option<FrameRange>,
    },
    Waveform {
        channel: usize,
        range: Option<FrameRange>,
        bin_frames: u64,
    },
    Spectrum {
        sample_rate: SampleRate,
        channel: usize,
        range: Option<FrameRange>,
        fft_size: usize,
        window: AnalysisWindow,
    },
    Spectrogram {
        sample_rate: SampleRate,
        channel: usize,
        range: Option<FrameRange>,
        fft_size: usize,
        hop_size: u64,
        window: AnalysisWindow,
    },
    NoiseFloor {
        sample_rate: SampleRate,
        range: Option<FrameRange>,
    },
    DynamicRange {
        sample_rate: SampleRate,
        range: Option<FrameRange>,
    },
    Loudness {
        sample_rate: SampleRate,
        range: Option<FrameRange>,
        layout: LoudnessLayout,
    },
}

impl AnalysisNodeSpec {
    pub const fn output_kind(&self) -> AnalysisKind {
        match self {
            Self::Peaks { .. } => AnalysisKind::Peaks,
            Self::Levels { .. } => AnalysisKind::Levels,
            Self::Waveform { .. } => AnalysisKind::Waveform,
            Self::Spectrum { .. } => AnalysisKind::Spectrum,
            Self::Spectrogram { .. } => AnalysisKind::Spectrogram,
            Self::NoiseFloor { .. } => AnalysisKind::NoiseFloor,
            Self::DynamicRange { .. } => AnalysisKind::DynamicRange,
            Self::Loudness { .. } => AnalysisKind::Loudness,
        }
    }
    pub const fn reproducibility(&self) -> crate::Reproducibility {
        match self {
            Self::Peaks { .. } | Self::Waveform { .. } => crate::Reproducibility::Exact,
            Self::Levels { .. }
            | Self::Spectrum { .. }
            | Self::Spectrogram { .. }
            | Self::NoiseFloor { .. }
            | Self::DynamicRange { .. }
            | Self::Loudness { .. } => crate::Reproducibility::Pure,
        }
    }
    pub fn canonical_parameters(&self) -> Vec<u8> {
        let mut bytes = Vec::new();
        bytes.push(self.output_kind().tag());
        let range = match self {
            Self::Peaks { range }
            | Self::Levels { range }
            | Self::Waveform { range, .. }
            | Self::Spectrum { range, .. }
            | Self::Spectrogram { range, .. }
            | Self::NoiseFloor { range, .. }
            | Self::DynamicRange { range, .. }
            | Self::Loudness { range, .. } => *range,
        };
        match range {
            Some(range) => {
                bytes.push(1);
                bytes.extend_from_slice(&range.start().get().to_le_bytes());
                bytes.extend_from_slice(&range.end().get().to_le_bytes());
            }
            None => bytes.push(0),
        }
        match self {
            Self::Peaks { .. } | Self::Levels { .. } => {}
            Self::Waveform {
                channel,
                bin_frames,
                ..
            } => {
                bytes.extend_from_slice(&(*channel as u64).to_le_bytes());
                bytes.extend_from_slice(&bin_frames.to_le_bytes());
            }
            Self::Spectrum {
                sample_rate,
                channel,
                fft_size,
                window,
                ..
            } => {
                bytes.extend_from_slice(&sample_rate.get().to_le_bytes());
                bytes.extend_from_slice(&(*channel as u64).to_le_bytes());
                bytes.extend_from_slice(&(*fft_size as u64).to_le_bytes());
                bytes.push(window_tag(*window));
            }
            Self::Spectrogram {
                sample_rate,
                channel,
                fft_size,
                hop_size,
                window,
                ..
            } => {
                bytes.extend_from_slice(&sample_rate.get().to_le_bytes());
                bytes.extend_from_slice(&(*channel as u64).to_le_bytes());
                bytes.extend_from_slice(&(*fft_size as u64).to_le_bytes());
                bytes.extend_from_slice(&hop_size.to_le_bytes());
                bytes.push(window_tag(*window));
            }
            Self::NoiseFloor { sample_rate, .. } | Self::DynamicRange { sample_rate, .. } => {
                bytes.extend_from_slice(&sample_rate.get().to_le_bytes())
            }
            Self::Loudness {
                sample_rate,
                layout,
                ..
            } => {
                bytes.extend_from_slice(&sample_rate.get().to_le_bytes());
                bytes.push(match layout {
                    LoudnessLayout::Mono => 0,
                    LoudnessLayout::Stereo => 1,
                });
            }
        }
        bytes
    }
    pub(crate) fn render(&self, audio: &PositionedAudio) -> Result<AnalysisData, AnalysisError> {
        match self {
            Self::Peaks { range } => peak_statistics(audio, *range).map(AnalysisData::Peaks),
            Self::Levels { range } => level_statistics(audio, *range).map(AnalysisData::Levels),
            Self::Waveform {
                channel,
                range,
                bin_frames,
            } => waveform_reduce(audio, *channel, *range, *bin_frames).map(AnalysisData::Waveform),
            Self::Spectrum {
                sample_rate,
                channel,
                range,
                fft_size,
                window,
            } => spectrum(audio, *sample_rate, *channel, *range, *fft_size, *window)
                .map(AnalysisData::Spectrum),
            Self::Spectrogram {
                sample_rate,
                channel,
                range,
                fft_size,
                hop_size,
                window,
            } => spectrogram(
                audio,
                *sample_rate,
                *channel,
                *range,
                *fft_size,
                *hop_size,
                *window,
            )
            .map(AnalysisData::Spectrogram),
            Self::NoiseFloor { sample_rate, range } => {
                amplitude_distribution(audio, *sample_rate, *range).map(AnalysisData::NoiseFloor)
            }
            Self::DynamicRange { sample_rate, range } => {
                amplitude_distribution(audio, *sample_rate, *range).map(AnalysisData::DynamicRange)
            }
            Self::Loudness {
                sample_rate,
                range,
                layout,
            } => loudness(audio, *sample_rate, *range, *layout).map(AnalysisData::Loudness),
        }
    }
}

pub fn measure_reproducibility(data: &AnalysisData) -> crate::Reproducibility {
    match data {
        AnalysisData::Peaks(_) | AnalysisData::Waveform(_) | AnalysisData::PeakNormalization(_) => {
            crate::Reproducibility::Exact
        }
        AnalysisData::Levels(_)
        | AnalysisData::Spectrum(_)
        | AnalysisData::Spectrogram(_)
        | AnalysisData::NoiseFloor(_)
        | AnalysisData::DynamicRange(_)
        | AnalysisData::Loudness(_) => crate::Reproducibility::Pure,
    }
}

pub fn analysis_to_control(
    data: &AnalysisData,
    channel: usize,
    field: AnalysisControlField,
) -> Result<crate::ControlSignal, AnalysisError> {
    let value = match (data, field) {
        (AnalysisData::Levels(stats), AnalysisControlField::PeakLinear) => {
            stats.channels.get(channel).map(|v| v.peak_linear)
        }
        (AnalysisData::Levels(stats), AnalysisControlField::RmsLinear) => {
            stats.channels.get(channel).map(|v| v.rms_linear)
        }
        (AnalysisData::Levels(stats), AnalysisControlField::DcLinear) => {
            stats.channels.get(channel).map(|v| v.dc_linear)
        }
        (AnalysisData::Peaks(stats), AnalysisControlField::PeakLinear) => stats
            .channels
            .get(channel)
            .map(|v| match v.maximum_absolute_raw {
                Some(raw) => Measurement::Finite(raw as f64 / Q28_SCALE as f64),
                None => Measurement::Unavailable,
            }),
        _ => return Err(AnalysisError::TypeMismatch),
    }
    .ok_or(AnalysisError::InvalidChannel)?;
    match value {
        Measurement::Finite(value) => {
            crate::ControlSignal::constant(value).map_err(|_| AnalysisError::NonFiniteResult)
        }
        Measurement::NegativeInfinity | Measurement::Unavailable | Measurement::NotMeasured => {
            Err(AnalysisError::MissingValue)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use functone_core::AudioBuffer;

    fn positioned(start: i64, channels: Vec<Vec<i32>>) -> PositionedAudio {
        PositionedAudio::new(
            FramePosition::new(start),
            AudioBuffer::from_channels(
                channels
                    .into_iter()
                    .map(|channel| channel.into_iter().map(Sample::from_raw).collect())
                    .collect(),
            )
            .unwrap(),
        )
        .unwrap()
    }
    fn rate() -> SampleRate {
        SampleRate::new(8).unwrap()
    }

    #[test]
    fn exact_peaks_range_and_endpoints_are_distinguished() {
        let audio = positioned(-2, vec![vec![i32::MIN, -(1 << 28), 1 << 28, i32::MAX, 2]]);
        let range = FrameRange::new(FramePosition::new(-1), FramePosition::new(1)).unwrap();
        let stats = peak_statistics(&audio, Some(range)).unwrap();
        let c = &stats.channels[0];
        assert_eq!(stats.actual_range, Some(range));
        assert_eq!(c.minimum, Some(Sample::NEG_ONE));
        assert_eq!(c.maximum, Some(Sample::ONE));
        assert_eq!(c.maximum_absolute_raw, Some(1 << 28));
        assert_eq!(c.first_peak_frame, Some(FramePosition::new(-1)));
        assert_eq!(c.above_nominal_full_scale_samples, 0);
        assert_eq!(c.internal_min_endpoint_samples, 0);
        assert_eq!(c.internal_max_endpoint_samples, 0);
    }

    #[test]
    fn peaks_count_pcm_clamping_separately_from_internal_endpoints() {
        let audio = positioned(7, vec![vec![i32::MIN, -(1 << 28), 1 << 28, i32::MAX, 0]]);
        let channel = &peak_statistics(&audio, None).unwrap().channels[0];
        assert_eq!(channel.above_nominal_full_scale_samples, 2);
        assert_eq!(channel.internal_min_endpoint_samples, 1);
        assert_eq!(channel.internal_max_endpoint_samples, 1);
        assert_eq!(channel.pcm16_saturation_samples, 3);
        assert_eq!(channel.pcm24_saturation_samples, 3);
        assert_eq!(channel.first_peak_frame, Some(FramePosition::new(7)));
    }

    #[test]
    fn empty_and_silent_ranges_have_distinct_level_states() {
        let empty = positioned(-4, vec![vec![]]);
        let levels = level_statistics(&empty, None).unwrap();
        assert_eq!(levels.actual_range, None);
        assert_eq!(levels.channels[0].rms_linear, Measurement::Unavailable);
        let silence = positioned(-4, vec![vec![0, 0]]);
        let levels = level_statistics(&silence, None).unwrap();
        assert_eq!(levels.channels[0].rms_linear, Measurement::Finite(0.0));
        assert_eq!(levels.channels[0].rms_dbfs, Measurement::NegativeInfinity);
    }

    #[test]
    fn waveform_bins_keep_absolute_ranges_and_partial_tail() {
        let audio = positioned(-3, vec![vec![3, -4, 7, 2, -8]]);
        let bins = waveform_reduce(&audio, 0, None, 2).unwrap();
        assert_eq!(bins.bins.len(), 3);
        assert_eq!(bins.bins[0].range.start().get(), -3);
        assert_eq!(bins.bins[0].range.end().get(), -1);
        assert_eq!(bins.bins[2].range.count().get(), 1);
        assert_eq!(bins.bins[2].minimum.raw(), -8);
    }

    #[test]
    fn spectrum_scales_dc_and_odd_even_sides() {
        let dc = positioned(0, vec![vec![Sample::ONE.raw(); 8]]);
        let even_spectrum = spectrum(
            &dc,
            SampleRate::new(48_000).unwrap(),
            0,
            None,
            8,
            AnalysisWindow::Rectangular,
        )
        .unwrap();
        assert!((even_spectrum.magnitudes[0] - 1.0).abs() < 1e-12);
        assert_eq!(even_spectrum.magnitudes[4], 0.0);
        let odd = positioned(0, vec![vec![Sample::ONE.raw(); 5]]);
        let spectrum = spectrum(
            &odd,
            SampleRate::new(48_000).unwrap(),
            0,
            None,
            5,
            AnalysisWindow::Rectangular,
        )
        .unwrap();
        assert_eq!(spectrum.magnitudes.len(), 3);
        assert!((spectrum.magnitudes[0] - 1.0).abs() < 1e-12);
    }

    #[test]
    fn spectrum_corrects_window_gain_and_never_reads_outside_selected_range() {
        let size = 32_usize;
        let input = (0..size)
            .map(|n| {
                Sample::from_f64(
                    0.375 * (std::f64::consts::TAU * 3.0 * n as f64 / size as f64).sin(),
                )
                .unwrap()
                .raw()
            })
            .collect();
        let audio = positioned(0, vec![input]);
        let rectangular = spectrum(
            &audio,
            SampleRate::new(32).unwrap(),
            0,
            None,
            size,
            AnalysisWindow::Rectangular,
        )
        .unwrap();
        assert!((rectangular.magnitudes[3] - 0.375).abs() < 1e-7);
        let hann = spectrum(
            &audio,
            SampleRate::new(32).unwrap(),
            0,
            None,
            size,
            AnalysisWindow::PeriodicHann,
        )
        .unwrap();
        assert!((hann.magnitudes[3] - 0.375).abs() < 1e-7);
        let outside = FrameRange::new(FramePosition::new(100), FramePosition::new(101)).unwrap();
        let empty = spectrum(
            &audio,
            SampleRate::new(32).unwrap(),
            0,
            Some(outside),
            8,
            AnalysisWindow::Rectangular,
        )
        .unwrap();
        assert!(empty.magnitudes.iter().all(|value| *value == 0.0));
    }

    #[test]
    fn spectrogram_zero_pads_last_window_and_uses_absolute_starts() {
        let audio = positioned(-5, vec![vec![Sample::ONE.raw(); 5]]);
        let data = spectrogram(&audio, rate(), 0, None, 4, 3, AnalysisWindow::Rectangular).unwrap();
        assert_eq!(
            &*data.window_starts,
            &[FramePosition::new(-5), FramePosition::new(-2)]
        );
        assert_eq!(data.window_center(0), Some(FramePosition::new(-3)));
        assert_eq!(data.magnitude(1, 0), Some(0.5));
    }

    #[test]
    fn fft_bounds_and_analysis_hash_are_stable() {
        let audio = positioned(0, vec![vec![1, 2, 3]]);
        assert_eq!(
            spectrum(
                &audio,
                rate(),
                0,
                None,
                MAX_FFT_SIZE + 1,
                AnalysisWindow::Rectangular
            ),
            Err(AnalysisError::InvalidFftSize)
        );
        let a = AnalysisData::Peaks(peak_statistics(&audio, None).unwrap());
        let b = AnalysisData::Peaks(peak_statistics(&audio, None).unwrap());
        assert_eq!(a.canonical_hash(), b.canonical_hash());
        assert_ne!(
            a.canonical_hash(),
            AnalysisData::Levels(level_statistics(&audio, None).unwrap()).canonical_hash()
        );
    }

    #[test]
    fn normalization_is_exact_rational_and_preserves_silent_empty_inputs() {
        let audio = positioned(-2, vec![vec![Sample::ONE.raw(), -Sample::ONE.raw(), 0]]);
        let (normal, info) = peak_normalize(&audio, Sample::from_raw(1 << 27)).unwrap();
        assert_eq!(normal.start(), audio.start());
        assert_eq!(
            normal.buffer().channel(0).unwrap(),
            &[
                Sample::from_raw(1 << 27),
                Sample::from_raw(-(1 << 27)),
                Sample::SILENCE
            ]
        );
        assert_eq!(info.scale_denominator, 1 << 28);
        let multichannel = positioned(3, vec![vec![1 << 27, 0], vec![i32::MIN, 1 << 26]]);
        let (normalized, _) = peak_normalize(&multichannel, Sample::from_raw(1 << 27)).unwrap();
        assert_eq!(
            normalized.buffer().channel(0).unwrap()[0],
            Sample::from_raw(1 << 23)
        );
        assert_eq!(
            normalized.buffer().channel(1).unwrap()[0],
            Sample::from_raw(-(1 << 27))
        );
        let empty = positioned(0, vec![vec![]]);
        assert_eq!(peak_normalize(&empty, Sample::ONE).unwrap().0, empty);
    }

    #[test]
    fn noise_distribution_has_defined_silence_and_stationary_values() {
        let noise = positioned(0, vec![vec![100, -200, 300, -400, 500, -600, 700, -800]]);
        let data = amplitude_distribution(&noise, rate(), None).unwrap();
        assert_eq!(data.channels[0][0].sample_count, 8);
        assert!(matches!(
            data.channels[0][0].dynamic_range_db,
            Measurement::Finite(_)
        ));
        let silence = positioned(0, vec![vec![0; 8]]);
        let data = amplitude_distribution(&silence, rate(), None).unwrap();
        assert_eq!(
            data.channels[0][0].noise_floor_dbfs,
            Measurement::NegativeInfinity
        );
        assert_eq!(
            data.channels[0][0].dynamic_range_db,
            Measurement::Unavailable
        );
        let gated = positioned(0, vec![vec![0, 0, 0, 0, 0, 0, 0, 100]]);
        let data = amplitude_distribution(&gated, rate(), None).unwrap();
        assert_eq!(
            data.channels[0][0].percentile_10_linear,
            Measurement::Finite(0.0)
        );
        assert_eq!(
            data.channels[0][0].noise_floor_dbfs,
            Measurement::NegativeInfinity
        );
        assert_eq!(
            data.channels[0][0].dynamic_range_db,
            Measurement::Unavailable
        );
        let tone = positioned(0, vec![vec![Sample::ONE.raw(); 8]]);
        let data = amplitude_distribution(&tone, rate(), None).unwrap();
        assert_eq!(
            data.channels[0][0].percentile_10_linear,
            Measurement::Finite(1.0)
        );
        assert_eq!(
            data.channels[0][0].dynamic_range_db,
            Measurement::Finite(0.0)
        );
        let empty = positioned(0, vec![vec![]]);
        assert!(
            amplitude_distribution(&empty, rate(), None)
                .unwrap()
                .channels[0]
                .is_empty()
        );
    }

    #[test]
    fn loudness_requires_explicit_compatible_layout_and_tags_true_peak() {
        let loudness_rate = SampleRate::new(8_000).unwrap();
        let audio = positioned(0, vec![vec![Sample::ONE.raw(); 40_000]]);
        assert_eq!(
            loudness(&audio, loudness_rate, None, LoudnessLayout::Stereo),
            Err(AnalysisError::InvalidChannelLayout)
        );
        let measured = loudness(&audio, loudness_rate, None, LoudnessLayout::Mono).unwrap();
        assert_eq!(measured.true_peak_dbtp, Measurement::NotMeasured);
        assert!(matches!(measured.integrated_lufs, Measurement::Finite(_)));
        assert_eq!(measured.momentary[0].window_end, FramePosition::new(3_200));
    }

    #[test]
    fn loudness_reference_sine_and_stereo_energy_are_reasonable() {
        let sample_rate = 48_000_u32;
        let samples = (0..(sample_rate as usize * 5))
            .map(|n| {
                Sample::from_f64(
                    (std::f64::consts::TAU * 997.0 * n as f64 / f64::from(sample_rate)).sin(),
                )
                .unwrap()
                .raw()
            })
            .collect::<Vec<_>>();
        let mono = positioned(0, vec![samples.clone()]);
        let mono_loudness = loudness(
            &mono,
            SampleRate::new(sample_rate).unwrap(),
            None,
            LoudnessLayout::Mono,
        )
        .unwrap();
        let integrated = match mono_loudness.integrated_lufs {
            Measurement::Finite(value) => value,
            other => panic!("unexpected integrated loudness {other:?}"),
        };
        assert!(
            (integrated + 3.01).abs() < 0.15,
            "measured {integrated} LUFS"
        );
        assert!(
            matches!(mono_loudness.loudness_range_lu, Measurement::Finite(value) if value.abs() < 0.1)
        );
        assert!(!mono_loudness.short_term.is_empty());
        assert!(!mono_loudness.loudness_range_stable);

        let stereo = positioned(0, vec![samples.clone(), samples]);
        let stereo_loudness = loudness(
            &stereo,
            SampleRate::new(sample_rate).unwrap(),
            None,
            LoudnessLayout::Stereo,
        )
        .unwrap();
        let stereo_integrated = match stereo_loudness.integrated_lufs {
            Measurement::Finite(value) => value,
            other => panic!("unexpected stereo loudness {other:?}"),
        };
        assert!((stereo_integrated - integrated - 10.0 * 2.0_f64.log10()).abs() < 0.15);
    }

    #[test]
    fn loudness_silence_and_empty_use_distinct_tagged_states() {
        let sample_rate = SampleRate::new(8_000).unwrap();
        let silent = positioned(0, vec![vec![0; 40_000]]);
        let result = loudness(&silent, sample_rate, None, LoudnessLayout::Mono).unwrap();
        assert_eq!(result.integrated_lufs, Measurement::NegativeInfinity);
        assert_eq!(result.loudness_range_lu, Measurement::NegativeInfinity);
        assert_eq!(
            result.momentary[0].value_lufs,
            Measurement::NegativeInfinity
        );
        assert_eq!(result.true_peak_dbtp, Measurement::NotMeasured);
        let empty = positioned(0, vec![vec![], vec![]]);
        let result = loudness(&empty, sample_rate, None, LoudnessLayout::Stereo).unwrap();
        assert_eq!(result.integrated_lufs, Measurement::Unavailable);
        assert!(result.momentary.is_empty());
        assert_eq!(result.loudness_range_lu, Measurement::Unavailable);
        assert!(matches!(
            loudness(
                &silent,
                SampleRate::new(1_000).unwrap(),
                None,
                LoudnessLayout::Mono
            ),
            Err(AnalysisError::InvalidSampleRate)
        ));
    }

    #[test]
    fn analysis_rejects_resource_caps_before_large_output_allocations() {
        let audio = positioned(0, vec![vec![0; MAX_SPECTROGRAM_WINDOWS + 1]]);
        assert_eq!(
            spectrogram(&audio, rate(), 0, None, 2, 1, AnalysisWindow::Rectangular),
            Err(AnalysisError::TooManyWindows)
        );
        let audio = positioned(0, vec![vec![]; MAX_ANALYSIS_CHANNELS + 1]);
        assert_eq!(
            peak_statistics(&audio, None),
            Err(AnalysisError::TooManyChannels)
        );
    }
}
