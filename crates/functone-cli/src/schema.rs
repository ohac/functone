use crate::operation_descriptors::{DESCRIPTORS, DefaultSpec};

const PROJECT: &str = r##"{
  "$schema":"https://json-schema.org/draft/2020-12/schema",
  "$id":"https://functone.dev/schema/early-project-v1.json",
  "title":"Functone Early CLI Project Format v1 subset",
  "description":"Structural authoring schema for the currently supported offline CLI subset. Schema validity does not guarantee reference resolution, Preflight, resources, or successful rendering.",
  "type":"object",
  "required":["format_version","settings","graphs"],
  "properties":{
    "format_version":{"const":1},
    "metadata":{"$ref":"#/$defs/metadata"},
    "settings":{"type":"object","required":["sample_rate"],"properties":{"sample_rate":{"type":"integer","minimum":1,"maximum":4294967295}},"additionalProperties":false},
    "defaults":{"type":"object"},
    "tunings":{"type":"object","minProperties":1,"additionalProperties":{"$ref":"#/$defs/tuning"}},
    "tempo_maps":{"type":"object","minProperties":1,"additionalProperties":{"$ref":"#/$defs/tempoMap"}},
    "sequences":{"type":"object","minProperties":1,"additionalProperties":{"$ref":"#/$defs/sequence"}},
    "assets":{"type":"object","additionalProperties":{"$ref":"#/$defs/asset"}},
    "graphs":{"type":"object","minProperties":1,"additionalProperties":{"$ref":"#/$defs/graph"}},
    "targets":{"type":"object"}
  },
  "additionalProperties":false,
  "$defs":{
    "metadata":{"type":"object","properties":{"name":{"type":"string"},"description":{"type":"string"}},"additionalProperties":false},
    "rational":{"type":"string","pattern":"^-?[0-9]+/[1-9][0-9]*$","description":"Reduced or unreduced signed numerator/positive denominator string; arithmetic and overflow are checked by Reader."},
    "literal":{"type":"object","required":["kind","value"],"properties":{"kind":{"const":"literal"},"value":{}},"additionalProperties":false},
    "pitch":{"oneOf":[{"type":"object","required":["kind","value"],"properties":{"kind":{"const":"degree"},"value":{"type":"string","pattern":"^-?[0-9]+$"}},"additionalProperties":false},{"type":"object","required":["kind","value"],"properties":{"kind":{"const":"hertz"},"value":{"type":"number","exclusiveMinimum":0}},"additionalProperties":false},{"type":"object","required":["kind","value"],"properties":{"kind":{"const":"gm_percussion"},"value":{"type":"integer","minimum":35,"maximum":81}},"additionalProperties":false},{"type":"object","required":["kind","value"],"properties":{"kind":{"const":"note_name"},"value":{"type":"string","pattern":"^[A-Ga-g](#|b)?(-1|[0-9])$"}},"additionalProperties":false}]},
    "pitchCurvePoint":{"type":"object","required":["at_gate_fraction","ratio"],"properties":{"at_gate_fraction":{"$ref":"#/$defs/rational","description":"Gate-relative rational fraction in [0,1]; first point is 0 and positions must increase after frame conversion."},"ratio":{"type":"number","exclusiveMinimum":0,"description":"Positive finite multiplier for NoteField-frequency Sine, basic Oscillator, HarmonicStack, GM Program 39, or legacy formant_vowel_a/i/u/e/o and static ipa_vowel_* Source Presets; graph support and Nyquist safety are checked by validate."},"interpolation":{"type":"string","enum":["linear","step"],"default":"linear","description":"Interpolation from this point to the next; the last point is held."}},"additionalProperties":false},
    "formantCurvePoint":{"type":"object","required":["at_gate_fraction","formants"],"properties":{"at_gate_fraction":{"$ref":"#/$defs/rational","description":"Gate-relative rational fraction in [0,1]; first point is 0 and positions must remain distinct after ties-to-even frame conversion."},"formants":{"type":"array","minItems":1,"maxItems":32,"items":{"type":"object","required":["frequency_hz","bandwidth_hz","amplitude"],"properties":{"frequency_hz":{"type":"number","exclusiveMinimum":0},"bandwidth_hz":{"type":"number","exclusiveMinimum":0},"amplitude":{"type":"number"}},"additionalProperties":false}}},"additionalProperties":false},
    "amplitudeCurvePoint":{"type":"object","required":["at_gate_fraction","gain"],"properties":{"at_gate_fraction":{"$ref":"#/$defs/rational","description":"Gate-relative rational fraction in [0,1]; first point is 0 and positions must remain distinct after ties-to-even frame conversion."},"gain":{"type":"number","minimum":0,"description":"Finite nonnegative linear ControlGain multiplier. ControlGain has no project-level maximum; non-finite sample products are rejected."},"interpolation":{"type":"string","enum":["linear","step"],"default":"linear","description":"Interpolation from this point to the next; omitted means linear and the final gain is held through Release."}},"additionalProperties":false},
    "note":{"type":"object","required":["id","start","duration","gate","pitch","amplitude"],"properties":{"id":{"type":"string","minLength":1},"start":{"$ref":"#/$defs/rational"},"duration":{"$ref":"#/$defs/rational"},"gate":{"$ref":"#/$defs/rational"},"pitch":{"$ref":"#/$defs/pitch"},"amplitude":{"type":"number"},"pan":{"type":"number","minimum":-1,"maximum":1},"attack_frames":{"type":"string","pattern":"^[1-9][0-9]*$"},"release_frames":{"type":"string","pattern":"^[1-9][0-9]*$"},"pitch_curve":{"type":"array","minItems":1,"maxItems":256,"items":{"$ref":"#/$defs/pitchCurvePoint"}},"formant_curve":{"type":"array","minItems":1,"maxItems":256,"items":{"$ref":"#/$defs/formantCurvePoint"}},"amplitude_curve":{"type":"array","minItems":1,"maxItems":256,"items":{"$ref":"#/$defs/amplitudeCurvePoint"}}},"additionalProperties":false},
    "instance":{"type":"object","required":["id","sequence"],"properties":{"id":{"type":"string"},"sequence":{"type":"string"},"name":{"type":"string"},"description":{"type":"string"},"start":{"$ref":"#/$defs/rational"},"transpose":{"type":"string","pattern":"^-?[0-9]+$"},"time_scale":{"$ref":"#/$defs/rational"},"amplitude_scale":{"type":"number"},"repeat":{"type":"integer","minimum":1,"maximum":4294967295},"swing":{"type":"object","required":["subdivision","ratio"],"properties":{"subdivision":{"enum":["eighth","sixteenth"]},"ratio":{"$ref":"#/$defs/rational"}},"additionalProperties":false},"amplitude_ramp":{"type":"object","required":["start","end"],"properties":{"start":{"type":"number"},"end":{"type":"number"}},"additionalProperties":false}},"additionalProperties":false},
    "samplePlacement":{"type":"object","required":["asset","start"],"properties":{"asset":{"type":"string"},"start":{"$ref":"#/$defs/rational"}},"additionalProperties":false},
    "sequence":{"type":"object","required":["length"],"properties":{"name":{"type":"string"},"description":{"type":"string"},"defaults":{"type":"object"},"length":{"$ref":"#/$defs/rational"},"notes":{"type":"array","items":{"$ref":"#/$defs/note"},"maxItems":1024},"samples":{"type":"array","items":{"$ref":"#/$defs/samplePlacement"},"maxItems":1024},"instances":{"type":"array","items":{"$ref":"#/$defs/instance"},"maxItems":1024}},"additionalProperties":false},
    "tuning":{"type":"object","required":["kind","reference_hz","reference_degree","period_ratio","divisions"],"properties":{"kind":{"const":"equal_divisions"},"name":{"type":"string"},"description":{"type":"string"},"reference_hz":{"type":"number","exclusiveMinimum":0},"reference_degree":{"type":"string","pattern":"^-?[0-9]+$"},"period_ratio":{"type":"object","required":["kind","value"],"properties":{"kind":{"const":"rational"},"value":{"$ref":"#/$defs/rational"}},"additionalProperties":false},"divisions":{"const":12}},"additionalProperties":false},
    "tempoChange":{"type":"object","required":["at","bpm"],"properties":{"at":{"$ref":"#/$defs/rational"},"bpm":{"$ref":"#/$defs/rational"}},"additionalProperties":false},
    "tempoMap":{"type":"object","required":["base_bpm"],"properties":{"name":{"type":"string"},"description":{"type":"string"},"base_bpm":{"$ref":"#/$defs/rational"},"changes":{"type":"array","items":{"$ref":"#/$defs/tempoChange"}}},"additionalProperties":false},
    "asset":{"type":"object","required":["kind","path","format"],"properties":{"kind":{"const":"audio"},"name":{"type":"string"},"description":{"type":"string"},"path":{"type":"string","minLength":1},"format":{"const":"wav"},"file_hash":{"type":"string","pattern":"^[0-9a-fA-F]{64}$"}},"additionalProperties":false},
    "binding":{"oneOf":[{"$ref":"#/$defs/literal"},{"type":"object","required":["kind","parameter"],"properties":{"kind":{"const":"parameter"},"parameter":{"type":"string"}},"additionalProperties":false},{"type":"object","required":["kind","field"],"properties":{"kind":{"const":"note_field"},"field":{"type":"string"}},"additionalProperties":false},{"type":"object","required":["kind","value"],"properties":{"kind":{"const":"constant"},"value":{"type":"number"}},"additionalProperties":false},{"type":"object","required":["kind","node","port"],"properties":{"kind":{"const":"node_output"},"node":{"type":"string"},"port":{"type":"string"}},"additionalProperties":false}]},
    "primitiveParameterBinding":{"oneOf":[{"$ref":"#/$defs/literal"},{"type":"object","required":["kind","parameter"],"properties":{"kind":{"const":"parameter"},"parameter":{"type":"string"}},"additionalProperties":false}]},
    "nodeOutput":{"type":"object","required":["kind","node","port"],"properties":{"kind":{"const":"node_output"},"node":{"type":"string"},"port":{"const":"audio"}},"additionalProperties":false},
    "primitiveNode":{"oneOf":[__PRIMITIVE_NODE__]},
    "sequenceRenderer":{"type":"object","required":["kind","mode","sequence","tuning","tempo_map","output_channels","voice"],"properties":{"kind":{"const":"sequence_renderer"},"mode":{"const":"per_note"},"name":{"type":"string"},"description":{"type":"string"},"sequence":{"$ref":"#/$defs/literal"},"placement":{"$ref":"#/$defs/binding"},"tuning":{"$ref":"#/$defs/literal"},"tempo_map":{"$ref":"#/$defs/literal"},"tempo_origin":{"$ref":"#/$defs/binding"},"transpose":{"$ref":"#/$defs/binding"},"time_scale":{"$ref":"#/$defs/binding"},"amplitude_scale":{"$ref":"#/$defs/binding"},"repeat":{"$ref":"#/$defs/binding"},"output_channels":{"$ref":"#/$defs/literal"},"voice":{"type":"object","required":["graph","output","arguments","inputs"],"properties":{"graph":{"type":"string"},"output":{"type":"string"},"arguments":{"type":"object","additionalProperties":{"$ref":"#/$defs/binding"}},"inputs":{"type":"object"}},"additionalProperties":false}},"additionalProperties":false},
    "sampleRenderer":{"type":"object","required":["kind","sequence"],"properties":{"kind":{"const":"sample_renderer"},"name":{"type":"string"},"description":{"type":"string"},"sequence":{"type":"string"}},"additionalProperties":false},
    "node":{"oneOf":[{"$ref":"#/$defs/primitiveNode"},{"$ref":"#/$defs/sequenceRenderer"},{"$ref":"#/$defs/sampleRenderer"}]},
    "graphOutput":{"type":"object","required":["type","source"],"properties":{"type":{"type":"object","required":["kind"],"properties":{"kind":{"const":"audio"}},"additionalProperties":false},"source":{"$ref":"#/$defs/nodeOutput"}},"additionalProperties":false},
    "graph":{"type":"object","required":["nodes","outputs"],"properties":{"name":{"type":"string"},"description":{"type":"string"},"parameters":{"type":"object"},"inputs":{"type":"object"},"nodes":{"type":"object","minProperties":1,"additionalProperties":{"$ref":"#/$defs/node"}},"outputs":{"type":"object","minProperties":1,"additionalProperties":{"$ref":"#/$defs/graphOutput"}}},"additionalProperties":false}
  }
}"##;

