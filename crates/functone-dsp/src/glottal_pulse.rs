//! Rosenberg-model glottal flow pulse train mono source.

use functone_core::{AudioBuffer, FrameCount, Sample, SampleRate};

/// Parameters for a Rosenberg-model glottal pulse train mono source.
///
/// At frame index `n`, the within-cycle phase `p` in `[0, 1)` is computed
/// analytically as `(phase_cycles + frequency_hz * n / sample_rate).rem_euclid(1.0)`.
/// The normalized unipolar pulse `g(p)` in `[0, 1]` is:
/// - Opening phase (`0 <= p < open_quotient * skew`): `3u^2 - 2u^3` where
///   `u = p / (open_quotient * skew)`.
/// - Closing phase (`open_quotient * skew <= p < open_quotient`): `1 - v^2`
///   where `v = (p - open_quotient * skew) / (open_quotient * (1 - skew))`.
/// - Closed phase (`open_quotient <= p < 1`): `0`.
///
/// Each output sample is `amplitude * g(p)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlottalPulseSpec {
    /// Fundamental pulse frequency in Hz. Must be finite and in `(0, sample_rate / 2)`.
    pub frequency_hz: f64,
    /// Open quotient (fraction of the period where glottal flow is open) in `(0, 1]`.
    pub open_quotient: f64,
    /// Opening-phase skew fraction within the open interval, in `(0, 1)`.
    pub skew: f64,
    /// Peak pulse amplitude in signed Q4.28 storage.
    pub amplitude: Sample,
    /// Initial phase in cycles at frame zero. Must be finite.
    pub phase_cycles: f64,
    /// Number of output frames to generate.
    pub frames: FrameCount,
    /// Explicit sample rate for converting integer frame indices.
    pub sample_rate: SampleRate,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GlottalPulseError {
    InvalidFrequency,
    InvalidOpenQuotient,
    InvalidSkew,
    InvalidPhase,
    NonFinite,
    Allocation,
}

impl core::fmt::Display for GlottalPulseError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for GlottalPulseError {}

