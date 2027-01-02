# Architecture

## Native ABI v2 Plugin execution

`functone-plugin-api` owns the portable ABI v2 byte layouts and does not
depend on the runtime or filesystem. The separate `functone-plugin-host` owns
native Bundle validation and optional Wasmtime execution. The CLI composes
that Host with Project v3 `plugin_instrument` and `plugin_audio` execution;
portable Core, DSP, and Project crates do not depend on the native Host.
Plugin outputs stay Impure and do not use the Persistent Sequence Renderer
Cache.

ABI v1 Source runtime and the Project `plugin_source` operation were retired
in AA3a. AA3b consolidated Plugin Bundle parsing and discovery to strict
Manifest v3 / ABI v2; Manifest v1/v2 external bundles are rejected. AA3c.1
made Project v3 the sole Engine Project input and removed Project v1/v2 Readers, Runtime, dispatch, and fallback. Unknown and retired versions fail closed.

PM1/PM2 add an offline local Bundle Manager in the Native CLI. Project
resolution checks an explicitly supplied Bundle first and otherwise resolves
the exact installed ID/version; both paths revalidate the Manifest and module
digest. Explicit mismatch does not fall back. Project JSON remains declarative
and cannot install or download Bundles. Bundle management does not require the
Wasmtime execution feature.

## Historical Project data and serialization policy (M5.1)

This section records the separate M5.1 design history, not the current Engine
Project wire contract. The current frame-based Project v3 contract is in
[`PROJECT_FORMAT_V3.md`](PROJECT_FORMAT_V3.md); the M5.1 high-level music
authoring model is not a second Engine Project format.

The project layer is a portable typed Project Data Model. Its sole
standard serialization is declarative JSON shared by Native and WASM; the
model and its serialization are separate abstractions. Project JSON does not
evaluate code. External authoring programs may generate it, and those programs
remain outside Functone's runtime and portability requirements. Declarative
graph reuse, references, instances, typed bindings and hierarchy may be
represented by the future model without making JSON a programming language.

The serialization contract targets deterministic UTF-8 JSON (no BOM), LF,
two-space indentation, trailing newline, stable object-key ordering, and
preservation of meaningful array order. A normalized document should be
idempotent under load/save. Serialization bytes are not Render Keys: render
identity continues to derive from semantic, versioned inputs and ignores
formatting. The logical model is initially a single-document model but is
independent of eventual multi-file layout. Project, presentation and workspace
state are conceptually distinct. The initial serialization policy did not
establish a schema, concrete Rust types, file layout or Migration behavior;
subsequent M5.1 decisions specify the Data Model, Draft 2020-12 Schema policy,
version compatibility and Migration contract in PROJECT_FORMAT.md.

The root schema decision is documented in [PROJECT_FORMAT.md](PROJECT_FORMAT.md).
It is an object whose canonical order is `format_version`, `metadata`,
`settings`, `defaults`, `tunings`, `tempo_maps`, `sequences`, `assets`,
`graphs`, `targets`. `format_version` is required and starts at 1. Settings
requires the Project's explicit sample rate. Per-kind maps use logical IDs as
keys and are emitted sorted, including when empty; they do not imply execution
order. Project name/description is non-rendering metadata. Targets name
renderable outputs without a reserved master. Rendered audio, cache state,
device/runtime settings, presentation/workspace state, and generators are not
root Project data. Component structures and the Operation Catalog are now
specified. H.3a and H.3b implement the shared model contracts, typed IDs, fixed
Project Format version constant, and root metadata, settings and defaults
value types. The aggregate `Project` and its six root definition maps remain
assigned to H.3i; domain definition types follow in H.3c–H.3h. H.3c.1
implements the shared Parameter Type and Builtin Type vocabulary in the Model,
without a dependency on the future Operation Catalog. H.3c.2a adds owned time
coordinates and simple Builtin value containers; it keeps model values
separate from Runtime DSP types and does not apply semantic validation.
H.3c.2b adds the owned Control Definition, coordinate-typed Curve and
frame-sample value model, also separate from Runtime Control Signals.
H.3c.2c adds owned TypedLiteral and BuiltinValue values, with structural
matching against ParameterType and no dependency on Runtime or Catalog types.
H.3c.2d adds `LiteralValue`, owning either TypedLiteral or RawLiteral without
an extra box. Its tag captures retained form, not reference resolution. Raw is
limited to approved unresolved positions and is not a fallback for structural
type errors. Later resolution must not mutate the stored Raw; compatible
resolved Raw uses typed canonical output, while incompatible Raw remains in
the editable Model but is not normally saveable. Typed values are not silently
converted to Raw if their expected type disappears. Save/Reload may change
Typed/Raw form when resolution context changes, although canonical output must
be idempotent for saveable Models. Reader, validation, canonical writing and
Migration remain future work.
H.3c.3 adds Project-owned `PortType`/`AnalysisKind`, separate from Runtime
signal types. Port compatibility uses exact equality, including Analysis
subtypes. The model type does not encode Audio attributes, Control units, or
condition-dependent Port existence/type; those remain Catalog/resolution
concerns.
H.3c.4a adds the owned `NodeOutputRef` pair of typed Node and Output Port IDs.
It retains no Graph context or resolved target; local lookup scope comes from
the reference's use site. Missing targets can remain represented for later
non-destructive validation. Reference resolution remains future work.
H.3c.4b adds `StaticBinding` as the value-supply union for an
owned LiteralValue, typed Parameter ID, or current-Note `NoteField`. The model
does not duplicate expected types or resolve references/Note attributes;
context-specific admissibility remains a later validation responsibility.
H.3c.4c adds the separate `SignalBinding` union for Node Output, Graph Input,
Constant Control, and current-Note Gate sources. It reuses the existing
reference and Static Binding types without storing Runtime signals or expected
Port types. Context checks, signal resolution, and Runtime lowering remain
later responsibilities.
H.3c.5a adds typed inclusive numeric bounds through `ParameterConstraints`,
plus `ParameterType::is_numeric()` and same-variant
`TypedLiteral::numeric_cmp()`. These APIs distinguish numeric ordering from
Model Equality and do not validate constraints. Empty constraints normalize
to an all-None Model value and are planned to be omitted by canonical output.
Validation and serialization remain later work.
H.3c.5b implements `ParameterDefinition` for Graph declarations only. It owns
the declared type, exact optional descriptive strings, numeric constraints,
and an optional typed literal default; the Parameter ID remains the enclosing
map key. Public edits preserve incompatible authored state for later
validation. Operation Parameter declarations remain Catalog-owned and are
designed separately in H.4. H.3c.5c completes the cross-model contract review,
clarifies direct and nested Voice Note Field use, and records the consolidated
layout observations in `H3C_MODEL_LAYOUT.md`; it adds no Rust types or
validation behavior. H.3c is complete as the value/type/reference/binding
foundation. Graph resolution, Project aggregation, reading, canonical writing,
validation, and Runtime lowering remain later work.

