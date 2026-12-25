# Decisions and design direction

## MP13a — External plugin boundary

- ABI v1 uses a Core WebAssembly module (`wasm32-unknown-unknown`) with
  versioned little-endian byte requests, 32-bit linear-memory offsets, and
  planar Q4.28 `i32` audio. ABI, request, Manifest, and plugin package
  versions are distinct.
- A portable `functone-plugin-api` crate contains only ABI values and byte
  encoding. A separate native `functone-plugin-host` owns bundle I/O and the
  optional Wasmtime 31 runtime. Core/DSP/Project crates do not depend on the
  host. CLI support is opt-in through `plugin-wasmtime`.
- Plugin execution is explicit. The host accepts a bundle directory, validates
  its strict Manifest and module digest, forbids module imports, and applies
  bounded memory and per-export Fuel. Manifest capability and reproducibility
  declarations are not trusted assertions.
- MP13a runs standalone Source smoke tests only. Project references, effect
  invocation, and Sequence integration are deferred to MP13b; the authoring
  SDK and wider integration review are MP13c.

## MP13c — Portable SDK and static Plugin Parameters

- Preserve ABI v1's fixed byte records and 24-byte Parameter descriptors.
  Extend Manifest v1 compatibly with optional numeric bounds, string byte
  limit, and typed default fields; old empty Parameter arrays remain valid.
- Project Voice Graphs supply static literal values. The Host resolves
  defaults, validates type/range/finite/string constraints, and owns the
  descriptor and referenced bytes through one Create or Process call. The
  exact resolved values are sent to Create and each Process call. Automation
  remains unavailable, and output must be independent of contiguous block
  partitioning.
- Bundle identity is Plugin ID, package Version, ABI and Module digest.
  Seed, static Parameters and channel setup are Node configuration, not Bundle
  identity. A single invocation still authorizes one Module digest per Plugin
  ID; no dynamic registry is introduced.
- The portable SDK provides checked byte decoding, Q4.28 helpers and a Source
  lifecycle trait. It does not own a Guest allocator, issue host services, or
  provide an unsafe memory view. Independent languages may implement the ABI
  directly. Any future unsafe Guest-memory adapter must remain outside
  Portable Core and document bounds and ownership.
- External Plugin Sources remain Impure and skip persistent renderer Cache.
  No Project can grant execution permission. The Native CLI accepts an
  explicit Bundle mapping or resolves a locally installed Bundle that the user
  explicitly installed; explicit mappings take priority and mismatches never
  fall back. Manifest and module digest are revalidated for each Project use.
  Plugin Effects, automation, external assets, MIDI events, GUI, and native
  CLAP/VST3 adapters remain deferred.

## AI6b.3a — Resource accounting interpretation (audit finding)

- Treat current `intermediate_channel_frames` as a cumulative logical output
  and Sample-work budget, not a peak-live-memory estimate. Resource Usage is
  estimated planning data; it is not observed heap or RSS.
- Preserve all existing independent limits and fail-fast validation. Do not
  infer that the cumulative budget covers graph liveness, f64/i128 scratch,
  encoded WAV overlap, or allocator-retained pages.
- At the time of this audit, the graph evaluator retained all reachable
  outputs through root completion, and graph Mix / zero-tail Audio Pad had
  deep-copy paths. The audit made these candidates for measured investigation,
  not approval to change ownership or Resource semantics. AI6b.3b and AI6b.3c
  preceded the later AI6b.4 experiments.
- Evidence and code references: [`AI6B3A_RESOURCE_MEMORY_AUDIT.md`](AI6B3A_RESOURCE_MEMORY_AUDIT.md).

## M5.1 — Project serialization policy (policy only)

- JSON is the sole standard project serialization format. TOML, YAML, JSON5
  and a custom DSL are not co-standard formats. JSON is a declarative,
  language-neutral interchange document for people, GUI, CLI, agents and
  external tools such as jq. Native and WASM share the logical model and
  serialization contract.
- Project Data Model, Project Serialization Format, and External
  Authoring/Generation Language are separate concepts. The model is typed;
  JSON serializes it. Project JSON itself has no general evaluation facility.
  Nix, Python, JavaScript, Rust, or a future DSL may generate JSON externally.
  Generated JSON may be an intermediate artifact; Functone neither evaluates
  its generator nor reconstructs it after JSON edits.
- Declarative reuse remains in scope for future model design: reusable graph
  definitions and references, instances, typed ports, static parameters and
  bindings, and hierarchical composition. Their concrete Project Format
  decisions are recorded in the subsequent M5.1 sections and
  PROJECT_FORMAT.md.
- Standard output is deterministic UTF-8 JSON without BOM, uses LF, two-space
  indentation and a final newline, and orders object keys deterministically.
  Meaningful array order is preserved. No timestamps, runtime details or
  random values are inserted automatically. Root field order is fixed by the
  M5.1 root-structure decision; component-specific field order and
  defaults/omission are specified incrementally in PROJECT_FORMAT.md. Exact
  canonical f64 writer/parser choices and whether to adopt RFC 8785 remain
  implementation/design questions where not otherwise specified.
- Project serialization is distinct from semantic hashes and Render Keys.
  Whitespace and key-order changes must not affect render identity. Existing
  audio/control/analysis hashes and Render Key schemes are unchanged here.
- The logical model is initially representable as one JSON document, while
  remaining independent of physical file placement so future projects may
  split graph, sequence or tuning data into files. Project directory layout,
  reference resolution, namespaces, assets and Git LFS are not decided.
- Project semantics and UI state are conceptually separated into Project,
  Presentation, and Workspace. Their persistence layout remains undecided.
- A Project Format version is required and is independent of the Functone
  release, DSP implementation versions, Runtime Identity and Git commit.
  Compatibility, strict unknown-structure handling and explicit Migration
  policy are specified in PROJECT_FORMAT.md; their implementation remains
  future work.
- This decision defines no data model, JSON schema, Rust types, dependencies,
  serializer, crate, graph expansion, CLI, or WASM API.

## M5.1 — Graph abstraction and composition policy

- The future Project Data Model distinguishes reusable Graph Definitions
  from Graph Instances. A Definition conceptually exposes named, typed input
  and output ports and typed Parameters, and contains internal nodes and
  connections. An Instance references a Definition, supplies static
  Arguments, and connects its input ports. Built-in DSP nodes and instances
  are composable processing units. Zero-input and multi-input/multi-output
  definitions are allowed.
- Port types follow the existing Audio, Control, and typed Analysis kinds.
  Static Parameters are resolved during graph expansion; Ports carry
  evaluated signals. Time-varying numeric modulation uses Control where a DSP
  node supports it. Static values become Constant Control only through an
  explicit tagged Signal Binding; no shorthand or implicit reverse conversion
  is used. Parameter Types are distinct from Port Types and use tagged objects.
- Static Binding is explicitly `literal` or a lexically scoped reference to a
  public Parameter in the current Graph Definition. Signal Binding is
  explicitly `node_output`, `graph_input`, or `constant`. Graph Instance
  Arguments use Static Bindings; Node inputs and Graph Output sources use
  Signal Bindings. Child arguments receive parent Parameter values explicitly;
  children cannot access ancestor scope. An explicit Argument takes
  precedence over the Definition default; invalid explicit values do not
  fall back. Omitted Arguments use a default if present, otherwise remain
  unresolved. Omission and explicit default-equal values remain distinct.
- Initial Parameter Types include primitive, semantic, array, enum, and named
  built-in structured types. Bindings are whole-value only for composites;
  literals are opaque data. Types match exactly, with no implicit widening,
  semantic conversion, or unit conversion. Human-facing gain/amplitude values
  use f64 and are quantized to Runtime Q4.28 only during explicit Runtime
  construction; raw Sample fields use i32. Simple inclusive min/max constraints
  may validate ordered numeric Parameters. Defaults are direct typed literals,
  not expressions. Static expression evaluation, nested field bindings, and
  user-defined Record/Union types are excluded; external authoring programs
  may generate JSON under the M5.1 serialization policy.
- Structural Parameters that determine a Primitive's port shape, port types,
  or AnalysisKind are initially literal-only and cannot be exposed as Graph
  Parameters. The Operation Catalog declares these constraints. Project-wide
  sample rate is supplied from settings at Runtime construction; it is not
  redundantly stored per Node, and Asset source rates remain distinct.
- Rationale: separate static construction from evaluated signals so graph
  shape and Runtime configuration cannot change implicitly during rendering;
  tagged bindings make literal data, references, and signal flow
  unambiguous to editors and generators. Lexical scope preserves graph
  encapsulation, while omitting expression evaluation keeps Project JSON
  declarative and leaves computation to external authoring tools or explicit
  DSP nodes. Exact type matching avoids silent precision, semantic, and unit
  changes; the Runtime conversion boundary is where documented quantization
  belongs.
- Definitions can contain instances of other definitions at arbitrary finite
  hierarchy. Track, Bus, Instrument, Effect, Mixer, Analyzer, and Modulator
  are compositions or UI classifications, not special model primitives.
- Encapsulation is explicit: an instance may access only declared public
  input ports, output ports, and Parameters. Internal node settings and
  unconnected internal inputs are never implicitly exposed or directly
  overridden by an instance. GUI/external authoring tools may create explicit
  interface declarations such as expose-as-parameter/control/output.
- Definition reuse, signal fan-out, and Render Cache are distinct. Multiple
  instances of one Definition are independent; editing that Definition
  changes all referencing instances, while each instance's arguments and
  input connections are local. Definition reuse alone never shares execution
  results and does not alter Exact/Pure/Impure or Render Key cache rules.
- Definition-reference cycles and signal cycles are semantic Project errors:
  preserve them in a savable Project, but reject lowering/rendering for
  dependent Outputs. DSP-internal state/feedback remains permitted. Static
  hierarchy is expanded with parameter binding to the existing flat Runtime
  DAG initially; direct hierarchical execution is not required. Expansion
  preserves source provenance for diagnostics.
- This policy does not define JSON schema, concrete node/port identifiers,
  namespaces, expansion implementation, UI support, or sequencing/voice
  integration. The latter remains future Project Format design work.

## M5.1 — Musical sequence, tuning, tempo and graph integration

- Musical positions, tuning degrees, and tempo remain in the sequence/project
  domain. DSP continues to receive resolved frame positions, frequency,
  amplitude, and Audio/Control/Analysis signals; no musical concepts enter
  `functone-core` or DSP. Existing `functone-seq` Rational, Tuning, TempoMap,
  NoteEvent, and scheduling semantics are the reference implementation.
- Project data distinguishes reusable, instrument-independent Sequence
  Definitions from Sequence Instances. A Definition has optional name and
  description, required nonnegative Rational `length`, and ordered `notes`
  and `instances` arrays (omitted input arrays mean empty; canonical output
  emits both). It contains no instrument/Voice Graph reference. Note Events
  have stable local IDs and ordered fields `id`, `start`, `duration`, `gate`,
  `pitch`, `amplitude`. Start is a signed relative Rational beat coordinate;
  Duration and Gate are positive Rational beat lengths with Gate no longer
  than Duration. Pitch is a tagged Scale Degree (signed i64 decimal string)
  or positive finite Hertz value. Amplitude is any finite f64, including
  negative, greater-than-one and zero values. Notes are not reordered or
  removed during canonicalization.
- Sequence Length is explicit, may be zero, and describes musical extent,
  not an audio crop. Negative starts and notes/children outside Length,
  including across repeat boundaries, are allowed and never implicitly
  clipped. Sequence Instance IDs and Note Event IDs use separate local
  namespaces. Instances have required ID and Sequence reference, optional
  presentation fields, and fixed transforms: parent-relative Rational start,
  signed i64 degree transpose, positive Rational time scale, finite f64
  amplitude scale, and positive finite u32 repeat count. Input may omit
  transforms, resolving to format-fixed defaults (0, 0, 1, 1.0, 1); canonical
  serialization emits every transform. A zero-Length sequence may be used
  once, but not repeated.
- Hierarchical timing stays exact Rational until flattening completes. For
  parent placement `p`, scale `s`, child Length `L`, repeat index `r`, and
  child note start `t`, expansion uses `p + s * (r * L + t)`; note Duration
  and Gate are each multiplied by `s`. Repeat interval is `L * s` and ignores
  event/audio extent. Degree transpose adds through hierarchy with checked
  i64 arithmetic and does not affect Hertz pitches. Amplitude scales apply
  from the note outward, preserving that f64 evaluation order. Overflow and
  non-finite intermediates are errors.
- Deterministic expansion emits local notes in array order, then child
  instances in array order, each repeat in ascending index, recursively.
  This expansion order is distinct from chronological order; any onset sort
  is stable, preserving expansion order for ties. Provenance includes source
  Definition, Note Event ID, Instance Path, and structured repeat indices.
  Recursive references are semantic Project errors that may be retained and
  saved but cannot be expanded. Runtime event/depth/memory limits may reject
  an excessive finite expansion but never silently truncate it; exact limits
  remain open.
- Hierarchical sequences expand into a flat beat-based note list before
  applying tempo and tuning. One applicable Tempo Map is used for a voice
  rendering unit; per-level tempo inheritance/warping is excluded. Multiple
  maps and tunings may exist in a Project. Renderer selection overrides the
  top-level Sequence defaults, which override Project defaults; each is
  resolved independently and invalid explicit references do not fall back.
  Tuning is required only to resolve Degree pitches; beat-to-time conversion
  requires a Performance Tempo Map. No implicit 12-TET, 440 Hz reference, or
  120 BPM fallback is allowed.
- Project Tuning Definitions use explicit `equal_divisions` or `ratios` kind,
  positive reference frequency, signed reference degree, and a tagged
  Rational-or-f64 Ratio representation. Equal divisions keep their compact
  form in Project data; explicit ratio arrays retain order and source numeric
  kinds. Runtime conversion to f64 occurs without writing back. The existing
  frequency mapping remains Pure. Tempo Maps contain positive Rational
  `base_bpm` and strictly increasing Rational Tempo Changes, apply base BPM
  before the first change including for negative beats, and continue the last
  tempo indefinitely. They are Exact and obtain sample rate from Project
  settings.
- Tuning degrees transpose by scale steps, not semitones. Absolute-Hz notes
  are not implicitly converted into degrees for a degree transpose. Neither
  the model nor MIDI note numbers require 12-TET; MIDI remains an external
  interchange format.
- Musical position remains distinct from common-timeline Placement. Placement
  is explicitly Beat (with a Tempo Map ID), Rational Seconds, or signed frame.
  Performance Tempo Map and Tempo Origin are separate from Placement. For map
  time `T`, origin `a`, relative beat `b`, and unrounded Placement time `p`,
  absolute frame is `roundEven(S * [p + T(a+b) - T(a)])`. Same-map beat
  placement defaults origin to its beat; different-map beat, seconds, or
  frame placement defaults origin to zero. Explicit origin wins, and omitted
  versus explicit zero remains distinct. Same-map uses resolved logical ID,
  not content identity. Global and Local are uses of one formula. Hierarchy
  expands first; different tempo contexts meet on the integer frame timeline.
  Duration and Gate use independently mapped absolute endpoints. Only the
  final absolute frame coordinate is rounded once to nearest-even. 0-frame
  results remain valid and are not forced to one frame. The precise
  pre-rounded API needed to compose arbitrary Placement and performance time
  remains an implementation question.
- Sequence Definition Length is distinct from note-event extent and rendered
  Audio Length. Audio may extend beyond Sequence Length because of release;
  repeated sequence boundaries do not implicitly truncate tails. Events
  outside Length are valid and are not clipped.
- Musical expansion/tempo/tuning resolution is separate from sound
  generation. A resolved note list is an execution intermediate and is not
  duplicated in Project JSON. Existing sequence types should be reused where
  suitable.
- Initial voicing is Per-note Voice: each note instantiates a normal graph,
  produces positioned audio, and mixes on the frame timeline. “Voice Graph”
  and “Sequence Renderer” are roles/compositions, not special primitive
  graph kinds. A renderer explicitly maps resolved note attributes (such as
  frequency, amplitude, Duration, Gate) to its public Parameters/Ports; no
  universal port names are required. No Note/Event/MIDI DSP port is added.
- Duration, Gate, Release, and Audio Length are distinct. MIDI Note Off
  corresponds to Gate. Release is primarily an instrument-graph property;
  generated audio may outlast the musical note. Offline rendering still needs
  a finite output length.
- Per-note voices are the initial strategy, not the only future instrument
  model. Sequence-aware instruments may later consume a resolved sequence for
  legato, portamento, monophony, sustained state, physical interactions,
  pedals, or external sequence-based instruments. Their APIs, state/cache
  granularity, checkpoints and persistence are deferred.
- Project automation may use beat-positioned curves and resolve to existing
  frame-based Control signals. Seconds and beat positions map independently to
  frames before interpolation, so Linear is elapsed-frame/time interpolation;
  beat-domain Linear interpolation is not used. See PROJECT_FORMAT.md.

## M5.1 — Identity, namespace and reference policy

- Identity (logical object), Content (data/processing meaning), Location
  (physical storage), Presentation (display name/description), and Runtime
  Identity are separate. Persistent logical IDs are not content hashes, paths,
  display strings, or runtime node IDs. Content edits normally preserve the
  logical ID.
- Persistent IDs are human/tool-editable named strings matching
  `^[a-z][a-z0-9_-]*$` (ASCII lowercase initial letter, then lowercase
  letters, digits, `_` or `-`). Unicode is allowed in display names and
  descriptions, not in these IDs. IDs may be generated automatically; no
  generation algorithm is mandated. Renaming an ID is allowed only with
  references kept consistent. Bulk rename tooling is a future UI/CLI feature.
- Display Name and Description are distinct from IDs. Their edits do not
  affect references or render meaning. Definitions of different kinds use
  independent namespaces (graph, sequence, tuning, tempo map, asset, render
  target, etc.), so equal strings may exist in different kinds. Reference
  context/type disambiguates them. Node IDs are unique within a Graph
  Definition; primitive nodes, graph instances, and sequence renderers share
  that local node namespace. Input Ports, Output Ports, and Parameters may
  each have separate local namespaces.
- Project references are typed/contextual logical-ID references. References
  needing multiple coordinates (such as node plus output port) use structured
  data rather than an ad-hoc path string. References to another graph's
  internal nodes or settings cannot bypass its public interface. Exact JSON
  fields/tags and Rust ID wrapper types are not decided.
- Definition Location (a location inside a reusable definition) is distinct
  from Instance Path (the chain of instances leading to a concrete use).
  Instance Path is logically structured, such as an ID sequence; tools may
  render it as `main/guitar/strip/gain`. Repeated uses of one definition have
  distinct paths. These paths support diagnostics, UI location and runtime
  source mapping, never interface bypass. Runtime Node ID mappings to
  Definition Location and Instance Path are retained conceptually; concrete
  forms remain open.
