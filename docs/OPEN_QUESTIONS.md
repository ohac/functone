# Open questions (do not resolve silently)

## Active roadmap status

E0 approved the Early CLI priority; E1's narrow Project v1 Sine render, E2's
connected Sine/Gain/Mix Graph render, E3a's fixed-tempo Sine Sequence render,
E3b polyphony/envelopes, E3c multi-Node Voice Graph rendering, E3d Sequence
Composition, DSP Suite D1–D2, D3 preset integration, E4a Help/Info/Validate/
preflight, E4b configurable Resource Profiles, E4c init/preset preview/WAV
stats, MP1–MP4 Music Production, and MP5 Rendering Efficiency/Range Preview
are complete. AI0, AI1a Operation/Preset Discovery, and AI1b Project Format
Discovery are complete. AI1c Authoring Integration and AI2a–AI2c are complete.
AI3a Project Structure Inspection, AI3b Musical Timeline Inspection, AI3c
Semantic Project Editing, and AI3d Editing Integration are complete. AI4a
Time-domain WAV Analysis, AI4b.1–AI4b.3 analysis, AI4c.1 DAG Node Output
Render, AI4c.2 multi-output Node Tap rendering, AI4c.3 Stem Manifest Analysis,
and AI4d Analysis-driven Editing are complete. AI5a Performance Baseline &
Profiling, AI5b.1 Phase Profiling & Reuse Survey, AI5b.2 Uncached Input Hash
Elimination, AI5b.3 GM Source Runtime Reuse, and AI5c Scaling & Cache Decision
are complete. AI5d Persistent Render Cache is Deferred / not implemented;
AI5e Bounded WAV Range Decode and AI5f Iterative Workflow Verification are
complete; AI5 is complete for the bounded Early CLI scope. AI5d Persistent
Render Cache remains Deferred / not implemented. AI6a.1 Trial Preparation is
complete. AI6a.2 independent trials and AI6a.3a–AI6a.3c review are complete;
AI6a is complete as a bounded baseline-evaluation phase. AI6b.1 Authoring
Guidance and AI6b.2a–AI6b.2c are complete. AI6b.2c verified the behavior with
derived real-song Projects, range crops, Resource boundaries, cache profiling,
and runnable Examples. AI6b.3a Resource Accounting & Buffer Lifetime Audit,
AI6b.3b Scaling & Memory Benchmark, and AI6b.3c Resource Architecture Decision
are complete; AI6b.3 is complete. AI6b.4a Runtime DAG last-consumer output
release, AI6b.4b borrowed Graph Mix inputs, and AI6b.4c finite Native profile
are adopted; AI6b.4 and AI6b.5 are complete. AI6b.6 has now completed a
development-team workflow check: a fresh Song Directory was built from the
public Envelope Examples, matched GM Node Taps were analyzed under the same
PCM/window/domain conditions, a part Gain was edited and re-rendered, and a
second render reproduced the edited WAV hash. A T03-derived ~195-second
Project was rejected under `large` at the intermediate channel-frame limit
and accepted/rendered under `native_authoring`; the multi-root Stem request
still hits its separate selected-root limit. No listening or independent
acceptance claim is made. AI6b is complete. AI6c.1 then verified pinned public
GitHub Flake and Cargo Git installations on NixOS x86_64: discovery, embedded
Example retrieval, limits, validation, render and analysis succeeded, and the
same fixture produced identical WAV bytes. It exposed and corrected invalid
Cargo `--package` syntax in the README and Quickstart. AI6c.2 added public
canonical audio/Stem CI checks and tested a Linux x86_64 artifact on Ubuntu
22.04 and NixOS 27.05. AI6c.3 published Release v0.1.0 and verified its
archive. AI6d.1 added and exercised a portable generator handoff example;
AI6d.2 verified a revised copy and deferred a supported Python Helper and a
generic handoff Manifest schema pending stronger need. AI6d.3 verified
generator-included and Project-only revision handoffs and completed AI6d.
AI6e completed two fresh-session acceptance trials and operator reproduction;
both were bounded I2 sessions on the same NixOS x86_64 host, and no human
listening was performed. E02's requested chord part was absent from the input
Project, so task fit was partial. AI6f completed the final review and recorded
two prioritized next-work candidates. AI6a–AI6f and AI6 are complete for the
selected Early CLI scope; AI5d, M5.1, H.3 and H.3g.8b.2 Step 3 retain their
separate Deferred/Incomplete states. See
[`AI6E_COMPLETION.md`](AI6E_COMPLETION.md) and
[`AI6F_COMPLETION.md`](AI6F_COMPLETION.md).
See [`AI6B6_COMPLETION.md`](AI6B6_COMPLETION.md),
[`AI6C1_COMPLETION.md`](AI6C1_COMPLETION.md),
[`AI6C2_COMPLETION.md`](AI6C2_COMPLETION.md),
[`AI6C3_COMPLETION.md`](AI6C3_COMPLETION.md),
[`AI6D1_COMPLETION.md`](AI6D1_COMPLETION.md), and
[`AI6D2_COMPLETION.md`](AI6D2_COMPLETION.md), and
[`AI6D3_COMPLETION.md`](AI6D3_COMPLETION.md).
AI6b.2b implements the narrow explicit-envelope path
for GM Percussion whose source frame binding follows Gate. Regression
coverage exercises all 47 GM Percussion presets. The 47-preset source survey
found that longer requested source extents do not preserve prefixes for every
preset, so universal prefix invariance is not promised. Note-level Release
Override remains conditional and deferred from the percussion extent fix.
See [`AI4D_COMPLETION.md`](AI4D_COMPLETION.md).
AI6b.3a found that `intermediate_channel_frames` is a cumulative logical
channel-frame budget (graph outputs plus decoded Sample and placement work in
the composition path), not a peak-live-memory estimate. Before AI6b.4a, the
Runtime DAG retained all reachable node outputs until a root evaluation
returned. AI6b.4a now drops only the evaluator's local output-bundle owner
after the last successful reachable Input edge. Requested roots and Cache-held
Arc owners retain their existing lifetimes; multi-output Cache retention can
therefore limit the memory benefit. Before AI6b.4b, Graph Mix deep-cloned input
`PositionedAudio` payloads and zero-tail Audio Pad also deep-cloned. AI6b.4b now
borrows Graph Mix inputs through the existing positioned-buffer mixer. Its
Release comparison showed byte-identical T03, 192-second Jazz and four-branch
Mix output with repeatable Peak RSS decreases; the multi-root Cache path had a
much smaller change. This does not alter the Resource plan or Cache contract.
The measured implementation is in [`AI6B4B_COMPLETION.md`](AI6B4B_COMPLETION.md).
AI6b.3b measured matched branches and multi-root output:
the branch cases had higher Peak RSS than serial graphs with the same planned
intermediate frames, while T03 multi-root increased wall time and output bytes
without a measurable Peak RSS increase on that host. These observations do
not identify allocation sites or establish peak-live payload. The detailed
Release samples and limits are in [`AI6B3B_COMPLETION.md`](AI6B3B_COMPLETION.md)
and `benchmarks/ai6b3b/`. AI6b.3c preferred an additive, explicitly selected
finite Native-oriented authoring Profile over raising `large`. AI6b.4c adopted
`native_authoring`: Native-only, explicitly selected, and finite at 512,000,000
`intermediate_channel_frames`, with all other `large` limits unchanged. The
profile admitted complete plans and renders for the T03-derived ~195-second
actual output and the 320-second repetitive Jazz fixture. The T03 repeat5 case
still hits the unchanged cumulative Voice Graph frame limit, and long
multi-root Stems retain the existing selected-root channel-frame cap. These
are structure-specific observations, not duration guarantees or minimum-RAM
claims. Do not add a simultaneous-live-audio limit until DSP scratch, Cache
and output overlap are modeled and checked against RSS. Freeze/disk
intermediates remain deferred. AI6b.4a's measured adoption is
in [`AI6B4A_COMPLETION.md`](AI6B4A_COMPLETION.md). The architecture decision and
Profile calibration are in
[`AI6B3C_RESOURCE_ARCHITECTURE_DECISION.md`](AI6B3C_RESOURCE_ARCHITECTURE_DECISION.md);
calibration details are in
[`AI6B4C_NATIVE_AUTHORING_PROFILE.md`](AI6B4C_NATIVE_AUTHORING_PROFILE.md) and
`../benchmarks/ai6b4c/`. The remaining AI6b.4 stages are in
the accounting and lifetime audit is in
[`AI6B3A_RESOURCE_MEMORY_AUDIT.md`](AI6B3A_RESOURCE_MEMORY_AUDIT.md).
Completion of
H.3g/H.3/M5.1 is not a gate. The older
H/M5 questions below are retained as deferred design and implementation work,
not as prerequisites. E1 is recorded in [`EARLY_CLI.md`](EARLY_CLI.md).
H.3g.8b.2 Step 3 Allocation Verification remains unstarted, and F-H3G8A-01
remains Open. H.3g, H.3 and M5.1 remain incomplete.

