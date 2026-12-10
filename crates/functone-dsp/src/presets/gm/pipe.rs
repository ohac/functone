//! General MIDI Series 10: Pipe family (Programs 73–80).
//!
//! Air-jet / edge-tone and Helmholtz vessel aerophones whose identity is
//! governed by **breath noise amount & spectral shape** together with a
//! **sparse, pure harmonic structure** (Fletcher & Rossing 1998; Meyer 2009):
//! - **Transverse / fipple flutes (Piccolo, Flute, Recorder, 73–75)**
//! - **End-blown cane & bamboo flutes (Pan Flute, Shakuhachi, 76, 78)**
//! - **Helmholtz cavity & lip-jet resonators (Blown Bottle, Whistle, Ocarina,
//!   77, 79–80)**
//!
//! Sustained breath noise is synthesized per preset from deterministic seeded
//! white noise band-pass filtered via [`crate::noise_band`] (`damping = 0.0`)
//! and shaped by a click-free attack/release envelope via
//! [`crate::control_gain`]. All sustained pipe timbres include click-free
//! attack and release fades.

use super::{
    GmPresetError, attack_sustain_release_envelope, mix_mono, sample_from_f64,
    silence_if_empty_or_zero, validate_note,
};
use crate::{
    BiquadKind, BiquadSpec, ChirpletSpec, ControlSignal, DampedSineSpec, NoiseBandSpec,
    VibratoAtomSpec, biquad, chirplet, control_gain, damped_sine, mix, noise_band, vibrato_atom,
};
use functone_core::{AudioBuffer, FrameCount, FramePosition, PositionedAudio, Sample, SampleRate};

#[derive(Clone, Copy)]
struct PipeToneSpec {
    target_peak: f64,
    attack_seconds: f64,
    attack_curve: f64,
    release_seconds: f64,
    vibrato_onset_seconds: f64,
    vibrato_fade_seconds: f64,
    vibrato_rate_hz: f64,
    vibrato_depth: f64,
}

#[derive(Clone, Copy)]
struct BreathSpec {
    center_hz: f64,
    q: f64,
    amplitude: f64,
    seed: u64,
    attack_seconds: f64,
    attack_curve: f64,
    release_seconds: f64,
}

#[derive(Clone, Copy)]
struct ChiffSpec {
    center_hz: f64,
    q: f64,
    damping_rate_per_second: f64,
    amplitude: f64,
    seed: u64,
    attack_seconds: f64,
    release_seconds: f64,
}

/// Renders a sustained pipe harmonic core, optionally crossfading smoothly from
/// a straight onset ([`damped_sine`]) into delayed phase-locked vibrato
/// ([`vibrato_atom`]), wrapped in a click-free ASR envelope.
fn render_pipe_tone(
    frequency_hz: f64,
    velocity: f64,
    partials: &[(usize, f64)],
    spec: PipeToneSpec,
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

    let active: Vec<(f64, f64)> = partials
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

    let raw_tone = if vib_depth == 0.0 {
        let mut layers = Vec::with_capacity(active.len());
        for (hz, w) in active {
            let amp = sample_from_f64(spec.target_peak * velocity * (w / weight_sum))?;
            let partial = damped_sine(DampedSineSpec {
                frequency_hz: hz,
                damping_rate_per_second: 0.0,
                amplitude: amp,
                phase_cycles: 0.0,
                frames,
                sample_rate,
            })
            .map_err(|_| GmPresetError::DspFailure)?;
            layers.push((partial, 1.0));
        }
        mix_mono(&layers)?
    } else {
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
                vibrato_rate_hz: spec.vibrato_rate_hz,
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
        mix_mono(&[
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
        ])?
    };

    let env = attack_sustain_release_envelope(
        frames,
        sample_rate,
        spec.attack_seconds,
        spec.attack_curve,
        spec.release_seconds,
    )?;
    control_gain(&raw_tone, FramePosition::new(0), &env).map_err(|_| GmPresetError::DspFailure)
}

