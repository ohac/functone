const OPERATIONS: &[(&str, &str)] = &[
    ("noise", "Seeded mono noise source"),
    ("sine", "Fixed-frequency mono sine source"),
    ("oscillator", "Basic mono oscillator source"),
    ("harmonic_stack", "Additive harmonic source"),
    ("source_preset", "Typed source preset"),
    ("effect_preset", "Typed effect preset"),
    ("gm_instrument", "GM instrument source"),
    ("gm_percussion", "GM percussion source"),
    ("gain", "Static linear or dB amplitude gain"),
    ("mix_matrix", "Explicit channel mixing matrix"),
    ("pan_mono", "Equal-power mono-to-stereo pan"),
    (
        "stereo_balance",
        "Stereo attenuation balance without cross-mixing",
    ),
    ("biquad", "Biquad filter"),
    ("compressor", "Compressor"),
    ("limiter", "Sample-peak limiter"),
    ("delay", "Delay effect"),
    ("reverb", "Reverb effect"),
    ("fdn_reverb", "Feedback-delay-network reverb"),
    ("audio_pad", "Append exact digital-zero frames"),
];

pub(crate) fn run(args: &[String]) -> Result<(), String> {
    if args.iter().any(|value| value == "--help" || value == "-h") {
        println!(
            "List Project operations accepted by the Early CLI or inspect one operation.\nUsage: functone operations list [--json]\n       functone operations info OPERATION [--json]"
        );
        return Ok(());
    }
    match args.get(1).map(String::as_str) {
        Some("list") => {
            let json = args.get(2).is_some_and(|value| value == "--json");
            if args.len() > if json { 3 } else { 2 } || args.iter().skip(2).any(|v| v != "--json") {
                return Err("usage: functone operations list [--json]".into());
            }
            if json {
                let values = OPERATIONS
                    .iter()
                    .map(|(id, summary)| {
                        format!(
                            "{{\"id\":{},\"summary\":{},\"project_cli_supported\":true}}",
                            quote(id),
                            quote(summary)
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(",");
                println!("[{}]", values);
            } else {
                for (id, summary) in OPERATIONS {
                    println!("{id:20} {summary}");
                }
                println!(
                    "{} Project operations supported by this Early CLI subset.",
                    OPERATIONS.len()
                );
            }
            Ok(())
        }
        Some("info") => {
            let id = args
                .get(2)
                .ok_or("usage: functone operations info OPERATION [--json]")?;
            let json = args.get(3).is_some_and(|value| value == "--json");
            if args.len() > if json { 4 } else { 3 } || args.iter().skip(3).any(|v| v != "--json") {
                return Err("usage: functone operations info OPERATION [--json]".into());
            }
            let (_, summary) = OPERATIONS
                .iter()
                .find(|(candidate, _)| *candidate == id)
                .ok_or_else(|| {
                    format!("Operation `{id}` is not supported by the current Early CLI")
                })?;
            let (parameters_json, parameters, inputs, constraints, note_binding) = match id.as_str()
            {
                "gain" => (
                    "[{\"name\":\"gain\",\"type\":\"f64\",\"unit\":\"linear amplitude\",\"required\":false,\"default\":1.0},{\"name\":\"gain_db\",\"type\":\"f64\",\"unit\":\"dB\",\"required\":false,\"default\":null,\"range\":\"effective Q4.28 representable\",\"mutually_exclusive_with\":\"gain\"}]",
                    "gain: optional f64 linear multiplier (default 1); gain_db: optional finite f64 dB, mutually exclusive with gain",
                    "audio: Audio",
                    "Q4.28 checked conversion; frame extent preserved",
                    true,
                ),
                "pan_mono" => (
                    "[{\"name\":\"pan\",\"type\":\"f64\",\"unit\":\"pan position\",\"required\":false,\"default\":0.0,\"min\":-1.0,\"max\":1.0}]",
                    "pan: optional f64 in [-1,1] (default 0)",
                    "audio: mono Audio",
                    "Equal-power; -1 left, 0 center (-3.0103 dB/channel), +1 right; stereo output",
                    false,
                ),
                "stereo_balance" => (
                    "[{\"name\":\"balance\",\"type\":\"f64\",\"unit\":\"stereo balance\",\"required\":false,\"default\":0.0,\"min\":-1.0,\"max\":1.0}]",
                    "balance: optional f64 in [-1,1] (default 0)",
                    "audio: stereo Audio",
                    "No cross-mix; center is identity",
                    false,
                ),
                "mix_matrix" => (
                    "[{\"name\":\"matrix\",\"type\":\"array<array<f64>>\",\"required\":true,\"default\":null}]",
                    "matrix: required array<array<f64>>",
                    "audio: ordered variable-length Audio inputs",
                    "rows are outputs; columns span concatenated inputs",
                    false,
                ),
                "sine" | "oscillator" | "noise" | "harmonic_stack" | "source_preset"
                | "gm_instrument" | "gm_percussion" => (
                    "{\"schema_reference\":\"docs/OPERATION_CATALOG.md\"}",
                    "See docs/OPERATION_CATALOG.md for parameter schema and defaults",
                    "source: none; output: mono Audio",
                    "Sequence Voice Node supported where documented in EARLY_CLI.md",
                    true,
                ),
                "effect_preset" | "biquad" | "compressor" | "limiter" | "delay" | "reverb"
                | "fdn_reverb" => (
                    "{\"schema_reference\":\"docs/OPERATION_CATALOG.md\"}",
                    "See docs/OPERATION_CATALOG.md for parameter schema, units, ranges, and defaults",
                    "audio: Audio (Vocoder preset accepts two ordered inputs)",
                    "Channel and frame contracts are documented in OPERATION_CATALOG.md",
                    false,
                ),
                "audio_pad" => (
                    "[{\"name\":\"tail_frames\",\"type\":\"frame_count\",\"unit\":\"frames\",\"required\":true,\"default\":null,\"min\":0}]",
                    "tail_frames: required frame_count",
                    "audio: Audio",
                    "Appends digital-zero frames",
                    false,
                ),
                _ => (
                    "{\"schema_reference\":\"docs/OPERATION_CATALOG.md\"}",
                    "See docs/OPERATION_CATALOG.md",
                    "audio: Audio",
                    "See operation catalog",
                    false,
                ),
            };
            if json {
                println!(
                    "{{\"id\":{},\"summary\":{},\"parameters\":{},\"inputs\":{},\"outputs\":\"audio: Audio\",\"note_binding_supported\":{},\"constraints\":{},\"runtime_reproducibility\":{},\"early_cli_supported\":true}}",
                    quote(id),
                    quote(summary),
                    parameters_json,
                    quote(inputs),
                    note_binding,
                    quote(constraints),
                    quote(reproducibility(id))
                );
            } else {
                println!(
                    "{id}: {summary}\nParameters: {parameters}\nInputs: {inputs}\nOutputs: audio: Audio\nNote Binding: {}\nConstraints: {constraints}\nRuntime reproducibility: {}\nSupported by Early CLI Project reader/renderer: yes",
                    if note_binding {
                        "supported for applicable arguments"
                    } else {
                        "no"
                    },
                    reproducibility(id)
                );
            }
            Ok(())
        }
        _ => Err("usage: functone operations <list|info> [OPERATION] [--json]".into()),
    }
}

fn reproducibility(id: &str) -> &'static str {
    match id {
        "noise" | "gain" | "mix_matrix" | "pan_mono" | "stereo_balance" | "audio_pad" => "Exact",
        "sine" | "oscillator" | "harmonic_stack" | "biquad" | "compressor" | "limiter"
        | "delay" | "reverb" | "fdn_reverb" => "Pure",
        "source_preset" | "effect_preset" | "gm_instrument" | "gm_percussion" => "catalog-defined",
        _ => "catalog-defined",
    }
}

fn quote(value: &str) -> String {
    format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn supported_operation_ids_are_unique_and_include_authoring_sugar() {
        let mut ids = OPERATIONS.iter().map(|value| value.0).collect::<Vec<_>>();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), OPERATIONS.len());
        assert!(OPERATIONS.iter().any(|value| value.0 == "pan_mono"));
        assert!(OPERATIONS.iter().any(|value| value.0 == "stereo_balance"));
    }
}
