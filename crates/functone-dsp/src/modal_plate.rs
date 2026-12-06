//! Physical-modeling circular metal plate synthesizer (`Exciter -> Modal Plate
//! Resonators -> Nonlinear Cascade Bloom`).
//!
//! Designed as a single self-contained `Pure` `AudioOp` source in the spirit of
//! physical cymbal engines: a deterministic stick/mallet exciter (Gaussian
//! contact pulse + seeded noise burst shaped by `hardness`) drives up to
//! [`MAX_MODAL_PLATE_MODES`] (`128`) circular-plate vibrational modes with
//! frequency-dependent exponential decay and an approximate nonlinear energy
//! cascade (`bloom`) that delays high-frequency mode buildup on crash hits.

use crate::{BiquadKind, BiquadSpec, ControlSignal, biquad, white_noise};
use functone_core::{AudioBuffer, FrameCount, FramePosition, PositionedAudio, Sample, SampleRate};

/// Maximum number of vibrational modes supported by [`ModalPlateSpec`].
pub const MAX_MODAL_PLATE_MODES: usize = 128;

/// Normalized resonant frequency ratios `f_m / base_frequency_hz` for the lowest
/// 16 flexural eigenmodes of a thin circular metal plate (Poisson's ratio
/// `ν ≈ 0.34`, Kirchhoff-Love / Chladni `(m, n)` nodal patterns sorted in
/// ascending order from the fundamental `(2, 0)` saddle mode through `(8, 0)`).
///
/// Above mode 16, Weyl's asymptotic 2D plate density-of-states law scales
/// modal frequencies smoothly via a power law anchored at mode 16 (`18.600 *
/// (m / 16)^1.06`) with tiny seeded radial-asymmetry perturbation.
const CIRCULAR_PLATE_MODE_RATIOS: [f64; 16] = [
    1.000,  // (2, 0) fundamental saddle mode
    1.440,  // (0, 1) first axisymmetric umbrella mode
    2.280,  // (3, 0)
    3.150,  // (1, 1)
    3.970,  // (4, 0)
    5.210,  // (2, 1)
    6.080,  // (5, 0)
    7.340,  // (0, 2)
    8.590,  // (3, 1)
    9.820,  // (6, 0)
    11.150, // (1, 2)
    12.640, // (4, 1)
    13.980, // (7, 0)
    15.420, // (2, 2)
    16.950, // (5, 1)
    18.600, // (8, 0)
];

/// Power-law exponent used to extrapolate circular-plate modes beyond index 16.
const EXTRAPOLATION_EXPONENT: f64 = 1.06;

/// Parameters for a circular metal plate physical-modeling synthesizer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ModalPlateSpec {
    /// Lowest circular-plate mode frequency in Hz. Must be finite and in
    /// `(0, sample_rate / 2)`.
    pub base_frequency_hz: f64,
    /// Number of vibrational modes to synthesize, in `1..=128`. Modes whose
    /// frequency reaches or exceeds Nyquist (`sample_rate / 2`) are silently
    /// omitted rather than failing validation.
    pub mode_count: usize,
    /// Low-mode `T60` decay time in seconds (amplitude drops by 60 dB). Must be
    /// finite and `> 0.0`.
    pub decay_seconds: f64,
    /// Frequency-dependent high-frequency damping factor in `[0.0, 1.0]`.
    /// At `0.0`, all modes decay at the same `T60 = decay_seconds`; toward
    /// `1.0`, higher modes decay progressively faster.
    pub damping: f64,
    /// Stick / mallet contact hardness in `[0.0, 1.0]`, controlling both the
    /// exciter burst brightness and upper-mode excitation coupling.
    pub hardness: f64,
    /// Nonlinear cascade bloom in `[0.0, 1.0]`. At `0.0`, all modes attack
    /// simultaneously at frame 0; higher values delay upper-mode rise times so
    /// the plate shimmers and opens after the initial strike.
    pub bloom: f64,
    /// Explicit SplitMix64 seed for exciter noise and tiny modal asymmetries.
    pub seed: u64,
    /// Output linear amplitude scale in signed Q4.28 storage.
    pub amplitude: Sample,
    /// Number of mono output frames to generate.
    pub frames: FrameCount,
    /// Explicit sample rate.
    pub sample_rate: SampleRate,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ModalPlateError {
    InvalidFrequency,
    InvalidModeCount,
    InvalidDecay,
    InvalidDamping,
    InvalidHardness,
    InvalidBloom,
    NonFinite,
    Allocation,
}

