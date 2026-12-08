# H.3g Boundary and Ownership Review

## 1. Scope and Baseline

This document records H.3g.8a, Boundary and Ownership Review. The baseline is
the H.3g.7 completion commit `55b93d10bbff779d568a8b265e2e885f337d6013` on
`main`. Step 1 confirmed that HEAD matched the baseline and that the working
tree and index were clean. Step 1 was read-only: it ran no Build, Test,
measurement, edit, commit, or push. Step 2 documents those findings and the
additional decisions below. It changes Markdown documentation only.

The review covered the Project Format and design documents, Graph-related
Production Model and Runtime sources, public-API integration tests, previous
layout and measurement records, Nix/Cargo configuration, and the static JSON
structure of Morning Sketch. No current test or past measurement is described
as having been executed during Step 1.

H.3g.8 has five separately reviewed stages:

| Stage | Name | Responsibility |
|---|---|---|
| H.3g.8a | Boundary and Ownership Review | Responsibility boundaries, ownership structure, invariants and evidence |
| H.3g.8b | Measurement Design and Harness | Measurement design, candidate types and reproducible harness |
| H.3g.8c | Comparative Measurements | Native/WASI comparative measurement |
| H.3g.8d | Layout Evaluation and Decision | Evaluate results and agree final ownership structure |
| H.3g.8e | Implementation and Completion | Apply the agreed Production change, remeasure and complete review |

H.3g.8a has two steps: read-only investigation (complete) and documentation,
verification and commit (this task). Completing 8a does not complete H.3g.8.
H.3g.8b onward own measurement execution and any resulting decision.

### 1.1 H.3g.8 overall decisions ML-D01–ML-D30

| ID | Decision | Recorded plan |
|---|---|---|
| ML-D01 | Stages | Five stages, 8a–8e. |
| ML-D02 | Model boundary review | Complete the boundary review before measurement. |
| ML-D03 | Baseline | Current all-inline NodeDefinition. |
| ML-D04 | Candidates | Renderer-only Box and all-Variant Box. |
| ML-D05 | Large-field Box | Add a candidate only where evidence gives it value. |
| ML-D06 | Comparison method | Measurement-only candidate types are the first approach. |
| ML-D07 | Production change | Only after agreement in 8d. |
| ML-D08 | Type layout | Record `size_of` and `align_of`. |
| ML-D09 | Heap | Distinguish live, peak and cumulative requested bytes. |
| ML-D10 | Allocation events | Record alloc/realloc/dealloc. |
| ML-D11 | Primary performance | Construct, Clone, Drop. |
| ML-D12 | Supplementary performance | Equality and Traversal. |
| ML-D13 | Targets | Native and WASI. |
| ML-D14 | unknown-unknown | Compile-time confirmation. |
| ML-D15 | Timing profile | Release is the baseline profile. |
| ML-D16 | Statistics | Repeated runs, median and spread. |
| ML-D17 | Allocation method | Counting Allocator is the first candidate, not a decision. |
| ML-D18 | Instrumentation effect | Separate allocation counting from timing. |
| ML-D19 | Workloads | Vary Node kind ratio, binding density and scale. |
| ML-D20 | Harness | Preserve a reproducible harness. |
| ML-D21 | Normal tests | Do not run large measurements automatically. |
| ML-D22 | Data | Store Markdown plus CSV or JSON. |
| ML-D23 | Selection | Evaluate memory, performance and API together. |
| ML-D24 | Model contracts | Preserve existing contracts. |
| ML-D25 | Public API | State impacts explicitly. |
| ML-D26 | Final measurement | Remeasure Production types after implementation. |
| ML-D27 | Measurement report | Use `H3G_MODEL_LAYOUT.md` in the owning stage. |
| ML-D28 | Git | Verify and commit each substage separately. |
| ML-D29 | H.3g.8 completion | Complete after 8e review. |
| ML-D30 | H.3g.9 | Do not implement ahead of its stage. |

### 1.2 H.3g.8a decisions BR-D01–BR-D38

