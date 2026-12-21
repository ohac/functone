# AI8d — Integration Review

Status: **Complete**. AI8a, AI8b, AI8c, and AI8d are Complete; AI8 overall
is Complete. This review uses the AI8a–AI8c implementation and measurements
as evidence and does not repeat the long-form benchmark matrix.

## Integration contracts

- Persistent Sequence Renderer Cache remains explicit opt-in. Full, Node
  Output, and Stem renders can reuse eligible renderer entries. Validation and
  the complete Project Resource Preflight still run before cache lookup, so a
  hit cannot bypass resource limits. Damaged entries, lock contention, or
  capacity/write failures do not change audio correctness or stop ordinary
  rendering. Unsupported inputs safely skip persistent reuse.
- Project Format, renderer identity, Q4.28 planar values, DSP behavior, and
  the established Render Key/cache contracts are unchanged by this review.
- `native_longform` is finite, explicitly selected, and Native-only. Existing
  `standard`, `large`, and `native_authoring` defaults and limits are
  unchanged. WASM/WASI retain their previous profile behavior.
- Exact Range retains the full DSP history and writes only the selected PCM
  interval from the full-render Q4.28 buffer. It is not partial DSP and does
  not promise reduced DSP time or peak memory. Preview range semantics are
  unchanged and can reset composition-effect history at the range boundary.

## Node Output and Stem range encoding

`render_node_output()` previously copied each selected Q4.28 channel range
into new vectors and assembled a cropped `AudioBuffer` before WAV encoding.
It now computes internal peak and PCM out-of-range counts from slices of the
original buffer and calls `encode_wav_range()` on that buffer. Multi-Stem
range output uses the same direct-from-source range encoder. This removes the
intermediate range-sized Q4.28 copy without changing range checks, summary
values, WAV bytes, or Hashes.

Node Output and Stem paths continue to return/collect WAV byte vectors for
their existing output and Manifest interfaces. They therefore still allocate
the selected WAV byte payload and do not use Full Render's direct-to-file
writer. Full Render retains its bounded-scratch atomic file writer.

The reusable `encode_wav()` API now computes checked RIFF/data dimensions and
reserves the known header-plus-payload size before calling the shared writer.
`encode_wav_range()` exposes the equivalent returned-byte path for a selected
half-open interval. PCM16/PCM24 conversion remains shared with
`write_wav_range()`; header and payload byte identity is covered by core tests.

The `render_and_wav_write_inclusive` profiler scope now covers both Q4.28
rendering and the subsequent atomic WAV write. Node Output and Stem
`pcm_encode` scopes count and time only selected-range encoding. Existing
historical profiler records retain their original names and meanings.

## Workflow and long-form evidence

Existing `persistent_sequence_cache` integration tests cover validation and
resource preflight on hits; cross-process cold/warm behavior; Full, Node,
Stem, and Exact Range sharing; Note/Voice invalidation; unchanged renderer
reuse after edits; and cached/uncached byte identity. The full public-project
workflow can be reproduced from the AI8a/AI8b harnesses and integration test.
Cache management is available through `cache info`, `cache prune`, and
`cache clear`; these commands handle only recognized cache entries.

The AI8c 640-second Jazz fixture is the recorded bounded long-form result:
6 Renderers, 8,320 Notes, 48 kHz stereo, uncached wall time 5.874 s, warm
Cache wall time 4.516 s, and approximately 1.16 GiB child Peak RSS on the
recorded NixOS host. The exact Resource plan, repetitions, hashes, host, and
conditions remain in [`AI8C_COMPLETION.md`](AI8C_COMPLETION.md) and
[`benchmarks/ai8c`](../benchmarks/ai8c/README.md). This is not a general
10-minute fit or minimum RAM guarantee. A Full Render may pass while the
independent multi-Stem selected-root channel-frame, WAV-byte, or Analysis
limits reject one combined request. Split Stem requests into separate output
directories when needed, as documented in the
[`authoring guide`](AI_AUTHORING_GUIDE.md).

Selected-root-only renderer preparation, full DSP streaming, disk-backed
audio buffers, explicit Freeze/Unfreeze, Preview persistence, Sample Renderer
persistence, arbitrary DAG Node persistence, and large combined Stem requests
remain outside AI8. AI5d remains Deferred for a generic Persistent Render
Cache; Sequence Renderer persistence is implemented by AI8a/AI8b. M5.1 and
H.3 remain incomplete/deferred.

## Official Skill

[`skills/functone/SKILL.md`](../skills/functone/SKILL.md) now describes the
four finite Resource Profiles, opt-in persistent Sequence Renderer Cache and
management commands, Full/Node/Stem cache reuse, Exact versus Preview Range,
and the limits of the 640-second measurement. It remains agent- and
service-neutral.

## Verification

AI8d changes were checked with the full locked Workspace test suite,
`cargo fmt --all -- --check`, strict all-target Workspace Clippy, Native
Release, `wasm32-unknown-unknown` and `wasm32-wasip1` Workspace check and
Release builds, Wasmtime smoke, Nix flake check, and Nix package build. The
WAV encoder unit test compares returned and streamed bytes for PCM16/PCM24,
including a selected range; Node Output integration confirms the summary and
selected-range WAV still match the Full signal crop; the Persistent Cache
integration suite verifies cross-process reuse and byte identity.

The current Release CLI ran the `benchmarks/ai6b4a` canonical regression: all
4 canonical WAVs and 5 Frequency of Blue Stems matched expected Hashes and
sizes; Stem Manifest entries matched the actual files. Manifest JSON itself
had an informational Hash/size difference and was not used as audio failure.
The five public MP8b, MP8c, MP9a, MP9b, and MP9c examples were rendered and
matched their recorded WAV Hashes. Skill examples for IPA preset info and
Formant Curve generation, native_longform validation/render, limits, cache
info/prune/clear, and a Wasmtime smoke were exercised with the current Native
Release CLI/runtime. The final Native Release CLI SHA-256 was
`bde62362e154ddf885c61d8606d19494549bf60410605c6a621496201b1e2b3a`.

AI8c's 192/320/640-second observations are reused from its recorded harness;
this milestone does not claim a fresh long-form measurement. JSON, Markdown
relative links, Skill frontmatter, and `git diff --check` were checked for the
AI8d changes.