AI4c.3 intentionally rejects internal Q4.28 Loudness and True Peak until the
meter contract is validated for values outside the PCM amplitude range. The
existing decoded PCM measurement path remains supported. AI4b.3's formal EBU
Test Set conformance work is still open and is not an AI4d blocker.

## AI6a integrated authoring-trial review

The initial baseline sample comprises three original projects and two
revisions, all authored on NixOS with Python generators. T01/T02/T03 were
reproduced from their submitted JSON using the same `functone 0.1.0` Release
binary and all five submitted Project renders matched byte-for-byte. Each
trial's generated JSON also matched its submitted JSON. This establishes
same-binary, same-environment reproducibility for these artifacts; it does
not establish cross-platform bit identity. The sample is small and single
platform, and does not support model rankings or statistical generalization.
Session independence is operator-reported at I2 for T01/T02 and I3 for T03;
T03 lacks a session trace, so its independence evidence is less complete.

Human listening feedback is recorded separately from technical analysis.
T01 feedback identified clicks, an offbeat timbre, and a flat lead; T02
feedback favored its arrangement while noting preset-timbre limitations; T03
feedback described a possible rain-like interpretation of a record-like
texture. No numeric music-quality scores were inferred. Technical probes
reproduced a hard Gate edge in T01's envelope-free electric-piano path and
showed that the existing paired Voice Envelope smooths that edge in controlled
single-voice variants. T02's envelope-removal comparison showed the same
direction. T03's measured electric-piano Gate steps were smaller and no
controlled cause for the subjective texture was established. At the time of
the AI6a baseline, paired GM Percussion Release was rejected by the Voice
extent check; AI6b.2b later enabled the narrow Gate-following explicit-envelope
case and AI6b.2c verified it on derived trial Projects. Envelope-free
discontinuities are not automatically removed, and sample-step measurements
alone do not establish a listening outcome.

