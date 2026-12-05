//! Portable offline Matching Pursuit audio analysis and atomic resynthesis.
//!
//! This crate depends only on `functone-core` and `functone-dsp` and performs
//! pure in-memory computation with no filesystem I/O, wall-clock access, or
//! implicit entropy.

pub mod atom;
pub mod matching_pursuit;
pub mod mixed_dictionary;

pub use atom::{Atom, PlacedAtom, RenderError, render_atoms};
pub use matching_pursuit::{
    AnalysisError, DampedSineCandidate, DampedSineGridSpec, DampedSineRefiner, GridSpacing,
    LocalDampedSineRefiner, LocalRefinerConfig, MatchingPursuitConfig, MatchingPursuitResult,
    NoopRefiner, matching_pursuit_damped_sine, matching_pursuit_damped_sine_with_refiner,
    project_damped_sine,
};
pub use mixed_dictionary::{
    ChirpletCandidate, ChirpletGridSpec, GaborCandidate, GaborGridSpec, ImpulseCandidate,
    ImpulseGridSpec, LocalChirpletRefinerConfig, LocalGaborRefinerConfig,
    LocalImpulseRefinerConfig, LocalMixedRefiner, MixedAtomRefiner, MixedCandidate,
    MixedDictionarySpec, MixedMatchingPursuitConfig, NoopMixedRefiner, matching_pursuit_mixed,
    matching_pursuit_mixed_with_refiner, project_chirplet, project_gabor_atom,
    project_impulse_atom,
};

#[cfg(test)]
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
}
