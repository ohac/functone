//! Bounded loudness and inter-sample peak analysis for decoded planar Q4.28 audio.
//!
//! Loudness and true-peak calculations use the pinned, safe-Rust `ebur128`
//! implementation. This module owns no files, clocks, or serialization.

use core::ops::Range;
use ebur128::{EbuR128, Mode};
use functone_core::{AudioBuffer, Q28_SCALE};

pub const SUPPORTED_SAMPLE_RATES: &[u32] = &[44_100, 48_000, 88_200, 96_000];
pub const MAX_TEMPORAL_LOUDNESS_RECORDS: u64 = 4_096;
pub const MAX_TRUE_PEAK_WORK_ESTIMATE: u64 = 1_000_000_000;
const MAX_CONVERSION_CHUNK_FRAMES: usize = 9_600;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LoudnessStatus {
    Measured,
    TooShort,
    Silence,
}

impl LoudnessStatus {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Measured => "measured",
            Self::TooShort => "insufficient_duration",
            Self::Silence => "silence_or_below_gate",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TemporalLoudnessRow {
    /// WAV-local exclusive endpoint of the selected-relative output interval.
    pub end_frame: u64,
    pub momentary_lufs: Option<f64>,
    pub momentary_status: LoudnessStatus,
    pub short_term_lufs: Option<f64>,
    pub short_term_status: LoudnessStatus,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LoudnessResult {
    pub integrated_lufs: Option<f64>,
    pub integrated_status: LoudnessStatus,
    pub total_block_count: u64,
    /// The meter does not expose this count independently of its final gate.
    pub absolute_gate_pass_block_count: Option<u64>,
    pub relative_gate_lufs: Option<f64>,
    pub final_pass_block_count: Option<u64>,
    pub maximum_momentary_lufs: Option<f64>,
    pub maximum_momentary_end_frame: Option<u64>,
    pub momentary_measurement_count: u64,
    pub maximum_short_term_lufs: Option<f64>,
    pub maximum_short_term_end_frame: Option<u64>,
    pub short_term_measurement_count: u64,
    pub temporal_step_frames: Option<u64>,
    pub temporal_rows: Option<Vec<TemporalLoudnessRow>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TruePeakChannel {
    pub channel: usize,
    pub sample_peak: f64,
    pub sample_peak_dbfs: Option<f64>,
    pub true_peak: f64,
    pub true_peak_dbtp: Option<f64>,
    pub true_peak_minus_sample_peak_db: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TruePeakResult {
    pub oversampling_factor: u8,
    pub channels: Vec<TruePeakChannel>,
    pub maximum_true_peak: f64,
    pub maximum_true_peak_dbtp: Option<f64>,
    pub maximum_sample_peak: f64,
    pub maximum_sample_peak_dbfs: Option<f64>,
    pub maximum_true_peak_minus_sample_peak_db: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AnalysisResult {
    pub loudness: Option<LoudnessResult>,
    pub true_peak: Option<TruePeakResult>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AnalysisError {
    InvalidRange,
    InvalidSampleRate,
    UnsupportedSampleRate,
    InvalidChannelLayout,
    TooManyTemporalRecords { used: u64, limit: u64 },
    TooMuchTruePeakWork { used: u64, limit: u64 },
    ArithmeticOverflow,
    MeterFailure,
    NonFiniteResult,
}

impl core::fmt::Display for AnalysisError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for AnalysisError {}

pub fn estimate_true_peak_work(
    frames: u64,
    channels: usize,
    sample_rate: u32,
) -> Result<u64, AnalysisError> {
    oversampling_factor(sample_rate)?;
    let frames = frames
        .checked_mul(channels as u64)
        .ok_or(AnalysisError::ArithmeticOverflow)?;
    frames
        .checked_mul(u64::from(oversampling_factor(sample_rate)?))
        .and_then(|work| work.checked_mul(12))
        .ok_or(AnalysisError::ArithmeticOverflow)
}

pub const fn oversampling_factor(sample_rate: u32) -> Result<u8, AnalysisError> {
    match sample_rate {
        44_100 | 48_000 => Ok(4),
        88_200 | 96_000 => Ok(2),
        _ => Err(AnalysisError::UnsupportedSampleRate),
    }
}

pub fn estimate_temporal_rows(
    range_frames: u64,
    sample_rate: u32,
    step_frames: Option<u64>,
) -> Result<u64, AnalysisError> {
    let Some(step) = step_frames else {
        return Ok(0);
    };
    let grid = u64::from(sample_rate)
        .checked_div(10)
        .filter(|grid| *grid > 0)
        .ok_or(AnalysisError::InvalidSampleRate)?;
    if step == 0 || step % grid != 0 {
        return Err(AnalysisError::InvalidRange);
    }
    let rows = range_frames / step;
    if rows > MAX_TEMPORAL_LOUDNESS_RECORDS {
        return Err(AnalysisError::TooManyTemporalRecords {
            used: rows,
            limit: MAX_TEMPORAL_LOUDNESS_RECORDS,
        });
    }
    Ok(rows)
}

/// Analyze the selected WAV-local half-open frame range. Range filter state
/// starts at zero; no samples before or after the selection are read.
pub fn analyze(
    audio: &AudioBuffer,
    range: Range<u64>,
    sample_rate: u32,
    request_loudness: bool,
    request_true_peak: bool,
    temporal_step_frames: Option<u64>,
) -> Result<AnalysisResult, AnalysisError> {
    if range.start > range.end || range.end > audio.frame_count() as u64 {
        return Err(AnalysisError::InvalidRange);
    }
    if !SUPPORTED_SAMPLE_RATES.contains(&sample_rate) {
        return Err(AnalysisError::UnsupportedSampleRate);
    }
    let channels = audio.channel_count();
    if channels == 0 || channels > 64 {
        return Err(AnalysisError::InvalidChannelLayout);
    }
    if request_loudness && !(channels == 1 || channels == 2) {
        return Err(AnalysisError::InvalidChannelLayout);
    }
    let frames = range.end - range.start;
    let rows = if request_loudness {
        estimate_temporal_rows(frames, sample_rate, temporal_step_frames)?
    } else {
        if temporal_step_frames.is_some() {
            return Err(AnalysisError::InvalidRange);
        }
        0
    };
    if request_true_peak {
        let work = estimate_true_peak_work(frames, channels, sample_rate)?;
        if work > MAX_TRUE_PEAK_WORK_ESTIMATE {
            return Err(AnalysisError::TooMuchTruePeakWork {
                used: work,
                limit: MAX_TRUE_PEAK_WORK_ESTIMATE,
            });
        }
    }
    if !request_loudness && !request_true_peak {
        return Ok(AnalysisResult {
            loudness: None,
            true_peak: None,
        });
    }

    let mut mode = Mode::empty();
    if request_loudness {
        mode |= Mode::I | Mode::S;
    }
    if request_true_peak {
        mode |= Mode::TRUE_PEAK | Mode::SAMPLE_PEAK;
    }
    let mut meter = EbuR128::new(channels as u32, sample_rate, mode)
        .map_err(|_| AnalysisError::MeterFailure)?;
    let grid_frames = usize::try_from(u64::from(sample_rate) / 10)
        .map_err(|_| AnalysisError::ArithmeticOverflow)?;
    let chunk_frames = grid_frames.clamp(1, MAX_CONVERSION_CHUNK_FRAMES);
    let mut converted: Vec<Vec<f64>> = (0..channels)
        .map(|_| Vec::with_capacity(chunk_frames))
        .collect();
    let mut consumed = 0u64;
    let mut m_values: Vec<(u64, Option<f64>, LoudnessStatus)> = Vec::new();
    let mut s_values: Vec<(u64, Option<f64>, LoudnessStatus)> = Vec::new();
    while consumed < frames {
        let chunk = (frames - consumed).min(chunk_frames as u64) as usize;
        let start = usize::try_from(range.start + consumed)
            .map_err(|_| AnalysisError::ArithmeticOverflow)?;
        let end = start
            .checked_add(chunk)
            .ok_or(AnalysisError::ArithmeticOverflow)?;
        for (channel, target) in converted.iter_mut().enumerate() {
            let source = audio
                .channel(channel)
                .ok_or(AnalysisError::InvalidChannelLayout)?;
            target.clear();
            target.extend(source[start..end].iter().map(|sample| sample.to_f64()));
        }
        let planar: Vec<&[f64]> = converted.iter().map(Vec::as_slice).collect();
        meter
            .add_frames_planar_f64(&planar)
            .map_err(|_| AnalysisError::MeterFailure)?;
        consumed += chunk as u64;
        if request_loudness && consumed % u64::from(sample_rate).div_ceil(10) == 0 {
            let endpoint = range
                .start
                .checked_add(consumed)
                .ok_or(AnalysisError::ArithmeticOverflow)?;
            if consumed >= grid_frames as u64 * 4 {
                let value = meter
                    .loudness_momentary()
                    .map_err(|_| AnalysisError::MeterFailure)?;
                m_values.push((endpoint, finite_loudness(value), status_for(value)));
            }
            if consumed >= grid_frames as u64 * 30 {
                let value = meter
                    .loudness_shortterm()
                    .map_err(|_| AnalysisError::MeterFailure)?;
                s_values.push((endpoint, finite_loudness(value), status_for(value)));
            }
        }
    }

    let loudness = if request_loudness {
        let total_block_count = if frames < grid_frames as u64 * 4 {
            0
        } else {
            1 + (frames - grid_frames as u64 * 4) / grid_frames as u64
        };
        let raw_integrated = meter
            .loudness_global()
            .map_err(|_| AnalysisError::MeterFailure)?;
        let integrated_status = if total_block_count == 0 {
            LoudnessStatus::TooShort
        } else if raw_integrated.is_finite() {
            LoudnessStatus::Measured
        } else {
            LoudnessStatus::Silence
        };
        let gating = meter.gating_block_count_and_energy();
        let final_pass_block_count = gating.map(|(count, _)| count);
        let raw_relative_gate = meter
            .relative_threshold()
            .map_err(|_| AnalysisError::MeterFailure)?;
        let relative_gate_lufs = final_pass_block_count
            .filter(|_| total_block_count > 0)
            .and_then(|_| finite_loudness(raw_relative_gate));
        let maximum_momentary = select_max(&m_values);
        let maximum_short_term = select_max(&s_values);
        let temporal_rows = temporal_step_frames.map(|step| {
            let mut output = Vec::with_capacity(rows as usize);
            let mut end = step;
            while end <= frames {
                let absolute_end = range.start.saturating_add(end);
                let m = m_values.iter().rev().find(|(at, _, _)| *at <= absolute_end);
                let s = s_values.iter().rev().find(|(at, _, _)| *at <= absolute_end);
                output.push(TemporalLoudnessRow {
                    end_frame: absolute_end,
                    momentary_lufs: m.and_then(|(_, value, _)| *value),
                    momentary_status: m.map_or(LoudnessStatus::TooShort, |(_, _, status)| *status),
                    short_term_lufs: s.and_then(|(_, value, _)| *value),
                    short_term_status: s.map_or(LoudnessStatus::TooShort, |(_, _, status)| *status),
                });
                end = end.saturating_add(step);
                if end == u64::MAX {
                    break;
                }
            }
            output
        });
        Some(LoudnessResult {
            integrated_lufs: finite_loudness(raw_integrated),
            integrated_status,
            total_block_count,
            absolute_gate_pass_block_count: None,
            relative_gate_lufs,
            final_pass_block_count,
            maximum_momentary_lufs: maximum_momentary.map(|(_, value, _)| value),
            maximum_momentary_end_frame: maximum_momentary.map(|(frame, _, _)| frame),
            momentary_measurement_count: m_values.len() as u64,
            maximum_short_term_lufs: maximum_short_term.map(|(_, value, _)| value),
            maximum_short_term_end_frame: maximum_short_term.map(|(frame, _, _)| frame),
            short_term_measurement_count: s_values.len() as u64,
            temporal_step_frames,
            temporal_rows,
        })
    } else {
        None
    };

    let true_peak = if request_true_peak {
        let mut results = Vec::with_capacity(channels);
        for channel in 0..channels {
            let samples = audio
                .channel(channel)
                .ok_or(AnalysisError::InvalidChannelLayout)?;
            let selected = &samples[range.start as usize..range.end as usize];
            let sample_peak = selected
                .iter()
                .map(|sample| f64::from(sample.raw().unsigned_abs()) / Q28_SCALE as f64)
                .fold(0.0, f64::max);
            let interpolated = meter
                .true_peak(channel as u32)
                .map_err(|_| AnalysisError::MeterFailure)?;
            let true_peak = interpolated.max(sample_peak);
            if !sample_peak.is_finite() || !true_peak.is_finite() {
                return Err(AnalysisError::NonFiniteResult);
            }
            results.push(TruePeakChannel {
                channel,
                sample_peak,
                sample_peak_dbfs: amplitude_db(sample_peak),
                true_peak,
                true_peak_dbtp: amplitude_db(true_peak),
                true_peak_minus_sample_peak_db: if sample_peak > 0.0 && true_peak > 0.0 {
                    Some(20.0 * (true_peak / sample_peak).log10())
                } else {
                    None
                },
            });
        }
        let maximum_true_peak = results.iter().map(|c| c.true_peak).fold(0.0, f64::max);
        let maximum_sample_peak = results.iter().map(|c| c.sample_peak).fold(0.0, f64::max);
        Some(TruePeakResult {
            oversampling_factor: oversampling_factor(sample_rate)?,
            channels: results,
            maximum_true_peak,
            maximum_true_peak_dbtp: amplitude_db(maximum_true_peak),
            maximum_sample_peak,
            maximum_sample_peak_dbfs: amplitude_db(maximum_sample_peak),
            maximum_true_peak_minus_sample_peak_db: if maximum_sample_peak > 0.0 {
                Some(20.0 * (maximum_true_peak / maximum_sample_peak).log10())
            } else {
                None
            },
        })
    } else {
        None
    };
    Ok(AnalysisResult {
        loudness,
        true_peak,
    })
}

fn finite_loudness(value: f64) -> Option<f64> {
    value.is_finite().then_some(value)
}

fn status_for(value: f64) -> LoudnessStatus {
    if value.is_finite() {
        LoudnessStatus::Measured
    } else {
        LoudnessStatus::Silence
    }
}

fn amplitude_db(value: f64) -> Option<f64> {
    if value > 0.0 && value.is_finite() {
        Some(20.0 * value.log10())
    } else {
        None
    }
}

fn select_max(values: &[(u64, Option<f64>, LoudnessStatus)]) -> Option<(u64, f64, LoudnessStatus)> {
    let mut best = None;
    for &(frame, value, status) in values {
        let Some(value) = value else { continue };
        if best.is_none_or(|(_, current, _)| value > current) {
            best = Some((frame, value, status));
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;
    use functone_core::Sample;

    fn sine(rate: u32, seconds: f64, amplitude: f64, channels: usize) -> AudioBuffer {
        let frames = (f64::from(rate) * seconds) as usize;
        let mono: Vec<_> = (0..frames)
            .map(|i| {
                Sample::from_f64(
                    amplitude
                        * (2.0 * core::f64::consts::PI * 1_000.0 * i as f64 / f64::from(rate))
                            .sin(),
                )
                .unwrap()
            })
            .collect();
        AudioBuffer::from_channels((0..channels).map(|_| mono.clone()).collect()).unwrap()
    }

    #[test]
    fn known_sine_has_expected_momentary_and_gain_delta() {
        let rate = 48_000;
        let audio = sine(rate, 1.0, 0.1, 1);
        let result = analyze(&audio, 0..48_000, rate, true, false, None).unwrap();
        let measured = result.loudness.unwrap();
        assert_eq!(measured.total_block_count, 7);
        assert!(
            measured
                .integrated_lufs
                .is_some_and(|v| (-27.0..-19.0).contains(&v)),
            "{measured:?}"
        );
        assert!(measured.maximum_momentary_lufs.is_some());
        let stereo = sine(rate, 1.0, 0.1, 2);
        let stereo_result = analyze(&stereo, 0..48_000, rate, true, false, None)
            .unwrap()
            .loudness
            .unwrap()
            .integrated_lufs
            .unwrap();
        assert!((stereo_result - measured.integrated_lufs.unwrap() - 3.0103).abs() < 0.03);
    }

    #[test]
    fn exact_window_boundaries_and_temporal_step_do_not_change_summary() {
        let rate = 44_100;
        let exact = sine(rate, 3.0, 0.2, 1);
        let default = analyze(&exact, 0..132_300, rate, true, false, None)
            .unwrap()
            .loudness
            .unwrap();
        assert_eq!(default.total_block_count, 27);
        assert_eq!(default.momentary_measurement_count, 27);
        assert_eq!(default.short_term_measurement_count, 1);

        let stepped = analyze(&exact, 0..132_300, rate, true, false, Some(44_100))
            .unwrap()
            .loudness
            .unwrap();
        assert_eq!(default.integrated_lufs, stepped.integrated_lufs);
        assert_eq!(
            default.maximum_momentary_lufs,
            stepped.maximum_momentary_lufs
        );
        assert_eq!(
            default.maximum_short_term_lufs,
            stepped.maximum_short_term_lufs
        );
        assert_eq!(stepped.temporal_rows.unwrap().len(), 3);

        let too_short = analyze(&exact, 0..17_639, rate, true, false, None)
            .unwrap()
            .loudness
            .unwrap();
        assert_eq!(too_short.total_block_count, 0);
        assert_eq!(too_short.momentary_measurement_count, 0);
        assert_eq!(too_short.integrated_status, LoudnessStatus::TooShort);
    }

    #[test]
    fn short_silence_and_temporal_grid_are_distinguished() {
        let silence = AudioBuffer::silence(1, 48_000).unwrap();
        let result = analyze(&silence, 0..48_000, 48_000, true, true, Some(9_600)).unwrap();
        let loudness = result.loudness.unwrap();
        assert_eq!(loudness.integrated_status, LoudnessStatus::Silence);
        assert!(loudness.integrated_lufs.is_none());
        assert_eq!(loudness.temporal_rows.unwrap().len(), 5);
        let short = analyze(&silence, 0..19_199, 48_000, true, false, None).unwrap();
        assert_eq!(
            short.loudness.unwrap().integrated_status,
            LoudnessStatus::TooShort
        );
    }

    #[test]
    fn true_peak_preserves_sample_peak_and_handles_signed_minimum() {
        let audio = AudioBuffer::from_channels(vec![vec![Sample::MIN, Sample::MAX]]).unwrap();
        let result = analyze(&audio, 0..2, 48_000, false, true, None).unwrap();
        let peak = result.true_peak.unwrap();
        assert!(peak.maximum_true_peak >= peak.maximum_sample_peak);
        assert_eq!(peak.maximum_sample_peak, 8.0);
        assert_eq!(peak.oversampling_factor, 4);
    }

    #[test]
    fn polyphase_true_peak_detects_an_intersample_overshoot() {
        let audio = AudioBuffer::from_channels(vec![
            (0..48_000)
                .map(|frame| {
                    Sample::from_f64(
                        0.8 * (2.0 * core::f64::consts::PI * 997.0 * frame as f64 / 48_000.0).sin(),
                    )
                    .unwrap()
                })
                .collect(),
        ])
        .unwrap();
        let result = analyze(&audio, 0..48_000, 48_000, false, true, None)
            .unwrap()
            .true_peak
            .unwrap();
        assert!(result.maximum_true_peak >= result.maximum_sample_peak);
        assert!(result.maximum_true_peak > result.maximum_sample_peak);
    }

    #[test]
    fn true_peak_is_per_channel_and_range_local() {
        let rate = 48_000;
        let quiet = sine(rate, 1.0, 0.1, 1);
        let loud = sine(rate, 1.0, 0.7, 1);
        let mut left = quiet.channel(0).unwrap().to_vec();
        left.extend_from_slice(loud.channel(0).unwrap());
        let mut right = loud.channel(0).unwrap().to_vec();
        right.extend_from_slice(quiet.channel(0).unwrap());
        let stereo = AudioBuffer::from_channels(vec![left, right]).unwrap();

        let whole = analyze(&stereo, 0..96_000, rate, false, true, None)
            .unwrap()
            .true_peak
            .unwrap();
        assert!((whole.channels[1].true_peak - whole.channels[0].true_peak).abs() < 0.001);

        let first = analyze(&stereo, 0..48_000, rate, false, true, None)
            .unwrap()
            .true_peak
            .unwrap();
        let second = analyze(&stereo, 48_000..96_000, rate, false, true, None)
            .unwrap()
            .true_peak
            .unwrap();
        assert!(first.channels[1].true_peak > first.channels[0].true_peak);
        assert!(second.channels[0].true_peak > second.channels[1].true_peak);
    }

    #[test]
    fn range_scope_rate_and_temporal_resource_are_validated() {
        let audio = AudioBuffer::silence(1, 48_000).unwrap();
        assert_eq!(
            analyze(&audio, 0..48_001, 48_000, true, false, None).unwrap_err(),
            AnalysisError::InvalidRange
        );
        assert_eq!(
            oversampling_factor(32_000),
            Err(AnalysisError::UnsupportedSampleRate)
        );
        assert!(matches!(
            estimate_temporal_rows(1_000_000_000, 48_000, Some(4_800)),
            Err(AnalysisError::TooManyTemporalRecords { .. })
        ));
        let surround = AudioBuffer::silence(3, 1).unwrap();
        assert_eq!(
            analyze(&surround, 0..1, 48_000, true, false, None).unwrap_err(),
            AnalysisError::InvalidChannelLayout
        );
    }

    #[test]
    fn supported_rates_match_meter_oversampling_contract() {
        assert_eq!(oversampling_factor(44_100), Ok(4));
        assert_eq!(oversampling_factor(48_000), Ok(4));
        assert_eq!(oversampling_factor(88_200), Ok(2));
        assert_eq!(oversampling_factor(96_000), Ok(2));
    }
}
