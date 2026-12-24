//! Typed effect presets returning `functone-dsp` effect `*Spec` structs.

use crate::{
    AutoPanSpec, AutoWahSpec, DistortionSpec, FdnReverbSpec, GuitarAmpKind, GuitarAmpSpec,
    GuitarCabinetSpec, LfoWahSpec, ModulatedDelaySpec, ReverbSpec, RotarySpeakerSpec,
    StereoChorusSpec, StereoFdnReverbEarlyReflectionsSpec, StereoFdnReverbSpec, TapeSimSpec,
    TremoloSpec, VocoderSpec, WaveshaperKind,
};
use functone_core::SampleRate;

/// Auto Wah with an upward envelope sweep.
pub fn auto_wah_funk(sample_rate: SampleRate) -> AutoWahSpec {
    auto_wah(false, sample_rate)
}

/// Auto Wah with a downward envelope sweep.
pub fn auto_wah_reverse(sample_rate: SampleRate) -> AutoWahSpec {
    auto_wah(true, sample_rate)
}

fn auto_wah(reverse: bool, sample_rate: SampleRate) -> AutoWahSpec {
    AutoWahSpec {
        min_frequency_hz: 350.0,
        max_frequency_hz: 2000.0,
        q: 4.0,
        mix: 0.85,
        attack_seconds: 0.005,
        release_seconds: 0.120,
        envelope_low_dbfs: -45.0,
        envelope_high_dbfs: -18.0,
        sweep_direction: if reverse {
            crate::WahSweepDirection::Down
        } else {
            crate::WahSweepDirection::Up
        },
        sample_rate,
    }
}

/// Classic 2 Hz LFO-controlled Wah.
pub fn lfo_wah_classic(sample_rate: SampleRate) -> LfoWahSpec {
    LfoWahSpec {
        min_frequency_hz: 350.0,
        max_frequency_hz: 2000.0,
        q: 4.0,
        mix: 0.85,
        rate_hz: 2.0,
        phase_cycles: 0.0,
        sample_rate,
    }
}

/// Mild Tanh saturation.
pub fn waveshaper_soft_saturation() -> crate::WaveshaperSpec {
    crate::WaveshaperSpec {
        kind: WaveshaperKind::Tanh,
        drive: 1.5,
        mix: 0.75,
    }
}

pub fn guitar_amp_clean(sample_rate: SampleRate) -> GuitarAmpSpec {
    GuitarAmpSpec {
        kind: GuitarAmpKind::Clean,
        drive: 1.0,
        bass_db: 0.0,
        mid_db: 0.0,
        treble_db: 0.0,
        master_db: 0.0,
        oversample_factor: 1,
        sample_rate,
    }
}

pub fn guitar_amp_crunch(sample_rate: SampleRate) -> GuitarAmpSpec {
    GuitarAmpSpec {
        kind: GuitarAmpKind::Tanh,
        drive: 4.0,
        bass_db: 0.0,
        mid_db: 2.0,
        treble_db: -1.0,
        master_db: -5.0,
        oversample_factor: 4,
        sample_rate,
    }
}

pub fn guitar_amp_high_gain(sample_rate: SampleRate) -> GuitarAmpSpec {
    GuitarAmpSpec {
        kind: GuitarAmpKind::HardClip,
        drive: 8.0,
        bass_db: -1.0,
        mid_db: 1.0,
        treble_db: -2.0,
        master_db: -10.0,
        oversample_factor: 8,
        sample_rate,
    }
}

pub fn guitar_cabinet_warm(sample_rate: SampleRate) -> GuitarCabinetSpec {
    GuitarCabinetSpec {
        low_cut_hz: 70.0,
        resonance_hz: 120.0,
        resonance_gain_db: 2.0,
        mid_hz: 1500.0,
        mid_gain_db: 1.0,
        high_cut_hz: 4000.0,
        sample_rate,
    }
}

pub fn guitar_cabinet_bright(sample_rate: SampleRate) -> GuitarCabinetSpec {
    GuitarCabinetSpec {
        low_cut_hz: 80.0,
        resonance_hz: 120.0,
        resonance_gain_db: 2.0,
        mid_hz: 2000.0,
        mid_gain_db: 2.0,
        high_cut_hz: 5000.0,
        sample_rate,
    }
}

/// Chorus-like mono or multichannel modulation using the shared Modulated Delay DSP.
pub fn modulated_delay_chorus(sample_rate: SampleRate) -> ModulatedDelaySpec {
    ModulatedDelaySpec {
        base_delay_seconds: 0.020,
        depth_seconds: 0.002,
        rate_hz: 0.8,
        phase_cycles: 0.0,
        feedback: 0.0,
        mix: 0.30,
        sample_rate,
    }
}

