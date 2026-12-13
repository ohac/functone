# AI2c self-correction integration trial

## Scope and method

This trial exercised the current CLI's Discovery, Validation Report,
Resource Usage Summary, Render Report and WAV statistics together. No
Production Rust code or existing Project was changed. Temporary copies and
WAVs were kept under `/tmp/functone-ai2c`; the rendered WAVs are not in Git.

No independent AI session was available. The same agent prepared and repaired
the mutations, and therefore knew which values it had changed. In addition,
the agent had read the AI guides, `EARLY_CLI.md`, and an existing CLI
integration test while setting up the cases. This is a CLI-guided integration
demonstration, not a blind test or an independent measure of AI capability.
During each repair pass, the decision was based on the CLI report, CLI
Discovery output and a local JSON edit. No repair depended on looking up Rust
implementation details. The hidden mutation targets were not reintroduced as
CLI input hints, but the same-agent limitation remains material.

Starting Projects were obtained with `examples show minimal` and
`examples show percussion`, plus a temporary copy of
[`Frequency of Blue`](../ai1c_trials/frequency_of_blue.json). Each malformed
file was made separately; its valid seed remained unchanged. The source-preset
case used a temporary valid seed derived from `minimal` with a
`source_preset`/`source:karplus_nylon` Voice; the injected fault changed only
that stable preset ID to an unknown value.

The workflow used `capabilities --json`, `operations list --json`,
`operations info sine --json`, `presets list --kind source --search karplus
--json`, and `presets info source:karplus_nylon --json`. It did not need a
Schema: each mutation targeted one field in a known-valid complete Project.
The machine-readable descriptor/search outputs were 1,619, 3,216, 928 and
1,101 bytes respectively in this build. These are CLI output sizes, not
tokens or actual AI context size. `validate --json` and `render --stats
--json` were the primary repair and completion checks; `info --stats --json`
and `sha256sum` cross-checked final WAV output.

## Case results

Diagnostic quality uses the trial-only scale D0–D4 from the AI2c task.
`D1` means the human message gave enough context for this trial, though no
typed location/details were available. `D4` means the code plus Pointer or
structured values supported the repair. For parse errors, a Source Span takes
the place of a JSON Pointer.

| Case | Injected fault and first report | Quality | Local correction | Result |
|---|---|---:|---|---|
| T01 | Missing closing brace; `invalid_json`, Parse stage, EOF span byte 2430 / line 18 column 1, `expected_token: comma` | D3 | Restored the closing brace | Complete Validate; 96,000-frame mono structural recovery rendered |
| T02 | Duplicate root key; `duplicate_key`, Pointer `/format_version`, duplicate key span bytes 27–43, detail `key: format_version` | D4 | Removed only the duplicate key line | Complete Validate |
| T03 | Note ID `Bad ID`; `invalid_id`, Pointer `/sequences/beat/notes/0/id`, actual value and identifier constraint | D4 | Restored `kick` | Complete Validate; repaired percussion project rendered |
| T04 | Instance ID `Bad Instance`; `invalid_id`, Pointer `/sequences/song/instances/0/id`, actual value and constraint | D4 | Restored `beat_repeat` | Complete Validate; shares the same repaired percussion render |
| T05 | Removed required Sine `frequency_hz`; generic `early_cli_validation_failed`, null Pointer, empty Details; message named the input path and missing parameter | D1 | Restored the Sine frequency binding after checking `operations info sine` | Complete Validate |
| T06 | Invalid Sine frequency `-440`; generic fallback, null Pointer/empty Details; message said the value was outside `(0, Nyquist)` | D1 | Restored the Note-field frequency binding, retaining per-note pitch | Complete Validate |
| T07 | Bound `frequency_hz` to NoteField `pan`; generic fallback, null Pointer/empty Details; message named the unknown Note Field path | D1 | Restored the `frequency_hz` NoteField binding | Complete Validate |
| T08 | Unknown operation `no_such_operation`; `unknown_operation`, Pointer `/graphs/sine_voice/nodes/tone/op`, detail `operation_id` | D4 | Selected the supported `sine` operation from Discovery | Complete Validate; 96,000-frame mono semantic recovery rendered |
| T09 | Unknown Source Preset `no_such_preset`; generic fallback, null Pointer/empty Details; message identified the unknown preset | D1 | Searched source presets and restored `source:karplus_nylon` | Complete Validate and render; WAV hash matched the valid seed |
| T10 | Output references missing Node `ghost`; generic fallback, null Pointer/empty Details; message identified the output source as missing/unsupported | D1 | Restored output Node `melody` | Complete Validate |
| T11 | Frequency of Blue bass repeat 16→18; `resource_limit_exceeded`, `intermediate_channel_frames` 16,492,800 / 16,000,000, excess 492,800, ratio 1.0308 | D4 | Returned repeat to 16; retained all parts and the standard Profile | Complete Validate; Resource headroom restored; full render matched baseline hash |
| T12 | Invalid Note ID plus unknown Operation; first `invalid_id` at `/sequences/melody/notes/0/id`, then fail-fast revealed `unknown_operation` at `/graphs/sine_voice/nodes/tone/op` | D4 then D4 | Restored `c4`, revalidated, then restored `sine` | Two correction cycles; complete Validate and render |