H.3d.1 adds Project-owned `Pitch::{Degree(i64), Hertz(FiniteF64)}` and
`Ratio::{Rational(Rational), Real(FiniteF64)}` Model values, independent of
Runtime Pitch/Tuning types. They preserve the selected variant and authored
numeric representation, including semantically invalid values that remain
structurally representable. Model Equality follows the wrapped type and
variant. `Ratio::numeric_cmp()` compares Rational and Real exactly using the
normalized Rational comparator, `FiniteF64::numeric_cmp()`, and bounded
integer comparison against the exact binary64 value. This numeric ordering is
not Model Equality and does not add `Ord`/`PartialOrd`. H.3d.3 implements
Project-owned `TuningDefinition` and the `TuningScale::{EqualDivisions,
Ratios}` tagged-union model. The Rust `scale` field maps to the existing flat
JSON `kind` form and does not add a JSON field. It retains authored values
without semantic validation or equal-division expansion; Runtime conversion
remains separate. H.3d.4 implements Project-owned `TempoMapDefinition` and
`TempoChange` values with Rational BPM/beat positions, ordered changes,
optional metadata, and no embedded sample rate. It preserves authored change
order and representable invalid states without Runtime time conversion.
H.3d.5 reviews the existing time-coordinate and range types, confirms the
Rational relative beat/duration policy, and adds no Model types or conversion
logic. Its detailed findings are recorded in
[`H3D5_TIME_AND_DURATION_REVIEW.md`](H3D5_TIME_AND_DURATION_REVIEW.md).
H.3d.6 completes the cross-model review and consolidates layout measurements
in [`H3D_MODEL_LAYOUT.md`](H3D_MODEL_LAYOUT.md). H.3e and later Project Model
domains are implemented incrementally. H.3e.1 adds only the Project-owned
`model::NoteEvent`, using existing logical ID, Rational, Project Pitch and
FiniteF64 types in the Project Format field order. It retains authored values
without semantic validation, time arithmetic, tuning resolution or Runtime
conversion. H.3e.2 adds Project-owned `SequenceInstance` with the existing
typed ID references, direct transform fields, format-default constants, and
a constructor that does not resolve the referenced Definition. It retains
representable semantic errors and does not expand transforms; sequence
expansion remains future work. H.3e.3 adds a separate `SequenceDefaults` value
for optional Tuning and Performance Tempo Map IDs. It retains unresolved
references; top-level precedence and the rule that nested child defaults do
not replace top-level context remain resolution behavior, not Model behavior.
H.3e.4 adds Project-owned `SequenceDefinition`, which directly owns its
defaults, explicit beat length, ordered notes, and ordered child instances.
Its ID remains an outer Project-map key. The model preserves authored values
and performs no validation, reference resolution, event clipping, or
hierarchical expansion.
H.3e.5 reviews Sequence references as a local ID-keyed graph: sharing and
cycles do not make Rust values recursively own one another. The specified
source IDs, instance path, and runtime-generated repeat indices are sufficient
for expansion provenance under the existing uniqueness/resolution/acyclicity
preconditions. A production Sequence map, resolver, semantic checks,
expansion, and Runtime resource limits remain unimplemented. H.3e.6 composes
the public H.3d and H.3e values in an integration test and records the final
review in [`H3E_COMPLETION.md`](H3E_COMPLETION.md); the Project-owned sequence
value model is complete, while the surrounding Project and execution layers
remain future work.

Asset Definitions identify external Project inputs by logical ID and
Project-relative path; optional SHA-256 File Hash stores the expected digest
bytes for raw file content. The Project Model parses and canonicalizes the
File Hash text representation but does not calculate or verify the digest. File
lookup, root confinement, hash verification and decoding belong to a host-side
Asset Resolver, outside core/DSP. Initial WAV decoding is the existing
RIFF/WAVE integer PCM16/24 byte decoder. Asset identity and File Hash are
distinct from decoded AudioHash and DSP Render Key. `audio_source` turns a
resolved, Project-rate Audio Asset into the existing in-memory positioned
source. `sampler` consumes Project-rate graph Audio, while `asset_sampler`
uses an Asset's native rate and explicitly samples to Project rate. The latter
is a Project expansion path, not a new DSP algorithm. Resolver APIs and
physical Project-root handling remain future work. H.3f.1 implements the
platform-independent `model::AssetPath` grammar and structural errors only;
H.3f.2 implements the fixed-size `model::FileHash` value and text conversion
only; H.3f.3 implements `model::AssetDefinition::Audio` and its declared WAV
format tag. These are Project-owned declarations, not loaded audio or a
resolved Asset Map, and they do not perform file access or semantic checks.
The value types reuse the checked AssetPath and expected FileHash without
changing their rules. Successful construction does not establish safe file
access or portability on every host. See
[PROJECT_FORMAT.md](PROJECT_FORMAT.md).

H.3f.4 reviewed the existing Control and Asset values against their specified
Runtime boundaries. It confirms that the Project Model retains authored
coordinates, values, references and metadata, while evaluation, frame
lowering, file resolution and decoded audio remain separate responsibilities.
The review record is in [H3F4_BOUNDARY_REVIEW.md](H3F4_BOUNDARY_REVIEW.md).
No Runtime code changed. That review also records a separate numerical finding
in Runtime Linear interpolation for finite extreme endpoints; it does not
change the Project `FiniteF64` range.

H.3f.5 retains the measured Vec/Box/String Model ownership and records its
Native/WASI layout and workload observations in
[H3F5_MODEL_LAYOUT.md](H3F5_MODEL_LAYOUT.md). H.3f.6 verifies that Asset,
Control, Binding, Musical Foundations, and Sequence values compose through
the public `functone-project` API; the final scope and deferred responsibilities
are recorded in [H3F_COMPLETION.md](H3F_COMPLETION.md). This completes the
Project-owned Asset/Control value-model milestone only. Project-root maps,
Reader/Serializer, validation, resolution, lowering, and Runtime integration
remain later work.

Render Targets separate instantiation from output conversion. A Target creates
one independent top-level Graph Instance; selected Audio, Control or Analysis
outputs share its render session and can optionally export to WAV, Control
JSON or Analysis JSON. Export range, PCM settings, clipping, dither, metadata
and filenames are downstream Artifact settings, not DSP Render Key inputs.
The current Runtime returns one requested port per public render call (while
capturing all ports of a node in that call), so a Target session API is still
needed to guarantee cross-output sharing for Impure nodes. WAV output currently
supports minimal PCM16/24 RIFF only, without metadata; the `functone-wasm`
crate currently exposes smoke/test code rather than Project/Artifact APIs.
Output path safety, file publication and artifact serializers remain future
work. See [PROJECT_FORMAT.md](PROJECT_FORMAT.md).

### Graph definitions and composition policy

