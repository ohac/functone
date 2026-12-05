//! 8-line Feedback Delay Network (FDN) algorithmic reverb effect.
//!
//! Uses 8 mutually-coprime (prime) delay lines coupled by a normalized 8×8
//! orthogonal Walsh-Hadamard feedback matrix (`H_8 / sqrt(8)`), with a passive
//! one-pole low-pass damping filter and T60-calibrated feedback gain in every
//! delay line.
//!
//! # Tuning and formulas
//!
//! - **Reference delay lengths at 48 kHz** (all prime, ~24.7 ms to ~71.9 ms):
//!   `[1187, 1381, 1607, 1871, 2179, 2539, 2957, 3449]` frames.
//! - **Size scaling (`size` in `[0.0, 1.0]`)**:
//!   `size_scale = 0.25 + 1.25 * size` (spanning `0.25x` small rooms up to
//!   `1.5x` large halls). Each line length is
//!   `delay_i = max(1, round(base_i * (sample_rate / 48_000) * size_scale))`.
//! - **Per-line T60 feedback gain (`decay_seconds > 0`)**:
//!   For line `i` with delay time `d_i = delay_i / sample_rate` seconds,
//!   `g_i = 10^(-3 * d_i / decay_seconds)`, yielding `-60 dB` attenuation over
//!   `decay_seconds` regardless of individual line length.
//! - **Per-line damping (`damping` in `[0.0, 1.0)`)**:
//!   One-pole low-pass `s_i[n] = (1 - damping) * x_i[n] + damping * s_i[n - 1]`.

use functone_core::{AudioBuffer, Sample, SampleRate};

const NUM_LINES: usize = 8;
const REFERENCE_SAMPLE_RATE: f64 = 48_000.0;
/// 8 prime reference delay lengths at 48 kHz (~24.7 ms to ~71.9 ms).
const BASE_DELAYS_48000: [usize; NUM_LINES] = [1187, 1381, 1607, 1871, 2179, 2539, 2957, 3449];
/// Minimum room-size delay multiplier at `size = 0.0`.
const SIZE_SCALE_MIN: f64 = 0.25;
/// Additional room-size delay multiplier range across `size in [0.0, 1.0]` (`0.25..=1.50`).
const SIZE_SCALE_SPAN: f64 = 1.25;
/// Normalization factor `1 / sqrt(8)` for the orthogonal 8×8 Hadamard matrix
/// and unit-norm input/output vectors.
const INV_SQRT_8: f64 = core::f64::consts::FRAC_1_SQRT_2 * 0.5;

/// Parameters for a multichannel 8-line Hadamard Feedback Delay Network reverb.
///
/// Each channel is processed independently with no cross-channel crosstalk.
/// Output frame count matches `input.frame_count()` (reverb tails beyond the
/// input buffer are truncated, matching [`crate::reverb`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FdnReverbSpec {
    /// Target `-60 dB` reverberation time (`T60`) in seconds (finite, `> 0.0`).
    /// Per-line feedback gain is `g_i = 10^(-3 * delay_i / decay_seconds)`.
    pub decay_seconds: f64,
    /// Per-line one-pole low-pass damping coefficient in `[0.0, 1.0)`.
    /// Larger values attenuate high frequencies more rapidly.
    pub damping: f64,
    /// Room size in `[0.0, 1.0]`, scaling all delay lengths by
    /// `0.25 + 1.25 * size`.
    pub size: f64,
    /// Dry/wet mix in `[0.0, 1.0]` (`dry * (1.0 - mix) + wet * mix`).
    pub mix: f64,
    /// Explicit sample rate used to scale reference delay lengths and compute
    /// per-line T60 feedback gains.
    pub sample_rate: SampleRate,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FdnReverbError {
    InvalidDecay,
    InvalidDamping,
    InvalidSize,
    InvalidMix,
    NonFinite,
    Allocation,
}

impl core::fmt::Display for FdnReverbError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for FdnReverbError {}

struct DelayLine {
    buffer: Vec<f64>,
    index: usize,
    lp_state: f64,
    gain: f64,
}

