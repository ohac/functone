//! General MIDI Series 5: Bass family (Programs 33–40).
//!
//! Acoustic, electric, fretless, slap, and synthesized bass timbres focused on
//! low-register fundamental weight, upper-harmonic decay balance, and attack
//! articulation using existing `functone-dsp` operations.

use super::{
    GmPresetError, attack_sustain_release_envelope, linear_attack_envelope, mix_mono,
    sample_from_f64, silence_if_empty_or_zero, validate_note,
};
use crate::{
    BiquadKind, BiquadSpec, ControlSignal, ControlledHarmonicStackSpec, DampedSineSpec,
    HarmonicStackSpec, ImpulseAtomSpec, KarplusStrongSpec, NoiseBandSpec, PluckedStringSpec,
    ResonatorBankSpec, ResonatorMode, VibratoAtomSpec, WaveshaperKind, WaveshaperSpec, biquad,
    control_gain, controlled_harmonic_stack, damped_sine, harmonic_stack, impulse_atom,
    karplus_strong, noise_band, plucked_string, resonator_bank, vibrato_atom, waveshaper,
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

/// Applies a static RBJ biquad EQ band (peaking or shelf) to a mono buffer.
fn apply_biquad_eq(
    buffer: &AudioBuffer,
    kind: BiquadKind,
    frequency_hz: f64,
    q_value: f64,
    gain_db_value: f64,
    slope_value: f64,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    let nyquist = sample_rate.get() as f64 / 2.0;
    let clamped_hz = frequency_hz.min(nyquist * 0.75);
    let positioned = PositionedAudio::new(FramePosition::new(0), buffer.clone())
        .ok_or(GmPresetError::Allocation)?;
    let freq = ControlSignal::constant(clamped_hz).map_err(|_| GmPresetError::DspFailure)?;
    let q = ControlSignal::constant(q_value).map_err(|_| GmPresetError::DspFailure)?;
    let gain_db = ControlSignal::constant(gain_db_value).map_err(|_| GmPresetError::DspFailure)?;
    let slope = ControlSignal::constant(slope_value).map_err(|_| GmPresetError::DspFailure)?;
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

/// Builds a two-stage transient-to-sustain envelope (`sustain + (1 - sustain) * exp(-t / tau)`)
/// for snappy slap-bass attack emphasis.
fn slap_punch_envelope(
    frames: FrameCount,
    sample_rate: SampleRate,
    sustain_floor: f64,
    decay_tau_seconds: f64,
) -> Result<ControlSignal, GmPresetError> {
    let len = usize::try_from(frames.get()).map_err(|_| GmPresetError::Allocation)?;
    let rate = sample_rate.get() as f64;
    let mut values = Vec::with_capacity(len);
    for n in 0..len {
        let t = n as f64 / rate;
        let punch = sustain_floor + (1.0 - sustain_floor) * (-t / decay_tau_seconds).exp();
        values.push(punch);
    }
    ControlSignal::samples(FramePosition::new(0), values).map_err(|_| GmPresetError::DspFailure)
}

/// GM Program 33: **Acoustic Bass** (contrabass pizzicato).
///
/// # Target instrument characteristics
/// Upright double bass played pizzicato: thick, dark fundamental-heavy pluck
/// with medium woody decay and warm low-frequency acoustic body resonance from
/// the large spruce/maple soundbox.
///
/// # Synthesis rationale
/// - **Plucked string** ([`karplus_strong`]): dark loop `blend = 0.08` and
///   medium decay `damping = 0.022` (`seed = 1033`), softened by a `1.2 kHz`
///   Butterworth [`biquad`] low-pass.
/// - **Contrabass body** ([`resonator_bank`]): two low-order wooden body modes
///   (`65 Hz` Helmholtz air cavity and `125 Hz` top-plate resonance) blended
///   lightly (`0.14`) with the filtered string (`0.90`).
pub fn gm_033_acoustic_bass(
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
        // Medium pizzicato decay (~2.2% loss/period -> ~2.8 s T60 at A2 = 110 Hz).
        damping: 0.022,
        // Dark gut/wound upright string loop.
        blend: 0.08,
        seed: 1_033,
        amplitude: sample_from_f64(0.78 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;

    let warm = apply_lowpass(&plucked, 1_200.0, sample_rate)?;

    let nyquist = sample_rate.get() as f64 / 2.0;
    let body_modes: Vec<ResonatorMode> = [
        // Double-bass air cavity (~65 Hz) and spruce top-plate (~125 Hz) resonances.
        (65.0, 10.0, 0.10),
        (125.0, 14.0, 0.08),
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
        return Ok(warm);
    }

    let body = resonator_bank(
        &warm,
        &ResonatorBankSpec {
            modes: body_modes,
            sample_rate,
        },
    )
    .map_err(|_| GmPresetError::DspFailure)?;

    mix_mono(&[(warm, 0.90), (body, 0.14)])
}

/// GM Program 33 model version 2: a fundamental-forward string source with
/// the legacy low-pass and wooden-body resonances retained.
pub fn gm_033_acoustic_bass_v2(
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
        decay_seconds: 2.6,
        pick_position: 0.34,
        brightness: 0.24,
        amplitude: sample_from_f64(0.76 * velocity)?,
        seed: 1_033,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;
    let warm = apply_lowpass(&string, 1_200.0, sample_rate)?;
    let nyquist = sample_rate.get() as f64 / 2.0;
    let body_modes = [(65.0, 10.0, 0.10), (125.0, 14.0, 0.08)]
        .into_iter()
        .filter(|&(hz, _, _)| hz < nyquist)
        .map(
            |(frequency_hz, damping_rate_per_second, amplitude)| ResonatorMode {
                frequency_hz,
                damping_rate_per_second,
                amplitude,
            },
        )
        .collect::<Vec<_>>();
    if body_modes.is_empty() {
        return Ok(warm);
    }
    let body = resonator_bank(
        &warm,
        &ResonatorBankSpec {
            modes: body_modes,
            sample_rate,
        },
    )
    .map_err(|_| GmPresetError::DspFailure)?;
    mix_mono(&[(warm, 0.90), (body, 0.14)])
}

/// GM Program 34: **Electric Bass (finger)**.
///
/// # Target instrument characteristics
/// Finger-plucked solid-body electric bass (e.g., Fender Precision / Jazz
/// Bass): deep, round fundamental with restrained upper harmonics and a smooth
/// warm finger attack.
///
/// # Synthesis rationale
/// Uses a dark [`karplus_strong`] string (`blend = 0.10`, `damping = 0.020`,
/// `seed = 1034`) followed by a `900 Hz` Butterworth [`biquad`] low-pass filter
/// to keep the fundamental dominant and upper harmonics smoothly rounded.
pub fn gm_034_electric_bass_finger(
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
        // Natural fingerstyle decay (~2.0% loss/period).
        damping: 0.020,
        // Warm, low-overtone finger-pluck damping.
        blend: 0.10,
        seed: 1_034,
        amplitude: sample_from_f64(0.80 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;

    // Roll off upper string noise above 900 Hz for a round, warm finger bass.
    apply_lowpass(&plucked, 900.0, sample_rate)
}

/// GM Program 34 model version 2: a soft string excitation with the legacy
/// 900 Hz low-pass retained.
pub fn gm_034_electric_bass_finger_v2(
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
        decay_seconds: 2.8,
        pick_position: 0.32,
        brightness: 0.30,
        amplitude: sample_from_f64(0.74 * velocity)?,
        seed: 1_034,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;
    apply_lowpass(&string, 900.0, sample_rate)
}

/// GM Program 35: **Electric Bass (pick)**.
///
/// # Target instrument characteristics
/// Plectrum-picked electric bass: brighter upper-harmonic bite and clearer
/// note articulation than fingerstyle bass, accented by a crisp plastic pick
/// transient on the attack.
///
/// # Synthesis rationale
/// - **Bright string** ([`karplus_strong`]): high brightness `blend = 0.78`
///   and `damping = 0.014` (`seed = 1035`), opened up through a `4.5 kHz`
///   [`biquad`] low-pass (vs `900 Hz` on [`gm_034_electric_bass_finger`]).
/// - **Pick attack** ([`impulse_atom`]): crisp `90 µs` broadband pick click
///   (`0.12 * velocity`) layered onto the onset via [`crate::mix`].
pub fn gm_035_electric_bass_pick(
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
        // Crisp picked sustain.
        damping: 0.014,
        // Bright steel-wound upper harmonics.
        blend: 0.78,
        seed: 1_035,
        amplitude: sample_from_f64(0.72 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;

    let bright = apply_lowpass(&plucked, 4_500.0, sample_rate)?;

    let duration_seconds = frames.get() as f64 / sample_rate.get() as f64;
    let pick_click = impulse_atom(ImpulseAtomSpec {
        center_seconds: 0.000_4_f64.min(0.25 * duration_seconds),
        // 90 µs sharp plastic plectrum transient.
        sigma_seconds: 0.000_09,
        amplitude: sample_from_f64(0.12 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;

    mix_mono(&[(bright, 1.0), (pick_click, 1.0)])
}

/// GM Program 35 model version 2: a bright picked string and the legacy
/// short pick transient, without changing its output Frame extent.
pub fn gm_035_electric_bass_pick_v2(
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
        decay_seconds: 2.6,
        pick_position: 0.18,
        brightness: 0.76,
        amplitude: sample_from_f64(0.66 * velocity)?,
        seed: 1_035,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;
    let bright = apply_lowpass(&string, 4_500.0, sample_rate)?;
    let duration_seconds = frames.get() as f64 / sample_rate.get() as f64;
    let pick_click = impulse_atom(ImpulseAtomSpec {
        center_seconds: 0.000_4_f64.min(0.25 * duration_seconds),
        sigma_seconds: 0.000_09,
        amplitude: sample_from_f64(0.12 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;
    mix_mono(&[(bright, 1.0), (pick_click, 1.0)])
}

/// GM Program 36: **Fretless Bass**.
///
/// # Target instrument characteristics
/// Fretless electric bass: singing, sustained vocal-like tone with a slightly
/// slower rounded onset, expressive subtle vibrato entering during the sustain,
/// and the characteristic warm midrange "mwah" bloom as the string vibrates
/// directly against the fingerboard.
///
/// # Synthesis rationale
/// - **Sustained singing partials**: sums 5 slow-decaying harmonics
///   (`[1.00, 0.52, 0.24, 0.10, 0.04]`, base decay `0.50 s^-1`, `T60 ≈ 13.8 s`
///   on fundamental) in two parallel banks—an unmodulated [`damped_sine`] onset
///   bank crossfaded over `[80 ms, 280 ms]` into a phase-locked
///   [`vibrato_atom`] sustain bank (`rate = 4.6 Hz`, `depth = 0.0065` ≈
///   `±11 cents`)—shaped by a soft `25 ms` onset ramp.
/// - **"Mwah" resonance sweep**: a time-varying [`biquad`] `Peaking` filter
///   (`+4.5 dB`, `Q = 2.2`) sweeps gently from `2.2 * f0` to `3.8 * f0` over
///   the first `220 ms` to approximate the vocal midrange bloom.
///
/// # Approximation limitations
/// Real fretless "mwah" originates from nonlinear grazing collision/chatter
/// between the vibrating string and the ebony fingerboard (generating dynamic
/// micro-harmonics and slight fretless pitch slide). Within linear `functone-dsp`
/// primitives, this preset approximates the singing sustain, delayed vibrato,
/// and sweeping midrange formant bloom without simulating nonlinear fingerboard
/// collision physics.
pub fn gm_036_fretless_bass(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    // (harmonic_ratio, relative_weight, decay_rate_per_second)
    const FRETLESS_PARTIALS: [(f64, f64, f64); 5] = [
        (1.0, 1.00, 0.50),
        (2.0, 0.52, 0.75),
        (3.0, 0.24, 1.10),
        (4.0, 0.10, 1.55),
        (5.0, 0.04, 2.10),
    ];

    let nyquist = sample_rate.get() as f64 / 2.0;
    let vib_depth = 0.006_5_f64
        .min(((nyquist / frequency_hz) - 1.0) * 0.5)
        .max(0.0);

    let active: Vec<(f64, f64, f64)> = FRETLESS_PARTIALS
        .iter()
        .copied()
        .filter(|&(ratio, _, _)| ratio * frequency_hz * (1.0 + vib_depth) < nyquist)
        .collect();
    let weight_sum: f64 = active.iter().map(|&(_, w, _)| w).sum();
    if weight_sum <= 0.0 {
        return Err(GmPresetError::InvalidFrequency);
    }

    let mut straight_layers = Vec::with_capacity(active.len());
    let mut vib_layers = Vec::with_capacity(active.len());
    for (ratio, weight, decay_rate) in active {
        let amp = sample_from_f64(0.72 * velocity * (weight / weight_sum))?;
        let straight = damped_sine(DampedSineSpec {
            frequency_hz: ratio * frequency_hz,
            damping_rate_per_second: decay_rate,
            amplitude: amp,
            phase_cycles: 0.0,
            frames,
            sample_rate,
        })
        .map_err(|_| GmPresetError::DspFailure)?;
        let vib = vibrato_atom(VibratoAtomSpec {
            frequency_hz: ratio * frequency_hz,
            damping_rate_per_second: decay_rate,
            // Subtle singing bass vibrato (~4.6 Hz, ±11 cents).
            vibrato_rate_hz: 4.6,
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

    // Crossfade smoothly from unmodulated onset into late-blooming vibrato over [80 ms, 280 ms].
    let len = usize::try_from(frames.get()).map_err(|_| GmPresetError::Allocation)?;
    let rate = sample_rate.get() as f64;
    let mut straight_gain = Vec::with_capacity(len);
    let mut vib_gain = Vec::with_capacity(len);
    let mut peak_freq_values = Vec::with_capacity(len);
    let start_peak_hz = (2.2 * frequency_hz).min(nyquist * 0.70);
    let end_peak_hz = (3.8 * frequency_hz).min(nyquist * 0.75);

    for n in 0..len {
        let t = n as f64 / rate;
        let xfade = ((t - 0.080) / 0.200).clamp(0.0, 1.0);
        straight_gain.push(1.0 - xfade);
        vib_gain.push(xfade);
        // Gentle midrange resonance bloom over 220 ms approximating fretless "mwah".
        let bloom = (t / 0.220).clamp(0.0, 1.0);
        peak_freq_values.push(start_peak_hz + (end_peak_hz - start_peak_hz) * bloom);
    }

    let straight_env = ControlSignal::samples(FramePosition::new(0), straight_gain)
        .map_err(|_| GmPresetError::DspFailure)?;
    let vib_env = ControlSignal::samples(FramePosition::new(0), vib_gain)
        .map_err(|_| GmPresetError::DspFailure)?;
    let blended = mix_mono(&[
        (
            control_gain(&straight_sum, FramePosition::new(0), &straight_env)
                .map_err(|_| GmPresetError::DspFailure)?,
            1.0,
        ),
        (
            control_gain(&vib_sum, FramePosition::new(0), &vib_env)
                .map_err(|_| GmPresetError::DspFailure)?,
            1.0,
        ),
    ])?;

    // Soft 25 ms rounded onset characteristic of fretless bass.
    let onset = linear_attack_envelope(frames, sample_rate, 0.025)?;
    let shaped = control_gain(&blended, FramePosition::new(0), &onset)
        .map_err(|_| GmPresetError::DspFailure)?;

    let positioned =
        PositionedAudio::new(FramePosition::new(0), shaped).ok_or(GmPresetError::Allocation)?;
    let freq_ctrl = ControlSignal::samples(FramePosition::new(0), peak_freq_values)
        .map_err(|_| GmPresetError::DspFailure)?;
    let q_ctrl = ControlSignal::constant(2.2).map_err(|_| GmPresetError::DspFailure)?;
    let gain_db_ctrl = ControlSignal::constant(4.5).map_err(|_| GmPresetError::DspFailure)?;
    let slope_ctrl = ControlSignal::constant(1.0).map_err(|_| GmPresetError::DspFailure)?;
    let mwah = biquad(
        &positioned,
        &freq_ctrl,
        &q_ctrl,
        &gain_db_ctrl,
        &slope_ctrl,
        BiquadSpec {
            kind: BiquadKind::Peaking,
            sample_rate,
        },
    )
    .map_err(|_| GmPresetError::DspFailure)?;
    Ok(mwah.buffer().clone())
}

/// GM Program 37: **Slap Bass 1**.
///
/// # Target instrument characteristics
/// Classic funk thumb-slap electric bass: explosive metallic fret-slap attack
/// packed into the first `10 ms`, rapidly decaying into a tight, bright,
/// springy slap sustain with punchy raw midrange presence.
///
/// # Synthesis rationale
/// - **Bright slapped string** ([`karplus_strong`]): `blend = 0.88`, `damping
///   = 0.016` (`seed = 1037`), shaped by a fast initial decay envelope
///   (`0.28 + 0.72 * exp(-t / 12 ms)`) via [`control_gain`] for high
///   attack-to-sustain punch.
/// - **Explosive slap transient** (within `0..10 ms`): strong thumb-on-fret
///   [`impulse_atom`] (`center = 1.2 ms`, `sigma = 350 µs`, `0.55 * velocity`)
///   plus a short metallic fret-clank [`noise_band`] (`3.2 kHz`, `Q = 1.4`,
///   `damping = 260 s^-1` ≈ `3.8 ms` time constant, `0.55 * velocity`,
///   `seed = 1037`), mixed via [`crate::mix`].
pub fn gm_037_slap_bass_1(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    let raw_string = karplus_strong(KarplusStrongSpec {
        frequency_hz,
        damping: 0.016,
        // Bright steel-on-fret metallic overtones.
        blend: 0.88,
        seed: 1_037,
        amplitude: sample_from_f64(0.65 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;

    // Fast 12 ms initial transient drop into a tight 28% sustain shelf.
    let punch_env = slap_punch_envelope(frames, sample_rate, 0.28, 0.012)?;
    let string = control_gain(&raw_string, FramePosition::new(0), &punch_env)
        .map_err(|_| GmPresetError::DspFailure)?;

    let duration_seconds = frames.get() as f64 / sample_rate.get() as f64;
    let nyquist = sample_rate.get() as f64 / 2.0;

    // Strong thumb-on-fretboard slap impulse inside the first 10 ms.
    let fret_click = impulse_atom(ImpulseAtomSpec {
        center_seconds: 0.001_2_f64.min(0.25 * duration_seconds),
        sigma_seconds: 0.000_35,
        amplitude: sample_from_f64(0.55 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;

    // Short metallic fret-clank burst (~3.8 ms decay constant) reinforcing initial snap.
    let fret_clank = noise_band(NoiseBandSpec {
        center_frequency_hz: 3_200.0_f64.min(nyquist * 0.75),
        q: 1.4,
        damping_rate_per_second: 260.0,
        seed: 1_037,
        amplitude: sample_from_f64(0.55 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;

    mix_mono(&[(string, 1.0), (fret_click, 1.0), (fret_clank, 1.0)])
}

/// GM Program 38: **Slap Bass 2**.
///
/// # Target instrument characteristics
/// Modern studio "donshari" (mid-scooped) slap bass: deep bass weight and
/// sparkling high-frequency pop brilliance with the boxy midrange carved out.
///
/// # Differences from [`gm_037_slap_bass_1`]
/// - **Mid-scooped EQ contour**: applies a `-6.5 dB` [`biquad`] `Peaking` cut
///   at `650 Hz` (`Q = 1.1`) and a `+4.5 dB` `HighShelf` boost at `3.0 kHz`
///   for a sleek, modern scooped slap tone (whereas Slap Bass 1 stays raw and
///   mid-present).
/// - **Brighter string & fuller sustain**: higher string `blend = 0.92` (vs
///   `0.88`), slightly longer sustain (`damping = 0.013`, sustain shelf `0.42`
///   vs `0.28`), and a higher-centered `4.5 kHz` pop clank (`0.35 * velocity`).
pub fn gm_038_slap_bass_2(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    let raw_string = karplus_strong(KarplusStrongSpec {
        frequency_hz,
        damping: 0.013,
        // Extra-bright modern roundwound slap string.
        blend: 0.92,
        seed: 1_038,
        amplitude: sample_from_f64(0.68 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;

    // Slightly fuller 42% sustain shelf and 16 ms punch decay than Slap Bass 1.
    let punch_env = slap_punch_envelope(frames, sample_rate, 0.42, 0.016)?;
    let string = control_gain(&raw_string, FramePosition::new(0), &punch_env)
        .map_err(|_| GmPresetError::DspFailure)?;

    let duration_seconds = frames.get() as f64 / sample_rate.get() as f64;
    let nyquist = sample_rate.get() as f64 / 2.0;

    let fret_click = impulse_atom(ImpulseAtomSpec {
        center_seconds: 0.001_2_f64.min(0.25 * duration_seconds),
        sigma_seconds: 0.000_25,
        amplitude: sample_from_f64(0.35 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;

    let pop_clank = noise_band(NoiseBandSpec {
        center_frequency_hz: 4_500.0_f64.min(nyquist * 0.75),
        q: 1.5,
        damping_rate_per_second: 220.0,
        seed: 1_038,
        amplitude: sample_from_f64(0.35 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;

    let combined = mix_mono(&[(string, 1.0), (fret_click, 1.0), (pop_clank, 1.0)])?;

    // Scoop boxy mids (-6.5 dB @ 650 Hz) and lift crisp high-end pop (+4.5 dB @ 3 kHz).
    let scooped = apply_biquad_eq(
        &combined,
        BiquadKind::Peaking,
        650.0,
        1.1,
        -6.5,
        1.0,
        sample_rate,
    )?;
    apply_biquad_eq(
        &scooped,
        BiquadKind::HighShelf,
        3_000.0,
        core::f64::consts::FRAC_1_SQRT_2,
        4.5,
        0.7,
        sample_rate,
    )
}

/// GM Program 39: **Synth Bass 1**.
///
/// # Target instrument characteristics
/// Classic analog sawtooth synth bass (Minimoog / SH-101): dense all-harmonic
/// sawtooth spectrum whose upper harmonics close down over time like a
/// decaying resonant low-pass filter envelope, given punchy analog edge via
/// mild saturation.
///
/// # Synthesis rationale
/// - **Closing-filter sawtooth approximation** ([`harmonic_stack`]): `16`
///   harmonics with sawtooth `1 / n` rolloff (`rolloff = 1.0`) and
///   partial-order-proportional decay (`decay_rate_per_second = 1.1 s^-1`, so
///   partial `n` decays at `1.1 * n s^-1`), naturally mimicking a closing
///   low-pass filter from bright attack to warm fundamental.
/// - **Envelope**: crisp `3 ms` attack and `12 ms` click-free release fade.
/// - **Analog contour** ([`waveshaper`]): mild `Tanh` saturation (`drive =
///   2.0`, `mix = 0.55`) adds bold analog grit while preserving strict
///   monotonicity in `velocity`.
pub fn gm_039_synth_bass_1(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    let raw = harmonic_stack(HarmonicStackSpec {
        frequency_hz,
        // Dense 16-harmonic sawtooth series.
        partials: 16,
        // 1 / n sawtooth amplitude slope.
        rolloff: 1.0,
        // Partial n decays at 1.1 * n s^-1 -> approximates a closing analog low-pass filter.
        decay_rate_per_second: 1.1,
        // Sum_{n=1..16} 1/n ≈ 3.38; 0.42 yields healthy ~0.65 sawtooth peak before shaping.
        amplitude: sample_from_f64(0.42 * velocity)?,
        phase_cycles: 0.0,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;

    let env = attack_sustain_release_envelope(frames, sample_rate, 0.003, 1.0, 0.012)?;
    let shaped =
        control_gain(&raw, FramePosition::new(0), &env).map_err(|_| GmPresetError::DspFailure)?;

    waveshaper(
        &shaped,
        WaveshaperSpec {
            kind: WaveshaperKind::Tanh,
            drive: 2.0,
            mix: 0.55,
        },
    )
    .map_err(|_| GmPresetError::DspFailure)
}

/// Pitch-curve form of GM Program 39. Keeps the existing 16-partial stack,
/// envelope and waveshaper settings; only the fundamental control varies.
pub(super) fn gm_039_synth_bass_1_with_frequency_control(
    frequency: &ControlSignal,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(
        frequency.value_at(FramePosition::new(0)),
        velocity,
        sample_rate,
    )?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }
    let raw = controlled_harmonic_stack(
        frequency,
        ControlledHarmonicStackSpec {
            partials: 16,
            rolloff: 1.0,
            decay_rate_per_second: 1.1,
            amplitude: sample_from_f64(0.42 * velocity)?,
            phase_cycles: 0.0,
            frames,
            sample_rate,
        },
    )
    .map_err(|_| GmPresetError::DspFailure)?;
    let env = attack_sustain_release_envelope(frames, sample_rate, 0.003, 1.0, 0.012)?;
    let shaped =
        control_gain(&raw, FramePosition::new(0), &env).map_err(|_| GmPresetError::DspFailure)?;
    waveshaper(
        &shaped,
        WaveshaperSpec {
            kind: WaveshaperKind::Tanh,
            drive: 2.0,
            mix: 0.55,
        },
    )
    .map_err(|_| GmPresetError::DspFailure)
}

/// GM Program 40: **Synth Bass 2**.
///
/// # Target instrument characteristics
/// Hollow, rubbery, sub-heavy square-wave synth bass (contrasting with the
/// sawtooth bite of [`gm_039_synth_bass_1`]): odd-harmonic square core paired
/// with a pure sine sub-oscillator one octave below (`0.5 * f0`).
///
/// # Synthesis rationale
/// - **Square-wave odd-harmonic core** ([`damped_sine`]): sums odd harmonics
///   `n = 1, 3, 5, 7, 9, 11` with `1 / n` amplitudes (`0.50 * velocity / n`)
///   and order-proportional decay (`0.85 * n s^-1`) for a hollow, closing
///   square-wave synth body with virtually zero even-harmonic energy.
/// - **Sub-octave sine** ([`damped_sine`]): pure sine at `0.5 * f0`
///   (`0.34 * velocity`, slow decay `0.70 s^-1`) adds deep sub-bass weight.
/// - **Envelope**: `4 ms` attack and `15 ms` click-free release via
///   [`control_gain`].
pub fn gm_040_synth_bass_2(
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
    let mut layers = Vec::new();

    // Pure sub-octave sine oscillator (0.5 * f0) for deep foundation.
    let sub = damped_sine(DampedSineSpec {
        frequency_hz: 0.5 * frequency_hz,
        damping_rate_per_second: 0.70,
        amplitude: sample_from_f64(0.34 * velocity)?,
        phase_cycles: 0.0,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;
    layers.push((sub, 1.0));

    // Odd-harmonic square-wave partial series (1, 3, 5, 7, 9, 11) with closing-filter decay.
    for n in [1_u32, 3, 5, 7, 9, 11] {
        let nf = f64::from(n);
        let hz = nf * frequency_hz;
        if hz < nyquist {
            let partial = damped_sine(DampedSineSpec {
                frequency_hz: hz,
                damping_rate_per_second: 0.85 * nf,
                amplitude: sample_from_f64(0.50 * velocity / nf)?,
                phase_cycles: 0.0,
                frames,
                sample_rate,
            })
            .map_err(|_| GmPresetError::DspFailure)?;
            layers.push((partial, 1.0));
        }
    }

    let mixed = mix_mono(&layers)?;
    let env = attack_sustain_release_envelope(frames, sample_rate, 0.004, 1.0, 0.015)?;
    control_gain(&mixed, FramePosition::new(0), &env).map_err(|_| GmPresetError::DspFailure)
}

#[cfg(test)]
mod tests {
    use super::super::test_helpers::{rms_slice, sample_rate, spectral_centroid_hz};
    use super::*;
    use crate::analysis::{AnalysisWindow, spectrum};

    #[test]
    fn spectral_centroid_orders_pick_bass_above_finger_bass() {
        let rate = sample_rate();
        let fft_size = 16_384_usize;
        let frames = FrameCount::new(fft_size as u64);
        let f0 = 110.0; // A2

        let finger = gm_034_electric_bass_finger(f0, 0.8, frames, rate).unwrap();
        let pick = gm_035_electric_bass_pick(f0, 0.8, frames, rate).unwrap();

        let finger_centroid = spectral_centroid_hz(&finger, rate, fft_size);
        let pick_centroid = spectral_centroid_hz(&pick, rate, fft_size);

        assert!(
            pick_centroid > finger_centroid,
            "expected Pick Bass centroid ({pick_centroid:.1} Hz) > Finger Bass ({finger_centroid:.1} Hz)"
        );
    }

    #[test]
    fn slap_bass_1_has_highest_initial_10ms_attack_to_sustain_rms_ratio() {
        let rate = sample_rate();
        let frames = FrameCount::new(21_600); // 450 ms
        let f0 = 110.0; // A2
        let attack_end = 480_usize; // first 10 ms at 48 kHz
        let sustain_start = 7_200_usize; // 150 ms
        let sustain_end = 16_800_usize; // 350 ms

        let attack_to_sustain = |buf: &AudioBuffer| -> f64 {
            let ch = buf.channel(0).unwrap();
            let atk = rms_slice(&ch[..attack_end]);
            let sus = rms_slice(&ch[sustain_start..sustain_end]);
            assert!(sus > 0.0, "sustain region must be non-silent");
            atk / sus
        };

        let slap1 = gm_037_slap_bass_1(f0, 0.8, frames, rate).unwrap();
        let slap1_ratio = attack_to_sustain(&slap1);

        let others: [(&str, AudioBuffer); 7] = [
            (
                "gm_033_acoustic_bass",
                gm_033_acoustic_bass(f0, 0.8, frames, rate).unwrap(),
            ),
            (
                "gm_034_electric_bass_finger",
                gm_034_electric_bass_finger(f0, 0.8, frames, rate).unwrap(),
            ),
            (
                "gm_035_electric_bass_pick",
                gm_035_electric_bass_pick(f0, 0.8, frames, rate).unwrap(),
            ),
            (
                "gm_036_fretless_bass",
                gm_036_fretless_bass(f0, 0.8, frames, rate).unwrap(),
            ),
            (
                "gm_038_slap_bass_2",
                gm_038_slap_bass_2(f0, 0.8, frames, rate).unwrap(),
            ),
            (
                "gm_039_synth_bass_1",
                gm_039_synth_bass_1(f0, 0.8, frames, rate).unwrap(),
            ),
            (
                "gm_040_synth_bass_2",
                gm_040_synth_bass_2(f0, 0.8, frames, rate).unwrap(),
            ),
        ];

        for (name, buf) in &others {
            let other_ratio = attack_to_sustain(buf);
            assert!(
                slap1_ratio > other_ratio,
                "expected Slap Bass 1 attack/sustain ratio ({slap1_ratio:.3}) > {name} ({other_ratio:.3})"
            );
            if *name != "gm_038_slap_bass_2" {
                assert!(
                    slap1_ratio > other_ratio * 2.0,
                    "expected Slap Bass 1 attack/sustain ratio ({slap1_ratio:.3}) >> non-slap {name} ({other_ratio:.3})"
                );
            }
        }
    }

    #[test]
    fn synth_bass_2_has_more_third_harmonic_than_second_harmonic_energy() {
        let rate = sample_rate();
        let fft_size = 16_384_usize;
        let frames = FrameCount::new(fft_size as u64);
        let f0 = 110.0; // A2 -> 2x = 220 Hz, 3x = 330 Hz
        let bin_hz = rate.get() as f64 / fft_size as f64;

        let synth2 = gm_040_synth_bass_2(f0, 0.8, frames, rate).unwrap();
        let spec = spectrum(
            &PositionedAudio::new(FramePosition::new(0), synth2).unwrap(),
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

        let h2_energy = band_energy(2.0 * f0, 12.0);
        let h3_energy = band_energy(3.0 * f0, 12.0);

        assert!(
            h3_energy > h2_energy * 20.0,
            "expected Synth Bass 2 3rd harmonic energy ({h3_energy:.6}) >> 2nd harmonic ({h2_energy:.6})"
        );
    }

    #[test]
    fn fretless_bass_sustains_more_late_energy_than_finger_bass() {
        let rate = sample_rate();
        let frames = FrameCount::new(38_400); // 0.8 s
        let f0 = 110.0; // A2

        let finger = gm_034_electric_bass_finger(f0, 0.8, frames, rate).unwrap();
        let fretless = gm_036_fretless_bass(f0, 0.8, frames, rate).unwrap();

        let finger_ch = finger.channel(0).unwrap();
        let fretless_ch = fretless.channel(0).unwrap();

        // Compare late [0.45 s, 0.80 s) RMS relative to early [0.00 s, 0.15 s) RMS.
        let early_end = 7_200_usize; // 150 ms
        let late_start = 21_600_usize; // 450 ms

        let finger_ratio = rms_slice(&finger_ch[late_start..]) / rms_slice(&finger_ch[..early_end]);
        let fretless_ratio =
            rms_slice(&fretless_ch[late_start..]) / rms_slice(&fretless_ch[..early_end]);

        assert!(
            fretless_ratio > finger_ratio * 1.5,
            "expected Fretless late/early RMS ratio ({fretless_ratio:.4}) > 1.5 * Finger ({finger_ratio:.4})"
        );
    }
}
