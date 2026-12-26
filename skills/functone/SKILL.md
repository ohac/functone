---
name: functone
description: Compose, edit, validate, analyze, and render music with Functone, an offline reproducible audio rendering engine. Use for original music composition, deterministic score-based rendering, MIDI import/export, and editing Functone JSON projects.
---

# Functone

Functone treats audio rendering as a reproducible build. Author or edit a JSON
project, validate it, render audio, measure the result, and iterate. The agent
is responsible for musical composition; the engine performs synthesis,
mixing, effects, and analysis.

Functone supports function-based synthesis, GM instruments and percussion,
typed source and effect presets, and supported PCM WAV assets. An audio-
generation model is not required.

## Setup and discovery

Prefer an available compatible Functone binary. Check its capabilities before
authoring. Use an official release binary when it supports the required
features. Otherwise build a suitable repository revision using Cargo or Nix.

```sh
functone capabilities --json
functone examples list --json
functone examples show minimal
functone operations list --json
functone presets list --json
functone schema project
```

Use operation descriptions, preset information, embedded examples, and the
repository documentation instead of guessing JSON fields. Record the
Functone version or repository revision used for a project.

## Workflow

1. Understand the intended composition, arrangement, duration, instrumentation,
   and delivery requirements.
2. Start from a compatible embedded example or initialization template.
3. Write original musical material into sequences and voice graphs, then
   arrange and mix in the main graph.
4. Validate using the intended Resource Profile.
5. Render the project and inspect audio statistics.
6. Analyze and revise the composition and mix as needed.

```sh
functone validate functone.json --profile standard --json
functone render functone.json --profile standard --stats --json -o functone.wav
functone analyze functone.wav --window 1s --json
```

For immediate local playback, `functone play` renders through the same Project
Render path into a unique persistent playback-cache WAV, then launches the
selected player directly (without a shell). Linux uses
`$XDG_CACHE_HOME/functone/play/`, falling back to `~/.cache/functone/play/`;
`--play-cache-dir DIR` selects another location. WAVs remain after the player
exits, and each run gets a new file because a complete safe Render Identity is
not currently available for reuse. `functone play --cache-info` reports
recognized entries and bytes; `functone play --cache-clear` deletes only
recognized entries and may interrupt a player that still has a file open. No
automatic eviction runs. The default player is `pw-play` on Linux and `afplay`
on macOS; `--player` overrides `FUNCTONE_PLAYER`, which overrides the OS
default. The bare range form means seconds:

```sh
functone play song.json --range 10:20 --profile large
functone play song.json --player pw-play --cache-dir .functone-cache
```

Use `--plugin-bundle ID=PATH` to explicitly select a referenced WASM Source
Bundle for that command. Otherwise the matching locally installed Bundle is
resolved and verified. `play` rejects `--json` and explicit output paths because it
owns its cached WAV path. Nix packages expose the same executable under the
short alias `ft`; Cargo Workspace builds produce `functone`, and a shell alias
can provide `ft` outside Nix.

Inspect validation diagnostics before changing musical content. For resource
limit failures, inspect `functone limits --json` and the complete Preflight
report. Choose a supported profile based on the measured Resource fields and
project structure, not song duration alone:

- `standard` is the default for ordinary small projects.
- `large` allows larger bounded projects.
- Native-only `native_authoring` adds finite budget for
  `intermediate_channel_frames` beyond `large`.
- Native-only `native_longform` allows selected longer and multi-part Native
  projects under larger finite limits.

Use the same profile for validation and rendering. A profile is not a RAM
guarantee and does not make every project of a given length fit.

## Persistent Sequence Renderer cache

The Native persistent cache is opt-in. It reuses eligible unchanged Sequence
Renderer outputs; cache hits never skip Project validation or Resource
Preflight. The same renderer entries can be reused by Full, Node Output, and
Stem renders. Exact Range may reuse them while still rendering the full DSP
history. Preview Range, Sample Renderers, and some Asset-dependent paths are
not cached. Cache reuse can safely skip when required runtime identity is
unavailable.

