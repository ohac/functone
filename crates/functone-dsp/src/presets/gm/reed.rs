//! General MIDI Series 9: Reed family (Programs 65–72).
//!
//! Woodwind reed timbres organized by acoustic bore geometry (Fletcher &
//! Rossing; Meyer):
//! - **Conical single-reed (Saxophones, 65–68)**: full integer harmonic series
//!   with progressively lower bore formants and darker rolloff from Soprano to
//!   Baritone.
//! - **Conical double-reed (Oboe, English Horn, Bassoon, 69–71)**: rich
//!   harmonics shaped by strong fixed reed/bore formants.
//! - **Stopped cylindrical single-reed (Clarinet, 72)**: quarter-wave pipe
//!   favoring odd harmonics (`1, 3, 5, 7...`) while strongly suppressing even
//!   harmonics.
//!
//! All sustained reed presets apply click-free attack and release fades,
//! gentle woodwind vibrato, and subtle breath noise.

use super::{
    GmPresetError, attack_sustain_release_envelope, mix_mono, sample_from_f64,
    silence_if_empty_or_zero, validate_note,
};
use crate::{
    BiquadKind, BiquadSpec, ControlSignal, NoiseBandSpec, ResonatorBankSpec, ResonatorMode,
    VibratoAtomSpec, WaveshaperKind, WaveshaperSpec, biquad, control_gain, noise_band,
    resonator_bank, vibrato_atom, waveshaper,
};
use functone_core::{AudioBuffer, FrameCount, FramePosition, PositionedAudio, SampleRate};

#[derive(Clone, Copy)]
struct ReedSourceSpec {
    vibrato_rate_hz: f64,
    vibrato_depth: f64,
    attack_seconds: f64,
    release_seconds: f64,
    target_peak: f64,
    breath_center_hz: f64,
    breath_q: f64,
    breath_amplitude: f64,
    breath_seed: u64,
}

/// Renders a sustained woodwind reed harmonic stack using phase-locked
/// [`vibrato_atom`] partials plus optional thin breath [`noise_band`], wrapped
/// in a click-free ASR envelope.
fn render_reed_source(
    frequency_hz: f64,
    velocity: f64,
    partial_weights: &[(usize, f64)],
    spec: ReedSourceSpec,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    let nyquist = sample_rate.get() as f64 / 2.0;
    let vib_depth = spec
        .vibrato_depth
        .min(((nyquist / frequency_hz) - 1.0) * 0.4)
        .max(0.0);

    let active: Vec<(f64, f64)> = partial_weights
        .iter()
        .filter_map(|&(k, w)| {
            let hz = k as f64 * frequency_hz;
            if w > 0.0 && hz * (1.0 + vib_depth) < nyquist {
                Some((hz, w))
            } else {
                None
            }
        })
        .collect();
    let weight_sum: f64 = active.iter().map(|&(_, w)| w).sum();
    if weight_sum <= 0.0 {
        return Err(GmPresetError::InvalidFrequency);
    }

    let mut layers = Vec::with_capacity(active.len() + 1);
    for (hz, w) in active {
        let partial = vibrato_atom(VibratoAtomSpec {
            frequency_hz: hz,
            damping_rate_per_second: 0.0,
            vibrato_rate_hz: spec.vibrato_rate_hz,
            vibrato_depth: vib_depth,
            vibrato_phase_cycles: 0.0,
            amplitude: sample_from_f64(spec.target_peak * velocity * (w / weight_sum))?,
            phase_cycles: 0.0,
            frames,
            sample_rate,
        })
        .map_err(|_| GmPresetError::DspFailure)?;
        layers.push((partial, 1.0));
    }

    if spec.breath_amplitude > 0.0 {
        let breath = noise_band(NoiseBandSpec {
            center_frequency_hz: spec.breath_center_hz.min(nyquist * 0.75),
            q: spec.breath_q,
            damping_rate_per_second: 0.0,
            seed: spec.breath_seed,
            amplitude: sample_from_f64(spec.breath_amplitude * velocity)?,
            frames,
            sample_rate,
        })
        .map_err(|_| GmPresetError::DspFailure)?;
        layers.push((breath, 1.0));
    }

    let combined = mix_mono(&layers)?;
    let env = attack_sustain_release_envelope(
        frames,
        sample_rate,
        spec.attack_seconds,
        1.15,
        spec.release_seconds,
    )?;
    control_gain(&combined, FramePosition::new(0), &env).map_err(|_| GmPresetError::DspFailure)
}

