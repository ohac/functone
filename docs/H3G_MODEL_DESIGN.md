# H.3g Graph Model Design and Boundary Plan

## Scope and status

This document records the H.3g model design agreed after H.3g.1 Step 1
investigation. It is a design reference, not a second Project Format
specification. `PROJECT_FORMAT.md`, `DECISIONS.md`, and the Operation Catalog
remain authoritative for their respective contracts.

H.3g.1 — Specification and Boundary Review, H.3g.2 — Parameter Definition
Reuse and Contract Review, H.3g.3 — Graph Input and Output Port Definitions,
H.3g.4 — Primitive Input Binding and Multiplicity, and H.3g.5 — Primitive
and Graph Instance Nodes are complete. H.3g.6a — Voice Definition,
H.3g.6b — Sequence Renderer Definition, and H.3g.6c — Node Definition and
Common API are complete; together H.3g.6 is complete. H.3g.7 — Graph
Definition is complete. H.3g.8a and H.3g.8b.1 are complete; H.3g.8b.2 Steps
1–2 are complete and Step 3 remains pending. H.3g.8b.3–8b.6, H.3g.8c–8e and
H.3g.9 remain unstarted. H.3g, H.3h, H.3i, H.3 as a whole, and M5.1 remain
incomplete. E0 later reprioritized work to the E-series; H.3g.8b.2 Step 3 is
paused and is not the next active task. E1 is complete and E2 is next. The
Project-root Definition types remain unimplemented; E1's bounded reader
projection does not change this H.3i status.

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
| H.3g.4 | Primitive Input Binding and Multiplicity | Define and implement the Primitive-only Single/Multiple input value; resolve U03's classification. | Missing, Single, Multiple (including empty and one item), order and duplicates preserved; wrong known JSON shape is Structural, semantic cardinality remains Semantic. Complete: type, tests, U03 contract and review recorded below. |
| H.3g.5 | Primitive and Graph Instance Nodes | Define both Node payloads using `OperationId`, Graph ID and existing binding types. No Catalog or resolution. Complete: public values, scope docs, tests and review recorded below. | All fields and scopes represented without embedded target Definitions; semantic references retained. |
| H.3g.6 | Sequence Renderer and Voice Model | Split into 6a Voice Definition, 6b Sequence Renderer Definition, 6c Node enum/common API. Each substage is designed, implemented, verified and committed separately; only 6c closes H.3g.6. | 6a–6c integration review and checks complete. H.3g.6 complete. |
| H.3g.7 | Graph Definition | Aggregate Graph metadata, Parameter/Input/Node/Output maps. No Project-wide Graph map. | Empty Graph, field order, map ownership and model behavior tested. Complete below. |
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
| Primitive | `parameters` | May omit as empty / emit map | Parameter ID → Static Binding | `ParameterId`, `StaticBinding` | `BTreeMap<ParameterId, StaticBinding>` on `PrimitiveNodeDefinition` | Structural plus Catalog/Semantic |
| Primitive | `inputs` | May omit as empty / emit map | Input ID → Binding or Catalog-declared ordered array | `InputPortId`, `SignalBinding`, `PrimitiveInputBinding` | `BTreeMap<InputPortId, PrimitiveInputBinding>` on `PrimitiveNodeDefinition` | Structural form; Catalog/Semantic constraints |
| Primitive | Outputs | Not repeated in Node | Catalog-defined named Ports | `OutputPortId`, `PortType` | No Node-owned output copy | Operation Catalog / Lowering |
| Graph Instance | `graph` | Required | GraphId string | `GraphId` | `graph: GraphId` on `GraphInstanceDefinition` | Structural syntax; Semantic resolution |
| Graph Instance | `arguments` | May omit as empty / emit map | Child Parameter ID → Static Binding | `ParameterId`, `StaticBinding` | `BTreeMap<ParameterId, StaticBinding>` on `GraphInstanceDefinition` | Structural plus Semantic |
| Graph Instance | `inputs` | May omit as empty / emit map | Child InputPortId → Signal Binding | `InputPortId`, `SignalBinding` | `BTreeMap<InputPortId, SignalBinding>` on `GraphInstanceDefinition` | Structural plus Semantic |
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
is explicitly specified above. H.3g.6b will settle precise Rust Optionality,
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

This is implemented as public `PrimitiveInputBinding` in
`crates/functone-project/src/model/binding.rs` and re-exported from
`functone_project::model`. It applies only to Primitive Node Input values.
Graph Instance Inputs, Voice Inputs and Graph Output Sources retain one
`SignalBinding` per destination/source.

Absent Map key, `Single(binding)`, one-element `Multiple`, multi-element
`Multiple`, and empty `Multiple` remain distinct. Multiple order and duplicate
bindings are retained. The Model never sorts, deduplicates, or converts between
Single and Multiple. Operation Catalog declarations determine which shape,
count, names and types are valid. U03 is resolved below: for a known Catalog
input, using the wrong JSON value shape (single Binding object versus array) is
a Structural Error; a semantic cardinality/arity violation within the expected
shape remains a Semantic Error.

For `mix_matrix`, matrix columns follow the flattened order of bindings, then
the Channel order of each bound Audio input. Binding count and matrix column
count are not the same quantity: Audio Channel counts determine the combined
matrix width. H.3g does not validate dimensions or add channel counts to
`PortType`.

## Primitive and Graph Instance Node design

`PrimitiveNodeDefinition` is implemented in `model::node` and re-exported from
`functone_project::model`. Its fields are `operation: OperationId`, optional
`name` and `description`,
`parameters: BTreeMap<ParameterId, StaticBinding>`, and
`inputs: BTreeMap<InputPortId, PrimitiveInputBinding>`. `new(operation)` keeps
the supplied ID, clears metadata, and creates empty maps. The `NodeId` is the
external key in the containing Graph's `nodes` map; `kind: "primitive"` is
represented by the later Node enum. Operation-specific Outputs are not
duplicated in the Node. There is no per-Operation Rust Node variant, copied
Catalog, or dynamic general-purpose port-expression evaluator.

The Primitive `parameters` keys name Operation Catalog Parameters; a
`StaticBinding::Parameter` value inside one resolves against the containing
Graph's Parameter map. `inputs` keys name Operation Catalog Input Ports; a
`SignalBinding::GraphInput` or `NodeOutput` reference inside the value resolves
against the containing Graph. The struct does not search or validate these
scopes. A valid but unregistered `OperationId` remains constructible, while
unknown Operation membership remains a Project Format Structural Error.

`GraphInstanceDefinition` is implemented alongside it. Its fields are
`graph: GraphId`, optional `name` and `description`,
`arguments: BTreeMap<ParameterId, StaticBinding>`, and
`inputs: BTreeMap<InputPortId, SignalBinding>`. `new(graph)` retains the ID and
initializes metadata/maps empty. The `NodeId` remains the external key and
`kind: "graph"` is represented by the later Node enum. It references a Graph
Definition by ID and never owns or copies that Definition. Its Output Ports
come from the referenced Graph.

| Reference or Map role | Scope |
|---|---|
| Graph Instance `graph` value | Project-wide Graph Definition Map |
| `arguments` Map key | Child Graph Parameter |
| Parameter reference inside an Argument Binding | Parent/containing Graph |
| `inputs` Map key | Child Graph public Input Port |
| Graph Input or Node Output reference inside an Input Binding | Parent/containing Graph |
| Instance Output Port | Referenced child Graph public Output |

Argument Map values use `StaticBinding`; Input Map values use one
`SignalBinding` each, never the Primitive-only Multiple type. The Binding does
not duplicate a parent Graph ID. Valid dangling references and Graph cycles
remain ID values in the Model. Resolution, cycle detection, Graph expansion
and lowering are later responsibilities.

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

This is implemented as the public `model::GraphDefinition` in
`crates/functone-project/src/model/graph.rs`. GraphId remains the outer
Project Map key and H.3i owns the Project root and Graph Map. ParameterId,
InputPortId, NodeId and OutputPortId are keys in their named local namespaces.
No independent Graph-wide Edge List, reverse index, topological order or
Runtime Graph is stored; connections remain on Node Inputs and Graph Output
Sources.

