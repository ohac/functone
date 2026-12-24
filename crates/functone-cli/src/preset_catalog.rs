//! Read-only view of the typed DSP preset catalogs.

use functone_dsp::presets::{
    ALL_EFFECT_PRESETS, ALL_SOURCE_PRESETS,
    gm::{ALL_GM_PERCUSSION_PRESETS, ALL_GM_PRESETS},
};

#[derive(Clone)]
struct Entry {
    id: String,
    name: &'static str,
    kind: &'static str,
    family: &'static str,
    project_supported: bool,
    details: String,
}

fn entries() -> Vec<Entry> {
    let capacity = ALL_GM_PRESETS.len()
        + ALL_GM_PERCUSSION_PRESETS.len()
        + ALL_SOURCE_PRESETS.len()
        + ALL_EFFECT_PRESETS.len();
    let mut all = Vec::with_capacity(capacity);
    for preset in ALL_GM_PRESETS {
        let number = preset.program_number();
        let supported_versions = if preset.supports_model_version(2) {
            "[1,2]"
        } else {
            "[1]"
        };
        let name = preset
            .name()
            .strip_prefix("gm_")
            .and_then(|s| s.get(4..))
            .unwrap_or(preset.name());
        all.push(Entry {
            id: format!("gm:{number:03}"),
            name,
            kind: "gm_instrument",
            family: gm_family(number),
            project_supported: true,
            details: format!(
                "\"program_number\":{number},\"index_base\":1,\"parameters\":[{{\"id\":\"program_number\",\"type\":\"u32\",\"required\":true,\"unit\":\"GM1 1-based program\"}},{{\"id\":\"model_version\",\"type\":\"u32\",\"required\":false,\"default\":1,\"supported_versions\":{supported_versions}}},{{\"id\":\"frequency_hz\",\"type\":\"f64\",\"required\":true,\"unit\":\"Hz\"}},{{\"id\":\"velocity\",\"type\":\"f64\",\"required\":true,\"range\":[0,1]}},{{\"id\":\"frames\",\"type\":\"frame_count\",\"required\":true}}],\"seed_policy\":\"fixed_by_preset_implementation\""
            ),
        });
    }
    for preset in ALL_GM_PERCUSSION_PRESETS {
        let number = preset.note_number();
        let name = preset
            .name()
            .strip_prefix("gm_perc_")
            .and_then(|s| s.get(4..))
            .unwrap_or(preset.name());
        all.push(Entry {
            id: format!("drum:{number:03}"),
            name,
            kind: "gm_percussion",
            family: "percussion",
            project_supported: true,
            details: format!(
                "\"note_number\":{number},\"parameters\":[{{\"id\":\"note_number\",\"type\":\"u32\",\"required\":true,\"unit\":\"GM drum note number\"}},{{\"id\":\"velocity\",\"type\":\"f64\",\"required\":true,\"range\":[0,1]}},{{\"id\":\"frames\",\"type\":\"frame_count\",\"required\":true}}],\"seed_policy\":\"fixed_by_preset_implementation\""
            ),
        });
    }
    for preset in ALL_SOURCE_PRESETS {
        let vowel_details = preset.ipa_vowel_definition().map(|vowel| {
            let (reference, data_basis, limitations) = if vowel.preset_id == "ipa_vowel_schwa" {
                (
                    "uniform-tube male vocal-tract reference; approximate design target, not a cohort mean",
                    "F1-F3 centers are a stated design estimate; bandwidth, resonator gains, and excitation amplitude are shared synthesis estimates",
                    "Schwa is an approximate static target, not a measured cohort mean",
                )
            } else if vowel.preset_id == "ipa_vowel_rhotic_schwa" {
                (
                    "Assmann and Katz (2000) adult-male mean table, reproduced as Katz (2013) Table 12-1; underlying token context not assumed",
                    "F1-F3 centers are reference values; three static resonators approximate rhoticity but do not model its time-varying vocal-tract shape",
                    "Rhotic vowel is a static three-formant approximation, not a complete rhotic vocal-tract model",
                )
            } else {
                (
                    "Assmann and Katz (2000) adult-male mean table, reproduced as Katz (2013) Table 12-1; underlying token context not assumed",
                    "F1-F3 centers are reference values; bandwidth, resonator gains, and excitation amplitude are shared synthesis estimates",
                    "Compact adult-male-oriented reference target, not a universal dialect or speaker model",
                )
            };
            format!(
                ",\"ipa_symbol\":{},\"formant_hz\":[{},{},{}],\"bandwidth_hz\":[80,120,180],\"relative_amplitudes\":[1,0.55,0.25],\"excitation_amplitude\":0.01,\"reference\":{},\"data_basis\":{},\"catalog_limitations\":{}",
                quote_json(vowel.ipa_symbol),
                vowel.formant_hz[0],
                vowel.formant_hz[1],
                vowel.formant_hz[2],
                quote_json(reference),
                quote_json(data_basis),
                quote_json(limitations),
            )
        }).unwrap_or_default();
        all.push(Entry {
            id: format!("source:{}", preset.name()),
            name: preset.name(),
            kind: "source_preset",
            family: "source",
            project_supported: true,
            details: format!("\"parameters\":[{{\"id\":\"preset_id\",\"type\":\"string\",\"required\":true}},{{\"id\":\"frequency_hz\",\"type\":\"f64\",\"required\":true,\"unit\":\"Hz\"}},{{\"id\":\"frames\",\"type\":\"frame_count\",\"required\":true}}],\"preset_values_overridable\":false,\"seed_policy\":\"fixed_by_preset_implementation\"{}", vowel_details),
        });
    }
    for preset in ALL_EFFECT_PRESETS {
        all.push(Entry {
            id: format!("effect:{}", preset.name()),
            name: preset.name(),
            kind: "effect_preset",
            family: "effect",
            project_supported: true,
            details: effect_preset_details(preset.name()),
        });
    }
    all
}

