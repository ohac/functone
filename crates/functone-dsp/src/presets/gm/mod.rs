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
//! # Implemented series
//!
//! - **Series 1 — Piano family (Programs 1–8)**:
//!   [`gm_001_acoustic_grand_piano`], [`gm_002_bright_acoustic_piano`],
//!   [`gm_003_electric_grand_piano`], [`gm_004_honky_tonk_piano`],
//!   [`gm_005_electric_piano_1`], [`gm_006_electric_piano_2`],
//!   [`gm_007_harpsichord`], [`gm_008_clavinet`]
//! - **Series 2 — Chromatic Percussion family (Programs 9–16)**:
//!   [`gm_009_celesta`], [`gm_010_glockenspiel`], [`gm_011_music_box`],
//!   [`gm_012_vibraphone`], [`gm_013_marimba`], [`gm_014_xylophone`],
//!   [`gm_015_tubular_bells`], [`gm_016_dulcimer`]
//! - **Series 3 — Organ family (Programs 17–24)**:
//!   [`gm_017_drawbar_organ`], [`gm_018_percussive_organ`],
//!   [`gm_019_rock_organ`], [`gm_020_church_organ`],
//!   [`gm_021_reed_organ`], [`gm_022_accordion`],
//!   [`gm_023_harmonica`], [`gm_024_tango_accordion`]
//! - **Series 4 — Guitar family (Programs 25–32)**:
//!   [`gm_025_acoustic_guitar_nylon`], [`gm_026_acoustic_guitar_steel`],
//!   [`gm_027_electric_guitar_jazz`], [`gm_028_electric_guitar_clean`],
//!   [`gm_029_electric_guitar_muted`], [`gm_030_overdriven_guitar`],
//!   [`gm_031_distortion_guitar`], [`gm_032_guitar_harmonics`]
//! - **Series 5 — Bass family (Programs 33–40)**:
//!   [`gm_033_acoustic_bass`], [`gm_034_electric_bass_finger`],
//!   [`gm_035_electric_bass_pick`], [`gm_036_fretless_bass`],
//!   [`gm_037_slap_bass_1`], [`gm_038_slap_bass_2`],
//!   [`gm_039_synth_bass_1`], [`gm_040_synth_bass_2`]
//! - **Series 6 — Strings family (Programs 41–48)**:
//!   [`gm_041_violin`], [`gm_042_viola`], [`gm_043_cello`],
//!   [`gm_044_contrabass`], [`gm_045_tremolo_strings`],
//!   [`gm_046_pizzicato_strings`], [`gm_047_orchestral_harp`],
//!   [`gm_048_timpani`]
//! - **Series 7 — Ensemble family (Programs 49–56)**:
//!   [`gm_049_string_ensemble_1`], [`gm_050_string_ensemble_2`],
//!   [`gm_051_synth_strings_1`], [`gm_052_synth_strings_2`],
//!   [`gm_053_choir_aahs`], [`gm_054_voice_oohs`],
//!   [`gm_055_synth_voice`], [`gm_056_orchestra_hit`]
//! - **Series 8 — Brass family (Programs 57–64)**:
//!   [`gm_057_trumpet`], [`gm_058_trombone`], [`gm_059_tuba`],
//!   [`gm_060_muted_trumpet`], [`gm_061_french_horn`],
//!   [`gm_062_brass_section`], [`gm_063_synth_brass_1`],
//!   [`gm_064_synth_brass_2`]
//! - **Series 9 — Reed family (Programs 65–72)**:
//!   [`gm_065_soprano_sax`], [`gm_066_alto_sax`], [`gm_067_tenor_sax`],
//!   [`gm_068_baritone_sax`], [`gm_069_oboe`], [`gm_070_english_horn`],
//!   [`gm_071_bassoon`], [`gm_072_clarinet`]
//! - **Series 10 — Pipe family (Programs 73–80)**:
//!   [`gm_073_piccolo`], [`gm_074_flute`], [`gm_075_recorder`],
//!   [`gm_076_pan_flute`], [`gm_077_blown_bottle`], [`gm_078_shakuhachi`],
//!   [`gm_079_whistle`], [`gm_080_ocarina`]
//! - **Series 11 — Synth Lead family (Programs 81–88)**:
//!   [`gm_081_lead_1_square`], [`gm_082_lead_2_sawtooth`],
//!   [`gm_083_lead_3_calliope`], [`gm_084_lead_4_chiff`],
//!   [`gm_085_lead_5_charang`], [`gm_086_lead_6_voice`],
//!   [`gm_087_lead_7_fifths`], [`gm_088_lead_8_bass_lead`]
//! - **Series 12 — Synth Pad family (Programs 89–96)**:
//!   [`gm_089_pad_1_new_age`], [`gm_090_pad_2_warm`],
//!   [`gm_091_pad_3_polysynth`], [`gm_092_pad_4_choir`],
//!   [`gm_093_pad_5_bowed`], [`gm_094_pad_6_metallic`],
//!   [`gm_095_pad_7_halo`], [`gm_096_pad_8_sweep`]
//! - **Series 13 — Synth Effects family (Programs 97–104)**:
//!   [`gm_097_fx_1_rain`], [`gm_098_fx_2_soundtrack`],
//!   [`gm_099_fx_3_crystal`], [`gm_100_fx_4_atmosphere`],
//!   [`gm_101_fx_5_brightness`], [`gm_102_fx_6_goblins`],
//!   [`gm_103_fx_7_echoes`], [`gm_104_fx_8_sci_fi`]
//! - **Series 14 — Ethnic family (Programs 105–112)**:
//!   [`gm_105_sitar`], [`gm_106_banjo`], [`gm_107_shamisen`],
//!   [`gm_108_koto`], [`gm_109_kalimba`], [`gm_110_bagpipe`],
//!   [`gm_111_fiddle`], [`gm_112_shanai`]
//! - **Series 15 — Percussive family (Programs 113–120)**:
//!   [`gm_113_tinkle_bell`], [`gm_114_agogo`], [`gm_115_steel_drums`],
//!   [`gm_116_woodblock`], [`gm_117_taiko_drum`], [`gm_118_melodic_tom`],
//!   [`gm_119_synth_drum`], [`gm_120_reverse_cymbal`]
//! - **Series 16 — Sound Effects family (Programs 121–128)**:
//!   [`gm_121_guitar_fret_noise`], [`gm_122_breath_noise`],
//!   [`gm_123_seashore`], [`gm_124_bird_tweet`],
//!   [`gm_125_telephone_ring`], [`gm_126_helicopter`],
//!   [`gm_127_applause`], [`gm_128_gunshot`]
//! - **Drum Kit (Channel 10) — Series 1 (Notes 35–42)**:
//!   [`gm_perc_035_acoustic_bass_drum`], [`gm_perc_036_bass_drum_1`],
//!   [`gm_perc_037_side_stick`], [`gm_perc_038_acoustic_snare`],
//!   [`gm_perc_039_hand_clap`], [`gm_perc_040_electric_snare`],
//!   [`gm_perc_041_low_floor_tom`], [`gm_perc_042_closed_hi_hat`]
//! - **Drum Kit (Channel 10) — Series 2 (Notes 43–50)**:
//!   [`gm_perc_043_high_floor_tom`], [`gm_perc_044_pedal_hi_hat`],
//!   [`gm_perc_045_low_tom`], [`gm_perc_046_open_hi_hat`],
//!   [`gm_perc_047_low_mid_tom`], [`gm_perc_048_hi_mid_tom`],
//!   [`gm_perc_049_crash_cymbal_1`], [`gm_perc_050_high_tom`]
//! - **Drum Kit (Channel 10) — Series 3 (Notes 51–58)**:
//!   [`gm_perc_051_ride_cymbal_1`], [`gm_perc_052_chinese_cymbal`],
//!   [`gm_perc_053_ride_bell`], [`gm_perc_054_tambourine`],
//!   [`gm_perc_055_splash_cymbal`], [`gm_perc_056_cowbell`],
//!   [`gm_perc_057_crash_cymbal_2`], [`gm_perc_058_vibraslap`]
//! - **Drum Kit (Channel 10) — Series 4 (Notes 59–66)**:
//!   [`gm_perc_059_ride_cymbal_2`], [`gm_perc_060_hi_bongo`],
//!   [`gm_perc_061_low_bongo`], [`gm_perc_062_mute_hi_conga`],
//!   [`gm_perc_063_open_hi_conga`], [`gm_perc_064_low_conga`],
//!   [`gm_perc_065_high_timbale`], [`gm_perc_066_low_timbale`]
//! - **Drum Kit (Channel 10) — Series 5 (Notes 67–74)**:
//!   [`gm_perc_067_high_agogo`], [`gm_perc_068_low_agogo`],
//!   [`gm_perc_069_cabasa`], [`gm_perc_070_maracas`],
//!   [`gm_perc_071_short_whistle`], [`gm_perc_072_long_whistle`],
//!   [`gm_perc_073_short_guiro`], [`gm_perc_074_long_guiro`]
//! - **Drum Kit (Channel 10) — Series 6 (Notes 75–81) & Dispatcher**:
//!   [`gm_perc_075_claves`], [`gm_perc_076_hi_wood_block`],
//!   [`gm_perc_077_low_wood_block`], [`gm_perc_078_mute_cuica`],
//!   [`gm_perc_079_open_cuica`], [`gm_perc_080_mute_triangle`],
//!   [`gm_perc_081_open_triangle`], [`gm_percussion_note`]

mod bass;
mod brass;
mod chromatic_percussion;
mod ensemble;
mod ethnic;
mod guitar;
mod organ;
mod percussion;
mod percussive;
mod piano;
mod pipe;
mod reed;
mod sound_effects;
mod strings;
mod synth_effects;
mod synth_lead;
mod synth_pad;

pub use bass::{
    gm_033_acoustic_bass, gm_034_electric_bass_finger, gm_035_electric_bass_pick,
    gm_036_fretless_bass, gm_037_slap_bass_1, gm_038_slap_bass_2, gm_039_synth_bass_1,
    gm_040_synth_bass_2,
};
pub use brass::{
    gm_057_trumpet, gm_058_trombone, gm_059_tuba, gm_060_muted_trumpet, gm_061_french_horn,
    gm_062_brass_section, gm_063_synth_brass_1, gm_064_synth_brass_2,
};
pub use chromatic_percussion::{
    gm_009_celesta, gm_010_glockenspiel, gm_011_music_box, gm_012_vibraphone, gm_013_marimba,
    gm_014_xylophone, gm_015_tubular_bells, gm_016_dulcimer,
};
pub use ensemble::{
    gm_049_string_ensemble_1, gm_050_string_ensemble_2, gm_051_synth_strings_1,
    gm_052_synth_strings_2, gm_053_choir_aahs, gm_054_voice_oohs, gm_055_synth_voice,
    gm_056_orchestra_hit,
};
pub use ethnic::{
    gm_105_sitar, gm_106_banjo, gm_107_shamisen, gm_108_koto, gm_109_kalimba, gm_110_bagpipe,
    gm_111_fiddle, gm_112_shanai,
};
pub use guitar::{
    gm_025_acoustic_guitar_nylon, gm_026_acoustic_guitar_steel, gm_027_electric_guitar_jazz,
    gm_028_electric_guitar_clean, gm_029_electric_guitar_muted, gm_030_overdriven_guitar,
    gm_031_distortion_guitar, gm_032_guitar_harmonics,
};
pub use organ::{
    gm_017_drawbar_organ, gm_018_percussive_organ, gm_019_rock_organ, gm_020_church_organ,
    gm_021_reed_organ, gm_022_accordion, gm_023_harmonica, gm_024_tango_accordion,
};
pub use percussion::{
    gm_perc_035_acoustic_bass_drum, gm_perc_036_bass_drum_1, gm_perc_037_side_stick,
    gm_perc_038_acoustic_snare, gm_perc_039_hand_clap, gm_perc_040_electric_snare,
    gm_perc_041_low_floor_tom, gm_perc_042_closed_hi_hat, gm_perc_043_high_floor_tom,
    gm_perc_044_pedal_hi_hat, gm_perc_045_low_tom, gm_perc_046_open_hi_hat,
    gm_perc_047_low_mid_tom, gm_perc_048_hi_mid_tom, gm_perc_049_crash_cymbal_1,
    gm_perc_050_high_tom, gm_perc_051_ride_cymbal_1, gm_perc_052_chinese_cymbal,
    gm_perc_053_ride_bell, gm_perc_054_tambourine, gm_perc_055_splash_cymbal, gm_perc_056_cowbell,
    gm_perc_057_crash_cymbal_2, gm_perc_058_vibraslap, gm_perc_059_ride_cymbal_2,
    gm_perc_060_hi_bongo, gm_perc_061_low_bongo, gm_perc_062_mute_hi_conga,
    gm_perc_063_open_hi_conga, gm_perc_064_low_conga, gm_perc_065_high_timbale,
    gm_perc_066_low_timbale, gm_perc_067_high_agogo, gm_perc_068_low_agogo, gm_perc_069_cabasa,
    gm_perc_070_maracas, gm_perc_071_short_whistle, gm_perc_072_long_whistle,
    gm_perc_073_short_guiro, gm_perc_074_long_guiro, gm_perc_075_claves, gm_perc_076_hi_wood_block,
    gm_perc_077_low_wood_block, gm_perc_078_mute_cuica, gm_perc_079_open_cuica,
    gm_perc_080_mute_triangle, gm_perc_081_open_triangle, gm_percussion_note,
};
pub use percussive::{
    gm_113_tinkle_bell, gm_114_agogo, gm_115_steel_drums, gm_116_woodblock, gm_117_taiko_drum,
    gm_118_melodic_tom, gm_119_synth_drum, gm_120_reverse_cymbal,
};
pub use piano::{
    gm_001_acoustic_grand_piano, gm_002_bright_acoustic_piano, gm_003_electric_grand_piano,
    gm_004_honky_tonk_piano, gm_005_electric_piano_1, gm_006_electric_piano_2, gm_007_harpsichord,
    gm_008_clavinet,
};
pub use pipe::{
    gm_073_piccolo, gm_074_flute, gm_075_recorder, gm_076_pan_flute, gm_077_blown_bottle,
    gm_078_shakuhachi, gm_079_whistle, gm_080_ocarina,
};
pub use reed::{
    gm_065_soprano_sax, gm_066_alto_sax, gm_067_tenor_sax, gm_068_baritone_sax, gm_069_oboe,
    gm_070_english_horn, gm_071_bassoon, gm_072_clarinet,
};
pub use sound_effects::{
    gm_121_guitar_fret_noise, gm_122_breath_noise, gm_123_seashore, gm_124_bird_tweet,
    gm_125_telephone_ring, gm_126_helicopter, gm_127_applause, gm_128_gunshot,
};
pub use strings::{
    gm_041_violin, gm_042_viola, gm_043_cello, gm_044_contrabass, gm_045_tremolo_strings,
    gm_046_pizzicato_strings, gm_047_orchestral_harp, gm_048_timpani,
};
pub use synth_effects::{
    gm_097_fx_1_rain, gm_098_fx_2_soundtrack, gm_099_fx_3_crystal, gm_100_fx_4_atmosphere,
    gm_101_fx_5_brightness, gm_102_fx_6_goblins, gm_103_fx_7_echoes, gm_104_fx_8_sci_fi,
};
pub use synth_lead::{
    gm_081_lead_1_square, gm_082_lead_2_sawtooth, gm_083_lead_3_calliope, gm_084_lead_4_chiff,
    gm_085_lead_5_charang, gm_086_lead_6_voice, gm_087_lead_7_fifths, gm_088_lead_8_bass_lead,
};
pub use synth_pad::{
    gm_089_pad_1_new_age, gm_090_pad_2_warm, gm_091_pad_3_polysynth, gm_092_pad_4_choir,
    gm_093_pad_5_bowed, gm_094_pad_6_metallic, gm_095_pad_7_halo, gm_096_pad_8_sweep,
};

