# CY7c.6c.2 — Project v2 Stereo Audio Graph

Status: **Complete** for Manifest-driven graph negotiation, internal Stereo
Planar Q4.28 Node processing, edge validation, and channel-aware preflight.
CY7c.6c.3 remains planned; public Stereo mix/output and Stereo Node, Stem, and
Exact Range rendering are not implemented.

## Channel model and scheduler

The Project JSON schema is unchanged. Each verified Manifest determines the
Node's channel count, layout, and sample format. An Instrument has no Audio
Input and one `audio` output. An Effect or Resonator has one `input` and one
`output` with the same Mono or Stereo L/R Planar Q4.28 i32 LE shape. Every
source/target edge must match exactly. There is no upmix, downmix, implicit
fan-in, sidechain, interleaving, or channel conversion.

The existing topological Scheduler retains one Node block per scheduled Node
as planar Q4.28 `[left frames][right frames]` when Stereo is selected. Stereo
chains use the CY7c.6c.1 layout-aware Production Host API; a Node keeps one
persistent Guest Instance for all channels and blocks. Fan-out reads the shared
source block and does not process that source once per edge. Event offsets and
Frame Clock remain block-relative/continuous under the existing contract.

Project Validate resolves and checks Manifest port shapes and every connection
without running Guest DSP. It reports Stereo graph support separately from
public Stereo rendering. Host buffer preflight uses checked
`capture_frames * target_channels + block_frames * (sum(node_channels) +
target_channels)`, in addition to Guest Memory reservation and Process Call
limits. A target Stereo root is rejected before Guest Create in public Render;
internal synthetic tests may capture its Planar Q4.28 channels. No Stereo
multi-root mix has been added.

## Synthetic Host/Graph results

Synthetic ABI v2 Instrument, Effect, and Resonator Bundles verified:

- Instrument → Effect and Instrument → Resonator fan-out, with the source
  processed once per block and both downstream Nodes processed independently.
- Instrument → Effect → Resonator, with known left/right formulas checked at
  all 8192 frames.
- Channel order and cross-channel arithmetic; left/right output was compared
  as raw Q4.28 values.
- Block requests 256, 512, 1024, 2048, and 4096. The Effect's Manifest limit
  clamps 4096 to 2048; the resulting output is identical across all requests.
- Diagnostics enabled/disabled gave identical PCM and total Fuel.
- Stereo→Mono connection mismatch rejected before Guest Create (ledger Fuel
  remained zero), and public Stereo final output was rejected before Create.
- Channel-aware buffer budget arithmetic and overflow rejection.

For internal fan-out inspection the test captures the first Stereo root only;
this is not a public output contract and does not perform Stereo root mixing.

## Compatibility and checks

Project v1 and ABI v1 are unchanged. Mono graphs still use the existing Mono
Host APIs, one-channel blocks, and deterministic mixer. The public Project v2
renderer, standalone Instrument CLI, Node Output, Stem, and Exact Range remain
Mono. No ABI binary layout or Project JSON fields changed.

The CY7c.6c.2 targeted tests use only generated synthetic WAT Guests. No
external Piano, Cymbalium, or SoundFont Bundle was used. Full regression
commands and outcomes:

- `nix develop -c cargo test --locked --workspace` — passed.
- `nix develop -c cargo test --locked --workspace --features plugin-wasmtime` — passed.
- Strict Clippy passed for the default and `plugin-wasmtime` workspace builds.
- `cargo fmt --all --check` — passed.
- Native release builds passed with and without `plugin-wasmtime`.
- `wasm32-unknown-unknown` and `wasm32-wasip1` workspace checks and release
  builds passed. The layout-to-ABI helper is gated to the Wasmtime feature, so
  portable targets do not retain an unused Host-only method.
- `nix flake check` passed on x86_64-linux; Nix reported the Darwin and
  aarch64-linux systems as incompatible with this host. Standard and Tiny
  package builds passed.
- `scripts/test-cy7c2b-smoke.sh`, `scripts/test-cy7c4a.py`, and
  `scripts/test-cy7c6b2-standalone.sh` passed. The CY7c.2b validation estimate
  assertion was updated from 188 to 94 calls because validation now estimates
  only the selected Output dependency closure (one 1024-frame Node over 96000
  frames); rendered output and actual scheduler counts are unchanged.
- AI5f canonical regression passed: all four WAV and five Stem WAV hashes and
  byte sizes matched their baseline. The informational W08 manifest JSON hash
  and size differ because it contains runtime report fields; its five audio
  entries match exactly.
- `git diff --check` passed.

Public render output remains mono. No external bundles or generated audio were
added to the repository.

## Handoff

CY7c.6c.3 must implement Stereo Output root mixing and publication, then wire
Stereo through Node Output, Stem, and Exact Range with PCM equality tests. The
current public Renderer intentionally refuses a Stereo final root.
