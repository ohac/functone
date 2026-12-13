//! Portable offline Matching Pursuit audio analysis and atomic resynthesis.
//!
//! This crate depends only on `functone-core` and `functone-dsp` and performs
//! pure in-memory computation with no filesystem I/O, wall-clock access, or
//! implicit entropy.

#[cfg(feature = "matching-pursuit")]
pub mod atom;
#[cfg(feature = "loudness")]
pub mod loudness;
#[cfg(feature = "matching-pursuit")]
pub mod matching_pursuit;
#[cfg(feature = "matching-pursuit")]
pub mod mixed_dictionary;
#[cfg(feature = "matching-pursuit")]
pub mod noise_layer;
#[cfg(feature = "spectral")]
pub mod spectral;
#[cfg(feature = "time-domain")]
pub mod time_domain;

#[cfg(feature = "matching-pursuit")]
pub use atom::{Atom, PlacedAtom, RenderError, render_atoms};
#[cfg(feature = "matching-pursuit")]
pub use matching_pursuit::{
    AnalysisError, DampedSineCandidate, DampedSineGridSpec, DampedSineRefiner, GridSpacing,
    LocalDampedSineRefiner, LocalRefinerConfig, MatchingPursuitConfig, MatchingPursuitResult,
    NoopRefiner, matching_pursuit_damped_sine, matching_pursuit_damped_sine_with_refiner,
    project_damped_sine,
};
#[cfg(feature = "matching-pursuit")]
pub use mixed_dictionary::{
    ChirpletCandidate, ChirpletGridSpec, GaborCandidate, GaborGridSpec, ImpulseCandidate,
    ImpulseGridSpec, LocalChirpletRefinerConfig, LocalGaborRefinerConfig,
    LocalImpulseRefinerConfig, LocalMixedRefiner, MixedAtomRefiner, MixedCandidate,
    MixedDictionarySpec, MixedMatchingPursuitConfig, NoopMixedRefiner, matching_pursuit_mixed,
    matching_pursuit_mixed_with_refiner, project_chirplet, project_gabor_atom,
    project_impulse_atom,
};
#[cfg(feature = "matching-pursuit")]
pub use noise_layer::{
    NoiseBandEnvelope, NoiseLayerError, NoiseLayerSpec, NoiseMeasureConfig, compute_residual,
    measure_mp_noise_layer, measure_noise_layer, render_atoms_and_noise, render_noise_layer,
    signal_snr_db,
};

#[cfg(all(test, feature = "matching-pursuit"))]
mod tests {
    use super::*;
    use functone_core::{AudioBuffer, FrameCount, Sample, SampleRate};
    use functone_dsp::{ChirpletSpec, DampedSineSpec, GaborAtomSpec, ImpulseAtomSpec, damped_sine};

    fn sample_rate() -> SampleRate {
        SampleRate::new(48_000).unwrap()
    }

    fn compute_snr_db(reference: &AudioBuffer, reconstructed: &AudioBuffer) -> f64 {
        assert_eq!(reference.channel_count(), 1);
        assert_eq!(reconstructed.channel_count(), 1);
        assert_eq!(reference.frame_count(), reconstructed.frame_count());
        let a = reference.channel(0).unwrap();
        let b = reconstructed.channel(0).unwrap();
        let sig_energy: f64 = a.iter().map(|s| s.to_f64().powi(2)).sum();
        let err_energy: f64 = a
            .iter()
            .zip(b)
            .map(|(x, y)| (x.to_f64() - y.to_f64()).powi(2))
            .sum();
        assert!(sig_energy > 0.0);
        if err_energy == 0.0 {
            f64::INFINITY
        } else {
            10.0 * (sig_energy / err_energy).log10()
        }
    }

    fn manual_mix_damped_sines(
        entries: &[(u64, DampedSineSpec)],
        total_frames: usize,
    ) -> AudioBuffer {
        let mut accum = vec![0_i64; total_frames];
        for &(start, spec) in entries {
            let buf = damped_sine(spec).unwrap();
            let ch = buf.channel(0).unwrap();
            let start = start as usize;
            if start < total_frames {
                let len = ch.len().min(total_frames - start);
                for i in 0..len {
                    accum[start + i] += ch[i].raw() as i64;
                }
            }
        }
        let samples = accum
            .into_iter()
            .map(|v| Sample::from_raw(v.clamp(i32::MIN as i64, i32::MAX as i64) as i32))
            .collect();
        AudioBuffer::from_channels(vec![samples]).unwrap()
    }

    #[test]
    fn render_atoms_round_trip_matches_non_overlapping_and_overlapping_damped_sines() {
        let rate = sample_rate();

        // Case 1: 3 non-overlapping DampedSine atoms.
        let non_overlapping_specs = [
            (
                0_u64,
                DampedSineSpec {
                    frequency_hz: 220.0,
                    damping_rate_per_second: 8.0,
                    amplitude: Sample::from_f64(0.6).unwrap(),
                    phase_cycles: 0.1,
                    frames: FrameCount::new(1_000),
                    sample_rate: rate,
                },
            ),
            (
                1_200_u64,
                DampedSineSpec {
                    frequency_hz: 440.0,
                    damping_rate_per_second: 12.0,
                    amplitude: Sample::from_f64(0.5).unwrap(),
                    phase_cycles: 0.35,
                    frames: FrameCount::new(1_000),
                    sample_rate: rate,
                },
            ),
            (
                2_400_u64,
                DampedSineSpec {
                    frequency_hz: 660.0,
                    damping_rate_per_second: 5.0,
                    amplitude: Sample::from_f64(0.4).unwrap(),
                    phase_cycles: 0.75,
                    frames: FrameCount::new(1_000),
                    sample_rate: rate,
                },
            ),
        ];
        let total = 3_600_usize;
        let expected = manual_mix_damped_sines(&non_overlapping_specs, total);
        let placed: Vec<PlacedAtom> = non_overlapping_specs
            .iter()
            .map(|&(start_frame, spec)| PlacedAtom {
                start_frame,
                atom: Atom::DampedSine(spec),
            })
            .collect();
        let rendered = render_atoms(&placed, FrameCount::new(total as u64), rate).unwrap();
        assert_eq!(rendered, expected);

        // Case 2: 3 partially overlapping DampedSine atoms, with the last truncated past buffer end.
        let overlapping_specs = [
            (
                0_u64,
                DampedSineSpec {
                    frequency_hz: 300.0,
                    damping_rate_per_second: 4.0,
                    amplitude: Sample::from_f64(0.45).unwrap(),
                    phase_cycles: 0.0,
                    frames: FrameCount::new(2_400),
                    sample_rate: rate,
                },
            ),
            (
                800_u64,
                DampedSineSpec {
                    frequency_hz: 520.0,
                    damping_rate_per_second: 6.0,
                    amplitude: Sample::from_f64(0.4).unwrap(),
                    phase_cycles: 0.25,
                    frames: FrameCount::new(2_400),
                    sample_rate: rate,
                },
            ),
            (
                2_000_u64,
                DampedSineSpec {
                    frequency_hz: 880.0,
                    damping_rate_per_second: 10.0,
                    amplitude: Sample::from_f64(0.35).unwrap(),
                    phase_cycles: 0.6,
                    frames: FrameCount::new(2_400), // extends past 3_600 => truncated cleanly
                    sample_rate: rate,
                },
            ),
        ];
        let expected_overlap = manual_mix_damped_sines(&overlapping_specs, total);
        let placed_overlap: Vec<PlacedAtom> = overlapping_specs
            .iter()
            .map(|&(start_frame, spec)| PlacedAtom {
                start_frame,
                atom: Atom::DampedSine(spec),
            })
            .collect();
        let rendered_overlap =
            render_atoms(&placed_overlap, FrameCount::new(total as u64), rate).unwrap();
        assert_eq!(rendered_overlap, expected_overlap);
    }