use crate::{
    ControlSignal, ImpulseAtomSpec, ResonatorBankSpec, ResonatorMode, impulse_atom, mix,
    resonator_bank,
};
use functone_core::{AudioBuffer, FrameCount, FramePosition, PositionedAudio, Sample, SampleRate};

/// Error returned when rendering a General MIDI preset function.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GmPresetError {
    /// Fundamental frequency must be finite and strictly within `(0, sample_rate / 2)`.
    InvalidFrequency,
    /// Velocity must be finite and within `[0.0, 1.0]`.
    InvalidVelocity,
    /// Percussion MIDI note number must fall within the GM Level 1 Drum Kit map (`35..=81`).
    InvalidPercussionNote,
    /// This GM instrument does not accept a NoteField-following frequency control.
    UnsupportedFrequencyControl,
    /// No implementation exists for the selected Program/model-version pair.
    UnsupportedModelVersion,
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
    /// GM Program 9: Celesta.
    Celesta,
    /// GM Program 10: Glockenspiel.
    Glockenspiel,
    /// GM Program 11: Music Box.
    MusicBox,
    /// GM Program 12: Vibraphone.
    Vibraphone,
    /// GM Program 13: Marimba.
    Marimba,
    /// GM Program 14: Xylophone.
    Xylophone,
    /// GM Program 15: Tubular Bells.
    TubularBells,
    /// GM Program 16: Dulcimer.
    Dulcimer,
    /// GM Program 17: Drawbar Organ.
    DrawbarOrgan,
    /// GM Program 18: Percussive Organ.
    PercussiveOrgan,
    /// GM Program 19: Rock Organ.
    RockOrgan,
    /// GM Program 20: Church Organ.
    ChurchOrgan,
    /// GM Program 21: Reed Organ.
    ReedOrgan,
    /// GM Program 22: Accordion.
    Accordion,
    /// GM Program 23: Harmonica.
    Harmonica,
    /// GM Program 24: Tango Accordion.
    TangoAccordion,
    /// GM Program 25: Acoustic Guitar (nylon).
    AcousticGuitarNylon,
    /// GM Program 26: Acoustic Guitar (steel).
    AcousticGuitarSteel,
    /// GM Program 27: Electric Guitar (jazz).
    ElectricGuitarJazz,
    /// GM Program 28: Electric Guitar (clean).
    ElectricGuitarClean,
    /// GM Program 29: Electric Guitar (muted).
    ElectricGuitarMuted,
    /// GM Program 30: Overdriven Guitar.
    OverdrivenGuitar,
    /// GM Program 31: Distortion Guitar.
    DistortionGuitar,
    /// GM Program 32: Guitar Harmonics.
    GuitarHarmonics,
    /// GM Program 33: Acoustic Bass.
    AcousticBass,
    /// GM Program 34: Electric Bass (finger).
    ElectricBassFinger,
    /// GM Program 35: Electric Bass (pick).
    ElectricBassPick,
    /// GM Program 36: Fretless Bass.
    FretlessBass,
    /// GM Program 37: Slap Bass 1.
    SlapBass1,
    /// GM Program 38: Slap Bass 2.
    SlapBass2,
    /// GM Program 39: Synth Bass 1.
    SynthBass1,
    /// GM Program 40: Synth Bass 2.
    SynthBass2,
    /// GM Program 41: Violin.
    Violin,
    /// GM Program 42: Viola.
    Viola,
    /// GM Program 43: Cello.
    Cello,
    /// GM Program 44: Contrabass.
    Contrabass,
    /// GM Program 45: Tremolo Strings.
    TremoloStrings,
    /// GM Program 46: Pizzicato Strings.
    PizzicatoStrings,
    /// GM Program 47: Orchestral Harp.
    OrchestralHarp,
    /// GM Program 48: Timpani.
    Timpani,
    /// GM Program 49: String Ensemble 1.
    StringEnsemble1,
    /// GM Program 50: String Ensemble 2.
    StringEnsemble2,
    /// GM Program 51: Synth Strings 1.
    SynthStrings1,
    /// GM Program 52: Synth Strings 2.
    SynthStrings2,
    /// GM Program 53: Choir Aahs.
    ChoirAahs,
    /// GM Program 54: Voice Oohs.
    VoiceOohs,
    /// GM Program 55: Synth Voice.
    SynthVoice,
    /// GM Program 56: Orchestra Hit.
    OrchestraHit,
    /// GM Program 57: Trumpet.
    Trumpet,
    /// GM Program 58: Trombone.
    Trombone,
    /// GM Program 59: Tuba.
    Tuba,
    /// GM Program 60: Muted Trumpet.
    MutedTrumpet,
    /// GM Program 61: French Horn.
    FrenchHorn,
    /// GM Program 62: Brass Section.
    BrassSection,
    /// GM Program 63: Synth Brass 1.
    SynthBrass1,
    /// GM Program 64: Synth Brass 2.
    SynthBrass2,
    /// GM Program 65: Soprano Sax.
    SopranoSax,
    /// GM Program 66: Alto Sax.
    AltoSax,
    /// GM Program 67: Tenor Sax.
    TenorSax,
    /// GM Program 68: Baritone Sax.
    BaritoneSax,
    /// GM Program 69: Oboe.
    Oboe,
    /// GM Program 70: English Horn.
    EnglishHorn,
    /// GM Program 71: Bassoon.
    Bassoon,
    /// GM Program 72: Clarinet.
    Clarinet,
    /// GM Program 73: Piccolo.
    Piccolo,
    /// GM Program 74: Flute.
    Flute,
    /// GM Program 75: Recorder.
    Recorder,
    /// GM Program 76: Pan Flute.
    PanFlute,
    /// GM Program 77: Blown Bottle.
    BlownBottle,
    /// GM Program 78: Shakuhachi.
    Shakuhachi,
    /// GM Program 79: Whistle.
    Whistle,
    /// GM Program 80: Ocarina.
    Ocarina,
    /// GM Program 81: Lead 1 (square).
    Lead1Square,
    /// GM Program 82: Lead 2 (sawtooth).
    Lead2Sawtooth,
    /// GM Program 83: Lead 3 (calliope).
    Lead3Calliope,
    /// GM Program 84: Lead 4 (chiff).
    Lead4Chiff,
    /// GM Program 85: Lead 5 (charang).
    Lead5Charang,
    /// GM Program 86: Lead 6 (voice).
    Lead6Voice,
    /// GM Program 87: Lead 7 (fifths).
    Lead7Fifths,
    /// GM Program 88: Lead 8 (bass + lead).
    Lead8BassLead,
    /// GM Program 89: Pad 1 (new age).
    Pad1NewAge,
    /// GM Program 90: Pad 2 (warm).
    Pad2Warm,
    /// GM Program 91: Pad 3 (polysynth).
    Pad3Polysynth,
    /// GM Program 92: Pad 4 (choir).
    Pad4Choir,
    /// GM Program 93: Pad 5 (bowed).
    Pad5Bowed,
    /// GM Program 94: Pad 6 (metallic).
    Pad6Metallic,
    /// GM Program 95: Pad 7 (halo).
    Pad7Halo,
    /// GM Program 96: Pad 8 (sweep).
    Pad8Sweep,
    /// GM Program 97: FX 1 (rain).
    Fx1Rain,
    /// GM Program 98: FX 2 (soundtrack).
    Fx2Soundtrack,
    /// GM Program 99: FX 3 (crystal).
    Fx3Crystal,
    /// GM Program 100: FX 4 (atmosphere).
    Fx4Atmosphere,
    /// GM Program 101: FX 5 (brightness).
    Fx5Brightness,
    /// GM Program 102: FX 6 (goblins).
    Fx6Goblins,
    /// GM Program 103: FX 7 (echoes).
    Fx7Echoes,
    /// GM Program 104: FX 8 (sci-fi).
    Fx8SciFi,
    /// GM Program 105: Sitar.
    Sitar,
    /// GM Program 106: Banjo.
    Banjo,
    /// GM Program 107: Shamisen.
    Shamisen,
    /// GM Program 108: Koto.
    Koto,
    /// GM Program 109: Kalimba.
    Kalimba,
    /// GM Program 110: Bagpipe.
    Bagpipe,
    /// GM Program 111: Fiddle.
    Fiddle,
    /// GM Program 112: Shanai.
    Shanai,
    /// GM Program 113: Tinkle Bell.
    TinkleBell,
    /// GM Program 114: Agogo.
    Agogo,
    /// GM Program 115: Steel Drums.
    SteelDrums,
    /// GM Program 116: Woodblock.
    Woodblock,
    /// GM Program 117: Taiko Drum.
    TaikoDrum,
    /// GM Program 118: Melodic Tom.
    MelodicTom,
    /// GM Program 119: Synth Drum.
    SynthDrum,
    /// GM Program 120: Reverse Cymbal.
    ReverseCymbal,
    /// GM Program 121: Guitar Fret Noise.
    GuitarFretNoise,
    /// GM Program 122: Breath Noise.
    BreathNoise,
    /// GM Program 123: Seashore.
    Seashore,
    /// GM Program 124: Bird Tweet.
    BirdTweet,
    /// GM Program 125: Telephone Ring.
    TelephoneRing,
    /// GM Program 126: Helicopter.
    Helicopter,
    /// GM Program 127: Applause.
    Applause,
    /// GM Program 128: Gunshot.
    Gunshot,
}

/// Complete catalog of all 128 General MIDI Level 1 presets.
pub const ALL_GM_PRESETS: [GmPresetId; 128] = [
    GmPresetId::AcousticGrandPiano,
    GmPresetId::BrightAcousticPiano,
    GmPresetId::ElectricGrandPiano,
    GmPresetId::HonkyTonkPiano,
    GmPresetId::ElectricPiano1,
    GmPresetId::ElectricPiano2,
    GmPresetId::Harpsichord,
    GmPresetId::Clavinet,
    GmPresetId::Celesta,
    GmPresetId::Glockenspiel,
    GmPresetId::MusicBox,
    GmPresetId::Vibraphone,
    GmPresetId::Marimba,
    GmPresetId::Xylophone,
    GmPresetId::TubularBells,
    GmPresetId::Dulcimer,
    GmPresetId::DrawbarOrgan,
    GmPresetId::PercussiveOrgan,
    GmPresetId::RockOrgan,
    GmPresetId::ChurchOrgan,
    GmPresetId::ReedOrgan,
    GmPresetId::Accordion,
    GmPresetId::Harmonica,
    GmPresetId::TangoAccordion,
    GmPresetId::AcousticGuitarNylon,
    GmPresetId::AcousticGuitarSteel,
    GmPresetId::ElectricGuitarJazz,
    GmPresetId::ElectricGuitarClean,
    GmPresetId::ElectricGuitarMuted,
    GmPresetId::OverdrivenGuitar,
    GmPresetId::DistortionGuitar,
    GmPresetId::GuitarHarmonics,
    GmPresetId::AcousticBass,
    GmPresetId::ElectricBassFinger,
    GmPresetId::ElectricBassPick,
    GmPresetId::FretlessBass,
    GmPresetId::SlapBass1,
    GmPresetId::SlapBass2,
    GmPresetId::SynthBass1,
    GmPresetId::SynthBass2,
    GmPresetId::Violin,
    GmPresetId::Viola,
    GmPresetId::Cello,
    GmPresetId::Contrabass,
    GmPresetId::TremoloStrings,
    GmPresetId::PizzicatoStrings,
    GmPresetId::OrchestralHarp,
    GmPresetId::Timpani,
    GmPresetId::StringEnsemble1,
    GmPresetId::StringEnsemble2,
    GmPresetId::SynthStrings1,
    GmPresetId::SynthStrings2,
    GmPresetId::ChoirAahs,
    GmPresetId::VoiceOohs,
    GmPresetId::SynthVoice,
    GmPresetId::OrchestraHit,
    GmPresetId::Trumpet,
    GmPresetId::Trombone,
    GmPresetId::Tuba,
    GmPresetId::MutedTrumpet,
    GmPresetId::FrenchHorn,
    GmPresetId::BrassSection,
    GmPresetId::SynthBrass1,
    GmPresetId::SynthBrass2,
    GmPresetId::SopranoSax,
    GmPresetId::AltoSax,
    GmPresetId::TenorSax,
    GmPresetId::BaritoneSax,
    GmPresetId::Oboe,
    GmPresetId::EnglishHorn,
    GmPresetId::Bassoon,
    GmPresetId::Clarinet,
    GmPresetId::Piccolo,
    GmPresetId::Flute,
    GmPresetId::Recorder,
    GmPresetId::PanFlute,
    GmPresetId::BlownBottle,
    GmPresetId::Shakuhachi,
    GmPresetId::Whistle,
    GmPresetId::Ocarina,
    GmPresetId::Lead1Square,
    GmPresetId::Lead2Sawtooth,
    GmPresetId::Lead3Calliope,
    GmPresetId::Lead4Chiff,
    GmPresetId::Lead5Charang,
    GmPresetId::Lead6Voice,
    GmPresetId::Lead7Fifths,
    GmPresetId::Lead8BassLead,
    GmPresetId::Pad1NewAge,
    GmPresetId::Pad2Warm,
    GmPresetId::Pad3Polysynth,
    GmPresetId::Pad4Choir,
    GmPresetId::Pad5Bowed,
    GmPresetId::Pad6Metallic,
    GmPresetId::Pad7Halo,
    GmPresetId::Pad8Sweep,
    GmPresetId::Fx1Rain,
    GmPresetId::Fx2Soundtrack,
    GmPresetId::Fx3Crystal,
    GmPresetId::Fx4Atmosphere,
    GmPresetId::Fx5Brightness,
    GmPresetId::Fx6Goblins,
    GmPresetId::Fx7Echoes,
    GmPresetId::Fx8SciFi,
    GmPresetId::Sitar,
    GmPresetId::Banjo,
    GmPresetId::Shamisen,
    GmPresetId::Koto,
    GmPresetId::Kalimba,
    GmPresetId::Bagpipe,
    GmPresetId::Fiddle,
    GmPresetId::Shanai,
    GmPresetId::TinkleBell,
    GmPresetId::Agogo,
    GmPresetId::SteelDrums,
    GmPresetId::Woodblock,
    GmPresetId::TaikoDrum,
    GmPresetId::MelodicTom,
    GmPresetId::SynthDrum,
    GmPresetId::ReverseCymbal,
    GmPresetId::GuitarFretNoise,
    GmPresetId::BreathNoise,
    GmPresetId::Seashore,
    GmPresetId::BirdTweet,
    GmPresetId::TelephoneRing,
    GmPresetId::Helicopter,
    GmPresetId::Applause,
    GmPresetId::Gunshot,
];