```sh
functone validate song.json --profile native_longform --json
functone render song.json --profile native_longform \
  --cache-dir .functone-cache --stats --json
functone cache info --cache-dir .functone-cache --json
functone cache prune --cache-dir .functone-cache
functone cache clear --cache-dir .functone-cache
```

Persistence is disabled unless `--cache-dir` is specified. Its directory
capacity defaults to 1 GiB; `--cache-max-bytes` selects another finite size
within the CLI's 64 GiB ceiling. Cache contents are disposable, rebuildable
data, not project deliverables. Clearing the cache does not remove unrelated
files in its directory. A hit may still require reading renderer audio from
disk; cache reuse is not a general memory-saving guarantee. The finite
`selected_root_channel_frames`, Stem WAV-byte, and Analysis bounds remain
independent of the Full Render profile. If one large multi-Stem request
exceeds a separate bound, split it into multiple requests with distinct
output directories. AI8c measured one 640-second, six-Renderer, 8,320-Note,
48 kHz stereo Jazz fixture on its recorded NixOS host: 5.874 seconds uncached,
4.516 seconds warm, and about 1.16 GiB Peak RSS. This is a fixture-specific
observation, not a duration or RAM guarantee.

## Authoring

- Use timing, pitch, tuning, gate, and tempo representations supported by the
  current schema.
- Use rational beat positions and tempo maps where appropriate.
- Consult matching examples before using per-note Pitch, Amplitude, Formant,
  Pan, Attack, or Release controls.
- Pay attention to Voice parameter bindings and supported Pitch Curve source
  operations.
- Use supported GM instruments, percussion, synthesis operations, and source
  and effect presets.
- GM Instrument version 1 is the legacy default. Explicit `model_version: 2`
  is currently supported for Programs 25–29 and 33–35. Compare them with the
  published guitar/bass example; inspect the GM Instrument Guide for
  implementation and measurement context. The models are not loudness
  matched, and measurements are not listening quality ratings.
- PCM sample assets are supported under the documented asset constraints.
- Use instrument placement, `pan_mono`, `stereo_balance`, and `mix_matrix` as
  appropriate.
- For stereo reverb, use `stereo_fdn_reverb` or a Stereo FDN effect preset.
  These accept Mono or Stereo and always output Stereo. Check channel
  requirements before mixing. Preset internals are fixed; use the operation
  for explicit settings. The `plate_style` preset is not a physical metal
  plate simulation.
- Add `audio_pad` before time-dependent effects when an extended tail is
  required. Effects preserve their input frame extent.
- Measure peak levels and headroom. Adjust gains for the arrangement; use a
  limiter only when it serves the intended dynamics. A limiter is not a
  substitute for balanced mixing.

There is no universal target for stereo correlation. Interpret measurements
in the context of the arrangement and mono compatibility.

GM preset names do not imply standardized timbre or matched loudness. For
source-level measurements, synthesis notes, and context-sensitive instrument
selection ideas, consult the revisioned
[GM Instrument Guide](../../docs/GM_INSTRUMENT_GUIDE.md). Treat its automatic
metrics as observations rather than quality ratings, and listen in the full
arrangement where possible.

For editable starting points for guitar, bass, electric piano, and a
FormantSynth vowel chain, consult the
[Instrument Effect Recipes](../../docs/INSTRUMENT_EFFECT_RECIPES.md). Keep
instrument source selection separate from downstream processing. Compressor
threshold depends on the level at its input; inspect that signal and adjust
threshold and makeup for the arrangement. EQ, gain, stereo conversion, and
reverb depend on musical role and available headroom. Recipes are editable
initial settings, not guarantees of a finished sound. Use `audio_pad` before
time-dependent effects when a longer tail is intended; effects do not extend
their own output automatically.

The [GM Instrument Guide](../../docs/GM_INSTRUMENT_GUIDE.md) records common
baseline measurements for all 128 GM Programs and describes the eight
explicit version 2 models currently available for Programs 25–29 and 33–35.
Version 1 remains the default. Treat source-model selection and downstream
Effect Recipe selection independently. Metrics are context for a choice, not
a timbre ranking or universal gain target.

