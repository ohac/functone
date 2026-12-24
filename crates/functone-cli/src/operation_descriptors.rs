//! Typed Discovery descriptors for the bounded Early CLI Operation subset.
//!
//! The Project crate intentionally has no Operation Registry yet. This CLI
//! descriptor is therefore the single source for `operations list` and
//! `operations info`; Project parsing/lowering stay explicit and are checked
//! against the runnable Node examples below.

#[derive(Clone, Copy)]
pub(crate) enum DefaultSpec {
    None,
    Fixed(&'static str),
    Contextual(&'static str),
    Conditional(&'static str),
}

#[derive(Clone, Copy)]
pub(crate) struct ParameterSpec {
    pub(crate) id: &'static str,
    pub(crate) value_type: &'static str,
    pub(crate) enum_values: &'static [&'static str],
    pub(crate) required: bool,
    pub(crate) default: DefaultSpec,
    pub(crate) unit: &'static str,
    pub(crate) minimum: Option<&'static str>,
    pub(crate) minimum_inclusive: bool,
    pub(crate) maximum: Option<&'static str>,
    pub(crate) maximum_inclusive: bool,
    pub(crate) constraints: &'static str,
    pub(crate) bindings: &'static [&'static str],
}

#[derive(Clone, Copy)]
pub(crate) struct PortSpec {
    pub(crate) id: &'static str,
    pub(crate) signal_type: &'static str,
    pub(crate) required: bool,
    pub(crate) multiple: bool,
    pub(crate) channels: &'static str,
    pub(crate) condition: &'static str,
    pub(crate) bindings: &'static [&'static str],
}

#[derive(Clone, Copy)]
pub(crate) struct OperationDescriptor {
    pub(crate) id: &'static str,
    pub(crate) name: &'static str,
    pub(crate) summary: &'static str,
    pub(crate) category: &'static str,
    pub(crate) contexts: &'static [&'static str],
    pub(crate) parameters: &'static [ParameterSpec],
    pub(crate) inputs: &'static [PortSpec],
    pub(crate) output_channels: &'static str,
    pub(crate) reproducibility: &'static str,
    pub(crate) reproducibility_note: &'static str,
    pub(crate) limitations: &'static [&'static str],
    /// A single Project `PrimitiveNodeDefinition`, not a complete Project.
    pub(crate) example_node: &'static str,
}

const LITERAL: &[&str] = &["literal"];
const VOICE_ARGUMENT: &[&str] = &["literal", "voice_argument_parameter"];
const VOICE_VALUES: &[&str] = &["literal", "voice_argument_parameter", "note_field"];
const VOICE_NUMERIC: &[&str] = &["literal", "voice_argument_parameter", "note_field"];
const NODE_OUTPUT: &[&str] = &["node_output"];
const CONSTANT_CONTROL: &[&str] = &["constant"];
const WAH_POSITION_BINDINGS: &[&str] = &["constant", "node_output"];
const NODE_OUTPUTS: &[&str] = &["ordered_node_output_array"];
const EFFECT_AUDIO_BINDINGS: &[&str] = &["node_output", "ordered_node_output_array"];

// This const constructor mirrors the complete serialized Parameter descriptor
// without introducing a second builder/schema abstraction.
#[allow(clippy::too_many_arguments)]
const fn parameter(
    id: &'static str,
    value_type: &'static str,
    enum_values: &'static [&'static str],
    required: bool,
    default: DefaultSpec,
    unit: &'static str,
    minimum: Option<&'static str>,
    minimum_inclusive: bool,
    maximum: Option<&'static str>,
    maximum_inclusive: bool,
    constraints: &'static str,
    bindings: &'static [&'static str],
) -> ParameterSpec {
    ParameterSpec {
        id,
        value_type,
        enum_values,
        required,
        default,
        unit,
        minimum,
        minimum_inclusive,
        maximum,
        maximum_inclusive,
        constraints,
        bindings,
    }
}

macro_rules! p {
    ($id:literal, $type:literal, $required:expr, $default:expr, $unit:literal, $constraints:literal, $bindings:expr) => {
        parameter(
            $id,
            $type,
            &[],
            $required,
            $default,
            $unit,
            None,
            false,
            None,
            false,
            $constraints,
            $bindings,
        )
    };
    ($id:literal, enum[$($choice:literal),+ $(,)?], $required:expr, $default:expr, $unit:literal, $constraints:literal, $bindings:expr) => {
        parameter(
            $id,
            "enum",
            &[$($choice),+],
            $required,
            $default,
            $unit,
            None,
            false,
            None,
            false,
            $constraints,
            $bindings,
        )
    };
}

macro_rules! pr {
    ($id:literal, $type:literal, $required:expr, $default:expr, $unit:literal, $min:literal, $min_inc:expr, $max:literal, $max_inc:expr, $constraints:literal, $bindings:expr) => {
        parameter(
            $id,
            $type,
            &[],
            $required,
            $default,
            $unit,
            Some($min),
            $min_inc,
            Some($max),
            $max_inc,
            $constraints,
            $bindings,
        )
    };
}

macro_rules! port {
    ($id:literal, $signal:literal, $required:expr, $multiple:expr, $channels:literal, $condition:literal, $bindings:expr) => {
        PortSpec {
            id: $id,
            signal_type: $signal,
            required: $required,
            multiple: $multiple,
            channels: $channels,
            condition: $condition,
            bindings: $bindings,
        }
    };
}

macro_rules! op {
    ($id:literal, $name:literal, $summary:literal, $category:literal, $contexts:expr, $parameters:expr, $inputs:expr, $channels:literal, $repro:literal, $repro_note:literal, $limitations:expr, $example:literal) => {
        OperationDescriptor {
            id: $id,
            name: $name,
            summary: $summary,
            category: $category,
            contexts: $contexts,
            parameters: $parameters,
            inputs: $inputs,
            output_channels: $channels,
            reproducibility: $repro,
            reproducibility_note: $repro_note,
            limitations: $limitations,
            example_node: $example,
        }
    };
}

const GRAPH: &[&str] = &["graph"];
const GRAPH_VOICE: &[&str] = &["graph", "sequence_voice"];

const NO_INPUTS: &[PortSpec] = &[];
const AUDIO_INPUT: &[PortSpec] = &[port!(
    "audio",
    "audio",
    false,
    true,
    "preserve_input",
    "always",
    NODE_OUTPUT
)];
const SINGLE_AUDIO_INPUT: &[PortSpec] = &[port!(
    "audio",
    "audio",
    true,
    false,
    "preserve_input",
    "always",
    NODE_OUTPUT
)];
const MIX_INPUT: &[PortSpec] = &[port!(
    "audio",
    "audio",
    true,
    true,
    "concatenated_input_channels",
    "ordered; matrix columns must equal flattened input channels",
    NODE_OUTPUTS
)];
const PAN_INPUT: &[PortSpec] = &[port!(
    "audio",
    "audio",
    true,
    false,
    "mono",
    "always",
    NODE_OUTPUT
)];
const STEREO_INPUT: &[PortSpec] = &[port!(
    "audio",
    "audio",
    true,
    false,
    "stereo",
    "always",
    NODE_OUTPUT
)];
const BIQUAD_INPUTS: &[PortSpec] = &[
    port!(
        "audio",
        "audio",
        true,
        false,
        "preserve_input",
        "always",
        NODE_OUTPUT
    ),
    port!(
        "frequency_hz",
        "control",
        true,
        false,
        "mono_control",
        "always",
        CONSTANT_CONTROL
    ),
    port!(
        "q",
        "control",
        false,
        false,
        "mono_control",
        "defaults to 0.7071067811865476",
        CONSTANT_CONTROL
    ),
    port!(
        "gain_db",
        "control",
        false,
        false,
        "mono_control",
        "defaults to 0.0",
        CONSTANT_CONTROL
    ),
    port!(
        "slope",
        "control",
        false,
        false,
        "mono_control",
        "defaults to 1.0",
        CONSTANT_CONTROL
    ),
];
const COMPRESSOR_INPUTS: &[PortSpec] = &[
    port!(
        "audio",
        "audio",
        true,
        false,
        "preserve_main_input",
        "always",
        NODE_OUTPUT
    ),
    port!(
        "sidechain",
        "audio",
        false,
        false,
        "any_audio_channels",
        "required iff external_sidechain=true; forbidden otherwise",
        NODE_OUTPUT
    ),
    port!(
        "threshold_dbfs",
        "control",
        true,
        false,
        "mono_control",
        "always",
        CONSTANT_CONTROL
    ),
    port!(
        "makeup_db",
        "control",
        false,
        false,
        "mono_control",
        "defaults to 0.0",
        CONSTANT_CONTROL
    ),
];