| ID | Decision | Recorded result |
|---|---|---|
| BR-D01 | Baseline | H.3g.7 completion commit above. |
| BR-D02 | Work method | Investigation followed by documentation. |
| BR-D03 | Step 1 | Read-only; complete. |
| BR-D04 | Step 2 | Document agreed investigation; complete here. |
| BR-D05 | Production Model | Unchanged. |
| BR-D06 | Runtime/DSP | Unchanged. |
| BR-D07 | Review boundary | Project, Runtime, Catalog, later processing. |
| BR-D08 | Ownership | Record inventory by type. |
| BR-D09 | Logical references | Distinguish from owned Definitions. |
| BR-D10 | Invariants | Record BC01–BC20. |
| BR-D11 | Coverage | Map existing tests to contracts. |
| BR-D12 | Coverage labels | Tested, Type-guaranteed, Documented, Deferred, Gap. |
| BR-D13 | Public API | State allowed candidate impacts. |
| BR-D14 | Project Format | Preserve values and version. |
| BR-D15 | Past measurements | Preserve source and conditions. |
| BR-D16 | New layout measurements | None in 8a. |
| BR-D17 | Performance measurements | None in 8a. |
| BR-D18 | Harness | Inspect existing code. |
| BR-D19 | Counting Allocator | Feasibility only in 8a; implementation is a later decision. |
| BR-D20 | unsafe | Record the measurement/Production boundary. |
| BR-D21 | Extra candidates | Record only; do not implement. |
| BR-D22 | Findings | Record category, evidence, impact and assigned stage. |
| BR-D23 | Review checklist | Cover BR01–BR36. |
| BR-D24 | Detailed record | `H3G_BOUNDARY_REVIEW.md`. |
| BR-D25 | Measurement report | H.3g.8b onward. |
| BR-D26 | Completion | After Step 2 documentation and verification. |
| BR-D27 | F-H3G8A-01 | Assign to H.3g.8b. |
| BR-D28 | Production unsafe rule | Keep current prohibition. |
| BR-D29 | Counting Allocator placement | Measurement-only crate is first candidate, not selected. |
| BR-D30 | unsafe scope | Examine only a minimal isolated boundary; no approval is implied. |
| BR-D31 | Existing harness | Use H.3f.5 methods as reference. |
| BR-D32 | Morning Sketch | Record as a static workload reference. |
| BR-D33 | Extra workloads | Consider Morning Sketch-like and Multi-Graph candidates. |
| BR-D34 | BC coverage | Strengthen links to exact functions and assertions. |
| BR-D35 | Historical results | Label profile, target and candidate/Production type clearly. |
| BR-D36 | Candidate D | Hold until evidence supports comparison. |
| BR-D37 | Allocation metrics | Hand off Baseline/Live/Peak/Residual distinctions to 8b. |
| BR-D38 | Candidate conditions | Design construction from common logical workloads. |

BR-D27–BR-D38 supplement rather than replace BR-D01–BR-D26. These decisions
do not select an allocator, approve unsafe code, choose W6/W7, choose
Candidate D, or settle the final Node ownership structure.

## 2. Responsibility Boundaries

### 2.1 Project Model and Runtime

The Project Model stores authored values, validated logical Typed IDs, and
unresolved Static/Signal Bindings. It does not store Runtime node/port IDs,
evaluated Parameters, resolved Bindings, Runtime Graphs, Render Keys, caches,
or rendered audio. `functone-project` has `functone-math` as its only normal
dependency; it does not depend on the DSP crate.

The DSP Runtime uses internal numeric Node and Port IDs, an AudioGraph with
Nodes and Edges, and Runtime-side checks for connection and graph execution.
Its Audio/Control DAG, operations, mixing, frame-domain processing, caches,
and Render Keys are execution concerns. In particular, a Runtime
`MemoryRenderCache` using shared `Arc` storage does not establish a shared-
ownership pattern for Project Definitions.

Project `GraphDefinition` and Runtime `AudioGraph` are different types with
different lifecycles. Project Beat, Seconds and Frame positions remain
distinguishable until a later lowering/resolution step. Model construction
does not convert authored coordinates into Runtime frames. Model structural
Equality compares authored structure, not Runtime Signal Equivalence,
rendered audio, or a Render Key.

Connections in the Project Model are carried by existing Binding values:
Primitive Input, Graph Instance Input, Voice Input, and Graph Output Source.
The Project Graph does not duplicate these as an Edge array, reverse index,
topological order, or cycle result. Runtime Edge structures are constructed
in the Runtime domain.

The Model can retain incomplete Graphs, unresolved logical references and
cycles where the existing Rust types permit them. This is a retention
property, not a claim of Project Format validity, savability, renderability,
or successful Runtime construction.

### 2.2 Operation Catalog

`PrimitiveNodeDefinition` stores an `OperationId` and authored binding maps.
It does not copy the Catalog's Parameter/Input/Output interface, declarations,
defaults, conditional Ports, or arity. Model Constructors do not perform
Catalog lookup or Catalog-dependent checking. The Catalog specifies operation
interfaces and constraints; Runtime Operations perform processing.

### 2.3 Later processing

The following responsibilities remain outside these Model constructors and
Graph aggregation:

| Responsibility | Owning work |
|---|---|
| Project JSON Reader and field diagnostics | H.5 |
| Canonical Serializer | H.6 |
| Schema generation | Later Schema stage |
| Structural/Semantic validation and reference resolution | H.5/H.7 |
| Cycle analysis and dependency closure | H.7 |
| Runtime lowering and execution | Later Runtime integration |
| Project Root | H.3i |
| Render Target | H.3h |

The Project Format documents contracts for these stages. Their documentation
is not evidence that these implementations exist.

## 3. Ownership Inventory

The following inventory is based on source declarations, not inferred layout.
“Inline” means a value is a field/enum payload rather than separately
Box-owned; it does not assert a stable Rust ABI or field offset. String, Vec,
and BTreeMap handles do not include their Heap payload in `size_of`.

