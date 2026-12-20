use std::process::Command;

fn run(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_functone"))
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn generates_machine_only_deterministic_curve_json_for_catalog_values() {
    let args = [
        "presets",
        "formant-curve",
        "--from",
        "source:ipa_vowel_script_a",
        "--to",
        "source:ipa_vowel_small_i",
        "--json",
    ];
    let first = run(&args);
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    let second = run(&args);
    assert!(second.status.success());
    assert_eq!(first.stdout, second.stdout);
    let output = String::from_utf8(first.stdout).unwrap();
    assert!(output.starts_with("[{\"at_gate_fraction\":\"0/1\""));
    assert!(output.contains("\"at_gate_fraction\":\"2/3\""));
    assert!(output.contains("\"at_gate_fraction\":\"1/1\""));
    assert!(output.contains("\"frequency_hz\":754"));
    assert!(output.contains("\"frequency_hz\":445"));
    assert!(!output.contains("Formant Curve"));
}

#[test]
fn validates_rational_bounds_preset_kind_and_required_json_option() {
    for (start, end) in [
        ("0/1", "0/1"),
        ("3/4", "1/2"),
        ("-1/4", "1/2"),
        ("0/1", "5/4"),
        ("0.5", "1/1"),
    ] {
        let result = run(&[
            "presets",
            "formant-curve",
            "--from",
            "source:ipa_vowel_script_a",
            "--to",
            "source:ipa_vowel_small_i",
            "--transition-start",
            start,
            "--transition-end",
            end,
            "--json",
        ]);
        assert!(!result.status.success(), "accepted {start} -> {end}");
    }
    for (from, to, tail) in [
        (
            "source:formant_vowel_a",
            "source:ipa_vowel_i",
            vec!["--json"],
        ),
        ("source:ipa_vowel_i", "source:unknown", vec!["--json"]),
        ("gm:001", "source:ipa_vowel_i", vec!["--json"]),
        ("source:ipa_vowel_i", "source:ipa_vowel_u", vec![]),
    ] {
        let mut args = vec!["presets", "formant-curve", "--from", from, "--to", to];
        args.extend(tail);
        let result = run(&args);
        assert!(
            !result.status.success(),
            "accepted {from} -> {to} with {args:?}"
        );
    }
    let duplicate = run(&[
        "presets",
        "formant-curve",
        "--from",
        "source:ipa_vowel_i",
        "--from",
        "source:ipa_vowel_u",
        "--to",
        "source:ipa_vowel_e",
        "--json",
    ]);
    assert!(!duplicate.status.success());
}