There were 12 initial failing validations; T12 produced one additional
fail-fast diagnostic after its first correction, for 13 failing reports and
13 local edits across the 12 cases. All 12 repaired JSON values
matched their valid seed objects. T09's seed is
the explicit source-preset trial Project described above, not the original
minimal Sine seed. Every case passed `validate --json` after repair. The
rendered recovery outputs covered structural, semantic, preset, percussion,
Resource and multiple-error cases. Other repaired cases were validated but
did not need separate audio files because their repaired content was the same
minimal or percussion seed. No case was “fixed” by deleting its musical part.

The generic fallback cases were recoverable in this exercise because the
human message retained a useful field or cause. Their D1 classification is a
real limitation: no stable semantic error category, JSON Pointer or typed
details were available. T10 did not report the bad reference value in
structured Details; the local repair used the known output target. These are
useful candidates for future typed Reader/Lowering diagnostics, but they did
not block this bounded integration trial. Validation remains fail-fast; T12
demonstrates that an incomplete report requires repair and a second pass.

## Resource and render reports

The initial T11 validation used the existing standard Profile and stopped at
the exceeded `intermediate_channel_frames` resource. Its Resource Usage
Summary was `partial`: that resource was available with `used=16492800`,
`limit=16000000`, `remaining=0`, `excess=492800`, `usage_ratio=1.0308`,
`exceeded=true`, `basis=estimated`; resources not reached had `used: null`
and `availability: not_computed`, not zero. A failed `render --json` also
returned `status: failed`, the same structured excess, and no output summary.
A pre-existing sentinel at the requested output path remained unchanged.

After returning the repeat to 16, standard-profile `validate --json` was
complete. Frequency of Blue reported cumulative Voice Graph node frames
15,849,600 / 16,000,000 (150,400 remaining, ratio 0.9906) and intermediate
channel frames 15,360,000 / 16,000,000 (640,000 remaining, ratio 0.96).
This preserved the 16-bar arrangement and all three parts. The final report
was checked through `render --stats --json`; its statistics exactly equaled
`info --stats --json` for the same WAV. The report's WAV SHA-256 also matched
external `sha256sum`.

The baseline Range Preview was requested with `8s:12s`; it was Preview mode,
frames `[384000, 576000)`, 192,000 stereo PCM24 frames, with the existing
Effect-history-reset limitation. As documented, no equality with the same
slice of a full render is claimed.

All timings below are single `elapsed_ms` values from the Render Report using
`target/debug/functone` (Debug build) in the current environment. Process and
launcher startup are excluded by the CLI's timer. CPU model/load and RSS were
not captured; results are integration observations, not performance
comparisons.