| Type | Owned fields and Heap-bearing members | References / Clone / Equality |
|---|---|---|
| `ParameterDefinition` | `ParameterType`; optional name/description/unit Strings; `ParameterConstraints`; optional `TypedLiteral` default | ID is external Parameter Map key. Derived Clone/Eq covers all fields. |
| `ParameterConstraints` | Optional minimum and maximum `TypedLiteral` | Owns present literal values. Derived Clone/Eq. |
| `ParameterType` | Closed type enum; Array carries `Box<ParameterType>` | Existing Box handle is inline; recursive payload is separately allocated. Derived structural traits. |
| `PortType`, `AnalysisKind` | Closed Audio/Control/Analysis type values | No Definition or Runtime Port is owned. Structural equality. |
| `InputPortDefinition` | PortType, optional metadata Strings, `Option<SignalBinding>` default | InputPortId is an external key. Present default owns its Binding. |
| `OutputPortDefinition` | PortType, optional metadata Strings, `Option<SignalBinding>` source | OutputPortId is an external key. `None` source remains representable. |
| `PrimitiveInputBinding` | `Single(SignalBinding)` or `Multiple(Vec<SignalBinding>)` | Multiple owns ordered values and preserves duplicates. Vec payload is Heap-owned. |
| `PrimitiveNodeDefinition` | OperationId, metadata, Parameter→StaticBinding and Input→PrimitiveInputBinding BTreeMaps | Operation interface/output is not owned. Derived Clone/Eq covers values and Maps. |
| `GraphInstanceDefinition` | GraphId, metadata, child Parameter destination→StaticBinding and child Input destination→SignalBinding Maps | GraphId is an owned logical ID value; GraphDefinition target is not owned. |
| `VoiceDefinition` | GraphId, OutputPortId, Parameter→StaticBinding and Input→SignalBinding BTreeMaps | Target Graph and Output Definition are not owned. |
| `SequenceRendererMode` | Current closed `PerNote` enum | No future/unknown payload; derived Copy/Clone/Eq. |
| `SequenceRendererDefinition` | Mode, metadata, ten StaticBinding settings (five optional), owned VoiceDefinition | Referenced Sequence/Tuning/TempoMap and Voice Graph definitions are not owned. Binding/Map/Voice payloads participate in Clone/Eq. |
| `NodeDefinition` | Inline `Primitive`, `GraphInstance`, `SequenceRenderer` payload variants | No NodeId or kind String field. Derived Clone/Eq includes variant and payload. |
| `GraphDefinition` | Name/description and four BTreeMaps: Parameter, Input, Node, Output | GraphId is external. Clone copies owned maps and values, not referenced Graphs. Equality compares all six fields. |

### 3.1 Foundation values

| Type | Source-backed ownership facts and measurement relevance |
|---|---|
| `LogicalId` and typed IDs | A typed ID wraps `LogicalId(String)`; it owns validated spelling. IDs stored in Map keys have their own String payload. |
| `NodeOutputRef` | Owns a NodeId and OutputPortId value; it does not own a Node. |
| `StaticBinding` | Literal(LiteralValue), Parameter(ParameterId), or NoteField. The Parameter ID does not own a ParameterDefinition. |
| `SignalBinding` | NodeOutput(NodeOutputRef), GraphInput(InputPortId), Constant(StaticBinding), NoteGate. GraphInput/Node references are ID values. |
| `LiteralValue` | Typed(TypedLiteral) or Raw(RawLiteral), preserving distinct authored forms. |
| `TypedLiteral` | Closed variants include primitive values, String, Array(Vec), enum String, Builtin and typed references/time values. Array storage is Heap-owned; recursive depth is not a size guarantee. |
| `BuiltinValue` | Existing Box payloads include `ControlDefinition` and `TimeRange`; other variants retain their declared payload form. Box handle and payload are separate size concepts. |
| `RawLiteral` | Owns a flat `Vec<RawNode>` arena; child relationships use node indexes, with token/string data in the owned arena. Clone duplicates owned storage. |
| `FiniteF64`, `Rational` | Value types; Rational is normalized by its API. FiniteF64's existing equality semantics, including signed zero distinction, are inherited by containing Model Equality. |
| `TimePosition`, `TimeRange` | Frame/Seconds/Beat coordinate variants remain distinguishable. Beat owns a TempoMapId value; ranges own positions. |
| Control / Matrix / Samples payloads | Control curves and samples use Vec-backed points/values; Matrix literals can contain nested TypedLiteral arrays. Payload size depends on contents. |

No standalone layout is inferred for types whose records say “not measured.”
Option layout, enum niche behavior, BTreeMap internals, and allocator
overheads are not inferred from source declarations.

## 4. Logical References

The ID fields below own the ID value (including its logical-ID text); they do
not own the referenced Definition:

* `GraphInstanceDefinition` owns a `GraphId`, not the referenced
  `GraphDefinition`.
* `VoiceDefinition` owns a `GraphId` and `OutputPortId`, not the Graph or
  Output Definition.
* `NodeOutputRef` owns `NodeId` and `OutputPortId`, not a Node Definition.
* Parameter Bindings carry a `ParameterId`; GraphInput Bindings carry an
  `InputPortId`.

Thus self-reference and mutual reference are finite ID-bearing values, not
recursive Rust ownership. Cloning a Graph clones its owned keys, values and
payloads. It does not resolve or recursively clone Graphs addressed by IDs.
For later memory measurements, referenced Graph payloads must not be counted
as owned payloads of each Graph Instance/Voice. Any whole Project Graph Map
workload owns each map entry once, plus the ID strings retained in keys and
references.

## 5. Boundary Contracts

BC01–BC20 are invariants for all H.3g.8 ownership candidates and for H.3g.8e
regression review.

