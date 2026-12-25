use crate::operation_descriptors::DESCRIPTORS;

const FEATURES: &[(&str, &str)] = &[
    ("rational_beats", "Rational beat positions and durations"),
    ("notes", "Notes with degree, Hertz, or GM percussion pitch"),
    (
        "pitch_tuning",
        "Equal-divisions octave tuning with 12 divisions; note-name authoring maps into degree values",
    ),
    (
        "sequence_instances",
        "Nested Sequences, Repeat, time/amplitude scale, and transpose",
    ),
    ("tempo_maps", "Piecewise-constant Rational BPM changes"),
    (
        "midi_smf_import",
        "SMF Format 0/1 PPQ notes and tempo; optional GM Program Change / Channel 10 percussion mapping and CC64 Sustain Pedal duration extension",
    ),
    (
        "midi_smf_project_export",
        "Export selected Early CLI Sequence Renderers and Tempo Map as deterministic SMF Format 1 without rendering audio",
    ),
    ("swing", "Per-instance Swing mapping"),
    ("amplitude_ramp", "Per-instance Note amplitude ramp"),
    (
        "drive_effects",
        "Early CLI `waveshaper` and `distortion` Operations reuse the existing Pure DSP; distortion is oversampled with a 128 MiB auxiliary-buffer ceiling",
    ),
    (
        "per_note_release_frames",
        "Optional positive frame-count Release override per authored Note; requires a Renderer Attack/Release Envelope pair",
    ),
    (
        "per_note_attack_frames",
        "Optional positive frame-count Attack override per authored Note; requires a Renderer Attack/Release Envelope pair",
    ),
    (
        "per_note_pitch_curve",
        "Optional Gate-relative rational frequency-ratio curve per Note for NoteField-following Sine, basic Oscillator, HarmonicStack, GM Program 39 Synth Bass 1, legacy formant_vowel_a/i/u/e/o, and 13 static ipa_vowel_* Source Presets; linear or step interpolation (linear by default), held through Release, maximum 256 points",
    ),
    (
        "midi_pitch_bend_import",
        "Opt-in SMF Format 0/1 Pitch Bend import as Step Pitch Curves; fixed ±2 semitone range; variable-pitch Notes require GM Program 39; RPN sensitivity changes are rejected",
    ),
    (
        "midi_expression_import",
        "Opt-in SMF Format 0/1 CC7 Channel Volume and CC11 Expression import as Gate-relative Step Amplitude Curves with initial unity gain and linear (CC7/127)*(CC11/127) scaling",
    ),
    (
        "per_note_formant_curve",
        "Optional Gate-relative rational Formant snapshots per Note for a Voice Graph containing exactly one formant_synth; Formant frequency is interpolated logarithmically, bandwidth and amplitude linearly, and the last snapshot is held through Release",
    ),
    (
        "per_note_amplitude_curve",
        "Optional Gate-relative rational nonnegative linear ControlGain curve per Note; applied after Voice Envelope and before Note Pan/Mix, held through Release, maximum 256 points",
    ),
    (
        "persistent_sequence_renderer_cache",
        "Opt-in Native CLI cache for eligible Sequence Renderer Q4.28 outputs; shared by full, Exact Range, Node Output and Stem rendering, with bounded LRU-style eviction and cache info/prune/clear commands",
    ),
    (
        "wasm_plugin_source",
        "Native Sequence Voice Graph Source execution from an explicit --plugin-bundle ID=PATH or a matching installed local Bundle; Bundle identity is reverified per use, requires plugin-wasmtime, uses per-Note mono instances, remains Impure, and skips persistent renderer cache; Plugin management works without plugin-wasmtime",
    ),
    (
        "formant_vowel_pitch_curve",
        "Pitch Curve changes Rosenberg glottal F0 for the five legacy Japanese vowels and 13 IPA-referenced static vowel Source Presets; preset formant frequencies and bandwidths stay fixed; external curve and Vibrato LFO cannot be combined",
    ),
    (
        "ipa_vowel_catalog",
        "13 static three-Formant IPA-category Source Presets; presets info --json exposes IPA symbol, F1-F3 reference centers, shared synthesis bandwidth/gain estimates, and data basis; compact adult-male-oriented reference, not language or dialect coverage",
    ),
    (
        "ipa_formant_curve_generator",
        "functone presets formant-curve generates existing per-note Formant Curve JSON from any two IPA Source Preset IDs using exact Gate-relative Rational fractions; it does not create or modify a Project",
    ),
    (
        "per_note_pan",
        "Fixed per-note Equal Power Pan for stereo Sequence renderers",
    ),
    ("gm_percussion", "GM percussion notes in Sequence renderers"),
    (
        "gm_instrument_model_versions",
        "Explicit GM Instrument model_version literal; version 1 preserves all legacy Programs, version 2 is available for Programs 25-29 and 33-35",
    ),
    (
        "one_shot_samples",
        "Project-relative PCM WAV one-shot placement",
    ),
    (
        "musical_timeline_inspection",
        "Read-only bounded Note occurrence queries by renderer, source Sequence, beat, seconds, or frames",
    ),
    (
        "time_domain_wav_analysis",
        "Read-only PCM16/PCM24 WAV peak, RMS, DC, stereo, window envelope, and silence-region analysis",
    ),
    (
        "spectral_wav_analysis",
        "Opt-in periodic-Hann bin power, fixed bands and peaks, spectral features, and interval spectrum with normalized-power total-variation flux",
    ),
    (
        "loudness_wav_analysis",
        "Opt-in mono/stereo K-weighted Integrated, Momentary and Short-term loudness on supported sample rates",
    ),
    (
        "true_peak_wav_analysis",
        "Opt-in per-channel sample peak and implementation-defined polyphase oversampled True Peak estimate",
    ),
    (
        "dag_node_output_render",
        "Render one selected top-level Audio Node Output from the original DAG with its required upstream dependencies",
    ),
    (
        "multi_output_node_tap_render",
        "Render up to 32 top-level Audio Node Taps in one request with shared Project preparation and Runtime Cache; outputs are not Solo Stems and are not guaranteed additive",
    ),
];

