//! General MIDI Series 11: Synth Lead family (Programs 81–88).
//!
//! Classic analog and hybrid synthesizer lead timbres differentiated by
//! oscillator harmonic structure (square, sawtooth, fifth-stacked, sub-octave
//! stacked), attack character (clean, chiff burst, plucked charang), vocal
//! formant synthesis, and LFO vibrato depth/rate.
//!
//! Sustained synth leads use click-free attack and release fades; plucked leads
//! (`Lead 5 (charang)`) apply a brisk exponential decay envelope with a clean
//! tail fade.

use super::{
    GmPresetError, attack_sustain_release_envelope, exp_attack_decay_envelope, mix_mono,
    sample_from_f64, silence_if_empty_or_zero, validate_note,
};
use crate::{
    AdditiveSpec, BiquadKind, BiquadSpec, ControlSignal, Formant, FormantKeyframe,
    FormantSynthSpec, NoiseBandSpec, ResonatorBankSpec, ResonatorMode, SinePartial,
    VibratoAtomSpec, additive_with_amplitude, biquad, control_gain, formant_synth, noise_band,
    resonator_bank, vibrato_atom,
};
use functone_core::{AudioBuffer, FrameCount, FramePosition, PositionedAudio, SampleRate};

#[derive(Clone, Copy)]
struct LeadOscSpec {
    target_peak: f64,
    attack_seconds: f64,
    attack_curve: f64,
    release_seconds: f64,
    vibrato_onset_seconds: f64,
    vibrato_fade_seconds: f64,
    vibrato_rate_hz: f64,
    vibrato_depth: f64,
    phase_cycles: f64,
}

