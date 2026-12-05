//! Band-limited time-enveloped residual noise layer measurement and
//! deterministic resynthesis.
//!
//! Captures residual energy left unexplained by Matching Pursuit atomic
//! decomposition (such as breath, bow friction, or unvoiced noise) as a compact
//! bank of logarithmically spaced RBJ [`BiquadKind::BandPass`] bands with
//! sampled RMS time envelopes, matching the filter-bank layout of
//! `functone-dsp`'s `Vocoder`.
//!
//! # Bandpass RMS calibration
//!
//! For uniform `[-1.0, 1.0)` white noise (`variance = 1 / 3`) passed through an
//! RBJ constant-0-dB-peak `BiquadKind::BandPass` filter with
//! `alpha = sin(2π * center_hz / sample_rate) / (2 * q)`:
//! 1. The exact discrete-time squared H2 norm is
//!    `‖H‖_2^2 = alpha / (1 + alpha)`. During [`render_noise_layer`], each band's
//!    bandpass-filtered SplitMix64 noise is normalized by its exact stationary
//!    RMS `sqrt(alpha / (3 * (1 + alpha)))`, so multiplying by `rms_envelope`
//!    produces that exact target band RMS (`gen / target ≈ 1.0`).
//! 2. When [`measure_noise_layer`] analyzes band-limited noise (whose power
//!    spectral density is shaped by `|H(e^{jω})|^2`) through the identical
//!    bandpass filter `H`, the cascaded magnitude-squared response `|H|^4`
//!    narrows the noise-equivalent bandwidth by the exact discrete-time ratio
//!    `‖H‖_4^4 / ‖H‖_2^2 = (1 + 2 * alpha) / (2 * (1 + alpha))`.
//!    Without compensation, the measured band RMS is attenuated by
//!    `sqrt((1 + 2 * alpha) / (2 * (1 + alpha)))` (ranging from `≈ 0.708` at
//!    small `alpha` up to `≈ 0.77+` at high `center_hz` / low `q`).
//!    [`measure_noise_layer`] therefore divides each band's measured bandpass
//!    RMS by `sqrt((1 + 2 * alpha) / (2 * (1 + alpha)))`, making the
//!    `render_noise_layer -> measure_noise_layer -> render_noise_layer`
//!    round-trip unity-gain across `(center_hz, q)` while leaving
//!    [`render_noise_layer`]'s target-RMS definition exact.

use crate::atom::{PlacedAtom, RenderError, render_atoms};
use crate::matching_pursuit::MatchingPursuitResult;
use functone_core::{AudioBuffer, FrameCount, FramePosition, PositionedAudio, Sample, SampleRate};
use functone_dsp::{BiquadKind, BiquadSpec, ControlSignal, DynamicsError, biquad, white_noise};

/// One bandpass filter definition and its sampled RMS time envelope.
#[derive(Clone, Debug, PartialEq)]
pub struct NoiseBandEnvelope {
    /// Bandpass center frequency in Hz (`0 < center_hz < sample_rate / 2`).
    pub center_hz: f64,
    /// Bandpass quality factor `Q` (`> 0.0`).
    pub q: f64,
    /// Sampled RMS envelope knots at frame positions `0, hop_frames, 2 * hop_frames, ...`.
    /// All values are finite and non-negative.
    pub rms_envelope: Vec<f64>,
}

/// Parametric specification for a residual multi-band seeded noise layer.
#[derive(Clone, Debug, PartialEq)]
pub struct NoiseLayerSpec {
    /// Total signal length in frames.
    pub frames: FrameCount,
    /// Frame spacing between consecutive envelope knots (`>= 1`).
    pub hop_frames: u64,
    /// Band definitions and time-varying RMS envelopes.
    pub bands: Vec<NoiseBandEnvelope>,
    /// Root SplitMix64 PRNG seed; per-band seeds are deterministically derived from it.
    pub seed: u64,
    /// Explicit sample rate.
    pub sample_rate: SampleRate,
}

