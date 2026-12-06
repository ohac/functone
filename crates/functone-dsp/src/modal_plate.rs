//! Physical-modeling circular metal plate synthesizer (`Exciter -> Clustered
//! Modal Plate Resonators -> Non-Monotonic Band Damping -> Nonlinear Bloom`).
//!
//! Designed as a single self-contained `Pure` `AudioOp` source informed by
//! acoustic cymbal measurements:
//! - Mode frequencies form dense, deterministically scattered clusters around
//!   plate center ratios (`cluster_width_hz`, `seed`) so closely spaced partials
//!   beat and produce natural bronze shimmer rather than a uniform ladder.
//! - Spectral band shaping emphasizes the main plate body (`peak_frequency_hz`,
//!   typically ~`5 kHz`) while attenuating `< 1 kHz` rumble via `low_cut_db`.
//! - Exponential damping is frequency-non-monotonic: lowest across the
//!   `2–5 kHz` bronze plate sweet spot and faster toward upper frequencies
//!   (`5–10 kHz` and `10–20 kHz`).
//! - Nonlinear cascade `bloom` delays high-frequency opening across a
//!   parameterized `bloom_seconds` time constant (`~0.3 s` for crash cymbals).

use crate::{BiquadKind, BiquadSpec, ControlSignal, biquad, white_noise};
use functone_core::{AudioBuffer, FrameCount, FramePosition, PositionedAudio, Sample, SampleRate};

/// Maximum number of vibrational modes supported by [`ModalPlateSpec`].
pub const MAX_MODAL_PLATE_MODES: usize = 128;

/// Normalized resonant center ratios `f_center / base_frequency_hz` across a
/// circular bronze cymbal plate, ordered from the fundamental bending mode
/// through upper shimmer clusters (producing dense pairs around ~`11.5x` and
/// ~`13.8x`—near `3.7 kHz` and `4.4 kHz` for a `320 Hz` crash plate—plus
/// wider high-frequency bronze bands).
const PLATE_CLUSTER_CENTER_RATIOS: [f64; 17] = [
    1.00, 1.59, 2.34, 3.22, 4.35, 5.65, 7.15, 8.95, 11.55, 13.75, 16.40, 19.60, 23.40, 28.00,
    34.50, 42.50, 52.00,
];

/// Relative cluster-density weights biasing high `mode_count` renders toward
/// the shimmering `2–12 kHz` bronze clusters (`indices 5..=14`) where beats are
/// densest, while still seeding every valid low and top cluster cleanly.
const CLUSTER_WEIGHT_SCHEDULE: [usize; 28] = [
    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 7, 8, 9, 10, 11, 8, 9, 10, 12, 13, 14,
];

