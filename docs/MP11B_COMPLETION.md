# MP11b — Stereo Chorus

## Result and scope

MP11b adds the Pure `stereo_chorus` DSP and Early CLI Operation by reusing
MP11a's Modulated Delay channel renderer. It adds no external dependency,
unsafe code, Resource Profile change, or Effect Preset. MP11a and MP11b are
Complete; MP11c and MP11d are Not started; MP11 remains In progress.

## DSP and parameter contract

`StereoChorusSpec` requires `base_delay_seconds`, `depth_seconds`, `rate_hz`,
`phase_cycles`, `phase_offset_cycles`, `mix`, and `sample_rate`. Feedback is
fixed to zero. Existing Modulated Delay validation applies to the shared
delay parameters: finite positive center delay, nonnegative depth with the
minimum delay at least one frame, rate in `[0, sample_rate / 2)`, finite
initial phase, and mix in `[0, 1]`. The phase offset must be finite in `[0,
1]` cycles.

For input frame `n`, Left uses
`base + depth * sin(2*pi*(phase + rate*n/sample_rate))`. Right adds
`phase_offset_cycles` to the normalized initial phase before evaluating the
same LFO. Each input channel is processed independently, with no crossfeed.
Mono is fed to both paths. Dry/Wet uses the existing linear Modulated Delay
blend. Q4.28 conversion remains the existing ties-to-even/saturating Sample
conversion, and the operation is deterministic and Pure.

The new channel helper was extracted from the existing Modulated Delay path;
its interpolation, feedback expression, sample order, and quantization order
remain unchanged. MP11a regression hashes were rerun against the Release CLI.
Phase Offset 0 matches the existing Modulated Delay output exactly for Mono
and Stereo input. Depth 0 makes both paths identical for the same Mono input.

The operation accepts one Mono or Stereo input and always produces Stereo.
For `mix=0`, Mono is duplicated and Stereo is copied sample-for-sample. Input
start frame and frame count are preserved. LFO phase is relative to the input
Buffer's first frame. No tail is added; use `audio_pad` before the operation
when a longer processing interval is wanted. Three or more input channels are
rejected.

## Resource, Graph and discovery integration

`stereo_chorus_buffer_plan()` delegates to the shared MP11a
`modulated_delay_buffer_plan()`. The one sequentially reused ring is capped at
1,048,576 f64 frames (8 MiB). This auxiliary allocation is not PCM
`intermediate_channel_frames`; normal preflight still accounts for the
always-Stereo output. Parameter checks run for empty input and `mix=0`, and
the finite ring ceiling is checked before render allocation.

The operation is integrated in normal Graphs, Composed Graphs, and Sequence
Voice Graphs. Channel inference changes Mono/Stereo input to two output
channels, so a following Mix Matrix sees two columns per input. Existing
stereo Voice and Note Pan restrictions remain in effect. Runtime identity
includes all six parameters and Sample Rate. Capabilities, Schema, Operation
Catalog, CLI Discovery, the authoring guide, and example discovery describe
the new operation.

## Example and measurement

[`stereo_chorus_project.json`](../examples/early_cli/stereo_chorus_project.json)
uses GM Clean Guitar Program 28 Version 2 at 48 kHz. It provides Dry, a Mono
Modulated Delay reference, and Stereo Chorus offsets 0, 0.25, and 0.5. An
explicit 24,000-frame pad produces 72,000-frame Stereo outputs. It also
contains a valid Stereo-to-Mono Mix Matrix dimension check.

[`run_measurements.py`](../benchmarks/mp11b/run_measurements.py) rerenders the
five graph outputs to a caller-selected directory and records deterministic
PCM24 measurements as JSON: output dimensions, bytes, SHA-256, peak, RMS,
encoded full-scale count, stereo correlation, Mid/Side RMS ratio, mono
fold-down RMS, and one process-inclusive wall-time observation. WAV outputs
are not stored in the repository. The measured values and environment are
recorded in [`measurements.json`](../benchmarks/mp11b/measurements.json).

The fixture and measurement do not establish universal perceptual quality.
The correlation and Side/Mid values depend on the chosen short guitar signal;
they are descriptive only. PCM24 full-scale count is not an internal Q4.28
saturation count, and the single wall-time observation is not a performance
claim.

