# Project Format — M5.1

This document records the current Project Data Model and JSON format decisions.
It is extended as individual model areas are designed. It is not a JSON Schema
and does not define the internal structures of graph, sequence, tuning, tempo,
asset, or render-target definitions unless explicitly stated below.

## Root document

The root is a JSON object. The canonical field order is fixed:

1. `format_version`
2. `metadata`
3. `settings`
4. `defaults`
5. `tunings`
6. `tempo_maps`
7. `sequences`
8. `assets`
9. `graphs`
10. `targets`

Input object order is unrestricted. Canonical serialization applies the order
above, omitting empty optional `metadata` and `defaults` and emitting every
named-definition map (including empty maps). These rules build on the common
numeric/normalization policy in DECISIONS.md.

## Root fields

### `format_version`

Required JSON integer. The initial value is `1`; it is first in canonical
output. This is the Project Format version, independent from the Functone,
DSP, Runtime Identity, or Git versions. Compatibility and migration policy
remain undecided.

### `metadata`

Optional object containing only optional string fields `name` and
`description` in the initial format. It describes the Project and has no
rendering or Render Key effect. An empty metadata object is omitted on save.
There are no initial dedicated author, license, tag, or history fields.
Timestamps and saver identity are not generated, and no `project_id`/UUID is
introduced. Repository-level README and LICENSE files may carry project
documentation and license information.

### `settings`

Required object with required integer `sample_rate`, validated against the
existing SampleRate constraints. There is no implicit sample-rate default;
all audio in a Project shares the configured rate. There is no project-wide
channel count or fixed music/render duration. Output range and length belong
to the relevant processing and target semantics.

### `defaults`

Optional object with optional `tuning` and `tempo_map` fields. Each value is a
logical ID reference to the corresponding definition kind and must resolve
with the correct type. Defaults are overridable references, unlike execution
settings. Projects not requiring music time or tuning need not specify them;
missing required values are errors, with no implicit 12-TET or 120 BPM
fallback. An empty defaults object is omitted. Unspecified and explicitly
specified values remain distinct. Resolution precedence beyond the established
Project default / Definition / use-site candidates is future work.

### Named definition maps

`tunings`, `tempo_maps`, `sequences`, `assets`, `graphs`, and `targets` are
objects keyed by their persistent logical ID, with values holding the
corresponding definition. Each map has an independent namespace and follows
the established ID grammar. The key supplies identity; the value does not
repeat the same ID. Canonical output sorts each map by ASCII ID. Map order is
not evaluation order. Input may omit any of these maps; an omitted map means
empty and normalizes to `{}`. Empty maps are emitted in canonical output.

An empty or in-progress Project is valid, including one containing only
reusable definitions and no targets. The canonical empty Project is:

```json
{
  "format_version": 1,
  "settings": {
    "sample_rate": 48000
  },
  "tunings": {},
  "tempo_maps": {},
  "sequences": {},
  "assets": {},
  "graphs": {},
  "targets": {}
}
```

`null` is not interchangeable with an omitted definition map or an empty map.

## Render targets and output metadata

`targets` names render requests; the Project does not require a fixed `master`,
`main`, or Entry Point. A target may ultimately instantiate a graph with
arguments and select a public output, including Audio, Control, or Analysis
outputs. Target internals are not specified. Whether targets instantiate
definitions directly or refer to separate top-level instances, and how
multiple targets share an instance (especially with Impure processing),
remain open.

Project metadata and metadata embedded into an exported audio file are
different. A Project may describe multiple works, source assets, or a library;
its `name` is not automatically an output title. Future target/export settings
may hold Title, Artist, Album, Copyright, Comment, or Genre. Such metadata
must not change DSP Render Keys or AudioHash. Rendering PCM is conceptually
separate from file encoding and metadata chunk writing. WAV RIFF LIST/INFO,
BWF, field coverage, and encoding details are future work.

## Outside the Project root model

