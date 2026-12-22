//! General MIDI Series 4: Guitar family (Programs 25–32).
//!
//! Plucked acoustic and electric guitar timbres built by composing
//! [`crate::karplus_strong`] (including the curated [`crate::presets::sources`]
//! nylon/steel guitar bases) with filtering, body resonance, chorus, and
//! overdrive/distortion stages, plus modal touch harmonics via
//! [`crate::damped_sine`].

use super::{
    GmPresetError, linear_attack_envelope, mix_mono, sample_from_f64, silence_if_empty_or_zero,
    validate_note,
};
use crate::presets::effects::{distortion_heavy, distortion_light_drive};
use crate::presets::sources::{karplus_nylon, karplus_steel};
use crate::{
    BiquadKind, BiquadSpec, ControlSignal, DampedSineSpec, DistortionSpec, ImpulseAtomSpec,
    KarplusStrongSpec, ModulatedDelaySpec, PluckedStringSpec, ResonatorBankSpec, ResonatorMode,
    biquad, control_gain, damped_sine, distortion, gain, impulse_atom, karplus_strong,
    modulated_delay, plucked_string, resonator_bank,
};
use functone_core::{AudioBuffer, FrameCount, FramePosition, PositionedAudio, SampleRate};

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

/// GM Program 25: **Acoustic Guitar (nylon)**.
///
/// # Target instrument characteristics
/// Classical gut / nylon-string acoustic guitar with a warm, rounded, woody
/// pluck whose high harmonics decay quickly while the lower fundamentals sing
/// smoothly.
///
/// # Synthesis rationale
/// Built directly on [`karplus_nylon`] (`damping = 0.008`, low brightness
/// `blend = 0.10`, deterministic `seed = 1`) with excitation amplitude scaled
/// linearly by `velocity` (`0.8 * velocity`).
pub fn gm_025_acoustic_guitar_nylon(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    let mut spec = karplus_nylon(frequency_hz, frames, sample_rate);
    spec.amplitude = sample_from_f64(0.8 * velocity)?;
    karplus_strong(spec).map_err(|_| GmPresetError::DspFailure)
}

/// GM Program 25 model version 2: a warm, softly plucked string source.
pub fn gm_025_acoustic_guitar_nylon_v2(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }
    plucked_string(PluckedStringSpec {
        frequency_hz,
        decay_seconds: 2.2,
        pick_position: 0.24,
        brightness: 0.28,
        amplitude: sample_from_f64(0.60 * velocity)?,
        seed: 1_025,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)
}

/// GM Program 26: **Acoustic Guitar (steel)**.
///
/// # Target instrument characteristics
/// Dreadnought / folk steel-string acoustic guitar with crisp upper-harmonic
/// sparkle, bright metallic attack, and longer sustain than nylon strings.
///
/// # Synthesis rationale
/// Built directly on [`karplus_steel`] (`damping = 0.003`, high brightness
/// `blend = 0.75`, deterministic `seed = 2`) with excitation amplitude scaled
/// linearly by `velocity` (`0.8 * velocity`).
pub fn gm_026_acoustic_guitar_steel(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    let mut spec = karplus_steel(frequency_hz, frames, sample_rate);
    spec.amplitude = sample_from_f64(0.8 * velocity)?;
    karplus_strong(spec).map_err(|_| GmPresetError::DspFailure)
}

/// GM Program 26 model version 2: a bright, longer-decay steel-string source.
pub fn gm_026_acoustic_guitar_steel_v2(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }
    plucked_string(PluckedStringSpec {
        frequency_hz,
        decay_seconds: 3.8,
        pick_position: 0.16,
        brightness: 0.78,
        amplitude: sample_from_f64(0.60 * velocity)?,
        seed: 1_026,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)
}

