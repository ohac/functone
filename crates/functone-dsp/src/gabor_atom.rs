//! Gaussian-windowed mono sine wave (Gabor) atom.
//!
//! Pairs with [`crate::damped_sine`] (one-sided exponential decay for attack
//! transients) as a symmetric-envelope Matching Pursuit dictionary atom for
//! sustained tonal components.

use functone_core::{AudioBuffer, FrameCount, Sample, SampleRate};

/// Parameters for a Gaussian-windowed mono sine wave (Gabor) atom.
///
/// At frame index `n` (with elapsed time `t = n / sample_rate`), the atom
/// evaluates analytically without phase or envelope accumulation:
/// `amplitude * exp(-0.5 * ((t - center_seconds) / sigma_seconds)^2)
/// * sin(2π * (phase_cycles + frequency_hz * t))`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GaborAtomSpec {
    /// Oscillation frequency in Hz. Must be finite and in `[0, sample_rate / 2)`.
    pub frequency_hz: f64,
    /// Center time of the Gaussian window in seconds.
    /// Must be finite and non-negative (`>= 0.0`); may exceed the rendered
    /// buffer duration, in which case only the portion of the Gaussian tail
    /// falling within `[0, frames / sample_rate)` is emitted.
    pub center_seconds: f64,
    /// Standard deviation (`sigma`) of the Gaussian window in seconds.
    /// Must be finite and strictly positive (`> 0.0`).
    pub sigma_seconds: f64,
    /// Peak linear amplitude at `t = center_seconds` in signed Q4.28 storage.
    pub amplitude: Sample,
    /// Initial phase in cycles at frame zero. Must be finite.
    pub phase_cycles: f64,
    /// Number of output frames to generate.
    pub frames: FrameCount,
    /// Explicit sample rate for converting integer frame indices.
    pub sample_rate: SampleRate,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GaborAtomError {
    InvalidFrequency,
    InvalidCenter,
    InvalidSigma,
    InvalidPhase,
    NonFinite,
    Allocation,
}

impl core::fmt::Display for GaborAtomError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for GaborAtomError {}

