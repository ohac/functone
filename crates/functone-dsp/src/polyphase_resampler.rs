//! High-quality varispeed windowed-sinc polyphase resampler effect.
//!
//! Shares the same varispeed semantics as [`crate::resampler`] (output frame
//! `n` samples input position `p = n * ratio`, output length is
//! `floor(input.frame_count() / ratio).max(1)` for non-empty input or `0` for
//! empty input), while replacing linear interpolation with a band-limited
//! windowed-sinc polyphase filter bank to suppress aliasing.
//!
//! # Filter specification
//!
//! Matches [`crate::distortion`]'s oversampling sinc kernel specification:
//! - **Window**: 4-term Blackman-Harris (`-92 dB` sidelobes).
//! - **Zero crossings**: `24` zero crossings on each side of the sinc main lobe.
//! - **Normalized cutoff** (relative to the input sample rate):
//!   - `0.46` when `ratio <= 1.0` (standard passband up to `0.46 * sample_rate`).
//!   - `0.46 / ratio` when `ratio > 1.0`, scaling the anti-aliasing cutoff down
//!     below `sample_rate / (2 * ratio)` (and scaling filter support width
//!     proportionally to `24 * ratio` input samples per side) so harmonics above
//!     the post-resampling Nyquist are attenuated before decimation.
//! - **Polyphase table**: `256` sub-phases with linear sub-phase interpolation
//!   for `half_support <= 1024`, falling back to direct windowed-sinc evaluation
//!   for extreme `ratio` values so memory stays bounded.

use functone_core::{AudioBuffer, Sample};

/// Half-width in sinc zero crossings (matches `Distortion`).
const SINC_HALF_CROSSINGS: usize = 24;
/// Base normalized low-pass cutoff as a fraction of the input sample rate (matches `Distortion`).
const SINC_CUTOFF_RATIO: f64 = 0.46;
/// Number of polyphase filter phases covering `[0.0, 1.0]`.
const POLYPHASE_PHASES: usize = 256;
/// Maximum filter half-support (in input samples) for precomputing the 256-phase table.
/// Above this (~42.6× speedup), the identical sinc kernel is evaluated directly per output frame.
const MAX_TABLE_HALF_SUPPORT: usize = 1_024;

/// Parameters for a high-quality windowed-sinc polyphase varispeed resampler.
///
/// Sample rate follows the caller's buffer context, matching
/// [`crate::ResamplerSpec`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PolyphaseResamplerSpec {
    /// Playback-speed multiplier (finite and strictly positive, `> 0.0`).
    /// `ratio > 1.0` plays faster, shorter, and higher in pitch (with
    /// anti-aliasing cutoff scaled by `1 / ratio`); `ratio < 1.0` plays slower,
    /// longer, and lower in pitch.
    pub ratio: f64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PolyphaseResamplerError {
    InvalidRatio,
    NonFinite,
    Allocation,
}

impl core::fmt::Display for PolyphaseResamplerError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for PolyphaseResamplerError {}

fn sinc(x: f64) -> f64 {
    if x == 0.0 {
        1.0
    } else {
        let px = core::f64::consts::PI * x;
        px.sin() / px
    }
}

/// 4-term Blackman-Harris window for normalized coordinate `u` in `[0.0, 1.0]`.
fn blackman_harris(u: f64) -> f64 {
    let t = core::f64::consts::TAU * u;
    0.35875 - 0.48829 * t.cos() + 0.14128 * (2.0 * t).cos() - 0.01168 * (3.0 * t).cos()
}

struct PolyphaseBank {
    half_support: usize,
    taps_per_phase: usize,
    /// Flattened `(POLYPHASE_PHASES + 1) * taps_per_phase` table.
    phases: Vec<f64>,
}

impl PolyphaseBank {
    fn build(half_support: usize, cutoff: f64) -> Result<Self, PolyphaseResamplerError> {
        let taps_per_phase = half_support
            .checked_mul(2)
            .and_then(|v| v.checked_add(2))
            .ok_or(PolyphaseResamplerError::Allocation)?;
        let phase_count = POLYPHASE_PHASES + 1;
        let total = phase_count
            .checked_mul(taps_per_phase)
            .ok_or(PolyphaseResamplerError::Allocation)?;

        let mut phases = Vec::new();
        phases
            .try_reserve_exact(total)
            .map_err(|_| PolyphaseResamplerError::Allocation)?;

        let half_f = half_support as f64;
        let span_f = 2.0 * half_f;
        let phases_f = POLYPHASE_PHASES as f64;

        for p in 0..phase_count {
            let frac = p as f64 / phases_f;
            let start = phases.len();
            let mut sum = 0.0_f64;
            for m in 0..taps_per_phase {
                let rel = (m as f64 - half_f) - frac;
                let u = (rel + half_f) / span_f;
                let h = if (0.0..=1.0).contains(&u) {
                    let w = blackman_harris(u);
                    2.0 * cutoff * sinc(2.0 * cutoff * rel) * w
                } else {
                    0.0
                };
                phases.push(h);
                sum += h;
            }
            if sum == 0.0 || !sum.is_finite() {
                return Err(PolyphaseResamplerError::NonFinite);
            }
            for h in &mut phases[start..] {
                *h /= sum;
            }
        }

        Ok(Self {
            half_support,
            taps_per_phase,
            phases,
        })
    }

