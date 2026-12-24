use std::{
    path::PathBuf,
    process::Command,
    sync::atomic::{AtomicUsize, Ordering},
};

static NEXT: AtomicUsize = AtomicUsize::new(0);

fn temp_dir() -> PathBuf {
    let path = std::env::temp_dir().join(format!(
        "functone-ai1a-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&path).unwrap();
    path
}

fn run(cwd: &PathBuf, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_functone"))
        .current_dir(cwd)
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn operations_discovery_keeps_the_legacy_list_and_extends_info() {
    let cwd = temp_dir();
    let list = run(&cwd, &["operations", "list", "--json"]);
    assert!(list.status.success());
    let list = String::from_utf8(list.stdout).unwrap();
    assert!(list.starts_with("[{") && list.ends_with("]\n"));
    assert_eq!(list.matches("\"project_cli_supported\":true").count(), 32);
    let operation_ids = [
        "noise",
        "sine",
        "oscillator",
        "harmonic_stack",
        "formant_synth",
        "source_preset",
        "effect_preset",
        "gm_instrument",
        "gm_percussion",
        "gain",
        "mix_matrix",
        "pan_mono",
        "stereo_balance",
        "biquad",
        "compressor",
        "limiter",
        "delay",
        "modulated_delay",
        "stereo_chorus",
        "tremolo",
        "auto_pan",
        "reverb",
        "fdn_reverb",
        "stereo_fdn_reverb",
        "audio_pad",
    ];
    let positions = operation_ids
        .iter()
        .map(|id| list.find(&format!("\"id\":\"{id}\"")).unwrap())
        .collect::<Vec<_>>();
    assert!(positions.windows(2).all(|pair| pair[0] < pair[1]));
    for id in operation_ids {
        let output = run(&cwd, &["operations", "info", id, "--json"]);
        assert!(
            output.status.success(),
            "{id}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let output = String::from_utf8(output.stdout).unwrap();
        assert!(output.contains("\"early_cli_supported\":true"));
        assert!(output.contains("\"descriptor\":{\"version\":1"));
        assert!(output.contains("\"contexts\":"));
        assert!(output.contains("\"parameters\":"));
        assert!(output.contains("\"ports\":"));
        assert!(output.contains("\"reproducibility\":"));
        assert!(output.contains("\"example\":"));
        if id == "formant_synth" {
            assert!(output.contains("\"note_binding_supported\":true"));
            assert!(output.contains("\"sequence_voice\""));
        }
    }
    let _ = std::fs::remove_dir_all(cwd);
}

#[test]
fn preset_filters_and_details_cover_the_catalog_without_changing_list_shape() {
    let cwd = temp_dir();
    let all = run(&cwd, &["presets", "list", "--json"]);
    assert!(all.status.success());
    let all = String::from_utf8(all.stdout).unwrap();
    assert!(all.starts_with("[{") && all.ends_with("]\n"));
    assert_eq!(all.matches("\"project_supported\":true").count(), 231);
    let stable_ids = [
        "gm:001",
        "gm:128",
        "drum:035",
        "drum:081",
        "source:karplus_nylon",
        "source:ipa_vowel_i",
        "source:ipa_vowel_rhotic_schwa",
        "effect:reverb_small_room",
    ];
    let positions = stable_ids
        .iter()
        .map(|id| all.find(&format!("\"id\":\"{id}\"")).unwrap())
        .collect::<Vec<_>>();
    assert!(positions.windows(2).all(|pair| pair[0] < pair[1]));

    for (kind, count) in [
        ("gm", 128),
        ("percussion", 47),
        ("source", 26),
        ("effect", 30),
    ] {
        let output = run(&cwd, &["presets", "list", "--kind", kind, "--json"]);
        assert!(output.status.success());
        let output = String::from_utf8(output.stdout).unwrap();
        assert_eq!(output.matches("\"project_supported\":true").count(), count);
    }
    let search = run(
        &cwd,
        &[
            "presets", "list", "--kind", "gm", "--search", "PIANO", "--json",
        ],
    );
    assert!(search.status.success());
    let search = String::from_utf8(search.stdout).unwrap();
    assert!(search.starts_with("[{") && search.contains("\"kind\":\"gm_instrument\""));
    let empty = run(
        &cwd,
        &[
            "presets",
            "list",
            "--search",
            "no-such-id-or-name",
            "--json",
        ],
    );
    assert_eq!(String::from_utf8(empty.stdout).unwrap(), "[]\n");

    for id in [
        "gm:001",
        "drum:038",
        "source:karplus_nylon",
        "effect:vocoder_talking_synth",
    ] {
        let output = run(&cwd, &["presets", "info", id, "--json"]);
        assert!(output.status.success());
        let output = String::from_utf8(output.stdout).unwrap();
        assert!(output.contains("\"related_operation\":"));
        assert!(output.contains("\"contexts\":"));
        assert!(output.contains("\"parameter_overrides\":[]"));
        assert!(output.contains("\"example\":{\"kind\":\"primitive_node_fragment\""));
    }

    let invalid = run(&cwd, &["presets", "list", "--kind", "unknown", "--json"]);
    assert_eq!(invalid.status.code(), Some(2));
    assert!(String::from_utf8(invalid.stdout).unwrap().is_empty());
    let invalid_search = run(&cwd, &["presets", "list", "--search", "--json"]);
    assert_eq!(invalid_search.status.code(), Some(2));
    assert!(String::from_utf8(invalid_search.stdout).unwrap().is_empty());
    let _ = std::fs::remove_dir_all(cwd);
}