/// Generates one mono Gaussian-windowed sine wave (Gabor) atom buffer.
///
/// Phase and Gaussian envelope are evaluated analytically per frame without
/// accumulation. Floating-point trigonometry and exponential evaluation
/// classify this operation as `Pure`. Each output sample is quantized once to
/// signed Q4.28 using ties-to-even rounding and saturation.
pub fn gabor_atom(spec: GaborAtomSpec) -> Result<AudioBuffer, GaborAtomError> {
    let rate = spec.sample_rate.get() as f64;
    if !spec.frequency_hz.is_finite() || spec.frequency_hz < 0.0 || spec.frequency_hz >= rate / 2.0
    {
        return Err(GaborAtomError::InvalidFrequency);
    }
    if !spec.center_seconds.is_finite() || spec.center_seconds < 0.0 {
        return Err(GaborAtomError::InvalidCenter);
    }
    if !spec.sigma_seconds.is_finite() || spec.sigma_seconds <= 0.0 {
        return Err(GaborAtomError::InvalidSigma);
    }
    if !spec.phase_cycles.is_finite() {
        return Err(GaborAtomError::InvalidPhase);
    }

    let frames = usize::try_from(spec.frames.get()).map_err(|_| GaborAtomError::Allocation)?;
    let mut channel = Vec::new();
    channel
        .try_reserve_exact(frames)
        .map_err(|_| GaborAtomError::Allocation)?;

    let amplitude = spec.amplitude.to_f64();
    let initial_phase = spec.phase_cycles.rem_euclid(1.0);
    for n in 0..frames {
        let t = n as f64 / rate;
        let z = (t - spec.center_seconds) / spec.sigma_seconds;
        let envelope = (-0.5 * z * z).exp();
        let phase = (initial_phase + spec.frequency_hz * t).rem_euclid(1.0);
        let value = amplitude * envelope * (core::f64::consts::TAU * phase).sin();
        let sample = Sample::from_f64(value).ok_or(GaborAtomError::NonFinite)?;
        channel.push(sample);
    }

    AudioBuffer::from_channels(vec![channel]).map_err(|_| GaborAtomError::Allocation)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{Measurement, level_statistics};
    use crate::{AudioGraph, AudioOp, GraphError, MemoryRenderCache, Reproducibility};
    use functone_core::{FramePosition, FrameRange, PositionedAudio};

    fn sample_rate() -> SampleRate {
        SampleRate::new(48_000).unwrap()
    }

    fn base_spec() -> GaborAtomSpec {
        GaborAtomSpec {
            frequency_hz: 440.0,
            center_seconds: 0.25,
            sigma_seconds: 0.05,
            amplitude: Sample::ONE,
            phase_cycles: 0.0,
            frames: FrameCount::new(24_000),
            sample_rate: sample_rate(),
        }
    }

    fn window_rms(audio: &PositionedAudio, start: i64, end: i64) -> f64 {
        let range = FrameRange::new(FramePosition::new(start), FramePosition::new(end)).unwrap();
        let stats = level_statistics(audio, Some(range)).unwrap();
        match stats.channels[0].rms_linear {
            Measurement::Finite(v) => v,
            other => panic!("expected finite RMS, got {other:?}"),
        }
    }

    #[test]
    fn envelope_peaks_at_center_and_matches_analytic_gaussian() {
        // Pure Gaussian envelope via frequency_hz = 0.0 and phase_cycles = 0.25 (sin = 1).
        let rate = SampleRate::new(1_000).unwrap();
        let buf = gabor_atom(GaborAtomSpec {
            frequency_hz: 0.0,
            center_seconds: 0.5,
            sigma_seconds: 0.1,
            amplitude: Sample::ONE,
            phase_cycles: 0.25,
            frames: FrameCount::new(1_001),
            sample_rate: rate,
        })
        .unwrap();
        let ch = buf.channel(0).unwrap();

        // Peak occurs strictly at center frame 500 with value 1.0.
        assert_eq!(ch[500], Sample::ONE);
        let (peak_idx, peak_val) = ch.iter().enumerate().max_by_key(|(_, s)| s.raw()).unwrap();
        assert_eq!(peak_idx, 500);
        assert_eq!(*peak_val, Sample::ONE);

        // At center ± 1*sigma (frames 400, 600): exp(-0.5).
        let exp_half = (-0.5_f64).exp();
        assert!((ch[400].to_f64() - exp_half).abs() < 1e-8);
        assert!((ch[600].to_f64() - exp_half).abs() < 1e-8);

        // At center ± 2*sigma (frames 300, 700): exp(-2.0).
        let exp_two = (-2.0_f64).exp();
        assert!((ch[300].to_f64() - exp_two).abs() < 1e-8);
        assert!((ch[700].to_f64() - exp_two).abs() < 1e-8);

        // Oscillatory Gabor atom: center region RMS >> 3*sigma away.
        let osc = gabor_atom(base_spec()).unwrap();
        let osc_audio = PositionedAudio::new(FramePosition::new(0), osc).unwrap();
        let center_frame = 12_000_i64; // 0.25 s at 48 kHz
        let sigma_frames = 2_400_i64; // 0.05 s at 48 kHz
        let half_win = 600_i64;
        let rms_center = window_rms(&osc_audio, center_frame - half_win, center_frame + half_win);
        let rms_left = window_rms(
            &osc_audio,
            center_frame - 3 * sigma_frames - half_win,
            center_frame - 3 * sigma_frames + half_win,
        );
        let rms_right = window_rms(
            &osc_audio,
            center_frame + 3 * sigma_frames - half_win,
            center_frame + 3 * sigma_frames + half_win,
        );
        assert!(rms_center > 0.65);
        assert!(rms_center > rms_left * 50.0);
        assert!(rms_center > rms_right * 50.0);
    }

    #[test]
    fn envelope_is_symmetric_around_center() {
        // Exact sample symmetry on pure envelope.
        let rate = SampleRate::new(1_000).unwrap();
        let env_buf = gabor_atom(GaborAtomSpec {
            frequency_hz: 0.0,
            center_seconds: 0.5,
            sigma_seconds: 0.08,
            amplitude: Sample::ONE,
            phase_cycles: 0.25,
            frames: FrameCount::new(1_001),
            sample_rate: rate,
        })
        .unwrap();
        let env_ch = env_buf.channel(0).unwrap();
        for d in 1..=500 {
            assert_eq!(env_ch[500 - d], env_ch[500 + d]);
        }

        // Oscillatory atom with arbitrary non-aligned phase: multi-cycle RMS symmetry at center ± d.
        let rate = sample_rate();
        let osc_buf = gabor_atom(GaborAtomSpec {
            frequency_hz: 440.0,
            center_seconds: 0.5,
            sigma_seconds: 0.06,
            amplitude: Sample::ONE,
            phase_cycles: 0.13,
            frames: FrameCount::new(48_000),
            sample_rate: rate,
        })
        .unwrap();
        let osc_audio = PositionedAudio::new(FramePosition::new(0), osc_buf).unwrap();
        let center_frame = 24_000_i64;
        let sigma_frames = 2_880_i64;
        // 1,200 frames = 25 ms (~11 full cycles of 440 Hz) to average out carrier phase.
        let half_win = 600_i64;

        for mult in [0.5_f64, 1.0, 2.0, 3.0] {
            let d = (mult * sigma_frames as f64).round() as i64;
            let rms_minus = window_rms(
                &osc_audio,
                center_frame - d - half_win,
                center_frame - d + half_win,
            );
            let rms_plus = window_rms(
                &osc_audio,
                center_frame + d - half_win,
                center_frame + d + half_win,
            );
            assert!(rms_minus > 0.0 && rms_plus > 0.0);
            let rel_diff = (rms_minus - rms_plus).abs() / rms_minus.max(rms_plus);
            assert!(
                rel_diff < 0.02,
                "expected symmetric RMS at ±{mult} sigma: minus={rms_minus}, plus={rms_plus}, rel_diff={rel_diff}"
            );
        }
    }

    #[test]
    fn far_from_center_decays_to_near_zero_and_outside_center_renders_tail() {
        let rate = sample_rate();
        let sigma = 0.02;
        let center = 0.25;
        let buf = gabor_atom(GaborAtomSpec {
            frequency_hz: 500.0,
            center_seconds: center,
            sigma_seconds: sigma,
            amplitude: Sample::ONE,
            phase_cycles: 0.25,
            frames: FrameCount::new(24_000), // 0.5 s => center ± 12.5 sigma
            sample_rate: rate,
        })
        .unwrap();
        let ch = buf.channel(0).unwrap();

        let center_frame = (center * rate.get() as f64).round() as usize;
        let six_sigma = (6.0 * sigma * rate.get() as f64).ceil() as usize;
        // At >= 6 sigma from center, exp(-18) ≈ 1.52e-8.
        for (i, &s) in ch.iter().enumerate() {
            if i.abs_diff(center_frame) >= six_sigma {
                assert!(
                    s.to_f64().abs() < 1e-6,
                    "expected near-zero amplitude at >= 6 sigma (frame {i}): {}",
                    s.to_f64()
                );
            }
        }
        // At >= 7 sigma from center, exp(-24.5) ≈ 2.29e-11 < 0.5 LSB in Q4.28 => exact silence.
        let seven_sigma = (7.0 * sigma * rate.get() as f64).ceil() as usize;
        for (i, &s) in ch.iter().enumerate() {
            if i.abs_diff(center_frame) >= seven_sigma {
                assert_eq!(s, Sample::SILENCE);
            }
        }

        // Center beyond buffer end (buffer is 0.1 s, center is 0.12 s, sigma is 0.02 s):
        // renders the rising left tail cleanly.
        let tail = gabor_atom(GaborAtomSpec {
            frequency_hz: 0.0,
            center_seconds: 0.12,
            sigma_seconds: 0.02,
            amplitude: Sample::ONE,
            phase_cycles: 0.25,
            frames: FrameCount::new(4_800),
            sample_rate: rate,
        })
        .unwrap();
        let tail_ch = tail.channel(0).unwrap();
        assert!(tail_ch[0].to_f64() < 1e-6);
        // Last frame is near 0.1 s (1 sigma before center) => ~exp(-0.5) ≈ 0.6065.
        assert!((tail_ch[4_799].to_f64() - (-0.5_f64).exp()).abs() < 1e-3);
        assert!(tail_ch.windows(2).all(|p| p[0].raw() <= p[1].raw()));
    }

    #[test]
    fn phase_wrapping_zero_frames_and_invalid_parameters_are_validated() {
        let base = base_spec();

        // Phase wrapping equivalence.
        let a = gabor_atom(GaborAtomSpec {
            phase_cycles: 0.25,
            frames: FrameCount::new(64),
            ..base
        })
        .unwrap();
        let b = gabor_atom(GaborAtomSpec {
            phase_cycles: -0.75,
            frames: FrameCount::new(64),
            ..base
        })
        .unwrap();
        assert_eq!(a, b);

        // Extreme tiny positive sigma still produces finite samples without NaN/Inf.
        let spike = gabor_atom(GaborAtomSpec {
            frequency_hz: 0.0,
            center_seconds: 0.0,
            sigma_seconds: f64::MIN_POSITIVE,
            amplitude: Sample::ONE,
            phase_cycles: 0.25,
            frames: FrameCount::new(3),
            sample_rate: sample_rate(),
        })
        .unwrap();
        assert_eq!(
            spike.channel(0).unwrap(),
            &[Sample::ONE, Sample::SILENCE, Sample::SILENCE]
        );

        // Zero frames succeeds for valid spec and still validates invalid parameters.
        let mut empty_spec = base;
        empty_spec.frames = FrameCount::new(0);
        let empty = gabor_atom(empty_spec).unwrap();
        assert_eq!(empty.channel_count(), 1);
        assert_eq!(empty.frame_count(), 0);

        empty_spec.sigma_seconds = 0.0;
        assert_eq!(gabor_atom(empty_spec), Err(GaborAtomError::InvalidSigma));

        for bad_freq in [
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            -0.1,
            24_000.0,
            48_000.0,
        ] {
            let mut spec = base;
            spec.frequency_hz = bad_freq;
            assert_eq!(gabor_atom(spec), Err(GaborAtomError::InvalidFrequency));
        }
        for bad_center in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1e-9, -1.0] {
            let mut spec = base;
            spec.center_seconds = bad_center;
            assert_eq!(gabor_atom(spec), Err(GaborAtomError::InvalidCenter));
        }
        for bad_sigma in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1.0, 0.0] {
            let mut spec = base;
            spec.sigma_seconds = bad_sigma;
            assert_eq!(gabor_atom(spec), Err(GaborAtomError::InvalidSigma));
        }
        for bad_phase in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let mut spec = base;
            spec.phase_cycles = bad_phase;
            assert_eq!(gabor_atom(spec), Err(GaborAtomError::InvalidPhase));
        }
    }

    #[test]
    fn graph_node_renders_is_pure_and_caches_by_all_parameters() {
        let spec = GaborAtomSpec {
            frames: FrameCount::new(480),
            center_seconds: 0.005,
            sigma_seconds: 0.002,
            ..base_spec()
        };
        let mut graph = AudioGraph::default();
        assert_eq!(
            graph.add_node(1, AudioOp::GaborAtom(spec), 1, 1),
            Err(GraphError::InvalidPort)
        );
        graph.add_node(1, AudioOp::GaborAtom(spec), 0, 1).unwrap();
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
        assert_eq!(uncached.buffer(), &gabor_atom(spec).unwrap());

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
            GaborAtomSpec {
                frequency_hz: 441.0,
                ..spec
            },
            GaborAtomSpec {
                center_seconds: 0.006,
                ..spec
            },
            GaborAtomSpec {
                sigma_seconds: 0.003,
                ..spec
            },
            GaborAtomSpec {
                amplitude: Sample::from_f64(0.5).unwrap(),
                ..spec
            },
            GaborAtomSpec {
                phase_cycles: 0.25,
                ..spec
            },
            GaborAtomSpec {
                frames: FrameCount::new(481),
                ..spec
            },
            GaborAtomSpec {
                sample_rate: SampleRate::new(44_100).unwrap(),
                ..spec
            },
        ];
        for variant in variants {
            let mut g = AudioGraph::default();
            g.add_node(1, AudioOp::GaborAtom(variant), 0, 1).unwrap();
            let before = cache.stats().renders;
            let rendered = g
                .render_cached((1, 0), variant.sample_rate, "native-v1", &mut cache)
                .unwrap();
            assert_eq!(cache.stats().renders, before + 1);
            assert_ne!(*rendered, *cached);
        }

        let mut bad = spec;
        bad.sigma_seconds = 0.0;
        let mut bad_graph = AudioGraph::default();
        bad_graph
            .add_node(1, AudioOp::GaborAtom(bad), 0, 1)
            .unwrap();
        assert_eq!(bad_graph.render((1, 0)), Err(GraphError::RenderFailure));
    }
}
