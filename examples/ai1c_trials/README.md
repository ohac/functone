# AI1c Discovery-driven authoring trial

## Project

[`frequency_of_blue.json`](frequency_of_blue.json) is a new 16-bar, 4/4,
120 BPM jazz-funk study in F minor. It has a four-bar Fm9–Dbmaj9–Gm7b5–C7
phrase, repeated across four sections, with a distinct variation in Note
amplitude and Pan. The three Sequence Renderers are electric piano (GM
program 5), fingered electric bass (GM program 34), and a GM drum kit. A Sine
layer in the piano Voice Graph supplies a simple lead line. The bass and drums
use eighth-note swing; piano and lead phrases use section-level linear
Amplitude Ramps. A Project-level Reverb is mixed at 0.16. The Project was
created as a new composition; it does not modify the AI0 Afterglow or the
published Example Projects.

Reproduce from the repository root with the installed Functone CLI:

```sh
functone validate examples/ai1c_trials/frequency_of_blue.json --json
functone render examples/ai1c_trials/frequency_of_blue.json --stats -o frequency_of_blue.wav
functone info frequency_of_blue.wav --stats --json
functone render examples/ai1c_trials/frequency_of_blue.json --range 8s:12s --preview -o frequency_of_blue_preview.wav
```

Use fresh output names or remove/copy outputs intentionally before running;
the repository does not contain the generated WAVs.

## Trial method and limits

No independent AI session was available. The same agent performed an
information-limited authoring pass using `docs/AI_QUICKSTART.md`,
`docs/AI_WORKFLOW.md`, the installed Nix CLI's help and Discovery commands,
and JSON editing. Previous conversation context and the AI0 trial record were
available, so this is not an independent or blind-agent evaluation. The
Afterglow Project itself was retrieved through `functone examples show
afterglow`; Rust sources and the detailed Operation/Project Format documents
were not consulted until authoring was complete and integration verification
began. There was no audio playback device, so no listening assessment is
claimed.

The authoring discovery loop used Capabilities and Example listing first,
retrieved `arrangement`, `percussion`, and `afterglow` through Example
Discovery, and searched the electric-piano and bass Preset families. Targeted
detail requests covered `gm:005`, `gm:034`, `drum:038`, and the
`gm_instrument`, `gm_percussion`, and `reverb` Operations. The Sequence Schema
was useful to confirm Swing and Ramp structure. The Graph Schema was retrieved
but proved unnecessary for authoring because the complete Examples showed the
graph shape; the Project Schema was used during the integration check rather
than as an initial authoring prerequisite.

Observed CLI stdout sizes (bytes) included:

| Output | Bytes |
|---|---:|
| Capabilities JSON | 3,488 |
| Example list JSON | 2,366 |
| `arrangement` / `percussion` / `afterglow` Project JSON | 6,663 / 2,926 / 20,779 |
| Operation list JSON | 1,619 |
| Operation detail: `gm_instrument` / `gm_percussion` / `reverb` | 3,566 / 3,196 / 2,818 |
| Filtered Preset list: `electric` / `bass` | 4,376 / 5,951 |
| Preset detail: `gm:005` / `gm:034` / `drum:038` | 1,216 / 1,221 / 1,080 |
| All Presets list JSON | 101,288 |
| Standard limits JSON | 1,809 |
| Sequence / Graph / Project Schema | 2,867 / 51,608 / 56,865 |

These are captured CLI output byte counts, not a count of material actually
inserted into an AI context and not token estimates. The full Preset list and
Graph Schema were much larger than the targeted searches or Examples; a
production workflow should skip them unless needed.

## Iterations and validation

Four draft validations failed before the successful version:

1. Two drafts had invalid Note/Instance IDs (uppercase or punctuation); IDs
   were changed to the supported lowercase form.
2. A four-Renderer draft exceeded the standard `intermediate_channel_frames`
   budget. Adding a fifth voice would have made it worse. The Sine lead was
   combined into the electric-piano Voice Graph instead, leaving three
   Renderers. The standard profile then passed without overrides.

Preset details also exposed a correction needed before the final pass:
   the example arrangement's original GM program choices were replaced by
   program 5 and 34 to match the selected electric piano and fingered bass.
One piano note was then changed from amplitude 0.11 / Pan -0.14 to amplitude
0.095 / Pan -0.25. No source file outside the new trial Project was changed.