- Note Event IDs are persistent and unique within a Sequence Definition.
  They are not array indices, content hashes, positions or pitches; editing a
  note in place preserves its ID. Standard Project Data Model and JSON retain
  them, and loading does not generate random IDs. Child Sequence Instances
  likewise have persistent local IDs in a namespace separate from Note
  Events. Finite expansion identifies derived events with
  source Sequence Instance Path, structured repeat indices, and source Note
  Event ID. Expansion does not generate random IDs and these derived IDs need
  not be serialized back into the project.
- Logical IDs are independent of file names/paths. Future multi-file mapping
  from IDs to locations is explicit, and moving files should not alter logical
  references. Resolution and I/O remain separate and portable to browser/WASM.
  External library references may later use namespace/import aliases, but no
  package manager, acquisition, automatic network loading, or version
  resolver is introduced by this policy.
- Asset ID, storage location and Content Hash are distinct; multiple Asset
  IDs may refer to identical content. Location changes differ from content
  changes. Hash representation, source-file versus decoded-audio identity,
  acquisition and Git LFS are deferred to M5.3.
- Loading/deserialization, logical reference resolution, semantic validation,
  and runtime graph expansion are separate phases. Forward references are
  allowed; resolution does not depend on JSON property or definition order.
  Invalid logical-ID syntax and duplicate JSON object keys are structural
  errors. Duplicate IDs in ordered Event/Instance arrays, dangling or
  wrong-kind references, missing ports/parameters, type/scope violations and
  cycles are semantic errors: preserve them when representable, but reject
  dependent Runtime lowering/rendering. G.3 defines the structured diagnostic
  contract; concrete Rust/host APIs remain future implementation work.
- IDs, names, descriptions, paths, and runtime IDs do not enter semantic
  Render Keys unless they change actual processing inputs. Renaming or moving
  an otherwise identical object should not invalidate render identity. IDs
  are never implicit random seeds; differing randomness requires explicit
  seeds or a future documented deterministic derivation rule.
- Named JSON object keys are a candidate for named definitions/nodes where
  order is not meaningful; ordered content remains in order-preserving
  structures. No concrete JSON schema or map/array choice is settled here.

## M5.1 — Numeric representation, normalization and idempotency

- Serialization is lossless for the typed Project Data Model and deterministic
  for the same model. DSP quantization is an explicit Project-to-Runtime
  conversion, never an implicit save/load effect. Existing core/DSP/seq numeric
  behavior, hashes, and Exact/Pure/Impure classification are unchanged.
- JSON integers through 32 bits are JSON integer tokens. All i64/u64 fields are
  decimal strings regardless of magnitude. Signed positions use signed
  decimal text; unsigned counts/seeds use unsigned decimal text. Both reject
  leading zeroes, plus signs, and negative zero; u64 also rejects any minus.
  SampleRate-like <=32-bit values remain JSON integer tokens, with strict
  token syntax and exact range checked by Rust. Overflow is never rounded,
  truncated, or coerced. Rational strings use the same component grammar,
  allow valid unreduced fractions, and normalize only after parsing.
- Rational values serialize as `numerator/denominator` strings. Canonical
  output is reduced, has positive denominator, represents zero as `0/1`, and
  includes `/1` for integers. Valid unreduced input is normalized on load;
  zero/negative denominator and out-of-range components fail. Arithmetic
  remains exact. Invalid lexical forms or components are structural errors; a
  valid Rational that violates a field's semantic constraint remains savable
  but cannot be used by dependent rendering. Existing Duration, Gate Duration,
  and Gate Ratio meanings are not conflated.
- Human-authored real parameters remain readable JSON numbers in Project data.
  Conversion to Q4.28 Sample is explicit at Runtime construction under
  existing conversion rules; the quantized result is not written back. A
  Sample value itself is its raw Q4.28 i32 JSON integer. An invalid Project
  value remains savable when its JSON representation is valid, but dependent
  Runtime conversion fails; it is not accepted through saturation. Large PCM
  belongs in external assets.
- Finite f64 values use deterministic shortest-round-trip decimal output that
  decodes to identical f64 bits, including subnormals and signed zero. Negative
  zero is preserved (canonical output represents it as `-0.0`). NaN,
  infinities, special strings for non-finite values, and numeric inputs that
  convert to non-finite f64 are invalid Project input. Tagged Analysis results
  such as negative-infinity dB are a distinct output-data concern. Exponent
  spelling and writer/parser options remain implementation-stage choices.
- Native and WASM use the same Project model and canonical JSON rules and must
  produce identical bytes for the same model/version. Formal Project JSON
  round-trip belongs in shared Rust/WASM code; JavaScript `JSON.parse` plus
  `JSON.stringify` is not the authoritative normalization/save path. This
  does not claim cross-platform bit identity for Pure DSP.
- Hashes serialized in Project JSON use lowercase hexadecimal, with an
  algorithm prefix where needed. Existing AudioHash/Render Key encodings are
  unchanged. Asset File Hash semantics are specified below; asset-management
  operations remain M5.3 work.
- Input acceptance and canonical output are separate. Equivalent f64 spellings
  and unreduced Rational strings may normalize; JSON type coercion is not
  performed. Canonical formatting uses UTF-8/no BOM, LF, two spaces, one final
  newline and deterministic object order. Fixed objects put `format_version`
  first and then follow schema-declared order; ID-keyed maps sort by ASCII ID.
  This is not Evaluation Order: meaningful arrays preserve their order and
  satisfy domain validation.
- Fixed format defaults are written explicitly. User defaults and inherited
  values preserve unspecified-vs-explicit state; a default-equal Argument is
  not silently deleted and inherited values are not written back. Runtime
  intermediates are not duplicated in Project JSON. Omitted fields, `null`,
  empty arrays and empty objects have distinct meanings; null and empty-value
  omission are permitted only when schema semantics define them.
- Unicode labels/descriptions are preserved without NFC/NFKC normalization;
  output avoids unnecessary Unicode escapes while using deterministic JSON
  escaping. Invalid UTF-8/invalid Unicode scalar data is rejected. The
  previously decided ASCII ID grammar is unchanged.
- Duplicate JSON object keys are errors and must be detected before conversion
  to a map that discards duplicates. Structural decoding/value normalization,
  canonical serialization, semantic validation, and Runtime expansion are
  distinct phases. Normalization changes representation only: it does not
  remove/merge objects, change IDs, flatten/expand graphs, quantize values, or
  resolve and write back inherited values.
- Required laws include idempotent canonical normalization of valid JSON and
  byte-identical Native/WASM output for the same saveable model/version.
  `decode(encode(model)) ≡ model` applies where decoding has the same expected
  type/resolution context. If that context changes, a LiteralValue may reload
  as Raw instead of Typed or vice versa; Model Equality still distinguishes
  the forms. Canonical output remains idempotent for saveable Models.
  Serialization bytes remain distinct from semantic Render Keys: whitespace,
  key order, equivalent f64/Rational spellings and map insertion order do not
  change render identity.
- This is policy, not concrete schema or implementation choice. Numeric
  reader/writer library, exponent rules, per-field integer widths, exact
  omission behavior, structured diagnostics for strict unknown-field errors,
  formatter CLI behavior and property-based test dependencies remain future
  design work.

## M5.1 — Project root structure

- The Project JSON root is an object with canonical field order:
  `format_version`, `metadata`, `settings`, `defaults`, `tunings`,
  `tempo_maps`, `sequences`, `assets`, `graphs`, `targets`. Input key order is
  irrelevant. `format_version` is required JSON integer token `1` initially and is
  independent of all software/runtime/revision versions.
- `metadata` is optional and initially contains only optional `name` and
  `description` strings. It is non-acoustic and does not affect Render Keys;
  empty metadata is omitted. No automatic timestamps, saver, author/license
  fields, or project UUID are added.
- Required `settings` contains required `sample_rate` JSON integer validated
  by SampleRate. No implicit rate, global channel count, or fixed Project
  duration is introduced. Optional `defaults` contains optional typed `tuning`
  and `tempo_map` ID references. Empty defaults are omitted; missing required
  musical context is an error, not a 12-TET/120 BPM fallback.
- `tunings`, `tempo_maps`, `sequences`, `assets`, `graphs`, and `targets` are
  maps keyed by their per-kind logical IDs; the mapped definition does not
  repeat the key ID. Input may omit a map as equivalent to empty; canonical
  output always emits every such map, including `{}`, sorted by ASCII ID.
  Ordering is not evaluation ordering. Empty/in-progress Projects and
  definition-only Projects are valid. `null` is not the same as omission or an
  empty map.
- No reserved master/entry target exists. Each Target requests one Graph
  Definition and selected public Audio, Control or Analysis outputs. The Target
  schema, one top-level instance per Target, and Target Output selection are
  specified in PROJECT_FORMAT.md. Each Target has an independent logical
  instance; selected outputs of one Target share its render session.
- Project metadata is separate from exported-file metadata. WAV Export may
  specify title and related fields; they cannot affect DSP Render Keys or
  AudioHash. Audio rendering is distinct from encoding and metadata chunk
  writing.
- Initial Project data excludes rendered audio, persistent caches/keys, Git
  state/LFS configuration, runtime/device settings, file watching, UI
  Presentation/Workspace data, and external generator programs. One document
  represents the complete logical model. A future manifest/resolved-project
  distinction and file loading belong to M5.2.
- JSON Schema Draft 2020-12 is the planned external structural description,
  generated from the Rust Project Data Model and Rust Operation Catalog rather
  than maintained as an independent authority. The generated v1 file is
  planned at `schemas/project-v1.schema.json`, self-contained with internal
  `$ref`s; this policy decision does not add the file or a generator. The
  Project root does not carry `$schema`; `format_version` selects the model,
  and editors may associate a schema externally. Rust parsing and validation
  remain Functone's normal path; Schema cannot replace semantic, target,
  runtime or artifact validation.
- H.3b implements the fixed `model::PROJECT_FORMAT_VERSION: u32 = 1`,
  `ProjectMetadata`, `ProjectSettings` and `ProjectDefaults`. Metadata and
  Defaults are always-present root values whose all-None states normalize
  omitted JSON objects and empty objects. Metadata keeps exact optional strings;
  Settings stores the full u32 `sample_rate` range, including zero for later
  semantic validation; Defaults stores unresolved typed Tuning/Tempo Map
  references without resolving or substituting musical defaults. The Project
  aggregate, root maps, parsing and serialization remain later H.3/H.5/H.6 work.
- H.3c is split into H.3c.1 Parameter/Builtin Types, H.3c.2 Literal Value and
  RawLiteral integration, H.3c.3 Port/Signal Types, H.3c.4 Bindings/references,
  and H.3c.5 Parameter Definitions/integration. H.3c.1 implements the 20
  `ParameterType` variants and six closed `BuiltinType` variants in
  `functone_project::model`. `EnumChoices` is nonempty, unique by exact UTF-8
  string, and preserves authored order. Rust Model equality includes that
  order; type identity (`same_type_as`) compares Enum choices as a set,
  recursively for arrays. Builtin names are exact and centrally mapped by
  `BuiltinType::as_str`. The Model owns the shared vocabulary and does not
  depend on the Operation Catalog; the Catalog will reuse these types. Type
  identity is separate from constraints, units, defaults, and value validity.
  Directly constructed recursive arrays do not promise stack safety at
  arbitrary depth; external JSON construction remains subject to parser depth
  limits. H.3c.2 is split into H.3c.2a Time Position/simple Builtin values,
  H.3c.2b Control Definition, H.3c.2c Typed Literal, and H.3c.2d RawLiteral
  integration. H.3c.2a implements `TimePosition`, `TimeRange`,
  `SamplerRange`, `SamplerLoop`, `SinePartial`, and `CompressorKnee` as owned
  values. It reuses `Rational`, `FiniteF64`, and `TempoMapId`, preserves
  coordinate/tag identity and signed zero, and permits structurally valid but
  semantically invalid values for later validation. No time conversion,
  reference resolution, Runtime DSP behavior, or implicit defaults are added.
  The fixed positive-zero `phase_cycles` default is applied by a future Reader;
  `SinePartial` itself has no `Default`. H.3c.2 is complete as the owned
  literal value model; H.3c.3 implements Port/Analysis Types, H.3c.4a
  implements reference types, H.3c.4b implements Static Binding types, and
  H.3c.4c completes Signal Binding. H.3c.5 is split into numeric constraints
  (5a), Parameter Definition (5b), and integration finalization (5c); all
  three steps are complete. H.3c.5c reviews and closes the shared Model
  contracts without adding a Resolver, Graph Model, or Validator.
  Across H.3c.2,
  TypedLiteral and RawLiteral remain
  distinct, Bindings are not nested in Literal values, Typed Arrays do not mix
  in Raw values, RawLiteral is limited to specification-approved unresolved
  locations, and resolution is non-destructive. H.3c.2d records the saving
  policy; its implementation and diagnostics remain later-stage work.
- H.3c.2b implements `ControlDefinition` as tagged Constant, Curve and Samples
  variants, separate from Runtime `ControlSignal` and inline Constant Signal
  Binding. `ControlCurve` uses distinct Frame, Seconds and Beat variants so
  point coordinate types cannot be mixed; a Beat curve stores one required
  `TempoMapId`. `ControlPoint<T>` shares point fields without adding a
  coordinate trait, and has no persistent point ID. `ControlInterpolation`
  stores Step or Linear on every point, including the final point. Samples
  retain signed start and `Vec<FiniteF64>` values. Empty, unordered, duplicate,
  negative, or range-overflowing data remains representable. No sorting,
  evaluation, time conversion, normalization, hashing, Runtime lowering, or
  operation-default behavior is added. Frame-domain interpolation after
  resolving Seconds/Beat coordinates remains the existing Project Format
  rule; validation and conversion remain later work.
- H.3c.2c implements `BuiltinValue` and all twenty `TypedLiteral` variants.
  The accepted candidate-D layout boxes only `ControlDefinition` and
  `TimeRange` within `BuiltinValue`; `TypedLiteral` directly stores Builtin
  values and `TimePosition`, with recursive `Vec<TypedLiteral>` arrays.
  `matches_type()` checks structural compatibility only and does not resolve
  references or perform semantic validation. Native/WASI layout measurements
  and the Step 1 candidate comparison are recorded in
  `docs/H3C2C_MEMORY_LAYOUT.md`; these sizes are not stable API guarantees.
- H.3c.2d implements `LiteralValue::{Typed, Raw}` by directly owning the
  existing `TypedLiteral` or `RawLiteral`; it adds no JSON discriminator and
  alters neither representation. Its accessors report storage form, not
  reference resolution. Raw remains restricted to approved unresolved
  positions and is never a fallback for a known-type structural error. Later
  resolution is non-destructive: compatible Raw can yield a typed derived
  value, while incompatible Raw remains in the Model but is not normally
  saveable. Compatible resolved Raw serializes using the expected type's
  canonical form; unresolved Raw follows RawLiteral rules. Typed values whose
  expected type is lost are not converted to Raw, and their output still
  requires structural validation. Model Equality distinguishes Typed from
  Raw. Save/Reload may change retained form when resolution context changes,
  while canonical output remains idempotent for saveable Models. Reader,
  diagnostics, saveability checks and serialization remain H.5/H.6 work.
- H.3c.3 implements the Project-owned `AnalysisKind` (nine exact named
  subtypes) and `PortType` (`Audio`, `Control`, or `Analysis(kind)`). They are
  independent of the Runtime enums, and no separate `SignalType` wrapper is
  needed. Port compatibility is exact `Eq`; there are no implicit conversions.
  `AnalysisKind::ALL` is the Project-wide set, not an unconditional set of
  choices for each Operation. Port audio attributes, Control units, and
  conditional presence/type resolution remain outside `PortType`. Rust
  1.85.1 Release layout was measured as `AnalysisKind` 1/1 bytes,
  `AnalysisKindError` 0/1, and `PortType` 1/1 on x86_64 Native,
  wasm32-wasip1 (executed under Wasmtime 51.0.0), and wasm32-unknown-unknown
  (compile-time LLVM IR constants). These are observations, not ABI promises.
- H.3c.4 is split into Reference Types (4a), Static Binding (4b), and Signal
  Binding (4c). H.3c.4a implements `NodeOutputRef { node: NodeId, port:
  OutputPortId }`; single-ID references continue to use their typed IDs
  directly. References retain only logical IDs, permit unresolved targets,
  and are resolved using an external use-site scope. Node IDs are local to a
  Graph; Graph/Asset/Sequence/Tuning/TempoMap/Target IDs use their Project
  definition sets. `ParameterId` is interpreted in its target Graph or
  Operation context; `InputPortId`/`OutputPortId` are interpreted in their
  target Graph or Node context. Graph Instance destination keys refer into the
  child, while Binding references resolve in the parent context; no implicit
  parent-scope search crosses Graph boundaries. Deleting or changing targets
  does not rewrite references. `NodeOutputRef` equality/hash concern the ID
  pair only, not resolution or target identity across scopes. Resolution,
  diagnostics and editing remain later work.
- H.3c.4a layout was measured with Rust 1.85.1 Release: on x86_64 Native,
  `NodeId` and `OutputPortId` are each 24/8 bytes (size/alignment), and
  `NodeOutputRef` is 48/8. On wasm32-wasip1 under Wasmtime 51.0.0, they are
  12/4, 12/4, and 24/4 respectively. wasm32-unknown-unknown LLVM IR reported
  the same wasm32 values. These compiler/target observations are not layout
  guarantees and exclude string heap storage.
- H.3c.4b implements the closed `StaticBinding::{Literal, Parameter,
  NoteField}` enum, retaining `LiteralValue` and `ParameterId` directly and
  not duplicating expected type, Graph scope, default, resolved value, or
  resolution state. Raw Literal use remains limited to approved unresolved
  positions; it cannot bypass a known-type error. Parameter references use
  the containing/source Graph context. An explicit binding that fails to
  resolve does not fall back to a Parameter default.
  `NoteField` is a five-value closed enum with exact names and fixed types:
  `frequency_hz`/`amplitude` -> `F64`, `duration_frames`/`gate_frames` ->
  `FrameCount`, and `start_frame` -> `FramePosition`. Frequency is resolved
  from Note pitch under the selected Tuning; amplitude reflects hierarchy and
  Renderer scales; StartFrame is absolute on the common frame timeline. The
  model adds no Note calculation or resolution behavior.
  `NoteField::parameter_type()` exposes only the declared type. Binding
  context restrictions and Raw eligibility remain structural validation
  rules, not invariants of this shared enum. Reader/Resolver, Default
  application, diagnostics and Runtime lowering remain unimplemented.