It derives `Debug`, `Clone`, `PartialEq`, `Eq`, and `Default`; `new()` returns
the same empty value as `default()`. The six public fields follow Project
object order: metadata, then Parameter, Input, Node and Output maps. Clone
produces independent owned data and retains persistent IDs. Definition
deletion does not delete referring values; changing a map key does not rewrite
references. No common Metadata wrapper, Graph Builder, Map wrapper, shared
ownership, or interior mutability was introduced.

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
| D01 — Single/Multiple Primitive Input | Resolved in H.3g.4: public `PrimitiveInputBinding::{Single(SignalBinding), Multiple(Vec<SignalBinding>)}`; U03 classification recorded below. |
| D02 — Graph Instance scopes | Parent/child destination and Binding reference scopes recorded above. |
| T01 — Parameter Definition overlap | H.3g.2 is reuse and contract review; Graph Map integration is H.3g.7. |
| S02 — no generated Schema file | Expected: Schema generation is H.8; not a format inconsistency. |
| R01 — `Envelope::value_at` linear overflow | Remains an open Runtime issue in `OPEN_QUESTIONS.md`; H.3g.1 does not alter it. |
| F-H3G5-01 — Graph/Voice destination-name classification | `PROJECT_FORMAT.md` says Graph Instance Arguments naming an unknown child Parameter are diagnosed but does not assign Structural versus Semantic classification; Voice `arguments`/`inputs` must match the Voice Graph interface but their absent-destination classification is likewise unspecified. These value-only stages preserve typed keys without deciding the validator rule; follow up in H.5/H.7. Non-blocking for H.3g.5 and H.3g.6a. |

## Detailed design questions

| ID | Question | Owner | Current boundary |
|---|---|---|---|
| U01 | Final Graph Input Default storage type | H.3g.3 | **Resolved:** `Option<SignalBinding>`; only a Control input with a Constant containing a literal F64 remains Project Format-valid. |
| U02 | Renderer field Optionality and default materialization | H.3g.6b | **Resolved:** five fixed defaults are normalized into non-optional Model bindings and always emitted canonically; sequence/output_channels remain optional semantic incompleteness; tuning/tempo_map/tempo_origin remain contextual. |
| U03 | Diagnostic classification for Single/Multiple shape mismatch | H.3g.4 | **Resolved:** wrong expected JSON value shape for a known input is Structural; semantic arity/cardinality after the shape is satisfied is Semantic. |

U01 is resolved by H.3g.3, U03 by H.3g.4, and U02 by H.3g.6b below. These
bounded details do not block other completed stages. Keep them
in this document unless the repository's general OPEN_QUESTIONS policy
requires broader tracking.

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
No Production code, value specification, Cargo manifest or dependency changed
in H.3g.2. U01 was then assigned to H.3g.3 and is resolved below; U03 was
resolved in H.3g.4, while U02 was subsequently resolved in H.3g.6b below. The known
`Envelope::value_at` Runtime interpolation issue remains unresolved.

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
Input multiplicity and U03; H.3g.6b owns U02. The known
`Envelope::value_at` interpolation issue remains open and unchanged.

## H.3g.4 Primitive Input Binding and multiplicity

H.3g.4 implements the public, catalog-independent storage enum:

```rust
pub enum PrimitiveInputBinding {
    Single(SignalBinding),
    Multiple(Vec<SignalBinding>),
}
```

It derives `Debug`, `Clone`, `PartialEq`, and `Eq`; it has no `Default`,
conversion, validation, resolution, or convenience methods. The enum is
re-exported from `functone_project::model`. `Single` and `Multiple` remain
different values, including `Single(a)` versus `Multiple([a])`. Multiple
preserves order, repeated values, and an empty vector. Missing is represented
only by the absence of an `InputPortId` key in the containing map. The
Primitive-only type is not used for Graph Instance Inputs, Voice Inputs, Graph
Input Defaults, or Graph Output Sources. It stores no channel-count meaning.

| Decision | Result |
|---|---|
| PI-D01–D04: type, variants and payloads | `PrimitiveInputBinding::{Single(SignalBinding), Multiple(Vec<SignalBinding>)}`. |
| PI-D05: use site | Primitive Node Inputs only; other use sites retain `SignalBinding`. |
| PI-D06–D08: empty, one item, order, duplicates | All retained as authored; no normalization. |
| PI-D09–D10: shape and arity errors | Wrong known JSON outer shape is Structural; semantic arity/cardinality after the shape matches is Semantic. |
| PI-D11: Binding use rules | Existing context restrictions unchanged; common enum can retain forbidden forms. |
| PI-D12–D14: traits and API | Derives `Debug`, `Clone`, `PartialEq`, `Eq`; no `Default` or helper API. |
| PI-D15–D16: conversion and ownership | No automatic conversion; `SignalBinding` or `Vec<SignalBinding>` is independently owned, without new Box. |
| PI-D17–D18: placement and visibility | `binding.rs`; re-exported through `functone_project::model`. |
| PI-D19: validation | Catalog-dependent checks remain Reader/validation work; no validation implementation here. |

### U03: required JSON shape and semantic arity

The Format and Catalog now distinguish the input's outer JSON shape from
operation semantics. For a known Catalog input, a fixed input encoded as an
array, or a variable-input group encoded as one Binding object, is a
Structural Error. A correctly shaped array that violates an operation-specific
cardinality/arity constraint is a Semantic Error; preserve its elements and
order and block dependent lowering/rendering. Missing required inputs are
known, savable incomplete states and are diagnosed semantically. Unknown input
names, malformed Binding objects, and use-site-forbidden Binding forms remain
Structural Errors. Conditional Port presence/type checks retain their existing
Catalog rules and are not recategorized by U03.

The broad Catalog phrase “shape constraints” is clarified to mean semantic
constraints after the required JSON value shape is satisfied, such as
operation arity or Matrix dimensions. This preserves the separate, explicit
structural rule for object-versus-array shape. An empty Multiple array is not
globally invalid: a Catalog may permit it or impose a semantic constraint. In
particular, `mix_matrix` permits no Audio inputs; Runtime `mix` returns
zero-frame Audio at frame zero for no inputs when the matrix is nonempty and
has rows matching zero flattened input channels. A `mix_matrix` empty Matrix
is still rejected, and the Model does not validate Matrix dimensions.

For Matrix columns, flatten in binding-array order and then Channel order
within each bound Audio input. Stereo + Mono + Stereo therefore corresponds to
five columns (`A.L`, `A.R`, `B`, `C.L`, `C.R`), not three. No channel expansion
or Matrix validation is part of this Model.

The Model retains all `SignalBinding` variants, including contextually
forbidden `NoteGate` and Constant forms; it does not make them valid for a
Primitive Input. Existing binding-context restrictions remain unchanged.
There is no JSON Reader, Serializer, Catalog shape declaration, diagnostic
generator, or Runtime lowering in this stage.

### PI01–PI20 coverage

All new evidence is in `crates/functone-project/tests/primitive_input_binding.rs`:

| ID | Evidence and result |
|---|---|
| PI01 | `primitive_input_binding_preserves_variant_order_duplicates_and_equality`: pattern-matches and checks `Single` payload. |
| PI02 | Same test constructs and inspects nonempty `Multiple`. |
| PI03 | Same test inspects empty `Multiple` and compares equal empty values. |
| PI04 | Same test asserts `Single(a) != Multiple([a])`. |
| PI05 | Same test inspects every element and asserts reversed orders differ. |
| PI06 | Same test confirms repeated `a` values remain and multiplicity changes Equality. |
| PI07 | Same test compares independently constructed equal Single, Multiple, and empty Multiple values. |
| PI08 | Same test compares permutations with equal element counts. |
| PI09 | Same test compares different element counts. |
| PI10 | `primitive_input_binding_inherits_signal_binding_equality_and_retains_invalid_contexts`: checks NodeOutput versus GraphInput, differing IDs, Constant values, and signed zero. |
| PI11 | Same test pattern-matches unresolved Node and Output Port IDs in Single. |
| PI12 | Same test inspects two unresolved references retained in Multiple. |
| PI13 | Same test retains NoteGate and Constant(NoteField) in both variants; no validator is claimed. |
| PI14 | `primitive_input_binding_clone_edits_are_independent`: replaces a cloned Single binding and checks the original. |
| PI15 | Same test edits a cloned Multiple by reordering and replacing an element. |
| PI16 | Same test separately checks append and removal results and unchanged original ordering/duplicates. |
| PI17 | `primitive_input_binding_maps_distinguish_missing_and_empty_and_own_values`: uses `BTreeMap<InputPortId, PrimitiveInputBinding>`. |
| PI18 | Same test asserts missing key differs from a present empty Multiple. |
| PI19 | Same test places equal values under two keys, edits one, and checks the other remains unchanged. |
| PI20 | Same test removes/replaces a Map value and verifies a separately owned reference retains its original Node/Port IDs. |

No item is deferred or inapplicable. These are public-Model construction,
retention, Equality, and ownership tests; none executes Structural or Semantic
validation.

At H.3g.4 completion, `PrimitiveInputBinding` was ready for use by the
Primitive Node Input Map. The H.3g.5 integration is recorded in the following
section. At that point H.3g.6b–H.3g.6c and H.3g.7–H.3g.9, H.3g as a whole,
H.3h, H.3i, H.3, and M5.1 remained incomplete; H.3g.6b later resolved U02
below. The known `Envelope::value_at` interpolation issue remains open and
unchanged.

