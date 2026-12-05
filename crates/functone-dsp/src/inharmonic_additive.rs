//! Inharmonic additive mono synthesizer with stiff-string partial stretching
//! and partial-order-proportional exponential decay.
//!
//! Each partial `n` in `1..=partials` is an exponentially damped sine wave
//! starting at phase `0`:
//! - Frequency: `f_n = n * frequency_hz * sqrt(1 + inharmonicity_b * n^2)`
//!   (reduces to the exact harmonic series `n * frequency_hz` when
//!   `inharmonicity_b == 0.0`).
//! - Amplitude: `amplitude / n^rolloff`.
//! - Decay rate: `decay_rate_per_second * n` (higher partials decay faster).
//!
//! Any partial whose frequency `f_n` reaches or exceeds the Nyquist frequency
//! (`sample_rate / 2`) is silently omitted rather than returning an error. If
//! every partial exceeds Nyquist, the output is exact silence.

use functone_core::{AudioBuffer, FrameCount, Sample, SampleRate};

/// Parameters for an inharmonic additive mono synthesizer.
///
/// Typical stiff-string inharmonicity values `inharmonicity_b` for piano
/// strings lie roughly in the `1e-4` to `1e-3` range (`0.0` yields an exact
/// harmonic series). Partials whose stretched frequency `f_n` is at or above
/// Nyquist (`sample_rate / 2`) are silently omitted without error.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InharmonicAdditiveSpec {
    /// Nominal fundamental frequency `f0` in Hz. Must be finite and `> 0.0`.
    pub frequency_hz: f64,
    /// Stiff-string inharmonicity coefficient `B` (finite, `>= 0.0`).
    /// Typical piano-string values are around `1e-4` to `1e-3`; `0.0` yields
    /// harmonic partials `n * frequency_hz`.
    pub inharmonicity_b: f64,
    /// Number of partials (`>= 1`, indexed `n = 1..=partials`).
    pub partials: usize,
    /// Spectral rolloff exponent (`>= 0.0`): partial `n` has initial amplitude
    /// `amplitude / n^rolloff`.
    pub rolloff: f64,
    /// Base exponential decay rate in reciprocal seconds (`s^-1`, finite and
    /// `>= 0.0`). Partial `n` decays at `decay_rate_per_second * n`.
    pub decay_rate_per_second: f64,
    /// Base linear amplitude (partial 1 initial peak) in signed Q4.28 storage.
    pub amplitude: Sample,
    /// Number of mono output frames to generate.
    pub frames: FrameCount,
    /// Explicit sample rate.
    pub sample_rate: SampleRate,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InharmonicAdditiveError {
    InvalidFrequency,
    InvalidInharmonicity,
    InvalidPartials,
    InvalidRolloff,
    InvalidDecayRate,
    NonFinite,
    Allocation,
}

impl core::fmt::Display for InharmonicAdditiveError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for InharmonicAdditiveError {}

struct ActivePartial {
    frequency_hz: f64,
    amplitude: f64,
    decay_rate: f64,
}

