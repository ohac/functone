# AA1 — Architecture Alignment & Legacy Retirement Design

## Status and reviewed revisions

**AA1 is a design and audit record only.** No Production code, ABI, Project
reader, Plugin, or package was changed. The proposed AA2–AA6 stages are not
approved as completed work.

| Repository | Observed revision | Requested/reference revision | Result |
|---|---|---|---|
| Functone | `4568329186e6088b63e95d46a1b356caf9ff48bf` (`main`, `origin/main`) | `808df75` (PD2a) | Current main is one commit later and includes PD2b. |
| ftsdk | `6d77d92729def501aa33e3584817babc78894ef2` (`master`, `origin/master`) | `6d77d92` | Exact requested SDK1c.7 revision. |
| ftsdk's Functone pin | `abfaa13049a221e31aae22bf719ac8937793cbbc` | `abfaa13` | The handoff describes an older upstream API surface than current Functone. |

Both worktrees were clean at review time. Functone's pre-existing untracked
ZIPs and generated `target` / `__pycache__` directories were left untouched.
ftsdk was read only; no external repository was modified.

The following ftsdk records were read at `6d77d92`: `FUNCTONE_ARCHITECTURE_HANDOFF.md`,
`UPSTREAM_REQUESTS.md`, `SDK1C_FEATURE_MATRIX.md`, `SDK1C_FINAL_REVIEW.md`,
`FUNCTONE_DEPENDENCY.md`, `JAVASCRIPT_SDK_PLAN.md`, and `ROADMAP.md`.
Its handoff explicitly says its compatibility analysis is not itself a
deprecation decision. The policy below is the Functone-side decision requested
for AA1 and supersedes that caution for future work; it does not edit ftsdk.

## Direction

1. ABI v2 is the sole forward Plugin execution contract. ABI v1 and its
   Note-scoped Source lifecycle are retirement targets.
2. Manifest v3 is the forward Plugin declaration contract. Manifest v1/v2
   support is temporary compatibility code, not a permanent promise.
3. Project v3 is the forward low-level Engine document for bounded,
   frame-addressed Plugin graphs and declared static data. Project v1/v2
   readers and execution paths are retirement targets. Existing Projects may
   temporarily stop running on a new architecture line; historical
   revisions/releases are the preservation mechanism.
4. The Engine owns integer sample-frame scheduling, typed audio graph
   operations, deterministic numeric behavior, bounded resources, validation,
   and atomic failure behavior. It does not own beat-based composition UX.
5. SDKs may own Tracks, Notes, Beat positions, Tempo Maps, arrangements,
   authoring sessions, and conversion from musical time into canonical
   frame-based Project v3.
6. ABI v1-only features do not all need ABI v2 replacements. Basic graph
   operations (Gain, Pan, Mix, explicit channel conversion) remain Engine
   operations. Built-in instruments/effects can later be supplied as ordinary
   ABI v2 Plugins; this is not a prerequisite to deleting the v1 path.
7. Deterministic rendering under a stated Host/Guest/toolchain contract,
   numeric contracts, finite resources, secure Bundle/Data resolution, and
   failure isolation remain required. Backward compatibility with old
   software versions is provided by checking out or installing that old
   revision/release, not by indefinitely carrying old parsers and runtimes.

## Current architecture audit

### Important version-boundary finding

There are currently two different meanings in the documentation. The M5.1
`docs/PROJECT_FORMAT.md` describes a future general typed Project Model whose
initial wire version is 1. The implemented CLI contract has a strict Project
v1 Early CLI format, a separate stateful Plugin Project v2, and Project v3 as
an additive v2-shaped Plugin document with `data_bindings`. Project v3 is
implemented in `functone-cli::project_v2`, not yet as the public aggregate
reader/model in `functone-project`.

