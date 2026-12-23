//! Nonlinear waveshaper effect with odd transfer curves.

use functone_core::{AudioBuffer, Sample};

/// Transfer curve applied after multiplying the input by `drive`.
///
/// Every curve is an odd function of its `f64` input (`f(-x) = -f(x)`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WaveshaperKind {
    /// Smooth hyperbolic tangent soft clipper: `tanh(x)`, saturating toward `±1.0`.
    Tanh,
    /// Hard clipper clamping to `[-1.0, 1.0]`.
    HardClip,
    /// Cubic soft clipper: `x - x^3 / 3` on `[-1.0, 1.0]`, saturating to `±2/3` outside.
    Cubic,
}

/// Parameters for a multichannel waveshaper effect.
///
/// Processing applies `wet = curve(dry * drive)` per sample and outputs
/// `(1.0 - mix) * dry + mix * wet`. All channels share the same parameters and
/// are processed independently.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WaveshaperSpec {
    /// Nonlinear shaping curve.
    pub kind: WaveshaperKind,
    /// Pre-shaping input gain. Must be finite and non-negative (`drive >= 0.0`).
    pub drive: f64,
    /// Dry/wet mix in `[0.0, 1.0]` (`0.0` = dry only, `1.0` = wet only).
    pub mix: f64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WaveshaperError {
    InvalidDrive,
    InvalidMix,
    NonFinite,
    Allocation,
}

impl core::fmt::Display for WaveshaperError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for WaveshaperError {}

fn shape(kind: WaveshaperKind, x: f64) -> f64 {
    match kind {
        WaveshaperKind::Tanh => x.tanh(),
        WaveshaperKind::HardClip => x.clamp(-1.0, 1.0),
        WaveshaperKind::Cubic => {
            if x <= -1.0 {
                -2.0 / 3.0
            } else if x >= 1.0 {
                2.0 / 3.0
            } else {
                x - (x * x * x) / 3.0
            }
        }
    }
}

/// Validates a Waveshaper configuration without allocating or rendering audio.
pub fn validate_waveshaper_spec(spec: WaveshaperSpec) -> Result<(), WaveshaperError> {
    if !spec.drive.is_finite() || spec.drive < 0.0 {
        return Err(WaveshaperError::InvalidDrive);
    }
    if !spec.mix.is_finite() || !(0.0..=1.0).contains(&spec.mix) {
        return Err(WaveshaperError::InvalidMix);
    }
    Ok(())
}

