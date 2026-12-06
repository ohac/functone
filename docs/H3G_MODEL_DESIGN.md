# H.3g Graph Model Design and Boundary Plan

## Scope and status

This document records the H.3g model design agreed after H.3g.1 Step 1
investigation. It is a design reference, not a second Project Format
specification. `PROJECT_FORMAT.md`, `DECISIONS.md`, and the Operation Catalog
remain authoritative for their respective contracts.

H.3g.1 — Specification and Boundary Review, H.3g.2 — Parameter Definition
Reuse and Contract Review, and H.3g.3 — Graph Input and Output Port
Definitions are complete. H.3g.4 through H.3g.9 remain unstarted. H.3g,
H.3h, H.3i, H.3 as a whole, and M5.1 remain incomplete. The next planned
task is H.3g.4, Primitive Input Binding and Multiplicity. The Graph aggregate,
Node, and Project-root Definition types remain unimplemented.

## Existing Project Model foundation

H.3g reuses the following public `functone_project::model` types:

| Concern | Existing types | Current contract |
|---|---|---|
| Persistent IDs | `GraphId`, `NodeId`, `ParameterId`, `InputPortId`, `OutputPortId`, `OperationId`, `TargetId`, `TargetOutputId`, `AssetId`, `SequenceId`, `TuningId`, `TempoMapId`, `NoteEventId`, `SequenceInstanceId` | Typed wrappers over validated `LogicalId`; value equality is by wrapped ID. Named Definition IDs remain outside values as Map keys. |
| Graph Parameter declarations | `ParameterDefinition`, `ParameterConstraints` | `parameter_type`, optional `name`, `description`, `unit`, `constraints`, optional typed `default`; `new(ParameterType)` initializes optional values and constraints empty. |
| Parameter types | `ParameterType`, `EnumChoices`, `BuiltinType` | Closed declared types, including arrays, enum, builtins and semantic/reference types. |
| Literal values | `TypedLiteral`, `LiteralValue` | `TypedLiteral` owns typed values and may contain unresolved typed references; `LiteralValue` distinguishes `Typed` from permitted `Raw` storage. |
| Bindings and references | `StaticBinding`, `SignalBinding`, `NoteField`, `NodeOutputRef` | Static value/reference, signal source, current Note fields and `(NodeId, OutputPortId)` reference pair. No resolution state or Graph ID is embedded. |
| Port types | `PortType`, `AnalysisKind` | Audio, Control, and Analysis subtype; exact equality includes Analysis subtype. |
| Control and builtins | `ControlDefinition`, `ControlCurve`, `ControlPoint<T>`, `ControlInterpolation`, `BuiltinValue` | Owned values; no evaluation, Catalog validation or Runtime conversion. |
| Musical/time values | `TimePosition`, `TimeRange`, `TempoMapDefinition`, `TempoChange`, `TuningDefinition`, `TuningScale`, `Pitch`, `Ratio` | Authored coordinates, context and values; no implicit conversion to Runtime coordinates. |
| Sequence | `SequenceDefinition`, `SequenceDefaults`, `SequenceInstance`, `NoteEvent` | Directly owned values and typed ID references; no hierarchy expansion. |
| Assets | `AssetDefinition`, `AssetPath`, `FileHash`, `AudioAssetFormat` | External Asset declaration; no file lookup or decode. |

The Parameter Definition's exact Rust fields and its non-validating
constructor are in `crates/functone-project/src/model/parameter.rs`.
`TypedLiteral::matches_type()` checks structural type compatibility only. It
does not resolve references, check semantic ranges, or prove Runtime
representability.

| Typed ID | Namespace |
|---|---|
| `GraphId`, `AssetId`, `SequenceId`, `TuningId`, `TempoMapId`, `TargetId` | Project-wide Definition Map keys/references |
| `NodeId` | Local to one Graph Definition's `nodes` Map |
| `ParameterId` | Graph Parameter Map, or the Operation Parameter context named by the Catalog |
| `InputPortId`, `OutputPortId` | A Graph public interface or the specific Node's Catalog-defined interface, as supplied by the use site |
| `TargetOutputId` | Local to its Target's Output Map |
| `NoteEventId`, `SequenceInstanceId` | Local to one Sequence Definition |
| `OperationId` | Stable Project operation vocabulary; not a Graph Definition Map key |

All typed IDs use the shared validated logical-ID grammar, but their Rust
newtypes prevent accidental cross-namespace substitution. A syntactically
valid ID can still be unresolved. `NodeOutputRef` stores only Node ID and
Output Port ID; containing Graph scope is supplied by the binding use site.

## Model retention and Project validity

Four different states must remain distinct:

1. A state the known Rust Model cannot represent.
2. A value the Rust Model can hold, but whose JSON structure is invalid under
   the Project Format.
3. A structurally valid value with a semantic error.
4. A structurally and semantically valid value.

Rust Model retention does not by itself establish Project `Representable`,
`Savable`, or `Renderable` status. G.2's definitions of those states and its
whole-Project Structural Validation versus dependency-scoped Renderability
rules remain authoritative.