All five submitted Projects validate and render under the existing `large`
profile; the Standard profile rejects them at different early Resource checks.
T02's four extra ending renderers increase planned intermediate channel work
without adding Notes. T03 uses 88.7% of the `large` intermediate-channel-frame
budget despite having 388 Notes. These are planned work units, not measured
heap or Peak RSS. AI6b should first improve author guidance and investigate
Envelope/Resource behavior; profile changes require separate scaling evidence.

The detailed trial matrix, artifact hashes, Resource comparison, Envelope
measurements and private Finding Registry are kept in the external Trial Kit
and are not public authoring instructions. See
[`AI6A_COMPLETION.md`](AI6A_COMPLETION.md) for the bounded completion record.

AI0 baseline findings and AI1a follow-up:
- `operations list --json` exposes 19 Early CLI operations. `operations info
  --json` now adds a versioned typed descriptor for each accepted operation.
  The descriptor resides in the CLI crate because no unified Operation
  Registry exists. Parser/lowering acceptance remains explicit code; tests
  preflight every descriptor example and therefore check concrete examples,
  not every possible field constraint. AI1b adds capabilities, an offline
  Draft 2020-12 schema for the Early CLI subset, and embedded complete examples;
  AI1c's integrated authoring trial is complete and recorded below.
- `schema project|graph|sequence` is intentionally an authoring aid rather than
  a complete M5.1 Schema. Schema structure does not resolve IDs, validate
  topology/contextual bindings/assets, or establish Preflight/Render success.
  The three Early CLI read paths accept different subsets, so `validate` remains
  the final authority. AI1c's integrated trial is recorded below; its current
  boundary remains a deliberate limitation rather than an unresolved AI1c
  blocker.
- `examples list --json` exposes eight embedded, self-contained Projects.
  Example metadata lists the Operations used and the profile expectation; all
  examples are validated/rendered in AI1b tests. Sample/Asset example discovery
  remains open if a distributable self-contained asset is later needed.
- `presets list --json` returns all 198 entries at once (128 GM, 47 percussion,
  13 source, 10 effect), and now supports kind/search filters. `presets info
  ID --json` adds operation linkage, contexts, channel notes, override limits,
  and a Project node fragment. The base list record shape and catalog ordering
  remain stable.
- Preflight JSON and WAV-statistics JSON are useful. AI2a provides stable H.1
  codes, source locations and Details for common parser/Reader failures;
  string-based Lowering and Preflight failures remain generic and fail-fast.
  AI2b adds Resource headroom and render-summary JSON. Resource accounting is
  estimated work, not observed memory, and fail-fast errors may expose only
  the resource that stopped Preflight. AI2c exercised 12 local repair cases;
  see [`examples/ai2_trials`](../examples/ai2_trials/README.md). Typed parser,
  ID and resource failures were directly actionable. Several semantic
  Reader/Lowering errors remain generic with null Pointer/empty Details, but
  their messages and targeted Discovery were sufficient in the trial. This
  was a same-agent integration exercise, not an independent or blind test.
  AI2 is complete for the current Early CLI workflow; full error aggregation
  and typed coverage remain open rather than implied by this completion.
- AI3a adds read-only Project/Graph/Node/Sequence Definition inspection and
  direct-reference lookup without running Preflight. AI3b adds bounded Note
  occurrence and range inspection using the existing render expansion and
  Tempo Map conversion. Timeline remains limited to the Early CLI composition
  subset: Sample Placement occurrences, rendered effect tails, and exact
  renderer output extents are not reported. AI3c adds limited semantic
  Definition edits and explicit Sequence clone/Instance detach. Occurrence
  selection, Repeat splitting, and nested shared-parent detachment remain
  unsupported. AI3d exercised natural-language edit requests through the
  inspect/reference/timeline/dry-run/save/render loop. It confirmed that
  supported Definition edits, hashing, file protection and validation compose
  correctly, while Repeat occurrence editing remains an explicit rejection.
  Inspection does not establish renderability. The AI3c and AI3d trial records
  are in [`examples/ai3_trials`](../examples/ai3_trials/README.md). AI3 is
  complete for the current Early CLI subset; Repeat splitting and nested
  shared-parent detachment remain future candidates, not AI4 gates.
- At AI1c trial time, stats were whole-file only; region analysis and Stem
  workflows were delivered later in AI4a–AI4c and integration-tested in AI4d.