    #[test]
    fn render_atoms_supports_all_atom_variants_and_validates_sample_rate() {
        let rate = sample_rate();
        let atoms = [
            PlacedAtom {
                start_frame: 0,
                atom: Atom::DampedSine(DampedSineSpec {
                    frequency_hz: 440.0,
                    damping_rate_per_second: 5.0,
                    amplitude: Sample::from_f64(0.2).unwrap(),
                    phase_cycles: 0.0,
                    frames: FrameCount::new(256),
                    sample_rate: rate,
                }),
            },
            PlacedAtom {
                start_frame: 100,
                atom: Atom::GaborAtom(GaborAtomSpec {
                    frequency_hz: 660.0,
                    center_seconds: 0.002,
                    sigma_seconds: 0.001,
                    amplitude: Sample::from_f64(0.2).unwrap(),
                    phase_cycles: 0.25,
                    frames: FrameCount::new(256),
                    sample_rate: rate,
                }),
            },
            PlacedAtom {
                start_frame: 200,
                atom: Atom::Chirplet(ChirpletSpec {
                    start_frequency_hz: 300.0,
                    end_frequency_hz: 900.0,
                    damping_rate_per_second: 4.0,
                    amplitude: Sample::from_f64(0.2).unwrap(),
                    phase_cycles: 0.0,
                    frames: FrameCount::new(256),
                    sample_rate: rate,
                }),
            },
            PlacedAtom {
                start_frame: 300,
                atom: Atom::ImpulseAtom(ImpulseAtomSpec {
                    center_seconds: 0.001,
                    sigma_seconds: 0.000_2,
                    amplitude: Sample::from_f64(0.2).unwrap(),
                    frames: FrameCount::new(128),
                    sample_rate: rate,
                }),
            },
            // Placed past the output length: ignored without error.
            PlacedAtom {
                start_frame: 10_000,
                atom: Atom::ImpulseAtom(ImpulseAtomSpec {
                    center_seconds: 0.001,
                    sigma_seconds: 0.000_5,
                    amplitude: Sample::ONE,
                    frames: FrameCount::new(64),
                    sample_rate: rate,
                }),
            },
        ];

        let rendered = render_atoms(&atoms, FrameCount::new(512), rate).unwrap();
        assert_eq!(rendered.channel_count(), 1);
        assert_eq!(rendered.frame_count(), 512);
        assert!(
            rendered
                .channel(0)
                .unwrap()
                .iter()
                .any(|&s| s != Sample::SILENCE)
        );

        let wrong_rate = SampleRate::new(44_100).unwrap();
        assert_eq!(
            render_atoms(&atoms, FrameCount::new(512), wrong_rate),
            Err(RenderError::SampleRateMismatch)
        );
    }

    #[test]
    fn matching_pursuit_recovers_three_damped_sine_mixture_above_20db_snr() {
        let rate = sample_rate();
        let total_frames = 9_600_u64; // 0.2 s at 48 kHz
        let atom_len = FrameCount::new(4_800); // 0.1 s

        // 3 known DampedSine atoms with staggered overlapping onsets, distinct
        // frequencies, damping rates, amplitudes, and arbitrary initial phases.
        let ground_truth = [
            PlacedAtom {
                start_frame: 0,
                atom: Atom::DampedSine(DampedSineSpec {
                    frequency_hz: 300.0,
                    damping_rate_per_second: 10.0,
                    amplitude: Sample::from_f64(0.55).unwrap(),
                    phase_cycles: 0.18,
                    frames: atom_len,
                    sample_rate: rate,
                }),
            },
            PlacedAtom {
                start_frame: 2_400,
                atom: Atom::DampedSine(DampedSineSpec {
                    frequency_hz: 550.0,
                    damping_rate_per_second: 15.0,
                    amplitude: Sample::from_f64(0.45).unwrap(),
                    phase_cycles: 0.62,
                    frames: atom_len,
                    sample_rate: rate,
                }),
            },
            PlacedAtom {
                start_frame: 4_800,
                atom: Atom::DampedSine(DampedSineSpec {
                    frequency_hz: 800.0,
                    damping_rate_per_second: 5.0,
                    amplitude: Sample::from_f64(0.40).unwrap(),
                    phase_cycles: 0.37,
                    frames: atom_len,
                    sample_rate: rate,
                }),
            },
        ];

        let target = render_atoms(&ground_truth, FrameCount::new(total_frames), rate).unwrap();

        let config = MatchingPursuitConfig {
            max_atoms: 5,
            residual_energy_ratio_threshold: 0.001, // 30 dB stop target
            grid: DampedSineGridSpec {
                frequency_min_hz: 200.0,
                frequency_max_hz: 1_000.0,
                frequency_steps: 33, // 25 Hz linear step (covers 300, 550, 800 Hz)
                frequency_spacing: GridSpacing::Linear,
                damping_min_per_second: 5.0,
                damping_max_per_second: 20.0,
                damping_steps: 4, // 5, 10, 15, 20 s^-1
                damping_spacing: GridSpacing::Linear,
                start_frame_hop: 1_200,
                atom_frames: atom_len,
            },
            refit_amplitudes: false,
            prune_amplitude_threshold: 0.0,
        };

        let result = matching_pursuit_damped_sine(&target, rate, &config).unwrap();
        assert!(
            (3..=5).contains(&result.atoms.len()),
            "expected 3..=5 extracted atoms, got {}",
            result.atoms.len()
        );

        let reconstructed =
            render_atoms(&result.atoms, FrameCount::new(total_frames), rate).unwrap();
        let snr_db = compute_snr_db(&target, &reconstructed);
        assert!(
            snr_db >= 20.0,
            "expected reconstructed SNR >= 20 dB, got {snr_db:.2} dB (atoms={}, ratio={})",
            result.atoms.len(),
            result.residual_energy_ratio
        );
        // Reported residual SNR matches resynthesized SNR closely.
        if let Some(reported_snr) = result.snr_db() {
            assert!(
                reported_snr >= 20.0,
                "expected reported SNR >= 20 dB, got {reported_snr:.2} dB"
            );
        }
    }

    #[test]
    fn matching_pursuit_handles_simultaneous_three_atom_chord_off_grid_above_20db_snr() {
        let rate = sample_rate();
        let total_frames = 4_800_u64; // 0.1 s

        // 3 simultaneous DampedSine atoms with slightly off-grid frequencies/dampings.
        let ground_truth = [
            PlacedAtom {
                start_frame: 0,
                atom: Atom::DampedSine(DampedSineSpec {
                    frequency_hz: 261.6,
                    damping_rate_per_second: 6.0,
                    amplitude: Sample::from_f64(0.50).unwrap(),
                    phase_cycles: 0.11,
                    frames: FrameCount::new(total_frames),
                    sample_rate: rate,
                }),
            },
            PlacedAtom {
                start_frame: 0,
                atom: Atom::DampedSine(DampedSineSpec {
                    frequency_hz: 329.6,
                    damping_rate_per_second: 9.0,
                    amplitude: Sample::from_f64(0.45).unwrap(),
                    phase_cycles: 0.44,
                    frames: FrameCount::new(total_frames),
                    sample_rate: rate,
                }),
            },
            PlacedAtom {
                start_frame: 0,
                atom: Atom::DampedSine(DampedSineSpec {
                    frequency_hz: 392.0,
                    damping_rate_per_second: 12.0,
                    amplitude: Sample::from_f64(0.40).unwrap(),
                    phase_cycles: 0.77,
                    frames: FrameCount::new(total_frames),
                    sample_rate: rate,
                }),
            },
        ];

        let target = render_atoms(&ground_truth, FrameCount::new(total_frames), rate).unwrap();
        let config = MatchingPursuitConfig {
            max_atoms: 5,
            residual_energy_ratio_threshold: 0.001,
            grid: DampedSineGridSpec {
                frequency_min_hz: 200.0,
                frequency_max_hz: 500.0,
                frequency_steps: 121, // 2.5 Hz resolution
                frequency_spacing: GridSpacing::Logarithmic,
                damping_min_per_second: 3.0,
                damping_max_per_second: 18.0,
                damping_steps: 6,
                damping_spacing: GridSpacing::Logarithmic,
                start_frame_hop: total_frames,
                atom_frames: FrameCount::new(total_frames),
            },
            refit_amplitudes: false,
            prune_amplitude_threshold: 0.0,
        };

        let result = matching_pursuit_damped_sine(&target, rate, &config).unwrap();
        assert!((3..=5).contains(&result.atoms.len()));
        let reconstructed =
            render_atoms(&result.atoms, FrameCount::new(total_frames), rate).unwrap();
        let snr_db = compute_snr_db(&target, &reconstructed);
        assert!(
            snr_db >= 20.0,
            "expected off-grid 3-atom chord SNR >= 20 dB, got {snr_db:.2} dB"
        );
    }

