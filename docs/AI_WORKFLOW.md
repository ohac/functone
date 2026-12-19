# AI Music Authoring Workflow

Use the CLI and complete Project Examples as the interface. Start with
[`AI_QUICKSTART.md`](AI_QUICKSTART.md), then consult the
[`AI_AUTHORING_GUIDE.md`](AI_AUTHORING_GUIDE.md) for practical musical and
sound-quality guidance. Use detailed format/catalog documents only when a
field or contract is unclear. Functone does not execute authoring scripts:
Generator-driven Projects and direct Project editing are both supported
workflows, with the source of truth recorded by the song author.
The [`generator_handoff` example](../examples/generator_handoff/README.md)
shows a portable package containing a generator, generated Project, and
provenance/reproduction instructions without Engine Repository dependencies.

## Hand off a Project for revision

Keep the handoff mode explicit so a recipient knows which file is canonical.

- **Generator included:** send the generator, its generated Project, README,
  and checksums together. Preserve the received version, inspect the generator
  before running it, edit the generator when it is the declared source of
  truth, regenerate into a new revision, then validate and render. Refresh the
  revision's hashes and record the CLI version, Profile, command, dependencies,
  and output format. Do not hand-edit generated JSON and later rerun an older
  generator over it.
- **Project only:** treat the received JSON as the canonical baseline. Copy it
  to a new versioned directory before editing; do not invent or use a missing
  generator. Inspect the target, make a narrow edit in the copy, validate and
  render to new output paths, and keep the baseline untouched. Record the
  before/after Project and WAV hashes with the same CLI, Profile, and render
  settings so another recipient can reproduce the candidate.

In either mode, keep each revision's Project, notes, checksums and any
intentional WAV together, and state whether the WAV was rendered from that
exact Project. The public [`generator_handoff` package](../examples/generator_handoff/README.md)
demonstrates the generator-included mode; AI6d.3 verified both modes with the
published v0.1.0 CLI. These steps are handoff guidance, not a new CLI feature
or independent acceptance result.

## 1. Explore, then plan

1. Run `functone capabilities --json` for the compact implemented-feature
   inventory, then use `functone examples list --json` to find a complete
   Project close to the intended arrangement. Fetch one with
   `functone examples show ID`. Do not load every Schema or Operation
   Descriptor at the start.
2. Search likely sounds with a narrow filter, such as
   `functone presets list --kind gm --search electric --json`. Inspect only
   selected records with `presets info ID --json`; use `operations info ID
   --json` when a Parameter or Binding is unclear. Preview a likely sound
   with `functone presets preview ID` when useful.
3. Retrieve `schema sequence` or `schema graph` only for an unresolved shape
   question. Use `schema project` when the complete supported structure is
   needed. Schemas are structural guidance; `validate` remains the semantic
   and Resource Preflight authority. Check `functone limits --json` before
   choosing arrangement density.
4. Choose tempo, form, harmony, parts and approximate density before emitting
   JSON. Keep sample rate at the usual 48 kHz unless the Project needs another
   supported rate.
5. Use `functone init` or `functone examples show minimal` to produce a
   known-valid baseline in a new directory. Use another discovered example as
   a complete shape reference. When redirecting `examples show`, choose a new
   filename so the shell does not replace an existing file.

## 2. Build the arrangement

A Project has rational beat-positioned Sequences, Graphs, and Sequence
Renderer nodes. Notes carry pitch, duration, gate and amplitude. Sequence
Instances reuse phrases and can repeat them. Voice Graphs connect an
instrument/source to NoteFields such as frequency, velocity/amplitude, gate
frames or GM percussion note number. Use a CLI Example as the literal JSON
shape reference; fetch a partial schema only if that Example leaves a
structural question unanswered. Schemas cover only the Early CLI subset.
`validate` remains responsible for references, Graph topology, Binding
context, Asset contents, Preflight and Resource limits.

Explore a preset before deciding how to construct a Voice. Use known one-based
GM program IDs (`gm:001`–`gm:128`) or GM drum note numbers (`drum:035`–`drum:081`)
where the preset API applies. Use a direct Project instrument node when its
parameters need Note binding. Keep parts separate while composing, then mix
them with Gain, `pan_mono`, `stereo_balance`, or `mix_matrix` as their channel
contracts permit. Add supported Effects after the balance is sensible; reverb
does not automatically compensate gain. Explicit `audio_pad` is needed to
leave rendered frames for an effect tail.

