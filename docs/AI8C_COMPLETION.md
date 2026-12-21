# AI8c — Long-form Rendering and Memory Efficiency

Status: **Complete**. AI8a–AI8c are Complete; AI8d is Not started and AI8
remains in progress. AI5d remains Deferred. M5.1 and H.3 retain their existing
incomplete/deferred status.

## Native long-form Resource Profile

Added the explicit `native_longform` profile for Native CLI targets. The
existing `standard`, `large`, and `native_authoring` values and defaults are
unchanged. It is finite and does not disable the separate JSON, Asset, WAV,
Stem, or Analysis limits.

| Resource | `native_longform` limit |
|---|---:|
| `expanded_notes` | 32,768 |
| `output_frames` | 48,000,000 |
| `renderer_output_frames_sum` | 256,000,000 |
| `cumulative_voice_graph_node_frames` | 256,000,000 |
| `intermediate_channel_frames` | 512,000,000 |
| `harmonic_stack_partial_frames` | 512,000,000 |
| `formant_frames` | 512,000,000 |
| `maximum_gate_polyphony` | 128 |

The profile is integrated with validation/preflight, rendering, MIDI import
and export, project editing/timeline, and Stem rendering. Native CLI discovery
shows it through Capabilities and `limits`. WASM/WASI do not expose it and
retain their existing profile behavior. The profile is selectable explicitly,
for example `functone validate song.json --profile native_longform` and
`functone render song.json --profile native_longform`; Validate and Render
should use the same profile.

## WAV output and Exact Range

`functone_core::write_wav` and `write_wav_range` share the existing RIFF
header and PCM conversion rules with `encode_wav`. They interleave the same
planar Q4.28 channels in the same order and use the same PCM16/PCM24
rounding/saturation methods. A bounded approximately 64 KiB scratch vector is
written in chunks. Checked arithmetic validates channel count, byte rate,
RIFF/data lengths, and selected range before payload output. I/O failures are
reported. `encode_wav` remains available and delegates to the shared writer.

Normal CLI Full Render now retains the rendered Q4.28 buffer and streams WAV
bytes to the existing same-directory atomic temporary output. It does not
allocate an additional full-WAV `Vec`; a failed write keeps an existing output
file intact. Exact Range still evaluates the full DSP history, then writes
only the selected Q4.28 frame interval directly as a standalone WAV. It no
longer builds a full WAV, decodes that WAV, crops decoded samples, and
re-encodes it. Preview semantics are unchanged. Node Output and multi-Stem
range encoding write directly from their original Q4.28 buffer without
creating a cropped Q4.28 buffer. Those functions still return/collect each
selected WAV as a byte `Vec` for the existing command/publication interface;
they do not use the Full Render's direct-to-file writer and retain that
output-sized allocation.

`--stats` currently reads and decodes the completed WAV through the existing
analysis path. It was measured separately below. No statistics formula or
quantization domain was changed. The streaming API proves that the full-file
extra `Vec` is no longer created by ordinary Full Render, but process Peak RSS
does not directly prove the cost of any individual allocation.

## Long-form benchmark

Reproduction procedure and raw child observations are in
[`benchmarks/ai8c/README.md`](../benchmarks/ai8c/README.md) and
[`benchmarks/ai8c/longform_results.json`](../benchmarks/ai8c/longform_results.json).
The harness derives the fixtures from the AI5c public Jazz project generator,
checks preflight under `large` and `native_longform`, and uses separate child
processes for uncached, Cold Cache, Warm Cache, Exact Range, and the optional
stats probe. It does not turn off Resource limits.

Host: NixOS x86_64, Linux 6.18.67, AMD Ryzen 9 5900X, 62.7 GB reported host
RAM with 55.7 GB available at the recorded snapshot, about 470 GB available
on `/`, and no visible cgroup `memory.max`. The benchmark was built with the
repository's locked Nix toolchain, Rust 1.85.1, using
`nix develop -c cargo build --release -p functone-cli --locked`.
Functone version: 0.1.0. Release binary SHA-256:
`f463f4ef26e0ebf6d92ad8710528af46443be22bd5f187013db9b24b1ae9691d`.
Each condition ran in three independent children. The tables report medians
and min–max ranges; Peak RSS is Linux `wait4` process high-water KiB. The six
Renderer cache entries matched on every Cold/Warm trial; per-trial cache bytes
are shown, not a sum across the three separate trial directories.

| Nominal duration | Plan (Notes; output frames; renderer frames; voice-node frames; intermediate channel-frames; max polyphony) | `large` result | `native_longform` result |
|---|---|---|---|
| 192 s | 2,496; 9,216,000; 55,296,000; 70,502,400; 92,160,000; 10 | accepted | accepted |
| 320 s | 4,160; 15,360,000; 92,160,000; 117,504,000; 153,600,000; 10 | rejected first at `intermediate_channel_frames` 153,600,000 / 128,000,000 | accepted |
| 640 s | 8,320; 30,720,000; 184,320,000; 235,008,000; 307,200,000; 10 | rejected first at `cumulative_voice_graph_node_frames` 128,001,600 / 128,000,000 | accepted |

The values are preflight counts/estimates, not bytes or RSS. For the 640 s
Jazz fixture, `cumulative_voice_graph_node_frames` uses 235,008,000 of the
256,000,000 cap (91.8%); this records acceptance of this exact fixture, not a
general maximum song duration or host-RAM guarantee.