impl GmPresetId {
    /// Returns whether a GM model version is implemented for this preset.
    /// Version 1 is the original implementation for every Program. Version 2
    /// is currently available for Programs 25–29 and 33–35.
    pub const fn supports_model_version(self, version: u32) -> bool {
        match version {
            1 => true,
            2 => matches!(
                self,
                Self::AcousticGuitarNylon
                    | Self::AcousticGuitarSteel
                    | Self::ElectricGuitarJazz
                    | Self::ElectricGuitarClean
                    | Self::ElectricGuitarMuted
                    | Self::AcousticBass
                    | Self::ElectricBassFinger
                    | Self::ElectricBassPick
            ),
            _ => false,
        }
    }

    /// Renders an explicitly selected GM model version. Version 1 dispatches
    /// to the legacy `render` path without changing its samples.
    pub fn render_with_model_version(
        self,
        version: u32,
        frequency_hz: f64,
        velocity: f64,
        frames: FrameCount,
        sample_rate: SampleRate,
    ) -> Result<AudioBuffer, GmPresetError> {
        match version {
            1 => self.render(frequency_hz, velocity, frames, sample_rate),
            2 => match self {
                Self::AcousticGuitarNylon => guitar::gm_025_acoustic_guitar_nylon_v2(
                    frequency_hz,
                    velocity,
                    frames,
                    sample_rate,
                ),
                Self::AcousticGuitarSteel => guitar::gm_026_acoustic_guitar_steel_v2(
                    frequency_hz,
                    velocity,
                    frames,
                    sample_rate,
                ),
                Self::ElectricGuitarJazz => guitar::gm_027_electric_guitar_jazz_v2(
                    frequency_hz,
                    velocity,
                    frames,
                    sample_rate,
                ),
                Self::ElectricGuitarClean => guitar::gm_028_electric_guitar_clean_v2(
                    frequency_hz,
                    velocity,
                    frames,
                    sample_rate,
                ),
                Self::ElectricGuitarMuted => guitar::gm_029_electric_guitar_muted_v2(
                    frequency_hz,
                    velocity,
                    frames,
                    sample_rate,
                ),
                Self::AcousticBass => {
                    bass::gm_033_acoustic_bass_v2(frequency_hz, velocity, frames, sample_rate)
                }
                Self::ElectricBassFinger => bass::gm_034_electric_bass_finger_v2(
                    frequency_hz,
                    velocity,
                    frames,
                    sample_rate,
                ),
                Self::ElectricBassPick => {
                    bass::gm_035_electric_bass_pick_v2(frequency_hz, velocity, frames, sample_rate)
                }
                _ => Err(GmPresetError::UnsupportedModelVersion),
            },
            _ => Err(GmPresetError::UnsupportedModelVersion),
        }
    }

    /// Whether this preset currently supports a per-note pitch curve.
    ///
    /// Pitch-curve support is deliberately opt-in per preset because many GM
    /// generators contain pitch-dependent layers or control behavior that
    /// cannot be reproduced by simply varying their fundamental.
    pub const fn supports_pitch_curve(self) -> bool {
        matches!(self, Self::SynthBass1)
    }

