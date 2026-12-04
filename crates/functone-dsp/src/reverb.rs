//! Schroeder / Freeverb algorithmic reverb effect.

use functone_core::{AudioBuffer, Sample, SampleRate};

const REFERENCE_SAMPLE_RATE: f64 = 44_100.0;
const COMB_TUNINGS_44100: [usize; 8] = [1116, 1188, 1277, 1356, 1422, 1491, 1557, 1617];
const ALLPASS_TUNINGS_44100: [usize; 4] = [556, 441, 341, 225];
const ALLPASS_FEEDBACK: f64 = 0.5;
const OFFSET_ROOM: f64 = 0.70;
const SCALE_ROOM: f64 = 0.28;
const SCALE_DAMP: f64 = 0.4;
/// Equivalent to classic Freeverb's `fixedgain (0.015) * scalewet (3.0)`.
const WET_INPUT_GAIN: f64 = 0.045;

/// Parameters for a multichannel Freeverb (Schroeder) reverb effect.
///
/// Each channel is processed independently through 8 parallel low-pass feedback
/// comb filters followed by 4 series Schroeder all-pass diffusers, using classic
/// 44.1 kHz delay tunings scaled proportionally to `sample_rate`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ReverbSpec {
    /// Comb-filter feedback amount in `[0.0, 1.0]` (mapped to `[0.70, 0.98]`).
    pub room_size: f64,
    /// Comb-loop low-pass damping amount in `[0.0, 1.0]`.
    pub damping: f64,
    /// Dry/wet mix in `[0.0, 1.0]` (`0.0` = dry only, `1.0` = wet only).
    pub mix: f64,
    /// Explicit sample rate used to scale the 44.1 kHz reference delay tunings.
    pub sample_rate: SampleRate,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReverbError {
    InvalidRoomSize,
    InvalidDamping,
    InvalidMix,
    NonFinite,
    Allocation,
}

impl core::fmt::Display for ReverbError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for ReverbError {}

struct CombFilter {
    buffer: Vec<f64>,
    index: usize,
    filter_store: f64,
}

impl CombFilter {
    fn new(len: usize) -> Result<Self, ReverbError> {
        let mut buffer = Vec::new();
        buffer
            .try_reserve_exact(len)
            .map_err(|_| ReverbError::Allocation)?;
        buffer.resize(len, 0.0_f64);
        Ok(Self {
            buffer,
            index: 0,
            filter_store: 0.0,
        })
    }

    fn reset(&mut self) {
        self.buffer.fill(0.0);
        self.index = 0;
        self.filter_store = 0.0;
    }

    fn process(&mut self, input: f64, feedback: f64, damp1: f64, damp2: f64) -> f64 {
        let output = self.buffer[self.index];
        self.filter_store = output * damp2 + self.filter_store * damp1;
        self.buffer[self.index] = input + self.filter_store * feedback;
        self.index += 1;
        if self.index >= self.buffer.len() {
            self.index = 0;
        }
        output
    }
}

struct AllPassFilter {
    buffer: Vec<f64>,
    index: usize,
}

impl AllPassFilter {
    fn new(len: usize) -> Result<Self, ReverbError> {
        let mut buffer = Vec::new();
        buffer
            .try_reserve_exact(len)
            .map_err(|_| ReverbError::Allocation)?;
        buffer.resize(len, 0.0_f64);
        Ok(Self { buffer, index: 0 })
    }

    fn reset(&mut self) {
        self.buffer.fill(0.0);
        self.index = 0;
    }

    /// True Schroeder all-pass filter (`H(z) = (z^-M - g) / (1 - g z^-M)`) with
    /// exact unity magnitude response at all frequencies.
    fn process(&mut self, input: f64) -> f64 {
        let buf_out = self.buffer[self.index];
        let state = input + buf_out * ALLPASS_FEEDBACK;
        let output = buf_out - state * ALLPASS_FEEDBACK;
        self.buffer[self.index] = state;
        self.index += 1;
        if self.index >= self.buffer.len() {
            self.index = 0;
        }
        output
    }
}

fn scale_tuning(base_44100: usize, sample_rate: SampleRate) -> Result<usize, ReverbError> {
    let scaled = (base_44100 as f64 * (sample_rate.get() as f64 / REFERENCE_SAMPLE_RATE)).round();
    if !scaled.is_finite() || scaled > usize::MAX as f64 {
        return Err(ReverbError::Allocation);
    }
    Ok((scaled as usize).max(1))
}

