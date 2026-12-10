//! General MIDI Series 13: Synth Effects family (Programs 97–104).
//!
//! Atmospheric and sound-design synthesizer effects (`FX 1`–`FX 8`). Because
//! several timbres in this family are weakly pitched or texture-driven, each
//! preset documents how `frequency_hz` shapes its spectral center or reference
//! pitch.
//!
//! All stochastic textures, droplet scatters, crystal chimes, and pitch-hop
//! fragments use explicit deterministic seeds (SplitMix64) so identical
//! arguments always produce bit-identical [`AudioBuffer`] outputs.

use super::{
    GmPresetError, buffer_to_control, mix_mono, sample_from_f64, silence_if_empty_or_zero,
    validate_note,
};
use crate::{
    AdditiveSpec, BiquadKind, BiquadSpec, ChirpletSpec, ControlSignal, DampedSineSpec, DelaySpec,
    ExpChirpletSpec, FmSpec, GaborAtomSpec, NoiseBandSpec, SinePartial, VibratoAtomSpec,
    additive_with_amplitude, biquad, chirplet, control_gain, damped_sine, delay, exp_chirplet,
    fm_with_amplitude, gabor_atom, mix, noise_band, vibrato_atom,
};
use functone_core::{AudioBuffer, FrameCount, FramePosition, PositionedAudio, Sample, SampleRate};

/// Deterministic SplitMix64 step for portable, reproducible event scheduling.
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

    /// Returns a deterministic value uniformly distributed in `[0.0, 1.0)`.
    fn next_unit_f64(&mut self) -> f64 {
        const INV_2_53: f64 = 1.0 / ((1_u64 << 53) as f64);
        ((self.next_u64() >> 11) as f64) * INV_2_53
    }

    fn range_f64(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * self.next_unit_f64()
    }
}

/// Builds a physical-seconds click-free ASR envelope whose tail fade is capped
/// to at most a quarter of `frames` so short renders remain non-silent.
fn fx_envelope(
    frames: FrameCount,
    sample_rate: SampleRate,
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
            1.0
        } else {
            (t / attack_seconds).clamp(0.0, 1.0).powf(attack_curve)
        };
        if release_frames > 0 && n >= release_start {
            let remaining = (len - 1 - n) as f64;
            gain *= remaining / release_frames as f64;
        }
        values.push(gain);
    }
    ControlSignal::samples(FramePosition::new(0), values).map_err(|_| GmPresetError::DspFailure)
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
    let clamped_hz = frequency_hz.clamp(20.0, nyquist * 0.78);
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