The future model distinguishes reusable Graph Definitions from Graph
Instances. Definitions expose explicit named, typed Audio/Control/Analysis
ports and typed static Parameters; instances bind arguments and connect ports.
Definitions may contain built-in DSP nodes and other graph instances at
arbitrary finite hierarchy. Instances are encapsulated by their declared
interface; internal nodes are not implicitly addressable from outside.
Parameter values are static construction data resolved during graph
expansion, while evaluated signals flow through typed Ports. Static and signal
bindings have explicit tags: literal or local Parameter reference for static
values; node output, graph input, or Constant Control for signals. Constant
Control resolves an f64 Static Binding and then creates the existing constant
Control Signal. Parameter references are lexically scoped to the current
Graph Definition, with parent-to-child values passed through instance
arguments. No implicit type conversion or general expression evaluator is
introduced. Parameter defaults are direct typed literals; explicit arguments
take precedence, and an invalid explicit value does not fall back to a
default. Exact Parameter Type and Binding rules are recorded in
[PROJECT_FORMAT.md](PROJECT_FORMAT.md).

The initial twenty Primitive Operations have a Project-facing Catalog separate
from Runtime Rust variants, numeric ports and Render Key modules. It records
named ports, Parameter types/defaults, structural Parameters, reproducibility
and Project-to-Runtime mapping; `asset_sampler` is a Project lowering rather
than a new DSP algorithm. Its design contract is in
[OPERATION_CATALOG.md](OPERATION_CATALOG.md). A Rust Catalog is intended to be
the implementation source of truth; generation, validation and lowering are
future work.

Project Control is a scalar signal with no root-level `controls` collection.
The built-in `control_definition` value describes a Constant, frame-based
Curve, or Samples signal; the `control_source` operation lowers it to the
existing `ControlSignal`. Constant Signal Binding remains a separate inline
way to create a Constant Control. Curves in frames, Rational seconds, or
beats are converted to frame-positioned points before Runtime interpolation;
Linear therefore interpolates in frames, and beat-domain interpolation is a
future distinct feature. Runtime Control Content Hash, cache identity and
Exact/Pure classification continue to use existing DSP semantics. See
[PROJECT_FORMAT.md](PROJECT_FORMAT.md) for the data and conversion rules.

Definitions may express Track, Bus, Instrument, Effect, Mixer, Analyzer and
Modulator structures compositionally. Definition reuse, signal fan-out and
render-cache reuse remain separate: instances have independent arguments and
connections, and shared definitions do not cause result sharing. Definition
references and signal dependencies must both be acyclic. Initially, finite
hierarchy is statically bound and expanded to the existing flat Runtime DAG,
with provenance from runtime nodes back to project source locations. Runtime
DAG execution itself remains unchanged; expansion is future M5.2 work.

### Musical sequences and voice rendering policy

Project musical data stays above DSP. The existing `functone-seq` rational
beats, signed tuning degrees, arbitrary-Hz pitch, piecewise rational TempoMap,
polyphonic notes, and frame-based planning remain the behavioral foundation.
Project Sequence Definitions are reusable and instrument-independent;
instances may place, degree-transpose, rationally time-scale, amplitude-scale,
and finitely repeat them. Nested children use parent-relative beats, cannot
recurse, and expand into flat beat-domain notes before one tempo/tuning
resolution step. The Project JSON model has an explicit nonnegative Sequence
Length, ID-bearing ordered Note Event and Sequence Instance arrays, tagged
Degree/Hertz pitches, and explicit Duration and Gate. Event arrays retain
their stored order; hierarchy expansion has a deterministic depth-first
ordering, while any chronological sort is stable. Transforms use checked
Rational time arithmetic, degree-only checked transposition, and fixed
inner-to-outer amplitude multiplication order. Length does not crop events or
audio tails. These hierarchical Project structures are specified but not yet
implemented; `functone-seq` currently supplies the flat note/tuning/tempo and
per-note voice foundation.

Tempo and tuning are project resources, not global DSP state. Renderer
selection resolves before top-level Sequence defaults, then Project defaults;
Tuning and Performance Tempo Map resolve independently. A Tuning is required
for Degree pitches but not an empty or Hertz-only sequence. Beat-to-time
conversion requires a Tempo Map. There are no implicit equal-temperament,
440 Hz, or 120 BPM defaults. Project tunings use explicit equal-division or
period-ratio definitions and retain whether each ratio was authored as
Rational or f64; Runtime Tuning remains f64/Pure. Tempo Maps remain
piecewise-constant Rational/Exact and use the Project sample rate.

Musical beats, Rational seconds, and integer frame coordinates are distinct.
Placement is a tagged beat (with explicit map), seconds, or frame position;
the Performance Tempo Map and its Rational origin are separate. For map time
`T`, origin `a`, relative beat `b`, Placement time `p`, and sample rate `S`,
the absolute frame is `roundEven(S * [p + T(a+b) - T(a)])`. Origin defaults to
the Placement beat only when the resolved beat Placement and Performance Map
share the same logical map ID; otherwise it defaults to zero. Explicit origin
wins, and omitted versus explicit zero is retained. One formula covers Global
and Local tempo. Only the final absolute frame position is rounded to
nearest-even; Duration and Gate are differences between independently mapped
absolute endpoints. No intermediate frame rounding or implicit map
reinterpretation is allowed. `TempoMap::frame_at()` currently exposes only a
rounded frame, so an exact unrounded coordinate API may be needed; the runtime
API change is not implemented.

H.3d.5 reviewed the existing Project `TimePosition` and `TimeRange` against
these rules. Absolute Frame/Seconds/Beat coordinates stay distinct from
Sequence-relative Rational beats, lengths, Note Durations and Gates. The
Project Model adds no generic Duration enum or BPM/beat-offset newtype;
Runtime's validated beat and BPM wrappers remain separate. See
[`H3D5_TIME_AND_DURATION_REVIEW.md`](H3D5_TIME_AND_DURATION_REVIEW.md) for the
concept inventory, test review, and later-stage boundaries.

The initial sound-generation strategy creates one instance of a normal graph
per note and mixes each positioned voice. A note-to-graph mapping explicitly
binds only needed attributes to declared Parameters/Ports. Duration, Gate,
instrument Release and actual Audio Length remain distinct; tails may extend
past a finite Sequence Length and repeat boundaries do not silently cut them.
The specified `sequence_renderer` Project Node uses `per_note`, ordinary
Voice Graph Definitions, explicit typed `note_field`/`note_gate` bindings, a
selected Audio output and explicit output channel count. Renderer transforms
reuse Sequence Instance semantics. Voice audio is positioned relative to
note onset, placed without clipping, and summed in deterministic expansion
order; output extent includes both logical Sequence placement and all Voice
tails. No Note/Event/MIDI DSP port is added. This schema is a design decision
only. `NoteSequence::render_with()` already preserves order, negative
relative Voice positions, channel checks and weakest-class propagation, but
does not provide Project placement/logical extent or nonzero-position empty
output. Existing `mix()` likewise derives extent only from nonempty inputs.
The orchestration API, Voice-local Control conversion, and composition with
the flat Runtime DAG remain implementation questions. The specified Gate
signal is representable by a bounded-size Step Curve; an allocation-free
variant is only an optional optimization.
Resolved notes are runtime intermediates. Future sequence-aware instruments
may consume a whole resolved sequence for cross-note state and interaction
without replacing the shared sequence expansion and time/tuning resolution
stages.

