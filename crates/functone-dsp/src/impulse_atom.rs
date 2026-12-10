//! Carrierless Gaussian pulse (impulse / click) mono atom.
//!
//! Pairs with [`crate::gabor_atom`] (its modulated counterpart) as a Matching
//! Pursuit dictionary atom for very short transients such as key strikes,
//! pick attacks, and percussive clicks.
//!
//! # Spectrum and `sigma_seconds` guidelines
//!
//! Evaluating `x(t) = amplitude * exp(-0.5 * ((t - center_seconds) / sigma_seconds)^2)`
//! yields a zero-centered Gaussian magnitude spectrum
//! `|X(f)| ∝ exp(-2 * π^2 * sigma_seconds^2 * f^2)`, whose bandwidth is
//! inversely proportional to `sigma_seconds` (`-3 dB` cutoff
//! `f_3dB = sqrt(ln 2) / (2π * sigma_seconds) ≈ 0.1325 / sigma_seconds`):
//! - Sub-millisecond `sigma_seconds` (e.g. `0.01–0.3 ms`): sharp, broadband click / attack transient.
//! - Multi-millisecond `sigma_seconds` (e.g. `2–10 ms`): low-frequency thump / pulse.

use functone_core::{AudioBuffer, FrameCount, Sample, SampleRate};

/// Parameters for a carrierless Gaussian pulse (impulse) mono atom.
///
/// At frame index `n` (with elapsed time `t = n / sample_rate`), the atom
/// evaluates analytically without accumulation:
/// `amplitude * exp(-0.5 * ((t - center_seconds) / sigma_seconds)^2)`.
///
/// The resulting spectrum is a zero-centered Gaussian whose bandwidth scales
/// inversely with `sigma_seconds`: sub-millisecond widths yield broadband
/// clicks, whereas widths of several milliseconds yield low-frequency pulses.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ImpulseAtomSpec {
    /// Center time of the Gaussian pulse in seconds.
    /// Must be finite and non-negative (`>= 0.0`); may exceed the rendered
    /// buffer duration, in which case only the portion of the Gaussian tail
    /// falling within `[0, frames / sample_rate)` is emitted.
    pub center_seconds: f64,
    /// Standard deviation (`sigma`) of the Gaussian pulse in seconds.
    /// Must be finite and strictly positive (`> 0.0`).
    pub sigma_seconds: f64,
    /// Peak linear amplitude at `t = center_seconds` in signed Q4.28 storage.
    pub amplitude: Sample,
    /// Number of output frames to generate.
    pub frames: FrameCount,
    /// Explicit sample rate for converting integer frame indices.
    pub sample_rate: SampleRate,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ImpulseAtomError {
    InvalidCenter,
    InvalidSigma,
    NonFinite,
    Allocation,
}

impl core::fmt::Display for ImpulseAtomError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for ImpulseAtomError {}

