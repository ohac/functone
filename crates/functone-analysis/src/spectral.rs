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

/// Analyze an absolute half-open range. Only the range's samples are observed.
pub fn analyze_spectral(
    audio: &AudioBuffer,
    range: Range<u64>,
    sample_rate: u32,
    options: SpectralOptions,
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
    let mut all_channel_bins = Vec::with_capacity(channel_count);
    let mut all_channel_results = Vec::with_capacity(channel_count);
    let mut complex = vec![Complex::new(0.0, 0.0); fft_size];
    let mut scratch = vec![Complex::new(0.0, 0.0); scratch_len];

    for channel in 0..channel_count {
        let samples = audio
            .channel(channel)
            .ok_or(SpectralError::ArithmeticOverflow)?;
        let mut sums = vec![0.0_f64; bin_count];
        for window_index in 0..estimate.fft_window_count {
            complex.fill(Complex::new(0.0, 0.0));
            let start_offset = if range_frames < fft_size as u64 {
                0
            } else {
                usize::try_from(window_index)
                    .ok()
                    .and_then(|index| index.checked_mul(options.hop_frames))
                    .ok_or(SpectralError::ArithmeticOverflow)?
            };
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
                sums[bin] += one_sided * magnitude_squared / normalization;
            }
        }
        if estimate.fft_window_count > 0 {
            for power in &mut sums {
                *power /= estimate.fft_window_count as f64;
                if !power.is_finite() || *power < 0.0 {
                    return Err(SpectralError::NonFinitePower);
                }
            }
        }
        all_channel_bins.push(sums);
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
    let bin_power = if options.include_bins {
        aggregate_bins
    } else {
        None
    };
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
                ..options(256)
            },
        )
        .unwrap();
        let expected = ((0.2_f64.powi(2) / 2.0) + (0.4_f64.powi(2) / 2.0)) / 2.0;
        assert_eq!(result.fft_window_count, 2);
        assert!((result.total_power.unwrap() - expected).abs() < 2e-7);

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
}