    #[test]
    fn empty_silent_zero_atoms_and_invalid_configs_are_handled_cleanly() {
        let rate = sample_rate();

        // render_atoms with 0 atoms and 0 frames.
        let empty_zero = render_atoms(&[], FrameCount::new(0), rate).unwrap();
        assert_eq!(empty_zero.channel_count(), 1);
        assert_eq!(empty_zero.frame_count(), 0);

        let silent_zero = render_atoms(&[], FrameCount::new(256), rate).unwrap();
        assert_eq!(silent_zero, AudioBuffer::silence(1, 256).unwrap());

        let valid_config = MatchingPursuitConfig {
            max_atoms: 4,
            residual_energy_ratio_threshold: 0.01,
            grid: DampedSineGridSpec {
                frequency_min_hz: 100.0,
                frequency_max_hz: 1_000.0,
                frequency_steps: 10,
                frequency_spacing: GridSpacing::Linear,
                damping_min_per_second: 0.0,
                damping_max_per_second: 10.0,
                damping_steps: 3,
                damping_spacing: GridSpacing::Linear,
                start_frame_hop: 256,
                atom_frames: FrameCount::new(512),
            },
            refit_amplitudes: false,
            prune_amplitude_threshold: 0.0,
        };

        // Empty input buffer.
        let empty_buf = AudioBuffer::silence(1, 0).unwrap();
        let empty_res = matching_pursuit_damped_sine(&empty_buf, rate, &valid_config).unwrap();
        assert!(empty_res.atoms.is_empty());
        assert_eq!(empty_res.input_energy, 0.0);
        assert_eq!(empty_res.residual_energy, 0.0);
        assert_eq!(empty_res.residual_energy_ratio, 0.0);
        assert_eq!(empty_res.iterations, 0);
        assert_eq!(empty_res.snr_db(), None);

        // Silent input buffer.
        let silent_buf = AudioBuffer::silence(1, 1_024).unwrap();
        let silent_res = matching_pursuit_damped_sine(&silent_buf, rate, &valid_config).unwrap();
        assert!(silent_res.atoms.is_empty());
        assert_eq!(silent_res.iterations, 0);

        // Non-empty signal with max_atoms == 0.
        let tone = damped_sine(DampedSineSpec {
            frequency_hz: 440.0,
            damping_rate_per_second: 2.0,
            amplitude: Sample::ONE,
            phase_cycles: 0.0,
            frames: FrameCount::new(512),
            sample_rate: rate,
        })
        .unwrap();
        let zero_max = matching_pursuit_damped_sine(
            &tone,
            rate,
            &MatchingPursuitConfig {
                max_atoms: 0,
                ..valid_config
            },
        )
        .unwrap();
        assert!(zero_max.atoms.is_empty());
        assert_eq!(zero_max.iterations, 0);
        assert!((zero_max.residual_energy_ratio - 1.0).abs() < 1e-12);

        // Stereo input is rejected.
        let stereo = AudioBuffer::silence(2, 512).unwrap();
        assert_eq!(
            matching_pursuit_damped_sine(&stereo, rate, &valid_config),
            Err(AnalysisError::UnsupportedChannelCount)
        );

        // Invalid threshold.
        for bad_thresh in [-0.01, 1.01, f64::NAN, f64::INFINITY] {
            let mut cfg = valid_config;
            cfg.residual_energy_ratio_threshold = bad_thresh;
            assert_eq!(
                matching_pursuit_damped_sine(&tone, rate, &cfg),
                Err(AnalysisError::InvalidThreshold)
            );
        }

        // Invalid frequency grid.
        let mut bad_freq = valid_config;
        bad_freq.grid.frequency_steps = 0;
        assert_eq!(
            matching_pursuit_damped_sine(&tone, rate, &bad_freq),
            Err(AnalysisError::InvalidFrequencyGrid)
        );
        let mut bad_log_freq = valid_config;
        bad_log_freq.grid.frequency_min_hz = 0.0;
        bad_log_freq.grid.frequency_spacing = GridSpacing::Logarithmic;
        assert_eq!(
            matching_pursuit_damped_sine(&tone, rate, &bad_log_freq),
            Err(AnalysisError::InvalidFrequencyGrid)
        );
        let mut nyquist_freq = valid_config;
        nyquist_freq.grid.frequency_max_hz = 24_000.0;
        assert_eq!(
            matching_pursuit_damped_sine(&tone, rate, &nyquist_freq),
            Err(AnalysisError::InvalidFrequencyGrid)
        );

        // Invalid damping grid.
        let mut bad_damp = valid_config;
        bad_damp.grid.damping_min_per_second = -1.0;
        assert_eq!(
            matching_pursuit_damped_sine(&tone, rate, &bad_damp),
            Err(AnalysisError::InvalidDampingGrid)
        );
        let mut bad_log_damp = valid_config;
        bad_log_damp.grid.damping_min_per_second = 0.0;
        bad_log_damp.grid.damping_spacing = GridSpacing::Logarithmic;
        assert_eq!(
            matching_pursuit_damped_sine(&tone, rate, &bad_log_damp),
            Err(AnalysisError::InvalidDampingGrid)
        );

        // Invalid hop and atom frames.
        let mut bad_hop = valid_config;
        bad_hop.grid.start_frame_hop = 0;
        assert_eq!(
            matching_pursuit_damped_sine(&tone, rate, &bad_hop),
            Err(AnalysisError::InvalidStartFrameHop)
        );
        let mut bad_atom_frames = valid_config;
        bad_atom_frames.grid.atom_frames = FrameCount::new(0);
        assert_eq!(
            matching_pursuit_damped_sine(&tone, rate, &bad_atom_frames),
            Err(AnalysisError::InvalidAtomFrames)
        );
    }

    #[test]
    fn custom_refiner_hook_can_refine_grid_candidate() {
        struct SimpleFreqRefiner;
        impl DampedSineRefiner for SimpleFreqRefiner {
            fn refine(
                &self,
                residual: &[f64],
                sample_rate: SampleRate,
                candidate: DampedSineCandidate,
            ) -> DampedSineCandidate {
                let mut best = candidate;
                for delta_hz in [-4.0, -2.0, 2.0, 4.0] {
                    if let Some(trial) = project_damped_sine(
                        residual,
                        sample_rate,
                        candidate.start_frame,
                        candidate.frames,
                        candidate.frequency_hz + delta_hz,
                        candidate.damping_rate_per_second,
                    ) {
                        if trial.energy_reduction > best.energy_reduction {
                            best = trial;
                        }
                    }
                }
                best
            }
        }

        let rate = sample_rate();
        let target = damped_sine(DampedSineSpec {
            frequency_hz: 444.0, // 4 Hz off the coarse 440 Hz grid point
            damping_rate_per_second: 5.0,
            amplitude: Sample::from_f64(0.8).unwrap(),
            phase_cycles: 0.2,
            frames: FrameCount::new(4_800),
            sample_rate: rate,
        })
        .unwrap();

        let cfg = MatchingPursuitConfig {
            max_atoms: 1,
            residual_energy_ratio_threshold: 0.0,
            grid: DampedSineGridSpec {
                frequency_min_hz: 400.0,
                frequency_max_hz: 500.0,
                frequency_steps: 6, // 400, 420, 440, 460, 480, 500 Hz
                frequency_spacing: GridSpacing::Linear,
                damping_min_per_second: 5.0,
                damping_max_per_second: 5.0,
                damping_steps: 1,
                damping_spacing: GridSpacing::Linear,
                start_frame_hop: 4_800,
                atom_frames: FrameCount::new(4_800),
            },
            refit_amplitudes: false,
            prune_amplitude_threshold: 0.0,
        };

        let coarse = matching_pursuit_damped_sine(&target, rate, &cfg).unwrap();
        let refined =
            matching_pursuit_damped_sine_with_refiner(&target, rate, &cfg, &SimpleFreqRefiner)
                .unwrap();
        assert!(refined.residual_energy < coarse.residual_energy * 0.01);
    }

