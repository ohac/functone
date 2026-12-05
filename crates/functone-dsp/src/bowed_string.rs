//! Bowed-string digital waveguide mono synthesizer with nonlinear stick-slip
//! friction.
//!
//! Models a bowed string using a fractional-delay waveguide loop with an
//! internal passive low-pass filter, exact fundamental phase-delay
//! compensation (matching [`crate::karplus_strong`]), and an STK-style
//! nonlinear bow-string reflection function that produces natural Helmholtz
//! stick-slip self-oscillation. The string is initialized with tiny
//! seed-deterministic SplitMix64 noise.
//!
//! # Scope and stability notes
//!
//! - Bow position modeling is intentionally out of scope: the internal nut and
//!   bridge delay split uses a fixed ratio (`0.127236`).
//! - To guarantee bounded output across the entire valid parameter domain
//!   (including `damping = 0.0` with maximum bow pressure and velocity), a
//!   gentle `tanh` soft limiter (`LIMIT * (x / LIMIT).tanh()`) is applied inside
//!   the waveguide feedback loop.

use functone_core::{AudioBuffer, FrameCount, Sample, SampleRate};

/// Fixed internal bridge-to-total-length ratio (classic STK violin default).
/// Bow position is not parameterized in this module.
const FIXED_BOW_RATIO: f64 = 0.127_236;
/// Passive two-point loop low-pass blend (same formulation as `KarplusStrong`).
const LOOP_LP_BLEND: f64 = 0.4;
/// Maximum normalized bow velocity mapped from `bow_velocity = 1.0`.
const MAX_BOW_VELOCITY: f64 = 0.25;
/// Tiny initial string noise amplitude used to break symmetry deterministically.
const INITIAL_NOISE_AMPLITUDE: f64 = 1e-4;
/// Gentle feedback-loop soft-saturation ceiling to guarantee non-divergence.
const LOOP_SATURATION_LIMIT: f64 = 2.0;
/// Output gain scaling nominal bridge velocity to full-scale `amplitude`.
const OUTPUT_GAIN: f64 = 2.5;
/// One-pole DC-blocker cutoff frequency in Hz.
const DC_BLOCKER_HZ: f64 = 10.0;

/// Parameters for a bowed-string waveguide mono synthesizer.
///
/// Bow position modeling is out of scope (fixed internally). A gentle `tanh`
/// soft limiter is applied inside the feedback loop so all valid parameter
/// combinations remain strictly bounded.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BowedStringSpec {
    /// Fundamental pitch frequency in Hz. Must be finite and in `(0, sample_rate / 2)`.
    pub frequency_hz: f64,
    /// Bow pressure in `[0.0, 1.0]` controlling the stick-slip reflection
    /// table slope (higher pressure widens the sticking region).
    pub bow_pressure: f64,
    /// Bow velocity in `[0.0, 1.0]` (`0.0` = stationary bow).
    pub bow_velocity: f64,
    /// Feedback-loop damping amount in `[0.0, 1.0]`, matching
    /// [`crate::KarplusStrongSpec::damping`]: per-period feedback gain is
    /// `1.0 - damping`.
    pub damping: f64,
    /// Explicit SplitMix64 seed for the tiny initial string-noise excitation.
    pub seed: u64,
    /// Output linear amplitude scale in signed Q4.28 storage.
    pub amplitude: Sample,
    /// Number of mono output frames to generate.
    pub frames: FrameCount,
    /// Explicit sample rate.
    pub sample_rate: SampleRate,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BowedStringError {
    InvalidFrequency,
    InvalidBowPressure,
    InvalidBowVelocity,
    InvalidDamping,
    NonFinite,
    Allocation,
}

impl core::fmt::Display for BowedStringError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for BowedStringError {}