pub(crate) const DESCRIPTORS: &[OperationDescriptor] = &[
    op!(
        "noise",
        "Seeded Noise",
        "Seeded mono noise source",
        "source",
        GRAPH,
        &[
            p!(
                "seed",
                "u64",
                true,
                DefaultSpec::None,
                "decimal string",
                "Explicit deterministic SplitMix64 seed",
                LITERAL
            ),
            p!(
                "frames",
                "frame_count",
                true,
                DefaultSpec::None,
                "frames",
                "Bounded by selected Resource Profile",
                LITERAL
            ),
        ],
        NO_INPUTS,
        "mono",
        "Exact",
        "Explicit seed; no implicit entropy.",
        &[
            "No input ports.",
            "Project sample rate does not affect the current white-noise generator.",
            "Not accepted inside Sequence Voice Graphs."
        ],
        r#"{"kind":"primitive","op":"noise","parameters":{"seed":{"kind":"literal","value":"7"},"frames":{"kind":"literal","value":"4800"}},"inputs":{}}"#
    ),
    op!(
        "sine",
        "Sine",
        "Fixed-frequency mono sine source",
        "synthesis",
        GRAPH_VOICE,
        &[
            p!(
                "frequency_hz",
                "f64",
                true,
                DefaultSpec::None,
                "Hz",
                "Finite; 0 <= frequency_hz < sample_rate / 2",
                VOICE_NUMERIC
            ),
            p!(
                "amplitude",
                "f64",
                false,
                DefaultSpec::Fixed("1.0"),
                "linear amplitude",
                "Checked Q4.28 Sample range",
                VOICE_NUMERIC
            ),
            p!(
                "frames",
                "frame_count",
                true,
                DefaultSpec::None,
                "frames",
                "Voice extent must match planned Voice frames",
                VOICE_NUMERIC
            ),
            p!(
                "phase_cycles",
                "f64",
                false,
                DefaultSpec::Fixed("0.0"),
                "cycles",
                "Finite",
                LITERAL
            ),
        ],
        NO_INPUTS,
        "mono",
        "Pure",
        "Frequency and phase enter through f64; same-environment repeat is deterministic.",
        &[
            "No input ports.",
            "Voice NoteFields are supported for frequency_hz, amplitude and frames only.",
            "Graph-node parameter references are not accepted in this bounded CLI subset."
        ],
        r#"{"kind":"primitive","op":"sine","parameters":{"frequency_hz":{"kind":"literal","value":440.0},"amplitude":{"kind":"literal","value":0.4},"frames":{"kind":"literal","value":"4800"}},"inputs":{}}"#
    ),
    op!(
        "oscillator",
        "Basic Oscillator",
        "Basic mono oscillator source",
        "synthesis",
        GRAPH_VOICE,
        &[
            p!("waveform", enum["triangle","square","sawtooth","pulse"], true, DefaultSpec::None, "waveform", "Literal enum only", LITERAL),
            p!(
                "frequency_hz",
                "f64",
                true,
                DefaultSpec::None,
                "Hz",
                "Finite positive value below Nyquist and representable Q32.32 phase step",
                VOICE_NUMERIC
            ),
            p!(
                "amplitude",
                "f64",
                false,
                DefaultSpec::Fixed("1.0"),
                "linear amplitude",
                "Checked Q4.28 Sample range",
                VOICE_NUMERIC
            ),
            p!(
                "frames",
                "frame_count",
                true,
                DefaultSpec::None,
                "frames",
                "Voice extent must match planned Voice frames",
                VOICE_NUMERIC
            ),
            p!(
                "phase_cycles",
                "f64",
                false,
                DefaultSpec::Fixed("0.0"),
                "cycles",
                "Finite; literal only",
                LITERAL
            ),
            p!(
                "duty_cycle",
                "f64",
                false,
                DefaultSpec::Conditional("0.5 when waveform is pulse"),
                "ratio",
                "Pulse only; 0 < duty_cycle < 1 after Q0.32 conversion",
                LITERAL
            ),
        ],
        NO_INPUTS,
        "mono",
        "Pure",
        "Frequency conversion starts from f64; phase loop uses integer arithmetic.",
        &[
            "No band-limiting; discontinuous waveforms may alias.",
            "Only frequency_hz, amplitude and frames accept Sequence Voice NoteFields.",
            "phase_cycles and duty_cycle are literal-only; duty_cycle is meaningful only for pulse."
        ],
        r#"{"kind":"primitive","op":"oscillator","parameters":{"waveform":{"kind":"literal","value":"pulse"},"frequency_hz":{"kind":"literal","value":440.0},"amplitude":{"kind":"literal","value":0.4},"frames":{"kind":"literal","value":"4800"},"duty_cycle":{"kind":"literal","value":0.25}},"inputs":{}}"#
    ),
    op!(
        "harmonic_stack",
        "Harmonic Stack",
        "Additive harmonic source",
        "synthesis",
        GRAPH_VOICE,
        &[
            p!(
                "frequency_hz",
                "f64",
                true,
                DefaultSpec::None,
                "Hz",
                "Finite; 0 < value < Nyquist",
                VOICE_NUMERIC
            ),
            p!(
                "partials",
                "u32",
                true,
                DefaultSpec::None,
                "partials",
                "Literal only; 1..=64 in Early CLI",
                LITERAL
            ),
            p!(
                "rolloff",
                "f64",
                true,
                DefaultSpec::None,
                "power",
                "Finite and nonnegative",
                LITERAL
            ),
            p!(
                "decay_rate_per_second",
                "f64",
                true,
                DefaultSpec::None,
                "1/second",
                "Finite and nonnegative",
                LITERAL
            ),
            p!(
                "amplitude",
                "f64",
                true,
                DefaultSpec::None,
                "linear amplitude",
                "Checked Q4.28 Sample range",
                VOICE_NUMERIC
            ),
            p!(
                "phase_cycles",
                "f64",
                true,
                DefaultSpec::None,
                "cycles",
                "Finite",
                LITERAL
            ),
            p!(
                "frames",
                "frame_count",
                true,
                DefaultSpec::None,
                "frames",
                "At most 8,000,000 and bounded by profile",
                VOICE_NUMERIC
            ),
        ],
        NO_INPUTS,
        "mono",
        "Pure",
        "f64 frequency/phase/decay inputs; deterministic within the same environment.",
        &[
            "No input ports.",
            "Sequence Voice bindings are supported for frequency_hz, amplitude and frames only.",
            "Project partial-frame work is bounded by Resource Profile."
        ],
        r#"{"kind":"primitive","op":"harmonic_stack","parameters":{"frequency_hz":{"kind":"literal","value":220.0},"partials":{"kind":"literal","value":16},"rolloff":{"kind":"literal","value":1.0},"decay_rate_per_second":{"kind":"literal","value":0.0},"amplitude":{"kind":"literal","value":0.3},"phase_cycles":{"kind":"literal","value":0.0},"frames":{"kind":"literal","value":"4800"}},"inputs":{}}"#
    ),
    op!(
        "formant_synth",
        "Formant Synth",
        "Rosenberg glottal source and time-varying formant resonators",
        "synthesis",
        GRAPH_VOICE,
        &[
            p!(
                "frequency_hz",
                "f64",
                true,
                DefaultSpec::None,
                "Hz",
                "Finite; 0 < value < Nyquist",
                VOICE_NUMERIC
            ),
            p!(
                "amplitude",
                "f64",
                true,
                DefaultSpec::None,
                "linear amplitude",
                "Checked Q4.28 Sample range",
                VOICE_NUMERIC
            ),
            p!(
                "open_quotient",
                "f64",
                true,
                DefaultSpec::None,
                "ratio",
                "0 < value <= 1",
                LITERAL
            ),
            p!(
                "skew",
                "f64",
                true,
                DefaultSpec::None,
                "ratio",
                "0 < value < 1",
                LITERAL
            ),
            p!(
                "frames",
                "frame_count",
                true,
                DefaultSpec::None,
                "frames",
                "Voice NoteField binding may follow Gate; bounded by Resource Profile",
                VOICE_NUMERIC
            ),
            p!(
                "keyframes",
                "array<builtin/formant_synth_keyframe>",
                true,
                DefaultSpec::None,
                "Frame-positioned Formant arrays",
                "1..=256 keyframes; each has 1..=32 Formants; first at_frame is 0; later positions strictly increase; constant Formant count",
                LITERAL
            ),
            p!(
                "vibrato_rate_hz",
                "f64",
                true,
                DefaultSpec::None,
                "Hz",
                "Finite and nonnegative",
                LITERAL
            ),
            p!(
                "vibrato_depth",
                "f64",
                true,
                DefaultSpec::None,
                "ratio",
                "0 <= depth < 1",
                LITERAL
            ),
        ],
        NO_INPUTS,
        "mono",
        "Pure",
        "Uses the existing FormantSynth DSP; deterministic within the same environment.",
        &[
            "Formant keyframe at_frame is a decimal string and is relative to Voice start.",
            "Frequency, bandwidth and amplitude are validated by the FormantSynth contract; interpolation is log-frequency and linear bandwidth/gain.",
            "Sequence Voice bindings are supported for frequency_hz, amplitude and frames; keyframes and synthesis shape values are literal-only.",
            "Pitch Curve changes glottal F0; it does not shift formants. An active Vibrato LFO cannot be combined with a Note Pitch Curve.",
            "Work is bounded by the formant_frames Resource Profile budget (frames times Formant count)."
        ],
        r#"{"kind":"primitive","op":"formant_synth","parameters":{"frequency_hz":{"kind":"literal","value":120.0},"amplitude":{"kind":"literal","value":0.15},"open_quotient":{"kind":"literal","value":0.6},"skew":{"kind":"literal","value":0.7},"frames":{"kind":"literal","value":"4800"},"keyframes":{"kind":"literal","value":[{"at_frame":"0","formants":[{"frequency_hz":730.0,"bandwidth_hz":80.0,"amplitude":0.8},{"frequency_hz":1090.0,"bandwidth_hz":120.0,"amplitude":0.5}]}]},"vibrato_rate_hz":{"kind":"literal","value":0.0},"vibrato_depth":{"kind":"literal","value":0.0}},"inputs":{}}"#
    ),
    op!(
        "plugin_source",
        "WASM Plugin Source",
        "Explicitly authorized external WASM Source in a Sequence Voice Graph",
        "plugin_source",
        GRAPH_VOICE,
        &[
            p!(
                "plugin_id",
                "string",
                true,
                DefaultSpec::None,
                "stable Plugin ID",
                "Must match an explicitly supplied --plugin-bundle ID=PATH",
                LITERAL
            ),
            p!(
                "plugin_version",
                "string",
                true,
                DefaultSpec::None,
                "Plugin package version",
                "Must exactly match the authorized bundle Manifest",
                LITERAL
            ),
            p!(
                "module_sha256",
                "string",
                true,
                DefaultSpec::None,
                "lowercase or uppercase SHA-256",
                "Must match the authorized WASM Module bytes",
                LITERAL
            ),
            p!(
                "sample_rate",
                "u32",
                true,
                DefaultSpec::None,
                "Hz",
                "Must match Project Sample Rate",
                LITERAL
            ),
            p!(
                "channel_count",
                "u32",
                true,
                DefaultSpec::None,
                "channels",
                "MP13b requires exactly 1",
                LITERAL
            ),
            p!(
                "seed",
                "u64",
                true,
                DefaultSpec::None,
                "seed",
                "Explicit literal forwarded to every per-Note Plugin Instance",
                LITERAL
            ),
            p!(
                "frequency_hz",
                "f64",
                true,
                DefaultSpec::None,
                "Hz",
                "Must bind NoteField frequency_hz and remain below Nyquist",
                VOICE_NUMERIC
            ),
            p!(
                "velocity",
                "f64",
                true,
                DefaultSpec::None,
                "normalized velocity",
                "Must bind NoteField amplitude; resolved Note amplitude is passed once as Plugin velocity",
                VOICE_NUMERIC
            ),
            p!(
                "frames",
                "frame_count",
                true,
                DefaultSpec::None,
                "frames",
                "Must bind NoteField gate_frames; Host extends output through the existing Voice Envelope extent",
                VOICE_NUMERIC
            ),
        ],
        NO_INPUTS,
        "mono",
        "Impure",
        "The Manifest reproducibility declaration is not trusted; MP13b Plugin Sources are always Impure and are never stored in the Persistent Sequence Renderer Cache.",
        &[
            "Sequence Renderer Voice Graph only; Project identity fields are literals and require an explicit CLI bundle authorization.",
            "One Plugin Instance is created per Note and processed in consecutive blocks of at most 4096 frames.",
            "Mono output only. Pitch and Formant Curves, Plugin Parameters, audio inputs, and other channel counts are unsupported.",
            "Validation verifies the authorized bundle and resource plan without instantiating or processing Plugin DSP.",
            "Note amplitude after renderer scales is passed as normalized Plugin velocity and is not multiplied a second time by the Host."
        ],
        r#"{"kind":"primitive","op":"plugin_source","parameters":{"plugin_id":{"kind":"literal","value":"org.functone.test-sine"},"plugin_version":{"kind":"literal","value":"1.0.0"},"module_sha256":{"kind":"literal","value":"911bdb383bf0882b989e98713cf7a7931da38c3a52b8c09f1afa117de874c6eb"},"sample_rate":{"kind":"literal","value":48000},"channel_count":{"kind":"literal","value":1},"seed":{"kind":"literal","value":"13"},"frequency_hz":{"kind":"note_field","field":"frequency_hz"},"velocity":{"kind":"note_field","field":"amplitude"},"frames":{"kind":"note_field","field":"gate_frames"}},"inputs":{}}"#
    ),
    op!(
        "source_preset",
        "Source Preset",
        "Typed source preset",
        "preset_source",
        GRAPH_VOICE,
        &[
            p!(
                "preset_id",
                "string",
                true,
                DefaultSpec::None,
                "stable source preset ID",
                "One of the IDs returned by presets list --kind source; source preset info may include IPA vowel formant reference data",
                LITERAL
            ),
            p!(
                "frequency_hz",
                "f64",
                true,
                DefaultSpec::None,
                "Hz",
                "Finite; preset-specific runtime validation applies",
                VOICE_NUMERIC
            ),
            p!(
                "frames",
                "frame_count",
                true,
                DefaultSpec::None,
                "frames",
                "Bounded by profile; Voice extent must match",
                VOICE_NUMERIC
            ),
        ],
        NO_INPUTS,
        "mono",
        "catalog_defined",
        "Selected preset implementation is Pure/deterministic for this source revision; see Preset info.",
        &[
            "No input ports.",
            "Preset internals cannot be overridden.",
            "Sequence Voice NoteFields are supported for frequency_hz and frames."
        ],
        r#"{"kind":"primitive","op":"source_preset","parameters":{"preset_id":{"kind":"literal","value":"karplus_nylon"},"frequency_hz":{"kind":"literal","value":220.0},"frames":{"kind":"literal","value":"4800"}},"inputs":{}}"#
    ),
    op!(
        "effect_preset",
        "Effect Preset",
        "Typed effect preset",
        "preset_effect",
        GRAPH_VOICE,
        &[p!(
            "preset_id",
            "string",
            true,
            DefaultSpec::None,
            "stable effect preset ID",
            "Stable effect preset ID returned by presets list --kind effect",
            LITERAL
        ),],
        &[port!(
            "audio",
            "audio",
            true,
            false,
            "preserve_effect_output",
            "Vocoder preset requires exactly two ordered inputs",
            EFFECT_AUDIO_BINDINGS
        )],
        "catalog_defined_effect_contract",
        "catalog_defined",
        "Selected preset operation defines Pure/determinism for this source revision; see Preset info.",
        &[
            "Preset internals cannot be overridden.",
            "Vocoder requires two ordered Audio inputs; other presets require one. Stereo FDN effect presets accept Mono or Stereo and always output Stereo.",
            "Sequence Voice context uses the same preset-specific input arity."
        ],
        r#"{"kind":"primitive","op":"effect_preset","parameters":{"preset_id":{"kind":"literal","value":"reverb_small_room"}},"inputs":{"audio":{"kind":"node_output","node":"mono_source","port":"audio"}}}"#
    ),
    op!(
        "gm_instrument",
        "GM Instrument",
        "GM instrument source",
        "preset_source",
        GRAPH_VOICE,
        &[
            p!(
                "program_number",
                "u32",
                true,
                DefaultSpec::None,
                "GM1 1-based program",
                "1..=128; literal in Sequence Voice",
                LITERAL
            ),
            p!(
                "model_version",
                "u32",
                false,
                DefaultSpec::Fixed("1"),
                "synthesis implementation version",
                "Version 1 preserves the original Program; version 2 is implemented for GM Programs 25-29 and 33-35",
                LITERAL
            ),
            p!(
                "frequency_hz",
                "f64",
                true,
                DefaultSpec::None,
                "Hz",
                "Finite; 0 < value < Nyquist",
                VOICE_NUMERIC
            ),
            pr!(
                "velocity",
                "f64",
                true,
                DefaultSpec::Contextual("Sequence Voice uses current Note amplitude when omitted"),
                "normalized intensity",
                "0",
                true,
                "1",
                true,
                "Graph context requires this; Sequence Voice may omit to use Note amplitude",
                VOICE_NUMERIC
            ),
            p!(
                "frames",
                "frame_count",
                true,
                DefaultSpec::Contextual("Sequence Voice uses planned Voice extent when omitted"),
                "frames",
                "Positive and bounded by profile",
                VOICE_NUMERIC
            ),
        ],
        NO_INPUTS,
        "mono",
        "catalog_defined",
        "Typed preset synthesis is deterministic for this source revision; not cross-revision pinned.",
        &[
            "No input ports.",
            "Program number is one-based and literal-selected.",
            "In Sequence Voice, omitted velocity uses Note amplitude and omitted frames use the planned Voice extent."
        ],
        r#"{"kind":"primitive","op":"gm_instrument","parameters":{"program_number":{"kind":"literal","value":1},"frequency_hz":{"kind":"literal","value":440.0},"velocity":{"kind":"literal","value":0.6},"frames":{"kind":"literal","value":"4800"}},"inputs":{}}"#
    ),
    op!(
        "gm_percussion",
        "GM Percussion",
        "GM percussion source",
        "preset_source",
        GRAPH_VOICE,
        &[
            p!(
                "note_number",
                "u32",
                true,
                DefaultSpec::None,
                "GM drum note number",
                "35..=81; may bind to gm_percussion_note_number NoteField in Sequence Voice",
                VOICE_VALUES
            ),
            pr!(
                "velocity",
                "f64",
                true,
                DefaultSpec::Contextual("Sequence Voice uses current Note amplitude when omitted"),
                "normalized intensity",
                "0",
                true,
                "1",
                true,
                "Graph context requires this; Sequence Voice may omit to use Note amplitude",
                VOICE_NUMERIC
            ),
            p!(
                "frames",
                "frame_count",
                true,
                DefaultSpec::Contextual("Sequence Voice uses planned Voice extent when omitted"),
                "frames",
                "Positive and bounded by profile",
                VOICE_NUMERIC
            ),
        ],
        NO_INPUTS,
        "mono",
        "catalog_defined",
        "Typed preset synthesis is deterministic for this source revision; not cross-revision pinned.",
        &[
            "No input ports.",
            "note_number is literal in Graph context; Sequence Voice may use gm_percussion_note_number NoteField.",
            "In Sequence Voice, omitted velocity uses Note amplitude."
        ],
        r#"{"kind":"primitive","op":"gm_percussion","parameters":{"note_number":{"kind":"literal","value":38},"velocity":{"kind":"literal","value":0.6},"frames":{"kind":"literal","value":"4800"}},"inputs":{}}"#
    ),
    op!(
        "gain",
        "Gain",
        "Static linear or dB amplitude gain",
        "processing",
        GRAPH_VOICE,
        &[
            p!(
                "gain",
                "f64",
                false,
                DefaultSpec::Fixed("1.0"),
                "linear amplitude",
                "Checked Q4.28 range; mutually exclusive with gain_db",
                VOICE_NUMERIC
            ),
            p!(
                "gain_db",
                "f64",
                false,
                DefaultSpec::None,
                "dB",
                "Finite; converts via 10^(dB/20) to nonzero representable Q4.28; mutually exclusive with gain",
                VOICE_NUMERIC
            ),
        ],
        AUDIO_INPUT,
        "preserve_input",
        "Exact",
        "Exact Q4.28 gain coefficient and Mix contract.",
        &[
            "Requires one Audio input.",
            "gain and gain_db cannot both be specified.",
            "Sequence Voice bindings are literal, Voice argument Parameter or compatible NoteField."
        ],
        r#"{"kind":"primitive","op":"gain","parameters":{"gain_db":{"kind":"literal","value":-6.0}},"inputs":{"audio":{"kind":"node_output","node":"mono_source","port":"audio"}}}"#
    ),
    op!(
        "mix_matrix",
        "Mix Matrix",
        "Explicit channel mixing matrix",
        "processing",
        GRAPH_VOICE,
        &[p!(
            "matrix",
            "array<array<f64>>",
            true,
            DefaultSpec::None,
            "Q4.28 coefficient rows",
            "Nonempty rows; each row width equals flattened input channels; checked coefficient quantization",
            LITERAL
        ),],
        MIX_INPUT,
        "matrix_row_count",
        "Exact",
        "Exact ordered Q4.28 i128 accumulation and one final rounding/saturation.",
        &[
            "No normalization or automatic channel conversion.",
            "Graph inputs are an ordered Multiple Audio binding.",
            "Sequence Voice supports a one-row mix only."
        ],
        r#"{"kind":"primitive","op":"mix_matrix","parameters":{"matrix":{"kind":"literal","value":[[1.0]]}},"inputs":{"audio":[{"kind":"node_output","node":"mono_source","port":"audio"}]}}"#
    ),
    op!(
        "pan_mono",
        "Mono Pan",
        "Equal-power mono-to-stereo pan",
        "authoring_sugar",
        GRAPH,
        &[pr!(
            "pan",
            "f64",
            false,
            DefaultSpec::Fixed("0.0"),
            "position",
            "-1",
            true,
            "1",
            true,
            "-1 left, 0 center, +1 right",
            LITERAL
        ),],
        PAN_INPUT,
        "stereo",
        "Exact",
        "Lowers to existing Mix using checked Q4.28 equal-power coefficients.",
        &[
            "Input must be mono; output is stereo.",
            "Center is approximately -3.0103 dB per channel."
        ],
        r#"{"kind":"primitive","op":"pan_mono","parameters":{"pan":{"kind":"literal","value":0.25}},"inputs":{"audio":{"kind":"node_output","node":"mono_source","port":"audio"}}}"#
    ),
    op!(
        "stereo_balance",
        "Stereo Balance",
        "Stereo attenuation balance without cross-mixing",
        "authoring_sugar",
        GRAPH,
        &[pr!(
            "balance",
            "f64",
            false,
            DefaultSpec::Fixed("0.0"),
            "position",
            "-1",
            true,
            "1",
            true,
            "Positive attenuates right, negative attenuates left",
            LITERAL
        ),],
        STEREO_INPUT,
        "stereo",
        "Exact",
        "Lowers to existing Mix with checked Q4.28 diagonal coefficients.",
        &[
            "Input and output must be stereo.",
            "No cross-mix; center is identity."
        ],
        r#"{"kind":"primitive","op":"stereo_balance","parameters":{"balance":{"kind":"literal","value":-0.2}},"inputs":{"audio":{"kind":"node_output","node":"stereo_source","port":"audio"}}}"#
    ),
    op!(
        "biquad",
        "Biquad",
        "Biquad filter",
        "processing",
        GRAPH,
        &[
            p!("kind", enum["low_pass","high_pass","band_pass","notch","peaking","low_shelf","high_shelf","all_pass"], true, DefaultSpec::None, "filter kind", "Literal selector; static enum", LITERAL),
        ],
        BIQUAD_INPUTS,
        "preserve_input",
        "Pure",
        "Existing floating-point coefficient/state processing; deterministic only under the existing same-environment contract.",
        &[
            "frequency_hz is a required Control input, not a static Parameter.",
            "q defaults to 0.7071067811865476; gain_db to 0; slope to 1.",
            "Frequency must be (0, Nyquist); Q must be positive for non-shelf filters; shelf slope is (0, 1].",
            "Control curves are not accepted; only constant Control bindings are supported."
        ],
        r#"{"kind":"primitive","op":"biquad","parameters":{"kind":{"kind":"literal","value":"low_pass"}},"inputs":{"audio":{"kind":"node_output","node":"mono_source","port":"audio"},"frequency_hz":{"kind":"constant","value":{"kind":"literal","value":1200.0}}}}"#
    ),
    op!(
        "compressor",
        "Compressor",
        "Compressor",
        "processing",
        GRAPH,
        &[
            p!(
                "ratio",
                "f64",
                true,
                DefaultSpec::None,
                "ratio",
                "Finite and >= 1",
                LITERAL
            ),
            p!(
                "attack",
                "frame_count",
                true,
                DefaultSpec::None,
                "frames",
                "Frame-domain smoothing",
                LITERAL
            ),
            p!(
                "release",
                "frame_count",
                true,
                DefaultSpec::None,
                "frames",
                "Frame-domain smoothing",
                LITERAL
            ),
            p!(
                "knee",
                "builtin/compressor_knee",
                false,
                DefaultSpec::Fixed(r#"{"kind":"hard"}"#),
                "dB width for soft knee",
                "hard or soft with positive width_db; literal only",
                LITERAL
            ),
            p!(
                "lookahead",
                "frame_count",
                false,
                DefaultSpec::Fixed("0"),
                "frames",
                "Offline lookahead; output position/extent is not shifted",
                LITERAL
            ),
            p!(
                "external_sidechain",
                "bool",
                false,
                DefaultSpec::Fixed("false"),
                "boolean",
                "Literal structural selector; controls sidechain Port presence",
                LITERAL
            ),
        ],
        COMPRESSOR_INPUTS,
        "preserve_main_input",
        "Pure",
        "Linked peak detector with render-local floating-point state.",
        &[
            "threshold_dbfs is a required Control input; makeup_db defaults to 0.",
            "sidechain Audio input is required iff external_sidechain=true.",
            "Control curves are not accepted; only constant Control bindings are supported.",
            "Output extent and time position follow the main Audio input."
        ],
        r#"{"kind":"primitive","op":"compressor","parameters":{"ratio":{"kind":"literal","value":4.0},"attack":{"kind":"literal","value":"240"},"release":{"kind":"literal","value":"2400"}},"inputs":{"audio":{"kind":"node_output","node":"mono_source","port":"audio"},"threshold_dbfs":{"kind":"constant","value":{"kind":"literal","value":-12.0}}}}"#
    ),
    op!(
        "limiter",
        "Limiter",
        "Sample-peak limiter",
        "processing",
        GRAPH,
        &[
            p!(
                "ceiling_dbfs",
                "f64",
                true,
                DefaultSpec::None,
                "dBFS",
                "Finite and convertible to finite linear amplitude",
                LITERAL
            ),
            p!(
                "lookahead",
                "frame_count",
                false,
                DefaultSpec::Fixed("0"),
                "frames",
                "No implicit output-position shift",
                LITERAL
            ),
            p!(
                "release",
                "frame_count",
                true,
                DefaultSpec::None,
                "frames",
                "Frame-domain release",
                LITERAL
            ),
        ],
        AUDIO_INPUT,
        "preserve_input",
        "Pure",
        "Existing sample-peak processing; not a True Peak guarantee.",
        &[
            "Requires one Audio input.",
            "Preserves the input output extent and position."
        ],
        r#"{"kind":"primitive","op":"limiter","parameters":{"ceiling_dbfs":{"kind":"literal","value":-1.0},"release":{"kind":"literal","value":"2400"}},"inputs":{"audio":{"kind":"node_output","node":"mono_source","port":"audio"}}}"#
    ),
    op!(
        "delay",
        "Delay",
        "Delay effect",
        "processing",
        GRAPH,
        &[
            p!(
                "delay_seconds",
                "f64",
                true,
                DefaultSpec::None,
                "seconds",
                "Finite positive; converts to at least one frame at Project sample rate",
                LITERAL
            ),
            pr!(
                "feedback",
                "f64",
                true,
                DefaultSpec::None,
                "linear",
                "0",
                true,
                "1",
                false,
                "Feedback must be less than 1",
                LITERAL
            ),
            pr!(
                "mix",
                "f64",
                true,
                DefaultSpec::None,
                "dry/wet ratio",
                "0",
                true,
                "1",
                true,
                "Dry/wet ratio",
                LITERAL
            ),
        ],
        AUDIO_INPUT,
        "preserve_input",
        "Pure",
        "Existing fractional delay processing; same-environment replay contract.",
        &[
            "Requires one Audio input.",
            "Seconds convert using Project sample rate; Delay does not extend output.",
            "Use audio_pad to render an explicit tail."
        ],
        r#"{"kind":"primitive","op":"delay","parameters":{"delay_seconds":{"kind":"literal","value":0.25},"feedback":{"kind":"literal","value":0.3},"mix":{"kind":"literal","value":0.25}},"inputs":{"audio":{"kind":"node_output","node":"mono_source","port":"audio"}}}"#
    ),
    op!(
        "modulated_delay",
        "Modulated Delay",
        "Sinusoidally modulated fractional feedback delay",
        "processing",
        GRAPH_VOICE,
        &[
            p!(
                "base_delay_seconds",
                "f64",
                true,
                DefaultSpec::None,
                "seconds",
                "Finite and positive; minimum delay after depth must remain at least one frame",
                VOICE_ARGUMENT
            ),
            pr!(
                "depth_seconds",
                "f64",
                true,
                DefaultSpec::None,
                "seconds",
                "0",
                true,
                "base_delay_seconds - one frame",
                true,
                "Nonnegative; base minus depth must be at least one frame and base plus depth must fit the ring ceiling",
                VOICE_ARGUMENT
            ),
            pr!(
                "rate_hz",
                "f64",
                true,
                DefaultSpec::None,
                "Hz",
                "0",
                true,
                "sample_rate / 2",
                false,
                "LFO rate must be below Nyquist",
                VOICE_ARGUMENT
            ),
            p!(
                "phase_cycles",
                "f64",
                true,
                DefaultSpec::None,
                "cycles",
                "Finite; initial phase at the input's first frame",
                VOICE_ARGUMENT
            ),
            pr!(
                "feedback",
                "f64",
                true,
                DefaultSpec::None,
                "linear",
                "0",
                true,
                "1",
                false,
                "Feedback must be less than 1",
                VOICE_ARGUMENT
            ),
            pr!(
                "mix",
                "f64",
                true,
                DefaultSpec::None,
                "dry/wet ratio",
                "0",
                true,
                "1",
                true,
                "Dry/wet ratio",
                VOICE_ARGUMENT
            ),
        ],
        SINGLE_AUDIO_INPUT,
        "preserve_input",
        "Pure",
        "Existing ModulatedDelay DSP; same-environment deterministic rendering.",
        &[
            "Requires one Audio input; preserves input start, frame count, and channel count.",
            "The shared LFO phase starts at the input Buffer's first frame and is shared by all channels.",
            "The f64 ring buffer is reused between channels and is limited to 1,048,576 frames (8 MiB of f64 storage).",
            "No automatic tail extension; put audio_pad before this Operation to render an explicit tail."
        ],
        r#"{"kind":"primitive","op":"modulated_delay","parameters":{"base_delay_seconds":{"kind":"literal","value":0.02},"depth_seconds":{"kind":"literal","value":0.002},"rate_hz":{"kind":"literal","value":0.8},"phase_cycles":{"kind":"literal","value":0.0},"feedback":{"kind":"literal","value":0.0},"mix":{"kind":"literal","value":0.3}},"inputs":{"audio":{"kind":"node_output","node":"mono_source","port":"audio"}}}"#
    ),
    op!(
        "stereo_chorus",
        "Stereo Chorus",
        "Independent stereo modulated fractional delays with a right-channel LFO phase offset",
        "processing",
        GRAPH_VOICE,
        &[
            p!(
                "base_delay_seconds",
                "f64",
                true,
                DefaultSpec::None,
                "seconds",
                "Finite and positive; minimum delay after depth must remain at least one frame",
                VOICE_ARGUMENT
            ),
            pr!(
                "depth_seconds",
                "f64",
                true,
                DefaultSpec::None,
                "seconds",
                "0",
                true,
                "base_delay_seconds - one frame",
                true,
                "Nonnegative; delay range must be valid and within the shared 1,048,576-frame ring bound",
                VOICE_ARGUMENT
            ),
            pr!(
                "rate_hz",
                "f64",
                true,
                DefaultSpec::None,
                "Hz",
                "0",
                true,
                "sample_rate / 2",
                false,
                "LFO rate must be below Nyquist",
                VOICE_ARGUMENT
            ),
            p!(
                "phase_cycles",
                "f64",
                true,
                DefaultSpec::None,
                "cycles",
                "Finite; initial left LFO phase at the input's first frame",
                VOICE_ARGUMENT
            ),
            pr!(
                "phase_offset_cycles",
                "f64",
                true,
                DefaultSpec::None,
                "cycles",
                "0",
                true,
                "1",
                true,
                "Right-channel LFO offset; finite and in [0, 1]",
                VOICE_ARGUMENT
            ),
            pr!(
                "mix",
                "f64",
                true,
                DefaultSpec::None,
                "dry/wet ratio",
                "0",
                true,
                "1",
                true,
                "Linear dry/wet ratio; zero duplicates Mono or exactly preserves Stereo input",
                VOICE_ARGUMENT
            ),
        ],
        SINGLE_AUDIO_INPUT,
        "stereo",
        "Pure",
        "Existing Modulated Delay fractional-delay DSP with independently processed channels.",
        &[
            "Accepts Mono or Stereo input and always returns Stereo with the input start frame and extent.",
            "Mono feeds the same input to both channels; Stereo channels are processed independently without crossfeed.",
            "The right LFO phase is the normalized left phase plus phase_offset_cycles; phase offset is in [0, 1] cycles.",
            "One f64 ring is reused sequentially and bounded to 1,048,576 frames (8 MiB). No automatic tail extension; pad before the effect when needed."
        ],
        r#"{"kind":"primitive","op":"stereo_chorus","parameters":{"base_delay_seconds":{"kind":"literal","value":0.02},"depth_seconds":{"kind":"literal","value":0.002},"rate_hz":{"kind":"literal","value":0.8},"phase_cycles":{"kind":"literal","value":0.0},"phase_offset_cycles":{"kind":"literal","value":0.25},"mix":{"kind":"literal","value":0.3}},"inputs":{"audio":{"kind":"node_output","node":"mono_source","port":"audio"}}}"#
    ),
    op!(
        "tremolo",
        "Tremolo",
        "Sine-wave amplitude modulation without gain boost",
        "processing",
        GRAPH_VOICE,
        &[
            pr!(
                "rate_hz",
                "f64",
                true,
                DefaultSpec::None,
                "Hz",
                "0",
                true,
                "sample_rate / 2",
                false,
                "Finite LFO rate from zero (static phase) to below Nyquist",
                VOICE_ARGUMENT
            ),
            pr!(
                "depth",
                "f64",
                true,
                DefaultSpec::None,
                "normalized",
                "0",
                true,
                "1",
                true,
                "Gain range is [1 - depth, 1]; no makeup gain",
                VOICE_ARGUMENT
            ),
            p!(
                "phase_cycles",
                "f64",
                true,
                DefaultSpec::None,
                "cycles",
                "Finite; phase at the input Buffer's first frame",
                VOICE_ARGUMENT
            ),
        ],
        SINGLE_AUDIO_INPUT,
        "same as input",
        "Pure",
        "Deterministic sine gain modulation in f64 with existing Q4.28 Sample quantization.",
        &[
            "Applies one shared gain to every channel and preserves channel count, start frame, and extent.",
            "No full-length LFO buffer or automatic tail extension is used."
        ],
        r#"{"kind":"primitive","op":"tremolo","parameters":{"rate_hz":{"kind":"literal","value":4.0},"depth":{"kind":"literal","value":0.5},"phase_cycles":{"kind":"literal","value":0.0}},"inputs":{"audio":{"kind":"node_output","node":"mono_source","port":"audio"}}}"#
    ),
    op!(
        "auto_pan",
        "Auto Pan",
        "Sine-wave stereo position modulation for Mono or Stereo audio",
        "processing",
        GRAPH_VOICE,
        &[
            pr!(
                "rate_hz",
                "f64",
                true,
                DefaultSpec::None,
                "Hz",
                "0",
                true,
                "sample_rate / 2",
                false,
                "Finite LFO rate from zero (static phase) to below Nyquist",
                VOICE_ARGUMENT
            ),
            pr!(
                "depth",
                "f64",
                true,
                DefaultSpec::None,
                "normalized",
                "0",
                true,
                "1",
                true,
                "Normalized panning or balance depth",
                VOICE_ARGUMENT
            ),
            p!(
                "phase_cycles",
                "f64",
                true,
                DefaultSpec::None,
                "cycles",
                "Finite; phase at the input Buffer's first frame",
                VOICE_ARGUMENT
            ),
        ],
        SINGLE_AUDIO_INPUT,
        "stereo",
        "Pure",
        "Deterministic sine position modulation in f64 with existing Q4.28 Sample quantization.",
        &[
            "Mono uses equal-power center panning at depth zero (about -3.01 dB per side); Stereo uses attenuation-only auto balance and is bit-exact at depth zero.",
            "Positive modulation moves Mono toward Right and attenuates only Left in Stereo. This sign convention is opposite to stereo_balance; there is no crossfeed, Mono fold, or gain boost.",
            "Preserves start frame and extent; no automatic tail extension."
        ],
        r#"{"kind":"primitive","op":"auto_pan","parameters":{"rate_hz":{"kind":"literal","value":0.5},"depth":{"kind":"literal","value":0.8},"phase_cycles":{"kind":"literal","value":0.0}},"inputs":{"audio":{"kind":"node_output","node":"mono_source","port":"audio"}}}"#
    ),
    op!(
        "wah",
        "Manual Wah",
        "Control-driven resonant band-pass wah filter",
        "processing",
        GRAPH_VOICE,
        &[
            p!(
                "min_frequency_hz",
                "f64",
                true,
                DefaultSpec::None,
                "Hz",
                "Finite, >= 20 Hz and below max_frequency_hz",
                VOICE_ARGUMENT
            ),
            p!(
                "max_frequency_hz",
                "f64",
                true,
                DefaultSpec::None,
                "Hz",
                "Finite, above min_frequency_hz and below Nyquist",
                VOICE_ARGUMENT
            ),
            p!(
                "q",
                "f64",
                true,
                DefaultSpec::None,
                "Q",
                "Finite and in [0.5, 12]",
                VOICE_ARGUMENT
            ),
            p!(
                "mix",
                "f64",
                true,
                DefaultSpec::None,
                "linear",
                "Finite in [0, 1]",
                VOICE_ARGUMENT
            ),
        ],
        &[
            port!(
                "audio",
                "audio",
                true,
                false,
                "same as input",
                "main input",
                NODE_OUTPUT
            ),
            port!(
                "position",
                "control",
                true,
                false,
                "n/a",
                "normalized heel-to-toe [0,1]; absolute frame Control Source",
                WAH_POSITION_BINDINGS
            )
        ],
        "same as input",
        "Pure",
        "Per-frame RBJ constant-peak band-pass with unity center response and 2 ms position smoothing.",
        &[
            "Position 0 is heel and 1 is toe; control is evaluated in absolute frame coordinates.",
            "Uses alpha = sin(w0)/(2Q), giving unity center peak; Q narrows the response rather than raising the center peak."
        ],
        r#"{"kind":"primitive","op":"wah","parameters":{"min_frequency_hz":{"kind":"literal","value":350.0},"max_frequency_hz":{"kind":"literal","value":2000.0},"q":{"kind":"literal","value":4.0},"mix":{"kind":"literal","value":0.85}},"inputs":{"audio":{"kind":"node_output","node":"mono_source","port":"audio"},"position":{"kind":"constant","value":{"kind":"literal","value":0.5}}}}"#
    ),
    op!(
        "auto_wah",
        "Auto Wah",
        "Envelope-following resonant band-pass wah filter",
        "processing",
        GRAPH_VOICE,
        &[
            p!(
                "min_frequency_hz",
                "f64",
                true,
                DefaultSpec::None,
                "Hz",
                "Finite, >= 20 Hz and below max_frequency_hz",
                VOICE_ARGUMENT
            ),
            p!(
                "max_frequency_hz",
                "f64",
                true,
                DefaultSpec::None,
                "Hz",
                "Finite, above min_frequency_hz and below Nyquist",
                VOICE_ARGUMENT
            ),
            p!(
                "q",
                "f64",
                true,
                DefaultSpec::None,
                "Q",
                "Finite and in [0.5, 12]",
                VOICE_ARGUMENT
            ),
            p!(
                "mix",
                "f64",
                true,
                DefaultSpec::None,
                "linear",
                "Finite in [0, 1]",
                VOICE_ARGUMENT
            ),
            p!(
                "attack_seconds",
                "f64",
                true,
                DefaultSpec::None,
                "seconds",
                "Finite in [0.0001, 5]",
                VOICE_ARGUMENT
            ),
            p!(
                "release_seconds",
                "f64",
                true,
                DefaultSpec::None,
                "seconds",
                "Finite in [0.0001, 10]",
                VOICE_ARGUMENT
            ),
            p!(
                "envelope_low_dbfs",
                "f64",
                true,
                DefaultSpec::None,
                "dBFS",
                "-120 <= low < high <= 0",
                VOICE_ARGUMENT
            ),
            p!(
                "envelope_high_dbfs",
                "f64",
                true,
                DefaultSpec::None,
                "dBFS",
                "-120 <= low < high <= 0",
                VOICE_ARGUMENT
            ),
            p!("sweep_direction", enum["up", "down"], true, DefaultSpec::None, "direction", "up maps quiet to heel; down reverses it", VOICE_ARGUMENT),
        ],
        SINGLE_AUDIO_INPUT,
        "same as input",
        "Pure",
        "Deterministic linked-peak envelope-following wah with asymmetric one-pole attack/release.",
        &[
            "The envelope starts at zero and is shared across channels; filter state is independent per channel.",
            "Input level sensitivity is set by envelope_low_dbfs and envelope_high_dbfs; position smoothing is 2 ms."
        ],
        r#"{"kind":"primitive","op":"auto_wah","parameters":{"min_frequency_hz":{"kind":"literal","value":350.0},"max_frequency_hz":{"kind":"literal","value":2000.0},"q":{"kind":"literal","value":4.0},"mix":{"kind":"literal","value":0.85},"attack_seconds":{"kind":"literal","value":0.005},"release_seconds":{"kind":"literal","value":0.12},"envelope_low_dbfs":{"kind":"literal","value":-45.0},"envelope_high_dbfs":{"kind":"literal","value":-18.0},"sweep_direction":{"kind":"literal","value":"up"}},"inputs":{"audio":{"kind":"node_output","node":"mono_source","port":"audio"}}}"#
    ),
    op!(
        "lfo_wah",
        "LFO Wah",
        "Sine-LFO-controlled resonant band-pass wah filter",
        "processing",
        GRAPH_VOICE,
        &[
            p!(
                "min_frequency_hz",
                "f64",
                true,
                DefaultSpec::None,
                "Hz",
                "Finite, >= 20 Hz and below max_frequency_hz",
                VOICE_ARGUMENT
            ),
            p!(
                "max_frequency_hz",
                "f64",
                true,
                DefaultSpec::None,
                "Hz",
                "Finite, above min_frequency_hz and below Nyquist",
                VOICE_ARGUMENT
            ),
            p!(
                "q",
                "f64",
                true,
                DefaultSpec::None,
                "Q",
                "Finite and in [0.5, 12]",
                VOICE_ARGUMENT
            ),
            p!(
                "mix",
                "f64",
                true,
                DefaultSpec::None,
                "linear",
                "Finite in [0, 1]",
                VOICE_ARGUMENT
            ),
            p!(
                "rate_hz",
                "f64",
                true,
                DefaultSpec::None,
                "Hz",
                "Finite in [0, Nyquist)",
                VOICE_ARGUMENT
            ),
            p!(
                "phase_cycles",
                "f64",
                true,
                DefaultSpec::None,
                "cycles",
                "Finite; phase relative to input start",
                VOICE_ARGUMENT
            ),
        ],
        SINGLE_AUDIO_INPUT,
        "same as input",
        "Pure",
        "Deterministic sine-LFO-controlled wah with 2 ms position smoothing.",
        &[
            "Position is (1 + sin(2π phase)) / 2; rate zero holds the phase position.",
            "LFO phase is relative to the input Buffer's first frame; no automatic tail extension."
        ],
        r#"{"kind":"primitive","op":"lfo_wah","parameters":{"min_frequency_hz":{"kind":"literal","value":350.0},"max_frequency_hz":{"kind":"literal","value":2000.0},"q":{"kind":"literal","value":4.0},"mix":{"kind":"literal","value":0.85},"rate_hz":{"kind":"literal","value":2.0},"phase_cycles":{"kind":"literal","value":0.0}},"inputs":{"audio":{"kind":"node_output","node":"mono_source","port":"audio"}}}"#
    ),
    op!(
        "reverb",
        "Reverb",
        "Reverb effect",
        "processing",
        GRAPH,
        &[
            pr!(
                "room_size",
                "f64",
                true,
                DefaultSpec::None,
                "normalized",
                "0",
                true,
                "1",
                true,
                "Normalized room size",
                LITERAL
            ),
            pr!(
                "damping",
                "f64",
                true,
                DefaultSpec::None,
                "normalized",
                "0",
                true,
                "1",
                true,
                "Normalized damping",
                LITERAL
            ),
            pr!(
                "mix",
                "f64",
                true,
                DefaultSpec::None,
                "dry/wet ratio",
                "0",
                true,
                "1",
                true,
                "Dry/wet ratio",
                LITERAL
            ),
        ],
        AUDIO_INPUT,
        "preserve_input",
        "Pure",
        "Existing reverb processing and same-environment reproducibility contract.",
        &[
            "Requires one Audio input.",
            "Preserves frame extent/position/channels; mix equation is dry*(1-mix)+wet*mix.",
            "No automatic makeup gain or tail extension; use audio_pad."
        ],
        r#"{"kind":"primitive","op":"reverb","parameters":{"room_size":{"kind":"literal","value":0.35},"damping":{"kind":"literal","value":0.5},"mix":{"kind":"literal","value":0.2}},"inputs":{"audio":{"kind":"node_output","node":"mono_source","port":"audio"}}}"#
    ),
    op!(
        "fdn_reverb",
        "FDN Reverb",
        "Feedback-delay-network reverb",
        "processing",
        GRAPH,
        &[
            p!(
                "decay_seconds",
                "f64",
                true,
                DefaultSpec::None,
                "seconds (T60)",
                "Finite and > 0",
                LITERAL
            ),
            pr!(
                "damping",
                "f64",
                true,
                DefaultSpec::None,
                "normalized",
                "0",
                true,
                "1",
                false,
                "Damping must be less than 1",
                LITERAL
            ),
            pr!(
                "size",
                "f64",
                true,
                DefaultSpec::None,
                "normalized",
                "0",
                true,
                "1",
                true,
                "Normalized size",
                LITERAL
            ),
            pr!(
                "mix",
                "f64",
                true,
                DefaultSpec::None,
                "dry/wet ratio",
                "0",
                true,
                "1",
                true,
                "Dry/wet ratio",
                LITERAL
            ),
        ],
        AUDIO_INPUT,
        "preserve_input",
        "Pure",
        "Existing FDN processing and same-environment reproducibility contract.",
        &[
            "Requires one Audio input.",
            "Eight lines processed independently per channel; preserves input extent/position/channels.",
            "No automatic gain compensation or tail extension; use audio_pad."
        ],
        r#"{"kind":"primitive","op":"fdn_reverb","parameters":{"decay_seconds":{"kind":"literal","value":1.2},"damping":{"kind":"literal","value":0.3},"size":{"kind":"literal","value":0.7},"mix":{"kind":"literal","value":0.2}},"inputs":{"audio":{"kind":"node_output","node":"mono_source","port":"audio"}}}"#
    ),
    op!(
        "stereo_fdn_reverb",
        "Stereo FDN Reverb",
        "Shared-network Mid/Side stereo feedback-delay-network reverb",
        "processing",
        GRAPH,
        &[
            p!(
                "decay_seconds",
                "f64",
                true,
                DefaultSpec::None,
                "seconds (T60)",
                "Finite and > 0; derived feedback must remain < 1",
                LITERAL
            ),
            pr!(
                "damping",
                "f64",
                true,
                DefaultSpec::None,
                "normalized",
                "0",
                true,
                "1",
                false,
                "Damping must be less than 1",
                LITERAL
            ),
            pr!(
                "size",
                "f64",
                true,
                DefaultSpec::None,
                "normalized",
                "0",
                true,
                "1",
                true,
                "Normalized size",
                LITERAL
            ),
            pr!(
                "mix",
                "f64",
                true,
                DefaultSpec::None,
                "dry/wet ratio",
                "0",
                true,
                "1",
                true,
                "Dry/wet ratio",
                LITERAL
            ),
            pr!(
                "width",
                "f64",
                true,
                DefaultSpec::None,
                "wet Side multiplier",
                "0",
                true,
                "1",
                true,
                "Wet-only width",
                LITERAL
            ),
            pr!(
                "predelay_seconds",
                "f64",
                true,
                DefaultSpec::None,
                "seconds",
                "0",
                true,
                "0.25",
                true,
                "Wet input predelay",
                LITERAL
            ),
            pr!(
                "early_reflections_mix",
                "f64",
                false,
                DefaultSpec::Fixed("0.0"),
                "early/late Wet blend",
                "0",
                true,
                "1",
                true,
                "Fixed eight-tap early reflections; zero preserves the MP8b path",
                LITERAL
            ),
        ],
        AUDIO_INPUT,
        "stereo",
        "Pure",
        "MP8a shared 8-line Mid/Side FDN; same-environment deterministic rendering.",
        &[
            "Requires one Mono or Stereo Audio input and always outputs Stereo.",
            "Preserves input start frame and frame count; Width applies only to Wet Side and Predelay delays only FDN input.",
            "No automatic tail extension; put audio_pad before this Operation to render an explicit tail.",
            "early_reflections_mix defaults to 0; fixed taps read input history and do not feed the FDN.",
            "Distinct from fdn_reverb; no preset is provided in this stage."
        ],
        r#"{"kind":"primitive","op":"stereo_fdn_reverb","parameters":{"decay_seconds":{"kind":"literal","value":1.8},"damping":{"kind":"literal","value":0.45},"size":{"kind":"literal","value":0.7},"mix":{"kind":"literal","value":0.32},"width":{"kind":"literal","value":0.8},"predelay_seconds":{"kind":"literal","value":0.018},"early_reflections_mix":{"kind":"literal","value":0.3}},"inputs":{"audio":{"kind":"node_output","node":"mono_source","port":"audio"}}}"#
    ),
    op!(
        "waveshaper",
        "Waveshaper",
        "Apply an un-oversampled nonlinear waveshaper",
        "processing",
        GRAPH_VOICE,
        &[
            p!("kind", enum["tanh", "cubic", "hard_clip"], true, DefaultSpec::None, "shape", "one supported shape", VOICE_ARGUMENT),
            p!(
                "drive",
                "f64",
                true,
                DefaultSpec::None,
                "linear gain",
                "finite and nonnegative",
                VOICE_NUMERIC
            ),
            p!(
                "mix",
                "f64",
                true,
                DefaultSpec::None,
                "linear",
                "Finite in [0, 1]",
                VOICE_NUMERIC
            ),
        ],
        SINGLE_AUDIO_INPUT,
        "same as input",
        "Pure",
        "Tanh, cubic, or hard-clip waveshaping without oversampling or automatic gain compensation.",
        &[
            "Preserves input channels and extent; mix zero is an exact dry copy.",
            "Nonlinear harmonics can alias because this lightweight operation does not oversample.",
            "Use a following `gain` operation if the level needs adjustment."
        ],
        r#"{"kind":"primitive","op":"waveshaper","parameters":{"kind":{"kind":"literal","value":"tanh"},"drive":{"kind":"literal","value":2.0},"mix":{"kind":"literal","value":0.6}},"inputs":{"audio":{"kind":"node_output","node":"mono_source","port":"audio"}}}"#
    ),
    op!(
        "distortion",
        "Oversampled Distortion",
        "Apply oversampled nonlinear distortion with tone filtering",
        "processing",
        GRAPH_VOICE,
        &[
            p!("kind", enum["tanh", "cubic", "hard_clip"], true, DefaultSpec::None, "shape", "one supported shape", VOICE_ARGUMENT),
            p!(
                "drive",
                "f64",
                true,
                DefaultSpec::None,
                "linear gain",
                "finite and nonnegative",
                VOICE_NUMERIC
            ),
            p!(
                "tone",
                "f64",
                true,
                DefaultSpec::None,
                "normalized",
                "Finite in [0, 1]",
                VOICE_NUMERIC
            ),
            p!(
                "mix",
                "f64",
                true,
                DefaultSpec::None,
                "linear",
                "Finite in [0, 1]",
                VOICE_NUMERIC
            ),
            p!(
                "oversample_factor",
                "u32",
                true,
                DefaultSpec::None,
                "x",
                "one of 1, 2, 4, or 8; auxiliary plan is capped at 128 MiB",
                VOICE_ARGUMENT
            ),
        ],
        SINGLE_AUDIO_INPUT,
        "same as input",
        "Pure",
        "Deterministic oversampled waveshaping and tone filtering without automatic gain compensation.",
        &[
            "Preserves input channels and extent; mix zero is an exact dry copy.",
            "Oversampled processing uses a shared preflight plan and has a 128 MiB auxiliary-buffer ceiling.",
            "Use a following `gain` operation if the level needs adjustment."
        ],
        r#"{"kind":"primitive","op":"distortion","parameters":{"kind":{"kind":"literal","value":"tanh"},"drive":{"kind":"literal","value":4.0},"tone":{"kind":"literal","value":0.65},"mix":{"kind":"literal","value":0.7},"oversample_factor":{"kind":"literal","value":4}},"inputs":{"audio":{"kind":"node_output","node":"mono_source","port":"audio"}}}"#
    ),
    op!(
        "guitar_amp",
        "Guitar Amp",
        "Apply a deterministic generic amplifier tone model",
        "processing",
        GRAPH_VOICE,
        &[
            p!("kind", enum["clean", "tanh", "cubic", "hard_clip"], true, DefaultSpec::None, "model", "Clean or existing nonlinear shaper", VOICE_ARGUMENT),
            p!(
                "drive",
                "f64",
                true,
                DefaultSpec::None,
                "linear gain",
                "Finite in [0, 12]",
                VOICE_NUMERIC
            ),
            p!(
                "bass_db",
                "f64",
                true,
                DefaultSpec::None,
                "dB",
                "Finite in [-12, 12]",
                VOICE_NUMERIC
            ),
            p!(
                "mid_db",
                "f64",
                true,
                DefaultSpec::None,
                "dB",
                "Finite in [-12, 12]",
                VOICE_NUMERIC
            ),
            p!(
                "treble_db",
                "f64",
                true,
                DefaultSpec::None,
                "dB",
                "Finite in [-12, 12]",
                VOICE_NUMERIC
            ),
            p!(
                "master_db",
                "f64",
                true,
                DefaultSpec::None,
                "dB",
                "Finite in [-24, 12]",
                VOICE_NUMERIC
            ),
            p!(
                "oversample_factor",
                "u32",
                true,
                DefaultSpec::None,
                "x",
                "1, 2, 4, or 8; Clean requires 1",
                VOICE_ARGUMENT
            ),
        ],
        SINGLE_AUDIO_INPUT,
        "same as input",
        "Pure",
        "75 Hz High-pass, preamp drive, 120 Hz Bass Shelf, 750 Hz Mid Peaking EQ, 3 kHz Treble Shelf, and Master Gain.",
        &[
            "Clean uses a linear preamp gain and does not invoke nonlinear DSP or oversampling; its oversample_factor must be 1.",
            "Nonlinear kinds reuse Distortion with maximum tone setting and Wet-only output, followed by the three amp EQ stages.",
            "Preserves input channels and extent. Q4.28 stages can saturate; no normalization, limiter, noise, or sag is added.",
            "This is an algorithmic tone model, not a specific amplifier circuit."
        ],
        r#"{"kind":"primitive","op":"guitar_amp","parameters":{"kind":{"kind":"literal","value":"tanh"},"drive":{"kind":"literal","value":5.0},"bass_db":{"kind":"literal","value":0.0},"mid_db":{"kind":"literal","value":2.0},"treble_db":{"kind":"literal","value":-1.0},"master_db":{"kind":"literal","value":-4.0},"oversample_factor":{"kind":"literal","value":4}},"inputs":{"audio":{"kind":"node_output","node":"mono_source","port":"audio"}}}"#
    ),
    op!(
        "guitar_cabinet",
        "Guitar Cabinet",
        "Apply a deterministic static cabinet-filter approximation",
        "processing",
        GRAPH_VOICE,
        &[
            p!(
                "low_cut_hz",
                "f64",
                true,
                DefaultSpec::None,
                "Hz",
                "Finite, positive, below Nyquist and below high_cut_hz",
                VOICE_NUMERIC
            ),
            p!(
                "resonance_hz",
                "f64",
                true,
                DefaultSpec::None,
                "Hz",
                "Finite, positive, below Nyquist",
                VOICE_NUMERIC
            ),
            p!(
                "resonance_gain_db",
                "f64",
                true,
                DefaultSpec::None,
                "dB",
                "Finite in [-12, 12]; fixed Q=1.0",
                VOICE_NUMERIC
            ),
            p!(
                "mid_hz",
                "f64",
                true,
                DefaultSpec::None,
                "Hz",
                "Finite, positive, below Nyquist",
                VOICE_NUMERIC
            ),
            p!(
                "mid_gain_db",
                "f64",
                true,
                DefaultSpec::None,
                "dB",
                "Finite in [-12, 12]; fixed Q=0.9",
                VOICE_NUMERIC
            ),
            p!(
                "high_cut_hz",
                "f64",
                true,
                DefaultSpec::None,
                "Hz",
                "Finite, above low_cut_hz and below Nyquist",
                VOICE_NUMERIC
            ),
        ],
        SINGLE_AUDIO_INPUT,
        "same as input",
        "Pure",
        "High-pass, low resonance and mid Peaking EQs, followed by two cascaded second-order Low-pass filters.",
        &[
            "Preserves input channels and extent; no external IR, convolution, mic positioning, or automatic tail.",
            "The Low-pass stages both use Q=1/sqrt(2). Their cascade is not a fourth-order Butterworth alignment.",
            "This is a static cabinet approximation, not a specific commercial cabinet."
        ],
        r#"{"kind":"primitive","op":"guitar_cabinet","parameters":{"low_cut_hz":{"kind":"literal","value":80.0},"resonance_hz":{"kind":"literal","value":120.0},"resonance_gain_db":{"kind":"literal","value":2.0},"mid_hz":{"kind":"literal","value":2000.0},"mid_gain_db":{"kind":"literal","value":2.0},"high_cut_hz":{"kind":"literal","value":5000.0}},"inputs":{"audio":{"kind":"node_output","node":"mono_source","port":"audio"}}}"#
    ),
    op!(
        "audio_pad",
        "Audio Pad",
        "Append exact digital-zero frames",
        "processing",
        GRAPH,
        &[p!(
            "tail_frames",
            "frame_count",
            true,
            DefaultSpec::None,
            "frames",
            "Must fit output frame and Resource Profile bounds",
            LITERAL
        ),],
        AUDIO_INPUT,
        "input_frames_plus_tail_frames",
        "Exact",
        "Appends Q4.28 digital zero without changing existing frames.",
        &[
            "Requires one Audio input.",
            "Extends output by exactly tail_frames; resource preflight includes the added extent."
        ],
        r#"{"kind":"primitive","op":"audio_pad","parameters":{"tail_frames":{"kind":"literal","value":"4800"}},"inputs":{"audio":{"kind":"node_output","node":"mono_source","port":"audio"}}}"#
    ),
];

pub(crate) fn get(id: &str) -> Option<&'static OperationDescriptor> {
    DESCRIPTORS.iter().find(|descriptor| descriptor.id == id)
}

