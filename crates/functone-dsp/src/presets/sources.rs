//! Typed source presets returning `functone-dsp` source `*Spec` structs.

use super::IpaVowelPresetId;
use crate::{
    BowedStringSpec, DampedSineSpec, Formant, FormantKeyframe, FormantSynthSpec,
    GlottalPulseLfRdSpec, HarmonicStackSpec, KarplusStrongSpec,
};
use functone_core::{FrameCount, Sample, SampleRate};

/// Static adult-male reference data for one IPA vowel preset.
///
/// Center frequencies are reference means; bandwidth and relative gain values
/// are explicitly synthesis design estimates rather than measured speech data.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IpaVowelDefinition {
    /// IPA category used by the reference table.
    pub ipa_symbol: &'static str,
    /// Stable ASCII Source Preset name.
    pub preset_id: &'static str,
    /// First three formant centers in Hz, F1 through F3.
    pub formant_hz: [f64; 3],
}

/// Small static catalog of American-English monophthong references.
///
/// F1–F3 for the 12 English categories are transcribed from the adult-male
/// means in the American-English vowel table attributed to Assmann & Katz
/// (2000), reproduced in Katz (2013), *Phonetics for Dummies*, Table 12-1.
/// No underlying token context or raw speaker data are assumed here. The /ə/
/// entry is a clearly marked design estimate based on the uniform-tube
/// male-vocal-tract reference (approximately 500/1500/2500 Hz), not a mean from
/// that 12-vowel study. See the repository MP9a record for full citations and
/// limitations.
pub const IPA_VOWEL_CATALOG: [IpaVowelDefinition; 13] = [
    IpaVowelDefinition {
        ipa_symbol: "i",
        preset_id: "ipa_vowel_i",
        formant_hz: [300.0, 2_345.0, 3_003.0],
    },
    IpaVowelDefinition {
        ipa_symbol: "ɪ",
        preset_id: "ipa_vowel_small_i",
        formant_hz: [445.0, 1_974.0, 2_654.0],
    },
    IpaVowelDefinition {
        ipa_symbol: "e",
        preset_id: "ipa_vowel_e",
        formant_hz: [497.0, 1_982.0, 2_557.0],
    },
    IpaVowelDefinition {
        ipa_symbol: "ɛ",
        preset_id: "ipa_vowel_epsilon",
        formant_hz: [534.0, 1_855.0, 2_643.0],
    },
    IpaVowelDefinition {
        ipa_symbol: "æ",
        preset_id: "ipa_vowel_ash",
        formant_hz: [694.0, 1_809.0, 2_580.0],
    },
    IpaVowelDefinition {
        ipa_symbol: "ɑ",
        preset_id: "ipa_vowel_script_a",
        formant_hz: [754.0, 1_214.0, 2_468.0],
    },
    IpaVowelDefinition {
        ipa_symbol: "ɔ",
        preset_id: "ipa_vowel_open_o",
        formant_hz: [654.0, 1_081.0, 2_564.0],
    },
    IpaVowelDefinition {
        ipa_symbol: "o",
        preset_id: "ipa_vowel_o",
        formant_hz: [523.0, 1_182.0, 2_390.0],
    },
    IpaVowelDefinition {
        ipa_symbol: "ʊ",
        preset_id: "ipa_vowel_upsilon",
        formant_hz: [426.0, 1_376.0, 2_364.0],
    },
    IpaVowelDefinition {
        ipa_symbol: "u",
        preset_id: "ipa_vowel_u",
        formant_hz: [353.0, 1_373.0, 2_321.0],
    },
    IpaVowelDefinition {
        ipa_symbol: "ʌ",
        preset_id: "ipa_vowel_wedge",
        formant_hz: [638.0, 1_455.0, 2_539.0],
    },
    IpaVowelDefinition {
        ipa_symbol: "ə",
        preset_id: "ipa_vowel_schwa",
        formant_hz: [500.0, 1_500.0, 2_500.0],
    },
    IpaVowelDefinition {
        ipa_symbol: "ɝ",
        preset_id: "ipa_vowel_rhotic_schwa",
        formant_hz: [523.0, 1_457.0, 1_686.0],
    },
];

