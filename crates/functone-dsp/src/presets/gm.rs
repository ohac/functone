//! General MIDI (GM) Level 1 preset synthesis functions.
//!
//! Unlike [`crate::presets::sources`] and [`crate::presets::effects`] (which
//! return single-operation `*Spec` structs), GM timbres often require layering
//! or chaining multiple existing `functone-dsp` operations. Each GM preset is
//! therefore defined as a deterministic rendering function:
//!
//! ```ignore
//! fn gm_NNN_english_name(
//!     frequency_hz: f64,
//!     velocity: f64,
//!     frames: FrameCount,
//!     sample_rate: SampleRate,
//! ) -> Result<AudioBuffer, GmPresetError>
//! ```
//!
//! # Shared conventions
//!
//! - `frequency_hz`: fundamental pitch in Hz, finite and strictly within
//!   `(0, sample_rate / 2)`.
//! - `velocity`: normalized strike intensity in `[0.0, 1.0]`. Output amplitude
//!   scales monotonically with `velocity`, with `0.0` producing exact silence.
//! - `frames` / `sample_rate`: integer sample frame count and explicit sample
//!   rate.
//! - All timbres are built strictly by composing existing `functone-dsp`
//!   operations with explicit deterministic seeds and no OS/host dependencies.
//!
//! # Series 1: Piano family (Programs 1–8)
//!
//! 1. [`gm_001_acoustic_grand_piano`]
//! 2. [`gm_002_bright_acoustic_piano`]
//! 3. [`gm_003_electric_grand_piano`]
//! 4. [`gm_004_honky_tonk_piano`]
//! 5. [`gm_005_electric_piano_1`]
//! 6. [`gm_006_electric_piano_2`]
//! 7. [`gm_007_harpsichord`]
//! 8. [`gm_008_clavinet`]

use crate::{
    ControlSignal, DampedSineSpec, FmSpec, ImpulseAtomSpec, InharmonicAdditiveSpec,
    KarplusStrongSpec, ModulatedDelaySpec, NoiseBandSpec, WaveshaperKind, WaveshaperSpec,
    damped_sine, fm_with_amplitude, impulse_atom, inharmonic_additive, karplus_strong, mix,
    modulated_delay, noise_band, waveshaper,
};
use functone_core::{AudioBuffer, FrameCount, FramePosition, PositionedAudio, Sample, SampleRate};

/// Error returned when rendering a General MIDI preset function.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GmPresetError {
    /// Fundamental frequency must be finite and strictly within `(0, sample_rate / 2)`.
    InvalidFrequency,
    /// Velocity must be finite and within `[0.0, 1.0]`.
    InvalidVelocity,
    /// Output buffer allocation or frame-count conversion failed.
    Allocation,
    /// An underlying `functone-dsp` operation failed for the given parameters.
    DspFailure,
}

impl core::fmt::Display for GmPresetError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for GmPresetError {}

/// Enumerates every built-in General MIDI preset currently implemented.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum GmPresetId {
    /// GM Program 1: Acoustic Grand Piano.
    AcousticGrandPiano,
    /// GM Program 2: Bright Acoustic Piano.
    BrightAcousticPiano,
    /// GM Program 3: Electric Grand Piano.
    ElectricGrandPiano,
    /// GM Program 4: Honky-tonk Piano.
    HonkyTonkPiano,
    /// GM Program 5: Electric Piano 1 (Rhodes-style).
    ElectricPiano1,
    /// GM Program 6: Electric Piano 2 (DX-style).
    ElectricPiano2,
    /// GM Program 7: Harpsichord.
    Harpsichord,
    /// GM Program 8: Clavinet.
    Clavinet,
}

/// Complete catalog of all implemented General MIDI presets.
pub const ALL_GM_PRESETS: [GmPresetId; 8] = [
    GmPresetId::AcousticGrandPiano,
    GmPresetId::BrightAcousticPiano,
    GmPresetId::ElectricGrandPiano,
    GmPresetId::HonkyTonkPiano,
    GmPresetId::ElectricPiano1,
    GmPresetId::ElectricPiano2,
    GmPresetId::Harpsichord,
    GmPresetId::Clavinet,
];

impl GmPresetId {
    /// 1-based General MIDI program number (`1..=128`).
    pub const fn program_number(self) -> u8 {
        match self {
            Self::AcousticGrandPiano => 1,
            Self::BrightAcousticPiano => 2,
            Self::ElectricGrandPiano => 3,
            Self::HonkyTonkPiano => 4,
            Self::ElectricPiano1 => 5,
            Self::ElectricPiano2 => 6,
            Self::Harpsichord => 7,
            Self::Clavinet => 8,
        }
    }

    /// Stable snake_case identifier matching the corresponding function in [`self`].
    pub const fn name(self) -> &'static str {
        match self {
            Self::AcousticGrandPiano => "gm_001_acoustic_grand_piano",
            Self::BrightAcousticPiano => "gm_002_bright_acoustic_piano",
            Self::ElectricGrandPiano => "gm_003_electric_grand_piano",
            Self::HonkyTonkPiano => "gm_004_honky_tonk_piano",
            Self::ElectricPiano1 => "gm_005_electric_piano_1",
            Self::ElectricPiano2 => "gm_006_electric_piano_2",
            Self::Harpsichord => "gm_007_harpsichord",
            Self::Clavinet => "gm_008_clavinet",
        }
    }

    /// Renders this GM preset into a mono [`AudioBuffer`].
    pub fn render(
        self,
        frequency_hz: f64,
        velocity: f64,
        frames: FrameCount,
        sample_rate: SampleRate,
    ) -> Result<AudioBuffer, GmPresetError> {
        match self {
            Self::AcousticGrandPiano => {
                gm_001_acoustic_grand_piano(frequency_hz, velocity, frames, sample_rate)
            }
            Self::BrightAcousticPiano => {
                gm_002_bright_acoustic_piano(frequency_hz, velocity, frames, sample_rate)
            }
            Self::ElectricGrandPiano => {
                gm_003_electric_grand_piano(frequency_hz, velocity, frames, sample_rate)
            }
            Self::HonkyTonkPiano => {
                gm_004_honky_tonk_piano(frequency_hz, velocity, frames, sample_rate)
            }
            Self::ElectricPiano1 => {
                gm_005_electric_piano_1(frequency_hz, velocity, frames, sample_rate)
            }
            Self::ElectricPiano2 => {
                gm_006_electric_piano_2(frequency_hz, velocity, frames, sample_rate)
            }
            Self::Harpsichord => gm_007_harpsichord(frequency_hz, velocity, frames, sample_rate),
            Self::Clavinet => gm_008_clavinet(frequency_hz, velocity, frames, sample_rate),
        }
    }
}