/// Configuration for [`measure_noise_layer`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NoiseMeasureConfig {
    /// Number of logarithmically spaced bandpass bands (`>= 1`).
    pub bands: usize,
    /// Lowest band center frequency in Hz (`0 < lowest_hz <= highest_hz < sample_rate / 2`;
    /// strictly `<` when `bands > 1`).
    pub lowest_hz: f64,
    /// Highest band center frequency in Hz (`< sample_rate / 2`).
    pub highest_hz: f64,
    /// Bandpass quality factor `Q` (`> 0.0`).
    pub q: f64,
    /// Envelope sampling hop in frames (`>= 1`).
    pub hop_frames: u64,
    /// Root SplitMix64 PRNG seed stored in the measured [`NoiseLayerSpec`].
    pub seed: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NoiseLayerError {
    UnsupportedChannelCount,
    ShapeMismatch,
    SampleRateMismatch,
    InvalidBands,
    InvalidFrequencyRange,
    InvalidQ,
    InvalidHopFrames,
    InvalidEnvelope,
    Biquad(DynamicsError),
    Render(RenderError),
    NonFinite,
    Allocation,
}

impl core::fmt::Display for NoiseLayerError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for NoiseLayerError {}

fn next_splitmix64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut word = *state;
    word = (word ^ (word >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    word = (word ^ (word >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    word ^= word >> 31;
    word
}

fn band_center_frequency(bands: usize, lowest_hz: f64, highest_hz: f64, band_index: usize) -> f64 {
    if bands == 1 {
        (lowest_hz * highest_hz).sqrt()
    } else {
        let ratio = highest_hz / lowest_hz;
        let t = band_index as f64 / (bands - 1) as f64;
        lowest_hz * ratio.powf(t)
    }
}

/// Exact stationary RMS of unit uniform `[-1.0, 1.0)` white noise after RBJ
/// constant-0-dB-peak `BiquadKind::BandPass` filtering.
fn bandpass_unit_noise_rms(center_hz: f64, q: f64, rate: f64) -> Result<f64, NoiseLayerError> {
    let w0 = core::f64::consts::TAU * center_hz / rate;
    let alpha = w0.sin() / (2.0 * q);
    if !alpha.is_finite() || alpha <= 0.0 {
        return Err(NoiseLayerError::InvalidFrequencyRange);
    }
    let h2_sq = alpha / (1.0 + alpha);
    let rms = (h2_sq / 3.0).sqrt();
    if !rms.is_finite() || rms <= 0.0 {
        return Err(NoiseLayerError::NonFinite);
    }
    Ok(rms)
}

/// Exact discrete-time RMS attenuation factor `sqrt(‖H‖_4^4 / ‖H‖_2^2)` when
/// band-limited noise (PSD ∝ `|H|^2`) is passed through the identical RBJ
/// constant-0-dB-peak `BiquadKind::BandPass` filter `H` during analysis.
fn bandpass_cascade_rms_gain(center_hz: f64, q: f64, rate: f64) -> Result<f64, NoiseLayerError> {
    let w0 = core::f64::consts::TAU * center_hz / rate;
    let alpha = w0.sin() / (2.0 * q);
    if !alpha.is_finite() || alpha <= 0.0 {
        return Err(NoiseLayerError::InvalidFrequencyRange);
    }
    let ratio = (1.0 + 2.0 * alpha) / (2.0 * (1.0 + alpha));
    let gain = ratio.sqrt();
    if !gain.is_finite() || gain <= 0.0 {
        return Err(NoiseLayerError::NonFinite);
    }
    Ok(gain)
}

/// Linearly interpolates an envelope knot array sampled every `hop` frames.
fn interp_envelope(knots: &[f64], frame: usize, hop: usize) -> f64 {
    if knots.is_empty() {
        return 0.0;
    }
    let idx = frame / hop;
    if idx + 1 >= knots.len() {
        knots[knots.len() - 1]
    } else {
        let frac = (frame % hop) as f64 / hop as f64;
        knots[idx] + (knots[idx + 1] - knots[idx]) * frac
    }
}

/// Measures a multi-band RMS envelope [`NoiseLayerSpec`] from a mono `residual`
/// signal using logarithmically spaced RBJ `BiquadKind::BandPass` filters.
pub fn measure_noise_layer(
    residual: &AudioBuffer,
    sample_rate: SampleRate,
    config: &NoiseMeasureConfig,
) -> Result<NoiseLayerSpec, NoiseLayerError> {
    if residual.channel_count() != 1 {
        return Err(NoiseLayerError::UnsupportedChannelCount);
    }
    let rate = sample_rate.get() as f64;
    let nyquist = rate / 2.0;

    if config.bands == 0 {
        return Err(NoiseLayerError::InvalidBands);
    }
    let range_ok = if config.bands == 1 {
        config.lowest_hz.is_finite()
            && config.highest_hz.is_finite()
            && config.lowest_hz > 0.0
            && config.lowest_hz <= config.highest_hz
            && config.highest_hz < nyquist
    } else {
        config.lowest_hz.is_finite()
            && config.highest_hz.is_finite()
            && config.lowest_hz > 0.0
            && config.lowest_hz < config.highest_hz
            && config.highest_hz < nyquist
    };
    if !range_ok {
        return Err(NoiseLayerError::InvalidFrequencyRange);
    }
    if !config.q.is_finite() || config.q <= 0.0 {
        return Err(NoiseLayerError::InvalidQ);
    }
    if config.hop_frames == 0 {
        return Err(NoiseLayerError::InvalidHopFrames);
    }
    let hop = usize::try_from(config.hop_frames).map_err(|_| NoiseLayerError::InvalidHopFrames)?;

    let total_frames = residual.frame_count();
    if total_frames == 0 {
        let mut bands = Vec::new();
        bands
            .try_reserve_exact(config.bands)
            .map_err(|_| NoiseLayerError::Allocation)?;
        for band_index in 0..config.bands {
            bands.push(NoiseBandEnvelope {
                center_hz: band_center_frequency(
                    config.bands,
                    config.lowest_hz,
                    config.highest_hz,
                    band_index,
                ),
                q: config.q,
                rms_envelope: Vec::new(),
            });
        }
        return Ok(NoiseLayerSpec {
            frames: FrameCount::new(0),
            hop_frames: config.hop_frames,
            bands,
            seed: config.seed,
            sample_rate,
        });
    }

    let residual_pos = PositionedAudio::new(FramePosition::new(0), residual.clone())
        .ok_or(NoiseLayerError::Allocation)?;
    let q_ctrl = ControlSignal::constant(config.q).map_err(|_| NoiseLayerError::InvalidQ)?;
    let gain_ctrl = ControlSignal::constant(0.0).map_err(|_| NoiseLayerError::NonFinite)?;
    let slope_ctrl = ControlSignal::constant(1.0).map_err(|_| NoiseLayerError::NonFinite)?;
    let bp_spec = BiquadSpec {
        kind: BiquadKind::BandPass,
        sample_rate,
    };

    let knot_count = (total_frames - 1) / hop + 1;
    let half_hop = (hop / 2).max(1);

    let mut bands = Vec::new();
    bands
        .try_reserve_exact(config.bands)
        .map_err(|_| NoiseLayerError::Allocation)?;

    for band_index in 0..config.bands {
        let center_hz = band_center_frequency(
            config.bands,
            config.lowest_hz,
            config.highest_hz,
            band_index,
        );
        let freq_ctrl = ControlSignal::constant(center_hz)
            .map_err(|_| NoiseLayerError::InvalidFrequencyRange)?;
        let filtered = biquad(
            &residual_pos,
            &freq_ctrl,
            &q_ctrl,
            &gain_ctrl,
            &slope_ctrl,
            bp_spec,
        )
        .map_err(NoiseLayerError::Biquad)?;
        let band_ch = filtered
            .buffer()
            .channel(0)
            .ok_or(NoiseLayerError::Allocation)?;

        let cascade_gain = bandpass_cascade_rms_gain(center_hz, config.q, rate)?;
        let inv_cascade_gain = 1.0 / cascade_gain;

        let mut rms_envelope = Vec::new();
        rms_envelope
            .try_reserve_exact(knot_count)
            .map_err(|_| NoiseLayerError::Allocation)?;

        for knot in 0..knot_count {
            let center = knot * hop;
            let win_start = center.saturating_sub(half_hop);
            let win_end = center.saturating_add(half_hop).min(total_frames);
            let win_len = win_end.saturating_sub(win_start).max(1);
            let mut sum_sq = 0.0_f64;
            for &s in &band_ch[win_start..win_end] {
                let v = s.to_f64();
                sum_sq += v * v;
            }
            let rms = (sum_sq / win_len as f64).sqrt() * inv_cascade_gain;
            if !rms.is_finite() {
                return Err(NoiseLayerError::NonFinite);
            }
            rms_envelope.push(rms);
        }

        bands.push(NoiseBandEnvelope {
            center_hz,
            q: config.q,
            rms_envelope,
        });
    }

    Ok(NoiseLayerSpec {
        frames: FrameCount::new(total_frames as u64),
        hop_frames: config.hop_frames,
        bands,
        seed: config.seed,
        sample_rate,
    })
}

/// Deterministically resynthesizes a mono audio buffer from a [`NoiseLayerSpec`].
///
/// For each band, derives a distinct SplitMix64 seed from `(spec.seed, band_index)`,
/// filters unit-scaled white noise through RBJ `BiquadKind::BandPass`,
/// normalizes it to unit stationary RMS, applies the linearly interpolated
/// envelope, sums all bands, and quantizes once to signed Q4.28.
pub fn render_noise_layer(spec: &NoiseLayerSpec) -> Result<AudioBuffer, NoiseLayerError> {
    let rate = spec.sample_rate.get() as f64;
    let nyquist = rate / 2.0;

    if spec.hop_frames == 0 {
        return Err(NoiseLayerError::InvalidHopFrames);
    }
    let hop = usize::try_from(spec.hop_frames).map_err(|_| NoiseLayerError::InvalidHopFrames)?;
    let total_frames =
        usize::try_from(spec.frames.get()).map_err(|_| NoiseLayerError::Allocation)?;

    for band in &spec.bands {
        if !band.center_hz.is_finite() || band.center_hz <= 0.0 || band.center_hz >= nyquist {
            return Err(NoiseLayerError::InvalidFrequencyRange);
        }
        if !band.q.is_finite() || band.q <= 0.0 {
            return Err(NoiseLayerError::InvalidQ);
        }
        if total_frames > 0 && band.rms_envelope.is_empty() {
            return Err(NoiseLayerError::InvalidEnvelope);
        }
        if band.rms_envelope.iter().any(|&v| !v.is_finite() || v < 0.0) {
            return Err(NoiseLayerError::InvalidEnvelope);
        }
    }

    if total_frames == 0 || spec.bands.is_empty() {
        return AudioBuffer::silence(1, total_frames).map_err(|_| NoiseLayerError::Allocation);
    }

    let gain_ctrl = ControlSignal::constant(0.0).map_err(|_| NoiseLayerError::NonFinite)?;
    let slope_ctrl = ControlSignal::constant(1.0).map_err(|_| NoiseLayerError::NonFinite)?;
    let bp_spec = BiquadSpec {
        kind: BiquadKind::BandPass,
        sample_rate: spec.sample_rate,
    };

    let mut accum = Vec::new();
    accum
        .try_reserve_exact(total_frames)
        .map_err(|_| NoiseLayerError::Allocation)?;
    accum.resize(total_frames, 0.0_f64);

    for (band_index, band) in spec.bands.iter().enumerate() {
        // Fast-path skip for strictly silent bands while preserving per-band seed independence.
        if band.rms_envelope.iter().all(|&v| v == 0.0) {
            continue;
        }

        let mut seed_state = spec
            .seed
            .wrapping_add((band_index as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let band_seed = next_splitmix64(&mut seed_state);

        let raw_noise =
            white_noise(band_seed, spec.frames).map_err(|_| NoiseLayerError::Allocation)?;
        let raw_ch = raw_noise.channel(0).ok_or(NoiseLayerError::Allocation)?;
        let mut unit_ch = Vec::new();
        unit_ch
            .try_reserve_exact(total_frames)
            .map_err(|_| NoiseLayerError::Allocation)?;
        for &s in raw_ch {
            // Raw i32 noise spans [-8.0, 8.0) in Q4.28; arithmetic shift >> 3 scales to [-1.0, 1.0).
            unit_ch.push(Sample::from_raw(s.raw() >> 3));
        }
        let unit_buf =
            AudioBuffer::from_channels(vec![unit_ch]).map_err(|_| NoiseLayerError::Allocation)?;
        let unit_pos = PositionedAudio::new(FramePosition::new(0), unit_buf)
            .ok_or(NoiseLayerError::Allocation)?;

        let freq_ctrl = ControlSignal::constant(band.center_hz)
            .map_err(|_| NoiseLayerError::InvalidFrequencyRange)?;
        let q_ctrl = ControlSignal::constant(band.q).map_err(|_| NoiseLayerError::InvalidQ)?;
        let filtered = biquad(
            &unit_pos,
            &freq_ctrl,
            &q_ctrl,
            &gain_ctrl,
            &slope_ctrl,
            bp_spec,
        )
        .map_err(NoiseLayerError::Biquad)?;
        let filtered_ch = filtered
            .buffer()
            .channel(0)
            .ok_or(NoiseLayerError::Allocation)?;

        let norm_rms = bandpass_unit_noise_rms(band.center_hz, band.q, rate)?;
        let inv_rms = 1.0 / norm_rms;

        for (n, (&sample, dst)) in filtered_ch.iter().zip(accum.iter_mut()).enumerate() {
            let env = interp_envelope(&band.rms_envelope, n, hop);
            let term = sample.to_f64() * inv_rms * env;
            if !term.is_finite() {
                return Err(NoiseLayerError::NonFinite);
            }
            *dst += term;
        }
    }

    let mut out_ch = Vec::new();
    out_ch
        .try_reserve_exact(total_frames)
        .map_err(|_| NoiseLayerError::Allocation)?;
    for value in accum {
        if !value.is_finite() {
            return Err(NoiseLayerError::NonFinite);
        }
        let sample = Sample::from_f64(value).ok_or(NoiseLayerError::NonFinite)?;
        out_ch.push(sample);
    }

    AudioBuffer::from_channels(vec![out_ch]).map_err(|_| NoiseLayerError::Allocation)
}

/// Computes the exact mono residual `input - render_atoms(atoms)` in Q4.28.
pub fn compute_residual(
    input: &AudioBuffer,
    atoms: &[PlacedAtom],
    sample_rate: SampleRate,
) -> Result<AudioBuffer, NoiseLayerError> {
    if input.channel_count() != 1 {
        return Err(NoiseLayerError::UnsupportedChannelCount);
    }
    let total_frames = input.frame_count();
    let rendered = render_atoms(atoms, FrameCount::new(total_frames as u64), sample_rate)
        .map_err(NoiseLayerError::Render)?;
    let in_ch = input.channel(0).ok_or(NoiseLayerError::Allocation)?;
    let ren_ch = rendered.channel(0).ok_or(NoiseLayerError::Allocation)?;

    let mut diff_ch = Vec::new();
    diff_ch
        .try_reserve_exact(total_frames)
        .map_err(|_| NoiseLayerError::Allocation)?;
    for (&x, &y) in in_ch.iter().zip(ren_ch) {
        let diff = (x.raw() as i64 - y.raw() as i64).clamp(i32::MIN as i64, i32::MAX as i64) as i32;
        diff_ch.push(Sample::from_raw(diff));
    }
    AudioBuffer::from_channels(vec![diff_ch]).map_err(|_| NoiseLayerError::Allocation)
}

/// Measures the residual noise layer directly from the original mono `input`
/// and a [`MatchingPursuitResult`].
pub fn measure_mp_noise_layer(
    input: &AudioBuffer,
    mp_result: &MatchingPursuitResult,
    sample_rate: SampleRate,
    config: &NoiseMeasureConfig,
) -> Result<NoiseLayerSpec, NoiseLayerError> {
    let residual = compute_residual(input, &mp_result.atoms, sample_rate)?;
    measure_noise_layer(&residual, sample_rate, config)
}

/// Resynthesizes placed atoms and a residual [`NoiseLayerSpec`] and sums them
/// into one mono [`AudioBuffer`].
pub fn render_atoms_and_noise(
    atoms: &[PlacedAtom],
    noise: &NoiseLayerSpec,
) -> Result<AudioBuffer, NoiseLayerError> {
    let atomic_buf =
        render_atoms(atoms, noise.frames, noise.sample_rate).map_err(NoiseLayerError::Render)?;
    let noise_buf = render_noise_layer(noise)?;

    let total_frames = atomic_buf.frame_count();
    let a_ch = atomic_buf.channel(0).ok_or(NoiseLayerError::Allocation)?;
    let n_ch = noise_buf.channel(0).ok_or(NoiseLayerError::Allocation)?;

    let mut sum_ch = Vec::new();
    sum_ch
        .try_reserve_exact(total_frames)
        .map_err(|_| NoiseLayerError::Allocation)?;
    for (&a, &n) in a_ch.iter().zip(n_ch) {
        let sum = (a.raw() as i64 + n.raw() as i64).clamp(i32::MIN as i64, i32::MAX as i64) as i32;
        sum_ch.push(Sample::from_raw(sum));
    }
    AudioBuffer::from_channels(vec![sum_ch]).map_err(|_| NoiseLayerError::Allocation)
}

/// Computes reconstruction SNR in dB (`10 * log10(∑ ref^2 / ∑ (ref - recon)^2)`)
/// between two mono buffers of identical length.
///
/// Returns `Ok(None)` when `reference` has zero energy (empty or silent), and
/// `Ok(Some(f64::INFINITY))` when `reconstructed` matches `reference` bit-for-bit.
pub fn signal_snr_db(
    reference: &AudioBuffer,
    reconstructed: &AudioBuffer,
) -> Result<Option<f64>, NoiseLayerError> {
    if reference.channel_count() != 1 || reconstructed.channel_count() != 1 {
        return Err(NoiseLayerError::UnsupportedChannelCount);
    }
    if reference.frame_count() != reconstructed.frame_count() {
        return Err(NoiseLayerError::ShapeMismatch);
    }
    let a = reference.channel(0).ok_or(NoiseLayerError::Allocation)?;
    let b = reconstructed
        .channel(0)
        .ok_or(NoiseLayerError::Allocation)?;

    let mut sig_energy = 0.0_f64;
    let mut err_energy = 0.0_f64;
    for (&x, &y) in a.iter().zip(b) {
        let xf = x.to_f64();
        let diff = xf - y.to_f64();
        sig_energy += xf * xf;
        err_energy += diff * diff;
    }
    if sig_energy == 0.0 {
        return Ok(None);
    }
    if err_energy == 0.0 {
        return Ok(Some(f64::INFINITY));
    }
    Ok(Some(10.0 * (sig_energy / err_energy).log10()))
}