- H.3c.4c completes the closed `SignalBinding::{NodeOutput, GraphInput,
  Constant, NoteGate}` model. It directly reuses `NodeOutputRef`,
  `InputPortId`, and `StaticBinding`; no expected `PortType`, Graph scope,
  resolution state, or Runtime signal data is stored. `kind_name()` uses the
  existing JSON tags. Constant always expects `F64` and supplies Control;
  Raw literals are forbidden, and only FrequencyHz/Amplitude Note Fields are
  valid in Voice Constant inputs. `ControlDefinition::Constant` remains a
  distinct literal value form. NoteGate is a payload-free Control source for
  the current Voice Note and follows the existing half-open Voice-local rule
  `0 <= f < gate_frames`; signal generation/evaluation and the `u64`/`i64`
  boundary remain later work. Context admissibility, resolution, diagnostics,
  default application and Runtime lowering remain unimplemented. The common
  enum can represent invalid use-site combinations without making them
  structurally valid. Omitted binding, unresolved reference, and explicit
  Constant zero remain distinct; a present binding that fails to resolve
  does not fall back to a default or silence. Variadic groups are represented
  outside `SignalBinding`. H.3c.4 layout measurements and reproduction notes
  are recorded in `docs/H3C4_BINDING_LAYOUT.md`; these are not layout
  guarantees.
- H.3c.5a implements `ParameterConstraints` with optional inclusive typed
  `min`/`max`, an all-None `Default`, and `is_empty()` based only on whether
  bounds are present. Omitted and empty constraints normalize to this same
  Model state; canonical output is planned to omit it. `ParameterType::is_numeric`
  classifies exactly ten numeric variants, while `TypedLiteral::numeric_cmp`
  compares only the same numeric variant. It reuses finite-float numeric
  comparison and exact Rational ordering; signed zero is numerically equal
  but remains distinct under Model Equality. Wrong-type/non-numeric bounds
  remain representable but are structural errors and not normally saveable.
  Reversed typed numeric bounds, out-of-range Defaults, and out-of-range
  Arguments remain savable semantic errors under G.2. Neither validation nor
  canonical reading/writing is implemented here. ParameterDefinition (5b)
  is implemented separately below; H.3c.5c completes their cross-model
  review and documentation without adding validation or resolution APIs.
- H.3c.5a Release layout with Rust 1.85.1 was measured using the actual Model
  types: `TypedLiteral` is 40/8 bytes (size/alignment),
  `Option<TypedLiteral>` is 40/8, and `ParameterConstraints` is 80/8 on
  x86_64 Native, wasm32-wasip1 under Wasmtime 51.0.0, and
  wasm32-unknown-unknown (LLVM IR). `Option<TypedLiteral>` adds no size in
  these observed layouts; `ParameterConstraints` matches the lower end of
  the prior 80–96-byte estimate. These are compiler/target observations, not ABI
  guarantees; heap allocations owned by nested values are excluded.
- H.3c.5b implements Graph `ParameterDefinition`: declared type, optional
  exact metadata strings, direct `ParameterConstraints`, and optional
  `TypedLiteral` default. Its ID remains the containing map key. It has a
  `const fn new(type)` with no optional values set and no `Default` trait.
  Operation Parameter Definitions remain Catalog-owned for H.4. Type edits
  preserve stale defaults and constraints without conversion. Model equality
  includes metadata, while metadata is descriptive and does not itself alter
  signal meaning. Canonical field omission/emission, validation, default
  application and effective value calculation are documented contracts, not
  implemented behavior. Defaults are typed; unresolved logical references
  inside them remain representable under existing rules.
- H.3c.5b Release layout was measured with Rust 1.85.1 and actual Model types
  (size/alignment bytes):

  | Type | Native | wasm32-wasip1 | wasm32-unknown-unknown |
  |---|---:|---:|---:|
  | `ParameterType` | 24/8 | 12/4 | 12/4 |
  | `String` | 24/8 | 12/4 | 12/4 |
  | `Option<String>` | 24/8 | 12/4 | 12/4 |
  | `TypedLiteral` | 40/8 | 40/8 | 40/8 |
  | `Option<TypedLiteral>` | 40/8 | 40/8 | 40/8 |
  | `ParameterConstraints` | 80/8 | 80/8 | 80/8 |
  | `ParameterDefinition` | 216/8 | 168/8 | 168/8 |

  WASI was executed under Wasmtime 51.0.0 and unknown-target layout was read
  from LLVM IR. ParameterDefinition matches the 216-byte Native and 168-byte
  WASM component estimates. Nested String/Vec/Box allocations are excluded;
  these are compiler/target observations, not ABI guarantees.
- H.3c.5c completes the value/type/reference/binding integration review. The
  review found no required Rust or test changes; the NoteField usage wording
  is clarified in Project Format and related Catalog documentation. Existing
  per-step layout observations are indexed in `docs/H3C_MODEL_LAYOUT.md`,
  which distinguishes recorded measurements from unmeasured types and Box
  payload estimates. H.3c.5c adds no Resolver, Graph Model, validation,
  Reader, or Serializer. No additional isolated integration test was
  warranted before those use-site models exist. H.3c.5, and H.3c as a whole,
  are complete; later H.3, H.4–H.7, and Runtime lowering remain separate work.
- H.3c.4b Release layout with Rust 1.85.1 was measured on x86_64 Native,
  wasm32-wasip1 under Wasmtime 51.0.0, and wasm32-unknown-unknown (LLVM IR):
  `LiteralValue` is 40/8 bytes (size/alignment) on all three; `ParameterId`
  is 24/8 Native and 12/4 on wasm32; `NoteField` is 1/1, `NoteFieldError` is
  0/1, and `StaticBinding` is 40/8 on all three. These observations exclude
  owned String/Vec/RawLiteral heap storage where applicable and are not ABI
  guarantees.
- H.3i is expected to aggregate `metadata: ProjectMetadata`,
  `settings: ProjectSettings`, `defaults: ProjectDefaults` and six required
  `BTreeMap<KindId, Definition>` fields (Tuning, Tempo Map, Sequence, Asset,
  Graph and Target). Metadata/Defaults and all maps are not `Option`: omitted
  JSON objects normalize to empty values, while canonical output omits empty
  Metadata/Defaults and always emits all six maps. The planned `Project` has a
  fixed `FORMAT_VERSION`/`format_version()` sourced from
  `PROJECT_FORMAT_VERSION`, and `Project::new(settings)` initializes empty
  Metadata, Defaults and maps. Project has no `Default`; its Settings argument
  is explicit. H.3b does not create a placeholder aggregate.

## M5.1 — Project versioning and Migration policy

- Project Format Version is a required positive JSON integer, initially `1`,
  independent of Functone Release, DSP Module ID/Version, Runtime Identity,
  Render Key encoding, Cache Format, artifact versions and Git revision.
- Existing valid Project structures and meanings are preserved within a
  supported Format Version. Breaking structural or semantic changes require a
  new Format Version in principle. Strict unknown structures are rejected;
  unsupported features are not ignored or rendered as substitutes.
- DSP implementation identity and Runtime compatibility affect existing
  Render Key inputs; Project Format Version is not unconditionally added to
  DSP keys. No persistent Cache Format Version exists in the current
  process-local MemoryRenderCache.
- Migration is a distinct, explicit, deterministic operation. In-memory load
  conversion does not modify the source Project; writing a new Format Version
  requires explicit authorization. Adjacent-version conversion is the future
  default; no Migration Framework or v2 conversion is implemented.
- Project Format v1 remains in its design/implementation preparation period.
  Formal compatibility begins only after an explicit decision informed by
  Project loading, lowering and integration evidence. See the complete
  compatibility contract in PROJECT_FORMAT.md.

## M5.1 — Validation, savability and renderability policy

- Project state is not one validity boolean. Readable, Representable, Savable,
  Renderable, Exportable and Publishable are separate states. Known semantic
  errors remain saveable when the Data Model can preserve them; they block
  only dependent rendering/export/publication. Structural errors (including
  unknown fields/variants, malformed values, duplicate JSON keys and invalid
  IDs) prevent normal model loading and saving.
- JSON integer fields require integer tokens and exact declared ranges.
  `format_version` is a positive u32 token; decimal/exponent spellings such
  as `1.0`/`1e0` are invalid. i64/u64 strings use strict ASCII decimal syntax
  without leading zeros, `+`, whitespace or negative zero; Rational components
  use the same grammar and valid unreduced fractions normalize after parse.
- Project-wide structural validation rejects unknown structures even in
  unused Definitions. Project-wide semantic diagnostics do not automatically
  prevent unrelated Targets/Outputs from rendering; rendering checks the
  effective dependency closure. A known unused Node is not lowered for an
  unrelated Output. Graph/Sequence cycles remain savable semantic errors but
  cannot be lowered when they affect a selected Output.
- Conditional selector omission and stale known fields after a selector
  change remain savable and are diagnosed; no conditions/defaults are guessed
  and no stale fields are deleted. Validation and canonical serialization are
  non-destructive. Runtime constructors retain their invariants; the Project
  Model must represent invalid-but-typed authoring states separately.
- JSON Schema checks structure but must admit representable semantic errors.
  Its numeric `integer` type cannot enforce integer-token lexemes. Detailed
  Diagnostic policy is specified in G.3: stable string codes, four severities,
  seven stages, independent blocked operations, structured locations,
  external suppression policy and deterministic reporting. Rust diagnostic
  foundation is H.1; Project Validator work continues in H.5/H.7, while
  host/runtime diagnostics and CLI integration remain M5.2+ work. See the full
  contract in PROJECT_FORMAT.md.

## M5.1 — Diagnostics and Diagnostic Policy

- Diagnostics are structured machine-readable records as well as human
  messages. Code, severity, stage, location, context, affected scope and
  blocked operations are separate. Severity does not determine saveability;
  semantic Errors remain savable when representable, while structural errors
  prevent normal Project loading.
- Severity is Error/Warning/Info/Hint; stages are parse/structure/semantic/
  resolve/runtime/export/publish. The direct operation blockers are
  load/save/render/export/publish. Validation checks separately report
  passed/failed/not_checked/not_applicable.
- Stable lower-case ASCII snake_case Diagnostic Codes are centrally managed;
  the initial vocabulary is a candidate set, not a promise that H emits all
  runtime codes. Locations may include RFC 6901 JSON Pointer, optional source
  spans, logical Definition Location, structured Instance Path, Sequence
  Provenance and Runtime Location, with Related Locations as needed.
- Diagnostic Policy is external to Project JSON. Only explicitly suppressible
  non-blocking Warnings can be suppressed; Error, blocking Warning and initial
  PCM clipping Warning cannot. Suppressed diagnostics remain available in
  detailed reports. A future deny-warnings rule is an execution policy and
  does not rewrite diagnostic severity or Project validity.
- Diagnostic order should be deterministic; collection has explicit resource
  limits and reports truncation separately from interrupted validation. A
  Rust Validation Report is an H goal; its external JSON form and CLI/exit
  status contract are M5.2 work. The full contract is in PROJECT_FORMAT.md.

## M5.1-H.1 — Crate and Diagnostic foundation

- At H.1, `functone-project` was a portable workspace library with no external
  or existing-crate dependencies. It inherited workspace package metadata and
  lint policy and forbids unsafe code. Existing crates do not depend on it.
- The shared Diagnostic API separates stable Code IDs/registry metadata,
  effective Severity, Stage, message, primary/related locations, structured
  details, blocked operations, context, affected scope and suppression.
  Registry metadata is generated from one code list; external IDs are
  explicit strings. The H.1 registry is an initial subset of G.3 candidates.
- JSON Pointer stores Key and numeric Index segments distinctly and serializes
  with RFC 6901 escaping. Source Spans validate UTF-8 boundaries and compute
  one-based line/Unicode-code-point columns. Definition Location uses
  namespaced string IDs and typed local elements; full Runtime and Sequence
  provenance remains later work.
- Policy rejects non-suppressible codes and malformed logical-ID scopes.
  Suppression applies only to eligible non-blocking Warnings and retains the
  Diagnostic. The bounded Collector defaults to 1,000 detail records and
  keeps the deterministic lowest keys under the shared comparator; counts and
  blocked-operation summaries include diagnostics whose details were omitted.
- The comparator excludes primary and related human message text. Records
  equal in all machine fields have the same ordering identity and the
  Collector retains the first message for that identity; producers should use
  stable wording for equal structured diagnostics. The 1,000-record limit
  excludes the truncation flag, which is Validation Report metadata rather
  than a stored Diagnostic.
- H.1 provides a Validation Report shell only. It does not parse Project JSON,
  implement Project validation, or infer renderability from Severity or an
  unscoped blocker union. The H phase breakdown and implementation boundary
  are recorded in ROADMAP.md and PROJECT_FORMAT.md.

## M5.1-H.2a — JSON implementation design

- After comparing `json-syntax` and `serde_json` in the isolated H.2a.1 proof
  of concept, use a Functone-owned JSON implementation. Neither candidate met
  the complete requirement for limits applied during parsing. This is the
  implementation approach for Project JSON, not an external parser dependency.
- Use only the Rust standard library, preserve Rust 1.85 MSRV and the existing
  `unsafe_code = forbid` policy. JSON processing types remain private to
  `functone-project`; no parser-library type or JSON intermediate type is a
  public Project API.
- The Lexer is incremental over borrowed UTF-8 input and preserves raw number
  token spelling. One shared string scanner validates and optionally decodes
  JSON strings, borrowing when there are no escapes. Require UTF-8 without a
  leading BOM, the four JSON whitespace characters only, and fail-fast errors.
- The subsequent Parser uses an explicit frame stack and an Arena with Node
  IDs rather than recursive Tree storage. It detects duplicate Object keys
  after string decoding, retaining both key spans. `JsonDocument` borrows its
  source; Project Data Model and Raw Literal representations own their data.
- H.2a.1 comparison and H.2a.2 design are complete. H.2a.3 implements the
  Lexer and shared number/string scanners. H.2a.4 implements the iterative
  document Parser, post-order Arena IR, decoded-key duplicate detection,
  error-time JSON Pointers, and provisional depth/Node caps. Parser failures
  are fail-fast and carry structured Diagnostics; syntax rejection is a
  completed parse conclusion, while resource/allocation interruption is
  incomplete. The IR remains internal and read-only. JSONTestSuite results are
  recorded in `docs/JSON_TEST_SUITE.md`.
- H.2a is complete as an implementation substep. Typed Project values,
  Project Data Model/Reader, canonical serialization, semantic validation,
  Schema generation and broader integration remain in H.3b–H.9; finalized
  resource defaults were completed in H.2f. M5.1 and formal v1 compatibility
  are not complete.
- H.2b implements validated lexical JSON number types, strict i32/u32
  conversion from JSON number tokens, i64/u64 conversion from decoded decimal
  strings, and a validated common `LogicalId`. Integer conversion rejects
  signed negative zero while general JSON number tokens preserve it. The
  Diagnostic Policy uses the same LogicalId grammar without changing its
  public string fields or error behavior. H.2c implements finite f64 parsing
  and storage; H.2d implements shared Rational and Project fraction parsing.
  Project Data Model domain types, Reader and serialization remain future
  work in H.3b–H.6.
- H.2c uses Rust's standard `str::parse::<f64>()` for correctly rounded
  binary64 conversion (round-to-nearest, ties-to-even). Reject conversion
  results that are infinite; accept underflow, preserve its sign bit, and keep
  finite subnormals. `FiniteF64` is finite-only, bit-equal/hashed, and ordered
  by `total_cmp`; semantic numeric constraints use ordinary numeric comparison.
- H.2e represents eligible unresolved literals as an owned, flat post-order
  `RawLiteral` arena. It stores all six JSON value kinds, keeps Number token
  spelling exact, and owns decoded String and object-key text. Arrays preserve
  order; Object members sort by decoded UTF-8 byte order, making the complete
  arena canonical for structurally equal raw values. Equality and Hash are
  structural over that representation; Number spellings remain distinct.
  Subtree conversion is iterative, source-independent, and retains neither
  SourceSpan nor JSON Pointer. Public construction validates duplicate keys;
  callers only receive read-only views, while Arena and Node IDs stay private.
  Number tokens are emitted as stored, strings use the shared JSON escaping
  policy, arrays retain order and Objects use the stated key order. This
  records preservation rules only; the production writer and formatting
  remain H.6. RawLiteral does not widen acceptance of unknown Operations,
  Binding kinds or Project structures, and validation never mutates it.
  The standard writer spelling and canonical JSON output remain H.6 decisions.
- H.2d creates `functone-math` as a standard-library-only shared numeric crate
  and moves the existing normalized `Rational` and `RationalError` there
  without changing checked arithmetic. `functone-seq` re-exports the same
  types to preserve existing imports; `functone-project` uses those same types
  and has only this internal crate dependency, with no third-party, DSP, MIDI
  or seq dependency. Project's strict decoded `numerator/denominator` string
  grammar and structured parse errors stay in `functone-project`. It range
  checks components before normalization and uses `Rational::new`; shared
  Rational has exact Ord and normalized Display. Resource limits and musical
  semantic constraints remain outside the base type.
- H.2f defines `JsonLimits` as a public read-side configuration with shared
  Native/WASM defaults: 64 MiB input, depth 128, 4,096-byte Number token,
  8 MiB raw String token and 1,000,000 JSON Value Nodes. Limits are inclusive;
  zero means zero, never unlimited. They are processing controls, not Project
  grammar, Schema fields or Render Key inputs. Hosts may explicitly override
  them; no target-specific or free-memory-derived defaults are used.
- H.2f adds a separate `RawLiteralLimits` default of 1,000,000 cumulative
  owned Nodes and 64 MiB cumulative logical text bytes (Number lexemes and
  decoded Strings/Keys). A crate-private per-read budget checks each
  conversion transactionally and commits only after a complete RawLiteral is
  built; failures roll back tentative accounting. Logical text bytes do not
  promise a heap/RSS ceiling. RawLiteral's public constructors remain free of
  implicit defaults.
- Limit accounting is: input bytes before UTF-8 validation; active container
  depth; raw Number bytes; raw String bytes including quotes/escapes for both
  values and keys; and JSON Value Nodes charged at value start, including open
  containers but excluding keys and closing tokens. RawLiteral text counts
  decoded UTF-8 bytes and exact Number spelling. Parser and conversion limits
  have distinct structured kinds and observed-at-least/requested details.