const GRAPH: &str = r##"{
  "$schema":"https://json-schema.org/draft/2020-12/schema",
  "$id":"https://functone.dev/schema/early-graph-v1.json",
  "title":"Functone Early CLI Graph subset",
  "description":"Standalone Graph structure used by the Early CLI. Context-dependent binding and topology checks remain in validate.",
  "$ref":"#/$defs/graph",
  "$defs":{
    "literal":{"type":"object","required":["kind","value"],"properties":{"kind":{"const":"literal"},"value":{}},"additionalProperties":false},
    "binding":{"oneOf":[{"type":"object","required":["kind","value"],"properties":{"kind":{"const":"literal"},"value":{}},"additionalProperties":false},{"type":"object","required":["kind","parameter"],"properties":{"kind":{"const":"parameter"},"parameter":{"type":"string"}},"additionalProperties":false},{"type":"object","required":["kind","field"],"properties":{"kind":{"const":"note_field"},"field":{"type":"string"}},"additionalProperties":false},{"type":"object","required":["kind","node","port"],"properties":{"kind":{"const":"node_output"},"node":{"type":"string"},"port":{"type":"string"}},"additionalProperties":false}]},
    "primitiveParameterBinding":{"oneOf":[{"$ref":"#/$defs/binding/oneOf/0"},{"type":"object","required":["kind","parameter"],"properties":{"kind":{"const":"parameter"},"parameter":{"type":"string"}},"additionalProperties":false}]},
    "nodeOutput":{"type":"object","required":["kind","node","port"],"properties":{"kind":{"const":"node_output"},"node":{"type":"string"},"port":{"const":"audio"}},"additionalProperties":false},
    "primitive":{"oneOf":[__PRIMITIVE_NODE__]},
    "sequenceRenderer":{"type":"object","required":["kind","mode","sequence","tuning","tempo_map","output_channels","voice"],"properties":{"kind":{"const":"sequence_renderer"},"mode":{"const":"per_note"},"name":{"type":"string"},"description":{"type":"string"},"sequence":{"$ref":"#/$defs/literal"},"placement":{"$ref":"#/$defs/literal"},"tuning":{"$ref":"#/$defs/literal"},"tempo_map":{"$ref":"#/$defs/literal"},"tempo_origin":{"$ref":"#/$defs/literal"},"transpose":{"$ref":"#/$defs/literal"},"time_scale":{"$ref":"#/$defs/literal"},"amplitude_scale":{"$ref":"#/$defs/literal"},"repeat":{"$ref":"#/$defs/literal"},"output_channels":{"$ref":"#/$defs/literal"},"voice":{"type":"object","required":["graph","output","arguments","inputs"],"properties":{"graph":{"type":"string"},"output":{"type":"string"},"arguments":{"type":"object","additionalProperties":{"$ref":"#/$defs/binding"}},"inputs":{"type":"object"}},"additionalProperties":false}},"additionalProperties":false},
    "node":{"oneOf":[{"$ref":"#/$defs/primitive"},{"$ref":"#/$defs/sequenceRenderer"},{"type":"object","required":["kind","sequence"],"properties":{"kind":{"const":"sample_renderer"},"name":{"type":"string"},"description":{"type":"string"},"sequence":{"type":"string"}},"additionalProperties":false}]},
    "graphOutput":{"type":"object","required":["type","source"],"properties":{"type":{"type":"object","required":["kind"],"properties":{"kind":{"const":"audio"}},"additionalProperties":false},"source":{"$ref":"#/$defs/nodeOutput"}},"additionalProperties":false},
    "graph":{"type":"object","required":["nodes","outputs"],"properties":{"name":{"type":"string"},"description":{"type":"string"},"parameters":{"type":"object"},"inputs":{"type":"object"},"nodes":{"type":"object","minProperties":1,"additionalProperties":{"$ref":"#/$defs/node"}},"outputs":{"type":"object","minProperties":1,"additionalProperties":{"$ref":"#/$defs/graphOutput"}}},"additionalProperties":false}
  }
}"##;