fn validate_note(
    frequency_hz: f64,
    velocity: f64,
    sample_rate: SampleRate,
) -> Result<(), GmPresetError> {
    let nyquist = sample_rate.get() as f64 / 2.0;
    if !frequency_hz.is_finite() || frequency_hz <= 0.0 || frequency_hz >= nyquist {
        return Err(GmPresetError::InvalidFrequency);
    }
    if !velocity.is_finite() || !(0.0..=1.0).contains(&velocity) {
        return Err(GmPresetError::InvalidVelocity);
    }
    Ok(())
}

fn silence_if_empty_or_zero(
    velocity: f64,
    frames: FrameCount,
) -> Result<Option<AudioBuffer>, GmPresetError> {
    let len = usize::try_from(frames.get()).map_err(|_| GmPresetError::Allocation)?;
    if len == 0 || velocity == 0.0 {
        return AudioBuffer::silence(1, len)
            .map(Some)
            .map_err(|_| GmPresetError::Allocation);
    }
    Ok(None)
}

fn sample_from_f64(value: f64) -> Result<Sample, GmPresetError> {
    Sample::from_f64(value).ok_or(GmPresetError::DspFailure)
}

fn mix_mono(layers: &[(AudioBuffer, f64)]) -> Result<AudioBuffer, GmPresetError> {
    let mut positioned = Vec::with_capacity(layers.len());
    let mut weights = Vec::with_capacity(layers.len());
    for (buffer, weight) in layers {
        positioned.push(
            PositionedAudio::new(FramePosition::new(0), buffer.clone())
                .ok_or(GmPresetError::Allocation)?,
        );
        weights.push(sample_from_f64(*weight)?);
    }
    let mixed = mix(&positioned, &[weights]).map_err(|_| GmPresetError::DspFailure)?;
    Ok(mixed.buffer().clone())
}

fn buffer_to_control(buffer: &AudioBuffer) -> Result<ControlSignal, GmPresetError> {
    let channel = buffer.channel(0).ok_or(GmPresetError::Allocation)?;
    let values: Vec<f64> = channel.iter().map(|s| s.to_f64()).collect();
    ControlSignal::samples(FramePosition::new(0), values).map_err(|_| GmPresetError::DspFailure)
}

fn exp_attack_decay_envelope(
    frames: FrameCount,
    sample_rate: SampleRate,
    attack_seconds: f64,
    decay_rate_per_second: f64,
) -> Result<ControlSignal, GmPresetError> {
    let len = usize::try_from(frames.get()).map_err(|_| GmPresetError::Allocation)?;
    let rate = sample_rate.get() as f64;
    let attack_frames = (attack_seconds * rate).max(1.0);
    let mut values = Vec::with_capacity(len);
    for n in 0..len {
        let nf = n as f64;
        let t = nf / rate;
        let attack = if nf < attack_frames {
            nf / attack_frames
        } else {
            1.0
        };
        values.push(attack * (-decay_rate_per_second * t).exp());
    }
    ControlSignal::samples(FramePosition::new(0), values).map_err(|_| GmPresetError::DspFailure)
}

#[derive(Clone, Copy)]
struct PianoLayerParams {
    inharmonicity_b: f64,
    partials: usize,
    rolloff: f64,
    decay_rate_per_second: f64,
    string_amplitude: f64,
    hammer_center_hz: f64,
    hammer_q: f64,
    hammer_damping: f64,
    hammer_amplitude: f64,
    hammer_seed: u64,
}

