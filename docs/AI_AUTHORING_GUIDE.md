# AI Music Authoring Guide

This guide adds practical composition and sound-quality guidance to the
[AI Quickstart](AI_QUICKSTART.md) and [AI workflow](AI_WORKFLOW.md). It covers
the current Early CLI only. Start with `functone capabilities --json`, use
complete CLI Examples as Project-shape references, and run `functone validate`
before rendering. Project Format design documents may describe fields that
the current Reader does not accept.

## 1. Build a musical arrangement

Plan a short form first: tempo, sections, harmonic rhythm, parts, and a
deliberate ending. Keep a melody or motif recognizable while varying phrase
length, register, rhythm, and dynamics. Give bass, harmony, percussion, and
lead separate musical roles. Preset names identify Functone implementations;
they do not guarantee a standardized sound or matched loudness.

Use Note `amplitude` as an authored dynamic/velocity input, not as an automatic
master fader. Vary it for phrase shape, accents, and quieter ghost notes. A
sequence instance `amplitude_scale` or `amplitude_ramp` changes a whole
instance/ramp, not the contour inside each voice. Change Gate relative to
Duration to make notes detach or connect; do not force one Gate ratio on every
part. Small rational beat offsets can create deliberate microtiming. Small
offsets among chord tones can soften a block chord, while repeated offsets can
also make the part sound late or untidy. Test a few notes and inspect the
timeline before applying a pattern widely.

Swing is optional and scoped to a Sequence Instance. The Early CLI supports
eighth- or sixteenth-note subdivisions with a first-subdivision share in
`[1/2, 1)`. A ratio of `1/2` is straight. Use it only where the part and style
call for it; a swung beat does not mean every event should move. The existing
`tempo_maps` facility supports stepped quarter-note BPM changes. It does not
change Delay time automatically.

Pan is authored per Note. For a stable lead, choose a consistent position or
make only small phrase-level changes. `pan_mono` and `stereo_balance` are
different graph operations: mono panning distributes a mono signal between
channels, while stereo balance attenuates one side. Neither numeric result
alone establishes good stereo placement.

For repeatability, if using a script to generate timing or dynamics, use a
fixed random seed and keep the script with the Project. Treat the generator
and Project as either a documented pair or choose one as the source of truth;
regenerating from an older script can erase direct JSON edits. Record Python
version, dependencies, external inputs, Functone version/commit, render
settings, and hashes. Keep each revision as a separate Project/WAV pair. Git
works for text Projects and scripts; use Git LFS only when large licensed
assets or intentional audio deliverables belong in that song repository.

## 2. Duration, Gate, envelopes, and tails

These lengths have different roles:

| Term | Meaning in the current Sequence workflow |
|---|---|
| `duration` | Musical Note extent used in the authored Sequence. It is not a command to synthesize a release. |
| `gate` / `gate_frames` | The half-open sounding/control interval from the resolved onset to Gate end. The Voice receives the Gate length as its `frames` NoteField in the common pattern. |
| Voice generation frames | The per-Note Voice Graph extent required by the renderer. With a paired Envelope it includes Gate frames, Release frames, and the endpoint frame. |
| Attack / Release | The current bounded Sequence Renderer amplitude Envelope. Attack rises from zero; Release goes from Gate end to zero. A Note can independently override either value when the Renderer has a valid paired Envelope. |
| Effect tail | Audio remaining after processing, such as Delay/Reverb output. Effects keep their input extent; they do not add frames by themselves. |
| `audio_pad` | Appends an explicitly chosen number of zero frames before an Effect so the Effect can process that interval. It cannot restore a Voice release already cut off. |
| Sequence / Renderer extent | The logical Sequence extent plus positioned Voice tails; the composition output covers the contributing extents. It is not an automatic song-length/tail estimator. |

If a non-zero waveform is cut at Gate end, the adjacent samples may jump and
sound like a click. A chord ending together can add several such steps. Short
Gates, high-frequency content, and later Gain can make a boundary more
noticeable. A Master Gain increases the level of existing discontinuities; it
does not smooth them. A Limiter controls peaks under its existing algorithm,
but is not a substitute for a smooth note ending. Reverb adds a tail only
within the frames it receives; `audio_pad` creates a processing interval, not
a note release. Always compare the actual rendered result and listen where
possible. There is no universal adjacent-sample threshold for audible clicks.

## 3. GM Instrument Voice Envelope

GM Programs 25–29 and 33–35 expose an explicit `model_version` literal on
`gm_instrument`. Omitted or `1` selects the legacy implementation; `2`
selects a separately measured plucked-string variant for those Programs.
Other Programs reject version 2. The
[model comparison Project](../examples/authoring/gm_guitar_model_versions.json)
compares Jazz and Clean guitar. The
[selected guitar and bass Project](../examples/authoring/gm_selected_instrument_models.json)
demonstrates nylon/steel arpeggios, muted guitar rhythm, and a common bassline
across acoustic/finger/pick models. Inspect the
[GM Instrument Guide](GM_INSTRUMENT_GUIDE.md) for measured source-level
differences and limits. The models are not loudness matched; set gain in the
project mix for the arrangement.

The bounded Early CLI supports a paired `envelope_attack_frames` and
`envelope_release_frames` argument on a Sequence Renderer Voice. Both must be
present, positive `frame_count` values. The Voice Graph declares matching
`frame_count` Parameters. In the supported GM Instrument path, a source whose
`frames` binding follows `gate_frames` is extended to the renderer's Voice
extent when the Envelope is enabled; the renderer then applies the amplitude
curve to the Voice output.