    fn sample(&self, source: &[Sample], position: f64) -> f64 {
        let left_f = position.floor();
        let frac = (position - left_f).clamp(0.0, 1.0);
        let phase_pos = frac * POLYPHASE_PHASES as f64;
        let p0 = (phase_pos.floor() as usize).min(POLYPHASE_PHASES - 1);
        let alpha = phase_pos - p0 as f64;

        let base_idx = left_f as isize - self.half_support as isize;
        let src_len = source.len() as isize;
        let taps = self.taps_per_phase;

        let sub0 = &self.phases[p0 * taps..(p0 + 1) * taps];
        let mut acc0 = 0.0_f64;

        if alpha == 0.0 {
            for (m, &coeff) in sub0.iter().enumerate() {
                let idx = base_idx + m as isize;
                if idx >= 0 && idx < src_len {
                    acc0 += source[idx as usize].to_f64() * coeff;
                }
            }
            acc0
        } else {
            let sub1 = &self.phases[(p0 + 1) * taps..(p0 + 2) * taps];
            let mut acc1 = 0.0_f64;
            for m in 0..taps {
                let idx = base_idx + m as isize;
                if idx >= 0 && idx < src_len {
                    let s = source[idx as usize].to_f64();
                    acc0 += s * sub0[m];
                    acc1 += s * sub1[m];
                }
            }
            acc0 + (acc1 - acc0) * alpha
        }
    }
}

/// Direct windowed-sinc evaluation used when `half_support > MAX_TABLE_HALF_SUPPORT`
/// (extreme speedup ratios) to avoid large polyphase table allocations.
fn direct_sinc_sample(source: &[Sample], position: f64, half_support_f: f64, cutoff: f64) -> f64 {
    let span_f = 2.0 * half_support_f;
    let first_f = (position - half_support_f).ceil();
    let last_f = (position + half_support_f).floor();
    let start = first_f.max(0.0) as usize;
    let end = (last_f.min((source.len() - 1) as f64)) as usize;
    if start > end || start >= source.len() {
        return 0.0;
    }

    // Approximate DC normalization across the full kernel support (since kernel is symmetric).
    let mut acc = 0.0_f64;
    for (idx, &sample) in source[start..=end].iter().enumerate() {
        let rel = (start + idx) as f64 - position;
        let u = (rel + half_support_f) / span_f;
        if (0.0..=1.0).contains(&u) {
            let w = blackman_harris(u);
            let h = 2.0 * cutoff * sinc(2.0 * cutoff * rel) * w;
            acc += sample.to_f64() * h;
        }
    }
    acc
}

