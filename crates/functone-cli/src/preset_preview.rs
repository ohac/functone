//! Short, deterministic previews lowered through the Early Project runtime path.

use crate::{project_render, resource_limits::ResourceLimits};
use functone_core::{PcmFormat, inspect_wav};
use functone_dsp::presets::{ALL_EFFECT_PRESETS, ALL_SOURCE_PRESETS, gm::ALL_GM_PRESETS};
use std::path::Path;

const RATE: u32 = 48_000;
const FRAMES: u64 = 12_000;

fn preview_project(operation: &str, preset_value: &str, model_version: Option<u32>) -> String {
    let op_parameters = if operation == "gm_instrument" {
        let version_parameter = model_version.map_or_else(String::new, |version| {
            format!(r#","model_version":{{"kind":"literal","value":{version}}}"#)
        });
        format!(
            r#""program_number":{{"kind":"literal","value":{preset_value}}}{version_parameter},"frequency_hz":{{"kind":"parameter","parameter":"frequency_hz"}},"velocity":{{"kind":"parameter","parameter":"amplitude"}},"frames":{{"kind":"parameter","parameter":"frames"}}"#
        )
    } else {
        format!(
            r#""preset_id":{{"kind":"literal","value":"{preset_value}"}},"frequency_hz":{{"kind":"parameter","parameter":"frequency_hz"}},"frames":{{"kind":"parameter","parameter":"frames"}}"#
        )
    };
    format!(
        r#"{{
      "format_version":1,"settings":{{"sample_rate":{RATE}}},
      "tunings":{{"twelve_tet":{{"kind":"equal_divisions","name":"12-TET A440","reference_hz":440,"reference_degree":"69","period_ratio":{{"kind":"rational","value":"2/1"}},"divisions":12}}}},
      "tempo_maps":{{"tempo":{{"base_bpm":"120/1","changes":[]}}}},
      "sequences":{{"preview":{{"length":"1/2","notes":[{{"id":"preview-note","start":"0/1","duration":"1/2","gate":"9/20","pitch":{{"kind":"degree","value":"60"}},"amplitude":0.6}}],"instances":[]}}}},
      "graphs":{{
        "main":{{"parameters":{{}},"inputs":{{}},"nodes":{{"preview":{{"kind":"sequence_renderer","mode":"per_note","sequence":{{"kind":"literal","value":"preview"}},"tuning":{{"kind":"literal","value":"twelve_tet"}},"tempo_map":{{"kind":"literal","value":"tempo"}},"output_channels":{{"kind":"literal","value":1}},"voice":{{"graph":"voice","output":"audio","arguments":{{"frequency_hz":{{"kind":"note_field","field":"frequency_hz"}},"amplitude":{{"kind":"note_field","field":"amplitude"}},"frames":{{"kind":"note_field","field":"gate_frames"}}}},"inputs":{{}}}}}}}},"outputs":{{"audio":{{"type":{{"kind":"audio"}},"source":{{"kind":"node_output","node":"preview","port":"audio"}}}}}}}},
        "voice":{{"parameters":{{"frequency_hz":{{"type":{{"kind":"f64"}}}},"amplitude":{{"type":{{"kind":"f64"}}}},"frames":{{"type":{{"kind":"frame_count"}}}}}},"inputs":{{}},"nodes":{{"tone":{{"kind":"primitive","op":"{operation}","parameters":{{{op_parameters}}},"inputs":{{}}}}}},"outputs":{{"audio":{{"type":{{"kind":"audio"}},"source":{{"kind":"node_output","node":"tone","port":"audio"}}}}}}}}
      }}
    }}"#
    )
}

fn drum_project(note: u8) -> String {
    format!(
        r#"{{"format_version":1,"settings":{{"sample_rate":{RATE}}},"graphs":{{"main":{{"nodes":{{"hit":{{"kind":"primitive","op":"gm_percussion","parameters":{{"note_number":{{"kind":"literal","value":{note}}},"velocity":{{"kind":"literal","value":0.6}},"frames":{{"kind":"literal","value":"{FRAMES}"}}}}}}}},"outputs":{{"audio":{{"type":{{"kind":"audio"}},"source":{{"kind":"node_output","node":"hit","port":"audio"}}}}}}}}}}}}"#
    )
}