| Render | Frames / channels / encoding | CLI elapsed | WAV SHA-256 |
|---|---|---:|---|
| Minimal structural recovery | 96,000 / mono / PCM24 | 68.824 ms | `fd14ce809c453423200f6f8b16ca90ee3bf40d29b73966deb9567783233e06c5` |
| Source-preset recovery | 96,000 / mono / PCM24 | 70.556 ms | `d3ca492a5dec4f64d0c05724f90132a7702875cb055321624b2e7b9e771d1010` |
| Percussion recovery | 96,000 / mono / PCM24 | 148.630 ms | `5fe1fa7e31640b0417b8de434823e6731b1a105ecb42a85cc509eda4f0c15b58` |
| Frequency of Blue full | 1,536,000 / stereo / PCM24 | 14,245.462 ms | `e03cbc1d07f950cc5c2b0051e5c99770db058135f0d3cae2dda4b817c92ff7d6` |
| Frequency of Blue Preview 8s:12s | 192,000 / stereo / PCM24 | 1,887.253 ms | `9e1de783217769b12605f5aa9a3d613cba058924912ea28452e23d9753c65d59` |
| Afterglow full | 1,562,034 / stereo / PCM24 | 16,866.801 ms | `dfc3a6a3c0a58f2548eca11e4f2f06e4fcb2c1f3e47249a07fe5c061d01ca600` |
| 32-bar Jazz full, large Profile | 3,072,000 / stereo / PCM24 | 46,658.154 ms | `4f84198c26700403da0e654e787327372d0ff4968e82f800ed06a25fe0b47fb3` |

The Frequency of Blue Full Render measured Peak/RMS `-14.7622 / -30.6522`
dBFS, 0 full-scale samples, and L/R correlation `0.98380163`. Its Preview
measured `-15.2275 / -29.6702` dBFS, 0 full-scale samples, and correlation
`0.99218477`. Afterglow measured `-18.5976 / -36.6220` dBFS, 0 full-scale
samples, correlation `0.99551996`; Jazz measured `-20.9128 / -36.2573` dBFS,
0 full-scale samples, correlation `0.98810129`. The Mono structural,
Operation and multiple-error recovery WAVs each measured Peak/RMS
`-12.0412 / -15.5082` dBFS with 0 full-scale samples; Mono correlation is
undefined (`null`). These are file statistics, not a listening assessment or
a claim of musical quality.

The Render Report mode, frame range, PCM encoding, whole-WAV hash, and
quantized statistics were checked. Frequency of Blue's Full Render and
Preview retained their pre-AI2c reference hashes. The Afterglow and Jazz
hashes also matched their references. These Debug-build times are not
comparable to earlier recorded Nix Release timings.

## Boundaries and handoff

- Discovery was used to select a supported operation and find/inspect a valid
  source preset. No Schema was needed for these one-field mutations.
- Compared with the AI0 Afterglow exercise, invalid Note/Instance IDs now
  surfaced with stable codes and exact Pointers, and Resource excess included
  headroom/excess/ratio values. AI0's missing-brace and resource-budget
  repairs were difficult to localize then; this comparison is qualitative
  and uses the same agent's prior knowledge, not an independent capability
  measurement.
- The trial did not implement or imply automatic repair. The AI made each
  correction and reran Preflight.
- Human-message fallback remains for missing/range-invalid operation
  Parameters, NoteField Binding errors, unknown Presets, and unresolved Graph
  outputs. More typed details/Pointers would improve automation, especially
  for references and Parameter ranges; no code change was justified by this
  trial because each case was repairable from the existing CLI message plus
  targeted Discovery.
- Resource summaries identify profile budgets, not real memory use. Fine
  graph/renderer attribution remains a possible AI3 inspection need.
- Whole-file statistics do not identify a problematic bar or stem. Region and
  part-level analysis remains AI4.
- Preview resets effect history; the measured partial-render workflow remains
  useful but approximate. Avoided recomputation/cache, timing variability and
  memory remain AI5 topics.
- Report/artifact association and a local integration adapter remain AI6
  topics.

AI2c and AI2 are complete for the current Early CLI self-correction workflow.
This does not complete the full M5.1 Validator or remove its fail-fast and
generic-diagnostic limits. H.3g.8b.2 Step 3 remains unstarted,
F-H3G8A-01 remains Open, and H.3g, H.3 and M5.1 remain incomplete. AI3 was
not started.