| Duration | Cache mode | Wall s median [range] | User / system CPU s median | Child Peak RSS KiB median [range] | Cache I/O per trial | Output PCM24 stereo bytes / SHA-256 |
|---|---|---:|---:|---:|---|---|
| 192 s | None | 2.063 [2.053, 2.082] | 1.774 / 0.259 | 373,444 [373,012, 373,548] | — | 55,296,044 / `488fbaa7fa7369965ef6cbc3afa9f621db6d8bb7aed5eb9441d731f2f743bf9` |
| 192 s | Cold | 2.316 [2.309, 2.319] | 1.950 / 0.308 | 373,864 [373,736, 374,180] | 221,184,600 B written | same |
| 192 s | Warm | 1.393 [1.381, 1.394] | 1.138 / 0.232 | 367,900 [367,316, 367,988] | 221,184,600 B read; 6 hits | same |
| 320 s | None | 3.081 [3.057, 3.115] | 2.672 / 0.382 | 614,344 [614,228, 614,632] | — | 92,160,044 / `42f9b7c3e0129c4c6730d665f8dcb75bf42c648b5b4f8189c227ec200122900b` |
| 320 s | Cold | 3.546 [3.518, 3.561] | 3.003 / 0.503 | 614,152 [613,964, 614,172] | 368,640,600 B written | same |
| 320 s | Warm | 2.284 [2.270, 2.298] | 1.882 / 0.375 | 608,136 [607,748, 608,500] | 368,640,600 B read; 6 hits | same |
| 640 s | None | 5.874 [5.792, 5.952] | 5.089 / 0.731 | 1,215,304 [1,215,064, 1,216,264] | — | 184,320,044 / `f17ee214eefa41bdff4b24abcd0040204d18dbccdf439cab2e37263b82e2954e` |
| 640 s | Cold | 6.604 [6.599, 6.669] | 5.602 / 0.956 | 1,216,004 [1,215,848, 1,216,168] | 737,280,600 B written | same |
| 640 s | Warm | 4.516 [4.493, 4.539] | 3.791 / 0.696 | 1,210,016 [1,209,600, 1,210,348] | 737,280,600 B read; 6 hits | same |

All three WAV hashes matched across uncached, Cold, and Warm renders at each
duration. The 640 s one-second Exact Range wrote 48,000 stereo frames (288,044
bytes) and its PCM exactly matched the corresponding Full Render slice. It
took 5.180 s and peaked at 1,216,264 KiB: it saves full-length WAV encoding
and output bytes but does not reduce DSP work or the Q4.28 render footprint.
The 640 s `--stats --json` probe produced the same WAV hash/size, took 6.552 s,
and peaked at 1,216,276 KiB. `info --stats` does read the WAV and decode it;
its process high-water mark was effectively the same scale as the render in
this trial, which does not prove that the extra decode storage is free or
absent.

Historical AI8b observations for 192 s were 373,992 KiB median uncached RSS
and the same WAV hash. AI6b.4c recorded 320 s under `native_authoring` at
613,040 KiB median and the same WAV hash. The current observations (about
373,444 and 614,344 KiB uncached) do not show a repeatable RSS reduction
beyond run/host variation. The improvement established here is structural:
the ordinary render path no longer constructs a payload-sized WAV `Vec`.
Peak RSS alone is not used to attribute or quantify a specific allocation.

## Selected roots and remaining bounds

Selected-root preflight and rejection remain in force. Rendering only the
Sequence/Sample Renderers reachable from a selected DAG root was not
implemented: current Composition Graph lowering prepares all renderer
outputs as inputs to a shared graph plan. Pruning it safely would change that
lowering/evaluation boundary; this remains a candidate for later work.
Stem output limits, WAV/RIFF size bounds, analysis limits, and persistent
cache bounds remain unchanged. The `native_longform` profile is not
unbounded and does not promise that every 5–10 minute project will fit.

## Verification

- `cargo fmt --all -- --check`, full Workspace tests, and strict all-target
  Workspace Clippy passed in the pinned Nix shell.
- Native CLI Release, `wasm32-unknown-unknown` workspace check and Release
  build, and `wasm32-wasip1` workspace check and Release builds passed. The
  Release `wasm-smoke.wasm` completed under Wasmtime.
- `nix flake check` passed its one configured `x86_64-linux` check action; it
  omitted `aarch64-darwin`, `aarch64-linux`, and `x86_64-darwin` as
  incompatible with this host. `nix build .#functone --no-link` passed.
- The final Release CLI reran the AI5f canonical 4 WAV and 5 Stem regression;
  all audio hashes/sizes and manifest-to-WAV checks passed. MP8b, MP8c, MP9a,
  MP9b, and MP9c public example WAV hashes also matched their prior records.
- Unit/integration coverage confirms profile independence and native-only
  discovery, PCM16/PCM24 streaming byte equality and range equality, atomic
  destination preservation on writer failure, and Exact Range equality.
- JSON and Markdown/link checks and `git diff --check` passed.

No external dependency, unsafe code, DSP algorithm, WAV quantization rule,
Persistent Cache format, Resource limit outside the new profile, Render Key,
or Project Format was changed.
