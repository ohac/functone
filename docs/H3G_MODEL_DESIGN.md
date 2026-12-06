# H.3g Graph Model Design and Boundary Plan

## Scope and status

This document records the H.3g model design agreed after H.3g.1 Step 1
investigation. It is a design reference, not a second Project Format
specification. `PROJECT_FORMAT.md`, `DECISIONS.md`, and the Operation Catalog
remain authoritative for their respective contracts.

H.3g.1 — Specification and Boundary Review is complete. H.3g.2 through
H.3g.9 remain unstarted. H.3g, H.3h, H.3i, H.3 as a whole, and M5.1 remain
incomplete. The next planned task is H.3g.2, Parameter Definition Reuse and
Contract Review. No Production Graph, Node, or Port Definition types are
implemented by this documentation step.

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
| G-D08 | Graph Input default | **Preferred candidate:** `Option<SignalBinding>`; final representation is H.3g.3. Allowed values remain literal Constant Control only. |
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
| H.3g.3 | Graph Input and Output Port Definitions | Reuse `PortType`/`AnalysisKind`; define public Graph Input and Output values. Operation Ports remain H.4 Catalog-owned. | Input/Output fields, optionality, source behavior and tests match this document and Project Format. |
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
| U01 | Final Graph Input Default storage type | H.3g.3 | Prefer `Option<SignalBinding>`; compare with narrower representations and existing Binding contracts. Only literal Constant Control remains valid. |
| U02 | Renderer field Optionality and default materialization | H.3g.6 | For each field distinguish JSON omission, Model absence, canonical output, explicit fixed default and render-time requirement. |
| U03 | Diagnostic classification for Single/Multiple shape mismatch | H.3g.4 | Check the existing Format/Catalog contract; leave unresolved only if those sources do not decide it. |

These are bounded implementation-design questions and do not block completion
of H.3g.1. Keep them in this document unless the repository's general
OPEN_QUESTIONS policy requires broader tracking.

## Verification boundaries

H.3g.1 verifies the specification and design boundary only. It does not claim
that Graph Model code, Reader, Serializer, Schema, Semantic Validation,
Runtime Lowering, Resolver, or Graph execution exists. The H.3g.9 completion
criteria in the roadmap remain future acceptance criteria; they are not
achieved by this design record.