AA2 must settle this namespace before changing public APIs: the forward
`Project v3` named here means the current frame-based Plugin graph contract
plus static data, with future low-level graph growth. The M5.1 model is design
material, not a second competing wire-format authority. Keep musical-time
composition in an SDK-owned model and lower it to the Engine document. Do not
silently reinterpret either existing v1 or v2 JSON as v3.

### Repository layers today

- `functone-core`, `functone-dsp`, `functone-math`, `functone-seq`, and
  `functone-project` are portable crates. `functone-seq` already has Rational
  Beat/BPM/TempoMap types and checked conversion to integer frames;
  `functone-math::Rational` supplies exact arithmetic. `functone-project`
  contains a broad owned M5.1 value model but not the current CLI v1/v2/v3
  strict readers and render scheduler.
- `functone-plugin-api` and `functone-plugin-sdk` are portable and expose both
  the legacy v1 records/Source SDK and the v2 persistent records/SDK.
- `functone-plugin-host` owns native filesystem/Bundle validation and the
  optional Wasmtime v1/v2 execution paths. Manifest v1, v2, and v3 validators
  are strict and separately versioned. Manifest v3 uses ABI v2 Create Assets.
- `functone-cli` owns the implemented Project v1 reader/renderer, Project v2
  and v3 strict parsing/scheduling, Plugin Manager and Registry, data resolver,
  Bundle authorization, and CLI JSON reports. Project v3 currently reuses the
  Project v2 stateful graph scheduler.
- `functone-wasm` currently exposes portable utilities/smoke surfaces; the
  Native Wasmtime Plugin Host is not available merely because a WASI CLI or
  `wasm32-unknown-unknown` library compiles.
- Checked-in `test-sine` and `parameter-sine` bundles are ABI v1/Manifest v1.
  They are candidates for the minimal migration. `ride-cymbal` and older
  `plugin_source` examples are also v1-facing. CY7c synthetic Guests and the
  tracked Audio Probe use ABI v2. No external plugin source is in scope.
- Nix package variants, the example Registry, plugin build scripts, CLI
  integration tests, canonical audio regressions, docs, and CI all encode
  current support. Retirement must update the entire matrix together rather
  than only deleting the Host branch.

## Legacy inventory and disposition

| Area | Current v1/v2 dependency | Disposition | Migration / accepted loss |
|---|---|---|---|
| Portable Plugin ABI API | v1 record constants, encoders/decoders and v1 request types beside v2 in `functone-plugin-api` | Retire v1 API in AA3 | Keep v2 byte layout/version checks stable; no ABI v3 in this sequence. |
| Portable Plugin SDK | v1 Source lifecycle/helpers and v2 persistent Instrument/Audio helpers in `functone-plugin-sdk` | Retire v1 module; keep/adapt v2 | SDK v2 becomes the only authoring path. Existing v1 Guest code can remain in old revisions. |
| Native Host | Manifest v1/v2/v3 dispatch; v1 `PluginInstance` and v2 `PluginRuntime` | Retire v1 runtime and old Manifest validators in AA3 | v2+ only. Manifest v2 can also be removed once v3 is the minimum. |
| CLI Source rendering | `plugin_source` in Sequence Voice Graph (`plugin.rs`, `sequence_render.rs`) | Retire | Existing built-in/Source content that depends on it may be temporarily unavailable. |
| CLI stateful rendering | Project v2/v3 Plugin scheduler; Project v3 adds inline and file data | Migrate/retain as forward path | Consolidate v3 into one documented low-level Project boundary; no parallel scheduler. |
| Project v1 parser/renderer | Early CLI formats, musical sequence graph, built-ins, GM and MIDI workflows | Retire deliberately | Loss is allowed. Preserve historical use through old revisions/releases and SDK lowering, not a permanent v1 runtime. |
| Project v2 reader/scheduler | Stateful Plugin events/audio graph, reused by v3 | Retire as a wire version after v3 becomes sole format | Move shared implementation behind the v3 path, then delete v2 dispatch/schema. Never treat v2 JSON as v3 implicitly. |
| Manifest v1/v2 fixtures/plugins | `plugins/test-sine`, `parameter-sine`, `ride-cymbal`, examples and test WAT | Migrate selected minimal fixtures; remove obsolete fixtures | `test-sine` and `parameter-sine` are AA2 acceptance fixtures. `ride-cymbal` is not a required port and can be removed. |
| Examples / public docs | many `format_version: 1` examples and `plugin_source` workflows | Retire or replace when v1 is removed | Keep archival examples only if clearly marked as old-release material; do not imply current CLI support. |
| Tests / benchmarks | v1 ABI vectors, Source CLI/Host, Project v1 and canonical output | Replace current-line tests with v2/v3 contracts; keep old baselines as historical evidence | Old PCM equality is explicitly not a migration criterion. Determinism and new numeric contracts are. |
| Nix / CI / packaging | Standard/Tiny builds, example Registry, Plugin bundle checks, cross-target builds | Migrate | Make v2/v3 fixture generation and native execution explicit; Tiny remains management/validation-only if that boundary remains useful. |
| Public Project model | M5.1 `functone-project` owned values vs CLI-owned v1/v2/v3 readers | Reuse selectively; decide canonical boundary in AA2 | Avoid a second independent parser/model. |
| SDK music model | ftsdk Beat/Tempo/Track/Sequence editors and v1/v2 adapters | Keep in SDK, redesign adapters | Musical authoring may lower to v3 integer frames; SDK is not imported by Engine. |
| Project v3 static data | PD1/PD2 declarations, resolver, Bundle packaging and Create identity | Migrate/retain | Required as the forward asset contract; PD2c remains the integration review gate before retirement work. |