pub(crate) fn run(args: &[String]) -> Result<(), String> {
    let json = match args.get(1).map(String::as_str) {
        None => false,
        Some("--json") if args.len() == 2 => true,
        Some("--help" | "-h") if args.len() == 2 => {
            println!(
                "Describe currently supported CLI capabilities.\nUsage: functone capabilities [--json]"
            );
            return Ok(());
        }
        _ => return Err("usage: functone capabilities [--json]".into()),
    };
    if json {
        println!("{}", document());
    } else {
        println!(
            "Functone {} — Early CLI capabilities v1",
            env!("CARGO_PKG_VERSION")
        );
        println!("Project Format: v1 supported subset; JSON Schema Draft 2020-12.");
        println!(
            "Operations: {} (details: functone operations list / info ID)",
            DESCRIPTORS.len()
        );
        println!(
            "Presets: {} (filter/search: functone presets list; details: functone presets info ID)",
            crate::preset_catalog::total_count()
        );
        println!(
            "Discovery: schema project|graph|sequence; examples list|show ID; project inspect/references/timeline/edit/import-midi/export-midi (--gm enables GM mapping; --sustain applies CC64 duration extension)."
        );
        println!(
            "Authoring: init; validate; render; info; analyze; limits. Resource Profile defaults to standard."
        );
        println!(
            "Rendering: full WAV, Exact Range (full DSP render with selected-range PCM encoding), and preview range (effect history resets at range start)."
        );
        println!(
            "Persistent cache: `--cache-dir DIR [--cache-max-bytes N]` on full/Exact, Node Output, or Stem render; manage with `functone cache info|prune|clear`. Preview does not use it."
        );
        println!("Run `functone capabilities --json` for machine-readable details.");
    }
    Ok(())
}