fn apply_biquad(
    buffer: &AudioBuffer,
    kind: BiquadKind,
    frequency_hz: f64,
    q_value: f64,
    gain_db_value: f64,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    let nyquist = sample_rate.get() as f64 / 2.0;
    let clamped_hz = frequency_hz.min(nyquist * 0.75);
    let positioned = PositionedAudio::new(FramePosition::new(0), buffer.clone())
        .ok_or(GmPresetError::Allocation)?;
    let freq = ControlSignal::constant(clamped_hz).map_err(|_| GmPresetError::DspFailure)?;
    let q = ControlSignal::constant(q_value).map_err(|_| GmPresetError::DspFailure)?;
    let gain_db = ControlSignal::constant(gain_db_value).map_err(|_| GmPresetError::DspFailure)?;
    let slope = ControlSignal::constant(1.0).map_err(|_| GmPresetError::DspFailure)?;
    let filtered = biquad(
        &positioned,
        &freq,
        &q,
        &gain_db,
        &slope,
        BiquadSpec { kind, sample_rate },
    )
    .map_err(|_| GmPresetError::DspFailure)?;
    Ok(filtered.buffer().clone())
}

fn blend_formants(
    dry: &AudioBuffer,
    formants: &[(f64, f64, f64)], // (frequency_hz, damping_rate_per_second, amplitude)
    wet_mix: f64,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    let nyquist = sample_rate.get() as f64 / 2.0;
    let modes: Vec<ResonatorMode> = formants
        .iter()
        .filter(|&&(hz, _, _)| hz > 0.0 && hz < nyquist)
        .map(
            |&(frequency_hz, damping_rate_per_second, amplitude)| ResonatorMode {
                frequency_hz,
                damping_rate_per_second,
                amplitude,
            },
        )
        .collect();
    if modes.is_empty() {
        return Ok(dry.clone());
    }
    let res = resonator_bank(dry, &ResonatorBankSpec { modes, sample_rate })
        .map_err(|_| GmPresetError::DspFailure)?;
    mix_mono(&[(dry.clone(), 1.0 - wet_mix), (res, wet_mix)])
}

/// Helper building an all-harmonic conical-bore saxophone partial table.
fn sax_partials(
    count: usize,
    rolloff: f64,
    fundamental_boost: f64,
    second_boost: f64,
) -> Vec<(usize, f64)> {
    (1..=count)
        .map(|k| {
            let mut w = 1.0 / (k as f64).powf(rolloff);
            if k == 1 {
                w *= fundamental_boost;
            } else if k == 2 {
                w *= second_boost;
            }
            (k, w)
        })
        .collect()
}

/// GM Program 65: **Soprano Sax**.
///
/// # Target instrument characteristics
/// Straight conical single-reed saxophone in Bb: full all-harmonic spectrum
/// with bright, agile soprano projection, moderate singing vibrato, and light
/// airy breathiness.
///
/// # Synthesis rationale
/// - **Conical bore all-harmonic source** ([`vibrato_atom`]): `14` harmonics
///   (`rolloff = 0.90`), moderate vibrato (`5.4 Hz`, `depth = 0.0065` ≈
///   `±11 cents`), thin breath (`3.2 kHz`, `0.022 * velocity`, `seed = 1065`),
///   `35 ms` attack / `28 ms` release.
/// - **Bright sax formant**: `+5.5 dB` [`biquad`] `Peaking` at `1.6 kHz`
///   (`Q = 1.8`) and open `6.5 kHz` low-pass.
pub fn gm_065_soprano_sax(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    let partials = sax_partials(14, 0.90, 1.0, 1.0);
    const SPEC: ReedSourceSpec = ReedSourceSpec {
        vibrato_rate_hz: 5.4,
        vibrato_depth: 0.006_5,
        attack_seconds: 0.035,
        release_seconds: 0.028,
        target_peak: 0.60,
        breath_center_hz: 3_200.0,
        breath_q: 1.4,
        breath_amplitude: 0.022,
        breath_seed: 1_065,
    };
    let raw = render_reed_source(frequency_hz, velocity, &partials, SPEC, frames, sample_rate)?;
    let shaped = apply_biquad(&raw, BiquadKind::Peaking, 1_600.0, 1.8, 5.5, sample_rate)?;
    apply_biquad(
        &shaped,
        BiquadKind::LowPass,
        6_500.0,
        core::f64::consts::FRAC_1_SQRT_2,
        0.0,
        sample_rate,
    )
}