    /// Renders this preset with a frame-varying fundamental frequency when
    /// supported. The configured fixed-frequency [`Self::render`] path is
    /// unchanged. At present only GM Program 39 (Synth Bass 1) is supported.
    pub fn render_with_frequency_control(
        self,
        frequency: &ControlSignal,
        velocity: f64,
        frames: FrameCount,
        sample_rate: SampleRate,
    ) -> Result<AudioBuffer, GmPresetError> {
        match self {
            Self::SynthBass1 => bass::gm_039_synth_bass_1_with_frequency_control(
                frequency,
                velocity,
                frames,
                sample_rate,
            ),
            _ => Err(GmPresetError::UnsupportedFrequencyControl),
        }
    }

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
            Self::Celesta => 9,
            Self::Glockenspiel => 10,
            Self::MusicBox => 11,
            Self::Vibraphone => 12,
            Self::Marimba => 13,
            Self::Xylophone => 14,
            Self::TubularBells => 15,
            Self::Dulcimer => 16,
            Self::DrawbarOrgan => 17,
            Self::PercussiveOrgan => 18,
            Self::RockOrgan => 19,
            Self::ChurchOrgan => 20,
            Self::ReedOrgan => 21,
            Self::Accordion => 22,
            Self::Harmonica => 23,
            Self::TangoAccordion => 24,
            Self::AcousticGuitarNylon => 25,
            Self::AcousticGuitarSteel => 26,
            Self::ElectricGuitarJazz => 27,
            Self::ElectricGuitarClean => 28,
            Self::ElectricGuitarMuted => 29,
            Self::OverdrivenGuitar => 30,
            Self::DistortionGuitar => 31,
            Self::GuitarHarmonics => 32,
            Self::AcousticBass => 33,
            Self::ElectricBassFinger => 34,
            Self::ElectricBassPick => 35,
            Self::FretlessBass => 36,
            Self::SlapBass1 => 37,
            Self::SlapBass2 => 38,
            Self::SynthBass1 => 39,
            Self::SynthBass2 => 40,
            Self::Violin => 41,
            Self::Viola => 42,
            Self::Cello => 43,
            Self::Contrabass => 44,
            Self::TremoloStrings => 45,
            Self::PizzicatoStrings => 46,
            Self::OrchestralHarp => 47,
            Self::Timpani => 48,
            Self::StringEnsemble1 => 49,
            Self::StringEnsemble2 => 50,
            Self::SynthStrings1 => 51,
            Self::SynthStrings2 => 52,
            Self::ChoirAahs => 53,
            Self::VoiceOohs => 54,
            Self::SynthVoice => 55,
            Self::OrchestraHit => 56,
            Self::Trumpet => 57,
            Self::Trombone => 58,
            Self::Tuba => 59,
            Self::MutedTrumpet => 60,
            Self::FrenchHorn => 61,
            Self::BrassSection => 62,
            Self::SynthBrass1 => 63,
            Self::SynthBrass2 => 64,
            Self::SopranoSax => 65,
            Self::AltoSax => 66,
            Self::TenorSax => 67,
            Self::BaritoneSax => 68,
            Self::Oboe => 69,
            Self::EnglishHorn => 70,
            Self::Bassoon => 71,
            Self::Clarinet => 72,
            Self::Piccolo => 73,
            Self::Flute => 74,
            Self::Recorder => 75,
            Self::PanFlute => 76,
            Self::BlownBottle => 77,
            Self::Shakuhachi => 78,
            Self::Whistle => 79,
            Self::Ocarina => 80,
            Self::Lead1Square => 81,
            Self::Lead2Sawtooth => 82,
            Self::Lead3Calliope => 83,
            Self::Lead4Chiff => 84,
            Self::Lead5Charang => 85,
            Self::Lead6Voice => 86,
            Self::Lead7Fifths => 87,
            Self::Lead8BassLead => 88,
            Self::Pad1NewAge => 89,
            Self::Pad2Warm => 90,
            Self::Pad3Polysynth => 91,
            Self::Pad4Choir => 92,
            Self::Pad5Bowed => 93,
            Self::Pad6Metallic => 94,
            Self::Pad7Halo => 95,
            Self::Pad8Sweep => 96,
            Self::Fx1Rain => 97,
            Self::Fx2Soundtrack => 98,
            Self::Fx3Crystal => 99,
            Self::Fx4Atmosphere => 100,
            Self::Fx5Brightness => 101,
            Self::Fx6Goblins => 102,
            Self::Fx7Echoes => 103,
            Self::Fx8SciFi => 104,
            Self::Sitar => 105,
            Self::Banjo => 106,
            Self::Shamisen => 107,
            Self::Koto => 108,
            Self::Kalimba => 109,
            Self::Bagpipe => 110,
            Self::Fiddle => 111,
            Self::Shanai => 112,
            Self::TinkleBell => 113,
            Self::Agogo => 114,
            Self::SteelDrums => 115,
            Self::Woodblock => 116,
            Self::TaikoDrum => 117,
            Self::MelodicTom => 118,
            Self::SynthDrum => 119,
            Self::ReverseCymbal => 120,
            Self::GuitarFretNoise => 121,
            Self::BreathNoise => 122,
            Self::Seashore => 123,
            Self::BirdTweet => 124,
            Self::TelephoneRing => 125,
            Self::Helicopter => 126,
            Self::Applause => 127,
            Self::Gunshot => 128,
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
            Self::Celesta => "gm_009_celesta",
            Self::Glockenspiel => "gm_010_glockenspiel",
            Self::MusicBox => "gm_011_music_box",
            Self::Vibraphone => "gm_012_vibraphone",
            Self::Marimba => "gm_013_marimba",
            Self::Xylophone => "gm_014_xylophone",
            Self::TubularBells => "gm_015_tubular_bells",
            Self::Dulcimer => "gm_016_dulcimer",
            Self::DrawbarOrgan => "gm_017_drawbar_organ",
            Self::PercussiveOrgan => "gm_018_percussive_organ",
            Self::RockOrgan => "gm_019_rock_organ",
            Self::ChurchOrgan => "gm_020_church_organ",
            Self::ReedOrgan => "gm_021_reed_organ",
            Self::Accordion => "gm_022_accordion",
            Self::Harmonica => "gm_023_harmonica",
            Self::TangoAccordion => "gm_024_tango_accordion",
            Self::AcousticGuitarNylon => "gm_025_acoustic_guitar_nylon",
            Self::AcousticGuitarSteel => "gm_026_acoustic_guitar_steel",
            Self::ElectricGuitarJazz => "gm_027_electric_guitar_jazz",
            Self::ElectricGuitarClean => "gm_028_electric_guitar_clean",
            Self::ElectricGuitarMuted => "gm_029_electric_guitar_muted",
            Self::OverdrivenGuitar => "gm_030_overdriven_guitar",
            Self::DistortionGuitar => "gm_031_distortion_guitar",
            Self::GuitarHarmonics => "gm_032_guitar_harmonics",
            Self::AcousticBass => "gm_033_acoustic_bass",
            Self::ElectricBassFinger => "gm_034_electric_bass_finger",
            Self::ElectricBassPick => "gm_035_electric_bass_pick",
            Self::FretlessBass => "gm_036_fretless_bass",
            Self::SlapBass1 => "gm_037_slap_bass_1",
            Self::SlapBass2 => "gm_038_slap_bass_2",
            Self::SynthBass1 => "gm_039_synth_bass_1",
            Self::SynthBass2 => "gm_040_synth_bass_2",
            Self::Violin => "gm_041_violin",
            Self::Viola => "gm_042_viola",
            Self::Cello => "gm_043_cello",
            Self::Contrabass => "gm_044_contrabass",
            Self::TremoloStrings => "gm_045_tremolo_strings",
            Self::PizzicatoStrings => "gm_046_pizzicato_strings",
            Self::OrchestralHarp => "gm_047_orchestral_harp",
            Self::Timpani => "gm_048_timpani",
            Self::StringEnsemble1 => "gm_049_string_ensemble_1",
            Self::StringEnsemble2 => "gm_050_string_ensemble_2",
            Self::SynthStrings1 => "gm_051_synth_strings_1",
            Self::SynthStrings2 => "gm_052_synth_strings_2",
            Self::ChoirAahs => "gm_053_choir_aahs",
            Self::VoiceOohs => "gm_054_voice_oohs",
            Self::SynthVoice => "gm_055_synth_voice",
            Self::OrchestraHit => "gm_056_orchestra_hit",
            Self::Trumpet => "gm_057_trumpet",
            Self::Trombone => "gm_058_trombone",
            Self::Tuba => "gm_059_tuba",
            Self::MutedTrumpet => "gm_060_muted_trumpet",
            Self::FrenchHorn => "gm_061_french_horn",
            Self::BrassSection => "gm_062_brass_section",
            Self::SynthBrass1 => "gm_063_synth_brass_1",
            Self::SynthBrass2 => "gm_064_synth_brass_2",
            Self::SopranoSax => "gm_065_soprano_sax",
            Self::AltoSax => "gm_066_alto_sax",
            Self::TenorSax => "gm_067_tenor_sax",
            Self::BaritoneSax => "gm_068_baritone_sax",
            Self::Oboe => "gm_069_oboe",
            Self::EnglishHorn => "gm_070_english_horn",
            Self::Bassoon => "gm_071_bassoon",
            Self::Clarinet => "gm_072_clarinet",
            Self::Piccolo => "gm_073_piccolo",
            Self::Flute => "gm_074_flute",
            Self::Recorder => "gm_075_recorder",
            Self::PanFlute => "gm_076_pan_flute",
            Self::BlownBottle => "gm_077_blown_bottle",
            Self::Shakuhachi => "gm_078_shakuhachi",
            Self::Whistle => "gm_079_whistle",
            Self::Ocarina => "gm_080_ocarina",
            Self::Lead1Square => "gm_081_lead_1_square",
            Self::Lead2Sawtooth => "gm_082_lead_2_sawtooth",
            Self::Lead3Calliope => "gm_083_lead_3_calliope",
            Self::Lead4Chiff => "gm_084_lead_4_chiff",
            Self::Lead5Charang => "gm_085_lead_5_charang",
            Self::Lead6Voice => "gm_086_lead_6_voice",
            Self::Lead7Fifths => "gm_087_lead_7_fifths",
            Self::Lead8BassLead => "gm_088_lead_8_bass_lead",
            Self::Pad1NewAge => "gm_089_pad_1_new_age",
            Self::Pad2Warm => "gm_090_pad_2_warm",
            Self::Pad3Polysynth => "gm_091_pad_3_polysynth",
            Self::Pad4Choir => "gm_092_pad_4_choir",
            Self::Pad5Bowed => "gm_093_pad_5_bowed",
            Self::Pad6Metallic => "gm_094_pad_6_metallic",
            Self::Pad7Halo => "gm_095_pad_7_halo",
            Self::Pad8Sweep => "gm_096_pad_8_sweep",
            Self::Fx1Rain => "gm_097_fx_1_rain",
            Self::Fx2Soundtrack => "gm_098_fx_2_soundtrack",
            Self::Fx3Crystal => "gm_099_fx_3_crystal",
            Self::Fx4Atmosphere => "gm_100_fx_4_atmosphere",
            Self::Fx5Brightness => "gm_101_fx_5_brightness",
            Self::Fx6Goblins => "gm_102_fx_6_goblins",
            Self::Fx7Echoes => "gm_103_fx_7_echoes",
            Self::Fx8SciFi => "gm_104_fx_8_sci_fi",
            Self::Sitar => "gm_105_sitar",
            Self::Banjo => "gm_106_banjo",
            Self::Shamisen => "gm_107_shamisen",
            Self::Koto => "gm_108_koto",
            Self::Kalimba => "gm_109_kalimba",
            Self::Bagpipe => "gm_110_bagpipe",
            Self::Fiddle => "gm_111_fiddle",
            Self::Shanai => "gm_112_shanai",
            Self::TinkleBell => "gm_113_tinkle_bell",
            Self::Agogo => "gm_114_agogo",
            Self::SteelDrums => "gm_115_steel_drums",
            Self::Woodblock => "gm_116_woodblock",
            Self::TaikoDrum => "gm_117_taiko_drum",
            Self::MelodicTom => "gm_118_melodic_tom",
            Self::SynthDrum => "gm_119_synth_drum",
            Self::ReverseCymbal => "gm_120_reverse_cymbal",
            Self::GuitarFretNoise => "gm_121_guitar_fret_noise",
            Self::BreathNoise => "gm_122_breath_noise",
            Self::Seashore => "gm_123_seashore",
            Self::BirdTweet => "gm_124_bird_tweet",
            Self::TelephoneRing => "gm_125_telephone_ring",
            Self::Helicopter => "gm_126_helicopter",
            Self::Applause => "gm_127_applause",
            Self::Gunshot => "gm_128_gunshot",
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
            Self::Celesta => gm_009_celesta(frequency_hz, velocity, frames, sample_rate),
            Self::Glockenspiel => gm_010_glockenspiel(frequency_hz, velocity, frames, sample_rate),
            Self::MusicBox => gm_011_music_box(frequency_hz, velocity, frames, sample_rate),
            Self::Vibraphone => gm_012_vibraphone(frequency_hz, velocity, frames, sample_rate),
            Self::Marimba => gm_013_marimba(frequency_hz, velocity, frames, sample_rate),
            Self::Xylophone => gm_014_xylophone(frequency_hz, velocity, frames, sample_rate),
            Self::TubularBells => gm_015_tubular_bells(frequency_hz, velocity, frames, sample_rate),
            Self::Dulcimer => gm_016_dulcimer(frequency_hz, velocity, frames, sample_rate),
            Self::DrawbarOrgan => gm_017_drawbar_organ(frequency_hz, velocity, frames, sample_rate),
            Self::PercussiveOrgan => {
                gm_018_percussive_organ(frequency_hz, velocity, frames, sample_rate)
            }
            Self::RockOrgan => gm_019_rock_organ(frequency_hz, velocity, frames, sample_rate),
            Self::ChurchOrgan => gm_020_church_organ(frequency_hz, velocity, frames, sample_rate),
            Self::ReedOrgan => gm_021_reed_organ(frequency_hz, velocity, frames, sample_rate),
            Self::Accordion => gm_022_accordion(frequency_hz, velocity, frames, sample_rate),
            Self::Harmonica => gm_023_harmonica(frequency_hz, velocity, frames, sample_rate),
            Self::TangoAccordion => {
                gm_024_tango_accordion(frequency_hz, velocity, frames, sample_rate)
            }
            Self::AcousticGuitarNylon => {
                gm_025_acoustic_guitar_nylon(frequency_hz, velocity, frames, sample_rate)
            }
            Self::AcousticGuitarSteel => {
                gm_026_acoustic_guitar_steel(frequency_hz, velocity, frames, sample_rate)
            }
            Self::ElectricGuitarJazz => {
                gm_027_electric_guitar_jazz(frequency_hz, velocity, frames, sample_rate)
            }
            Self::ElectricGuitarClean => {
                gm_028_electric_guitar_clean(frequency_hz, velocity, frames, sample_rate)
            }
            Self::ElectricGuitarMuted => {
                gm_029_electric_guitar_muted(frequency_hz, velocity, frames, sample_rate)
            }
            Self::OverdrivenGuitar => {
                gm_030_overdriven_guitar(frequency_hz, velocity, frames, sample_rate)
            }
            Self::DistortionGuitar => {
                gm_031_distortion_guitar(frequency_hz, velocity, frames, sample_rate)
            }
            Self::GuitarHarmonics => {
                gm_032_guitar_harmonics(frequency_hz, velocity, frames, sample_rate)
            }
            Self::AcousticBass => gm_033_acoustic_bass(frequency_hz, velocity, frames, sample_rate),
            Self::ElectricBassFinger => {
                gm_034_electric_bass_finger(frequency_hz, velocity, frames, sample_rate)
            }
            Self::ElectricBassPick => {
                gm_035_electric_bass_pick(frequency_hz, velocity, frames, sample_rate)
            }
            Self::FretlessBass => gm_036_fretless_bass(frequency_hz, velocity, frames, sample_rate),
            Self::SlapBass1 => gm_037_slap_bass_1(frequency_hz, velocity, frames, sample_rate),
            Self::SlapBass2 => gm_038_slap_bass_2(frequency_hz, velocity, frames, sample_rate),
            Self::SynthBass1 => gm_039_synth_bass_1(frequency_hz, velocity, frames, sample_rate),
            Self::SynthBass2 => gm_040_synth_bass_2(frequency_hz, velocity, frames, sample_rate),
            Self::Violin => gm_041_violin(frequency_hz, velocity, frames, sample_rate),
            Self::Viola => gm_042_viola(frequency_hz, velocity, frames, sample_rate),
            Self::Cello => gm_043_cello(frequency_hz, velocity, frames, sample_rate),
            Self::Contrabass => gm_044_contrabass(frequency_hz, velocity, frames, sample_rate),
            Self::TremoloStrings => {
                gm_045_tremolo_strings(frequency_hz, velocity, frames, sample_rate)
            }
            Self::PizzicatoStrings => {
                gm_046_pizzicato_strings(frequency_hz, velocity, frames, sample_rate)
            }
            Self::OrchestralHarp => {
                gm_047_orchestral_harp(frequency_hz, velocity, frames, sample_rate)
            }
            Self::Timpani => gm_048_timpani(frequency_hz, velocity, frames, sample_rate),
            Self::StringEnsemble1 => {
                gm_049_string_ensemble_1(frequency_hz, velocity, frames, sample_rate)
            }
            Self::StringEnsemble2 => {
                gm_050_string_ensemble_2(frequency_hz, velocity, frames, sample_rate)
            }
            Self::SynthStrings1 => {
                gm_051_synth_strings_1(frequency_hz, velocity, frames, sample_rate)
            }
            Self::SynthStrings2 => {
                gm_052_synth_strings_2(frequency_hz, velocity, frames, sample_rate)
            }
            Self::ChoirAahs => gm_053_choir_aahs(frequency_hz, velocity, frames, sample_rate),
            Self::VoiceOohs => gm_054_voice_oohs(frequency_hz, velocity, frames, sample_rate),
            Self::SynthVoice => gm_055_synth_voice(frequency_hz, velocity, frames, sample_rate),
            Self::OrchestraHit => gm_056_orchestra_hit(frequency_hz, velocity, frames, sample_rate),
            Self::Trumpet => gm_057_trumpet(frequency_hz, velocity, frames, sample_rate),
            Self::Trombone => gm_058_trombone(frequency_hz, velocity, frames, sample_rate),
            Self::Tuba => gm_059_tuba(frequency_hz, velocity, frames, sample_rate),
            Self::MutedTrumpet => gm_060_muted_trumpet(frequency_hz, velocity, frames, sample_rate),
            Self::FrenchHorn => gm_061_french_horn(frequency_hz, velocity, frames, sample_rate),
            Self::BrassSection => gm_062_brass_section(frequency_hz, velocity, frames, sample_rate),
            Self::SynthBrass1 => gm_063_synth_brass_1(frequency_hz, velocity, frames, sample_rate),
            Self::SynthBrass2 => gm_064_synth_brass_2(frequency_hz, velocity, frames, sample_rate),
            Self::SopranoSax => gm_065_soprano_sax(frequency_hz, velocity, frames, sample_rate),
            Self::AltoSax => gm_066_alto_sax(frequency_hz, velocity, frames, sample_rate),
            Self::TenorSax => gm_067_tenor_sax(frequency_hz, velocity, frames, sample_rate),
            Self::BaritoneSax => gm_068_baritone_sax(frequency_hz, velocity, frames, sample_rate),
            Self::Oboe => gm_069_oboe(frequency_hz, velocity, frames, sample_rate),
            Self::EnglishHorn => gm_070_english_horn(frequency_hz, velocity, frames, sample_rate),
            Self::Bassoon => gm_071_bassoon(frequency_hz, velocity, frames, sample_rate),
            Self::Clarinet => gm_072_clarinet(frequency_hz, velocity, frames, sample_rate),
            Self::Piccolo => gm_073_piccolo(frequency_hz, velocity, frames, sample_rate),
            Self::Flute => gm_074_flute(frequency_hz, velocity, frames, sample_rate),
            Self::Recorder => gm_075_recorder(frequency_hz, velocity, frames, sample_rate),
            Self::PanFlute => gm_076_pan_flute(frequency_hz, velocity, frames, sample_rate),
            Self::BlownBottle => gm_077_blown_bottle(frequency_hz, velocity, frames, sample_rate),
            Self::Shakuhachi => gm_078_shakuhachi(frequency_hz, velocity, frames, sample_rate),
            Self::Whistle => gm_079_whistle(frequency_hz, velocity, frames, sample_rate),
            Self::Ocarina => gm_080_ocarina(frequency_hz, velocity, frames, sample_rate),
            Self::Lead1Square => gm_081_lead_1_square(frequency_hz, velocity, frames, sample_rate),
            Self::Lead2Sawtooth => {
                gm_082_lead_2_sawtooth(frequency_hz, velocity, frames, sample_rate)
            }
            Self::Lead3Calliope => {
                gm_083_lead_3_calliope(frequency_hz, velocity, frames, sample_rate)
            }
            Self::Lead4Chiff => gm_084_lead_4_chiff(frequency_hz, velocity, frames, sample_rate),
            Self::Lead5Charang => {
                gm_085_lead_5_charang(frequency_hz, velocity, frames, sample_rate)
            }
            Self::Lead6Voice => gm_086_lead_6_voice(frequency_hz, velocity, frames, sample_rate),
            Self::Lead7Fifths => gm_087_lead_7_fifths(frequency_hz, velocity, frames, sample_rate),
            Self::Lead8BassLead => {
                gm_088_lead_8_bass_lead(frequency_hz, velocity, frames, sample_rate)
            }
            Self::Pad1NewAge => gm_089_pad_1_new_age(frequency_hz, velocity, frames, sample_rate),
            Self::Pad2Warm => gm_090_pad_2_warm(frequency_hz, velocity, frames, sample_rate),
            Self::Pad3Polysynth => {
                gm_091_pad_3_polysynth(frequency_hz, velocity, frames, sample_rate)
            }
            Self::Pad4Choir => gm_092_pad_4_choir(frequency_hz, velocity, frames, sample_rate),
            Self::Pad5Bowed => gm_093_pad_5_bowed(frequency_hz, velocity, frames, sample_rate),
            Self::Pad6Metallic => {
                gm_094_pad_6_metallic(frequency_hz, velocity, frames, sample_rate)
            }
            Self::Pad7Halo => gm_095_pad_7_halo(frequency_hz, velocity, frames, sample_rate),
            Self::Pad8Sweep => gm_096_pad_8_sweep(frequency_hz, velocity, frames, sample_rate),
            Self::Fx1Rain => gm_097_fx_1_rain(frequency_hz, velocity, frames, sample_rate),
            Self::Fx2Soundtrack => {
                gm_098_fx_2_soundtrack(frequency_hz, velocity, frames, sample_rate)
            }
            Self::Fx3Crystal => gm_099_fx_3_crystal(frequency_hz, velocity, frames, sample_rate),
            Self::Fx4Atmosphere => {
                gm_100_fx_4_atmosphere(frequency_hz, velocity, frames, sample_rate)
            }
            Self::Fx5Brightness => {
                gm_101_fx_5_brightness(frequency_hz, velocity, frames, sample_rate)
            }
            Self::Fx6Goblins => gm_102_fx_6_goblins(frequency_hz, velocity, frames, sample_rate),
            Self::Fx7Echoes => gm_103_fx_7_echoes(frequency_hz, velocity, frames, sample_rate),
            Self::Fx8SciFi => gm_104_fx_8_sci_fi(frequency_hz, velocity, frames, sample_rate),
            Self::Sitar => gm_105_sitar(frequency_hz, velocity, frames, sample_rate),
            Self::Banjo => gm_106_banjo(frequency_hz, velocity, frames, sample_rate),
            Self::Shamisen => gm_107_shamisen(frequency_hz, velocity, frames, sample_rate),
            Self::Koto => gm_108_koto(frequency_hz, velocity, frames, sample_rate),
            Self::Kalimba => gm_109_kalimba(frequency_hz, velocity, frames, sample_rate),
            Self::Bagpipe => gm_110_bagpipe(frequency_hz, velocity, frames, sample_rate),
            Self::Fiddle => gm_111_fiddle(frequency_hz, velocity, frames, sample_rate),
            Self::Shanai => gm_112_shanai(frequency_hz, velocity, frames, sample_rate),
            Self::TinkleBell => gm_113_tinkle_bell(frequency_hz, velocity, frames, sample_rate),
            Self::Agogo => gm_114_agogo(frequency_hz, velocity, frames, sample_rate),
            Self::SteelDrums => gm_115_steel_drums(frequency_hz, velocity, frames, sample_rate),
            Self::Woodblock => gm_116_woodblock(frequency_hz, velocity, frames, sample_rate),
            Self::TaikoDrum => gm_117_taiko_drum(frequency_hz, velocity, frames, sample_rate),
            Self::MelodicTom => gm_118_melodic_tom(frequency_hz, velocity, frames, sample_rate),
            Self::SynthDrum => gm_119_synth_drum(frequency_hz, velocity, frames, sample_rate),
            Self::ReverseCymbal => {
                gm_120_reverse_cymbal(frequency_hz, velocity, frames, sample_rate)
            }
            Self::GuitarFretNoise => {
                gm_121_guitar_fret_noise(frequency_hz, velocity, frames, sample_rate)
            }
            Self::BreathNoise => gm_122_breath_noise(frequency_hz, velocity, frames, sample_rate),
            Self::Seashore => gm_123_seashore(frequency_hz, velocity, frames, sample_rate),
            Self::BirdTweet => gm_124_bird_tweet(frequency_hz, velocity, frames, sample_rate),
            Self::TelephoneRing => {
                gm_125_telephone_ring(frequency_hz, velocity, frames, sample_rate)
            }
            Self::Helicopter => gm_126_helicopter(frequency_hz, velocity, frames, sample_rate),
            Self::Applause => gm_127_applause(frequency_hz, velocity, frames, sample_rate),
            Self::Gunshot => gm_128_gunshot(frequency_hz, velocity, frames, sample_rate),
        }
    }
}