/// Full-wet short-delay pitch modulation using the shared Modulated Delay DSP.
pub fn modulated_delay_vibrato(sample_rate: SampleRate) -> ModulatedDelaySpec {
    ModulatedDelaySpec {
        base_delay_seconds: 0.008,
        depth_seconds: 0.002,
        rate_hz: 4.0,
        phase_cycles: 0.0,
        feedback: 0.0,
        mix: 1.0,
        sample_rate,
    }
}

/// Feedback short-delay comb modulation using the shared Modulated Delay DSP.
pub fn modulated_delay_flanger(sample_rate: SampleRate) -> ModulatedDelaySpec {
    ModulatedDelaySpec {
        base_delay_seconds: 0.003,
        depth_seconds: 0.0015,
        rate_hz: 0.3,
        phase_cycles: 0.0,
        feedback: 0.65,
        mix: 0.50,
        sample_rate,
    }
}

/// Subtle Stereo Chorus with a quarter-cycle right-channel phase offset.
pub fn stereo_chorus_subtle(sample_rate: SampleRate) -> StereoChorusSpec {
    StereoChorusSpec {
        base_delay_seconds: 0.020,
        depth_seconds: 0.002,
        rate_hz: 0.8,
        phase_cycles: 0.0,
        phase_offset_cycles: 0.25,
        mix: 0.30,
        sample_rate,
    }
}

/// Deeper Stereo Chorus with a half-cycle right-channel phase offset.
pub fn stereo_chorus_deep(sample_rate: SampleRate) -> StereoChorusSpec {
    StereoChorusSpec {
        base_delay_seconds: 0.025,
        depth_seconds: 0.004,
        rate_hz: 0.9,
        phase_cycles: 0.0,
        phase_offset_cycles: 0.5,
        mix: 0.45,
        sample_rate,
    }
}

/// Classic non-boosting amplitude modulation.
pub fn tremolo_classic(sample_rate: SampleRate) -> TremoloSpec {
    TremoloSpec {
        rate_hz: 4.0,
        depth: 0.5,
        phase_cycles: 0.0,
        sample_rate,
    }
}

/// Slow stereo position modulation with attenuation-only balance for Stereo input.
pub fn auto_pan_slow(sample_rate: SampleRate) -> AutoPanSpec {
    AutoPanSpec {
        rate_hz: 0.5,
        depth: 0.8,
        phase_cycles: 0.0,
        sample_rate,
    }
}

/// Compact fixed-tap room using the shared stereo FDN. Always outputs stereo.
pub fn stereo_fdn_reverb_small_room(
    sample_rate: SampleRate,
) -> StereoFdnReverbEarlyReflectionsSpec {
    stereo_fdn_preset([0.7, 0.55, 0.25, 0.22, 0.75, 0.006], 0.45, sample_rate)
}

/// Mid-sized chamber using the shared stereo FDN. Always outputs stereo.
pub fn stereo_fdn_reverb_chamber(sample_rate: SampleRate) -> StereoFdnReverbEarlyReflectionsSpec {
    stereo_fdn_preset([1.3, 0.42, 0.50, 0.28, 0.85, 0.012], 0.35, sample_rate)
}

/// Long, wide hall using the shared stereo FDN. Always outputs stereo.
pub fn stereo_fdn_reverb_hall(sample_rate: SampleRate) -> StereoFdnReverbEarlyReflectionsSpec {
    stereo_fdn_preset([2.4, 0.35, 0.80, 0.28, 1.00, 0.022], 0.20, sample_rate)
}

/// Bright plate-style preset; it is not a physical metal-plate simulation.
pub fn stereo_fdn_reverb_plate_style(
    sample_rate: SampleRate,
) -> StereoFdnReverbEarlyReflectionsSpec {
    stereo_fdn_preset([1.8, 0.22, 0.65, 0.25, 0.95, 0.010], 0.10, sample_rate)
}

fn stereo_fdn_preset(
    [decay_seconds, damping, size, mix, width, predelay_seconds]: [f64; 6],
    early_reflections_mix: f64,
    sample_rate: SampleRate,
) -> StereoFdnReverbEarlyReflectionsSpec {
    StereoFdnReverbEarlyReflectionsSpec {
        reverb: StereoFdnReverbSpec {
            decay_seconds,
            damping,
            size,
            mix,
            width,
            predelay_seconds,
            sample_rate,
        },
        early_reflections_mix,
    }
}