fn render_piano_string(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
    params: PianoLayerParams,
) -> Result<AudioBuffer, GmPresetError> {
    inharmonic_additive(InharmonicAdditiveSpec {
        frequency_hz,
        inharmonicity_b: params.inharmonicity_b,
        partials: params.partials,
        rolloff: params.rolloff,
        decay_rate_per_second: params.decay_rate_per_second,
        amplitude: sample_from_f64(params.string_amplitude * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)
}

fn render_hammer_noise(
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
    params: PianoLayerParams,
) -> Result<AudioBuffer, GmPresetError> {
    let nyquist = sample_rate.get() as f64 / 2.0;
    noise_band(NoiseBandSpec {
        // Clamp below Nyquist so low sample rates remain valid.
        center_frequency_hz: params.hammer_center_hz.min(nyquist * 0.75),
        q: params.hammer_q,
        damping_rate_per_second: params.hammer_damping,
        seed: params.hammer_seed,
        amplitude: sample_from_f64(params.hammer_amplitude * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)
}

const ACOUSTIC_GRAND_PARAMS: PianoLayerParams = PianoLayerParams {
    // Mid-register concert grand steel-string stiffness (C4..A4 typical B ≈ 2e-4..6e-4;
    // Fletcher & Rossing / Conklin).
    inharmonicity_b: 0.000_38,
    // 20 partials cover warm-to-present acoustic grand overtones.
    partials: 20,
    // Warm ~-8.1 dB/octave rolloff characteristic of felt-struck grand strings.
    rolloff: 1.35,
    // Base decay 0.9 s^-1 (~7.7 s T60 on fundamental; partial n decays at 0.9 * n s^-1).
    decay_rate_per_second: 0.9,
    // Sum_{n=1..20} n^-1.35 ≈ 2.41; 0.30 leaves headroom below 0 dBFS.
    string_amplitude: 0.30,
    // Felt hammer impact resonance centered around 2.2 kHz.
    hammer_center_hz: 2_200.0,
    // Broad wooden/felt thump bandwidth.
    hammer_q: 1.2,
    // ~14 ms exponential time constant (T60 ≈ 100 ms) for brief hammer contact noise.
    hammer_damping: 70.0,
    // Thin percussive layer (~-14 dB below string fundamental sum).
    hammer_amplitude: 0.06,
    hammer_seed: 1_001,
};

/// GM Program 1: **Acoustic Grand Piano**.
///
/// # Target instrument characteristics
/// A concert grand piano produces warm, harmonically rich sustained tones whose
/// upper partials are stretched slightly sharp by steel-string bending
/// stiffness (`f_n = n * f0 * sqrt(1 + B * n^2)`) and decay progressively
/// faster with partial order, preceded by a brief broadband felt-hammer
/// impact transient.
///
/// # Synthesis rationale
/// - **Strings** ([`inharmonic_additive`]): `inharmonicity_b = 3.8e-4` (typical
///   mid-register grand piano range `2e-4..6e-4`), `20` partials with warm
///   `rolloff = 1.35`, and `decay_rate_per_second = 0.9 s^-1` (partial `n`
///   decays at `0.9 * n s^-1`).
/// - **Hammer attack** ([`noise_band`]): short exponentially decaying bandpass
///   noise (`2.2 kHz`, `Q = 1.2`, `damping = 70 s^-1`, `seed = 1001`) layered
///   lightly (`0.06 * velocity`) onto the attack via [`mix`].
pub fn gm_001_acoustic_grand_piano(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    let strings = render_piano_string(
        frequency_hz,
        velocity,
        frames,
        sample_rate,
        ACOUSTIC_GRAND_PARAMS,
    )?;
    let hammer = render_hammer_noise(velocity, frames, sample_rate, ACOUSTIC_GRAND_PARAMS)?;
    mix_mono(&[(strings, 1.0), (hammer, 1.0)])
}

const BRIGHT_ACOUSTIC_PARAMS: PianoLayerParams = PianoLayerParams {
    // Lower stiffness B (1.8e-4 vs 3.8e-4) models longer, thinner bright-voiced strings
    // with cleaner, less stretched upper partials.
    inharmonicity_b: 0.000_18,
    // Extended 24-partial series for upper-register brilliance.
    partials: 24,
    // Flatter ~-4.5 dB/octave rolloff (vs 1.35 in Acoustic Grand) boosts high overtones.
    rolloff: 0.75,
    // Slightly slower base decay (0.85 s^-1) lets bright upper partials ring longer.
    decay_rate_per_second: 0.85,
    // Sum_{n=1..24} n^-0.75 ≈ 5.14; 0.17 keeps loudness comparable to GM 001 without clipping.
    string_amplitude: 0.17,
    // Harder-voiced felt hammer click centered higher at 3.2 kHz.
    hammer_center_hz: 3_200.0,
    hammer_q: 1.1,
    // Crisper ~12 ms hammer transient.
    hammer_damping: 85.0,
    hammer_amplitude: 0.08,
    hammer_seed: 1_002,
};

/// GM Program 2: **Bright Acoustic Piano**.
///
/// # Target instrument characteristics
/// A bright-voiced acoustic piano (harder lacquer-treated hammer felt and
/// cleaner long-scale strings) emphasizes upper harmonics with a crisper
/// attack transient and lower partial stretching than a mellow concert grand.
///
/// # Synthesis rationale
/// Follows [`gm_001_acoustic_grand_piano`] with:
/// - **Brighter partial balance**: lower `rolloff` (`0.75` vs `1.35`) and `24`
///   partials (vs `20`), with base amplitude scaled to `0.17` to keep peak
///   headroom consistent.
/// - **Smaller stiffness**: `inharmonicity_b = 1.8e-4` (vs `3.8e-4`).
/// - **Crisper hammer noise**: [`noise_band`] raised to `3.2 kHz`, `damping =
///   85 s^-1`, `seed = 1002`.
pub fn gm_002_bright_acoustic_piano(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    let strings = render_piano_string(
        frequency_hz,
        velocity,
        frames,
        sample_rate,
        BRIGHT_ACOUSTIC_PARAMS,
    )?;
    let hammer = render_hammer_noise(velocity, frames, sample_rate, BRIGHT_ACOUSTIC_PARAMS)?;
    mix_mono(&[(strings, 1.0), (hammer, 1.0)])
}

/// GM Program 3: **Electric Grand Piano**.
///
/// # Target instrument characteristics
/// Electro-acoustic grand pianos (such as the Yamaha CP-70 / CP-80) capture
/// real struck piano strings via piezo pickups and are classically paired with
/// a shallow, shimmering analog chorus to broaden the direct pickup tone.
///
/// # Synthesis rationale
/// Generates the [`gm_001_acoustic_grand_piano`] tone and passes it through a
/// shallow [`modulated_delay`] chorus (`base_delay = 12 ms`, `depth = ±2.5 ms`,
/// `rate = 0.65 Hz`, `feedback = 0.08`, `mix = 0.30`). Because both stages are
/// linear in signal amplitude, output level remains strictly monotonic in
/// `velocity`.
pub fn gm_003_electric_grand_piano(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    let grand = gm_001_acoustic_grand_piano(frequency_hz, velocity, frames, sample_rate)?;
    modulated_delay(
        &grand,
        ModulatedDelaySpec {
            // 12 ms center delay: classic subtle chorus offset well below slapback echo.
            base_delay_seconds: 0.012,
            // Shallow ±2.5 ms excursion adds gentle shimmer without seasick pitch wobble.
            depth_seconds: 0.002_5,
            // Slow 0.65 Hz LFO sweep typical of analog stage chorus.
            rate_hz: 0.65,
            phase_cycles: 0.0,
            // Very light feedback preserves piano clarity without flanger comb coloration.
            feedback: 0.08,
            // 30% wet chorus layered over the dry acoustic grand body.
            mix: 0.30,
            sample_rate,
        },
    )
    .map_err(|_| GmPresetError::DspFailure)
}

/// Fixed unison detune half-spread in cents for [`gm_004_honky_tonk_piano`].
///
/// Each layer is shifted by `±8.0 cents` (`16 cents` total spread, giving a
/// `~4.07 Hz` beat rate at A4 = `440 Hz`). Detuning is intentionally fixed
/// independent of `velocity` because unison mistuning on a honky-tonk upright
/// piano comes from static mechanical string-tension drift across the string
/// choir rather than player strike force.
const HONKY_TONK_DETUNE_CENTS: f64 = 8.0;

/// GM Program 4: **Honky-tonk Piano**.
///
/// # Target instrument characteristics
/// A saloon / pub upright piano whose unison string choirs have drifted out of
/// tune with one another, producing characteristic beating, split spectral
/// peaks around every partial, and a slightly brighter, tackier timbre.
///
/// # Synthesis rationale
/// Renders two identical [`inharmonic_additive`] piano string layers detuned by
/// a fixed `±8.0 cents` (`f0 * 2^(±8/1200)`, total spread `16 cents` → `~4.07 Hz`
/// beating at `440 Hz`), mixed equally (`0.55` each) with one shared hammer
/// [`noise_band`] attack (`seed = 1004`). The detune width is fixed regardless
/// of `velocity` because unison mistuning is a static physical property of the
/// strings' tuning pins, not a velocity-dependent effect.
pub fn gm_004_honky_tonk_piano(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    let ratio = 2.0_f64.powf(HONKY_TONK_DETUNE_CENTS / 1_200.0);
    let low_hz = frequency_hz / ratio;
    let high_hz = frequency_hz * ratio;

    // Slightly brighter upright voicing than concert grand while keeping classic stiffness.
    let honky_params = PianoLayerParams {
        rolloff: 1.15,
        hammer_seed: 1_004,
        ..ACOUSTIC_GRAND_PARAMS
    };

    let low_layer = render_piano_string(low_hz, velocity, frames, sample_rate, honky_params)?;
    let high_layer = render_piano_string(high_hz, velocity, frames, sample_rate, honky_params)?;
    let hammer = render_hammer_noise(velocity, frames, sample_rate, honky_params)?;

    // Equal 0.55 weights on both detuned choirs maximize beating clarity while preserving
    // comparable loudness to GM 001.
    mix_mono(&[(low_layer, 0.55), (high_layer, 0.55), (hammer, 1.0)])
}

/// GM Program 5: **Electric Piano 1** (Rhodes-style).
///
/// # Target instrument characteristics
/// An electromechanical tine piano (Fender Rhodes) has a percussive, slightly
/// overtone-rich attack ("bark") from the struck metal tine and asymmetric
/// pickup that quickly mellows into a warm, round, near-sinusoidal sustain.
///
/// # Synthesis rationale (using existing FM)
/// Uses [`fm_with_amplitude`] with a `1:1` carrier-to-modulator ratio:
/// - **Modulator**: [`damped_sine`] at `1.0 * f0` with fast exponential decay
///   (`6.5 s^-1`, time constant `≈ 154 ms`) converted to a [`ControlSignal`],
///   so the effective modulation index `I(t) = (deviation_hz / f0) * exp(-6.5 t)`
///   starts high at the attack (generating warm 2nd/3rd harmonic bark) and
///   decays smoothly to `0` (pure round carrier sine) during sustain.
/// - **Carrier amplitude**: `3 ms` click-free linear attack followed by gentle
///   exponential sustain decay (`1.1 s^-1`, `T60 ≈ 6.3 s`).
///
/// # Approximation scope and limitations of existing `fm_with_amplitude`
/// 1. [`fm_with_amplitude`] enforces `0 <= carrier_hz + deviation_hz * mod(n) <
///    sample_rate / 2` on every frame (no through-zero / negative instantaneous
///    frequency), which bounds `deviation_hz <= min(carrier_hz, nyquist -
///    carrier_hz)`. For a `1:1` modulator this caps peak modulation index below
///    `1.0` (`0.90` here), approximating gentle-to-moderate Rhodes bark rather
///    than heavy fortissimo saturation or true phase-modulation (`PM`) high-index
///    sidebands.
/// 2. [`FmSpec`] provides a single 2-operator FM voice without built-in
///    multi-operator feedback or hardware ADSR stages, so time-varying
///    modulation depth is supplied externally by pre-rendering a decaying
///    [`damped_sine`] into `ControlSignal::samples`.
pub fn gm_005_electric_piano_1(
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

    // 1:1 decaying sine modulator approximates high-index bark decaying to pure sustain.
    let mod_buf = damped_sine(DampedSineSpec {
        frequency_hz,
        // Fast ~154 ms decay transitions from harmonic attack to round sine sustain.
        damping_rate_per_second: 6.5,
        amplitude: Sample::ONE,
        frames,
        sample_rate,
        phase_cycles: 0.0,
    })
    .map_err(|_| GmPresetError::DspFailure)?;
    let modulator = buffer_to_control(&mod_buf)?;

    // 3 ms soft attack + warm 1.1 s^-1 exponential sustain decay (T60 ≈ 6.3 s).
    let amp_env = exp_attack_decay_envelope(frames, sample_rate, 0.003, 1.1)?;

    // Stay safely inside fm_with_amplitude's [0, nyquist) instantaneous-frequency contract.
    let deviation_hz = (0.90 * frequency_hz)
        .min((nyquist - frequency_hz) * 0.90)
        .max(0.0);

    fm_with_amplitude(
        &FmSpec {
            carrier_hz: frequency_hz,
            deviation_hz,
            amplitude: sample_from_f64(0.75 * velocity)?,
            frames,
            sample_rate,
            phase_cycles: 0.0,
        },
        &modulator,
        &amp_env,
    )
    .map_err(|_| GmPresetError::DspFailure)
}

/// GM Program 6: **Electric Piano 2** (DX-style).
///
/// # Target instrument characteristics
/// Classic 1980s digital FM electric pianos (Yamaha DX7 "E.PIANO 1") pair a
/// clear electric-piano body with a bright, glassy, metallic bell/tine attack
/// transient that rings with dense high-frequency FM sidebands before settling
/// into a clean sustain.
///
/// # Synthesis rationale (using existing FM)
/// Layers two parallel [`fm_with_amplitude`] voices (analogous to DX7 Algorithm
/// 5's parallel body + tine operator stacks):
/// - **Body FM layer** (weight `0.68`): `1:1` carrier/modulator at `f0` with
///   `deviation_hz <= 0.92 * f0`, slower modulator decay (`4.5 s^-1` vs `6.5 s^-1`
///   in EP1) for a brighter body, and `1.0 s^-1` carrier decay.
/// - **Metallic tine FM layer** (weight `0.32`): higher carrier at `7 * f0`
///   (falling back to `4 * f0` or `3 * f0` on very high notes so it stays below
///   Nyquist) modulated by a fast-decaying `2 * f0` [`damped_sine`] (`12.0 s^-1`).
///   Because the carrier sits at `7 * f0`, `deviation_hz` can reach `~0.85 * 7 * f0`
///   (`I ≈ 3.0`) while keeping instantaneous frequency strictly positive inside
///   `fm_with_amplitude`'s `[0, nyquist)` constraint, generating shimmering odd
///   metallic sidebands (`f0, 3*f0, ..., 13*f0`) that decay quickly (`7.5 s^-1`).
///
/// # Limitations relative to hardware DX7
/// Hardware DX7 uses phase modulation (`PM`) with 6 operators, operator
/// feedback, and a `1:14` carrier-to-modulator tine ratio without a
/// non-negative instantaneous-frequency bound. Raising the tine layer's carrier
/// to `7 * f0` achieves a bright metallic FM chime within existing
/// [`fm_with_amplitude`].
pub fn gm_006_electric_piano_2(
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

    // Layer 1: bright FM body (1:1 ratio, slower modulator decay than EP1).
    let body_mod_buf = damped_sine(DampedSineSpec {
        frequency_hz,
        damping_rate_per_second: 4.5,
        amplitude: Sample::ONE,
        frames,
        sample_rate,
        phase_cycles: 0.0,
    })
    .map_err(|_| GmPresetError::DspFailure)?;
    let body_mod = buffer_to_control(&body_mod_buf)?;
    let body_env = exp_attack_decay_envelope(frames, sample_rate, 0.002, 1.0)?;
    let body_dev = (0.92 * frequency_hz)
        .min((nyquist - frequency_hz) * 0.92)
        .max(0.0);

    let body = fm_with_amplitude(
        &FmSpec {
            carrier_hz: frequency_hz,
            deviation_hz: body_dev,
            amplitude: sample_from_f64(0.75 * velocity)?,
            frames,
            sample_rate,
            phase_cycles: 0.0,
        },
        &body_mod,
        &body_env,
    )
    .map_err(|_| GmPresetError::DspFailure)?;

    // Layer 2: glassy metallic FM tine at highest available carrier multiple (7x, 4x, or 3x)
    // strictly below 90% of Nyquist.
    let tine_carrier = [7.0, 4.0, 3.0]
        .into_iter()
        .map(|mult| mult * frequency_hz)
        .find(|&hz| hz < nyquist * 0.90);

    let Some(tine_carrier_hz) = tine_carrier else {
        return Ok(body);
    };

    // Prefer 2 * f0 modulator (giving 7:2 metallic odd-sideband bell chime); fall back to f0.
    let tine_mod_hz = if 2.0 * frequency_hz < nyquist * 0.95 {
        2.0 * frequency_hz
    } else {
        frequency_hz
    };

    let tine_mod_buf = damped_sine(DampedSineSpec {
        frequency_hz: tine_mod_hz,
        // Fast 12 s^-1 modulator decay focuses metallic brilliance on the initial chime.
        damping_rate_per_second: 12.0,
        amplitude: Sample::ONE,
        frames,
        sample_rate,
        phase_cycles: 0.0,
    })
    .map_err(|_| GmPresetError::DspFailure)?;
    let tine_mod = buffer_to_control(&tine_mod_buf)?;
    // Crisp 1 ms attack and fast 7.5 s^-1 bell decay so sustain settles back to the body.
    let tine_env = exp_attack_decay_envelope(frames, sample_rate, 0.001, 7.5)?;
    let tine_dev = (0.85 * tine_carrier_hz)
        .min((nyquist - tine_carrier_hz) * 0.85)
        .max(0.0);

    let tine = fm_with_amplitude(
        &FmSpec {
            carrier_hz: tine_carrier_hz,
            deviation_hz: tine_dev,
            amplitude: sample_from_f64(0.75 * velocity)?,
            frames,
            sample_rate,
            phase_cycles: 0.0,
        },
        &tine_mod,
        &tine_env,
    )
    .map_err(|_| GmPresetError::DspFailure)?;

    mix_mono(&[(body, 0.68), (tine, 0.32)])
}

/// GM Program 7: **Harpsichord**.
///
/// # Target instrument characteristics
/// A harpsichord plucks thin metal strings with a quill plectrum, producing a
/// bright, buzzy harmonic spectrum with crisp fast decay and a subtle
/// mechanical jack / damper key-release click near the end of the note.
///
/// # Synthesis rationale
/// - **Plucked metal string** ([`karplus_strong`]): high brightness `blend =
///   0.90` (minimal low-pass darkening in the waveguide loop) and fast feedback
///   attenuation `damping = 0.015` (`T60 ≈ 1.05 s` at `440 Hz`), deterministic
///   `seed = 1007`.
/// - **Key-release click** ([`impulse_atom`]): thin broadband Gaussian click
///   (`sigma = 0.25 ms`, amplitude `0.05 * velocity`) placed at `92%` of the
///   rendered buffer duration to suggest the returning jack/damper mechanism.
///   (Note: real harpsichords are nearly velocity-insensitive mechanically, but
///   amplitude scales monotonically with `velocity` here to satisfy the uniform
///   GM preset convention.)
pub fn gm_007_harpsichord(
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
        // Fast per-period feedback loss (~1.5% -> T60 ≈ 1.05 s at A4) for crisp pluck decay.
        damping: 0.015,
        // High brightness preserves quill-plucked metal-string upper harmonics.
        blend: 0.90,
        seed: 1_007,
        amplitude: sample_from_f64(0.75 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;

    // Place a subtle mechanical jack-return release click near the tail (92% of note length).
    let duration_seconds = frames.get() as f64 / sample_rate.get() as f64;
    let release_click = impulse_atom(ImpulseAtomSpec {
        center_seconds: 0.92 * duration_seconds,
        // 0.25 ms sigma -> ~530 Hz -3 dB broadband mechanical click.
        sigma_seconds: 0.000_25,
        // Subtle ~-23 dB relative to initial pluck peak.
        amplitude: sample_from_f64(0.05 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;

    mix_mono(&[(plucked, 1.0), (release_click, 1.0)])
}

/// GM Program 8: **Clavinet**.
///
/// # Target instrument characteristics
/// The Hohner Clavinet D6 strikes taut metal strings with rubber-tipped metal
/// tangents directly over magnetic pickups, yielding an extremely bright,
/// percussive, short-decay twang with a gritty funky edge from pickup/preamp
/// nonlinearity.
///
/// # Synthesis rationale
/// - **Struck string** ([`karplus_strong`]): near-open loop brightness `blend =
///   0.97` and short percussive decay `damping = 0.028` (`T60 ≈ 0.56 s` at
///   `440 Hz`), deterministic `seed = 1008`.
/// - **Funky contour** ([`waveshaper`]): light odd-harmonic soft saturation
///   (`WaveshaperKind::Tanh`, `drive = 2.2`, `mix = 0.45`) adds crisp midrange
///   bite. Because `(1 - mix) * x + mix * tanh(drive * x)` has strictly
///   positive derivative for all `x`, output amplitude remains strictly
///   monotonic in `velocity`.
pub fn gm_008_clavinet(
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
        // Short, punchy decay (~2.8% per-period loss -> T60 ≈ 0.56 s at A4).
        damping: 0.028,
        // Very bright (97% open loop filter) for twangy Clavinet upper harmonics.
        blend: 0.97,
        seed: 1_008,
        amplitude: sample_from_f64(0.75 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;

    waveshaper(
        &string,
        WaveshaperSpec {
            // Smooth odd-harmonic pickup/preamp grit without harsh digital clipping.
            kind: WaveshaperKind::Tanh,
            drive: 2.2,
            // 45% wet blend preserves percussive transient punch while adding funky edge.
            mix: 0.45,
        },
    )
    .map_err(|_| GmPresetError::DspFailure)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{AnalysisWindow, spectrum};
    use std::collections::BTreeSet;

    fn sample_rate() -> SampleRate {
        SampleRate::new(48_000).unwrap()
    }

    fn rms(buffer: &AudioBuffer) -> f64 {
        let ch = buffer.channel(0).unwrap();
        if ch.is_empty() {
            return 0.0;
        }
        let sum_sq: f64 = ch
            .iter()
            .map(|s| {
                let v = s.to_f64();
                v * v
            })
            .sum();
        (sum_sq / ch.len() as f64).sqrt()
    }

    fn peak(buffer: &AudioBuffer) -> f64 {
        buffer
            .channel(0)
            .unwrap()
            .iter()
            .map(|s| s.to_f64().abs())
            .fold(0.0_f64, f64::max)
    }

    fn spectral_centroid_hz(buffer: &AudioBuffer, rate: SampleRate, fft_size: usize) -> f64 {
        let positioned = PositionedAudio::new(FramePosition::new(0), buffer.clone()).unwrap();
        let spec = spectrum(
            &positioned,
            rate,
            0,
            None,
            fft_size,
            AnalysisWindow::PeriodicHann,
        )
        .unwrap();
        let bin_hz = rate.get() as f64 / fft_size as f64;
        let mut weighted_sum = 0.0_f64;
        let mut total_mag = 0.0_f64;
        for (bin, &mag) in spec.magnitudes.iter().enumerate() {
            weighted_sum += (bin as f64 * bin_hz) * mag;
            total_mag += mag;
        }
        assert!(total_mag > 0.0, "spectrum must have non-zero energy");
        weighted_sum / total_mag
    }

    #[test]
    fn all_eight_gm_piano_presets_render_non_silent_finite_audio_and_validate_inputs() {
        let rate = sample_rate();
        let frames = FrameCount::new(12_000); // 250 ms
        let pitch_hz = 261.625_565_300_598_6; // C4

        let mut seen_programs = BTreeSet::new();
        let mut seen_names = BTreeSet::new();
        let mut tested = 0_usize;

        for &preset in &ALL_GM_PRESETS {
            assert!(
                seen_programs.insert(preset.program_number()),
                "duplicate GM program number: {}",
                preset.program_number()
            );
            assert!(
                seen_names.insert(preset.name()),
                "duplicate GM preset name: {}",
                preset.name()
            );

            // Call direct named function to verify every public entry point.
            let direct = match preset {
                GmPresetId::AcousticGrandPiano => {
                    gm_001_acoustic_grand_piano(pitch_hz, 0.8, frames, rate).unwrap()
                }
                GmPresetId::BrightAcousticPiano => {
                    gm_002_bright_acoustic_piano(pitch_hz, 0.8, frames, rate).unwrap()
                }
                GmPresetId::ElectricGrandPiano => {
                    gm_003_electric_grand_piano(pitch_hz, 0.8, frames, rate).unwrap()
                }
                GmPresetId::HonkyTonkPiano => {
                    gm_004_honky_tonk_piano(pitch_hz, 0.8, frames, rate).unwrap()
                }
                GmPresetId::ElectricPiano1 => {
                    gm_005_electric_piano_1(pitch_hz, 0.8, frames, rate).unwrap()
                }
                GmPresetId::ElectricPiano2 => {
                    gm_006_electric_piano_2(pitch_hz, 0.8, frames, rate).unwrap()
                }
                GmPresetId::Harpsichord => gm_007_harpsichord(pitch_hz, 0.8, frames, rate).unwrap(),
                GmPresetId::Clavinet => gm_008_clavinet(pitch_hz, 0.8, frames, rate).unwrap(),
            };

            let via_id = preset.render(pitch_hz, 0.8, frames, rate).unwrap();
            assert_eq!(direct, via_id, "preset {}", preset.name());
            assert_eq!(direct.channel_count(), 1, "preset {}", preset.name());
            assert_eq!(direct.frame_count(), 12_000, "preset {}", preset.name());

            let ch = direct.channel(0).unwrap();
            assert!(
                ch.iter().all(|s| s.to_f64().is_finite()),
                "non-finite sample in {}",
                preset.name()
            );
            assert!(
                ch.iter().any(|&s| s != Sample::SILENCE),
                "preset {} produced pure silence",
                preset.name()
            );

            // Zero velocity and zero frames produce clean silence without error.
            let zero_vel = preset.render(pitch_hz, 0.0, frames, rate).unwrap();
            assert!(
                zero_vel
                    .channel(0)
                    .unwrap()
                    .iter()
                    .all(|&s| s == Sample::SILENCE),
                "velocity 0.0 must be silent for {}",
                preset.name()
            );
            let empty = preset
                .render(pitch_hz, 0.8, FrameCount::new(0), rate)
                .unwrap();
            assert_eq!(empty.frame_count(), 0);

            // Invalid inputs are rejected cleanly.
            assert_eq!(
                preset.render(0.0, 0.8, frames, rate),
                Err(GmPresetError::InvalidFrequency)
            );
            assert_eq!(
                preset.render(24_000.0, 0.8, frames, rate),
                Err(GmPresetError::InvalidFrequency)
            );
            assert_eq!(
                preset.render(pitch_hz, -0.1, frames, rate),
                Err(GmPresetError::InvalidVelocity)
            );
            assert_eq!(
                preset.render(pitch_hz, 1.1, frames, rate),
                Err(GmPresetError::InvalidVelocity)
            );
            assert_eq!(
                preset.render(pitch_hz, f64::NAN, frames, rate),
                Err(GmPresetError::InvalidVelocity)
            );

            tested += 1;
        }

        assert_eq!(tested, ALL_GM_PRESETS.len());
        assert_eq!(tested, 8);
    }

    #[test]
    fn spectral_centroid_orders_bright_piano_above_acoustic_grand_and_dx_above_rhodes() {
        let rate = sample_rate();
        let fft_size = 16_384_usize;
        let frames = FrameCount::new(fft_size as u64);
        let pitch_hz = 261.625_565_300_598_6; // C4

        let grand = gm_001_acoustic_grand_piano(pitch_hz, 0.8, frames, rate).unwrap();
        let bright = gm_002_bright_acoustic_piano(pitch_hz, 0.8, frames, rate).unwrap();
        let grand_centroid = spectral_centroid_hz(&grand, rate, fft_size);
        let bright_centroid = spectral_centroid_hz(&bright, rate, fft_size);
        assert!(
            bright_centroid > grand_centroid,
            "expected Bright Acoustic centroid ({bright_centroid:.1} Hz) > Acoustic Grand ({grand_centroid:.1} Hz)"
        );

        let ep1 = gm_005_electric_piano_1(pitch_hz, 0.8, frames, rate).unwrap();
        let ep2 = gm_006_electric_piano_2(pitch_hz, 0.8, frames, rate).unwrap();
        let ep1_centroid = spectral_centroid_hz(&ep1, rate, fft_size);
        let ep2_centroid = spectral_centroid_hz(&ep2, rate, fft_size);
        assert!(
            ep2_centroid > ep1_centroid,
            "expected Electric Piano 2 centroid ({ep2_centroid:.1} Hz) > Electric Piano 1 ({ep1_centroid:.1} Hz)"
        );
    }

    #[test]
    fn honky_tonk_splits_fundamental_spectral_peak_independently_of_velocity() {
        let rate = sample_rate();
        let fft_size = 65_536_usize; // ~1.365 s -> 0.732 Hz bin spacing
        let frames = FrameCount::new(fft_size as u64);
        let pitch_hz = 440.0;
        let bin_hz = rate.get() as f64 / fft_size as f64;

        let grand = gm_001_acoustic_grand_piano(pitch_hz, 0.8, frames, rate).unwrap();
        let honky_loud = gm_004_honky_tonk_piano(pitch_hz, 0.8, frames, rate).unwrap();
        let honky_soft = gm_004_honky_tonk_piano(pitch_hz, 0.3, frames, rate).unwrap();

        let grand_spec = spectrum(
            &PositionedAudio::new(FramePosition::new(0), grand).unwrap(),
            rate,
            0,
            None,
            fft_size,
            AnalysisWindow::PeriodicHann,
        )
        .unwrap();
        let honky_loud_spec = spectrum(
            &PositionedAudio::new(FramePosition::new(0), honky_loud).unwrap(),
            rate,
            0,
            None,
            fft_size,
            AnalysisWindow::PeriodicHann,
        )
        .unwrap();
        let honky_soft_spec = spectrum(
            &PositionedAudio::new(FramePosition::new(0), honky_soft).unwrap(),
            rate,
            0,
            None,
            fft_size,
            AnalysisWindow::PeriodicHann,
        )
        .unwrap();

        let lo_bin = (434.0 / bin_hz).floor() as usize;
        let mid_bin = (440.0 / bin_hz).round() as usize;
        let hi_bin = (446.0 / bin_hz).ceil() as usize;

        // Single-layer Acoustic Grand peaks right at 440 Hz.
        let (grand_peak_bin, _) = (lo_bin..=hi_bin)
            .map(|b| (b, grand_spec.magnitudes[b]))
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .unwrap();
        assert!(
            grand_peak_bin.abs_diff(mid_bin) <= 1,
            "Acoustic Grand peak should sit at 440 Hz (bin {mid_bin}), got bin {grand_peak_bin}"
        );

        // Honky-tonk splits into two distinct peaks (~438 Hz and ~442 Hz) with a clear valley at 440 Hz.
        for (label, spec) in [("loud", &honky_loud_spec), ("soft", &honky_soft_spec)] {
            let (left_bin, left_mag) = (lo_bin..mid_bin)
                .map(|b| (b, spec.magnitudes[b]))
                .max_by(|a, b| a.1.total_cmp(&b.1))
                .unwrap();
            let (right_bin, right_mag) = ((mid_bin + 1)..=hi_bin)
                .map(|b| (b, spec.magnitudes[b]))
                .max_by(|a, b| a.1.total_cmp(&b.1))
                .unwrap();
            let valley_mag = spec.magnitudes[mid_bin];

            assert!(
                left_bin < mid_bin - 1 && right_bin > mid_bin + 1,
                "Honky-tonk ({label}) peaks should straddle 440 Hz (bin {mid_bin}): left={left_bin}, right={right_bin}"
            );
            assert!(
                valley_mag < 0.6 * left_mag.min(right_mag),
                "Honky-tonk ({label}) should show a deep valley between split peaks: left={left_mag}, valley={valley_mag}, right={right_mag}"
            );
        }

        // Fixed detune width: loud and soft Honky-tonk peak bins coincide exactly.
        let loud_left = (lo_bin..mid_bin)
            .max_by(|&a, &b| {
                honky_loud_spec.magnitudes[a].total_cmp(&honky_loud_spec.magnitudes[b])
            })
            .unwrap();
        let soft_left = (lo_bin..mid_bin)
            .max_by(|&a, &b| {
                honky_soft_spec.magnitudes[a].total_cmp(&honky_soft_spec.magnitudes[b])
            })
            .unwrap();
        let loud_right = ((mid_bin + 1)..=hi_bin)
            .max_by(|&a, &b| {
                honky_loud_spec.magnitudes[a].total_cmp(&honky_loud_spec.magnitudes[b])
            })
            .unwrap();
        let soft_right = ((mid_bin + 1)..=hi_bin)
            .max_by(|&a, &b| {
                honky_soft_spec.magnitudes[a].total_cmp(&honky_soft_spec.magnitudes[b])
            })
            .unwrap();
        assert_eq!(loud_left, soft_left);
        assert_eq!(loud_right, soft_right);
    }

    #[test]
    fn all_gm_piano_presets_scale_amplitude_monotonically_with_velocity() {
        let rate = sample_rate();
        let frames = FrameCount::new(9_600); // 200 ms
        let pitch_hz = 329.627_556_912_869_9; // E4
        let velocities = [0.0, 0.25, 0.5, 0.75, 1.0];

        for &preset in &ALL_GM_PRESETS {
            let mut prev_rms = -1.0_f64;
            let mut prev_peak = -1.0_f64;

            for &vel in &velocities {
                let buf = preset.render(pitch_hz, vel, frames, rate).unwrap();
                let cur_rms = rms(&buf);
                let cur_peak = peak(&buf);

                if vel == 0.0 {
                    assert_eq!(cur_rms, 0.0, "{} velocity 0 RMS", preset.name());
                    assert_eq!(cur_peak, 0.0, "{} velocity 0 peak", preset.name());
                } else {
                    assert!(
                        cur_rms > prev_rms,
                        "{}: expected RMS to increase with velocity ({vel}): prev={prev_rms}, cur={cur_rms}",
                        preset.name()
                    );
                    assert!(
                        cur_peak > prev_peak,
                        "{}: expected peak to increase with velocity ({vel}): prev={prev_peak}, cur={cur_peak}",
                        preset.name()
                    );
                }
                prev_rms = cur_rms;
                prev_peak = cur_peak;
            }
        }
    }
}
