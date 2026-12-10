//! General MIDI Series 7: Ensemble family (Programs 49–56).
//!
//! Orchestral and synthesized string ensembles built from multi-layer detuned
//! harmonic stacks, vocal/choir ensembles built on [`crate::formant_synth`]
//! vowel formants, and a short tutti Orchestra Hit stab. Sustained presets apply
//! explicit click-free attack and release fades.

use super::{
    GmPresetError, attack_sustain_release_envelope, linear_attack_envelope, mix_mono,
    sample_from_f64, silence_if_empty_or_zero, validate_note,
};
use crate::presets::sources::{formant_vowel_a, formant_vowel_u};
use crate::{
    AdditiveSpec, BiquadKind, BiquadSpec, ChirpletSpec, ControlSignal, DampedSineSpec, Formant,
    FormantKeyframe, FormantSynthSpec, HarmonicStackSpec, ModulatedDelaySpec, NoiseBandSpec,
    SinePartial, additive_with_amplitude, biquad, chirplet, control_gain, damped_sine,
    formant_synth, harmonic_stack, modulated_delay, noise_band,
};
use functone_core::{AudioBuffer, FrameCount, FramePosition, PositionedAudio, SampleRate};

#[derive(Clone, Copy)]
struct StringSectionSpec {
    partials: usize,
    rolloff: f64,
    attack_seconds: f64,
    attack_curve: f64,
    release_seconds: f64,
    target_peak: f64,
}

/// Renders a multi-layer detuned string section using [`additive_with_amplitude`],
/// wrapped in a click-free ASR envelope.
fn render_detuned_string_section(
    frequency_hz: f64,
    velocity: f64,
    detune_and_phase: &[(f64, f64)],
    spec: StringSectionSpec,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    let nyquist = sample_rate.get() as f64 / 2.0;
    let env = attack_sustain_release_envelope(
        frames,
        sample_rate,
        spec.attack_seconds,
        spec.attack_curve,
        spec.release_seconds,
    )?;

    let per_layer_peak = spec.target_peak / detune_and_phase.len().max(1) as f64;
    let mut layers = Vec::with_capacity(detune_and_phase.len());

    for &(cents, phase_offset) in detune_and_phase {
        let base_hz = (frequency_hz * 2.0_f64.powf(cents / 1_200.0)).min(nyquist * 0.999);
        let mut weighted = Vec::new();
        let mut weight_sum = 0.0_f64;
        for k in 1..=spec.partials {
            let kf = k as f64;
            let hz = kf * base_hz;
            if hz >= nyquist {
                break;
            }
            let w = 1.0 / kf.powf(spec.rolloff);
            weight_sum += w;
            weighted.push((hz, w));
        }
        if weight_sum <= 0.0 {
            continue;
        }
        let partials: Vec<SinePartial> = weighted
            .into_iter()
            .map(|(hz, w)| {
                Ok(SinePartial {
                    frequency_hz: hz,
                    amplitude: sample_from_f64(per_layer_peak * velocity * (w / weight_sum))?,
                    phase_cycles: phase_offset,
                })
            })
            .collect::<Result<_, GmPresetError>>()?;

        let layer = additive_with_amplitude(
            &AdditiveSpec {
                partials,
                frames,
                sample_rate,
            },
            &env,
        )
        .map_err(|_| GmPresetError::DspFailure)?;
        layers.push((layer, 1.0));
    }

    if layers.is_empty() {
        return Err(GmPresetError::InvalidFrequency);
    }
    mix_mono(&layers)
}