| State | Model can hold it? | Normal canonical save? | Classification |
|---|---:|---:|---|
| Invalid typed-ID spelling | No; typed ID construction validates spelling | No | Structural |
| Unknown Node Kind or Port Type | No closed Model variant | No | Structural |
| Lexically valid unknown `OperationId` | Yes | No | Structural: unknown Operation |
| Unknown Catalog Parameter/Input name | A logical ID may be a Map key | No | Structural |
| Known Parameter Default with mismatched type | Yes; public fields retain it | No | Structural |
| Binding variant forbidden at its use site | Common Binding enum may represent it | No | Structural |
| Unresolved typed reference | Yes | Yes, under existing rules | Semantic |
| Graph signal cycle or Graph-definition cycle | Yes, through ID references | Yes | Semantic |
| Graph Output without `source` | Yes, `None` | Yes | Semantic incompleteness |
| Resolved Signal Type mismatch | Yes | Yes | Semantic |
| Semantically invalid Matrix dimensions | Yes, via typed literal structure | Yes, under existing rules | Semantic |

Unknown structure is not converted into `RawLiteral` as a fallback. A valid
`OperationId` string that names no supported operation remains a structural
Project error, even though the standalone typed ID can hold that string.
Constructors for the future Graph Model do not perform Catalog-dependent
validation or reference resolution.

## G-D01–G-D19 decisions

The following decisions are the H.3g design contract. Concrete Rust type
names, modules and API details remain for the listed implementation stage
unless stated otherwise.

| ID | Decision | Status and contract |
|---|---|---|
| G-D01 | Graph Output Source | **Fixed:** Output Definition stores `Option<SignalBinding>`. |
| G-D02 | Omitted source | **Fixed:** `None` means unconnected Output; known, saveable Semantic Error. |
| G-D03 | Null source | **Fixed:** JSON `null` is Structural Error. |
| G-D04 | Canonical omitted source | **Fixed:** omit the `source` field for `None`; do not emit null. |
| G-D05 | Multiplicity type | **Fixed:** Single/Multiple Input value is only for Primitive Node Inputs. |
| G-D06 | Single vs Multiple | **Fixed:** retain distinct structures; do not normalize one into the other. |
| G-D07 | Multiple order and duplicates | **Fixed:** preserve order and repeated Bindings; no sorting/deduplication. |
| G-D08 | Graph Input default | **Fixed in H.3g.3:** `Option<SignalBinding>`; Project Format-valid values remain literal Constant Control only. |
| G-D09 | Unknown Operation | **Fixed:** a lexically valid `OperationId` can be held by the Model, but an unknown Operation is Structural Error and not normally saveable. |
| G-D10 | Retention vs Savability | **Fixed:** Rust value retention is not a Project validity or saveability claim. |
| G-D11 | Graph Instance scopes | **Fixed:** distinguish parent references from child destination Map keys; do not duplicate parent Graph ID in Binding. |
| G-D12 | Parameter Definition | **Fixed:** reuse existing `ParameterDefinition` and `ParameterConstraints`. |
| G-D13 | Port vocabulary | **Fixed:** reuse `PortType` and `AnalysisKind`. |
| G-D14 | Sequence Renderer Mode | **Fixed:** current supported mode is `per_note`; no future modes are added now. |
| G-D15 | Voice Binding | **Fixed:** reuse `StaticBinding`, `SignalBinding` and `NoteField`; preserve context restrictions. |
| G-D16 | ID ownership | **Fixed:** Definition IDs are external Map keys, not duplicate fields in Definition values. |
| G-D17 | Ownership | **Fixed direction:** use `BTreeMap` for named maps, `Vec` for meaningful ordered collections, and independent ownership. |
| G-D18 | Box decisions | **Deferred:** evaluate only from H.3g.8 measurements; no speculative Box policy. |
| G-D19 | Stages | **Fixed:** use the nine H.3g stages listed below. |

## H.3g stages, dependencies and completion criteria

| Stage | Name | Scope and dependency | Completion evidence |
|---|---|---|---|
| H.3g.1 | Specification and Boundary Review | Investigate Project Format, existing Model and Runtime; settle model-level contracts and report residual decisions. | Design and boundary record complete; no implementation. Complete in this documentation step. |
| H.3g.2 | Parameter Definition Reuse and Contract Review | Reuse H.3c.5a/b types; verify existing contract and add only necessary test coverage. No temporary Graph aggregate or wrapper. | Contract reviewed; required test evidence present. Can complete without Production change. |
| H.3g.3 | Graph Input and Output Port Definitions | Reuse `PortType`/`AnalysisKind`; define public Graph Input and Output values. Operation Ports remain H.4 Catalog-owned. Complete: public types, contract tests and review are recorded below. | Input/Output fields, optionality, source behavior and tests match this document and Project Format. |
| H.3g.4 | Primitive Input Binding and Multiplicity | Define and implement the Primitive-only Single/Multiple input value. | Missing, Single, Multiple (including empty and one item), order and duplicates preserved; diagnostic classification only where specified. |
| H.3g.5 | Primitive and Graph Instance Nodes | Define both Node payloads using `OperationId`, Graph ID and existing binding types. No Catalog or resolution. | All fields and scopes represented without embedded target Definitions; semantic references retained. |
| H.3g.6 | Sequence Renderer and Voice Model | Define current `per_note` mode, renderer fields and Voice bindings. May split into 6a Voice, 6b Renderer, 6c Node enum/common API. | Field optionality/default rules, NoteField/Gate restrictions and node integration confirmed. |
| H.3g.7 | Graph Definition | Aggregate Graph metadata, Parameter/Input/Node/Output maps. No Project-wide Graph map. | Empty Graph, field order, map ownership and model behavior tested. |
| H.3g.8 | Boundary and Model Layout Review | Review Model/Runtime boundary and measure layouts/ownership; only measured evidence may justify structural change. | Native/WASM layout and ownership findings recorded; no unsupported ABI claims. |
| H.3g.9 | Integration and Completion | Public API integration, final format review, required platform checks and completion record. | Integration and checks pass; only then mark H.3g complete. |

