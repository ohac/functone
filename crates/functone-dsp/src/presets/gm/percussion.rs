//! General MIDI Level 1 Drum Kit (Channel 10) presets (Notes 35–81).
//!
//! Unlike melodic GM programs (`1–128`), GM percussion voices are assigned to
//! fixed MIDI drum-map note numbers and therefore accept `(velocity, frames,
//! sample_rate)` without a `frequency_hz` argument. Each note documents its
//! physical reference pitch, membrane modes, and resonant center frequencies.
//!
//! All noise layers and micro-timing bursts use explicit deterministic seeds so
//! identical arguments always produce bit-identical [`AudioBuffer`] outputs.

use super::{
    GmPresetError, attack_sustain_release_envelope, exp_attack_decay_envelope, mix_mono,
    modal_bar_strike, sample_from_f64, silence_if_empty_or_zero,
};
use crate::{
    BiquadKind, BiquadSpec, ChirpletSpec, ControlSignal, DampedSineSpec, DistortionSpec,
    ImpulseAtomSpec, ModalPlateSpec, NoiseBandSpec, ResonatorBankSpec, ResonatorMode,
    WaveshaperKind, WaveshaperSpec, biquad, chirplet, control_gain, damped_sine, distortion,
    impulse_atom, mix, modal_plate, noise_band, resonator_bank, waveshaper, white_noise,
};
use functone_core::{AudioBuffer, FrameCount, FramePosition, PositionedAudio, Sample, SampleRate};

/// Validates drum note velocity (`finite` and within `[0.0, 1.0]`).
pub(super) fn validate_percussion(velocity: f64) -> Result<(), GmPresetError> {
    if !velocity.is_finite() || !(0.0..=1.0).contains(&velocity) {
        return Err(GmPresetError::InvalidVelocity);
    }
    Ok(())
}