Initial Project data excludes rendered audio, persistent render caches,
Render Key inventories, Git history/LFS settings, machine/runtime and device
settings, file watching, Presentation and Workspace state, and external
authoring programs. Presentation, Workspace, Runtime, generated artifacts,
and Project remain distinct responsibilities.

The complete logical model is representable as one JSON document. Future
multi-file storage should distinguish an external manifest from the resolved
logical Project model; no complex external references or I/O mechanism is
introduced into this root. File layout and loading are M5.2 design work.

## JSON Schema policy

A JSON Schema will be provided for structural validation and editor completion
once component definitions are sufficiently specified. It is distinct from
Functone semantic validation, which checks such matters as reference
resolution, cycles, port compatibility, Rational meaning, duplicate keys, and
canonical bytes. The root has no `$schema` field; format selection uses
`format_version`. Editors may associate a schema through external settings.
The complete schema is deferred until component schemas are designed.

## Deferred details

Sequence, Tuning, Tempo Map, Asset and Render Target internals; musical default
resolution precedence; compatibility/migrations; external manifests; target
sharing; exported-file metadata; complete Operation Catalog; full details of
semantic/reference and built-in structured Parameter Types; enum edge cases;
and semantic validation diagnostics remain open. M5.1 is not complete.

## Graph Definition, Node and Port

### Graph Definition

A Graph Definition is stored as a value in the root `graphs` map; its ID is
the map key and is not repeated inside the value. Canonical field order is
`name`, `description`, `parameters`, `inputs`, `nodes`, `outputs`. `name` and
`description` are optional strings. The four maps are keyed by local logical
IDs. Input may omit any map and treats omission as empty; canonical output
emits every map, including empty ones. Empty Graph Definitions are valid.
Connections are stored at their consuming input or publishing output source;
there is no separate `connections` array.

### Node kinds

Every Node has an explicit `kind` discriminator, with initial values:

- `primitive`: a built-in operation selected by `op`.
- `graph`: an instance of another Graph Definition.
- `sequence_renderer`: a sequence-to-audio processing unit; its structure is
  not yet specified.

All kinds share the containing Graph Definition's `nodes` namespace. Node ID
is the map key. Nodes may carry optional `name` and `description`. Kind is not
inferred from the presence of other fields.

A primitive has static `parameters` and signal `inputs`, both maps. Canonical
output emits both even when empty. Parameters use Static Bindings; inputs use
Signal Bindings. Their syntax and semantics are specified below. A Project
Operation ID is a stable external name, independent of Rust variant names and
Render Key module IDs/versions.

### Built-in Operation Catalog

The Project layer will have one authoritative catalog describing each
operation's stable Operation ID, static parameters, named ports and types,
arity/order, constraints, runtime `AudioOp` mapping, and runtime numeric port
mapping. Unit/meaning, descriptions and GUI hints may also be catalog metadata.
Validation, DAG expansion, editor assistance and JSON Schema generation may
consume this catalog; independently maintained duplicate operation
specifications should be avoided. The catalog's Rust representation, code
generation and public API are implementation-stage decisions. No external
plugin registration is introduced here.

Operation IDs are separate from Rust implementation variants and cache module
identity/version. Refactoring Rust or changing a Render Key implementation
version alone does not rename a Project operation. A change to processing
semantics needs a future compatibility policy. Static and Control-driven
operations remain distinct; wiring a constant Control does not implicitly
rewrite a node to a static operation, nor vice versa.

The following initial Project Operation IDs map conceptually to existing
DSP/runtime functionality:

| Project Operation ID | Existing implementation | Notes |
| --- | --- | --- |
| `audio_source` | `AudioOp::Source` / `SourceWithReproducibility` | In-memory source; mapping to project Asset is open. |
| `gain` | `AudioOp::Gain` | Static Q4.28 gain. |
| `reverse` | `AudioOp::Reverse` | Per-channel frame reversal. |
| `mix_matrix` | `AudioOp::Mix` | Variable ordered Audio inputs and explicit matrix. |
| `sine` | `AudioOp::Sine` | Static oscillator. |
| `control_source` | `AudioOp::ControlSource` | Constant/curve/sample Control. |
| `controlled_sine` | `AudioOp::ControlledSine` | Control frequency/amplitude. |
| `additive` | `AudioOp::Additive` | Control amplitude input. |
| `control_gain` | `AudioOp::ControlGain` | Audio plus Control; distinct from `gain`. |
| `fm` | `AudioOp::Fm` | Two Control inputs in the current graph adapter. |
| `pm` | `AudioOp::Pm` | Two Control inputs in the current graph adapter. |
| `sampler` | `AudioOp::Sampler` | Audio source and playback/amplitude Controls. |
| `noise` | `AudioOp::Noise` | Fixed-seed white noise. |
| `biquad` | `AudioOp::Biquad` | Audio plus frequency/Q/gain/slope Controls. |
| `compressor` | `AudioOp::Compressor` | Main Audio, detector Controls and optional sidechain Audio. |
| `limiter` | `AudioOp::Limiter` | Audio input; ceiling/lookahead/release are static in the current spec. |
| `analyze` | `AudioOp::Analyze` | Analysis output kind depends on analysis operation. |
| `analysis_to_control` | `AudioOp::AnalysisToControl` | Input Analysis subtype is parameter-dependent. |
| `peak_normalize` | `AudioOp::PeakNormalize` | One Audio input; Audio and PeakNormalization outputs. |

The catalog will not expose every internal Rust variant as a separate
operation. The table records candidate mappings, not complete parameter or
port schemas. `sequence_renderer` is not an existing `AudioOp`; it is a
project/sequence orchestration role. `audio_source` versus an Asset reference
also needs later design.

### Port Types and interface

Port Type is an explicit object with `kind`. Initial types are `{"kind":
"audio"}`, `{"kind":"control"}`, and Analysis with `kind: "analysis"` plus
an explicit `analysis_kind`. The Analysis names correspond to existing
`AnalysisKind`: `peaks`, `levels`, `waveform`, `spectrum`, `spectrogram`,
`noise_floor`, `dynamic_range`, `loudness`, and `peak_normalization`. No
implicit Audio/Control conversion or Analysis subtype conversion is allowed.
Audio channel count is not part of the Port Type; operation semantics validate
applicable channel constraints. Control units such as Hz, dB or linear gain
are not strict signal types initially, though the catalog may document their
meaning and units. A future type extension is not precluded.

Graph `inputs` and `outputs` describe the explicit public interface. An input
port has required `type`, optional `name`/`description`, and optional
`default`. Only a Control input may have a default, represented by a constant
Signal Binding whose value is a literal Static Binding. A required
un-defaulted input must receive a valid signal when rendered. Audio does not
silently default to silence and Analysis does not default to an empty result.

An output port has required `type`, optional `name`/`description`, and a
`source` Signal Binding. The declared type is checked against the source; it
is not only inferred. A source-less output may exist in an
editable/incomplete definition but cannot be rendered until resolved.

### Connections and arity

Node input bindings and Graph output sources are the sole stored connection
information. Signal Bindings are tagged objects and may refer to an output on
a node in the same graph, a public input on the containing Graph Definition,
or a Constant Control. Direct access to another Graph Definition's private
node is prohibited.

The catalog distinguishes fixed-arity inputs from named variable-input
groups. A variable group is an ordered array; its order is preserved and is
not sorted by Node ID. `mix_matrix` uses such an Audio input group, with matrix
columns following port input order and channel order within each Audio input,
consistent with the existing Mix Matrix contract. No variable-length public
Graph input is introduced initially.

Operation-specific static parameters may determine effective primitive port
shape or type (for example Compressor sidechain presence or Analyze result
kind). Such finite rules belong to the catalog, not a general dynamic-port
expression evaluator. A parameter that determines port presence, count, name,
signal type, or AnalysisKind must be supplied by a literal Static Binding and
cannot initially be exposed as a Graph Definition Parameter. Bindings are
resolved before validating effective connections. A Graph Definition's
public interface remains explicit and fixed.