- Preview Range is useful and faster in the small trial, but resets composition
  Effect history at the range boundary; the trial's single run was 0.52 s for
  a 4 s excerpt and 3.83 s for a 32.54 s full render, including launcher
  overhead. Voice caching, persistent cache and broader range efficiency are
  AI5; these timings are not a performance comparison.
- A broader AI adapter and project-delivery lifecycle remain AI6 work. AI4c
  already provides bounded Render and Analysis Manifests for Node Tap workflows;
  this does not supply a general project/artifact lifecycle or adapter.
- AI4d confirms a manual analysis-to-edit loop, but has no dedicated comparison
  CLI. The completion record documents reproducible command-level comparisons;
  this remains an efficiency opportunity rather than a blocker.
- AI5a measured Release command-level timing; AI5b.1 added opt-in phase
  attribution. AI5b.2 verified and removed Render-Key-only `op_key` and input
  Signal Hash work from uncached graph evaluation. Frequency of Blue's
  single-root profile went from 861 input-hash scopes / 404 signals / 76.19 ms
  to no hash scope; the shared five-Stem path retained 12 scopes / 7 signals
  required by its Runtime Cache and preserved 7 hits / 5 misses / 5 renders.
  WAV and Stem hashes remained unchanged. AI5b.3 added bounded render-local GM
  Source reuse. AI5c measured Project and WAV scaling: a late 4-second Range
  reduced one-minute composite analysis time but not whole-file Peak RSS; a
  three-minute stereo PCM16 file exceeded the decoded-frame cap even for a
  Range request. A narrow WAV Range-read study is recommended. Persistent
  caching remains conditional on measured repeated cross-process demand; the
  process-local RenderKey is not a durable artifact contract. See
  [`AI5A_COMPLETION.md`](AI5A_COMPLETION.md),
  [`AI5B1_COMPLETION.md`](AI5B1_COMPLETION.md), and
  [`AI5B2_COMPLETION.md`](AI5B2_COMPLETION.md),
  [`AI5B3_COMPLETION.md`](AI5B3_COMPLETION.md), and
  [`AI5C_COMPLETION.md`](AI5C_COMPLETION.md).

AI1c Discovery-driven authoring trial:
- `examples/ai1c_trials/frequency_of_blue.json` is a new 16-bar jazz-funk
  composition. The CLI supplied useful Examples and filtered Preset discovery;
  retrieving every descriptor or the full Project Schema up front was
  unnecessary. The complete Project Schema was 56,865 bytes and the Graph
  Schema 51,608 bytes in the tested CLI build.
- `validate --json` exposed invalid logical IDs and standard-profile resource
  overruns clearly enough for manual correction. One four-renderer draft
  exceeded intermediate-channel-frame limits; combining the Sine lead within
  the piano Voice Graph brought the final three-renderer project under
  standard. Its Voice Graph node-frame and intermediate channel-frame usage
  are close to the current standard limits; AI2 improved Resource headroom
  reporting and AI3 should make localized shared-Sequence edits safer.
- Independent Draft 2020-12 validation passed for all 19 Operation and 198
  Preset example nodes when embedded in complete Project shapes, as well as
  the new Project and public complete Projects. Existing Preflight tests
  independently cover semantic acceptance of the 217 fragments. This does
  not establish semantic correctness from Schema conformance alone.
- The trial used the current agent with limited sources, not an independent
  AI session, and did not include audio playback. Recorded one-run timings are
  not performance evidence. Region analysis and Stem artifacts were later
  delivered in AI4; in-process and Cache work continues in AI5b onward, and
  broader delivery/integration remains AI6 work.

Early CLI choices to revisit only when feature use requires them:
- The bounded `EarlyGraphProject` projection versus a complete Project Root
  and general Reader API.
- Whether the bounded E4b profiles and per-resource override ceilings should
  be revised after longer compositions are used in practice. E4b keeps fixed
  parser/structure limits separate and reports work units rather than bytes.
- Which additional Graph operations and bindings users need after MP4b.
- Which Sequence composition workflows should guide E3d, including whether
  users need multiple Sequences, parts, or shared Voice Graphs first.
- Whether Project v1 or the Operation Catalog should add a bounded expression
  for Note-frequency ratios, enabling transposing harmonic series without a
  CLI-only expression language.
- Whether the temporary paired `envelope_attack_frames` and
  `envelope_release_frames` Voice arguments should remain as compatibility
  support after a Project-level Voice Graph Control/Envelope path is defined.
- Whether a Project-independent resource settings file would help repeated
  workflows. E4b currently uses CLI profiles and overrides only; it does not
  read ambient or per-user configuration.
- How and when paused H.3g.8 measurement work provides value; it does not gate
  native Project Graph rendering or the first Sequence CLI.

Before/within M1 implementation:
- For a future WAV import CLI, behavior when an externally requested sample rate differs from the WAV rate. Core decode retains the file rate and does not resample.
- Browser-based WASM execution and browser compatibility testing.

Resolved by the approved M1 specification: Q4.28 scale, PCM endpoints,
ties-to-even rounding, saturation, planar buffer invariants, frame coordinate
types and half-open ranges, PCM16/24 conversion, and sine input validation.