const SEQUENCE: &str = r##"{
  "$schema":"https://json-schema.org/draft/2020-12/schema",
  "$id":"https://functone.dev/schema/early-sequence-v1.json",
  "title":"Functone Early CLI Sequence subset",
  "description":"Standalone Sequence authoring structure. Tempo mapping, reference resolution, instance expansion, and resource limits are checked by validate.",
  "$ref":"#/$defs/sequence",
  "$defs":{
    "rational":{"type":"string","pattern":"^-?[0-9]+/[1-9][0-9]*$"},
    "pitch":{"oneOf":[{"type":"object","required":["kind","value"],"properties":{"kind":{"const":"degree"},"value":{"type":"string","pattern":"^-?[0-9]+$"}},"additionalProperties":false},{"type":"object","required":["kind","value"],"properties":{"kind":{"const":"hertz"},"value":{"type":"number","exclusiveMinimum":0}},"additionalProperties":false},{"type":"object","required":["kind","value"],"properties":{"kind":{"const":"gm_percussion"},"value":{"type":"integer","minimum":35,"maximum":81}},"additionalProperties":false},{"type":"object","required":["kind","value"],"properties":{"kind":{"const":"note_name"},"value":{"type":"string","pattern":"^[A-Ga-g](#|b)?(-1|[0-9])$"}},"additionalProperties":false}]},
    "pitchCurvePoint":{"type":"object","required":["at_gate_fraction","ratio"],"properties":{"at_gate_fraction":{"$ref":"#/$defs/rational"},"ratio":{"type":"number","exclusiveMinimum":0,"description":"Positive finite multiplier; validate checks NoteField-frequency Sine, basic Oscillator, HarmonicStack, GM Program 39 Synth Bass 1, or legacy formant_vowel_a/i/u/e/o and static ipa_vowel_* Source Preset Voice support, Nyquist, and source-specific limits."},"interpolation":{"type":"string","enum":["linear","step"],"default":"linear","description":"Interpolation from this point to the next; omitted means linear; the last point is held."}},"additionalProperties":false},
    "formantCurvePoint":{"type":"object","required":["at_gate_fraction","formants"],"properties":{"at_gate_fraction":{"$ref":"#/$defs/rational"},"formants":{"type":"array","minItems":1,"maxItems":32,"items":{"type":"object","required":["frequency_hz","bandwidth_hz","amplitude"],"properties":{"frequency_hz":{"type":"number","exclusiveMinimum":0},"bandwidth_hz":{"type":"number","exclusiveMinimum":0},"amplitude":{"type":"number"}},"additionalProperties":false}}},"additionalProperties":false},
    "amplitudeCurvePoint":{"type":"object","required":["at_gate_fraction","gain"],"properties":{"at_gate_fraction":{"$ref":"#/$defs/rational","description":"Gate-relative rational fraction in [0,1]; first point is 0 and positions must remain distinct after ties-to-even frame conversion."},"gain":{"type":"number","minimum":0,"description":"Finite nonnegative linear ControlGain multiplier. ControlGain has no project-level maximum; non-finite sample products are rejected."},"interpolation":{"type":"string","enum":["linear","step"],"default":"linear","description":"Interpolation from this point to the next; omitted means linear and the final gain is held through Release."}},"additionalProperties":false},
    "note":{"type":"object","required":["id","start","duration","gate","pitch","amplitude"],"properties":{"id":{"type":"string"},"start":{"$ref":"#/$defs/rational"},"duration":{"$ref":"#/$defs/rational"},"gate":{"$ref":"#/$defs/rational"},"pitch":{"$ref":"#/$defs/pitch"},"amplitude":{"type":"number"},"pan":{"type":"number","minimum":-1,"maximum":1},"attack_frames":{"type":"string","pattern":"^[1-9][0-9]*$"},"release_frames":{"type":"string","pattern":"^[1-9][0-9]*$"},"pitch_curve":{"type":"array","minItems":1,"maxItems":256,"items":{"$ref":"#/$defs/pitchCurvePoint"}},"formant_curve":{"type":"array","minItems":1,"maxItems":256,"items":{"$ref":"#/$defs/formantCurvePoint"}},"amplitude_curve":{"type":"array","minItems":1,"maxItems":256,"items":{"$ref":"#/$defs/amplitudeCurvePoint"}}},"additionalProperties":false},
    "instance":{"type":"object","required":["id","sequence"],"properties":{"id":{"type":"string"},"sequence":{"type":"string"},"start":{"$ref":"#/$defs/rational"},"time_scale":{"$ref":"#/$defs/rational"},"transpose":{"type":"string"},"amplitude_scale":{"type":"number"},"repeat":{"type":"integer","minimum":1},"swing":{"type":"object","required":["subdivision","ratio"],"properties":{"subdivision":{"enum":["eighth","sixteenth"]},"ratio":{"$ref":"#/$defs/rational"}},"additionalProperties":false},"amplitude_ramp":{"type":"object","required":["start","end"],"properties":{"start":{"type":"number"},"end":{"type":"number"}},"additionalProperties":false}},"additionalProperties":false},
    "samplePlacement":{"type":"object","required":["asset","start"],"properties":{"asset":{"type":"string"},"start":{"$ref":"#/$defs/rational"}},"additionalProperties":false},
    "sequence":{"type":"object","required":["length"],"properties":{"name":{"type":"string"},"description":{"type":"string"},"defaults":{"type":"object"},"length":{"$ref":"#/$defs/rational"},"notes":{"type":"array","items":{"$ref":"#/$defs/note"},"maxItems":1024},"samples":{"type":"array","items":{"$ref":"#/$defs/samplePlacement"},"maxItems":1024},"instances":{"type":"array","items":{"$ref":"#/$defs/instance"},"maxItems":1024}},"additionalProperties":false}
  }
}"##;