A Node may expose multiple named outputs, including different types; references
identify `(node, output port)`. `peak_normalize` corresponds to existing
multi-output rendering and its outputs do not require duplicate Node
instances. This does not settle sharing a top-level instance across Render
Targets, especially for Impure processing.

Pass-through Graphs are valid: a public input can source a public output with
no internal nodes, provided the declared types agree. No runtime pass-through
primitive is required.

### Incomplete definitions and diagnostics

Project JSON may preserve unfinished graphs: missing required node inputs or
parameters, unresolved output sources, unused nodes, and incomplete Graph
Definitions. Missing values are not silently replaced with zero, silence, or
arbitrary defaults. This does not relax cycle, malformed reference, or type
rules. Rendering a target validates the dependency slice it needs; unrelated
unfinished nodes should not prevent rendering an otherwise valid target.
Whether malformed unused data blocks parsing, project save or only semantic
validation remains open.

Structured diagnostics are a future capability, with candidate severities
Error/Warning/Info/Hint and stable codes separate from human text. They may
identify Definition Location, Instance Path, node/port/parameter and target.
Severity, saveability, and per-target renderability are separate. Future
Warning suppression is keyed by stable diagnostic code; suppressing a warning
never makes an invalid render executable. No `diagnostics` field is added to
Graph or Node now.

Runtime expansion maps named Project Node/Port IDs to numeric Runtime IDs and
preserves source locations for diagnostics. Existing DAG, cache, numerical,
and reproducibility semantics remain unchanged.

## Parameters, Arguments and Bindings

### Static Parameters versus signal Ports

A Parameter is a static value resolved while expanding a graph into runtime
processing. An Input Port receives a typed, evaluated signal such as Audio,
Control, or Analysis. Supplying a static value to a runtime setting is distinct
from supplying a signal for rendering. A static value becomes a Control only
through an explicit Constant Signal Binding. Control or Analysis results are
never implicitly converted into static Parameters, and analysis does not
dynamically rewrite graph structure.

Parameter Types are separate from Port Types, but use the same tagged-object
shape with `kind` first. Initial primitive kinds are:

| `kind` | JSON value | Notes |
| --- | --- | --- |
| `bool` | Boolean | |
| `i32`, `u32` | JSON integer | Range checked |
| `i64`, `u64` | Decimal string | Signed/unsigned canonical decimal rules apply |
| `f64` | Finite JSON number | Preserve exact f64 round trip, including signed zero |
| `rational` | Fraction string | Existing normalized Rational rules apply |
| `string` | JSON string | Unicode allowed |
| `array` | JSON array | Has an `items` Parameter Type; order is meaningful |
| `enum` | JSON string | Must be one of declared `values` |
| `builtin` | Structured JSON value | Named built-in type defined by an operation contract |

Examples include `{"kind":"f64"}`, `{"kind":"array","items":{"kind":"f64"}}`,
`{"kind":"enum","values":["low_pass","high_pass"]}`, and
`{"kind":"builtin","name":"sine_partial"}`. Nested arrays represent
matrices; there is no general Matrix type. Rectangularity and dimensions are
operation-specific constraints. Enum choices must be unique. Enum ordering,
empty-enum validity, and the full built-in type catalog remain to be specified.
No user-defined Record or Union type is introduced initially.

Semantic Parameter Types may distinguish values with identical JSON forms:

| `kind` | Meaning and representation |
| --- | --- |
| `frame_count` | Unsigned frame count; 64-bit decimal string |
| `frame_position` | Signed frame coordinate; 64-bit decimal string |
| `sample_rate` | Existing SampleRate value; JSON integer |
| `sample` | Raw Q4.28 `i32` sample; JSON integer |
| `asset_ref` | Typed logical Asset ID reference |
| `tuning_ref` | Typed logical Tuning ID reference |
| `tempo_map_ref` | Typed logical Tempo Map ID reference |