Deferred H/M5 design and implementation questions (not Early CLI gates):
- H.3f–H.3i Project Data Model domains and remaining Rust type
  boundaries. H.3a establishes the model contracts and typed IDs; H.3b
  implements the fixed version constant and root metadata/settings/defaults;
  H.3c.1 implements the shared Parameter/Builtin Type vocabulary, H.3c.2a
  implements Time Position/simple Builtin values, H.3c.2b implements the
  Control Definition value model, and H.3c.2c implements TypedLiteral and
  BuiltinValue with structural type matching. H.3c.2d implements the
  Typed/Raw LiteralValue union and records non-destructive resolution and
  saveability contracts; H.3c.3 implements Project Port/Analysis Types
  independently of Runtime types with exact equality. H.3c.4a implements
  `NodeOutputRef` and records reference-scope rules; H.3c.4b implements
  StaticBinding/NoteField, and H.3c.4c implements SignalBinding and records
  the binding integration contract. Reference/value resolution and context
  validation remain later work. Exact Reader fields,
  diagnostics and serialization remain later work. The Draft
  2020-12 Schema design is specified; generation, publication, and consistency
  checks against the Rust Data Model/Catalog remain implementation work.
- H.3c.5a implements numeric Graph Parameter `min`/`max` constraints and
  same-variant numeric comparison APIs. H.3c.5b implements the Graph
  `ParameterDefinition` support type. H.3c.5c completes their cross-model
  review and documentation; H.3c is complete. H.3d.1 implements Project-owned
  `Pitch` and `Ratio` value enums; H.3d.2 implements exact cross-variant Ratio
  comparison. H.3d.3 implements the Project Tuning Definition and scale-form
  types while preserving the current JSON representation and deferring
  semantic validation and Runtime conversion. H.3d.4 implements the
  Project Tempo Map definition and ordered-change types without validation
  or time conversion. H.3d.5 completed the time/duration representation
  review without changing Model types; H.3d.6 completes the Musical
  Foundations integration review. H.3e and H.3f are complete as
  Project-owned value-model milestones; H.3g–H.3i Project Model work remains.
  H.3g.1–H.3g.7 are complete; see `H3G_MODEL_DESIGN.md`.
  H.3g.8a, 8b.1 and 8b.2 Steps 1–2 are complete; H.3g.8b.2 Step 3,
  8b.3–8b.6, 8c–8e and H.3g.9 remain
  unstarted and paused under the E-series priority. The design record
  resolves the Graph Output `source`
  omission rule, confirms Parameter Definition reuse and the resolved Graph
  Input Default type, and records the Primitive Input Single/Multiple shape
  classification. Renderer field omission/default U02 was resolved in
  H.3g.6b; H.3g.6c integrated the Node enum and completed H.3g.6.
  H.3g.7 implemented the Graph aggregate without the Project-wide root map;
  H.3g.8b.2 Step 2 implements the adapter; Step 3 verifies real
  allocations; 8b.3–8b.6 own candidate models, workload
  generation, measurement protocol and harness verification; 8c–8e own
  comparative measurement, layout decision and agreed Production change;
  H.3g.9 owns the integrated fixture. `H3G_BOUNDARY_REVIEW.md` records the
  H.3g.8a review and `H3G_MODEL_LAYOUT.md` records measurement architecture.
  F-H3G8A-01 remains open: package placement, lint boundary, Safe Rust
  accounting, and the System-backed Counting Allocator adapter are
  implemented;
  detailed Native/WASI allocation accounting remains unverified. Step 3 must
  verify actual allocation events on Native/WASI. Also decide candidate types,
  workload
  subset/densities/scales, baseline/live/peak/residual accounting,
  repetitions/statistics, data format, and whether W6/W7 add useful coverage.
  Candidate D remains on hold until measurements justify it.
  These bounded details stay with their owning stage rather than becoming a
  Project-wide question.
  H.3g.5/H.3g.6a review notes that the diagnostic classification for a Graph
  Instance or Voice Argument/Input key absent from its referenced Graph
  interface is not explicit; settle that in Reader/validation design without
  conflating it with unknown Operation Catalog names or unresolved Binding
  references.
  H.3f's scope and deferred work are summarized in `H3F_COMPLETION.md`.
  Structural and semantic validation remain H.5–H.7.
- H.3f.1 settles the portable AssetPath syntax and deterministic structural
  error precedence. Host Resolver design remains open: secure Project-root
  confinement across symlinks and check/use races, Windows-specific component
  handling, acquisition/cache lifecycle, and ensuring the bytes checked by a
  File Hash are the bytes decoded. Resolver work remains M5.2+.
- H.3f.2 settles File Hash text syntax and Model representation: exact lowercase
  `sha256:` prefix, 64 hexadecimal bytes accepted in either case, canonical
  lowercase output, and a fixed 32-byte Project value. Computing and comparing
  the digest against resolved file bytes remains Resolver work; the text
  grammar and Model representation are no longer open questions.
- H.3f.3 settles the current Asset Model shape: an `Audio` definition with
  authored metadata, checked AssetPath, declared `wav` format, and optional
  expected FileHash. Asset IDs remain external map keys. Format/content
  checking, file access, Asset Map resolution, and runtime lowering remain
  future responsibilities.
