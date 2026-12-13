//! Bounded one-sided, window-corrected power-spectrum analysis.
//!
//! This module operates on decoded planar Q4.28 audio and has no file,
//! rendering, or serialization responsibilities. Reported values are bin
//! power (not amplitude spectrum or power spectral density).

use core::ops::Range;
use functone_core::AudioBuffer;
use rustfft::{FftPlanner, num_complex::Complex};

pub const MIN_FFT_SIZE: usize = 256;
pub const MAX_FFT_SIZE: usize = 32_768;
pub const DEFAULT_FFT_SIZE: usize = 4_096;
pub const DEFAULT_PEAK_COUNT: usize = 10;
pub const MAX_PEAK_COUNT: usize = 64;
pub const MAX_FFT_WINDOW_COUNT: u64 = 16_384;
pub const MAX_SPECTRAL_WORK_ESTIMATE: u64 = 250_000_000;
pub const MAX_OUTPUT_SPECTRUM_BINS: u64 = 65_536;
pub const MAX_TEMPORAL_INTERVALS: u64 = 4_096;
pub const MAX_TEMPORAL_CHANNEL_RECORDS: u64 = 32_768;
pub const MAX_TEMPORAL_NUMERIC_CELLS: u64 = 262_144;
pub const MAX_TEMPORAL_SUMMARY_WORK_ESTIMATE: u64 = 250_000_000;
const COMPACT_TEMPORAL_CELLS_PER_ROW: u64 = 48;
const DETAILED_TEMPORAL_CELLS_PER_CHANNEL: u64 = 48;
const TEMPORAL_BIN_PASSES_PER_RECORD: u64 = 16;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SpectralOptions {
    pub fft_size: usize,
    pub hop_frames: usize,
    pub peak_count: usize,
    pub include_bins: bool,
}