/// Renders an additive harmonic oscillator voice: straight onset via
/// [`additive_with_amplitude`] crossfaded smoothly into phase-locked
/// [`vibrato_atom`] harmonics when vibrato is enabled, wrapped in a click-free
/// ASR envelope.
///
/// `partial_weights` contains `(frequency_ratio, relative_weight)` pairs.
fn render_lead_osc(
    frequency_hz: f64,
    velocity: f64,
    partial_weights: &[(f64, f64)],
    spec: LeadOscSpec,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    let nyquist = sample_rate.get() as f64 / 2.0;
    let vib_depth = if spec.vibrato_depth > 0.0 && spec.vibrato_rate_hz > 0.0 {
        spec.vibrato_depth
            .min(((nyquist / frequency_hz) - 1.0) * 0.45)
            .max(0.0)
    } else {
        0.0
    };

    let active: Vec<(f64, f64)> = partial_weights
        .iter()
        .filter_map(|&(ratio, w)| {
            let hz = ratio * frequency_hz;
            if w > 0.0 && hz.is_finite() && hz > 0.0 && hz * (1.0 + vib_depth) < nyquist {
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

    let mut sine_partials = Vec::with_capacity(active.len());
    for &(hz, w) in &active {
        sine_partials.push(SinePartial {
            frequency_hz: hz,
            amplitude: sample_from_f64(spec.target_peak * velocity * (w / weight_sum))?,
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

    if vib_depth == 0.0 {
        return additive_with_amplitude(
            &AdditiveSpec {
                partials: sine_partials,
                frames,
                sample_rate,
            },
            &env,
        )
        .map_err(|_| GmPresetError::DspFailure);
    }

    let unity = ControlSignal::constant(1.0).map_err(|_| GmPresetError::DspFailure)?;
    let straight_sum = additive_with_amplitude(
        &AdditiveSpec {
            partials: sine_partials,
            frames,
            sample_rate,
        },
        &unity,
    )
    .map_err(|_| GmPresetError::DspFailure)?;

    let mut vib_layers = Vec::with_capacity(active.len());
    for (hz, w) in active {
        let partial = vibrato_atom(VibratoAtomSpec {
            frequency_hz: hz,
            damping_rate_per_second: 0.0,
            vibrato_rate_hz: spec.vibrato_rate_hz,
            vibrato_depth: vib_depth,
            vibrato_phase_cycles: 0.0,
            amplitude: sample_from_f64(spec.target_peak * velocity * (w / weight_sum))?,
            phase_cycles: spec.phase_cycles,
            frames,
            sample_rate,
        })
        .map_err(|_| GmPresetError::DspFailure)?;
        vib_layers.push((partial, 1.0));
    }
    let vib_sum = mix_mono(&vib_layers)?;

    let len = usize::try_from(frames.get()).map_err(|_| GmPresetError::Allocation)?;
    let rate = sample_rate.get() as f64;
    let fade = spec.vibrato_fade_seconds.max(0.001);
    let mut straight_gain = Vec::with_capacity(len);
    let mut vib_gain = Vec::with_capacity(len);
    for n in 0..len {
        let t = n as f64 / rate;
        let xfade = ((t - spec.vibrato_onset_seconds) / fade).clamp(0.0, 1.0);
        straight_gain.push(1.0 - xfade);
        vib_gain.push(xfade);
    }
    let straight_ctrl = ControlSignal::samples(FramePosition::new(0), straight_gain)
        .map_err(|_| GmPresetError::DspFailure)?;
    let vib_ctrl = ControlSignal::samples(FramePosition::new(0), vib_gain)
        .map_err(|_| GmPresetError::DspFailure)?;

    let blended = mix_mono(&[
        (
            control_gain(&straight_sum, FramePosition::new(0), &straight_ctrl)
                .map_err(|_| GmPresetError::DspFailure)?,
            1.0,
        ),
        (
            control_gain(&vib_sum, FramePosition::new(0), &vib_ctrl)
                .map_err(|_| GmPresetError::DspFailure)?,
            1.0,
        ),
    ])?;

    control_gain(&blended, FramePosition::new(0), &env).map_err(|_| GmPresetError::DspFailure)
}

fn sawtooth_partials(count: usize, base_ratio: f64) -> Vec<(f64, f64)> {
    (1..=count)
        .map(|k| (base_ratio * k as f64, 1.0 / k as f64))
        .collect()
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
    let clamped_hz = frequency_hz.min(nyquist * 0.78);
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

fn apply_lowpass(
    buffer: &AudioBuffer,
    cutoff_hz: f64,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    apply_biquad(
        buffer,
        BiquadKind::LowPass,
        cutoff_hz,
        core::f64::consts::FRAC_1_SQRT_2,
        0.0,
        sample_rate,
    )
}

/// GM Program 81: **Lead 1 (square)**.
///
/// # Target instrument characteristics
/// Classic hollow analog square-wave lead: strongly dominated by odd harmonics
/// (`1, 3, 5, 7, ...`) with faint even-harmonic analog duty-cycle warmth,
/// snappy synth attack, and restrained vibrato.
///
/// # Synthesis rationale
/// - **Square-wave harmonic bank** ([`additive_with_amplitude`] +
///   [`vibrato_atom`]): odd harmonics `1..=15` weighted by `1 / k` plus weak
///   even harmonics `2..=8` at `0.03 / k` (preserving clear odd-harmonic
///   dominance while softening sterile digital purity).
/// - **Fast onset & light vibrato**: `8 ms` attack / `22 ms` release, mild
///   delayed vibrato (`5.2 Hz`, `depth = 0.0035` ≈ `±6 cents`), smoothed with
///   a warm `5.5 kHz` analog low-pass.
pub fn gm_081_lead_1_square(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    // Odd harmonics 1/k dominate; trace even harmonics mimic slight analog pulse asymmetry.
    const SQUARE_PARTIALS: [(f64, f64); 12] = [
        (1.0, 1.0),
        (2.0, 0.015),
        (3.0, 1.0 / 3.0),
        (4.0, 0.008),
        (5.0, 1.0 / 5.0),
        (6.0, 0.005),
        (7.0, 1.0 / 7.0),
        (8.0, 0.004),
        (9.0, 1.0 / 9.0),
        (11.0, 1.0 / 11.0),
        (13.0, 1.0 / 13.0),
        (15.0, 1.0 / 15.0),
    ];
    let raw = render_lead_osc(
        frequency_hz,
        velocity,
        &SQUARE_PARTIALS,
        LeadOscSpec {
            target_peak: 0.74,
            attack_seconds: 0.008,
            attack_curve: 1.0,
            release_seconds: 0.022,
            vibrato_onset_seconds: 0.12,
            vibrato_fade_seconds: 0.10,
            vibrato_rate_hz: 5.2,
            vibrato_depth: 0.003_5,
            phase_cycles: 0.0,
        },
        frames,
        sample_rate,
    )?;
    apply_lowpass(&raw, 5_500.0, sample_rate)
}

/// GM Program 82: **Lead 2 (sawtooth)**.
///
/// # Target instrument characteristics
/// Archetypal bright analog sawtooth lead: full `1 / n` harmonic spectrum,
/// responsive synth onset, and moderate expressive vibrato.
///
/// # Synthesis rationale
/// Synthesizes `18` all-harmonic `1 / n` partials via
/// [`additive_with_amplitude`] crossfaded into phase-locked [`vibrato_atom`]
/// sustain (`5.5 Hz`, `depth = 0.0065` ≈ `±11 cents`, onset `0.10 s`), wrapped
/// in a `12 ms` / `25 ms` ASR fade and gentle `7.2 kHz` low-pass.
pub fn gm_082_lead_2_sawtooth(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    let partials = sawtooth_partials(18, 1.0);
    let raw = render_lead_osc(
        frequency_hz,
        velocity,
        &partials,
        LeadOscSpec {
            target_peak: 0.74,
            attack_seconds: 0.012,
            attack_curve: 1.0,
            release_seconds: 0.025,
            vibrato_onset_seconds: 0.10,
            vibrato_fade_seconds: 0.10,
            vibrato_rate_hz: 5.5,
            vibrato_depth: 0.006_5,
            phase_cycles: 0.0,
        },
        frames,
        sample_rate,
    )?;
    apply_lowpass(&raw, 7_200.0, sample_rate)
}

/// GM Program 83: **Lead 3 (calliope)**.
///
/// # Target instrument characteristics
/// Steam-powered circus calliope organ: flute-like sparse whistle harmonics,
/// pronounced steam/air hiss, and fast, wide, slightly unsteady carnival pitch
/// wobble caused by fluctuating boiler pressure.
///
/// # Synthesis rationale
/// - **Unsteady steam-pipe core**: two flute-leaning sparse harmonic voices
///   (`[1.00, 0.28, 0.11, 0.04]`) with fast, wide vibrato (`7.4 Hz`, `depth =
///   0.018` ≈ `±31 cents`) layered with a secondary slightly detuned `+4 cents`
///   pipe running an asynchronous `6.1 Hz` wobble (`28%` level) for authentic
///   circus instability (`22 ms` / `28 ms` ASR).
/// - **Steam hiss & valve puff** ([`noise_band`]): sustained wide steam air
///   (`2.4 * f0`, `Q = 1.0`, `0.20 * velocity`, `seed = 1083`) plus a short
///   valve-opening puff (`damping = 26 s^-1`, `0.14 * velocity`, `seed = 2083`).
pub fn gm_083_lead_3_calliope(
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
    const CALLIOPE_PARTIALS: [(f64, f64); 4] = [(1.0, 1.00), (2.0, 0.28), (3.0, 0.11), (4.0, 0.04)];

    let main_pipe = render_lead_osc(
        frequency_hz,
        velocity,
        &CALLIOPE_PARTIALS,
        LeadOscSpec {
            target_peak: 0.56,
            attack_seconds: 0.022,
            attack_curve: 1.0,
            release_seconds: 0.028,
            // Fast, wide carnival vibrato engaging almost immediately.
            vibrato_onset_seconds: 0.02,
            vibrato_fade_seconds: 0.04,
            vibrato_rate_hz: 7.4,
            vibrato_depth: 0.018,
            phase_cycles: 0.0,
        },
        frames,
        sample_rate,
    )?;

    let detuned_hz = (frequency_hz * 2.0_f64.powf(4.0 / 1_200.0)).min(nyquist * 0.94);
    let wobble_pipe = render_lead_osc(
        detuned_hz,
        velocity,
        &CALLIOPE_PARTIALS,
        LeadOscSpec {
            target_peak: 0.16,
            attack_seconds: 0.026,
            attack_curve: 1.0,
            release_seconds: 0.028,
            vibrato_onset_seconds: 0.02,
            vibrato_fade_seconds: 0.05,
            // Asynchronous second LFO rate creates organic steam-pressure drift.
            vibrato_rate_hz: 6.1,
            vibrato_depth: 0.014,
            phase_cycles: 0.23,
        },
        frames,
        sample_rate,
    )?;

    let steam_raw = noise_band(NoiseBandSpec {
        center_frequency_hz: (2.4 * frequency_hz).clamp(1_400.0, nyquist * 0.72),
        q: 1.0,
        damping_rate_per_second: 0.0,
        seed: 1_083,
        amplitude: sample_from_f64(0.20 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;
    let steam_env = attack_sustain_release_envelope(frames, sample_rate, 0.018, 1.0, 0.028)?;
    let steam = control_gain(&steam_raw, FramePosition::new(0), &steam_env)
        .map_err(|_| GmPresetError::DspFailure)?;

    let puff_raw = noise_band(NoiseBandSpec {
        center_frequency_hz: (3.2 * frequency_hz).clamp(2_000.0, nyquist * 0.75),
        q: 1.2,
        damping_rate_per_second: 26.0,
        seed: 2_083,
        amplitude: sample_from_f64(0.14 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;
    let puff_env = attack_sustain_release_envelope(frames, sample_rate, 0.002, 1.0, 0.012)?;
    let puff = control_gain(&puff_raw, FramePosition::new(0), &puff_env)
        .map_err(|_| GmPresetError::DspFailure)?;

    mix_mono(&[
        (main_pipe, 1.0),
        (wobble_pipe, 1.0),
        (steam, 1.0),
        (puff, 1.0),
    ])
}

/// GM Program 84: **Lead 4 (chiff)**.
///
/// # Target instrument characteristics
/// Chiff synth lead combining a clear sawtooth harmonic core with a bold,
/// airy percussive "chiff" breath burst riding right on top of the note
/// attack.
///
/// # Synthesis rationale
/// - **Sawtooth lead core**: `14` `1 / n` harmonics (`12 ms` / `25 ms` ASR,
///   moderate `5.4 Hz` / `0.0055` vibrato, `6.5 kHz` low-pass).
/// - **Prominent attack chiff burst** ([`noise_band`]): dual damped band-passed
///   seeded noise transients (`3.4 * f0`, `Q = 1.3`, `damping = 28 s^-1`,
///   `0.42 * velocity`, `seed = 1084` + airy upper edge at `5.2 kHz`, `Q = 1.6`,
///   `damping = 42 s^-1`, `0.24 * velocity`, `seed = 2084`).
pub fn gm_084_lead_4_chiff(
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
    let partials = sawtooth_partials(14, 1.0);
    let raw_core = render_lead_osc(
        frequency_hz,
        velocity,
        &partials,
        LeadOscSpec {
            target_peak: 0.64,
            attack_seconds: 0.012,
            attack_curve: 1.0,
            release_seconds: 0.025,
            vibrato_onset_seconds: 0.12,
            vibrato_fade_seconds: 0.10,
            vibrato_rate_hz: 5.4,
            vibrato_depth: 0.005_5,
            phase_cycles: 0.0,
        },
        frames,
        sample_rate,
    )?;
    let core = apply_lowpass(&raw_core, 6_500.0, sample_rate)?;

    // Strong percussive breath chiff across the attack (~50-80 ms).
    let chiff_main_raw = noise_band(NoiseBandSpec {
        center_frequency_hz: (3.4 * frequency_hz).clamp(2_000.0, nyquist * 0.72),
        q: 1.3,
        damping_rate_per_second: 28.0,
        seed: 1_084,
        amplitude: sample_from_f64(0.42 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;
    let chiff_env = attack_sustain_release_envelope(frames, sample_rate, 0.002, 1.0, 0.012)?;
    let chiff_main = control_gain(&chiff_main_raw, FramePosition::new(0), &chiff_env)
        .map_err(|_| GmPresetError::DspFailure)?;

    let chiff_air_raw = noise_band(NoiseBandSpec {
        center_frequency_hz: 5_200.0_f64.min(nyquist * 0.76),
        q: 1.6,
        damping_rate_per_second: 42.0,
        seed: 2_084,
        amplitude: sample_from_f64(0.24 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;
    let chiff_air = control_gain(&chiff_air_raw, FramePosition::new(0), &chiff_env)
        .map_err(|_| GmPresetError::DspFailure)?;

    mix_mono(&[(core, 1.0), (chiff_main, 1.0), (chiff_air, 1.0)])
}

/// GM Program 85: **Lead 5 (charang)**.
///
/// # Target instrument characteristics
/// Bright, plucked guitar/charango-inspired synth lead: detuned bright
/// sawtooth oscillators shaped by a brisk percussive decay envelope with a
/// subtle metallic/body resonance shimmer.
///
/// # Synthesis rationale
/// - **3 detuned bright sawtooth layers** ([`additive_with_amplitude`]):
///   `[-9.0, 0.0, +9.0]` cents, `16` `1 / n` partials with staggered initial
///   phases `(0.00, 0.31, 0.67)`.
/// - **Brisk plucked decay**: [`exp_attack_decay_envelope`] (`4 ms` attack,
///   `decay = 5.5 s^-1` — decaying rapidly compared to sustained
///   [`gm_082_lead_2_sawtooth`]) plus a `12 ms` click-free tail fade.
/// - **Subtle resonant body**: `18%` wet parallel 2-mode [`resonator_bank`]
///   (`1.6 kHz`, `3.1 kHz`).
pub fn gm_085_lead_5_charang(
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
    const DETUNE_LAYERS: [(f64, f64); 3] = [(-9.0, 0.00), (0.0, 0.31), (9.0, 0.67)];
    let base_partials = sawtooth_partials(16, 1.0);
    let pluck_env = exp_attack_decay_envelope(frames, sample_rate, 0.004, 5.5)?;
    let tail_fade = attack_sustain_release_envelope(frames, sample_rate, 0.0, 1.0, 0.012)?;

    let mut layers = Vec::with_capacity(DETUNE_LAYERS.len());
    for (cents, phase_cycles) in DETUNE_LAYERS {
        let layer_hz = (frequency_hz * 2.0_f64.powf(cents / 1_200.0)).min(nyquist * 0.95);
        let active: Vec<(f64, f64)> = base_partials
            .iter()
            .filter_map(|&(ratio, w)| {
                let hz = ratio * layer_hz;
                if hz < nyquist { Some((hz, w)) } else { None }
            })
            .collect();
        let weight_sum: f64 = active.iter().map(|&(_, w)| w).sum();
        if weight_sum <= 0.0 {
            continue;
        }
        let mut partials = Vec::with_capacity(active.len());
        for (hz, w) in active {
            partials.push(SinePartial {
                frequency_hz: hz,
                amplitude: sample_from_f64(0.30 * velocity * (w / weight_sum))?,
                phase_cycles,
            });
        }
        let voice = additive_with_amplitude(
            &AdditiveSpec {
                partials,
                frames,
                sample_rate,
            },
            &pluck_env,
        )
        .map_err(|_| GmPresetError::DspFailure)?;
        layers.push((voice, 1.0));
    }

    let dry_plucked = mix_mono(&layers)?;

    // Thin bright plucked-string body resonance.
    let modes: Vec<ResonatorMode> = [(1_600.0, 260.0, 0.36), (3_100.0, 420.0, 0.24)]
        .into_iter()
        .filter(|&(hz, _, _)| hz < nyquist)
        .map(
            |(frequency_hz, damping_rate_per_second, amplitude)| ResonatorMode {
                frequency_hz,
                damping_rate_per_second,
                amplitude,
            },
        )
        .collect();
    let resonated = if modes.is_empty() {
        dry_plucked
    } else {
        let wet = resonator_bank(&dry_plucked, &ResonatorBankSpec { modes, sample_rate })
            .map_err(|_| GmPresetError::DspFailure)?;
        mix_mono(&[(dry_plucked, 0.82), (wet, 0.18)])?
    };

    control_gain(&resonated, FramePosition::new(0), &tail_fade)
        .map_err(|_| GmPresetError::DspFailure)
}

/// GM Program 86: **Lead 6 (voice)**.
///
/// # Target instrument characteristics
/// Expressive singing vocal-synth lead with a rounded vowel formant sitting
/// midway between Japanese `/a/` and `/o/` (`/ɔ/`-like warm open vocal tone),
/// singing vibrato, and gentle airy breath.
///
/// # Synthesis rationale
/// - **Midpoint `/a/`–`/o/` formant synthesis** ([`formant_synth`]):
///   interpolates between [`crate::presets::sources::formant_vowel_a`]
///   (`750 / 1200 / 2600 Hz`) and [`crate::presets::sources::formant_vowel_o`]
///   (`480 / 850 / 2500 Hz`) to `F1 = 615 Hz`, `F2 = 1025 Hz`, `F3 = 2550 Hz`,
///   driven with built-in vocal vibrato (`5.5 Hz`, `depth = 0.0085` ≈
///   `±15 cents`).
/// - **Lip-radiation shelf** ([`biquad`] `HighShelf`, `+10 dB @ 750 Hz`):
///   compensates for undifferentiated Rosenberg glottal rolloff so the singing
///   formants project cleanly.
/// - **Breath & envelope**: faint vocal breath (`2.2 kHz`, `0.015 * velocity`,
///   `seed = 1086`) and smooth `45 ms` / `32 ms` ASR fade.
pub fn gm_086_lead_6_voice(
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
    let vib_depth = 0.008_5_f64
        .min(((nyquist / frequency_hz) - 1.0) * 0.4)
        .max(0.0);

    // Midpoint between crate's /a/ (750, 1200, 2600 Hz) and /o/ (480, 850, 2500 Hz).
    let raw_formants = [
        Formant {
            frequency_hz: 615.0,
            bandwidth_hz: 75.0,
            amplitude: 1.0,
        },
        Formant {
            frequency_hz: 1_025.0,
            bandwidth_hz: 92.0,
            amplitude: 0.62,
        },
        Formant {
            frequency_hz: 2_550.0,
            bandwidth_hz: 130.0,
            amplitude: 0.25,
        },
    ];
    let mut formants: Vec<Formant> = raw_formants
        .into_iter()
        .filter(|f| f.frequency_hz < nyquist * 0.92)
        .collect();
    if formants.is_empty() {
        formants.push(Formant {
            frequency_hz: (nyquist * 0.5).max(100.0),
            bandwidth_hz: 75.0,
            amplitude: 1.0,
        });
    }

    let vocal_raw = formant_synth(&FormantSynthSpec {
        frequency_hz,
        open_quotient: 0.60,
        skew: 0.70,
        amplitude: sample_from_f64(0.11 * velocity)?,
        keyframes: vec![FormantKeyframe {
            at_frame: 0,
            formants,
        }],
        vibrato_rate_hz: 5.5,
        vibrato_depth: vib_depth,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;

    let radiated = apply_biquad(
        &vocal_raw,
        BiquadKind::HighShelf,
        750.0,
        1.0,
        10.0,
        sample_rate,
    )?;

    let breath_raw = noise_band(NoiseBandSpec {
        center_frequency_hz: 2_200.0_f64.min(nyquist * 0.75),
        q: 1.4,
        damping_rate_per_second: 0.0,
        seed: 1_086,
        amplitude: sample_from_f64(0.015 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;

    let combined = mix_mono(&[(radiated, 1.0), (breath_raw, 1.0)])?;
    let env = attack_sustain_release_envelope(frames, sample_rate, 0.045, 1.15, 0.032)?;
    control_gain(&combined, FramePosition::new(0), &env).map_err(|_| GmPresetError::DspFailure)
}

/// GM Program 87: **Lead 7 (fifths)**.
///
/// # Target instrument characteristics
/// Thick, soaring classic prog-rock / analog synth lead tuned in **parallel
/// perfect fifths** (`1.0 * f0` root + `1.5 * f0` upper fifth) using stacked
/// sawtooth oscillators.
///
/// # Synthesis rationale
/// Combines two sawtooth harmonic layers with shared phase-locked vibrato
/// (`5.3 Hz`, `depth = 0.0055`, `14 ms` / `28 ms` ASR, `7.0 kHz` low-pass):
/// - **Root layer (`1.0 * f0`)**: `14` `1 / n` sawtooth partials (`target_peak
///   = 0.44`).
/// - **Perfect-fifth layer (`1.5 * f0`)**: `12` `1 / n` sawtooth partials
///   (`target_peak = 0.36`, slight phase offset `0.17`), giving strong spectral
///   projection at `1.5 * f0` well above the root's `2.0 * f0` harmonic.
pub fn gm_087_lead_7_fifths(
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
    let root_partials = sawtooth_partials(14, 1.0);
    let root = render_lead_osc(
        frequency_hz,
        velocity,
        &root_partials,
        LeadOscSpec {
            target_peak: 0.44,
            attack_seconds: 0.014,
            attack_curve: 1.0,
            release_seconds: 0.028,
            vibrato_onset_seconds: 0.11,
            vibrato_fade_seconds: 0.10,
            vibrato_rate_hz: 5.3,
            vibrato_depth: 0.005_5,
            phase_cycles: 0.0,
        },
        frames,
        sample_rate,
    )?;

    let combined = if 1.5 * frequency_hz < nyquist {
        let fifth_partials = sawtooth_partials(12, 1.5);
        let fifth = render_lead_osc(
            frequency_hz,
            velocity,
            &fifth_partials,
            LeadOscSpec {
                target_peak: 0.36,
                attack_seconds: 0.014,
                attack_curve: 1.0,
                release_seconds: 0.028,
                vibrato_onset_seconds: 0.11,
                vibrato_fade_seconds: 0.10,
                vibrato_rate_hz: 5.3,
                vibrato_depth: 0.005_5,
                phase_cycles: 0.17,
            },
            frames,
            sample_rate,
        )?;
        mix_mono(&[(root, 1.0), (fifth, 1.0)])?
    } else {
        root
    };

    apply_lowpass(&combined, 7_000.0, sample_rate)
}

/// GM Program 88: **Lead 8 (bass + lead)**.
///
/// # Target instrument characteristics
/// Dual-layer unison monosynth patch combining a heavy **sub-octave bass
/// foundation (`frequency_hz / 2`)** with a cutting **upper sawtooth lead
/// (`frequency_hz`)**.
///
/// # Layer architecture & intent
/// 1. **Sub-octave bass layer (`0.5 * f0`)**: anchors the low end by blending a
///    pure sine sub-oscillator (`0.5 * f0`) with a hollow square-wave bass
///    (odd harmonics of `0.5 * f0`: `0.5, 1.5, 2.5, 3.5, 4.5 * f0`) filtered
///    through a warm `1.6 kHz` low-pass so the bass stays punchy without
///    crowding the lead's upper harmonics.
/// 2. **Upper sawtooth lead layer (`1.0 * f0`)**: `14`-partial `1 / n` sawtooth
///    with light vibrato (`5.4 Hz`, `depth = 0.0050`, `6.8 kHz` low-pass)
///    providing melodic cut and presence above the bass.
///
/// Both layers share a snappy `10 ms` attack and `26 ms` click-free release.
pub fn gm_088_lead_8_bass_lead(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    // Layer 1: sub-octave bass (0.5 * f0) = pure sine sub + square-wave odd harmonics.
    const SUB_BASS_PARTIALS: [(f64, f64); 5] = [
        // Sub-octave fundamental (sine reinforcement + square 1st harmonic).
        (0.5, 1.60),
        // Square 3rd, 5th, 7th, 9th harmonics of (0.5 * f0).
        (1.5, 1.0 / 3.0),
        (2.5, 1.0 / 5.0),
        (3.5, 1.0 / 7.0),
        (4.5, 1.0 / 9.0),
    ];
    let sub_raw = render_lead_osc(
        frequency_hz,
        velocity,
        &SUB_BASS_PARTIALS,
        LeadOscSpec {
            target_peak: 0.44,
            attack_seconds: 0.010,
            attack_curve: 1.0,
            release_seconds: 0.026,
            // Steady bass anchor (no vibrato on the sub layer).
            vibrato_onset_seconds: 0.0,
            vibrato_fade_seconds: 0.01,
            vibrato_rate_hz: 0.0,
            vibrato_depth: 0.0,
            phase_cycles: 0.0,
        },
        frames,
        sample_rate,
    )?;
    let bass_layer = apply_lowpass(&sub_raw, 1_600.0, sample_rate)?;

    // Layer 2: upper sawtooth lead (1.0 * f0) cutting clearly above the bass.
    let lead_partials = sawtooth_partials(14, 1.0);
    let lead_raw = render_lead_osc(
        frequency_hz,
        velocity,
        &lead_partials,
        LeadOscSpec {
            target_peak: 0.42,
            attack_seconds: 0.010,
            attack_curve: 1.0,
            release_seconds: 0.026,
            vibrato_onset_seconds: 0.12,
            vibrato_fade_seconds: 0.10,
            vibrato_rate_hz: 5.4,
            vibrato_depth: 0.005_0,
            phase_cycles: 0.11,
        },
        frames,
        sample_rate,
    )?;
    let lead_layer = apply_lowpass(&lead_raw, 6_800.0, sample_rate)?;

    mix_mono(&[(bass_layer, 1.0), (lead_layer, 1.0)])
}

#[cfg(test)]
mod tests {
    use super::super::test_helpers::{rms_slice, sample_rate};
    use super::*;
    use crate::analysis::{AnalysisWindow, spectrum};

    fn band_energy(
        buffer: &AudioBuffer,
        start_frame: usize,
        fft_size: usize,
        rate: SampleRate,
        center_hz: f64,
        half_width_hz: f64,
    ) -> f64 {
        let ch = buffer.channel(0).unwrap();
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
        let bin_hz = rate.get() as f64 / fft_size as f64;
        let lo = ((center_hz - half_width_hz) / bin_hz).floor().max(0.0) as usize;
        let hi = ((center_hz + half_width_hz) / bin_hz)
            .ceil()
            .min((spec.magnitudes.len() - 1) as f64) as usize;
        spec.magnitudes[lo..=hi].iter().map(|&m| m * m).sum()
    }

    #[test]
    fn lead_1_square_even_harmonic_energy_is_much_smaller_than_odd() {
        let rate = sample_rate();
        let fft_size = 16_384_usize;
        let frames = FrameCount::new(32_768);
        let f0 = 261.625_565_300_598_6; // C4

        let square = gm_081_lead_1_square(f0, 0.8, frames, rate).unwrap();
        let odd: f64 = [1, 3, 5, 7, 9]
            .into_iter()
            .map(|k| band_energy(&square, 8_192, fft_size, rate, k as f64 * f0, 18.0))
            .sum();
        let even: f64 = [2, 4, 6, 8]
            .into_iter()
            .map(|k| band_energy(&square, 8_192, fft_size, rate, k as f64 * f0, 18.0))
            .sum();

        assert!(
            even < odd * 0.02,
            "expected Lead 1 (square) even harmonic energy ({even:.8}) << odd harmonic energy ({odd:.8})"
        );
    }

    #[test]
    fn lead_7_fifths_has_strong_1_5x_harmonic_energy_above_second_harmonic() {
        let rate = sample_rate();
        let fft_size = 16_384_usize;
        let frames = FrameCount::new(32_768);
        let f0 = 261.625_565_300_598_6; // C4

        let fifths = gm_087_lead_7_fifths(f0, 0.8, frames, rate).unwrap();
        let e_fifth = band_energy(&fifths, 8_192, fft_size, rate, 1.5 * f0, 18.0);
        let e_second = band_energy(&fifths, 8_192, fft_size, rate, 2.0 * f0, 18.0);

        assert!(
            e_fifth > e_second * 1.5,
            "expected Lead 7 (fifths) 1.5*f0 energy ({e_fifth:.6}) > 2.0*f0 energy ({e_second:.6})"
        );
    }

    #[test]
    fn lead_8_bass_lead_has_significant_sub_octave_component() {
        let rate = sample_rate();
        let fft_size = 16_384_usize;
        let frames = FrameCount::new(32_768);
        let f0 = 261.625_565_300_598_6; // C4

        let bass_lead = gm_088_lead_8_bass_lead(f0, 0.8, frames, rate).unwrap();
        let saw_only = gm_082_lead_2_sawtooth(f0, 0.8, frames, rate).unwrap();

        let sub_e = band_energy(&bass_lead, 8_192, fft_size, rate, 0.5 * f0, 15.0);
        let fund_e = band_energy(&bass_lead, 8_192, fft_size, rate, f0, 15.0);
        let saw_sub_e = band_energy(&saw_only, 8_192, fft_size, rate, 0.5 * f0, 15.0);

        assert!(
            sub_e > fund_e * 0.25 && sub_e > saw_sub_e * 100.0,
            "expected Lead 8 sub-octave f0/2 energy ({sub_e:.6}) to be significant (f0={fund_e:.6}, saw_sub={saw_sub_e:.8})"
        );
    }

    #[test]
    fn lead_4_chiff_has_more_attack_noise_than_lead_2_sawtooth() {
        let rate = sample_rate();
        let frames = FrameCount::new(16_384);
        let fft_size = 4_096_usize; // first ~85 ms attack window
        let f0 = 440.0;
        let bin_hz = rate.get() as f64 / fft_size as f64;

        let chiff = gm_084_lead_4_chiff(f0, 0.8, frames, rate).unwrap();
        let saw = gm_082_lead_2_sawtooth(f0, 0.8, frames, rate).unwrap();

        let attack_non_harmonic_energy = |buf: &AudioBuffer| -> f64 {
            let ch = buf.channel(0).unwrap();
            let slice = AudioBuffer::from_channels(vec![ch[..fft_size].to_vec()]).unwrap();
            let spec = spectrum(
                &PositionedAudio::new(FramePosition::new(0), slice).unwrap(),
                rate,
                0,
                None,
                fft_size,
                AnalysisWindow::PeriodicHann,
            )
            .unwrap();
            let mut total = 0.0_f64;
            let mut noise = 0.0_f64;
            for (bin, &mag) in spec.magnitudes.iter().enumerate().skip(1) {
                let hz = bin as f64 * bin_hz;
                let e = mag * mag;
                total += e;
                let nearest_k = (hz / f0).round().max(1.0);
                if (hz - nearest_k * f0).abs() > 45.0 {
                    noise += e;
                }
            }
            noise / total
        };

        let chiff_noise = attack_non_harmonic_energy(&chiff);
        let saw_noise = attack_non_harmonic_energy(&saw);

        assert!(
            chiff_noise > saw_noise * 3.0,
            "expected Lead 4 (chiff) attack non-harmonic noise ratio ({chiff_noise:.5}) >> Lead 2 (sawtooth) ({saw_noise:.5})"
        );
    }

    #[test]
    fn lead_5_charang_decays_much_faster_than_lead_2_sawtooth() {
        let rate = sample_rate();
        let frames = FrameCount::new(38_400); // 0.8 s
        let f0 = 440.0;

        let charang = gm_085_lead_5_charang(f0, 0.8, frames, rate).unwrap();
        let saw = gm_082_lead_2_sawtooth(f0, 0.8, frames, rate).unwrap();

        let early_end = 4_800_usize; // [0.00 s, 0.10 s)
        let late_start = 19_200_usize; // [0.40 s, 0.70 s)
        let late_end = 33_600_usize;

        let charang_ch = charang.channel(0).unwrap();
        let saw_ch = saw.channel(0).unwrap();

        let charang_ratio =
            rms_slice(&charang_ch[late_start..late_end]) / rms_slice(&charang_ch[..early_end]);
        let saw_ratio = rms_slice(&saw_ch[late_start..late_end]) / rms_slice(&saw_ch[..early_end]);

        assert!(
            charang_ratio < saw_ratio * 0.25,
            "expected Lead 5 (charang) late/early RMS ratio ({charang_ratio:.4}) << Lead 2 (sawtooth) ({saw_ratio:.4})"
        );
    }
}
