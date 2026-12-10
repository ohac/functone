//! Parallel 2-pole modal resonator bank effect.

use functone_core::{AudioBuffer, Sample, SampleRate};

/// Parameters for one 2-pole resonant bandpass mode.
///
/// Each mode implements the transfer function
/// `H(z) = 0.5 * amplitude * (1 - z^-2) / (1 - 2 R cos(w0) z^-1 + R^2 z^-2)`
/// where `w0 = 2π * frequency_hz / sample_rate` and
/// `R = exp(-damping_rate_per_second / sample_rate)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ResonatorMode {
    /// Resonant center frequency in Hz. Must be finite and in `(0, sample_rate / 2)`.
    pub frequency_hz: f64,
    /// Exponential damping rate in reciprocal seconds (`s^-1`), matching
    /// `DampedSineSpec::damping_rate_per_second`. Must be finite and `>= 0.0`.
    pub damping_rate_per_second: f64,
    /// Mode output gain multiplier. Must be finite.
    pub amplitude: f64,
}

/// Parameters for a multichannel parallel modal resonator bank.
///
/// Output is the unnormalized sum of all modes. All channels share the mode
/// definitions while keeping independent per-channel filter state.
#[derive(Clone, Debug, PartialEq)]
pub struct ResonatorBankSpec {
    /// Non-empty list of parallel 2-pole resonator modes.
    pub modes: Vec<ResonatorMode>,
    /// Explicit sample rate.
    pub sample_rate: SampleRate,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ResonatorBankError {
    EmptyModes,
    InvalidFrequency,
    InvalidDampingRate,
    InvalidAmplitude,
    NonFinite,
    Allocation,
}

impl core::fmt::Display for ResonatorBankError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for ResonatorBankError {}

struct ModeState {
    b0: f64,
    a1: f64,
    a2: f64,
    y1: f64,
    y2: f64,
}

/// Processes every channel independently through a bank of parallel 2-pole
/// modal resonators and sums all mode outputs without automatic normalization.
///
/// Output channel count and frame count match `input`. Floating-point filter
/// recursion and summation classify this operation as `Pure`. Each output
/// sample is quantized once to signed Q4.28 using ties-to-even rounding and
/// saturation.
pub fn resonator_bank(
    input: &AudioBuffer,
    spec: &ResonatorBankSpec,
) -> Result<AudioBuffer, ResonatorBankError> {
    if spec.modes.is_empty() {
        return Err(ResonatorBankError::EmptyModes);
    }

    let rate = spec.sample_rate.get() as f64;
    let nyquist = rate / 2.0;

    let mut states = Vec::new();
    states
        .try_reserve_exact(spec.modes.len())
        .map_err(|_| ResonatorBankError::Allocation)?;

    for mode in &spec.modes {
        if !mode.frequency_hz.is_finite()
            || mode.frequency_hz <= 0.0
            || mode.frequency_hz >= nyquist
        {
            return Err(ResonatorBankError::InvalidFrequency);
        }
        if !mode.damping_rate_per_second.is_finite() || mode.damping_rate_per_second < 0.0 {
            return Err(ResonatorBankError::InvalidDampingRate);
        }
        if !mode.amplitude.is_finite() {
            return Err(ResonatorBankError::InvalidAmplitude);
        }

        let omega = core::f64::consts::TAU * mode.frequency_hz / rate;
        let radius = (-mode.damping_rate_per_second / rate).exp();
        let b0 = 0.5 * mode.amplitude;
        let a1 = -2.0 * radius * omega.cos();
        let a2 = radius * radius;
        if ![b0, a1, a2].iter().all(|v| v.is_finite()) {
            return Err(ResonatorBankError::NonFinite);
        }
        states.push(ModeState {
            b0,
            a1,
            a2,
            y1: 0.0,
            y2: 0.0,
        });
    }

    let channel_count = input.channel_count();
    let frames = input.frame_count();
    if frames == 0 {
        return AudioBuffer::silence(channel_count, 0).map_err(|_| ResonatorBankError::Allocation);
    }

    let mut channels = Vec::new();
    channels
        .try_reserve_exact(channel_count)
        .map_err(|_| ResonatorBankError::Allocation)?;

    for channel_index in 0..channel_count {
        let source = input
            .channel(channel_index)
            .ok_or(ResonatorBankError::Allocation)?;
        let mut out_channel = Vec::new();
        out_channel
            .try_reserve_exact(frames)
            .map_err(|_| ResonatorBankError::Allocation)?;

        let (mut x1, mut x2) = (0.0_f64, 0.0_f64);
        for state in &mut states {
            state.y1 = 0.0;
            state.y2 = 0.0;
        }

        for &sample in source {
            let x = sample.to_f64();
            let x_diff = x - x2;
            let mut sum = 0.0_f64;
            for state in &mut states {
                let y = state.b0 * x_diff - state.a1 * state.y1 - state.a2 * state.y2;
                if !y.is_finite() {
                    return Err(ResonatorBankError::NonFinite);
                }
                state.y2 = state.y1;
                state.y1 = y;
                sum += y;
            }
            x2 = x1;
            x1 = x;
            if !sum.is_finite() {
                return Err(ResonatorBankError::NonFinite);
            }
            let quantized = Sample::from_f64(sum).ok_or(ResonatorBankError::NonFinite)?;
            out_channel.push(quantized);
        }

        channels.push(out_channel);
    }

    AudioBuffer::from_channels(channels).map_err(|_| ResonatorBankError::Allocation)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{AnalysisWindow, Measurement, level_statistics, spectrum};
    use crate::{
        AudioGraph, AudioOp, GraphError, MemoryRenderCache, Reproducibility, SineSpec, sine,
    };
    use functone_core::{FrameCount, FramePosition, FrameRange, PositionedAudio};
    use std::sync::Arc;

    fn sample_rate() -> SampleRate {
        SampleRate::new(48_000).unwrap()
    }

    fn impulse(frames: usize) -> AudioBuffer {
        let mut ch = vec![Sample::SILENCE; frames];
        if !ch.is_empty() {
            ch[0] = Sample::ONE;
        }
        AudioBuffer::from_channels(vec![ch]).unwrap()
    }

    fn rms_linear(audio: &PositionedAudio, range: FrameRange) -> f64 {
        let stats = level_statistics(audio, Some(range)).unwrap();
        match stats.channels[0].rms_linear {
            Measurement::Finite(value) => value,
            other => panic!("expected finite RMS, got {other:?}"),
        }
    }

    fn average_zero_crossing_interval(samples: &[Sample]) -> f64 {
        let crossings: Vec<usize> = samples
            .windows(2)
            .enumerate()
            .filter_map(|(index, pair)| {
                let a = pair[0].raw();
                let b = pair[1].raw();
                ((a <= 0 && b > 0) || (a >= 0 && b < 0)).then_some(index)
            })
            .collect();
        assert!(crossings.len() >= 2);
        let span = crossings.last().unwrap() - crossings.first().unwrap();
        span as f64 / (crossings.len() - 1) as f64
    }

    #[test]
    fn silence_input_produces_exact_silence_and_channels_are_independent() {
        let rate = sample_rate();
        let silence = AudioBuffer::silence(2, 512).unwrap();
        let spec = ResonatorBankSpec {
            modes: vec![
                ResonatorMode {
                    frequency_hz: 440.0,
                    damping_rate_per_second: 5.0,
                    amplitude: 1.0,
                },
                ResonatorMode {
                    frequency_hz: 880.0,
                    damping_rate_per_second: 8.0,
                    amplitude: 0.5,
                },
            ],
            sample_rate: rate,
        };
        let out = resonator_bank(&silence, &spec).unwrap();
        assert_eq!(out, silence);

        // Stereo independence: impulse on ch0 only leaves ch1 silent.
        let mut left = vec![Sample::SILENCE; 512];
        left[0] = Sample::ONE;
        let stereo = AudioBuffer::from_channels(vec![left, vec![Sample::SILENCE; 512]]).unwrap();
        let stereo_out = resonator_bank(&stereo, &spec).unwrap();
        assert!(
            stereo_out
                .channel(0)
                .unwrap()
                .iter()
                .any(|&s| s != Sample::SILENCE)
        );
        assert!(
            stereo_out
                .channel(1)
                .unwrap()
                .iter()
                .all(|&s| s == Sample::SILENCE)
        );
    }

    #[test]
    fn single_mode_impulse_response_matches_damped_sinusoid_frequency_and_decay() {
        let rate = sample_rate();
        let target_hz = 440.0;
        let damping = 10.0;
        let input = impulse(24_000);
        let out = resonator_bank(
            &input,
            &ResonatorBankSpec {
                modes: vec![ResonatorMode {
                    frequency_hz: target_hz,
                    damping_rate_per_second: damping,
                    amplitude: 1.0,
                }],
                sample_rate: rate,
            },
        )
        .unwrap();
        let ch = out.channel(0).unwrap();

        // Expected half-period in samples is sample_rate / (2 * frequency_hz).
        let expected_half_period = rate.get() as f64 / (2.0 * target_hz);
        let measured_half_period = average_zero_crossing_interval(&ch[100..6_000]);
        assert!(
            (measured_half_period - expected_half_period).abs() < 0.5,
            "expected half-period ~{expected_half_period}, got {measured_half_period}"
        );

        // Check exponential decay envelope over 0.1 s (4,800 frames): RMS ratio ~ exp(-damping * 0.1).
        let audio = PositionedAudio::new(FramePosition::new(0), out).unwrap();
        let w1 = FrameRange::new(FramePosition::new(480), FramePosition::new(2_400)).unwrap();
        let w2 = FrameRange::new(
            FramePosition::new(480 + 4_800),
            FramePosition::new(2_400 + 4_800),
        )
        .unwrap();
        let ratio = rms_linear(&audio, w2) / rms_linear(&audio, w1);
        let expected_ratio = (-damping * 0.1_f64).exp();
        assert!(
            (ratio - expected_ratio).abs() < 0.02,
            "expected decay ratio ~{expected_ratio}, got {ratio}"
        );
    }

    #[test]
    fn multiple_modes_produce_distinct_fft_peaks_at_each_mode_frequency() {
        let rate = sample_rate();
        let fft_size = 16_384;
        let input = impulse(fft_size);
        let freqs = [440.0, 1_175.0, 2_793.0];
        let modes: Vec<_> = freqs
            .iter()
            .map(|&frequency_hz| ResonatorMode {
                frequency_hz,
                damping_rate_per_second: 6.0,
                amplitude: 0.5,
            })
            .collect();

        let out = resonator_bank(
            &input,
            &ResonatorBankSpec {
                modes,
                sample_rate: rate,
            },
        )
        .unwrap();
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
        let bin_hz = rate.get() as f64 / fft_size as f64;

        for &target_hz in &freqs {
            let low_bin = ((target_hz - 150.0) / bin_hz).floor().max(1.0) as usize;
            let high_bin = ((target_hz + 150.0) / bin_hz).ceil() as usize;
            let (peak_bin, peak_mag) = (low_bin..=high_bin)
                .map(|b| (b, spec_data.magnitudes[b]))
                .max_by(|a, b| a.1.total_cmp(&b.1))
                .unwrap();
            let peak_hz = spec_data.frequency_hz(peak_bin).unwrap();
            assert!(
                (peak_hz - target_hz).abs() <= bin_hz * 1.5,
                "mode {target_hz} Hz peaked at {peak_hz} Hz"
            );
            // Peak stands well above an off-resonance floor bin midway between modes.
            let floor_bin = ((800.0) / bin_hz).round() as usize;
            assert!(
                peak_mag > spec_data.magnitudes[floor_bin] * 10.0,
                "mode {target_hz} Hz peak {peak_mag} not prominent above floor {}",
                spec_data.magnitudes[floor_bin]
            );
        }
    }

    #[test]
    fn sustained_sine_at_mode_frequency_resonates_and_grows_larger_than_input() {
        let rate = sample_rate();
        let mode_hz = 600.0;
        let frames = 12_000;
        let input = sine(SineSpec {
            frequency_hz: mode_hz,
            amplitude: Sample::from_f64(0.05).unwrap(),
            frames: FrameCount::new(frames),
            sample_rate: rate,
            phase_cycles: 0.0,
        })
        .unwrap();

        let out = resonator_bank(
            &input,
            &ResonatorBankSpec {
                modes: vec![ResonatorMode {
                    frequency_hz: mode_hz,
                    damping_rate_per_second: 120.0,
                    amplitude: 0.1,
                }],
                sample_rate: rate,
            },
        )
        .unwrap();

        let steady =
            FrameRange::new(FramePosition::new(6_000), FramePosition::new(12_000)).unwrap();
        let in_rms = rms_linear(
            &PositionedAudio::new(FramePosition::new(0), input).unwrap(),
            steady,
        );
        let out_rms = rms_linear(
            &PositionedAudio::new(FramePosition::new(0), out).unwrap(),
            steady,
        );
        assert!(
            out_rms > in_rms * 5.0,
            "expected resonant gain > 5x at mode frequency: in={in_rms}, out={out_rms}"
        );
    }

    #[test]
    fn rejects_invalid_parameters_including_empty_modes_and_handles_empty_input() {
        let rate = sample_rate();
        let input = impulse(32);
        let empty = AudioBuffer::silence(2, 0).unwrap();
        let valid_mode = ResonatorMode {
            frequency_hz: 440.0,
            damping_rate_per_second: 5.0,
            amplitude: 1.0,
        };
        let valid_spec = ResonatorBankSpec {
            modes: vec![valid_mode],
            sample_rate: rate,
        };

        let empty_out = resonator_bank(&empty, &valid_spec).unwrap();
        assert_eq!(empty_out.channel_count(), 2);
        assert_eq!(empty_out.frame_count(), 0);

        let empty_modes = ResonatorBankSpec {
            modes: vec![],
            sample_rate: rate,
        };
        assert_eq!(
            resonator_bank(&input, &empty_modes),
            Err(ResonatorBankError::EmptyModes)
        );
        assert_eq!(
            resonator_bank(&empty, &empty_modes),
            Err(ResonatorBankError::EmptyModes)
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
            let mut mode = valid_mode;
            mode.frequency_hz = bad_freq;
            assert_eq!(
                resonator_bank(
                    &input,
                    &ResonatorBankSpec {
                        modes: vec![mode],
                        sample_rate: rate
                    }
                ),
                Err(ResonatorBankError::InvalidFrequency)
            );
        }

        for bad_damping in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1e-9, -5.0] {
            let mut mode = valid_mode;
            mode.damping_rate_per_second = bad_damping;
            assert_eq!(
                resonator_bank(
                    &input,
                    &ResonatorBankSpec {
                        modes: vec![mode],
                        sample_rate: rate
                    }
                ),
                Err(ResonatorBankError::InvalidDampingRate)
            );
        }

        for bad_amp in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let mut mode = valid_mode;
            mode.amplitude = bad_amp;
            assert_eq!(
                resonator_bank(
                    &input,
                    &ResonatorBankSpec {
                        modes: vec![mode],
                        sample_rate: rate
                    }
                ),
                Err(ResonatorBankError::InvalidAmplitude)
            );
        }
    }

    #[test]
    fn graph_node_preserves_position_is_pure_and_caches_by_all_parameters() {
        let rate = sample_rate();
        let spec = ResonatorBankSpec {
            modes: vec![
                ResonatorMode {
                    frequency_hz: 440.0,
                    damping_rate_per_second: 8.0,
                    amplitude: 0.6,
                },
                ResonatorMode {
                    frequency_hz: 1_000.0,
                    damping_rate_per_second: 12.0,
                    amplitude: 0.4,
                },
            ],
            sample_rate: rate,
        };
        let source = Arc::new(PositionedAudio::new(FramePosition::new(-10), impulse(512)).unwrap());

        let mut graph = AudioGraph::default();
        assert_eq!(
            graph.add_node(2, AudioOp::ResonatorBank(spec.clone()), 0, 1),
            Err(GraphError::InvalidPort)
        );
        graph
            .add_node(1, AudioOp::Source(source.clone()), 0, 1)
            .unwrap();
        graph
            .add_node(2, AudioOp::ResonatorBank(spec.clone()), 1, 1)
            .unwrap();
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
        assert_eq!(uncached.start(), FramePosition::new(-10));
        assert_eq!(
            uncached.buffer(),
            &resonator_bank(source.buffer(), &spec).unwrap()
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

        let mut variants = Vec::new();
        let mut s = spec.clone();
        s.modes[0].frequency_hz = 450.0;
        variants.push(s);
        let mut s = spec.clone();
        s.modes[0].damping_rate_per_second = 15.0;
        variants.push(s);
        let mut s = spec.clone();
        s.modes[0].amplitude = 0.3;
        variants.push(s);
        let mut s = spec.clone();
        s.modes.pop();
        variants.push(s);
        let mut s = spec;
        s.sample_rate = SampleRate::new(44_100).unwrap();
        variants.push(s);

        for variant in variants {
            let mut g = AudioGraph::default();
            g.add_node(1, AudioOp::Source(source.clone()), 0, 1)
                .unwrap();
            g.add_node(2, AudioOp::ResonatorBank(variant.clone()), 1, 1)
                .unwrap();
            g.connect(1, 0, 2, 0).unwrap();
            let before = cache.stats().renders;
            let rendered = g
                .render_cached((2, 0), variant.sample_rate, "native-v1", &mut cache)
                .unwrap();
            assert!(cache.stats().renders > before);
            assert_ne!(*rendered, *cached);
        }

        let mut bad_graph = AudioGraph::default();
        bad_graph
            .add_node(1, AudioOp::Source(source), 0, 1)
            .unwrap();
        bad_graph
            .add_node(
                2,
                AudioOp::ResonatorBank(ResonatorBankSpec {
                    modes: vec![],
                    sample_rate: rate,
                }),
                1,
                1,
            )
            .unwrap();
        bad_graph.connect(1, 0, 2, 0).unwrap();
        assert_eq!(bad_graph.render((2, 0)), Err(GraphError::RenderFailure));
    }
}