/// Enumerates every built-in General MIDI Level 1 Drum Kit (Channel 10)
/// percussion preset currently implemented.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum GmPercussionId {
    /// GM Drum Note 35: Acoustic Bass Drum.
    AcousticBassDrum,
    /// GM Drum Note 36: Bass Drum 1.
    BassDrum1,
    /// GM Drum Note 37: Side Stick.
    SideStick,
    /// GM Drum Note 38: Acoustic Snare.
    AcousticSnare,
    /// GM Drum Note 39: Hand Clap.
    HandClap,
    /// GM Drum Note 40: Electric Snare.
    ElectricSnare,
    /// GM Drum Note 41: Low Floor Tom.
    LowFloorTom,
    /// GM Drum Note 42: Closed Hi-Hat.
    ClosedHiHat,
    /// GM Drum Note 43: High Floor Tom.
    HighFloorTom,
    /// GM Drum Note 44: Pedal Hi-Hat.
    PedalHiHat,
    /// GM Drum Note 45: Low Tom.
    LowTom,
    /// GM Drum Note 46: Open Hi-Hat.
    OpenHiHat,
    /// GM Drum Note 47: Low-Mid Tom.
    LowMidTom,
    /// GM Drum Note 48: Hi-Mid Tom.
    HiMidTom,
    /// GM Drum Note 49: Crash Cymbal 1.
    CrashCymbal1,
    /// GM Drum Note 50: High Tom.
    HighTom,
    /// GM Drum Note 51: Ride Cymbal 1.
    RideCymbal1,
    /// GM Drum Note 52: Chinese Cymbal.
    ChineseCymbal,
    /// GM Drum Note 53: Ride Bell.
    RideBell,
    /// GM Drum Note 54: Tambourine.
    Tambourine,
    /// GM Drum Note 55: Splash Cymbal.
    SplashCymbal,
    /// GM Drum Note 56: Cowbell.
    Cowbell,
    /// GM Drum Note 57: Crash Cymbal 2.
    CrashCymbal2,
    /// GM Drum Note 58: Vibraslap.
    Vibraslap,
    /// GM Drum Note 59: Ride Cymbal 2.
    RideCymbal2,
    /// GM Drum Note 60: Hi Bongo.
    HiBongo,
    /// GM Drum Note 61: Low Bongo.
    LowBongo,
    /// GM Drum Note 62: Mute Hi Conga.
    MuteHiConga,
    /// GM Drum Note 63: Open Hi Conga.
    OpenHiConga,
    /// GM Drum Note 64: Low Conga.
    LowConga,
    /// GM Drum Note 65: High Timbale.
    HighTimbale,
    /// GM Drum Note 66: Low Timbale.
    LowTimbale,
    /// GM Drum Note 67: High Agogo.
    HighAgogo,
    /// GM Drum Note 68: Low Agogo.
    LowAgogo,
    /// GM Drum Note 69: Cabasa.
    Cabasa,
    /// GM Drum Note 70: Maracas.
    Maracas,
    /// GM Drum Note 71: Short Whistle.
    ShortWhistle,
    /// GM Drum Note 72: Long Whistle.
    LongWhistle,
    /// GM Drum Note 73: Short Guiro.
    ShortGuiro,
    /// GM Drum Note 74: Long Guiro.
    LongGuiro,
    /// GM Drum Note 75: Claves.
    Claves,
    /// GM Drum Note 76: Hi Wood Block.
    HiWoodBlock,
    /// GM Drum Note 77: Low Wood Block.
    LowWoodBlock,
    /// GM Drum Note 78: Mute Cuica.
    MuteCuica,
    /// GM Drum Note 79: Open Cuica.
    OpenCuica,
    /// GM Drum Note 80: Mute Triangle.
    MuteTriangle,
    /// GM Drum Note 81: Open Triangle.
    OpenTriangle,
}

/// Complete catalog of all 47 General MIDI Level 1 Drum Kit percussion presets (`35..=81`).
pub const ALL_GM_PERCUSSION_PRESETS: [GmPercussionId; 47] = [
    GmPercussionId::AcousticBassDrum,
    GmPercussionId::BassDrum1,
    GmPercussionId::SideStick,
    GmPercussionId::AcousticSnare,
    GmPercussionId::HandClap,
    GmPercussionId::ElectricSnare,
    GmPercussionId::LowFloorTom,
    GmPercussionId::ClosedHiHat,
    GmPercussionId::HighFloorTom,
    GmPercussionId::PedalHiHat,
    GmPercussionId::LowTom,
    GmPercussionId::OpenHiHat,
    GmPercussionId::LowMidTom,
    GmPercussionId::HiMidTom,
    GmPercussionId::CrashCymbal1,
    GmPercussionId::HighTom,
    GmPercussionId::RideCymbal1,
    GmPercussionId::ChineseCymbal,
    GmPercussionId::RideBell,
    GmPercussionId::Tambourine,
    GmPercussionId::SplashCymbal,
    GmPercussionId::Cowbell,
    GmPercussionId::CrashCymbal2,
    GmPercussionId::Vibraslap,
    GmPercussionId::RideCymbal2,
    GmPercussionId::HiBongo,
    GmPercussionId::LowBongo,
    GmPercussionId::MuteHiConga,
    GmPercussionId::OpenHiConga,
    GmPercussionId::LowConga,
    GmPercussionId::HighTimbale,
    GmPercussionId::LowTimbale,
    GmPercussionId::HighAgogo,
    GmPercussionId::LowAgogo,
    GmPercussionId::Cabasa,
    GmPercussionId::Maracas,
    GmPercussionId::ShortWhistle,
    GmPercussionId::LongWhistle,
    GmPercussionId::ShortGuiro,
    GmPercussionId::LongGuiro,
    GmPercussionId::Claves,
    GmPercussionId::HiWoodBlock,
    GmPercussionId::LowWoodBlock,
    GmPercussionId::MuteCuica,
    GmPercussionId::OpenCuica,
    GmPercussionId::MuteTriangle,
    GmPercussionId::OpenTriangle,
];

impl GmPercussionId {
    /// Converts a MIDI Channel 10 note number (`35..=81`) to its [`GmPercussionId`].
    pub const fn from_note_number(note: u8) -> Option<Self> {
        match note {
            35 => Some(Self::AcousticBassDrum),
            36 => Some(Self::BassDrum1),
            37 => Some(Self::SideStick),
            38 => Some(Self::AcousticSnare),
            39 => Some(Self::HandClap),
            40 => Some(Self::ElectricSnare),
            41 => Some(Self::LowFloorTom),
            42 => Some(Self::ClosedHiHat),
            43 => Some(Self::HighFloorTom),
            44 => Some(Self::PedalHiHat),
            45 => Some(Self::LowTom),
            46 => Some(Self::OpenHiHat),
            47 => Some(Self::LowMidTom),
            48 => Some(Self::HiMidTom),
            49 => Some(Self::CrashCymbal1),
            50 => Some(Self::HighTom),
            51 => Some(Self::RideCymbal1),
            52 => Some(Self::ChineseCymbal),
            53 => Some(Self::RideBell),
            54 => Some(Self::Tambourine),
            55 => Some(Self::SplashCymbal),
            56 => Some(Self::Cowbell),
            57 => Some(Self::CrashCymbal2),
            58 => Some(Self::Vibraslap),
            59 => Some(Self::RideCymbal2),
            60 => Some(Self::HiBongo),
            61 => Some(Self::LowBongo),
            62 => Some(Self::MuteHiConga),
            63 => Some(Self::OpenHiConga),
            64 => Some(Self::LowConga),
            65 => Some(Self::HighTimbale),
            66 => Some(Self::LowTimbale),
            67 => Some(Self::HighAgogo),
            68 => Some(Self::LowAgogo),
            69 => Some(Self::Cabasa),
            70 => Some(Self::Maracas),
            71 => Some(Self::ShortWhistle),
            72 => Some(Self::LongWhistle),
            73 => Some(Self::ShortGuiro),
            74 => Some(Self::LongGuiro),
            75 => Some(Self::Claves),
            76 => Some(Self::HiWoodBlock),
            77 => Some(Self::LowWoodBlock),
            78 => Some(Self::MuteCuica),
            79 => Some(Self::OpenCuica),
            80 => Some(Self::MuteTriangle),
            81 => Some(Self::OpenTriangle),
            _ => None,
        }
    }

    /// Standard MIDI Channel 10 note number (`35..=81`).
    pub const fn note_number(self) -> u8 {
        match self {
            Self::AcousticBassDrum => 35,
            Self::BassDrum1 => 36,
            Self::SideStick => 37,
            Self::AcousticSnare => 38,
            Self::HandClap => 39,
            Self::ElectricSnare => 40,
            Self::LowFloorTom => 41,
            Self::ClosedHiHat => 42,
            Self::HighFloorTom => 43,
            Self::PedalHiHat => 44,
            Self::LowTom => 45,
            Self::OpenHiHat => 46,
            Self::LowMidTom => 47,
            Self::HiMidTom => 48,
            Self::CrashCymbal1 => 49,
            Self::HighTom => 50,
            Self::RideCymbal1 => 51,
            Self::ChineseCymbal => 52,
            Self::RideBell => 53,
            Self::Tambourine => 54,
            Self::SplashCymbal => 55,
            Self::Cowbell => 56,
            Self::CrashCymbal2 => 57,
            Self::Vibraslap => 58,
            Self::RideCymbal2 => 59,
            Self::HiBongo => 60,
            Self::LowBongo => 61,
            Self::MuteHiConga => 62,
            Self::OpenHiConga => 63,
            Self::LowConga => 64,
            Self::HighTimbale => 65,
            Self::LowTimbale => 66,
            Self::HighAgogo => 67,
            Self::LowAgogo => 68,
            Self::Cabasa => 69,
            Self::Maracas => 70,
            Self::ShortWhistle => 71,
            Self::LongWhistle => 72,
            Self::ShortGuiro => 73,
            Self::LongGuiro => 74,
            Self::Claves => 75,
            Self::HiWoodBlock => 76,
            Self::LowWoodBlock => 77,
            Self::MuteCuica => 78,
            Self::OpenCuica => 79,
            Self::MuteTriangle => 80,
            Self::OpenTriangle => 81,
        }
    }

