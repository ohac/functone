//! General MIDI Series 14: Ethnic family (Programs 105–112).
//!
//! Traditional world instruments whose identities arise from distinctive
//! acoustic resonance mechanisms—sympathetic strings (*taraf*) and curved-bridge
//! *jawari* buzz on the sitar, stretched-skin drumheads on banjo and shamisen
//! (*sawari*), cantilevered metal tines on the kalimba, continuous double drones
//! with chanter ornaments on the bagpipe, rustic fifth-tinged folk fiddling,
//! and piercing ceremonial quadruple-reed projection on the shehnai.

use super::{
    GmPresetError, attack_sustain_release_envelope, exp_attack_decay_envelope,
    linear_attack_envelope, mix_mono, sample_from_f64, silence_if_empty_or_zero, validate_note,
};
use crate::{
    AdditiveSpec, BiquadKind, BiquadSpec, ChirpletSpec, ControlSignal, DampedSineSpec,
    ImpulseAtomSpec, KarplusStrongSpec, NoiseBandSpec, ResonatorBankSpec, ResonatorMode,
    SinePartial, VibratoAtomSpec, WaveshaperKind, WaveshaperSpec, additive_with_amplitude, biquad,
    chirplet, control_gain, damped_sine, impulse_atom, karplus_strong, noise_band, resonator_bank,
    vibrato_atom, waveshaper,
};
use functone_core::{AudioBuffer, FrameCount, FramePosition, PositionedAudio, SampleRate};