- Resource Limit and detected allocation errors map to non-suppressible
  Parse/Structure Diagnostics and incomplete processing; malformed JSON and
  duplicate-key rejection are complete conclusions. Internal RawLiteral
  document/capacity failures use the non-suppressible `internal_error` code,
  not `invalid_json`. Diagnostic retention truncation is independent of
  whether processing completed. Full Project field locations and Reader
  aggregation remain H.5.
- A 100,000-event-like fixture (7,877,781 input bytes; 600,001 Nodes) was
  measured in Release on the local x86_64 NixOS environment at about 123 ms
  parsing plus 98–112 ms RawLiteral conversion. A combined harness over the
  sample, 100k-event, 100k-wide Array/Object, deep and long-string fixtures
  reached 147,120 KiB process peak RSS; this includes fixture buffers and is
  not an allocation breakdown or memory guarantee. The explicit fixture
  harness is an ignored unit test. See `experiments/json-parser-poc/RESULTS.md`
  for the pinned-candidate comparison and `docs/JSON_TEST_SUITE.md` for the
  final corpus run.
- H.2f completes the H.2 JSON/base-type foundation. H.2 is complete, while
  Project Data Model domain types, Reader, validation and canonical Writer
  remain future work; this does not complete M5.1 or Project Format v1.

## M5.1-H.3a — Model architecture and typed IDs

- Model type invariants are separate from JSON Syntax, Structural Validity,
  Semantic Validity and Runtime Validity. Model construction and validation are
  non-destructive; representable semantic errors remain retainable. No `validated` flag,
  Validation Report, Catalog instance, parser/source map, Runtime graph or
  render cache is stored in the model.
- Model values own their data using ordinary standard-library containers.
  Persistent references use logical IDs rather than recursively embedding
  definitions or storing paths/JSON Pointers. Named definitions use
  `BTreeMap<Id, Definition>` with the key as the single stored ID; meaningful
  authored order and duplicates that validation must see use `Vec`.
- Simple data structures use public fields. Private fields and checked
  constructors are reserved for type invariants. No editing transactions,
  builders, implicit musical defaults, `Rc`/`Arc`/interior mutability or model
  validation state are introduced by default. `Default` is reserved for types
  whose empty/unspecified state is natural; H.3 adds no implicit sample rate,
  tuning or tempo. The Project Format Version is fixed by the model version,
  not a mutable user field, while its JSON field remains required.
- H.3a implements the 14 typed ID newtypes exported from
  `functone_project::model`. Each wraps the existing invariant-checked
  `LogicalId`, preserving its ASCII grammar and efficient `TryFrom<String>`
  path. Newtypes prevent cross-namespace substitution; IDs do not assert that
  the referenced definition exists or that an `OperationId` is in the Catalog.
  Namespace resolution remains contextual and later validation work.
  The types are `TuningId`, `TempoMapId`, `SequenceId`, `AssetId`, `GraphId`,
  `TargetId`, `NodeId`, `ParameterId`, `InputPortId`, `OutputPortId`,
  `NoteEventId`, `SequenceInstanceId`, `TargetOutputId` and `OperationId`.
- Model equality is data equality, not source, semantic, canonical-byte or
  Render equality. It follows the existing `Rational`, `FiniteF64` and
  `RawLiteral` contracts; map order is ignored by BTreeMap equality, while Vec
  order is significant. No Project-wide Hash, Render Key or Runtime ID index
  is added. Clone is an ordinary deep ownership clone, not a small-cost or
  fallible operation.
- Reader construction must reject repeated input definition IDs rather than
  accepting BTreeMap's replacement behavior. Rust callers may explicitly use
  the standard map insertion API; typed IDs themselves are never resolved
  through an implicit lookup or embedded definition.
- Concrete Project root, Definition, Binding, reference and collection types
  remain assigned to H.3b–H.3i. No Project Format v1 JSON rules are changed.

## M4.6 — Standard MIDI File interoperability

- MIDI is an interchange boundary in `functone-seq`, not an internal pitch or
  time model. SMF Format 0/1 with PPQ is supported; Format 2, SMPTE and device
  I/O are excluded.
- Absolute ticks map exactly to normalized rational beats. Tempo uses the
  rational `60_000_000 / microseconds_per_quarter` BPM and defaults to 120.
  Conflicts at a shared tick resolve by ascending track and event order, with
  the last event taking effect.
- Import preserves track/channel/note provenance. Repeated same-pitch Note On
  events pair FIFO within each track/channel. Velocity maps to velocity/127;
  Note Off velocity is preserved as provenance, not used as amplitude.
- Default import pitch mapping is 12-TET A4=440Hz. Export is strict by
  default for pitch and tick positions; explicit approximation reports
  semitone cents error, velocity error, tempo quantization and PPQ timing
  error. Note Off precedes Note On at a shared tick; zero-length notes fail.
- Unsupported events are counted and located in diagnostics. MIDI cannot
  preserve render tails, arbitrary control signals, or Note Duration
  separately from Gate Duration. Precise byte and malformed-data rules live
  in `MIDI_M4_6.md`.

## Confirmed
- Rust implementation; MIT license intended.
- Offline-only rendering, no realtime processing requirements. Recording uses a separate tool.
- Project-wide fixed sample rate (e.g. 48 kHz); core positions use integer sample frames. Seconds and musical time are outside core. Explicit resampling modules.
- Internal samples: i32; planar (channel-separated) layout.
- Reproducibility levels named Exact, Pure, Impure. External VST3 processing is Impure.
- Git for project state; Git LFS for large source audio and frozen assets.
- The project name is **functone**. The user confirmed the name after checking
  GitHub and crates.io for existing projects with the same name.
- Internal samples use signed Q4.28 in `i32`, with ±1.0 represented as
  ±268435456. This preserves substantial DSP headroom while defining a
  predictable PCM reference level. Arithmetic uses ties-to-even rounding and
  saturation; the detailed contract is in `NUMERIC_FORMAT.md`.
- Audio buffers are planar with positive channel counts, equal channel lengths,
  and permit zero frames. Timeline positions are signed sample frames and are
  separate from buffer storage.
- M1 WAV scope is integer PCM16/PCM24. Core converts WAV byte slices and PCM;
  only the native CLI performs filesystem I/O. There is no implicit channel
  mapping, normalization, dithering, or resampling.
- M1 sine generation accepts arbitrary finite frequency in Hz, Q4.28
  amplitude, frame count, sample rate, and phase in cycles. Floating point
  sine output is classified Pure.
- M2 uses a DAG with typed ports; only Audio ports are implemented. Output
  fan-out is allowed and an input has at most one connection. Graph evaluation
  is demand-driven, topological, sequential, and evaluates each needed node
  once. Cycles, caching, parallelism and partial evaluation are excluded.
- M2 Mix uses an explicit row-major Q4.28 matrix, ordered by input port then
  channel, with i128 accumulation and one final ties-to-even quantization and
  saturation. The output spans the union of nonempty input ranges; all-empty
  inputs produce an empty buffer at frame zero.
- M2 classification propagates the weakest dependency/local classification;
  Gain, Reverse, Shift and Mix are Exact under the specified integer contract.
- Reproducibility ordering is Exact, Pure, Impure from strongest to weakest.
  Nodes expose intrinsic and effective values; effective values aggregate only
  dependencies of the requested output. Fixed PCM sources default to Exact;
  generated sources take an explicit classification. Sine nodes are Pure.
- M3 uses SHA-256 via RustCrypto `sha2`, with separate domain-separated
  Content Hash, Positioned Hash, and Render Key encodings. Canonical audio
  bytes encode sample rate, channels, frames, then planar little-endian Q4.28.
- Pure cache entries are scoped to the current process and include a runtime
  compatibility identifier; Impure computations are never skipped. Exact
  computations may consume any already-rendered input by its content hash.
- Audio diff reports exact integer statistics; RMS is in Q4.28 units using
  f64 square root, while integer differences/counts remain authoritative.
  Null audio uses A-B and saturates only when materialized as AudioBuffer.
- Freeze copies rendered Q4.28 PCM into an Exact Source without mutating the
  graph. Persistent storage remains deferred to M5.

## M0 bootstrap decisions
- Workspace and package version start at `0.1.0`; Rust 1.85.1 is pinned because
  it is the first stable release supporting edition 2024. Workspace crates use
  edition 2024 and declare Rust 1.85 as their minimum. No third-party Cargo
  dependencies are needed for the skeleton.
- `rust-toolchain.toml`, Nix dev shell, and CI all target Rust 1.85.1; the
  Nix shell obtains that toolchain through rust-overlay and includes rustfmt,
  Clippy, `wasm32-unknown-unknown`, Git and Git LFS.
- M0 portable crate smoke tests verify expected Cargo package metadata. M1
  replaces them with behavior tests for the confirmed sample, buffer, PCM,
  frame, and sine contracts.
- The MIT license uses conspicuous `[YEAR]` and `[COPYRIGHT HOLDER]`
  placeholders; replace them before release.
- Nixpkgs tracks `nixpkgs-unstable` to match the NixOS host; its revision and
  the rust-overlay revision are recorded in the generated `flake.lock`.
- M0 WASM checks compile and link the portable crates for
  `wasm32-unknown-unknown`; they do not execute the artifact in a browser or
  another WASM runtime.

## Design direction
- Arbitrary channel counts in core; initially stereo-focused UI.
- Native runtime and portable WASM subset; CLI/CUI, WebUI, API, MCP share a model.
- Render automatically after changes; playback consumes rendered audio. Cache unchanged results. Recording stays separate.
- Core does not understand notes, tuning, microtones, MIDI, beats, tempo, meter or grid. Sequencers convert musical descriptions into module inputs; independent or shared tempo maps are possible.
- Support noncausal operations, lookahead, reverse sound and whole-input processing; no fixed realtime block size required.
- Built-in sine/additive synthesis, FM, sampler, EQ, compressor, mix, gain, reverse. Larger instruments and VST3 through external harnesses.
- Treat bus/send/return as ordinary routing, branching and mixing rather than special core entities.

## Proposed, not yet final
- Tagline “Beyond real time.” and descriptor “An offline audio rendering
  engine.” remain proposed; the project name functone is confirmed.
- DAG-only graph initially; feedback internal to a module.
- Signed frame positions and unsigned frame counts; exact ranges and negative-frame handling pending.
- Mix matrix for arbitrary channel mapping; explicit channel conversion.
- Freeze Impure results into immutable audio assets; no automatic rerun of frozen nodes.
- Initial crate layout and milestone criteria in accompanying documents.

## M4.1 — basic sources, envelopes, and control signals
- M4 is delivered in sub-milestones. M4.1 contains basic sources, envelopes,
  and control signals only; musical time, tuning, sequencers, samplers,
  filters/dynamics, analysis data types, and MIDI remain in M4.2–M4.6.
- Control is a distinct graph value type from Audio. M4.1 supports scalar
  finite `f64` controls in constant, point-curve, and sampled forms. Graph port
  contracts specify meaning and units; Audio/Control connections are rejected
  instead of implicitly converted.
- Applying a Control to Audio is an explicit `ControlGain` processing node;
  it samples at the positioned audio frame, preserves the audio shape and
  position, and quantizes each product once to Q4.28. Additive, FM, and PM
  graph nodes accept explicit Control inputs for amplitude envelopes.
- Frequency controls are in Hz. Amplitude controls are linear multipliers
  where `1.0` is the +1.0 Q4.28 / 0 dBFS reference; values are not restricted
  to [0, 1]. FM modulation is dimensionless and scales deviation in Hz; PM
  modulation is dimensionless and scales phase depth in cycles.
- Constants span every frame. A point curve holds its endpoint values beyond
  its first/last point; each point selects Step or Linear interpolation toward
  the next point. Curves require at least one point, finite values, and
  strictly increasing frame positions. Sampled controls have an explicit
  signed start frame and return zero outside their stored half-open range.
- Constants, Step-only curves, and sampled controls preserve Exact input bits.
  Linear curve interpolation uses `f64` and is Pure. Control hashes use a
  versioned domain and canonical little-endian `f64::to_bits` encoding, and
  participate in typed graph evaluation and render keys.
- Existing fixed sine and CLI forms remain compatible. Oscillator phase is
  measured in cycles at frame zero, where zero phase starts at zero and a
  quarter cycle starts at positive peak. Per-frame frequency is sampled at
  that frame; phase advances by its frequency divided by sample rate after
  producing that frame. Sine, controlled sine, additive, FM, and PM are Pure.
- FM changes instantaneous frequency and integrates it into phase. PM adds
  a control-scaled phase offset in cycles to carrier phase. Additive synthesis
  sums component values in `f64` and performs one final Q4.28 quantization,
  without normalization.
- Seeded white noise uses SplitMix64 with an explicit `u64` seed and maps each
  generated word's upper 32 bits directly to signed Q4.28 `i32` raw samples.
  The algorithm and mapping are fixed and tested across Native/WASI; noise is
  Exact. OS entropy and wall-clock state are not consulted.

## M4.2 — musical time, tuning, and sequencing
- Musical concepts live in a new portable `functone-seq` crate depending on
  core/DSP; `functone-core` continues to expose only integer sample-frame
  coordinates. One quarter note is one beat. Beat positions and durations
  are normalized signed rational values, permitting negative positions and
  non-PPQ subdivisions without quantizing the sequence model.
- Tempo is a positive rational BPM. A tempo map has a positive sample rate,
  base tempo, and strictly ordered piecewise-constant changes at arbitrary
  rational beats. The base tempo applies before the first change; each change
  applies from its beat onward. Beat zero maps exactly to frame zero. Frame
  conversion integrates crossed segments as exact rational arithmetic,
  rounds the final absolute position once to nearest-even, and converts a
  duration by subtracting independently converted start/end positions.
  Tempo ramps and MIDI PPQ conversion remain excluded (M4.6 owns MIDI).
- Tuning maps signed scale degrees using a reference frequency/degree, an
  ascending list of positive within-period ratios beginning at 1.0, and a
  finite period ratio greater than 1. Ratios are not restricted to octave
  scales or 12 divisions. Equal divisions are generated from the supplied
  period ratio. Direct frequency-in-Hz events remain available. Floating
  frequency calculation is Pure and rejects non-finite/non-positive inputs
  and results.
- A note event has an absolute beat start, positive note duration, positive
  gate duration no longer than note duration, either a scale degree or direct
  Hz pitch, and finite linear amplitude. Sequences permit arbitrary
  polyphony. Planning converts start, note end, and gate end independently
  to absolute frames. A per-note renderer receives this plan and returns
  positioned relative audio; its actual buffer extent is the render duration
  and may include pre-onset audio or release tails after gate/note end. The
  sequencer shifts voices onto the timeline and sums them through the existing
  Mix Matrix. Scheduled scale-degree pitches are Pure due to floating tuning;
  direct-Hz pitch planning is Exact. `RenderedVoice` declares the renderer's
  classification and `RenderedSequence` propagates the weakest classification
  across the voice and tuning dependencies. Empty output is Exact. The model
  has no voice stealing, realtime scheduling, or MIDI note numbering.

## M4.3 — sampler
- A sampler is an ordinary offline DSP operation over an in-memory
  `AudioBuffer`; a graph node can consume any `PositionedAudio` output,
  including audio rendered by another DSP. File access and WAV decoding stay
  outside DSP. The source's timeline start is not its local sample coordinate:
  sampler ranges index the source buffer from frame zero, while output
  placement has a separate timeline start.
- Sampler configuration specifies a half-open source range, initial local
  source position, output start and frame count, source and output sample
  rates, interpolation, and loop mode. Sample-rate conversion is explicit in
  the sampler: source frames per output frame are `playback_rate *
  source_rate / output_rate`; playback rate 1.0 preserves playback speed
  while the explicit rate ratio accounts for differing sample rates.
- Playback rate and linear amplitude are `ControlSignal`s evaluated at each
  absolute output frame. Playback rate may be positive, zero, or negative;
  the source read head starts at the configured local position, reads before
  advancing, then advances by that frame's rate. Amplitude is a linear
  multiplier with 1.0 as unity. Output retains source channel count.
- Nearest Neighbor chooses an integer source frame with nearest-even ties.
  Linear interpolation blends adjacent Q4.28 values in `f64`, multiplies by
  amplitude, then quantizes and saturates once to Q4.28 using the existing
  nearest-even rule. It does not normalize or reduce internal headroom.
  One Shot returns silence for each out-of-range interpolation tap; linear
  interpolation at a range edge therefore blends with silence. Neither mode
  is band-limited, so playback that skips source frames may alias.
- Forward Loop and Ping Pong Loop use non-empty half-open subranges contained
  within the source range. Loop mapping applies from the initial position.
  Forward mapping wraps modulo range length; Ping Pong reflects over sample
  endpoints without duplicating the turnaround endpoint (period
  `2 * (length - 1)`). A one-frame loop holds its sample; an empty loop is
  invalid. Linear interpolation at Forward Loop's end wraps its second tap to
  the loop start; Ping Pong interpolation follows the reflected coordinate.
  One Shot has no loop range. Crossfade and gate-based loop release are out.
- The sampler is Pure because fractional read-head accumulation and
  interpolation use floating point. Nearest Neighbor at equal source/output
  rates and constant playback rate 1.0 preserves each Q4.28 source bit exactly
  in output; this tested subcase does not upgrade the general node
  classification. Render Keys include all sampler configuration; audio and
  both controls are ordered graph inputs and contribute their hashes. Sampler
  nodes use the existing Pure same-process/environment cache policy.
- In `functone-seq`, target Hz divided by the sample's declared reference Hz
  supplies a note's playback-rate multiplier. Musical pitch resolution stays
  in sequencing; sampler DSP remains frame/rate based. Per-note rendering
  retains independent positioned voices and explicit mixing.

## M4.4 — EQ, filters, compressor, and limiter
- Biquad uses the RBJ Audio EQ Cookbook equations and direct-form I state
  (`y=b0*x+b1*x1+b2*x2-a1*y1-a2*y2`). Coefficients are normalized by `a0`;
  Low Pass, High Pass, constant-peak Band Pass, Notch, Peaking EQ, Low Shelf,
  High Shelf, and All Pass are supported. Frequency is Hz, Q dimensionless
  (unused by shelves), gain and levels are dB relative to normalized Q4.28
  amplitude 1.0 (dBFS), and shelf slope S is in `(0,1]`. Frequency is strictly
  between zero and Nyquist; Q must be positive for Q-based modes.
- Biquad controls are sampled at each absolute input frame. Coefficients are
  recomputed only when relevant sampled parameter bits change. Per-channel
  input/output delay state begins at zero for each render and persists across
  coefficient changes; updates do not reset history. Non-finite parameters,
  coefficients, state, or output fail the render. Filters quantize/saturate
  once per output sample and preserve position and channel count. They are
  Pure because they use f64.