/// Mixes positioned mono layers into an output clipped cleanly to `[0, frames)`.
fn mix_positioned_to_len(
    events: &[(i64, AudioBuffer, f64)],
    frames: FrameCount,
) -> Result<AudioBuffer, GmPresetError> {
    let target_len = usize::try_from(frames.get()).map_err(|_| GmPresetError::Allocation)?;
    let mut positioned = Vec::with_capacity(events.len() + 1);
    let mut weights = Vec::with_capacity(events.len() + 1);

    // Anchor [0, target_len) with a silent bed so output always starts at 0 and spans frames.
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

/// GM Program 97: **FX 1 (rain)**.
///
/// # Meaning of `frequency_hz`
/// Sets the rainfall spectral center reference: higher `frequency_hz` shifts
/// the band-passed rainfall wash and droplet splashes brighter (fine drizzle),
/// while lower `frequency_hz` yields a heavier, darker downpour.
///
/// # Target effect characteristics
/// Broadband steady rain ambience with gently billowing wind-gust amplitude
/// swells and sparse, delicate descending water-droplet splashes scattered
/// deterministically in time.
///
/// # Synthesis rationale
/// - **Billowing rainfall bed**: two deterministic seeded [`noise_band`]
///   layers—a wide mid-rain wash (`2.2 * f0`, `Q = 0.55`, `4.8 kHz` LPF,
///   `seed = 1097`) and a fine high mist (`5.5 * f0`, `Q = 0.80`, `seed =
///   2097`)—modulated by slow asynchronous sine LFOs (`0.42 Hz` and `0.67 Hz`)
///   so broadband noise overwhelmingly dominates the spectrum.
/// - **Sparse water droplets**: deterministic SplitMix64-scheduled descending
///   [`chirplet`] atoms (`28–50 ms`, sweeping `1.25x -> 0.82x` at `4..=9 * f0`)
///   scattered sparsely over the rain bed.
pub fn gm_097_fx_1_rain(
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

    // Layer 1: wide, low-passed primary rainfall wash with slow 0.42 Hz gust swell.
    let rain_wash_raw = noise_band(NoiseBandSpec {
        center_frequency_hz: (2.2 * frequency_hz).clamp(900.0, (nyquist * 0.72).min(4_500.0)),
        q: 0.55,
        damping_rate_per_second: 0.0,
        seed: 1_097,
        amplitude: sample_from_f64(0.56 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;
    let rain_wash_lp = apply_lowpass(&rain_wash_raw, 4_800.0, sample_rate)?;

    let mut swell_a = Vec::with_capacity(len);
    let mut swell_b = Vec::with_capacity(len);
    for n in 0..len {
        let t = n as f64 / rate;
        swell_a.push(0.78 + 0.22 * (core::f64::consts::TAU * 0.42 * t).sin());
        swell_b.push(0.75 + 0.25 * (core::f64::consts::TAU * 0.67 * t + 1.3).sin());
    }
    let swell_a_ctrl = ControlSignal::samples(FramePosition::new(0), swell_a)
        .map_err(|_| GmPresetError::DspFailure)?;
    let swell_b_ctrl = ControlSignal::samples(FramePosition::new(0), swell_b)
        .map_err(|_| GmPresetError::DspFailure)?;
    let rain_wash = control_gain(&rain_wash_lp, FramePosition::new(0), &swell_a_ctrl)
        .map_err(|_| GmPresetError::DspFailure)?;

    // Layer 2: finer high-frequency rain mist.
    let mist_raw = noise_band(NoiseBandSpec {
        center_frequency_hz: (5.5 * frequency_hz).clamp(2_400.0, (nyquist * 0.78).min(8_000.0)),
        q: 0.80,
        damping_rate_per_second: 0.0,
        seed: 2_097,
        amplitude: sample_from_f64(0.30 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;
    let mist = control_gain(&mist_raw, FramePosition::new(0), &swell_b_ctrl)
        .map_err(|_| GmPresetError::DspFailure)?;

    // Layer 3: sparse deterministic descending water-drop chirplets.
    let duration_sec = len as f64 / rate;
    let droplet_count = ((duration_sec * 5.0).round() as usize).clamp(1, 24);
    let mut rng = DeterministicRng::new(0x0097_5241_494E);
    let mut events = vec![(0_i64, rain_wash, 1.0), (0_i64, mist, 1.0)];

    for _ in 0..droplet_count {
        let offset_frames = (rng.next_unit_f64() * (len.saturating_sub(1) as f64)).floor() as i64;
        let drop_sec = rng.range_f64(0.028, 0.050);
        let drop_frames = ((drop_sec * rate).round().max(16.0) as u64).min(frames.get());
        let base_hz = (rng.range_f64(4.0, 8.5) * frequency_hz).clamp(700.0, nyquist * 0.72);
        let start_hz = (base_hz * 1.25).min(nyquist * 0.90);
        let end_hz = (base_hz * 0.82).max(120.0);
        let damping = rng.range_f64(45.0, 72.0);
        let amp = sample_from_f64(rng.range_f64(0.04, 0.08) * velocity)?;
        let raw_drop = chirplet(ChirpletSpec {
            start_frequency_hz: start_hz,
            end_frequency_hz: end_hz,
            damping_rate_per_second: damping,
            amplitude: amp,
            phase_cycles: 0.0,
            frames: FrameCount::new(drop_frames),
            sample_rate,
        })
        .map_err(|_| GmPresetError::DspFailure)?;
        let drop_env = fx_envelope(FrameCount::new(drop_frames), sample_rate, 0.002, 1.0, 0.008)?;
        let drop = control_gain(&raw_drop, FramePosition::new(0), &drop_env)
            .map_err(|_| GmPresetError::DspFailure)?;
        events.push((offset_frames, drop, 1.0));
    }

    let combined = mix_positioned_to_len(&events, frames)?;
    let env = fx_envelope(frames, sample_rate, 0.080, 1.15, 0.040)?;
    control_gain(&combined, FramePosition::new(0), &env).map_err(|_| GmPresetError::DspFailure)
}

/// GM Program 98: **FX 2 (soundtrack)**.
///
/// # Meaning of `frequency_hz`
/// Fundamental pitch of the dark cinematic drone; a prominent sub-octave layer
/// at `0.5 * frequency_hz` anchors its ominous film-score weight.
///
/// # Target effect characteristics
/// Brooding, dark cinematic tension drone: low detuned sawtooth oscillators
/// filtered heavily into the low register with two slowly crossfading dark
/// resonant formants.
///
/// # Synthesis rationale
/// - **Dark detuned sawtooth drone**: `3` detuned sub-octave voices (`[-8, 0,
///   +8]` cents around `0.5 * f0`) plus `2` fundamental voices (`[-5, +5]`
///   cents around `1.0 * f0`, steep `rolloff = 1.95`, `480 Hz` low-pass).
/// - **Slowly shifting ominous resonance**: two parallel [`biquad`] `Peaking`
///   resonances (`220 Hz` and `380 Hz`, `+6 dB`, `Q = 2.6`) crossfaded slowly
///   via complementary `0.35 Hz` sinusoidal LFOs, wrapped in a slow `0.45 s`
///   attack / `0.06 s` tail fade.
pub fn gm_098_fx_2_soundtrack(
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

    // Detuned sub-octave (0.5 * f0) + dark fundamental (1.0 * f0) sawtooth drone.
    let unity = ControlSignal::constant(1.0).map_err(|_| GmPresetError::DspFailure)?;
    let voice_specs: [(f64, f64, f64, f64); 5] = [
        (0.5, -8.0, 0.00, 0.24),
        (0.5, 0.0, 0.31, 0.26),
        (0.5, 8.0, 0.67, 0.24),
        (1.0, -5.0, 0.17, 0.14),
        (1.0, 5.0, 0.53, 0.14),
    ];

    let mut drone_layers = Vec::with_capacity(voice_specs.len());
    for (oct_ratio, cents, phase, layer_peak) in voice_specs {
        let base_hz = (oct_ratio * frequency_hz * 2.0_f64.powf(cents / 1_200.0)).min(nyquist * 0.9);
        let mut active = Vec::new();
        for k in 1..=8 {
            let hz = k as f64 * base_hz;
            if hz >= nyquist {
                break;
            }
            active.push((hz, 1.0 / (k as f64).powf(1.95)));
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
                phase_cycles: phase,
            });
        }
        let layer = additive_with_amplitude(
            &AdditiveSpec {
                partials,
                frames,
                sample_rate,
            },
            &unity,
        )
        .map_err(|_| GmPresetError::DspFailure)?;
        drone_layers.push((layer, 1.0));
    }

    let raw_drone = mix_mono(&drone_layers)?;
    let dark_drone = apply_lowpass(&raw_drone, 480.0, sample_rate)?;

    // Two dark resonant colorations slowly morphing at 0.35 Hz.
    let res_a = apply_biquad(
        &dark_drone,
        BiquadKind::Peaking,
        220.0,
        2.6,
        6.0,
        sample_rate,
    )?;
    let res_b = apply_biquad(
        &dark_drone,
        BiquadKind::Peaking,
        380.0,
        2.6,
        6.0,
        sample_rate,
    )?;

    let mut lfo_a = Vec::with_capacity(len);
    let mut lfo_b = Vec::with_capacity(len);
    for n in 0..len {
        let t = n as f64 / rate;
        let w = 0.5 * (1.0 + (core::f64::consts::TAU * 0.35 * t).sin());
        lfo_a.push(w);
        lfo_b.push(1.0 - w);
    }
    let ctrl_a = ControlSignal::samples(FramePosition::new(0), lfo_a)
        .map_err(|_| GmPresetError::DspFailure)?;
    let ctrl_b = ControlSignal::samples(FramePosition::new(0), lfo_b)
        .map_err(|_| GmPresetError::DspFailure)?;

    let morphed = mix_mono(&[
        (
            control_gain(&res_a, FramePosition::new(0), &ctrl_a)
                .map_err(|_| GmPresetError::DspFailure)?,
            1.0,
        ),
        (
            control_gain(&res_b, FramePosition::new(0), &ctrl_b)
                .map_err(|_| GmPresetError::DspFailure)?,
            1.0,
        ),
    ])?;

    let env = fx_envelope(frames, sample_rate, 0.45, 1.3, 0.06)?;
    control_gain(&morphed, FramePosition::new(0), &env).map_err(|_| GmPresetError::DspFailure)
}

/// GM Program 99: **FX 3 (crystal)**.
///
/// # Meaning of `frequency_hz`
/// Base reference pitch whose high crystalline overtones (`4.0..=10.5 *
/// frequency_hz`, clamped safely below Nyquist) populate the ice-crystal bell
/// cluster.
///
/// # Target effect characteristics
/// Sparkling, glassy cascade of tiny high-register ice crystals and chimes
/// twinkling across time.
///
/// # Synthesis rationale
/// - **Immediate crystal chime onset** ([`damped_sine`]): bright glassy bell
///   partials (`4.0, 6.02, 8.05 * f0`, `damping = 4.5..7.0 s^-1`) starting at
///   `t = 0` so short renders sparkle immediately.
/// - **Deterministic shimmering cloud** ([`gabor_atom`]): `10` time-staggered
///   high-register Gaussian-windowed sine sparkles (`sigma = 35–75 ms`) placed
///   deterministically across the buffer at crystalline inharmonic/bell ratios
///   (`4.5..10.4 * f0`), giving a bright high-centroid twinkle.
pub fn gm_099_fx_3_crystal(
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
    let duration_sec = len as f64 / rate;

    let mut layers = Vec::with_capacity(14);

    // Immediate high crystalline bell pings so t = 0 sparkles brightly.
    const ONSET_BELLS: [(f64, f64, f64); 3] =
        [(4.00, 4.5, 0.24), (6.02, 5.8, 0.22), (8.05, 7.0, 0.18)];
    for (ratio, damping, amp) in ONSET_BELLS {
        let hz = (ratio * frequency_hz).min(nyquist * 0.88);
        let bell = damped_sine(DampedSineSpec {
            frequency_hz: hz,
            damping_rate_per_second: damping,
            amplitude: sample_from_f64(amp * velocity)?,
            phase_cycles: 0.0,
            frames,
            sample_rate,
        })
        .map_err(|_| GmPresetError::DspFailure)?;
        layers.push((bell, 1.0));
    }

    // Deterministic staggered Gabor-atom ice-crystal sparkles across the duration.
    const CRYSTAL_RATIOS: [f64; 10] = [4.50, 5.42, 6.75, 7.50, 8.12, 9.20, 10.40, 5.98, 7.18, 8.85];
    let mut rng = DeterministicRng::new(0x0099_4352_5953);
    for (idx, &ratio) in CRYSTAL_RATIOS.iter().enumerate() {
        let hz = (ratio * frequency_hz).min(nyquist * 0.90);
        // Spread sparkles evenly with deterministic jitter across [0.03 * T, 0.92 * T].
        let base_frac = (idx as f64 + 0.5) / CRYSTAL_RATIOS.len() as f64;
        let jitter = rng.range_f64(-0.04, 0.04);
        let center_seconds = ((base_frac + jitter).clamp(0.03, 0.92) * duration_sec).max(0.0);
        let sigma_seconds = rng.range_f64(0.035, 0.075);
        let amp = rng.range_f64(0.14, 0.22) * velocity;
        let phase = rng.next_unit_f64();

        let sparkle = gabor_atom(GaborAtomSpec {
            frequency_hz: hz,
            center_seconds,
            sigma_seconds,
            amplitude: sample_from_f64(amp)?,
            phase_cycles: phase,
            frames,
            sample_rate,
        })
        .map_err(|_| GmPresetError::DspFailure)?;
        layers.push((sparkle, 1.0));
    }

    let combined = mix_mono(&layers)?;
    let env = fx_envelope(frames, sample_rate, 0.005, 1.0, 0.030)?;
    control_gain(&combined, FramePosition::new(0), &env).map_err(|_| GmPresetError::DspFailure)
}

/// GM Program 100: **FX 4 (atmosphere)**.
///
/// # Meaning of `frequency_hz`
/// Reference pitch for the soft floating sinusoidal partials and relative
/// centering of the two crossfading atmospheric air bands.
///
/// # Target effect characteristics
/// Spacious, drifting atmospheric bed where two contrasting breath-noise bands
/// slowly crossfade in and out over thin, weightless sinusoidal overtones.
///
/// # Synthesis rationale
/// - **Crossfading dual breath bands** ([`noise_band`]): a low warm air breeze
///   (`1.4 * f0`, `Q = 1.1`, `seed = 1100`) and a higher airy mist (`4.2 * f0`,
///   `Q = 1.2`, `seed = 2100`) crossfaded smoothly by complementary `0.30 Hz`
///   sinusoidal LFOs.
/// - **Thin ethereal sine partials** ([`additive_with_amplitude`]): delicate
///   `±4 cents` shimmer pairs at `1.0, 1.5, 2.0, 3.0 * f0`, wrapped in a calm
///   `0.40 s` attack / `0.06 s` tail fade.
pub fn gm_100_fx_4_atmosphere(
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

    let low_air_raw = noise_band(NoiseBandSpec {
        center_frequency_hz: (1.4 * frequency_hz).clamp(320.0, (nyquist * 0.5).min(900.0)),
        q: 1.1,
        damping_rate_per_second: 0.0,
        seed: 1_100,
        amplitude: sample_from_f64(0.32 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;

    let high_air_raw = noise_band(NoiseBandSpec {
        center_frequency_hz: (4.2 * frequency_hz).clamp(1_600.0, (nyquist * 0.76).min(4_200.0)),
        q: 1.2,
        damping_rate_per_second: 0.0,
        seed: 2_100,
        amplitude: sample_from_f64(0.28 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;

    // Slow 0.30 Hz atmospheric crossfade between low breeze and high mist.
    let mut gain_low = Vec::with_capacity(len);
    let mut gain_high = Vec::with_capacity(len);
    for n in 0..len {
        let t = n as f64 / rate;
        let w = 0.5 * (1.0 + (core::f64::consts::TAU * 0.30 * t).cos());
        gain_low.push(0.25 + 0.65 * w);
        gain_high.push(0.25 + 0.65 * (1.0 - w));
    }
    let ctrl_low = ControlSignal::samples(FramePosition::new(0), gain_low)
        .map_err(|_| GmPresetError::DspFailure)?;
    let ctrl_high = ControlSignal::samples(FramePosition::new(0), gain_high)
        .map_err(|_| GmPresetError::DspFailure)?;
    let low_air = control_gain(&low_air_raw, FramePosition::new(0), &ctrl_low)
        .map_err(|_| GmPresetError::DspFailure)?;
    let high_air = control_gain(&high_air_raw, FramePosition::new(0), &ctrl_high)
        .map_err(|_| GmPresetError::DspFailure)?;

    // Thin ethereal sinusoidal partials floating gently in the air bed.
    let mut partials = Vec::new();
    for &(ratio, weight) in &[(1.0, 0.45), (1.5, 0.22), (2.0, 0.21), (3.0, 0.12)] {
        for &(cents, phase) in &[(-4.0, 0.0), (4.0, 0.43)] {
            let hz = ratio * frequency_hz * 2.0_f64.powf(cents / 1_200.0);
            if hz < nyquist {
                partials.push(SinePartial {
                    frequency_hz: hz,
                    amplitude: sample_from_f64(0.16 * velocity * weight)?,
                    phase_cycles: phase,
                });
            }
        }
    }
    let unity = ControlSignal::constant(1.0).map_err(|_| GmPresetError::DspFailure)?;
    let combined = if partials.is_empty() {
        mix_mono(&[(low_air, 1.0), (high_air, 1.0)])?
    } else {
        let sines = additive_with_amplitude(
            &AdditiveSpec {
                partials,
                frames,
                sample_rate,
            },
            &unity,
        )
        .map_err(|_| GmPresetError::DspFailure)?;
        mix_mono(&[(low_air, 1.0), (high_air, 1.0), (sines, 1.0)])?
    };

    let env = fx_envelope(frames, sample_rate, 0.40, 1.25, 0.06)?;
    control_gain(&combined, FramePosition::new(0), &env).map_err(|_| GmPresetError::DspFailure)
}

/// GM Program 101: **FX 5 (brightness)**.
///
/// # Meaning of `frequency_hz`
/// Starting base pitch from which layered [`exp_chirplet`] partials sweep
/// geometrically upward by one octave into shimmering upper brilliance.
///
/// # Target effect characteristics
/// Luminous, rising crystalline sheen sweeping smoothly upward in pitch and
/// overtone brilliance.
///
/// # Synthesis rationale
/// Stacks `5` upward [`exp_chirplet`] sweeps (`1->2`, `1.5->3`, `2->4`,
/// `3->6`, `4->8 * f0`, safely clamped below Nyquist) with slight phase offsets
/// and gentle shimmer damping (`0.35 s^-1`), wrapped in a smooth rising
/// `0.08 s` attack / `0.04 s` tail fade.
pub fn gm_101_fx_5_brightness(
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

    // (start_ratio, end_ratio, weight, phase_cycles)
    const SWEEPS: [(f64, f64, f64, f64); 5] = [
        (1.0, 2.0, 0.32, 0.00),
        (1.5, 3.0, 0.22, 0.19),
        (2.0, 4.0, 0.20, 0.41),
        (3.0, 6.0, 0.15, 0.63),
        (4.0, 8.0, 0.11, 0.87),
    ];

    let mut layers = Vec::with_capacity(SWEEPS.len());
    for (start_r, end_r, weight, phase_cycles) in SWEEPS {
        let start_hz = (start_r * frequency_hz).min(nyquist * 0.88);
        let end_hz = (end_r * frequency_hz).min(nyquist * 0.94).max(start_hz);
        let sweep = exp_chirplet(ExpChirpletSpec {
            start_frequency_hz: start_hz,
            end_frequency_hz: end_hz,
            damping_rate_per_second: 0.35,
            amplitude: sample_from_f64(0.68 * velocity * weight)?,
            phase_cycles,
            frames,
            sample_rate,
        })
        .map_err(|_| GmPresetError::DspFailure)?;
        layers.push((sweep, 1.0));
    }

    let combined = mix_mono(&layers)?;
    let env = fx_envelope(frames, sample_rate, 0.08, 1.2, 0.04)?;
    control_gain(&combined, FramePosition::new(0), &env).map_err(|_| GmPresetError::DspFailure)
}

/// GM Program 102: **FX 6 (goblins)**.
///
/// # Meaning of `frequency_hz`
/// Center pitch around which the exaggerated fast warble and darting pitch-hop
/// [`chirplet`] fragments chatter mischievously.
///
/// # Target effect characteristics
/// Playful, eerie, erratic goblin chatter combining wide fast pitch wobble
/// with sudden upward and downward chirping leaps.
///
/// # Synthesis rationale
/// - **Warbling nasal core** ([`vibrato_atom`]): odd-leaning nasal harmonics
///   (`1, 2, 3, 5 * f0`) driven by wide, fast vibrato (`8.5 Hz`, `depth =
///   0.045` ≈ `±78 cents`) plus an asynchronous `6.3 Hz` layer for quirky
///   instability.
/// - **Darting pitch hops** ([`chirplet`]): `6` deterministic short
///   (`45–90 ms`) upward/downward pitch leaps scattered across the buffer with
///   click-free `4 ms` fades.
pub fn gm_102_fx_6_goblins(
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

    // Warbling mischievous base voice with wide, fast vibrato.
    const PARTIALS: [(f64, f64, f64, f64); 4] = [
        (1.0, 0.44, 8.5, 0.045),
        (2.0, 0.14, 6.3, 0.032),
        (3.0, 0.24, 8.5, 0.045),
        (5.0, 0.12, 6.3, 0.030),
    ];
    let mut base_layers = Vec::with_capacity(PARTIALS.len());
    for (ratio, weight, vib_rate, raw_depth) in PARTIALS {
        let hz = ratio * frequency_hz;
        let depth = raw_depth.min(((nyquist / hz) - 1.0) * 0.45).max(0.0);
        if hz * (1.0 + depth) >= nyquist {
            continue;
        }
        let partial = vibrato_atom(VibratoAtomSpec {
            frequency_hz: hz,
            damping_rate_per_second: 0.0,
            vibrato_rate_hz: vib_rate,
            vibrato_depth: depth,
            vibrato_phase_cycles: 0.0,
            amplitude: sample_from_f64(0.50 * velocity * weight)?,
            phase_cycles: 0.0,
            frames,
            sample_rate,
        })
        .map_err(|_| GmPresetError::DspFailure)?;
        base_layers.push((partial, 1.0));
    }
    let warble_base = mix_mono(&base_layers)?;

    // Deterministic mischievous chirplet pitch hops.
    let mut rng = DeterministicRng::new(0x0102_474F_424C);
    let mut events = vec![(0_i64, warble_base, 1.0)];
    let hop_count = 6_usize;
    for idx in 0..hop_count {
        let frac = (idx as f64 + 0.15) / hop_count as f64;
        let offset = (frac * (len.saturating_sub(1) as f64)).floor() as i64;
        let hop_sec = rng.range_f64(0.045, 0.090);
        let hop_frames = ((hop_sec * rate).round().max(16.0) as u64).min(frames.get());
        let (start_r, end_r) = if idx % 2 == 0 {
            (rng.range_f64(0.76, 0.95), rng.range_f64(1.22, 1.48))
        } else {
            (rng.range_f64(1.30, 1.55), rng.range_f64(0.70, 0.92))
        };
        let start_hz = (start_r * frequency_hz).clamp(40.0, nyquist * 0.90);
        let end_hz = (end_r * frequency_hz).clamp(40.0, nyquist * 0.90);
        let hop_raw = chirplet(ChirpletSpec {
            start_frequency_hz: start_hz,
            end_frequency_hz: end_hz,
            damping_rate_per_second: 8.0,
            amplitude: sample_from_f64(0.24 * velocity)?,
            phase_cycles: 0.0,
            frames: FrameCount::new(hop_frames),
            sample_rate,
        })
        .map_err(|_| GmPresetError::DspFailure)?;
        let hop_env = fx_envelope(FrameCount::new(hop_frames), sample_rate, 0.004, 1.0, 0.010)?;
        let hop = control_gain(&hop_raw, FramePosition::new(0), &hop_env)
            .map_err(|_| GmPresetError::DspFailure)?;
        events.push((offset, hop, 1.0));
    }

    let combined = mix_positioned_to_len(&events, frames)?;
    let env = fx_envelope(frames, sample_rate, 0.025, 1.1, 0.030)?;
    control_gain(&combined, FramePosition::new(0), &env).map_err(|_| GmPresetError::DspFailure)
}

/// Echo delay interval in seconds used by [`gm_103_fx_7_echoes`].
pub(crate) const FX_7_ECHO_DELAY_SECONDS: f64 = 0.22;

/// GM Program 103: **FX 7 (echoes)**.
///
/// # Meaning of `frequency_hz`
/// Fundamental pitch of the crisp bell/plucked impulse motif that feeds the
/// repeating feedback delay line.
///
/// # Target effect characteristics
/// Crisp, glassy bell-pluck motif cascading into a rhythmic train of decaying
/// echoes spaced by `220 ms`.
///
/// # Synthesis rationale
/// - **Short bell/pluck motif**: `4` rapidly decaying bell partials (`1.0,
///   2.0, 3.01, 4.5 * f0`, `damping = 38..62 s^-1`) plus a brief crisp attack
///   pluck (`noise_band`, `damping = 90 s^-1`, `seed = 1103`) so each echo
///   transient stays distinctly separated in time.
/// - **Repeating feedback echo train** ([`delay`]): `delay_seconds = 0.22`,
///   `feedback = 0.62`, `mix = 0.48`, generating clearly audible decaying
///   energy peaks every `220 ms`, followed by a `15 ms` click-free tail fade.
pub fn gm_103_fx_7_echoes(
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

    // Crisp ~50 ms decaying bell-pluck motif so repeats remain clearly distinct.
    const MOTIF_PARTIALS: [(f64, f64, f64); 4] = [
        (1.00, 38.0, 0.36),
        (2.00, 46.0, 0.24),
        (3.01, 54.0, 0.16),
        (4.50, 62.0, 0.10),
    ];
    let mut motif_layers = Vec::with_capacity(MOTIF_PARTIALS.len() + 1);
    for (ratio, damping, amp) in MOTIF_PARTIALS {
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
            motif_layers.push((partial, 1.0));
        }
    }

    let pluck_click = noise_band(NoiseBandSpec {
        center_frequency_hz: (3.0 * frequency_hz).clamp(1_200.0, nyquist * 0.72),
        q: 1.8,
        damping_rate_per_second: 90.0,
        seed: 1_103,
        amplitude: sample_from_f64(0.14 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;
    motif_layers.push((pluck_click, 1.0));

    let motif_raw = mix_mono(&motif_layers)?;
    let motif_onset = fx_envelope(frames, sample_rate, 0.002, 1.0, 0.005)?;
    let motif = control_gain(&motif_raw, FramePosition::new(0), &motif_onset)
        .map_err(|_| GmPresetError::DspFailure)?;

    let echoed = delay(
        &motif,
        DelaySpec {
            delay_seconds: FX_7_ECHO_DELAY_SECONDS,
            feedback: 0.62,
            mix: 0.48,
            sample_rate,
        },
    )
    .map_err(|_| GmPresetError::DspFailure)?;

    let tail = fx_envelope(frames, sample_rate, 0.0, 1.0, 0.015)?;
    control_gain(&echoed, FramePosition::new(0), &tail).map_err(|_| GmPresetError::DspFailure)
}

/// GM Program 104: **FX 8 (sci-fi)**.
///
/// # Meaning of `frequency_hz`
/// Center carrier pitch for the theremin-style warble, retro flying-saucer
/// exponential sweeps, and pulsed FM telemetry bleeps.
///
/// # Target effect characteristics
/// Classic 1950s–1980s retro sci-fi spacecraft effect blending an eerie
/// theremin-like sinusoidal warble, rising-and-falling saucer sweeps, and
/// metallic FM computer bleeps.
///
/// # Synthesis rationale
/// - **Theremin warble** ([`vibrato_atom`]): wide sinusoidal pitch undulation
///   (`6.8 Hz`, `depth = 0.038` ≈ `±65 cents`) at `1.0 * f0` + soft `2.0 * f0`.
/// - **Up/down saucer sweeps** ([`exp_chirplet`]): alternating rising
///   (`0.75 -> 2.4 * f0`) and descending (`2.2 -> 0.65 * f0`) geometric sweeps.
/// - **Pulsed FM telemetry bleeps** ([`fm_with_amplitude`]): golden-ratio
///   inharmonic FM (`carrier = 2.0 * f0`, `modulator = 1.618 * f0`) gated into
///   crisp `45 ms` pulses every `140 ms`.
pub fn gm_104_fx_8_sci_fi(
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

    // Layer 1: eerie theremin-like wide sinusoidal warble.
    let vib_depth = 0.038_f64
        .min(((nyquist / frequency_hz) - 1.0) * 0.45)
        .max(0.0);
    let theremin_fund = vibrato_atom(VibratoAtomSpec {
        frequency_hz,
        damping_rate_per_second: 0.0,
        vibrato_rate_hz: 6.8,
        vibrato_depth: vib_depth,
        vibrato_phase_cycles: 0.0,
        amplitude: sample_from_f64(0.32 * velocity)?,
        phase_cycles: 0.0,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;

    let mut events = vec![(0_i64, theremin_fund, 1.0)];

    // Layer 2: alternating upward and downward ExpChirplet spacecraft sweeps.
    let sweep_frames = ((0.28 * rate).round().max(32.0) as u64).min(frames.get());
    let sweep_step = (sweep_frames as usize).max(1);
    let mut pos = 0_usize;
    let mut idx = 0_usize;
    while pos < len && idx < 16 {
        let cur_frames = (sweep_frames as usize).min(len - pos) as u64;
        let (start_hz, end_hz) = if idx % 2 == 0 {
            (
                (0.75 * frequency_hz).clamp(40.0, nyquist * 0.85),
                (2.40 * frequency_hz).clamp(60.0, nyquist * 0.90),
            )
        } else {
            (
                (2.20 * frequency_hz).clamp(60.0, nyquist * 0.90),
                (0.65 * frequency_hz).clamp(40.0, nyquist * 0.85),
            )
        };
        let sweep_raw = exp_chirplet(ExpChirpletSpec {
            start_frequency_hz: start_hz,
            end_frequency_hz: end_hz,
            damping_rate_per_second: 2.5,
            amplitude: sample_from_f64(0.24 * velocity)?,
            phase_cycles: 0.0,
            frames: FrameCount::new(cur_frames),
            sample_rate,
        })
        .map_err(|_| GmPresetError::DspFailure)?;
        let sweep_env = fx_envelope(FrameCount::new(cur_frames), sample_rate, 0.010, 1.0, 0.020)?;
        let sweep = control_gain(&sweep_raw, FramePosition::new(0), &sweep_env)
            .map_err(|_| GmPresetError::DspFailure)?;
        events.push((pos as i64, sweep, 1.0));
        pos += sweep_step;
        idx += 1;
    }

    // Layer 3: pulsed FM retro computer/laser telemetry bleeps.
    let carrier_hz = (2.0 * frequency_hz).min(nyquist * 0.78);
    let mod_hz = (1.618_033_988_75 * frequency_hz).min(nyquist * 0.85);
    let mod_buf = damped_sine(DampedSineSpec {
        frequency_hz: mod_hz,
        damping_rate_per_second: 0.0,
        amplitude: Sample::ONE,
        phase_cycles: 0.0,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;
    let modulator = buffer_to_control(&mod_buf)?;
    let dev_hz = (0.72 * carrier_hz)
        .min((nyquist - carrier_hz) * 0.85)
        .max(0.0);

    // Gate FM into crisp 45 ms bleep pulses repeating every 140 ms (starting at t = 15 ms).
    let mut gate = Vec::with_capacity(len);
    for n in 0..len {
        let t = n as f64 / rate;
        let phase = (t - 0.015).rem_euclid(0.140);
        let g = if t < 0.015 || phase > 0.045 {
            0.0
        } else {
            let edge = 0.005;
            let up = (phase / edge).min(1.0);
            let down = ((0.045 - phase) / edge).min(1.0);
            up.min(down)
        };
        gate.push(g);
    }
    let gate_ctrl = ControlSignal::samples(FramePosition::new(0), gate)
        .map_err(|_| GmPresetError::DspFailure)?;
    let bleeps = fm_with_amplitude(
        &FmSpec {
            carrier_hz,
            deviation_hz: dev_hz,
            amplitude: sample_from_f64(0.24 * velocity)?,
            phase_cycles: 0.0,
            frames,
            sample_rate,
        },
        &modulator,
        &gate_ctrl,
    )
    .map_err(|_| GmPresetError::DspFailure)?;
    events.push((0_i64, bleeps, 1.0));

    let combined = mix_positioned_to_len(&events, frames)?;
    let env = fx_envelope(frames, sample_rate, 0.010, 1.0, 0.025)?;
    control_gain(&combined, FramePosition::new(0), &env).map_err(|_| GmPresetError::DspFailure)
}

#[cfg(test)]
mod tests {
    use super::super::test_helpers::{rms_slice, sample_rate, spectral_centroid_hz};
    use super::*;
    use crate::analysis::{AnalysisWindow, spectrum};

    #[test]
    fn all_synth_fx_presets_are_bit_deterministic() {
        let rate = sample_rate();
        let frames = FrameCount::new(16_384);
        let f0 = 261.625_565_300_598_6;
        type GmPresetFn =
            fn(f64, f64, FrameCount, SampleRate) -> Result<AudioBuffer, GmPresetError>;
        let fns: [GmPresetFn; 8] = [
            gm_097_fx_1_rain,
            gm_098_fx_2_soundtrack,
            gm_099_fx_3_crystal,
            gm_100_fx_4_atmosphere,
            gm_101_fx_5_brightness,
            gm_102_fx_6_goblins,
            gm_103_fx_7_echoes,
            gm_104_fx_8_sci_fi,
        ];

        for (idx, preset_fn) in fns.into_iter().enumerate() {
            let a = preset_fn(f0, 0.8, frames, rate).unwrap();
            let b = preset_fn(f0, 0.8, frames, rate).unwrap();
            assert_eq!(a, b, "FX preset index {idx} must be bit-deterministic");
        }
    }

    #[test]
    fn fx_1_rain_is_dominated_by_non_harmonic_noise() {
        let rate = sample_rate();
        let fft_size = 16_384_usize;
        let frames = FrameCount::new(32_768);
        let f0 = 440.0;
        let bin_hz = rate.get() as f64 / fft_size as f64;

        let rain = gm_097_fx_1_rain(f0, 0.8, frames, rate).unwrap();
        let ch = rain.channel(0).unwrap();
        let slice = AudioBuffer::from_channels(vec![ch[8_192..8_192 + fft_size].to_vec()]).unwrap();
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
        let mut non_harmonic = 0.0_f64;
        for (bin, &mag) in spec.magnitudes.iter().enumerate().skip(1) {
            let hz = bin as f64 * bin_hz;
            let e = mag * mag;
            total += e;
            let nearest_k = (hz / f0).round().max(1.0);
            if (hz - nearest_k * f0).abs() > 25.0 {
                non_harmonic += e;
            }
        }
        assert!(total > 0.0);
        let ratio = non_harmonic / total;

        assert!(
            ratio > 0.75,
            "expected FX 1 (rain) non-harmonic noise ratio ({ratio:.4}) > 0.75"
        );
    }

    #[test]
    fn fx_7_echoes_exhibits_repeating_decaying_energy_peaks_at_delay_interval() {
        let rate = sample_rate();
        let fs = rate.get() as f64;
        let frames = FrameCount::new(57_600); // 1.2 s
        let f0 = 440.0;

        let echoes = gm_103_fx_7_echoes(f0, 0.8, frames, rate).unwrap();
        let ch = echoes.channel(0).unwrap();

        let window_rms = |start_sec: f64, dur_sec: f64| -> f64 {
            let lo = (start_sec * fs).round() as usize;
            let hi = ((start_sec + dur_sec) * fs).round() as usize;
            rms_slice(&ch[lo..hi])
        };

        let d = FX_7_ECHO_DELAY_SECONDS; // 0.22 s
        let peak0 = window_rms(0.0, 0.05);
        let valley0 = window_rms(0.5 * d, 0.05);
        let peak1 = window_rms(d, 0.05);
        let valley1 = window_rms(1.5 * d, 0.05);
        let peak2 = window_rms(2.0 * d, 0.05);
        let valley2 = window_rms(2.5 * d, 0.05);
        let peak3 = window_rms(3.0 * d, 0.05);

        assert!(
            peak1 > valley0 * 4.0 && peak2 > valley1 * 4.0 && peak3 > valley2 * 4.0,
            "expected clear echo peaks at multiples of {d:.2}s: p0={peak0:.5}, v0={valley0:.5}, p1={peak1:.5}, v1={valley1:.5}, p2={peak2:.5}, v2={valley2:.5}, p3={peak3:.5}"
        );
        assert!(
            peak0 > peak1 && peak1 > peak2 && peak2 > peak3,
            "expected monotonically decaying echo train: p0={peak0:.5}, p1={peak1:.5}, p2={peak2:.5}, p3={peak3:.5}"
        );
    }

    #[test]
    fn fx_3_crystal_has_much_higher_spectral_centroid_than_fx_2_soundtrack() {
        let rate = sample_rate();
        let fft_size = 16_384_usize;
        let frames = FrameCount::new(32_768);
        let f0 = 261.625_565_300_598_6; // C4

        let crystal = gm_099_fx_3_crystal(f0, 0.8, frames, rate).unwrap();
        let soundtrack = gm_098_fx_2_soundtrack(f0, 0.8, frames, rate).unwrap();

        let slice_centroid = |buf: &AudioBuffer| -> f64 {
            let ch = buf.channel(0).unwrap();
            let slice =
                AudioBuffer::from_channels(vec![ch[8_192..8_192 + fft_size].to_vec()]).unwrap();
            spectral_centroid_hz(&slice, rate, fft_size)
        };

        let c_crystal = slice_centroid(&crystal);
        let c_soundtrack = slice_centroid(&soundtrack);

        assert!(
            c_crystal > c_soundtrack * 4.0 && c_crystal > 1_200.0,
            "expected FX 3 (crystal) centroid ({c_crystal:.1} Hz) >> FX 2 (soundtrack) ({c_soundtrack:.1} Hz)"
        );
    }
}
