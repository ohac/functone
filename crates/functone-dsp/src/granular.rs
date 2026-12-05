//! Seed-deterministic multichannel granular synthesis / processing effect.
//!
//! Grain onsets are placed on an evenly spaced grid determined by `density_hz`
//! with deterministic SplitMix64 jitter. Each grain reads from the input at
//! `onset + position_jitter`, applies a periodic Hann window, and plays back
//! via linear interpolation at `pitch_ratio * (1 + pitch_jitter)`. Reads
//! outside `[0, input.frame_count())` return silence without looping. All
//! channels share the same grain placement schedule while processing samples
//! independently.

use functone_core::{AudioBuffer, Sample, SampleRate};

/// Parameters for a seed-deterministic multichannel granular effect.
///
/// Uses the same SplitMix64 PRNG convention as [`crate::white_noise`] so
/// identical inputs, parameters, and `seed` always produce bit-identical output.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GranularSpec {
    /// Duration of each Hann-windowed grain in seconds (finite, `> 0.0`).
    pub grain_seconds: f64,
    /// Mean grain trigger density in grains per second (finite, `> 0.0`).
    pub density_hz: f64,
    /// Base grain playback speed / pitch multiplier (finite, `> 0.0`).
    pub pitch_ratio: f64,
    /// Maximum read-position jitter in seconds around each grain's onset
    /// (finite, `>= 0.0`).
    pub position_jitter_seconds: f64,
    /// Relative per-grain pitch jitter in `[0.0, 1.0)`: each grain plays at
    /// `pitch_ratio * (1.0 + u * pitch_jitter)` for `u` in `[-1.0, 1.0)`.
    pub pitch_jitter: f64,
    /// Explicit SplitMix64 PRNG seed governing onset, position, and pitch jitter.
    pub seed: u64,
    /// Dry/wet mix in `[0.0, 1.0]` (`0.0` = dry only, `1.0` = wet only).
    pub mix: f64,
    /// Explicit sample rate.
    pub sample_rate: SampleRate,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GranularError {
    InvalidGrainDuration,
    InvalidDensity,
    InvalidPitchRatio,
    InvalidPositionJitter,
    InvalidPitchJitter,
    InvalidMix,
    NonFinite,
    Allocation,
}

impl core::fmt::Display for GranularError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for GranularError {}

struct SplitMix64 {
    state: u64,
}

