//! Curated, typed DSP presets organized by category.
//!
//! - [`sources`] and [`effects`] return single-operation `functone-dsp`
//!   `*Spec` structs directly so all values stay strongly typed and ready for
//!   future project-format serialization.
//! - [`gm`] provides General MIDI Level 1 synthesis functions that compose one
//!   or more existing `functone-dsp` operations directly into an
//!   [`functone_core::AudioBuffer`].

pub mod effects;
pub mod gm;
pub mod sources;

use crate::AudioOp;
use functone_core::{FrameCount, SampleRate};

/// Stable identities for entries in the initial IPA vowel catalog.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum IpaVowelPresetId {
    I,
    SmallI,
    E,
    Epsilon,
    Ash,
    ScriptA,
    OpenO,
    O,
    Upsilon,
    U,
    Wedge,
    Schwa,
    RhoticSchwa,
}

impl IpaVowelPresetId {
    /// Index in the static catalog.
    pub const fn index(self) -> usize {
        match self {
            Self::I => 0,
            Self::SmallI => 1,
            Self::E => 2,
            Self::Epsilon => 3,
            Self::Ash => 4,
            Self::ScriptA => 5,
            Self::OpenO => 6,
            Self::O => 7,
            Self::Upsilon => 8,
            Self::U => 9,
            Self::Wedge => 10,
            Self::Schwa => 11,
            Self::RhoticSchwa => 12,
        }
    }

    const fn from_index(index: usize) -> Option<Self> {
        Some(match index {
            0 => Self::I,
            1 => Self::SmallI,
            2 => Self::E,
            3 => Self::Epsilon,
            4 => Self::Ash,
            5 => Self::ScriptA,
            6 => Self::OpenO,
            7 => Self::O,
            8 => Self::Upsilon,
            9 => Self::U,
            10 => Self::Wedge,
            11 => Self::Schwa,
            12 => Self::RhoticSchwa,
            _ => return None,
        })
    }
}

/// Enumerates every built-in source preset in [`sources`].
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum SourcePresetId {
    KarplusNylon,
    KarplusSteel,
    HarmonicPiano,
    DampedBell,
    FormantVowelA,
    FormantVowelI,
    FormantVowelU,
    FormantVowelE,
    FormantVowelO,
    IpaVowelI,
    IpaVowelSmallI,
    IpaVowelE,
    IpaVowelEpsilon,
    IpaVowelAsh,
    IpaVowelScriptA,
    IpaVowelOpenO,
    IpaVowelO,
    IpaVowelUpsilon,
    IpaVowelU,
    IpaVowelWedge,
    IpaVowelSchwa,
    IpaVowelRhoticSchwa,
    GlottalLfPressed,
    GlottalLfModal,
    GlottalLfBreathy,
    BowedStringStandard,
}

/// Complete catalog of all built-in source presets.
pub const ALL_SOURCE_PRESETS: [SourcePresetId; 26] = [
    SourcePresetId::KarplusNylon,
    SourcePresetId::KarplusSteel,
    SourcePresetId::HarmonicPiano,
    SourcePresetId::DampedBell,
    SourcePresetId::FormantVowelA,
    SourcePresetId::FormantVowelI,
    SourcePresetId::FormantVowelU,
    SourcePresetId::FormantVowelE,
    SourcePresetId::FormantVowelO,
    SourcePresetId::IpaVowelI,
    SourcePresetId::IpaVowelSmallI,
    SourcePresetId::IpaVowelE,
    SourcePresetId::IpaVowelEpsilon,
    SourcePresetId::IpaVowelAsh,
    SourcePresetId::IpaVowelScriptA,
    SourcePresetId::IpaVowelOpenO,
    SourcePresetId::IpaVowelO,
    SourcePresetId::IpaVowelUpsilon,
    SourcePresetId::IpaVowelU,
    SourcePresetId::IpaVowelWedge,
    SourcePresetId::IpaVowelSchwa,
    SourcePresetId::IpaVowelRhoticSchwa,
    SourcePresetId::GlottalLfPressed,
    SourcePresetId::GlottalLfModal,
    SourcePresetId::GlottalLfBreathy,
    SourcePresetId::BowedStringStandard,
];

impl SourcePresetId {
    /// Whether this built-in Source Preset currently supports a NoteField
    /// frequency Pitch Curve.
    pub const fn supports_pitch_curve(self) -> bool {
        matches!(
            self,
            Self::FormantVowelA
                | Self::FormantVowelI
                | Self::FormantVowelU
                | Self::FormantVowelE
                | Self::FormantVowelO
                | Self::IpaVowelI
                | Self::IpaVowelSmallI
                | Self::IpaVowelE
                | Self::IpaVowelEpsilon
                | Self::IpaVowelAsh
                | Self::IpaVowelScriptA
                | Self::IpaVowelOpenO
                | Self::IpaVowelO
                | Self::IpaVowelUpsilon
                | Self::IpaVowelU
                | Self::IpaVowelWedge
                | Self::IpaVowelSchwa
                | Self::IpaVowelRhoticSchwa
        )
    }

