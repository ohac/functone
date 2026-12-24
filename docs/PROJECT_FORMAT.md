# Project Format — M5.1

This document records the current Project Data Model and JSON format decisions.
It is extended as individual model areas are designed. It is not a JSON Schema
and does not define the internal structures of graph, sequence, tuning, tempo,
asset, or render-target definitions unless explicitly stated below or in a
linked component specification.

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

Required positive u32 JSON integer token. The initial supported value is `1`;
it is first in canonical output. Zero, a negative value, decimal or exponent
notation, a string, an omitted value, or an unsupported version is not treated
as version 1. Project Format Version
is independent from Functone Release, DSP Module ID/Version, Runtime Identity,
Render Key, Cache Format, Artifact Format and Git versions. The compatibility,
unknown-structure and Migration policies are specified in
[Project Format versioning](#project-format-versioning-compatibility-and-migration).
The exact Rust integer type and strict numeric-token parsing are implementation
requirements for H. H.3b exposes the fixed model constant
`model::PROJECT_FORMAT_VERSION: u32 = 1`; it does not read versions, check
support, or implement Migration.

### `metadata`

Optional object containing only optional string fields `name` and
`description` in the initial format. It describes the Project and has no
rendering or Render Key effect. An empty metadata object is omitted on save.
There are no initial dedicated author, license, tag, or history fields.
Timestamps and saver identity are not generated, and no `project_id`/UUID is
introduced. Repository-level README and LICENSE files may carry project
documentation and license information. H.3b models this as an always-present
`ProjectMetadata { name: Option<String>, description: Option<String> }`,
where absent metadata and an empty object normalize to the same default value;
`Some("")` remains distinct from an unspecified field.

### `settings`

Required object with required `sample_rate` as a u32 JSON integer token. There
is no implicit sample-rate default; all audio in a Project shares the
configured rate. The structural value `0` is representable and savable, but is
semantically invalid for Runtime `SampleRate` construction and prevents
rendering that depends on the Project rate. There is no project-wide channel
count or fixed music/render duration. Output range and length belong to the
relevant processing and Target semantics.
H.3b stores this as `ProjectSettings { sample_rate: u32 }`, without Runtime
`SampleRate` validation. Thus zero remains representable for later semantic
validation; the Rust model adds no implicit rate or other settings.

### `defaults`

Optional object with optional `tuning` and `tempo_map` fields. Each value is a
logical ID reference to the corresponding definition kind. A missing or
wrong-kind target is a semantic error that remains representable and savable;
rendering that depends on it fails. Defaults are overridable references,
unlike execution settings. Projects not requiring music time or tuning need
not specify them; missing required values are errors, with no implicit 12-TET
or 120 BPM fallback. An empty defaults object is omitted. Unspecified and
explicitly specified values remain distinct. Resolution precedence beyond
the established Project default / Definition / use-site candidates is future
work.

H.3b models defaults as always-present `ProjectDefaults` containing optional
typed `TuningId` and `TempoMapId` references. An omitted defaults object and an
empty object normalize to both references being `None`; specified but
unresolved IDs remain representable. No default resolution or musical fallback
is performed by the type.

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
`main`, or Entry Point. A Target instantiates a graph with
arguments and select a public output, including Audio, Control, or Analysis
outputs. Each Target defines one independent top-level Graph Instance;
multiple outputs of that Target share it. Separate Targets remain separate
logical instances. Target arguments, input bindings, named outputs and their
optional artifact exports are specified in the Render Target section below.

Project metadata and metadata embedded into an exported audio file are
different. A Project may describe multiple works, source assets, or a library;
its `name` is not automatically an output title. WAV Export may carry
Title, Artist, Album, Copyright, Comment, and Genre metadata. Such metadata
must not change DSP Render Keys or AudioHash. Rendering PCM is separate from
file encoding and metadata chunk writing. RIFF INFO writing and interoperable
text encoding require implementation work; BWF and other container metadata
remain future work.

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

JSON Schema is a generated, external-facing structural description, not an
independent Project Format authority. When implemented, the Rust Project Data
Model and Rust Operation Catalog are the sources of truth. The schema,
external Catalog, and operation documentation should be generated from those
sources or checked against them; independently hand-maintaining parallel
definitions is avoided. Design documents remain the human-readable contract.

The initial schema uses JSON Schema Draft 2020-12 and is planned at
`schemas/project-v1.schema.json`. It is one self-contained JSON file with
shared types in `$defs` and internal `$ref` references. Its root schema
accepts Project Format version 1 (`format_version: 1`). Validation must not
need to retrieve definitions over the network. The standard `$schema` URI in
the schema file identifies the JSON Schema dialect; it does not require
runtime network access. No custom dialect, vocabulary, or keyword is
introduced. Artifact schemas (Control JSON, Analysis JSON and Render Report)
are separate future schemas.

Project JSON itself does not contain a `$schema` field. Functone selects its
Data Model from `format_version`; it does not fetch a schema from a URL in the
Project. Editors can associate a checked-in schema through their own settings,
without adding editor configuration to the Project model.

### Validation stages and authority

Validation responsibilities are conceptually divided into these stages; an
implementation need not run them as six separate passes:

1. **JSON Parsing:** JSON syntax, duplicate object keys, UTF-8, numeric token
   handling and `format_version` selection.
2. **Structural Validation:** field shapes, required structural fields,
   unknown fields, tagged variants, ID syntax, Binding structure, and
   Operation-specific structure.
3. **Semantic Validation:** typed reference resolution, namespaces,
   Parameter/Port compatibility, dependency and cycle checks, contextual
   Binding rules, numeric meaning and cross-field constraints.
4. **Target Resolution:** selection of Target/Outputs, Graph Instance
   construction, default resolution, Tuning/Tempo Map resolution, dependency
   discovery and required-binding checks.
5. **Runtime Validation:** Asset resolution and hash verification, decoding,
   time conversion, Sequence expansion, checked Runtime conversions,
   signal-dependent DSP constraints and resource ceilings.
6. **Artifact Validation:** Export compatibility and range, PCM conversion,
   clipping policy, metadata, destination collision/protection, encoding and
   publication.

JSON Schema is primarily responsible for structural validation. Rust parsing,
the Data Model and Rust Validator remain Functone's normal and authoritative
validation path; a general JSON Schema Validator is not a Runtime dependency.
The intended flow is JSON → Rust Data Model → semantic validation → Target
resolution. Schema validation remains useful to external editors and
generators, development tooling and consistency tests. Schema conformance
does not imply renderability.

| Check | JSON Schema | Rust / host |
| --- | --- | --- |
| JSON syntax, duplicate keys, UTF-8 and strict numeric-token parsing | — | Yes |
| Required structural fields, unknown fields, basic types and `kind` | Yes | Yes |
| ID grammar and 32-bit integer value bounds | Yes | Yes; integer-token lexemes |
| i64/u64 decimal-string syntax | Yes | Yes |
| Exact i64/u64 bounds and integer conversion | — | Yes |
| Rational string grammar | Yes | Yes |
| Rational bounds, normalization and arithmetic | — | Yes |
| Enum choices and tagged-union shapes | Yes | Yes |
| Operation-specific structure and structural constraints | Yes | Yes |
| Conditional Ports/Parameters and contextual Binding rules | Where expressible | Yes |
| Reference existence, type compatibility and cycles | — | Yes |
| Defaults and effective values | — | Yes |
| Asset existence, path containment, File Hash and decoding | — | Host / Runtime |
| Signal-dependent DSP validity and resource limits | Partial | Runtime |
| Canonical serialization and idempotence | — | Serializer |
| Safe artifact publication | — | Host |

Do not force complex semantic constraints into Schema. A Project accepted by
Schema may still fail semantic, target, runtime or artifact validation.

### Schema vocabulary and numeric forms

Schema definitions use standard Draft 2020-12 constructs as appropriate,
including `$defs`, `$ref`, `oneOf`, `const`, `enum`, `if`/`then`/`else`,
`propertyNames`, `additionalProperties`, `unevaluatedProperties`, `description`,
`default`, numeric/item bounds and `pattern`. Unknown fields are rejected
where the corresponding Data Model object is closed. Bounds that describe
representation (such as integer type/range) may be enforced structurally;
semantic operation/value constraints must not make an otherwise representable
Project unsavable. For example, do not require nonempty Curve points or Tuning
ratio arrays in the saving Schema: emptiness is semantically invalid but the
known array remains representable. Conditional schemas describe known tagged
variants without changing the Project Data Model or rejecting retained
semantic errors.

The common logical-ID definition follows the established ASCII grammar
`^[a-z][a-z0-9_-]*$`. During Schema generation, verify that regex anchoring,
trailing-newline handling and whole-string matching agree with the Rust ID
validator. The same character grammar does not make IDs from different
namespaces interchangeable; reference existence and kind checking remain Rust
semantic responsibilities. An unresolved or wrong-kind reference does not
make an otherwise structurally readable Project unsavable.

H.3a exposes validated namespace-specific newtypes from
`functone_project::model`: `TuningId`, `TempoMapId`, `SequenceId`, `AssetId`,
`GraphId`, `TargetId`, `NodeId`, `ParameterId`, `InputPortId`, `OutputPortId`,
`NoteEventId`, `SequenceInstanceId`, `TargetOutputId` and `OperationId`. They
wrap the shared `LogicalId` grammar and prevent cross-kind substitution, but
do not prove a definition exists or that an Operation is in the Catalog.
The ID grammar and Project JSON encodings are unchanged. H.3b implements root
support types, H.3c.1 implements Parameter/Builtin Type vocabulary, and
H.3c.2a and H.3c.2b implement Time Position/simple Builtin values and Control
Definition data. H.3c.2c implements `TypedLiteral`, `BuiltinValue`, and
structural `matches_type()` checks. H.3c.2d adds `LiteralValue::Typed` and
`LiteralValue::Raw`, preserving their distinct Model Equality. Reader,
validation and canonical serialization remain later work.
H.3c.3 implements Project-owned `PortType` and `AnalysisKind` values for the
three signal families and nine Analysis subtypes. It adds no independent
`SignalType` wrapper and does not reuse Runtime types; exact `Eq` is the Port
compatibility rule. Conditional Port resolution and operation-specific
subsets remain Catalog responsibilities.

i64/u64 values stay decimal strings. Their accepted forms are canonical ASCII
decimal syntax: i64 matches `^(0|-[1-9][0-9]*|[1-9][0-9]*)$`; u64 matches
`^(0|[1-9][0-9]*)$`. Thus leading zeroes,
`+`, `-0`, whitespace, decimal/exponent notation and JSON Numbers are rejected.
Schema can check lexical form; Rust checks exact range and conversion. Rational
components use the same signed-numerator and positive-unsigned-denominator
lexical rules (the denominator matches `^[1-9][0-9]*$`), while valid unreduced
forms such as `2/4` remain accepted and
normalize to `1/2`. Rust checks component bounds, denominator, arithmetic and
normalization. Standard JSON Schema `integer` is a numeric-value type and may
accept an integer-valued decimal spelling such as `1.0`; it cannot enforce
Functone's integer-token-only rule. Rust's JSON parser must enforce that rule
for all JSON integer fields, including `format_version`, sample rate and
channel numbers. f64 fields remain JSON numbers and may accept `1`, `1.0` or
`1e0` when conversion is finite and preserves the required f64 round trip.

General f64 fields use Schema `number`. Rust rejects non-finite or
unrepresentable f64 values, preserves negative zero and exact round trips, and
applies operation-specific constraints. Schema numeric acceptance does not
guarantee IEEE-754 f64 representability. A Schema does not coerce JSON types,
convert i64/u64 to Number, or replace the established numeric model.

### JSON parser implementation contract and status

H.2a.2 selected a Functone-owned JSON implementation after the isolated
`json-syntax` and `serde_json` comparison in
`experiments/json-parser-poc/RESULTS.md`. Neither candidate was adopted. The
Project crate uses only the Rust standard library for JSON processing, forbids
unsafe code, and keeps lexer/parser and intermediate JSON types crate-internal.
External parser types must not escape through Project APIs.

The implementation is staged. H.2a.3 implements a byte-input boundary and a
borrowed, incremental Lexer: it checks the input byte limit before UTF-8
validation, rejects invalid UTF-8 and a leading UTF-8 BOM, and produces one
token at a time with half-open byte Source Spans. It preserves number lexemes
without numeric conversion and validates/decodes strings with one shared
scanner; strings without escapes can borrow the source. JSON whitespace is
exactly space, tab, LF and CR. The Lexer is fail-fast and does not recover.
Its success means only that individual tokens are lexically valid; it does not
validate a complete JSON document.

H.2a.4 implements the document Parser and borrowed, read-only JSON IR as an
iterative state machine. Complete scalar Nodes and then closed containers are
appended to a post-order Arena; no incomplete Node is stored there. Therefore
the root is last, child Node IDs are lower than their parent, and the parsed
tree is acyclic with each non-root Node having one parent. Input order is kept
for Object Members and Array elements. The Parser does not impose the Project
root-object shape or perform Project-specific validation.

Each active Object tracks decoded keys in a temporary `BTreeMap`; on close,
that map is dropped and only ordered Members remain. A second decoded-equal
key fails before its value is parsed, with the repeated key as Primary
Location and the first occurrence as Related Location. No Unicode
normalization or case folding is applied. JSON Pointers are assembled only
for an error from the current Frame path, not retained on every Node. The
document borrows its source; raw number lexemes and escape-free strings/keys
can borrow it, while escaped strings/keys own decoded text.

H.2b exposes `JsonNumberRef` and `JsonNumberToken` as validated primitive
types. They preserve the exact number spelling, compare and hash by that
spelling, and do not impose the Parser's configured token limit. The internal
Arena stores a `JsonNumberRef` made from the Lexer-validated lexeme, avoiding a
second scan. i32/u32 conversions accept only JSON integer-token spellings;
i64/u64 conversions accept only decoded ASCII decimal strings. Signed integer
conversion rejects `-0`; the general JSON number type still preserves it.
`LogicalId` is a validated owned ASCII identifier using the common
`^[a-z][a-z0-9_-]*$` grammar, also used by Diagnostic Policy validation.
Integer representation/range checks do not apply Project semantic constraints
such as a positive sample rate. Project Data Model, Reader and structural
Diagnostic generation remain later work.

Input, number-token, string-token, container-depth and JSON-Node limits are
applied during parsing. H.2f sets the initial shared Native/WASM `JsonLimits`
defaults to 64 MiB input, depth 128, 4,096-byte Number token, 8 MiB raw
String token and 1,000,000 JSON Value Nodes. The public settings struct uses
`usize`; Hosts may explicitly override values. All caps are inclusive and zero
means a zero cap, never unlimited. They are reader processing controls, not
Project grammar restrictions, Schema fields or Render Key inputs.

Input bytes are counted before UTF-8 validation, including whitespace and any
BOM bytes. Container depth counts simultaneously open arrays/objects; scalars
consume no depth. Number length counts the original token bytes. String length
counts original token bytes including quotes and escapes, for both values and
Object Keys. JSON Nodes include the root, scalars and containers and are
charged when each Value begins; Object Keys and closing tokens are excluded.
The parser checks input size before UTF-8 validation, token lengths during
lexing, depth before opening a Frame, and Node count before beginning a Value.
Resource-limit and detected allocation failures are distinct from malformed
JSON. Parse errors map to structured, non-suppressible Parse-stage Diagnostics
blocking `load`; syntax failures are complete parse conclusions, while a
resource or allocation interruption is incomplete.

H.2c adds the public `FiniteF64` base type. It uses Rust's standard
`str::parse::<f64>()` conversion, with round-to-nearest, ties-to-even
binary64 rounding. Correctly rounded infinities are rejected; underflow to
signed zero and all finite subnormals are retained. `FiniteF64` preserves
bits, including negative zero, compares equality and hashes by bits, and
implements total ordering with `f64::total_cmp`; semantic numeric range checks
must instead use ordinary numeric comparison (`numeric_cmp` or `get()`). The
type does not impose Project or Operation-specific ranges or parser token
limits. The canonical writer remains H.6 work; these tests do not define its
spelling rules.

The H.2a implementation uses only safe Rust and the standard library, keeps
Lexer, Parser and JSON IR private, and added no Parser-library dependency.
JSONTestSuite verification is recorded in
[`JSON_TEST_SUITE.md`](JSON_TEST_SUITE.md). H.2a.1's isolated
`json-syntax`/`serde_json` results remain in
`experiments/json-parser-poc/RESULTS.md`; neither is a production dependency.
H.2d adds the shared `functone_math::Rational` type and the Project-only
`parse_rational` conversion. Project fraction text is decoded JSON String
content with exactly one slash, a strict signed-decimal `i64` numerator and a
strict unsigned-decimal `u64` denominator. Component bounds are checked before
normalization; denominator zero and negative-zero numerator are rejected.
Unreduced fractions are accepted and normalized by `Rational::new`. The shared
type maintains reduced `i64/u64` form with zero as `0/1`, supports exact
ordering and displays normalized `numerator/denominator` text. Text parsing is
kept in `functone-project`; the math crate knows neither JSON nor this grammar.
Semantic positivity and parser resource limits remain separate. H.2e adds an
owned `RawLiteral` for known literal values whose expected type is unresolved.
It is a normalized post-order arena, with exact number lexemes, decoded strings
and object keys, array order preserved, and object members ordered by decoded
UTF-8 bytes. It does not make unknown Operations, Binding kinds, or Project
structures readable; those remain structural errors. Raw literals are only
used at locations allowed by the model, including eligible unresolved graph
or parameter references. Type validation reads the value without rewriting
it.

Raw Literal preservation/save rules are: Null and Boolean are unchanged;
Number keeps its original JSON number token spelling; String and object Key
use decoded text with the common JSON string escaping policy; Arrays keep
element order; Objects use decoded UTF-8 byte key order. Thus `1`, `1.0`,
`1e0`, and `-0` remain distinct raw numbers, while equivalent string escapes
and object input orders normalize to the same RawLiteral. This does not define
writer indentation, line endings, or the full canonical Project writer; those
remain H.6 work. RawLiteral stores no source span or JSON Pointer. Its arena,
Node IDs, and parser conversion remain internal; callers receive validated
constructors and a read-only `RawLiteralRef`.

H.2f adds a separate public `RawLiteralLimits`, initially 1,000,000 cumulative
owned Nodes and 64 MiB cumulative logical owned text bytes. The text total
counts exact Number lexemes and decoded UTF-8 String/Object Key bytes, not JSON
escape spelling, capacity, fixed node storage or allocator overhead. It is
not a heap/RSS guarantee. A crate-private budget can be shared across subtree
conversions. Each conversion checks prior committed and local pending usage;
only a fully built valid RawLiteral commits both counters. Failure discards
its pending counters and leaves earlier successful use unchanged. Node and
text limits are independent of JSON parse limits and are not implicit limits
on public base-type or RawLiteral construction.

RawLiteral conversion limit errors carry the limit kind, maximum, prior use,
requested additional amount and an observed lower bound. In Structure Stage,
resource and allocation failures map to non-suppressible
`resource_limit_exceeded` and `allocation_failed`; processing is incomplete.
Duplicate-key rejection is conclusive and complete. Internal document or
capacity invariant failures map to non-suppressible `internal_error`, not
`invalid_json`. The Registry permits these shared codes in Parse and Structure
as applicable. Diagnostic retention limits affect only retained details and
do not change Stage failure or Completion; Resource Limits stop processing.
Project-field locations and complete Reader reports remain H.5 work.

H.2 is complete as the JSON Parser and validated base-type foundation. Its
limits are initial implementation defaults, not permanent Project Format
constraints. H.2 completion does not mean the Project Data Model, Reader,
Semantic Validation or H.6 writer is implemented.

Tagged unions remain explicitly tagged by `kind`. Schema `oneOf` branches
constrain each variant's fields and reject fields belonging to another
variant. Parameter Types, Static/Signal Bindings, Port Types, Pitch, Tuning,
Ratio, Time Position, Nodes, Control Definitions, Assets, Sampler Loop,
Compressor Knee and Export forms retain their existing tagged structures.

### Catalog-derived Operation and Binding schemas

The generated Primitive Node schema is discriminated by `op`. Its Parameter
and Input names and value shapes come from the Operation Catalog; it does not
accept arbitrary unknown Parameter or Port names as an untyped escape hatch.
Literal Binding values can be constrained to the Catalog's expected Project
type without storing redundant type tags in each Binding. Types that depend
on resolving a Graph Parameter remain a Rust semantic check.

The Catalog also supplies fixed defaults, descriptions, structural
constraints, semantic constraint annotations, variadic Input shape and
structural Parameters. Conditional structures may describe
`compressor.external_sidechain`, `analyze.analysis_kind` and
`analysis_to_control.source`, but the generated Schema must still admit
missing selectors and known fields retained from another selector state.
Such mismatches are semantic errors, not a reason for Schema to reject the
editable Project. A structural selector that is absent must not be replaced
by an invented choice merely to make a conditional schema simpler. Runtime
numeric Port IDs and Render Key identities are implementation mappings and
are not duplicated into Project JSON Schema.

In particular, `analyze.analysis_kind` and `analysis_to_control.source` have
no fixed default. Their absence may be retained in an in-progress Project;
Schema must not invent a variant or reject the Project solely because the
execution-time selector is missing. It may constrain known parameter names
and values when a selector is present. Rust Target Resolution determines the
effective Analysis/Port type and diagnoses a missing selector when required
for rendering.

Binding schemas are context-specific. The following is a summary; each
component's detailed rules above take precedence:

| Binding form | Graph bindings | Sequence Renderer Voice | Target |
| --- | --- | --- | --- |
| `literal` | Allowed | Allowed | Allowed |
| `parameter` | Allowed | Allowed where specified | Not allowed |
| `note_field` | Not allowed | Voice arguments and typed Constant values in Voice inputs | Not allowed |
| `node_output` | Allowed | Voice inputs, in the containing Graph context | Not allowed |
| `graph_input` | Allowed | Voice inputs, in the containing Graph context | Not allowed |
| `constant` Signal Binding | Allowed | Allowed | Literal value only |
| `note_gate` | Not allowed | Voice inputs only | Not allowed |

The schema may encode these context restrictions, but Rust still resolves
lexical scope and checks referenced Parameter and Port types. In particular,
Target Arguments accept only literal Static Bindings, and Target Inputs accept
only Constant Bindings with literal values. Parameters that determine Port
shape/type remain Literal-only as specified by the Catalog.

### Incomplete Projects and defaults

Provide one Project Format v1 Schema for structurally readable Projects,
including work in progress. Do not create separate “editable”, “renderable”
or “canonical” schemas. Structural fields and tags are still required and
typed; unknown kinds and malformed structures are not excused as incomplete.
However, operation execution requirements such as a missing `sine.frequency_hz`
or `gain` Audio Input are not unconditionally imposed by Schema `required`.
Catalog-required runtime settings and bindings are checked when validating or
resolving a render target. Saving an incomplete Graph does not imply it can be
rendered.

JSON Schema `default` is annotation only; validators are not expected to
insert values. Fixed Catalog defaults, derived defaults, user-defined Graph
Parameter defaults, and Graph Input defaults remain distinct. Rust resolves
effective values. Canonical serialization explicitly emits fixed defaults
where specified, preserves omitted dependent/inherited defaults, and does not
write resolved values back. If a `default` annotation describes a Binding
property, it describes the complete Binding object (for example a tagged
Literal Binding), not just the nested literal value. This keeps Schema
validation of readable input separate from canonical serialization.

### Generation, repository output and fixture

Future generation may combine Schema derived from Rust Data Model types,
Operation-specific structures from the Rust Catalog, context-specific
Binding definitions and explicit conditional schemas. Derive-based generation
alone is not assumed to cover all constraints. A library such as `schemars`
may be evaluated during implementation but is not selected as a required
dependency here. Generation is not needed by normal Runtime rendering and
must remain separable from Native/WASM Runtime builds.

The generated `schemas/project-v1.schema.json` is intended to be checked into
Git as generated output, not maintained by hand. Its generation should be
deterministic; future CI can regenerate it and compare the result to the
committed file. No Schema file, generator, validator dependency or CI job is
added by this design update.

[`examples/morning_sketch/`](../examples/morning_sketch/README.md) is the
integrated fixture for eventual Schema and Data Model checks. Its README
records prior one-off static checks; it has not been validated by a generated
Schema, loaded into a Rust Project Data Model, lowered or rendered. Future
tests should include Schema acceptance, Rust deserialization, canonical
round-trip and Native/WASM output consistency alongside Runtime lowering and
artifact generation. No JSON Schema is checked in at this stage.

## Deferred details

remaining Sequence Renderer fields and runtime time-conversion API;
implementation of the specified version compatibility and Migration policy;
external manifests; explicit cross-Target instance sharing; full details of
semantic/reference Parameter Types;
multi-output Runtime session API; exact Control/Analysis Artifact payloads;
safe artifact publication and Render Report schema remain open. Asset logical
definition, path and File Hash policy, WAV source integration, and Sampler project
interfaces are specified below; physical project-root resolution and Asset
loading are M5.2 design/implementation work. M5.1 is not complete.

The F.1–F.8.3 Data Model and G.1–G.3 validation, compatibility and diagnostic
design decisions are documented, including the integrated fixture and Schema
contract. H.2 is complete as the JSON/base-type foundation. This does not
complete M5.1: H.3b–H.9 implementation, Project domain Data Model code, and
Runtime/host integration remain outstanding.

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
  specified in the Sequence Renderer section below.

All kinds share the containing Graph Definition's `nodes` namespace. Node ID
is the map key. Nodes may carry optional `name` and `description`. Kind is not
inferred from the presence of other fields.

A primitive has static `parameters` and signal `inputs`, both maps. Canonical
output emits both even when empty. Parameters use Static Bindings; inputs use
Signal Bindings. Their syntax and semantics are specified below. A Project
Operation ID is a stable external name, independent of Rust variant names and
Render Key module IDs/versions.

### Built-in Operation Catalog

The initial twenty-operation contract, including Project Parameter types,
defaults, named ports, Runtime numeric Port mappings, Runtime correspondence,
and intrinsic reproducibility, is documented in
[OPERATION_CATALOG.md](OPERATION_CATALOG.md). This is a design contract; the
future Rust Catalog is the authoritative implementation source and is not yet
implemented.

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
semantics follows the Project Format compatibility and versioning contract in
the [versioning section](#project-format-versioning-compatibility-and-migration).
Static and Control-driven operations remain distinct; wiring a constant
Control does not implicitly rewrite a node to a static operation, nor vice
versa.

The following initial Project Operation IDs map conceptually to existing
DSP/runtime functionality:

| Project Operation ID | Existing implementation | Notes |
| --- | --- | --- |
| `audio_source` | `AudioOp::Source` / `SourceWithReproducibility` | Project-layer Asset resolution feeds an in-memory positioned source. |
| `gain` | `AudioOp::Gain` | Static Q4.28 gain. |
| `reverse` | `AudioOp::Reverse` | Per-channel frame reversal. |
| `mix_matrix` | `AudioOp::Mix` | Variable ordered Audio inputs and explicit matrix. |
| `sine` | `AudioOp::Sine` | Static oscillator. |
| `control_source` | `AudioOp::ControlSource` | Builds a Control from a `control_definition` parameter. |
| `controlled_sine` | `AudioOp::ControlledSine` | Control frequency/amplitude. |
| `additive` | `AudioOp::Additive` | Control amplitude input. |
| `control_gain` | `AudioOp::ControlGain` | Audio plus Control; distinct from `gain`. |
| `fm` | `AudioOp::Fm` | Two Control inputs in the current graph adapter. |
| `pm` | `AudioOp::Pm` | Two Control inputs in the current graph adapter. |
| `sampler` | `AudioOp::Sampler` | Project-rate Audio input and playback/amplitude Controls. |
| `asset_sampler` | Project-layer expansion to `AudioOp::Sampler` | Asset input at its native rate; no separate DSP algorithm. |
| `noise` | `AudioOp::Noise` | Fixed-seed white noise. |
| `biquad` | `AudioOp::Biquad` | Audio plus frequency/Q/gain/slope Controls. |
| `compressor` | `AudioOp::Compressor` | Main Audio, detector Controls and optional sidechain Audio. |
| `limiter` | `AudioOp::Limiter` | Audio input; ceiling/lookahead/release are static in the current spec. |
| `analyze` | `AudioOp::Analyze` | Analysis output kind depends on analysis operation. |
| `analysis_to_control` | `AudioOp::AnalysisToControl` | Input Analysis subtype is parameter-dependent. |
| `peak_normalize` | `AudioOp::PeakNormalize` | One Audio input; Audio and PeakNormalization outputs. |

The catalog will not expose every internal Rust variant as a separate
operation. `sequence_renderer` is a separate Node kind; `asset_sampler` is a
Project-layer expansion, not an existing `AudioOp` variant. Asset lookup and
decoding are outside DSP; `audio_source` lowers resolved in-memory audio to
the existing Source operation. See the Catalog document for operation
contracts.

### Port Types and interface

Port Type is an explicit object with `kind`. Initial types are `{"kind":
"audio"}`, `{"kind":"control"}`, and Analysis with `kind: "analysis"` plus
an explicit `analysis_kind`. The Analysis names correspond to existing
`AnalysisKind`: `peaks`, `levels`, `waveform`, `spectrum`, `spectrogram`,
`noise_floor`, `dynamic_range`, `loudness`, and `peak_normalization`. No
implicit Audio/Control conversion or Analysis subtype conversion is allowed.
The Model represents these with its own `PortType` and `AnalysisKind`,
independent of Runtime enums. Exact Port Type equality, including Analysis
subtype, is required for compatibility. The enum's complete Analysis list is
Project-wide vocabulary; each Operation may expose only its specified subset.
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

An output port has required `type` and optional `name`, `description`, and
`source`. When present, `source` is a Signal Binding whose resolved type must
match the declared type; the type is not only inferred. An omitted `source`
represents an unconnected Output Port. This is a known, structurally valid but
incomplete definition that remains representable and savable and receives a
Semantic Error. A present `source: null`, empty object, unknown Binding kind,
or Binding form forbidden at this use site is a Structural Error. A valid
Binding whose Node/Port reference does not resolve, or whose resolved type
does not match, remains a Semantic Error. Canonical output omits `source` when
it is unspecified; it never writes `null` for this state.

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

For a Catalog-known Primitive Input, the required JSON value shape is part of
the structural format: a fixed input is one Signal Binding object, while a
variable-input group is an array of Signal Binding objects. Supplying an array
where a fixed input requires an object, or one object where a variable group
requires an array, is a Structural Error. The Rust Model may retain either
shape without Catalog context; this does not make the mismatched Project
normally loadable or savable. Once the required outer shape is correct, a
Catalog-specific cardinality/arity violation is a Semantic Error and the
ordered values are retained for editing. Malformed Binding objects or a
Binding form forbidden at this use site remain Structural Errors; unresolved
references and resolved signal-type mismatches remain Semantic Errors. A
missing required input is a known, savable incomplete state and is diagnosed
semantically. Unknown input names remain Structural Errors.

An empty array is a valid representation of a variable-input group; it is not
globally rejected by the Model or by the outer-shape rule. Whether an empty
group satisfies an operation-specific semantic constraint is determined by
the Catalog contract. For `mix_matrix`, the Catalog permits no input buffers:
the Runtime returns zero-frame Audio at frame zero when there are no inputs,
provided the matrix itself is nonempty and its rows match the total resolved
input-channel count (zero in this case). Binding count is distinct from
channel count. For example, Stereo, Mono, Stereo inputs yield five matrix
columns in binding order: A.L, A.R, B, C.L, C.R. The Model performs no channel
expansion or matrix validation.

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

Known but unfinished Graph Definitions remain representable and savable,
including missing required node inputs or parameters, omitted Graph Output
`source` fields, unresolved output references and unused nodes. Missing values
are not silently replaced with zero, silence or arbitrary defaults. The
validation contract below distinguishes these semantic errors from structural errors. Rendering validates only the
dependency slice needed by the selected Output, while Project-wide validation
can still report unrelated semantic errors. Unknown structure in any
definition remains a whole-Project structural error.

Diagnostics are structured data for CLI, GUI, external programs and agents,
not only human-readable messages. Their code, severity, stage, location,
related locations, details, blocked operations, context and suppression state
are independent concepts. Severity, saveability and per-Target renderability
remain separate. Diagnostic Policy is supplied outside Project Data Model;
no `diagnostics` or suppression field is added to Graph or Node.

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
operation-specific constraints. Enum choices must be unique. Enum identity
and order are specified in [OPERATION_CATALOG.md](OPERATION_CATALOG.md);
canonical output preserves the authored choice order.
No user-defined Record or Union type is introduced initially.
The `control_definition` built-in structured type is specified in the Control
Signal Definition section. Initial Catalog built-ins are listed in
[OPERATION_CATALOG.md](OPERATION_CATALOG.md).

H.3c.1 implements the Rust `ParameterType` vocabulary, `EnumChoices`, and the
closed `BuiltinType` names in `functone_project::model`. Model equality keeps
Enum choice order; Parameter Type identity compares the choice set without
regard to order. The type model records kind and structure only: value ranges,
units, defaults, and operation-specific constraints belong to later
Parameter-definition and Catalog validation. Recursive arrays are supported;
direct Rust construction does not promise stack safety for arbitrarily deep
recursive values, while JSON parsing is bounded by its configured depth limit.
This implementation does not add a Reader or Serializer or change the JSON
format.

H.3c.2a implements Project Model value types for `time_position`, the
`time_range`, `sampler_range`, `sampler_loop`, `sine_partial`, and
`compressor_knee` built-ins. These types retain structurally representable
values without resolving tempo maps or applying operation-specific checks.
`SinePartial.phase_cycles` is a required Model value; the existing fixed
positive-zero default is to be materialized by a future Reader. Model types do
not supply operation defaults through `Default`.

H.3c.2b implements the owned `ControlDefinition`, `ControlCurve`,
`ControlPoint<T>`, and `ControlInterpolation` Model types. Curve variants fix
the coordinate type and require one Tempo Map ID for Beat curves. The Model
retains point order, interpolation tags, empty or unordered curves, and
Samples ranges that may overflow; time resolution and semantic checks remain
later responsibilities. Samples store `Vec<FiniteF64>`. These Model values are
separate from Runtime `ControlSignal` and do not evaluate or normalize data.

H.3c.2c implements the owned `TypedLiteral` variants corresponding to all 20
`ParameterType` variants and `BuiltinValue` for the six closed built-in types.
`ControlDefinition` and `TimeRange` are boxed within `BuiltinValue`; its other
four variants are stored directly. `TypedLiteral` stores `BuiltinValue` and
`TimePosition` directly and stores recursive arrays as `Vec<TypedLiteral>`.
Enum literals retain only the selected string. `matches_type()` checks Variant
identity, declared Enum membership, Array element compatibility and Builtin
identity. It does not apply semantic validation or resolve references. Direct
Rust construction at arbitrary recursive depth does not promise stack safety.
The measured layout and candidate-D decision are recorded in
`H3C2C_MEMORY_LAYOUT.md`; layout sizes are compiler/target details, not a
stable format or ABI guarantee.

H.3c.2d adds the owned `LiteralValue` sum type: `Typed(TypedLiteral)` or
`Raw(RawLiteral)`, without additional boxing. Its `as_typed()`, `as_raw()`,
`is_typed()` and `is_raw()` methods report and borrow the retained form only;
they do not resolve references or infer whether a Raw value can now be
interpreted. Typed arrays remain `Vec<TypedLiteral>` and cannot contain Raw
values. `TypedLiteral::matches_type()` remains the typed-value check;
`LiteralValue` has no matching method because Raw being unchecked differs from
being incompatible.

Raw is allowed only at specification-approved literal positions where the
expected type cannot be obtained, such as arguments of a missing
Graph/Parameter reference. It is not a fallback for unknown Operations,
Binding kinds, Primitive Parameters or Parameter Types, missing required
fields, invalid strict integer syntax, invalid Enum choices, or a known
expected-type mismatch. When an expected type is known during initial reading,
interpret strictly as Typed and do not fall back to Raw after failure. Raw
contents are literal data and are not recursively interpreted as Bindings or
Operations.

If a Raw value's expected type becomes known later, retain the original Raw
Model unchanged. A compatible typed interpretation may be used as a derived
value; an incompatible Raw remains representable in the Model but is not
eligible for normal save. Canonical output for compatible, now-resolved Raw
uses the expected type's typed canonical form. Unresolved Raw follows the
RawLiteral preservation rules: number lexemes are retained, strings are
decoded values, object keys are UTF-8 byte sorted, and array order is retained.
Incompatible Raw must not be emitted unchanged to bypass structural
validation. These are design contracts; the Reader, Validator and Serializer
are not implemented by H.3c.2d.

If edits remove an expected type from a Typed value, do not convert it to Raw.
At a permitted unresolved position it may be emitted from its inherent typed
representation only if structural validation confirms valid output; a
mixed-type array, for example, is not automatically savable. Model Equality
includes Typed/Raw form and contents, so Save/Reload may change stored form if
resolution context changes. Canonical output must still be idempotent for
saveable Models; equality of every editable Model with its Save/Reload result
is not promised. Project JSON gains no Typed/Raw discriminator tag.

H.3c.5a implements the Rust `ParameterConstraints { min, max }` support type,
its empty `Default` and `is_empty()`, `ParameterType::is_numeric()`, and
`TypedLiteral::numeric_cmp()`. The numeric classification includes the ten
integer, finite-float, Rational and semantic numeric variants; Arrays,
Builtins, Enum and other types are excluded. Numeric comparison is defined
only between the same numeric TypedLiteral variant, without conversion across
primitive and semantic types. F64 comparison uses `FiniteF64::numeric_cmp()`:
signed zeros compare numerically equal while remaining unequal under Model
Equality. Rational comparison reuses its exact existing ordering. These APIs
do not validate constraint structure, range ordering, Defaults, Arguments or
Runtime usability. ParameterDefinition, actual validation and canonical
normalization remain later work.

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
| `sequence_ref` | Typed logical Sequence ID reference |
| `time_position` | Tagged Time Position value (beat, seconds, or frame) |

This semantic type list is an initial set to support the model; any additional
reference types remain future model decisions, not a reason to change the
Schema authority or generation policy above. Human-authored
amplitude and gain values use `f64`; conversion to Q4.28 occurs explicitly
during Runtime construction according to the existing ties-to-even rounding
rule. Project lowering rejects values that would be changed by Q4.28 range
saturation; the Runtime conversion helper itself retains its saturating
semantics. The quantized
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

In the Rust Model, `ParameterConstraints` owns optional typed `min` and `max`
values. Omitted `constraints` and an empty constraints object normalize to the
same all-`None` Model state; canonical serialization omits that empty state.
The Model can retain wrong-type/non-numeric bounds and `min > max` without
repairing them. Wrong-type or non-numeric specified bounds are structural
errors and are not normally saveable. A correctly typed numeric range with
`min > max`, or a Default/Argument outside a valid range, is a semantic error
that remains saveable under the G.2 contract. Bounds are inclusive, and equal
min/max admits exactly that numeric value. Validation never clamps, swaps or
deletes authored bounds.

The Rust `ParameterDefinition` represents this Graph Parameter declaration
with `parameter_type`, optional `name`, `description`, and `unit`, direct
`ParameterConstraints`, and an optional `TypedLiteral` default. Its Parameter
ID is held only by the containing definition map key. Operation Parameter
definitions remain separate Catalog-owned declarations and do not reuse this
Graph Model structure. `ParameterDefinition::new(type)` initializes all
optional fields to `None` and constraints to empty; there is no default
declaration type or `Default` implementation. All fields remain editable so
type changes preserve existing Default and constraints verbatim, even when
they become structurally incompatible.

Metadata strings are retained exactly: `None` differs from `Some("")`, and
whitespace, line breaks, and Unicode forms are not normalized. `unit` is
descriptive and does not convert numeric values. The Model includes metadata
in equality, while rendering meaning and future Render Key behavior must
distinguish descriptive edits from value changes. A Graph Parameter default
is `Option<TypedLiteral>` rather than a Raw value or Binding; unresolved
logical references inside typed literals remain representable under their
existing rules. Default omission remains distinct from an explicit zero,
false, empty string, or empty array. No `required` flag is inferred from the
default.

Canonical output always emits `type`, omits `None` metadata/default fields,
omits empty constraints, and emits `Some("")` as an empty JSON string.
Non-empty constraints use the existing `min`/`max` representations and a
present default uses the declared type's Literal representation. Structural
type mismatches remain unsaveable rather than being discarded; semantic
constraint violations remain representable and saveable under G.2 when other
conditions permit. Explicit Arguments are not replaced by Defaults in the
authored Model or during canonical output. These are design contracts; the
Reader, Serializer, validation, Default resolution, and effective Parameter
calculation are not implemented by H.3c.5b.

The `default` is a direct literal value of the declared type, not a Binding;
defaults cannot reference other Parameters or evaluate expressions. An
explicit Argument remains distinct from an omitted Argument, even when both
resolve to the same value. Normalization never writes resolved defaults back
or deletes explicit default-equal Arguments.

### Static Binding

Static Bindings have explicit `kind` tags and no direct-literal shorthand at
binding sites. Their general forms are `literal` and `parameter`. In the
Sequence Renderer Voice-argument context only, `note_field` is an additional
form described below. The general forms are:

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
The narrowly scoped `note_field` exception is available only while binding
the arguments of a Sequence Renderer Voice; it does not alter lexical
Parameter scope or enable a Note reference inside a Graph Definition.

For a Graph Instance Argument, resolution order is: explicit Static Binding,
then the referenced Graph Definition's Parameter default, otherwise
unresolved. An invalid or unresolved explicit Binding is a semantic error and
does not fall back to the default; its known structure remains savable, but a
dependent render fails. Arguments naming an unknown Parameter are diagnosed.
Static Binding does not provide arithmetic, comparisons,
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

The `note_gate` Signal Binding is an additional form available only in the
`inputs` of a Sequence Renderer Voice. It produces the current Note's
voice-local Gate Control as specified in the Sequence Renderer section. It is
not a general Graph signal source.

`node_output` names an Output Port of a Node in the same Graph Definition;
`graph_input` names one of its public Input Ports. `constant.value` is a Static
Binding resolved to `f64`, then converted to the existing constant Control
Signal representation. It may be an `f64` literal or a reference to an `f64`
Parameter. No conversion from `u64`, Rational, or another type is implicit.
Constant Control does not rewrite a Control-driven operation as a static
operation. No reverse conversion from Control to Parameter is provided.

The Project Model stores `node_output`'s `node` and `port` as a
`NodeOutputRef` containing `NodeId` and `OutputPortId`; its `kind` remains part
of the enclosing Signal Binding. The compound value stores neither `GraphId`
nor definitions or resolution state. Its IDs are resolved in the containing
Graph scope supplied by the use site. A reference value is equal by its ID
pair only; equal pairs in different Graph scopes need not identify the same
Node definition.

Persistent single-definition references use their corresponding typed IDs
directly rather than extra wrappers. Project definition IDs (`GraphId`,
`AssetId`, `SequenceId`, `TuningId`, `TempoMapId`, `TargetId`) resolve against
their Project-wide sets. `NodeId` resolves inside a Graph. `ParameterId`
resolves in its target Graph or Operation context; `InputPortId` and
`OutputPortId` resolve in their target Graph or Node context. For a Graph
Instance, the Argument/Input map key names a destination in the child Graph;
a Parameter or `node_output` reference inside its Binding uses the parent
Graph context. Local lookup does not search ancestors or the
Project implicitly. Graph-boundary transfer must use the explicit public
interfaces and bindings.

Model reference values may retain syntactically valid IDs whose targets are
missing, invalidated by a selector, type-incompatible, or cyclic. This does
not by itself relax structural/saveability rules. Removing or changing a
target does not rewrite its references; there is no inferred retargeting,
deletion, silence, or constant replacement. Resolution and diagnostics are
non-destructive later responsibilities. H.3c.4a implements only the
`NodeOutputRef` reference type. H.3c.4b adds `StaticBinding` and `NoteField`;
H.3c.4c implements the `SignalBinding` Model type. Reference resolution,
context validation, and Runtime lowering remain later stages.

The Rust Model implements `StaticBinding::{Literal, Parameter, NoteField}`
using the existing `LiteralValue` and `ParameterId` types. `NoteField` has the
five exact names and fixed types in the table below; its type accessor does
not compute the current Note's attribute or validate where the binding is
used. This common enum can represent a value that is disallowed in a
particular context; structural validation still enforces the context and Raw
Literal eligibility rules. Raw is permitted only in Arguments of unresolved
Graph Instances, Voice Graph Instances, or Target Graphs; it is not permitted
for Primitive Parameters, Graph Parameter Defaults, or the nested Static
Binding of a Constant Signal Binding, whose expected type is `f64`. The Model
does not apply defaults, resolve Parameters or Note attributes, or fall back
to a default after an explicit binding fails. JSON reading, context
validation, and resolution remain later work.

The Rust Model's closed `SignalBinding` enum stores only the source form:
`NodeOutput(NodeOutputRef)`, `GraphInput(InputPortId)`,
`Constant(StaticBinding)`, or `NoteGate`. `kind_name()` returns the exact
serialized kind tag. It contains no expected Port Type, Graph ID, resolved
definition, signal data, or Runtime identity. A missing Node, output, or Graph
input can therefore remain represented by its valid typed ID without implying
that the Project is structurally valid, saveable, or renderable.

`constant` always expects an `f64` Static Binding and supplies a Control
signal. Its permitted sources are an `f64` literal, an `f64` Parameter, or
`frequency_hz`/`amplitude` Note Fields in the allowed Voice input context.
Raw Literal is never permitted inside Constant because its expected type is
known. The common Model enum can still represent a wrong typed literal, Raw
value, or incompatible Note Field; those remain structurally invalid. This
inline binding is distinct from the `control_definition` Builtin's Constant
variant, which stores only an authored finite value and describes data rather
than how a signal is supplied.

`note_gate` is a payload-free binding whose output type is Control. In a
Sequence Renderer Voice, at Voice-local integer frame `f` and Gate length `g`
it denotes 1 for `0 <= f < g` and 0 otherwise. It is not an Envelope and
does not carry Note IDs or Gate duration. Existing rules for zero Gate and
`u64` Gate lengths beyond the signed frame coordinate range remain in force;
the Model does not build or evaluate the signal.

The binding-form context rules remain explicit:

| Use site | Node Output | Graph Input | Constant | Note Gate |
| --- | --- | --- | --- | --- |
| Primitive Node Input | allowed | allowed | allowed | forbidden |
| Graph Output Source | allowed | allowed | allowed | forbidden |
| Graph Instance Input | allowed | allowed | allowed | forbidden |
| Sequence Renderer Voice Input | allowed | allowed | allowed | allowed |
| Target Input | forbidden | forbidden | literal-only Constant | forbidden |
| Graph Input Default | forbidden | forbidden | literal-only Constant | forbidden |

Every Constant has expected type `f64`; Target Inputs and Graph Input Defaults
permit only an `f64` literal inside it. These are validation rules rather than
per-variant Rust wrapper types. An omitted binding is distinct from an
unresolved binding and from explicit Constant zero. Failure to resolve an
explicit binding does not activate a default or silence. Variadic input groups
remain ordered collections outside `SignalBinding` itself.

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

The initial built-in type names, fields, defaults and operation schemas are
specified in [OPERATION_CATALOG.md](OPERATION_CATALOG.md). Limiter's
ceiling/lookahead/release are static; Compressor threshold/makeup are Control
inputs and ratio, attack, release, knee, lookahead and sidechain mode are
static. `AnalysisToControl` supports only the documented Peaks/Levels scalar
fields. Runtime validation remains authoritative until Project lowering is
implemented.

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
references (including an omitted Graph Output `source`), type/range errors,
scope violations, invalid Binding kinds, and non-literal structural
Parameters. An omitted Graph Output `source` is a known semantic incompleteness;
`null` or a malformed/unknown source Binding is structural. Canonical output
omits the missing `source` field rather than emitting `null`. The G.2 contract below specifies which
conditions are structural versus semantic and how selected dependencies
affect rendering. The G.3 diagnostic contract below specifies codes,
locations, severity, stages, blocked operations, policy and reporting.
Invalid values are never silently filled in.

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

The initial Enum and Operation contracts are specified in
[OPERATION_CATALOG.md](OPERATION_CATALOG.md). The remaining semantic/reference
type vocabulary and Catalog implementation remain open. i64/u64 lexical
patterns are specified in the JSON Schema policy above; canonical serialization
remains distinct from those accepted input spellings. These open items do not
reopen the Binding tags, scope, resolution precedence, or no-implicit-conversion
rules specified above.

## Sequence Definition and Instance

### Sequence Definition

A Sequence Definition is a value in the root `sequences` map. Its logical ID
is the map key and is not repeated inside the value. It is independent of
instruments, Voice Graphs, and DSP implementations. A definition may be reused
with different sound sources, tunings, tempos, and placements. The canonical
field order is `name`, `description`, `defaults`, `length`, `notes`,
`instances`. `name` and `description` are optional strings; `defaults` is an
optional object with optional `tuning` and `tempo_map` references, omitted
when empty (its field order is `tuning`, `tempo_map`); `length` is required
and is a nonnegative Rational beat length.
`notes` and `instances` are ordered arrays;
input may omit either and treats omission as an empty array, while canonical
output emits both. An empty definition is valid. Zero length is valid even
when events lie outside that zero-length range. No instrument or Voice Graph
reference is stored on a Sequence Definition. Its defaults reference Project
Tuning and Tempo Map definitions; their resolution is specified below.

H.3e.3 implements the defaults as the independent Project-owned
`model::SequenceDefaults` type, with public optional `tuning` and `tempo_map`
typed-ID fields. `SequenceDefinition.defaults` will be a non-optional
`SequenceDefaults`: omitted JSON defaults and `{}` normalize to the same empty
value, while `null` is structurally invalid. `SequenceDefaults::default()`
means that neither reference is specified; it chooses no musical context.
Unresolved IDs remain present and are not resolved or replaced by Project
defaults in the Model. The type's `is_empty()` checks only whether both IDs are
absent. An empty value is omitted by future canonical serialization, but an
explicit reference is retained even when it equals a Project default.

For a top-level Sequence, Tuning and Performance Tempo Map are each selected
independently from explicit Renderer selection, that Sequence's defaults, and
then Project defaults. An invalid explicit reference does not fall back.
When a Sequence is expanded as a child, its own defaults remain in the Model
but do not override the top-level Sequence context. The same Definition's
defaults are candidates when it is itself used as the top-level Sequence.
Sequence defaults refer to a Performance Tempo Map, not a Placement Tempo
Map. Resolution remains future work.

H.3e.4 implements the Project-owned `model::SequenceDefinition` with these
six public fields in canonical order: optional `name` and `description`,
non-optional `defaults`, required `length`, and ordered `notes` and
`instances` vectors. Its own `SequenceId` remains the key in the root
`sequences` map. `SequenceDefinition::new(length)` preserves the supplied
Rational and initializes metadata, defaults, notes, and instances to their
empty states; it does not validate or resolve anything. Length is an explicit
logical width in quarter-note beats, not an event clipping boundary. The Model
retains event order, duplicates, unresolved references, and representable
semantically invalid values without sorting, truncating, extending, or
otherwise normalizing them. Reference resolution, semantic validation,
canonical serialization, and hierarchy expansion remain later-stage work.

H.3e.5 reviews the specified hierarchy with ID-keyed local test maps and
confirms the existing provenance coordinates are available from the model
references and IDs. It also records large-model measurements in
`H3E_MODEL_LAYOUT.md`. This review adds no stored field, traversal algorithm,
ID validation, Resource Limit, or change to the hierarchy semantics above.

### Note Event

Each Note Event is an object in the `notes` array, with required fields in
canonical order: `id`, `start`, `duration`, `gate`, `pitch`, `amplitude`, and
optional `pan`.
`id` is a persistent ID unique within the containing Sequence Definition's
Note Events and follows the existing ASCII ID grammar. It is required on
input; loading never invents it. Event identity is independent of array index
and event content, so editing a note preserves its ID when it remains
logically the same event.

`start`, `duration`, and `gate` are Rational strings measured in quarter-note
beats (one quarter note is `1/1`). Start is relative to the containing
Sequence Definition and may be negative. Duration and gate are positive, and
gate must not exceed duration. They remain independent required values: there
is no implicit gate equal to duration and no Gate Ratio field. Pitch has an
explicit tag:

```json
{"kind":"degree","value":"7"}
{"kind":"hertz","value":440.0}
{"kind":"gm_percussion","value":38}
```

`degree.value` is a signed i64 decimal string and denotes a Scale Degree in
the effective Tuning, never a MIDI note number or semitone count. `hertz.value`
is a positive finite f64 absolute frequency. Degree resolution happens after
hierarchical expansion. Note amplitude is any finite f64 linear value: values
below zero, above one, and zero are valid. Zero-amplitude notes are not
removed during normalization. Existing finite-f64 round-trip rules, including
negative zero, apply. Specific voice interfaces may add constraints, but
Sequence amplitude has no general 0-to-1 restriction.
`pan`, when present, is a finite number in `[-1, 1]`: `-1` is hard left, `0`
is center, and `+1` is hard right. It is a fixed per-Note renderer placement
value and does not affect pitch, timing, Gate, or the Voice's generated audio.
Its value is retained by the Project Model; compatible Early CLI Sequence
Renderers apply it only when explicitly configured for two output channels.
Mono renderers reject authored Note Pan instead of ignoring it.

The Project-owned Rust Model represents these tagged values as
`model::Pitch::{Degree(i64), Hertz(FiniteF64), GmPercussion(u8)}`. This
representation preserves all signed degree values and finite Hertz bit
patterns, including values that are not valid musical frequencies; semantic
validation is responsible for the positive-Hertz rule. `gm_percussion.value`
is an integer GM percussion note number from 35 through 81 and selects a
percussion instrument; it is neither a frequency nor a tuning degree. A
nonzero Sequence Instance transpose on such a Note is a semantic error; the
default zero transpose is valid. Pitch remains independent of Runtime Pitch
and does not convert between degrees, frequencies, and percussion IDs.

H.3e.1 adds the Project-owned `model::NoteEvent` with public fields for the
required values and optional `pan`. It directly reuses `NoteEventId`,
`Rational`, `Pitch`, and `FiniteF64`, and is independent of the Runtime event
type. Construction
does not validate the positive Duration/Gate or `gate <= duration` rules,
resolve Pitch, calculate an end position, or clamp Amplitude. These remain
validation or execution responsibilities; representable authored values are
retained in the Model.

The array order is preserved in canonical output; notes are not sorted by
start, pitch, or ID. Unsorted starts are valid. Position comes from `start`,
not array index. A time-ordered consumer may use a stable sort by resolved
position, retaining the pre-sort order for ties. ID order is never an implicit
evaluation or Mix order. This matches the existing flat `NoteSequence`, which
stores a `Vec<NoteEvent>`, plans events in that order, renders voices in plan
order, and feeds them to Mix in that order.

### Sequence Length and events outside it

`length` is a nonnegative Rational and is explicit; it is not inferred from
notes or child instances. It describes the musical unit's extent, including
trailing rests and repeat spacing, not an audio crop. Zero-length definitions
are valid; events remain preserved even if they lie outside that zero-length
range. An event or child may start before zero, begin after the
length, extend beyond the length, or cross a repeat boundary. None is
implicitly clipped, deleted, or used to change the Sequence Length. Release
and pre-onset audio remain voice properties and can overlap later material.
Length-outside diagnostics may be offered later, but presence outside the
range alone is not an error. Meter, bar number, and barline data are not part
of this initial event model.

### Sequence Instance

A child Sequence Instance in the `instances` array has canonical field order
`id`, `sequence`, `name`, `description`, `start`, `transpose`, `time_scale`,
`amplitude_scale`, `repeat`, `swing`, `amplitude_ramp`. `id` and `sequence` are required. The instance ID
is unique within the containing definition's instances array and uses the
ASCII ID grammar. Note Event IDs and Sequence Instance IDs are separate
namespaces, so they may have the same text. `sequence` is a reference to a
Sequence Definition ID. `name` and `description` are optional strings.

The remaining values are fixed-transform fields, not Parameter Bindings or
expressions:

| Field | Type and constraint | Fixed default on input | Canonical output |
| --- | --- | --- | --- |
| `start` | Rational parent-relative beat position | `0/1` | Always emit |
| `transpose` | Signed i64 decimal string, Scale Degree steps | `0` | Always emit |
| `time_scale` | Positive Rational | `1/1` | Always emit |
| `amplitude_scale` | Finite f64 | `1.0` | Always emit |
| `repeat` | Positive u32 | `1` | Always emit |
| `swing` | Optional object `{ "subdivision": "eighth"|"sixteenth", "ratio": "Rational" }`; `1/2 <= ratio < 1` | absent (straight) | Omit when absent |
| `amplitude_ramp` | Optional object `{ "start": finite f64, "end": finite f64 }` | absent (no ramp) | Omit when absent |

Omitted fixed transform fields resolve to these format-fixed defaults;
canonical serialization writes those five fields explicitly. Optional Swing
and Ramp remain omitted when absent. User-selected defaults are not
introduced here. The `sequence` reference and ID are never defaulted. No
general Parameter Binding, arithmetic expression, or dynamic control is
allowed in these fields. A zero-length referenced Sequence may be used once
(`repeat: 1`), but repeating it multiple times is invalid.

`swing` is an explicit, instance-local piecewise-linear map over musical beat
positions. The subdivision is one paired eighth-note span (`eighth`, one
quarter-note beat) or paired sixteenths (`sixteenth`, half a quarter-note
beat). The first half of each pair occupies `ratio` of the pair; the second
half occupies the remainder. Thus `1/2` is straight and `2/3` is triplet
swing. Pair boundaries are preserved. The instance's start is the map origin;
`time_scale` determines its local coordinate scale, and the map applies across
all repeats. Notes have their start, Duration endpoint and Gate endpoint
mapped independently with this same function. Sample onsets use it too, while
sample PCM, source frame count and playback rate are unchanged. Time scaling,
repeat expansion and placement happen in Rational beat space; Swing maps the
expanded absolute beat positions next, and the shared Tempo Map converts those
positions to frames last. This makes an unchanged or explicit `1/2` Swing
byte-identical to straight timing. Nested non-straight Swing maps are rejected
to avoid implicit double warping; omitted or explicit straight child Swing
inherits any enclosing map.

`amplitude_ramp` multiplies the Note's existing linear amplitude according to
its swung musical onset. The ramp is linear from `start` to `end` across the
referenced Sequence length multiplied by its repeat count, measured in the
Sequence's local beat coordinates after `time_scale`; values outside that
span clamp to the nearest endpoint. Repeats share one continuous ramp. The
existing `amplitude_scale` is applied before that same instance's ramp, then
nested transforms compose from inner to outer. A containing ramp is evaluated
at the final expanded onset. Tempo Map changes do not alter the ramp shape;
Swing affects the position at which its value is sampled. This changes the
per-Note Voice amplitude/velocity but does not add an in-note envelope or
change onset, Duration, Gate, pitch or Sample playback length. The bounded
Early CLI also applies the ramp to Sample placement amplitude. Ramp values are
finite f64 multipliers; arithmetic overflow is rejected during Preflight.

H.3e.2 implements the Project-owned `model::SequenceInstance` with the fixed
transform fields. It stores `SequenceInstanceId` and `SequenceId` without
resolving or copying the referenced Definition, and exposes the five
format-fixed transform defaults as associated constants. `SequenceInstance::new`
uses those defaults and leaves `name`/`description` unset; explicit values are
ordinary public fields. The Model itself does not check positivity, resolve
references, detect cycles, or apply transforms. Reader, validation, and
expansion remain separate responsibilities.

### Time scaling and repetition

`time_scale` multiplies musical durations and positions, not playback speed:
`1/2` makes the musical span half as long; `2/1` doubles it. It must be
positive. It affects descendant note starts, durations and gates, and nested
instance placements, but does not affect pitch or amplitude. Audio time
stretching and reverse playback are unrelated.

For a child instance with parent-relative placement `p`, time scale `s`,
referenced definition length `L`, repeat index `r` starting at zero, and
descendant note start `t`, the expanded start in the parent is:

```text
t' = p + s * (r * L + t)
d' = s * d
g' = s * g
RepeatInterval = L * s
```

All of these operations use checked Rational arithmetic. No conversion to
floating point or sample frames occurs during hierarchy expansion. Overflow
or unrepresentable values are errors, never rounded or saturated. Repetition
is finite, with a positive u32 count; one means a single use. Repeat spacing
depends only on referenced Sequence Length and Time Scale, not on event extent
or voice audio length. Boundaries do not truncate notes or audio tails. There
is no separate repeat-interval field; explicitly placed sibling instances
can express irregular spacing.

### Pitch transpose and amplitude composition

Transpose is a signed i64 addition in Scale Degree steps, not MIDI notes or
semitones. It applies only to `degree` pitches; `hertz` pitches are unchanged
and never implicitly converted. Nested transpose values add with checked i64
arithmetic. An out-of-range result is an error. Mixing Degree and Hertz notes
in one definition is valid.

`amplitude_scale` multiplies the note's linear amplitude, not the generated
audio afterward. For nesting, multiplication is evaluated from the original
note outward, applying inner instance scales before outer scales. Preserve
this order; do not reassociate floating-point multiplication. Any non-finite
intermediate result is an error. A zero-amplitude note remains present.

The Early CLI additionally accepts scientific note-name spelling in the
existing tagged Pitch union, for example `{"kind":"note_name","value":"F#4"}`.
It parses A–G with at most one ASCII `#` or `b`, followed by octave -1..9,
and lowers immediately to the existing 12-equal-division degree index
(C4 = 60, A4 = 69; resulting degree must be 0..127). Enharmonic names map to
the same degree. This is notation for the existing degree value, not a new
Runtime Pitch kind. The existing Project Tuning reference degree and
reference Hz determine frequency: for a Tuning with A4/degree 69 at 442 Hz,
degree 69 produces 442 Hz. The bounded reader already requires a 12-EDO
octave Tuning; other tunings and double accidentals are rejected.

Static Gain accepts either the existing linear `gain` or a `gain_db` sugar
value, never both. `gain_db` is converted at the CLI boundary as
`10^(gain_db/20)` and then checked/rounded ties-to-even into Q4.28. Zero dB
and linear gain 1 become the same Sample coefficient and therefore the same
Runtime input/Render Key. Non-finite, unrepresentable, or nonzero coefficients
that underflow to Q4.28 zero are rejected. Existing linear `gain` semantics
are unchanged.

The Early CLI `pan_mono` operation lowers mono input to the existing Mix
matrix with equal-power coefficients
`sqrt((1-pan)/2), sqrt((1+pan)/2)` for `pan` in [-1,1] (default 0).
The endpoints route fully left/right; center is approximately 0.70710678 on
both outputs. `stereo_balance` requires stereo input and uses a diagonal Mix
matrix: center is identity, positive balance attenuates right by `1-balance`,
negative balance attenuates left by `1+balance`, with no cross-mix. Both
convert coefficients to Q4.28 using checked rounding. Existing `mix_matrix`
behavior is unchanged; after quantization these operations are ordinary
Exact Mix operations.

### Deterministic hierarchy expansion and provenance

The initial expansion order is: emit the containing definition's Note Events
in array order; then visit child instances in array order; for each instance,
expand repeat indices in ascending order; recursively apply the same rule to
the referenced definition. This produces deterministic flattened event
order. Expansion order is distinct from chronological order; if chronological
processing is needed, stable-sort by onset and preserve expansion order for
equal positions. The existing Per-note Voice path must preserve the resulting
event order when rendering and mixing.

Each expanded event can retain its source Sequence Definition ID, source Note
Event ID, structured Sequence Instance Path, and a structured repeat index
for each hierarchy level. No random IDs are generated for expanded events,
and expanded events are runtime intermediates rather than duplicated Project
JSON. Direct and indirect Sequence Definition recursion is a savable semantic
error, but it prevents expansion of dependent Sequences.

Persistent source IDs, expansion order, and provenance leave room for future
Sequence-aware instruments and explicit Note Relations (for example a legato
relation between two Note Events). This initial model adds no `relations`
field, generic event union, pedal event, or instrument-specific event. Such
instruments may consume a resolved note sequence for cross-note state and
interaction; their interface, event semantics, state and cache granularity
remain future design work.

### Tuning and tempo attachment

One effective Tuning and one effective performance Tempo Map are resolved per
audio-producing unit, after flattening the relative-beat hierarchy. Children
do not independently apply their own defaults when nested. The exact
resolution precedence, placement, and frame conversion are specified in the
following Tuning, Tempo Map, and Time Coordinates section.

### Validation and expansion limits

Validation can distinguish malformed IDs or duplicate IDs within the
corresponding local namespace, dangling Sequence references, recursion,
invalid Rational values, negative Sequence Length, non-positive Duration or
Gate, gate longer than duration, invalid pitch/amplitude, non-positive time
scale or repeat count, repeated zero-length sequences, and arithmetic
overflow/non-finite amplitude during expansion. Events outside Sequence
Length and degree transpose on Hertz pitches are valid and may generate
informational diagnostics.

Definition recursion is a semantic Project error: it can be retained and
saved, but dependent Sequence expansion is rejected. Finite expansion can
still yield an excessive number of events. Runtime resource limits (such as hierarchy depth,
expanded event count, memory and computation) are separate from Project
meaning. Estimate size before allocation where practical; on limit or
allocation failure, report an error rather than dropping or partially
rendering events. Exact limits and diagnostics remain open.

### Example

This design example has an instrument-independent four-beat phrase, then
reuses it unchanged, as a shortened two-repeat variation, and as a transposed
ending. It yields twelve flattened note events and includes trailing rests
through the explicit Sequence Length. It intentionally has no Tuning, Tempo
Map, Voice Graph, or Sequence Renderer assignment.

```json
{
  "sequences": {
    "phrase": {
      "name": "Three-note Phrase",
      "length": "4/1",
      "notes": [
        {
          "id": "n1",
          "start": "0/1",
          "duration": "1/1",
          "gate": "3/4",
          "pitch": {"kind": "degree", "value": "0"},
          "amplitude": 0.8
        },
        {
          "id": "n2",
          "start": "1/1",
          "duration": "1/1",
          "gate": "3/4",
          "pitch": {"kind": "degree", "value": "4"},
          "amplitude": 0.7
        },
        {
          "id": "n3",
          "start": "2/1",
          "duration": "1/1",
          "gate": "1/1",
          "pitch": {"kind": "degree", "value": "7"},
          "amplitude": 0.9
        }
      ],
      "instances": []
    },
    "song": {
      "name": "Phrase Variations",
      "length": "12/1",
      "notes": [],
      "instances": [
        {
          "id": "original",
          "sequence": "phrase",
          "start": "0/1",
          "transpose": "0",
          "time_scale": "1/1",
          "amplitude_scale": 1.0,
          "repeat": 1
        },
        {
          "id": "variation",
          "sequence": "phrase",
          "start": "4/1",
          "transpose": "5",
          "time_scale": "1/2",
          "amplitude_scale": 0.8,
          "repeat": 2
        },
        {
          "id": "ending",
          "sequence": "phrase",
          "start": "8/1",
          "transpose": "-2",
          "time_scale": "1/1",
          "amplitude_scale": 0.6,
          "repeat": 1
        }
      ]
    }
  }
}
```

The Sequence schemas and expansion rules above are design decisions, not an
implementation claim. `functone-seq` currently supplies the flat Rational,
Pitch, NoteEvent, NoteSequence, tuning/tempo resolution and Per-note Voice
foundation; Project IDs, hierarchical instances, transforms, expansion,
provenance, and resource limits are not implemented.

## Tuning, Tempo Map, and Time Coordinates

### Coordinate domains

Project time keeps three coordinate types distinct:

- Musical Time is a Rational beat coordinate, where a quarter note is `1/1`.
- Absolute Time is a Rational number of seconds.
- DSP Timeline is a signed integer sample-frame coordinate.

Sequence Event and Sequence Instance positions remain relative Rational beats.
They are flattened before Tuning and Tempo Map resolution. Different Tempo
Maps do not share an implicitly interchangeable beat axis. Final composition
uses integer frames; an implementation may calculate in Rational seconds or
equivalent unrounded Rational frame coordinates, but must not round
intermediate positions.

### Ratio

A frequency Ratio is an explicitly tagged object with required fields in
canonical order `kind`, `value`:

```json
{"kind":"rational","value":"3/2"}
{"kind":"real","value":1.4983070768766815}
```

`rational.value` follows the normalized fraction-string rules; `real.value` is
a finite f64 using the established bit-preserving decimal round trip. Both
representations must denote a positive value. A Ratio list may mix them.
Canonicalization preserves each selected representation: Rational is never
rewritten as f64, and f64 is never approximated by Rational. Period Ratio has
the stronger constraint `> 1`. In an explicit ratio scale, the first entry
must numerically equal one; entries are strictly increasing and each is less
than Period Ratio. The period endpoint itself is not a list entry.

Project-level mathematical ordering is checked before Runtime conversion.
Rational values retain exact Rational identity, and real values retain their
f64 bits. A rational value can become indistinguishable from another entry
after conversion to f64; that does not make the Project values identical, but
it can make the Runtime Tuning invalid. Such a conversion collision is an
error/diagnostic and is never repaired or reordered implicitly. The exact
mixed Rational/f64 comparison is performed against the exact binary value of
the finite f64, without converting the Rational to f64. The Project Model's
`Ratio::numeric_cmp()` uses bounded integer comparison for mixed values;
H.3d.2 records the algorithm and its safety bounds. It does not change the
stored numeric kind or Model Equality.
The Project-owned Rust Model represents these tagged values as
`model::Ratio::{Rational(Rational), Real(FiniteF64)}`. Model Equality
preserves the selected representation: a Rational and a Real with the same
mathematical value remain unequal, as do positive and negative zero Real bit
patterns. H.3d.1 implements storage and Model Equality only; exact numeric
comparison between Ratio variants is added by H.3d.2 without changing Model
Equality.

### Tuning Definition

A Tuning Definition is a value in the root `tunings` map; the map key is its
logical ID and is not repeated in the value. Every definition has an explicit
`kind`. Common canonical field order is `kind`, `name`, `description`,
`reference_hz`, `reference_degree`, `period_ratio`, followed by its
kind-specific field. `name` and `description` are optional strings;
`reference_hz` is required positive finite f64; `reference_degree` is required
signed i64 decimal text; and `period_ratio` is a Ratio greater than one. There
are no implicit Tuning defaults for 440 Hz, degree zero, an octave, or twelve
divisions. A degree maps through its Tuning; degree values are not MIDI note
numbers or semitones.

The initial kinds are:

- `equal_divisions`, with required positive u32 `divisions` and no `ratios`
  field. It splits Period Ratio logarithmically evenly. Period Ratio is not
  restricted to two. For example, 12-TET uses reference 440 Hz, reference
  degree 69, period `2/1`, and 12 divisions; 13 equal divisions of a `3/1`
  period are also valid. Canonical Project data stores the compact definition,
  not a calculated Ratio list.
- `ratios`, with required non-empty ordered `ratios` array and no `divisions`
  field. Entry index is the within-period degree. The array begins at one,
  rises strictly, and remains below the period endpoint. No sorting, duplicate
  removal, or approximation occurs during normalization. Rational and real
  Ratio values may coexist. Its degree count `N` is the array length.

For example, a just major scale may store `1/1`, `9/8`, `5/4`, `4/3`, `3/2`,
`5/3`, and `15/8` with an octave period `2/1`:

```json
{
  "kind": "ratios",
  "name": "Just Major Scale",
  "reference_hz": 261.6255653005986,
  "reference_degree": "0",
  "period_ratio": {"kind":"rational","value":"2/1"},
  "ratios": [
    {"kind":"rational","value":"1/1"},
    {"kind":"rational","value":"9/8"},
    {"kind":"rational","value":"5/4"},
    {"kind":"rational","value":"4/3"},
    {"kind":"rational","value":"3/2"},
    {"kind":"rational","value":"5/3"},
    {"kind":"rational","value":"15/8"}
  ]
}
```

The Project Model represents the common fields above in
`model::TuningDefinition` and the two mutually exclusive `kind` forms in
`model::TuningScale::{EqualDivisions, Ratios}`. This is an in-memory mapping:
the JSON representation remains the flat tagged union shown here and gains no
`scale` property. The Model retains optional metadata exactly (`None` differs
from an empty string), the selected `Ratio` variants, and ratio-array order.
It does not sort, deduplicate, expand equal divisions, or perform semantic
validation. Consequently, representable invalid edits such as a non-positive
reference frequency, zero divisions, or an empty/out-of-order ratio list can
remain in the Model for later validation. Their representability does not
make them semantically valid or Runtime-usable; the existing distinction
between structural saveability and semantic errors continues to apply.
Runtime Tuning construction and its stricter checks remain separate.

### Runtime Tuning conversion and pitch resolution

The existing Runtime `Tuning` stores f64 ratios and returns Pure frequency
results. Project Rational Ratios are converted to f64 only when constructing
that Runtime value. `equal_divisions` likewise generates its runtime Ratio
list then. Project JSON retains the authored Ratio kinds and values; Runtime
conversion is not written back. The Runtime constructor's constraints still
apply after conversion: the reference frequency must be finite and positive,
the period finite and greater than one, the ratio list non-empty, its first
entry exactly one in Runtime f64, every entry positive and below the period,
and entries strictly ascending. For equal divisions, the number must be
positive and allocation failure is an error. No fixed maximum division count
is specified here; a Runtime resource cap may reject excessive allocation,
never silently shorten the scale. A mathematically positive Rational that
converts to zero or infinity, or a Rational period that converts to `<= 1`,
also fails Runtime validation; no alternate approximation is substituted.

For `degree` and `reference_degree`, relative degree is computed in a wider
integer domain. With `N` degrees per period, Euclidean division gives period
index `q = floor((degree-reference_degree)/N)` and within-period index
`r = (degree-reference_degree) mod N`, with `0 <= r < N`, including for
negative degrees. Frequency follows the existing rule:

```text
frequency = reference_hz * period_ratio^q * ratios[r]
```

The implementation uses floating-point exponentiation and is Pure, not Exact.
Non-finite, non-positive, or unrepresentable output is an error, not clamped.
An absolute-Hertz Pitch is used directly and does not require Tuning for its
frequency. A Degree Pitch requires a resolved Tuning.

Scala SCL/KBM or other external tuning formats are not Project Format
dependencies; any interchange is a separate import/export concern.

### Tempo Map and Tempo Change

A Tempo Map is stored in the root `tempo_maps` map, keyed by its logical ID
without repeating that ID in its value. It has canonical field order `name`,
`description`, `base_bpm`, `changes`. The optional display fields are strings;
`base_bpm` is required positive Rational text; `changes` is an ordered array
that may be omitted on input (equivalent to empty) and is always emitted by
canonical serialization. Sample rate is not repeated: Runtime TempoMap uses
`settings.sample_rate`.

Each Tempo Change has required Rational `at` beat position and positive
Rational `bpm`, in that order. The `bpm` applies from `at` onward. Change
positions must be in strict ascending order; equal positions are invalid.
Normalization does not sort them or remove redundant equal-BPM changes. Tempo
Changes have no persistent IDs initially. The map is piecewise constant, with
no ramps or interpolation fields.

Negative change positions are valid. `base_bpm` applies before the first
change, not necessarily at beat zero; a change at or before zero controls the
tempo from its own position onward. After the final change, its BPM continues
without a finite clip boundary. With no changes, the base BPM applies
everywhere. Beat zero is absolute time zero. Existing TempoMap behavior uses
Rational segment integration and nearest-even rounding for its integer frame
result, and is Exact.

The Project Model represents these existing fields as
`model::TempoMapDefinition { name, description, base_bpm, changes }` and
`model::TempoChange { at, bpm }`. Both Project types reuse `Rational`; the map
ID remains the containing definition-map key, and sample rate remains in
Project settings. These are Rust model types, not a JSON format change or the
Runtime `TempoMap`/`TempoChange`. They retain optional strings exactly, empty
or out-of-order change lists, repeated positions, redundant entries, and
non-positive BPM values for later validation. They do not sort, remove, or
resolve changes. The existing read rule (omitted `changes` equals empty) and
canonical write rule (always emit `changes`) belong to the future Reader and
Serializer.

### Time Position

An absolute Placement uses a tagged Time Position. Canonical field order puts
`kind` first; the Beat variant orders `tempo_map` before `value`:

```json
{"kind":"beat","tempo_map":"main","value":"16/1"}
{"kind":"seconds","value":"8/1"}
{"kind":"frame","value":"384000"}
```

`beat.value` is a Rational and requires an explicit Tempo Map ID. `seconds.value`
is Rational seconds and needs no map. `frame.value` is signed i64 decimal text
and needs no map. All three allow negative positions. Canonicalization retains
the authored kind; it does not rewrite beat or seconds placements as frames.
The `tempo_map` used by a beat Placement determines that Placement's absolute
time only; it does not implicitly select the Sequence's performance map.

Child Sequence Instance `start` remains a parent-relative Rational beat, not
a Time Position.

### Placement, performance tempo, and origin

Sequence audio generation conceptually has three independent inputs:

- Placement: a Time Position on the common timeline.
- Performance Tempo Map: the map converting the flattened Sequence's relative
  beats to elapsed time.
- Tempo Origin: a Rational beat position on that performance map corresponding
  to the Sequence's relative beat zero.

There is no separate Global/Local tempo engine or `mode` field. One common
conversion rule supports both. Placement and performance maps may differ;
map coordinates are never implicitly transferred between maps. An explicit
nonzero Tempo Origin is valid even when the maps match.

Tempo Origin may be omitted. Resolve it only after Placement and the
Performance Tempo Map are resolved:

| Placement | Relationship to Performance Map | Default Tempo Origin |
| --- | --- | --- |
| `beat` | Same resolved logical Tempo Map ID | Placement beat value |
| `beat` | Different resolved Tempo Map ID | `0/1` |
| `seconds` | Any | `0/1` |
| `frame` | Any | `0/1` |

Same-map identity is based on resolved logical ID, not content equality.
Explicit `0/1` remains distinguishable from omission. An explicit origin
overrides this rule. Resolution results are not written back by normalization.
This is a relational resolution default, not a fixed serialization default.

The Sequence Renderer JSON structure and its Static Binding forms are defined
in [Sequence Renderer and Voice Graph Integration](#sequence-renderer-and-voice-graph-integration)
below. The following shorthand is conceptual notation for coordinate and
reference relationships, not a JSON encoding or a complete Renderer object;
the canonical JSON Binding representation is shown in that section:

```text
{
  placement: Beat(tempo_map = main, value = 16/1),
  tempo_map: TempoMapRef(main),
  tempo_origin: Rational(16/1)
}
```

For Global Tempo, placement and performance use the same map and origin is
the placement beat. The elapsed map time then becomes `T(a+b)-T(a)` and the
final absolute position reduces to `T(a+b)`. For Local Tempo, placement may
use `main` while performance uses another map and origin `0/1`. These are
examples of the shared rule, not special modes.

### Absolute frame mapping and rounding

Let `T(x)` be the unrounded Rational absolute seconds at beat `x` in the
Performance Tempo Map; let `a` be Tempo Origin, `b` the flattened relative
beat, `p` the unrounded absolute seconds for Placement, and `S` Project sample
rate. Placement maps to `p` as follows: Beat Placement uses its named
Placement Tempo Map's `T_placement(value)`; Seconds Placement uses its
Rational value directly; Frame Placement uses `value/S`. Then:

```text
F(b) = roundEven(S * [p + T(a + b) - T(a)])
```

If Placement is a frame `f`, its exact time is `f/S`; equivalent computation
may remain in Rational frame coordinates. If placement and performance maps
match and `a` is the placement beat, `F(b)` must agree with existing
`TempoMap::frame_at(a+b)`. Do not separately round Placement and elapsed
Sequence time and then add them.

Round only the final absolute frame position, once, using nearest-even. For
example, `roundEven(10.4 + 0.4) = 11`; rounding each part first would produce
the wrong result. Negative values use the same tie rule. Tempo segment
integration across changes remains Rational and Exact; no f64 fallback,
wrapping overflow, saturation, or position clamping is allowed.

For a flattened note with onset `b`, Duration `d`, and Gate `g`, calculate
absolute endpoints independently:

```text
start_frame = F(b)
end_frame   = F(b + d)
gate_frame  = F(b + g)
duration_frames = end_frame - start_frame
gate_frames     = gate_frame - start_frame
```

Do not independently round the Duration or Gate length. This preserves shared
absolute boundaries and handles tempo changes crossed by a note. A positive
Rational duration or gate may map to zero frames; preserve the event and zero
length, do not force one frame or delete it. A renderer may reject such a
value if its own contract requires positive frame length; a structured
warning is possible. Frame-position and intermediate Rational overflow are
errors.

### Resolution precedence and when context is required

Resolve Tuning and Performance Tempo Map independently, in this order:

1. Explicit Sequence Renderer selection.
2. `defaults` on the top-level Sequence Definition being rendered.
3. Project root `defaults`.

An invalid explicit reference is a semantic error and never falls back to a
lower priority. Unresolved required context is an error; no implicit 12-TET,
440 Hz reference, or 120 BPM is supplied. Such references remain savable, but
a dependent render fails. The selected values are not written back into
Project data. A beat Placement's Tempo Map is resolved independently from
the Performance Tempo Map.

A Tuning is required when at least one expanded Note Event has a Degree Pitch.
An empty Sequence or a sequence containing only valid Hertz pitches does not
require a Tuning merely for frequency resolution. A malformed explicit
Tuning reference remains invalid even when no Degree Pitch uses it. A Hertz
Pitch and a `gm_percussion` Pitch are never passed through Tuning.

A Performance Tempo Map is required to turn beat coordinates into absolute
time, including note positions and any Sequence Length needed to determine
render extent. A beat Placement also requires its explicitly named Placement
Tempo Map. A seconds or frame Placement has no such Placement-map dependency,
but beat-domain Sequence content may still require a Performance Map. The
empty-Sequence render extent and Placement result are defined in the Sequence
Renderer section; implementing them requires preserving a logical range that
current `render_with()`/`mix()` do not accept as a separate input.

Children's Sequence Definition defaults do not override the top-level
Sequence's resolved Tuning or Performance Tempo Map. A child Definition's
defaults apply when that Definition itself is the top-level rendered
Sequence. To use different tunings or tempos at once, use separate Sequence
Renderers and combine their Audio in the DSP graph.

### Meter and future tempo curves

Meter does not change the quarter-note beat unit. For example, one bar of 7/8
is `7/2` beats. No Meter Map or bar fields are included in these initial
definitions. A future Meter Map may support score display, bar editing,
meter changes, compound/irregular meter and beat grouping; it may be separate
from Tempo Map. Its storage and schema are not decided.

Tempo ramps and continuous curves are excluded. Future design may consider
interpolation of BPM by beat, seconds-per-beat by beat, or tempo by absolute
time, and their integration and Exactness implications. External programs may
generate a dense Tempo Change list; the base Tempo Map receives no curve-only
fields.

### Compatibility with existing `functone-seq`

The current `TempoMap` stores a Project-like sample rate, exact rational BPM
and ordered changes; it accepts negative change positions, rejects unordered
or duplicate positions, applies base BPM before the first change, integrates
piecewise Rational frame durations, maps beat zero to frame zero, and rounds
the final `frame_at()` result once to nearest-even. It is Exact. Pitch currently
uses the `Pitch::ScaleDegree(i64)` variant rather than a separate ScaleDegree
newtype. `Tuning`
stores f64 ratios, validates positive reference frequency and period greater
than one, validates a nonempty strictly ascending ratio list starting at one,
and classifies degree-to-Hertz evaluation as Pure. Equal divisions are
generated at Runtime with `powf`. `NoteEvent` already enforces positive
Duration and Gate, Gate no longer than Duration, finite amplitude, and
positive finite Hertz pitch. `NoteSequence::plan()` independently maps onset,
note end, and gate end through `frame_at()`.

Two API gaps remain; this design does not change them. First, `frame_at()`
returns rounded `FramePosition`, and `frames_between()` subtracts rounded
absolute endpoints. Neither exposes the unrounded Rational time/frame value
needed for arbitrary fractional Placement plus performance offset with one
final absolute rounding. A future API may expose checked unrounded Rational
frame coordinates without changing existing method semantics; any wider
intermediate type must also be designed because current Rational arithmetic
can overflow. Second, `NoteSequence::plan()` currently requires a `&Tuning`
even for an empty sequence or Hertz-only pitches. Supporting the Project rule
that Tuning is required only for Degree pitches may need an API that accepts
optional tuning or separates pitch resolution. `ScheduledNote` can represent
equal rounded start/end frames, but voice renderers may impose stricter
requirements. These are future API questions, not implemented changes.

### Project example

This Project excerpt combines an explicit equal-division Tuning, Tempo Map,
and musical Sequence. It contains no Voice Graph or Render Target and is not
renderable by itself. Sequence Renderer binding and use are specified later.

```json
{
  "format_version": 1,
  "settings": {
    "sample_rate": 48000
  },
  "defaults": {
    "tuning": "edo12",
    "tempo_map": "main"
  },
  "tunings": {
    "edo12": {
      "kind": "equal_divisions",
      "name": "12-TET",
      "reference_hz": 440.0,
      "reference_degree": "0",
      "period_ratio": {"kind":"rational","value":"2/1"},
      "divisions": 12
    }
  },
  "tempo_maps": {
    "main": {
      "base_bpm": "120/1",
      "changes": [
        {
          "at": "8/1",
          "bpm": "90/1"
        }
      ]
    }
  },
  "sequences": {
    "melody": {
      "length": "4/1",
      "notes": [
        {
          "id": "n1",
          "start": "0/1",
          "duration": "1/1",
          "gate": "3/4",
          "pitch": {"kind":"degree","value":"0"},
          "amplitude": 0.8
        }
      ],
      "instances": []
    }
  },
  "assets": {},
  "graphs": {},
  "targets": {}
}
```

The Tuning, Tempo Map, Time Position, and Sequence default decisions are
specified here. Sequence Renderer and Voice integration is specified in the
following section; the Runtime APIs needed to execute it remain future work.

## Sequence Renderer and Voice Graph Integration

### Role and Node shape

A Sequence Renderer is a Project-layer orchestration Node that joins an
instrument-independent Sequence Definition to an ordinary Graph Definition
used as a Voice. It resolves and expands musical data, creates a per-note
instance of the Voice Graph, places each resulting `PositionedAudio`, and
mixes the voices. It is not one DSP primitive and does not add musical types
to `functone-core` or DSP. Its output is one Audio port named `audio`.

The Node uses `kind: "sequence_renderer"`. Canonical field order is:
`kind`, `mode`, `name`, `description`, `sequence`, `placement`, `tuning`,
`tempo_map`, `tempo_origin`, `transpose`, `time_scale`, `amplitude_scale`,
`repeat`, `output_channels`, `voice`. `name` and `description` are optional.
`mode` is required and is explicitly `per_note` initially. Future modes such
as sequence-aware instruments may be added without changing the meaning of
this mode. `voice` is required. The Renderer’s Node ID is its key in the
containing Graph Definition’s `nodes` map.

`voice` is an object with canonical field order `graph`, `output`,
`arguments`, `inputs`. `graph` is a fixed Graph ID and `output` is a fixed
public Output Port ID; neither is a Binding. `arguments` and `inputs` bind
the Voice Graph’s public interface and canonical output emits both maps,
including when empty. The selected output must be Audio. Other Voice outputs
are not implicitly exposed. No conventional Parameter or Port names are
required, and the same Graph Definition remains usable by ordinary Graph
Instances, Render Targets and other Graph Definitions.

### Renderer settings and bindings

Renderer settings use Static Bindings, with only `literal` and `parameter`
forms. `parameter` refers lexically to a public Parameter of the containing
Graph Definition. `sequence_ref` and `time_position` are added to the semantic
Parameter Type vocabulary; `tuning_ref` and `tempo_map_ref` retain their
typed-reference semantics. Binding destinations are:

| Renderer field | Parameter Type |
| --- | --- |
| `sequence` | `sequence_ref` |
| `placement` | `time_position` |
| `tuning` | `tuning_ref` |
| `tempo_map` | `tempo_map_ref` |
| `tempo_origin` | `rational` |
| `transpose` | `i64` |
| `time_scale` | `rational` |
| `amplitude_scale` | `f64` |
| `repeat` | `u32` |
| `output_channels` | `u32` |

`sequence`, `placement`, `transpose`, `time_scale`, `amplitude_scale`,
`repeat`, and `output_channels` are required for a renderable Renderer;
`mode` and `voice` are required structural configuration. The five settings
with fixed defaults are `placement` at frame 0, `transpose` 0, `time_scale`
1/1, `amplitude_scale` 1.0, and `repeat` 1. When one of those five fields is
omitted from input JSON, a Reader normalizes it to the corresponding typed
literal Binding in the Model. They are non-optional in the Model and canonical
output always emits their retained Binding. These defaults are not deferred
until execution. `sequence` and `output_channels` have no fixed default;
their omission may be retained as a saveable semantic incompleteness, but a
dependent render requires them. `output_channels` must be a positive u32;
zero is a Semantic Error. It is never inferred, including for an empty
Sequence or from Voice channels.
`tuning`, `tempo_map`, and `tempo_origin` may be omitted and resolve under the
previously specified Sequence/Project defaults and Tempo Origin rules. A
context-dependent result is not written back into Project data. An invalid
explicit Binding or reference never falls back to a fixed default or
inherited value, and invalid explicit values are not replaced by normalization.
JSON `null` is not treated as omission: nullable fields are not introduced for
this contract, and `null` in an optional or required Renderer field is a
Structural Error.

The Renderer’s `transpose`, `time_scale`, `amplitude_scale` and `repeat`
apply to the top-level Sequence as the outermost Sequence Instance transform,
using the same checked Rational/i64 arithmetic, inner-to-outer f64
multiplication order, and finite-repeat rules already specified for child
instances. The logical extent is `SequenceLength × time_scale × repeat`.
Neither this extent nor repeat boundaries crop Notes or Voice audio.

### Note field and Gate bindings

`note_field` may be specified directly as a Static Binding only in the
`arguments` of a Sequence Renderer Voice. Its type must exactly match the
destination Voice Graph Parameter. This direct-argument rule does not make a
Note Field available in an ordinary Graph Instance, a Voice Graph's own
internal bindings, a Primitive Parameter, a Graph Output, a Target, or a Graph
Parameter Default.

There is one separate nested use: a `note_field` may be the Static Binding
inside a `constant` Signal Binding in that Voice's `inputs`. A Constant always
expects `f64`, so only `frequency_hz` and `amplitude` are allowed there;
`duration_frames`, `gate_frames`, and `start_frame` do not convert to `f64`.
This nested Constant exception does not enable direct Note Field use inside
the Voice Graph. Initially supported fields are:

| `field` | Type | Meaning |
| --- | --- | --- |
| `frequency_hz` | `f64` | Resolved positive frequency |
| `amplitude` | `f64` | Note amplitude after all hierarchy and Renderer amplitude scales |
| `duration_frames` | `frame_count` | `note_end_frame - start_frame` |
| `gate_frames` | `frame_count` | `gate_end_frame - start_frame` |
| `start_frame` | `frame_position` | Absolute onset on the common frame timeline |
| `gm_percussion_note_number` | `u32` | Current Note's GM percussion number; valid only for a `gm_percussion` Pitch |

No numeric conversion is implicit. An allowed `f64` Note Field inside an
explicit Voice Input `constant` Signal Binding becomes a constant Control.
Note ID, pitch provenance, repeat indices and expanded-note ordinal are
retained as provenance/diagnostic information, not exposed to Voice bindings
initially.

`note_gate` is a separate Signal Binding, available only in the same
current-Note Voice input context. It produces a Control whose value at
Voice-local integer frame `f`
is 0 when `f < 0`, 1 when `0 <= f < gate_frames`, and 0 when
`f >= gate_frames`; the interval is half-open and a zero-frame Gate is all
zero. It does not synthesize an envelope. The Voice Graph decides how to use
the Gate. The exact bounded-size Step-curve representation, including
`gate_frames` above the signed coordinate maximum, is specified in the
Control Signal section. The current Control API can express it on its signed
`FramePosition` query domain; an allocation-free dedicated variant is only a
future optimization if profiling warrants it.

### Voice inputs and time coordinates

Voice `arguments` accept `literal`, `parameter`, and `note_field`; a
`parameter` refers to the Renderer’s containing Graph Definition, not to the
Voice Graph or an ancestor. Voice Graph Defaults and constraints still
resolve normally. Voice `inputs` accept `node_output`, `graph_input`,
`constant`, and `note_gate`. The first two reference signals in the
Renderer’s containing Graph Definition. Signal kinds and Analysis subtypes
must exactly match Voice public Input Ports. There is no dynamic or
variadic public Graph input.

External Audio, Control and Analysis signals are passed in Voice-local time
coordinates without shifting them to each Note onset. Reusing one changing
Control for several notes therefore supplies the same local-frame values to
each Voice. Existing signal positions/ranges are not rewritten. A future
explicit mapping may be needed for a Voice that wants common-timeline-aligned
external signals.

The Voice Graph renders with its own local onset at frame zero. Its returned
`PositionedAudio` may start before zero or extend past Gate/Duration. Its
absolute start is checked `start_frame + voice_audio.start`; no clipping,
zero-origin clamp, or Duration/Gate crop occurs. The selected Voice output
must have exactly `output_channels`; no channel duplication, truncation,
fold-down, or inference from the first Voice is performed. Empty Sequences
still have the explicit output channel count. Mix uses existing ordered Q4.28
Mix Matrix summation, preserving hierarchy-expansion order. No polyphony
normalization, automatic amplitude gain, limiter, or automatic panning is
added. The Early CLI explicitly applies authored Note Pan in a two-channel
Sequence Renderer after each Mono Voice render, using the same equal-power
Q4.28 matrix as `pan_mono`; stereo Voice outputs pass through only when Note
Pan is absent. A one-channel Renderer rejects Note Pan.

### Output extent and empty Sequences

The output extent is the smallest contiguous half-open frame interval
covering both the transformed Sequence’s logical placement extent and all
placed Voice audio. Uncovered frames in that interval are silence. This
preserves leading/trailing rests, negative beat events, notes outside
Sequence Length, pre-onset Voice audio and release tails, without padding
from global frame zero to the output start. A positive logical extent with
no Notes yields positioned silence. If logical extent and all Voice buffers
have zero length, the intended result is zero-frame Audio at the Placement
position, with `output_channels` channels. Existing `mix()` drops empty
inputs when choosing range and returns all-empty output at frame zero, so it
cannot alone implement this rule. The render orchestrator must preserve the
logical range explicitly or the Mix/runtime API must be extended. Empty
sequence behavior in current `NoteSequence::render_with()` is likewise a
zero-frame result at frame 0 and does not retain a requested Placement or
logical Sequence Length.

### Resolution, expansion and Runtime execution

The intended pipeline is: resolve Renderer Static Bindings and typed
references; resolve Tuning, Placement Tempo Map, Performance Tempo Map and
Tempo Origin using the existing precedence; flatten hierarchical sequence
transforms; resolve pitch and absolute onset/note-end/gate-end frame
coordinates; construct a resolved-note intermediate; bind each Note’s
attributes/signals to a Voice Graph instance; expand each Voice into the
existing typed Runtime DAG; render selected Audio output; position the Voice
audio; and mix in deterministic expansion order. The resolved notes are
execution intermediates, not duplicate Project JSON. The same resolved-note
foundation may later serve sequence-aware instruments.

Existing `NoteSequence::plan()` and `render_with()` provide a strong baseline:
they preserve NoteSequence order, resolve each absolute onset/end/gate-end
independently, call one Voice renderer per plan, accept negative relative
PositionedAudio, check absolute start addition, require matching output
channels, and propagate the weakest pitch/Voice reproducibility class.
The current API requires a Tuning even for empty or Hertz-only sequences,
does not encode Project hierarchy, Renderer Placement, Tempo Origin or
logical extent, and empty rendering returns frame-zero empty audio. The
current `mix()` retains the union of nonempty input ranges and sums in input
order, but does not retain a separate silence-only logical interval. These
are integration gaps, not reasons to change existing API semantics in this
design step. A Project-layer orchestrator and/or additive sequence/runtime
APIs may be needed; no single flat DSP DAG operation is presumed to cover
all orchestration.

The existing Step envelope can express `note_gate` exactly with at most three
points across the full signed `FramePosition` domain, including larger u64
Gate durations; no per-frame sample array or dedicated semantic variant is
needed. A dedicated lazy representation could avoid a small point-vector
allocation, but is optional and would need hash/cache integration if profiling
later justifies it. Positioning may be performed by the sequence
orchestration layer using
`PositionedAudio` and Mix, or by explicit Runtime operations; that choice is
not fixed here.

### Cache and reproducibility

Voice Graph Instance identity is independent per Note, while reuse of
calculated output follows the existing Render Key/cache rules. The Voice
Render Key depends on its module/implementation identity, resolved static
arguments, effective input hashes, necessary render context and environment,
and selected output as required by the existing contract. Do not add the
whole Sequence hash, Note/Instance IDs, Instance Path, repeat ordinal,
unused Note fields or placement merely as provenance. Any field actually
bound into a Voice (including absolute `start_frame`) is an effective input
and must affect the key. Frame placement itself occurs after Voice render
and does not invalidate otherwise reusable Voice PCM. Thus changing one
Note need not evict unrelated Voice results; returning to an earlier
effective input can reuse a retained entry. Impure operations remain
uncacheable under the existing policy. Shared Definition identity alone does
not establish cache sharing.

No per-note random seed is derived from IDs, path, ordinal, repeat or onset.
An explicit seed is passed unchanged. A future deterministic rule for
distinct per-note seeds is separate work; Impure processing gains no
determinism or cacheability guarantee from this design.

Sequence expansion and rational tempo mapping are Exact where their existing
checked integer/rational contracts apply; Degree-to-frequency resolution is
Pure; direct Hertz resolution follows the existing Exact planning
classification; Voice processing and Mix propagate their existing classes.
The combined result takes the weakest applicable class. Amplitude scaling
uses the specified ordered f64 multiplication; implementation must classify
the resulting pipeline consistently with existing reproducibility rules and
must not claim Exact solely because the rest of scheduling uses integers.
Resolved frequencies/values must not lose the classification that produced
them before the final effective classification is assigned.

### Limits, validation and future modes

The renderer must diagnose invalid/missing Sequence, Graph or Audio output
references; unknown mode; invalid binding context/type; unresolved required
arguments/inputs; nonpositive output channels; channel mismatch; invalid
Tuning/Tempo/Placement context; coordinate overflow; invalid zero-frame
Voice constraints; recursive definitions; nested Sequence Renderer in a
per-note Voice dependency closure; and runtime resource-limit failures. A
per-note Voice may not contain a Sequence Renderer, directly or through a
referenced Graph. Other Graphs may contain multiple Sequence Renderers and
compose them as ordinary Graph Instances. Definition recursion and signal
cycles are retained as semantic Project errors, but prohibit lowering and
rendering of dependent Outputs.

Runtime limits should cover expanded Notes, Voice instances, Runtime Nodes,
output frames/channels, silent-range allocation and compute/memory. Limits
must fail explicitly, never silently omit voices or frames. Exact values and
preflight strategy remain implementation decisions. Sequence-aware
instruments, cross-note state, checkpoints and state-aware cache granularity
remain future work; `per_note` does not constrain those later modes.

### JSON illustration

This schematic example shows a one-channel sine Voice Graph and a Renderer
binding Note fields to its public interface. The Primitive Operation
contracts are specified in [OPERATION_CATALOG.md](OPERATION_CATALOG.md);
this remains a partial example because the referenced definitions are omitted.

```json
{
  "kind": "sequence_renderer",
  "mode": "per_note",
  "sequence": {"kind":"literal","value":"melody"},
  "placement": {
    "kind":"literal",
    "value":{"kind":"frame","value":"0"}
  },
  "tuning": {"kind":"literal","value":"edo12"},
  "tempo_map": {"kind":"literal","value":"main"},
  "tempo_origin": {"kind":"literal","value":"0/1"},
  "transpose": {"kind":"literal","value":"0"},
  "time_scale": {"kind":"literal","value":"1/1"},
  "amplitude_scale": {"kind":"literal","value":1.0},
  "repeat": {"kind":"literal","value":1},
  "output_channels": {"kind":"literal","value":1},
  "voice": {
    "graph":"sine_voice",
    "output":"audio",
    "arguments": {"frames":{"kind":"note_field","field":"duration_frames"}},
    "inputs": {
      "amplitude": {
        "kind":"constant",
        "value":{"kind":"note_field","field":"amplitude"}
      },
      "frequency": {
        "kind":"constant",
        "value":{"kind":"note_field","field":"frequency_hz"}
      },
      "gate":{"kind":"note_gate"}
    }
  }
}
```

This is not a complete project example: the referenced Sequence, Tuning,
Tempo Map, Voice Graph and the containing Graph Definition must exist. It
does not establish any implicit operation port names. Sequence Renderer,
note-field/gate execution, positioned orchestration and Runtime expansion are
specified as design only and have not been implemented.

## Control Signal Definition

### Model and reuse

Control is a scalar, typed signal over the frame-based execution coordinate,
not an automation-only subsystem. The Project stores a static Control
Definition; Runtime uses the existing `ControlSignal`. Audio-like
multichannel Control is not introduced. There is no root `controls` map:
Control is produced by ordinary Primitive Nodes and reused/composed through
Graph Definitions, Graph Instances, Parameters, and typed Ports.

The built-in Parameter Type is `builtin/control_definition`, represented by
the JSON object `{"kind":"builtin","name":"control_definition"}`. A
Control Definition is plain structured data bound as a whole by the existing
Static Binding forms; its interior is not
recursively interpreted as Bindings and supports no expression evaluation.
Its tagged variants have fixed field order with `kind` first:

| `kind` | Fields, in canonical order | Runtime behavior |
| --- | --- | --- |
| `constant` | `kind`, `value` | Finite f64 returned at every frame |
| `curve` | `kind`, `time`, `points` | Frame-positioned Envelope; endpoint values are held outside its points |
| `samples` | `kind`, `start`, `values` | Per-frame values on a half-open range; zero outside |

The Project Operation is `control_source`, with a required `definition`
Parameter of type `builtin/control_definition`, no inputs, and one Control
output named `control`. This is the Project catalog contract, independent of
Rust variants and cache module IDs. It maps to existing
`AudioOp::ControlSource(ControlSignal)`, which has zero inputs, one output,
produces `PortType::Control`, hashes the Control's canonical content as
parameters, and uses the Control's intrinsic reproducibility. Existing
control-source caching therefore differentiates changed Control content
through that canonical hash, without making Project JSON bytes the Render
Key. Its parameter, default policy and Port mapping are specified in
[OPERATION_CATALOG.md](OPERATION_CATALOG.md); the Rust catalog remains future
implementation work.

### Constant and Constant Signal Binding

A `constant` Control Definition has required `value: f64`, which is finite.
It has no finite start or length and returns the same value at all frame
positions. This is distinct from the `constant` Signal Binding: in a
Control Definition the value is a direct f64 literal; in a Signal Binding it
is a Static Binding that resolves to f64. The Signal Binding creates a
Constant Control directly and does not require a `control_source` Node.
Normalization never converts one Project form into the other, even though
both may lower to equivalent Runtime Control Signals.

```json
{
  "kind":"primitive",
  "op":"control_source",
  "parameters":{
    "definition":{
      "kind":"literal",
      "value":{"kind":"constant","value":440.0}
    }
  },
  "inputs":{}
}
```

### Curve and Control Point

A `curve` has required `time` and nonempty ordered `points`. Points have
required fields in canonical order `at`, `value`, `interpolation`; there is
no persistent point ID. `value` is a finite f64 and `interpolation` is
`step` or `linear`. Positions must be strictly increasing; duplicates are
invalid. A point's interpolation applies from that point toward the next:
Step holds its value until the next point; Linear interpolates between the
two values and the next point's own value is used at its position. Step and
Linear segments may coexist. The final point retains its explicitly stored
interpolation even though it has no following segment. No sorting, merging,
or final-point rewriting occurs during normalization.

Before the first point, the first value is held; after the last, the last is
held. A single-point Curve is valid and constant over all frame positions.
Curve has no finite signal length and no configurable extrapolation fields.
This differs from Constant only in its stored representation/hash and from
Samples in its endpoint-hold behavior.

`time` selects one coordinate system for the entire Curve:

| `time` | Object | `at` representation | Resolution |
| --- | --- | --- | --- |
| Frame | `{"kind":"frame"}` | signed i64 decimal string | Direct frame coordinate at the Project sample rate |
| Seconds | `{"kind":"seconds"}` | Rational seconds string | Convert each absolute point position using `roundEven(seconds × sample_rate)` |
| Beat | `{"kind":"beat","tempo_map":"main"}` | Rational beat string | Requires the explicit Tempo Map; map beat zero is time/frame zero and each absolute point is mapped using existing TempoMap rules |

All forms allow negative positions. Beat Curves require an explicit valid
Tempo Map reference; they do not inherit Project defaults, Sequence Renderer
tempo, or its Performance Tempo Map. Curve placement/origin is not added.
Within a Sequence Renderer Voice, the curve runs in that Voice's local frame
coordinate. Renderer Placement and Tempo Origin are not applied implicitly.
External signals retain the Voice-local semantics specified above.

Frame example:

```json
{
  "kind":"curve",
  "time":{"kind":"frame"},
  "points":[
    {"at":"0","value":0.0,"interpolation":"linear"},
    {"at":"48000","value":1.0,"interpolation":"step"}
  ]
}
```

Seconds example:

```json
{
  "kind":"curve",
  "time":{"kind":"seconds"},
  "points":[
    {"at":"0/1","value":0.0,"interpolation":"linear"},
    {"at":"1/1","value":1.0,"interpolation":"step"}
  ]
}
```

Seconds and Beat positions are converted to integer frame coordinates
before evaluating Runtime interpolation. Thus Linear always means linear
with respect to frames/time, not linear in beat coordinates. With tempo
changes, the values at beat 0, 2 and 4 described by points `(0,0)` and
`(4,1)` under 120 BPM for beats 0–2 and 60 BPM for beats 2–4 are 0, about
1/3, and 1 respectively at those frame positions; beat-linear interpolation
would yield 1/2 at beat 2 and is not this format's meaning. Supporting
beat-domain interpolation later requires a distinct explicit semantic and
must not redefine `linear` silently.

Map each absolute point position independently to a frame using exact
Rational time conversion and nearest-even rounding; do not use f64 for time
positions or round intervals cumulatively. If conversion causes distinct
valid Project points to collide or cease to be strictly increasing, Runtime
conversion fails. It does not select, average, shift, or delete points.
Such a Curve remains saveable and is not rewritten with rounded positions.
Interpolation of the resulting frame-based Envelope retains the existing
DSP f64 calculation and reproducibility classification.

```json
{
  "kind":"curve",
  "time":{"kind":"beat","tempo_map":"main"},
  "points":[
    {"at":"0/1","value":0.0,"interpolation":"linear"},
    {"at":"4/1","value":1.0,"interpolation":"step"}
  ]
}
```

### Samples

A `samples` Control Definition has required `start` as signed i64 decimal
string and required ordered `values` as a finite-f64 array. Each element is
the Control value at one consecutive frame using the Project sample rate;
Samples are frame-based only and have no separate time or sample-rate field.
Negative starts and an empty array are valid. Its half-open stored range is
`[start, start + values.len())`; outside it, the existing Runtime returns
0.0. Empty Samples return 0.0 everywhere but remain `samples` in canonical
Project JSON, not rewritten to Constant 0.0. No resampling occurs if Project
sample rate changes. Checked range arithmetic and Runtime allocation limits
must be applied before construction.

```json
{
  "kind":"samples",
  "start":"-2",
  "values":[0.0,0.25,0.5,1.0,0.5,0.25,0.0]
}
```

Small Samples arrays are allowed in JSON. Large control data may later use
external Assets, but no Control Asset kind or binary encoding is specified
now. User-authored Definitions, external Control Assets, DSP-generated or
Analysis-derived Runtime Signals, and cached Signals are distinct; generated
Runtime data is never written back implicitly. Resource ceilings are Runtime
policy rather than semantic limits in this schema.

### Parameter reuse, value range and operations

A Graph Definition may expose a `control_definition` Parameter with a direct
Control Definition default. A `control_source.definition` may bind to that
Parameter, allowing callers to replace the whole definition while reusing
the graph. Individual point positions/values or aggregate fields cannot be
bound separately. Control has no universal unit or `[0,1]` range; meaning
and operation-specific constraints come from the consuming Port and
Operation. All authored values must be finite. A finite input does not
guarantee every later interpolation or DSP result remains finite; existing
Runtime validation remains authoritative.

No ADSR, LFO, arithmetic, clamping, or arbitrary algorithm is embedded in
Control Definition. Such features, if added, are ordinary Control-in/Control-
out DSP operations. Candidate future operations include Control Add,
Multiply, Clamp, LFO, ADSR, Shift, Smooth and Noise, but no IDs or schemas are
decided here. Static Parameter expression evaluation remains separate from
signal processing.

### `note_gate` compatibility

The `note_gate` Signal Binding defined for Sequence Renderer Voices remains
an implicit Runtime signal and is never serialized as a Curve. It can be
represented exactly over the existing signed `FramePosition` query domain
with at most three Step points and constant-size storage. For `gate_frames`
from 1 through `i64::MAX`, use `(at=-1,value=0)`, `(at=0,value=1)`, and
`(at=gate_frames,value=0)`. This gives zero before onset, one on the
half-open Gate interval, and zero at/after Gate. For zero frames, use
Constant 0. For `gate_frames > i64::MAX`, every representable nonnegative
`FramePosition` is still before the Gate end, so use the first two points
and a final `(at=i64::MAX,value=1)` plateau. Curves hold endpoints, so this
matches the required function on every representable frame. Three points
are O(1) per Voice rather than a per-frame array. A dedicated lazy Gate
variant is therefore not required for semantic coverage; it remains an
optional allocation optimization if later profiling justifies it. Step
curves classify Exact under the current implementation.

### Hashes, reproducibility and normalization

Runtime Control Content Hash is the existing versioned SHA-256 encoding,
with distinct tags for Constant, Curve and Samples. It includes f64 bit
patterns (therefore signed zero), Curve point order, each point's frame,
value and interpolation—including the final point's interpolation—and
Samples start, length and ordered values. Thus equal mathematical functions
expressed as Constant, Curve, or Samples can have different hashes, and
single-point/final interpolation representation remains significant to the
existing hash and class behavior. No equivalence normalization is added.
`control_source` incorporates the Runtime Control hash into its existing
Render Key parameters. Project whitespace, IDs, names and authored
seconds/beat representation are not themselves cache identity; if tempo,
sample rate or conversion changes the resulting Runtime signal, its Content
Hash changes accordingly.

Preserve current classifications: Constant and Samples are Exact; a Curve
whose every stored interpolation is Step is Exact; any Linear interpolation
stored in the Curve makes it Pure (including the last point's field, even
though it has no following segment). Mapping Rational Seconds/Beat point
positions to frames is Exact; the resulting curve's class follows its
interpolation. No class or existing Content Hash/Render Key encoding is
changed here.

Canonical output preserves the chosen `constant`/`curve`/`samples` form,
time kind, control point order, final interpolation, sample order, signed
zero and finite-f64 round trips. It does not sort or merge points, convert
time kinds, write rounded positions back, resolve a Parameter into its
literal, resample values, or persist Runtime Signals/hashes. Structural
validation, Runtime convertibility, and renderability remain distinct; a
structurally valid Curve may be unrenderable at a given sample rate or Tempo
Map due to point collisions. Structured diagnostics for malformed kinds,
values, ordering, missing Tempo Maps, conversion overflow/collisions and
resource limits follow the existing diagnostics policy.

## Asset Definition, resolution and audio operations

### Asset Definition and identity

An Asset is a declared external input to a Project. Its logical identity,
location, source bytes, decoded Runtime value, use/placement, render result and
cache are separate concerns. Asset Definitions live in the root `assets`
map, keyed by the persistent Asset ID; the ID is not repeated in the value.
The initial Definition has the following fixed canonical field order:

1. `kind` — required; initially only `audio`.
2. `name` — optional display string.
3. `description` — optional string.
4. `path` — required Project-relative path.
5. `format` — required format tag; initially `wav` for audio.
6. `file_hash` — optional expected hash of the source file bytes.

For example:

```json
{
  "kind": "audio",
  "name": "Kick Drum",
  "description": "Recorded acoustic bass drum",
  "path": "assets/drums/kick.wav",
  "format": "wav",
  "file_hash": "sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
}
```

The hash above is illustrative. Asset IDs follow the existing logical-ID
grammar and are independent of file names, paths and hashes. Multiple IDs may
refer to the same path or identical content; identical content may also be
present at distinct paths. Moving or renaming a file need not change graph
references when the Asset ID remains stable. Names, descriptions, IDs and
paths are not unconditional DSP Render Key inputs.

The Project-owned `AssetDefinition` represents this flat tagged structure as
an `Audio` variant with `name`, `description`, `AssetPath`, `AudioAssetFormat`
and optional `FileHash` fields. `AudioAssetFormat::Wav` supplies the fixed
`"wav"` tag; `AssetDefinition::kind_name()` supplies `"audio"`. These Model
values do not introduce a JSON `kind` field or change the canonical order
above. The Asset ID remains the outer map key. The constructor requires the
path and format and initializes only the three optional fields to `None`.
Metadata is retained as authored, including empty strings and whitespace.
The Model does not infer format from the extension, access files, or compare
the declared format/hash with file contents. Path replacement preserves an
explicit `file_hash` unless the caller edits it directly.

### Path and resolver boundary

`path` is a portable logical path relative to the Project root, with `/` as
the only separator and grammar `Component ( "/" Component )*`. `AssetPath`
performs this structural check in `functone-project` without OS APIs. It
rejects, in order, empty input, NUL, ASCII backslash, leading slash, a leading
drive prefix `[A-Za-z]:` (absolute or relative), a leading URI scheme
`[A-Za-z][A-Za-z0-9+.-]*:` whether or not followed by `//`, leading ASCII
`~`, the first empty/`.`/`..` component, then recognized environment-variable
forms anywhere in the path:
`$NAME`, `${NAME}`, or `%NAME%`, where `NAME` matches
`[A-Za-z_][A-Za-z0-9_]*`. A drive prefix takes precedence over a URI scheme;
colons elsewhere are allowed. UNC-like leading slash paths are rejected as
absolute. This precedence determines the structural `AssetPathError` when an
input has more than one problem.
Only those three environment-variable forms are recognized; this is not a
shell-expansion parser. For example, `$100`, `${}`, `%VAR-NAME%`, and
`${HOME:-default}` are literal path text and remain unchanged.

Valid path text is retained exactly: Unicode, whitespace, non-NUL control
characters, percent escapes, case, and Unicode normalization form are not
changed. There is no extension check or Model-specific length/component cap.
OS-specific reserved names and characters are not rejected by this portable
grammar; Portability diagnostics may report incompatibilities separately. An
`assets/` directory is conventional but not required. These lexical rules do
not grant filesystem access or prove containment.

A future Resolver must not expand home directories or environment variables,
or decode URL percent escapes into different components. It must safely
interpret each component under host rules (including Windows drive syntax,
reserved names, and alternate data streams), confine access to the Project
root, and account for symlink traversal and check/use races. Checking only a
canonicalized path before later opening is not a complete safety guarantee.
When a File Hash is checked, the bytes verified must be the same bytes passed
to decoding. Asset retrieval, hash verification, decoding and Runtime-data
construction belong to a host-side resolver boundary, not `functone-core` or
DSP. The Project model does not depend on OS filesystem APIs, Git/Git LFS,
browser File API, OPFS, IndexedDB, HTTP or other network clients. MP2d adds a
narrow native Early CLI resolver for Sequence one-shot placements; it reads a
bounded Project-relative WAV path, verifies an optional SHA-256, and decodes
the same byte vector. General Asset resolution, arbitrary `audio_source` and
`asset_sampler` lowering, cross-rate sampling, and portable file access remain
M5.2+ work; resolver traits, sync/async behavior, streaming and buffer
ownership remain undecided.

### File Hash and decoded audio identity

`file_hash`, when present, is the expected SHA-256 digest of the complete raw
file byte sequence, with no Functone-specific prefix in the bytes being
hashed. Its text input is exactly `sha256:` (case-sensitive lowercase prefix)
followed by 64 ASCII hexadecimal digits; hex digits may be upper- or
lowercase. Canonical output is always `sha256:` plus 64 lowercase digits,
exactly 71 ASCII bytes. The Project Model stores the 32 digest bytes and does
not calculate SHA-256 or inspect a file. The value is compatible with an
ordinary `sha256sum` of the same bytes and is not a signature or proof of
authorship. The field is optional; omission means use the content resolved for
this render and does not mean “unknown forever”. The resolver may calculate
the actual hash, but canonical save never inserts or updates it implicitly.
If an expected hash is present and does not match, every dependent render
fails. The resolver must not ignore/update the hash, substitute silence, or
let a prior render cache bypass this check. Explicit Asset-management
operations to inspect, pin, update or clear a hash are M5.3 work.

File Hash (source bytes), decoded `AudioHash`, `PositionedAudio`, and DSP
Render Key are distinct. The existing `AudioHash` is a versioned SHA-256 over
sample rate, channel count, frame count and planar Q4.28 sample words; it does
not hash WAV metadata or timeline position. `positioned_hash` additionally
hashes the start frame. Thus a WAV metadata edit may change File Hash while
leaving decoded AudioHash unchanged; equal decoded samples at equal rate and
shape can share the existing audio identity even if encoded differently.
The Source operation's existing Render Key uses positioned audio identity and
its operation parameters; the general Render Key also carries sample rate.
Asset IDs, paths, display metadata and File Hash are not added unconditionally
to DSP keys. Existing hash encodings and cache rules do not change.

In one render, a resolved Asset's bytes are fixed: the exact byte sequence
checked against `file_hash` must also be decoded and used. Re-reading a mutable
path between checking and decoding must not mix versions. This does not promise
an atomic snapshot across different Asset files. Missing Assets are valid in
an editable Project, but a target that depends on one cannot render; unrelated
missing Assets do not block a target. A Git LFS pointer without its materialized
content is not audio and must not be decoded as WAV. Resolver/CLI LFS detection
is future work; the Project format has no Git or LFS-specific fields.

### Initial Audio Asset format

The only initially supported `audio` format is `wav`. The existing core byte
decoder accepts RIFF/WAVE integer PCM16 and PCM24, with positive sample rate
and channel count, and decodes interleaved file samples into planar Q4.28
buffers. PCM16 conversion is exact left shift by 13; PCM24 conversion is exact
sign-extended integer multiplication by 32. The decoder does not accept WAV
Float32, PCM32, RF64 or compressed audio. FLAC, AIFF, MP3, AAC and Opus are
future candidates; no external decoder such as FFmpeg is required by the
initial format. The declared `format` selects the decoder and is checked
against actual content; extension alone does not select it.

Asset Definitions do not duplicate sample rate, channels, frame count, PCM
encoding/bit depth or duration; those facts come from inspected/decoded bytes.
The current `inspect_wav` path uses the decoder and is not a header-only
metadata cache. Any UI metadata cache is derived data, never authoritative.
File acquisition remains outside the decoder, which accepts bytes. Native CLI
currently performs filesystem reads; the portable core does not.

### `asset_ref` and `audio_source`

The semantic Parameter Type `{"kind":"asset_ref"}` is a typed logical Asset
ID; its value is a JSON string ID, never a path. It is used through ordinary
Static Bindings, and the referenced Definition's kind is validated against
the consuming operation.

Project operation `audio_source` has no input ports and one `audio` Audio
output. Its static Parameters are `asset` (`asset_ref`) and `placement`
(`time_position`). `asset` must resolve to an Audio Asset for rendering; a
missing or wrong-kind reference is a savable semantic error that blocks
dependent rendering. `placement` has a fixed default of frame position zero
and otherwise follows the established
Frame/Seconds/Beat Time Position rules, including negative positions and
nearest-even conversion. Placement identifies where the asset's first sample
lands; it does not time-stretch the asset to tempo. Asset Definition itself
has no placement, so multiple source nodes can use the same decoded Asset at
independent positions.

The existing Project graph receives an in-memory positioned source, which
then lowers to `AudioOp::Source`/`SourceWithReproducibility`; file I/O is not
added to DSP. Ordinary Project Graph audio, including `audio_source` output,
uses `settings.sample_rate`. Initially an `audio_source` Asset must have that
same sample rate. Mismatch is an error; there is no implicit resampling,
rate reinterpretation, speed change or pitch shift. Explicit sampling is a
separate operation. Port Types remain independent of channel count/rate, and
the source retains the asset's channel count. The fixed frame-zero placement
default is emitted as a literal Static Binding in canonical output.

One Asset can be used at multiple placements. The `audio_source` and
`mix_matrix` operation names, Parameters and ports in this illustration follow
the initial Operation Catalog:

```json
{
  "format_version": 1,
  "settings": {
    "sample_rate": 48000
  },
  "tunings": {},
  "tempo_maps": {
    "main": {
      "base_bpm": "120/1",
      "changes": []
    }
  },
  "sequences": {},
  "assets": {
    "guitar": {
      "kind": "audio",
      "name": "Guitar Recording",
      "path": "assets/guitar.wav",
      "format": "wav"
    }
  },
  "graphs": {
    "song": {
      "parameters": {},
      "inputs": {},
      "nodes": {
        "guitar_a": {
          "kind": "primitive",
          "op": "audio_source",
          "parameters": {
            "asset": {
              "kind": "literal",
              "value": "guitar"
            },
            "placement": {
              "kind": "literal",
              "value": {
                "kind": "frame",
                "value": "0"
              }
            }
          },
          "inputs": {}
        },
        "guitar_b": {
          "kind": "primitive",
          "op": "audio_source",
          "parameters": {
            "asset": {
              "kind": "literal",
              "value": "guitar"
            },
            "placement": {
              "kind": "literal",
              "value": {
                "kind": "beat",
                "tempo_map": "main",
                "value": "8/1"
              }
            }
          },
          "inputs": {}
        },
        "mix": {
          "kind": "primitive",
          "op": "mix_matrix",
          "parameters": {
            "matrix": {
              "kind": "literal",
              "value": [[1.0, 1.0]]
            }
          },
          "inputs": {
            "audio": [
              {
                "kind": "node_output",
                "node": "guitar_a",
                "port": "audio"
              },
              {
                "kind": "node_output",
                "node": "guitar_b",
                "port": "audio"
              }
            ]
          }
        }
      },
      "outputs": {
        "audio": {
          "type": {
            "kind": "audio"
          },
          "source": {
            "kind": "node_output",
            "node": "mix",
            "port": "audio"
          }
        }
      }
    }
  },
  "targets": {}
}
```

### MP2d Early CLI one-shot Sequence placements

MP2d adds a deliberately narrow Early CLI rendering projection that uses the
existing root Asset map and Sequence timing without requiring a pitch-bearing
Note. A Sequence may contain an additive `samples` array. Each item has the
required Asset ID and Rational quarter-note `start` only:

```json
"sequences": {
  "hits": {
    "length": "4/1",
    "notes": [],
    "samples": [
      { "asset": "cymbal", "start": "1/2" },
      { "asset": "cymbal", "start": "5/2" }
    ],
    "instances": []
  }
},
"graphs": {
  "main": {
    "nodes": {
      "samples": { "kind": "sample_renderer", "sequence": "hits" }
    }
  }
}
```

The normal Project fields, selected Graph Outputs, and other required
definitions are omitted here for clarity. `sample_renderer` is a separate
Graph source Node; it renders only that Sequence's Sample events. A normal
`sequence_renderer` may render Note events from the same Sequence. This keeps
samples free of placeholder Pitch, Duration, Gate, Voice, or Tuning. Samples
may share a Sequence with Notes, use the same Asset at many positions, overlap,
or expand through finite child Sequence Instances and repeats.

At render time, beat positions are mapped with the selected Tempo Map's
existing `TempoMap::frame_at`, including nearest-even rounding. Instance
`start`, `time_scale`, `repeat`, and `amplitude_scale` follow the current
Sequence expansion rules. `time_scale` changes onset spacing only; the WAV
plays at its native frame rate and is never pitch-shifted or time-stretched.
The entire decoded file plays. Its end may extend past Sequence logical length;
neither Note Gate nor Sequence length truncates it. Any frame overflow,
negative expanded onset, unsupported channel mixture within one renderer, or
Resource Profile excess is rejected before audio rendering. Simultaneous
placements use the existing planar Q4.28 Mix operation and its ties-to-even
sum quantization. Graph Gain and Mix Matrix remain the level and channel
mapping controls.

The Early CLI resolver anchors `AssetPath` to the Project file's containing
directory, checks the canonical resolved file remains under that Project
directory, reads each referenced Asset once per invocation within a 64 MiB
aggregate encoded-file limit, and verifies `file_hash` over those same bytes
before decoding. Omitted `file_hash` means the resolved file is used for this
render without modifying the Project; decoded PCM content, not path or Asset
ID, determines the Runtime source audio identity. Decoded unique Asset
channel-frames, repeated placement buffers, renderer extents, and Graph
intermediates are included in the existing channel-frame Resource bound.

MP2d accepts only the existing core decoder's RIFF/WAVE integer PCM16 and
PCM24, Mono or Stereo, with sample rate exactly equal to Project settings.
Missing files, hash mismatch, malformed/unsupported WAV, rate mismatch and
unsupported channels are explicit errors; atomic output publication preserves
an existing output on failure. Decoded PCM uses the existing one-shot
`AudioOp::Sampler` with equal source/output rates, full range, linear
interpolation and One Shot mode; subsequent simultaneous-sample summation
uses existing Mix. Source provenance retains the existing Sampler `Pure`
classification, while the Source key is determined by positioned decoded PCM
content rather than Asset ID or path. This does not make general `audio_source` or
`asset_sampler` lowering available in the Early CLI, and does not add
resampling, loops, envelopes, streaming, Asset management, or portable file
access. File I/O stays in the native CLI.

### MP3a Early CLI Tempo Map integration

The Early CLI now accepts the existing Project v1 piecewise-constant Tempo
Map `changes` array and lowers it to `functone_seq::TempoMap`; this does not
add Project fields or change the model. The current bounded reader selects
the Project's single shared Tempo Map, checks that renderer references resolve
to it, and rejects unsupported additional definitions rather than guessing.

```json
"tempo_maps": {
  "performance": {
    "base_bpm": "120/1",
    "changes": [
      { "at": "4/1", "bpm": "144/1" },
      { "at": "12/1", "bpm": "80/1" },
      { "at": "14/1", "bpm": "60/1" }
    ]
  }
}
```

`base_bpm` and change `bpm` values are positive Rational quarter-note BPM.
Each change's Rational `at` is an absolute beat position, inclusive: its BPM
applies at that position and after it, until another change. The base BPM
applies before the first change. Negative positions remain valid under the
existing Project and Runtime contract. Change positions must be strictly
increasing; duplicate or reversed entries and nonpositive BPM are explicit
errors. The reader does not sort, merge or rewrite authored changes. The
Runtime continues to use exact Rational segment integration, maps beat zero
to frame zero and rounds each final absolute `frame_at()` value once using
ties-to-even.

Expanded Sequence Instance offsets, repeats and time scales are resolved in
Rational beat space before mapping. Notes map start, start-plus-Duration and
start-plus-Gate independently; a Note crossing one or more changes therefore
does not use only its start BPM. Sequence logical lengths, Voice extents and
Sample onsets use the same lowered map in Preflight and render. Sample rate,
PCM content and full decoded playback length are unchanged by Tempo Map
changes. Seconds-based Delay/Reverb Parameters and frame-based
`audio_pad.tail_frames` are unaffected. Preflight still checks frame overflow
and existing Resource Profile limits without rendering DSP audio; the
resulting positioned inputs and extents naturally participate in Render Key
identity, without adding Tempo Map IDs or display metadata to audio keys.

### `sampler` and `asset_sampler`

`sampler` consumes a normal Audio input from the Project graph. Both source
and output rate are the Project sample rate. `asset_sampler` has an `asset`
(`asset_ref`) Parameter instead of an Audio input; it decodes/uses an Audio
Asset at its own source rate and emits Project-rate Audio. It is a Project
expansion to existing source and sampler functionality, not a new DSP sampling
algorithm. It makes rate conversion explicit at the sampler boundary and does
not allow arbitrary-rate audio to flow silently through the ordinary graph.
Both operations have Control inputs `playback_rate` and `amplitude`, and one
Audio output `audio`. The normal `sampler` additionally has Audio input
`audio`; `asset_sampler` does not.

Their shared static configuration corresponds to existing `SamplerSpec`:

| Project Parameter | Type | Default/meaning |
| --- | --- | --- |
| `source_range` | `builtin` / `sampler_range` | Omitted means the entire resolved source buffer. |
| `initial_position` | `f64` | Omitted means the resolved range start, converted to existing f64 sampler coordinates. |
| `output_start` | `frame_position` | Fixed default 0. |
| `output_frames` | `frame_count` | Required; no length inference. |
| `interpolation` | Enum | `nearest_neighbor` or `linear`; fixed default `linear`. |
| `loop_mode` | `builtin` / `sampler_loop` | `one_shot`, `forward`, or `ping_pong`; fixed default `one_shot`. |

`source_range` is an object with `start`, `end` u64 decimal strings and fixed
field order. It indexes local frames in the source buffer, is half-open, and
is independent of `PositionedAudio.start`. Omission remains distinct from an
explicit full range; the current buffer length is not written back. `start`
must not exceed `end`, and `end` must fit within the source. The existing
One Shot sampler accepts an empty source range (which yields silence); loop
ranges must be non-empty and contained within the source range. Explicit
invalid ranges are not repaired. A resolved u64 range start may not be exactly
representable as f64 above 2^53 for `initial_position`; conversion limits and
diagnostics must be settled at implementation time rather than silently
claiming exact local positions. The current sampler does not require the
initial read position to lie within the selected range: One Shot out-of-range
reads yield silence, while loop modes map positions into the loop.

The regular sampler's Project binding shape is illustrated below. `asset_sampler`
uses the same configuration, replaces the `audio` input with an `asset`
Parameter, and otherwise lowers through the same sampler semantics.

```json
{
  "kind": "primitive",
  "op": "sampler",
  "parameters": {
    "source_range": {
      "kind": "literal",
      "value": {
        "start": "0",
        "end": "48000"
      }
    },
    "initial_position": {
      "kind": "literal",
      "value": 0.0
    },
    "output_start": {
      "kind": "literal",
      "value": "0"
    },
    "output_frames": {
      "kind": "literal",
      "value": "24000"
    },
    "interpolation": {
      "kind": "literal",
      "value": "linear"
    },
    "loop_mode": {
      "kind": "literal",
      "value": {
        "kind": "one_shot"
      }
    }
  },
  "inputs": {
    "audio": {
      "kind": "node_output",
      "node": "source",
      "port": "audio"
    },
    "playback_rate": {
      "kind": "constant",
      "value": {
        "kind": "literal",
        "value": 1.0
      }
    },
    "amplitude": {
      "kind": "constant",
      "value": {
        "kind": "literal",
        "value": 1.0
      }
    }
  }
}
```

`sampler_loop` is tagged: `{"kind":"one_shot"}`, or
`{"kind":"forward","range":{"start":"…","end":"…"}}`, or
`{"kind":"ping_pong","range":{"start":"…","end":"…"}}`. A loop
range must be a non-empty half-open subrange of the resolved source range.
Existing One Shot silence outside the source range, Forward wrapping,
Ping-Pong reflection (without duplicate turn-around endpoints), one-frame
loop behavior, reverse/zero playback rate, interpolation edge handling and
Q4.28 output quantization are retained. No crossfade, release behavior,
normalization or anti-aliasing is implied.

Playback rate advances the local read head by
`playback_rate * source_rate / output_rate`; it is sampled at each absolute
output frame and the read occurs before advancing. Amplitude is likewise
sampled per output frame, multiplies the sampled signal, and uses the existing
Q4.28 conversion. Output channel count is inherited from the source. A
zero-frame output is accepted by the current implementation and keeps its
`output_start`, subject to checked range arithmetic. Sampler is Pure because
the read-head/interpolation path uses f64; existing cache and reproducibility
classification remain authoritative.

`playback_rate` and `amplitude` each have the fixed Constant Control default
1.0 in the Operation Catalog and are emitted as Constant Signal Bindings in
canonical Project JSON. Fixed defaults for `output_start`, `interpolation` and
`loop_mode` are also explicitly materialized in canonical Project JSON.
`source_range` and `initial_position` use dependent resolution rules and are
not written back. `output_frames` has no default. Invalid explicit values do
not fall back to defaults. `asset_sampler` resolves its content once per render
and then uses the same effective decoded input and existing sampler/cache
semantics as a normal sampler where dependencies match.

### Normalization, caching and open implementation work

Canonical saving sorts the `assets` map by ASCII Asset ID and emits Asset
fields in declared order. It never changes IDs/paths, normalizes Unicode,
moves files, inserts/updates File Hash or decoded metadata, merges duplicate
content, deletes unused Definitions/files, resamples audio, materializes
omitted ranges/positions, converts placement to frames, or saves decoded
buffers, AudioHash or Render Keys. Asset edits and external file edits remain
separate responsibilities.

Decode caching is distinct from DSP render caching. A future Decode Cache may
depend on File Hash, declared format, decoder version and decoding options.
DSP caching continues to depend on effective Runtime inputs. Verification of
an expected File Hash is a prerequisite to using cached data, not something a
cache hit may skip. If changed container metadata leaves decoded samples and
effective rates/shapes unchanged, existing DSP cache rules may still permit
reuse. Cache implementation is future work (including M5.3/M5.4); no Asset
identity fields are force-added to existing Render Keys.

No Asset Definition carries root frequency, MIDI/root note, instrument range,
loop mapping, envelopes or velocity layers; these describe use/instrument
construction, not the source file. A future sample instrument may calculate
`playback_rate = note_frequency / root_frequency`, but the existing exposed
Control operations do not necessarily provide arbitrary division. Sample
mapping and Control arithmetic are future design work. Generated WAVs may be
explicitly registered as Assets; this does not make a referencing Asset
implicitly build or execute a Render Target. Asset, Render Artifact, Render
Cache and future Freeze remain distinct.

Validation distinguishes malformed Asset IDs/kinds/formats/paths/hashes,
missing or inaccessible files, root escape, hash mismatch, LFS pointers,
decode failure/unsupported encoding, Sample Rate mismatch, wrong Asset kind,
invalid sampler ranges/positions/loop modes and checked arithmetic/resource
failures. Structural Project saveability, Asset acquisition, decoding,
Runtime conversion and target renderability remain distinct. Stable diagnostic
codes and validation phases are specified in G.3. Asset
structure is part of the generated Project Schema contract above, but no
generated Schema, physical resolver or file-loading implementation exists yet.

## Render Target and Render Artifact Export

### Rendering and export stages

The execution model separates Graph Instantiation, Signal Rendering, and
Artifact Export. A Render Target is a Project-layer request that instantiates
one Graph Definition and selects its public outputs. Export converts an
already-rendered typed signal into a file artifact; it is not part of the DSP
graph or required to obtain a rendered result. Audio, Control and Analysis
outputs can be consumed in memory without exporting a file. No master graph,
bus, track, reserved entry point or default Target is required.

### Render Target and top-level Graph Instance

Targets are entries in the root `targets` map keyed by Target ID; the ID is
not duplicated in the value. Canonical fixed field order is:

1. `name` — optional display name.
2. `description` — optional description.
3. `graph` — required Graph Definition ID.
4. `arguments` — Static Bindings for public Parameters.
5. `inputs` — Signal Bindings for public Input Ports.
6. `outputs` — named Target Output map.

Input may omit `arguments`, `inputs` or `outputs`, treating each omission as
an empty map; canonical output emits all three. There is no root `instances`
map. A Target constructs one logical top-level Graph Instance. Its selected
outputs share that instance. Different Targets remain distinct instances even
when graph and bindings are equal; no explicit cross-Target instance sharing
is defined. Cache reuse between instances follows existing Exact/Pure/Impure
rules and does not change instance identity.

Target `arguments` use Static Binding but permit only `literal`, because a
Target has no containing Graph scope. `parameter` and `note_field` are invalid
there. Graph Parameter defaults and constraints apply as for Graph Instances;
an invalid explicit binding never falls back to a default. Target `inputs`
permit only `constant` Signal Binding whose nested Static Binding is `literal`.
Other bindings (`parameter`, `note_field`, `graph_input`, `node_output`, and
`note_gate`) have no scope at Target level. Graph Input defaults still apply.
Assets and complex Control Definitions enter through ordinary wrapper Graphs
using operations such as `audio_source` and `control_source`, not a Target-only
binding form.

An empty Target, including one with empty `outputs`, can be saved as an
in-progress definition. It does not implicitly select every Graph output.
Malformed but representable references are savable semantic errors; rendering
an Output that depends on one fails.

### Target Outputs and render sessions

`outputs` is a map keyed by persistent Target Output IDs, independent from the
referenced Graph Output Port ID. Canonical serialization sorts this map by
ASCII ID; this is not evaluation order. Each Output has fixed field order:

1. `name` — optional display name.
2. `description` — optional description.
3. `port` — required public Graph Output Port ID.
4. `export` — optional Artifact Export configuration.

The signal type is inherited from the Graph Definition; it is not repeated.
Multiple Target Outputs may select the same public Port, including the same
Audio Port with distinct WAV settings. They receive the same rendered signal
from one Target session, and only their separate Export steps differ.

One selected set of Outputs is evaluated in a single render session. A Runtime
Node used by multiple selected outputs is evaluated once in that session, and
all outputs of that Node evaluation are retained as one bundle. This includes
Impure Nodes: session-local reuse is required and is distinct from persistent
cache reuse. Across Target sessions, the current cache rules apply; the current
cache excludes Impure values. Output completion order and Target ID order do
not define signal evaluation or Mix ordering. This is the conceptual policy
for any cross-session or future durable cache; the shipped `MemoryRenderCache`
is process-memory only, and no durable cross-run Render Cache is implemented.

Execution resolves the dependency closure of the selected Outputs. An
unselected Target or a node/Asset not needed by those outputs does not by
itself block that request. Selecting several Outputs evaluates the union of
their dependencies once per session. Whole-Project structural/semantic
validation policy is distinct; G.2 below specifies its scope and how semantic
errors affect only dependent Target/Output requests.

The current `AudioGraph` evaluates one requested `(NodeId, PortId)` per public
render call. A call evaluates each dependency once and captures all outputs
returned by each Node, but a second call starts another evaluation. Its
`MemoryRenderCache` is process-memory only and does not persist Impure values;
no durable cross-run Render Cache is currently implemented. Supporting a
Target with several selected outputs, while guaranteeing same-session Impure
sharing, therefore needs a multi-output/session API or equivalent
orchestration layer. The current Runtime cache and Render Key semantics need
no change. This API is a future requirement, not implemented here.

### Export configuration and typed results

`export` is optional. Without it, the selected typed Runtime result is returned
directly (Audio as `PositionedAudio`, Control as `ControlSignal`, Analysis as
`AnalysisData`). No format is silently chosen or added during canonical save.
Initial explicit Export kinds and compatible Port Types are:

| Export `kind` | Required Port Type | Artifact |
| --- | --- | --- |
| `wav` | Audio | PCM16/PCM24 RIFF/WAVE file |
| `control_json` | Control | versioned Control JSON data |
| `analysis_json` | Analysis | versioned Analysis JSON data |

Type mismatch is an error; Export does not convert Audio/Control/Analysis
types. CSV, TSV, images, HTML and compressed audio are future formats.

An Export may have an optional `filename`, a logical single file name rather
than a directory or absolute path. Actual destination directory and file I/O
belong to the caller (CLI, GUI, WASM host, or another client). Extension must
match Export kind; no implicit renaming occurs. When omitted, the name is
derived as `TargetID.OutputID.Extension`, with `wav` for WAV and `json` for
either JSON Export (for example `album_version.loudness.json`). The derived
name is not written back to Project JSON. Explicit names remain distinguishable
from derived names.

Filenames reject absolute, drive, UNC, directory/traversal, URL, home or
environment-expanded paths; separators, empty names, `.`/`..` and NUL are
invalid. Unicode is retained without normalization or case conversion.
Logical filename validation is separate from platform-specific reserved
names, invalid characters and case-collision checks.

### WAV Export

WAV Export has fixed canonical field order `kind`, `filename`, `pcm_format`,
`range`, `clipping`, `dither`, `metadata`. `kind` is `wav`; `filename` and
`metadata` are optional. Fixed defaults are `pcm_format: pcm24`,
`range: {"kind":"native"}`, `clipping: "warn"`, and
`dither: {"kind":"none"}`. Canonical output makes these defaults explicit;
an empty metadata object is omitted. For example:

```json
{
  "kind": "wav",
  "pcm_format": "pcm24",
  "range": {
    "kind": "native"
  },
  "clipping": "warn",
  "dither": {
    "kind": "none"
  }
}
```

Only `pcm16` and `pcm24` are initially supported. Export uses Project
`settings.sample_rate` and the rendered Audio's channel count. Existing
Q4.28-to-PCM nearest-even rounding and integer-range saturation are preserved.
The encoder interleaves channel samples and does no channel mapping. No
resampling, channel conversion, gain, normalization, limiting or dither is
implicit. WAV Float32, PCM32 and RF64 are future extensions.

The existing encoder writes a minimal PCM RIFF/WAVE header and data chunk; it
does not write metadata. It bounds channel count to `u16`, data size to RIFF's
`u32` chunk/size fields, and checks byte-rate arithmetic. Oversized artifacts
must fail explicitly; RF64 is not silently substituted. An AudioBuffer with
positive channel count and zero frames is accepted and encodes a zero-length
data chunk (44-byte minimal WAV); broader reader interoperability remains an
implementation concern.

### Export Range

Range is post-render extraction/padding from the completed `PositionedAudio`;
it does not change DSP render extent, state initialization or internal
processing. Range objects are tagged as `native`, `from_zero` or `explicit`.
The fixed default is `native`.

`native` exports exactly the buffer samples. A negative start does not crop
them, and a positive start does not cause leading silence to be added. WAV's
first sample is the first buffer sample, so an ordinary WAV does not preserve
the original signed timeline start. A future Render Report may expose it.

`from_zero` exports the interval from frame zero to the positioned buffer's
end. A positive buffer start gets leading silence; content before zero is
cropped. The resulting interval is `[0, max(0, end))`; if all audio ends at or
before zero, this is a zero-frame result.

`explicit` has required `start` and `end` Time Positions in fixed order after
`kind`; these use the existing Frame/Seconds/Beat forms and common timeline
rules. Convert both absolute endpoints with existing Rational time arithmetic
and nearest-even rounding, then take the half-open frame interval `[start,
end)`. Negative endpoints are allowed. An end before start in unrounded time
is invalid; endpoint rounding to the same frame is a valid zero-frame range.
Missing portions of the requested interval are silence, and samples outside
it are excluded. Resolved frame positions are never written back. Multiple
stems can opt into the same explicit range; native ranges remain independent.
Cross-output `match_port` range dependencies are not in the initial format.

The conceptual order is Graph Instance construction, Runtime signal render,
range extraction/padding, optional clipping policy, PCM conversion, then WAV
construction. Changing only Export Range must not change DSP state or require
re-rendering when the Runtime result is reusable.

### Clipping and dither

`clipping` is `error`, `warn` or `allow`, defaulting to `warn`. It addresses
final PCM-format conversion, not internal Q4.28 arithmetic saturation and not
merely whether a sample is above nominal full scale before integer rounding.
`error` rejects when nearest-even conversion produces an integer outside the
chosen PCM range before saturation. `warn` emits a structured diagnostic and
then uses the existing saturating conversion. `allow` explicitly permits that
saturation; an optional report may include counts. Existing Peak Analysis
already reports `pcm16_saturation_samples` and `pcm24_saturation_samples`
using the same rounded conversion boundary, along with over-nominal and
internal-endpoint counts. An Export wrapper must evaluate only the selected
range; samples cropped out do not trigger the Export policy. No automatic
normalization or limiter is implied.

`dither` is an object with `kind`; the only initial valid value is
`{"kind":"none"}`, also the fixed canonical default. Existing deterministic
nearest-even quantization is unchanged. Dither is not required initially.
Future TPDF or other options must be explicit and specify deterministic seed,
algorithm, amplitude, channel streams, partial-export behavior, clipping
interaction and cache identity. A future example such as
`{"kind":"tpdf","seed":"12345"}` is not valid in version 1.

### WAV metadata

Export-level `metadata`, separate from Project metadata, may contain optional
Unicode strings `title`, `artist`, `album`, `copyright`, `comment`, and
`genre`. Canonical field order follows that list; an empty object is omitted.
The intended RIFF LIST/INFO IDs are respectively INAM, IART, IPRD, ICOP, ICMT,
and IGNR. Nothing is automatically inherited from Project/Graph names or
timestamps. Metadata-only changes do not affect DSP Render Keys or AudioHash.

UTF-8 is the Project string representation and the preferred metadata bytes,
but compatibility with software interpreting RIFF INFO text is not guaranteed
without implementation interoperability checks. Chunk layout, NUL terminator,
padding, deterministic chunk order and Japanese text compatibility must be
specified during encoder work. Current `encode_wav` does not support metadata;
this requires a future core API extension. BWF, iXML and ID3 are future work.

### Control JSON and Analysis JSON

`control_json` and `analysis_json` are independent Artifact formats, not
Project JSON and not Runtime cache formats. Each starts at its own
`format_version: 1`; their versions are independent from Project Format,
Runtime cache and Render Key implementation versions. Both Export objects
have fixed order `kind`, `filename`; filename is optional. JSON artifacts use
the shared deterministic UTF-8, finite-f64, signed-zero and Rational rules
where applicable.

Control JSON preserves the Runtime Control representation as tagged
`constant`, `curve` or `samples` data in frame coordinates. It does not expand
Constant or Curve into a finite Samples array. It preserves Step/Linear point
semantics, ordered values, signed frame positions and the existing endpoint
behavior. The artifact envelope records `format_version`, `kind: "control"`,
Project `sample_rate`, and the serialized Runtime `signal`, in that canonical
field order. Audio Export Range does not apply to Control JSON; arbitrary-range
per-frame sampling to CSV/TSV is not an initial Export. Example:

```json
{
  "format_version": 1,
  "kind": "control",
  "sample_rate": 48000,
  "signal": {
    "kind": "curve",
    "time": {
      "kind": "frame"
    },
    "points": [
      {
        "at": "0",
        "value": 0.0,
        "interpolation": "linear"
      },
      {
        "at": "48000",
        "value": 1.0,
        "interpolation": "step"
      }
    ]
  }
}
```

The Runtime `ControlSignal` has exactly Constant, Curve (nonempty ordered
finite-valued Envelope) and Samples variants. Curves hold their endpoint
values and interpolate in frame coordinates; Samples return zero outside
their stored range. An exact serialized payload mapping and versioned
artifact schema are implementation work.

Analysis JSON preserves the existing tagged `AnalysisData` variant and its
fields rather than inventing measurements or flattening values. Existing
`AnalysisKind` values are `peaks`, `levels`, `waveform`, `spectrum`,
`spectrogram`, `noise_floor`, `dynamic_range`, `loudness`, and
`peak_normalization`. The Analysis JSON envelope records its independent
version, `kind: "analysis"`, `analysis_kind`, Project sample rate and `data`,
in that canonical field order.
Existing per-variant data can include ranges, channel values, waveform bins,
spectrum magnitudes, spectrogram window starts/magnitudes, distribution
blocks, loudness windows, or peak-normalization information. It must not
claim unimplemented metrics. Full per-kind field schemas and exact field
ordering are deferred to the Operation/Analysis artifact consistency pass.

The existing `Measurement` variants are exactly `Finite(f64)`,
`NegativeInfinity`, `Unavailable`, and `NotMeasured`. When a Measurement is
serialized, use tagged objects such as `{"kind":"finite","value":-14.2}`,
`{"kind":"negative_infinity"}`, `{"kind":"unavailable"}`, and
`{"kind":"not_measured"}`. Non-finite IEEE JSON numbers are never emitted;
these tags preserve distinct meanings and are not replaced by null or zero.
Not every Analysis field is a Measurement, so the existing data type remains
authoritative.

Existing Analysis exposes exact peaks/levels/waveform and Pure spectral,
distribution and loudness processing according to their implementations.
Loudness `true_peak_dbtp` is currently `NotMeasured`; no true-peak value may
be fabricated. Analysis Output describes its graph signal, not necessarily
the final exported PCM. Range extraction, silence padding, PCM saturation or
future dither can make an Artifact differ; Export settings do not silently
rerun graph Analysis. Post-quantization analysis would be a separate future
operation.

### Filename protection and publication

An artifact filename is a single logical basename and never contains a
directory. Before writing, the host must detect output-output collisions and
refuse to overwrite Project JSON, future split Project definitions, any
registered Asset (including unused ones), or another output in the same run.
Protection must account for resolved identity and filesystem aliases such as
symlinks, hard links and platform case rules, not only path-string equality.
Registering a Rendered WAV as an Asset does not authorize ordinary export to
overwrite it. Explicit Asset-update workflows are separate.

Replacing an existing Render Artifact requires explicit host/caller overwrite
authorization, which is execution policy and not stored in Project JSON. Such
authorization never overrides protection of Project definitions or Assets.
All selected outputs should be validated before publication begins. Output
staging or temporary files are allowed; a failure must not truncate an
existing valid artifact before replacement succeeds. Atomic single-file
replacement, safe path resolution and recovery are M5.2 implementation design.
Atomicity across a set of multiple artifacts is not guaranteed initially, and
partial publication must be reported accurately.

### Render Artifact, Render Cache and report

Keep typed Runtime signal, signal content hash, DSP Render Key, DSP Render
Cache, Export configuration, Render Artifact bytes and artifact File Hash
distinct. PCM format, range, clipping policy, dither, metadata, filename and
destination are not unconditional DSP Render Key inputs. A reusable Runtime
signal should be exportable with changed file settings without recomputing DSP.
An expected artifact cache key could include signal content/effective rate,
resolved Export Range, encoding, metadata, encoder version and any setting
that changes bytes or export success. Cache reuse cannot bypass clipping
checks, validation or publication rules. Artifact caching and Artifact Key
format remain M5.4+ work; existing DSP Render Keys do not change.

A non-Project Render Report may expose Target/Output IDs, signal type, sample
rate/channels, original PositionedAudio range, resolved export range, artifact
length/name/format, signal hash, Render Key, reproducibility, artifact hash,
clipping counts, cache outcome, diagnostics and success/failure. It can
preserve the timeline start that WAV itself loses. No Report is saved into
Project JSON; its full schema and CLI/API presentation remain open.

### Selecting Targets and outputs

Callers explicitly select Target IDs, optionally a subset of that Target's
Output IDs, or explicitly request all Targets. No reserved default Target,
implicit output selection, evaluation order from map sorting, or dependency
between Targets is introduced. Each Target gets its own instance/session; its
selected outputs share that session. Asset contents are fixed for the
execution request as previously specified. Cross-Target cache reuse follows
the current reproducibility classes, and Impure values are not persisted by
the current cache.

For multiple outputs, validate graph/port references and types, arguments,
bindings, export kind, filenames/collisions, protected files and overwrite
authorization before rendering or publication as far as possible. Publish
only completed files, but report any partial artifact set if a later failure
occurs. The existing Runtime does not provide multi-file transactionality or
the Target orchestration API; caller commands, APIs and failure recovery are
M5.2 work.

### Example Target

This example uses one top-level Graph Instance to provide two WAV encodings of
the same Audio output, an Audio stem, and an Analysis result. Operation/Graph
definitions are omitted here; all shown references are expected to resolve.

```json
{
  "targets": {
    "album_version": {
      "name": "Album Version",
      "graph": "song",
      "arguments": {},
      "inputs": {},
      "outputs": {
        "distribution": {
          "port": "audio",
          "export": {
            "kind": "wav",
            "filename": "morning_sketch_16.wav",
            "pcm_format": "pcm16",
            "range": {
              "kind": "native"
            },
            "clipping": "error",
            "dither": {
              "kind": "none"
            },
            "metadata": {
              "title": "Morning Sketch",
              "artist": "Example Artist",
              "genre": "Jazz"
            }
          }
        },
        "guitar": {
          "port": "guitar",
          "export": {
            "kind": "wav",
            "pcm_format": "pcm24",
            "range": {
              "kind": "explicit",
              "start": {
                "kind": "frame",
                "value": "0"
              },
              "end": {
                "kind": "beat",
                "tempo_map": "main",
                "value": "64/1"
              }
            },
            "clipping": "warn",
            "dither": {
              "kind": "none"
            }
          }
        },
        "loudness": {
          "port": "loudness",
          "export": {
            "kind": "analysis_json"
          }
        },
        "master": {
          "port": "audio",
          "export": {
            "kind": "wav",
            "filename": "morning_sketch_24.wav",
            "pcm_format": "pcm24",
            "range": {
              "kind": "native"
            },
            "clipping": "error",
            "dither": {
              "kind": "none"
            },
            "metadata": {
              "title": "Morning Sketch",
              "artist": "Example Artist",
              "genre": "Jazz"
            }
          }
        }
      }
    }
  }
}
```

The two WAV Outputs share the same Graph result but encode it separately.
`loudness` exports Graph Analysis, not a measurement of the final WAV bytes.
The omitted filenames derive to `album_version.guitar.wav` and
`album_version.loudness.json`. The output directory remains caller-selected.

## Project Format versioning, compatibility and migration

### Independent version identities

The Project's version and the execution/cache/artifact identities have
different lifetimes and must not be collapsed into one number.

| Identity | Meaning and location | Project JSON |
| --- | --- | --- |
| Project Format Version | Major structural/semantic generation selected by root `format_version` | Required positive u32 JSON integer token, initially `1` |
| Functone Release Version | Product release that loads or creates a Project | Not stored |
| DSP Module ID and implementation Version | Runtime operation algorithm identity used in Render Key construction | Not stored in Nodes |
| Runtime Identity | Compatibility environment used for Pure reuse | Not stored; the current DSP API receives an environment string |
| Render Key format Version | Encoding/domain version of the Render Key hash | Not stored in Project |
| Cache Format Version | Version of a persisted cache representation, if one is introduced | No persistent cache format exists currently |
| Control Artifact Format Version | Version of an exported Control JSON envelope | Its own `format_version`, initially `1` |
| Analysis Artifact Format Version | Version of an exported Analysis JSON envelope | Its own `format_version`, initially `1` |
| Git Commit | Source revision used to build/run Functone | Not stored |

The current DSP implementation confirms these are distinct. `RenderKey::new`
hashes a Render Key encoding version (`1`), the module ID, a numeric
implementation version, parameters, input hashes, sample rate, environment
string and output port. `AudioGraph` supplies implementation version `1` for
current nodes. `op_key` uses stable-looking module strings, some with a `v1`
suffix and some without; those strings are runtime cache identities, not
Project Operation IDs. Pure operations include the supplied environment
string in the key; Exact operations pass an empty environment. The current
`MemoryRenderCache` is process-local and has no serialized Cache Format
Version. These implementation details are documented for separation of
concerns and do not change the Runtime API or existing Render Key scheme.

`format_version` is a required positive u32 JSON integer token. Version 1 is
the only Project Format version currently supported. Missing,
non-integer-token, zero,
negative, malformed or unsupported values are errors; none silently selects
version 1. Decimal and exponent notation are not integer tokens. The root
does not carry Functone release, minimum-engine, capability, or Git revision
fields. Strings are not coerced to numbers. Parsing must not silently map an
invalid value to version 1.

### Versioned change policy

Project Format Version represents a generation whose existing structures and
meanings remain interpretable. A new Functone release alone does not require a
Format Version change. Once a Format Version's compatibility guarantee is
formally started, preserve its valid Project structures and meanings.

Changes may remain within the same Format Version when existing valid Projects
retain their structure and semantics. Examples include documentation/editor
metadata improvements, implementation optimizations that preserve the DSP
contract, new Operations or types that do not make existing data invalid, and
new optional fields whose omission preserves old behavior. Older Functone
releases are not thereby guaranteed to understand those additions.

An additive change is not automatically compatible just because it adds an
option. Enum types have exact set-based type identity. Adding a choice is
compatible within the same Format Version only if existing Enum-typed
Parameters and Bindings continue to satisfy exact type matching and preserve
their old meaning. If widening the choice set invalidates old typed bindings,
use a separately compatible type/Operation or treat the change as
breaking. New optional Operation Parameters must preserve old behavior when
omitted and must not create a new required binding for old Projects.

Changes that make an existing valid Project structurally invalid or change
its meaning require a new Format Version in principle. This includes removing
or renaming fields/Operations/Ports, changing Parameter or Port Types, changing
Operation semantics or existing Binding rules, changing fixed or derived
default meanings, changing Rational/time/Sequence rules, or adding a
constraint that rejects existing valid data. Prefer retaining a legacy
Operation or choice and adding a new one when that preserves old meaning.

A bug fix that brings implementation behavior into conformance with the
documented contract does not by itself require a Format Version bump. Record
the affected results and correct Render Key/module versioning so stale cache
entries are not reused. If a change cannot preserve compatibility for a
serious correctness or safety fix, document it as an explicit exception with
its impact rather than describing it as an ordinary compatible update.

Compatibility has several separate meanings:

| Compatibility | Question |
| --- | --- |
| Format | Can the Project structure be read? |
| Semantic | Does it retain its specified meaning? |
| Numerical | Does DSP satisfy its numeric contract? |
| Bit-exact | Are outputs bit-identical under a stated execution contract? |

Backward compatibility is the goal for new releases reading previously
supported valid Projects, including explicit values, omitted fixed or derived
defaults, typed references, Operations, sequences, assets, targets and export
settings. It does not guarantee that required Assets or execution facilities
are present, nor that rendering succeeds. Forward compatibility is not
guaranteed: a matching Format Version does not imply that an older binary
supports every feature added by a later release.

### Unknown and unsupported content

Version support and feature support are diagnosed separately. A Project can
use a supported Format Version but contain an Operation or variant unknown to
the current binary. Candidate diagnostic distinctions include unsupported
Format Version, unknown Node Kind, Operation, Parameter/Builtin Type, Enum
choice, or Export Kind. The diagnostic vocabulary and location model are
specified below; concrete Rust and host API representations remain
implementation work.

The current Data Model is strict. Unknown root fields, Node Kinds, Operation
IDs, Operation Parameters, Ports, Parameter/Builtin Types, Enum values,
Binding Kinds, Asset Kinds, Export Kinds and other unrecognized structures
are rejected rather than ignored or dropped. No unknown Node is replaced with
silence or another Operation. No opaque-node preservation or general Recovery
Mode is part of v1. A recognized but incomplete Project is distinct from a
Project containing structures the current Data Model cannot represent.
G.2 defines semantic error retention and Target-local failure behavior; the
G.3 diagnostic contract below defines reporting details. Unsupported
structure must never be silently rendered or lost on save.

The Project does not store `minimum_engine_version`, `required_features`,
`required_capabilities` or `created_with_engine_version`. Required features
are inferred from actual Project data and the Catalog, avoiding a duplicate
feature list. A future capability query may report what a binary supports.
Environment pinning and provenance belong in external environment management,
Render Reports or Freeze, not mandatory Project fields.

### Operation identity, lifecycle and defaults

Project Operation IDs, Parameter/Port IDs and their Types/defaults form a
stable Project contract. Never reuse an Operation ID for a different meaning.
Implementation refactors, Rust enum names and DSP Module IDs/Versions do not
rename Project Operations. A Project Node has no `op_version` field in v1;
operation meaning is governed by the stable Project ID and Format contract,
while cache identity follows Runtime module/version inputs. This does not
require a binary to retain every historical DSP implementation.

Catalog metadata may later mark an Operation Active, Deprecated or Removed.
A Deprecated Operation remains loadable and renderable where supported;
deprecation advises new authoring without rewriting existing data. A removal
requires compatibility/Migration review, and a removed ID is never recycled.
Do not replace a deprecated Operation in existing Project JSON implicitly.

Catalog fixed defaults are part of the Project contract because older Projects
may omit them. Changing a fixed default in a way that changes those Projects'
meaning is breaking. Derived defaults are also compatibility-sensitive even
though their resolved values are not serialized. This includes sampler
source-range/initial-position, Analysis Range, Tempo Origin, inherited
Tuning/Tempo Map and derived export filename rules. Keep GUI creation defaults
separate: a GUI may insert an explicit value for a new Node without changing
the meaning of old omitted fields.

When adding an Operation Parameter, omission should preserve prior behavior;
do not require old Projects to acquire a new binding. Check exact Parameter
Type identity, Port shape, structural selector rules and default resolution.
If the old contract cannot be preserved, add a new Operation or change Format
Version rather than silently changing the old one.

### DSP versioning, reproducibility and cache identity

Exact, Pure and Impure remain reproducibility classifications, not Project
Format Versions. Exact emphasizes bit-identical behavior within its stated
operation contract; Pure is deterministic for declared inputs and compatible
implementation/environment but can vary numerically across environments;
Impure can depend on hidden state. Preserving a class does not promise
bit-exact output across every Functone release, CPU or WASM engine.

If an implementation change can alter calculated outputs, update the relevant
DSP module implementation identity/version or other existing Render Key
input. Preserve Content Hash, Render Key and cache contracts unless a
separately reviewed change is needed. Project-layer changes to Tuning,
Sequence expansion, time conversion, Asset decoding or Runtime lowering must
also invalidate affected work when they alter effective Runtime inputs. Avoid
adding Project Format Version to every DSP key unconditionally: equivalent
effective inputs may remain cacheable across different Project representations
or a lossless Migration. Cache hits cannot bypass current validation.

Keep Project JSON, resolved effective inputs, Runtime Graph, DSP implementation
identity, Signal Content Hash, Render Key, Cache Format and Render Artifact
distinct. There is no persistent Cache Format Version today; establish one if
a persisted cache format is implemented. Artifact cache identity, if added,
also remains separate from DSP Render Key identity.

### Migration policy

Migration is an explicit conversion between versioned Project Data Models,
not ordinary loading, validation, formatting or rendering. When multiple
versions exist, adjacent-version steps are the default composition:

```text
Project v1 → Migration v1→v2 → Project v2 → Migration v2→v3 → Project v3
```

No migration implementation or v2 schema exists now. Do not build a large
framework before there are multiple supported versions, and do not deserialize
every legacy format directly into the latest model as if formats were
identical.

Classify a proposed migration result as:

- **Lossless:** preserves Project structure/semantics within defined rules.
- **Requires Review:** needs user input, confirmation or additional data.
- **Unsupported:** no safe conversion is available.

Lossless does not mean DSP Bit-exact compatibility. Requires Review must
surface the affected data and choices; do not guess. Unsupported stops the
conversion. Exact diagnostic/report data remains future work.

A lossless migration may run in memory when an older version is loaded, but
must not change the source file. Loading, validation, rendering, inspection or
Catalog queries never update `format_version`. Persisting a new version
requires an explicit migration/version-update action and post-migration
validation. Normal save or canonical formatting must not silently upgrade a
file. If the tool cannot save the original version after editing, it must
report that limitation rather than discard new data. Formatting remains a
same-version normalization operation, separate from Migration and Runtime
Lowering.

Migration should be deterministic: no timestamps, random values, host paths,
or environment details. Generate new IDs only under deterministic rules with
collision checking. Preserve definition IDs, local IDs, reference
relationships, authored array order, defaults/omission states and incomplete
Project states where possible. Do not flatten graphs, expand sequences,
delete unused definitions or merge equal definitions just for convenience.
An error must not partially overwrite the source file.

Migration changes Project data only. It does not move, rewrite, re-encode or
rehash Asset files, nor silently repair a File Hash mismatch. Preserve Asset
IDs, paths and hashes whenever possible. Any future explicit Asset conversion
requires its own behavior and authorization.

Migration is useful in Git workflows and may be reviewed in a separate commit,
but it does not require Git. Functone never runs `git add`, `commit`, `checkout`,
`reset` or branch operations implicitly. Do not add migration history to v1;
Git or an external report may record it. Current Project meaning must not
depend on undocumented migration history.

Downgrade is not guaranteed. Never implement it by silently deleting new
Operations, Parameters, Bindings, precision or musical meaning. Any future
compatibility export to an older version is a distinct, explicit feature with
loss reporting.

### Schema generations and v1 status

Maintain a generated Schema per Project Format Version, for example
`schemas/project-v1.schema.json`, `project-v2.schema.json`, and so on. A
Schema may change within one Format Version as compatible Operations or
variants are added; old readers may still lack the newer feature. Each
generated Schema reflects the Data Model and Operation Catalog in its
corresponding release. Same Format Version does not require byte-identical
Schemas across releases. Historical Schema files should be obtainable from
tagged source revisions. Do not add a separate Project field for Schema
version. Artifact format versions remain independent.

Project Format v1 is still being designed and prepared for implementation.
Until an explicit compatibility guarantee begins, v1 design may be revised in
response to implementation and integration evidence without incrementing the
version for every design edit. Such changes still require rationale and impact
review; implementation convenience alone does not authorize changing a
settled decision. Final v1 compatibility status should be decided after
Project loading, canonical serialization, validation, Runtime lowering,
Asset resolution, Sequence Renderer, multi-output evaluation and artifact
generation have been exercised. Completing the M5.1 Data Model design alone
does not freeze v1 or complete M5.1.

The initial implementation needs strict integer-token parsing, version
extraction, validation, support checking and version-selected model parsing.
Keep those responsibilities separable so Migration can be added later. Do
not invent v2/v3 handling or a migration framework now. Distinguish absent
`format_version`, invalid type/value, valid-but-unsupported version, and
unknown structures within a supported version; G.3 defines the diagnostic
contract.

### G.2 follow-up design and implementation

The G.2 contract below defines saveability, structural and semantic errors,
and dependency-scoped renderability. G.3 below defines diagnostic codes,
severity, locations, suppression and deterministic ordering. H implements
the Project Data Model, strict parsing, validation and canonical serialization
without requiring a Migration Framework while v1 is the only version. M5.2+
owns host/Runtime integration and concrete Migration work when a second format
version exists. The specific v1-to-v2 changes, if any, remain undecided.

## Validation, savability and renderability

### Project states and validation stages

Project JSON is editable production data and may describe unfinished or
semantically invalid work. The following states are distinct; they do not
require six separate Rust types:

| State | Meaning |
| --- | --- |
| Readable | JSON parses and a supported `format_version` can be determined |
| Representable | The known Data Model preserves the input without dropping content |
| Savable | The Project can be written using its Format's canonical rules, including when it has semantic diagnostics |
| Renderable | The selected Target/Output dependency and current execution conditions are satisfied |
| Exportable | A rendered typed result can be transformed using the requested Export settings |
| Publishable | The Artifact can be safely published to the requested destination |

Preflight success is not proof that execution, encoding or publication will
succeed. These later states depend on the selected Target/Output, runtime,
resolved assets, signal values, resource availability and actual I/O.

The existing conceptual stages remain JSON Parsing, Structural Validation,
Semantic Validation, Target Resolution, Runtime/Asset Validation, Export
Validation and Publish Validation. Implementations may combine stages, but
must preserve their responsibility boundaries. Severity does not determine
saveability: even an Error diagnostic can describe a savable semantic error.

### Structural and semantic errors

Structural errors prevent normal Project Data Model loading, representation
and saving. They include malformed JSON or UTF-8, duplicate JSON object
keys, absent/invalid/unsupported `format_version`, missing structural fields,
unknown fields or variants, unknown Operation/Catalog Parameter/Input names,
unknown Parameter/Builtin/Binding/Asset/Export kinds or Enum choices, basic
JSON type mismatches, invalid logical-ID syntax, integer token/range errors,
malformed i64/u64/Rational strings, non-finite or unrepresentable f64,
malformed File Hash, and malformed Asset-relative paths. Unknown structures
are never dropped, guessed or converted to silence. No partial/opaque Project
loading or Recovery Mode is defined. A structural failure does not modify the
input file.

Duplicate object keys are rejected at every nesting level, including during
`format_version` selection and inside definitions, Bindings and built-in
objects. A parser must detect them before conversion to a map that discards
duplicates. Duplicate keys are distinct from repeated IDs in an ordered JSON
array; the latter are semantic errors and both elements remain representable.

`format_version` is a required positive u32 JSON integer token. Only integer
lexemes without decimal point or exponent are accepted: `1` is supported,
`2` is well-formed but currently unsupported, and `0`, `-1`, `1.0`, `1e0`,
`"1"`, `true`, `null`, missing values and values above u32 are invalid. Other
JSON integer fields likewise require integer tokens and their declared
integer ranges; unsigned types reject a minus sign. Signed integer fields
reject the spelling `-0`, including i32 JSON Number fields, even though the
general JSON number model preserves `-0` as a distinct valid lexeme for later
f64 handling. A parser must not first convert every number to f64 to decide
integer validity.

64-bit integer fields are ASCII decimal strings. i64 accepts `0`, positive
digits without leading zeroes, or `-` followed by a nonzero digit and digits;
u64 accepts `0` or nonzero digits followed by digits. Both reject `+`,
leading zeroes, whitespace, `-0`, decimal/exponent notation, and JSON Number
values; u64 rejects all negative forms. Exact i64/u64 range is checked after
lexical validation. Rational numerator and denominator use the same i64/u64
lexical grammar, with a strictly positive denominator. Valid unreduced
fractions such as `2/4` and `0/5` are accepted and normalized (`1/2`, `0/1`);
malformed components such as `01/2`, `-0/1`, `1/0` or `1/-2` are rejected,
not repaired. A valid negative Rational in a field requiring a positive value
is instead a semantic error. f64 contexts accept valid JSON numbers such as
`1`, `1.0` and `1e0` when finite and representable, preserving negative zero.

JSON Schema Draft 2020-12 remains a structural aid. Its `integer` type is
based on numeric value and may accept `1.0`; it cannot enforce integer-token
lexemes. Schema can check decimal-string grammar, but exact integer ranges,
references and semantic constraints remain Rust responsibilities. The saved
Project Schema must accept known, savable semantic-error states and must not
make operation execution requirements unconditional `required` constraints.

Semantic errors occur in known Data Model fields whose JSON structure and
base types are representable but whose references, types, values or
relationships violate Project/Operation meaning. They are retained without
repair and are savable by default. They block lowering/rendering only when
they affect the selected Output's effective dependency closure. They include
missing required Arguments/Inputs and omitted Graph Output `source` fields;
dangling or wrong-kind
references; Parameter/Port type mismatch; graph/sequence cycles; operation
value-range and Parameter constraint violations; invalid Matrix shape;
condition/Port mismatch; and unresolved required context. Semantic invalidity
must never be interpreted as permission to substitute values or generate
different audio.

An unknown Primitive Parameter or Input name is structural because the
current Catalog cannot represent it. A known `node_output` whose referenced
Node or Port does not exist is semantic. For user Graph interfaces, missing
or mismatched public Parameters/Ports are semantic because their expected
interface is defined elsewhere in the Project. Binding kinds forbidden by a
field's context are structural; an allowed Binding with a missing reference
or wrong resolved type is semantic.

### Project-wide validation and selected dependencies

Structural validation covers the entire Project, including unreferenced
Graphs, Sequences, Assets and Targets. Thus an unknown Operation in an unused
Graph still prevents normal loading; Target selection cannot bypass unknown
structure. Semantic validation can also inspect the whole Project and report
errors regardless of selected Target. Reporting a Project-wide error does
not mean every Target is unrenderable.

Renderability is evaluated for each selected Target and Output using its
effective dependency closure. Do not fail a healthy Output solely because an
unrelated Graph, Sequence, Asset, Tuning, Tempo Map, Target or Node has a
semantic error. Keep unrelated diagnostics in the Project-wide result. Apply
the actual override/default resolution before deciding whether a default is
relevant; for example, an invalid Project default Tuning does not block a
Renderer that has an explicit valid Tuning. If resolution itself is ambiguous
or impossible, do not guess that the dependency is irrelevant.

An unused Node in the same Graph is excluded from an Output's Runtime DAG and
does not block it merely because that Node is incomplete. Unused Nodes and
Definitions are never deleted. Project Graph cycles and recursive Definition
references can be saved and diagnosed; a selected Output whose closure
contains a cycle cannot be lowered to the acyclic Runtime DAG. Detect cycles
before recursive expansion. Cycles in unrelated dependencies do not block a
separate acyclic Output. This does not relax Runtime DAG invariants or add DSP
feedback semantics.

Multiple Outputs in one Target share the Graph Instance and render session.
Validate each selected Output and the combined request. A request for a
healthy subset may proceed when another unselected Output is invalid. If an
invalid Output is included, do not silently omit it and report total success.
Maintain F.7.3's preflight, multi-output and partial-publication rules.

### Condition-dependent interfaces

An absent condition selector is a savable incomplete state. Use only a
catalogued fixed default where one exists; do not invent a value for selectors
such as `analyze.analysis_kind` or `analysis_to_control.source` that have no
default. A known selector resolves its declared Parameter and Port structure.
An unknown enum choice or a Binding kind forbidden for the selector is a
structural error. A known Parameter/Input that belongs to another known
condition but remains after the selection changes is a savable semantic
error; preserve it and block dependent lowering. A name not present in any
valid Catalog condition is an unknown structure and therefore structural.
Validation and canonical saving never remove stale conditional fields.

### Component semantic constraints

Apply existing Project Format and Operation Catalog constraints as semantic
validation where the value is representable:

- **Settings and operations:** `sample_rate: 0` is a u32 value that can be
  saved, but cannot construct Runtime `SampleRate`. Operation value ranges,
  Q4.28 convertibility, Matrix dimensions, Compressor constraints, Nyquist
  relationships, and signal-dependent FM/Biquad rules never cause silent
  clamping or defaults. Runtime constructors remain authoritative for their
  own invariants.
- **Tuning:** require positive reference frequency, a period ratio greater
  than one, positive divisions, or a nonempty ratio list starting at one
  with strict order and entries below the period. Preserve invalid values and
  array order in the Project; do not sort or delete ratios. A mathematically
  valid Project Ratio that collides or becomes invalid after Runtime f64
  conversion blocks that dependent Runtime Tuning.
- **Tempo Map:** BPM must be positive and changes strictly time-ordered with
  no duplicate positions. Rational/frame conversion overflow blocks use.
  Preserve ordering; do not sort, deduplicate or rewrite changes.
- **Sequence:** Length is nonnegative; Duration and Gate are positive and
  Gate does not exceed Duration; Hertz pitch is positive finite; Time Scale
  and Repeat are positive; repeating a zero-length Sequence more than once
  is invalid. Negative Note Start, overlapping/out-of-length Events,
  amplitude outside `[0,1]`, and degree transpose on Hertz pitch remain
  allowed as already specified. Overflow or non-finite expansion blocks the
  affected expansion.
- **Event/Instance IDs:** repeated Note Event IDs and Sequence Instance IDs
  within their respective local namespaces are semantic errors. Keep all
  array elements and order, but do not expand a Sequence when unique identity
  is needed and unresolved. Never delete or reassign IDs automatically.
- **Control:** empty Curve points, unordered/equal Curve positions, missing
  Tempo Map, conversion collision, time overflow and Samples range overflow
  are retained semantic/runtime errors. Empty Samples remain valid under the
  existing Runtime ControlSignal behavior. Do not sort points or alter
  interpolation. Unknown kinds or malformed typed values remain structural.
- **Assets:** unknown kind/format, malformed hash/path or missing structural
  fields are structural. Missing Asset IDs are semantic. File absence, read
  failure, hash mismatch, unhydrated Git LFS Pointer, decode failure,
  sample-rate mismatch, Project-root escape and resource limits are host or
  Runtime validation failures. They do not prevent saving a structurally
  valid Asset Definition, but block Targets that depend on it.
- **Export and publish:** a known but mismatched Export/Port type, invalid
  range, clipping rejection, format size limit, metadata encoding failure,
  path collision, missing overwrite permission, encode/write failure and
  partial publication affect Exportability or Publishability, not Project
  savability. An unknown Export kind or PCM/dither choice is structural.

H.3a records the model-wide contracts for invariants, ownership, validation,
public fields, equality and Clone behavior, and implements the 14 typed ID
newtypes over `LogicalId`. H.3b adds the format-version constant and the
metadata/settings/defaults root value types, but no aggregated `Project` or
root Definition Maps. The Project Data Model need not use validated Runtime
types for every field.
For example `SampleRate::new` rejects zero, `BeatDuration`/`Bpm` require
positive Rational values, `Tuning` validates ratios, and DSP `Envelope`
rejects empty or unordered points. Project structures must be able to retain
these representable semantic errors. Runtime lowering constructs existing
validated types and reports their failures; do not weaken Runtime invariants.
Common value types such as normalized `Rational` may be reused where their
construction invariant is representation-level and compatible with the
required savability boundary.

### Literal preservation and resolution contract

The H.3c.2d Model representation and design contract are recorded in the
Parameter and Literal section above. The implementation supplies only the
`LiteralValue` union and accessors. Exact Raw-eligible fields, a shared Reader
decoder, validation diagnostics, and save-eligibility API remain H.5/H.6
work. A Raw value whose expected type later proves incompatible remains in the
Model but is rejected by normal save.

### Resource limits and safe expansion

Project Format representation limits, Operation contracts, Runtime type
invariants and environment-specific resource ceilings are separate. Native
and WASM may impose different practical limits; those limits are not Project
fields and do not make the Project structurally malformed. Potential limits
include input bytes/depth/member counts; definitions, Nodes, connections and
hierarchy; expanded Events/Runtime Nodes; frames, channels, samples/buffers;
Curve/Samples points; analysis result sizes; Asset bytes/decoded size; memory,
work, cancellation and diagnostic volume. Exact limits remain for H and
M5.2+ implementation based on runtime evidence.

Before expansion, resolve required references, detect recursion/cycles, check
depth, estimate expansion and use checked arithmetic for counts and sizes.
Apply bounds during expansion when an exact preflight estimate is not
possible. Never let overflow wrap, recurse unboundedly, or silently truncate
Nodes, Events, frames or Samples. Fail the affected operation/Target with an
appropriate diagnostic.

Validation is non-destructive. It reports; it does not delete unused data,
repair references, break cycles, reorder Tempo Changes/Tuning Ratios/Control
Points, fix durations/gates/repeats, reassign duplicate IDs, update File
Hashes, or substitute unknown Operations. Explicit GUI/agent repair is a
separate user-authorized edit. Canonical Serialization may perform only
already specified representation normalization (including valid Rational
reduction and fixed default emission) and preserves semantically invalid
values and meaningful array order. Formatting remains distinct from
Migration; a Migration should retain savable incomplete semantic states and
must not use ordinary migration to repair them.

### Implementation boundary

H implements structural parsing, strict integer tokens and string grammars,
representable Project Data Model types, structural validation, semantic
diagnostics over the model, reference/type/cycle checks, Catalog constraints,
canonical serialization and generated-Schema consistency. It must be possible
to represent a savable Project with semantic errors and to indicate when a
condition is unverified rather than claiming success. M5.1 need not guarantee
full Renderability.

M5.2 and later resolve full effective Arguments/Inputs, selected Runtime DAGs,
Sequence/Tuning/Tempo/Control lowering, preflight resource needs, Asset
resolution/hash/decode, runtime-dependent constraints, multi-output sessions,
Export/PCM/clipping and safe publication. Execution results must distinguish
validation passed, render succeeded, artifact encoded and artifact published.
G.3 defines the diagnostic contract; its concrete Rust data types and
runtime/host integrations remain implementation work. Error severity alone
never makes a semantic Project unsavable.

### Diagnostic contract (G.3)

Diagnostics are structured data for humans and machine clients. A diagnostic
can carry `code`, `severity`, `stage`, `message`, primary `location`, related
locations, structured `details`, blocked operations (`blocks`), execution
`context`, and a suppression flag. This is a conceptual record, not a
finalized Rust field list or external JSON Report schema; those are H and
M5.2 API decisions. Diagnostics are never stored in the Project.

#### Severity, stages, and blocked operations

Severity has four values: `error`, `warning`, `info`, and `hint`. Error means
an issue prevents a relevant operation from completing normally. Warning
marks a concern such as unfinished or unused content; Info conveys useful
events such as normalization or migration; Hint offers an optional editing
suggestion. A Warning may block an operation. Ordinary timing, progress and
cache hit/miss data are execution logs or Render Report data, not diagnostics
by default.

Severity is independent of the operations blocked. Initial operation IDs are
`load`, `save`, `render`, `export`, and `publish`. `blocks` lists direct
blockers instead of repeating every downstream operation: a structural
Error can block `load` without listing all later operations. A dangling
Graph reference can block `render`; a required unconnected input can be a
Warning that blocks `render`; clipping with `error` policy blocks `export`,
while clipping with `warn` is a non-blocking Warning; an unsafe destination
blocks `publish`. Error does not globally prohibit saving. Apply blockers
with diagnostic scope and the requested dependency closure: an unrelated
Graph cycle does not block a healthy selected Output.

Stages are `parse`, `structure`, `semantic`, `resolve`, `runtime`, `export`,
and `publish`. They correspond to JSON/UTF-8/duplicate-key parsing;
Data Model shape and version; references/types/cycles; effective defaults and
dependency resolution; Asset and Runtime execution; artifact conversion; and
safe publication. Stage, severity and blocks are independent. One problem
kind need not receive a different code merely because it was found at a
different stage.

Validation status is separate and can be `passed`, `failed`, `not_checked`,
or `not_applicable`. Diagnostic presence alone does not determine status.
A successful static check does not imply Asset resolution or rendering
succeeded, and unchecked work is never reported as passed.

#### Codes

Codes are stable lower-case ASCII `snake_case` strings, not numeric values
and not derived from message text. Do not reuse an existing code for a new
meaning. New codes may be added. Code meaning is centrally managed on the
Rust side; message text can change or be translated. External clients use
`code` and structured `details`, not message parsing.

The following initial candidates are not a requirement to emit every code in
H:

| Area | Candidate codes |
| --- | --- |
| Parsing and structure | `invalid_json`, `invalid_utf8`, `duplicate_key`, `missing_format_version`, `invalid_format_version`, `unsupported_format_version`, `missing_field`, `unknown_field`, `unknown_node_kind`, `unknown_operation`, `unknown_parameter`, `unknown_input_port`, `unknown_variant`, `unknown_parameter_type`, `unknown_builtin_type`, `unknown_enum_value`, `invalid_id`, `invalid_integer`, `invalid_rational`, `invalid_float`, `invalid_value_type`, `invalid_binding_context`, `invalid_asset_path`, `invalid_file_hash` |
| Semantic validation | `missing_reference`, `reference_kind_mismatch`, `parameter_type_mismatch`, `port_type_mismatch`, `unbound_parameter`, `unconnected_input`, `unconnected_output`, `cyclic_dependency`, `recursive_graph`, `recursive_sequence`, `duplicate_id`, `value_out_of_range`, `invalid_parameter_combination`, `inactive_parameter`, `inactive_input_port`, `unresolved_port_type`, `invalid_matrix_shape` |
| Runtime and Asset | `asset_not_found`, `asset_read_failed`, `asset_hash_mismatch`, `asset_path_escape`, `asset_lfs_object_missing`, `asset_decode_failed`, `sample_rate_mismatch`, `channel_count_mismatch`, `arithmetic_overflow`, `resource_limit_exceeded`, `control_point_collision`, `dsp_execution_failed`, `execution_cancelled` |
| Export and publish | `export_type_mismatch`, `invalid_export_range`, `pcm_clipping`, `artifact_encode_failed`, `artifact_size_limit`, `output_path_collision`, `protected_path`, `artifact_write_failed` |
| Warning/Info/Hint candidates | `unused_node`, `unused_graph`, `unused_sequence`, `unused_asset`, `unused_parameter`, `unused_input`, `deprecated_operation`, `nonportable_path` |
| Diagnostic management | `diagnostic_limit_reached` |

Use `missing_reference` for dangling references and identify `reference_kind`
and `reference_id` in details. Distinguish a missing Asset Definition from a
missing physical file, hash mismatch, and decode failure. A code registry
should describe code, default severity, suppressibility, possible stages,
details semantics and relevant documentation. If severity or blocks depend
on context, record the effective values on the diagnostic occurrence.

#### Locations and context

Location may combine several coordinate systems; a single string is not
expected to cover all cases:

| Coordinate | Contract |
| --- | --- |
| JSON Pointer | RFC 6901 pointer to JSON structure, with the specified `~` and `/` escaping and array indices. It is not a persistent ID. Distinguish a missing field's existing parent location from a pointer to an existing value. |
| Source Span | Optional source-text position. Byte offsets start at zero and ranges are half-open; line and column start at one; column counts Unicode code points. Byte offset is the precise basis. Omit if source text is unavailable. |
| Definition Location | Structured persistent IDs for definitions and local elements such as Graph/Node/Parameter/Port, Sequence/Note, Asset, Tuning, Tempo Map and Target. Distinguish input and output Port namespaces. |
| Instance Path | Structured hierarchy for a particular use of reusable definitions, separate from Definition Location and numeric Runtime Node IDs. It may identify Target and graph/voice instances. |
| Sequence Provenance | When available, root/source Sequence, Note Event ID, nested Sequence Instance IDs, zero-based Repeat Indices, Renderer location and resolved frame position. Reuse expansion provenance; do not invent persistent Note IDs. |
| Runtime Location | Runtime execution coordinate when available, mapped back to Project coordinates where possible. |

Do not fabricate unavailable coordinates. H prioritizes parser positions,
JSON Pointers and logical positions; complete spans for every semantic
diagnostic and expanded Sequence/Runtime coordinates are later work. Related
locations supplement one primary location and can identify both ends of a
type mismatch, duplicate key/ID, cycle, or path collision. For duplicate
authored IDs, pair logical locations with array indices, pointers or spans.

Diagnostic Context, requested scope and affected scope are distinct.
Context may identify Target, Output and Instance Path. A report may list
affected Targets/Outputs and requested Targets/Outputs, but need not claim a
complete affected set until dependency analysis has run. An empty affected
set differs from unchecked/unknown impact. Preserve G.2's per-Output
dependency behavior.

Report a Definition-owned issue at its Definition where possible, and an
Argument/Instance-dependent issue at the Instance. Shared Definition issues
may be aggregated across uses, while retaining each Target/Output context and
suppression outcome. Exact duplicate diagnostics may be deduplicated; do not
merge different causes or instances solely because their codes match.

#### Diagnostic Policy and suppression

Diagnostic Policy is supplied to validation/execution from outside the
Project Data Model, such as through a Rust caller, CLI, GUI, workspace or CI.
No suppression field is added to Project JSON. Policy does not change
musical meaning, Runtime Graphs, Render Keys, signal hashes or cache
semantics. A persistent external policy-file format remains undecided.

Only a Warning can be suppressed, and only when it has no blocking operation
and its code is explicitly suppressible. Errors, blocking Warnings,
unchecked-state diagnostics and PCM clipping Warnings are not suppressible
under the initial policy. Clipping uses the explicit Export Clipping Policy.
Info/Hint visibility is controlled by separate display filters. A request to
suppress a non-suppressible diagnostic does not hide it. H.1 rejects a policy
rule that names a registry-non-suppressible code or has a malformed logical
ID, returning a separate Policy Error rather than adding a Project Diagnostic.
Scope existence and dependency-sensitive matching still require later model/
validator work.

Initial suppression scopes are Project, Definition, Node, Target and Output,
selected by code and explicit logical IDs. No wildcard or regular-expression
matching is defined. Definition scope applies to that Definition and its
internal elements; it does not follow references into other Definitions.
Target/Output scope applies to that execution context. Aggregated Definition
diagnostics retain use-site-specific policy outcomes.

For example, an external policy could conceptually contain:

```json
{
  "suppress": [
    {
      "code": "unused_graph",
      "scope": {"kind": "project"}
    },
    {
      "code": "unused_node",
      "scope": {
        "kind": "node",
        "graph": "sine_voice",
        "node": "alternate_filter"
      }
    }
  ]
}
```

This is not Project JSON, and the example does not establish a persistent
policy-file schema.

The Validator detects and retains suppressed diagnostics, marking their
suppression state. Normal views may omit them; detailed reports can expose
them. Suppression never changes validity, blockers, Runtime invariants,
Render Keys or cache behavior. A future `deny-warnings` policy may fail a
requested command when unsuppressed Warnings remain, without changing their
Severity or intrinsic Project validity. It is a policy outcome, not a
currently available command.

Unused Node/Graph/Sequence/Asset/Parameter/public Input diagnostics may be
reported. Distinguish project-wide unused content from content outside one
selected Output's closure; content used by another Target is not globally
unused. Library Definitions may intentionally be unreferenced. Concrete
default severities, suppressibility and detection scope for unused items are
implementation decisions for H.

#### Collection, order, limits and reports

For the same Project, request and policy, diagnostic ordering should be
deterministic. Candidate ordering inputs are canonical Project field order,
sorted logical-ID maps, authored array order, Definition Location, JSON
Pointer, Instance Path, Repeat Index, stage and code. Do not rely on hash-map
iteration, parallel completion, human message text or DSP evaluation order.
H.1 establishes an initial comparator: Stage, Location, Target/Output/Instance
Context, Code ID, Related Location coordinates, Details, then effective
Severity, blocked operations, affected scope and suppression state. Primary
and Related human messages do not participate. H.3–H.5 must integrate the
Project's canonical field order. Diagnostics equivalent on all compared
machine fields are treated as the same ordering identity by the bounded
collector; it keeps the first message for that identity, so producers should
use stable message text when the structured identity is the same. Collect
independent semantic issues where safe; stop if parsing cannot continue or
the Format Version is unsupported; avoid cascaded diagnostics when a root
reference failure prevents dependent checks; and never treat unchecked work
as successful. Full parser recovery is not required.

Diagnostic output is resource-limited. H.1 defaults to at most 1,000 detailed
records and permits a caller override, including zero. It retains the
deterministic lowest keys under the comparator rather than buffering an
unbounded list and marks `diagnostics_truncated` when unique detail records
are omitted. The truncation flag is Report metadata and does not consume a
Diagnostic slot. Summary counts by Severity, omitted counts by Severity,
suppressed count, and the union of directly blocked operations include all
observed records even when details are omitted. This global blocker summary
does not decide whether a particular requested Output is blocked; scope and
dependency resolution are still required. Diagnostic-detail limits are
separate from Runtime resource limits. Distinguish truncating report details
from interrupting validation. Partial validation cannot claim success for
unperformed checks. Runtime limits and precise aggregation policies remain
for later Validator/runtime work.

The H.1 Rust API exposes a structured Validation Report shell containing the
request scope, per-stage states, diagnostics, suppression/truncation state,
completion state and any policy result. An external report may have its own
`kind: "validation_report"` and `format_version`, independent of Project
Format Version. Validation Report is distinct from Render Report, Migration
Report, Control/Analysis Artifacts and execution logs. H.1 provides the Rust
result type; external JSON shape, CLI options, machine-readable output channel and
exit statuses are M5.2 decisions. Exit status reflects requested operation
and policy, not a severity count alone. Do not mix progress or arbitrary
text into machine-readable JSON.

For example, a report could distinguish successful parsing/structure from a
semantic failure and later unchecked stages:

```json
{
  "format_version": 1,
  "kind": "validation_report",
  "checks": {
    "parse": "passed",
    "structure": "passed",
    "semantic": "failed",
    "resolve": "not_checked",
    "runtime": "not_checked",
    "export": "not_checked",
    "publish": "not_checked"
  },
  "diagnostics_truncated": false,
  "diagnostics": [
    {
      "code": "missing_reference",
      "severity": "error",
      "stage": "semantic",
      "message": "Referenced Graph does not exist.",
      "location": {"pointer": "/graphs/song/nodes/piano/graph"},
      "details": {"reference_kind": "graph", "reference_id": "piano_voice"},
      "blocks": ["render"]
    }
  ]
}
```

This is a conceptual example only; the report's version and complete field
contract remain separate from Project Format.

#### Implementation boundary

H.1 implements the `functone-project` crate foundation: initial Rust
diagnostic codes/registry, severity/stage/blocks/details, JSON Pointer,
validated Source Span, logical Definition Location, Related Location,
context/affected scope, external suppression Policy, validation states,
deterministic bounded collection and a Rust Validation Report shell. H.1 does
not implement a Project parser, domain model, Validator or dependency analysis.
H.2–H.9 add the strict parser and base types, Project Data Model, Operation
Catalog, structural reader, canonical serialization, semantic validation and
dependencies, Schema generation, and integration/Native-WASM checks. Runtime-
specific candidate codes need not all be emitted in H. Complete Source Span
coverage and parser recovery are not unconditional requirements. H.3a adds
the typed ID layer and model-wide contracts. H.3b adds the root support types;
H.3c.1 adds Parameter/Builtin Type vocabulary, H.3c.2a adds Time Position and
simple Builtin value types, H.3c.2b adds Control Definition values, and
H.3c.2c adds TypedLiteral/BuiltinValue and structural type matching.
H.3c.2d implements the Typed/Raw `LiteralValue` union, and H.3c.3 implements
Project-owned Port and Analysis Types. H.3c.4a implements `NodeOutputRef`;
H.3c.4b implements `StaticBinding`, `NoteField`, and `NoteFieldError`.
H.3c.4c completes `SignalBinding`; H.3c.5a implements numeric constraints,
H.3c.5b implements Graph `ParameterDefinition`, and H.3c.5c completes their
integration review and layout-record documentation. H.3c is complete. H.3d
Musical Foundations is divided into H.3d.1 Project Pitch/Ratio storage,
H.3d.2 exact numeric comparison, H.3d.3 Tuning Definition, H.3d.4 Tempo Map
Definition, H.3d.5 time/duration review, and H.3d.6 integration/completion.
H.3d.1 implements Project-owned `Pitch` and `Ratio` storage; H.3d.2 adds
exact numeric comparison while preserving their stored numeric kind and Model
Equality; H.3d.3 implements the Project Tuning Definition and its scale
variants while preserving the existing flat JSON tagged union. These stages
do not implement semantic validation. H.3d.4 implements the Project
`TempoMapDefinition`/`TempoChange` types without sample rate or Runtime time
conversion, and preserves the existing `base_bpm`/`changes` JSON structure.
H.3d.5 is a review/documentation milestone: it confirms reuse of the existing
absolute `TimePosition`/`TimeRange` model and the specified Rational relative
beat/duration values, without changing this JSON format or adding a generic
Duration type. Its inventory and implementation boundary notes are recorded
in `H3D5_TIME_AND_DURATION_REVIEW.md`. H.3d.6 completes the Musical
Foundations cross-model review and layout record; its result is documented in
`H3D_COMPLETION.md`. H.3e.1–.5 implement and review the Sequence Model
values; H.3e.6 adds its public-API integration test and final compatibility
review, recorded in `H3E_COMPLETION.md`. H.3e is complete as a Project-owned
value model. H.3f.1–H.3f.6 implement and review the Project-owned Asset and
Control value models; the completion record is in
[`H3F_COMPLETION.md`](H3F_COMPLETION.md). H.3g.1 documents the Graph Model
design and boundary plan in [`H3G_MODEL_DESIGN.md`](H3G_MODEL_DESIGN.md), and
clarifies that Graph Output `source` may be omitted as a saveable semantic
incompleteness. H.3g.2 reviewed and confirmed reuse of the existing Graph
Parameter Definition and Constraints Model without Production changes. H.3g.3
implements Project-owned Graph Input and Output Port Definition values,
reusing the existing Port Types and Bindings without changing their format
rules. H.3g.4 implements the Primitive-only Single/Multiple binding Model and
clarifies the Structural classification of a known input's wrong required
JSON shape versus Semantic arity constraints; it does not change the JSON
representation. H.3g.5 implements Project Model values for `primitive` and
`graph` Nodes, reusing existing IDs and bindings without resolution. H.3g.6a
implements the Sequence Renderer-owned Voice reference and its explicit Graph
Output, Arguments, and Inputs. H.3g.6b adds the `per_note` Renderer Model,
fixed typed defaults, and the U02 optionality contract. H.3g.6c integrates the
three Node Definition variants and common Metadata/Kind API. H.3g.7 implements
the public `GraphDefinition` with its four typed local maps; the Project-wide
GraphId map remains H.3i. H.3g.8–H.3g.9 and H.3h–H.3i remain unimplemented.
Reader, Serializer,
validation, Asset resolution, Control lowering, and Runtime expansion remain
later work.
The existing core, DSP and sequence crates currently expose component-local
error enums and `Result` failures (for example `GraphError`, `AnalysisError`,
`WavError`, `TempoError` and `SequenceError`); they do not provide this shared
Project Diagnostic, Policy or Validation Report model. H must adapt such
failures without weakening Runtime invariants or pretending that a component
error already carries Project locations.

M5.2+ adds actual Runtime Instance Paths and Sequence Provenance, Asset
Resolver/Runtime Lowering/DSP diagnostics, Export and Publish diagnostics,
complete dependency resolution, external JSON Report and CLI integration,
and Render Report linkage. GUI presentation, localization and automatic
repair suggestions remain future extensions. Diagnostics report; they do
not implicitly edit Project data.

### Integrated example project

[`examples/morning_sketch/`](../examples/morning_sketch/README.md) contains a
design-stage integrated Project using the current sequence, tuning, tempo,
Control, Asset, Operation Catalog, Render Target and Export decisions. It
includes deterministic synthetic WAV fixtures and records static validation
results. It is an example and future integration-test fixture, not evidence
that Project loading, Runtime lowering or full-project rendering has been
implemented.

### MP13b bounded WASM Source reference

Early CLI Project v1 can describe `plugin_source` only inside a Sequence
Renderer Voice Graph. The primitive stores a Plugin ID, package version, and
module SHA-256 plus explicit sample rate, mono channel count, seed, and Note
bindings for frequency, amplitude-as-velocity, and gate frames. It never stores
a bundle path, shell command, or host executable. A Native CLI invocation must
separately authorize the matching bundle with `--plugin-bundle ID=PATH` and
must be built with the opt-in `plugin-wasmtime` feature. This is a bounded Early
CLI extension, not a Project Format version change or a general Plugin node
contract. See [MP13b completion](MP13B_COMPLETION.md).