The MP10d Vocal recipe measured a −11.20 dB RMS change across its Compressor
for one FormantSynth fixture. This measurement is not by itself a defect. If
less reduction is desired, inspect the Compressor input and try a gentler
ratio or higher threshold, then reassess makeup gain and headroom. Recipe
Compressor Attack/Release and `audio_pad` are frame counts; recalculate them
for a different sample rate.

See
[`small_ensemble_jazz_recipe_integration.json`](../../examples/authoring/small_ensemble_jazz_recipe_integration.json)
for an original short arrangement using Jazz Guitar v2, Electric Piano, Bass
v2, drums, separate downstream chains, and a shared padded Stereo FDN room.
The matching Stem request supports part and mix-stage inspection. Its
Preflight requires `large` because it exceeds `standard` at
`intermediate_channel_frames`; choose a profile from resource diagnostics,
not duration alone.

An enabled Persistent Sequence Renderer Cache can reuse eligible unchanged
renderers when downstream EQ or Compressor settings change. A GM
`model_version` edit changes Renderer identity. The cache is opt-in and never
replaces Validation or Resource Preflight; see
[`AI8d`](../../docs/AI8D_COMPLETION.md) for its contract and limitations.

### Formant vowels and diphthong-like transitions

Use the five existing `formant_vowel_*` Source Presets when a Japanese vowel
target is intended. MP9 adds 13 IPA-referenced `ipa_vowel_*` presets for a
compact English-category and cross-language vowel palette. These are static
three-Formant synthesis settings, not universal pronunciations. Inspect the
IPA symbol and catalog values with `presets info`; do not infer them from the
ID:

```sh
functone presets info source:ipa_vowel_small_i --json
functone presets formant-curve \
  --from source:ipa_vowel_script_a \
  --to source:ipa_vowel_small_i \
  --transition-start 2/3 \
  --transition-end 1/1 \
  --json
```

The generator emits an existing Note `formant_curve` array. Copy it into the
intended Note; it does not edit a Project. A Note Formant Curve requires a
Voice Graph with exactly one explicit `formant_synth` Source. Static
`source_preset` use is simpler when no within-Note transition is needed. A
Formant Curve can coexist with Note Pitch and Amplitude Curves, which
independently change glottal F0 and gain. Vowel choice and Pitch can change
output level, so measure the complete arrangement and adjust its gain and
headroom where needed.

The catalog and transitions do not provide consonants, coarticulation,
phoneme-to-lyrics conversion, or a natural-language singing model. See the
[AI Authoring Guide](../../docs/AI_AUTHORING_GUIDE.md) and the
[`ipa-vocalise-formant-arrangement` example](../../examples/authoring/ipa_vocalise_formant_arrangement.json)
for a musical arrangement using static vowels, transitions, Pitch/Amplitude
Curves, accompaniment, and an explicitly padded Stereo FDN tail.

## MIDI interchange

```sh
functone project import-midi song.mid --gm --sustain --pitch-bend --expression --profile large -o functone.json
functone project export-midi functone.json -o song.mid
```

Use MIDI import options appropriate to the source material. Inspect the
imported arrangement and adjust instrumentation, dynamics, stereo placement,
and effects where necessary.

MIDI export is strict by default. Consult its help and documented loss
diagnostics rather than silently allowing lossy conversion.

## Inspection and iterative editing

Use `project inspect`, `project references`, and `project timeline` to
understand existing projects.

Use semantic editing when its supported edit operations match the task. Prefer
a dry run and a separate output file to preserve the original project.

Use Node Output and Stem rendering or analysis to investigate individual
signals. Node taps are not necessarily solo renders or additive mix
contributions.

Use Exact Range rendering when previous effect history matters. Preview Range
may reset composition-effect history at the range boundary.

Exact Range renders the full DSP history and encodes only the requested PCM
interval. Its output can be short while the full project still needs to be
rendered, so it does not guarantee less DSP work or lower peak memory. Preview
can skip non-overlapping Notes but may reset composition-effect history at
the requested start.

## Modulation effects and recipes

