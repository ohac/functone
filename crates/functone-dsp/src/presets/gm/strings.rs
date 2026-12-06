//! General MIDI Series 6: Strings family (Programs 41–48).
//!
//! Bowed solo and ensemble strings built by layering phase-locked
//! [`crate::vibrato_atom`] harmonic partials with click-free attack/release
//! fades, plucked orchestral strings ([`crate::karplus_strong`]), and
//! circular-membrane [`crate::damped_sine`] + [`crate::chirplet`] Timpani.

use super::{
    GmPresetError, attack_sustain_release_envelope, linear_attack_envelope, mix_mono,
    sample_from_f64, silence_if_empty_or_zero, validate_note,
};
use crate::{
    AdditiveSpec, BiquadKind, BiquadSpec, ChirpletSpec, ControlSignal, DampedSineSpec,
    KarplusStrongSpec, NoiseBandSpec, SinePartial, VibratoAtomSpec, additive_with_amplitude,
    biquad, chirplet, control_gain, damped_sine, karplus_strong, noise_band, vibrato_atom,
};
use functone_core::{AudioBuffer, FrameCount, FramePosition, PositionedAudio, SampleRate};

#[derive(Clone, Copy)]
struct BowedStringParams {
    partials: usize,
    rolloff: f64,
    /// Optional multiplier boosting partial 1 (fundamental warmth for cello/contrabass).
    fundamental_boost: f64,
    /// Optional multiplier boosting partial 2.
    second_partial_boost: f64,
    attack_seconds: f64,
    attack_curve: f64,
    release_seconds: f64,
    vibrato_onset_seconds: f64,
    vibrato_fade_seconds: f64,
    vibrato_rate_hz: f64,
    vibrato_depth: f64,
    target_peak: f64,
}

