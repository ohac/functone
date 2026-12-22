# MP11a — Modulated Delay Early CLI Integration

## Scope and result

MP11a exposes the existing `functone-dsp::modulated_delay()` implementation
as the Early CLI Project Operation `modulated_delay`. No new DSP algorithm,
Effect Preset, Project field, external dependency, or unsafe code was added.
MP11a is Complete. MP11b, MP11c, MP11d, and MP11 as a whole remain incomplete.

The work started from `987b90f3e97e5bcf4b8b4fa9ca887612ce9bbe38` on `main`;
`origin/main` matched that commit. The configured remote is the existing SSH
remote `git@github.com:ohac/functone.git`. The four existing untracked
submission ZIPs and the `__pycache__` and MP10a `target/` directories were
left untouched and were not included in the change.

## Operation contract

`modulated_delay` is available in a normal Graph, a Sequence Renderer Voice
Graph, and the corresponding composition, Node Output, and Stem paths. It has
one required Audio input and six required finite `f64` literal parameters:

| Parameter | Contract |
| --- | --- |
| `base_delay_seconds` | positive; center delay |
| `depth_seconds` | nonnegative; both `base - depth` and `base + depth` must remain representable, and minimum delay must be at least one frame |
| `rate_hz` | `[0, sample_rate / 2)` |
| `phase_cycles` | finite; phase at input Buffer frame zero |
| `feedback` | `[0, 1)` |
| `mix` | `[0, 1]`; `0` is dry-only |

The Project Sample Rate supplies the DSP Sample Rate. The operation preserves
input channel count, start frame, and frame count. The existing DSP shares one
LFO phase among channels and processes each channel's delay state independently.
It remains Pure, and the existing Runtime Render Key includes all six values
and Sample Rate. `audio_pad` must precede the effect to provide a longer
processing interval; there is no automatic tail extension. LFO phase starts
at the input Buffer's first frame, not the absolute Project timeline frame.

`operations info modulated_delay --json`, Capabilities, Schema, Operation
Catalog, CLI Help, and the AI authoring guide describe the operation. Discovery
identifies Graph and Sequence Voice contexts, while Voice numeric parameters
may use literals or Voice argument bindings.

## Auxiliary allocation and Resource Preflight

DSP and Preflight share `modulated_delay_buffer_plan()`. The exact ring size is
`floor((base_delay_seconds + depth_seconds) * sample_rate) + 2` `f64` frames.
One ring is allocated and reused sequentially across channels. Checked
arithmetic reports its byte size separately from PCM Resource Usage. The
finite ceiling is 1,048,576 frames, at most 8,388,608 bytes (8 MiB) of `f64`
ring storage. This ceiling bounds the per-operation auxiliary delay state; it
does not change `intermediate_channel_frames` or any Resource Profile. It is
not a total process memory limit. Preflight validates it even when `mix=0`;
the ordinary Project Resource checks still apply.

The maximum is large relative to the intended short modulated delays while
retaining a small, explicit per-operation allocation bound. Exceeding the
bound is rejected before Audio rendering. Empty input still validates the
specification; the DSP itself does not allocate the ring for an empty buffer.

## Example and measurement

[`modulated_delay_project.json`](../examples/early_cli/modulated_delay_project.json)
uses GM Clean Guitar Program 28, model version 2, at 48 kHz and provides four
selectable outputs from the same source: Dry, Chorus-style, Vibrato-style, and
Flanger-style. An explicit 24,000-frame pad follows a 48,000-frame source, so
each output is mono PCM24 at 72,000 frames. These mode names describe parameter
combinations rather than new Presets or guarantees about a desired sound.

The deterministic native Release CLI measurement and full-output hashes are
recorded in [`mode_measurements.json`](../benchmarks/mp11a/mode_measurements.json).
All four renders had zero full-scale output samples. In this single local
measurement, peaks ranged from 0.4397 to 0.6341 and RMS from 0.0327 to 0.0440.
These observations are limited to the fixture and do not constitute a quality
ranking or performance claim. The recorded timing is one render per output.

## Verification

The MP11a integration tests check:

- DSP parameter validation, empty input, zero depth/rate, exact `mix=0` dry
  output, independent multichannel delay state with shared LFO phase, and
  checked ring planning/capacity.
- Graph Runtime positioning, Pure classification, Cache Key separation for
  each parameter and Sample Rate, and cached/uncached identity.
- Project rendering against direct DSP/WAV encoding, plus fail-fast rejection
  of an oversized ring even when `mix=0`.
- Sequence Voice Graph validation/rendering, selected Graph Outputs, repeated
  render hashes, Node Output and Stem byte equality, and Exact Range PCM slice
  equality.
- Operation descriptor Preflight and Discovery coverage.

Verification on NixOS x86_64 (Linux 6.18.67), with the locked workspace
toolchain and dependencies:

| Check | Result |
| --- | --- |
| `cargo test --workspace` | Passed, including the MP11a integration tests and existing workspace/doc tests. |
| `cargo fmt --all -- --check` | Passed. |
| `cargo clippy --workspace --all-targets -- -D warnings` | Passed. |
| `cargo build --workspace --release --locked` | Passed. |
| `wasm32-unknown-unknown` and `wasm32-wasip1` package checks and Release builds | Passed for core, DSP, sequence, project, and WASM packages. |
| Wasmtime `wasm-smoke.wasm` | Passed. |
| `nix flake check` | Passed. Nix's configured platform checks ran; unsupported host/platform combinations were skipped by the flake. |
| `nix build .#functone --no-link` | Passed. |
| `git diff --cached --check`, JSON parse, changed-document link review | Passed. |

The final Release CLI also passed these output regressions:

- AI5f canonical WAVs and Frequency of Blue stems: all 9 WAV hashes and
  declared byte sizes matched. The existing W08 Manifest JSON hash is
  informational and differs because its serialized metadata differs; all
  five Manifest WAV entries matched both the Manifest and their canonical
  references.
- MP8b, MP8c, MP9a, MP9b, and MP9c example WAVs matched their recorded SHA-256
  values. MP10b and MP10c comparison Projects also matched their recorded
  hashes (`026a4675…e3ffc` and `f9e43475…a2c884`).
- `benchmarks/mp10d/run_recipes.py` passed for all 7 recipes and 65 measured
  outputs; repeat hashes matched.
- `benchmarks/mp10e/verify_integration.py` completed successfully. Cold and
  warm cache integration remained valid, and its output hashes matched the
  harness's internal comparisons.
- Each of the four MP11a example outputs was rendered again by the final
  Release CLI and matched `mode_measurements.json` exactly.

The regression WAVs and JSON/CSV reports were written under `/tmp` and are not
repository artifacts.

## Remaining limitations

- Only the existing mono/multichannel Modulated Delay DSP is exposed. Stereo
  Chorus, Tremolo, Auto Pan, and effect Presets/Recipes remain future MP11
  work.
- LFO phase is shared across channels; independent channel phase is not
  provided.
- The operation's processing extent is unchanged, so a delayed or feedback
  tail is retained only when the input is explicitly padded.
- The auxiliary ring limit is separate from Resource Profile PCM budgets and
  does not bound all render-time memory.
