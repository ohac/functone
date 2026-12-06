//! General MIDI Level 1 Drum Kit (Channel 10) presets: Series 1 (Notes 35–42).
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
    sample_from_f64, silence_if_empty_or_zero,
};
use crate::{
    BiquadKind, BiquadSpec, ChirpletSpec, ControlSignal, DampedSineSpec, ImpulseAtomSpec,
    NoiseBandSpec, ResonatorBankSpec, ResonatorMode, WaveshaperKind, WaveshaperSpec, biquad,
    chirplet, control_gain, damped_sine, impulse_atom, mix, noise_band, resonator_bank, waveshaper,
    white_noise,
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

    let body = render_pitch_drop_body(
        158.0,
        110.0,
        0.060,
        5.4,
        0.62 * velocity,
        frames,
        sample_rate,
    )?;

    let mode_2 = damped_sine(DampedSineSpec {
        frequency_hz: 174.0,
        damping_rate_per_second: 11.0,
        amplitude: sample_from_f64(0.18 * velocity)?,
        phase_cycles: 0.0,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;

    let mode_3 = damped_sine(DampedSineSpec {
        frequency_hz: 235.0,
        damping_rate_per_second: 17.0,
        amplitude: sample_from_f64(0.10 * velocity)?,
        phase_cycles: 0.0,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;

    let stick = noise_band(NoiseBandSpec {
        center_frequency_hz: 420.0,
        q: 1.2,
        damping_rate_per_second: 80.0,
        seed: 2_041,
        amplitude: sample_from_f64(0.14 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;

    mix_mono(&[(body, 1.0), (mode_2, 1.0), (mode_3, 1.0), (stick, 1.0)])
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

#[cfg(test)]
mod tests {
    use super::super::test_helpers::{rms_slice, sample_rate, spectral_centroid_hz};
    use super::*;
    use crate::analysis::{AnalysisWindow, spectrum};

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
}