H.3g.5's generic Primitive payload can store the stable Operation ID and
binding maps before H.4 exists. Operation-specific names, defaults, type and
arity checks, conditional Port declarations, and Runtime mapping remain
Catalog concerns. H.3g does not reproduce the Operation Catalog.

## Project Format to Rust Model mapping

“Canonical” below means the intended future H.6 output. Input JSON may omit
maps where the Project Format says omission is equivalent to an empty map.
Candidate names are not yet public API commitments.

| JSON location | Field | Input / canonical presence | JSON shape | Existing Rust type | New type or candidate | Constraint owner |
|---|---|---|---|---|---|---|
| `/graphs/{GraphId}` | Graph identity | Required as key | Object Map key | `GraphId` | None; outer key | Reader / Structural |
| Graph | `name`, `description` | Optional / omit None | String | None | `Option<String>` on Graph Definition | Model retention |
| Graph | `parameters` | May omit as empty / emit map | ID-keyed Object | `ParameterId`, `ParameterDefinition` | `BTreeMap<ParameterId, ParameterDefinition>` | Structural plus Semantic |
| Graph | `inputs` | May omit as empty / emit map | ID-keyed Object | `InputPortId`, `PortType` | Graph Input Definition map | Structural plus Semantic |
| Graph Input | `type` | Required | Port Type tagged object | `PortType`, `AnalysisKind` | None | Structural |
| Graph Input | `name`, `description` | Optional / omit None | String | None | Optional strings | Model retention |
| Graph Input | `default` | Optional / omit None | Control Constant containing literal Static Binding | `SignalBinding`, `StaticBinding`, `LiteralValue`, `TypedLiteral` | `Option<SignalBinding>` preferred | Structural context; Semantic type/resolution |
| Graph | `nodes` | May omit as empty / emit map | Node ID keyed Object | `NodeId` | `NodeDefinition` enum candidate | Structural plus Semantic |
| Node common | `kind` | Required | Tagged union | Existing tag APIs only | Primitive / Graph Instance / Sequence Renderer variants | Structural |
| Node common | `name`, `description` | Optional / omit None | String | None | Optional strings on variants or common representation | Model retention |
| Primitive | `op` | Required | Operation ID string | `OperationId` | None | Structural membership; Catalog |
| Primitive | `parameters` | May omit as empty / emit map | Parameter ID → Static Binding | `ParameterId`, `StaticBinding` | Primitive Node field | Structural plus Catalog/Semantic |
| Primitive | `inputs` | May omit as empty / emit map | Input ID → Binding or Catalog-declared ordered array | `InputPortId`, `SignalBinding` | Single/Multiple candidate, Primitive-only | Structural form; Catalog/Semantic constraints |
| Primitive | Outputs | Not repeated in Node | Catalog-defined named Ports | `OutputPortId`, `PortType` | No Node-owned output copy | Operation Catalog / Lowering |
| Graph Instance | `graph` | Required | GraphId string | `GraphId` | Graph Instance Node field | Structural syntax; Semantic resolution |
| Graph Instance | `arguments` | May omit as empty / emit map | Child Parameter ID → Static Binding | `ParameterId`, `StaticBinding` | Graph Instance field | Structural plus Semantic |
| Graph Instance | `inputs` | May omit as empty / emit map | Child InputPortId → Signal Binding | `InputPortId`, `SignalBinding` | Graph Instance field | Structural plus Semantic |
| Graph Instance | Outputs | Not repeated | Referenced Graph interface | `OutputPortId`, `PortType` | Derived during resolution | Semantic / Lowering |
| Sequence Renderer | `mode` | Required | `per_note` tag | None | `SequenceRendererMode::PerNote` candidate | Structural |
| Sequence Renderer | `sequence`, placement and transforms | Some required to render; omissions/defaults per field below | Static Binding | `StaticBinding`, `TypedLiteral` and existing value IDs | Sequence Renderer fields | Structural plus Semantic / Lowering |
| Sequence Renderer | `voice` | Required structural config | Object | `GraphId`, `OutputPortId`, existing Bindings | Voice Definition candidate | Structural plus Semantic |
| Voice | `arguments` | May omit as empty / emit map | Parameter ID → Static Binding | `ParameterId`, `StaticBinding`, `NoteField` | Voice field | Structural context; Semantic type/resolution |
| Voice | `inputs` | May omit as empty / emit map | Input ID → Signal Binding | `InputPortId`, `SignalBinding` | Voice field | Structural context; Semantic type/resolution |
| Graph | `outputs` | May omit as empty / emit map | Output ID keyed Object | `OutputPortId`, `PortType`, `SignalBinding` | Graph Output Definition map | Structural plus Semantic |
| Graph Output | `type` | Required | Port Type tagged object | `PortType`, `AnalysisKind` | None | Structural |
| Graph Output | `name`, `description` | Optional / omit None | String | None | Optional strings | Model retention |
| Graph Output | `source` | Optional / omit None | Existing Graph Output Signal Binding | `SignalBinding` | `Option<SignalBinding>` | Omission Semantic; malformed value Structural; resolution/type Semantic |
| `mix_matrix` Primitive | variable Audio inputs | Required shape determined by Catalog; array may be empty if representable | Ordered Signal Binding array | `SignalBinding`, `TypedLiteral::Array` | Primitive Multiple value | Catalog / Semantic / Runtime constraints |
| `mix_matrix` Primitive | `matrix` | Required | Nested ordered number arrays | `TypedLiteral`, `FiniteF64` | None required by H.3g | Catalog, Semantic and Runtime Lowering |