- H.3f.4 review found that Runtime `Envelope::value_at` can overflow the
  intermediate difference for finite extreme Linear endpoints (for example
  `-f64::MAX` to `f64::MAX`) and does not check the computed result. Decide in
  a separate Runtime task whether the implementation should use an
  overflow-safe interpolation formula, reject a non-finite result, or define
  another explicit policy. This review did not alter Runtime behavior or
  narrow the Project `FiniteF64` range.
- Multi-output Runtime session API for a Target, including same-session
  Impure output sharing and failure propagation.
- Safe artifact path resolution/publication, overwrite policy plumbing,
  temporary files and recovery; multiple-output publication is not atomic.
- RIFF LIST/INFO metadata chunk encoding and UTF-8 interoperability; current
  WAV writer emits PCM16/24 data only.
- Exact `control_json`/`analysis_json` artifact payload schemas and the
  per-AnalysisData field encodings/order, including schema/version evolution.
- Whether an empty-data PCM RIFF WAV is portable across downstream readers;
  the current encoder emits a zero-frame minimal WAV.
- Resolved Range extraction, clipping counts/diagnostics, Render Report
  schema and CLI/WASM/native API surfaces.
- Implementation of strict Format Version parsing/model selection and explicit
  Migration; do not add a Migration Framework while v1 is the only version.
  Generated Schema production, deterministic regeneration and CI consistency
  checks also remain implementation work.
- H.2 is complete as the JSON/base-type foundation. The finalized initial
  Parser and RawLiteral processing limits, transaction semantics and shared
  Diagnostic mapping are recorded in `docs/DECISIONS.md` and
  `docs/PROJECT_FORMAT.md`. Project Reader fields/locations and complete
  Project-level Validation Report generation remain H.5 work. H.2 completion
  does not complete M5.1 or freeze Project Format v1.
- M5.2 manifest/resolved-project model and physical multi-file loading.
- Remaining component-specific JSON field order and numeric type selection
  outside the initial Primitive Operation Catalog. Root and Graph/Parameter
  ordering and base numeric encodings are specified.
- Canonical f64 writer formatting choices and whether a profile based on RFC
  8785 is useful; finite f64 parsing now uses Rust's standard correctly rounded
  binary64 conversion, but exact canonical output spelling remains H.6 work.
- Implement the specified integer-token and strict Version handling, using
  the G.3 structured Diagnostic contract for missing, malformed or unsupported
  versions and unknown structures. H.2a.1 compared external Parsers; H.2a.2
  selected the standard-library implementation because the candidates did not
  jointly meet the required resource-limit contract. The evidence is recorded
  in `experiments/json-parser-poc/RESULTS.md`.
- Project directory and multi-file references, physical Project-root
  resolution and secure Asset loading, namespaces, and Git LFS integration.
- Project/Presentation/Workspace boundaries and persistence arrangement.
- Whether canonical JSON bytes are needed for signatures/export. Render Keys
  remain semantic and independent of serialized bytes regardless.
- Exact exponent spelling and numeric writer options for canonical f64 text
  and accepted noncanonical JSON-number spellings. i64/u64 string lexical
  patterns are specified. H.2c uses Rust's standard token-to-binary64 parser;
  its bit-level results are covered by Native/WASI comparison tests, while
  canonical f64 output remains H.6 work.
- Remaining component-specific integer widths and fields using Rational,
  f64, or raw Sample; root and Parameter-level omission/default rules are
  specified, while other component rules remain open.
- H.2b's typed JSON number conversions and common LogicalId are implemented.
  H.2c's finite f64 type and conversion are implemented. Its deterministic
  10,000-case round-trip transcript is checked identically in Native and WASI.
  H.2d's shared Rational type and Project parser are implemented. H.2e adds
  the owned post-order RawLiteral representation and preservation rules; H.6
  still owns the writer. Parser errors have a private
  structured conversion to Parse-stage Diagnostics; Project-specific
  unknown-field/variant validation remains H.5.
- Shared canonicalization API boundaries between Rust Native and WASM and
  JavaScript bridge representations preserving i64/u64, signed zero and f64
  bits; no specific WASM API is chosen.
- Asset File Hash semantics (optional raw-file SHA-256) are specified in
  PROJECT_FORMAT.md; M5.3 still owns explicit Asset hash-management workflows
  and Git LFS integration.
- Rust implementation of the initial twenty-operation Catalog, shared
  Project/Runtime validation and lowering, and generated external catalogs or
  JSON Schema; the design contract is in OPERATION_CATALOG.md.
- Exact reject-before-saturating Q4.28 Project conversion boundary and how to
  reuse Runtime validation without duplicating constraints.
- Runtime/resource constraints that are only detectable after sample rate,
  input signal content or channel count is known.
- The component fields using each semantic/reference Parameter Type; H.3c.1
  has implemented the initial type vocabulary, while domain integration remains
  assigned to later H.3 stages.
- Compatibility classification of specific future Enum/catalog additions
  under exact Enum type identity; the general set-based identity rule is
  documented in PROJECT_FORMAT.md and OPERATION_CATALOG.md.
- Remaining noncanonical f64 spellings and precise enum/aggregate
  normalization rules; integer and Rational lexical acceptance is specified.