const STEM_REQUEST: &str = r##"{
  "$schema":"https://json-schema.org/draft/2020-12/schema",
  "$id":"https://functone.dev/schema/stem-request-v1.json",
  "title":"Functone Stem Request v1",
  "description":"CLI-only request for observing top-level Audio Node Taps. This is not a Project Format definition, Solo Render, Mix Contribution, or a reconstruction guarantee.",
  "type":"object",
  "required":["stem_request_version","graph_id","stems"],
  "properties":{
    "stem_request_version":{"const":1},
    "graph_id":{"type":"string","minLength":1},
    "stems":{"type":"array","minItems":1,"maxItems":32,"items":{"type":"object","required":["id","node_id","port_id"],"properties":{"id":{"type":"string","pattern":"^[A-Za-z0-9_-]{1,64}$","description":"Must also avoid duplicate case-insensitive names and Windows reserved device names."},"node_id":{"type":"string","minLength":1},"port_id":{"type":"string","const":"audio"}},"additionalProperties":false}}
  },
  "additionalProperties":false,
  "examples":[{"stem_request_version":1,"graph_id":"main","stems":[{"id":"piano","node_id":"piano","port_id":"audio"},{"id":"bass","node_id":"bass","port_id":"audio"}]}]
}"##;

const STEM_ANALYSIS_MANIFEST: &str = r##"{
  "$schema":"https://json-schema.org/draft/2020-12/schema",
  "$id":"https://functone.dev/schema/stem-analysis-manifest-v1.json",
  "title":"Functone Stem Analysis Manifest v1",
  "description":"CLI-generated analysis artifact index. WAV-local frame coordinates remain local; timeline_mapping maps them to Node-local frames. It does not assert Stem-to-Mix contribution.",
  "type":"object",
  "required":["stem_analysis_manifest_version","source_stem_manifest_sha256","graph_id","analysis_domain","records","summary","diagnostics"],
  "properties":{
    "stem_analysis_manifest_version":{"const":1},
    "source_stem_manifest_sha256":{"type":"string","pattern":"^[0-9a-f]{64}$"},
    "source_project_sha256_recorded":{"type":"string","pattern":"^[0-9a-fA-F]{64}$"},
    "graph_id":{"type":"string"},
    "analysis_domain":{"enum":["pcm_wav","internal_q4_28","both"]},
    "analysis_settings":{"type":"object"},
    "stem_selection":{"type":"array","items":{"type":"string"}},
    "analysis_range":{},
    "timeline_mapping":{},
    "records":{"type":"array","items":{"type":"object","required":["stem_id","node_id","port_id","domain","source_wav_sha256","analysis_report_path","analysis_report_sha256","file_size_bytes","sample_rate","channels","frame_count","range","timeline_mapping"],"properties":{"stem_id":{"type":"string"},"node_id":{"type":"string"},"port_id":{"type":"string"},"domain":{"enum":["pcm_wav","internal_q4_28"]},"source_wav_sha256":{"type":["string","null"]},"analysis_report_path":{"type":"string"},"analysis_report_sha256":{"type":"string","pattern":"^[0-9a-f]{64}$"},"file_size_bytes":{"type":"integer","minimum":0},"sample_rate":{"type":"integer","minimum":1},"channels":{"type":"integer","minimum":1},"frame_count":{"type":"integer","minimum":1},"range":{"type":"object"},"timeline_mapping":{"type":"object"}},"additionalProperties":true}},
    "summary":{"type":"object"},
    "resource_summary":{"type":"object"},
    "diagnostics":{"type":"array"}
  },
  "additionalProperties":true
}"##;

