# Roadmap

## Independent CLI UX

| Item | Scope | Status |
|---|---|---|
| CLI UX1 — Persistent Playback WAV Cache and `ft` Command | Add Project playback via a local player, retained WAVs, and a Nix executable alias | Complete |

## Plugin Manager

| Milestone | Scope | Status |
|---|---|---|
| PM1 — Local Bundle Management | Install, list, inspect, verify, locate, and remove versioned local WASM Bundles | Complete |
| PM2 — Installed Bundle Resolution | Resolve installed Source Bundles for Project validation and render workflows | Complete |
| PM3 — Remote Install and Update | Network-backed installation and update workflow | Deferred |
| PM4 — Plugin Registry | Public or organization Plugin discovery and registry integration | Deferred |
| PM5 — Declarative Plugin Registry / Nix Store Integration | Resolve hash-checked read-only Bundle entries retained by Nix Store references | Complete |
| Plugin Parameter Schema — Allowed Values | Declare bounded typed finite domains and expose them through Plugin discovery | Complete |

PM1/PM2 do not access a network or execute plugins during Project validation.
PM5 adds a separately configured local Registry without changing Project JSON;
it does not download or install Bundles. See [Plugin Manager completion](PLUGIN_MANAGER_COMPLETION.md).
The optional `allowed_values` field is part of the current Manifest v3 schema
and is checked before Guest Create; it does not change the ABI v2 Binary
Contract. See the [Plugin Manifest v3 contract](PLUGIN_MANIFEST_V3.md)
and [Plugin Authoring Guide](PLUGIN_AUTHORING_GUIDE.md#manifest-and-parameters).

## Plugin Resource Policy

| Task | Scope | Status |
|---|---|---|
| Configurable Fuel and Diagnostics | Keep the ABI v1 Host default, allow finite explicit per-call/Note/Project budgets, and report measured Plugin execution cost consistently across render paths | Complete |
| Render-local Wasmtime Runtime and Module Cache | Reuse the Engine and bounded compiled Modules within one render while preserving per-Note Stores and DSP state; preserve the first Guest trap | Complete |
| CY7b.2 — Persistent Instrument Plugin ABI Design | Specify a separate ABI v2 with persistent Instrument state, sample-accurate events, explicit ports, bounded resources, and v1 compatibility | Complete |
| CY7c — Persistent Instrument Plugin Runtime | Implement the separately versioned ABI and integrate stateful Instrument Nodes without changing ABI v1 | Complete |

This Host-side policy does not change Project Format or raise defaults. It
records measured SF2 and Cymbalium limitations, including remaining Plugin
runtime traps, in the [completion report](PLUGIN_RESOURCE_POLICY_COMPLETION.md).
The ABI v2 records and direct Wasmtime PoC are described in
[PLUGIN_ABI_V2_DESIGN.md](PLUGIN_ABI_V2_DESIGN.md),
[PLUGIN_ABI_V2_BINARY_CONTRACT.md](PLUGIN_ABI_V2_BINARY_CONTRACT.md),
[PLUGIN_ABI_V2_TEST_PLAN.md](PLUGIN_ABI_V2_TEST_PLAN.md), and
[CY7c.1 completion](CY7C1_COMPLETION.md). CY7c.1 established the Portable
API/SDK and independent PoC. CY7c.2a integrated the Manifest v2 Instrument
runtime; CY7c.2b connects its restricted event timeline to Project v2 render
targets. The Project v2 schema and supported limits are recorded in
[PROJECT_FORMAT_V2.md](PROJECT_FORMAT_V2.md) and
[CY7C2B_COMPLETION.md](CY7C2B_COMPLETION.md).

### CY7c implementation stages

| Milestone | Scope | Status |
|---|---|---|
| CY7c.1 — Portable ABI, SDK, and Synthetic Instrument | Implement the v2 byte contract and prove repeated Strike state plus block-partition invariance in a real WASM Guest | Complete |
| CY7c.2a — Production Host ABI v2 Runtime | Validate Manifest v2 and run persistent, bounded Instrument Instances through the Production Wasmtime Host; isolate v1 and verify real Guest/WASM | Complete |
| CY7c.2b — Project Format v2 / Stateful Instrument Integration | Add a strict event-timeline subset, Bundle authorization, and Full/Exact/Node/Stem rendering for ABI v2 Instruments | Complete |
| CY7c.3 — Cymbalium stateful adapter | Plate 128 and Natural Ride 512 in the external Cymbalium repository | Complete (Cymbalium afe93b3) |
| CY7c.4a — Project v2 Pedal | Validate and deliver step and ramp events to persistent Instruments | [Complete](CY7C4A_COMPLETION.md) |
| CY7c.4b — Hi-Hat Pedal, Chick, Choke, and Sizzle | Integrate the physical Hi-Hat Guest and verify persistent state | Complete (Cymbalium cbca5bf) |
| CY7c.5a — ABI v2 Audio Input Host Integration | Run bounded Mono Q4.28 Effect and Resonator Guests through the Production Wasmtime Host | [Complete](CY7C5A_COMPLETION.md) |
| CY7c.5b — Project v2 Audio Graph Integration | Connect Project v2 audio graph inputs to persistent Effect / Resonator instances | [Complete](CY7C5B_COMPLETION.md) |
| CY7c.5c — Cymbalium External Excitation | Connect external audio excitation to Cymbalium stateful instruments | [Complete](CY7C5_COMPLETION.md) — Cymbalium final integration at `d8712407ff1f96345bf650be36dee89e1c2b2f60` |
| CY7c.6a.1 — Stateful Process Block Control | Add finite Project v2 Host block-size selection, Manifest clamping, render-path propagation, and Process-count diagnostics | [Complete](CY7C6A1_COMPLETION.md) |
| CY7c.6a.2 — Stateful Fuel Budget and Lifecycle Accounting | Partition lifecycle Fuel, retain cumulative ledgers, and report exhausted budget and Project block | [Complete](CY7C6A2_COMPLETION.md) |
| CY7c.6a.3 — Stateful Fuel Distribution and Memory Diagnostics | Measure per-call distributions and committed Guest Memory; refine diagnostics without changing audio | [Complete](CY7C6A3_COMPLETION.md) |
| CY7c.6a.4 — Stateful Runtime Integration Review and Closure | Reconcile block/Fuel/diagnostic contracts, decide defaults and ceilings, and run integrated regressions | [Complete](CY7C6A_COMPLETION.md) |
| CY7c.6a — Stateful Runtime Controls and Diagnostics | Complete lifecycle Fuel diagnostics, block/Fuel policy measurements, exhaustion position, memory diagnostics, and elapsed-time reporting | [Complete](CY7C6A_COMPLETION.md) |
| CY7c.6b.1 — ABI v2 Plugin Discovery | Add version-aware inspect, info, verify, and list for Manifest v2 without changing v1 behavior | [Complete](CY7C6B1_COMPLETION.md) |
| CY7c.6b.2 — ABI v2 Standalone Instrument Test | Add bounded standalone Instrument event smoke testing and output validation | [Complete](CY7C6B2_COMPLETION.md) |
| CY7c.6b.3 — ABI v2 Test/Verify Diagnostics | Extend CLI diagnostics and capability verification after Instrument test support | [Complete](CY7C6B3_COMPLETION.md) |
| CY7c.6b — ABI v2 Plugin CLI Support | Complete version-aware discovery and standalone ABI v2 test workflows | [Complete](CY7C6B_COMPLETION.md) |
| CY7c.6c.1 — Production Host Stereo Stateful Processing | Add explicit Mono/Stereo ABI v2 Host negotiation and planar Q4.28 Instrument/Effect/Resonator processing | [Complete](CY7C6C1_COMPLETION.md) |
| CY7c.6c.2 — Project v2 Stereo Audio Graph | Add Stereo graph negotiation and processing, preserving channel layout through graph buffers | [Complete](CY7C6C2_COMPLETION.md) |
| CY7c.6c.3 — Stereo Mix, Node, Stem, and Exact Range | Integrate Stereo outputs, mixing, render targets, and range reconstruction | [Complete](CY7C6C3_COMPLETION.md) |
| CY7c.6c — Project v2 Stereo Stateful Output | Complete Stereo Project v2 rendering across all render paths | [Complete](CY7C6C_COMPLETION.md) |
| CY7c.7a — Real-World Stateful Plugin Integration Preflight | Inspect available external ABI v2 Bundles and measure Project v2 integration without importing their source or assets | [Complete](CY7C7A_PREFLIGHT.md) |
| CY7c.7b — ABI v2 Block-Aware Fuel Policy and Diagnostics | Use a finite actual-Process-frame-aware default for ABI v2 while preserving ABI v1 and existing per-call/Instance/Project ceilings | [Complete](CY7C7B_COMPLETION.md) |
| CY7c.7c — Production Integration Review | Reconcile current CLI, Manifest, Project, Fuel, Stereo, and parameter-discovery contracts without changing ABI v1 behavior | [Complete](CY7C7C_INTEGRATION_REVIEW.md) |
| CY7c.7d — Real Stereo Plugin Integration Verification | Verify an external ABI v2 Stereo Bundle end-to-end under the strict `stereo_lr` contract | [Complete](CY7C7D_STEREO_INTEGRATION.md) |

CY7c.5 is complete. CY7c.5a adds the Host API and synthetic test Guest;
CY7c.5b connects Project v2's mono audio graph to that API; CY7c.5c supplies
the Cymbalium Plate 128 external-force Resonator and the final real-Bundle
integration verification. Results, resource measurements, regressions, and
remaining unsupported graph features are recorded in
[CY7C5_COMPLETION.md](CY7C5_COMPLETION.md). Project v2 Stereo was completed in
CY7c.6c; latency/tail negotiation and shared assets remain later work.

CY7c.6c.1 adds explicit Stereo processing to the direct Production Host API;
6c.2 adds Manifest-negotiated planar Stereo processing through Project v2 graph
Nodes. CY7c.6c.3 completes public Stereo roots, deterministic root mixing,
PCM16/PCM24 WAV, Node Output, mixed Mono/Stereo Stems, and Exact Range state
reconstruction. See the [integrated CY7c.6c completion](CY7C6C_COMPLETION.md)
and [6c.3 record](CY7C6C3_COMPLETION.md).

### Stateful instrument production feedback

The independent `functone-piano` PN17e report (Functone `0fee062`, Wasmtime
31.0.0) is a planning input, not a repository-owned fixture or independently
reproduced benchmark. It reports nine successful Mono Project v2 renders,
2.43–3.72x real-time for the tested single-note/pedal/trill cases, matching
WAV hashes and Fuel under repeat runs, and a Full/Exact Range match with pedal.
Its polyphonic Ballad exhausted a cumulative Fuel budget at frame 53,248.
The report lists 4096 frames per block and a 1,000,000,000 per-call ceiling;
its estimated 180,500–244,000 Fuel/frame is workload-specific and must not be
treated as a general bound or as a measured per-call maximum.

CY7c.6a.1 adds `--plugin-block-frames` to Project v2 Full, Node, Exact Range,
and Stem render. It accepts 256, 512, 1024, 2048, or 4096 frames; the common
block size is clamped by every selected Manifest in the target dependency
closure and the ABI 4096-frame limit. Create Config and Process calls use the
same effective value. JSON reports the explicit request (or null), effective
size, Manifest clamp, and actual Process call count. Validate performs the same
block/resource preflight without Guest DSP. CY7c.6a.1 and 6a.2 are complete;
no default or Fuel limit changed.

CY7c.6a.2 records lifecycle Fuel categories, non-replenishing Instrument and
Project ledgers, budget-kind diagnostics, and a five-size synthetic Block ×
Fuel matrix. CY7c.6a.3 adds bounded Process distribution and Host-observed
Linear Memory diagnostics. CY7c.6a.4 reviewed the combined contract and
confirmed the existing defaults and hard ceilings without increasing them.
These tracked synthetic resonator/effect workloads are not a general
polyphony benchmark. See [CY7c.6a completion](CY7C6A_COMPLETION.md). The
1024-frame size remains an explicit option for measured workloads, not the
general default.

Fuel controls existed on Project Render and Stem Render for v1 and v2 before
AA3a. The current runtime accepts these finite controls for ABI v2 only:
`--plugin-fuel-per-call`, `--plugin-fuel-per-note`, and
`--plugin-fuel-total`. For v2, the `per-note` option maps to the cumulative
per-Instrument budget. The retired ABI v1 policy kept a fixed 10,000,000
default. ABI v2
lifecycle calls default to 10,000,000, while each Process call uses
`min(1,000,000,000, 10,000,000 + 2,500,000 × actual_process_frames)`. The
1,000,000,000 per-call hard ceiling and finite separate per-Instrument and
Project budgets remain unchanged. Explicit `--plugin-fuel-per-call` is a
fixed override and is never raised automatically. CY7c.6a.2 records the earlier
10M decision with the evidence then available; CY7c.7b documents the later
block-aware v2 policy and its workload-specific measurement basis. 2B/5B
per-call ceilings remain outside the hard ceiling and were not evaluated.
The synthetic instrument fixture has persistent resonance but no polyphony,
so event-dense tests are not evidence for high-polyphony costs. Fuel stays
finite and is not a wall-clock timeout. Per-Process distribution and committed
Guest linear-memory diagnostics are available with `--plugin-diagnostics`;
elapsed time remains observational and is never part of a deterministic key.

ABI v2's fixed records and Manifest schema can describe one or two channels.
CY7c.6c completed Host and Project v2 Stereo negotiation, planar Q4.28 graph
processing, Stereo output mixing, Node/Stem rendering, and Exact Range. ABI v1
execution is now retired. At the time of this CY7c closeout, Project v1
removal was assigned to AA3c.2; that retirement is now complete. CY7c.7a
verifies external Bundles against
those current contracts and does not import their source, binaries, or audio.

The native `plugin inspect`, `info`, `verify`, and `list` commands dispatch to
strict Manifest validators from the bounded `manifest_version` header. After
AA3a, v1 Bundles can be managed but not executed. ABI v2 inspection reports
declared ports/capabilities separately from current Host executability and
does not run Guest DSP. `plugin test` runs ABI v2 Instruments through the
Production Host; a v1 Bundle receives an explicit retired-runtime error.
Public tests use synthetic WASM only; no piano source, Manifest, Bundle, or
WASM is copied into this repository.

CY7c.5b and 5c are complete. CY7c.6a.1 through 6a.4, CY7c.6b.1 through 6b.3,
and CY7c.6c.1 through 6c.3 are complete. These tasks reuse the existing Host
and do not weaken existing resource limits. CY7c.7a found a usable external
Piano Mono development Bundle and Cymbalium Instrument/Resonator Bundles, but
the Piano Stereo development Manifest fails the current strict channel-layout
schema. The external Piano report remains private; measured details and that
schema mismatch are recorded in [CY7C7A_PREFLIGHT.md](CY7C7A_PREFLIGHT.md).
No external source, Bundle, WASM, or audio was copied into this repository.

CY7c.7b changed only ABI v2's default Process call allowance to
10,000,000 + 2,500,000 per actual Process frame, capped at the unchanged
1,000,000,000 hard per-call ceiling. The old ABI v1 runtime used a fixed
10,000,000 default and was retired by AA3a.
ABI v2 lifecycle calls with no frame count remain fixed at 10,000,000. An
explicit `--plugin-fuel-per-call` stays fixed and is never raised. The
coefficient is based on one measured Piano Mono workload and is not a
universal upper bound; see [policy](CY7C7B_FUEL_POLICY.md) and
[measurements](CY7C7B_MEASUREMENTS.md).

CY7c.1 through 7d are complete. Together they provide a persistent ABI v2
Instrument lifecycle, strict finite Event timelines, Project v2 Mono/Stereo
Audio Graph execution, Effect/Resonator processing, Full/Repeat/Node/Stem/
Exact Range rendering, and bounded Fuel/Memory accounting. AA3a subsequently
retired ABI v1 execution. The real Piano Stereo Instrument integration passed in
7d; the available Cymbalium Instrument/Resonator path passed in 7a/5c. Real
external Stereo Effect/Resonator, standalone Stereo `plugin test`, and
subjective listening are not claims of this completion. Explicitly deferred
graph/data capabilities are listed in [CY7c final review](CY7C_FINAL_REVIEW.md)
and their candidate plans below. No external source, Bundle, WASM, or audio
was copied into this repository.

## Architecture Alignment and Legacy Retirement

AA1 is complete as a design-only review. AA2a adopted ABI v2, Manifest v3,
and frame-based Project v3 as forward standards. AA3a retired ABI v1 runtime;
AA3b consolidated current Plugin input to Manifest v3. AA3c.1 made Project v3
direct and retired Project v2; AA3c.2 removed Project v1 and its runtime. The
SDK owns
musical-time authoring and lowers to integer-frame Engine inputs. See the
[AA1 audit](AA1_ARCHITECTURE_AUDIT.md) and
[AA2 forward contract](AA2_FORWARD_ARCHITECTURE_CONTRACT.md).

| Stage | Scope | Depends on | Status |
|---|---|---|---|
| AA1 — Architecture Alignment & Legacy Retirement Design | Audit current/ftsdk architecture and decide migration direction | CY7c and ftsdk SDK1c handoff | Complete (design only) |
| AA2 — ABI v2 Standardization & Minimal Plugin Migration | Adopt forward contracts, migrate sine fixtures, then review packaging and the removal gate | AA1; PD2c integration review | Complete |
| AA2a — Forward Contract & ABI v2 Sine Instrument | Adopt the v2/v3 forward contract and verify an independent 32-Voice ABI v2 Sine through Production Host and Project v3 | AA1; PD2c | Complete |
| AA2b — Parameterized ABI v2 Instrument | Migrate `parameter-sine`; verify typed static Parameters, defaults, required/ranges, and `allowed_values` | AA2a | Complete |
| AA2c — Packaging, Integration & Legacy Removal Readiness | Register the forward Bundles, verify standard/tiny/CI capability boundaries, integrate AA2 and PD2 evidence, and establish staged deletion gates | AA2b; release/version policy | Complete |
| AA3 — Legacy Runtime Removal | Retire ABI v1, Manifest v1/v2, and Project v1/v2 in gated stages after v3 fixtures and CI preserve the supported contracts | AA2c; public cutover decision | In progress |
| AA4 — Portable Public API | Public portable Project v3 / Manifest v3 validation, Registry lookup and stable resource descriptors | AA2 schema; AA3 supported-version boundary | Not started |
| AA5 — Audio Graph Integration | Explicit Engine graph operations, aligned with AG1 numeric and resource contracts | AA4; AG1 decisions | Not started |
| AA6 — SDK Alignment & Handoff | Move ftsdk to public v3 APIs, remove old mirrors, approve SDK1d restart | AA3, AA4, AA5 | Not started |

AA2a, AA2b, and AA2c are complete; AA2 is complete. ABI v1 execution and
`plugin_source` are retired by AA3a; Manifest v1/v2 acceptance is retired by
AA3b. AA3c.1 retired Project v2 and made Project v3 direct; AA3c.2 removed Project v1 dispatch and Legacy Runtime. Project v3 is now the only Engine Project format.
The AA2c completion
revision is a reproducible preservation point for this compatibility
environment. The candidate v0.2.0 legacy and v0.3.0 streamlined
release convention is not adopted as a package change or release in this
milestone. CL1 remains an independent separate-process tool design; CL2
depends on CL1 and neither blocks the AA sequence.

AA3 is planned as the following gated sequence. No stage begins until its
dependencies, fixture migrations, and failure/determinism coverage are ready:

| Stage | Scope and gate | Depends on | Status |
|---|---|---|---|
| AA3a — ABI v1 Runtime Retirement | Remove v1 wire/runtime/`plugin_source` execution; preserve v2/v3 byte contracts and resource/failure coverage. | AA2c; cutover approval | Complete |
| AA3b — Manifest v3 Consolidation | Remove Manifest v1/v2 parser/validator dispatch after retained ABI v2 Guest fixtures are migrated; unify discovery, installation, Project v3, and standalone Instrument validation on one Manifest v3 model. | AA3a; CY7c fixture migration | [Complete](AA3B_COMPLETION.md) |
| AA3c — Project v3 Consolidation | Make Project v3 the direct current Engine model and retire Project v2, then remove Project v1 in a separate gated stage. Preserve graph, event, static-data, exact-range, stereo, stem, and resource contracts. | AA3b; complete v3 replacement matrix | In progress |
| AA3c.1 — Project v3 Direct Model & Canonical Baseline | Remove the Project v2 root model/parser and v3-to-v2 conversion; establish Project v3 direct validation, explicit v2 rejection, and a reproducible C01–C07 canonical suite while preserving v1 until .2. | AA3b; Project v3 integration matrix | Complete |
| AA3c.2 — Project v1 Reader & Legacy Runtime Retirement | Remove Project v1 dispatch/runtime, Early Reader, Sequence Renderer CLI, and bound authoring commands; enforce direct Project v3 input and move current CI to v3 baselines. | AA3c.1; v3 canonical baseline | Complete |
| AA3c.3 — Project Consolidation Integration & Closeout | Integrate v3-only CLI, portable/Native/WASM boundaries, canonical suite, packaging and accepted legacy capability loss; close AA3c. | AA3c.2 | Not started |
| AA3d — CLI, Packaging, CI & Test Realignment | Remove obsolete CLI commands/options, old-only examples/fixtures/benchmarks, and package/CI branches; keep Nix Standard/Tiny, WASM/WASI boundaries, Plugin Registry, and canonical coverage accurate for v3. | AA3a–c | Not started |
| AA3e — Legacy Removal Integration & Closeout | Run the consolidated enabled/disabled, Plugin/Project v3, PD2, CY7c, canonical WAV/Stem, packaging, and fail-closed unknown-version suite; record accepted capability losses and preservation revision. | AA3d; release/cutover decision | Not started |

AA3a retires the ABI v1 runtime and `plugin_source` operation. Its old
execution path is reproducible at AA2c revision
`eeef7e39dfb8a1c876282e4d43bde3eeba9b532d`. ABI v1-dependent historical
Canonical cases are retired cases, not passing or silently skipped tests.
AA3c–AA3e will establish a separate Project v3 Canonical Suite for retained
behavior, continue checking numeric contracts of retained DSP, and use the
AA2c revision to reproduce the old environment. The new suite does not need to
emulate intentionally retired features. Current Plugin operations accept only
Manifest v3; old Bundles are not converted or removed automatically.

## Other Development Candidates

These candidates remain separate from the AA migration and keep their own
dependencies.

| Candidate | Scope | Depends on | Planning status |
|---|---|---|---|
| PD1 — Plugin Static Data Contract | Declare typed, bounded static Plugin data and validate direct Create Asset sets over the existing ABI v2 table | CY7c complete; no ABI v1 changes | Complete |
| PD2a — Project Static Data Binding: Inline Data | Bind bounded inline UTF-8/Base64 payloads from strict Project v3 to Manifest v3 ABI v2 Create Assets | PD1 | Complete |
| PD2b — Authorized File Data Binding | Bind authorized local and Manifest-pinned Bundle files into the existing ABI v2 Create Asset table | PD2a | Complete |
| PD2c — Static Data Integration Review | Review PD1, inline/file resolution, Plugin Manager packaging, Create identity, and all Project render paths together | PD2b | Complete (review gate) |
| AG1 — Explicit Audio Graph Utility Nodes | Explicit channel conversion, gain/pan, and deterministic Mix nodes, staged as documented in the audio graph plan | CY7c complete; channel policy decisions | Plan recorded; not started |
| CL1 — External CLAP Discovery and Instrument Worker | Separate-process native CLAP discovery/descriptor/parameter and bounded offline Instrument proof of concept | Independent tool boundary and platform policy | Plan recorded; not started |
| CL2 — External CLAP Audio/State Integration | Effects, audio input/output, state, latency/tail and broader offline processing | CL1 | Not started |
| v0.2.0 Release Readiness | Resolve version/support scope, changelog/examples, tested artifact matrix, and release checks | Current main and candidate plans reviewed | Preflight recorded; release not authorized |

PD1, PD2a, PD2b, and PD2c are complete. Manifest v3 declares static data, the
direct Host API validates Create Assets without changing ABI v2 records, and
Project v3 binds bounded inline UTF-8/Base64 or explicitly authorized local
and Manifest-pinned Bundle file bytes to the existing Create path. PD2c
reviewed the integrated authorization, identity, resource, and render
contracts; see [PD2c integration review](PD2C_INTEGRATION_REVIEW.md). This
closes the PD2 gate before AA2, but does not mark any AA stage complete. AG1
channel/gain nodes remain planned under the AA5 Engine boundary; external PCM
input can be planned against the PD2 authorization contract. CL1 can proceed
as an isolated tool design without changing the WASM Host. CL2 waits for a
tested CL1 process boundary. v0.2.0 publication must wait for release-readiness
decisions and is not implied by these plans.
See [Plugin Data ABI preflight](PLUGIN_DATA_ABI_PREFLIGHT.md), [Audio Graph
extension plan](AUDIO_GRAPH_EXTENSION_PLAN.md), [external CLAP Host
plan](EXTERNAL_CLAP_HOST_PLAN.md), and [v0.2.0 readiness](V020_RELEASE_READINESS.md).

## SF — SoundFont Plugin Compiler

Planned as an independent repository, tentatively `ohac/functone-sf2`. No SF
milestone is implemented or complete.

| Milestone | Scope | Status |
|---|---|---|
| SF1 — SF2 Analysis | Parse SF2 metadata, build a GM bitmap, and extract instrument definitions | Planned |
| SF2 — One-shot WASM Plugin Generation | Generate a bounded standalone WASM Plugin for one selected sound | Planned |
| SF3 — Nix Builder and Reproducible Builds | Package repeatable Plugin builds using Nix | Planned |
| SF4 — Melodic Instruments | Add looped playback and velocity layers | Planned |
| SF5 — Declarative Management and GM Integration | Integrate generated Bundles with declarative management and optional GM workflows | Planned |

SF2 waveform data and sample-containing Plugin binaries must not be redistributed
without licenses that explicitly permit that distribution. A derived Plugin
containing copyrighted Samples is not made distributable merely by being WASM.

## PHY — Physical Instrument Modeling Research

| Milestone | Scope | Status |
|---|---|---|
| PHY1 — Independent Acoustic/Physical Research | Explore models and perform listening evaluation, without imposing Functone ABI constraints | Planned |
| PHY2 — Rust/WASM Plugin Port | Port promising research results if PHY1 supports doing so | Planned; contingent on PHY1 |

Numerical measurements and implementation properties are reported separately
from listening-based sound-quality evaluation. MP14b remains Complete as a
standalone Ride Plugin milestone; this is not a claim that cymbal sound quality
is finalized. MP14c and MP14d are waiting for research inputs and remain
incomplete.

## EX1 — External Plugin Host Bridge

| Milestone | Scope | Status |
|---|---|---|
| EX1 — External VST3/CLAP Host Bridge | Native external plugin format adapters, separate from the WASM ABI | Planned; not started |

EX1 remains an umbrella placeholder, not a second implementation track. The
CL1/CL2 proposal narrows the CLAP question to a separate-process tool; do not
start an in-process adapter under EX1 in parallel. VST3 remains outside this
CLAP plan and needs its own compatibility and licensing decision.

## MP13 — External Plugin Framework

| Milestone | Scope | Status |
|---|---|---|
| MP13a — WASM Plugin ABI & Native Host | Specify ABI v1, validate explicit plugin bundles, and execute bounded Source smoke tests in an opt-in Native Wasmtime host | Complete |
| MP13b — Project Integration | Connect explicitly authorized Source plugin bundles to Sequence Voice Graph rendering | Complete |
| MP13c — Plugin SDK & Integration | Add portable author helpers, static Parameters and independent Plugin verification | Complete |

## MP14 — Cymbal Plugins

| Milestone | Scope | Status |
|---|---|---|
| MP14a — Existing Cymbal Baseline | Measure current cymbal sources | Complete |
| MP14b — Ride Cymbal Plugin | Add a standalone WASM ride source | Complete |
| MP14c — Hi-Hat & Crash Plugins | Add standalone WASM hi-hat and crash sources | Not started |
| MP14d — Presets, GM Compatibility and Integration | Review and integrate cymbal plugin workflows | Not started |

MP14a and MP14b are Complete. MP14c, MP14d, and MP14 overall remain
incomplete. See the [MP14a baseline and design inputs](MP14A_COMPLETION.md),
the [MP14b completion record](MP14B_COMPLETION.md), and the [reproducible
Ride comparison harness](../benchmarks/mp14b/README.md).

MP13a–MP13c and MP13 are complete. MP14a and MP14b are complete; MP14c,
MP14d, and MP14 remain incomplete. AI5d, M5.1, and
H.3 retain their existing deferred or incomplete status. See
[MP13c completion](MP13C_COMPLETION.md) and the
[Plugin Authoring Guide](PLUGIN_AUTHORING_GUIDE.md) for the supported
authoring workflow and limits.

## MP12 — Guitar Effects

| Milestone | Scope | Status |
|---|---|---|
| MP12a — Manual Wah, Auto Wah and LFO Wah | Add deterministic resonant Wah controls through DSP and Early CLI | Complete |
| MP12b — Saturation, Overdrive and Distortion | Expose the existing Waveshaper and oversampled Distortion DSP through Early CLI | Complete |
| MP12c — Guitar Amp and Cabinet Simulation | Add amp and cabinet tone shaping | Complete |
| MP12d — Presets, Recipes and Integration Review | Add guitar effect presets and review integration | Complete |

MP12a through MP12d are Complete, and MP12 overall is Complete. The
[MP12d completion record](MP12D_COMPLETION.md) covers the guitar effect presets,
editable recipes, integration checks, and remaining limitations. MP11 and earlier
completion states are unchanged.

MP12c adds Pure `guitar_amp` and `guitar_cabinet` Operations, reusing the
existing Biquad and Distortion DSP. Its [completion record](MP12C_COMPLETION.md)
contains parameter contracts, measurements, resource limits, and regression
results. The comparison Project is
[`guitar_amp_cabinet_project.json`](../examples/early_cli/guitar_amp_cabinet_project.json).

## MP11 — Modulation Effects

| Milestone | Scope | Status |
|---|---|---|
| MP11a — Modulated Delay Early CLI Integration | Expose the existing Modulated Delay DSP through Project Operations, Preflight, Discovery, and runnable examples | Complete |
| MP11b — Stereo Chorus | Add an independent-channel stereo chorus built on Modulated Delay | Complete |
| MP11c — Tremolo and Auto Pan | Add amplitude and stereo-position modulation capabilities | Complete |
| MP11d — Presets, Recipes and Integration Review | Add approved modulation presets/recipes and review integration | Complete |

MP11a, MP11b, MP11c, and MP11d are Complete; MP11 as a whole is Complete.
MP10 stays Complete; AI5d, M5.1, and H.3 retain their existing deferred or
incomplete status.

## Early CLI priority (approved)

Development now prioritizes a useful vertical slice that reads the existing
Project Format v1 and renders audio with the existing engine. Completion of
H.3g, H.3, M5.1, or the former layer-by-layer plan is not a prerequisite.
Those plans and their design records remain as history and engineering work;
unfinished items are paused, deferred, or incorporated into E milestones as
needed. They are not silently marked complete.

| Milestone | Scope | Status |
|---|---|---|
| E0 — Early CLI Roadmap Reorganization | Approve the vertical-slice priority and reclassify existing work | Complete |
| E1 — Minimal Project Read and Early Graph Render | Strictly read a bounded v1 subset and render one Sine Graph to PCM24 WAV with the native CLI | Complete |
| E2 — Early Graph Coverage | Render connected Sine, Gain, and Mix Graphs through the native CLI | Complete |
| E3a — Minimal Sequence Rendering | Render a Project v1 fixed-tempo Sine Sequence to PCM24 WAV | Complete |
| E3b — Polyphony and Envelope | Render overlapping Notes, rests, and explicit Sine Voice Attack/Release envelopes | Complete |
| E3c — Voice Graph Integration | Render per-Note multi-Node Sine/Gain/Mix Voice Graphs through the Sequence Runtime | Complete |
| E3d — Sequence Composition | Compose multiple Sequences, Renderers, and Voice Graphs through existing Runtime graphs | Complete |
| DSP Suite Integration — D1–D2 | Merge the DSP runtime and analysis history, then connect HarmonicStack from Project v1 through Voice Graph rendering | Complete |
| D3 — Parameter Collection and Preset Integration | Add stable preset/GM selection and access from Project and CLI | Complete |
| E4a — CLI Help, Project Inspection and Preflight Validation | Add Help, structural Project info, selected-subset preflight, and resource diagnostics | Complete |
| E4b — Configurable Resource Limits and Longer Renders | Add standard/large profiles, bounded per-resource overrides, and longer offline renders | Complete |
| E4c — Project Initialization, Preset Preview and Audio Inspection | Add init templates, preset audition, WAV statistics, and PCM16/24 export | Complete |

DSP Suite Integration is planned after E3d and before E4. Its purpose is to
bring the separate DSP instruments, related processing, parameter collections,
and presets into `main` so they can be used by the Early CLI and Voice Graphs.
At E3d completion, compare the then-current `main` with
[`feat/dsp-suite-on-main`](https://github.com/ohac/functone/tree/feat/dsp-suite-on-main)
and decide the integration scope, Git integration method, and connections to
the Project Reader, lowering, and Operation Catalog. That planning item is
complete; D1–D2 performed the separately authorized merge and vertical slice.

E1 deliberately accepts only the documented subset in
[`EARLY_CLI.md`](EARLY_CLI.md). It uses Project Format v1 and rejects
unsupported content explicitly. The initial E1 CLI required explicit Graph
and Output IDs; E4a now defaults them to `main` and `audio` for rendering and
validation. The native CLI is the E1/E2 completion target; portable crates
must continue to pass their existing WASI/WASM checks. Allocation
Verification, layout measurement, and memory optimization are not Early CLI
prerequisites unless a supported workflow demonstrates the need.

E2 extends the same strict Project Format v1 subset to multiple Primitive
Nodes (`sine`, `gain`, and `mix_matrix`), Node Output bindings, fan-out, and
Graph Output selection. Existing Runtime graph construction, connection/cycle
checks, audio operations, and the PCM24 encoder are reused. The additive and
C-major examples, temporary execution limits, and exact subset are recorded
in [`EARLY_CLI.md`](EARLY_CLI.md). E3a adds a narrow Project v1 Sequence path
for fixed-tempo 12-TET Sine Voices, using the existing Sequence Runtime,
DSP Sine operation, and PCM24 encoder. The scale and four-bar Ode to Joy
fixtures demonstrate pitch, rational beat timing, dotted duration, and WAV
output. E3b reuses the Sequence Runtime's polyphonic voice mixing and the DSP
Envelope/ControlGain operations for explicit frame-domain Attack/Release on
the early Sine Voice, including tails after Note Gates. E3c extends that path
to per-Note multi-Node Sine/Gain/Mix Voice Graphs with Graph Parameter and
NoteField resolution; the additive voice and Bach excerpt are representative
projects. Harmonic-ratio expressions and general Control graphs remain
deferred. E3d extends the bounded reader to multiple Sequences and Sequence
Renderers, Sequence Instance expansion, shared and distinct Voice Graphs, and
Mono-to-Stereo Mix Matrix composition. The multi-part and Bach Invention
fixtures exercise these paths. General Project validation, unrestricted
hierarchy expansion, and arbitrary Voice behavior remain deferred. E3d is
complete. D1–D2 merged the DSP Suite history into the integration branch and
connected HarmonicStack to direct Graph and per-Note Voice Graph rendering
through the existing AudioGraph and Sequence Runtime. DSP Runtime support is
broader than Early CLI support. D3 exposes the 128 GM1 instruments, 47 GM
percussion entries, all 13 typed source presets, and all 10 typed effect
presets through a shared Project/CLI path and a machine-readable 198-entry
catalog. GM preset IDs use one-based program numbers (`gm:001`–`gm:128`);
percussion uses note numbers (`drum:035`–`drum:081`). The names identify
Functone synthesis definitions and do not promise compatibility with a
standard sound set. At D3, preset preview and independent per-preset overrides
were deferred to a demonstrated E4 workflow. D3 is complete before E4.
H.3g.8b.2 Step 3 and F-H3G8A-01
remain paused/Open.

E4a adds dedicated command help, `project info`, `project validate`, and
preflight Resource estimates/diagnostics for the supported Early CLI subset.
The `render` and `validate` shortcuts and convention-based filenames are
documented in [`E4A.md`](E4A.md). Validation plans Notes and graph dimensions
without running the DSP renderer. Existing resource limits are unchanged.
E4b follows E4a and is complete.

E4b keeps Resource settings outside Project Format v1. The default `standard`
profile retains E4a budgets; `large` and bounded `--limit KEY=VALUE` overrides
allow larger accepted renders without changing successful audio semantics.
Fixed parser/structure safety bounds remain non-configurable. See
[`E4B.md`](E4B.md) for values, ceilings, and the 32-bar P0 Jazz render.

E4c completes the Early CLI workflow with an exclusive-create `functone init`
and `minimal`, `piano`, and P0 `jazz` templates; preview for all GM, percussion,
source, and effect presets through existing lowering; WAV sample statistics; and
explicit PCM16/PCM24 export with PCM24 default. The preview path uses standard
Resource Profile by default. Audio metric definitions and E4c completion
limits are recorded in [`E4C.md`](E4C.md). All of E4 is complete as an Early
CLI milestone; this does not complete full Project Format v1, M5.1, H.3, or
F-H3G8A-01. Per-preset overrides and extended effect audition controls remain
deferred.

### Follow-up candidates from AI-assisted 12-track production

The production experience recorded these candidates for future roadmap
planning; they are not authorized or implemented by this follow-up:

- Multi-note GM drum kit selection.
- Per-parameter selection for effect Operations.
- Audio statistics and Stereo L/R correlation. WAV statistics are available
  in E4c; the `info --stats` Pearson correlation field is added by the Early
  CLI final follow-up.
- Tempo Map, Swing, and `amplitude_ramp`.
- Pan/Gain sugar syntax and note-name notation.

Any future work should preserve deterministic rendering, strict error
handling, Preflight Validation, and backward compatibility. F-H3G8A-01 stays
Open, and the deferred H-stage work remains incomplete.

## Music Production roadmap (adopted after MP0)

MP0 Investigation is complete. The AI-assisted 12-track production notes
remain roadmap inputs: multi-note GM drums, per-parameter Effect Operations,
Tempo Map/Swing/`amplitude_ramp`, Pan/Gain sugar syntax, and note-name notation.
Audio statistics and Stereo L/R correlation are already implemented by E4c
and its follow-up. Preserve deterministic rendering, strict error handling,
Preflight Validation, and backward compatibility. This roadmap does not
advance H.3g.8b.2 Step 3 (not started), F-H3G8A-01 (Open), H.3g, H.3, or M5.1
(incomplete).

| Stage | Scope | Relative size | Status |
|---|---|---:|---|
| MP0 | Existing implementation and performance investigation | — | Complete |
| MP1 | Per-Note GM Drum Kit Integration | M | Complete |
| MP2a | Biquad / Compressor / Limiter Project Integration | M | Complete |
| MP2b | Delay / Reverb Project Integration and explicit tail padding | M | Complete |
| MP2c | Basic Oscillator Integration | S–M | Complete |
| MP2d | One-shot Sample Integration | S–M | Complete |
| MP3a | Tempo Map Integration | S–M | Complete |
| MP3b | Swing / Note Amplitude Ramp | M | Complete |
| MP4a | Authoring and CLI usability (note names, Gain dB, Pan/Balance, operations, render stats) | M | Complete |
| MP4b | Per-note Stereo Positioning | M | Complete |
| MP5 | Rendering Efficiency and Range Render | M | Complete (bounded Preview; Exact uses full-render fallback) |
| MP6a | MIDI Import to Early CLI Project | M | Complete |
| MP6b | GM Instrument and Percussion Mapping | M | Complete |
| MP6c | MIDI Export from Early CLI Project | M | Complete |
| MP7a | Per-note Release Override | M | Complete |
| MP7b | Per-note Attack Override | M | Complete |
| MP7c.1 | Per-note Pitch Curve — Sine Integration | M | Complete |
| MP7c.2a | Per-note Pitch Curve — Basic Oscillator Integration | M | Complete |
| MP7c.2b | Per-note Pitch Curve — HarmonicStack Integration | M | Complete |
| MP7c.3a | GM Instrument Pitch Curve — Synth Bass 1 | M | Complete |
| MP7c.4a | Formant Vowel Pitch Curve Integration | M | Complete |
| MP7c.4b | Configurable FormantSynth | M | Complete |
| MP7c.4c | Per-note Gate-relative Formant Curve | M | Complete |
| MP7d | Per-note Amplitude Curve | M | Complete |
| MP7e.1 | MIDI Sustain Pedal Import | M | Complete |
| MP7e.2 | MIDI Pitch Bend Import | M | Complete |
| MP7e.3 | MIDI Expression / Volume Import | M | Complete |
| MP7e.4 | MIDI Integration Review and MP7 Finalization | S–M | Complete |
| MP7 | Per-note Musical Expression and MIDI Interchange | — | Complete |
| MP8a | Stereo FDN Reverb DSP | M | Complete |
| MP8b | Stereo FDN Early CLI / Graph / Resource Integration | M | Complete |
| MP8c | Stereo Early Reflections | M | Complete |
| MP8d | Stereo Reverb Presets and Integration Review | S–M | Complete |
| MP8 | Stereo FDN Reverb and Early Reflections | — | Complete |
| MP9a | IPA Vowel Catalog and Static Presets | M | Complete |
| MP9b | Diphthong Authoring | M | Complete |
| MP9c | Multilingual Vowel Integration Review | M | Complete |
| MP9 | Multilingual Vowel Synthesis | — | Complete |
| MP10a | GM Instrument Baseline & Timbre Guide | M | Complete |
| MP10b | Improved Guitar Synthesis | M | Complete |
| MP10c | Selected Instrument Improvements | M | Complete |
| MP10d | Instrument Effect Recipes | M | Complete |
| MP10e | Instrument Quality Integration Review | S–M | Complete |
| MP10 | Instrument Quality | — | Complete |

MP9a adds a compact IPA-referenced catalog of 13 static three-Formant vowel
presets through the existing `source_preset` operation. Twelve English vowel
center sets are adult-male reference means from the Assmann and Katz table
reproduced in Katz (2013); `/ə/` is identified as an estimate. Shared
bandwidths, resonator gains, excitation shape, and amplitude are synthesis
design settings, not fitted speaker measurements. The presets are deterministic,
mono, and support the existing NoteField F0 Pitch Curve path. They do not add
speaker models or language-wide phoneme coverage. MP9a itself did not add
diphthong authoring, consonants, or coarticulation; MP9b subsequently added a
catalog-driven Note Curve generator, and MP9c added an arranged vocalise
example. Existing Japanese vowel presets retain their IDs and PCM. See
[MP9a completion](MP9A_COMPLETION.md). AI5d remains Deferred; M5.1 and H.3
remain incomplete/deferred as recorded.

MP9b adds `functone presets formant-curve`, a deterministic JSON-only helper
that takes any two `source:ipa_vowel_*` IDs and exact rational Gate fractions.
It emits existing Note `formant_curve` snapshots from the shared IPA catalog;
it adds no Project field or DSP path. The public
[five-transition example](../examples/authoring/ipa_diphthong_formant_curves.json)
uses one FormantSynth Voice Graph and combines a Note Pitch Curve. These
transitions are catalog-based synthesis approximations, not language, dialect,
or speaker models. See [MP9b completion](MP9B_COMPLETION.md).

MP9c completes the integration review with an original short vocalise arranged
from static IPA vowels and generated per-Note Formant Curves in a single
Configurable FormantSynth Voice Graph. It combines Note Pitch and Amplitude
Curves, piano accompaniment, and a Stereo FDN Chamber after explicit
`audio_pad`; it is a musical vowel-synthesis example, not natural-language
singing. MP9c also strengthens all 169 formant-curve pair tests to compare
parsed JSON structure and every F1–F3, Bandwidth, and Amplitude field against
the shared catalog, and updates the generic Agent Skill. The AI5f canonical
regression harness rerendered all four canonical WAVs and five Stems with
matching audio hashes and sizes; the current Manifest content hash differs
from the older recorded JSON hash while its declared data matches the files.
See [MP9c completion](MP9C_COMPLETION.md). MP9a–MP9c and MP9 are Complete.

MP10a created a deterministic source-level baseline for all 128 built-in GM
Programs, with three common registers and a focused Programs 25–29 grid.
MP10b added an explicit `gm_instrument.model_version` 2 for Programs 27 and
28. MP10c extends that opt-in model to Programs 25, 26, 29, 33, 34 and 35,
retaining the relevant legacy low-pass, body resonance, or pick transient
stages. The time-decay and pick-position `plucked_string` DSP remains an
approximation. Bounded Release measurements separate string-source and full
Preset results and record pitch candidates, decay windows, harmonic energy,
headroom and rendering time. These are observations, not listening ratings
or universal gain targets. The [GM Instrument Guide](GM_INSTRUMENT_GUIDE.md)
and MP10b/MP10c harnesses describe their limits and provide optional local
audition workflows. See
[`MP10a completion`](MP10A_COMPLETION.md),
[`MP10b completion`](MP10B_COMPLETION.md), and
[`MP10c completion`](MP10C_COMPLETION.md). MP10d adds seven editable
downstream JSON effect recipes for improved guitar and bass models, electric
piano, and FormantSynth. Their Dry and Processed graph outputs share the same
performance, and the recipes retain existing Operations and explicit reverb
tail padding. MP10e adds an original short small-ensemble Jazz integration
Project with separate instrument renderer and effect chains, cache
verification, Node/Stem inspection, and Exact Range comparison. MP10a–e and
MP10 are Complete. AI5d, M5.1, and H.3 retain their prior states. See the
[Instrument Effect Recipes guide](INSTRUMENT_EFFECT_RECIPES.md),
[MP10d completion](MP10D_COMPLETION.md), and
[MP10e completion](MP10E_COMPLETION.md).

MP6a adds `functone project import-midi` on top of the existing
`functone-seq::midi::import_smf` API. SMF Format 0/1 PPQ notes and Tempo Maps
are converted to a standard Project v1 and validated through the normal Early
CLI Preflight before the new file is published. A renderer is generated for
each non-empty track/channel pair; each starts with GM Acoustic Grand Piano
and has its own editable `program_number` argument. Program Change and other
unsupported events retain the existing MIDI diagnostics and are omitted. See
the [MIDI import guide](MIDI_IMPORT.md) and its runnable Format 1 fixture.

MP6b adds opt-in GM mapping with `--gm`. The detailed SMF importer preserves
the existing MidiSong API while exposing ordered Program Change events and
the Program active at each Note On across Format 1 tracks. Melodic parts split
by track/channel/Program and map MIDI 0–127 to GM 1–128. Channel 10 uses the
existing GM percussion Note Field for keys 35–81; unsupported drum keys are
rejected before Project publication. The no-option MP6a Project bytes,
diagnostics, and rendered WAV remain unchanged. Unsupported bank, controller,
port routing, pitch, pressure, and SysEx features remain diagnostic-only; see
the [MIDI import guide](MIDI_IMPORT.md).

MP6c adds `functone project export-midi PROJECT.json -o OUTPUT.mid`. The CLI
uses the selected Graph Output's bounded Sequence expansion and existing
Tempo Map/Tuning conversion, then the `functone-seq::midi` Format 1 exporter.
It writes GM Program Changes, reserves MIDI Channel 10 for GM Percussion,
reports non-MIDI Project data, supports explicit quantization/loss opt-ins,
checks FIFO Note pairing by re-importing before publication, and never renders
audio. Existing Resource Preflight and no-overwrite behavior apply. See the
[MIDI export guide](MIDI_EXPORT.md). MP6 is complete as MIDI interchange;
MIDI remains an interchange format rather than the native Project format.

MP7a adds the optional positive decimal-string Note field `release_frames`.
It overrides the Release of an existing paired Renderer Envelope, while an
omitted field inherits the Renderer value. The resolved Release is carried
through Note planning, Resource Preflight, gate-following source generation,
rendering, Timeline, semantic editing, and MIDI loss reporting. Gate, Attack,
Duration, Resource limits, and field-omitted output behavior remain unchanged.
The runnable [per-note Release example](../examples/authoring/gm_percussion_per_note_release.json)
is embedded as `functone examples show per-note-release`.

MP7b adds the optional positive decimal-string Note field `attack_frames`.
Attack and Release overrides independently inherit omitted values from a
valid paired Renderer Envelope. Effective Attack is validated against each
expanded Gate; Attack does not extend Source or Voice frames, while Release
continues to determine the `Gate + Release + 1` Voice extent. Timeline,
Semantic Edit, MIDI loss diagnostics, and a runnable mixed-override example
include the new field. Discover it with `functone examples show
per-note-envelope`.

MP7c.1 adds bounded rational Gate-relative `pitch_curve` points to authored
Notes for Sine Voice graphs whose `frequency_hz` follows the resolved Note
Field. Fractions map to expanded Gate Frames with ties-to-even rounding;
colliding mapped points, invalid/Nyquist frequencies, and unsupported Voice
sources are rejected. The existing Controlled Sine keeps phase continuous,
linearly interpolates ratio between points, and holds the last ratio through
Release. Notes without a curve retain the prior Sine path. Instance, Repeat,
Swing, Transpose, Preflight, Timeline, and MIDI loss handling are integrated.
The runnable [bend/vibrato example](../examples/authoring/sine_pitch_curve.json)
is discoverable as `sine-pitch-curve`. Further source support is deferred:
Oscillator integration should first establish how its waveform phase and
frequency semantics fit this control contract. GM Instrument support needs
representative source/cache compatibility tests and should be proposed as a
separate stage; GM Percussion is not a frequency-bearing source for this
curve design.
See the [MP7c.1 completion record](MP7C1_COMPLETION.md) for implementation,
example measurements, and regression verification.

MP7c.2a extends the same NoteField-frequency Pitch Curve plan to the existing
Triangle, Square, Sawtooth, and Pulse Oscillator operations. The controlled
path retains the existing integer phase-increment, phase initialization,
waveform, Pulse Duty, and Q4.28 contracts and does not add band-limiting. The
runnable [`oscillator-pitch-curves` example](../examples/authoring/oscillator_pitch_curves.json)
exposes all four waveforms, and its test covers deterministic rendering and
Full/Exact Range PCM identity. HarmonicStack and GM Instrument frequency
control are staged separately. See the
[MP7c.2a completion record](MP7C2A_COMPLETION.md) for details and checks.

MP7c.2b extends the same NoteField-frequency Pitch Curve plan to HarmonicStack
fundamentals. It integrates a single fundamental phase trajectory and derives
partial phases from that trajectory, while keeping the configured partial
work budget conservative. The set of active partials is selected once from
the maximum effective fundamental frequency over a Note's full Voice extent
and remains fixed through Release. See the
[MP7c.2b completion record](MP7C2B_COMPLETION.md) for verification and the
public example.

MP7c.3a adds NoteField-frequency Pitch Curves to GM Program 39 (Synth Bass 1)
only. Its existing 16-partial HarmonicStack settings, Velocity scaling,
internal Envelope, and Waveshaper remain in place; fixed-frequency Program 39
and all other no-curve GM rendering continue to use the existing preset path.
GM Source reuse keys include the effective Control hash for curve rendering,
and Preflight adds the Program 39 partial-frames cost only when a Pitch Curve
is present. Other GM programs remain explicitly unsupported pending later
evaluation. The [`gm-synth-bass-pitch-curve` example](../examples/authoring/gm_synth_bass_pitch_curve.json)
is discoverable through `functone examples show`; verification is in the
[MP7c.3a completion record](MP7C3A_COMPLETION.md).

MP7c.4a adds NoteField-frequency Pitch Curves to `formant_vowel_a`,
`formant_vowel_i`, `formant_vowel_u`, `formant_vowel_e`, and
`formant_vowel_o`. The curve drives only the Rosenberg glottal F0; the preset
formant frequencies, bandwidths, and gains remain unchanged. Phase integrates
continuously, the last curve ratio is held through Release, and a constant
frequency control uses the original FormantSynth path. The external curve is
not combined with an enabled Vibrato LFO. Other Source Presets remain
unsupported. The sequential five-vowel example is discoverable as
`formant-vowel-pitch-curves`. MP7c.4b exposes direct configurable FormantSynth
Graph and Voice sources with bounded typed keyframes. MP7c.4c adds optional
Gate-relative `formant_curve` snapshots per Note, replacing Voice-local
keyframes for exactly one `formant_synth` source while preserving default
inheritance for Notes without the field. The runnable
`formant-synth-note-formant-curves` example demonstrates several vowel-like
Notes in one Voice Graph and independent Pitch Curve use. See the
[MP7c.4c completion record](MP7C4C_COMPLETION.md).
See the [MP7c.4a completion record](MP7C4A_COMPLETION.md) for its example
measurements, repeated-render Hash, and verification results. MP7c.4b is
documented in the [Configurable FormantSynth completion record](MP7C4B_COMPLETION.md).

MP7d adds an optional 1–256 point, Gate-relative `amplitude_curve` to
Sequence Notes. It defaults to linear interpolation in Voice-local frames after
Attack/Release and before Pan/Mix, holds its final value through Release, and
does not modify Note amplitude, GM Velocity, or Voice extent. It is independent
of Pitch/Formant Curves and is available with or without a Voice Envelope.
The finite nonnegative gain follows the existing ControlGain contract; values
above one are allowed. Each expanded curve-bearing Note adds one Voice-sized
output to `intermediate_channel_frames`; curve-free Notes keep the previous
path. Timeline, MIDI loss reporting, Schema, Capabilities, and untouched-field
Semantic Edit behavior are covered. The
[`per-note-amplitude-curve` example](../examples/authoring/per_note_amplitude_curve.json)
demonstrates stereo GM piano, FormantSynth and un-enveloped Sine, with Pan,
crescendo/diminuendo, and simultaneous Pitch/Formant changes. See the
[MP7d completion record](MP7D_COMPLETION.md). MP7d is complete; the wider MP7
roadmap remains in progress.

MP7e.1 adds opt-in `project import-midi --sustain` for CC64 in SMF Format
0/1. It extends existing Project Note duration and gate through pedal-off,
retaining the established FIFO pairing, Format 1 channel ordering, Note On
Program mapping, and normal Resource Preflight. It does not add a Project
pedal event or model half-pedaling/damper resonance; `--sustain` is independent
of `--gm`, and GM Channel 10 percussion is not sustained. See the
[MP7e.1 completion record](MP7E1_COMPLETION.md) and
[MIDI import guide](MIDI_IMPORT.md).

MP7e.2 adds opt-in `project import-midi --pitch-bend`. The detailed importer
retains raw 14-bit bend values and the existing `(absolute tick, track,
event order)` ordering; Format 1 bend state is shared across tracks. The fixed
range is ±2 semitones with endpoints normalized to -1 and +1. Bends are
converted through the imported Tempo Map to Gate-relative rational points and
use the new optional per-point `interpolation: "step"`; omitted interpolation
continues to mean the existing linear behavior. Sustain-extended Notes retain
bends up to their pedal-off endpoint. Only GM Program 39 accepts variable-pitch
Notes; unsupported programs and RPN bend-sensitivity changes are rejected,
while GM Channel 10 percussion bends are diagnosed and ignored. See
[MP7e.2 completion](MP7E2_COMPLETION.md) and the
[MIDI import guide](MIDI_IMPORT.md).

MP7e.3 adds the opt-in `project import-midi --expression` conversion for
channel CC7 Volume and CC11 Expression. Both channel controllers start at
127; their effective linear gains are multiplied and emitted as per-Note
`amplitude_curve` points with Step interpolation. Format 1 shares controller
state across tracks; MIDI ordering and Tempo Map frame conversion are retained,
including Sustain-extended Notes and GM Channel 10 percussion. Same-frame
updates collapse to the last state, and curves remain bounded to 256 points.
Amplitude Curve point interpolation is now explicit `linear` or `step`, with
omission preserving the prior linear rendering. This convention does not
emulate individual MIDI synthesizer volume laws. See the
[MP7e.3 completion record](MP7E3_COMPLETION.md) and [MIDI import guide](MIDI_IMPORT.md).

MP7e.4 reviewed the MIDI import/export boundary and consolidated MP7 status.
Import composes GM mapping, Sustain duration extension, fixed-range Pitch Bend,
and CC7/CC11 Amplitude Curves while retaining explicit diagnostics and
Preflight. Export remains strict for Project data MIDI cannot encode and
requires `--allow-lossy` for Pitch, Formant, Amplitude, Attack/Release and
other lossy features. A Sustain-imported Project exports its extended Gate as
ordinary Note On/Off timing; original CC64, physical Note Off, and individual
CC7/CC11 events are not reconstructed because those events are not stored by
Project Format v1. MP7 is complete for the documented implementation scope,
not a claim of complete General MIDI or SMF support. GM Pitch Curve support
beyond Program 39, RPN-configured bend range, MIDI Controller Export, MPE,
dynamic channel allocation, half-pedaling, MIDI Port routing, and Pitch Curve
plus Vibrato LFO remain deferred. See the [MP7 completion record](MP7_COMPLETION.md)
for the integrated contract and verification source list.

MP8a adds the standalone Pure `stereo_fdn_reverb()` DSP API. It uses one
eight-line normalized Walsh-Hadamard network with orthogonal Mid/Side
injection and output vectors, optional input predelay, and wet-only Width.
It accepts Mono or Stereo and emits Stereo without extending the input frame
count. The existing `fdn_reverb()` implementation and its output remain
unchanged. MP8a does not register a Project Operation or alter Runtime,
Preflight, Resource Profiles, or Presets. See the [MP8a completion
record](MP8A_COMPLETION.md). MP8b adds `stereo_fdn_reverb` to Runtime Graph,
the Early CLI Project subset, Preflight dimensions, finite auxiliary-buffer
checks, and Operation Discovery. It always plans two output channels, keeps
input extent and start frame, and requires explicit `audio_pad` before the
effect for a longer tail. It is distinct from `fdn_reverb`; no preset or early
reflection stage is included. See the [MP8b completion record](MP8B_COMPLETION.md).
MP8c adds the fixed deterministic feedforward early-tap path in parallel with
the late FDN while preserving the existing zero-Early-Mix path. MP8d adds
four fixed Stereo FDN effect presets and a generic Functone Agent Skill, and
completes the MP8 integration review. The presets accept Mono or Stereo and
always output Stereo, preserve the input extent, and require explicit
`audio_pad` for a longer tail. See the [MP8d completion record](MP8D_COMPLETION.md)
for exact parameter values and deterministic measurements. MP8a through MP8d
and MP8 are Complete. AI5d, M5.1 and H.3 remain Deferred/Incomplete as
previously recorded.

MP2 is estimated L overall; MP3 is estimated M overall. MP5 was not advanced
before MP2–MP4. MP0 Release measurements on NixOS 26.11, Linux 6.18.64,
x86_64, AMD Ryzen 9 5900X (12 cores / 24 threads), 62 GiB RAM, at commit
`9a2ebee89cd41c2a5ce3ca904c0b44c7e7439c97`, used the Nix Release CLI and
large Resource Profile. The 16-bar Jazz Project SHA-256 was
`84b96363b2ad9f6b6554878be9fe03f323db9767dae520e7488749ecd367a2f5`; it
rendered 1,536,000 frames
in 7.375 s wall time (max RSS 138,604 KiB; WAV SHA-256
`03f768d786275580ec9bc3371e998f86cc3af89fcabc300a6f4a0dd6aef3ce56`). The
32-bar Project SHA-256 was
`39ea2c53b1f7aef1bd205085f5c357102d80c209c9cd4d4beb3e2a3f6fb24ad0`; it
rendered 3,072,000 frames in 18.242 s (272,952 KiB; WAV SHA-256
`4f84198c26700403da0e654e787327372d0ff4968e82f800ed06a25fe0b47fb3`). A
temporary 96-bar variant rendered 9,216,000 frames in 98.387 s (724,868 KiB;
Project SHA-256 `cbf41224402427e8cf4232739d26330405e03a9be381bee763a83cdc0e3af4ec`,
WAV SHA-256 `488fbaa7fa7369965bef6cbc3afa9f621db6d8bb7aed5eb9441d731f2f743bf9`).
The growth is recorded as an observation and future investigation target; it
does not establish a cause or performance regression. Historical E4b 96-bar
conditions were not fully captured, and the E4c attempt stopped after more
than eight minutes while a background process was active. These runs are not
comparable enough to infer a regression.

MP1's post-change 32-bar Release render used the same fixture, Nix package,
machine, and large profile: 3,072,000 frames in 18.227 s wall time (17.875 s
user, 0.202 s system), with the same WAV SHA-256 as MP0. This single repeat
does not include a new max-RSS measurement and is a sanity comparison, not a
performance study. A standard-profile attempt was rejected by the existing
16,000,000 cumulative voice-node-frame limit before rendering, as expected.

MP1 adds Project `Pitch` variant `{"kind":"gm_percussion","value":38}` and
the typed `gm_percussion_note_number: u32` NoteField for a Sequence Voice's
`gm_percussion.note_number`. Existing fixed literal note numbers remain
supported. GM percussion numbers select Catalog entries 35–81 and never use
the Project Tuning. Nonzero Sequence transpose is rejected; zero is allowed.
The Early CLI still validates and renders through its existing bounded Reader,
per-Note Voice lowering, Preflight and AudioGraph path; this does not implement
the complete Project Reader/Validator or make every DSP Operation Project
available. See the `gm_percussion_sequence_project.json` practical fixture.
The fixture renders a 48 kHz mono PCM24, 96,000-frame output; its measured
peak is approximately full scale, RMS is `0.1380`, and its output WAV SHA-256
is `5fe1fa7e31640b0417b8de434823e6731b1a105ecb42a85cc509eda4f0c15b58`.
The Sequence Voice path was exercised for all 47 numbers, same-input output
was byte-identical, changing Velocity changed output, changing Note ID did not,
and invalid number/type/transpose paths failed before replacing an existing
output. Workspace tests, fmt, Clippy, portable WASM checks, and WASI smoke
execution passed for MP1.

MP2a and MP2b reuse existing DSP operations, typed presets, AudioGraph and
Preflight, adding only the Project parameter forms and lowering needed for
selected Operations. They do not imply an all-operation rollout. MP3a reuses
Rational musical time and Runtime TempoMap; MP3b reuses Sequence Instance
transforms and Control curves where compatible. MP4 lowers authoring sugar to
existing pitch/tuning and Mix Matrix/Gain semantics; Pan Law and mono pan vs
stereo balance need an explicit contract. At MP0, MP5 was a provisional
efficiency phase; profiling first, optimization only with evidence. Detailed acceptance
conditions and open design questions remain to be set before those stages are
implemented.

MP2a exposes Runtime `biquad`, `compressor`, and `limiter` in Early CLI
composition Graphs. It reuses the existing DSP operations, `AudioGraph`
typed Ports, `ControlSource`, Preflight dimensions, resource limits, and Render
Key behavior. Biquad and Compressor Control ports accept constant f64
`constant` bindings; curves and arbitrary Control-output bindings remain
unsupported. Compressor external sidechain is available when the structural
`external_sidechain` literal is true and the Audio `sidechain` Port is present.
Filter and dynamics parameters keep the Operation Catalog units and defaults.
All three operations preserve their input frame extent and output position;
Limiter remains sample-peak only, without a True Peak guarantee. The practical
`mp2a_effects_project.json` fixture composes the MP1 GM drum Sequence with
EQ, Compressor, and Limiter, rendering 96,000 frames of 48 kHz mono PCM24 and
is byte-identical on repeat. Against the unprocessed drum fixture, final
sample peak changes from -0.000001 dBFS (4 full-scale samples) to -1.709734
dBFS (0 full-scale samples), and RMS changes from -17.200054 to -19.899072
dBFS. PCM16 output was also rendered at the same frame extent. Existing
Runtime DSP tests remain the detailed filter, dynamics, stereo, lookahead, and
cache tests.
The MP2a Release render of the existing 32-bar Jazz Project took 18.12 s
and produced the exact MP0/MP1 WAV SHA-256 (`4f84198c...47fb3`); the fixture
and large Resource Profile were unchanged. This is one same-machine rerun, not
a performance conclusion. Maximum RSS was not collected in this run.

MP2b exposes the existing `delay`, `reverb`, and `fdn_reverb` Runtime DSP as
bounded Project Operations and adds explicit `audio_pad` for exact digital-zero
frames before an effect. Effects preserve their input extent; no automatic
gain compensation or tail extension is applied. The MP2b fixture renders
288,000 mono frames at 48 kHz through a 192,000-frame pre-effect pad, Delay,
Reverb, and FDN Reverb; repeated renders are byte-identical. Preflight checks
pad overflow and resource limits before DSP rendering. See `EARLY_CLI.md`,
`OPERATION_CATALOG.md`, and `examples/early_cli/mp2b_delay_reverb_project.json`
for parameter contracts and the runnable example.

Additional AI-assisted production feedback is recorded for later stages:
note-level Pan and a Render completion statistics summary are MP4 candidates;
section rendering and improved Render Cache reuse are MP5 candidates. Those
items are not part of MP2b. Explicit padding also cannot recover note release
audio already cut off by a Voice's render extent; automatic tail detection and
Voice tail continuation remain open design candidates.

MP2d adds the Early CLI's narrow one-shot placement path: Sequence `samples`
events identify an Audio Asset and rational beat onset; a `sample_renderer`
node expands those events through existing Sequence Instance/repeat timing,
resolves Project-relative PCM16/PCM24 WAV files in the native CLI, verifies an
optional SHA-256 against the same bytes it decodes, and supplies positioned
PCM to the existing graph Source/Mix path. Source rate must equal the Project
rate; only Mono and Stereo are accepted. Samples play to their full decoded
length and are never cropped by Note Gate or by the Sequence's logical length.
This is not general Project Asset resolution: arbitrary `audio_source` and
`asset_sampler` Project Nodes, resampling and a portable Asset Resolver remain
outside the Early CLI subset and are still future work. The generated
`examples/early_cli/one_shot/` fixture combines a locally generated
cymbal-like WAV with repeated GM drum notes. Path/hash verification, PCM
decoding, start-frame conversion and extent limits are covered by Preflight;
decoded PCM uses the existing One Shot Sampler with equal rates, full range
and linear interpolation, then the existing Mix behavior. General Asset
management remains deferred.

The 32-bar Jazz Release sanity render after MP2d used the same Project
(`39ea2c53b1f7aef1bd205085f5c357102d80c209c9cd4d4beb3e2a3f6fb24ad0`), Nix
Release package, large profile, NixOS/Linux 6.18.64 x86_64, Ryzen 9 5900X,
and 62 GiB host as the prior recorded comparison. It rendered 3,072,000 Stereo
frames in 18.238 s wall time (17.933 s user, 0.204 s system); the WAV SHA-256
remains the MP0 value `4f84198c26700403da0e654e787327372d0ff4968e82f800ed06a25fe0b47fb3`.
Max RSS and background load were not collected. Available historical times
are MP0 18.242 s, MP1 18.227 s, MP2a 18.12 s, MP2c 18.110 s, and MP2d
18.238 s; MP2b timing is not recorded in the checked-in report. These are
single runs and do not establish a performance change or regression. The
MP2b completion report recorded 18.220 s for its 32-bar Release render using
the same Jazz fixture and large profile.

MP2c adds a Project-facing `oscillator` Operation for Triangle, Square,
Sawtooth, and Pulse, plus the existing seeded `noise` Runtime Source in the
bounded Early CLI. It reuses the typed Project Voice/NoteField bindings,
Preflight dimensions, Resource Profile, Runtime AudioGraph, Render Key and
Q4.28 samples. Basic waves use an integer phase accumulator with a
Q32.32-Hz-rounded frequency increment; the operation is Pure. These waves are
band-unlimited and may alias. Existing `sine` and preset implementations are
unchanged. The short
`examples/early_cli/mp2c_basic_oscillator_chiptune.json` fixture demonstrates a
Triangle bass, Pulse lead, GM percussion, overlap and Sequence repeat. Native
and WASI smoke checks share exact raw-sample vectors; browser WASM remains a
portable-crate compile check rather than a CLI execution target.

MP3a connects existing Project `TempoMapDefinition`/`TempoChange` values to
the Runtime's exact Rational piecewise-constant `TempoMap`. The Early CLI
Reader accepts positive Rational BPM values and strictly ascending absolute
beat changes; it rejects duplicates, reversed changes and unresolved or
unsupported map selections. Note start, Duration end, Gate end, Sequence
Instance expansion and MP2d Sample onsets share one lowered map and map each
absolute endpoint with the existing nearest-even `frame_at()` conversion.
Tempo changes do not affect Sample playback rate or length, and second/frame
DSP parameters keep their units. The runnable
`examples/early_cli/tempo_map_one_shot_project.json` demonstrates a faster
middle and stepped ritardando with GM drums and a hashed Sample. CLI
integration tests cover cross-change notes and samples, Rational changes,
preflight/render extents, strict invalid-map rejection and deterministic
output. The shipped sample Project preflights and renders 464,000 Mono frames;
its WAV SHA-256 is `926ee6ec43b9fe8688cc49d733edea7c546556a0eded0846ea43f4d8c369b457`,
Peak is -3.51396251 dBFS, RMS is -24.33324032 dBFS, and full-scale count is
zero. Its 16-beat boundaries are frames 0, 96,000, 176,000, 296,000, 368,000
and 464,000; all eight 9,600-frame Samples start at the expected tempo-mapped
positions. The final-code Nix Release render of the unchanged 32-bar Jazz
fixture took 18.154 s and retained the MP0 WAV SHA-256
`4f84198c26700403da0e654e787327372d0ff4968e82f800ed06a25fe0b47fb3`. The
MP2a–MP3a 32-bar observations are MP2a 18.12 s, MP2b 18.220 s, MP2c 18.110 s,
MP2d 18.238 s, and MP3a 18.154 s. Each is a single observation, not evidence
of performance change. The MP2d completion report separately recorded
18.335 s; that original observation and the later MP3a comparison's 18.238 s
are both retained as separate runs, with no basis to replace one with the
other.

MP3b adds the optional Sequence Instance fields `swing` and
`amplitude_ramp`. Swing uses exact Rational piecewise-linear eighth- or
sixteenth-note pairing (`ratio` in [1/2, 1)), applied after repeat/time-scale
expansion and before Tempo Map frame conversion. Note starts, Duration/Gate
endpoints and Sample onsets share the map; nested non-straight Swing is
rejected. The amplitude ramp is a finite linear multiplier over the full
repeated instance span, sampled at each swung Note or Sample onset and
composed with the existing amplitude scaling. It changes neither Note Gate
nor Sample playback length. Preflight and render use the same expansion path.
The runnable `examples/early_cli/mp3b_swing_amplitude_ramp_project.json`
combines swung GM drums and hashed cymbal samples with a crescendo and stepped
Tempo Map; CLI tests verify exact Rational positions, unchanged straight
output, repeat-wide ramp values, deterministic output and output-file
protection. Its Nix Release WAV is 464,000 Mono PCM24 frames, SHA-256
`9de3539c0f02abdd200e3eb1a858ecc7bccc2960bae721e39ef38a7da520f346`, with
Peak -5.11932923 dBFS, RMS -28.75619824 dBFS and zero full-scale samples. The
unchanged 32-bar Jazz Nix Release render took 18.261 s and retained WAV
SHA-256 `4f84198c26700403da0e654e787327372d0ff4968e82f800ed06a25fe0b47fb3`.
That is one observation, not evidence of a performance change. MP3 overall is
complete. Continuous Tempo Ramp, Humanize, automation envelopes and nested
non-straight Swing remain unsupported.

MP4a's unchanged 32-bar Jazz Release render used the same Project and Nix
Release CLI, took 18.275 s, and produced the same WAV SHA-256
`4f84198c26700403da0e654e787327372d0ff4968e82f800ed06a25fe0b47fb3`.
The MP3b record was 18.261 s. These are separate wall-time observations; no
performance change is inferred. The MP4a sample output was 115,200 stereo
frames at 48 kHz. PCM24 WAV SHA-256
`197d4534321271f1c2c824ba23100f012dfa6cd824308878ff6c5a0e7aad7c71`, Peak
-20.99755450 dBFS, RMS -25.06883985 dBFS, no full-scale samples, and
L/R correlation 1.0. PCM16 WAV SHA-256
`1e64218764df2ab2a434b16c1ad9efbc648ae0d5e5de7fcde3ffd286261b207a`.

MP4b adds optional Note `pan` in `[-1, 1]` and uses the existing explicit
Sequence Renderer `output_channels` setting. A mono Voice is routed per Note
through the shared MP4a `mono_pan_matrix`; its Q4.28 coefficients feed the
existing i128-accumulating `mix()`. Mono output with no authored Pan retains
the prior mix path; Pan with mono output fails validation. Explicit stereo
output accepts Mono Voices with equal-power positioning. The bounded Early
CLI Voice subset does not accept Stereo Voice Graph outputs. No automatic GM
Drum panning is added. One-shot Sample placements remain unpanned because
they use a separate event model/renderer.
The `mp4b_stereo_drum_kit.json` example renders 138,000 stereo frames at
48 kHz, PCM24, SHA-256
`a66249e1e3df97794fd8a15b2e7fa8d5a5c09ec9394c0508110a6c4bbc96b89a`, with
measured WAV statistics recorded in `EARLY_CLI.md`. The integration test checks
deterministic output, centered left/right equality, hard-left channel silence,
different positioned channels,
range/type errors, and Pan rejection on a Mono Renderer. Preflight carries the
configured output channels into graph dimensions so the Stereo accumulation
buffer is included in channel-frame estimates; no Voice synthesis occurs
during validation.
The bounded Early CLI Sequence renderer does not currently use RenderKey or
RenderCache; Pan changes the final composition inputs without changing the
generated Voice audio. No cache behavior or Runtime key contract changed.

The unchanged 32-bar Jazz fixture was rendered once with the Nix Release CLI
and large profile. It took 18.477 s wall time, produced 3,072,000 stereo
frames, and retained the established WAV SHA-256
`4f84198c26700403da0e654e787327372d0ff4968e82f800ed06a25fe0b47fb3`.
Project SHA-256 remains
`39ea2c53b1f7aef1bd205085f5c357102d80c209c9cd4d4beb3e2a3f6fb24ad0`.
Max RSS and concurrent background load were not measured. This is a single
render-time observation (build time excluded) and is not evidence of a
performance change. Historical MP0–MP4a single observations were 18.242 s,
18.227 s, 18.12 s (MP2a), 18.220 s (MP2b), 18.110 s (MP2c), 18.238 s
(MP2d comparison), 18.154 s (MP3a), 18.261 s (MP3b), and 18.275 s (MP4a).
MP2d's original 18.335 s report remains a separate measurement.

MP4b completes the planned MP4 work and the Early CLI roadmap. Complete
parameter-level structured output for every supported `operations info`
entry remains an improvement candidate. MP5 was deferred at MP4b. Note/Sample
automation, Stereo Voice panning, Sample Pan, and broad Operation Registry
coverage remain outside MP4b. H.3g.8b.2 Step 3 remains unstarted;
F-H3G8A-01 remains Open; H.3g, H.3, and M5.1 remain incomplete.
Operation inspection exposes only the 19 currently supported Early CLI
Project operations; the broader Runtime catalog remains separate.

MP5 profiling found that `functone-dsp::mix()` scanned every positioned input
for every frame in the union output range, including long stretches where that
input was silent. Sequence rendering also copied each generated Note buffer
and built a full-length silence buffer before a second Mix. `mix()` now visits
only input/range overlaps in fixed 2,048-frame blocks while preserving input
and channel accumulation order, i128 Q4.28 accumulation, and one final
ties-to-even quantization/saturation per output sample. The Sequence renderer
directly mixes into its required logical output extent and moves un-enveloped
Voice buffers instead of cloning them. The established 32-bar PCM24 WAV SHA is
unchanged.

The same 32-bar Project SHA
`39ea2c53b1f7aef1bd205085f5c357102d80c209c9cd4d4beb3e2a3f6fb24ad0` rendered
in 19.113 s wall / 18.484 s user / 0.315 s system before the changes and
10.701 s wall / 10.134 s user / 0.437 s system after them. Both runs
produced 3,072,000 stereo frames and WAV SHA
`4f84198c26700403da0e654e787327372d0ff4968e82f800ed06a25fe0b47fb3`.
The before/after are single observations on the same host and command path;
background load was not sampled. A 20 ms `/proc` RSS sampler measured a 32-bar
peak of 245,672 KiB after the change; MP0 reported 272,952 KiB using a
different measurement method. Cache Hit/Miss counts were not applicable or
instrumented: the Early CLI Sequence path still does not use RenderKey or
RenderCache, and MP5 did not add a Voice Cache.

For a 96-bar check, a temporary Project was constructed by repeating the
checked-in 32-bar section sequence twice. Its Project SHA is
`e533c0a0ca0f28ecb2e305477b9f86ef275d8895f15e2c95746f5e400b026ae7`; it is
not the historical MP0 temporary Project. Preflight found 2,496 Notes,
9,213,600 output frames, 55,257,600 renderer frames, 70,502,400 Voice Graph
node-frames, and 92,112,000 intermediate channel-frames. Render took 31.908 s
wall and sampled peak RSS was 725,380 KiB. WAV SHA is
`280c16a0a9768f38b8b2fd2138b87add8c0274e1d8074a02368fe60c6a04a938`. The MP0
96-bar Project and output differ, so these numbers are not a before/after
performance comparison. The similar RSS indicates that full composition
buffers still dominate long-song memory; no cause beyond the observed buffer
sizes is asserted.

`functone render --range START:END` accepts exact decimal seconds (`45s`) or
integer frames (`2160000f`) and treats the result as `[START, END)`. Seconds
convert to frames by exact decimal arithmetic and nearest-even rounding. Exact
Range uses full render then crop, preserving PCM but not reducing render work.
`--preview` is the performance path: it skips non-overlapping Notes, renders
overlapping Notes from their authored onset, and limits placed output to the
selected interval. Sample PCM is still decoded and each overlapping one-shot
is currently synthesized in full before Mix crops it. Composition stateful
Effects start with empty history at the preview boundary; composition Reverse
is rejected because it depends on future input. Preview is not guaranteed to
match a Full Render slice. Resource preflight remains conservative and checks
the complete Project; the result WAV is limited to the selected frame range.
Range tests verify frame count, sample/Note overlap, Exact PCM slicing, and
existing-output protection. MP5 does not implement Persistent or in-memory
Voice Cache, stage timers, streaming, or a dependency-range/checkpoint system.

### Reclassification of the former H/M5 plan

- Completed H.1, H.2, and completed H.3 model increments remain completed as
  recorded. H.3g.8b.2 Step 2 remains implemented; Step 3 is not started and
  does not block E1. F-H3G8A-01 remains Open pending the detailed allocation
  verification that belongs to that work; neither blocks E1/E2.
- Remaining H.3 model integration, full Reader/Serializer, broad validation,
  Schema generation, complete Catalog execution mappings, Target/Export
  integration, and project-wide runtime lowering are no longer a serial gate
  to first sound. E1 implements only the smallest required Project projection,
  strict subset reader, Sine validation/lowering, and CLI render path.
- H.4–H.9 and M5.2+ are paused as roadmap workstreams. Their useful parts may
  be pulled into E2–E4 when required by supported user workflows; unrelated
  persistence, asset hosting, browser execution, and broad schema work remain
  deferred rather than automatically moved immediately after E4.
- The previous “Later milestones” and M5.1/H breakdown below preserve the
  original technical plan and progress history. Where their old sequencing
  conflicts with E0, the E-series priority above is authoritative.

## AI-native authoring roadmap (approved after MP5)

AI0 prepares the existing offline CLI for AI-assisted music authoring; it adds
no Runtime or DSP feature. AI0 is complete with a real CLI inventory, concise
authoring guides, a sample song-repository instruction, and the new
[`examples/ai0_trial`](../examples/ai0_trial) 16-bar trial Project and record.
The trial stayed within the standard profile after reducing an initial
four-renderer arrangement that exceeded the intermediate channel-frame
budget. Its Preview was useful for iteration; effect history resets at the
Preview boundary as documented by the CLI.

| Stage | Scope | Relative size | Status |
|---|---|---:|---|
| AI0 | Bootstrap, CLI inventory, AI authoring guides and baseline trial | S | Complete |
| AI1a | Operation and Preset Discovery for the implemented Early CLI subset | M | Complete |
| AI1b | Project Format Discovery and bounded schema/examples | M | Complete |
| AI1c | Authoring Integration | S | Complete |
| AI2a | Structured Diagnostics for Early CLI validation | M–L | Complete |
| AI2b | Resource Diagnostics and Render Summary | M | Complete |
| AI2c | Self-correction Integration | S | Complete |
| AI3a | Project Structure Inspection (read-only definitions and direct references) | M | Complete |
| AI3b | Musical Timeline Inspection and occurrence/range queries | M–L | Complete |
| AI3c | Semantic Project Editing and safe localized changes | L | Complete |
| AI3d | Editing Integration | S | Complete |
| AI4a | Time-domain WAV Analysis | M | Complete |
| AI4b.1 | FFT and Band Energy | M | Complete |
| AI4b.2 | Spectral Features and Temporal Spectrum | S–M | Complete |
| AI4b.3 | Loudness and True Peak | M | Complete |
| AI4c.1 | DAG Node Output Render | M–L | Complete |
| AI4c.2 | Stem Semantics and Multi-output Render | M | Complete |
| AI4c.3 | Stem Manifest and Analysis | S–M | Complete |
| AI4d | Analysis-driven Editing | S–M | Complete |
| AI4 | Audio Analysis & Stems | M–L | Complete |
| AI5a | Performance Baseline & Profiling | M | Complete |
| AI5b.1 | Phase Profiling & Reuse Survey | M | Complete |
| AI5b.2 | Uncached Input Hash Elimination | S | Complete |
| AI5b.3 | GM Source Runtime Reuse | M–L | Complete |
| AI5b | In-process Efficiency | M–L | Complete |
| AI5c | Scaling & Cache Decision | M–L | Complete |
| AI5d | Persistent Render Cache | L | Deferred / Not implemented |
| AI5e | Bounded WAV Range Decode | M | Complete |
| AI5f | Iterative Workflow Verification | M | Complete |
| AI6a.1 | Independent Authoring Trial Preparation | M | Complete |
| AI6a.2 | Independent Authoring Trials | M | Complete (3 originals, 2 revisions) |
| AI6a.3a | T01/T02 Technical Investigation | S–M | Complete |
| AI6a.3b | T03 Technical Investigation | S–M | Complete |
| AI6a.3c | Integrated Review and Findings | S–M | Complete |
| AI6a.3 | Review and Findings | S–M | Complete |
| AI6a | Independent AI Authoring Trial | M–L | Complete (baseline evaluation; findings may remain open) |
| AI6b.1 | Authoring Guidance | S–M | Complete |
| AI6b.2a | Frame Extent Investigation and Design | S–M | Complete |
| AI6b.2b | GM Percussion Envelope Implementation | M | Complete |
| AI6b.2c | Integration Verification and Guidance | S–M | Complete |
| AI6b.2d | Note-Level Envelope Override Design | M | Conditional / Not started |
| AI6b.2 | Voice Envelope Consistency | M | Complete |
| AI6b.3a | Resource Accounting & Buffer Lifetime Audit | S–M | Complete |
| AI6b.3b | Scaling & Memory Benchmark | M–L | Complete |
| AI6b.3c | Resource Architecture Decision | S–M | Complete |
| AI6b.3 | Resource & Memory Investigation | M–L | Complete |
| AI6b.4a | Runtime DAG Last-Consumer Output Release | S–M | Complete / Adopted |
| AI6b.4b | Mix Input Deep-Copy Reduction | M | Complete / Adopted |
| AI6b.4c | Native Authoring Profile Calibration | M–L | Complete / Adopted |
| AI6b.4 | Resource Improvements | M–L | Complete |
| AI6b.5 | GM Reference Measurements | S–M | Complete |
| AI6b.6 | Workflow Verification | S–M | Complete |
| AI6b | Usability & Workflow Improvements | M–L | Complete |
| AI6c.1 | Public Install Path Verification | S–M | Complete |
| AI6c.2 | Distribution Artifact & CI | M–L | Complete |
| AI6c.3 | Release Candidate Decision & Publication | M | Complete / Published |
| AI6c | Distribution & Discovery | M–L | Complete |
| AI6d.1 | Generator-driven Song Handoff Example | S–M | Complete |
| AI6d.2 | Python Helper & Render Manifest Decision | S–M | Complete; both deferred |
| AI6d.3 | Handoff Workflow Integration Verification | S–M | Complete |
| AI6d | Agent Integration & Artifact Delivery | M–L | Complete |
| AI6e | Independent Acceptance Trial | M | Complete |
| AI6f | Final Review & Next Roadmap | S–M | Complete |
| AI6 | AI authoring integration and delivery, evidence-led | L | Complete |
| AI7a | Existing-song independent revision and Release reproducibility | M | Complete; one-listener blind impression is supplementary and further listening is optional |
| AI7b | Long-form multi-output Stem resource investigation | M–L | Complete for measured Early CLI scope; exact supported Preflight rejects the first over-cap multi-root request before Runtime rendering; six outputs use two requests |
| AI7 | Evidence-led next authoring evaluation | TBD | Complete for the AI7a/AI7b scope documented below |

AI5 is complete for the bounded Early CLI scope. AI5d Persistent Render Cache
remains Deferred and is not required for AI5 completion. AI6a.1–AI6a.3c
completed the initial baseline evaluation: three independent original-song
attempts and two revisions were submitted and technically reviewed. AI6a is
Complete as an evaluation phase, not as a claim that every finding is fixed.
Detailed submissions, listening notes, and finding evidence remain in the
private Trial Kit outside this repository. The small, single-platform sample
does not support model rankings or statistical generalization. AI6b.1
Authoring Guidance and all three AI6b.2 sub-stages are complete;
AI6b.3a audited accounting and lifetimes, AI6b.3b completed bounded Release
measurements, and AI6b.3c selected a conditional architecture direction
without changing Production or limits. AI6b.4a adopted Runtime DAG
last-consumer output release after byte-identical T03 Final results showed a
repeatable Peak RSS reduction. The benefit was absent in multi-root cached
T03 and 192-second Jazz, so this result does not establish a general live-set
reduction. AI6b.4b adopted borrowed Graph Mix inputs after byte-identical
T03, Jazz, and branching-graph renders showed repeatable Peak RSS reductions;
the multi-root cache path showed only a small gain. AI6b.4c calibrated and
adopted the explicit finite Native-only `native_authoring` Profile. It changes
only `intermediate_channel_frames` (512,000,000 versus large's unchanged
128,000,000); other profile and independent input, output, Asset, Stem, and
Analysis protections remain. The measured T03 repeat3 full render (about 195
seconds actual) and 320-second repetitive Jazz fixture passed. T03 repeat5
remains blocked by the unchanged cumulative Voice Graph frame cap, and long
multi-root Stems remain limited by the selected-root channel-frame cap. One
host's RSS does not establish general RAM requirements or duration guarantees.
AI6b.4 is complete. AI6b.5 measured six representative GM Source presets and
reproduced a 23.435 dB Program 5/29 relative RMS gap under a matched single-
note condition. The historical private Node Tap absolute values differ by
about 6.02 dB from the direct Source probe, so the two scopes remain separate;
no global gain correction is proposed. AI6b.6 completed a development-team
empty-Song-Directory workflow using public Instrument/Percussion Envelope
Examples, matched GM Node Taps, a managed part-Gain edit, and repeat-render
hash verification. It also verified that one ~195-second T03-shaped Project
fails `large` at the unchanged `intermediate_channel_frames` cap but validates
and Full-renders under `native_authoring`; the six-root Stem request remains
blocked by its independent selected-root cap. The same-host measurements are
bounded evidence, not listening or independent acceptance. Detailed workflow,
finding dispositions, and checks are recorded in
[`AI6B6_COMPLETION.md`](AI6B6_COMPLETION.md). AI6b is complete. AI6c.1
verified a baseline-pinned GitHub Flake build and Cargo Git install on the
available NixOS x86_64 host, then ran the same public Example workflow through
both. Rendered WAVs matched although executable hashes differed. It also
corrected an invalid Cargo `--package` example in the README and Quickstart.
AI6c.1 added no Release artifact or CI; its source-install result is in
[`AI6C1_COMPLETION.md`](AI6C1_COMPLETION.md). AI6c.2 added public canonical
WAV/Stem checks and a tested static x86_64 Linux CI artifact; the exact
artifact passed on Ubuntu 22.04 and NixOS 27.05. It did not publish a tag or
Release. See [`AI6C2_COMPLETION.md`](AI6C2_COMPLETION.md). AI6c.3 published
Functone 0.1.0 for Linux x86_64 musl and verified the public archive download
and checksum. Its release record is in
[`AI6C3_COMPLETION.md`](AI6C3_COMPLETION.md). AI6c is complete. AI6d.1
completed a public deterministic Generator-driven handoff package,
verified with the published v0.1.0 CLI through direct-JSON and regenerated-JSON
routes. The package and results are in
[`AI6D1_COMPLETION.md`](AI6D1_COMPLETION.md). AI6d.2 compared a versioned
generator handoff and found README plus
SHA256SUMS adequate for a small package. A supported Python Helper/SDK and a
generic Render/Handoff Manifest schema are deferred because repeated
boilerplate has not yet demonstrated a stable shared API or enough delivery
automation demand. Existing CLI Render reports and AI4c Stem/Analysis
Manifests remain scoped to their current contracts. See
[`AI6D2_COMPLETION.md`](AI6D2_COMPLETION.md). AI6d.3 verified both
generator-included and Project-only revision handoffs with the public v0.1.0
CLI and completed the bounded AI6d scope. The exact
operator edit and expected outputs remain outside the public candidate
materials. See [`AI6D3_COMPLETION.md`](AI6D3_COMPLETION.md). AI6d is complete.
AI6e completed two fresh-session acceptance trials: one new-song task from the
public repository and one generator-free Project handoff/edit. Both submitted
Projects validated and rendered with the published v0.1.0 CLI in isolated
copies; the handoff revision preserved its original and reproduced on repeat.
The trials shared a NixOS x86_64 host and the same reported model family, so the
small sample supports workflow observations only, not model or platform
generalization. One handoff request named a chord part absent from its input;
this was recorded as a task/input mismatch. Neither submission received human
listening scores, so musical acceptance remains unevaluated. Detailed prompts,
submissions, hashes and operator evidence remain outside this repository. See
[`AI6E_COMPLETION.md`](AI6E_COMPLETION.md). AI6e is complete. AI6f reviewed
the adopted changes, distribution evidence, remaining constraints and the
two acceptance trials; it records two bounded next-work candidates without
starting them. AI6a–AI6f and AI6 are complete for the selected Early CLI
integration scope. This does not close AI5d, M5.1, H.3, or H.3g.8b.2 Step 3.
The operator kit is not provided to a first-time authoring AI before its
initial task. See [`AI6F_COMPLETION.md`](AI6F_COMPLETION.md). The records are in
[`AI6B4A_COMPLETION.md`](AI6B4A_COMPLETION.md),
[`AI6B4B_COMPLETION.md`](AI6B4B_COMPLETION.md),
[`AI6B4C_COMPLETION.md`](AI6B4C_COMPLETION.md), and
[`AI6B5_COMPLETION.md`](AI6B5_COMPLETION.md).

| AI6 stage | Purpose and scope | Depends on | Relative size | Completion condition |
|---|---|---|---:|---|
| AI6a.1 Trial Preparation | Freeze public baseline; prepare protocol, prompts, evaluation forms and evidence templates outside Engine Repository | AI5 complete | M | Protocol supports independent Profile A/B sessions; templates and isolation rules checked; no trial claimed |
| AI6a.2 Independent Authoring Trials | Run independent original-song trials and revise successful work | AI6a.1 | M | Initial minimum of three original projects and two revisions submitted; conditions, evidence gaps and limits recorded |
| AI6a.3a T01/T02 Technical Investigation | Reproduce and technically inspect the first two trial submissions without changing Production behavior | AI6a.2 submissions | S–M | Reproduction, artifacts and technical observations recorded privately; no Production fix implied |
| AI6a.3b T03 Technical Investigation | Reproduce and technically inspect T03 audio, graph, effects, timing and resources without changing Production behavior | AI6a.2 submissions | S–M | Reproduction and technical observations recorded privately; no Production fix implied |
| AI6a.3c Integrated Review and Findings | Compare trial evidence, separate product issues from authoring/environment factors, and prioritize findings | AI6a.2, AI6a.3a–AI6a.3b | S–M | Evidence-backed findings and gaps reviewed; AI6a decision recorded |
| AI6a.3 Review and Findings | Integrate authoring reports, technical reproductions, listening notes and evidence gaps; classify findings | AI6a.2, AI6a.3a–AI6a.3c | S–M | Integrated baseline, findings and AI6a decision recorded without requiring fixes |
| AI6a Independent AI Authoring Trial | Assess current Early CLI discovery, authoring, delivery and revision | AI5 complete; AI6a.1–AI6a.3 | M–L | Initial trial sample and review complete; limits recorded; not a claim that all findings are resolved |
| AI6b.1 Authoring Guidance | Improve first-use Discovery, Generator/Project source-of-truth advice, GM Instrument Envelope use, GM Percussion constraints and Resource planning guidance | AI6a | S–M | Current command paths and a valid GM Instrument Envelope Example are verified; guide distinguishes work estimates from memory and records unresolved constraints |
| AI6b.2a Frame Extent Investigation and Design | Trace paired envelope, Gate, generated Voice frames and output extent; characterize all GM Percussion source extents; compare compatibility and Note-level Release designs | AI6a; AI6b.1 | S–M | Frame contracts, reproduction evidence, recommendation and regression plan recorded without Production edits |
| AI6b.2b GM Percussion Envelope Implementation | Extend only the safely Gate-following GM Percussion source path for explicit paired envelopes, or revise scope if source-prefix evidence requires it | AI6b.2a | M | Paired envelope works; envelope-free, unrelated mismatch, invalid input, Resource and cache contracts pass |
| AI6b.2c Integration Verification and Guidance | Verify real-project behavior, resource accounting, cache reuse, ranges, a runnable Example and authoring guidance after implementation | AI6b.2b | S–M | Real-project and Example renders, cache/envelope independence, Release ranges and Resource boundaries are checked; limitations are documented |
| AI6b.2d Note-Level Envelope Override Design | Conditional evaluation of per-Note envelope defaults/overrides across shared Sequence and Instance semantics | AI6b.2c plus further authoring evidence | M | Proceed only if evidence justifies it; define Reader/Edit/Preflight/identity semantics before any implementation |
| AI6b.3a Resource Accounting & Buffer Lifetime Audit | Explain current Resource formulas, ownership, copies, cache retention and release points; validate formulas with small CLI probes | AI5c; AI6a findings | S–M | Implementation-grounded registry and lifetime audit; small plan/render probes; no Production or limit changes |
| AI6b.3b Scaling & Memory Benchmark | Measure selected chains, branching, multi-root, Samples and real Projects against planned work and Child Peak RSS | AI6b.3a; AI5a/5b.1/5c harnesses | M–L | Reproducible bounded measurements identify or rule out material bottlenecks; no limit bypass |
| AI6b.3c Resource Architecture Decision | Compare current Profiles, an additive explicit finite Native-oriented authoring Profile, measured live-set work, last-use output release, Mix copy reduction and disk Freeze | AI6b.3b | S–M | Decision and conditional AI6b.4 order documented; preserve `standard`/`large`, separate measured/estimated quantities and deferred states |
| AI6b.4a Runtime DAG Last-Consumer Output Release | Release the evaluator's Node output bundle after every reachable Input edge has completed successfully | AI6b.3c | S–M | Keep only if representative workload measurements show repeatable RSS benefit with byte-identical output and no practical time regression; preserve Cache-owned and requested-root outputs |
| AI6b.4b Mix Input Deep-Copy Reduction | Borrow immutable Graph Mix inputs through the existing positioned-buffer mixer | AI6b.4a | M | Byte-identical outputs, unchanged Resource/Cache contracts, and repeatable RSS or time gain on synthetic and representative real workloads; otherwise record no-change |
| AI6b.4c Native Authoring Profile Calibration | Calibrate and, if justified, add an explicit finite Native-only Profile while preserving independent Resource caps | AI6b.3c; AI6b.4a/4b evidence | M–L | Compare long-form plans/renders and multi-root behavior; adopt only bounded limits supported by complete plans, repeated child measurements, output identity and unchanged standard/large behavior; make no unsupported general RAM guarantee |
| AI6b.4 Resource Improvements | Adopt only evidence-backed, separately measured resource changes | AI6b.3c | M–L | Last-use release, borrowed Graph Mix, and finite Native profile adopted with isolated evidence; standard/large and independent caps preserved; long T03 and multi-root Stem limits documented |
| AI6b.5 GM Reference Measurements | Measure representative GM preset levels/timbres and decide whether reference guidance is useful | AI6a; AI6b.1 | S–M | Conditions and limits documented; no global gain correction implied |
| AI6b.6 Workflow Verification | Recheck selected findings and author workflows after chosen AI6b changes | AI6b selected work | S–M | Targeted findings reproduced or closed with evidence |
| AI6b Usability & Workflow Improvements | Select and address evidence-backed authoring/discovery/resource issues | AI6a | M–L | Each chosen finding fixed or deferred with verification; optional SDK/Helper work justified separately |
| AI6c.1 Public Install Path Verification | Fetch one public source revision through the GitHub Flake and Cargo Git paths; verify Discovery through first render | AI6b | S–M | Both paths work on the available host or blockers are recorded; source revision, toolchain, Profiles and output identity are compared |
| AI6c.2 Distribution Artifact & CI | Add public canonical audio/Stem checks and evaluate a Linux x86_64 CI artifact across tested hosts | AI6c.1 | M–L | Locked artifact and canonical checks pass; exact artifact checksum, discovery/render workflow and tested host scope are recorded; no Release required |
| AI6c.3 Release Candidate Decision & Publication | Resolve licensing/version/support policy and decide whether to publish a candidate artifact | AI6c.2 | M | Publish only if legal metadata, artifact integrity and intended compatibility claims are approved; tags and Releases remain optional decisions |
| AI6c Distribution & Discovery | Evaluate Linux/Nix, source and binary acquisition, CI, versions and compatibility | AI6a; informed by AI6b | M–L | Distribution choice tested and documented; no all-platform binary obligation |
| AI6d.1 Generator-driven Song Handoff Example | Provide a portable package with a deterministic generator, generated Project and replay/provenance instructions; verify direct-Project and generator paths using the published CLI | AI6c | S–M | Both paths validate and render on a clean copy with matching Project/WAV hashes and no Engine checkout or external Python dependency |
| AI6d.2 Python Helper & Render Manifest Decision | Compare repeated generator code and versioned handoff metadata; decide whether supported helper or generic manifest is justified | AI6d.1; AI6a findings | S–M | Decision backed by a revision handoff; existing Stem/Analysis Manifest scope and manual mismatch detection evaluated |
| AI6d.3 Handoff Workflow Integration Verification | Verify generator-included reproducibility and generator-free Project revision with release CLI; prepare candidate/operator evidence boundary | AI6d.1–AI6d.2 | S–M | Both handoff modes validate/render from isolated directories; original revision is preserved, edited Project rerenders reproducibly, and AI6e materials contain no operator answer key |
| AI6d Agent Integration & Artifact Delivery | Evaluate Generator-driven workflows, Python helper demand, song AGENTS, Render Manifest and artifact delivery; consider Skill/Adapter/MCP only if evidence warrants | AI6a–AI6d.3 evidence | M–L | Narrow integration and delivery plan validated; optional technologies are not requirements |
| AI6e Independent Acceptance Trial | Test selected AI6b–AI6d changes with fresh agents; include generator-free existing-Project handoff/edit as a candidate | Selected AI6b–AI6d work | M | Independent reproduction, editing and delivery evidence with limitations recorded |
| AI6f Final Review & Next Roadmap | Review acceptance evidence and unresolved findings, then select the next roadmap | AI6e | S–M | AI6 decision and follow-on scope recorded |
| AI6 overall | Evidence-led AI authoring integration, distribution and delivery | AI6a–AI6f | L | Selected AI6 scope is accepted with independent evidence, explicit limitations and no unverified capability claims |

## AI6 final review and proposed next work

AI6 is complete for the selected Early CLI scope. The next work is not
committed as implementation requirements. Prioritize only these evidence-led
candidates:

| Order | Candidate | User benefit and existing substitute | Size / entry condition |
|---|---|---|---|
| 1 | Long-form multi-output Stem resource investigation (AI7b) | Complete for the measured Early CLI scope: exact Sequence Composition Preflight rejects the first selected-root cap crossing before Runtime rendering; the existing caps and split workflow remain. | Complete; evidence and remaining limitations are in [`AI7B_LONGFORM_STEMS.md`](AI7B_LONGFORM_STEMS.md) and [`AI7B_SPLIT_STEMS.md`](AI7B_SPLIT_STEMS.md). |

Defer other feature proposals until acceptance work shows repeated user need:

- **Python Helper/SDK:** self-contained Python generators and ordinary Project
  JSON work today. Reconsider only if independent song repositories repeat the
  same serialization work and show concrete authoring or maintenance cost.
- **Generic handoff Manifest:** README, SHA256SUMS and existing Render, Stem
  and Analysis reports cover tested handoffs. Reconsider when a receiving tool
  needs machine-readable records across many artifact types.
- **MIDI interchange:** MP6a/MP6b/MP6c provide bounded Format 0/1 import and
  Format 1 export for Early CLI Sequence Projects. Full MIDI controller,
  automation, MPE and arbitrary audio-graph round-trip remain unsupported.
- **Visualization and expanded performance-expression controls:** current
  Inspection/Timeline reports and Note amplitude, Gate, Pan, Swing, Tempo Map
  and Voice Envelope controls cover bounded workflows. Reconsider specific
  additions only from repeated navigation or expression findings; no GUI or
  new DSP is implied.
- **Freeze and broader persistent rendering:** AI8a now provides an explicit,
  bounded cache for eligible Sequence Renderer outputs. Persistent caching for
  all DAG Nodes, Final Outputs, Freeze and broader incremental invalidation
  remain separate candidates. AI5d remains Deferred as an overall milestone.
- **M5.1 / H.3 / allocation verification:** these remain incomplete or
  deferred and are not prerequisites for this Early CLI scope. Resume only
  against a separately approved serialization or allocation objective.

The final review and evidence boundaries are in
[`AI6F_COMPLETION.md`](AI6F_COMPLETION.md).

AI7a is **Complete** based on the selected public-Project independent revision
and reproducibility with the v0.1.0 Release. One blind listener's impression
(revision bass slightly louder, difference barely noticeable, no balance
concern) is supplementary evidence; future listening is optional. This is not
a general audio-quality claim. See [`AI7A_STATUS.md`](AI7A_STATUS.md).

AI7b is **Complete** for its measured Early CLI scope. On the ~195-second
fixture, Composition Preflight now rejects a request at the first selected
Root that exceeds the existing aggregate channel-frame cap; 4- and 6-root
requests report 73,405,184 / 64,000,000 before Runtime rendering and publish no
artifacts. The successful 3-root prefix and two-group split retain byte-equal
per-Root WAVs. The six outputs are produced as two requests in original order:
Roots 1–3, then Roots 4–6. Range and non-Composition paths retain their
Runtime-time check. No cap changed; split group 2's high observed RSS and the
single-request WAV size cap remain constraints. AI7 is **Complete** for this
measured scope, based on AI7a's independent revision and Release reproduction
and AI7b's long-form Stem measurements and early refusal. This is not a claim
that unrestricted multi-Stem rendering is supported. See
[`AI7B_LONGFORM_STEMS.md`](AI7B_LONGFORM_STEMS.md) and
[`AI7B_SPLIT_STEMS.md`](AI7B_SPLIT_STEMS.md).

AI6b.1 is complete as a documentation, Example, and workflow-verification
milestone. AI6b.2a documented the Gate/Voice extent asymmetry and AI6b.2b
implemented its narrow GM Percussion counterpart to the existing
Gate-following source extension. Envelope-free output, strict mismatch checks,
Resource planning and source cache identity remain intact. AI6b.2c verified
the behavior with derived real-song Projects, Release Range crops, Resource
boundary checks, cache profiling, and a runnable percussion Example. The
comparison audio and trial-specific analysis remain outside this repository.
Note-level Release Override is a conditional design question after 2b/2c,
not part of the percussion fix. The former Local-first AI adapter, Render
Manifest, Artifact Delivery and end-to-end trial items were evaluated across
AI6d/AI6e; they did not mandate a new protocol, particular JSON shape, MCP
Server, Skill, API, Python SDK, new sound source or Persistent Render Cache.
AI6c evaluates the current source/Nix/Cargo path before proposing binary
distribution. AI6a's aggregate conclusion and limitations are recorded in
[`AI6A_COMPLETION.md`](AI6A_COMPLETION.md).
The preparation baseline and public/private trial-material boundary are
recorded in [`AI6A1_COMPLETION.md`](AI6A1_COMPLETION.md).

## AI8 — Incremental Rendering & Long-form Production

| Milestone | Scope | Status |
|---|---|---|
| AI8a | Explicit, bounded persistent cache for complete Sequence Renderer outputs | Complete |
| AI8b | Incremental Rendering Optimization | Complete |
| AI8c | Long-form Rendering and Memory Efficiency | Complete |
| AI8d | Integration Review | Complete |
| AI8 overall | Incremental Rendering & Long-form Production | Complete |

AI8a adds an opt-in Native CLI cache for eligible Sequence Renderer
`PositionedAudio` outputs. It stores planar Q4.28 values in a versioned,
checksummed binary format and keys each renderer from its expanded, resolved
musical plan, Voice Graph and arguments, tempo/tuning, extent, Sample Rate,
source/build fingerprint, running Native binary identity and available Linux
host identity. The complete Project still undergoes its existing Validation
and Resource Preflight before any lookup. Cache identity is renderer-local, so
unrelated Composition Graph edits do not invalidate those entries. AI8b adds
bounded LRU-style eviction, cache info/prune/clear commands, and shares the
same renderer entries with Node Output and Stem Render. Exact Range still
renders complete DSP history but encodes the selected PCM range directly.
Validation and Resource Preflight still run on every request. Preview,
arbitrary DAG-node persistence, Sample Renderer
persistence, final-output persistence, and analysis persistence remain outside
scope. AI8a's original scope and measurements are in
[`AI8A_COMPLETION.md`](AI8A_COMPLETION.md); AI8b's additions and measurements
are in [`AI8B_COMPLETION.md`](AI8B_COMPLETION.md). This does not complete AI5d
as a whole. AI5d remains Deferred; M5.1 and H.3 remain incomplete/deferred.
AI8c adds an explicit finite Native-only `native_longform` Resource Profile,
streams PCM WAV writing from the rendered Q4.28 buffer, and encodes Exact Range
directly from the full-render buffer. It does not stream DSP or change
`standard`, `large`, or `native_authoring` ceilings. Selected-root renderer
pruning remains a separate deferred optimization because the current composed
Graph lowering consumes prepared renderer outputs globally. See
[`AI8C_COMPLETION.md`](AI8C_COMPLETION.md) and the reproducible harness in
[`benchmarks/ai8c`](../benchmarks/ai8c/README.md). AI8d completed the
integration review and retained the output-sized byte-vector interface for
Node Output and Stem commands while removing an intermediate cropped Q4.28
copy from Node Output and direct-range Stem encoding. Exact Range preserves
Full DSP history and only encodes its requested PCM interval; it is not a
partial DSP render. The 640-second result is specific to the recorded six-
Renderer Jazz fixture and host: 8,320 Notes, 48 kHz stereo, 5.874 s uncached,
4.516 s warm Cache, and about 1.16 GiB Peak RSS. It is not a general duration
or RAM guarantee. Full Render can fit while multi-Stem selected-root and
Analysis limits still require split Stem requests. See
[`AI8D_COMPLETION.md`](AI8D_COMPLETION.md). AI5d remains Deferred; M5.1 and H.3
keep their existing incomplete/deferred status.

AI0 found the current CLI already supports the core project loop: `init`,
`validate`, `render`, `info --stats --json`, catalog/preset discovery, and
Preview Range. AI1a now exposes typed operation descriptors for the Early CLI
subset, plus filtered preset search and detailed preset records. Project Format
discovery and bounded schema/examples are AI1b; AI1b now exposes compact
Capabilities, offline Draft 2020-12 schemas for Project/Graph/Sequence, and
eight embedded renderable Project examples. The schema is an authoring aid for
the bounded Early CLI subset; validate remains authoritative for semantics and
Preflight. AI1c completed a Discovery-driven 16-bar composition and verified
all 19 Operation and 198 Preset examples against the supported Project
Schema. It found the full Project Schema unnecessary for normal authoring;
Example-first discovery with selective Descriptors and partial Schemas kept
the workflow focused. See [`examples/ai1c_trials`](../examples/ai1c_trials/README.md)
for the Project, validation iterations, measurements and AI0 comparison.
AI2a connects H.1 Diagnostics to the Early CLI Reader for parser errors,
required fields, type mismatches, unknown fields, invalid Note/Instance IDs,
and unsupported Operations. `validate --json` adds a versioned report marker,
completion status, H.1 code/stage/location/details and blocked operations
while retaining the existing Resource fields. Lowering/Preflight paths that
still return strings remain generic and fail-fast. AI2b adds versioned
Resource usage records to validation JSON and a versioned render JSON report
with output metadata, streamed WAV SHA-256, elapsed command time, and optional
quantized-WAV statistics. Missing Preflight measurements remain null, and
work-unit estimates are not memory measurements. Exact Range remains
full DSP history followed by direct selected-range PCM encoding; Preview still
resets composition Effect history.
AI2c exercised 12 error/recovery cases with the CLI, Discovery commands,
Resource summaries and Render reports. Every repaired copy revalidated; the
representative structural, semantic, Resource, preset, percussion, and
multiple-error recoveries rendered. Generic fallback diagnostics were
sufficient for the tested repairs but lacked typed Pointers/Details. The
same agent prepared and repaired the cases, so this is not an independent or
blind evaluation. See [`examples/ai2_trials`](../examples/ai2_trials/README.md).
AI2 is complete for the current Early CLI workflow; this does not imply a
complete M5.1 Validator. AI3a adds read-only structure inspection and direct
reference lookup without Preflight. AI3b adds bounded read-only Note timeline
occurrences with source pointers and range/Renderer/Sequence filters, using
the renderer's expansion and beat-to-frame conversion. Sample Placement
occurrences remain unsupported. AI3c adds bounded semantic Definition edits
and safe Sequence detach/clone; AI3d integrated these in the eight-case trial
recorded in [`examples/ai3_trials`](../examples/ai3_trials/README.md). Region
analysis and stems belong to AI4; voice reuse/persistent cache and improved
range rendering to AI5; and a local stdio
adapter plus manifests/delivery to AI6. AI0 and AI1c timings are
single-project observations, not performance comparisons. AI1 and AI2 are
complete; AI3a–AI3d and AI3 are complete for the bounded Early CLI workflow.
Editing trials confirmed safe but limited Definition-scoped semantics; Repeat
occurrence editing remains unsupported. This does not advance deferred
H.3g/H.3/M5.1 work.

### AI4 Audio Analysis & Stems

AI4a adds bounded, read-only time-domain analysis of standalone PCM16/PCM24
WAV files. AI4b.1 adds opt-in periodic-Hann FFT, one-sided bin power, fixed
frequency-band summaries, and bin-centered local peaks to the same report.
AI4b.2 adds power-weighted Spectral Features, normalized-power total-variation
Flux, and bounded compact/detailed temporal summaries that reuse the same FFT
pass. These tools analyze decoded PCM and do not infer musical defects, listen
to audio, or map WAV frame positions back to Project time. AI4b.3 loudness/true
peak remains separate. AI4c.1 observes a selected top-level Audio Node
Output from the existing DAG rather than adding a fixed Track model; the
Runtime evaluates the requested Root with its upstream dependencies. This is
not Solo Render. The bounded Early CLI still pre-renders configured Sequence
and Sample sources before evaluating the selected composition Root. AI4c.2
renders multiple top-level Node Taps through one prepared Project and shared
Runtime Cache, with a versioned Request and Manifest. The Manifest is
published last as a completion marker; crash-atomic directory publication is
not claimed. Its outputs are observations of the original DAG, not Solo
Renders or Mix Contributions. Pre-effect, Post-effect, Node Tap, Solo Render,
and Mix Contribution are distinct observation meanings. Nonlinear effects, fixed-point quantization,
saturation, and PCM conversion can prevent Stem sums from matching the Final
Output, so exact reconstruction is not presumed. AI4c.3 adds Manifest-aware
Stem analysis. AI4d integrates the existing inspection, timeline, semantic
editing, render, and analysis CLIs into a tested iterative authoring workflow;
it adds no automatic mix judgment or correction. AI4b.1
reuses bounded WAV reading and the analysis crate while keeping Matching
Pursuit out of the CLI feature set. AI4a and AI4b.1–AI4b.3 are complete as
bounded WAV-analysis stages; AI4c.1–AI4c.3 and AI4d are complete. AI4c.3 adds
`stems analyze` for validating and
batch-analyzing completed Manifest v1 artifacts, plus opt-in Render-time WAV,
internal Q4.28, or both-domain Analysis Reports. PCM WAV analysis reuses the
existing `analyze` pipeline in-process. Internal time-domain and spectral
measurements run directly on Runtime buffers without PCM conversion; internal
Loudness and True Peak currently fail explicitly because the meter's accepted
input range has not been established for values above 1.0. Analysis Manifest
v1 links reports and compact summaries to the source Render Manifest. AI4c is
complete for this bounded implementation. AI4d validated analysis-guided
local Note amplitude and pan edits, silence interpretation, multi-FFT Stem
comparison, explicit Graph Gain editing, frame-coordinate mapping, nonlinear
Effect observation, shared Sequence detachment, external WAV analysis, and
before/after decisions. This completes AI4 for the bounded CLI workflow. AI5a
records native Release measurements: five independent Frequency of Blue Stem
processes took 5.63 s combined versus 1.75 s for one shared multi-output
Render; that Render reported one Graph lowering, seven cache hits and five
misses. Exact Range remained a full-render-then-crop path (1.25 s versus 1.27
s for full Render); Preview was 0.18 s but has different effect-history
semantics. AI5b.1 phase profiling found the Jazz 32-bar render spends about
9.74 s in GM/GM Drum voice synthesis, while a Frequency of Blue single-root
render spent about 76 ms hashing inputs on a path without a Runtime Cache.
AI5b.2 eliminated that work when no Cache is supplied: the plain Release FBlue
median changed from 1.302 s to 1.178 s in this before/after run, with identical
WAV output. Cache-enabled key construction and counters were preserved. These
values are specific to the recorded machine and workload; Cache identity
remains undecided. AI5b.3 adds bounded render-local reuse for deterministic GM
Sources. On Jazz it reused 784 of 832 generation requests and reduced GM
synthesis from about 9.80 s to 0.51 s, with identical WAV bytes. Other
fixtures and multi-output requests have different reuse and may reach Cache
capacity. AI5c measured 32–192-second Projects and long PCM WAV analysis.
Large-profile preflight rejects the tested 320-second and 640-second Project
fixtures. Before AI5e, the analyzer rejected 3-minute stereo PCM16 even for a
late Range and retained a whole-file Q4.28 decode. AI5e now decodes only the
selected samples and applies the existing 16,000,000 channel-frame analysis
limit to that selection; whole-file input size, RIFF validation, and SHA-256
remain whole-file checks. A 4-second composite Range fell from 67.7 ms to
44.0 ms and Peak RSS from about 40 MiB to 19.5 MiB on the 1-minute fixture.
Three- and five-minute late ranges now pass while their Full analyses remain
limited. The 10-minute WAV still exceeds the 64 MiB input cap. AI5d Persistent
Render Cache is formally Deferred based on AI5c's reuse measurements and is
not required for AI5 completion. AI5f verified iterative Gain, Note,
percussion, shared-Sequence, Stem, long-WAV range, effect-history, and recovery
workflows using the current CLI; it adds a temporary-artifact harness and
updates the authoring guide, without adding Production features. AI5 is
Complete for the bounded Early CLI workflow. Persistent Cache, streaming,
partial file I/O, independent AI trials, and listening evaluations remain
unimplemented or deferred. See
[`AI4D_COMPLETION.md`](AI4D_COMPLETION.md),
[`AI5A_COMPLETION.md`](AI5A_COMPLETION.md), and
[`AI5B1_COMPLETION.md`](AI5B1_COMPLETION.md) and
[`AI5B2_COMPLETION.md`](AI5B2_COMPLETION.md),
[`AI5B3_COMPLETION.md`](AI5B3_COMPLETION.md), and
[`AI5C_COMPLETION.md`](AI5C_COMPLETION.md),
[`AI5E_COMPLETION.md`](AI5E_COMPLETION.md), and
[`AI5F_COMPLETION.md`](AI5F_COMPLETION.md).
Loudness uses the pinned Rust meter for mono/stereo at supported rates; True
Peak uses its versioned polyphase estimate. This does not claim complete EBU
conformity. Contracts and measurements are
recorded in [`AI4A_COMPLETION.md`](AI4A_COMPLETION.md),
[`AI4B1_COMPLETION.md`](AI4B1_COMPLETION.md) and
[`AI4B2_COMPLETION.md`](AI4B2_COMPLETION.md), and
[`AI4B3_COMPLETION.md`](AI4B3_COMPLETION.md).
AI4c.1 scope, limitations, and Node Output observations are in
[`AI4C1_COMPLETION.md`](AI4C1_COMPLETION.md).
AI4c.2 scope and multi-output verification are in
[`AI4C2_COMPLETION.md`](AI4C2_COMPLETION.md).
AI4c.3 scope and verification are in
[`AI4C3_COMPLETION.md`](AI4C3_COMPLETION.md).

AI1a deliberately keeps the operation descriptors in the CLI crate: there is
not yet a shared Runtime/Project Operation Registry. Preset IDs are still
derived from the typed DSP catalog arrays. The operation descriptor is the
source for discovery output and list summaries, while the strict Reader and
Lowering retain their explicit acceptance logic. Each descriptor's JSON node
example is preflighted by tests against the actual Early CLI reader. This
checks examples and guards drift, but it does not make descriptors a complete
validator or Project schema.

Preserve the existing offline workflow, Q4.28/ties-to-even/saturation, planar
audio and i128 mixing, Exact/Pure/Impure, Render Key/Cache semantics, typed
DAG, Project/Runtime boundary, determinism, Preflight, Resource Profiles and
Native/WASI/WASM portability. The AI roadmap does not change deferred status:
H.3g.8b.2 Step 3 is unstarted; F-H3G8A-01 is Open; H.3g, H.3 and M5.1 remain
incomplete.

## M0 — bootstrap (authorized scope for initial Codex task)

1. Inspect existing directory/repository; preserve supplied docs and unrelated files.
2. Create a Cargo workspace with four minimal crates: functone-core, functone-dsp, functone-cli, functone-wasm. Use Rust stable pinned to an actually available version; record edition and rationale. Keep dependencies minimal. Commit-ready Cargo.lock, but do not commit unless requested.
3. Add a native CLI smoke command (`functone --version`) and minimal portable smoke tests; no sample arithmetic or graph implementation.
4. Add Nix flake dev shell suitable for NixOS (Rust, cargo, rustfmt, clippy, WASM target via a suitable pinned toolchain mechanism; Git/Git LFS). Generate flake.lock if tooling/network permits. Ensure toolchain declarations agree. Do not fabricate lockfiles. Add CI workflow for fmt, clippy, native tests and portable wasm32-unknown-unknown checks. Native CLI must not be included in WASM checks.
5. Add .gitignore for build outputs and caches. Do not configure broad Git LFS patterns for source code; audio asset rules can wait for project format. Add MIT license text with clearly identified placeholder copyright holder/year if not supplied; note that it needs replacement before release.
6. Update README with actual build commands, layout, known limitations and M0 status. Record consequential bootstrap decisions in docs/DECISIONS.md or a small ADR.

### Acceptance checks

Run and report (adapt only with explanation):

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo run -p functone-cli -- --version
cargo check --target wasm32-unknown-unknown -p functone-core -p functone-dsp -p functone-wasm
cargo build --target wasm32-unknown-unknown -p functone-wasm --release
nix flake check
```

If Nix or WASM tooling is unavailable, document actual failure and exact follow-up command; do not mark unverified items as passed. A WASM build is not proof of browser execution; browser runtime testing is later. No remote repository creation, publish, commit, DSP implementation, graph schema, server, MCP or UI in M0.

## Later milestones (provisional)
- M1 (approved): Q4.28 `Sample`, checked frame types, validated planar
  `AudioBuffer`/`PositionedAudio`, PCM16/24 WAV byte conversion, pure sine
  generation, and a noninteractive native CLI WAV renderer. No graph/mixer.
- M2 (approved): Audio-only typed-port DAG renderer, explicit Mix Matrix,
  Gain, Reverse and routing. Events/Control/Analysis extensions, cache,
  parallelism, partial rendering and cycles are excluded.
- M3 (approved): versioned SHA-256 Content/Positioned hashes and Render Keys,
  process-local reproducibility-aware cache, Audio Diff, A-B Null Test, and
  in-memory Freeze. Persistent cache remains deferred.

M3 acceptance: deterministic canonical hash vectors; diff/null/freeze tests;
cache policy/statistics and key mutation tests; debug/release native and WASI
smoke vectors; unknown-unknown build; Nix check.
- M4.1 (approved): basic sources, generic Step/Linear envelopes, typed scalar
  Control signals, controlled sine, additive, FM/PM, and seeded white noise.
- M4.2 (approved): rational beat positions and durations; piecewise-constant
  rational-BPM tempo maps; arbitrary-period ratio tunings and equal divisions;
  direct-Hz pitches; polyphonic note events planned into per-note controls and
  positioned audio for Mix Matrix summation. No MIDI, tempo ramps, or realtime
  voice management.
- M4.3 (approved): in-memory multichannel sampler over AudioBuffer/PositionedAudio,
  with explicit source/output rates, source range and local start, positioned
  output, frame count, positive/zero/negative and time-varying playback rate,
  linear amplitude control, Nearest Neighbor/Linear interpolation, and One
  Shot/Forward/Ping Pong loops. Integrate with the Audio DAG and M4.2
  per-note sequencing/tuning without adding musical types to DSP. No file I/O
  in portable DSP, band-limited resampling, loop crossfade, or gate release.
- M4.4 (approved): RBJ Biquad Low/High Pass, Band Pass, Notch, Peaking EQ,
  Low/High Shelf and All Pass; linked peak Compressor with optional external
  sidechain, frame-count attack/release and offline lookahead; Sample Peak
  Limiter with ceiling and release. Use Q4.28 at boundaries, f64 state and
  Pure classification. No gate/expander, Linear Phase, True Peak,
  oversampling, multiband or convolution processing.
- M4.5: analysis modules and additional data types.
- M4.6 (approved): SMF Format 0/1 PPQ import/export in `functone-seq`, exact
  rational beat/tempo mapping, provenance and unsupported-event diagnostics,
  strict-by-default pitch/time conversion, explicit loss reports and
  deterministic output; no realtime/device MIDI.
- M5.1: project-format serialization and pre-implementation design contracts
  are specified; Project Model increments are recorded below. The strict JSON
  parser is implemented, while the complete Project Root/Reader, validation,
  and serialization pipeline remain incomplete and are no longer prerequisites
  for the E-series.
- M5.2+: project persistence, Git LFS, change-triggered rendering.

### M5.1 scope and remaining design work

M5.1 establishes serialization policy and incrementally specifies the Project
Data Model. The root object, its fields/order, required settings, defaults,
named maps, empty-project normalization, target role, and JSON Schema policy
are specified in PROJECT_FORMAT.md. Graph Definition, Node, Port, Parameter,
Argument and Binding policies are also specified there, including typed
values, lexical Parameter references, explicit Constant Control, and no
implicit conversion. Sequence Definition, Note Event and Sequence Instance
schemas are now specified, including ordered persistent IDs, rational beat
transforms, and deterministic hierarchy expansion semantics. Tuning, Tempo
Map, Ratio, Sequence defaults, Time Position, Placement/Performance
map/origin resolution, and final absolute-frame rounding are specified as
well. Sequence Renderer/Voice Graph integration is also specified: per-note
Voice bindings, typed Note fields and Gate, transforms, positioning, output
extent/channels, cache/reproducibility expectations and constraints.
The Control Definition schema is specified as tagged Constant/Curve/Samples,
including frame/seconds/beat coordinates, frame-domain interpolation,
Runtime hash/class behavior and `control_source` mapping. No project crate,
serializer, deserializer, graph expansion, CLI or WASM API is introduced.
Asset Definition, Project-relative path and optional raw-file SHA-256 policy,
the initial WAV PCM16/24 boundary, `asset_ref`, `audio_source`, and the
`sampler`/`asset_sampler` Project interfaces are now specified. This is a
logical format decision only: secure Asset resolution, decoding orchestration,
and caching are not implemented; physical root loading remains M5.2 work.
Render Target now specifies one top-level Graph Instance per Target,
same-session multi-output sharing, typed optional exports, WAV range/PCM/
clipping/dither/metadata settings, Control/Analysis JSON artifact envelopes,
and filename/protected-file policy. Runtime session APIs, range/export
implementation, metadata writing, safe publication and artifact serializers
remain unimplemented; runtime and host integration is M5.2+ work.
The initial twenty-operation Project Catalog, including Parameters, defaults,
named ports, Runtime numeric-port mappings, built-in types, structural
Parameters and intrinsic reproducibility, is documented in
OPERATION_CATALOG.md and linked from PROJECT_FORMAT.md. Its Rust implementation,
Runtime lowering, validation reuse and JSON Schema/Catalog generation remain
future work. JSON Schema Draft 2020-12, its single-file location and its
structural-validation boundary are specified; no generated Schema is checked
in. Numeric policy is settled for
i64/u64 strings, Rational strings, lossless finite f64 round trips including
signed zero, explicit Runtime quantization, deterministic canonical formatting
and separation from Render Keys; concrete reader/writer choices and remaining
component-specific field encodings remain open. Runtime time-coordinate and
render orchestration APIs, Control conversion during graph expansion,
multi-output Target sessions and artifact publication remain open. Schema
generation and Rust/Schema consistency checks remain open implementation
work. Project Format compatibility, Migration, G.2 validation/savability and
G.3 Diagnostic Policy are now documented. Strict parsing, the Rust
Diagnostic/Validator implementation, external Report and CLI integration,
and Migration tooling remain implementation/future-version work. Also decide
remaining references and physical layout, the Asset Resolver and Git LFS
workflows, and Project vs Presentation vs Workspace persistence. Static
hierarchy is intended to expand into the flat runtime DAG in M5.2. A–G.3
design decisions are recorded, and H.2's JSON/base-type foundation is complete.
M5.1 overall, H.3–H.9, formal v1 compatibility and integrated-sample
rendering are not complete.

### M5.1-H implementation breakdown

This nine-step breakdown is an implementation plan within M5.1, not a set of
new formal roadmap milestones:

1. **H.1 — Crate structure and Diagnostic foundation.** Completed: portable
   `functone-project` crate, shared Diagnostic model, Policy, locations,
   bounded collector and Validation Report shell. Project reading and
   validation are not part of H.1.
2. **H.2 — Strict JSON reading and base types.** Parse strict integer tokens,
   duplicate keys, 64-bit strings, Rational and finite f64 values. Its current
   substeps are:
   - H.2a.1 — Existing Parser comparison (complete; see
     `experiments/json-parser-poc/RESULTS.md`).
   - H.2a.2 — Functone-owned Parser design (agreed; no external parser).
   - H.2a.3 — Incremental Lexer, string decoding and lexical checks
     (complete).
   - H.2a.4 — Iterative Parser, post-order Arena JSON model, duplicate-key
     detection and parse-time limits (complete; see
     `docs/JSON_TEST_SUITE.md`). H.2a is complete.
   - H.2b — Validated JSON number tokens, strict i32/u32 and i64/u64
     conversions, and common LogicalId (complete).
   - H.2c — Finite binary64 conversion, signed zero and subnormals (complete).
   - H.2d — Shared Rational type and Project fraction-string conversion (complete).
   - H.2e — Owned Raw Literal arena, subtree conversion and preservation rules
     (complete; canonical Project writer remains H.6).
   - H.2f — Shared configurable resource limits, cumulative RawLiteral budget,
     Diagnostic alignment and integration (complete; see
     `docs/JSON_TEST_SUITE.md` and `experiments/json-parser-poc/RESULTS.md`).
     H.2 is complete as the JSON Parser and validated base-type foundation;
     it does not implement a Project Reader or Writer.
3. **H.3 — Project Data Model.** Its implementation substeps are:
   - H.3a — Model Architecture (complete): H.3a.1 invariants, ownership and
     public API; H.3a.2 typed IDs, namespaces, references and collections;
     H.3a.3 equality and module architecture. Only the architecture contract
     and typed IDs are implemented here; domain structs follow in H.3b–H.3i.
   - H.3b — Project root support types (complete): fixed Format Version,
     metadata, settings and defaults. The Project aggregate and six definition
     maps remain H.3i.
   - H.3c — Parameter, Literal and Binding model:
     - H.3c.1 — Parameter Type and Builtin Type (complete): closed
       Parameter Type vocabulary, ordered Enum choices, and built-in names.
     - H.3c.2 — Literal Value and RawLiteral integration:
       - H.3c.2a — Time Position and simple Builtin values (complete).
       - H.3c.2b — Control Definition (complete).
       - H.3c.2c — Typed Literal (complete).
       - H.3c.2d — RawLiteral integration (complete): `LiteralValue` owns
         either TypedLiteral or RawLiteral and exposes borrowed form accessors.
         Reader, validation and serialization behavior remain H.5/H.6.
     - H.3c.3 — Port Type and Signal Type (complete): Project-owned
       `PortType` and `AnalysisKind`; exact type matching, no Runtime coupling.
     - H.3c.4 — Binding and references:
       - H.3c.4a — Reference Types (complete): single-ID references use
         typed IDs directly; `NodeOutputRef` models a Node output ID pair.
       - H.3c.4b — Static Binding (complete): `StaticBinding` retains
         LiteralValue, Parameter, or current-Note `NoteField` sources.
       - H.3c.4c — Signal Binding / Integration (complete): closed
         `SignalBinding` for Node Output, Graph Input, Constant, and Note Gate.
     - H.3c.5 — Parameter Definition and integration:
       - H.3c.5a — Numeric Constraints (complete): typed inclusive min/max
         bounds and exact same-variant numeric comparison/classification.
       - H.3c.5b — Parameter Definition (complete): Graph Parameter
         declarations with typed defaults, metadata, and constraints.
       - H.3c.5c — Value / Binding Integration Finalization (complete):
         cross-model review, NoteField context clarification, and consolidated
         layout record; no Resolver or Graph Model is introduced.
   - H.3d — Musical Foundations, split into six steps:
     - H.3d.1 — Project-owned Pitch and Ratio values (complete). The Model
       preserves Degree/Hertz and Rational/Real representation and does not
       perform semantic validation or cross-variant Ratio comparison.
     - H.3d.2 — Exact numeric comparison for Ratio values (complete): mixed
       Rational/Real comparisons use bounded integer arithmetic against the
       exact binary64 value without changing Model Equality.
     - H.3d.3 — Tuning Definition (complete): Project-owned common tuning
       fields and a mutually exclusive equal-divisions/ordered-ratios model;
       semantic validation and Runtime conversion remain later work.
     - H.3d.4 — Tempo Map Definition (complete): Project-owned Rational base
       BPM and ordered tempo-change definitions; validation and time
       conversion remain later work.
     - H.3d.5 — Time and Duration review (complete): confirms reuse of the
       existing absolute `TimePosition`/`TimeRange`, Rational relative beat
       and duration values, and signed-position/unsigned-count distinction;
       adds no new Model type or conversion API.
     - H.3d.6 — Integration and completion (complete): cross-checks the
       Project musical value models, adds a public-API integration test,
       records TimePosition/TimeRange layout, and consolidates verification.
   - H.3e — Sequence Definitions, Events and Instances:
     - H.3e.1 — Note Event (complete): Project-owned `NoteEvent` using the
       existing typed ID, Rational, Pitch and FiniteF64 values; no semantic
       validation or Runtime conversion.
     - H.3e.2 — Sequence Instance and Transforms (complete): adds a
       Project-owned instance value with direct transform fields, fixed
       format-default constants, and a constructor; no reference resolution
       or transform application.
     - H.3e.3 — Sequence Defaults (complete): adds an independent
       Project-owned value for optional Tuning and Performance Tempo Map
       references; no resolution or fallback is performed.
     - H.3e.4 — Sequence Definition (complete): adds Project-owned
       `SequenceDefinition` with required Rational length, non-optional
       defaults, and independently owned ordered Note and Instance vectors;
       no validation, resolution, clipping, or hierarchy expansion.
     - H.3e.5 — Hierarchy and Model Layout Review (complete): tests
       hierarchy shapes, ID/ownership independence, and provenance information
       with local tests; records Native/WASI workload measurements without
       adding a resolver or production Sequence Map.
     - H.3e.6 — Integration and Completion (complete): composes the public
       Musical Foundations and Sequence Model APIs in one integration test,
       performs the final format/API review, and records the completion
       decision in `H3E_COMPLETION.md`.
   - H.3f — Asset and Control Definitions:
     - H.3f.1 — Asset Path (complete): implements the checked,
       platform-independent logical Project path and structural errors.
     - H.3f.2 — File Hash (complete): implements the fixed-size expected
       SHA-256 value and strict text parsing without file hashing or I/O.
     - H.3f.3 — Asset Definition (complete): models the audio Asset variant,
       declared WAV format, metadata and references using existing value
       types, without file access or resolution.
     - H.3f.4 — Control Definition and Runtime Boundary Review (complete):
       reviews Control/Asset conformance, bindings, Runtime correspondence,
       identity/hash boundaries, and deferred lowering/resolver duties;
       findings are recorded in `H3F4_BOUNDARY_REVIEW.md`.
     - H.3f.5 — Asset/Control Model Layout Review (complete): records native,
       WASI, and unknown-unknown layouts; measures ownership and deterministic
       Control/Asset workloads; retains the existing Vec/Box/String design.
     - H.3f.6 — Asset/Control Integration and Completion (complete): composes
       Asset, Control, Binding, Musical Foundations, and Sequence public APIs
       in one integration test and records the final review in
       `H3F_COMPLETION.md`.
   - H.3g — Graph, Node, Parameter and Port Definitions:
     - H.3g.1 — Specification and Boundary Review (complete): documents the
       Graph Model contracts, existing type reuse, Runtime boundary and the
       resolution of Graph Output `source` omission in
       `H3G_MODEL_DESIGN.md`.
     - H.3g.2 — Parameter Definition Reuse and Contract Review (complete):
       confirms reuse of H.3c.5a/b `ParameterDefinition` and
       `ParameterConstraints`, records P01–P14 coverage in
       `H3G_MODEL_DESIGN.md`, and adds one public-API test for external ID Map
       keys and independent Binding references. No duplicate type or
       temporary Graph aggregate is introduced; Graph Map integration remains
       H.3g.7.
     - H.3g.3 — Graph Input and Output Port Definitions (complete): reuses
       `PortType`, `AnalysisKind`, and `SignalBinding`; implements public
       Input/Output Definition values and resolves U01 as documented in
       `H3G_MODEL_DESIGN.md`.
     - H.3g.4 — Primitive Input Binding and Multiplicity (complete): adds
       Primitive-only Single and ordered Multiple bindings, preserving empty
       arrays, order, duplicates and absent Map keys. Resolves U03: a known
       input's wrong required JSON shape is Structural; semantic arity remains
       Semantic. See `H3G_MODEL_DESIGN.md`.
     - H.3g.5 — Primitive and Graph Instance Nodes: adds these Node values
       using existing IDs and Binding types; Catalog validation and lowering
       remain later work (complete). Node IDs and kinds remain external; the
       values do not duplicate Output Interfaces or resolve references. See
       `H3G_MODEL_DESIGN.md`.
     - H.3g.6 — Sequence Renderer and Voice Model: split into three separately
       verified/committed substages. H.3g.6a — Voice Definition (complete):
       stores an ordinary Graph reference, selected Output, Arguments and
       Inputs using existing types. H.3g.6b — Sequence Renderer Definition
       (complete): adds current `per_note` settings and resolves U02. H.3g.6c — Node
       Definition and Common API (complete): integrates all three Node kinds,
       adds common Kind/Metadata APIs, and closes H.3g.6. See `H3G_MODEL_DESIGN.md`.
     - H.3g.7 — Graph Definition (complete): aggregates Parameter, Input,
       Node and Output maps with external GraphId ownership. The Project-wide
       GraphId map remains H.3i.
     - H.3g.8 — Boundary and Model Layout Review (8a–8e): H.3g.8a Boundary
       and Ownership Review and H.3g.8b.1 Measurement Architecture are
       complete. The measurement-only package is an opt-in Workspace member,
       excluded from default-members. H.3g.8b.2 is split into Safe Allocation
       Accounting (Step 1 complete), Global Allocator Adapter (Step 2
       complete), and
       Native/WASI Allocation Verification (Step 3). Later 8b stages design
       candidates, workloads and runner; 8c measures Native/WASI; 8d agrees an
       evidence-based layout decision; 8e applies and remeasures the Production
       change. See `H3G_BOUNDARY_REVIEW.md` and `H3G_MODEL_LAYOUT.md`.
       H.3g.8b.2 Step 3 Allocation Verification is not started under the
       approved E0 priority; it is not a prerequisite for the Early CLI.
     - H.3g.9 — Integration and Completion: exercises the public API, performs
       final review and records H.3g completion.
   - H.3h — Target and Export Definitions.
   - H.3i — Model integration.
4. **H.4 — Operation Catalog.** Implement the Project operation metadata and
   Runtime mappings.
5. **H.5 — Structural Validation and Project Reader.** Read supported Project
   versions and validate representable structure.
6. **H.6 — Canonical Serialization.** Emit deterministic Project JSON.
7. **H.7 — Semantic Validation and dependencies.** Validate typed references,
   cycles and selected dependency closures.
8. **H.8 — JSON Schema Generator.** Generate the Draft 2020-12 Project Schema.
9. **H.9 — Integration and Native/WASM verification.** Exercise the Project
   fixture and confirm supported native/portable behavior.

H.1, H.2, H.3a, H.3b, and all of H.3c (H.3c.1–H.3c.5c) are complete.
H.3d.1–H.3d.6, H.3e.1–H.3e.6, H.3f.1–H.3f.6, and H.3g.1–H.3g.7 are
complete. H.3g.8a, H.3g.8b.1 and H.3g.8b.2 Steps 1–2 are complete;
H.3g.8b.2 Step 3, H.3g.8b.3–H.3g.8b.6,
H.3g.8c–H.3g.8e, H.3g.9 and H.3h–H.3i remain
unstarted and paused by the E-series priority; they are not blocking E1.
H.3f completion
does not complete H.3 or M5.1; see `H3F_COMPLETION.md`.
H completion does not by itself freeze Project Format v1 or complete M5.1
Runtime/host integration.
- M6: WebUI, playback of rendered outputs, browser WASM subset.
- M7: HTTP API/MCP, analysis and external harnesses. Machine-readable operations should exist from early milestones, not only M7.

### M1 acceptance checks

See the user-approved M1 specification in the task request. In addition to
M0 checks, run debug and release workspace tests, CLI WAV generation, portable
WASM compilation, and an actual WASM execution test using an available
runtime. Report compilation separately from execution; unsupported execution
must remain explicitly unverified.

### M2 acceptance checks

Run formatting, strict Clippy, debug/release workspace tests, unknown-unknown
WASM builds, WASI debug/release smoke execution, and `nix flake check`. Tests
cover graph validation, fan-out/fan-in, demand-driven execution, Mix Matrix
shape and arithmetic, and Gain/Reverse behavior. Keep browser execution,
parallelism, caching, partial rendering, and cycles out of scope.

### M4.1 acceptance checks

Implement distinct Audio/Control typed graph values without implicit
conversion; validated constant/curve/sample controls; control hashing, render
keys, cache, and reproducibility propagation; controlled sine, additive, FM,
PM, and seeded white noise. Test control validation/ranges/interpolation,
oscillator phase continuity and parameters, additive accumulation, modulation,
fixed-seed Native/WASI agreement, and control-driven cache invalidation.
Preserve M0–M3 checks. Run fmt, strict Clippy, debug/release workspace tests,
wasm32-unknown-unknown build, WASI debug/release Wasmtime execution, and Nix
flake check. Browser execution remains deferred to M6. M4.2 and later are out
of scope.

### M4.2 acceptance checks

See the approved M4.2 decisions in the task request and DECISIONS.md. Implement
musical time and tuning only in `functone-seq`, leaving `functone-core`
frame-only. Test normalized rational arithmetic and overflow, tempo changes
across positive/negative positions, beat-zero/frame-zero, negative nearest-even
rounding and tie boundaries, signed tuning degrees/period crossings,
equal-division and non-octave scales, polyphonic note/gate planning, release
overlap and negative relative voice placement, and M4.1 source integration.
Run fmt, strict Clippy, debug/release workspace tests, unknown-unknown WASM
build, WASI Debug/Release Wasmtime execution with shared Exact vectors, and
`nix flake check`. Browser execution remains deferred to M6. M4.3 and later
are out of scope.

### M4.3 acceptance checks

Implement the approved sampler decisions in DECISIONS.md and ARCHITECTURE.md.
Test same-rate 1.0 Nearest Neighbor PCM preservation; variable, zero, positive,
and negative playback rates; amplitude controls; both interpolation methods;
multichannel input; source/output positioning and differing explicit sample
rates; One Shot range edges; Forward and Ping Pong loop boundaries, reverse
playback, large steps, one-frame loops and invalid empty/out-of-range loops;
overflow and empty input; Pure classification, cache invalidation/hits and
cached/uncached identity. Exercise exact sampler vectors in Native Debug and
Release and WASI Debug and Release. Add a self-contained audible WAV example,
optionally accepting an external WAV, with speed changes, reverse, loops,
envelope, and M4.2 note/tuning use. Preserve M0–M4.2. Run fmt, strict Clippy,
workspace Debug/Release tests, unknown-unknown WASM build, WASI Debug/Release
Wasmtime execution, and `nix flake check`. Browser execution remains deferred
to M6. M4.4 and later are out of scope.

### M4.4 acceptance checks

Implement M4.4 decisions in DECISIONS.md and ARCHITECTURE.md. Test RBJ
coefficient vectors, impulse/DC/frequency response, shelving/peaking behavior,
per-channel state, coefficient modulation and invalid/non-finite settings;
compressor static curves, hard/soft knee, attack/release, linked channels,
sidechain alignment and silence ranges, inclusive lookahead and output extent;
and limiter quantized sample-ceiling guarantees. Cover Q4.28 headroom, empty
and short buffers, render-local state, cache keys/reuse and cached/uncached
identity. Add the before/after WAV example, optionally accepting supported
PCM16/24 WAV. Preserve M0–M4.3. Run fmt, strict Clippy, Debug/Release workspace
tests, unknown-unknown WASM build, WASI Debug/Release Wasmtime smoke, exact
shared vectors, Pure numerical tolerance tests, and `nix flake check`. Browser
execution remains deferred to M6. M4.5 and later are out of scope.

### M4.6 acceptance checks

Implement the approved MIDI decisions in DECISIONS.md and `MIDI_M4_6.md`.
Test Format 0/1, PPQ and rational tempo mapping, note pairing/provenance,
velocity-zero Note On, unsupported-event diagnostics, strict and approximate
pitch/time export, deterministic bytes, malformed data, resource limits,
semantic round trips and sequence/audio integration. Run fmt, strict Clippy,
workspace Debug/Release tests, unknown-unknown WASM build, WASI Debug/Release
exact smoke tests and `nix flake check`. Preserve M0–M4.5; M5+ is out of
scope.

### M4.5 acceptance checks

Implement typed Analysis graph ports and immutable shared tagged results for
exact peak statistics, Pure level statistics, waveform reduction, spectrum,
spectrogram, noise-floor/dynamic-range curves, and loudness. Enforce analysis
subtype matching, provide explicit Analysis-to-Control conversion, and support
multiple differently typed outputs from one node. Add explicit Exact peak
normalization returning normalized Audio and a structured gain record.

Test absolute half-open range intersections, empty versus silence, integer
endpoints and full-scale accounting, peak tie selection, waveform partial
bins, FFT odd/even bin normalization and window coherent gain, arbitrary FFT
sizes, STFT positions/tail padding, resource caps and checked allocation,
noise-floor heuristics, Mono/Stereo loudness gating and tagged silence,
analysis hash/cache behavior, multi-output cache reuse, subtype mismatch,
normalization, and cached/uncached identity. Add a self-contained example
that renders a short melody/chord/tuning comparison and writes machine-readable
statistics, waveform, spectrum, spectrogram, loudness, and noise-floor data.

Run fmt, strict Clippy, Debug/Release workspace tests, wasm32-unknown-unknown
build, WASI Debug/Release Wasmtime execution with shared Exact vectors, and
`nix flake check`. Preserve M0–M4.4. Browser execution remains deferred to
M6. Do not implement M4.6 or later.