    /// IPA definition for catalog entries; legacy Japanese presets return `None`.
    pub fn ipa_vowel_definition(self) -> Option<&'static sources::IpaVowelDefinition> {
        sources::IPA_VOWEL_CATALOG.get(self.ipa_vowel_index()?)
    }

    /// Builds a FormantSynth spec for static vowel presets only.
    pub fn formant_synth_spec(
        self,
        frequency_hz: f64,
        frames: FrameCount,
        sample_rate: SampleRate,
    ) -> Option<crate::FormantSynthSpec> {
        Some(match self {
            Self::FormantVowelA => sources::formant_vowel_a(frequency_hz, frames, sample_rate),
            Self::FormantVowelI => sources::formant_vowel_i(frequency_hz, frames, sample_rate),
            Self::FormantVowelU => sources::formant_vowel_u(frequency_hz, frames, sample_rate),
            Self::FormantVowelE => sources::formant_vowel_e(frequency_hz, frames, sample_rate),
            Self::FormantVowelO => sources::formant_vowel_o(frequency_hz, frames, sample_rate),
            _ => sources::ipa_vowel(
                IpaVowelPresetId::from_index(self.ipa_vowel_index()?)?,
                frequency_hz,
                frames,
                sample_rate,
            ),
        })
    }

    const fn ipa_vowel_index(self) -> Option<usize> {
        match self {
            Self::IpaVowelI => Some(0),
            Self::IpaVowelSmallI => Some(1),
            Self::IpaVowelE => Some(2),
            Self::IpaVowelEpsilon => Some(3),
            Self::IpaVowelAsh => Some(4),
            Self::IpaVowelScriptA => Some(5),
            Self::IpaVowelOpenO => Some(6),
            Self::IpaVowelO => Some(7),
            Self::IpaVowelUpsilon => Some(8),
            Self::IpaVowelU => Some(9),
            Self::IpaVowelWedge => Some(10),
            Self::IpaVowelSchwa => Some(11),
            Self::IpaVowelRhoticSchwa => Some(12),
            _ => None,
        }
    }

    /// Stable snake_case identifier matching the corresponding function in [`sources`].
    pub const fn name(self) -> &'static str {
        match self {
            Self::KarplusNylon => "karplus_nylon",
            Self::KarplusSteel => "karplus_steel",
            Self::HarmonicPiano => "harmonic_piano",
            Self::DampedBell => "damped_bell",
            Self::FormantVowelA => "formant_vowel_a",
            Self::FormantVowelI => "formant_vowel_i",
            Self::FormantVowelU => "formant_vowel_u",
            Self::FormantVowelE => "formant_vowel_e",
            Self::FormantVowelO => "formant_vowel_o",
            Self::IpaVowelI => "ipa_vowel_i",
            Self::IpaVowelSmallI => "ipa_vowel_small_i",
            Self::IpaVowelE => "ipa_vowel_e",
            Self::IpaVowelEpsilon => "ipa_vowel_epsilon",
            Self::IpaVowelAsh => "ipa_vowel_ash",
            Self::IpaVowelScriptA => "ipa_vowel_script_a",
            Self::IpaVowelOpenO => "ipa_vowel_open_o",
            Self::IpaVowelO => "ipa_vowel_o",
            Self::IpaVowelUpsilon => "ipa_vowel_upsilon",
            Self::IpaVowelU => "ipa_vowel_u",
            Self::IpaVowelWedge => "ipa_vowel_wedge",
            Self::IpaVowelSchwa => "ipa_vowel_schwa",
            Self::IpaVowelRhoticSchwa => "ipa_vowel_rhotic_schwa",
            Self::GlottalLfPressed => "glottal_lf_pressed",
            Self::GlottalLfModal => "glottal_lf_modal",
            Self::GlottalLfBreathy => "glottal_lf_breathy",
            Self::BowedStringStandard => "bowed_string_standard",
        }
    }

    /// Instantiates this preset as an [`AudioOp`] using the given pitch,
    /// duration, and sample rate (`DampedBell` uses its preset bell pitch).
    pub fn to_audio_op(
        self,
        frequency_hz: f64,
        frames: FrameCount,
        sample_rate: SampleRate,
    ) -> AudioOp {
        match self {
            Self::KarplusNylon => {
                AudioOp::KarplusStrong(sources::karplus_nylon(frequency_hz, frames, sample_rate))
            }
            Self::KarplusSteel => {
                AudioOp::KarplusStrong(sources::karplus_steel(frequency_hz, frames, sample_rate))
            }
            Self::HarmonicPiano => {
                AudioOp::HarmonicStack(sources::harmonic_piano(frequency_hz, frames, sample_rate))
            }
            Self::DampedBell => AudioOp::DampedSine(sources::damped_bell(frames, sample_rate)),
            Self::FormantVowelA => {
                AudioOp::FormantSynth(sources::formant_vowel_a(frequency_hz, frames, sample_rate))
            }
            Self::FormantVowelI => {
                AudioOp::FormantSynth(sources::formant_vowel_i(frequency_hz, frames, sample_rate))
            }
            Self::FormantVowelU => {
                AudioOp::FormantSynth(sources::formant_vowel_u(frequency_hz, frames, sample_rate))
            }
            Self::FormantVowelE => {
                AudioOp::FormantSynth(sources::formant_vowel_e(frequency_hz, frames, sample_rate))
            }
            Self::FormantVowelO => {
                AudioOp::FormantSynth(sources::formant_vowel_o(frequency_hz, frames, sample_rate))
            }
            Self::IpaVowelI
            | Self::IpaVowelSmallI
            | Self::IpaVowelE
            | Self::IpaVowelEpsilon
            | Self::IpaVowelAsh
            | Self::IpaVowelScriptA
            | Self::IpaVowelOpenO
            | Self::IpaVowelO
            | Self::IpaVowelUpsilon
            | Self::IpaVowelU
            | Self::IpaVowelWedge
            | Self::IpaVowelSchwa
            | Self::IpaVowelRhoticSchwa => AudioOp::FormantSynth(
                self.formant_synth_spec(frequency_hz, frames, sample_rate)
                    .expect("IPA source preset includes static formant data"),
            ),
            Self::GlottalLfPressed => AudioOp::GlottalPulseLfRd(sources::glottal_lf_pressed(
                frequency_hz,
                frames,
                sample_rate,
            )),
            Self::GlottalLfModal => AudioOp::GlottalPulseLfRd(sources::glottal_lf_modal(
                frequency_hz,
                frames,
                sample_rate,
            )),
            Self::GlottalLfBreathy => AudioOp::GlottalPulseLfRd(sources::glottal_lf_breathy(
                frequency_hz,
                frames,
                sample_rate,
            )),
            Self::BowedStringStandard => AudioOp::BowedString(sources::bowed_string_standard(
                frequency_hz,
                frames,
                sample_rate,
            )),
        }
    }
}