impl SplitMix64 {
    const fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut word = self.state;
        word = (word ^ (word >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        word = (word ^ (word >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        word ^= word >> 31;
        word
    }

    /// Uniform value in `[-1.0, 1.0)` derived from the top 53 bits.
    fn next_bipolar(&mut self) -> f64 {
        let unit = (self.next_u64() >> 11) as f64 * (1.0 / ((1_u64 << 53) as f64));
        2.0 * unit - 1.0
    }
}

struct Grain {
    onset: i64,
    read_start: f64,
    pitch: f64,
}

fn read_linear_clamped_silence(source: &[Sample], position: f64) -> f64 {
    if position < -1.0 || position >= source.len() as f64 {
        return 0.0;
    }
    let left_f = position.floor();
    let fraction = position - left_f;
    let left_i = left_f as isize;
    let a = usize::try_from(left_i)
        .ok()
        .and_then(|idx| source.get(idx))
        .map_or(0.0, |s| s.to_f64());
    let b = left_i
        .checked_add(1)
        .and_then(|i| usize::try_from(i).ok())
        .and_then(|idx| source.get(idx))
        .map_or(0.0, |s| s.to_f64());
    a + (b - a) * fraction
}

/// Applies seed-deterministic granular synthesis/processing to `input`.
///
/// Output channel count and frame count match `input`. Grain trigger positions,
/// read-position jitter, and pitch jitter are shared across all channels, while
/// each channel's audio is synthesized independently. Reads past the ends of
/// the buffer yield silence without looping. Floating-point windowing,
/// interpolation, and overlap-add classify this operation as `Pure`. Each
/// output sample is quantized once to signed Q4.28 using ties-to-even rounding
/// and saturation.
pub fn granular(input: &AudioBuffer, spec: GranularSpec) -> Result<AudioBuffer, GranularError> {
    if !spec.grain_seconds.is_finite() || spec.grain_seconds <= 0.0 {
        return Err(GranularError::InvalidGrainDuration);
    }
    if !spec.density_hz.is_finite() || spec.density_hz <= 0.0 {
        return Err(GranularError::InvalidDensity);
    }
    if !spec.pitch_ratio.is_finite() || spec.pitch_ratio <= 0.0 {
        return Err(GranularError::InvalidPitchRatio);
    }
    if !spec.position_jitter_seconds.is_finite() || spec.position_jitter_seconds < 0.0 {
        return Err(GranularError::InvalidPositionJitter);
    }
    if !spec.pitch_jitter.is_finite() || !(0.0..1.0).contains(&spec.pitch_jitter) {
        return Err(GranularError::InvalidPitchJitter);
    }
    if !spec.mix.is_finite() || !(0.0..=1.0).contains(&spec.mix) {
        return Err(GranularError::InvalidMix);
    }

    let channel_count = input.channel_count();
    let frames = input.frame_count();
    if frames == 0 {
        return AudioBuffer::silence(channel_count, 0).map_err(|_| GranularError::Allocation);
    }

    let rate = spec.sample_rate.get() as f64;
    let grain_frames_f = (spec.grain_seconds * rate).round();
    if !grain_frames_f.is_finite() || grain_frames_f > usize::MAX as f64 {
        return Err(GranularError::Allocation);
    }
    let grain_frames = (grain_frames_f as usize).max(1);

    let spacing = rate / spec.density_hz;
    if !spacing.is_finite() || spacing <= 0.0 {
        return Err(GranularError::InvalidDensity);
    }

    let num_slots_f = (frames as f64 / spacing).ceil();
    if !num_slots_f.is_finite() || num_slots_f > usize::MAX as f64 {
        return Err(GranularError::Allocation);
    }
    let num_slots = (num_slots_f as usize).max(1);

    // Precompute periodic Hann window for the grain length.
    let mut window = Vec::new();
    window
        .try_reserve_exact(grain_frames)
        .map_err(|_| GranularError::Allocation)?;
    if grain_frames == 1 {
        window.push(1.0);
    } else {
        let gf = grain_frames as f64;
        for j in 0..grain_frames {
            window.push(0.5 * (1.0 - (core::f64::consts::TAU * j as f64 / gf).cos()));
        }
    }

    // Build shared grain schedule once using SplitMix64 so all channels align.
    let pos_jitter_frames = spec.position_jitter_seconds * rate;
    let onset_jitter_span = 0.25 * spacing;
    let mut rng = SplitMix64::new(spec.seed);

    let mut grains = Vec::new();
    grains
        .try_reserve_exact(num_slots)
        .map_err(|_| GranularError::Allocation)?;
    let frames_i64 = i64::try_from(frames).map_err(|_| GranularError::Allocation)?;
    let grain_frames_i64 = i64::try_from(grain_frames).map_err(|_| GranularError::Allocation)?;

    for k in 0..num_slots {
        let u_onset = rng.next_bipolar();
        let u_pos = rng.next_bipolar();
        let u_pitch = rng.next_bipolar();

        let onset_f = (k as f64 * spacing + u_onset * onset_jitter_span).round();
        if !onset_f.is_finite() {
            return Err(GranularError::NonFinite);
        }
        let onset = onset_f as i64;
        if onset >= frames_i64 || onset.saturating_add(grain_frames_i64) <= 0 {
            continue;
        }
        let read_start = onset_f + u_pos * pos_jitter_frames;
        let pitch = spec.pitch_ratio * (1.0 + u_pitch * spec.pitch_jitter);
        if !read_start.is_finite() || !pitch.is_finite() || pitch <= 0.0 {
            return Err(GranularError::NonFinite);
        }
        grains.push(Grain {
            onset,
            read_start,
            pitch,
        });
    }

    // Normalize dense clouds by expected Hann overlap sum while leaving sparse grains unboosted.
    let expected_overlap_sum = (0.5 * spec.grain_seconds * spec.density_hz).max(1.0);
    let inv_norm = 1.0 / expected_overlap_sum;
    let dry_gain = 1.0 - spec.mix;
    let wet_gain = spec.mix;

    let mut wet_buf = Vec::new();
    wet_buf
        .try_reserve_exact(frames)
        .map_err(|_| GranularError::Allocation)?;
    wet_buf.resize(frames, 0.0_f64);

    let mut channels = Vec::new();
    channels
        .try_reserve_exact(channel_count)
        .map_err(|_| GranularError::Allocation)?;

    for channel_index in 0..channel_count {
        let source = input
            .channel(channel_index)
            .ok_or(GranularError::Allocation)?;
        wet_buf.fill(0.0);

        for grain in &grains {
            let start_j = if grain.onset < 0 {
                (-grain.onset) as usize
            } else {
                0
            };
            let max_out = frames_i64 - grain.onset;
            let end_j = (max_out as usize).min(grain_frames);

            for (j, &w) in window.iter().enumerate().take(end_j).skip(start_j) {
                let out_idx = (grain.onset + j as i64) as usize;
                let src_pos = grain.read_start + j as f64 * grain.pitch;
                let sample = read_linear_clamped_silence(source, src_pos);
                wet_buf[out_idx] += sample * w;
            }
        }

        let mut out_channel = Vec::new();
        out_channel
            .try_reserve_exact(frames)
            .map_err(|_| GranularError::Allocation)?;
        for (&dry_sample, &wet_accum) in source.iter().zip(&wet_buf) {
            let dry = dry_sample.to_f64();
            let wet = wet_accum * inv_norm;
            let value = dry_gain * dry + wet_gain * wet;
            if !wet.is_finite() || !value.is_finite() {
                return Err(GranularError::NonFinite);
            }
            let quantized = Sample::from_f64(value).ok_or(GranularError::NonFinite)?;
            out_channel.push(quantized);
        }
        channels.push(out_channel);
    }

    AudioBuffer::from_channels(channels).map_err(|_| GranularError::Allocation)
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

    fn base_spec() -> GranularSpec {
        GranularSpec {
            grain_seconds: 0.05,
            density_hz: 40.0,
            pitch_ratio: 1.5,
            position_jitter_seconds: 0.01,
            pitch_jitter: 0.05,
            seed: 42,
            mix: 1.0,
            sample_rate: sample_rate(),
        }
    }

    #[test]
    fn deterministic_for_same_seed_and_changes_for_different_seed() {
        let rate = sample_rate();
        let input = sine(SineSpec {
            frequency_hz: 440.0,
            amplitude: Sample::from_f64(0.6).unwrap(),
            frames: FrameCount::new(12_000),
            sample_rate: rate,
            phase_cycles: 0.0,
        })
        .unwrap();

        let spec_a = base_spec();
        let out_a1 = granular(&input, spec_a).unwrap();
        let out_a2 = granular(&input, spec_a).unwrap();
        assert_eq!(out_a1, out_a2);

        let spec_b = GranularSpec { seed: 99, ..spec_a };
        let out_b = granular(&input, spec_b).unwrap();
        assert_ne!(out_a1, out_b);

        // Even with zero position/pitch jitter, onset jitter still varies deterministically with seed.
        let zero_jit_a = GranularSpec {
            position_jitter_seconds: 0.0,
            pitch_jitter: 0.0,
            ..spec_a
        };
        let zero_jit_b = GranularSpec {
            seed: 99,
            ..zero_jit_a
        };
        assert_ne!(
            granular(&input, zero_jit_a).unwrap(),
            granular(&input, zero_jit_b).unwrap()
        );
    }

    #[test]
    fn pitch_ratio_two_with_zero_jitter_doubles_dominant_sine_pitch() {
        let rate = sample_rate();
        let frames = 48_000_u64;
        let input = sine(SineSpec {
            frequency_hz: 440.0,
            amplitude: Sample::from_f64(0.7).unwrap(),
            frames: FrameCount::new(frames),
            sample_rate: rate,
            phase_cycles: 0.0,
        })
        .unwrap();

        let out = granular(
            &input,
            GranularSpec {
                grain_seconds: 0.05,
                density_hz: 40.0,
                pitch_ratio: 2.0,
                position_jitter_seconds: 0.0,
                pitch_jitter: 0.0,
                seed: 7,
                mix: 1.0,
                sample_rate: rate,
            },
        )
        .unwrap();
        assert_eq!(out.frame_count(), frames as usize);

        let fft_size = 16_384;
        let audio = PositionedAudio::new(FramePosition::new(0), out).unwrap();
        let range = FrameRange::new(
            FramePosition::new(8_192),
            FramePosition::new(8_192 + 16_384),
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
            (peak_hz - 880.0).abs() < 30.0,
            "expected dominant pitch near 880 Hz for pitch_ratio=2.0, got {peak_hz} Hz"
        );
        assert!(*peak_mag > 0.05);
    }

    #[test]
    fn silence_mix_zero_non_looping_tail_and_shared_multichannel_layout() {
        let rate = sample_rate();
        let spec = base_spec();

        for frames in [0_usize, 1, 100, 2_048] {
            let silent = AudioBuffer::silence(2, frames).unwrap();
            let out = granular(&silent, spec).unwrap();
            assert_eq!(out.channel_count(), 2);
            assert_eq!(out.frame_count(), frames);
            assert_eq!(out, silent);
        }

        // mix = 0.0 returns input unchanged bit-for-bit.
        let tone = sine(SineSpec {
            frequency_hz: 330.0,
            amplitude: Sample::from_f64(0.6).unwrap(),
            frames: FrameCount::new(4_096),
            sample_rate: rate,
            phase_cycles: 0.0,
        })
        .unwrap();
        let stereo_same = AudioBuffer::from_channels(vec![
            tone.channel(0).unwrap().to_vec(),
            tone.channel(0).unwrap().to_vec(),
        ])
        .unwrap();
        let dry = granular(&stereo_same, GranularSpec { mix: 0.0, ..spec }).unwrap();
        assert_eq!(dry, stereo_same);

        // Shared grain placement across channels: identical stereo channels produce identical output.
        let wet_same = granular(&stereo_same, spec).unwrap();
        assert_eq!(wet_same.channel(0).unwrap(), wet_same.channel(1).unwrap());

        // Channel independence: silent channel 1 stays exact silence.
        let stereo_indep = AudioBuffer::from_channels(vec![
            tone.channel(0).unwrap().to_vec(),
            vec![Sample::SILENCE; 4_096],
        ])
        .unwrap();
        let wet_indep = granular(&stereo_indep, spec).unwrap();
        assert_eq!(wet_indep.channel(0).unwrap(), wet_same.channel(0).unwrap());
        assert!(
            wet_indep
                .channel(1)
                .unwrap()
                .iter()
                .all(|&s| s == Sample::SILENCE)
        );

        // Reads past buffer end return silence (no looping back to frame 0).
        let mut pulse_start = vec![Sample::SILENCE; 24_000];
        pulse_start[0..100].fill(Sample::ONE);
        let pulse_buf = AudioBuffer::from_channels(vec![pulse_start]).unwrap();
        let non_loop = granular(
            &pulse_buf,
            GranularSpec {
                grain_seconds: 0.05,
                density_hz: 40.0,
                pitch_ratio: 2.0,
                position_jitter_seconds: 0.0,
                pitch_jitter: 0.0,
                seed: 1,
                mix: 1.0,
                sample_rate: rate,
            },
        )
        .unwrap();
        assert!(
            non_loop.channel(0).unwrap()[12_000..]
                .iter()
                .all(|&s| s == Sample::SILENCE),
            "expected late region to stay silent without looping"
        );
    }

    #[test]
    fn rejects_invalid_parameters() {
        let input = AudioBuffer::from_channels(vec![vec![Sample::ONE; 256]]).unwrap();
        let empty = AudioBuffer::silence(1, 0).unwrap();
        let valid = base_spec();

        for bad_grain in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -0.05, 0.0] {
            let spec = GranularSpec {
                grain_seconds: bad_grain,
                ..valid
            };
            assert_eq!(
                granular(&input, spec),
                Err(GranularError::InvalidGrainDuration)
            );
            assert_eq!(
                granular(&empty, spec),
                Err(GranularError::InvalidGrainDuration)
            );
        }

        for bad_density in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -10.0, 0.0] {
            let spec = GranularSpec {
                density_hz: bad_density,
                ..valid
            };
            assert_eq!(granular(&input, spec), Err(GranularError::InvalidDensity));
        }

        for bad_pitch in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1.0, 0.0] {
            let spec = GranularSpec {
                pitch_ratio: bad_pitch,
                ..valid
            };
            assert_eq!(
                granular(&input, spec),
                Err(GranularError::InvalidPitchRatio)
            );
        }

        for bad_pos in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1e-6] {
            let spec = GranularSpec {
                position_jitter_seconds: bad_pos,
                ..valid
            };
            assert_eq!(
                granular(&input, spec),
                Err(GranularError::InvalidPositionJitter)
            );
        }

