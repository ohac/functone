# CY7c.7d — Real Stereo Plugin Integration Verification

## Result

**Complete for the available `functone-piano` Stereo development Bundle.** The
Bundle passed Manifest and Module validation, Project v2 Validate, and real
Project v2 Stereo rendering. PCM24 output was byte-identical for effective
block sizes 256 and 512; requested sizes above 512 were safely clamped by the
Manifest to 512 and produced the same PCM. Full, Repeat, Node, Stem, and Exact
Range were checked, along with PCM16, two Stereo roots, mixed Mono/Stereo
Stems, and mixed-root rejection. No Production code or external Repository
file was changed.

CY7c.7a's only recorded Blocker, this Bundle's former `stereo` layout spelling,
was resolved in the available external checkout by the time of this test. The
external checkout advanced during this task from the initially observed
`0508d50b4e4cb0f7742730860ef60225c4fd934a` to
`95d44197a406b3b6ea78d49493bc51dd044b0055`; the latter declares `stereo_lr`.
This task did not change that checkout. At the final external status check,
the tracked worktree and index were clean; eight untracked
`projects/pn17e_*.json` files had appeared and were left untouched. Synthetic
evidence is not used in place of the real Bundle results below.

## Bundle and authorization

| Field | Observed value |
|---|---|
| Manifest / ABI | v2 / v2 |
| Plugin ID / Version / Kind | `functone.dev.piano.v2` / `0.1.0` / `instrument` |
| Audio ports | no input; output `audio`, 2 channels, `stereo_lr`, `q4_28_planar_i32_le` |
| Events | `note_on`, `note_off`, `pedal`, `all_notes_off`, `reset` |
| Parameters | `preset`: `balanced_grand`, `bright_grand`, `mellow_grand`; `output_gain`: f64 0..1, default 0.06 |
| Resources | 64 MiB Guest reservation; 512 max Block Frames; 1024 Events/Block; 0 external Asset bytes |
| Module | 461,180 bytes; SHA-256 `f964d3734dd6e41bf0136cb2a6c7d2723be2ca6e9957f588251e8f0de05addad` |
| Manifest | SHA-256 `a84bfad6b75a74118daef35bb8f8ebb5d8d7b0cd37c608bae76abafc5a69172e` |

`plugin inspect --json` reported a valid v2 Manifest, valid Module structure,
and a Stereo-capable Project v2 path. It reported Standalone Instrument Test
as unsupported for this Stereo output and its declared `all_notes_off` event.
The Manifest's `allowed_values` for `preset` were exposed in Inspect. A local
install into an isolated `/tmp` Plugin Store followed by
`plugin verify functone.dev.piano.v2 --version 0.1.0 --json` returned
`valid: true` with verification scope `manifest_and_module_hash_integrity`;
Verify did not run Guest DSP. Project Validate also succeeded with
`guest_dsp_executed: false`, effective block 512, one Instrument, 48,000
timeline frames, and a 64 MiB Guest reservation.

An invalid `preset` value was rejected by Project Validate with its parameter
ID and allowed-value list before Guest DSP. A separate render with an explicit
one-Fuel call limit failed during the `abi_version` lifecycle stage and left
no WAV at the requested new output path. The failure was classified as
`plugin_fuel_exhausted`; no partial output was published.

## Real Project v2 render

The fixture is a 48 kHz, 48,000-frame Project with two overlapping notes and
two Note Off events. It uses the explicit Bundle path and does not modify or
install into the external checkout. The Plugin was executed through the
Production Project v2 renderer.

| Requested Block | Effective Block | Process Calls | Total Guest Fuel | PCM24 SHA-256 |
|---:|---:|---:|---:|---|
| 256 | 256 | 188 | 4,767,742,591 | `5edb71161e1b28ef737da4edb0bfc7e96de28590648699cfe8af33530c27cd34` |
| 512 | 512 | 94 | 4,767,533,139 | `5edb71161e1b28ef737da4edb0bfc7e96de28590648699cfe8af33530c27cd34` |
| 1024 | 512 (Manifest clamp) | 94 | 4,767,533,139 | same |
| 2048 | 512 (Manifest clamp) | 94 | 4,767,533,139 | same |
| 4096 | 512 (Manifest clamp) | 94 | 4,767,533,139 | same |

The output was a two-channel PCM24 WAV with 48,000 frames. Left and Right
contained different, non-silent samples. Full and Repeat, Full and Node Output,
and Full and the `piano` Stem were byte-identical at PCM24. Exact Range
`[8192, 40000)` matched the corresponding Full PCM slice. PCM16 rendered two
channels and had SHA-256
`082322c143a2130ee76b628254bfc83388263eebcb67d9b80c4c056223b476bc`;
PCM24 had SHA-256
`5edb71161e1b28ef737da4edb0bfc7e96de28590648699cfe8af33530c27cd34`.