### Sequence Renderer binding types and missing-value rules

All renderer settings use `StaticBinding` with `literal` or lexical
containing-Graph `parameter` forms. Existing Parameter Type contracts are:

| Field | Parameter Type | Existing fixed default or omission rule |
|---|---|---|
| `sequence` | `sequence_ref` | No fixed default; required for rendering |
| `placement` | `time_position` | Fixed frame-zero default; canonical form emits explicit literal |
| `tuning` | `tuning_ref` | Optional; resolve through existing Sequence/Project rules |
| `tempo_map` | `tempo_map_ref` | Optional; resolve through existing Sequence/Project rules |
| `tempo_origin` | `rational` | Optional; existing origin rules apply |
| `transpose` | `i64` | Fixed zero default; canonical form emits explicit literal |
| `time_scale` | `rational` | Fixed 1/1 default; canonical form emits explicit literal |
| `amplitude_scale` | `f64` | Fixed 1.0 default; canonical form emits explicit literal |
| `repeat` | `u32` | Fixed 1 default; canonical form emits explicit literal |
| `output_channels` | `u32` | No inferred default; positive explicit value required to render |

Mode and Voice are required structural configuration. The listed required
render settings may be missing in a known incomplete Graph and remain
saveable; they are not silently supplied at execution unless a fixed default
is explicitly specified above. H.3g.6 will settle precise Rust Optionality,
construction defaults and how the fixed defaults are materialized. It must not
conflate JSON input omission, Model field presence, canonical output, and
render-time requirement.

## Graph Output Source contract (resolution of S01)

The Graph Output `type` is required. `name`, `description` and `source` are
optional. Omitted `source` means an unconnected Output Definition and is a
Semantic Error, but does not prevent ordinary Project saving. A valid source
is retained using the existing Graph Output Binding forms. `null`, an empty
object, an unknown Binding kind, or a Binding forbidden in this context is a
Structural Error. An allowed Binding with an unresolved Node/Port reference or
resolved type mismatch is a Semantic Error.

`OutputPortDefinition.source` is designed as `Option<SignalBinding>`. Canonical
serialization omits `source` for `None`; it never writes `null`. A future
Reader accepts omission. A future Draft 2020-12 Schema must not list `source`
as required, while constraining it to a valid Graph Output Binding whenever
present. This applies only to this field; it does not create a general JSON
null policy or alter other optional fields.

The missing source affects renderability of that Output and any dependent
Target, according to its selected Output dependency closure. It does not make
an unrelated healthy Output unrenderable. This retains the existing G.2
dependency-scoped renderability contract. This design clarification does not
change Project Format Version, Diagnostic codes, severity, or Registry.

## Primitive Input Binding and multiplicity

The agreed conceptual shape is:

```rust
enum PrimitiveInputBinding {
    Single(SignalBinding),
    Multiple(Vec<SignalBinding>),
}
```

This is a design candidate, not a public type commitment. It applies only to
Primitive Node Input values. Graph Instance Inputs, Voice Inputs and Graph
Output Sources retain one `SignalBinding` per destination/source.

Absent Map key, `Single(binding)`, one-element `Multiple`, multi-element
`Multiple`, and empty `Multiple` remain distinct. Multiple order and duplicate
bindings are retained. The Model never sorts, deduplicates, or converts between
Single and Multiple. Operation Catalog declarations determine which shape,
count, names and types are valid. The exact Structural/Semantic classification
for a known input assigned the wrong multiplicity shape remains U03 for H.3g.4
unless the format/Catalog review there establishes it from existing text.

For `mix_matrix`, matrix columns follow the flattened order of bindings, then
the Channel order of each bound Audio input. Binding count and matrix column
count are not the same quantity: Audio Channel counts determine the combined
matrix width. H.3g does not validate dimensions or add channel counts to
`PortType`.

## Primitive and Graph Instance Node design

The Primitive Node holds the stable `OperationId`, optional metadata, a
Parameter ID to `StaticBinding` map, and a Primitive-only Input ID to
Single/Multiple value map. Operation-specific Outputs are not duplicated in
the Node. There is no per-Operation Rust Node variant, copied Catalog, or
dynamic general-purpose port-expression evaluator.

The Graph Instance Node holds a `GraphId`, optional metadata, an Arguments map
and an Inputs map. It references a Graph Definition by ID and never owns or
copies that Definition. Its Output Ports come from the referenced Graph.