For this single NixOS x86_64 run, all five files were Stereo PCM24 at 48 kHz,
72,000 frames, 432,044 bytes, with no encoded full-scale samples. The
measurements were:

| Output | Peak | RMS | L/R correlation | Side/Mid dB | Mono fold-down RMS | Process-inclusive wall ms | SHA-256 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| Dry | 0.63409 | 0.04403 | 1.0000 | — | 0.04403 | 5.491 | `814cc9a0e458d48d3372fe12c739cde009ffd51ca2f3f89d59fecc4e386b6ec1` |
| Mono Modulated Delay | 0.44386 | 0.03274 | 1.0000 | — | 0.03274 | 8.976 | `8a117c835430ed8d184adb8f3d4ef4fb673ad1f59d505eb118b46120d407be5f` |
| Stereo phase offset 0 | 0.44386 | 0.03274 | 1.0000 | — | 0.03274 | 10.170 | `8a117c835430ed8d184adb8f3d4ef4fb673ad1f59d505eb118b46120d407be5f` |
| Stereo phase offset 0.25 | 0.44386 | 0.03273 | 0.8492 | -10.885 | 0.03147 | 9.949 | `b675c15f45acade4ae8fce633cc5b10b089b221067ed7f6c727bd24d501c4de6` |
| Stereo phase offset 0.5 | 0.44386 | 0.03337 | 0.8534 | -10.999 | 0.03212 | 9.858 | `4b489b44c006987be91e0f8268c0cb21e953d1175d3faadba3a39d9551d855e2` |

The MP11a mono fixture's four Release WAVs were rerendered and retained their
recorded hashes: Dry `79ccf8be…66344b2`, Chorus `be596ca6…a8a2713`, Vibrato
`223bbddf…c67f5c9`, and Flanger `428f587a…f85959c0d`.

## Verification

Automated DSP tests cover Mono/Stereo dimensions, >2-channel rejection,
exact dry-only behavior, phase-offset-zero parity with Modulated Delay,
zero-depth behavior, silent/empty/short buffers, changed stereo motion,
absence of crossfeed, parameter and ring-limit rejection, ring-limit
boundary, and cache-key separation for all parameters and Sample Rate.
CLI tests cover discovery, the comparison Project, deterministic stereo
renders, Offset 0 equality with the Mono reference, Exact Range PCM slicing,
Node Output, Stem Output, Sequence Voice Graph output-channel inference,
invalid offset and oversized `mix=0` preflight rejection, and following Mix
Matrix dimensions. Verification was performed on NixOS x86_64 (Linux
6.18.67) with the locked workspace toolchain and dependencies:

| Check | Result |
| --- | --- |
| `cargo fmt --all -- --check` | Passed. |
| `cargo test --workspace --locked` | Passed after the final DSP helper refactor. |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | Passed. |
| `cargo build --workspace --release --locked` | Passed. |
| `wasm32-unknown-unknown` workspace check and Release build | Passed. |
| `wasm32-wasip1` workspace check and Release build | Passed. |
| `wasmtime run target/wasm32-wasip1/release/wasm-smoke.wasm` | Passed. |
| `nix flake check` and `nix build .#functone --no-link` | Passed for x86_64-linux; the flake reported aarch64-darwin, aarch64-linux, and x86_64-darwin as incompatible with this host and omitted them. |
| Canonical WAV / Stem regression | Passed: all 9 WAV hashes and sizes, including the 5 Manifest-declared stems. The existing Manifest JSON hash remains informational and differs in serialized metadata. |
| MP8b / MP8c / MP9a–MP9c / MP10b / MP10c example WAVs | Passed; all seven expected SHA-256 values matched. |
| MP10d Effect Recipes | Passed: 7 recipes, 65 measured outputs, repeat hashes matched. |
| MP10e integration and persistent-cache harness | Passed: cache-off/cold/warm output parity, expected cache hits, stems, nodes, and Exact Range checks. |
| MP11a four-output WAV regression | Passed; all four recorded SHA-256 values matched. |
| JSON, Markdown links, `git diff --check` | Passed after the final documentation edit. |

## Remaining scope

The operation is a single modulated delayed signal per channel; it is not a
multi-voice chorus. It has no feedback, Width parameter, independent waveform
choice, or automatic tail extension. Tremolo, Auto Pan, and Effect Presets or
Recipes remain MP11c/MP11d work.