## H.3g.5 Primitive and Graph Instance Node Definitions

The public Node value types are implemented together in
`crates/functone-project/src/model/node.rs` and re-exported from
`functone_project::model`:

```rust
pub struct PrimitiveNodeDefinition {
    pub operation: OperationId,
    pub name: Option<String>,
    pub description: Option<String>,
    pub parameters: BTreeMap<ParameterId, StaticBinding>,
    pub inputs: BTreeMap<InputPortId, PrimitiveInputBinding>,
}

pub struct GraphInstanceDefinition {
    pub graph: GraphId,
    pub name: Option<String>,
    pub description: Option<String>,
    pub arguments: BTreeMap<ParameterId, StaticBinding>,
    pub inputs: BTreeMap<InputPortId, SignalBinding>,
}
```

Both derive `Debug`, `Clone`, `PartialEq`, and `Eq`; each has a `new` taking
its required Operation/Graph ID and initializing optional metadata to `None`
and maps to empty. Neither has `Default`, validation, resolution, Builder, or
dedicated edit methods. Their `NodeId` and JSON `kind` are external: the ID is
the containing Graph's `nodes` Map key and the kind belongs to the
`NodeDefinition` enum added in H.3g.6c. Neither struct copies an Output Interface. Primitive
Outputs come from the Operation Catalog; Graph Instance Outputs come from the
referenced Graph Definition.

| ND decision | Implemented contract |
|---|---|
| ND-D01–D04: type and reference identity | `PrimitiveNodeDefinition` stores `OperationId`; `GraphInstanceDefinition` stores `GraphId`. JSON kinds are `primitive` and `graph`; neither `kind` nor `NodeId` is duplicated. |
| ND-D05–D08: maps | Primitive uses `BTreeMap<ParameterId, StaticBinding>` and `BTreeMap<InputPortId, PrimitiveInputBinding>`; Instance uses `BTreeMap<ParameterId, StaticBinding>` and `BTreeMap<InputPortId, SignalBinding>`. |
| ND-D09–D12: metadata and outputs | Optional Name/Description are owned; outputs are derived from Catalog or child Graph, not repeated. |
| ND-D13–D14: constructors | Required target ID is retained; maps start empty and metadata is `None`. No lookup, defaults, or interface completion. |
| ND-D15–D17: API and traits | Public fields, `new`, derives `Debug`/`Clone`/`PartialEq`/`Eq`; no `Default` or wrapper API. |
| ND-D18–D19: edits and scopes | Changing Operation/Graph ID leaves existing maps and metadata untouched; rustdoc describes parent versus child scopes using existing IDs. |
| ND-D20–D21: ownership and module | Independent ownership and existing `BTreeMap`/Binding types; both structs live in `model::node`. |
| ND-D22–D23: later Node enum and validation | At H.3g.5, `NodeDefinition` was deferred to H.3g.6 and is now implemented below; resolution/validation remain later work. |

### Model retention and reference scopes

Primitive Parameters supply static Operation values. A key such as
`amount: ParameterId` names an Operation Parameter; `StaticBinding::Parameter`
in its value resolves in the containing Graph. Primitive Input keys name
Operation Input Ports. Signal references in those values (including
`GraphInput` and `NodeOutput`) also resolve in the containing Graph. The model
does not verify Catalog membership or evaluate the bindings.

Graph Instance Arguments are static values supplied to child Graph Parameter
destinations. An Argument's Parameter reference uses the parent Graph. Instance
Input keys name child Graph public Input destinations, but a `GraphInput` or
`NodeOutput` inside the corresponding `SignalBinding` refers to the parent
Graph. The `graph` field resolves against the Project-wide Graph map. No parent
Graph ID is added to bindings, and no child Definition/interface is owned by
the Instance.

Existing context restrictions are unchanged: Primitive and ordinary Graph
Instance arguments do not allow a direct `NoteField`; Primitive and Graph
Instance inputs do not allow `NoteGate` or a Constant containing `NoteField`.
The common value types can retain such forms, but that is not Project Format
validity. A valid but unknown Operation ID can be stored; unknown Operation
membership is still Structural Error. Unresolved Graph/Node/Parameter/Port IDs
remain non-destructive references. Editing `operation` or `graph` does not
rewrite, delete, add, or convert associated maps. BTreeMap ordering does not
affect Definition Equality; `PrimitiveInputBinding::Multiple` Vec order does.

### PN01–PN12, GI01–GI12 and NC01–NC06 coverage

All new evidence is in `crates/functone-project/tests/node_definitions.rs`.
No test invokes a Catalog lookup, Resolver, Validator, or Runtime lowering.

| ID | Evidence and result |
|---|---|
| PN01 | `primitive_node_construction_and_all_fields_are_retained_and_compared`: retains a lexically valid unregistered Operation ID candidate; no Catalog lookup is claimed. |
| PN02 | Same test checks `None` metadata and empty maps from `new`. |
| PN03 | Same test checks authored metadata; Clone test edits metadata independently. |
| PN04 | Same test checks two Parameter keys and literal/Parameter Binding values. |
| PN05 | Same test checks a Single input; the base also keeps the distinct input key. |
| PN06 | Same test checks ordered Multiple values and a duplicate reference. |
| PN07 | Primitive map construction checks absent key separately from Multiple([]) through H.3g.4; integrated map assertions retain the state in the struct. |
| PN08 | Same test constructs an unregistered-candidate ID and confirms exact retention; no registry diagnosis is performed. |
| PN09 | `primitive_and_graph_instance_retain_contextually_forbidden_bindings`: retains unresolved references, direct Primitive Parameter NoteField, Input NoteGate, and Constant NoteField. |
| PN10 | `primitive_node_clone_edits_are_independent_and_operation_changes_do_not_rewrite_maps`: changes only operation first and explicitly checks retained/edited maps and metadata. |
| PN11 | Same test checks edits to operation, both metadata fields, Parameter add/replace/remove, Input add/replace/remove and Multiple reorder without changing the original. |
| PN12 | Construction test changes operation, name, description, Parameter map and Input map one at a time and asserts inequality. |
| GI01 | `graph_instance_construction_scopes_bindings_and_equality_are_preserved`: preserves a child Graph ID, including a deliberately unresolved ID in the constructor case. |
| GI02 | Same test checks empty maps and absent metadata from `new`. |
| GI03 | Same test checks metadata values; Clone test edits both fields independently. |
| GI04 | Same test checks multiple Argument entries containing a parent Parameter reference and a literal. |
| GI05 | Same test checks GraphInput and NodeOutput values in the single-Binding Input map. |
| GI06 | Same test constructs `missing_graph` and checks it is retained without a Definition map. |
| GI07 | Same test asserts child destination IDs differ from parent Binding reference IDs and checks both sides independently. |
| GI08 | Forbidden direct NoteField Argument, NoteGate Input, and Constant(NoteField) Input are retained by the shared context test. |
| GI09 | `graph_instance_clone_edits_are_independent_and_keep_parent_child_ids_separate`: changes only Graph ID and checks all maps/metadata remain; then checks independent add/replace/remove edits. |
| GI10 | Same test checks each edited field and each original field/value independently. |
| GI11 | Construction test changes Graph ID, name, description, arguments, and inputs one field at a time and asserts inequality. |
| GI12 | Public struct field type is compiled with explicit `BTreeMap<InputPortId, SignalBinding>` annotation. |
| NC01 | `node_maps_use_external_ids_and_model_equality_preserves_map_and_input_order_rules` uses local maps keyed by NodeId for both Node value types. |
| NC02 | Same test stores equal Primitive and Graph Instance Definitions under different Node IDs; editing one Primitive value leaves the other unchanged. |
| NC03 | Same test constructs Primitive Parameter/Input maps and Graph Instance Argument/Input maps in opposite insertion orders and checks Definition equality; outer Node maps are also insertion-order independent. |
| NC04 | Same test changes only the order of a Primitive Multiple Vec and asserts inequality. |
| NC05 | Same test removes a producer Definition and checks its returned value plus the consumer's separately owned NodeOutput reference remain unchanged. |
| NC06 | Existing typed-ID compile-fail doctests in `model/mod.rs`, `reference.rs`, and `binding.rs` continue to cover Graph/Node/Port namespace separation; no duplicate doctest added. |

No PN/GI/NC coverage item is deferred or inapplicable. The tests cover Model
construction and value behavior only.

### Finding and completion