- Compressor uses linked peak detection: the maximum absolute normalized
  amplitude over detector channels, converted by `20*log10(peak)`; zero maps
  to negative infinity and requests unity gain. Lookahead L examines absolute
  frames `[t,t+L]`, inclusive, with silence outside the detector range. It
  affects gain timing, never output position or length. External sidechain
  channels need not match main channels; channels are reduced to one linked
  detector value and aligned by absolute frame position.
- Hard knee follows the threshold/ratio static law. Soft knee uses quadratic
  dB interpolation over a specified knee width. Attack/release are frame
  counts and use a one-pole gain smoother with `alpha=exp(-1/N)` for nonzero N;
  attack applies when gain decreases and release when gain increases. Initial
  gain is unity. Threshold and makeup gain are Control inputs sampled at the
  main frame. One linked gain is applied to all main channels, preserving
  stereo image.
- Sample Peak Limiter uses the same linked peak and inclusive forward
  lookahead. Gain reduction is immediate; recovery toward unity uses the
  release one-pole. No real-time delay is added and main placement is
  unchanged. After Q4.28 quantization, a boundary guard limits raw samples to
  the greatest representable integer not exceeding the ceiling. This is not
  True Peak limiting and gives no inter-sample guarantee.
- Biquad, compressor, and limiter are Pure. State is local to each render, not
  carried between requests. Processing parameters and ordered input/control
  hashes enter existing Render Keys; Pure cache reuse follows the same-process
  runtime-identity policy. Gate/Expander, Linear Phase EQ, oversampling,
  multiband processing, and True Peak limiting remain out of scope.
  Normative coefficient and level equations are in `DSP_M4_4.md`.

## M4.5 — analysis modules and additional data types

- Analysis is a tagged immutable render value with a dedicated typed port.
  Known output kinds are Peaks, Levels, Waveform, Spectrum, Spectrogram,
  NoiseFloor, DynamicRange, Loudness, and PeakNormalization. Subtype mismatch
  is rejected at connection time. Values are shared by `Arc`, hashable as
  render inputs, cacheable using existing keys, and may be explicitly mapped
  to Control. No generic tensor or text-log result is introduced.
- Graph operations return a vector of port values; legacy single-output
  operations replicate their one result where requested. Peak normalization
  is a concrete two-output operation (Audio plus an exact rational-gain
  record), proving mixed typed outputs. The whole node output bundle is cached
  and computed once.
- Exact peak and waveform summaries use widened integer/raw-Q4.28 values.
  Floating point RMS/DC/dBFS results are separate Pure analysis results. Empty
  intersections contain unavailable values; nonempty silence is represented
  with zero levels or tagged negative infinity. A first-in-time tie rule is
  used for peak frames. Full-scale excess, Q4.28 endpoint occurrence, and
  prior arithmetic clipping are distinct concepts.
- Spectrum/STFT use RustFFT f64, arbitrary sizes from 2 through 65,536,
  Rectangular or periodic Hann windows, one-sided linear amplitudes with
  coherent-gain correction, and exact odd/even Nyquist scaling. STFT starts
  windows at the requested absolute range start, advances by positive hop,
  zero-pads final windows, and never reads outside the requested range.
  Checked caps are 65,536 windows, 64 channels, and 4,194,304 output f64
  values. Allocations beyond limits fail explicitly.
- Noise floor and dynamic range are per-channel block amplitude-distribution
  estimates: nearest-rank 10th/95th percentiles of absolute linear samples in
  one-second blocks. They are descriptive heuristics, not calibrated noise
  measurements, not a scalar whole-program loudness range, and can mislead on
  short or nonstationary material.
- Loudness requires explicit Mono or Stereo layout; no channel-layout guessing
  or surround weighting is implied. K-weighted energy follows ITU-R BS.1770-5
  with `-0.691 + 10 log10(weighted energy)`; Momentary is 400 ms, Short-term
  3 s, each updated at 10 Hz. Integrated uses 400 ms blocks / 75% overlap,
  −70 LUFS absolute and −10 LU relative gating. Loudness Range uses 3 s
  windows at 10 Hz, −70 LUFS absolute and −20 LU relative gates, and the
  10th-to-95th percentile spread, with a separate stability flag that remains
  false for scopes shorter than 60 seconds. True Peak remains an explicit NotMeasured
  field. This is an implementation of the summarized algorithm, not a claim
  of full EBU R128 compliance.
- Peak normalization is explicit, global across channels, and Exact: each
  sample is scaled by an integer rational to a positive Q4.28 target with
  nearest-even rounding and saturation. Empty and silent audio are unchanged.
  It preserves placement/shape and is never implicit.
- FFT/STFT and floating point statistics/loudness/noise analyses are Pure.
  RustFFT 6.4 is pinned through Cargo.lock (crate version 6.4.1, dual MIT or
  Apache-2.0); it is the only added direct dependency and supplies the FFT
  implementation. Its dependency tree is limited to FFT/numeric support
  crates. No architecture-specific SIMD feature is activated;
  existing Pure cache identity remains process-local and no cross-process
  portability is asserted. Integer analysis and normalization are Exact.
- Loudness equations summarize ITU-R BS.1770-5 and EBU Tech 3341 v4 / Tech
  3342 v4 (Nov 2023); document links and implementation caveats are in
  `DSP_M4_5.md`.

## AI4a — Time-domain WAV Analysis

- Keep standalone file access, CLI parsing and JSON construction outside
  `functone-analysis`. Its `time_domain` API consumes decoded planar Q4.28
  samples and returns typed measurements. The CLI reuses the existing PCM16/
  PCM24 WAV parser/decoder and render Range endpoint conversion; it hashes the
  exact bounded file bytes it analyzes.
- Measurements cover the selected half-open WAV-frame range. Aggregate RMS
  divides the sum of squares of every channel sample by the total sample count;
  it is not a downmix. Peak ties are resolved by earliest absolute frame, then
  lowest channel index. Full-scale count is the count of samples that re-encode
  to either selected PCM rail, not a clipping diagnosis. Undefined dB and
  correlation results serialize as null.
- Windows are non-overlapping from range start and never padded. Exact and
  threshold silence are separate observations over the range, independent of
  windows; the same minimum duration applies to both. Silence threshold is
  quantized once to unsigned Q4.28 magnitude with nearest ties-to-even;
  minimum duration is rounded upward to frames.
- Bound WAV bytes at 64 MiB, channels at 64, decoded channel-frames at
  16,000,000, windows and each silence-region set at 4,096, and emitted window
  channel-statistics records at 32,768. Reject over-limit results rather than
  truncating. The CLI enables dedicated time-domain and spectral Analysis
  features while excluding the unrelated Matching Pursuit API.
- AI4a does not add FFT, loudness, True Peak, Stems, Project-time mapping or
  automatic musical judgments. AI4c must observe existing DAG Outputs rather
  than assume fixed Tracks, define Pre/Post-effect and Node Tap semantics,
  and not promise that Stems reconstruct Final Output in the presence of
  nonlinear processing or quantization.

## AI4b.1 — FFT and Band Energy

- Keep FFT work in the portable `functone-analysis::spectral` feature and use
  the already pinned Workspace `rustfft` 6.4 dependency. The CLI enables this
  feature alongside `time-domain` while excluding Matching Pursuit. Do not
  alter the analysis crate's existing default features.
- Spectral work is opt-in. Keep Analysis Report v1 and append `spectral` only
  when requested. Full per-bin arrays require `--spectrum-bins`; compact bands
  and peaks are the default spectral output.
- Use unnormalized f64 forward FFTs, periodic Hann, one-sided bin Power, and
  average per-bin linear Power across complete Hop-positioned windows. A
  shorter selected range uses a Hann over its observed length and zero-pads;
  a single frame uses a unit coefficient. An incomplete tail is omitted and
  reported rather than padded into an extra FFT Window.
- Limit FFT windows to 16,384, the work proxy to 250,000,000
  `channels * windows * FFT_size * log2(FFT_size)` units, and all requested
  overall/per-channel bins to 65,536. Reject requests that exceed the limits;
  do not shrink FFT size or Hop silently. This proxy bounds requested work but
  is not an allocation or memory verification.
- Report fixed half-open bin-center frequency bands with effective coverage;
  no-bin and above-Nyquist results are unavailable/null, not zero. Peak
  candidates exclude DC and use the lowest index of a local equal-power
  plateau. Bin spacing is reported but is not asserted to equal frequency
  resolution. Peaks are not pitch recognition, and band ratios are not
  loudness or mix judgments.
- AI4b.1 did not implement temporal Spectrum or spectral descriptors; these
  were added in AI4b.2. Loudness/True Peak and Stems remain separate roadmap
  stages.

## AI4b.2 — Spectral Features and Temporal Spectrum

- Derive centroid, bandwidth, rolloff and flatness from the average linear
  one-sided bin-Power spectrum. Do not average per-FFT-window feature values.
- Define Flux as normalized-power Total Variation between adjacent windows;
  transitions involving a zero-power window are undefined and are not skipped.
  The combined Flux uses the channel-mean spectrum, rather than averaging
  channel Flux values.
- Assign FFT windows to non-overlapping temporal intervals by the center of
  observed samples; keep coverage as the hull of the assigned observed sample
  ranges. This is a summary grouping, not strict interval clipping; use
  `--range` to keep all observed samples inside a requested selection.
- Calculate full-range features, interval summaries and Flux in the existing
  FFT pass. Hold only per-window scratch and the previous spectrum for Flux;
  do not retain every window's bins.
- Keep Analysis Report v1 and AI4b.1 Spectrum fields stable. Append
  `features` and `temporal` only when explicitly requested. Compact temporal
  reports are positional rows with a shared column list; detailed reports add
  per-channel values.
- Bound interval count to 4,096, detailed channel records to 32,768 and
  conservative temporal numeric cells to 262,144. Reject over-limit requests
  before FFT execution instead of coarsening intervals or dropping channels.
- Bound measured per-interval bin-summary scans separately at 250,000,000
  estimated bin passes, using the upper bound
  `min(interval_count, fft_window_count) * output_record_count * bin_count * 16`.
  The AI4b.1 FFT work proxy does not claim to account for every summary or
  Flux operation; both estimates are proxies rather than memory counts.
- Feature and Flux floating-point values are reproducible within the same
  binary/environment but are not promised byte-identical across FFT backends
  or platforms. Integer range and interval assignments remain exact.

## M5.1 — Sequence Renderer and Voice Graph integration

- The Project Node `sequence_renderer` has a single Audio output and an
  explicit `per_note` mode. It reuses an ordinary Graph Definition as its
  Voice; the selected public Voice output must be Audio, and the Voice maps
  only its needed public Parameters and Input Ports. It is Project-layer
  orchestration, not a DSP primitive or new musical DSP Port.
- Renderer settings use typed Static Bindings. `sequence_ref` and
  `time_position` join the semantic Parameter Type vocabulary. Renderer
  transforms use Sequence Instance arithmetic. Format-fixed transform
  defaults are serialized explicitly; Tuning, Tempo Map and Tempo Origin
  continue to use the already specified resolution rules.
- Voice arguments may use a context-limited `note_field`; Voice inputs may
  use context-limited `note_gate`. Note fields have explicit types and no
  implicit conversion. External signals pass in Voice-local coordinates.
  Gate is half-open, zero before onset and after its end, and does not imply
  an envelope.
- Voices render from local onset zero and their positioned relative audio is
  shifted to the absolute onset, including negative pre-onset and release
  tails. Output channels are explicit and must match every Voice. Existing
  Q4.28 Mix semantics and deterministic expansion order apply, without
  automatic gain or polyphony normalization. Output extent includes both
  logical Sequence placement and all Voice audio ranges.
- Existing `NoteSequence::render_with()` supplies ordered per-note planning,
  positioned tails, channel validation, Mix and weakest-class propagation.
  It does not express Project placement, logical silent extent, or an empty
  output at nonzero placement. Existing `mix()` likewise ignores empty inputs
  in extent calculation. A Project orchestration layer and possibly additive
  runtime/control APIs are needed; existing method semantics are not changed.
- Render Keys include effective Voice inputs and only used bindings, not
  provenance IDs or unbound note fields. Placement after Voice rendering is
  not a Voice cache dependency unless a field such as `start_frame` is bound.
  Per-note seeds are never derived implicitly. Sequence scheduling and Mix
  propagate Exact/Pure/Impure conservatively, including Pure tuning and the
  Voice's own classification.
- A per-note Voice dependency graph cannot contain a Sequence Renderer.
  Other Graphs may contain multiple renderers and combine them normally.
  Sequence-aware instruments remain a future mode. Placement/extent
  orchestration, Runtime DAG expansion, and resource caps remain
  implementation/design follow-ups. Gate semantics are specified below.

## M5.1 — Control Signal Definition

- Project Control Definitions use the built-in structured Parameter Type
  `control_definition`, with tagged `constant`, `curve`, and `samples` forms.
  Control is scalar and is reused through ordinary Graph Definitions and
  typed Control Ports; there is no root `controls` map. `control_source`
  takes a `definition` Parameter, no inputs and emits one `control` output.
  Constant Signal Binding remains a separate inline Constant Control form.
- Curves have one explicit coordinate kind: signed frame, Rational seconds,
  or Rational beat with an explicit Tempo Map ID. All control points are
  strictly increasing, finite, ordered values with Step/Linear interpolation
  from each point to its successor. Endpoints hold outside the point range;
  the last point's interpolation remains stored and semantically participates
  in the existing hash and reproducibility classification.
- Seconds and beats are mapped to absolute frame positions with exact
  Rational time conversion and nearest-even rounding before interpolation.
  Curve Linear interpolation is in frame/time coordinates, not musical beat
  coordinates. Colliding mapped positions are Runtime conversion errors;
  valid authored positions remain unchanged in Project JSON.
- Samples use signed frame start and ordered finite f64 values, return zero
  outside their half-open range, and allow empty arrays. They are never
  implicitly resampled or changed into Constant signals. Large sample arrays
  and external Control Assets remain future work.
- Runtime hashes and classes remain unchanged: Constant/Samples and all-Step
  curves are Exact; a Curve containing any Linear point is Pure, including a
  Linear final point. Runtime hashes encode variant and authored Runtime
  representation, including signed-zero bits and final-point interpolation;
  mathematical equivalence does not imply hash equality.
- The existing Step Envelope can encode `note_gate` over the entire signed
  FramePosition query domain using at most three points, including u64 Gate
  durations above i64::MAX by holding 1 through i64::MAX. Zero Gate uses
  Constant 0. This is O(1) storage and requires no new signal variant for
  correctness; an allocation-free Gate variant is optional pending profiling.
- No generic expressions, embedded ADSR/LFO, Control Asset format, beat-linear
  interpolation, or new Control DSP operations are introduced. Existing
  Content Hash, Render Key, and Exact/Pure/Impure rules are not changed.

## M5.1 — Asset Definition, resolution and audio-source integration

- Asset Definitions are entries in the root `assets` map keyed by persistent
  Asset ID. The initial fields, in canonical order, are required `kind`
  (`audio`), optional `name` and `description`, required Project-relative
  `path`, required `format` (`wav` initially), and optional `file_hash`.
  Asset ID, path, display metadata, source bytes, decoded Runtime audio,
  placement, render artifact and caches remain distinct. Asset IDs do not
  derive from path or hash, and identical content/path can have several IDs.
- Asset paths use `/`, allow Unicode without case or Unicode normalization,
  and reject absolute/drive/UNC paths, traversal, URLs, expansion syntax,
  backslashes, empty/dot components and NUL. The initial filesystem resolver
  is Project-root confined, including symlink resolution. Physical root
  selection and loading belong to M5.2; filesystem, Git/LFS, browser storage
  and network APIs do not enter the portable Project model or DSP.
- Optional `file_hash` has the exact lowercase `sha256:` prefix and 64 ASCII
  hex digits; input digits may use either case and canonical output is
  lowercase. It identifies the expected digest of the entire file byte stream
  with standard SHA-256 and no Functone prefix. It
  pins expected bytes when specified; mismatch blocks dependent rendering and
  cannot be bypassed through cache. Omission is distinct and does not cause
  hash insertion on save. Pin/update/inspect workflows are M5.3 work. File
  Hash is distinct from decoded AudioHash, positioned hash and Render Key.
- Initial Audio format is `wav`, currently supported by core RIFF/WAVE
  integer PCM16/24 decode. Decoding is from bytes, interleaved input becomes
  planar Q4.28, and integer PCM conversion is exact under the existing core
  mapping. Float32, PCM32, RF64 and compressed formats are not supported by
  this decoder. Sample rate, channels, frames and PCM format are derived from
  content rather than duplicated in the Asset Definition.
- The semantic `asset_ref` Parameter holds an Asset ID string, not a path.
  `audio_source` has `asset` and `placement` Static Parameters, no input, and
  Audio output `audio`. Placement locates the asset's first sample without
  stretching; the operation lowers resolved in-memory audio to existing
  `AudioOp::Source`. Ordinary Project graph audio must use Project sample rate;
  `audio_source` rejects a rate mismatch instead of resampling implicitly.
- `sampler` reads ordinary Project-rate Audio input, with Project rate as both
  source and output rate. `asset_sampler` reads an Audio Asset at its native
  rate and outputs at Project rate, lowering through existing source/sampler
  functionality rather than adding a DSP algorithm. Their project parameters
  correspond to `SamplerSpec`; source range is local, half-open and optionally
  defaults to the full buffer, initial position defaults to that range's
  start, output start defaults to zero, output frame count is required,
  interpolation defaults to linear, and loop mode to one-shot. Both Control
  inputs default to constant 1.0. Current One Shot allows an empty source
  range; loop ranges must be non-empty and contained within the source range.
- Asset bytes verified against File Hash are the same bytes decoded for that
  render. This is per-Asset snapshot consistency, not a multi-file atomic
  snapshot. Missing assets are saveable but block only dependent renders; LFS
  pointer text is not audio. Decode caching is distinct from DSP caching, and
  a hash check remains mandatory even on cache reuse. No File Hash or Asset
  identity is unconditionally added to existing DSP keys.
- Current implementation checks: `content_hash` includes sample rate,
  channels, frame count and planar Q4.28 words; `positioned_hash` also includes
  start frame. Sampler indexes local buffer frames, samples both Controls at
  absolute output frames, reads before advancing by
  `playback_rate * source_rate / output_rate`, inherits channel count, allows
  zero output frames, and is Pure. The CLI reads files outside core. There is
  no Asset Resolver or `asset_sampler` DSP variant yet.
