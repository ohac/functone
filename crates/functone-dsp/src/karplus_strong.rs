//! Karplus-Strong plucked string mono synthesizer.

use functone_core::{AudioBuffer, FrameCount, Sample, SampleRate};

/// Parameters for a Karplus-Strong plucked string mono synthesizer.
///
/// The resonator is excited by one period of deterministic SplitMix64 white
/// noise (matching the built-in `white_noise` PRNG), with DC removed and
/// scaled by `amplitude`. The feedback loop uses a linearly interpolated
/// fractional delay line tuned for `frequency_hz`, a passive brightness
/// low-pass filter controlled by `blend`, and per-period feedback attenuation
/// `1.0 - damping`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KarplusStrongSpec {
    /// Fundamental pitch frequency in Hz. Must be finite and in `(0, sample_rate / 2)`.
    pub frequency_hz: f64,
    /// Feedback-loop damping amount in `[0.0, 1.0]`.
    /// Feedback gain per period is `1.0 - damping`: larger values decay faster,
    /// `0.0` applies no extra feedback attenuation, and `1.0` stops feedback.
    pub damping: f64,
    /// Brightness low-pass blend coefficient in `[0.0, 1.0]`.
    /// `0.0` is the classic two-point average `0.5 * (x[n] + x[n - 1])` (darkest);
    /// `1.0` bypasses the low-pass filter (brightest).
    pub blend: f64,
    /// Explicit SplitMix64 seed for the one-period white-noise excitation burst.
    pub seed: u64,
    /// Initial excitation amplitude in signed Q4.28 storage.
    pub amplitude: Sample,
    /// Number of output frames to generate.
    pub frames: FrameCount,
    /// Explicit sample rate.
    pub sample_rate: SampleRate,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum KarplusStrongError {
    InvalidFrequency,
    InvalidDamping,
    InvalidBlend,
    NonFinite,
    Allocation,
}

impl core::fmt::Display for KarplusStrongError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for KarplusStrongError {}