`PROJECT_FORMAT.md` states that Graph Instance Arguments naming an unknown
Parameter are diagnosed, but does not explicitly classify an absent child
Parameter/Input destination as Structural versus Semantic. This is
F-H3G5-01. The Model keeps the valid typed Map keys without classifying them;
H.3g.5 is not blocked because validation is out of scope. Set the diagnostic
classification in the Reader/validation design (H.5/H.7) before implementing
that check; do not conflate Operation Catalog unknown names, child-Graph
destination lookup, and unresolved Binding references.

At H.3g.5 completion, there was no blocking Model defect; H.3g.6c later
integrated the `NodeDefinition` enum with Sequence Renderer and Voice as
recorded below. U02 is resolved in H.3g.6b below. H.3g.6a and 6b are recorded
below; H.3g.6c and H.3g.6 as a whole are complete. H.3g.7–H.3g.9, H.3h,
H.3i, H.3, and M5.1 remain incomplete. The known
`Envelope::value_at` interpolation issue remains open and unchanged.

## H.3g.6 — Sequence Renderer and Voice Model plan

H.3g.6 is performed as three separately designed, implemented, verified, and
committed substages. Completion of 6a and 6b did not complete H.3g.6; the
6c integration review is its closure point.

| Stage | Name | Responsibility and dependency | Completion evidence |
|---|---|---|---|
| H.3g.6a | Voice Definition | Store an ordinary Voice Graph reference, selected Output, Arguments and Inputs using existing IDs and Binding types. | Public value, scope and Binding contracts documented; coverage and platform checks pass. Complete below. |
| H.3g.6b | Sequence Renderer Definition | Add the current `per_note` Mode and Renderer fields; resolve U02 by separating JSON omission, Model presence, canonical output, fixed defaults, and render-time requirements. | Fields and defaults match existing Project Format; tests and review pass. Complete below. |
| H.3g.6c | Node Definition and Common API | Integrate Primitive, Graph Instance, and Sequence Renderer in a closed Node enum; add only justified common API. | Variants and common behavior reviewed; only this substage completes H.3g.6. Complete below. |

The complete H.3g.6 design decisions are:

| ID | Contract or owner | Status after H.3g.6c |
|---|---|---|
| SR-D01 | 6a/6b/6c split, separately verified and committed; only 6c closes the stage. | Implemented; all three substages complete. |
| SR-D02 | Voice is an independent `VoiceDefinition`. | Implemented. |
| SR-D03 | Voice uses an ordinary Graph referenced by `GraphId`. | Implemented. |
| SR-D04 | Voice explicitly selects an `OutputPortId`. | Implemented; Audio checking is deferred. |
| SR-D05 | Reuse existing Binding types. | Implemented. |
| SR-D06 | Preserve NoteField and NoteGate use-site restrictions. | Documented and tested for retention; validation deferred. |
| SR-D07 | Current Renderer Mode is `per_note` only. | Implemented as `SequenceRendererMode::PerNote`. |
| SR-D08 | Renderer settings reuse `StaticBinding`. | Implemented for all ten settings. |
| SR-D09 | Renderer field optionality/defaults are U02. | Resolved below in H.3g.6b. |
| SR-D10 | Tuning, Tempo and other inherited resolution remains Resolver work. | Deferred; no resolution implemented. |
| SR-D11 | Node enum has Primitive, Graph Instance and Sequence Renderer variants. | Implemented by `NodeDefinition`; Voice is not a variant. |
| SR-D12 | Common Node API is minimal and justified by use. | Implemented: kind tag and borrowed/mutable metadata only. |
| SR-D13 | Independent ownership is the default. | Implemented for all concrete payloads and Node variants. |
| SR-D14 | Layout changes use H.3g.8 measurements. | Inline layout measured for this choice; broader evaluation remains H.3g.8. |
| SR-D15 | No execution or rendering is implemented in H.3g.6. | Maintained. |
| SR-D16 | `sequence_renderer.rs` is the first module choice. | Used for Voice and extended for Mode/Definition in 6b. |
| SR-D17 | Each substage is checked and committed separately. | Maintained; 6a, 6b, and 6c are separately verified/committed. |
| SR-D18 | H.3g.6 closes only after 6c integration review. | Satisfied; H.3g.6 is complete. |

## H.3g.6a Voice Definition

`VoiceDefinition` was implemented in
`crates/functone-project/src/model/sequence_renderer.rs` and re-exported from
`functone_project::model`. It is an internal value owned by a Sequence
Renderer, not a Node kind or a special Graph type.

```rust
pub struct VoiceDefinition {
    pub graph: GraphId,
    pub output: OutputPortId,
    pub arguments: BTreeMap<ParameterId, StaticBinding>,
    pub inputs: BTreeMap<InputPortId, SignalBinding>,
}
```

`new(graph, output)` retains both required IDs and initializes both maps
empty. It has public fields and derives `Debug`, `Clone`, `PartialEq`, and
`Eq`; it has no `Default`, wrapper, validation, resolution, evaluation, or
rendering API. The Voice Graph is an ordinary Project Graph. The required
selected Output must resolve to Audio; this Model does not own its Output
Definition or check existence, type, source, or renderability. In Project
JSON, the Voice object, `graph`, and `output` are required; `arguments` and
`inputs` may be omitted as empty maps, while canonical output emits both maps.

The Graph Instance and Voice structs remain separate. Both reference an
ordinary Graph and use Arguments/Inputs, but Voice also selects one output and
its values may depend on the current Note Context. No Graph Instance wrapper,
Voice-specific Binding type, Voice ID, Node ID, metadata, Graph Definition,
Output Definition, or Note Context value is embedded.

| Voice field | Exact type | Destination / value scope |
|---|---|---|
| `graph` | `GraphId` | Project-wide Graph map |
| `output` | `OutputPortId` | Selected public Output in the Voice Graph; required to be Audio after resolution |
| `arguments` | `BTreeMap<ParameterId, StaticBinding>` | Key: Voice Graph Parameter; `Parameter` value: Renderer-containing parent Graph; `NoteField`: current Note Context |
| `inputs` | `BTreeMap<InputPortId, SignalBinding>` | Key: Voice Graph Input; `GraphInput`/`NodeOutput`: parent Graph; allowed nested NoteField and NoteGate: current Note Context |

The H.3g.6a design decisions are:

| ID | Contract | Result |
|---|---|---|
| VD-D01–D04 | `VoiceDefinition`; required `GraphId` and `OutputPortId`. | Implemented; no target lookup or Audio check. |
| VD-D05–D06 | Arguments are `BTreeMap<ParameterId, StaticBinding>`; Inputs are `BTreeMap<InputPortId, SignalBinding>`. | Implemented with existing values. |
| VD-D07–D09 | No VoiceId or metadata; separate from Graph Instance. | Implemented. |
| VD-D10–D11 | `new(graph, output)`; maps start empty. | Implemented. |
| VD-D12–D14 | Reuse all NoteFields and `SignalBinding::NoteGate`; retain existing use-site restrictions. | Documented and tested for value retention; no validation. |
| VD-D15–D16 | Distinguish parent Graph, Voice Graph, and Note Context; ID edits do not rewrite bindings. | Documented and tested for independent retained IDs. |
| VD-D17–D19 | Public fields; derive Debug/Clone/PartialEq/Eq; no Default. | Implemented. |
| VD-D20–D21 | Independent ownership; use `sequence_renderer.rs`. | Implemented, no new Box/shared ownership. |
| VD-D22–D23 | Validation/evaluation later; F-H3G5-01 stays with H.5/H.7. | Deferred and recorded. |

The Voice Graph's own internal bindings remain in that Graph's scope. It
cannot directly access the Renderer parent Graph or Note Context from inside;
the Renderer supplies values through the public interface. No parent Graph ID,
Voice Graph ID, or Note Context ID is copied into a Binding.

Existing NoteFields and their declared types are reused without evaluation:

| NoteField | `ParameterType` |
|---|---|
| `FrequencyHz` (`frequency_hz`) | `F64` |
| `Amplitude` (`amplitude`) | `F64` |
| `DurationFrames` (`duration_frames`) | `FrameCount` |
| `GateFrames` (`gate_frames`) | `FrameCount` |
| `StartFrame` (`start_frame`) | `FramePosition` |

Direct NoteField StaticBindings are permitted in Voice Arguments and must
match their destination Parameter type. A Constant inside a Voice Input may
use only `frequency_hz` or `amplitude`, both F64. `NoteGate` is a separate
SignalBinding permitted only in Voice Inputs. The other three NoteFields are
not valid in that Constant context; the common Model type may still retain
them. These rules do not widen NoteField/NoteGate availability to ordinary
Graph, Primitive, Graph Instance, Graph Input Default, or Output Source uses.
No diagnostics, Note Context evaluation, Gate generation, or type checking is
implemented here.

