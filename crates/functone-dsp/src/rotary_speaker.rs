//! Leslie-style rotary speaker effect with crossover, Doppler delay, AM, and rotor inertia.

use crate::{BiquadKind, BiquadSpec, ControlSignal, DynamicsError, biquad};
use functone_core::{AudioBuffer, FramePosition, PositionedAudio, Sample, SampleRate};

/// Parameters for a multichannel rotary speaker (Leslie) simulation.
///
/// The input is split into low (drum) and high (horn) bands using a 4th-order
/// Linkwitz-Riley crossover built from the crate's [`biquad`] (`LowPass` and
/// `HighPass` at `crossover_hz`). Each band passes through a rotor stage
/// combining fractional Doppler delay modulation and amplitude modulation, with
/// the drum rotating opposite to the horn. Rotor speeds start at `0.0` Hz and
/// approach their target rates exponentially with time constant `ramp_seconds`
/// (`0.0` switches immediately). All channels share rotor phase while keeping
/// independent delay lines.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RotarySpeakerSpec {
    /// Target horn rotor rotation speed in Hz. Must be finite and in `[0, sample_rate / 2)`.
    pub horn_rate_hz: f64,
    /// Target drum rotor rotation speed in Hz (rotates opposite to horn).
    /// Must be finite and in `[0, sample_rate / 2)`.
    pub drum_rate_hz: f64,
    /// Exponential speed-ramp time constant in seconds (`>= 0.0`).
    /// `0.0` reaches target speeds immediately.
    pub ramp_seconds: f64,
    /// Drum/horn crossover frequency in Hz. Must be finite and in `(0, sample_rate / 2)`.
    pub crossover_hz: f64,
    /// Peak Doppler delay excursion in seconds (`>= 0.0`).
    pub depth_seconds: f64,
    /// Amplitude modulation depth in `[0.0, 1.0]`.
    pub am_depth: f64,
    /// Dry/wet mix in `[0.0, 1.0]` (`0.0` = dry only, `1.0` = wet only).
    pub mix: f64,
    /// Explicit sample rate.
    pub sample_rate: SampleRate,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RotarySpeakerError {
    InvalidRate,
    InvalidRamp,
    InvalidCrossover,
    InvalidDepth,
    InvalidAmDepth,
    InvalidMix,
    NonFinite,
    Allocation,
}

impl core::fmt::Display for RotarySpeakerError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for RotarySpeakerError {}

struct RotorDelayLine {
    ring: Vec<f64>,
    write_idx: usize,
    max_int_delay: usize,
    min_delay_samples: f64,
    max_delay_samples: f64,
}

impl RotorDelayLine {
    fn new(depth_samples: f64) -> Result<Self, RotarySpeakerError> {
        let min_delay_samples = 1.0_f64;
        let max_delay_samples = 1.0 + 2.0 * depth_samples;
        if !max_delay_samples.is_finite() {
            return Err(RotarySpeakerError::InvalidDepth);
        }
        let max_int_delay_f = max_delay_samples.floor();
        if max_int_delay_f > usize::MAX as f64 {
            return Err(RotarySpeakerError::Allocation);
        }
        let max_int_delay = max_int_delay_f as usize;
        let ring_len = max_int_delay
            .checked_add(2)
            .ok_or(RotarySpeakerError::Allocation)?;
        let mut ring = Vec::new();
        ring.try_reserve_exact(ring_len)
            .map_err(|_| RotarySpeakerError::Allocation)?;
        ring.resize(ring_len, 0.0_f64);
        Ok(Self {
            ring,
            write_idx: 0,
            max_int_delay,
            min_delay_samples,
            max_delay_samples,
        })
    }

    fn reset(&mut self) {
        self.ring.fill(0.0);
        self.write_idx = 0;
    }

