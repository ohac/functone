//! General MIDI Series 12: Synth Pad family (Programs 89–96).
//!
//! Atmospheric sustained synthesizer pads characterized by **slow attacks** and
//! **time-evolving spectral brightness**.
//!
//! All envelopes in this module are parameterized by **physical time constants
//! in seconds** rather than fractions of `frames`, so long renders (`2–6 s`)
//! evolve naturally while short renders (e.g. `200 ms`) still trace the opening
//! of the pad cleanly without collapsing or clicking at the tail.

use super::{
    GmPresetError, buffer_to_control, mix_mono, sample_from_f64, silence_if_empty_or_zero,
    validate_note,
};
use crate::presets::sources::formant_vowel_a;
use crate::{
    AdditiveSpec, BiquadKind, BiquadSpec, ControlSignal, DampedSineSpec, FmSpec,
    ModulatedDelaySpec, NoiseBandSpec, SinePartial, VibratoAtomSpec, additive_with_amplitude,
    biquad, control_gain, damped_sine, fm_with_amplitude, formant_synth, modulated_delay,
    noise_band, vibrato_atom,
};
use functone_core::{AudioBuffer, FrameCount, FramePosition, PositionedAudio, Sample, SampleRate};

/// Builds a physical-seconds pad envelope with optional onset delay, power-law
/// attack (`u^attack_curve`), sustain at `1.0`, and click-free tail fade.
///
/// The attack rate depends solely on elapsed seconds `t = n / sample_rate`
/// rather than `frames`, while the tail release fade is clamped to at most a
/// quarter of `frames` so short buffers remain well-formed and non-silent.
fn pad_envelope(
    frames: FrameCount,
    sample_rate: SampleRate,
    delay_seconds: f64,
    attack_seconds: f64,
    attack_curve: f64,
    release_seconds: f64,
) -> Result<ControlSignal, GmPresetError> {
    let len = usize::try_from(frames.get()).map_err(|_| GmPresetError::Allocation)?;
    if len == 0 {
        return ControlSignal::samples(FramePosition::new(0), Vec::new())
            .map_err(|_| GmPresetError::DspFailure);
    }
    if len == 1 {
        return ControlSignal::samples(FramePosition::new(0), vec![1.0])
            .map_err(|_| GmPresetError::DspFailure);
    }

    let rate = sample_rate.get() as f64;
    let release_frames = if release_seconds > 0.0 {
        ((release_seconds * rate).round().max(1.0) as usize).min((len / 4).max(1))
    } else {
        0
    };
    let release_start = len.saturating_sub(release_frames);

    let mut values = Vec::with_capacity(len);
    for n in 0..len {
        let t = n as f64 / rate;
        let mut gain = if attack_seconds <= 0.0 {
            if t >= delay_seconds { 1.0 } else { 0.0 }
        } else {
            ((t - delay_seconds) / attack_seconds)
                .clamp(0.0, 1.0)
                .powf(attack_curve)
        };
        if release_frames > 0 && n >= release_start {
            let remaining = (len - 1 - n) as f64;
            gain *= remaining / release_frames as f64;
        }
        values.push(gain);
    }
    ControlSignal::samples(FramePosition::new(0), values).map_err(|_| GmPresetError::DspFailure)
}

/// Builds a smooth raised-cosine bell envelope in physical seconds over
/// `[start_seconds, end_seconds]`, peaking at `1.0` midway and returning to
/// `0.0` at both ends (used for dark -> bright -> dark pad sweeps).
fn sweep_bell_envelope(
    frames: FrameCount,
    sample_rate: SampleRate,
    start_seconds: f64,
    end_seconds: f64,
    release_seconds: f64,
) -> Result<ControlSignal, GmPresetError> {
    let len = usize::try_from(frames.get()).map_err(|_| GmPresetError::Allocation)?;
    if len == 0 {
        return ControlSignal::samples(FramePosition::new(0), Vec::new())
            .map_err(|_| GmPresetError::DspFailure);
    }
    let rate = sample_rate.get() as f64;
    let span = (end_seconds - start_seconds).max(0.001);
    let release_frames = if release_seconds > 0.0 && len > 1 {
        ((release_seconds * rate).round().max(1.0) as usize).min((len / 4).max(1))
    } else {
        0
    };
    let release_start = len.saturating_sub(release_frames);

    let mut values = Vec::with_capacity(len);
    for n in 0..len {
        let t = n as f64 / rate;
        let mut gain = if t <= start_seconds || t >= end_seconds {
            0.0
        } else {
            let u = (t - start_seconds) / span;
            0.5 * (1.0 - (core::f64::consts::TAU * u).cos())
        };
        if release_frames > 0 && n >= release_start {
            let remaining = (len - 1 - n) as f64;
            gain *= remaining / release_frames as f64;
        }
        values.push(gain);
    }
    ControlSignal::samples(FramePosition::new(0), values).map_err(|_| GmPresetError::DspFailure)
}

