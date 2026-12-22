# MP10e — Instrument Quality Integration Review

## Result

MP10a–MP10e and MP10 are Complete. MP10e adds a reproducible original
small-ensemble Jazz Project and verifies its use of the existing model-version
selection, MP10d Effect Recipes, Node Output/Stem paths, Exact Range, and the
AI8 Persistent Sequence Renderer Cache. No DSP, GM model, Project Format,
Operation, preset mechanism, or build input changed.

## Integrated Project

[`small_ensemble_jazz_recipe_integration.json`](../examples/authoring/small_ensemble_jazz_recipe_integration.json)
is an original 8-bar, 80 BPM arrangement in C-oriented Jazz harmony, using
31.5 beats of written material (23.625 seconds) followed by 72,000 frames
(1.5 seconds) of explicit `audio_pad`. Its final Stereo PCM24 output is
25.125 seconds at 48 kHz. It uses Program 27 Jazz Guitar model version 2,
Program 5 Electric Piano, Program 34 Electric Bass model version 2, and GM
percussion. The Program 27, Program 5, and Program 34 Sequence Renderers are
separate from their downstream EQ/Compressor chains. The four instrument
signals feed a Stereo mix matrix and shared Stereo FDN room. The bass is
Mono until that mix. This construction allows renderer output and processed
Node Taps to be inspected independently; taps are graph signals, not solo
renders or additive contributions.

The generator is
[`create_integration_example.py`](../benchmarks/mp10e/create_integration_example.py).
It reads the three relevant MP10d recipe Projects and emits both the Project
and [`small_ensemble_jazz_recipe_stems.json`](../examples/authoring/small_ensemble_jazz_recipe_stems.json).
Edits to those generated files are overwritten when the script is rerun;
change the generator for a persistent change. The generator and complete
commands are also described in the
[authoring examples index](../examples/authoring/README.md).

The standard Profile rejected the full Project during fail-fast
`intermediate_channel_frames` Preflight at 17,010,000 used / 16,000,000
limit. The report was partial; other Resource values were not computed and
must not be inferred from it. The `large` Profile completed with 199 expanded
notes, 1,206,000 output frames, 4,536,000 renderer-output frames, 4,984,200
cumulative Voice Graph node frames, 25,236,000 intermediate channel-frames,
and maximum Gate polyphony 9. No Profile limit changed.

The source Effect Recipe Projects were unchanged. The ensemble mix matrix was
set for this arrangement to
`[[0.80, 0.34, 0.15, 0.22], [0.30, 0.52, 0.15, 0.22]]` in guitar, piano,
bass, and drums order. The final render measured a −13.76 dBFS peak,
−33.63 dBFS RMS, zero full-scale samples, 0.902 L/R correlation, and a
−1.48 dB left-to-right RMS balance. These are signal measurements, not
evidence of musical quality or universal targets. No human listening test was
part of MP10e.

## Cache and Render Checks

The checks used the Native Release CLI (`0.1.0`, binary SHA-256
`9c37d6148f4e9c85b9fe11395473b86121ea2505fc0ba4fc0bb53496352f77ad`) on
NixOS x86_64 with the repository's Nix development shell (Rust 1.99.1).
Temporary WAVs, Cache data, manifests, and detailed machine-run JSON were
written outside the repository under `/tmp`.

| Case | Cache result | Output SHA-256 | Wall time |
|---|---|---|---:|
| No cache | — | `fd830a1d8e079e3068f688a5eecc0c5056c9b71ea75c60990147cc5ba6d8a94e` | See note below |
| Cold Cache | 0 hits, 4 misses, 18,144,400 bytes written | `fd830a1d8e079e3068f688a5eecc0c5056c9b71ea75c60990147cc5ba6d8a94e` | See note below |
| Warm Cache | 4 hits, 0 misses, 18,144,400 bytes read | `fd830a1d8e079e3068f688a5eecc0c5056c9b71ea75c60990147cc5ba6d8a94e` | See note below |
| Downstream guitar EQ change, cached | 4 hits, 0 misses | `c0322275b423c3754e7e1f6087ee443d7f228873ce949524af743ec56062582c` | 591 ms |
| Same EQ change, no cache | — | same as cached | 721 ms |
| Guitar model 2→1, cached | 3 hits, 1 miss, 4,536,100 bytes written | `570a9e4da6c7a4ace642befb1bf0553913042a6a147cefef19d98a8b2e48cd64` | 606 ms |
| Same model change, no cache | — | same as cached | — |

Uncached, cold, and warm baseline timings were 722, 753, and 588 ms
respectively. They are single local observations including Project read,
Preflight, render, WAV write, hash, and statistics, not a performance claim.
Changing a downstream EQ parameter reused all four unchanged renderers;
changing the Guitar's model version missed only that renderer. In both cases
the cached and uncached final WAV hashes matched, and the edited output
differed from the baseline. Cache use did not bypass validation or Preflight.

