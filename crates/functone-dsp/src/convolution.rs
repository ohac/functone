//! Offline FFT-based full linear convolution with an impulse response.

use functone_core::{AudioBuffer, Sample};
use rustfft::{FftPlanner, num_complex::Complex};

/// Parameters for offline FFT convolution.
///
/// Dry input is zero-padded to the full convolution length
/// `signal_len + ir_len - 1`, and output is `(1.0 - mix) * dry + mix * wet`
/// without automatic normalization.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ConvolutionSpec {
    /// Dry/wet mix in `[0.0, 1.0]` (`0.0` = zero-padded dry only, `1.0` = wet only).
    pub mix: f64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ConvolutionError {
    InvalidMix,
    EmptyImpulseResponse,
    ChannelMismatch,
    NonFinite,
    Allocation,
}

impl core::fmt::Display for ConvolutionError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for ConvolutionError {}

fn alloc_complex(len: usize) -> Result<Vec<Complex<f64>>, ConvolutionError> {
    let mut buf = Vec::new();
    buf.try_reserve_exact(len)
        .map_err(|_| ConvolutionError::Allocation)?;
    buf.resize(len, Complex::new(0.0, 0.0));
    Ok(buf)
}

/// Convolves `signal` with `impulse_response` using a whole-buffer `f64` FFT.
///
/// Output length is `signal.frame_count() + impulse_response.frame_count() - 1`
/// for non-empty signals (or `0` frames if `signal` is empty). If
/// `impulse_response` is mono, the same IR is applied to every signal channel;
/// otherwise channel counts must match exactly. Floating-point FFT evaluation
/// classifies this operation as `Pure`. Each output sample is quantized once to
/// signed Q4.28 using ties-to-even rounding and saturation.
pub fn convolution(
    signal: &AudioBuffer,
    impulse_response: &AudioBuffer,
    spec: ConvolutionSpec,
) -> Result<AudioBuffer, ConvolutionError> {
    if !spec.mix.is_finite() || !(0.0..=1.0).contains(&spec.mix) {
        return Err(ConvolutionError::InvalidMix);
    }

    let ir_len = impulse_response.frame_count();
    if ir_len == 0 {
        return Err(ConvolutionError::EmptyImpulseResponse);
    }

    let signal_channels = signal.channel_count();
    let ir_channels = impulse_response.channel_count();
    if ir_channels != 1 && ir_channels != signal_channels {
        return Err(ConvolutionError::ChannelMismatch);
    }

    let signal_len = signal.frame_count();
    if signal_len == 0 {
        return AudioBuffer::silence(signal_channels, 0).map_err(|_| ConvolutionError::Allocation);
    }

    let out_len = signal_len
        .checked_add(ir_len - 1)
        .ok_or(ConvolutionError::Allocation)?;
    let fft_len = out_len
        .checked_next_power_of_two()
        .ok_or(ConvolutionError::Allocation)?;

    let mut planner = FftPlanner::<f64>::new();
    let fft_forward = planner.plan_fft_forward(fft_len);
    let fft_inverse = planner.plan_fft_inverse(fft_len);
    let scratch_len = fft_forward
        .get_inplace_scratch_len()
        .max(fft_inverse.get_inplace_scratch_len());

    let mut scratch = alloc_complex(scratch_len)?;
    let mut sig_buf = alloc_complex(fft_len)?;
    let mut ir_buf = alloc_complex(fft_len)?;

    let mut channels = Vec::new();
    channels
        .try_reserve_exact(signal_channels)
        .map_err(|_| ConvolutionError::Allocation)?;

    let inv_fft_len = 1.0 / fft_len as f64;
    let dry_gain = 1.0 - spec.mix;
    let wet_gain = spec.mix;

    let compute_ir_spectrum =
        |ir_channel: &[Sample], dst: &mut [Complex<f64>], scratch: &mut [Complex<f64>]| {
            for (slot, &sample) in dst.iter_mut().zip(ir_channel) {
                *slot = Complex::new(sample.to_f64(), 0.0);
            }
            for slot in &mut dst[ir_channel.len()..] {
                *slot = Complex::new(0.0, 0.0);
            }
            fft_forward.process_with_scratch(dst, scratch);
        };

    if ir_channels == 1 {
        let ir_channel = impulse_response
            .channel(0)
            .ok_or(ConvolutionError::Allocation)?;
        compute_ir_spectrum(ir_channel, &mut ir_buf, &mut scratch);
    }

    for channel_index in 0..signal_channels {
        if ir_channels != 1 {
            let ir_channel = impulse_response
                .channel(channel_index)
                .ok_or(ConvolutionError::Allocation)?;
            compute_ir_spectrum(ir_channel, &mut ir_buf, &mut scratch);
        }

        let source = signal
            .channel(channel_index)
            .ok_or(ConvolutionError::Allocation)?;
        for (slot, &sample) in sig_buf.iter_mut().zip(source) {
            *slot = Complex::new(sample.to_f64(), 0.0);
        }
        for slot in &mut sig_buf[source.len()..] {
            *slot = Complex::new(0.0, 0.0);
        }

        fft_forward.process_with_scratch(&mut sig_buf, &mut scratch);
        for (s, &h) in sig_buf.iter_mut().zip(&ir_buf) {
            *s *= h;
        }
        fft_inverse.process_with_scratch(&mut sig_buf, &mut scratch);

        let mut out_channel = Vec::new();
        out_channel
            .try_reserve_exact(out_len)
            .map_err(|_| ConvolutionError::Allocation)?;

        for (index, bin) in sig_buf[..out_len].iter().enumerate() {
            let wet = bin.re * inv_fft_len;
            let dry = source.get(index).map_or(0.0, |s| s.to_f64());
            let value = dry_gain * dry + wet_gain * wet;
            if !wet.is_finite() || !value.is_finite() {
                return Err(ConvolutionError::NonFinite);
            }
            let quantized = Sample::from_f64(value).ok_or(ConvolutionError::NonFinite)?;
            out_channel.push(quantized);
        }

        channels.push(out_channel);
    }

    AudioBuffer::from_channels(channels).map_err(|_| ConvolutionError::Allocation)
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

    fn naive_time_domain_convolve(signal: &[f64], ir: &[f64]) -> Vec<f64> {
        let out_len = signal.len() + ir.len() - 1;
        let mut out = vec![0.0_f64; out_len];
        for (i, &x) in signal.iter().enumerate() {
            for (j, &h) in ir.iter().enumerate() {
                out[i + j] += x * h;
            }
        }
        out
    }

    #[test]
    fn unit_delta_ir_passes_signal_unchanged_including_single_frame() {
        let signal = mono(&[0.5, -0.25, 0.75, -0.125, 0.0, 0.375]);
        let delta = mono(&[1.0]);
        let out = convolution(&signal, &delta, ConvolutionSpec { mix: 1.0 }).unwrap();
        assert_eq!(out, signal);

        let single = mono(&[0.625]);
        let single_out = convolution(&single, &delta, ConvolutionSpec { mix: 1.0 }).unwrap();
        assert_eq!(single_out, single);

        // No automatic normalization: scaled delta scales output directly.
        let scaled_delta = mono(&[2.0]);
        let scaled = convolution(
            &mono(&[0.5, -0.25]),
            &scaled_delta,
            ConvolutionSpec { mix: 1.0 },
        )
        .unwrap();
        assert_eq!(scaled, mono(&[1.0, -0.5]));
    }

    #[test]
    fn delayed_delta_ir_shifts_signal_by_delay_frames() {
        let signal = mono(&[0.5, -0.25, 0.75, 0.125]);
        let ir = mono(&[0.0, 0.0, 0.0, 1.0]);
        let out = convolution(&signal, &ir, ConvolutionSpec { mix: 1.0 }).unwrap();
        assert_eq!(out.frame_count(), 4 + 4 - 1);
        assert_eq!(out, mono(&[0.0, 0.0, 0.0, 0.5, -0.25, 0.75, 0.125]));
    }

    #[test]
    fn matches_naive_time_domain_convolution_and_full_length_and_dry_mix() {
        let sig_vals = [0.5, -0.3, 0.8, -0.1, 0.25, 0.4, -0.6];
        let ir_vals = [0.7, -0.4, 0.2, 0.15, -0.1];
        let signal = mono(&sig_vals);
        let ir = mono(&ir_vals);

        let expected = naive_time_domain_convolve(&sig_vals, &ir_vals);
        let wet = convolution(&signal, &ir, ConvolutionSpec { mix: 1.0 }).unwrap();
        assert_eq!(wet.channel_count(), 1);
        assert_eq!(wet.frame_count(), sig_vals.len() + ir_vals.len() - 1);
        for (&actual, &exp) in wet.channel(0).unwrap().iter().zip(&expected) {
            assert!(
                (actual.to_f64() - exp).abs() < 1e-7,
                "actual={}, expected={exp}",
                actual.to_f64()
            );
        }

        // mix = 0.0 yields zero-padded dry of length signal_len + ir_len - 1.
        let dry = convolution(&signal, &ir, ConvolutionSpec { mix: 0.0 }).unwrap();
        assert_eq!(dry.frame_count(), sig_vals.len() + ir_vals.len() - 1);
        assert_eq!(
            &dry.channel(0).unwrap()[..sig_vals.len()],
            signal.channel(0).unwrap()
        );
        assert!(
            dry.channel(0).unwrap()[sig_vals.len()..]
                .iter()
                .all(|&s| s == Sample::SILENCE)
        );

        // mix = 0.5 blends zero-padded dry and wet.
        let blended = convolution(&signal, &ir, ConvolutionSpec { mix: 0.5 }).unwrap();
        for (i, &sample) in blended.channel(0).unwrap().iter().enumerate() {
            let dry_v = sig_vals.get(i).copied().unwrap_or(0.0);
            let exp = 0.5 * dry_v + 0.5 * expected[i];
            assert!((sample.to_f64() - exp).abs() < 1e-7);
        }
    }

    #[test]
    fn mono_ir_applies_to_all_channels_and_matching_multichannel_ir_maps_per_channel() {
        let stereo_signal = AudioBuffer::from_channels(vec![
            vec![Sample::ONE, Sample::SILENCE],
            vec![Sample::SILENCE, Sample::from_f64(-0.5).unwrap()],
        ])
        .unwrap();

        // Mono IR applied to stereo signal.
        let mono_ir = mono(&[0.5, 0.25]);
        let from_mono =
            convolution(&stereo_signal, &mono_ir, ConvolutionSpec { mix: 1.0 }).unwrap();
        assert_eq!(from_mono.channel_count(), 2);
        assert_eq!(from_mono.frame_count(), 3);
        assert_eq!(
            from_mono.channel(0).unwrap(),
            &[
                Sample::from_f64(0.5).unwrap(),
                Sample::from_f64(0.25).unwrap(),
                Sample::SILENCE,
            ]
        );
        assert_eq!(
            from_mono.channel(1).unwrap(),
            &[
                Sample::SILENCE,
                Sample::from_f64(-0.25).unwrap(),
                Sample::from_f64(-0.125).unwrap(),
            ]
        );

        // Matching stereo IR maps channel 0 -> IR 0 and channel 1 -> IR 1.
        let stereo_ir = AudioBuffer::from_channels(vec![
            vec![Sample::ONE, Sample::SILENCE],
            vec![Sample::SILENCE, Sample::ONE],
        ])
        .unwrap();
        let from_stereo =
            convolution(&stereo_signal, &stereo_ir, ConvolutionSpec { mix: 1.0 }).unwrap();
        assert_eq!(
            from_stereo.channel(0).unwrap(),
            &[Sample::ONE, Sample::SILENCE, Sample::SILENCE]
        );
        assert_eq!(
            from_stereo.channel(1).unwrap(),
            &[
                Sample::SILENCE,
                Sample::SILENCE,
                Sample::from_f64(-0.5).unwrap()
            ]
        );
    }

    #[test]
    fn rejects_empty_ir_channel_mismatch_and_invalid_mix() {
        let mono_sig = mono(&[1.0, 0.5]);
        let stereo_sig =
            AudioBuffer::from_channels(vec![vec![Sample::ONE], vec![Sample::ONE]]).unwrap();
        let triple_sig = AudioBuffer::from_channels(vec![
            vec![Sample::ONE],
            vec![Sample::ONE],
            vec![Sample::ONE],
        ])
        .unwrap();
        let stereo_ir =
            AudioBuffer::from_channels(vec![vec![Sample::ONE], vec![Sample::ONE]]).unwrap();
        let empty_ir = AudioBuffer::silence(1, 0).unwrap();

        assert_eq!(
            convolution(&mono_sig, &empty_ir, ConvolutionSpec { mix: 1.0 }),
            Err(ConvolutionError::EmptyImpulseResponse)
        );
        // Mono signal + stereo IR -> mismatch.
        assert_eq!(
            convolution(&mono_sig, &stereo_ir, ConvolutionSpec { mix: 1.0 }),
            Err(ConvolutionError::ChannelMismatch)
        );
        // 3-channel signal + stereo IR -> mismatch.
        assert_eq!(
            convolution(&triple_sig, &stereo_ir, ConvolutionSpec { mix: 1.0 }),
            Err(ConvolutionError::ChannelMismatch)
        );

        for bad_mix in [
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            -1e-9,
            1.0 + 1e-9,
            2.0,
        ] {
            assert_eq!(
                convolution(&stereo_sig, &stereo_ir, ConvolutionSpec { mix: bad_mix }),
                Err(ConvolutionError::InvalidMix)
            );
        }

        // Empty signal with valid IR returns empty output preserving signal channels.
        let empty_sig = AudioBuffer::silence(2, 0).unwrap();
        let empty_out = convolution(&empty_sig, &stereo_ir, ConvolutionSpec { mix: 1.0 }).unwrap();
        assert_eq!(empty_out.channel_count(), 2);
        assert_eq!(empty_out.frame_count(), 0);
    }

    #[test]
    fn graph_node_uses_two_audio_inputs_preserves_position_is_pure_and_caches() {
        let rate = SampleRate::new(48_000).unwrap();
        let sig = Arc::new(
            PositionedAudio::new(FramePosition::new(-8), mono(&[0.5, -0.25, 0.75])).unwrap(),
        );
        let ir =
            Arc::new(PositionedAudio::new(FramePosition::new(100), mono(&[0.5, 0.25])).unwrap());
        let spec = ConvolutionSpec { mix: 0.75 };

        let mut graph = AudioGraph::default();
        assert_eq!(
            graph.add_node(3, AudioOp::Convolution(spec), 1, 1),
            Err(GraphError::InvalidPort)
        );
        graph
            .add_node(1, AudioOp::Source(sig.clone()), 0, 1)
            .unwrap();
        graph
            .add_node(2, AudioOp::Source(ir.clone()), 0, 1)
            .unwrap();
        graph.add_node(3, AudioOp::Convolution(spec), 2, 1).unwrap();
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
        assert_eq!(uncached.start(), FramePosition::new(-8));
        assert_eq!(
            uncached.buffer(),
            &convolution(sig.buffer(), ir.buffer(), spec).unwrap()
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

        // Changing environment invalidates Pure convolution node.
        let before_env = cache.stats().renders;
        graph
            .render_cached((3, 0), rate, "native-v2", &mut cache)
            .unwrap();
        assert_eq!(cache.stats().renders, before_env + 1);

        // Changing mix invalidates cache.
        let mut g_mix = AudioGraph::default();
        g_mix
            .add_node(1, AudioOp::Source(sig.clone()), 0, 1)
            .unwrap();
        g_mix
            .add_node(2, AudioOp::Source(ir.clone()), 0, 1)
            .unwrap();
        g_mix
            .add_node(3, AudioOp::Convolution(ConvolutionSpec { mix: 0.25 }), 2, 1)
            .unwrap();
        g_mix.connect(1, 0, 3, 0).unwrap();
        g_mix.connect(2, 0, 3, 1).unwrap();
        let before_mix = cache.stats().renders;
        let rendered_mix = g_mix
            .render_cached((3, 0), rate, "native-v1", &mut cache)
            .unwrap();
        assert_eq!(cache.stats().renders, before_mix + 1);
        assert_ne!(*rendered_mix, *cached);

        // Empty IR fails at graph render.
        let empty_ir = Arc::new(
            PositionedAudio::new(FramePosition::new(0), AudioBuffer::silence(1, 0).unwrap())
                .unwrap(),
        );
        let mut bad_graph = AudioGraph::default();
        bad_graph.add_node(1, AudioOp::Source(sig), 0, 1).unwrap();
        bad_graph
            .add_node(2, AudioOp::Source(empty_ir), 0, 1)
            .unwrap();
        bad_graph
            .add_node(3, AudioOp::Convolution(spec), 2, 1)
            .unwrap();
        bad_graph.connect(1, 0, 3, 0).unwrap();
        bad_graph.connect(2, 0, 3, 1).unwrap();
        assert_eq!(bad_graph.render((3, 0)), Err(GraphError::RenderFailure));
    }
}