/// Shared estimated 3 dB bandwidths used by the IPA catalog (F1..F3, Hz).
pub const IPA_VOWEL_BANDWIDTH_HZ: [f64; 3] = [80.0, 120.0, 180.0];

/// Shared estimated linear resonator gains used by the IPA catalog (F1..F3).
pub const IPA_VOWEL_RELATIVE_AMPLITUDES: [f64; 3] = [1.0, 0.55, 0.25];

/// Builds an IPA catalog vowel with the shared static FormantSynth design.
///
/// Center values come from [`IPA_VOWEL_CATALOG`]. Bandwidths (80/120/180 Hz),
/// relative gains (1/0.55/0.25), and the excitation settings are design
/// estimates shared by all entries, not speaker measurements. The shared
/// excitation amplitude is 0.01 to preserve output headroom across the
/// selected resonances.
pub fn ipa_vowel(
    vowel: IpaVowelPresetId,
    frequency_hz: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> FormantSynthSpec {
    let definition = IPA_VOWEL_CATALOG[vowel.index()];
    static_ipa_vowel(frequency_hz, definition.formant_hz, frames, sample_rate)
}

fn static_ipa_vowel(
    frequency_hz: f64,
    centers: [f64; 3],
    frames: FrameCount,
    sample_rate: SampleRate,
) -> FormantSynthSpec {
    FormantSynthSpec {
        frequency_hz,
        open_quotient: 0.6,
        skew: 0.7,
        amplitude: Sample::from_f64(0.01).expect("0.01 is finite and within Q4.28 range"),
        keyframes: vec![FormantKeyframe {
            at_frame: 0,
            formants: [
                Formant {
                    frequency_hz: centers[0],
                    bandwidth_hz: IPA_VOWEL_BANDWIDTH_HZ[0],
                    amplitude: IPA_VOWEL_RELATIVE_AMPLITUDES[0],
                },
                Formant {
                    frequency_hz: centers[1],
                    bandwidth_hz: IPA_VOWEL_BANDWIDTH_HZ[1],
                    amplitude: IPA_VOWEL_RELATIVE_AMPLITUDES[1],
                },
                Formant {
                    frequency_hz: centers[2],
                    bandwidth_hz: IPA_VOWEL_BANDWIDTH_HZ[2],
                    amplitude: IPA_VOWEL_RELATIVE_AMPLITUDES[2],
                },
            ]
            .to_vec(),
        }],
        vibrato_rate_hz: 0.0,
        vibrato_depth: 0.0,
        frames,
        sample_rate,
    }
}

/// Soft, warm classical nylon-string plucked tone (`KarplusStrong`).
///
/// Uses a low brightness `blend` (`0.10`, close to the classic two-point
/// averaging low-pass) so high harmonics decay quickly like nylon strings,
/// paired with moderate loop `damping` (`0.008`).
pub fn karplus_nylon(
    frequency_hz: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> KarplusStrongSpec {
    KarplusStrongSpec {
        frequency_hz,
        // Gentle per-period feedback loss (~0.8%) for warm classical guitar sustain.
        damping: 0.008,
        // Strong two-point low-pass darkening characteristic of nylon strings.
        blend: 0.10,
        // Explicit deterministic SplitMix64 excitation seed.
        seed: 1,
        // Leaves headroom below 0 dBFS.
        amplitude: Sample::from_f64(0.8).expect("0.8 is finite and within Q4.28 range"),
        frames,
        sample_rate,
    }
}

/// Bright acoustic steel-string plucked tone (`KarplusStrong`).
///
/// Uses a high brightness `blend` (`0.75`) to retain upper-harmonic sparkle
/// and low loop `damping` (`0.003`) for longer steel-string sustain.
pub fn karplus_steel(
    frequency_hz: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> KarplusStrongSpec {
    KarplusStrongSpec {
        frequency_hz,
        // Low per-period feedback loss (~0.3%) for sustained steel-string ring.
        damping: 0.003,
        // Mostly open loop low-pass to preserve crisp high-frequency partials.
        blend: 0.75,
        // Explicit deterministic SplitMix64 excitation seed.
        seed: 2,
        amplitude: Sample::from_f64(0.8).expect("0.8 is finite and within Q4.28 range"),
        frames,
        sample_rate,
    }
}

/// Piano-like harmonic partial stack (`HarmonicStack`).
///
/// Sums 16 harmonic partials with moderate `1 / n^1.2` spectral rolloff
/// (~`-7.2 dB/octave`) and partial-order-proportional exponential decay
/// (`1.4 * n s^-1`), so upper overtones die out faster than the fundamental.
pub fn harmonic_piano(
    frequency_hz: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> HarmonicStackSpec {
    HarmonicStackSpec {
        frequency_hz,
        // 16 harmonics cover struck-string brilliance up to 4 octaves above f0.
        partials: 16,
        // Moderate ~-7.2 dB/octave amplitude rolloff typical of piano middle register.
        rolloff: 1.2,
        // Base decay 1.4 s^-1 (~5 s T60 on fundamental; faster on upper partials).
        decay_rate_per_second: 1.4,
        // Scaled down so the constructive sum of 16 partials (sum n^-1.2 ≈ 2.66) stays below 1.0.
        amplitude: Sample::from_f64(0.35).expect("0.35 is finite and within Q4.28 range"),
        phase_cycles: 0.0,
        frames,
        sample_rate,
    }
}

/// Clear high-pitched bell tone with long exponential ring (`DampedSine`).
///
/// Fixed at C6 (`1046.50 Hz`, A4 = 440 Hz 12-TET) with slow exponential
/// damping (`0.8 s^-1`, `T60 ≈ 8.6 s`).
pub fn damped_bell(frames: FrameCount, sample_rate: SampleRate) -> DampedSineSpec {
    DampedSineSpec {
        // C6 in 12-TET (440 * 2^(15/12) ≈ 1046.50 Hz): bright bell register.
        frequency_hz: 1_046.502_261_202_394_5,
        // Slow exponential damping (T60 = ln(1000) / 0.8 ≈ 8.6 s) for metallic ring.
        damping_rate_per_second: 0.8,
        amplitude: Sample::from_f64(0.8).expect("0.8 is finite and within Q4.28 range"),
        phase_cycles: 0.0,
        frames,
        sample_rate,
    }
}

/// Helper building a single-keyframe dry vowel [`FormantSynthSpec`].
///
/// Adult-male Japanese 5-vowel formant center frequencies (`F1..F3`) follow
/// Kasuya, Suzuki & Kido (1968), *"Changes in pitch and first three formant
/// frequencies of five Japanese vowels with age and sex of speakers"*,
/// J. Acoust. Soc. Jpn. 24(6), 355–364; formant bandwidths (`60–150 Hz`) and
/// relative resonator gains follow Klatt (1980) / Fant (1973) vocal-tract
/// synthesis conventions.
fn static_japanese_vowel(
    frequency_hz: f64,
    formants: [Formant; 3],
    frames: FrameCount,
    sample_rate: SampleRate,
) -> FormantSynthSpec {
    FormantSynthSpec {
        frequency_hz,
        // Standard modal Rosenberg glottal open quotient (60% open phase).
        open_quotient: 0.6,
        // Faster glottal closing than opening (70% opening skew).
        skew: 0.7,
        // Conservative excitation amplitude leaving headroom for resonant formant gain.
        amplitude: Sample::from_f64(0.15).expect("0.15 is finite and within Q4.28 range"),
        keyframes: vec![FormantKeyframe {
            at_frame: 0,
            formants: formants.to_vec(),
        }],
        vibrato_rate_hz: 0.0,
        vibrato_depth: 0.0,
        frames,
        sample_rate,
    }
}

/// Standalone Japanese vowel 「あ」 (`/a/`, `FormantSynth`).
///
/// Formants (`F1 = 750 Hz`, `F2 = 1200 Hz`, `F3 = 2600 Hz`) follow Kasuya,
/// Suzuki & Kido (1968) adult-male Japanese vowel averages with Klatt (1980)
/// typical formant bandwidths.
pub fn formant_vowel_a(
    frequency_hz: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> FormantSynthSpec {
    static_japanese_vowel(
        frequency_hz,
        [
            Formant {
                frequency_hz: 750.0,
                bandwidth_hz: 80.0,
                amplitude: 1.0,
            },
            Formant {
                frequency_hz: 1_200.0,
                bandwidth_hz: 100.0,
                amplitude: 0.7,
            },
            Formant {
                frequency_hz: 2_600.0,
                bandwidth_hz: 130.0,
                amplitude: 0.3,
            },
        ],
        frames,
        sample_rate,
    )
}

/// Standalone Japanese vowel 「い」 (`/i/`, `FormantSynth`).
///
/// Formants (`F1 = 280 Hz`, `F2 = 2250 Hz`, `F3 = 3000 Hz`) follow Kasuya,
/// Suzuki & Kido (1968) adult-male Japanese vowel averages with Klatt (1980)
/// typical formant bandwidths.
pub fn formant_vowel_i(
    frequency_hz: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> FormantSynthSpec {
    static_japanese_vowel(
        frequency_hz,
        [
            Formant {
                frequency_hz: 280.0,
                bandwidth_hz: 60.0,
                amplitude: 1.0,
            },
            Formant {
                frequency_hz: 2_250.0,
                bandwidth_hz: 110.0,
                amplitude: 0.5,
            },
            Formant {
                frequency_hz: 3_000.0,
                bandwidth_hz: 150.0,
                amplitude: 0.25,
            },
        ],
        frames,
        sample_rate,
    )
}

/// Standalone Japanese vowel 「う」 (`/ɯ/`, `FormantSynth`).
///
/// Formants (`F1 = 320 Hz`, `F2 = 1150 Hz`, `F3 = 2350 Hz`) follow Kasuya,
/// Suzuki & Kido (1968) adult-male Japanese vowel averages with Klatt (1980)
/// typical formant bandwidths.
pub fn formant_vowel_u(
    frequency_hz: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> FormantSynthSpec {
    static_japanese_vowel(
        frequency_hz,
        [
            Formant {
                frequency_hz: 320.0,
                bandwidth_hz: 65.0,
                amplitude: 1.0,
            },
            Formant {
                frequency_hz: 1_150.0,
                bandwidth_hz: 95.0,
                amplitude: 0.45,
            },
            Formant {
                frequency_hz: 2_350.0,
                bandwidth_hz: 130.0,
                amplitude: 0.2,
            },
        ],
        frames,
        sample_rate,
    )
}

/// Standalone Japanese vowel 「え」 (`/e/`, `FormantSynth`).
///
/// Formants (`F1 = 480 Hz`, `F2 = 1950 Hz`, `F3 = 2650 Hz`) follow Kasuya,
/// Suzuki & Kido (1968) adult-male Japanese vowel averages with Klatt (1980)
/// typical formant bandwidths.
pub fn formant_vowel_e(
    frequency_hz: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> FormantSynthSpec {
    static_japanese_vowel(
        frequency_hz,
        [
            Formant {
                frequency_hz: 480.0,
                bandwidth_hz: 70.0,
                amplitude: 1.0,
            },
            Formant {
                frequency_hz: 1_950.0,
                bandwidth_hz: 105.0,
                amplitude: 0.6,
            },
            Formant {
                frequency_hz: 2_650.0,
                bandwidth_hz: 140.0,
                amplitude: 0.25,
            },
        ],
        frames,
        sample_rate,
    )
}

/// Standalone Japanese vowel 「お」 (`/o/`, `FormantSynth`).
///
/// Formants (`F1 = 480 Hz`, `F2 = 850 Hz`, `F3 = 2500 Hz`) follow Kasuya,
/// Suzuki & Kido (1968) adult-male Japanese vowel averages with Klatt (1980)
/// typical formant bandwidths.
pub fn formant_vowel_o(
    frequency_hz: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> FormantSynthSpec {
    static_japanese_vowel(
        frequency_hz,
        [
            Formant {
                frequency_hz: 480.0,
                bandwidth_hz: 70.0,
                amplitude: 1.0,
            },
            Formant {
                frequency_hz: 850.0,
                bandwidth_hz: 85.0,
                amplitude: 0.55,
            },
            Formant {
                frequency_hz: 2_500.0,
                bandwidth_hz: 130.0,
                amplitude: 0.2,
            },
        ],
        frames,
        sample_rate,
    )
}

/// Pressed / tense glottal voice source (`GlottalPulseLfRd`, `Rd = 0.5`).
///
/// Uses Fant (1995) `Rd = 0.5` (within the `0.3–0.7` pressed phonation range),
/// yielding a sharp return phase and rich high-frequency harmonic energy.
pub fn glottal_lf_pressed(
    frequency_hz: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> GlottalPulseLfRdSpec {
    GlottalPulseLfRdSpec {
        frequency_hz,
        // Fant (1995) pressed / tense phonation range (0.3..0.7).
        rd: 0.5,
        amplitude: Sample::from_f64(0.8).expect("0.8 is finite and within Q4.28 range"),
        phase_cycles: 0.0,
        frames,
        sample_rate,
    }
}

/// Modal / neutral glottal voice source (`GlottalPulseLfRd`, `Rd = 1.0`).
///
/// Uses Fant (1995) canonical modal reference `Rd = 1.0`.
pub fn glottal_lf_modal(
    frequency_hz: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> GlottalPulseLfRdSpec {
    GlottalPulseLfRdSpec {
        frequency_hz,
        // Fant (1995) canonical modal phonation reference.
        rd: 1.0,
        amplitude: Sample::from_f64(0.8).expect("0.8 is finite and within Q4.28 range"),
        phase_cycles: 0.0,
        frames,
        sample_rate,
    }
}

/// Breathy / lax glottal voice source (`GlottalPulseLfRd`, `Rd = 2.2`).
///
/// Uses Fant (1995) `Rd = 2.2` (within the `1.7–2.7` breathy phonation range),
/// producing a gentle return phase and steep high-frequency spectral tilt.
pub fn glottal_lf_breathy(
    frequency_hz: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> GlottalPulseLfRdSpec {
    GlottalPulseLfRdSpec {
        frequency_hz,
        // Fant (1995) breathy / lax phonation range (1.7..2.7).
        rd: 2.2,
        amplitude: Sample::from_f64(0.8).expect("0.8 is finite and within Q4.28 range"),
        phase_cycles: 0.0,
        frames,
        sample_rate,
    }
}

/// Standard bowed-string tone (`BowedString`).
///
/// Places bow pressure (`0.55`) and bow velocity (`0.60`) comfortably inside
/// the Helmholtz stick-slip self-oscillation region with low waveguide loss.
pub fn bowed_string_standard(
    frequency_hz: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> BowedStringSpec {
    BowedStringSpec {
        frequency_hz,
        // Mid-range bow pressure for stable Helmholtz stick-slip oscillation.
        bow_pressure: 0.55,
        // Steady mezzo-forte bow velocity.
        bow_velocity: 0.60,
        // Low loop loss (0.5% per period) so string sustain tracks bow energy smoothly.
        damping: 0.005,
        // Explicit deterministic SplitMix64 seed for initial micro-noise excitation.
        seed: 1,
        amplitude: Sample::from_f64(0.75).expect("0.75 is finite and within Q4.28 range"),
        frames,
        sample_rate,
    }
}
