//! Channel vocoder effect using a logarithmically spaced biquad bandpass filter
//! bank with per-frame voiced/unvoiced (sibilance/fricative) noise-carrier
//! crossfading.
//!
//! # Voiced / unvoiced estimation
//!
//! When `unvoiced_mix > 0.0`, each modulator channel is analyzed per frame to
//! estimate an unvoicedness ratio `uv[n]` in `[0.0, 1.0]` (`0.0` = fully voiced,
//! `1.0` = fully unvoiced):
//! 1. A one-pole DC blocker (`30 Hz`) removes DC bias (important for unipolar
//!    glottal pulses) to yield `x_ac[n]`.
//! 2. Two sample-rate-independent frequency-activity features are tracked via
//!    one-pole smoothing (`15 ms` time constant):
//!    - **RMS spectral frequency** derived from first-order difference energy:
//!      `hf = LP((x_ac[n] - x_ac[n-1])^2) / (4 * LP(x_ac[n]^2) + eps)`,
//!      `f_rms = (sample_rate / π) * asin(sqrt(clamp(hf, 0, 1)))`
//!      (equals `f` Hz for a pure sine of frequency `f`, ~`12 kHz` for 48 kHz
//!      white noise, and `< 1.5 kHz` for voiced vowels).
//!    - **Zero-crossing rate** in Hz:
//!      `zcr_hz = 0.5 * sample_rate * LP(sign_changed(x_ac[n], x_ac[n-1]))`.
//! 3. Their mean `feature_hz = 0.5 * (f_rms + zcr_hz)` is mapped linearly across
//!    `[2,500 Hz, 5,500 Hz]` (clamped below `0.45 * nyquist` at low sample
//!    rates) into `[0.0, 1.0]` (gated to `0.0` on silence) and temporally
//!    smoothed (`15 ms` one-pole low-pass) to avoid switching clicks.
//!
//! Each synthesis band crossfades between the voiced carrier and a
//! seed-deterministic SplitMix64 white-noise carrier filtered through the same
//! bandpass bank:
//! `band_out[n] = env[n] * ((1 - eff_uv) * carrier_band[n] + eff_uv * noise_band[n])`,
//! where `eff_uv = unvoiced_mix * uv[n]`. Setting `unvoiced_mix = 0.0` disables
//! noise injection completely and matches the voiced-only channel vocoder.

use crate::{BiquadKind, BiquadSpec, ControlSignal, DynamicsError, biquad, white_noise};
use functone_core::{AudioBuffer, FrameCount, FramePosition, PositionedAudio, Sample, SampleRate};

/// DC-blocker cutoff in Hz for voiced/unvoiced feature extraction.
const UV_DC_BLOCK_HZ: f64 = 30.0;
/// One-pole smoothing time constant in seconds for UV features and `uv[n]`.
const UV_SMOOTH_SECONDS: f64 = 0.015;
/// Lower threshold in Hz below which `uv_raw` is `0.0` (voiced speech/vowels).
const UV_LOW_HZ: f64 = 2_500.0;
/// Upper threshold in Hz above which `uv_raw` is `1.0` (fricatives/unvoiced noise).
const UV_HIGH_HZ: f64 = 5_500.0;
/// Minimum smoothed AC energy below which the modulator is treated as silent (`uv = 0`).
const UV_ENERGY_FLOOR: f64 = 1e-18;

/// Parameters for a multichannel channel vocoder with optional unvoiced
/// consonant (fricative) noise-carrier crossfade.
///
/// The modulator is analyzed through `bands` logarithmically spaced RBJ
/// `BiquadKind::BandPass` filters spanning `[lowest_hz, highest_hz]`. Each
/// band's full-wave rectified envelope (calibrated by `π / 2` for unit sine
/// tracking and smoothed by a one-pole low-pass with time constant
/// `envelope_seconds`) modulates the corresponding bandpass-filtered carrier
/// band (crossfaded toward a bandpass-filtered SplitMix64 white-noise carrier
/// according to `unvoiced_mix * uv[n]`), and all bands are summed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VocoderSpec {
    /// Number of filter-bank bands (`>= 1`).
    pub bands: usize,
    /// Lowest band center frequency in Hz (`0 < lowest_hz < highest_hz < sample_rate / 2`).
    pub lowest_hz: f64,
    /// Highest band center frequency in Hz (`lowest_hz < highest_hz < sample_rate / 2`).
    pub highest_hz: f64,
    /// Bandpass quality factor (`Q > 0.0`).
    pub q: f64,
    /// Envelope-follower one-pole smoothing time constant in seconds (`> 0.0`).
    pub envelope_seconds: f64,
    /// Explicit SplitMix64 PRNG seed for the unvoiced white-noise carrier.
    pub seed: u64,
    /// Maximum unvoiced noise-carrier replacement ratio in `[0.0, 1.0]`.
    /// `0.0` disables noise injection entirely (classic voiced-only vocoder).
    pub unvoiced_mix: f64,
    /// Explicit sample rate.
    pub sample_rate: SampleRate,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VocoderError {
    InvalidBands,
    InvalidFrequencyRange,
    InvalidQ,
    InvalidEnvelope,
    InvalidUnvoicedMix,
    ChannelMismatch,
    NonFinite,
    Allocation,
}