fn document() -> String {
    let operations = DESCRIPTORS
        .iter()
        .map(|descriptor| format!("\"{}\"", descriptor.id))
        .collect::<Vec<_>>()
        .join(",");
    let features = FEATURES
        .iter()
        .map(|(id, description)| {
            format!(
                "{{\"id\":{},\"description\":{}}}",
                crate::main_json_string(id),
                crate::main_json_string(description)
            )
        })
        .collect::<Vec<_>>()
        .join(",");
    let (profile_names, profile_choices) = if cfg!(target_arch = "wasm32") {
        ("\"standard\",\"large\"", "standard|large")
    } else {
        (
            "\"standard\",\"large\",\"native_authoring\",\"native_longform\"",
            "standard|large|native_authoring|native_longform",
        )
    };
    let mut document = format!(
        "{{\"capabilities_version\":1,\"product\":{{\"name\":\"Functone\",\"version\":{}}},\"project_format\":{{\"supported_versions\":[1],\"scope\":\"Early CLI subset; see schema and validate\"}},\"operation_descriptor_version\":1,\"json_schema_dialect\":\"https://json-schema.org/draft/2020-12/schema\",\"operations\":{{\"count\":{},\"ids\":[{}],\"list\":\"functone operations list --json\",\"detail\":\"functone operations info OPERATION --json\"}},\"presets\":{{\"counts\":{},\"list\":\"functone presets list --json\",\"filter_options\":[\"--kind gm|percussion|source|effect\",\"--search TEXT\"],\"detail\":\"functone presets info ID --json\",\"preview\":\"functone presets preview ID\"}},\"musical_features\":[{}],\"audio\":{{\"sample_rate\":\"positive Project settings.sample_rate; Sample WAV rate must match\",\"channels\":\"mono/stereo WAV assets; graph/channel constraints apply\",\"wav_input\":[\"PCM16\",\"PCM24\"],\"wav_output\":[\"PCM16\",\"PCM24\"],\"analysis\":\"functone analyze FILE [--range START:END] [--window LENGTH] [--spectral [--spectral-features] [--spectral-window LENGTH [--spectral-detail compact|detailed]] --fft-size N --fft-hop N --spectrum-bins] [--loudness [--loudness-step LENGTH]] [--true-peak] [--json]; PCM16/PCM24 standalone WAV, no resampling; spectral, loudness, and true peak are opt-in; Loudness/True Peak rates: 44.1/48/88.2/96 kHz; Loudness mono/stereo only\",\"asset_constraints\":\"Project-relative WAV, optional SHA-256, mono/stereo, max 64 MiB per and total decoded assets\"}},\"rendering\":{{\"full\":true,\"json_summary\":\"functone render [FILE] [--json] [--stats]\",\"render_report_version\":1,\"node_output\":{{\"supported\":true,\"command\":\"functone render FILE --graph GRAPH --node NODE --port PORT -o WAV --json\",\"scope\":\"one top-level Audio output; maintains required upstream dependencies; not Solo Render\",\"preview\":false}},\"multi_output_stems\":{{\"supported\":true,\"command\":\"functone stems render FILE --request REQUEST.json --output-dir NEW_DIRECTORY [--range START:END] [--format pcm16|pcm24] [--profile {}] [--stats] --json\",\"max_stems\":32,\"request_max_bytes\":1048576,\"max_stem_id_ascii_bytes\":64,\"max_output_channel_frames\":64000000,\"max_output_wav_bytes\":268435456,\"preview\":false,\"semantics\":\"node_tap; not Solo Render or Mix Contribution; additive reconstruction not guaranteed\",\"manifest\":\"manifest.json; completion marker written last\",\"analysis\":{{\"supported\":true,\"command\":\"functone stems analyze DIR/manifest.json --output-dir NEW_DIRECTORY [--stem ID] [analysis options] --json\",\"render_opt_in\":\"stems render --analyze [--analysis-domain wav|internal|both]\",\"analysis_manifest\":\"analysis-manifest.json; completion marker\",\"max_manifest_bytes\":4194304,\"max_analysis_report_bytes\":33554432,\"max_analyzed_channel_frames\":64000000,\"max_spectral_work_estimate\":1000000000,\"max_explicit_spectrum_bins\":65536,\"internal_loudness_true_peak\":false}}}},\"exact_range\":{{\"supported\":true,\"method\":\"full DSP render, direct selected-range PCM encoding from Q4.28 output\",\"range\":\"half-open seconds or frame endpoints; ties-to-even\"}},\"preview_range\":{{\"supported\":true,\"range\":\"half-open seconds or frame endpoints; ties-to-even\",\"limitations\":\"composition effect history resets at range start; some unsupported configurations are rejected\"}},\"wav_statistics\":\"functone info [FILE] --stats [--json]; render --stats [--json]\"}},\"resources\":{{\"profiles\":[{}],\"default_profile\":\"standard\",\"limits_command\":\"functone limits [--profile {}] [--json]\",\"preflight\":\"validate performs resource estimation and reports resource_usage; successful preflight does not guarantee runtime DSP success\"}},\"discovery\":{{\"capabilities\":\"functone capabilities --json\",\"schemas\":\"functone schema list --json; functone schema project|graph|sequence|stem-request|stem-analysis-manifest\",\"examples\":\"functone examples list --json; functone examples show ID\",\"operations\":\"functone operations list --json\",\"presets\":\"functone presets list --json\",\"project_inspection\":\"functone project inspect [FILE] [--graph ID [--node ID] | --sequence ID] --json; functone project references [FILE] --sequence ID --json\",\"musical_timeline\":\"functone project timeline [FILE] [--range START:END | --beats START:END] [--renderer ID] [--sequence ID] [--all] --json\",\"midi_import\":\"functone project import-midi INPUT.mid [-o PROJECT.json] [--gm] [--sustain] [--pitch-bend] [--expression] [--sample-rate HZ] [--profile standard|large|native_authoring|native_longform] [--json]\",\"stem_rendering\":\"functone stems render FILE --request REQUEST.json --output-dir NEW_DIRECTORY [--analyze --analysis-domain wav|internal|both] --json; retrieve Request Schema with functone schema stem-request\",\"stem_analysis\":\"functone stems analyze DIR/manifest.json --output-dir NEW_DIRECTORY [--stem ID] [--range START:END] [analysis options] --json; Analysis Manifest Schema stem-analysis-manifest\",\"semantic_editing\":\"functone project edit FILE --edits REQUEST.json --dry-run --json; use --output NEW_FILE to save\"}},\"authoring\":{{\"init\":\"functone init [--template minimal|piano|jazz]\",\"validate\":\"functone validate [FILE]\",\"render\":\"functone render [FILE] [--json] [--stats]\",\"info\":\"functone project info [FILE] or functone info [WAV] --stats\",\"analyze\":\"functone analyze FILE [--range START:END] [--window LENGTH] [--spectral [--spectral-features] [--spectral-window LENGTH [--spectral-detail compact|detailed]] --fft-size N --fft-hop N --spectrum-bins] [--loudness [--loudness-step LENGTH]] [--true-peak] [--json]\",\"edit\":\"functone project edit FILE --edits REQUEST.json [--dry-run] --output NEW_FILE [--json]\",\"import_midi\":\"functone project import-midi INPUT.mid [-o PROJECT.json] [--gm] [--sustain] [--pitch-bend] [--expression] [--sample-rate HZ] [--profile standard|large|native_authoring|native_longform] [--json]\",\"stems\":\"functone stems render FILE --request REQUEST.json --output-dir NEW_DIRECTORY [--range START:END] [--format pcm16|pcm24] [--profile {}] [--stats] [--analyze --analysis-domain wav|internal|both] [--json]; functone stems analyze DIR/manifest.json --output-dir NEW_DIRECTORY [--stem ID] [analysis options] [--json]\"}},\"not_supported\":[\"complete M5.1 Project Format\",\"continuous tempo ramps\",\"sample rate conversion\",\"general automation\",\"arbitrary occurrence editing\",\"repeat occurrence splitting\",\"streaming DSP render\"]}}",
        crate::main_json_string(env!("CARGO_PKG_VERSION")),
        DESCRIPTORS.len(),
        operations,
        crate::preset_catalog::counts_json(),
        features,
        profile_choices,
        profile_names,
        profile_choices,
        profile_choices
    );
    document = document.replace(
        r#""midi_import":"functone project import-midi INPUT.mid [-o PROJECT.json] [--gm] [--sustain] [--pitch-bend] [--expression] [--sample-rate HZ] [--profile standard|large|native_authoring|native_longform] [--json]","stem_rendering""#,
        r#""midi_import":"functone project import-midi INPUT.mid [-o PROJECT.json] [--gm] [--sustain] [--pitch-bend] [--expression] [--sample-rate HZ] [--profile standard|large|native_authoring|native_longform] [--json]","midi_export":"functone project export-midi PROJECT.json [-o OUTPUT.mid] [--profile standard|large|native_authoring|native_longform] [--allow-time-quantization] [--allow-pitch-approximation] [--allow-lossy] [--json]","stem_rendering""#,
    );
    document = document.replace(
        r#""import_midi":"functone project import-midi INPUT.mid [-o PROJECT.json] [--gm] [--sustain] [--pitch-bend] [--expression] [--sample-rate HZ] [--profile standard|large|native_authoring|native_longform] [--json]","stems""#,
        r#""import_midi":"functone project import-midi INPUT.mid [-o PROJECT.json] [--gm] [--sustain] [--pitch-bend] [--expression] [--sample-rate HZ] [--profile standard|large|native_authoring|native_longform] [--json]","export_midi":"functone project export-midi PROJECT.json [-o OUTPUT.mid] [--profile standard|large|native_authoring|native_longform] [--allow-time-quantization] [--allow-pitch-approximation] [--allow-lossy] [--json]","stems""#,
    );
    document = document.replace(
        r#""presets":"functone presets list --json","project_inspection""#,
        r#""presets":"functone presets list --json","formant_curve":"functone presets formant-curve --from source:IPA_PRESET --to source:IPA_PRESET [--transition-start RATIONAL] [--transition-end RATIONAL] --json (defaults 2/3 to 1/1)","project_inspection""#,
    );
    document
}