Final Preflight: 456 expanded Notes, maximum gate polyphony 12, 3 Renderers,
1,536,000 output frames, 2 channels, 4,608,000 renderer output frames,
15,849,600 cumulative Voice Graph node frames and 15,360,000 estimated
intermediate channel frames. The last two figures are close to the standard
limit of 16,000,000; future additions should first reduce graph work or
arrangement density and re-run Preflight.

## Render results

The final Project SHA-256 is
`d5f3fa1038e0fd4f0dc5c9fcec5f5e04941bf817bce60ee67b2c69a76b142dc5`.
The final PCM24 WAV SHA-256 is
`e03cbc1d07f950cc5c2b0051e5c99770db058135f0d3cae2dda4b817c92ff7d6`.

The first successful full render was from the preceding draft, before the
selected Preset IDs were applied to the Graph and before the small piano-note
edit. It was 1,536,000 stereo PCM24 frames, Peak -16.6730 dBFS, RMS
-33.3367 dBFS, 0 full-scale samples, and L/R correlation 0.98653111; its WAV
SHA-256 was `a03baa39bc229b0eef40db22190f9ac93588fbbe21975df289fc1ba8036f48d4`.
The attempted timer path was unavailable in the environment (`/usr/bin/time`
was not installed), so that pass has no recorded elapsed time or RSS.

| Render | Output | One-run timing | Peak / RMS | Full-scale | L/R correlation |
|---|---|---:|---|---:|---:|
| Final full render | 1,536,000 stereo frames; 32 s; PCM24 | 1.291 s wall (1.158 s user, 0.125 s system) | -14.7622 / -30.6522 dBFS | 0 | 0.98380163 |
| Preview `8s:12s` | 192,000 stereo frames; 4 s; PCM24 | 0.169 s wall (0.154 s user, 0.014 s system) | -15.2275 / -29.6702 dBFS | 0 | 0.99218477 |

Timings used the Nix package's `result/bin/functone` directly, excluded
compilation and launcher startup, are single observations, and have no RSS
measurement. Preview begins composition Effects with empty history at its
start, so it is not guaranteed to match the corresponding full-render slice.
The full and Preview WAVs are temporary and are not committed.

## Integration checks

- The new Project passes `validate --json`, the embedded Project Schema, and
  an independent `check-jsonschema` 0.40.0 Draft 2020-12 validation.
- All eight CLI-discovered complete Examples, the new Project, Afterglow and
  the 32-bar Jazz Project pass the independent Project Schema validation.
- All 19 Operation examples and all 198 Preset examples were obtained from
  Discovery, placed one at a time inside complete Project/Graph documents,
  and passed the independent Project Schema validator (217 documents). This
  is structural Schema coverage. Existing Rust tests separately pass each
  Operation/Preset fragment through Early CLI Preflight; examples are not
  claimed to be stand-alone complete Projects.
- AI1b's existing independent meta-schema checks and positive/negative Schema
  tests were reused; AI1c made no Production Rust or Schema changes.
- The 32-bar Jazz PCM24 WAV retained SHA-256
  `4f84198c26700403da0e654e787327372d0ff4968e82f800ed06a25fe0b47fb3`.
  The AI0 Afterglow WAV retained SHA-256
  `dfc3a6a3c0a58f2548eca11e4f2f06e4fcb2c1f3e47249a07fe5c061d01ca600`.

## Comparison and handoff

Compared with AI0, filtered Preset discovery made it easier to narrow sounds,
operation details clarified Note bindings, Example discovery supplied complete
multi-part and percussion structures, and validate JSON gave actionable
Resource usage. The schema was not needed wholesale. Validation errors could
be corrected locally; the remaining authoring friction is editing shared
Sequences safely by hand and staying within a close Resource budget. Output
statistics do not establish musical quality.

AI2 should preserve the useful Resource fields while improving diagnostics
with stable codes, JSON Pointers and clearer causes/repair hints for invalid
logical IDs and budget overruns. Structured Render summaries would remove the
need to reconcile the human `render --stats` line with `info --stats --json`.
AI3 can address targeted Sequence/Note inspection and edits, especially shared
phrase instances. AI4 can support region/part analysis beyond whole-file
statistics. AI5 remains responsible for Cache and Preview efficiency. AI6 can
manage Project/Render artifact association. AI1c added no AI2+ implementation.
