//! General MIDI Series 16: Sound Effects family (Programs 121–128).
//!
//! Completes the 128-program General MIDI Level 1 catalog with acoustic,
//! environmental, mechanical, and percussive sound effects (`Guitar Fret Noise`
//! through `Gunshot`).
//!
//! Each sound effect documents how `frequency_hz` biases its center resonance,
//! pitch range, or boom fundamental, and all noise generation and event
//! scheduling use explicit deterministic seeds so identical inputs always
//! produce bit-identical [`AudioBuffer`] outputs.

use super::{
    GmPresetError, attack_sustain_release_envelope, exp_attack_decay_envelope, mix_mono,
    sample_from_f64, silence_if_empty_or_zero, validate_note,
};
use crate::{
    BiquadKind, BiquadSpec, ChirpletSpec, ControlSignal, DampedSineSpec, ExpChirpletSpec, FmSpec,
    ImpulseAtomSpec, NoiseBandSpec, ResonatorBankSpec, ResonatorMode, biquad, chirplet,
    control_gain, damped_sine, exp_chirplet, fm_with_amplitude, impulse_atom, mix, noise_band,
    resonator_bank, white_noise,
};
use functone_core::{AudioBuffer, FrameCount, FramePosition, PositionedAudio, Sample, SampleRate};

/// Deterministic SplitMix64 generator for portable, repeatable event layouts.
#[derive(Clone, Copy)]
struct DeterministicRng {
    state: u64,
}

impl DeterministicRng {
    const fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn next_unit_f64(&mut self) -> f64 {
        const INV_2_53: f64 = 1.0 / ((1_u64 << 53) as f64);
        ((self.next_u64() >> 11) as f64) * INV_2_53
    }