### Concrete locations to include in the later removal review

- Portable/Host implementation: `crates/functone-plugin-api/src/lib.rs`,
  `crates/functone-plugin-sdk/src/lib.rs`, `crates/functone-plugin-host/src/lib.rs`,
  `crates/functone-project/src/json/project_reader.rs`, and the v1/v2/v3 CLI
  dispatch/scheduler in `crates/functone-cli/src/{main.rs,plugin.rs,project_v2.rs,sequence_render.rs,plugin_manager.rs,plugin_registry.rs,schema.rs}`.
- Checked-in Guest/Bundle targets: `plugins/test-sine`,
  `plugins/parameter-sine`, and `plugins/ride-cymbal` are Manifest v1-era
  retirement/migration candidates; `plugins/cy7c1-resonator` and
  `plugins/cy7c5a-audio-probe` are v2-side references. Do not modify external
  Plugin repositories as part of the Functone removal.
- CLI integration tests include `mp13a_plugin.rs`, `mp13b_plugin_source.rs`,
  `plugin_manager.rs`, `project_render.rs`, `stems_render.rs`, and
  `project_inspection.rs`; the API/Host crates also contain v1/v2 byte and
  lifecycle tests. AA3 must replace current-line behavior assertions, not
  simply delete coverage for bounds, hashes, failure atomicity, or determinism.
- Representative v1 material includes `examples/early_cli/plugin_source_project.json`,
  `parameterized_plugin_source_project.json`, `ride_cymbal_plugin_project.json`,
  and the broader `format_version: 1` Early CLI/authoring examples. Nix
  references include `flake.nix`'s test-sine and ride-cymbal Registry entries;
  CI is `.github/workflows/ci.yml`. Search all package definitions, build
  scripts, docs, goldens, and scripts again at AA3 because this list is an
  audit index, not a deletion allowlist.

### Minimal ABI v2 migration fixture plan

AA2 should migrate `test-sine` and `parameter-sine` as synthetic fixtures,
not as compatibility wrappers around v1. Use separate ABI v2 Instrument
Bundles, initially Manifest v3, and exercise the production Host and Project
v3 scheduler.

