//! Portable offline Matching Pursuit audio analysis and atomic resynthesis.
//!
//! This crate depends only on `functone-core` and `functone-dsp` and performs
//! pure in-memory computation with no filesystem I/O, wall-clock access, or
//! implicit entropy.

pub mod atom;
pub mod matching_pursuit;

pub use atom::{Atom, PlacedAtom, RenderError, render_atoms};
pub use matching_pursuit::{
    AnalysisError, DampedSineCandidate, DampedSineGridSpec, DampedSineRefiner, GridSpacing,
    MatchingPursuitConfig, MatchingPursuitResult, NoopRefiner, matching_pursuit_damped_sine,
    matching_pursuit_damped_sine_with_refiner, project_damped_sine,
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
        };

        let coarse = matching_pursuit_damped_sine(&target, rate, &cfg).unwrap();
        let refined =
            matching_pursuit_damped_sine_with_refiner(&target, rate, &cfg, &SimpleFreqRefiner)
                .unwrap();
        assert!(refined.residual_energy < coarse.residual_energy * 0.01);
    }
}
