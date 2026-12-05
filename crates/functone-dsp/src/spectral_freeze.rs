//! STFT-based spectral freeze effect using additive sinusoidal resynthesis.
//!
//! At `freeze_at_seconds`, two adjacent periodic-Hann STFT frames (the freeze
//! frame and the frame one quarter-window hop earlier) are analyzed via
//! `rustfft`. Each bin's instantaneous frequency and amplitude are estimated
//! from the phase advance between those two frames, and the sustained frozen
//! sound is synthesized by summing cosine oscillators at those frequencies and
//! amplitudes. Prior to `freeze_at_seconds`, the dry input passes through
//! unchanged, then crossfades over `fade_seconds` into the frozen sound.

use functone_core::{AudioBuffer, Sample, SampleRate};
use rustfft::{FftPlanner, num_complex::Complex};

/// Re-anchor complex oscillator phasors to exact analytic `(phi + omega * dt)`
/// every `RESYNC_INTERVAL` samples to prevent floating-point radius drift.
const RESYNC_INTERVAL: usize = 1_024;

/// Parameters for a multichannel STFT spectral freeze effect.
///
/// The internal STFT uses a periodic Hann window of length `window_frames` and
/// an analysis hop of `window_frames / 4`, matching [`crate::PitchShiftSpec`].
/// Output length always matches `input.frame_count()`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpectralFreezeSpec {
    /// Time offset in seconds where the spectrum is frozen.
    /// Must be finite and in `[0.0, input.frame_count() / sample_rate]`.
    pub freeze_at_seconds: f64,
    /// Linear crossfade duration in seconds from dry input into the frozen
    /// sound starting at `freeze_at_seconds` (finite, `>= 0.0`).
    pub fade_seconds: f64,
    /// STFT analysis window length in frames (power of two, `>= 256`).
    pub window_frames: usize,
    /// Explicit sample rate.
    pub sample_rate: SampleRate,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SpectralFreezeError {
    InvalidFreezeTime,
    InvalidFadeDuration,
    InvalidWindowFrames,
    NonFinite,
    Allocation,
}

impl core::fmt::Display for SpectralFreezeError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for SpectralFreezeError {}

fn alloc_f64(len: usize) -> Result<Vec<f64>, SpectralFreezeError> {
    let mut buf = Vec::new();
    buf.try_reserve_exact(len)
        .map_err(|_| SpectralFreezeError::Allocation)?;
    buf.resize(len, 0.0);
    Ok(buf)
}

fn alloc_complex(len: usize) -> Result<Vec<Complex<f64>>, SpectralFreezeError> {
    let mut buf = Vec::new();
    buf.try_reserve_exact(len)
        .map_err(|_| SpectralFreezeError::Allocation)?;
    buf.resize(len, Complex::new(0.0, 0.0));
    Ok(buf)
}

fn wrap_pi(angle: f64) -> f64 {
    (angle + core::f64::consts::PI).rem_euclid(core::f64::consts::TAU) - core::f64::consts::PI
}

struct FrozenBin {
    amp: f64,
    init_phase: f64,
    omega: f64,
    cos_w: f64,
    sin_w: f64,
    re: f64,
    im: f64,
}

/// Fills `dst` with the periodic-Hann-windowed slice of `source` centered at
/// `center_frame` (zero-padded outside `[0, source.len())`).
fn fill_windowed_frame(
    source: &[Sample],
    window: &[f64],
    center_frame: isize,
    dst: &mut [Complex<f64>],
) {
    let n = window.len();
    let half = (n / 2) as isize;
    let start = center_frame - half;
    let src_len = source.len() as isize;
    for (j, (&w, slot)) in window.iter().zip(dst.iter_mut()).enumerate() {
        let idx = start + j as isize;
        let sample = if idx >= 0 && idx < src_len {
            source[idx as usize].to_f64()
        } else {
            0.0
        };
        *slot = Complex::new(sample * w, 0.0);
    }
}