/// GM Program 66: **Alto Sax**.
///
/// # Target instrument characteristics
/// Eb conical saxophone: warmer and rounder than [`gm_065_soprano_sax`] with
/// a lower midrange singing formant (`~1050 Hz`), expressive vibrato, and
/// light breath texture.
///
/// # Synthesis rationale
/// Uses `12` all-harmonic partials with warmer `rolloff = 1.25` (vs Soprano's
/// `0.90`), `5.0 Hz` vibrato (`depth = 0.0060`), thin breath (`2.5 kHz`,
/// `0.028 * velocity`, `seed = 1066`), `+5.0 dB` formant peaking at `1050 Hz`,
/// and `4.2 kHz` low-pass (`45 ms` / `32 ms` ASR).
pub fn gm_066_alto_sax(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    let partials = sax_partials(12, 1.25, 1.05, 1.05);
    const SPEC: ReedSourceSpec = ReedSourceSpec {
        vibrato_rate_hz: 5.0,
        vibrato_depth: 0.006_0,
        attack_seconds: 0.045,
        release_seconds: 0.032,
        target_peak: 0.62,
        breath_center_hz: 2_500.0,
        breath_q: 1.4,
        breath_amplitude: 0.028,
        breath_seed: 1_066,
    };
    let raw = render_reed_source(frequency_hz, velocity, &partials, SPEC, frames, sample_rate)?;
    let shaped = apply_biquad(&raw, BiquadKind::Peaking, 1_050.0, 1.7, 5.0, sample_rate)?;
    apply_biquad(
        &shaped,
        BiquadKind::LowPass,
        4_200.0,
        core::f64::consts::FRAC_1_SQRT_2,
        0.0,
        sample_rate,
    )
}

/// GM Program 67: **Tenor Sax**.
///
/// # Target instrument characteristics
/// Bb tenor saxophone: darker, huskier, and breathier than
/// [`gm_066_alto_sax`] with a lower warm formant (`~720 Hz`) and noticeable
/// jazz-tenor breath airflow.
///
/// # Synthesis rationale
/// Uses `10` all-harmonic partials (`rolloff = 1.65`, fundamental boost `1.12`),
/// relaxed `4.7 Hz` vibrato (`depth = 0.0055`), elevated breath component
/// (`1.6 kHz`, `Q = 1.2`, `0.042 * velocity`, `seed = 1067`), `+4.5 dB`
/// formant peaking at `720 Hz`, and `2.6 kHz` low-pass (`55 ms` / `35 ms` ASR).
pub fn gm_067_tenor_sax(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    let partials = sax_partials(10, 1.65, 1.12, 1.08);
    const SPEC: ReedSourceSpec = ReedSourceSpec {
        vibrato_rate_hz: 4.7,
        vibrato_depth: 0.005_5,
        attack_seconds: 0.055,
        release_seconds: 0.035,
        target_peak: 0.64,
        // Richer smoky jazz-tenor breath airflow.
        breath_center_hz: 1_600.0,
        breath_q: 1.2,
        breath_amplitude: 0.042,
        breath_seed: 1_067,
    };
    let raw = render_reed_source(frequency_hz, velocity, &partials, SPEC, frames, sample_rate)?;
    let shaped = apply_biquad(&raw, BiquadKind::Peaking, 720.0, 1.6, 4.5, sample_rate)?;
    apply_biquad(
        &shaped,
        BiquadKind::LowPass,
        2_600.0,
        core::f64::consts::FRAC_1_SQRT_2,
        0.0,
        sample_rate,
    )
}

