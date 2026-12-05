//! Channel vocoder effect using a logarithmically spaced biquad bandpass filter bank.
//!
//! Unvoiced / consonant special handling (such as voiced-unvoiced switching or
//! sibilance bypass) is intentionally out of scope for this channel vocoder.

use crate::{BiquadKind, BiquadSpec, ControlSignal, DynamicsError, biquad};
use functone_core::{AudioBuffer, FramePosition, PositionedAudio, Sample, SampleRate};

/// Parameters for a multichannel channel vocoder.
///
/// The modulator is analyzed through `bands` logarithmically spaced RBJ
/// `BiquadKind::BandPass` filters spanning `[lowest_hz, highest_hz]`. Each
/// band's full-wave rectified envelope (calibrated by `π / 2` for unit sine
/// tracking and smoothed by a one-pole low-pass with time constant
/// `envelope_seconds`) modulates the corresponding bandpass-filtered carrier
/// band, and all bands are summed without special unvoiced/consonant handling.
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
    /// Explicit sample rate.
    pub sample_rate: SampleRate,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VocoderError {
    InvalidBands,
    InvalidFrequencyRange,
    InvalidQ,
    InvalidEnvelope,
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

fn band_center_frequency(spec: VocoderSpec, band_index: usize) -> f64 {
    if spec.bands == 1 {
        (spec.lowest_hz * spec.highest_hz).sqrt()
    } else {
        let ratio = spec.highest_hz / spec.lowest_hz;
        let t = band_index as f64 / (spec.bands - 1) as f64;
        spec.lowest_hz * ratio.powf(t)
    }
}

/// Applies channel vocoding from `modulator` onto `carrier`, processing each
/// channel independently.
///
/// Output frame count matches `modulator.frame_count()`: shorter carriers are
/// zero-padded and longer carriers are truncated. Modulator and carrier must
/// have identical channel counts. Unvoiced/consonant special handling is out of
/// scope. Floating-point bandpass filtering, envelope following, and band
/// summation classify this operation as `Pure`. Each output sample is quantized
/// once to signed Q4.28 using ties-to-even rounding and saturation.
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
        AudioGraph, AudioOp, GraphError, MemoryRenderCache, Reproducibility, SineSpec, sine,
        white_noise,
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

    #[test]
    fn silent_modulator_produces_exact_silence() {
        let silence = AudioBuffer::silence(1, 2_048).unwrap();
        let carrier = unit_noise(123, 2_048);
        let out = vocoder(&silence, &carrier, base_spec()).unwrap();
        assert_eq!(out, silence);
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
    }

    #[test]
    fn graph_node_uses_two_audio_inputs_preserves_position_is_pure_and_caches() {
        let rate = sample_rate();
        let spec = base_spec();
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
            .add_node(3, AudioOp::Vocoder(VocoderSpec { bands: 0, ..spec }), 2, 1)
            .unwrap();
        bad_graph.connect(1, 0, 3, 0).unwrap();
        bad_graph.connect(2, 0, 3, 1).unwrap();
        assert_eq!(bad_graph.render((3, 0)), Err(GraphError::RenderFailure));
    }
}