/// Tight, warm small-room algorithmic reverb (`Reverb`).
///
/// Short comb feedback (`room_size = 0.35`), moderate high-frequency damping
/// (`0.55`), and subtle wet balance (`mix = 0.25`) for intimate room ambience.
pub fn reverb_small_room(sample_rate: SampleRate) -> ReverbSpec {
    ReverbSpec {
        // Short comb feedback (~0.80 effective loop gain) for compact room decay.
        room_size: 0.35,
        // Moderate HF absorption representing soft domestic room surfaces.
        damping: 0.55,
        // 25% wet ambience preserving direct dry clarity.
        mix: 0.25,
        sample_rate,
    }
}

/// Lush concert-hall algorithmic reverb (`Reverb`).
///
/// Long comb feedback (`room_size = 0.85`), lighter HF damping (`0.30`), and
/// generous wet mix (`0.40`).
pub fn reverb_hall(sample_rate: SampleRate) -> ReverbSpec {
    ReverbSpec {
        // High comb feedback (~0.94 effective loop gain) for long hall tail.
        room_size: 0.85,
        // Lighter HF damping to retain concert-hall air and shimmer.
        damping: 0.30,
        // 40% wet balance suitable for orchestral or pad spaces.
        mix: 0.40,
        sample_rate,
    }
}

/// Natural concert-hall 8-line Hadamard FDN reverb (`FdnReverb`).
///
/// Targets a `2.2 s` T60 (typical symphonic hall range `1.8–2.4 s`) with large
/// room scaling (`size = 0.75` → `1.19x` base delays) and moderate air/wall
/// HF damping (`0.35`).
pub fn fdn_reverb_natural_hall(sample_rate: SampleRate) -> FdnReverbSpec {
    FdnReverbSpec {
        // Classic concert-hall T60 (~2.2 seconds).
        decay_seconds: 2.2,
        // Natural HF rolloff inside the 8 delay lines.
        damping: 0.35,
        // Maps to 0.25 + 1.25 * 0.75 ≈ 1.19x prime delay scale for dense hall reflections.
        size: 0.75,
        // Balanced 35% wet tail.
        mix: 0.35,
        sample_rate,
    }
}

/// Subtle studio master tape coloration (`TapeSim`).
///
/// Gentle `tanh` saturation (`drive = 1.4`), minimal wow/flutter (`0.08`,
/// `≈ ±0.24 ms`), open top end (`brightness = 0.75`, `≈ 11.5 kHz`), and very
/// low hiss (`0.05`).
pub fn tape_subtle(sample_rate: SampleRate) -> TapeSimSpec {
    TapeSimSpec {
        // Mild pre-saturation drive for subtle harmonic rounding.
        drive: 1.4,
        // Very light transport wobble (~±0.24 ms excursion).
        wow_flutter_depth: 0.08,
        // Gentle HF rolloff (~11.5 kHz Butterworth low-pass).
        brightness: 0.75,
        // Quiet studio tape hiss floor (~-52 dBFS peak).
        hiss_level: 0.05,
        // 100% through the tape path.
        mix: 1.0,
        // Explicit deterministic SplitMix64 seed.
        seed: 101,
        sample_rate,
    }
}

/// Aged, lo-fi worn cassette tape (`TapeSim`).
///
/// Pronounced saturation (`drive = 3.0`), strong wow/flutter (`0.55`,
/// `≈ ±1.65 ms`), dark top-end rolloff (`brightness = 0.25`, `≈ 4.7 kHz`), and
/// prominent hiss (`0.45`).
pub fn tape_worn(sample_rate: SampleRate) -> TapeSimSpec {
    TapeSimSpec {
        // Noticeable soft-clipping tape compression.
        drive: 3.0,
        // Strong worn-transport pitch drift (~±1.65 ms excursion).
        wow_flutter_depth: 0.55,
        // Dark cassette-style rolloff (~4.7 kHz low-pass).
        brightness: 0.25,
        // Clearly audible tape hiss (~-33 dBFS peak).
        hiss_level: 0.45,
        mix: 1.0,
        seed: 202,
        sample_rate,
    }
}

/// Warm mild overdrive (`Distortion`).
///
/// Uses smooth `WaveshaperKind::Tanh` with modest `drive = 2.5`, warm upper
/// tone rolloff (`tone = 0.65`, `≈ 6.5 kHz`), and `4x` sinc oversampling.
pub fn distortion_light_drive(sample_rate: SampleRate) -> DistortionSpec {
    DistortionSpec {
        // Smooth odd-harmonic soft saturation.
        kind: WaveshaperKind::Tanh,
        // Gentle overdrive gain.
        drive: 2.5,
        // Open-warm post-shaper low-pass (~6.5 kHz).
        tone: 0.65,
        // Slightly blended with dry (85% wet) for dynamic attack retention.
        mix: 0.85,
        // 4x windowed-sinc oversampling suppresses mild-drive aliasing cleanly.
        oversample_factor: 4,
        sample_rate,
    }
}

