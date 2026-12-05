//! Classic Paulstretch extreme time-stretching effect using deterministic
//! FFT phase randomization.
//!
//! Each synthesis frame analyzes a large periodic-Hann window of the input
//! advancing `stretch` times more slowly than the synthesis hop, preserves the
//! magnitude spectrum while replacing interior bin phases with deterministic
//! SplitMix64 random phases in `[0, 2π)`, and overlap-adds the result with
//! incoherent-power normalization so output RMS matches the input while
//! preserving pitch.
//!
//! # Sonic character
//!
//! Because spectral phases are randomized on every frame, sharp attacks and
//! percussive transients intentionally dissolve into a smooth, lush, ambient
//! texture. This smearing of transients is the defining essence of Paulstretch
//! rather than a defect.

use functone_core::{AudioBuffer, Sample, SampleRate};
use rustfft::{FftPlanner, num_complex::Complex};

/// Mean squared value of a periodic Hann window: `(1/N) * sum w[j]^2 = 3/8`.
const HANN_MEAN_SQUARE: f64 = 0.375;

/// Parameters for a multichannel classic Paulstretch time-stretching effect.
///
/// Output frame count is `floor(input.frame_count() * stretch)` while pitch is
/// preserved. All channels share the same deterministic SplitMix64 phase
/// randomization sequence while processing samples independently. Sharp
/// transients dissolve into a smooth ambient texture as the core characteristic
/// of phase-randomized stretching.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PaulStretchSpec {
    /// Time-stretch multiplier (finite, `>= 1.0`). Output length is
    /// `floor(input.frame_count() * stretch)`.
    pub stretch: f64,
    /// STFT window length in frames (power of two, `>= 1024`).
    pub window_frames: usize,
    /// Explicit SplitMix64 PRNG seed for deterministic per-bin phase
    /// randomization (shared across all channels).
    pub seed: u64,
    /// Explicit sample rate.
    pub sample_rate: SampleRate,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PaulStretchError {
    InvalidStretch,
    InvalidWindowFrames,
    NonFinite,
    Allocation,
}

impl core::fmt::Display for PaulStretchError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for PaulStretchError {}