fn quote(value: &str) -> String {
    let mut out = String::from("\"");
    for ch in value.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            ch if ch < ' ' => out.push_str(&format!("\\u{:04x}", ch as u32)),
            ch => out.push(ch),
        }
    }
    out.push('"');
    out
}

fn string_array(values: &[&str]) -> String {
    format!(
        "[{}]",
        values
            .iter()
            .map(|value| quote(value))
            .collect::<Vec<_>>()
            .join(",")
    )
}

fn default_json(default: DefaultSpec) -> (&'static str, String) {
    match default {
        DefaultSpec::None => ("none", "null".to_owned()),
        DefaultSpec::Fixed(value) => ("fixed", value.to_owned()),
        DefaultSpec::Contextual(note) => (
            "contextual",
            format!(
                "{{\"kind\":\"contextual\",\"description\":{}}}",
                quote(note)
            ),
        ),
        DefaultSpec::Conditional(note) => (
            "conditional",
            format!(
                "{{\"kind\":\"conditional\",\"description\":{}}}",
                quote(note)
            ),
        ),
    }
}

fn parameter_json(parameter: &ParameterSpec, contexts: &[&str]) -> String {
    let (default_state, default) = default_json(parameter.default);
    let required_contexts = if !parameter.required {
        Vec::new()
    } else if matches!(parameter.default, DefaultSpec::Contextual(_)) {
        vec!["graph"]
    } else {
        contexts.to_vec()
    };
    let optional_contexts = if !parameter.required {
        contexts.to_vec()
    } else if matches!(parameter.default, DefaultSpec::Contextual(_)) {
        contexts
            .iter()
            .copied()
            .filter(|context| *context != "graph")
            .collect()
    } else {
        Vec::new()
    };
    let values = if parameter.enum_values.is_empty() {
        String::new()
    } else {
        format!(",\"values\":{}", string_array(parameter.enum_values))
    };
    let unit = if parameter.unit.is_empty() {
        "null".to_owned()
    } else {
        quote(parameter.unit)
    };
    let minimum = parameter
        .minimum
        .map_or_else(|| "null".to_owned(), str::to_owned);
    let maximum = parameter
        .maximum
        .map_or_else(|| "null".to_owned(), str::to_owned);
    format!(
        "{{\"id\":{},\"type\":{},\"required\":{},\"optional\":{},\"required_in_contexts\":{},\"optional_in_contexts\":{},\"nullable\":false,\"default_state\":{},\"default\":{},\"unit\":{},\"minimum\":{},\"minimum_inclusive\":{},\"maximum\":{},\"maximum_inclusive\":{},\"constraints\":{},\"bindings\":{}{}}}",
        quote(parameter.id),
        quote(parameter.value_type),
        parameter.required,
        !optional_contexts.is_empty(),
        string_array(&required_contexts),
        string_array(&optional_contexts),
        quote(default_state),
        default,
        unit,
        minimum,
        parameter.minimum_inclusive,
        maximum,
        parameter.maximum_inclusive,
        quote(parameter.constraints),
        string_array(parameter.bindings),
        values
    )
}

