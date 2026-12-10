//! STFT cepstral spectral-envelope warping formant-shift effect.
//!
//! Shifts vocal-tract formants (the smooth spectral envelope) by
//! `formant_ratio` while preserving fundamental pitch and exact output frame
//! count. Each periodic-Hann STFT frame (`hop = window_frames / 4`) separates
//! its smooth log-spectral envelope from fine harmonic structure via real
//! cepstrum liftering, warps only the envelope by `formant_ratio`, multiplies
//! the original complex spectrum by the resulting envelope ratio while keeping
//! original phases intact, and reconstructs via weighted overlap-add.
//!
//! # Quality limitations
//!
//! - Because separation uses a fixed-time cepstral lifter (`~2.2 ms`), very
//!   high fundamental frequencies (above roughly `450 Hz`, where the pitch
//!   period approaches the lifter cutoff) can leak harmonic structure into the
//!   estimated envelope.
//! - Frame-based STFT spectral modification introduces mild windowing/temporal
//!   smearing on sharp percussive transients.

use functone_core::{AudioBuffer, Sample, SampleRate};
use rustfft::{FftPlanner, num_complex::Complex};

/// Upper quefrency cutoff in seconds for the cepstral envelope lifter (~2.5 ms).
const LIFTER_CUTOFF_SECONDS: f64 = 0.0025;
/// Number of iterative True-Envelope cepstral refinement passes (Imai / Röbel)
/// to lift inter-harmonic valleys and track the true harmonic peak envelope.
const TRUE_ENVELOPE_ITERATIONS: usize = 16;
/// Relative magnitude floor (`-80 dB` below frame peak) preventing deep
/// DC/Nyquist/inter-harmonic nulls from distorting the log-cepstrum.
const RELATIVE_MAG_FLOOR: f64 = 1e-4;
/// Absolute minimum floor added to bin magnitudes before taking the logarithm.
const LOG_MAG_EPS: f64 = 1e-12;
/// Safety clamp on per-bin log-envelope gain difference (`exp(±4.5) ≈ ±39 dB`).
const MAX_LOG_GAIN: f64 = 4.5;

/// Parameters for a multichannel cepstral STFT formant shifter.
///
/// `formant_ratio > 1.0` shifts formants (spectral envelope) upward and
/// `formant_ratio < 1.0` shifts them downward, while preserving pitch and
/// output frame count. `sample_rate` is used to size the cepstral lifter
/// cutoff in frames.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FormantShiftSpec {
    /// Spectral-envelope frequency multiplier (finite and strictly positive, `> 0.0`).
    pub formant_ratio: f64,
    /// STFT analysis/synthesis window length in frames (power of two, `>= 256`).
    pub window_frames: usize,
    /// Explicit sample rate used to compute the cepstral liftering cutoff.
    pub sample_rate: SampleRate,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FormantShiftError {
    InvalidFormantRatio,
    InvalidWindowFrames,
    NonFinite,
    Allocation,
}

impl core::fmt::Display for FormantShiftError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for FormantShiftError {}

fn alloc_f64(len: usize) -> Result<Vec<f64>, FormantShiftError> {
    let mut buf = Vec::new();
    buf.try_reserve_exact(len)
        .map_err(|_| FormantShiftError::Allocation)?;
    buf.resize(len, 0.0);
    Ok(buf)
}

fn alloc_complex(len: usize) -> Result<Vec<Complex<f64>>, FormantShiftError> {
    let mut buf = Vec::new();
    buf.try_reserve_exact(len)
        .map_err(|_| FormantShiftError::Allocation)?;
    buf.resize(len, Complex::new(0.0, 0.0));
    Ok(buf)
}

