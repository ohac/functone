//! General MIDI Series 2: Chromatic Percussion family (Programs 9–16).

use super::{
    GmPresetError, linear_attack_envelope, mix_mono, modal_bar_strike, sample_from_f64,
    silence_if_empty_or_zero, validate_note,
};
use crate::{
    ControlSignal, HarmonicStackSpec, ImpulseAtomSpec, KarplusStrongSpec, control_gain,
    harmonic_stack, impulse_atom, karplus_strong,
};
use functone_core::{AudioBuffer, FrameCount, FramePosition, SampleRate};

/// GM Program 9: **Celesta**.
///
/// # Target instrument characteristics
/// A keyboard idiophone whose soft felt-covered hammers strike steel plates
/// coupled to tuned wooden box resonators. The resonator boxes strongly
/// reinforce the fundamental while felt damping suppresses high overtones,
/// producing a sweet, gentle, bell-like tone with a soft attack and medium
/// decay.
///
/// # Synthesis rationale
/// - **Tone** ([`harmonic_stack`]): restrained `5`-partial harmonic stack with
///   steep `rolloff = 2.6` (`~-15.6 dB/octave`) so the fundamental dominates
///   sweetly, paired with medium decay (`1.6 s^-1`, fundamental `T60 ≈ 4.3 s`).
/// - **Gentle felt onset** ([`control_gain`]): `10 ms` linear attack ramp
///   softens the onset like a felt hammer without coloring the sustain.
pub fn gm_009_celesta(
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
        // Small harmonic count reinforced by wooden resonator box.
        partials: 5,
        // Steep ~-15.6 dB/octave rolloff keeps upper overtones delicate and sweet.
        rolloff: 2.6,
        // Medium decay (T60 ≈ 4.3 s on fundamental; upper partials fade faster).
        decay_rate_per_second: 1.6,
        // Sum_{n=1..5} n^-2.6 ≈ 1.26; 0.65 leaves headroom below 0 dBFS.
        amplitude: sample_from_f64(0.65 * velocity)?,
        phase_cycles: 0.0,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;

    // Soft 10 ms felt-hammer onset ramp.
    let attack = linear_attack_envelope(frames, sample_rate, 0.010)?;
    control_gain(&raw, FramePosition::new(0), &attack).map_err(|_| GmPresetError::DspFailure)
}

/// GM Program 10: **Glockenspiel**.
///
/// # Target instrument characteristics
/// Thick rectangular steel bars struck by hard brass or acrylic mallets.
/// High-frequency transverse bar modes ring brightly with inharmonic spacing,
/// producing a crystalline, penetrating metallic ping with brisk decay.
///
/// # Synthesis rationale
/// Excites a 3-mode [`crate::resonator_bank`] with a hard mallet
/// [`impulse_atom`] (`sigma = 35 µs`, broadband into upper kHz):
/// - Mode ratios `1.0 : 3.9 : 10.0` (bright metallic bar overtones),
/// - Strong upper-mode amplitudes `(0.50, 0.42, 0.30)` with brisk decay rates
///   `(2.6, 4.2, 7.5) s^-1` (`T60 ≈ 2.7 s` on mode 1 down to `0.9 s` on mode 3).
pub fn gm_010_glockenspiel(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    // (ratio, damping_rate_per_second, amplitude)
    const GLOCKENSPIEL_MODES: [(f64, f64, f64); 3] = [
        // Fundamental steel-bar mode with brisk ringing decay (T60 ≈ 2.65 s).
        (1.0, 2.6, 0.50),
        // Prominent bright metallic 2nd bar mode (~3.9x).
        (3.9, 4.2, 0.42),
        // Piercing crystalline upper ping (~10x).
        (10.0, 7.5, 0.30),
    ];

    // 35 µs hard brass/acrylic mallet contact impulse.
    modal_bar_strike(
        frequency_hz,
        velocity,
        0.000_035,
        &GLOCKENSPIEL_MODES,
        frames,
        sample_rate,
    )
}

