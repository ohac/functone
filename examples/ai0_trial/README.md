# AI0 authoring trial: Afterglow

This is a new 16-bar, 4/4, 118 BPM jazz study made for AI0. It uses a four-bar
Cmaj7–Am7–Dm7–G7 piano chord/melody phrase repeated four times, a repeating
bass line and a 4/4 GM kick/snare/closed-hat pattern. The output uses three
instrument renderers (GM acoustic piano, GM fingered bass, GM percussion), a
stereo mix matrix, Note Pan on melody/bass/hat events and a small reverb. The
final authored Project is [`ai0_jazz_16bars.json`](ai0_jazz_16bars.json).

The temporary generation and render directory was `/tmp/functone-ai0-trial`;
the full and Preview WAVs were not added to Git. Reproduce with the Nix
package from the repository root:

```sh
mkdir -p /tmp/functone-ai0-trial
cd /tmp/functone-ai0-trial
nix run /path/to/functone -- init
cp /path/to/functone/examples/ai0_trial/ai0_jazz_16bars.json functone.json
nix run /path/to/functone -- validate --json
nix run /path/to/functone -- render --stats -o full.wav
nix run /path/to/functone -- info full.wav --stats --json
```

The trial followed the AI Quickstart and Workflow. The project was first
initialized with the CLI, then authored from those guides and existing JSON
format examples. No independent AI session was available; this session
reproduced the independent user's steps as an agent, without Rust-source
inspection during composition. No audio player was available, so there is no
claim of listening evaluation.

## Trial record

- CLI: Nix-packaged `functone`, built from AI0 working tree, default standard
  profile. Rust code was unchanged. Timings are single shell `time -p` runs;
  they include Nix launcher overhead, exclude compilation (already cached),
  and are not performance benchmarks. Host CPU/OS/background load and max RSS
  were not captured.
- Explored: `--help`, `init --help`, `validate --help`, `render --help`,
  `info --help`, `presets list --json`, `presets info gm:027 --json`,
  `presets preview --help`, `operations list --json`,
  `operations info biquad --json`, and `limits --json`.
- CLI inventory snapshot: successful commands exited 0; the observed error
  commands exited 2. `init` prints creation status and has no JSON mode;
  existing target refusal returns exit 2 with `functone.json already exists;
  refusing to overwrite`. `validate --json` returns `schema_version`,
  `valid`, diagnostics and (on success) a render/resource plan;
  `project info --json` and `limits --json` are also structured. `render` is
  quiet by default, while `render --stats` prints a human summary of the
  quantized output; it has no JSON stats flag. `info --stats --json` returns
  strict file/stat fields including per-channel data and nullable
  `lr_correlation_coefficient`. `operations list --json` is a JSON array;
  `operations info ID --json` returns a summary, support flag and catalog
  reference, not full parameter schemas. Unsupported operation returns exit 2
  and `functone: Operation 'not-an-operation' is not supported by the current Early CLI`.
  Preset list and detail commands return JSON; `gm:027` preview produced
  12,000 mono PCM24 frames at 48 kHz, and its normalized statistics had an
  undefined (`null`) L/R correlation, as expected for Mono.
- Initial validation had two failures. First, a hand-authored JSON closing
  brace was missing (`UnexpectedEof`); the JSON parser highlighted the issue.
  Second, four stereo renderers exceeded the standard intermediate channel
  frame limit (18,744,408 vs 16,000,000). The composition was simplified to
  three renderers by keeping chord and melody in the same piano phrase. The
  final file validates under standard without overrides.
- Final preflight: 256 expanded notes, 8 maximum gate polyphony, 3 renderers,
  3 voice graphs, 1,562,034 estimated output frames, 2 channels, 4,686,102
  renderer output frames, 6,911,998 voice graph node frames and 15,620,340
  estimated intermediate channel frames. No DSP audio is rendered by
  validation.
- Final Project SHA-256: `c6646bf9d5cd0390d217c4979416d5f21ad4b8a342e098595902c15dd29199b7`.
- First full render: 32.542375 seconds, 1,562,034 stereo PCM24 frames,
  3.94 s wall / 3.61 s user / 0.26 s system (single invocation).
  WAV SHA-256 `9cd8bb11ade0411262d539338f5705a7a9774f6cbf535b69f1f29d4262d530d3`;
  Peak -18.59764286 dBFS, RMS -36.56096684 dBFS, full-scale count 0,
  correlation 0.99622622.
- Edit: piano melody note `m1` changed from amplitude 0.13 / pan 0.22 to
  amplitude 0.10 / pan 0.40. Validation still passed.
- Preview: `functone render --range 8s:12s --preview --stats -o preview.wav`;
  output range `[384000, 576000)`, 192,000 stereo PCM24 frames / 4 seconds.
  0.52 s wall / 0.47 s user / 0.04 s system. SHA-256
  `1719cc2db9ff6bcf87e138884d5dc9e2e5b8952cc6f54d634a14f154ba83b2c5`;
  Peak -18.56700077 dBFS, RMS -36.61466192 dBFS, full-scale count 0,
  correlation 0.99950640. CLI states that notes are evaluated from authored
  onsets and composition effects start with empty history at the range edge.
- Final full render after the edit: 1,562,034 stereo PCM24 frames; 3.83 s
  wall / 3.60 s user / 0.20 s system. SHA-256
  `dfc3a6a3c0a58f2548eca11e4f2f06e4fcb2c1f3e47249a07fe5c061d01ca600`;
  Peak -18.59764286 dBFS, RMS -36.62202367 dBFS, full-scale count 0,
  correlation 0.99551996. The final WAV remains in `/tmp`, not Git.

## Friction and roadmap input

- CLI JSON is useful for preflight, WAV stats, resource limits and catalog
  enumeration, but `operations info --json` is summary-level, not complete
  parameter schema. `operations list --json` lists 19 operations accepted by
  this Early CLI; it is not the full Runtime catalog.
- `presets list --json` returned a 198-entry array (128 GM instruments, 47
  percussion, 13 sources, 10 effects). The response is large for an initial
  discovery step; a family/filter option could be a usability improvement.
- Validate JSON diagnostics are structured but broad; the resource report is
  useful and identifies profile/budget. Unknown operation and existing-file
  errors print to stderr and exit 2. `init` has no JSON output.
- Range Preview is fast for this small example (0.52 s versus 3.83 s full in
  one run), but it is approximate where effect history matters. Exact range
  performs a full render then crops.
- MP5 regression: the unchanged checked-in 32-bar Jazz fixture rendered via
  `nix run . -- render examples/early_cli/jazz_demo_32bars_project.json
  --profile large -o /tmp/ai0-jazz-32-check.wav`; one wall observation was
  11.58 s (10.77 s user, 0.60 s system; Nix launch included, build cached),
  and its SHA-256 remained `4f84198c26700403da0e654e787327372d0ff4968e82f800ed06a25fe0b47fb3`,
  matching the MP5 record. Max RSS/background load were not measured, so this
  is a checksum regression check, not a comparable performance result.
- Operation parameter discovery/schema, filtered catalog output and more
  localized validation details map to AI1/AI2. Safe semantic inspection/edit
  and batch changes map to AI3. Region analysis and stems map to AI4. Voice
  caching and range-render efficiency map to AI5. Manifested artifact delivery
  and an end-to-end adapter map to AI6.