/// Shifts spectral formants independently on every channel by
/// `spec.formant_ratio` while preserving pitch and exact frame count.
///
/// Uses periodic-Hann STFT (`hop = window_frames / 4`), real-cepstrum
/// liftering to extract the smooth log-spectral envelope, linear envelope
/// warping, original-phase preservation, and weighted overlap-add
/// reconstruction. Floating-point STFT and cepstral evaluation classify this
/// operation as `Pure`. Each output sample is quantized once to signed Q4.28
/// using ties-to-even rounding and saturation.
pub fn formant_shift(
    input: &AudioBuffer,
    spec: FormantShiftSpec,
) -> Result<AudioBuffer, FormantShiftError> {
    if !spec.formant_ratio.is_finite() || spec.formant_ratio <= 0.0 {
        return Err(FormantShiftError::InvalidFormantRatio);
    }
    if spec.window_frames < 256 || !spec.window_frames.is_power_of_two() {
        return Err(FormantShiftError::InvalidWindowFrames);
    }

    let channel_count = input.channel_count();
    let input_frames = input.frame_count();
    if input_frames == 0 {
        return AudioBuffer::silence(channel_count, 0).map_err(|_| FormantShiftError::Allocation);
    }

    let n = spec.window_frames;
    let hop = n / 4;
    let pad_left = n / 2;
    let half_n = n / 2;
    let n_f = n as f64;
    let inv_n = 1.0 / n_f;
    let rate = spec.sample_rate.get() as f64;

    // Flat-top + smooth cosine-tapered real-cepstrum lifter.
    let lifter_cutoff = ((LIFTER_CUTOFF_SECONDS * rate).round() as usize).clamp(8, (n / 4).max(8));
    let flat_end = (lifter_cutoff * 3) / 4;
    let mut lifter = alloc_f64(n)?;
    lifter[0] = 1.0;
    for q in 1..lifter_cutoff {
        let g = if q <= flat_end {
            1.0
        } else {
            let t = (q - flat_end) as f64 / (lifter_cutoff - flat_end) as f64;
            0.5 * (1.0 + (core::f64::consts::PI * t).cos())
        };
        lifter[q] = g;
        lifter[n - q] = g;
    }

    let mut window = alloc_f64(n)?;
    for (j, w) in window.iter_mut().enumerate() {
        *w = 0.5 * (1.0 - (core::f64::consts::TAU * j as f64 / n_f).cos());
    }

    let num_frames = input_frames
        .div_ceil(hop)
        .checked_add(2)
        .ok_or(FormantShiftError::Allocation)?;
    let synth_len = (num_frames - 1)
        .checked_mul(hop)
        .and_then(|v| v.checked_add(n))
        .ok_or(FormantShiftError::Allocation)?;

    let mut planner = FftPlanner::<f64>::new();
    let fft_forward = planner.plan_fft_forward(n);
    let fft_inverse = planner.plan_fft_inverse(n);
    let scratch_len = fft_forward
        .get_inplace_scratch_len()
        .max(fft_inverse.get_inplace_scratch_len());

    let mut scratch = alloc_complex(scratch_len)?;
    let mut spec_buf = alloc_complex(n)?;
    let mut cep_buf = alloc_complex(n)?;
    let mut work_log = alloc_f64(n)?;
    let mut log_env = alloc_f64(half_n + 1)?;
    let mut synth_buf = alloc_f64(synth_len)?;
    let mut synth_weight = alloc_f64(synth_len)?;

    let src_len_i = isize::try_from(input_frames).map_err(|_| FormantShiftError::Allocation)?;
    let half_n_i = half_n as isize;
    let max_bin_f = half_n as f64;

    let mut channels = Vec::new();
    channels
        .try_reserve_exact(channel_count)
        .map_err(|_| FormantShiftError::Allocation)?;

    for channel_index in 0..channel_count {
        let source = input
            .channel(channel_index)
            .ok_or(FormantShiftError::Allocation)?;

        if source.iter().all(|&s| s == Sample::SILENCE) {
            let mut silent = Vec::new();
            silent
                .try_reserve_exact(input_frames)
                .map_err(|_| FormantShiftError::Allocation)?;
            silent.resize(input_frames, Sample::SILENCE);
            channels.push(silent);
            continue;
        }

        synth_buf.fill(0.0);
        synth_weight.fill(0.0);

        for frame_idx in 0..num_frames {
            let out_start = frame_idx * hop;
            let in_start = (frame_idx * hop) as isize - half_n_i;

            for (j, (&w, slot)) in window.iter().zip(spec_buf.iter_mut()).enumerate() {
                let idx = in_start + j as isize;
                let sample = if idx >= 0 && idx < src_len_i {
                    source[idx as usize].to_f64()
                } else {
                    0.0
                };
                *slot = Complex::new(sample * w, 0.0);
            }

            fft_forward.process_with_scratch(&mut spec_buf, &mut scratch);

            // Iterative True-Envelope real-cepstrum estimation: lifts deep
            // inter-harmonic valleys so `log_env` tracks the true vocal-tract
            // formant peaks rather than the valley-diluted log average.
            let frame_peak = spec_buf.iter().map(|c| c.norm()).fold(0.0_f64, f64::max);
            let mag_floor = (frame_peak * RELATIVE_MAG_FLOOR).max(LOG_MAG_EPS);
            for (dst, &bin) in work_log.iter_mut().zip(&spec_buf) {
                *dst = bin.norm().max(mag_floor).ln();
            }
            for _ in 0..TRUE_ENVELOPE_ITERATIONS {
                for (dst, &v) in cep_buf.iter_mut().zip(&work_log) {
                    *dst = Complex::new(v, 0.0);
                }
                fft_inverse.process_with_scratch(&mut cep_buf, &mut scratch);
                for (slot, &l) in cep_buf.iter_mut().zip(&lifter) {
                    *slot = Complex::new(slot.re * inv_n * l, 0.0);
                }
                fft_forward.process_with_scratch(&mut cep_buf, &mut scratch);
                for (dst, &bin) in work_log.iter_mut().zip(&cep_buf) {
                    if bin.re > *dst {
                        *dst = bin.re;
                    }
                }
            }
            // Final smooth liftered envelope pass.
            for (dst, &v) in cep_buf.iter_mut().zip(&work_log) {
                *dst = Complex::new(v, 0.0);
            }
            fft_inverse.process_with_scratch(&mut cep_buf, &mut scratch);
            for (slot, &l) in cep_buf.iter_mut().zip(&lifter) {
                *slot = Complex::new(slot.re * inv_n * l, 0.0);
            }
            fft_forward.process_with_scratch(&mut cep_buf, &mut scratch);

            for (dst, &bin) in log_env.iter_mut().zip(&cep_buf[..=half_n]) {
                *dst = bin.re;
            }

            // Warp envelope by `formant_ratio` while keeping original bin phases.
            let warp_gain = |b: usize| -> f64 {
                let src_b = b as f64 / spec.formant_ratio;
                let warped_log = if src_b >= max_bin_f {
                    log_env[half_n]
                } else {
                    let lo = src_b.floor() as usize;
                    let frac = src_b - lo as f64;
                    let hi = (lo + 1).min(half_n);
                    log_env[lo] + (log_env[hi] - log_env[lo]) * frac
                };
                (warped_log - log_env[b])
                    .clamp(-MAX_LOG_GAIN, MAX_LOG_GAIN)
                    .exp()
            };

            let g0 = warp_gain(0);
            spec_buf[0] = Complex::new(spec_buf[0].re * g0, 0.0);
            let g_nyq = warp_gain(half_n);
            spec_buf[half_n] = Complex::new(spec_buf[half_n].re * g_nyq, 0.0);

            for b in 1..half_n {
                let g = warp_gain(b);
                let scaled = spec_buf[b] * g;
                spec_buf[b] = scaled;
                spec_buf[n - b] = scaled.conj();
            }

            fft_inverse.process_with_scratch(&mut spec_buf, &mut scratch);

            for (j, (&w, bin)) in window.iter().zip(&spec_buf).enumerate() {
                let sample = bin.re * inv_n * w;
                if !sample.is_finite() {
                    return Err(FormantShiftError::NonFinite);
                }
                synth_buf[out_start + j] += sample;
                synth_weight[out_start + j] += w * w;
            }
        }

        let mut out_channel = Vec::new();
        out_channel
            .try_reserve_exact(input_frames)
            .map_err(|_| FormantShiftError::Allocation)?;
        for i in 0..input_frames {
            let idx = pad_left + i;
            let weight = synth_weight[idx];
            let value = if weight > 0.0 {
                synth_buf[idx] / weight
            } else {
                0.0
            };
            if !value.is_finite() {
                return Err(FormantShiftError::NonFinite);
            }
            let sample = Sample::from_f64(value).ok_or(FormantShiftError::NonFinite)?;
            out_channel.push(sample);
        }
        channels.push(out_channel);
    }

    AudioBuffer::from_channels(channels).map_err(|_| FormantShiftError::Allocation)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{AnalysisWindow, spectrum};
    use crate::{
        AudioGraph, AudioOp, GlottalPulseLfSpec, GraphError, MemoryRenderCache, Reproducibility,
        ResonatorBankSpec, ResonatorMode, SineSpec, glottal_pulse_lf, resonator_bank, sine,
    };
    use functone_core::{FrameCount, FramePosition, FrameRange, PositionedAudio};
    use std::sync::Arc;

    fn sample_rate() -> SampleRate {
        SampleRate::new(48_000).unwrap()
    }

    fn band_peak(
        spec_data: &crate::analysis::SpectrumData,
        rate: SampleRate,
        fft_size: usize,
        low_hz: f64,
        high_hz: f64,
    ) -> (f64, f64) {
        let bin_hz = rate.get() as f64 / fft_size as f64;
        let low_bin = (low_hz / bin_hz).floor().max(1.0) as usize;
        let high_bin = (high_hz / bin_hz).ceil() as usize;
        let (bin, mag) = (low_bin..=high_bin)
            .map(|b| (b, spec_data.magnitudes[b]))
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .unwrap();
        (bin as f64 * bin_hz, mag)
    }

    #[test]
    fn shifts_formant_envelope_peak_from_730hz_to_1095hz_while_preserving_110hz_pitch() {
        let rate = sample_rate();
        let frames = 24_000_u64;
        // Synthesized vowel: LF glottal-flow derivative at 110 Hz through F1 = 730 Hz resonator.
        let glottal = glottal_pulse_lf(GlottalPulseLfSpec {
            frequency_hz: 110.0,
            peak_phase: 0.4,
            closure_phase: 0.55,
            return_phase: 0.04,
            amplitude: Sample::from_f64(0.1).unwrap(),
            phase_cycles: 0.0,
            frames: FrameCount::new(frames),
            sample_rate: rate,
        })
        .unwrap();
        let vowel = resonator_bank(
            &glottal,
            &ResonatorBankSpec {
                modes: vec![ResonatorMode {
                    frequency_hz: 730.0,
                    damping_rate_per_second: core::f64::consts::PI * 90.0,
                    amplitude: 1.0,
                }],
                sample_rate: rate,
            },
        )
        .unwrap();

        let shifted = formant_shift(
            &vowel,
            FormantShiftSpec {
                formant_ratio: 1.5,
                window_frames: 2_048,
                sample_rate: rate,
            },
        )
        .unwrap();
        assert_eq!(shifted.frame_count(), frames as usize);

        let fft_size = 16_384;
        let bin_hz = rate.get() as f64 / fft_size as f64;
        let range = FrameRange::new(
            FramePosition::new(4_096),
            FramePosition::new(4_096 + 16_384),
        )
        .unwrap();

        let in_audio = PositionedAudio::new(FramePosition::new(0), vowel.clone()).unwrap();
        let in_spec = spectrum(
            &in_audio,
            rate,
            0,
            Some(range),
            fft_size,
            AnalysisWindow::PeriodicHann,
        )
        .unwrap();
        let out_audio = PositionedAudio::new(FramePosition::new(0), shifted).unwrap();
        let out_spec = spectrum(
            &out_audio,
            rate,
            0,
            Some(range),
            fft_size,
            AnalysisWindow::PeriodicHann,
        )
        .unwrap();

        // Sanity check input F1 peak near 730 Hz (7th harmonic of 110 Hz = 770 Hz, 6th = 660 Hz).
        let (in_peak_hz, _) = band_peak(&in_spec, rate, fft_size, 200.0, 2_000.0);
        assert!(
            (in_peak_hz - 730.0).abs() <= 60.0,
            "expected input formant peak near 730 Hz, got {in_peak_hz} Hz"
        );

        // Fundamental pitch remains at 110 Hz (and NOT shifted to 165 Hz).
        let (f0_hz, f0_mag) = band_peak(&out_spec, rate, fft_size, 80.0, 145.0);
        let (_, between_mag) = band_peak(&out_spec, rate, fft_size, 150.0, 185.0);
        assert!(
            (f0_hz - 110.0).abs() <= bin_hz * 1.5,
            "expected preserved fundamental at 110 Hz, got {f0_hz} Hz"
        );
        assert!(
            f0_mag > between_mag * 5.0,
            "expected harmonic at 110 Hz rather than shifted 165 Hz: f0={f0_mag}, 165Hz={between_mag}"
        );

        // Dominant envelope peak moves from 730 Hz (7th harmonic 770 Hz) to ~1095 Hz
        // (10th/11th harmonic of 110 Hz: 1100–1210 Hz, since 770 * 1.5 = 1155 Hz).
        let (out_peak_hz, out_peak_mag) = band_peak(&out_spec, rate, fft_size, 200.0, 2_000.0);
        let (_, old_f1_mag) = band_peak(&out_spec, rate, fft_size, 640.0, 800.0);
        assert!(
            (out_peak_hz - 1_095.0).abs() <= 125.0,
            "expected shifted formant peak near 1095 Hz, got {out_peak_hz} Hz"
        );
        assert!(
            out_peak_mag > old_f1_mag * 1.5,
            "expected new ~1095 Hz formant peak ({out_peak_mag}) to dominate old 730 Hz region ({old_f1_mag})"
        );

        // Downward formant shift (0.65x) moves F1 peak down toward ~475 Hz while keeping 110 Hz pitch.
        let shifted_down = formant_shift(
            &vowel,
            FormantShiftSpec {
                formant_ratio: 0.65,
                window_frames: 2_048,
                sample_rate: rate,
            },
        )
        .unwrap();
        let down_audio = PositionedAudio::new(FramePosition::new(0), shifted_down).unwrap();
        let down_spec = spectrum(
            &down_audio,
            rate,
            0,
            Some(range),
            fft_size,
            AnalysisWindow::PeriodicHann,
        )
        .unwrap();
        let (down_f0_hz, _) = band_peak(&down_spec, rate, fft_size, 80.0, 145.0);
        assert!(
            (down_f0_hz - 110.0).abs() <= bin_hz * 1.5,
            "expected preserved 110 Hz pitch on downward shift, got {down_f0_hz} Hz"
        );
        let (down_peak_hz, down_peak_mag) = band_peak(&down_spec, rate, fft_size, 200.0, 2_000.0);
        let (_, down_old_f1_mag) = band_peak(&down_spec, rate, fft_size, 640.0, 800.0);
        assert!(
            (down_peak_hz - 474.5).abs() <= 125.0,
            "expected downward shifted formant peak near 475 Hz, got {down_peak_hz} Hz"
        );
        assert!(
            down_peak_mag > down_old_f1_mag * 1.5,
            "expected shifted ~475 Hz formant peak ({down_peak_mag}) to dominate old 730 Hz region ({down_old_f1_mag})"
        );
    }

    #[test]
    fn unity_ratio_preserves_waveform_frame_count_silence_and_multichannel_independence() {
        let rate = sample_rate();
        let tone = sine(SineSpec {
            frequency_hz: 440.0,
            amplitude: Sample::from_f64(0.6).unwrap(),
            frames: FrameCount::new(4_096),
            sample_rate: rate,
            phase_cycles: 0.0,
        })
        .unwrap();

        let unity = formant_shift(
            &tone,
            FormantShiftSpec {
                formant_ratio: 1.0,
                window_frames: 1_024,
                sample_rate: rate,
            },
        )
        .unwrap();
        let max_err = tone
            .channel(0)
            .unwrap()
            .iter()
            .zip(unity.channel(0).unwrap())
            .map(|(a, b)| (a.to_f64() - b.to_f64()).abs())
            .fold(0.0_f64, f64::max);
        assert!(
            max_err < 1e-6,
            "expected formant_ratio=1.0 to reconstruct input cleanly, max_err={max_err}"
        );

        // Exact frame count and exact silence preservation across lengths and ratios.
        for frames in [0_usize, 1, 100, 1_000, 3_333] {
            let silent = AudioBuffer::silence(2, frames).unwrap();
            for ratio in [0.6, 1.0, 1.5, 2.0] {
                let out = formant_shift(
                    &silent,
                    FormantShiftSpec {
                        formant_ratio: ratio,
                        window_frames: 512,
                        sample_rate: rate,
                    },
                )
                .unwrap();
                assert_eq!(out.channel_count(), 2);
                assert_eq!(out.frame_count(), frames);
                assert_eq!(out, silent);
            }
        }

        // Multichannel independence.
        let silence_ch = vec![Sample::SILENCE; 4_096];
        let stereo =
            AudioBuffer::from_channels(vec![tone.channel(0).unwrap().to_vec(), silence_ch.clone()])
                .unwrap();
        let spec = FormantShiftSpec {
            formant_ratio: 1.4,
            window_frames: 1_024,
            sample_rate: rate,
        };
        let stereo_out = formant_shift(&stereo, spec).unwrap();
        let mono_out = formant_shift(&tone, spec).unwrap();
        assert_eq!(stereo_out.channel(0).unwrap(), mono_out.channel(0).unwrap());
        assert_eq!(stereo_out.channel(1).unwrap(), silence_ch.as_slice());
    }

    #[test]
    fn rejects_invalid_parameters() {
        let rate = sample_rate();
        let input = AudioBuffer::from_channels(vec![vec![Sample::ONE; 512]]).unwrap();
        let empty = AudioBuffer::silence(1, 0).unwrap();

        for bad_ratio in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1.0, 0.0] {
            let spec = FormantShiftSpec {
                formant_ratio: bad_ratio,
                window_frames: 512,
                sample_rate: rate,
            };
            assert_eq!(
                formant_shift(&input, spec),
                Err(FormantShiftError::InvalidFormantRatio)
            );
            assert_eq!(
                formant_shift(&empty, spec),
                Err(FormantShiftError::InvalidFormantRatio)
            );
        }

        for bad_window in [0, 1, 64, 128, 255, 257, 300, 1_000] {
            let spec = FormantShiftSpec {
                formant_ratio: 1.2,
                window_frames: bad_window,
                sample_rate: rate,
            };
            assert_eq!(
                formant_shift(&input, spec),
                Err(FormantShiftError::InvalidWindowFrames)
            );
            assert_eq!(
                formant_shift(&empty, spec),
                Err(FormantShiftError::InvalidWindowFrames)
            );
        }
    }

    #[test]
    fn graph_node_preserves_position_is_pure_and_caches_by_all_parameters() {
        let rate = sample_rate();
        let glottal = glottal_pulse_lf(GlottalPulseLfSpec {
            frequency_hz: 110.0,
            peak_phase: 0.4,
            closure_phase: 0.55,
            return_phase: 0.04,
            amplitude: Sample::from_f64(0.1).unwrap(),
            phase_cycles: 0.0,
            frames: FrameCount::new(4_096),
            sample_rate: rate,
        })
        .unwrap();
        let vowel = resonator_bank(
            &glottal,
            &ResonatorBankSpec {
                modes: vec![ResonatorMode {
                    frequency_hz: 730.0,
                    damping_rate_per_second: core::f64::consts::PI * 90.0,
                    amplitude: 1.0,
                }],
                sample_rate: rate,
            },
        )
        .unwrap();
        let source = Arc::new(PositionedAudio::new(FramePosition::new(-18), vowel).unwrap());
        let spec = FormantShiftSpec {
            formant_ratio: 1.5,
            window_frames: 1_024,
            sample_rate: rate,
        };

        let mut graph = AudioGraph::default();
        assert_eq!(
            graph.add_node(2, AudioOp::FormantShift(spec), 0, 1),
            Err(GraphError::InvalidPort)
        );
        assert_eq!(
            graph.add_node(2, AudioOp::FormantShift(spec), 2, 1),
            Err(GraphError::InvalidPort)
        );
        graph
            .add_node(1, AudioOp::Source(source.clone()), 0, 1)
            .unwrap();
        graph
            .add_node(2, AudioOp::FormantShift(spec), 1, 1)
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
        assert_eq!(uncached.start(), FramePosition::new(-18));
        assert_eq!(
            uncached.buffer(),
            &formant_shift(source.buffer(), spec).unwrap()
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
            FormantShiftSpec {
                formant_ratio: 0.75,
                ..spec
            },
            FormantShiftSpec {
                window_frames: 2_048,
                ..spec
            },
            FormantShiftSpec {
                sample_rate: SampleRate::new(44_100).unwrap(),
                ..spec
            },
        ];
        for variant in variants {
            let mut g = AudioGraph::default();
            g.add_node(1, AudioOp::Source(source.clone()), 0, 1)
                .unwrap();
            g.add_node(2, AudioOp::FormantShift(variant), 1, 1).unwrap();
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
                AudioOp::FormantShift(FormantShiftSpec {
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