/// Renders a sustained bowed string by stacking phase-locked [`vibrato_atom`]
/// harmonics crossfaded in after the initial bow attack, wrapped in a
/// click-free ASR envelope.
fn render_bowed_vibrato_string(
    frequency_hz: f64,
    velocity: f64,
    params: BowedStringParams,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    let nyquist = sample_rate.get() as f64 / 2.0;
    let vib_depth = params
        .vibrato_depth
        .min(((nyquist / frequency_hz) - 1.0) * 0.5)
        .max(0.0);

    let mut active = Vec::new();
    for k in 1..=params.partials {
        let kf = k as f64;
        let hz = kf * frequency_hz;
        if hz * (1.0 + vib_depth) >= nyquist {
            break;
        }
        let mut weight = 1.0 / kf.powf(params.rolloff);
        if k == 1 {
            weight *= params.fundamental_boost;
        } else if k == 2 {
            weight *= params.second_partial_boost;
        }
        active.push((hz, weight));
    }
    let weight_sum: f64 = active.iter().map(|&(_, w)| w).sum();
    if weight_sum <= 0.0 {
        return Err(GmPresetError::InvalidFrequency);
    }

    let mut straight_layers = Vec::with_capacity(active.len());
    let mut vib_layers = Vec::with_capacity(active.len());
    for (hz, weight) in active {
        let amp = sample_from_f64(params.target_peak * velocity * (weight / weight_sum))?;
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
            vibrato_rate_hz: params.vibrato_rate_hz,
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

    // Crossfade smoothly from straight bow attack into delayed vibrato sustain.
    let len = usize::try_from(frames.get()).map_err(|_| GmPresetError::Allocation)?;
    let rate = sample_rate.get() as f64;
    let fade = params.vibrato_fade_seconds.max(0.001);
    let mut straight_gain = Vec::with_capacity(len);
    let mut vib_gain = Vec::with_capacity(len);
    for n in 0..len {
        let t = n as f64 / rate;
        let xfade = ((t - params.vibrato_onset_seconds) / fade).clamp(0.0, 1.0);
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

    let env = attack_sustain_release_envelope(
        frames,
        sample_rate,
        params.attack_seconds,
        params.attack_curve,
        params.release_seconds,
    )?;
    control_gain(&blended, FramePosition::new(0), &env).map_err(|_| GmPresetError::DspFailure)
}

/// Applies a Butterworth (`Q = 1/sqrt(2)`) low-pass filter to a mono buffer.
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

/// GM Program 41: **Violin**.
///
/// # Target instrument characteristics
/// Solo bowed violin: bright Helmholtz slip-stick harmonic spectrum close to
/// `1 / n`, smooth bow onset (`~65 ms`), and expressive `~5.6 Hz` vibrato
/// (`±0.55%` ≈ `±9.5 cents`) entering after the initial bow articulation
/// (`~0.15 s`).
///
/// # Synthesis rationale
/// Stacks `12` phase-locked [`vibrato_atom`] partials (`rolloff = 1.05`,
/// shared `vibrato_rate_hz = 5.6`, `vibrato_depth = 0.0055`) crossfaded in
/// smoothly from an unmodulated [`damped_sine`] onset over `[120 ms, 240 ms]`,
/// wrapped in a `65 ms` / `25 ms` click-free ASR envelope.
pub fn gm_041_violin(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    const PARAMS: BowedStringParams = BowedStringParams {
        partials: 12,
        // Bright near-1/n Helmholtz bowed-string slope.
        rolloff: 1.05,
        fundamental_boost: 1.0,
        second_partial_boost: 1.0,
        attack_seconds: 0.065,
        attack_curve: 1.2,
        release_seconds: 0.025,
        // Delayed vibrato blooms around 0.15 s after bow onset.
        vibrato_onset_seconds: 0.120,
        vibrato_fade_seconds: 0.120,
        vibrato_rate_hz: 5.6,
        vibrato_depth: 0.005_5,
        target_peak: 0.72,
    };
    render_bowed_vibrato_string(frequency_hz, velocity, PARAMS, frames, sample_rate)
}

/// GM Program 42: **Viola**.
///
/// # Target instrument characteristics
/// Alto bowed string: darker, warmer, slightly more veiled than the violin
/// with a marginally slower bow response and a slightly slower, deeper
/// lyrical vibrato.
///
/// # Synthesis rationale
/// Follows [`gm_041_violin`] with steeper harmonic `rolloff = 1.45` (`10`
/// partials), `85 ms` attack / `30 ms` release, and slower, deeper delayed
/// vibrato (`5.0 Hz`, `depth = 0.0070` ≈ `±12 cents`).
pub fn gm_042_viola(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    const PARAMS: BowedStringParams = BowedStringParams {
        partials: 10,
        // Darker than Violin (1.45 vs 1.05).
        rolloff: 1.45,
        fundamental_boost: 1.05,
        second_partial_boost: 1.05,
        attack_seconds: 0.085,
        attack_curve: 1.25,
        release_seconds: 0.030,
        vibrato_onset_seconds: 0.140,
        vibrato_fade_seconds: 0.140,
        // Slightly slower and deeper vibrato than Violin.
        vibrato_rate_hz: 5.0,
        vibrato_depth: 0.007_0,
        target_peak: 0.72,
    };
    render_bowed_vibrato_string(frequency_hz, velocity, PARAMS, frames, sample_rate)
}

/// GM Program 43: **Cello**.
///
/// # Target instrument characteristics
/// Rich, resonant baritone/tenor bowed string with thick lower harmonics,
/// darker upper overtones, deliberate bow weight (`~105 ms` onset), and a
/// wide, unhurried singing vibrato.
///
/// # Synthesis rationale
/// Stacks `9` phase-locked [`vibrato_atom`] partials (`rolloff = 1.75`) with
/// boosted lower harmonics (`fundamental_boost = 1.25`, `second_partial_boost
/// = 1.20`), `105 ms` attack / `35 ms` release, and relaxed `4.4 Hz` vibrato
/// (`depth = 0.0065`).
pub fn gm_043_cello(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    const PARAMS: BowedStringParams = BowedStringParams {
        partials: 9,
        // Rich, dark cello spectral rolloff with emphasized lower harmonics.
        rolloff: 1.75,
        fundamental_boost: 1.25,
        second_partial_boost: 1.20,
        attack_seconds: 0.105,
        attack_curve: 1.3,
        release_seconds: 0.035,
        vibrato_onset_seconds: 0.160,
        vibrato_fade_seconds: 0.160,
        // Unhurried warm cello vibrato.
        vibrato_rate_hz: 4.4,
        vibrato_depth: 0.006_5,
        target_peak: 0.74,
    };
    render_bowed_vibrato_string(frequency_hz, velocity, PARAMS, frames, sample_rate)
}

/// GM Program 44: **Contrabass** (arco / bowed).
///
/// # Target instrument characteristics
/// Bowed orchestral double bass: very dark, weighty fundamental-dominated
/// foundation, slow heavy-bow startup (`~160 ms`), and very restrained slow
/// vibrato to preserve orchestral bass intonation.
///
/// # Synthesis rationale
/// Stacks `7` partials with steep `rolloff = 2.25` and strong fundamental
/// emphasis (`1.35`), slow `160 ms` attack / `45 ms` release, and very subtle
/// late vibrato (`3.8 Hz`, `depth = 0.0020` ≈ `±3.5 cents`).
pub fn gm_044_contrabass(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    const PARAMS: BowedStringParams = BowedStringParams {
        partials: 7,
        // Very dark fundamental-dominated arco double bass.
        rolloff: 2.25,
        fundamental_boost: 1.35,
        second_partial_boost: 1.10,
        // Slow heavy-bow startup.
        attack_seconds: 0.160,
        attack_curve: 1.35,
        release_seconds: 0.045,
        vibrato_onset_seconds: 0.220,
        vibrato_fade_seconds: 0.200,
        // Very restrained vibrato keeping bass foundation solid.
        vibrato_rate_hz: 3.8,
        vibrato_depth: 0.002_0,
        target_peak: 0.76,
    };
    render_bowed_vibrato_string(frequency_hz, velocity, PARAMS, frames, sample_rate)
}

/// Fast bow-stroke tremolo rate in Hz for [`gm_045_tremolo_strings`] (`8–12 Hz` range).
const TREMOLO_STRINGS_RATE_HZ: f64 = 10.0;

/// GM Program 45: **Tremolo Strings**.
///
/// # Target instrument characteristics
/// Orchestral string section executing rapid unmeasured back-and-forth bow
/// tremolo (`~8–12 Hz`): lush detuned ensemble thickness combined with an
/// intense, shimmering fast amplitude pulsation.
///
/// # Synthesis rationale
/// - **3-player detuned ensemble** ([`additive_with_amplitude`]): layers 3
///   bowed harmonic voices (`10` partials, `rolloff = 1.25`) detuned by
///   `[-6.5, 0.0, +6.5]` cents with distinct initial phases `[0.0, 0.23, 0.61]`
///   for organic section width.
/// - **Rapid bow tremolo** ([`control_gain`]): `10.0 Hz` sinusoidal amplitude
///   modulation (`depth = 0.48`, gain oscillating in `[0.52, 1.00]`) combined
///   with a `45 ms` attack and `30 ms` click-free release fade.
pub fn gm_045_tremolo_strings(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    const DETUNE_CENTS_AND_PHASE: [(f64, f64); 3] = [(-6.5, 0.0), (0.0, 0.23), (6.5, 0.61)];
    const PARTIALS: usize = 10;
    const ROLLOFF: f64 = 1.25;

    let nyquist = sample_rate.get() as f64 / 2.0;
    let unity = ControlSignal::constant(1.0).map_err(|_| GmPresetError::DspFailure)?;
    let mut layers = Vec::with_capacity(3);

    for (cents, phase_offset) in DETUNE_CENTS_AND_PHASE {
        let base_hz = (frequency_hz * 2.0_f64.powf(cents / 1_200.0)).min(nyquist * 0.999);
        let mut partials = Vec::new();
        let mut weight_sum = 0.0_f64;
        for k in 1..=PARTIALS {
            let kf = k as f64;
            let hz = kf * base_hz;
            if hz >= nyquist {
                break;
            }
            let w = 1.0 / kf.powf(ROLLOFF);
            weight_sum += w;
            partials.push((hz, w));
        }
        if weight_sum <= 0.0 {
            continue;
        }
        let sine_partials: Vec<SinePartial> = partials
            .into_iter()
            .map(|(hz, w)| {
                Ok(SinePartial {
                    frequency_hz: hz,
                    amplitude: sample_from_f64(0.28 * velocity * (w / weight_sum))?,
                    phase_cycles: phase_offset,
                })
            })
            .collect::<Result<_, GmPresetError>>()?;

        let layer = additive_with_amplitude(
            &AdditiveSpec {
                partials: sine_partials,
                frames,
                sample_rate,
            },
            &unity,
        )
        .map_err(|_| GmPresetError::DspFailure)?;
        layers.push((layer, 1.0));
    }

    if layers.is_empty() {
        return Err(GmPresetError::InvalidFrequency);
    }
    let ensemble = mix_mono(&layers)?;

    // Combine click-free ASR fade with 10 Hz bow-stroke amplitude tremolo (48% depth).
    let asr = attack_sustain_release_envelope(frames, sample_rate, 0.045, 1.1, 0.030)?;
    let len = usize::try_from(frames.get()).map_err(|_| GmPresetError::Allocation)?;
    let rate = sample_rate.get() as f64;
    let mut env_values = Vec::with_capacity(len);
    for n in 0..len {
        let t = n as f64 / rate;
        let base = asr.value_at(FramePosition::new(n as i64));
        let lfo = 0.5 * (1.0 - (core::f64::consts::TAU * TREMOLO_STRINGS_RATE_HZ * t).cos());
        let tremolo = 1.0 - 0.48 * lfo;
        env_values.push(base * tremolo);
    }
    let env = ControlSignal::samples(FramePosition::new(0), env_values)
        .map_err(|_| GmPresetError::DspFailure)?;
    control_gain(&ensemble, FramePosition::new(0), &env).map_err(|_| GmPresetError::DspFailure)
}

/// GM Program 46: **Pizzicato Strings**.
///
/// # Target instrument characteristics
/// Orchestral string section plucked with fingertips: short, rounded, woody,
/// dry pluck that dies out considerably faster than a classical nylon guitar
/// because orchestral bridges/strings are optimized for bowing rather than
/// long plucked sustain.
///
/// # Synthesis rationale
/// Uses a dark, rapidly damped [`karplus_strong`] string (`blend = 0.06`,
/// `damping = 0.038` vs nylon guitar's `0.008`, `seed = 1046`) followed by a
/// warm `2.2 kHz` Butterworth [`biquad`] low-pass filter.
pub fn gm_046_pizzicato_strings(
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
        // Fast ~3.8% per-period decay (much shorter than nylon guitar's 0.8%).
        damping: 0.038,
        // Dark, rounded finger-plucked orchestral string.
        blend: 0.06,
        seed: 1_046,
        amplitude: sample_from_f64(0.82 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;

    apply_lowpass(&plucked, 2_200.0, sample_rate)
}

/// GM Program 47: **Orchestral Harp**.
///
/// # Target instrument characteristics
/// Concert pedal harp: luminous, noble plucked string sitting tonally between
/// warm nylon guitar and bright steel guitar, with generous ringing sustain
/// and a full, singing fundamental reinforced by the large spruce soundboard.
///
/// # Synthesis rationale
/// - **Harp string** ([`karplus_strong`]): intermediate brightness `blend =
///   0.42` (midway between nylon `0.10` and steel `0.75`) and long sustain
///   `damping = 0.0022` (`seed = 1047`).
/// - **Fundamental reinforcement** ([`damped_sine`]): pure `1.0 * f0` body
///   ring (`0.24 * velocity`, `damping = 0.95 s^-1`, gentle `5 ms` onset)
///   layered via [`crate::mix`] for noble concert-harp fullness.
pub fn gm_047_orchestral_harp(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    let string = karplus_strong(KarplusStrongSpec {
        frequency_hz,
        // Long concert-harp ring (~0.22% loss/period).
        damping: 0.002_2,
        // Luminous brightness midway between nylon (0.10) and steel (0.75).
        blend: 0.42,
        seed: 1_047,
        amplitude: sample_from_f64(0.62 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;

    let body_raw = damped_sine(DampedSineSpec {
        frequency_hz,
        // Warm, noble soundboard fundamental ring (T60 ≈ 7.3 s).
        damping_rate_per_second: 0.95,
        amplitude: sample_from_f64(0.24 * velocity)?,
        phase_cycles: 0.0,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;
    let onset = linear_attack_envelope(frames, sample_rate, 0.005)?;
    let body = control_gain(&body_raw, FramePosition::new(0), &onset)
        .map_err(|_| GmPresetError::DspFailure)?;

    mix_mono(&[(string, 1.0), (body, 1.0)])
}

/// GM Program 48: **Timpani** (orchestral kettledrum).
///
/// # Target instrument characteristics
/// Tuned circular drumhead coupled to a copper/fiberglass kettle resonator,
/// struck with a soft felt-headed mallet. Air-loading shifts the preferred
/// `(m, 1)` circular membrane modes into near-harmonic ratios around the
/// principal `(1, 1)` pitch, accompanied by a brief downward pitch drop at
/// impact (from transient membrane tension increase) and a low felt-mallet
/// thump.
///
/// # Mode ratios and literature citation
/// Following Rossing (1982), *"The Physics of Kettledrums"*, Scientific
/// American 247(5), 172–178, and Fletcher & Rossing (1998), *The Physics of
/// Musical Instruments*, Ch. 18, the air-loaded preferred `(1,1)`, `(2,1)`,
/// `(3,1)`, and `(4,1)` modes of an orchestral timpani lie at approximately
/// **`1.000 : 1.503 : 1.994 : 2.440`** (prime, fifth, octave, major tenth —
/// notably without a strong `3.0 * f0` partial).
///
/// # Synthesis rationale
/// - **Membrane modes** ([`damped_sine`]): 4 circular-membrane modes at
///   `1.000`, `1.503`, `1.994`, and `2.440 * f0` with amplitudes `(0.44, 0.28,
///   0.16, 0.09)` and progressively faster decays `(1.1, 1.6, 2.4, 3.6) s^-1`.
/// - **Impact pitch drop** ([`chirplet`]): short `85 ms` attack chirp sweeping
///   from `1.05 * f0` down to `1.00 * f0` (`damping = 14.0 s^-1`, faded
///   cleanly over its last `10 ms` and zero-padded to `frames` by [`crate::mix`]).
/// - **Low felt mallet thump** ([`noise_band`]): brief low-frequency noise
///   burst (`180 Hz`, `Q = 1.0`, `damping = 55 s^-1`, `seed = 1048`, `0.18 *
///   velocity`).
pub fn gm_048_timpani(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    // Air-loaded circular membrane modes (Rossing 1982; Fletcher & Rossing 1998):
    // (ratio, damping_rate_per_second, relative_amplitude)
    const TIMPANI_MODES: [(f64, f64, f64); 4] = [
        // (1,1) principal mode (prime, T60 ≈ 6.3 s).
        (1.000, 1.1, 0.44),
        // (2,1) preferred fifth-above mode.
        (1.503, 1.6, 0.28),
        // (3,1) preferred near-octave mode.
        (1.994, 2.4, 0.16),
        // (4,1) upper kettle-drum membrane mode.
        (2.440, 3.6, 0.09),
    ];

    let nyquist = sample_rate.get() as f64 / 2.0;
    let rate = sample_rate.get() as f64;
    let mut layers = Vec::with_capacity(6);

    for (ratio, damping_rate_per_second, amp) in TIMPANI_MODES {
        let hz = ratio * frequency_hz;
        if hz < nyquist {
            let mode = damped_sine(DampedSineSpec {
                frequency_hz: hz,
                damping_rate_per_second,
                amplitude: sample_from_f64(amp * velocity)?,
                phase_cycles: 0.0,
                frames,
                sample_rate,
            })
            .map_err(|_| GmPresetError::DspFailure)?;
            layers.push((mode, 1.0));
        }
    }

    // Brief 85 ms impact pitch drop from 1.05 * f0 down to f0.
    let drop_frames = frames.get().min((0.085 * rate).round().max(1.0) as u64);
    let start_hz = (1.05 * frequency_hz).min(nyquist * 0.98);
    let drop_raw = chirplet(ChirpletSpec {
        start_frequency_hz: start_hz,
        end_frequency_hz: frequency_hz,
        damping_rate_per_second: 14.0,
        amplitude: sample_from_f64(0.26 * velocity)?,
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
        0.012,
    )?;
    let drop = control_gain(&drop_raw, FramePosition::new(0), &drop_env)
        .map_err(|_| GmPresetError::DspFailure)?;
    layers.push((drop, 1.0));

    // Low felt-mallet thump at the attack.
    let mallet_thump = noise_band(NoiseBandSpec {
        center_frequency_hz: 180.0_f64.min(nyquist * 0.75),
        q: 1.0,
        damping_rate_per_second: 55.0,
        seed: 1_048,
        amplitude: sample_from_f64(0.18 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;
    layers.push((mallet_thump, 1.0));

    mix_mono(&layers)
}

#[cfg(test)]
mod tests {
    use super::super::test_helpers::{rms_slice, sample_rate};
    use super::*;
    use crate::analysis::{AnalysisWindow, spectrum};

    #[test]
    fn violin_late_sustain_exhibits_vibrato_frequency_modulation() {
        let rate = sample_rate();
        let fs = rate.get() as f64;
        let frames = FrameCount::new(67_200); // 1.4 s
        let f0 = 440.0;

        let violin = gm_041_violin(f0, 0.8, frames, rate).unwrap();

        // Isolate the fundamental around 440 Hz with a bandpass filter before measuring zero crossings.
        let positioned = PositionedAudio::new(FramePosition::new(0), violin).unwrap();
        let bp_freq = ControlSignal::constant(f0).unwrap();
        let bp_q = ControlSignal::constant(2.5).unwrap();
        let bp_gain = ControlSignal::constant(0.0).unwrap();
        let bp_slope = ControlSignal::constant(1.0).unwrap();
        let fund = biquad(
            &positioned,
            &bp_freq,
            &bp_q,
            &bp_gain,
            &bp_slope,
            BiquadSpec {
                kind: BiquadKind::BandPass,
                sample_rate: rate,
            },
        )
        .unwrap();
        let ch = fund.buffer().channel(0).unwrap();

        // Measure positive-going zero crossings over [0.35 s, 1.25 s) (after vibrato onset at ~0.15 s).
        let start = (0.35 * fs) as usize;
        let end = (1.25 * fs) as usize;
        let mut crossings = Vec::new();
        for i in start..end.saturating_sub(1) {
            let a = ch[i].to_f64();
            let b = ch[i + 1].to_f64();
            if a <= 0.0 && b > 0.0 {
                let frac = -a / (b - a);
                crossings.push((i as f64 + frac) / fs);
            }
        }
        assert!(crossings.len() > 200, "expected sufficient pitch cycles");

        // Bin instantaneous cycle frequencies into 10 ms slots (100 Hz modulation sample rate).
        let slot_dt = 0.010_f64;
        let num_slots = ((0.90 / slot_dt).round()) as usize;
        let mut slot_sum = vec![0.0_f64; num_slots];
        let mut slot_cnt = vec![0_usize; num_slots];
        for pair in crossings.windows(2) {
            let t_mid = 0.5 * (pair[0] + pair[1]) - 0.35;
            let inst_hz = 1.0 / (pair[1] - pair[0]);
            let slot = (t_mid / slot_dt).floor() as isize;
            if (0..num_slots as isize).contains(&slot) {
                let idx = slot as usize;
                slot_sum[idx] += inst_hz;
                slot_cnt[idx] += 1;
            }
        }
        let freq_track: Vec<f64> = slot_sum
            .iter()
            .zip(&slot_cnt)
            .map(|(&s, &c)| {
                assert!(
                    c > 0,
                    "every 10 ms slot must contain at least one 440 Hz cycle"
                );
                s / c as f64
            })
            .collect();
        let mean_hz = freq_track.iter().sum::<f64>() / freq_track.len() as f64;
        let dev: Vec<f64> = freq_track.iter().map(|&f| f - mean_hz).collect();

        // Evaluate single-sided DFT magnitude of frequency deviation across 1..=15 Hz.
        let mod_rate = 1.0 / slot_dt; // 100 Hz
        let n = dev.len() as f64;
        let dft_mag = |f_mod: f64| -> f64 {
            let mut re = 0.0_f64;
            let mut im = 0.0_f64;
            for (i, &x) in dev.iter().enumerate() {
                let angle = core::f64::consts::TAU * f_mod * (i as f64) / mod_rate;
                re += x * angle.cos();
                im -= x * angle.sin();
            }
            2.0 * (re * re + im * im).sqrt() / n
        };

        let mut best_freq = 0.0_f64;
        let mut best_mag = 0.0_f64;
        let mut off_band_sum = 0.0_f64;
        let mut off_band_cnt = 0_usize;
        for step in 2..=30 {
            let f_mod = step as f64 * 0.5;
            let mag = dft_mag(f_mod);
            if mag > best_mag {
                best_mag = mag;
                best_freq = f_mod;
            }
            if !(4.0..=7.0).contains(&f_mod) {
                off_band_sum += mag;
                off_band_cnt += 1;
            }
        }
        let off_band_mean = off_band_sum / off_band_cnt as f64;

        assert!(
            (4.5..=6.5).contains(&best_freq),
            "expected Violin vibrato peak near 5–6 Hz, got {best_freq:.1} Hz (mag={best_mag:.3} Hz)"
        );
        assert!(
            best_mag > 1.2 && best_mag > off_band_mean * 6.0,
            "expected prominent vibrato frequency swing: peak={best_mag:.3} Hz, off_band={off_band_mean:.3} Hz"
        );
    }

    #[test]
    fn tremolo_strings_has_stronger_fast_amplitude_modulation_than_violin() {
        let rate = sample_rate();
        let frames = FrameCount::new(52_800); // 1.1 s
        let f0 = 440.0;

        let violin = gm_041_violin(f0, 0.8, frames, rate).unwrap();
        let tremolo = gm_045_tremolo_strings(f0, 0.8, frames, rate).unwrap();

        let hop = 480_usize; // 10 ms -> 100 Hz envelope rate
        let start = 7_200_usize; // 0.15 s
        let end = 45_600_usize; // 0.95 s
        let env_rate = rate.get() as f64 / hop as f64;

        let tremolo_band_depth = |buf: &AudioBuffer| -> f64 {
            let ch = buf.channel(0).unwrap();
            let env: Vec<f64> = ch[start..end].chunks_exact(hop).map(rms_slice).collect();
            let mean = env.iter().sum::<f64>() / env.len() as f64;
            assert!(mean > 0.0);
            let norm: Vec<f64> = env.iter().map(|&v| v / mean - 1.0).collect();
            let n = norm.len() as f64;
            let mut max_mag = 0.0_f64;
            // Scan 8.0..=12.0 Hz tremolo band in 0.5 Hz increments.
            for step in 16..=24 {
                let freq = step as f64 * 0.5;
                let mut re = 0.0_f64;
                let mut im = 0.0_f64;
                for (i, &x) in norm.iter().enumerate() {
                    let angle = core::f64::consts::TAU * freq * (i as f64) / env_rate;
                    re += x * angle.cos();
                    im -= x * angle.sin();
                }
                let mag = 2.0 * (re * re + im * im).sqrt() / n;
                max_mag = max_mag.max(mag);
            }
            max_mag
        };

        let violin_mod = tremolo_band_depth(&violin);
        let tremolo_mod = tremolo_band_depth(&tremolo);

        assert!(
            tremolo_mod > 0.12 && tremolo_mod > violin_mod * 5.0,
            "expected Tremolo Strings 8–12 Hz AM depth ({tremolo_mod:.4}) >> Violin ({violin_mod:.4})"
        );
    }

    #[test]
    fn pizzicato_decays_much_faster_than_violin() {
        let rate = sample_rate();
        let frames = FrameCount::new(38_400); // 0.8 s
        let f0 = 440.0;

        let violin = gm_041_violin(f0, 0.8, frames, rate).unwrap();
        let pizz = gm_046_pizzicato_strings(f0, 0.8, frames, rate).unwrap();

        let violin_ch = violin.channel(0).unwrap();
        let pizz_ch = pizz.channel(0).unwrap();

        // Compare late [0.40 s, 0.70 s) RMS relative to early [0.00 s, 0.12 s) RMS.
        let early_end = 5_760_usize;
        let late_start = 19_200_usize;
        let late_end = 33_600_usize;

        let violin_ratio =
            rms_slice(&violin_ch[late_start..late_end]) / rms_slice(&violin_ch[..early_end]);
        let pizz_ratio =
            rms_slice(&pizz_ch[late_start..late_end]) / rms_slice(&pizz_ch[..early_end]);

        assert!(
            pizz_ratio < violin_ratio * 0.15,
            "expected Pizzicato late/early RMS ratio ({pizz_ratio:.5}) << Violin ({violin_ratio:.5})"
        );
    }

    #[test]
    fn timpani_has_more_energy_near_1_5x_membrane_mode_than_3x() {
        let rate = sample_rate();
        let fft_size = 16_384_usize;
        let frames = FrameCount::new(fft_size as u64);
        let f0 = 110.0; // A2 timpani pitch
        let bin_hz = rate.get() as f64 / fft_size as f64;

        let timp = gm_048_timpani(f0, 0.8, frames, rate).unwrap();
        let spec = spectrum(
            &PositionedAudio::new(FramePosition::new(0), timp).unwrap(),
            rate,
            0,
            None,
            fft_size,
            AnalysisWindow::PeriodicHann,
        )
        .unwrap();

        let band_energy = |center_hz: f64, half_width_hz: f64| -> f64 {
            let lo = ((center_hz - half_width_hz) / bin_hz).floor().max(0.0) as usize;
            let hi = ((center_hz + half_width_hz) / bin_hz)
                .ceil()
                .min((spec.magnitudes.len() - 1) as f64) as usize;
            spec.magnitudes[lo..=hi].iter().map(|&m| m * m).sum()
        };

        let mode_1_5_energy = band_energy(1.503 * f0, 12.0);
        let harmonic_3_energy = band_energy(3.0 * f0, 12.0);

        assert!(
            mode_1_5_energy > harmonic_3_energy * 10.0,
            "expected Timpani 1.5x mode energy ({mode_1_5_energy:.6}) >> 3x harmonic ({harmonic_3_energy:.6})"
        );
    }
}