- Implementation questions remain: secure root-relative resolution,
  acquisition and cache lifecycle; decode/runtime allocation limits; exact
  `u64` source-range-start conversion to the Sampler's `f64` initial position
  above 2^53; asset_sampler lowering; operation-specific diagnostics; and
  Asset-management/Git LFS workflows. No code, Project crate, complete
  Operation Catalog or JSON Schema is introduced by this decision.

### H.3f — Asset and Control Definitions

- H.3f proceeds through six incremental stages. H.3f.1 adds Project-owned
  `AssetPath`, whose private String is constructed
  only after the platform-independent logical-path grammar succeeds. It keeps
  accepted text exactly and reports structural errors with a fixed
  deterministic precedence. It does not normalize, check filesystem
  portability, resolve references, or access files. Its Error types carry no
  input copy, source span or Diagnostic state. The type supports borrowed
  string lookup and ordinary Rust hashing/order; this is not persistent
  content hashing. Host-side resolver safety remains a distinct M5.2+
  responsibility, including root confinement, symlink/check-use concerns,
  Windows path rules, no expansion or URL decoding, and verification of the
  same bytes that are decoded. H.3f.2 adds Project-owned `FileHash`, storing
  exactly 32 digest bytes with strict `sha256:` parsing (case-sensitive
  lowercase prefix, either-case hex input, lowercase canonical output). Its
  parser classifies errors in prefix, byte length, then first invalid-hex-byte
  order. Its Rust equality/order/hash operate on bytes; Rust `Hash` is not
  persistent content identity. It does not compute SHA-256 or inspect files.
  Resolver verification and pin/update workflows remain later
  responsibilities. H.3f.3 adds Project-owned `AssetDefinition::Audio` and
  the closed `AudioAssetFormat::Wav` vocabulary. The Asset ID stays in the
  enclosing map key; optional metadata is retained verbatim; the required
  checked path and declared format are never inferred from the filesystem.
  Model equality covers its stored fields, while Runtime/file identity and
  resolution remain separate. Replacing a path does not implicitly clear an
  expected File Hash. No Asset map, resolver, or validation behavior is added.
  H.3f.4 reviews the Control/Asset Model against Project Format and Runtime
  boundaries without changing production behavior; its evidence and one
  Runtime numerical finding are recorded in `H3F4_BOUNDARY_REVIEW.md`.
  H.3f.5 measures default layouts, owned capacities, construction/Clone/
  equality/Drop behavior, and representative Native RSS without changing the
  existing Vec/Box/String ownership. The measurements do not justify a model
  redesign; details are recorded in `H3F5_MODEL_LAYOUT.md`. H.3f.6 verifies
  composition through the public Project Model API and records completion in
  `H3F_COMPLETION.md`. Control lowering, secure Asset resolution, Project
  integration, and Runtime use remain future work.

## M5.1 — Render Target and Render Artifact Export

- Separate Graph Instantiation, Signal Rendering and Artifact Export. A
  Target is a root `targets` entry keyed by Target ID, with canonical fields
  `name`, `description`, `graph`, `arguments`, `inputs`, `outputs`. Omitted
  argument/input/output maps normalize to empty and canonical output emits all
  three. A Target makes one independent top-level Graph Instance; its selected
  outputs share that instance. Distinct Targets do not explicitly share an
  instance, though existing cache rules may reuse eligible computations.
- Target arguments permit only literal Static Bindings; Target inputs permit
  only Constant Signal Bindings whose value is a literal. A Target has no
  parent Parameter or Graph Input scope. Output IDs are their own persistent
  namespace and map to public Graph Port IDs without repeating Port Type.
  Several Target Outputs may choose one Port with different exports.
- Selected outputs in a single Target session share evaluation results,
  including results of Impure nodes. This session sharing is distinct from
  cross-session cache reuse. Existing AudioGraph evaluates one requested output
  per public call; a single call evaluates each dependency once and captures
  all outputs of each node, but separate calls rerun Impure nodes. A public
  multi-output/session evaluation API or equivalent orchestration is required;
  this does not change existing Render Key/cache semantics. The implemented
  `MemoryRenderCache` is process-memory only; no durable cross-run Render Cache
  exists yet.
- Export is optional: without it, the typed Audio/Control/Analysis Runtime
  result is returned. Initial Export kinds are `wav` for Audio,
  `control_json` for Control, and `analysis_json` for Analysis. Type mismatch
  is an error. Destination directories are caller-selected; optional
  `filename` is a single logical basename, and omission derives
  `TargetID.OutputID.Extension` without writing the derived value back.
- WAV Export fields are ordered `kind`, `filename`, `pcm_format`, `range`,
  `clipping`, `dither`, `metadata`. Defaults are PCM24, native range, clipping
  warn and no dither; canonical output materializes these defaults. Only
  PCM16/24 are initial formats, using existing Q4.28 nearest-even conversion
  and saturation, Project sample rate and rendered channel count. No implicit
  rate/channel conversion, gain, normalization, limiter or dither is applied.
- `native` exports the PositionedAudio buffer as-is and does not preserve its
  timeline start in ordinary WAV. `from_zero` clips before frame zero and
  pads missing leading silence; all-pre-zero input yields zero frames.
  `explicit` converts two required Time Positions to absolute frame endpoints,
  uses nearest-even conversion and extracts/pads the half-open range. Rounded
  empty ranges are allowed. Export range is post-render and does not change
  DSP state or work extent.
- Clipping `error`, `warn`, `allow` concerns final PCM saturation after
  nearest-even rounding. Warn reports and saturates; allow explicitly permits
  saturation; error rejects. Existing Peak Analysis reports PCM16/24
  saturation counts at this same rounded boundary, but Export must apply the
  policy to only the selected output range. No normalization/limiter is added.
  Initial dither is explicit `{"kind":"none"}` only; any future TPDF must
  define deterministic randomness and cache interaction.
- WAV Export metadata may contain title, artist, album, copyright, comment and
  genre, mapped respectively to RIFF INFO INAM/IART/IPRD/ICOP/ICMT/IGNR.
  Metadata does not affect DSP Render Keys or AudioHash. Project strings are
  Unicode and UTF-8 is preferred for the chunk, but cross-tool text
  compatibility is not guaranteed. Current `encode_wav` emits minimal PCM
  RIFF/WAVE and no metadata; a future encoder extension is required. It accepts
  positive-channel zero-frame Audio and produces a zero-data RIFF WAV; channel
  count, RIFF data size and byte-rate arithmetic are checked. RF64 is not
  silently substituted.
- `control_json` and `analysis_json` are independent version-1 artifact
  envelopes. Control JSON preserves Runtime Constant/Curve/Samples in frame
  coordinates, including existing endpoint behavior and finite f64 bits.
  Analysis JSON preserves existing tagged `AnalysisData` and `AnalysisKind`;
  existing `Measurement` is `Finite`, `NegativeInfinity`, `Unavailable`, or
  `NotMeasured`, represented by tags rather than non-standard JSON numbers,
  null or zero. Per-kind artifact schemas remain to be aligned in F.8. Current
  loudness true peak is NotMeasured; no true-peak value is fabricated.
- Graph Analysis is not implicitly analysis of final exported PCM. Range,
  padding and PCM conversion can change artifact contents. DSP Render Keys
  exclude Export format/range/clipping/dither/metadata/filename/destination as
  unconditional inputs. Artifact caching is a separate future M5.4 concern.
- Outputs must not overwrite Project definitions, any registered Asset or
  another output in the same run. Existing artifact replacement requires
  explicit host authorization, which never overrides those protected files.
  Detect collisions and aliases (symlinks, hardlinks and platform case rules).
  Validate before publishing; do not truncate a valid artifact on failed
  replacement. Safe path handling, temporary files and atomic single-file
  publication are M5.2 work; multiple artifact publication is not initially
  transactional. Render Report is generated execution data, not Project data.
- Current `functone-wasm` exposes only smoke/test code and no Project or
  artifact API. The CLI writes simple WAV files via the existing encoder but
  has no Target renderer. Multiple-output session API, range extractor,
  clipping policy wrapper, metadata encoder, Control/Analysis artifact
  serializers, output safety and Render Report remain unimplemented.
- Existing `functone-seq::NoteSequence::render_with` returns a
  `RenderedSequence` containing one `PositionedAudio` and a reproducibility
  class; it does not retain the Project's logical Sequence range or export
  artifacts. Its empty-note case is zero frames at frame zero. Project-level
  Sequence Renderer extent and any Export range therefore remain orchestration
  responsibilities, not current `functone-seq` or WAV-encoder behavior.

## M5.1 — Primitive Operation Catalog

- The initial Project catalog contains the twenty operations and contracts in
  `OPERATION_CATALOG.md`. Project Operation IDs, named ports and Project
  Parameter Types are separate from Rust `AudioOp` variants, numeric Runtime
  ports, Render Key modules, and lowering. `sequence_renderer` is a separate
  Node kind; `asset_sampler` is a Project lowering over existing source and
  sampler functions.
- The catalog fixes authored Parameter names/types, required values, fixed
  versus derived defaults, named typed ports, structural parameters and the
  Runtime port mapping. The Rust catalog will be the implementation source of
  truth; JSON catalogs, schemas and docs should be generated or checked against
  it. Implementation, validation reuse, lowering and schema output are future
  work, not M5.1 completion.
- Project finite f64 values remain authored values. Project-to-Runtime
  conversion uses existing Q4.28 ties-to-even conversion for Sample fields,
  but must reject out-of-range values before the low-level helper's saturation
  can silently alter them. Runtime DSP arithmetic retains its existing
  saturation and reproducibility semantics.
- Runtime port mappings are explicit and independent of JSON map ordering.
  Compressor sidechain mode and Analysis kind/source are literal-only because
  they determine port shape or subtype. Variadic Mix inputs preserve binding
  array order. `peak_normalize` retains its Audio and
  PeakNormalization outputs as one operation.
- Enum choices are a nonempty unique string set; comparison is case-sensitive,
  with no Unicode normalization. Type identity is set-based, but serialization
  preserves choice array order. `string`, Enum and Enum subsets remain distinct
  types; there is no implicit conversion or subset relation.
- Inspection of current DSP confirms the 20-operation mapping and intrinsic
  reproducibility recorded in the Catalog. Important lowering requirements
  remain: Project named-to-numeric port construction; Asset/Control/time-range
  resolution; checked Project f64-to-Sample validation; and `asset_sampler`
  expansion. Current DSP does not expose a shared Project validation/catalog
  API.
- F.8.2 examples are constrained to existing operations and Control forms.
  They cannot assume Control arithmetic, LFO/ADSR, relative Additive,
  Audio-to-Control conversion or high-quality resampling; FM/PM require Control
  modulators. Example content may need to be simplified until those additions
  are separately designed and implemented.
- H.3d.1 implements Project-owned `Pitch::{Degree(i64), Hertz(FiniteF64)}`
  and `Ratio::{Rational(Rational), Real(FiniteF64)}` Model enums. They reuse
  the existing finite-f64 and normalized Rational types, preserve their
  selected variants, and intentionally permit representable values that later
  semantic validation may reject (including non-positive Hertz and Ratio
  values). Both types are Copy, Eq and Hash through their payloads; Model
  Equality is not numeric equivalence across variants. Ratio's exact mixed
  Rational/f64 comparison belongs to H.3d.2. H.3d proceeds through exact
  comparison (2), Tuning Definition (3), Tempo Map Definition (4), time and
  duration review (5), and integration/completion (6).
- H.3d.2 adds `Ratio::numeric_cmp()` without changing Ratio's Model Equality
  or data representation. Rational/Rational uses `Rational::cmp_checked`,
  Real/Real uses `FiniteF64::numeric_cmp`, and mixed variants compare the
  exact binary64 significand/exponent against the Rational with bounded u128
  integer operations. Sign and zero handling precede magnitude comparison;
  effective bit lengths precede shifts, bounding the largest intermediate to
  117 bits. A fixed 10,000-case fixture generated with Python's standard
  `fractions.Fraction` is checked by a Rust integration test on Native and
  WASI. H.3d.2 does not implement Tuning validation.
- H.3d.3 implements Project-owned `TuningDefinition` and `TuningScale`.
  Shared authored values are separated from the `EqualDivisions` and `Ratios`
  payloads, while JSON remains the existing flat `kind` tagged union. The
  Model retains semantically invalid but structurally representable values,
  preserves metadata, Ratio variants and list order, and does not expand
  divisions or validate scales. Named definitions follow the existing
  `ParameterDefinition` trait convention (`Debug`, `Clone`, `PartialEq`, and
  `Eq`, without `Hash`). The Project definition ID remains the enclosing map
  key; this choice does not establish or constrain a persistent content-hash
  scheme. Runtime Tuning and semantic validation are unchanged.
- H.3d.4 implements Project-owned `TempoMapDefinition` and `TempoChange`
  values. `Rational` is reused for both BPM and beat position; authored change
  order, equal positions, redundant entries, optional metadata, and empty
  changes are preserved. The definition does not include a map ID or sample
  rate, and it is independent of Runtime `TempoMap`. The named definition
  follows `ParameterDefinition` and `TuningDefinition` by deriving
  `Debug`/`Clone`/`PartialEq`/`Eq` without `Hash`; `TempoChange` is a small
  value deriving `Debug`/`Clone`/`Copy`/`PartialEq`/`Eq`/`Hash`. No
  validation, BPM lookup, or time conversion is added.
- H.3d.5 reviews the existing Project `TimePosition` and `TimeRange` without
  changing their representation. Absolute Frame/Seconds/Beat coordinates
  remain separate from relative Rational beats and lengths; Frame Position
  remains distinct from Frame Count. No generic Duration enum or Beat
  Duration/Offset/BPM newtype is added to the Project Model. Runtime validated
  wrappers remain separate. The review documents conversion, rounding,
  overflow and sequence/output-extent boundaries in
  `H3D5_TIME_AND_DURATION_REVIEW.md`.
- H.3d.6 completes the integration review for Project Pitch/Ratio, Tuning,
  Tempo Map, Time Position and Time Range. The project-only integration test
  combines these public types and verifies that cross-variant numeric
  equality remains distinct from Model Equality, and that unresolved or
  semantically invalid authored values remain stored. Layout observations
  are consolidated in `H3D_MODEL_LAYOUT.md`; no Runtime conversion,
  resolution or validation was added. H.3e is the next Project Model domain
  step; H.3d completion does not complete H.3 or M5.1.
- H.3e is divided into six stages: Note Event; Sequence Instance and
  Transforms; Sequence Defaults; Sequence Definition; hierarchy/layout
  review; integration/completion. H.3e.1 implements only the Project-owned
  `NoteEvent` value with public fields in canonical JSON order, directly
  reusing `NoteEventId`, `Rational`, Project `Pitch`, and `FiniteF64`. It
  derives Model `Eq`/`Hash` over all fields; persistent ID identity is not
  Model Equality, and Rust Hash is not a persistent content/render key.
  Representable values such as nonpositive duration/gate or invalid musical
  pitch are retained for later validation. The type is independent of Runtime
  NoteEvent and performs no resolution, arithmetic, or normalization.
- H.3e.2 adds Project-owned `SequenceInstance` with its nine canonical fields
  directly stored, rather than a separate Transform type. Public associated
  constants expose the existing format defaults, and `new(id, sequence)`
  initializes optional metadata as absent and transform fields to those
  constants. Both IDs are caller supplied; the referenced Sequence remains an
  unresolved logical ID. All fields participate in Model Equality and Rust
  Hash, while no semantic validation, transform arithmetic, cycle detection,
  Runtime conversion, or persistent hash behavior is implied. H.3e.3–.6 remain
  separate work.
- H.3e.3 implements Sequence musical-context defaults as a separate
  `SequenceDefaults` type, despite sharing the fields of `ProjectDefaults`;
  the two scopes must not be aliased, converted, merged, or implicitly copied.
  Sequence defaults use public optional typed IDs, derive `Default` to mean
  neither reference is authored, and expose only `is_empty()` for presence.
  The type does not resolve references or choose a musical fallback. Its
  fields retain explicit unresolved references, and the independent Tuning/
  Performance Tempo Map precedence plus top-level-only application remain
  resolution contracts, not implementation in this stage. No Hash or
  persistent content/render key is added. H.3e.4 adds the containing
  definition; H.3e.5 reviews hierarchy/layout; H.3e.6 remains integration work.
- H.3e.4 implements Project-owned `SequenceDefinition` with public fields in
  canonical order: optional metadata, non-optional `SequenceDefaults`,
  required Rational `length`, then independently owned ordered `Vec<NoteEvent>`
  and `Vec<SequenceInstance>`. `SequenceDefinition::new(length)` retains the
  given value and initializes the remaining fields to absent/empty values; no
  `Default` is provided because the format requires an explicit length. The
  definition ID remains the containing Project map key. Derived Model
  Equality includes every field and array order; Clone preserves nested
  persistent IDs. Hash, validation, lookup indexes, reference resolution,
  clipping, and hierarchy expansion are deliberately absent. H.3e.5 reviews
  hierarchy and layout; H.3e.6 remains separate integration work.
- H.3e.5 confirms that Sequence hierarchy is represented by a local
  ID-keyed map of independently owned definitions; instances retain typed
  reference IDs rather than owning target definitions. Semantic cycles and
  dangling references therefore remain finite Model values and do not create
  Rust ownership cycles. Existing structured provenance coordinates (root
  and source Sequence IDs, source Note Event ID, Instance path, and generated
  per-level repeat indices) are sufficient under the specified uniqueness,
  resolution, acyclicity, and resource-limit preconditions. No production Map,
  resolver, provenance type, resource limit, or memory optimization was
  introduced. Native/WASI workload results and limitations are recorded in
  `H3E_MODEL_LAYOUT.md`. H.3e.6 adds a public-API integration test and final
  compatibility review, recorded in `H3E_COMPLETION.md`. H.3e.1–.6 and H.3e
  are complete; resolution, validation, expansion, and Runtime conversion
  remain later work.

### H.3g.1 — Graph Model design and boundary

- The H.3g design record is `H3G_MODEL_DESIGN.md`. H.3g uses the nine stages
  listed there; H.3g.1 and H.3g.2 are complete. H.3g.2 reviewed and confirmed
  direct reuse of the H.3c.5a/b `ParameterDefinition`/`ParameterConstraints`
  types rather than introducing a duplicate Graph Parameter type. Graph Map
  integration belongs to H.3g.7; the Project-wide GraphId Map belongs to H.3i.
- H.3g.3 implements separate public Graph `InputPortDefinition` and
  `OutputPortDefinition` values in the Project Model, reusing `PortType` and
  `SignalBinding`. Input defaults are stored as `Option<SignalBinding>` while
  the existing Project Format restriction (Control plus literal F64 Constant)
  remains unchanged. Output source remains optional under the H.3g.1 contract.
  Constructors retain values without contextual validation or resolution.