/// Generates one mono carrierless Gaussian pulse (impulse) atom buffer.
///
/// Each frame is evaluated analytically from the closed-form Gaussian without
/// accumulation. Floating-point exponential evaluation classifies this
/// operation as `Pure`. Each output sample is quantized once to signed Q4.28
/// using ties-to-even rounding and saturation.
pub fn impulse_atom(spec: ImpulseAtomSpec) -> Result<AudioBuffer, ImpulseAtomError> {
    if !spec.center_seconds.is_finite() || spec.center_seconds < 0.0 {
        return Err(ImpulseAtomError::InvalidCenter);
    }
    if !spec.sigma_seconds.is_finite() || spec.sigma_seconds <= 0.0 {
        return Err(ImpulseAtomError::InvalidSigma);
    }

    let frames = usize::try_from(spec.frames.get()).map_err(|_| ImpulseAtomError::Allocation)?;
    let mut channel = Vec::new();
    channel
        .try_reserve_exact(frames)
        .map_err(|_| ImpulseAtomError::Allocation)?;

    let rate = spec.sample_rate.get() as f64;
    let amplitude = spec.amplitude.to_f64();
    for n in 0..frames {
        let t = n as f64 / rate;
        let z = (t - spec.center_seconds) / spec.sigma_seconds;
        let value = amplitude * (-0.5 * z * z).exp();
        let sample = Sample::from_f64(value).ok_or(ImpulseAtomError::NonFinite)?;
        channel.push(sample);
    }

    AudioBuffer::from_channels(vec![channel]).map_err(|_| ImpulseAtomError::Allocation)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{AnalysisWindow, spectrum};
    use crate::{AudioGraph, AudioOp, GraphError, MemoryRenderCache, Reproducibility};
    use functone_core::{FramePosition, PositionedAudio};

    fn sample_rate() -> SampleRate {
        SampleRate::new(48_000).unwrap()
    }

    fn base_spec() -> ImpulseAtomSpec {
        ImpulseAtomSpec {
            center_seconds: 0.05,
            sigma_seconds: 0.001,
            amplitude: Sample::ONE,
            frames: FrameCount::new(4_800),
            sample_rate: sample_rate(),
        }
    }

    #[test]
    fn peak_is_at_center_and_waveform_is_symmetric() {
        let rate = SampleRate::new(1_000).unwrap();
        let buf = impulse_atom(ImpulseAtomSpec {
            center_seconds: 0.5,
            sigma_seconds: 0.08,
            amplitude: Sample::ONE,
            frames: FrameCount::new(1_001),
            sample_rate: rate,
        })
        .unwrap();
        let ch = buf.channel(0).unwrap();

        let (peak_idx, peak_val) = ch.iter().enumerate().max_by_key(|(_, s)| s.raw()).unwrap();
        assert_eq!(peak_idx, 500);
        assert_eq!(*peak_val, Sample::ONE);

        // Analytic values at center ± 1*sigma (frames 420, 580) and center ± 2*sigma (frames 340, 660).
        let exp_half = (-0.5_f64).exp();
        let exp_two = (-2.0_f64).exp();
        assert!((ch[420].to_f64() - exp_half).abs() < 1e-8);
        assert!((ch[580].to_f64() - exp_half).abs() < 1e-8);
        assert!((ch[340].to_f64() - exp_two).abs() < 1e-8);
        assert!((ch[660].to_f64() - exp_two).abs() < 1e-8);

        // Exact sample-by-sample symmetry around center.
        for d in 1..=500 {
            assert_eq!(ch[500 - d], ch[500 + d]);
        }
    }

    #[test]
    fn far_from_center_decays_to_near_zero_and_outside_center_renders_tail() {
        let rate = sample_rate();
        let sigma = 0.002;
        let center = 0.05;
        let buf = impulse_atom(ImpulseAtomSpec {
            center_seconds: center,
            sigma_seconds: sigma,
            amplitude: Sample::ONE,
            frames: FrameCount::new(4_800), // 0.1 s => center ± 25 sigma
            sample_rate: rate,
        })
        .unwrap();
        let ch = buf.channel(0).unwrap();

        let center_frame = (center * rate.get() as f64).round() as usize;
        let six_sigma = (6.0 * sigma * rate.get() as f64).ceil() as usize;
        for (i, &s) in ch.iter().enumerate() {
            if i.abs_diff(center_frame) >= six_sigma {
                assert!(
                    s.to_f64().abs() < 1e-6,
                    "expected near-zero amplitude at >= 6 sigma (frame {i}): {}",
                    s.to_f64()
                );
            }
        }
        let seven_sigma = (7.0 * sigma * rate.get() as f64).ceil() as usize;
        for (i, &s) in ch.iter().enumerate() {
            if i.abs_diff(center_frame) >= seven_sigma {
                assert_eq!(s, Sample::SILENCE);
            }
        }

        // Center beyond buffer end renders the rising left Gaussian tail.
        let tail = impulse_atom(ImpulseAtomSpec {
            center_seconds: 0.12,
            sigma_seconds: 0.02,
            amplitude: Sample::ONE,
            frames: FrameCount::new(4_800),
            sample_rate: rate,
        })
        .unwrap();
        let tail_ch = tail.channel(0).unwrap();
        assert!(tail_ch[0].to_f64() < 1e-6);
        assert!((tail_ch[4_799].to_f64() - (-0.5_f64).exp()).abs() < 1e-3);
        assert!(tail_ch.windows(2).all(|p| p[0].raw() <= p[1].raw()));
    }

    #[test]
    fn small_sigma_produces_broadband_click_and_bandwidth_scales_inversely_with_sigma() {
        let rate = sample_rate();
        let fft_size = 4_096_usize;
        let center_s = (fft_size / 2) as f64 / rate.get() as f64;
        let bin_hz = rate.get() as f64 / fft_size as f64;

        let band_energy = |spec_data: &crate::analysis::SpectrumData, lo_hz: f64, hi_hz: f64| {
            let lo = (lo_hz / bin_hz).ceil() as usize;
            let hi = (hi_hz / bin_hz).floor() as usize;
            spec_data.magnitudes[lo..=hi]
                .iter()
                .map(|&m| m * m)
                .sum::<f64>()
        };

        // Very short click (sigma = 0.01 ms = 10 µs => f_-3dB ≈ 13.25 kHz):
        // high-frequency energy (>= 10 kHz) is comparable to low-frequency energy (< 10 kHz).
        let click = impulse_atom(ImpulseAtomSpec {
            center_seconds: center_s,
            sigma_seconds: 1e-5,
            amplitude: Sample::ONE,
            frames: FrameCount::new(fft_size as u64),
            sample_rate: rate,
        })
        .unwrap();
        let click_spec = spectrum(
            &PositionedAudio::new(FramePosition::new(0), click).unwrap(),
            rate,
            0,
            None,
            fft_size,
            AnalysisWindow::Rectangular,
        )
        .unwrap();
        let click_low = band_energy(&click_spec, 100.0, 10_000.0);
        let click_high = band_energy(&click_spec, 10_000.0, 20_000.0);
        assert!(
            click_high > click_low * 0.25,
            "expected broadband >=10 kHz click energy comparable to <10 kHz: low={click_low}, high={click_high}"
        );

        // Compare sub-ms (0.1 ms => f_-3dB ≈ 1.33 kHz) vs multi-ms (2.0 ms => f_-3dB ≈ 66 Hz):
        // narrower sigma concentrates much more energy into higher frequencies.
        let sub_ms = impulse_atom(ImpulseAtomSpec {
            center_seconds: center_s,
            sigma_seconds: 0.000_1,
            amplitude: Sample::ONE,
            frames: FrameCount::new(fft_size as u64),
            sample_rate: rate,
        })
        .unwrap();
        let multi_ms = impulse_atom(ImpulseAtomSpec {
            center_seconds: center_s,
            sigma_seconds: 0.002,
            amplitude: Sample::ONE,
            frames: FrameCount::new(fft_size as u64),
            sample_rate: rate,
        })
        .unwrap();
        let sub_ms_spec = spectrum(
            &PositionedAudio::new(FramePosition::new(0), sub_ms).unwrap(),
            rate,
            0,
            None,
            fft_size,
            AnalysisWindow::Rectangular,
        )
        .unwrap();
        let multi_ms_spec = spectrum(
            &PositionedAudio::new(FramePosition::new(0), multi_ms).unwrap(),
            rate,
            0,
            None,
            fft_size,
            AnalysisWindow::Rectangular,
        )
        .unwrap();

        let sub_ratio =
            band_energy(&sub_ms_spec, 1_000.0, 4_000.0) / band_energy(&sub_ms_spec, 20.0, 1_000.0);
        let multi_ratio = band_energy(&multi_ms_spec, 1_000.0, 4_000.0)
            / band_energy(&multi_ms_spec, 20.0, 1_000.0);
        assert!(
            sub_ratio > 0.3 && sub_ratio > multi_ratio * 1_000.0,
            "expected sub-ms pulse to be far brighter than multi-ms pulse: sub={sub_ratio}, multi={multi_ratio}"
        );
    }

    #[test]
    fn zero_frames_tiny_sigma_and_invalid_parameters_are_validated() {
        let base = base_spec();

        // Tiny positive sigma at center = 0 emits a single unit sample without NaN/Inf.
        let spike = impulse_atom(ImpulseAtomSpec {
            center_seconds: 0.0,
            sigma_seconds: f64::MIN_POSITIVE,
            amplitude: Sample::ONE,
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
        let empty = impulse_atom(empty_spec).unwrap();
        assert_eq!(empty.channel_count(), 1);
        assert_eq!(empty.frame_count(), 0);

        empty_spec.sigma_seconds = 0.0;
        assert_eq!(
            impulse_atom(empty_spec),
            Err(ImpulseAtomError::InvalidSigma)
        );

        for bad_center in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1e-9, -1.0] {
            let mut spec = base;
            spec.center_seconds = bad_center;
            assert_eq!(impulse_atom(spec), Err(ImpulseAtomError::InvalidCenter));
        }
        for bad_sigma in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1.0, 0.0] {
            let mut spec = base;
            spec.sigma_seconds = bad_sigma;
            assert_eq!(impulse_atom(spec), Err(ImpulseAtomError::InvalidSigma));
        }
    }

    #[test]
    fn graph_node_renders_is_pure_and_caches_by_all_parameters() {
        let spec = ImpulseAtomSpec {
            center_seconds: 0.005,
            sigma_seconds: 0.001,
            frames: FrameCount::new(480),
            ..base_spec()
        };
        let mut graph = AudioGraph::default();
        assert_eq!(
            graph.add_node(1, AudioOp::ImpulseAtom(spec), 1, 1),
            Err(GraphError::InvalidPort)
        );
        graph.add_node(1, AudioOp::ImpulseAtom(spec), 0, 1).unwrap();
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
        assert_eq!(uncached.buffer(), &impulse_atom(spec).unwrap());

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
            ImpulseAtomSpec {
                center_seconds: 0.006,
                ..spec
            },
            ImpulseAtomSpec {
                sigma_seconds: 0.002,
                ..spec
            },
            ImpulseAtomSpec {
                amplitude: Sample::from_f64(0.5).unwrap(),
                ..spec
            },
            ImpulseAtomSpec {
                frames: FrameCount::new(481),
                ..spec
            },
            ImpulseAtomSpec {
                sample_rate: SampleRate::new(44_100).unwrap(),
                ..spec
            },
        ];
        for variant in variants {
            let mut g = AudioGraph::default();
            g.add_node(1, AudioOp::ImpulseAtom(variant), 0, 1).unwrap();
            let before = cache.stats().renders;
            let rendered = g
                .render_cached((1, 0), variant.sample_rate, "native-v1", &mut cache)
                .unwrap();
            assert_eq!(cache.stats().renders, before + 1);
            assert_ne!(*rendered, *cached);
        }

        let mut bad = spec;
        bad.sigma_seconds = -0.1;
        let mut bad_graph = AudioGraph::default();
        bad_graph
            .add_node(1, AudioOp::ImpulseAtom(bad), 0, 1)
            .unwrap();
        assert_eq!(bad_graph.render((1, 0)), Err(GraphError::RenderFailure));
    }
}