Editing `graph` does not rewrite `output`, `arguments`, or `inputs`; editing
`output` does not rewrite `graph` or either map. Map edits are independent.
The derived Model Equality compares all four fields structurally; map insertion
order is irrelevant. Clone owns independent maps and Binding values. An
unresolved Graph/Output or contextual mismatch can be retained when its typed
ID/value is constructible, but that does not establish validity or
renderability.

### VD01–VD24 coverage

All new evidence is in `crates/functone-project/tests/voice_definition.rs`.
These tests construct and inspect Model values only; they do not resolve a
Graph, validate a selected Output, evaluate a NoteField, create a Note Context
or Gate, expand a Voice, or lower to Runtime.

| ID | Evidence and result |
|---|---|
| VD01 | `voice_constructor_keeps_required_unresolved_ids_and_exact_public_map_types`: independently asserts required Graph and Output IDs. |
| VD02 | Same test asserts both maps initialize empty. |
| VD03 | Same test retains an unresolved Graph ID without a Graph map or lookup. |
| VD04 | Same test retains an unresolved Output ID without an Output Definition or lookup. |
| VD05 | `voice_arguments_retain_note_fields_and_parent_scope_bindings`: checks multiple destinations, all five NoteFields, literal and Parameter value. |
| VD06 | `voice_inputs_retain_allowed_and_contextually_disallowed_signal_forms`: checks Constant, NoteGate, NodeOutput and GraphInput Binding values. |
| VD07 | Constructor test compiles exact references to `BTreeMap<ParameterId, StaticBinding>` and `BTreeMap<InputPortId, SignalBinding>`. |
| VD08 | Argument test individually checks all five NoteField variants and their `ParameterType` values. |
| VD09 | Input test asserts Constant(`FrequencyHz`) is retained. |
| VD10 | Input test asserts Constant(`Amplitude`) is retained. |
| VD11 | Input test asserts `SignalBinding::NoteGate` remains its own variant. |
| VD12 | Input test retains Constant(`DurationFrames`), Constant(`GateFrames`), and Constant(`StartFrame`); it does not claim these are valid there. |
| VD13 | Argument test checks Literal and parent Parameter reference; Input test checks a Constant containing a parent Parameter reference. |
| VD14 | Input test checks NodeOutput Node/Output IDs and GraphInput ID. |
| VD15 | Argument test checks distinct Voice destination and parent Parameter reference IDs. |
| VD16 | Input test checks Voice destination keys separately from parent GraphInput/NodeOutput references. |
| VD17 | Clone/edit test changes only `graph` first and checks output and both maps remain unchanged. |
| VD18 | Same test then changes only `output` and rechecks graph and both maps. |
| VD19 | Input test inspects unresolved NodeId, OutputPortId, GraphInput, and Constant Parameter references. |
| VD20 | Clone/edit test individually checks Graph/Output replacement and Argument/Input add, replace, remove, alongside unchanged original bindings. |
| VD21 | Equality test changes graph, output, arguments, and inputs one field at a time; also checks keys, values, and lengths. |
| VD22 | Equality test builds equal Argument maps in opposite insertion order and asserts Voice equality. |
| VD23 | Equality test builds equal Input maps in opposite insertion order and asserts Voice equality. |
| VD24 | Equality test distinguishes NoteField variants, Literal versus NoteField, NoteGate versus GraphInput, and Constant NoteFields. |

No VD item is deferred or inapplicable. Clone independence includes each
field and map operation; the tests do not assert any Resolver or validator
behavior.

### Findings and completion

F-H3G5-01 also applies to Voice destinations. `PROJECT_FORMAT.md` requires
Voice Argument/Input names to match the Voice Graph interface, but does not
clearly classify absent child destination names as Structural versus Semantic
errors. Preserve this as a non-blocking Reader/validation design question for
H.5/H.7; H.3g.6a does not choose a classification. It is distinct from the
Voice Graph reference, selected Output type check, and unresolved parent-scope
Binding references.

H.3g.6a was completed with the public Voice value, scope/Binding contract, 24
coverage checks, and native/portable verification. H.3g.6b is recorded below;
H.3g.6c owns Node enum integration and only it can complete H.3g.6.
H.3g.6 as a whole, H.3g.7–.9,
H.3g, H.3h, H.3i, H.3, and M5.1 remain incomplete.

## H.3g.6b Sequence Renderer Definition and U02

`SequenceRendererMode` and `SequenceRendererDefinition` are implemented in
`crates/functone-project/src/model/sequence_renderer.rs` and re-exported from
`functone_project::model`. The mode is the closed current enum
`SequenceRendererMode::PerNote`, with Project Format spelling `per_note`.
`as_str()` returns that spelling, consistent with existing public enum tag
helpers. No parser, serializer, unknown-mode variant, or future mode is added.

The public definition has these 14 fields:

```rust
pub struct SequenceRendererDefinition {
    pub mode: SequenceRendererMode,
    pub name: Option<String>,
    pub description: Option<String>,
    pub sequence: Option<StaticBinding>,
    pub placement: StaticBinding,
    pub tuning: Option<StaticBinding>,
    pub tempo_map: Option<StaticBinding>,
    pub tempo_origin: Option<StaticBinding>,
    pub transpose: StaticBinding,
    pub time_scale: StaticBinding,
    pub amplitude_scale: StaticBinding,
    pub repeat: StaticBinding,
    pub output_channels: Option<StaticBinding>,
    pub voice: VoiceDefinition,
}
```

All ten settings reuse `StaticBinding`; their expected destination types are
format contracts, not distinct Rust storage types:

| Setting | Storage | Expected `ParameterType` |
|---|---|---|
| `sequence` | `Option<StaticBinding>` | `SequenceRef` |
| `placement` | `StaticBinding` | `TimePosition` |
| `tuning` | `Option<StaticBinding>` | `TuningRef` |
| `tempo_map` | `Option<StaticBinding>` | `TempoMapRef` |
| `tempo_origin` | `Option<StaticBinding>` | `Rational` |
| `transpose` | `StaticBinding` | `I64` |
| `time_scale` | `StaticBinding` | `Rational` |
| `amplitude_scale` | `StaticBinding` | `F64` |
| `repeat` | `StaticBinding` | `U32` |
| `output_channels` | `Option<StaticBinding>` | `U32` |

`new(mode, voice)` retains both arguments, sets `name`, `description`,
`sequence`, `tuning`, `tempo_map`, `tempo_origin`, and `output_channels` to
`None`, and initializes the fixed defaults as typed literal bindings:

| Field | Initial binding |
|---|---|
| `placement` | `Literal(Typed(TimePosition(Frame(0))))` |
| `transpose` | `Literal(Typed(I64(0)))` |
| `time_scale` | `Literal(Typed(Rational(1/1)))` |
| `amplitude_scale` | `Literal(Typed(F64(1.0)))` |
| `repeat` | `Literal(Typed(U32(1)))` |

The implementation uses the existing safe `Rational::one()` and
`FiniteF64::ONE` values. It does not conflate frame zero with seconds zero or
integer variants with numerically equal values of another type. The public
fields support ordinary explicit edits; no `Default`, reset helper, validation,
resolution, or execution API is provided. `VoiceDefinition` remains an
independently owned value, and neither Node ID, kind, resolved target
Definition, nor the fixed Audio Output Definition is duplicated here.

U02 is resolved with these field classes:

| Class | Fields | Contract |
|---|---|---|
| Structurally required | `mode`, `voice` | Missing or unknown `mode`, or missing `voice`, is Structural. |
| Fixed default | `placement`, `transpose`, `time_scale`, `amplitude_scale`, `repeat` | These are non-optional Model fields. A future Reader materializes the fixed typed literal if JSON omits the field; canonical output always emits the retained binding. Explicitly writing the same default and omitting it normalize to the same Model. |
| No default, required to render | `sequence`, `output_channels` | These remain optional in the Model. Omission is a saveable semantic incompleteness; a dependent render requires them. No empty Sequence, channel count, or Voice-derived count is inferred. |
| Context-resolved | `tuning`, `tempo_map`, `tempo_origin` | Omission remains `None`; a future Resolver computes context-dependent values without writing them back. |
| Optional metadata | `name`, `description` | Omitted values are `None`; present strings are retained. |

JSON `null` is not an alias for omission; a null in an optional or required
Renderer field is Structural. A known expected-type mismatch or a Renderer-setting
`NoteField` remains Structural under the existing format rules. Unresolved
references and `output_channels: 0` remain Semantic. An explicit invalid
Binding is never replaced by a fixed default or made to fall through to a
lower-priority contextual default. In particular, tuning and performance Tempo Map precedence remains
explicit Renderer value, top-level Sequence defaults, then Project defaults;
an invalid explicit value does not fall back. Pitch/Tuning requirements remain
dependent on the Sequence content. No such resolution or validation is
implemented here.