| ID | Contract | Source / documentation | Test evidence and coverage |
|---|---|---|---|
| BC01 | Preserve existing Typed IDs | `types/logical_id.rs`, `model/id.rs`; H3G design | Typed-ID compile-fail doctests establish cross-ID type separation. **Type-guaranteed, Tested** |
| BC02 | GraphId/NodeId remain external Map keys | `model/graph.rs`, `model/node.rs`; PROJECT_FORMAT | `graph_definition.rs::four_maps_use_independent_typed_namespaces_and_share_node_kinds`; `node_definition_enum.rs::heterogeneous_node_map_keeps_external_ids_references_and_replacements_independent`. **Tested, Documented** |
| BC03 | Keep four Graph Map namespaces distinct | GraphDefinition field types | `graph_definition.rs::constructor_default_metadata_and_public_map_types_are_exact` asserts exact Map types; `four_maps_use_independent_typed_namespaces_and_share_node_kinds` stores the same text in all four. **Type-guaranteed, Tested** |
| BC04 | Keep independent ownership; do not introduce shared ownership | Definition fields and derived Clone; no Arc/Rc in target Models | Clone tests in graph, node, voice and renderer Integration files edit clones independently. **Type-guaranteed, Tested** |
| BC05 | Clone edits do not change source values | derived Clone on major definitions | `graph_definition.rs::clone_edits_all_maps_independently_and_preserves_original_values`; `node_definitions.rs::primitive_node_clone_edits_are_independent_and_operation_changes_do_not_rewrite_maps`; `graph_instance_clone_edits_are_independent_and_keep_parent_child_ids_separate`; `voice_definition.rs::voice_clone_edits_are_independent_and_graph_or_output_changes_keep_bindings`; `sequence_renderer_definition.rs::clone_edits_all_settings_metadata_and_owned_voice_independently`. **Tested** |
| BC06 | Preserve structural Model Equality | derived PartialEq/Eq | Graph `equality_covers_every_field_and_all_map_order_and_value_contracts`; node, voice and renderer equality tests compare payload differences. **Tested** |
| BC07 | BTreeMap insertion order does not affect equality | BTreeMap-valued fields | Graph equality test, `voice_definition.rs::voice_equality_compares_each_field_and_map_contents_but_not_map_order`, renderer equality test. **Tested** |
| BC08 | Preserve Multiple order and duplicates | `PrimitiveInputBinding::Multiple(Vec<SignalBinding>)` | `primitive_input_binding.rs::primitive_input_binding_preserves_variant_order_duplicates_and_equality` asserts variant, sequence, duplicate and equality differences. **Tested** |
| BC09 | Preserve Optional None/Some distinction | Option fields on Ports, Renderer, Graph | `graph_port_definitions.rs::graph_output_sources_clone_equality_and_external_ids_are_independent`; `sequence_renderer_definition.rs::optional_settings_transitions_and_zero_values_remain_distinct`; Graph incompleteness tests. **Tested, Type-guaranteed** |
| BC10 | Preserve Metadata exactly, including None/empty/Unicode/space/newline | public `Option<String>` fields | `node_definition_enum.rs::metadata_api_borrows_and_edits_each_concrete_payload_without_normalizing`; graph and renderer tests assert distinct values. **Tested, Documented** |
| BC11 | Retain incomplete states without claiming validity | optional Source/renderer settings and public fields; PROJECT_FORMAT | `graph_definition.rs::passthrough_incomplete_and_unresolved_graph_values_are_retained`; renderer optional-state test. Reader/Serializer acceptance and canonical output remain unimplemented. **Tested, Documented, Deferred** |
| BC12 | Retain unresolved IDs without rewriting them | binding/reference value types | Graph deletion/unresolved tests, Voice scope tests, Node mixed-map tests assert exact IDs. Resolution/diagnostics are deferred. **Tested, Deferred** |
| BC13 | Model can hold cycles through IDs | NodeOutputRef and GraphId fields | `graph_definition.rs::node_self_and_mutual_cycles_are_stored_as_logical_references` and `graph_self_and_mutual_cycles_use_external_graph_id_map` assert references, Clone and Equality. Cycle detection is deferred. **Tested, Deferred** |
| BC14 | Preserve Model's ability to hold context-forbidden Bindings | shared closed Binding types | `node_definitions.rs::primitive_and_graph_instance_retain_contextually_forbidden_bindings`; Voice and Renderer binding tests assert representative disallowed values remain. Reader/Validator rejection is deferred. **Tested, Documented, Deferred** |
| BC15 | Deletion/replacement does not repair other references | public BTreeMap operations; no repair API | `graph_definition.rs::deleting_definitions_keeps_parameter_input_node_output_and_graph_references`; `node_definition_enum.rs::heterogeneous_node_map_keeps_external_ids_references_and_replacements`. **Tested** |
| BC16 | Preserve exact fixed Renderer Default literal types and values | `sequence_renderer.rs::SequenceRendererDefinition::new`; H3G design | `sequence_renderer_definition.rs::mode_constructor_and_fixed_defaults_have_exact_literal_shapes` asserts Frame(0), I64(0), Rational(1/1), F64(1.0), U32(1). **Tested, Documented** |
| BC17 | Do not write contextual defaults into Model or replace invalid explicit values | Renderer Option fields and public bindings | `sequence_renderer_definition.rs::edits_do_not_resolve_context_or_replace_explicit_invalid_values` asserts retention. Resolver priority/application is deferred. **Tested, Documented, Deferred** |
| BC18 | Keep NoteField/NoteGate use-site restrictions | shared Static/Signal Binding type; Voice/Renderer Rustdoc; PROJECT_FORMAT | `voice_definition.rs::voice_arguments_retain_note_fields_and_parent_scope_bindings`; `voice_inputs_retain_allowed_and_contextually_disallowed_signal_forms`; Renderer all-settings test retains NoteFields. Types distinguish Static/Signal forms but do not enforce every use site. Validation is deferred. **Tested, Documented, Deferred** |
| BC19 | Preserve parent/child/Note Context scopes | Rustdoc in node, sequence_renderer, binding modules | Node/Voice tests assert child destination IDs separately from parent reference IDs. Actual scope resolution is deferred. **Tested, Documented, Deferred** |
| BC20 | Preserve Project Format values and version | `docs/PROJECT_FORMAT.md`, `DECISIONS.md` | No Reader/Serializer conformance test exists at this Model stage. This review changes no values/version. **Documented, Deferred** |

