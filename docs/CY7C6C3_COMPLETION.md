# CY7c.6c.3 — Stereo Project v2 Rendering

## Scope

This milestone exposes the Manifest-negotiated planar Stereo graph from
CY7c.6c.2 through the Project v2 render paths. ABI v1, Project v1, the ABI v2
binary records, and the Mono WAV encoding contract are unchanged. Standalone
ABI v2 `plugin test` remains Mono-only.

## Output and mix contract

All roots of one Project Output must resolve to the same Manifest channel
layout. Mono roots produce Mono output and Stereo roots produce Stereo output;
mixed root layouts fail validation. There is no implicit upmix, downmix, or
automatic gain.

Each root is visited in Project-declared order. For Stereo, left and right
planar samples are accumulated independently in i64, then each channel is
saturated once to the i32 Q4.28 range. The same mixer handles one or many
roots. Existing `AudioBuffer` and WAV encoding produce PCM16 or PCM24 stereo
files; no separate interleaver was added.

## Render paths

- Full and repeated renders share the same graph scheduler and persistent
  instance lifecycle.
- Node Output schedules only the selected Node's dependency closure.
- Each Stem is an independent render target; separate Stems do not share Guest
  state. Stem artifacts carry their own `channels`, `pcm_format`, `frames`,
  `sha256`, and `bytes` metadata. One operation can contain Mono and Stereo
  Stems.
- Exact Range advances from frame zero, including earlier events and graph
  state, and captures the requested half-open range. It does not start a fresh
  Instrument at the range boundary.

## Resource and diagnostics

Preflight resolves channel shape from validated Manifests before Guest Create.
Host retained output, scheduled Node block buffers, the temporary root mix,
Guest Memory reservations, Process calls, capture channel-frames, and WAV data
bytes use checked arithmetic. Existing Resource Profile limits are unchanged.
WAV output is rejected above the existing 256 MiB data limit before Create.

`processed_frames` remains timeline frames. `processed_channel_frames` counts
samples across channels. `fuel_usage_delta()` now subtracts that field as well
as the existing Fuel counters, and detail reports preserve both units.
Diagnostics do not call Guest DSP or alter Plugin execution budgets.

## Synthetic verification

The public synthetic WAT Guests cover a Stereo Instrument, Stereo Effect, and
Stereo Resonator, including a fan-out graph and a three-root mix. They verify
L/R order and independent channel processing, repeated output, all configured
block sizes (256, 512, 1024, 2048, 4096), and Manifest clamping. Exact Range
`[257, 6000)` was compared sample-for-sample with the expected full timeline.
PCM16 and PCM24 WAV headers report two channels. A separate Stem fixture
renders one Mono and one Stereo Instrument and checks each WAV header and the
per-artifact manifest fields. A wide-mix fixture checks cancellation and final
saturation at both channel rails.

The targeted tests are:

```sh
cargo test -p functone-cli --features plugin-wasmtime cy7c6c3 -- --nocapture
```

The synthetic suite passed with two tests. Its 8,192-frame three-node graph
reported 96, 48, 24, 12, and 12 total Process calls for block sizes 256, 512,
1024, 2048, and 4096. The 4096 request was clamped to 2048 by a Manifest in
that fixture. Q4.28 channel
bytes matched at all tested sizes. A separate 1,024-frame mixed-Stem test
reported 8 total Process calls at 256 frames; its Mono and Stereo Stem WAVs
matched independently rendered Node WAV bytes. The two-Root and three-Root
mixes matched their expected per-channel sums, and mixed Mono/Stereo Output
roots failed before any Guest fuel was consumed.

## Regression results

Passed in this worktree:

- `nix develop -c cargo fmt --all --check`
- `nix develop -c cargo test --workspace`
- `nix develop -c cargo test --workspace --features functone-cli/plugin-wasmtime`
- `nix develop -c cargo clippy --workspace --all-targets -- -D warnings`
- `nix develop -c cargo clippy --workspace --all-targets --features functone-cli/plugin-wasmtime -- -D warnings`
- Native release builds with Plugin Host disabled and enabled.
- `cargo check` and release builds for `wasm32-unknown-unknown` and `wasm32-wasip1`.
- `nix flake check` and `nix build .#functone .#functone-tiny --no-link`.
- CY7c.4a and CY7c.6b.2 standalone smoke scripts.
- CY7c.2b Project v2 smoke script, including Full/Repeat, Node, Stem,
  installed resolution, Exact Range, and independent-state checks.
- AI5f canonical regression: all four WAV and five Stem artifact SHA-256 and
  byte-size expectations matched.
- `git diff --check`.

The Nix flake check did not evaluate `aarch64-linux`, `aarch64-darwin`, or
`x86_64-darwin` on this host. No external Piano, Cymbalium, or SoundFont
Bundle was used; this milestone's execution evidence is from public synthetic
Guests. Fuel is not inferred from channel count; channel-frame and memory
accounting are tracked separately.

## Limits

Stereo output does not add Stereo support to Project v1 or standalone Plugin
test. Audio fan-in, external audio input, sidechain, multiple ports, automatic
tail extension, and channel conversion remain unsupported. No real Piano,
Cymbalium, or SF2 bundle is required for this synthetic contract test.