### Identity and references

H.3a's model contract distinguishes JSON syntax, type invariants, structural
validity, semantic validity and Runtime validity. The model owns its values and
may retain representable semantic errors; validation reports without
normalizing or repairing model data. It stores no parser/source-map state,
Catalog instance, validation result, Runtime graph, cache or validated flag.
Simple records use public fields, while private checked construction is
reserved for types with invariants. No implicit musical defaults or editing
transactions are introduced at this layer.

The Project layer distinguishes persistent logical identity, content
identity, physical location, presentation labels, and runtime identity.
Persistent IDs are named ASCII strings matching `^[a-z][a-z0-9_-]*$`;
display names/descriptions may be Unicode. Namespaces are per definition
kind, while node IDs are local to a graph definition and port/parameter
namespaces are independent. Typed/contextual references use structured data
when they address multiple coordinates. They can name only a definition's
public interface, never an internal node in another graph.

Definition Location and structured Instance Path are separate coordinates.
The same reusable definition at two uses has two paths; repeat-expanded notes
also retain structured repeat indices and their source Note Event ID. Runtime
nodes preserve a mapping to these source coordinates for diagnostics. Logical
IDs remain independent of paths and are not implicit seeds or Render Key
inputs. Project Format now specifies concrete ID, type, Binding, reference and
mapping structures, including Project-relative Asset references and their
host-side resolution contract; see PROJECT_FORMAT.md and
OPERATION_CATALOG.md. H.3a implements the 14 namespace-specific typed ID
newtypes over the shared validated `LogicalId`; H.3b and H.3c.1/2a implement
root, Parameter Type, time-coordinate and simple Builtin value types. Remaining
model definitions and reference structs are later work. Single-coordinate references use typed
IDs; composite references use context-specific structs when those model types
are added. Definition maps use `BTreeMap` keyed once by ID, while ordered
authored collections use `Vec` so validation does not discard duplicates.
Model equality follows field equality: Map order is immaterial, Vec order is
significant, and source/diagnostic/validation state is excluded. Parsing,
reference resolution, validation and runtime expansion are distinct phases;
forward references are valid. Malformed ID syntax and duplicate JSON object
keys are structural errors; dangling/wrong-kind references, duplicate IDs in
authored arrays, type/scope violations and cycles are semantic errors retained
by a savable Project when representable, but they prevent lowering/rendering
of dependent Outputs. Project-wide diagnostics do not force unrelated Outputs
to fail. The planned Draft 2020-12 JSON Schema is generated from the Rust Data
Model and Operation Catalog and remains an external structural aid, not
Runtime's validation authority.

G.3 defines diagnostics as structured records with stable codes, severity,
stage, locations, blocked operations and execution context. External
Diagnostic Policy controls only eligible non-blocking Warnings and remains
outside Project JSON. Error severity does not prohibit saving a representable
semantic error; selected-output dependency scope determines render impact.
The contract is in [PROJECT_FORMAT.md](PROJECT_FORMAT.md). H.1 provides a
portable Rust diagnostic foundation. H.2a.2 selects an internal,
standard-library-only JSON parser. H.2a.3 implements the UTF-8/BOM input
boundary, incremental lexical tokens, raw number spelling and shared string
validation/decode. H.2a.4 adds iterative whole-document parsing, a private
post-order Arena, decoded-key duplicate Diagnostics, source spans and
error-time JSON Pointers. H.2f exposes the Parser's configurable limits and
sets their initial defaults.
H.2b adds validated borrowed/owned JSON number tokens, exact i32/u32 and
decoded-string i64/u64 conversions, and the common validated `LogicalId`.
H.2c adds `FiniteF64` using Rust's standard decimal parser, preserving signed
zero and subnormals while rejecting rounded infinities. Its equality/hash are
bit-based and its total ordering is distinct from semantic numeric comparison.
H.2d extracts the existing normalized `Rational` and `RationalError` into the
portable, standard-library-only `functone-math` crate. Both Project and seq
re-export/use that same type; seq keeps its existing public import path. The
Project-only fraction parser reuses strict integer conversion and delegates
normalization to `Rational::new`. Project depends on math, while math depends
on no other Functone crate; Project has no DSP, MIDI or seq dependency. Typed
Project parsing/validation, canonical serialization, Schema generation and
host/CLI integration remain future work. H.2e adds an owned flat `RawLiteral`
arena with canonical depth-first post-order storage. It owns exact JSON number
lexemes and decoded strings/keys; arrays preserve order and object keys sort by
decoded UTF-8 bytes. Conversion from a parsed subtree is iterative and does
not retain the source, SourceSpan, JSON Pointer, or parser Node IDs. The type
is available only for known literals whose expected type is unresolved under
the existing format rules; it does not accept unknown Operations or unknown
Project structure. Its read API is a read-only view. These preservation rules
inform H.6, but no production JSON writer is implemented here.
H.2f sets shared Native/WASM `JsonLimits` defaults (64 MiB input, depth 128,
4,096-byte Number, 8 MiB raw String and 1,000,000 JSON Nodes) and a separate
1,000,000-Node/64-MiB logical-text `RawLiteralLimits`. The crate-private
per-read conversion budget is cumulative and transactional; only successful
RawLiteral conversions commit usage. Text counts Number token bytes and
decoded String/key bytes, not heap use. Resource limits are outside Project
grammar and independent from Diagnostic retention. Resource/allocation
interruption is Incomplete; conclusive syntax/duplicate-key rejection is
Complete. Internal conversion invariants use a distinct internal Diagnostic,
not `invalid_json`. H.2 is complete as a parser/base-type foundation; Project
Reader, full report generation and Writer remain H.5/H.6 work.

### Numeric serialization and normalization

Saveable Project values serialize deterministically and canonical output is
idempotent. A LiteralValue may reload in a different retained form if the
expected-type resolution context changed; with the same context, the typed or
raw value representation follows its specified decoding rules.
32-bit integers are JSON numbers; all signed/unsigned 64-bit values are
canonical decimal strings. Rational values are reduced `n/d` strings with a
positive denominator and `0/1` for zero. Finite f64 values use shortest
round-trip JSON numbers, preserving exact bits including negative zero and
subnormals; non-finite values are invalid Project input. Human parameters
remain their entered real values in Project data and are quantized to Sample
only at explicit Runtime conversion. A Sample field stores raw Q4.28 i32.

Canonical output has deterministic schema-defined object ordering (format
version first, ID maps sorted), stable ordered arrays, UTF-8/no BOM, LF,
two-space indentation, and one trailing newline. Equivalent input spellings
may normalize, but JSON types are not coerced. Duplicate keys fail before map
construction. Defaults, inheritance, omitted fields, `null`, empty arrays and
empty maps retain distinct schema-defined meanings. Normalization changes
representation only; it does not optimize, flatten, expand, quantize or write
back resolved values. Shared Native/WASM serialization must be byte-identical
and remains separate from semantic Render Keys and existing hash encodings.