The following complete runnable Example uses GM Electric Piano 1 (program
number 5), 48 kHz, 120 BPM, two bars of melody/chord notes, a 12-frame Attack,
and 4,800-frame Release. It is a starting point, not a universal preset or
Envelope recommendation:

```sh
functone validate examples/authoring/gm_electric_piano_envelope.json --json
functone render examples/authoring/gm_electric_piano_envelope.json \
  --stats --json -o gm-electric-piano.wav
functone info gm-electric-piano.wav --stats --json
functone analyze gm-electric-piano.wav --json
```

The canonical structure is visible in the Example. Its two Voice arguments are
literal decimal strings, and the Voice Graph declares matching types:

```json
"arguments": {
  "frequency_hz": { "kind": "note_field", "field": "frequency_hz" },
  "amplitude": { "kind": "note_field", "field": "amplitude" },
  "frames": { "kind": "note_field", "field": "gate_frames" },
  "envelope_attack_frames": { "kind": "literal", "value": "12" },
  "envelope_release_frames": { "kind": "literal", "value": "4800" }
}
```

```json
"envelope_attack_frames": { "type": { "kind": "frame_count" } },
"envelope_release_frames": { "type": { "kind": "frame_count" } }
```

At 48 kHz, 12 frames are 0.25 ms and 4,800 frames are 100 ms. Convert a
desired time using `seconds × sample_rate` and choose a nonnegative integer
frame count; use the actual Project sample rate. The Release is added after
the Gate and increases Voice extent and Resource work. The effective Attack
must not exceed each expanded Note's Gate. The Renderer Envelope supplies
both defaults; an authored Note may independently override either with a
positive decimal-string frame count, for example
`"attack_frames": "24"` and `"release_frames": "2400"`. Omitted fields
inherit the corresponding Renderer value. A short per-Note Attack can make a
Note valid when the Renderer default would exceed that Note's Gate. The
overrides travel through Instance, Repeat, and Swing expansion and require
the Renderer to declare its valid Attack/Release pair; neither field enables
an Envelope by itself. The runnable example is available with
`functone examples show per-note-envelope` and at
[`gm_percussion_per_note_envelope.json`](../examples/authoring/gm_percussion_per_note_envelope.json).

AI6a controlled Electric Piano comparisons found that the existing paired
Voice Envelope reduced Gate-boundary sample steps in tested Projects. As
optional experiment starting values at 48 kHz, the trial notes included:

| GM part | Release frames | Approximate time |
|---|---:|---:|
| Electric Piano | 4,800 | 100 ms |
| Finger Bass | 720 | 15 ms |
| Muted Guitar | 420 | 8.75 ms |
| Alto Sax | 900 | 18.75 ms |
| Vibraphone | 6,200 | 129 ms |

These are trial starting points only, not optimized settings or fixed guidance.
Choose by listening and comparing the actual arrangement. A small measured
reference table is available in [AI6b.5 GM Reference Measurements](AI6B5_GM_REFERENCE.md).
It is a source-level comparison under stated conditions, not a gain preset or
mix target.

## 4. GM Percussion

GM Percussion is not the GM Instrument Voice path. Percussion uses a
`gm_percussion` source and a `gm_percussion_note_number` NoteField. A paired
positive Attack/Release Envelope is supported when its `frames` argument
follows `gate_frames`: the source is generated for `Gate + Release + 1`, with
the final frame as the zero endpoint. A literal frame count that merely equals
one Gate is not treated as Gate-following. The Renderer Envelope provides the
default; a Note can override its Release as described above.

GM Percussion also supports the same explicit paired Attack/Release arguments
when its `frames` binding follows `gate_frames`. The complete
[`gm_percussion_envelope.json`](../examples/authoring/gm_percussion_envelope.json)
Example combines Kick, Snare, Closed Hi-Hat, and Crash over two bars at 48 kHz.
Validate and render it with the commands above. The no-Envelope form remains
available in [`gm_percussion_sequence_project.json`](../examples/early_cli/gm_percussion_sequence_project.json).

This is a Renderer-wide Envelope with optional per-Note Attack and Release
overrides. Explicit positive `frame_count` arguments are a pair, effective
Attack may not exceed a Note's Gate, and the Gate-following source is generated
for `Gate + effective Release + 1` frames. The last frame is the zero endpoint. A literal
`frames` value is not expanded, even when it happens to equal one Note's Gate;
unrelated extent mismatches remain errors. Envelope-free Projects retain their
previous rendering.

GM Percussion presets can produce different samples before Gate when asked to
generate different total frame counts. Matching a longer Envelope source to a
shorter render's prefix is not guaranteed. A Release override changes its
source generation frame count and can change pre-Gate samples for some
presets. An Attack-only override leaves source-generation frames unchanged, so
the raw Source can still be reused while the per-Note Envelope is applied
independently. The longer source and Release add planned Voice work; Attack
does not extend Voice extent. Kick, Closed Hi-Hat, Ride,
Crash, and other kit sounds have
different decays; choose Gate and Release by musical intent and compare the
render. Do not treat the optional Envelope as an automatic fix for every
discontinuity. One-shot behavior and natural-release modes are not implemented.

## 5. Mixing and analysis

GM Programs can have very different levels and timbres. A matched one-note
comparison in AI6a found a large RMS difference between two Programs; it does
not yield a universal correction. GM Velocity controls the source's
velocity-sensitive behavior and is not guaranteed to be linear Gain. Note
Amplitude used as Velocity, an explicit source `velocity`, downstream linear
`gain`, and `mix_matrix` coefficients act at different points. Master Gain
multiplies the sum. Balance parts by arrangement and repeated listening, not
by assuming one Program-to-Gain conversion.

