# Functone AI Quickstart

Functone is an offline project-to-WAV renderer. A Project v1 JSON file describes
Sequences (notes and instances), Voice/Effect Graphs, tuning, tempo and output.
The native `functone` CLI validates the supported Project subset before
rendering. Audio is written as PCM24 by default; PCM16 is also available.

## Launch the CLI

On a Nix Flake-capable system, run the current repository package directly:

```sh
nix run github:ohac/functone -- --version
nix run github:ohac/functone -- capabilities --json
```

This builds from repository source; it is not a prebuilt GitHub Release.
For the released Linux x86_64 binary and checksum-verified installation steps,
see the [Functone 0.1.0 Release](https://github.com/ohac/functone/releases/tag/v0.1.0)
and [Linux binary guide](LINUX_BINARY_INSTALL.md).
Alternatively, install the CLI with Cargo on Linux:

```sh
cargo install --git https://github.com/ohac/functone functone-cli --locked
functone --version
```

If the repository is already cloned, `nix run . -- ...` uses its pinned flake.
`nix develop` is for Engine development, not required for ordinary song
authoring. The command examples below assume that `functone` is on `PATH`;
with `nix run`, place `nix run github:ohac/functone --` before each CLI
invocation. See the [AI Authoring Guide](AI_AUTHORING_GUIDE.md) for practical
composition, Voice Envelope, mixing, and Resource advice.

## First Project and Render

In an empty song directory, create and render a short valid project:

```sh
mkdir my-song && cd my-song
functone init --template piano
functone capabilities --json
functone validate functone.json --json
functone render functone.json --stats --json -o first-pass.wav
functone info first-pass.wav --stats --json
functone analyze first-pass.wav --json
```

`functone init` refuses to replace an existing `functone.json`. Default
Resource Profile is `standard`; consult `functone limits --json` before
increasing arrangement size. Native builds also support the explicit
`native_authoring` profile for a calibrated larger intermediate-work budget;
it is not available in WASI/WASM and does not guarantee any duration or RAM
footprint. When using the Nix launcher from this directory,
replace each `functone` prefix with `nix run github:ohac/functone --`.

## Discover complete CLI Examples

```sh
functone capabilities --json
functone examples list --json
functone examples show arrangement > new-project.json
functone validate new-project.json --json
functone render new-project.json --stats --json -o new-project.wav
functone info new-project.wav --stats --json
functone analyze new-project.wav --json
```

For an explicit paired GM Percussion Attack/Release example, validate and
render [`gm_percussion_envelope.json`](../examples/authoring/gm_percussion_envelope.json)
from the Engine Repository. The Example is not a song template or fixed
mixing recommendation.

`capabilities` is the compact inventory. Start from a complete Example and
inspect only the operations and presets needed for the piece:

```sh
functone operations info reverb --json
functone presets list --kind gm --search electric --json
functone presets info gm:005 --json
functone limits --json
```

For an existing Project, use the read-only structure commands to fetch only
the required definition. `project info` remains the summary/preflight view;
`project inspect` does not run Preflight and does not establish renderability.

```sh
functone project inspect examples/ai1c_trials/frequency_of_blue.json --json
functone project inspect examples/ai1c_trials/frequency_of_blue.json --graph main --json
functone project inspect examples/ai1c_trials/frequency_of_blue.json --graph main --node room --json
functone project inspect examples/ai1c_trials/frequency_of_blue.json --sequence piano_phrase --json
functone project references examples/ai1c_trials/frequency_of_blue.json --sequence piano_phrase --json
functone project timeline examples/ai1c_trials/frequency_of_blue.json --range 8s:12s --renderer bass --json
functone project timeline examples/ai1c_trials/frequency_of_blue.json --beats 16:24 --sequence bass_phrase --json
```

Inspection returns authored Definitions and direct References, not expanded
musical-time Occurrences. Definition arrays include RFC 6901 JSON Pointers
into the input file. References are direct inbound edges only. Use the pointer
for the current file version; it is not a persistent object ID. Unknown or
ambiguous selectors fail explicitly. The Project is never rewritten.

To inspect an intermediate Audio signal, discover its top-level Node ID and
Operation ID first, then render the Node Output into a new WAV and analyze that
artifact:

```sh
functone project inspect examples/ai1c_trials/frequency_of_blue.json --graph main --json
functone render examples/ai1c_trials/frequency_of_blue.json --graph main --node piano --port audio -o piano-node.wav --stats --json
functone analyze piano-node.wav --spectral --spectral-features --loudness --true-peak --json
```

Node Output preserves the original DAG's required upstream dependencies; it is
not Solo Render or Source Separation. It does not include downstream effects.
Use `--range START:END` for an exact interval: DSP history is rendered in
full, while PCM encoding writes only the selected range. Preview is unsupported
for Node Outputs. Current top-level audio ports use ID `audio`.

For several top-level Audio Node Taps, use the strict CLI-only Stem Request
Schema and render to a new directory. Request order determines output order;
the Manifest records each tap and does not guarantee that the outputs sum to
the final mix.

```sh
functone schema stem-request
functone stems render song.json --request stems.json --output-dir stems-output --json
functone analyze stems-output/piano.wav --spectral --loudness --true-peak --json
functone stems analyze stems-output/manifest.json --output-dir stem-analysis --spectral --spectral-features --json
functone stems render song.json --request stems.json --output-dir stems-with-analysis --analyze --analysis-domain both --spectral --json
```

`stems analyze` verifies each selected Manifest WAV hash/shape and writes
per-Stem reports plus `analysis-manifest.json`. Use `--stem ID` to narrow the
selection and the existing `analyze` options to request extra measurements.
For Render-time reports, `wav` measures the actual PCM file, `internal` measures
the unclamped Q4.28 signal, and `both` keeps these domains separate. Internal
Loudness/True Peak currently return an explicit unsupported error. A Stem Tap
is not a Mix Contribution; do not infer its percentage of the final mix from
RMS, LUFS, or band power. See [`AI4C3_COMPLETION.md`](AI4C3_COMPLETION.md).

For supported musical changes, use a versioned semantic Edit Request and
write to a new Project path. Definition edits affect every Instance that uses
the selected Sequence; inspect direct references first. Run dry-run before
saving. Occurrence edits and Repeat splitting are not currently supported.

```sh
functone project edit song.json --edits changes.json --dry-run --json
functone project edit song.json --edits changes.json --output song-edited.json --json
```

For an explicit Sequence Renderer Attack/Release Envelope, a selected Note's
positive decimal-string `attack_frames` or `release_frames` can be changed with
`set_note_attack_frames` or `set_note_release_frames`. Each field independently
overrides its Renderer value for that authored Note. See the
[per-note Envelope example](../examples/authoring/gm_percussion_per_note_envelope.json).
For a NoteField-frequency Sine Voice, a bounded `pitch_curve` can map rational
fractions of the expanded Gate to positive frequency ratios. Discover the
complete Sine bend/vibrato example with `functone examples show sine-pitch-curve`.
The same Note curve also supports NoteField-frequency Triangle, Square,
Sawtooth, and Pulse Oscillator Voice Nodes; discover all four with
`functone examples show oscillator-pitch-curves`.
HarmonicStack also follows the curve on its fundamental while keeping a
Nyquist-safe partial set fixed for that Note; discover it with
`functone examples show harmonic-stack-pitch-curve`.

Edit Request v1 supports Definition-scoped Note transpose, amplitude scaling,
Pan, Rational beat shifting, Sequence clone and Instance detach. It validates
the candidate with the normal Reader and Preflight; it does not implement a
general JSON serializer. See the AI3c section in [`EARLY_CLI.md`](EARLY_CLI.md)
for Tuning, inherited-value, sharing, and Repeat limitations.

For a natural-language change, locate its authored Definition with `project
inspect`, check who references a Sequence with `project references`, and use
`project timeline` when the request names a performance-time occurrence. Then
build a Definition-scoped Edit Request, preferably with `input_sha256`, dry-run
it, and save to a new path. Reinspect the changed timeline and validate/render
the saved Project. Never widen a one-repeat-occurrence request into an edit of
the shared Definition. Occurrence editing and Repeat splitting are unsupported;
decline or use a carefully validated general JSON transformation when its
musical invariants can be proven.

For an iterative edit, use Preview for a fast local check, Exact Range when
Full-render PCM correspondence is required, and Full Render for whole-program
confirmation. Exact Range keeps the full DSP history but converts only the
selected interval from the rendered Q4.28 buffer to PCM. It therefore avoids
encoding the rest of the WAV, but still performs the full DSP render and does
not guarantee lower render time or peak memory. Preview can reset composition
effect history at the selected range start.
For long WAV files, a bounded `analyze --range START:END` reduces decoded Q4.28
frames, while whole-file validation, SHA-256 and the 64 MiB input-byte cap
remain in force. Reuse a verified existing WAV when it still represents the
candidate Project; render several Node Taps together with `stems render` and
analyze their Manifest with `stems analyze`. See
[`AI_WORKFLOW.md`](AI_WORKFLOW.md) and [`AI5F_COMPLETION.md`](AI5F_COMPLETION.md)
for tested selection rules and constraints.

Use `project timeline` when you need repeat-expanded Note occurrences. It
shares the renderer's bounded Sequence expansion and Tempo Map frame mapping,
returns source Definition pointers and nested Instance/repeat paths, and does
not run DSP or establish renderability. Without a range or selector it returns
only a summary. Seconds/frame ranges are half-open; Beat ranges use rational
quarter-note beats after Swing. Sample Placement occurrences are not listed.

Do not load every descriptor or every Schema by default. Retrieve a relevant
part when an Example does not answer a structural question:

```sh
functone schema list --json
functone schema sequence
# Retrieve the full supported Project shape only when needed.
functone schema project
```

Schema files are embedded in the CLI and work offline. They describe the
supported Early CLI subset, not the full M5.1 Project Format. A Schema match
does not resolve references, run Preflight, or guarantee a successful Render;
always run `validate`. `examples show ID` prints a complete JSON Project. Use
a new destination with shell redirection because the shell may overwrite an
existing file before Functone runs.

Example IDs include `minimal`, `melody`, `polyphonic`, `arrangement`,
`percussion`, `effects`, `tempo`, and `afterglow`.

For the shortest local workflow, create a new directory and run:

```sh
functone init
functone validate
functone render --stats
functone info --stats --json
```

Run `functone init --help`, `functone validate --help`, or
`functone render --help` for command-specific options. `init` creates a
renderable `functone.json` without replacing an existing file. Its default
`minimal` template is a short Sine sequence; `--template piano` and
`--template jazz` select bundled starting arrangements.

## Discover sounds and supported operations

```sh
functone presets list --json
functone presets list --kind gm --search piano --json
functone presets info gm:027 --json
functone presets preview gm:027
functone operations list --json
functone operations info reverb --json
```

The catalog contains GM instruments (`gm:001`–`gm:128`), percussion
(`drum:035`–`drum:081`), 26 source presets and 30 effect presets (231 total).
The guitar/Wah additions include fixed Auto Wah, LFO Wah, saturation, amp,
and cabinet starts; use `presets info effect:ID --json` to inspect settings.
Four Stereo FDN effect presets accept Mono/Stereo and always output Stereo;
their internals are fixed. The names
identify Functone's implementations, not a promise of compatibility with a
standard sound set. Preset filters accept `gm`, `percussion`, `source`, or
`effect`; `--search` performs case-insensitive substring matching on stable ID
and name. Preset `info --json` includes the applicable operation and an
illustrative node fragment. `operations list` is specifically the set accepted
by the Early CLI, not every Runtime operation. `operations info ID --json`
includes a versioned descriptor for the accepted subset; validate the enclosing
Project because complex/context-dependent constraints remain enforced by the
Reader and Preflight. See [`EARLY_CLI.md`](EARLY_CLI.md),
[`PROJECT_SCHEMA.md`](PROJECT_SCHEMA.md), and
[`OPERATION_CATALOG.md`](OPERATION_CATALOG.md) for boundary details.

## Check and render

`functone validate` performs strict supported-subset checks and resource
preflight without rendering audio. Its `--json` output is suitable for
machine inspection. A successful render defaults to `functone.wav` and PCM24.
`functone render --json` returns a versioned machine-readable render report;
adding `--stats` includes quantized WAV statistics, and
`--format pcm16` selects PCM16 output. `functone info --stats --json` reports frame count,
duration, channel/sample format, per-channel Peak/RMS and counts, and Stereo
correlation when defined.

For a fast excerpt audition:

```sh
functone render --range 8s:12s --preview -o preview.wav
functone info preview.wav --stats --json
```

For objective time-domain inspection, analyze the rendered WAV directly. Begin
with whole-file statistics or coarse windows, then narrow only the region that
needs attention:

```sh
functone analyze new-project.wav --json
functone analyze new-project.wav --window 1s --json
functone analyze new-project.wav --range 8s:12s --window 0.1s --json
```

Analysis accepts standalone PCM16/PCM24 WAV and does not resample. Range is a
half-open interval in that WAV's own frames; seconds use ties-to-even frame
conversion, and integer frames use the `f` suffix. Window lengths accept the
same syntax. Exact/threshold silence defaults to -60 dBFS and a 100 ms minimum.
The optional windows partition the selected range without overlap or padding.
Preview WAVs start at their own frame zero; analysis does not map these frames
to Project time. A Range decodes only the selected PCM samples, but the entire
WAV is still read, checked against the 64 MiB input limit, structurally
validated and SHA-256 hashed. The 16,000,000 channel-frame limit applies to
the selected frames; without a Range it applies to the whole file.

For an optional frequency-domain overview, request FFT explicitly:

```sh
functone analyze new-project.wav --spectral --json
functone analyze new-project.wav --range 8s:12s --spectral --fft-size 16384 --fft-hop 8192 --json
functone analyze new-project.wav --spectral --spectrum-bins --json
```

The default FFT size/hop is 4096/2048. The report gives one-sided bin power,
fixed-band summaries and bin-centered local peaks. Add `--spectral-features`
for Power-weighted centroid, bandwidth, rolloff and flatness; add
`--spectral-window 1s` for interval summaries and normalized-power Flux:

```sh
functone analyze new-project.wav --spectral --spectral-features --json
functone analyze new-project.wav --spectral --spectral-window 1s --json
functone analyze new-project.wav --range 8s:12s --spectral --spectral-window 0.1s --json
```

`--window` remains the time-domain envelope option and is independent of
`--spectral-window`. Temporal FFT windows are assigned by their observed
center; their sample coverage can cross interval boundaries. Use `--range`
when samples must stay strictly within a region. Compact temporal output is
the default; `--spectral-detail detailed` adds channel values. Flux compares
adjacent normalized Power distributions and is not onset detection. Feature
values describe an average spectrum, not an average of per-window features.
Bin spacing is not guaranteed frequency resolution, peaks are not pitch
detection, band power is not loudness, and zero padding does not add frequency
information. Request all bins only when needed because the arrays increase
output size. Compare files using the same Sample Rate, range, FFT size and
Hop. See [`EARLY_CLI.md`](EARLY_CLI.md#ai4b2-spectral-features-and-temporal-spectrum)
and [`AI4B2_COMPLETION.md`](AI4B2_COMPLETION.md).

Interpret the measurements narrowly: RMS is not LUFS, Sample Peak is not True
Peak, and full-scale sample count is not a clipping count. Silence and stereo
imbalance are observations, not automatic musical defects. Signal statistics
do not replace listening or establish musical quality. See
[`EARLY_CLI.md`](EARLY_CLI.md#ai4a-time-domain-wav-analysis) for report fields,
rounding and resource bounds.

For perceptual loudness or inter-sample peaks, opt in separately:

```sh
functone analyze new-project.wav --loudness --json
functone analyze new-project.wav --true-peak --json
functone analyze new-project.wav --range 8s:12s --loudness --true-peak --json
functone analyze new-project.wav --loudness --loudness-step 1s --json
```

Loudness is limited to mono/stereo PCM at 44.1, 48, 88.2 or 96 kHz. It reports
Integrated and 100 ms-grid Momentary/Short-term summaries plus optional
temporal rows. `--loudness-step` is an output interval and must be a multiple
of 100 ms; it does not change loudness windows or Integrated gating. True Peak
uses a pinned polyphase estimate and identifies its implementation. These
values do not imply formal standards conformance, a normalization target, or
musical-quality judgment. RMS is not LUFS; Sample Peak is not True Peak; a
reported value above 0 dBTP does not prove that a DAC or earlier DSP stage
clipped. The selected range starts with fresh filter state, so a range result
can differ from that portion of a full-WAV analysis. See
[`AI4B3_COMPLETION.md`](AI4B3_COMPLETION.md).

For a Discovery-first authoring loop and the AI1c trial observations, see
[`AI_WORKFLOW.md`](AI_WORKFLOW.md) and the
[`AI1c trial record`](../examples/ai1c_trials/README.md).

Preview skips Notes that do not overlap the range and crops output. It starts
composition Effects with empty history at the range boundary, so it may differ
from the same slice of a full render. `--range` without `--preview` is exact
but renders the full Project before cropping. See
[`AI_WORKFLOW.md`](AI_WORKFLOW.md) for the composition loop and safety notes.

For machine-readable validation failures, inspect the first item in
`diagnostics` and prefer its stable `code`, RFC 6901 `pointer`, and structured
`details` over parsing `message`. `source_span` contains zero-based half-open
UTF-8 byte offsets and one-based line/Unicode-scalar columns when the parser
or Reader knows the source location. `completion: "incomplete"` means
validation stopped at a blocking error; later Project content was not
validated. Some Lowering and Preflight errors still use the generic
`early_cli_validation_failed` code without a Pointer. See
[`EARLY_CLI.md`](EARLY_CLI.md) for the current diagnostic coverage.

For self-correction, repair only the reported field/reference, then repeat
`validate --json` until `valid` is true and `completion` is `complete`. Use
`resource_usage` to find the constrained budget before simplifying an
arrangement. After repair, run `render --stats --json`; its report includes
the published file, WAV hash, and quantized audio statistics. Generic
`early_cli_validation_failed` diagnostics may have no machine-readable Pointer
or Details; use the message to locate the named field, consult the relevant
Operation/Preset Discovery record, and do not invent a Pointer.

## More detail

- [`AI_WORKFLOW.md`](AI_WORKFLOW.md): a practical, iterative authoring process.
- [`EARLY_CLI.md`](EARLY_CLI.md): exact CLI/project subset and examples.
- [`PROJECT_FORMAT.md`](PROJECT_FORMAT.md): Project v1 data model and timing.
- [`OPERATION_CATALOG.md`](OPERATION_CATALOG.md): operation contracts.
- [`ROADMAP.md`](ROADMAP.md): current AI roadmap and deferred work.
- [`AI4A_COMPLETION.md`](AI4A_COMPLETION.md): time-domain analysis contract,
  resource limits, baseline regressions and observed report sizes/timings.
- [`AI4B1_COMPLETION.md`](AI4B1_COMPLETION.md): spectral analysis contract,
  FFT resource bounds, test results and baseline measurements.
- [`AI4C1_COMPLETION.md`](AI4C1_COMPLETION.md): DAG Node Output selection,
  dependency semantics, resource handling, and render verification.
- [`AI4D_COMPLETION.md`](AI4D_COMPLETION.md): reproducible analysis-guided
  editing trials, before/after measurements, and limitations.

The short [song-repository AGENTS.md example](AI_SONG_REPO_AGENTS.example.md)
is for a music project repository. It is not the development instructions for
the Functone engine.

## Analysis-guided editing

State a production objective and an observable hypothesis before editing.
Render and measure a baseline, then narrow to relevant Stems and time ranges.
Use Timeline and References to check the authored Definition and all users;
compare only reports with matching domain and analysis settings. For supported
Note changes, use `input_sha256`, dry-run, and a new Project path. Validate,
render, and repeat the same measurements after editing. A changed measurement
can support or reject the stated objective, but does not prove musical quality
or identify a cause by itself. Record `accept`, `reject`, `inconclusive`, or
`no_edit_required`. See [`AI_WORKFLOW.md`](AI_WORKFLOW.md) and
[`AI4D_COMPLETION.md`](AI4D_COMPLETION.md).