## MIDI boundary (M4.6)

`functone-seq::midi` parses and generates SMF byte slices and returns
sequence-domain values with track/channel provenance and structured
diagnostics. Filesystem access remains at the caller. MIDI tracks remain
separate sequence tracks, and tempo maps to the existing rational `TempoMap`.
Import does not render or select an instrument. Export reports losses and
uses deterministic event ordering. Core remains free of MIDI concepts.

## M0 workspace (proposed)

```text
Cargo.toml
Cargo.lock
rust-toolchain.toml
flake.nix
flake.lock
AGENTS.md
README.md
crates/
  functone-core/
  functone-dsp/
  functone-cli/
  functone-wasm/
  functone-seq/
docs/
.github/workflows/ci.yml
```

- core: portable audio types, graph and render interfaces (future).
- dsp: portable built-in processing (future); depends on core.
- cli: native binary named functone; depends on core/dsp as needed.
- wasm: thin bindings layer; depends on portable crates; no browser UI yet.
- seq: portable musical time, tuning, and note sequencing; depends on core/DSP
  and does not add music-specific types to core.

M0 creates only minimal compiling skeletons. Do not implement speculative interfaces or DSP. A simple version command and smoke tests are sufficient. WASM crate may use cdylib/rlib; introduce wasm-bindgen only if a minimal binding smoke test needs it, not a JS framework.

## Later separation (not required in M0)
- functone-seq: note representation, tuning, tempo, MIDI import/export.
- functone-project: versioned project model, validation and serialization,
  portable; depends on functone-math for shared numeric types.
- functone-math: shared exact numeric types; standard library only and
  independent of other Functone crates.
- functone-runtime: native filesystem/cache/process scheduling and render orchestration.
- functone-harness: external process protocol, VST3 adapter integration.
- functone-server: HTTP API and UI serving.
- functone-mcp: adapter over shared application operations.
- web/: UI; possible separate static browser-only app using WASM.

Portable dependency direction: DSP/seq/project -> core as needed; seq/project -> math; math has no Functone dependencies. Native runtime and WASM adapter consume portable libraries, never vice versa. Keep Git, LFS, filesystem, system clocks and process management outside portable crates. Do not require no_std; std is acceptable where supported on WASM.

## Audio model (M1)

Storage is signed i32 Q4.28 per sample, planar; conceptual indexing
`audio[channel][frame]`. Channels have equal frame counts; buffers require at
least one channel and allow zero frames. Their storage is private and channel
access uses slices. DSP intermediates may use wider integers or f64.

`FramePosition` is signed i64 and `FrameCount` is unsigned u64. Ranges are
half-open. A `PositionedAudio` pairs a position with a buffer; out-of-range
timeline reads return silence through a distinct API. Arithmetic and host-size
conversions are checked. Sample rate is explicit metadata; no implicit
resampling or channel conversion occurs.

PCM byte conversion is portable core functionality; file access belongs to
the native CLI. M1 supports PCM16/PCM24 RIFF WAV only. Sine generation is a
whole-buffer portable DSP operation and does not introduce a render graph or
fixed realtime block size.

See [numeric format](NUMERIC_FORMAT.md) for the Q4.28 contract.

## Rendering graph (M2)

The graph is a DAG with typed input/output ports; M2 implements Audio ports
only. Audio values are `PositionedAudio`; channel count is a runtime property,
separate from port count. Nodes have zero or more inputs and one or more
outputs. Outputs may fan out; each input accepts at most one connection.
Multiple inputs are combined explicitly by a Mix node. Runtime `AudioGraph`
construction rejects unknown nodes/ports, type mismatches, missing required
inputs, duplicate input connections, and cycles. The Project Data Model can
retain semantically invalid but representable states; lowering to this Runtime
DAG rejects issues in the selected Output dependency closure. Rendering
follows topological order and evaluates only dependencies of requested output
ports, once each, sequentially.

Mix uses a row-major Q4.28 coefficient matrix: rows are output channels and
columns follow input-port order, then channel order within each input. Products
accumulate in i128 and quantize/saturate once per output sample. The default
time range is the minimum contiguous range covering nonempty inputs; empty
inputs do not expand it. When all inputs are empty the output is empty at frame
position zero. Out-of-range input samples are silence.

## Reproducibility utilities (M3)

Core exposes streaming SHA-256 Content/Positioned hashes, shape-checked Audio
Diff statistics, A-B null buffers, and in-memory PCM Freeze. The DSP layer
builds versioned Render Keys and owns cache policy/storage. Its first storage
is process-local memory; portable core remains free of filesystem, network,
clock, and entropy dependencies. Pure cache entries include runtime identity;
Impure nodes are evaluated every request. M3 does not persist cache entries.

Module protocol will support generation, transformation, multiple inputs/outputs and analysis. Do not commit to trait signatures, serialized project format, cache layout or buffering strategy in M0.

## Basic sound sources and controls (M4.1)

The graph carries distinct `Audio` and scalar `Control` values. Control values
are finite `f64` and may be constant, a frame-positioned point curve, or an
explicitly positioned sample sequence. Constants apply at every frame;
curves hold endpoint values outside their point range; sampled controls return
zero outside their half-open stored range. Curves must be nonempty, finite,
and strictly ordered. Step and Linear segments are supported. A Linear segment
interpolates in `f64` and is Pure; constants, Step segments, and sampled
values are Exact. Audio and Control ports are never implicitly converted.

M4.1 adds controlled sine generation, additive sine components, scalar-control
FM and PM, and seeded white noise. Oscillator phase is measured in cycles at
frame zero. It emits `sin(2π phase)` and advances after each frame by that
frame's instantaneous frequency divided by sample rate, preserving continuity
under frequency modulation. FM changes instantaneous frequency before
integration; PM adds a control-scaled phase offset in cycles. Additive output
is summed without normalization and quantized once per frame. Noise uses fixed
SplitMix64 and explicit seeds, with no ambient entropy. Floating-point
oscillators and interpolation are Pure; seeded integer noise and raw control
data are Exact. M4.1 does not introduce musical time, note naming, MIDI,
samplers, analysis, or filters.

`ControlGain` is an explicit Audio × Control node that evaluates controls at
the positioned audio frames, preserves the audio range and shape, and
quantizes each output sample once. Additive, FM, and PM graph nodes accept
Control input ports for amplitude envelopes; their other controls represent
frequency or dimensionless modulation according to the operation contract.
Frequency controls are Hz. Amplitude controls are linear multipliers with
`1.0` as the +1.0 Q4.28 / 0 dBFS reference; values may exceed [0, 1]. FM
modulation is dimensionless and scales frequency deviation in Hz. PM
modulation is dimensionless and scales phase depth in cycles.

## Musical time and sequencing (M4.2)

