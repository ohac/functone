//! Deterministic generator for existing per-note IPA Formant Curve JSON.

use functone_dsp::presets::{
    ALL_SOURCE_PRESETS,
    sources::{IPA_VOWEL_BANDWIDTH_HZ, IPA_VOWEL_RELATIVE_AMPLITUDES},
};
use functone_project::{Rational, parse_rational};

#[derive(Clone, Copy)]
struct Options<'a> {
    from: &'a str,
    to: &'a str,
    start: Rational,
    end: Rational,
}

pub(crate) fn run(args: &[String]) -> Result<(), String> {
    if args
        .get(2)
        .is_some_and(|arg| arg == "--help" || arg == "-h")
        && args.len() == 3
    {
        println!(
            "Generate a per-note Formant Curve from IPA vowel Source Presets.\nUsage: functone presets formant-curve --from source:IPA_PRESET --to source:IPA_PRESET [--transition-start RATIONAL] [--transition-end RATIONAL] --json\nDefaults: transition start=2/3, end=1/1. Output is a JSON array for a Note formant_curve field; no project or file is modified."
        );
        return Ok(());
    }
    let options = parse_options(args)?;
    let from = vowel(options.from)?;
    let to = vowel(options.to)?;
    println!("{}", curve_json(from, to, options.start, options.end));
    Ok(())
}

fn parse_options(args: &[String]) -> Result<Options<'_>, String> {
    let mut from = None;
    let mut to = None;
    let mut start = "2/3";
    let mut end = "1/1";
    let mut start_set = false;
    let mut end_set = false;
    let mut json = false;
    let mut index = 2;
    while index < args.len() {
        match args[index].as_str() {
            "--from" if from.is_none() && index + 1 < args.len() => {
                from = Some(args[index + 1].as_str());
                index += 1;
            }
            "--to" if to.is_none() && index + 1 < args.len() => {
                to = Some(args[index + 1].as_str());
                index += 1;
            }
            "--transition-start" if !start_set && index + 1 < args.len() => {
                start = args[index + 1].as_str();
                start_set = true;
                index += 1;
            }
            "--transition-end" if !end_set && index + 1 < args.len() => {
                end = args[index + 1].as_str();
                end_set = true;
                index += 1;
            }
            "--json" if !json => json = true,
            option => {
                return Err(format!(
                    "unknown, duplicate, or incomplete formant-curve option `{option}`"
                ));
            }
        }
        index += 1;
    }
    if !json {
        return Err("formant-curve requires --json".into());
    }
    let from = from.ok_or("formant-curve requires --from source:IPA_PRESET")?;
    let to = to.ok_or("formant-curve requires --to source:IPA_PRESET")?;
    let start =
        parse_rational(start).map_err(|error| format!("invalid --transition-start: {error}"))?;
    let end = parse_rational(end).map_err(|error| format!("invalid --transition-end: {error}"))?;
    let zero = Rational::zero();
    let one = Rational::one();
    if start < zero || start >= end || end > one {
        return Err(
            "transition fractions must satisfy 0 <= transition-start < transition-end <= 1".into(),
        );
    }
    Ok(Options {
        from,
        to,
        start,
        end,
    })
}

fn vowel(id: &str) -> Result<&'static functone_dsp::presets::sources::IpaVowelDefinition, String> {
    let name = id.strip_prefix("source:").ok_or_else(|| {
        format!("`{id}` is not an IPA Source Preset ID; expected source:ipa_vowel_…")
    })?;
    let preset = ALL_SOURCE_PRESETS
        .iter()
        .copied()
        .find(|preset| preset.name() == name)
        .ok_or_else(|| format!("unknown Source Preset ID `{id}`"))?;
    preset
        .ipa_vowel_definition()
        .ok_or_else(|| format!("Source Preset `{id}` is not in the IPA vowel catalog"))
}

fn formants_json(centers: [f64; 3]) -> String {
    (0..3)
        .map(|index| {
            format!(
                "{{\"frequency_hz\":{},\"bandwidth_hz\":{},\"amplitude\":{}}}",
                centers[index], IPA_VOWEL_BANDWIDTH_HZ[index], IPA_VOWEL_RELATIVE_AMPLITUDES[index]
            )
        })
        .collect::<Vec<_>>()
        .join(",")
}

fn point(fraction: &str, centers: [f64; 3]) -> String {
    format!(
        "{{\"at_gate_fraction\":\"{fraction}\",\"formants\":[{}]}}",
        formants_json(centers)
    )
}