impl core::fmt::Display for ModalPlateError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for ModalPlateError {}

fn next_splitmix64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

fn next_unit_f64(state: &mut u64) -> f64 {
    (next_splitmix64(state) >> 11) as f64 / ((1_u64 << 53) as f64)
}

struct PlateMode {
    cos_step: f64,
    sin_step: f64,
    decay_step: f64,
    rise_step: f64,
    use_bloom: bool,
    gain: f64,
}

fn build_exciter_burst(spec: ModalPlateSpec, frames: usize) -> Result<Vec<f64>, ModalPlateError> {
    let rate = spec.sample_rate.get() as f64;
    let nyquist = rate / 2.0;

    // Short stick/mallet contact window (~18 ms max).
    let burst_len = ((0.018 * rate).round().max(1.0) as usize).min(frames);
    let burst_frames = FrameCount::new(burst_len as u64);

    // Contact pulse width narrows exponentially with stick hardness (2.0 ms -> 60 us).
    let sigma = 0.0020 * 0.030_f64.powf(spec.hardness);
    let center = (3.0 * sigma).min(0.4 * burst_len as f64 / rate);
    let area_norm = (core::f64::consts::TAU.sqrt() * sigma * rate).max(1.0);

    // Generate deterministic seeded white noise and tilt it with a hardness-controlled filter.
    let raw_noise = white_noise(spec.seed ^ 0xA5A5_5A5A_1234_5678, burst_frames)
        .map_err(|_| ModalPlateError::Allocation)?;
    let mut unit_noise = Vec::with_capacity(burst_len);
    for &s in raw_noise.channel(0).ok_or(ModalPlateError::Allocation)? {
        unit_noise.push(Sample::from_raw(s.raw() >> 3));
    }
    let noise_buf =
        AudioBuffer::from_channels(vec![unit_noise]).map_err(|_| ModalPlateError::Allocation)?;
    let pos_noise = PositionedAudio::new(FramePosition::new(0), noise_buf)
        .ok_or(ModalPlateError::Allocation)?;

    let lp_cutoff = (420.0 * 32.0_f64.powf(spec.hardness)).clamp(40.0, nyquist * 0.80);
    let f_ctrl = ControlSignal::constant(lp_cutoff).map_err(|_| ModalPlateError::NonFinite)?;
    let q_ctrl = ControlSignal::constant(core::f64::consts::FRAC_1_SQRT_2)
        .map_err(|_| ModalPlateError::NonFinite)?;
    let g_ctrl = ControlSignal::constant(0.0).map_err(|_| ModalPlateError::NonFinite)?;
    let s_ctrl = ControlSignal::constant(1.0).map_err(|_| ModalPlateError::NonFinite)?;
    let shaped_noise = biquad(
        &pos_noise,
        &f_ctrl,
        &q_ctrl,
        &g_ctrl,
        &s_ctrl,
        BiquadSpec {
            kind: BiquadKind::LowPass,
            sample_rate: spec.sample_rate,
        },
    )
    .map_err(|_| ModalPlateError::NonFinite)?;
    let shaped_ch = shaped_noise
        .buffer()
        .channel(0)
        .ok_or(ModalPlateError::Allocation)?;

    let noise_decay = 380.0 + 420.0 * spec.hardness;
    let noise_weight = 0.08 + 0.14 * spec.hardness;
    let pulse_weight = 0.12 + 0.16 * spec.hardness;

    let mut exciter = Vec::with_capacity(burst_len);
    for (n, &noise_sample) in shaped_ch.iter().enumerate() {
        let t = n as f64 / rate;
        let d = t - center;
        let pulse = (-0.5 * (d / sigma) * (d / sigma)).exp() / area_norm.sqrt();
        let burst_env = (-noise_decay * t).exp();
        exciter.push(pulse_weight * pulse + noise_weight * noise_sample.to_f64() * burst_env);
    }

    Ok(exciter)
}