/// GM Program 27: **Electric Guitar (jazz)**.
///
/// # Target instrument characteristics
/// Hollow-body archtop jazz guitar (e.g., Gibson ES-175) played on the warm
/// neck humbucker with rolled-off tone control and flatwound strings: fat,
/// round, mellow clean tone with softened pick attack and subtle wooden
/// archtop body warmth.
///
/// # Synthesis rationale
/// - **Dark flatwound string** ([`karplus_strong`]): low brightness `blend =
///   0.12` and warm sustain `damping = 0.0055` (`seed = 1027`).
/// - **Neck-pickup tone rolloff** ([`biquad`] `LowPass`): `1.6 kHz`
///   Butterworth filter rounds off sharp pick transients.
/// - **Hollow-body warmth** ([`resonator_bank`]): two low-order archtop body
///   resonances (`115 Hz` Helmholtz air mode and `235 Hz` top-plate mode)
///   blended thinly (`0.10`) alongside the filtered string (`0.92`).
pub fn gm_027_electric_guitar_jazz(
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
        // Warm, full archtop sustain.
        damping: 0.005_5,
        // Dark flatwound-style waveguide loop.
        blend: 0.12,
        seed: 1_027,
        amplitude: sample_from_f64(0.78 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;

    // Soften pick attack like a neck humbucker with tone rolled back (~1.6 kHz).
    let mellow = apply_lowpass(&plucked, 1_600.0, sample_rate)?;

    let nyquist = sample_rate.get() as f64 / 2.0;
    let body_modes: Vec<ResonatorMode> = [
        // Archtop Helmholtz air resonance (~115 Hz) and spruce top mode (~235 Hz).
        (115.0, 14.0, 0.08),
        (235.0, 18.0, 0.06),
    ]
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

    if body_modes.is_empty() {
        return Ok(mellow);
    }

    let body = resonator_bank(
        &mellow,
        &ResonatorBankSpec {
            modes: body_modes,
            sample_rate,
        },
    )
    .map_err(|_| GmPresetError::DspFailure)?;

    mix_mono(&[(mellow, 0.92), (body, 0.10)])
}

/// GM Program 27 model version 2: time-decay and pick-position string source
/// followed by the same fixed low-pass and body-resonance chain as version 1.
pub fn gm_027_electric_guitar_jazz_v2(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }
    let plucked = plucked_string(PluckedStringSpec {
        frequency_hz,
        decay_seconds: 2.0,
        pick_position: 0.18,
        brightness: 0.30,
        amplitude: sample_from_f64(0.78 * velocity)?,
        seed: 1_027,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;
    let mellow = apply_lowpass(&plucked, 1_600.0, sample_rate)?;
    let nyquist = sample_rate.get() as f64 / 2.0;
    let body_modes: Vec<ResonatorMode> = [(115.0, 14.0, 0.08), (235.0, 18.0, 0.06)]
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
    if body_modes.is_empty() {
        return Ok(mellow);
    }
    let body = resonator_bank(
        &mellow,
        &ResonatorBankSpec {
            modes: body_modes,
            sample_rate,
        },
    )
    .map_err(|_| GmPresetError::DspFailure)?;
    mix_mono(&[(mellow, 0.92), (body, 0.10)])
}

/// GM Program 28: **Electric Guitar (clean)**.
///
/// # Target instrument characteristics
/// Bright solid-body single-coil electric guitar played clean through a crisp
/// amplifier with subtle studio chorus: sparkling upper harmonics, dynamic
/// plucked transient (high crest factor), and shimmering stereo-like motion.
///
/// # Synthesis rationale
/// - **Bright steel-leaning string** ([`karplus_strong`]): high brightness
///   `blend = 0.80` and clean sustain `damping = 0.0035` (`seed = 1028`).
/// - **Shallow chorus** ([`modulated_delay`]): `14 ms` center delay, `±2.2 ms`
///   depth, `0.75 Hz` LFO, `feedback = 0.05`, `mix = 0.28`.
pub fn gm_028_electric_guitar_clean(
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
        // Clear clean electric sustain.
        damping: 0.003_5,
        // Bright single-coil upper-harmonic sparkle.
        blend: 0.80,
        seed: 1_028,
        amplitude: sample_from_f64(0.78 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;

    modulated_delay(
        &plucked,
        ModulatedDelaySpec {
            // 14 ms studio chorus center delay.
            base_delay_seconds: 0.014,
            // Shallow ±2.2 ms modulation adds sheen without pitch wobble.
            depth_seconds: 0.002_2,
            rate_hz: 0.75,
            phase_cycles: 0.0,
            feedback: 0.05,
            mix: 0.28,
            sample_rate,
        },
    )
    .map_err(|_| GmPresetError::DspFailure)
}

/// GM Program 28 model version 2: a bright, pick-position shaped string
/// without the legacy preset's fixed chorus, so downstream effects stay
/// independently selectable.
pub fn gm_028_electric_guitar_clean_v2(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }
    plucked_string(PluckedStringSpec {
        frequency_hz,
        decay_seconds: 2.8,
        pick_position: 0.20,
        brightness: 0.78,
        amplitude: sample_from_f64(0.65 * velocity)?,
        seed: 1_028,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)
}

/// GM Program 29: **Electric Guitar (muted)**.
///
/// # Target instrument characteristics
/// Palm-muted electric guitar ("chug" / tight muted funk pluck): resting the
/// picking palm on the bridge saddles chokes vibration rapidly and kills high
/// overtones, leaving a short, woody low-mid thump accented by a crisp plastic
/// pick click.
///
/// # Synthesis rationale
/// - **Choked string** ([`karplus_strong`]): extreme per-period damping
///   `damping = 0.095` and darkened loop `blend = 0.08` (`seed = 1029`).
/// - **High-cut muting** ([`biquad`] `LowPass` at `950 Hz`): enforces the
///   tight, damped palm-mute body.
/// - **Pick click** ([`impulse_atom`]): brief `120 µs` broadband pick snap
///   (`0.09 * velocity`) layered onto the attack via [`crate::mix`].
pub fn gm_029_electric_guitar_muted(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    let choked = karplus_strong(KarplusStrongSpec {
        frequency_hz,
        // Extreme ~9.5% per-period loss chokes ring within tens of milliseconds.
        damping: 0.095,
        // Strongly darkened palm-damped string reflection.
        blend: 0.08,
        seed: 1_029,
        amplitude: sample_from_f64(0.85 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;

    let muted_body = apply_lowpass(&choked, 950.0, sample_rate)?;

    let duration_seconds = frames.get() as f64 / sample_rate.get() as f64;
    let pick_click = impulse_atom(ImpulseAtomSpec {
        center_seconds: 0.000_4_f64.min(0.25 * duration_seconds),
        // 120 µs plastic pick-on-string transient.
        sigma_seconds: 0.000_12,
        amplitude: sample_from_f64(0.09 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;

    mix_mono(&[(muted_body, 1.0), (pick_click, 1.0)])
}

/// GM Program 29 model version 2: a short, dark string with the legacy pick
/// click retained as a separate transient layer.
pub fn gm_029_electric_guitar_muted_v2(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }
    let string = plucked_string(PluckedStringSpec {
        frequency_hz,
        decay_seconds: 0.30,
        pick_position: 0.20,
        brightness: 0.24,
        amplitude: sample_from_f64(0.78 * velocity)?,
        seed: 1_029,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;
    let muted_body = apply_lowpass(&string, 950.0, sample_rate)?;
    let duration_seconds = frames.get() as f64 / sample_rate.get() as f64;
    let pick_click = impulse_atom(ImpulseAtomSpec {
        center_seconds: 0.000_4_f64.min(0.25 * duration_seconds),
        sigma_seconds: 0.000_12,
        amplitude: sample_from_f64(0.09 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;
    mix_mono(&[(muted_body, 1.0), (pick_click, 1.0)])
}

/// GM Program 30: **Overdriven Guitar**.
///
/// # Target instrument characteristics
/// Blues / classic-rock tube overdrive guitar: a long-sustaining electric
/// string pushed into smooth soft-clipping breakup that enriches odd harmonics
/// while keeping touch dynamics intact.
///
/// # Synthesis rationale
/// - **Long-sustain string** ([`karplus_strong`]): low damping `0.0015` for
///   singing sustain and balanced brightness `blend = 0.72` (`seed = 1030`).
/// - **Light tube overdrive** ([`distortion`]): directly reuses
///   [`distortion_light_drive`] (`Tanh`, `drive = 2.5`, `tone = 0.65`,
///   `mix = 0.85`, `4x` sinc oversampling). Because `tanh` is strictly
///   increasing and `15%` dry signal is preserved, output amplitude remains
///   strictly monotonic in `velocity`.
pub fn gm_030_overdriven_guitar(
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
        // Long singing sustain (~0.15% loss/period).
        damping: 0.001_5,
        blend: 0.72,
        seed: 1_030,
        amplitude: sample_from_f64(0.75 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;

    distortion(&string, distortion_light_drive(sample_rate)).map_err(|_| GmPresetError::DspFailure)
}

/// GM Program 31: **Distortion Guitar**.
///
/// # Target instrument characteristics
/// Modern high-gain rock / metal distortion guitar: sustained string driven
/// heavily into clipping and shaped through a focused cabinet low-pass,
/// compressing peaks tightly (substantially lower crest factor than clean
/// guitar) into a dense harmonic wall.
///
/// # Synthesis rationale
/// - **High-output sustained string** ([`karplus_strong`]): very low damping
///   `0.0010` and bright `blend = 0.82` (`seed = 1031`), driven into the
///   preamp at `0.65 * (0.45 + 0.55 * velocity)` so harder picking saturates
///   even more while soft picking retains authentic high-gain tone.
/// - **Heavy distortion** ([`distortion`]): based on [`distortion_heavy`]
///   (`HardClip`, `drive = 12.0`, `mix = 1.0`) with `tone = 0.52` (`~4.5 kHz`
///   modern focused cabinet cut) and `4x` sinc oversampling.
/// - **Master output scaling** ([`gain`]): multiplies by `0.72 * velocity`
///   after hard clipping so peak and RMS amplitudes scale strictly
///   monotonically with `velocity` instead of plateauing at the clip ceiling.
pub fn gm_031_distortion_guitar(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    // Touch-responsive preamp level keeps high-gain saturation active while reacting to velocity.
    let preamp_amp = 0.65 * (0.45 + 0.55 * velocity);
    let string = karplus_strong(KarplusStrongSpec {
        frequency_hz,
        // Long heavy-rock sustain.
        damping: 0.001_0,
        // Bright harmonic feed into the high-gain clipper.
        blend: 0.82,
        seed: 1_031,
        amplitude: sample_from_f64(preamp_amp)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;

    let heavy_base = distortion_heavy(sample_rate);
    let clipped = distortion(
        &string,
        DistortionSpec {
            // Modern cabinet presence (~4.5 kHz vs 3.7 kHz default) and 4x oversampling.
            tone: 0.52,
            oversample_factor: 4,
            ..heavy_base
        },
    )
    .map_err(|_| GmPresetError::DspFailure)?;

    gain(&clipped, sample_from_f64(0.72 * velocity)?).map_err(|_| GmPresetError::DspFailure)
}

/// GM Program 32: **Guitar Harmonics** (touch / natural harmonics).
///
/// # Target instrument characteristics
/// Lightly touching a string node (e.g., 12th fret) damps the fundamental
/// `frequency_hz` and excites the **2nd harmonic (`2 * frequency_hz`)** and
/// upper node-aligned harmonics as the dominant audible pitch—producing a
/// slender, bell-like, long-ringing chime.
///
/// **Important pitch note:** Although `frequency_hz` specifies the nominal
/// open/fretted string fundamental, the primary perceived and spectral energy
/// of this preset sits on the **harmonic overtone (`2 * frequency_hz`)**,
/// matching real 12th-fret guitar touch harmonics.
///
/// # Synthesis rationale
/// Sums exponentially damped partials via [`damped_sine`] (filtered below
/// Nyquist) with a gentle `4 ms` touch-pluck onset ([`control_gain`]):
/// - Suppressed residual fundamental `1.0 * f0` (`amp = 0.06`, fast damping `4.5 s^-1`),
/// - Dominant 2nd harmonic `2.0 * f0` (`amp = 0.62`, long bell decay `0.85 s^-1`, `T60 ≈ 8.1 s`),
/// - Supporting slender chimes at `3.0 * f0` (`0.14`, `1.6 s^-1`),
///   `4.0 * f0` (`0.16`, `2.0 s^-1`), and `6.0 * f0` (`0.05`, `3.2 s^-1`).
pub fn gm_032_guitar_harmonics(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    // (harmonic_ratio, damping_rate_per_second, relative_amplitude)
    const HARMONIC_PARTIALS: [(f64, f64, f64); 5] = [
        // Finger-damped open-string fundamental dies out weakly and quickly.
        (1.0, 4.5, 0.06),
        // Dominant 12th-fret 2nd harmonic rings long like a slender chime (T60 ≈ 8.1 s).
        (2.0, 0.85, 0.62),
        // Subtle 3rd-harmonic shimmer.
        (3.0, 1.6, 0.14),
        // 4th harmonic (octave above the 12th-fret node).
        (4.0, 2.0, 0.16),
        // Delicate upper bell sheen.
        (6.0, 3.2, 0.05),
    ];

    let nyquist = sample_rate.get() as f64 / 2.0;
    let mut layers = Vec::new();
    for (ratio, damping_rate_per_second, amp) in HARMONIC_PARTIALS {
        let hz = ratio * frequency_hz;
        if hz < nyquist {
            let partial = damped_sine(DampedSineSpec {
                frequency_hz: hz,
                damping_rate_per_second,
                amplitude: sample_from_f64(amp * velocity)?,
                phase_cycles: 0.0,
                frames,
                sample_rate,
            })
            .map_err(|_| GmPresetError::DspFailure)?;
            layers.push((partial, 1.0));
        }
    }

    let summed = mix_mono(&layers)?;
    let onset = linear_attack_envelope(frames, sample_rate, 0.004)?;
    control_gain(&summed, FramePosition::new(0), &onset).map_err(|_| GmPresetError::DspFailure)
}

#[cfg(test)]
mod tests {
    use super::super::test_helpers::{peak, rms, rms_slice, sample_rate};
    use super::*;
    use crate::analysis::{AnalysisWindow, spectrum};

    #[test]
    fn muted_guitar_decays_much_faster_than_steel_guitar() {
        let rate = sample_rate();
        let frames = FrameCount::new(38_400); // 0.8 s
        let f0 = 220.0; // A3

        let steel = gm_026_acoustic_guitar_steel(f0, 0.8, frames, rate).unwrap();
        let muted = gm_029_electric_guitar_muted(f0, 0.8, frames, rate).unwrap();

        let steel_ch = steel.channel(0).unwrap();
        let muted_ch = muted.channel(0).unwrap();

        // Compare late [0.35 s, 0.80 s) RMS relative to early [0.00 s, 0.08 s) RMS.
        let early_end = 3_840_usize; // 80 ms
        let late_start = 16_800_usize; // 350 ms

        let steel_ratio = rms_slice(&steel_ch[late_start..]) / rms_slice(&steel_ch[..early_end]);
        let muted_ratio = rms_slice(&muted_ch[late_start..]) / rms_slice(&muted_ch[..early_end]);

        assert!(
            muted_ratio < steel_ratio * 0.15,
            "expected Muted late/early RMS ratio ({muted_ratio:.5}) << Steel ({steel_ratio:.5})"
        );
    }

    #[test]
    fn distortion_guitar_has_lower_crest_factor_than_clean_guitar() {
        let rate = sample_rate();
        let frames = FrameCount::new(19_200); // 0.4 s
        let f0 = 220.0; // A3

        let clean = gm_028_electric_guitar_clean(f0, 0.8, frames, rate).unwrap();
        let dist = gm_031_distortion_guitar(f0, 0.8, frames, rate).unwrap();

        let clean_crest = peak(&clean) / rms(&clean);
        let dist_crest = peak(&dist) / rms(&dist);

        assert!(
            dist_crest < clean_crest * 0.75,
            "expected Distortion Guitar crest factor ({dist_crest:.3}) < 0.75 * Clean ({clean_crest:.3})"
        );
    }

    #[test]
    fn guitar_harmonics_puts_more_energy_in_second_harmonic_than_fundamental() {
        let rate = sample_rate();
        let fft_size = 16_384_usize;
        let frames = FrameCount::new(fft_size as u64);
        let f0 = 220.0; // A3 -> dominant harmonic at 440 Hz
        let bin_hz = rate.get() as f64 / fft_size as f64;

        let harmonics = gm_032_guitar_harmonics(f0, 0.8, frames, rate).unwrap();
        let spec = spectrum(
            &PositionedAudio::new(FramePosition::new(0), harmonics).unwrap(),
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

        let fund_energy = band_energy(f0, 15.0);
        let second_harmonic_energy = band_energy(2.0 * f0, 15.0);

        assert!(
            second_harmonic_energy > fund_energy * 20.0,
            "expected 2nd harmonic energy ({second_harmonic_energy:.6}) >> fundamental ({fund_energy:.6})"
        );
    }
}