impl core::fmt::Display for VocoderError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for VocoderError {}

fn next_splitmix64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut word = *state;
    word = (word ^ (word >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    word = (word ^ (word >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    word ^= word >> 31;
    word
}

fn band_center_frequency(spec: VocoderSpec, band_index: usize) -> f64 {
    if spec.bands == 1 {
        (spec.lowest_hz * spec.highest_hz).sqrt()
    } else {
        let ratio = spec.highest_hz / spec.lowest_hz;
        let t = band_index as f64 / (spec.bands - 1) as f64;
        spec.lowest_hz * ratio.powf(t)
    }
}

/// Estimates per-frame unvoicedness `uv[n]` in `[0.0, 1.0]` for one modulator
/// channel using smoothed RMS spectral frequency and zero-crossing rate.
fn estimate_uv_curve(source: &[Sample], rate: f64) -> Result<Vec<f64>, VocoderError> {
    let frames = source.len();
    let mut uv = Vec::new();
    uv.try_reserve_exact(frames)
        .map_err(|_| VocoderError::Allocation)?;

    let nyquist = rate / 2.0;
    let high_hz = UV_HIGH_HZ.min(nyquist * 0.45);
    let low_hz = UV_LOW_HZ.min(high_hz * 0.5);
    let span_hz = (high_hz - low_hz).max(1.0);

    let dc_r = (-core::f64::consts::TAU * UV_DC_BLOCK_HZ / rate).exp();
    let smooth_coeff = (-1.0 / (UV_SMOOTH_SECONDS * rate)).exp();
    let smooth_step = 1.0 - smooth_coeff;

    let mut prev_raw = 0.0_f64;
    let mut prev_ac = 0.0_f64;
    let mut lp_energy = 0.0_f64;
    let mut lp_diff_energy = 0.0_f64;
    let mut lp_zcr = 0.0_f64;
    let mut uv_smooth = 0.0_f64;

    for &sample in source {
        let raw = sample.to_f64();
        let ac = raw - prev_raw + dc_r * prev_ac;
        let diff = ac - prev_ac;
        let zc = if (ac >= 0.0) != (prev_ac >= 0.0) {
            1.0
        } else {
            0.0
        };

        lp_energy = smooth_coeff * lp_energy + smooth_step * (ac * ac);
        lp_diff_energy = smooth_coeff * lp_diff_energy + smooth_step * (diff * diff);
        lp_zcr = smooth_coeff * lp_zcr + smooth_step * zc;

        let uv_raw = if lp_energy <= UV_ENERGY_FLOOR {
            0.0
        } else {
            let hf = (lp_diff_energy / (4.0 * lp_energy + UV_ENERGY_FLOOR)).clamp(0.0, 1.0);
            let f_rms = (rate / core::f64::consts::PI) * hf.sqrt().asin();
            let zcr_hz = 0.5 * rate * lp_zcr;
            let feature_hz = 0.5 * (f_rms + zcr_hz);
            ((feature_hz - low_hz) / span_hz).clamp(0.0, 1.0)
        };

        uv_smooth = smooth_coeff * uv_smooth + smooth_step * uv_raw;
        if !uv_smooth.is_finite() {
            return Err(VocoderError::NonFinite);
        }
        uv.push(uv_smooth);

        prev_raw = raw;
        prev_ac = ac;
    }

    Ok(uv)
}

/// Applies channel vocoding from `modulator` onto `carrier`, processing each
/// channel independently.
///
/// Output frame count matches `modulator.frame_count()`: shorter carriers are
/// zero-padded and longer carriers are truncated. Modulator and carrier must
/// have identical channel counts. When `spec.unvoiced_mix > 0.0`, per-frame
/// voiced/unvoiced estimation crossfades unvoiced segments toward a
/// SplitMix64 white-noise carrier filtered through the same bandpass bank.
/// Floating-point bandpass filtering, envelope following, UV estimation, and
/// band summation classify this operation as `Pure`. Each output sample is
/// quantized once to signed Q4.28 using ties-to-even rounding and saturation.
pub fn vocoder(
    modulator: &AudioBuffer,
    carrier: &AudioBuffer,
    spec: VocoderSpec,
) -> Result<AudioBuffer, VocoderError> {
    let rate = spec.sample_rate.get() as f64;
    let nyquist = rate / 2.0;

    if spec.bands == 0 {
        return Err(VocoderError::InvalidBands);
    }
    if !spec.lowest_hz.is_finite()
        || !spec.highest_hz.is_finite()
        || spec.lowest_hz <= 0.0
        || spec.lowest_hz >= spec.highest_hz
        || spec.highest_hz >= nyquist
    {
        return Err(VocoderError::InvalidFrequencyRange);
    }
    if !spec.q.is_finite() || spec.q <= 0.0 {
        return Err(VocoderError::InvalidQ);
    }
    if !spec.envelope_seconds.is_finite() || spec.envelope_seconds <= 0.0 {
        return Err(VocoderError::InvalidEnvelope);
    }
    if !spec.unvoiced_mix.is_finite() || !(0.0..=1.0).contains(&spec.unvoiced_mix) {
        return Err(VocoderError::InvalidUnvoicedMix);
    }

    let channel_count = modulator.channel_count();
    if carrier.channel_count() != channel_count {
        return Err(VocoderError::ChannelMismatch);
    }

    let frames = modulator.frame_count();
    if frames == 0 {
        return AudioBuffer::silence(channel_count, 0).map_err(|_| VocoderError::Allocation);
    }

    // Align carrier length to modulator frame count (zero-pad if shorter, truncate if longer).
    let mut aligned_carrier_channels = Vec::new();
    aligned_carrier_channels
        .try_reserve_exact(channel_count)
        .map_err(|_| VocoderError::Allocation)?;
    for channel_index in 0..channel_count {
        let src = carrier
            .channel(channel_index)
            .ok_or(VocoderError::Allocation)?;
        let mut aligned = Vec::new();
        aligned
            .try_reserve_exact(frames)
            .map_err(|_| VocoderError::Allocation)?;
        let copy_len = src.len().min(frames);
        aligned.extend_from_slice(&src[..copy_len]);
        aligned.resize(frames, Sample::SILENCE);
        aligned_carrier_channels.push(aligned);
    }
    let aligned_carrier = AudioBuffer::from_channels(aligned_carrier_channels)
        .map_err(|_| VocoderError::Allocation)?;

    let modulator_pos = PositionedAudio::new(FramePosition::new(0), modulator.clone())
        .ok_or(VocoderError::Allocation)?;
    let carrier_pos = PositionedAudio::new(FramePosition::new(0), aligned_carrier)
        .ok_or(VocoderError::Allocation)?;

    // Build unvoiced noise carrier and per-channel UV curves only when unvoiced_mix > 0.
    let use_unvoiced = spec.unvoiced_mix > 0.0;
    let (noise_pos, uv_curves) = if use_unvoiced {
        let frame_count = FrameCount::new(frames as u64);
        let mut noise_channels = Vec::new();
        noise_channels
            .try_reserve_exact(channel_count)
            .map_err(|_| VocoderError::Allocation)?;
        let mut curves = Vec::new();
        curves
            .try_reserve_exact(channel_count)
            .map_err(|_| VocoderError::Allocation)?;

        for channel_index in 0..channel_count {
            let mod_ch = modulator
                .channel(channel_index)
                .ok_or(VocoderError::Allocation)?;
            curves.push(estimate_uv_curve(mod_ch, rate)?);

            let mut seed_state = spec
                .seed
                .wrapping_add((channel_index as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15));
            let ch_seed = next_splitmix64(&mut seed_state);
            let raw_noise =
                white_noise(ch_seed, frame_count).map_err(|_| VocoderError::Allocation)?;
            let raw_ch = raw_noise.channel(0).ok_or(VocoderError::Allocation)?;
            // Scale raw i32 noise ([-8.0, 8.0) in Q4.28) into unit [-1.0, 1.0) range.
            let mut norm_ch = Vec::new();
            norm_ch
                .try_reserve_exact(frames)
                .map_err(|_| VocoderError::Allocation)?;
            for &s in raw_ch {
                norm_ch.push(Sample::from_raw(s.raw() >> 3));
            }
            noise_channels.push(norm_ch);
        }
        let noise_buf =
            AudioBuffer::from_channels(noise_channels).map_err(|_| VocoderError::Allocation)?;
        let noise_p = PositionedAudio::new(FramePosition::new(0), noise_buf)
            .ok_or(VocoderError::Allocation)?;
        (Some(noise_p), curves)
    } else {
        (None, Vec::new())
    };

    let q_ctrl = ControlSignal::constant(spec.q).map_err(|_| VocoderError::InvalidQ)?;
    let gain_ctrl = ControlSignal::constant(0.0).map_err(|_| VocoderError::NonFinite)?;
    let slope_ctrl = ControlSignal::constant(1.0).map_err(|_| VocoderError::NonFinite)?;
    let bp_spec = BiquadSpec {
        kind: BiquadKind::BandPass,
        sample_rate: spec.sample_rate,
    };

    let mut accum = Vec::new();
    accum
        .try_reserve_exact(channel_count)
        .map_err(|_| VocoderError::Allocation)?;
    for _ in 0..channel_count {
        let mut ch = Vec::new();
        ch.try_reserve_exact(frames)
            .map_err(|_| VocoderError::Allocation)?;
        ch.resize(frames, 0.0_f64);
        accum.push(ch);
    }

    let env_coeff = (-1.0 / (spec.envelope_seconds * rate)).exp();
    if !env_coeff.is_finite() {
        return Err(VocoderError::InvalidEnvelope);
    }
    let env_step = 1.0 - env_coeff;

    let map_biquad_err = |err| match err {
        DynamicsError::InvalidParameter => VocoderError::InvalidFrequencyRange,
        DynamicsError::NonFinite => VocoderError::NonFinite,
        DynamicsError::PositionOverflow | DynamicsError::Allocation => VocoderError::Allocation,
    };

    for band_index in 0..spec.bands {
        let center_hz = band_center_frequency(spec, band_index);
        let freq_ctrl =
            ControlSignal::constant(center_hz).map_err(|_| VocoderError::InvalidFrequencyRange)?;

        let mod_band = biquad(
            &modulator_pos,
            &freq_ctrl,
            &q_ctrl,
            &gain_ctrl,
            &slope_ctrl,
            bp_spec,
        )
        .map_err(map_biquad_err)?;
        let car_band = biquad(
            &carrier_pos,
            &freq_ctrl,
            &q_ctrl,
            &gain_ctrl,
            &slope_ctrl,
            bp_spec,
        )
        .map_err(map_biquad_err)?;
        let noise_band = match &noise_pos {
            Some(np) => Some(
                biquad(np, &freq_ctrl, &q_ctrl, &gain_ctrl, &slope_ctrl, bp_spec)
                    .map_err(map_biquad_err)?,
            ),
            None => None,
        };

        for (channel_index, acc_ch) in accum.iter_mut().enumerate() {
            let mod_ch = mod_band
                .buffer()
                .channel(channel_index)
                .ok_or(VocoderError::Allocation)?;
            let car_ch = car_band
                .buffer()
                .channel(channel_index)
                .ok_or(VocoderError::Allocation)?;

            let mut env = 0.0_f64;
            if let Some(nb) = &noise_band {
                let noise_ch = nb
                    .buffer()
                    .channel(channel_index)
                    .ok_or(VocoderError::Allocation)?;
                let uv_ch = &uv_curves[channel_index];
                for n in 0..frames {
                    let rectified = mod_ch[n].to_f64().abs() * core::f64::consts::FRAC_PI_2;
                    env = env_coeff * env + env_step * rectified;
                    let eff_uv = spec.unvoiced_mix * uv_ch[n];
                    let blended =
                        (1.0 - eff_uv) * car_ch[n].to_f64() + eff_uv * noise_ch[n].to_f64();
                    let term = env * blended;
                    if !env.is_finite() || !term.is_finite() {
                        return Err(VocoderError::NonFinite);
                    }
                    acc_ch[n] += term;
                }
            } else {
                for n in 0..frames {
                    let rectified = mod_ch[n].to_f64().abs() * core::f64::consts::FRAC_PI_2;
                    env = env_coeff * env + env_step * rectified;
                    let term = env * car_ch[n].to_f64();
                    if !env.is_finite() || !term.is_finite() {
                        return Err(VocoderError::NonFinite);
                    }
                    acc_ch[n] += term;
                }
            }
        }
    }

    let mut out_channels = Vec::new();
    out_channels
        .try_reserve_exact(channel_count)
        .map_err(|_| VocoderError::Allocation)?;
    for acc_ch in accum {
        let mut out_ch = Vec::new();
        out_ch
            .try_reserve_exact(frames)
            .map_err(|_| VocoderError::Allocation)?;
        for value in acc_ch {
            if !value.is_finite() {
                return Err(VocoderError::NonFinite);
            }
            let sample = Sample::from_f64(value).ok_or(VocoderError::NonFinite)?;
            out_ch.push(sample);
        }
        out_channels.push(out_ch);
    }

    AudioBuffer::from_channels(out_channels).map_err(|_| VocoderError::Allocation)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{AnalysisWindow, Measurement, level_statistics, spectrum};
    use crate::{
        AudioGraph, AudioOp, Formant, FormantKeyframe, FormantSynthSpec, GraphError,
        MemoryRenderCache, Reproducibility, SineSpec, formant_synth, sine, white_noise,
    };
    use functone_core::{FrameCount, FrameRange};
    use std::sync::Arc;

    fn sample_rate() -> SampleRate {
        SampleRate::new(48_000).unwrap()
    }

    fn base_spec() -> VocoderSpec {
        VocoderSpec {
            bands: 8,
            lowest_hz: 200.0,
            highest_hz: 6_400.0,
            q: 6.0,
            envelope_seconds: 0.015,
            seed: 42,
            unvoiced_mix: 0.0,
            sample_rate: sample_rate(),
        }
    }

    fn rms_linear(audio: &PositionedAudio, range: FrameRange) -> f64 {
        let stats = level_statistics(audio, Some(range)).unwrap();
        match stats.channels[0].rms_linear {
            Measurement::Finite(value) => value,
            other => panic!("expected finite RMS, got {other:?}"),
        }
    }

    fn unit_noise(seed: u64, frames: u64) -> AudioBuffer {
        let raw = white_noise(seed, FrameCount::new(frames)).unwrap();
        let scaled = raw
            .channel(0)
            .unwrap()
            .iter()
            .map(|s| Sample::from_raw(s.raw() >> 3))
            .collect();
        AudioBuffer::from_channels(vec![scaled]).unwrap()
    }

    fn sawtooth_stack(f0_hz: f64, frames: usize, rate: SampleRate) -> AudioBuffer {
        let rate_f = rate.get() as f64;
        let max_harmonic = ((rate_f * 0.45) / f0_hz).floor() as usize;
        let mut samples = Vec::with_capacity(frames);
        for n in 0..frames {
            let t = n as f64 / rate_f;
            let mut sum = 0.0_f64;
            for k in 1..=max_harmonic {
                sum += (core::f64::consts::TAU * (k as f64) * f0_hz * t).sin() / k as f64;
            }
            samples.push(Sample::from_f64(0.4 * sum).unwrap());
        }
        AudioBuffer::from_channels(vec![samples]).unwrap()
    }

    #[test]
    fn silent_modulator_produces_exact_silence_even_with_unvoiced_mix_enabled() {
        let silence = AudioBuffer::silence(1, 2_048).unwrap();
        let carrier = unit_noise(123, 2_048);

        let out_voiced = vocoder(&silence, &carrier, base_spec()).unwrap();
        assert_eq!(out_voiced, silence);

        let out_unvoiced = vocoder(
            &silence,
            &carrier,
            VocoderSpec {
                unvoiced_mix: 1.0,
                ..base_spec()
            },
        )
        .unwrap();
        assert_eq!(out_unvoiced, silence);
    }

    #[test]
    fn unvoiced_noise_burst_modulator_injects_broadband_noise_when_unvoiced_mix_is_one() {
        let rate = sample_rate();
        let fft_size = 16_384;
        let total_frames = 24_576_usize;
        // Pick an exact bin fundamental (~149.4 Hz, bin 51) for clean harmonic/inharmonic split.
        let fund_bin = 51_usize;
        let f0_hz = fund_bin as f64 * rate.get() as f64 / fft_size as f64;

        let modulator = unit_noise(77, total_frames as u64);
        let carrier = sawtooth_stack(f0_hz, total_frames, rate);
        let spec_base = VocoderSpec {
            bands: 10,
            lowest_hz: 200.0,
            highest_hz: 8_000.0,
            q: 5.0,
            envelope_seconds: 0.015,
            seed: 999,
            unvoiced_mix: 0.0,
            sample_rate: rate,
        };

        let out_0 = vocoder(&modulator, &carrier, spec_base).unwrap();
        let out_1_a = vocoder(
            &modulator,
            &carrier,
            VocoderSpec {
                unvoiced_mix: 1.0,
                ..spec_base
            },
        )
        .unwrap();
        let out_1_b = vocoder(
            &modulator,
            &carrier,
            VocoderSpec {
                unvoiced_mix: 1.0,
                ..spec_base
            },
        )
        .unwrap();
        // Deterministic for identical seed.
        assert_eq!(out_1_a, out_1_b);
        assert_ne!(out_1_a, out_0);

        // Changing seed alters unvoiced output.
        let out_1_other_seed = vocoder(
            &modulator,
            &carrier,
            VocoderSpec {
                unvoiced_mix: 1.0,
                seed: 1_000,
                ..spec_base
            },
        )
        .unwrap();
        assert_ne!(out_1_a, out_1_other_seed);

        let range = FrameRange::new(
            FramePosition::new(4_096),
            FramePosition::new(4_096 + fft_size as i64),
        )
        .unwrap();
        let inharmonic_energy = |buf: AudioBuffer| {
            let audio = PositionedAudio::new(FramePosition::new(0), buf).unwrap();
            let spec_data = spectrum(
                &audio,
                rate,
                0,
                Some(range),
                fft_size,
                AnalysisWindow::PeriodicHann,
            )
            .unwrap();
            // Energy outside ±4-bin guard around integer multiples of `fund_bin`.
            spec_data
                .magnitudes
                .iter()
                .enumerate()
                .skip(1)
                .filter(|&(bin, _)| {
                    let rem = bin % fund_bin;
                    rem > 4 && (fund_bin - rem) > 4
                })
                .map(|(_, &m)| m * m)
                .sum::<f64>()
        };

        let non_harm_0 = inharmonic_energy(out_0);
        let non_harm_1 = inharmonic_energy(out_1_a);
        assert!(
            non_harm_1 > non_harm_0 * 5.0,
            "expected unvoiced_mix=1.0 to add strong broadband noise between carrier harmonics: mix1={non_harm_1}, mix0={non_harm_0}"
        );
    }

    #[test]
    fn voiced_glottal_vowel_modulator_keeps_uv_near_zero_and_preserves_carrier_fundamental() {
        let rate = sample_rate();
        let fft_size = 16_384;
        let total_frames = 24_576_usize;

        // Voiced vowel synthesized from Rosenberg GlottalPulse via FormantSynth.
        let vowel = formant_synth(&FormantSynthSpec {
            frequency_hz: 120.0,
            open_quotient: 0.6,
            skew: 0.7,
            amplitude: Sample::from_f64(0.15).unwrap(),
            keyframes: vec![FormantKeyframe {
                at_frame: 0,
                formants: vec![
                    Formant {
                        frequency_hz: 730.0,
                        bandwidth_hz: 90.0,
                        amplitude: 1.0,
                    },
                    Formant {
                        frequency_hz: 1_090.0,
                        bandwidth_hz: 110.0,
                        amplitude: 0.8,
                    },
                ],
            }],
            vibrato_rate_hz: 0.0,
            vibrato_depth: 0.0,
            frames: FrameCount::new(total_frames as u64),
            sample_rate: rate,
        })
        .unwrap();

        // Check UV curve directly on the steady-state voiced vowel.
        let uv_curve = estimate_uv_curve(vowel.channel(0).unwrap(), rate.get() as f64).unwrap();
        let max_steady_uv = uv_curve[4_096..].iter().copied().fold(0.0_f64, f64::max);
        assert!(
            max_steady_uv < 0.01,
            "expected voiced vowel uv pinned near 0, got max={max_steady_uv}"
        );

        // Vocode with a 200 Hz harmonic carrier: fundamental at 200 Hz is preserved.
        let carrier = sawtooth_stack(200.0, total_frames, rate);
        let spec_voiced = VocoderSpec {
            bands: 8,
            lowest_hz: 200.0,
            highest_hz: 6_400.0,
            q: 6.0,
            envelope_seconds: 0.015,
            seed: 42,
            unvoiced_mix: 0.0,
            sample_rate: rate,
        };
        let out_0 = vocoder(&vowel, &carrier, spec_voiced).unwrap();
        let out_1 = vocoder(
            &vowel,
            &carrier,
            VocoderSpec {
                unvoiced_mix: 1.0,
                ..spec_voiced
            },
        )
        .unwrap();

        let range = FrameRange::new(
            FramePosition::new(4_096),
            FramePosition::new(4_096 + fft_size as i64),
        )
        .unwrap();
        let bin_hz = rate.get() as f64 / fft_size as f64;
        let f0_bin = (200.0 / bin_hz).round() as usize;

        let spec_0 = spectrum(
            &PositionedAudio::new(FramePosition::new(0), out_0).unwrap(),
            rate,
            0,
            Some(range),
            fft_size,
            AnalysisWindow::PeriodicHann,
        )
        .unwrap();
        let spec_1 = spectrum(
            &PositionedAudio::new(FramePosition::new(0), out_1).unwrap(),
            rate,
            0,
            Some(range),
            fft_size,
            AnalysisWindow::PeriodicHann,
        )
        .unwrap();

        let f0_mag_0 = spec_0.magnitudes[f0_bin - 2..=f0_bin + 2]
            .iter()
            .copied()
            .fold(0.0_f64, f64::max);
        let f0_mag_1 = spec_1.magnitudes[f0_bin - 2..=f0_bin + 2]
            .iter()
            .copied()
            .fold(0.0_f64, f64::max);
        assert!(f0_mag_0 > 1e-3);
        assert!(
            (f0_mag_1 - f0_mag_0).abs() / f0_mag_0 < 0.02,
            "expected carrier fundamental preserved on voiced vowel: mix0={f0_mag_0}, mix1={f0_mag_1}"
        );
    }

    #[test]
    fn modulator_equal_to_carrier_sustained_sine_approaches_input_level() {
        let rate = sample_rate();
        // Use bands = 5 spanning 200..3200 Hz => exact band centers at 200, 400, 800, 1600, 3200 Hz.
        let spec = VocoderSpec {
            bands: 5,
            lowest_hz: 200.0,
            highest_hz: 3_200.0,
            q: 8.0,
            envelope_seconds: 0.01,
            seed: 42,
            unvoiced_mix: 0.0,
            sample_rate: rate,
        };
        let tone = sine(SineSpec {
            frequency_hz: 800.0,
            amplitude: Sample::ONE,
            frames: FrameCount::new(24_000),
            sample_rate: rate,
            phase_cycles: 0.0,
        })
        .unwrap();

        let out = vocoder(&tone, &tone, spec).unwrap();
        let steady =
            FrameRange::new(FramePosition::new(8_000), FramePosition::new(24_000)).unwrap();
        let in_rms = rms_linear(
            &PositionedAudio::new(FramePosition::new(0), tone).unwrap(),
            steady,
        );
        let out_rms = rms_linear(
            &PositionedAudio::new(FramePosition::new(0), out).unwrap(),
            steady,
        );
        assert!(
            (out_rms - in_rms).abs() / in_rms < 0.1,
            "expected steady-state vocoder output near input RMS: in={in_rms}, out={out_rms}"
        );
    }

    #[test]
    fn single_band_sine_modulator_concentrates_broadband_carrier_energy_in_that_band() {
        let rate = sample_rate();
        // Band centers: 200, 400, 800, 1600, 3200 Hz. Target the 1600 Hz band.
        let spec = VocoderSpec {
            bands: 5,
            lowest_hz: 200.0,
            highest_hz: 3_200.0,
            q: 10.0,
            envelope_seconds: 0.01,
            seed: 42,
            unvoiced_mix: 0.0,
            sample_rate: rate,
        };
        let target_hz = 1_600.0;
        let frames = 20_480_u64;
        let modulator = sine(SineSpec {
            frequency_hz: target_hz,
            amplitude: Sample::ONE,
            frames: FrameCount::new(frames),
            sample_rate: rate,
            phase_cycles: 0.0,
        })
        .unwrap();
        let carrier = unit_noise(777, frames);

        let out = vocoder(&modulator, &carrier, spec).unwrap();
        let fft_size = 16_384;
        let range = FrameRange::new(
            FramePosition::new(4_096),
            FramePosition::new(4_096 + 16_384),
        )
        .unwrap();
        let audio = PositionedAudio::new(FramePosition::new(0), out).unwrap();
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
        let low_bin = ((target_hz - 300.0) / bin_hz).floor().max(1.0) as usize;
        let high_bin = ((target_hz + 300.0) / bin_hz).ceil() as usize;
        let in_band: f64 = spec_data.magnitudes[low_bin..=high_bin]
            .iter()
            .map(|m| m * m)
            .sum();
        let total: f64 = spec_data.magnitudes[1..].iter().map(|m| m * m).sum();
        let ratio = in_band / total;
        assert!(
            ratio > 0.75,
            "expected output energy concentrated around {target_hz} Hz, got ratio {ratio}"
        );
    }

    #[test]
    fn output_level_tracks_modulator_amplitude_change_and_carrier_length_mismatch() {
        let rate = sample_rate();
        let spec = VocoderSpec {
            bands: 5,
            lowest_hz: 200.0,
            highest_hz: 3_200.0,
            q: 8.0,
            envelope_seconds: 0.01,
            seed: 42,
            unvoiced_mix: 0.0,
            sample_rate: rate,
        };
        let total = 36_000_usize;
        let mid = total / 2;
        let mut mod_samples = Vec::with_capacity(total);
        for n in 0..total {
            let amp = if n < mid { 1.0 } else { 0.25 };
            let phase = core::f64::consts::TAU * 800.0 * n as f64 / rate.get() as f64;
            mod_samples.push(Sample::from_f64(amp * phase.sin()).unwrap());
        }
        let modulator = AudioBuffer::from_channels(vec![mod_samples]).unwrap();
        let carrier = sine(SineSpec {
            frequency_hz: 800.0,
            amplitude: Sample::ONE,
            frames: FrameCount::new(total as u64),
            sample_rate: rate,
            phase_cycles: 0.0,
        })
        .unwrap();

        let out = vocoder(&modulator, &carrier, spec).unwrap();
        let audio = PositionedAudio::new(FramePosition::new(0), out).unwrap();
        let first_rms = rms_linear(
            &audio,
            FrameRange::new(FramePosition::new(6_000), FramePosition::new(16_000)).unwrap(),
        );
        let second_rms = rms_linear(
            &audio,
            FrameRange::new(FramePosition::new(24_000), FramePosition::new(34_000)).unwrap(),
        );
        let ratio = second_rms / first_rms;
        assert!(
            (ratio - 0.25).abs() < 0.05,
            "expected output RMS to track 0.25x modulator step: first={first_rms}, second={second_rms}, ratio={ratio}"
        );

        // Shorter carrier is zero-padded; longer carrier is truncated to modulator length.
        let short_car = unit_noise(1, 512);
        let long_car = unit_noise(1, 4_096);
        let mod_1024 = unit_noise(2, 1_024);
        let out_short = vocoder(&mod_1024, &short_car, spec).unwrap();
        let out_long = vocoder(&mod_1024, &long_car, spec).unwrap();
        assert_eq!(out_short.frame_count(), 1_024);
        assert_eq!(out_long.frame_count(), 1_024);

        // Multichannel inputs are processed independently per channel, and bands == 1 works.
        let mono_a = unit_noise(31, 512);
        let mono_b = unit_noise(32, 512);
        let silence = AudioBuffer::silence(1, 512).unwrap();
        let stereo_mod = AudioBuffer::from_channels(vec![
            mono_a.channel(0).unwrap().to_vec(),
            silence.channel(0).unwrap().to_vec(),
        ])
        .unwrap();
        let stereo_car = AudioBuffer::from_channels(vec![
            mono_b.channel(0).unwrap().to_vec(),
            mono_b.channel(0).unwrap().to_vec(),
        ])
        .unwrap();
        let single_band = VocoderSpec { bands: 1, ..spec };
        let stereo_out = vocoder(&stereo_mod, &stereo_car, single_band).unwrap();
        let mono_expected = vocoder(&mono_a, &mono_b, single_band).unwrap();
        assert_eq!(
            stereo_out.channel(0).unwrap(),
            mono_expected.channel(0).unwrap()
        );
        assert_eq!(stereo_out.channel(1).unwrap(), silence.channel(0).unwrap());
    }

    #[test]
    fn rejects_invalid_parameters_and_channel_mismatch() {
        let mono_sig = unit_noise(1, 256);
        let stereo_sig = AudioBuffer::from_channels(vec![
            mono_sig.channel(0).unwrap().to_vec(),
            mono_sig.channel(0).unwrap().to_vec(),
        ])
        .unwrap();
        let empty = AudioBuffer::silence(2, 0).unwrap();
        let valid = base_spec();

        let empty_out = vocoder(&empty, &stereo_sig, valid).unwrap();
        assert_eq!(empty_out.channel_count(), 2);
        assert_eq!(empty_out.frame_count(), 0);

        assert_eq!(
            vocoder(&mono_sig, &stereo_sig, valid),
            Err(VocoderError::ChannelMismatch)
        );
        assert_eq!(
            vocoder(&mono_sig, &mono_sig, VocoderSpec { bands: 0, ..valid }),
            Err(VocoderError::InvalidBands)
        );

        for (low, high) in [
            (0.0, 4_000.0),
            (-100.0, 4_000.0),
            (4_000.0, 4_000.0),
            (5_000.0, 4_000.0),
            (200.0, 24_000.0),
            (f64::NAN, 4_000.0),
            (200.0, f64::INFINITY),
        ] {
            assert_eq!(
                vocoder(
                    &mono_sig,
                    &mono_sig,
                    VocoderSpec {
                        lowest_hz: low,
                        highest_hz: high,
                        ..valid
                    }
                ),
                Err(VocoderError::InvalidFrequencyRange)
            );
        }

        for bad_q in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1.0, 0.0] {
            assert_eq!(
                vocoder(&mono_sig, &mono_sig, VocoderSpec { q: bad_q, ..valid }),
                Err(VocoderError::InvalidQ)
            );
        }

        for bad_env in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -0.01, 0.0] {
            assert_eq!(
                vocoder(
                    &mono_sig,
                    &mono_sig,
                    VocoderSpec {
                        envelope_seconds: bad_env,
                        ..valid
                    }
                ),
                Err(VocoderError::InvalidEnvelope)
            );
        }

        for bad_uv_mix in [
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            -1e-9,
            1.0 + 1e-9,
        ] {
            assert_eq!(
                vocoder(
                    &mono_sig,
                    &mono_sig,
                    VocoderSpec {
                        unvoiced_mix: bad_uv_mix,
                        ..valid
                    }
                ),
                Err(VocoderError::InvalidUnvoicedMix)
            );
        }
    }

    #[test]
    fn graph_node_uses_two_audio_inputs_preserves_position_is_pure_and_caches() {
        let rate = sample_rate();
        let spec = VocoderSpec {
            unvoiced_mix: 0.6,
            ..base_spec()
        };
        let mod_src =
            Arc::new(PositionedAudio::new(FramePosition::new(-18), unit_noise(10, 1_024)).unwrap());
        let car_src =
            Arc::new(PositionedAudio::new(FramePosition::new(50), unit_noise(20, 1_024)).unwrap());

        let mut graph = AudioGraph::default();
        assert_eq!(
            graph.add_node(3, AudioOp::Vocoder(spec), 1, 1),
            Err(GraphError::InvalidPort)
        );
        graph
            .add_node(1, AudioOp::Source(mod_src.clone()), 0, 1)
            .unwrap();
        graph
            .add_node(2, AudioOp::Source(car_src.clone()), 0, 1)
            .unwrap();
        graph.add_node(3, AudioOp::Vocoder(spec), 2, 1).unwrap();
        graph.connect(1, 0, 3, 0).unwrap();
        graph.connect(2, 0, 3, 1).unwrap();

        assert_eq!(
            graph.intrinsic_reproducibility(3),
            Ok(Reproducibility::Pure)
        );
        assert_eq!(
            graph.effective_reproducibility((3, 0)),
            Ok(Reproducibility::Pure)
        );

        let uncached = graph.render((3, 0)).unwrap();
        assert_eq!(uncached.start(), FramePosition::new(-18));
        assert_eq!(
            uncached.buffer(),
            &vocoder(mod_src.buffer(), car_src.buffer(), spec).unwrap()
        );

        let mut cache = MemoryRenderCache::default();
        let cached = graph
            .render_cached((3, 0), rate, "native-v1", &mut cache)
            .unwrap();
        assert_eq!(*cached, *uncached);
        let again = graph
            .render_cached((3, 0), rate, "native-v1", &mut cache)
            .unwrap();
        assert_eq!(*again, *cached);
        assert_eq!(cache.stats().hits, 3);
        assert_eq!(cache.stats().renders, 3);

        let before_env = cache.stats().renders;
        graph
            .render_cached((3, 0), rate, "native-v2", &mut cache)
            .unwrap();
        assert_eq!(cache.stats().renders, before_env + 1);

        let variants = [
            VocoderSpec { bands: 6, ..spec },
            VocoderSpec {
                lowest_hz: 300.0,
                ..spec
            },
            VocoderSpec {
                highest_hz: 5_000.0,
                ..spec
            },
            VocoderSpec { q: 4.0, ..spec },
            VocoderSpec {
                envelope_seconds: 0.03,
                ..spec
            },
            VocoderSpec { seed: 43, ..spec },
            VocoderSpec {
                unvoiced_mix: 0.2,
                ..spec
            },
            VocoderSpec {
                sample_rate: SampleRate::new(44_100).unwrap(),
                ..spec
            },
        ];
        for variant in variants {
            let mut g = AudioGraph::default();
            g.add_node(1, AudioOp::Source(mod_src.clone()), 0, 1)
                .unwrap();
            g.add_node(2, AudioOp::Source(car_src.clone()), 0, 1)
                .unwrap();
            g.add_node(3, AudioOp::Vocoder(variant), 2, 1).unwrap();
            g.connect(1, 0, 3, 0).unwrap();
            g.connect(2, 0, 3, 1).unwrap();
            let before = cache.stats().renders;
            let rendered = g
                .render_cached((3, 0), variant.sample_rate, "native-v1", &mut cache)
                .unwrap();
            assert!(cache.stats().renders > before);
            assert_ne!(*rendered, *cached);
        }

        let mut bad_graph = AudioGraph::default();
        bad_graph
            .add_node(1, AudioOp::Source(mod_src), 0, 1)
            .unwrap();
        bad_graph
            .add_node(2, AudioOp::Source(car_src), 0, 1)
            .unwrap();
        bad_graph
            .add_node(
                3,
                AudioOp::Vocoder(VocoderSpec {
                    unvoiced_mix: 1.5,
                    ..spec
                }),
                2,
                1,
            )
            .unwrap();
        bad_graph.connect(1, 0, 3, 0).unwrap();
        bad_graph.connect(2, 0, 3, 1).unwrap();
        assert_eq!(bad_graph.render((3, 0)), Err(GraphError::RenderFailure));
    }
}