fn effect_project(name: &str) -> String {
    if let Some(tail_frames) = effect_preview_tail_frames(name) {
        // Add preview-specific processing time before delayed/reverb effects.
        // These pads are not automatic tails in the Effect DSP contracts.
        let nodes = format!(
            r#""signal":{{"kind":"primitive","op":"sine","parameters":{{"frequency_hz":{{"kind":"literal","value":440.0}},"amplitude":{{"kind":"literal","value":0.6}},"frames":{{"kind":"literal","value":"{FRAMES}"}}}},"inputs":{{}}}},"tail":{{"kind":"primitive","op":"audio_pad","parameters":{{"tail_frames":{{"kind":"literal","value":"{tail_frames}"}}}},"inputs":{{"audio":{{"kind":"node_output","node":"signal","port":"audio"}}}}}},"effect":{{"kind":"primitive","op":"effect_preset","parameters":{{"preset_id":{{"kind":"literal","value":"{name}"}}}},"inputs":{{"audio":{{"kind":"node_output","node":"tail","port":"audio"}}}}}}"#
        );
        return format!(
            r#"{{"format_version":1,"settings":{{"sample_rate":{RATE}}},"graphs":{{"main":{{"nodes":{{{nodes}}},"outputs":{{"audio":{{"type":{{"kind":"audio"}},"source":{{"kind":"node_output","node":"effect","port":"audio"}}}}}}}}}}}}"#
        );
    }
    let mut nodes = format!(
        r#""signal":{{"kind":"primitive","op":"sine","parameters":{{"frequency_hz":{{"kind":"literal","value":440.0}},"amplitude":{{"kind":"literal","value":0.6}},"frames":{{"kind":"literal","value":"{FRAMES}"}}}},"inputs":{{}}}},"effect":{{"kind":"primitive","op":"effect_preset","parameters":{{"preset_id":{{"kind":"literal","value":"{name}"}}}},"inputs":{{"audio":{{"kind":"node_output","node":"signal","port":"audio"}}}}}}"#
    );
    if name == "vocoder_talking_synth" {
        nodes = format!(
            r#""modulator":{{"kind":"primitive","op":"sine","parameters":{{"frequency_hz":{{"kind":"literal","value":110.0}},"amplitude":{{"kind":"literal","value":0.6}},"frames":{{"kind":"literal","value":"{FRAMES}"}}}},"inputs":{{}}}},"carrier":{{"kind":"primitive","op":"sine","parameters":{{"frequency_hz":{{"kind":"literal","value":440.0}},"amplitude":{{"kind":"literal","value":0.6}},"frames":{{"kind":"literal","value":"{FRAMES}"}}}},"inputs":{{}}}},"effect":{{"kind":"primitive","op":"effect_preset","parameters":{{"preset_id":{{"kind":"literal","value":"{name}"}}}},"inputs":{{"audio":[{{"kind":"node_output","node":"modulator","port":"audio"}},{{"kind":"node_output","node":"carrier","port":"audio"}}]}}}}"#
        );
    }
    format!(
        r#"{{"format_version":1,"settings":{{"sample_rate":{RATE}}},"graphs":{{"main":{{"nodes":{{{nodes}}},"outputs":{{"audio":{{"type":{{"kind":"audio"}},"source":{{"kind":"node_output","node":"effect","port":"audio"}}}}}}}}}}}}"#
    )
}

fn stereo_fdn_decay_seconds(name: &str) -> Option<f64> {
    match name {
        "stereo_fdn_reverb_small_room" => Some(0.7),
        "stereo_fdn_reverb_chamber" => Some(1.3),
        "stereo_fdn_reverb_hall" => Some(2.4),
        "stereo_fdn_reverb_plate_style" => Some(1.8),
        _ => None,
    }
}