/// GM Program 68: **Baritone Sax**.
///
/// # Target instrument characteristics
/// Eb baritone saxophone: broad, dark, muscular low-register horn with thick
/// lower harmonics, deep bore resonance (`~420 Hz`), and deliberate onset.
///
/// # Synthesis rationale
/// Uses `8` all-harmonic partials with steep `rolloff = 2.15` and heavy lower
/// harmonic boost (`1.35`, `1.25`), gentle `4.2 Hz` vibrato (`depth = 0.0040`),
/// subtle low-mid breath (`1.1 kHz`, `0.026 * velocity`, `seed = 1068`),
/// `+4.5 dB` formant peaking at `420 Hz`, and `1.45 kHz` low-pass (`70 ms` /
/// `40 ms` ASR).
pub fn gm_068_baritone_sax(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    let partials = sax_partials(8, 2.15, 1.35, 1.25);
    const SPEC: ReedSourceSpec = ReedSourceSpec {
        vibrato_rate_hz: 4.2,
        vibrato_depth: 0.004_0,
        attack_seconds: 0.070,
        release_seconds: 0.040,
        target_peak: 0.66,
        breath_center_hz: 1_100.0,
        breath_q: 1.3,
        breath_amplitude: 0.026,
        breath_seed: 1_068,
    };
    let raw = render_reed_source(frequency_hz, velocity, &partials, SPEC, frames, sample_rate)?;
    let shaped = apply_biquad(&raw, BiquadKind::Peaking, 420.0, 1.5, 4.5, sample_rate)?;
    apply_biquad(
        &shaped,
        BiquadKind::LowPass,
        1_450.0,
        core::f64::consts::FRAC_1_SQRT_2,
        0.0,
        sample_rate,
    )
}

/// GM Program 69: **Oboe**.
///
/// # Target instrument characteristics
/// Narrow conical double-reed woodwind with a bright, penetrating, nasal
/// timbre driven by two strong fixed vocal-like formants and restrained
/// orchestral vibrato.
///
/// # Formant values & acoustic citation
/// Following Meyer (2009), *Acoustics and the Performance of Music*, Ch. 3,
/// and Fletcher & Rossing (1998), *The Physics of Musical Instruments*, the
/// oboe exhibits two prominent fixed formants:
/// - **Primary nasal formant**: `1100–1400 Hz` (centered here at `1250 Hz`),
/// - **Secondary penetrating reed formant**: `2700–3100 Hz` (centered here at
///   `2950 Hz`).
///
/// Fundamental energy is modestly weaker than the `1 kHz` formant peak.
///
/// # Synthesis rationale
/// Combines a rich `14`-partial source (`rolloff = 1.00`, subdued fundamental
/// `0.65`, restrained `5.2 Hz` / `0.0035` vibrato, faint `3.4 kHz` breath)
/// with dual [`biquad`] `Peaking` boosts (`+5.5 dB @ 1250 Hz`, `+5.0 dB @
/// 2950 Hz`) and a parallel 2-mode [`resonator_bank`] (`1250 Hz`, `2950 Hz`,
/// `38%` blend).
pub fn gm_069_oboe(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    let partials = sax_partials(14, 1.00, 0.65, 1.05);
    const SPEC: ReedSourceSpec = ReedSourceSpec {
        // Restrained classical oboe vibrato (~±6 cents).
        vibrato_rate_hz: 5.2,
        vibrato_depth: 0.003_5,
        attack_seconds: 0.040,
        release_seconds: 0.028,
        target_peak: 0.48,
        breath_center_hz: 3_400.0,
        breath_q: 1.5,
        breath_amplitude: 0.014,
        breath_seed: 1_069,
    };
    let raw = render_reed_source(frequency_hz, velocity, &partials, SPEC, frames, sample_rate)?;

    // Emphasize oboe's twin formants (~1250 Hz primary, ~2950 Hz secondary).
    let f1 = apply_biquad(&raw, BiquadKind::Peaking, 1_250.0, 2.4, 5.5, sample_rate)?;
    let f2 = apply_biquad(&f1, BiquadKind::Peaking, 2_950.0, 2.8, 5.0, sample_rate)?;
    blend_formants(
        &f2,
        &[(1_250.0, 420.0, 0.55), (2_950.0, 780.0, 0.42)],
        0.38,
        sample_rate,
    )
}

