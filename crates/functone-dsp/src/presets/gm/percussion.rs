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

/// GM Drum Note 49: **Crash Cymbal 1**.
///
/// # Reference frequency & acoustic target
/// Large 18" hammered bronze crash cymbal: explosive broadband metallic wash
/// coupled to a dense swarm of **inharmonic cymbal partials** (`980–7740 Hz`)
/// ringing with a long `2–3 s` shimmer tail (`damping = 1.45–2.6 s^-1`).
///
/// # Synthesis rationale
/// - **Broadband bronze wash**: deterministic [`white_noise`] (`seed = 2049`)
///   passed through a `2.8 kHz` `HighPass` filter and `+3.5 dB @ 6.2 kHz`
///   shimmer peak (`1.65 s^-1` exponential decay -> `T60 ≈ 4.2 s`).
/// - **Inharmonic partial swarm**: `8` dense bronze plate modes (`980, 1490,
///   2115, 2940, 3810, 4920, 6180, 7740 Hz`, `1.45..2.6 s^-1`) plus a brisk
///   wooden stick attack (`5.4 kHz` [`noise_band`], `seed = 3049`).
pub fn gm_perc_049_crash_cymbal_1(
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_percussion(velocity)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    let nyquist = sample_rate.get() as f64 / 2.0;

    let white = seeded_unit_white_noise(2_049, frames)?;
    let hp = apply_biquad(
        &white,
        BiquadKind::HighPass,
        2_800.0_f64.min(nyquist * 0.68),
        core::f64::consts::FRAC_1_SQRT_2,
        0.0,
        sample_rate,
    )?;
    let eq = apply_biquad(
        &hp,
        BiquadKind::Peaking,
        6_200.0_f64.min(nyquist * 0.74),
        1.1,
        3.5,
        sample_rate,
    )?;
    let crash_env = exp_attack_decay_envelope(frames, sample_rate, 0.004, 1.65)?;
    let wash = control_gain(&eq, FramePosition::new(0), &crash_env)
        .map_err(|_| GmPresetError::DspFailure)?;

    let mut layers = vec![(wash, 0.52 * velocity)];
    const CRASH_MODES: [(f64, f64, f64); 8] = [
        (980.0, 1.45, 0.065),
        (1_490.0, 1.60, 0.060),
        (2_115.0, 1.75, 0.055),
        (2_940.0, 1.90, 0.055),
        (3_810.0, 2.05, 0.050),
        (4_920.0, 2.20, 0.045),
        (6_180.0, 2.40, 0.040),
        (7_740.0, 2.60, 0.035),
    ];
    for (hz, damping, amp) in CRASH_MODES {
        if hz < nyquist * 0.92 {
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

    let bow_hit = noise_band(NoiseBandSpec {
        center_frequency_hz: 5_400.0_f64.min(nyquist * 0.72),
        q: 1.2,
        damping_rate_per_second: 32.0,
        seed: 3_049,
        amplitude: sample_from_f64(0.18 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;
    layers.push((bow_hit, 1.0));

    mix_mono(&layers)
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
}
