//! Offline phase-vocoder pitch-shift effect.
//!
//! Processing is performed in two stages:
//! 1. An STFT phase vocoder (periodic Hann window, fixed hop of `window_frames / 4`,
//!    classical expected-phase-advance deviation accumulation, linear magnitude
//!    interpolation) time-scales the signal at rate `1 / ratio` (producing a
//!    duration-scaled intermediate buffer of length `≈ input_frames * ratio` at
//!    the original pitch).
//! 2. [`crate::resampler`] is applied with `ratio` to restore the original
//!    duration while shifting pitch by `ratio`.
//!
//! # Known limitations
//!
//! As a classical frame-based phase vocoder without transient detection or phase
//! locking, sharp attacks and percussive transients exhibit characteristic
//! phase-vocoder smearing (softened transient response). In addition, stage 2
//! reuses [`crate::resampler`], which performs simple linear interpolation
//! without an anti-aliasing low-pass filter.

use crate::{ResamplerError, ResamplerSpec, resampler};
use functone_core::{AudioBuffer, Sample};
use rustfft::{FftPlanner, num_complex::Complex};

/// Parameters for a two-stage phase-vocoder pitch shifter.
///
/// `ratio > 1.0` shifts pitch upward and `ratio < 1.0` shifts pitch downward,
/// matching [`ResamplerSpec::ratio`]. The internal STFT uses a periodic Hann
/// window of length `window_frames` and a fixed hop size of `window_frames / 4`.
/// Output length always matches `input.frame_count()`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PitchShiftSpec {
    /// Pitch multiplier (finite and strictly positive, `> 0.0`).
    pub ratio: f64,
    /// STFT window length in frames (power of two, `>= 256`).
    pub window_frames: usize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PitchShiftError {
    InvalidRatio,
    InvalidWindowFrames,
    NonFinite,
    Allocation,
}

impl core::fmt::Display for PitchShiftError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for PitchShiftError {}

fn alloc_f64(len: usize) -> Result<Vec<f64>, PitchShiftError> {
    let mut buf = Vec::new();
    buf.try_reserve_exact(len)
        .map_err(|_| PitchShiftError::Allocation)?;
    buf.resize(len, 0.0);
    Ok(buf)
}

fn alloc_complex(len: usize) -> Result<Vec<Complex<f64>>, PitchShiftError> {
    let mut buf = Vec::new();
    buf.try_reserve_exact(len)
        .map_err(|_| PitchShiftError::Allocation)?;
    buf.resize(len, Complex::new(0.0, 0.0));
    Ok(buf)
}

fn wrap_pi(angle: f64) -> f64 {
    (angle + core::f64::consts::PI).rem_euclid(core::f64::consts::TAU) - core::f64::consts::PI
}