Use `functone project inspect` to find top-level Node Outputs and render Node
Taps or a batch of Taps when a signal comparison is useful. A Tap includes its
upstream graph but excludes downstream effects; it is neither a Solo Render
nor a Mix Contribution. Taps may differ in length and are not generally
additive. Compare the part, post-mix, and post-effect signals explicitly when
the cause matters. A stem's RMS, LUFS or band power is not its percentage
contribution to the final output.

For PCM WAV, `functone analyze` reports decoded PCM metrics. Use matching
sample rate, channels, range, FFT settings, and meter options for comparisons.
Peak/RMS are sample-domain measurements; LUFS includes its meter/gating
contract; True Peak is an estimate from the implemented oversampling filter.
DC offset, silence and high-frequency power are observations, not automatic
fault diagnoses. Sparse notes and long rests lower whole-file RMS. A large
sample-to-sample step is different from rail clipping, and a nonzero
full-scale count does not alone prove audible clipping. Listen to the audio
when possible; do not claim a quality improvement from analysis alone.

Use `--spectral` and `--spectral-features` only when frequency information is
useful. Absolute Band Power and Power Ratio are distinct. A low-frequency
component in one Node Tap does not establish that it caused the final mix's
low-frequency content; phase, correlation, Mix coefficients, and downstream
effects matter. Sample Peak differs from True Peak.

WAV analysis uses PCM WAV (`pcm_wav`). Render-time `--analysis-domain
internal` uses pre-encoding Q4.28 and can differ due to quantization and rail
clamp. Internal Loudness and True Peak are currently unsupported. Never mix
these domains into one comparison. A metric supports an editing hypothesis;
it cannot determine musical quality or identify a cause by itself.

## 6. Tempo, Delay, and ending

Swing is an optional Sequence Instance transform; Tempo Map changes are
piecewise constant in rational quarter-note beat positions. Delay currently
takes fixed `delay_seconds`, not a beat division or tempo-following value. To
set a delay equal to a chosen beat subdivision, calculate
`60 / BPM × quarter-note-beat fraction` seconds for the relevant tempo. A
fixed Delay will not change when the Tempo Map changes.

Reverb and FDN Reverb preserve input extent. Put `audio_pad` before the effect
to append zero input frames that the effect can process. For example:

```json
"pad": {
  "kind": "primitive", "op": "audio_pad",
  "parameters": { "tail_frames": { "kind": "literal", "value": "144000" } },
  "inputs": { "audio": { "kind": "node_output", "node": "mix", "port": "audio" } }
}
```

At 48 kHz, 144,000 frames is 3 seconds. This sets an explicit processing
window; it does not guarantee that a Reverb reaches silence within it. Check
the final frames at several documented thresholds, inspect the signal before
and after effects, and listen where possible. A silent tail can be intentional;
do not treat it as an error by default.

For a shared-network stereo field, `stereo_fdn_reverb` accepts Mono or Stereo
and always returns Stereo. Its Wet Side width control does not alter Dry
positioning, and its predelay delays only the Wet input. It is a distinct
operation from the existing per-channel `fdn_reverb`. Use the
[`Stereo FDN example`](../examples/early_cli/stereo_fdn_reverb_project.json)
to inspect explicit padding before the effect; `audio_pad` controls how long
the effect can process, but does not guarantee silence by the end.

The optional `early_reflections_mix` value in `[0,1]` defaults to `0`,
preserving the MP8b path. A nonzero value blends fixed feedforward taps with
the late FDN Wet response; taps read input history and do not lengthen the
output or feed the FDN. `width` continues to affect only Wet Side. These taps
are a compact fixed effect, not a configurable room-geometry model. See the
[`MP8c example`](../examples/early_cli/stereo_fdn_reverb_early_reflections_project.json).

The effect preset catalog also includes Stereo FDN `small_room`, `chamber`,
`hall`, and `plate_style` variants. They accept Mono/Stereo, always output
Stereo, and preserve the input extent. Preset internals are fixed; use the
`stereo_fdn_reverb` Operation for explicit settings. The plate-style name is
an audible design target, not a physical plate model. Add `audio_pad` before
the effect when the rendered Project needs an explicit tail interval. The
bounded Preset Preview builds that pad for these four previews only. See the
[`MP8d completion record`](MP8D_COMPLETION.md).

For pitch/time modulation, use the Pure `modulated_delay` Operation with
explicit parameters. A short base delay, modest depth, low LFO rate, zero
feedback, and partial mix gives a Chorus-style starting point; a short delay
with mix near one gives Vibrato-style output; a very short delay and feedback
can produce a Flanger-style response. These are parameter combinations, not
separate presets. The LFO begins at the first frame of the input Buffer and
shares phase across channels. Channel count and extent are preserved, so add
`audio_pad` before the operation when an explicit longer processing window is
needed. The shared f64 ring is bounded to 1,048,576 frames; inspect Preflight
and `functone operations info modulated_delay --json`. The
[`modulated-delay comparison project`](../examples/early_cli/modulated_delay_project.json)
provides Dry, Chorus, Vibrato, and Flanger outputs from the same GM Clean
Guitar source.

For a Stereo Chorus, use the distinct Pure `stereo_chorus` operation. It
accepts Mono or Stereo and always returns Stereo, preserving the start frame
and extent. Its six required parameters are `base_delay_seconds`,
`depth_seconds`, `rate_hz`, `phase_cycles`, `phase_offset_cycles`, and `mix`.
The right LFO phase is the normalized left phase plus the finite offset in
`[0, 1]` cycles. Stereo inputs are processed independently without crossfeed;
the same f64 delay ring is reused for both channels. The bounded ring plan is
shared with the DSP and capped at 1,048,576 frames (8 MiB). There is no
automatic tail extension; place `audio_pad` before the effect as in the
[`stereo-chorus example`](../examples/early_cli/stereo_chorus_project.json).