    #[test]
    fn benchmark_1_2s_three_damped_sines_recovers_frequencies_and_snr_above_20db() {
        let rate = sample_rate();
        let total_frames = 57_600_u64; // 1.2 s at 48 kHz
        let start_third = 16_800_u64; // 0.35 s at 48 kHz

        let ground_truth = [
            PlacedAtom {
                start_frame: 0,
                atom: Atom::DampedSine(DampedSineSpec {
                    frequency_hz: 223.5,
                    damping_rate_per_second: 2.5,
                    amplitude: Sample::from_f64(0.8).unwrap(),
                    phase_cycles: 0.0,
                    frames: FrameCount::new(total_frames),
                    sample_rate: rate,
                }),
            },
            PlacedAtom {
                start_frame: 0,
                atom: Atom::DampedSine(DampedSineSpec {
                    frequency_hz: 447.0,
                    damping_rate_per_second: 4.0,
                    amplitude: Sample::from_f64(0.5).unwrap(),
                    phase_cycles: 0.25,
                    frames: FrameCount::new(total_frames),
                    sample_rate: rate,
                }),
            },
            PlacedAtom {
                start_frame: start_third,
                atom: Atom::DampedSine(DampedSineSpec {
                    frequency_hz: 891.0,
                    damping_rate_per_second: 7.0,
                    amplitude: Sample::from_f64(0.45).unwrap(),
                    phase_cycles: 0.15,
                    frames: FrameCount::new(total_frames - start_third),
                    sample_rate: rate,
                }),
            },
        ];

        let target = render_atoms(&ground_truth, FrameCount::new(total_frames), rate).unwrap();

        let grid = DampedSineGridSpec {
            frequency_min_hz: 50.0,
            frequency_max_hz: 4_000.0,
            frequency_steps: 160,
            frequency_spacing: GridSpacing::Logarithmic,
            damping_min_per_second: 0.5,
            damping_max_per_second: 20.0,
            damping_steps: 16,
            damping_spacing: GridSpacing::Logarithmic,
            start_frame_hop: 512,
            atom_frames: FrameCount::new(total_frames),
        };
        let config = MatchingPursuitConfig {
            max_atoms: 6,
            residual_energy_ratio_threshold: 1e-4, // 40 dB target
            grid,
            refit_amplitudes: true,
            prune_amplitude_threshold: 1e-3,
        };
        let refiner = LocalDampedSineRefiner::from_grid(&grid);

        let result =
            matching_pursuit_damped_sine_with_refiner(&target, rate, &config, &refiner).unwrap();
        assert!(
            result.atoms.len() <= 6,
            "expected <= 6 atoms, got {}",
            result.atoms.len()
        );

        let reconstructed =
            render_atoms(&result.atoms, FrameCount::new(total_frames), rate).unwrap();
        let snr_db = compute_snr_db(&target, &reconstructed);
        assert!(
            snr_db >= 20.0,
            "expected reconstructed SNR >= 20 dB, got {snr_db:.2} dB (atoms={}, ratio={})",
            result.atoms.len(),
            result.residual_energy_ratio
        );

        let recovered_freqs: Vec<f64> = result
            .atoms
            .iter()
            .filter_map(|p| match p.atom {
                Atom::DampedSine(s) => Some(s.frequency_hz),
                _ => None,
            })
            .collect();

        for expected_hz in [223.5_f64, 447.0, 891.0] {
            let matched = recovered_freqs
                .iter()
                .any(|&f| (f - expected_hz).abs() / expected_hz <= 0.02);
            assert!(
                matched,
                "expected recovered frequency within ±2% of {expected_hz} Hz, got {recovered_freqs:?}"
            );
        }
    }

    #[test]
    fn omp_refit_improves_correlated_atoms_prunes_tiny_atoms_and_guards_bad_refiner() {
        let rate = sample_rate();
        let frames = 4_800_u64;

        // Two close frequencies whose bases have strong non-zero inner product:
        // OMP refit recovers exact amplitudes/phases in 2 atoms, beating pure greedy MP.
        let truth = [
            PlacedAtom {
                start_frame: 0,
                atom: Atom::DampedSine(DampedSineSpec {
                    frequency_hz: 200.0,
                    damping_rate_per_second: 10.0,
                    amplitude: Sample::from_f64(0.6).unwrap(),
                    phase_cycles: 0.1,
                    frames: FrameCount::new(frames),
                    sample_rate: rate,
                }),
            },
            PlacedAtom {
                start_frame: 0,
                atom: Atom::DampedSine(DampedSineSpec {
                    frequency_hz: 210.0,
                    damping_rate_per_second: 10.0,
                    amplitude: Sample::from_f64(0.55).unwrap(),
                    phase_cycles: 0.4,
                    frames: FrameCount::new(frames),
                    sample_rate: rate,
                }),
            },
        ];
        let target = render_atoms(&truth, FrameCount::new(frames), rate).unwrap();

        let grid = DampedSineGridSpec {
            frequency_min_hz: 200.0,
            frequency_max_hz: 210.0,
            frequency_steps: 2,
            frequency_spacing: GridSpacing::Linear,
            damping_min_per_second: 10.0,
            damping_max_per_second: 10.0,
            damping_steps: 1,
            damping_spacing: GridSpacing::Linear,
            start_frame_hop: frames,
            atom_frames: FrameCount::new(frames),
        };
        let greedy_cfg = MatchingPursuitConfig {
            max_atoms: 2,
            residual_energy_ratio_threshold: 0.0,
            grid,
            refit_amplitudes: false,
            prune_amplitude_threshold: 0.0,
        };
        let omp_cfg = MatchingPursuitConfig {
            refit_amplitudes: true,
            prune_amplitude_threshold: 1e-4,
            ..greedy_cfg
        };

        let greedy = matching_pursuit_damped_sine(&target, rate, &greedy_cfg).unwrap();
        let omp = matching_pursuit_damped_sine(&target, rate, &omp_cfg).unwrap();
        assert_eq!(omp.atoms.len(), 2);
        assert!(
            omp.residual_energy < greedy.residual_energy * 1e-3,
            "expected OMP refit to far outperform greedy on correlated atoms: omp={}, greedy={}",
            omp.residual_energy,
            greedy.residual_energy
        );

        // Pruning test: grid has [434 Hz, 446 Hz] (neither is 440 Hz).
        // Iteration 0 accepts off-grid 434 Hz; iteration 1 refines onto exact 440 Hz;
        // joint OMP refit drives the 434 Hz atom's weight to ~0 and prunes it (2 iterations -> 1 atom).
        let single_target = damped_sine(DampedSineSpec {
            frequency_hz: 440.0,
            damping_rate_per_second: 5.0,
            amplitude: Sample::from_f64(0.7).unwrap(),
            phase_cycles: 0.2,
            frames: FrameCount::new(frames),
            sample_rate: rate,
        })
        .unwrap();
        struct SecondIterExactRefiner(std::cell::Cell<usize>);
        impl DampedSineRefiner for SecondIterExactRefiner {
            fn refine(
                &self,
                residual: &[f64],
                sample_rate: SampleRate,
                candidate: DampedSineCandidate,
            ) -> DampedSineCandidate {
                let n = self.0.get();
                self.0.set(n + 1);
                if n == 0 {
                    // First iteration: leave off-frequency grid winner unchanged.
                    candidate
                } else {
                    // Second iteration: snap onto exact 440 Hz; joint refit should zero & prune the 1st atom.
                    project_damped_sine(residual, sample_rate, 0, candidate.frames, 440.0, 5.0)
                        .unwrap_or(candidate)
                }
            }
        }
        let prune_cfg = MatchingPursuitConfig {
            max_atoms: 3,
            residual_energy_ratio_threshold: 1e-8,
            grid: DampedSineGridSpec {
                frequency_min_hz: 434.0,
                frequency_max_hz: 446.0,
                frequency_steps: 2, // 434 Hz and 446 Hz only
                frequency_spacing: GridSpacing::Linear,
                damping_min_per_second: 5.0,
                damping_max_per_second: 5.0,
                damping_steps: 1,
                damping_spacing: GridSpacing::Linear,
                start_frame_hop: frames,
                atom_frames: FrameCount::new(frames),
            },
            refit_amplitudes: true,
            prune_amplitude_threshold: 1e-3,
        };
        let pruned = matching_pursuit_damped_sine_with_refiner(
            &single_target,
            rate,
            &prune_cfg,
            &SecondIterExactRefiner(std::cell::Cell::new(0)),
        )
        .unwrap();
        assert_eq!(pruned.iterations, 2);
        assert_eq!(pruned.atoms.len(), 1);
        assert!(pruned.residual_energy_ratio < 1e-8);

        // Adversarial refiner guard: a refiner that worsens the candidate must be rejected
        // in favor of the grid winner.
        struct BadRefiner;
        impl DampedSineRefiner for BadRefiner {
            fn refine(
                &self,
                _residual: &[f64],
                _sample_rate: SampleRate,
                mut candidate: DampedSineCandidate,
            ) -> DampedSineCandidate {
                candidate.frequency_hz = 2_000.0;
                candidate.amplitude = 0.01;
                candidate
            }
        }
        let baseline = matching_pursuit_damped_sine(&single_target, rate, &prune_cfg).unwrap();
        let guarded = matching_pursuit_damped_sine_with_refiner(
            &single_target,
            rate,
            &prune_cfg,
            &BadRefiner,
        )
        .unwrap();
        assert_eq!(guarded.atoms, baseline.atoms);

        // Invalid prune threshold is rejected.
        let mut bad_prune = prune_cfg;
        bad_prune.prune_amplitude_threshold = -0.1;
        assert_eq!(
            matching_pursuit_damped_sine(&single_target, rate, &bad_prune),
            Err(AnalysisError::InvalidPruneThreshold)
        );
    }