fn effect_preset_details(name: &str) -> String {
    let fixed_parameters = match name {
        "modulated_delay_chorus" => {
            ",\"fixed_parameters\":{\"base_delay_seconds\":0.02,\"depth_seconds\":0.002,\"rate_hz\":0.8,\"phase_cycles\":0.0,\"feedback\":0.0,\"mix\":0.3}"
        }
        "modulated_delay_vibrato" => {
            ",\"fixed_parameters\":{\"base_delay_seconds\":0.008,\"depth_seconds\":0.002,\"rate_hz\":4.0,\"phase_cycles\":0.0,\"feedback\":0.0,\"mix\":1.0}"
        }
        "modulated_delay_flanger" => {
            ",\"fixed_parameters\":{\"base_delay_seconds\":0.003,\"depth_seconds\":0.0015,\"rate_hz\":0.3,\"phase_cycles\":0.0,\"feedback\":0.65,\"mix\":0.5}"
        }
        "stereo_chorus_subtle" => {
            ",\"fixed_parameters\":{\"base_delay_seconds\":0.02,\"depth_seconds\":0.002,\"rate_hz\":0.8,\"phase_cycles\":0.0,\"phase_offset_cycles\":0.25,\"mix\":0.3}"
        }
        "stereo_chorus_deep" => {
            ",\"fixed_parameters\":{\"base_delay_seconds\":0.025,\"depth_seconds\":0.004,\"rate_hz\":0.9,\"phase_cycles\":0.0,\"phase_offset_cycles\":0.5,\"mix\":0.45}"
        }
        "tremolo_classic" => {
            ",\"fixed_parameters\":{\"rate_hz\":4.0,\"depth\":0.5,\"phase_cycles\":0.0}"
        }
        "auto_pan_slow" => {
            ",\"fixed_parameters\":{\"rate_hz\":0.5,\"depth\":0.8,\"phase_cycles\":0.0}"
        }
        "auto_wah_funk" => {
            ",\"fixed_parameters\":{\"min_frequency_hz\":350.0,\"max_frequency_hz\":2000.0,\"q\":4.0,\"mix\":0.85,\"attack_seconds\":0.005,\"release_seconds\":0.12,\"envelope_low_dbfs\":-45.0,\"envelope_high_dbfs\":-18.0,\"sweep_direction\":\"up\"}"
        }
        "auto_wah_reverse" => {
            ",\"fixed_parameters\":{\"min_frequency_hz\":350.0,\"max_frequency_hz\":2000.0,\"q\":4.0,\"mix\":0.85,\"attack_seconds\":0.005,\"release_seconds\":0.12,\"envelope_low_dbfs\":-45.0,\"envelope_high_dbfs\":-18.0,\"sweep_direction\":\"down\"}"
        }
        "lfo_wah_classic" => {
            ",\"fixed_parameters\":{\"min_frequency_hz\":350.0,\"max_frequency_hz\":2000.0,\"q\":4.0,\"mix\":0.85,\"rate_hz\":2.0,\"phase_cycles\":0.0}"
        }
        "waveshaper_soft_saturation" => {
            ",\"fixed_parameters\":{\"kind\":\"tanh\",\"drive\":1.5,\"mix\":0.75}"
        }
        "guitar_amp_clean" => {
            ",\"fixed_parameters\":{\"kind\":\"clean\",\"drive\":1.0,\"bass_db\":0.0,\"mid_db\":0.0,\"treble_db\":0.0,\"master_db\":0.0,\"oversample_factor\":1}"
        }
        "guitar_amp_crunch" => {
            ",\"fixed_parameters\":{\"kind\":\"tanh\",\"drive\":4.0,\"bass_db\":0.0,\"mid_db\":2.0,\"treble_db\":-1.0,\"master_db\":-5.0,\"oversample_factor\":4}"
        }
        "guitar_amp_high_gain" => {
            ",\"fixed_parameters\":{\"kind\":\"hard_clip\",\"drive\":8.0,\"bass_db\":-1.0,\"mid_db\":1.0,\"treble_db\":-2.0,\"master_db\":-10.0,\"oversample_factor\":8}"
        }
        "guitar_cabinet_warm" => {
            ",\"fixed_parameters\":{\"low_cut_hz\":70.0,\"resonance_hz\":120.0,\"resonance_gain_db\":2.0,\"mid_hz\":1500.0,\"mid_gain_db\":1.0,\"high_cut_hz\":4000.0}"
        }
        "guitar_cabinet_bright" => {
            ",\"fixed_parameters\":{\"low_cut_hz\":80.0,\"resonance_hz\":120.0,\"resonance_gain_db\":2.0,\"mid_hz\":2000.0,\"mid_gain_db\":2.0,\"high_cut_hz\":5000.0}"
        }
        _ => "",
    };
    let output_channels = if name.starts_with("stereo_fdn_reverb_")
        || name.starts_with("stereo_chorus_")
        || name == "auto_pan_slow"
    {
        "always stereo"
    } else {
        "preserves input channels"
    };
    format!(
        "\"parameters\":[{{\"id\":\"preset_id\",\"type\":\"string\",\"required\":true}}],\"preset_values_overridable\":false,\"fixed_parameters_available\":{},\"fixed_parameters_sample_rate\":\"Project Sample Rate\",\"inputs\":\"one Audio input; vocoder uses two ordered inputs\",\"output_channels\":{},\"tail\":\"preserves input frame extent; no automatic extension\"",
        !fixed_parameters.is_empty(),
        quote_json(output_channels),
    ) + fixed_parameters
}