fn port_json(port: &PortSpec) -> String {
    format!(
        "{{\"id\":{},\"signal_type\":{},\"required\":{},\"multiplicity\":{},\"channels\":{},\"condition\":{},\"bindings\":{}}}",
        quote(port.id),
        quote(port.signal_type),
        port.required,
        quote(if port.multiple { "multiple" } else { "single" }),
        quote(port.channels),
        quote(port.condition),
        string_array(port.bindings)
    )
}

pub(crate) fn descriptor_json(descriptor: &OperationDescriptor) -> String {
    let parameters = descriptor
        .parameters
        .iter()
        .map(|parameter| parameter_json(parameter, descriptor.contexts))
        .collect::<Vec<_>>()
        .join(",");
    let inputs = descriptor
        .inputs
        .iter()
        .map(port_json)
        .collect::<Vec<_>>()
        .join(",");
    format!(
        "{{\"version\":1,\"id\":{},\"name\":{},\"category\":{},\"early_cli_supported\":true,\"contexts\":{},\"parameters\":[{}],\"ports\":{{\"inputs\":[{}],\"outputs\":[{{\"id\":\"audio\",\"signal_type\":\"audio\",\"channels\":{}}}]}},\"binding_contract\":{{\"primitive_parameters\":\"typed literals in Graph context; Voice context permits only each Parameter's listed forms\",\"signal_inputs\":\"see each Port bindings field; only listed Early CLI forms are accepted\"}},\"reproducibility\":{{\"intrinsic\":{},\"notes\":{}}},\"limitations\":{},\"example\":{{\"kind\":\"primitive_node_fragment\",\"complete_project\":false,\"needs\":[\"A Graph node with the shown ID references; connect any named source node and select this node as Audio output.\",\"Run functone validate on the enclosing Project for final semantic validation.\"],\"json\":{}}}}}",
        quote(descriptor.id),
        quote(descriptor.name),
        quote(descriptor.category),
        string_array(descriptor.contexts),
        parameters,
        inputs,
        quote(descriptor.output_channels),
        quote(descriptor.reproducibility),
        quote(descriptor.reproducibility_note),
        string_array(descriptor.limitations),
        descriptor.example_node
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{project_render::validate_project, resource_limits::ResourceLimits};

    #[test]
    fn descriptors_are_unique_and_every_example_preflights() {
        let mut ids = DESCRIPTORS
            .iter()
            .map(|descriptor| descriptor.id)
            .collect::<Vec<_>>();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), DESCRIPTORS.len());
        assert_eq!(DESCRIPTORS.len(), 33);

        for descriptor in DESCRIPTORS {
            assert!(
                !descriptor.parameters.is_empty(),
                "{} has no parameter data",
                descriptor.id
            );
            assert!(
                !descriptor.example_node.is_empty(),
                "{} has no example",
                descriptor.id
            );
            if descriptor.id == "plugin_source" {
                continue;
            }
            let project = format!(
                r#"{{"format_version":1,"settings":{{"sample_rate":48000}},"graphs":{{"main":{{"name":"Discovery example","parameters":{{}},"inputs":{{}},"nodes":{{"mono_source":{{"kind":"primitive","op":"sine","parameters":{{"frequency_hz":{{"kind":"literal","value":440.0}},"frames":{{"kind":"literal","value":"4800"}}}},"inputs":{{}}}},"left_source":{{"kind":"primitive","op":"sine","parameters":{{"frequency_hz":{{"kind":"literal","value":440.0}},"frames":{{"kind":"literal","value":"4800"}}}},"inputs":{{}}}},"right_source":{{"kind":"primitive","op":"sine","parameters":{{"frequency_hz":{{"kind":"literal","value":660.0}},"frames":{{"kind":"literal","value":"4800"}}}},"inputs":{{}}}},"stereo_source":{{"kind":"primitive","op":"mix_matrix","parameters":{{"matrix":{{"kind":"literal","value":[[1.0,0.0],[0.0,1.0]]}}}},"inputs":{{"audio":[{{"kind":"node_output","node":"left_source","port":"audio"}},{{"kind":"node_output","node":"right_source","port":"audio"}}]}}}},"candidate":{}}},"outputs":{{"audio":{{"type":{{"kind":"audio"}},"source":{{"kind":"node_output","node":"candidate","port":"audio"}}}}}}}}}}}}"#,
                descriptor.example_node
            );
            validate_project(
                project.as_bytes(),
                "main",
                "audio",
                &ResourceLimits::standard(),
            )
            .unwrap_or_else(|error| {
                panic!(
                    "{} example failed Early CLI Preflight: {error}\n{project}",
                    descriptor.id
                )
            });
        }

        crate::sequence_render::validate_project_and_samples(
            include_str!("../../../examples/early_cli/plugin_source_project.json").as_bytes(),
            "plugin-source-example.json",
            "main",
            "audio",
            &ResourceLimits::standard(),
        )
        .expect(
            "plugin_source Sequence Voice Graph example should preflight without executing DSP",
        );
    }
}