fn next_splitmix64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut word = *state;
    word = (word ^ (word >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    word = (word ^ (word >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    word ^= word >> 31;
    word
}

fn next_phase(state: &mut u64) -> f64 {
    let unit = (next_splitmix64(state) >> 11) as f64 * (1.0 / ((1_u64 << 53) as f64));
    core::f64::consts::TAU * unit
}

fn alloc_f64(len: usize) -> Result<Vec<f64>, PaulStretchError> {
    let mut buf = Vec::new();
    buf.try_reserve_exact(len)
        .map_err(|_| PaulStretchError::Allocation)?;
    buf.resize(len, 0.0);
    Ok(buf)
}

fn alloc_complex(len: usize) -> Result<Vec<Complex<f64>>, PaulStretchError> {
    let mut buf = Vec::new();
    buf.try_reserve_exact(len)
        .map_err(|_| PaulStretchError::Allocation)?;
    buf.resize(len, Complex::new(0.0, 0.0));
    Ok(buf)
}

/// Applies classic phase-randomized Paulstretch time-stretching to `input`.
///
/// Output frame count is `floor(input.frame_count() * spec.stretch)` with pitch
/// preserved. Channels are processed independently while sharing the exact same
/// SplitMix64 random phase sequence. Randomizing phases intentionally melts
/// transients into a smooth ambient texture. Floating-point STFT analysis,
/// phase randomization, and overlap-add classify this operation as `Pure`. Each
/// output sample is quantized once to signed Q4.28 using ties-to-even rounding
/// and saturation.
pub fn paul_stretch(
    input: &AudioBuffer,
    spec: PaulStretchSpec,
) -> Result<AudioBuffer, PaulStretchError> {
    if !spec.stretch.is_finite() || spec.stretch < 1.0 {
        return Err(PaulStretchError::InvalidStretch);
    }
    if spec.window_frames < 1_024 || !spec.window_frames.is_power_of_two() {
        return Err(PaulStretchError::InvalidWindowFrames);
    }

    let channel_count = input.channel_count();
    let input_frames = input.frame_count();
    if input_frames == 0 {
        return AudioBuffer::silence(channel_count, 0).map_err(|_| PaulStretchError::Allocation);
    }

    let out_frames_f = (input_frames as f64 * spec.stretch).floor();
    if !out_frames_f.is_finite() || out_frames_f > usize::MAX as f64 {
        return Err(PaulStretchError::Allocation);
    }
    let out_frames = out_frames_f as usize;

    let n = spec.window_frames;
    let hop = n / 4;
    let pad_left = n / 2;
    let n_f = n as f64;
    let inv_n = 1.0 / n_f;
    let half_n = (n / 2) as isize;
    let src_len_i = isize::try_from(input_frames).map_err(|_| PaulStretchError::Allocation)?;

    let num_synth = out_frames
        .div_ceil(hop)
        .checked_add(2)
        .ok_or(PaulStretchError::Allocation)?;
    let synth_len = (num_synth - 1)
        .checked_mul(hop)
        .and_then(|v| v.checked_add(n))
        .ok_or(PaulStretchError::Allocation)?;

    // Periodic Hann window: sum of w^2 across 75%-overlapped frames is exactly constant (1.5).
    let mut window = alloc_f64(n)?;
    for (j, w) in window.iter_mut().enumerate() {
        *w = 0.5 * (1.0 - (core::f64::consts::TAU * j as f64 / n_f).cos());
    }

    let mut planner = FftPlanner::<f64>::new();
    let fft_forward = planner.plan_fft_forward(n);
    let fft_inverse = planner.plan_fft_inverse(n);
    let scratch_len = fft_forward
        .get_inplace_scratch_len()
        .max(fft_inverse.get_inplace_scratch_len());

    let mut scratch = alloc_complex(scratch_len)?;
    let mut fft_buf = alloc_complex(n)?;
    let mut synth_buf = alloc_f64(synth_len)?;
    let mut synth_weight = alloc_f64(synth_len)?;

    let mut channels = Vec::new();
    channels
        .try_reserve_exact(channel_count)
        .map_err(|_| PaulStretchError::Allocation)?;

    for channel_index in 0..channel_count {
        let source = input
            .channel(channel_index)
            .ok_or(PaulStretchError::Allocation)?;

        // Exact silence fast path.
        if source.iter().all(|&s| s == Sample::SILENCE) {
            let mut silent = Vec::new();
            silent
                .try_reserve_exact(out_frames)
                .map_err(|_| PaulStretchError::Allocation)?;
            silent.resize(out_frames, Sample::SILENCE);
            channels.push(silent);
            continue;
        }

        // Reset PRNG to the same seed per channel so phase randomization is shared across channels.
        let mut prng_state = spec.seed;
        synth_buf.fill(0.0);
        synth_weight.fill(0.0);

        for synth_idx in 0..num_synth {
            let out_start = synth_idx * hop;
            let in_center_f = ((synth_idx * hop) as f64 / spec.stretch).round();
            if !in_center_f.is_finite() {
                return Err(PaulStretchError::NonFinite);
            }
            let in_start = in_center_f as isize - half_n;

            for (j, (&w, slot)) in window.iter().zip(fft_buf.iter_mut()).enumerate() {
                let idx = in_start + j as isize;
                let sample = if idx >= 0 && idx < src_len_i {
                    source[idx as usize].to_f64()
                } else {
                    0.0
                };
                *slot = Complex::new(sample * w, 0.0);
            }

            fft_forward.process_with_scratch(&mut fft_buf, &mut scratch);

            // Preserve magnitudes while randomizing phases symmetrically for real IFFT output.
            fft_buf[0] = Complex::new(fft_buf[0].re, 0.0);
            fft_buf[n / 2] = Complex::new(fft_buf[n / 2].re, 0.0);
            for b in 1..(n / 2) {
                let mag = fft_buf[b].norm();
                let theta = next_phase(&mut prng_state);
                let val = Complex::from_polar(mag, theta);
                fft_buf[b] = val;
                fft_buf[n - b] = val.conj();
            }

            fft_inverse.process_with_scratch(&mut fft_buf, &mut scratch);

            for (j, (&w, bin)) in window.iter().zip(&fft_buf).enumerate() {
                let sample = bin.re * inv_n * w;
                if !sample.is_finite() {
                    return Err(PaulStretchError::NonFinite);
                }
                synth_buf[out_start + j] += sample;
                synth_weight[out_start + j] += w * w;
            }
        }

        let mut out_channel = Vec::new();
        out_channel
            .try_reserve_exact(out_frames)
            .map_err(|_| PaulStretchError::Allocation)?;
        for i in 0..out_frames {
            let idx = pad_left + i;
            let weight = synth_weight[idx];
            // Normalize by incoherent overlap-add RMS gain sqrt(sum(w^2) * mean(w^2)).
            let value = if weight > 0.0 {
                synth_buf[idx] / (weight * HANN_MEAN_SQUARE).sqrt()
            } else {
                0.0
            };
            if !value.is_finite() {
                return Err(PaulStretchError::NonFinite);
            }
            let sample = Sample::from_f64(value).ok_or(PaulStretchError::NonFinite)?;
            out_channel.push(sample);
        }
        channels.push(out_channel);
    }

    AudioBuffer::from_channels(channels).map_err(|_| PaulStretchError::Allocation)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{AnalysisWindow, spectrum};
    use crate::{
        AudioGraph, AudioOp, GraphError, MemoryRenderCache, Reproducibility, SineSpec, sine,
    };
    use functone_core::{FrameCount, FramePosition, FrameRange, PositionedAudio};
    use std::sync::Arc;

    fn sample_rate() -> SampleRate {
        SampleRate::new(48_000).unwrap()
    }

    fn base_spec() -> PaulStretchSpec {
        PaulStretchSpec {
            stretch: 4.0,
            window_frames: 2_048,
            seed: 42,
            sample_rate: sample_rate(),
        }
    }

    #[test]
    fn output_frame_count_matches_floor_of_input_times_stretch() {
        let rate = sample_rate();
        for frames in [0_usize, 1, 100, 1_000, 3_333] {
            let input = AudioBuffer::silence(1, frames).unwrap();
            for stretch in [1.0, 1.5, 2.7, 4.0, 8.0] {
                let out = paul_stretch(
                    &input,
                    PaulStretchSpec {
                        stretch,
                        window_frames: 1_024,
                        seed: 1,
                        sample_rate: rate,
                    },
                )
                .unwrap();
                let expected = (frames as f64 * stretch).floor() as usize;
                assert_eq!(out.frame_count(), expected);
                assert_eq!(out.channel_count(), 1);
            }
        }
    }

    #[test]
    fn preserves_pitch_of_sine_wave_under_extreme_stretch() {
        let rate = sample_rate();
        let target_hz = 440.0;
        let input = sine(SineSpec {
            frequency_hz: target_hz,
            amplitude: Sample::from_f64(0.6).unwrap(),
            frames: FrameCount::new(12_000),
            sample_rate: rate,
            phase_cycles: 0.0,
        })
        .unwrap();

        let out = paul_stretch(&input, base_spec()).unwrap();
        assert_eq!(out.frame_count(), 48_000);

        let fft_size = 16_384;
        let audio = PositionedAudio::new(FramePosition::new(0), out).unwrap();
        let range = FrameRange::new(
            FramePosition::new(16_000),
            FramePosition::new(16_000 + 16_384),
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

        let bin_hz = rate.get() as f64 / fft_size as f64;
        let (peak_bin, peak_mag) = spec_data
            .magnitudes
            .iter()
            .enumerate()
            .skip(1)
            .max_by(|a, b| a.1.total_cmp(b.1))
            .unwrap();
        let peak_hz = peak_bin as f64 * bin_hz;
        assert!(
            (peak_hz - target_hz).abs() < 15.0,
            "expected preserved pitch near {target_hz} Hz, got {peak_hz} Hz"
        );
        assert!(*peak_mag > 0.05);
    }

    #[test]
    fn same_seed_is_identical_different_seed_differs_and_multichannel_shares_phase_sequence() {
        let rate = sample_rate();
        let mono = sine(SineSpec {
            frequency_hz: 440.0,
            amplitude: Sample::from_f64(0.5).unwrap(),
            frames: FrameCount::new(2_048),
            sample_rate: rate,
            phase_cycles: 0.0,
        })
        .unwrap();
        let spec = PaulStretchSpec {
            stretch: 2.0,
            window_frames: 1_024,
            seed: 123,
            sample_rate: rate,
        };

        let first = paul_stretch(&mono, spec).unwrap();
        let second = paul_stretch(&mono, spec).unwrap();
        assert_eq!(first, second);

        let different = paul_stretch(&mono, PaulStretchSpec { seed: 124, ..spec }).unwrap();
        assert_ne!(first, different);

        // Identical stereo channels produce bit-identical stereo outputs (shared phase RNG).
        let stereo_same = AudioBuffer::from_channels(vec![
            mono.channel(0).unwrap().to_vec(),
            mono.channel(0).unwrap().to_vec(),
        ])
        .unwrap();
        let stereo_out = paul_stretch(&stereo_same, spec).unwrap();
        assert_eq!(stereo_out.channel(0).unwrap(), first.channel(0).unwrap());
        assert_eq!(
            stereo_out.channel(0).unwrap(),
            stereo_out.channel(1).unwrap()
        );

        // Silent second channel stays exact silence while channel 0 matches mono.
        let stereo_indep = AudioBuffer::from_channels(vec![
            mono.channel(0).unwrap().to_vec(),
            vec![Sample::SILENCE; 2_048],
        ])
        .unwrap();
        let indep_out = paul_stretch(&stereo_indep, spec).unwrap();
        assert_eq!(indep_out.channel(0).unwrap(), first.channel(0).unwrap());
        assert!(
            indep_out
                .channel(1)
                .unwrap()
                .iter()
                .all(|&s| s == Sample::SILENCE)
        );
    }

    #[test]
    fn silence_stays_silent_and_invalid_parameters_are_rejected() {
        let rate = sample_rate();
        let valid = base_spec();

        let silent = AudioBuffer::silence(2, 1_024).unwrap();
        let out_silent = paul_stretch(&silent, valid).unwrap();
        assert_eq!(out_silent.channel_count(), 2);
        assert_eq!(out_silent.frame_count(), 4_096);
        assert_eq!(out_silent, AudioBuffer::silence(2, 4_096).unwrap());

        let empty = AudioBuffer::silence(2, 0).unwrap();

        for bad_stretch in [
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            -2.0,
            0.0,
            0.5,
            1.0 - 1e-9,
        ] {
            let spec = PaulStretchSpec {
                stretch: bad_stretch,
                ..valid
            };
            assert_eq!(
                paul_stretch(&silent, spec),
                Err(PaulStretchError::InvalidStretch)
            );
            assert_eq!(
                paul_stretch(&empty, spec),
                Err(PaulStretchError::InvalidStretch)
            );
        }

        for bad_window in [0, 1, 256, 512, 1_023, 1_025, 1_500, 3_000] {
            let spec = PaulStretchSpec {
                window_frames: bad_window,
                ..valid
            };
            assert_eq!(
                paul_stretch(&silent, spec),
                Err(PaulStretchError::InvalidWindowFrames)
            );
            assert_eq!(
                paul_stretch(&empty, spec),
                Err(PaulStretchError::InvalidWindowFrames)
            );
        }

        // Minimum valid boundary (stretch = 1.0, window_frames = 1024) succeeds.
        let min_out = paul_stretch(
            &silent,
            PaulStretchSpec {
                stretch: 1.0,
                window_frames: 1_024,
                seed: 0,
                sample_rate: rate,
            },
        )
        .unwrap();
        assert_eq!(min_out.frame_count(), 1_024);
    }

    #[test]
    fn graph_node_preserves_position_is_pure_and_caches_by_all_parameters() {
        let rate = sample_rate();
        let tone = sine(SineSpec {
            frequency_hz: 440.0,
            amplitude: Sample::from_f64(0.5).unwrap(),
            frames: FrameCount::new(1_024),
            sample_rate: rate,
            phase_cycles: 0.0,
        })
        .unwrap();
        let source = Arc::new(PositionedAudio::new(FramePosition::new(-30), tone).unwrap());
        let spec = PaulStretchSpec {
            stretch: 2.0,
            window_frames: 1_024,
            seed: 7,
            sample_rate: rate,
        };

        let mut graph = AudioGraph::default();
        assert_eq!(
            graph.add_node(2, AudioOp::PaulStretch(spec), 0, 1),
            Err(GraphError::InvalidPort)
        );
        assert_eq!(
            graph.add_node(2, AudioOp::PaulStretch(spec), 2, 1),
            Err(GraphError::InvalidPort)
        );
        graph
            .add_node(1, AudioOp::Source(source.clone()), 0, 1)
            .unwrap();
        graph.add_node(2, AudioOp::PaulStretch(spec), 1, 1).unwrap();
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
        assert_eq!(uncached.start(), FramePosition::new(-30));
        assert_eq!(
            uncached.buffer(),
            &paul_stretch(source.buffer(), spec).unwrap()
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

        let variants = [
            PaulStretchSpec {
                stretch: 3.0,
                ..spec
            },
            PaulStretchSpec {
                window_frames: 2_048,
                ..spec
            },
            PaulStretchSpec { seed: 8, ..spec },
            PaulStretchSpec {
                sample_rate: SampleRate::new(44_100).unwrap(),
                ..spec
            },
        ];
        for variant in variants {
            let mut g = AudioGraph::default();
            g.add_node(1, AudioOp::Source(source.clone()), 0, 1)
                .unwrap();
            g.add_node(2, AudioOp::PaulStretch(variant), 1, 1).unwrap();
            g.connect(1, 0, 2, 0).unwrap();
            let before = cache.stats().renders;
            let rendered = g
                .render_cached((2, 0), variant.sample_rate, "native-v1", &mut cache)
                .unwrap();
            assert!(cache.stats().renders > before);
            if variant.sample_rate == spec.sample_rate {
                assert_ne!(*rendered, *cached);
            }
        }

        let mut bad_graph = AudioGraph::default();
        bad_graph
            .add_node(1, AudioOp::Source(source), 0, 1)
            .unwrap();
        bad_graph
            .add_node(
                2,
                AudioOp::PaulStretch(PaulStretchSpec {
                    stretch: 0.5,
                    ..spec
                }),
                1,
                1,
            )
            .unwrap();
        bad_graph.connect(1, 0, 2, 0).unwrap();
        assert_eq!(bad_graph.render((2, 0)), Err(GraphError::RenderFailure));
    }
}