Diagnostics ON/OFF produced byte-identical PCM24 and identical total Fuel
`4,767,533,139`. At the 512-frame setting, diagnostics measured 94 successful
Process calls, 48,000 time-axis frames / 96,000 channel-frames, 4,760,959,619
Process Fuel, and a maximum Process Call of 257,822,540 Fuel. Lifecycle Fuel
was Create 6,406,554, Destroy 12,462, Allocation 154,502, Reset 0, and Other
2. Guest Linear Memory began at 1,376,256 bytes, peaked/finalized at 1,703,936
bytes, and was below the 67,108,864-byte Manifest reservation. Guest Process
elapsed time was 196.0 ms; overall render time was 365.9 ms in this run. These
times are local observations, not performance guarantees. The 1,000,000,000
per-call hard ceiling was not changed or reached.

## Stereo graph semantics

- Two Stereo instances using the same real Bundle and a shared Event Producer
  were mixed as two Stereo roots; the render retained two channels and used
  188 Process calls (94 per instance). Its PCM24 SHA-256 was
  `e240990b9ad5fbe751533c32dedb0004634daf6f28ac0929883d848f8a96c8ba`.
- A Project with a Stereo Piano root and a Mono Piano root was rejected during
  Project Validate with `Project v2 Output roots have incompatible channel
  layouts`, before DSP.
- A Stem operation over a Project with one Stereo Piano and one Mono Piano
  emitted the Stereo `piano.wav` as two channels and the Mono `mono.wav` as
  one channel.
- Fan-out through a real Stereo Effect/Resonator Bundle was not tested because
  no compatible external Stereo Effect/Resonator Bundle was available in the
  inspected checkout. The Instrument's direct Stereo output and multi-root
  mixing were tested; synthetic 6c regressions remain separate coverage.

## Fuel, failure, and scope

CY7c.7b's policy was used unchanged: v2 Process uses the actual-frame-aware
default, lifecycle calls default to 10,000,000, the per-call hard ceiling is
1,000,000,000, and per-Instance / per-Project budgets remain finite. Explicit
per-call input remains a fixed value. The observed maximum Process Call at
512 frames was below the hard ceiling. No Fuel retry or hidden Block change
was used. The explicit one-Fuel failure above verified non-publication; no
Guest Trap or Memory-limit failure injection was performed for this external
Bundle.

All generated Projects, WAVs, reports, and the isolated Plugin Store were
written under `/tmp`. The external checkout was read-only in this task. The
available external Bundle required no local Manifest repair. CY7c.7a is now
Complete for its documented preflight scope because its only compatibility
blocker was removed and the real Stereo Bundle was exercised. CY7c as a whole
remains **In Progress**; later roadmap items remain untouched.

## Regression

Passed on this `x86_64-linux` host:

- `nix develop -c cargo fmt --all --check`
- `nix develop -c cargo test --workspace`
- `nix develop -c cargo test --workspace --features functone-cli/plugin-wasmtime`
- Strict Clippy, default and `plugin-wasmtime` configurations
- Native release builds, default and `plugin-wasmtime` configurations
- Workspace check and release build for `wasm32-unknown-unknown` and
  `wasm32-wasip1`
- `nix flake check`; Standard and Tiny package builds
- `nix develop -c bash scripts/test-cy7c2b-smoke.sh`
- `nix develop -c python3 scripts/test-cy7c4a.py`
- `nix develop -c bash scripts/test-cy7c6b2-standalone.sh`
- AI5f canonical regression via
  `benchmarks/ai6b4a/run_canonical_regression.py`: all 4 canonical WAV and 5
  Stem artifacts matched their expected SHA-256 and byte sizes
- Real Bundle Inspect / Verify / Validate / Full / Repeat / Node / Stem /
  Exact Range, PCM16/PCM24, block requests and clamping, diagnostics
  equivalence, channel separation, two Stereo roots, mixed-root rejection,
  mixed Mono/Stereo Stems, invalid Parameter rejection, and Fuel failure
  output protection

The Nix flake check evaluated/built its configured `x86_64-linux` checks and
omitted `aarch64-linux`, `aarch64-darwin`, and `x86_64-darwin`. No results are
claimed for those Platforms. A compatible external Stereo Effect/Resonator,
real Stereo fan-out, registry resolution for this Bundle, Trap injection, and
subjective listening were not tested.