fn curve_json(
    from: &functone_dsp::presets::sources::IpaVowelDefinition,
    to: &functone_dsp::presets::sources::IpaVowelDefinition,
    start: Rational,
    end: Rational,
) -> String {
    let mut points = vec![point("0/1", from.formant_hz)];
    if start > Rational::zero() {
        points.push(point(&start.to_string(), from.formant_hz));
    }
    points.push(point(&end.to_string(), to.formant_hz));
    format!("[{}]", points.join(","))
}

#[cfg(test)]
mod tests {
    use super::*;
    use functone_dsp::presets::sources::{
        IPA_VOWEL_BANDWIDTH_HZ, IPA_VOWEL_CATALOG, IPA_VOWEL_RELATIVE_AMPLITUDES,
    };
    fn expected_point(
        fraction: &str,
        vowel: &functone_dsp::presets::sources::IpaVowelDefinition,
    ) -> String {
        let formants = (0..3)
            .map(|index| {
                format!(
                    "{{\"frequency_hz\":{},\"bandwidth_hz\":{},\"amplitude\":{}}}",
                    vowel.formant_hz[index],
                    IPA_VOWEL_BANDWIDTH_HZ[index],
                    IPA_VOWEL_RELATIVE_AMPLITUDES[index]
                )
            })
            .collect::<Vec<_>>()
            .join(",");
        format!("{{\"at_gate_fraction\":\"{fraction}\",\"formants\":[{formants}]}}")
    }

    #[test]
    fn defaults_hold_start_vowel_until_two_thirds_then_transition() {
        let args = [
            "presets".into(),
            "formant-curve".into(),
            "--from".into(),
            "source:ipa_vowel_script_a".into(),
            "--to".into(),
            "source:ipa_vowel_small_i".into(),
            "--json".into(),
        ];
        let options = parse_options(&args).unwrap();
        assert_eq!(options.start.to_string(), "2/3");
        assert_eq!(options.end.to_string(), "1/1");
        let json = curve_json(
            vowel(options.from).unwrap(),
            vowel(options.to).unwrap(),
            options.start,
            options.end,
        );
        assert_eq!(json.matches("at_gate_fraction").count(), 3);
        assert!(json.contains("\"at_gate_fraction\":\"2/3\""));
        assert!(json.contains("\"at_gate_fraction\":\"1/1\""));
    }

    #[test]
    fn zero_start_does_not_duplicate_first_point_and_rationals_normalize() {
        let args = [
            "presets".into(),
            "formant-curve".into(),
            "--from".into(),
            "source:ipa_vowel_script_a".into(),
            "--to".into(),
            "source:ipa_vowel_small_i".into(),
            "--transition-start".into(),
            "0/4".into(),
            "--transition-end".into(),
            "3/4".into(),
            "--json".into(),
        ];
        let options = parse_options(&args).unwrap();
        let json = curve_json(
            vowel(options.from).unwrap(),
            vowel(options.to).unwrap(),
            options.start,
            options.end,
        );
        assert_eq!(json.matches("at_gate_fraction").count(), 2);
        assert!(json.starts_with("[{\"at_gate_fraction\":\"0/1\""));
        assert!(json.contains("\"at_gate_fraction\":\"3/4\""));
    }

    #[test]
    fn every_ipa_pair_uses_shared_catalog_formant_data() {
        for from in IPA_VOWEL_CATALOG {
            assert_eq!(vowel(&format!("source:{}", from.preset_id)).unwrap(), &from);
            for to in IPA_VOWEL_CATALOG {
                let expected = format!(
                    "[{},{},{}]",
                    expected_point("0/1", &from),
                    expected_point("2/3", &from),
                    expected_point("1/1", &to)
                );
                assert_eq!(
                    curve_json(&from, &to, Rational::new(2, 3).unwrap(), Rational::one()),
                    expected
                );
            }
        }
    }

    #[test]
    fn rejects_invalid_ranges_and_option_shapes() {
        for (start, end) in [
            ("0/1", "0/1"),
            ("3/4", "1/2"),
            ("-1/4", "1/2"),
            ("0/1", "5/4"),
            ("1/2", "1/2"),
        ] {
            let args = [
                "presets".into(),
                "formant-curve".into(),
                "--from".into(),
                "source:ipa_vowel_script_a".into(),
                "--to".into(),
                "source:ipa_vowel_small_i".into(),
                "--transition-start".into(),
                start.into(),
                "--transition-end".into(),
                end.into(),
                "--json".into(),
            ];
            assert!(parse_options(&args).is_err(), "{start} -> {end}");
        }
        assert!(vowel("source:formant_vowel_a").is_err());
        assert!(vowel("source:does_not_exist").is_err());
    }
}