/// Aggressive high-gain hard-clipping distortion (`Distortion`).
///
/// Uses `WaveshaperKind::HardClip` with `drive = 12.0`, cabinet-like top-end
/// taming (`tone = 0.45`, `≈ 3.7 kHz`), and `8x` sinc oversampling to control
/// severe aliasing from hard clipping.
pub fn distortion_heavy(sample_rate: SampleRate) -> DistortionSpec {
    DistortionSpec {
        // Aggressive hard-clipping transfer curve.
        kind: WaveshaperKind::HardClip,
        // High input gain (~+21.6 dB) pushing deep into clipping.
        drive: 12.0,
        // Cabinet-like post-clipping low-pass (~3.7 kHz) to tame harshness.
        tone: 0.45,
        mix: 1.0,
        // 8x windowed-sinc oversampling for clean high-gain harmonics.
        oversample_factor: 8,
        sample_rate,
    }
}

/// Standard 16-band talking-synth channel vocoder (`Vocoder`).
///
/// Covers vocal fundamentals through sibilants (`150–7500 Hz`) with classic
/// 16-band logarithmic spacing, `12 ms` syllabic envelope smoothing, and
/// `unvoiced_mix = 0.65` for intelligible fricative consonants.
pub fn vocoder_talking_synth(sample_rate: SampleRate) -> VocoderSpec {
    VocoderSpec {
        // Classic 16-band hardware vocoder filterbank density.
        bands: 16,
        // Lower speech band covering typical vocal fundamentals.
        lowest_hz: 150.0,
        // Upper speech band extending into /s/ and /ʃ/ sibilance.
        highest_hz: 7_500.0,
        // Articulate bandpass selectivity without excessive ringing.
        q: 6.0,
        // 12 ms envelope follower tracking syllabic modulation cleanly.
        envelope_seconds: 0.012,
        // Explicit deterministic SplitMix64 seed for unvoiced noise carrier.
        seed: 303,
        // Balanced unvoiced consonant injection preserving voiced carrier pitch.
        unvoiced_mix: 0.65,
        sample_rate,
    }
}

/// Classic Leslie "Chorale" slow rotary speaker (`RotarySpeaker`).
///
/// Models a Leslie 122 at chorale speed (`horn = 0.8 Hz`, `drum = 0.7 Hz`,
/// `800 Hz` crossover, `1.2 s` inertia ramp).
pub fn rotary_slow(sample_rate: SampleRate) -> RotarySpeakerSpec {
    RotarySpeakerSpec {
        // Leslie 122 chorale horn rotation (~48 RPM = 0.8 Hz).
        horn_rate_hz: 0.8,
        // Leslie 122 chorale bass drum rotation (~42 RPM = 0.7 Hz, opposite direction).
        drum_rate_hz: 0.7,
        // Mechanical rotor inertia time constant.
        ramp_seconds: 1.2,
        // Standard Leslie 122 800 Hz horn/drum crossover.
        crossover_hz: 800.0,
        // Subtle 0.8 ms Doppler delay excursion.
        depth_seconds: 0.000_8,
        // Moderate cabinet AM depth.
        am_depth: 0.35,
        mix: 1.0,
        sample_rate,
    }
}

/// Classic Leslie "Tremolo" fast rotary speaker (`RotarySpeaker`).
///
/// Models a Leslie 122 at tremolo speed (`horn = 6.8 Hz`, `drum = 5.8 Hz`,
/// `800 Hz` crossover, `1.5 s` spin-up ramp).
pub fn rotary_fast(sample_rate: SampleRate) -> RotarySpeakerSpec {
    RotarySpeakerSpec {
        // Leslie 122 tremolo horn rotation (~408 RPM = 6.8 Hz).
        horn_rate_hz: 6.8,
        // Leslie 122 tremolo bass drum rotation (~348 RPM = 5.8 Hz).
        drum_rate_hz: 5.8,
        // Slightly longer spin-up inertia ramp.
        ramp_seconds: 1.5,
        // Standard Leslie 122 800 Hz horn/drum crossover.
        crossover_hz: 800.0,
        // Pronounced 1.2 ms Doppler delay excursion at high rotor speed.
        depth_seconds: 0.001_2,
        // Stronger cabinet directional AM modulation.
        am_depth: 0.55,
        mix: 1.0,
        sample_rate,
    }
}