## 3. Validate and repair

Run `functone validate` after creating the Project and after structural edits.
Use `functone validate --json` when consuming diagnostics or Resource usage
programmatically. `resource_usage.resources[]` gives estimated work, limit,
remaining, excess and ratio; it is Preflight accounting, not peak memory.
Classify failures by `diagnostics[].code`, use `pointer` to find the authored
JSON value, and inspect `details` for typed values such as expected/actual
JSON type, missing field name, Operation ID, or ID constraints. A null Pointer
means the failing stage did not retain a reliable source location; do not
convert an internal Reader path or message text into a JSON Pointer. An
`incomplete` report means validation stopped at its first blocking failure.
Treat errors as strict contract failures: fix field names, value types,
references, binding types, port/channel shape, time ranges or resource use.
Do not rely on unknown fields being ignored. `functone project info --json`
reports definition counts, and a selected graph/output additionally runs
Preflight. For targeted, read-only structure lookup use `functone project
inspect FILE --json`, then add `--graph ID`, `--graph ID --node ID`, or
`--sequence ID`. Use `functone project references FILE --sequence ID --json`
to list direct incoming references. `project inspect` does not run Preflight
or assert that the Project is renderable; it can report parseable definitions
even when a reference is unresolved or render resources would exceed a
profile. It does not expand repeat/nested Sequence occurrences. Each pointer
is an RFC 6901 location in the current input file, not a durable ID.
`functone limits --json` reports profile budgets. Use `--profile large`, or the
Native-only `--profile native_authoring` for its measured intermediate-work
budget, only after checking which resource is exceeded. The latter is not
available in WASI/WASM and does not imply a duration or memory guarantee. Use
bounded `--limit` overrides only after inspecting the failed resource.

For performance-time Notes, use `project timeline`. Start with its summary,
then select a Renderer, source Sequence, or half-open frame/seconds/beat range.
It expands Notes under the Resource Profile's expansion limit and reports
source pointers plus nested Instance IDs and zero-based Repeat indices. Beat
queries use post-Swing positions. The report is not a DSP render or Preflight,
and does not list Sample Placement occurrences or effect tails.

For a failed report, read `code` first, use a non-null `pointer` for the exact
input field, and treat `details` as the typed repair context. A null Pointer
means no reliable source location was retained. Some Reader/Lowering/Preflight
errors use `early_cli_validation_failed`; in that case, use its human message
as a clue to the cause, then request only the relevant `operations info` or
`presets info` record. Do not turn a message or internal path into a guessed
JSON Pointer. After each local correction, rerun validation: an incomplete
report makes no claim about content not reached before the blocking error.
When validation succeeds, check remaining Resource headroom before rendering.

## 4. Iterate on sound safely

For analysis-guided editing, write down the objective and hypothesis first,
then keep evidence, inference, and the requested change distinct. Begin with
the same Graph Output or Node Tap and the same sample rate, channel layout,
PCM encoding, range, analysis domain, FFT settings, and meter options on both
passes. Use the Stem Comparison Summary for triage; inspect detailed reports
only for relevant Stems and intervals. Analysis describes a signal, not its
musical quality or the cause of a measured feature.

Before a semantic edit, use `project inspect`, `project references`, and, for
performance-time questions, `project timeline`. Confirm whether the target is
a shared Definition or a particular Occurrence. Do not broaden an unsupported
Occurrence request into an edit of the shared Definition. Build a v1 Edit
Request with `input_sha256`, run `project edit --dry-run`, and save to a new
Project path. Validate and render the candidate, then repeat the baseline
measurements with identical settings. Compare linear amplitude, dBFS, Power,
Power Ratio, and LUFS in their own units; keep undefined values undefined.

For arbitrary Graph Parameter changes not covered by Semantic Edit, use a
managed JSON transformation only when the target path and before/after values
can be recorded and the complete candidate can be validated. Never modify the
baseline Project, source assets, Render Manifest, or analysis artifacts.

Record each iteration as `objective`, `hypothesis`, `evidence`, `edit`,
`before`, `after`, `comparison`, `decision`, and `limitations`. Choose
`accept`, `reject`, `inconclusive`, or `no_edit_required`; a failed hypothesis
is a useful outcome. Do not equate a numeric target with an artistic judgment.
The end-to-end cases and concrete measurements are in
[`AI4D_COMPLETION.md`](AI4D_COMPLETION.md).

