# CY7c.2b — Project Format v2 Integration

## Delivered

- Added a separate strict `format_version: 2` parser and finite event graph subset. Project v1 code paths remain selected for version 1 and were not rewritten.
- Added an explicit Event Producer → ABI v2 Instrument connection, integer-frame events ordered by `(absolute_frame, sequence)`, static parameters, Plugin identity, seed, and mono output selection/mix.
- Added v2 Plugin Store installation and resolution. Explicit Bundles take priority; otherwise an identity-matching local Store or PM5 Registry v1 entry is revalidated. Manifest v2 is kept separate from v1 resolution.
- Added validation/preflight without Guest DSP, bounded event/output/process/memory checks, and Plugin capability checks.
- Connected Full Render, Exact Range, top-level Node Output, and Stem Render to the same persistent Instrument Host API. Independent output targets create independent Instances.
- Added JSON summaries for validation, render, and v2 Stem render. Successful WAV publication follows completed Guest processing and encoding.

## Scheduler and state

The scheduler processes a selected target from frame zero through the requested end. Exact Range crops after state reconstruction, including earlier Strike, Choke, and Reset events. Events at a process boundary enter the next block at offset zero. The scheduler chooses the smallest Manifest block cap among selected Instruments, never exceeding 4096 frames. Within each Instrument, all connected Events are delivered to the same ABI v2 Instance across blocks. Different Nodes receive separate Stores and Guest state.

The project renderer does not use the persistent Sequence Renderer cache for v2 Plugins. The shared render-local Wasmtime runtime can reuse compiled Module code while keeping each Instrument Store, Memory, allocator, Fuel state, and DSP state separate.

## Limits

The implemented early subset caps Project JSON at 16 MiB, Nodes at 16, Instrument Nodes at 16, Event Producers at 16, total Events at 100,000, Outputs at 16, aggregate declared Guest Memory reservation at 256 MiB, and Project Process calls at 1,000,000. Manifest limits still apply per Instance, including 64 MiB maximum Guest Memory and 4096 frames per Process. Fuel stays under the existing ABI v2 Host ceilings. Validate does not execute Guest DSP.

## Verification evidence

A temporary Manifest v2 Bundle was made from the tracked CY7c.1 synthetic
resonator WASM. All generated Bundle, Store, Project, and WAV artifacts were
kept under `/tmp` and are not part of the commit.

- `project validate --json` passed with `guest_dsp_executed:false`.
- Explicit Bundle Full Render succeeded for 96,000 frames and six Events. WAV
  SHA-256: `04af49af7d86ee33d2a9ef02a1771e2291c15155166af13782b1e700bccb55f3`.
- A second Full Render, Node Output, Stem output, and isolated installed-Store
  resolution produced that same WAV hash.
- A 512-frame Manifest block cap produced byte-identical PCM to the 4096-frame
  cap. The 4096-frame run used 24 Process calls and 57,151,867 Fuel; the
  512-frame run used 188 Process calls and 56,767,691 Fuel. Fuel is an
  instruction budget, not a wall-clock guarantee.
- JSON summaries include configured per-call, per-Instrument and per-Project
  Fuel ceilings, Project aggregate consumption, and per-Node Create/Process/
  Destroy Fuel deltas. In the two-Stem test, `resonator` used 57,151,867 Fuel
  and `isolated-quiet` used 54,571,069 Fuel.
- Exact Range `[5000,85000)` byte-matched the corresponding Full Render PCM
  slice. Range WAV SHA-256: `d0dc00a63408034b3fc6c416b144f7cadb6ba3f15f1c73a516f0a2f110fd6935`.
- The empty-event second Instrument Node rendered silence while another Node
  using the same compiled Module was struck, confirming separate state.
- Wrong Module hash and exhausted Fuel both failed without changing an
  existing destination WAV. A Plugin-disabled CLI rejected v2 Guest execution.
- `nix develop -c cargo test --workspace` — passed; `cargo test --workspace
  --features functone-cli/plugin-wasmtime` — passed.
- Strict Clippy passed with the Plugin feature disabled and enabled. Native
  workspace release and Plugin-enabled CLI release builds passed.
- Workspace `wasm32-unknown-unknown` and `wasm32-wasip1` check/release builds
  passed.
- `nix flake check` passed on x86_64-linux. Nix reports that aarch64-linux,
  aarch64-darwin, and x86_64-darwin were omitted by the flake's system set.
- Standard `functone` and `functone-tiny` Nix package builds passed.
- AI5f canonical regression passed all four WAVs and five Stem WAVs with the
  recorded SHA-256 values and byte sizes. Its Stem Manifest JSON hash/size
  difference remains informational; the manifest's WAV entries matched their
  generated artifacts and the canonical WAV hashes.

The reusable smoke script is `scripts/test-cy7c2b-smoke.sh`. It builds the
Guest and Plugin-enabled CLI inside the Nix development environment, creates a
temporary Bundle and Store, and compares Full, repeat, range, node, stem,
installed-resolution, small-block, and independent-state outputs.

## Compatibility and limits

Manifest v1 and ABI v1 paths remain in their existing renderer and manager routes. v2 installation/resolution is explicit by Manifest/ABI version. There is no Effect/Resonator execution, audio input, stereo execution, Preview Range, automatic tail extension, state snapshot, multiple-Producers-to-one-Instrument merge, or Cymbalium adapter. Render reports currently summarize v2 plugin/fuel/cache data; Stem JSON reports aggregate fuel and output hashes. A full shared multi-target runtime graph scheduler is not introduced.

CY7c.2b is complete. CY7c.3 and later remain untouched.
