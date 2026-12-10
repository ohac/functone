//! General MIDI Series 15: Percussive family (Programs 113–120).
//!
//! Unpitched and semi-pitched percussive instruments spanning high inharmonic
//! metal bells (`Tinkle Bell`, `Agogo`, `Steel Drums`), short resonant wood
//! knocks (`Woodblock`), pitch-dropping membrane drums (`Taiko Drum`,
//! `Melodic Tom`, `Synth Drum`), and reverse noise swells (`Reverse Cymbal`).
//!
//! Because several timbres in this family are percussion effects rather than
//! harmonic sustain tones, each preset documents how `frequency_hz` maps to
//! its primary pitch or resonant body center. All noise-based components use
//! explicit deterministic seeds so identical inputs always yield bit-identical
//! [`AudioBuffer`] outputs.

use super::{
    GmPresetError, mix_mono, modal_bar_strike, sample_from_f64, silence_if_empty_or_zero,
    validate_note,
};
use crate::{
    BiquadKind, BiquadSpec, ChirpletSpec, ControlSignal, DampedSineSpec, ImpulseAtomSpec,
    NoiseBandSpec, ResonatorBankSpec, ResonatorMode, WaveshaperKind, WaveshaperSpec, biquad,
    chirplet, control_gain, damped_sine, impulse_atom, mix, noise_band, resonator_bank, waveshaper,
    white_noise,
};
use functone_core::{AudioBuffer, FrameCount, FramePosition, PositionedAudio, Sample, SampleRate};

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