- Parameter constraints for non-ordered values; only inclusive min/max on
  ordered numeric types are currently specified.
- Complete Source Span propagation from the chosen parser into all diagnostics;
  H.1 has the checked span/location primitives, while parser token-to-span
  integration belongs to H.2/H.5.
- H.5/H.6 details for Raw-eligible Reader fields, shared typed decoding,
  saveability diagnostics and validation of Typed values after their expected
  type is lost. The H.3c.2d preservation contract is settled: unresolved Raw
  uses RawLiteral preservation, resolved-compatible Raw uses typed canonical
  output without mutating the Model, and resolved-incompatible Raw is retained
  but not normally saveable. H.5/H.6 should make the round-trip preconditions
  explicit: Model decode/encode equality depends on unchanged expected-type
  resolution context, while canonical output must remain idempotent for
  saveable Models.
- Concrete typed ID wrappers, JSON representation, duplicate-key parser
  behavior and the canonical-field-order integration for diagnostic sorting.
- Cycle/error diagnostic production across definition references and
  expanded signal connections; Project-specific aggregation and failure
  reporting.
- External Validation Report JSON schema, Diagnostic Policy configuration,
  CLI presentation and exit-status contract; the conceptual Diagnostic and
  suppression policy is specified in PROJECT_FORMAT.md.
- How project graph interfaces and per-note sequence instances will
  integrate with voice planning, resolved pitch, and release-tail rendering.
- Runtime limits for hierarchy depth, expanded event count, memory, and
  computation, including preflight estimates and diagnostic behavior.
- Runtime limits for large Tuning division/ratio counts and allocations; no
  Project-level arbitrary cap is selected.
- API for exposing the unrounded Rational time/frame position needed to
  combine fractional Placement with Performance Tempo and round the final
  absolute frame once, including any wider intermediate than current
  Rational. Existing `TempoMap::frame_at()` semantics remain unchanged.
- Adapting `NoteSequence::plan()` so Tuning is optional for empty or
  Hertz-only sequences, and ensuring renderers handle notes that round to
  zero-frame Duration or Gate without silent correction.
- Exact Project/runtime resource limits and preflight estimates for expanded
  per-note Voice instances, Runtime Nodes, output frames/channels and silence
  ranges.
- Future continuous tempo curves and Meter Map schema/interaction.
- A Project-layer orchestration/runtime API for Sequence Renderer expansion:
  combining fractional Placement and Performance Tempo before one final
  frame rounding, optional Tuning for empty or Hertz-only sequences, preserving
  logical output extents, and representing note-local fields in Runtime
  bindings.
- Whether profiling later justifies an allocation-free lazy ControlSignal
  variant for `note_gate`; the specified three-point Step Curve expresses its
  exact value over the full signed FramePosition domain with O(1) storage.
- How per-note Voice Graph expansion is composed with the existing flat
  Runtime DAG, including positioned Audio placement and logical silence
  ranges; existing `mix()` only derives range from nonempty positioned inputs.
- How nested Sequence Renderer nodes are detected throughout a Voice
  dependency closure, and how expanded provenance maps to Runtime IDs.
- How output extent is represented for empty Sequences and zero-frame Audio
  at a nonzero Placement; current `NoteSequence::render_with()` and all-empty
  `mix()` return an empty result at frame zero.
- Sequence-aware instrument contracts for stateful cross-note behavior,
  including cache keys/granularity, checkpoints, and state persistence.
- Cross-process Pure compatibility fingerprints and persistent cache policy.
- A project-wide tolerance policy for future approximate metrics beyond the
  module-specific Pure comparison rules already documented for M3/M4.4/M4.5.
- External process/WASM plugin protocols and security boundaries.
- License copyright holder and year; trademark review; final tagline. GitHub
  and crates.io name availability for functone have been checked.

Resolved for M4.1: Control value forms and range behavior, curve validation
and interpolation, scalar control port meanings, oscillator phase units and
frequency-change behavior, FM/PM definitions, additive accumulation policy,
and seeded white-noise algorithm and sample mapping. See DECISIONS.md and
ARCHITECTURE.md.

Resolved for M4.2: rational beat positions with quarter note as one beat;
piecewise-constant rational-BPM tempo maps with base tempo before the first
change; beat-zero/frame-zero alignment; checked cumulative segment conversion
and final nearest-even frame rounding; period-ratio tunings with repeating
within-period ratios; direct-Hz pitches; note/gate duration rules; polyphonic
note plans converted one way to positioned rendered voices and Mix Matrix
summation. See DECISIONS.md and ARCHITECTURE.md.

Resolved for M4.3: sampler source/output range and position semantics,
explicit sample-rate handling, per-frame playback-rate/amplitude controls,
Nearest Neighbor/Linear interpolation and quantization, One Shot/Forward/Ping
Pong loop endpoints and short-loop behavior, Pure classification, and
sequencer playback-rate derivation. See DECISIONS.md and ARCHITECTURE.md.

Resolved for M4.4: RBJ Biquad equations and parameter ranges; coefficient
updates with continuous per-channel state; linked peak detection; dBFS
threshold, hard/soft knee, frame-count attack/release smoothing; inclusive
absolute-frame sidechain lookahead; Sample Peak ceiling guard; Pure
classification and render-local state. See DECISIONS.md and ARCHITECTURE.md.