| Reference or Map role | Scope |
|---|---|
| Graph Instance `graph` value | Project-wide Graph Definition Map |
| `arguments` Map key | Child Graph Parameter |
| Parameter reference inside an Argument Binding | Parent/containing Graph |
| `inputs` Map key | Child Graph public Input Port |
| Graph Input or Node Output reference inside an Input Binding | Parent/containing Graph |
| Instance Output Port | Referenced child Graph public Output |

The Binding does not duplicate a parent Graph ID. Valid dangling references
and Graph cycles remain ID values in the Model. Resolution, cycle detection,
Graph expansion and lowering are later responsibilities.

## Sequence Renderer and Voice design

The only current Mode is `per_note`. A closed `PerNote`-equivalent Rust type
is the preferred design; no speculative future Mode is added. The renderer is
a Project orchestration Node, not a Primitive Operation. It holds the listed
settings as authored Static Bindings and a Voice Definition containing a
Graph ID, selected Output Port ID, Arguments map and Inputs map. The selected
Voice output is required to resolve to Audio; that check is not in a Model
constructor.

Voice Arguments reuse `StaticBinding` and may use NoteField directly. Voice
Inputs reuse `SignalBinding`, with `note_gate` allowed only there. The five
NoteFields and their types are:

| Note Field | Parameter Type |
|---|---|
| `frequency_hz` | `f64` |
| `amplitude` | `f64` |
| `duration_frames` | `frame_count` |
| `gate_frames` | `frame_count` |
| `start_frame` | `frame_position` |

Direct NoteField is allowed only in Voice Arguments and must match the
destination Parameter Type. Within a Constant Signal Binding in a Voice Input,
only `frequency_hz` and `amplitude` are allowed because Constant supplies
`f64`. `note_gate` is a separate Control Signal Binding only for Voice Inputs;
it is not a NoteField, general Graph source or ControlDefinition variant.
These existing H.3c contracts are not widened by H.3g.

## Definition aggregation and ID ownership

Graph Definition aggregates its optional metadata and four local maps:

```rust
struct GraphDefinition {
    name: Option<String>,
    description: Option<String>,
    parameters: BTreeMap<ParameterId, ParameterDefinition>,
    inputs: BTreeMap<InputPortId, InputPortDefinition>,
    nodes: BTreeMap<NodeId, NodeDefinition>,
    outputs: BTreeMap<OutputPortId, OutputPortDefinition>,
}
```

This is a conceptual layout, not a committed public declaration. GraphId
remains the outer Project Map key and H.3i owns the Project root and Graph Map.
ParameterId, InputPortId, NodeId and OutputPortId are keys in their named
local namespaces. No independent Graph-wide Edge List, reverse index,
topological order or Runtime Graph is stored; connections remain on Node
Inputs and Graph Output Sources.

Use direct ownership, public fields and only necessary constructors following
existing Model precedent. Clone produces independent owned data and retains
persistent IDs. Definition deletion does not delete referring values; changing
an ID does not rewrite references. Do not introduce a common Metadata wrapper,
Graph Builder, Map wrapper, shared ownership or interior mutability without
separate evidence and design approval.

## Runtime boundary

The existing DSP `AudioGraph` uses numeric `NodeId = u32` and `PortId = u32`,
stores ordered input/output type vectors and edges as
`Vec<(NodeId, PortId, NodeId, PortId)>` (`crates/functone-dsp/src/lib.rs`).
Its `add_node` derives Runtime arity/types from `AudioOp`; `connect` checks
numeric port ranges, exact Runtime type equality, one connection per input,
and cycles. Project names and IDs require explicit lowering/mapping. The
Project `PortType`/`AnalysisKind` are separate from Runtime `PortType` and
Analysis enums.

Project Primitive `OperationId` maps through a future H.4 Operation Catalog
to a Runtime `AudioOp`. Project Graph Instances require Project-layer
reference resolution/expansion; Runtime `AudioGraph` is not the Project Graph
Definition store. Sequence Renderer and Voice require orchestration over
existing sequence planning and typed Runtime Graph behavior; they are not a
single DSP operation.

Static Parameters are resolved while building Runtime operations. Signal
Bindings provide evaluated Audio, Control or Analysis signals. They are not
interchangeable. Runtime `ControlSignal`, `AnalysisData`, `AudioGraph`,
`RenderKey`, `MemoryRenderCache`, and `Reproducibility` remain runtime concerns.
Do not conflate Project Model Equality, Runtime `PartialEq`, Runtime Content
Hash, or Signal Equivalence. Model equality does not evaluate Bindings, expand
Graphs, optimize Nodes or render signals. `functone-project` gains no Runtime
dependency.

## Layout review plan

H.3g.8 will measure size/alignment and relevant owned storage for
`ParameterDefinition`, Input/Output Port Definitions, Primitive Input Binding,
Primitive Node, Graph Instance, Voice, Sequence Renderer, Node Definition enum,
Graph Definition, Map elements and their owned payloads. Compare Native and
WASM targets supported by the established measurement workflow. Candidate
workloads include Primitive-heavy, Graph-Instance-heavy, Sequence-Renderer
mixtures, and Multiple-Input-heavy Graphs.