/// Applies a waveshaper curve to every channel independently.
///
/// Output channel count and frame count match `input`. Floating-point curve
/// evaluation and dry/wet mixing classify this operation as `Pure`. Each output
/// sample is quantized once to signed Q4.28 using ties-to-even rounding and
/// saturation.
pub fn waveshaper(
    input: &AudioBuffer,
    spec: WaveshaperSpec,
) -> Result<AudioBuffer, WaveshaperError> {
    validate_waveshaper_spec(spec)?;

    let channel_count = input.channel_count();
    let frames = input.frame_count();
    if frames == 0 {
        return AudioBuffer::silence(channel_count, 0).map_err(|_| WaveshaperError::Allocation);
    }

    let mut channels = Vec::new();
    channels
        .try_reserve_exact(channel_count)
        .map_err(|_| WaveshaperError::Allocation)?;

    let dry_gain = 1.0 - spec.mix;
    let wet_gain = spec.mix;

    for channel_index in 0..channel_count {
        let source = input
            .channel(channel_index)
            .ok_or(WaveshaperError::Allocation)?;
        let mut out_channel = Vec::new();
        out_channel
            .try_reserve_exact(frames)
            .map_err(|_| WaveshaperError::Allocation)?;

        for &sample in source {
            let dry = sample.to_f64();
            let driven = dry * spec.drive;
            if !driven.is_finite() {
                return Err(WaveshaperError::NonFinite);
            }
            let wet = shape(spec.kind, driven);
            let value = dry_gain * dry + wet_gain * wet;
            if !value.is_finite() {
                return Err(WaveshaperError::NonFinite);
            }
            let quantized = Sample::from_f64(value).ok_or(WaveshaperError::NonFinite)?;
            out_channel.push(quantized);
        }

        channels.push(out_channel);
    }

    AudioBuffer::from_channels(channels).map_err(|_| WaveshaperError::Allocation)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AudioGraph, AudioOp, GraphError, MemoryRenderCache, Reproducibility};
    use functone_core::{FramePosition, PositionedAudio, SampleRate};
    use std::sync::Arc;

    fn mono(values: &[f64]) -> AudioBuffer {
        let samples = values
            .iter()
            .map(|&v| Sample::from_f64(v).unwrap())
            .collect();
        AudioBuffer::from_channels(vec![samples]).unwrap()
    }

    #[test]
    fn small_signal_with_unit_drive_is_nearly_linear_for_all_curves() {
        let values = [-0.01, -0.005, 0.0, 0.005, 0.01];
        let input = mono(&values);
        for kind in [
            WaveshaperKind::Tanh,
            WaveshaperKind::HardClip,
            WaveshaperKind::Cubic,
        ] {
            let out = waveshaper(
                &input,
                WaveshaperSpec {
                    kind,
                    drive: 1.0,
                    mix: 1.0,
                },
            )
            .unwrap();
            for (&x, &y) in values.iter().zip(out.channel(0).unwrap()) {
                assert!(
                    (y.to_f64() - x).abs() < 1e-6,
                    "{kind:?} deviated from linear at x={x}: got {}",
                    y.to_f64()
                );
            }
        }
    }

    #[test]
    fn all_curves_preserve_exact_odd_symmetry() {
        let positives = [0.0, 0.05, 0.25, 0.6, 1.0, 1.5, 3.0];
        let negatives: Vec<f64> = positives.iter().map(|&x| -x).collect();
        let pos_buf = mono(&positives);
        let neg_buf = mono(&negatives);

        for kind in [
            WaveshaperKind::Tanh,
            WaveshaperKind::HardClip,
            WaveshaperKind::Cubic,
        ] {
            let spec = WaveshaperSpec {
                kind,
                drive: 2.5,
                mix: 1.0,
            };
            let pos_out = waveshaper(&pos_buf, spec).unwrap();
            let neg_out = waveshaper(&neg_buf, spec).unwrap();
            for (&p, &n) in pos_out
                .channel(0)
                .unwrap()
                .iter()
                .zip(neg_out.channel(0).unwrap())
            {
                assert_eq!(
                    n.raw(),
                    -p.raw(),
                    "odd symmetry broken for {kind:?}: pos={}, neg={}",
                    p.raw(),
                    n.raw()
                );
            }
        }
    }

    #[test]
    fn hard_clip_bounds_to_unit_and_tanh_cubic_saturate() {
        let input = mono(&[-4.0, -1.5, -0.5, 0.0, 0.5, 1.5, 4.0]);

        let hard = waveshaper(
            &input,
            WaveshaperSpec {
                kind: WaveshaperKind::HardClip,
                drive: 3.0,
                mix: 1.0,
            },
        )
        .unwrap();
        let hard_ch = hard.channel(0).unwrap();
        for &s in hard_ch {
            assert!(s.raw().abs() <= Sample::ONE.raw());
        }
        assert_eq!(hard_ch[0], Sample::NEG_ONE);
        assert_eq!(hard_ch[1], Sample::NEG_ONE);
        assert_eq!(hard_ch[5], Sample::ONE);
        assert_eq!(hard_ch[6], Sample::ONE);

        let tanh_out = waveshaper(
            &input,
            WaveshaperSpec {
                kind: WaveshaperKind::Tanh,
                drive: 5.0,
                mix: 1.0,
            },
        )
        .unwrap();
        let tanh_ch = tanh_out.channel(0).unwrap();
        assert!((tanh_ch[0].to_f64() + 1.0).abs() < 1e-8);
        assert!((tanh_ch[6].to_f64() - 1.0).abs() < 1e-8);
        assert!(tanh_ch[4].to_f64() < 1.0);
        assert!(tanh_ch[4].to_f64() > 0.9);

        let cubic = waveshaper(
            &input,
            WaveshaperSpec {
                kind: WaveshaperKind::Cubic,
                drive: 1.0,
                mix: 1.0,
            },
        )
        .unwrap();
        let cubic_ch = cubic.channel(0).unwrap();
        let limit = Sample::from_f64(2.0 / 3.0).unwrap();
        let neg_limit = Sample::from_f64(-2.0 / 3.0).unwrap();
        assert_eq!(cubic_ch[0], neg_limit);
        assert_eq!(cubic_ch[1], neg_limit);
        assert_eq!(cubic_ch[5], limit);
        assert_eq!(cubic_ch[6], limit);
        // At x = 0.5: 0.5 - 0.125 / 3 = 11/24.
        assert!((cubic_ch[4].to_f64() - (0.5 - 0.125 / 3.0)).abs() < 1e-8);
    }

    #[test]
    fn mix_zero_returns_exact_dry_and_multichannel_is_independent() {
        let stereo = AudioBuffer::from_channels(vec![
            vec![
                Sample::from_f64(0.25).unwrap(),
                Sample::from_f64(2.0).unwrap(),
            ],
            vec![
                Sample::from_f64(-1.5).unwrap(),
                Sample::from_f64(0.5).unwrap(),
            ],
        ])
        .unwrap();

        let dry = waveshaper(
            &stereo,
            WaveshaperSpec {
                kind: WaveshaperKind::HardClip,
                drive: 10.0,
                mix: 0.0,
            },
        )
        .unwrap();
        assert_eq!(dry, stereo);

        let wet = waveshaper(
            &stereo,
            WaveshaperSpec {
                kind: WaveshaperKind::HardClip,
                drive: 1.0,
                mix: 1.0,
            },
        )
        .unwrap();
        assert_eq!(wet.channel_count(), 2);
        assert_eq!(wet.frame_count(), 2);
        assert_eq!(
            wet.channel(0).unwrap(),
            &[Sample::from_f64(0.25).unwrap(), Sample::ONE]
        );
        assert_eq!(
            wet.channel(1).unwrap(),
            &[Sample::NEG_ONE, Sample::from_f64(0.5).unwrap()]
        );

        let zero_drive = waveshaper(
            &stereo,
            WaveshaperSpec {
                kind: WaveshaperKind::Tanh,
                drive: 0.0,
                mix: 1.0,
            },
        )
        .unwrap();
        assert_eq!(
            zero_drive.channel(0).unwrap(),
            &[Sample::SILENCE, Sample::SILENCE]
        );
        assert_eq!(
            zero_drive.channel(1).unwrap(),
            &[Sample::SILENCE, Sample::SILENCE]
        );
    }

    #[test]
    fn rejects_invalid_parameters_and_handles_empty_input() {
        let input = mono(&[0.5, -0.5]);
        let empty = AudioBuffer::silence(2, 0).unwrap();
        let valid = WaveshaperSpec {
            kind: WaveshaperKind::Tanh,
            drive: 2.0,
            mix: 0.5,
        };

        let empty_out = waveshaper(&empty, valid).unwrap();
        assert_eq!(empty_out.channel_count(), 2);
        assert_eq!(empty_out.frame_count(), 0);

        for bad_drive in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1e-9, -1.0] {
            let mut spec = valid;
            spec.drive = bad_drive;
            assert_eq!(waveshaper(&input, spec), Err(WaveshaperError::InvalidDrive));
            assert_eq!(waveshaper(&empty, spec), Err(WaveshaperError::InvalidDrive));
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
            assert_eq!(waveshaper(&input, spec), Err(WaveshaperError::InvalidMix));
        }

        // Non-finite intermediate (2.0 * f64::MAX overflows to +inf).
        let huge = mono(&[2.0]);
        assert_eq!(
            waveshaper(
                &huge,
                WaveshaperSpec {
                    kind: WaveshaperKind::Tanh,
                    drive: f64::MAX,
                    mix: 1.0,
                },
            ),
            Err(WaveshaperError::NonFinite)
        );
    }

    #[test]
    fn graph_node_preserves_position_is_pure_and_caches_by_all_parameters() {
        let rate = SampleRate::new(48_000).unwrap();
        let spec = WaveshaperSpec {
            kind: WaveshaperKind::Tanh,
            drive: 2.0,
            mix: 0.75,
        };
        let source = Arc::new(
            PositionedAudio::new(FramePosition::new(-5), mono(&[-0.8, -0.2, 0.2, 0.8])).unwrap(),
        );

        let mut graph = AudioGraph::default();
        assert_eq!(
            graph.add_node(2, AudioOp::Waveshaper(spec), 0, 1),
            Err(GraphError::InvalidPort)
        );
        graph
            .add_node(1, AudioOp::Source(source.clone()), 0, 1)
            .unwrap();
        graph.add_node(2, AudioOp::Waveshaper(spec), 1, 1).unwrap();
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
        assert_eq!(uncached.start(), FramePosition::new(-5));
        assert_eq!(
            uncached.buffer(),
            &waveshaper(source.buffer(), spec).unwrap()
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
            WaveshaperSpec {
                kind: WaveshaperKind::HardClip,
                ..spec
            },
            WaveshaperSpec {
                kind: WaveshaperKind::Cubic,
                ..spec
            },
            WaveshaperSpec { drive: 3.0, ..spec },
            WaveshaperSpec { mix: 0.5, ..spec },
        ];
        for variant in variants {
            let mut g = AudioGraph::default();
            g.add_node(1, AudioOp::Source(source.clone()), 0, 1)
                .unwrap();
            g.add_node(2, AudioOp::Waveshaper(variant), 1, 1).unwrap();
            g.connect(1, 0, 2, 0).unwrap();
            let before = cache.stats().renders;
            let rendered = g
                .render_cached((2, 0), rate, "native-v1", &mut cache)
                .unwrap();
            assert_eq!(cache.stats().renders, before + 1);
            assert_ne!(*rendered, *cached);
        }

        let mut bad = spec;
        bad.drive = -1.0;
        let mut bad_graph = AudioGraph::default();
        bad_graph
            .add_node(1, AudioOp::Source(source), 0, 1)
            .unwrap();
        bad_graph
            .add_node(2, AudioOp::Waveshaper(bad), 1, 1)
            .unwrap();
        bad_graph.connect(1, 0, 2, 0).unwrap();
        assert_eq!(bad_graph.render((2, 0)), Err(GraphError::RenderFailure));
    }
}