/// Enumerates every built-in effect preset in [`effects`].
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum EffectPresetId {
    ReverbSmallRoom,
    ReverbHall,
    FdnReverbNaturalHall,
    TapeSubtle,
    TapeWorn,
    DistortionLightDrive,
    DistortionHeavy,
    VocoderTalkingSynth,
    RotarySlow,
    RotaryFast,
    StereoFdnReverbSmallRoom,
    StereoFdnReverbChamber,
    StereoFdnReverbHall,
    StereoFdnReverbPlateStyle,
    ModulatedDelayChorus,
    ModulatedDelayVibrato,
    ModulatedDelayFlanger,
    StereoChorusSubtle,
    StereoChorusDeep,
    TremoloClassic,
    AutoPanSlow,
    AutoWahFunk,
    AutoWahReverse,
    LfoWahClassic,
    WaveshaperSoftSaturation,
    GuitarAmpClean,
    GuitarAmpCrunch,
    GuitarAmpHighGain,
    GuitarCabinetWarm,
    GuitarCabinetBright,
}

/// Complete catalog of all built-in effect presets.
pub const ALL_EFFECT_PRESETS: [EffectPresetId; 30] = [
    EffectPresetId::ReverbSmallRoom,
    EffectPresetId::ReverbHall,
    EffectPresetId::FdnReverbNaturalHall,
    EffectPresetId::TapeSubtle,
    EffectPresetId::TapeWorn,
    EffectPresetId::DistortionLightDrive,
    EffectPresetId::DistortionHeavy,
    EffectPresetId::VocoderTalkingSynth,
    EffectPresetId::RotarySlow,
    EffectPresetId::RotaryFast,
    EffectPresetId::StereoFdnReverbSmallRoom,
    EffectPresetId::StereoFdnReverbChamber,
    EffectPresetId::StereoFdnReverbHall,
    EffectPresetId::StereoFdnReverbPlateStyle,
    EffectPresetId::ModulatedDelayChorus,
    EffectPresetId::ModulatedDelayVibrato,
    EffectPresetId::ModulatedDelayFlanger,
    EffectPresetId::StereoChorusSubtle,
    EffectPresetId::StereoChorusDeep,
    EffectPresetId::TremoloClassic,
    EffectPresetId::AutoPanSlow,
    EffectPresetId::AutoWahFunk,
    EffectPresetId::AutoWahReverse,
    EffectPresetId::LfoWahClassic,
    EffectPresetId::WaveshaperSoftSaturation,
    EffectPresetId::GuitarAmpClean,
    EffectPresetId::GuitarAmpCrunch,
    EffectPresetId::GuitarAmpHighGain,
    EffectPresetId::GuitarCabinetWarm,
    EffectPresetId::GuitarCabinetBright,
];

