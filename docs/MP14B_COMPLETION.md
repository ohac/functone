# MP14b — Standalone Ride Cymbal WASM Source Plugin

## Status and scope

MP14b adds an independent `wasm32-unknown-unknown` Source bundle at
`plugins/ride-cymbal/`. It uses the existing ABI v1, portable Plugin SDK, and
Native Wasmtime Host. It does not change the Functone Project Format, Production
DSP, GM Percussion mapping, or ABI. The Plugin is explicitly authorized with
`--plugin-bundle`; a Project by itself grants no execution permission. It is
classified Impure by the Host even though the Manifest declares the algorithm
deterministic.

MP14a and MP14b are Complete after the checks listed below. MP14c, MP14d, and
MP14 overall remain incomplete. MP13 remains Complete; AI5d, M5.1, and H.3
retain their prior status.

## Source model

The Guest has 24–48 decaying second-order modes (36 by default). Create computes
each mode's non-integer frequency, radius, recurrence coefficients, strike
weight, spectral weight, seeded phase, and velocity response. Process advances
the recurrence and does not call trigonometric functions per sample. Frequency
is capped at 0.47 of the current sample rate. A 48-slot fixed state array is
used; only the selected modes are summed.

Two independently filtered noise bands provide a short high-frequency strike
and a broader, longer metal wash. A shared seeded xorshift stream drives them.
Both bands have their own low/high filter state and decay envelope. The modal
and Noise state continues over Process blocks; start-frame continuity and
unchanged context/Parameters are checked. Velocity changes both the overall
excitation (`velocity^0.78`) and the high-mode balance. Seed changes modal phase,
mode variation, and Noise sequence. This is a compact algorithmic model, not a
physical cymbal, room, or sampled instrument.

| Static Parameter | Range | Default | Role |
|---|---:|---:|---|
| `brightness` (f64) | 0–1 | 0.65 | Tilts modal and Noise-band energy toward high frequencies |
| `decay_seconds` (f64) | 0.25–12 | 5 | Sets frequency-dependent modal and Noise decay coefficients |
| `strike_position` (f64) | 0.05–0.95 | 0.28 | Changes mode excitation weights |
| `bell_mix` (f64) | 0–1 | 0.25 | Emphasizes the lower modal region as a bell-like component |
| `mode_count` (i64) | 24–48 | 36 | Number of active inharmonic modes |

All floating values must be finite. Parameters are static for a Note; there is
no automation. The Guest clamps the summed signal to ±3 before ties-to-even
Q4.28 conversion. This is not a PCM24 normalization stage.

## Block/Fuel boundary

The public ABI still accepts at most 4096 frames per Process request, and the
Guest still accepts that ABI maximum. Measurements showed that 48 modes in a
single 4096-frame Guest export can exceed the existing 10,000,000 Fuel budget.
The Host now preserves the public 1–4096 request contract but divides requests
larger than 2048 into ordered Guest exports of at most 2048 frames, collecting
their contiguous output. Fuel remains 10,000,000 per Guest export; the Host's
64 MiB memory cap, no-import policy, one-active-instance limit, and ABI block
limit are unchanged. This relies on the Plugin's block partition invariance,
verified across 1, 64, 512, 2048, and 4096-frame Host requests. Fuel bounds
Guest instructions, not wall-clock time.

The implementation uses two Noise bands: a third band increased the per-block
work without adding a required contract, so the smaller model was retained.
Even with two bands, 48 modes in a single 4096-frame export exceeded Fuel in
measurement, which is why the Host's internal 2048-frame dispatch is part of
this milestone. This change affects only the Wasmtime Host adapter.

## Tail and extent

The Plugin cannot request a tail or extend a Sequence/Root extent. The Project
uses the existing Voice Envelope Release to plan audio after the Note Gate.
The example has four hits at one-second intervals, a 0.25-second Gate, and a
240,000-frame (5-second at 48 kHz) Release. Its mono PCM24 output is 396,001
frames (8.25002 seconds), ending at the final Note's planned Gate plus Release.
The cymbal's decaying output is subject to that Release envelope. A separate
fixture with a one-frame Release ends at 192,000 frames; a short Gate/Release
cannot preserve the Plugin's long decay. No unbounded tail is produced.

## Measurement

Re-run the independent harness using the commands in
[`benchmarks/mp14b/README.md`](../benchmarks/mp14b/README.md). It renders
Plugin and existing GM Ride Bow (Program 51) at 44.1, 48, and 96 kHz, velocities
0.20/0.55/0.90, for equal 1.25-second observations. The Plugin and GM source
models do not have the same internal construction or natural decay, so the
comparison does not assert equivalent instruments or rank sound quality.