/// GM Program 70: **English Horn** (cor anglais).
///
/// # Target instrument characteristics
/// Alto double-reed oboe family instrument with a pear-shaped *liebesfuss*
/// bell that shifts the double-reed formants lower than [`gm_069_oboe`],
/// creating a darker, rounder, plaintive nasal tone.
///
/// # Formant shift & synthesis rationale
/// Following Meyer (2009), the English Horn's primary and secondary formants
/// sit lower than the oboe's (`~950 Hz` and `~1950 Hz` vs `1250 Hz` and
/// `2950 Hz`). Built from a darker `12`-partial source (`rolloff = 1.55`,
/// fuller fundamental `0.95`, `4.9 Hz` / `0.0040` vibrato), dual lowered
/// formants (`950 Hz` / `1950 Hz` via [`biquad`] + [`resonator_bank`]), and a
/// warm `2.8 kHz` low-pass (`55 ms` / `35 ms` ASR).
pub fn gm_070_english_horn(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    let partials = sax_partials(12, 1.55, 0.95, 1.10);
    const SPEC: ReedSourceSpec = ReedSourceSpec {
        vibrato_rate_hz: 4.9,
        vibrato_depth: 0.004_0,
        attack_seconds: 0.055,
        release_seconds: 0.035,
        target_peak: 0.54,
        breath_center_hz: 2_000.0,
        breath_q: 1.5,
        breath_amplitude: 0.015,
        breath_seed: 1_070,
    };
    let raw = render_reed_source(frequency_hz, velocity, &partials, SPEC, frames, sample_rate)?;

    // Lowered cor anglais formants (~950 Hz and ~1950 Hz) + pear-bell warmth rolloff.
    let f1 = apply_biquad(&raw, BiquadKind::Peaking, 950.0, 2.2, 5.0, sample_rate)?;
    let f2 = apply_biquad(&f1, BiquadKind::Peaking, 1_950.0, 2.5, 3.5, sample_rate)?;
    let resonated = blend_formants(
        &f2,
        &[(950.0, 360.0, 0.48), (1_950.0, 620.0, 0.30)],
        0.34,
        sample_rate,
    )?;
    apply_biquad(
        &resonated,
        BiquadKind::LowPass,
        2_800.0,
        core::f64::consts::FRAC_1_SQRT_2,
        0.0,
        sample_rate,
    )
}