    #[test]
    fn benchmark_mixed_dictionary_recovers_four_atom_families_above_20db_snr() {
        let rate = sample_rate();
        let rate_f = rate.get() as f64;
        let total_frames = 57_600_u64; // 1.2 s at 48 kHz
        let chirp_start = 7_200_u64; // 0.15 s at 48 kHz

        let ground_truth = [
            PlacedAtom {
                start_frame: 0,
                atom: Atom::DampedSine(DampedSineSpec {
                    frequency_hz: 330.0,
                    damping_rate_per_second: 3.0,
                    amplitude: Sample::from_f64(0.6).unwrap(),
                    phase_cycles: 0.12,
                    frames: FrameCount::new(total_frames),
                    sample_rate: rate,
                }),
            },
            PlacedAtom {
                start_frame: 0,
                atom: Atom::GaborAtom(GaborAtomSpec {
                    frequency_hz: 1_200.0,
                    center_seconds: 0.5,
                    sigma_seconds: 0.030,
                    amplitude: Sample::from_f64(0.5).unwrap(),
                    phase_cycles: 0.27,
                    frames: FrameCount::new(total_frames),
                    sample_rate: rate,
                }),
            },
            PlacedAtom {
                start_frame: 0,
                atom: Atom::ImpulseAtom(ImpulseAtomSpec {
                    center_seconds: 0.8,
                    sigma_seconds: 0.000_2,
                    amplitude: Sample::from_f64(0.7).unwrap(),
                    frames: FrameCount::new(total_frames),
                    sample_rate: rate,
                }),
            },
            PlacedAtom {
                start_frame: chirp_start,
                atom: Atom::Chirplet(ChirpletSpec {
                    start_frequency_hz: 400.0,
                    end_frequency_hz: 900.0,
                    damping_rate_per_second: 1.0,
                    amplitude: Sample::from_f64(0.4).unwrap(),
                    phase_cycles: 0.08,
                    frames: FrameCount::new(total_frames - chirp_start),
                    sample_rate: rate,
                }),
            },
        ];

        let target = render_atoms(&ground_truth, FrameCount::new(total_frames), rate).unwrap();

        let dictionary = MixedDictionarySpec {
            damped_sine: Some(DampedSineGridSpec {
                frequency_min_hz: 100.0,
                frequency_max_hz: 2_000.0,
                frequency_steps: 96,
                frequency_spacing: GridSpacing::Logarithmic,
                damping_min_per_second: 0.5,
                damping_max_per_second: 12.0,
                damping_steps: 6,
                damping_spacing: GridSpacing::Logarithmic,
                start_frame_hop: 1_200,
                atom_frames: FrameCount::new(total_frames),
            }),
            gabor: Some(GaborGridSpec {
                frequency_min_hz: 200.0,
                frequency_max_hz: 2_400.0,
                frequency_steps: 36,
                frequency_spacing: GridSpacing::Logarithmic,
                sigma_min_seconds: 0.010,
                sigma_max_seconds: 0.060,
                sigma_steps: 4,
                sigma_spacing: GridSpacing::Logarithmic,
                center_frame_hop: 1_200,
                support_sigmas: 4.5,
            }),
            impulse: Some(ImpulseGridSpec {
                sigma_min_seconds: 0.000_1,
                sigma_max_seconds: 0.001_0,
                sigma_steps: 5,
                sigma_spacing: GridSpacing::Logarithmic,
                center_frame_hop: 16,
                support_sigmas: 5.0,
            }),
            chirplet: Some(ChirpletGridSpec {
                start_frequency_min_hz: 200.0,
                start_frequency_max_hz: 1_000.0,
                start_frequency_steps: 9,
                start_frequency_spacing: GridSpacing::Logarithmic,
                freq_ratio_min: 0.5,
                freq_ratio_max: 4.0,
                freq_ratio_steps: 6,
                damping_min_per_second: 0.5,
                damping_max_per_second: 4.0,
                damping_steps: 3,
                damping_spacing: GridSpacing::Logarithmic,
                start_frame_hop: 3_600,
                atom_frames: FrameCount::new(total_frames),
            }),
        };

        let config = MixedMatchingPursuitConfig {
            max_atoms: 6,
            residual_energy_ratio_threshold: 1e-4,
            dictionary,
            refit_amplitudes: true,
            prune_amplitude_threshold: 1e-3,
        };
        let refiner = LocalMixedRefiner::from_dictionary(&dictionary, rate);

        let result = matching_pursuit_mixed_with_refiner(&target, rate, &config, &refiner).unwrap();
        let reconstructed =
            render_atoms(&result.atoms, FrameCount::new(total_frames), rate).unwrap();
        let snr_db = compute_snr_db(&target, &reconstructed);
        assert!(
            snr_db >= 20.0,
            "expected mixed-dictionary reconstructed SNR >= 20 dB, got {snr_db:.2} dB (atoms={:?})",
            result.atoms
        );

        let has_damped = result.atoms.iter().any(|p| match p.atom {
            Atom::DampedSine(s) => (s.frequency_hz - 330.0).abs() / 330.0 <= 0.03,
            _ => false,
        });
        assert!(
            has_damped,
            "expected DampedSine near 330 Hz (±3%), got {:?}",
            result.atoms
        );

        let has_gabor = result.atoms.iter().any(|p| match p.atom {
            Atom::GaborAtom(s) => {
                let global_center = p.start_frame as f64 / rate_f + s.center_seconds;
                (s.frequency_hz - 1_200.0).abs() / 1_200.0 <= 0.03
                    && (global_center - 0.5).abs() <= 0.020
            }
            _ => false,
        });
        assert!(
            has_gabor,
            "expected GaborAtom near 1200 Hz (±3%) and center 0.5 s (±20 ms), got {:?}",
            result.atoms
        );

        let has_impulse = result.atoms.iter().any(|p| match p.atom {
            Atom::ImpulseAtom(s) => {
                let global_center = p.start_frame as f64 / rate_f + s.center_seconds;
                (global_center - 0.8).abs() <= 0.020
            }
            _ => false,
        });
        assert!(
            has_impulse,
            "expected ImpulseAtom near center 0.8 s (±20 ms), got {:?}",
            result.atoms
        );

        let has_chirplet = result.atoms.iter().any(|p| match p.atom {
            Atom::Chirplet(s) => {
                (s.start_frequency_hz - 400.0).abs() / 400.0 <= 0.03
                    && (s.end_frequency_hz - 900.0).abs() / 900.0 <= 0.03
            }
            _ => false,
        });
        assert!(
            has_chirplet,
            "expected Chirplet near 400 -> 900 Hz (±3%), got {:?}",
            result.atoms
        );
    }