impl Default for SpectralOptions {
    fn default() -> Self {
        Self {
            fft_size: DEFAULT_FFT_SIZE,
            hop_frames: DEFAULT_FFT_SIZE / 2,
            peak_count: DEFAULT_PEAK_COUNT,
            include_bins: false,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SpectralEstimate {
    pub fft_window_count: u64,
    pub observed_frames: u64,
    pub padding_frames: u64,
    pub uncovered_tail_frames: u64,
    pub output_bin_count: u64,
    pub work_estimate: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SpectralError {
    RangeOutOfBounds,
    InvalidFftSize,
    InvalidHop,
    InvalidPeakCount,
    TooManyFftWindows { used: u64, limit: u64 },
    TooMuchWork { used: u64, limit: u64 },
    TooManyOutputBins { used: u64, limit: u64 },
    InvalidTemporalInterval,
    TooManyTemporalIntervals { used: u64, limit: u64 },
    TooManyTemporalChannelRecords { used: u64, limit: u64 },
    TooManyTemporalNumericCells { used: u64, limit: u64 },
    TooMuchTemporalWork { used: u64, limit: u64 },
    ArithmeticOverflow,
    NonFinitePower,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SpectralPeak {
    pub bin_index: usize,
    pub frequency_hz: f64,
    pub power: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BandPower {
    pub id: &'static str,
    pub lower_hz: u32,
    pub upper_hz: Option<u32>,
    /// Min/max represented bin-center frequencies. None when no bin belongs.
    pub effective_lower_hz: Option<f64>,
    pub effective_upper_hz: Option<f64>,
    pub bin_count: usize,
    pub power: Option<f64>,
    pub power_ratio: Option<f64>,
    pub coverage: &'static str,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ChannelSpectrum {
    pub channel: usize,
    pub total_power: Option<f64>,
    pub bands: Vec<BandPower>,
    pub dominant_peaks: Vec<SpectralPeak>,
    /// Present only when explicitly requested.
    pub bin_power: Option<Vec<f64>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SpectralAnalysis {
    pub range: Range<u64>,
    pub fft_size: usize,
    pub hop_frames: usize,
    pub bin_spacing_hz: f64,
    pub fft_window_count: u64,
    /// Sum of actual input frames processed by all windows (overlaps count).
    pub observed_frames: u64,
    pub coverage_start_frame: Option<u64>,
    pub coverage_end_frame: Option<u64>,
    pub uncovered_tail_frames: u64,
    pub padding_frames: u64,
    pub short_range_window: Option<&'static str>,
    pub total_power: Option<f64>,
    pub bands: Vec<BandPower>,
    pub dominant_peaks: Vec<SpectralPeak>,
    pub bin_power: Option<Vec<f64>>,
    pub channels: Vec<ChannelSpectrum>,
    pub include_bins_requested: bool,
    pub estimate: SpectralEstimate,
    pub features: Option<SpectralFeatureAnalysis>,
    pub temporal: Option<TemporalSpectrumAnalysis>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TemporalDetail {
    Compact,
    Detailed,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SpectralExtras {
    pub include_features: bool,
    pub temporal_interval_frames: Option<u64>,
    pub temporal_detail: TemporalDetail,
}

impl Default for SpectralExtras {
    fn default() -> Self {
        Self {
            include_features: false,
            temporal_interval_frames: None,
            temporal_detail: TemporalDetail::Compact,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SpectralFeatures {
    pub centroid_hz: Option<f64>,
    pub bandwidth_hz: Option<f64>,
    pub rolloff_85_hz: Option<f64>,
    pub rolloff_95_hz: Option<f64>,
    pub flatness: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SpectralFluxSummary {
    pub valid_transition_count: u64,
    pub undefined_transition_count: u64,
    pub mean: Option<f64>,
    pub maximum: Option<f64>,
    pub maximum_frame: Option<u64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SpectralFeatureAnalysis {
    pub summary: SpectralFeatures,
    pub channels: Vec<SpectralFeatures>,
    pub flux: SpectralFluxSummary,
    pub channel_flux: Vec<SpectralFluxSummary>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TemporalSpectrumAnalysis {
    pub interval_frames: u64,
    pub detail: TemporalDetail,
    pub summary_work_estimate: u64,
    pub rows: Vec<TemporalSpectrumRow>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TemporalSpectrumRow {
    pub start_frame: u64,
    pub end_frame: u64,
    pub fft_window_count: u64,
    pub observed_start_frame: Option<u64>,
    pub observed_end_frame: Option<u64>,
    pub total_power: Option<f64>,
    pub bands: Vec<BandPower>,
    pub features: SpectralFeatures,
    pub flux: SpectralFluxSummary,
    pub channels: Vec<TemporalChannelSpectrum>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TemporalChannelSpectrum {
    pub channel: usize,
    pub total_power: Option<f64>,
    pub bands: Vec<BandPower>,
    pub features: SpectralFeatures,
    pub flux: SpectralFluxSummary,
}

#[derive(Clone, Copy)]
struct BandDefinition {
    id: &'static str,
    lower: u32,
    upper: Option<u32>,
}

const BANDS: [BandDefinition; 9] = [
    BandDefinition {
        id: "below_20hz",
        lower: 0,
        upper: Some(20),
    },
    BandDefinition {
        id: "sub_bass",
        lower: 20,
        upper: Some(60),
    },
    BandDefinition {
        id: "bass",
        lower: 60,
        upper: Some(250),
    },
    BandDefinition {
        id: "low_mid",
        lower: 250,
        upper: Some(500),
    },
    BandDefinition {
        id: "mid",
        lower: 500,
        upper: Some(2_000),
    },
    BandDefinition {
        id: "upper_mid",
        lower: 2_000,
        upper: Some(4_000),
    },
    BandDefinition {
        id: "presence",
        lower: 4_000,
        upper: Some(6_000),
    },
    BandDefinition {
        id: "brilliance",
        lower: 6_000,
        upper: Some(20_000),
    },
    BandDefinition {
        id: "above_20khz",
        lower: 20_000,
        upper: None,
    },
];

#[derive(Default)]
struct FluxAccumulator {
    valid: u64,
    undefined: u64,
    sum: f64,
    maximum: Option<f64>,
    maximum_frame: Option<u64>,
}

impl FluxAccumulator {
    fn record(&mut self, value: Option<f64>, frame: u64) {
        if let Some(value) = value {
            self.valid += 1;
            self.sum += value;
            if self.maximum.is_none_or(|maximum| value > maximum) {
                self.maximum = Some(value);
                self.maximum_frame = Some(frame);
            }
        } else {
            self.undefined += 1;
        }
    }

    fn summary(&self) -> SpectralFluxSummary {
        SpectralFluxSummary {
            valid_transition_count: self.valid,
            undefined_transition_count: self.undefined,
            mean: (self.valid > 0).then_some(self.sum / self.valid as f64),
            maximum: self.maximum,
            maximum_frame: self.maximum_frame,
        }
    }
}

fn power_total(bins: &[f64]) -> f64 {
    bins.iter().sum()
}

fn spectral_features(bins: Option<&[f64]>, sample_rate: u32) -> SpectralFeatures {
    let Some(bins) = bins else {
        return empty_features();
    };
    let total = power_total(bins);
    if total <= 0.0 || !total.is_finite() {
        return empty_features();
    }
    let fft_size = (bins.len() - 1) * 2;
    let frequency_hz = |index: usize| index as f64 * f64::from(sample_rate) / fft_size as f64;
    let centroid = bins
        .iter()
        .enumerate()
        .map(|(index, power)| power * frequency_hz(index))
        .sum::<f64>()
        / total;
    let bandwidth = (bins
        .iter()
        .enumerate()
        .map(|(index, power)| {
            let frequency = frequency_hz(index);
            power * (frequency - centroid).powi(2)
        })
        .sum::<f64>()
        / total)
        .sqrt();
    let rolloff = |fraction: f64| {
        let threshold = total * fraction;
        let mut cumulative = 0.0;
        let mut last_positive = None;
        for (index, power) in bins.iter().copied().enumerate() {
            if power > 0.0 {
                last_positive = Some(index);
            }
            cumulative += power;
            if cumulative >= threshold {
                return Some(frequency_hz(index));
            }
        }
        last_positive.map(frequency_hz)
    };
    let flatness = if bins.iter().any(|power| *power == 0.0) {
        0.0
    } else {
        let log_mean = bins.iter().map(|power| power.ln()).sum::<f64>() / bins.len() as f64;
        let arithmetic_mean = total / bins.len() as f64;
        (log_mean.exp() / arithmetic_mean).clamp(0.0, 1.0)
    };
    SpectralFeatures {
        centroid_hz: centroid.is_finite().then_some(centroid),
        bandwidth_hz: bandwidth.is_finite().then_some(bandwidth),
        rolloff_85_hz: rolloff(0.85),
        rolloff_95_hz: rolloff(0.95),
        flatness: flatness.is_finite().then_some(flatness),
    }
}

fn empty_features() -> SpectralFeatures {
    SpectralFeatures {
        centroid_hz: None,
        bandwidth_hz: None,
        rolloff_85_hz: None,
        rolloff_95_hz: None,
        flatness: None,
    }
}

fn normalized_power_flux(previous: &[f64], current: &[f64]) -> Option<f64> {
    let previous_total = power_total(previous);
    let current_total = power_total(current);
    if previous_total <= 0.0
        || current_total <= 0.0
        || !previous_total.is_finite()
        || !current_total.is_finite()
    {
        return None;
    }
    let distance = previous
        .iter()
        .zip(current)
        .map(|(before, after)| (after / current_total - before / previous_total).abs())
        .sum::<f64>()
        * 0.5;
    distance.is_finite().then_some(distance.clamp(0.0, 1.0))
}

struct TemporalBucket {
    index: u64,
    start: u64,
    end: u64,
    window_count: u64,
    observed_start: Option<u64>,
    observed_end: Option<u64>,
    aggregate_sums: Vec<f64>,
    channel_sums: Vec<Vec<f64>>,
    flux: FluxAccumulator,
    channel_flux: Vec<FluxAccumulator>,
}

impl TemporalBucket {
    fn new(
        index: u64,
        range: &Range<u64>,
        interval: u64,
        bin_count: usize,
        channel_count: usize,
        detail: TemporalDetail,
    ) -> Result<Self, SpectralError> {
        let start_offset = index
            .checked_mul(interval)
            .ok_or(SpectralError::ArithmeticOverflow)?;
        let start = range
            .start
            .checked_add(start_offset)
            .ok_or(SpectralError::ArithmeticOverflow)?;
        let end = start
            .checked_add(interval)
            .unwrap_or(u64::MAX)
            .min(range.end);
        Ok(Self {
            index,
            start,
            end,
            window_count: 0,
            observed_start: None,
            observed_end: None,
            aggregate_sums: vec![0.0; bin_count],
            channel_sums: if detail == TemporalDetail::Detailed {
                vec![vec![0.0; bin_count]; channel_count]
            } else {
                Vec::new()
            },
            flux: FluxAccumulator::default(),
            channel_flux: if detail == TemporalDetail::Detailed {
                (0..channel_count)
                    .map(|_| FluxAccumulator::default())
                    .collect()
            } else {
                Vec::new()
            },
        })
    }

    fn add_window(&mut self, start: u64, end: u64, aggregate: &[f64], channels: &[Vec<f64>]) {
        self.window_count += 1;
        self.observed_start = Some(
            self.observed_start
                .map_or(start, |current| current.min(start)),
        );
        self.observed_end = Some(self.observed_end.map_or(end, |current| current.max(end)));
        for (sum, power) in self.aggregate_sums.iter_mut().zip(aggregate) {
            *sum += *power;
        }
        for (sum, power) in self.channel_sums.iter_mut().zip(channels) {
            for (sum, power) in sum.iter_mut().zip(power) {
                *sum += *power;
            }
        }
    }

    fn finish(
        mut self,
        sample_rate: u32,
        fft_size: usize,
        detail: TemporalDetail,
    ) -> Result<TemporalSpectrumRow, SpectralError> {
        let has_windows = self.window_count > 0;
        if has_windows {
            for power in &mut self.aggregate_sums {
                *power /= self.window_count as f64;
            }
            for channel in &mut self.channel_sums {
                for power in channel {
                    *power /= self.window_count as f64;
                }
            }
        }
        let total_power = has_windows.then(|| power_total(&self.aggregate_sums));
        let bands = if let Some(total) = total_power {
            band_powers(&self.aggregate_sums, total, fft_size, sample_rate)?
        } else {
            empty_bands()
        };
        let features = spectral_features(has_windows.then_some(&self.aggregate_sums), sample_rate);
        let channels = if detail == TemporalDetail::Detailed {
            self.channel_sums
                .into_iter()
                .enumerate()
                .map(|(channel, bins)| {
                    let total = has_windows.then(|| power_total(&bins));
                    Ok(TemporalChannelSpectrum {
                        channel,
                        total_power: total,
                        bands: if let Some(total) = total {
                            band_powers(&bins, total, fft_size, sample_rate)?
                        } else {
                            empty_bands()
                        },
                        features: spectral_features(
                            has_windows.then_some(bins.as_slice()),
                            sample_rate,
                        ),
                        flux: self.channel_flux[channel].summary(),
                    })
                })
                .collect::<Result<Vec<_>, SpectralError>>()?
        } else {
            Vec::new()
        };
        Ok(TemporalSpectrumRow {
            start_frame: self.start,
            end_frame: self.end,
            fft_window_count: self.window_count,
            observed_start_frame: self.observed_start,
            observed_end_frame: self.observed_end,
            total_power,
            bands,
            features,
            flux: self.flux.summary(),
            channels,
        })
    }
}

fn empty_temporal_row(
    index: u64,
    range: &Range<u64>,
    interval: u64,
    channel_count: usize,
    detail: TemporalDetail,
) -> Result<TemporalSpectrumRow, SpectralError> {
    let start = range
        .start
        .checked_add(
            index
                .checked_mul(interval)
                .ok_or(SpectralError::ArithmeticOverflow)?,
        )
        .ok_or(SpectralError::ArithmeticOverflow)?;
    let end = start
        .checked_add(interval)
        .unwrap_or(u64::MAX)
        .min(range.end);
    Ok(TemporalSpectrumRow {
        start_frame: start,
        end_frame: end,
        fft_window_count: 0,
        observed_start_frame: None,
        observed_end_frame: None,
        total_power: None,
        bands: empty_bands(),
        features: empty_features(),
        flux: FluxAccumulator::default().summary(),
        channels: if detail == TemporalDetail::Detailed {
            (0..channel_count)
                .map(|channel| TemporalChannelSpectrum {
                    channel,
                    total_power: None,
                    bands: empty_bands(),
                    features: empty_features(),
                    flux: FluxAccumulator::default().summary(),
                })
                .collect()
        } else {
            Vec::new()
        },
    })
}

struct TemporalBuilder {
    range: Range<u64>,
    interval: u64,
    interval_count: u64,
    detail: TemporalDetail,
    sample_rate: u32,
    fft_size: usize,
    channel_count: usize,
    next_index: u64,
    active: Option<TemporalBucket>,
    rows: Vec<TemporalSpectrumRow>,
}

struct TemporalWindow<'a> {
    observed_start: u64,
    observed_end: u64,
    center: u64,
    aggregate: &'a [f64],
    channels: &'a [Vec<f64>],
    aggregate_flux: Option<Option<f64>>,
    channel_flux: Option<&'a [Option<f64>]>,
}

impl TemporalBuilder {
    fn new(
        range: Range<u64>,
        interval: u64,
        interval_count: u64,
        detail: TemporalDetail,
        sample_rate: u32,
        fft_size: usize,
        channel_count: usize,
    ) -> Self {
        Self {
            range,
            interval,
            interval_count,
            detail,
            sample_rate,
            fft_size,
            channel_count,
            next_index: 0,
            active: None,
            rows: Vec::with_capacity(interval_count as usize),
        }
    }

    fn add_window(&mut self, window: TemporalWindow<'_>) -> Result<(), SpectralError> {
        let index =
            ((window.center - self.range.start) / self.interval).min(self.interval_count - 1);
        if self
            .active
            .as_ref()
            .is_some_and(|bucket| bucket.index < index)
        {
            self.finish_active()?;
        }
        while self.next_index < index {
            self.rows.push(empty_temporal_row(
                self.next_index,
                &self.range,
                self.interval,
                self.channel_count,
                self.detail,
            )?);
            self.next_index += 1;
        }
        if self.active.is_none() {
            self.active = Some(TemporalBucket::new(
                index,
                &self.range,
                self.interval,
                window.aggregate.len(),
                self.channel_count,
                self.detail,
            )?);
        }
        let bucket = self.active.as_mut().expect("active temporal bucket");
        bucket.add_window(
            window.observed_start,
            window.observed_end,
            window.aggregate,
            window.channels,
        );
        if let Some(value) = window.aggregate_flux {
            bucket.flux.record(value, window.center);
            if self.detail == TemporalDetail::Detailed {
                if let Some(channel_flux) = window.channel_flux {
                    for (flux, value) in bucket.channel_flux.iter_mut().zip(channel_flux) {
                        flux.record(*value, window.center);
                    }
                }
            }
        }
        Ok(())
    }

    fn finish_active(&mut self) -> Result<(), SpectralError> {
        if let Some(bucket) = self.active.take() {
            let finished_index = bucket.index;
            self.rows
                .push(bucket.finish(self.sample_rate, self.fft_size, self.detail)?);
            self.next_index = finished_index + 1;
        }
        Ok(())
    }

    fn finish(
        mut self,
        summary_work_estimate: u64,
    ) -> Result<TemporalSpectrumAnalysis, SpectralError> {
        self.finish_active()?;
        while self.next_index < self.interval_count {
            self.rows.push(empty_temporal_row(
                self.next_index,
                &self.range,
                self.interval,
                self.channel_count,
                self.detail,
            )?);
            self.next_index += 1;
        }
        Ok(TemporalSpectrumAnalysis {
            interval_frames: self.interval,
            detail: self.detail,
            summary_work_estimate,
            rows: self.rows,
        })
    }
}

/// Validate spectral resource use before decoded audio or FFT buffers allocate.
pub fn estimate_spectral_work(
    range_frames: u64,
    sample_rate: u32,
    channel_count: usize,
    options: SpectralOptions,
) -> Result<SpectralEstimate, SpectralError> {
    validate_options(options)?;
    if channel_count == 0 || sample_rate == 0 {
        return Err(SpectralError::ArithmeticOverflow);
    }
    let n = u64::try_from(options.fft_size).map_err(|_| SpectralError::ArithmeticOverflow)?;
    let hop = u64::try_from(options.hop_frames).map_err(|_| SpectralError::ArithmeticOverflow)?;
    let fft_window_count = if range_frames == 0 {
        0
    } else if range_frames < n {
        1
    } else {
        1 + (range_frames - n) / hop
    };
    if fft_window_count > MAX_FFT_WINDOW_COUNT {
        return Err(SpectralError::TooManyFftWindows {
            used: fft_window_count,
            limit: MAX_FFT_WINDOW_COUNT,
        });
    }
    let log2 = u64::from(options.fft_size.trailing_zeros());
    let work_estimate = u64::try_from(channel_count)
        .ok()
        .and_then(|channels| channels.checked_mul(fft_window_count))
        .and_then(|count| count.checked_mul(n))
        .and_then(|count| count.checked_mul(log2))
        .ok_or(SpectralError::ArithmeticOverflow)?;
    if work_estimate > MAX_SPECTRAL_WORK_ESTIMATE {
        return Err(SpectralError::TooMuchWork {
            used: work_estimate,
            limit: MAX_SPECTRAL_WORK_ESTIMATE,
        });
    }
    let output_bin_count = if options.include_bins {
        u64::try_from(channel_count)
            .ok()
            .and_then(|channels| channels.checked_add(1))
            .and_then(|sets| sets.checked_mul(n / 2 + 1))
            .ok_or(SpectralError::ArithmeticOverflow)?
    } else {
        0
    };
    if output_bin_count > MAX_OUTPUT_SPECTRUM_BINS {
        return Err(SpectralError::TooManyOutputBins {
            used: output_bin_count,
            limit: MAX_OUTPUT_SPECTRUM_BINS,
        });
    }
    let observed_frames = if range_frames == 0 {
        0
    } else if range_frames < n {
        range_frames
    } else {
        fft_window_count
            .checked_mul(n)
            .ok_or(SpectralError::ArithmeticOverflow)?
    };
    let padding_frames = if range_frames > 0 && range_frames < n {
        n - range_frames
    } else {
        0
    };
    let covered_end_offset = if fft_window_count == 0 {
        0
    } else if range_frames < n {
        range_frames
    } else {
        (fft_window_count - 1)
            .checked_mul(hop)
            .and_then(|offset| offset.checked_add(n))
            .ok_or(SpectralError::ArithmeticOverflow)?
    };
    let uncovered_tail_frames = range_frames.saturating_sub(covered_end_offset);
    Ok(SpectralEstimate {
        fft_window_count,
        observed_frames,
        padding_frames,
        uncovered_tail_frames,
        output_bin_count,
        work_estimate,
    })
}

/// Return bounded interval/record/cell counts before any analysis allocation.
pub fn estimate_temporal_report(
    range_frames: u64,
    channel_count: usize,
    interval_frames: u64,
    fft_window_count: u64,
    fft_size: usize,
    detail: TemporalDetail,
) -> Result<(u64, u64), SpectralError> {
    if interval_frames == 0 {
        return Err(SpectralError::InvalidTemporalInterval);
    }
    if channel_count == 0 {
        return Err(SpectralError::ArithmeticOverflow);
    }
    let interval_count = if range_frames == 0 {
        0
    } else {
        1 + (range_frames - 1) / interval_frames
    };
    if interval_count > MAX_TEMPORAL_INTERVALS {
        return Err(SpectralError::TooManyTemporalIntervals {
            used: interval_count,
            limit: MAX_TEMPORAL_INTERVALS,
        });
    }
    let records_per_interval = if detail == TemporalDetail::Detailed {
        u64::try_from(channel_count)
            .ok()
            .and_then(|count| count.checked_add(1))
            .ok_or(SpectralError::ArithmeticOverflow)?
    } else {
        1
    };
    let channel_records = interval_count
        .checked_mul(records_per_interval)
        .ok_or(SpectralError::ArithmeticOverflow)?;
    if channel_records > MAX_TEMPORAL_CHANNEL_RECORDS {
        return Err(SpectralError::TooManyTemporalChannelRecords {
            used: channel_records,
            limit: MAX_TEMPORAL_CHANNEL_RECORDS,
        });
    }
    let cells_per_interval = if detail == TemporalDetail::Detailed {
        records_per_interval
            .checked_mul(DETAILED_TEMPORAL_CELLS_PER_CHANNEL)
            .ok_or(SpectralError::ArithmeticOverflow)?
    } else {
        COMPACT_TEMPORAL_CELLS_PER_ROW
    };
    let cells = interval_count
        .checked_mul(cells_per_interval)
        .ok_or(SpectralError::ArithmeticOverflow)?;
    if cells > MAX_TEMPORAL_NUMERIC_CELLS {
        return Err(SpectralError::TooManyTemporalNumericCells {
            used: cells,
            limit: MAX_TEMPORAL_NUMERIC_CELLS,
        });
    }
    let active_intervals = interval_count.min(fft_window_count);
    let summary_work_estimate = active_intervals
        .checked_mul(records_per_interval)
        .and_then(|count| count.checked_mul((fft_size / 2 + 1) as u64))
        .and_then(|count| count.checked_mul(TEMPORAL_BIN_PASSES_PER_RECORD))
        .ok_or(SpectralError::ArithmeticOverflow)?;
    if summary_work_estimate > MAX_TEMPORAL_SUMMARY_WORK_ESTIMATE {
        return Err(SpectralError::TooMuchTemporalWork {
            used: summary_work_estimate,
            limit: MAX_TEMPORAL_SUMMARY_WORK_ESTIMATE,
        });
    }
    Ok((interval_count, summary_work_estimate))
}

/// Analyze an absolute half-open range. Only the range's samples are observed.
pub fn analyze_spectral(
    audio: &AudioBuffer,
    range: Range<u64>,
    sample_rate: u32,
    options: SpectralOptions,
) -> Result<SpectralAnalysis, SpectralError> {
    analyze_spectral_extended(
        audio,
        range,
        sample_rate,
        options,
        SpectralExtras::default(),
    )
}

/// Analyze one bounded FFT pass and optionally derive spectral features and
/// interval summaries from the same per-window spectra.
pub fn analyze_spectral_extended(
    audio: &AudioBuffer,
    range: Range<u64>,
    sample_rate: u32,
    options: SpectralOptions,
    extras: SpectralExtras,
) -> Result<SpectralAnalysis, SpectralError> {
    let frame_count =
        u64::try_from(audio.frame_count()).map_err(|_| SpectralError::ArithmeticOverflow)?;
    if range.start > range.end || range.end > frame_count {
        return Err(SpectralError::RangeOutOfBounds);
    }
    validate_options(options)?;
    let channel_count = audio.channel_count();
    let range_frames = range.end - range.start;
    let estimate = estimate_spectral_work(range_frames, sample_rate, channel_count, options)?;
    let temporal_estimate = extras
        .temporal_interval_frames
        .map(|interval| {
            estimate_temporal_report(
                range_frames,
                channel_count,
                interval,
                estimate.fft_window_count,
                options.fft_size,
                extras.temporal_detail,
            )
        })
        .transpose()?;
    let fft_size = options.fft_size;
    let bin_count = fft_size / 2 + 1;
    let window_frames = if range_frames < fft_size as u64 {
        range_frames as usize
    } else {
        fft_size
    };
    let short_range_window = if range_frames > 0 && range_frames < fft_size as u64 {
        Some(if range_frames == 1 {
            "unit_coefficient_single_frame_then_zero_pad"
        } else {
            "periodic_hann_over_observed_frames_then_zero_pad"
        })
    } else {
        None
    };
    let window: Vec<f64> = if window_frames == 1 {
        vec![1.0]
    } else if window_frames == 0 {
        Vec::new()
    } else {
        (0..window_frames)
            .map(|index| {
                0.5 - 0.5
                    * (2.0 * core::f64::consts::PI * index as f64 / window_frames as f64).cos()
            })
            .collect()
    };
    let window_power: f64 = window.iter().map(|weight| weight * weight).sum();
    if estimate.fft_window_count > 0 && (!window_power.is_finite() || window_power <= 0.0) {
        return Err(SpectralError::NonFinitePower);
    }

    let mut planner = FftPlanner::<f64>::new();
    let fft = planner.plan_fft_forward(fft_size);
    let scratch_len = fft.get_inplace_scratch_len();
    let normalization = fft_size as f64 * window_power;
    let channel_slice_start =
        usize::try_from(range.start).map_err(|_| SpectralError::ArithmeticOverflow)?;
    let mut all_channel_results = Vec::with_capacity(channel_count);
    let mut all_channel_bins = vec![vec![0.0_f64; bin_count]; channel_count];
    let mut complex = vec![Complex::new(0.0, 0.0); fft_size];
    let mut scratch = vec![Complex::new(0.0, 0.0); scratch_len];
    let features_requested = extras.include_features || extras.temporal_interval_frames.is_some();
    let mut window_channel_bins = vec![vec![0.0_f64; bin_count]; channel_count];
    let mut previous_channel_bins =
        features_requested.then(|| vec![vec![0.0_f64; bin_count]; channel_count]);
    let mut window_aggregate_bins = vec![0.0_f64; bin_count];
    let mut previous_aggregate_bins = features_requested.then(|| vec![0.0_f64; bin_count]);
    let mut feature_flux = FluxAccumulator::default();
    let mut channel_feature_flux = (0..channel_count)
        .map(|_| FluxAccumulator::default())
        .collect::<Vec<_>>();
    let mut channel_transitions = Vec::with_capacity(channel_count);
    let mut temporal_builder = if let (Some(interval), Some((count, _))) =
        (extras.temporal_interval_frames, temporal_estimate)
    {
        Some(TemporalBuilder::new(
            range.clone(),
            interval,
            count,
            extras.temporal_detail,
            sample_rate,
            fft_size,
            channel_count,
        ))
    } else {
        None
    };

    for window_index in 0..estimate.fft_window_count {
        window_aggregate_bins.fill(0.0);
        let start_offset = if range_frames < fft_size as u64 {
            0
        } else {
            usize::try_from(window_index)
                .ok()
                .and_then(|index| index.checked_mul(options.hop_frames))
                .ok_or(SpectralError::ArithmeticOverflow)?
        };
        let observed_start = range
            .start
            .checked_add(start_offset as u64)
            .ok_or(SpectralError::ArithmeticOverflow)?;
        let observed_end = observed_start
            .checked_add(window_frames as u64)
            .ok_or(SpectralError::ArithmeticOverflow)?;
        let center_frame = observed_start
            .checked_add((window_frames / 2) as u64)
            .ok_or(SpectralError::ArithmeticOverflow)?;
        for channel in 0..channel_count {
            let samples = audio
                .channel(channel)
                .ok_or(SpectralError::ArithmeticOverflow)?;
            complex.fill(Complex::new(0.0, 0.0));
            let start = channel_slice_start
                .checked_add(start_offset)
                .ok_or(SpectralError::ArithmeticOverflow)?;
            for (offset, weight) in window.iter().copied().enumerate() {
                let sample = samples
                    .get(start + offset)
                    .ok_or(SpectralError::RangeOutOfBounds)?;
                complex[offset].re = sample.to_f64() * weight;
            }
            fft.process_with_scratch(&mut complex, &mut scratch);
            for bin in 0..bin_count {
                let value = complex[bin];
                let magnitude_squared = value.norm_sqr();
                let one_sided = if bin == 0 || bin == fft_size / 2 {
                    1.0
                } else {
                    2.0
                };
                let power = one_sided * magnitude_squared / normalization;
                if !power.is_finite() || power < 0.0 {
                    return Err(SpectralError::NonFinitePower);
                }
                window_channel_bins[channel][bin] = power;
                all_channel_bins[channel][bin] += power;
                window_aggregate_bins[bin] += power / channel_count as f64;
            }
        }
        let aggregate_transition = if features_requested && window_index > 0 {
            let previous = previous_aggregate_bins
                .as_ref()
                .ok_or(SpectralError::ArithmeticOverflow)?;
            let value = normalized_power_flux(previous, &window_aggregate_bins);
            feature_flux.record(value, center_frame);
            Some(value)
        } else {
            None
        };
        channel_transitions.clear();
        if features_requested && window_index > 0 {
            let previous = previous_channel_bins
                .as_ref()
                .ok_or(SpectralError::ArithmeticOverflow)?;
            for (channel, previous_bins) in previous.iter().enumerate() {
                let value = normalized_power_flux(previous_bins, &window_channel_bins[channel]);
                channel_feature_flux[channel].record(value, center_frame);
                channel_transitions.push(value);
            }
        }
        if let Some(builder) = &mut temporal_builder {
            builder.add_window(TemporalWindow {
                observed_start,
                observed_end,
                center: center_frame,
                aggregate: &window_aggregate_bins,
                channels: &window_channel_bins,
                aggregate_flux: aggregate_transition,
                channel_flux: (features_requested && window_index > 0)
                    .then_some(channel_transitions.as_slice()),
            })?;
        }
        if let Some(previous) = &mut previous_aggregate_bins {
            core::mem::swap(previous, &mut window_aggregate_bins);
        }
        if let Some(previous) = &mut previous_channel_bins {
            for (previous_bins, current_bins) in previous.iter_mut().zip(&mut window_channel_bins) {
                core::mem::swap(previous_bins, current_bins);
            }
        }
    }

    if estimate.fft_window_count > 0 {
        for channel_bins in &mut all_channel_bins {
            for power in channel_bins {
                *power /= estimate.fft_window_count as f64;
                if !power.is_finite() || *power < 0.0 {
                    return Err(SpectralError::NonFinitePower);
                }
            }
        }
    }

    let aggregate_bins = if estimate.fft_window_count == 0 {
        None
    } else {
        let mut bins = vec![0.0; bin_count];
        for channel_bins in &all_channel_bins {
            for (aggregate, power) in bins.iter_mut().zip(channel_bins) {
                *aggregate += *power / channel_count as f64;
            }
        }
        Some(bins)
    };

    let sample_rate_f64 = f64::from(sample_rate);
    for (channel, bins) in all_channel_bins.iter().enumerate() {
        let total_power = bins.iter().sum::<f64>();
        let bands = if estimate.fft_window_count == 0 {
            empty_bands()
        } else {
            band_powers(bins, total_power, fft_size, sample_rate)?
        };
        let dominant_peaks = if estimate.fft_window_count == 0 {
            Vec::new()
        } else {
            dominant_peaks(bins, fft_size, sample_rate_f64, options.peak_count)
        };
        all_channel_results.push(ChannelSpectrum {
            channel,
            total_power: (estimate.fft_window_count > 0).then_some(total_power),
            bands,
            dominant_peaks,
            bin_power: (options.include_bins && estimate.fft_window_count > 0)
                .then(|| bins.clone()),
        });
    }
    let total_power = aggregate_bins.as_ref().map(|bins| bins.iter().sum::<f64>());
    let bands = if let (Some(bins), Some(total)) = (aggregate_bins.as_ref(), total_power) {
        band_powers(bins, total, fft_size, sample_rate)?
    } else {
        empty_bands()
    };
    let dominant_peaks = aggregate_bins.as_ref().map_or_else(Vec::new, |bins| {
        dominant_peaks(bins, fft_size, sample_rate_f64, options.peak_count)
    });
    let features = features_requested.then(|| SpectralFeatureAnalysis {
        summary: spectral_features(aggregate_bins.as_deref(), sample_rate),
        channels: all_channel_bins
            .iter()
            .map(|bins| {
                spectral_features(
                    (estimate.fft_window_count > 0).then_some(bins.as_slice()),
                    sample_rate,
                )
            })
            .collect(),
        flux: feature_flux.summary(),
        channel_flux: channel_feature_flux
            .iter()
            .map(FluxAccumulator::summary)
            .collect(),
    });
    let bin_power = if options.include_bins {
        aggregate_bins
    } else {
        None
    };
    let temporal = temporal_builder
        .map(|builder| {
            let (_, summary_work_estimate) =
                temporal_estimate.ok_or(SpectralError::ArithmeticOverflow)?;
            builder.finish(summary_work_estimate)
        })
        .transpose()?;
    let coverage_start_frame = (estimate.fft_window_count > 0).then_some(range.start);
    let coverage_end_frame = if estimate.fft_window_count == 0 {
        None
    } else if range_frames < fft_size as u64 {
        Some(range.end)
    } else {
        let used = (estimate.fft_window_count - 1)
            .checked_mul(options.hop_frames as u64)
            .and_then(|offset| offset.checked_add(fft_size as u64))
            .and_then(|offset| range.start.checked_add(offset))
            .ok_or(SpectralError::ArithmeticOverflow)?;
        Some(used)
    };
    Ok(SpectralAnalysis {
        range,
        fft_size,
        hop_frames: options.hop_frames,
        bin_spacing_hz: sample_rate_f64 / fft_size as f64,
        fft_window_count: estimate.fft_window_count,
        observed_frames: estimate.observed_frames,
        coverage_start_frame,
        coverage_end_frame,
        uncovered_tail_frames: estimate.uncovered_tail_frames,
        padding_frames: estimate.padding_frames,
        short_range_window,
        total_power,
        bands,
        dominant_peaks,
        bin_power,
        channels: all_channel_results,
        include_bins_requested: options.include_bins,
        estimate,
        features,
        temporal,
    })
}

fn validate_options(options: SpectralOptions) -> Result<(), SpectralError> {
    if !(MIN_FFT_SIZE..=MAX_FFT_SIZE).contains(&options.fft_size)
        || !options.fft_size.is_power_of_two()
    {
        return Err(SpectralError::InvalidFftSize);
    }
    if options.hop_frames < options.fft_size / 4 || options.hop_frames > options.fft_size {
        return Err(SpectralError::InvalidHop);
    }
    if options.peak_count > MAX_PEAK_COUNT {
        return Err(SpectralError::InvalidPeakCount);
    }
    Ok(())
}

fn band_powers(
    bins: &[f64],
    total: f64,
    fft_size: usize,
    sample_rate: u32,
) -> Result<Vec<BandPower>, SpectralError> {
    let nyquist_hz = f64::from(sample_rate) / 2.0;
    BANDS
        .iter()
        .map(|band| {
            let mut power = 0.0;
            let mut count = 0;
            let mut first = None;
            let mut last = None;
            for (index, bin_power) in bins.iter().copied().enumerate() {
                let scaled_center = (index as u128)
                    .checked_mul(u128::from(sample_rate))
                    .ok_or(SpectralError::ArithmeticOverflow)?;
                let lower = u128::from(band.lower) * fft_size as u128;
                let in_band = scaled_center >= lower
                    && band
                        .upper
                        .is_none_or(|upper| scaled_center < u128::from(upper) * fft_size as u128);
                if in_band {
                    let frequency = index as f64 * sample_rate as f64 / fft_size as f64;
                    first.get_or_insert(frequency);
                    last = Some(frequency);
                    power += bin_power;
                    count += 1;
                }
            }
            let coverage = if count == 0 || nyquist_hz < f64::from(band.lower) {
                "unavailable"
            } else if band
                .upper
                .is_some_and(|upper| nyquist_hz < f64::from(upper))
            {
                "partial"
            } else {
                "full"
            };
            let measured = coverage != "unavailable" && count > 0;
            Ok(BandPower {
                id: band.id,
                lower_hz: band.lower,
                upper_hz: band.upper,
                effective_lower_hz: measured.then_some(first).flatten(),
                effective_upper_hz: measured.then_some(last).flatten(),
                bin_count: count,
                power: measured.then_some(power),
                power_ratio: (measured && total > 0.0).then_some(power / total),
                coverage,
            })
        })
        .collect()
}

fn empty_bands() -> Vec<BandPower> {
    BANDS
        .iter()
        .map(|band| BandPower {
            id: band.id,
            lower_hz: band.lower,
            upper_hz: band.upper,
            effective_lower_hz: None,
            effective_upper_hz: None,
            bin_count: 0,
            power: None,
            power_ratio: None,
            coverage: "unavailable",
        })
        .collect()
}

fn dominant_peaks(
    bins: &[f64],
    fft_size: usize,
    sample_rate: f64,
    maximum: usize,
) -> Vec<SpectralPeak> {
    if bins.len() < 3 || maximum == 0 {
        return Vec::new();
    }
    let mut peaks = Vec::new();
    let mut index = 1; // DC is reported through the below-20-Hz band, not a tone peak.
    while index < bins.len() {
        let value = bins[index];
        let mut end = index;
        while end + 1 < bins.len() && bins[end + 1] == value {
            end += 1;
        }
        let left = bins[index - 1];
        let right = bins.get(end + 1).copied();
        let is_peak = value > 0.0 && value > left && right.is_none_or(|right| value >= right);
        if is_peak {
            peaks.push(SpectralPeak {
                bin_index: index,
                frequency_hz: index as f64 * sample_rate / fft_size as f64,
                power: value,
            });
        }
        index = end + 1;
    }
    peaks.sort_by(|left, right| {
        right
            .power
            .total_cmp(&left.power)
            .then_with(|| left.bin_index.cmp(&right.bin_index))
    });
    peaks.truncate(maximum);
    peaks
}

#[cfg(test)]
mod tests {
    use super::*;
    use functone_core::Sample;

    fn signal(values: &[f64]) -> AudioBuffer {
        AudioBuffer::from_channels(vec![
            values
                .iter()
                .map(|&x| Sample::from_f64(x).unwrap())
                .collect(),
        ])
        .unwrap()
    }

    fn options(size: usize) -> SpectralOptions {
        SpectralOptions {
            fft_size: size,
            hop_frames: size / 2,
            peak_count: 10,
            include_bins: false,
        }
    }

    #[test]
    fn dc_and_bin_centered_sine_have_parseval_power_and_expected_peak() {
        let dc = signal(&vec![0.25; 256]);
        let result = analyze_spectral(&dc, 0..256, 256, options(256)).unwrap();
        assert!((result.total_power.unwrap() - 0.0625).abs() < 1e-10);
        assert!((result.bin_power.is_none() as u8) == 1);
        let negative_dc = signal(&vec![-0.25; 256]);
        let negative = analyze_spectral(&negative_dc, 0..256, 256, options(256)).unwrap();
        assert!((negative.total_power.unwrap() - 0.0625).abs() < 1e-10);

        let sine: Vec<_> = (0..256)
            .map(|n| 0.4 * (2.0 * core::f64::consts::PI * 16.0 * n as f64 / 256.0).sin())
            .collect();
        let audio = signal(&sine);
        let result = analyze_spectral(&audio, 0..256, 256, options(256)).unwrap();
        assert!((result.total_power.unwrap() - 0.08).abs() < 2e-7);
        assert_eq!(result.dominant_peaks[0].bin_index, 16);
        assert!((result.dominant_peaks[0].frequency_hz - 16.0).abs() < 1e-12);
        assert_eq!(result.bin_power, None);
    }

    #[test]
    fn nyquist_bin_is_not_doubled_and_channel_power_is_averaged_not_downmixed() {
        let alternating: Vec<_> = (0..256)
            .map(|n| if n % 2 == 0 { 0.5 } else { -0.5 })
            .collect();
        let mono = signal(&alternating);
        let result = analyze_spectral(&mono, 0..256, 256, options(256)).unwrap();
        assert!((result.total_power.unwrap() - 0.25).abs() < 1e-10);

        let other: Vec<_> = alternating.iter().map(|value| -*value).collect();
        let stereo = AudioBuffer::from_channels(vec![
            mono.channel(0).unwrap().to_vec(),
            other
                .iter()
                .map(|x| Sample::from_f64(*x).unwrap())
                .collect(),
        ])
        .unwrap();
        let result = analyze_spectral(&stereo, 0..256, 256, options(256)).unwrap();
        assert!((result.total_power.unwrap() - 0.25).abs() < 1e-10);
        assert_eq!(result.channels.len(), 2);
        assert!(
            (result.channels[0].total_power.unwrap() - result.channels[1].total_power.unwrap())
                .abs()
                < 1e-12
        );

        let lower_channel: Vec<_> = alternating
            .iter()
            .map(|value| Sample::from_f64(value * 0.5).unwrap())
            .collect();
        let unequal =
            AudioBuffer::from_channels(vec![mono.channel(0).unwrap().to_vec(), lower_channel])
                .unwrap();
        let result = analyze_spectral(&unequal, 0..256, 256, options(256)).unwrap();
        assert!((result.channels[1].total_power.unwrap() - 0.0625).abs() < 1e-10);
        assert!((result.total_power.unwrap() - (0.25 + 0.0625) / 2.0).abs() < 1e-10);
    }

    #[test]
    fn powers_are_averaged_linearly_across_windows_and_off_bin_tones_are_not_misidentified() {
        let mut values = Vec::new();
        for (amplitude, bin) in [(0.2, 8.0), (0.4, 16.0)] {
            values.extend(
                (0..256).map(|n| {
                    amplitude * (2.0 * core::f64::consts::PI * bin * n as f64 / 256.0).sin()
                }),
            );
        }
        let audio = signal(&values);
        let result = analyze_spectral(
            &audio,
            0..512,
            256,
            SpectralOptions {
                hop_frames: 256,
                include_bins: true,
                ..options(256)
            },
        )
        .unwrap();
        let expected = ((0.2_f64.powi(2) / 2.0) + (0.4_f64.powi(2) / 2.0)) / 2.0;
        assert_eq!(result.fft_window_count, 2);
        assert!((result.total_power.unwrap() - expected).abs() < 2e-7);

        let with_features = analyze_spectral_extended(
            &audio,
            0..512,
            256,
            SpectralOptions {
                hop_frames: 256,
                include_bins: true,
                ..options(256)
            },
            SpectralExtras {
                include_features: true,
                ..SpectralExtras::default()
            },
        )
        .unwrap();
        assert_eq!(with_features.fft_window_count, result.fft_window_count);
        assert_eq!(with_features.bin_power, result.bin_power);
        assert_eq!(with_features.total_power, result.total_power);
        assert!(
            (with_features
                .features
                .as_ref()
                .unwrap()
                .summary
                .centroid_hz
                .unwrap()
                - 14.4)
                .abs()
                < 1e-6
        );

        let off_bin: Vec<_> = (0..256)
            .map(|n| 0.3 * (2.0 * core::f64::consts::PI * 13.4 * n as f64 / 256.0).sin())
            .collect();
        let off_bin = signal(&off_bin);
        let spectrum = analyze_spectral(&off_bin, 0..256, 256, options(256)).unwrap();
        assert!(spectrum.dominant_peaks[0].bin_index.abs_diff(13) <= 1);
        assert_ne!(spectrum.dominant_peaks[0].frequency_hz, 13.4);
    }

    #[test]
    fn range_coverage_short_padding_tail_and_empty_spectrum_are_explicit() {
        let audio = signal(
            &(0..777)
                .map(|n| if n < 100 { 0.7 } else { 0.0 })
                .collect::<Vec<_>>(),
        );
        let short = analyze_spectral(&audio, 100..164, 48_000, options(256)).unwrap();
        assert_eq!(short.fft_window_count, 1);
        assert_eq!(short.observed_frames, 64);
        assert_eq!(short.padding_frames, 192);
        assert_eq!(short.uncovered_tail_frames, 0);
        assert_eq!(short.coverage_start_frame, Some(100));
        assert_eq!(short.coverage_end_frame, Some(164));
        assert_eq!(short.total_power, Some(0.0));

        let single = analyze_spectral(&audio, 99..100, 48_000, options(256)).unwrap();
        assert_eq!(
            single.short_range_window,
            Some("unit_coefficient_single_frame_then_zero_pad")
        );
        assert!((single.total_power.unwrap() - 0.49).abs() < 2e-7);

        let full = analyze_spectral(&audio, 100..700, 48_000, options(256)).unwrap();
        assert_eq!(full.fft_window_count, 3); // starts 100, 228, 356; the next does not fit.
        assert_eq!(full.coverage_end_frame, Some(612));
        assert_eq!(full.uncovered_tail_frames, 88);

        let empty = analyze_spectral(&audio, 400..400, 48_000, options(256)).unwrap();
        assert_eq!(empty.fft_window_count, 0);
        assert_eq!(empty.total_power, None);
        assert!(empty.bands.iter().all(|band| band.power.is_none()));
        let empty_with_bins = analyze_spectral(
            &audio,
            400..400,
            48_000,
            SpectralOptions {
                include_bins: true,
                ..options(256)
            },
        )
        .unwrap();
        assert_eq!(empty_with_bins.bin_power, None);
        assert!(
            empty_with_bins
                .channels
                .iter()
                .all(|channel| channel.bin_power.is_none())
        );
    }

    #[test]
    fn fft_range_never_reads_samples_outside_selected_range_and_repeats_exactly() {
        let mut values = vec![0.0; 800];
        values[..200].fill(0.9);
        values[600..].fill(-0.8);
        let audio = signal(&values);
        let first = analyze_spectral(&audio, 250..550, 48_000, options(256)).unwrap();
        let second = analyze_spectral(&audio, 250..550, 48_000, options(256)).unwrap();
        assert_eq!(first, second);
        assert_eq!(first.total_power, Some(0.0));
    }

    #[test]
    fn bands_use_half_open_integer_bin_center_boundaries_and_mark_unavailable_bands() {
        let mut bins = vec![0.0; 32_769];
        for index in [
            0, 19, 20, 59, 60, 249, 250, 499, 500, 1_999, 2_000, 3_999, 4_000, 5_999, 6_000,
            19_999, 20_000,
        ] {
            bins[index] = 1.0;
        }
        let bands = band_powers(&bins, bins.iter().sum(), 65_536, 65_536).unwrap();
        let counts = bands.iter().map(|band| band.bin_count).collect::<Vec<_>>();
        assert_eq!(
            counts,
            [20, 40, 190, 250, 1_500, 2_000, 2_000, 14_000, 12_769]
        );
        assert_eq!(
            bands
                .iter()
                .map(|band| band.power.unwrap_or(0.0))
                .sum::<f64>(),
            17.0
        );
        assert!(
            (bands
                .iter()
                .map(|band| band.power_ratio.unwrap())
                .sum::<f64>()
                - 1.0)
                .abs()
                < 1e-12
        );
    }

    #[test]
    fn nyquist_clipping_marks_bands_partial_or_unavailable() {
        let audio = signal(&vec![0.1; 4_096]);
        let result = analyze_spectral(&audio, 0..4_096, 7_000, options(4_096)).unwrap();
        assert_eq!(result.bands[5].coverage, "partial"); // 2–4 kHz is present through Nyquist.
        assert_eq!(result.bands[6].coverage, "unavailable");
        assert_eq!(result.bands[7].coverage, "unavailable");
        assert_eq!(result.bands[8].coverage, "unavailable");
        assert!(result.bands[7].power.is_none());
    }

    #[test]
    fn plateau_peaks_choose_the_lowest_bin_and_rank_ties_by_frequency() {
        let peaks = dominant_peaks(&[0.0, 1.0, 2.0, 2.0, 1.0, 2.0, 1.0], 12, 12.0, 5);
        assert_eq!(
            peaks.iter().map(|peak| peak.bin_index).collect::<Vec<_>>(),
            [2, 5]
        );
        let silent = dominant_peaks(&[0.0; 8], 14, 48_000.0, 10);
        assert!(silent.is_empty());
        let zero_bands = band_powers(&[0.0; 5], 0.0, 8, 8_000).unwrap();
        assert!(zero_bands.iter().all(|band| band.power_ratio.is_none()));
    }

    #[test]
    fn fft_sizes_hops_bin_limit_and_work_estimates_are_checked() {
        let mut invalid = options(128);
        assert_eq!(
            estimate_spectral_work(1_000, 48_000, 2, invalid),
            Err(SpectralError::InvalidFftSize)
        );
        invalid = options(256);
        invalid.hop_frames = 63;
        assert_eq!(
            estimate_spectral_work(1_000, 48_000, 2, invalid),
            Err(SpectralError::InvalidHop)
        );
        let bins = SpectralOptions {
            include_bins: true,
            ..options(32_768)
        };
        assert_eq!(
            estimate_spectral_work(1, 48_000, 2, bins)
                .unwrap()
                .output_bin_count,
            49_155
        );
        assert!(matches!(
            estimate_spectral_work(1, 48_000, 3, bins),
            Err(SpectralError::TooManyOutputBins { .. })
        ));
        let estimate = estimate_spectral_work(1, 48_000, 2, options(256)).unwrap();
        assert_eq!(estimate.fft_window_count, 1);
        assert_eq!(estimate.padding_frames, 255);
        let exact_window_limit = estimate_spectral_work(
            256 + (MAX_FFT_WINDOW_COUNT - 1) * 256,
            48_000,
            1,
            SpectralOptions {
                fft_size: 256,
                hop_frames: 256,
                peak_count: 64,
                ..options(256)
            },
        )
        .unwrap();
        assert_eq!(exact_window_limit.fft_window_count, MAX_FFT_WINDOW_COUNT);
        let over_windows = estimate_spectral_work(
            256 + MAX_FFT_WINDOW_COUNT * 256,
            48_000,
            1,
            SpectralOptions {
                fft_size: 256,
                hop_frames: 256,
                ..options(256)
            },
        );
        assert!(matches!(
            over_windows,
            Err(SpectralError::TooManyFftWindows { .. })
        ));
        let work_at_limit = estimate_spectral_work(
            32_768 + (508 - 1) * 32_768,
            48_000,
            1,
            SpectralOptions {
                fft_size: 32_768,
                hop_frames: 32_768,
                ..options(32_768)
            },
        )
        .unwrap();
        assert!(work_at_limit.work_estimate <= MAX_SPECTRAL_WORK_ESTIMATE);
        let over_work = estimate_spectral_work(
            32_768 + (509 - 1) * 32_768,
            48_000,
            1,
            SpectralOptions {
                fft_size: 32_768,
                hop_frames: 32_768,
                ..options(32_768)
            },
        );
        assert!(matches!(over_work, Err(SpectralError::TooMuchWork { .. })));
        assert!(matches!(
            estimate_spectral_work(
                1,
                48_000,
                1,
                SpectralOptions {
                    peak_count: 65,
                    ..options(256)
                }
            ),
            Err(SpectralError::InvalidPeakCount)
        ));
    }

    #[test]
    fn requested_bin_vectors_are_only_returned_when_requested() {
        let audio = signal(&vec![0.1; 256]);
        let plain = analyze_spectral(&audio, 0..256, 48_000, options(256)).unwrap();
        assert!(plain.bin_power.is_none());
        assert!(plain.channels[0].bin_power.is_none());
        let requested = analyze_spectral(
            &audio,
            0..256,
            48_000,
            SpectralOptions {
                include_bins: true,
                ..options(256)
            },
        )
        .unwrap();
        assert_eq!(requested.bin_power.as_ref().unwrap().len(), 129);
        assert_eq!(requested.channels[0].bin_power.as_ref().unwrap().len(), 129);
    }

    #[test]
    fn spectral_features_use_power_weights_and_define_zero_cases() {
        let weighted = spectral_features(Some(&[0.0, 1.0, 3.0, 0.0, 0.0]), 8);
        assert!((weighted.centroid_hz.unwrap() - 1.75).abs() < 1e-12);
        assert!((weighted.bandwidth_hz.unwrap() - 0.433_012_701_892_219_3).abs() < 1e-12);
        assert_eq!(weighted.rolloff_85_hz, Some(2.0));
        assert_eq!(weighted.rolloff_95_hz, Some(2.0));
        assert_eq!(weighted.flatness, Some(0.0));

        let thresholds = spectral_features(Some(&[0.0, 0.85, 0.10, 0.05, 0.0]), 8);
        assert_eq!(thresholds.rolloff_85_hz, Some(1.0));
        assert_eq!(thresholds.rolloff_95_hz, Some(2.0));

        let equal = spectral_features(Some(&[0.25; 5]), 8);
        assert_eq!(equal.flatness, Some(1.0));
        let single = spectral_features(Some(&[0.0, 2.0, 0.0, 0.0, 0.0]), 8);
        assert_eq!(single.centroid_hz, Some(1.0));
        assert_eq!(single.bandwidth_hz, Some(0.0));
        assert_eq!(single.flatness, Some(0.0));
        assert_eq!(spectral_features(Some(&[0.0; 5]), 8), empty_features());
        assert_eq!(spectral_features(None, 8), empty_features());

        let tiny = spectral_features(Some(&[1.0e-300; 5]), 8);
        assert!((tiny.flatness.unwrap() - 1.0).abs() < 1e-12);
        assert!(tiny.centroid_hz.unwrap().is_finite());
    }

    #[test]
    fn normalized_power_flux_is_total_variation_and_undefined_across_silence() {
        assert_eq!(normalized_power_flux(&[1.0, 0.0], &[2.0, 0.0]), Some(0.0));
        assert_eq!(normalized_power_flux(&[1.0, 0.0], &[0.0, 1.0]), Some(1.0));
        assert!((normalized_power_flux(&[1.0, 1.0], &[3.0, 1.0]).unwrap() - 0.25).abs() < 1e-12);
        assert_eq!(normalized_power_flux(&[0.0, 0.0], &[1.0, 0.0]), None);
        assert_eq!(normalized_power_flux(&[1.0, 0.0], &[0.0, 0.0]), None);

        let mut summary = FluxAccumulator::default();
        summary.record(Some(0.5), 100);
        summary.record(None, 200);
        summary.record(Some(0.5), 300);
        let summary = summary.summary();
        assert_eq!(summary.valid_transition_count, 2);
        assert_eq!(summary.undefined_transition_count, 1);
        assert_eq!(summary.mean, Some(0.5));
        assert_eq!(summary.maximum, Some(0.5));
        assert_eq!(summary.maximum_frame, Some(100));
    }

    #[test]
    fn temporal_intervals_assign_by_observed_center_and_preserve_cross_boundary_coverage() {
        let audio = signal(
            &(0..1_024)
                .map(|n| 0.2 * (2.0 * core::f64::consts::PI * 8.0 * n as f64 / 256.0).sin())
                .collect::<Vec<_>>(),
        );
        let options = SpectralOptions {
            fft_size: 256,
            hop_frames: 128,
            ..options(256)
        };
        let legacy = analyze_spectral(&audio, 0..1_024, 1_024, options).unwrap();
        let compact = analyze_spectral_extended(
            &audio,
            0..1_024,
            1_024,
            options,
            SpectralExtras {
                include_features: true,
                temporal_interval_frames: Some(256),
                temporal_detail: TemporalDetail::Compact,
            },
        )
        .unwrap();
        assert_eq!(compact.fft_window_count, 7);
        assert_eq!(compact.fft_window_count, legacy.fft_window_count);
        assert_eq!(compact.total_power, legacy.total_power);
        assert_eq!(compact.bands, legacy.bands);
        assert_eq!(compact.dominant_peaks, legacy.dominant_peaks);
        assert_eq!(compact.channels, legacy.channels);
        assert_eq!(compact.bin_power, legacy.bin_power);
        assert_eq!(compact.temporal.as_ref().unwrap().rows.len(), 4);
        let rows = &compact.temporal.as_ref().unwrap().rows;
        assert_eq!(
            rows.iter()
                .map(|row| row.fft_window_count)
                .collect::<Vec<_>>(),
            [1, 2, 2, 2]
        );
        assert_eq!((rows[1].start_frame, rows[1].end_frame), (256, 512));
        assert_eq!(
            (rows[1].observed_start_frame, rows[1].observed_end_frame),
            (Some(128), Some(512))
        );
        assert_eq!(rows[1].channels.len(), 0);
        assert_eq!(
            rows.iter().map(|row| row.fft_window_count).sum::<u64>(),
            compact.fft_window_count
        );
        let weighted_temporal_total = rows
            .iter()
            .filter_map(|row| {
                row.total_power
                    .map(|power| power * row.fft_window_count as f64)
            })
            .sum::<f64>()
            / compact.fft_window_count as f64;
        assert!((weighted_temporal_total - compact.total_power.unwrap()).abs() < 1e-12);
        assert!(compact.features.is_some());

        let detailed = analyze_spectral_extended(
            &audio,
            0..1_024,
            1_024,
            options,
            SpectralExtras {
                include_features: true,
                temporal_interval_frames: Some(256),
                temporal_detail: TemporalDetail::Detailed,
            },
        )
        .unwrap();
        let detailed_rows = &detailed.temporal.as_ref().unwrap().rows;
        for (left, right) in rows.iter().zip(detailed_rows) {
            assert_eq!(left.start_frame, right.start_frame);
            assert_eq!(left.total_power, right.total_power);
            assert_eq!(left.features, right.features);
            assert_eq!(right.channels.len(), 1);
        }

        let zero = analyze_spectral_extended(
            &audio,
            300..300,
            1_024,
            options,
            SpectralExtras {
                include_features: true,
                temporal_interval_frames: Some(100),
                temporal_detail: TemporalDetail::Compact,
            },
        )
        .unwrap();
        assert!(zero.temporal.unwrap().rows.is_empty());
        assert_eq!(zero.features.unwrap().summary.centroid_hz, None);
    }

    #[test]
    fn spectral_flux_uses_adjacent_windows_and_temporal_later_center_without_reset() {
        let values = (0..512)
            .map(|n| {
                let local = n % 256;
                let bin = if n < 256 { 8.0 } else { 16.0 };
                0.3 * (2.0 * core::f64::consts::PI * bin * local as f64 / 256.0).sin()
            })
            .collect::<Vec<_>>();
        let audio = signal(&values);
        let options = SpectralOptions {
            fft_size: 256,
            hop_frames: 256,
            ..options(256)
        };
        let result = analyze_spectral_extended(
            &audio,
            0..512,
            1_024,
            options,
            SpectralExtras {
                include_features: true,
                temporal_interval_frames: Some(128),
                temporal_detail: TemporalDetail::Detailed,
            },
        )
        .unwrap();
        let flux = &result.features.as_ref().unwrap().flux;
        assert_eq!(flux.valid_transition_count, 1);
        assert_eq!(flux.undefined_transition_count, 0);
        assert!((flux.maximum.unwrap() - 1.0).abs() < 1e-6);
        assert_eq!(flux.maximum_frame, Some(384));
        let rows = &result.temporal.unwrap().rows;
        assert_eq!(
            rows.iter()
                .map(|row| row.fft_window_count)
                .collect::<Vec<_>>(),
            [0, 1, 0, 1]
        );
        assert_eq!(rows[3].flux.valid_transition_count, 1);
        assert_eq!(rows[3].flux.maximum_frame, Some(384));
        assert_eq!(rows[0].flux.valid_transition_count, 0);
        assert_eq!(rows[0].flux.undefined_transition_count, 0);

        let silent_then_tone = signal(
            &(0..512)
                .map(|n| {
                    if n < 256 {
                        0.0
                    } else {
                        0.2 * (2.0 * core::f64::consts::PI * 16.0 * (n % 256) as f64 / 256.0).sin()
                    }
                })
                .collect::<Vec<_>>(),
        );
        let silent_flux = analyze_spectral_extended(
            &silent_then_tone,
            0..512,
            1_024,
            options,
            SpectralExtras {
                include_features: true,
                ..SpectralExtras::default()
            },
        )
        .unwrap()
        .features
        .unwrap()
        .flux;
        assert_eq!(silent_flux.valid_transition_count, 0);
        assert_eq!(silent_flux.undefined_transition_count, 1);
        assert_eq!(silent_flux.mean, None);
    }

    #[test]
    fn temporal_limits_count_compact_and_detailed_records_and_cells() {
        assert_eq!(
            estimate_temporal_report(4_096, 2, 1, 0, 256, TemporalDetail::Compact),
            Ok((4_096, 0))
        );
        assert_eq!(
            estimate_temporal_report(4_097, 2, 1, 0, 256, TemporalDetail::Compact),
            Err(SpectralError::TooManyTemporalIntervals {
                used: 4_097,
                limit: MAX_TEMPORAL_INTERVALS,
            })
        );
        assert_eq!(
            estimate_temporal_report(2_730, 1, 1, 0, 256, TemporalDetail::Detailed),
            Ok((2_730, 0))
        );
        assert_eq!(
            estimate_temporal_report(4_096, 2, 1, 0, 256, TemporalDetail::Detailed),
            Err(SpectralError::TooManyTemporalNumericCells {
                used: 589_824,
                limit: MAX_TEMPORAL_NUMERIC_CELLS,
            })
        );
        assert!(matches!(
            estimate_temporal_report(4_096, 8, 1, 0, 256, TemporalDetail::Detailed),
            Err(SpectralError::TooManyTemporalChannelRecords { .. })
        ));
        assert_eq!(
            estimate_temporal_report(1, 1, 0, 0, 256, TemporalDetail::Compact),
            Err(SpectralError::InvalidTemporalInterval)
        );
        assert_eq!(
            estimate_temporal_report(0, 1, 100, 0, 256, TemporalDetail::Compact),
            Ok((0, 0))
        );
    }

    #[test]
    fn temporal_summary_work_is_bounded_from_active_intervals_and_output_channels() {
        assert_eq!(
            estimate_temporal_report(953, 1, 1, 953, 32_768, TemporalDetail::Compact),
            Ok((953, 249_838_480))
        );
        assert_eq!(
            estimate_temporal_report(954, 1, 1, 954, 32_768, TemporalDetail::Compact),
            Err(SpectralError::TooMuchTemporalWork {
                used: 250_100_640,
                limit: MAX_TEMPORAL_SUMMARY_WORK_ESTIMATE,
            })
        );
        // Empty intervals do not pay the per-bin feature summary cost.
        assert_eq!(
            estimate_temporal_report(84, 64, 1, 1, 32_768, TemporalDetail::Detailed),
            Ok((84, 17_040_400))
        );
    }
}