`tempo_origin` is contextual rather than a fixed `0/1` default. The existing
rule is preserved: Beat placement with the same resolved logical Tempo Map ID
uses the placement beat; Beat placement with a different map uses `0/1`; and
Seconds or Frame placement uses `0/1`. Map identity is resolved logical ID,
not content equality. `None` therefore remains distinct from an explicit
Rational zero. Editing placement or Tempo Map never rewrites the origin.

The future canonical form always includes `kind: sequence_renderer`,
`mode: per_note`, `placement`, `transpose`, `time_scale`, `amplitude_scale`,
`repeat`, and `voice`. Metadata and the five optional settings are emitted
only when `Some`; `null` is not emitted. The fixed-default fields serialize
the value actually held, including explicit Parameter bindings or non-default
literals. `voice` preserves the H.3g.6a contract: its `graph` and `output` are
present, while `arguments` and `inputs` have the already documented map
canonicalization. These are design contracts only; Reader, Serializer, and
Schema behavior is not implemented in H.3g.6b.

The scope matrix remains:

| Value | Scope |
|---|---|
| Renderer setting `Parameter` reference | Graph containing the Renderer |
| `SequenceRef`, `TuningRef`, `TempoMapRef` | Project-wide maps |
| Beat `TimePosition` Tempo Map reference | Existing `TimePosition` contract |
| Voice `graph` / `output` | Project Graph map / selected Output in Voice Graph |
| Voice Argument/Input destination keys | Voice Graph interface |
| Parameter, Graph Input, or Node Output references inside Voice bindings | Renderer-containing parent Graph |
| Allowed Voice NoteField / NoteGate | Current Note Context |

Renderer settings do not gain Note Context access. The Voice Graph's own
bindings stay within its own Graph. Asset, Sequence, Tuning, and Tempo Map
reference semantics are unchanged.

The implementation adds no binding validator, default application beyond the
constructor's fixed values, contextual resolver, channel inference, renderer
execution, JSON handling, or dependencies. Raw/typed literals, malformed
context-forbidden values, and unresolved typed references are retained only
to the extent the existing common Model can represent them; this does not
make structurally invalid input readable or savable. Clone is independent and
derived Equality compares all fields structurally, including optional None
versus explicit values and nested Voice maps.

### RD-D01–RD-D30 implementation record

| Decisions | Result |
|---|---|
| RD-D01–D06 | Implemented two types; only `PerNote`; non-optional Mode and independently owned Voice; optional metadata; all settings reuse `StaticBinding`. |
| RD-D07–D12 | Implemented exact non-optional/optional storage split for five fixed defaults, sequence, output channels, tuning, tempo map, and tempo origin. |
| RD-D13–D16 | Implemented `new(mode, voice)`, five exact defaults, Reader-side omission normalization contract, and always-present canonical fixed-default fields. |
| RD-D17–D20 | Recorded saveable semantic incompleteness for missing sequence/channels, Structural null, no model write-back for contextual defaults, and no fallback for explicit invalid values. |
| RD-D21–D24 | Renderer-setting NoteField remains forbidden; existing scope rules are retained; public fields; derived structural Equality. |
| RD-D25–D28 | No Default trait; no NodeId/kind/outputs; independent ownership without new boxing; extended `sequence_renderer.rs`. |
| RD-D29–D30 | At H.3g.6b completion, U02 was resolved and Node enum integration remained for H.3g.6c; integration is completed below. |

### SR01–SR36 coverage

The implementation evidence is in
`crates/functone-project/tests/sequence_renderer_definition.rs`. The tests
exercise Model values only; the Reader, Serializer, Schema, validators,
resolver, and renderer are not present in these checks.

| IDs | Evidence |
|---|---|
| SR01–SR03 | `mode_constructor_and_fixed_defaults_have_exact_literal_shapes` checks `PerNote`, its `per_note` spelling, and the exact supplied Voice value. |
| SR04–SR05 | Same test checks both metadata fields and all five optional settings initialize to `None`. |
| SR06–SR11 | Same test independently pattern-matches frame-zero, I64 zero, Rational one, F64 one, and U32 one literal variants and checks expected types. |
| SR12–SR15 | `all_settings_retain_typed_literals_parameter_bindings_mismatches_and_note_fields` checks each of ten fields with matching literal, parent Parameter binding, mismatched literal, and NoteField. |
| SR16–SR19 | `raw_literals_retain_storage_form_and_references_remain_unresolved_values` checks Raw retention, unresolved project IDs, Beat placement's map reference, and independence of Voice values from Renderer settings. |
| SR20–SR24 | `optional_settings_transitions_and_zero_values_remain_distinct` checks None/Literal/Parameter/None transitions, channels None/0/1/2, tuning/map optionality and tempo-origin None versus explicit zero. |
| SR25–SR29 | `edits_do_not_resolve_context_or_replace_explicit_invalid_values` checks non-destructive placement/map/sequence edits, fixed-field replacement, and invalid explicit values not overwritten. |
| SR30–SR33 | `clone_edits_all_settings_metadata_and_owned_voice_independently` checks Clone equality then independently edits all ten settings, metadata, Voice IDs, and Voice maps while checking the original remains intact. |
| SR34–SR36 | `equality_compares_each_field_and_existing_binding_and_voice_contracts` changes each distinct field separately, covers None/Some and literal/parameter structures, F64 signed zero, Raw/Typed, and Voice map insertion order/equality. Different Mode inequality is inapplicable because `PerNote` is the sole Mode. |

The only non-blocking carry-forward is H.3g.6c's integration review of these
types into `NodeDefinition`, including its enum layout. H.3g.8 remains the
owner of layout measurement and any evidence-based boxing decision. F-H3G5-01
remains with H.5/H.7 for unknown Voice/Graph destination-name diagnostic
classification; the known `Envelope::value_at` interpolation issue remains
open and unchanged.

H.3g.6b is complete: the public Mode and Definition, constructor defaults,
U02 contract, 36 coverage checks, documentation consistency review, and
required verification were recorded. H.3g.6c and the H.3g.6 integration
review are recorded below.

## H.3g.6c Node Definition and Common API

`NodeDefinition` is implemented in `crates/functone-project/src/model/node.rs`
and re-exported from `functone_project::model`. The enum has exactly the three
Project Node kinds and keeps the concrete payloads inline:

```rust
pub enum NodeDefinition {
    Primitive(PrimitiveNodeDefinition),
    GraphInstance(GraphInstanceDefinition),
    SequenceRenderer(SequenceRendererDefinition),
}
```

There is no Unknown/Raw/Invalid/Voice variant or independent `NodeKind` enum.
`kind_name()` returns the exact stable tags `primitive`, `graph`, and
`sequence_renderer`, without allocating or consulting metadata, Catalogs, or
references. This matches existing Project-facing enum APIs that use
`kind_name()`.

The common metadata APIs borrow the actual owned fields:

```rust
node.name() -> Option<&str>
node.description() -> Option<&str>
node.name_mut() -> &mut Option<String>
node.description_mut() -> &mut Option<String>
```

They do not clone, trim, normalize, or synthesize values. `None`, empty
strings, whitespace, Unicode, and newlines remain distinct. Editing one field
does not modify the other metadata field, kind, or payload. GUI display-name
fallback remains the caller's responsibility.

`From<PrimitiveNodeDefinition>`, `From<GraphInstanceDefinition>`, and
`From<SequenceRendererDefinition>` move each complete value into its matching
variant. They do not reconstruct through constructors, clone the payload,
normalize metadata, or alter bindings. Reverse conversions and payload
accessor helpers are not added. The enum derives `Debug`, `Clone`,
`PartialEq`, and `Eq`; it has no `Default` implementation. A kind replacement
is explicit whole-value replacement and does not migrate old metadata or
rewrite other Nodes' references.

### NE-D01–NE-D25 implementation record

| Decisions | Result |
|---|---|
| NE-D01–D04 | Implemented the closed three-variant enum; no Unknown, Raw, Invalid, Empty, future kind, or standalone Voice variant. |
| NE-D05–D08 | Started with inline payloads, measured Native/WASI size and alignment, ran strict and explicit `large_enum_variant` Clippy; broader optimization remains H.3g.8. |
| NE-D09–D14 | Implemented `kind_name`, borrowed/mutable Name and Description; no normalization or common parameter/input/output API. |
| NE-D15–D16 | Implemented the three consuming `From` conversions; no inverse conversion. |
| NE-D17–D20 | Derived the four requested traits, no Default; NodeId stays an outer Map key and payloads remain independently owned. |
| NE-D21–D25 | Extended `node.rs`, re-exported through `model`, deferred validation/resolution and GraphDefinition; H.3g.6 closes after this integration review. |

### Ownership measurement and selection

