# CY7c — Final Review and Closeout

## Decision

CY7c is **Complete** for its stated purpose: a separately versioned, bounded,
stateful WASM Plugin runtime integrated with Project v2 while preserving ABI v1
and Project v1. This is a runtime and integration completion decision, not a
claim that every Plugin format, audio graph operation, external Plugin, or
sound-quality question is supported.

The review was made from Functone `4268ce9ddea511eb8bcb067ae43aea27bc84ec33`
on `main`, equal to `origin/main`, with a clean tracked worktree at preflight.
Pre-existing untracked archives and build/cache directories were left alone.

## Scope audit

| Area | Evidence / result | Boundary |
|---|---|---|
| Stateful Instrument Runtime | ABI v2 persistent Create/Process/Reset/Destroy, per-Node state, separate Stores, bounded Module reuse, poisoning/isolation and resource accounting are implemented. | ABI v1 remains the independent legacy contract. |
| Event Timeline | Strict finite Project v2 producers and ordered Events; Note, Strike, Note Off, Choke, Pedal, Reset, and declared supported controls are validated before Guest calls. | No general MIDI import or unlimited live event stream. |
| Pedal / Reset | Step/ramp Pedal and Reset semantics are covered in Host/Project tests and the CY7c.4a integration record. | Unsupported event kinds are rejected rather than silently ignored. |
| Mono / Stereo | Explicit Mono and `stereo_lr` negotiation; planar Q4.28 through Host and Project v2, deterministic root mix, PCM16/24 output. | No implicit upmix/downmix. |
| Effect / Resonator | ABI v2 audio input, Project DAG routing, persistent processing, tails while input is silent, and Cymbalium external excitation were integrated. | One input/output shape per node; no audio fan-in or sidechain. |
| Render paths | Full, Repeat, Node, Stem, and Exact Range are wired to persistent state reconstruction. CY7c.7d records real Piano Stereo Full/Repeat/Node/Stem/Exact checks and PCM equality. | Tail does not automatically extend Project extent. |
| Fuel / Memory | Finite per-call, per-instance, and per-project budgets, block-aware ABI v2 Process default, lifecycle accounting, bounded percentile histogram, Host-observed linear memory, and atomic output behavior. | Fuel is not a wall-clock deadline; a workload can still exhaust a finite budget. |
| Parameter discovery | Manifest v1/v2 `allowed_values` is validated before Create and exposed additively through discovery. | External preset manifests are independently versioned and not modified by this work. |
| Real Piano Stereo | Available external development Instrument Bundle passed strict `stereo_lr` validation and Project v2 rendering; 256/512 effective blocks matched, larger requests clamped to 512; PCM16/24 and requested render targets were checked. | No compatible real external Stereo Effect/Resonator Bundle was available. The external checkout and assets remain outside this repository. |
| Real Cymbalium | Mono Instrument/Resonator integration and external excitation are recorded in CY7c.5. | CY7c.7d did not re-run Cymbalium. |
| ABI v1 | ABI v1 Source path and Project v1 remain supported and regression-tested; CY7c adds separate Manifest/ABI v2 dispatch. | No ABI v1 layout or behavior change is part of this closeout. |

Historical status is preserved: [CY7c.7c integration review](CY7C7C_INTEGRATION_REVIEW.md)
correctly described the external Stereo Bundle blocker as it existed then.
CY7c.7d is the later evidence that supersedes that blocker. The 7d record
reports successful real Piano Stereo Instrument integration, but not external
Stereo Effect/Resonator execution or subjective listening.

## Deliberately deferred work

These are separate capabilities, not blockers for the completed runtime:

- Explicit Mono↔Stereo conversion, Pan, Gain and explicit Audio Mix nodes:
  candidate AG1, described in [Audio Graph extension plan](AUDIO_GRAPH_EXTENSION_PLAN.md).
- Project/bundle binding and typed static data declarations beyond the current
  Create asset table: PD1/PD2, described in
  [Plugin Data ABI preflight](PLUGIN_DATA_ABI_PREFLIGHT.md).
- External PCM Project input, sidechain, audio fan-in, and multiple audio
  ports.
- Automatic latency/tail compensation and automatic render-tail extension.
- Stereo `plugin test`; standalone ABI v2 Instrument test remains Mono-only.
- Real external Stereo Effect/Resonator integration and broader plugin
  compatibility coverage.
- Subjective listening evaluation.
- External CLAP hosting, proposed as an isolated tool in
  [EXTERNAL_CLAP_HOST_PLAN.md](EXTERNAL_CLAP_HOST_PLAN.md).

## Regression basis and limits

The CY7c completion records document workspace/plugin-enabled tests, strict
Clippy, native and WASM/WASI builds, Nix checks, synthetic state/event/audio
graph fixtures, and AI5f canonical regression. CY7c.7d separately records its
real Piano Stereo validation and render results. Those are evidence from the
recorded x86_64-linux environment; they do not imply testing on other
architectures or a guarantee for arbitrary third-party Guests.

No source, module, Sample, or generated audio from an external Plugin
Repository was copied into Functone. Release packaging and the v0.2.0 decision
remain separate; see [v0.2.0 Release Readiness](V020_RELEASE_READINESS.md).
