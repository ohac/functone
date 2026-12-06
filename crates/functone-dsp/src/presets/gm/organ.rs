//! General MIDI Series 3: Organ family (Programs 17–24).
//!
//! Unlike the percussive keyboard and mallet presets in Series 1–2, organ and
//! free-reed timbres are primarily sustained instruments. Every preset in this
//! module therefore applies an explicit attack ramp and a short click-free
//! release fade at the end of the rendered buffer.

use super::{
    GmPresetError, attack_sustain_release_envelope, mix_mono, sample_from_f64,
    silence_if_empty_or_zero, validate_note,
};
use crate::{
    AdditiveSpec, DampedSineSpec, DistortionSpec, FdnReverbSpec, ImpulseAtomSpec, NoiseBandSpec,
    RotarySpeakerSpec, SinePartial, VibratoAtomSpec, WaveshaperKind, additive_with_amplitude,
    control_gain, damped_sine, distortion, fdn_reverb, impulse_atom, noise_band, rotary_speaker,
    vibrato_atom,
};
use functone_core::{AudioBuffer, FrameCount, FramePosition, SampleRate};

/// Standard Hammond B-3 9-drawbar frequency ratios relative to the `8'` fundamental (`1.0`).
///
/// Drawbar order from left to right (classic organ footage -> harmonic / ratio):
/// 1. `16'`     -> `0.5` (sub-octave)
/// 2. `5 1/3'`  -> `1.5` (sub-fifth / 3rd harmonic of `16'`)
/// 3. `8'`      -> `1.0` (fundamental)
/// 4. `4'`      -> `2.0` (1st octave)
/// 5. `2 2/3'`  -> `3.0` (nazard / 12th)
/// 6. `2'`      -> `4.0` (2nd octave)
/// 7. `1 3/5'`  -> `5.0` (tierce / 17th)
/// 8. `1 1/3'`  -> `6.0` (larigot / 19th)
/// 9. `1'`      -> `8.0` (3rd octave)
const HAMMOND_DRAWBAR_RATIOS: [f64; 9] = [0.5, 1.5, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 8.0];

/// Renders an additive harmonic/drawbar bank with an ASR click-free envelope.
///
/// `partial_weights` contains `(frequency_ratio, relative_weight)` pairs.
/// Any partial at or above Nyquist (`sample_rate / 2`) is omitted cleanly.
#[allow(clippy::too_many_arguments)]
fn render_additive_organ_voice(
    frequency_hz: f64,
    velocity: f64,
    target_peak: f64,
    partial_weights: &[(f64, f64)],
    attack_seconds: f64,
    attack_curve: f64,
    release_seconds: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    let nyquist = sample_rate.get() as f64 / 2.0;
    let weight_sum: f64 = partial_weights
        .iter()
        .filter(|&&(ratio, w)| {
            let hz = ratio * frequency_hz;
            w > 0.0 && hz.is_finite() && hz > 0.0 && hz < nyquist
        })
        .map(|&(_, w)| w)
        .sum();
    if weight_sum <= 0.0 {
        return Err(GmPresetError::InvalidFrequency);
    }

    let mut partials = Vec::new();
    for &(ratio, weight) in partial_weights {
        let hz = ratio * frequency_hz;
        if weight > 0.0 && hz.is_finite() && hz > 0.0 && hz < nyquist {
            partials.push(SinePartial {
                frequency_hz: hz,
                amplitude: sample_from_f64(target_peak * velocity * (weight / weight_sum))?,
                phase_cycles: 0.0,
            });
        }
    }

    let env = attack_sustain_release_envelope(
        frames,
        sample_rate,
        attack_seconds,
        attack_curve,
        release_seconds,
    )?;
    additive_with_amplitude(
        &AdditiveSpec {
            partials,
            frames,
            sample_rate,
        },
        &env,
    )
    .map_err(|_| GmPresetError::DspFailure)
}

#[derive(Clone, Copy)]
struct DrawbarRegistration {
    drawbars: [u8; 9],
    target_peak: f64,
    attack_seconds: f64,
    release_seconds: f64,
    click_amplitude: f64,
}