Resolved for M4.5: Analysis port and tagged data kinds; absolute-range
intersection semantics; Exact integer peak/waveform summaries versus Pure
floating statistics; FFT/STFT windows, scaling, window positions and resource
limits; signal-level noise-floor/dynamic-range heuristics; Mono/Stereo-only
loudness with explicit mapping, integrated/momentary/short-term/LRA semantics,
and True Peak reported as not measured; explicit Analysis-to-Control; mixed
multi-output graph values; and Exact explicit peak normalization. See
DECISIONS.md, ARCHITECTURE.md, DSP_M4_5.md, and MIDI_M4_6.md. MIDI conversion
to M4.2 rational sequence types is resolved; remaining M4.6 exclusions are
listed in MIDI_M4_6.md.

Resolved for E3b's limited Early CLI Sine Voice path: overlapping Notes are
positioned and mixed by the existing Sequence Runtime; explicit paired
`envelope_attack_frames`/`envelope_release_frames` Voice arguments select a
frame-domain linear Attack/Release implemented with the existing DSP
Envelope and ControlGain. Gate ends at the authored Note Gate, Release is a
positioned tail, and the output extent includes its zero endpoint. This does
not define a general Project Format envelope field or complete Voice Graph
semantics. See `EARLY_CLI.md` and `DECISIONS.md`. General per-note Control
bindings and arbitrary Voice Graph expansion were then open for E3c.

Resolved for E3c's limited per-Note Voice Graph path: the CLI resolves literal
and NoteField Voice Arguments into typed Graph Parameters, lowers mono Sine,
Gain and one-row Mix Nodes through the existing DSP AudioGraph, preserves
ordered inputs/fan-out, and uses Runtime connection/cycle checks. Existing
E3b paired envelope arguments still wrap the lowered graph and retain Release
tails. E3d now adds a bounded multi-Sequence/Renderer composition path,
Sequence Instance expansion, shared/distinct Voice Graphs, and Stereo
composition through the existing Mix Matrix. General Control Graph semantics,
arbitrary operations/bindings, frequency-ratio expressions, and complete
Project resolution remain open or deferred. DSP Suite Runtime/Project
integration and D3 preset exposure are complete. Preset preview generation,
independently editable typed-preset parameters, cross-revision preset
compatibility/version pinning, and the remaining individual DSP Operations
remain future choices for E4 or later. H.3g.8b.2 Step 3 and F-H3G8A-01 remain
paused/Open.

M0 may propose toolchain/CI/dependency choices, documenting rationale. Do not block infrastructure on later DSP questions. If an M0 choice affects public API or later numeric semantics, defer it.

## DSP Suite integration status

Resolved for D1–D2: merge `feat/dsp-suite-on-main` with its history on an
integration branch; retain `functone-analysis` and typed Rust preset APIs;
expose HarmonicStack through the existing Graph and Voice Graph lowerers.
Resolved for D3: typed ID arrays supply the 128 GM instrument, 47 percussion,
13 source, and 10 effect catalog entries. Project operations expose common GM,
source-preset, and effect-preset paths. IDs are stable names/numbers within
the current implementation; same-revision/environment replay is supported,
but cross-revision preset implementation pinning is not. A Project-level
versioned preset schema, preview command, and free per-preset overrides remain
open for a demonstrated workflow. Individual DSP Operation support remains
incremental. The Early CLI's 32,000,000 HarmonicStack partial-frame work cap
is provisional and can be revisited with evidence.

H.3g.8b.2 Step 3 Allocation Verification remains paused. F-H3G8A-01 remains
Open and is not an Early CLI or D1–D2 completion dependency.

## AI4 follow-up

AI4a provides bounded time-domain measures and AI4b.1 adds opt-in average
one-sided FFT bin Power, fixed frequency bands and local Peaks for standalone
PCM16/PCM24 WAV. AI4b.2 adds average-spectrum descriptors and bounded temporal
power/Flux summaries. None maps WAV frames to Project frames or judges musical
quality. Loudness/True Peak is implemented in AI4b.3. AI4c.1 can render one
top-level Audio Node Output by its Project Graph/Node/Port IDs. It evaluates
the selected DAG Root with its upstream dependencies and is not Solo Render.
The bounded Sequence path still materializes all configured Sequence/Sample
sources before Root evaluation. AI4c.2 evaluates multiple top-level Node Taps
after shared Project preparation and with a shared Runtime Cache. Its CLI-only
Request and completion Manifest preserve request order; publication writes the
Manifest last but does not claim crash-atomic directory publication. Each tap
retains its own shape, and outputs may have different lengths. Pre-effect,
Post-effect, Node Tap, Solo Render and Mix
Contribution remain distinct meanings. Nonlinear effects and fixed-point/PCM
quantization mean that Stem sums are not guaranteed to reproduce a Final
Output. Arbitrary tap sums remain `not_guaranteed`. Details are in
[`AI4C1_COMPLETION.md`](AI4C1_COMPLETION.md) and
[`AI4C2_COMPLETION.md`](AI4C2_COMPLETION.md).