/// Generates one mono buffer by summing inharmonic exponentially damped sine
/// partials.
///
/// Partials with `f_n >= sample_rate / 2` are silently omitted; if all partials
/// exceed Nyquist, exact silence of length `spec.frames` is returned.
/// Floating-point trigonometry, powers, and exponentials classify this
/// operation as `Pure`. Each output sample is quantized once to signed Q4.28
/// using ties-to-even rounding and saturation.
pub fn inharmonic_additive(
    spec: InharmonicAdditiveSpec,
) -> Result<AudioBuffer, InharmonicAdditiveError> {
    if !spec.frequency_hz.is_finite() || spec.frequency_hz <= 0.0 {
        return Err(InharmonicAdditiveError::InvalidFrequency);
    }
    if !spec.inharmonicity_b.is_finite() || spec.inharmonicity_b < 0.0 {
        return Err(InharmonicAdditiveError::InvalidInharmonicity);
    }
    if spec.partials == 0 {
        return Err(InharmonicAdditiveError::InvalidPartials);
    }
    if !spec.rolloff.is_finite() || spec.rolloff < 0.0 {
        return Err(InharmonicAdditiveError::InvalidRolloff);
    }
    if !spec.decay_rate_per_second.is_finite() || spec.decay_rate_per_second < 0.0 {
        return Err(InharmonicAdditiveError::InvalidDecayRate);
    }

    let frames =
        usize::try_from(spec.frames.get()).map_err(|_| InharmonicAdditiveError::Allocation)?;
    if frames == 0 {
        return AudioBuffer::silence(1, 0).map_err(|_| InharmonicAdditiveError::Allocation);
    }

    let rate = spec.sample_rate.get() as f64;
    let nyquist = rate / 2.0;
    let base_amp = spec.amplitude.to_f64();

    // Build active partials strictly below Nyquist; stop early since f_n increases with n.
    let mut active = Vec::new();
    for k in 1..=spec.partials {
        let kf = k as f64;
        let stretch = (1.0 + spec.inharmonicity_b * kf * kf).sqrt();
        let freq = kf * spec.frequency_hz * stretch;
        if !freq.is_finite() || freq >= nyquist {
            break;
        }
        let amp = base_amp / kf.powf(spec.rolloff);
        let decay = spec.decay_rate_per_second * kf;
        if !amp.is_finite() || !decay.is_finite() {
            return Err(InharmonicAdditiveError::NonFinite);
        }
        active
            .try_reserve(1)
            .map_err(|_| InharmonicAdditiveError::Allocation)?;
        active.push(ActivePartial {
            frequency_hz: freq,
            amplitude: amp,
            decay_rate: decay,
        });
    }

    if active.is_empty() {
        return AudioBuffer::silence(1, frames).map_err(|_| InharmonicAdditiveError::Allocation);
    }

    let mut channel = Vec::new();
    channel
        .try_reserve_exact(frames)
        .map_err(|_| InharmonicAdditiveError::Allocation)?;

    for n in 0..frames {
        let elapsed = n as f64 / rate;
        let mut sum = 0.0_f64;
        for partial in &active {
            let decay = (-partial.decay_rate * elapsed).exp();
            let phase = (partial.frequency_hz * elapsed).rem_euclid(1.0);
            sum += partial.amplitude * decay * (core::f64::consts::TAU * phase).sin();
        }
        if !sum.is_finite() {
            return Err(InharmonicAdditiveError::NonFinite);
        }
        let sample = Sample::from_f64(sum).ok_or(InharmonicAdditiveError::NonFinite)?;
        channel.push(sample);
    }

    AudioBuffer::from_channels(vec![channel]).map_err(|_| InharmonicAdditiveError::Allocation)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{AnalysisWindow, spectrum};
    use crate::{
        AudioGraph, AudioOp, DampedSineSpec, GraphError, MemoryRenderCache, Reproducibility,
        damped_sine,
    };
    use functone_core::{FramePosition, FrameRange, PositionedAudio};

    fn sample_rate() -> SampleRate {
        SampleRate::new(48_000).unwrap()
    }

    fn base_spec() -> InharmonicAdditiveSpec {
        InharmonicAdditiveSpec {
            frequency_hz: 220.0,
            inharmonicity_b: 0.0,
            partials: 8,
            rolloff: 1.0,
            decay_rate_per_second: 0.5,
            amplitude: Sample::from_f64(0.3).unwrap(),
            frames: FrameCount::new(16_384),
            sample_rate: sample_rate(),
        }
    }

    fn peak_hz_in_band(
        spec_data: &crate::analysis::SpectrumData,
        rate: SampleRate,
        fft_size: usize,
        low_hz: f64,
        high_hz: f64,
    ) -> (f64, f64) {
        let bin_hz = rate.get() as f64 / fft_size as f64;
        let low_bin = (low_hz / bin_hz).floor().max(1.0) as usize;
        let high_bin = (high_hz / bin_hz).ceil() as usize;
        let (bin, mag) = (low_bin..=high_bin)
            .map(|b| (b, spec_data.magnitudes[b]))
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .unwrap();
        (bin as f64 * bin_hz, mag)
    }

    #[test]
    fn zero_inharmonicity_places_partials_at_exact_harmonics_and_higher_partials_decay_faster() {
        let rate = sample_rate();
        let spec = base_spec();
        let out = inharmonic_additive(spec).unwrap();
        assert_eq!(out.channel_count(), 1);
        assert_eq!(out.frame_count(), 16_384);

        let fft_size = 16_384;
        let bin_hz = rate.get() as f64 / fft_size as f64;
        let audio = PositionedAudio::new(FramePosition::new(0), out).unwrap();
        let spec_data = spectrum(
            &audio,
            rate,
            0,
            None,
            fft_size,
            AnalysisWindow::PeriodicHann,
        )
        .unwrap();

        for n in 1..=spec.partials {
            let expected_hz = n as f64 * spec.frequency_hz;
            let (peak_hz, peak_mag) = peak_hz_in_band(
                &spec_data,
                rate,
                fft_size,
                expected_hz - 50.0,
                expected_hz + 50.0,
            );
            assert!(
                (peak_hz - expected_hz).abs() <= bin_hz * 1.5,
                "partial {n}: expected {expected_hz} Hz, got {peak_hz} Hz"
            );
            assert!(
                peak_mag > 1e-3,
                "partial {n} should be clearly audible, got {peak_mag}"
            );
        }

        // Single partial with B = 0 matches damped_sine bit-for-bit.
        let single_spec = InharmonicAdditiveSpec {
            partials: 1,
            decay_rate_per_second: 3.0,
            frames: FrameCount::new(512),
            ..spec
        };
        let single = inharmonic_additive(single_spec).unwrap();
        let expected_damped = damped_sine(DampedSineSpec {
            frequency_hz: single_spec.frequency_hz,
            damping_rate_per_second: single_spec.decay_rate_per_second,
            amplitude: single_spec.amplitude,
            phase_cycles: 0.0,
            frames: single_spec.frames,
            sample_rate: rate,
        })
        .unwrap();
        assert_eq!(single, expected_damped);

        // Higher partials decay faster than lower partials (decay = decay_rate * n).
        let decay_audio = PositionedAudio::new(
            FramePosition::new(0),
            inharmonic_additive(InharmonicAdditiveSpec {
                frequency_hz: 220.0,
                inharmonicity_b: 0.0,
                partials: 6,
                rolloff: 0.0,
                decay_rate_per_second: 2.0,
                amplitude: Sample::from_f64(0.15).unwrap(),
                frames: FrameCount::new(48_000),
                sample_rate: rate,
            })
            .unwrap(),
        )
        .unwrap();
        let early = spectrum(
            &decay_audio,
            rate,
            0,
            Some(FrameRange::new(FramePosition::new(0), FramePosition::new(8_192)).unwrap()),
            8_192,
            AnalysisWindow::PeriodicHann,
        )
        .unwrap();
        let late = spectrum(
            &decay_audio,
            rate,
            0,
            Some(
                FrameRange::new(
                    FramePosition::new(24_000),
                    FramePosition::new(24_000 + 8_192),
                )
                .unwrap(),
            ),
            8_192,
            AnalysisWindow::PeriodicHann,
        )
        .unwrap();
        let (_, p1_early) = peak_hz_in_band(&early, rate, 8_192, 180.0, 260.0);
        let (_, p1_late) = peak_hz_in_band(&late, rate, 8_192, 180.0, 260.0);
        let (_, p6_early) = peak_hz_in_band(&early, rate, 8_192, 1_280.0, 1_360.0);
        let (_, p6_late) = peak_hz_in_band(&late, rate, 8_192, 1_280.0, 1_360.0);
        assert!(
            (p6_late / p6_early) < (p1_late / p1_early) * 0.25,
            "expected partial 6 to decay much faster than partial 1"
        );
    }

    #[test]
    fn positive_inharmonicity_stretches_tenth_partial_to_stiff_string_frequency() {
        let rate = sample_rate();
        let f0 = 220.0;
        let b = 5e-4;
        let spec = InharmonicAdditiveSpec {
            frequency_hz: f0,
            inharmonicity_b: b,
            partials: 12,
            rolloff: 0.5,
            decay_rate_per_second: 0.1,
            amplitude: Sample::from_f64(0.15).unwrap(),
            frames: FrameCount::new(16_384),
            sample_rate: rate,
        };
        let out = inharmonic_additive(spec).unwrap();
        let fft_size = 16_384;
        let bin_hz = rate.get() as f64 / fft_size as f64;
        let audio = PositionedAudio::new(FramePosition::new(0), out).unwrap();
        let spec_data = spectrum(
            &audio,
            rate,
            0,
            None,
            fft_size,
            AnalysisWindow::PeriodicHann,
        )
        .unwrap();

        let harmonic_10 = 10.0 * f0;
        let stretched_10 = harmonic_10 * (1.0 + b * 100.0).sqrt();
        let (peak_hz, peak_mag) = peak_hz_in_band(
            &spec_data,
            rate,
            fft_size,
            harmonic_10 - 20.0,
            stretched_10 + 40.0,
        );
        assert!(
            (peak_hz - stretched_10).abs() <= bin_hz * 1.5,
            "expected 10th partial peak at {stretched_10} Hz, got {peak_hz} Hz (harmonic was {harmonic_10} Hz)"
        );
        assert!(peak_hz > harmonic_10 + 40.0);
        assert!(peak_mag > 1e-2);
    }

    #[test]
    fn omits_above_nyquist_partials_silently_and_stays_finite() {
        let rate = sample_rate();

        // Many partials pushing far above Nyquist are omitted cleanly without error.
        let high_partials = inharmonic_additive(InharmonicAdditiveSpec {
            frequency_hz: 440.0,
            inharmonicity_b: 1e-3,
            partials: 500,
            rolloff: 1.0,
            decay_rate_per_second: 1.0,
            amplitude: Sample::from_f64(0.2).unwrap(),
            frames: FrameCount::new(2_048),
            sample_rate: rate,
        })
        .unwrap();
        assert_eq!(high_partials.frame_count(), 2_048);
        assert!(
            high_partials
                .channel(0)
                .unwrap()
                .iter()
                .any(|&s| s != Sample::SILENCE)
        );

        // All partials above Nyquist (either via f0 >= nyquist or B stretching f1 >= nyquist) -> exact silence.
        let silence_expected = AudioBuffer::silence(1, 512).unwrap();
        let above_via_f0 = inharmonic_additive(InharmonicAdditiveSpec {
            frequency_hz: 25_000.0,
            inharmonicity_b: 0.0,
            partials: 4,
            rolloff: 1.0,
            decay_rate_per_second: 1.0,
            amplitude: Sample::ONE,
            frames: FrameCount::new(512),
            sample_rate: rate,
        })
        .unwrap();
        assert_eq!(above_via_f0, silence_expected);

        let above_via_b = inharmonic_additive(InharmonicAdditiveSpec {
            frequency_hz: 20_000.0,
            inharmonicity_b: 1.0,
            partials: 4,
            rolloff: 1.0,
            decay_rate_per_second: 1.0,
            amplitude: Sample::ONE,
            frames: FrameCount::new(512),
            sample_rate: rate,
        })
        .unwrap();
        assert_eq!(above_via_b, silence_expected);
    }

    #[test]
    fn rejects_invalid_parameters_and_handles_zero_frames() {
        let base = base_spec();

        let empty = inharmonic_additive(InharmonicAdditiveSpec {
            frames: FrameCount::new(0),
            ..base
        })
        .unwrap();
        assert_eq!(empty.channel_count(), 1);
        assert_eq!(empty.frame_count(), 0);

        for bad_freq in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -10.0, 0.0] {
            assert_eq!(
                inharmonic_additive(InharmonicAdditiveSpec {
                    frequency_hz: bad_freq,
                    ..base
                }),
                Err(InharmonicAdditiveError::InvalidFrequency)
            );
            assert_eq!(
                inharmonic_additive(InharmonicAdditiveSpec {
                    frequency_hz: bad_freq,
                    frames: FrameCount::new(0),
                    ..base
                }),
                Err(InharmonicAdditiveError::InvalidFrequency)
            );
        }

        for bad_b in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1e-6, -1.0] {
            assert_eq!(
                inharmonic_additive(InharmonicAdditiveSpec {
                    inharmonicity_b: bad_b,
                    ..base
                }),
                Err(InharmonicAdditiveError::InvalidInharmonicity)
            );
        }

        assert_eq!(
            inharmonic_additive(InharmonicAdditiveSpec {
                partials: 0,
                ..base
            }),
            Err(InharmonicAdditiveError::InvalidPartials)
        );

        for bad_rolloff in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -0.1] {
            assert_eq!(
                inharmonic_additive(InharmonicAdditiveSpec {
                    rolloff: bad_rolloff,
                    ..base
                }),
                Err(InharmonicAdditiveError::InvalidRolloff)
            );
        }

        for bad_decay in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -0.1] {
            assert_eq!(
                inharmonic_additive(InharmonicAdditiveSpec {
                    decay_rate_per_second: bad_decay,
                    ..base
                }),
                Err(InharmonicAdditiveError::InvalidDecayRate)
            );
        }
    }

    #[test]
    fn graph_node_renders_is_pure_and_caches_by_all_parameters() {
        let spec = InharmonicAdditiveSpec {
            inharmonicity_b: 4e-4,
            frames: FrameCount::new(512),
            ..base_spec()
        };

        let mut graph = AudioGraph::default();
        assert_eq!(
            graph.add_node(1, AudioOp::InharmonicAdditive(spec), 1, 1),
            Err(GraphError::InvalidPort)
        );
        graph
            .add_node(1, AudioOp::InharmonicAdditive(spec), 0, 1)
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
        assert_eq!(uncached.buffer(), &inharmonic_additive(spec).unwrap());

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
            InharmonicAdditiveSpec {
                frequency_hz: 260.0,
                ..spec
            },
            InharmonicAdditiveSpec {
                inharmonicity_b: 1e-3,
                ..spec
            },
            InharmonicAdditiveSpec {
                partials: 4,
                ..spec
            },
            InharmonicAdditiveSpec {
                rolloff: 1.5,
                ..spec
            },
            InharmonicAdditiveSpec {
                decay_rate_per_second: 2.0,
                ..spec
            },
            InharmonicAdditiveSpec {
                amplitude: Sample::from_f64(0.15).unwrap(),
                ..spec
            },
            InharmonicAdditiveSpec {
                frames: FrameCount::new(513),
                ..spec
            },
            InharmonicAdditiveSpec {
                sample_rate: SampleRate::new(44_100).unwrap(),
                ..spec
            },
        ];
        for variant in variants {
            let mut g = AudioGraph::default();
            g.add_node(1, AudioOp::InharmonicAdditive(variant), 0, 1)
                .unwrap();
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
                AudioOp::InharmonicAdditive(InharmonicAdditiveSpec {
                    partials: 0,
                    ..spec
                }),
                0,
                1,
            )
            .unwrap();
        assert_eq!(bad_graph.render((1, 0)), Err(GraphError::RenderFailure));
    }
}