There is no newly identified BC coverage gap that blocks H.3g.8a. Reader,
Serializer, Resolver and Validator behavior remains future-stage coverage,
not an implementation gap in this ownership review.

### 5.1 S01 and U01–U03

* **S01:** Graph Output `source` is `Option<SignalBinding>`; None is a
  saveable semantic incompleteness and canonical output omits it. The Model
  retention has tests; Reader/Serializer behavior is documented and deferred.
* **U01:** Graph Input `default` is `Option<SignalBinding>`. Its permitted
  Project Format forms remain narrower than the Model's representable forms.
* **U02:** Renderer mode/voice are structurally required; five fixed defaults
  are non-optional; five other settings remain optional; contextual defaults
  are not materialized. These Model states are tested. Reader normalization
  and resolution remain deferred.
* **U03:** Primitive Single and Multiple are distinct, with Multiple order and
  duplicates retained. Wrong JSON outer shape is Structural; catalog-specific
  arity inside the right shape is Semantic. The Rust storage is tested; Reader
  and validation checks remain deferred.

## 6. Test Evidence and Coverage Detail

The BC table identifies the exact existing test functions and principal
assertions used as H.3g.8e regression evidence. The tests exercise Model value
construction, retention, typed fields, Clone, Equality, and ordinary map
editing. They do not execute JSON I/O, catalog validation, reference
resolution, cycle detection, Runtime lowering, or rendering. H.3g.8e should
reuse the BC mapping and rerun appropriate regression suites after any
ownership change.

## 7. Public API Impact

The present `NodeDefinition` has three public inline payload variants. Its
`kind_name`, `name`, `description`, `name_mut`, `description_mut`, and three
consuming `From` implementations are public API. `GraphDefinition.nodes` is
`BTreeMap<NodeId, NodeDefinition>`.

| Candidate | Rust API effect | Project Format effect |
|---|---|---|
| A — current inline payloads | No payload signature change | None |
| B — Box only SequenceRenderer | Public variant payload changes to `Box<SequenceRendererDefinition>`. Direct construction and owned matches need Box construction/dereference; borrowed matches often use deref coercion, but explicit payload types and ownership patterns change. Existing `From<SequenceRendererDefinition>` can keep its signature and box internally. | None |
| C — Box all variants | All three public variant payload signatures change; direct construction and owned extraction change for every variant. `From<ConcreteDefinition>` signatures can remain and box internally. | None |
| D — Box selected larger field | Public field type and access/ownership change; possible additional allocation. No measured evidence currently supports choosing a field. | None |

Variant names, `kind_name`, Metadata API, concrete Definition structs, and
Graph Map key/value types can be preserved under the candidates, but changing
a public enum payload type is not Rust API-compatible. Rust API compatibility
is distinct from Project JSON compatibility. Repository-local usage is
reviewed; downstream users outside the repository are unknown.

H.3g.8d owns the final decision after measurement. Candidate D remains on hold
until evidence shows a useful comparison.

## 8. Existing Layout Measurements

All values below are previously recorded observations, not ABI guarantees or
measurements from H.3g.8a.

### 8.1 H.3g.6c — Candidate A baseline

| Production type | Native size/align | WASI size/align |
|---|---:|---:|
| `PrimitiveNodeDefinition` | 120/8 | 60/4 |
| `GraphInstanceDefinition` | 120/8 | 60/4 |
| `SequenceRendererDefinition` | 544/8 | 472/8 |
| `NodeDefinition` (Candidate A, inline) | 544/8 | 472/8 |

Conditions: Rust/Cargo 1.85.1; x86_64-unknown-linux-gnu and wasm32-wasip1;
Wasmtime 51.0.0; Debug test profile. These are `size_of`/`align_of` inline
values. They do not include owned Map/String/Vec payloads. This measured only
Candidate A type layout; it did not compare Graph-level Heap, Allocation, or
performance. Candidate B and C are unmeasured.

### 8.2 H.3c and H.3f.5 records