The effect preset catalog includes `modulated_delay_chorus`,
`modulated_delay_vibrato`, `modulated_delay_flanger`,
`stereo_chorus_subtle`, `stereo_chorus_deep`, `tremolo_classic`, and
`auto_pan_slow`. These presets have fixed values; inspect them with
`functone presets info effect:<id> --json`. Use explicit `modulated_delay`,
`stereo_chorus`, `tremolo`, or `auto_pan` Operations when values should be
edited.

Modulated Delay varies delay time and may create pitch movement. Stereo Chorus
processes left and right independently, accepts Mono or Stereo, and always
outputs Stereo. Tremolo applies a non-boosting gain movement in `[1-depth, 1]`;
use a downstream Gain only when measured level requires it. Auto Pan outputs
Stereo: Mono uses equal-power panning, while Stereo uses attenuation-only
balance. Its positive direction moves Mono right / attenuates the left side,
opposite to the sign convention of `stereo_balance`. In a Voice Graph the LFO
phase starts at the input buffer and can restart for every note. None of these
effects automatically extends the render tail; put `audio_pad` before an
effect when more input duration is needed for its tail.

See [Instrument Effect Recipes](../../docs/INSTRUMENT_EFFECT_RECIPES.md) for
the MP11d `clean_chorus_guitar`, `vintage_electric_piano`, and
`floating_electric_piano` starting projects. They separate the GM source from
editable EQ/compression/modulation/reverb processing, and include dry and
processed outputs from the same Sequence Renderer. They are starting points,
not loudness or sound-quality guarantees. Measure compressor input, headroom,
stereo behavior, and mono fold-down in the arrangement before adjusting EQ,
threshold, makeup gain, width, or wet amount.