### Choose the least expensive useful verification

Reuse an existing WAV only when its Project/Render provenance and analysis
settings still match the candidate. After an edit, start with `validate` and a
Preview for a quick region check. Preview resets composition Effect history at
the selected start and is not generally equivalent to a Full slice. Use
Exact Range when PCM must match the corresponding Full Render interval; Exact
Range renders the full signal and crops it. Finish with a Full Render when the
whole arrangement or whole-file measurements are the objective.

For one intermediate signal, discover its top-level Audio Node and use
`render FILE --graph GRAPH --node NODE --port audio -o NEW.wav`. For several
signals, prefer one `stems render FILE --request REQUEST.json --output-dir
NEW_DIRECTORY` call, then `stems analyze NEW_DIRECTORY/manifest.json
--output-dir NEW_ANALYSIS_DIRECTORY`. Stems are Node Taps, not Solo Renders or
Mix Contributions.

Start analysis with compact Time-domain or Stem Summary output. Add only the
required FFT/features, Loudness or True Peak settings. Reuse completed WAVs
instead of repeating audio generation when they are still valid. When a long
WAV exceeds the full-analysis `analysis_channel_frames` budget, analyze a
bounded `--range`; this still reads, validates and hashes the whole input and
still observes the `wav_input_bytes` cap. A Range report describes that
selected segment and does not provide whole-file Integrated Loudness.

For fair comparisons keep PCM format, sample rate, channel layout, WAV/Node
scope, Range, Analysis Domain, FFT and meter settings aligned. `stems analyze`
uses PCM WAV by default; render-time `--analysis-domain internal` refers to
pre-PCM Q4.28 and is a different signal. Internal Loudness/True Peak are
unsupported. Range-based Stem reports retain WAV-local frame positions and
carry Node-local mapping separately. Do not average Range Integrated LUFS to
estimate full-program loudness.

Runtime Cache and GM Source reuse are bounded to a render request. A
multi-output render can share that work; independent CLI processes cannot.
There is no persistent cross-process Render or Analysis Cache. Preserve
Manifest/WAV hashes and revalidate artifacts after Project edits. Resource
limits are part of the safety contract; recover from a limit by narrowing a
legitimate analysis Range or selecting a suitable Preview, not by bypassing
Preflight. Exact Range does not reduce project-render work.

AI5f's verified workflow, measurements, CLI examples and known gaps are in
[`AI5F_COMPLETION.md`](AI5F_COMPLETION.md). Its timings are from one host and
do not include model or human decision time; they are not performance
guarantees. The repository does not claim listening evaluation when none was
performed.

Render a first full pass with `functone render --stats --json` for the
structured report, or `functone render --stats` for the existing human output.
The report and
`functone info FILE --stats --json` describe the quantized PCM file, not the
pre-export floating-point signal. Use Peak/RMS and full-scale counts to spot
obvious level problems; they do not replace listening. If audio cannot be
played in the authoring environment, do not claim an auditory assessment.

For time-domain detail, use `functone analyze FILE --json` on the WAV itself.
Start with a whole-file report or `--window 1s`, then use
`--range 8s:12s --window 0.1s` only for a region that warrants closer review.
The report includes sample peak/RMS, DC offset, channel statistics,
correlation/balance, and exact/threshold silence regions. It reads PCM16/PCM24
without resampling; all positions are relative to the WAV file. A standalone
Preview WAV begins at its own frame zero, which need not equal the source
Project frame. Keep sample rate, channels, range and analysis method aligned
when comparing results. RMS is not LUFS, Sample Peak is not True Peak, and a
PCM rail count is not proof of clipping. Do not infer an artistic problem from
silence or channel balance alone.

When frequency information is relevant, add `--spectral` for a compact
average Spectrum, band-power summary, and dominant bin-centered Peaks. Use
`--fft-size` and `--fft-hop` when comparing analyses that need another
resolution/coverage tradeoff, and use `--spectrum-bins` only when individual
bins are necessary. Bin spacing (`sample_rate / FFT size`) is not the same
as actual frequency resolution. Bin Power is neither PSD nor loudness;
spectral peaks are not notes or fundamental-frequency estimates. `--window`
creates time-domain statistics only; `--spectral-window` separately groups
FFT windows into temporal intervals. Start with coarse intervals such as 1s,
then narrow the `--range` and interval only where needed. Intervals are
assigned by FFT-window center, and their observed coverage may cross interval
boundaries. Spectral Features come from average Power, while Spectral Flux is
the normalized-power Total Variation between adjacent windows; Flux is not
onset detection. Keep Sample Rate, channels, range, FFT size and Hop aligned
when comparing. Do not infer artistic quality or a required mix correction
from these measurements alone.