| Type | Native size/align | WASI size/align | wasm32-unknown-unknown | Record |
|---|---:|---:|---:|---|
| `ParameterType` | 24/8 | 12/4 | 12/4 | H.3c Release |
| `ParameterId`, `NodeId`, `InputPortId`, `OutputPortId` | 24/8 | 12/4 | 12/4 | H.3c Release |
| `TypedLiteral`, `LiteralValue`, `StaticBinding` | 40/8 | 40/8 | 40/8 | H.3c Release |
| `BuiltinValue` | 32/8 | 32/8 | 32/8 | H.3c Release |
| `RawLiteral` | 24/8 | 12/4 | 12/4 | H.3c Release |
| `SignalBinding` | 48/8 | 40/8 | 40/8 | H.3c Release |
| `NodeOutputRef` | 48/8 | 24/4 | 24/4 | H.3c Release |
| `ParameterConstraints` | 80/8 | 80/8 | 80/8 | H.3c Release |
| `ParameterDefinition` | 216/8 | 168/8 | 168/8 | H.3c Release |
| `Rational` | 16/8 | 16/8 | 16/8 | H.3f.5 Release |
| `FiniteF64` | 8/8 | 8/8 | 8/8 | H.3f.5 Release |
| `ControlCurve` | 48/8 | 24/4 | 24/4 | H.3f.5 Release |
| `ControlDefinition` | 48/8 | 32/8 | 32/8 | H.3f.5 Release |

H.3c and H.3f.5 were Release records for Rust/Cargo 1.85.1. Native used
x86_64-unknown-linux-gnu; WASI used wasm32-wasip1 with Wasmtime 51.0.0.
Unknown-unknown values in those records came from emitted LLVM IR layout
constants, not target execution. H.3f.5 reports boxed ControlDefinition and
TimeRange payload byte sizes separately; they are not Box-handle sizes.
H.3g.6c is a separate Debug-profile record and must not be merged as if the
profiles were equal.

`GraphDefinition`, Input/OutputPortDefinition, PrimitiveInputBinding,
VoiceDefinition, and Graph-level Map storage have no standalone measurement
record in these sources. No size is inferred for them. See
[`H3C_MODEL_LAYOUT.md`](H3C_MODEL_LAYOUT.md),
[`H3F5_MODEL_LAYOUT.md`](H3F5_MODEL_LAYOUT.md), and the H.3g.6c measurements
in [`H3G_MODEL_DESIGN.md`](H3G_MODEL_DESIGN.md).

## 9. Measurement Readiness

### 9.1 Existing harnesses

* H.3f.5: `crates/functone-project/tests/model_layout_measurements.rs` is an
  ignored manual Integration Test. It measures size/alignment and
  Construct/Clone/Equality/Drop timing, uses warm-up and five samples with
  min/median/max, reports owned-capacity estimates, and has selected Native
  external RSS measurements. It does not use a Counting Allocator. Its timing
  and workload structure is a reference for H.3g.8b; Graph workload coverage
  would require extension.
* H.2f: an ignored Unit Test in
  `crates/functone-project/src/types/raw_literal/tests.rs` measures JSON
  parsing and RawLiteral conversion. Its scope is not a Graph layout harness.
* H.3c, H.3e and H.3g.6c used temporary measurement code or test targets that
  were removed. Their documents/results remain; their harness code is not
  available for direct reuse.

The ordinary test suite leaves large manual harnesses ignored. H.3g.8a did
not run them.

### 9.2 Environment

The Nix flake pins Rust 1.85.1 and includes rustfmt/clippy and the
wasm32-unknown-unknown and wasm32-wasip1 targets; prior records use Wasmtime
51.0.0. Read-only executable version checks in Step 1 found rustc/Cargo
1.85.1 and Wasmtime 51.0.0. `rustup` was unavailable on PATH, so installed
target enumeration was not confirmed. This does not negate prior recorded
Native/WASI measurements or WASM compile checks. H.3g.8b must confirm its
actual runner and pinned environment without treating these historical values
as new results.

### 9.3 Allocation instrumentation and unsafe boundary

The workspace sets `unsafe_code = "forbid"` in `Cargo.toml`; the
`functone-project` crate also has `#![forbid(unsafe_code)]` in
`crates/functone-project/src/lib.rs`. No Counting Allocator implementation
was found. A custom `GlobalAlloc` implementation is therefore not to be
placed in Production Model code or made possible by weakening these lint
settings.

An isolated measurement-only crate is the first candidate for investigation,
with Safe Rust workload generation/statistics and any necessary unsafe
confined to the smallest allocator boundary. This is not a selected or
approved implementation. Its workspace placement, lint isolation, allocator
delegation, Native/WASI support and alternatives remain open in H.3g.8b.
There is no measurement-crate-to-Production dependency direction.

For design, H.3g.8b should specify successful `alloc`/`alloc_zeroed`,
`realloc`, `dealloc`, requested Layout bytes, success/failure counts,
reallocation deltas, live/peak accounting, overflow/underflow behavior,
atomic constraints, and recursion avoidance. Counter resets must account for
pre-existing live allocations. Clone measurements include the live source
Graph; construction and Drop need explicit lifetime boundaries. Output,
test-runner, and harness allocations can contaminate process-global counts.
Allocator instrumentation changes timing, so allocation and timing runs
should be separated. Requested-byte peak is not physical allocator peak,
RSS, or WASM linear-memory reservation.

## 10. Workload Reference

Morning Sketch was read statically from `examples/morning_sketch/project.json`.
It is one authored sample, not a usage distribution or a rendered/performance
fixture.