    #[test]
    fn mixed_dictionary_handles_negative_impulse_damped_only_parity_and_validation() {
        let rate = sample_rate();
        let total = 4_800_u64;

        // Negative-polarity ImpulseAtom + DampedSine with generalized 1D+2D OMP refit.
        let truth = [
            PlacedAtom {
                start_frame: 0,
                atom: Atom::DampedSine(DampedSineSpec {
                    frequency_hz: 300.0,
                    damping_rate_per_second: 5.0,
                    amplitude: Sample::from_f64(0.5).unwrap(),
                    phase_cycles: 0.2,
                    frames: FrameCount::new(total),
                    sample_rate: rate,
                }),
            },
            PlacedAtom {
                start_frame: 0,
                atom: Atom::ImpulseAtom(ImpulseAtomSpec {
                    center_seconds: 0.05,
                    sigma_seconds: 0.000_5,
                    amplitude: Sample::from_f64(-0.65).unwrap(),
                    frames: FrameCount::new(total),
                    sample_rate: rate,
                }),
            },
        ];
        let target = render_atoms(&truth, FrameCount::new(total), rate).unwrap();

        let dict = MixedDictionarySpec {
            damped_sine: Some(DampedSineGridSpec {
                frequency_min_hz: 200.0,
                frequency_max_hz: 400.0,
                frequency_steps: 5,
                frequency_spacing: GridSpacing::Linear,
                damping_min_per_second: 5.0,
                damping_max_per_second: 5.0,
                damping_steps: 1,
                damping_spacing: GridSpacing::Linear,
                start_frame_hop: total,
                atom_frames: FrameCount::new(total),
            }),
            gabor: None,
            impulse: Some(ImpulseGridSpec {
                sigma_min_seconds: 0.000_25,
                sigma_max_seconds: 0.001,
                sigma_steps: 3,
                sigma_spacing: GridSpacing::Logarithmic,
                center_frame_hop: 32,
                support_sigmas: 5.0,
            }),
            chirplet: None,
        };
        let cfg = MixedMatchingPursuitConfig {
            max_atoms: 2,
            residual_energy_ratio_threshold: 1e-6,
            dictionary: dict,
            refit_amplitudes: true,
            prune_amplitude_threshold: 1e-3,
        };
        let refiner = LocalMixedRefiner::from_dictionary(&dict, rate);
        let res = matching_pursuit_mixed_with_refiner(&target, rate, &cfg, &refiner).unwrap();
        let recon = render_atoms(&res.atoms, FrameCount::new(total), rate).unwrap();
        assert!(compute_snr_db(&target, &recon) >= 40.0);
        assert!(res.atoms.iter().any(|p| match p.atom {
            Atom::ImpulseAtom(s) => s.amplitude.to_f64() < -0.5,
            _ => false,
        }));

        // DampedSine-only mixed dictionary with refit=false matches matching_pursuit_damped_sine.
        let ds_grid = dict.damped_sine.unwrap();
        let ds_only_mixed = matching_pursuit_mixed(
            &target,
            rate,
            &MixedMatchingPursuitConfig {
                max_atoms: 1,
                residual_energy_ratio_threshold: 0.0,
                dictionary: MixedDictionarySpec {
                    damped_sine: Some(ds_grid),
                    ..MixedDictionarySpec::default()
                },
                refit_amplitudes: false,
                prune_amplitude_threshold: 0.0,
            },
        )
        .unwrap();
        let ds_only_direct = matching_pursuit_damped_sine(
            &target,
            rate,
            &MatchingPursuitConfig {
                max_atoms: 1,
                residual_energy_ratio_threshold: 0.0,
                grid: ds_grid,
                refit_amplitudes: false,
                prune_amplitude_threshold: 0.0,
            },
        )
        .unwrap();
        assert_eq!(ds_only_mixed.atoms, ds_only_direct.atoms);

        // Validation error checks.
        assert_eq!(
            matching_pursuit_mixed(
                &target,
                rate,
                &MixedMatchingPursuitConfig {
                    dictionary: MixedDictionarySpec::default(),
                    ..cfg
                },
            ),
            Err(AnalysisError::EmptyDictionary)
        );
        let mut bad_sigma = cfg;
        bad_sigma.dictionary.impulse = Some(ImpulseGridSpec {
            sigma_min_seconds: 0.0,
            ..dict.impulse.unwrap()
        });
        assert_eq!(
            matching_pursuit_mixed(&target, rate, &bad_sigma),
            Err(AnalysisError::InvalidSigmaGrid)
        );
        let mut bad_support = cfg;
        bad_support.dictionary.impulse = Some(ImpulseGridSpec {
            support_sigmas: 0.0,
            ..dict.impulse.unwrap()
        });
        assert_eq!(
            matching_pursuit_mixed(&target, rate, &bad_support),
            Err(AnalysisError::InvalidSupportSigmas)
        );
        let bad_ratio = MixedMatchingPursuitConfig {
            dictionary: MixedDictionarySpec {
                chirplet: Some(ChirpletGridSpec {
                    start_frequency_min_hz: 200.0,
                    start_frequency_max_hz: 400.0,
                    start_frequency_steps: 2,
                    start_frequency_spacing: GridSpacing::Linear,
                    freq_ratio_min: 0.0,
                    freq_ratio_max: 2.0,
                    freq_ratio_steps: 2,
                    damping_min_per_second: 1.0,
                    damping_max_per_second: 2.0,
                    damping_steps: 2,
                    damping_spacing: GridSpacing::Linear,
                    start_frame_hop: 512,
                    atom_frames: FrameCount::new(total),
                }),
                ..MixedDictionarySpec::default()
            },
            ..cfg
        };
        assert_eq!(
            matching_pursuit_mixed(&target, rate, &bad_ratio),
            Err(AnalysisError::InvalidRatioGrid)
        );
    }