/// Parameters for a clustered circular metal plate physical-modeling synth.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ModalPlateSpec {
    /// Fundamental circular-plate cluster frequency in Hz. Must be finite and in
    /// `(0, sample_rate / 2)`.
    pub base_frequency_hz: f64,
    /// Number of clustered vibrational modes to synthesize, in `1..=128`.
    /// Modes whose frequency reaches or exceeds Nyquist (`sample_rate / 2`) are
    /// silently omitted rather than failing validation.
    pub mode_count: usize,
    /// Peak frequency of the modal band-shaping gain curve in Hz (typically
    /// around `5_000.0` Hz for bronze crash cymbals). Must be finite and `> 0.0`.
    pub peak_frequency_hz: f64,
    /// Low-frequency modal gain suppression in dB evaluated at `peak_frequency_hz / 5.0`
    /// (`1.0 kHz` when `peak_frequency_hz = 5_000.0` Hz). Must be finite and
    /// `>= 0.0` (`>= 15.0` dB suppresses `<= 1 kHz` rumble to a few percent).
    pub low_cut_db: f64,
    /// Total frequency spread width in Hz around each cluster center within
    /// which individual modes are deterministically scattered from `seed`.
    /// Must be finite and `>= 0.0`.
    pub cluster_width_hz: f64,
    /// Reference `T60` decay time in seconds (time for amplitude to drop by
    /// `60 dB`, i.e., `3 * T20`) at the slowest **`2–5 kHz`** mid-plate decay
    /// band. Must be finite and `> 0.0`.
    pub decay_seconds: f64,
    /// Non-monotonic frequency-dependent damping amount in `[0.0, 1.0]`:
    /// - `0.0`: uniform decay (`T60 = decay_seconds`) across upper modes.
    /// - Toward `1.0`: **`2–5 kHz` remains the slowest-decaying sweet spot**,
    ///   while upper bands (`5–10 kHz` and especially `10–20 kHz`) and sub-`2 kHz`
    ///   fundamental sway attenuate progressively faster (matching empirical
    ///   cymbal `T20` curves around `2.0 s` @ `2–5 kHz`, `1.5 s` @ `5–10 kHz`,
    ///   and `1.0 s` @ `10–20 kHz`).
    pub damping: f64,
    /// Additional low-band decay acceleration in `[0.0, 1.0]` for modes below
    /// `peak_frequency_hz`.
    /// - `0.0`: disabled — preserves the exact `non_monotonic_damping_multiplier`
    ///   decay curve bit-for-bit.
    /// - Toward `1.0`: modes progressively below `peak_frequency_hz` receive
    ///   increasingly shorter `T60` decay times so low/mid partials clear out
    ///   earlier after attack without dragging down upper bronze shimmer in
    ///   mid sustain (`0.25–0.45 s`).
    pub low_damping: f64,
    /// Stick / mallet contact hardness in `[0.0, 1.0]`, controlling both the
    /// exciter burst brightness and high-frequency mode excitation coupling.
    pub hardness: f64,
    /// Nonlinear cascade bloom depth in `[0.0, 1.0]`. At `0.0`, all modes
    /// attack simultaneously at frame 0; higher values delay upper-frequency
    /// modes so shimmer swells open after impact.
    pub bloom: f64,
    /// Characteristic bloom opening time in seconds (the time by which the
    /// high-frequency cascade has largely completed, typically `~0.30 s` for
    /// crash cymbals). Must be finite and `> 0.0`.
    pub bloom_seconds: f64,
    /// Explicit SplitMix64 seed for exciter noise, intra-cluster frequency
    /// scatter, and modal amplitude asymmetries.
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
    InvalidPeakFrequency,
    InvalidLowCut,
    InvalidClusterWidth,
    InvalidDecay,
    InvalidDamping,
    InvalidLowDamping,
    InvalidHardness,
    InvalidBloom,
    InvalidBloomTime,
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

/// Computes the band-shaping spectral magnitude gain centered at `peak_hz`:
/// suppresses modes below `peak_hz / 5.0` by at least `low_cut_db` dB and
/// gently rolls off ultra-high frequencies according to `hardness`.
fn band_shape_gain(freq_hz: f64, peak_hz: f64, low_cut_db: f64, hardness: f64) -> f64 {
    if freq_hz <= peak_hz {
        let oct_below = (peak_hz / freq_hz.max(1.0)).log2().max(0.0);
        let ref_oct = 5.0_f64.log2(); // 5_000 Hz -> 1_000 Hz = 2.3219 octaves
        let norm_oct = oct_below / ref_oct;
        let atten_db = low_cut_db * norm_oct.powf(1.35);
        10.0_f64.powf(-atten_db / 20.0)
    } else {
        let oct_above = (freq_hz / peak_hz).log2();
        let hf_slope_db_per_oct = 4.2 + 7.5 * (1.0 - hardness);
        let atten_db = hf_slope_db_per_oct * oct_above;
        10.0_f64.powf(-atten_db / 20.0)
    }
}

/// Non-monotonic frequency-dependent damping multiplier relative to `2–5 kHz`:
/// - `2_000..=5_000 Hz`: `1.0` (slowest decay band, `T60 = decay_seconds`)
/// - `> 5_000 Hz`: scales up smoothly with `damping` so `5–10 kHz` and
///   `10–20 kHz` decay faster
/// - `< 2_000 Hz`: increases moderately with `damping` for sub-mid attenuation
fn non_monotonic_damping_multiplier(freq_hz: f64, damping: f64) -> f64 {
    if damping == 0.0 {
        return 1.0;
    }
    if freq_hz > 5_000.0 {
        let oct_above = (freq_hz / 5_000.0).log2();
        1.0 + damping * (0.70 * oct_above + 0.65 * oct_above * oct_above)
    } else if freq_hz < 2_000.0 {
        let oct_below = (2_000.0 / freq_hz.max(1.0)).log2();
        1.0 + damping * 0.28 * oct_below
    } else {
        1.0
    }
}