When loudness or inter-sample peaks need inspection, request only those
measurements:

```sh
functone analyze mix.wav --loudness --json
functone analyze mix.wav --true-peak --json
functone analyze mix.wav --loudness --true-peak --loudness-step 1s --json
```

Loudness requires mono/stereo and 44.1/48/88.2/96 kHz. Its 100 ms internal
measurement grid is independent of report `--loudness-step`. Integrated uses
gated K-weighted blocks; Momentary and Short-term use complete 400 ms and
3-second windows without gating. The selected meter exposes the final
relative-gate pass count but not the absolute-gate pass count; the latter is
null with an explanation. True Peak is the pinned meter's 4x/2x FIR estimate,
not a guaranteed continuous-wave maximum. Align Sample Rate, range and
channel layout for comparisons. Loudness is not RMS; these observations alone
do not establish a mix defect, clipping event, or preferred normalization
target. See [`AI4B3_COMPLETION.md`](AI4B3_COMPLETION.md).

## Observe an existing DAG signal

Use `project inspect FILE --graph ID --json` to discover top-level Nodes and
their Operation IDs. Render one Audio Output to a new WAV, then pass that WAV
to the existing analysis CLI:

```sh
functone project inspect examples/ai1c_trials/frequency_of_blue.json --graph main --json
functone render examples/ai1c_trials/frequency_of_blue.json --graph main --node piano --port audio -o piano-node.wav --stats --json
functone analyze piano-node.wav --spectral --spectral-features --loudness --true-peak --json
```

The selected Node is evaluated as a Root with its upstream DAG dependencies.
It is not Solo Render, Source Separation, or a fixed Track. Downstream effects
are not included. The bounded Early CLI currently exposes top-level Primitive,
Sequence Renderer, and Sample Renderer Audio Outputs as port `audio`; use the
IDs returned by Inspection. `--preview` is unsupported. Exact `--range` fully
renders that Node Output and crops the requested half-open Frame range. WAV
statistics describe the quantized file; the Render Report's internal Q4.28
peak and PCM rail-overrun count describe the signal before encoding. These
values do not establish a mix defect or prior DSP saturation. See
[`AI4C1_COMPLETION.md`](AI4C1_COMPLETION.md) for scope and limitations.

To collect several existing Audio Node Taps in one invocation, retrieve the
CLI-only Request schema, list each Project Node Output explicitly, and render
to a new directory:

```sh
functone schema stem-request
functone stems render song.json --request stems.json --output-dir stems-output --range 8s:12s --format pcm24 --stats --json
```

The multi-output path shares Project preparation and Runtime cache within the
invocation. It retains each Node's own channel count and length, and does not
pad or resample outputs to align them. It supports Full and common Exact Range
only; Preview is rejected. `manifest.json` appears last as the completion
marker. Node Taps are not Solo Renders or Mix Contributions and are not
generally additive. Analyze each WAV with the existing `analyze` command, or
batch them through the Manifest-aware command:

```sh
functone stems analyze stems-output/manifest.json --output-dir summary --json
functone stems analyze stems-output/manifest.json --stem bass --range 8s:12s \
  --spectral --spectral-features --output-dir bass-range --json
functone stems render song.json --request stems.json --output-dir stems-new \
  --analyze --analysis-domain both --spectral --loudness --json
```

Standalone `stems analyze` verifies selected WAV hashes and declared shapes,
then calls the same Analysis Core as `analyze FILE`. WAV frame positions stay
WAV-local; a separate mapping identifies their Node-local frames from the
Render Manifest. Effect delay and tail do not identify a Note's performance
position. `wav` Render-time analysis measures encoded PCM after decoding;
`internal` measures pre-PCM Q4.28 without clamp or normalization and can report
values above 0 dBFS. `both` writes distinct reports. Internal Loudness and True
Peak currently fail explicitly because the meter's supported input range has
not been validated for such values. Compare Stems with matching sample rate,
channel count, range, Domain and analysis settings. Arbitrary Node Tap power or
LUFS is not a Final Mix contribution estimate or musical-quality judgment.
The Analysis Manifest is the completion marker. See
[`AI4C3_COMPLETION.md`](AI4C3_COMPLETION.md).