/// Applies a Freeverb (Schroeder) algorithmic reverb to every channel
/// independently.
///
/// Output channel count and frame count match `input`; callers that need decay
/// tails beyond the dry signal should pad `input` with silence. Floating-point
/// comb/all-pass filtering and dry/wet mixing classify this operation as
/// `Pure`. Each output sample is quantized once to signed Q4.28 using
/// ties-to-even rounding and saturation.
pub fn reverb(input: &AudioBuffer, spec: ReverbSpec) -> Result<AudioBuffer, ReverbError> {
    if !spec.room_size.is_finite() || !(0.0..=1.0).contains(&spec.room_size) {
        return Err(ReverbError::InvalidRoomSize);
    }
    if !spec.damping.is_finite() || !(0.0..=1.0).contains(&spec.damping) {
        return Err(ReverbError::InvalidDamping);
    }
    if !spec.mix.is_finite() || !(0.0..=1.0).contains(&spec.mix) {
        return Err(ReverbError::InvalidMix);
    }

    let channel_count = input.channel_count();
    let frames = input.frame_count();
    if frames == 0 {
        return AudioBuffer::silence(channel_count, 0).map_err(|_| ReverbError::Allocation);
    }

    let mut combs = Vec::new();
    combs
        .try_reserve_exact(COMB_TUNINGS_44100.len())
        .map_err(|_| ReverbError::Allocation)?;
    for &tuning in &COMB_TUNINGS_44100 {
        combs.push(CombFilter::new(scale_tuning(tuning, spec.sample_rate)?)?);
    }

    let mut allpasses = Vec::new();
    allpasses
        .try_reserve_exact(ALLPASS_TUNINGS_44100.len())
        .map_err(|_| ReverbError::Allocation)?;
    for &tuning in &ALLPASS_TUNINGS_44100 {
        allpasses.push(AllPassFilter::new(scale_tuning(tuning, spec.sample_rate)?)?);
    }

    let mut channels = Vec::new();
    channels
        .try_reserve_exact(channel_count)
        .map_err(|_| ReverbError::Allocation)?;

    let feedback = OFFSET_ROOM + spec.room_size * SCALE_ROOM;
    let damp1 = spec.damping * SCALE_DAMP;
    let damp2 = 1.0 - damp1;
    let dry_gain = 1.0 - spec.mix;
    let wet_gain = spec.mix;

    for channel_index in 0..channel_count {
        let source = input
            .channel(channel_index)
            .ok_or(ReverbError::Allocation)?;
        let mut out_channel = Vec::new();
        out_channel
            .try_reserve_exact(frames)
            .map_err(|_| ReverbError::Allocation)?;

        for comb in &mut combs {
            comb.reset();
        }
        for allpass in &mut allpasses {
            allpass.reset();
        }

        for &sample in source {
            let dry = sample.to_f64();
            let comb_input = dry * WET_INPUT_GAIN;
            let mut wet = 0.0_f64;
            for comb in &mut combs {
                wet += comb.process(comb_input, feedback, damp1, damp2);
            }
            for allpass in &mut allpasses {
                wet = allpass.process(wet);
            }
            let value = dry_gain * dry + wet_gain * wet;
            if !wet.is_finite() || !value.is_finite() {
                return Err(ReverbError::NonFinite);
            }
            let quantized = Sample::from_f64(value).ok_or(ReverbError::NonFinite)?;
            out_channel.push(quantized);
        }

        channels.push(out_channel);
    }

    AudioBuffer::from_channels(channels).map_err(|_| ReverbError::Allocation)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{AnalysisWindow, Measurement, level_statistics, spectrum};
    use crate::{AudioGraph, AudioOp, GraphError, MemoryRenderCache, Reproducibility, white_noise};
    use functone_core::{FrameCount, FramePosition, FrameRange, PositionedAudio};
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
    fn impulse_produces_extended_decaying_reverb_tail() {
        let rate = sample_rate();
        let input = impulse(48_000);
        let output = reverb(
            &input,
            ReverbSpec {
                room_size: 0.7,
                damping: 0.3,
                mix: 1.0,
                sample_rate: rate,
            },
        )
        .unwrap();
        assert_eq!(output.channel_count(), 1);
        assert_eq!(output.frame_count(), 48_000);

        let positioned = PositionedAudio::new(FramePosition::new(0), output).unwrap();
        let early = FrameRange::new(FramePosition::new(2_000), FramePosition::new(14_000)).unwrap();
        let late = FrameRange::new(FramePosition::new(30_000), FramePosition::new(48_000)).unwrap();
        let early_rms = rms_linear(&positioned, early);
        let late_rms = rms_linear(&positioned, late);
        assert!(
            early_rms > 1e-3,
            "expected audible reverb tail, got {early_rms}"
        );
        assert!(
            late_rms > 0.0,
            "expected reverb tail to persist into late window"
        );
        assert!(
            late_rms < early_rms,
            "expected reverb tail to decay over time: early={early_rms}, late={late_rms}"
        );
    }

    #[test]
    fn larger_room_size_lengthens_tail_and_max_room_size_stays_stable() {
        let rate = sample_rate();
        let input = impulse(48_000);

        let small = PositionedAudio::new(
            FramePosition::new(0),
            reverb(
                &input,
                ReverbSpec {
                    room_size: 0.2,
                    damping: 0.2,
                    mix: 1.0,
                    sample_rate: rate,
                },
            )
            .unwrap(),
        )
        .unwrap();
        let large = PositionedAudio::new(
            FramePosition::new(0),
            reverb(
                &input,
                ReverbSpec {
                    room_size: 0.9,
                    damping: 0.2,
                    mix: 1.0,
                    sample_rate: rate,
                },
            )
            .unwrap(),
        )
        .unwrap();

        let late = FrameRange::new(FramePosition::new(20_000), FramePosition::new(48_000)).unwrap();
        let small_rms = rms_linear(&small, late);
        let large_rms = rms_linear(&large, late);
        assert!(
            large_rms > small_rms * 3.0,
            "expected larger room_size to sustain longer: large={large_rms}, small={small_rms}"
        );

        // Maximum room_size (1.0) with zero damping must stay finite and decaying on impulse,
        // and bounded without non-finite errors on sustained white noise.
        let max_impulse = PositionedAudio::new(
            FramePosition::new(0),
            reverb(
                &input,
                ReverbSpec {
                    room_size: 1.0,
                    damping: 0.0,
                    mix: 1.0,
                    sample_rate: rate,
                },
            )
            .unwrap(),
        )
        .unwrap();
        let early_max = rms_linear(
            &max_impulse,
            FrameRange::new(FramePosition::new(4_000), FramePosition::new(16_000)).unwrap(),
        );
        let late_max = rms_linear(
            &max_impulse,
            FrameRange::new(FramePosition::new(32_000), FramePosition::new(48_000)).unwrap(),
        );
        assert!(late_max < early_max);

        let noise = white_noise(12345, FrameCount::new(24_000)).unwrap();
        let scaled_noise = AudioBuffer::from_channels(vec![
            noise
                .channel(0)
                .unwrap()
                .iter()
                .map(|s| Sample::from_f64(s.to_f64() * 0.1).unwrap())
                .collect(),
        ])
        .unwrap();
        let max_noise = reverb(
            &scaled_noise,
            ReverbSpec {
                room_size: 1.0,
                damping: 0.0,
                mix: 1.0,
                sample_rate: rate,
            },
        )
        .unwrap();
        let peak = max_noise
            .channel(0)
            .unwrap()
            .iter()
            .map(|s| s.to_f64().abs())
            .fold(0.0_f64, f64::max);
        assert!(peak.is_finite() && peak < 4.0);
    }

    #[test]
    fn higher_damping_attenuates_high_frequencies_faster_in_tail() {
        let rate = sample_rate();
        let input = impulse(32_768);
        let fft_size = 16_384;
        let tail_range = FrameRange::new(
            FramePosition::new(8_192),
            FramePosition::new(8_192 + 16_384),
        )
        .unwrap();

        let high_to_low_ratio = |damping| {
            let out = reverb(
                &input,
                ReverbSpec {
                    room_size: 0.85,
                    damping,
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

        let bright_ratio = high_to_low_ratio(0.0);
        let damped_ratio = high_to_low_ratio(1.0);
        assert!(
            damped_ratio < bright_ratio * 0.2,
            "expected higher damping to attenuate tail highs much faster: damped={damped_ratio}, bright={bright_ratio}"
        );
    }

    #[test]
    fn mix_zero_returns_dry_only_and_multichannel_is_independent_and_deterministic() {
        let rate = sample_rate();
        let mut left = vec![Sample::SILENCE; 4_096];
        left[0] = Sample::ONE;
        let right = vec![Sample::SILENCE; 4_096];
        let stereo = AudioBuffer::from_channels(vec![left, right]).unwrap();

        let dry = reverb(
            &stereo,
            ReverbSpec {
                room_size: 0.8,
                damping: 0.5,
                mix: 0.0,
                sample_rate: rate,
            },
        )
        .unwrap();
        assert_eq!(dry, stereo);

        let spec = ReverbSpec {
            room_size: 0.8,
            damping: 0.4,
            mix: 1.0,
            sample_rate: rate,
        };
        let wet_a = reverb(&stereo, spec).unwrap();
        let wet_b = reverb(&stereo, spec).unwrap();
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
    fn rejects_invalid_parameters_and_handles_empty_input() {
        let rate = sample_rate();
        let input = impulse(64);
        let empty = AudioBuffer::silence(2, 0).unwrap();
        let valid = ReverbSpec {
            room_size: 0.5,
            damping: 0.5,
            mix: 0.5,
            sample_rate: rate,
        };

        let empty_out = reverb(&empty, valid).unwrap();
        assert_eq!(empty_out.channel_count(), 2);
        assert_eq!(empty_out.frame_count(), 0);

        for bad_room in [
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            -1e-9,
            1.0 + 1e-9,
            2.0,
        ] {
            let mut spec = valid;
            spec.room_size = bad_room;
            assert_eq!(reverb(&input, spec), Err(ReverbError::InvalidRoomSize));
            assert_eq!(reverb(&empty, spec), Err(ReverbError::InvalidRoomSize));
        }

        for bad_damping in [
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            -1e-9,
            1.0 + 1e-9,
            2.0,
        ] {
            let mut spec = valid;
            spec.damping = bad_damping;
            assert_eq!(reverb(&input, spec), Err(ReverbError::InvalidDamping));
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
            assert_eq!(reverb(&input, spec), Err(ReverbError::InvalidMix));
        }
    }

    #[test]
    fn graph_node_preserves_position_is_pure_and_caches_by_all_parameters() {
        let rate = sample_rate();
        let spec = ReverbSpec {
            room_size: 0.6,
            damping: 0.3,
            mix: 0.5,
            sample_rate: rate,
        };
        let source =
            Arc::new(PositionedAudio::new(FramePosition::new(-16), impulse(4_096)).unwrap());

        let mut graph = AudioGraph::default();
        assert_eq!(
            graph.add_node(2, AudioOp::Reverb(spec), 0, 1),
            Err(GraphError::InvalidPort)
        );
        graph
            .add_node(1, AudioOp::Source(source.clone()), 0, 1)
            .unwrap();
        graph.add_node(2, AudioOp::Reverb(spec), 1, 1).unwrap();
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
        assert_eq!(uncached.start(), FramePosition::new(-16));
        assert_eq!(uncached.buffer(), &reverb(source.buffer(), spec).unwrap());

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
            ReverbSpec {
                room_size: 0.8,
                ..spec
            },
            ReverbSpec {
                damping: 0.7,
                ..spec
            },
            ReverbSpec { mix: 0.8, ..spec },
            ReverbSpec {
                sample_rate: SampleRate::new(44_100).unwrap(),
                ..spec
            },
        ];
        for variant in variants {
            let mut g = AudioGraph::default();
            g.add_node(1, AudioOp::Source(source.clone()), 0, 1)
                .unwrap();
            g.add_node(2, AudioOp::Reverb(variant), 1, 1).unwrap();
            g.connect(1, 0, 2, 0).unwrap();
            let before = cache.stats().renders;
            let rendered = g
                .render_cached((2, 0), variant.sample_rate, "native-v1", &mut cache)
                .unwrap();
            assert!(cache.stats().renders > before);
            assert_ne!(*rendered, *cached);
        }

        let mut bad = spec;
        bad.room_size = 1.5;
        let mut bad_graph = AudioGraph::default();
        bad_graph
            .add_node(1, AudioOp::Source(source), 0, 1)
            .unwrap();
        bad_graph.add_node(2, AudioOp::Reverb(bad), 1, 1).unwrap();
        bad_graph.connect(1, 0, 2, 0).unwrap();
        assert_eq!(bad_graph.render((2, 0)), Err(GraphError::RenderFailure));
    }
}