    #[test]
    fn noise_layer_measure_and_render_preserves_band_envelopes() {
        let rate = sample_rate();
        let total_frames = 48_000_u64; // 1.0 s
        let hop = 960_u64; // 20 ms (50 knots)
        let knots = ((total_frames - 1) / hop + 1) as usize;

        // Synthesize a known 2-band noise signal:
        // - 500 Hz band rises linearly from 0.04 to 0.36
        // - 4,000 Hz band falls linearly from 0.36 to 0.04
        let rising: Vec<f64> = (0..knots)
            .map(|i| 0.04 + 0.32 * (i as f64 / (knots - 1) as f64))
            .collect();
        let falling: Vec<f64> = rising.iter().rev().copied().collect();

        let truth_spec = NoiseLayerSpec {
            frames: FrameCount::new(total_frames),
            hop_frames: hop,
            bands: vec![
                NoiseBandEnvelope {
                    center_hz: 500.0,
                    q: 4.0,
                    rms_envelope: rising,
                },
                NoiseBandEnvelope {
                    center_hz: 4_000.0,
                    q: 4.0,
                    rms_envelope: falling,
                },
            ],
            seed: 101,
            sample_rate: rate,
        };
        let original = render_noise_layer(&truth_spec).unwrap();

        // Measure with a 7-band log filterbank (250, 500, 1000, 2000, 4000, 8000 Hz -> 6 bands;
        // use 7 bands 250..16000 Hz so exact centers land on 250, 500, 1000, 2000, 4000, 8000, 16000 Hz).
        let measure_cfg = NoiseMeasureConfig {
            bands: 7,
            lowest_hz: 250.0,
            highest_hz: 16_000.0,
            q: 4.0,
            hop_frames: hop,
            seed: 202, // intentionally different seed from original
        };
        let measured = measure_noise_layer(&original, rate, &measure_cfg).unwrap();
        assert_eq!(measured.bands.len(), 7);
        assert!((measured.bands[1].center_hz - 500.0).abs() < 1e-6);
        assert!((measured.bands[4].center_hz - 4_000.0).abs() < 1e-6);

        let resynthesized = render_noise_layer(&measured).unwrap();
        let remeasured = measure_noise_layer(&resynthesized, rate, &measure_cfg).unwrap();

        let half_mean = |env: &[f64], first_half: bool| -> f64 {
            let mid = env.len() / 2;
            let slice = if first_half {
                &env[2..mid]
            } else {
                &env[mid..env.len() - 2]
            };
            slice.iter().sum::<f64>() / slice.len() as f64
        };

        // Band 1 (500 Hz): rises strongly in both original measurement and resynthesized measurement.
        let orig_500_early = half_mean(&measured.bands[1].rms_envelope, true);
        let orig_500_late = half_mean(&measured.bands[1].rms_envelope, false);
        let res_500_early = half_mean(&remeasured.bands[1].rms_envelope, true);
        let res_500_late = half_mean(&remeasured.bands[1].rms_envelope, false);
        assert!(orig_500_late > orig_500_early * 2.0);
        assert!(res_500_late > res_500_early * 2.0);
        let orig_500_slope = orig_500_late / orig_500_early;
        let res_500_slope = res_500_late / res_500_early;
        assert!(
            (res_500_slope - orig_500_slope).abs() / orig_500_slope < 0.25,
            "expected 500 Hz envelope trend preserved: orig_slope={orig_500_slope}, res_slope={res_500_slope}"
        );

        // Band 4 (4,000 Hz): falls strongly in both original and resynthesized measurements.
        let orig_4k_early = half_mean(&measured.bands[4].rms_envelope, true);
        let orig_4k_late = half_mean(&measured.bands[4].rms_envelope, false);
        let res_4k_early = half_mean(&remeasured.bands[4].rms_envelope, true);
        let res_4k_late = half_mean(&remeasured.bands[4].rms_envelope, false);
        assert!(orig_4k_early > orig_4k_late * 2.0);
        assert!(res_4k_early > res_4k_late * 2.0);
        let orig_4k_slope = orig_4k_early / orig_4k_late;
        let res_4k_slope = res_4k_early / res_4k_late;
        assert!(
            (res_4k_slope - orig_4k_slope).abs() / orig_4k_slope < 0.25,
            "expected 4 kHz envelope trend preserved: orig_slope={orig_4k_slope}, res_slope={res_4k_slope}"
        );

        // Inactive bands (2 kHz = band 3, 16 kHz = band 6) remain well below the active bands.
        let res_2k = half_mean(&remeasured.bands[3].rms_envelope, true)
            .max(half_mean(&remeasured.bands[3].rms_envelope, false));
        let res_16k = half_mean(&remeasured.bands[6].rms_envelope, true)
            .max(half_mean(&remeasured.bands[6].rms_envelope, false));
        assert!(
            res_2k < res_500_late * 0.6
                && res_2k < res_4k_early * 0.5
                && res_16k < res_4k_early * 0.25,
            "expected inactive bands quieter than active bands: 2k={res_2k}, 16k={res_16k}, 500={res_500_late}, 4k={res_4k_early}"
        );

        // Overall RMS of resynthesized noise is close to original (within ±4 dB).
        let buf_rms = |buf: &AudioBuffer| {
            let ch = buf.channel(0).unwrap();
            (ch.iter().map(|s| s.to_f64().powi(2)).sum::<f64>() / ch.len() as f64).sqrt()
        };
        let orig_rms = buf_rms(&original);
        let res_rms = buf_rms(&resynthesized);
        let ratio_db = 20.0 * (res_rms / orig_rms).log10();
        assert!(
            ratio_db.abs() < 4.0,
            "expected overall noise RMS within ±4 dB of original: orig={orig_rms}, res={res_rms} ({ratio_db:.2} dB)"
        );
    }

    #[test]
    fn silent_residual_produces_silent_noise_layer_and_render_is_seed_deterministic() {
        let rate = sample_rate();
        let cfg = NoiseMeasureConfig {
            bands: 6,
            lowest_hz: 200.0,
            highest_hz: 6_400.0,
            q: 4.0,
            hop_frames: 480,
            seed: 42,
        };

        // Silent residual -> all-zero envelopes -> exact silent output.
        let silence = AudioBuffer::silence(1, 4_800).unwrap();
        let silent_spec = measure_noise_layer(&silence, rate, &cfg).unwrap();
        assert!(
            silent_spec
                .bands
                .iter()
                .all(|b| b.rms_envelope.iter().all(|&v| v == 0.0))
        );
        let silent_out = render_noise_layer(&silent_spec).unwrap();
        assert_eq!(silent_out, silence);

        // Determinism: identical seed produces bit-for-bit identical output; different seed differs.
        let spec_a = NoiseLayerSpec {
            frames: FrameCount::new(4_800),
            hop_frames: 480,
            bands: vec![
                NoiseBandEnvelope {
                    center_hz: 600.0,
                    q: 4.0,
                    rms_envelope: vec![0.15; 10],
                },
                NoiseBandEnvelope {
                    center_hz: 3_000.0,
                    q: 4.0,
                    rms_envelope: vec![0.10; 10],
                },
            ],
            seed: 777,
            sample_rate: rate,
        };
        let render_1 = render_noise_layer(&spec_a).unwrap();
        let render_2 = render_noise_layer(&spec_a).unwrap();
        assert_eq!(render_1, render_2);

        let mut spec_b = spec_a.clone();
        spec_b.seed = 778;
        let render_other = render_noise_layer(&spec_b).unwrap();
        assert_ne!(render_1, render_other);

        // Empty input and validation errors.
        let empty = AudioBuffer::silence(1, 0).unwrap();
        let empty_spec = measure_noise_layer(&empty, rate, &cfg).unwrap();
        let empty_out = render_noise_layer(&empty_spec).unwrap();
        assert_eq!(empty_out.frame_count(), 0);

        let stereo = AudioBuffer::silence(2, 512).unwrap();
        assert_eq!(
            measure_noise_layer(&stereo, rate, &cfg),
            Err(NoiseLayerError::UnsupportedChannelCount)
        );
        assert_eq!(
            measure_noise_layer(&silence, rate, &NoiseMeasureConfig { bands: 0, ..cfg }),
            Err(NoiseLayerError::InvalidBands)
        );
        assert_eq!(
            measure_noise_layer(&silence, rate, &NoiseMeasureConfig { q: 0.0, ..cfg }),
            Err(NoiseLayerError::InvalidQ)
        );
        assert_eq!(
            measure_noise_layer(
                &silence,
                rate,
                &NoiseMeasureConfig {
                    hop_frames: 0,
                    ..cfg
                }
            ),
            Err(NoiseLayerError::InvalidHopFrames)
        );
        assert_eq!(
            measure_noise_layer(
                &silence,
                rate,
                &NoiseMeasureConfig {
                    lowest_hz: 8_000.0,
                    highest_hz: 4_000.0,
                    ..cfg
                }
            ),
            Err(NoiseLayerError::InvalidFrequencyRange)
        );
        let mut bad_env = spec_a;
        bad_env.bands[0].rms_envelope[0] = -0.1;
        assert_eq!(
            render_noise_layer(&bad_env),
            Err(NoiseLayerError::InvalidEnvelope)
        );
    }