Edit a small number of notes, levels, pan positions or effect parameters at a
time. Use `functone render --range START:END --preview -o preview.wav` for a
quick region check. Preview is intentionally not guaranteed bit-identical to
the corresponding full-render slice: composition effect history is reset at
the selection start, while overlapping notes begin from their authored onset.
Use `--range START:END` without `--preview` when exact PCM is required; that
path renders the full Project then crops and therefore does not save render
work. Ranges are half-open and accept decimal seconds (`8s:12s`) or integer
frames (`384000f:576000f`).

For a successful self-correction loop, confirm `valid: true` and
`completion: "complete"`, review the Resource `remaining` values, then check
the Render Report's `status`, output metadata, SHA-256 and statistics. A
failed `render --json` report has `status: "failed"` and does not claim an
output artifact. The Render Report timing is one CLI invocation's elapsed
time, not an engine benchmark.

When editing an existing arrangement, inspect only the target Definition and
its direct references before changing it. For supported semantic changes,
prepare a Version 1 Edit Request, run `project edit FILE --edits REQUEST
--dry-run --json`, inspect the selected IDs and candidate Resource use, then
save to a new path with `--output`. The command applies sequential batches to
a source-span-preserving candidate and only publishes it after Reader and
Preflight succeed. It never overwrites the source or an existing destination.
Occurrence edits and Repeat splitting are not supported; use a general JSON
tool for other changes, then run `validate`. Reinspect and render the saved
Project to verify the intended result.

For a natural-language edit request, translate it into a checklist of target
part, authored Definition, desired field/value, and invariants to preserve.
Use `project inspect FILE --sequence ID` for authored values,
`project references FILE --sequence ID` to detect shared Definitions, and
`project timeline FILE` to map a requested performance-time event back to its
Source Note, Instance Path and Repeat Index. Timeline values can include
Transpose, Swing, Defaults, or Amplitude Ramp; do not write an effective value
back as an authored value. Use the matching semantic action when supported:
`transpose_notes`, `scale_note_amplitude`, `set_note_pan`, `shift_notes`,
`clone_sequence`, or `detach_instance`. Add `input_sha256`, run `--dry-run`,
review selected IDs, candidate validation and Resource headroom, then save to a
new file. Compare the edited Timeline against the invariants and render a full
or preview result as appropriate. Preview resets composition Effect history.

If a request targets only one Repeat occurrence, stop: current semantic editing
does not support Occurrence selection or Repeat splitting. Do not substitute a
Definition edit. A general JSON transformation is an option only when the
resulting references, Repeat counts, timing, tempo/swing/ramp behavior and
out-of-scope occurrences can all be checked. Otherwise explain the limit and
leave the Project unchanged. Keep the source and any relative-path Assets
together; the editor protects the input and refuses an existing output.

For files already in use, copy the Project to a new path before editing. Keep
source JSON and any sample assets together, use Project-relative asset paths,
and supply the documented SHA-256 when reproducibility matters. Do not
overwrite source material with a render; select a separate output path.

## 5. Finish and save

Run final `functone validate`, `functone render --stats --json`, and
`functone info final.wav --stats --json`. Confirm expected duration/frame
count, channel count, PCM format, Peak/RMS and correlation availability. Keep
the Project, any licensed assets, and a short note of the CLI version and
render choices in Git. Generated WAVs may be large; add them only when the
repository intends to version rendered deliverables. Review `git diff` and
`git status` before committing.

## Current Early CLI boundaries

This workflow describes the implemented Early CLI subset, not every Project
v1 or Runtime capability. It does not provide general-purpose project editing,
complete M5.1 schema discovery, arbitrary automation, streaming render, or a
persistent cache. Internal Q4.28 Loudness and True Peak are explicitly
unsupported pending validation of the meter input range; WAV Loudness and True
Peak are available through `analyze`. Operation descriptors cover the bounded Early
CLI subset but do not replace Reader/Preflight validation or describe every
Runtime operation. See `EARLY_CLI.md` and `OPEN_QUESTIONS.md` for exact coverage.