fn effect_preview_tail_frames(name: &str) -> Option<u64> {
    if let Some(decay_seconds) = stereo_fdn_decay_seconds(name) {
        return Some((decay_seconds * f64::from(RATE)).ceil() as u64);
    }
    match name {
        "modulated_delay_chorus"
        | "modulated_delay_vibrato"
        | "modulated_delay_flanger"
        | "stereo_chorus_subtle"
        | "stereo_chorus_deep" => Some(RATE as u64 / 2),
        _ => None,
    }
}

fn effect_output_channels(name: &str) -> usize {
    usize::from(
        stereo_fdn_decay_seconds(name).is_some()
            || name.starts_with("stereo_chorus_")
            || name == "auto_pan_slow",
    ) + 1
}

fn default_path(id: &str) -> String {
    let mut result = String::new();
    for ch in id.chars() {
        if ch.is_ascii_alphanumeric() {
            result.push(ch.to_ascii_lowercase());
        } else if ch == ':' {
            result.push('-');
        } else if ch == '_' {
            result.push('_');
        }
    }
    result.push_str(".wav");
    result
}

pub(crate) fn run(args: &[String]) -> Result<(), String> {
    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        println!(
            "Preview one preset to WAV.\nUsage: functone presets preview ID [-o WAV] [--format pcm16|pcm24] [--profile standard|large] [--model-version 1|2]\nDefaults: 48 kHz, C4, velocity 0.6, 0.25 seconds, PCM24, and legacy GM model version 1; output is derived safely from ID. Version 2 is available for gm:025–gm:029 and gm:033–gm:035."
        );
        return Ok(());
    }
    let id = args
        .get(2)
        .ok_or("usage: functone presets preview ID [-o WAV] [--format pcm16|pcm24]")?;
    let mut output = None;
    let mut model_version = None;
    let mut format = PcmFormat::Pcm24;
    let mut limits = ResourceLimits::standard();
    let mut profile_seen = false;
    let mut override_keys = std::collections::BTreeSet::new();
    let mut i = 3;
    while i < args.len() {
        match args[i].as_str() {
            "-o" | "--output" => {
                output = Some(args.get(i + 1).ok_or("missing output path")?.clone());
                i += 2;
            }
            "--format" => {
                format = match args.get(i + 1).map(String::as_str) {
                    Some("pcm16") => PcmFormat::Pcm16,
                    Some("pcm24") => PcmFormat::Pcm24,
                    _ => return Err("--format must be pcm16 or pcm24".into()),
                };
                i += 2;
            }
            "--model-version" => {
                if model_version.is_some() {
                    return Err("--model-version may only be specified once".into());
                }
                let version = args
                    .get(i + 1)
                    .ok_or("missing value for --model-version")?
                    .parse::<u32>()
                    .map_err(|_| "--model-version must be an unsigned integer")?;
                model_version = Some(version);
                i += 2;
            }
            "--profile" => {
                if profile_seen {
                    return Err("--profile may only be specified once".into());
                }
                profile_seen = true;
                limits = match args.get(i + 1).map(String::as_str) {
                    Some("standard") => ResourceLimits::standard(),
                    Some("large") => ResourceLimits::large(),
                    _ => return Err("--profile must be standard or large".into()),
                };
                i += 2;
            }
            "--limit" => {
                let raw = args.get(i + 1).ok_or("missing value for --limit")?;
                let (key, value) = raw.split_once('=').ok_or("--limit expects KEY=VALUE")?;
                if !override_keys.insert(key.to_owned()) {
                    return Err(format!(
                        "Resource limit `{key}` was specified more than once"
                    ));
                }
                limits.set_override(key, value.parse().map_err(|_| "invalid resource limit")?)?;
                i += 2;
            }
            other => return Err(format!("unknown presets preview option: {other}")),
        }
    }
    let output = output.unwrap_or_else(|| default_path(id));
    let path = Path::new(&output);
    let stem = path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or("output must name a file")?;
    if stem.is_empty() || stem == "." || stem == ".." {
        return Err("output must name a file".into());
    }

    let (bytes, count) = if let Some(value) = id.strip_prefix("gm:") {
        let program = value
            .parse::<u8>()
            .ok()
            .filter(|n| (1..=128).contains(n))
            .ok_or_else(|| format!("unknown preset ID `{id}`"))?;
        let preset = ALL_GM_PRESETS
            .iter()
            .find(|preset| preset.program_number() == program)
            .ok_or_else(|| format!("unknown preset ID `{id}`"))?;
        let selected_version = model_version.unwrap_or(1);
        if !preset.supports_model_version(selected_version) {
            return Err(format!(
                "GM Program {program} (`{}`) does not support model_version {selected_version}",
                preset.name()
            ));
        }
        (
            project_render::render_bytes(
                preview_project("gm_instrument", &program.to_string(), model_version).as_bytes(),
                "<preview>",
                "main",
                "audio",
                &limits,
                format,
            )?,
            128,
        )
    } else if let Some(value) = id.strip_prefix("source:") {
        if model_version.is_some() {
            return Err("--model-version is only valid for GM instrument previews".into());
        }
        if !ALL_SOURCE_PRESETS
            .iter()
            .any(|preset| preset.name() == value)
        {
            return Err(format!("unknown preset ID `{id}`"));
        }
        (
            project_render::render_bytes(
                preview_project("source_preset", value, None).as_bytes(),
                "<preview>",
                "main",
                "audio",
                &limits,
                format,
            )?,
            13,
        )
    } else if let Some(value) = id.strip_prefix("drum:") {
        if model_version.is_some() {
            return Err("--model-version is only valid for GM instrument previews".into());
        }
        let note = value
            .parse::<u8>()
            .ok()
            .filter(|n| (35..=81).contains(n))
            .ok_or_else(|| format!("unknown preset ID `{id}`"))?;
        let bytes = drum_project(note);
        (
            project_render::render_bytes(
                bytes.as_bytes(),
                "<preview>",
                "main",
                "audio",
                &limits,
                format,
            )?,
            47,
        )
    } else if let Some(value) = id.strip_prefix("effect:") {
        if model_version.is_some() {
            return Err("--model-version is only valid for GM instrument previews".into());
        }
        if !ALL_EFFECT_PRESETS
            .iter()
            .any(|preset| preset.name() == value)
        {
            return Err(format!("unknown preset ID `{id}`"));
        }
        let project = effect_project(value);
        (
            project_render::render_bytes(
                project.as_bytes(),
                "<preview>",
                "main",
                "audio",
                &limits,
                format,
            )?,
            ALL_EFFECT_PRESETS.len(),
        )
    } else {
        return Err(format!(
            "unknown preset ID `{id}`; use a catalog ID for gm, drum, source, or effect presets"
        ));
    };
    let info = inspect_wav(&bytes).map_err(|e| format!("preview WAV validation failed: {e:?}"))?;
    let expected_channels = if let Some(effect_id) = id.strip_prefix("effect:") {
        effect_output_channels(effect_id)
    } else {
        1
    };
    if info.frames == 0 || info.channels != expected_channels {
        return Err("preview produced an empty or unexpected WAV".into());
    }
    crate::output::write_atomic(path, &bytes)?;
    eprintln!(
        "wrote {id} preview: {} frames, {} Hz, {} PCM{} (catalog class size {count}) -> {output}",
        info.frames,
        info.sample_rate.get(),
        if info.channels == 2 { "stereo" } else { "mono" },
        info.format.bits_per_sample()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use functone_core::decode_wav;
    use functone_dsp::presets::{
        ALL_EFFECT_PRESETS, ALL_SOURCE_PRESETS,
        gm::{ALL_GM_PERCUSSION_PRESETS, ALL_GM_PRESETS},
    };

    fn assert_audible_preview(wav: &[u8]) {
        let (audio, rate, format) = decode_wav(wav).unwrap();
        assert_eq!(rate.get(), RATE);
        assert_eq!(format, PcmFormat::Pcm24);
        assert!(
            audio
                .channel(0)
                .unwrap()
                .iter()
                .any(|sample| sample.raw() != 0)
        );
    }

    #[test]
    fn every_supported_preset_dispatches_through_preview_lowering() {
        let limits = ResourceLimits::standard();
        let mut count = 0;
        for preset in ALL_GM_PRESETS {
            let project =
                preview_project("gm_instrument", &preset.program_number().to_string(), None);
            let wav = project_render::render_bytes(
                project.as_bytes(),
                "<test>",
                "main",
                "audio",
                &limits,
                PcmFormat::Pcm24,
            )
            .unwrap();
            let info = inspect_wav(&wav).unwrap();
            assert_eq!(info.frames, FRAMES as usize);
            assert_eq!(info.channels, 1);
            assert_eq!(info.format, PcmFormat::Pcm24);
            assert_audible_preview(&wav);
            count += 1;
        }
        for preset in ALL_GM_PERCUSSION_PRESETS {
            let project = drum_project(preset.note_number());
            let wav = project_render::render_bytes(
                project.as_bytes(),
                "<test>",
                "main",
                "audio",
                &limits,
                PcmFormat::Pcm24,
            )
            .unwrap();
            let info = inspect_wav(&wav).unwrap();
            assert_eq!(info.frames, FRAMES as usize);
            assert_eq!(info.channels, 1);
            assert_audible_preview(&wav);
            count += 1;
        }
        for preset in ALL_SOURCE_PRESETS {
            let project = preview_project("source_preset", preset.name(), None);
            let wav = project_render::render_bytes(
                project.as_bytes(),
                "<test>",
                "main",
                "audio",
                &limits,
                PcmFormat::Pcm24,
            )
            .unwrap();
            let info = inspect_wav(&wav).unwrap();
            assert_eq!(info.frames, FRAMES as usize);
            assert_eq!(info.channels, 1);
            assert_audible_preview(&wav);
            count += 1;
        }
        for preset in ALL_EFFECT_PRESETS {
            let project = effect_project(preset.name());
            let wav = project_render::render_bytes(
                project.as_bytes(),
                "<test>",
                "main",
                "audio",
                &limits,
                PcmFormat::Pcm24,
            )
            .unwrap();
            let info = inspect_wav(&wav).unwrap();
            let channels = effect_output_channels(preset.name());
            let frames =
                FRAMES as usize + effect_preview_tail_frames(preset.name()).unwrap_or(0) as usize;
            assert_eq!(info.frames, frames, "{}", preset.name());
            assert_eq!(info.channels, channels, "{}", preset.name());
            assert_audible_preview(&wav);
            if effect_preview_tail_frames(preset.name()).is_some() {
                let (audio, _, _) = decode_wav(&wav).unwrap();
                let tail_start = FRAMES as usize;
                assert!(
                    audio.channel(0).unwrap()[tail_start..]
                        .iter()
                        .any(|sample| *sample != functone_core::Sample::SILENCE),
                    "{} preview should include a rendered tail after audio_pad",
                    preset.name()
                );
                assert_eq!(audio.channel_count(), channels);
            }
            count += 1;
        }
        assert_eq!(count, 222);
    }

    #[test]
    fn guitar_model_version_previews_are_explicit_and_supported_only() {
        let limits = ResourceLimits::standard();
        for program in [25_u32, 26, 27, 28, 29, 33, 34, 35] {
            let project = preview_project("gm_instrument", &program.to_string(), Some(2));
            let wav = project_render::render_bytes(
                project.as_bytes(),
                "<test>",
                "main",
                "audio",
                &limits,
                PcmFormat::Pcm24,
            )
            .unwrap();
            assert_audible_preview(&wav);
        }
        for unsupported_program in [5_u32, 30, 36] {
            let unsupported =
                preview_project("gm_instrument", &unsupported_program.to_string(), Some(2));
            assert!(
                project_render::render_bytes(
                    unsupported.as_bytes(),
                    "<test>",
                    "main",
                    "audio",
                    &limits,
                    PcmFormat::Pcm24,
                )
                .is_err()
            );
        }
    }
}