/// Generates sustained breath noise from seeded white noise band-pass filtered
/// via [`noise_band`] (`damping = 0.0`) and shaped by a click-free ASR
/// envelope via [`control_gain`].
fn render_breath_noise(
    velocity: f64,
    spec: BreathSpec,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    let nyquist = sample_rate.get() as f64 / 2.0;
    let raw = noise_band(NoiseBandSpec {
        center_frequency_hz: spec.center_hz.clamp(40.0, nyquist * 0.78),
        q: spec.q,
        damping_rate_per_second: 0.0,
        seed: spec.seed,
        amplitude: sample_from_f64(spec.amplitude * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;
    let env = attack_sustain_release_envelope(
        frames,
        sample_rate,
        spec.attack_seconds,
        spec.attack_curve,
        spec.release_seconds,
    )?;
    control_gain(&raw, FramePosition::new(0), &env).map_err(|_| GmPresetError::DspFailure)
}

/// Generates a short onset breath "chiff" burst using exponentially damped
/// band-passed seeded noise with click-free onset/release edges.
fn render_chiff(
    velocity: f64,
    spec: ChiffSpec,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    let nyquist = sample_rate.get() as f64 / 2.0;
    let raw = noise_band(NoiseBandSpec {
        center_frequency_hz: spec.center_hz.clamp(80.0, nyquist * 0.78),
        q: spec.q,
        damping_rate_per_second: spec.damping_rate_per_second,
        seed: spec.seed,
        amplitude: sample_from_f64(spec.amplitude * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;
    let env = attack_sustain_release_envelope(
        frames,
        sample_rate,
        spec.attack_seconds,
        1.0,
        spec.release_seconds,
    )?;
    control_gain(&raw, FramePosition::new(0), &env).map_err(|_| GmPresetError::DspFailure)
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

/// GM Program 73: **Piccolo**.
///
/// # Target instrument characteristics
/// Half-size transverse orchestral flute with a bright, incisive, piercing
/// tone, prominent second harmonic, crisp agile attack, and a narrow, focused
/// high-velocity air jet.
///
/// > **Transposition note**: A real orchestral piccolo is a transposing
/// > instrument that sounds **one octave higher than written**. Following the
/// > GM preset convention, this function renders directly at the caller's
/// > `frequency_hz` without transposing, expressing the piccolo's upper-octave
/// > brilliance through its stronger 2nd harmonic and tight breath stream.
///
/// # Synthesis rationale
/// - **Bright harmonic core**: `4` sparse harmonics `[1.00, 0.58, 0.18, 0.06]`
///   emphasizing the 2nd harmonic, crisp `24 ms` / `22 ms` ASR, and light
///   delayed vibrato (`5.8 Hz`, `depth = 0.0045` after `0.18 s`).
/// - **Focused breath stream**: narrow band-passed seeded noise (`Q = 3.2`
///   near `2.4 * f0`, `0.045 * velocity`, `seed = 1073`) plus a brief crisp
///   onset chiff (`damping = 48 s^-1`, `0.045 * velocity`, `seed = 2073`).
pub fn gm_073_piccolo(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    // Prominent 2nd harmonic captures the piercing piccolo sheen at the requested pitch.
    const PARTIALS: [(usize, f64); 4] = [(1, 1.00), (2, 0.58), (3, 0.18), (4, 0.06)];
    let tone = render_pipe_tone(
        frequency_hz,
        velocity,
        &PARTIALS,
        PipeToneSpec {
            target_peak: 0.66,
            attack_seconds: 0.024,
            attack_curve: 1.0,
            release_seconds: 0.022,
            vibrato_onset_seconds: 0.18,
            vibrato_fade_seconds: 0.14,
            vibrato_rate_hz: 5.8,
            vibrato_depth: 0.004_5,
        },
        frames,
        sample_rate,
    )?;

    let breath = render_breath_noise(
        velocity,
        BreathSpec {
            // Narrow, focused air stream (high Q) above fundamental.
            center_hz: (2.4 * frequency_hz).clamp(1_800.0, 5_600.0),
            q: 3.2,
            amplitude: 0.045,
            seed: 1_073,
            attack_seconds: 0.018,
            attack_curve: 1.0,
            release_seconds: 0.022,
        },
        frames,
        sample_rate,
    )?;

    let chiff = render_chiff(
        velocity,
        ChiffSpec {
            center_hz: (3.2 * frequency_hz).clamp(2_400.0, 6_000.0),
            q: 2.4,
            damping_rate_per_second: 48.0,
            amplitude: 0.045,
            seed: 2_073,
            attack_seconds: 0.002,
            release_seconds: 0.012,
        },
        frames,
        sample_rate,
    )?;

    mix_mono(&[(tone, 1.0), (breath, 1.0), (chiff, 1.0)])
}

/// GM Program 74: **Flute**.
///
/// # Target instrument characteristics
/// Concert C transverse flute: pure, singing fundamental supported by a gentle
/// second harmonic, moderate airy breath noise centered around the fundamental
/// register, and a warm classical vibrato blooming after the initial attack.
///
/// # Synthesis rationale
/// - **Fundamental-centered core**: `[1.00, 0.24, 0.06, 0.015]` partials with
///   `55 ms` / `35 ms` ASR fade and delayed vibrato (`onset = 0.22 s`, `fade =
///   0.16 s`, `5.2 Hz`, `depth = 0.0065` ≈ `±11 cents`) crossfaded cleanly from
///   a straight breath onset.
/// - **Moderate breath airflow**: seeded noise band-passed near the fundamental
///   (`1.15 * f0`, `Q = 1.2`, `0.115 * velocity`, `seed = 1074`) with a smooth
///   ASR breath envelope.
pub fn gm_074_flute(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    const PARTIALS: [(usize, f64); 4] = [(1, 1.00), (2, 0.24), (3, 0.06), (4, 0.015)];
    let tone = render_pipe_tone(
        frequency_hz,
        velocity,
        &PARTIALS,
        PipeToneSpec {
            target_peak: 0.68,
            attack_seconds: 0.055,
            attack_curve: 1.2,
            release_seconds: 0.035,
            // Classical flute vibrato enters smoothly in the sustain half.
            vibrato_onset_seconds: 0.22,
            vibrato_fade_seconds: 0.16,
            vibrato_rate_hz: 5.2,
            vibrato_depth: 0.006_5,
        },
        frames,
        sample_rate,
    )?;

    let breath = render_breath_noise(
        velocity,
        BreathSpec {
            center_hz: (1.15 * frequency_hz).clamp(380.0, 2_200.0),
            q: 1.2,
            amplitude: 0.115,
            seed: 1_074,
            attack_seconds: 0.035,
            attack_curve: 1.0,
            release_seconds: 0.035,
        },
        frames,
        sample_rate,
    )?;

    mix_mono(&[(tone, 1.0), (breath, 1.0)])
}

/// GM Program 75: **Recorder**.
///
/// # Target instrument characteristics
/// Wooden fipple duct flute: almost pure fundamental with very weak upper
/// partials, **no vibrato** (straight baroque intonation), and a short crisp
/// consonant breath "chiff" at note onset as the air sheet strikes the labium.
///
/// # Synthesis rationale
/// - **Pure straight tone**: `3` minimal partials `[1.00, 0.065, 0.02]` with
///   `vibrato_depth = 0.0` (strictly straight [`damped_sine`] synthesis) and
///   `22 ms` / `25 ms` ASR.
/// - **Attack chiff + faint air**: brief `~35 ms` band-passed onset chiff
///   (`3.2 * f0`, `Q = 2.0`, `damping = 58 s^-1`, `0.12 * velocity`, `seed =
///   2075`) layered with subtle sustained fipple air (`0.014 * velocity`,
///   `seed = 1075`).
pub fn gm_075_recorder(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    const PARTIALS: [(usize, f64); 3] = [(1, 1.00), (2, 0.065), (3, 0.02)];
    let tone = render_pipe_tone(
        frequency_hz,
        velocity,
        &PARTIALS,
        PipeToneSpec {
            target_peak: 0.72,
            attack_seconds: 0.022,
            attack_curve: 1.0,
            release_seconds: 0.025,
            // Straight recorder pitch: zero vibrato.
            vibrato_onset_seconds: 0.0,
            vibrato_fade_seconds: 0.01,
            vibrato_rate_hz: 0.0,
            vibrato_depth: 0.0,
        },
        frames,
        sample_rate,
    )?;

    let chiff = render_chiff(
        velocity,
        ChiffSpec {
            // Brief crisp fipple labium "chiff" transient.
            center_hz: (3.2 * frequency_hz).clamp(1_600.0, 4_200.0),
            q: 2.0,
            damping_rate_per_second: 58.0,
            amplitude: 0.12,
            seed: 2_075,
            attack_seconds: 0.002,
            release_seconds: 0.012,
        },
        frames,
        sample_rate,
    )?;

    let breath = render_breath_noise(
        velocity,
        BreathSpec {
            center_hz: (2.2 * frequency_hz).clamp(1_100.0, 3_000.0),
            q: 2.2,
            amplitude: 0.014,
            seed: 1_075,
            attack_seconds: 0.020,
            attack_curve: 1.0,
            release_seconds: 0.025,
        },
        frames,
        sample_rate,
    )?;

    mix_mono(&[(tone, 1.0), (chiff, 1.0), (breath, 1.0)])
}

/// GM Program 76: **Pan Flute**.
///
/// # Target instrument characteristics
/// Stopped cane pipe ensemble (zampona / syrinx): soft, breathy, slow-blooming
/// onset with a round, hollow fundamental (faint odd 3rd partial from the
/// closed pipe bottom) enveloped in broad, velvety breath noise.
///
/// # Synthesis rationale
/// - **Round stopped-cane tone**: `[1.00, 0.05, 0.08]` partials with slow soft
///   `130 ms` attack (`curve = 1.4`), `55 ms` release, and subtle late shimmer
///   (`4.6 Hz`, `depth = 0.0030` after `0.30 s`).
/// - **Broad velvety breath**: wide-band (`Q = 0.65`) seeded breath noise
///   centered near `1.8 * f0` (`0.22 * velocity`, `seed = 1076`) rising gently
///   over `105 ms`.
pub fn gm_076_pan_flute(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    // Stopped cane tube: round fundamental with faint 3rd harmonic.
    const PARTIALS: [(usize, f64); 3] = [(1, 1.00), (2, 0.05), (3, 0.08)];
    let tone = render_pipe_tone(
        frequency_hz,
        velocity,
        &PARTIALS,
        PipeToneSpec {
            target_peak: 0.62,
            attack_seconds: 0.130,
            attack_curve: 1.4,
            release_seconds: 0.055,
            vibrato_onset_seconds: 0.30,
            vibrato_fade_seconds: 0.20,
            vibrato_rate_hz: 4.6,
            vibrato_depth: 0.003_0,
        },
        frames,
        sample_rate,
    )?;

    let breath = render_breath_noise(
        velocity,
        BreathSpec {
            // Wide, soft pan-pipe airiness.
            center_hz: (1.8 * frequency_hz).clamp(900.0, 2_600.0),
            q: 0.65,
            amplitude: 0.22,
            seed: 1_076,
            attack_seconds: 0.105,
            attack_curve: 1.25,
            release_seconds: 0.055,
        },
        frames,
        sample_rate,
    )?;

    mix_mono(&[(tone, 1.0), (breath, 1.0)])
}

/// GM Program 77: **Blown Bottle**.
///
/// # Target instrument characteristics
/// Helmholtz glass cavity resonator excited by blowing across the neck:
/// virtually pure sinusoidal fundamental with negligible upper harmonics and a
/// low, muffled, hollow breath cushion.
///
/// # Synthesis rationale
/// - **Pure Helmholtz fundamental**: `[1.00, 0.018, 0.008]` straight tone (no
///   vibrato, `85 ms` soft attack, `45 ms` release) so upper harmonic energy is
///   orders of magnitude below the fundamental.
/// - **Muffled hollow breath**: seeded noise band-passed low (`1.1 * f0`,
///   clamped to `220..=900 Hz`, `Q = 1.4`, `0.13 * velocity`, `seed = 1077`)
///   and passed through a `1.1 kHz` [`biquad`] low-pass for enclosed cavity
///   warmth.
pub fn gm_077_blown_bottle(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    // Helmholtz resonance: practically pure sine fundamental.
    const PARTIALS: [(usize, f64); 3] = [(1, 1.00), (2, 0.018), (3, 0.008)];
    let tone = render_pipe_tone(
        frequency_hz,
        velocity,
        &PARTIALS,
        PipeToneSpec {
            target_peak: 0.72,
            attack_seconds: 0.085,
            attack_curve: 1.3,
            release_seconds: 0.045,
            vibrato_onset_seconds: 0.0,
            vibrato_fade_seconds: 0.01,
            vibrato_rate_hz: 0.0,
            vibrato_depth: 0.0,
        },
        frames,
        sample_rate,
    )?;

    let raw_breath = render_breath_noise(
        velocity,
        BreathSpec {
            center_hz: (1.1 * frequency_hz).clamp(220.0, 900.0),
            q: 1.4,
            amplitude: 0.13,
            seed: 1_077,
            attack_seconds: 0.075,
            attack_curve: 1.2,
            release_seconds: 0.045,
        },
        frames,
        sample_rate,
    )?;
    // Muffle high hiss so the breath feels trapped inside a glass cavity.
    let hollow_breath = apply_lowpass(&raw_breath, 1_100.0, sample_rate)?;

    mix_mono(&[(tone, 1.0), (hollow_breath, 1.0)])
}

/// Renders one phase-continuous shakuhachi partial: a `95 ms` upward pitch
/// scoop from `0.94 * hz` to `hz` via [`chirplet`], spliced seamlessly at
/// matching analytic phase into a sustained [`damped_sine`] / [`vibrato_atom`]
/// tail.
fn render_scooped_partial(
    hz: f64,
    amplitude: Sample,
    scoop_frames: u64,
    total_frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    let rate = sample_rate.get() as f64;
    let nyquist = rate / 2.0;
    let total = total_frames.get();
    let scoop = scoop_frames.min(total);
    let start_hz = 0.94 * hz;

    let scoop_buf = chirplet(ChirpletSpec {
        start_frequency_hz: start_hz,
        end_frequency_hz: hz,
        damping_rate_per_second: 0.0,
        amplitude,
        phase_cycles: 0.0,
        frames: FrameCount::new(scoop),
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;

    if scoop >= total {
        return Ok(scoop_buf);
    }

    // Closed-form chirplet phase at n = scoop_frames ensures C1 pitch & phase continuity.
    let scoop_sec = scoop as f64 / rate;
    let end_phase = (0.5 * (start_hz + hz) * scoop_sec).rem_euclid(1.0);
    let rem_frames = FrameCount::new(total - scoop);
    let vib_depth = 0.004_0_f64.min(((nyquist / hz) - 1.0) * 0.45).max(0.0);

    let straight = damped_sine(DampedSineSpec {
        frequency_hz: hz,
        damping_rate_per_second: 0.0,
        amplitude,
        phase_cycles: end_phase,
        frames: rem_frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;

    let tail = if vib_depth > 0.0 {
        let vib = vibrato_atom(VibratoAtomSpec {
            frequency_hz: hz,
            damping_rate_per_second: 0.0,
            vibrato_rate_hz: 4.8,
            vibrato_depth: vib_depth,
            vibrato_phase_cycles: 0.0,
            amplitude,
            phase_cycles: end_phase,
            frames: rem_frames,
            sample_rate,
        })
        .map_err(|_| GmPresetError::DspFailure)?;

        let rem_len = usize::try_from(rem_frames.get()).map_err(|_| GmPresetError::Allocation)?;
        let mut s_gain = Vec::with_capacity(rem_len);
        let mut v_gain = Vec::with_capacity(rem_len);
        for n in 0..rem_len {
            let t = n as f64 / rate;
            let xfade = ((t - 0.18) / 0.16).clamp(0.0, 1.0);
            s_gain.push(1.0 - xfade);
            v_gain.push(xfade);
        }
        let s_ctrl = ControlSignal::samples(FramePosition::new(0), s_gain)
            .map_err(|_| GmPresetError::DspFailure)?;
        let v_ctrl = ControlSignal::samples(FramePosition::new(0), v_gain)
            .map_err(|_| GmPresetError::DspFailure)?;
        mix_mono(&[
            (
                control_gain(&straight, FramePosition::new(0), &s_ctrl)
                    .map_err(|_| GmPresetError::DspFailure)?,
                1.0,
            ),
            (
                control_gain(&vib, FramePosition::new(0), &v_ctrl)
                    .map_err(|_| GmPresetError::DspFailure)?,
                1.0,
            ),
        ])?
    } else {
        straight
    };

    let pos_scoop =
        PositionedAudio::new(FramePosition::new(0), scoop_buf).ok_or(GmPresetError::Allocation)?;
    let pos_tail = PositionedAudio::new(FramePosition::new(scoop as i64), tail)
        .ok_or(GmPresetError::Allocation)?;
    let joined = mix(&[pos_scoop, pos_tail], &[vec![Sample::ONE, Sample::ONE]])
        .map_err(|_| GmPresetError::DspFailure)?;
    Ok(joined.buffer().clone())
}

/// GM Program 78: **Shakuhachi**.
///
/// # Target instrument characteristics
/// Japanese end-blown notched bamboo flute (*utaguchi* blowing edge): strong
/// turbulent breath noise, rough air-rush onset, an upward pitch scoop into
/// the target pitch (`~0.94 * f0 -> f0`), and sparse woody bamboo harmonics.
///
/// > **Expressive limitation**: Traditional shakuhachi techniques such as
/// > **meri / kari** (head-angle pitch bending and timbral darkening or
/// > brightening), *muraiki* explosive breath accents, *komibuki* diaphragm
/// > pulsing, and microtonal finger shading cannot be represented by a single
/// > fixed-pitch GM preset call.
///
/// # Synthesis rationale
/// - **Scooped sparse bamboo core**: `4` sparse harmonics `(1, 1.00)`,
///   `(2, 0.22)`, `(3, 0.14)`, `(5, 0.05)`, each sweeping from `0.94 * k * f0`
///   to `k * f0` over `95 ms` via [`chirplet`] and joining phase-continuously
///   into a sustained tail with gentle bamboo vibrato (`4.8 Hz`, `depth =
///   0.0040`), wrapped in a `30 ms` / `40 ms` ASR fade.
/// - **Strong turbulent breath + rough attack**: wide sustained breath noise
///   (`2.0 * f0`, `Q = 0.70`, `0.38 * velocity`, `seed = 1078`) layered with a
///   rough onset air rush (`2.8 * f0`, `Q = 0.9`, `damping = 16 s^-1`, `0.30 *
///   velocity`, `seed = 2078`).
pub fn gm_078_shakuhachi(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    // Sparse woody bamboo partials.
    const PARTIALS: [(usize, f64); 4] = [(1, 1.00), (2, 0.22), (3, 0.14), (5, 0.05)];
    let nyquist = sample_rate.get() as f64 / 2.0;
    let rate = sample_rate.get() as f64;
    let scoop_frames = (0.095 * rate).round().max(1.0) as u64;

    let active: Vec<(f64, f64)> = PARTIALS
        .iter()
        .filter_map(|&(k, w)| {
            let hz = k as f64 * frequency_hz;
            if hz * 1.01 < nyquist {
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

    let mut partial_layers = Vec::with_capacity(active.len());
    for (hz, w) in active {
        let amp = sample_from_f64(0.58 * velocity * (w / weight_sum))?;
        let partial = render_scooped_partial(hz, amp, scoop_frames, frames, sample_rate)?;
        partial_layers.push((partial, 1.0));
    }
    let raw_tone = mix_mono(&partial_layers)?;
    let tone_env = attack_sustain_release_envelope(frames, sample_rate, 0.030, 1.0, 0.040)?;
    let tone = control_gain(&raw_tone, FramePosition::new(0), &tone_env)
        .map_err(|_| GmPresetError::DspFailure)?;

    // Prominent sustained utaguchi breath turbulence.
    let breath = render_breath_noise(
        velocity,
        BreathSpec {
            center_hz: (2.0 * frequency_hz).clamp(1_100.0, 2_800.0),
            q: 0.70,
            amplitude: 0.38,
            seed: 1_078,
            attack_seconds: 0.025,
            attack_curve: 0.9,
            release_seconds: 0.040,
        },
        frames,
        sample_rate,
    )?;

    // Rough turbulent attack air rush.
    let attack_rush = render_chiff(
        velocity,
        ChiffSpec {
            center_hz: (2.8 * frequency_hz).clamp(1_800.0, 4_200.0),
            q: 0.9,
            damping_rate_per_second: 16.0,
            amplitude: 0.30,
            seed: 2_078,
            attack_seconds: 0.004,
            release_seconds: 0.020,
        },
        frames,
        sample_rate,
    )?;

    mix_mono(&[(tone, 1.0), (breath, 1.0), (attack_rush, 1.0)])
}

/// GM Program 79: **Whistle**.
///
/// # Target instrument characteristics
/// Human lip whistle: nearly pure sinusoidal tone with just a trace of 2nd
/// harmonic, minimal breath hiss, and nimble, slightly brisk singing vibrato.
///
/// # Synthesis rationale
/// - **Near-pure lip tone**: `[1.00, 0.035]` partials with nimble `6.2 Hz`
///   vibrato (`depth = 0.0060` ≈ `±10 cents`, `onset = 0.10 s`, `fade =
///   0.10 s`) and `38 ms` / `28 ms` ASR fade.
/// - **Minimal air hiss**: very thin seeded breath noise (`2.6 * f0`, `Q =
///   2.2`, `0.008 * velocity`, `seed = 1079`).
pub fn gm_079_whistle(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    const PARTIALS: [(usize, f64); 2] = [(1, 1.00), (2, 0.035)];
    let tone = render_pipe_tone(
        frequency_hz,
        velocity,
        &PARTIALS,
        PipeToneSpec {
            target_peak: 0.72,
            attack_seconds: 0.038,
            attack_curve: 1.1,
            release_seconds: 0.028,
            // Slightly brisk human-whistle vibrato.
            vibrato_onset_seconds: 0.10,
            vibrato_fade_seconds: 0.10,
            vibrato_rate_hz: 6.2,
            vibrato_depth: 0.006_0,
        },
        frames,
        sample_rate,
    )?;

    let breath = render_breath_noise(
        velocity,
        BreathSpec {
            center_hz: (2.6 * frequency_hz).clamp(1_800.0, 4_500.0),
            q: 2.2,
            amplitude: 0.008,
            seed: 1_079,
            attack_seconds: 0.030,
            attack_curve: 1.0,
            release_seconds: 0.028,
        },
        frames,
        sample_rate,
    )?;

    mix_mono(&[(tone, 1.0), (breath, 1.0)])
}

/// GM Program 80: **Ocarina**.
///
/// # Target instrument characteristics
/// Enclosed ceramic vessel flute (Helmholtz resonator): round, sweet, softly
/// muffled tone built from a pure fundamental plus a gentle second harmonic,
/// calm onset, minimal vibrato, and minimal breath noise.
///
/// # Synthesis rationale
/// - **Muffled ceramic core**: `[1.00, 0.16, 0.02]` partials with calm `65 ms`
///   / `38 ms` ASR fade, minimal vibrato (`4.6 Hz`, `depth = 0.0018` ≈ `±3
///   cents` after `0.25 s`), and a soft `2.0 kHz` [`biquad`] low-pass.
/// - **Minimal breath**: faint soft air (`1.6 * f0`, `Q = 2.0`, `0.012 *
///   velocity`, `seed = 1080`).
pub fn gm_080_ocarina(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    const PARTIALS: [(usize, f64); 3] = [(1, 1.00), (2, 0.16), (3, 0.02)];
    let raw_tone = render_pipe_tone(
        frequency_hz,
        velocity,
        &PARTIALS,
        PipeToneSpec {
            target_peak: 0.72,
            attack_seconds: 0.065,
            attack_curve: 1.25,
            release_seconds: 0.038,
            vibrato_onset_seconds: 0.25,
            vibrato_fade_seconds: 0.15,
            vibrato_rate_hz: 4.6,
            vibrato_depth: 0.001_8,
        },
        frames,
        sample_rate,
    )?;
    // Ceramic enclosure rounds off upper harmonic brilliance.
    let tone = apply_lowpass(&raw_tone, 2_000.0, sample_rate)?;

    let breath = render_breath_noise(
        velocity,
        BreathSpec {
            center_hz: (1.6 * frequency_hz).clamp(900.0, 2_200.0),
            q: 2.0,
            amplitude: 0.012,
            seed: 1_080,
            attack_seconds: 0.055,
            attack_curve: 1.2,
            release_seconds: 0.038,
        },
        frames,
        sample_rate,
    )?;

    mix_mono(&[(tone, 1.0), (breath, 1.0)])
}

#[cfg(test)]
mod tests {
    use super::super::test_helpers::sample_rate;
    use super::*;
    use crate::analysis::{AnalysisWindow, spectrum};

    /// Measures the fraction of steady-sustain spectral energy falling outside
    /// `±35 Hz` windows around integer harmonics `k * f0` (`k >= 1`), isolating
    /// broadband breath noise from harmonic + vibrato sideband energy.
    fn non_harmonic_noise_energy_ratio(
        buffer: &AudioBuffer,
        f0: f64,
        start_frame: usize,
        fft_size: usize,
        rate: SampleRate,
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
        let guard_hz = 35.0;

        let mut total_energy = 0.0_f64;
        let mut noise_energy = 0.0_f64;
        for (bin, &mag) in spec.magnitudes.iter().enumerate().skip(1) {
            let hz = bin as f64 * bin_hz;
            let e = mag * mag;
            total_energy += e;
            let nearest_k = (hz / f0).round().max(1.0);
            if (hz - nearest_k * f0).abs() > guard_hz {
                noise_energy += e;
            }
        }
        assert!(total_energy > 0.0);
        noise_energy / total_energy
    }

    #[test]
    fn breath_noise_ratio_orders_shakuhachi_above_flute_above_whistle() {
        let rate = sample_rate();
        let frames = FrameCount::new(48_000); // 1.0 s
        let f0 = 440.0;
        let start_frame = 16_384_usize; // ~0.34 s (well past Shakuhachi's 95 ms scoop)
        let fft_size = 16_384_usize;

        let shakuhachi = gm_078_shakuhachi(f0, 0.8, frames, rate).unwrap();
        let flute = gm_074_flute(f0, 0.8, frames, rate).unwrap();
        let whistle = gm_079_whistle(f0, 0.8, frames, rate).unwrap();

        let r_shakuhachi =
            non_harmonic_noise_energy_ratio(&shakuhachi, f0, start_frame, fft_size, rate);
        let r_flute = non_harmonic_noise_energy_ratio(&flute, f0, start_frame, fft_size, rate);
        let r_whistle = non_harmonic_noise_energy_ratio(&whistle, f0, start_frame, fft_size, rate);

        assert!(
            r_shakuhachi > r_flute * 3.0 && r_flute > r_whistle * 5.0,
            "expected non-harmonic breath noise ratio Shakuhachi ({r_shakuhachi:.6}) > Flute ({r_flute:.6}) > Whistle ({r_whistle:.6})"
        );
    }

    #[test]
    fn blown_bottle_has_high_fundamental_purity() {
        let rate = sample_rate();
        let frames = FrameCount::new(38_400); // 0.8 s
        let f0 = 440.0;
        let start_frame = 12_000_usize; // 0.25 s sustain
        let fft_size = 16_384_usize;
        let bin_hz = rate.get() as f64 / fft_size as f64;

        let bottle = gm_077_blown_bottle(f0, 0.8, frames, rate).unwrap();
        let ch = bottle.channel(0).unwrap();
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

        let harmonic_energy = |n: usize| -> f64 {
            let center = n as f64 * f0;
            let lo = ((center - 20.0) / bin_hz).floor().max(0.0) as usize;
            let hi = ((center + 20.0) / bin_hz)
                .ceil()
                .min((spec.magnitudes.len() - 1) as f64) as usize;
            spec.magnitudes[lo..=hi].iter().map(|&m| m * m).sum()
        };

        let fundamental = harmonic_energy(1);
        let upper_harmonics: f64 = (2..=8).map(harmonic_energy).sum();

        assert!(
            upper_harmonics < fundamental * 0.01,
            "expected Blown Bottle upper harmonics ({upper_harmonics:.8}) << fundamental ({fundamental:.8})"
        );
    }

    /// Measures peak modulation magnitude (in Hz) of instantaneous fundamental
    /// zero-crossing frequency within `4.0..=7.0 Hz` over `[0.45 s, 1.35 s)`.
    fn late_sustain_vibrato_swing_hz(buffer: &AudioBuffer, f0: f64, rate: SampleRate) -> f64 {
        let fs = rate.get() as f64;
        let positioned = PositionedAudio::new(FramePosition::new(0), buffer.clone()).unwrap();
        let bp_freq = ControlSignal::constant(f0).unwrap();
        let bp_q = ControlSignal::constant(3.0).unwrap();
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

        let start_sec = 0.45_f64;
        let end_sec = 1.35_f64;
        let start = (start_sec * fs) as usize;
        let end = (end_sec * fs) as usize;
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

        let slot_dt = 0.010_f64;
        let num_slots = (((end_sec - start_sec) / slot_dt).round()) as usize;
        let mut slot_sum = vec![0.0_f64; num_slots];
        let mut slot_cnt = vec![0_usize; num_slots];
        for pair in crossings.windows(2) {
            let t_mid = 0.5 * (pair[0] + pair[1]) - start_sec;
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
                assert!(c > 0);
                s / c as f64
            })
            .collect();
        let mean_hz = freq_track.iter().sum::<f64>() / freq_track.len() as f64;
        let dev: Vec<f64> = freq_track.iter().map(|&f| f - mean_hz).collect();

        let mod_rate = 1.0 / slot_dt;
        let n = dev.len() as f64;
        let mut best_mag = 0.0_f64;
        for step in 8..=14 {
            let f_mod = step as f64 * 0.5; // 4.0..=7.0 Hz
            let mut re = 0.0_f64;
            let mut im = 0.0_f64;
            for (i, &x) in dev.iter().enumerate() {
                let angle = core::f64::consts::TAU * f_mod * (i as f64) / mod_rate;
                re += x * angle.cos();
                im -= x * angle.sin();
            }
            let mag = 2.0 * (re * re + im * im).sqrt() / n;
            best_mag = best_mag.max(mag);
        }
        best_mag
    }

    #[test]
    fn flute_exhibits_late_vibrato_while_recorder_remains_straight() {
        let rate = sample_rate();
        let frames = FrameCount::new(72_000); // 1.5 s
        let f0 = 440.0;

        let flute = gm_074_flute(f0, 0.8, frames, rate).unwrap();
        let recorder = gm_075_recorder(f0, 0.8, frames, rate).unwrap();

        let flute_vib = late_sustain_vibrato_swing_hz(&flute, f0, rate);
        let recorder_vib = late_sustain_vibrato_swing_hz(&recorder, f0, rate);

        assert!(
            flute_vib > 1.5 && flute_vib > recorder_vib * 10.0,
            "expected Flute late vibrato ({flute_vib:.3} Hz) >> Recorder ({recorder_vib:.3} Hz)"
        );
    }
}
