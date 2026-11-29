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

Graph, Sequence, Tuning, Tempo Map, Asset and Render Target internals; defaults
resolution precedence; compatibility/migrations; external manifests; target
sharing; exported-file metadata; and semantic validation diagnostics remain
open. M5.1 is not complete.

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

A primitive conceptually has static `parameters` and signal `inputs`, both
maps. Canonical output emits both even when empty. Parameters are settings or
Parameter Bindings; inputs bind signals. Binding syntax is future work. A
Project Operation ID is a stable external name, independent of Rust variant
names and Render Key module IDs/versions.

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
`default`. A required un-defaulted input must receive a valid signal when
rendered. A Control constant default may be supported; Audio does not silently
default to silence and Analysis does not default to an empty result. Exact
default binding syntax is open.

An output port has required `type`, optional `name`/`description`, and a
`source` binding. The declared type is checked against the source; it is not
only inferred. A source-less output may exist in an editable/incomplete
definition but cannot be rendered until resolved. Binding syntax remains
open.

### Connections and arity

Node input bindings and Graph output sources are the sole stored connection
information. A binding may refer to an output on a node in the same graph, a
public input on the containing Graph Definition, or a Constant Control.
References are structured objects, not path strings. The exact `kind` tags,
field names, and common representation with Parameter Binding are not set.
Direct access to another Graph Definition's private node is prohibited.

The catalog distinguishes fixed-arity inputs from named variable-input
groups. A variable group is an ordered array; its order is preserved and is
not sorted by Node ID. `mix_matrix` uses such an Audio input group, with matrix
columns following port input order and channel order within each Audio input,
consistent with the existing Mix Matrix contract. No variable-length public
Graph input is introduced initially.

Operation-specific static parameters may determine effective primitive port
shape or type (for example Compressor sidechain presence or Analyze result
kind). Such finite rules belong to the catalog, not a general dynamic-port
expression evaluator. Bindings are resolved before validating effective
connections. A Graph Definition's public interface remains explicit and
fixed.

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