    #[test]
    fn mp_plus_noise_layer_measures_residual_and_evaluates_combined_snr() {
        let rate = sample_rate();
        let total_frames = 24_000_u64; // 0.5 s

        // Tonal DampedSine + high-frequency breathy noise residual.
        let tone_atom = PlacedAtom {
            start_frame: 0,
            atom: Atom::DampedSine(DampedSineSpec {
                frequency_hz: 440.0,
                damping_rate_per_second: 3.0,
                amplitude: Sample::from_f64(0.7).unwrap(),
                phase_cycles: 0.15,
                frames: FrameCount::new(total_frames),
                sample_rate: rate,
            }),
        };
        let noise_truth = NoiseLayerSpec {
            frames: FrameCount::new(total_frames),
            hop_frames: 480,
            bands: vec![NoiseBandEnvelope {
                center_hz: 4_000.0,
                q: 4.0,
                rms_envelope: vec![0.06; 50],
            }],
            seed: 55,
            sample_rate: rate,
        };
        let signal = render_atoms_and_noise(&[tone_atom], &noise_truth).unwrap();

        // Extract tonal atom via Matching Pursuit.
        let grid = DampedSineGridSpec {
            frequency_min_hz: 200.0,
            frequency_max_hz: 1_000.0,
            frequency_steps: 41,
            frequency_spacing: GridSpacing::Logarithmic,
            damping_min_per_second: 1.0,
            damping_max_per_second: 10.0,
            damping_steps: 5,
            damping_spacing: GridSpacing::Logarithmic,
            start_frame_hop: total_frames,
            atom_frames: FrameCount::new(total_frames),
        };
        let mp_cfg = MatchingPursuitConfig {
            max_atoms: 1,
            residual_energy_ratio_threshold: 0.0,
            grid,
            refit_amplitudes: true,
            prune_amplitude_threshold: 1e-3,
        };
        let refiner = LocalDampedSineRefiner::from_grid(&grid);
        let mp_res =
            matching_pursuit_damped_sine_with_refiner(&signal, rate, &mp_cfg, &refiner).unwrap();
        assert_eq!(mp_res.atoms.len(), 1);

        // Measure residual noise layer and resynthesize combined atoms + noise.
        let noise_cfg = NoiseMeasureConfig {
            bands: 6,
            lowest_hz: 250.0,
            highest_hz: 8_000.0,
            q: 4.0,
            hop_frames: 480,
            seed: 99,
        };
        let measured_noise = measure_mp_noise_layer(&signal, &mp_res, rate, &noise_cfg).unwrap();
        let atomic_only = render_atoms(&mp_res.atoms, FrameCount::new(total_frames), rate).unwrap();
        let combined = render_atoms_and_noise(&mp_res.atoms, &measured_noise).unwrap();

        // Evaluate SNR of both atomic-only and combined outputs against original signal.
        let snr_atomic = signal_snr_db(&signal, &atomic_only).unwrap().unwrap();
        let snr_combined = signal_snr_db(&signal, &combined).unwrap().unwrap();
        assert!(
            snr_atomic > 12.0 && snr_combined > 10.0,
            "expected healthy SNR for tonal+noise signal: atomic={snr_atomic:.2} dB, combined={snr_combined:.2} dB"
        );

        // Verify the 4 kHz noise band energy is present in combined output (unlike atomic_only).
        let check_cfg = NoiseMeasureConfig {
            bands: 1,
            lowest_hz: 4_000.0,
            highest_hz: 4_000.0,
            q: 4.0,
            hop_frames: 480,
            seed: 1,
        };
        let orig_4k = measure_noise_layer(&signal, rate, &check_cfg).unwrap();
        let atomic_4k = measure_noise_layer(&atomic_only, rate, &check_cfg).unwrap();
        let combined_4k = measure_noise_layer(&combined, rate, &check_cfg).unwrap();
        let mean_env = |s: &NoiseLayerSpec| {
            let e = &s.bands[0].rms_envelope[2..48];
            e.iter().sum::<f64>() / e.len() as f64
        };
        let atomic_4k_env = mean_env(&atomic_4k);
        let orig_4k_env = mean_env(&orig_4k);
        let combined_4k_env = mean_env(&combined_4k);
        assert!(
            atomic_4k_env < orig_4k_env * 0.45,
            "expected atomic-only 4 kHz energy far below original: atomic={atomic_4k_env}, orig={orig_4k_env}"
        );
        assert!(
            combined_4k_env > orig_4k_env * 0.6 && combined_4k_env > atomic_4k_env * 1.8,
            "expected combined output to restore 4 kHz noise energy: atomic={atomic_4k_env}, combined={combined_4k_env}, orig={orig_4k_env}"
        );
    }

    #[test]
    fn single_band_stationary_noise_round_trip_matches_rms_within_five_percent() {
        let rate = sample_rate();
        let total_frames = 96_000_u64; // 2.0 s for low-variance stationary RMS
        let hop = 960_u64;
        let knots = ((total_frames - 1) / hop + 1) as usize;
        let target_rms = 0.20_f64;

        // Measure RMS over steady interior [0.25 s, 1.75 s) to exclude filter startup transient.
        let steady_rms = |buf: &AudioBuffer| -> f64 {
            let ch = buf.channel(0).unwrap();
            let slice = &ch[12_000..84_000];
            (slice.iter().map(|s| s.to_f64().powi(2)).sum::<f64>() / slice.len() as f64).sqrt()
        };

        let cases = [
            (200.0_f64, 2.0_f64),
            (200.0, 4.0),
            (1_000.0, 2.0),
            (1_000.0, 4.0),
            (1_000.0, 8.0),
            (6_400.0, 2.0),
            (6_400.0, 4.0),
            (12_000.0, 2.0),
        ];

        let mut failures = Vec::new();
        for &(center_hz, q) in &cases {
            let gen_spec = NoiseLayerSpec {
                frames: FrameCount::new(total_frames),
                hop_frames: hop,
                bands: vec![NoiseBandEnvelope {
                    center_hz,
                    q,
                    rms_envelope: vec![target_rms; knots],
                }],
                seed: 1001,
                sample_rate: rate,
            };
            let generated = render_noise_layer(&gen_spec).unwrap();
            let gen_rms = steady_rms(&generated);

            let measured = measure_noise_layer(
                &generated,
                rate,
                &NoiseMeasureConfig {
                    bands: 1,
                    lowest_hz: center_hz,
                    highest_hz: center_hz,
                    q,
                    hop_frames: hop,
                    seed: 2002,
                },
            )
            .unwrap();
            let env_slice = &measured.bands[0].rms_envelope[12..88];
            let mean_env = env_slice.iter().sum::<f64>() / env_slice.len() as f64;

            let resynthesized = render_noise_layer(&measured).unwrap();
            let res_rms = steady_rms(&resynthesized);

            let gen_to_target = gen_rms / target_rms;
            let meas_to_gen = mean_env / gen_rms;
            let round_trip_ratio = res_rms / gen_rms;
            if (gen_to_target - 1.0).abs() > 0.05 || (round_trip_ratio - 1.0).abs() > 0.05 {
                failures.push((center_hz, q, gen_to_target, meas_to_gen, round_trip_ratio));
            }
        }

        assert!(
            failures.is_empty(),
            "round-trip RMS ratio exceeded ±5% tolerance: {failures:?}"
        );
    }
}