/// GM Program 71: **Bassoon**.
///
/// # Target instrument characteristics
/// Folded conical bass double-reed woodwind: rich low-order harmonics
/// concentrated in a prominent `400–500 Hz` formant (Meyer 2009: `~440–500 Hz`
/// primary formant) with a woody, slightly buzzy wide-cane reed texture.
///
/// # Synthesis rationale
/// - **Low-harmonic source**: `10` partials (`rolloff = 1.45`, strong partials
///   1–2), restrained `4.5 Hz` / `0.0030` vibrato, faint `1.2 kHz` breath,
///   `60 ms` / `35 ms` ASR.
/// - **`460 Hz` bassoon formant**: `+6.5 dB` [`biquad`] `Peaking` (`Q = 2.2`),
///   a thin `460 Hz` [`resonator_bank`] blend (`22%`), and a warm `1.8 kHz`
///   low-pass.
/// - **Subtle reed buzz** ([`waveshaper`]): light `Tanh` (`drive = 1.6`,
///   `mix = 0.25`) adds gentle double-reed grit while keeping amplitude strictly
///   monotonic in `velocity`.
pub fn gm_071_bassoon(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    let partials = sax_partials(10, 1.45, 1.15, 1.15);
    const SPEC: ReedSourceSpec = ReedSourceSpec {
        vibrato_rate_hz: 4.5,
        vibrato_depth: 0.003_0,
        attack_seconds: 0.060,
        release_seconds: 0.035,
        target_peak: 0.56,
        breath_center_hz: 1_200.0,
        breath_q: 1.4,
        breath_amplitude: 0.016,
        breath_seed: 1_071,
    };
    let raw = render_reed_source(frequency_hz, velocity, &partials, SPEC, frames, sample_rate)?;

    // Principal bassoon formant at 460 Hz (400..500 Hz range).
    let peaked = apply_biquad(&raw, BiquadKind::Peaking, 460.0, 2.2, 6.5, sample_rate)?;
    let resonated = blend_formants(&peaked, &[(460.0, 240.0, 0.45)], 0.22, sample_rate)?;
    let warm = apply_biquad(
        &resonated,
        BiquadKind::LowPass,
        1_800.0,
        core::f64::consts::FRAC_1_SQRT_2,
        0.0,
        sample_rate,
    )?;

    // Thin double-reed buzz via mild odd-harmonic Tanh shaping.
    waveshaper(
        &warm,
        WaveshaperSpec {
            kind: WaveshaperKind::Tanh,
            drive: 1.6,
            mix: 0.25,
        },
    )
    .map_err(|_| GmPresetError::DspFailure)
}

/// GM Program 72: **Clarinet**.
///
/// # Target instrument characteristics
/// Stopped cylindrical single-reed woodwind (Bb soprano clarinet): acting
/// acoustically as a quarter-wave pipe closed at the reed end, the clarinet
/// strongly favors **odd harmonics (`1, 3, 5, 7, ...`)** while suppressing
/// even harmonics (`2, 4, 6, ...`), producing a dark, woody, liquid, hollow
/// clarity with minimal vibrato and faint breath noise.
///
/// # Synthesis rationale
/// - **Odd-dominated cylindrical-bore spectrum**: odd harmonics `1, 3, 5, 7,
///   9, 11` carry `[1.00, 0.58, 0.30, 0.14, 0.06, 0.025]` while even harmonics
///   `2, 4, 6, 8, 10` are attenuated to `[0.04, 0.025, 0.015, 0.008, 0.004]`.
/// - **Minimal vibrato & faint breath**: `4.8 Hz` / `depth = 0.0012` (`±2
///   cents`), thin breath (`2.2 kHz`, `0.012 * velocity`, `seed = 1072`),
///   `42 ms` / `30 ms` ASR, smoothed by a clear `2.8 kHz` low-pass.
pub fn gm_072_clarinet(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    // Stopped cylindrical pipe: odd harmonics strongly dominate over suppressed even harmonics.
    const CLARINET_PARTIALS: [(usize, f64); 11] = [
        (1, 1.00),
        (2, 0.04),
        (3, 0.58),
        (4, 0.025),
        (5, 0.30),
        (6, 0.015),
        (7, 0.14),
        (8, 0.008),
        (9, 0.06),
        (10, 0.004),
        (11, 0.025),
    ];
    const SPEC: ReedSourceSpec = ReedSourceSpec {
        // Minimal classical clarinet vibrato (~±2 cents).
        vibrato_rate_hz: 4.8,
        vibrato_depth: 0.001_2,
        attack_seconds: 0.042,
        release_seconds: 0.030,
        target_peak: 0.72,
        breath_center_hz: 2_200.0,
        breath_q: 1.6,
        breath_amplitude: 0.012,
        breath_seed: 1_072,
    };
    let raw = render_reed_source(
        frequency_hz,
        velocity,
        &CLARINET_PARTIALS,
        SPEC,
        frames,
        sample_rate,
    )?;
    apply_biquad(
        &raw,
        BiquadKind::LowPass,
        2_800.0,
        core::f64::consts::FRAC_1_SQRT_2,
        0.0,
        sample_rate,
    )
}