#[cfg(test)]
mod tests {
    #[test]
    fn capabilities_derive_operation_and_preset_counts_from_catalogs() {
        let output = super::document();
        assert!(output.contains("\"count\":33"));
        assert!(output.contains("\"effect\":30"));
        assert!(output.contains("\"total\":231"));
        assert!(!output.contains("Draft 2020-12"));
        assert!(output.contains("draft/2020-12/schema"));
        assert!(output.contains("\"semantic_editing\""));
        assert!(output.contains("project edit FILE --edits REQUEST.json"));
        assert!(output.contains("functone project import-midi INPUT.mid"));
        assert!(output.contains("[--gm] [--sustain] [--pitch-bend] [--expression]"));
        assert!(output.contains("CC64 Sustain Pedal duration extension"));
        assert!(output.contains("functone project export-midi PROJECT.json"));
        assert!(output.contains("\"midi_export\":\"functone project export-midi"));
        assert!(output.contains("\"export_midi\":\"functone project export-midi"));
        assert!(output.contains("midi_smf_project_export"));
        assert!(output.contains("\"midi_smf_import\""));
        assert!(output.contains("\"ipa_formant_curve_generator\""));
        assert!(output.contains("functone presets formant-curve"));
        assert!(output.contains("\"time_domain_wav_analysis\""));
        assert!(output.contains("\"spectral_wav_analysis\""));
        assert!(!output.contains("FFT/spectral analysis"));
        assert!(output.contains("functone analyze FILE"));
        assert!(output.contains("\"dag_node_output_render\""));
        assert!(output.contains("--node NODE --port PORT"));
        if cfg!(target_arch = "wasm32") {
            assert!(output.contains("\"standard\",\"large\""));
            assert!(!output.contains("native_authoring"));
        } else {
            assert!(output.contains("\"native_authoring\""));
            assert!(output.contains("\"native_longform\""));
            assert!(output.contains("native_authoring"));
        }
    }
}