pub(crate) fn run(args: &[String]) -> Result<(), String> {
    if args.iter().any(|value| value == "--help" || value == "-h") {
        println!(
            "Retrieve offline JSON Schema for the supported Early CLI subset.\nUsage: functone schema list [--json]\n       functone schema project|graph|sequence|stem-request|stem-analysis-manifest"
        );
        return Ok(());
    }
    match args.get(1).map(String::as_str) {
        Some("list") => {
            let json = args.get(2).is_some_and(|value| value == "--json");
            if args.len() > if json { 3 } else { 2 }
                || args.iter().skip(2).any(|value| value != "--json")
            {
                return Err("usage: functone schema list [--json]".into());
            }
            if json {
                println!(
                    "[{{\"id\":\"project\",\"purpose\":\"Supported Project root structure\",\"scope\":\"Early CLI subset; semantic checks require validate\"}},{{\"id\":\"graph\",\"purpose\":\"Graph structure\",\"scope\":\"Node and Port structure; topology and Context checks require validate\"}},{{\"id\":\"sequence\",\"purpose\":\"Sequence, Note, Sample placement, and Instance structure\",\"scope\":\"Tempo, reference, and resource checks require validate\"}},{{\"id\":\"stem-request\",\"purpose\":\"Versioned multi-output Node Tap render request\",\"scope\":\"CLI request only; strict semantic and path checks are applied at render time\"}},{{\"id\":\"stem-analysis-manifest\",\"purpose\":\"Generated Stem Analysis artifact index v1\",\"scope\":\"CLI output; report details are in referenced files\"}}]"
                );
            } else {
                println!("project  Supported Project Format v1 root (Early CLI subset)");
                println!("graph    Graph Node and Output structure");
                println!("sequence Sequence, Note, Sample placement, and Instance structure");
                println!("stem-request Versioned multi-output Node Tap request (CLI only)");
                println!("stem-analysis-manifest Generated Stem Analysis index (CLI output)");
                println!("Dialect: JSON Schema Draft 2020-12; schemas are embedded and offline.");
            }
            Ok(())
        }
        Some(
            id @ ("project" | "graph" | "sequence" | "stem-request" | "stem-analysis-manifest"),
        ) if args.len() == 2 => {
            print!("{}", schema(id));
            Ok(())
        }
        Some(id) => Err(format!(
            "unknown Schema `{id}`; choose project, graph, sequence, stem-request, or stem-analysis-manifest"
        )),
        None => {
            Err("usage: functone schema <list [--json]|project|graph|sequence|stem-request>".into())
        }
    }
}