pub(crate) fn counts_json() -> String {
    format!(
        "{{\"gm_instrument\":{},\"gm_percussion\":{},\"source\":{},\"effect\":{},\"total\":{}}}",
        ALL_GM_PRESETS.len(),
        ALL_GM_PERCUSSION_PRESETS.len(),
        ALL_SOURCE_PRESETS.len(),
        ALL_EFFECT_PRESETS.len(),
        ALL_GM_PRESETS.len()
            + ALL_GM_PERCUSSION_PRESETS.len()
            + ALL_SOURCE_PRESETS.len()
            + ALL_EFFECT_PRESETS.len()
    )
}

pub(crate) fn total_count() -> usize {
    ALL_GM_PRESETS.len()
        + ALL_GM_PERCUSSION_PRESETS.len()
        + ALL_SOURCE_PRESETS.len()
        + ALL_EFFECT_PRESETS.len()
}

fn gm_family(program: u8) -> &'static str {
    match program {
        1..=8 => "piano",
        9..=16 => "chromatic_percussion",
        17..=24 => "organ",
        25..=32 => "guitar",
        33..=40 => "bass",
        41..=48 => "strings",
        49..=56 => "ensemble",
        57..=64 => "brass",
        65..=72 => "reed",
        73..=80 => "pipe",
        81..=88 => "synth_lead",
        89..=96 => "synth_pad",
        97..=104 => "synth_effects",
        105..=112 => "ethnic",
        113..=120 => "percussive",
        _ => "sound_effects",
    }
}

fn json(entry: &Entry) -> String {
    format!(
        "{{\"id\":\"{}\",\"name\":\"{}\",\"kind\":\"{}\",\"family\":\"{}\",\"project_supported\":{},\"reproducibility\":\"deterministic_for_revision\",\"version_scope\":\"source_revision\",{}}}",
        entry.id, entry.name, entry.kind, entry.family, entry.project_supported, entry.details
    )
}