The acceptance Guest should have deterministic independent voice records keyed
by stable nonzero Note IDs; Note On allocates a voice, Note Off releases that
voice without disturbing others, velocity controls a documented amplitude
term, and Create seed initializes deterministic state. Define limits for
polyphony and voice stealing/rejection before coding. Test one note, overlap,
same-frame order, velocity 0/1/intermediate/max, Note Off, repeated Note IDs,
Reset, and deterministic same-seed repeat. Render the same timeline at
256/512/1024/2048/4096 frame partitions and compare Q4.28 PCM bytes. Vary seed
and prove instance isolation. Do not require v1-v2 PCM identity; freeze new
goldens only after writing the v2 numeric contract.

`parameter-sine` should prove static typed Parameters and `allowed_values`
where suitable; it should not smuggle large Patch data into string
Parameters. Keep a separate Manifest-v3 static-data fixture to cover PD1/PD2.
The test is for basic oscillator/voice scheduling rather than a replacement
for the breadth of old built-in GM instruments/effects.

Migration impact is externalized: `functone-piano`, Cymbalium, and
`functone-sf2` are not automatically migrated and may temporarily lose
compatibility when ABI v1/Manifest v1/v2 support is deleted. Their maintainers
can target ABI v2/Manifest v3 independently. Existing compiled bundles are
not silently rewritten.

## Engine / SDK responsibility boundary

### Engine-owned contract

- Project v3 strict parse, typed graph and port validation, authorized Bundle
  and static-data resolution, Module/Manifest/content identity, and execution
  authorization.
- Integer absolute sample frames, ordered finite Event batches, explicit
  per-instance seed, and deterministic tie-breaking for same-frame Events.
- ABI v2 Plugin lifecycle, typed Parameters, Audio Graph and graph utility
  operations, Q4.28/integer numeric rules, block-partition invariance,
  Fuel/Memory/Event/resource limits, and atomic output publication.
- Native Plugin Module verification and execution. Portable structural
  validation must not claim Bundle integrity or DSP execution.

### SDK-owned authoring contract

- Tracks, arrangements, beat positions, meter, tempo maps, musical note IDs,
  editing sessions, and ergonomic builders.
- Lowering to an explicit sample rate and a canonical Project v3 document
  whose runtime coordinates are integer frames. The SDK does not ask Engine
  to infer beats or tempo.
- SDK determines stable Note IDs and stable event sequence order from authored
  structure; it must not use random IDs, wall-clock time, HashMap iteration,
  or unstable editor object identity.

### Time, precision, and identity

Use exact `Rational` arithmetic from `functone-math` / `functone-seq` as long
as practical. For each absolute musical event, integrate the applicable Tempo
Map segments to an exact rational frame value, then round once at the absolute
position using the Engine-specified nearest/ties-to-even rule. Do not round
each beat delta and accumulate drift. Reject overflow and values outside the
Project frame domain; do not silently saturate. Same-frame collisions receive
a deterministic sequence number derived from authored order plus stable
source identity. The Engine sees only `(absolute_frame, sequence)` and stable
Note IDs, never beat values.

Recompilation of the same authored model, sample rate, Tempo Map and SDK
version must produce identical canonical Project bytes (or, if canonical JSON
formatting changes, identical semantic Render Identity). SDK source code and
paths are not Render inputs. Render identity covers normalized Project v3
semantics, resolved Plugin ID/version/Manifest and Module hashes, resolved
Asset content hashes, Host numeric contract, and explicit seed. Bundle paths,
mtime, and editor session state are excluded. SDK version is provenance; it
enters Render Identity only if it changes lowered semantics.

### Reuse assessment