fn schema(id: &str) -> String {
    if id == "stem-request" {
        return STEM_REQUEST.to_owned();
    }
    if id == "stem-analysis-manifest" {
        return STEM_ANALYSIS_MANIFEST.to_owned();
    }
    let operations = DESCRIPTORS
        .iter()
        .map(|descriptor| {
            let parameters = descriptor
                .parameters
                .iter()
                .map(|parameter| {
                    let (default_state, default_value, default_description) = match parameter.default {
                        DefaultSpec::None => ("none", "null", ""),
                        DefaultSpec::Fixed(value) => ("fixed", value, ""),
                        DefaultSpec::Contextual(description) => ("contextual", "null", description),
                        DefaultSpec::Conditional(description) => ("conditional", "null", description),
                    };
                    let minimum = parameter.minimum.map_or_else(|| "null".to_owned(), crate::main_json_string);
                    let maximum = parameter.maximum.map_or_else(|| "null".to_owned(), crate::main_json_string);
                    let enum_values = parameter.enum_values.iter().map(|value| crate::main_json_string(value)).collect::<Vec<_>>().join(",");
                    let required_contexts = if !parameter.required {
                        "[]".to_owned()
                    } else if matches!(parameter.default, DefaultSpec::Contextual(_)) {
                        "[\"graph\"]".to_owned()
                    } else {
                        format!(
                            "[{}]",
                            descriptor.contexts.iter().map(|context| crate::main_json_string(context)).collect::<Vec<_>>().join(",")
                        )
                    };
                    let value_schema = parameter_value_schema(parameter, &enum_values);
                    let mut accepted_values = vec![format!("{{\"type\":\"object\",\"required\":[\"kind\",\"value\"],\"properties\":{{\"kind\":{{\"const\":\"literal\"}},\"value\":{value_schema}}},\"additionalProperties\":false}}")];
                    if parameter.bindings.contains(&"voice_argument_parameter") {
                        accepted_values.push("{\"type\":\"object\",\"required\":[\"kind\",\"parameter\"],\"properties\":{\"kind\":{\"const\":\"parameter\"},\"parameter\":{\"type\":\"string\"}},\"additionalProperties\":false}".to_owned());
                    }
                    let parameter_schema = format!("{{\"oneOf\":[{}]}}", accepted_values.join(","));
                    format!(
                        "{}:{{\"allOf\":[{}],\"description\":{},\"x-functone-type\":{},\"x-functone-required\":{},\"x-functone-required-contexts\":{},\"x-functone-default-state\":{},\"x-functone-default-value\":{},\"x-functone-default-description\":{},\"x-functone-unit\":{},\"x-functone-minimum\":{},\"x-functone-minimum-inclusive\":{},\"x-functone-maximum\":{},\"x-functone-maximum-inclusive\":{},\"x-functone-enum-values\":[{}],\"x-functone-bindings\":[{}]}}",
                        crate::main_json_string(parameter.id),
                        parameter_schema,
                        crate::main_json_string(parameter.constraints),
                        crate::main_json_string(parameter.value_type),
                        parameter.required,
                        required_contexts,
                        crate::main_json_string(default_state),
                        default_value,
                        crate::main_json_string(default_description),
                        crate::main_json_string(parameter.unit),
                        minimum,
                        parameter.minimum_inclusive,
                        maximum,
                        parameter.maximum_inclusive,
                        enum_values,
                        parameter.bindings.iter().map(|binding| crate::main_json_string(binding)).collect::<Vec<_>>().join(",")
                    )
                })
                .collect::<Vec<_>>()
                .join(",");
            format!(
                "{{\"type\":\"object\",\"required\":[\"kind\",\"op\"],\"properties\":{{\"kind\":{{\"const\":\"primitive\"}},\"op\":{{\"const\":{}}},\"name\":{{\"type\":\"string\"}},\"description\":{{\"type\":\"string\"}},\"parameters\":{{\"type\":\"object\",\"properties\":{{{parameters}}},\"additionalProperties\":false}},\"inputs\":{{\"type\":\"object\"}}}},\"additionalProperties\":false}}",
                crate::main_json_string(descriptor.id)
            )
        })
        .collect::<Vec<_>>()
        .join(",");
    let raw = match id {
        "project" => PROJECT,
        "graph" => GRAPH,
        "sequence" => SEQUENCE,
        _ => unreachable!(),
    };
    raw.replace("__PRIMITIVE_NODE__", &operations)
}