Possible comparisons include inline Node variants, boxing only large
variants, boxing all Node variants, or boxing selected large payloads. The
initial design avoids speculative boxing; only H.3g.8 measurements may justify
changing ownership. No ABI guarantee follows from measured Rust layouts.

## H.3g.9 integration plan

The eventual public-API scenario is tentatively named Graph Sketch. Candidate
coverage includes Graph Parameters, public Inputs/Outputs, Primitive and Graph
Instance Nodes, Sequence Renderer and Voice, NoteField/NoteGate, Control,
Asset references, Single/Multiple Inputs, Mix Matrix, Audio/Control/Analysis
Outputs, disconnected Outputs, unresolved references, signal and definition
cycles, Clone independence, deletion with retained references, and Model
Equality. H.3g.9 determines exact tests and assertions. Use local GraphId maps;
do not preempt H.3i Project Root. This plan does not implement a resolver,
validation, expansion or rendering algorithm.

## H.3g.1 investigation findings

| Finding | Disposition |
|---|---|
| S01 — Output `source` presence conflict | Resolved by the Output Source contract above and the matching clarification in `PROJECT_FORMAT.md`. |
| D01 — Single/Multiple Primitive Input | Conceptual Primitive-only union fixed; exact API and multiplicity diagnostic classification remain H.3g.4. |
| D02 — Graph Instance scopes | Parent/child destination and Binding reference scopes recorded above. |
| T01 — Parameter Definition overlap | H.3g.2 is reuse and contract review; Graph Map integration is H.3g.7. |
| S02 — no generated Schema file | Expected: Schema generation is H.8; not a format inconsistency. |
| R01 — `Envelope::value_at` linear overflow | Remains an open Runtime issue in `OPEN_QUESTIONS.md`; H.3g.1 does not alter it. |

## Detailed design questions

| ID | Question | Owner | Current boundary |
|---|---|---|---|
| U01 | Final Graph Input Default storage type | H.3g.3 | **Resolved:** `Option<SignalBinding>`; only a Control input with a Constant containing a literal F64 remains Project Format-valid. |
| U02 | Renderer field Optionality and default materialization | H.3g.6 | For each field distinguish JSON omission, Model absence, canonical output, explicit fixed default and render-time requirement. |
| U03 | Diagnostic classification for Single/Multiple shape mismatch | H.3g.4 | Check the existing Format/Catalog contract; leave unresolved only if those sources do not decide it. |

U01 is resolved by H.3g.3 below. U02 and U03 are bounded implementation-design
questions and do not block completed stages. Keep them in this document unless
the repository's general OPEN_QUESTIONS policy requires broader tracking.

## H.3g.2 Parameter Definition reuse and contract review

H.3g.2 reviewed the H.3c.5a/b implementation and reuses the existing
`ParameterDefinition` and `ParameterConstraints` directly. No Graph-specific
duplicate, wrapper, Map type or Production API is needed. In
`crates/functone-project/src/model/parameter.rs`, `ParameterDefinition` has
public fields `parameter_type: ParameterType`, `name: Option<String>`,
`description: Option<String>`, `unit: Option<String>`,
`constraints: ParameterConstraints`, and `default: Option<TypedLiteral>`.
`ParameterDefinition::new(parameter_type)` sets metadata and default to
`None`, and both bounds to `None`; it does not validate later edits. Both
types derive `Debug`, `Clone`, `PartialEq`, and `Eq`; constraints additionally
derive `Default` and expose `is_empty()`.

The existing Project Format correspondence remains authoritative:
`type` is required; `name`, `description`, `unit`, `constraints`, and `default`
are optional. The Parameter ID belongs to the containing Map key. Canonical
serialization omits absent metadata/default and empty constraints, while
retaining explicitly empty metadata strings. The Model preserves `None`
separately from typed zero, `false`, empty string and empty array; it supplies
no implicit type-based default. A Parameter default is a direct
`TypedLiteral`, not a `StaticBinding`: it cannot refer to another Parameter or
use a NoteField. Bindings are separately owned values that may retain a
`ParameterId` without owning or resolving its definition.

`TypedLiteral::matches_type()` checks structural value/type correspondence,
including exact enum membership and recursive array element compatibility.
It does not resolve typed references or enforce numeric ranges, constraints,
runtime bounds, or other semantic rules. A known typed default mismatch can
remain in this mutable Rust Model and is detectable with `matches_type()`, but
Project Format classifies that mismatch as Structural Error and does not
consider it normally savable. This distinction does not change G.2's formal
Readable/Representable/Savable states. No Reader, Serializer, Validator,
Default evaluation, or constraint application was added.

`ParameterConstraints` owns optional inclusive `min` and `max` as
`Option<TypedLiteral>`. The Project Format allows these bounds for ordered
numeric Parameter Types and requires their literal types to correspond to
the declared type. Wrong-typed or non-numeric specified bounds are structural
errors; correctly typed reversed bounds (`min > max`) and Defaults or
Arguments outside a valid range are semantic errors. The Model retains
representable mismatched, non-numeric, reversed, or out-of-range data without
repair. `is_empty()` reports only whether both bound fields are `None`; it
does not determine whether the constraints are applicable or valid. Metadata,
bounds and defaults participate in derived Model equality and owned Clone.
No clamping, reordering, deletion, or type-change conversion occurs.