        for bad_pj in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -0.01, 1.0, 1.5] {
            let spec = GranularSpec {
                pitch_jitter: bad_pj,
                ..valid
            };
            assert_eq!(
                granular(&input, spec),
                Err(GranularError::InvalidPitchJitter)
            );
        }

        for bad_mix in [
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            -1e-9,
            1.0 + 1e-9,
        ] {
            let spec = GranularSpec {
                mix: bad_mix,
                ..valid
            };
            assert_eq!(granular(&input, spec), Err(GranularError::InvalidMix));
        }
    }

    #[test]
    fn graph_node_preserves_position_is_pure_and_caches_by_all_parameters() {
        let rate = sample_rate();
        let tone = sine(SineSpec {
            frequency_hz: 440.0,
            amplitude: Sample::from_f64(0.6).unwrap(),
            frames: FrameCount::new(4_096),
            sample_rate: rate,
            phase_cycles: 0.0,
        })
        .unwrap();
        let source = Arc::new(PositionedAudio::new(FramePosition::new(-15), tone).unwrap());
        let spec = base_spec();

        let mut graph = AudioGraph::default();
        assert_eq!(
            graph.add_node(2, AudioOp::Granular(spec), 0, 1),
            Err(GraphError::InvalidPort)
        );
        assert_eq!(
            graph.add_node(2, AudioOp::Granular(spec), 2, 1),
            Err(GraphError::InvalidPort)
        );
        graph
            .add_node(1, AudioOp::Source(source.clone()), 0, 1)
            .unwrap();
        graph.add_node(2, AudioOp::Granular(spec), 1, 1).unwrap();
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
        assert_eq!(uncached.start(), FramePosition::new(-15));
        assert_eq!(uncached.buffer(), &granular(source.buffer(), spec).unwrap());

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
            GranularSpec {
                grain_seconds: 0.03,
                ..spec
            },
            GranularSpec {
                density_hz: 60.0,
                ..spec
            },
            GranularSpec {
                pitch_ratio: 0.75,
                ..spec
            },
            GranularSpec {
                position_jitter_seconds: 0.03,
                ..spec
            },
            GranularSpec {
                pitch_jitter: 0.2,
                ..spec
            },
            GranularSpec { seed: 100, ..spec },
            GranularSpec { mix: 0.5, ..spec },
            GranularSpec {
                sample_rate: SampleRate::new(44_100).unwrap(),
                ..spec
            },
        ];
        for variant in variants {
            let mut g = AudioGraph::default();
            g.add_node(1, AudioOp::Source(source.clone()), 0, 1)
                .unwrap();
            g.add_node(2, AudioOp::Granular(variant), 1, 1).unwrap();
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
                AudioOp::Granular(GranularSpec {
                    pitch_jitter: 1.0,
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