The initial all-inline candidate was measured with temporary test code using
`std::mem::size_of` and `align_of` in a small Integration Test. It was run in
the Debug test profile on Native and `wasm32-wasip1` through Wasmtime. The
temporary measurement test was removed and is not part of the final suite.
The test reports type inline storage only; it excludes allocations owned by
Strings, maps, vectors, and nested payloads.

| Type | Native size | Native align | WASI size | WASI align |
|---|---:|---:|---:|---:|
| `PrimitiveNodeDefinition` | 120 | 8 | 60 | 4 |
| `GraphInstanceDefinition` | 120 | 8 | 60 | 4 |
| `SequenceRendererDefinition` | 544 | 8 | 472 | 8 |
| `NodeDefinition` inline candidate A | 544 | 8 | 472 | 8 |

Environment: `x86_64-unknown-linux-gnu` (64-bit Native) and
`wasm32-wasip1` (32-bit pointer width); Rust/Cargo 1.85.1; Wasmtime 51.0.0.
The repository's Nix-store toolchain binaries were used. `nix develop` itself
hit a read-only Nix fetcher-lock error during this stage; this did not prevent
measurement or verification with those same pinned Nix-store tools. Build
profile was Cargo Debug. The test printed the actual `size_of`/`align_of`
results on each target; these are measurements, not estimates.

Strict workspace Clippy passed with `-D warnings`. A separate
`cargo clippy -p functone-project --all-targets -- -W
clippy::large_enum_variant` check also completed without a warning. Since
candidate A produced no large-enum lint, candidate B (Box only the
SequenceRenderer variant) was not implemented or measured, as specified by
the selection procedure. Candidate C (Box all variants) was not measured.
The provisional choice is therefore all-inline candidate A, with no
Clippy suppression or threshold change. This is not a final memory-layout
optimization decision: H.3g.8 must revisit inline, Renderer-only Box, all-Box,
and any justified field-level option using broader ownership and workload
evidence. No heap-payload, allocation, RSS, Clone, Drop, or performance
measurements were made here.

### NE01–NE32 coverage

Evidence is in `crates/functone-project/tests/node_definition_enum.rs`.
These tests use the public Model API and do not parse, resolve, validate, or
render a Project.

| IDs | Evidence |
|---|---|
| NE01–NE03 | `variants_kind_tags_and_from_conversions_preserve_complete_payloads` directly constructs and pattern-matches all three variants. |
| NE04–NE06 | Same test asserts exact tags `primitive`, `graph`, and `sequence_renderer`. |
| NE07–NE08 | Same test converts each concrete Definition with `From` and checks complete payload equality, including non-default Renderer values, missing reference, NoteField, and Voice NodeOutput. |
| NE09–NE12 | `metadata_api_borrows_and_edits_each_concrete_payload_without_normalizing` checks None, empty, whitespace, Unicode, and newline Name/Description on each variant and matches the concrete fields. |
| NE13–NE16 | Same test uses `name_mut`/`description_mut`, checks independent results and payload preservation, then restores both fields to None. |
| NE17–NE19 | `variant_equality_clone_and_payload_edits_remain_structural_and_independent` checks equal same-variant values, all three cross-variant inequalities, and a payload-only difference for each variant. |
| NE20–NE24 | Same test clones and edits Primitive operation/Parameter/Multiple, Graph/Argument/Input, and Renderer settings/Voice, then confirms the original values remain equal to their pre-edit forms. |
| NE25–NE28 | `heterogeneous_node_map_keeps_external_ids_references_and_replacements_independent` stores all three variants under `NodeId`, edits a second-ID copy independently, and compares maps built with different insertion orders. |
| NE29 | Same test removes the Primitive producer and checks both the returned Definition and unchanged Graph Instance/Voice NodeOutput IDs. |
| NE30, NE32 | Same test replaces the Graph Instance at the same NodeId with a Primitive; it checks old/new values and confirms another Node's references remain unchanged and metadata is not migrated. |
| NE31 | Variant/Map tests retain an unregistered Operation ID candidate, unresolved Graph/Node/Port IDs, forbidden NoteField/NoteGate, Renderer `None` output channels, zero channels, and a mismatched Renderer Binding without validation. |

No NE item is deferred or inapplicable. Existing concrete-definition tests
remain the detailed evidence for their own fields; these new checks focus on
the enum, common API, conversions, and mixed-map composition.

### H.3g.6a–6c integration review

The integrated surface preserves the completed 6a/6b contracts:

- `VoiceDefinition` still has required `GraphId` and `OutputPortId`,
  `BTreeMap<ParameterId, StaticBinding>` arguments, and
  `BTreeMap<InputPortId, SignalBinding>` inputs. It remains nested in the
  Sequence Renderer and is not a Node variant. Parent Graph, Voice Graph, and
  Note Context scopes and all NoteField/NoteGate use-site limits are intact.
- `SequenceRendererMode` remains PerNote only with tag `per_note`. The
  Renderer retains all 14 fields, all ten `StaticBinding` settings, five fixed
  defaults, five optional settings, and the U02 omission/canonicalization
  contract. Voice remains independently owned.
- `NodeDefinition` composes the three concrete Node kinds while keeping
  `NodeId` external. Metadata APIs point at existing fields; `From` consumes
  and preserves complete payloads. Clone and derived equality remain
  structural, and separate NodeOutput references are unchanged by Map removal
  or explicit Variant replacement.
- S01, U01, U02, and U03 remain resolved. F-H3G5-01 remains an H.5/H.7
  diagnostic-design question. H.3g.6 introduced no GraphDefinition, Project
  Root, Catalog, Reader, Serializer, Schema, Validator, Resolver, or Runtime
  lowering.

H.3g.6c and H.3g.6 as a whole are complete. The 6c tests added four Native and
WASI Integration Tests. Final verification reports 264 Unit Tests passed/3
ignored, 35 Integration Tests passed, 27 normal doctests passed, and 25
compile-fail doctests passed; WASI reports 264 Unit Tests passed/3 ignored
and 35 Integration Tests passed. Workspace tests, strict Clippy, formatting,
and `wasm32-unknown-unknown` check passed. The normal dependency tree remains
only `functone-math`. At that point H.3g.7 was next; its completion is
recorded below. H.3g.8–H.3g.9, H.3g as a whole, H.3h, H.3i, H.3, and M5.1
remain incomplete.

### H.3g.8 ownership evaluation handoff

The 6c measurements are a minimal inline-layout baseline only. H.3g.8 owns a
broader comparison of inline payloads, Renderer-only boxing, all-variant
boxing, and any evidence-based large-field option across Native/WASM targets
and representative Graph workloads. It should evaluate Map element and heap
payload costs, allocation, construction, Clone, Drop, and memory consumption.
Passing Clippy is not proof that the selected inline layout is optimal.

## H.3g.7 Graph Definition

`GraphDefinition` is implemented in `crates/functone-project/src/model/graph.rs`
and re-exported from `functone_project::model`. Its exact public fields, in
Project object order, are:

```rust
pub struct GraphDefinition {
    pub name: Option<String>,
    pub description: Option<String>,
    pub parameters: BTreeMap<ParameterId, ParameterDefinition>,
    pub inputs: BTreeMap<InputPortId, InputPortDefinition>,
    pub nodes: BTreeMap<NodeId, NodeDefinition>,
    pub outputs: BTreeMap<OutputPortId, OutputPortDefinition>,
}
```

It derives `Debug`, `Clone`, `PartialEq`, `Eq`, and `Default`. `new()` delegates
to `default()`. Both create `None` metadata and four empty maps; neither creates
IDs, ports, Parameters, Nodes, Defaults, or Runtime state. `GraphId` is not a
field: the future Project Root owns `BTreeMap<GraphId, GraphDefinition>`.
Parameter, Input, Node, and Output IDs remain four independent typed key
namespaces. All Node kinds share `nodes`; there is no independent connection
collection because bindings remain on Node Inputs and Output sources.

Project Format already permits omission of each Graph map and treats omission
as empty; canonical serialization emits all four maps in the established
`name`, `description`, `parameters`, `inputs`, `nodes`, `outputs` order. Those
are Reader/Serializer contracts, not behavior implemented or tested by this
Model type. Empty Graphs, incomplete values, unresolved references, and
self/mutual cycles are retained as ordinary owned values. Removing or
replacing a Definition does not rewrite any reference. This is representability
evidence, not validation, cycle detection, savability, or renderability.

### GD-D01–GD-D27 implementation record