- H.3g.4 adds `PrimitiveInputBinding::{Single, Multiple}` for Primitive Node
  Inputs only. Missing Map keys, empty and one-element arrays, order, and
  duplicates remain distinct and non-destructive. For a Catalog-known input,
  a mismatch between its required JSON outer shape (Binding object versus
  Binding array) is Structural; semantic cardinality/arity constraints after
  the required shape is met remain Semantic. This narrows the Catalog's former
  broad “shape constraints” wording without changing operation semantics.
- Existing `PortType`/`AnalysisKind`, Typed IDs, Literal and Binding types are
  reused. The Model remains independent of the Operation Catalog and Runtime.
  Operation shape validation remains a future Reader/Catalog responsibility.
- H.3g.5 implements `PrimitiveNodeDefinition` and
  `GraphInstanceDefinition` as independently owned value structs. `NodeId`
  remains an external Graph `nodes` Map key; kind and Output Interfaces are
  not duplicated. Primitive Parameters/Inputs use Operation-context map keys
  and the existing Static/Primitive Input binding types. Graph Instance
  Argument/Input keys identify child-interface destinations while references
  inside their Bindings remain in parent Graph scope. Editing an Operation or
  Graph reference does not rewrite its existing maps. The exact fields and
  scope matrix are recorded in `H3G_MODEL_DESIGN.md`.
- H.3g.6 is split into separately verified and committed 6a Voice Definition,
  6b Sequence Renderer Definition, and 6c Node Definition/common API stages;
  only 6c completes H.3g.6. H.3g.6a implements an independently owned
  `VoiceDefinition` referencing an ordinary Graph by `GraphId`, selecting a
  required `OutputPortId`, and reusing `StaticBinding`/`SignalBinding` maps.
  Parent Graph, Voice Graph, and Note Context scopes remain distinct. NoteField
  and NoteGate use-site restrictions are unchanged; no resolution, type check,
  or execution is performed. H.3g.6b implements only `per_note` and resolves
  U02: five fixed defaults are non-optional typed literal bindings,
  `sequence` and `output_channels` are optional saveable semantic
  incompleteness, and `tuning`, `tempo_map`, and `tempo_origin` remain
  context-resolved. Future Readers normalize omitted fixed-default fields;
  canonical output always emits their retained Binding. No Reader, Serializer,
  Resolver, or runtime renderer is implemented. H.3g.6c has now integrated the
  exact three Node kinds, common Kind/Metadata methods, and consuming `From`
  conversions; its integration review closes H.3g.6. H.3g.7 implements the
  public six-field
  `GraphDefinition` with four typed local maps, derived `Default`, and no
  stored GraphId or independent connection list. GraphId remains external;
  Project Root ownership remains H.3i. The value retains incomplete and
  cyclic references without resolving or repairing them.
- Graph Output `type` is required; `name`, `description`, and `source` are
  optional. Omitted `source` represents a known unconnected Output and is a
  saveable Semantic Error. A present `null`, malformed/unknown Binding, or
  context-forbidden Binding is Structural Error. An allowed but unresolved or
  wrong-type reference is Semantic Error. Canonical output omits `source` when
  absent. This resolves the previous wording inconsistency without changing
  Project Format version or introducing a general null policy.
- Model retention is not equivalent to Project Representability, Savability,
  or Renderability. G.2's Structural/Semantic boundary and dependency-scoped
  Output rendering remain authoritative. Existing Definitions own their data;
  IDs remain outer Map keys and references remain IDs, not owned targets.
- H.3g.8 alone evaluates Node/Graph boxing from measured layouts. Runtime
  lowering, Graph expansion/resolution, validation and DSP changes are not
  decisions or implementation in H.3g.1. Remaining field-level details are
  listed in `H3G_MODEL_DESIGN.md` for their owning stages.

### H.3g.8 boundary and ownership review

- H.3g.8 has five stages: 8a boundary/ownership review, 8b measurement design
  and harness, 8c Native/WASI comparison, 8d evidence-based layout decision,
  and 8e agreed Production change and remeasurement. H.3g.8a uses a read-only
  investigation step followed by documentation. Its record is
  `H3G_BOUNDARY_REVIEW.md`.
- The current all-inline NodeDefinition is the baseline. Renderer-only Box and
  all-Variant Box are candidates; an additional large-field Box is held until
  evidence supports comparison. Candidate measurements should use equivalent
  logical workloads. No Production ownership change is selected before 8d.
- Preserve Project Model ownership, logical-reference, Clone, Equality,
  Optional, Binding and Project Format contracts BC01–BC20. Runtime/shared
  cache ownership does not set the Project Model ownership policy.
- Keep workspace and Production unsafe prohibitions. H.3g.8b.1 establishes
  `functone-model-layout-measure` as a Workspace member excluded from the
  existing seven `default-members`, depending on `functone-project` only. It
  has separate time and memory binaries. Its common library and time binary
  forbid unsafe code; the memory binary denies unsafe code and forbids unsafe
  operations in unsafe functions. H.3g.8b.2 Step 2 adds a narrowly scoped
  allocator-module exception and System-backed registration only in
  `measure-memory`; Production unsafe policy remains unchanged. Safe Rust
  accounting is implemented in Step 1. Detailed Native/WASI allocation
  verification remains pending, so F-H3G8A-01 remains open.
- Morning Sketch is one static sample. Morning Sketch-like W6 and Multi-Graph
  W7 are optional workload candidates, not usage statistics or selected
  workloads. Candidate D and the final workload matrix remain undecided.
- H.3g.8a, H.3g.8b.1 and H.3g.8b.2 Steps 1–2 are complete. H.3g.8b.2 Step 3,
  H.3g.8b.3–8b.6, 8c–8e, H.3g.8 overall and H.3g.9 remain incomplete. The
  next task was H.3g.8b.2 Step 3, Allocation Verification before E0
  reprioritized the roadmap. That verification is now paused and does not gate
  E-series delivery. The design record is
  `H3G_MODEL_LAYOUT.md`.

## E0 — Early CLI priority and vertical slices

- Prioritize an end-to-end native CLI that produces audible output over
  completing H.3g, H.3, or M5.1 first. E0 is complete; E1–E4 are the active
  roadmap. Existing H/M5 design records and completed work remain in place;
  unfinished items are paused or pulled forward only when an E feature needs
  them.
- Use a subset of the existing Project Format v1 rather than defining an
  Early CLI-only format. Unsupported content in the accepted input must fail
  explicitly instead of being silently ignored.
- The first render command selects Graph ID and Output ID explicitly. The
  first successful vertical slice is a single Sine lowered to the existing
  Runtime and encoded as PCM24 WAV. Native CLI is the E1 target; existing
  portable crate WASI/WASM support remains required.
- E1 may provide a limited Project-root read result and targeted validation
  without completing the general Project Root, Reader, Serializer, Catalog,
  Validator, Target, or Lowering architecture. `functone-project` remains
  independent of Runtime types; CLI-side lowering bridges the two.
- E1's maximum Sine frame count (8,000,000) and E2's aggregate Graph limits
  are temporary CLI resource bounds, not Project Format rules. Revisit them
  based on use and resource-limit design.
- H.3g.8b.2 Step 2 remains intact, but Step 3 Allocation Verification and
  F-H3G8A-01 are paused/Open and do not gate the first WAV. Memory measurement
  and model-layout optimization are deferred unless an E milestone needs them.
  See `EARLY_CLI.md` and `ROADMAP.md`.

## E1 — Minimal Project Sine render

- Reuse Project Format v1 and the existing bounded JSON Parser. The
  `EarlyGraphProject` value is a limited read projection, not a new file
  format or the complete Project root.
- Accept exactly one Graph, one Sine Primitive, and one Audio Output sourced
  from that Node's `audio` port. Require explicit Graph and Output IDs in the
  CLI. Reject unsupported fields/content rather than parsing and discarding
  them.
- Keep Project Model and Runtime independent. `functone-project` exposes only
  the reader facade and existing model values; the native CLI validates and
  lowers the selected Sine to the existing `AudioGraph`/`AudioOp::Sine`.
- Use the existing PCM24 encoder. Do not add another oscillator, WAV
  encoder, full Validator, serializer, Export Target model, or generic
  lowering framework for this slice.
- Bound CLI Sine length to 8,000,000 frames and bound file reading by the
  existing default JSON input limit. These are safe initial implementation
  limits, not changes to Project Format semantics.
- Validate and render fully before opening/truncating the requested WAV path.
  E1 is complete when the fixture produces a deterministic, listenable mono
  PCM24 WAV and representative unsupported/invalid inputs fail explicitly.

## E2 — Multiple Nodes and additive Graph rendering

- Keep the existing bounded Project Format v1 reader and Model types. The
  early executable subset is one Graph with `sine`, `gain`, and
  `mix_matrix` Primitive Nodes, Audio Node Output bindings, and Audio Graph
  Outputs. Unsupported content remains an explicit error.
- Lower every Graph Node, not only Nodes reachable from the selected Output.
  Assign Runtime IDs in sorted Project Node ID order, add all Runtime Nodes,
  then connect inputs. `AudioGraph::connect` remains responsible for Runtime
  port/type and cycle checks; Mix input order follows its Project `Multiple`
  binding, and a source may fan out.
- Gain's omitted `gain` uses the Catalog's fixed linear default `1.0`.
  Sine defaults and numeric constraints remain as in E1. Mix requires a
  literal matrix of finite f64 coefficients checked for Q4.28 representation
  and an ordered `Multiple` Audio input when inputs are present. The Catalog's
  zero-input case remains available with zero-column matrix rows. No
  normalization or channel conversion is introduced.
- Keep the native CLI as the first execution target. Reuse the existing
  `AudioGraph`, `AudioOp::{Sine, Gain, Mix}`, and PCM24 encoder. The Project
  crate stays independent of Runtime types.
- Apply temporary Early CLI limits of 256 Nodes, 8,000,000 frames per Sine,
  16 Mix output channels, 256 Mix bindings, 256 coefficients per matrix row,
  256 Graph connections, and 16,000,000 aggregate rendered channel-frames.
  These are safety bounds
  for this subset, not Project Format rules, and should be revisited when a
  broader workflow requires them.
- Do not implement full Catalog execution, Graph Instances, Sequence render,
  Project Serializer, broad Semantic Validator, allocation verification, or
  layout optimization as part of E2.

## E3a — Minimal Sequence rendering

- Keep the E-series vertical-slice priority and use Project Format v1 rather
  than an Early CLI-only note file. The bounded reader returns a purpose-built
  Sequence projection; `functone-project` remains independent of Runtime
  crates, and the CLI performs the lowering.
- Support one Sequence, fixed Tempo Map, explicit 12-division equal tuning,
  one Sequence Renderer Graph, and one separate Sine Voice Graph. Notes may
  use scale-degree or direct-Hz Pitch with rational beat start, duration, and
  gate and finite amplitude. Unsupported definitions and bindings are
  rejected explicitly.
- Reuse `functone-seq` for tuning, tempo-to-frame conversion, planning, and
  positioned voice rendering; reuse `functone-dsp` Sine/AudioGraph and the
  existing PCM24 encoder. Do not add a parallel sequencer, oscillator, or WAV
  implementation.
- The initial C-major scale and four-bar “Ode to Joy” excerpt use A4=440 Hz,
  120 BPM, 48 kHz, and a Sine Voice. The excerpt is transposed from the
  public-domain Beethoven melody. There is no implicit envelope or fade.
- Apply temporary early-render limits of 1,024 Notes, 8,000,000 output
  frames, 16,000,000 cumulative Voice frames, and 64 simultaneous Notes.
  These are CLI safety bounds, not Project Format constraints.
- E3a is complete when Project musical pitch/time produces the expected
  deterministic native PCM24 output. Polyphony, envelope behavior, arbitrary
  Voice Graphs, and Sequence composition remain provisional follow-up work.
  E3b–E3d can be combined or reordered based on actual workflows.
- H.3g.8b.2 Step 3 Allocation Verification is not advanced by E3a and
  F-H3G8A-01 remains Open.

## E3b — Early CLI polyphony and explicit Sine envelope

- Reuse `NoteSequence::render_with` for independently positioned voices and
  its existing Q4.28 Mix behavior. Do not normalize, limit, compress, or add
  an implicit fade. Notes without an explicit envelope preserve the E3a
  waveform.
- In the narrow Early CLI Sine Voice only, an explicit envelope is selected
  by the paired Project v1 Voice arguments `envelope_attack_frames` and
  `envelope_release_frames`, each a literal decimal string with a matching
  `frame_count` Voice Parameter. This is a CLI subset convention over
  existing Arguments/Parameters, not a new Project Format field or a general
  Voice/Note envelope contract. Both values must be positive, and Attack may
  not exceed the rendered Note Gate.
- Apply the existing DSP `Envelope` and `control_gain` per Sine Voice. Its
  curve is zero at local frame zero, rises linearly to unity over Attack,
  remains at unity through Gate end, then falls linearly to a zero-valued
  endpoint over Release. Render one additional endpoint frame; existing
  Sequence Runtime placement and Mix retain tails and extend output to the
  furthest voice endpoint or logical Sequence extent.
- Include Release and its endpoint in per-voice frame caps, aggregate voice
  frame budget, rendered overlap count, and final output cap. The existing
  1,024 Note, 8,000,000 output-frame, 16,000,000 cumulative voice-frame, and
  64 simultaneous rendered-voice bounds remain temporary Early CLI safety
  limits, not Project Format rules.
- E3b verifies overlapping Notes, rests, authored amplitude, Attack/Release
  waveform behavior, tail extent, same-environment byte repeatability, and
  failure output preservation. The fixture's “Twinkle, Twinkle, Little Star”
  melody is public domain; the C/F/G accompaniment is original to the example.
  General Control Graphs, complete ADSR, arbitrary Voice Graphs, and
  Sequence composition remain follow-up work. H.3g.8b.2 Step 3 and
  F-H3G8A-01 remain paused/Open.

## E3c — Voice Graph integration

- A Sequence Renderer evaluates the selected Project v1 Voice Graph for each
  planned Note. The strict Early CLI subset supports mono `sine`, `gain`, and
  one-row `mix_matrix` Primitive Nodes, Audio Node Output bindings, fan-out,
  ordered Multiple inputs, `f64`/`frame_count` Graph Parameters, and literal
  or NoteField Voice Arguments. Graph Inputs, Graph Instances, Control
  bindings, arbitrary Operations, multichannel Voice output, and Parameter
  defaults/constraints remain explicitly unsupported.
- The CLI resolves per-Note Voice Arguments, then reuses the DSP `AudioGraph`
  and its existing operations. Project Node IDs are lowered in sorted order;
  Runtime connection checks validate references, types, and cycles. The
  Project crate remains independent of Runtime crates.
- E3b's paired `envelope_attack_frames`/`envelope_release_frames` arguments
  remain a temporary CLI subset mechanism. Existing DSP `Envelope` and
  `control_gain` wrap the resulting Voice Graph, and Gate-following Sines
  receive the existing Release tail plus zero endpoint. Envelope-free E1/E3a
  projects retain their prior output. This does not define general Project
  Control or Envelope semantics.
- Project v1 and the current Operation Catalog have no expression to multiply
  a Note's frequency by a Ratio. E3c therefore demonstrates multi-Node
  layering with a pitch-following Sine and a fixed-frequency layer through
  Gain/Mix; a transposing harmonic series is deferred instead of introducing
  an E3-only expression language.
- The additive Voice fixture checks C4/E4/G4/C5 frequency components, the
  fixed layer, Node JSON-order invariance, repeatability, and cycle rejection.
  The Bach Prelude BWV 846 fixture transcribes four opening upper-staff bars
  from the Mutopia Public Domain score, with original 120 BPM, layered-Sine
  timbre, amplitudes, and envelope settings.
- E3c retains the Early CLI 1,024 Note, 8,000,000 output-frame, 16,000,000
  cumulative Voice-Graph node-frame, 64 simultaneous Note, 256 Voice-Node,
  and 256 connection safety limits. These do not constrain Project Format.
  E3d Sequence Composition is complete; DSP Suite Integration remains planned
  before E4. H.3g.8b.2 Step 3 and F-H3G8A-01 remain paused/Open.

## E3d — Sequence composition

- The Early CLI projection accepts multiple Sequences and multiple
  `sequence_renderer` Nodes in one selected Graph. Each Renderer selects its
  own Sequence and Voice Graph; Voice Graph definitions can be shared. The
  CLI uses existing `NoteSequence::render_with`, the E3c Voice lowerer, and
  `AudioGraph` for top-level Gain/Mix rather than adding a Sequence Engine or
  mixer.
- Sequence Instances support checked rational start/time-scale expansion,
  degree transpose, finite amplitude scaling, and finite repeats. The CLI
  rejects missing references, recursion cycles, expansion depth over 32,
  and more than 1,024 expanded Notes. It preserves definition-note then
  instance order and repeat order. Instance expansion does not imply general
  Project Resolver support.
- Mono Renderer outputs can be mixed to Mono or Stereo by the existing
  `mix_matrix` operation. The authored Mix input order determines coefficient
  columns. Different part lengths and Release tails retain the union of their
  positioned frame ranges; no duration stretch, repeat-to-fit, crop, or
  normalization is applied.
- The top-level composition subset supports only the existing `gain` and
  `mix_matrix` Primitive operations in addition to Sequence Renderer Nodes.
  It shares one 12-TET tuning and one fixed Tempo Map project-wide. Graph
  Instances, graph Inputs, contextual defaults, and arbitrary Target behavior
  remain unsupported.
- Early CLI project rendering retains the 1,024 expanded-Note, 8,000,000
  output-frame, 16,000,000 cumulative Voice-Graph node-frame, Sequence
  Renderer frame, and composed intermediate channel-frame, 64 simultaneous
  Note, 256 Graph Node/connection, 1,024 aggregate Voice Graph Node, 256
  Sequence Definition, 257 Graph Definition, and 32-level Instance-depth
  bounds. These are implementation safety limits, not Project Format
  constraints.
- `multi_part_project.json` demonstrates shared and distinct Voice Graphs,
  repeated Sequence Instance use, unequal part lengths and Stereo Mix.
  `bach_invention_772_project.json` demonstrates a simplified four-bar,
  two-part public-domain BWV 772 excerpt with original tempo/timbre/envelope
  choices. Existing E1–E3c fixtures remain supported.
