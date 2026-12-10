//! General MIDI Series 8: Brass family (Programs 57–64).
//!
//! Acoustic and synthesized brass timbres characterized by **velocity-dependent
//! dynamic brightness**: stronger blowing (`velocity` closer to `1.0`) both
//! raises overall level and flattens the harmonic rolloff exponent so upper
//! partials grow super-linearly while keeping every individual partial—and
//! thus output RMS and peak—strictly monotonic in `velocity`.
//!
//! All sustained presets in this module apply explicit click-free attack and
//! release fades.

use super::{
    GmPresetError, attack_sustain_release_envelope, linear_attack_envelope, mix_mono,
    sample_from_f64, silence_if_empty_or_zero, validate_note,
};
use crate::{
    AdditiveSpec, BiquadKind, BiquadSpec, ControlSignal, HarmonicStackSpec, ModulatedDelaySpec,
    ResonatorBankSpec, ResonatorMode, SinePartial, additive_with_amplitude, biquad, control_gain,
    harmonic_stack, modulated_delay, resonator_bank,
};
use functone_core::{AudioBuffer, FrameCount, FramePosition, PositionedAudio, SampleRate};

#[derive(Clone, Copy)]
struct DynamicBrassVoice {
    /// Inclusive partial range `start_partial..=end_partial` (`>= 1`).
    start_partial: usize,
    end_partial: usize,
    /// Rolloff exponent at `velocity -> 0.0` (darker soft blowing).
    rolloff_soft: f64,
    /// Rolloff exponent at `velocity = 1.0` (brighter forte blowing; `<= rolloff_soft`).
    rolloff_loud: f64,
    /// Scale multiplier applied to partial 1 (e.g. `1.0` normal, `< 1.0` muted, `> 1.0` tuba/horn).
    fundamental_scale: f64,
    /// Scale multiplier applied to partial 2.
    second_partial_scale: f64,
    /// Target peak ceiling at `velocity = 1.0` (normalized against the fixed `rolloff_loud` sum
    /// so every partial increases strictly monotonically with `velocity`).
    max_velocity_peak: f64,
    attack_seconds: f64,
    attack_curve: f64,
    release_seconds: f64,
    phase_cycles: f64,
}