impl EffectPresetId {
    /// Stable snake_case identifier matching the corresponding function in [`effects`].
    pub const fn name(self) -> &'static str {
        match self {
            Self::ReverbSmallRoom => "reverb_small_room",
            Self::ReverbHall => "reverb_hall",
            Self::FdnReverbNaturalHall => "fdn_reverb_natural_hall",
            Self::StereoFdnReverbSmallRoom => "stereo_fdn_reverb_small_room",
            Self::StereoFdnReverbChamber => "stereo_fdn_reverb_chamber",
            Self::StereoFdnReverbHall => "stereo_fdn_reverb_hall",
            Self::StereoFdnReverbPlateStyle => "stereo_fdn_reverb_plate_style",
            Self::ModulatedDelayChorus => "modulated_delay_chorus",
            Self::ModulatedDelayVibrato => "modulated_delay_vibrato",
            Self::ModulatedDelayFlanger => "modulated_delay_flanger",
            Self::StereoChorusSubtle => "stereo_chorus_subtle",
            Self::StereoChorusDeep => "stereo_chorus_deep",
            Self::TremoloClassic => "tremolo_classic",
            Self::AutoPanSlow => "auto_pan_slow",
            Self::TapeSubtle => "tape_subtle",
            Self::TapeWorn => "tape_worn",
            Self::DistortionLightDrive => "distortion_light_drive",
            Self::DistortionHeavy => "distortion_heavy",
            Self::VocoderTalkingSynth => "vocoder_talking_synth",
            Self::RotarySlow => "rotary_slow",
            Self::RotaryFast => "rotary_fast",
            Self::AutoWahFunk => "auto_wah_funk",
            Self::AutoWahReverse => "auto_wah_reverse",
            Self::LfoWahClassic => "lfo_wah_classic",
            Self::WaveshaperSoftSaturation => "waveshaper_soft_saturation",
            Self::GuitarAmpClean => "guitar_amp_clean",
            Self::GuitarAmpCrunch => "guitar_amp_crunch",
            Self::GuitarAmpHighGain => "guitar_amp_high_gain",
            Self::GuitarCabinetWarm => "guitar_cabinet_warm",
            Self::GuitarCabinetBright => "guitar_cabinet_bright",
        }
    }

    /// Instantiates this preset as an [`AudioOp`] at `sample_rate`.
    pub fn to_audio_op(self, sample_rate: SampleRate) -> AudioOp {
        match self {
            Self::ReverbSmallRoom => AudioOp::Reverb(effects::reverb_small_room(sample_rate)),
            Self::ReverbHall => AudioOp::Reverb(effects::reverb_hall(sample_rate)),
            Self::FdnReverbNaturalHall => {
                AudioOp::FdnReverb(effects::fdn_reverb_natural_hall(sample_rate))
            }
            Self::StereoFdnReverbSmallRoom => AudioOp::StereoFdnReverbEarlyReflections(
                effects::stereo_fdn_reverb_small_room(sample_rate),
            ),
            Self::StereoFdnReverbChamber => AudioOp::StereoFdnReverbEarlyReflections(
                effects::stereo_fdn_reverb_chamber(sample_rate),
            ),
            Self::StereoFdnReverbHall => AudioOp::StereoFdnReverbEarlyReflections(
                effects::stereo_fdn_reverb_hall(sample_rate),
            ),
            Self::StereoFdnReverbPlateStyle => AudioOp::StereoFdnReverbEarlyReflections(
                effects::stereo_fdn_reverb_plate_style(sample_rate),
            ),
            Self::ModulatedDelayChorus => {
                AudioOp::ModulatedDelay(effects::modulated_delay_chorus(sample_rate))
            }
            Self::ModulatedDelayVibrato => {
                AudioOp::ModulatedDelay(effects::modulated_delay_vibrato(sample_rate))
            }
            Self::ModulatedDelayFlanger => {
                AudioOp::ModulatedDelay(effects::modulated_delay_flanger(sample_rate))
            }
            Self::StereoChorusSubtle => {
                AudioOp::StereoChorus(effects::stereo_chorus_subtle(sample_rate))
            }
            Self::StereoChorusDeep => {
                AudioOp::StereoChorus(effects::stereo_chorus_deep(sample_rate))
            }
            Self::TremoloClassic => AudioOp::Tremolo(effects::tremolo_classic(sample_rate)),
            Self::AutoPanSlow => AudioOp::AutoPan(effects::auto_pan_slow(sample_rate)),
            Self::TapeSubtle => AudioOp::TapeSim(effects::tape_subtle(sample_rate)),
            Self::TapeWorn => AudioOp::TapeSim(effects::tape_worn(sample_rate)),
            Self::DistortionLightDrive => {
                AudioOp::Distortion(effects::distortion_light_drive(sample_rate))
            }
            Self::DistortionHeavy => AudioOp::Distortion(effects::distortion_heavy(sample_rate)),
            Self::VocoderTalkingSynth => {
                AudioOp::Vocoder(effects::vocoder_talking_synth(sample_rate))
            }
            Self::RotarySlow => AudioOp::RotarySpeaker(effects::rotary_slow(sample_rate)),
            Self::RotaryFast => AudioOp::RotarySpeaker(effects::rotary_fast(sample_rate)),
            Self::AutoWahFunk => AudioOp::AutoWah(effects::auto_wah_funk(sample_rate)),
            Self::AutoWahReverse => AudioOp::AutoWah(effects::auto_wah_reverse(sample_rate)),
            Self::LfoWahClassic => AudioOp::LfoWah(effects::lfo_wah_classic(sample_rate)),
            Self::WaveshaperSoftSaturation => {
                AudioOp::Waveshaper(effects::waveshaper_soft_saturation())
            }
            Self::GuitarAmpClean => AudioOp::GuitarAmp(effects::guitar_amp_clean(sample_rate)),
            Self::GuitarAmpCrunch => AudioOp::GuitarAmp(effects::guitar_amp_crunch(sample_rate)),
            Self::GuitarAmpHighGain => {
                AudioOp::GuitarAmp(effects::guitar_amp_high_gain(sample_rate))
            }
            Self::GuitarCabinetWarm => {
                AudioOp::GuitarCabinet(effects::guitar_cabinet_warm(sample_rate))
            }
            Self::GuitarCabinetBright => {
                AudioOp::GuitarCabinet(effects::guitar_cabinet_bright(sample_rate))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        AudioGraph, AudioOp, ControlSignal, SineSpec, auto_pan, auto_wah, bowed_string,
        damped_sine, distortion, fdn_reverb, formant_synth, glottal_pulse_lf_rd, guitar_amp,
        guitar_cabinet, harmonic_stack, karplus_strong, lfo_wah, modulated_delay, reverb,
        rotary_speaker, sine, stereo_chorus, tape_sim, tremolo, vocoder, waveshaper,
    };
    use functone_core::{AudioBuffer, FramePosition, PositionedAudio, Sample};
    use std::collections::BTreeSet;
    use std::sync::Arc;

    fn sample_rate() -> SampleRate {
        SampleRate::new(48_000).unwrap()
    }

    #[test]
    fn all_source_presets_are_enumerated_and_render_non_silent_finite_audio() {
        let rate = sample_rate();
        let frames = FrameCount::new(4_800); // 100 ms
        let pitch_hz = 220.0;

        let mut seen_names = BTreeSet::new();
        let mut tested = 0_usize;

        for &preset in &ALL_SOURCE_PRESETS {
            assert!(
                seen_names.insert(preset.name()),
                "duplicate source preset name: {}",
                preset.name()
            );

            // Exercise the direct typed generator for every preset variant.
            let buf = match preset {
                SourcePresetId::KarplusNylon => {
                    karplus_strong(sources::karplus_nylon(pitch_hz, frames, rate)).unwrap()
                }
                SourcePresetId::KarplusSteel => {
                    karplus_strong(sources::karplus_steel(pitch_hz, frames, rate)).unwrap()
                }
                SourcePresetId::HarmonicPiano => {
                    harmonic_stack(sources::harmonic_piano(pitch_hz, frames, rate)).unwrap()
                }
                SourcePresetId::DampedBell => {
                    damped_sine(sources::damped_bell(frames, rate)).unwrap()
                }
                SourcePresetId::FormantVowelA => {
                    formant_synth(&sources::formant_vowel_a(pitch_hz, frames, rate)).unwrap()
                }
                SourcePresetId::FormantVowelI => {
                    formant_synth(&sources::formant_vowel_i(pitch_hz, frames, rate)).unwrap()
                }
                SourcePresetId::FormantVowelU => {
                    formant_synth(&sources::formant_vowel_u(pitch_hz, frames, rate)).unwrap()
                }
                SourcePresetId::FormantVowelE => {
                    formant_synth(&sources::formant_vowel_e(pitch_hz, frames, rate)).unwrap()
                }
                SourcePresetId::FormantVowelO => {
                    formant_synth(&sources::formant_vowel_o(pitch_hz, frames, rate)).unwrap()
                }
                SourcePresetId::IpaVowelI
                | SourcePresetId::IpaVowelSmallI
                | SourcePresetId::IpaVowelE
                | SourcePresetId::IpaVowelEpsilon
                | SourcePresetId::IpaVowelAsh
                | SourcePresetId::IpaVowelScriptA
                | SourcePresetId::IpaVowelOpenO
                | SourcePresetId::IpaVowelO
                | SourcePresetId::IpaVowelUpsilon
                | SourcePresetId::IpaVowelU
                | SourcePresetId::IpaVowelWedge
                | SourcePresetId::IpaVowelSchwa
                | SourcePresetId::IpaVowelRhoticSchwa => {
                    formant_synth(&preset.formant_synth_spec(pitch_hz, frames, rate).unwrap())
                        .unwrap()
                }
                SourcePresetId::GlottalLfPressed => {
                    glottal_pulse_lf_rd(sources::glottal_lf_pressed(pitch_hz, frames, rate))
                        .unwrap()
                }
                SourcePresetId::GlottalLfModal => {
                    glottal_pulse_lf_rd(sources::glottal_lf_modal(pitch_hz, frames, rate)).unwrap()
                }
                SourcePresetId::GlottalLfBreathy => {
                    glottal_pulse_lf_rd(sources::glottal_lf_breathy(pitch_hz, frames, rate))
                        .unwrap()
                }
                SourcePresetId::BowedStringStandard => {
                    bowed_string(sources::bowed_string_standard(pitch_hz, frames, rate)).unwrap()
                }
            };

            assert_eq!(buf.channel_count(), 1, "preset {}", preset.name());
            assert_eq!(buf.frame_count(), 4_800, "preset {}", preset.name());
            let ch = buf.channel(0).unwrap();
            assert!(
                ch.iter().all(|s| s.to_f64().is_finite()),
                "non-finite sample in preset {}",
                preset.name()
            );
            assert!(
                ch.iter().any(|&s| s != Sample::SILENCE),
                "preset {} produced pure silence",
                preset.name()
            );

            // Also confirm AudioOp conversion succeeds for every enumerated preset.
            let _op = preset.to_audio_op(pitch_hz, frames, rate);
            tested += 1;
        }

        assert_eq!(tested, ALL_SOURCE_PRESETS.len());
    }

    #[test]
    fn static_vowels_advertise_pitch_curve_support_and_keep_fixed_output() {
        let rate = sample_rate();
        let frames = FrameCount::new(4_800);
        let supported = ALL_SOURCE_PRESETS
            .iter()
            .copied()
            .filter(|preset| preset.supports_pitch_curve())
            .collect::<Vec<_>>();
        assert_eq!(supported.len(), 18);
        let fixed = [
            (
                SourcePresetId::FormantVowelA,
                sources::formant_vowel_a(220.0, frames, rate),
            ),
            (
                SourcePresetId::FormantVowelI,
                sources::formant_vowel_i(220.0, frames, rate),
            ),
            (
                SourcePresetId::FormantVowelU,
                sources::formant_vowel_u(220.0, frames, rate),
            ),
            (
                SourcePresetId::FormantVowelE,
                sources::formant_vowel_e(220.0, frames, rate),
            ),
            (
                SourcePresetId::FormantVowelO,
                sources::formant_vowel_o(220.0, frames, rate),
            ),
        ];
        for (preset, spec) in fixed {
            let control = ControlSignal::constant(spec.frequency_hz).unwrap();
            assert_eq!(
                crate::formant_synth_with_frequency_control(&spec, &control).unwrap(),
                formant_synth(&spec).unwrap(),
                "{} constant control changes existing output",
                preset.name()
            );
        }

        assert_eq!(sources::IPA_VOWEL_CATALOG.len(), 13);
        for preset in ALL_SOURCE_PRESETS
            .iter()
            .copied()
            .filter(|id| id.ipa_vowel_definition().is_some())
        {
            assert!(preset.supports_pitch_curve());
            let spec = preset.formant_synth_spec(220.0, frames, rate).unwrap();
            let control = ControlSignal::constant(spec.frequency_hz).unwrap();
            assert_eq!(
                crate::formant_synth_with_frequency_control(&spec, &control).unwrap(),
                formant_synth(&spec).unwrap(),
                "{} constant control changes catalog output",
                preset.name()
            );
        }
    }

    #[test]
    fn ipa_vowels_render_across_rates_and_representative_f0_values() {
        for hz in [44_100, 48_000, 96_000] {
            let rate = SampleRate::new(hz).unwrap();
            for frequency_hz in [80.0, 220.0, 880.0] {
                let frames = FrameCount::new(u64::from(hz / 20)); // 50 ms
                for preset in ALL_SOURCE_PRESETS
                    .iter()
                    .copied()
                    .filter(|preset| preset.ipa_vowel_definition().is_some())
                {
                    let audio = crate::formant_synth(
                        &preset
                            .formant_synth_spec(frequency_hz, frames, rate)
                            .expect("IPA preset is a FormantSynth"),
                    )
                    .unwrap_or_else(|error| panic!("{} @ {hz} Hz: {error}", preset.name()));
                    let channel = audio.channel(0).unwrap();
                    assert_eq!(channel.len(), frames.get() as usize, "{}", preset.name());
                    assert!(channel.iter().all(|sample| sample.to_f64().is_finite()));
                    assert!(channel.iter().any(|sample| *sample != Sample::SILENCE));
                }
            }
        }
    }

    #[test]
    fn all_effect_presets_are_enumerated_and_process_test_signal_cleanly() {
        let rate = sample_rate();
        let frames = FrameCount::new(4_800); // 100 ms

        let test_signal = sine(SineSpec {
            frequency_hz: 440.0,
            amplitude: Sample::from_f64(0.5).unwrap(),
            frames,
            sample_rate: rate,
            phase_cycles: 0.0,
        })
        .unwrap();
        let positioned_test_signal =
            PositionedAudio::new(FramePosition::new(0), test_signal.clone()).unwrap();
        let carrier_signal = harmonic_stack(sources::harmonic_piano(150.0, frames, rate)).unwrap();

        let mut seen_names = BTreeSet::new();
        let mut tested = 0_usize;

        assert_eq!(
            ALL_EFFECT_PRESETS[..10]
                .iter()
                .copied()
                .map(EffectPresetId::name)
                .collect::<Vec<_>>(),
            [
                "reverb_small_room",
                "reverb_hall",
                "fdn_reverb_natural_hall",
                "tape_subtle",
                "tape_worn",
                "distortion_light_drive",
                "distortion_heavy",
                "vocoder_talking_synth",
                "rotary_slow",
                "rotary_fast",
            ]
        );

        for &preset in &ALL_EFFECT_PRESETS {
            assert!(
                seen_names.insert(preset.name()),
                "duplicate effect preset name: {}",
                preset.name()
            );

            let out = match preset {
                EffectPresetId::ReverbSmallRoom => {
                    reverb(&test_signal, effects::reverb_small_room(rate)).unwrap()
                }
                EffectPresetId::ReverbHall => {
                    reverb(&test_signal, effects::reverb_hall(rate)).unwrap()
                }
                EffectPresetId::FdnReverbNaturalHall => {
                    fdn_reverb(&test_signal, effects::fdn_reverb_natural_hall(rate)).unwrap()
                }
                EffectPresetId::StereoFdnReverbSmallRoom => {
                    crate::stereo_fdn_reverb_with_early_reflections(
                        &test_signal,
                        effects::stereo_fdn_reverb_small_room(rate),
                    )
                    .unwrap()
                }
                EffectPresetId::StereoFdnReverbChamber => {
                    crate::stereo_fdn_reverb_with_early_reflections(
                        &test_signal,
                        effects::stereo_fdn_reverb_chamber(rate),
                    )
                    .unwrap()
                }
                EffectPresetId::StereoFdnReverbHall => {
                    crate::stereo_fdn_reverb_with_early_reflections(
                        &test_signal,
                        effects::stereo_fdn_reverb_hall(rate),
                    )
                    .unwrap()
                }
                EffectPresetId::StereoFdnReverbPlateStyle => {
                    crate::stereo_fdn_reverb_with_early_reflections(
                        &test_signal,
                        effects::stereo_fdn_reverb_plate_style(rate),
                    )
                    .unwrap()
                }
                EffectPresetId::ModulatedDelayChorus => {
                    modulated_delay(&test_signal, effects::modulated_delay_chorus(rate)).unwrap()
                }
                EffectPresetId::ModulatedDelayVibrato => {
                    modulated_delay(&test_signal, effects::modulated_delay_vibrato(rate)).unwrap()
                }
                EffectPresetId::ModulatedDelayFlanger => {
                    modulated_delay(&test_signal, effects::modulated_delay_flanger(rate)).unwrap()
                }
                EffectPresetId::StereoChorusSubtle => {
                    stereo_chorus(&test_signal, effects::stereo_chorus_subtle(rate)).unwrap()
                }
                EffectPresetId::StereoChorusDeep => {
                    stereo_chorus(&test_signal, effects::stereo_chorus_deep(rate)).unwrap()
                }
                EffectPresetId::TremoloClassic => {
                    tremolo(&test_signal, effects::tremolo_classic(rate)).unwrap()
                }
                EffectPresetId::AutoPanSlow => {
                    auto_pan(&test_signal, effects::auto_pan_slow(rate)).unwrap()
                }
                EffectPresetId::AutoWahFunk => {
                    auto_wah(&positioned_test_signal, effects::auto_wah_funk(rate))
                        .unwrap()
                        .buffer()
                        .clone()
                }
                EffectPresetId::AutoWahReverse => {
                    auto_wah(&positioned_test_signal, effects::auto_wah_reverse(rate))
                        .unwrap()
                        .buffer()
                        .clone()
                }
                EffectPresetId::LfoWahClassic => {
                    lfo_wah(&positioned_test_signal, effects::lfo_wah_classic(rate))
                        .unwrap()
                        .buffer()
                        .clone()
                }
                EffectPresetId::WaveshaperSoftSaturation => {
                    waveshaper(&test_signal, effects::waveshaper_soft_saturation()).unwrap()
                }
                EffectPresetId::GuitarAmpClean => {
                    guitar_amp(&positioned_test_signal, effects::guitar_amp_clean(rate))
                        .unwrap()
                        .buffer()
                        .clone()
                }
                EffectPresetId::GuitarAmpCrunch => {
                    guitar_amp(&positioned_test_signal, effects::guitar_amp_crunch(rate))
                        .unwrap()
                        .buffer()
                        .clone()
                }
                EffectPresetId::GuitarAmpHighGain => {
                    guitar_amp(&positioned_test_signal, effects::guitar_amp_high_gain(rate))
                        .unwrap()
                        .buffer()
                        .clone()
                }
                EffectPresetId::GuitarCabinetWarm => {
                    guitar_cabinet(&positioned_test_signal, effects::guitar_cabinet_warm(rate))
                        .unwrap()
                        .buffer()
                        .clone()
                }
                EffectPresetId::GuitarCabinetBright => guitar_cabinet(
                    &positioned_test_signal,
                    effects::guitar_cabinet_bright(rate),
                )
                .unwrap()
                .buffer()
                .clone(),
                EffectPresetId::TapeSubtle => {
                    tape_sim(&test_signal, effects::tape_subtle(rate)).unwrap()
                }
                EffectPresetId::TapeWorn => {
                    tape_sim(&test_signal, effects::tape_worn(rate)).unwrap()
                }
                EffectPresetId::DistortionLightDrive => {
                    distortion(&test_signal, effects::distortion_light_drive(rate)).unwrap()
                }
                EffectPresetId::DistortionHeavy => {
                    distortion(&test_signal, effects::distortion_heavy(rate)).unwrap()
                }
                EffectPresetId::VocoderTalkingSynth => vocoder(
                    &test_signal,
                    &carrier_signal,
                    effects::vocoder_talking_synth(rate),
                )
                .unwrap(),
                EffectPresetId::RotarySlow => {
                    rotary_speaker(&test_signal, effects::rotary_slow(rate)).unwrap()
                }
                EffectPresetId::RotaryFast => {
                    rotary_speaker(&test_signal, effects::rotary_fast(rate)).unwrap()
                }
            };

            let channels = match preset {
                EffectPresetId::StereoFdnReverbSmallRoom
                | EffectPresetId::StereoFdnReverbChamber
                | EffectPresetId::StereoFdnReverbHall
                | EffectPresetId::StereoFdnReverbPlateStyle
                | EffectPresetId::StereoChorusSubtle
                | EffectPresetId::StereoChorusDeep
                | EffectPresetId::AutoPanSlow => 2,
                _ => 1,
            };
            assert_eq!(out.channel_count(), channels, "preset {}", preset.name());
            assert_eq!(out.frame_count(), 4_800, "preset {}", preset.name());
            let ch = out.channel(0).unwrap();
            assert!(
                ch.iter().all(|s| s.to_f64().is_finite()),
                "non-finite sample in effect preset {}",
                preset.name()
            );
            assert!(
                ch.iter().any(|&s| s != Sample::SILENCE),
                "effect preset {} produced pure silence",
                preset.name()
            );

            let operation = preset.to_audio_op(rate);
            let mut graph = AudioGraph::default();
            graph
                .add_node(
                    1,
                    AudioOp::Source(Arc::new(
                        PositionedAudio::new(FramePosition::new(0), test_signal.clone()).unwrap(),
                    )),
                    0,
                    1,
                )
                .unwrap();
            let input_count =
                usize::from(matches!(preset, EffectPresetId::VocoderTalkingSynth)) + 1;
            graph.add_node(3, operation, input_count, 1).unwrap();
            graph.connect(1, 0, 3, 0).unwrap();
            if input_count == 2 {
                graph
                    .add_node(
                        2,
                        AudioOp::Source(Arc::new(
                            PositionedAudio::new(FramePosition::new(0), carrier_signal.clone())
                                .unwrap(),
                        )),
                        0,
                        1,
                    )
                    .unwrap();
                graph.connect(2, 0, 3, 1).unwrap();
            }
            let graph_output = graph.render((3, 0)).unwrap();
            assert_eq!(
                graph_output.buffer(),
                &out,
                "graph mismatch for {}",
                preset.name()
            );
            if channels == 2 {
                let three_channel = AudioBuffer::from_channels(vec![
                    vec![Sample::SILENCE; 4_800],
                    vec![Sample::SILENCE; 4_800],
                    vec![Sample::SILENCE; 4_800],
                ])
                .unwrap();
                let mut invalid_graph = AudioGraph::default();
                invalid_graph
                    .add_node(
                        10,
                        AudioOp::Source(Arc::new(
                            PositionedAudio::new(FramePosition::new(0), three_channel).unwrap(),
                        )),
                        0,
                        1,
                    )
                    .unwrap();
                invalid_graph
                    .add_node(11, preset.to_audio_op(rate), 1, 1)
                    .unwrap();
                invalid_graph.connect(10, 0, 11, 0).unwrap();
                assert!(invalid_graph.render((11, 0)).is_err(), "{}", preset.name());
            }
            tested += 1;
        }

        assert_eq!(tested, ALL_EFFECT_PRESETS.len());
    }

    #[test]
    fn modulation_effect_preset_parameters_match_the_catalog_contract() {
        let rate = sample_rate();
        let chorus = effects::modulated_delay_chorus(rate);
        assert_eq!(
            (
                chorus.base_delay_seconds,
                chorus.depth_seconds,
                chorus.rate_hz
            ),
            (0.020, 0.002, 0.8)
        );
        assert_eq!(
            (chorus.phase_cycles, chorus.feedback, chorus.mix),
            (0.0, 0.0, 0.30)
        );
        let vibrato = effects::modulated_delay_vibrato(rate);
        assert_eq!(
            (
                vibrato.base_delay_seconds,
                vibrato.depth_seconds,
                vibrato.rate_hz
            ),
            (0.008, 0.002, 4.0)
        );
        assert_eq!(
            (vibrato.phase_cycles, vibrato.feedback, vibrato.mix),
            (0.0, 0.0, 1.0)
        );
        let flanger = effects::modulated_delay_flanger(rate);
        assert_eq!(
            (
                flanger.base_delay_seconds,
                flanger.depth_seconds,
                flanger.rate_hz
            ),
            (0.003, 0.0015, 0.3)
        );
        assert_eq!(
            (flanger.phase_cycles, flanger.feedback, flanger.mix),
            (0.0, 0.65, 0.50)
        );
        let subtle = effects::stereo_chorus_subtle(rate);
        assert_eq!(
            (
                subtle.base_delay_seconds,
                subtle.depth_seconds,
                subtle.rate_hz
            ),
            (0.020, 0.002, 0.8)
        );
        assert_eq!(
            (subtle.phase_cycles, subtle.phase_offset_cycles, subtle.mix),
            (0.0, 0.25, 0.30)
        );
        let deep = effects::stereo_chorus_deep(rate);
        assert_eq!(
            (deep.base_delay_seconds, deep.depth_seconds, deep.rate_hz),
            (0.025, 0.004, 0.9)
        );
        assert_eq!(
            (deep.phase_cycles, deep.phase_offset_cycles, deep.mix),
            (0.0, 0.5, 0.45)
        );
        let tremolo = effects::tremolo_classic(rate);
        assert_eq!(
            (tremolo.rate_hz, tremolo.depth, tremolo.phase_cycles),
            (4.0, 0.5, 0.0)
        );
        let auto_pan = effects::auto_pan_slow(rate);
        assert_eq!(
            (auto_pan.rate_hz, auto_pan.depth, auto_pan.phase_cycles),
            (0.5, 0.8, 0.0)
        );
    }
}