fn parameter_value_schema(
    parameter: &crate::operation_descriptors::ParameterSpec,
    enums: &str,
) -> String {
    if !parameter.enum_values.is_empty() {
        return format!("{{\"enum\":[{enums}]}}");
    }
    match parameter.value_type {
        "f64" => {
            let minimum = parameter.minimum.and_then(|value| value.parse::<f64>().ok()).map_or_else(String::new, |value| format!(",\"{}\":{}", if parameter.minimum_inclusive { "minimum" } else { "exclusiveMinimum" }, value));
            let maximum = parameter.maximum.and_then(|value| value.parse::<f64>().ok()).map_or_else(String::new, |value| format!(",\"{}\":{}", if parameter.maximum_inclusive { "maximum" } else { "exclusiveMaximum" }, value));
            format!("{{\"type\":\"number\"{minimum}{maximum}}}")
        }
        "u32" => "{\"type\":\"integer\",\"minimum\":0,\"maximum\":4294967295}".to_owned(),
        "u64" => "{\"oneOf\":[{\"type\":\"integer\",\"minimum\":0},{\"type\":\"string\",\"pattern\":\"^[0-9]+$\"}]}".to_owned(),
        "frame_count" => "{\"oneOf\":[{\"type\":\"integer\",\"minimum\":0},{\"type\":\"string\",\"pattern\":\"^[0-9]+$\"}]}".to_owned(),
        "string" => "{\"type\":\"string\"}".to_owned(),
        "bool" => "{\"type\":\"boolean\"}".to_owned(),
        "array<array<f64>>" => "{\"type\":\"array\",\"minItems\":1,\"items\":{\"type\":\"array\",\"items\":{\"type\":\"number\"}}}".to_owned(),
        "rational" => "{\"type\":\"string\",\"pattern\":\"^-?[0-9]+/[1-9][0-9]*$\"}".to_owned(),
        "builtin/compressor_knee" => "{\"oneOf\":[{\"type\":\"object\",\"required\":[\"kind\"],\"properties\":{\"kind\":{\"const\":\"hard\"}},\"additionalProperties\":false},{\"type\":\"object\",\"required\":[\"kind\",\"width_db\"],\"properties\":{\"kind\":{\"const\":\"soft\"},\"width_db\":{\"type\":\"number\",\"exclusiveMinimum\":0}},\"additionalProperties\":false}]}".to_owned(),
        "array<builtin/formant_synth_keyframe>" => "{\"type\":\"array\",\"minItems\":1,\"maxItems\":256,\"items\":{\"type\":\"object\",\"required\":[\"at_frame\",\"formants\"],\"properties\":{\"at_frame\":{\"type\":\"string\",\"pattern\":\"^[0-9]+$\"},\"formants\":{\"type\":\"array\",\"minItems\":1,\"maxItems\":32,\"items\":{\"type\":\"object\",\"required\":[\"frequency_hz\",\"bandwidth_hz\",\"amplitude\"],\"properties\":{\"frequency_hz\":{\"type\":\"number\"},\"bandwidth_hz\":{\"type\":\"number\"},\"amplitude\":{\"type\":\"number\"}},\"additionalProperties\":false}}},\"additionalProperties\":false}}".to_owned(),
        _ => "{}".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn schemas_are_draft_2020_12_and_operation_ids_match_discovery() {
        let project = super::schema("project");
        assert!(project.contains("draft/2020-12/schema"));
        assert!(project.contains("\"formant_curve\""));
        assert!(project.contains("\"formantCurvePoint\""));
        assert!(project.contains("\"amplitude_curve\""));
        assert!(project.contains("\"amplitudeCurvePoint\""));
        assert!(super::schema("sequence").contains("\"formant_curve\""));
        assert!(super::schema("sequence").contains("\"amplitude_curve\""));
        for descriptor in crate::operation_descriptors::DESCRIPTORS {
            assert!(project.contains(&format!("\"{}\"", descriptor.id)));
        }
        for id in [
            "graph",
            "sequence",
            "stem-request",
            "stem-analysis-manifest",
        ] {
            assert!(super::schema(id).contains("draft/2020-12/schema"));
        }
    }
}