This semantic type list is an initial set to support the model; the exact
reference-type vocabulary and applicable operation fields are confirmed
alongside component schemas. Human-authored amplitude and gain values use
`f64`; conversion to Q4.28 occurs explicitly during Runtime construction
according to the existing rounding and saturation rules. The quantized
Runtime value is never written back into Project data. A field that stores a
Sample itself uses its raw Q4.28 integer instead. No implicit numeric
widening, conversion between semantic types, unit conversion, or resampling is
implied by type names. `settings.sample_rate` supplies the Project rate to
operations that require it; nodes do not redundantly store it. An Asset's
source rate remains distinct, and no implicit resampling occurs.

### Parameter Definition and constraints

The Graph Definition `parameters` map is keyed by Parameter ID, without a
duplicate ID inside the value. A Parameter Definition has canonical field
order `type`, `name`, `description`, `unit`, `constraints`, `default`.
`type` is required; the others are optional. There is no `required` flag:
absence of a default means that a value must resolve when needed for a render.
An incomplete graph may still be saved.

`constraints` may specify inclusive `min` and/or `max` for ordered numeric
types. Each bound uses the Parameter Type's representation (for example a
decimal string for `frame_count`). Validation checks bound types, `min <= max`,
and that defaults and resolved Arguments lie within the bounds. No constraint
expressions or cross-Parameter rules are introduced. `unit` is descriptive
metadata only; it does not convert values. Primitive-specific constraints
belong to the Operation Catalog.

The `default` is a direct literal value of the declared type, not a Binding;
defaults cannot reference other Parameters or evaluate expressions. An
explicit Argument remains distinct from an omitted Argument, even when both
resolve to the same value. Normalization never writes resolved defaults back
or deletes explicit default-equal Arguments.

### Static Binding

Static Bindings have explicit `kind` tags and no direct-literal shorthand at
binding sites. Their initial forms are:

```json
{"kind":"literal","value":440.0}
{"kind":"parameter","parameter":"frequency"}
```

`literal.value` is interpreted using the destination Parameter Type or
Operation Catalog contract. Its contents are plain data; an object nested
inside `value` is never recursively interpreted as another Binding.
`parameter` references only a public Parameter in the containing Graph
Definition (lexical scope). A parent passes its value to a child using that
child Graph Instance's `arguments`; a child cannot reach an ancestor's
Parameter directly. Reference type must match the destination type exactly.

For a Graph Instance Argument, resolution order is: explicit Static Binding,
then the referenced Graph Definition's Parameter default, otherwise
unresolved. An invalid or unresolved explicit Binding is an error and does
not fall back to the default. Arguments naming an unknown Parameter are
diagnosed. Static Binding does not provide arithmetic, comparisons,
conditionals, function calls, loops, or arbitrary node generation; complex
static computation is performed by an external authoring program.

Arrays, matrices, and built-in structured values are bound as a whole, either
by a `literal` or a Parameter reference. Individual elements/fields cannot
contain nested bindings initially. A future explicit aggregate-construction
Binding may be considered without changing the opaque-data meaning of
`literal`.

### Signal Binding and Constant Control

Signal Bindings also have explicit `kind` tags. The initial forms are:

```json
{"kind":"node_output","node":"oscillator","port":"audio"}
{"kind":"graph_input","input":"audio_in"}
{"kind":"constant","value":{"kind":"literal","value":0.8}}
{"kind":"constant","value":{"kind":"parameter","parameter":"volume"}}
```

`node_output` names an Output Port of a Node in the same Graph Definition;
`graph_input` names one of its public Input Ports. `constant.value` is a Static
Binding resolved to `f64`, then converted to the existing constant Control
Signal representation. It may be an `f64` literal or a reference to an `f64`
Parameter. No conversion from `u64`, Rational, or another type is implicit.
Constant Control does not rewrite a Control-driven operation as a static
operation. No reverse conversion from Control to Parameter is provided.

Node `inputs` and Graph Output `source` use Signal Bindings. Variadic input
groups use ordered arrays of Signal Bindings. The declared source and
destination Port Types, including AnalysisKind, must match; there are no
implicit signal conversions. Graph Input defaults are restricted to a
Constant Signal Binding containing a literal Static Binding, and only for
Control Ports. They cannot reference Parameters, Nodes, or other Graph Inputs.