The `guitar_amp` and `guitar_cabinet` Operations are explicit post-render
building blocks for guitar tone shaping. Clean amp mode is linear and requires
oversample factor 1; Tanh, Cubic, and Hard Clip use the existing Distortion
path. Cabinet is a static Biquad approximation, not an IR or a specific
hardware model. Both preserve Mono/Stereo input channels and do not extend the
tail. Inspect input level and output headroom; amp EQ and Master Gain can reach
Q4.28 saturation. The nonlinear amp shares the existing 128 MiB Distortion
auxiliary allocation ceiling. See the
[MP12c comparison Project](../../examples/early_cli/guitar_amp_cabinet_project.json),
[operation details](../../docs/OPERATION_CATALOG.md#guitar-amp-and-cabinet),
and [repeatable frequency measurements](../../benchmarks/mp12c/measure_response.py).

MP12d adds fixed guitar-oriented Effect Presets for Auto/LFO Wah, soft
saturation, Clean/Crunch/High Gain Amp, and warm/bright Cabinet. Inspect
`functone presets info effect:ID --json`; `effect_preset` settings are fixed,
so replace it with the matching explicit `auto_wah`, `lfo_wah`, `waveshaper`,
`guitar_amp`, or `guitar_cabinet` Operation to tune values. Manual Wah remains
an explicit `wah` Operation because it needs a Control input. The editable
[guitar recipe Projects](../../docs/INSTRUMENT_EFFECT_RECIPES.md#mp12-guitar-effect-presets-and-recipes)
show suggested order and Dry/Processed branches. Measure source level first:
Auto Wah placed after a strong compressor receives a less dynamic envelope,
and Drive is distinct from post-EQ Master Gain. Usually process the combined
Mono renderer before widening with Chorus/Reverb. The nonlinear Amp uses the
existing 128 MiB auxiliary plan; 48 kHz estimates are about 78 s Mono / 39 s
Stereo at 4x and 41 s / 21 s at 8x, with Preflight deciding actual acceptance.

## External WASM plugins

Install local Bundles with `functone plugin install PATH`, then inspect the
store with `plugin list`, `info`, `verify`, and `path`; remove one version with
`plugin remove ID --version VERSION`. The default location is the platform
user data directory; `FUNCTONE_PLUGIN_DIR` overrides it. `functone-tiny` keeps
these management commands but does not execute Plugins. The Native CLI can run
a WASM Source in a Sequence Voice Graph when built with `plugin-wasmtime`.
Project JSON records Plugin ID, package Version, and module SHA-256, never a
filesystem path or command. An explicit `--plugin-bundle ID=PATH` has priority
for development; otherwise a matching installed Bundle is resolved and checked
each time. An explicit mismatch is an error and never falls back. Validation
checks the Bundle, static Parameter values, and resource plan without running
Plugin DSP. Plugin Sources are per-Note, mono, Impure, and excluded from the
Persistent Sequence Renderer Cache. Static Manifest-defined `f64`, `i64`,
`bool`, and `string` Parameters can be supplied as literal bindings in the
`plugin_source` node. Parameter automation, Pitch/Formant Curves, Effect
Plugins, and external assets are unsupported. The Host sends the same resolved
static values at Create and every Process call. Seed and Parameters are Node
configuration, so a matching Bundle can be reused with another Seed or static
Parameter set. Inspect schema and capabilities with `plugin inspect --json`.
Review
[`docs/PLUGIN_ABI_V1.md`](../../docs/PLUGIN_ABI_V1.md) and bundle contents
before execution; Manifest declarations do not establish trust. The Nix
`functone` and `default` packages enable this feature on verified NixOS
x86_64-linux;
`functone-full` is an alias and `functone-tiny` disables it:

```sh
nix build .#functone
nix shell .#functone -c functone plugin inspect plugins/test-sine/bundle --json
nix build .#functone-tiny
nix shell .#functone-tiny -c ft plugin inspect plugins/test-sine/bundle --json
```

Both Nix variants provide `ft` as a symlink to the same package's `functone`
binary. Cargo's default features remain Plugin-disabled; opt in with
`--features plugin-wasmtime`. These package configurations have been tested on
NixOS x86_64-linux only.

Other flake package systems are not verified for the Wasmtime-enabled build.
The [Plugin Authoring Guide](../../docs/PLUGIN_AUTHORING_GUIDE.md) describes
the portable Rust SDK and independent `parameter-sine` example. Rebuild it
explicitly with `nix develop -c sh plugins/parameter-sine/build.sh`; normal
Workspace Tests do not build it. The SDK does not provide a Guest allocator or
hide the ABI export boundary. Other languages may implement the ABI directly.

For declarative Nix Store Bundles, set `FUNCTONE_PLUGIN_REGISTRY` to a Registry
generated with the flake's `lib.mkPluginRegistry` helper. See
[`nix/plugin-registry-example.nix`](../../nix/plugin-registry-example.nix) and
the PM5 section of [`EARLY_CLI.md`](../../docs/EARLY_CLI.md). This path is
read-only and hash-checked; it does not download or install Plugins. Keep the
Registry derivation reachable from a Home Manager generation or another GC
root. Matching local/declarative identities require equal Manifest and Module
hashes; a mismatch is rejected. `plugin remove` cannot remove a Registry
entry.

## Composition and measurement

Create original musical material or use source material authorized for the
intended use. Use motifs, phrasing, arrangement, harmonic development,
contrast, and intentional endings. Choose timbres and synthesis methods for
the musical goal rather than imposing one preferred genre.

When using randomized composition scripts, record the seed and preserve the
script.

Use audio analysis to verify duration, headroom, clipping, stereo balance,
silence, and other relevant measurements. RMS, loudness, sample peak, and
true peak are distinct measurements.

## Reproducibility and deliverables

Preserve the project JSON, relevant source assets, generation scripts, and a
README describing the title, musical structure, Functone revision, Resource
Profile, and render command. Record output hashes when exact artifact
verification is required.

Distinguish Exact, Pure, and Impure operations. Do not promise universal
bit-identical output across unrelated execution environments for Pure
floating-point operations. Verify the intended reproducibility contract with
the same relevant project, assets, binary, settings, and execution
environment.

Manage generated audio and large assets according to the repository or user's
storage policy. Render WAV files using Functone; create compressed
distribution copies separately when requested.

## Documentation

For more detail, consult the Functone repository documentation, particularly
`README.md`, `docs/EARLY_CLI.md`, `docs/AI_AUTHORING_GUIDE.md`,
`docs/OPERATION_CATALOG.md`, and current CLI discovery commands.