`functone-seq` owns rational beat positions/durations, rational BPM tempo maps,
arbitrary-ratio tunings, and note events. A beat is a quarter note. Tempo maps
are piecewise constant; their base tempo applies before their first change and
each change applies from its beat onward. Beat zero corresponds to frame zero.
Conversion integrates all crossed tempo segments in checked rational
arithmetic and rounds only the final absolute frame position to nearest-even.
Note/gate frame lengths are differences between independently converted
absolute endpoints. Tempo ramps and PPQ are not part of M4.2.

Tunings map signed degrees through a repeating ratio list under any finite
period ratio greater than one. They can generate equal divisions but do not
special-case 12-TET or assume an octave. Arbitrary positive Hz pitches are
also accepted. Frequency calculation uses floating point and is Pure.

Note sequences allow polyphony. Each event carries start beat, note duration,
gate duration, pitch (scale degree or Hz), and linear amplitude. Planning
resolves each absolute boundary separately. A voice-render callback receives
the planned frame positions and produces audio relative to note onset; its
buffer may extend before onset or past gate end to include attack/release.
The sequencer shifts and combines these voices with the existing explicit Mix
Matrix. A `RenderedVoice` supplies its intrinsic classification; the
`RenderedSequence` result propagates the weakest class from its renderers and
pitch/tuning resolution. Degree lookup is Pure, direct-Hz planning and
integer-time mapping are Exact. No MIDI, realtime voice limits, or event-loop
scheduling is added.

## Sampler (M4.3)

The sampler is a DSP transform over an in-memory `AudioBuffer`; a typed Audio
graph input may provide a `PositionedAudio` from a fixed source or another
DSP. The source timeline position is ignored for local sample indexing. A
validated half-open source range and an initial local position define the
read region; output start and length independently define timeline placement.
Output channel count is inherited from the source.

Source and output sample rates are explicit. For each output frame the read
head advances by `playback_rate * source_rate / output_rate` source frames.
Playback rate is a per-frame Control value: 1 preserves speed, 0 holds the
current location, positive values move forward, and negative values move
backward. The read occurs before advancing; controls are sampled at the
absolute output frame. This is explicit sample-rate conversion inside the
sampler, with no implicit graph conversion.

Nearest Neighbor chooses the nearest source frame with ties-to-even. Linear
interpolation uses adjacent raw Q4.28 samples, treats missing One Shot taps as
silence, applies linear amplitude, and quantizes/saturates once per output
sample using the Q4.28 ties-to-even rule. The operation does not normalize.
Neither method applies an anti-alias filter; playback that skips source frames
can alias.

One Shot reads only the source range and yields silence outside it. Forward
Loop and Ping Pong Loop map positions into an explicitly nested, non-empty
half-open range. Forward Loop wraps modulo its frame length and wraps the
linear interpolation tap at the end. Ping Pong reflects without repeating
turnaround endpoints; a one-frame loop holds its only sample. Empty loop
ranges are rejected. Initial positions are mapped into the chosen loop. No
crossfade or gate-triggered release behavior is implemented. Fractional
read-head accumulation makes sampler nodes Pure; same-rate, 1.0 playback with
Nearest Neighbor is nevertheless bit-exact and covered by a shared vector.

`functone-seq` can drive a sampler per note: target Hz divided by the
recorded reference Hz sets the playback-rate multiplier. Note/tuning resolution
stays outside DSP. Examples decode optional WAV input in the native example
program only; neither core nor DSP accesses files.

## Filters, EQ, dynamics (M4.4)

Biquad filters use RBJ Audio EQ Cookbook coefficient equations, normalized by
`a0`, and direct-form I difference equations. Frequency controls are Hz and
are sampled at each absolute input frame; Q, gain dB and shelf slope are
sampled likewise where applicable. Constant parameters reuse coefficients;
changed parameters replace coefficients while preserving each channel's two
input and two output history samples. Every render starts histories at zero.
Invalid parameters, non-finite coefficients, or a non-finite state/output fail
the render. Each output sample is converted from f64 once through Q4.28
nearest-even rounding and saturation.

Supported modes are Low Pass, High Pass, constant-peak Band Pass, Notch,
Peaking EQ, Low Shelf, High Shelf, and All Pass. Frequency is strictly
between zero and Nyquist; Q is positive for Q-based modes (shelves do not use
Q), and shelf slope is in `(0,1]`.
Peaking/shelf gain is dB relative to normalized amplitude 1.0. Cascading
ordinary Biquad graph nodes builds multi-band EQ.

Compressor detector level is the maximum absolute normalized amplitude across
detector channels. It maps to dBFS using `20*log10(level)`; silence is negative
infinity and yields unity gain. A lookahead L examines inclusive absolute
frames `[t,t+L]`; missing detector frames are zero. The same detector drives
every main channel. External sidechain channel count is independent and its
range aligns by absolute frames. Lookahead is analysis only: main output
position, channel count, and frame count are unchanged.

Hard knee follows the threshold/ratio static curve. Soft knee quadratically
blends uncompressed and compressed dB regions. Gain reduction uses a linear
gain-domain one-pole smoother. For attack or release N frames its coefficient
is `exp(-1/N)`; N=0 applies the new gain immediately. Initial gain is unity.
Threshold and makeup gain are per-frame Controls in dBFS/dB. Linked gain is
common across main channels, preserving stereo balance.

Sample Peak Limiter uses forward peak lookahead, immediate gain reduction,
and a release one-pole toward unity. Ceiling is dBFS. A final raw-Q4.28 guard
ensures quantization does not exceed the requested sample peak. There is no
artificial output delay. Sample Peak limiting checks stored samples only; it
does not detect reconstructed inter-sample peaks as a True Peak limiter would.
Filters, compressor and limiter are Pure, with fresh local state for every
render. No automatic normalization or tail extension occurs; callers
explicitly pad input when they need more filter decay frames.

Exact coefficient tables and compressor/limiter equations are specified in
[DSP_M4_4.md](DSP_M4_4.md).

## Analysis modules and data (M4.5)

Analysis is a first-class, immutable, tagged graph value on a dedicated
`Analysis(kind)` port, alongside Audio and Control. Port kinds distinguish
Peaks, Levels, Waveform, Spectrum, Spectrogram, NoiseFloor, DynamicRange,
Loudness, and PeakNormalization; incompatible subtype connections fail
validation. Results use shared `Arc` storage for large arrays. Analysis nodes
may be requested as graph outputs, have inputs and dependencies, and
participate in hash/cache/reproducibility propagation. Conversion to Control
is always explicit. Nodes can emit a bundle of typed values; peak
normalization emits Audio and its structured rational gain record.

Analysis scope is an optional absolute half-open frame range intersected with
the actual PositionedAudio range. No out-of-range silence is included.
Integer peak data and waveform min/max are Exact; level statistics, FFT/STFT,
noise/dynamic estimates and loudness use f64 and are Pure. See
[DSP_M4_5.md](DSP_M4_5.md) for the range, units, algorithms, output layouts,
resource limits and loudness caveats.