| Existing crate | Reuse value | Boundary |
|---|---|---|
| `functone-project` | High for typed IDs, exact rational/model primitives, graph/port/parameter definitions and strict limits | It does not yet represent the current CLI Project v3 as an aggregate parser or own resolution/runtime. AA2 maps and narrows it before reuse; do not clone its M5.1 speculative JSON as another v3. |
| `functone-seq` | High for Beat/BPM/TempoMap, note planning, MIDI import/export and checked frame conversion | Keep it portable. Confirm absolute-tempo integration and nearest/ties-even are the canonical lowering rule; preserve authored event order for ties. No filesystem or Host concerns. |
| `functone-math` | High for exact `Rational` and checked arithmetic | Use as the shared arithmetic substrate; define frame-domain bounds and rounding at the lowering boundary. |
| `functone-dsp` | High for reusable deterministic operations | SDK uses the Engine's existing operation behavior; basic graph nodes are Engine operations rather than SDK DSP copies. |
| `functone-core` | High for sample/audio/WAV primitives | Keep audio buffers and PCM contracts below authoring SDK; file authorization remains Native Host/CLI responsibility. |

## Public API requests UP-01–UP-10

The ftsdk request list was audited rather than copied verbatim. Do not add
new public APIs to compatibility formats merely to serve an adapter that AA3
plans to delete.

| Request | AA1 disposition | Target / acceptance |
|---|---|---|
| UP-01 — export `mono_pan_matrix` / `stereo_balance_matrix` | Accept if still used after AG1 numeric review | Public `functone-dsp` utility with documented coefficients and vectors; no dependency from CLI-private code. Could be obviated if AG1 owns an equivalent stable public contract. |
| UP-02 — `mix_with_stats` / saturation count | Accept with AG1 Mix | Public deterministic mix result/statistics alongside existing mix; preserve accumulation order and saturation semantics, test multi-input vectors. |
| UP-03 — `Read + Seek` WAV header inspect | Defer / narrow | Prefer a portable byte-slice header parser in `functone-core`; do not put ambient file I/O in core. An SDK adapter can read then call it. Add reader API only if large-file measured need survives streaming policy. |
| UP-04 — shared unit parser | Defer pending API ownership | A pure parser can live in a small portable crate (`functone-math` or a focused utility) only after a stable grammar/units contract; do not expand core around CLI syntax by default. |
| UP-05 — shared ResourcePolicy | Accept as a public contract candidate | Extract policy value types/checked estimates to a portable module when AA2/AA4 define stable v3 limits. Host remains responsible for enforcing runtime/Fuel and filesystem limits. |
| UP-06 — Native/WASM numerical parity suite | Accept for SDK2 / cross-target release gate | Keep cross-target golden vectors for rounding, Q4.28 conversion and Rational-to-frame lowering; not a new Runtime API. |
| UP-07 — portable Project validator | Retarget to Project v3, high priority | Public portable strict structural v3 validation in `functone-project`, no file access, Bundle hash claim, Wasmtime validation, or Guest DSP. Do not extend a soon-to-retire v2 API. |
| UP-08 — portable Manifest/Parameter schema | High priority, Manifest v3 only | Extract strict typed Manifest v3 schema and pure Parameter/Asset declaration validation to a portable crate/module. Native Host continues path/hash/WASM checks. No new stable v1/v2 APIs. |
| UP-09 — read-only Registry lookup | High priority | Public read-only lookup/resolution descriptor API for installed/PM5 Registry entries, returning explicit origin and identity; actual path authorization/integrity remains Host-side. Test conflict and no-store-write behavior. |
| UP-10 — reversible Mute/Solo | Prefer SDK Session Model | Store Mute/Solo as reversible authoring/session state in SDK first and lower a deliberate explicit operation/state into v3 if needed. Do not add a hidden boolean to v3 or fake mute with zero gain. Promote to Engine schema only with a concrete serialized/render identity contract. |

Validation levels must stay separate: (1) portable Project/Manifest
structure and pure values, (2) Native Bundle/asset authorization and hashes,
(3) WASM Module structure/export validation, and (4) actual Guest DSP
execution. A report must name the level it completed. A portable validator
cannot assert level 2–4.