    fn process(&mut self, input: f64, delay_samples: f64) -> f64 {
        let clamped = delay_samples.clamp(self.min_delay_samples, self.max_delay_samples);
        let int_delay_f = clamped.floor();
        let int_delay = (int_delay_f as usize).min(self.max_int_delay);
        let frac = (clamped - int_delay_f).clamp(0.0, 1.0);
        let ring_len = self.ring.len();

        let idx_0 = if self.write_idx >= int_delay {
            self.write_idx - int_delay
        } else {
            self.write_idx + (ring_len - int_delay)
        };
        let idx_1 = if idx_0 > 0 { idx_0 - 1 } else { ring_len - 1 };

        let delayed = (1.0 - frac) * self.ring[idx_0] + frac * self.ring[idx_1];
        self.ring[self.write_idx] = input;
        self.write_idx = if self.write_idx + 1 < ring_len {
            self.write_idx + 1
        } else {
            0
        };
        delayed
    }
}

/// Applies a Leslie-style rotary speaker simulation to every channel
/// independently with shared rotor phase.
///
/// Output channel count and frame count match `input`. Floating-point biquad
/// filtering, rotor speed/phase integration, fractional delay interpolation,
/// and amplitude modulation classify this operation as `Pure`. Each output
/// sample is quantized once to signed Q4.28 using ties-to-even rounding and
/// saturation.
pub fn rotary_speaker(
    input: &AudioBuffer,
    spec: RotarySpeakerSpec,
) -> Result<AudioBuffer, RotarySpeakerError> {
    let rate = spec.sample_rate.get() as f64;
    let nyquist = rate / 2.0;

    if !spec.horn_rate_hz.is_finite()
        || spec.horn_rate_hz < 0.0
        || spec.horn_rate_hz >= nyquist
        || !spec.drum_rate_hz.is_finite()
        || spec.drum_rate_hz < 0.0
        || spec.drum_rate_hz >= nyquist
    {
        return Err(RotarySpeakerError::InvalidRate);
    }
    if !spec.ramp_seconds.is_finite() || spec.ramp_seconds < 0.0 {
        return Err(RotarySpeakerError::InvalidRamp);
    }
    if !spec.crossover_hz.is_finite() || spec.crossover_hz <= 0.0 || spec.crossover_hz >= nyquist {
        return Err(RotarySpeakerError::InvalidCrossover);
    }
    if !spec.depth_seconds.is_finite() || spec.depth_seconds < 0.0 {
        return Err(RotarySpeakerError::InvalidDepth);
    }
    let depth_samples = spec.depth_seconds * rate;
    if !depth_samples.is_finite() {
        return Err(RotarySpeakerError::InvalidDepth);
    }
    if !spec.am_depth.is_finite() || !(0.0..=1.0).contains(&spec.am_depth) {
        return Err(RotarySpeakerError::InvalidAmDepth);
    }
    if !spec.mix.is_finite() || !(0.0..=1.0).contains(&spec.mix) {
        return Err(RotarySpeakerError::InvalidMix);
    }

    let channel_count = input.channel_count();
    let frames = input.frame_count();
    if frames == 0 {
        return AudioBuffer::silence(channel_count, 0).map_err(|_| RotarySpeakerError::Allocation);
    }

    // 4th-order Linkwitz-Riley crossover via two cascaded Butterworth biquads per band,
    // yielding exact unity magnitude recombination across all frequencies.
    let positioned_in = PositionedAudio::new(FramePosition::new(0), input.clone())
        .ok_or(RotarySpeakerError::Allocation)?;
    let freq_ctrl = ControlSignal::constant(spec.crossover_hz)
        .map_err(|_| RotarySpeakerError::InvalidCrossover)?;
    let q_ctrl = ControlSignal::constant(core::f64::consts::FRAC_1_SQRT_2)
        .map_err(|_| RotarySpeakerError::NonFinite)?;
    let gain_ctrl = ControlSignal::constant(0.0).map_err(|_| RotarySpeakerError::NonFinite)?;
    let slope_ctrl = ControlSignal::constant(1.0).map_err(|_| RotarySpeakerError::NonFinite)?;

    let lp_spec = BiquadSpec {
        kind: BiquadKind::LowPass,
        sample_rate: spec.sample_rate,
    };
    let hp_spec = BiquadSpec {
        kind: BiquadKind::HighPass,
        sample_rate: spec.sample_rate,
    };
    let map_biquad_err = |err| match err {
        DynamicsError::InvalidParameter => RotarySpeakerError::InvalidCrossover,
        DynamicsError::NonFinite => RotarySpeakerError::NonFinite,
        DynamicsError::PositionOverflow | DynamicsError::Allocation => {
            RotarySpeakerError::Allocation
        }
    };

    let low_1 = biquad(
        &positioned_in,
        &freq_ctrl,
        &q_ctrl,
        &gain_ctrl,
        &slope_ctrl,
        lp_spec,
    )
    .map_err(map_biquad_err)?;
    let drum_band = biquad(
        &low_1,
        &freq_ctrl,
        &q_ctrl,
        &gain_ctrl,
        &slope_ctrl,
        lp_spec,
    )
    .map_err(map_biquad_err)?;

    let high_1 = biquad(
        &positioned_in,
        &freq_ctrl,
        &q_ctrl,
        &gain_ctrl,
        &slope_ctrl,
        hp_spec,
    )
    .map_err(map_biquad_err)?;
    let horn_band = biquad(
        &high_1,
        &freq_ctrl,
        &q_ctrl,
        &gain_ctrl,
        &slope_ctrl,
        hp_spec,
    )
    .map_err(map_biquad_err)?;

    let mut horn_delay = RotorDelayLine::new(depth_samples)?;
    let mut drum_delay = RotorDelayLine::new(depth_samples)?;

    let mut channels = Vec::new();
    channels
        .try_reserve_exact(channel_count)
        .map_err(|_| RotarySpeakerError::Allocation)?;

    let ramp_coeff = if spec.ramp_seconds == 0.0 {
        0.0
    } else {
        (-1.0 / (spec.ramp_seconds * rate)).exp()
    };
    let center_delay_samples = 1.0 + depth_samples;
    let dry_gain = 1.0 - spec.mix;
    let wet_gain = spec.mix;

    for channel_index in 0..channel_count {
        let dry_ch = input
            .channel(channel_index)
            .ok_or(RotarySpeakerError::Allocation)?;
        let drum_ch = drum_band
            .buffer()
            .channel(channel_index)
            .ok_or(RotarySpeakerError::Allocation)?;
        let horn_ch = horn_band
            .buffer()
            .channel(channel_index)
            .ok_or(RotarySpeakerError::Allocation)?;

        let mut out_channel = Vec::new();
        out_channel
            .try_reserve_exact(frames)
            .map_err(|_| RotarySpeakerError::Allocation)?;

        horn_delay.reset();
        drum_delay.reset();
        let mut horn_speed = 0.0_f64;
        let mut drum_speed = 0.0_f64;
        let mut horn_phase = 0.0_f64;
        let mut drum_phase = 0.0_f64;

        for n in 0..frames {
            horn_speed = ramp_coeff * horn_speed + (1.0 - ramp_coeff) * spec.horn_rate_hz;
            drum_speed = ramp_coeff * drum_speed + (1.0 - ramp_coeff) * spec.drum_rate_hz;

            let horn_angle = core::f64::consts::TAU * horn_phase;
            let drum_angle = core::f64::consts::TAU * drum_phase;

            let horn_d = center_delay_samples + depth_samples * horn_angle.sin();
            let drum_d = center_delay_samples + depth_samples * drum_angle.sin();

            let horn_am = 1.0 - 0.5 * spec.am_depth * (1.0 - horn_angle.cos());
            let drum_am = 1.0 - 0.5 * spec.am_depth * (1.0 - drum_angle.cos());

            let horn_wet = horn_delay.process(horn_ch[n].to_f64(), horn_d) * horn_am;
            let drum_wet = drum_delay.process(drum_ch[n].to_f64(), drum_d) * drum_am;

            let wet = horn_wet + drum_wet;
            let dry = dry_ch[n].to_f64();
            let value = dry_gain * dry + wet_gain * wet;
            if !wet.is_finite() || !value.is_finite() {
                return Err(RotarySpeakerError::NonFinite);
            }
            let quantized = Sample::from_f64(value).ok_or(RotarySpeakerError::NonFinite)?;
            out_channel.push(quantized);

            // Horn advances positively; drum rotates in the opposite direction.
            horn_phase = (horn_phase + horn_speed / rate).rem_euclid(1.0);
            drum_phase = (drum_phase - drum_speed / rate).rem_euclid(1.0);
        }

        channels.push(out_channel);
    }

    AudioBuffer::from_channels(channels).map_err(|_| RotarySpeakerError::Allocation)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{Measurement, level_statistics};
    use crate::{
        AudioGraph, AudioOp, GraphError, MemoryRenderCache, Reproducibility, SineSpec, sine,
    };
    use functone_core::{FrameCount, FrameRange};
    use std::sync::Arc;

    fn sample_rate() -> SampleRate {
        SampleRate::new(48_000).unwrap()
    }

    fn base_spec() -> RotarySpeakerSpec {
        RotarySpeakerSpec {
            horn_rate_hz: 6.0,
            drum_rate_hz: 5.0,
            ramp_seconds: 0.0,
            crossover_hz: 800.0,
            depth_seconds: 0.0005,
            am_depth: 0.6,
            mix: 1.0,
            sample_rate: sample_rate(),
        }
    }

    fn test_tone(frequency_hz: f64, frames: u64) -> AudioBuffer {
        sine(SineSpec {
            frequency_hz,
            amplitude: Sample::from_f64(0.6).unwrap(),
            frames: FrameCount::new(frames),
            sample_rate: sample_rate(),
            phase_cycles: 0.0,
        })
        .unwrap()
    }

    /// Computes window-RMS envelope samples across `samples` using `window_frames`.
    fn rms_envelope(samples: &[Sample], window_frames: usize) -> Vec<f64> {
        samples
            .chunks_exact(window_frames)
            .map(|chunk| {
                let mean_sq = chunk
                    .iter()
                    .map(|s| {
                        let v = s.to_f64();
                        v * v
                    })
                    .sum::<f64>()
                    / chunk.len() as f64;
                mean_sq.sqrt()
            })
            .collect()
    }

    fn envelope_range(env: &[f64]) -> f64 {
        let min = env.iter().copied().fold(f64::INFINITY, f64::min);
        let max = env.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        max - min
    }

    fn envelope_variation(env: &[f64]) -> f64 {
        env.windows(2).map(|w| (w[1] - w[0]).abs()).sum()
    }

    #[test]
    fn silence_input_produces_exact_silence_and_multichannel_shares_phase() {
        let silence = AudioBuffer::silence(2, 2_048).unwrap();
        let out = rotary_speaker(&silence, base_spec()).unwrap();
        assert_eq!(out, silence);

        // Identical stereo channels produce identical output; silent second channel stays silent.
        let tone = test_tone(1_200.0, 4_096);
        let ch = tone.channel(0).unwrap().to_vec();
        let stereo_same = AudioBuffer::from_channels(vec![ch.clone(), ch.clone()]).unwrap();
        let wet_same = rotary_speaker(&stereo_same, base_spec()).unwrap();
        assert_eq!(wet_same.channel(0).unwrap(), wet_same.channel(1).unwrap());

        let stereo_split =
            AudioBuffer::from_channels(vec![ch, vec![Sample::SILENCE; 4_096]]).unwrap();
        let wet_split = rotary_speaker(&stereo_split, base_spec()).unwrap();
        assert_eq!(wet_split.channel(0).unwrap(), wet_same.channel(0).unwrap());
        assert!(
            wet_split
                .channel(1)
                .unwrap()
                .iter()
                .all(|&s| s == Sample::SILENCE)
        );
    }

    #[test]
    fn zero_rates_preserve_dry_level_within_crossover_recombination_tolerance() {
        let tone = test_tone(1_000.0, 24_000);
        let stopped = rotary_speaker(
            &tone,
            RotarySpeakerSpec {
                horn_rate_hz: 0.0,
                drum_rate_hz: 0.0,
                ramp_seconds: 0.0,
                crossover_hz: 800.0,
                depth_seconds: 0.0005,
                am_depth: 0.7,
                mix: 1.0,
                sample_rate: sample_rate(),
            },
        )
        .unwrap();

        let steady =
            FrameRange::new(FramePosition::new(4_000), FramePosition::new(24_000)).unwrap();
        let dry_stats = level_statistics(
            &PositionedAudio::new(FramePosition::new(0), tone).unwrap(),
            Some(steady),
        )
        .unwrap();
        let wet_stats = level_statistics(
            &PositionedAudio::new(FramePosition::new(0), stopped).unwrap(),
            Some(steady),
        )
        .unwrap();
        let (Measurement::Finite(dry_rms), Measurement::Finite(wet_rms)) = (
            dry_stats.channels[0].rms_linear,
            wet_stats.channels[0].rms_linear,
        ) else {
            panic!("expected finite RMS");
        };
        assert!(
            (wet_rms - dry_rms).abs() / dry_rms < 0.02,
            "expected stationary rotary RMS close to dry: dry={dry_rms}, wet={wet_rms}"
        );
    }

    #[test]
    fn positive_rate_modulates_envelope_more_than_stationary() {
        let tone = test_tone(1_500.0, 48_000);
        let stationary = rotary_speaker(
            &tone,
            RotarySpeakerSpec {
                horn_rate_hz: 0.0,
                drum_rate_hz: 0.0,
                ..base_spec()
            },
        )
        .unwrap();
        let spinning = rotary_speaker(
            &tone,
            RotarySpeakerSpec {
                horn_rate_hz: 6.0,
                drum_rate_hz: 5.0,
                ..base_spec()
            },
        )
        .unwrap();

        // Skip initial crossover transient (first 2,048 frames) and inspect 480-frame (10 ms) RMS windows.
        let stat_env = rms_envelope(&stationary.channel(0).unwrap()[2_048..], 480);
        let spin_env = rms_envelope(&spinning.channel(0).unwrap()[2_048..], 480);
        let stat_range = envelope_range(&stat_env);
        let spin_range = envelope_range(&spin_env);
        assert!(
            spin_range > stat_range * 10.0 && spin_range > 0.1,
            "expected strong envelope modulation when spinning: spinning={spin_range}, stationary={stat_range}"
        );
    }

    #[test]
    fn ramp_causes_faster_envelope_modulation_in_second_half_than_first_half() {
        // 2 seconds at 48 kHz with 1.0 s ramp time constant from 0 Hz toward 8 Hz.
        let tone = test_tone(1_500.0, 96_000);
        let ramped = rotary_speaker(
            &tone,
            RotarySpeakerSpec {
                horn_rate_hz: 8.0,
                drum_rate_hz: 6.0,
                ramp_seconds: 1.0,
                crossover_hz: 800.0,
                depth_seconds: 0.0005,
                am_depth: 0.8,
                mix: 1.0,
                sample_rate: sample_rate(),
            },
        )
        .unwrap();

        let ch = ramped.channel(0).unwrap();
        // Compare total envelope variation in first half (after transient) vs second half.
        let first_env = rms_envelope(&ch[2_400..48_000], 480);
        let second_env = rms_envelope(&ch[48_000..93_600], 480);
        let first_var = envelope_variation(&first_env);
        let second_var = envelope_variation(&second_env);
        assert!(
            second_var > first_var * 1.5,
            "expected faster modulation in second half during ramp-up: first={first_var}, second={second_var}"
        );
    }

    #[test]
    fn rejects_invalid_parameters_and_handles_empty_input() {
        let input = test_tone(440.0, 128);
        let empty = AudioBuffer::silence(2, 0).unwrap();
        let valid = base_spec();

        let empty_out = rotary_speaker(&empty, valid).unwrap();
        assert_eq!(empty_out.channel_count(), 2);
        assert_eq!(empty_out.frame_count(), 0);

        for bad_rate in [
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            -0.1,
            24_000.0,
            48_000.0,
        ] {
            let mut spec = valid;
            spec.horn_rate_hz = bad_rate;
            assert_eq!(
                rotary_speaker(&input, spec),
                Err(RotarySpeakerError::InvalidRate)
            );
            let mut spec = valid;
            spec.drum_rate_hz = bad_rate;
            assert_eq!(
                rotary_speaker(&input, spec),
                Err(RotarySpeakerError::InvalidRate)
            );
        }

        for bad_ramp in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -0.01] {
            let mut spec = valid;
            spec.ramp_seconds = bad_ramp;
            assert_eq!(
                rotary_speaker(&input, spec),
                Err(RotarySpeakerError::InvalidRamp)
            );
        }

        for bad_xover in [
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            -10.0,
            0.0,
            24_000.0,
            48_000.0,
        ] {
            let mut spec = valid;
            spec.crossover_hz = bad_xover;
            assert_eq!(
                rotary_speaker(&input, spec),
                Err(RotarySpeakerError::InvalidCrossover)
            );
        }

        for bad_depth in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1e-6] {
            let mut spec = valid;
            spec.depth_seconds = bad_depth;
            assert_eq!(
                rotary_speaker(&input, spec),
                Err(RotarySpeakerError::InvalidDepth)
            );
        }

        for bad_am in [
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            -1e-9,
            1.0 + 1e-9,
            2.0,
        ] {
            let mut spec = valid;
            spec.am_depth = bad_am;
            assert_eq!(
                rotary_speaker(&input, spec),
                Err(RotarySpeakerError::InvalidAmDepth)
            );
        }

        for bad_mix in [
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            -1e-9,
            1.0 + 1e-9,
            2.0,
        ] {
            let mut spec = valid;
            spec.mix = bad_mix;
            assert_eq!(
                rotary_speaker(&input, spec),
                Err(RotarySpeakerError::InvalidMix)
            );
        }
    }

    #[test]
    fn graph_node_preserves_position_is_pure_and_caches_by_all_parameters() {
        let rate = sample_rate();
        let spec = RotarySpeakerSpec {
            ramp_seconds: 0.2,
            mix: 0.75,
            ..base_spec()
        };
        let source = Arc::new(
            PositionedAudio::new(FramePosition::new(-24), test_tone(1_000.0, 2_048)).unwrap(),
        );

        let mut graph = AudioGraph::default();
        assert_eq!(
            graph.add_node(2, AudioOp::RotarySpeaker(spec), 0, 1),
            Err(GraphError::InvalidPort)
        );
        graph
            .add_node(1, AudioOp::Source(source.clone()), 0, 1)
            .unwrap();
        graph
            .add_node(2, AudioOp::RotarySpeaker(spec), 1, 1)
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
        assert_eq!(uncached.start(), FramePosition::new(-24));
        assert_eq!(
            uncached.buffer(),
            &rotary_speaker(source.buffer(), spec).unwrap()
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
            RotarySpeakerSpec {
                horn_rate_hz: 7.5,
                ..spec
            },
            RotarySpeakerSpec {
                drum_rate_hz: 3.0,
                ..spec
            },
            RotarySpeakerSpec {
                ramp_seconds: 0.5,
                ..spec
            },
            RotarySpeakerSpec {
                crossover_hz: 1_200.0,
                ..spec
            },
            RotarySpeakerSpec {
                depth_seconds: 0.001,
                ..spec
            },
            RotarySpeakerSpec {
                am_depth: 0.3,
                ..spec
            },
            RotarySpeakerSpec { mix: 0.5, ..spec },
            RotarySpeakerSpec {
                sample_rate: SampleRate::new(44_100).unwrap(),
                ..spec
            },
        ];
        for variant in variants {
            let mut g = AudioGraph::default();
            g.add_node(1, AudioOp::Source(source.clone()), 0, 1)
                .unwrap();
            g.add_node(2, AudioOp::RotarySpeaker(variant), 1, 1)
                .unwrap();
            g.connect(1, 0, 2, 0).unwrap();
            let before = cache.stats().renders;
            let rendered = g
                .render_cached((2, 0), variant.sample_rate, "native-v1", &mut cache)
                .unwrap();
            assert!(cache.stats().renders > before);
            assert_ne!(*rendered, *cached);
        }

        let mut bad = spec;
        bad.am_depth = 1.5;
        let mut bad_graph = AudioGraph::default();
        bad_graph
            .add_node(1, AudioOp::Source(source), 0, 1)
            .unwrap();
        bad_graph
            .add_node(2, AudioOp::RotarySpeaker(bad), 1, 1)
            .unwrap();
        bad_graph.connect(1, 0, 2, 0).unwrap();
        assert_eq!(bad_graph.render((2, 0)), Err(GraphError::RenderFailure));
    }
}