- E3d is complete. DSP Suite Integration is planned after E3d and before E4;
  no branch integration is performed by this decision. H.3g.8b.2 Step 3
  remains paused and F-H3G8A-01 remains Open.

## D1–D2 — DSP Suite Runtime and Project integration

- The approved `feat/dsp-suite-on-main` history is integrated by a normal
  merge into `integration/dsp-suite`; preserve all 70 source-branch commits,
  the main default-members policy, the measurement tool workspace member, and
  the added `functone-analysis` member.
- D1 Runtime integration and D2 Project/CLI integration form one vertical
  slice. The first Project-facing DSP Suite Operation is `harmonic_stack`.
  Its direct Graph and Voice Graph paths use the ordinary `AudioOp` and
  `AudioGraph` lowering; the Sequence Renderer itself remains instrument
  agnostic.
- The Early CLI HarmonicStack contract requires seven parameters:
  `frequency_hz` (`f64`), `partials` (`u32`, literal 1–64), `rolloff`
  (`f64`), `decay_rate_per_second` (`f64`), `amplitude` (`f64`, checked
  Q4.28), `phase_cycles` (`f64`), and `frames` (`frame_count`). Sample rate
  is injected from Project settings. Only frequency, amplitude, and frames
  accept the limited Voice Graph bindings. The early work bound is 32,000,000
  partial-frames per rendered Project, in addition to the existing frame and
  Graph limits.
- Runtime's broader DSP Suite Operation set is not implicitly Project/CLI
  supported. KarplusStrong, the remaining DSP Operations, preset/GM selection,
  and effects remain deferred until their Project contracts and access path
  are added. Existing typed preset APIs and GM-name synthesis helpers remain
  available to Rust callers; GM names do not assert standard sound-set audio
  compatibility. D3 owns stable preset selection and listing.
- Runtime floating-point harmonic summation remains classified Pure, then
  quantizes each output sample through the existing Q4.28 boundary. The
  Project adapter validates finite/range/representability conditions and
  does not weaken Exact/Pure/Impure, Render Key, or cache behavior.
- D1–D2 completion does not advance H.3g.8b.2 Step 3; F-H3G8A-01 remains
  Open. D3 — Parameter Collection and Preset Integration — precedes E4.

## D3 — Parameter Collection and Preset Integration

- Keep preset storage in the existing typed DSP Rust catalogs. Use stable
  operation IDs plus typed preset IDs rather than registering each GM sound
  as a separate Project Operation: `gm_instrument`, `gm_percussion`,
  `source_preset`, and `effect_preset`.
- GM Program IDs are one-based 1–128; percussion uses note numbers 35–81.
  Human catalog IDs are `gm:NNN`, `drum:NNN`, `source:<typed-name>`, and
  `effect:<typed-name>`. These names identify Functone's synth definitions,
  not standard Sound Set compatibility.
- GM uses normalized velocity [0,1]. In the limited Voice path, omitted
  velocity maps to Note amplitude; invalid values are rejected. Source preset
  internal amplitudes and fixed seeds remain in the typed preset, without an
  implicit extra gain. Preset internal values are not independently
  overrideable in this Project subset.
- The CLI catalog derives from the existing typed arrays and reports the
  128 GM, 47 percussion, 13 source and 10 effect entries. It is a read-only
  catalog, not a general preset management or preview framework.
- Same source revision and environment are the reproducibility boundary for
  preset output. Existing Runtime operation/content Render Key identity is
  retained; cross-revision implementation compatibility/cache reuse is not
  promised. A future explicit preset version field requires a concrete
  project interchange need.
- D3 is complete after common Project lowering, Nix CLI catalog access, and
  generated GM/source/effect Project smoke coverage. `presets preview`, free
  per-preset overrides, and the remaining individual DSP Operations are
  deferred. H.3g.8b.2 Step 3 and F-H3G8A-01 remain paused/Open; D3 does not
  advance them.

## MP2c — basic Project oscillators
- Keep `sine` stable and add one bounded Project `oscillator` ID with a
  required `waveform` enum (`triangle`, `square`, `sawtooth`, `pulse`). This
  reuses the existing NoteField and Voice lowering path without introducing
  per-waveform Operation IDs or a new synthesis subsystem.
- Use an integer wrapping `u64` phase accumulator and integer Q4.28 waveform
  values. Convert finite frequency to Q32.32 Hz using ties-to-even, then
  compute the per-frame phase increment with integer ties-to-even division.
  Initial phase uses Q0.64; pulse duty uses a strict interior Q0.32 threshold.
  Since the conversion begins with `f64`, classify the operation Pure rather
  than claiming Exact. Do not add a new band-limited algorithm; document that
  the discontinuous waves can alias.
- Reuse the existing SplitMix64 `noise` operation with its explicit seed and
  Exact classification. Preflight constructs validated operation metadata
  and dimensions only; sample generation remains in Runtime render.
- The operation is mono and starts at frame zero. No Project Format version,
  generic registry, or preset behavior changes are part of MP2c.

## AI4b.3 — Loudness and True Peak analysis

- Keep Loudness and True Peak in the optional `functone-analysis` `loudness`
  feature, implemented through the pinned safe-Rust `ebur128` API. The CLI and
  WASI smoke target enable this feature without enabling Matching Pursuit.
- Analyze the selected PCM16/PCM24 range as a fresh measurement: K-weighting
  and interpolation state start at the range boundary, and samples outside
  the selection are not read. Loudness is restricted to mono/stereo and the
  implemented rates 44.1, 48, 88.2 and 96 kHz; True Peak can inspect up to 64
  channels at those rates. No channel-layout inference or implicit resampling
  is performed.
- Use BS.1770-style integrated gating and EBU momentary/short-term windows via
  `ebur128`; publish only values and gate details the API exposes. In
  particular, the independent absolute-gate pass count is null because the
  dependency does not expose it. This implementation has synthetic and
  integration coverage but is not a claim of full BS.1770/EBU conformance or
  certification.
- Use the dependency's implementation-defined 48-tap polyphase True Peak
  estimator and report its 4x (<96 kHz) or 2x (88.2/96 kHz) oversampling,
  f32 coefficient/arithmetic and boundary caveats. This is an estimate, not a
  guaranteed continuous-time maximum. Preserve exact decoded sample peak as a
  lower bound and do not invent peak positions.
- Opt-in report sections preserve Analysis Report v1 when the new flags are
  absent. Resource work is bounded before analysis; requests are rejected
  rather than silently changing rates, channels, or temporal output density.

## AI4c.1 — observe one existing DAG Audio Output

- Add one Node/Port selection to the native render CLI, using Project Graph,
  Node, and Output Port IDs. Resolve those IDs through the bounded Project
  reader/lowering path and use the existing Runtime graph root evaluation.
  Do not add a durable Project Output, fixed Track model, Solo mode, or Runtime
  numeric ID to the public interface.
- Keep upstream Audio, Control, Sidechain, and shared-node dependencies in
  the selected root's evaluation. The selected output is the signal of that
  node in the existing DAG, not an isolated source or an estimate of mix
  contribution. Downstream nodes are not evaluated into the selected signal.
- Retain the selected node's native sample rate, channels, frame extent and
  supported frame-zero origin. Use the existing PCM16/PCM24 encoder. Report
  internal Q4.28 peak and pre-clamp PCM-rail excess count separately from
  encoded-WAV statistics.
- Keep the current composition Preflight's full resource accounting, even
  though source preparation may materialize configured renderers not needed
  by a particular root. Do not under-report work or bypass Resource Profile
  guards to obtain a partial signal.
- Exact Range is a full Node render followed by a checked half-open crop.
  Preview is rejected for Node Output until its effect-history and time-origin
  semantics can be guaranteed. Multi-output work sharing and Stem
  reconstruction semantics remain AI4c.2 decisions.

## AI4c.2 — bounded multi-output Node Tap render

- Use a strict CLI-only Stem Request v1 with one Graph and an ordered list of
  `{id,node_id,port_id}` selections. Keep Project Format unchanged and expose
  the Request Schema independently through `functone schema stem-request`.
- Evaluate all selected top-level Audio roots in one prepared Project and one
  lowered graph. Reuse the Runtime `MemoryRenderCache` across roots; retain the
  existing full Composition preflight and source preparation semantics.
- Treat every result as a `node_tap`, not Solo Render or Mix Contribution. Do
  not infer role from the Stem ID and do not promise additive reconstruction.
- Derive filenames as `<id>.wav` after strict portable-name validation. Allow
  only a new destination directory. Stage WAVs and the Manifest, then publish
  hard links and publish `manifest.json` last. This is a completion marker and
  ordinary-failure cleanup policy, not crash-atomic directory publication or
  a durable transaction.
- Keep output PCM16/PCM24 conversion, internal Q4.28 measurements, exact
  half-open range semantics, and Resource Profile accounting aligned with
  AI4c.1. Count repeated requests as repeated output artifacts even when the
  Runtime shares their evaluation.

## AI4c.3 — analyze Stem artifacts and internal taps

- Keep Render Manifest v1 immutable. A new bounded parser accepts its known
  generated fields, rejects duplicate keys and unknown fields, and verifies
  selected WAV size, SHA-256, encoding, rate, channel count, and frame count
  before analyzing the same in-memory bytes.
- Reuse the existing WAV analyzer and its report fields in-process. Internal
  analysis reads the selected Runtime Q4.28 buffer directly for time-domain
  and spectral measurements; it does not encode, clamp, normalize, or re-render
  the signal. PCM-dependent full-scale count is null/not applicable. Internal
  Loudness and True Peak are rejected until their meter input-range contract
  is established.
- Use `pcm_wav` and `internal_q4_28` as report domains. In `both`, create two
  independent reports per Stem. Source project hashes copied from a Render
  Manifest are recorded provenance, not validation of the Project or external
  assets.
- Write detail reports and a separate Analysis Manifest into a new output
  directory; the Analysis Manifest is published last as completion marker.
  This protects existing destinations and ordinary failures, but does not
  claim crash-atomic durability or protection against concurrent replacement
  of source files between filesystem checks and reads.
- Keep WAV-local analysis positions and add explicit Node-local frame mapping
  from the Render Manifest range. Effects and tails do not establish causal
  Note timing. Stem measurements describe Node Taps, not Mix Contribution.

## AI4d — analysis-guided editing remains an explicit authoring decision

- Compose existing inspection, timeline, reference, render, analysis, and
  semantic edit commands. Do not add a Production rule engine that judges
  musical quality or automatically chooses Gain, EQ, compression, or
  normalization from measurements.
- Require the authoring actor to state objective and hypothesis, compare
  matching signal domains and analysis settings, inspect shared Definitions,
  and record a decision (`accept`, `reject`, `inconclusive`, or
  `no_edit_required`). A measurement is evidence about a signal, not proof of
  a musical cause or quality.
- Keep edits reproducible and non-destructive: use Project SHA-256
  preconditions, dry-run, a new Project path, validation, then repeat the same
  render/analysis settings. Use managed JSON edits only for uncovered
  parameters whose source paths and before/after values are auditable.
- Do not infer additive contribution from arbitrary Node Tap spectra or
  loudness. Keep WAV-local and Node-local frames separate and map only with
  Stem Manifest provenance. Preview coordinates are not automatically mapped.
- AI4d added an integration test and guidance/records only; no new DSP or
  Production comparison interface. AI4 is complete for this bounded workflow;
  AI5 and AI6 remain planned, and M5.1 remains deferred.

## AI5a — performance baseline, without cache policy decisions

AI5a records native Release CLI wall time, process CPU and per-child Peak RSS
for W01–W16. The harness uses separate processes and normal OS page-cache
behavior. It adds no Production instrumentation or optimization. Five
independent Frequency of Blue Node Tap renders took a measured 5.63 s sum;
one multi-output call took 1.75 s and reported one lowering, seven cache hits
and five misses. These values describe that fixture and environment only.
Exact Range still full-renders then crops. No persistent Cache identity,
invalidation, format, backend or eviction decision is made; `RenderKey` is
process-local and not a durable artifact contract. AI5b–AI5f remain provisional
roadmap slices whose order can change based on further profiling. See
[`AI5A_COMPLETION.md`](AI5A_COMPLETION.md) and the machine-readable
[`results.json`](../benchmarks/ai5a/results.json).

## AI5d / AI5e — persistent render cache deferred; bounded WAV range decode

- AI5c evidence formally defers AI5d Persistent Render Cache. It is not
  implemented, is not Complete, and is not an unconditional requirement for
  AI5. Reconsider it only when a measured workflow demonstrates enough
  repeated cross-process work to justify durable identity, invalidation,
  compatibility, corruption handling, storage and maintenance costs.
- AI5e implements only bounded PCM decode for existing WAV analysis. With no
  `--range`, `analysis_channel_frames` continues to count the full WAV. With a
  Range, it counts selected frames times channels; only those PCM samples are
  converted into Q4.28. Whole-file byte limits, RIFF structure/format checks,
  total-frame metadata and full-file SHA-256 are unchanged.
- Range reports use the original WAV-local absolute frame coordinates. The
  analysis algorithms still reset their selected-range state as before; no
  samples outside the range are consulted. Stem Manifest verification still
  hashes and validates each complete WAV before analysis.
- This does not implement partial file I/O, streaming decode/analysis,
  incremental Render, Stateful DSP checkpoints, or persistent Sequence
  caching. The previous incremental-render candidate remains future work.

## AI5f — iterative workflow completion within the Early CLI

AI5f verifies repeatable command workflows for iterative Gain, Note, GM
percussion, shared-Sequence, multi-Stem, long-WAV Range, Full/Exact/Preview,
and Resource-error recovery. It adds only a Native Release verification
harness and documentation; it adds no Production feature. AI5 is Complete for
the bounded Early CLI workflow. AI5d Persistent Render Cache remains Deferred
and is not required for AI5 completion. Independent-AI trials, listening
evaluation, streaming analysis, partial file I/O, and cross-process Cache are
not implemented and remain possible AI6/future work.

## AI6b.3c — Resource architecture direction

- Keep `standard` and `large` limits unchanged; do not raise `large` based on
  a fail-fast value or a single host's Peak RSS.
- If longer Native authoring is justified, prefer a new explicitly selected,
  finite Native-oriented profile. Do not set its limits or host requirement
  until representative full plans and constrained-host working-set evidence
  exist. If calibration is inconclusive, retain the existing profiles.
- In AI6b.4, test last-consumer Runtime DAG output release first, then measure
  Graph Mix input deep-copy reduction separately. Require repeated byte-identical
  outputs, unchanged Resource decisions, and isolated wall/Peak RSS evidence.
- Do not add a live-audio Resource estimate until it includes DSP scratch,
  Cache/root Arc retention, encoding/output overlap and safety headroom, and
  has been compared against representative process Peak RSS.
- Defer Freeze/disk intermediates. Their dependency identity, invalidation,
  stateful Effect history, shared DAG/sidechain semantics and Q4.28-versus-PCM
  format boundary are not specified by this decision. AI5d Persistent Render
  Cache remains Deferred; M5.1 Allocation Verification remains deferred.
- The measurements and staged implementation/acceptance sequence are in
  [`AI6B3C_RESOURCE_ARCHITECTURE_DECISION.md`](AI6B3C_RESOURCE_ARCHITECTURE_DECISION.md).

## AI6b.4a — Runtime DAG last-consumer output release

- Adopt releasing only the evaluator's local node-output bundle after all
  reachable Input edges from that node have completed successfully. Keep the
  requested root until it is returned. Cache-held `Arc` owners continue to
  retain their bundles under the existing render-local Cache lifetime.
- The Native Release comparison showed a repeatable RSS reduction for T03
  Final with byte-identical output and no measured timing regression. The
  reduction was absent for six-root cached T03 and the 192-second Jazz fixture;
  multi-root Cache retention is therefore a known limitation, and this result
  is not a general peak-live-memory model.
- Keep Mix deep-copy reduction as a separate unapproved experiment. Do not
  change Resource limits, Preflight accounting, Cache policy, or the current
  `standard` / `large` profiles based on this result.
- Detailed implementation, samples and verification:
  [`AI6B4A_COMPLETION.md`](AI6B4A_COMPLETION.md).

## AI6b.4b — Borrow Runtime Graph Mix inputs

- Adopt borrowing immutable positioned Audio inputs in Runtime Graph Mix and
  route them through the existing `mix_in_range_refs` sample-accumulation
  implementation. Keep the borrow local to Mix evaluation so it does not
  prolong the input lifetime beyond the Consumer operation.
- Baseline and candidate Release measurements had byte-identical WAV/Stem
  output and unchanged Resource plans. Four-branch Mix, T03 Final and 192 s
  Jazz showed separated Peak RSS ranges and no timing regression. Six-root
  T03 retained most Graph output through the render-local Cache and showed
  only a small RSS change. This is a targeted copy reduction, not a live-set
  estimator.
- Preserve input order, repeated edges, positioned union range, Q4.28/i128
  accumulation and the existing Mix error mapping. Mix Matrix conversion,
  Resource limits, Render Keys and Cache lifetime are unchanged.
- Keep Native authoring Profiles, simultaneous-live-audio limits, Freeze,
  Persistent Cache and any other Mix-copy path as separate decisions.
- Detailed code, tests and raw measurements:
  [`AI6B4B_COMPLETION.md`](AI6B4B_COMPLETION.md).

## AI6b.4c — Explicit Native authoring budget

- Adopt the opt-in Native-only `native_authoring` Resource Profile after
  calibration against complete plans and Release renders. It inherits all
  `large` limits except `intermediate_channel_frames`, which is 512,000,000.
  Keep `standard` as the default and preserve the existing `standard` and
  `large` limits and behavior.
- Keep independent protections for note expansion, output, renderer and Voice
  Graph cumulative work, harmonic work, polyphony, input/Assets, Stems and
  Analysis. The Native Profile is not an override or bypass for those caps.
- Calibration admitted a T03-derived 3-repeat project whose actual output was
  about 195 seconds, and a 320-second repetitive Jazz project. The T03 5-repeat
  case still exceeds the unchanged cumulative Voice Graph limit; multi-root
  Stems still encounter their separate root/output caps. Do not promise that
  all projects up to a time length are accepted.
- Measurements are from one high-memory NixOS host without a cgroup cap. They
  support these measured cases, not a general minimum RAM requirement. Keep
  simultaneous-live-audio limits, Freeze, and Persistent Cache out of this
  decision. AI5d remains Deferred; M5.1 remains deferred.
- See [`AI6B4C_NATIVE_AUTHORING_PROFILE.md`](AI6B4C_NATIVE_AUTHORING_PROFILE.md)
  and [`benchmarks/ai6b4c/README.md`](../benchmarks/ai6b4c/README.md) for limits,
  raw measurements and reproduction.