fn render_drawbar_registration(
    frequency_hz: f64,
    velocity: f64,
    reg: DrawbarRegistration,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    let pairs: Vec<(f64, f64)> = HAMMOND_DRAWBAR_RATIOS
        .iter()
        .zip(reg.drawbars)
        .filter(|&(_, level)| level > 0)
        .map(|(&ratio, level)| (ratio, f64::from(level)))
        .collect();

    let tone = render_additive_organ_voice(
        frequency_hz,
        velocity,
        reg.target_peak,
        &pairs,
        reg.attack_seconds,
        1.0,
        reg.release_seconds,
        frames,
        sample_rate,
    )?;

    if reg.click_amplitude <= 0.0 {
        return Ok(tone);
    }

    let duration_seconds = frames.get() as f64 / sample_rate.get() as f64;
    let key_click = impulse_atom(ImpulseAtomSpec {
        // Brief mechanical 9-busbar key-contact click just after frame 0 so frame 0 starts cleanly.
        center_seconds: 0.001_f64.min(0.25 * duration_seconds),
        // 80 µs broadband electrical/mechanical contact transient.
        sigma_seconds: 0.000_08,
        amplitude: sample_from_f64(reg.click_amplitude * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;

    mix_mono(&[(tone, 1.0), (key_click, 1.0)])
}

/// Applies a short tail release fade to prevent clicks when an effect tail
/// (reverb or rotary delay) would otherwise be truncated at the buffer end.
fn apply_tail_release_fade(
    buffer: &AudioBuffer,
    release_seconds: f64,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    let frames = FrameCount::new(buffer.frame_count() as u64);
    let env = attack_sustain_release_envelope(frames, sample_rate, 0.0, 1.0, release_seconds)?;
    control_gain(buffer, FramePosition::new(0), &env).map_err(|_| GmPresetError::DspFailure)
}

/// GM Program 17: **Drawbar Organ** (Hammond B-3).
///
/// # Target instrument characteristics
/// Tonewheel drawbar organ (Hammond B-3) summing near-sinusoidal tonewheels
/// selected by 9 footage drawbars, paired with a quick key-contact onset and
/// subtle 9-busbar mechanical key click.
///
/// # Drawbar footage-to-ratio correspondence
/// Relative to the `8'` fundamental (`1.0 * f0`), the 9 drawbars correspond to:
/// - `16'` (`0.5`), `5 1/3'` (`1.5`), `8'` (`1.0`), `4'` (`2.0`),
///   `2 2/3'` (`3.0`), `2'` (`4.0`), `1 3/5'` (`5.0`), `1 1/3'` (`6.0`),
///   `1'` (`8.0`).
///
/// # Synthesis rationale
/// - **Tonewheels** ([`additive_with_amplitude`]): classic warm jazz/gospel
///   registration `888400000` (`16' = 8`, `5 1/3' = 8`, `8' = 8`, `4' = 4`,
///   upper drawbars `0`), anchored on the iconic `888` core with moderate `4'`
///   (`2x`) octave presence.
/// - **Envelope**: crisp `8 ms` attack and `18 ms` click-free release fade.
/// - **Key click** ([`impulse_atom`]): thin `80 µs` busbar contact transient
///   (`0.06 * velocity`) layered onto the onset via [`crate::mix`].
pub fn gm_017_drawbar_organ(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    // Classic warm Hammond registration: 16'(8), 5 1/3'(8), 8'(8), 4'(4), rest 0.
    const REG: DrawbarRegistration = DrawbarRegistration {
        drawbars: [8, 8, 8, 4, 0, 0, 0, 0, 0],
        target_peak: 0.72,
        attack_seconds: 0.008,
        release_seconds: 0.018,
        click_amplitude: 0.06,
    };
    render_drawbar_registration(frequency_hz, velocity, REG, frames, sample_rate)
}

/// GM Program 18: **Percussive Organ**.
///
/// # Target instrument characteristics
/// Hammond B-3 with Harmonic Percussion engaged (classic "3rd harmonic, fast
/// decay"): the sustained warm drawbar core is accented at note onset by a
/// bright, rapidly decaying 3rd-harmonic (`2 2/3'` = `3 * f0`) ping.
///
/// # Synthesis rationale
/// - **Sustained base**: identical `888400000` drawbar tonewheel bank + key
///   click from [`gm_017_drawbar_organ`] (`6 ms` attack, `18 ms` release).
/// - **Harmonic percussion** ([`damped_sine`]): fast-decaying `3.0 * f0`
///   (`2 2/3'` drawbar, falling back to `2.0 * f0` if `3 * f0` reaches Nyquist)
///   with `damping_rate_per_second = 11.0 s^-1` (`~91 ms` time constant) and
///   a `3 ms` / `15 ms` click-free envelope, layered at `0.34 * velocity` via
///   [`crate::mix`].
pub fn gm_018_percussive_organ(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    const REG: DrawbarRegistration = DrawbarRegistration {
        drawbars: [8, 8, 8, 4, 0, 0, 0, 0, 0],
        target_peak: 0.64,
        attack_seconds: 0.006,
        release_seconds: 0.018,
        click_amplitude: 0.05,
    };
    let base = render_drawbar_registration(frequency_hz, velocity, REG, frames, sample_rate)?;

    let nyquist = sample_rate.get() as f64 / 2.0;
    let perc_hz = if 3.0 * frequency_hz < nyquist {
        Some(3.0 * frequency_hz)
    } else if 2.0 * frequency_hz < nyquist {
        Some(2.0 * frequency_hz)
    } else {
        None
    };

    let Some(perc_hz) = perc_hz else {
        return Ok(base);
    };

    let perc_raw = damped_sine(DampedSineSpec {
        frequency_hz: perc_hz,
        // Fast B-3 percussion decay (~91 ms time constant, >20 dB drop in 210 ms).
        damping_rate_per_second: 11.0,
        amplitude: sample_from_f64(0.34 * velocity)?,
        phase_cycles: 0.0,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;

    let perc_env = attack_sustain_release_envelope(frames, sample_rate, 0.003, 1.0, 0.015)?;
    let perc = control_gain(&perc_raw, FramePosition::new(0), &perc_env)
        .map_err(|_| GmPresetError::DspFailure)?;

    mix_mono(&[(base, 1.0), (perc, 1.0)])
}

/// GM Program 19: **Rock Organ**.
///
/// # Target instrument characteristics
/// Classic rock Hammond B-3 with all 9 drawbars pulled full (`888888888`),
/// pushed into warm tube overdrive and spun through a fast-setting Leslie
/// rotary speaker cabinet.
///
/// # Synthesis rationale
/// 1. **Full drawbar bank** ([`additive_with_amplitude`]): `888888888`
///    registration across all 9 ratios (`0.5..8.0`) with `8 ms` attack, `18 ms`
///    release, and subtle key click.
/// 2. **Light overdrive** ([`distortion`]): `WaveshaperKind::Tanh`, `drive =
///    2.2`, warm cabinet `tone = 0.62` (`~6 kHz`), `mix = 0.70`, `2x` sinc
///    oversampling. Because `tanh` is strictly increasing, output amplitude
///    stays monotonic in `velocity`.
/// 3. **Fast rotary speaker** ([`rotary_speaker`]): fast-leaning Leslie
///    tremolo rates (`horn = 6.2 Hz`, `drum = 5.4 Hz`, `ramp = 0.25 s`,
///    `crossover = 800 Hz`, `depth = 1.0 ms`, `am_depth = 0.48`, `mix = 0.90`),
///    followed by a `12 ms` tail fade so the delay buffer closes cleanly.
pub fn gm_019_rock_organ(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    const REG: DrawbarRegistration = DrawbarRegistration {
        drawbars: [8, 8, 8, 8, 8, 8, 8, 8, 8],
        target_peak: 0.65,
        attack_seconds: 0.008,
        release_seconds: 0.018,
        click_amplitude: 0.05,
    };
    let dry = render_drawbar_registration(frequency_hz, velocity, REG, frames, sample_rate)?;

    let driven = distortion(
        &dry,
        DistortionSpec {
            kind: WaveshaperKind::Tanh,
            // Warm rock-organ preamp crunch without heavy limiting.
            drive: 2.2,
            // Smooth ~6 kHz post-drive cabinet low-pass.
            tone: 0.62,
            mix: 0.70,
            oversample_factor: 2,
            sample_rate,
        },
    )
    .map_err(|_| GmPresetError::DspFailure)?;

    let nyquist = sample_rate.get() as f64 / 2.0;
    let rotary = rotary_speaker(
        &driven,
        RotarySpeakerSpec {
            // Fast-leaning Leslie horn (~372 RPM) and drum (~324 RPM).
            horn_rate_hz: 6.2_f64.min(nyquist * 0.4),
            drum_rate_hz: 5.4_f64.min(nyquist * 0.4),
            // Brisk 250 ms spin-up so fast rotary motion engages within short notes.
            ramp_seconds: 0.25,
            crossover_hz: 800.0_f64.min(nyquist * 0.8),
            depth_seconds: 0.001_0,
            am_depth: 0.48,
            mix: 0.90,
            sample_rate,
        },
    )
    .map_err(|_| GmPresetError::DspFailure)?;

    apply_tail_release_fade(&rotary, 0.012, sample_rate)
}

/// GM Program 20: **Church Organ**.
///
/// # Target instrument characteristics
/// Traditional pipe organ Principal chorus (`8' Principal`, `4' Octave`,
/// `2' Superoctave`, plus bright `Mixture` ranks) speaking slowly as air fills
/// the pipes, enveloped by long reverberation in a large stone sanctuary.
///
/// # Synthesis rationale
/// - **Principal + Mixture pipes** ([`additive_with_amplitude`]): octave
///   principal chorus at ratios `1.0` (`8'`, weight `1.00`), `2.0` (`4'`,
///   `0.78`), `4.0` (`2'`, `0.58`) topped with bright Mixture ranks at `3.0`
///   (`0.26`), `6.0` (`0.18`), and `8.0` (`0.14`).
/// - **Slow pipe speech**: `110 ms` linear swell attack and `45 ms` release.
/// - **Cathedral space** ([`fdn_reverb`]): `3.2 s` T60, `size = 0.85`,
///   `damping = 0.30`, `mix = 0.45`, followed by a `20 ms` final click-free
///   release fade.
pub fn gm_020_church_organ(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    const PRINCIPAL_CHORUS: [(f64, f64); 6] = [
        (1.0, 1.00), // 8' Principal
        (2.0, 0.78), // 4' Octave
        (4.0, 0.58), // 2' Superoctave
        (3.0, 0.26), // 2 2/3' Twelfth / Mixture
        (6.0, 0.18), // 1 1/3' Mixture
        (8.0, 0.14), // 1' Mixture
    ];

    let pipes = render_additive_organ_voice(
        frequency_hz,
        velocity,
        0.68,
        &PRINCIPAL_CHORUS,
        // Slow 110 ms windchest speech swell.
        0.110,
        1.0,
        0.045,
        frames,
        sample_rate,
    )?;

    let hall = fdn_reverb(
        &pipes,
        FdnReverbSpec {
            // Spacious cathedral reverberation time (T60 = 3.2 s).
            decay_seconds: 3.2,
            damping: 0.30,
            size: 0.85,
            mix: 0.45,
            sample_rate,
        },
    )
    .map_err(|_| GmPresetError::DspFailure)?;

    apply_tail_release_fade(&hall, 0.020, sample_rate)
}

/// GM Program 21: **Reed Organ** (harmonium / pump organ).
///
/// # Target instrument characteristics
/// A foot-pumped harmonium / parlor reed organ produces a modest, warm,
/// fundamental-centered free-reed tone that blooms slowly as bellows pressure
/// rises, accompanied by a faint, continuous breathy air rush through the reed
/// chambers.
///
/// # Synthesis rationale
/// - **Reed bank** ([`additive_with_amplitude`]): subdued 6-partial spectrum
///   centered on the fundamental (`[1.00, 0.38, 0.26, 0.11, 0.08, 0.04]`) with
///   a slow swelling `130 ms` attack (`curve = 1.4`) and `35 ms` release.
/// - **Bellows breath** ([`noise_band`]): sustained undamped bandpass air hiss
///   (`1.4 kHz`, `Q = 1.4`, `damping = 0.0`, `seed = 1021`, `0.025 * velocity`)
///   shaped by the same bellows ASR envelope and mixed via [`crate::mix`].
pub fn gm_021_reed_organ(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    const REED_HARMONICS: [(f64, f64); 6] = [
        (1.0, 1.00),
        (2.0, 0.38),
        (3.0, 0.26),
        (4.0, 0.11),
        (5.0, 0.08),
        (6.0, 0.04),
    ];

    let reeds = render_additive_organ_voice(
        frequency_hz,
        velocity,
        0.70,
        &REED_HARMONICS,
        // Slow 130 ms convex bellows swell.
        0.130,
        1.4,
        0.035,
        frames,
        sample_rate,
    )?;

    let nyquist = sample_rate.get() as f64 / 2.0;
    let raw_breath = noise_band(NoiseBandSpec {
        center_frequency_hz: 1_400.0_f64.min(nyquist * 0.75),
        q: 1.4,
        // Undamped continuous air flow through the harmonium reeds.
        damping_rate_per_second: 0.0,
        seed: 1_021,
        amplitude: sample_from_f64(0.025 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;

    let breath_env = attack_sustain_release_envelope(frames, sample_rate, 0.130, 1.4, 0.035)?;
    let breath = control_gain(&raw_breath, FramePosition::new(0), &breath_env)
        .map_err(|_| GmPresetError::DspFailure)?;

    mix_mono(&[(reeds, 1.0), (breath, 1.0)])
}

/// Fixed musette reed detune half-spread in cents for [`gm_022_accordion`].
///
/// `±14.0 cents` (`28 cents` total spread, `~7.1 Hz` beat rate at `440 Hz`)
/// sits in the classic French/Italian musette wet-tuning range (`±10..25 cents`).
const ACCORDION_MUSETTE_DETUNE_CENTS: f64 = 14.0;

/// GM Program 22: **Accordion** (musette).
///
/// # Target instrument characteristics
/// A French/Italian musette accordion pairs multiple free-reed banks detuned
/// symmetrically (`±10–25 cents`) to create lush, singing beating shimmer,
/// driven by hand-pumped bellows with a moderately slow onset.
///
/// # Synthesis rationale
/// - **Musette reed pair** ([`additive_with_amplitude`]): two identical bright
///   8-harmonic free-reed banks (`[1.00, 0.72, 0.56, 0.36, 0.28, 0.18, 0.14,
///   0.09]`) tuned to `f0 * 2^(±14/1200)` (`±14.0 cents` fixed detune), shaped
///   with a `65 ms` bellows attack and `25 ms` release, mixed equally.
/// - **Bellows air** ([`noise_band`]): faint sustained air rush (`1.8 kHz`,
///   `Q = 1.5`, `seed = 1022`, `0.015 * velocity`) under the same ASR envelope.
pub fn gm_022_accordion(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    const ACCORDION_HARMONICS: [(f64, f64); 8] = [
        (1.0, 1.00),
        (2.0, 0.72),
        (3.0, 0.56),
        (4.0, 0.36),
        (5.0, 0.28),
        (6.0, 0.18),
        (7.0, 0.14),
        (8.0, 0.09),
    ];

    let nyquist = sample_rate.get() as f64 / 2.0;
    let ratio = 2.0_f64.powf(ACCORDION_MUSETTE_DETUNE_CENTS / 1_200.0);
    let low_hz = frequency_hz / ratio;
    let high_hz = (frequency_hz * ratio).min(nyquist * 0.999);

    let reed_low = render_additive_organ_voice(
        low_hz,
        velocity,
        0.38,
        &ACCORDION_HARMONICS,
        0.065,
        1.1,
        0.025,
        frames,
        sample_rate,
    )?;
    let reed_high = render_additive_organ_voice(
        high_hz,
        velocity,
        0.38,
        &ACCORDION_HARMONICS,
        0.065,
        1.1,
        0.025,
        frames,
        sample_rate,
    )?;

    let raw_air = noise_band(NoiseBandSpec {
        center_frequency_hz: 1_800.0_f64.min(nyquist * 0.75),
        q: 1.5,
        damping_rate_per_second: 0.0,
        seed: 1_022,
        amplitude: sample_from_f64(0.015 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;
    let air_env = attack_sustain_release_envelope(frames, sample_rate, 0.065, 1.1, 0.025)?;
    let air = control_gain(&raw_air, FramePosition::new(0), &air_env)
        .map_err(|_| GmPresetError::DspFailure)?;

    mix_mono(&[(reed_low, 1.0), (reed_high, 1.0), (air, 1.0)])
}

/// GM Program 23: **Harmonica**.
///
/// # Target instrument characteristics
/// A mouth-blown free-reed instrument with strong, rounded lower/midrange
/// harmonics (cupped hands and oral cavity soften harsh upper partials),
/// audible breath noise, and gentle expressive vibrato (~5 Hz).
///
/// # Synthesis rationale
/// - **Vibrato free-reed stack** ([`vibrato_atom`]): sums 7 phase-locked
///   harmonic partials (`[1.00, 0.85, 0.65, 0.42, 0.22, 0.11, 0.05]`) sharing
///   gentle pitch vibrato (`rate = 5.2 Hz`, `depth = 0.008` ≈ `±13.8 cents`,
///   clamped safely below Nyquist).
/// - **Breath noise** ([`noise_band`]): thin sustained breath hiss (`2.4 kHz`,
///   `Q = 1.6`, `seed = 1023`, `0.045 * velocity`).
/// - **Envelope** ([`control_gain`]): `35 ms` breath onset and `22 ms` release
///   applied cleanly to the combined reed + breath signal.
pub fn gm_023_harmonica(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    const HARMONICA_PARTIALS: [(f64, f64); 7] = [
        (1.0, 1.00),
        (2.0, 0.85),
        (3.0, 0.65),
        (4.0, 0.42),
        (5.0, 0.22),
        (6.0, 0.11),
        (7.0, 0.05),
    ];

    let nyquist = sample_rate.get() as f64 / 2.0;
    // Gentle ~±13.8 cent vocal/hand vibrato, clamped so peak frequency stays < Nyquist.
    let base_depth = 0.008_f64
        .min(((nyquist / frequency_hz) - 1.0) * 0.5)
        .max(0.0);

    let active: Vec<(f64, f64)> = HARMONICA_PARTIALS
        .iter()
        .copied()
        .filter(|&(ratio, _)| ratio * frequency_hz * (1.0 + base_depth) < nyquist)
        .collect();
    let weight_sum: f64 = active.iter().map(|&(_, w)| w).sum();
    if weight_sum <= 0.0 {
        return Err(GmPresetError::InvalidFrequency);
    }

    let mut layers = Vec::with_capacity(active.len() + 1);
    for (ratio, weight) in active {
        let partial = vibrato_atom(VibratoAtomSpec {
            frequency_hz: ratio * frequency_hz,
            damping_rate_per_second: 0.0,
            vibrato_rate_hz: 5.2,
            vibrato_depth: base_depth,
            vibrato_phase_cycles: 0.0,
            amplitude: sample_from_f64(0.70 * velocity * (weight / weight_sum))?,
            phase_cycles: 0.0,
            frames,
            sample_rate,
        })
        .map_err(|_| GmPresetError::DspFailure)?;
        layers.push((partial, 1.0));
    }

    let breath = noise_band(NoiseBandSpec {
        center_frequency_hz: 2_400.0_f64.min(nyquist * 0.75),
        q: 1.6,
        damping_rate_per_second: 0.0,
        seed: 1_023,
        amplitude: sample_from_f64(0.045 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;
    layers.push((breath, 1.0));

    let combined = mix_mono(&layers)?;
    let env = attack_sustain_release_envelope(frames, sample_rate, 0.035, 1.0, 0.022)?;
    control_gain(&combined, FramePosition::new(0), &env).map_err(|_| GmPresetError::DspFailure)
}

/// Tight dry detune half-spread in cents for [`gm_024_tango_accordion`].
///
/// Bandoneons are tuned dry ("senza musette"), much tighter than French
/// accordion musette (`±3.5 cents` vs `±14.0 cents`).
const BANDONEON_DETUNE_CENTS: f64 = 3.5;

/// GM Program 24: **Tango Accordion** (bandoneon).
///
/// # Target instrument characteristics
/// An Argentine bandoneon has a drier, harder, more incisive free-reed sound
/// than a musette accordion: tight unison tuning, crisp fast bellows attack,
/// prominent upper harmonics, and characteristic octave-coupled reed ranks
/// (`8'` + `4'` octave with subtle `16'` weight).
///
/// # Synthesis rationale
/// - **Dry `8'` reed pair** ([`additive_with_amplitude`]): bright, hard
///   10-harmonic reed banks detuned tightly by `±3.5 cents` (vs `±14 cents` on
///   [`gm_022_accordion`]).
/// - **Octave reed rank** (`4'` = `2 * f0` bright harmonics + subtle `16'` =
///   `0.5 * f0` reinforcement) layered via [`crate::mix`].
/// - **Sharp articulation**: crisp `12 ms` attack (vs `65 ms` on Accordion)
///   and `15 ms` click-free release fade.
pub fn gm_024_tango_accordion(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    // Harder, drier upper-harmonic reed spectrum than musette Accordion.
    const MAIN_REED_HARMONICS: [(f64, f64); 10] = [
        (1.0, 1.00),
        (2.0, 0.86),
        (3.0, 0.74),
        (4.0, 0.58),
        (5.0, 0.46),
        (6.0, 0.36),
        (7.0, 0.28),
        (8.0, 0.22),
        (9.0, 0.16),
        (10.0, 0.12),
    ];

    // Coupled 4' upper-octave reed rank + subtle 16' sub-octave body.
    const OCTAVE_REED_RANK: [(f64, f64); 6] = [
        (0.5, 0.25),
        (2.0, 0.85),
        (4.0, 0.62),
        (6.0, 0.44),
        (8.0, 0.30),
        (10.0, 0.20),
    ];

    let nyquist = sample_rate.get() as f64 / 2.0;
    let ratio = 2.0_f64.powf(BANDONEON_DETUNE_CENTS / 1_200.0);
    let low_hz = frequency_hz / ratio;
    let high_hz = (frequency_hz * ratio).min(nyquist * 0.999);

    let main_low = render_additive_organ_voice(
        low_hz,
        velocity,
        0.28,
        &MAIN_REED_HARMONICS,
        0.012,
        1.0,
        0.015,
        frames,
        sample_rate,
    )?;
    let main_high = render_additive_organ_voice(
        high_hz,
        velocity,
        0.28,
        &MAIN_REED_HARMONICS,
        0.012,
        1.0,
        0.015,
        frames,
        sample_rate,
    )?;
    let octave_rank = render_additive_organ_voice(
        frequency_hz,
        velocity,
        0.26,
        &OCTAVE_REED_RANK,
        0.012,
        1.0,
        0.015,
        frames,
        sample_rate,
    )?;

    mix_mono(&[(main_low, 1.0), (main_high, 1.0), (octave_rank, 1.0)])
}

#[cfg(test)]
mod tests {
    use super::super::test_helpers::{rms_slice, sample_rate};
    use super::*;
    use crate::analysis::{AnalysisWindow, spectrum};
    use functone_core::PositionedAudio;

    #[test]
    fn drawbar_organ_spectrum_contains_drawbar_ratio_peaks() {
        let rate = sample_rate();
        let fft_size = 16_384_usize;
        let frames = FrameCount::new(fft_size as u64);
        let f0 = 440.0;
        let bin_hz = rate.get() as f64 / fft_size as f64;

        let buf = gm_017_drawbar_organ(f0, 0.8, frames, rate).unwrap();
        let spec = spectrum(
            &PositionedAudio::new(FramePosition::new(0), buf).unwrap(),
            rate,
            0,
            None,
            fft_size,
            AnalysisWindow::PeriodicHann,
        )
        .unwrap();

        let band_peak = |center_hz: f64, half_width_hz: f64| -> f64 {
            let lo = ((center_hz - half_width_hz) / bin_hz).floor().max(0.0) as usize;
            let hi = ((center_hz + half_width_hz) / bin_hz)
                .ceil()
                .min((spec.magnitudes.len() - 1) as f64) as usize;
            spec.magnitudes[lo..=hi]
                .iter()
                .copied()
                .fold(0.0_f64, f64::max)
        };

        // Non-drawbar background floor midpoint between drawbar partials (e.g. 550 Hz).
        let floor_mag = band_peak(550.0, 20.0);

        for &ratio in &[0.5, 1.0, 1.5, 2.0] {
            let peak_mag = band_peak(ratio * f0, 12.0);
            assert!(
                peak_mag > floor_mag * 20.0 && peak_mag > 0.02,
                "expected clear drawbar peak at {ratio}x ({} Hz): peak={peak_mag:.5}, floor={floor_mag:.5}",
                ratio * f0
            );
        }
    }

    #[test]
    fn percussive_organ_high_harmonic_decays_faster_than_drawbar_organ() {
        let rate = sample_rate();
        let frames = FrameCount::new(28_800); // 0.6 s
        let f0 = 440.0;
        let fft_size = 4_096_usize;
        let bin_hz = rate.get() as f64 / fft_size as f64;

        let drawbar = gm_017_drawbar_organ(f0, 0.8, frames, rate).unwrap();
        let perc = gm_018_percussive_organ(f0, 0.8, frames, rate).unwrap();

        let band_energy = |buf: &AudioBuffer, start: usize, lo_hz: f64, hi_hz: f64| -> f64 {
            let slice = buf.channel(0).unwrap()[start..start + fft_size].to_vec();
            let seg = AudioBuffer::from_channels(vec![slice]).unwrap();
            let spec = spectrum(
                &PositionedAudio::new(FramePosition::new(0), seg).unwrap(),
                rate,
                0,
                None,
                fft_size,
                AnalysisWindow::PeriodicHann,
            )
            .unwrap();
            let lo = (lo_hz / bin_hz).floor() as usize;
            let hi = (hi_hz / bin_hz).ceil() as usize;
            spec.magnitudes[lo..=hi].iter().map(|&m| m * m).sum()
        };

        let early_start = 480_usize; // 10 ms
        let late_start = 16_800_usize; // 350 ms

        // Measure upper-harmonic energy (2.5 * f0 .. 4.0 * f0, capturing the 3rd-harmonic percussion).
        let drawbar_early_hi = band_energy(&drawbar, early_start, 2.5 * f0, 4.0 * f0);
        let drawbar_late_hi = band_energy(&drawbar, late_start, 2.5 * f0, 4.0 * f0);
        let perc_early_hi = band_energy(&perc, early_start, 2.5 * f0, 4.0 * f0);
        let perc_late_hi = band_energy(&perc, late_start, 2.5 * f0, 4.0 * f0);

        // Also compare total upper-harmonic band (>= 1.8 * f0) decay ratio.
        let drawbar_ratio = band_energy(&drawbar, late_start, 1.8 * f0, 4.0 * f0)
            / band_energy(&drawbar, early_start, 1.8 * f0, 4.0 * f0);
        let perc_ratio = band_energy(&perc, late_start, 1.8 * f0, 4.0 * f0)
            / band_energy(&perc, early_start, 1.8 * f0, 4.0 * f0);

        assert!(
            perc_early_hi > drawbar_early_hi * 10.0,
            "Percussive Organ should have strong early 3x harmonic energy: perc={perc_early_hi:.6}, drawbar={drawbar_early_hi:.6}"
        );
        assert!(
            perc_late_hi < perc_early_hi * 0.05,
            "Percussive Organ 3x harmonic should decay rapidly: early={perc_early_hi:.6}, late={perc_late_hi:.6}"
        );
        assert!(
            perc_ratio < drawbar_ratio * 0.4,
            "expected Percussive Organ upper-harmonic late/early ratio ({perc_ratio:.4}) << Drawbar ({drawbar_ratio:.4}, drawbar_late_hi={drawbar_late_hi:.6})"
        );
    }

    #[test]
    fn accordion_splits_fundamental_into_two_close_musette_peaks() {
        let rate = sample_rate();
        let fft_size = 65_536_usize; // ~1.365 s -> 0.732 Hz bin spacing
        let frames = FrameCount::new(fft_size as u64);
        let f0 = 440.0;
        let bin_hz = rate.get() as f64 / fft_size as f64;

        let acc = gm_022_accordion(f0, 0.8, frames, rate).unwrap();
        let spec = spectrum(
            &PositionedAudio::new(FramePosition::new(0), acc).unwrap(),
            rate,
            0,
            None,
            fft_size,
            AnalysisWindow::PeriodicHann,
        )
        .unwrap();

        let lo_bin = (430.0 / bin_hz).floor() as usize;
        let mid_bin = (f0 / bin_hz).round() as usize;
        let hi_bin = (450.0 / bin_hz).ceil() as usize;

        let (left_bin, left_mag) = (lo_bin..mid_bin)
            .map(|b| (b, spec.magnitudes[b]))
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .unwrap();
        let (right_bin, right_mag) = ((mid_bin + 1)..=hi_bin)
            .map(|b| (b, spec.magnitudes[b]))
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .unwrap();
        let valley_mag = spec.magnitudes[mid_bin];

        assert!(
            left_bin < mid_bin - 2 && right_bin > mid_bin + 2,
            "expected musette peaks straddling 440 Hz (bin {mid_bin}): left={left_bin}, right={right_bin}"
        );
        assert!(
            valley_mag < 0.4 * left_mag.min(right_mag),
            "expected deep valley between Accordion musette peaks: left={left_mag:.5}, valley={valley_mag:.5}, right={right_mag:.5}"
        );
    }

    #[test]
    fn church_organ_rises_slower_than_drawbar_organ() {
        let rate = sample_rate();
        let frames = FrameCount::new(24_000); // 0.5 s
        let f0 = 261.625_565_300_598_6; // C4

        let drawbar = gm_017_drawbar_organ(f0, 0.8, frames, rate).unwrap();
        let church = gm_020_church_organ(f0, 0.8, frames, rate).unwrap();

        // Compute short-window RMS envelope (4 ms window, 1 ms hop) to measure rise time
        // cleanly without carrier-phase zero-crossing jitter.
        let win = 192_usize; // 4 ms
        let hop = 48_usize; // 1 ms
        let half_peak_ms = |buf: &AudioBuffer| -> f64 {
            let ch = buf.channel(0).unwrap();
            let mut env = Vec::new();
            let mut pos = 0_usize;
            while pos + win <= ch.len() {
                env.push(rms_slice(&ch[pos..pos + win]));
                pos += hop;
            }
            let max_env = env.iter().copied().fold(0.0_f64, f64::max);
            assert!(max_env > 0.0);
            let idx = env
                .iter()
                .position(|&v| v >= 0.5 * max_env)
                .expect("envelope must reach half its peak");
            idx as f64 * (hop as f64 / rate.get() as f64) * 1_000.0
        };

        let drawbar_ms = half_peak_ms(&drawbar);
        let church_ms = half_peak_ms(&church);

        assert!(
            church_ms > drawbar_ms * 3.0,
            "expected Church Organ half-peak rise time ({church_ms:.1} ms) >> Drawbar Organ ({drawbar_ms:.1} ms)"
        );
    }

    #[test]
    fn all_organ_presets_fade_cleanly_at_boundaries() {
        let rate = sample_rate();
        let frames = FrameCount::new(14_400); // 300 ms
        let f0 = 329.627_556_912_869_9; // E4

        let organs: [(&str, AudioBuffer); 8] = [
            (
                "gm_017_drawbar_organ",
                gm_017_drawbar_organ(f0, 0.8, frames, rate).unwrap(),
            ),
            (
                "gm_018_percussive_organ",
                gm_018_percussive_organ(f0, 0.8, frames, rate).unwrap(),
            ),
            (
                "gm_019_rock_organ",
                gm_019_rock_organ(f0, 0.8, frames, rate).unwrap(),
            ),
            (
                "gm_020_church_organ",
                gm_020_church_organ(f0, 0.8, frames, rate).unwrap(),
            ),
            (
                "gm_021_reed_organ",
                gm_021_reed_organ(f0, 0.8, frames, rate).unwrap(),
            ),
            (
                "gm_022_accordion",
                gm_022_accordion(f0, 0.8, frames, rate).unwrap(),
            ),
            (
                "gm_023_harmonica",
                gm_023_harmonica(f0, 0.8, frames, rate).unwrap(),
            ),
            (
                "gm_024_tango_accordion",
                gm_024_tango_accordion(f0, 0.8, frames, rate).unwrap(),
            ),
        ];

        for (name, buf) in organs {
            let ch = buf.channel(0).unwrap();
            let first = ch.first().unwrap().to_f64().abs();
            let last = ch.last().unwrap().to_f64().abs();
            assert!(first < 0.02, "{name} starts abruptly: first={first}");
            assert!(last < 0.02, "{name} ends abruptly: last={last}");
        }
    }
}