M4.5 FFT/STFT use RustFFT in f64, reusable per-request plans/windows and
checked resource bounds. Loudness requires explicit Mono or Stereo layout;
True Peak is tagged NotMeasured. No image generation, generic tensors,
surround guessing, filesystem access, persistent cache or M4.6 MIDI behavior
is introduced.

AI4a also adds a separate native CLI observation path: `functone analyze`
reads standalone PCM16/PCM24 WAV files and uses the portable
`functone-analysis::time_domain` Core. This is not a Project Analysis Node,
does not render or modify a Project, and does not map WAV frames to Project
time. The Core has no file I/O or serialization; the CLI owns bounded file
reading, hashing, argument parsing and JSON output. CLI dependency features
exclude the unrelated Matching Pursuit modules while the analysis crate's
existing default feature remains compatible.

AI4b.1 adds the `spectral` analysis-crate feature backed by the workspace's
existing RustFFT dependency. The CLI enables `time-domain` and `spectral` but
not `matching-pursuit`; the analysis crate's default feature list is unchanged.
Spectral analysis consumes the same decoded planar Q4.28 buffer and remains
free of file I/O and JSON serialization. FFT plan, working vectors, window
coefficients and accumulated bin powers are reused within an analysis call.
The command computes no FFT unless `--spectral` is requested.

AI4b.2 keeps Spectral Features and Temporal Spectrum in that same portable
feature. The FFT loop feeds average-spectrum features, adjacent-window Flux,
and temporal buckets from the same transformed windows; it does not retain a
spectrogram. Features are calculated from the average linear bin Power.
Temporal intervals assign FFT windows by observed center, while coverage
records the actual sample hull and may overlap interval boundaries. Compact
reports retain only overall interval values; detailed reports add per-channel
values. Both interval and output-cell limits are checked before FFT work.

AI4b.3 adds an independent optional `loudness` feature backed by the pinned
safe-Rust `ebur128` API; the CLI and WASI smoke target enable it without
enabling Matching Pursuit. It shares the existing decoded planar Q4.28 input,
keeps meter state and JSON outside unrelated Runtime/DSP processing, and does
not alter the M4.5 Analysis Node or render output. Mono/stereo loudness,
per-channel True Peak, and their work bounds live in `functone-analysis`;
standalone WAV I/O, bounded range selection and Report v1 serialization stay
in the CLI. The dependency's True Peak method is implementation-defined and
the current report names its exact crate version and limitations.

## Graph Project Model boundary (H.3g.1)

The H.3g Graph Model design reuses the Project-owned typed IDs, Parameter
Definitions, Port Types, Analysis Kinds, Literals, Bindings, Asset and
Sequence references. It does not store Runtime `AudioGraph` values. Project
Graph/Node/Port names are mapped explicitly to Runtime numeric Node/Port IDs
during later lowering; Project `OperationId` values map to existing `AudioOp`
through the H.4 Catalog. Graph Instances and Sequence Renderer/Voice remain
Project orchestration and are not Runtime DSP variants.

Graph Output `source` is optional for an editable incomplete Graph. Its
omission is a saveable semantic incompleteness; canonical output omits that
field, while JSON `null` and malformed source bindings are structural errors.
This field-specific rule preserves the existing distinction between Project
Model retention, Savability, and selected Output dependency Renderability.
The detailed model boundary and staged implementation plan are in
[`H3G_MODEL_DESIGN.md`](H3G_MODEL_DESIGN.md). H.3g.1–.3 are complete;
H.3g.4 adds the Primitive-only `PrimitiveInputBinding` value and resolves the
Single/Multiple JSON-shape versus semantic-arity boundary. H.3g.5 adds public
Primitive and Graph Instance Definition values with external NodeId keys and
the existing binding/reference scopes. H.3g.6a adds the Renderer-owned Voice
reference and its selected Output/Arguments/Inputs. H.3g.6b adds the Mode and
Renderer Definition with fixed typed defaults and resolves U02. H.3g.6c
integrates all three Node kinds, Kind/Metadata APIs, and consuming `From`
conversions, completing H.3g.6. H.3g.7 adds the Project-owned
`GraphDefinition`, aggregating the four typed maps with `GraphId` external to
the value; the Project Root remains H.3i. H.3g.8a has completed its boundary
and ownership investigation and documentation, recorded in
[`H3G_BOUNDARY_REVIEW.md`](H3G_BOUNDARY_REVIEW.md). H.3g.8b–8e and H.3g.9,
H.3h, H.3i, Reader/Serializer/validation and Runtime lowering remain future
work. H.3g.8a's record preserves the current Project/Runtime separation and
does not select a new NodeDefinition ownership layout.

## Early CLI vertical slice (E1)

Historical record: the narrow Project v1 reader and CLI bridge described here
were removed by AA3c.2. They are preserved in Git history and are not part of
the current Engine input path.

The approved E-series priority does not wait for the complete H.3/H.5–H.9
Project pipeline. E1 adds `functone_project::reader::read_early_graph_project`,
a narrow projection backed by the existing bounded JSON parser and Graph
Model. It accepts only a v1 Project containing one Sine Graph and rejects
unsupported nonempty structures rather than dropping them. The API does not
expose parser Arena details and does not claim to implement the general
Project Root or Reader.

The native CLI validates the requested Graph/Output and lowers the accepted
Sine to existing `functone_dsp::AudioGraph`/`AudioOp::Sine`; the existing core
PCM24 WAV encoder writes the result. Runtime types remain out of
`functone-project`. This targeted CLI bridge does not change the Project Model
or Runtime contracts and is not the general Graph Resolver, Validator,
Lowering layer, Target model, or WASI/WASM Project CLI. See
[`EARLY_CLI.md`](EARLY_CLI.md) for exact fields, constraints, and command.

## AI4c.1 DAG Node Output observation

Historical record: this section describes the original Project v1 Node Output
path. Current Node Output is provided by the Project v3 scheduler.

The bounded native CLI can select one top-level Audio Node Output by Project
Graph, Node, and Output Port IDs. It resolves the Project Node ID to the
existing lowered Runtime node, then asks `AudioGraph` to evaluate that node as
the requested root. Its upstream Audio, Control, and Sidechain dependencies
remain part of evaluation; downstream nodes are not part of the observed
signal. Sequence compositions retain their existing source preparation and
composition lowering path. This is an observation of an existing DAG signal,
not Solo Render or Source Separation. Node Output WAV conversion continues to
use the existing PCM encoder and does not add a Project Output definition.
The bounded implementation and equivalence evidence are recorded in
[`AI4C1_COMPLETION.md`](AI4C1_COMPLETION.md).

## AI4c.2 bounded multi-output Node Taps

Historical record: the Version 1 Stem Request below belonged to the retired
Project v1 renderer. Current Stem Render uses the Project v3 output contract.

The native `stems render` command accepts a separate, strict Version 1
Stem Request and observes several top-level Audio Node Outputs in request
order. It reuses Project inspection, Composition source preparation, lowering,
and one Runtime Cache for root evaluation. Each output retains its own Audio
shape and is encoded one at a time. The Request remains CLI-only; no fixed
Track or Project Stem model is introduced. Taps are not Solo Renders or Mix
Contributions, and arbitrary collections are not guaranteed to reconstruct a
final mix.