/// Converts deterministic [`white_noise`] from full signed Q4.28 `[-8, 8)` into
/// nominal unit full-scale `[-1, 1)` matching [`noise_band`].
fn seeded_unit_white_noise(seed: u64, frames: FrameCount) -> Result<AudioBuffer, GmPresetError> {
    let raw = white_noise(seed, frames).map_err(|_| GmPresetError::DspFailure)?;
    let len = raw.frame_count();
    let mut unit = Vec::with_capacity(len);
    for &s in raw.channel(0).ok_or(GmPresetError::Allocation)? {
        unit.push(Sample::from_raw(s.raw() >> 3));
    }
    AudioBuffer::from_channels(vec![unit]).map_err(|_| GmPresetError::Allocation)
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

/// Generates a phase-continuous downward pitch-drop sine fundamental from
/// `start_hz` to `end_hz` over `drop_seconds`, spliced cleanly into a
/// [`damped_sine`] tail at `end_hz`.
fn render_pitch_drop_body(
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

    let drop_sec = drop_frames as f64 / rate;
    let end_phase = (0.5 * (clamped_start + clamped_end) * drop_sec).rem_euclid(1.0);
    let tail_amp = amplitude * (-damping_rate_per_second * drop_sec).exp();
    let tail = damped_sine(DampedSineSpec {
        frequency_hz: clamped_end,
        damping_rate_per_second,
        amplitude: sample_from_f64(tail_amp)?,
        phase_cycles: end_phase,
        frames: FrameCount::new(total - drop_frames),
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

/// GM Drum Note 35: **Acoustic Bass Drum**.
///
/// # Reference pitch & acoustic target
/// Deep acoustic 22" wooden kick drum settling to a **`46 Hz` fundamental**
/// (`~F#1`) after a rapid **`122 Hz -> 46 Hz`** tension-relaxation sweep at
/// beater impact, accompanied by a soft felt beater transient (`~2.1 kHz`) and
/// low wooden shell air thump (`~160 Hz`).
///
/// # Synthesis rationale
/// - **Pitch-dropping membrane body**: [`chirplet`] sweeping `122 Hz -> 46 Hz`
///   over `65 ms` into a `46 Hz` [`damped_sine`] (`damping = 6.2 s^-1`, `0.68 *
///   velocity`).
/// - **Shell thump & felt beater click**: low `160 Hz` [`noise_band`] head
///   air (`damping = 48 s^-1`, `seed = 2035`) + band-passed `2.1 kHz`
///   [`impulse_atom`] felt beater knock (`sigma = 240 µs`).
pub fn gm_perc_035_acoustic_bass_drum(
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_percussion(velocity)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    let body = render_pitch_drop_body(
        122.0,
        46.0,
        0.065,
        6.2,
        0.68 * velocity,
        frames,
        sample_rate,
    )?;

    // Low wooden shell air thump.
    let shell_air = noise_band(NoiseBandSpec {
        center_frequency_hz: 160.0,
        q: 0.9,
        damping_rate_per_second: 48.0,
        seed: 2_035,
        amplitude: sample_from_f64(0.18 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;

    // Soft felt beater click.
    let click_raw = impulse_atom(ImpulseAtomSpec {
        center_seconds: 0.000_8,
        sigma_seconds: 0.000_24,
        amplitude: sample_from_f64(0.24 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;
    let click = apply_biquad(
        &click_raw,
        BiquadKind::BandPass,
        2_100.0,
        1.2,
        0.0,
        sample_rate,
    )?;

    mix_mono(&[(body, 1.0), (shell_air, 1.0), (click, 1.0)])
}

/// GM Drum Note 36: **Bass Drum 1** (tighter studio/electronic kick).
///
/// # Reference pitch & acoustic target
/// Tighter, punchier kick settling to **`52 Hz`**, dropping faster (`165 Hz ->
/// 52 Hz` in `34 ms`) with shorter shell damping than
/// [`gm_perc_035_acoustic_bass_drum`], mild analog warmth, and a crisper
/// wood/plastic beater snap (`~3.0 kHz`).
///
/// # Synthesis rationale
/// Uses a brisk `34 ms` `165 Hz -> 52 Hz` pitch drop (`damping = 9.5 s^-1`),
/// subtle [`waveshaper`] `Tanh` saturation (`drive = 1.35`, `mix = 0.20`), and
/// a crisp `3.0 kHz` beater click (`sigma = 140 µs`, `seed = 2036` low punch).
pub fn gm_perc_036_bass_drum_1(
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_percussion(velocity)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    let raw_body = render_pitch_drop_body(
        165.0,
        52.0,
        0.034,
        9.5,
        0.72 * velocity,
        frames,
        sample_rate,
    )?;
    let body = waveshaper(
        &raw_body,
        WaveshaperSpec {
            kind: WaveshaperKind::Tanh,
            drive: 1.35,
            mix: 0.20,
        },
    )
    .map_err(|_| GmPresetError::DspFailure)?;

    let click_raw = impulse_atom(ImpulseAtomSpec {
        center_seconds: 0.000_5,
        sigma_seconds: 0.000_14,
        amplitude: sample_from_f64(0.32 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;
    let click = apply_biquad(
        &click_raw,
        BiquadKind::BandPass,
        3_000.0,
        1.4,
        0.0,
        sample_rate,
    )?;

    let punch = noise_band(NoiseBandSpec {
        center_frequency_hz: 190.0,
        q: 1.1,
        damping_rate_per_second: 75.0,
        seed: 2_036,
        amplitude: sample_from_f64(0.14 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;

    mix_mono(&[(body, 1.0), (click, 1.0), (punch, 1.0)])
}

/// GM Drum Note 37: **Side Stick** (cross-stick rim click).
///
/// # Reference pitch & acoustic target
/// Sharp, ultra-dry wooden drumstick-on-rim knock centered at **`1550 Hz`**
/// (narrow band wood/rim resonance around `~1.5 kHz`) with a rapid `85 s^-1`
/// decay.
///
/// # Synthesis rationale
/// Excites a tight [`resonator_bank`] (`1550 Hz` primary rim mode `damping =
/// 85 s^-1` + faint `2380 Hz` overtone `140 s^-1`) with a sharp `1.5 kHz`
/// band-passed [`impulse_atom`] (`sigma = 130 µs`) and brief wood tap
/// [`noise_band`] (`1900 Hz`, `damping = 160 s^-1`, `seed = 2037`).
pub fn gm_perc_037_side_stick(
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_percussion(velocity)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    let click_raw = impulse_atom(ImpulseAtomSpec {
        center_seconds: 0.000_5,
        sigma_seconds: 0.000_13,
        amplitude: sample_from_f64(0.92 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;
    let click_bp = apply_biquad(
        &click_raw,
        BiquadKind::BandPass,
        1_550.0,
        1.6,
        0.0,
        sample_rate,
    )?;

    let nyquist = sample_rate.get() as f64 / 2.0;
    let modes: Vec<ResonatorMode> = [(1_550.0, 85.0, 0.85), (2_380.0, 140.0, 0.28)]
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
    let rim = resonator_bank(&click_bp, &ResonatorBankSpec { modes, sample_rate })
        .map_err(|_| GmPresetError::DspFailure)?;

    let wood_tap = noise_band(NoiseBandSpec {
        center_frequency_hz: 1_900.0_f64.min(nyquist * 0.72),
        q: 2.0,
        damping_rate_per_second: 160.0,
        seed: 2_037,
        amplitude: sample_from_f64(0.20 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;

    mix_mono(&[(rim, 1.0), (wood_tap, 1.0)])
}

/// GM Drum Note 38: **Acoustic Snare**.
///
/// # Reference pitch & acoustic target
/// Two-headed acoustic 14"x5.5" snare drum: short resonant shell body tone
/// centered at **`182 Hz`** (with quick `225 -> 182 Hz` head impact settle and
/// `335 Hz` upper mode) paired with crisp high-passed snare-wire rattle
/// decaying over ~`0.10 s`.
///
/// # Synthesis rationale
/// - **Shell tone**: `18 ms` `225 Hz -> 182 Hz` settle into `182 Hz`
///   [`damped_sine`] (`damping = 18.0 s^-1`, `0.36 * velocity`) + upper `335 Hz`
///   head mode (`28.0 s^-1`, `0.16 * velocity`).
/// - **Snappy wire noise**: deterministic seeded [`white_noise`] (`seed =
///   2038`), `1.7 kHz` [`biquad`] `HighPass` + `+4.5 dB` wire buzz at `4.2 kHz`,
///   shaped by `exp_attack_decay_envelope` (`1 ms` attack, `22.0 s^-1` decay ->
///   `-20 dB ≈ 105 ms`).
pub fn gm_perc_038_acoustic_snare(
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_percussion(velocity)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    let shell_fund = render_pitch_drop_body(
        225.0,
        182.0,
        0.018,
        18.0,
        0.36 * velocity,
        frames,
        sample_rate,
    )?;
    let shell_overtone = damped_sine(DampedSineSpec {
        frequency_hz: 335.0,
        damping_rate_per_second: 28.0,
        amplitude: sample_from_f64(0.16 * velocity)?,
        phase_cycles: 0.0,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;

    // High-passed snappy wire rattle (~0.10 s crisp sizzle).
    let white = seeded_unit_white_noise(2_038, frames)?;
    let hp_noise = apply_biquad(
        &white,
        BiquadKind::HighPass,
        1_700.0,
        core::f64::consts::FRAC_1_SQRT_2,
        0.0,
        sample_rate,
    )?;
    let wire_eq = apply_biquad(
        &hp_noise,
        BiquadKind::Peaking,
        4_200.0,
        1.3,
        4.5,
        sample_rate,
    )?;
    let rattle_env = exp_attack_decay_envelope(frames, sample_rate, 0.001, 22.0)?;
    let wires = control_gain(&wire_eq, FramePosition::new(0), &rattle_env)
        .map_err(|_| GmPresetError::DspFailure)?;

    let stick_snap = impulse_atom(ImpulseAtomSpec {
        center_seconds: 0.000_5,
        sigma_seconds: 0.000_16,
        amplitude: sample_from_f64(0.18 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;

    mix_mono(&[
        (shell_fund, 1.0),
        (shell_overtone, 1.0),
        (wires, 0.62 * velocity),
        (stick_snap, 1.0),
    ])
}

/// GM Drum Note 39: **Hand Clap**.
///
/// # Reference frequency & acoustic target
/// Single rhythmic ensemble hand clap (`~1.25 kHz` palm-cupping formant): a
/// rapid cluster of **4 slightly staggered micro-bursts** (`0, 10, 21, 33 ms`)
/// followed by a short decaying clap tail—like a tight single-hit counterpart to
/// [`crate::presets::gm::gm_127_applause`].
///
/// # Synthesis rationale
/// Places `4` short band-passed [`noise_band`] bursts (`1.15–1.50 kHz`,
/// `Q = 1.6`, very fast `210 s^-1` burst decay so individual micro-slaps resolve
/// cleanly before the next strike) at `0, 10, 21, 33 ms`, plus a smoother
/// reverberant clap tail (`1.25 kHz`, `Q = 1.1`, `damping = 24 s^-1`) starting
/// on the final slap (`33 ms`).
pub fn gm_perc_039_hand_clap(
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_percussion(velocity)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    let rate = sample_rate.get() as f64;
    let total = frames.get();
    let mut events = Vec::with_capacity(5);

    // 4 micro-staggered hand slaps (offset_sec, center_hz, seed, amp_scale).
    const SLAPS: [(f64, f64, u64, f64); 4] = [
        (0.000, 1_180.0, 2_039, 0.72),
        (0.010, 1_320.0, 3_039, 0.78),
        (0.021, 1_450.0, 4_039, 0.86),
        (0.033, 1_240.0, 5_039, 0.92),
    ];

    for (offset_sec, center_hz, seed, amp_scale) in SLAPS {
        let start = (offset_sec * rate).round() as u64;
        if start >= total {
            continue;
        }
        let burst_frames = ((0.018 * rate).round().max(16.0) as u64).min(total - start);
        let raw = noise_band(NoiseBandSpec {
            center_frequency_hz: center_hz,
            q: 1.6,
            damping_rate_per_second: 210.0,
            seed,
            amplitude: sample_from_f64(0.62 * amp_scale * velocity)?,
            frames: FrameCount::new(burst_frames),
            sample_rate,
        })
        .map_err(|_| GmPresetError::DspFailure)?;
        let env = attack_sustain_release_envelope(
            FrameCount::new(burst_frames),
            sample_rate,
            0.000_5,
            1.0,
            0.002,
        )?;
        let burst = control_gain(&raw, FramePosition::new(0), &env)
            .map_err(|_| GmPresetError::DspFailure)?;
        events.push((start as i64, burst, 1.0));
    }

    // Decaying hand-clap room tail trailing off from the final micro-slap (33 ms).
    let tail_start = (0.033 * rate).round() as u64;
    if tail_start < total {
        let tail_frames = total - tail_start;
        let tail_raw = noise_band(NoiseBandSpec {
            center_frequency_hz: 1_260.0,
            q: 1.1,
            damping_rate_per_second: 24.0,
            seed: 6_039,
            amplitude: sample_from_f64(0.32 * velocity)?,
            frames: FrameCount::new(tail_frames),
            sample_rate,
        })
        .map_err(|_| GmPresetError::DspFailure)?;
        let tail_env = attack_sustain_release_envelope(
            FrameCount::new(tail_frames),
            sample_rate,
            0.004,
            1.0,
            0.012,
        )?;
        let tail = control_gain(&tail_raw, FramePosition::new(0), &tail_env)
            .map_err(|_| GmPresetError::DspFailure)?;
        events.push((tail_start as i64, tail, 1.0));
    }

    mix_positioned_to_len(&events, frames)
}

/// GM Drum Note 40: **Electric Snare**.
///
/// # Reference pitch & acoustic target
/// Punchy electronic / 80s gated-style snare drum settling at **`195 Hz`** with
/// stronger tuned dual-oscillator body resonance (`195 Hz` + `325 Hz` warmed by
/// mild saturation) and a shorter, tighter white-noise snap than
/// [`gm_perc_038_acoustic_snare`].
///
/// # Synthesis rationale
/// - **Prominent electronic tone**: `22 ms` `275 Hz -> 195 Hz` pitch drop
///   (`damping = 13.5 s^-1`, `0.56 * velocity`) + `325 Hz` overtone (`20 s^-1`),
///   lightly saturated via `WaveshaperKind::Tanh` (`drive = 1.45`, `mix =
///   0.22`).
/// - **Short tight noise snap**: `2.2 kHz` high-passed deterministic
///   [`white_noise`] (`seed = 2040`) shaped by a fast `38.0 s^-1` exponential
///   decay envelope.
pub fn gm_perc_040_electric_snare(
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_percussion(velocity)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    let body_raw = render_pitch_drop_body(
        275.0,
        195.0,
        0.022,
        13.5,
        0.56 * velocity,
        frames,
        sample_rate,
    )?;
    let overtone = damped_sine(DampedSineSpec {
        frequency_hz: 325.0,
        damping_rate_per_second: 20.0,
        amplitude: sample_from_f64(0.24 * velocity)?,
        phase_cycles: 0.0,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;
    let tone_sum = mix_mono(&[(body_raw, 1.0), (overtone, 1.0)])?;
    let tone = waveshaper(
        &tone_sum,
        WaveshaperSpec {
            kind: WaveshaperKind::Tanh,
            drive: 1.45,
            mix: 0.22,
        },
    )
    .map_err(|_| GmPresetError::DspFailure)?;

    let white = seeded_unit_white_noise(2_040, frames)?;
    let hp_snap = apply_biquad(
        &white,
        BiquadKind::HighPass,
        2_200.0,
        core::f64::consts::FRAC_1_SQRT_2,
        0.0,
        sample_rate,
    )?;
    let snap_env = exp_attack_decay_envelope(frames, sample_rate, 0.000_5, 38.0)?;
    let snap = control_gain(&hp_snap, FramePosition::new(0), &snap_env)
        .map_err(|_| GmPresetError::DspFailure)?;

    mix_mono(&[(tone, 1.0), (snap, 0.42 * velocity)])
}

#[derive(Clone, Copy)]
struct TomSpec {
    start_hz: f64,
    end_hz: f64,
    drop_seconds: f64,
    body_damping: f64,
    mode_2_hz: f64,
    mode_2_damping: f64,
    mode_3_hz: f64,
    mode_3_damping: f64,
    stick_center_hz: f64,
    stick_seed: u64,
}

fn render_tom_drum(
    spec: TomSpec,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    let nyquist = sample_rate.get() as f64 / 2.0;
    let body = render_pitch_drop_body(
        spec.start_hz,
        spec.end_hz,
        spec.drop_seconds,
        spec.body_damping,
        0.62 * velocity,
        frames,
        sample_rate,
    )?;

    let mut layers = vec![(body, 1.0)];
    for (hz, damping, amp) in [
        (spec.mode_2_hz, spec.mode_2_damping, 0.18),
        (spec.mode_3_hz, spec.mode_3_damping, 0.10),
    ] {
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

    let stick = noise_band(NoiseBandSpec {
        center_frequency_hz: spec.stick_center_hz.min(nyquist * 0.72),
        q: 1.2,
        damping_rate_per_second: 80.0,
        seed: spec.stick_seed,
        amplitude: sample_from_f64(0.14 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;
    layers.push((stick, 1.0));

    mix_mono(&layers)
}

/// GM Drum Note 41: **Low Floor Tom**.
///
/// # Reference pitch & acoustic target
/// Deep 16"x16" floor tom settling to **`110 Hz` (`A2`)**—clearly higher than
/// [`gm_perc_035_acoustic_bass_drum`] (`46 Hz`)—following a `60 ms` downward
/// head-tension drop (`158 Hz -> 110 Hz`), supported by sparse circular-membrane
/// modes (`174 Hz`, `235 Hz`) with medium decay.
///
/// # Synthesis rationale
/// - **Pitch-dropping membrane fundamental**: `158 Hz -> 110 Hz` over `60 ms`
///   into `110 Hz` [`damped_sine`] (`damping = 5.4 s^-1`, `0.62 * velocity`).
/// - **Sparse membrane modes & stick attack**: `174 Hz` (`11 s^-1`) and
///   `235 Hz` (`17 s^-1`) [`damped_sine`] modes plus a soft felt-stick
///   `420 Hz` [`noise_band`] (`damping = 80 s^-1`, `seed = 2041`).
pub fn gm_perc_041_low_floor_tom(
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_percussion(velocity)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    render_tom_drum(
        TomSpec {
            start_hz: 158.0,
            end_hz: 110.0,
            drop_seconds: 0.060,
            body_damping: 5.4,
            mode_2_hz: 174.0,
            mode_2_damping: 11.0,
            mode_3_hz: 235.0,
            mode_3_damping: 17.0,
            stick_center_hz: 420.0,
            stick_seed: 2_041,
        },
        velocity,
        frames,
        sample_rate,
    )
}

/// GM Drum Note 42: **Closed Hi-Hat**.
///
/// # Reference frequency & acoustic target
/// Crisp, tightly damped bronze pedal-closed hi-hat chick (`~30 ms`): bright
/// high-passed sizzle centered above **`7.8 kHz`** paired with thin high
/// inharmonic bronze partials (`~2.5–6.6 kHz`) that vanish almost completely
/// well inside `0.10 s`.
///
/// # Synthesis rationale
/// Passes deterministic [`white_noise`] (`seed = 2042`) through a `7.8 kHz`
/// [`biquad`] `HighPass` filter and `+3.5 dB @ 10 kHz` shimmer peak, shaped by
/// a very steep `78.0 s^-1` exponential decay (`T20 ≈ 30 ms`, `< 0.1%` energy
/// past `100 ms`), layered lightly with `4` rapid-decay inharmonic metal
/// partials (`2496, 3672, 5002, 6624 Hz`, `damping = 76..98 s^-1`).
pub fn gm_perc_042_closed_hi_hat(
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_percussion(velocity)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    let nyquist = sample_rate.get() as f64 / 2.0;

    let white = seeded_unit_white_noise(2_042, frames)?;
    let hp = apply_biquad(
        &white,
        BiquadKind::HighPass,
        7_800.0_f64.min(nyquist * 0.72),
        core::f64::consts::FRAC_1_SQRT_2,
        0.0,
        sample_rate,
    )?;
    let shimmer_eq = apply_biquad(
        &hp,
        BiquadKind::Peaking,
        10_000.0_f64.min(nyquist * 0.76),
        1.2,
        3.5,
        sample_rate,
    )?;
    let hat_env = exp_attack_decay_envelope(frames, sample_rate, 0.000_5, 78.0)?;
    let sizzle = control_gain(&shimmer_eq, FramePosition::new(0), &hat_env)
        .map_err(|_| GmPresetError::DspFailure)?;

    let mut layers = vec![(sizzle, 0.76 * velocity)];
    // Thin high metallic bronze partials decaying along with the chick.
    const METAL_PARTIALS: [(f64, f64, f64); 4] = [
        (2_496.0, 76.0, 0.075),
        (3_672.0, 82.0, 0.065),
        (5_002.0, 90.0, 0.055),
        (6_624.0, 98.0, 0.045),
    ];
    for (hz, damping, amp) in METAL_PARTIALS {
        if hz < nyquist * 0.92 {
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

    mix_mono(&layers)
}

/// GM Drum Note 43: **High Floor Tom**.
///
/// # Reference pitch & acoustic target
/// 14"x14" floor tom tuned cleanly above [`gm_perc_041_low_floor_tom`] (`110 Hz`),
/// settling to **`130 Hz` (`C3`)** after a `55 ms` `185 Hz -> 130 Hz` impact
/// pitch drop with medium decay (`5.8 s^-1`).
pub fn gm_perc_043_high_floor_tom(
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_percussion(velocity)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    render_tom_drum(
        TomSpec {
            start_hz: 185.0,
            end_hz: 130.0,
            drop_seconds: 0.055,
            body_damping: 5.8,
            mode_2_hz: 205.0,
            mode_2_damping: 12.0,
            mode_3_hz: 278.0,
            mode_3_damping: 18.0,
            stick_center_hz: 490.0,
            stick_seed: 2_043,
        },
        velocity,
        frames,
        sample_rate,
    )
}

/// GM Drum Note 44: **Pedal Hi-Hat**.
///
/// # Reference frequency & acoustic target
/// Foot-pedal hi-hat "chick": shorter, darker, and more metallic-click focused
/// than [`gm_perc_042_closed_hi_hat`] (`5.2 kHz` center with `6.5 kHz` low-pass
/// ceiling and steep `125.0 s^-1` exponential decay).
///
/// # Synthesis rationale
/// Combines a tightly damped deterministic [`white_noise`] chick (`seed = 2044`,
/// `4.4 kHz` high-pass + `6.8 kHz` low-pass, `125 s^-1`), `3` crisp rapid-decay
/// metal clash partials (`1950, 2980, 4120 Hz`, `125 s^-1`), and a tiny pedal
/// contact [`impulse_atom`] click (`sigma = 80 µs`).
pub fn gm_perc_044_pedal_hi_hat(
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_percussion(velocity)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    let nyquist = sample_rate.get() as f64 / 2.0;

    let white = seeded_unit_white_noise(2_044, frames)?;
    let hp = apply_biquad(
        &white,
        BiquadKind::HighPass,
        4_400.0_f64.min(nyquist * 0.65),
        core::f64::consts::FRAC_1_SQRT_2,
        0.0,
        sample_rate,
    )?;
    // Darker cymbal-edge rolloff than Closed Hi-Hat (42).
    let dark_chick = apply_biquad(
        &hp,
        BiquadKind::LowPass,
        6_800.0_f64.min(nyquist * 0.72),
        core::f64::consts::FRAC_1_SQRT_2,
        0.0,
        sample_rate,
    )?;
    let chick_env = exp_attack_decay_envelope(frames, sample_rate, 0.000_4, 125.0)?;
    let chick_noise = control_gain(&dark_chick, FramePosition::new(0), &chick_env)
        .map_err(|_| GmPresetError::DspFailure)?;

    let mut layers = vec![(chick_noise, 0.68 * velocity)];
    for (hz, damping, amp) in [
        (1_950.0, 120.0, 0.14),
        (2_980.0, 130.0, 0.12),
        (4_120.0, 140.0, 0.10),
    ] {
        if hz < nyquist * 0.90 {
            let metal = damped_sine(DampedSineSpec {
                frequency_hz: hz,
                damping_rate_per_second: damping,
                amplitude: sample_from_f64(amp * velocity)?,
                phase_cycles: 0.0,
                frames,
                sample_rate,
            })
            .map_err(|_| GmPresetError::DspFailure)?;
            layers.push((metal, 1.0));
        }
    }

    let click_raw = impulse_atom(ImpulseAtomSpec {
        center_seconds: 0.000_4,
        sigma_seconds: 0.000_08,
        amplitude: sample_from_f64(0.18 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;
    let click = apply_biquad(
        &click_raw,
        BiquadKind::BandPass,
        3_200.0,
        1.5,
        0.0,
        sample_rate,
    )?;
    layers.push((click, 1.0));

    mix_mono(&layers)
}

/// GM Drum Note 45: **Low Tom**.
///
/// # Reference pitch & acoustic target
/// 13" rack tom tuned cleanly above [`gm_perc_043_high_floor_tom`] (`130 Hz`),
/// settling to **`155 Hz` (`D#3`)** after a `50 ms` `218 Hz -> 155 Hz` pitch
/// drop with sparse drumhead modes (`245 Hz`, `332 Hz`).
pub fn gm_perc_045_low_tom(
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_percussion(velocity)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    render_tom_drum(
        TomSpec {
            start_hz: 218.0,
            end_hz: 155.0,
            drop_seconds: 0.050,
            body_damping: 6.4,
            mode_2_hz: 245.0,
            mode_2_damping: 13.0,
            mode_3_hz: 332.0,
            mode_3_damping: 19.0,
            stick_center_hz: 580.0,
            stick_seed: 2_045,
        },
        velocity,
        frames,
        sample_rate,
    )
}

/// GM Drum Note 46: **Open Hi-Hat**.
///
/// # Reference frequency & acoustic target
/// Un-damped open bronze hi-hat ringing cleanly for **`0.5–1.0 s`**: bright
/// `7.4 kHz` high-passed sizzle (`+4.0 dB @ 9.6 kHz`) paired with shimmering
/// inharmonic bronze partials (`2496–8340 Hz`) decaying gently at `3.2–5.2
/// s^-1` (much slower than [`gm_perc_042_closed_hi_hat`]'s `78 s^-1`).
pub fn gm_perc_046_open_hi_hat(
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_percussion(velocity)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    let nyquist = sample_rate.get() as f64 / 2.0;

    let white = seeded_unit_white_noise(2_046, frames)?;
    let hp = apply_biquad(
        &white,
        BiquadKind::HighPass,
        7_400.0_f64.min(nyquist * 0.72),
        core::f64::consts::FRAC_1_SQRT_2,
        0.0,
        sample_rate,
    )?;
    let shimmer_eq = apply_biquad(
        &hp,
        BiquadKind::Peaking,
        9_600.0_f64.min(nyquist * 0.76),
        1.2,
        4.0,
        sample_rate,
    )?;
    // Slow 3.2 s^-1 decay -> ~0.72 s T20 shimmering open hi-hat ring.
    let open_env = exp_attack_decay_envelope(frames, sample_rate, 0.002, 3.2)?;
    let sizzle = control_gain(&shimmer_eq, FramePosition::new(0), &open_env)
        .map_err(|_| GmPresetError::DspFailure)?;

    let mut layers = vec![(sizzle, 0.62 * velocity)];
    const METAL_PARTIALS: [(f64, f64, f64); 5] = [
        (2_496.0, 3.4, 0.085),
        (3_672.0, 3.8, 0.075),
        (5_002.0, 4.2, 0.065),
        (6_624.0, 4.7, 0.050),
        (8_340.0, 5.2, 0.040),
    ];
    for (hz, damping, amp) in METAL_PARTIALS {
        if hz < nyquist * 0.92 {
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

    let stick_ping = noise_band(NoiseBandSpec {
        center_frequency_hz: 6_200.0_f64.min(nyquist * 0.72),
        q: 1.5,
        damping_rate_per_second: 55.0,
        seed: 3_046,
        amplitude: sample_from_f64(0.16 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;
    layers.push((stick_ping, 1.0));

    mix_mono(&layers)
}

/// GM Drum Note 47: **Low-Mid Tom**.
///
/// # Reference pitch & acoustic target
/// 12" rack tom tuned cleanly above [`gm_perc_045_low_tom`] (`155 Hz`),
/// settling to **`185 Hz` (`F#3`)** after a `45 ms` `255 Hz -> 185 Hz` pitch
/// drop with sparse drumhead modes (`292 Hz`, `396 Hz`).
pub fn gm_perc_047_low_mid_tom(
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_percussion(velocity)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    render_tom_drum(
        TomSpec {
            start_hz: 255.0,
            end_hz: 185.0,
            drop_seconds: 0.045,
            body_damping: 7.0,
            mode_2_hz: 292.0,
            mode_2_damping: 14.0,
            mode_3_hz: 396.0,
            mode_3_damping: 20.0,
            stick_center_hz: 680.0,
            stick_seed: 2_047,
        },
        velocity,
        frames,
        sample_rate,
    )
}

/// GM Drum Note 48: **Hi-Mid Tom**.
///
/// # Reference pitch & acoustic target
/// 10" rack tom tuned cleanly above [`gm_perc_047_low_mid_tom`] (`185 Hz`),
/// settling to **`210 Hz` (`G#3`)** after a `42 ms` `288 Hz -> 210 Hz` pitch
/// drop with sparse drumhead modes (`332 Hz`, `449 Hz`).
pub fn gm_perc_048_hi_mid_tom(
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_percussion(velocity)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    render_tom_drum(
        TomSpec {
            start_hz: 288.0,
            end_hz: 210.0,
            drop_seconds: 0.042,
            body_damping: 7.5,
            mode_2_hz: 332.0,
            mode_2_damping: 15.0,
            mode_3_hz: 449.0,
            mode_3_damping: 22.0,
            stick_center_hz: 760.0,
            stick_seed: 2_048,
        },
        velocity,
        frames,
        sample_rate,
    )
}

#[derive(Clone, Copy)]
struct WashNoiseSpec {
    seed: u64,
    hp_hz: f64,
    lp_hz: Option<f64>,
    peak_hz: f64,
    peak_gain_db: f64,
    waveshaper_drive: Option<f64>,
    attack_sec: f64,
    damping: f64,
    amp: f64,
}

#[derive(Clone, Copy)]
struct StickTransientSpec {
    seed: u64,
    impulse_center_sec: f64,
    impulse_sigma_sec: f64,
    impulse_amp: f64,
    burst_hp_hz: f64,
    burst_damping: f64,
    burst_amp: f64,
    /// Optional bow-tip ping band `(center_hz, q, damping_per_sec, amp)`.
    ping_spec: Option<(f64, f64, f64, f64)>,
}

const RIDE_CYMBAL_BASE_HZ: f64 = 420.0;

#[derive(Clone, Copy)]
struct PlateIntermodSpec {
    /// Tanh input drive controlling intermodulation sidebands (`f_i ± f_j`).
    drive: f64,
    /// Post-shaping low-pass tone control in `[0.0, 1.0]` (`1 kHz..18 kHz`).
    tone: f64,
    /// Wet mix of the 4x-oversampled distortion path in `[0.0, 1.0]`.
    mix: f64,
    /// Fraction of the shaped wash fused into the nonlinear distortion stage
    /// before mixing (`0.0` = plate intermodulation only; `>0` fuses tone+noise).
    wash_couple: f64,
}

#[derive(Clone, Copy)]
struct ModalCymbalSpec {
    base_frequency_hz: f64,
    mode_count: usize,
    peak_frequency_hz: f64,
    low_cut_db: f64,
    cluster_width_hz: f64,
    decay_seconds: f64,
    damping: f64,
    low_damping: f64,
    hardness: f64,
    bloom: f64,
    bloom_seconds: f64,
    seed: u64,
    plate_amp: f64,
    wash: Option<WashNoiseSpec>,
    intermod: Option<PlateIntermodSpec>,
    /// Optional pitched cup partials `(ratio_to_base, damping_per_sec, amp)` anchored
    /// to `base_frequency_hz` for shared-plate bell articulations (e.g. Ride Bell).
    cup_modes: &'static [(f64, f64, f64)],
    stick: Option<StickTransientSpec>,
}

/// Renders the cymbal stick-strike transient independently of `ModalPlate` bloom:
/// a narrow broadband [`impulse_atom`] contact click plus a high-passed seeded
/// white-noise burst (`~30–80 ms` decay) and optional ride bow ping band.
fn render_stick_transient(
    spec: StickTransientSpec,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    let nyquist = sample_rate.get() as f64 / 2.0;
    let mut parts = Vec::new();

    if spec.impulse_amp > 0.0 {
        let click = impulse_atom(ImpulseAtomSpec {
            center_seconds: spec.impulse_center_sec,
            sigma_seconds: spec.impulse_sigma_sec,
            amplitude: sample_from_f64(spec.impulse_amp * velocity)?,
            frames,
            sample_rate,
        })
        .map_err(|_| GmPresetError::DspFailure)?;
        parts.push((click, 1.0));
    }

    if spec.burst_amp > 0.0 {
        let white = seeded_unit_white_noise(spec.seed, frames)?;
        let hp = apply_biquad(
            &white,
            BiquadKind::HighPass,
            spec.burst_hp_hz.min(nyquist * 0.78),
            core::f64::consts::FRAC_1_SQRT_2,
            0.0,
            sample_rate,
        )?;
        let env = exp_attack_decay_envelope(frames, sample_rate, 0.000_4, spec.burst_damping)?;
        let burst = control_gain(&hp, FramePosition::new(0), &env)
            .map_err(|_| GmPresetError::DspFailure)?;
        parts.push((burst, spec.burst_amp * velocity));
    }

    if let Some((hz, q, damping, amp)) = spec.ping_spec {
        if amp > 0.0 {
            let ping = noise_band(NoiseBandSpec {
                center_frequency_hz: hz.min(nyquist * 0.74),
                q,
                damping_rate_per_second: damping,
                seed: spec.seed ^ 0x517C_0001,
                amplitude: sample_from_f64(amp * velocity)?,
                frames,
                sample_rate,
            })
            .map_err(|_| GmPresetError::DspFailure)?;
            parts.push((ping, 1.0));
        }
    }

    if parts.is_empty() {
        let n = usize::try_from(frames.get()).map_err(|_| GmPresetError::DspFailure)?;
        return AudioBuffer::silence(1, n).map_err(|_| GmPresetError::DspFailure);
    }

    mix_mono(&parts)
}

fn render_modal_cymbal(
    spec: ModalCymbalSpec,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    let nyquist = sample_rate.get() as f64 / 2.0;

    // Synthesize plate (and wash) at unit velocity first so optional 4x-oversampled
    // nonlinear intermodulation operates identically across velocities and scales cleanly.
    let plate = modal_plate(ModalPlateSpec {
        base_frequency_hz: spec.base_frequency_hz.min(nyquist * 0.45),
        mode_count: spec.mode_count,
        peak_frequency_hz: spec.peak_frequency_hz.min(nyquist * 0.85),
        low_cut_db: spec.low_cut_db,
        cluster_width_hz: spec.cluster_width_hz,
        decay_seconds: spec.decay_seconds,
        damping: spec.damping,
        low_damping: spec.low_damping,
        hardness: spec.hardness,
        bloom: spec.bloom,
        bloom_seconds: spec.bloom_seconds,
        seed: spec.seed,
        amplitude: sample_from_f64(spec.plate_amp)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;

    let wash_unit = if let Some(wash_spec) = spec.wash {
        let white = seeded_unit_white_noise(wash_spec.seed, frames)?;
        let mut cur = apply_biquad(
            &white,
            BiquadKind::HighPass,
            wash_spec.hp_hz.min(nyquist * 0.72),
            core::f64::consts::FRAC_1_SQRT_2,
            0.0,
            sample_rate,
        )?;
        if let Some(lp_hz) = wash_spec.lp_hz {
            cur = apply_biquad(
                &cur,
                BiquadKind::LowPass,
                lp_hz.min(nyquist * 0.76),
                core::f64::consts::FRAC_1_SQRT_2,
                0.0,
                sample_rate,
            )?;
        }
        cur = apply_biquad(
            &cur,
            BiquadKind::Peaking,
            wash_spec.peak_hz.min(nyquist * 0.76),
            1.05,
            wash_spec.peak_gain_db,
            sample_rate,
        )?;
        if let Some(drive) = wash_spec.waveshaper_drive {
            cur = waveshaper(
                &cur,
                WaveshaperSpec {
                    kind: WaveshaperKind::Tanh,
                    drive,
                    mix: 0.85,
                },
            )
            .map_err(|_| GmPresetError::DspFailure)?;
        }
        let wash_env = exp_attack_decay_envelope(
            frames,
            sample_rate,
            wash_spec.attack_sec,
            wash_spec.damping,
        )?;
        let wash = control_gain(&cur, FramePosition::new(0), &wash_env)
            .map_err(|_| GmPresetError::DspFailure)?;
        Some((wash, wash_spec.amp))
    } else {
        None
    };

    let mut layers = Vec::with_capacity(4 + spec.cup_modes.len());
    if let Some(intermod) = spec.intermod {
        let wash_couple = if wash_unit.is_some() {
            intermod.wash_couple.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let nonlinear_input =
            if let (Some((wash, wash_amp)), true) = (&wash_unit, wash_couple > 0.0) {
                mix_mono(&[(plate, 1.0), (wash.clone(), *wash_amp * wash_couple)])?
            } else {
                plate
            };
        let fused = distortion(
            &nonlinear_input,
            DistortionSpec {
                kind: WaveshaperKind::Tanh,
                drive: intermod.drive,
                tone: intermod.tone,
                mix: intermod.mix,
                oversample_factor: 4,
                sample_rate,
            },
        )
        .map_err(|_| GmPresetError::DspFailure)?;
        layers.push((fused, velocity));

        if let Some((wash, wash_amp)) = wash_unit {
            let rem = (1.0 - wash_couple).max(0.0);
            if rem > 0.0 {
                layers.push((wash, wash_amp * rem * velocity));
            }
        }
    } else {
        layers.push((plate, velocity));
        if let Some((wash, wash_amp)) = wash_unit {
            layers.push((wash, wash_amp * velocity));
        }
    }

    for &(ratio, damping, amp) in spec.cup_modes {
        let hz = spec.base_frequency_hz * ratio;
        if hz > 0.0 && hz < nyquist * 0.92 {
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

    if let Some(stick_spec) = spec.stick {
        let stick = render_stick_transient(stick_spec, velocity, frames, sample_rate)?;
        layers.push((stick, 1.0));
    }

    mix_mono(&layers)
}

fn modal_cymbal_spec(note: u8) -> ModalCymbalSpec {
    match note {
        // 49: Crash Cymbal 1 — empirical FluidR3 (~6.8 kHz mid centroid), thin oversampled intermodulation.
        49 => ModalCymbalSpec {
            base_frequency_hz: 320.0,
            mode_count: 96,
            peak_frequency_hz: 5_100.0,
            low_cut_db: 18.0,
            cluster_width_hz: 160.0,
            decay_seconds: 5.7,
            damping: 0.86,
            low_damping: 0.14,
            hardness: 0.82,
            bloom: 0.80,
            bloom_seconds: 0.30,
            seed: 2_049,
            plate_amp: 0.94,
            wash: Some(WashNoiseSpec {
                seed: 3_049,
                hp_hz: 3_200.0,
                lp_hz: Some(16_500.0),
                peak_hz: 6_200.0,
                peak_gain_db: 2.5,
                waveshaper_drive: None,
                attack_sec: 0.068,
                damping: 2.00,
                amp: 0.12,
            }),
            intermod: Some(PlateIntermodSpec {
                drive: 1.25,
                tone: 0.88,
                mix: 0.24,
                wash_couple: 0.0,
            }),
            cup_modes: &[],
            stick: Some(StickTransientSpec {
                seed: 4_049,
                impulse_center_sec: 0.000_25,
                impulse_sigma_sec: 0.000_022,
                impulse_amp: 0.14,
                burst_hp_hz: 7_400.0,
                burst_damping: 82.0,
                burst_amp: 0.075,
                ping_spec: None,
            }),
        },
        // 51: Ride Cymbal 1 — shared 420 Hz ride foundation, strong bow-ping stick transient, thin wash.
        51 => ModalCymbalSpec {
            base_frequency_hz: RIDE_CYMBAL_BASE_HZ,
            mode_count: 64,
            peak_frequency_hz: 4_200.0,
            low_cut_db: 12.0,
            cluster_width_hz: 85.0,
            decay_seconds: 3.8,
            damping: 0.72,
            low_damping: 0.65,
            hardness: 0.72,
            bloom: 0.16,
            bloom_seconds: 0.25,
            seed: 2_051,
            plate_amp: 0.88,
            wash: Some(WashNoiseSpec {
                seed: 3_051,
                hp_hz: 4_200.0,
                lp_hz: Some(11_000.0),
                peak_hz: 6_500.0,
                peak_gain_db: 2.0,
                waveshaper_drive: None,
                attack_sec: 0.002,
                damping: 2.6,
                amp: 0.10,
            }),
            intermod: Some(PlateIntermodSpec {
                drive: 1.20,
                tone: 0.85,
                mix: 0.20,
                wash_couple: 0.0,
            }),
            cup_modes: &[],
            stick: Some(StickTransientSpec {
                seed: 4_051,
                impulse_center_sec: 0.000_22,
                impulse_sigma_sec: 0.000_020,
                impulse_amp: 0.30,
                burst_hp_hz: 7_400.0,
                burst_damping: 85.0,
                burst_amp: 0.24,
                ping_spec: Some((3_600.0, 2.5, 48.0, 0.18)),
            }),
        },
        // 52: Chinese Cymbal — dark gong clusters fused with trash wash via 4x-oversampled nonlinear intermod.
        52 => ModalCymbalSpec {
            base_frequency_hz: 175.0,
            mode_count: 80,
            peak_frequency_hz: 3_750.0,
            low_cut_db: 7.5,
            cluster_width_hz: 210.0,
            decay_seconds: 1.9,
            damping: 0.96,
            low_damping: 0.12,
            hardness: 0.50,
            bloom: 0.18,
            bloom_seconds: 0.18,
            seed: 2_052,
            plate_amp: 0.54,
            wash: Some(WashNoiseSpec {
                seed: 3_052,
                hp_hz: 1_050.0,
                lp_hz: Some(6_500.0),
                peak_hz: 3_000.0,
                peak_gain_db: 5.0,
                waveshaper_drive: Some(1.6),
                attack_sec: 0.001,
                damping: 4.5,
                amp: 0.64,
            }),
            intermod: Some(PlateIntermodSpec {
                drive: 1.80,
                tone: 0.80,
                mix: 0.50,
                wash_couple: 0.35,
            }),
            cup_modes: &[],
            stick: Some(StickTransientSpec {
                seed: 4_052,
                impulse_center_sec: 0.000_20,
                impulse_sigma_sec: 0.000_020,
                impulse_amp: 0.22,
                burst_hp_hz: 7_200.0,
                burst_damping: 90.0,
                burst_amp: 0.20,
                ping_spec: None,
            }),
        },
        // 53: Ride Bell — shares Ride 1's 420 Hz plate & thin wash, adding thick pitched 2–4 kHz cup modes.
        53 => {
            const RIDE_CUP_MODES: &[(f64, f64, f64)] = &[
                (3.22, 1.35, 0.16),  // ~1352 Hz
                (4.35, 1.45, 0.20),  // ~1827 Hz
                (5.65, 1.50, 0.34),  // ~2373 Hz (2–4 kHz cup core, ~1.5 s T20)
                (7.15, 1.55, 0.32),  // ~3003 Hz (2–4 kHz cup core, ~1.5 s T20)
                (8.95, 1.65, 0.22),  // ~3759 Hz (2–4 kHz upper bell edge)
                (11.55, 2.30, 0.09), // ~4851 Hz (fades earlier -> centroid settles ~4 kHz)
            ];
            ModalCymbalSpec {
                base_frequency_hz: RIDE_CYMBAL_BASE_HZ,
                mode_count: 64,
                peak_frequency_hz: 3_100.0,
                low_cut_db: 9.0,
                cluster_width_hz: 85.0,
                decay_seconds: 4.5,
                damping: 0.85,
                low_damping: 0.20,
                hardness: 0.76,
                bloom: 0.0,
                bloom_seconds: 0.10,
                seed: 2_053,
                plate_amp: 0.24,
                wash: Some(WashNoiseSpec {
                    seed: 3_053,
                    hp_hz: 4_200.0,
                    lp_hz: Some(11_000.0),
                    peak_hz: 6_500.0,
                    peak_gain_db: 2.0,
                    waveshaper_drive: None,
                    attack_sec: 0.002,
                    damping: 3.0,
                    amp: 0.030,
                }),
                intermod: Some(PlateIntermodSpec {
                    drive: 1.12,
                    tone: 0.80,
                    mix: 0.16,
                    wash_couple: 0.0,
                }),
                cup_modes: RIDE_CUP_MODES,
                stick: Some(StickTransientSpec {
                    seed: 4_053,
                    impulse_center_sec: 0.000_22,
                    impulse_sigma_sec: 0.000_022,
                    impulse_amp: 0.20,
                    burst_hp_hz: 7_400.0,
                    burst_damping: 95.0,
                    burst_amp: 0.025,
                    ping_spec: None,
                }),
            }
        }
        // 55: Splash Cymbal — bright punchy attack, tone+noise fused via 4x-oversampled intermod, <1 s decay.
        55 => ModalCymbalSpec {
            base_frequency_hz: 540.0,
            mode_count: 42,
            peak_frequency_hz: 4_150.0,
            low_cut_db: 17.0,
            cluster_width_hz: 130.0,
            decay_seconds: 0.72,
            damping: 0.92,
            low_damping: 0.68,
            hardness: 0.66,
            bloom: 0.22,
            bloom_seconds: 0.14,
            seed: 2_055,
            plate_amp: 0.88,
            wash: Some(WashNoiseSpec {
                seed: 3_055,
                hp_hz: 4_200.0,
                lp_hz: Some(9_200.0),
                peak_hz: 6_000.0,
                peak_gain_db: 2.5,
                waveshaper_drive: None,
                attack_sec: 0.002,
                damping: 6.5,
                amp: 0.18,
            }),
            intermod: Some(PlateIntermodSpec {
                drive: 1.65,
                tone: 0.84,
                mix: 0.42,
                wash_couple: 0.35,
            }),
            cup_modes: &[],
            stick: Some(StickTransientSpec {
                seed: 4_055,
                impulse_center_sec: 0.000_22,
                impulse_sigma_sec: 0.000_019,
                impulse_amp: 0.24,
                burst_hp_hz: 8_200.0,
                burst_damping: 60.0,
                burst_amp: 0.36,
                ping_spec: None,
            }),
        },
        // 57: Crash Cymbal 2 — darker attack than 49 rising via low_damping to mid shimmer, thin intermod.
        57 => ModalCymbalSpec {
            base_frequency_hz: 260.0,
            mode_count: 96,
            peak_frequency_hz: 4_800.0,
            low_cut_db: 10.0,
            cluster_width_hz: 155.0,
            decay_seconds: 5.4,
            damping: 0.85,
            low_damping: 0.92,
            hardness: 0.64,
            bloom: 0.78,
            bloom_seconds: 0.30,
            seed: 2_057,
            plate_amp: 0.94,
            wash: Some(WashNoiseSpec {
                seed: 3_057,
                hp_hz: 1_800.0,
                lp_hz: Some(9_200.0),
                peak_hz: 4_000.0,
                peak_gain_db: 2.5,
                waveshaper_drive: None,
                attack_sec: 0.050,
                damping: 1.80,
                amp: 0.12,
            }),
            intermod: Some(PlateIntermodSpec {
                drive: 1.35,
                tone: 0.94,
                mix: 0.28,
                wash_couple: 0.0,
            }),
            cup_modes: &[],
            stick: Some(StickTransientSpec {
                seed: 4_057,
                impulse_center_sec: 0.000_25,
                impulse_sigma_sec: 0.000_022,
                impulse_amp: 0.14,
                burst_hp_hz: 6_200.0,
                burst_damping: 82.0,
                burst_amp: 0.075,
                ping_spec: None,
            }),
        },
        // 59: Ride Cymbal 2 — softer stick attack than 51, stronger dark bronze wash, subtle coupled intermod.
        _ => ModalCymbalSpec {
            base_frequency_hz: 380.0,
            mode_count: 72,
            peak_frequency_hz: 3_900.0,
            low_cut_db: 14.0,
            cluster_width_hz: 125.0,
            decay_seconds: 3.9,
            damping: 0.74,
            low_damping: 0.82,
            hardness: 0.54,
            bloom: 0.46,
            bloom_seconds: 0.28,
            seed: 2_059,
            plate_amp: 0.66,
            wash: Some(WashNoiseSpec {
                seed: 3_059,
                hp_hz: 2_500.0,
                lp_hz: Some(7_600.0),
                peak_hz: 4_600.0,
                peak_gain_db: 3.0,
                waveshaper_drive: None,
                attack_sec: 0.015,
                damping: 2.0,
                amp: 0.48,
            }),
            intermod: Some(PlateIntermodSpec {
                drive: 1.25,
                tone: 0.78,
                mix: 0.24,
                wash_couple: 0.15,
            }),
            cup_modes: &[],
            stick: Some(StickTransientSpec {
                seed: 4_059,
                impulse_center_sec: 0.000_30,
                impulse_sigma_sec: 0.000_028,
                impulse_amp: 0.13,
                burst_hp_hz: 7_400.0,
                burst_damping: 48.0,
                burst_amp: 0.18,
                ping_spec: None,
            }),
        },
    }
}

/// Deterministic SplitMix64 generator returning uniform values in `[0.0, 1.0)`.
fn next_unit_f64(state: &mut u64) -> f64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    (z >> 11) as f64 / ((1_u64 << 53) as f64)
}

fn crash_cymbal_1_with_bloom(
    bloom: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    let mut spec = modal_cymbal_spec(49);
    spec.bloom = bloom;
    if let Some(ref mut wash) = spec.wash {
        wash.attack_sec = 0.080 * bloom + 0.004;
    }
    render_modal_cymbal(spec, velocity, frames, sample_rate)
}

/// GM Drum Note 49: **Crash Cymbal 1**.
///
/// # Reference frequency & acoustic target
/// Large 18" hammered bronze crash cymbal built with [`modal_plate`] tuned to
/// the empirical SoundFont crash profile: clustered plate modes starting from
/// **`320 Hz`** across **`96` clustered modes** (`cluster_width_hz = 160 Hz`),
/// broadband **`5.1 kHz`** band peak with **`18 dB`** sub-`1 kHz` suppression
/// (`4–8 kHz` holds ~`30–42%` of energy), non-monotonic damping centered on a
/// **`2–5 kHz` sustain window** (`decay_seconds = 5.7 s`, `damping = 0.86`,
/// `low_damping = 0.14`), bright stick strike (`hardness = 0.82`), and high
/// nonlinear cascade **`bloom = 0.80`** over **`0.30 s`**, layered with an
/// un-bloomed moderate stick transient ([`impulse_atom`] + `7.4 kHz`
/// high-passed noise burst with `82.0 s^-1` / ~`28 ms` decay, `seed = 4049`)
/// and subtle air wash (`3.2–16.5 kHz`, `seed = 3049`).
pub fn gm_perc_049_crash_cymbal_1(
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_percussion(velocity)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    crash_cymbal_1_with_bloom(0.80, velocity, frames, sample_rate)
}

/// GM Drum Note 50: **High Tom**.
///
/// # Reference pitch & acoustic target
/// Tight 8" high tom—the highest-pitched tom in the GM kit (`41 < 43 < 45 <
/// 47 < 48 < 50`)—settling to **`235 Hz` (`A#3`)** after a `38 ms` `320 Hz ->
/// 235 Hz` pitch drop with crisp `8.2 s^-1` damping.
pub fn gm_perc_050_high_tom(
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_percussion(velocity)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    render_tom_drum(
        TomSpec {
            start_hz: 320.0,
            end_hz: 235.0,
            drop_seconds: 0.038,
            body_damping: 8.2,
            mode_2_hz: 371.0,
            mode_2_damping: 16.0,
            mode_3_hz: 503.0,
            mode_3_damping: 24.0,
            stick_center_hz: 850.0,
            stick_seed: 2_050,
        },
        velocity,
        frames,
        sample_rate,
    )
}

/// GM Drum Note 51: **Ride Cymbal 1**.
///
/// # Reference frequency & acoustic target
/// 20" medium bronze ride cymbal played on the bow via [`modal_plate`]: focused
/// mid-bronze core (`base = 420 Hz`, `64` clustered modes, `peak_frequency_hz =
/// 4.2 kHz`, `low_cut_db = 12 dB`, `low_damping = 0.65`, `bloom = 0.16`), thin
/// `4.2–11.0 kHz` wash (`0.10 * velocity`, `seed = 3051`), and a strong
/// un-bloomed bow-stick attack ([`impulse_atom`] + `7.4 kHz` high-passed
/// noise burst with `85.0 s^-1` / ~`27 ms` decay + `3.6 kHz` stick-tip ping,
/// `seed = 4051`).
pub fn gm_perc_051_ride_cymbal_1(
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_percussion(velocity)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    render_modal_cymbal(modal_cymbal_spec(51), velocity, frames, sample_rate)
}

/// GM Drum Note 52: **Chinese Cymbal**.
///
/// # Reference frequency & acoustic target
/// Upturned-flange 18" China cymbal via [`modal_plate`]: lower gong-leaning
/// clusters (`base = 175 Hz`, `80` clustered modes, `peak_frequency_hz =
/// 3.75 kHz`, `low_cut_db = 7.5 dB`, `low_damping = 0.12`, `bloom = 0.18`,
/// `decay_seconds = 1.9 s`), strong dark trashy saturated noise roar
/// (`1.05–6.5 kHz`, `+5.0 dB @ 3.0 kHz`, `0.64 * velocity`, [`waveshaper`]
/// `Tanh`, `seed = 3052`) nonlinearly coupled (`wash_couple = 0.35`) with the
/// plate through 4x-oversampled [`distortion`] (`Tanh`, `drive = 1.80`, `mix =
/// 0.50`) so modes and noise fuse organically, plus a sharp stick attack
/// ([`impulse_atom`] + `7.2 kHz` high-passed burst, `seed = 4052`).
pub fn gm_perc_052_chinese_cymbal(
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_percussion(velocity)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    render_modal_cymbal(modal_cymbal_spec(52), velocity, frames, sample_rate)
}

/// GM Drum Note 53: **Ride Bell**.
///
/// # Reference frequency & acoustic target
/// Same 20" Ride Cymbal 1 plate foundation (`base = 420 Hz`, `64` irregular
/// modes, `cluster_width_hz = 85 Hz`, minimal shared `4.2–11.0 kHz` bronze
/// wash `0.03 * velocity`) struck on the thick cupola: emphasizes pitched
/// inharmonic cup partials anchored to `420 Hz` (`3.22, 4.35, 5.65, 7.15, 8.95,
/// 11.55x` -> `~1.35–4.85 kHz`) concentrating thick `~1.5 s` `-20 dB` cup energy
/// in **`2–4 kHz`**, plus subtle 4x-oversampled [`distortion`] intermodulation
/// and a clean shoulder [`impulse_atom`] (`sigma = 22 µs`, `seed = 4053`).
pub fn gm_perc_053_ride_bell(
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_percussion(velocity)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    render_modal_cymbal(modal_cymbal_spec(53), velocity, frames, sample_rate)
}

/// GM Drum Note 54: **Tambourine**.
///
/// # Reference frequency & acoustic target
/// Hand-struck frame tambourine: a subtle low skin/rim thump (`165 -> 118 Hz`)
/// followed by a crisp staggered train of **`7` metallic zill jingle bursts**
/// (`6.15–10.85 kHz` + bright `7.6 kHz` zill sizzle) generated deterministically
/// over the first `~130 ms`.
///
/// # Synthesis rationale
/// Combines a restrained onset [`render_pitch_drop_body`] (`165 -> 118 Hz`,
/// `28 ms`, `damping = 24 s^-1`) and soft palm [`noise_band`] (`480 Hz`,
/// `seed = 2054`) with `7` deterministically staggered [`next_unit_f64`] zill
/// bursts (`seed = 0x54_A1_B0_01`), each uniting high metallic [`damped_sine`]
/// clinks and bright narrow `noise_band` shimmer positioned via
/// [`mix_positioned_to_len`].
pub fn gm_perc_054_tambourine(
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_percussion(velocity)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    let rate = sample_rate.get() as f64;
    let nyquist = rate / 2.0;
    let total = frames.get();

    let head = render_pitch_drop_body(
        165.0,
        118.0,
        0.028,
        24.0,
        0.22 * velocity,
        frames,
        sample_rate,
    )?;
    let palm = noise_band(NoiseBandSpec {
        center_frequency_hz: 480.0_f64.min(nyquist * 0.65),
        q: 1.4,
        damping_rate_per_second: 70.0,
        seed: 2_054,
        amplitude: sample_from_f64(0.14 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;
    let skin_layer = mix_mono(&[(head, 1.0), (palm, 1.0)])?;

    let mut events = Vec::with_capacity(8);
    events.push((0_i64, skin_layer, 1.0));

    let mut rng = 0x54_A1_B0_01_u64;
    let mut cursor_sec = 0.0_f64;
    for idx in 0..7_u64 {
        let gap_sec = if idx == 0 {
            0.0
        } else {
            0.011 + 0.014 * next_unit_f64(&mut rng)
        };
        cursor_sec += gap_sec;
        let start = (cursor_sec * rate).round() as u64;
        if start >= total {
            break;
        }
        let decay_scale = 1.0 - 0.10 * idx as f64;
        let burst_len_sec = 0.055;
        let burst_frames =
            FrameCount::new(((burst_len_sec * rate).round().max(16.0) as u64).min(total - start));
        let jingle_center = (7_200.0 + 1_300.0 * next_unit_f64(&mut rng)).min(nyquist * 0.72);
        let jingle_noise = noise_band(NoiseBandSpec {
            center_frequency_hz: jingle_center,
            q: 1.7,
            damping_rate_per_second: 52.0,
            seed: 4_054 + idx,
            amplitude: sample_from_f64(0.32 * decay_scale * velocity)?,
            frames: burst_frames,
            sample_rate,
        })
        .map_err(|_| GmPresetError::DspFailure)?;

        let mut jingle_parts = vec![(jingle_noise, 1.0)];
        let detune = 0.96 + 0.08 * next_unit_f64(&mut rng);
        for (hz, amp) in [(6_150.0, 0.11), (8_420.0, 0.09), (10_850.0, 0.07)] {
            let f = hz * detune;
            if f < nyquist * 0.90 {
                let metal = damped_sine(DampedSineSpec {
                    frequency_hz: f,
                    damping_rate_per_second: 48.0 + 4.0 * idx as f64,
                    amplitude: sample_from_f64(amp * decay_scale * velocity)?,
                    phase_cycles: 0.0,
                    frames: burst_frames,
                    sample_rate,
                })
                .map_err(|_| GmPresetError::DspFailure)?;
                jingle_parts.push((metal, 1.0));
            }
        }
        let burst_raw = mix_mono(&jingle_parts)?;
        let env = exp_attack_decay_envelope(burst_frames, sample_rate, 0.001, 24.0)?;
        let burst = control_gain(&burst_raw, FramePosition::new(0), &env)
            .map_err(|_| GmPresetError::DspFailure)?;
        events.push((start as i64, burst, 1.0));
    }

    mix_positioned_to_len(&events, frames)
}

/// GM Drum Note 55: **Splash Cymbal**.
///
/// # Reference frequency & acoustic target
/// Small 8"–10" accent splash cymbal via [`modal_plate`]: elevated fundamental
/// (`540 Hz`), smaller plate mode density (`42` clustered modes, `peak =
/// 4.15 kHz`, `low_damping = 0.68`), fast natural choke-like **`0.72 s`** decay
/// (`< 1.0 s`, `damping = 0.92`, `hardness = 0.66`, quick `bloom = 0.22` over
/// `0.14 s`), bright air splash (`4.2–9.2 kHz`, `seed = 3055`), and a punchy
/// un-bloomed high stick transient ([`impulse_atom`] + `8.2 kHz` high-passed
/// noise burst with `60.0 s^-1` / ~`38 ms` decay, `seed = 4055`).
pub fn gm_perc_055_splash_cymbal(
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_percussion(velocity)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    render_modal_cymbal(modal_cymbal_spec(55), velocity, frames, sample_rate)
}

/// GM Drum Note 56: **Cowbell**.
///
/// # Reference frequency & acoustic target
/// Welded trapezoidal steel cowbell: iconic hollow **"tonk"** dominated almost
/// entirely by **two strongly decoupled cross-seam wall modes** near
/// **`540 Hz` and `805 Hz`** (**mode ratio `805 / 540 ≈ 1.491`**), echoing the
/// classic wide-face / narrow-face steel shell bending pair popularized across
/// both acoustic Latin percussion and vintage drum-machine cowbells, with a
/// medium `~0.35–0.5 s` ring.
///
/// # Synthesis rationale
/// - **Two dominant steel shell modes**: `540 Hz` (`damping = 7.8 s^-1`,
///   `0.48 * velocity`) + `805 Hz` (`damping = 10.2 s^-1`, `0.40 * velocity`),
///   deliberately holding the vast majority of total energy (`> 85%`), with
///   only faint upper plate shimmer (`1395 Hz`, `2160 Hz`).
/// - **Drumstick attack click**: `2.6 kHz` band-passed [`impulse_atom`]
///   (`sigma = 110 µs`) and tiny `1.8 kHz` [`noise_band`] stick transient
///   (`seed = 2056`).
pub fn gm_perc_056_cowbell(
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_percussion(velocity)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    let nyquist = sample_rate.get() as f64 / 2.0;

    // Two dominant cowbell modes (805 / 540 = 1.4907) + very subtle upper shell modes.
    const COWBELL_MODES: [(f64, f64, f64); 4] = [
        (540.0, 7.8, 0.48),
        (805.0, 10.2, 0.40),
        (1_395.0, 26.0, 0.045),
        (2_160.0, 38.0, 0.025),
    ];
    let mut layers = Vec::with_capacity(COWBELL_MODES.len() + 2);
    for (hz, damping, amp) in COWBELL_MODES {
        if hz < nyquist * 0.90 {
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

    let click_raw = impulse_atom(ImpulseAtomSpec {
        center_seconds: 0.000_4,
        sigma_seconds: 0.000_11,
        amplitude: sample_from_f64(0.16 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;
    let click = apply_biquad(
        &click_raw,
        BiquadKind::BandPass,
        2_600.0,
        1.4,
        0.0,
        sample_rate,
    )?;
    layers.push((click, 1.0));

    let stick_noise = noise_band(NoiseBandSpec {
        center_frequency_hz: 1_800.0_f64.min(nyquist * 0.70),
        q: 1.5,
        damping_rate_per_second: 140.0,
        seed: 2_056,
        amplitude: sample_from_f64(0.05 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;
    layers.push((stick_noise, 1.0));

    mix_mono(&layers)
}

/// GM Drum Note 57: **Crash Cymbal 2**.
///
/// # Reference frequency & acoustic target
/// Heavy 20" secondary crash cymbal built with [`modal_plate`]: lower, darker
/// attack than [`gm_perc_049_crash_cymbal_1`] (**`base = 260 Hz`**,
/// `peak_frequency_hz = 4.8 kHz`, `low_cut_db = 10 dB`, `low_damping = 0.92`,
/// `96` clustered modes, `hardness = 0.64`, `damping = 0.85`) with comparable
/// **`5.4 s`** sustain and lush `bloom = 0.78` over `0.30 s` so low modes clear
/// early into upper mid shimmer, paired with a dark bronze wash (`1.8–9.2 kHz`,
/// `seed = 3057`) and moderate un-bloomed stick attack matching Crash 1's
/// transient weight ([`impulse_atom`] + `6.2 kHz` high-passed burst with
/// `82.0 s^-1` / ~`28 ms` decay, `seed = 4057`).
pub fn gm_perc_057_crash_cymbal_2(
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_percussion(velocity)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    render_modal_cymbal(modal_cymbal_spec(57), velocity, frames, sample_rate)
}

/// GM Drum Note 58: **Vibraslap**.
///
/// # Reference frequency & acoustic target
/// Modern jawbone replacement: a crisp initial **"ka!" wooden cavity strike**
/// followed by a **1.0–1.5 s decaying train of discrete pin-rattle bursts**
/// against the hollow wooden resonator box (`~1.6–2.7 kHz`), placed at
/// deterministic seeded intervals via [`next_unit_f64`].
///
/// # Synthesis rationale
/// - **Initial "ka!" impact (`t = 0`)**: `1.45 kHz` hollow-box [`noise_band`]
///   (`seed = 2058`, `95 s^-1`), wooden slap [`impulse_atom`] (`sigma = 140 µs`),
///   and two short wooden resonator box modes (`410 Hz`, `680 Hz`).
/// - **Decaying rattle tail (`~34` discrete bursts across `0.03–1.35 s`)**:
///   deterministically spaced every `24–42 ms` using `seed = 0x58_A7_71_E0`,
///   each burst built from a crisp `10 ms` woody [`noise_band`] click (`1.65–
///   2.75 kHz`, `Q = 2.2`, `damping = 260 s^-1`) + short wood-pin transient
///   scaled by `exp(-1.45 * t)` and placed via [`mix_positioned_to_len`].
pub fn gm_perc_058_vibraslap(
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_percussion(velocity)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    let rate = sample_rate.get() as f64;
    let nyquist = rate / 2.0;
    let total = frames.get();

    // Initial wooden ball/box "ka!" strike at t = 0.
    let ka_noise = noise_band(NoiseBandSpec {
        center_frequency_hz: 1_450.0_f64.min(nyquist * 0.68),
        q: 2.0,
        damping_rate_per_second: 95.0,
        seed: 2_058,
        amplitude: sample_from_f64(0.48 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;
    let ka_click = impulse_atom(ImpulseAtomSpec {
        center_seconds: 0.000_5,
        sigma_seconds: 0.000_14,
        amplitude: sample_from_f64(0.24 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;
    let box_low = damped_sine(DampedSineSpec {
        frequency_hz: 410.0,
        damping_rate_per_second: 42.0,
        amplitude: sample_from_f64(0.16 * velocity)?,
        phase_cycles: 0.0,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;
    let box_mid = damped_sine(DampedSineSpec {
        frequency_hz: 680.0,
        damping_rate_per_second: 55.0,
        amplitude: sample_from_f64(0.14 * velocity)?,
        phase_cycles: 0.0,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;
    let initial_hit = mix_mono(&[
        (ka_noise, 1.0),
        (ka_click, 1.0),
        (box_low, 1.0),
        (box_mid, 1.0),
    ])?;

    let mut events = Vec::with_capacity(40);
    events.push((0_i64, initial_hit, 1.0));

    // Decaying rattle bursts from ~30 ms out to ~1.35 s, spaced so individual rattles resolve cleanly.
    let mut rng = 0x58_A7_71_E0_u64;
    let mut t_sec = 0.032_f64;
    let mut idx = 0_u64;
    while t_sec <= 1.35 && idx < 42 {
        let start = (t_sec * rate).round() as u64;
        if start >= total {
            break;
        }
        let available = total - start;
        let burst_frames =
            FrameCount::new(((0.012 * rate).round().max(16.0) as u64).min(available));
        let amp =
            (0.36 * (-1.45 * t_sec).exp() * (0.78 + 0.35 * next_unit_f64(&mut rng))) * velocity;
        let center_hz = (1_650.0 + 1_100.0 * next_unit_f64(&mut rng)).min(nyquist * 0.72);
        let rattle_raw = noise_band(NoiseBandSpec {
            center_frequency_hz: center_hz,
            q: 2.2,
            damping_rate_per_second: 280.0,
            seed: 5_058 + idx,
            amplitude: sample_from_f64(amp)?,
            frames: burst_frames,
            sample_rate,
        })
        .map_err(|_| GmPresetError::DspFailure)?;
        let pin_click = impulse_atom(ImpulseAtomSpec {
            center_seconds: 0.000_4,
            sigma_seconds: 0.000_12,
            amplitude: sample_from_f64(0.32 * amp)?,
            frames: burst_frames,
            sample_rate,
        })
        .map_err(|_| GmPresetError::DspFailure)?;
        let combined = mix_mono(&[(rattle_raw, 1.0), (pin_click, 1.0)])?;
        let env = attack_sustain_release_envelope(burst_frames, sample_rate, 0.000_4, 0.7, 0.002)?;
        let burst = control_gain(&combined, FramePosition::new(0), &env)
            .map_err(|_| GmPresetError::DspFailure)?;
        events.push((start as i64, burst, 1.0));

        // Gradually slow down slightly as the wire spring vibration subsides.
        let spacing = 0.024 + 0.010 * (t_sec / 1.35) + 0.012 * next_unit_f64(&mut rng);
        t_sec += spacing;
        idx += 1;
    }

    mix_positioned_to_len(&events, frames)
}

/// Ideal clamped circular-membrane Bessel ratios `(1,1) ≈ 1.593`, `(2,1) ≈ 2.135`.
const CIRCULAR_MEMBRANE_RATIO_11: f64 = 1.59;
const CIRCULAR_MEMBRANE_RATIO_21: f64 = 2.14;

#[derive(Clone, Copy)]
struct MembraneDrumSpec {
    start_hz: f64,
    end_hz: f64,
    drop_seconds: f64,
    body_damping: f64,
    body_amp: f64,
    mode_11_damping: f64,
    mode_11_amp: f64,
    mode_21_damping: f64,
    mode_21_amp: f64,
    slap_hz: f64,
    slap_q: f64,
    slap_damping: f64,
    slap_seed: u64,
    slap_amp: f64,
    pad_sigma_seconds: f64,
    pad_amp: f64,
}

fn render_circular_membrane_drum(
    spec: MembraneDrumSpec,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    let nyquist = sample_rate.get() as f64 / 2.0;

    let body = render_pitch_drop_body(
        spec.start_hz,
        spec.end_hz,
        spec.drop_seconds,
        spec.body_damping,
        spec.body_amp * velocity,
        frames,
        sample_rate,
    )?;

    let mut layers = vec![(body, 1.0)];
    for (hz, damping, amp) in [
        (
            spec.end_hz * CIRCULAR_MEMBRANE_RATIO_11,
            spec.mode_11_damping,
            spec.mode_11_amp,
        ),
        (
            spec.end_hz * CIRCULAR_MEMBRANE_RATIO_21,
            spec.mode_21_damping,
            spec.mode_21_amp,
        ),
    ] {
        if hz < nyquist * 0.90 {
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

    let slap = noise_band(NoiseBandSpec {
        center_frequency_hz: spec.slap_hz.min(nyquist * 0.72),
        q: spec.slap_q,
        damping_rate_per_second: spec.slap_damping,
        seed: spec.slap_seed,
        amplitude: sample_from_f64(spec.slap_amp * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;
    layers.push((slap, 1.0));

    let pad = impulse_atom(ImpulseAtomSpec {
        center_seconds: 0.000_7,
        sigma_seconds: spec.pad_sigma_seconds,
        amplitude: sample_from_f64(spec.pad_amp * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;
    layers.push((pad, 1.0));

    mix_mono(&layers)
}

#[derive(Clone, Copy)]
struct TimbaleSpec<'a> {
    membrane: MembraneDrumSpec,
    shell_modes: &'a [(f64, f64, f64)],
}

fn render_timbale(
    spec: TimbaleSpec<'_>,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    let nyquist = sample_rate.get() as f64 / 2.0;
    let head = render_circular_membrane_drum(spec.membrane, velocity, frames, sample_rate)?;
    let mut layers = vec![(head, 1.0)];

    for &(hz, damping, amp) in spec.shell_modes {
        if hz < nyquist * 0.92 {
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

    mix_mono(&layers)
}

/// GM Drum Note 59: **Ride Cymbal 2**.
///
/// # Reference frequency & acoustic target
/// Alternate darker 20" ride cymbal via [`modal_plate`]: compared against
/// [`gm_perc_051_ride_cymbal_1`], has **weaker un-bloomed stick attack**
/// ([`impulse_atom`] + `7.4 kHz` high-passed burst with `~48 ms` decay,
/// `seed = 4059`), **stronger darker bronze wash** (`0.48 * velocity`,
/// `2.5–7.6 kHz`, `seed = 3059`), and a softer plate core (`380 Hz` base, `72`
/// clustered modes, `peak_frequency_hz = 3.9 kHz`, `low_damping = 0.82`,
/// `hardness = 0.54`, `plate_amp = 0.66`, `seed = 2059`) for a washier ride.
pub fn gm_perc_059_ride_cymbal_2(
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_percussion(velocity)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    render_modal_cymbal(modal_cymbal_spec(59), velocity, frames, sample_rate)
}

/// GM Drum Note 60: **Hi Bongo**.
///
/// # Reference pitch & acoustic target
/// Small 7" *macho* bongo head tuned cleanly to **`310 Hz` (`D#4`)**—higher than
/// [`gm_perc_061_low_bongo`] (`240 Hz`)—with circular membrane Bessel eigenmodes
/// in **`1 : 1.59 : 2.14`** ratio (`310, 492.9, 663.4 Hz`), a quick finger-tap
/// tension drop (`395 -> 310 Hz` over `26 ms`), and a short natural ring
/// (`13.5 s^-1`).
pub fn gm_perc_060_hi_bongo(
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_percussion(velocity)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    render_circular_membrane_drum(
        MembraneDrumSpec {
            start_hz: 395.0,
            end_hz: 310.0,
            drop_seconds: 0.026,
            body_damping: 13.5,
            body_amp: 0.62,
            mode_11_damping: 21.0,
            mode_11_amp: 0.22,
            mode_21_damping: 30.0,
            mode_21_amp: 0.12,
            slap_hz: 880.0,
            slap_q: 1.1,
            slap_damping: 95.0,
            slap_seed: 2_060,
            slap_amp: 0.14,
            pad_sigma_seconds: 0.000_28,
            pad_amp: 0.10,
        },
        velocity,
        frames,
        sample_rate,
    )
}

/// GM Drum Note 61: **Low Bongo**.
///
/// # Reference pitch & acoustic target
/// Larger 8.5" *hembra* bongo head built on the same circular membrane recipe
/// as [`gm_perc_060_hi_bongo`] (`1 : 1.59 : 2.14`), pitched down cleanly to
/// **`240 Hz` (`~B3`)** (`308 -> 240 Hz` over `30 ms`, `(1,1) = 381.6 Hz`,
/// `(2,1) = 513.6 Hz`) with a soft finger-pad attack.
pub fn gm_perc_061_low_bongo(
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_percussion(velocity)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    render_circular_membrane_drum(
        MembraneDrumSpec {
            start_hz: 308.0,
            end_hz: 240.0,
            drop_seconds: 0.030,
            body_damping: 11.5,
            body_amp: 0.64,
            mode_11_damping: 18.0,
            mode_11_amp: 0.22,
            mode_21_damping: 26.0,
            mode_21_amp: 0.12,
            slap_hz: 690.0,
            slap_q: 1.1,
            slap_damping: 85.0,
            slap_seed: 2_061,
            slap_amp: 0.14,
            pad_sigma_seconds: 0.000_32,
            pad_amp: 0.10,
        },
        velocity,
        frames,
        sample_rate,
    )
}

/// GM Drum Note 62: **Mute Hi Conga**.
///
/// # Reference pitch & acoustic target
/// Closed-hand damped *quinto* / high conga slap (`250 Hz`): hand pressure
/// raises the tension slightly above [`gm_perc_063_open_hi_conga`] (`230 Hz`)
/// while heavily choking the circular membrane modes (`1 : 1.59 : 2.14` ->
/// `250, 397.5, 535 Hz`, steep `38–78 s^-1` damping) for a short, tight
/// stopped pop.
pub fn gm_perc_062_mute_hi_conga(
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_percussion(velocity)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    render_circular_membrane_drum(
        MembraneDrumSpec {
            start_hz: 305.0,
            end_hz: 250.0,
            drop_seconds: 0.018,
            body_damping: 38.0,
            body_amp: 0.50,
            mode_11_damping: 58.0,
            mode_11_amp: 0.14,
            mode_21_damping: 78.0,
            mode_21_amp: 0.08,
            slap_hz: 920.0,
            slap_q: 1.5,
            slap_damping: 90.0,
            slap_seed: 2_062,
            slap_amp: 0.26,
            pad_sigma_seconds: 0.000_24,
            pad_amp: 0.16,
        },
        velocity,
        frames,
        sample_rate,
    )
}

/// GM Drum Note 63: **Open Hi Conga**.
///
/// # Reference pitch & acoustic target
/// Open-tone 11" high conga settling cleanly to **`230 Hz` (`A#3`)** after a
/// `36 ms` `295 -> 230 Hz` tension drop, with resonant circular-membrane modes
/// in **`1 : 1.59 : 2.14`** ratio (`230, 365.7, 492.2 Hz`) and warm medium
/// decay (`6.8 s^-1`).
pub fn gm_perc_063_open_hi_conga(
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_percussion(velocity)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    render_circular_membrane_drum(
        MembraneDrumSpec {
            start_hz: 295.0,
            end_hz: 230.0,
            drop_seconds: 0.036,
            body_damping: 6.8,
            body_amp: 0.64,
            mode_11_damping: 11.5,
            mode_11_amp: 0.24,
            mode_21_damping: 16.5,
            mode_21_amp: 0.14,
            slap_hz: 740.0,
            slap_q: 1.2,
            slap_damping: 75.0,
            slap_seed: 2_063,
            slap_amp: 0.16,
            pad_sigma_seconds: 0.000_34,
            pad_amp: 0.12,
        },
        velocity,
        frames,
        sample_rate,
    )
}

/// GM Drum Note 64: **Low Conga**.
///
/// # Reference pitch & acoustic target
/// Deep open *tumba* / low conga built from the same circular-membrane model
/// as [`gm_perc_063_open_hi_conga`] (`1 : 1.59 : 2.14`), tuned lower to
/// **`180 Hz` (`F#3`)** (`236 -> 180 Hz`, `(1,1) = 286.2 Hz`, `(2,1) =
/// 385.2 Hz`) with a slightly longer body sustain (`5.4 s^-1`).
pub fn gm_perc_064_low_conga(
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_percussion(velocity)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    render_circular_membrane_drum(
        MembraneDrumSpec {
            start_hz: 236.0,
            end_hz: 180.0,
            drop_seconds: 0.042,
            body_damping: 5.4,
            body_amp: 0.66,
            mode_11_damping: 9.2,
            mode_11_amp: 0.24,
            mode_21_damping: 14.0,
            mode_21_amp: 0.14,
            slap_hz: 580.0,
            slap_q: 1.2,
            slap_damping: 68.0,
            slap_seed: 2_064,
            slap_amp: 0.16,
            pad_sigma_seconds: 0.000_38,
            pad_amp: 0.12,
        },
        velocity,
        frames,
        sample_rate,
    )
}

/// GM Drum Note 65: **High Timbale**.
///
/// # Reference pitch & acoustic target
/// Bright shallow metal-shell 13" *macho* timbale tuned to **`340 Hz` (`F4`)**:
/// crisp taut circular-membrane modes (`1 : 1.59 : 2.14` -> `340, 540.6,
/// 727.6 Hz`, `435 -> 340 Hz` drop) combined with ringing steel shell / rim
/// metallic overtones (`1190, 1920, 2840, 4120 Hz`, medium `11–23 s^-1`
/// damping) and a hard wooden stick attack (`1.9 kHz`).
pub fn gm_perc_065_high_timbale(
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_percussion(velocity)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    const HIGH_SHELL_MODES: [(f64, f64, f64); 4] = [
        (1_190.0, 11.0, 0.10),
        (1_920.0, 14.5, 0.085),
        (2_840.0, 18.5, 0.065),
        (4_120.0, 23.0, 0.045),
    ];

    render_timbale(
        TimbaleSpec {
            membrane: MembraneDrumSpec {
                start_hz: 435.0,
                end_hz: 340.0,
                drop_seconds: 0.028,
                body_damping: 7.4,
                body_amp: 0.54,
                mode_11_damping: 11.5,
                mode_11_amp: 0.21,
                mode_21_damping: 16.0,
                mode_21_amp: 0.13,
                slap_hz: 1_900.0,
                slap_q: 1.6,
                slap_damping: 85.0,
                slap_seed: 2_065,
                slap_amp: 0.16,
                pad_sigma_seconds: 0.000_14,
                pad_amp: 0.15,
            },
            shell_modes: &HIGH_SHELL_MODES,
        },
        velocity,
        frames,
        sample_rate,
    )
}

/// GM Drum Note 66: **Low Timbale**.
///
/// # Reference pitch & acoustic target
/// Deeper 14" *hembra* metal-shell timbale built with the same membrane +
/// steel rim model as [`gm_perc_065_high_timbale`], tuned down to **`260 Hz`
/// (`C4`)** (`336 -> 260 Hz` drop, `1 : 1.59 : 2.14` membrane modes `260,
/// 413.4, 556.4 Hz`, metal shell/rim overtones `910, 1470, 2175, 3150 Hz`).
pub fn gm_perc_066_low_timbale(
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_percussion(velocity)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    const LOW_SHELL_MODES: [(f64, f64, f64); 4] = [
        (910.0, 10.0, 0.10),
        (1_470.0, 13.5, 0.085),
        (2_175.0, 17.5, 0.065),
        (3_150.0, 21.5, 0.045),
    ];

    render_timbale(
        TimbaleSpec {
            membrane: MembraneDrumSpec {
                start_hz: 336.0,
                end_hz: 260.0,
                drop_seconds: 0.032,
                body_damping: 6.4,
                body_amp: 0.56,
                mode_11_damping: 10.0,
                mode_11_amp: 0.21,
                mode_21_damping: 14.5,
                mode_21_amp: 0.13,
                slap_hz: 1_500.0,
                slap_q: 1.6,
                slap_damping: 80.0,
                slap_seed: 2_066,
                slap_amp: 0.16,
                pad_sigma_seconds: 0.000_16,
                pad_amp: 0.15,
            },
            shell_modes: &LOW_SHELL_MODES,
        },
        velocity,
        frames,
        sample_rate,
    )
}

fn render_agogo_bell(
    base_hz: f64,
    sigma_seconds: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    // Matches gm_114_agogo conical metal bell partial ratios [1.00, 1.56, 2.76, 4.18].
    const BELL_MODES: [(f64, f64, f64); 4] = [
        (1.000, 16.0, 0.44),
        (1.560, 20.0, 0.28),
        (2.760, 25.0, 0.24),
        (4.180, 32.0, 0.14),
    ];

    modal_bar_strike(
        base_hz,
        velocity,
        sigma_seconds,
        &BELL_MODES,
        frames,
        sample_rate,
    )
}

struct WhistleSpec {
    carrier_hz: f64,
    duration_seconds: f64,
    attack_seconds: f64,
    release_seconds: f64,
    pea_trill_hz: f64,
    pea_depth: f64,
    noise_seed: u64,
}

fn render_whistle(
    spec: WhistleSpec,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    let total = usize::try_from(frames.get()).map_err(|_| GmPresetError::Allocation)?;
    let rate = sample_rate.get() as f64;
    let nyquist = rate / 2.0;

    let active_frames = ((spec.duration_seconds * rate).round() as usize)
        .min(total)
        .max(1);
    let active_sec = active_frames as f64 / rate;
    let attack_frames = (spec.attack_seconds * rate).round().max(1.0);
    let release_frames = (spec.release_seconds.min(0.45 * active_sec) * rate)
        .round()
        .max(1.0) as usize;
    let release_start = active_frames.saturating_sub(release_frames);

    let mut pea_env_values = Vec::with_capacity(total);
    let mut breath_env_values = Vec::with_capacity(total);
    for n in 0..total {
        if n >= active_frames {
            pea_env_values.push(0.0);
            breath_env_values.push(0.0);
            continue;
        }
        let mut amp = 1.0_f64;
        if (n as f64) < attack_frames {
            amp *= n as f64 / attack_frames;
        }
        if n >= release_start {
            let rem = (active_frames - 1 - n) as f64;
            amp *= rem / release_frames as f64;
        }
        let t = n as f64 / rate;
        let pea = 1.0
            - spec.pea_depth * 0.5 * (1.0 - (core::f64::consts::TAU * spec.pea_trill_hz * t).cos());
        pea_env_values.push(amp * pea);
        breath_env_values.push(amp * (0.85 + 0.15 * pea));
    }

    let pea_env = ControlSignal::samples(FramePosition::new(0), pea_env_values)
        .map_err(|_| GmPresetError::DspFailure)?;
    let breath_env = ControlSignal::samples(FramePosition::new(0), breath_env_values)
        .map_err(|_| GmPresetError::DspFailure)?;

    let f0 = spec.carrier_hz.min(nyquist * 0.72);
    let tone1_raw = damped_sine(DampedSineSpec {
        frequency_hz: f0,
        damping_rate_per_second: 0.0,
        amplitude: sample_from_f64(0.58 * velocity)?,
        phase_cycles: 0.0,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;
    let tone1 = control_gain(&tone1_raw, FramePosition::new(0), &pea_env)
        .map_err(|_| GmPresetError::DspFailure)?;

    let mut layers = vec![(tone1, 1.0)];
    let f2 = f0 * 2.0;
    if f2 < nyquist * 0.90 {
        let tone2_raw = damped_sine(DampedSineSpec {
            frequency_hz: f2,
            damping_rate_per_second: 0.0,
            amplitude: sample_from_f64(0.08 * velocity)?,
            phase_cycles: 0.0,
            frames,
            sample_rate,
        })
        .map_err(|_| GmPresetError::DspFailure)?;
        let tone2 = control_gain(&tone2_raw, FramePosition::new(0), &pea_env)
            .map_err(|_| GmPresetError::DspFailure)?;
        layers.push((tone2, 1.0));
    }

    let white = seeded_unit_white_noise(spec.noise_seed, frames)?;
    let air_bp = apply_biquad(
        &white,
        BiquadKind::BandPass,
        (f0 * 1.15).min(nyquist * 0.72),
        1.4,
        0.0,
        sample_rate,
    )?;
    let air_hp = apply_biquad(
        &air_bp,
        BiquadKind::HighPass,
        1_400.0_f64.min(nyquist * 0.65),
        core::f64::consts::FRAC_1_SQRT_2,
        0.0,
        sample_rate,
    )?;
    let air = control_gain(&air_hp, FramePosition::new(0), &breath_env)
        .map_err(|_| GmPresetError::DspFailure)?;
    layers.push((air, 0.22 * velocity));

    mix_mono(&layers)
}

struct GuiroSpec {
    seed_state: u64,
    noise_seed_base: u64,
    duration_seconds: f64,
    base_spacing_sec: f64,
    end_slowdown_sec: f64,
    max_teeth: u64,
    amp_end_scale: f64,
}

fn render_guiro(
    spec: GuiroSpec,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    let rate = sample_rate.get() as f64;
    let nyquist = rate / 2.0;
    let total = frames.get();

    let mut rng = spec.seed_state;
    let mut events = Vec::with_capacity(spec.max_teeth as usize);
    let mut t_sec = 0.0_f64;
    let mut idx = 0_u64;

    while t_sec <= spec.duration_seconds && idx < spec.max_teeth {
        let start = (t_sec * rate).round() as u64;
        if start >= total {
            break;
        }
        let progress = (t_sec / spec.duration_seconds).clamp(0.0, 1.0);
        let available = total - start;
        let tooth_frames =
            FrameCount::new(((0.014 * rate).round().max(16.0) as u64).min(available));
        let amp_curve = 1.0 - (1.0 - spec.amp_end_scale) * progress;
        let amp = 0.64 * amp_curve * (0.84 + 0.30 * next_unit_f64(&mut rng)) * velocity;
        let center_hz = (1_850.0 + 750.0 * next_unit_f64(&mut rng)).min(nyquist * 0.72);

        let wood_noise = noise_band(NoiseBandSpec {
            center_frequency_hz: center_hz,
            q: 2.5,
            damping_rate_per_second: 195.0,
            seed: spec.noise_seed_base + idx,
            amplitude: sample_from_f64(amp)?,
            frames: tooth_frames,
            sample_rate,
        })
        .map_err(|_| GmPresetError::DspFailure)?;
        let tooth_click = impulse_atom(ImpulseAtomSpec {
            center_seconds: 0.000_4,
            sigma_seconds: 0.000_11,
            amplitude: sample_from_f64(0.32 * amp)?,
            frames: tooth_frames,
            sample_rate,
        })
        .map_err(|_| GmPresetError::DspFailure)?;
        let raw_tooth = mix_mono(&[(wood_noise, 1.0), (tooth_click, 1.0)])?;
        let env = attack_sustain_release_envelope(tooth_frames, sample_rate, 0.000_4, 0.7, 0.002)?;
        let tooth = control_gain(&raw_tooth, FramePosition::new(0), &env)
            .map_err(|_| GmPresetError::DspFailure)?;
        events.push((start as i64, tooth, 1.0));

        // Subtle mid-scrape acceleration then pronounced slowdown toward the end.
        let mid_accel = -0.004 * (core::f64::consts::PI * progress).sin();
        let tail_slow = spec.end_slowdown_sec * progress * progress;
        let jitter = 0.86 + 0.28 * next_unit_f64(&mut rng);
        let gap = (spec.base_spacing_sec + mid_accel + tail_slow).max(0.012) * jitter;
        t_sec += gap;
        idx += 1;
    }

    mix_positioned_to_len(&events, frames)
}

/// GM Drum Note 67: **High Agogo**.
///
/// # Reference pitch & acoustic target
/// Higher bell of the Afro-Brazilian double agogo pair, tuned to **`950 Hz`
/// (`~A#5`)**—forming a paired ~fourth above [`gm_perc_068_low_agogo`]
/// (`700 Hz`)—using the conical metal bell mode set (`1.00, 1.56, 2.76, 4.18`)
/// matching melodic [`crate::presets::gm::gm_114_agogo`].
///
/// # Synthesis rationale
/// Strikes a [`modal_bar_strike`] bank at `950 Hz` (`sigma = 55 µs`) with
/// hollow metallic modes `(1.00, 1.56, 2.76, 4.18) * 950 Hz` and brisk decay
/// (`16–32 s^-1`).
pub fn gm_perc_067_high_agogo(
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_percussion(velocity)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    render_agogo_bell(950.0, 0.000_055, velocity, frames, sample_rate)
}

/// GM Drum Note 68: **Low Agogo**.
///
/// # Reference pitch & acoustic target
/// Larger, lower bell paired with [`gm_perc_067_high_agogo`] (`950 Hz`), tuned
/// cleanly to **`700 Hz` (`~F5`)** using the exact same [`modal_bar_strike`]
/// conical bell partial ratios (`1.00, 1.56, 2.76, 4.18`) as
/// [`crate::presets::gm::gm_114_agogo`].
pub fn gm_perc_068_low_agogo(
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_percussion(velocity)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    render_agogo_bell(700.0, 0.000_065, velocity, frames, sample_rate)
}

/// GM Drum Note 69: **Cabasa**.
///
/// # Reference frequency & acoustic target
/// Hand-twisted *afuchê* / cabasa: steel-bead chains scraping across a
/// grooved stainless steel cylinder over **`~0.38 s` (`0.3–0.5 s`)**. Opens
/// immediately with a crisp bead-chain bite (`< 10 ms` to peak, faster attack
/// than [`gm_perc_070_maracas`]) followed by a deterministically spaced
/// dense-to-sparse bead-scrape train centered around **`4.8–7.2 kHz`**.
///
/// # Synthesis rationale
/// Generates a sequence of `8–11 ms` band-passed [`noise_band`] bead scrapes
/// (`seed = 0x69_CA_BA_5A` via [`next_unit_f64`], noise seeds `6069 + idx`)
/// starting densely at `t = 0` (`6–11 ms` spacing) and thinning out (`18–26 ms`
/// spacing) across `0.38 s`, joined via [`mix_positioned_to_len`].
pub fn gm_perc_069_cabasa(
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_percussion(velocity)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    let rate = sample_rate.get() as f64;
    let nyquist = rate / 2.0;
    let total = frames.get();

    let mut rng = 0x69_CA_BA_5A_u64;
    let mut events = Vec::with_capacity(32);
    let mut t_sec = 0.0_f64;
    let mut idx = 0_u64;

    while t_sec <= 0.38 && idx < 32 {
        let start = (t_sec * rate).round() as u64;
        if start >= total {
            break;
        }
        let progress = (t_sec / 0.38).clamp(0.0, 1.0);
        let available = total - start;
        let burst_frames =
            FrameCount::new(((0.010 * rate).round().max(16.0) as u64).min(available));
        // Strong immediate initial bead bite at t = 0 so peak arrives early before decaying and thinning out.
        let initial_accent = if idx == 0 { 1.85 } else { 0.85 };
        let amp = 0.36
            * initial_accent
            * (1.0 - 0.55 * progress)
            * (0.80 + 0.32 * next_unit_f64(&mut rng))
            * velocity;
        let center_hz = (4_800.0 + 2_400.0 * next_unit_f64(&mut rng)).min(nyquist * 0.72);
        let bead_raw = noise_band(NoiseBandSpec {
            center_frequency_hz: center_hz,
            q: 1.8,
            damping_rate_per_second: if idx == 0 { 260.0 } else { 210.0 },
            seed: 6_069 + idx,
            amplitude: sample_from_f64(amp)?,
            frames: burst_frames,
            sample_rate,
        })
        .map_err(|_| GmPresetError::DspFailure)?;
        let env = attack_sustain_release_envelope(burst_frames, sample_rate, 0.000_5, 0.7, 0.002)?;
        let bead = control_gain(&bead_raw, FramePosition::new(0), &env)
            .map_err(|_| GmPresetError::DspFailure)?;
        events.push((start as i64, bead, 1.0));

        // Leave a clear 10 ms initial separation, then dense bead cluster early -> sparser toward the end.
        let spacing = if idx == 0 {
            0.011
        } else {
            (0.008 + 0.016 * progress * progress) * (0.75 + 0.50 * next_unit_f64(&mut rng))
        };
        t_sec += spacing.max(0.006);
        idx += 1;
    }

    mix_positioned_to_len(&events, frames)
}

/// GM Drum Note 70: **Maracas**.
///
/// # Reference frequency & acoustic target
/// Single gourd maraca forward shake ("shhk!"): dried seeds sweeping inside a
/// hollow shell produce a cohesive, **soft-attack (`~24 ms` ramp)** high-band
/// burst (`4.2–12.5 kHz`, `+4.5 dB @ 7.4 kHz`) decaying briskly (`42 s^-1`)
/// as one unified gesture—peaking distinctly later than [`gm_perc_069_cabasa`].
pub fn gm_perc_070_maracas(
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_percussion(velocity)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    let total = usize::try_from(frames.get()).map_err(|_| GmPresetError::Allocation)?;
    let rate = sample_rate.get() as f64;
    let nyquist = rate / 2.0;

    let white = seeded_unit_white_noise(2_070, frames)?;
    let hp = apply_biquad(
        &white,
        BiquadKind::HighPass,
        4_200.0_f64.min(nyquist * 0.70),
        core::f64::consts::FRAC_1_SQRT_2,
        0.0,
        sample_rate,
    )?;
    let gourd = apply_biquad(
        &hp,
        BiquadKind::Peaking,
        7_400.0_f64.min(nyquist * 0.74),
        1.3,
        4.5,
        sample_rate,
    )?;
    let lp = apply_biquad(
        &gourd,
        BiquadKind::LowPass,
        12_500.0_f64.min(nyquist * 0.78),
        core::f64::consts::FRAC_1_SQRT_2,
        0.0,
        sample_rate,
    )?;

    // Soft 24 ms seed-rush swell peaking well after Cabasa's initial bite, then brisk decay.
    let attack_sec = 0.024_f64;
    let mut env_values = Vec::with_capacity(total);
    for n in 0..total {
        let t = n as f64 / rate;
        let gain = if t < attack_sec {
            (t / attack_sec).powf(1.35)
        } else {
            (-42.0 * (t - attack_sec)).exp()
        };
        env_values.push(gain);
    }
    let env = ControlSignal::samples(FramePosition::new(0), env_values)
        .map_err(|_| GmPresetError::DspFailure)?;
    let burst =
        control_gain(&lp, FramePosition::new(0), &env).map_err(|_| GmPresetError::DspFailure)?;

    mix_mono(&[(burst, 0.72 * velocity)])
}

/// GM Drum Note 71: **Short Whistle**.
///
/// # Reference pitch & acoustic target
/// Short referee/samba pea-whistle tweet (~`0.19 s`): piercing **`2.24 kHz`**
/// sine core amplitude-modulated at **`35 Hz`** (`30–40 Hz` cork-pea rattle)
/// paired with subtle `2.58 kHz` breath air turbulence (`seed = 2071`).
pub fn gm_perc_071_short_whistle(
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_percussion(velocity)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    render_whistle(
        WhistleSpec {
            carrier_hz: 2_240.0,
            duration_seconds: 0.19,
            attack_seconds: 0.012,
            release_seconds: 0.045,
            pea_trill_hz: 35.0,
            pea_depth: 0.36,
            noise_seed: 2_071,
        },
        velocity,
        frames,
        sample_rate,
    )
}

/// GM Drum Note 72: **Long Whistle**.
///
/// # Reference pitch & acoustic target
/// Sustained referee/samba pea-whistle blow built identically to
/// [`gm_perc_071_short_whistle`] (`2.24 kHz` sine + `35 Hz` pea trill +
/// breath air `seed = 2072`), sustained cleanly out to **`~0.96 s`**.
pub fn gm_perc_072_long_whistle(
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_percussion(velocity)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    render_whistle(
        WhistleSpec {
            carrier_hz: 2_240.0,
            duration_seconds: 0.96,
            attack_seconds: 0.018,
            release_seconds: 0.100,
            pea_trill_hz: 35.0,
            pea_depth: 0.38,
            noise_seed: 2_072,
        },
        velocity,
        frames,
        sample_rate,
    )
}

/// GM Drum Note 73: **Short Guiro**.
///
/// # Reference frequency & acoustic target
/// Quick forward gourd-ridge scrape over **`~0.30 s`**: deterministic train of
/// crisp wooden tooth clicks (`1.85–2.60 kHz` [`noise_band`] + `impulse_atom`)
/// accelerating through the middle of the stroke and easing slightly at finish
/// (`seed = 0x73_67_55_01`).
pub fn gm_perc_073_short_guiro(
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_percussion(velocity)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    render_guiro(
        GuiroSpec {
            seed_state: 0x73_67_55_01,
            noise_seed_base: 7_073,
            duration_seconds: 0.30,
            base_spacing_sec: 0.019,
            end_slowdown_sec: 0.008,
            max_teeth: 18,
            amp_end_scale: 0.68,
        },
        velocity,
        frames,
        sample_rate,
    )
}

/// GM Drum Note 74: **Long Guiro**.
///
/// # Reference frequency & acoustic target
/// Extended slow gourd-ridge draw built from the same wooden tooth model as
/// [`gm_perc_073_short_guiro`] (`1.85–2.60 kHz`), spanning **`~0.88 s`** with
/// the scrape rate gradually loosening (`18–22 ms -> 42–52 ms`) toward the tail
/// (`seed = 0x74_67_55_02`).
pub fn gm_perc_074_long_guiro(
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_percussion(velocity)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    render_guiro(
        GuiroSpec {
            seed_state: 0x74_67_55_02,
            noise_seed_base: 7_074,
            duration_seconds: 0.88,
            base_spacing_sec: 0.021,
            end_slowdown_sec: 0.032,
            max_teeth: 34,
            amp_end_scale: 0.70,
        },
        velocity,
        frames,
        sample_rate,
    )
}

fn render_wood_block_resonance(
    wood_hz: f64,
    seed: u64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    let nyquist = sample_rate.get() as f64 / 2.0;
    let clamped_hz = wood_hz.min(nyquist * 0.75);

    // Matches melodic gm_116_woodblock: band-passed impulse + single cavity ResonatorBank + click noise.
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
        clamped_hz,
        1.4,
        0.0,
        sample_rate,
    )?;

    let cavity = resonator_bank(
        &mallet_bp,
        &ResonatorBankSpec {
            modes: vec![ResonatorMode {
                frequency_hz: clamped_hz,
                damping_rate_per_second: 58.0,
                amplitude: 0.85,
            }],
            sample_rate,
        },
    )
    .map_err(|_| GmPresetError::DspFailure)?;

    let stick_click = noise_band(NoiseBandSpec {
        center_frequency_hz: (2.0 * clamped_hz).min(nyquist * 0.78),
        q: 2.0,
        damping_rate_per_second: 140.0,
        seed,
        amplitude: sample_from_f64(0.16 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;

    mix_mono(&[(cavity, 1.0), (stick_click, 1.0)])
}

/// Ideal free-free cylindrical bar bending mode ratios `(k_m / k_1)^2`:
/// `(1.000, 2.7565, 5.4039, 8.933)`.
const FREE_BAR_TRIANGLE_MODES: [(f64, f64, f64); 4] = [
    (1.000_0, 1.00, 0.24),
    (2.756_5, 1.28, 0.28),
    (5.403_9, 1.62, 0.22),
    (8.933_0, 2.04, 0.14),
];

fn render_triangle(
    fundamental_hz: f64,
    base_damping: f64,
    beater_amp: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    let nyquist = sample_rate.get() as f64 / 2.0;
    let mut layers = Vec::with_capacity(FREE_BAR_TRIANGLE_MODES.len() + 1);

    for (ratio, damp_mul, amp) in FREE_BAR_TRIANGLE_MODES {
        let hz = ratio * fundamental_hz;
        if hz < nyquist * 0.92 {
            let partial = damped_sine(DampedSineSpec {
                frequency_hz: hz,
                damping_rate_per_second: base_damping * damp_mul,
                amplitude: sample_from_f64(amp * velocity)?,
                phase_cycles: 0.0,
                frames,
                sample_rate,
            })
            .map_err(|_| GmPresetError::DspFailure)?;
            layers.push((partial, 1.0));
        }
    }

    let beater_raw = impulse_atom(ImpulseAtomSpec {
        center_seconds: 0.000_3,
        sigma_seconds: 0.000_06,
        amplitude: sample_from_f64(beater_amp * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;
    let beater = apply_biquad(
        &beater_raw,
        BiquadKind::HighPass,
        2_400.0_f64.min(nyquist * 0.70),
        core::f64::consts::FRAC_1_SQRT_2,
        0.0,
        sample_rate,
    )?;
    layers.push((beater, 1.0));

    mix_mono(&layers)
}

/// GM Drum Note 75: **Claves**.
///
/// # Reference frequency & acoustic target
/// Two cylindrical rosewood claves struck cleanly against each other over a
/// cupped palm cavity: a single tight hardwood resonance at **`2.50 kHz`**
/// decaying in ~`50 ms` (`damping = 105.0 s^-1`, concentrating `> 99.9%` of
/// total energy well inside `0.10 s`) plus a crisp dry wood click.
pub fn gm_perc_075_claves(
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_percussion(velocity)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    let nyquist = sample_rate.get() as f64 / 2.0;
    let clave_hz = 2_500.0_f64.min(nyquist * 0.78);

    let strike_raw = impulse_atom(ImpulseAtomSpec {
        center_seconds: 0.000_4,
        sigma_seconds: 0.000_10,
        amplitude: sample_from_f64(0.95 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;
    let strike_bp = apply_biquad(
        &strike_raw,
        BiquadKind::BandPass,
        clave_hz,
        1.6,
        0.0,
        sample_rate,
    )?;

    // Single crisp 2.5 kHz rosewood bar mode decaying inside ~50 ms (105 s^-1).
    let wood_ring = resonator_bank(
        &strike_bp,
        &ResonatorBankSpec {
            modes: vec![ResonatorMode {
                frequency_hz: clave_hz,
                damping_rate_per_second: 105.0,
                amplitude: 0.90,
            }],
            sample_rate,
        },
    )
    .map_err(|_| GmPresetError::DspFailure)?;

    let click = noise_band(NoiseBandSpec {
        center_frequency_hz: (2_500.0_f64).min(nyquist * 0.75),
        q: 2.2,
        damping_rate_per_second: 180.0,
        seed: 2_075,
        amplitude: sample_from_f64(0.18 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;

    mix_mono(&[(wood_ring, 1.0), (click, 1.0)])
}

/// GM Drum Note 76: **Hi Wood Block**.
///
/// # Reference frequency & acoustic target
/// Small hollowed hardwood block resonant at **`1.20 kHz` (`~D6`)**—higher
/// than [`gm_perc_077_low_wood_block`] (`800 Hz`)—constructed identically to
/// melodic [`crate::presets::gm::gm_116_woodblock`] via a band-passed mallet
/// [`impulse_atom`] into a `58 s^-1` single-cavity [`resonator_bank`] plus
/// trace stick noise (`seed = 2076`).
pub fn gm_perc_076_hi_wood_block(
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_percussion(velocity)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    render_wood_block_resonance(1_200.0, 2_076, velocity, frames, sample_rate)
}

/// GM Drum Note 77: **Low Wood Block**.
///
/// # Reference frequency & acoustic target
/// Larger hollowed hardwood block built identically to
/// [`gm_perc_076_hi_wood_block`] and [`crate::presets::gm::gm_116_woodblock`],
/// tuned down cleanly to **`800 Hz` (`~G5`)** (`58 s^-1` cavity decay, `seed
/// = 2077`).
pub fn gm_perc_077_low_wood_block(
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_percussion(velocity)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    render_wood_block_resonance(800.0, 2_077, velocity, frames, sample_rate)
}

/// GM Drum Note 78: **Mute Cuica**.
///
/// # Reference pitch & acoustic target
/// Samba friction drum damped by hand thumb pressure: short compressed **"kyu!"**
/// downward pitch glide from **`315 Hz` down to `235 Hz`** over `85 ms` (`24
/// s^-1` damping), giving a compact ~`80 Hz` frequency drop and brief
/// dampened stick friction tail (`seed = 2078`).
pub fn gm_perc_078_mute_cuica(
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_percussion(velocity)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    let rate = sample_rate.get() as f64;
    let nyquist = rate / 2.0;
    let chirp_frames = FrameCount::new(((0.090 * rate).round().max(16.0) as u64).min(frames.get()));

    let squeak_raw = chirplet(ChirpletSpec {
        start_frequency_hz: 315.0_f64.min(nyquist * 0.85),
        end_frequency_hz: 235.0_f64.min(nyquist * 0.85),
        damping_rate_per_second: 24.0,
        amplitude: sample_from_f64(0.66 * velocity)?,
        phase_cycles: 0.0,
        frames: chirp_frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;
    let env = attack_sustain_release_envelope(chirp_frames, sample_rate, 0.005, 1.0, 0.025)?;
    let squeak = control_gain(&squeak_raw, FramePosition::new(0), &env)
        .map_err(|_| GmPresetError::DspFailure)?;

    let rub_noise = noise_band(NoiseBandSpec {
        center_frequency_hz: 620.0_f64.min(nyquist * 0.70),
        q: 1.6,
        damping_rate_per_second: 85.0,
        seed: 2_078,
        amplitude: sample_from_f64(0.06 * velocity)?,
        frames: chirp_frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;

    mix_positioned_to_len(&[(0, squeak, 1.0), (0, rub_noise, 1.0)], frames)
}

/// GM Drum Note 79: **Open Cuica**.
///
/// # Reference pitch & acoustic target
/// Expressive open-headed cuíca friction cry (**`~0.38 s`**): a smooth,
/// phase-continuous [`chirplet`] pitch contour bending **upward (`280 ->
/// 560 Hz`), swooping down (`560 -> 250 Hz`), and Inflecting gently up (`250
/// -> 340 Hz`)** paired with subtle bamboo-stick friction air (`seed = 2079`)—
/// yielding a `> 3x` wider frequency excursion and much longer ring than
/// [`gm_perc_078_mute_cuica`].
pub fn gm_perc_079_open_cuica(
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_percussion(velocity)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    let rate = sample_rate.get() as f64;
    let nyquist = rate / 2.0;
    let total = frames.get();

    // Three phase-continuous chirplet segments: rise (110 ms), deep drop (150 ms), inflection (120 ms).
    const SEGMENTS: [(f64, f64, f64, f64); 3] = [
        (0.110, 280.0, 560.0, 1.2),
        (0.150, 560.0, 250.0, 2.2),
        (0.120, 250.0, 340.0, 7.5),
    ];

    let mut events = Vec::with_capacity(4);
    let mut cursor = 0_u64;
    let mut phase = 0.0_f64;
    let mut amp = 0.64 * velocity;

    for (idx, &(dur_sec, f_start, f_end, damp)) in SEGMENTS.iter().enumerate() {
        if cursor >= total {
            break;
        }
        let seg_frames_u64 = ((dur_sec * rate).round().max(8.0) as u64).min(total - cursor);
        let seg_dur = seg_frames_u64 as f64 / rate;
        let seg_raw = chirplet(ChirpletSpec {
            start_frequency_hz: f_start.min(nyquist * 0.85),
            end_frequency_hz: f_end.min(nyquist * 0.85),
            damping_rate_per_second: damp,
            amplitude: sample_from_f64(amp)?,
            phase_cycles: phase,
            frames: FrameCount::new(seg_frames_u64),
            sample_rate,
        })
        .map_err(|_| GmPresetError::DspFailure)?;

        let seg_buf = if idx == 0 {
            let env = attack_sustain_release_envelope(
                FrameCount::new(seg_frames_u64),
                sample_rate,
                0.010,
                1.0,
                0.0,
            )?;
            control_gain(&seg_raw, FramePosition::new(0), &env)
                .map_err(|_| GmPresetError::DspFailure)?
        } else if idx + 1 == SEGMENTS.len() || cursor + seg_frames_u64 >= total {
            let env = attack_sustain_release_envelope(
                FrameCount::new(seg_frames_u64),
                sample_rate,
                0.0,
                1.0,
                0.035_f64.min(0.45 * seg_dur),
            )?;
            control_gain(&seg_raw, FramePosition::new(0), &env)
                .map_err(|_| GmPresetError::DspFailure)?
        } else {
            seg_raw
        };
        events.push((cursor as i64, seg_buf, 1.0));

        phase = (phase + 0.5 * (f_start + f_end) * seg_dur).rem_euclid(1.0);
        amp *= (-damp * seg_dur).exp();
        cursor += seg_frames_u64;
    }

    let friction_frames = FrameCount::new(cursor.max(1));
    let friction_raw = noise_band(NoiseBandSpec {
        center_frequency_hz: 680.0_f64.min(nyquist * 0.70),
        q: 1.5,
        damping_rate_per_second: 14.0,
        seed: 2_079,
        amplitude: sample_from_f64(0.05 * velocity)?,
        frames: friction_frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;
    let friction_env =
        attack_sustain_release_envelope(friction_frames, sample_rate, 0.010, 1.0, 0.040)?;
    let friction = control_gain(&friction_raw, FramePosition::new(0), &friction_env)
        .map_err(|_| GmPresetError::DspFailure)?;
    events.push((0, friction, 1.0));

    mix_positioned_to_len(&events, frames)
}

/// GM Drum Note 80: **Mute Triangle**.
///
/// # Reference frequency & acoustic target
/// Orchestral bent steel bar held damped in the player's hand: emits free-free
/// Euler–Bernoulli flexural bar modes in **`1 : 2.7565 : 5.4039 (: 8.933)`**
/// ratio (`k_m L ≈ 4.730, 7.853, 10.996, 14.137`, frequency scaling as
/// `(k_m L)^2`), anchored at **`1.18 kHz`** (`1180, 3253, 6377, 10541 Hz`)
/// with steep hand damping (**`42 s^-1`** base rate, vanishing within ~`0.1 s`).
pub fn gm_perc_080_mute_triangle(
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_percussion(velocity)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    render_triangle(1_180.0, 42.0, 0.14, velocity, frames, sample_rate)
}

/// GM Drum Note 81: **Open Triangle**.
///
/// # Reference frequency & acoustic target
/// Suspended un-damped steel triangle sharing the exact same free-free bar
/// flexural mode spectrum (`1 : 2.7565 : 5.4039 : 8.933` from `1.18 kHz`) as
/// [`gm_perc_080_mute_triangle`], sustained with crisp crystalline decay
/// (**`1.45 s^-1`** base rate -> clear shimmering ring beyond `1.5 s`).
pub fn gm_perc_081_open_triangle(
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_percussion(velocity)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    render_triangle(1_180.0, 1.45, 0.16, velocity, frames, sample_rate)
}

/// Dispatches any standard General MIDI Level 1 Drum Kit note number (`35..=81`)
/// to its corresponding `gm_perc_0XX_*` renderer.
///
/// Returns [`GmPresetError::InvalidPercussionNote`] for note numbers outside
/// `35..=81`.
pub fn gm_percussion_note(
    note: u8,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    match note {
        35 => gm_perc_035_acoustic_bass_drum(velocity, frames, sample_rate),
        36 => gm_perc_036_bass_drum_1(velocity, frames, sample_rate),
        37 => gm_perc_037_side_stick(velocity, frames, sample_rate),
        38 => gm_perc_038_acoustic_snare(velocity, frames, sample_rate),
        39 => gm_perc_039_hand_clap(velocity, frames, sample_rate),
        40 => gm_perc_040_electric_snare(velocity, frames, sample_rate),
        41 => gm_perc_041_low_floor_tom(velocity, frames, sample_rate),
        42 => gm_perc_042_closed_hi_hat(velocity, frames, sample_rate),
        43 => gm_perc_043_high_floor_tom(velocity, frames, sample_rate),
        44 => gm_perc_044_pedal_hi_hat(velocity, frames, sample_rate),
        45 => gm_perc_045_low_tom(velocity, frames, sample_rate),
        46 => gm_perc_046_open_hi_hat(velocity, frames, sample_rate),
        47 => gm_perc_047_low_mid_tom(velocity, frames, sample_rate),
        48 => gm_perc_048_hi_mid_tom(velocity, frames, sample_rate),
        49 => gm_perc_049_crash_cymbal_1(velocity, frames, sample_rate),
        50 => gm_perc_050_high_tom(velocity, frames, sample_rate),
        51 => gm_perc_051_ride_cymbal_1(velocity, frames, sample_rate),
        52 => gm_perc_052_chinese_cymbal(velocity, frames, sample_rate),
        53 => gm_perc_053_ride_bell(velocity, frames, sample_rate),
        54 => gm_perc_054_tambourine(velocity, frames, sample_rate),
        55 => gm_perc_055_splash_cymbal(velocity, frames, sample_rate),
        56 => gm_perc_056_cowbell(velocity, frames, sample_rate),
        57 => gm_perc_057_crash_cymbal_2(velocity, frames, sample_rate),
        58 => gm_perc_058_vibraslap(velocity, frames, sample_rate),
        59 => gm_perc_059_ride_cymbal_2(velocity, frames, sample_rate),
        60 => gm_perc_060_hi_bongo(velocity, frames, sample_rate),
        61 => gm_perc_061_low_bongo(velocity, frames, sample_rate),
        62 => gm_perc_062_mute_hi_conga(velocity, frames, sample_rate),
        63 => gm_perc_063_open_hi_conga(velocity, frames, sample_rate),
        64 => gm_perc_064_low_conga(velocity, frames, sample_rate),
        65 => gm_perc_065_high_timbale(velocity, frames, sample_rate),
        66 => gm_perc_066_low_timbale(velocity, frames, sample_rate),
        67 => gm_perc_067_high_agogo(velocity, frames, sample_rate),
        68 => gm_perc_068_low_agogo(velocity, frames, sample_rate),
        69 => gm_perc_069_cabasa(velocity, frames, sample_rate),
        70 => gm_perc_070_maracas(velocity, frames, sample_rate),
        71 => gm_perc_071_short_whistle(velocity, frames, sample_rate),
        72 => gm_perc_072_long_whistle(velocity, frames, sample_rate),
        73 => gm_perc_073_short_guiro(velocity, frames, sample_rate),
        74 => gm_perc_074_long_guiro(velocity, frames, sample_rate),
        75 => gm_perc_075_claves(velocity, frames, sample_rate),
        76 => gm_perc_076_hi_wood_block(velocity, frames, sample_rate),
        77 => gm_perc_077_low_wood_block(velocity, frames, sample_rate),
        78 => gm_perc_078_mute_cuica(velocity, frames, sample_rate),
        79 => gm_perc_079_open_cuica(velocity, frames, sample_rate),
        80 => gm_perc_080_mute_triangle(velocity, frames, sample_rate),
        81 => gm_perc_081_open_triangle(velocity, frames, sample_rate),
        _ => Err(GmPresetError::InvalidPercussionNote),
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_helpers::{rms_slice, sample_rate, spectral_centroid_hz};
    use super::*;
    use crate::analysis::{AnalysisWindow, spectrum};

    /// Measures broadband continuum energy outside the strongest `max_peaks`
    /// local spectral maxima (`±2` FFT bins) so both sparse additive tones and
    /// dense `ModalPlate` + wash spectra share one consistent tonal-vs-noise metric.
    fn continuum_noise_ratio(
        buf: &AudioBuffer,
        rate: SampleRate,
        fft_size: usize,
        max_peaks: usize,
    ) -> f64 {
        let spec = spectrum(
            &PositionedAudio::new(FramePosition::new(0), buf.clone()).unwrap(),
            rate,
            0,
            None,
            fft_size,
            AnalysisWindow::PeriodicHann,
        )
        .unwrap();
        let energies: Vec<f64> = spec.magnitudes.iter().map(|m| m * m).collect();
        let mut local_peaks: Vec<(usize, f64)> = Vec::new();
        for i in 2..energies.len().saturating_sub(2) {
            if energies[i] >= energies[i - 1] && energies[i] >= energies[i + 1] {
                local_peaks.push((i, energies[i]));
            }
        }
        local_peaks.sort_by(|a, b| b.1.total_cmp(&a.1));
        local_peaks.truncate(max_peaks);
        let mut in_peak = vec![false; energies.len()];
        for (idx, _) in local_peaks {
            let lo = idx.saturating_sub(2);
            let hi = (idx + 2).min(energies.len() - 1);
            in_peak[lo..=hi].fill(true);
        }
        let mut total = 0.0_f64;
        let mut noise = 0.0_f64;
        for (bin, &e) in energies.iter().enumerate().skip(1) {
            total += e;
            if !in_peak[bin] {
                noise += e;
            }
        }
        assert!(total > 0.0);
        noise / total
    }

    #[test]
    fn all_percussion_series_1_presets_are_bit_deterministic() {
        let rate = sample_rate();
        let frames = FrameCount::new(16_384);
        type PercFn = fn(f64, FrameCount, SampleRate) -> Result<AudioBuffer, GmPresetError>;
        let fns: [PercFn; 8] = [
            gm_perc_035_acoustic_bass_drum,
            gm_perc_036_bass_drum_1,
            gm_perc_037_side_stick,
            gm_perc_038_acoustic_snare,
            gm_perc_039_hand_clap,
            gm_perc_040_electric_snare,
            gm_perc_041_low_floor_tom,
            gm_perc_042_closed_hi_hat,
        ];

        for (idx, preset_fn) in fns.into_iter().enumerate() {
            let a = preset_fn(0.8, frames, rate).unwrap();
            let b = preset_fn(0.8, frames, rate).unwrap();
            assert_eq!(
                a, b,
                "Percussion Series 1 index {idx} must be bit-deterministic"
            );
        }
    }

    #[test]
    fn closed_hi_hat_concentrates_almost_all_energy_within_100ms() {
        let rate = sample_rate();
        let fs = rate.get() as f64;
        let frames = FrameCount::new(19_200); // 0.4 s
        let hat = gm_perc_042_closed_hi_hat(0.8, frames, rate).unwrap();
        let ch = hat.channel(0).unwrap();

        let split_100ms = (0.100 * fs).round() as usize;
        let energy = |slice: &[Sample]| -> f64 {
            slice
                .iter()
                .map(|s| {
                    let v = s.to_f64();
                    v * v
                })
                .sum()
        };

        let early_energy = energy(&ch[..split_100ms]);
        let total_energy = energy(ch);
        assert!(total_energy > 0.0);

        let early_fraction = early_energy / total_energy;
        assert!(
            early_fraction > 0.99,
            "expected Closed Hi-Hat energy within first 0.1 s ({early_fraction:.6}) > 99%"
        );
    }

    #[test]
    fn acoustic_snare_has_much_higher_noise_ratio_than_bass_drum() {
        let rate = sample_rate();
        let fft_size = 8_192_usize;
        let frames = FrameCount::new(12_000); // 0.25 s

        let snare = gm_perc_038_acoustic_snare(0.8, frames, rate).unwrap();
        let kick = gm_perc_035_acoustic_bass_drum(0.8, frames, rate).unwrap();

        // Measure non-harmonic / high-frequency (> 1.2 kHz) broadband noise ratio relative to fundamental band.
        let broadband_noise_ratio = |buf: &AudioBuffer, f0: f64| -> f64 {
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
            let bin_hz = rate.get() as f64 / fft_size as f64;
            let mut total = 0.0_f64;
            let mut non_harm = 0.0_f64;
            for (bin, &mag) in spec.magnitudes.iter().enumerate().skip(1) {
                let hz = bin as f64 * bin_hz;
                let e = mag * mag;
                total += e;
                let nearest_k = (hz / f0).round().max(1.0);
                if (hz - nearest_k * f0).abs() > 25.0 && hz > 600.0 {
                    non_harm += e;
                }
            }
            assert!(total > 0.0);
            non_harm / total
        };

        let snare_noise = broadband_noise_ratio(&snare, 182.0);
        let kick_noise = broadband_noise_ratio(&kick, 46.0);

        assert!(
            snare_noise > 0.35 && snare_noise > kick_noise * 8.0,
            "expected Acoustic Snare noise ratio ({snare_noise:.4}) >> Acoustic Bass Drum ({kick_noise:.4})"
        );
    }

    #[test]
    fn hand_clap_exhibits_multiple_micro_burst_onsets() {
        let rate = sample_rate();
        let fs = rate.get() as f64;
        let frames = FrameCount::new(12_000); // 0.25 s
        let clap = gm_perc_039_hand_clap(0.8, frames, rate).unwrap();
        let ch = clap.channel(0).unwrap();

        // Measure 2.5 ms short-window RMS across the first 55 ms to resolve individual slap bursts.
        let hop = (0.002_5 * fs).round() as usize;
        let limit = (0.055 * fs).round() as usize;
        let env: Vec<f64> = ch[..limit].chunks_exact(hop).map(rms_slice).collect();
        let max_env = env.iter().copied().fold(0.0_f64, f64::max);
        assert!(max_env > 0.05);

        let mut onsets = 0_usize;
        for i in 0..env.len() {
            let cur = env[i];
            let prev = if i == 0 { 0.0 } else { env[i - 1] };
            let next = env.get(i + 1).copied().unwrap_or(0.0);
            if cur >= prev && cur > next && cur > 0.35 * max_env {
                onsets += 1;
            }
        }

        assert!(
            onsets >= 3,
            "expected Hand Clap to exhibit >= 3 distinct micro-burst onsets, found {onsets}"
        );
    }

    #[test]
    fn low_floor_tom_has_higher_pitch_than_acoustic_bass_drum() {
        let rate = sample_rate();
        let fs = rate.get() as f64;
        let frames = FrameCount::new(16_384);

        let tom = gm_perc_041_low_floor_tom(0.8, frames, rate).unwrap();
        let kick = gm_perc_035_acoustic_bass_drum(0.8, frames, rate).unwrap();

        let tom_centroid = spectral_centroid_hz(&tom, rate, 16_384);
        let kick_centroid = spectral_centroid_hz(&kick, rate, 16_384);

        // Also compare settled fundamental zero-crossing pitch across [0.07 s, 0.22 s).
        let zero_cross_hz = |buf: &AudioBuffer, lp_hz: f64| -> f64 {
            let lp = apply_biquad(
                buf,
                BiquadKind::LowPass,
                lp_hz,
                core::f64::consts::FRAC_1_SQRT_2,
                0.0,
                rate,
            )
            .unwrap();
            let ch = lp.channel(0).unwrap();
            let lo = (0.07 * fs) as usize;
            let hi = (0.22 * fs) as usize;
            let mut crossings = Vec::new();
            for i in lo..hi.saturating_sub(1) {
                let a = ch[i].to_f64();
                let b = ch[i + 1].to_f64();
                if a <= 0.0 && b > 0.0 {
                    let frac = -a / (b - a);
                    crossings.push((i as f64 + frac) / fs);
                }
            }
            assert!(crossings.len() >= 3);
            let avg_period = (crossings.last().unwrap() - crossings.first().unwrap())
                / (crossings.len() - 1) as f64;
            1.0 / avg_period
        };

        let tom_hz = zero_cross_hz(&tom, 160.0);
        let kick_hz = zero_cross_hz(&kick, 90.0);

        assert!(
            tom_hz > kick_hz * 1.8 && tom_centroid > kick_centroid * 1.3,
            "expected Low Floor Tom (f0={tom_hz:.1} Hz, centroid={tom_centroid:.1} Hz) > Acoustic Bass Drum (f0={kick_hz:.1} Hz, centroid={kick_centroid:.1} Hz)"
        );
    }

    #[test]
    fn all_percussion_series_2_presets_are_bit_deterministic() {
        let rate = sample_rate();
        let frames = FrameCount::new(16_384);
        type PercFn = fn(f64, FrameCount, SampleRate) -> Result<AudioBuffer, GmPresetError>;
        let fns: [PercFn; 8] = [
            gm_perc_043_high_floor_tom,
            gm_perc_044_pedal_hi_hat,
            gm_perc_045_low_tom,
            gm_perc_046_open_hi_hat,
            gm_perc_047_low_mid_tom,
            gm_perc_048_hi_mid_tom,
            gm_perc_049_crash_cymbal_1,
            gm_perc_050_high_tom,
        ];

        for (idx, preset_fn) in fns.into_iter().enumerate() {
            let a = preset_fn(0.8, frames, rate).unwrap();
            let b = preset_fn(0.8, frames, rate).unwrap();
            assert_eq!(
                a, b,
                "Percussion Series 2 index {idx} must be bit-deterministic"
            );
        }
    }

    #[test]
    fn gm_toms_ascend_strictly_in_pitch_across_41_to_50() {
        let rate = sample_rate();
        let fs = rate.get() as f64;
        let frames = FrameCount::new(16_384);

        let measure_settled_hz =
            |render_fn: fn(f64, FrameCount, SampleRate) -> Result<AudioBuffer, GmPresetError>,
             lp_hz: f64|
             -> f64 {
                let buf = render_fn(0.8, frames, rate).unwrap();
                let lp = apply_biquad(
                    &buf,
                    BiquadKind::LowPass,
                    lp_hz,
                    core::f64::consts::FRAC_1_SQRT_2,
                    0.0,
                    rate,
                )
                .unwrap();
                let ch = lp.channel(0).unwrap();
                let lo = (0.065 * fs) as usize;
                let hi = (0.200 * fs) as usize;
                let mut crossings = Vec::new();
                for i in lo..hi.saturating_sub(1) {
                    let a = ch[i].to_f64();
                    let b = ch[i + 1].to_f64();
                    if a <= 0.0 && b > 0.0 {
                        let frac = -a / (b - a);
                        crossings.push((i as f64 + frac) / fs);
                    }
                }
                assert!(crossings.len() >= 6);
                let avg_period = (crossings.last().unwrap() - crossings.first().unwrap())
                    / (crossings.len() - 1) as f64;
                1.0 / avg_period
            };

        let f41 = measure_settled_hz(gm_perc_041_low_floor_tom, 145.0);
        let f43 = measure_settled_hz(gm_perc_043_high_floor_tom, 175.0);
        let f45 = measure_settled_hz(gm_perc_045_low_tom, 205.0);
        let f47 = measure_settled_hz(gm_perc_047_low_mid_tom, 245.0);
        let f48 = measure_settled_hz(gm_perc_048_hi_mid_tom, 280.0);
        let f50 = measure_settled_hz(gm_perc_050_high_tom, 315.0);

        assert!(
            f41 < f43 && f43 < f45 && f45 < f47 && f47 < f48 && f48 < f50,
            "expected strict tom pitch ascending order 41 ({f41:.1}) < 43 ({f43:.1}) < 45 ({f45:.1}) < 47 ({f47:.1}) < 48 ({f48:.1}) < 50 ({f50:.1})"
        );
    }

    #[test]
    fn open_hi_hat_decays_much_slower_than_closed_hi_hat() {
        let rate = sample_rate();
        let fs = rate.get() as f64;
        let frames = FrameCount::new(38_400); // 0.8 s

        let open = gm_perc_046_open_hi_hat(0.8, frames, rate).unwrap();
        let closed = gm_perc_042_closed_hi_hat(0.8, frames, rate).unwrap();

        let late_ratio = |buf: &AudioBuffer| -> f64 {
            let ch = buf.channel(0).unwrap();
            let early = rms_slice(&ch[..(0.04 * fs) as usize]);
            let late = rms_slice(&ch[(0.20 * fs) as usize..(0.50 * fs) as usize]);
            assert!(early > 0.0);
            late / early
        };

        let open_ratio = late_ratio(&open);
        let closed_ratio = late_ratio(&closed);

        assert!(
            open_ratio > 0.25 && open_ratio > closed_ratio * 20.0,
            "expected Open Hi-Hat late/early RMS ({open_ratio:.4}) >> Closed Hi-Hat ({closed_ratio:.6})"
        );
    }

    #[test]
    fn crash_cymbal_1_retains_significant_energy_after_one_second() {
        let rate = sample_rate();
        let fs = rate.get() as f64;
        let frames = FrameCount::new(96_000); // 2.0 s

        let crash = gm_perc_049_crash_cymbal_1(0.8, frames, rate).unwrap();
        let ch = crash.channel(0).unwrap();

        let one_sec = (1.0 * fs) as usize;
        let early_rms = rms_slice(&ch[..(0.15 * fs) as usize]);
        let late_rms = rms_slice(&ch[one_sec..]);

        assert!(
            late_rms > 0.005 && late_rms > early_rms * 0.08,
            "expected Crash Cymbal 1 significant RMS past 1.0 s: early={early_rms:.5}, late={late_rms:.5}"
        );
    }

    #[test]
    fn all_percussion_series_3_presets_are_bit_deterministic() {
        let rate = sample_rate();
        let frames = FrameCount::new(16_384);
        type PercFn = fn(f64, FrameCount, SampleRate) -> Result<AudioBuffer, GmPresetError>;
        let fns: [PercFn; 8] = [
            gm_perc_051_ride_cymbal_1,
            gm_perc_052_chinese_cymbal,
            gm_perc_053_ride_bell,
            gm_perc_054_tambourine,
            gm_perc_055_splash_cymbal,
            gm_perc_056_cowbell,
            gm_perc_057_crash_cymbal_2,
            gm_perc_058_vibraslap,
        ];

        for (idx, preset_fn) in fns.into_iter().enumerate() {
            let a = preset_fn(0.8, frames, rate).unwrap();
            let b = preset_fn(0.8, frames, rate).unwrap();
            assert_eq!(
                a, b,
                "Percussion Series 3 index {idx} must be bit-deterministic"
            );
        }
    }

    #[test]
    fn ride_bell_has_much_lower_noise_ratio_than_chinese_cymbal() {
        let rate = sample_rate();
        let fft_size = 16_384_usize;
        let frames = FrameCount::new(16_384);

        let bell = gm_perc_053_ride_bell(0.8, frames, rate).unwrap();
        let china = gm_perc_052_chinese_cymbal(0.8, frames, rate).unwrap();

        let bell_noise = continuum_noise_ratio(&bell, rate, fft_size, 24);
        let china_noise = continuum_noise_ratio(&china, rate, fft_size, 24);

        assert!(
            bell_noise < 0.05 && china_noise > 0.45 && china_noise > bell_noise * 10.0,
            "expected Ride Bell noise ratio ({bell_noise:.4}) << Chinese Cymbal ({china_noise:.4})"
        );
    }

    #[test]
    fn splash_cymbal_decays_much_faster_than_crash_cymbal_1() {
        let rate = sample_rate();
        let fs = rate.get() as f64;
        let frames = FrameCount::new(96_000); // 2.0 s

        let splash = gm_perc_055_splash_cymbal(0.8, frames, rate).unwrap();
        let crash = gm_perc_049_crash_cymbal_1(0.8, frames, rate).unwrap();

        let late_to_early = |buf: &AudioBuffer| -> f64 {
            let ch = buf.channel(0).unwrap();
            let early = rms_slice(&ch[..(0.10 * fs) as usize]);
            let late = rms_slice(&ch[(0.50 * fs) as usize..(1.00 * fs) as usize]);
            assert!(early > 0.0);
            late / early
        };

        let splash_ratio = late_to_early(&splash);
        let crash_ratio = late_to_early(&crash);

        assert!(
            splash_ratio < 0.05 && crash_ratio > splash_ratio * 5.0,
            "expected Splash Cymbal decay ratio ({splash_ratio:.4}) << Crash Cymbal 1 ({crash_ratio:.4})"
        );
    }

    #[test]
    fn cowbell_concentrates_energy_in_two_dominant_modes() {
        let rate = sample_rate();
        let fft_size = 16_384_usize;
        let frames = FrameCount::new(16_384);

        let cowbell = gm_perc_056_cowbell(0.8, frames, rate).unwrap();
        let spec = spectrum(
            &PositionedAudio::new(FramePosition::new(0), cowbell).unwrap(),
            rate,
            0,
            None,
            fft_size,
            AnalysisWindow::PeriodicHann,
        )
        .unwrap();
        let bin_hz = rate.get() as f64 / fft_size as f64;

        let mut total = 0.0_f64;
        let mut mode_low = 0.0_f64;
        let mut mode_high = 0.0_f64;
        for (bin, &mag) in spec.magnitudes.iter().enumerate().skip(1) {
            let hz = bin as f64 * bin_hz;
            let e = mag * mag;
            total += e;
            if (hz - 540.0).abs() <= 25.0 {
                mode_low += e;
            } else if (hz - 805.0).abs() <= 25.0 {
                mode_high += e;
            }
        }
        assert!(total > 0.0);
        let dual_fraction = (mode_low + mode_high) / total;

        assert!(
            dual_fraction > 0.85 && mode_low > total * 0.25 && mode_high > total * 0.15,
            "expected Cowbell two dominant modes near 540/805 Hz ({dual_fraction:.4}) > 0.85 (low={:.4}, high={:.4})",
            mode_low / total,
            mode_high / total
        );
    }

    #[test]
    fn vibraslap_exhibits_many_rattle_onsets_in_tail() {
        let rate = sample_rate();
        let fs = rate.get() as f64;
        let frames = FrameCount::new(72_000); // 1.5 s

        let vibraslap = gm_perc_058_vibraslap(0.8, frames, rate).unwrap();
        let ch = vibraslap.channel(0).unwrap();

        // Measure 5 ms short-window RMS across [0.10 s, 1.25 s) to resolve discrete rattle bursts.
        let hop = (0.005 * fs).round() as usize;
        let tail_start = (0.10 * fs) as usize;
        let tail_end = (1.25 * fs) as usize;
        let env: Vec<f64> = ch[tail_start..tail_end]
            .chunks_exact(hop)
            .map(rms_slice)
            .collect();
        let max_tail = env.iter().copied().fold(0.0_f64, f64::max);
        assert!(max_tail > 0.01);

        let mut onsets = 0_usize;
        for i in 1..env.len().saturating_sub(1) {
            let cur = env[i];
            let prev = env[i - 1];
            let next = env[i + 1];
            if cur > prev * 1.15 && cur >= next && cur > 0.12 * max_tail {
                onsets += 1;
            }
        }

        assert!(
            onsets >= 12,
            "expected Vibraslap tail to exhibit >= 12 distinct rattle onsets, found {onsets}"
        );
    }

    #[test]
    fn all_percussion_series_4_presets_are_bit_deterministic() {
        let rate = sample_rate();
        let frames = FrameCount::new(16_384);
        type PercFn = fn(f64, FrameCount, SampleRate) -> Result<AudioBuffer, GmPresetError>;
        let fns: [PercFn; 8] = [
            gm_perc_059_ride_cymbal_2,
            gm_perc_060_hi_bongo,
            gm_perc_061_low_bongo,
            gm_perc_062_mute_hi_conga,
            gm_perc_063_open_hi_conga,
            gm_perc_064_low_conga,
            gm_perc_065_high_timbale,
            gm_perc_066_low_timbale,
        ];

        for (idx, preset_fn) in fns.into_iter().enumerate() {
            let a = preset_fn(0.8, frames, rate).unwrap();
            let b = preset_fn(0.8, frames, rate).unwrap();
            assert_eq!(
                a, b,
                "Percussion Series 4 index {idx} must be bit-deterministic"
            );
        }
    }

    #[test]
    fn series_4_drums_maintain_expected_pitch_ordering() {
        let rate = sample_rate();
        let fs = rate.get() as f64;
        let frames = FrameCount::new(16_384);

        let measure_fundamental_hz =
            |render_fn: fn(f64, FrameCount, SampleRate) -> Result<AudioBuffer, GmPresetError>,
             lp_hz: f64|
             -> f64 {
                let buf = render_fn(0.8, frames, rate).unwrap();
                let lp = apply_biquad(
                    &buf,
                    BiquadKind::LowPass,
                    lp_hz,
                    core::f64::consts::FRAC_1_SQRT_2,
                    0.0,
                    rate,
                )
                .unwrap();
                let ch = lp.channel(0).unwrap();
                let lo = (0.040 * fs) as usize;
                let hi = (0.150 * fs) as usize;
                let mut crossings = Vec::new();
                for i in lo..hi.saturating_sub(1) {
                    let a = ch[i].to_f64();
                    let b = ch[i + 1].to_f64();
                    if a <= 0.0 && b > 0.0 {
                        let frac = -a / (b - a);
                        crossings.push((i as f64 + frac) / fs);
                    }
                }
                assert!(crossings.len() >= 6);
                let avg_period = (crossings.last().unwrap() - crossings.first().unwrap())
                    / (crossings.len() - 1) as f64;
                1.0 / avg_period
            };

        let hi_bongo = measure_fundamental_hz(gm_perc_060_hi_bongo, 410.0);
        let low_bongo = measure_fundamental_hz(gm_perc_061_low_bongo, 320.0);
        assert!(
            hi_bongo > low_bongo * 1.15,
            "expected Hi Bongo ({hi_bongo:.1} Hz) > Low Bongo ({low_bongo:.1} Hz)"
        );

        let open_hi_conga = measure_fundamental_hz(gm_perc_063_open_hi_conga, 310.0);
        let low_conga = measure_fundamental_hz(gm_perc_064_low_conga, 245.0);
        assert!(
            open_hi_conga > low_conga * 1.15,
            "expected Open Hi Conga ({open_hi_conga:.1} Hz) > Low Conga ({low_conga:.1} Hz)"
        );

        let high_timbale = measure_fundamental_hz(gm_perc_065_high_timbale, 450.0);
        let low_timbale = measure_fundamental_hz(gm_perc_066_low_timbale, 345.0);
        assert!(
            high_timbale > low_timbale * 1.15,
            "expected High Timbale ({high_timbale:.1} Hz) > Low Timbale ({low_timbale:.1} Hz)"
        );
    }

    #[test]
    fn mute_hi_conga_decays_much_faster_than_open_hi_conga() {
        let rate = sample_rate();
        let fs = rate.get() as f64;
        let frames = FrameCount::new(24_000); // 0.5 s

        let muted = gm_perc_062_mute_hi_conga(0.8, frames, rate).unwrap();
        let open = gm_perc_063_open_hi_conga(0.8, frames, rate).unwrap();

        let tail_to_attack = |buf: &AudioBuffer| -> f64 {
            let ch = buf.channel(0).unwrap();
            let early = rms_slice(&ch[..(0.03 * fs) as usize]);
            let tail = rms_slice(&ch[(0.09 * fs) as usize..(0.30 * fs) as usize]);
            assert!(early > 0.0);
            tail / early
        };

        let mute_ratio = tail_to_attack(&muted);
        let open_ratio = tail_to_attack(&open);

        assert!(
            mute_ratio < 0.04 && open_ratio > mute_ratio * 8.0,
            "expected Mute Hi Conga tail ratio ({mute_ratio:.4}) << Open Hi Conga ({open_ratio:.4})"
        );
    }

    #[test]
    fn ride_cymbal_2_has_higher_noise_ratio_than_ride_cymbal_1() {
        let rate = sample_rate();
        let fft_size = 16_384_usize;
        let frames = FrameCount::new(16_384);

        let ride1 = gm_perc_051_ride_cymbal_1(0.8, frames, rate).unwrap();
        let ride2 = gm_perc_059_ride_cymbal_2(0.8, frames, rate).unwrap();

        let ratio1 = continuum_noise_ratio(&ride1, rate, fft_size, 28);
        let ratio2 = continuum_noise_ratio(&ride2, rate, fft_size, 28);

        assert!(
            ratio2 > ratio1 * 1.35,
            "expected Ride Cymbal 2 wash continuum ratio ({ratio2:.4}) >> Ride Cymbal 1 ({ratio1:.4})"
        );
    }

    #[test]
    fn crash_cymbal_1_bloom_raises_mid_high_frequency_energy_over_zero_bloom() {
        let rate = sample_rate();
        let fs = rate.get() as f64;
        let frames = FrameCount::new(48_000); // 1.0 s

        let measure_mid_to_attack_hf_ratio = |buf: &AudioBuffer| -> f64 {
            let hp = apply_biquad(
                buf,
                BiquadKind::HighPass,
                2_000.0,
                core::f64::consts::FRAC_1_SQRT_2,
                0.0,
                rate,
            )
            .unwrap();
            let ch = hp.channel(0).unwrap();
            let attack_hf = rms_slice(&ch[..(0.05 * fs) as usize]);
            let mid_hf = rms_slice(&ch[(0.30 * fs) as usize..(0.60 * fs) as usize]);
            assert!(attack_hf > 0.0);
            mid_hf / attack_hf
        };

        let crash_bloomed = gm_perc_049_crash_cymbal_1(0.8, frames, rate).unwrap();
        let crash_flat = crash_cymbal_1_with_bloom(0.0, 0.8, frames, rate).unwrap();

        let ratio_bloomed = measure_mid_to_attack_hf_ratio(&crash_bloomed);
        let ratio_flat = measure_mid_to_attack_hf_ratio(&crash_flat);

        assert!(
            ratio_bloomed > ratio_flat * 2.0,
            "expected bloomed Crash 1 mid/attack HF ratio ({ratio_bloomed:.4}) >> zero-bloom ({ratio_flat:.4})"
        );
    }

    #[test]
    fn crash_cymbal_1_concentrates_energy_in_4_to_8_khz_over_sub_1khz() {
        let rate = sample_rate();
        let fs = rate.get() as f64;
        let frames = FrameCount::new(48_000);
        let crash = gm_perc_049_crash_cymbal_1(0.8, frames, rate).unwrap();
        let pos = PositionedAudio::new(FramePosition::new(0), crash).unwrap();
        let fft_size = 4_096_usize;
        let spec = spectrum(
            &pos,
            rate,
            0,
            Some(
                functone_core::FrameRange::new(
                    FramePosition::new((0.05 * fs) as i64),
                    FramePosition::new((0.05 * fs) as i64 + fft_size as i64),
                )
                .unwrap(),
            ),
            fft_size,
            AnalysisWindow::PeriodicHann,
        )
        .unwrap();
        let bin_hz = fs / fft_size as f64;

        let mut total_energy = 0.0_f64;
        let mut sub_1k_energy = 0.0_f64;
        let mut mid_4_8k_energy = 0.0_f64;
        for (bin, &mag) in spec.magnitudes.iter().enumerate().skip(1) {
            let hz = bin as f64 * bin_hz;
            let energy = mag * mag;
            total_energy += energy;
            if hz <= 1_000.0 {
                sub_1k_energy += energy;
            }
            if (4_000.0..=8_000.0).contains(&hz) {
                mid_4_8k_energy += energy;
            }
        }

        assert!(total_energy > 0.0);
        let mid_ratio = mid_4_8k_energy / total_energy;
        let low_ratio = sub_1k_energy / total_energy;
        assert!(
            mid_ratio >= 0.25 && mid_ratio > low_ratio * 4.0,
            "expected Crash 1 [0.05s, 0.15s) 4-8kHz ratio ({mid_ratio:.4}) >> <=1kHz ratio ({low_ratio:.4})"
        );
    }

    #[test]
    fn crash_cymbal_1_blooms_spectral_centroid_from_attack_to_mid() {
        let rate = sample_rate();
        let fs = rate.get() as f64;
        let frames = FrameCount::new(48_000);
        let crash = gm_perc_049_crash_cymbal_1(0.8, frames, rate).unwrap();
        let pos = PositionedAudio::new(FramePosition::new(0), crash).unwrap();
        let fft_size = 2_048_usize;
        let bin_hz = fs / fft_size as f64;

        let centroid_at = |start_frame: i64| -> f64 {
            let spec = spectrum(
                &pos,
                rate,
                0,
                Some(
                    functone_core::FrameRange::new(
                        FramePosition::new(start_frame),
                        FramePosition::new(start_frame + fft_size as i64),
                    )
                    .unwrap(),
                ),
                fft_size,
                AnalysisWindow::PeriodicHann,
            )
            .unwrap();
            let mut num = 0.0_f64;
            let mut den = 0.0_f64;
            for (bin, &mag) in spec.magnitudes.iter().enumerate().skip(1) {
                num += (bin as f64 * bin_hz) * mag;
                den += mag;
            }
            assert!(den > 0.0);
            num / den
        };

        let attack_centroid = centroid_at(0);
        let mid_centroid = centroid_at((0.30 * fs) as i64);
        assert!(
            mid_centroid > attack_centroid * 1.10,
            "expected Crash 1 spectral centroid to bloom from attack ({attack_centroid:.1} Hz) to 0.30 s ({mid_centroid:.1} Hz)"
        );
    }

    #[test]
    fn crash_cymbal_1_mid_band_decays_slower_than_top_band() {
        let rate = sample_rate();
        let fs = rate.get() as f64;
        let frames = FrameCount::new(96_000); // 2.0 s
        let crash = gm_perc_049_crash_cymbal_1(0.8, frames, rate).unwrap();

        let band_retention = |lo_hz: f64, hi_hz: f64| -> f64 {
            let hp = apply_biquad(
                &crash,
                BiquadKind::HighPass,
                lo_hz,
                core::f64::consts::FRAC_1_SQRT_2,
                0.0,
                rate,
            )
            .unwrap();
            let bp = apply_biquad(
                &hp,
                BiquadKind::LowPass,
                hi_hz,
                core::f64::consts::FRAC_1_SQRT_2,
                0.0,
                rate,
            )
            .unwrap();
            let ch = bp.channel(0).unwrap();
            let early = rms_slice(&ch[(0.15 * fs) as usize..(0.30 * fs) as usize]);
            let late = rms_slice(&ch[(1.00 * fs) as usize..(1.50 * fs) as usize]);
            assert!(early > 0.0);
            late / early
        };

        let mid_ret = band_retention(2_000.0, 5_000.0);
        let top_ret = band_retention(10_000.0, 20_000.0);
        assert!(
            mid_ret > top_ret * 1.25,
            "expected Crash 1 2-5kHz retention ({mid_ret:.4}) > 10-20kHz retention ({top_ret:.4})"
        );
    }

    #[test]
    fn cymbal_attack_layer_raises_initial_10ms_above_8khz_energy_ratio() {
        let rate = sample_rate();
        let fs = rate.get() as f64;
        let frames = FrameCount::new(16_384);
        let attack_frames = (0.010 * fs) as usize;

        let attack_hf_ratio = |buf: &AudioBuffer| -> f64 {
            let hp = apply_biquad(
                buf,
                BiquadKind::HighPass,
                8_000.0,
                core::f64::consts::FRAC_1_SQRT_2,
                0.0,
                rate,
            )
            .unwrap();
            let total_e: f64 = buf.channel(0).unwrap()[..attack_frames]
                .iter()
                .map(|s| {
                    let v = s.to_f64();
                    v * v
                })
                .sum();
            let hp_e: f64 = hp.channel(0).unwrap()[..attack_frames]
                .iter()
                .map(|s| {
                    let v = s.to_f64();
                    v * v
                })
                .sum();
            assert!(total_e > 0.0);
            hp_e / total_e
        };

        for note in [49_u8, 51, 52, 55, 57, 59] {
            let with_spec = modal_cymbal_spec(note);
            let mut without_spec = with_spec;
            without_spec.stick = None;

            let with_attack = render_modal_cymbal(with_spec, 0.8, frames, rate).unwrap();
            let without_attack = render_modal_cymbal(without_spec, 0.8, frames, rate).unwrap();

            let r_with = attack_hf_ratio(&with_attack);
            let r_without = attack_hf_ratio(&without_attack);
            assert!(
                r_with > r_without * 1.15,
                "expected note {note} initial 10ms >=8kHz ratio with attack ({r_with:.4}) > without ({r_without:.4})"
            );
        }
    }

    #[test]
    fn cymbal_voicing_preserves_brightness_and_attack_ordering() {
        let rate = sample_rate();
        let fs = rate.get() as f64;
        let fft_frames = FrameCount::new(16_384);
        let long_frames = FrameCount::new(48_000); // 1.0 s

        let crash1 = gm_perc_049_crash_cymbal_1(0.8, fft_frames, rate).unwrap();
        let crash2 = gm_perc_057_crash_cymbal_2(0.8, fft_frames, rate).unwrap();
        let china = gm_perc_052_chinese_cymbal(0.8, fft_frames, rate).unwrap();
        let splash_fft = gm_perc_055_splash_cymbal(0.8, fft_frames, rate).unwrap();
        let ride1 = gm_perc_051_ride_cymbal_1(0.8, long_frames, rate).unwrap();
        let ride2 = gm_perc_059_ride_cymbal_2(0.8, long_frames, rate).unwrap();
        let splash = gm_perc_055_splash_cymbal(0.8, long_frames, rate).unwrap();

        let c1 = spectral_centroid_hz(&crash1, rate, 16_384);
        let c2 = spectral_centroid_hz(&crash2, rate, 16_384);
        assert!(
            c2 < c1 * 0.92,
            "expected Crash 2 ({c2:.1} Hz) darker than Crash 1 ({c1:.1} Hz)"
        );

        let attack_to_body = |buf: &AudioBuffer| -> f64 {
            let ch = buf.channel(0).unwrap();
            let atk = rms_slice(&ch[..(0.015 * fs) as usize]);
            let body = rms_slice(&ch[(0.20 * fs) as usize..(0.60 * fs) as usize]);
            assert!(body > 0.0);
            atk / body
        };
        let r1_atk = attack_to_body(&ride1);
        let r2_atk = attack_to_body(&ride2);
        assert!(
            r1_atk > r2_atk * 1.25,
            "expected Ride 1 attack/body ratio ({r1_atk:.4}) > Ride 2 ({r2_atk:.4})"
        );

        let sp_ch = splash.channel(0).unwrap();
        let sp_early = rms_slice(&sp_ch[..(0.05 * fs) as usize]);
        let sp_end = rms_slice(&sp_ch[(0.80 * fs) as usize..]);
        assert!(
            sp_end < sp_early * 0.05,
            "expected Splash to settle within 1.0 s (early={sp_early:.4}, 0.8-1.0s={sp_end:.4})"
        );

        let sp_c = spectral_centroid_hz(&splash_fft, rate, 16_384);
        let ch_c = spectral_centroid_hz(&china, rate, 16_384);
        // With Splash (~6.9 kHz) and dark gong-leaning Chinese (~5.5–5.7 kHz) both
        // matched to empirical FluidR3 centroids (~1.21x ratio), preserve clear
        // >1.25x separation without requiring an exaggerated 1.4x brightness gap.
        assert!(
            sp_c > ch_c * 1.25,
            "expected Splash ({sp_c:.1} Hz) brighter than gong-leaning Chinese ({ch_c:.1} Hz)"
        );
    }

    #[test]
    fn cymbal_low_damping_raises_mid_centroid_and_clears_sub_2khz() {
        let rate = sample_rate();
        let fs = rate.get() as f64;
        let frames = FrameCount::new(48_000); // 1.0 s

        let window_stats = |buf: &AudioBuffer, start_sec: f64, fft_size: usize| -> (f64, f64) {
            let pos = PositionedAudio::new(FramePosition::new(0), buf.clone()).unwrap();
            let start = (start_sec * fs) as i64;
            let spec = spectrum(
                &pos,
                rate,
                0,
                Some(
                    functone_core::FrameRange::new(
                        FramePosition::new(start),
                        FramePosition::new(start + fft_size as i64),
                    )
                    .unwrap(),
                ),
                fft_size,
                AnalysisWindow::PeriodicHann,
            )
            .unwrap();
            let bin_hz = fs / fft_size as f64;
            let mut weighted_mag = 0.0_f64;
            let mut total_mag = 0.0_f64;
            let mut sub_2k_energy = 0.0_f64;
            let mut total_energy = 0.0_f64;
            for (bin, &mag) in spec.magnitudes.iter().enumerate().skip(1) {
                let hz = bin as f64 * bin_hz;
                weighted_mag += hz * mag;
                total_mag += mag;
                let e = mag * mag;
                total_energy += e;
                if hz <= 2_000.0 {
                    sub_2k_energy += e;
                }
            }
            assert!(total_mag > 0.0 && total_energy > 0.0);
            (weighted_mag / total_mag, sub_2k_energy / total_energy)
        };

        // Representatives: Crash 1 (49) and Ride 1 (51) retain >=80% of attack centroid
        // into [0.25 s, 0.45 s) and substantially reduce <=2 kHz mid energy vs low_damping=0.0.
        for note in [49_u8, 51] {
            let spec = modal_cymbal_spec(note);
            let mut baseline_spec = spec;
            baseline_spec.low_damping = 0.0;

            let active = render_modal_cymbal(spec, 0.8, frames, rate).unwrap();
            let baseline = render_modal_cymbal(baseline_spec, 0.8, frames, rate).unwrap();

            let (atk_c, _) = window_stats(&active, 0.0, 2_048);
            let (mid_c, sub2k_active) = window_stats(&active, 0.28, 8_192);
            let (_, sub2k_base) = window_stats(&baseline, 0.28, 8_192);

            assert!(
                mid_c >= atk_c * 0.80,
                "note {note}: expected mid centroid ({mid_c:.1} Hz) >= 80% of attack ({atk_c:.1} Hz)"
            );
            assert!(
                sub2k_active < sub2k_base * 0.65,
                "note {note}: expected mid <=2kHz ratio ({sub2k_active:.4}) < baseline ({sub2k_base:.4})"
            );
        }

        // All 6 cymbals reach elevated empirical mid-window centroids (>= 4.9 kHz)
        // above the prior ~3.0–4.2 kHz plateau.
        let targets = [
            (49_u8, 5_600.0_f64),
            (51_u8, 5_100.0_f64),
            (52_u8, 4_900.0_f64),
            (55_u8, 5_600.0_f64),
            (57_u8, 5_300.0_f64),
            (59_u8, 4_900.0_f64),
        ];
        for (note, min_centroid) in targets {
            let buf = gm_percussion_note(note, 0.8, frames, rate).unwrap();
            let (mid_c, sub2k) = window_stats(&buf, 0.28, 8_192);
            assert!(
                mid_c >= min_centroid,
                "note {note}: expected [0.25, 0.45) centroid ({mid_c:.1} Hz) >= {min_centroid:.1} Hz (sub2k={sub2k:.4})"
            );
        }
    }

    #[test]
    fn ride_bell_mid_2_to_4khz_ratio_exceeds_crash_cymbal_1() {
        let rate = sample_rate();
        let fs = rate.get() as f64;
        let frames = FrameCount::new(48_000); // 1.0 s

        let bell = gm_perc_053_ride_bell(0.8, frames, rate).unwrap();
        let crash1 = gm_perc_049_crash_cymbal_1(0.8, frames, rate).unwrap();

        let band_2_4k_ratio = |buf: &AudioBuffer| -> f64 {
            let pos = PositionedAudio::new(FramePosition::new(0), buf.clone()).unwrap();
            let start = (0.28 * fs) as i64;
            let fft_size = 8_192_usize;
            let spec = spectrum(
                &pos,
                rate,
                0,
                Some(
                    functone_core::FrameRange::new(
                        FramePosition::new(start),
                        FramePosition::new(start + fft_size as i64),
                    )
                    .unwrap(),
                ),
                fft_size,
                AnalysisWindow::PeriodicHann,
            )
            .unwrap();
            let bin_hz = fs / fft_size as f64;
            let mut band = 0.0_f64;
            let mut total = 0.0_f64;
            for (bin, &mag) in spec.magnitudes.iter().enumerate().skip(1) {
                let hz = bin as f64 * bin_hz;
                let e = mag * mag;
                total += e;
                if (2_000.0..=4_000.0).contains(&hz) {
                    band += e;
                }
            }
            assert!(total > 0.0);
            band / total
        };

        let bell_ratio = band_2_4k_ratio(&bell);
        let crash_ratio = band_2_4k_ratio(&crash1);
        assert!(
            bell_ratio > 0.20 && bell_ratio > crash_ratio * 1.4,
            "expected Ride Bell mid 2-4 kHz energy ratio ({bell_ratio:.4}) >> Crash 1 ({crash_ratio:.4})"
        );
    }

    #[test]
    fn ride_bell_shares_ride_cymbal_1_base_frequency_and_cluster_foundation() {
        let ride1_spec = modal_cymbal_spec(51);
        let bell_spec = modal_cymbal_spec(53);

        assert_eq!(bell_spec.base_frequency_hz, ride1_spec.base_frequency_hz);
        assert_eq!(bell_spec.mode_count, ride1_spec.mode_count);
        assert_eq!(bell_spec.cluster_width_hz, ride1_spec.cluster_width_hz);
        assert!(
            !bell_spec.cup_modes.is_empty(),
            "Ride Bell must layer pitched cup partials anchored to shared base frequency"
        );
    }

    #[test]
    fn cymbal_intermodulation_fuses_modes_for_chinese_and_splash() {
        let rate = sample_rate();
        let frames = FrameCount::new(16_384);

        for note in [52_u8, 55] {
            let spec = modal_cymbal_spec(note);
            assert!(
                spec.intermod.is_some(),
                "note {note} must enable oversampled intermodulation"
            );
            let mut linear_spec = spec;
            linear_spec.intermod = None;

            let fused = render_modal_cymbal(spec, 0.8, frames, rate).unwrap();
            let linear = render_modal_cymbal(linear_spec, 0.8, frames, rate).unwrap();
            assert_ne!(
                fused, linear,
                "note {note} nonlinear intermodulation must enrich output waveform"
            );
        }
    }

    #[test]
    fn all_percussion_series_5_presets_are_bit_deterministic() {
        let rate = sample_rate();
        let frames = FrameCount::new(16_384);
        type PercFn = fn(f64, FrameCount, SampleRate) -> Result<AudioBuffer, GmPresetError>;
        let fns: [PercFn; 8] = [
            gm_perc_067_high_agogo,
            gm_perc_068_low_agogo,
            gm_perc_069_cabasa,
            gm_perc_070_maracas,
            gm_perc_071_short_whistle,
            gm_perc_072_long_whistle,
            gm_perc_073_short_guiro,
            gm_perc_074_long_guiro,
        ];

        for (idx, preset_fn) in fns.into_iter().enumerate() {
            let a = preset_fn(0.8, frames, rate).unwrap();
            let b = preset_fn(0.8, frames, rate).unwrap();
            assert_eq!(
                a, b,
                "Percussion Series 5 index {idx} must be bit-deterministic"
            );
        }
    }

    #[test]
    fn high_agogo_has_higher_pitch_than_low_agogo() {
        let rate = sample_rate();
        let fft_size = 16_384_usize;
        let frames = FrameCount::new(16_384);

        let high = gm_perc_067_high_agogo(0.8, frames, rate).unwrap();
        let low = gm_perc_068_low_agogo(0.8, frames, rate).unwrap();

        let dominant_peak_hz = |buf: &AudioBuffer| -> f64 {
            let spec = spectrum(
                &PositionedAudio::new(FramePosition::new(0), buf.clone()).unwrap(),
                rate,
                0,
                None,
                fft_size,
                AnalysisWindow::PeriodicHann,
            )
            .unwrap();
            let bin_hz = rate.get() as f64 / fft_size as f64;
            let (peak_bin, _) = spec
                .magnitudes
                .iter()
                .enumerate()
                .skip(1)
                .filter(|&(b, _)| (b as f64 * bin_hz) < 1_300.0)
                .max_by(|a, b| a.1.total_cmp(b.1))
                .unwrap();
            peak_bin as f64 * bin_hz
        };

        let high_f0 = dominant_peak_hz(&high);
        let low_f0 = dominant_peak_hz(&low);
        let high_centroid = spectral_centroid_hz(&high, rate, fft_size);
        let low_centroid = spectral_centroid_hz(&low, rate, fft_size);

        assert!(
            high_f0 > low_f0 * 1.2 && high_centroid > low_centroid * 1.2,
            "expected High Agogo (f0={high_f0:.1} Hz, centroid={high_centroid:.1} Hz) > Low Agogo (f0={low_f0:.1} Hz, centroid={low_centroid:.1} Hz)"
        );
    }

    #[test]
    fn long_whistle_sustains_much_longer_than_short_whistle() {
        let rate = sample_rate();
        let fs = rate.get() as f64;
        let frames = FrameCount::new(52_800); // 1.1 s

        let short_w = gm_perc_071_short_whistle(0.8, frames, rate).unwrap();
        let long_w = gm_perc_072_long_whistle(0.8, frames, rate).unwrap();

        let measure_late_ratio = |buf: &AudioBuffer| -> (f64, f64) {
            let ch = buf.channel(0).unwrap();
            let early = rms_slice(&ch[(0.02 * fs) as usize..(0.14 * fs) as usize]);
            let late = rms_slice(&ch[(0.35 * fs) as usize..(0.85 * fs) as usize]);
            assert!(early > 0.05);
            (late, late / early)
        };

        let (short_late, short_ratio) = measure_late_ratio(&short_w);
        let (long_late, long_ratio) = measure_late_ratio(&long_w);

        assert!(
            short_late < 1e-4 && long_late > 0.10 && long_ratio > 0.65,
            "expected Short Whistle silent past 0.35 s ({short_late:.6}, ratio={short_ratio:.6}) and Long Whistle sustained ({long_late:.4}, ratio={long_ratio:.4})"
        );
    }

    #[test]
    fn guiros_exhibit_many_scrape_onsets_and_long_lasts_longer_than_short() {
        let rate = sample_rate();
        let fs = rate.get() as f64;
        let frames = FrameCount::new(48_000); // 1.0 s

        let short_g = gm_perc_073_short_guiro(0.8, frames, rate).unwrap();
        let long_g = gm_perc_074_long_guiro(0.8, frames, rate).unwrap();

        let count_onsets = |buf: &AudioBuffer, end_sec: f64| -> usize {
            let ch = buf.channel(0).unwrap();
            let hop = (0.005 * fs).round() as usize;
            let limit = ((end_sec * fs) as usize).min(ch.len());
            let env: Vec<f64> = ch[..limit].chunks_exact(hop).map(rms_slice).collect();
            let max_env = env.iter().copied().fold(0.0_f64, f64::max);
            assert!(max_env > 0.02);
            let mut onsets = 0_usize;
            for i in 0..env.len().saturating_sub(1) {
                let cur = env[i];
                let prev = if i == 0 { 0.0 } else { env[i - 1] };
                let next = env[i + 1];
                if cur > prev * 1.15 && cur >= next && cur > 0.15 * max_env {
                    onsets += 1;
                }
            }
            onsets
        };

        let short_onsets = count_onsets(&short_g, 0.34);
        let long_onsets = count_onsets(&long_g, 0.94);

        let short_tail =
            rms_slice(&short_g.channel(0).unwrap()[(0.45 * fs) as usize..(0.85 * fs) as usize]);
        let long_tail =
            rms_slice(&long_g.channel(0).unwrap()[(0.45 * fs) as usize..(0.85 * fs) as usize]);

        assert!(
            short_onsets >= 7 && long_onsets >= 15 && long_onsets > short_onsets,
            "expected many Guiro scrape onsets: short={short_onsets}, long={long_onsets}"
        );
        assert!(
            short_tail < 1e-4 && long_tail > 0.015,
            "expected Long Guiro to sustain past 0.45 s ({long_tail:.4}) while Short Guiro ends ({short_tail:.6})"
        );
    }

    #[test]
    fn maracas_peaks_later_than_cabasa() {
        let rate = sample_rate();
        let fs = rate.get() as f64;
        let frames = FrameCount::new(24_000); // 0.5 s

        let cabasa = gm_perc_069_cabasa(0.8, frames, rate).unwrap();
        let maracas = gm_perc_070_maracas(0.8, frames, rate).unwrap();

        let rms_peak_time_ms = |buf: &AudioBuffer| -> f64 {
            let ch = buf.channel(0).unwrap();
            let hop = (0.002 * fs).round() as usize; // 2 ms resolution
            let limit = (0.10 * fs) as usize;
            let (best_idx, _) = ch[..limit]
                .chunks_exact(hop)
                .enumerate()
                .map(|(idx, slice)| (idx, rms_slice(slice)))
                .max_by(|a, b| a.1.total_cmp(&b.1))
                .unwrap();
            (best_idx as f64 + 0.5) * 2.0
        };

        let cabasa_peak_ms = rms_peak_time_ms(&cabasa);
        let maracas_peak_ms = rms_peak_time_ms(&maracas);

        assert!(
            cabasa_peak_ms <= 8.0
                && maracas_peak_ms >= 18.0
                && maracas_peak_ms > cabasa_peak_ms + 12.0,
            "expected Maracas peak time ({maracas_peak_ms:.1} ms) >> Cabasa ({cabasa_peak_ms:.1} ms)"
        );
    }

    #[test]
    fn all_percussion_series_6_presets_are_bit_deterministic() {
        let rate = sample_rate();
        let frames = FrameCount::new(16_384);
        type PercFn = fn(f64, FrameCount, SampleRate) -> Result<AudioBuffer, GmPresetError>;
        let fns: [PercFn; 7] = [
            gm_perc_075_claves,
            gm_perc_076_hi_wood_block,
            gm_perc_077_low_wood_block,
            gm_perc_078_mute_cuica,
            gm_perc_079_open_cuica,
            gm_perc_080_mute_triangle,
            gm_perc_081_open_triangle,
        ];

        for (idx, preset_fn) in fns.into_iter().enumerate() {
            let a = preset_fn(0.8, frames, rate).unwrap();
            let b = preset_fn(0.8, frames, rate).unwrap();
            assert_eq!(
                a, b,
                "Percussion Series 6 index {idx} must be bit-deterministic"
            );
        }
    }

    #[test]
    fn open_triangle_decays_much_slower_than_mute_triangle() {
        let rate = sample_rate();
        let fs = rate.get() as f64;
        let frames = FrameCount::new(48_000); // 1.0 s

        let muted = gm_perc_080_mute_triangle(0.8, frames, rate).unwrap();
        let open = gm_perc_081_open_triangle(0.8, frames, rate).unwrap();

        let late_to_early = |buf: &AudioBuffer| -> f64 {
            let ch = buf.channel(0).unwrap();
            let early = rms_slice(&ch[..(0.03 * fs) as usize]);
            let late = rms_slice(&ch[(0.20 * fs) as usize..(0.80 * fs) as usize]);
            assert!(early > 0.0);
            late / early
        };

        let mute_ratio = late_to_early(&muted);
        let open_ratio = late_to_early(&open);

        assert!(
            mute_ratio < 1e-3 && open_ratio > 0.35 && open_ratio > mute_ratio * 200.0,
            "expected Open Triangle decay ratio ({open_ratio:.4}) >> Mute Triangle ({mute_ratio:.6})"
        );
    }

    #[test]
    fn claves_concentrates_nearly_all_energy_within_100ms() {
        let rate = sample_rate();
        let fs = rate.get() as f64;
        let frames = FrameCount::new(19_200); // 0.4 s

        let claves = gm_perc_075_claves(0.8, frames, rate).unwrap();
        let ch = claves.channel(0).unwrap();

        let split_100ms = (0.100 * fs).round() as usize;
        let energy = |slice: &[Sample]| -> f64 {
            slice
                .iter()
                .map(|s| {
                    let v = s.to_f64();
                    v * v
                })
                .sum()
        };

        let early = energy(&ch[..split_100ms]);
        let total = energy(ch);
        assert!(total > 0.0);
        let frac = early / total;

        assert!(
            frac > 0.999,
            "expected Claves energy within first 0.1 s ({frac:.6}) > 99.9%"
        );
    }

    #[test]
    fn open_cuica_has_wider_pitch_excursion_than_mute_cuica() {
        let rate = sample_rate();
        let fs = rate.get() as f64;
        let frames = FrameCount::new(24_000); // 0.5 s

        let mute = gm_perc_078_mute_cuica(0.8, frames, rate).unwrap();
        let open = gm_perc_079_open_cuica(0.8, frames, rate).unwrap();

        // Measure instantaneous pitch span across active frames via zero-crossings in 12 ms hops.
        let measure_inst_freq_span = |buf: &AudioBuffer| -> f64 {
            let lp = apply_biquad(
                buf,
                BiquadKind::LowPass,
                750.0,
                core::f64::consts::FRAC_1_SQRT_2,
                0.0,
                rate,
            )
            .unwrap();
            let ch = lp.channel(0).unwrap();
            let peak_rms = ch
                .chunks_exact((0.012 * fs) as usize)
                .map(rms_slice)
                .fold(0.0_f64, f64::max);
            assert!(peak_rms > 0.01);

            let win = (0.016 * fs) as usize;
            let step = (0.008 * fs) as usize;
            let mut min_hz = f64::INFINITY;
            let mut max_hz = 0.0_f64;

            for start in (0..ch.len().saturating_sub(win)).step_by(step) {
                let slice = &ch[start..start + win];
                if rms_slice(slice) < peak_rms * 0.20 {
                    continue;
                }
                let mut crossings = Vec::new();
                for i in 0..slice.len() - 1 {
                    let a = slice[i].to_f64();
                    let b = slice[i + 1].to_f64();
                    if a <= 0.0 && b > 0.0 {
                        let frac = -a / (b - a);
                        crossings.push((i as f64 + frac) / fs);
                    }
                }
                if crossings.len() >= 3 {
                    let avg_period = (crossings.last().unwrap() - crossings.first().unwrap())
                        / (crossings.len() - 1) as f64;
                    let hz = 1.0 / avg_period;
                    min_hz = min_hz.min(hz);
                    max_hz = max_hz.max(hz);
                }
            }
            assert!(max_hz > min_hz);
            max_hz - min_hz
        };

        let mute_span = measure_inst_freq_span(&mute);
        let open_span = measure_inst_freq_span(&open);

        assert!(
            open_span > mute_span * 2.0 && open_span > 180.0,
            "expected Open Cuica instantaneous pitch excursion ({open_span:.1} Hz) >> Mute Cuica ({mute_span:.1} Hz)"
        );
    }

    #[test]
    fn hi_wood_block_resonates_higher_than_low_wood_block() {
        let rate = sample_rate();
        let fft_size = 16_384_usize;
        let frames = FrameCount::new(16_384);

        let hi = gm_perc_076_hi_wood_block(0.8, frames, rate).unwrap();
        let lo = gm_perc_077_low_wood_block(0.8, frames, rate).unwrap();

        let peak_hz = |buf: &AudioBuffer| -> f64 {
            let spec = spectrum(
                &PositionedAudio::new(FramePosition::new(0), buf.clone()).unwrap(),
                rate,
                0,
                None,
                fft_size,
                AnalysisWindow::PeriodicHann,
            )
            .unwrap();
            let bin_hz = rate.get() as f64 / fft_size as f64;
            let (bin, _) = spec
                .magnitudes
                .iter()
                .enumerate()
                .skip(1)
                .max_by(|a, b| a.1.total_cmp(b.1))
                .unwrap();
            bin as f64 * bin_hz
        };

        let hi_hz = peak_hz(&hi);
        let lo_hz = peak_hz(&lo);

        assert!(
            hi_hz > 1_100.0 && lo_hz > 720.0 && lo_hz < 880.0 && hi_hz > lo_hz * 1.35,
            "expected Hi Wood Block resonance ({hi_hz:.1} Hz) >> Low Wood Block ({lo_hz:.1} Hz)"
        );
    }

    #[test]
    fn percussion_dispatcher_matches_direct_voices_and_rejects_out_of_range_notes() {
        let rate = sample_rate();
        let frames = FrameCount::new(12_000);

        assert_eq!(
            gm_percussion_note(35, 0.8, frames, rate).unwrap(),
            gm_perc_035_acoustic_bass_drum(0.8, frames, rate).unwrap()
        );
        assert_eq!(
            gm_percussion_note(49, 0.8, frames, rate).unwrap(),
            gm_perc_049_crash_cymbal_1(0.8, frames, rate).unwrap()
        );
        assert_eq!(
            gm_percussion_note(81, 0.8, frames, rate).unwrap(),
            gm_perc_081_open_triangle(0.8, frames, rate).unwrap()
        );

        assert_eq!(
            gm_percussion_note(34, 0.8, frames, rate),
            Err(GmPresetError::InvalidPercussionNote)
        );
        assert_eq!(
            gm_percussion_note(82, 0.8, frames, rate),
            Err(GmPresetError::InvalidPercussionNote)
        );
    }
}