## Staged architecture roadmap

| Stage | Scope and completion conditions | Depends on | Status after AA1 |
|---|---|---|---|
| **AA1 — Architecture Alignment & Legacy Retirement Design** | Inventory and direction, dependency map, UP-01–10 decisions, explicit version ownership, stage gates and risks. | Current Functone + ftsdk SDK1c handoff | **Complete (design only)** |
| **AA2 — ABI v2 Standardization & Minimal Plugin Migration** | Freeze v2/Manifest v3 support matrix and migration/version rules; resolve Project-v3 namespace and portable schema ownership; migrate `test-sine` and `parameter-sine` to persistent v2; test independent voices, polyphony, velocity, Note On/Off, seeds, block invariance, v3 render paths, packaging and new golden output. No v1 removal yet. | AA1; PD2c review should close before production migration; existing CY7c v2 safety contract | Not started |
| **AA3 — Legacy Runtime Removal** | Remove ABI v1 records/runtime, Manifest v1/v2 validators, `plugin_source`, Project v1/v2 readers/render dispatch, old bundles and obsolete fixtures from current main; update CLI help, tests, Nix, CI, examples, docs and canonical artifacts. Assert unknown/retired versions fail closed. Temporary loss of legacy built-ins/GM/MIDI route is accepted; old revisions/releases remain usable. | AA2 migration + new goldens; no old-path-only current Plugin; explicit deletion inventory reviewed | Not started |
| **AA4 — Portable Public API** | Ship stable portable Project v3 and Manifest v3 descriptors/validators and typed render/validation-level reports; expose read-only Registry descriptors and common resource definitions where stable. Compile on native/WASM with no filesystem/runtime leakage. | AA2 schema contract; AA3 supported-version boundary | Not started |
| **AA5 — Audio Graph Integration** | Add Engine-owned explicit Gain/Pan/channel conversion/Mix nodes with exact numeric contract, resource preflight, and Full/Repeat/Node/Stem/Exact consistency; integrate AG1 staged capabilities, beginning AG1a and keeping fan-in explicit. | AA4 graph API and AA2 v3 semantics; AG1 plan decisions | Not started |
| **AA6 — SDK Alignment & Handoff** | Update ftsdk's Functone pin from `abfaa13` to the approved post-AA4/AA5 revision; remove v1/v2 mirror adapters; use public UP-07/08/09 APIs; adopt Project v3 lowering and test reports; close parity/documentation/compatibility handoff. SDK1d may resume only after this gate. | AA3, AA4, AA5 | Not started |

### Existing candidate dependencies

- **PD2b** is already Complete on current main. **PD2c** is a prerequisite
  review gate for AA2 because retirement must account for inline/local/Bundle
  Data integrity, Plugin Manager packaging, Create identity, and all render
  paths. AA1 does not mark PD2c complete.
- **AG1** is an existing design plan. Its explicit graph utilities map into
  AA5; AG1a channel conversion and AG1b Gain/Pan design can be refined in
  parallel after AA1, but Production changes should target the AA4 contract.
  AG1c Mix depends on numeric/input-order contract; AG1d depends on Mix; AG1e
  external PCM depends on PD2 and remains separate; AG1f Latency/Tail is a
  cross-render scheduling decision and must not be inferred from this audit.
- **CL1/CL2** remain separate-process external-tool candidates. CL1 may be
  designed independently after its own OS/process policy. It does not block
  ABI v2 retirement or SDK1d and must not be folded into Wasmtime/Fuel.
  CL2 depends on CL1's tested IPC and failure boundary.
- **v0.2.0** is not authorized by AA1. Decide whether to publish the current
  architecture before AA2 or defer the release until after the break; do not
  label a breaking AA3 line as v0.2.0 under an unresolved compatibility
  promise. Version/package matrix and release artifacts remain in
  `V020_RELEASE_READINESS.md`.
