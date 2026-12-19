# Instructions for this music repository

- Use Functone's installed `functone` CLI and `docs/AI_QUICKSTART.md` as the
  authoring interface; this is a song repository, not the Functone engine.
- For composition, GM Instrument Voice Envelopes, mixing, and Resource advice,
  consult `docs/AI_AUTHORING_GUIDE.md`. GM Instrument and GM Percussion both
  support explicit paired Voice Attack/Release envelopes when the renderer's
  Frames follow the Note Gate; do not copy settings without checking each
  instrument's Gate and intended tail.
- Begin with `functone capabilities --json` and `functone examples list --json`.
  Copy a suitable complete Project with `examples show ID`; query only the
  needed Operation/Preset details and partial Schema instead of loading every
  catalog entry or the entire Project Schema.
- Preserve existing Projects and assets. Make edits in a copy or a new branch,
  and never replace a source asset with a rendered WAV.
- Before editing an existing arrangement, inspect the authored Definition with
  `functone project inspect FILE --sequence ID --json` or
  `functone project inspect FILE --graph ID --node ID --json`, then check
  direct users with `functone project references FILE --sequence ID --json`.
  Inspection is read-only, does not run Preflight, and does not expand
  repeat/nested Sequence occurrences.
- For supported musical changes, prepare a Version 1 Edit Request, inspect
  direct Sequence references, run `project edit FILE --edits REQUEST
  --dry-run --json`, then save to a new path with `--output`. The command
  validates the complete candidate and never overwrites an existing file.
  Edits are Definition-scoped; occurrence edits and Repeat splitting are not
  supported. Use jq/Python for other JSON changes, followed by `validate`.
- For a request about one performance occurrence, use `project timeline` to
  identify its Source Definition, Instance Path, and zero-based Repeat Index.
  Do not edit the whole Definition as a substitute for an unsupported
  one-occurrence change. Check Timeline invariants after a supported edit.
- Run `functone validate`, then render and inspect the WAV with
  `functone info --stats --json` before calling a change complete.
- For objective time-domain inspection, start with
  `functone analyze mix.wav --json` or `--window 1s`, then analyze a shorter
  `--range` only when needed. Analysis is over decoded PCM16/PCM24 in WAV-local
  frames; it does not map Preview frames to Project time. RMS is not LUFS,
  Sample Peak is not True Peak, and full-scale count is not a clipping verdict.
- For frequency-domain inspection, explicitly add `--spectral`; use
  `--spectrum-bins` only when full bin arrays are needed. Band Power is not
  loudness, and bin peaks do not identify notes or instruments. Match Sample
  Rate, selected range, FFT size and Hop for comparisons. Add
  `--spectral-features` for an average-spectrum summary or
  `--spectral-window 1s` for coarse temporal spectrum and Flux; use a narrow
  `--range` before requesting short intervals. Flux is not onset detection,
  and interval assignment by FFT center does not imply interval-limited sample
  coverage.
- Request `--loudness` and `--true-peak` only when needed. Loudness supports
  mono/stereo at 44.1/48/88.2/96 kHz; `--loudness-step` changes report rows on
  the 100 ms grid, not the meter. Treat LUFS and FIR True Peak as objective
  estimates, not musical judgments or formal conformance claims.
- On validation failure, use the diagnostic `code`, `pointer`, and `details`
  when present. If the Pointer is null, use the message and targeted Operation
  or Preset Discovery; do not guess a source location. Revalidate after each
  local correction until the report is complete.
- After validation succeeds, inspect `resource_usage` headroom and use
  `functone render --stats --json` to verify the output artifact, hash, and
  quantized WAV statistics.
- To inspect an intermediate signal, use `project inspect FILE --graph ID
  --json` to discover the Node and Operation IDs, then render its Audio Output
  with `functone render FILE --graph ID --node NODE --port audio -o NEW.wav
  --stats --json`. This retains the selected Node's upstream dependencies;
  it is not Solo Render and excludes downstream effects. Analyze the resulting
  WAV with `functone analyze`. Node Output `--preview` is unsupported; Exact
  `--range` renders the full Node signal then crops it.
- Check `functone limits --json` and keep the Project within the selected
  Resource Profile. Use `render --range START:END --preview` for iteration;
  Preview resets composition Effect history, while Exact Range renders the
  full Project and crops it.
- A nonzero voice sample cut at a hard Gate can produce an audible step.
  Where appropriate, test the existing paired Voice Attack/Release Envelope
  on GM Instrument or GM Percussion Renderers whose source Frames follow the
  Note Gate, then revalidate Resource use and listen. It is Renderer-wide,
  not Note-specific; Note Release overrides remain unavailable.
- For several existing top-level Audio Outputs, request `functone schema
  stem-request` and use `functone stems render FILE --request REQUEST.json
  --output-dir NEW_DIRECTORY --json`. Request order is preserved. The command
  shares preparation and Runtime cache, supports Full/common Exact Range, and
  rejects Preview. Outputs are Node Taps, not Solo Renders or Mix
  Contributions; do not assume they sum to the final mix. The Manifest is the
  completion marker and is published last. Use `functone analyze` on each WAV.
- To compare these artifacts, use `functone stems analyze DIR/manifest.json
  --output-dir NEW_DIRECTORY --json`; use repeated `--stem ID` and WAV-local
  `--range` to limit detail. The command verifies each selected file against
  the Manifest and writes an Analysis Manifest plus detail reports. For
  Render-time measurement, request `--analyze --analysis-domain wav|internal|both`.
  Internal means unclamped pre-PCM Q4.28. Internal Loudness/True Peak currently
  fail explicitly; use the WAV domain. Do not interpret tap power or LUFS as
  final-mix contribution or a musical-quality score.
- Keep Projects, licensed source assets, and useful render notes under version
  control. Avoid committing temporary preview files or large WAVs unless they
  are intentional deliverables.
- If a Python or other generator is canonical, keep it with the generated
  Project, state what regeneration overwrites, and record interpreter,
  dependencies, seeds, CLI version and render conditions. The public
  [`generator_handoff` example](../examples/generator_handoff/README.md) shows
  a dependency-free deterministic package; it is an example, not an SDK.
- Do not claim to have listened to a render unless it was actually played and
  auditioned.
- For an analysis-guided edit, state an objective and hypothesis, preserve
  baseline Project/Asset/Manifest files, compare matching Analysis Domain and
  settings, and record evidence separately from inference and decision. Check
  Timeline and References before editing shared Definitions; use SHA-256
  preconditions, dry-run, and a new Project output. Re-render and repeat the
  same measurements before accepting a change. Measurements do not establish
  musical quality or causal attribution; see `AI4D_COMPLETION.md` in the
  Functone documentation for tested workflows and limits.
- Prefer a verified existing artifact when it matches the current Project and
  requested analysis. Use Preview for quick local feedback, Exact Range only
  when Full-render PCM correspondence is required, and Full Render for
  whole-program confirmation. Exact Range still performs a Full render then
  crops. Use one `stems render` request for multiple Node Taps and
  `stems analyze` for their PCM-domain comparison. There is no cross-process
  persistent Render Cache. Long WAV Range analysis still reads, validates and
  hashes the entire WAV, remains subject to the input-byte limit, and does not
  stand in for whole-file loudness. See `AI5F_COMPLETION.md`.
