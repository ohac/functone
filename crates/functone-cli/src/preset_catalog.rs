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
    let mut all = Vec::with_capacity(198);
    for preset in ALL_GM_PRESETS {
        let number = preset.program_number();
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
                "\"program_number\":{number},\"index_base\":1,\"parameters\":[{{\"id\":\"program_number\",\"type\":\"u32\",\"required\":true,\"unit\":\"GM1 1-based program\"}},{{\"id\":\"frequency_hz\",\"type\":\"f64\",\"required\":true,\"unit\":\"Hz\"}},{{\"id\":\"velocity\",\"type\":\"f64\",\"required\":true,\"range\":[0,1]}},{{\"id\":\"frames\",\"type\":\"frame_count\",\"required\":true}}],\"seed_policy\":\"fixed_by_preset_implementation\""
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
        all.push(Entry {
            id: format!("source:{}", preset.name()),
            name: preset.name(),
            kind: "source_preset",
            family: "source",
            project_supported: true,
            details: "\"parameters\":[{\"id\":\"preset_id\",\"type\":\"string\",\"required\":true},{\"id\":\"frequency_hz\",\"type\":\"f64\",\"required\":true,\"unit\":\"Hz\"},{\"id\":\"frames\",\"type\":\"frame_count\",\"required\":true}],\"preset_values_overridable\":false,\"seed_policy\":\"fixed_by_preset_implementation\"".to_owned(),
        });
    }
    for preset in ALL_EFFECT_PRESETS {
        all.push(Entry {
            id: format!("effect:{}", preset.name()),
            name: preset.name(),
            kind: "effect_preset",
            family: "effect",
            project_supported: true,
            details: "\"parameters\":[{\"id\":\"preset_id\",\"type\":\"string\",\"required\":true}],\"preset_values_overridable\":false,\"inputs\":\"one audio input; vocoder uses two ordered inputs\",\"tail\":\"Runtime operation contract\"".to_owned(),
        });
    }
    all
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

pub(crate) fn run(args: &[String]) -> Result<(), String> {
    match args {
        [_, action] if action == "list" => {
            let entries = entries();
            for entry in entries {
                println!(
                    "{}\t{}\t{}\tproject_supported={}",
                    entry.id, entry.name, entry.kind, entry.project_supported
                );
            }
            Ok(())
        }
        [_, action, flag] if action == "list" && flag == "--json" => {
            let values = entries().iter().map(json).collect::<Vec<_>>();
            println!("[{}]", values.join(","));
            Ok(())
        }
        [_, action, id] if action == "info" => info(id, false),
        [_, action, id, flag] if action == "info" && flag == "--json" => info(id, true),
        _ => Err("usage: functone presets list [--json] | presets info ID [--json]".into()),
    }
}

fn info(id: &str, as_json: bool) -> Result<(), String> {
    let entry = entries()
        .into_iter()
        .find(|entry| entry.id == id)
        .ok_or_else(|| format!("unknown preset ID `{id}`"))?;
    if as_json {
        println!("{}", json(&entry));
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

    #[test]
    fn catalog_has_all_stable_ids_without_collisions() {
        let values = entries();
        let ids = values
            .iter()
            .map(|entry| entry.id.as_str())
            .collect::<std::collections::BTreeSet<_>>();
        assert_eq!(values.len(), 198);
        assert_eq!(ids.len(), 198);
        assert!(ids.contains("gm:001"));
        assert!(ids.contains("gm:128"));
        assert!(ids.contains("drum:035"));
        assert!(ids.contains("drum:081"));
        assert!(ids.contains("source:karplus_nylon"));
        assert!(ids.contains("effect:reverb_small_room"));
    }
}