fn next_splitmix64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut word = *state;
    word = (word ^ (word >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    word = (word ^ (word >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    word ^= word >> 31;
    word
}

/// Generates one mono Karplus-Strong plucked string buffer.
///
/// Floating-point fractional delay interpolation and loop filtering classify
/// this operation as `Pure`. Each output sample is quantized once to signed
/// Q4.28 using ties-to-even rounding and saturation.
pub fn karplus_strong(spec: KarplusStrongSpec) -> Result<AudioBuffer, KarplusStrongError> {
    let rate = spec.sample_rate.get() as f64;
    if !spec.frequency_hz.is_finite() || spec.frequency_hz <= 0.0 || spec.frequency_hz >= rate / 2.0
    {
        return Err(KarplusStrongError::InvalidFrequency);
    }
    if !spec.damping.is_finite() || !(0.0..=1.0).contains(&spec.damping) {
        return Err(KarplusStrongError::InvalidDamping);
    }
    if !spec.blend.is_finite() || !(0.0..=1.0).contains(&spec.blend) {
        return Err(KarplusStrongError::InvalidBlend);
    }

    let period = rate / spec.frequency_hz;
    if !period.is_finite() || period <= 2.0 {
        return Err(KarplusStrongError::InvalidFrequency);
    }

    let omega = core::f64::consts::TAU * spec.frequency_hz / rate;
    let w0 = 0.5 * (1.0 + spec.blend);
    let w1 = 0.5 * (1.0 - spec.blend);

    // Compensate the low-pass filter's exact phase delay at the fundamental
    // so the total loop phase at `omega` equals 2π.
    let lp_phase = (w1 * omega.sin()).atan2(w0 + w1 * omega.cos());
    let delay_phase = core::f64::consts::TAU - lp_phase;
    let delay_samples = delay_phase / omega;
    if !delay_samples.is_finite() || delay_samples < 1.0 {
        return Err(KarplusStrongError::InvalidFrequency);
    }

    let int_delay_f = delay_samples.floor();
    if int_delay_f > usize::MAX as f64 {
        return Err(KarplusStrongError::Allocation);
    }
    let int_delay = int_delay_f as usize;
    let ring_len = int_delay
        .checked_add(2)
        .ok_or(KarplusStrongError::Allocation)?;

    let burst_len_f = period.round();
    if !burst_len_f.is_finite() || burst_len_f < 2.0 || burst_len_f > usize::MAX as f64 {
        return Err(KarplusStrongError::Allocation);
    }
    let burst_len = burst_len_f as usize;

    let frames = usize::try_from(spec.frames.get()).map_err(|_| KarplusStrongError::Allocation)?;
    if frames == 0 {
        return AudioBuffer::silence(1, 0).map_err(|_| KarplusStrongError::Allocation);
    }

    // Solve for the linear interpolation weight `frac` in [0, 1] whose phase
    // response at `omega` exactly matches the remaining fractional phase.
    let frac_phase = (delay_phase - int_delay_f * omega).clamp(0.0, omega);
    let sin_theta = frac_phase.sin();
    let sin_rest = (omega - frac_phase).sin();
    let denom = sin_rest + sin_theta;
    let frac = if denom > 0.0 {
        (sin_theta / denom).clamp(0.0, 1.0)
    } else {
        0.0
    };

    let mut burst = Vec::new();
    burst
        .try_reserve_exact(burst_len)
        .map_err(|_| KarplusStrongError::Allocation)?;
    let mut prng_state = spec.seed;
    let mut sum = 0.0_f64;
    let noise_scale = (1_u64 << 31) as f64;
    for _ in 0..burst_len {
        let raw = (next_splitmix64(&mut prng_state) >> 32) as u32 as i32;
        let unit = raw as f64 / noise_scale;
        burst.push(unit);
        sum += unit;
    }
    let mean = sum / burst_len as f64;
    let amplitude = spec.amplitude.to_f64();
    for sample in &mut burst {
        *sample = (*sample - mean) * amplitude;
    }

    let mut ring = Vec::new();
    ring.try_reserve_exact(ring_len)
        .map_err(|_| KarplusStrongError::Allocation)?;
    ring.resize(ring_len, 0.0_f64);

    let mut channel = Vec::new();
    channel
        .try_reserve_exact(frames)
        .map_err(|_| KarplusStrongError::Allocation)?;

    let feedback_gain = 1.0 - spec.damping;
    let mut write_idx = 0_usize;
    let mut prev_delayed = 0.0_f64;
    for n in 0..frames {
        let idx_0 = if write_idx + 2 < ring_len {
            write_idx + 2
        } else {
            write_idx + 2 - ring_len
        };
        let idx_1 = if write_idx + 1 < ring_len {
            write_idx + 1
        } else {
            0
        };
        let delayed = (1.0 - frac) * ring[idx_0] + frac * ring[idx_1];
        let filtered = w0 * delayed + w1 * prev_delayed;
        prev_delayed = delayed;

        let excitation = burst.get(n).copied().unwrap_or(0.0);
        let value = excitation + feedback_gain * filtered;
        if !value.is_finite() {
            return Err(KarplusStrongError::NonFinite);
        }
        ring[write_idx] = value;
        write_idx = idx_1;

        let sample = Sample::from_f64(value).ok_or(KarplusStrongError::NonFinite)?;
        channel.push(sample);
    }

    AudioBuffer::from_channels(vec![channel]).map_err(|_| KarplusStrongError::Allocation)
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

    fn base_spec() -> KarplusStrongSpec {
        KarplusStrongSpec {
            frequency_hz: 440.0,
            damping: 0.004,
            blend: 0.25,
            seed: 0x1234_5678_9ABC_DEF0,
            amplitude: Sample::from_f64(0.8).unwrap(),
            frames: FrameCount::new(24_000),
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

    /// Estimates the fundamental frequency near `target_hz` using `analysis::spectrum`
    /// with parabolic interpolation across the peak bin and its neighbors.
    fn peak_frequency_near(
        buffer: &AudioBuffer,
        rate: SampleRate,
        range: FrameRange,
        fft_size: usize,
        target_hz: f64,
    ) -> f64 {
        let positioned = PositionedAudio::new(FramePosition::new(0), buffer.clone()).unwrap();
        let spec_data = spectrum(
            &positioned,
            rate,
            0,
            Some(range),
            fft_size,
            AnalysisWindow::PeriodicHann,
        )
        .unwrap();
        let bin_hz = rate.get() as f64 / fft_size as f64;
        let low_bin = ((target_hz * 0.75) / bin_hz).floor().max(1.0) as usize;
        let high_bin = ((target_hz * 1.25) / bin_hz)
            .ceil()
            .min((spec_data.magnitudes.len() - 2) as f64) as usize;
        let (peak_bin, _) = (low_bin..=high_bin)
            .map(|bin| (bin, spec_data.magnitudes[bin]))
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .unwrap();
        let left = spec_data.magnitudes[peak_bin - 1];
        let center = spec_data.magnitudes[peak_bin];
        let right = spec_data.magnitudes[peak_bin + 1];
        let denom = left - 2.0 * center + right;
        let delta = if denom.abs() > 0.0 {
            0.5 * (left - right) / denom
        } else {
            0.0
        };
        (peak_bin as f64 + delta) * bin_hz
    }

    #[test]
    fn same_seed_is_bit_identical_and_different_seed_differs() {
        let spec = base_spec();
        let first = karplus_strong(spec).unwrap();
        let second = karplus_strong(spec).unwrap();
        assert_eq!(first, second);

        let mut other = spec;
        other.seed = spec.seed.wrapping_add(1);
        let third = karplus_strong(other).unwrap();
        assert_ne!(first, third);
    }

    #[test]
    fn fundamental_frequency_matches_target_with_fractional_delay() {
        let rate = sample_rate();
        let fft_size = 16_384;
        let analysis_range = FrameRange::new(
            FramePosition::new(2_048),
            FramePosition::new(2_048 + 16_384),
        )
        .unwrap();

        for (target_hz, blend) in [
            (220.0, 0.0),
            (329.627_56, 0.2),
            (440.0, 0.0),
            (440.0, 0.8),
            (1_234.5, 0.5),
        ] {
            let buffer = karplus_strong(KarplusStrongSpec {
                frequency_hz: target_hz,
                damping: 0.002,
                blend,
                seed: 42,
                amplitude: Sample::from_f64(0.8).unwrap(),
                frames: FrameCount::new(20_000),
                sample_rate: rate,
            })
            .unwrap();
            let measured_hz =
                peak_frequency_near(&buffer, rate, analysis_range, fft_size, target_hz);
            let rel_error = (measured_hz - target_hz).abs() / target_hz;
            assert!(
                rel_error < 0.005,
                "target {target_hz} Hz (blend {blend}): measured {measured_hz} Hz (rel_error {rel_error})"
            );
        }
    }

    #[test]
    fn stronger_damping_shortens_decay_and_full_damping_stops_feedback() {
        let rate = sample_rate();
        let long_spec = KarplusStrongSpec {
            frequency_hz: 440.0,
            damping: 0.002,
            blend: 0.5,
            seed: 7,
            amplitude: Sample::from_f64(0.8).unwrap(),
            frames: FrameCount::new(24_000),
            sample_rate: rate,
        };
        let mut short_spec = long_spec;
        short_spec.damping = 0.05;

        let long_audio =
            PositionedAudio::new(FramePosition::new(0), karplus_strong(long_spec).unwrap())
                .unwrap();
        let short_audio =
            PositionedAudio::new(FramePosition::new(0), karplus_strong(short_spec).unwrap())
                .unwrap();

        let tail = FrameRange::new(FramePosition::new(8_000), FramePosition::new(24_000)).unwrap();
        let long_rms = rms_linear(&long_audio, tail);
        let short_rms = rms_linear(&short_audio, tail);
        assert!(long_rms > 0.01, "expected sustained tail, got {long_rms}");
        assert!(
            short_rms < long_rms * 0.1,
            "expected stronger damping to decay much faster: short={short_rms}, long={long_rms}"
        );

        // Full damping (1.0) cuts feedback completely after the 1-period excitation burst.
        let mut cutoff_spec = long_spec;
        cutoff_spec.damping = 1.0;
        cutoff_spec.frames = FrameCount::new(500);
        let cutoff = karplus_strong(cutoff_spec).unwrap();
        let channel = cutoff.channel(0).unwrap();
        let burst_len = (rate.get() as f64 / cutoff_spec.frequency_hz).round() as usize;
        assert!(channel[..burst_len].iter().any(|s| *s != Sample::SILENCE));
        assert!(channel[burst_len..].iter().all(|s| *s == Sample::SILENCE));
    }

    #[test]
    fn higher_blend_preserves_more_high_frequency_energy() {
        let rate = sample_rate();
        let fft_size = 8_192;
        let range =
            FrameRange::new(FramePosition::new(2_048), FramePosition::new(2_048 + 8_192)).unwrap();

        let high_band_energy = |blend| {
            let buffer = karplus_strong(KarplusStrongSpec {
                frequency_hz: 220.0,
                damping: 0.002,
                blend,
                seed: 99,
                amplitude: Sample::from_f64(0.8).unwrap(),
                frames: FrameCount::new(12_000),
                sample_rate: rate,
            })
            .unwrap();
            let audio = PositionedAudio::new(FramePosition::new(0), buffer).unwrap();
            let spec_data = spectrum(
                &audio,
                rate,
                0,
                Some(range),
                fft_size,
                AnalysisWindow::PeriodicHann,
            )
            .unwrap();
            let start_bin = (2_000.0 * fft_size as f64 / rate.get() as f64) as usize;
            spec_data.magnitudes[start_bin..]
                .iter()
                .map(|m| m * m)
                .sum::<f64>()
        };

        let dark = high_band_energy(0.0);
        let bright = high_band_energy(0.95);
        assert!(
            bright > dark * 4.0,
            "expected higher blend to keep more high-frequency energy: bright={bright}, dark={dark}"
        );
    }

    #[test]
    fn zero_frames_succeeds_and_invalid_parameters_are_rejected() {
        let base = base_spec();
        let mut empty_spec = base;
        empty_spec.frames = FrameCount::new(0);
        let empty = karplus_strong(empty_spec).unwrap();
        assert_eq!(empty.channel_count(), 1);
        assert_eq!(empty.frame_count(), 0);

        empty_spec.damping = -0.1;
        assert_eq!(
            karplus_strong(empty_spec),
            Err(KarplusStrongError::InvalidDamping)
        );

        for bad_freq in [
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            -10.0,
            0.0,
            24_000.0,
            48_000.0,
        ] {
            let mut spec = base;
            spec.frequency_hz = bad_freq;
            assert_eq!(
                karplus_strong(spec),
                Err(KarplusStrongError::InvalidFrequency)
            );
        }

        for bad_damping in [
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            -1e-9,
            1.0 + 1e-9,
            2.0,
        ] {
            let mut spec = base;
            spec.damping = bad_damping;
            assert_eq!(
                karplus_strong(spec),
                Err(KarplusStrongError::InvalidDamping)
            );
        }

        for bad_blend in [
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            -1e-9,
            1.0 + 1e-9,
            2.0,
        ] {
            let mut spec = base;
            spec.blend = bad_blend;
            assert_eq!(karplus_strong(spec), Err(KarplusStrongError::InvalidBlend));
        }
    }

    #[test]
    fn graph_node_renders_is_pure_and_caches_by_all_parameters() {
        let mut spec = base_spec();
        spec.frames = FrameCount::new(512);
        let mut graph = AudioGraph::default();
        assert_eq!(
            graph.add_node(1, AudioOp::KarplusStrong(spec), 1, 1),
            Err(GraphError::InvalidPort)
        );
        graph
            .add_node(1, AudioOp::KarplusStrong(spec), 0, 1)
            .unwrap();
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
        assert_eq!(uncached.buffer(), &karplus_strong(spec).unwrap());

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

        let mut variants = Vec::new();
        let mut s = spec;
        s.frequency_hz = 441.0;
        variants.push(s);
        let mut s = spec;
        s.damping = 0.01;
        variants.push(s);
        let mut s = spec;
        s.blend = 0.6;
        variants.push(s);
        let mut s = spec;
        s.seed = spec.seed.wrapping_add(1);
        variants.push(s);
        let mut s = spec;
        s.amplitude = Sample::from_f64(0.5).unwrap();
        variants.push(s);
        let mut s = spec;
        s.frames = FrameCount::new(513);
        variants.push(s);
        let mut s = spec;
        s.sample_rate = SampleRate::new(44_100).unwrap();
        variants.push(s);

        for variant in variants {
            let mut g = AudioGraph::default();
            g.add_node(1, AudioOp::KarplusStrong(variant), 0, 1)
                .unwrap();
            let before = cache.stats().renders;
            let rendered = g
                .render_cached((1, 0), variant.sample_rate, "native-v1", &mut cache)
                .unwrap();
            assert_eq!(cache.stats().renders, before + 1);
            assert_ne!(*rendered, *cached);
        }

        let mut bad = spec;
        bad.blend = 1.5;
        let mut bad_graph = AudioGraph::default();
        bad_graph
            .add_node(1, AudioOp::KarplusStrong(bad), 0, 1)
            .unwrap();
        assert_eq!(bad_graph.render((1, 0)), Err(GraphError::RenderFailure));
    }
}