fn apply_biquad(
    buffer: &AudioBuffer,
    kind: BiquadKind,
    frequency_hz: f64,
    q_value: f64,
    gain_db_value: f64,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    let nyquist = sample_rate.get() as f64 / 2.0;
    let clamped_hz = frequency_hz.clamp(25.0, nyquist * 0.78);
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

fn blend_resonators(
    dry: &AudioBuffer,
    modes_in: &[(f64, f64, f64)], // (frequency_hz, damping_rate_per_second, amplitude)
    wet_mix: f64,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    let nyquist = sample_rate.get() as f64 / 2.0;
    let modes: Vec<ResonatorMode> = modes_in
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

/// GM Program 105: **Sitar**.
///
/// # Target instrument characteristics
/// North Indian plucked long-necked lute defined by two signature acoustic
/// mechanisms:
/// - ***Jawari* (curved flat bridge)**: the plucked string periodically grazes
///   the gently curved bone/ebony bridge surface, continuously transferring
///   energy into shimmering upper harmonics with a characteristic metallic buzz.
/// - ***Taraf* (sympathetic strings)**: a bank of unplucked thin steel strings
///   running beneath the frets tuned to harmonic/modal pitches that softly
///   bloom and beat in sympathetic resonance after the main pluck.
///
/// # Synthesis rationale
/// - **Bright main plucked string** ([`karplus_strong`]): `blend = 0.82`,
///   `damping = 0.0035`, `seed = 1105`.
/// - ***Jawari* buzz & upper sheen**: mild [`waveshaper`] (`Tanh`, `drive =
///   1.9`, `mix = 0.30`—strictly monotonic in `velocity`) plus `+4.0 dB`
///   `Peaking` brightness at `2.4 kHz`.
/// - ***Taraf* sympathetic shimmer**: parallel [`resonator_bank`] modes at
///   `2.0, 3.0, 4.0 * f0` (`22%` blend) plus quiet slightly detuned (`±5 cents`)
///   [`damped_sine`] sympathetic strings (`1.0, 1.5, 2.0 * f0`) blooming gently
///   over `55 ms`.
pub fn gm_105_sitar(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    let nyquist = sample_rate.get() as f64 / 2.0;

    // Bright plucked sitar main string.
    let plucked = karplus_strong(KarplusStrongSpec {
        frequency_hz,
        damping: 0.003_5,
        blend: 0.82,
        seed: 1_105,
        amplitude: sample_from_f64(0.56 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;

    // Jawari curved-bridge buzz via mild Tanh shaping + 2.4 kHz presence.
    let jawari = waveshaper(
        &plucked,
        WaveshaperSpec {
            kind: WaveshaperKind::Tanh,
            drive: 1.9,
            mix: 0.30,
        },
    )
    .map_err(|_| GmPresetError::DspFailure)?;
    let bright = apply_biquad(&jawari, BiquadKind::Peaking, 2_400.0, 1.5, 4.0, sample_rate)?;

    // Harmonic sympathetic resonator bank (taraf excitation).
    let resonating = blend_resonators(
        &bright,
        &[
            (2.0 * frequency_hz, 6.0, 0.32),
            (3.0 * frequency_hz, 8.0, 0.24),
            (4.0 * frequency_hz, 10.0, 0.18),
        ],
        0.22,
        sample_rate,
    )?;

    // Quiet blooming sympathetic taraf strings with subtle mistuned beating.
    const TARAF_STRINGS: [(f64, f64, f64, f64); 4] = [
        (1.0, 5.0, 1.3, 0.08),
        (1.5, -4.0, 1.6, 0.06),
        (2.0, 6.0, 1.9, 0.06),
        (3.0, -5.0, 2.4, 0.04),
    ];
    let taraf_bloom = linear_attack_envelope(frames, sample_rate, 0.055)?;
    let mut layers = vec![(resonating, 1.0)];
    for (ratio, cents, damping, amp) in TARAF_STRINGS {
        let hz = ratio * frequency_hz * 2.0_f64.powf(cents / 1_200.0);
        if hz < nyquist {
            let s_raw = damped_sine(DampedSineSpec {
                frequency_hz: hz,
                damping_rate_per_second: damping,
                amplitude: sample_from_f64(amp * velocity)?,
                phase_cycles: 0.0,
                frames,
                sample_rate,
            })
            .map_err(|_| GmPresetError::DspFailure)?;
            let s = control_gain(&s_raw, FramePosition::new(0), &taraf_bloom)
                .map_err(|_| GmPresetError::DspFailure)?;
            layers.push((s, 1.0));
        }
    }

    mix_mono(&layers)
}

/// GM Program 106: **Banjo**.
///
/// # Target instrument characteristics
/// Tightly stretched drumhead-body plucked banjo: crisp, twangy, very bright
/// metallic attack, snappy rapid decay, and a light low-end drumhead thump.
///
/// # Synthesis rationale
/// - **Very bright, fast-decaying string** ([`karplus_strong`]): `blend =
///   0.92`, high per-period loss `damping = 0.022` (`seed = 1106`), combined
///   with a `3.2 s^-1` exponential body-absorption envelope so decay stays
///   consistently brisk across registers (much faster than [`gm_108_koto`]).
/// - **Light drumhead resonance** ([`resonator_bank`]): thin `14%` blend of
///   drumhead (`260 Hz`) and rim (`680 Hz`) modes.
pub fn gm_106_banjo(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    let plucked = karplus_strong(KarplusStrongSpec {
        frequency_hz,
        // High loss for crisp, rapid banjo decay.
        damping: 0.022,
        // Very bright steel-string twang.
        blend: 0.92,
        seed: 1_106,
        amplitude: sample_from_f64(0.76 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;

    let body_absorb = exp_attack_decay_envelope(frames, sample_rate, 0.001, 3.2)?;
    let snappy = control_gain(&plucked, FramePosition::new(0), &body_absorb)
        .map_err(|_| GmPresetError::DspFailure)?;

    // Thin drumhead body thump (260 Hz head + 680 Hz rim).
    blend_resonators(
        &snappy,
        &[(260.0, 42.0, 0.45), (680.0, 85.0, 0.28)],
        0.14,
        sample_rate,
    )
}

/// GM Program 107: **Shamisen**.
///
/// # Target instrument characteristics
/// Japanese 3-string spiked lute struck sharply with a heavy wooden/ivory
/// *bachi* plectrum onto taut stretched skin (*kawa*):
/// - **Hard *bachi* transient**: sharp percussive click and skin slap right at
///   note onset.
/// - **Dry midrange skin-box bark** with brisk decay.
/// - ***Sawari* buzz**: the lowest string lightly grazes a slightly recessed
///   ridge (*sawari-yama*) near the nut, adding a subtle dry buzzing halo to
///   the tone (approximated here by mild odd-harmonic `Tanh` shaping).
///
/// # Synthesis rationale
/// - **Dry plucked string + *sawari***: [`karplus_strong`] (`blend = 0.72`,
///   `damping = 0.016`, `seed = 1107`), `2.8 s^-1` dry decay, and mild
///   [`waveshaper`] (`Tanh`, `drive = 1.5`, `mix = 0.22`).
/// - **Strong *bachi* attack**: crisp high-passed [`impulse_atom`] click
///   (`0.55 * velocity`, `sigma = 0.25 ms`) + short high-frequency skin-slap
///   [`noise_band`] (`3.4 kHz`, `damping = 120 s^-1`, `0.46 * velocity`,
///   `seed = 2107`) emphasizing the first `10 ms`.
/// - **Midrange skin-box resonance** ([`resonator_bank`]): `680 Hz` and
///   `1350 Hz` modes (`26%` blend).
pub fn gm_107_shamisen(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    let nyquist = sample_rate.get() as f64 / 2.0;

    let plucked = karplus_strong(KarplusStrongSpec {
        frequency_hz,
        damping: 0.016,
        blend: 0.72,
        seed: 1_107,
        amplitude: sample_from_f64(0.56 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;

    let dry_env = exp_attack_decay_envelope(frames, sample_rate, 0.001, 2.8)?;
    let dry_string = control_gain(&plucked, FramePosition::new(0), &dry_env)
        .map_err(|_| GmPresetError::DspFailure)?;

    // Subtle sawari neck-ridge buzz via mild Tanh waveshaping.
    let sawari = waveshaper(
        &dry_string,
        WaveshaperSpec {
            kind: WaveshaperKind::Tanh,
            drive: 1.5,
            mix: 0.22,
        },
    )
    .map_err(|_| GmPresetError::DspFailure)?;

    // Midrange stretched-skin body resonance (680 Hz + 1350 Hz).
    let body = blend_resonators(
        &sawari,
        &[(680.0, 58.0, 0.50), (1_350.0, 95.0, 0.35)],
        0.26,
        sample_rate,
    )?;

    // Hard bachi plectrum impact click (high-passed ImpulseAtom).
    let click_raw = impulse_atom(ImpulseAtomSpec {
        center_seconds: 0.001_5,
        sigma_seconds: 0.000_25,
        amplitude: sample_from_f64(0.55 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;
    let click = apply_biquad(
        &click_raw,
        BiquadKind::HighPass,
        2_200.0,
        core::f64::consts::FRAC_1_SQRT_2,
        0.0,
        sample_rate,
    )?;

    // Brief sharp plectrum-on-skin slap burst in the first ~10 ms.
    let slap = noise_band(NoiseBandSpec {
        center_frequency_hz: 3_400.0_f64.min(nyquist * 0.75),
        q: 1.4,
        damping_rate_per_second: 120.0,
        seed: 2_107,
        amplitude: sample_from_f64(0.46 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;

    mix_mono(&[(body, 1.0), (click, 1.0), (slap, 1.0)])
}

/// GM Program 108: **Koto**.
///
/// # Target instrument characteristics
/// Japanese 13-string paulownia (*kiri*) floor zither plucked with ivory
/// *tsume* picks: gentler, more refined onset than [`gm_107_shamisen`],
/// gracefully long singing sustain (much longer than [`gm_106_banjo`]), and a
/// warm, full fundamental carried by the long hollow wood soundbox.
///
/// # Synthesis rationale
/// - **Graceful long-sustain string** ([`karplus_strong`]): `blend = 0.42`,
///   low loss `damping = 0.0028` (`seed = 1108`), gently rounded with a
///   `2.8 kHz` low-pass and `6 ms` soft onset so high-frequency impact noise
///   stays restrained and elegant.
/// - **Warm paulownia fundamental reinforcement**: pure [`damped_sine`] at
///   `1.0 * f0` (`0.26 * velocity`, `damping = 1.15 s^-1`) + gentle `2.0 * f0`
///   (`0.08 * velocity`, `damping = 2.1 s^-1`) with `6 ms` onset, plus subtle
///   `320 Hz` wood-box resonance (`12%` [`resonator_bank`]).
pub fn gm_108_koto(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    let nyquist = sample_rate.get() as f64 / 2.0;

    let plucked = karplus_strong(KarplusStrongSpec {
        frequency_hz,
        // Long graceful koto ring (~0.28% loss/period).
        damping: 0.002_8,
        blend: 0.42,
        seed: 1_108,
        amplitude: sample_from_f64(0.56 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;
    let smooth_pluck = apply_biquad(
        &plucked,
        BiquadKind::LowPass,
        2_800.0,
        core::f64::consts::FRAC_1_SQRT_2,
        0.0,
        sample_rate,
    )?;
    let soft_attack = linear_attack_envelope(frames, sample_rate, 0.006)?;
    let string = control_gain(&smooth_pluck, FramePosition::new(0), &soft_attack)
        .map_err(|_| GmPresetError::DspFailure)?;

    let resonated = blend_resonators(&string, &[(320.0, 28.0, 0.42)], 0.12, sample_rate)?;

    // Warm thick fundamental reinforcement from the long paulownia body.
    let fund_raw = damped_sine(DampedSineSpec {
        frequency_hz,
        damping_rate_per_second: 1.15,
        amplitude: sample_from_f64(0.26 * velocity)?,
        phase_cycles: 0.0,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;
    let body_onset = linear_attack_envelope(frames, sample_rate, 0.006)?;
    let fund = control_gain(&fund_raw, FramePosition::new(0), &body_onset)
        .map_err(|_| GmPresetError::DspFailure)?;

    let mut layers = vec![(resonated, 1.0), (fund, 1.0)];
    if 2.0 * frequency_hz < nyquist {
        let oct_raw = damped_sine(DampedSineSpec {
            frequency_hz: 2.0 * frequency_hz,
            damping_rate_per_second: 2.1,
            amplitude: sample_from_f64(0.08 * velocity)?,
            phase_cycles: 0.0,
            frames,
            sample_rate,
        })
        .map_err(|_| GmPresetError::DspFailure)?;
        let oct = control_gain(&oct_raw, FramePosition::new(0), &body_onset)
            .map_err(|_| GmPresetError::DspFailure)?;
        layers.push((oct, 1.0));
    }

    mix_mono(&layers)
}

/// GM Program 109: **Kalimba**.
///
/// # Target instrument characteristics
/// African thumb piano (*mbira* / *kalimba*) with plucked cantilevered metal
/// tines mounted on a small hollow wooden soundbox: pure resonant fundamental
/// paired with sparse, slightly inharmonic metallic upper tine overtones that
/// decay much faster than the fundamental, plus a short hollow wooden knock at
/// thumb release.
///
/// # Synthesis rationale
/// - **Cantilever metal tine partials** ([`damped_sine`]): fundamental `1.00 *
///   f0` (`damping = 2.2 s^-1`, `0.54 * velocity`), soft `2.00 * f0` (`9.0
///   s^-1`), and inharmonic upper tine modes at `2.92 * f0` (`18.0 s^-1`) and
///   `6.18 * f0` (`30.0 s^-1`) so upper partials vanish rapidly while the warm
///   fundamental rings on.
/// - **Wooden box knock**: [`impulse_atom`] (`sigma = 0.6 ms`) band-passed
///   through a hollow wood cavity (`420 Hz`, `Q = 2.2`) + faint thumb brush
///   (`noise_band`, `900 Hz`, `damping = 95 s^-1`, `seed = 1109`).
pub fn gm_109_kalimba(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    let nyquist = sample_rate.get() as f64 / 2.0;

    // Cantilever steel tine modes: (ratio, damping_rate_per_second, amplitude).
    // Upper inharmonic modes decay far faster than the fundamental.
    const TINE_MODES: [(f64, f64, f64); 4] = [
        (1.00, 2.2, 0.54),
        (2.00, 9.0, 0.10),
        (2.92, 18.0, 0.18),
        (6.18, 30.0, 0.12),
    ];

    let mut layers = Vec::with_capacity(6);
    for (ratio, damping, amp) in TINE_MODES {
        let hz = ratio * frequency_hz;
        if hz < nyquist {
            let mode = damped_sine(DampedSineSpec {
                frequency_hz: hz,
                damping_rate_per_second: damping,
                amplitude: sample_from_f64(amp * velocity)?,
                phase_cycles: 0.0,
                frames,
                sample_rate,
            })
            .map_err(|_| GmPresetError::DspFailure)?;
            layers.push((mode, 1.0));
        }
    }

    // Short hollow wooden body knock (band-passed ImpulseAtom).
    let knock_raw = impulse_atom(ImpulseAtomSpec {
        center_seconds: 0.002_0,
        sigma_seconds: 0.000_6,
        amplitude: sample_from_f64(0.24 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;
    let wood_knock = apply_biquad(
        &knock_raw,
        BiquadKind::BandPass,
        420.0,
        2.2,
        0.0,
        sample_rate,
    )?;
    layers.push((wood_knock, 1.0));

    let thumb_brush = noise_band(NoiseBandSpec {
        center_frequency_hz: 900.0_f64.min(nyquist * 0.72),
        q: 1.6,
        damping_rate_per_second: 95.0,
        seed: 1_109,
        amplitude: sample_from_f64(0.06 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;
    layers.push((thumb_brush, 1.0));

    mix_mono(&layers)
}

/// GM Program 110: **Bagpipe**.
///
/// # Target instrument characteristics
/// Great Highland bagpipe: a continuous, undamped **double drone** (bass drone
/// at `frequency_hz / 2` plus tenor drone at `frequency_hz`) supporting a
/// piercing, nasal double-reed **chanter** punctuated at note onset by a brisk
/// ornamental grace-note pitch flick.
///
/// # Synthesis rationale
/// - **Undamped continuous drone layer** ([`additive_with_amplitude`]): bass
///   drone (`0.5 * f0` + its reed overtones `1.0, 1.5, 2.0, 2.5, 3.0 * f0`)
///   running continuously across the entire sustain with click-free `25 ms` /
///   `30 ms` ASR fades so `frequency_hz / 2` stays strong even in the late tail.
/// - **Nasal double-reed chanter**: `12` conical double-reed harmonics at
///   `1.0 * f0` shaped by piercing nasal peaking formants (`1150 Hz` `+6.0 dB`,
///   `2650 Hz` `+4.5 dB`) and subtle `Tanh` reed buzz (`drive = 1.5`, `mix =
///   0.20`).
/// - **Onset grace-note ornament** ([`chirplet`]): brief `38 ms` flick from
///   `1.122 * f0` (major 2nd above) snapping down to `f0` (`damping = 22 s^-1`)
///   approximating traditional Scottish chanter grace-note articulation.
pub fn gm_110_bagpipe(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    let rate = sample_rate.get() as f64;
    let nyquist = rate / 2.0;

    // Layer 1: continuous undamped double drone (bass 0.5*f0 + tenor 1.0*f0).
    const DRONE_PARTIALS: [(f64, f64); 6] = [
        (0.5, 1.40),
        (1.0, 0.70),
        (1.5, 0.42),
        (2.0, 0.28),
        (2.5, 0.16),
        (3.0, 0.12),
    ];
    let drone_active: Vec<(f64, f64)> = DRONE_PARTIALS
        .into_iter()
        .filter_map(|(r, w)| {
            let hz = r * frequency_hz;
            if hz > 0.0 && hz < nyquist {
                Some((hz, w))
            } else {
                None
            }
        })
        .collect();
    let drone_sum: f64 = drone_active.iter().map(|&(_, w)| w).sum();
    let mut drone_sines = Vec::with_capacity(drone_active.len());
    for (hz, w) in drone_active {
        drone_sines.push(SinePartial {
            frequency_hz: hz,
            amplitude: sample_from_f64(0.36 * velocity * (w / drone_sum))?,
            phase_cycles: 0.0,
        });
    }
    let drone_env = attack_sustain_release_envelope(frames, sample_rate, 0.025, 1.0, 0.030)?;
    let drone = additive_with_amplitude(
        &AdditiveSpec {
            partials: drone_sines,
            frames,
            sample_rate,
        },
        &drone_env,
    )
    .map_err(|_| GmPresetError::DspFailure)?;

    // Layer 2: piercing nasal double-reed chanter.
    let chanter_active: Vec<(f64, f64)> = (1..=12)
        .filter_map(|k| {
            let hz = k as f64 * frequency_hz;
            if hz < nyquist {
                let mut w = 1.0 / (k as f64).powf(0.95);
                if k == 1 {
                    w *= 0.78;
                }
                Some((hz, w))
            } else {
                None
            }
        })
        .collect();
    let chanter_sum: f64 = chanter_active.iter().map(|&(_, w)| w).sum();
    let mut chanter_sines = Vec::with_capacity(chanter_active.len());
    for (hz, w) in chanter_active {
        chanter_sines.push(SinePartial {
            frequency_hz: hz,
            amplitude: sample_from_f64(0.34 * velocity * (w / chanter_sum))?,
            phase_cycles: 0.13,
        });
    }
    let chanter_env = attack_sustain_release_envelope(frames, sample_rate, 0.022, 1.0, 0.028)?;
    let chanter_raw = additive_with_amplitude(
        &AdditiveSpec {
            partials: chanter_sines,
            frames,
            sample_rate,
        },
        &chanter_env,
    )
    .map_err(|_| GmPresetError::DspFailure)?;
    let chanter_f1 = apply_biquad(
        &chanter_raw,
        BiquadKind::Peaking,
        1_150.0,
        2.2,
        6.0,
        sample_rate,
    )?;
    let chanter_f2 = apply_biquad(
        &chanter_f1,
        BiquadKind::Peaking,
        2_650.0,
        2.4,
        4.5,
        sample_rate,
    )?;
    let chanter = waveshaper(
        &chanter_f2,
        WaveshaperSpec {
            kind: WaveshaperKind::Tanh,
            drive: 1.5,
            mix: 0.20,
        },
    )
    .map_err(|_| GmPresetError::DspFailure)?;

    // Brief 38 ms grace-note flick from major 2nd above (1.122 * f0) down to f0.
    let grace_frames = ((0.038 * rate).round().max(8.0) as u64).min(frames.get());
    let grace_start_hz = (1.122_462 * frequency_hz).min(nyquist * 0.96);
    let grace_raw = chirplet(ChirpletSpec {
        start_frequency_hz: grace_start_hz,
        end_frequency_hz: frequency_hz,
        damping_rate_per_second: 22.0,
        amplitude: sample_from_f64(0.18 * velocity)?,
        phase_cycles: 0.0,
        frames: FrameCount::new(grace_frames),
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;
    let grace_env = attack_sustain_release_envelope(
        FrameCount::new(grace_frames),
        sample_rate,
        0.002,
        1.0,
        0.008,
    )?;
    let grace = control_gain(&grace_raw, FramePosition::new(0), &grace_env)
        .map_err(|_| GmPresetError::DspFailure)?;

    mix_mono(&[(drone, 1.0), (chanter, 1.0), (grace, 1.0)])
}

#[derive(Clone, Copy)]
struct FiddleStringSpec {
    partials: usize,
    rolloff: f64,
    target_peak: f64,
    attack_seconds: f64,
}

/// Renders one bowed folk-fiddle string layer with fast rustic vibrato and
/// click-free ASR fade.
fn render_fiddle_string(
    base_hz: f64,
    velocity: f64,
    spec: FiddleStringSpec,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    let nyquist = sample_rate.get() as f64 / 2.0;
    let vib_depth = 0.005_5_f64.min(((nyquist / base_hz) - 1.0) * 0.45).max(0.0);

    let active: Vec<(f64, f64)> = (1..=spec.partials)
        .filter_map(|k| {
            let hz = k as f64 * base_hz;
            if hz * (1.0 + vib_depth) < nyquist {
                Some((hz, 1.0 / (k as f64).powf(spec.rolloff)))
            } else {
                None
            }
        })
        .collect();
    let weight_sum: f64 = active.iter().map(|&(_, w)| w).sum();
    if weight_sum <= 0.0 {
        return Err(GmPresetError::InvalidFrequency);
    }

    let mut straight_layers = Vec::with_capacity(active.len());
    let mut vib_layers = Vec::with_capacity(active.len());
    for (hz, w) in active {
        let amp = sample_from_f64(spec.target_peak * velocity * (w / weight_sum))?;
        let straight = damped_sine(DampedSineSpec {
            frequency_hz: hz,
            damping_rate_per_second: 0.0,
            amplitude: amp,
            phase_cycles: 0.0,
            frames,
            sample_rate,
        })
        .map_err(|_| GmPresetError::DspFailure)?;
        let vib = vibrato_atom(VibratoAtomSpec {
            frequency_hz: hz,
            damping_rate_per_second: 0.0,
            // Slightly brisker folk-fiddle vibrato (6.4 Hz) than orchestral violin.
            vibrato_rate_hz: 6.4,
            vibrato_depth: vib_depth,
            vibrato_phase_cycles: 0.0,
            amplitude: amp,
            phase_cycles: 0.0,
            frames,
            sample_rate,
        })
        .map_err(|_| GmPresetError::DspFailure)?;
        straight_layers.push((straight, 1.0));
        vib_layers.push((vib, 1.0));
    }

    let straight_sum = mix_mono(&straight_layers)?;
    let vib_sum = mix_mono(&vib_layers)?;

    let len = usize::try_from(frames.get()).map_err(|_| GmPresetError::Allocation)?;
    let rate = sample_rate.get() as f64;
    let mut s_gain = Vec::with_capacity(len);
    let mut v_gain = Vec::with_capacity(len);
    for n in 0..len {
        let t = n as f64 / rate;
        let xfade = ((t - 0.08) / 0.09).clamp(0.0, 1.0);
        s_gain.push(1.0 - xfade);
        v_gain.push(xfade);
    }
    let s_ctrl = ControlSignal::samples(FramePosition::new(0), s_gain)
        .map_err(|_| GmPresetError::DspFailure)?;
    let v_ctrl = ControlSignal::samples(FramePosition::new(0), v_gain)
        .map_err(|_| GmPresetError::DspFailure)?;

    let blended = mix_mono(&[
        (
            control_gain(&straight_sum, FramePosition::new(0), &s_ctrl)
                .map_err(|_| GmPresetError::DspFailure)?,
            1.0,
        ),
        (
            control_gain(&vib_sum, FramePosition::new(0), &v_ctrl)
                .map_err(|_| GmPresetError::DspFailure)?,
            1.0,
        ),
    ])?;

    let env =
        attack_sustain_release_envelope(frames, sample_rate, spec.attack_seconds, 1.1, 0.028)?;
    control_gain(&blended, FramePosition::new(0), &env).map_err(|_| GmPresetError::DspFailure)
}

/// GM Program 111: **Fiddle**.
///
/// # Target instrument characteristics
/// Folk / bluegrass / Celtic fiddle: brighter, more direct, and more rustic
/// than classical [`crate::presets::gm::gm_041_violin`], with brisker bow bite,
/// slightly faster folk vibrato (`6.4 Hz`), subtle rosin grit, and a thin
/// fifth double-stop (`1.5 * f0`) resonance lightly blended underneath.
///
/// # Synthesis rationale
/// - **Bright main bowed string**: `14` harmonics (`rolloff = 0.85`, brighter
///   than Violin), `45 ms` bow onset, `6.4 Hz` vibrato (`depth = 0.0055`),
///   `+3.5 dB` spruce-bridge brightness at `2.6 kHz`, and faint `3.0 kHz`
///   rosin bow grain (`seed = 1111`).
/// - **Thin fifth double-stop**: quiet `8`-partial bowed fifth at `1.5 * f0`
///   (`0.10 * velocity`, `75 ms` bow catch) evoking open-string folk fiddling.
pub fn gm_111_fiddle(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    let nyquist = sample_rate.get() as f64 / 2.0;

    let main_raw = render_fiddle_string(
        frequency_hz,
        velocity,
        FiddleStringSpec {
            partials: 14,
            rolloff: 0.85,
            target_peak: 0.60,
            attack_seconds: 0.045,
        },
        frames,
        sample_rate,
    )?;
    let main = apply_biquad(
        &main_raw,
        BiquadKind::Peaking,
        2_600.0,
        1.6,
        3.5,
        sample_rate,
    )?;

    let rosin_raw = noise_band(NoiseBandSpec {
        center_frequency_hz: 3_000.0_f64.min(nyquist * 0.75),
        q: 1.5,
        damping_rate_per_second: 0.0,
        seed: 1_111,
        amplitude: sample_from_f64(0.015 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;
    let rosin_env = attack_sustain_release_envelope(frames, sample_rate, 0.030, 1.0, 0.028)?;
    let rosin = control_gain(&rosin_raw, FramePosition::new(0), &rosin_env)
        .map_err(|_| GmPresetError::DspFailure)?;

    let mut layers = vec![(main, 1.0), (rosin, 1.0)];

    // Subtle open-fifth double-stop resonance (1.5 * f0).
    let fifth_hz = 1.5 * frequency_hz;
    if fifth_hz * 1.01 < nyquist {
        let fifth = render_fiddle_string(
            fifth_hz,
            velocity,
            FiddleStringSpec {
                partials: 8,
                rolloff: 1.15,
                target_peak: 0.10,
                attack_seconds: 0.075,
            },
            frames,
            sample_rate,
        )?;
        layers.push((fifth, 1.0));
    }

    mix_mono(&layers)
}

/// GM Program 112: **Shanai** (Shehnai).
///
/// # Target instrument characteristics
/// North Indian ceremonial conical quadruple-reed oboe (*shehnai*): fuller,
/// bolder, brighter, and more intensely projected than classical
/// [`crate::presets::gm::gm_069_oboe`], with rich upper harmonics, strong
/// piercing twin formants (`~1350 Hz` and `~3100 Hz`), slight reed grit, and
/// expressive vocal vibrato.
///
/// # Synthesis rationale
/// - **Dense quadruple-reed source** ([`vibrato_atom`]): `16` bright partials
///   (`rolloff = 0.82`, slightly subdued fundamental `0.62`, expressive `5.6 Hz`
///   / `0.0065` vibrato), faint `3.2 kHz` breath (`seed = 1112`), `32 ms` /
///   `28 ms` ASR fade.
/// - **Bold ceremonial formants & projection**: dual [`biquad`] `Peaking`
///   boosts (`+7.0 dB @ 1350 Hz`, `+6.0 dB @ 3100 Hz`), `35%` parallel
///   [`resonator_bank`] at `1350 Hz` & `3100 Hz`, and mild `Tanh`
///   [`waveshaper`] (`drive = 1.7`, `mix = 0.25`) adding intense double-reed
///   bite while keeping amplitude strictly monotonic in `velocity`.
pub fn gm_112_shanai(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    let nyquist = sample_rate.get() as f64 / 2.0;
    let vib_depth = 0.006_5_f64
        .min(((nyquist / frequency_hz) - 1.0) * 0.45)
        .max(0.0);

    let active: Vec<(f64, f64)> = (1..=16)
        .filter_map(|k| {
            let hz = k as f64 * frequency_hz;
            if hz * (1.0 + vib_depth) < nyquist {
                let mut w = 1.0 / (k as f64).powf(0.82);
                if k == 1 {
                    w *= 0.62;
                }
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
            vibrato_rate_hz: 5.6,
            vibrato_depth: vib_depth,
            vibrato_phase_cycles: 0.0,
            amplitude: sample_from_f64(0.54 * velocity * (w / weight_sum))?,
            phase_cycles: 0.0,
            frames,
            sample_rate,
        })
        .map_err(|_| GmPresetError::DspFailure)?;
        layers.push((partial, 1.0));
    }

    let breath = noise_band(NoiseBandSpec {
        center_frequency_hz: 3_200.0_f64.min(nyquist * 0.75),
        q: 1.5,
        damping_rate_per_second: 0.0,
        seed: 1_112,
        amplitude: sample_from_f64(0.018 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;
    layers.push((breath, 1.0));

    let raw = mix_mono(&layers)?;
    let env = attack_sustain_release_envelope(frames, sample_rate, 0.032, 1.1, 0.028)?;
    let enveloped =
        control_gain(&raw, FramePosition::new(0), &env).map_err(|_| GmPresetError::DspFailure)?;

    let f1 = apply_biquad(
        &enveloped,
        BiquadKind::Peaking,
        1_350.0,
        2.4,
        7.0,
        sample_rate,
    )?;
    let f2 = apply_biquad(&f1, BiquadKind::Peaking, 3_100.0, 2.6, 6.0, sample_rate)?;
    let resonated = blend_resonators(
        &f2,
        &[(1_350.0, 440.0, 0.56), (3_100.0, 820.0, 0.44)],
        0.35,
        sample_rate,
    )?;

    waveshaper(
        &resonated,
        WaveshaperSpec {
            kind: WaveshaperKind::Tanh,
            drive: 1.7,
            mix: 0.25,
        },
    )
    .map_err(|_| GmPresetError::DspFailure)
}

#[cfg(test)]
mod tests {
    use super::super::test_helpers::{rms_slice, sample_rate};
    use super::*;
    use crate::analysis::{AnalysisWindow, spectrum};

    #[test]
    fn kalimba_upper_partials_decay_much_faster_than_fundamental() {
        let rate = sample_rate();
        let frames = FrameCount::new(28_800); // 0.6 s
        let fft_size = 4_096_usize; // ~85 ms window
        let f0 = 329.627_556_912_869_9; // E4
        let bin_hz = rate.get() as f64 / fft_size as f64;

        let kalimba = gm_109_kalimba(f0, 0.8, frames, rate).unwrap();
        let ch = kalimba.channel(0).unwrap();

        let high_to_fund_ratio = |start_frame: usize| -> f64 {
            let slice =
                AudioBuffer::from_channels(vec![ch[start_frame..start_frame + fft_size].to_vec()])
                    .unwrap();
            let spec = spectrum(
                &PositionedAudio::new(FramePosition::new(0), slice).unwrap(),
                rate,
                0,
                None,
                fft_size,
                AnalysisWindow::PeriodicHann,
            )
            .unwrap();
            let band = |lo_hz: f64, hi_hz: f64| -> f64 {
                let lo = (lo_hz / bin_hz).floor().max(1.0) as usize;
                let hi = (hi_hz / bin_hz)
                    .ceil()
                    .min((spec.magnitudes.len() - 1) as f64) as usize;
                spec.magnitudes[lo..=hi].iter().map(|&m| m * m).sum()
            };
            let fund = band(f0 - 40.0, f0 + 40.0);
            let upper = band(2.2 * f0, 8.0 * f0);
            assert!(fund > 0.0);
            upper / fund
        };

        let early_ratio = high_to_fund_ratio(0);
        let late_ratio = high_to_fund_ratio(12_000); // 0.25 s

        assert!(
            early_ratio > 0.02 && late_ratio < early_ratio * 0.05,
            "expected Kalimba upper/fundamental energy ratio to drop steeply: early={early_ratio:.5}, late={late_ratio:.6}"
        );
    }

    #[test]
    fn bagpipe_retains_sub_octave_drone_in_late_sustain() {
        let rate = sample_rate();
        let frames = FrameCount::new(48_000); // 1.0 s
        let fft_size = 16_384_usize;
        let f0 = 440.0; // A4 chanter -> 220 Hz bass drone
        let bin_hz = rate.get() as f64 / fft_size as f64;

        let bagpipe = gm_110_bagpipe(f0, 0.8, frames, rate).unwrap();
        let ch = bagpipe.channel(0).unwrap();

        let drone_energy_at = |start_frame: usize| -> f64 {
            let slice =
                AudioBuffer::from_channels(vec![ch[start_frame..start_frame + fft_size].to_vec()])
                    .unwrap();
            let spec = spectrum(
                &PositionedAudio::new(FramePosition::new(0), slice).unwrap(),
                rate,
                0,
                None,
                fft_size,
                AnalysisWindow::PeriodicHann,
            )
            .unwrap();
            let center = 0.5 * f0;
            let lo = ((center - 15.0) / bin_hz).floor().max(1.0) as usize;
            let hi = ((center + 15.0) / bin_hz)
                .ceil()
                .min((spec.magnitudes.len() - 1) as f64) as usize;
            spec.magnitudes[lo..=hi].iter().map(|&m| m * m).sum()
        };

        let early_drone = drone_energy_at(4_800); // 0.10 s
        let late_drone = drone_energy_at(24_000); // 0.50 s .. 0.84 s

        assert!(
            late_drone > 1e-4 && late_drone > early_drone * 0.75,
            "expected Bagpipe f0/2 drone to persist undamped in late sustain: early={early_drone:.6}, late={late_drone:.6}"
        );
    }

    #[test]
    fn banjo_decays_much_faster_than_koto() {
        let rate = sample_rate();
        let frames = FrameCount::new(38_400); // 0.8 s
        let f0 = 261.625_565_300_598_6; // C4

        let banjo = gm_106_banjo(f0, 0.8, frames, rate).unwrap();
        let koto = gm_108_koto(f0, 0.8, frames, rate).unwrap();

        let early_end = 4_800_usize; // [0.00 s, 0.10 s)
        let late_start = 19_200_usize; // [0.40 s, 0.75 s)
        let late_end = 36_000_usize;

        let banjo_ch = banjo.channel(0).unwrap();
        let koto_ch = koto.channel(0).unwrap();

        let banjo_ratio =
            rms_slice(&banjo_ch[late_start..late_end]) / rms_slice(&banjo_ch[..early_end]);
        let koto_ratio =
            rms_slice(&koto_ch[late_start..late_end]) / rms_slice(&koto_ch[..early_end]);

        assert!(
            banjo_ratio < koto_ratio * 0.25,
            "expected Banjo late/early RMS ratio ({banjo_ratio:.5}) << Koto ({koto_ratio:.5})"
        );
    }

    #[test]
    fn shamisen_has_stronger_initial_10ms_high_frequency_transient_than_koto() {
        let rate = sample_rate();
        let frames = FrameCount::new(12_000); // 0.25 s
        let f0 = 261.625_565_300_598_6; // C4

        let shamisen = gm_107_shamisen(f0, 0.8, frames, rate).unwrap();
        let koto = gm_108_koto(f0, 0.8, frames, rate).unwrap();

        // High-pass above 1.8 kHz and compare RMS over the first 10 ms (480 samples).
        let shamisen_hi = apply_biquad(
            &shamisen,
            BiquadKind::HighPass,
            1_800.0,
            core::f64::consts::FRAC_1_SQRT_2,
            0.0,
            rate,
        )
        .unwrap();
        let koto_hi = apply_biquad(
            &koto,
            BiquadKind::HighPass,
            1_800.0,
            core::f64::consts::FRAC_1_SQRT_2,
            0.0,
            rate,
        )
        .unwrap();

        let ten_ms = 480_usize;
        let shamisen_attack_hi = rms_slice(&shamisen_hi.channel(0).unwrap()[..ten_ms]);
        let koto_attack_hi = rms_slice(&koto_hi.channel(0).unwrap()[..ten_ms]);

        assert!(
            shamisen_attack_hi > koto_attack_hi * 3.0,
            "expected Shamisen first-10ms >1.8 kHz RMS ({shamisen_attack_hi:.5}) >> Koto ({koto_attack_hi:.5})"
        );
    }
}
