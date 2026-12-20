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
    GlottalLfPressed,
    GlottalLfModal,
    GlottalLfBreathy,
    BowedStringStandard,
}

/// Complete catalog of all built-in source presets.
pub const ALL_SOURCE_PRESETS: [SourcePresetId; 13] = [
    SourcePresetId::KarplusNylon,
    SourcePresetId::KarplusSteel,
    SourcePresetId::HarmonicPiano,
    SourcePresetId::DampedBell,
    SourcePresetId::FormantVowelA,
    SourcePresetId::FormantVowelI,
    SourcePresetId::FormantVowelU,
    SourcePresetId::FormantVowelE,
    SourcePresetId::FormantVowelO,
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
        )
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
}

/// Complete catalog of all built-in effect presets.
pub const ALL_EFFECT_PRESETS: [EffectPresetId; 14] = [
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
            Self::TapeSubtle => "tape_subtle",
            Self::TapeWorn => "tape_worn",
            Self::DistortionLightDrive => "distortion_light_drive",
            Self::DistortionHeavy => "distortion_heavy",
            Self::VocoderTalkingSynth => "vocoder_talking_synth",
            Self::RotarySlow => "rotary_slow",
            Self::RotaryFast => "rotary_fast",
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
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        AudioGraph, AudioOp, ControlSignal, SineSpec, bowed_string, damped_sine, distortion,
        fdn_reverb, formant_synth, glottal_pulse_lf_rd, harmonic_stack, karplus_strong, reverb,
        rotary_speaker, sine, tape_sim, vocoder,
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
    fn only_five_formant_vowels_advertise_pitch_curve_support_and_keep_fixed_output() {
        let rate = sample_rate();
        let frames = FrameCount::new(4_800);
        let supported = ALL_SOURCE_PRESETS
            .iter()
            .copied()
            .filter(|preset| preset.supports_pitch_curve())
            .collect::<Vec<_>>();
        assert_eq!(
            supported,
            vec![
                SourcePresetId::FormantVowelA,
                SourcePresetId::FormantVowelI,
                SourcePresetId::FormantVowelU,
                SourcePresetId::FormantVowelE,
                SourcePresetId::FormantVowelO,
            ]
        );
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
                | EffectPresetId::StereoFdnReverbPlateStyle => 2,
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
}