The full output is 48 kHz Stereo PCM24, 1,206,000 frames and 7,236,044 bytes.
An Exact Range render of `6s:14s` was 384,000 frames / 2,304,044 bytes and its
PCM payload exactly matched the same frame slice of the full render. Its WAV
SHA-256 was `f0cf92307927e9d97ce52e25bfc6cd72d14766d0985d2f6f19fa33bd4af81e2a`.
Six stems were rendered and analyzed: Guitar, Piano, Bass, Drums, pre-room
mix, and final room.

| Stem Node Tap | Format and frames | Bytes | WAV SHA-256 |
|---|---|---:|---|
| `guitar_compressor` | Mono, 1,134,000 | 3,402,044 | `e43aceb5101286270dfd937058a06490fa0a02d653a4e196762e0abfe6a6bf24` |
| `piano_compressor` | Mono, 1,134,000 | 3,402,044 | `677680ba0214db1ca37d5d40a53226cd93244d09853c3722c9e1c222aefb4730` |
| `bass_compressor` | Mono, 1,134,000 | 3,402,044 | `59353189c256b11e228b4a7ef97242708793721be2c0f07309458b1a4abb9038` |
| `drums_renderer` | Mono, 1,134,000 | 3,402,044 | `dac363394d70a3780b578007aed12220b13f922f9488ccd0f02c1be12ee21478` |
| `ensemble_mix` (pre-room) | Stereo, 1,134,000 | 6,804,044 | `a0a95f23f43c336310387b99b021ebedb499f124dfa354321bf63ec49a91d61e` |
| `shared_room` (final) | Stereo, 1,206,000 | 7,236,044 | `fd830a1d8e079e3068f688a5eecc0c5056c9b71ea75c60990147cc5ba6d8a94e` |

Every Stem manifest SHA-256 and byte count matched its WAV; a second Stem
request had identical manifest JSON and per-file hashes. Rendering each of
those six Node Outputs separately produced the same hash as its corresponding
Stem. The full WAV was also accepted by `analyze` as 48 kHz Stereo with
1,206,000 frames and the statistics above.

The full executable harness is
[`verify_integration.py`](../benchmarks/mp10e/verify_integration.py). Example
invocation:

```sh
python3 benchmarks/mp10e/create_integration_example.py
target/release/functone validate examples/authoring/small_ensemble_jazz_recipe_integration.json --profile large --json
python3 benchmarks/mp10e/verify_integration.py \
  --binary target/release/functone \
  --output /tmp/mp10e/integration-results.json
```

It checks standard/large Preflight, uncached/cold/warm hashes, downstream
edit reuse, model-version separation, exact-range PCM, all six Stem/Node
outputs, WAV dimensions, cache info, and analysis. Its result file is not a
repository artifact.

## MP10d Recipe Review

The original seven Recipe Project JSONs were unchanged. The
[`run_recipes.py`](../benchmarks/mp10d/run_recipes.py) harness was run again
with output directed to `/tmp`. All seven Projects validated under `standard`,
and all 65 recorded stage WAVs reproduced their existing hashes, sizes, and
repeat hashes (65/65 matched).

The Vocal fixture's measured compressor-input/output Node RMS was −17.02 and
−28.22 dBFS, a −11.20 dB change. This is not by itself a quality fault. The
Instrument Effect Recipes guide now suggests checking the compressor input,
trying a gentler ratio or higher threshold if the desired dynamic reduction
is smaller, then reassessing makeup gain and headroom. It also reminds authors
that frame-based Attack/Release and explicit `audio_pad` counts must be
recomputed when the Sample Rate changes.

## Compatibility Evidence

- AI5f canonical regression: all four canonical WAVs and five Frequency of
  Blue Stem WAVs matched their expected hashes and sizes; each Stem manifest
  entry agreed with its file. The manifest JSON itself had an informational
  serialization hash/size difference from the earlier record; audio expected
  values were not changed.
- MP8b, MP8c, MP9a, MP9b, MP9c, MP10b, and MP10c public example WAVs all
  reproduced their recorded SHA-256 and byte counts.
- MP10d seven-Recipe / 65-output measurements and hashes matched as described
  above.
- MP10a–MP10c model and baseline results remain documented in their prior
  completion records and the GM Instrument Guide. No production or build
  inputs changed in MP10e, so a full cross-target build matrix was not
  repeated.

## Remaining Scope and Verification

Automatic measurements do not rate instrument quality. No human listening or
independent AI production test was performed. Model version 1 remains the
default; model version 2 is an explicit supported alternative for Programs
25–29 and 33–35, not a universal improvement claim. The short ensemble is one
fixture, and its `large` Preflight requirement does not imply a general
duration or memory guarantee. Node Output and Stems remain Node Tap
observations, not source separation. Persistent Cache remains opt-in and
eligible-Renderer scoped.

The project JSON, Stem request, generator, verification harness, links,
repeat hashes, and `git diff --check` were checked. Since this change contains
only documentation, examples, and Python harnesses, Workspace tests,
strict Clippy, Native/WASM/WASI builds, Wasmtime, and Nix package checks were
not rerun; MP10b/MP10c completion records retain the latest applicable
Production verification. AI5d, M5.1, and H.3 remain Deferred/Incomplete in
their prior states.

MP10a–MP10e and MP10 are Complete.