fn kind_matches(filter: &str, entry: &Entry) -> bool {
    let filter = filter.to_ascii_lowercase();
    match filter.as_str() {
        "gm" => entry.kind == "gm_instrument",
        "percussion" => entry.kind == "gm_percussion",
        "source" => entry.kind == "source_preset",
        "effect" => entry.kind == "effect_preset",
        _ => false,
    }
}

fn info_json(entry: &Entry) -> String {
    let (operation, context, channels, example, limitations) = match entry.kind {
        "gm_instrument" => (
            "gm_instrument",
            "graph,sequence_voice",
            "mono source",
            format!(
                r#"{{"kind":"primitive","op":"gm_instrument","parameters":{{"program_number":{{"kind":"literal","value":{}}},"frequency_hz":{{"kind":"literal","value":440.0}},"velocity":{{"kind":"literal","value":0.6}},"frames":{{"kind":"literal","value":"48000"}}}},"inputs":{{}}}}"#,
                entry.id[3..].parse::<u8>().expect("stable GM ID")
            ),
            "No per-preset internal parameter overrides; Note bindings are limited by the operation contract.",
        ),
        "gm_percussion" => (
            "gm_percussion",
            "graph,sequence_voice",
            "mono source",
            format!(
                r#"{{"kind":"primitive","op":"gm_percussion","parameters":{{"note_number":{{"kind":"literal","value":{}}},"velocity":{{"kind":"literal","value":0.6}},"frames":{{"kind":"literal","value":"48000"}}}},"inputs":{{}}}}"#,
                entry.id[5..].parse::<u8>().expect("stable drum ID")
            ),
            "No per-preset internal parameter overrides; use the operation's supported Note bindings.",
        ),
        "source_preset" => (
            "source_preset",
            "graph,sequence_voice",
            "mono source",
            format!(
                r#"{{"kind":"primitive","op":"source_preset","parameters":{{"preset_id":{{"kind":"literal","value":{}}},"frequency_hz":{{"kind":"literal","value":220.0}},"frames":{{"kind":"literal","value":"48000"}}}},"inputs":{{}}}}"#,
                quote_json(&entry.id[7..])
            ),
            "Preset internals cannot be overridden; frequency_hz and frames follow operation binding rules.",
        ),
        _ => {
            let example = if entry.id == "effect:vocoder_talking_synth" {
                format!(
                    r#"{{"kind":"primitive","op":"effect_preset","parameters":{{"preset_id":{{"kind":"literal","value":{}}}}},"inputs":{{"audio":[{{"kind":"node_output","node":"source","port":"audio"}},{{"kind":"node_output","node":"source_two","port":"audio"}}]}}}}"#,
                    quote_json(&entry.id[7..])
                )
            } else {
                format!(
                    r#"{{"kind":"primitive","op":"effect_preset","parameters":{{"preset_id":{{"kind":"literal","value":{}}}}},"inputs":{{"audio":{{"kind":"node_output","node":"source","port":"audio"}}}}}}"#,
                    quote_json(&entry.id[7..])
                )
            };
            (
                "effect_preset",
                "graph,sequence_voice",
                if entry.id.starts_with("effect:stereo_fdn_reverb_")
                    || entry.id.starts_with("effect:stereo_chorus_")
                    || entry.id == "effect:auto_pan_slow"
                {
                    "accepts Mono or Stereo; always outputs Stereo"
                } else {
                    "preserves input channels"
                },
                example,
                if entry.id.starts_with("effect:stereo_fdn_reverb_") {
                    "Fixed typed Stereo FDN parameters; no overrides. Use a Stereo Sequence Renderer for a Stereo Voice output; per-note Pan cannot be combined with Stereo Voice output. No automatic tail extension; Preview adds an explicit audio_pad. Plate Style is not a physical plate model."
                } else if entry.id.starts_with("effect:stereo_chorus_") {
                    "Fixed typed Stereo Chorus parameters; no overrides. Accepts Mono or Stereo and always outputs Stereo. No automatic tail extension; Preview adds an explicit audio_pad."
                } else if entry.id == "effect:auto_pan_slow" {
                    "Fixed typed Auto Pan parameters; no overrides. Mono uses equal-power center panning; Stereo uses attenuation-only auto balance. No automatic tail extension."
                } else if entry.id.starts_with("effect:modulated_delay_") {
                    "Fixed typed Modulated Delay parameters; no overrides. Preserves input channels and frame extent. Use the explicit operation to edit delay, feedback, or mix values; Preview adds an explicit audio_pad."
                } else if entry.id == "effect:tremolo_classic" {
                    "Fixed typed Tremolo parameters; no overrides. Preserves channels and never boosts above the input level; use a later Gain if required."
                } else if entry.id == "effect:vocoder_talking_synth" {
                    "Vocoder requires two ordered Audio inputs; no internal overrides."
                } else {
                    "Requires one Audio input; preset internals cannot be overridden."
                },
            )
        }
    };
    format!(
        "{{\"id\":\"{}\",\"name\":\"{}\",\"kind\":\"{}\",\"family\":\"{}\",\"project_supported\":true,{},\"description\":\"Typed {} preset from the current Functone catalog.\",\"related_operation\":\"{}\",\"contexts\":[{}],\"channels\":\"{}\",\"parameter_overrides\":[],\"parameter_contract\":\"See related operation descriptor; preset-specific internals are not exposed for override.\",\"limitations\":\"{}\",\"example\":{{\"kind\":\"primitive_node_fragment\",\"complete_project\":false,\"json\":{}}}}}",
        entry.id,
        entry.name,
        entry.kind,
        entry.family,
        entry.details,
        entry.kind,
        operation,
        context
            .split(',')
            .map(|v| format!("\"{v}\""))
            .collect::<Vec<_>>()
            .join(","),
        channels,
        limitations,
        example
    )
}

