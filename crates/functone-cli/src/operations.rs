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
                let values = crate::operation_descriptors::DESCRIPTORS
                    .iter()
                    .map(|operation| {
                        format!(
                            "{{\"id\":{},\"summary\":{},\"project_cli_supported\":true}}",
                            quote(operation.id),
                            quote(operation.summary)
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(",");
                println!("[{}]", values);
            } else {
                for operation in crate::operation_descriptors::DESCRIPTORS {
                    println!("{:20} {}", operation.id, operation.summary);
                }
                println!(
                    "{} Project operations supported by this Early CLI subset.",
                    crate::operation_descriptors::DESCRIPTORS.len()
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
            let descriptor = crate::operation_descriptors::get(id).ok_or_else(|| {
                format!("Operation `{id}` is not supported by the current Early CLI")
            })?;
            let summary = descriptor.summary;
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
                "plugin_source" => (
                    "{\"schema_reference\":\"docs/OPERATION_CATALOG.md\"}",
                    "plugin_id, plugin_version, module_sha256, sample_rate, channel_count, seed are required literals; frequency_hz, velocity and frames bind Note Fields",
                    "Sequence Renderer Voice Graph only; no Audio inputs; mono Source",
                    "Requires --plugin-bundle ID=PATH and the plugin-wasmtime feature; always Impure; per-Note instance; no Pitch/Formant Curves; Persistent Sequence Cache is skipped",
                    true,
                ),
                "sine" | "oscillator" | "noise" | "harmonic_stack" | "formant_synth"
                | "source_preset" | "gm_instrument" | "gm_percussion" => (
                    "{\"schema_reference\":\"docs/OPERATION_CATALOG.md\"}",
                    "See docs/OPERATION_CATALOG.md for parameter schema and defaults",
                    "source: none; output: mono Audio",
                    "Sequence Voice Node supported where documented in EARLY_CLI.md",
                    true,
                ),
                "stereo_fdn_reverb" => (
                    "{\"schema_reference\":\"docs/OPERATION_CATALOG.md\"}",
                    "decay_seconds, damping, size, mix, width, predelay_seconds: required finite f64; early_reflections_mix: optional finite f64 in [0,1], default 0; see OPERATION_CATALOG.md for ranges",
                    "audio: Mono or Stereo Audio",
                    "Always outputs Stereo, preserving input start frame and frame count; Width affects Wet Side only; deterministic fixed early taps are parallel to FDN and do not feed back; use audio_pad before it for a tail",
                    false,
                ),
                "wah" => (
                    "{\"schema_reference\":\"docs/OPERATION_CATALOG.md\"}",
                    "min_frequency_hz, max_frequency_hz, q, mix: required f64; position: required normalized Control in [0,1]",
                    "audio: Audio; position: Control",
                    "Position 0 is heel and 1 is toe; absolute frame Control; preserves channels and extent; 2 ms position smoothing",
                    false,
                ),
                "auto_wah" | "lfo_wah" => (
                    "{\"schema_reference\":\"docs/OPERATION_CATALOG.md\"}",
                    "See docs/OPERATION_CATALOG.md for Wah frequency, Q, mix, and control parameters",
                    "audio: Audio",
                    "Preserves channels and extent; no tail extension; 2 ms position smoothing",
                    false,
                ),
                "waveshaper" => (
                    "{\"schema_reference\":\"docs/OPERATION_CATALOG.md\"}",
                    "kind: tanh|cubic|hard_clip; drive: finite nonnegative linear f64; mix: f64 in [0,1]",
                    "audio: Audio",
                    "Preserves input channels and frame extent; un-oversampled and potentially aliased; no automatic gain compensation",
                    true,
                ),
                "distortion" => (
                    "{\"schema_reference\":\"docs/OPERATION_CATALOG.md\"}",
                    "kind: tanh|cubic|hard_clip; drive: finite nonnegative linear f64; tone/mix: [0,1]; oversample_factor: 1|2|4|8",
                    "audio: Audio",
                    "Preserves input channels and frame extent; shared 128 MiB auxiliary-buffer ceiling; no automatic gain compensation",
                    true,
                ),
                "guitar_amp" => (
                    "{\"schema_reference\":\"docs/OPERATION_CATALOG.md\"}",
                    "kind: clean|tanh|cubic|hard_clip; drive: [0,12]; bass/mid/treble: [-12,12] dB; master: [-24,12] dB; oversample_factor: 1|2|4|8 (Clean requires 1)",
                    "audio: Audio",
                    "Preserves channels and frame extent; Pure; no normalization, limiter, or automatic tail",
                    true,
                ),
                "guitar_cabinet" => (
                    "{\"schema_reference\":\"docs/OPERATION_CATALOG.md\"}",
                    "low_cut_hz, resonance_hz, resonance_gain_db, mid_hz, mid_gain_db, high_cut_hz: required f64; gains [-12,12] dB; frequencies below Nyquist",
                    "audio: Audio",
                    "Preserves channels and frame extent; Pure static Biquad approximation; no IR or automatic tail",
                    true,
                ),
                "effect_preset" | "biquad" | "compressor" | "limiter" | "delay"
                | "modulated_delay" | "reverb" | "fdn_reverb" => (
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
                    "{{\"id\":{},\"summary\":{},\"parameters\":{},\"inputs\":{},\"outputs\":\"audio: Audio\",\"note_binding_supported\":{},\"constraints\":{},\"runtime_reproducibility\":{},\"early_cli_supported\":true,\"descriptor\":{}}}",
                    quote(id),
                    quote(summary),
                    parameters_json,
                    quote(inputs),
                    note_binding,
                    quote(constraints),
                    quote(reproducibility(descriptor)),
                    crate::operation_descriptors::descriptor_json(descriptor)
                );
            } else {
                println!(
                    "{id}: {summary}\nParameters: {parameters}\nInputs: {inputs}\nOutputs: audio: Audio\nNote Binding: {}\nConstraints: {constraints}\nRuntime reproducibility: {}\nSupported by Early CLI Project reader/renderer: yes",
                    if note_binding {
                        "supported for applicable arguments"
                    } else {
                        "no"
                    },
                    reproducibility(descriptor)
                );
            }
            Ok(())
        }
        _ => Err("usage: functone operations <list|info> [OPERATION] [--json]".into()),
    }
}

fn reproducibility(descriptor: &crate::operation_descriptors::OperationDescriptor) -> &'static str {
    match descriptor.reproducibility {
        "catalog_defined" => "catalog-defined",
        class => class,
    }
}

fn quote(value: &str) -> String {
    format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
}

#[cfg(test)]
mod tests {
    #[test]
    fn supported_operation_ids_are_unique_and_include_authoring_sugar() {
        let mut ids = crate::operation_descriptors::DESCRIPTORS
            .iter()
            .map(|value| value.id)
            .collect::<Vec<_>>();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), crate::operation_descriptors::DESCRIPTORS.len());
        assert!(ids.contains(&"pan_mono"));
        assert!(ids.contains(&"stereo_balance"));
    }
}