    /// Stable snake_case identifier matching the corresponding function in [`self`].
    pub const fn name(self) -> &'static str {
        match self {
            Self::AcousticBassDrum => "gm_perc_035_acoustic_bass_drum",
            Self::BassDrum1 => "gm_perc_036_bass_drum_1",
            Self::SideStick => "gm_perc_037_side_stick",
            Self::AcousticSnare => "gm_perc_038_acoustic_snare",
            Self::HandClap => "gm_perc_039_hand_clap",
            Self::ElectricSnare => "gm_perc_040_electric_snare",
            Self::LowFloorTom => "gm_perc_041_low_floor_tom",
            Self::ClosedHiHat => "gm_perc_042_closed_hi_hat",
            Self::HighFloorTom => "gm_perc_043_high_floor_tom",
            Self::PedalHiHat => "gm_perc_044_pedal_hi_hat",
            Self::LowTom => "gm_perc_045_low_tom",
            Self::OpenHiHat => "gm_perc_046_open_hi_hat",
            Self::LowMidTom => "gm_perc_047_low_mid_tom",
            Self::HiMidTom => "gm_perc_048_hi_mid_tom",
            Self::CrashCymbal1 => "gm_perc_049_crash_cymbal_1",
            Self::HighTom => "gm_perc_050_high_tom",
            Self::RideCymbal1 => "gm_perc_051_ride_cymbal_1",
            Self::ChineseCymbal => "gm_perc_052_chinese_cymbal",
            Self::RideBell => "gm_perc_053_ride_bell",
            Self::Tambourine => "gm_perc_054_tambourine",
            Self::SplashCymbal => "gm_perc_055_splash_cymbal",
            Self::Cowbell => "gm_perc_056_cowbell",
            Self::CrashCymbal2 => "gm_perc_057_crash_cymbal_2",
            Self::Vibraslap => "gm_perc_058_vibraslap",
            Self::RideCymbal2 => "gm_perc_059_ride_cymbal_2",
            Self::HiBongo => "gm_perc_060_hi_bongo",
            Self::LowBongo => "gm_perc_061_low_bongo",
            Self::MuteHiConga => "gm_perc_062_mute_hi_conga",
            Self::OpenHiConga => "gm_perc_063_open_hi_conga",
            Self::LowConga => "gm_perc_064_low_conga",
            Self::HighTimbale => "gm_perc_065_high_timbale",
            Self::LowTimbale => "gm_perc_066_low_timbale",
            Self::HighAgogo => "gm_perc_067_high_agogo",
            Self::LowAgogo => "gm_perc_068_low_agogo",
            Self::Cabasa => "gm_perc_069_cabasa",
            Self::Maracas => "gm_perc_070_maracas",
            Self::ShortWhistle => "gm_perc_071_short_whistle",
            Self::LongWhistle => "gm_perc_072_long_whistle",
            Self::ShortGuiro => "gm_perc_073_short_guiro",
            Self::LongGuiro => "gm_perc_074_long_guiro",
            Self::Claves => "gm_perc_075_claves",
            Self::HiWoodBlock => "gm_perc_076_hi_wood_block",
            Self::LowWoodBlock => "gm_perc_077_low_wood_block",
            Self::MuteCuica => "gm_perc_078_mute_cuica",
            Self::OpenCuica => "gm_perc_079_open_cuica",
            Self::MuteTriangle => "gm_perc_080_mute_triangle",
            Self::OpenTriangle => "gm_perc_081_open_triangle",
        }
    }

    /// Renders this GM percussion preset into a mono [`AudioBuffer`].
    pub fn render(
        self,
        velocity: f64,
        frames: FrameCount,
        sample_rate: SampleRate,
    ) -> Result<AudioBuffer, GmPresetError> {
        gm_percussion_note(self.note_number(), velocity, frames, sample_rate)
    }
}