/// Resamples every channel independently at speed multiplier `spec.ratio` using
/// a band-limited windowed-sinc polyphase filter bank.
///
/// Output length is `0` for empty input and
/// `floor(input.frame_count() / spec.ratio).max(1)` for non-empty input,
/// matching [`crate::resampler`]. Floating-point sinc filtering and polyphase
/// interpolation classify this operation as `Pure`. Each output sample is
/// quantized once to signed Q4.28 using ties-to-even rounding and saturation.
pub fn polyphase_resampler(
    input: &AudioBuffer,
    spec: PolyphaseResamplerSpec,
) -> Result<AudioBuffer, PolyphaseResamplerError> {
    if !spec.ratio.is_finite() || spec.ratio <= 0.0 {
        return Err(PolyphaseResamplerError::InvalidRatio);
    }

    let channel_count = input.channel_count();
    let input_frames = input.frame_count();
    if input_frames == 0 {
        return AudioBuffer::silence(channel_count, 0)
            .map_err(|_| PolyphaseResamplerError::Allocation);
    }

    let out_frames_f = (input_frames as f64 / spec.ratio).floor();
    if !out_frames_f.is_finite() || out_frames_f > usize::MAX as f64 {
        return Err(PolyphaseResamplerError::Allocation);
    }
    let out_frames = (out_frames_f as usize).max(1);

    let (cutoff, half_support_f) = if spec.ratio > 1.0 {
        (
            SINC_CUTOFF_RATIO / spec.ratio,
            (SINC_HALF_CROSSINGS as f64 * spec.ratio).ceil(),
        )
    } else {
        (SINC_CUTOFF_RATIO, SINC_HALF_CROSSINGS as f64)
    };
    if !cutoff.is_finite() || !half_support_f.is_finite() {
        return Err(PolyphaseResamplerError::NonFinite);
    }

    let bank = if half_support_f <= MAX_TABLE_HALF_SUPPORT as f64 {
        Some(PolyphaseBank::build(half_support_f as usize, cutoff)?)
    } else {
        None
    };

    let mut channels = Vec::new();
    channels
        .try_reserve_exact(channel_count)
        .map_err(|_| PolyphaseResamplerError::Allocation)?;

    for channel_index in 0..channel_count {
        let source = input
            .channel(channel_index)
            .ok_or(PolyphaseResamplerError::Allocation)?;

        // Exact silence fast path.
        if source.iter().all(|&s| s == Sample::SILENCE) {
            let mut silent = Vec::new();
            silent
                .try_reserve_exact(out_frames)
                .map_err(|_| PolyphaseResamplerError::Allocation)?;
            silent.resize(out_frames, Sample::SILENCE);
            channels.push(silent);
            continue;
        }

        let mut out_channel = Vec::new();
        out_channel
            .try_reserve_exact(out_frames)
            .map_err(|_| PolyphaseResamplerError::Allocation)?;

        for n in 0..out_frames {
            let p = n as f64 * spec.ratio;
            if !p.is_finite() || p < 0.0 {
                return Err(PolyphaseResamplerError::NonFinite);
            }
            let value = match &bank {
                Some(b) => b.sample(source, p),
                None => direct_sinc_sample(source, p, half_support_f, cutoff),
            };
            if !value.is_finite() {
                return Err(PolyphaseResamplerError::NonFinite);
            }
            let sample = Sample::from_f64(value).ok_or(PolyphaseResamplerError::NonFinite)?;
            out_channel.push(sample);
        }

        channels.push(out_channel);
    }

    AudioBuffer::from_channels(channels).map_err(|_| PolyphaseResamplerError::Allocation)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{AnalysisWindow, Measurement, level_statistics, spectrum};
    use crate::{
        AudioGraph, AudioOp, GraphError, MemoryRenderCache, Reproducibility, ResamplerSpec,
        SineSpec, resampler, sine,
    };
    use functone_core::{FrameCount, FramePosition, FrameRange, PositionedAudio, SampleRate};
    use std::sync::Arc;

    fn sample_rate() -> SampleRate {
        SampleRate::new(48_000).unwrap()
    }

    fn rms_linear(audio: &PositionedAudio, range: FrameRange) -> f64 {
        let stats = level_statistics(audio, Some(range)).unwrap();
        match stats.channels[0].rms_linear {
            Measurement::Finite(value) => value,
            other => panic!("expected finite RMS, got {other:?}"),
        }
    }

    #[test]
    fn suppresses_aliasing_of_18khz_sine_at_ratio_2_compared_to_linear_resampler() {
        let rate = sample_rate();
        // 18 kHz at 48 kHz sped up by 2.0 => 36 kHz, which aliases to 48 - 36 = 12 kHz
        // in the non-band-limited linear resampler, but is rejected by the sinc anti-aliasing filter.
        let input = sine(SineSpec {
            frequency_hz: 18_000.0,
            amplitude: Sample::from_f64(0.9).unwrap(),
            frames: FrameCount::new(40_000),
            sample_rate: rate,
            phase_cycles: 0.0,
        })
        .unwrap();

        let linear = resampler(&input, ResamplerSpec { ratio: 2.0 }).unwrap();
        let poly = polyphase_resampler(&input, PolyphaseResamplerSpec { ratio: 2.0 }).unwrap();
        assert_eq!(poly.frame_count(), linear.frame_count());

        let fft_size = 16_384;
        let range = FrameRange::new(
            FramePosition::new(1_024),
            FramePosition::new(1_024 + fft_size as i64),
        )
        .unwrap();
        let bin_hz = rate.get() as f64 / fft_size as f64;
        let alias_hz = 12_000.0;
        let alias_bin = (alias_hz / bin_hz).round() as usize;

        let linear_spec = spectrum(
            &PositionedAudio::new(FramePosition::new(0), linear).unwrap(),
            rate,
            0,
            Some(range),
            fft_size,
            AnalysisWindow::PeriodicHann,
        )
        .unwrap();
        let poly_spec = spectrum(
            &PositionedAudio::new(FramePosition::new(0), poly).unwrap(),
            rate,
            0,
            Some(range),
            fft_size,
            AnalysisWindow::PeriodicHann,
        )
        .unwrap();

        let linear_alias_peak = linear_spec.magnitudes[alias_bin - 8..=alias_bin + 8]
            .iter()
            .copied()
            .fold(0.0_f64, f64::max);
        let poly_alias_peak = poly_spec.magnitudes[alias_bin - 8..=alias_bin + 8]
            .iter()
            .copied()
            .fold(0.0_f64, f64::max);

        assert!(
            linear_alias_peak > 0.5,
            "expected strong alias in linear resampler, got {linear_alias_peak}"
        );
        assert!(
            poly_alias_peak < linear_alias_peak * 1e-3,
            "expected polyphase resampler to suppress 18kHz->12kHz alias by >60dB: poly={poly_alias_peak}, linear={linear_alias_peak}"
        );
    }

    #[test]
    fn ratio_half_shifts_440hz_sine_to_220hz_preserving_amplitude() {
        let rate = sample_rate();
        let input = sine(SineSpec {
            frequency_hz: 440.0,
            amplitude: Sample::from_f64(0.8).unwrap(),
            frames: FrameCount::new(12_000),
            sample_rate: rate,
            phase_cycles: 0.0,
        })
        .unwrap();

        let out = polyphase_resampler(&input, PolyphaseResamplerSpec { ratio: 0.5 }).unwrap();
        assert_eq!(out.frame_count(), 24_000);

        let fft_size = 16_384;
        let bin_hz = rate.get() as f64 / fft_size as f64;
        let out_audio = PositionedAudio::new(FramePosition::new(0), out).unwrap();
        let range = FrameRange::new(
            FramePosition::new(4_096),
            FramePosition::new(4_096 + fft_size as i64),
        )
        .unwrap();
        let spec_data = spectrum(
            &out_audio,
            rate,
            0,
            Some(range),
            fft_size,
            AnalysisWindow::PeriodicHann,
        )
        .unwrap();

        let (peak_bin, _) = spec_data
            .magnitudes
            .iter()
            .enumerate()
            .skip(1)
            .max_by(|a, b| a.1.total_cmp(b.1))
            .unwrap();
        let peak_hz = peak_bin as f64 * bin_hz;
        assert!(
            (peak_hz - 220.0).abs() <= bin_hz * 1.5,
            "expected fundamental near 220 Hz, got {peak_hz} Hz"
        );

        let in_rms = rms_linear(
            &PositionedAudio::new(FramePosition::new(0), input).unwrap(),
            FrameRange::new(FramePosition::new(1_000), FramePosition::new(11_000)).unwrap(),
        );
        let out_rms = rms_linear(&out_audio, range);
        assert!(
            (out_rms - in_rms).abs() / in_rms < 0.01,
            "expected preserved amplitude: in_rms={in_rms}, out_rms={out_rms}"
        );
    }

    #[test]
    fn frame_count_matches_resampler_silence_stays_silent_and_channels_are_independent() {
        for frames in [0_usize, 1, 3, 100, 1_000] {
            let silent = AudioBuffer::silence(2, frames).unwrap();
            for ratio in [0.37, 0.5, 1.0, 1.5, 2.0, 100.0] {
                let lin = resampler(&silent, ResamplerSpec { ratio }).unwrap();
                let poly = polyphase_resampler(&silent, PolyphaseResamplerSpec { ratio }).unwrap();
                assert_eq!(poly.channel_count(), lin.channel_count());
                assert_eq!(poly.frame_count(), lin.frame_count());
                assert_eq!(poly, lin);
            }
        }

        // Non-silent extreme ratio fallback path (ratio = 100.0 > 42.6) stays finite and matches length.
        let tone = sine(SineSpec {
            frequency_hz: 100.0,
            amplitude: Sample::from_f64(0.7).unwrap(),
            frames: FrameCount::new(2_000),
            sample_rate: sample_rate(),
            phase_cycles: 0.0,
        })
        .unwrap();
        let extreme = polyphase_resampler(&tone, PolyphaseResamplerSpec { ratio: 100.0 }).unwrap();
        assert_eq!(extreme.frame_count(), 20);

        // Multichannel independence.
        let stereo = AudioBuffer::from_channels(vec![
            tone.channel(0).unwrap().to_vec(),
            vec![Sample::SILENCE; 2_000],
        ])
        .unwrap();
        let spec = PolyphaseResamplerSpec { ratio: 0.75 };
        let stereo_out = polyphase_resampler(&stereo, spec).unwrap();
        let mono_out = polyphase_resampler(&tone, spec).unwrap();
        assert_eq!(stereo_out.channel(0).unwrap(), mono_out.channel(0).unwrap());
        assert!(
            stereo_out
                .channel(1)
                .unwrap()
                .iter()
                .all(|&s| s == Sample::SILENCE)
        );
    }

    #[test]
    fn rejects_invalid_ratio() {
        let input = AudioBuffer::from_channels(vec![vec![Sample::ONE; 32]]).unwrap();
        let empty = AudioBuffer::silence(1, 0).unwrap();

        for bad_ratio in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -2.0, -1e-9, 0.0] {
            let spec = PolyphaseResamplerSpec { ratio: bad_ratio };
            assert_eq!(
                polyphase_resampler(&input, spec),
                Err(PolyphaseResamplerError::InvalidRatio)
            );
            assert_eq!(
                polyphase_resampler(&empty, spec),
                Err(PolyphaseResamplerError::InvalidRatio)
            );
        }
    }

    #[test]
    fn graph_node_preserves_position_is_pure_and_caches_by_ratio() {
        let rate = sample_rate();
        let tone = sine(SineSpec {
            frequency_hz: 440.0,
            amplitude: Sample::from_f64(0.6).unwrap(),
            frames: FrameCount::new(512),
            sample_rate: rate,
            phase_cycles: 0.0,
        })
        .unwrap();
        let source = Arc::new(PositionedAudio::new(FramePosition::new(-14), tone).unwrap());
        let spec = PolyphaseResamplerSpec { ratio: 0.5 };

        let mut graph = AudioGraph::default();
        assert_eq!(
            graph.add_node(2, AudioOp::PolyphaseResampler(spec), 0, 1),
            Err(GraphError::InvalidPort)
        );
        assert_eq!(
            graph.add_node(2, AudioOp::PolyphaseResampler(spec), 2, 1),
            Err(GraphError::InvalidPort)
        );
        graph
            .add_node(1, AudioOp::Source(source.clone()), 0, 1)
            .unwrap();
        graph
            .add_node(2, AudioOp::PolyphaseResampler(spec), 1, 1)
            .unwrap();
        graph.connect(1, 0, 2, 0).unwrap();

        assert_eq!(
            graph.intrinsic_reproducibility(2),
            Ok(Reproducibility::Pure)
        );
        assert_eq!(
            graph.effective_reproducibility((2, 0)),
            Ok(Reproducibility::Pure)
        );

        let uncached = graph.render((2, 0)).unwrap();
        assert_eq!(uncached.start(), FramePosition::new(-14));
        assert_eq!(
            uncached.buffer(),
            &polyphase_resampler(source.buffer(), spec).unwrap()
        );

        let mut cache = MemoryRenderCache::default();
        let cached = graph
            .render_cached((2, 0), rate, "native-v1", &mut cache)
            .unwrap();
        assert_eq!(*cached, *uncached);
        let again = graph
            .render_cached((2, 0), rate, "native-v1", &mut cache)
            .unwrap();
        assert_eq!(*again, *cached);
        assert_eq!(cache.stats().hits, 2);
        assert_eq!(cache.stats().renders, 2);

        let before_env = cache.stats().renders;
        graph
            .render_cached((2, 0), rate, "native-v2", &mut cache)
            .unwrap();
        assert_eq!(cache.stats().renders, before_env + 1);

        let mut g_changed = AudioGraph::default();
        g_changed
            .add_node(1, AudioOp::Source(source.clone()), 0, 1)
            .unwrap();
        g_changed
            .add_node(
                2,
                AudioOp::PolyphaseResampler(PolyphaseResamplerSpec { ratio: 1.5 }),
                1,
                1,
            )
            .unwrap();
        g_changed.connect(1, 0, 2, 0).unwrap();
        let before_ratio = cache.stats().renders;
        let rendered = g_changed
            .render_cached((2, 0), rate, "native-v1", &mut cache)
            .unwrap();
        assert_eq!(cache.stats().renders, before_ratio + 1);
        assert_ne!(*rendered, *cached);

        let mut bad_graph = AudioGraph::default();
        bad_graph
            .add_node(1, AudioOp::Source(source), 0, 1)
            .unwrap();
        bad_graph
            .add_node(
                2,
                AudioOp::PolyphaseResampler(PolyphaseResamplerSpec { ratio: 0.0 }),
                1,
                1,
            )
            .unwrap();
        bad_graph.connect(1, 0, 2, 0).unwrap();
        assert_eq!(bad_graph.render((2, 0)), Err(GraphError::RenderFailure));
    }
}
