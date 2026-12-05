//! Band-limited mono noise atom with exponential decay.

use crate::{BiquadKind, BiquadSpec, ControlSignal, DynamicsError, biquad, white_noise};
use functone_core::{AudioBuffer, FrameCount, FramePosition, PositionedAudio, Sample, SampleRate};

/// Parameters for a band-limited, exponentially decaying mono noise atom.
///
/// Generation applies:
/// 1. Deterministic SplitMix64 white noise seeded by `seed` (scaled to nominal
///    unit full-scale `[-1, 1)`).
/// 2. The crate's RBJ `BiquadKind::BandPass` filter at `center_frequency_hz`
///    and quality factor `q`.
/// 3. Exponential decay `exp(-damping_rate_per_second * n / sample_rate)`
///    scaled directly by `amplitude` without automatic normalization.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NoiseBandSpec {
    /// Bandpass center frequency in Hz. Must be finite and in `(0, sample_rate / 2)`.
    pub center_frequency_hz: f64,
    /// Bandpass quality factor (`Q`). Must be finite and strictly positive (`> 0.0`).
    pub q: f64,
    /// Exponential damping rate in reciprocal seconds (`s^-1`).
    /// Must be finite and non-negative (`0.0` yields undamped band-limited noise).
    pub damping_rate_per_second: f64,
    /// Explicit SplitMix64 seed matching `white_noise`.
    pub seed: u64,
    /// Final output linear amplitude scale in signed Q4.28 storage.
    pub amplitude: Sample,
    /// Number of output frames to generate.
    pub frames: FrameCount,
    /// Explicit sample rate.
    pub sample_rate: SampleRate,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NoiseBandError {
    InvalidFrequency,
    InvalidQ,
    InvalidDampingRate,
    NonFinite,
    Allocation,
}

impl core::fmt::Display for NoiseBandError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for NoiseBandError {}