- M5.1, H.3, AI5d, and unrelated Deferred work are not reopened by AA1.

## ftsdk SDK1d restart gate

SDK1d (`functone-js` Core) may restart only after AA6 has a published,
versioned upstream contract and all of the following hold:

1. One authoritative Project v3 schema is identified; old v1/v2 support is
   explicitly absent or handled only by an external old-version adapter.
2. Public portable strict Project v3 and Manifest v3 validation are available
   and report structural validation without overstating Host execution.
3. Native Bundle/Registry resolution and Module/Data integrity APIs are
   separately discoverable and read-only during inspect/validate.
4. Project v3 models integer frames, stable event ordering, typed graph ports,
   plugin identity and static data bindings. SDK lowering owns exact
   beat/tempo-to-frame conversion and deterministic IDs.
5. Discovery JSON/code generation identifies capabilities and current
   executable support; it cannot claim WASI Plugin execution from a WASI CLI
   build.
6. ftsdk updates its pin from `abfaa13` to the reviewed AA6 revision, removes
   old Manifest/Project mirror adapters, then passes its core native/WASM
   tests and Engine contract tests before the broader JS backend phases.

## Release and old-environment reproduction

The old v1/v2 execution environment is reproducible by a pinned Git revision
or a published release, not by new-main compatibility branches. Existing
bundles are immutable artifacts; migration is a rebuild/reinstall with new
Manifest/Module hashes and a bumped Plugin version or ID. No automatic
rewriting of Project or Bundle files is planned.

The v0.2.0 readiness document is still a preflight. AA1 did not tag, build, or
publish a release. Before release, choose whether v0.2.0 denotes current
compatible functionality or starts the streamlined architecture, then align
SemVer, CLI support table, changelog, examples, Standard/Tiny/WASI artifacts,
licenses, hashes, and target claims. Keep Native Wasmtime support separate
from portable/WASI compilation. If old and new release lines are both needed,
publish distinct source revisions/artifacts with explicit support statements.

## Open questions and risks

- **Breaking boundary:** whether ABI v1 and Project v1/v2 are removed in one
  major architecture transition or in two release steps. AA2 must propose the
  cutover and AA3 must not start until that decision is recorded.
- **Project v3 authority:** current v3 is CLI-owned and Plugin-graph-focused;
  the M5.1 draft describes a different aggregate model. AA2 must pick one
  canonical schema and close/open a clearly named format line, not reuse the
  same version label for incompatible JSON.
- **Model placement:** decide whether `functone-project` becomes the canonical
  v3 parser/model owner or remains a value library with a new small portable
  schema crate. Avoid an engine↔CLI cycle and duplicate strict parsers.
- **Parameter/data identity:** specify stable canonicalization and whether
  resolved Parameters and every Asset hash are included in Create/Render
  Identity before public API stabilization.
- **Voice policy:** v2 permits persistent state but does not alone specify
  polyphony ceiling/voice stealing. AA2 migration fixtures must make this
  explicit and bounded.
- **Temporary feature loss:** removing Project v1 retires built-ins, GM/MIDI
  Sequence rendering and legacy examples unless they are re-authored through
  the SDK. That tradeoff is accepted in principle but must be itemized for
  release notes and user migration.
- **External ecosystem:** Piano, Cymbalium and SF2 bundles may not migrate at
  the same time. New main may reject them; do not relax validation or edit
  external repositories to hide the mismatch.
- **Exact time lowering:** rational tempo integration and one absolute
  ties-to-even rounding are recommended, but frame limits, tempo-change
  boundary semantics, collision sequence assignment and negative positions
  need normative vectors.
- **Public API stability:** UP-07/08/09 should land only after the v3 contract
  is fixed; premature exports create another compatibility surface.
- **Release compatibility:** v0.2.0's meaning is unresolved relative to the
  planned removal. Do not tag or claim a compatibility promise before that
  decision.

AA2 is the next architecture stage. It is not started by this document.