| Graph | Parameters | Inputs | Nodes | Outputs |
|---|---:|---:|---:|---:|
| `bass_voice` | 3 | 0 | 1 | 1 |
| `drum_voice` | 2 | 1 | 1 | 1 |
| `melody_voice` | 1 | 3 | 2 | 1 |
| `song` | 0 | 0 | 11 | 8 |
| Total | 6 | 4 | 15 | 11 |

The sample has 11 Primitive Nodes and 4 Sequence Renderers, no Graph Instances;
Primitive Parameter entries total 23, Primitive Input keys total 19, one
Multiple input has four NodeOutput values, and Voice arguments/inputs total
8/5. The JSON shows seven explicit renderer setting fields per renderer;
that is distinct from the Rust Model's ten setting fields and constructor
defaults. The sample includes a 2x4 Mix Matrix and a four-point Beat Curve
referencing a Tempo Map. Its documentation says it has not been loaded or
rendered by Functone.

The existing workload candidates remain provisional:

| Candidate | Primitive | Graph Instance | Renderer |
|---|---:|---:|---:|
| W1 | 100% | 0% | 0% |
| W2 | 10% | 90% | 0% |
| W3 | 80% | 15% | 5% |
| W4 | 20% | 30% | 50% |
| W5 | 0% | 0% | 100% |
| W6 Morning Sketch-like | about 73% | 0% | about 27% |
| W7 Multi-Graph | To be designed | To be designed | To be designed |

Sparse, Typical, Dense, Multiple-heavy and Large Payload are proposed binding
density profiles. Node counts 100, 1,000, 10,000 and 100,000 are proposed
scales. W6 and W7 are additional comparison candidates, not selected
workloads. Full Cartesian combinations, Graph counts, binding counts,
warm-up and repetition counts are undecided. Multi-Graph can compare many
small Graph maps against one larger Graph at similar total Node counts.

Candidate comparisons should be constructed independently from common
logical workload inputs rather than charging one candidate for converting
another candidate's finished graph. Candidate fixtures should match total
Nodes/Graphs, kind ratio, ID text, Metadata, every map's cardinality and
insertion order, binding forms, Multiple order/duplicates, Literal payloads,
and Voice data. Logical equivalence checks should be outside timed/allocation
intervals. Exact generation and validation methods belong to H.3g.8b.

## 11. Findings

### F-H3G8A-01 — Counting Allocator and unsafe boundary

| Field | Finding |
|---|---|
| Category | Measurement / Ownership |
| Description | A `GlobalAlloc` Counting Allocator requires an unsafe boundary. Its placement and implementation must be decided while retaining the Production unsafe prohibition. |
| Evidence | Workspace `Cargo.toml` sets `unsafe_code = "forbid"`; `crates/functone-project/src/lib.rs` has `#![forbid(unsafe_code)]`; Step 1 source search found no existing Counting Allocator. |
| Affected decisions | ML-D09, ML-D10, ML-D17, BR-D19, BR-D20, BR-D27–BR-D30 |
| Impact | Decide on an isolated measurement environment or an alternative; Native/WASI feasibility is unproven. |
| Blocking | Non-blocking for H.3g.8a. Decision required before the allocator approach is implemented in H.3g.8b. |
| Recommended action | Evaluate a measurement-only crate first, compare safe alternatives and allocator support, then agree the narrow boundary before implementation. |
| Assigned stage / status | H.3g.8b / Open |

No new Finding blocks H.3g.8a. Existing F-H3G5-01 and the Runtime
interpolation issue remain open as described in Section 12.

## 12. Review Coverage

| ID | Result | Evidence / boundary |
|---|---|---|
| BR01 | Confirmed | Project Model and DSP Runtime are separate types/crates. |
| BR02 | Confirmed | Project Typed IDs are distinct from Runtime numeric IDs. |
| BR03 | Confirmed | Binding values remain authored, unresolved data. |
| BR04 | Confirmed | Frame/Seconds/Beat remain separate until later conversion. |
| BR05 | Confirmed | Primitive refers to Catalog by OperationId without copying its Interface. |
| BR06 | Confirmed | Child public interface destinations and parent-scope references are distinct. |
| BR07 | Confirmed | Connections stay in Bindings; Runtime derives edges. |
| BR08 | Confirmed | Model retention is distinct from Project validity. |
| BR09 | Document contract confirmed | Reader/Serializer/Resolver are later implementation responsibilities. |
| BR10 | Document contract confirmed | Project Root is H.3i; Render Target is H.3h. |
| BR11 | Confirmed | Parameter fields and prior H.3c layout values reviewed. |
| BR12 | Confirmed | Input/Output ownership declarations reviewed; unrecorded sizes remain unmeasured. |
| BR13 | Confirmed | Single vs Vec Multiple and ordered value retention reviewed. |
| BR14 | Confirmed | Primitive Operation ID and two binding maps reviewed. |
| BR15 | Confirmed | GraphInstance owns GraphId value, not Graph Definition. |
| BR16 | Confirmed | Voice IDs and binding maps reviewed. |
| BR17 | Confirmed | Renderer fields and ten StaticBinding settings reviewed. |
| BR18 | Confirmed | Three inline Node variants and prior Debug sizes reviewed. |
| BR19 | Confirmed | Graph's six fields/four maps and external GraphId reviewed. |
| BR20 | Confirmed | Literal/Binding source ownership reviewed; no unrecorded sizes inferred. |
| BR21 | Partially confirmed | BC01–BC20 evidence is mapped in Section 5; Reader/Validator behaviors are Deferred. |
| BR22 | Partially confirmed | Existing function names and principal assertions are tied to BC evidence; not every legacy milestone contract is re-audited here. |
| BR23 | Document contract confirmed | S01 plus Model retention tests; Reader/Serializer deferred. |
| BR24 | Document contract confirmed | U01 type and use-site restriction preserved. |
| BR25 | Document contract confirmed | U02 fields/defaults tested; Reader/Resolver actions deferred. |
| BR26 | Document contract confirmed | U03 shape and arity classification retained; validators deferred. |
| BR27 | Confirmed | Candidate A–C Rust API changes are distinguished from JSON compatibility. |
| BR28 | Confirmed | No Project Format value or version change is proposed. |
| BR29 | Confirmed | Historical measurements and profiles/targets are separated in Section 8. |
| BR30 | Deferred for execution | BTreeMap Heap nodes and allocations have no Graph-specific measurements. |
| BR31 | Confirmed | H.2f and H.3f.5 harnesses and removed temporary harnesses inspected. |
| BR32 | Partially confirmed | Flake and historical targets/tool versions checked; installed-target enumeration unavailable. |
| BR33 | Finding / deferred execution | Counting Allocator source absent; feasibility only, no compile or run. F-H3G8A-01. |
| BR34 | Confirmed | Workspace and crate forbid unsafe; no lint change is made. |
| BR35 | Confirmed | Candidate A–C payload/API changes documented; external consumers unknown. |
| BR36 | Partially confirmed | W6/W7 and Finding handed off; no evidence-based Candidate D chosen. |