### P01–P14 coverage review

| ID | Result | Evidence and scope |
|---|---|---|
| P01 | Covered | `parameter_definition_new_is_const_and_initializes_all_optional_fields` checks the constructor over all 20 Parameter Types. |
| P02 | Covered | `parameter_definition_public_fields_retain_metadata_and_authored_values` checks `None` versus empty and retains whitespace, line breaks, Unicode and normalization forms. |
| P03 | Covered | `parameter_definition_accepts_all_typed_literal_variants_as_authored_defaults` checks omission against typed zero, `false`, empty String, empty Array and signed floating zero. |
| P04 | Covered | The same test checks a representative matching Default for every Parameter Type; `typed_literal_matches_exactly_one_of_all_twenty_parameter_types` verifies exact typed matching. |
| P05 | Covered | `parameter_definition_type_edits_preserve_incompatible_authored_data` and `parameter_definition_preserves_structurally_and_semantically_invalid_states` retain mismatches; `matches_type()` reports incompatibility. |
| P06 | Covered | `parameter_constraints_default_and_empty_state_depend_only_on_bounds` and `parameter_definition_reuses_constraints_in_all_four_bound_states` cover empty, min-only, max-only and both-bound states. |
| P07 | Covered | `parameter_constraints_preserve_inconsistent_bounds_and_model_equality` and `parameter_definition_preserves_structurally_and_semantically_invalid_states` cover reversed, wrong-typed, non-numeric and out-of-range representable data. |
| P08 | Covered | `parameter_constraints_clone_keeps_owned_bounds_independent` and `parameter_definition_clone_copies_owned_fields_independently` edit Clone-owned values and check the original. |
| P09 | Covered | `parameter_definition_equality_includes_each_field_and_authored_order` and the constraints equality test check field identity, authored enum order and signed zero. |
| P10 | Supplemented | `parameter_definition_ids_and_bindings_remain_independent` in `tests/parameter_definition_contract.rs` places equal Definitions under distinct `ParameterId` keys; no ID is embedded in the value. |
| P11 | Supplemented | The same public-API integration test holds `StaticBinding::Parameter` separately from the corresponding Definition values and confirms distinct references remain distinct. |
| P12 | Covered | `static_binding_has_three_explicit_kinds_and_accepts_contextual_values` retains a lexically valid missing Parameter ID; binding equality tests compare its ID payload. |
| P13 | Supplemented | The integration test removes one Map entry and asserts the existing Binding still carries its ID while the other Definition remains. |
| P14 | Supplemented | The integration test changes one Definition's declared type, confirms its old Default remains and mismatches via `matches_type()`, and verifies both external Bindings remain unchanged. |

The single added public-API integration test fills the Map/Definition/Binding
composition gap across P10, P11, P13 and P14; it does not introduce a
temporary Graph type. Existing Unit Tests were sufficient for P01–P09 and
P12, so no duplicate boundary tests were added. Full graph-map integration,
Graph-scoped binding behavior and final cross-model composition remain for
H.3g.7/H.3g.9.

The review found no H.3g.2-blocking Model defect or Project Format conflict.
No Production code, value specification, Cargo manifest or dependency changed.
H.3g.2 is complete. U01 was assigned to H.3g.3 and is resolved below; U02
remains with H.3g.6 and U03 with H.3g.4. The known `Envelope::value_at`
Runtime interpolation issue remains unresolved.

## H.3g.3 Graph Input and Output Port Definitions

The public `functone_project::model` module now exports
`InputPortDefinition` and `OutputPortDefinition` from the private
`model::port` module. Both are standalone Graph-interface values, not
Operation Catalog declarations. Each has public fields `port_type: PortType`,
`name: Option<String>`, and `description: Option<String>`. Inputs additionally
hold `default: Option<SignalBinding>`; Outputs hold `source:
Option<SignalBinding>`. Both provide `new(port_type)`, derive `Debug`, `Clone`,
`PartialEq`, `Eq`, and intentionally do not implement `Default`. Their IDs are
external `InputPortId`/`OutputPortId` Map keys. The constructors initialize
all optional fields to `None` and perform no validation, resolution,
evaluation, or type conversion.

This resolves U01: Graph Input defaults use `Option<SignalBinding>`. That
choice reuses the common binding vocabulary and preserves modelable edits
without making every stored form Project Format-valid. Under the current
format, only a Control input with a Constant whose nested Static Binding is a
literal F64 is an allowed default. The Model can also retain absent defaults,
zero-valued Constants, wrong-typed Constants, Parameter and NoteField
Constants, Graph Input, Node Output, and Note Gate bindings; forbidden forms
remain invalid at that use site. Audio and Analysis defaults can be retained
in the Rust value but are not made valid Project data. No validator was added.

Output `source: None` retains the H.3g.1 contract: it is an unconnected,
saveable but semantically incomplete Output, serialized canonically by
omitting `source`. A present `Some` retains the authored binding without
proving that its reference resolves or that its resolved signal matches the
declared `PortType`. Port type edits do not remove or convert a stored
Default/Source. No resolver, validator, Reader, Serializer, or Schema was
added. The existing exact Project `PortType` equality—including all nine
`AnalysisKind` variants—remains unchanged; channel count and Control units are
not added to type identity.

