//! Bounded, time-domain signal measurements over decoded PCM samples.
//!
//! The API is file-system and serialization independent. Input samples are
//! Functone's decoded Q4.28 values; absolute frame positions are relative to
//! the original buffer, not to a selected slice.

use core::ops::Range;
use functone_core::{AudioBuffer, PcmFormat, Q28_SCALE};

pub const MAX_WINDOW_COUNT: usize = 4_096;
pub const MAX_SILENCE_REGION_COUNT: usize = 4_096;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TimeDomainAnalysisError {
    RangeOutOfBounds,
    InvalidWindowLength,
    TooManyWindows,
    InvalidSilenceThreshold,
    InvalidMinimumSilenceDuration,
    TooManyExactSilenceRegions,
    TooManyThresholdSilenceRegions,
    ArithmeticOverflow,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SignalStatistics {
    pub sample_count: u64,
    pub minimum_raw: Option<i32>,
    pub maximum_raw: Option<i32>,
    pub minimum: Option<f64>,
    pub maximum: Option<f64>,
    pub absolute_peak_raw: Option<u32>,
    pub peak: Option<f64>,
    pub peak_dbfs: Option<f64>,
    pub peak_frame: Option<u64>,
    pub peak_channel: Option<usize>,
    pub rms: Option<f64>,
    pub rms_dbfs: Option<f64>,
    pub dc_offset: Option<f64>,
    pub crest_factor: Option<f64>,
    pub crest_factor_db: Option<f64>,
    /// Count of decoded samples that encode to either PCM rail. This does not
    /// infer whether clipping occurred earlier in the signal path.
    pub full_scale_count: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ChannelStatistics {
    pub channel: usize,
    pub statistics: SignalStatistics,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AudioStatistics {
    pub frame_count: u64,
    pub sample_count: u64,
    pub statistics: SignalStatistics,
    pub channels: Vec<ChannelStatistics>,
    pub lr_correlation_coefficient: Option<f64>,
    /// `20 log10(left RMS / right RMS)`, positive when Left is stronger.
    pub lr_rms_balance_db: Option<f64>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SilenceRegion {
    pub start_frame: u64,
    pub end_frame: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AnalysisWindow {
    pub start_frame: u64,
    pub end_frame: u64,
    pub statistics: AudioStatistics,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TimeDomainAnalysis {
    pub range: Range<u64>,
    /// Threshold after ties-to-even conversion to an unsigned Q4.28 magnitude.
    pub silence_threshold_raw: u32,
    pub silence_threshold_linear: f64,
    pub minimum_silence_frames: u64,
    pub statistics: AudioStatistics,
    pub exact_silence: Vec<SilenceRegion>,
    pub threshold_silence: Vec<SilenceRegion>,
    /// Empty when window analysis was not requested.
    pub windows: Vec<AnalysisWindow>,
}

struct SignalAccumulators {
    sample_count: u64,
    minimum_raw: i32,
    maximum_raw: i32,
    absolute_peak_raw: u32,
    peak_frame: Option<u64>,
    peak_channel: Option<usize>,
    sum: i128,
    sum_squares: u128,
    full_scale_count: u64,
}

/// Analyze an absolute half-open frame range of a decoded Q4.28 WAV buffer.
///
/// Window ranges are contiguous, non-overlapping and anchored to `range.start`.
/// Silence is detected on the whole selected range, independent of window
/// boundaries. `minimum_silence_frames` must be positive.
pub fn analyze_time_domain(
    audio: &AudioBuffer,
    format: PcmFormat,
    range: Range<u64>,
    window_frames: Option<u64>,
    silence_threshold_dbfs: f64,
    minimum_silence_frames: u64,
) -> Result<TimeDomainAnalysis, TimeDomainAnalysisError> {
    let total_frames = u64::try_from(audio.frame_count())
        .map_err(|_| TimeDomainAnalysisError::ArithmeticOverflow)?;
    if range.start > range.end || range.end > total_frames {
        return Err(TimeDomainAnalysisError::RangeOutOfBounds);
    }
    if window_frames == Some(0) {
        return Err(TimeDomainAnalysisError::InvalidWindowLength);
    }
    if !silence_threshold_dbfs.is_finite() || silence_threshold_dbfs > 0.0 {
        return Err(TimeDomainAnalysisError::InvalidSilenceThreshold);
    }
    if minimum_silence_frames == 0 {
        return Err(TimeDomainAnalysisError::InvalidMinimumSilenceDuration);
    }
    let threshold_value = 10.0_f64.powf(silence_threshold_dbfs / 20.0) * Q28_SCALE as f64;
    let silence_threshold_raw = round_ties_even(threshold_value).clamp(0, Q28_SCALE as i128) as u32;
    let range_len = range.end - range.start;
    let window_count = if let Some(window) = window_frames {
        if range_len == 0 {
            0
        } else {
            usize::try_from(1 + (range_len - 1) / window)
                .map_err(|_| TimeDomainAnalysisError::ArithmeticOverflow)?
        }
    } else {
        0
    };
    if window_count > MAX_WINDOW_COUNT {
        return Err(TimeDomainAnalysisError::TooManyWindows);
    }

    let start =
        usize::try_from(range.start).map_err(|_| TimeDomainAnalysisError::ArithmeticOverflow)?;
    let end =
        usize::try_from(range.end).map_err(|_| TimeDomainAnalysisError::ArithmeticOverflow)?;
    let statistics = analyze_range(audio, format, start..end)?;
    let exact_silence = silence_regions(
        audio,
        start..end,
        0,
        minimum_silence_frames,
        MAX_SILENCE_REGION_COUNT,
        TimeDomainAnalysisError::TooManyExactSilenceRegions,
    )?;
    let threshold_silence = silence_regions(
        audio,
        start..end,
        silence_threshold_raw,
        minimum_silence_frames,
        MAX_SILENCE_REGION_COUNT,
        TimeDomainAnalysisError::TooManyThresholdSilenceRegions,
    )?;

    let mut windows = Vec::with_capacity(window_count);
    if let Some(window) = window_frames {
        let mut window_start = range.start;
        while window_start < range.end {
            let window_end = window_start
                .checked_add(window)
                .unwrap_or(u64::MAX)
                .min(range.end);
            windows.push(AnalysisWindow {
                start_frame: window_start,
                end_frame: window_end,
                statistics: analyze_range(
                    audio,
                    format,
                    usize::try_from(window_start)
                        .map_err(|_| TimeDomainAnalysisError::ArithmeticOverflow)?
                        ..usize::try_from(window_end)
                            .map_err(|_| TimeDomainAnalysisError::ArithmeticOverflow)?,
                )?,
            });
            window_start = window_end;
        }
    }

    Ok(TimeDomainAnalysis {
        range,
        silence_threshold_raw,
        silence_threshold_linear: silence_threshold_raw as f64 / Q28_SCALE as f64,
        minimum_silence_frames,
        statistics,
        exact_silence,
        threshold_silence,
        windows,
    })
}

fn analyze_range(
    audio: &AudioBuffer,
    format: PcmFormat,
    range: Range<usize>,
) -> Result<AudioStatistics, TimeDomainAnalysisError> {
    let frames = range.end - range.start;
    let channels = audio.channel_count();
    let sample_count = frames
        .checked_mul(channels)
        .and_then(|count| u64::try_from(count).ok())
        .ok_or(TimeDomainAnalysisError::ArithmeticOverflow)?;
    let mut channel_statistics = Vec::with_capacity(channels);
    for channel in 0..channels {
        channel_statistics.push(ChannelStatistics {
            channel,
            statistics: stats_for_samples(
                audio.channel(channel).expect("valid AudioBuffer channel"),
                range.clone(),
                channel,
                format,
            )?,
        });
    }

    let statistics = if frames == 0 {
        empty_statistics()
    } else {
        let mut minimum = i32::MAX;
        let mut maximum = i32::MIN;
        let mut absolute_peak = 0_u32;
        let mut peak_frame = None;
        let mut peak_channel = None;
        let mut sum = 0_i128;
        let mut sum_squares = 0_u128;
        let mut full_scale_count = 0_u64;
        let (pcm_minimum, pcm_maximum) = pcm_rails(format);
        // Frame-major traversal defines equal-peak order: earliest frame,
        // then lowest channel index.
        for frame in range.clone() {
            for channel in 0..channels {
                let raw = audio.channel(channel).expect("valid AudioBuffer channel")[frame].raw();
                minimum = minimum.min(raw);
                maximum = maximum.max(raw);
                let magnitude = raw.unsigned_abs();
                if peak_frame.is_none() || magnitude > absolute_peak {
                    absolute_peak = magnitude;
                    peak_frame = Some(frame as u64);
                    peak_channel = Some(channel);
                }
                sum = sum
                    .checked_add(i128::from(raw))
                    .ok_or(TimeDomainAnalysisError::ArithmeticOverflow)?;
                let magnitude = u128::from(magnitude);
                sum_squares = sum_squares
                    .checked_add(magnitude * magnitude)
                    .ok_or(TimeDomainAnalysisError::ArithmeticOverflow)?;
                let sample = audio.channel(channel).expect("valid AudioBuffer channel")[frame];
                let encoded = match format {
                    PcmFormat::Pcm16 => i32::from(sample.to_pcm16()),
                    PcmFormat::Pcm24 => sample.to_pcm24(),
                };
                full_scale_count += u64::from(encoded == pcm_minimum || encoded == pcm_maximum);
            }
        }
        stats_from_accumulators(SignalAccumulators {
            sample_count,
            minimum_raw: minimum,
            maximum_raw: maximum,
            absolute_peak_raw: absolute_peak,
            peak_frame,
            peak_channel,
            sum,
            sum_squares,
            full_scale_count,
        })
    };

    let lr_correlation_coefficient = if channels == 2 && frames >= 2 {
        correlation(
            &audio.channel(0).expect("valid left channel")[range.clone()],
            &audio.channel(1).expect("valid right channel")[range.clone()],
        )
    } else {
        None
    };
    let lr_rms_balance_db = if channels == 2 {
        match (
            channel_statistics[0].statistics.rms,
            channel_statistics[1].statistics.rms,
        ) {
            (Some(left), Some(right)) if left > 0.0 && right > 0.0 => {
                finite(20.0 * (left / right).log10())
            }
            _ => None,
        }
    } else {
        None
    };

    Ok(AudioStatistics {
        frame_count: frames as u64,
        sample_count,
        statistics,
        channels: channel_statistics,
        lr_correlation_coefficient,
        lr_rms_balance_db,
    })
}

fn stats_for_samples(
    samples: &[functone_core::Sample],
    range: Range<usize>,
    channel: usize,
    format: PcmFormat,
) -> Result<SignalStatistics, TimeDomainAnalysisError> {
    if range.is_empty() {
        return Ok(empty_statistics());
    }
    let sample_count = u64::try_from(range.end - range.start)
        .map_err(|_| TimeDomainAnalysisError::ArithmeticOverflow)?;
    let (pcm_minimum, pcm_maximum) = pcm_rails(format);
    let mut minimum = i32::MAX;
    let mut maximum = i32::MIN;
    let mut absolute_peak = 0_u32;
    let mut peak_frame = None;
    let mut sum = 0_i128;
    let mut sum_squares = 0_u128;
    let mut full_scale_count = 0_u64;
    for frame in range {
        let sample = samples[frame];
        let raw = sample.raw();
        minimum = minimum.min(raw);
        maximum = maximum.max(raw);
        let magnitude = raw.unsigned_abs();
        if peak_frame.is_none() || magnitude > absolute_peak {
            absolute_peak = magnitude;
            peak_frame = Some(frame as u64);
        }
        sum = sum
            .checked_add(i128::from(raw))
            .ok_or(TimeDomainAnalysisError::ArithmeticOverflow)?;
        let magnitude = u128::from(magnitude);
        sum_squares = sum_squares
            .checked_add(magnitude * magnitude)
            .ok_or(TimeDomainAnalysisError::ArithmeticOverflow)?;
        let encoded = match format {
            PcmFormat::Pcm16 => i32::from(sample.to_pcm16()),
            PcmFormat::Pcm24 => sample.to_pcm24(),
        };
        full_scale_count += u64::from(encoded == pcm_minimum || encoded == pcm_maximum);
    }
    Ok(stats_from_accumulators(SignalAccumulators {
        sample_count,
        minimum_raw: minimum,
        maximum_raw: maximum,
        absolute_peak_raw: absolute_peak,
        peak_frame,
        peak_channel: Some(channel),
        sum,
        sum_squares,
        full_scale_count,
    }))
}

fn stats_from_accumulators(accumulators: SignalAccumulators) -> SignalStatistics {
    if accumulators.sample_count == 0 {
        return empty_statistics();
    }
    let scale = Q28_SCALE as f64;
    let peak = f64::from(accumulators.absolute_peak_raw) / scale;
    let rms = ((accumulators.sum_squares as f64 / accumulators.sample_count as f64).sqrt()) / scale;
    let dc_offset = (accumulators.sum as f64 / accumulators.sample_count as f64) / scale;
    let crest_factor = (rms > 0.0).then_some(peak / rms);
    SignalStatistics {
        sample_count: accumulators.sample_count,
        minimum_raw: Some(accumulators.minimum_raw),
        maximum_raw: Some(accumulators.maximum_raw),
        minimum: Some(f64::from(accumulators.minimum_raw) / scale),
        maximum: Some(f64::from(accumulators.maximum_raw) / scale),
        absolute_peak_raw: Some(accumulators.absolute_peak_raw),
        peak: Some(peak),
        peak_dbfs: (peak > 0.0).then(|| 20.0 * peak.log10()),
        peak_frame: accumulators.peak_frame,
        peak_channel: accumulators.peak_channel,
        rms: Some(rms),
        rms_dbfs: (rms > 0.0).then(|| 20.0 * rms.log10()),
        dc_offset: Some(dc_offset),
        crest_factor,
        crest_factor_db: crest_factor.map(|value| 20.0 * value.log10()),
        full_scale_count: accumulators.full_scale_count,
    }
}

fn empty_statistics() -> SignalStatistics {
    SignalStatistics {
        sample_count: 0,
        minimum_raw: None,
        maximum_raw: None,
        minimum: None,
        maximum: None,
        absolute_peak_raw: None,
        peak: None,
        peak_dbfs: None,
        peak_frame: None,
        peak_channel: None,
        rms: None,
        rms_dbfs: None,
        dc_offset: None,
        crest_factor: None,
        crest_factor_db: None,
        full_scale_count: 0,
    }
}

fn pcm_rails(format: PcmFormat) -> (i32, i32) {
    match format {
        PcmFormat::Pcm16 => (i16::MIN as i32, i16::MAX as i32),
        PcmFormat::Pcm24 => (-8_388_608, 8_388_607),
    }
}

fn correlation(left: &[functone_core::Sample], right: &[functone_core::Sample]) -> Option<f64> {
    if left.len() != right.len() || left.len() < 2 {
        return None;
    }
    let scale = Q28_SCALE as f64;
    let count = left.len() as f64;
    let left_mean = left
        .iter()
        .map(|sample| sample.raw() as f64 / scale)
        .sum::<f64>()
        / count;
    let right_mean = right
        .iter()
        .map(|sample| sample.raw() as f64 / scale)
        .sum::<f64>()
        / count;
    let (mut covariance, mut left_variance, mut right_variance) = (0.0, 0.0, 0.0);
    for (left, right) in left.iter().zip(right) {
        let left_delta = left.raw() as f64 / scale - left_mean;
        let right_delta = right.raw() as f64 / scale - right_mean;
        covariance += left_delta * right_delta;
        left_variance += left_delta * left_delta;
        right_variance += right_delta * right_delta;
    }
    if left_variance == 0.0 || right_variance == 0.0 {
        return None;
    }
    finite(covariance / (left_variance.sqrt() * right_variance.sqrt()))
        .map(|value| value.clamp(-1.0, 1.0))
}

fn finite(value: f64) -> Option<f64> {
    value.is_finite().then_some(value)
}

fn round_ties_even(value: f64) -> i128 {
    let floor = value.floor();
    let fraction = value - floor;
    if fraction < 0.5 {
        floor as i128
    } else if fraction > 0.5 || (floor as i128) % 2 != 0 {
        floor as i128 + 1
    } else {
        floor as i128
    }
}

fn silence_regions(
    audio: &AudioBuffer,
    range: Range<usize>,
    threshold_raw: u32,
    minimum_frames: u64,
    maximum_regions: usize,
    overflow: TimeDomainAnalysisError,
) -> Result<Vec<SilenceRegion>, TimeDomainAnalysisError> {
    let mut regions = Vec::new();
    let mut run_start = None;
    for frame in range.clone() {
        let silent = (0..audio.channel_count()).all(|channel| {
            let raw = audio.channel(channel).expect("valid AudioBuffer channel")[frame].raw();
            raw.unsigned_abs() <= threshold_raw
        });
        match (run_start, silent) {
            (None, true) => run_start = Some(frame),
            (Some(start), false) => {
                push_region(
                    &mut regions,
                    start,
                    frame,
                    minimum_frames,
                    maximum_regions,
                    overflow,
                )?;
                run_start = None;
            }
            _ => {}
        }
    }
    if let Some(start) = run_start {
        push_region(
            &mut regions,
            start,
            range.end,
            minimum_frames,
            maximum_regions,
            overflow,
        )?;
    }
    Ok(regions)
}

fn push_region(
    regions: &mut Vec<SilenceRegion>,
    start: usize,
    end: usize,
    minimum_frames: u64,
    maximum_regions: usize,
    overflow: TimeDomainAnalysisError,
) -> Result<(), TimeDomainAnalysisError> {
    let length = end - start;
    if u64::try_from(length).map_err(|_| TimeDomainAnalysisError::ArithmeticOverflow)?
        < minimum_frames
    {
        return Ok(());
    }
    if regions.len() == maximum_regions {
        return Err(overflow);
    }
    regions.push(SilenceRegion {
        start_frame: start as u64,
        end_frame: end as u64,
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use functone_core::{Sample, encode_wav};

    fn audio(channels: Vec<Vec<i32>>) -> AudioBuffer {
        AudioBuffer::from_channels(
            channels
                .into_iter()
                .map(|channel| channel.into_iter().map(Sample::from_raw).collect())
                .collect(),
        )
        .unwrap()
    }

    fn analyze(
        audio: &AudioBuffer,
        format: PcmFormat,
        range: Range<u64>,
        window: Option<u64>,
        threshold: f64,
        min_silence: u64,
    ) -> TimeDomainAnalysis {
        analyze_time_domain(audio, format, range, window, threshold, min_silence).unwrap()
    }

    #[test]
    fn known_sine_samples_have_expected_peak_rms_dc_and_crest_factor() {
        let one = Q28_SCALE as i32;
        let audio = audio(vec![vec![0, one, 0, -one]]);
        let report = analyze(&audio, PcmFormat::Pcm24, 0..4, None, -60.0, 1);
        let stats = report.statistics.statistics;
        assert_eq!(stats.minimum_raw, Some(-one));
        assert_eq!(stats.maximum_raw, Some(one));
        assert_eq!(stats.peak_frame, Some(1));
        assert_eq!(stats.peak_channel, Some(0));
        assert!((stats.rms.unwrap() - 0.5_f64.sqrt()).abs() < 1e-8);
        assert_eq!(stats.dc_offset, Some(0.0));
        assert!((stats.crest_factor.unwrap() - 2.0_f64.sqrt()).abs() < 1e-8);
    }

    #[test]
    fn aggregate_rms_uses_all_samples_and_peak_ties_are_frame_then_channel_ordered() {
        let one = Q28_SCALE as i32;
        let audio = audio(vec![vec![one, 0, 0], vec![0, one, 0]]);
        let report = analyze(&audio, PcmFormat::Pcm24, 0..3, None, -60.0, 1);
        let stats = report.statistics.statistics;
        assert_eq!(stats.sample_count, 6);
        assert_eq!(stats.peak_frame, Some(0));
        assert_eq!(stats.peak_channel, Some(0));
        assert!((stats.rms.unwrap() - (1.0_f64 / 3.0).sqrt()).abs() < 1e-8);
    }

    #[test]
    fn pcm_rails_min_signed_abs_and_channel_statistics_are_preserved() {
        let min16 = Sample::from_pcm16(i16::MIN).raw();
        let max16 = Sample::from_pcm16(i16::MAX).raw();
        let pcm16_audio = audio(vec![vec![min16, max16]]);
        let stats = analyze(&pcm16_audio, PcmFormat::Pcm16, 0..2, None, -60.0, 1)
            .statistics
            .statistics;
        assert_eq!(stats.absolute_peak_raw, Some(1_u32 << 28));
        assert_eq!(stats.full_scale_count, 2);
        assert_eq!(stats.minimum_raw, Some(min16));
        assert_eq!(stats.maximum_raw, Some(max16));

        let extreme = audio(vec![vec![i32::MIN, 0]]);
        let stats = analyze(&extreme, PcmFormat::Pcm24, 0..2, None, -60.0, 1)
            .statistics
            .statistics;
        assert_eq!(stats.absolute_peak_raw, Some(1_u32 << 31));
        assert_eq!(stats.peak_frame, Some(0));
    }

    #[test]
    fn all_zero_signal_selects_first_peak_position_and_zero_dbfs_is_null() {
        let audio = audio(vec![vec![0, 0, 0], vec![0, 0, 0]]);
        let stats = analyze(&audio, PcmFormat::Pcm24, 0..3, None, -60.0, 1)
            .statistics
            .statistics;
        assert_eq!(stats.peak, Some(0.0));
        assert_eq!(stats.peak_dbfs, None);
        assert_eq!(stats.peak_frame, Some(0));
        assert_eq!(stats.peak_channel, Some(0));
        assert_eq!(stats.rms_dbfs, None);
    }

    #[test]
    fn stereo_correlation_and_left_positive_balance_are_reported() {
        let one = Q28_SCALE as i32;
        let in_phase = audio(vec![vec![0, one, 0, -one], vec![0, one, 0, -one]]);
        let report = analyze(&in_phase, PcmFormat::Pcm24, 0..4, None, -60.0, 1);
        assert!((report.statistics.lr_correlation_coefficient.unwrap() - 1.0).abs() < 1e-12);
        assert!(report.statistics.lr_rms_balance_db.unwrap().abs() < 1e-12);

        let anti_phase = audio(vec![vec![0, one, 0, -one], vec![0, -one, 0, one]]);
        let report = analyze(&anti_phase, PcmFormat::Pcm24, 0..4, None, -60.0, 1);
        assert!((report.statistics.lr_correlation_coefficient.unwrap() + 1.0).abs() < 1e-12);

        let left_only = audio(vec![vec![0, one, 0, -one], vec![0; 4]]);
        let report = analyze(&left_only, PcmFormat::Pcm24, 0..4, None, -60.0, 1);
        assert!(report.statistics.lr_correlation_coefficient.is_none());
        assert!(report.statistics.lr_rms_balance_db.is_none());
        assert!(report.statistics.channels[1].statistics.rms.unwrap() == 0.0);
    }

    #[test]
    fn mono_short_correlation_and_empty_range_are_null() {
        let one = Q28_SCALE as i32;
        let mono = audio(vec![vec![one]]);
        let report = analyze(&mono, PcmFormat::Pcm24, 0..1, None, -60.0, 1);
        assert!(report.statistics.lr_correlation_coefficient.is_none());
        let empty = analyze(&mono, PcmFormat::Pcm24, 1..1, Some(10), -60.0, 1);
        assert_eq!(empty.statistics.statistics.sample_count, 0);
        assert!(empty.statistics.statistics.rms.is_none());
        assert_eq!(empty.windows.len(), 0);
    }

    #[test]
    fn absolute_range_positions_windows_short_tail_and_cross_window_silence() {
        let one = Q28_SCALE as i32;
        let audio = audio(vec![vec![one, 0, 0, 0, 0, one, 0, 0]]);
        let report = analyze(&audio, PcmFormat::Pcm24, 1..8, Some(3), -60.0, 3);
        assert_eq!(report.windows.len(), 3);
        assert_eq!(
            (report.windows[0].start_frame, report.windows[0].end_frame),
            (1, 4)
        );
        assert_eq!(
            (report.windows[2].start_frame, report.windows[2].end_frame),
            (7, 8)
        );
        assert_eq!(report.windows[0].statistics.statistics.peak_frame, Some(1));
        assert_eq!(
            report.exact_silence,
            vec![SilenceRegion {
                start_frame: 1,
                end_frame: 5
            }]
        );
        assert_eq!(report.threshold_silence, report.exact_silence);
    }

    #[test]
    fn threshold_and_minimum_duration_are_inclusive_at_quantized_boundaries() {
        let half = (Q28_SCALE / 2) as i32;
        let just_above = half + 1;
        let audio = audio(vec![vec![0, half, half, just_above, 0, 0]]);
        let threshold_db = 20.0 * 0.5_f64.log10();
        let report = analyze(&audio, PcmFormat::Pcm24, 0..6, None, threshold_db, 2);
        assert_eq!(report.silence_threshold_raw, half as u32);
        assert_eq!(
            report.exact_silence,
            vec![SilenceRegion {
                start_frame: 4,
                end_frame: 6
            }]
        );
        assert_eq!(
            report.threshold_silence,
            vec![
                SilenceRegion {
                    start_frame: 0,
                    end_frame: 3
                },
                SilenceRegion {
                    start_frame: 4,
                    end_frame: 6
                }
            ]
        );
    }

    #[test]
    fn analysis_rejects_invalid_ranges_and_resource_excess_without_truncation() {
        let audio = audio(vec![vec![0; MAX_WINDOW_COUNT + 1]]);
        assert_eq!(
            analyze_time_domain(&audio, PcmFormat::Pcm16, 0..1, Some(0), -60.0, 1),
            Err(TimeDomainAnalysisError::InvalidWindowLength)
        );
        assert_eq!(
            analyze_time_domain(&audio, PcmFormat::Pcm16, 0..u64::MAX, None, -60.0, 1),
            Err(TimeDomainAnalysisError::RangeOutOfBounds)
        );
        assert_eq!(
            analyze_time_domain(
                &audio,
                PcmFormat::Pcm16,
                0..MAX_WINDOW_COUNT as u64 + 1,
                Some(1),
                -60.0,
                1
            ),
            Err(TimeDomainAnalysisError::TooManyWindows)
        );
        assert_eq!(
            analyze_time_domain(&audio, PcmFormat::Pcm16, 0..1, None, f64::NAN, 1),
            Err(TimeDomainAnalysisError::InvalidSilenceThreshold)
        );
        assert_eq!(
            analyze_time_domain(&audio, PcmFormat::Pcm16, 0..1, None, 0.1, 1),
            Err(TimeDomainAnalysisError::InvalidSilenceThreshold)
        );
        assert_eq!(
            analyze_time_domain(&audio, PcmFormat::Pcm16, 0..1, None, -60.0, 0),
            Err(TimeDomainAnalysisError::InvalidMinimumSilenceDuration)
        );
    }

    #[test]
    fn exact_and_threshold_region_caps_reject_instead_of_truncating() {
        let one = Q28_SCALE as i32;
        let samples: Vec<i32> = (0..(MAX_SILENCE_REGION_COUNT * 2 + 1))
            .map(|index| if index % 2 == 0 { 0 } else { one })
            .collect();
        let audio = audio(vec![samples]);
        assert_eq!(
            analyze_time_domain(
                &audio,
                PcmFormat::Pcm24,
                0..audio.frame_count() as u64,
                None,
                -60.0,
                1
            ),
            Err(TimeDomainAnalysisError::TooManyExactSilenceRegions)
        );
    }

    #[test]
    fn zero_db_threshold_maps_to_one_q28_and_finite_extreme_threshold_maps_to_zero() {
        let audio = audio(vec![vec![Q28_SCALE as i32, i32::MAX]]);
        let at_zero = analyze(&audio, PcmFormat::Pcm24, 0..2, None, 0.0, 1);
        assert_eq!(at_zero.silence_threshold_raw, Q28_SCALE as u32);
        let extreme = analyze(&audio, PcmFormat::Pcm24, 0..2, None, -10000.0, 1);
        assert_eq!(extreme.silence_threshold_raw, 0);
    }

    #[test]
    fn decode_domain_statistics_reconcile_with_pcm16_and_pcm24_wav_rails() {
        for format in [PcmFormat::Pcm16, PcmFormat::Pcm24] {
            let left = vec![Sample::MIN, Sample::MAX];
            let audio = AudioBuffer::from_channels(vec![left]).unwrap();
            let rate = functone_core::SampleRate::new(48_000).unwrap();
            let wav = encode_wav(&audio, rate, format).unwrap();
            let (decoded, _, decoded_format) = functone_core::decode_wav(&wav).unwrap();
            let stats = analyze(&decoded, decoded_format, 0..2, None, -60.0, 1);
            let raw = stats.statistics.statistics;
            assert!(raw.full_scale_count > 0);
            assert!(
                stats.statistics.channels[0]
                    .statistics
                    .minimum_raw
                    .is_some()
            );
        }
    }
}