    fn range_f64(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * self.next_unit_f64()
    }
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

/// Mixes positioned mono events clipped cleanly into `[0, frames)`.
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

/// GM Program 121: **Guitar Fret Noise**.
///
/// # Meaning of `frequency_hz`
/// Biases the wound-string fret slide center band within
/// `[1.2 kHz, 3.6 kHz]`: higher `frequency_hz` produces a thinner, treble-string
/// squeak while lower `frequency_hz` shifts toward a thicker bass-wound slide.
///
/// # Target effect characteristics
/// Short (`~0.25–0.35 s`) steel-string finger slide squeak with a sweeping
/// band-passed friction pitch and subtle metallic fret-winding grain.
///
/// # Synthesis rationale
/// Feeds deterministic seeded [`white_noise`] (`seed = 1121`) through a
/// time-varying [`biquad`] `BandPass` filter (`Q = 3.0`) whose center glides
/// across `[0.80 * center -> 1.45 * center -> 1.10 * center]` over `0.30 s`,
/// shaped by a brisk `0.28 s` scrape envelope (`4 ms` attack, `10.5 s^-1`
/// exponential decay, clean `25 ms` tail fade) plus subtle metallic winding
/// resonance (`resonator_bank`, `18%` blend).
pub fn gm_121_guitar_fret_noise(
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
    let rate = sample_rate.get() as f64;
    let nyquist = rate / 2.0;

    let base_center = (1_050.0 + 3.2 * frequency_hz)
        .clamp(1_200.0, 3_600.0)
        .min(nyquist * 0.55);

    let white = seeded_unit_white_noise(1_121, frames)?;
    let positioned =
        PositionedAudio::new(FramePosition::new(0), white).ok_or(GmPresetError::Allocation)?;

    // Sweep band-pass center frequency smoothly across the ~0.30 s finger slide.
    let mut sweep_hz = Vec::with_capacity(len);
    for n in 0..len {
        let t = n as f64 / rate;
        let u = (t / 0.30).clamp(0.0, 1.0);
        let curve = 0.80 + 0.65 * (core::f64::consts::PI * u * 0.85).sin();
        sweep_hz.push((base_center * curve).clamp(200.0, nyquist * 0.78));
    }
    let freq_ctrl = ControlSignal::samples(FramePosition::new(0), sweep_hz)
        .map_err(|_| GmPresetError::DspFailure)?;
    let q = ControlSignal::constant(3.0).map_err(|_| GmPresetError::DspFailure)?;
    let gain_db = ControlSignal::constant(0.0).map_err(|_| GmPresetError::DspFailure)?;
    let slope = ControlSignal::constant(1.0).map_err(|_| GmPresetError::DspFailure)?;
    let swept = biquad(
        &positioned,
        &freq_ctrl,
        &q,
        &gain_db,
        &slope,
        BiquadSpec {
            kind: BiquadKind::BandPass,
            sample_rate,
        },
    )
    .map_err(|_| GmPresetError::DspFailure)?;

    let burst_env = exp_attack_decay_envelope(frames, sample_rate, 0.004, 10.5)?;
    let tail_fade = attack_sustain_release_envelope(frames, sample_rate, 0.0, 1.0, 0.025)?;
    let shaped = control_gain(swept.buffer(), FramePosition::new(0), &burst_env)
        .map_err(|_| GmPresetError::DspFailure)?;
    let burst = control_gain(&shaped, FramePosition::new(0), &tail_fade)
        .map_err(|_| GmPresetError::DspFailure)?;

    let modes: Vec<ResonatorMode> = [
        (base_center * 0.92, 65.0, 0.38),
        (base_center * 1.38, 85.0, 0.28),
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
    let metallic = if modes.is_empty() {
        burst
    } else {
        let res = resonator_bank(&burst, &ResonatorBankSpec { modes, sample_rate })
            .map_err(|_| GmPresetError::DspFailure)?;
        mix_mono(&[(burst, 0.82), (res, 0.18)])?
    };

    mix_mono(&[(metallic, 0.88 * velocity)])
}

/// GM Program 122: **Breath Noise**.
///
/// # Meaning of `frequency_hz`
/// Sets the oral-cavity air formant center via `(3.2 * frequency_hz).clamp(
/// 750.0, 2_800.0)` while pairing with a gentle upper lip-air band.
///
/// # Target effect characteristics
/// Soft, warm, intimate human exhale / flute-like breath wash with a slow,
/// gentle amplitude swell and smooth release.
///
/// # Synthesis rationale
/// Combines two deterministic seeded [`noise_band`] sources (`1122` for warm
/// throat/chest breath at `Q = 1.4` and `2122` for soft high lip air at `Q =
/// 1.1`), wrapped in a slow physical-seconds swell (`0.38 s` attack, curve
/// `1.45`, `0.10 s` click-free release).
pub fn gm_122_breath_noise(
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

    let body_air = noise_band(NoiseBandSpec {
        center_frequency_hz: (3.2 * frequency_hz).clamp(750.0, (nyquist * 0.65).min(2_800.0)),
        q: 1.4,
        damping_rate_per_second: 0.0,
        seed: 1_122,
        amplitude: sample_from_f64(0.42 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;

    let lip_air = noise_band(NoiseBandSpec {
        center_frequency_hz: (6.5 * frequency_hz).clamp(2_200.0, (nyquist * 0.76).min(4_800.0)),
        q: 1.1,
        damping_rate_per_second: 0.0,
        seed: 2_122,
        amplitude: sample_from_f64(0.20 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;

    let combined = mix_mono(&[(body_air, 1.0), (lip_air, 1.0)])?;
    let swell = attack_sustain_release_envelope(frames, sample_rate, 0.38, 1.45, 0.10)?;
    control_gain(&combined, FramePosition::new(0), &swell).map_err(|_| GmPresetError::DspFailure)
}

/// Wave swell period in seconds used by [`gm_123_seashore`].
pub(crate) const SEASHORE_WAVE_PERIOD_SECONDS: f64 = 2.2;

/// GM Program 123: **Seashore**.
///
/// # Meaning of `frequency_hz`
/// Adjusts the surf-foam low-pass brightness cutoff via
/// `(4.0 * frequency_hz).clamp(1_200.0, 3_600.0)` while preserving a deep
/// low-frequency ocean rumble bed underneath.
///
/// # Target effect characteristics
/// Rolling ocean waves washing ashore and receding rhythmically every `2.2 s`,
/// combining deep low-passed surf rumble with brighter crashing sea-foam swells.
///
/// # Synthesis rationale
/// Filters two independent deterministic [`white_noise`] streams (`1123` deep
/// surf via `720 Hz` low-pass, `2123` sea foam via `1.2–3.6 kHz` low-pass),
/// modulating both with multi-second cyclic wave envelopes (`2.2 s` period,
/// peaks around `1.1 s`, `3.3 s`, `5.5 s`) so multiple distinct wave crests
/// emerge across multi-second renders while remaining non-silent on brief notes.
pub fn gm_123_seashore(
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
    let rate = sample_rate.get() as f64;
    let nyquist = rate / 2.0;

    let deep_raw = seeded_unit_white_noise(1_123, frames)?;
    let deep_surf = apply_biquad(
        &deep_raw,
        BiquadKind::LowPass,
        720.0_f64.min(nyquist * 0.60),
        core::f64::consts::FRAC_1_SQRT_2,
        0.0,
        sample_rate,
    )?;

    let foam_raw = seeded_unit_white_noise(2_123, frames)?;
    let foam_cutoff = (4.0 * frequency_hz).clamp(1_200.0, (nyquist * 0.72).min(3_600.0));
    let foam_surf = apply_biquad(
        &foam_raw,
        BiquadKind::LowPass,
        foam_cutoff,
        core::f64::consts::FRAC_1_SQRT_2,
        0.0,
        sample_rate,
    )?;

    // Multi-second ocean swell envelope: 2.2 s period so troughs & crests repeat clearly.
    let mut deep_env_vals = Vec::with_capacity(len);
    let mut foam_env_vals = Vec::with_capacity(len);
    for n in 0..len {
        let t = n as f64 / rate;
        let phase_foam = core::f64::consts::TAU * t / SEASHORE_WAVE_PERIOD_SECONDS;
        let phase_deep = phase_foam - 0.35;
        let wave_foam = 0.5 * (1.0 - phase_foam.cos());
        let wave_deep = 0.5 * (1.0 - phase_deep.cos());
        foam_env_vals.push(0.10 + 0.90 * wave_foam.powf(1.6));
        deep_env_vals.push(0.22 + 0.78 * wave_deep.powf(1.2));
    }
    let deep_ctrl = ControlSignal::samples(FramePosition::new(0), deep_env_vals)
        .map_err(|_| GmPresetError::DspFailure)?;
    let foam_ctrl = ControlSignal::samples(FramePosition::new(0), foam_env_vals)
        .map_err(|_| GmPresetError::DspFailure)?;

    let deep = control_gain(&deep_surf, FramePosition::new(0), &deep_ctrl)
        .map_err(|_| GmPresetError::DspFailure)?;
    let foam = control_gain(&foam_surf, FramePosition::new(0), &foam_ctrl)
        .map_err(|_| GmPresetError::DspFailure)?;

    let surf = mix_mono(&[(deep, 0.38 * velocity), (foam, 0.36 * velocity)])?;
    let fade = attack_sustain_release_envelope(frames, sample_rate, 0.040, 1.0, 0.050)?;
    control_gain(&surf, FramePosition::new(0), &fade).map_err(|_| GmPresetError::DspFailure)
}

/// GM Program 124: **Bird Tweet**.
///
/// # Meaning of `frequency_hz`
/// Gently shifts the songbird whistle center inside the natural `2.0–4.0 kHz`
/// avian vocal range via `pitch_scale = (frequency_hz / 440.0).clamp(0.85,
/// 1.20)`.
///
/// # Target effect characteristics
/// Playful sequence of high (`2–4 kHz`) melodic songbird chirps separated by
/// distinct quiet pauses.
///
/// # Synthesis rationale
/// Schedules deterministic [`exp_chirplet`] songbird whistles (each `48–78 ms`
/// long, sweeping across `2.0–4.0 kHz` with gentle amplitude fading and clean
/// `5 ms` edges) at deterministic intervals (`~210 ms` spacing from a
/// SplitMix64 generator, starting at `t = 5 ms`) so every chirp is separated by
/// an unambiguous ~`120–150 ms` silent gap.
pub fn gm_124_bird_tweet(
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
    let rate = sample_rate.get() as f64;
    let nyquist = rate / 2.0;
    let pitch_scale = (frequency_hz / 440.0).clamp(0.85, 1.20);

    // Deterministic songbird chirp templates inside 2.0–4.0 kHz:
    // (start_hz, end_hz, dur_seconds, damping)
    const MOTIFS: [(f64, f64, f64, f64); 5] = [
        (2_250.0, 3_850.0, 0.062, 6.0),
        (3_650.0, 2_350.0, 0.055, 7.5),
        (2_500.0, 3_950.0, 0.070, 5.5),
        (3_900.0, 2_700.0, 0.050, 8.0),
        (2_100.0, 3_400.0, 0.068, 6.5),
    ];

    let mut rng = DeterministicRng::new(0x0124_4249_5244);
    let mut events = Vec::new();
    let mut cursor_sec = 0.005_f64;

    while (cursor_sec * rate) < len as f64 && events.len() < 32 {
        let idx = (rng.next_u64() as usize) % MOTIFS.len();
        let (base_start, base_end, dur_sec, damping) = MOTIFS[idx];
        let start_hz = (base_start * pitch_scale).clamp(1_600.0, nyquist * 0.88);
        let end_hz = (base_end * pitch_scale).clamp(1_600.0, nyquist * 0.88);
        let offset = (cursor_sec * rate).round() as i64;
        let chirp_frames = ((dur_sec * rate).round().max(16.0) as u64)
            .min(frames.get().saturating_sub(offset as u64));

        if chirp_frames >= 16 {
            let amp = sample_from_f64(rng.range_f64(0.55, 0.72) * velocity)?;
            let raw = exp_chirplet(ExpChirpletSpec {
                start_frequency_hz: start_hz,
                end_frequency_hz: end_hz,
                damping_rate_per_second: damping,
                amplitude: amp,
                phase_cycles: 0.0,
                frames: FrameCount::new(chirp_frames),
                sample_rate,
            })
            .map_err(|_| GmPresetError::DspFailure)?;
            let env = attack_sustain_release_envelope(
                FrameCount::new(chirp_frames),
                sample_rate,
                0.005,
                1.0,
                0.008,
            )?;
            let chirp = control_gain(&raw, FramePosition::new(0), &env)
                .map_err(|_| GmPresetError::DspFailure)?;
            events.push((offset, chirp, 1.0));
        }

        // Deterministic silent breathing gap (~120–165 ms) between chirps.
        cursor_sec += dur_sec + rng.range_f64(0.120, 0.165);
    }

    mix_positioned_to_len(&events, frames)
}

/// Active ring duration and full ring/silence cycle period in seconds for [`gm_125_telephone_ring`].
pub(crate) const TELEPHONE_RING_ACTIVE_SECONDS: f64 = 0.45;
pub(crate) const TELEPHONE_RING_CYCLE_SECONDS: f64 = 0.90;

/// GM Program 125: **Telephone Ring**.
///
/// # Meaning of `frequency_hz`
/// Subtly colors the dual brass bell dome carrier pitch via
/// `(680.0 + 0.55 * frequency_hz).clamp(620.0, 1_100.0)` so the mechanical
/// telephone bell keeps its unmistakable classic ring register.
///
/// # Target effect characteristics
/// Vintage electromechanical rotary telephone double-bell ringer cycling between
/// bright `20 Hz` clapper-struck FM bell bursts (`0.45 s` active ring) and
/// complete silent pauses (`0.45 s` off, total cycle `0.90 s`; short `frames`
/// stop cleanly mid-pattern).
///
/// # Synthesis rationale
/// Generates continuous shimmering metallic bell chimes via [`fm_with_amplitude`]
/// (`1 : √2` carrier/modulator ratio + `1.53 * carrier` upper bell dome),
/// gated by a `20 Hz` hammer-rebound envelope during active `[0.00, 0.45 s)`
/// ring windows and strictly zero during `[0.45, 0.90 s)` pauses.
pub fn gm_125_telephone_ring(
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
    let rate = sample_rate.get() as f64;
    let nyquist = rate / 2.0;

    let bell_hz = (680.0 + 0.55 * frequency_hz)
        .clamp(620.0, 1_100.0)
        .min(nyquist * 0.42);
    let mod_hz = (core::f64::consts::SQRT_2 * bell_hz).min(nyquist * 0.85);
    let mod_buf = damped_sine(DampedSineSpec {
        frequency_hz: mod_hz,
        damping_rate_per_second: 0.0,
        amplitude: Sample::ONE,
        phase_cycles: 0.0,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;
    let mod_ctrl = ControlSignal::samples(
        FramePosition::new(0),
        mod_buf
            .channel(0)
            .unwrap()
            .iter()
            .map(|s| s.to_f64())
            .collect(),
    )
    .map_err(|_| GmPresetError::DspFailure)?;

    // Build 20 Hz hammer-strike ring cadence gating: 0.45 s active / 0.45 s silent.
    let mut ring_gate = Vec::with_capacity(len);
    for n in 0..len {
        let t = n as f64 / rate;
        let cycle_t = t % TELEPHONE_RING_CYCLE_SECONDS;
        let g = if cycle_t < TELEPHONE_RING_ACTIVE_SECONDS {
            let trill_phase = (cycle_t * 20.0).fract();
            // Crisp 20 Hz hammer rebound shape; smooth 4 ms fade at active boundaries.
            let hammer = 0.28 + 0.72 * (-4.5 * trill_phase).exp();
            let edge_in = (cycle_t / 0.004).min(1.0);
            let edge_out = ((TELEPHONE_RING_ACTIVE_SECONDS - cycle_t) / 0.004).min(1.0);
            hammer * edge_in * edge_out
        } else {
            0.0
        };
        ring_gate.push(g);
    }
    let gate_ctrl = ControlSignal::samples(FramePosition::new(0), ring_gate)
        .map_err(|_| GmPresetError::DspFailure)?;

    let dev_a = (0.85 * bell_hz).min((nyquist - bell_hz) * 0.85).max(0.0);
    let bell_a = fm_with_amplitude(
        &FmSpec {
            carrier_hz: bell_hz,
            deviation_hz: dev_a,
            amplitude: sample_from_f64(0.46 * velocity)?,
            phase_cycles: 0.0,
            frames,
            sample_rate,
        },
        &mod_ctrl,
        &gate_ctrl,
    )
    .map_err(|_| GmPresetError::DspFailure)?;

    let bell_b_hz = (1.53 * bell_hz).min(nyquist * 0.72);
    let dev_b = (0.70 * bell_b_hz)
        .min((nyquist - bell_b_hz) * 0.85)
        .max(0.0);
    let bell_b = fm_with_amplitude(
        &FmSpec {
            carrier_hz: bell_b_hz,
            deviation_hz: dev_b,
            amplitude: sample_from_f64(0.28 * velocity)?,
            phase_cycles: 0.21,
            frames,
            sample_rate,
        },
        &mod_ctrl,
        &gate_ctrl,
    )
    .map_err(|_| GmPresetError::DspFailure)?;

    let combined = mix_mono(&[(bell_a, 1.0), (bell_b, 1.0)])?;
    let fade = attack_sustain_release_envelope(frames, sample_rate, 0.002, 1.0, 0.008)?;
    control_gain(&combined, FramePosition::new(0), &fade).map_err(|_| GmPresetError::DspFailure)
}

/// GM Program 126: **Helicopter**.
///
/// # Meaning of `frequency_hz`
/// Serves as the low baseline engine-thump reference (`(0.25 * frequency_hz)
/// .clamp(38.0, 110.0)`), keeping the rotor chest thump authentically sub-bass
/// across the keyboard.
///
/// # Target effect characteristics
/// Rhythmic *wop-wop-wop* twin-blade helicopter hover combining deep low-pass
/// air thump and engine rumble chopped periodically at `~10.5 Hz`.
///
/// # Synthesis rationale
/// Layers dark low-passed air noise ([`noise_band`] `135 Hz`, `Q = 0.70`,
/// `seed = 1126`), upper blade-tip air chop (`720 Hz`, `Q = 0.9`, `seed =
/// 2126`), and a low engine fundamental + octave [`damped_sine`] (`38–110 Hz`),
/// pulsed strongly at `10.5 Hz` via a skewed rotor-chop gate (`0.14 + 0.86 *
/// pulse^3.0`) and wrapped in a click-free `55 ms` / `45 ms` ASR fade.
pub fn gm_126_helicopter(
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
    let rate = sample_rate.get() as f64;
    let nyquist = rate / 2.0;

    let engine_hz = (0.25 * frequency_hz).clamp(38.0, 110.0).min(nyquist * 0.45);

    let sub_thump = damped_sine(DampedSineSpec {
        frequency_hz: engine_hz,
        damping_rate_per_second: 0.0,
        amplitude: sample_from_f64(0.32 * velocity)?,
        phase_cycles: 0.0,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;
    let sub_harm = damped_sine(DampedSineSpec {
        frequency_hz: (2.0 * engine_hz).min(nyquist * 0.8),
        damping_rate_per_second: 0.0,
        amplitude: sample_from_f64(0.16 * velocity)?,
        phase_cycles: 0.25,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;

    let low_air = noise_band(NoiseBandSpec {
        center_frequency_hz: (1.8 * engine_hz).clamp(90.0, nyquist * 0.55),
        q: 0.70,
        damping_rate_per_second: 0.0,
        seed: 1_126,
        amplitude: sample_from_f64(0.54 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;
    let chop_air = noise_band(NoiseBandSpec {
        center_frequency_hz: 720.0_f64.min(nyquist * 0.70),
        q: 0.90,
        damping_rate_per_second: 0.0,
        seed: 2_126,
        amplitude: sample_from_f64(0.18 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;

    let raw_rotor = mix_mono(&[
        (sub_thump, 1.0),
        (sub_harm, 1.0),
        (low_air, 1.0),
        (chop_air, 1.0),
    ])?;

    // Strong ~10.5 Hz main-rotor blade-pass chop modulation.
    let mut rotor_gate = Vec::with_capacity(len);
    for n in 0..len {
        let t = n as f64 / rate;
        let pulse = 0.5 + 0.5 * (core::f64::consts::TAU * 10.5 * t).sin();
        rotor_gate.push(0.14 + 0.86 * pulse.powi(3));
    }
    let gate_ctrl = ControlSignal::samples(FramePosition::new(0), rotor_gate)
        .map_err(|_| GmPresetError::DspFailure)?;
    let chopped = control_gain(&raw_rotor, FramePosition::new(0), &gate_ctrl)
        .map_err(|_| GmPresetError::DspFailure)?;

    let env = attack_sustain_release_envelope(frames, sample_rate, 0.055, 1.1, 0.045)?;
    control_gain(&chopped, FramePosition::new(0), &env).map_err(|_| GmPresetError::DspFailure)
}

/// GM Program 127: **Applause**.
///
/// # Meaning of `frequency_hz`
/// Shifts the mean center frequency of individual band-passed hand claps via
/// `(3.5 * frequency_hz).clamp(950.0, 2_200.0)` so lower pitches evoke a
/// larger, warmer hall crowd while higher pitches brighten the palm snaps.
///
/// # Target effect characteristics
/// Crowd applause built from many overlapping deterministic hand-clap bursts
/// whose arrival density waxes and wanes organically over a light audience
/// room murmur.
///
/// # Synthesis rationale
/// Uses SplitMix64 (`0x0127_4150_504C`) to schedule crisp band-passed noise
/// claps (`Q = 1.1..1.9`, fast decay `45..78 s^-1`, duration `~55 ms`, with
/// density modulated by `1.4 Hz` crowd-wave ebb and flow) layered over a quiet
/// steady crowd bed (`noise_band`, `1.2 kHz`, `seed = 1127`, `0.06 * velocity`)
/// so `velocity` remains strictly monotonic even on short buffers.
pub fn gm_127_applause(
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
    let rate = sample_rate.get() as f64;
    let nyquist = rate / 2.0;
    let base_clap_hz = (3.5 * frequency_hz)
        .clamp(950.0, 2_200.0)
        .min(nyquist * 0.60);

    // Subtle background room murmur.
    let room_bed = noise_band(NoiseBandSpec {
        center_frequency_hz: 1_200.0_f64.min(nyquist * 0.72),
        q: 0.75,
        damping_rate_per_second: 0.0,
        seed: 1_127,
        amplitude: sample_from_f64(0.055 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;
    let mut events = vec![(0_i64, room_bed, 1.0)];

    // Deterministic hand-clap bursts with varying arrival density (dense/sparse clusters).
    let mut rng = DeterministicRng::new(0x0127_4150_504C);
    let mut cursor_sec = 0.004_f64;
    let mut clap_idx = 0_u64;

    while (cursor_sec * rate) < len as f64 && clap_idx < 140 {
        let offset = (cursor_sec * rate).round() as i64;
        let clap_dur = rng.range_f64(0.045, 0.070);
        let clap_frames = ((clap_dur * rate).round().max(16.0) as u64)
            .min(frames.get().saturating_sub(offset as u64));

        if clap_frames >= 16 {
            let clap_hz = (base_clap_hz * rng.range_f64(0.70, 1.65)).clamp(500.0, nyquist * 0.75);
            let q = rng.range_f64(1.1, 1.9);
            let damping = rng.range_f64(48.0, 78.0);
            let clap_amp = rng.range_f64(0.24, 0.46) * velocity;

            let raw_clap = noise_band(NoiseBandSpec {
                center_frequency_hz: clap_hz,
                q,
                damping_rate_per_second: damping,
                seed: 2_000_u64 + clap_idx,
                amplitude: sample_from_f64(clap_amp)?,
                frames: FrameCount::new(clap_frames),
                sample_rate,
            })
            .map_err(|_| GmPresetError::DspFailure)?;
            let clap_env = attack_sustain_release_envelope(
                FrameCount::new(clap_frames),
                sample_rate,
                0.002,
                1.0,
                0.010,
            )?;
            let clap = control_gain(&raw_clap, FramePosition::new(0), &clap_env)
                .map_err(|_| GmPresetError::DspFailure)?;
            events.push((offset, clap, 1.0));
        }

        // Modulate density smoothly so claps form clustered surges and looser breathing gaps.
        let density_wave = 0.5 + 0.5 * (core::f64::consts::TAU * 1.4 * cursor_sec).sin();
        let step_sec = if density_wave > 0.5 {
            rng.range_f64(0.028, 0.052)
        } else {
            rng.range_f64(0.055, 0.095)
        };
        cursor_sec += step_sec;
        clap_idx += 1;
    }

    let combined = mix_positioned_to_len(&events, frames)?;
    let env = attack_sustain_release_envelope(frames, sample_rate, 0.015, 1.0, 0.040)?;
    control_gain(&combined, FramePosition::new(0), &env).map_err(|_| GmPresetError::DspFailure)
}

/// GM Program 128: **Gunshot**.
///
/// # Meaning of `frequency_hz`
/// Controls the low-end concussion boom frequency via `(0.35 * frequency_hz)
/// .clamp(45.0, 120.0)` while the initial crack burst spans the full audio
/// spectrum.
///
/// # Target effect characteristics
/// Sharp, explosive rifle/pistol shot: an instantaneous full-band supersonic
/// crack (`~10–35 ms`) followed by a rapidly decaying pitch-dropping low-end
/// concussion boom tail.
///
/// # Synthesis rationale
/// - **Instantaneous full-band crack**: deterministic seeded [`white_noise`]
///   (`seed = 1128`, `0.5 ms` attack -> `34 s^-1` exponential decay), tight
///   [`impulse_atom`] transient (`sigma = 140 µs`), and punchy `1.5 kHz`
///   [`noise_band`] snap (`damping = 42 s^-1`, `seed = 2128`), concentrating
///   explosive energy inside the first `50 ms`.
/// - **Low-end concussion boom tail**: pitch-dropping [`chirplet`] (`2.2 *
///   boom_hz -> boom_hz` over `120 ms`) spliced into `boom_hz` [`damped_sine`]
///   (`7.5 s^-1`) + low-passed `140 Hz` rumble (`noise_band`, `9.5 s^-1`,
///   `seed = 3128`).
pub fn gm_128_gunshot(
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

    // 1. Instantaneous full-band noise blast decaying rapidly (< 50 ms dominant).
    let white = seeded_unit_white_noise(1_128, frames)?;
    let blast_env = exp_attack_decay_envelope(frames, sample_rate, 0.000_5, 34.0)?;
    let white_blast = control_gain(&white, FramePosition::new(0), &blast_env)
        .map_err(|_| GmPresetError::DspFailure)?;

    let crack = impulse_atom(ImpulseAtomSpec {
        center_seconds: 0.000_4,
        sigma_seconds: 0.000_14,
        amplitude: sample_from_f64(0.46 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;

    let mid_punch = noise_band(NoiseBandSpec {
        center_frequency_hz: 1_500.0_f64.min(nyquist * 0.72),
        q: 1.0,
        damping_rate_per_second: 42.0,
        seed: 2_128,
        amplitude: sample_from_f64(0.32 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;

    // 2. Low-frequency pitch-dropping boom tail.
    let boom_hz = (0.35 * frequency_hz).clamp(45.0, 120.0).min(nyquist * 0.45);
    let drop_frames = ((0.120 * rate).round().max(1.0) as u64).min(frames.get());
    let boom_start = (2.2 * boom_hz).min(nyquist * 0.85);
    let boom_head = chirplet(ChirpletSpec {
        start_frequency_hz: boom_start,
        end_frequency_hz: boom_hz,
        damping_rate_per_second: 7.5,
        amplitude: sample_from_f64(0.32 * velocity)?,
        phase_cycles: 0.0,
        frames: FrameCount::new(drop_frames),
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;

    let boom = if drop_frames < frames.get() {
        let drop_sec = drop_frames as f64 / rate;
        let end_phase = (0.5 * (boom_start + boom_hz) * drop_sec).rem_euclid(1.0);
        let tail_amp = 0.32 * velocity * (-7.5 * drop_sec).exp();
        let boom_tail = damped_sine(DampedSineSpec {
            frequency_hz: boom_hz,
            damping_rate_per_second: 7.5,
            amplitude: sample_from_f64(tail_amp)?,
            phase_cycles: end_phase,
            frames: FrameCount::new(frames.get() - drop_frames),
            sample_rate,
        })
        .map_err(|_| GmPresetError::DspFailure)?;
        mix_positioned_to_len(
            &[(0, boom_head, 1.0), (drop_frames as i64, boom_tail, 1.0)],
            frames,
        )?
    } else {
        boom_head
    };

    let low_rumble_raw = noise_band(NoiseBandSpec {
        center_frequency_hz: 140.0_f64.min(nyquist * 0.65),
        q: 0.85,
        damping_rate_per_second: 9.5,
        seed: 3_128,
        amplitude: sample_from_f64(0.18 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;
    let low_rumble = apply_biquad(
        &low_rumble_raw,
        BiquadKind::LowPass,
        360.0,
        core::f64::consts::FRAC_1_SQRT_2,
        0.0,
        sample_rate,
    )?;

    mix_mono(&[
        (white_blast, 0.56 * velocity),
        (crack, 1.0),
        (mid_punch, 1.0),
        (boom, 1.0),
        (low_rumble, 1.0),
    ])
}

#[cfg(test)]
mod tests {
    use super::super::test_helpers::{rms_slice, sample_rate};
    use super::*;

    #[test]
    fn all_sound_effects_presets_are_bit_deterministic() {
        let rate = sample_rate();
        let frames = FrameCount::new(16_384);
        let f0 = 261.625_565_300_598_6;
        type GmPresetFn =
            fn(f64, f64, FrameCount, SampleRate) -> Result<AudioBuffer, GmPresetError>;
        let fns: [GmPresetFn; 8] = [
            gm_121_guitar_fret_noise,
            gm_122_breath_noise,
            gm_123_seashore,
            gm_124_bird_tweet,
            gm_125_telephone_ring,
            gm_126_helicopter,
            gm_127_applause,
            gm_128_gunshot,
        ];

        for (idx, preset_fn) in fns.into_iter().enumerate() {
            let a = preset_fn(f0, 0.8, frames, rate).unwrap();
            let b = preset_fn(f0, 0.8, frames, rate).unwrap();
            assert_eq!(
                a, b,
                "Sound FX preset index {idx} must be bit-deterministic"
            );
        }
    }

    #[test]
    fn seashore_rms_envelope_has_multiple_wave_peaks() {
        let rate = sample_rate();
        let fs = rate.get() as f64;
        let frames = FrameCount::new(336_000); // 7.0 s
        let seashore = gm_123_seashore(261.625_565_300_598_6, 0.8, frames, rate).unwrap();
        let ch = seashore.channel(0).unwrap();

        // Compute 120 ms RMS envelope across 7.0 s.
        let win = (0.12 * fs).round() as usize;
        let env: Vec<f64> = ch.chunks_exact(win).map(rms_slice).collect();
        let max_env = env.iter().copied().fold(0.0_f64, f64::max);

        // Count distinct wave crest peaks separated by clear troughs (< 0.55 * max_env).
        let mut peaks = 0_usize;
        let mut in_crest = false;
        for &v in &env {
            if !in_crest && v > 0.70 * max_env {
                peaks += 1;
                in_crest = true;
            } else if in_crest && v < 0.45 * max_env {
                in_crest = false;
            }
        }

        assert!(
            peaks >= 3,
            "expected Seashore to exhibit multiple wave swell peaks across 7 s, found {peaks}"
        );
    }

    #[test]
    fn bird_tweet_has_near_silent_gaps_between_chirps() {
        let rate = sample_rate();
        let fs = rate.get() as f64;
        let frames = FrameCount::new(48_000); // 1.0 s
        let bird = gm_124_bird_tweet(440.0, 0.8, frames, rate).unwrap();
        let ch = bird.channel(0).unwrap();

        // Measure 25 ms chunks across 1.0 s; must find multiple active chirps and multiple silent gaps.
        let win = (0.025 * fs).round() as usize;
        let env: Vec<f64> = ch.chunks_exact(win).map(rms_slice).collect();
        let max_env = env.iter().copied().fold(0.0_f64, f64::max);
        assert!(max_env > 0.05);

        let loud_windows = env.iter().filter(|&&v| v > max_env * 0.25).count();
        let silent_windows = env.iter().filter(|&&v| v < 1e-4).count();

        assert!(
            loud_windows >= 4 && silent_windows >= 6,
            "expected Bird Tweet active chirps ({loud_windows} windows) separated by silent gaps ({silent_windows} windows)"
        );
    }

    #[test]
    fn telephone_ring_alternates_between_ringing_and_silence() {
        let rate = sample_rate();
        let fs = rate.get() as f64;
        let frames = FrameCount::new(86_400); // 1.8 s = 2 full ring/pause cycles
        let phone = gm_125_telephone_ring(440.0, 0.8, frames, rate).unwrap();
        let ch = phone.channel(0).unwrap();

        let rms_at = |start_sec: f64, end_sec: f64| -> f64 {
            let lo = (start_sec * fs).round() as usize;
            let hi = (end_sec * fs).round() as usize;
            rms_slice(&ch[lo..hi])
        };

        let ring1 = rms_at(0.05, 0.40);
        let pause1 = rms_at(0.48, 0.86);
        let ring2 = rms_at(0.95, 1.30);
        let pause2 = rms_at(1.38, 1.75);

        assert!(
            ring1 > 0.05 && ring2 > 0.05 && pause1 < 1e-4 && pause2 < 1e-4,
            "expected Telephone Ring active/silent cadence: r1={ring1:.4}, p1={pause1:.6}, r2={ring2:.4}, p2={pause2:.6}"
        );
    }

    #[test]
    fn applause_exhibits_many_distinct_clap_onsets() {
        let rate = sample_rate();
        let fs = rate.get() as f64;
        let frames = FrameCount::new(96_000); // 2.0 s
        let applause = gm_127_applause(261.625_565_300_598_6, 0.8, frames, rate).unwrap();
        let ch = applause.channel(0).unwrap();

        // 8 ms RMS envelope; count clear sharp upward onset jumps (cur > 1.35 * prev and above threshold).
        let hop = (0.008 * fs).round() as usize;
        let env: Vec<f64> = ch.chunks_exact(hop).map(rms_slice).collect();
        let mean_env = env.iter().sum::<f64>() / env.len() as f64;

        let mut onsets = 0_usize;
        for w in env.windows(2) {
            if w[1] > w[0] * 1.35 && w[1] > mean_env * 0.90 {
                onsets += 1;
            }
        }

        assert!(
            onsets >= 10,
            "expected Applause >= 10 distinct clap onsets across 2.0 s, detected {onsets}"
        );
    }

    #[test]
    fn gunshot_initial_50ms_rms_exceeds_tail() {
        let rate = sample_rate();
        let fs = rate.get() as f64;
        let frames = FrameCount::new(24_000); // 0.5 s
        let gunshot = gm_128_gunshot(261.625_565_300_598_6, 0.8, frames, rate).unwrap();
        let ch = gunshot.channel(0).unwrap();

        let split_50ms = (0.050 * fs).round() as usize;
        let head_rms = rms_slice(&ch[..split_50ms]);
        let tail_rms = rms_slice(&ch[split_50ms..]);

        assert!(
            head_rms > tail_rms * 3.0,
            "expected Gunshot first 50 ms RMS ({head_rms:.5}) >> remaining tail ({tail_rms:.5})"
        );
    }
}