fn quote_json(value: &str) -> String {
    format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
}

pub(crate) fn run(args: &[String]) -> Result<(), String> {
    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        println!(
            "Explore typed presets.\nUsage: functone presets list [--kind gm|percussion|source|effect] [--search TEXT] [--json]\n       functone presets info ID [--json]"
        );
        return Ok(());
    }
    match args.get(1).map(String::as_str) {
        Some("list") => {
            let mut kind: Option<&str> = None;
            let mut search: Option<&str> = None;
            let mut as_json = false;
            let mut index = 2;
            while index < args.len() {
                match args[index].as_str() {
                    "--json" if !as_json => as_json = true,
                    "--kind" if kind.is_none() && index + 1 < args.len() => {
                        kind = Some(args[index + 1].as_str());
                        if !["gm", "percussion", "source", "effect"].contains(&kind.unwrap()) {
                            return Err(format!(
                                "invalid preset kind `{}`; expected gm, percussion, source, or effect",
                                kind.unwrap()
                            ));
                        }
                        index += 1;
                    }
                    "--search" if search.is_none() && index + 1 < args.len() => {
                        search = Some(args[index + 1].as_str());
                        if search.unwrap().is_empty() || search.unwrap().starts_with("--") {
                            return Err("--search requires a non-empty search value".into());
                        }
                        index += 1;
                    }
                    option => {
                        return Err(format!(
                            "unknown or duplicate presets list option `{option}`"
                        ));
                    }
                }
                index += 1;
            }
            let selected = entries()
                .into_iter()
                .filter(|entry| {
                    kind.is_none_or(|filter| kind_matches(filter, entry))
                        && search.is_none_or(|needle| {
                            entry
                                .id
                                .to_ascii_lowercase()
                                .contains(&needle.to_ascii_lowercase())
                                || entry
                                    .name
                                    .to_ascii_lowercase()
                                    .contains(&needle.to_ascii_lowercase())
                        })
                })
                .collect::<Vec<_>>();
            if as_json {
                println!(
                    "[{}]",
                    selected.iter().map(json).collect::<Vec<_>>().join(",")
                );
            } else {
                for entry in &selected {
                    println!(
                        "{}\t{}\t{}\tproject_supported={}",
                        entry.id, entry.name, entry.kind, entry.project_supported
                    );
                }
            }
            Ok(())
        }
        Some("info") if args.len() == 3 => info(&args[2], false),
        Some("info") if args.len() == 4 && args[3] == "--json" => info(&args[2], true),
        _ => Err("usage: functone presets list [--json] | presets info ID [--json]".into()),
    }
}