These are review results, not claims that deferred execution, validation,
measurement, or rendering has been completed.

## 13. H.3g.8b Handoff

H.3g.8b must decide and document before implementation:

1. Measurement-only crate location and whether it is a workspace member or
   independent Cargo project.
2. Counting Allocator adoption, narrow unsafe boundary, lint isolation, and
   Native/WASI compile and execution evidence; or a safe alternative.
3. Allocation event and byte-count rules, baseline/live/peak/residual scopes,
   Clone source lifetime, failure/realloc behavior, and counter overflow.
4. Separation of allocation-counting from elapsed-time measurement.
5. Candidate type representation for A–C and whether evidence merits
   Candidate D.
6. Workload Generator and selected subset of W1–W7, binding densities,
   Node/Graph counts, warm-up, repetitions, and statistical reporting.
7. Release profile and Native/WASI runner details; whether WASM Linear Memory
   adds useful evidence.
8. Reproducible raw-data format and a method to verify equal logical payloads
   outside the measurement intervals.
9. Harness behavior checks and keeping expensive measurements out of normal
   tests.

No harness, measurement crate, workload generator, candidate type, or
measurement was added in H.3g.8a.

## 14. Step 2 verification

The documentation-only change was checked with the repository's Nix
development environment. `cargo fmt --all -- --check`, package tests,
workspace tests, strict workspace Clippy, WASI package tests, the
wasm32-unknown-unknown package check, normal dependency-tree inspection, and
`git diff --check` passed. The package test outputs were: Native Unit 264
passed/3 ignored, Integration 43 passed/1 ignored (the existing manual
measurement test), normal Rustdoc 28 passed, and compile-fail Rustdoc 25
passed. WASI reported 264 Unit passed/3 ignored and 43 Integration passed/1
ignored for the same manual harness. Workspace tests and Clippy exited
successfully. The ignored measurement harness was not executed.

The H.3g.7 and H.3g.8a reports gave different Integration pass counts. The
current test listing resolves the discrepancy: there are 44 registered
Integration tests, of which 43 pass and one ignored H.3f.5 manual measurement
test is not run. The H.3g.8a completion report counted the registered total as
passed. No Integration test was added by its Markdown-only change. The same
43 passed/1 ignored split applies to Native and WASI.

## 15. Completion

H.3g.8a Step 1 investigation and Step 2 documentation are complete. The
review records the Project/Runtime/Catalog boundaries, Ownership Inventory,
BC01–BC20 evidence, BR01–BR36 results, historic measurement conditions,
public API consequences, workload references, and F-H3G8A-01. No blocking
Finding remains for this review stage.

H.3g.8b–8e remain unstarted. H.3g.8, H.3g.9, H.3g as a whole, H.3h, H.3i,
H.3, and M5.1 remain incomplete. The next stage is H.3g.8b, Measurement Design
and Harness.

### Status update after H.3g.8b.1

H.3g.8b.1 subsequently established the measurement-only Workspace package
and local unsafe lint boundary. This resolves the package-placement and
architecture question recorded above. The original review findings and
evidence above describe the state at H.3g.8a; current measurement status is
tracked in `H3G_MODEL_LAYOUT.md`.

### Status update after H.3g.8b.2 Step 2

The System-backed adapter is now implemented in a narrowly allowed module
under the memory-measurement binary, with Production and Workspace unsafe
prohibitions unchanged. Native/WASI Debug and Release basic smoke runs and an
empty interval health check pass. Detailed fixed-Layout and container-based
allocation verification remains assigned to Step 3; F-H3G8A-01 remains Open.
The current evidence and limits are tracked in `H3G_MODEL_LAYOUT.md`.
