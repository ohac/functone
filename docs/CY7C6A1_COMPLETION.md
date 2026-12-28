# CY7c.6a.1 — Stateful Process Block Control

Status: Complete. This records only the first CY7c.6a stage. CY7c.6a as a
whole remains in progress; lifecycle Fuel diagnostics and broader policy
measurements remain for later stages. CY7c.6b and CY7c.6c are unchanged.

## CLI and scheduling contract

Project Format v2 `project render`, `project validate`, Node Output, Exact
Range, and `stems render` accept:

```sh
functone project render song-v2.json --plugin-block-frames 1024 --json
functone project validate song-v2.json --plugin-block-frames 1024 --json
functone stems render song-v2.json --output-dir stems-new \
  --plugin-block-frames 1024 --json
```

Accepted values are 256, 512, 1024, 2048, and 4096. Empty, signed, malformed,
overflowing, unsupported, missing, or duplicate values fail before Guest DSP.
The option is Project v2-only; legacy/v1 CLI parsing rejects it as unknown.

For a render target, one common block size is used for the entire selected
Audio dependency closure:

```text
effective = min(requested host ceiling or 4096,
                every selected Manifest max_block_frames,
                ABI maximum 4096)
```

The same effective value is sent in Instrument Create Config and bounds each
Process call. A request above a selected Manifest cap is clamped. Existing
defaults remain unchanged: with no option the Host ceiling is 4096, and the
selected Manifest minimum continues to determine the actual block. Stem Render
uses one common size across its stem targets (the minimum of all participating
Plugin caps), so every Stem follows the same Host block policy.

The JSON render summary keeps existing fields and adds
`requested_plugin_block_frames` (`null` when unspecified),
`effective_plugin_block_frames`, and
`manifest_limited_plugin_block_frames`. Existing `process_calls` is the actual
number of successful Process calls. Validate reports the requested/effective
size and a call estimate while keeping `guest_dsp_executed: false`.

## Synthetic regression

`scripts/test-cy7c2b-smoke.sh` exercises the production Wasmtime Host with the
tracked synthetic CY7c.1 Resonator and CY7c.5a mono Effect. It compares a
fan-out Instrument → two Effect graph at each supported Host size, then checks
Manifest clamping, Full/repeat, Node, Stem, Exact Range, event validation,
Reset/Strike state, and output protection on Resource/Fuel failure. PCM24 WAV
files are byte-compared. The synthetic Fan-out fixture removes an obsolete
`feedback-2` node before wiring its two branches so the graph remains a valid
DAG with one input per Effect.

For the 96,000-frame, three-Node fan-out render, actual Process calls were:

| Requested/effective frames | Process calls |
| ---: | ---: |
| 256 | 1125 |
| 512 | 564 |
| 1024 | 282 |
| 2048 | 141 |
| 4096 | 72 |

All five sizes produced PCM24 WAV SHA-256
`5d6e1d56c7a50a2fab7ebdc605c37c19eb6ecfa3eea45ac70986aa9d2cc6587a`; the
smoke uses `cmp` on the complete WAV bytes for every size. A separate render
requested 4096 with one Effect capped at 512; the summary reported effective
512 and `manifest_limited_plugin_block_frames: true`, its call count was 564,
and its PCM24 output matched the 4096 baseline. The Instrument→Effect→Effect
and fan-out outputs also remained equal across Full/repeat, Node, and Stem;
Exact Range bytes matched the corresponding Full-render interval.

The existing fuel-exhaustion fixture still fails rather than publishing a
partial WAV, and its pre-existing output protection check passed. No Fuel,
Memory, ABI, Project Format, Manifest, or output-publication limit was raised.
Create and Process remain contiguous and share one Sample clock; the current
Event offset/sequence conversion and Reset contract were not changed.

## Verification results

Implementation reuses the Project v2 Scheduler and Production Plugin Host;
there is no second Host or per-Node asynchronous scheduler. Full Render, Node
Output, Exact Range, and Stems use the same target scheduler.

- `nix develop -c cargo fmt --all --check` — passed.
- `nix develop -c cargo test --workspace` — passed.
- `nix develop -c cargo test --workspace --features functone-cli/plugin-wasmtime` — passed.
- `nix develop -c cargo clippy --workspace --all-targets --features functone-cli/plugin-wasmtime -- -D warnings` — passed.
- Native Release, Plugin-enabled CLI Release, WASM Release (`wasm32-unknown-unknown` and `wasm32-wasip1`), and both target checks — passed.
- `nix flake check` — passed on `x86_64-linux`; Nix reported `aarch64-linux`, `x86_64-darwin`, and `aarch64-darwin` as incompatible/unrun systems.
- `nix build .#functone --no-link` — passed.
- `nix develop -c bash scripts/test-cy7c2b-smoke.sh` — passed, including Project v2 Audio Graph/fan-out, Manifest clamp, Full/repeat, Node, Stem, Exact, and failure-output protection.
- `nix develop -c python3 scripts/test-cy7c4a.py` — passed. The pedal fixture produced the same Q4.28 SHA-256 (`d478aace92a68966350462bb318bbe019b18a98e4b8233d52ab4cfc24aba6a7f`) at all five sizes. Process calls for 8,193 frames were 33, 17, 9, 5, and 3 at 256, 512, 1024, 2048, and 4096 respectively. Its PCM24 renders matched, its Manifest-clamped 4096 request matched at effective 512, and Exact Range matched the corresponding Full slice.
- `nix develop -c python3 benchmarks/ai6b4a/run_canonical_regression.py --binary target/release/functone --output /tmp/cy7c6a1-ai5f-results.json` — passed all four canonical WAVs and five canonical Stems, with all expected SHA-256 values and file sizes. The generated Stem manifest itself is informational and has a different hash/size from the older canonical manifest; its listed Stem WAV hashes and sizes match the canonical artifacts.

The CY7c.2b smoke’s 96,000-frame three-Node PCM24 fan-out output hash was
`5d6e1d56c7a50a2fab7ebdc605c37c19eb6ecfa3eea45ac70986aa9d2cc6587a` for all
five block sizes. The actual Process call counts were 1125, 564, 282, 141, and
72 respectively. `cmp` also confirmed Full/repeat, Node/Stem and Exact Range
slice equality. Requesting 4096 with a selected Manifest capped at 512 reported
effective 512 and 564 calls, and matched the 4096 baseline byte-for-byte.

The synthetic Host fixtures covered stateful Instrument, Event boundary and
sequence ordering, Pedal Step/Ramp, Reset, Instrument→Effect/Resonator, fan-out,
distinct Manifest limits, and existing Fuel failure handling. Validation
reported `guest_dsp_executed: false`. CY7c.5a Host runtime coverage passed in
the workspace Plugin Host tests. No external Cymbalium or Piano bundle was
added or used.

## Failure and resource contract

Invalid values fail during CLI parsing, before rendering. Effective block size
is bounded by the request, the selected Plugin Manifest limits, and ABI v2's
4096-frame maximum. The same effective value is used in Create Config and
Process sizing; Process-call preflight uses that value. Existing per-call,
per-Instrument, and per-Project Fuel policies, Memory limits, instance limits,
and atomic WAV publication remain unchanged. Fuel Exhaustion still fails the
render and protects an existing destination.

## Handoff

CY7c.6a.2 should measure block size jointly with finite Process Fuel policy,
including smaller-block Host overhead and per-call/instrument/project budget
interaction. CY7c.6a.3 should add lifecycle Fuel distribution, exhaustion-frame,
linear-memory, and execution-time diagnostics. No default block or Fuel value
was changed here.