/// Generates a phase-continuous downward pitch-drop fundamental: sweeps
/// linearly from `start_hz` to `end_hz` over `drop_seconds` via [`chirplet`],
/// then splices seamlessly at matching analytic phase and decayed amplitude
/// into a [`damped_sine`] tail at `end_hz`.
#[allow(clippy::too_many_arguments)]
fn render_pitch_drop_fundamental(
    start_hz: f64,
    end_hz: f64,
    drop_seconds: f64,
    damping_rate_per_second: f64,
    amplitude: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    let total = frames.get();
    if total == 0 {
        return AudioBuffer::silence(1, 0).map_err(|_| GmPresetError::Allocation);
    }
    let rate = sample_rate.get() as f64;
    let nyquist = rate / 2.0;
    let clamped_start = start_hz.clamp(20.0, nyquist * 0.90);
    let clamped_end = end_hz.clamp(20.0, nyquist * 0.90);
    let drop_frames = ((drop_seconds * rate).round().max(1.0) as u64).min(total);

    let head = chirplet(ChirpletSpec {
        start_frequency_hz: clamped_start,
        end_frequency_hz: clamped_end,
        damping_rate_per_second,
        amplitude: sample_from_f64(amplitude)?,
        phase_cycles: 0.0,
        frames: FrameCount::new(drop_frames),
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;

    if drop_frames >= total {
        return Ok(head);
    }

    // Match instantaneous phase and decayed envelope at the splice boundary.
    let drop_sec = drop_frames as f64 / rate;
    let end_phase = (0.5 * (clamped_start + clamped_end) * drop_sec).rem_euclid(1.0);
    let tail_amp = amplitude * (-damping_rate_per_second * drop_sec).exp();
    let tail_frames = FrameCount::new(total - drop_frames);
    let tail = damped_sine(DampedSineSpec {
        frequency_hz: clamped_end,
        damping_rate_per_second,
        amplitude: sample_from_f64(tail_amp)?,
        phase_cycles: end_phase,
        frames: tail_frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;

    let pos_head =
        PositionedAudio::new(FramePosition::new(0), head).ok_or(GmPresetError::Allocation)?;
    let pos_tail = PositionedAudio::new(FramePosition::new(drop_frames as i64), tail)
        .ok_or(GmPresetError::Allocation)?;
    let joined = mix(&[pos_head, pos_tail], &[vec![Sample::ONE, Sample::ONE]])
        .map_err(|_| GmPresetError::DspFailure)?;
    Ok(joined.buffer().clone())
}

/// Mixes positioned mono events cleanly clipped into `[0, frames)`.
fn mix_positioned_to_len(
    events: &[(i64, AudioBuffer, f64)],
    frames: FrameCount,
) -> Result<AudioBuffer, GmPresetError> {
    let target_len = usize::try_from(frames.get()).map_err(|_| GmPresetError::Allocation)?;
    let mut positioned = Vec::with_capacity(events.len() + 1);
    let mut weights = Vec::with_capacity(events.len() + 1);

    let anchor = AudioBuffer::silence(1, target_len).map_err(|_| GmPresetError::Allocation)?;
    positioned.push(
        PositionedAudio::new(FramePosition::new(0), anchor).ok_or(GmPresetError::Allocation)?,
    );
    weights.push(Sample::ONE);

    for (start, buf, weight) in events {
        if *start < 0 || (*start as usize) >= target_len || buf.frame_count() == 0 {
            continue;
        }
        let available = target_len - (*start as usize);
        let clipped = if buf.frame_count() <= available {
            buf.clone()
        } else {
            let ch = buf.channel(0).ok_or(GmPresetError::Allocation)?;
            AudioBuffer::from_channels(vec![ch[..available].to_vec()])
                .map_err(|_| GmPresetError::Allocation)?
        };
        positioned.push(
            PositionedAudio::new(FramePosition::new(*start), clipped)
                .ok_or(GmPresetError::Allocation)?,
        );
        weights.push(sample_from_f64(*weight)?);
    }

    let mixed = mix(&positioned, &[weights]).map_err(|_| GmPresetError::DspFailure)?;
    Ok(mixed.buffer().clone())
}

/// GM Program 113: **Tinkle Bell**.
///
/// # Meaning of `frequency_hz`
/// Reference lower bell partial; shimmering high-register inharmonic overtones
/// sit from `2.0 * frequency_hz` up to `12.1 * frequency_hz` (safely below
/// Nyquist) so the overall bell timbre leans crisp and airy.
///
/// # Target instrument characteristics
/// Tiny metal jingle / finger bell with bright, shimmering inharmonic upper
/// modes, a delicate metallic clapper ping at onset, and a long crystalline
/// ring.
///
/// # Synthesis rationale
/// Layers `7` shimmering inharmonic [`damped_sine`] bell partials
/// (`[1.00, 2.00, 2.756, 4.07, 5.404, 7.62, 10.25] * f0`, slow crystalline
/// damping `1.4..3.8 s^-1`) biased toward the upper modes, plus a tiny bright
/// metallic clapper click ([`impulse_atom`], `sigma = 70 µs`).
pub fn gm_113_tinkle_bell(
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

    // Small jingle-bell inharmonic modes leaning bright and high-pitched:
    // (ratio, damping_rate_per_second, amplitude)
    const BELL_MODES: [(f64, f64, f64); 7] = [
        (1.000, 1.4, 0.14),
        (2.000, 1.6, 0.24),
        (2.756, 1.9, 0.26),
        (4.070, 2.3, 0.24),
        (5.404, 2.7, 0.20),
        (7.620, 3.2, 0.15),
        (10.250, 3.8, 0.11),
    ];

    let mut layers = Vec::with_capacity(BELL_MODES.len() + 1);
    for (ratio, damping, amp) in BELL_MODES {
        let hz = ratio * frequency_hz;
        if hz < nyquist * 0.94 {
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

    if layers.is_empty() {
        return Err(GmPresetError::InvalidFrequency);
    }

    // Crisp metallic clapper ping at onset.
    let clapper_raw = impulse_atom(ImpulseAtomSpec {
        center_seconds: 0.000_3,
        sigma_seconds: 0.000_07,
        amplitude: sample_from_f64(0.14 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;
    let clapper = apply_biquad(
        &clapper_raw,
        BiquadKind::HighPass,
        2_800.0,
        core::f64::consts::FRAC_1_SQRT_2,
        0.0,
        sample_rate,
    )?;
    layers.push((clapper, 1.0));

    mix_mono(&layers)
}

/// Offset in seconds for the secondary upper bell strike in [`gm_114_agogo`].
pub(crate) const AGOGO_SECOND_STRIKE_SECONDS: f64 = 0.105;

/// GM Program 114: **Agogo**.
///
/// # Meaning of `frequency_hz`
/// Fundamental pitch of the primary (lower) metal agogo cone bell; the
/// secondary higher cone bell strikes `105 ms` later a perfect fifth higher
/// (`1.498 * frequency_hz`).
///
/// # Target instrument characteristics
/// Afro-Brazilian double-bell idiophone played in quick pairs: a bright, hollow
/// metallic clank on the lower bell followed ~`105 ms` later by a smaller,
/// higher-pitched secondary bell tap.
///
/// # Synthesis rationale
/// Excites two metallic [`modal_bar_strike`] bell banks (`sigma = 65 µs`,
/// cowbell/agogo modes `1.00, 1.56, 2.76, 4.18` with brisk metallic damping
/// `18..36 s^-1`):
/// - **Primary lower bell (`t = 0.000 s`)**: full strike at `1.0 * f0`.
/// - **Secondary higher bell (`t = 0.105 s`)**: smaller (`0.68x` amplitude)
///   and higher-pitched (`1.498 * f0`), producing a distinct second strike onset
///   well after `0.08 s`.
pub fn gm_114_agogo(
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

    // Hollow conical bell modes with brisk decay so the 105 ms second hit stands out cleanly.
    const BELL_MODES: [(f64, f64, f64); 4] = [
        (1.000, 18.0, 0.44),
        (1.560, 22.0, 0.28),
        (2.760, 26.0, 0.24),
        (4.180, 34.0, 0.14),
    ];

    let bell_1 = modal_bar_strike(
        frequency_hz,
        velocity,
        0.000_065,
        &BELL_MODES,
        frames,
        sample_rate,
    )?;
    let second_offset = (AGOGO_SECOND_STRIKE_SECONDS * rate).round() as i64;
    let total = frames.get() as i64;
    if second_offset >= total {
        return Ok(bell_1);
    }

    let second_hz = (1.498 * frequency_hz).min(nyquist * 0.85);
    let second_frames = FrameCount::new((total - second_offset) as u64);
    let bell_2 = modal_bar_strike(
        second_hz,
        velocity * 0.68,
        0.000_055,
        &BELL_MODES,
        second_frames,
        sample_rate,
    )?;

    mix_positioned_to_len(&[(0, bell_1, 1.0), (second_offset, bell_2, 1.0)], frames)
}

/// GM Program 115: **Steel Drums** (Steelpan).
///
/// # Meaning of `frequency_hz`
/// Tuned note pitch of the Caribbean steelpan facet.
///
/// # Target instrument characteristics
/// Bright, tropical tuned concave mild-steel drum struck with a rubber-tipped
/// stick: warm fundamental paired with an intentionally tuned strong octave
/// (`2.0 * f0`), compound fifth (`3.01 * f0`), and shimmering upper pan-sheet
/// modes (`4.08 * f0`, `5.28 * f0`), decaying at a medium singing pace.
///
/// # Acoustic rationale
/// Following Rossing, Hampton & Hansen (2000) / Fletcher & Rossing (1998,
/// Ch. 20), steelpan builders hammer each note oval to lock its 2nd and 3rd
/// modes into **harmonic octave (`2.0`) and twelfth (`~3.0`) ratios** while
/// neighboring skirt/note coupling adds faint metallic inharmonic upper modes
/// (`~4.08`, `~5.28`) above a brief soft rubber-mallet thud.
pub fn gm_115_steel_drums(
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

    // Steelpan note modes: strong tuned octave (2.0), twelfth (~3.01), and pan overtones.
    const PAN_MODES: [(f64, f64, f64); 5] = [
        (1.000, 2.8, 0.36),
        (2.000, 3.6, 0.30),
        (3.010, 5.2, 0.16),
        (4.080, 7.8, 0.10),
        (5.280, 11.0, 0.06),
    ];

    let mut layers = Vec::with_capacity(PAN_MODES.len() + 2);
    for (ratio, damping, amp) in PAN_MODES {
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

    // Soft rubber-tipped pan mallet contact thump.
    let rubber_thump = noise_band(NoiseBandSpec {
        center_frequency_hz: (2.2 * frequency_hz).clamp(550.0, nyquist * 0.72),
        q: 1.3,
        damping_rate_per_second: 85.0,
        seed: 1_115,
        amplitude: sample_from_f64(0.16 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;
    layers.push((rubber_thump, 1.0));

    let stick_tap = impulse_atom(ImpulseAtomSpec {
        center_seconds: 0.001_0,
        sigma_seconds: 0.000_45,
        amplitude: sample_from_f64(0.08 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;
    layers.push((stick_tap, 1.0));

    mix_mono(&layers)
}

/// GM Program 116: **Woodblock**.
///
/// # Meaning of `frequency_hz`
/// Gently shifts the single hollow hardwood cavity resonance within the
/// realistic woodblock register (`800–1500 Hz`) via
/// `(880.0 + 0.55 * frequency_hz).clamp(820.0, 1480.0)`, so higher MIDI pitches
/// sound like smaller woodblocks and lower pitches like larger blocks.
///
/// # Target instrument characteristics
/// Extremely short, dry, hollow hardwood knock with a single tight resonant
/// pitch peak and almost zero lingering tail after `~120 ms`.
///
/// # Synthesis rationale
/// Excites a single dominant wood-cavity [`resonator_bank`] mode (`820–1480 Hz`,
/// very fast `damping = 58.0 s^-1`, `T60 ≈ 119 ms`) using a crisp filtered
/// [`impulse_atom`] (`sigma = 220 µs`, band-passed at the cavity frequency)
/// plus a trace `2.2 kHz` hardwood stick click (`damping = 140 s^-1`, `seed =
/// 1116`), so energy past `0.15 s` falls below a fraction of a percent.
pub fn gm_116_woodblock(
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
    let wood_hz = (880.0 + 0.55 * frequency_hz)
        .clamp(820.0, 1_480.0)
        .min(nyquist * 0.75);

    let mallet_raw = impulse_atom(ImpulseAtomSpec {
        center_seconds: 0.000_8,
        sigma_seconds: 0.000_22,
        amplitude: sample_from_f64(0.90 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;
    let mallet_bp = apply_biquad(
        &mallet_raw,
        BiquadKind::BandPass,
        wood_hz,
        1.4,
        0.0,
        sample_rate,
    )?;

    // Single hollow wood-slot resonance with rapid decay (58 s^-1 -> <0.02% energy after 150 ms).
    let cavity = resonator_bank(
        &mallet_bp,
        &ResonatorBankSpec {
            modes: vec![ResonatorMode {
                frequency_hz: wood_hz,
                damping_rate_per_second: 58.0,
                amplitude: 0.85,
            }],
            sample_rate,
        },
    )
    .map_err(|_| GmPresetError::DspFailure)?;

    let stick_click = noise_band(NoiseBandSpec {
        center_frequency_hz: (2.0 * wood_hz).min(nyquist * 0.78),
        q: 2.0,
        damping_rate_per_second: 140.0,
        seed: 1_116,
        amplitude: sample_from_f64(0.16 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;

    mix_mono(&[(cavity, 1.0), (stick_click, 1.0)])
}

/// GM Program 117: **Taiko Drum**.
///
/// # Meaning of `frequency_hz`
/// Settled `(0, 1)` principal drumhead pitch of the large *taiko* barrel drum;
/// impact tension drives an immediate downward pitch drop from `1.42 *
/// frequency_hz` down to `frequency_hz`.
///
/// # Target instrument characteristics
/// Heavy, thunderous Japanese barrel drum struck with wooden *bachi* sticks:
/// an authoritative downward pitch sweep at onset, deep circular-membrane
/// overtones, and a dark low-passed cowhide burst.
///
/// # Synthesis rationale
/// - **Downward pitch-drop fundamental** (`render_pitch_drop_fundamental`):
///   phase-continuous [`chirplet`] sweeping from `1.42 * f0` down to `1.00 *
///   f0` over `110 ms` into a `1.00 * f0` [`damped_sine`] sustain (`damping =
///   3.2 s^-1`, `0.56 * velocity`).
/// - **Circular drumhead modes** ([`damped_sine`]): Bessel-like upper skin
///   modes at `1.59 * f0` (`7.5 s^-1`) and `2.14 * f0` (`11.0 s^-1`).
/// - **Low-passed cowhide burst & impact thud**: seeded [`noise_band`]
///   (`180 Hz`, `Q = 0.85`, `damping = 28 s^-1`, `seed = 1117`) shaped by a
///   `420 Hz` [`biquad`] low-pass plus a heavy low-passed [`impulse_atom`]
///   mallet thump (`280 Hz`).
pub fn gm_117_taiko_drum(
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

    // 1.42 * f0 -> 1.00 * f0 pitch drop over 110 ms, continuing smoothly at f0.
    let fundamental = render_pitch_drop_fundamental(
        1.42 * frequency_hz,
        frequency_hz,
        0.110,
        3.2,
        0.56 * velocity,
        frames,
        sample_rate,
    )?;
    let mut layers = vec![(fundamental, 1.0)];

    // Circular drumhead upper modes.
    for (ratio, damping, amp) in [(1.59, 7.5, 0.22), (2.14, 11.0, 0.12)] {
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

    // Low-passed cowhide noise burst.
    let hide_raw = noise_band(NoiseBandSpec {
        center_frequency_hz: 180.0_f64.min(nyquist * 0.72),
        q: 0.85,
        damping_rate_per_second: 28.0,
        seed: 1_117,
        amplitude: sample_from_f64(0.32 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;
    let hide_lp = apply_biquad(
        &hide_raw,
        BiquadKind::LowPass,
        420.0,
        core::f64::consts::FRAC_1_SQRT_2,
        0.0,
        sample_rate,
    )?;
    layers.push((hide_lp, 1.0));

    let thud_raw = impulse_atom(ImpulseAtomSpec {
        center_seconds: 0.003_0,
        sigma_seconds: 0.001_8,
        amplitude: sample_from_f64(0.36 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;
    let thud = apply_biquad(
        &thud_raw,
        BiquadKind::LowPass,
        280.0,
        core::f64::consts::FRAC_1_SQRT_2,
        0.0,
        sample_rate,
    )?;
    layers.push((thud, 1.0));

    mix_mono(&layers)
}

/// GM Program 118: **Melodic Tom**.
///
/// # Meaning of `frequency_hz`
/// Tuned resting drum pitch of the tom-tom.
///
/// # Target instrument characteristics
/// Focused, pitched single-headed/concert tom-tom with a clear `1.50 * f0 ->
/// f0` sinusoidal pitch sweep, a couple of clean drumhead harmonics, a light
/// stick tap, and medium decay (`5.4 s^-1`).
///
/// # Synthesis rationale
/// - **Pitch-dropping sinusoidal core**: `1.50 * f0` down to `1.00 * f0` over
///   `75 ms` (`render_pitch_drop_fundamental`, `damping = 5.4 s^-1`, `0.60 *
///   velocity`).
/// - **Sparse drumhead overtones** ([`damped_sine`]): `1.52 * f0` (`13 s^-1`)
///   and `2.05 * f0` (`19 s^-1`).
/// - **Light stick tap**: crisp `750 Hz` [`noise_band`] (`damping = 85 s^-1`,
///   `seed = 1118`).
pub fn gm_118_melodic_tom(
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

    let fundamental = render_pitch_drop_fundamental(
        1.50 * frequency_hz,
        frequency_hz,
        0.075,
        5.4,
        0.60 * velocity,
        frames,
        sample_rate,
    )?;
    let mut layers = vec![(fundamental, 1.0)];

    for (ratio, damping, amp) in [(1.52, 13.0, 0.16), (2.05, 19.0, 0.10)] {
        let hz = ratio * frequency_hz;
        if hz < nyquist {
            let partial = damped_sine(DampedSineSpec {
                frequency_hz: hz,
                damping_rate_per_second: damping,
                amplitude: sample_from_f64(amp * velocity)?,
                phase_cycles: 0.0,
                frames,
                sample_rate,
            })
            .map_err(|_| GmPresetError::DspFailure)?;
            layers.push((partial, 1.0));
        }
    }

    let stick = noise_band(NoiseBandSpec {
        center_frequency_hz: (2.8 * frequency_hz).clamp(600.0, nyquist * 0.72),
        q: 1.4,
        damping_rate_per_second: 85.0,
        seed: 1_118,
        amplitude: sample_from_f64(0.14 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;
    layers.push((stick, 1.0));

    mix_mono(&layers)
}

/// GM Program 119: **Synth Drum**.
///
/// # Meaning of `frequency_hz`
/// Settled electronic oscillator pitch sitting between a TR-808 low tom and
/// pitched analog kick.
///
/// # Target instrument characteristics
/// Punchy classic analog electronic drum combining a rapid, steep pitch drop
/// (`2.6 * f0 -> f0` in `36 ms`), subtle analog soft-clipping warmth, and a
/// crisp electronic noise/impulse snap at the attack.
///
/// # Synthesis rationale
/// - **Fast electronic pitch drop**: `2.6 * f0` down to `1.0 * f0` over
///   `36 ms` (`render_pitch_drop_fundamental`, `damping = 7.2 s^-1`, `0.62 *
///   velocity`), lightly warmed with `WaveshaperKind::Tanh` (`drive = 1.4`,
///   `mix = 0.22`).
/// - **Sharp analog snap**: `2.4 kHz` [`noise_band`] (`damping = 140 s^-1`,
///   `seed = 1119`) + tight [`impulse_atom`] click (`sigma = 180 µs`).
pub fn gm_119_synth_drum(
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

    let sweep = render_pitch_drop_fundamental(
        2.6 * frequency_hz,
        frequency_hz,
        0.036,
        7.2,
        0.62 * velocity,
        frames,
        sample_rate,
    )?;
    let warm_body = waveshaper(
        &sweep,
        WaveshaperSpec {
            kind: WaveshaperKind::Tanh,
            drive: 1.4,
            mix: 0.22,
        },
    )
    .map_err(|_| GmPresetError::DspFailure)?;

    let snap_noise = noise_band(NoiseBandSpec {
        center_frequency_hz: 2_400.0_f64.min(nyquist * 0.75),
        q: 1.3,
        damping_rate_per_second: 140.0,
        seed: 1_119,
        amplitude: sample_from_f64(0.24 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;

    let click = impulse_atom(ImpulseAtomSpec {
        center_seconds: 0.000_5,
        sigma_seconds: 0.000_18,
        amplitude: sample_from_f64(0.20 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;

    mix_mono(&[(warm_body, 1.0), (snap_noise, 1.0), (click, 1.0)])
}

/// GM Program 120: **Reverse Cymbal**.
///
/// # Meaning of `frequency_hz`
/// Subtly tunes the cymbal brightness center: higher `frequency_hz` lifts the
/// high-pass cutoff and metallic shimmer modes toward a smaller splash cymbal,
/// while lower `frequency_hz` leans toward a larger, darker crash cymbal.
///
/// # Target instrument characteristics
/// Tape-reversed metallic crash cymbal swelling exponentially from silence
/// right up to a sudden, crisp cut-off at the final sample of `frames`.
///
/// # Frame-count dependency note
/// Because a reverse cymbal must swell directly into its peak at the end of
/// the note, the envelope swell time constant intentionally spans the caller's
/// `frames` duration (growing monotonically toward the end of `frames` and
/// cutting off sharply at the final frame).
///
/// # Synthesis rationale
/// - **High-passed metallic noise** ([`white_noise`]): deterministic seeded
///   white noise (`seed = 1120`) scaled to unit range, passed through a
///   `2.2–4.2 kHz` [`biquad`] `HighPass` filter and a subtle `+4.5 dB @ 6.2
///   kHz` metallic air peak.
/// - **Subtle cymbal shimmer**: `3` faint high inharmonic bronze modes
///   (`6.5, 9.2, 13.7 * f0`) blended lightly (`18%`) underneath the hiss.
/// - **Reverse exponential swell envelope**: `u^2.2 * exp(-5.0 * (1 - u))`
///   where `u = n / (frames - 1)`, rising from `0.0` right to `1.0` at the
///   final frame so the cymbal cuts abruptly at peak without a tail fade.
pub fn gm_120_reverse_cymbal(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    let len = usize::try_from(frames.get()).map_err(|_| GmPresetError::Allocation)?;
    let nyquist = sample_rate.get() as f64 / 2.0;

    // Seeded broadband noise scaled from full Q4.28 range down to unit full-scale [-1, 1).
    let raw_white = white_noise(1_120, frames).map_err(|_| GmPresetError::DspFailure)?;
    let mut unit_noise = Vec::with_capacity(len);
    for &s in raw_white.channel(0).ok_or(GmPresetError::Allocation)? {
        unit_noise.push(Sample::from_raw(s.raw() >> 3));
    }
    let unit_buf =
        AudioBuffer::from_channels(vec![unit_noise]).map_err(|_| GmPresetError::Allocation)?;

    let hp_hz = (1_800.0 + 2.5 * frequency_hz).clamp(2_200.0, (nyquist * 0.72).min(4_200.0));
    let hp_noise = apply_biquad(
        &unit_buf,
        BiquadKind::HighPass,
        hp_hz,
        core::f64::consts::FRAC_1_SQRT_2,
        0.0,
        sample_rate,
    )?;
    let cymbal_noise = apply_biquad(
        &hp_noise,
        BiquadKind::Peaking,
        6_200.0,
        1.3,
        4.5,
        sample_rate,
    )?;

    // Subtle metallic bronze modes beneath the shimmering hiss.
    let mut shimmer_layers = vec![(cymbal_noise, 0.72 * velocity)];
    for &(ratio, amp) in &[(6.5, 0.06), (9.2, 0.05), (13.7, 0.04)] {
        let hz = (ratio * frequency_hz).clamp(1_600.0, nyquist * 0.90);
        if hz < nyquist {
            let mode = damped_sine(DampedSineSpec {
                frequency_hz: hz,
                damping_rate_per_second: 0.0,
                amplitude: sample_from_f64(amp * velocity)?,
                phase_cycles: 0.0,
                frames,
                sample_rate,
            })
            .map_err(|_| GmPresetError::DspFailure)?;
            shimmer_layers.push((mode, 1.0));
        }
    }
    let raw_cymbal = mix_mono(&shimmer_layers)?;

    // Reverse swell rising monotonically toward the final frame and cutting sharply.
    let denom = len.saturating_sub(1).max(1) as f64;
    let mut env_values = Vec::with_capacity(len);
    for n in 0..len {
        let u = n as f64 / denom;
        let swell = if len == 1 {
            1.0
        } else {
            u.powf(2.2) * (-5.0 * (1.0 - u)).exp()
        };
        env_values.push(swell);
    }
    let env = ControlSignal::samples(FramePosition::new(0), env_values)
        .map_err(|_| GmPresetError::DspFailure)?;

    control_gain(&raw_cymbal, FramePosition::new(0), &env).map_err(|_| GmPresetError::DspFailure)
}

#[cfg(test)]
mod tests {
    use super::super::test_helpers::{rms_slice, sample_rate};
    use super::*;

    #[test]
    fn all_percussive_presets_are_bit_deterministic() {
        let rate = sample_rate();
        let frames = FrameCount::new(16_384);
        let f0 = 220.0;
        type GmPresetFn =
            fn(f64, f64, FrameCount, SampleRate) -> Result<AudioBuffer, GmPresetError>;
        let fns: [GmPresetFn; 8] = [
            gm_113_tinkle_bell,
            gm_114_agogo,
            gm_115_steel_drums,
            gm_116_woodblock,
            gm_117_taiko_drum,
            gm_118_melodic_tom,
            gm_119_synth_drum,
            gm_120_reverse_cymbal,
        ];

        for (idx, preset_fn) in fns.into_iter().enumerate() {
            let a = preset_fn(f0, 0.8, frames, rate).unwrap();
            let b = preset_fn(f0, 0.8, frames, rate).unwrap();
            assert_eq!(
                a, b,
                "Percussive preset index {idx} must be bit-deterministic"
            );
        }
    }

    #[test]
    fn woodblock_decays_almost_completely_before_150ms() {
        let rate = sample_rate();
        let fs = rate.get() as f64;
        let frames = FrameCount::new(24_000); // 0.5 s
        let woodblock = gm_116_woodblock(261.625_565_300_598_6, 0.8, frames, rate).unwrap();
        let ch = woodblock.channel(0).unwrap();

        let split = (0.15 * fs).round() as usize;
        let total_energy: f64 = ch
            .iter()
            .map(|s| {
                let v = s.to_f64();
                v * v
            })
            .sum();
        let tail_energy: f64 = ch[split..]
            .iter()
            .map(|s| {
                let v = s.to_f64();
                v * v
            })
            .sum();

        assert!(total_energy > 0.0);
        let tail_fraction = tail_energy / total_energy;
        assert!(
            tail_fraction < 0.01,
            "expected Woodblock energy after 0.15 s ({tail_fraction:.6}) < 1% of total"
        );
    }

    #[test]
    fn reverse_cymbal_rms_swells_strongly_toward_the_end() {
        let rate = sample_rate();
        let frames = FrameCount::new(38_400); // 0.8 s
        let cymbal = gm_120_reverse_cymbal(261.625_565_300_598_6, 0.8, frames, rate).unwrap();
        let ch = cymbal.channel(0).unwrap();
        let quarter = ch.len() / 4;

        let q1_rms = rms_slice(&ch[..quarter]);
        let q4_rms = rms_slice(&ch[3 * quarter..]);

        assert!(
            q4_rms > q1_rms * 10.0,
            "expected Reverse Cymbal final 1/4 RMS ({q4_rms:.6}) >> first 1/4 RMS ({q1_rms:.6})"
        );
    }

    #[test]
    fn taiko_drum_exhibits_downward_pitch_drop_from_attack_to_sustain() {
        let rate = sample_rate();
        let fs = rate.get() as f64;
        let frames = FrameCount::new(24_000); // 0.5 s
        let f0 = 110.0; // A2 taiko pitch

        let taiko = gm_117_taiko_drum(f0, 0.8, frames, rate).unwrap();
        // Low-pass below 1.65 * f0 to isolate the pitch-dropping fundamental cleanly.
        let fund = apply_biquad(
            &taiko,
            BiquadKind::LowPass,
            1.65 * f0,
            core::f64::consts::FRAC_1_SQRT_2,
            0.0,
            rate,
        )
        .unwrap();
        let ch = fund.channel(0).unwrap();

        let mean_crossing_hz = |start_sec: f64, end_sec: f64| -> f64 {
            let lo = (start_sec * fs) as usize;
            let hi = (end_sec * fs) as usize;
            let mut crossings = Vec::new();
            for i in lo..hi.saturating_sub(1) {
                let a = ch[i].to_f64();
                let b = ch[i + 1].to_f64();
                if a <= 0.0 && b > 0.0 {
                    let frac = -a / (b - a);
                    crossings.push((i as f64 + frac) / fs);
                }
            }
            assert!(
                crossings.len() >= 3,
                "expected sufficient cycles in [{start_sec}, {end_sec}]"
            );
            let avg_period = (crossings.last().unwrap() - crossings.first().unwrap())
                / (crossings.len() - 1) as f64;
            1.0 / avg_period
        };

        let attack_hz = mean_crossing_hz(0.010, 0.055);
        let sustain_hz = mean_crossing_hz(0.130, 0.280);

        assert!(
            attack_hz > sustain_hz * 1.15 && (sustain_hz - f0).abs() < 6.0,
            "expected Taiko Drum attack pitch ({attack_hz:.1} Hz) > sustain pitch ({sustain_hz:.1} Hz ≈ {f0:.1} Hz)"
        );
    }

    #[test]
    fn agogo_exhibits_second_strike_onset_after_80ms() {
        let rate = sample_rate();
        let fs = rate.get() as f64;
        let frames = FrameCount::new(19_200); // 0.4 s
        let agogo = gm_114_agogo(440.0, 0.8, frames, rate).unwrap();
        let ch = agogo.channel(0).unwrap();

        let window_rms = |start_sec: f64, end_sec: f64| -> f64 {
            let lo = (start_sec * fs).round() as usize;
            let hi = (end_sec * fs).round() as usize;
            rms_slice(&ch[lo..hi])
        };

        let pre_second_rms = window_rms(0.065, 0.098);
        let second_onset_rms = window_rms(0.105, 0.145);

        assert!(
            second_onset_rms > pre_second_rms * 2.0,
            "expected Agogo second strike onset >= 0.08 s ({second_onset_rms:.5}) > preceding decay ({pre_second_rms:.5})"
        );
    }
}