fn info(id: &str, as_json: bool) -> Result<(), String> {
    let entry = entries()
        .into_iter()
        .find(|entry| entry.id == id)
        .ok_or_else(|| format!("unknown preset ID `{id}`"))?;
    if as_json {
        println!("{}", info_json(&entry));
    } else {
        println!(
            "{} — {} ({}, {}, project_supported={})",
            entry.id, entry.name, entry.kind, entry.family, entry.project_supported
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{project_render::validate_project, resource_limits::ResourceLimits};

    fn embedded_node(example: &str) -> &str {
        let marker = "\"json\":";
        let start = example.find(marker).expect("info has example JSON") + marker.len();
        let bytes = example.as_bytes();
        assert_eq!(bytes[start], b'{');
        let mut depth = 0_usize;
        let mut in_string = false;
        let mut escaped = false;
        for index in start..bytes.len() {
            let byte = bytes[index];
            if in_string {
                if escaped {
                    escaped = false;
                } else if byte == b'\\' {
                    escaped = true;
                } else if byte == b'"' {
                    in_string = false;
                }
                continue;
            }
            match byte {
                b'"' => in_string = true,
                b'{' => depth += 1,
                b'}' => {
                    depth -= 1;
                    if depth == 0 {
                        return &example[start..=index];
                    }
                }
                _ => {}
            }
        }
        panic!("unterminated example node");
    }

    #[test]
    fn catalog_has_all_stable_ids_without_collisions() {
        let values = entries();
        let ids = values
            .iter()
            .map(|entry| entry.id.as_str())
            .collect::<std::collections::BTreeSet<_>>();
        assert_eq!(values.len(), 231);
        assert_eq!(ids.len(), values.len());
        assert_eq!(ALL_EFFECT_PRESETS.len(), 30);
        for name in [
            "auto_wah_funk",
            "auto_wah_reverse",
            "lfo_wah_classic",
            "waveshaper_soft_saturation",
            "guitar_amp_clean",
            "guitar_amp_crunch",
            "guitar_amp_high_gain",
            "guitar_cabinet_warm",
            "guitar_cabinet_bright",
        ] {
            let entry = values
                .iter()
                .find(|entry| entry.id == format!("effect:{name}"))
                .unwrap();
            let info = info_json(entry);
            assert!(
                info.contains("\"fixed_parameters_available\":true"),
                "missing typed values for {name}"
            );
            assert!(
                info.contains("\"output_channels\":\"preserves input channels\""),
                "wrong channel contract for {name}"
            );
        }
        assert!(ids.contains("gm:001"));
        assert!(ids.contains("gm:128"));
        assert!(ids.contains("drum:035"));
        assert!(ids.contains("drum:081"));
        assert!(ids.contains("source:karplus_nylon"));
        assert!(ids.contains("effect:reverb_small_room"));
        assert!(
            info_json(values.iter().find(|entry| entry.id == "gm:027").unwrap())
                .contains("\"supported_versions\":[1,2]")
        );
        assert!(
            info_json(values.iter().find(|entry| entry.id == "gm:028").unwrap())
                .contains("\"supported_versions\":[1,2]")
        );
        for id in ["gm:025", "gm:026", "gm:029", "gm:033", "gm:034", "gm:035"] {
            assert!(
                info_json(values.iter().find(|entry| entry.id == id).unwrap())
                    .contains("\"supported_versions\":[1,2]"),
                "expected version 2 in {id} info"
            );
        }
        for id in ["gm:030", "gm:032", "gm:036"] {
            assert!(
                info_json(values.iter().find(|entry| entry.id == id).unwrap())
                    .contains("\"supported_versions\":[1]"),
                "expected version 1 only in {id} info"
            );
        }
        for id in [
            "effect:stereo_fdn_reverb_small_room",
            "effect:stereo_fdn_reverb_chamber",
            "effect:stereo_fdn_reverb_hall",
            "effect:stereo_fdn_reverb_plate_style",
        ] {
            let entry = values.iter().find(|entry| entry.id == id).unwrap();
            let detail = info_json(entry);
            assert!(detail.contains("always outputs Stereo"));
            assert!(detail.contains("no overrides"));
        }
        for id in [
            "effect:modulated_delay_chorus",
            "effect:modulated_delay_vibrato",
            "effect:modulated_delay_flanger",
            "effect:stereo_chorus_subtle",
            "effect:stereo_chorus_deep",
            "effect:tremolo_classic",
            "effect:auto_pan_slow",
        ] {
            let entry = values.iter().find(|entry| entry.id == id).unwrap();
            let detail = info_json(entry);
            assert!(
                detail.contains("fixed_parameters"),
                "missing values for {id}"
            );
            assert!(
                detail.contains("no overrides"),
                "missing fixed contract for {id}"
            );
        }
        for id in [
            "effect:stereo_chorus_subtle",
            "effect:stereo_chorus_deep",
            "effect:auto_pan_slow",
        ] {
            let detail = info_json(values.iter().find(|entry| entry.id == id).unwrap());
            assert!(
                detail.contains("always outputs Stereo"),
                "missing channel contract for {id}"
            );
        }
    }

    #[test]
    fn filtering_preserves_counts_and_order_and_search_is_case_insensitive() {
        let all = entries();
        assert_eq!(
            all.iter().filter(|entry| kind_matches("gm", entry)).count(),
            128
        );
        assert_eq!(
            all.iter()
                .filter(|entry| kind_matches("percussion", entry))
                .count(),
            47
        );
        assert_eq!(
            all.iter()
                .filter(|entry| kind_matches("source", entry))
                .count(),
            26
        );
        assert_eq!(
            all.iter()
                .filter(|entry| kind_matches("effect", entry))
                .count(),
            30
        );
        let find = |needle: &str| {
            all.iter()
                .filter(|entry| {
                    entry
                        .name
                        .to_ascii_lowercase()
                        .contains(&needle.to_ascii_lowercase())
                })
                .map(|entry| entry.id.as_str())
                .collect::<Vec<_>>()
        };
        assert!(!find("piano").is_empty());
        assert_eq!(find("piano"), find("PIANO"));
        assert!(
            all.iter()
                .filter(|entry| entry.id.contains("no_such_preset"))
                .count()
                == 0
        );
    }

    #[test]
    fn every_preset_info_node_example_passes_early_cli_preflight() {
        let template = r#"{"format_version":1,"settings":{"sample_rate":48000},"graphs":{"main":{"name":"Preset discovery example","parameters":{},"inputs":{},"nodes":{"source":{"kind":"primitive","op":"sine","parameters":{"frequency_hz":{"kind":"literal","value":440.0},"frames":{"kind":"literal","value":"48000"}},"inputs":{}},"source_two":{"kind":"primitive","op":"sine","parameters":{"frequency_hz":{"kind":"literal","value":660.0},"frames":{"kind":"literal","value":"48000"}},"inputs":{}},"candidate":__CANDIDATE__},"outputs":{"audio":{"type":{"kind":"audio"},"source":{"kind":"node_output","node":"candidate","port":"audio"}}}}}}"#;
        for entry in entries() {
            let example = info_json(&entry);
            let project = template.replace("__CANDIDATE__", embedded_node(&example));
            validate_project(
                project.as_bytes(),
                "main",
                "audio",
                &ResourceLimits::standard(),
            )
            .unwrap_or_else(|error| {
                panic!(
                    "{} example failed Early CLI Preflight: {error}\n{project}",
                    entry.id
                )
            });
        }
    }

    #[test]
    fn ipa_source_info_exposes_reference_data_and_shared_design_values() {
        let entry = entries()
            .into_iter()
            .find(|entry| entry.id == "source:ipa_vowel_schwa")
            .expect("IPA source preset is catalogued");
        let details = json(&entry);
        assert!(details.contains("\"ipa_symbol\":\"ə\""));
        assert!(details.contains("\"formant_hz\":[500,1500,2500]"));
        assert!(details.contains("\"bandwidth_hz\":[80,120,180]"));
        assert!(details.contains("\"relative_amplitudes\":[1,0.55,0.25]"));
        assert!(details.contains("not a cohort mean"));

        let rhotic = entries()
            .into_iter()
            .find(|entry| entry.id == "source:ipa_vowel_rhotic_schwa")
            .expect("rhotic approximation is catalogued");
        let rhotic_details = json(&rhotic);
        assert!(rhotic_details.contains("static three-formant approximation"));
        assert!(rhotic_details.contains("time-varying vocal-tract shape"));

        for symbol in [
            "i", "ɪ", "e", "ɛ", "æ", "ɑ", "ɔ", "o", "ʊ", "u", "ʌ", "ə", "ɝ",
        ] {
            assert!(details.contains("\"data_basis\":"));
            assert!(
                functone_dsp::presets::sources::IPA_VOWEL_CATALOG
                    .iter()
                    .any(|vowel| vowel.ipa_symbol == symbol)
            );
        }
    }
}