For periodic level movement, `tremolo` applies a shared gain curve between
`1-depth` and `1` without makeup gain. For moving Mono placement, `auto_pan`
uses equal-power panning; for Stereo, it performs attenuation-only balance
without crossfeed. Depth-zero Mono Auto Pan is centered at about −3.01 dB per
channel, unlike Stereo Chorus's Mono duplication, and the Auto Pan sign is
opposite to `stereo_balance`. See the [Tremolo and Auto Pan
example](../examples/early_cli/tremolo_auto_pan_project.json) and inspect each
Operation's machine-readable description before adapting its Phase or rate.
Phase offsets 0, 0.25, and 0.5 are shown there for comparison. This is a
single delayed voice per channel, not a multi-voice chorus or a preset.

The effect catalog also provides fixed starting settings: `modulated_delay_chorus`,
`modulated_delay_vibrato`, `modulated_delay_flanger`, `stereo_chorus_subtle`,
`stereo_chorus_deep`, `tremolo_classic`, and `auto_pan_slow`. Presets are
non-overridable; use the explicit operations to edit their settings. See the
[instrument effect recipe guide](INSTRUMENT_EFFECT_RECIPES.md) and its
[MP11d project examples](../examples/authoring/instrument_effect_recipes/modulation/).
The three modulation recipes use Clean Guitar, Vintage Electric Piano, and
Floating Electric Piano chains. Their `audio_pad` nodes deliberately precede
the FDN so a tail can be rendered. In Voice Graph use, LFO phase is anchored
to each input buffer and may therefore restart at each note.

## MP12a Wah filters

Use `wah` for a manually authored heel-to-toe sweep, `auto_wah` for a
linked-peak envelope follower, or `lfo_wah` for periodic motion. All three
share a unity-at-center band-pass, exponential min/max frequency mapping,
`q` in `[0.5, 12]`, and 2 ms one-pole position smoothing. The maximum
frequency must remain below Nyquist. Manual Position 0 is heel and 1 is toe;
connect an absolute-frame `control_source` to the `position` Control input.
The current Early CLI supports frame-domain curves and sampled controls for
this connection; every value must be in `[0, 1]`. Auto Wah starts its linked
peak envelope at zero and maps `envelope_low_dbfs` to heel and
`envelope_high_dbfs` to toe, reversing this mapping for `down`. LFO phase is
anchored at the input buffer's first frame. These filters preserve channel
count, start, and extent, and do not add an automatic tail. As time-varying
filters they can produce peaks above the input; inspect headroom after
rendering. See the [Wah comparison Project](../examples/early_cli/wah_comparison_project.json).

## MP12b Drive Effects

Use `waveshaper` for a light, inexpensive nonlinear curve (`tanh`, `cubic`, or
`hard_clip`). It is not oversampled, so generated harmonics can alias. Use
`distortion` when the existing windowed-sinc oversampling and tone filter are
wanted; choose factor 1, 2, 4, or 8 based on signal and measurement rather than
assuming the largest factor is always better. Both preserve channel count and
extent, classify as Pure, and do not apply automatic gain compensation. Check
the signal level entering the effect and rendered peak/RMS; add an explicit
`gain` operation when needed. Distortion preflight and DSP share a 128 MiB
auxiliary-buffer ceiling, including both oversampled buffers and filter
kernels. The cap applies to the explicit operation and existing Distortion
Effect Presets, independently of Resource Profile PCM budgets. See
`functone operations info waveshaper --json`,
`functone operations info distortion --json`, and the
[drive comparison Project](../examples/early_cli/drive_effects_project.json).

## MP12c Guitar amp and cabinet

Keep the instrument model and downstream tone shaping separate. `guitar_amp`
is an algorithmic channel-preserving effect, not a particular amplifier. Its
clean kind is a linear path (and requires `oversample_factor: 1`); Tanh, Cubic,
and Hard Clip reuse the existing oversampled Distortion path. The amp uses a
75 Hz HPF, Bass Low Shelf at 120 Hz, Mid Peaking EQ at 750 Hz, Treble High
Shelf at 3 kHz, and a final master gain. Keep the Distortion Tone at its
maximum internally so a following cabinet filter does not receive redundant
high-frequency damping.

`guitar_cabinet` uses HPF, low resonance and mid Peaking EQs, and two cascaded
second-order low-pass stages. The stages use Q=1/sqrt(2), but their cascade is
not a fourth-order Butterworth filter. Both operations preserve Mono/Stereo
channels and frame extent. Use explicit upstream `audio_pad` for additional
filter tail. Measure incoming level, peak and RMS; amp EQ, Drive and Master can
produce Q4.28 saturation, and there is no automatic normalization, limiter,
noise, or power-sag model.

The nonlinear amp shares the existing Distortion auxiliary allocation plan and
128 MiB cap, including its two oversampled PCM buffers, kernel storage, and
transient amp Biquad output. A rough 48 kHz planning estimate is
`128 MiB / (4 bytes * channels * frames * (2 * oversample_factor + 1))`,
before small FIR-kernel metadata: at 8x this is about 41 seconds Mono or 21
seconds Stereo; at 4x about 78 or 39 seconds. These estimates describe this
auxiliary ceiling only. The Resource Profile also limits overall PCM work,
and the exact checked DSP plan may reject slightly earlier. Cabinet has no
oversampled buffers, but its transient Biquad scratch still must fit platform
dimensions and normal Resource Profile limits.