fn apply_lowpass(
    buffer: &AudioBuffer,
    cutoff_hz: f64,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    let nyquist = sample_rate.get() as f64 / 2.0;
    let clamped_cutoff = cutoff_hz.min(nyquist * 0.75);
    let positioned = PositionedAudio::new(FramePosition::new(0), buffer.clone())
        .ok_or(GmPresetError::Allocation)?;
    let freq = ControlSignal::constant(clamped_cutoff).map_err(|_| GmPresetError::DspFailure)?;
    let q = ControlSignal::constant(core::f64::consts::FRAC_1_SQRT_2)
        .map_err(|_| GmPresetError::DspFailure)?;
    let gain_db = ControlSignal::constant(0.0).map_err(|_| GmPresetError::DspFailure)?;
    let slope = ControlSignal::constant(1.0).map_err(|_| GmPresetError::DspFailure)?;
    let filtered = biquad(
        &positioned,
        &freq,
        &q,
        &gain_db,
        &slope,
        BiquadSpec {
            kind: BiquadKind::LowPass,
            sample_rate,
        },
    )
    .map_err(|_| GmPresetError::DspFailure)?;
    Ok(filtered.buffer().clone())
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

/// Applies a `+12 dB` high-shelf lip-radiation tilt centered at `750 Hz`
/// (`slope = 1.0`), compensating for [`formant_synth`]'s undifferentiated
/// Rosenberg glottal flow (`-12 dB/oct`) so radiated vocal formants project
/// clearly like Fant/Klatt human singing (`-6 dB/oct` net tilt).
fn apply_lip_radiation(
    buffer: &AudioBuffer,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    let nyquist = sample_rate.get() as f64 / 2.0;
    let shelf_hz = 750.0_f64.min(nyquist * 0.75);
    let positioned = PositionedAudio::new(FramePosition::new(0), buffer.clone())
        .ok_or(GmPresetError::Allocation)?;
    let freq = ControlSignal::constant(shelf_hz).map_err(|_| GmPresetError::DspFailure)?;
    let q = ControlSignal::constant(core::f64::consts::FRAC_1_SQRT_2)
        .map_err(|_| GmPresetError::DspFailure)?;
    let gain_db = ControlSignal::constant(12.0).map_err(|_| GmPresetError::DspFailure)?;
    let slope = ControlSignal::constant(1.0).map_err(|_| GmPresetError::DspFailure)?;
    let radiated = biquad(
        &positioned,
        &freq,
        &q,
        &gain_db,
        &slope,
        BiquadSpec {
            kind: BiquadKind::HighShelf,
            sample_rate,
        },
    )
    .map_err(|_| GmPresetError::DspFailure)?;
    Ok(radiated.buffer().clone())
}

/// Clamps every formant center frequency safely below Nyquist so low sample
/// rates never trigger validation errors in [`formant_synth`].
fn clamp_formants_for_rate(spec: &mut FormantSynthSpec, sample_rate: SampleRate) {
    let max_hz = sample_rate.get() as f64 * 0.45;
    for kf in &mut spec.keyframes {
        for f in &mut kf.formants {
            f.frequency_hz = f.frequency_hz.min(max_hz);
        }
    }
}

/// GM Program 49: **String Ensemble 1**.
///
/// # Target instrument characteristics
/// Full orchestral bowed string section playing sustained unison notes: natural
/// pitch micro-variations (`±5–10 cents`) across multiple players broaden each
/// partial into a warm, shimmering ensemble chorus with a lush, slow collective
/// bow swell.
///
/// # Synthesis rationale
/// Layers `5` detuned bowed harmonic stacks (`[-9.0, -4.5, 0.0, +4.5, +9.0]`
/// cents with staggered phases) via [`additive_with_amplitude`] (`10` partials,
/// `rolloff = 1.25`), shaped with a slow `180 ms` swell (`curve = 1.3`) and
/// `50 ms` click-free release fade.
pub fn gm_049_string_ensemble_1(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    // 5 unison players spread symmetrically across ±9 cents with staggered initial phases.
    const LAYERS: [(f64, f64); 5] = [
        (-9.0, 0.00),
        (-4.5, 0.19),
        (0.0, 0.41),
        (4.5, 0.67),
        (9.0, 0.83),
    ];
    const SPEC: StringSectionSpec = StringSectionSpec {
        partials: 10,
        rolloff: 1.25,
        attack_seconds: 0.180,
        attack_curve: 1.3,
        release_seconds: 0.050,
        target_peak: 0.78,
    };
    render_detuned_string_section(frequency_hz, velocity, &LAYERS, SPEC, frames, sample_rate)
}

/// GM Program 50: **String Ensemble 2** (slow, dark orchestral strings).
///
/// # Target instrument characteristics
/// Slower, darker, muted-leaning orchestral string section emphasizing warm
/// lower harmonics and a long, gradual legatissimo swell.
///
/// # Synthesis rationale
/// Follows [`gm_049_string_ensemble_1`]'s 5-layer detuned structure
/// (`[-8.0, -4.0, 0.0, +4.0, +8.0]` cents) with suppressed upper harmonics
/// (`7` partials, steeper `rolloff = 2.05` vs `1.25`) and a slower `300 ms`
/// swell (`curve = 1.4`) / `70 ms` release.
pub fn gm_050_string_ensemble_2(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    const LAYERS: [(f64, f64); 5] = [
        (-8.0, 0.05),
        (-4.0, 0.27),
        (0.0, 0.51),
        (4.0, 0.73),
        (8.0, 0.91),
    ];
    const SPEC: StringSectionSpec = StringSectionSpec {
        partials: 7,
        // Steep rolloff suppresses upper brilliance for a warm, dark pad-like section.
        rolloff: 2.05,
        // Slower 300 ms legatissimo swell than String Ensemble 1 (180 ms).
        attack_seconds: 0.300,
        attack_curve: 1.4,
        release_seconds: 0.070,
        target_peak: 0.78,
    };
    render_detuned_string_section(frequency_hz, velocity, &LAYERS, SPEC, frames, sample_rate)
}

/// GM Program 51: **Synth Strings 1**.
///
/// # Target instrument characteristics
/// Classic analog string-machine / poly-synth strings (Solina / Roland Juno):
/// richer sawtooth-like harmonic sheen, brisker synth envelope attack than
/// acoustic strings, and a light analog BBD chorus shimmer.
///
/// # Synthesis rationale
/// - **Bright sawtooth-rich layers**: `3` detuned voices (`[-7.0, 0.0, +7.0]`
///   cents, `16` partials with `rolloff = 1.0`—brighter and denser than
///   [`gm_049_string_ensemble_1`]), brisker `75 ms` attack / `35 ms` release.
/// - **Analog chorus** ([`modulated_delay`]): `15 ms` center delay, `±2.8 ms`
///   depth, `0.85 Hz` LFO, `feedback = 0.10`, `mix = 0.35`, followed by a
///   `15 ms` click-free tail fade.
pub fn gm_051_synth_strings_1(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    const LAYERS: [(f64, f64); 3] = [(-7.0, 0.00), (0.0, 0.31), (7.0, 0.67)];
    const SPEC: StringSectionSpec = StringSectionSpec {
        // Rich 16-partial sawtooth harmonic density.
        partials: 16,
        rolloff: 1.0,
        // Brisker synth envelope attack (75 ms vs 180 ms in String Ensemble 1).
        attack_seconds: 0.075,
        attack_curve: 1.1,
        release_seconds: 0.035,
        target_peak: 0.74,
    };
    let dry =
        render_detuned_string_section(frequency_hz, velocity, &LAYERS, SPEC, frames, sample_rate)?;

    let chorused = modulated_delay(
        &dry,
        ModulatedDelaySpec {
            base_delay_seconds: 0.015,
            depth_seconds: 0.002_8,
            rate_hz: 0.85,
            phase_cycles: 0.0,
            feedback: 0.10,
            mix: 0.35,
            sample_rate,
        },
    )
    .map_err(|_| GmPresetError::DspFailure)?;

    apply_tail_release_fade(&chorused, 0.015, sample_rate)
}

/// GM Program 52: **Synth Strings 2**.
///
/// # Target instrument characteristics
/// Softer, warmer, darker analog synth string pad compared to
/// [`gm_051_synth_strings_1`], with gentler filtered overtones and a smoother,
/// slower onset.
///
/// # Synthesis rationale
/// Uses `3` detuned voices (`[-6.0, 0.0, +6.0]` cents) with fewer harmonics
/// (`10` partials, `rolloff = 1.70`) and slower `160 ms` attack, smoothed by a
/// `2.0 kHz` [`biquad`] low-pass and gentle `0.55 Hz` [`modulated_delay`]
/// chorus (`mix = 0.30`) + `18 ms` tail fade.
pub fn gm_052_synth_strings_2(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    const LAYERS: [(f64, f64); 3] = [(-6.0, 0.07), (0.0, 0.41), (6.0, 0.79)];
    const SPEC: StringSectionSpec = StringSectionSpec {
        partials: 10,
        // Darker, softer overtone slope than Synth Strings 1 (1.70 vs 1.0).
        rolloff: 1.70,
        attack_seconds: 0.160,
        attack_curve: 1.25,
        release_seconds: 0.050,
        target_peak: 0.76,
    };
    let dry =
        render_detuned_string_section(frequency_hz, velocity, &LAYERS, SPEC, frames, sample_rate)?;
    let warm = apply_lowpass(&dry, 2_000.0, sample_rate)?;

    let chorused = modulated_delay(
        &warm,
        ModulatedDelaySpec {
            base_delay_seconds: 0.016,
            depth_seconds: 0.002_2,
            rate_hz: 0.55,
            phase_cycles: 0.0,
            feedback: 0.08,
            mix: 0.30,
            sample_rate,
        },
    )
    .map_err(|_| GmPresetError::DspFailure)?;

    apply_tail_release_fade(&chorused, 0.018, sample_rate)
}

/// GM Program 53: **Choir Aahs**.
///
/// # Target instrument characteristics
/// Mixed human vocal choir sustaining an open "ah" (`/a/`) vowel: prominent
/// `F1–F2` vowel formant cluster (`750 Hz`, `1200 Hz`, plus `F3 = 2600 Hz`),
/// lush choral pitch spread across multiple singers, gentle natural vibrato,
/// and subtle breathy air noise.
///
/// # Synthesis rationale
/// - **3-singer detuned choir** ([`formant_synth`] based on
///   [`formant_vowel_a`]): detuned by `[-10.0, 0.0, +10.0]` cents with
///   staggered weak vocal vibrato (`4.9, 5.3, 5.7 Hz`, `depth = 0.005` ≈
///   `±8.6 cents`).
/// - **Lip radiation** ([`biquad`] `HighShelf`, `+12 dB` at `750 Hz`, `slope =
///   1.0`): approximates Fant/Klatt `+6 dB/oct` lip radiation, compensating
///   for [`formant_synth`]'s undifferentiated Rosenberg glottal flow
///   (`-12 dB/oct`) so the `/a/` `F1–F2` formant peak (`700–1200 Hz`) projects
///   clearly like radiated human singing.
/// - **Vocal breath** ([`noise_band`]): thin continuous air layer (`2.4 kHz`,
///   `Q = 1.2`, `seed = 1053`, `0.020 * velocity`).
/// - **Choral envelope** ([`control_gain`]): smooth `140 ms` vocal bloom and
///   `45 ms` click-free release.
pub fn gm_053_choir_aahs(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    // (detune_cents, vibrato_rate_hz)
    const SINGERS: [(f64, f64); 3] = [(-10.0, 4.9), (0.0, 5.3), (10.0, 5.7)];
    let nyquist = sample_rate.get() as f64 / 2.0;
    let vib_depth = 0.005_f64
        .min(((nyquist / frequency_hz) - 1.0) * 0.4)
        .max(0.0);

    let mut layers = Vec::with_capacity(SINGERS.len());
    for (cents, vib_rate) in SINGERS {
        let singer_hz = (frequency_hz * 2.0_f64.powf(cents / 1_200.0)).min(nyquist * 0.95);
        let mut spec = formant_vowel_a(singer_hz, frames, sample_rate);
        spec.amplitude = sample_from_f64(0.05 * velocity)?;
        spec.vibrato_rate_hz = vib_rate;
        spec.vibrato_depth = vib_depth;
        clamp_formants_for_rate(&mut spec, sample_rate);
        let voice = formant_synth(&spec).map_err(|_| GmPresetError::DspFailure)?;
        layers.push((voice, 1.0));
    }

    let choir_raw = mix_mono(&layers)?;
    let choir = apply_lip_radiation(&choir_raw, sample_rate)?;

    // Subtle vocal air breath layer.
    let breath = noise_band(NoiseBandSpec {
        center_frequency_hz: 2_400.0_f64.min(nyquist * 0.75),
        q: 1.2,
        damping_rate_per_second: 0.0,
        seed: 1_053,
        amplitude: sample_from_f64(0.020 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;

    let combined = mix_mono(&[(choir, 1.0), (breath, 1.0)])?;
    let env = attack_sustain_release_envelope(frames, sample_rate, 0.140, 1.25, 0.045)?;
    control_gain(&combined, FramePosition::new(0), &env).map_err(|_| GmPresetError::DspFailure)
}

/// GM Program 54: **Voice Oohs**.
///
/// # Target instrument characteristics
/// Intimate, dark, rounded sustained vocal "ooh" (`/u/`): lower `F1` (`320 Hz`)
/// and subdued upper formants create a hollow, velvety warmth with a smaller
/// ensemble footprint than [`gm_053_choir_aahs`].
///
/// # Synthesis rationale
/// - **2-singer intimate layer** ([`formant_synth`] based on
///   [`formant_vowel_u`]): narrower `[-6.0, +6.0]` cents detune (2 layers vs
///   Choir Aahs's 3), darkened upper formants (`F1 = 320 Hz`, `F2 = 950 Hz`,
///   `F3 = 2350 Hz` with muted upper gains `[1.0, 0.35, 0.12]`), gentle
///   vibrato (`4.8, 5.2 Hz`, `depth = 0.004`).
/// - **Faint breath** ([`noise_band`] at `1.6 kHz`, `0.015 * velocity`) and
///   `120 ms` / `45 ms` ASR fade.
pub fn gm_054_voice_oohs(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    const SINGERS: [(f64, f64); 2] = [(-6.0, 4.8), (6.0, 5.2)];
    let nyquist = sample_rate.get() as f64 / 2.0;
    let vib_depth = 0.004_f64
        .min(((nyquist / frequency_hz) - 1.0) * 0.4)
        .max(0.0);

    let mut layers = Vec::with_capacity(SINGERS.len() + 1);
    for (cents, vib_rate) in SINGERS {
        let singer_hz = (frequency_hz * 2.0_f64.powf(cents / 1_200.0)).min(nyquist * 0.95);
        let mut spec = formant_vowel_u(singer_hz, frames, sample_rate);
        // Round F2 slightly lower and dampen upper formants for velvety dark "ooh".
        if let Some(kf) = spec.keyframes.first_mut() {
            if kf.formants.len() >= 3 {
                kf.formants[1].frequency_hz = 950.0;
                kf.formants[1].amplitude = 0.35;
                kf.formants[2].amplitude = 0.12;
            }
        }
        spec.amplitude = sample_from_f64(0.11 * velocity)?;
        spec.vibrato_rate_hz = vib_rate;
        spec.vibrato_depth = vib_depth;
        clamp_formants_for_rate(&mut spec, sample_rate);
        let voice = formant_synth(&spec).map_err(|_| GmPresetError::DspFailure)?;
        layers.push((voice, 1.0));
    }

    let breath = noise_band(NoiseBandSpec {
        center_frequency_hz: 1_600.0_f64.min(nyquist * 0.75),
        q: 1.4,
        damping_rate_per_second: 0.0,
        seed: 1_054,
        amplitude: sample_from_f64(0.015 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;
    layers.push((breath, 1.0));

    let combined = mix_mono(&layers)?;
    let env = attack_sustain_release_envelope(frames, sample_rate, 0.120, 1.2, 0.045)?;
    control_gain(&combined, FramePosition::new(0), &env).map_err(|_| GmPresetError::DspFailure)
}

/// GM Program 55: **Synth Voice**.
///
/// # Target instrument characteristics
/// Classic electronic / synthetic vocal pad (e.g., Fairlight / Roland D-50):
/// uniform, bright, crystalline synthetic vowel tone without organic choral
/// pitch drift or human breath noise.
///
/// # Differences from [`gm_053_choir_aahs`] and [`gm_054_voice_oohs`]
/// - **Single uniform voice**: no multi-singer detune spread (vs 3 layers in
///   Choir Aahs and 2 layers in Voice Oohs) and no breath [`noise_band`].
/// - **Brighter electronic glottis & resonant formants**: sharper glottal
///   pulse (`open_quotient = 0.45`, `skew = 0.80` vs human `0.60`/`0.70`) and
///   brighter, narrower resonant formants (`680 / 1550 / 2850 Hz` with boosted
///   upper amplitudes `[1.0, 0.85, 0.55]`).
/// - **Uniform electronic LFO vibrato**: single fixed `5.5 Hz` (`depth =
///   0.006`) vibrato and brisker `45 ms` synth attack (vs `120–140 ms` vocal
///   swells).
pub fn gm_055_synth_voice(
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
    let vib_depth = 0.006_f64
        .min(((nyquist / frequency_hz) - 1.0) * 0.4)
        .max(0.0);

    let mut spec = FormantSynthSpec {
        frequency_hz,
        // Sharper, brighter electronic glottal pulse than natural modal voice.
        open_quotient: 0.45,
        skew: 0.80,
        amplitude: sample_from_f64(0.14 * velocity)?,
        keyframes: vec![FormantKeyframe {
            at_frame: 0,
            formants: vec![
                Formant {
                    frequency_hz: 680.0,
                    bandwidth_hz: 65.0,
                    amplitude: 1.0,
                },
                Formant {
                    frequency_hz: 1_550.0,
                    bandwidth_hz: 80.0,
                    amplitude: 0.85,
                },
                Formant {
                    frequency_hz: 2_850.0,
                    bandwidth_hz: 100.0,
                    amplitude: 0.55,
                },
            ],
        }],
        // Uniform single-oscillator electronic vibrato.
        vibrato_rate_hz: 5.5,
        vibrato_depth: vib_depth,
        frames,
        sample_rate,
    };
    clamp_formants_for_rate(&mut spec, sample_rate);

    let raw = formant_synth(&spec).map_err(|_| GmPresetError::DspFailure)?;
    let env = attack_sustain_release_envelope(frames, sample_rate, 0.045, 1.0, 0.025)?;
    control_gain(&raw, FramePosition::new(0), &env).map_err(|_| GmPresetError::DspFailure)
}

/// GM Program 56: **Orchestra Hit**.
///
/// # Target instrument characteristics
/// Iconic short orchestral tutti stab (Fairlight CMI "ORCH5" style): full
/// brass + string sections striking a forceful chord simultaneously over a
/// deep timpani thump and crisp percussion/cymbal burst, decaying rapidly
/// within a few hundred milliseconds.
///
/// # Chord voicing rationale
/// Uses an open **power-chord tutti (`root + perfect fifth + octave`:
/// `1.0 * f0`, `1.5 * f0`, `2.0 * f0`)** rooted at `frequency_hz`. Omitting
/// the 3rd keeps the stab mode-neutral so it fits both major and minor
/// contexts in General MIDI playback while retaining unmistakably massive
/// orchestral chord fullness.
///
/// # Synthesis rationale
/// - **Brass + string chord stab** ([`harmonic_stack`]): 3 bright, fast-decaying
///   12-partial stacks (`rolloff = 0.85`, `decay = 4.5 s^-1`) at `1.0 * f0`,
///   `1.5 * f0` (just 3:2 fifth), and `2.0 * f0` (octave).
/// - **Timpani low thud**: sub-octave [`damped_sine`] (`0.5 * f0`, `damping =
///   5.0 s^-1`) + `0.75 * f0` membrane fifth (`6.5 s^-1`) + brief `70 ms`
///   downward [`chirplet`] (`0.55 * f0 -> 0.50 * f0`, `14 s^-1`).
/// - **Orchestral percussion burst** ([`noise_band`]): short broadband crash
///   (`3.0 kHz`, `Q = 0.9`, `damping = 18.0 s^-1`, `seed = 1056`, `0.14 *
///   velocity`), shaped by a crisp `4 ms` onset ramp.
pub fn gm_056_orchestra_hit(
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
    let rate = sample_rate.get() as f64;
    let mut layers = Vec::with_capacity(7);

    // Mode-neutral open orchestral tutti chord: root (1.0), perfect fifth (1.5), octave (2.0).
    const CHORD_VOICES: [(f64, f64); 3] = [(1.0, 0.24), (1.5, 0.18), (2.0, 0.18)];
    for (ratio, base_amp) in CHORD_VOICES {
        let hz = ratio * frequency_hz;
        if hz < nyquist {
            let stack = harmonic_stack(HarmonicStackSpec {
                frequency_hz: hz,
                // Bright brass + string harmonic density.
                partials: 12,
                rolloff: 0.85,
                // Fast stab decay (~4.5 s^-1 -> >20 dB drop by 0.5 s).
                decay_rate_per_second: 4.5,
                amplitude: sample_from_f64(base_amp * velocity)?,
                phase_cycles: 0.0,
                frames,
                sample_rate,
            })
            .map_err(|_| GmPresetError::DspFailure)?;
            layers.push((stack, 1.0));
        }
    }

    // Sub-octave timpani foundation (0.5 * f0 prime + 0.75 * f0 fifth membrane mode).
    let timp_prime = damped_sine(DampedSineSpec {
        frequency_hz: 0.5 * frequency_hz,
        damping_rate_per_second: 5.0,
        amplitude: sample_from_f64(0.24 * velocity)?,
        phase_cycles: 0.0,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;
    layers.push((timp_prime, 1.0));

    let timp_fifth = damped_sine(DampedSineSpec {
        frequency_hz: 0.75 * frequency_hz,
        damping_rate_per_second: 6.5,
        amplitude: sample_from_f64(0.12 * velocity)?,
        phase_cycles: 0.0,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;
    layers.push((timp_fifth, 1.0));

    // Brief 70 ms downward timpani pitch impact.
    let drop_frames = frames.get().min((0.070 * rate).round().max(1.0) as u64);
    let drop_raw = chirplet(ChirpletSpec {
        start_frequency_hz: (0.55 * frequency_hz).min(nyquist * 0.98),
        end_frequency_hz: 0.50 * frequency_hz,
        damping_rate_per_second: 14.0,
        amplitude: sample_from_f64(0.16 * velocity)?,
        phase_cycles: 0.0,
        frames: FrameCount::new(drop_frames),
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;
    let drop_env = attack_sustain_release_envelope(
        FrameCount::new(drop_frames),
        sample_rate,
        0.002,
        1.0,
        0.010,
    )?;
    let drop = control_gain(&drop_raw, FramePosition::new(0), &drop_env)
        .map_err(|_| GmPresetError::DspFailure)?;
    layers.push((drop, 1.0));

    // Short cymbal / snare-like percussion transient noise burst.
    let crash = noise_band(NoiseBandSpec {
        center_frequency_hz: 3_000.0_f64.min(nyquist * 0.75),
        q: 0.9,
        damping_rate_per_second: 18.0,
        seed: 1_056,
        amplitude: sample_from_f64(0.14 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;
    layers.push((crash, 1.0));

    let mixed = mix_mono(&layers)?;
    let onset = linear_attack_envelope(frames, sample_rate, 0.004)?;
    control_gain(&mixed, FramePosition::new(0), &onset).map_err(|_| GmPresetError::DspFailure)
}

#[cfg(test)]
mod tests {
    use super::super::gm_041_violin;
    use super::super::test_helpers::{rms_slice, sample_rate};
    use super::*;
    use crate::analysis::{AnalysisWindow, spectrum};

    #[test]
    fn string_ensemble_1_broadens_fundamental_spectrum_more_than_solo_violin() {
        let rate = sample_rate();
        let fft_size = 65_536_usize; // ~1.365 s -> 0.732 Hz bin spacing
        let frames = FrameCount::new(fft_size as u64);
        let f0 = 440.0;
        let bin_hz = rate.get() as f64 / fft_size as f64;

        let violin = gm_041_violin(f0, 0.8, frames, rate).unwrap();
        let ensemble = gm_049_string_ensemble_1(f0, 0.8, frames, rate).unwrap();

        // Ratio of off-center energy (1.0..=4.0 Hz away from f0) to total fundamental-band energy (|f - f0| <= 4.0 Hz).
        let off_center_ratio = |buf: &AudioBuffer| -> f64 {
            let spec = spectrum(
                &PositionedAudio::new(FramePosition::new(0), buf.clone()).unwrap(),
                rate,
                0,
                None,
                fft_size,
                AnalysisWindow::PeriodicHann,
            )
            .unwrap();
            let lo = ((f0 - 4.0) / bin_hz).floor() as usize;
            let hi = ((f0 + 4.0) / bin_hz).ceil() as usize;
            let mut total = 0.0_f64;
            let mut off_center = 0.0_f64;
            for b in lo..=hi {
                let freq = b as f64 * bin_hz;
                let e = spec.magnitudes[b] * spec.magnitudes[b];
                total += e;
                if (freq - f0).abs() >= 1.0 {
                    off_center += e;
                }
            }
            assert!(total > 0.0);
            off_center / total
        };

        let violin_spread = off_center_ratio(&violin);
        let ensemble_spread = off_center_ratio(&ensemble);

        assert!(
            ensemble_spread > violin_spread * 3.0 && ensemble_spread > 0.4,
            "expected String Ensemble 1 fundamental spread ({ensemble_spread:.4}) >> solo Violin ({violin_spread:.4})"
        );
    }

    #[test]
    fn choir_aahs_has_formant_energy_mound_around_700_to_1200_hz() {
        let rate = sample_rate();
        let fft_size = 16_384_usize;
        let frames = FrameCount::new(fft_size as u64);
        let f0 = 220.0; // A3 -> harmonics 3, 4, 5 span 660..1100 Hz right inside /a/ F1..F2
        let bin_hz = rate.get() as f64 / fft_size as f64;

        let choir = gm_053_choir_aahs(f0, 0.8, frames, rate).unwrap();
        let spec = spectrum(
            &PositionedAudio::new(FramePosition::new(0), choir).unwrap(),
            rate,
            0,
            None,
            fft_size,
            AnalysisWindow::PeriodicHann,
        )
        .unwrap();

        let mean_band_energy = |lo_hz: f64, hi_hz: f64| -> f64 {
            let lo = (lo_hz / bin_hz).floor() as usize;
            let hi = (hi_hz / bin_hz).ceil() as usize;
            let sum: f64 = spec.magnitudes[lo..=hi].iter().map(|&m| m * m).sum();
            sum / (hi - lo + 1) as f64
        };

        let lower_valley = mean_band_energy(350.0, 580.0);
        let formant_a_band = mean_band_energy(700.0, 1_200.0);
        let upper_valley = mean_band_energy(1_550.0, 2_150.0);

        assert!(
            formant_a_band > lower_valley * 2.0 && formant_a_band > upper_valley * 2.0,
            "expected Choir Aahs /a/ formant mound (700–1200 Hz: {formant_a_band:.6}) > lower ({lower_valley:.6}) and upper ({upper_valley:.6}) valleys"
        );
    }

    #[test]
    fn orchestra_hit_decays_below_quarter_attack_rms_after_half_second() {
        let rate = sample_rate();
        let frames = FrameCount::new(48_000); // 1.0 s
        let hit = gm_056_orchestra_hit(261.625_565_300_598_6, 0.8, frames, rate).unwrap();
        let ch = hit.channel(0).unwrap();

        let attack_rms = rms_slice(&ch[..4_800]); // first 100 ms
        let late_rms = rms_slice(&ch[24_000..]); // 0.5 s .. 1.0 s

        assert!(
            late_rms <= attack_rms * 0.25,
            "expected Orchestra Hit RMS after 0.5 s ({late_rms:.5}) <= 0.25 * attack RMS ({attack_rms:.5})"
        );
    }
}