pub(super) fn validate_note(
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

pub(super) fn silence_if_empty_or_zero(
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

pub(super) fn sample_from_f64(value: f64) -> Result<Sample, GmPresetError> {
    Sample::from_f64(value).ok_or(GmPresetError::DspFailure)
}

pub(super) fn mix_mono(layers: &[(AudioBuffer, f64)]) -> Result<AudioBuffer, GmPresetError> {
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

pub(super) fn buffer_to_control(buffer: &AudioBuffer) -> Result<ControlSignal, GmPresetError> {
    let channel = buffer.channel(0).ok_or(GmPresetError::Allocation)?;
    let values: Vec<f64> = channel.iter().map(|s| s.to_f64()).collect();
    ControlSignal::samples(FramePosition::new(0), values).map_err(|_| GmPresetError::DspFailure)
}

pub(super) fn exp_attack_decay_envelope(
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

pub(super) fn linear_attack_envelope(
    frames: FrameCount,
    sample_rate: SampleRate,
    attack_seconds: f64,
) -> Result<ControlSignal, GmPresetError> {
    let len = usize::try_from(frames.get()).map_err(|_| GmPresetError::Allocation)?;
    let rate = sample_rate.get() as f64;
    let attack_frames = (attack_seconds * rate).max(1.0);
    let mut values = Vec::with_capacity(len);
    for n in 0..len {
        values.push((n as f64 / attack_frames).min(1.0));
    }
    ControlSignal::samples(FramePosition::new(0), values).map_err(|_| GmPresetError::DspFailure)
}

/// Builds a click-free Attack-Sustain-Release envelope for sustained timbres.
///
/// Starts at `0.0` (when `attack_seconds > 0`), rises with power curve
/// `u^attack_curve` to `1.0`, holds `1.0`, and fades linearly to `0.0` at the
/// final frame over `release_seconds`. On very short buffers where
/// `attack + release > frames`, the two fades are scaled proportionally so the
/// envelope still starts and ends cleanly at zero.
pub(super) fn attack_sustain_release_envelope(
    frames: FrameCount,
    sample_rate: SampleRate,
    attack_seconds: f64,
    attack_curve: f64,
    release_seconds: f64,
) -> Result<ControlSignal, GmPresetError> {
    let len = usize::try_from(frames.get()).map_err(|_| GmPresetError::Allocation)?;
    let rate = sample_rate.get() as f64;
    let mut attack_frames = if attack_seconds > 0.0 {
        (attack_seconds * rate).round().max(1.0) as usize
    } else {
        0
    };
    let mut release_frames = if release_seconds > 0.0 {
        (release_seconds * rate).round().max(1.0) as usize
    } else {
        0
    };

    if attack_frames + release_frames > len && len > 0 {
        let total = attack_frames + release_frames;
        attack_frames = (len * attack_frames) / total;
        release_frames = len - attack_frames;
    }

    let release_start = len.saturating_sub(release_frames);
    let mut values = Vec::with_capacity(len);
    for n in 0..len {
        let mut gain = 1.0_f64;
        if attack_frames > 0 && n < attack_frames {
            gain *= (n as f64 / attack_frames as f64).powf(attack_curve);
        }
        if release_frames > 0 && n >= release_start {
            let remaining = (len - 1 - n) as f64;
            gain *= remaining / release_frames as f64;
        }
        values.push(gain);
    }
    ControlSignal::samples(FramePosition::new(0), values).map_err(|_| GmPresetError::DspFailure)
}

/// Generates an area-normalized Gaussian mallet impulse (`sum_n x[n] ≈ velocity`)
/// so exciting a [`resonator_bank`] yields sample-rate-independent headroom while
/// modeling physical mallet hardness through `sigma_seconds`.
pub(super) fn mallet_impulse(
    velocity: f64,
    sigma_seconds: f64,
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    let rate = sample_rate.get() as f64;
    let duration_seconds = frames.get() as f64 / rate;
    // Place pulse center at 3 * sigma so the symmetric attack ramps cleanly from zero.
    let center_seconds = (3.0 * sigma_seconds).min(0.25 * duration_seconds);
    let discrete_area = (core::f64::consts::TAU.sqrt() * sigma_seconds * rate).max(1.0);
    impulse_atom(ImpulseAtomSpec {
        center_seconds,
        sigma_seconds,
        amplitude: sample_from_f64(velocity / discrete_area)?,
        frames,
        sample_rate,
    })
    .map_err(|_| GmPresetError::DspFailure)
}

/// Excites a modal bar / bell [`resonator_bank`] with a mallet [`mallet_impulse`].
///
/// Each tuple in `mode_specs` is `(frequency_ratio, damping_rate_per_second, amplitude)`.
/// Modes at or above Nyquist (`sample_rate / 2`) are omitted cleanly so high pitches
/// never fail validation.
pub(super) fn modal_bar_strike(
    frequency_hz: f64,
    velocity: f64,
    sigma_seconds: f64,
    mode_specs: &[(f64, f64, f64)],
    frames: FrameCount,
    sample_rate: SampleRate,
) -> Result<AudioBuffer, GmPresetError> {
    let nyquist = sample_rate.get() as f64 / 2.0;
    let modes: Vec<ResonatorMode> = mode_specs
        .iter()
        .filter_map(|&(ratio, damping_rate_per_second, amplitude)| {
            let mode_hz = ratio * frequency_hz;
            if mode_hz.is_finite() && mode_hz > 0.0 && mode_hz < nyquist {
                Some(ResonatorMode {
                    frequency_hz: mode_hz,
                    damping_rate_per_second,
                    amplitude,
                })
            } else {
                None
            }
        })
        .collect();

    if modes.is_empty() {
        return Err(GmPresetError::InvalidFrequency);
    }

    let mallet = mallet_impulse(velocity, sigma_seconds, frames, sample_rate)?;
    resonator_bank(&mallet, &ResonatorBankSpec { modes, sample_rate })
        .map_err(|_| GmPresetError::DspFailure)
}

#[cfg(test)]
pub(super) mod test_helpers {
    use crate::analysis::{AnalysisWindow, spectrum};
    use functone_core::{AudioBuffer, FramePosition, PositionedAudio, SampleRate};

    pub(crate) fn sample_rate() -> SampleRate {
        SampleRate::new(48_000).unwrap()
    }

    pub(crate) fn rms(buffer: &AudioBuffer) -> f64 {
        rms_slice(buffer.channel(0).unwrap())
    }

    pub(crate) fn rms_slice(samples: &[functone_core::Sample]) -> f64 {
        if samples.is_empty() {
            return 0.0;
        }
        let sum_sq: f64 = samples
            .iter()
            .map(|s| {
                let v = s.to_f64();
                v * v
            })
            .sum();
        (sum_sq / samples.len() as f64).sqrt()
    }

    pub(crate) fn peak(buffer: &AudioBuffer) -> f64 {
        buffer
            .channel(0)
            .unwrap()
            .iter()
            .map(|s| s.to_f64().abs())
            .fold(0.0_f64, f64::max)
    }

    pub(crate) fn spectral_centroid_hz(
        buffer: &AudioBuffer,
        rate: SampleRate,
        fft_size: usize,
    ) -> f64 {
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
}

#[cfg(test)]
mod tests {
    use super::test_helpers::{peak, rms, sample_rate};
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn only_synth_bass_1_advertises_pitch_curve_support_and_fixed_control_matches() {
        let capable = ALL_GM_PRESETS
            .iter()
            .copied()
            .filter(|preset| preset.supports_pitch_curve())
            .collect::<Vec<_>>();
        assert_eq!(capable, vec![GmPresetId::SynthBass1]);
        assert_eq!(GmPresetId::SynthBass1.program_number(), 39);

        let rate = sample_rate();
        let frames = FrameCount::new(4_800);
        let frequency = ControlSignal::constant(110.0).unwrap();
        let fixed = GmPresetId::SynthBass1
            .render(110.0, 0.72, frames, rate)
            .unwrap();
        let controlled = GmPresetId::SynthBass1
            .render_with_frequency_control(&frequency, 0.72, frames, rate)
            .unwrap();
        assert_eq!(controlled, fixed);
        assert_eq!(
            GmPresetId::ElectricPiano1
                .render_with_frequency_control(&frequency, 0.72, frames, rate)
                .unwrap_err(),
            GmPresetError::UnsupportedFrequencyControl
        );
    }

    #[test]
    fn synth_bass_1_variable_frequency_control_is_deterministic_and_changes_pcm() {
        let rate = sample_rate();
        let frames = FrameCount::new(4_800);
        let control = ControlSignal::samples(
            FramePosition::new(0),
            (0..4_800)
                .map(|frame| 82.0 + f64::from(frame) * (110.0 / 4_799.0))
                .collect(),
        )
        .unwrap();
        let first = GmPresetId::SynthBass1
            .render_with_frequency_control(&control, 0.72, frames, rate)
            .unwrap();
        let second = GmPresetId::SynthBass1
            .render_with_frequency_control(&control, 0.72, frames, rate)
            .unwrap();
        let fixed = GmPresetId::SynthBass1
            .render(82.0, 0.72, frames, rate)
            .unwrap();
        assert_eq!(first, second);
        assert_ne!(first, fixed);
    }

    #[test]
    fn synth_bass_1_pitch_curve_fixes_partial_set_from_maximum_frequency() {
        let rate = sample_rate();
        let frames = FrameCount::new(256);
        let control = ControlSignal::curve(
            crate::Envelope::new(vec![
                crate::ControlPoint {
                    position: FramePosition::new(0),
                    value: 1_000.0,
                    interpolation: crate::Interpolation::Linear,
                },
                crate::ControlPoint {
                    position: FramePosition::new(255),
                    value: 1_500.0,
                    interpolation: crate::Interpolation::Linear,
                },
            ])
            .unwrap(),
        );
        let velocity = 0.72;
        let actual = GmPresetId::SynthBass1
            .render_with_frequency_control(&control, velocity, frames, rate)
            .unwrap();

        // 16 * 1,500 Hz is exactly Nyquist at 48 kHz and must be omitted for
        // the entire Voice, including its earlier lower-frequency frames.
        let raw = crate::controlled_harmonic_stack(
            &control,
            crate::ControlledHarmonicStackSpec {
                partials: 15,
                rolloff: 1.0,
                decay_rate_per_second: 1.1,
                amplitude: crate::Sample::from_f64(0.42 * velocity).unwrap(),
                phase_cycles: 0.0,
                frames,
                sample_rate: rate,
            },
        )
        .unwrap();
        let envelope = attack_sustain_release_envelope(frames, rate, 0.003, 1.0, 0.012).unwrap();
        let shaped = crate::control_gain(&raw, FramePosition::new(0), &envelope).unwrap();
        let expected = crate::waveshaper(
            &shaped,
            crate::WaveshaperSpec {
                kind: crate::WaveshaperKind::Tanh,
                drive: 2.0,
                mix: 0.55,
            },
        )
        .unwrap();
        assert_eq!(actual, expected);
    }

    #[test]
    fn gm_model_version_one_is_legacy_and_version_two_is_explicit() {
        let rate = sample_rate();
        let frames = FrameCount::new(12_000);
        for preset in ALL_GM_PRESETS
            .iter()
            .copied()
            .filter(|preset| (25..=32).contains(&preset.program_number()))
        {
            let legacy = preset
                .render(329.627_556_912_869_9, 0.6, frames, rate)
                .unwrap();
            assert_eq!(
                legacy,
                preset
                    .render_with_model_version(1, 329.627_556_912_869_9, 0.6, frames, rate)
                    .unwrap(),
                "{} version 1 must preserve its legacy PCM",
                preset.name()
            );
        }
        for preset in [
            GmPresetId::AcousticGuitarNylon,
            GmPresetId::AcousticGuitarSteel,
            GmPresetId::ElectricGuitarJazz,
            GmPresetId::ElectricGuitarClean,
            GmPresetId::ElectricGuitarMuted,
            GmPresetId::AcousticBass,
            GmPresetId::ElectricBassFinger,
            GmPresetId::ElectricBassPick,
        ] {
            let legacy = preset
                .render(329.627_556_912_869_9, 0.6, frames, rate)
                .unwrap();
            let version_one = preset
                .render_with_model_version(1, 329.627_556_912_869_9, 0.6, frames, rate)
                .unwrap();
            let first_v2 = preset
                .render_with_model_version(2, 329.627_556_912_869_9, 0.6, frames, rate)
                .unwrap();
            let second_v2 = preset
                .render_with_model_version(2, 329.627_556_912_869_9, 0.6, frames, rate)
                .unwrap();
            assert_eq!(legacy, version_one);
            assert_eq!(first_v2, second_v2);
            assert_ne!(legacy, first_v2);
        }
        assert_eq!(
            GmPresetId::ElectricPiano1.render_with_model_version(2, 440.0, 0.6, frames, rate,),
            Err(GmPresetError::UnsupportedModelVersion)
        );
        assert_eq!(
            GmPresetId::FretlessBass.render_with_model_version(2, 110.0, 0.6, frames, rate,),
            Err(GmPresetError::UnsupportedModelVersion)
        );
        assert_eq!(
            GmPresetId::ElectricGuitarJazz.render_with_model_version(3, 440.0, 0.6, frames, rate,),
            Err(GmPresetError::UnsupportedModelVersion)
        );
    }

    #[test]
    fn all_gm_presets_render_non_silent_finite_audio_and_validate_inputs() {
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

            // Exercise every direct named public function alongside GmPresetId::render.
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
                GmPresetId::Celesta => gm_009_celesta(pitch_hz, 0.8, frames, rate).unwrap(),
                GmPresetId::Glockenspiel => {
                    gm_010_glockenspiel(pitch_hz, 0.8, frames, rate).unwrap()
                }
                GmPresetId::MusicBox => gm_011_music_box(pitch_hz, 0.8, frames, rate).unwrap(),
                GmPresetId::Vibraphone => gm_012_vibraphone(pitch_hz, 0.8, frames, rate).unwrap(),
                GmPresetId::Marimba => gm_013_marimba(pitch_hz, 0.8, frames, rate).unwrap(),
                GmPresetId::Xylophone => gm_014_xylophone(pitch_hz, 0.8, frames, rate).unwrap(),
                GmPresetId::TubularBells => {
                    gm_015_tubular_bells(pitch_hz, 0.8, frames, rate).unwrap()
                }
                GmPresetId::Dulcimer => gm_016_dulcimer(pitch_hz, 0.8, frames, rate).unwrap(),
                GmPresetId::DrawbarOrgan => {
                    gm_017_drawbar_organ(pitch_hz, 0.8, frames, rate).unwrap()
                }
                GmPresetId::PercussiveOrgan => {
                    gm_018_percussive_organ(pitch_hz, 0.8, frames, rate).unwrap()
                }
                GmPresetId::RockOrgan => gm_019_rock_organ(pitch_hz, 0.8, frames, rate).unwrap(),
                GmPresetId::ChurchOrgan => {
                    gm_020_church_organ(pitch_hz, 0.8, frames, rate).unwrap()
                }
                GmPresetId::ReedOrgan => gm_021_reed_organ(pitch_hz, 0.8, frames, rate).unwrap(),
                GmPresetId::Accordion => gm_022_accordion(pitch_hz, 0.8, frames, rate).unwrap(),
                GmPresetId::Harmonica => gm_023_harmonica(pitch_hz, 0.8, frames, rate).unwrap(),
                GmPresetId::TangoAccordion => {
                    gm_024_tango_accordion(pitch_hz, 0.8, frames, rate).unwrap()
                }
                GmPresetId::AcousticGuitarNylon => {
                    gm_025_acoustic_guitar_nylon(pitch_hz, 0.8, frames, rate).unwrap()
                }
                GmPresetId::AcousticGuitarSteel => {
                    gm_026_acoustic_guitar_steel(pitch_hz, 0.8, frames, rate).unwrap()
                }
                GmPresetId::ElectricGuitarJazz => {
                    gm_027_electric_guitar_jazz(pitch_hz, 0.8, frames, rate).unwrap()
                }
                GmPresetId::ElectricGuitarClean => {
                    gm_028_electric_guitar_clean(pitch_hz, 0.8, frames, rate).unwrap()
                }
                GmPresetId::ElectricGuitarMuted => {
                    gm_029_electric_guitar_muted(pitch_hz, 0.8, frames, rate).unwrap()
                }
                GmPresetId::OverdrivenGuitar => {
                    gm_030_overdriven_guitar(pitch_hz, 0.8, frames, rate).unwrap()
                }
                GmPresetId::DistortionGuitar => {
                    gm_031_distortion_guitar(pitch_hz, 0.8, frames, rate).unwrap()
                }
                GmPresetId::GuitarHarmonics => {
                    gm_032_guitar_harmonics(pitch_hz, 0.8, frames, rate).unwrap()
                }
                GmPresetId::AcousticBass => {
                    gm_033_acoustic_bass(pitch_hz, 0.8, frames, rate).unwrap()
                }
                GmPresetId::ElectricBassFinger => {
                    gm_034_electric_bass_finger(pitch_hz, 0.8, frames, rate).unwrap()
                }
                GmPresetId::ElectricBassPick => {
                    gm_035_electric_bass_pick(pitch_hz, 0.8, frames, rate).unwrap()
                }
                GmPresetId::FretlessBass => {
                    gm_036_fretless_bass(pitch_hz, 0.8, frames, rate).unwrap()
                }
                GmPresetId::SlapBass1 => gm_037_slap_bass_1(pitch_hz, 0.8, frames, rate).unwrap(),
                GmPresetId::SlapBass2 => gm_038_slap_bass_2(pitch_hz, 0.8, frames, rate).unwrap(),
                GmPresetId::SynthBass1 => gm_039_synth_bass_1(pitch_hz, 0.8, frames, rate).unwrap(),
                GmPresetId::SynthBass2 => gm_040_synth_bass_2(pitch_hz, 0.8, frames, rate).unwrap(),
                GmPresetId::Violin => gm_041_violin(pitch_hz, 0.8, frames, rate).unwrap(),
                GmPresetId::Viola => gm_042_viola(pitch_hz, 0.8, frames, rate).unwrap(),
                GmPresetId::Cello => gm_043_cello(pitch_hz, 0.8, frames, rate).unwrap(),
                GmPresetId::Contrabass => gm_044_contrabass(pitch_hz, 0.8, frames, rate).unwrap(),
                GmPresetId::TremoloStrings => {
                    gm_045_tremolo_strings(pitch_hz, 0.8, frames, rate).unwrap()
                }
                GmPresetId::PizzicatoStrings => {
                    gm_046_pizzicato_strings(pitch_hz, 0.8, frames, rate).unwrap()
                }
                GmPresetId::OrchestralHarp => {
                    gm_047_orchestral_harp(pitch_hz, 0.8, frames, rate).unwrap()
                }
                GmPresetId::Timpani => gm_048_timpani(pitch_hz, 0.8, frames, rate).unwrap(),
                GmPresetId::StringEnsemble1 => {
                    gm_049_string_ensemble_1(pitch_hz, 0.8, frames, rate).unwrap()
                }
                GmPresetId::StringEnsemble2 => {
                    gm_050_string_ensemble_2(pitch_hz, 0.8, frames, rate).unwrap()
                }
                GmPresetId::SynthStrings1 => {
                    gm_051_synth_strings_1(pitch_hz, 0.8, frames, rate).unwrap()
                }
                GmPresetId::SynthStrings2 => {
                    gm_052_synth_strings_2(pitch_hz, 0.8, frames, rate).unwrap()
                }
                GmPresetId::ChoirAahs => gm_053_choir_aahs(pitch_hz, 0.8, frames, rate).unwrap(),
                GmPresetId::VoiceOohs => gm_054_voice_oohs(pitch_hz, 0.8, frames, rate).unwrap(),
                GmPresetId::SynthVoice => gm_055_synth_voice(pitch_hz, 0.8, frames, rate).unwrap(),
                GmPresetId::OrchestraHit => {
                    gm_056_orchestra_hit(pitch_hz, 0.8, frames, rate).unwrap()
                }
                GmPresetId::Trumpet => gm_057_trumpet(pitch_hz, 0.8, frames, rate).unwrap(),
                GmPresetId::Trombone => gm_058_trombone(pitch_hz, 0.8, frames, rate).unwrap(),
                GmPresetId::Tuba => gm_059_tuba(pitch_hz, 0.8, frames, rate).unwrap(),
                GmPresetId::MutedTrumpet => {
                    gm_060_muted_trumpet(pitch_hz, 0.8, frames, rate).unwrap()
                }
                GmPresetId::FrenchHorn => gm_061_french_horn(pitch_hz, 0.8, frames, rate).unwrap(),
                GmPresetId::BrassSection => {
                    gm_062_brass_section(pitch_hz, 0.8, frames, rate).unwrap()
                }
                GmPresetId::SynthBrass1 => {
                    gm_063_synth_brass_1(pitch_hz, 0.8, frames, rate).unwrap()
                }
                GmPresetId::SynthBrass2 => {
                    gm_064_synth_brass_2(pitch_hz, 0.8, frames, rate).unwrap()
                }
                GmPresetId::SopranoSax => gm_065_soprano_sax(pitch_hz, 0.8, frames, rate).unwrap(),
                GmPresetId::AltoSax => gm_066_alto_sax(pitch_hz, 0.8, frames, rate).unwrap(),
                GmPresetId::TenorSax => gm_067_tenor_sax(pitch_hz, 0.8, frames, rate).unwrap(),
                GmPresetId::BaritoneSax => {
                    gm_068_baritone_sax(pitch_hz, 0.8, frames, rate).unwrap()
                }
                GmPresetId::Oboe => gm_069_oboe(pitch_hz, 0.8, frames, rate).unwrap(),
                GmPresetId::EnglishHorn => {
                    gm_070_english_horn(pitch_hz, 0.8, frames, rate).unwrap()
                }
                GmPresetId::Bassoon => gm_071_bassoon(pitch_hz, 0.8, frames, rate).unwrap(),
                GmPresetId::Clarinet => gm_072_clarinet(pitch_hz, 0.8, frames, rate).unwrap(),
                GmPresetId::Piccolo => gm_073_piccolo(pitch_hz, 0.8, frames, rate).unwrap(),
                GmPresetId::Flute => gm_074_flute(pitch_hz, 0.8, frames, rate).unwrap(),
                GmPresetId::Recorder => gm_075_recorder(pitch_hz, 0.8, frames, rate).unwrap(),
                GmPresetId::PanFlute => gm_076_pan_flute(pitch_hz, 0.8, frames, rate).unwrap(),
                GmPresetId::BlownBottle => {
                    gm_077_blown_bottle(pitch_hz, 0.8, frames, rate).unwrap()
                }
                GmPresetId::Shakuhachi => gm_078_shakuhachi(pitch_hz, 0.8, frames, rate).unwrap(),
                GmPresetId::Whistle => gm_079_whistle(pitch_hz, 0.8, frames, rate).unwrap(),
                GmPresetId::Ocarina => gm_080_ocarina(pitch_hz, 0.8, frames, rate).unwrap(),
                GmPresetId::Lead1Square => {
                    gm_081_lead_1_square(pitch_hz, 0.8, frames, rate).unwrap()
                }
                GmPresetId::Lead2Sawtooth => {
                    gm_082_lead_2_sawtooth(pitch_hz, 0.8, frames, rate).unwrap()
                }
                GmPresetId::Lead3Calliope => {
                    gm_083_lead_3_calliope(pitch_hz, 0.8, frames, rate).unwrap()
                }
                GmPresetId::Lead4Chiff => gm_084_lead_4_chiff(pitch_hz, 0.8, frames, rate).unwrap(),
                GmPresetId::Lead5Charang => {
                    gm_085_lead_5_charang(pitch_hz, 0.8, frames, rate).unwrap()
                }
                GmPresetId::Lead6Voice => gm_086_lead_6_voice(pitch_hz, 0.8, frames, rate).unwrap(),
                GmPresetId::Lead7Fifths => {
                    gm_087_lead_7_fifths(pitch_hz, 0.8, frames, rate).unwrap()
                }
                GmPresetId::Lead8BassLead => {
                    gm_088_lead_8_bass_lead(pitch_hz, 0.8, frames, rate).unwrap()
                }
                GmPresetId::Pad1NewAge => {
                    gm_089_pad_1_new_age(pitch_hz, 0.8, frames, rate).unwrap()
                }
                GmPresetId::Pad2Warm => gm_090_pad_2_warm(pitch_hz, 0.8, frames, rate).unwrap(),
                GmPresetId::Pad3Polysynth => {
                    gm_091_pad_3_polysynth(pitch_hz, 0.8, frames, rate).unwrap()
                }
                GmPresetId::Pad4Choir => gm_092_pad_4_choir(pitch_hz, 0.8, frames, rate).unwrap(),
                GmPresetId::Pad5Bowed => gm_093_pad_5_bowed(pitch_hz, 0.8, frames, rate).unwrap(),
                GmPresetId::Pad6Metallic => {
                    gm_094_pad_6_metallic(pitch_hz, 0.8, frames, rate).unwrap()
                }
                GmPresetId::Pad7Halo => gm_095_pad_7_halo(pitch_hz, 0.8, frames, rate).unwrap(),
                GmPresetId::Pad8Sweep => gm_096_pad_8_sweep(pitch_hz, 0.8, frames, rate).unwrap(),
                GmPresetId::Fx1Rain => gm_097_fx_1_rain(pitch_hz, 0.8, frames, rate).unwrap(),
                GmPresetId::Fx2Soundtrack => {
                    gm_098_fx_2_soundtrack(pitch_hz, 0.8, frames, rate).unwrap()
                }
                GmPresetId::Fx3Crystal => gm_099_fx_3_crystal(pitch_hz, 0.8, frames, rate).unwrap(),
                GmPresetId::Fx4Atmosphere => {
                    gm_100_fx_4_atmosphere(pitch_hz, 0.8, frames, rate).unwrap()
                }
                GmPresetId::Fx5Brightness => {
                    gm_101_fx_5_brightness(pitch_hz, 0.8, frames, rate).unwrap()
                }
                GmPresetId::Fx6Goblins => gm_102_fx_6_goblins(pitch_hz, 0.8, frames, rate).unwrap(),
                GmPresetId::Fx7Echoes => gm_103_fx_7_echoes(pitch_hz, 0.8, frames, rate).unwrap(),
                GmPresetId::Fx8SciFi => gm_104_fx_8_sci_fi(pitch_hz, 0.8, frames, rate).unwrap(),
                GmPresetId::Sitar => gm_105_sitar(pitch_hz, 0.8, frames, rate).unwrap(),
                GmPresetId::Banjo => gm_106_banjo(pitch_hz, 0.8, frames, rate).unwrap(),
                GmPresetId::Shamisen => gm_107_shamisen(pitch_hz, 0.8, frames, rate).unwrap(),
                GmPresetId::Koto => gm_108_koto(pitch_hz, 0.8, frames, rate).unwrap(),
                GmPresetId::Kalimba => gm_109_kalimba(pitch_hz, 0.8, frames, rate).unwrap(),
                GmPresetId::Bagpipe => gm_110_bagpipe(pitch_hz, 0.8, frames, rate).unwrap(),
                GmPresetId::Fiddle => gm_111_fiddle(pitch_hz, 0.8, frames, rate).unwrap(),
                GmPresetId::Shanai => gm_112_shanai(pitch_hz, 0.8, frames, rate).unwrap(),
                GmPresetId::TinkleBell => gm_113_tinkle_bell(pitch_hz, 0.8, frames, rate).unwrap(),
                GmPresetId::Agogo => gm_114_agogo(pitch_hz, 0.8, frames, rate).unwrap(),
                GmPresetId::SteelDrums => gm_115_steel_drums(pitch_hz, 0.8, frames, rate).unwrap(),
                GmPresetId::Woodblock => gm_116_woodblock(pitch_hz, 0.8, frames, rate).unwrap(),
                GmPresetId::TaikoDrum => gm_117_taiko_drum(pitch_hz, 0.8, frames, rate).unwrap(),
                GmPresetId::MelodicTom => gm_118_melodic_tom(pitch_hz, 0.8, frames, rate).unwrap(),
                GmPresetId::SynthDrum => gm_119_synth_drum(pitch_hz, 0.8, frames, rate).unwrap(),
                GmPresetId::ReverseCymbal => {
                    gm_120_reverse_cymbal(pitch_hz, 0.8, frames, rate).unwrap()
                }
                GmPresetId::GuitarFretNoise => {
                    gm_121_guitar_fret_noise(pitch_hz, 0.8, frames, rate).unwrap()
                }
                GmPresetId::BreathNoise => {
                    gm_122_breath_noise(pitch_hz, 0.8, frames, rate).unwrap()
                }
                GmPresetId::Seashore => gm_123_seashore(pitch_hz, 0.8, frames, rate).unwrap(),
                GmPresetId::BirdTweet => gm_124_bird_tweet(pitch_hz, 0.8, frames, rate).unwrap(),
                GmPresetId::TelephoneRing => {
                    gm_125_telephone_ring(pitch_hz, 0.8, frames, rate).unwrap()
                }
                GmPresetId::Helicopter => gm_126_helicopter(pitch_hz, 0.8, frames, rate).unwrap(),
                GmPresetId::Applause => gm_127_applause(pitch_hz, 0.8, frames, rate).unwrap(),
                GmPresetId::Gunshot => gm_128_gunshot(pitch_hz, 0.8, frames, rate).unwrap(),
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
        assert_eq!(tested, 128);
    }

    #[test]
    fn all_gm_presets_scale_amplitude_monotonically_with_velocity() {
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

    #[test]
    fn all_gm_percussion_presets_render_non_silent_finite_audio_and_validate_inputs() {
        let rate = sample_rate();
        let frames = FrameCount::new(12_000); // 250 ms

        let mut seen_notes = BTreeSet::new();
        let mut seen_names = BTreeSet::new();
        let mut tested = 0_usize;

        for &preset in &ALL_GM_PERCUSSION_PRESETS {
            assert!(
                seen_notes.insert(preset.note_number()),
                "duplicate GM percussion note number: {}",
                preset.note_number()
            );
            assert!(
                seen_names.insert(preset.name()),
                "duplicate GM percussion name: {}",
                preset.name()
            );

            let direct = match preset {
                GmPercussionId::AcousticBassDrum => {
                    gm_perc_035_acoustic_bass_drum(0.8, frames, rate).unwrap()
                }
                GmPercussionId::BassDrum1 => gm_perc_036_bass_drum_1(0.8, frames, rate).unwrap(),
                GmPercussionId::SideStick => gm_perc_037_side_stick(0.8, frames, rate).unwrap(),
                GmPercussionId::AcousticSnare => {
                    gm_perc_038_acoustic_snare(0.8, frames, rate).unwrap()
                }
                GmPercussionId::HandClap => gm_perc_039_hand_clap(0.8, frames, rate).unwrap(),
                GmPercussionId::ElectricSnare => {
                    gm_perc_040_electric_snare(0.8, frames, rate).unwrap()
                }
                GmPercussionId::LowFloorTom => {
                    gm_perc_041_low_floor_tom(0.8, frames, rate).unwrap()
                }
                GmPercussionId::ClosedHiHat => {
                    gm_perc_042_closed_hi_hat(0.8, frames, rate).unwrap()
                }
                GmPercussionId::HighFloorTom => {
                    gm_perc_043_high_floor_tom(0.8, frames, rate).unwrap()
                }
                GmPercussionId::PedalHiHat => gm_perc_044_pedal_hi_hat(0.8, frames, rate).unwrap(),
                GmPercussionId::LowTom => gm_perc_045_low_tom(0.8, frames, rate).unwrap(),
                GmPercussionId::OpenHiHat => gm_perc_046_open_hi_hat(0.8, frames, rate).unwrap(),
                GmPercussionId::LowMidTom => gm_perc_047_low_mid_tom(0.8, frames, rate).unwrap(),
                GmPercussionId::HiMidTom => gm_perc_048_hi_mid_tom(0.8, frames, rate).unwrap(),
                GmPercussionId::CrashCymbal1 => {
                    gm_perc_049_crash_cymbal_1(0.8, frames, rate).unwrap()
                }
                GmPercussionId::HighTom => gm_perc_050_high_tom(0.8, frames, rate).unwrap(),
                GmPercussionId::RideCymbal1 => {
                    gm_perc_051_ride_cymbal_1(0.8, frames, rate).unwrap()
                }
                GmPercussionId::ChineseCymbal => {
                    gm_perc_052_chinese_cymbal(0.8, frames, rate).unwrap()
                }
                GmPercussionId::RideBell => gm_perc_053_ride_bell(0.8, frames, rate).unwrap(),
                GmPercussionId::Tambourine => gm_perc_054_tambourine(0.8, frames, rate).unwrap(),
                GmPercussionId::SplashCymbal => {
                    gm_perc_055_splash_cymbal(0.8, frames, rate).unwrap()
                }
                GmPercussionId::Cowbell => gm_perc_056_cowbell(0.8, frames, rate).unwrap(),
                GmPercussionId::CrashCymbal2 => {
                    gm_perc_057_crash_cymbal_2(0.8, frames, rate).unwrap()
                }
                GmPercussionId::Vibraslap => gm_perc_058_vibraslap(0.8, frames, rate).unwrap(),
                GmPercussionId::RideCymbal2 => {
                    gm_perc_059_ride_cymbal_2(0.8, frames, rate).unwrap()
                }
                GmPercussionId::HiBongo => gm_perc_060_hi_bongo(0.8, frames, rate).unwrap(),
                GmPercussionId::LowBongo => gm_perc_061_low_bongo(0.8, frames, rate).unwrap(),
                GmPercussionId::MuteHiConga => {
                    gm_perc_062_mute_hi_conga(0.8, frames, rate).unwrap()
                }
                GmPercussionId::OpenHiConga => {
                    gm_perc_063_open_hi_conga(0.8, frames, rate).unwrap()
                }
                GmPercussionId::LowConga => gm_perc_064_low_conga(0.8, frames, rate).unwrap(),
                GmPercussionId::HighTimbale => gm_perc_065_high_timbale(0.8, frames, rate).unwrap(),
                GmPercussionId::LowTimbale => gm_perc_066_low_timbale(0.8, frames, rate).unwrap(),
                GmPercussionId::HighAgogo => gm_perc_067_high_agogo(0.8, frames, rate).unwrap(),
                GmPercussionId::LowAgogo => gm_perc_068_low_agogo(0.8, frames, rate).unwrap(),
                GmPercussionId::Cabasa => gm_perc_069_cabasa(0.8, frames, rate).unwrap(),
                GmPercussionId::Maracas => gm_perc_070_maracas(0.8, frames, rate).unwrap(),
                GmPercussionId::ShortWhistle => {
                    gm_perc_071_short_whistle(0.8, frames, rate).unwrap()
                }
                GmPercussionId::LongWhistle => gm_perc_072_long_whistle(0.8, frames, rate).unwrap(),
                GmPercussionId::ShortGuiro => gm_perc_073_short_guiro(0.8, frames, rate).unwrap(),
                GmPercussionId::LongGuiro => gm_perc_074_long_guiro(0.8, frames, rate).unwrap(),
                GmPercussionId::Claves => gm_perc_075_claves(0.8, frames, rate).unwrap(),
                GmPercussionId::HiWoodBlock => {
                    gm_perc_076_hi_wood_block(0.8, frames, rate).unwrap()
                }
                GmPercussionId::LowWoodBlock => {
                    gm_perc_077_low_wood_block(0.8, frames, rate).unwrap()
                }
                GmPercussionId::MuteCuica => gm_perc_078_mute_cuica(0.8, frames, rate).unwrap(),
                GmPercussionId::OpenCuica => gm_perc_079_open_cuica(0.8, frames, rate).unwrap(),
                GmPercussionId::MuteTriangle => {
                    gm_perc_080_mute_triangle(0.8, frames, rate).unwrap()
                }
                GmPercussionId::OpenTriangle => {
                    gm_perc_081_open_triangle(0.8, frames, rate).unwrap()
                }
            };

            let via_id = preset.render(0.8, frames, rate).unwrap();
            assert_eq!(direct, via_id, "percussion {}", preset.name());
            assert_eq!(
                GmPercussionId::from_note_number(preset.note_number()),
                Some(preset)
            );
            assert_eq!(direct.channel_count(), 1, "percussion {}", preset.name());
            assert_eq!(direct.frame_count(), 12_000, "percussion {}", preset.name());

            let ch = direct.channel(0).unwrap();
            assert!(
                ch.iter().all(|s| s.to_f64().is_finite()),
                "non-finite sample in {}",
                preset.name()
            );
            assert!(
                ch.iter().any(|&s| s != Sample::SILENCE),
                "percussion {} produced pure silence",
                preset.name()
            );

            let zero_vel = preset.render(0.0, frames, rate).unwrap();
            assert!(
                zero_vel
                    .channel(0)
                    .unwrap()
                    .iter()
                    .all(|&s| s == Sample::SILENCE),
                "velocity 0.0 must be silent for {}",
                preset.name()
            );
            let empty = preset.render(0.8, FrameCount::new(0), rate).unwrap();
            assert_eq!(empty.frame_count(), 0);

            assert_eq!(
                preset.render(-0.1, frames, rate),
                Err(GmPresetError::InvalidVelocity)
            );
            assert_eq!(
                preset.render(1.1, frames, rate),
                Err(GmPresetError::InvalidVelocity)
            );
            assert_eq!(
                preset.render(f64::NAN, frames, rate),
                Err(GmPresetError::InvalidVelocity)
            );

            tested += 1;
        }

        assert_eq!(tested, ALL_GM_PERCUSSION_PRESETS.len());
        assert_eq!(tested, 47);
    }

    #[test]
    fn all_gm_percussion_presets_scale_amplitude_monotonically_with_velocity() {
        let rate = sample_rate();
        let frames = FrameCount::new(9_600); // 200 ms
        let velocities = [0.0, 0.25, 0.5, 0.75, 1.0];

        for &preset in &ALL_GM_PERCUSSION_PRESETS {
            let mut prev_rms = -1.0_f64;
            let mut prev_peak = -1.0_f64;

            for &vel in &velocities {
                let buf = preset.render(vel, frames, rate).unwrap();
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