/// Renders a brass harmonic tier whose spectral rolloff brightens dynamically
/// with `velocity`: `rolloff(v) = rolloff_soft - (rolloff_soft - rolloff_loud) * v`.
///
/// Normalizing against the fixed `rolloff_loud` sum (independent of `v`)
/// guarantees that every partial amplitude `a_k(v) ∝ v / k^rolloff(v)` grows
/// strictly monotonically with `velocity`, with upper partials growing faster
/// than the fundamental so spectral centroid rises with blowing force.
fn render_dynamic_brass_voice(
    frequency_hz: f64,
    velocity: f64,
    spec: DynamicBrassVoice,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    let nyquist = sample_rate.get() as f64 / 2.0;
    let rolloff = spec.rolloff_soft - (spec.rolloff_soft - spec.rolloff_loud) * velocity;

    let partial_scale = |k: usize| -> f64 {
        if k == 1 {
            spec.fundamental_scale
        } else if k == 2 {
            spec.second_partial_scale
        } else {
            1.0
        }
    };

    // Fixed L1 normalization constant at `velocity = 1.0` (`rolloff_loud`) keeps headroom safe
    // while preserving strict monotonicity of every partial with respect to `velocity`.
    let mut loud_sum = 0.0_f64;
    for k in spec.start_partial..=spec.end_partial {
        let hz = k as f64 * frequency_hz;
        if hz >= nyquist {
            break;
        }
        loud_sum += partial_scale(k) / (k as f64).powf(spec.rolloff_loud);
    }
    if loud_sum <= 0.0 {
        let len = usize::try_from(frames.get()).map_err(|_| GmPresetError::Allocation)?;
        return AudioBuffer::silence(1, len).map_err(|_| GmPresetError::Allocation);
    }

    let mut partials = Vec::new();
    for k in spec.start_partial..=spec.end_partial {
        let hz = k as f64 * frequency_hz;
        if hz >= nyquist {
            break;
        }
        let weight = partial_scale(k) / (k as f64).powf(rolloff);
        let amp = spec.max_velocity_peak * velocity * (weight / loud_sum);
        partials.push(SinePartial {
            frequency_hz: hz,
            amplitude: sample_from_f64(amp)?,
            phase_cycles: spec.phase_cycles,
        });
    }

    let env = attack_sustain_release_envelope(
        frames,
        sample_rate,
        spec.attack_seconds,
        spec.attack_curve,
        spec.release_seconds,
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

/// Blends a single broad brass-bell formant resonance ([`resonator_bank`])
/// thinly alongside the dry signal.
fn add_bell_formant(
    dry: &AudioBuffer,
    formant_hz: f64,
    damping_rate_per_second: f64,
    mode_amp: f64,
    wet_mix: f64,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    let nyquist = sample_rate.get() as f64 / 2.0;
    if formant_hz >= nyquist {
        return Ok(dry.clone());
    }
    let res = resonator_bank(
        dry,
        &ResonatorBankSpec {
            modes: vec![ResonatorMode {
                frequency_hz: formant_hz,
                damping_rate_per_second,
                amplitude: mode_amp,
            }],
            sample_rate,
        },
    )
    .map_err(|_| GmPresetError::DspFailure)?;
    mix_mono(&[(dry.clone(), 1.0 - wet_mix), (res, wet_mix)])
}

fn apply_tail_release_fade(
    buffer: &AudioBuffer,
    release_seconds: f64,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    let frames = FrameCount::new(buffer.frame_count() as u64);
    let env = attack_sustain_release_envelope(frames, sample_rate, 0.0, 1.0, release_seconds)?;
    control_gain(buffer, FramePosition::new(0), &env).map_err(|_| GmPresetError::DspFailure)
}

/// GM Program 57: **Trumpet**.
///
/// # Target instrument characteristics
/// Solo Bb orchestral / jazz trumpet: bright, cutting brass harmonic series
/// whose brilliance increases dynamically with blowing force (`velocity`),
/// colored by a brass bell formant around `1200 Hz` and a crisp, bright
/// tongued attack burst.
///
/// # Dynamic brightness & synthesis rationale
/// - **Velocity-sensitive brass core** ([`additive_with_amplitude`]): `14`
///   partials whose spectral rolloff flattens dynamically with `velocity` from
///   `1.95` (soft `pp`) down to `0.80` (brilliant `ff`), with a crisp `20 ms`
///   tongued onset and `25 ms` click-free release.
/// - **Bell formant** ([`resonator_bank`]): broad `1200 Hz` resonance
///   (`damping = 450 s^-1`, `bandwidth ≈ 143 Hz`) blended thinly (`16%`) with
///   the core.
/// - **Tongue-strike brightness** ([`harmonic_stack`]): short bright `10`-partial
///   attack chiff (`rolloff = 0.55`, fast decay `24 s^-1`, `4 ms` ramp) giving
///   authentic brass articulation and an early envelope peak (`~18–25 ms`).
pub fn gm_057_trumpet(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    const CORE: DynamicBrassVoice = DynamicBrassVoice {
        start_partial: 1,
        end_partial: 14,
        // Stronger blowing flattens rolloff from 1.95 (mellow pp) to 0.80 (bright ff).
        rolloff_soft: 1.95,
        rolloff_loud: 0.80,
        fundamental_scale: 1.0,
        second_partial_scale: 1.05,
        max_velocity_peak: 0.64,
        attack_seconds: 0.020,
        attack_curve: 1.0,
        release_seconds: 0.025,
        phase_cycles: 0.0,
    };
    let core = render_dynamic_brass_voice(frequency_hz, velocity, CORE, frames, sample_rate)?;
    let resonated = add_bell_formant(&core, 1_200.0, 450.0, 0.25, 0.16, sample_rate)?;

    // Crisp bright tongue-strike transient peaking in the first ~15 ms.
    let tongue_raw = harmonic_stack(HarmonicStackSpec {
        frequency_hz,
        partials: 10,
        rolloff: 0.55,
        decay_rate_per_second: 24.0,
        // Grows super-linearly with velocity for harder forte brass tonguing.
        amplitude: sample_from_f64(0.14 * velocity * (0.4 + 0.6 * velocity))?,
        phase_cycles: 0.0,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;
    let tongue_env = linear_attack_envelope(frames, sample_rate, 0.004)?;
    let tongue = control_gain(&tongue_raw, FramePosition::new(0), &tongue_env)
        .map_err(|_| GmPresetError::DspFailure)?;

    mix_mono(&[(resonated, 1.0), (tongue, 1.0)])
}

/// GM Program 58: **Trombone**.
///
/// # Target instrument characteristics
/// Tenor slide trombone: darker, broader, weightier brass tone than
/// [`gm_057_trumpet`], with a lower bell resonance around `650 Hz`, dynamic
/// velocity-dependent brassiness, and a smooth legato slide-instrument onset.
///
/// # Dynamic brightness & synthesis rationale
/// - **Dynamic core**: `12` partials with darker rolloff (`2.30` soft → `1.25`
///   loud) and fundamental weight (`1.20`), smooth `55 ms` onset (`curve = 1.2`)
///   and `35 ms` release.
/// - **Lower bell formant** ([`resonator_bank`]): broad `650 Hz` mode
///   (`damping = 320 s^-1`) blended thinly (`18%`).
pub fn gm_058_trombone(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    const CORE: DynamicBrassVoice = DynamicBrassVoice {
        start_partial: 1,
        end_partial: 12,
        // Darker and fuller than Trumpet (2.30..1.25 vs 1.95..0.80).
        rolloff_soft: 2.30,
        rolloff_loud: 1.25,
        fundamental_scale: 1.20,
        second_partial_scale: 1.10,
        max_velocity_peak: 0.72,
        // Smooth slide-brass onset.
        attack_seconds: 0.055,
        attack_curve: 1.2,
        release_seconds: 0.035,
        phase_cycles: 0.0,
    };
    let core = render_dynamic_brass_voice(frequency_hz, velocity, CORE, frames, sample_rate)?;
    add_bell_formant(&core, 650.0, 320.0, 0.28, 0.18, sample_rate)
}

/// GM Program 59: **Tuba**.
///
/// # Target instrument characteristics
/// Orchestral bass tuba: deeply dark, massive conical-bore foundation where
/// the fundamental dominates, upper harmonics are sparse, and the broad air
/// column speaks slowly.
///
/// # Dynamic brightness & synthesis rationale
/// Uses `6` partials with very steep velocity-dependent rolloff (`2.85` soft →
/// `2.10` loud), strong fundamental weight (`1.50`), slow `125 ms` onset
/// (`curve = 1.35`) / `50 ms` release, smoothed by a warm conical-bell
/// [`biquad`] low-pass (`max(550 Hz, 2.5 * f0)` so bass pitches stay very dark
/// while higher test notes retain fundamental clarity).
pub fn gm_059_tuba(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    const CORE: DynamicBrassVoice = DynamicBrassVoice {
        start_partial: 1,
        end_partial: 6,
        // Very dark fundamental-dominated rolloff with modest dynamic brass bloom.
        rolloff_soft: 2.85,
        rolloff_loud: 2.10,
        fundamental_scale: 1.50,
        second_partial_scale: 1.05,
        max_velocity_peak: 0.78,
        // Slow broad tuba air-column startup.
        attack_seconds: 0.125,
        attack_curve: 1.35,
        release_seconds: 0.050,
        phase_cycles: 0.0,
    };
    let core = render_dynamic_brass_voice(frequency_hz, velocity, CORE, frames, sample_rate)?;
    let cutoff = 550.0_f64.max(2.5 * frequency_hz);
    apply_biquad(
        &core,
        BiquadKind::LowPass,
        cutoff,
        core::f64::consts::FRAC_1_SQRT_2,
        0.0,
        sample_rate,
    )
}

/// GM Program 60: **Muted Trumpet** (Harmon mute).
///
/// # Target instrument characteristics
/// Stem-out Harmon muted trumpet: inserting the metal mute cavity inside the
/// bell strongly attenuates the fundamental and low frequencies while creating
/// a sharp, narrow, nasal metallic resonance centered in `1500–2000 Hz`.
///
/// # Nasal resonance construction & dynamic brightness
/// 1. **Muted-fundamental brass source** ([`additive_with_amplitude`]): `14`
///    partials with dynamic rolloff (`1.65` soft → `0.75` loud), with the
///    fundamental attenuated (`fundamental_scale = 0.22`) to reflect acoustic
///    low-frequency choking by the mute chamber (`18 ms` attack / `22 ms`
///    release).
/// 2. **High-pass mute cavity cutoff** ([`biquad`] `HighPass` at `700 Hz`,
///    Butterworth `Q = 1/sqrt(2)`): further suppresses fundamental/low energy
///    below the mute's Helmholtz cutoff.
/// 3. **Narrow `1750 Hz` nasal formant peak**: chains a narrow [`biquad`]
///    `Peaking` filter (`1750 Hz`, `Q = 4.5`, `+12.0 dB`) with a thin parallel
///    [`resonator_bank`] metal-cavity mode (`1780 Hz`, `damping = 380 s^-1`,
///    `22%` blend) to produce the unmistakable buzzing Harmon-mute peak in
///    `1500–2000 Hz`.
pub fn gm_060_muted_trumpet(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    const CORE: DynamicBrassVoice = DynamicBrassVoice {
        start_partial: 1,
        end_partial: 14,
        // Bright dynamic muted harmonics with attenuated fundamental.
        rolloff_soft: 1.65,
        rolloff_loud: 0.75,
        // Harmon mute strongly suppresses the fundamental.
        fundamental_scale: 0.22,
        second_partial_scale: 0.70,
        max_velocity_peak: 0.42,
        attack_seconds: 0.018,
        attack_curve: 1.0,
        release_seconds: 0.022,
        phase_cycles: 0.0,
    };
    let core = render_dynamic_brass_voice(frequency_hz, velocity, CORE, frames, sample_rate)?;

    // High-pass mute cavity cutoff attenuates low frequencies below 700 Hz.
    let hp = apply_biquad(
        &core,
        BiquadKind::HighPass,
        700.0,
        core::f64::consts::FRAC_1_SQRT_2,
        0.0,
        sample_rate,
    )?;

    // Narrow +12 dB nasal Harmon-mute peak centered at 1750 Hz (1500..2000 Hz band).
    let nasal = apply_biquad(&hp, BiquadKind::Peaking, 1_750.0, 4.5, 12.0, sample_rate)?;
    add_bell_formant(&nasal, 1_780.0, 380.0, 0.28, 0.22, sample_rate)
}

/// GM Program 61: **French Horn**.
///
/// # Target instrument characteristics
/// Orchestral French horn: dark, warm, noble, and velvety—dominated by the
/// fundamental and lower harmonics, softened by the player's right hand inside
/// the bell, with a gentle, rounded onset (`~80 ms`).
///
/// # Dynamic brightness & synthesis rationale
/// - **Warm lower-harmonic core**: `9` partials with dark dynamic rolloff
///   (`2.35` soft → `1.50` loud) and reinforced 1st/2nd harmonics (`1.25`,
///   `1.15`), soft `80 ms` attack (`curve = 1.3`) and `40 ms` release.
/// - **Hand-in-bell muffling** ([`biquad`] `LowPass` at `1.15 kHz`): rolls off
///   upper brass edge into the classic round orchestral horn glow.
pub fn gm_061_french_horn(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    const CORE: DynamicBrassVoice = DynamicBrassVoice {
        start_partial: 1,
        end_partial: 9,
        // Warm, dark horn rolloff with gentle velocity brassiness.
        rolloff_soft: 2.35,
        rolloff_loud: 1.50,
        fundamental_scale: 1.25,
        second_partial_scale: 1.15,
        max_velocity_peak: 0.74,
        // Soft, rounded horn onset.
        attack_seconds: 0.080,
        attack_curve: 1.3,
        release_seconds: 0.040,
        phase_cycles: 0.0,
    };
    let core = render_dynamic_brass_voice(frequency_hz, velocity, CORE, frames, sample_rate)?;
    apply_biquad(
        &core,
        BiquadKind::LowPass,
        1_150.0,
        core::f64::consts::FRAC_1_SQRT_2,
        0.0,
        sample_rate,
    )
}

/// GM Program 62: **Brass Section**.
///
/// # Target instrument characteristics
/// Big-band / orchestral brass section playing unison notes: bright trumpet
/// brilliance blended with weighty trombone body across multiple slightly
/// detuned players, blooming brighter dynamically with `velocity`.
///
/// # Dynamic brightness & synthesis rationale
/// Renders `4` detuned voices from the single `frequency_hz` argument:
/// - **2 trumpet-leaning bright voices** at `-7.0` and `+7.0` cents
///   (`12` partials, dynamic rolloff `1.95 -> 0.85`, `32 ms` attack),
/// - **2 trombone-leaning warm voices** at `-4.5` and `+4.5` cents
///   (`10` partials, dynamic rolloff `2.30 -> 1.30`, `48 ms` attack).
///
/// The four voices are mixed together and colored thinly (`14%`) with a
/// `1000 Hz` section bell formant ([`resonator_bank`]).
pub fn gm_062_brass_section(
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
    let detune = |cents: f64| (frequency_hz * 2.0_f64.powf(cents / 1_200.0)).min(nyquist * 0.999);

    const TRUMPET_LAYER: DynamicBrassVoice = DynamicBrassVoice {
        start_partial: 1,
        end_partial: 12,
        rolloff_soft: 1.95,
        rolloff_loud: 0.85,
        fundamental_scale: 1.0,
        second_partial_scale: 1.05,
        max_velocity_peak: 0.22,
        attack_seconds: 0.032,
        attack_curve: 1.1,
        release_seconds: 0.030,
        phase_cycles: 0.0,
    };
    const TROMBONE_LAYER: DynamicBrassVoice = DynamicBrassVoice {
        start_partial: 1,
        end_partial: 10,
        rolloff_soft: 2.30,
        rolloff_loud: 1.30,
        fundamental_scale: 1.20,
        second_partial_scale: 1.10,
        max_velocity_peak: 0.22,
        attack_seconds: 0.048,
        attack_curve: 1.2,
        release_seconds: 0.035,
        phase_cycles: 0.0,
    };

    let tpt_lo = render_dynamic_brass_voice(
        detune(-7.0),
        velocity,
        DynamicBrassVoice {
            phase_cycles: 0.00,
            ..TRUMPET_LAYER
        },
        frames,
        sample_rate,
    )?;
    let tpt_hi = render_dynamic_brass_voice(
        detune(7.0),
        velocity,
        DynamicBrassVoice {
            phase_cycles: 0.37,
            ..TRUMPET_LAYER
        },
        frames,
        sample_rate,
    )?;
    let tbn_lo = render_dynamic_brass_voice(
        detune(-4.5),
        velocity,
        DynamicBrassVoice {
            phase_cycles: 0.19,
            ..TROMBONE_LAYER
        },
        frames,
        sample_rate,
    )?;
    let tbn_hi = render_dynamic_brass_voice(
        detune(4.5),
        velocity,
        DynamicBrassVoice {
            phase_cycles: 0.63,
            ..TROMBONE_LAYER
        },
        frames,
        sample_rate,
    )?;

    let section = mix_mono(&[(tpt_lo, 1.0), (tpt_hi, 1.0), (tbn_lo, 1.0), (tbn_hi, 1.0)])?;
    add_bell_formant(&section, 1_000.0, 420.0, 0.24, 0.14, sample_rate)
}

/// Renders a detuned pair of staggered harmonic tiers simulating an opening
/// analog synth low-pass filter envelope (lower partials enter first; brighter
/// upper tiers bloom open progressively later).
fn render_synth_brass_tiers(
    frequency_hz: f64,
    velocity: f64,
    detune_cents: f64,
    tiers: &[DynamicBrassVoice],
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    let nyquist = sample_rate.get() as f64 / 2.0;
    let lo_hz = frequency_hz / 2.0_f64.powf(detune_cents / 1_200.0);
    let hi_hz = (frequency_hz * 2.0_f64.powf(detune_cents / 1_200.0)).min(nyquist * 0.999);

    let mut layers = Vec::with_capacity(tiers.len() * 2);
    for (idx, &tier) in tiers.iter().enumerate() {
        let phase_a = (idx as f64) * 0.17;
        let phase_b = phase_a + 0.43;
        let a = render_dynamic_brass_voice(
            lo_hz,
            velocity,
            DynamicBrassVoice {
                phase_cycles: phase_a,
                ..tier
            },
            frames,
            sample_rate,
        )?;
        let b = render_dynamic_brass_voice(
            hi_hz,
            velocity,
            DynamicBrassVoice {
                phase_cycles: phase_b,
                ..tier
            },
            frames,
            sample_rate,
        )?;
        layers.push((a, 1.0));
        layers.push((b, 1.0));
    }
    mix_mono(&layers)
}

/// GM Program 63: **Synth Brass 1**.
///
/// # Target instrument characteristics
/// Iconic 1980s analog polysynth brass (Prophet-5 / Oberheim OB-Xa): detuned
/// sawtooth oscillators sweeping open through a rising low-pass filter
/// envelope—so brightness and overall energy peak later than a tongued
/// acoustic trumpet—finished with a light analog chorus.
///
/// # Filter-opening approximation & synthesis rationale
/// Approximates a rising filter cutoff envelope by splitting `16` dynamic
/// sawtooth harmonics across 3 staggered-attack tiers (each detuned `±5.5`
/// cents):
/// - **Low tier** (partials `1..=3`): `35 ms` attack,
/// - **Mid tier** (partials `4..=8`): `95 ms` attack (`curve = 1.4`),
/// - **High tier** (partials `9..=16`): `145 ms` attack (`curve = 1.6`).
///
/// Higher velocity flattens each tier's rolloff dynamically for brighter forte
/// brass stabs. Passed through a shallow `0.70 Hz` [`modulated_delay`] chorus
/// (`mix = 0.30`) and `15 ms` click-free tail fade.
pub fn gm_063_synth_brass_1(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    const TIERS: [DynamicBrassVoice; 3] = [
        // Low body opens first (35 ms).
        DynamicBrassVoice {
            start_partial: 1,
            end_partial: 3,
            rolloff_soft: 1.20,
            rolloff_loud: 0.90,
            fundamental_scale: 1.0,
            second_partial_scale: 1.0,
            max_velocity_peak: 0.22,
            attack_seconds: 0.035,
            attack_curve: 1.1,
            release_seconds: 0.035,
            phase_cycles: 0.0,
        },
        // Brassy mid harmonics open later (95 ms) like a rising VCF envelope.
        DynamicBrassVoice {
            start_partial: 4,
            end_partial: 8,
            rolloff_soft: 1.85,
            rolloff_loud: 0.95,
            fundamental_scale: 1.0,
            second_partial_scale: 1.0,
            max_velocity_peak: 0.16,
            attack_seconds: 0.095,
            attack_curve: 1.4,
            release_seconds: 0.035,
            phase_cycles: 0.0,
        },
        // Bright upper sawtooth sizzle blooms open last (145 ms).
        DynamicBrassVoice {
            start_partial: 9,
            end_partial: 16,
            rolloff_soft: 2.30,
            rolloff_loud: 1.05,
            fundamental_scale: 1.0,
            second_partial_scale: 1.0,
            max_velocity_peak: 0.11,
            attack_seconds: 0.145,
            attack_curve: 1.6,
            release_seconds: 0.035,
            phase_cycles: 0.0,
        },
    ];

    let dry = render_synth_brass_tiers(frequency_hz, velocity, 5.5, &TIERS, frames, sample_rate)?;
    let chorused = modulated_delay(
        &dry,
        ModulatedDelaySpec {
            base_delay_seconds: 0.014,
            depth_seconds: 0.002_4,
            rate_hz: 0.70,
            phase_cycles: 0.0,
            feedback: 0.08,
            mix: 0.30,
            sample_rate,
        },
    )
    .map_err(|_| GmPresetError::DspFailure)?;

    apply_tail_release_fade(&chorused, 0.015, sample_rate)
}

/// GM Program 64: **Synth Brass 2**.
///
/// # Target instrument characteristics
/// Warmer, rounder, slower-blooming analog synth brass pad (CS-80 / warm Juno
/// brass) compared to [`gm_063_synth_brass_1`].
///
/// # Synthesis rationale
/// Uses two slower staggered harmonic tiers (`1..=3` at `85 ms`, `4..=10` at
/// `190 ms`, steeper dynamic rolloff), mellowed through a `2.2 kHz`
/// Butterworth [`biquad`] low-pass and gentle `0.55 Hz` [`modulated_delay`]
/// chorus (`mix = 0.25`) + `18 ms` tail fade.
pub fn gm_064_synth_brass_2(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    const TIERS: [DynamicBrassVoice; 2] = [
        DynamicBrassVoice {
            start_partial: 1,
            end_partial: 3,
            rolloff_soft: 1.50,
            rolloff_loud: 1.15,
            fundamental_scale: 1.15,
            second_partial_scale: 1.0,
            max_velocity_peak: 0.26,
            attack_seconds: 0.085,
            attack_curve: 1.25,
            release_seconds: 0.050,
            phase_cycles: 0.0,
        },
        DynamicBrassVoice {
            start_partial: 4,
            end_partial: 10,
            rolloff_soft: 2.30,
            rolloff_loud: 1.50,
            fundamental_scale: 1.0,
            second_partial_scale: 1.0,
            max_velocity_peak: 0.14,
            attack_seconds: 0.190,
            attack_curve: 1.5,
            release_seconds: 0.050,
            phase_cycles: 0.0,
        },
    ];

    let dry = render_synth_brass_tiers(frequency_hz, velocity, 4.5, &TIERS, frames, sample_rate)?;
    let warm = apply_biquad(
        &dry,
        BiquadKind::LowPass,
        2_200.0,
        core::f64::consts::FRAC_1_SQRT_2,
        0.0,
        sample_rate,
    )?;
    let chorused = modulated_delay(
        &warm,
        ModulatedDelaySpec {
            base_delay_seconds: 0.015,
            depth_seconds: 0.002_0,
            rate_hz: 0.55,
            phase_cycles: 0.0,
            feedback: 0.06,
            mix: 0.25,
            sample_rate,
        },
    )
    .map_err(|_| GmPresetError::DspFailure)?;

    apply_tail_release_fade(&chorused, 0.018, sample_rate)
}

#[cfg(test)]
mod tests {
    use super::super::test_helpers::{rms_slice, sample_rate, spectral_centroid_hz};
    use super::*;
    use crate::analysis::{AnalysisWindow, spectrum};

    #[test]
    fn spectral_centroid_orders_trumpet_above_french_horn() {
        let rate = sample_rate();
        let fft_size = 16_384_usize;
        let frames = FrameCount::new(fft_size as u64);
        let f0 = 261.625_565_300_598_6; // C4

        let trumpet = gm_057_trumpet(f0, 0.8, frames, rate).unwrap();
        let horn = gm_061_french_horn(f0, 0.8, frames, rate).unwrap();

        let trumpet_centroid = spectral_centroid_hz(&trumpet, rate, fft_size);
        let horn_centroid = spectral_centroid_hz(&horn, rate, fft_size);

        assert!(
            trumpet_centroid > horn_centroid,
            "expected Trumpet centroid ({trumpet_centroid:.1} Hz) > French Horn ({horn_centroid:.1} Hz)"
        );
    }

    #[test]
    fn muted_trumpet_attenuates_fundamental_and_boosts_1500_to_2000_hz_relative_to_trumpet() {
        let rate = sample_rate();
        let fft_size = 16_384_usize;
        let frames = FrameCount::new(fft_size as u64);
        let f0 = 440.0; // A4 -> 4th harmonic = 1760 Hz inside 1500..2000 Hz Harmon mute peak
        let bin_hz = rate.get() as f64 / fft_size as f64;

        let trumpet = gm_057_trumpet(f0, 0.8, frames, rate).unwrap();
        let muted = gm_060_muted_trumpet(f0, 0.8, frames, rate).unwrap();

        let relative_band_energy = |buf: &AudioBuffer, lo_hz: f64, hi_hz: f64| -> f64 {
            let spec = spectrum(
                &PositionedAudio::new(FramePosition::new(0), buf.clone()).unwrap(),
                rate,
                0,
                None,
                fft_size,
                AnalysisWindow::PeriodicHann,
            )
            .unwrap();
            let total: f64 = spec.magnitudes.iter().map(|&m| m * m).sum();
            assert!(total > 0.0);
            let lo = (lo_hz / bin_hz).floor().max(0.0) as usize;
            let hi = (hi_hz / bin_hz)
                .ceil()
                .min((spec.magnitudes.len() - 1) as f64) as usize;
            let band: f64 = spec.magnitudes[lo..=hi].iter().map(|&m| m * m).sum();
            band / total
        };

        let trumpet_fund = relative_band_energy(&trumpet, f0 - 25.0, f0 + 25.0);
        let muted_fund = relative_band_energy(&muted, f0 - 25.0, f0 + 25.0);
        let trumpet_nasal = relative_band_energy(&trumpet, 1_500.0, 2_000.0);
        let muted_nasal = relative_band_energy(&muted, 1_500.0, 2_000.0);

        assert!(
            muted_fund < trumpet_fund * 0.4,
            "expected Muted Trumpet relative fundamental ({muted_fund:.4}) << Trumpet ({trumpet_fund:.4})"
        );
        assert!(
            muted_nasal > trumpet_nasal * 2.0,
            "expected Muted Trumpet 1500–2000 Hz relative energy ({muted_nasal:.4}) >> Trumpet ({trumpet_nasal:.4})"
        );
    }

    #[test]
    fn trumpet_spectral_centroid_increases_with_velocity() {
        let rate = sample_rate();
        let fft_size = 16_384_usize;
        let frames = FrameCount::new(fft_size as u64);
        let f0 = 261.625_565_300_598_6; // C4

        let soft = gm_057_trumpet(f0, 0.25, frames, rate).unwrap();
        let med = gm_057_trumpet(f0, 0.60, frames, rate).unwrap();
        let loud = gm_057_trumpet(f0, 1.00, frames, rate).unwrap();

        let c_soft = spectral_centroid_hz(&soft, rate, fft_size);
        let c_med = spectral_centroid_hz(&med, rate, fft_size);
        let c_loud = spectral_centroid_hz(&loud, rate, fft_size);

        assert!(
            c_soft < c_med && c_med < c_loud,
            "expected Trumpet centroid to rise with velocity: soft={c_soft:.1} Hz, med={c_med:.1} Hz, loud={c_loud:.1} Hz"
        );
    }

    #[test]
    fn synth_brass_1_reaches_peak_later_than_trumpet() {
        let rate = sample_rate();
        let frames = FrameCount::new(24_000); // 0.5 s
        let f0 = 261.625_565_300_598_6; // C4

        let trumpet = gm_057_trumpet(f0, 0.8, frames, rate).unwrap();
        let synth_brass = gm_063_synth_brass_1(f0, 0.8, frames, rate).unwrap();

        // Measure peak envelope time using an 8 ms window / 2 ms hop.
        let win = 384_usize; // 8 ms
        let hop = 96_usize; // 2 ms
        let peak_time_ms = |buf: &AudioBuffer| -> f64 {
            let ch = buf.channel(0).unwrap();
            let mut best_idx = 0_usize;
            let mut best_rms = -1.0_f64;
            let mut idx = 0_usize;
            let mut pos = 0_usize;
            while pos + win <= ch.len() {
                let r = rms_slice(&ch[pos..pos + win]);
                if r > best_rms {
                    best_rms = r;
                    best_idx = idx;
                }
                pos += hop;
                idx += 1;
            }
            best_idx as f64 * (hop as f64 / rate.get() as f64) * 1_000.0
        };

        let trumpet_ms = peak_time_ms(&trumpet);
        let synth_ms = peak_time_ms(&synth_brass);

        assert!(
            synth_ms > trumpet_ms * 2.0,
            "expected Synth Brass 1 peak time ({synth_ms:.1} ms) >> Trumpet ({trumpet_ms:.1} ms)"
        );
    }
}