/// Applies a short click-free tail fade after a chorus/delay effect so the
/// final sample lands cleanly on zero.
fn apply_tail_fade(
    buffer: &AudioBuffer,
    release_seconds: f64,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    let frames = FrameCount::new(buffer.frame_count() as u64);
    let env = pad_envelope(frames, sample_rate, 0.0, 0.0, 1.0, release_seconds)?;
    control_gain(buffer, FramePosition::new(0), &env).map_err(|_| GmPresetError::DspFailure)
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

#[derive(Clone, Copy)]
struct DetunedSawPadSpec {
    partials: usize,
    rolloff: f64,
    fundamental_boost: f64,
    target_peak: f64,
}

/// Renders a detuned bank of additive harmonic saw-like pad layers sharing an
/// explicit amplitude envelope.
fn render_detuned_harmonic_bank(
    frequency_hz: f64,
    velocity: f64,
    detune_layers: &[(f64, f64)], // (cents, phase_cycles)
    spec: DetunedSawPadSpec,
    env: &ControlSignal,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    let nyquist = sample_rate.get() as f64 / 2.0;
    let layer_peak = spec.target_peak / (detune_layers.len() as f64).max(1.0);
    let mut rendered = Vec::with_capacity(detune_layers.len());

    for &(cents, phase_cycles) in detune_layers {
        let base_hz = (frequency_hz * 2.0_f64.powf(cents / 1_200.0)).min(nyquist * 0.96);
        let mut active = Vec::new();
        for k in 1..=spec.partials {
            let hz = k as f64 * base_hz;
            if hz >= nyquist {
                break;
            }
            let mut w = 1.0 / (k as f64).powf(spec.rolloff);
            if k == 1 {
                w *= spec.fundamental_boost;
            }
            active.push((hz, w));
        }
        let weight_sum: f64 = active.iter().map(|&(_, w)| w).sum();
        if weight_sum <= 0.0 {
            continue;
        }
        let mut partials = Vec::with_capacity(active.len());
        for (hz, w) in active {
            partials.push(SinePartial {
                frequency_hz: hz,
                amplitude: sample_from_f64(layer_peak * velocity * (w / weight_sum))?,
                phase_cycles,
            });
        }
        let layer = additive_with_amplitude(
            &AdditiveSpec {
                partials,
                frames,
                sample_rate,
            },
            env,
        )
        .map_err(|_| GmPresetError::DspFailure)?;
        rendered.push((layer, 1.0));
    }

    if rendered.is_empty() {
        return Err(GmPresetError::InvalidFrequency);
    }
    mix_mono(&rendered)
}

/// GM Program 89: **Pad 1 (new age)**.
///
/// # Target instrument characteristics
/// Bright, transparent, crystalline new-age synthesizer pad (D-50 / M1
/// lineage): a warm detuned sawtooth foundation crowned by a brighter harmonic
/// layer that opens slowly over time and high pure-sine crystalline shimmer.
///
/// # Synthesis rationale
/// - **Warm detuned sawtooth bed**: `3` detuned voices (`[-7, 0, +7]` cents,
///   `10` partials, `rolloff = 1.35`, `2.6 kHz` LPF) rising over `0.35 s`.
/// - **Late-blooming bright layer**: `2` detuned voices (`[-5, +5]` cents,
///   `16` partials, `rolloff = 1.0`, `1.1 kHz` HPF -> `7.5 kHz` LPF) opening
///   slowly from `0.25 s` over `1.10 s`.
/// - **Crystalline upper sine shimmer**: delicate high-octave sine partials at
///   `2 * f0`, `4 * f0`, `6 * f0` (`±3 cents` pair, `0.20 s` attack) adding
///   transparent bell-like air.
/// - **Light chorus** ([`modulated_delay`]): `0.55 Hz`, `mix = 0.25`, followed
///   by a click-free tail fade.
pub fn gm_089_pad_1_new_age(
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

    // Layer 1: warm detuned sawtooth pad foundation.
    let base_env = pad_envelope(frames, sample_rate, 0.0, 0.35, 1.2, 0.06)?;
    let base_raw = render_detuned_harmonic_bank(
        frequency_hz,
        velocity,
        &[(-7.0, 0.00), (0.0, 0.31), (7.0, 0.67)],
        DetunedSawPadSpec {
            partials: 10,
            rolloff: 1.35,
            fundamental_boost: 1.1,
            target_peak: 0.44,
        },
        &base_env,
        frames,
        sample_rate,
    )?;
    let base = apply_lowpass(&base_raw, 2_600.0, sample_rate)?;

    // Layer 2: brighter sawtooth layer opening slowly after 0.25 s.
    let bloom_env = pad_envelope(frames, sample_rate, 0.25, 1.10, 1.3, 0.06)?;
    let bloom_raw = render_detuned_harmonic_bank(
        frequency_hz,
        velocity,
        &[(-5.0, 0.13), (5.0, 0.59)],
        DetunedSawPadSpec {
            partials: 16,
            rolloff: 1.0,
            fundamental_boost: 0.7,
            target_peak: 0.28,
        },
        &bloom_env,
        frames,
        sample_rate,
    )?;
    let bloom_hp = apply_biquad(
        &bloom_raw,
        BiquadKind::HighPass,
        1_100.0,
        core::f64::consts::FRAC_1_SQRT_2,
        0.0,
        sample_rate,
    )?;
    let bloom = apply_lowpass(&bloom_hp, 7_500.0, sample_rate)?;

    // Layer 3: crystalline high-register pure-sine sparkle.
    let shimmer_env = pad_envelope(frames, sample_rate, 0.0, 0.20, 1.1, 0.06)?;
    let mut shimmer_partials = Vec::new();
    for &(ratio, weight) in &[(2.0, 0.45), (4.0, 0.35), (6.0, 0.20)] {
        for &(cents, phase) in &[(-3.0, 0.07), (3.0, 0.53)] {
            let hz = ratio * frequency_hz * 2.0_f64.powf(cents / 1_200.0);
            if hz < nyquist {
                shimmer_partials.push(SinePartial {
                    frequency_hz: hz,
                    amplitude: sample_from_f64(0.11 * velocity * weight)?,
                    phase_cycles: phase,
                });
            }
        }
    }
    let dry = if shimmer_partials.is_empty() {
        mix_mono(&[(base, 1.0), (bloom, 1.0)])?
    } else {
        let shimmer = additive_with_amplitude(
            &AdditiveSpec {
                partials: shimmer_partials,
                frames,
                sample_rate,
            },
            &shimmer_env,
        )
        .map_err(|_| GmPresetError::DspFailure)?;
        mix_mono(&[(base, 1.0), (bloom, 1.0), (shimmer, 1.0)])?
    };

    let chorused = modulated_delay(
        &dry,
        ModulatedDelaySpec {
            base_delay_seconds: 0.015,
            depth_seconds: 0.002_4,
            rate_hz: 0.55,
            phase_cycles: 0.0,
            feedback: 0.08,
            mix: 0.25,
            sample_rate,
        },
    )
    .map_err(|_| GmPresetError::DspFailure)?;

    apply_tail_fade(&chorused, 0.04, sample_rate)
}

/// GM Program 90: **Pad 2 (warm)**.
///
/// # Target instrument characteristics
/// Dark, velvety, comforting analog warm pad: sparse mellow harmonics, a very
/// slow physical-seconds swell (`~0.95 s` attack reaching half-peak around
/// `0.59 s`), and gentle stereo-style analog chorus warmth.
///
/// # Synthesis rationale
/// - **Dark mellow harmonic core**: `3` softly detuned voices (`[-6, 0, +6]`
///   cents, `6` partials, steep `rolloff = 2.0`, strong fundamental `1.35`),
///   filtered through a dark `1.2 kHz` [`biquad`] low-pass.
/// - **Very slow physical attack**: `pad_envelope` with `attack_seconds =
///   0.95`, `curve = 1.45`, `release_seconds = 0.08`.
/// - **Thin chorus** ([`modulated_delay`]): `0.45 Hz`, `depth = 2.0 ms`, `mix
///   = 0.22`, plus a clean tail fade.
pub fn gm_090_pad_2_warm(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    // Very slow 0.95 s attack (reaches 50% of peak at t ≈ 0.59 s).
    let env = pad_envelope(frames, sample_rate, 0.0, 0.95, 1.45, 0.08)?;
    let raw = render_detuned_harmonic_bank(
        frequency_hz,
        velocity,
        &[(-6.0, 0.00), (0.0, 0.37), (6.0, 0.71)],
        DetunedSawPadSpec {
            partials: 6,
            rolloff: 2.0,
            fundamental_boost: 1.35,
            target_peak: 0.72,
        },
        &env,
        frames,
        sample_rate,
    )?;
    let warm = apply_lowpass(&raw, 1_200.0, sample_rate)?;

    let chorused = modulated_delay(
        &warm,
        ModulatedDelaySpec {
            base_delay_seconds: 0.016,
            depth_seconds: 0.002_0,
            rate_hz: 0.45,
            phase_cycles: 0.0,
            feedback: 0.06,
            mix: 0.22,
            sample_rate,
        },
    )
    .map_err(|_| GmPresetError::DspFailure)?;

    apply_tail_fade(&chorused, 0.05, sample_rate)
}

/// GM Program 91: **Pad 3 (polysynth)**.
///
/// # Target instrument characteristics
/// Classic analog polysynth pad (Juno / Prophet / OB-Xa) positioned midway
/// between [`gm_089_pad_1_new_age`] and [`gm_090_pad_2_warm`] in both spectral
/// brightness and onset speed.
///
/// # Synthesis rationale
/// Combines `3` detuned sawtooth layers (`[-8, 0, +8]` cents, `12` partials,
/// `rolloff = 1.20`), a balanced `0.45 s` attack (`curve = 1.25`), a `3.2 kHz`
/// low-pass, and lush `0.70 Hz` analog [`modulated_delay`] chorus (`mix =
/// 0.35`) + tail fade.
pub fn gm_091_pad_3_polysynth(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    let env = pad_envelope(frames, sample_rate, 0.0, 0.45, 1.25, 0.06)?;
    let raw = render_detuned_harmonic_bank(
        frequency_hz,
        velocity,
        &[(-8.0, 0.05), (0.0, 0.41), (8.0, 0.79)],
        DetunedSawPadSpec {
            partials: 12,
            rolloff: 1.20,
            fundamental_boost: 1.0,
            target_peak: 0.68,
        },
        &env,
        frames,
        sample_rate,
    )?;
    let shaped = apply_lowpass(&raw, 3_200.0, sample_rate)?;

    let chorused = modulated_delay(
        &shaped,
        ModulatedDelaySpec {
            base_delay_seconds: 0.015,
            depth_seconds: 0.002_8,
            rate_hz: 0.70,
            phase_cycles: 0.0,
            feedback: 0.10,
            mix: 0.35,
            sample_rate,
        },
    )
    .map_err(|_| GmPresetError::DspFailure)?;

    apply_tail_fade(&chorused, 0.04, sample_rate)
}

/// GM Program 92: **Pad 4 (choir)**.
///
/// # Target instrument characteristics
/// Soft, lush vocal choir pad sustaining a gentle, wide "aah" (`/a/`) cushion:
/// clear vowel formant mound (`750–1200 Hz`), smooth choral detuning, slow pad
/// bloom, and airy breathiness.
///
/// # Synthesis rationale
/// - **3 detuned `/a/` formant voices** ([`formant_synth`] based on
///   [`formant_vowel_a`]): detuned by `[-11, 0, +11]` cents with staggered soft
///   vibrato (`4.6, 5.0, 5.4 Hz`, `depth = 0.0045`).
/// - **Lip-radiation & formant projection** ([`biquad`]): `+12 dB @ 750 Hz`
///   `HighShelf` (Fant/Klatt lip radiation) plus a gentle `+4.5 dB @ 950 Hz`
///   (`Q = 1.4`) `Peaking` lift centering the `/a/` `F1–F2` vowel mound clearly
///   above flanking valleys.
/// - **Airy breath + slow pad bloom**: thin `2.2 kHz` breath (`0.018 *
///   velocity`, `seed = 1092`) wrapped in a `0.60 s` attack / `0.08 s` release
///   pad envelope.
pub fn gm_092_pad_4_choir(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    const SINGERS: [(f64, f64); 3] = [(-11.0, 4.6), (0.0, 5.0), (11.0, 5.4)];
    let nyquist = sample_rate.get() as f64 / 2.0;
    let vib_depth = 0.004_5_f64
        .min(((nyquist / frequency_hz) - 1.0) * 0.4)
        .max(0.0);

    let mut layers = Vec::with_capacity(SINGERS.len());
    for (cents, vib_rate) in SINGERS {
        let singer_hz = (frequency_hz * 2.0_f64.powf(cents / 1_200.0)).min(nyquist * 0.94);
        let mut spec = formant_vowel_a(singer_hz, frames, sample_rate);
        spec.amplitude = sample_from_f64(0.05 * velocity)?;
        spec.vibrato_rate_hz = vib_rate;
        spec.vibrato_depth = vib_depth;
        let voice = formant_synth(&spec).map_err(|_| GmPresetError::DspFailure)?;
        layers.push((voice, 1.0));
    }

    let choir_raw = mix_mono(&layers)?;
    let shelf = apply_biquad(
        &choir_raw,
        BiquadKind::HighShelf,
        750.0,
        1.0,
        12.0,
        sample_rate,
    )?;
    let radiated = apply_biquad(&shelf, BiquadKind::Peaking, 950.0, 1.4, 4.5, sample_rate)?;

    let breath = noise_band(NoiseBandSpec {
        center_frequency_hz: 2_200.0_f64.min(nyquist * 0.75),
        q: 1.2,
        damping_rate_per_second: 0.0,
        seed: 1_092,
        amplitude: sample_from_f64(0.018 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;

    let combined = mix_mono(&[(radiated, 1.0), (breath, 1.0)])?;
    let env = pad_envelope(frames, sample_rate, 0.0, 0.60, 1.3, 0.08)?;
    control_gain(&combined, FramePosition::new(0), &env).map_err(|_| GmPresetError::DspFailure)
}

/// GM Program 93: **Pad 5 (bowed)**.
///
/// # Target instrument characteristics
/// Ethereal bowed-glass / rubbed-crystal / phantom string pad: slightly
/// inharmonic sinusoidal partials that each breathe and undulate slowly at
/// independent low-frequency rates.
///
/// # Synthesis rationale
/// Synthesizes `6` near-inharmonic partials (`1.000, 2.008, 2.992, 4.035,
/// 5.420, 6.910 * f0`) using [`vibrato_atom`] with ultra-slow pitch drift
/// (`0.29–0.71 Hz`, `depth = 0.0025`), each multiplied by an asynchronous slow
/// sinusoidal swelling LFO (`0.65 + 0.35 * sin(...)`) and wrapped in a `0.75 s`
/// attack / `0.08 s` release pad envelope.
pub fn gm_093_pad_5_bowed(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    // Near-inharmonic bowed-glass / crystal partials:
    // (ratio, weight, slow_lfo_hz, initial_phase_cycles)
    const GLASS_PARTIALS: [(f64, f64, f64, f64); 6] = [
        (1.000, 1.00, 0.37, 0.00),
        (2.008, 0.42, 0.53, 0.21),
        (2.992, 0.30, 0.29, 0.47),
        (4.035, 0.22, 0.61, 0.68),
        (5.420, 0.14, 0.43, 0.13),
        (6.910, 0.08, 0.71, 0.85),
    ];

    let nyquist = sample_rate.get() as f64 / 2.0;
    let rate = sample_rate.get() as f64;
    let len = usize::try_from(frames.get()).map_err(|_| GmPresetError::Allocation)?;

    let active: Vec<(f64, f64, f64, f64)> = GLASS_PARTIALS
        .into_iter()
        .filter(|&(ratio, _, _, _)| ratio * frequency_hz * 1.005 < nyquist)
        .collect();
    let weight_sum: f64 = active.iter().map(|&(_, w, _, _)| w).sum();
    if weight_sum <= 0.0 {
        return Err(GmPresetError::InvalidFrequency);
    }

    let mut layers = Vec::with_capacity(active.len());
    for (ratio, w, lfo_hz, phase) in active {
        let hz = ratio * frequency_hz;
        let vib_depth = 0.002_5_f64.min(((nyquist / hz) - 1.0) * 0.4).max(0.0);
        let raw_partial = vibrato_atom(VibratoAtomSpec {
            frequency_hz: hz,
            damping_rate_per_second: 0.0,
            vibrato_rate_hz: lfo_hz,
            vibrato_depth: vib_depth,
            vibrato_phase_cycles: phase,
            amplitude: sample_from_f64(0.68 * velocity * (w / weight_sum))?,
            phase_cycles: phase,
            frames,
            sample_rate,
        })
        .map_err(|_| GmPresetError::DspFailure)?;

        // Asynchronous slow amplitude undulation (0.30..=1.00) per partial.
        let mut lfo = Vec::with_capacity(len);
        for n in 0..len {
            let t = n as f64 / rate;
            let swell = 0.65 + 0.35 * (core::f64::consts::TAU * (lfo_hz * t + phase)).sin();
            lfo.push(swell);
        }
        let lfo_ctrl = ControlSignal::samples(FramePosition::new(0), lfo)
            .map_err(|_| GmPresetError::DspFailure)?;
        let undulating = control_gain(&raw_partial, FramePosition::new(0), &lfo_ctrl)
            .map_err(|_| GmPresetError::DspFailure)?;
        layers.push((undulating, 1.0));
    }

    let combined = mix_mono(&layers)?;
    let env = pad_envelope(frames, sample_rate, 0.0, 0.75, 1.35, 0.08)?;
    control_gain(&combined, FramePosition::new(0), &env).map_err(|_| GmPresetError::DspFailure)
}

/// GM Program 94: **Pad 6 (metallic)**.
///
/// # Target instrument characteristics
/// Cold, shimmering metallic bell-cloud pad with prominent inharmonic FM
/// sidebands laid smoothly under a slow pad attack.
///
/// # Synthesis rationale
/// Layers two parallel [`fm_with_amplitude`] voices driven by the classic
/// Chowning (1973) inharmonic bell ratio `1 : √2` (`1.41421356`):
/// - **Primary FM bell layer**: `carrier = 1.0 * f0`, `modulator = √2 * f0`
///   (`damping = 0.15 s^-1`), generating non-integer sidebands (`0.414 * f0`,
///   `2.414 * f0`, `1.828 * f0`, ...).
/// - **Upper metallic overtone FM layer**: `carrier = 2.756 * f0` (metallic
///   bar mode) modulated by `√2 * f0`, generating dense inharmonic metallic
///   partials (`1.342 * f0`, `2.756 * f0`, `4.170 * f0`, ...).
///
/// Both share a slow `0.65 s` attack / `0.08 s` release pad envelope and light
/// `0.50 Hz` [`modulated_delay`] chorus (`mix = 0.25`) + tail fade.
pub fn gm_094_pad_6_metallic(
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
    let env = pad_envelope(frames, sample_rate, 0.0, 0.65, 1.3, 0.08)?;

    // Classic Chowning inharmonic bell ratio (1 : sqrt(2)).
    let mod_hz = (core::f64::consts::SQRT_2 * frequency_hz).min(nyquist * 0.92);
    let mod_buf = damped_sine(DampedSineSpec {
        frequency_hz: mod_hz,
        // Very slow modulation decay gently softens the metallic sheen over several seconds.
        damping_rate_per_second: 0.15,
        amplitude: Sample::ONE,
        phase_cycles: 0.0,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;
    let modulator = buffer_to_control(&mod_buf)?;

    let main_dev = (0.88 * frequency_hz)
        .min((nyquist - frequency_hz) * 0.88)
        .max(0.0);
    let main_fm = fm_with_amplitude(
        &FmSpec {
            carrier_hz: frequency_hz,
            deviation_hz: main_dev,
            amplitude: sample_from_f64(0.46 * velocity)?,
            phase_cycles: 0.0,
            frames,
            sample_rate,
        },
        &modulator,
        &env,
    )
    .map_err(|_| GmPresetError::DspFailure)?;

    // Secondary inharmonic metallic overtone carrier at 2.756 * f0.
    let upper_carrier_hz = 2.756 * frequency_hz;
    let dry = if upper_carrier_hz < nyquist * 0.92 {
        let upper_dev = (0.65 * upper_carrier_hz)
            .min((nyquist - upper_carrier_hz) * 0.85)
            .max(0.0);
        let upper_fm = fm_with_amplitude(
            &FmSpec {
                carrier_hz: upper_carrier_hz,
                deviation_hz: upper_dev,
                amplitude: sample_from_f64(0.24 * velocity)?,
                phase_cycles: 0.19,
                frames,
                sample_rate,
            },
            &modulator,
            &env,
        )
        .map_err(|_| GmPresetError::DspFailure)?;
        mix_mono(&[(main_fm, 1.0), (upper_fm, 1.0)])?
    } else {
        main_fm
    };

    let chorused = modulated_delay(
        &dry,
        ModulatedDelaySpec {
            base_delay_seconds: 0.015,
            depth_seconds: 0.002_2,
            rate_hz: 0.50,
            phase_cycles: 0.0,
            feedback: 0.08,
            mix: 0.25,
            sample_rate,
        },
    )
    .map_err(|_| GmPresetError::DspFailure)?;

    apply_tail_fade(&chorused, 0.05, sample_rate)
}

/// GM Program 95: **Pad 7 (halo)**.
///
/// # Target instrument characteristics
/// Soft, round, luminous pad: a pure sinusoidal fundamental core surrounded by
/// a delicate angelic high-harmonic "halo" and enveloped in lush slow chorus.
///
/// # Synthesis rationale
/// - **Pure round sine core**: `1.0 * f0` (`1.00`) + soft `2.0 * f0` (`0.18`)
///   on a `0.65 s` attack / `0.08 s` release pad envelope.
/// - **High-harmonic halo**: faint detuned (`±5 cents`) crystalline overtones
///   (`3, 4, 5, 6, 8 * f0`) blooming gently after `0.15 s` over `0.90 s`.
/// - **Lush slow chorus** ([`modulated_delay`]): `17 ms` base delay, `±3.2 ms`
///   depth, `0.55 Hz`, `feedback = 0.12`, `mix = 0.38`, plus tail fade.
pub fn gm_095_pad_7_halo(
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

    // Layer 1: round sine-centered core.
    let core_env = pad_envelope(frames, sample_rate, 0.0, 0.65, 1.3, 0.08)?;
    let mut core_partials = vec![SinePartial {
        frequency_hz,
        amplitude: sample_from_f64(0.56 * velocity)?,
        phase_cycles: 0.0,
    }];
    if 2.0 * frequency_hz < nyquist {
        core_partials.push(SinePartial {
            frequency_hz: 2.0 * frequency_hz,
            amplitude: sample_from_f64(0.10 * velocity)?,
            phase_cycles: 0.0,
        });
    }
    let core = additive_with_amplitude(
        &AdditiveSpec {
            partials: core_partials,
            frames,
            sample_rate,
        },
        &core_env,
    )
    .map_err(|_| GmPresetError::DspFailure)?;

    // Layer 2: faint angelic upper-harmonic halo.
    let halo_env = pad_envelope(frames, sample_rate, 0.15, 0.90, 1.3, 0.08)?;
    let mut halo_partials = Vec::new();
    for &(ratio, weight) in &[
        (3.0, 0.070),
        (4.0, 0.060),
        (5.0, 0.045),
        (6.0, 0.035),
        (8.0, 0.025),
    ] {
        for &(cents, phase) in &[(-5.0, 0.11), (5.0, 0.63)] {
            let hz = ratio * frequency_hz * 2.0_f64.powf(cents / 1_200.0);
            if hz < nyquist {
                halo_partials.push(SinePartial {
                    frequency_hz: hz,
                    amplitude: sample_from_f64(0.50 * velocity * weight)?,
                    phase_cycles: phase,
                });
            }
        }
    }

    let dry = if halo_partials.is_empty() {
        core
    } else {
        let halo = additive_with_amplitude(
            &AdditiveSpec {
                partials: halo_partials,
                frames,
                sample_rate,
            },
            &halo_env,
        )
        .map_err(|_| GmPresetError::DspFailure)?;
        mix_mono(&[(core, 1.0), (halo, 1.0)])?
    };

    let chorused = modulated_delay(
        &dry,
        ModulatedDelaySpec {
            base_delay_seconds: 0.017,
            depth_seconds: 0.003_2,
            rate_hz: 0.55,
            phase_cycles: 0.0,
            feedback: 0.12,
            mix: 0.38,
            sample_rate,
        },
    )
    .map_err(|_| GmPresetError::DspFailure)?;

    apply_tail_fade(&chorused, 0.05, sample_rate)
}

/// GM Program 96: **Pad 8 (sweep)**.
///
/// # Target instrument characteristics
/// Classic slow spectral-sweep pad whose timbre evolves smoothly over several
/// seconds from **dark -> bright -> dark**, evoking an analog low-pass filter
/// sweeping open and closing back down across a lush detuned sawtooth bed.
///
/// # Synthesis rationale
/// Implements the dark -> bright -> dark sweep via physical-seconds envelope
/// crossfading across three filtered detuned sawtooth layers:
/// 1. **Dark foundation (`t >= 0 s`)**: `6`-partial warm detuned sawtooth
///    (`750 Hz` low-pass, `0.40 s` attack) active across the whole note, so
///    even short `frames` render cleanly.
/// 2. **Mid-sweep resonant layer (`0.4 s .. 5.6 s`)**: `14`-partial detuned
///    sawtooth with `+6 dB` peaking resonance at `1.8 kHz` (`4.5 kHz` LPF)
///    shaped by a raised-cosine bell peaking at `3.0 s`.
/// 3. **High-sweep brilliance layer (`0.8 s .. 5.2 s`)**: `18`-partial detuned
///    sawtooth (`1.2 kHz` HPF + `+5 dB` resonance at `3.2 kHz`) peaking at
///    `3.0 s` and receding smoothly back to the dark bed by `5.2 s`.
pub fn gm_096_pad_8_sweep(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    const DETUNE: [(f64, f64); 3] = [(-7.0, 0.00), (0.0, 0.33), (7.0, 0.67)];

    // Layer 1: dark foundation present from t = 0 s.
    let dark_env = pad_envelope(frames, sample_rate, 0.0, 0.40, 1.2, 0.08)?;
    let dark_raw = render_detuned_harmonic_bank(
        frequency_hz,
        velocity,
        &DETUNE,
        DetunedSawPadSpec {
            partials: 6,
            rolloff: 1.9,
            fundamental_boost: 1.3,
            target_peak: 0.48,
        },
        &dark_env,
        frames,
        sample_rate,
    )?;
    let dark = apply_lowpass(&dark_raw, 750.0, sample_rate)?;

    // Layer 2: mid-sweep resonant sawtooth peaking at t = 3.0 s.
    let mid_env = sweep_bell_envelope(frames, sample_rate, 0.40, 5.60, 0.08)?;
    let mid_raw = render_detuned_harmonic_bank(
        frequency_hz,
        velocity,
        &DETUNE,
        DetunedSawPadSpec {
            partials: 14,
            rolloff: 1.0,
            fundamental_boost: 0.8,
            target_peak: 0.34,
        },
        &mid_env,
        frames,
        sample_rate,
    )?;
    let mid_res = apply_biquad(
        &mid_raw,
        BiquadKind::Peaking,
        1_800.0,
        1.8,
        6.0,
        sample_rate,
    )?;
    let mid = apply_lowpass(&mid_res, 4_500.0, sample_rate)?;

    // Layer 3: high-sweep brilliance peaking at t = 3.0 s and receding to dark.
    let bright_env = sweep_bell_envelope(frames, sample_rate, 0.80, 5.20, 0.08)?;
    let bright_raw = render_detuned_harmonic_bank(
        frequency_hz,
        velocity,
        &DETUNE,
        DetunedSawPadSpec {
            partials: 18,
            rolloff: 0.85,
            fundamental_boost: 0.5,
            target_peak: 0.30,
        },
        &bright_env,
        frames,
        sample_rate,
    )?;
    let bright_hp = apply_biquad(
        &bright_raw,
        BiquadKind::HighPass,
        1_200.0,
        core::f64::consts::FRAC_1_SQRT_2,
        0.0,
        sample_rate,
    )?;
    let bright = apply_biquad(
        &bright_hp,
        BiquadKind::Peaking,
        3_200.0,
        2.0,
        5.0,
        sample_rate,
    )?;

    let combined = mix_mono(&[(dark, 1.0), (mid, 1.0), (bright, 1.0)])?;
    apply_tail_fade(&combined, 0.06, sample_rate)
}

#[cfg(test)]
mod tests {
    use super::super::test_helpers::{rms_slice, sample_rate, spectral_centroid_hz};
    use super::*;
    use crate::analysis::{AnalysisWindow, spectrum};

    #[test]
    fn pad_2_warm_reaches_half_peak_after_300ms() {
        let rate = sample_rate();
        let fs = rate.get() as f64;
        let frames = FrameCount::new(96_000); // 2.0 s
        let f0 = 261.625_565_300_598_6; // C4

        let warm = gm_090_pad_2_warm(f0, 0.8, frames, rate).unwrap();
        let ch = warm.channel(0).unwrap();

        // Measure 20 ms RMS envelope across the note to smooth out waveform oscillations.
        let win = 960_usize; // 20 ms
        let env: Vec<f64> = ch.chunks_exact(win).map(rms_slice).collect();
        let max_env = env.iter().copied().fold(0.0_f64, f64::max);
        assert!(max_env > 0.0);

        let half_idx = env
            .iter()
            .position(|&v| v >= 0.5 * max_env)
            .expect("Pad 2 (warm) must reach half peak");
        let half_time_sec = (half_idx * win) as f64 / fs;

        assert!(
            half_time_sec > 0.30,
            "expected Pad 2 (warm) to reach half peak after 0.30 s, reached at {half_time_sec:.3} s"
        );
    }

    #[test]
    fn pad_8_sweep_middle_spectral_centroid_exceeds_early_and_returns_dark() {
        let rate = sample_rate();
        let frames = FrameCount::new(288_000); // 6.0 s
        let fft_size = 16_384_usize;
        let f0 = 261.625_565_300_598_6; // C4

        let sweep = gm_096_pad_8_sweep(f0, 0.8, frames, rate).unwrap();
        let ch = sweep.channel(0).unwrap();

        let centroid_at = |start_sec: f64| -> f64 {
            let start = (start_sec * rate.get() as f64) as usize;
            let slice =
                AudioBuffer::from_channels(vec![ch[start..start + fft_size].to_vec()]).unwrap();
            spectral_centroid_hz(&slice, rate, fft_size)
        };

        let c_early = centroid_at(0.35);
        let c_mid = centroid_at(2.80);
        let c_late = centroid_at(5.30);

        assert!(
            c_mid > c_early * 1.8 && c_mid > c_late * 1.5,
            "expected Pad 8 (sweep) dark -> bright -> dark centroid: early={c_early:.1} Hz, mid={c_mid:.1} Hz, late={c_late:.1} Hz"
        );
    }

    #[test]
    fn pad_6_metallic_has_significant_inharmonic_partial_energy() {
        let rate = sample_rate();
        let frames = FrameCount::new(72_000); // 1.5 s
        let start_frame = 38_400_usize; // 0.8 s (after slow attack)
        let fft_size = 16_384_usize;
        let f0 = 261.625_565_300_598_6; // C4
        let bin_hz = rate.get() as f64 / fft_size as f64;

        let metallic = gm_094_pad_6_metallic(f0, 0.8, frames, rate).unwrap();
        let warm = gm_090_pad_2_warm(f0, 0.8, frames, rate).unwrap();

        let inharmonic_ratio = |buf: &AudioBuffer| -> f64 {
            let ch = buf.channel(0).unwrap();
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
            let mut total = 0.0_f64;
            let mut inharm = 0.0_f64;
            for (bin, &mag) in spec.magnitudes.iter().enumerate().skip(1) {
                let hz = bin as f64 * bin_hz;
                let e = mag * mag;
                total += e;
                let nearest_k = (hz / f0).round().max(1.0);
                if (hz - nearest_k * f0).abs() > 25.0 {
                    inharm += e;
                }
            }
            assert!(total > 0.0);
            inharm / total
        };

        let r_metallic = inharmonic_ratio(&metallic);
        let r_warm = inharmonic_ratio(&warm);

        assert!(
            r_metallic > 0.15 && r_metallic > r_warm * 5.0,
            "expected Pad 6 (metallic) inharmonic energy ratio ({r_metallic:.4}) >> Pad 2 (warm) ({r_warm:.4})"
        );
    }

    #[test]
    fn pad_4_choir_has_vowel_formant_energy_mound() {
        let rate = sample_rate();
        let frames = FrameCount::new(67_200); // 1.4 s
        let start_frame = 33_600_usize; // 0.7 s sustain
        let fft_size = 16_384_usize;
        let f0 = 220.0; // A3
        let bin_hz = rate.get() as f64 / fft_size as f64;

        let choir = gm_092_pad_4_choir(f0, 0.8, frames, rate).unwrap();
        let ch = choir.channel(0).unwrap();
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

        let mean_band_energy = |lo_hz: f64, hi_hz: f64| -> f64 {
            let lo = (lo_hz / bin_hz).floor().max(1.0) as usize;
            let hi = (hi_hz / bin_hz)
                .ceil()
                .min((spec.magnitudes.len() - 1) as f64) as usize;
            let sum: f64 = spec.magnitudes[lo..=hi].iter().map(|&m| m * m).sum();
            sum / (hi - lo + 1) as f64
        };

        let low_valley = mean_band_energy(350.0, 550.0);
        let formant_mound = mean_band_energy(700.0, 1_300.0);
        let high_valley = mean_band_energy(1_600.0, 2_200.0);

        assert!(
            formant_mound > low_valley * 2.0 && formant_mound > high_valley * 3.0,
            "expected Pad 4 (choir) /a/ formant mound 700-1300 Hz ({formant_mound:.8}) > low ({low_valley:.8}) and high ({high_valley:.8}) valleys"
        );
    }
}