At 48 kHz and velocity 0.55, Plugin Peak/RMS/Crest were 0.53223/0.10692/4.98;
GM Ride Bow measured 0.58436/0.07793/7.50. The Plugin's onset/tail spectral
centroids were 5.462/3.777 kHz; GM Ride Bow measured 4.010/4.656 kHz. The
Plugin's 1.25-second observation did not cross the harness's first-window
relative −20 dB RMS threshold; GM Ride Bow crossed at 1180 ms. That Plugin
result is censored by the finite observation, not proof of infinite or
superior sustain. These numbers describe this exact fixture and window only.

The Plugin's maximum observed Peak in the 9-case grid was 0.85796 (96 kHz,
velocity 0.90); it had zero PCM-full-scale samples and zero signed Q4.28
endpoint samples in those cases. The recorded 48-mode, 4-second render took
85.032 ms in one harness run at velocity 0.55; its 1-second/0.90 case took
62.893 ms. The benchmark process reported 18,936 KiB Peak RSS. These are
single-run host measurements, not real-time guarantees or isolated Guest
memory measurements.

The full CSV records contain 18 comparable rows (9 per source), 20 ms decay
windows, repeat hashes, and spectral-band energies. The variation test confirms
that changing each of the five Parameters, the seed, or Velocity changes the
output hash.
At 48 kHz, 0.55 velocity, the Plugin Peak/RMS in the 1.25-second grid was
0.53223/0.10692; the checked 4-second maximum-mode case has hash
`58bd0ab73e971c3b0a3a7741d34518d2a0972aa9307e887b7e7d949cd9e131bf`.
The block-partition hash is
`775d4b5e3fcbb0b784ed6e436c9d5d2d3f68af515e99fd2f1644e41b2514239a` for all
five tested partition sizes.

## Bundle and Project

`plugins/ride-cymbal/build.sh` builds the independent crate offline for
`wasm32-unknown-unknown`, updates the Manifest SHA-256, and regenerates the
Project identity. The public Project is
[`ride_cymbal_plugin_project.json`](../examples/early_cli/ride_cymbal_plugin_project.json).
It deliberately uses a melodic Source Note because the current Plugin Source
contract rejects GM Percussion Notes. MP14b does not assign this Plugin to GM
Program 51 or to any other percussion key.

The checked module is 57,970 bytes with SHA-256
`67821e47b829b9e27c31b78f177b2d5caaf8464c0b21d4aa62828a8ad1eb5110`. The Guest reserves a fixed 512 KiB static
state region, well below the unchanged Host 64 MiB linear-memory limit. The
Host still owns allocation and ABI pointer validation; the Guest uses its
existing bounded SDK-facing memory adapter.

The CLI integration smoke verified `plugin inspect`, Project Validate and
Render, repeated render identity, Exact Range vs Full Render crop, Node Output,
Stem, invalid Parameter rejection, and retained `ft play` WAV using a mock
player. It also exercised a shortened Release to demonstrate extent
truncation. No audio device was required. The full example WAV SHA-256 from
that run was
`dcc8b599f9b2a20dcc64879547eabff7aec4ee0a2af4e809bf449da8c8602b24`.

## Checks and remaining constraints

Completed checks on NixOS x86_64-linux:

- `cargo test --workspace --locked --offline` — passed.
- `cargo test -p functone-plugin-host --features wasmtime --locked --offline`
  — 8 passed, including Fuel trap isolation, memory limit, parameterized WASM,
  and deterministic block partition tests.
- `cargo test -p functone-cli --features plugin-wasmtime --test
  mp13b_plugin_source --locked --offline` — 2 passed.
- Strict Clippy across default workspace targets, Wasmtime-enabled Host
  tests/build, the standalone wasm32 Plugin, and measurement harness — passed.
- Rust format checks — passed.
- Native workspace Release and Wasmtime-enabled CLI Release — passed.
- Workspace WASM and WASI checks and Release builds — passed. The existing
  `wasm-smoke.wasm` ran under Wasmtime successfully.
- `nix flake check`, standard Plugin-enabled package build, and
  Plugin-disabled `functone-tiny` build — passed. Standard package `functone`
  inspected the Ride Manifest; `ft --version` worked in standard and tiny
  shells. Tiny correctly rejected Plugin inspection with the runtime-disabled
  diagnostic. Flake evaluation reports aarch64-linux, aarch64-darwin, and
  x86_64-darwin as incompatible and therefore untested.
- AI5f canonical 9 audio artifacts — all hashes and sizes matched.
- MP14a baseline harness ran twice; 50 cases per run and repeated PCM hashes
  were stable.
- The final bundle-backed Project integration smoke passed as summarized
  above.

The independent measurement crate is not part of root workspace cross-builds.
Build it explicitly with its locked standalone manifest. The normal Plugin
Host restrictions and tests remain authoritative. The Plugin is mono, Source
only, Note-scoped, non-automatable, and cannot choke another active Note. It
does not model cymbal articulation events, external assets, stereo mic/room
placement, or an unbounded decay tail. Future Hi-Hat/Crash work and any GM
mapping belong to later MP14 milestones.