/// Low-band decay acceleration below `peak_frequency_hz`:
/// returns `1.0` when `low_damping == 0.0` or `freq_hz >= peak_hz` so
/// `low_damping = 0.0` reproduces prior damping behavior identically.
fn low_band_damping_multiplier(freq_hz: f64, peak_hz: f64, low_damping: f64) -> f64 {
    if low_damping == 0.0 || freq_hz >= peak_hz {
        return 1.0;
    }
    let oct_below = (peak_hz / freq_hz.max(1.0)).log2().max(0.0);
    1.0 + low_damping * 2.20 * oct_below.powf(2.4)
}

fn build_exciter_burst(spec: ModalPlateSpec, frames: usize) -> Result<Vec<f64>, ModalPlateError> {
    let rate = spec.sample_rate.get() as f64;
    let nyquist = rate / 2.0;

    // Short stick/mallet contact window (~16 ms max).
    let burst_len = ((0.016 * rate).round().max(1.0) as usize).min(frames);
    let burst_frames = FrameCount::new(burst_len as u64);

    // Contact pulse width narrows exponentially with stick hardness (2.0 ms -> 60 us).
    let sigma = 0.0020 * 0.030_f64.powf(spec.hardness);
    let center = (3.0 * sigma).min(0.4 * burst_len as f64 / rate);
    let area_norm = (core::f64::consts::TAU.sqrt() * sigma * rate).max(1.0);

    // Generate deterministic seeded white noise and tilt it with hardness-controlled filtering.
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
    let lp_noise = biquad(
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

    // When hardness is high and peak_frequency_hz sits high, trim sub-peak exciter rumble.
    let hp_cutoff = ((spec.peak_frequency_hz * 0.25) * spec.hardness).clamp(35.0, nyquist * 0.45);
    let hp_ctrl = ControlSignal::constant(hp_cutoff).map_err(|_| ModalPlateError::NonFinite)?;
    let shaped_noise = biquad(
        &lp_noise,
        &hp_ctrl,
        &q_ctrl,
        &g_ctrl,
        &s_ctrl,
        BiquadSpec {
            kind: BiquadKind::HighPass,
            sample_rate: spec.sample_rate,
        },
    )
    .map_err(|_| ModalPlateError::NonFinite)?;

    let shaped_ch = shaped_noise
        .buffer()
        .channel(0)
        .ok_or(ModalPlateError::Allocation)?;

    let noise_decay = 420.0 + 460.0 * spec.hardness;
    let noise_weight = 0.06 + 0.12 * spec.hardness;
    let pulse_weight = 0.08 + 0.14 * spec.hardness;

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

/// Generates clustered mode frequencies up to `0.96 * nyquist`.
///
/// When `spec.cluster_width_hz > 0.0`, widens and skews intra-cluster scatter
/// asymmetrically around [`PLATE_CLUSTER_CENTER_RATIOS`], randomizes extra-mode
/// cluster selection past the initial pass, and guards against near-duplicate
/// spacings so beating intervals never settle into periodic repetition.
fn generate_mode_frequencies(spec: ModalPlateSpec, nyquist: f64, rng: &mut u64) -> Vec<f64> {
    let max_freq = nyquist * 0.96;
    let mut freqs = Vec::with_capacity(spec.mode_count);

    for m in 0..spec.mode_count {
        let cluster_idx = CLUSTER_WEIGHT_SCHEDULE[m % CLUSTER_WEIGHT_SCHEDULE.len()];
        let center_ratio = PLATE_CLUSTER_CENTER_RATIOS[cluster_idx];
        let center_hz = spec.base_frequency_hz * center_ratio;

        let mut freq_hz = if spec.cluster_width_hz == 0.0 {
            center_hz
        } else {
            let u1 = next_unit_f64(rng);
            let u2 = next_unit_f64(rng);
            let u3 = next_unit_f64(rng);
            let intra_jitter = (u1 - 0.5) * 1.45 * spec.cluster_width_hz
                + (u2 * u2 - u3 * u3) * 0.75 * spec.cluster_width_hz;
            (center_hz + intra_jitter).max(20.0)
        };

        if spec.cluster_width_hz > 0.0 {
            let mut attempts = 0_usize;
            while attempts < 4 && freqs.iter().any(|&f: &f64| (f - freq_hz).abs() < 1.5) {
                let nudge = (next_unit_f64(rng) - 0.5) * 0.8 * spec.cluster_width_hz.max(8.0);
                freq_hz = (freq_hz + nudge).max(20.0);
                attempts += 1;
            }
        }

        if freq_hz >= max_freq || !freq_hz.is_finite() {
            continue;
        }
        freqs.push(freq_hz);
    }

    freqs
}

/// Generates one mono clustered circular-plate physical-modeling buffer.
///
/// The exciter (impulse + deterministic noise shaped by `hardness`) and all
/// internal modal resonators remain self-contained in this single operation.
/// Floating-point trigonometry, deterministic cluster generation, and
/// non-monotonic exponential damping classify this operation as `Pure`. Each
/// output sample is quantized once to signed Q4.28 using ties-to-even rounding
/// and saturation.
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
    if !spec.peak_frequency_hz.is_finite() || spec.peak_frequency_hz <= 0.0 {
        return Err(ModalPlateError::InvalidPeakFrequency);
    }
    if !spec.low_cut_db.is_finite() || spec.low_cut_db < 0.0 {
        return Err(ModalPlateError::InvalidLowCut);
    }
    if !spec.cluster_width_hz.is_finite() || spec.cluster_width_hz < 0.0 {
        return Err(ModalPlateError::InvalidClusterWidth);
    }
    if !spec.decay_seconds.is_finite() || spec.decay_seconds <= 0.0 {
        return Err(ModalPlateError::InvalidDecay);
    }
    if !spec.damping.is_finite() || !(0.0..=1.0).contains(&spec.damping) {
        return Err(ModalPlateError::InvalidDamping);
    }
    if !spec.low_damping.is_finite() || !(0.0..=1.0).contains(&spec.low_damping) {
        return Err(ModalPlateError::InvalidLowDamping);
    }
    if !spec.hardness.is_finite() || !(0.0..=1.0).contains(&spec.hardness) {
        return Err(ModalPlateError::InvalidHardness);
    }
    if !spec.bloom.is_finite() || !(0.0..=1.0).contains(&spec.bloom) {
        return Err(ModalPlateError::InvalidBloom);
    }
    if !spec.bloom_seconds.is_finite() || spec.bloom_seconds <= 0.0 {
        return Err(ModalPlateError::InvalidBloomTime);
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

    // Sweet-spot 2–5 kHz attenuation rate alpha_sweet = ln(1000) / decay_seconds.
    let alpha_sweet = 1000.0_f64.ln() / spec.decay_seconds;
    let hardness_cutoff = 650.0 * 26.0_f64.powf(spec.hardness);
    let mut rng = spec.seed ^ 0x517C_C1B7_2722_0A95;
    let mut freq_rng = spec.seed ^ 0xA2F1_9B33_447D_11C9;
    let mode_freqs = generate_mode_frequencies(spec, nyquist, &mut freq_rng);

    let mut modes = Vec::with_capacity(mode_freqs.len());
    let mut energy_sum = 0.0_f64;

    for freq_hz in mode_freqs {
        // Non-monotonic frequency-dependent damping plus optional low-band decay acceleration.
        let alpha_m = alpha_sweet
            * non_monotonic_damping_multiplier(freq_hz, spec.damping)
            * low_band_damping_multiplier(freq_hz, spec.peak_frequency_hz, spec.low_damping);
        let decay_step = (-alpha_m / rate).exp();

        // Band-shaping gain curve peaking at `peak_frequency_hz` + hardness excitation tilt.
        let band_gain = band_shape_gain(
            freq_hz,
            spec.peak_frequency_hz,
            spec.low_cut_db,
            spec.hardness,
        );
        let r_hard = freq_hz / hardness_cutoff;
        let exc_coupling = (1.0 + 0.35 * r_hard * r_hard).sqrt().recip()
            * (-0.45 * (1.0 - spec.hardness) * r_hard).exp();
        let mode_jitter = 0.72 + 0.56 * next_unit_f64(&mut rng);
        let raw_weight = band_gain * exc_coupling * mode_jitter;

        // Nonlinear bloom: upper modes open on time constant `tau_max = bloom * (bloom_seconds / 2.3)`
        // so `(1 - exp(-t / tau))^2` reaches ~90% completion near `bloom_seconds` (~0.30 s).
        // Low modes below `peak_frequency_hz * 0.50` open immediately at impact.
        let bloom_frac =
            ((freq_hz / (spec.peak_frequency_hz * 0.50)).ln() / 1.65_f64).clamp(0.0, 1.0);
        let (use_bloom, rise_step) = if spec.bloom > 0.0 && bloom_frac > 0.0 {
            let tau_max = spec.bloom * (spec.bloom_seconds / core::f64::consts::LN_10);
            let tau_rise = (tau_max * (0.04 + 0.96 * bloom_frac.powf(1.25))).max(0.000_5);
            (true, (-1.0 / (tau_rise * rate)).exp())
        } else {
            (false, 0.0)
        };

        energy_sum += raw_weight * raw_weight;

        let omega = core::f64::consts::TAU * freq_hz / rate;
        modes.push(PlateMode {
            cos_step: omega.cos(),
            sin_step: omega.sin(),
            decay_step,
            rise_step,
            use_bloom,
            gain: raw_weight,
        });
    }

    let norm_scale = if energy_sum > 0.0 {
        0.58 * amp_scale / energy_sum.sqrt()
    } else {
        0.0
    };
    let exc_gain = 0.60 * amp_scale;

    let mut out = vec![0.0_f64; frames];
    for (n, &e_val) in exciter.iter().enumerate() {
        out[n] += exc_gain * e_val;
    }

    for mode in modes {
        let mode_amp = mode.gain * norm_scale;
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
    use crate::{AudioGraph, AudioOp, GraphError, MemoryRenderCache, Reproducibility, biquad};

    fn sample_rate() -> SampleRate {
        SampleRate::new(48_000).expect("non-zero sample rate")
    }

    fn base_spec() -> ModalPlateSpec {
        ModalPlateSpec {
            base_frequency_hz: 320.0,
            mode_count: 64,
            peak_frequency_hz: 5_000.0,
            low_cut_db: 18.0,
            cluster_width_hz: 160.0,
            decay_seconds: 5.5,
            damping: 0.72,
            low_damping: 0.0,
            hardness: 0.75,
            bloom: 0.75,
            bloom_seconds: 0.30,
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

    fn band_energy_ratio(
        buf: &AudioBuffer,
        rate: SampleRate,
        start: usize,
        fft_size: usize,
        low_hz: f64,
        high_hz: f64,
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
        let mut band = 0.0_f64;
        let mut total = 0.0_f64;
        for (bin, &mag) in spec.magnitudes.iter().enumerate().skip(1) {
            let hz = bin as f64 * bin_hz;
            let e = mag * mag;
            total += e;
            if hz >= low_hz && hz <= high_hz {
                band += e;
            }
        }
        assert!(total > 0.0);
        band / total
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
        let fft_size = 2_048_usize; // ~42.7 ms window inside 0..0.05 s
        let mid_fft_size = 8_192_usize; // ~170.7 ms window inside 0.25..0.45 s

        let bloom_high = modal_plate(ModalPlateSpec {
            bloom: 0.85,
            bloom_seconds: 0.30,
            damping: 0.60,
            hardness: 0.80,
            mode_count: 96,
            ..base_spec()
        })
        .unwrap();

        let early_hi = spectral_centroid_window_hz(&bloom_high, rate, 0, fft_size);
        let mid_hi =
            spectral_centroid_window_hz(&bloom_high, rate, (0.26 * fs) as usize, mid_fft_size);

        let bloom_zero = modal_plate(ModalPlateSpec {
            bloom: 0.0,
            damping: 0.72,
            hardness: 0.80,
            mode_count: 96,
            ..base_spec()
        })
        .unwrap();

        let early_zero = spectral_centroid_window_hz(&bloom_zero, rate, 0, fft_size);
        let mid_zero =
            spectral_centroid_window_hz(&bloom_zero, rate, (0.26 * fs) as usize, mid_fft_size);

        assert!(
            mid_hi > early_hi * 1.15,
            "expected high-bloom mid centroid ({mid_hi:.1} Hz) > attack centroid ({early_hi:.1} Hz)"
        );
        assert!(
            mid_zero <= early_zero * 1.03,
            "expected zero-bloom mid centroid ({mid_zero:.1} Hz) not to rise above attack ({early_zero:.1} Hz)"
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
    fn higher_damping_reduces_late_energy_and_mid_band_decays_slowest() {
        let rate = sample_rate();
        let fs = rate.get() as f64;
        let low_damp = modal_plate(ModalPlateSpec {
            decay_seconds: 1.5,
            damping: 0.05,
            bloom: 0.0,
            ..base_spec()
        })
        .unwrap();
        let high_damp = modal_plate(ModalPlateSpec {
            decay_seconds: 1.5,
            damping: 0.95,
            bloom: 0.0,
            ..base_spec()
        })
        .unwrap();

        let late_start = (0.40 * fs) as usize;
        let low_late = rms_slice(&low_damp.channel(0).unwrap()[late_start..]);
        let high_late = rms_slice(&high_damp.channel(0).unwrap()[late_start..]);

        assert!(
            low_late > high_late && high_late > 0.0,
            "expected low-damping late RMS ({low_late:.5}) > high-damping ({high_late:.5})"
        );

        let high_band_rms = |buf: &AudioBuffer| -> f64 {
            let pos = PositionedAudio::new(FramePosition::new(0), buf.clone()).unwrap();
            let q = ControlSignal::constant(core::f64::consts::FRAC_1_SQRT_2).unwrap();
            let g = ControlSignal::constant(0.0).unwrap();
            let s = ControlSignal::constant(1.0).unwrap();
            let f_hp = ControlSignal::constant(9_000.0).unwrap();
            let hp = biquad(
                &pos,
                &f_hp,
                &q,
                &g,
                &s,
                BiquadSpec {
                    kind: BiquadKind::HighPass,
                    sample_rate: rate,
                },
            )
            .unwrap();
            rms_slice(&hp.buffer().channel(0).unwrap()[late_start..])
        };
        let low_damp_hf = high_band_rms(&low_damp);
        let high_damp_hf = high_band_rms(&high_damp);
        assert!(
            low_damp_hf > high_damp_hf * 1.5 && high_damp_hf > 0.0,
            "expected low-damping >9kHz late RMS ({low_damp_hf:.5}) >> high-damping ({high_damp_hf:.5})"
        );

        // Verify non-monotonic damping: 2–5 kHz decays slower than 10–20 kHz.
        let long_buf = modal_plate(ModalPlateSpec {
            frames: FrameCount::new(72_000), // 1.5 s
            mode_count: 96,
            bloom: 0.0,
            damping: 0.80,
            ..base_spec()
        })
        .unwrap();
        let band_retention = |low_hz: f64, high_hz: f64| -> f64 {
            let pos = PositionedAudio::new(FramePosition::new(0), long_buf.clone()).unwrap();
            let q = ControlSignal::constant(core::f64::consts::FRAC_1_SQRT_2).unwrap();
            let g = ControlSignal::constant(0.0).unwrap();
            let s = ControlSignal::constant(1.0).unwrap();
            let f_hp = ControlSignal::constant(low_hz).unwrap();
            let hp1 = biquad(
                &pos,
                &f_hp,
                &q,
                &g,
                &s,
                BiquadSpec {
                    kind: BiquadKind::HighPass,
                    sample_rate: rate,
                },
            )
            .unwrap();
            let hp = biquad(
                &hp1,
                &f_hp,
                &q,
                &g,
                &s,
                BiquadSpec {
                    kind: BiquadKind::HighPass,
                    sample_rate: rate,
                },
            )
            .unwrap();
            let f_lp = ControlSignal::constant(high_hz).unwrap();
            let bp1 = biquad(
                &hp,
                &f_lp,
                &q,
                &g,
                &s,
                BiquadSpec {
                    kind: BiquadKind::LowPass,
                    sample_rate: rate,
                },
            )
            .unwrap();
            let bp = biquad(
                &bp1,
                &f_lp,
                &q,
                &g,
                &s,
                BiquadSpec {
                    kind: BiquadKind::LowPass,
                    sample_rate: rate,
                },
            )
            .unwrap();
            let ch = bp.buffer().channel(0).unwrap();
            let early = rms_slice(&ch[(0.05 * fs) as usize..(0.25 * fs) as usize]);
            let late = rms_slice(&ch[(0.70 * fs) as usize..(1.30 * fs) as usize]);
            assert!(early > 0.0);
            late / early
        };

        let ret_2_5 = band_retention(2_000.0, 5_000.0);
        let ret_10_20 = band_retention(10_000.0, 18_500.0);
        assert!(
            ret_2_5 > ret_10_20 * 1.4,
            "expected 2-5 kHz retention ({ret_2_5:.4}) > 10-20 kHz ({ret_10_20:.4})"
        );
    }

    #[test]
    fn band_shaping_suppresses_low_modes_and_emphasizes_4_to_8_khz() {
        let rate = sample_rate();
        let fs = rate.get() as f64;
        let buf = modal_plate(ModalPlateSpec {
            mode_count: 96,
            bloom: 0.40,
            ..base_spec()
        })
        .unwrap();

        let low_frac = band_energy_ratio(&buf, rate, (0.05 * fs) as usize, 4_096, 20.0, 1_000.0);
        let mid_hi_frac =
            band_energy_ratio(&buf, rate, (0.05 * fs) as usize, 4_096, 4_000.0, 8_000.0);

        assert!(
            low_frac < 0.06 && mid_hi_frac > 0.25 && mid_hi_frac > low_frac * 5.0,
            "expected <=1 kHz energy ({low_frac:.4}) << 4-8 kHz energy ({mid_hi_frac:.4})"
        );
    }

    #[test]
    fn mode_spacing_distribution_is_irregular_and_non_equidistant() {
        let nyquist = sample_rate().get() as f64 / 2.0;

        for (width_hz, mode_count) in [(160.0_f64, 96_usize), (18.0_f64, 32_usize)] {
            let spec = ModalPlateSpec {
                mode_count,
                cluster_width_hz: width_hz,
                ..base_spec()
            };
            let mut rng = spec.seed ^ 0x517C_C1B7_2722_0A95;
            let mut freqs = generate_mode_frequencies(spec, nyquist, &mut rng);
            freqs.sort_by(f64::total_cmp);
            assert!(freqs.len() >= 16);

            let diffs: Vec<f64> = freqs.windows(2).map(|w| w[1] - w[0]).collect();
            let mean = diffs.iter().sum::<f64>() / diffs.len() as f64;
            let var = diffs
                .iter()
                .map(|&d| {
                    let delta = d - mean;
                    delta * delta
                })
                .sum::<f64>()
                / diffs.len() as f64;
            let cv = var.sqrt() / mean;
            let min_gap = diffs.iter().copied().fold(f64::INFINITY, f64::min);
            let max_gap = diffs.iter().copied().fold(0.0_f64, f64::max);

            assert!(
                cv > 0.65 && max_gap / min_gap.max(1e-6) > 8.0,
                "expected irregular mode spacing for width={width_hz}: cv={cv:.3}, min={min_gap:.2}, max={max_gap:.2}"
            );
        }
    }

    #[test]
    fn low_damping_zero_matches_baseline_and_positive_clears_low_modes() {
        let rate = sample_rate();
        let fs = rate.get() as f64;
        for f in [120.0, 500.0, 1_500.0, 3_200.0, 5_000.0, 12_000.0] {
            assert_eq!(low_band_damping_multiplier(f, 5_000.0, 0.0), 1.0);
        }

        let spec_zero = ModalPlateSpec {
            mode_count: 96,
            low_cut_db: 6.0,
            decay_seconds: 3.5,
            bloom: 0.0,
            low_damping: 0.0,
            ..base_spec()
        };
        let baseline_a = modal_plate(spec_zero).unwrap();
        let baseline_b = modal_plate(ModalPlateSpec {
            low_damping: 0.0,
            ..spec_zero
        })
        .unwrap();
        assert_eq!(baseline_a, baseline_b);

        let accelerated = modal_plate(ModalPlateSpec {
            low_damping: 0.85,
            ..spec_zero
        })
        .unwrap();

        let mid_start = (0.25 * fs) as usize;
        let low_ratio_base = band_energy_ratio(&baseline_a, rate, mid_start, 8_192, 20.0, 2_000.0);
        let low_ratio_accel =
            band_energy_ratio(&accelerated, rate, mid_start, 8_192, 20.0, 2_000.0);
        assert!(
            low_ratio_accel < low_ratio_base * 0.45,
            "expected low_damping=0.85 mid <=2kHz ratio ({low_ratio_accel:.4}) << baseline ({low_ratio_base:.4})"
        );

        let c_base = spectral_centroid_window_hz(&baseline_a, rate, mid_start, 8_192);
        let c_accel = spectral_centroid_window_hz(&accelerated, rate, mid_start, 8_192);
        assert!(
            c_accel > c_base * 1.15,
            "expected low_damping=0.85 mid centroid ({c_accel:.1} Hz) > baseline ({c_base:.1} Hz)"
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
        for bad_peak in [-100.0, 0.0, f64::NAN, f64::INFINITY] {
            assert_eq!(
                modal_plate(ModalPlateSpec {
                    peak_frequency_hz: bad_peak,
                    ..spec
                }),
                Err(ModalPlateError::InvalidPeakFrequency)
            );
        }
        for bad_low_cut in [-1.0, f64::NAN, f64::INFINITY] {
            assert_eq!(
                modal_plate(ModalPlateSpec {
                    low_cut_db: bad_low_cut,
                    ..spec
                }),
                Err(ModalPlateError::InvalidLowCut)
            );
        }
        for bad_width in [-10.0, f64::NAN, f64::INFINITY] {
            assert_eq!(
                modal_plate(ModalPlateSpec {
                    cluster_width_hz: bad_width,
                    ..spec
                }),
                Err(ModalPlateError::InvalidClusterWidth)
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
            assert_eq!(
                modal_plate(ModalPlateSpec {
                    low_damping: bad_damping,
                    ..spec
                }),
                Err(ModalPlateError::InvalidLowDamping)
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
        for bad_bloom_time in [-0.1, 0.0, f64::NAN, f64::INFINITY] {
            assert_eq!(
                modal_plate(ModalPlateSpec {
                    bloom_seconds: bad_bloom_time,
                    ..spec
                }),
                Err(ModalPlateError::InvalidBloomTime)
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
                base_frequency_hz: 260.0,
                ..spec
            },
            ModalPlateSpec {
                mode_count: 32,
                ..spec
            },
            ModalPlateSpec {
                peak_frequency_hz: 3_500.0,
                ..spec
            },
            ModalPlateSpec {
                low_cut_db: 6.0,
                ..spec
            },
            ModalPlateSpec {
                cluster_width_hz: 40.0,
                ..spec
            },
            ModalPlateSpec {
                decay_seconds: 2.0,
                ..spec
            },
            ModalPlateSpec {
                damping: 0.2,
                ..spec
            },
            ModalPlateSpec {
                low_damping: 0.75,
                ..spec
            },
            ModalPlateSpec {
                hardness: 0.2,
                ..spec
            },
            ModalPlateSpec { bloom: 0.0, ..spec },
            ModalPlateSpec {
                bloom_seconds: 0.10,
                ..spec
            },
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