/// Generates one mono band-limited, exponentially decaying noise atom buffer.
///
/// Reuses the crate's SplitMix64 `white_noise` source and `biquad` BandPass
/// filter. Floating-point filtering and exponential evaluation classify this
/// operation as `Pure`.
pub fn noise_band(spec: NoiseBandSpec) -> Result<AudioBuffer, NoiseBandError> {
    let rate = spec.sample_rate.get() as f64;
    if !spec.center_frequency_hz.is_finite()
        || spec.center_frequency_hz <= 0.0
        || spec.center_frequency_hz >= rate / 2.0
    {
        return Err(NoiseBandError::InvalidFrequency);
    }
    if !spec.q.is_finite() || spec.q <= 0.0 {
        return Err(NoiseBandError::InvalidQ);
    }
    if !spec.damping_rate_per_second.is_finite() || spec.damping_rate_per_second < 0.0 {
        return Err(NoiseBandError::InvalidDampingRate);
    }

    let frames = usize::try_from(spec.frames.get()).map_err(|_| NoiseBandError::Allocation)?;
    if frames == 0 {
        return AudioBuffer::silence(1, 0).map_err(|_| NoiseBandError::Allocation);
    }

    let raw_noise = white_noise(spec.seed, spec.frames).map_err(|_| NoiseBandError::Allocation)?;
    let mut unit_noise = Vec::new();
    unit_noise
        .try_reserve_exact(frames)
        .map_err(|_| NoiseBandError::Allocation)?;
    for &sample in raw_noise.channel(0).ok_or(NoiseBandError::Allocation)? {
        // Map full signed i32 Q4.28 [-8, 8) to nominal unit full-scale [-1, 1).
        unit_noise.push(Sample::from_raw(sample.raw() >> 3));
    }
    let noise_buffer =
        AudioBuffer::from_channels(vec![unit_noise]).map_err(|_| NoiseBandError::Allocation)?;
    let positioned_noise = PositionedAudio::new(FramePosition::new(0), noise_buffer)
        .ok_or(NoiseBandError::Allocation)?;

    let frequency = ControlSignal::constant(spec.center_frequency_hz)
        .map_err(|_| NoiseBandError::InvalidFrequency)?;
    let q = ControlSignal::constant(spec.q).map_err(|_| NoiseBandError::InvalidQ)?;
    let gain_db = ControlSignal::constant(0.0).map_err(|_| NoiseBandError::NonFinite)?;
    let slope = ControlSignal::constant(1.0).map_err(|_| NoiseBandError::NonFinite)?;

    let filtered = biquad(
        &positioned_noise,
        &frequency,
        &q,
        &gain_db,
        &slope,
        BiquadSpec {
            kind: BiquadKind::BandPass,
            sample_rate: spec.sample_rate,
        },
    )
    .map_err(|err| match err {
        DynamicsError::InvalidParameter => NoiseBandError::InvalidFrequency,
        DynamicsError::NonFinite => NoiseBandError::NonFinite,
        DynamicsError::PositionOverflow | DynamicsError::Allocation => NoiseBandError::Allocation,
    })?;

    let filtered_ch = filtered
        .buffer()
        .channel(0)
        .ok_or(NoiseBandError::Allocation)?;
    let mut out_channel = Vec::new();
    out_channel
        .try_reserve_exact(frames)
        .map_err(|_| NoiseBandError::Allocation)?;

    let amplitude = spec.amplitude.to_f64();
    for (n, &sample) in filtered_ch.iter().enumerate() {
        let elapsed = n as f64 / rate;
        let decay = (-spec.damping_rate_per_second * elapsed).exp();
        let value = sample.to_f64() * decay * amplitude;
        if !value.is_finite() {
            return Err(NoiseBandError::NonFinite);
        }
        let quantized = Sample::from_f64(value).ok_or(NoiseBandError::NonFinite)?;
        out_channel.push(quantized);
    }

    AudioBuffer::from_channels(vec![out_channel]).map_err(|_| NoiseBandError::Allocation)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{AnalysisWindow, Measurement, level_statistics, spectrum};
    use crate::{AudioGraph, AudioOp, GraphError, MemoryRenderCache, Reproducibility};
    use functone_core::FrameRange;

    fn sample_rate() -> SampleRate {
        SampleRate::new(48_000).unwrap()
    }

    fn base_spec() -> NoiseBandSpec {
        NoiseBandSpec {
            center_frequency_hz: 2_000.0,
            q: 6.0,
            damping_rate_per_second: 5.0,
            seed: 0xDEAD_BEEF_CAFE_BABE,
            amplitude: Sample::ONE,
            frames: FrameCount::new(16_384),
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

    fn band_energy_ratio(
        buffer: &AudioBuffer,
        rate: SampleRate,
        center_hz: f64,
        half_width_hz: f64,
    ) -> f64 {
        let fft_size = buffer.frame_count();
        let audio = PositionedAudio::new(FramePosition::new(0), buffer.clone()).unwrap();
        let spec_data = spectrum(
            &audio,
            rate,
            0,
            None,
            fft_size,
            AnalysisWindow::PeriodicHann,
        )
        .unwrap();
        let bin_hz = rate.get() as f64 / fft_size as f64;
        let low_bin = ((center_hz - half_width_hz) / bin_hz).floor().max(1.0) as usize;
        let high_bin = ((center_hz + half_width_hz) / bin_hz)
            .ceil()
            .min((spec_data.magnitudes.len() - 1) as f64) as usize;
        let in_band: f64 = spec_data.magnitudes[low_bin..=high_bin]
            .iter()
            .map(|m| m * m)
            .sum();
        let total: f64 = spec_data.magnitudes[1..].iter().map(|m| m * m).sum();
        in_band / total
    }

    #[test]
    fn same_seed_is_bit_identical_and_different_seed_differs() {
        let spec = base_spec();
        let first = noise_band(spec).unwrap();
        let second = noise_band(spec).unwrap();
        assert_eq!(first, second);

        let mut other = spec;
        other.seed = spec.seed.wrapping_add(1);
        let third = noise_band(other).unwrap();
        assert_ne!(first, third);
    }

    #[test]
    fn fft_energy_concentrates_around_center_frequency_compared_to_white_noise() {
        let rate = sample_rate();
        let center_hz = 2_000.0;
        let frames = FrameCount::new(16_384);
        let seed = 42;

        let filtered = noise_band(NoiseBandSpec {
            center_frequency_hz: center_hz,
            q: 8.0,
            damping_rate_per_second: 0.0,
            seed,
            amplitude: Sample::ONE,
            frames,
            sample_rate: rate,
        })
        .unwrap();
        let raw_white = white_noise(seed, frames).unwrap();

        let filtered_ratio = band_energy_ratio(&filtered, rate, center_hz, 400.0);
        let white_ratio = band_energy_ratio(&raw_white, rate, center_hz, 400.0);

        assert!(
            filtered_ratio > 0.7,
            "expected most energy near center frequency, got ratio {filtered_ratio}"
        );
        assert!(
            filtered_ratio > white_ratio * 10.0,
            "expected bandpass noise to concentrate energy far more than white noise: filtered={filtered_ratio}, white={white_ratio}"
        );
    }

    #[test]
    fn exponential_damping_reduces_second_half_rms_and_amplitude_scales_linearly() {
        let spec = NoiseBandSpec {
            center_frequency_hz: 1_500.0,
            q: 4.0,
            damping_rate_per_second: 12.0,
            seed: 123,
            amplitude: Sample::ONE,
            frames: FrameCount::new(24_000),
            sample_rate: sample_rate(),
        };
        let full = noise_band(spec).unwrap();
        let audio = PositionedAudio::new(FramePosition::new(0), full.clone()).unwrap();
        let first_half =
            FrameRange::new(FramePosition::new(0), FramePosition::new(12_000)).unwrap();
        let second_half =
            FrameRange::new(FramePosition::new(12_000), FramePosition::new(24_000)).unwrap();
        let rms_first = rms_linear(&audio, first_half);
        let rms_second = rms_linear(&audio, second_half);
        assert!(rms_first > 1e-3);
        assert!(
            rms_second < rms_first * 0.25,
            "expected strong decay in second half: first={rms_first}, second={rms_second}"
        );

        let mut half_spec = spec;
        half_spec.amplitude = Sample::from_f64(0.5).unwrap();
        let half = noise_band(half_spec).unwrap();
        for (&a, &b) in full
            .channel(0)
            .unwrap()
            .iter()
            .zip(half.channel(0).unwrap())
        {
            assert!((a.raw() as i64 - 2 * b.raw() as i64).abs() <= 2);
        }
    }

    #[test]
    fn zero_frames_and_invalid_parameters_are_validated() {
        let base = base_spec();
        let mut empty_spec = base;
        empty_spec.frames = FrameCount::new(0);
        let empty = noise_band(empty_spec).unwrap();
        assert_eq!(empty.channel_count(), 1);
        assert_eq!(empty.frame_count(), 0);

        empty_spec.q = 0.0;
        assert_eq!(noise_band(empty_spec), Err(NoiseBandError::InvalidQ));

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
            spec.center_frequency_hz = bad_freq;
            assert_eq!(noise_band(spec), Err(NoiseBandError::InvalidFrequency));
        }

        for bad_q in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1.0, 0.0] {
            let mut spec = base;
            spec.q = bad_q;
            assert_eq!(noise_band(spec), Err(NoiseBandError::InvalidQ));
        }

        for bad_damping in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1e-9, -5.0] {
            let mut spec = base;
            spec.damping_rate_per_second = bad_damping;
            assert_eq!(noise_band(spec), Err(NoiseBandError::InvalidDampingRate));
        }
    }

    #[test]
    fn graph_node_renders_is_pure_and_caches_by_all_parameters() {
        let mut spec = base_spec();
        spec.frames = FrameCount::new(512);
        let mut graph = AudioGraph::default();
        assert_eq!(
            graph.add_node(1, AudioOp::NoiseBand(spec), 1, 1),
            Err(GraphError::InvalidPort)
        );
        graph.add_node(1, AudioOp::NoiseBand(spec), 0, 1).unwrap();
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
        assert_eq!(uncached.buffer(), &noise_band(spec).unwrap());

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
            NoiseBandSpec {
                center_frequency_hz: 2_500.0,
                ..spec
            },
            NoiseBandSpec { q: 3.0, ..spec },
            NoiseBandSpec {
                damping_rate_per_second: 10.0,
                ..spec
            },
            NoiseBandSpec {
                seed: spec.seed.wrapping_add(1),
                ..spec
            },
            NoiseBandSpec {
                amplitude: Sample::from_f64(0.5).unwrap(),
                ..spec
            },
            NoiseBandSpec {
                frames: FrameCount::new(513),
                ..spec
            },
            NoiseBandSpec {
                sample_rate: SampleRate::new(44_100).unwrap(),
                ..spec
            },
        ];
        for variant in variants {
            let mut g = AudioGraph::default();
            g.add_node(1, AudioOp::NoiseBand(variant), 0, 1).unwrap();
            let before = cache.stats().renders;
            let rendered = g
                .render_cached((1, 0), variant.sample_rate, "native-v1", &mut cache)
                .unwrap();
            assert_eq!(cache.stats().renders, before + 1);
            assert_ne!(*rendered, *cached);
        }

        let mut bad = spec;
        bad.q = -1.0;
        let mut bad_graph = AudioGraph::default();
        bad_graph
            .add_node(1, AudioOp::NoiseBand(bad), 0, 1)
            .unwrap();
        assert_eq!(bad_graph.render((1, 0)), Err(GraphError::RenderFailure));
    }
}