Output WAVs are staged before a new-only output directory is created. Staged
files are hard-linked into that directory without replacement, and
`manifest.json` is linked last as the completion marker. Ordinary failures
clean up files created by the command. This does not promise a crash-atomic
directory swap, durable publication, or concurrent-writer atomicity for the
whole collection. See [`AI4C2_COMPLETION.md`](AI4C2_COMPLETION.md).

## AI4c.3 Stem analysis boundary

`stems analyze` treats a completed Stem Manifest as a bounded artifact index.
The Project Reader's strict JSON parser validates its version, duplicate keys,
field types and declared audio shape. Selected `<id>.wav` artifacts are opened
without following symlinks, read once within the WAV byte limit, hash-checked,
shape-checked and passed in memory to the existing `analyze` pipeline. Unselected
WAV artifacts are not read. Reports and their Analysis Manifest are staged in a
new-only output directory; `analysis-manifest.json` is linked last.

Render-time `--analyze` hooks after each Node Tap has been evaluated. WAV
Domain receives the encoded artifact bytes. Internal Domain receives the
selected Q4.28 Runtime AudioBuffer directly, with no PCM conversion, clamp or
normalization. Time-domain and Spectral cores support this raw signal domain;
PCM full-scale counts are null/not applicable. The current EBU meter's accepted
input range has not been verified for out-of-range Q4.28 amplitudes, so internal
Loudness and True Peak return an explicit error. `both` does not blend values:
it writes independent reports for each domain.

Analysis Report v1 is reused. Stem/domain/provenance and WAV-local to Node-local
mapping metadata are added to the reports; report source hashes identify the
actual WAV bytes only for WAV Domain. The Analysis Manifest records the
completed Render Manifest hash and per-report hashes. Project SHA-256 copied
from that Manifest is recorded provenance, not revalidation of Project or
external Assets. Summary rows are descriptive measurements of Node Taps, not
Mix Contribution estimates. See [`AI4C3_COMPLETION.md`](AI4C3_COMPLETION.md).

## AI4d analysis-guided editing boundary

AI4d verifies a command-level feedback loop that composes the existing
Inspection, Reference, Timeline, Render, Analysis, and Semantic Edit surfaces.
Measurement stays descriptive: neither the CLI nor the workflow decides
whether a mix is good, identifies a musical cause, or applies automatic Gain,
EQ, dynamics, or normalization. The authoring actor states an objective and
hypothesis, checks Definition sharing, applies a supported edit to a copy,
then compares like-for-like before/after reports and records a decision.

This milestone added no Production evaluator or comparison command. The
repeatable integration record and fixture-based regression are in
[`AI4D_COMPLETION.md`](AI4D_COMPLETION.md). AI4 is complete for this bounded
offline CLI workflow. AI5a measured that shared multi-root Stem rendering is
cheaper than five independent CLI processes for the tested fixture. AI5b.1
profiled inner phases and found GM source synthesis dominates the Jazz 32-bar
fixture; it also identified input hashing on the uncached single-root path as
a smaller candidate. AI5b.2 skips Render-Key-only operation and input hashes
when no Runtime Cache is supplied; the Cache-enabled key path remains
unchanged. The recorded FBlue Full Render median moved from 1.302 s to 1.178 s
with identical WAV bytes. These measurements do not define durable Cache
identity, invalidation or storage. AI5c is the Scaling & Cache Decision
stage. AI5d Persistent Render Cache is formally Deferred and remains
unimplemented; it is not required to complete AI5. AI5e implements bounded
WAV Range Decode: the full file is still read, structurally validated and
SHA-256 hashed, while only selected PCM frames are decoded to Q4.28. The
16,000,000 `analysis_channel_frames` limit applies to selected frames when a
Range is requested and to all frames otherwise. WAV input bytes remain capped
at 64 MiB. Range-specific report positions remain absolute WAV-local frames.
Streaming analysis and partial file I/O remain unimplemented. AI5f completes
the bounded iterative workflow integration and AI5 is complete for the Early
CLI scope. AI5d remains Deferred, while AI6 and M5.1 remain pending/deferred.
The AI5f workflow record includes the final integration observations. See
[`AI5A_COMPLETION.md`](AI5A_COMPLETION.md),
[`AI5B1_COMPLETION.md`](AI5B1_COMPLETION.md), and
[`AI5B2_COMPLETION.md`](AI5B2_COMPLETION.md),
[`AI5B3_COMPLETION.md`](AI5B3_COMPLETION.md),
[`AI5C_COMPLETION.md`](AI5C_COMPLETION.md),
[`AI5E_COMPLETION.md`](AI5E_COMPLETION.md), and
[`AI5F_COMPLETION.md`](AI5F_COMPLETION.md).

## AI5b.3 render-local GM Source reuse

During Sequence preparation, one bounded source cache is scoped to the
`render_project_outputs` request and shared across its scheduled Voice Graph
renders. Its typed identity uses only the actual GM generation inputs, with
exact floating-point bit patterns. Successful mono, frame-zero buffers are
held as `Arc<PositionedAudio>`; AudioGraph Source evaluation and the no-Envelope
Sequence mix path borrow/share those payloads. Envelope and all later Voice,
Sequence, and Composition processing still runs per occurrence. The cache
holds at most 256 entries, 16 MiB logical Q4.28 payload and 4 MiB per entry;
capacity pressure bypasses insertion and falls back to normal generation.
Validation and Resource checks run before lookup. This is a render-local
optimization, not a Runtime Render Key change or durable Cache identity. Its
benchmark and exact-key limits are documented in
[`AI5B3_COMPLETION.md`](AI5B3_COMPLETION.md).

## Architecture alignment and retirement direction (AA1)

This section records the AA1 pre-cutover decision. AA3b made Manifest v3 the
sole current Plugin Manifest. AA3c.1 retired Project v2, and AA3c.2 retired Project v1. Project v3 is now the sole Engine Project input.

AA1 selected ABI v2 and Manifest v3 as the forward Plugin contracts, and
Project v3 as the low-level frame-based Plugin graph document. AA3a retired
ABI v1 execution, AA3b retired Manifest v1/v2 acceptance, and AA3c.1/.2
retired Project v2/v1. Old environments may be reproduced from a pinned
historical revision or release.
The Engine owns integer sample-frame execution, typed graph operations,
deterministic numeric behavior, bounded resources, authorization, and safe
failure. A separate SDK may own beats, tempo maps, tracks, arrangements, and
lower them into canonical frame-based Project v3.

The version-boundary question is resolved: current CLI Project v3 is the
authoritative strict frame-based Plugin graph plus static data. The M5.1
Project Model is historical high-level authoring design material, not another
wire format. AA1 itself made no Production changes; later-stage completion is
recorded separately. The migration inventory, UP-01–10 dispositions, and
gates are recorded in the
[AA1 Architecture Audit](AA1_ARCHITECTURE_AUDIT.md).
