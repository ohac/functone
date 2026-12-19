# AI7b — Long-form and Multi-Stem Measurement (initial probe)

Status: **In progress; measurement only.** No Resource limit or implementation
was changed. This first probe reproduced the long Full Render / six-root Stem
boundary on the current Native Release build.

## Reproduction conditions

- Repository commit: `9c52e4c27990e3656a7148f5868eab623fa85889`.
- CLI: Functone `0.1.0`, binary SHA-256
  `d0408ee029f3a28648df852f637995bfcfb669af8ffb426e8187eb5a89f9df26`;
  built by `nix build .#functone` from this checkout. Runs invoked the binary
  directly, not through the Nix launcher.
- Host: NixOS `27.05.20261209.a349d4b`, x86_64, Linux `6.18.67`, AMD Ryzen 9
  5900X, 24 logical CPUs. Host Rust/Cargo were not on PATH; the flake pins
  Rust `1.85.1`. The Nix package build completed. At host inspection,
  `/proc/meminfo` showed 65,724,328 KiB total and 53,852,900 KiB available.
  A readable cgroup memory limit was not obtained. These values do not define a
  minimum host requirement.
- Fixture: private T03 arrangement expanded three times using the existing
  `benchmarks/ai6b3b` fixture helper. 48 kHz stereo; 1,164 expanded Notes;
  five Sequence renderers; final Full output 9,367,648 frames (195.159 s).
  A sixth requested root taps the Project's final output in addition to the
  five existing T03 Stem roots. Private source Project and generated WAVs
  remain outside this repository.
- Method: one warm-up and three independent child processes for successful
  Full renders; three independent processes for the rejected six-root request.
  Linux `fork/exec + wait4` recorded wall, user/system CPU and child Peak RSS.
  No profiler or Resource override was used. The final generated files and
  complete process reports are under `/tmp/functone-ai7b-probe-9c52-rerun/` on
  the operator host; the committed measurements below omit local paths.
- Re-run instructions and harness: [`../benchmarks/ai7b/README.md`](../benchmarks/ai7b/README.md).

## Applied limits and outcomes

The ordinary `large` Profile permits 128,000,000
`intermediate_channel_frames`; validation stops at the first crossing,
128,315,072 (315,072 over the cap). This is a partial fail-fast value, not a
complete plan. `native_authoring` raises only that Profile-controlled value to
512,000,000; it keeps the other existing limits. Its complete plan admits this
fixture. Resource Usage is a plan/admission measure, not measured memory.

| Resource | native_authoring usage / limit | Result |
|---|---:|---|
| expanded_notes | 1,164 / 8,192 | Pass |
| output_frames | 9,367,648 / 32,000,000 | Pass |
| renderer_output_frames_sum | 45,758,240 / 128,000,000 | Pass |
| cumulative_voice_graph_node_frames | 81,396,806 / 128,000,000 | Pass |
| intermediate_channel_frames | 368,561,920 / 512,000,000 | Pass |
| maximum_gate_polyphony | 12 / 128 | Pass |

The six-root Stem command rejects at `selected_root_channel_frames`: 73,405,184
required versus the fixed 64,000,000 limit (114.7%). The limits interface names
the corresponding fixed cap `stem_output_channel_frames`; it is independent of
the selected Resource Profile. Other relevant fixed caps remain 32 Stems and
268,435,456 output WAV bytes. The request is six roots, below the separate
Stem-count cap. No Stem artifacts were published.

Code inspection of
[`render_project_outputs`](../crates/functone-cli/src/project_render.rs) shows
this selected-root sum is checked after each requested root has been rendered
and measured. Therefore this is not a cheap pre-render rejection. The observed
time and RSS below support that concern; they do not isolate which individual
allocation caused the RSS.

## Repeated process measurements

Times and RSS are median `[min, max]` across three measured child processes.
Every successful Full render produced the same WAV hash.

| Case | Wall seconds | User CPU seconds | System CPU seconds | Child Peak RSS KiB | Output |
|---|---:|---:|---:|---:|---|
| Full Render, native_authoring | 22.442 [22.441, 22.460] | 20.810 [20.802, 20.819] | 1.496 [1.481, 1.499] | 826,388 [826,376, 826,808] | 9,367,648 frames; 56,205,932 bytes |
| Six-root Stem rejection, native_authoring | 18.294 [18.256, 18.344] | 17.481 [17.479, 17.519] | 0.705 [0.677, 0.710] | 852,976 [852,968, 853,368] | 0 artifacts; 0 bytes |
| Full Render rejection, large | 0.007 (one run) | 0.004 | 0.002 | 14,884 | No output created; preflight refusal |

- Full WAV SHA-256, all three runs:
  `77f6cd71f805d59f0ee1196f56365a8fa682790f8c2040e220e1eb5b6a9a20e4`.
- One CLI Full Render report measured 22,436.416 ms, with sample peak
  `-1.7330 dBFS` and RMS `-20.6197 dBFS`; True Peak was not measured by this
  report. Child wall time additionally includes direct process startup.
- Six-root diagnostic on each run:
  `selected_root_channel_frames requires 73405184 (limit 64000000)`.
- `large` Full Render attempt returned the same first resource, with
  `intermediate_channel_frames` at 128,315,072 / 128,000,000 during Preflight;
  the diagnostic blocked Render before creating a WAV.

The rejected Stem path's observed Peak RSS was higher than the passing Full
Render in this sample, and it consumed about 18 seconds before returning the
limit diagnostic. The renderer loop in
[`render_project_outputs`](../crates/functone-cli/src/project_render.rs)
evaluates a root before adding its channel-frame extent and checking the
aggregate cap. This
suggests the independent selected-root limit is applied after some expensive
render work. It does not prove how much of the full six-root output graph was
materialized, nor attribute memory to a particular clone or buffer. Measuring
the cutoff root and live buffers needs a targeted follow-up before any design
decision.

## Interpretation and next measurement

- Reproduced: `large` refuses the long Full plan at its existing intermediate
  channel-frame limit; explicit `native_authoring` validates and renders the
  same Project; six Roots are refused by the distinct fixed selected-root
  channel-frame cap.
- Measured: three matching successful Full WAV hashes; three rejected Stem
  attempts with per-process Wall/CPU/RSS; output WAV bytes and planned usage.
- Not measured: successful long-form multi-Stem output cost (the current cap
  prevents it), another host, profiler phases, live heap/allocator state, or a
  range of Root counts to isolate the first crossing. No headroom, limit
  increase or memory requirement is inferred from this single fixture/host.
- AI7b follow-up: six roots were measured individually, the first crossing was
  localized to Root 4 (`bass_lpf`), and the six outputs were successfully
  emitted in two requests that each fit the existing fixed caps. Details are
  in the [bounded split measurement](AI7B_SPLIT_STEMS.md). Splitting is a
  practical workaround for these outputs, but its high observed peak RSS in
  the second group means it is not evidence that splitting is a generally
  low-memory solution. Root dimensions and PCM WAV payload sizes appear
  computable from the current preflight plan for this supported full-render
  subset. Early `selected_root_channel_frames` refusal now reuses those exact
  dimensions for eligible non-range Sequence Composition requests; other
  paths retain the Runtime check. One-shot output would require additional
  evidence about independent caps and total artifacts, not a limit increase
  inferred from this fixture.

AI7a is complete based on independent revision and public Release
reproducibility. The single blind-listener impression is supplementary; future
listening is optional. AI7 overall remains in progress.