/// Freezes the spectrum of `input` at `spec.freeze_at_seconds` and sustains it
/// to the end of the buffer, processing each channel independently.
///
/// Before `freeze_at_seconds`, the input passes through unchanged. Starting at
/// `freeze_at_seconds`, the output linearly crossfades over `spec.fade_seconds`
/// into additive sinusoidal resynthesis whose per-bin frequencies and amplitudes
/// come from the phase advance between the freeze frame and the immediately
/// preceding analysis frame (`window_frames / 4` earlier). Floating-point STFT
/// analysis and sinusoidal synthesis classify this operation as `Pure`. Each
/// output sample is quantized once to signed Q4.28 using ties-to-even rounding
/// and saturation.
pub fn spectral_freeze(
    input: &AudioBuffer,
    spec: SpectralFreezeSpec,
) -> Result<AudioBuffer, SpectralFreezeError> {
    let rate = spec.sample_rate.get() as f64;
    let channel_count = input.channel_count();
    let frames = input.frame_count();
    let input_duration = frames as f64 / rate;

    if !spec.freeze_at_seconds.is_finite()
        || spec.freeze_at_seconds < 0.0
        || spec.freeze_at_seconds > input_duration
    {
        return Err(SpectralFreezeError::InvalidFreezeTime);
    }
    if !spec.fade_seconds.is_finite() || spec.fade_seconds < 0.0 {
        return Err(SpectralFreezeError::InvalidFadeDuration);
    }
    if spec.window_frames < 256 || !spec.window_frames.is_power_of_two() {
        return Err(SpectralFreezeError::InvalidWindowFrames);
    }

    if frames == 0 {
        return AudioBuffer::silence(channel_count, 0).map_err(|_| SpectralFreezeError::Allocation);
    }

    let freeze_frame = ((spec.freeze_at_seconds * rate).round() as usize).min(frames);
    let fade_frames_f = (spec.fade_seconds * rate).round();
    if !fade_frames_f.is_finite() || fade_frames_f > usize::MAX as f64 {
        return Err(SpectralFreezeError::Allocation);
    }
    let fade_frames = fade_frames_f as usize;

    // If freeze starts right at the end of the buffer, the entire input is dry.
    if freeze_frame >= frames {
        return Ok(input.clone());
    }

    let n = spec.window_frames;
    let hop = n / 4;
    let n_f = n as f64;
    let inv_n = 1.0 / n_f;
    let hop_f = hop as f64;
    let hop_over_n = core::f64::consts::TAU * hop_f / n_f;

    let mut window = alloc_f64(n)?;
    for (j, w) in window.iter_mut().enumerate() {
        *w = 0.5 * (1.0 - (core::f64::consts::TAU * j as f64 / n_f).cos());
    }

    let mut planner = FftPlanner::<f64>::new();
    let fft_forward = planner.plan_fft_forward(n);
    let mut scratch = alloc_complex(fft_forward.get_inplace_scratch_len())?;
    let mut prev_fft = alloc_complex(n)?;
    let mut freeze_fft = alloc_complex(n)?;

    let center_1 = isize::try_from(freeze_frame).map_err(|_| SpectralFreezeError::Allocation)?;
    let center_0 = center_1 - hop as isize;

    let mut channels = Vec::new();
    channels
        .try_reserve_exact(channel_count)
        .map_err(|_| SpectralFreezeError::Allocation)?;

    let mut bins = Vec::new();
    bins.try_reserve_exact(n / 2)
        .map_err(|_| SpectralFreezeError::Allocation)?;

    for channel_index in 0..channel_count {
        let source = input
            .channel(channel_index)
            .ok_or(SpectralFreezeError::Allocation)?;

        let mut out_channel = Vec::new();
        out_channel
            .try_reserve_exact(frames)
            .map_err(|_| SpectralFreezeError::Allocation)?;

        // Before freeze_frame: pass dry input through unchanged.
        out_channel.extend_from_slice(&source[..freeze_frame]);

        // Analyze previous frame (center_0) and freeze frame (center_1).
        fill_windowed_frame(source, &window, center_0, &mut prev_fft);
        fft_forward.process_with_scratch(&mut prev_fft, &mut scratch);

        fill_windowed_frame(source, &window, center_1, &mut freeze_fft);
        fft_forward.process_with_scratch(&mut freeze_fft, &mut scratch);

        let dc_offset = freeze_fft[0].re * inv_n;
        // Since n >= 256 is a power of two, (-1)^(n / 2) == +1.
        let nyquist_amp = freeze_fft[n / 2].re * inv_n;

        bins.clear();
        for b in 1..(n / 2) {
            let cur = freeze_fft[b];
            let amp = 2.0 * cur.norm() * inv_n;
            if amp == 0.0 {
                continue;
            }
            let phase_cur = cur.arg();
            let phase_prev = prev_fft[b].arg();
            let expected = hop_over_n * b as f64;
            let delta = wrap_pi(phase_cur - phase_prev - expected);
            let omega = (expected + delta) / hop_f;
            // Shift DFT reference from window start (j = 0) to window center (j = N / 2).
            let init_phase = if b % 2 == 1 {
                phase_cur + core::f64::consts::PI
            } else {
                phase_cur
            };
            let (sin_w, cos_w) = omega.sin_cos();
            let (sin_0, cos_0) = init_phase.sin_cos();
            bins.push(FrozenBin {
                amp,
                init_phase,
                omega,
                cos_w,
                sin_w,
                re: amp * cos_0,
                im: amp * sin_0,
            });
        }

        for (dt, &dry_sample) in source[freeze_frame..].iter().enumerate() {
            if dt > 0 && dt % RESYNC_INTERVAL == 0 {
                let dt_f = dt as f64;
                for bin in &mut bins {
                    let (s, c) = (bin.init_phase + bin.omega * dt_f).sin_cos();
                    bin.re = bin.amp * c;
                    bin.im = bin.amp * s;
                }
            }

            let mut frozen = dc_offset
                + if dt % 2 == 0 {
                    nyquist_amp
                } else {
                    -nyquist_amp
                };
            for bin in &mut bins {
                frozen += bin.re;
                let next_re = bin.re * bin.cos_w - bin.im * bin.sin_w;
                let next_im = bin.re * bin.sin_w + bin.im * bin.cos_w;
                bin.re = next_re;
                bin.im = next_im;
            }

            let value = if fade_frames > 0 && dt < fade_frames {
                let alpha = dt as f64 / fade_frames as f64;
                (1.0 - alpha) * dry_sample.to_f64() + alpha * frozen
            } else {
                frozen
            };

            if !frozen.is_finite() || !value.is_finite() {
                return Err(SpectralFreezeError::NonFinite);
            }
            let sample = Sample::from_f64(value).ok_or(SpectralFreezeError::NonFinite)?;
            out_channel.push(sample);
        }

        channels.push(out_channel);
    }

    AudioBuffer::from_channels(channels).map_err(|_| SpectralFreezeError::Allocation)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{AnalysisWindow, spectrum};
    use crate::{
        AudioGraph, AudioOp, ChirpletSpec, GraphError, MemoryRenderCache, Reproducibility,
        SineSpec, chirplet, sine,
    };
    use functone_core::{FrameCount, FramePosition, FrameRange, PositionedAudio};
    use std::sync::Arc;

    fn sample_rate() -> SampleRate {
        SampleRate::new(48_000).unwrap()
    }

    fn peak_hz_and_mag(
        audio: &PositionedAudio,
        rate: SampleRate,
        range: FrameRange,
        fft_size: usize,
    ) -> (f64, f64) {
        let spec_data = spectrum(
            audio,
            rate,
            0,
            Some(range),
            fft_size,
            AnalysisWindow::PeriodicHann,
        )
        .unwrap();
        let bin_hz = rate.get() as f64 / fft_size as f64;
        let (bin, mag) = spec_data
            .magnitudes
            .iter()
            .enumerate()
            .skip(1)
            .max_by(|a, b| a.1.total_cmp(b.1))
            .unwrap();
        (bin as f64 * bin_hz, *mag)
    }

    #[test]
    fn post_freeze_regions_keep_constant_spectrum_and_pre_freeze_matches_input() {
        let rate = sample_rate();
        let frames = 48_000_u64;
        // Two-tone input: 440 Hz + 1320 Hz.
        let mut samples = Vec::with_capacity(frames as usize);
        for n in 0..frames as usize {
            let t = n as f64 / rate.get() as f64;
            let v = 0.5 * (core::f64::consts::TAU * 440.0 * t).sin()
                + 0.25 * (core::f64::consts::TAU * 1_320.0 * t).sin();
            samples.push(Sample::from_f64(v).unwrap());
        }
        let input = AudioBuffer::from_channels(vec![samples]).unwrap();

        let freeze_at_seconds = 0.25; // frame 12_000
        let freeze_frame = 12_000_usize;
        let out = spectral_freeze(
            &input,
            SpectralFreezeSpec {
                freeze_at_seconds,
                fade_seconds: 0.02,
                window_frames: 1_024,
                sample_rate: rate,
            },
        )
        .unwrap();
        assert_eq!(out.frame_count(), frames as usize);

        // Pre-freeze output (before fade begins) matches input bit-for-bit.
        assert_eq!(
            &out.channel(0).unwrap()[..freeze_frame],
            &input.channel(0).unwrap()[..freeze_frame]
        );

        // Two separated post-freeze intervals have identical dominant spectral peak & magnitude.
        let audio = PositionedAudio::new(FramePosition::new(0), out).unwrap();
        let fft_size = 8_192;
        let bin_hz = rate.get() as f64 / fft_size as f64;
        let (peak1_hz, peak1_mag) = peak_hz_and_mag(
            &audio,
            rate,
            FrameRange::new(
                FramePosition::new(16_000),
                FramePosition::new(16_000 + 8_192),
            )
            .unwrap(),
            fft_size,
        );
        let (peak2_hz, peak2_mag) = peak_hz_and_mag(
            &audio,
            rate,
            FrameRange::new(
                FramePosition::new(36_000),
                FramePosition::new(36_000 + 8_192),
            )
            .unwrap(),
            fft_size,
        );
        assert!(
            (peak1_hz - 440.0).abs() <= bin_hz * 1.5,
            "expected first frozen region peak near 440 Hz, got {peak1_hz} Hz"
        );
        assert!(
            (peak1_hz - peak2_hz).abs() <= bin_hz,
            "expected constant frozen pitch across intervals: {peak1_hz} Hz vs {peak2_hz} Hz"
        );
        assert!(
            (peak1_mag - peak2_mag).abs() / peak1_mag < 0.05,
            "expected constant frozen amplitude across intervals: {peak1_mag} vs {peak2_mag}"
        );
    }

    #[test]
    fn chirp_input_freezes_pitch_even_as_input_continues_sweeping() {
        let rate = sample_rate();
        let frames = 48_000_u64;
        // Linear chirp from 300 Hz to 1500 Hz over 1.0 s => 600 Hz at t = 0.25 s.
        let chirp = chirplet(ChirpletSpec {
            start_frequency_hz: 300.0,
            end_frequency_hz: 1_500.0,
            damping_rate_per_second: 0.0,
            amplitude: Sample::from_f64(0.7).unwrap(),
            phase_cycles: 0.0,
            frames: FrameCount::new(frames),
            sample_rate: rate,
        })
        .unwrap();

        let out = spectral_freeze(
            &chirp,
            SpectralFreezeSpec {
                freeze_at_seconds: 0.25,
                fade_seconds: 0.01,
                window_frames: 1_024,
                sample_rate: rate,
            },
        )
        .unwrap();
        assert_eq!(out.frame_count(), frames as usize);

        let audio = PositionedAudio::new(FramePosition::new(0), out).unwrap();
        let fft_size = 8_192;
        let bin_hz = rate.get() as f64 / fft_size as f64;
        let (early_hz, early_mag) = peak_hz_and_mag(
            &audio,
            rate,
            FrameRange::new(
                FramePosition::new(16_000),
                FramePosition::new(16_000 + 8_192),
            )
            .unwrap(),
            fft_size,
        );
        let (late_hz, late_mag) = peak_hz_and_mag(
            &audio,
            rate,
            FrameRange::new(
                FramePosition::new(36_000),
                FramePosition::new(36_000 + 8_192),
            )
            .unwrap(),
            fft_size,
        );

        assert!(
            (early_hz - 600.0).abs() < 35.0,
            "expected frozen chirp pitch near 600 Hz, got {early_hz} Hz"
        );
        assert!(
            (early_hz - late_hz).abs() <= bin_hz,
            "expected frozen spectrum not to follow chirp sweep: early={early_hz} Hz, late={late_hz} Hz"
        );
        assert!(early_mag > 0.1 && late_mag > 0.1);
    }

    #[test]
    fn silence_stays_silent_and_multichannel_is_independent() {
        let rate = sample_rate();
        let spec = SpectralFreezeSpec {
            freeze_at_seconds: 0.02,
            fade_seconds: 0.01,
            window_frames: 512,
            sample_rate: rate,
        };

        let silent = AudioBuffer::silence(2, 4_096).unwrap();
        let out_silent = spectral_freeze(&silent, spec).unwrap();
        assert_eq!(out_silent, silent);

        let empty = AudioBuffer::silence(2, 0).unwrap();
        let out_empty = spectral_freeze(
            &empty,
            SpectralFreezeSpec {
                freeze_at_seconds: 0.0,
                ..spec
            },
        )
        .unwrap();
        assert_eq!(out_empty, empty);

        // Stereo independence: channel 0 matches mono, channel 1 stays exact silence.
        let mono_tone = sine(SineSpec {
            frequency_hz: 440.0,
            amplitude: Sample::from_f64(0.6).unwrap(),
            frames: FrameCount::new(4_096),
            sample_rate: rate,
            phase_cycles: 0.0,
        })
        .unwrap();
        let silence_ch = vec![Sample::SILENCE; 4_096];
        let stereo = AudioBuffer::from_channels(vec![
            mono_tone.channel(0).unwrap().to_vec(),
            silence_ch.clone(),
        ])
        .unwrap();
        let stereo_out = spectral_freeze(&stereo, spec).unwrap();
        let mono_out = spectral_freeze(&mono_tone, spec).unwrap();
        assert_eq!(stereo_out.channel(0).unwrap(), mono_out.channel(0).unwrap());
        assert_eq!(stereo_out.channel(1).unwrap(), silence_ch.as_slice());

        // Freezing right at the exact buffer duration passes input unchanged.
        let end_freeze = spectral_freeze(
            &mono_tone,
            SpectralFreezeSpec {
                freeze_at_seconds: 4_096.0 / rate.get() as f64,
                ..spec
            },
        )
        .unwrap();
        assert_eq!(end_freeze, mono_tone);
    }

    #[test]
    fn rejects_invalid_parameters() {
        let rate = sample_rate();
        let input = AudioBuffer::from_channels(vec![vec![Sample::ONE; 4_800]]).unwrap(); // 0.1 s
        let empty = AudioBuffer::silence(1, 0).unwrap();
        let valid = SpectralFreezeSpec {
            freeze_at_seconds: 0.05,
            fade_seconds: 0.01,
            window_frames: 512,
            sample_rate: rate,
        };

        for bad_freeze in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -0.001, 0.1001] {
            assert_eq!(
                spectral_freeze(
                    &input,
                    SpectralFreezeSpec {
                        freeze_at_seconds: bad_freeze,
                        ..valid
                    }
                ),
                Err(SpectralFreezeError::InvalidFreezeTime)
            );
        }
        assert_eq!(
            spectral_freeze(&empty, valid),
            Err(SpectralFreezeError::InvalidFreezeTime)
        );

        for bad_fade in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1e-6] {
            assert_eq!(
                spectral_freeze(
                    &input,
                    SpectralFreezeSpec {
                        fade_seconds: bad_fade,
                        ..valid
                    }
                ),
                Err(SpectralFreezeError::InvalidFadeDuration)
            );
        }

        for bad_window in [0, 1, 64, 128, 255, 257, 300, 1_000] {
            assert_eq!(
                spectral_freeze(
                    &input,
                    SpectralFreezeSpec {
                        window_frames: bad_window,
                        ..valid
                    }
                ),
                Err(SpectralFreezeError::InvalidWindowFrames)
            );
        }
    }

    #[test]
    fn graph_node_preserves_position_is_pure_and_caches_by_all_parameters() {
        let rate = sample_rate();
        let chirp = chirplet(ChirpletSpec {
            start_frequency_hz: 300.0,
            end_frequency_hz: 1_200.0,
            damping_rate_per_second: 0.0,
            amplitude: Sample::from_f64(0.6).unwrap(),
            phase_cycles: 0.0,
            frames: FrameCount::new(4_800),
            sample_rate: rate,
        })
        .unwrap();
        let source = Arc::new(PositionedAudio::new(FramePosition::new(-12), chirp).unwrap());
        let spec = SpectralFreezeSpec {
            freeze_at_seconds: 0.04,
            fade_seconds: 0.01,
            window_frames: 512,
            sample_rate: rate,
        };

        let mut graph = AudioGraph::default();
        assert_eq!(
            graph.add_node(2, AudioOp::SpectralFreeze(spec), 0, 1),
            Err(GraphError::InvalidPort)
        );
        assert_eq!(
            graph.add_node(2, AudioOp::SpectralFreeze(spec), 2, 1),
            Err(GraphError::InvalidPort)
        );
        graph
            .add_node(1, AudioOp::Source(source.clone()), 0, 1)
            .unwrap();
        graph
            .add_node(2, AudioOp::SpectralFreeze(spec), 1, 1)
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
        assert_eq!(uncached.start(), FramePosition::new(-12));
        assert_eq!(
            uncached.buffer(),
            &spectral_freeze(source.buffer(), spec).unwrap()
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
            SpectralFreezeSpec {
                freeze_at_seconds: 0.06,
                ..spec
            },
            SpectralFreezeSpec {
                fade_seconds: 0.03,
                ..spec
            },
            SpectralFreezeSpec {
                window_frames: 1_024,
                ..spec
            },
            SpectralFreezeSpec {
                sample_rate: SampleRate::new(44_100).unwrap(),
                ..spec
            },
        ];
        for variant in variants {
            let mut g = AudioGraph::default();
            g.add_node(1, AudioOp::Source(source.clone()), 0, 1)
                .unwrap();
            g.add_node(2, AudioOp::SpectralFreeze(variant), 1, 1)
                .unwrap();
            g.connect(1, 0, 2, 0).unwrap();
            let before = cache.stats().renders;
            let rendered = g
                .render_cached((2, 0), variant.sample_rate, "native-v1", &mut cache)
                .unwrap();
            assert!(cache.stats().renders > before);
            assert_ne!(*rendered, *cached);
        }

        let mut bad_graph = AudioGraph::default();
        bad_graph
            .add_node(1, AudioOp::Source(source), 0, 1)
            .unwrap();
        bad_graph
            .add_node(
                2,
                AudioOp::SpectralFreeze(SpectralFreezeSpec {
                    window_frames: 300,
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