fn next_splitmix64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut word = *state;
    word = (word ^ (word >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    word = (word ^ (word >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    word ^= word >> 31;
    word
}

/// STK-style nonlinear bow-string reflection function:
/// `min(1.0, (|slope * delta_v| + 0.75)^-4)`.
fn bow_reflection(delta_v: f64, slope: f64) -> f64 {
    let x = (delta_v * slope).abs() + 0.75;
    let inv = x.powi(-4);
    inv.min(1.0)
}

fn soft_limit(value: f64) -> f64 {
    LOOP_SATURATION_LIMIT * (value / LOOP_SATURATION_LIMIT).tanh()
}

/// Generates one mono bowed-string waveguide synthesizer buffer.
///
/// All feedback stays internal to this function. A gentle `tanh` soft limiter
/// inside the waveguide loop guarantees bounded output across all valid
/// parameters. Floating-point waveguide recursion, nonlinear friction
/// evaluation, and filtering classify this operation as `Pure`. Each output
/// sample is quantized once to signed Q4.28 using ties-to-even rounding and
/// saturation.
pub fn bowed_string(spec: BowedStringSpec) -> Result<AudioBuffer, BowedStringError> {
    let rate = spec.sample_rate.get() as f64;
    if !spec.frequency_hz.is_finite() || spec.frequency_hz <= 0.0 || spec.frequency_hz >= rate / 2.0
    {
        return Err(BowedStringError::InvalidFrequency);
    }
    if !spec.bow_pressure.is_finite() || !(0.0..=1.0).contains(&spec.bow_pressure) {
        return Err(BowedStringError::InvalidBowPressure);
    }
    if !spec.bow_velocity.is_finite() || !(0.0..=1.0).contains(&spec.bow_velocity) {
        return Err(BowedStringError::InvalidBowVelocity);
    }
    if !spec.damping.is_finite() || !(0.0..=1.0).contains(&spec.damping) {
        return Err(BowedStringError::InvalidDamping);
    }

    let omega = core::f64::consts::TAU * spec.frequency_hz / rate;
    let w0 = 0.5 * (1.0 + LOOP_LP_BLEND);
    let w1 = 0.5 * (1.0 - LOOP_LP_BLEND);

    // Compensate the loop low-pass filter's exact phase delay at the fundamental
    // so the total round-trip loop phase at `omega` equals 2π.
    let lp_phase = (w1 * omega.sin()).atan2(w0 + w1 * omega.cos());
    let delay_phase = core::f64::consts::TAU - lp_phase;
    let delay_samples = delay_phase / omega;
    if !delay_samples.is_finite() || delay_samples < 2.0 {
        return Err(BowedStringError::InvalidFrequency);
    }

    let total_int_f = delay_samples.floor();
    if total_int_f > usize::MAX as f64 {
        return Err(BowedStringError::Allocation);
    }
    let total_int = total_int_f as usize;
    let bridge_delay = ((FIXED_BOW_RATIO * delay_samples).round() as usize)
        .max(1)
        .min(total_int - 1);
    let neck_int_delay = total_int - bridge_delay;

    let neck_ring_len = neck_int_delay
        .checked_add(2)
        .ok_or(BowedStringError::Allocation)?;
    let bridge_ring_len = bridge_delay
        .checked_add(1)
        .ok_or(BowedStringError::Allocation)?;

    let frames = usize::try_from(spec.frames.get()).map_err(|_| BowedStringError::Allocation)?;
    if frames == 0 {
        return AudioBuffer::silence(1, 0).map_err(|_| BowedStringError::Allocation);
    }

    // Solve for the linear-interpolation weight `frac` in [0, 1] on the neck
    // delay line so the combined delay + LP phase at `omega` equals 2π.
    let frac_phase = (delay_phase - total_int_f * omega).clamp(0.0, omega);
    let sin_theta = frac_phase.sin();
    let sin_rest = (omega - frac_phase).sin();
    let denom = sin_rest + sin_theta;
    let frac = if denom > 0.0 {
        (sin_theta / denom).clamp(0.0, 1.0)
    } else {
        0.0
    };

    let mut neck_ring = Vec::new();
    neck_ring
        .try_reserve_exact(neck_ring_len)
        .map_err(|_| BowedStringError::Allocation)?;
    neck_ring.resize(neck_ring_len, 0.0_f64);

    let mut bridge_ring = Vec::new();
    bridge_ring
        .try_reserve_exact(bridge_ring_len)
        .map_err(|_| BowedStringError::Allocation)?;
    bridge_ring.resize(bridge_ring_len, 0.0_f64);

    // Seed-deterministic tiny noise initializes the string to break symmetry.
    let mut prng_state = spec.seed;
    let noise_scale = INITIAL_NOISE_AMPLITUDE / ((1_u64 << 31) as f64);
    for slot in &mut neck_ring {
        let raw = (next_splitmix64(&mut prng_state) >> 32) as u32 as i32;
        *slot = raw as f64 * noise_scale;
    }
    for slot in &mut bridge_ring {
        let raw = (next_splitmix64(&mut prng_state) >> 32) as u32 as i32;
        *slot = raw as f64 * noise_scale;
    }

    let mut channel = Vec::new();
    channel
        .try_reserve_exact(frames)
        .map_err(|_| BowedStringError::Allocation)?;

    let feedback_gain = 1.0 - spec.damping;
    let bow_vel = MAX_BOW_VELOCITY * spec.bow_velocity;
    let bow_slope = 5.0 - 4.0 * spec.bow_pressure;
    let amplitude = spec.amplitude.to_f64();
    let dc_r = (-core::f64::consts::TAU * DC_BLOCKER_HZ / rate).exp();

    let mut neck_write = 0_usize;
    let mut bridge_write = 0_usize;
    let mut prev_bridge_delayed = 0.0_f64;
    let mut dc_x1 = 0.0_f64;
    let mut dc_y1 = 0.0_f64;

    for _ in 0..frames {
        // Read fractionally delayed wave returning from the nut.
        let neck_idx0 = if neck_write + 2 < neck_ring_len {
            neck_write + 2
        } else {
            neck_write + 2 - neck_ring_len
        };
        let neck_idx1 = if neck_write + 1 < neck_ring_len {
            neck_write + 1
        } else {
            0
        };
        let neck_delayed = (1.0 - frac) * neck_ring[neck_idx0] + frac * neck_ring[neck_idx1];
        let nut_reflection = -neck_delayed;

        // Read integer-delayed wave returning from the bridge, low-pass + damp + invert.
        let bridge_read = if bridge_write + 1 < bridge_ring_len {
            bridge_write + 1
        } else {
            0
        };
        let bridge_delayed = bridge_ring[bridge_read];
        let bridge_filtered = w0 * bridge_delayed + w1 * prev_bridge_delayed;
        prev_bridge_delayed = bridge_delayed;
        let bridge_reflection = -feedback_gain * bridge_filtered;

        // Nonlinear bow-string stick-slip interaction (STK BowTable form).
        let string_velocity = bridge_reflection + nut_reflection;
        let delta_v = bow_vel - string_velocity;
        let new_velocity = delta_v * bow_reflection(delta_v, bow_slope);

        let next_neck = soft_limit(bridge_reflection + new_velocity);
        let next_bridge = soft_limit(nut_reflection + new_velocity);
        if !next_neck.is_finite() || !next_bridge.is_finite() {
            return Err(BowedStringError::NonFinite);
        }

        neck_ring[neck_write] = next_neck;
        neck_write = neck_idx1;
        bridge_ring[bridge_write] = next_bridge;
        bridge_write = bridge_read;

        // Remove DC offset from unidirectional bow velocity before output scaling.
        let dc_out = bridge_reflection - dc_x1 + dc_r * dc_y1;
        dc_x1 = bridge_reflection;
        dc_y1 = dc_out;

        let value = amplitude * OUTPUT_GAIN * dc_out;
        if !value.is_finite() {
            return Err(BowedStringError::NonFinite);
        }
        let sample = Sample::from_f64(value).ok_or(BowedStringError::NonFinite)?;
        channel.push(sample);
    }

    AudioBuffer::from_channels(vec![channel]).map_err(|_| BowedStringError::Allocation)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{AnalysisWindow, Measurement, level_statistics, spectrum};
    use crate::{AudioGraph, AudioOp, GraphError, MemoryRenderCache, Reproducibility};
    use functone_core::{FramePosition, FrameRange, PositionedAudio};

    fn sample_rate() -> SampleRate {
        SampleRate::new(48_000).unwrap()
    }

    fn base_spec() -> BowedStringSpec {
        BowedStringSpec {
            frequency_hz: 440.0,
            bow_pressure: 0.65,
            bow_velocity: 0.6,
            damping: 0.04,
            seed: 0x1234_5678,
            amplitude: Sample::from_f64(0.8).unwrap(),
            frames: FrameCount::new(48_000),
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

    fn dominant_frequency_hz(
        buffer: &AudioBuffer,
        rate: SampleRate,
        range: FrameRange,
        fft_size: usize,
    ) -> f64 {
        let audio = PositionedAudio::new(FramePosition::new(0), buffer.clone()).unwrap();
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
        assert!(
            *peak_mag > 0.01,
            "expected clear spectral peak, got {peak_mag}"
        );
        peak_bin as f64 * bin_hz
    }

    #[test]
    fn sustains_continuously_into_late_output_and_is_seed_deterministic() {
        let spec = base_spec();
        let first = bowed_string(spec).unwrap();
        let second = bowed_string(spec).unwrap();
        assert_eq!(first, second);
        assert_eq!(first.channel_count(), 1);
        assert_eq!(first.frame_count(), 48_000);

        let audio = PositionedAudio::new(FramePosition::new(0), first.clone()).unwrap();
        let mid_rms = rms_linear(
            &audio,
            FrameRange::new(FramePosition::new(16_000), FramePosition::new(28_000)).unwrap(),
        );
        let late_rms = rms_linear(
            &audio,
            FrameRange::new(FramePosition::new(36_000), FramePosition::new(48_000)).unwrap(),
        );
        assert!(
            late_rms > 0.02,
            "expected sustained bowed-string energy in second half, got late_rms={late_rms}"
        );
        assert!(
            late_rms > mid_rms * 0.5,
            "expected continuous sustain rather than plucked decay: mid={mid_rms}, late={late_rms}"
        );

        let other = bowed_string(BowedStringSpec {
            seed: spec.seed.wrapping_add(1),
            ..spec
        })
        .unwrap();
        assert_ne!(first, other);
    }

    #[test]
    fn dominant_pitch_matches_frequency_hz() {
        let rate = sample_rate();
        let fft_size = 16_384;
        let range = FrameRange::new(
            FramePosition::new(24_000),
            FramePosition::new(24_000 + 16_384),
        )
        .unwrap();

        for target_hz in [220.0, 329.627_56, 440.0, 659.255_11] {
            let buf = bowed_string(BowedStringSpec {
                frequency_hz: target_hz,
                frames: FrameCount::new(44_000),
                ..base_spec()
            })
            .unwrap();
            let peak_hz = dominant_frequency_hz(&buf, rate, range, fft_size);
            let rel_err = (peak_hz - target_hz).abs() / target_hz;
            assert!(
                rel_err < 0.03,
                "expected dominant pitch near {target_hz} Hz, got {peak_hz} Hz (rel_err={rel_err})"
            );
        }
    }

    #[test]
    fn all_parameter_corners_remain_finite_and_bounded() {
        let rate = sample_rate();
        for pressure in [0.0, 1.0] {
            for velocity in [0.0, 1.0] {
                for damping in [0.0, 1.0] {
                    let buf = bowed_string(BowedStringSpec {
                        frequency_hz: 440.0,
                        bow_pressure: pressure,
                        bow_velocity: velocity,
                        damping,
                        seed: 99,
                        amplitude: Sample::ONE,
                        frames: FrameCount::new(8_000),
                        sample_rate: rate,
                    })
                    .unwrap();
                    assert_eq!(buf.frame_count(), 8_000);
                    let peak = buf
                        .channel(0)
                        .unwrap()
                        .iter()
                        .map(|s| s.to_f64().abs())
                        .fold(0.0_f64, f64::max);
                    assert!(
                        peak.is_finite() && peak <= 8.0,
                        "corner ({pressure}, {velocity}, {damping}) produced unbounded peak {peak}"
                    );
                }
            }
        }
    }

    #[test]
    fn rejects_invalid_parameters_and_handles_zero_frames() {
        let base = base_spec();
        let empty = bowed_string(BowedStringSpec {
            frames: FrameCount::new(0),
            ..base
        })
        .unwrap();
        assert_eq!(empty.channel_count(), 1);
        assert_eq!(empty.frame_count(), 0);

        for bad_freq in [
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            -10.0,
            0.0,
            24_000.0,
            48_000.0,
        ] {
            assert_eq!(
                bowed_string(BowedStringSpec {
                    frequency_hz: bad_freq,
                    ..base
                }),
                Err(BowedStringError::InvalidFrequency)
            );
        }

        for bad_p in [
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            -1e-9,
            1.0 + 1e-9,
        ] {
            assert_eq!(
                bowed_string(BowedStringSpec {
                    bow_pressure: bad_p,
                    ..base
                }),
                Err(BowedStringError::InvalidBowPressure)
            );
            assert_eq!(
                bowed_string(BowedStringSpec {
                    bow_velocity: bad_p,
                    ..base
                }),
                Err(BowedStringError::InvalidBowVelocity)
            );
            assert_eq!(
                bowed_string(BowedStringSpec {
                    damping: bad_p,
                    ..base
                }),
                Err(BowedStringError::InvalidDamping)
            );
        }
    }

    #[test]
    fn graph_node_renders_is_pure_and_caches_by_all_parameters() {
        let spec = BowedStringSpec {
            frames: FrameCount::new(1_024),
            ..base_spec()
        };

        let mut graph = AudioGraph::default();
        assert_eq!(
            graph.add_node(1, AudioOp::BowedString(spec), 1, 1),
            Err(GraphError::InvalidPort)
        );
        graph.add_node(1, AudioOp::BowedString(spec), 0, 1).unwrap();
        assert_eq!(
            graph.intrinsic_reproducibility(1),
            Ok(Reproducibility::Pure)
        );
        assert_eq!(
            graph.effective_reproducibility((1, 0)),
            Ok(Reproducibility::Pure)
        );

        let uncached = graph.render((1, 0)).unwrap();
        assert_eq!(uncached.start(), FramePosition::new(0));
        assert_eq!(uncached.buffer(), &bowed_string(spec).unwrap());

        let mut cache = MemoryRenderCache::default();
        let cached = graph
            .render_cached((1, 0), spec.sample_rate, "native-v1", &mut cache)
            .unwrap();
        assert_eq!(*cached, *uncached);
        let again = graph
            .render_cached((1, 0), spec.sample_rate, "native-v1", &mut cache)
            .unwrap();
        assert_eq!(*again, *cached);
        assert_eq!(cache.stats().hits, 1);
        assert_eq!(cache.stats().renders, 1);

        let before_env = cache.stats().renders;
        graph
            .render_cached((1, 0), spec.sample_rate, "native-v2", &mut cache)
            .unwrap();
        assert_eq!(cache.stats().renders, before_env + 1);

        let variants = [
            BowedStringSpec {
                frequency_hz: 330.0,
                ..spec
            },
            BowedStringSpec {
                bow_pressure: 0.35,
                ..spec
            },
            BowedStringSpec {
                bow_velocity: 0.9,
                ..spec
            },
            BowedStringSpec {
                damping: 0.1,
                ..spec
            },
            BowedStringSpec { seed: 777, ..spec },
            BowedStringSpec {
                amplitude: Sample::from_f64(0.4).unwrap(),
                ..spec
            },
            BowedStringSpec {
                frames: FrameCount::new(1_025),
                ..spec
            },
            BowedStringSpec {
                sample_rate: SampleRate::new(44_100).unwrap(),
                ..spec
            },
        ];
        for variant in variants {
            let mut g = AudioGraph::default();
            g.add_node(1, AudioOp::BowedString(variant), 0, 1).unwrap();
            let before = cache.stats().renders;
            let rendered = g
                .render_cached((1, 0), variant.sample_rate, "native-v1", &mut cache)
                .unwrap();
            assert_eq!(cache.stats().renders, before + 1);
            assert_ne!(*rendered, *cached);
        }

        let mut bad_graph = AudioGraph::default();
        bad_graph
            .add_node(
                1,
                AudioOp::BowedString(BowedStringSpec {
                    bow_pressure: 1.5,
                    ..spec
                }),
                0,
                1,
            )
            .unwrap();
        assert_eq!(bad_graph.render((1, 0)), Err(GraphError::RenderFailure));
    }
}