/// GM Program 11: **Music Box**.
///
/// # Target instrument characteristics
/// Tuned steel comb teeth plucked by brass cylinder pins emit a delicate,
/// slender tone with just a few harmonics, a long lingering decay, and a tiny
/// crisp mechanical pin-pluck transient at the onset.
///
/// # Synthesis rationale
/// - **Plucked comb tooth** ([`harmonic_stack`]): `4` partials with `rolloff =
///   2.0` (`1, 1/4, 1/9, 1/16`) and slow decay (`0.65 s^-1`, fundamental
///   `T60 ≈ 10.6 s`) for a thin, crystalline ring.
/// - **Mechanical pin click** ([`impulse_atom`]): brief `70 µs` broadband click
///   at the attack (`amplitude = 0.09 * velocity`), layered lightly via
///   [`crate::mix`].
pub fn gm_011_music_box(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    let comb = harmonic_stack(HarmonicStackSpec {
        frequency_hz,
        // Delicate 4-partial steel tooth voice.
        partials: 4,
        // 1 / n^2 rolloff yields a slender, glassy timbre.
        rolloff: 2.0,
        // Long lingering decay (T60 ≈ 10.6 s on fundamental).
        decay_rate_per_second: 0.65,
        // Sum_{n=1..4} n^-2 ≈ 1.42; 0.50 stays comfortably below 0 dBFS.
        amplitude: sample_from_f64(0.50 * velocity)?,
        phase_cycles: 0.0,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;

    let duration_seconds = frames.get() as f64 / sample_rate.get() as f64;
    let pin_click = impulse_atom(ImpulseAtomSpec {
        // Place tiny mechanical pin-release transient right at the onset.
        center_seconds: 0.000_2_f64.min(0.25 * duration_seconds),
        // 70 µs crisp metallic pin click (~1.9 kHz -3 dB bandwidth).
        sigma_seconds: 0.000_07,
        amplitude: sample_from_f64(0.09 * velocity)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;

    mix_mono(&[(comb, 1.0), (pin_click, 1.0)])
}

/// Motor-fan tremolo rate in Hz for [`gm_012_vibraphone`] (classic 4–6 Hz range).
const VIBRAPHONE_TREMOLO_HZ: f64 = 5.0;

fn vibraphone_tremolo_envelope(
    frames: FrameCount,
    sample_rate: SampleRate,
    rate_hz: f64,
    depth: f64,
    onset_seconds: f64,
) -> Result<ControlSignal, GmPresetError> {
    let len = usize::try_from(frames.get()).map_err(|_| GmPresetError::Allocation)?;
    let rate = sample_rate.get() as f64;
    let onset_frames = (onset_seconds * rate).max(1.0);
    let mut values = Vec::with_capacity(len);
    for n in 0..len {
        let nf = n as f64;
        let t = nf / rate;
        // Ramp tremolo depth in over onset_seconds so the attack stays clean while sustain pulses.
        let active_depth = depth * (nf / onset_frames).min(1.0);
        let lfo = 0.5 * (1.0 - (core::f64::consts::TAU * rate_hz * t).cos());
        values.push(1.0 - active_depth * lfo);
    }
    ControlSignal::samples(FramePosition::new(0), values).map_err(|_| GmPresetError::DspFailure)
}

/// GM Program 12: **Vibraphone**.
///
/// # Target instrument characteristics
/// Arch-tuned aluminum bars (mode ratios `1 : 4 : 10`) suspended over tubular
/// resonators with motor-driven rotating butterfly fans. The fundamental
/// dominates with a warm, very long sustain modulated by a smooth ~4–6 Hz
/// amplitude tremolo.
///
/// # Synthesis rationale
/// - **Bar resonance** ([`crate::resonator_bank`] struck by a soft-medium
///   `180 µs` yarn mallet [`impulse_atom`]): mode ratios `1.0 : 4.0 : 10.0`
///   with dominant fundamental (`amp = 0.72`, slow decay `0.75 s^-1`,
///   `T60 ≈ 9.2 s`) and softer, faster-decaying upper modes (`0.22` at
///   `3.2 s^-1`; `0.08` at `8.5 s^-1`).
/// - **Motor tremolo** ([`control_gain`]): `5.0 Hz` sinusoidal amplitude
///   modulation of moderate depth (`0.42`, gain swinging smoothly in
///   `[0.58, 1.00]`) ramped in over the first `40 ms` so the sustain pulses
///   while preserving a clean mallet attack.
pub fn gm_012_vibraphone(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    const VIBRAPHONE_MODES: [(f64, f64, f64); 3] = [
        // Dominant long-sustaining aluminum-bar fundamental (T60 ≈ 9.2 s).
        (1.0, 0.75, 0.72),
        // Double-octave 2nd arch-tuned bar mode.
        (4.0, 3.2, 0.22),
        // Brief metallic 3rd bar mode shimmer.
        (10.0, 8.5, 0.08),
    ];

    // 180 µs soft-medium cord/yarn mallet excitation.
    let bar = modal_bar_strike(
        frequency_hz,
        velocity,
        0.000_18,
        &VIBRAPHONE_MODES,
        frames,
        sample_rate,
    )?;

    // 5.0 Hz motor-fan tremolo (42% depth) ramped into the sustain over 40 ms.
    let tremolo =
        vibraphone_tremolo_envelope(frames, sample_rate, VIBRAPHONE_TREMOLO_HZ, 0.42, 0.040)?;
    control_gain(&bar, FramePosition::new(0), &tremolo).map_err(|_| GmPresetError::DspFailure)
}

/// GM Program 13: **Marimba**.
///
/// # Target instrument characteristics
/// Deeply undercut rosewood/padauk bars tuned to `1 : 4 : 10` over tuned
/// resonators and struck with plush yarn mallets. The tone is warm, woody,
/// and strongly fundamental-centered with rapid decay and soft, short-lived
/// upper modes.
///
/// # Synthesis rationale
/// Excites a `1.0 : 4.0 : 10.0` [`crate::resonator_bank`] with a soft `280 µs`
/// yarn mallet [`impulse_atom`] (naturally rolling off high-frequency attack
/// harshness):
/// - Fundamental `1.0 * f0` carries most energy (`amp = 0.78`, fast woody
///   decay `4.2 s^-1`, `T60 ≈ 1.6 s`),
/// - Upper modes `4.0 * f0` and `10.0 * f0` are weak and quickly damped
///   (`0.14` at `14.0 s^-1`; `0.05` at `28.0 s^-1`).
pub fn gm_013_marimba(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    const MARIMBA_MODES: [(f64, f64, f64); 3] = [
        // Warm, woody fundamental with fast rosewood decay (T60 ≈ 1.64 s).
        (1.0, 4.2, 0.78),
        // Weak, short double-octave overtone.
        (4.0, 14.0, 0.14),
        // Very weak, brief mallet/bar click mode.
        (10.0, 28.0, 0.05),
    ];

    // 280 µs plush yarn mallet softens upper-mode excitation naturally.
    modal_bar_strike(
        frequency_hz,
        velocity,
        0.000_28,
        &MARIMBA_MODES,
        frames,
        sample_rate,
    )
}

/// GM Program 14: **Xylophone**.
///
/// # Target instrument characteristics
/// Hard rosewood or synthetic bars struck with hard rubber, acrylic, or wood
/// mallets, yielding a bright, crisp, dry, rapidly decaying percussive snap
/// with prominent upper bar overtones.
///
/// # Synthesis rationale
/// Shares the `1.0 : 4.0 : 10.0` bar mode structure of [`gm_013_marimba`]
/// (concert xylophones are often tuned `1:3:6`, while this preset intentionally
/// mirrors Marimba's `1:4:10` mode layout to isolate mallet/overtone/decay
/// contrast), driven by a hard `45 µs` mallet [`impulse_atom`]:
/// - Stronger upper modes `(0.50, 0.45, 0.28)` for bright, cutting bite,
/// - Faster fundamental decay (`7.5 s^-1`, `T60 ≈ 0.92 s` vs Marimba's
///   `4.2 s^-1`) with crisp, dry overtone decay `(12.0, 18.0) s^-1`.
pub fn gm_014_xylophone(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    const XYLOPHONE_MODES: [(f64, f64, f64); 3] = [
        // Fast, dry fundamental decay (T60 ≈ 0.92 s).
        (1.0, 7.5, 0.50),
        // Strong bright 2nd bar mode.
        (4.0, 12.0, 0.45),
        // Prominent crisp high-frequency woody snap.
        (10.0, 18.0, 0.28),
    ];

    // 45 µs hard acrylic/wood mallet excites upper modes vigorously.
    modal_bar_strike(
        frequency_hz,
        velocity,
        0.000_045,
        &XYLOPHONE_MODES,
        frames,
        sample_rate,
    )
}

/// GM Program 15: **Tubular Bells** (orchestral chimes).
///
/// # Target instrument characteristics
/// Long hollow brass/steel tubes suspended near the top and struck on the rim
/// with a rawhide or acrylic hammer, producing a majestic, deeply resonant,
/// long-ringing bell sound built from inharmonic transverse tube modes.
///
/// # Synthesis rationale
/// Excites an 8-mode [`crate::resonator_bank`] with a `70 µs` rawhide-hammer
/// [`impulse_atom`]. Mode frequency ratios relative to the perceived strike
/// pitch `f0` follow orchestral chime / tubular-bell acoustics (Rossing,
/// *Science of Percussion Instruments*, Ch. 13; Fletcher & Rossing):
/// - `0.50 * f0` — hum / sub-octave resonance (`damping = 0.40 s^-1`)
/// - `1.00 * f0` — prime / strike pitch reinforcement (`damping = 0.48 s^-1`, `T60 ≈ 14.4 s`)
/// - `1.19 * f0` — minor-third inharmonic bell partial (`damping = 0.62 s^-1`)
/// - `2.00 * f0` — free-free tube mode 4 / nominal (`damping = 0.72 s^-1`)
/// - `2.91 * f0` — free-free tube mode 5 (`damping = 1.05 s^-1`)
/// - `3.93 * f0` — free-free tube mode 6 (`damping = 1.50 s^-1`)
/// - `5.08 * f0` — upper metallic chime mode 7 (`damping = 2.20 s^-1`)
/// - `6.36 * f0` — metallic rim-clang mode 8 (`damping = 3.20 s^-1`)
///
/// Modes `2.00 : 2.91 : 3.93` form the near-harmonic `2:3:4` residue that
/// anchors the perceived strike tone `f0` while preserving unmistakable
/// inharmonic bell shimmer and long tail sustain.
pub fn gm_015_tubular_bells(
    frequency_hz: f64,
    velocity: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    validate_note(frequency_hz, velocity, sample_rate)?;
    if let Some(silent) = silence_if_empty_or_zero(velocity, frames)? {
        return Ok(silent);
    }

    const TUBULAR_BELL_MODES: [(f64, f64, f64); 8] = [
        (0.50, 0.40, 0.12), // Hum / sub-octave
        (1.00, 0.48, 0.28), // Prime / strike pitch (T60 ≈ 14.4 s)
        (1.19, 0.62, 0.16), // Minor-third bell partial
        (2.00, 0.72, 0.24), // Tube mode 4 (nominal)
        (2.91, 1.05, 0.17), // Tube mode 5
        (3.93, 1.50, 0.12), // Tube mode 6
        (5.08, 2.20, 0.07), // Upper shimmer mode 7
        (6.36, 3.20, 0.05), // Rim-clang mode 8
    ];

    // 70 µs rawhide/acrylic hammer impulse excites full metallic chime spectrum.
    modal_bar_strike(
        frequency_hz,
        velocity,
        0.000_07,
        &TUBULAR_BELL_MODES,
        frames,
        sample_rate,
    )
}

/// Fixed unison course detune half-spread in cents for [`gm_016_dulcimer`].
///
/// Hammered dulcimers group 2–4 thin steel strings into each unison course;
/// `±4.5 cents` (`9 cents` total spread) models natural multi-string course
/// shimmer without sounding out of tune like a honky-tonk piano (`±8 cents`).
const DULCIMER_COURSE_DETUNE_CENTS: f64 = 4.5;

/// GM Program 16: **Dulcimer** (hammered dulcimer).
///
/// # Target instrument characteristics
/// A hammered dulcimer strikes multi-string unison courses of thin steel wire
/// with lightweight wooden hammers, creating a bright, metallic, shimmering
/// chorus ring with moderate-to-long sustain.
///
/// # Synthesis rationale
/// Layers two bright [`karplus_strong`] strings representing a unison course:
/// - Detuned symmetrically by `±4.5 cents` (`f0 * 2^(±4.5/1200)`, clamped
///   strictly below Nyquist for extreme pitches),
/// - High metallic brightness `blend = 0.88` and ringing steel-wire decay
///   `damping = 0.0065` (`T60 ≈ 2.4 s` at `440 Hz`),
/// - Distinct deterministic excitation seeds (`1016`, `1116`) so the two
///   strings receive independent strike bursts, mixed equally (`0.45 * velocity`
///   each) via [`crate::mix`].
pub fn gm_016_dulcimer(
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
    let ratio = 2.0_f64.powf(DULCIMER_COURSE_DETUNE_CENTS / 1_200.0);
    let low_hz = frequency_hz / ratio;
    let high_hz = (frequency_hz * ratio).min(nyquist * 0.999);

    let per_string_amp = sample_from_f64(0.45 * velocity)?;
    let string_a = karplus_strong(KarplusStrongSpec {
        frequency_hz: low_hz,
        // Ringing steel-string decay (~0.65% loss/period -> T60 ≈ 2.4 s at A4).
        damping: 0.006_5,
        // Bright metallic hammered-wire harmonics.
        blend: 0.88,
        seed: 1_016,
        amplitude: per_string_amp,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;

    let string_b = karplus_strong(KarplusStrongSpec {
        frequency_hz: high_hz,
        damping: 0.006_5,
        blend: 0.88,
        seed: 1_116,
        amplitude: per_string_amp,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)?;

    mix_mono(&[(string_a, 1.0), (string_b, 1.0)])
}

#[cfg(test)]
mod tests {
    use super::super::test_helpers::{rms_slice, sample_rate, spectral_centroid_hz};
    use super::*;

    #[test]
    fn spectral_centroid_orders_xylophone_above_marimba() {
        let rate = sample_rate();
        let fft_size = 16_384_usize;
        let frames = FrameCount::new(fft_size as u64);
        let pitch_hz = 261.625_565_300_598_6; // C4

        let marimba = gm_013_marimba(pitch_hz, 0.8, frames, rate).unwrap();
        let xylophone = gm_014_xylophone(pitch_hz, 0.8, frames, rate).unwrap();

        let marimba_centroid = spectral_centroid_hz(&marimba, rate, fft_size);
        let xylophone_centroid = spectral_centroid_hz(&xylophone, rate, fft_size);

        assert!(
            xylophone_centroid > marimba_centroid,
            "expected Xylophone centroid ({xylophone_centroid:.1} Hz) > Marimba ({marimba_centroid:.1} Hz)"
        );
    }

    #[test]
    fn vibraphone_sustain_exhibits_amplitude_modulation_near_tremolo_rate() {
        let rate = sample_rate();
        let frames = FrameCount::new(72_000); // 1.5 s
        let vib = gm_012_vibraphone(440.0, 0.8, frames, rate).unwrap();
        let ch = vib.channel(0).unwrap();

        // Analyze sustain region [0.15 s, 1.35 s) (1.2 s = 6 cycles at 5.0 Hz) using 10 ms RMS hops.
        let hop = 480_usize; // 10 ms -> 100 Hz envelope rate
        let start_frame = 7_200_usize; // 0.15 s
        let end_frame = 64_800_usize; // 1.35 s
        let env_rate_hz = rate.get() as f64 / hop as f64;

        let log_env: Vec<f64> = ch[start_frame..end_frame]
            .chunks_exact(hop)
            .map(|window| {
                let r = rms_slice(window);
                assert!(r > 0.0, "vibraphone sustain window must be non-silent");
                r.ln()
            })
            .collect();

        // Remove linear trend from ln(rms) (which corresponds to the exponential bar decay).
        let n = log_env.len() as f64;
        let mean_x = (n - 1.0) / 2.0;
        let mean_y = log_env.iter().sum::<f64>() / n;
        let mut num = 0.0_f64;
        let mut den = 0.0_f64;
        for (i, &y) in log_env.iter().enumerate() {
            let dx = i as f64 - mean_x;
            num += dx * (y - mean_y);
            den += dx * dx;
        }
        let slope = num / den;
        let detrended: Vec<f64> = log_env
            .iter()
            .enumerate()
            .map(|(i, &y)| y - (mean_y + slope * (i as f64 - mean_x)))
            .collect();

        // Evaluate single-sided DFT magnitude across 1.0..=15.0 Hz in 0.5 Hz steps.
        let dft_mag = |freq_hz: f64| -> f64 {
            let mut re = 0.0_f64;
            let mut im = 0.0_f64;
            for (i, &x) in detrended.iter().enumerate() {
                let angle = core::f64::consts::TAU * freq_hz * (i as f64) / env_rate_hz;
                re += x * angle.cos();
                im -= x * angle.sin();
            }
            2.0 * (re * re + im * im).sqrt() / n
        };

        let mut best_freq = 0.0_f64;
        let mut best_mag = 0.0_f64;
        let mut off_band_sum = 0.0_f64;
        let mut off_band_count = 0_usize;

        for step in 2..=30 {
            let freq = step as f64 * 0.5; // 1.0..=15.0 Hz
            let mag = dft_mag(freq);
            if mag > best_mag {
                best_mag = mag;
                best_freq = freq;
            }
            if !(3.5..=6.5).contains(&freq) {
                off_band_sum += mag;
                off_band_count += 1;
            }
        }
        let off_band_mean = off_band_sum / off_band_count as f64;

        assert!(
            (4.0..=6.0).contains(&best_freq),
            "expected Vibraphone tremolo peak in 4..6 Hz, got {best_freq:.1} Hz (mag={best_mag:.4})"
        );
        assert!(
            best_mag > 0.15 && best_mag > off_band_mean * 6.0,
            "expected prominent tremolo modulation at {best_freq:.1} Hz: peak={best_mag:.4}, off_band_mean={off_band_mean:.4}"
        );
    }

    #[test]
    fn tubular_bells_retains_significantly_more_late_energy_than_xylophone() {
        let rate = sample_rate();
        let frames = FrameCount::new(48_000); // 1.0 s
        let pitch_hz = 440.0;

        let bells = gm_015_tubular_bells(pitch_hz, 0.8, frames, rate).unwrap();
        let xylo = gm_014_xylophone(pitch_hz, 0.8, frames, rate).unwrap();

        let bells_ch = bells.channel(0).unwrap();
        let xylo_ch = xylo.channel(0).unwrap();

        // Compare late [0.60 s, 1.00 s) RMS relative to early [0.00 s, 0.15 s) RMS.
        let early_end = 7_200_usize;
        let late_start = 28_800_usize;

        let bells_ratio = rms_slice(&bells_ch[late_start..]) / rms_slice(&bells_ch[..early_end]);
        let xylo_ratio = rms_slice(&xylo_ch[late_start..]) / rms_slice(&xylo_ch[..early_end]);

        assert!(
            bells_ratio > xylo_ratio * 5.0,
            "expected Tubular Bells late/early RMS ratio ({bells_ratio:.4}) >> Xylophone ({xylo_ratio:.4})"
        );
    }
}