/// Shifts pitch on every channel independently by `spec.ratio` while preserving
/// the exact input frame count.
///
/// Stage 1 runs an offline STFT phase vocoder (periodic Hann window, hop
/// `window_frames / 4`) to stretch duration by `spec.ratio` (time-advance rate
/// `1 / spec.ratio`) without changing pitch. Stage 2 applies [`crate::resampler`]
/// at `spec.ratio` to bring duration back to `input.frame_count()`, shifting
/// pitch by `spec.ratio`, followed by exact length trimming or zero-padding.
///
/// Floating-point STFT analysis/synthesis and linear resampling classify this
/// operation as `Pure`. Note that sharp transients are softened by classical
/// phase-vocoder smearing.
pub fn pitch_shift(
    input: &AudioBuffer,
    spec: PitchShiftSpec,
) -> Result<AudioBuffer, PitchShiftError> {
    if !spec.ratio.is_finite() || spec.ratio <= 0.0 {
        return Err(PitchShiftError::InvalidRatio);
    }
    if spec.window_frames < 256 || !spec.window_frames.is_power_of_two() {
        return Err(PitchShiftError::InvalidWindowFrames);
    }

    let channel_count = input.channel_count();
    let input_frames = input.frame_count();
    if input_frames == 0 {
        return AudioBuffer::silence(channel_count, 0).map_err(|_| PitchShiftError::Allocation);
    }

    let n = spec.window_frames;
    let hop = n / 4;
    let pad_left = n / 2;
    let bins = n / 2 + 1;

    // Target intermediate length for stage 1 so stage 2 (resampler at `ratio`) restores `input_frames`.
    let stretched_f = (input_frames as f64 * spec.ratio).ceil();
    if !stretched_f.is_finite() || stretched_f > usize::MAX as f64 {
        return Err(PitchShiftError::Allocation);
    }
    let mut stretched_frames = (stretched_f as usize).max(1);
    if ((stretched_frames as f64) / spec.ratio).floor() < input_frames as f64 {
        let extra = spec.ratio.ceil();
        if !extra.is_finite() || extra > usize::MAX as f64 {
            return Err(PitchShiftError::Allocation);
        }
        stretched_frames = stretched_frames
            .checked_add(extra as usize)
            .ok_or(PitchShiftError::Allocation)?;
    }

    // Periodic Hann window: satisfies exact WOLA (sum of w^2 = 1.5 at hop = N/4).
    let mut window = alloc_f64(n)?;
    let n_f = n as f64;
    for (i, w) in window.iter_mut().enumerate() {
        *w = 0.5 * (1.0 - (core::f64::consts::TAU * i as f64 / n_f).cos());
    }

    let mut expected_advance = alloc_f64(bins)?;
    let hop_over_n = core::f64::consts::TAU * hop as f64 / n_f;
    for (b, adv) in expected_advance.iter_mut().enumerate() {
        *adv = hop_over_n * b as f64;
    }

    let num_analysis = pad_left
        .checked_add(input_frames)
        .ok_or(PitchShiftError::Allocation)?
        .div_ceil(hop)
        .max(2);
    let padded_len = (num_analysis - 1)
        .checked_mul(hop)
        .and_then(|v| v.checked_add(n))
        .ok_or(PitchShiftError::Allocation)?;

    let num_synth = stretched_frames
        .div_ceil(hop)
        .checked_add(2)
        .ok_or(PitchShiftError::Allocation)?;
    let synth_len = (num_synth - 1)
        .checked_mul(hop)
        .and_then(|v| v.checked_add(n))
        .ok_or(PitchShiftError::Allocation)?;

    let analysis_entries = num_analysis
        .checked_mul(bins)
        .ok_or(PitchShiftError::Allocation)?;

    let mut planner = FftPlanner::<f64>::new();
    let fft_forward = planner.plan_fft_forward(n);
    let fft_inverse = planner.plan_fft_inverse(n);
    let scratch_len = fft_forward
        .get_inplace_scratch_len()
        .max(fft_inverse.get_inplace_scratch_len());

    let mut scratch = alloc_complex(scratch_len)?;
    let mut fft_buf = alloc_complex(n)?;
    let mut padded = alloc_f64(padded_len)?;
    let mut analysis_mag = alloc_f64(analysis_entries)?;
    let mut analysis_phase = alloc_f64(analysis_entries)?;
    let mut synth_phase = alloc_f64(bins)?;
    let mut synth_buf = alloc_f64(synth_len)?;
    let mut synth_weight = alloc_f64(synth_len)?;

    let inv_n = 1.0 / n_f;

    let mut stretched_channels = Vec::new();
    stretched_channels
        .try_reserve_exact(channel_count)
        .map_err(|_| PitchShiftError::Allocation)?;

    for channel_index in 0..channel_count {
        let source = input
            .channel(channel_index)
            .ok_or(PitchShiftError::Allocation)?;

        // Fast-path exact silence preservation per channel.
        if source.iter().all(|&s| s == Sample::SILENCE) {
            let mut silent = Vec::new();
            silent
                .try_reserve_exact(stretched_frames)
                .map_err(|_| PitchShiftError::Allocation)?;
            silent.resize(stretched_frames, Sample::SILENCE);
            stretched_channels.push(silent);
            continue;
        }

        padded.fill(0.0);
        for (dst, &sample) in padded[pad_left..pad_left + input_frames]
            .iter_mut()
            .zip(source)
        {
            *dst = sample.to_f64();
        }

        // STFT analysis.
        for frame_idx in 0..num_analysis {
            let start = frame_idx * hop;
            for i in 0..n {
                fft_buf[i] = Complex::new(padded[start + i] * window[i], 0.0);
            }
            fft_forward.process_with_scratch(&mut fft_buf, &mut scratch);

            let base = frame_idx * bins;
            for b in 0..bins {
                let c = fft_buf[b];
                analysis_mag[base + b] = c.norm();
                analysis_phase[base + b] = c.arg();
            }
        }

        // Phase-vocoder synthesis (time-advance rate = 1 / ratio).
        synth_buf.fill(0.0);
        synth_weight.fill(0.0);
        synth_phase.copy_from_slice(&analysis_phase[..bins]);

        for synth_idx in 0..num_synth {
            let pos = synth_idx as f64 / spec.ratio;
            if !pos.is_finite() || pos < 0.0 {
                return Err(PitchShiftError::NonFinite);
            }
            let f0_f = pos.floor();
            let frac = pos - f0_f;
            let f0 = if f0_f <= usize::MAX as f64 {
                f0_f as usize
            } else {
                usize::MAX
            };
            let f1 = f0.saturating_add(1);

            let has_f0 = f0 < num_analysis;
            let has_f1 = f1 < num_analysis;

            let out_start = synth_idx * hop;
            if !has_f0 && !has_f1 {
                for i in 0..n {
                    let w = window[i];
                    synth_weight[out_start + i] += w * w;
                }
                continue;
            }

            let base0 = if has_f0 { f0 * bins } else { 0 };
            let base1 = if has_f1 { f1 * bins } else { 0 };

            for b in 0..bins {
                let mag0 = if has_f0 { analysis_mag[base0 + b] } else { 0.0 };
                let mag1 = if has_f1 { analysis_mag[base1 + b] } else { 0.0 };
                let mag = mag0 + (mag1 - mag0) * frac;

                let phase = synth_phase[b];
                if b == 0 || b == n / 2 {
                    fft_buf[b] = Complex::new(mag * phase.cos(), 0.0);
                } else {
                    let bin_val = Complex::from_polar(mag, phase);
                    fft_buf[b] = bin_val;
                    fft_buf[n - b] = bin_val.conj();
                }

                // Propagate phase for the next synthesis hop using adjacent analysis frames.
                let phase0 = if has_f0 {
                    analysis_phase[base0 + b]
                } else {
                    0.0
                };
                let phase1 = if has_f1 {
                    analysis_phase[base1 + b]
                } else {
                    0.0
                };
                let raw_diff = phase1 - phase0;
                let expected = expected_advance[b];
                let delta = wrap_pi(raw_diff - expected);
                synth_phase[b] = wrap_pi(phase + expected + delta);
            }

            fft_inverse.process_with_scratch(&mut fft_buf, &mut scratch);

            for i in 0..n {
                let w = window[i];
                let sample = fft_buf[i].re * inv_n * w;
                if !sample.is_finite() {
                    return Err(PitchShiftError::NonFinite);
                }
                synth_buf[out_start + i] += sample;
                synth_weight[out_start + i] += w * w;
            }
        }

        let mut stretched_ch = Vec::new();
        stretched_ch
            .try_reserve_exact(stretched_frames)
            .map_err(|_| PitchShiftError::Allocation)?;
        for i in 0..stretched_frames {
            let idx = pad_left + i;
            let weight = synth_weight[idx];
            let value = if weight > 0.0 {
                synth_buf[idx] / weight
            } else {
                0.0
            };
            if !value.is_finite() {
                return Err(PitchShiftError::NonFinite);
            }
            let sample = Sample::from_f64(value).ok_or(PitchShiftError::NonFinite)?;
            stretched_ch.push(sample);
        }
        stretched_channels.push(stretched_ch);
    }

    let stretched =
        AudioBuffer::from_channels(stretched_channels).map_err(|_| PitchShiftError::Allocation)?;

    // Stage 2: resample by `spec.ratio` to restore length and realize the pitch shift.
    let resampled =
        resampler(&stretched, ResamplerSpec { ratio: spec.ratio }).map_err(|err| match err {
            ResamplerError::InvalidRatio => PitchShiftError::InvalidRatio,
            ResamplerError::NonFinite => PitchShiftError::NonFinite,
            ResamplerError::Allocation => PitchShiftError::Allocation,
        })?;

    if resampled.frame_count() == input_frames {
        return Ok(resampled);
    }

    // Trim or zero-pad so the output length matches `input.frame_count()` exactly.
    let mut aligned_channels = Vec::new();
    aligned_channels
        .try_reserve_exact(channel_count)
        .map_err(|_| PitchShiftError::Allocation)?;
    for channel_index in 0..channel_count {
        let src = resampled
            .channel(channel_index)
            .ok_or(PitchShiftError::Allocation)?;
        let mut ch = Vec::new();
        ch.try_reserve_exact(input_frames)
            .map_err(|_| PitchShiftError::Allocation)?;
        let copy_len = src.len().min(input_frames);
        ch.extend_from_slice(&src[..copy_len]);
        ch.resize(input_frames, Sample::SILENCE);
        aligned_channels.push(ch);
    }

    AudioBuffer::from_channels(aligned_channels).map_err(|_| PitchShiftError::Allocation)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{AnalysisWindow, spectrum};
    use crate::{
        AudioGraph, AudioOp, GraphError, MemoryRenderCache, Reproducibility, SineSpec, sine,
    };
    use functone_core::{FrameCount, FramePosition, FrameRange, PositionedAudio, SampleRate};
    use std::sync::Arc;

    fn sample_rate() -> SampleRate {
        SampleRate::new(48_000).unwrap()
    }

    fn peak_frequency_hz(
        buffer: &AudioBuffer,
        rate: SampleRate,
        start: i64,
        fft_size: usize,
    ) -> f64 {
        let audio = PositionedAudio::new(FramePosition::new(0), buffer.clone()).unwrap();
        let range = FrameRange::new(
            FramePosition::new(start),
            FramePosition::new(start + fft_size as i64),
        )
        .unwrap();
        let spec_data = spectrum(
            &audio,
            rate,
            0,
            Some(range),
            fft_size,
            AnalysisWindow::PeriodicHann,
        )
        .unwrap();
        let (peak_bin, peak_mag) = spec_data
            .magnitudes
            .iter()
            .enumerate()
            .skip(1)
            .max_by(|a, b| a.1.total_cmp(b.1))
            .unwrap();
        assert!(
            peak_mag > &0.1,
            "expected strong spectral peak, got {peak_mag}"
        );
        peak_bin as f64 * rate.get() as f64 / fft_size as f64
    }

    #[test]
    fn shifts_440hz_sine_up_to_880hz_and_down_to_220hz() {
        let rate = sample_rate();
        let frames = 24_000_u64;
        let tone = sine(SineSpec {
            frequency_hz: 440.0,
            amplitude: Sample::from_f64(0.8).unwrap(),
            frames: FrameCount::new(frames),
            sample_rate: rate,
            phase_cycles: 0.0,
        })
        .unwrap();

        let up = pitch_shift(
            &tone,
            PitchShiftSpec {
                ratio: 2.0,
                window_frames: 2_048,
            },
        )
        .unwrap();
        assert_eq!(up.frame_count(), frames as usize);
        let up_peak = peak_frequency_hz(&up, rate, 4_096, 16_384);
        assert!(
            (up_peak - 880.0).abs() < 6.0,
            "expected peak near 880 Hz for ratio=2.0, got {up_peak} Hz"
        );

        let down = pitch_shift(
            &tone,
            PitchShiftSpec {
                ratio: 0.5,
                window_frames: 2_048,
            },
        )
        .unwrap();
        assert_eq!(down.frame_count(), frames as usize);
        let down_peak = peak_frequency_hz(&down, rate, 4_096, 16_384);
        assert!(
            (down_peak - 220.0).abs() < 6.0,
            "expected peak near 220 Hz for ratio=0.5, got {down_peak} Hz"
        );
    }

    #[test]
    fn unity_ratio_reconstructs_input_within_tolerance() {
        let rate = sample_rate();
        let frames = 4_096_usize;
        let mut samples = Vec::with_capacity(frames);
        for n in 0..frames {
            let t = n as f64 / rate.get() as f64;
            let value = 0.5 * (core::f64::consts::TAU * 440.0 * t).sin()
                + 0.25 * (core::f64::consts::TAU * 1_100.0 * t).cos();
            samples.push(Sample::from_f64(value).unwrap());
        }
        let input = AudioBuffer::from_channels(vec![samples]).unwrap();

        let out = pitch_shift(
            &input,
            PitchShiftSpec {
                ratio: 1.0,
                window_frames: 1_024,
            },
        )
        .unwrap();
        assert_eq!(out.frame_count(), input.frame_count());

        let max_err = input
            .channel(0)
            .unwrap()
            .iter()
            .zip(out.channel(0).unwrap())
            .map(|(a, b)| (a.to_f64() - b.to_f64()).abs())
            .fold(0.0_f64, f64::max);
        assert!(
            max_err < 1e-4,
            "expected ratio=1.0 output close to input, max_err={max_err}"
        );
    }

    #[test]
    fn preserves_frame_count_silence_and_multichannel_independence() {
        let rate = sample_rate();
        for frames in [0_usize, 1, 100, 1_000, 3_333] {
            let silent = AudioBuffer::silence(2, frames).unwrap();
            for ratio in [0.5, 1.0, 1.5, 2.0] {
                let out = pitch_shift(
                    &silent,
                    PitchShiftSpec {
                        ratio,
                        window_frames: 512,
                    },
                )
                .unwrap();
                assert_eq!(out.channel_count(), 2);
                assert_eq!(out.frame_count(), frames);
                assert_eq!(out, silent);
            }
        }

        // Non-silent arbitrary lengths across ratios always match input length.
        let tone_3333 = sine(SineSpec {
            frequency_hz: 440.0,
            amplitude: Sample::from_f64(0.5).unwrap(),
            frames: FrameCount::new(3_333),
            sample_rate: rate,
            phase_cycles: 0.0,
        })
        .unwrap();
        for ratio in [0.37, 0.5, 1.0, 1.498, 2.0] {
            let out = pitch_shift(
                &tone_3333,
                PitchShiftSpec {
                    ratio,
                    window_frames: 512,
                },
            )
            .unwrap();
            assert_eq!(out.frame_count(), 3_333);
        }

        // Multichannel independence: channel 0 matches mono processing, channel 1 stays silent.
        let mono_tone = sine(SineSpec {
            frequency_hz: 440.0,
            amplitude: Sample::from_f64(0.6).unwrap(),
            frames: FrameCount::new(2_048),
            sample_rate: rate,
            phase_cycles: 0.0,
        })
        .unwrap();
        let silence_ch = vec![Sample::SILENCE; 2_048];
        let stereo = AudioBuffer::from_channels(vec![
            mono_tone.channel(0).unwrap().to_vec(),
            silence_ch.clone(),
        ])
        .unwrap();
        let spec = PitchShiftSpec {
            ratio: 1.5,
            window_frames: 512,
        };
        let stereo_out = pitch_shift(&stereo, spec).unwrap();
        let mono_out = pitch_shift(&mono_tone, spec).unwrap();
        assert_eq!(stereo_out.channel(0).unwrap(), mono_out.channel(0).unwrap());
        assert_eq!(stereo_out.channel(1).unwrap(), silence_ch.as_slice());
    }

    #[test]
    fn rejects_invalid_ratio_and_window_frames() {
        let input = AudioBuffer::from_channels(vec![vec![Sample::ONE; 512]]).unwrap();
        let empty = AudioBuffer::silence(1, 0).unwrap();

        for bad_ratio in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1.0, 0.0] {
            let spec = PitchShiftSpec {
                ratio: bad_ratio,
                window_frames: 512,
            };
            assert_eq!(
                pitch_shift(&input, spec),
                Err(PitchShiftError::InvalidRatio)
            );
            assert_eq!(
                pitch_shift(&empty, spec),
                Err(PitchShiftError::InvalidRatio)
            );
        }

        for bad_window in [0, 1, 2, 64, 128, 255, 257, 300, 1_000, 1_536] {
            let spec = PitchShiftSpec {
                ratio: 1.0,
                window_frames: bad_window,
            };
            assert_eq!(
                pitch_shift(&input, spec),
                Err(PitchShiftError::InvalidWindowFrames)
            );
            assert_eq!(
                pitch_shift(&empty, spec),
                Err(PitchShiftError::InvalidWindowFrames)
            );
        }
    }

    #[test]
    fn graph_node_preserves_position_is_pure_and_caches_by_all_parameters() {
        let rate = sample_rate();
        let tone = sine(SineSpec {
            frequency_hz: 440.0,
            amplitude: Sample::from_f64(0.7).unwrap(),
            frames: FrameCount::new(2_048),
            sample_rate: rate,
            phase_cycles: 0.0,
        })
        .unwrap();
        let source = Arc::new(PositionedAudio::new(FramePosition::new(-24), tone).unwrap());
        let spec = PitchShiftSpec {
            ratio: 1.5,
            window_frames: 512,
        };

        let mut graph = AudioGraph::default();
        assert_eq!(
            graph.add_node(2, AudioOp::PitchShift(spec), 0, 1),
            Err(GraphError::InvalidPort)
        );
        assert_eq!(
            graph.add_node(2, AudioOp::PitchShift(spec), 2, 1),
            Err(GraphError::InvalidPort)
        );
        graph
            .add_node(1, AudioOp::Source(source.clone()), 0, 1)
            .unwrap();
        graph.add_node(2, AudioOp::PitchShift(spec), 1, 1).unwrap();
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
        assert_eq!(uncached.start(), FramePosition::new(-24));
        assert_eq!(
            uncached.buffer(),
            &pitch_shift(source.buffer(), spec).unwrap()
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

        for variant in [
            PitchShiftSpec {
                ratio: 0.75,
                ..spec
            },
            PitchShiftSpec {
                window_frames: 1_024,
                ..spec
            },
        ] {
            let mut g = AudioGraph::default();
            g.add_node(1, AudioOp::Source(source.clone()), 0, 1)
                .unwrap();
            g.add_node(2, AudioOp::PitchShift(variant), 1, 1).unwrap();
            g.connect(1, 0, 2, 0).unwrap();
            let before = cache.stats().renders;
            let rendered = g
                .render_cached((2, 0), rate, "native-v1", &mut cache)
                .unwrap();
            assert_eq!(cache.stats().renders, before + 1);
            assert_ne!(*rendered, *cached);
        }

        let mut bad_graph = AudioGraph::default();
        bad_graph
            .add_node(1, AudioOp::Source(source), 0, 1)
            .unwrap();
        bad_graph
            .add_node(
                2,
                AudioOp::PitchShift(PitchShiftSpec {
                    ratio: 1.0,
                    window_frames: 300,
                }),
                1,
                1,
            )
            .unwrap();
        bad_graph.connect(1, 0, 2, 0).unwrap();
        assert_eq!(bad_graph.render((2, 0)), Err(GraphError::RenderFailure));
    }
}