impl DelayLine {
    fn new(len: usize, gain: f64) -> Result<Self, FdnReverbError> {
        let mut buffer = Vec::new();
        buffer
            .try_reserve_exact(len)
            .map_err(|_| FdnReverbError::Allocation)?;
        buffer.resize(len, 0.0_f64);
        Ok(Self {
            buffer,
            index: 0,
            lp_state: 0.0,
            gain,
        })
    }

    fn reset(&mut self) {
        self.buffer.fill(0.0);
        self.index = 0;
        self.lp_state = 0.0;
    }

    fn read_damped(&mut self, damp_in: f64, damp_fb: f64) -> f64 {
        let delayed = self.buffer[self.index];
        self.lp_state = damp_in * delayed + damp_fb * self.lp_state;
        self.lp_state * self.gain
    }

    fn write_and_advance(&mut self, value: f64) {
        self.buffer[self.index] = value;
        self.index += 1;
        if self.index >= self.buffer.len() {
            self.index = 0;
        }
    }
}

/// Applies the normalized orthogonal 8×8 Walsh-Hadamard transform (`H_8 / sqrt(8)`)
/// in place using 3 butterfly stages.
fn hadamard8_normalized(v: &mut [f64; NUM_LINES]) {
    // Stage 1: stride 1.
    for pair in v.chunks_exact_mut(2) {
        let a = pair[0];
        let b = pair[1];
        pair[0] = a + b;
        pair[1] = a - b;
    }
    // Stage 2: stride 2.
    for block in v.chunks_exact_mut(4) {
        for i in 0..2 {
            let a = block[i];
            let b = block[i + 2];
            block[i] = a + b;
            block[i + 2] = a - b;
        }
    }
    // Stage 3: stride 4 + orthogonal normalization.
    for i in 0..4 {
        let a = v[i];
        let b = v[i + 4];
        v[i] = (a + b) * INV_SQRT_8;
        v[i + 4] = (a - b) * INV_SQRT_8;
    }
}