/// Generates one mono circular-plate physical-modeling buffer.
///
/// The exciter (impulse + deterministic noise shaped by `hardness`) and all
/// internal modal resonators remain self-contained in this single operation.
/// Floating-point trigonometry, power-law mode generation, and exponential
/// damping classify this operation as `Pure`. Each output sample is quantized
/// once to signed Q4.28 using ties-to-even rounding and saturation.
pub fn modal_plate(spec: ModalPlateSpec) -> Result<AudioBuffer, ModalPlateError> {
    let rate = spec.sample_rate.get() as f64;
    let nyquist = rate / 2.0;

    if !spec.base_frequency_hz.is_finite()
        || spec.base_frequency_hz <= 0.0
        || spec.base_frequency_hz >= nyquist
    {
        return Err(ModalPlateError::InvalidFrequency);
    }
    if spec.mode_count == 0 || spec.mode_count > MAX_MODAL_PLATE_MODES {
        return Err(ModalPlateError::InvalidModeCount);
    }
    if !spec.decay_seconds.is_finite() || spec.decay_seconds <= 0.0 {
        return Err(ModalPlateError::InvalidDecay);
    }
    if !spec.damping.is_finite() || !(0.0..=1.0).contains(&spec.damping) {
        return Err(ModalPlateError::InvalidDamping);
    }
    if !spec.hardness.is_finite() || !(0.0..=1.0).contains(&spec.hardness) {
        return Err(ModalPlateError::InvalidHardness);
    }
    if !spec.bloom.is_finite() || !(0.0..=1.0).contains(&spec.bloom) {
        return Err(ModalPlateError::InvalidBloom);
    }

    let frames = usize::try_from(spec.frames.get()).map_err(|_| ModalPlateError::Allocation)?;
    if frames == 0 {
        return AudioBuffer::silence(1, 0).map_err(|_| ModalPlateError::Allocation);
    }

    let amp_scale = spec.amplitude.to_f64();
    if !amp_scale.is_finite() {
        return Err(ModalPlateError::NonFinite);
    }
    if amp_scale == 0.0 {
        return AudioBuffer::silence(1, frames).map_err(|_| ModalPlateError::Allocation);
    }

    let exciter = build_exciter_burst(spec, frames)?;

    // Low-mode alpha corresponding to T60 = ln(1000) / decay_seconds.
    let alpha_low = 1000.0_f64.ln() / spec.decay_seconds;
    let hardness_cutoff = 450.0 * 28.0_f64.powf(spec.hardness);
    let mut rng = spec.seed ^ 0x517C_C1B7_2722_0A95;

    let mut modes = Vec::with_capacity(spec.mode_count);
    let mut energy_sum = 0.0_f64;

    for m in 0..spec.mode_count {
        let base_ratio = CIRCULAR_PLATE_MODE_RATIOS
            .get(m)
            .copied()
            .unwrap_or_else(|| {
                let order = (m + 1) as f64;
                let asym = 1.0 + 0.016 * (next_unit_f64(&mut rng) - 0.5);
                CIRCULAR_PLATE_MODE_RATIOS[15] * (order / 16.0).powf(EXTRAPOLATION_EXPONENT) * asym
            });

        let freq_hz = spec.base_frequency_hz * base_ratio;
        if freq_hz >= nyquist * 0.96 || !freq_hz.is_finite() {
            continue;
        }

        let ratio = (freq_hz / spec.base_frequency_hz).max(1.0);
        // Frequency-dependent exponential decay rate controlled by `damping`.
        let alpha_m = alpha_low * ratio.powf(0.60 * spec.damping);
        let decay_step = (-alpha_m / rate).exp();

        // Hardness controls high-frequency mode excitation coupling.
        let r_hard = freq_hz / hardness_cutoff;
        let exc_coupling =
            (1.0 + r_hard * r_hard).sqrt().recip() * (-0.32 * (1.0 - spec.hardness) * r_hard).exp();
        let mode_rolloff = ratio.powf(-0.32);
        let mode_jitter = 0.78 + 0.44 * next_unit_f64(&mut rng);
        let raw_weight = mode_rolloff * exc_coupling * mode_jitter;

        // Nonlinear energy-cascade bloom delays high-mode rise time; bloom = 0.0 starts all at t = 0.
        let u_freq = (ratio.ln() / 4.2_f64).clamp(0.0, 1.0);
        let (use_bloom, rise_step, bloom_norm) = if spec.bloom > 0.0 {
            let tau_rise = spec.bloom * (0.002 + 0.28 * u_freq.powf(1.6));
            let r_step = (-1.0 / (tau_rise * rate)).exp();
            // Compute peak of (1 - e^-t/tau)^2 * e^-alpha*t and normalize conservatively.
            let ratio_arg = 2.0 / (alpha_m * tau_rise).max(1e-9);
            let t_peak = tau_rise * (1.0 + ratio_arg).ln();
            let peak_env = (1.0 - (-t_peak / tau_rise).exp()).powi(2) * (-alpha_m * t_peak).exp();
            (true, r_step, peak_env.max(0.25).recip())
        } else {
            (false, 0.0, 1.0)
        };

        let gain = raw_weight * bloom_norm;
        energy_sum += raw_weight * raw_weight;

        let omega = core::f64::consts::TAU * freq_hz / rate;
        modes.push(PlateMode {
            cos_step: omega.cos(),
            sin_step: omega.sin(),
            decay_step,
            rise_step,
            use_bloom,
            gain,
        });
    }

    let norm_scale = if energy_sum > 0.0 {
        0.52 * amp_scale / energy_sum.sqrt()
    } else {
        0.0
    };
    let exc_gain = 0.85 * amp_scale;

    let mut out = vec![0.0_f64; frames];
    for (n, &e_val) in exciter.iter().enumerate() {
        out[n] += exc_gain * e_val;
    }

    for mode in modes {
        let mode_amp = mode.gain * norm_scale;
        // Complex oscillator rotated step-by-step: s[0] = 0, c[0] = mode_amp.
        let mut s = 0.0_f64;
        let mut c = mode_amp;
        let mut exp_rise = 1.0_f64;
        let dc = mode.cos_step * mode.decay_step;
        let ds = mode.sin_step * mode.decay_step;

        if mode.use_bloom {
            for sample in &mut out {
                let bloom_env = 1.0 - exp_rise;
                *sample += s * (bloom_env * bloom_env);
                let next_c = c * dc - s * ds;
                let next_s = c * ds + s * dc;
                c = next_c;
                s = next_s;
                exp_rise *= mode.rise_step;
            }
        } else {
            for sample in &mut out {
                *sample += s;
                let next_c = c * dc - s * ds;
                let next_s = c * ds + s * dc;
                c = next_c;
                s = next_s;
            }
        }
    }

    let mut channel = Vec::with_capacity(frames);
    for value in out {
        if !value.is_finite() {
            return Err(ModalPlateError::NonFinite);
        }
        let sample = Sample::from_f64(value).ok_or(ModalPlateError::NonFinite)?;
        channel.push(sample);
    }

    AudioBuffer::from_channels(vec![channel]).map_err(|_| ModalPlateError::Allocation)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{AnalysisWindow, spectrum};
    use crate::{AudioGraph, AudioOp, GraphError, MemoryRenderCache, Reproducibility};

    fn sample_rate() -> SampleRate {
        SampleRate::new(48_000).expect("non-zero sample rate")
    }

    fn base_spec() -> ModalPlateSpec {
        ModalPlateSpec {
            base_frequency_hz: 160.0,
            mode_count: 48,
            decay_seconds: 2.2,
            damping: 0.35,
            hardness: 0.70,
            bloom: 0.50,
            seed: 42,
            amplitude: Sample::from_f64(0.75).unwrap(),
            frames: FrameCount::new(48_000),
            sample_rate: sample_rate(),
        }
    }

    fn rms_slice(slice: &[Sample]) -> f64 {
        let sum_sq: f64 = slice
            .iter()
            .map(|s| {
                let v = s.to_f64();
                v * v
            })
            .sum();
        (sum_sq / slice.len() as f64).sqrt()
    }

    fn spectral_centroid_window_hz(
        buf: &AudioBuffer,
        rate: SampleRate,
        start: usize,
        fft_size: usize,
    ) -> f64 {
        let ch = buf.channel(0).unwrap();
        let slice = AudioBuffer::from_channels(vec![ch[start..start + fft_size].to_vec()]).unwrap();
        let spec = spectrum(
            &PositionedAudio::new(FramePosition::new(0), slice).unwrap(),
            rate,
            0,
            None,
            fft_size,
            AnalysisWindow::PeriodicHann,
        )
        .unwrap();
        let bin_hz = rate.get() as f64 / fft_size as f64;
        let mut weighted = 0.0_f64;
        let mut total = 0.0_f64;
        for (bin, &mag) in spec.magnitudes.iter().enumerate().skip(1) {
            let e = mag * mag;
            weighted += (bin as f64 * bin_hz) * e;
            total += e;
        }
        assert!(total > 0.0);
        weighted / total
    }

    #[test]
    fn identical_spec_renders_bit_identical_output() {
        let spec = base_spec();
        let a = modal_plate(spec).unwrap();
        let b = modal_plate(spec).unwrap();
        assert_eq!(a, b);

        let diff_seed = modal_plate(ModalPlateSpec { seed: 99, ..spec }).unwrap();
        assert_ne!(a, diff_seed);
    }

    #[test]
    fn high_bloom_raises_mid_spectral_centroid_above_attack_while_zero_bloom_does_not() {
        let rate = sample_rate();
        let fs = rate.get() as f64;
        let fft_size = 2_048_usize; // ~42.7 ms window matching 0..0.05 s
        let mid_fft_size = 8_192_usize; // ~170.7 ms window inside 0.3..0.6 s

        let bloom_high = modal_plate(ModalPlateSpec {
            bloom: 0.92,
            damping: 0.25,
            hardness: 0.75,
            mode_count: 64,
            ..base_spec()
        })
        .unwrap();

        let early_hi = spectral_centroid_window_hz(&bloom_high, rate, 0, fft_size);
        let mid_hi =
            spectral_centroid_window_hz(&bloom_high, rate, (0.32 * fs) as usize, mid_fft_size);

        let bloom_zero = modal_plate(ModalPlateSpec {
            bloom: 0.0,
            damping: 0.45,
            hardness: 0.75,
            mode_count: 64,
            ..base_spec()
        })
        .unwrap();

        let early_zero = spectral_centroid_window_hz(&bloom_zero, rate, 0, fft_size);
        let mid_zero =
            spectral_centroid_window_hz(&bloom_zero, rate, (0.32 * fs) as usize, mid_fft_size);

        assert!(
            mid_hi > early_hi * 1.4,
            "expected high-bloom mid centroid ({mid_hi:.1} Hz) >> attack centroid ({early_hi:.1} Hz)"
        );
        assert!(
            mid_zero <= early_zero * 1.05,
            "expected zero-bloom mid centroid ({mid_zero:.1} Hz) not to rise appreciably above attack ({early_zero:.1} Hz)"
        );
    }

    #[test]
    fn higher_hardness_produces_brighter_attack_centroid() {
        let rate = sample_rate();
        let fft_size = 2_048_usize;

        let soft = modal_plate(ModalPlateSpec {
            hardness: 0.05,
            bloom: 0.20,
            ..base_spec()
        })
        .unwrap();
        let hard = modal_plate(ModalPlateSpec {
            hardness: 0.95,
            bloom: 0.20,
            ..base_spec()
        })
        .unwrap();

        let soft_centroid = spectral_centroid_window_hz(&soft, rate, 0, fft_size);
        let hard_centroid = spectral_centroid_window_hz(&hard, rate, 0, fft_size);

        assert!(
            hard_centroid > soft_centroid * 2.0,
            "expected hard-mallet attack centroid ({hard_centroid:.1} Hz) >> soft ({soft_centroid:.1} Hz)"
        );
    }

    #[test]
    fn higher_damping_reduces_late_energy() {
        let fs = sample_rate().get() as f64;
        let low_damp = modal_plate(ModalPlateSpec {
            damping: 0.05,
            bloom: 0.0,
            ..base_spec()
        })
        .unwrap();
        let high_damp = modal_plate(ModalPlateSpec {
            damping: 0.95,
            bloom: 0.0,
            ..base_spec()
        })
        .unwrap();

        let late_start = (0.40 * fs) as usize;
        let low_late = rms_slice(&low_damp.channel(0).unwrap()[late_start..]);
        let high_late = rms_slice(&high_damp.channel(0).unwrap()[late_start..]);

        assert!(
            low_late > high_late * 1.8 && high_late > 0.0,
            "expected low-damping late RMS ({low_late:.5}) > high-damping ({high_late:.5})"
        );
    }

    #[test]
    fn supports_max_128_modes_and_rejects_invalid_parameters() {
        let spec = base_spec();
        assert!(
            modal_plate(ModalPlateSpec {
                mode_count: MAX_MODAL_PLATE_MODES,
                ..spec
            })
            .is_ok()
        );

        let empty = modal_plate(ModalPlateSpec {
            frames: FrameCount::new(0),
            ..spec
        })
        .unwrap();
        assert_eq!(empty.frame_count(), 0);

        for bad_freq in [-10.0, 0.0, 24_000.0, f64::NAN, f64::INFINITY] {
            assert_eq!(
                modal_plate(ModalPlateSpec {
                    base_frequency_hz: bad_freq,
                    ..spec
                }),
                Err(ModalPlateError::InvalidFrequency)
            );
        }
        for bad_modes in [0, MAX_MODAL_PLATE_MODES + 1] {
            assert_eq!(
                modal_plate(ModalPlateSpec {
                    mode_count: bad_modes,
                    ..spec
                }),
                Err(ModalPlateError::InvalidModeCount)
            );
        }
        for bad_decay in [-0.5, 0.0, f64::NAN, f64::INFINITY] {
            assert_eq!(
                modal_plate(ModalPlateSpec {
                    decay_seconds: bad_decay,
                    ..spec
                }),
                Err(ModalPlateError::InvalidDecay)
            );
        }
        for bad_damping in [-0.1, 1.1, f64::NAN] {
            assert_eq!(
                modal_plate(ModalPlateSpec {
                    damping: bad_damping,
                    ..spec
                }),
                Err(ModalPlateError::InvalidDamping)
            );
        }
        for bad_hardness in [-0.1, 1.1, f64::NAN] {
            assert_eq!(
                modal_plate(ModalPlateSpec {
                    hardness: bad_hardness,
                    ..spec
                }),
                Err(ModalPlateError::InvalidHardness)
            );
        }
        for bad_bloom in [-0.1, 1.1, f64::NAN] {
            assert_eq!(
                modal_plate(ModalPlateSpec {
                    bloom: bad_bloom,
                    ..spec
                }),
                Err(ModalPlateError::InvalidBloom)
            );
        }
    }

    #[test]
    fn graph_node_classification_caching_and_key_uniqueness_work_for_modal_plate() {
        let spec = ModalPlateSpec {
            frames: FrameCount::new(4_096),
            ..base_spec()
        };

        let mut bad_graph = AudioGraph::default();
        assert_eq!(
            bad_graph.add_node(1, AudioOp::ModalPlate(spec), 1, 1),
            Err(GraphError::InvalidPort)
        );

        let mut graph = AudioGraph::default();
        graph.add_node(1, AudioOp::ModalPlate(spec), 0, 1).unwrap();
        assert_eq!(
            graph.intrinsic_reproducibility(1),
            Ok(Reproducibility::Pure)
        );

        let mut cache = MemoryRenderCache::default();
        let first = graph
            .render_cached((1, 0), spec.sample_rate, "dev", &mut cache)
            .unwrap();
        let second = graph
            .render_cached((1, 0), spec.sample_rate, "dev", &mut cache)
            .unwrap();
        assert_eq!(first, second);
        assert_eq!(cache.stats().hits, 1);
        assert_eq!(cache.stats().renders, 1);

        let mut distinct = vec![
            spec,
            ModalPlateSpec {
                base_frequency_hz: 210.0,
                ..spec
            },
            ModalPlateSpec {
                mode_count: 32,
                ..spec
            },
            ModalPlateSpec {
                decay_seconds: 1.5,
                ..spec
            },
            ModalPlateSpec {
                damping: 0.7,
                ..spec
            },
            ModalPlateSpec {
                hardness: 0.2,
                ..spec
            },
            ModalPlateSpec { bloom: 0.9, ..spec },
            ModalPlateSpec { seed: 7, ..spec },
        ];
        let mut rendered = Vec::new();
        for variant in distinct.drain(..) {
            let mut g = AudioGraph::default();
            g.add_node(1, AudioOp::ModalPlate(variant), 0, 1).unwrap();
            let mut c = MemoryRenderCache::default();
            rendered.push(
                g.render_cached((1, 0), variant.sample_rate, "dev", &mut c)
                    .unwrap(),
            );
        }
        for i in 0..rendered.len() {
            for j in (i + 1)..rendered.len() {
                assert_ne!(rendered[i], rendered[j], "variants {i} vs {j} must differ");
            }
        }
    }
}