/// Generates one mono Rosenberg glottal pulse train buffer.
///
/// Phase is evaluated analytically per frame without accumulation.
/// Floating-point waveform evaluation classifies this operation as `Pure`.
/// Each output sample is quantized once to signed Q4.28 using ties-to-even
/// rounding and saturation.
pub fn glottal_pulse(spec: GlottalPulseSpec) -> Result<AudioBuffer, GlottalPulseError> {
    let rate = spec.sample_rate.get() as f64;
    if !spec.frequency_hz.is_finite() || spec.frequency_hz <= 0.0 || spec.frequency_hz >= rate / 2.0
    {
        return Err(GlottalPulseError::InvalidFrequency);
    }
    if !spec.open_quotient.is_finite() || spec.open_quotient <= 0.0 || spec.open_quotient > 1.0 {
        return Err(GlottalPulseError::InvalidOpenQuotient);
    }
    if !spec.skew.is_finite() || spec.skew <= 0.0 || spec.skew >= 1.0 {
        return Err(GlottalPulseError::InvalidSkew);
    }
    if !spec.phase_cycles.is_finite() {
        return Err(GlottalPulseError::InvalidPhase);
    }

    let t_open = spec.open_quotient;
    let t_peak = t_open * spec.skew;
    let t_close = t_open * (1.0 - spec.skew);
    if !t_peak.is_finite() || t_peak <= 0.0 || !t_close.is_finite() || t_close <= 0.0 {
        return Err(GlottalPulseError::InvalidSkew);
    }

    let frames = usize::try_from(spec.frames.get()).map_err(|_| GlottalPulseError::Allocation)?;
    if frames == 0 {
        return AudioBuffer::silence(1, 0).map_err(|_| GlottalPulseError::Allocation);
    }

    let mut channel = Vec::new();
    channel
        .try_reserve_exact(frames)
        .map_err(|_| GlottalPulseError::Allocation)?;

    let amplitude = spec.amplitude.to_f64();
    let initial_phase = spec.phase_cycles.rem_euclid(1.0);

    for n in 0..frames {
        let elapsed = n as f64 / rate;
        let p = (initial_phase + spec.frequency_hz * elapsed).rem_euclid(1.0);
        let g = if p < t_peak {
            let u = p / t_peak;
            u * u * (3.0 - 2.0 * u)
        } else if p < t_open {
            let v = (p - t_peak) / t_close;
            (1.0 - v * v).max(0.0)
        } else {
            0.0
        };
        let value = amplitude * g;
        let sample = Sample::from_f64(value).ok_or(GlottalPulseError::NonFinite)?;
        channel.push(sample);
    }

    AudioBuffer::from_channels(vec![channel]).map_err(|_| GlottalPulseError::Allocation)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AudioGraph, AudioOp, GraphError, MemoryRenderCache, Reproducibility};
    use functone_core::FramePosition;

    fn sample_rate() -> SampleRate {
        SampleRate::new(48_000).unwrap()
    }

    fn base_spec() -> GlottalPulseSpec {
        GlottalPulseSpec {
            frequency_hz: 120.0,
            open_quotient: 0.6,
            skew: 0.7,
            amplitude: Sample::ONE,
            phase_cycles: 0.0,
            frames: FrameCount::new(4_000),
            sample_rate: sample_rate(),
        }
    }

    #[test]
    fn output_is_nonnegative_and_closed_phase_frames_are_exact_zero() {
        // 120 Hz at 48 kHz => exact 400-frame period.
        // open_quotient = 0.6 => open on frames [0, 240), closed on [240, 400).
        let spec = base_spec();
        let buffer = glottal_pulse(spec).unwrap();
        let ch = buffer.channel(0).unwrap();
        assert_eq!(buffer.channel_count(), 1);
        assert_eq!(ch.len(), 4_000);

        assert!(ch.iter().all(|s| s.raw() >= 0));

        // Verify the first cycle (frames 0..400).
        assert_eq!(ch[0], Sample::SILENCE);
        assert!(ch[1..240].iter().all(|s| s.raw() > 0));
        assert!(ch[240..400].iter().all(|&s| s == Sample::SILENCE));

        // open_quotient = 1.0 has no closed phase (all interior points positive).
        let full_open = glottal_pulse(GlottalPulseSpec {
            open_quotient: 1.0,
            frames: FrameCount::new(400),
            ..spec
        })
        .unwrap();
        let full_ch = full_open.channel(0).unwrap();
        assert!(full_ch.iter().all(|s| s.raw() >= 0));
        assert!(full_ch[1..400].iter().all(|s| s.raw() > 0));
    }

    #[test]
    fn single_period_has_one_peak_whose_position_shifts_with_skew() {
        let rate = sample_rate();
        // 120 Hz at 48 kHz => 400 frames per period, open_quotient = 0.6 => 240 open frames.
        let render_one_period = |skew| {
            glottal_pulse(GlottalPulseSpec {
                frequency_hz: 120.0,
                open_quotient: 0.6,
                skew,
                amplitude: Sample::ONE,
                phase_cycles: 0.0,
                frames: FrameCount::new(400),
                sample_rate: rate,
            })
            .unwrap()
        };

        let mut peak_indices = Vec::new();
        for skew in [0.25, 0.5, 0.75] {
            let buf = render_one_period(skew);
            let ch = buf.channel(0).unwrap();

            // Count strict local maxima inside the period.
            let local_maxima: Vec<usize> = (1..399)
                .filter(|&i| ch[i].raw() >= ch[i - 1].raw() && ch[i].raw() > ch[i + 1].raw())
                .collect();
            assert_eq!(
                local_maxima.len(),
                1,
                "expected exactly one peak per period for skew {skew}, got {local_maxima:?}"
            );
            let peak_idx = local_maxima[0];
            let expected_idx = (0.6 * skew * 400.0).round() as usize;
            assert_eq!(peak_idx, expected_idx);
            assert_eq!(ch[peak_idx], Sample::ONE);
            peak_indices.push(peak_idx);
        }

        assert!(peak_indices[0] < peak_indices[1]);
        assert!(peak_indices[1] < peak_indices[2]);
    }

    #[test]
    fn pulse_count_matches_frequency_and_frame_count() {
        let rate = sample_rate();
        let frequency_hz = 150.0;
        let frames = 48_000_u64; // 1 second => 150 pulses.
        let buffer = glottal_pulse(GlottalPulseSpec {
            frequency_hz,
            open_quotient: 0.5,
            skew: 0.6,
            amplitude: Sample::ONE,
            phase_cycles: 0.0,
            frames: FrameCount::new(frames),
            sample_rate: rate,
        })
        .unwrap();
        let ch = buffer.channel(0).unwrap();

        // Count rising transitions out of exact silence (one per glottal cycle).
        let pulse_starts = ch
            .windows(2)
            .filter(|pair| pair[0] == Sample::SILENCE && pair[1].raw() > 0)
            .count();
        assert_eq!(pulse_starts, 150);

        // Non-integer period (e.g. 137.5 Hz over 0.4 s = 55 pulses).
        let buffer_frac = glottal_pulse(GlottalPulseSpec {
            frequency_hz: 137.5,
            open_quotient: 0.5,
            skew: 0.6,
            amplitude: Sample::ONE,
            phase_cycles: 0.0,
            frames: FrameCount::new(19_200),
            sample_rate: rate,
        })
        .unwrap();
        let frac_starts = buffer_frac
            .channel(0)
            .unwrap()
            .windows(2)
            .filter(|pair| pair[0] == Sample::SILENCE && pair[1].raw() > 0)
            .count();
        assert_eq!(frac_starts, 55);
    }

    #[test]
    fn zero_frames_and_invalid_parameters_are_validated() {
        let base = base_spec();
        let mut empty_spec = base;
        empty_spec.frames = FrameCount::new(0);
        let empty = glottal_pulse(empty_spec).unwrap();
        assert_eq!(empty.channel_count(), 1);
        assert_eq!(empty.frame_count(), 0);

        empty_spec.skew = 1.0;
        assert_eq!(
            glottal_pulse(empty_spec),
            Err(GlottalPulseError::InvalidSkew)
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
                glottal_pulse(spec),
                Err(GlottalPulseError::InvalidFrequency)
            );
        }

        for bad_oq in [
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            -0.1,
            0.0,
            1.0 + 1e-9,
            2.0,
        ] {
            let mut spec = base;
            spec.open_quotient = bad_oq;
            assert_eq!(
                glottal_pulse(spec),
                Err(GlottalPulseError::InvalidOpenQuotient)
            );
        }

        for bad_skew in [
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            -0.1,
            0.0,
            1.0,
            1.5,
        ] {
            let mut spec = base;
            spec.skew = bad_skew;
            assert_eq!(glottal_pulse(spec), Err(GlottalPulseError::InvalidSkew));
        }

        for bad_phase in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let mut spec = base;
            spec.phase_cycles = bad_phase;
            assert_eq!(glottal_pulse(spec), Err(GlottalPulseError::InvalidPhase));
        }
    }

    #[test]
    fn graph_node_renders_is_pure_and_caches_by_all_parameters() {
        let mut spec = base_spec();
        spec.frames = FrameCount::new(400);
        let mut graph = AudioGraph::default();
        assert_eq!(
            graph.add_node(1, AudioOp::GlottalPulse(spec), 1, 1),
            Err(GraphError::InvalidPort)
        );
        graph
            .add_node(1, AudioOp::GlottalPulse(spec), 0, 1)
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
        assert_eq!(uncached.buffer(), &glottal_pulse(spec).unwrap());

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
            GlottalPulseSpec {
                frequency_hz: 150.0,
                ..spec
            },
            GlottalPulseSpec {
                open_quotient: 0.8,
                ..spec
            },
            GlottalPulseSpec { skew: 0.4, ..spec },
            GlottalPulseSpec {
                amplitude: Sample::from_f64(0.5).unwrap(),
                ..spec
            },
            GlottalPulseSpec {
                phase_cycles: 0.25,
                ..spec
            },
            GlottalPulseSpec {
                frames: FrameCount::new(401),
                ..spec
            },
            GlottalPulseSpec {
                sample_rate: SampleRate::new(44_100).unwrap(),
                ..spec
            },
        ];
        for variant in variants {
            let mut g = AudioGraph::default();
            g.add_node(1, AudioOp::GlottalPulse(variant), 0, 1).unwrap();
            let before = cache.stats().renders;
            let rendered = g
                .render_cached((1, 0), variant.sample_rate, "native-v1", &mut cache)
                .unwrap();
            assert_eq!(cache.stats().renders, before + 1);
            assert_ne!(*rendered, *cached);
        }

        let mut bad = spec;
        bad.open_quotient = 0.0;
        let mut bad_graph = AudioGraph::default();
        bad_graph
            .add_node(1, AudioOp::GlottalPulse(bad), 0, 1)
            .unwrap();
        assert_eq!(bad_graph.render((1, 0)), Err(GraphError::RenderFailure));
    }
}