/// Applies an 8-line Hadamard Feedback Delay Network reverb independently to
/// every channel of `input`.
///
/// Output channel count and frame count match `input` (callers that need tails
/// beyond the dry signal should pad `input` with silence). Floating-point
/// matrix mixing, delay-line filtering, and dry/wet blending classify this
/// operation as `Pure`. Each output sample is quantized once to signed Q4.28
/// using ties-to-even rounding and saturation.
pub fn fdn_reverb(input: &AudioBuffer, spec: FdnReverbSpec) -> Result<AudioBuffer, FdnReverbError> {
    if !spec.decay_seconds.is_finite() || spec.decay_seconds <= 0.0 {
        return Err(FdnReverbError::InvalidDecay);
    }
    if !spec.damping.is_finite() || !(0.0..1.0).contains(&spec.damping) {
        return Err(FdnReverbError::InvalidDamping);
    }
    if !spec.size.is_finite() || !(0.0..=1.0).contains(&spec.size) {
        return Err(FdnReverbError::InvalidSize);
    }
    if !spec.mix.is_finite() || !(0.0..=1.0).contains(&spec.mix) {
        return Err(FdnReverbError::InvalidMix);
    }

    let channel_count = input.channel_count();
    let frames = input.frame_count();
    if frames == 0 {
        return AudioBuffer::silence(channel_count, 0).map_err(|_| FdnReverbError::Allocation);
    }

    let rate = spec.sample_rate.get() as f64;
    let size_scale = SIZE_SCALE_MIN + SIZE_SCALE_SPAN * spec.size;
    let rate_scale = rate / REFERENCE_SAMPLE_RATE;

    let mut lines = Vec::new();
    lines
        .try_reserve_exact(NUM_LINES)
        .map_err(|_| FdnReverbError::Allocation)?;
    for &base_len in &BASE_DELAYS_48000 {
        let scaled = (base_len as f64 * rate_scale * size_scale).round();
        if !scaled.is_finite() || scaled > usize::MAX as f64 {
            return Err(FdnReverbError::Allocation);
        }
        let delay_frames = (scaled as usize).max(1);
        let delay_seconds = delay_frames as f64 / rate;
        let gain = 10.0_f64.powf(-3.0 * delay_seconds / spec.decay_seconds);
        if !gain.is_finite() {
            return Err(FdnReverbError::NonFinite);
        }
        lines.push(DelayLine::new(delay_frames, gain)?);
    }

    let damp_fb = spec.damping;
    let damp_in = 1.0 - damp_fb;
    let dry_gain = 1.0 - spec.mix;
    let wet_gain = spec.mix;

    let mut channels = Vec::new();
    channels
        .try_reserve_exact(channel_count)
        .map_err(|_| FdnReverbError::Allocation)?;

    for channel_index in 0..channel_count {
        let source = input
            .channel(channel_index)
            .ok_or(FdnReverbError::Allocation)?;
        let mut out_channel = Vec::new();
        out_channel
            .try_reserve_exact(frames)
            .map_err(|_| FdnReverbError::Allocation)?;

        for line in &mut lines {
            line.reset();
        }

        for &sample in source {
            let dry = sample.to_f64();
            let mut taps = [0.0_f64; NUM_LINES];
            for (slot, line) in taps.iter_mut().zip(lines.iter_mut()) {
                *slot = line.read_damped(damp_in, damp_fb);
            }

            // Alternating-sign unit-norm output summation reduces DC buildup.
            let mut wet = 0.0_f64;
            for (i, &tap) in taps.iter().enumerate() {
                if i % 2 == 0 {
                    wet += tap;
                } else {
                    wet -= tap;
                }
            }
            wet *= INV_SQRT_8;

            hadamard8_normalized(&mut taps);
            let injected = dry * INV_SQRT_8;
            for (line, &fb) in lines.iter_mut().zip(&taps) {
                line.write_and_advance(injected + fb);
            }

            let value = dry_gain * dry + wet_gain * wet;
            if !wet.is_finite() || !value.is_finite() {
                return Err(FdnReverbError::NonFinite);
            }
            let quantized = Sample::from_f64(value).ok_or(FdnReverbError::NonFinite)?;
            out_channel.push(quantized);
        }

        channels.push(out_channel);
    }

    AudioBuffer::from_channels(channels).map_err(|_| FdnReverbError::Allocation)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{AnalysisWindow, Measurement, level_statistics, spectrum};
    use crate::{AudioGraph, AudioOp, GraphError, MemoryRenderCache, Reproducibility};
    use functone_core::{FramePosition, FrameRange, PositionedAudio};
    use std::sync::Arc;

    fn sample_rate() -> SampleRate {
        SampleRate::new(48_000).unwrap()
    }

    fn impulse(frames: usize) -> AudioBuffer {
        let mut ch = vec![Sample::SILENCE; frames];
        if !ch.is_empty() {
            ch[0] = Sample::ONE;
        }
        AudioBuffer::from_channels(vec![ch]).unwrap()
    }

    fn rms_linear(audio: &PositionedAudio, range: FrameRange) -> f64 {
        let stats = level_statistics(audio, Some(range)).unwrap();
        match stats.channels[0].rms_linear {
            Measurement::Finite(value) => value,
            other => panic!("expected finite RMS, got {other:?}"),
        }
    }

    #[test]
    fn impulse_produces_extended_monotonically_decaying_tail() {
        let rate = sample_rate();
        let input = impulse(48_000);
        let output = fdn_reverb(
            &input,
            FdnReverbSpec {
                decay_seconds: 1.2,
                damping: 0.3,
                size: 0.6,
                mix: 1.0,
                sample_rate: rate,
            },
        )
        .unwrap();
        assert_eq!(output.channel_count(), 1);
        assert_eq!(output.frame_count(), 48_000);

        let audio = PositionedAudio::new(FramePosition::new(0), output).unwrap();
        let early = rms_linear(
            &audio,
            FrameRange::new(FramePosition::new(2_000), FramePosition::new(14_000)).unwrap(),
        );
        let mid = rms_linear(
            &audio,
            FrameRange::new(FramePosition::new(16_000), FramePosition::new(30_000)).unwrap(),
        );
        let late = rms_linear(
            &audio,
            FrameRange::new(FramePosition::new(32_000), FramePosition::new(48_000)).unwrap(),
        );
        assert!(
            early > 1e-3,
            "expected audible early reverb tail, got {early}"
        );
        assert!(
            late > 0.0,
            "expected reverb tail to persist into late window"
        );
        assert!(
            early > mid && mid > late,
            "expected monotonic RMS decay: early={early}, mid={mid}, late={late}"
        );
    }

    #[test]
    fn longer_decay_seconds_increases_late_rms() {
        let rate = sample_rate();
        let input = impulse(48_000);
        let late_range =
            FrameRange::new(FramePosition::new(24_000), FramePosition::new(48_000)).unwrap();

        let short_audio = PositionedAudio::new(
            FramePosition::new(0),
            fdn_reverb(
                &input,
                FdnReverbSpec {
                    decay_seconds: 0.4,
                    damping: 0.2,
                    size: 0.6,
                    mix: 1.0,
                    sample_rate: rate,
                },
            )
            .unwrap(),
        )
        .unwrap();
        let long_audio = PositionedAudio::new(
            FramePosition::new(0),
            fdn_reverb(
                &input,
                FdnReverbSpec {
                    decay_seconds: 2.5,
                    damping: 0.2,
                    size: 0.6,
                    mix: 1.0,
                    sample_rate: rate,
                },
            )
            .unwrap(),
        )
        .unwrap();

        let short_rms = rms_linear(&short_audio, late_range);
        let long_rms = rms_linear(&long_audio, late_range);
        assert!(
            long_rms > short_rms * 5.0,
            "expected longer decay_seconds to yield larger late RMS: long={long_rms}, short={short_rms}"
        );
    }

    #[test]
    fn higher_damping_attenuates_high_frequency_energy_faster() {
        let rate = sample_rate();
        let input = impulse(32_768);
        let fft_size = 16_384;
        let tail_range = FrameRange::new(
            FramePosition::new(12_000),
            FramePosition::new(12_000 + 16_384),
        )
        .unwrap();

        let high_to_low_ratio = |damping| {
            let out = fdn_reverb(
                &input,
                FdnReverbSpec {
                    decay_seconds: 2.0,
                    damping,
                    size: 0.6,
                    mix: 1.0,
                    sample_rate: rate,
                },
            )
            .unwrap();
            let audio = PositionedAudio::new(FramePosition::new(0), out).unwrap();
            let spec_data = spectrum(
                &audio,
                rate,
                0,
                Some(tail_range),
                fft_size,
                AnalysisWindow::PeriodicHann,
            )
            .unwrap();
            let bin_hz = rate.get() as f64 / fft_size as f64;
            let low_end = (1_000.0 / bin_hz) as usize;
            let high_start = (4_000.0 / bin_hz) as usize;
            let low_energy: f64 = spec_data.magnitudes[1..=low_end]
                .iter()
                .map(|m| m * m)
                .sum();
            let high_energy: f64 = spec_data.magnitudes[high_start..]
                .iter()
                .map(|m| m * m)
                .sum();
            high_energy / low_energy
        };

        let bright = high_to_low_ratio(0.0);
        let damped = high_to_low_ratio(0.85);
        assert!(
            damped < bright * 0.2,
            "expected higher damping to attenuate high frequencies much faster: damped={damped}, bright={bright}"
        );
    }

    #[test]
    fn preserves_frame_count_silence_dry_mix_and_multichannel_independence() {
        let rate = sample_rate();
        let spec = FdnReverbSpec {
            decay_seconds: 1.5,
            damping: 0.4,
            size: 0.5,
            mix: 1.0,
            sample_rate: rate,
        };

        for frames in [0_usize, 1, 100, 4_096] {
            let silent = AudioBuffer::silence(2, frames).unwrap();
            let out = fdn_reverb(&silent, spec).unwrap();
            assert_eq!(out.channel_count(), 2);
            assert_eq!(out.frame_count(), frames);
            assert_eq!(out, silent);
        }

        // mix = 0 returns exact dry signal, and channels have zero crosstalk.
        let mut left = vec![Sample::SILENCE; 4_096];
        left[0] = Sample::ONE;
        let right = vec![Sample::SILENCE; 4_096];
        let stereo = AudioBuffer::from_channels(vec![left, right]).unwrap();

        let dry = fdn_reverb(&stereo, FdnReverbSpec { mix: 0.0, ..spec }).unwrap();
        assert_eq!(dry, stereo);

        let wet_a = fdn_reverb(&stereo, spec).unwrap();
        let wet_b = fdn_reverb(&stereo, spec).unwrap();
        assert_eq!(wet_a, wet_b);
        assert!(
            wet_a
                .channel(0)
                .unwrap()
                .iter()
                .any(|&s| s != Sample::SILENCE)
        );
        assert!(
            wet_a
                .channel(1)
                .unwrap()
                .iter()
                .all(|&s| s == Sample::SILENCE)
        );
    }

    #[test]
    fn rejects_invalid_parameters() {
        let rate = sample_rate();
        let input = impulse(64);
        let empty = AudioBuffer::silence(2, 0).unwrap();
        let valid = FdnReverbSpec {
            decay_seconds: 1.0,
            damping: 0.3,
            size: 0.5,
            mix: 0.5,
            sample_rate: rate,
        };

        for bad_decay in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1.0, 0.0] {
            let spec = FdnReverbSpec {
                decay_seconds: bad_decay,
                ..valid
            };
            assert_eq!(fdn_reverb(&input, spec), Err(FdnReverbError::InvalidDecay));
            assert_eq!(fdn_reverb(&empty, spec), Err(FdnReverbError::InvalidDecay));
        }

        for bad_damping in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1e-9, 1.0, 1.5] {
            let spec = FdnReverbSpec {
                damping: bad_damping,
                ..valid
            };
            assert_eq!(
                fdn_reverb(&input, spec),
                Err(FdnReverbError::InvalidDamping)
            );
        }

        for bad_size in [
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            -1e-9,
            1.0 + 1e-9,
        ] {
            let spec = FdnReverbSpec {
                size: bad_size,
                ..valid
            };
            assert_eq!(fdn_reverb(&input, spec), Err(FdnReverbError::InvalidSize));
        }

        for bad_mix in [
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            -1e-9,
            1.0 + 1e-9,
        ] {
            let spec = FdnReverbSpec {
                mix: bad_mix,
                ..valid
            };
            assert_eq!(fdn_reverb(&input, spec), Err(FdnReverbError::InvalidMix));
        }
    }

    #[test]
    fn graph_node_preserves_position_is_pure_and_caches_by_all_parameters() {
        let rate = sample_rate();
        let spec = FdnReverbSpec {
            decay_seconds: 1.2,
            damping: 0.3,
            size: 0.6,
            mix: 0.5,
            sample_rate: rate,
        };
        let source =
            Arc::new(PositionedAudio::new(FramePosition::new(-22), impulse(4_096)).unwrap());

        let mut graph = AudioGraph::default();
        assert_eq!(
            graph.add_node(2, AudioOp::FdnReverb(spec), 0, 1),
            Err(GraphError::InvalidPort)
        );
        assert_eq!(
            graph.add_node(2, AudioOp::FdnReverb(spec), 2, 1),
            Err(GraphError::InvalidPort)
        );
        graph
            .add_node(1, AudioOp::Source(source.clone()), 0, 1)
            .unwrap();
        graph.add_node(2, AudioOp::FdnReverb(spec), 1, 1).unwrap();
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
        assert_eq!(uncached.start(), FramePosition::new(-22));
        assert_eq!(
            uncached.buffer(),
            &fdn_reverb(source.buffer(), spec).unwrap()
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
            FdnReverbSpec {
                decay_seconds: 2.5,
                ..spec
            },
            FdnReverbSpec {
                damping: 0.7,
                ..spec
            },
            FdnReverbSpec { size: 0.2, ..spec },
            FdnReverbSpec { mix: 0.8, ..spec },
            FdnReverbSpec {
                sample_rate: SampleRate::new(44_100).unwrap(),
                ..spec
            },
        ];
        for variant in variants {
            let mut g = AudioGraph::default();
            g.add_node(1, AudioOp::Source(source.clone()), 0, 1)
                .unwrap();
            g.add_node(2, AudioOp::FdnReverb(variant), 1, 1).unwrap();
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
                AudioOp::FdnReverb(FdnReverbSpec {
                    damping: 1.0,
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