Use the [five-output guitar amp/cabinet Project](../examples/early_cli/guitar_amp_cabinet_project.json)
to compare dry, clean amp plus cabinet, crunch, crunch plus cabinet, and high
gain plus cabinet from one GM Program 28 v2 renderer. This is a comparison
fixture, not a quality guarantee. Formal presets and reusable amp recipes are
left for MP12d.

## 7. Resource profiles and safe recovery

`standard` is the default; `large` admits larger bounded workloads. Native
builds also provide the explicitly selected `native_authoring` profile and the
larger, finite `native_longform` profile. Neither is offered on WASI/WASM.
Query the latter's values with `functone limits --profile native_longform
--json`; use the same profile for validation and rendering. Current budgets
include:

| Resource | Standard | Large | Native Authoring | Native Longform | Unit |
|---|---:|---:|---:|---:|---|
| `expanded_notes` | 1,024 | 8,192 | 8,192 | 32,768 | notes |
| `output_frames` | 8,000,000 | 32,000,000 | 32,000,000 | 48,000,000 | frames |
| `renderer_output_frames_sum` | 16,000,000 | 128,000,000 | 128,000,000 | 256,000,000 | frames |
| `cumulative_voice_graph_node_frames` | 16,000,000 | 128,000,000 | 128,000,000 | 256,000,000 | node-frames |
| `intermediate_channel_frames` | 16,000,000 | 128,000,000 | 512,000,000 | 512,000,000 | channel-frames |
| `harmonic_stack_partial_frames` | 32,000,000 | 256,000,000 | 256,000,000 | 512,000,000 | partial-frames |
| `formant_frames` | 32,000,000 | 256,000,000 | 256,000,000 | 512,000,000 | formant-frames |
| `maximum_gate_polyphony` | 64 | 128 | 128 | 128 | simultaneous gates |

`validate --json` reports `resource_usage.resources[]`, including estimated
`used`, `limit`, `remaining`, `excess`, `usage_ratio`, and `unit` when known.
Common drivers include expanded notes/repeats, total Renderer output,
Voice-Graph Nodes multiplied by generated frames, intermediate channel frames,
simultaneous Gates, and Effect/Graph structure. More Renderer copies to get
different ending settings can cost more than adding a few Notes. A short
Project with a long Release or Effect chain can still have high planned work.

These units are Preflight work estimates, not bytes, allocated buffers, or
Peak RSS. Passing Preflight does not guarantee OS allocation or render success.
All profiles are finite. `native_longform` is calibrated against explicit
long Jazz fixtures; these settings are admission ceilings, not a RAM guarantee.
The `native_authoring` profile's calibrated
workload examples include a T03-derived render with about 195 seconds actual
output and a 320-second repetitive Jazz fixture. A separate T03 5-repeat case
still reaches the unchanged Voice Graph cumulative-work cap. Project structure,
effects, renderer count, Stems and the other independent limits determine what
fits; duration alone is not predictive. These observations are not a minimum
RAM recommendation. `--limit KEY=VALUE` accepts only known configurable keys
and has implementation ceilings; it is not a way to disable protection.
See [Native Profile calibration](AI6B4C_NATIVE_AUTHORING_PROFILE.md).
Inspect the Diagnostic and reduce or restructure the actual workload rather
than bypassing Resource checks.

Stem requests have separate bounds: at most 32 requested Stems, a fixed
64,000,000 selected-root channel-frame ceiling for multiple outputs, and a
256 MiB output-WAV byte budget (see `functone limits --json` and
[`AI4C2_COMPLETION.md`](AI4C2_COMPLETION.md)). One `stems render` request can
share preparation and Runtime Cache across taps. Stem WAV analysis retains
Manifest verification and the usual analysis limits. A long Full Render can
fit while a multi-Stem request exceeds its separate selected-root or analysis
budget. For those projects, split the requested Stems into multiple
`stems render` requests and use distinct output directories; each request is
still subject to the independent limits.

Render modes have different purposes, not interchangeable guarantees:

- **Preview** is for quick local feedback and can skip non-overlapping Notes;
  composition Effect history resets at the selected range start, so Preview
  is not guaranteed to match a Full slice.
- **Exact Range** matches the corresponding Full signal semantics. The engine
  still performs the Full DSP render, then converts only the selected
  Q4.28-frame interval to PCM WAV; this reduces encoded output work and memory,
  but not DSP render work.
- **Full Render** is needed for whole-program confirmation and whole-file
  measurements, subject to render Resource limits.
- **WAV Range Analysis** decodes only selected PCM frames for the Analysis
  buffer, but still reads, validates and hashes the whole file and retains the
  64 MiB WAV input cap. A selected-range LUFS report is not whole-program
  Integrated Loudness.

## 8. Generator-driven and Project-driven editing

Both workflows are valid; choose and document the source of truth.

**Generator-driven:** keep a deterministic Python (or other external)
generator as the authoritative composition source and regenerate the JSON.
Version the generator, seed, interpreter/dependencies and external inputs.
Do not hand-edit generated JSON unless the change is also made in the
generator or you explicitly freeze that JSON as the new source.

**Project-driven:** treat the JSON as authoritative and edit it directly or
with Functone's supported `project edit` actions. A later generator run can
overwrite those edits. Preserve the original, inspect shared Sequence
references, use `--dry-run` and `input_sha256` when applicable, write to a new
path, then validate and render.

The current CLI does not execute Python generators and provides no official
Python SDK/helper. It does provide read-only Project Inspection, References,
Timeline, bounded Semantic Edit, validation, rendering and analysis; these
are useful for examining or carefully editing an existing Project without
rewriting its entire JSON document. Record the exact Project hash, WAV hash,
Functone version/commit, sample rate, channels, PCM format, output selection,
range and analysis settings for each version. Keep WAVs and Project versions
paired. Use separate output directories; do not overwrite a baseline WAV or
Manifest.

## Per-note Sine, Basic Oscillator, HarmonicStack, GM 39, and vowel pitch curves

An authored Note may include `pitch_curve`, an ordered list of one to 256
points. Each point has a rational `at_gate_fraction` in `[0,1]` and a finite
positive `ratio`. The first fraction must be `0/1`; later fractions must be
strictly greater. Ratios multiply the Note's resolved frequency after Tuning
and Instance Transpose. Each point may set `interpolation` to `linear` or
`step`; omission means `linear`. The setting controls the interval from that
point to the next. The last ratio is held after its point, including through
any Voice Release.

```json
"pitch_curve": [
  { "at_gate_fraction": "0/1", "ratio": 1.0, "interpolation": "linear" },
  { "at_gate_fraction": "1/2", "ratio": 1.0594630943592953, "interpolation": "step" },
  { "at_gate_fraction": "1/1", "ratio": 1.0 }
]
```

Fractions map from the expanded Note Gate's frame count using the existing
ties-to-even frame rounding. If distinct fractions collapse to the same frame,
validation rejects the Note. Every keyed frequency must remain strictly
between zero and Nyquist. With an explicit Renderer Envelope, the curve
continues through Release at its final ratio. A pitch curve is supported when
the Voice graph contains a supported source whose `frequency_hz` follows Note
Field `frequency_hz`: Sine, basic Oscillator, HarmonicStack, or GM Program 39
(Synth Bass 1), or one of the five Formant Vowel Source Presets listed below.
Other GM programs, GM Percussion, and unsupported Source Presets are rejected
with a diagnostic; no fixed-frequency fallback is used.

The controlled Sine and the controlled basic Oscillator accumulate phase
continuously across the curve rather than restarting at each point. The
Oscillator path uses the existing integer phase increment conversion and
Triangle, Square, Sawtooth, or Pulse waveform calculation; Pulse retains its
existing Duty rule. Every keyed Oscillator frequency must also be representable
by the existing phase accumulator. Notes without `pitch_curve` continue
through their existing fixed-frequency path. HarmonicStack integrates one
continuous fundamental phase and derives every partial phase from that shared
trajectory, preserving integer frequency ratios, common initial phase,
rolloff and order-scaled decay. Its partial set is selected once using the
maximum effective fundamental frequency over the complete Voice extent.
Partials at or above Nyquist are omitted, including those exactly at Nyquist;
the selected set remains fixed through Release. Resource planning remains
conservative and counts the configured partial count for all Voice frames,
even when rendering omits some partials. Curves travel through Instance,
Repeat, Swing, and Transpose expansion, with each Note keeping its own curve.
The bounded point count and existing expanded-Note and render-work Resource
limits apply. A curve is not represented in Standard MIDI and uses the
existing strict export loss diagnostic and `--allow-lossy` opt-in.

See the runnable [`sine-pitch-curve` example](../examples/authoring/sine_pitch_curve.json),
available with `functone examples show sine-pitch-curve`, and the
[`oscillator-pitch-curves` example](../examples/authoring/oscillator_pitch_curves.json),
available with `functone examples show oscillator-pitch-curves`. The Sine
project shows a paired Attack/Release Envelope, polyphony, a tempo change,
Swing, Repeat, and Transpose. The Oscillator project exposes all four
waveforms as selectable Graph Outputs and uses independent curves on
overlapping Notes. The [`harmonic-stack-pitch-curve` example](../examples/authoring/harmonic_stack_pitch_curve.json)
demonstrates separate rising and falling fundamentals. `functone project timeline --all --json` includes authored
fractions and resolved frame offsets and frequencies.
The [`gm-synth-bass-pitch-curve` example](../examples/authoring/gm_synth_bass_pitch_curve.json)
shows Program 39 through Repeat, Swing, and Transpose; only Synth Bass 1 is
enabled for GM Instrument pitch curves at this stage. Its controlled generator
retains the preset's 16 partials, rolloff, decay, velocity scaling, internal
envelope, and Waveshaper. The effective frequency Control content participates
in the existing per-render GM Source Cache key; identical generated conditions
may share a source, while different curves cannot share it accidentally.

`formant_vowel_a`, `formant_vowel_i`, `formant_vowel_u`, `formant_vowel_e`,
and `formant_vowel_o` apply the curve to the Rosenberg glottal fundamental
frequency (F0). The preset's Formant center frequencies, bandwidths, and
gains remain fixed, so bending F0 does not move the vowel resonances. Phase
accumulates continuously through the curve and Release. These presets have
their Vibrato LFO disabled; a source with active Vibrato and an external Pitch
Curve is rejected because no LFO/curve combination rule is defined. The 13
MP9a IPA Source Presets are also supported; other Source Presets remain
unsupported for Pitch Curves. See the runnable
[`formant-vowel-pitch-curves` example](../examples/authoring/formant_vowel_pitch_curves.json),
which plays all five presets in sequence with different F0 gestures.

### Static IPA vowel source presets

MP9a adds 13 `ipa_vowel_*` Source Presets to the existing `source_preset`
Operation. Each is a static three-Formant `FormantSynth` definition with the
same voice-shape, bandwidth, and relative-gain design; only F1–F3 centers
vary. All 13 support the existing NoteField-frequency Pitch Curve path, so a
curve changes glottal F0 while the selected vowel resonances stay fixed.
Discover exact values rather than guessing:

```sh
functone presets list --kind source --json
functone presets info source:ipa_vowel_schwa --json
functone examples show ipa-vowel-catalog
```

The 12 English-category center sets are adult-male reference means reproduced
in a secondary table based on Assmann and Katz (2000) / Katz (2013); they are
not universal targets for every dialect. `/ə/` is a stated estimate. Shared
bandwidths and resonator gains are synthesis design estimates, not measured
speaker values. `/ɝ/` uses three static resonators and approximates a rhotic
vowel; it is not a complete rhotic vocal-tract model. The catalog is not
language coverage or speaker modeling; generated transitions are endpoint-
based synthesis approximations. There is no coarticulation, consonant
synthesis, or automatic phoneme-to-lyrics conversion. The legacy
`formant_vowel_a/i/u/e/o` identities and PCM behavior are unchanged.

Use `functone presets formant-curve` to generate an existing Note
`formant_curve` value from any two IPA Source Preset IDs. Fractions are exact
Rationals; by default the first vowel is held through `2/3` Gate and the
second begins at `1/1`. The output is a JSON array only and can be copied into
the Note. A `formant_curve` requires exactly one explicit `formant_synth` in
that Note's Voice Graph; it overrides that Source's Voice-local keyframes.
It can be combined with Pitch and Amplitude Curves because those control F0
and gain independently. The
[IPA transition example](../examples/authoring/ipa_diphthong_formant_curves.json)
plays five catalog-based approximations sequentially in one FormantSynth
Voice Graph. It does not model complete diphthong phonetics, a language,
dialect, or speaker. Choose musical amplitude and headroom for the full
phrase; the catalog's relative Formant gains are shared synthesis settings.
For a short arranged vocalise that combines static IPA vowels, these
transitions, Pitch and Amplitude Curves, piano accompaniment, and a padded
Stereo FDN Chamber, see the
[`ipa-vocalise-formant-arrangement` example](../examples/authoring/ipa_vocalise_formant_arrangement.json).

## Configurable FormantSynth

The Early CLI exposes `formant_synth` as a normal Graph Operation and as a
Sequence Voice source. It accepts `frequency_hz`, `amplitude`,
`open_quotient`, `skew`, decimal-string `frames`, `keyframes`,
`vibrato_rate_hz`, and `vibrato_depth`. `keyframes` is a typed literal array;
each keyframe has a decimal-string `at_frame` relative to Voice start and an
ordered `formants` array. Each Formant supplies `frequency_hz`,
`bandwidth_hz`, and `amplitude`. The first keyframe starts at frame zero,
positions increase, and all keyframes have the same nonzero Formant count.
The current structural bounds are 256 keyframes and 32 Formants per keyframe.

Between keyframes, Formant center frequency follows logarithmic interpolation;
bandwidth and resonator amplitude follow linear interpolation. The final
keyframe is held after its position. These are Voice-local frame positions,
not beats or Gate fractions. In a Sequence Voice Graph, frequency, amplitude,
and frames can bind to Note Fields or Voice Parameters. Keyframes, open
quotient, skew and Vibrato settings remain literal. Existing Gate-following
Attack/Release extends Source generation to the planned Voice extent.

A Note Pitch Curve can drive glottal F0 while the independently authored
Formant keyframes transition the resonators. An enabled Vibrato LFO and Note
Pitch Curve cannot be combined. Formant work is bounded by the
`formant_frames` Resource budget, calculated as rendered Voice frames times
the common Formant count, accumulated across requested work. Validate does not
render audio. Existing vowel Presets and DSP behavior are unchanged. MIDI
cannot carry this synthesis and reports it through the existing loss diagnostic.

See the runnable [`configurable-formant-synth` example](../examples/authoring/configurable_formant_synth.json),
available with `functone examples show configurable-formant-synth`. It shows
three authored Formants and two transitions in Voice-local frame keyframes.
For NoteField-bound F0 with an independent Note Pitch Curve and Gate/Release,
see [`formant_synth_pitch_curve_voice.json`](../examples/authoring/formant_synth_pitch_curve_voice.json)
(`functone examples show formant-synth-pitch-curve-voice`).

### Per-note Gate-relative Formant transitions

Add an optional `formant_curve` array to a Sequence Note to replace the
Voice-local keyframes for that Note. Each point contains an `at_gate_fraction`
rational and a `formants` array using the same fields as `formant_synth`
keyframes. Fractions start at `0/1`, increase strictly through at most `1/1`,
and use ties-to-even frame conversion against that expanded Note's Gate.
Distinct fractions that round to one frame are rejected. Every point on one
Note must have the same nonzero Formant count; different Notes may use
different counts. Formant frequencies use the existing logarithmic
interpolation; bandwidth and amplitude use linear interpolation. The final
snapshot is held through the Note Release. Pitch Curve may be used at the same
time because it controls glottal F0 independently of the Formants.

The Voice Graph must contain exactly one `formant_synth` source when any Note
uses `formant_curve`; otherwise the override target would be missing or
ambiguous. Notes without the field continue to use the Voice-local
`keyframes`. The effective Formant count and Voice extent contribute to
`formant_frames`; changing a Note to more Formants can increase preflight
work. MIDI cannot represent this curve and reports the existing strict loss
diagnostic. Try the runnable
[`formant-synth-note-formant-curves` example](../examples/authoring/formant_synth_note_formant_curves.json),
which uses one Voice Graph for several vowel-like Notes, includes a separate
Pitch Curve, and leaves one Note on the Voice-local default.

### Per-note Gate-relative amplitude shaping

An optional `amplitude_curve` shapes the rendered Voice after its paired
Attack/Release Envelope and before Note Pan and Sequence mixing. It is a
linear multiplier on Voice audio: it does not change the Note's authored
`amplitude`, GM velocity, Gate, Release, or Source Cache key. A curve is
allowed with or without a Voice Envelope, and it can coexist with Pitch and
Formant Curves. Its frame coordinates are local to the Voice; Gate fractions
are mapped with ties-to-even, and the last gain remains in effect during
Release.

Each Note may have 1–256 points. Fractions follow the rational Pitch Curve
rules: first `0/1`, strictly increasing, and at most `1/1`; point positions
that map to the same frame are rejected. Gains must be finite and
nonnegative. They use the existing `ControlGain` linear-multiplier contract:
values above 1 are allowed and there is no project-level finite maximum. A
sample product that becomes non-finite is rejected by ControlGain. Interpoint
gain defaults to linear. A point may set `interpolation` to `linear` or
`step`; its setting applies until the next point. Gain `0` silences that Voice
at the evaluated frames; unity
Curve output is PCM-identical to the curve-free Voice.

For example:

```json
"amplitude_curve": [
  { "at_gate_fraction": "0/1", "gain": 0.3 },
  { "at_gate_fraction": "1/2", "gain": 1.0 },
  { "at_gate_fraction": "1/1", "gain": 0.2 }
]
```

Amplitude Curve processing creates one additional Voice-sized Audio output
for each expanded Note that carries a curve. Its channel-frames are charged
to the existing `intermediate_channel_frames` budget. Notes without a curve
do not construct the control or allocate this extra output. MIDI Export
reports the curve as information loss and uses the existing `--allow-lossy`
opt-in. Try [`per_note_amplitude_curve.json`](../examples/authoring/per_note_amplitude_curve.json)
with `functone examples show per-note-amplitude-curve`.

## GM model measurements and instrument recipes

The [GM Instrument Guide](GM_INSTRUMENT_GUIDE.md) describes the common
48 kHz baseline measurements for all 128 built-in GM Programs and the
explicit version 2 models currently available for Programs 25–29 and 33–35.
Version 1 remains the default and its established output is retained. The
source-level measurements are bounded observations, not an instrument rating
or cross-instrument loudness target. Select the model for its synthesis
character, then treat post-render EQ, Compression, panning, and Reverb as
independent arrangement decisions.

The seven [Instrument Effect Recipes](INSTRUMENT_EFFECT_RECIPES.md) are
editable examples made from existing Operations. Their Compressor thresholds
depend on the actual input level; inspect the matching Node Tap, adjust the
threshold and makeup, and retain headroom. The MP10d Vocal FormantSynth
fixture measured a −11.20 dB RMS change across its Compressor at its recorded
settings. This is a fixture-specific observation, not automatically a fault;
use a gentler ratio/threshold and reassess makeup if the intended dynamics
need a smaller change. Recipe timing is frame-based: recompute Compressor
Attack/Release frames and explicit `audio_pad` frames when changing Sample
Rate.

[`small_ensemble_jazz_recipe_integration.json`](../examples/authoring/small_ensemble_jazz_recipe_integration.json)
shows Program 27 v2 Jazz Guitar, Program 5 Electric Piano, Program 34 v2
Electric Bass, and GM percussion in a short original arrangement. Four
Sequence Renderers feed separate effect chains, a Stereo mix, and a shared
room after explicit padding. The sibling Stem request and completion record
show Node Output, Stem, Exact Range, and Persistent Cache checks. Its Preflight
requires `large` because it exceeds the `standard`
`intermediate_channel_frames` limit; choose by the reported resource fields,
not by duration alone.

When only a downstream EQ or Compressor parameter changes, an enabled
Persistent Sequence Renderer Cache can reuse unchanged eligible renderers.
Changing `gm_instrument.model_version` changes that renderer's dependency and
must not reuse the other version's audio. Cache remains opt-in; Validation and
Preflight still run on hits. See [AI8d](AI8D_COMPLETION.md) for the cache
contract and restrictions.

## Guitar processing (MP12d)

Use the new fixed Effect Presets for a quick starting point, then switch to
the equivalent explicit Operation when settings need editing. The nine new
entries cover Funk/Reverse/LFO Wah, soft saturation, three amp settings, and
warm/bright cabinet filters. `presets info effect:ID --json` shows the exact
values. `effect_preset` itself accepts only `preset_id`; it has no override
parameters. Manual Wah uses explicit `wah` with an absolute-frame Control
Curve.

Measure the GM model's rendered level before choosing Drive, Compressor
Threshold, or Makeup Gain. Amp Drive sets the pre-shaper level; Master Gain is
post-EQ. Apply nonlinear processing after the complete Mono Sequence Renderer
so notes/strings share the same amp input, then add Stereo Chorus or reverb
when the arrangement needs width. Cabinet is a static algorithmic filter
approximation, not an impulse response. Keep Wah before compression when its
envelope should follow pick dynamics; compression before Wah smooths the
detector input. Avoid unnecessary stacked distortion and nonlinear Amp.

The existing 128 MiB auxiliary-buffer plan bounds oversampled Amp by sample
rate-independent frame count, channel count, factor, and kernel overhead. At
48 kHz the approximate maxima are 78 s Mono / 39 s Stereo at 4x and 41 s Mono
/ 21 s Stereo at 8x; Preflight is authoritative. See the six
[MP12d guitar recipes](INSTRUMENT_EFFECT_RECIPES.md#mp12-guitar-effect-presets-and-recipes).

## Further references

- [Quickstart](AI_QUICKSTART.md): installation, first Project, first render.
- [AI workflow](AI_WORKFLOW.md): safe iterative changes and comparisons.
- [Early CLI contract](EARLY_CLI.md): exact current supported subset.
- [Project Format](PROJECT_FORMAT.md): model semantics; some sections are
  design-only and not accepted by the Early CLI.
- [Resource budgets](E4B.md): profiles, ceilings and measured examples.
- [AI6a findings](AI6A_COMPLETION.md): bounded trial summary and limitations.