### GP-D01–GP-D15 implementation record

| ID | Outcome |
|---|---|
| GP-D01 | Implemented separate Input and Output structs. |
| GP-D02 | Reuses existing `PortType`; no new signal vocabulary. |
| GP-D03 | Resolved U01 as `Option<SignalBinding>` for Input defaults. |
| GP-D04 | Output source is `Option<SignalBinding>`. |
| GP-D05 | Optional owned Name and Description are retained. |
| GP-D06 | IDs are external Map keys, not struct fields. |
| GP-D07 | Both expose `new(port_type)`. |
| GP-D08 | Constructors initialize every optional field to `None`. |
| GP-D09 | Public fields are the editing API. |
| GP-D10 | Both derive `Debug`, `Clone`, `PartialEq`, `Eq`. |
| GP-D11 | Neither implements `Default`. |
| GP-D12 | Changing `port_type` does not alter its Default or Source. |
| GP-D13 | Bindings and metadata remain independently owned; no Box/Arc. |
| GP-D14 | Constructors do not validate, resolve, or evaluate. |
| GP-D15 | Both types are in private `model::port`, re-exported from `model`. |

### I01–I10, O01–O11, C01–C06 coverage

| ID | Result | Evidence |
|---|---|---|
| I01 | New test | `graph_port_constructors_metadata_and_equality_preserve_values` iterates all `PortType::ALL` values, including Audio, Control and nine Analysis subtypes. |
| I02 | New test | The same test asserts all optional Input fields start as `None` for each type. |
| I03 | New test | It compares `None` with `Some("")` independently for Name and Description and checks Unicode/whitespace retention. |
| I04 | New test | `graph_input_defaults_retain_binding_forms_and_edits` retains a typed F64 Constant. |
| I05 | New test | It distinguishes absent default, explicit positive zero and negative zero under existing bitwise Model Equality. |
| I06 | New test | It retains Constant Parameter, NoteField, wrong-typed literal, Graph Input, Node Output and Note Gate forms without validating them. |
| I07 | New test | It retains an F64 Constant on Audio and Analysis inputs; no default is synthesized. |
| I08 | New test | Changing the input type from Audio to Analysis leaves the authored default unchanged. |
| I09 | New test | It edits cloned port type, metadata and binding and verifies the original Input remains unchanged. |
| I10 | New test | Constructor and metadata/default variations differ independently; all fields participate in derived equality. |
| O01 | New test | `graph_port_constructors_metadata_and_equality_preserve_values` constructs Outputs for all eleven port types. |
| O02 | New test | It asserts all optional Output fields start as `None`. |
| O03 | New test | It distinguishes omitted Name/Description from explicit empty strings. |
| O04 | New test | `graph_output_sources_clone_equality_and_external_ids_are_independent` checks `None` stays absent and differs from a present unresolved source. |
| O05 | New test | It retains a Node Output with unresolved Node and Output Port IDs. |
| O06 | New test | It retains an unresolved Graph Input Port reference. |
| O07 | New test | The Node Output and Graph Input fixtures preserve their missing IDs exactly. |
| O08 | New test | It retains Note Gate as a representable binding without claiming it is permitted at this use site. |
| O09 | New test | It edits a cloned Output's type while preserving its stored source. |
| O10 | New test | It edits nested Node/Port IDs, type and metadata on an Output Clone, then removes its source; the original stays unchanged. |
| O11 | New test | It varies Output type, each metadata field and Source separately and checks inequality. |
| C01 | New test | A local `BTreeMap<InputPortId, InputPortDefinition>` stores and looks up the input by its external key. |
| C02 | New test | A local `BTreeMap<OutputPortId, OutputPortDefinition>` stores and looks up the output by its external key. |
| C03 | Existing compile-fail doctest | `model/mod.rs` verifies an `OutputPortId` cannot be passed where an `InputPortId` is required. |
| C04 | New test | Output definitions with Analysis `Peaks` and `Levels` are unequal. |
| C05 | New test | Editing Definitions leaves their Map keys present and unchanged. |
| C06 | New test | After removing Input/Output definitions from local Maps, separately owned `GraphInput`/`NodeOutput` bindings still retain the port IDs. |

The new public-API coverage is in
`crates/functone-project/tests/graph_port_definitions.rs`. It tests value
construction and retention only; it does not claim to diagnose Structural or
Semantic errors. Typed-ID compile-time separation relies on the existing
compile-fail doctest, so no duplicate compile-fail example was added. No
coverage item is deferred for the two port value types. Context validation,
reference resolution, Graph aggregation, and final cross-model integration
remain with later H.3g stages.

H.3g.3 is complete with no blocking finding. No Project Format value rule,
Runtime, DSP, dependency, or resource limit changed. H.3g.4 owns Primitive
Input multiplicity and U03; H.3g.6 still owns U02. The known
`Envelope::value_at` interpolation issue remains open and unchanged.

## Verification boundaries

H.3g.1–H.3g.3 establish specification, existing Parameter contract, and
public Graph port value types only. They do not claim that a Graph aggregate,
Nodes, Reader, Serializer, Schema, Semantic Validation, Runtime Lowering,
Resolver, or Graph execution exists. The H.3g.9 completion criteria in the
roadmap remain future acceptance criteria; they are not achieved by these
stages.