| Decisions | Result |
|---|---|
| GD-D01–D06 | Implemented the six-field Graph value with the agreed existing Definition and typed-ID maps. |
| GD-D07–D10 | GraphId remains external; `new()` and derived `Default` create the same metadata-free empty Graph. |
| GD-D11–D13 | Four typed key namespaces remain independent; all three Node kinds share one map; connections remain in existing Bindings. |
| GD-D14–D18 | Public fields, no high-level editing API; removal/replacement is non-destructive; incomplete and cyclic reference values are retained. |
| GD-D19–D21 | Independent ownership and derived structural equality cover all six fields; BTreeMap insertion order does not affect equality. |
| GD-D22–D27 | Implemented in `graph.rs`; no Project Root; retained H.3g.6 inline NodeDefinition layout; no layout measurement, resolution, validation, or JSON specification changes. |

### GD01–GD40 coverage

All items were checked by the public-API Integration Tests in
`crates/functone-project/tests/graph_definition.rs`. The tests construct and
inspect Rust Model values; they do not run a Reader, Serializer, validator,
resolver, or Runtime.

| IDs | Evidence and assertions |
|---|---|
| GD01–GD07 | `constructor_default_metadata_and_public_map_types_are_exact`: separately asserts all six fields for both `new()` and `default()`, their equality, Metadata states, and exact public map types. |
| GD08–GD16 | `four_maps_use_independent_typed_namespaces_and_share_node_kinds`: fills all maps using the same text under different typed IDs, verifies all Node variants, per-map replacement returns, and moving/editing a Node under a different key. |
| GD17–GD23 | `passthrough_incomplete_and_unresolved_graph_values_are_retained` plus the map aggregation test: asserts a node-free GraphInput-to-Output path, Parameter/GraphInput/NodeOutput bindings, Single/ordered duplicate Multiple, missing Output source, unresolved typed IDs and incomplete Renderer settings. |
| GD24–GD25 | `node_self_and_mutual_cycles_are_stored_as_logical_references`: asserts self-reference and both Node-to-Node references including OutputPortIds, Clone equality, and independent clone editing. |
| GD26–GD27 | `graph_self_and_mutual_cycles_use_external_graph_id_map`: uses local `BTreeMap<GraphId, GraphDefinition>` values to assert self-reference and both directions of Graph references, then clones/compares without recursive expansion. |
| GD28–GD34 | `deleting_definitions_keeps_parameter_input_node_output_and_graph_references` and `passthrough_incomplete_and_unresolved_graph_values_are_retained`: assert retained Parameter/GraphInput/NodeOutput/Graph/Voice Output IDs after removals and preserve representative mismatched defaults and contextually forbidden Bindings. |
| GD35–GD36 | `clone_edits_all_maps_independently_and_preserves_original_values`: edits metadata and every map (adding, replacing, and removing entries), changes Node/Voice Bindings, then checks specific clone values and original equality/content. |
| GD37–GD39 | `equality_covers_every_field_and_all_map_order_and_value_contracts`: changes each of six fields independently, checks each map's key/value/count differences and insertion-order independence, plus Node Variant, Single/Multiple, ordered duplicate, and Output-source differences. |
| GD40 | Same equality test: equal Graph values under distinct GraphIds compare equal; the outer Graph map includes its keys in equality. |

No GD item is deferred or inapplicable. H.3g.9's integrated Graph Sketch,
Sequence/Asset/Control cross-model fixture, and whole-H.3g review remain
separate. No root Graph registry or fixture of that broader scope was added.

### H.3g.7 completion and handoff

H.3g.7 is complete: the public Graph Definition and `new()`/`Default`,
four-map integration, 40 coverage contracts, cycle/reference retention,
documentation review, and required verification are recorded. S01, U01, U02,
and U03 are unchanged and remain resolved. F-H3G5-01 remains for H.5/H.7;
the known `Envelope::value_at` interpolation issue remains open. H.3g.8 owns
the first GraphDefinition-based layout and ownership evaluation, reusing the
H.3g.6c inline measurements without treating them as new H.3g.7 results.
H.3g.9 owns the integrated Graph Sketch and whole-stage review. H.3g.8 and
H.3g.9, H.3g as a whole, H.3h, H.3i, H.3, and M5.1 remain incomplete.

## Verification boundaries

H.3g.1–H.3g.7 establish the specification, individual Project Graph values,
and Graph aggregate. They do not claim that a Project Root, Reader, Serializer,
Schema, Semantic Validation, Runtime Lowering, Resolver, Note Context, or Graph
execution exists. H.3g.8a's boundary review, H.3g.8b.1 architecture, and
H.3g.8b.2 Steps 1–2 (safe accounting and the System-backed adapter) are
complete; detailed Native/WASI allocation verification and subsequent
H.3g.8 stages and H.3g.9 remain future work.

## H.3g.8 plan and H.3g.8a review

H.3g.8 has five separately reviewed stages. H.3g.8a performs the boundary and
ownership review before measurement; 8b designs a reproducible measurement
harness; 8c performs Native/WASI comparisons; 8d evaluates results and agrees
the layout decision; 8e applies the agreed Production change, remeasures
Production types, and completes the review. H.3g.8a has two steps: read-only
investigation and documentation. Its investigation baseline was
`55b93d10bbff779d568a8b265e2e885f337d6013` on `main`. Step 1 made no file
changes, builds, tests, measurements, commits, or pushes. Step 2 is recorded in
[`H3G_BOUNDARY_REVIEW.md`](H3G_BOUNDARY_REVIEW.md).

The overall decisions ML-D01–ML-D30 and H.3g.8a decisions BR-D01–BR-D38 are
recorded in that review. The current all-inline Node enum is the baseline;
Renderer-only Box and all-Variant Box are comparison candidates. A selected
large-field Box candidate requires evidence. Measurement-only candidate types
are the first comparison approach. Production changes wait for H.3g.8d
agreement. Layout, Heap, Allocation, Construct/Clone/Drop, supplementary
Equality/Traversal, Native/WASI targets, Release timing, repeated statistics,
workloads and raw data are separate measurement concerns. Counting Allocator
is a candidate, not a selection. Allocation instrumentation is to be separated
from elapsed-time measurement. H.3g.9 is not started by this plan.

H.3g.8a documents Project/Runtime/Catalog boundaries, ownership separately
from logical references, BC01–BC20 and their existing evidence, BR01–BR36,
historical measurement conditions, and public API effects. Morning Sketch is a
static single-sample reference; Morning Sketch-like W6 and Multi-Graph W7 are
additional workload candidates, not selected workloads. Candidate D remains
on hold until evidence supports comparison.

F-H3G8A-01 remains open pending H.3g.8b.2 Step 3. The measurement-only
Workspace member, dependency direction, default-member exclusion, package lint
boundary, Safe Rust accounting, and module-scoped System-backed adapter are
implemented. Production unsafe policy remains unchanged. The memory binary
contains the only allocator-module unsafe exception and global allocator
registration; detailed allocation event values and failure behavior remain
unverified. The architecture and current status are recorded in
[`H3G_MODEL_LAYOUT.md`](H3G_MODEL_LAYOUT.md).

H.3g.8a Step 1 and Step 2 are complete. H.3g.8b.1 and H.3g.8b.2 Steps 1–2
are complete. H.3g.8b.2 Step 3, H.3g.8b.3–8b.6 and H.3g.8c–8e remain
unstarted. H.3g.8, H.3g.9, H.3g, H.3h, H.3i, H.3 and M5.1 remain incomplete.
Under the approved E0 roadmap priority, this H.3g work is paused and is not a
gate to Early CLI rendering. E1 is complete; E2 is the next active milestone.

### H.3g.8b architecture status

H.3g.8b uses six separately scoped stages: Measurement Architecture (8b.1),
Counting Allocator (8b.2), Candidate Models (8b.3), Workload Generator
(8b.4), Measurement Runner (8b.5), and Harness Verification (8b.6). The full
measurement decisions MH-D01–MH-D32, architecture decisions MA-D01–MA-D28,
package layout, smoke verification, MA01–MA24 evidence, and accounting design
and coverage are maintained in [`H3G_MODEL_LAYOUT.md`](H3G_MODEL_LAYOUT.md).
MH-D31 names that detailed document; MH-D32 defers main measurements until
H.3g.8c.

The measurement package is `functone-model-layout-measure` under
`tools/model-layout-measure`, registered as a Workspace member but excluded
from the seven existing `default-members`. It depends on `functone-project`
only. Its common library and time binary forbid unsafe code; the memory binary
denies it and forbids unsafe operations in unsafe functions. H.3g.8b.2 Step 1
provides Safe Rust accounting with checked event counters, continuous Live
Bytes, interval Peak, snapshots/deltas and sticky errors. Step 2 adds a
module-scoped unsafe exception and a System-backed Global Allocator only in
`measure-memory`; Production unsafe policy is unchanged. Native/WASI basic
startup and empty-interval smoke checks pass, while detailed event verification,
candidate layouts, workloads, and final Production ownership remain future
work. F-H3G8A-01 remains Open until Step 3 confirms detailed counting and
safety.