```json
{
  "type": {"kind":"control"},
  "default": {
    "kind":"constant",
    "value": {"kind":"literal","value":1.0}
  }
}
```

### Graph Instance arguments and bindings

A Graph Instance has `kind: "graph"`, a `graph` Definition ID, optional
`name`/`description`, and `arguments` and `inputs` maps. `arguments` map
Parameter IDs to Static Bindings; `inputs` map public Input Port IDs to Signal
Bindings. Canonical serialization emits both maps, including when empty. The
instance's output Ports come from its referenced Definition and are not
duplicated. Existing port and Parameter type checks still apply.

### Structural Parameters and operation catalog

The Operation Catalog identifies which static Parameters determine a
Primitive's port existence, count, names, signal types, or AnalysisKind. Such
structural Parameters must be supplied as literal Static Bindings and cannot
be forwarded from Graph Definition Parameters initially. Examples in the
current DSP implementation include `CompressorSpec.external_sidechain`, which
changes the input arity, and the selected Analyze operation/result kind.
Variable input group size remains determined by the explicit ordered binding
array, not by a structural Parameter. Graph Definition public interfaces
remain fixed.

The existing implementation contains structured values including
`SinePartial` entries for Additive, `Knee` for Compressor, and Sampler range,
interpolation and loop settings. These justify a named built-in Parameter
type family, but individual built-in type names, fields, defaults and
serialization are not fully specified here. The prior operation table is a
candidate mapping, not a complete per-operation schema. Catalog entries must
be checked against actual DSP semantics; e.g. Limiter's ceiling/lookahead/
release are static in the current spec, while Compressor threshold/makeup are
Control inputs and ratio, attack, release, knee, lookahead and sidechain mode
are static. `AnalysisToControl` supports only the documented selected
Peaks/Levels scalar fields. The full Operation Catalog and individual
Parameter/Port schemas are deferred to later M5.1 design work.

### Canonicalization, validation and illustration

Parameter Definition field order is as listed above. For tagged objects,
`kind` is first. Named Parameter and Argument maps sort by ASCII ID; meaningful
arrays, including enum values and variadic inputs, preserve their specified
order. Canonicalization does not replace Parameter references with literals,
resolve and write back defaults, remove explicit Arguments equal to defaults,
rewrite Constant Control to static operations, quantize Project values into
Runtime values, or perform implicit conversions.

Validation distinguishes incomplete but saveable data from renderability.
Diagnostics may identify missing required Arguments or Inputs, missing
references, type/range errors, scope violations, invalid Binding kinds, and
non-literal structural Parameters. Exact diagnostic codes, validation phases,
and the point at which malformed unused definitions prevent use remain for
the later validation design. Invalid values are never silently filled in.

The following illustrates a reusable volume-control Graph Definition using
the specified binding forms; it is a design example, not a complete operation
schema:

```json
{
  "name": "Volume Control",
  "parameters": {
    "volume": {
      "type": {"kind": "f64"},
      "unit": "linear",
      "default": 1.0
    }
  },
  "inputs": {
    "audio": {
      "type": {"kind": "audio"}
    }
  },
  "nodes": {
    "amp": {
      "kind": "primitive",
      "op": "gain",
      "parameters": {
        "gain": {"kind": "parameter", "parameter": "volume"}
      },
      "inputs": {
        "audio": {"kind": "graph_input", "input": "audio"}
      }
    }
  },
  "outputs": {
    "audio": {
      "type": {"kind": "audio"},
      "source": {"kind": "node_output", "node": "amp", "port": "audio"}
    }
  }
}
```

The exact enum normalization and empty-enum rules; full semantic/reference
type catalog; built-in structured type schemas; accepted noncanonical numeric
input grammar; and per-Operation constraints/defaults remain open. These do
not reopen the Binding tags, scope, resolution precedence, or no-implicit-
conversion rules specified above.