#[cfg(test)]
mod tests {
    use super::super::test_helpers::{sample_rate, spectral_centroid_hz};
    use super::*;
    use crate::analysis::{AnalysisWindow, spectrum};

    #[test]
    fn clarinet_even_harmonic_energy_is_much_smaller_than_odd_harmonic_energy() {
        let rate = sample_rate();
        let fft_size = 16_384_usize;
        let frames = FrameCount::new(fft_size as u64);
        let f0 = 261.625_565_300_598_6; // C4
        let bin_hz = rate.get() as f64 / fft_size as f64;

        let clarinet = gm_072_clarinet(f0, 0.8, frames, rate).unwrap();
        let spec = spectrum(
            &PositionedAudio::new(FramePosition::new(0), clarinet).unwrap(),
            rate,
            0,
            None,
            fft_size,
            AnalysisWindow::PeriodicHann,
        )
        .unwrap();

        let harmonic_energy = |n: usize| -> f64 {
            let center = n as f64 * f0;
            let lo = ((center - 15.0) / bin_hz).floor().max(0.0) as usize;
            let hi = ((center + 15.0) / bin_hz)
                .ceil()
                .min((spec.magnitudes.len() - 1) as f64) as usize;
            spec.magnitudes[lo..=hi].iter().map(|&m| m * m).sum()
        };

        let odd_energy: f64 = [1, 3, 5, 7, 9].into_iter().map(harmonic_energy).sum();
        let even_energy: f64 = [2, 4, 6, 8].into_iter().map(harmonic_energy).sum();

        assert!(
            even_energy < odd_energy * 0.05,
            "expected Clarinet even harmonic energy ({even_energy:.6}) << odd harmonic energy ({odd_energy:.6})"
        );
    }

    #[test]
    fn saxophone_spectral_centroids_decrease_from_soprano_to_baritone() {
        let rate = sample_rate();
        let fft_size = 16_384_usize;
        let frames = FrameCount::new(fft_size as u64);
        let f0 = 261.625_565_300_598_6; // C4 (same pitch across all four)

        let soprano = gm_065_soprano_sax(f0, 0.8, frames, rate).unwrap();
        let alto = gm_066_alto_sax(f0, 0.8, frames, rate).unwrap();
        let tenor = gm_067_tenor_sax(f0, 0.8, frames, rate).unwrap();
        let baritone = gm_068_baritone_sax(f0, 0.8, frames, rate).unwrap();

        let c_soprano = spectral_centroid_hz(&soprano, rate, fft_size);
        let c_alto = spectral_centroid_hz(&alto, rate, fft_size);
        let c_tenor = spectral_centroid_hz(&tenor, rate, fft_size);
        let c_baritone = spectral_centroid_hz(&baritone, rate, fft_size);

        assert!(
            c_soprano > c_alto && c_alto > c_tenor && c_tenor > c_baritone,
            "expected Soprano ({c_soprano:.1} Hz) > Alto ({c_alto:.1} Hz) > Tenor ({c_tenor:.1} Hz) > Baritone ({c_baritone:.1} Hz)"
        );
    }

    #[test]
    fn oboe_has_higher_spectral_centroid_than_english_horn() {
        let rate = sample_rate();
        let fft_size = 16_384_usize;
        let frames = FrameCount::new(fft_size as u64);
        let f0 = 261.625_565_300_598_6; // C4

        let oboe = gm_069_oboe(f0, 0.8, frames, rate).unwrap();
        let english_horn = gm_070_english_horn(f0, 0.8, frames, rate).unwrap();

        let c_oboe = spectral_centroid_hz(&oboe, rate, fft_size);
        let c_horn = spectral_centroid_hz(&english_horn, rate, fft_size);

        assert!(
            c_oboe > c_horn,
            "expected Oboe centroid ({c_oboe:.1} Hz) > English Horn ({c_horn:.1} Hz)"
        );
    }
}
