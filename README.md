# functone

**Beyond real time.**

An offline audio rendering engine written in Rust.

Current Engine support is Project v3 and Plugin ABI v2 / Manifest v3. The
older E-series, AI authoring, MIDI Project conversion, operation catalog, and
GM Project walkthroughs later in this README describe preserved historical
behavior; their old commands are not available in the current CLI. Use a
pinned legacy Revision to reproduce them.

Functone currently provides an offline native CLI and portable Rust libraries.
WebUI, API, MCP, and browser rendering are not part of the current CLI release.

The engine treats audio rendering as a reproducible build: compose modules,
render outputs, and preserve source state in Git. It has no realtime device
I/O; recording is a separate tool.

See [architecture](docs/ARCHITECTURE.md), [decisions](docs/DECISIONS.md), [reproducibility](docs/REPRODUCIBILITY.md), [open questions](docs/OPEN_QUESTIONS.md), and [roadmap](docs/ROADMAP.md).

Project v3 is the sole Engine Project format. Project v1 and v2 are rejected,
with no fallback or implicit conversion. High-level music authoring and legacy
MIDI/Sequence editing are SDK responsibilities. Mono and Stereo graphs support
Full/Exact Range/Node/Stem rendering. Manifest-driven Stereo roots mix per
channel with deterministic wide accumulation, and Stem operations preserve
each target's declared layout. Sources may fan out, while Plugin inputs remain
single-source; `outputs[].nodes` selects and mixes final render roots. Channel
shape and Host buffer cost are checked before Guest creation. See the
[Project v3 wire contract](docs/PROJECT_FORMAT_V3.md),
[Project v3 static data guide](docs/PD2A_INLINE_DATA_BINDING.md),
[CY7c.5b completion record](docs/CY7C5B_COMPLETION.md), and
[CY7c.6c completion record](docs/CY7C6C_COMPLETION.md). The synthetic
resonator smoke test builds its Guest into a temporary directory and uses an
isolated Plugin Store; it also runs the tracked mono Audio Probe Effect:

```sh
nix develop -c sh scripts/test-cy7c2b-smoke.sh
```

Project v3 supports [Pedal steps and linear ramps](docs/CY7C4A_COMPLETION.md)
for Instruments declaring `pedal`. Run the production Host probe with
`nix develop -c python3 scripts/test-cy7c4a.py`.

Project v3 binds Manifest v3 static data from inline UTF-8/Base64, explicitly
authorized local files, or SHA-256-pinned files declared inside an authenticated
Plugin Bundle. Local files require `--plugin-data-root DIR`; file bytes are
bounded, resolved once before Guest Create, and reused by Full, Node, Stem, and
Exact Range renders. See the [PD2a guide](docs/PD2A_INLINE_DATA_BINDING.md) and
[PD2b file binding guide](docs/PD2B_FILE_DATA_BINDING.md).

The forward Plugin contract is ABI v2 with Manifest v3, and frame-based
Project v3 is the standard Engine Project foundation. The Engine executes ABI
v2 Plugins with Manifest v3 only. Manifest v1/v2 Bundles are rejected by
current discovery and runtime commands; Project v1/v2 are rejected explicitly,
as are retired `plugin_source` Projects. The
[Manifest v3 migration guide](PLUGIN_MANIFEST_V3.md).
Read the [forward contract](docs/AA2_FORWARD_ARCHITECTURE_CONTRACT.md),
[AA2a results](docs/AA2A_COMPLETION.md), or run
`nix develop -c bash scripts/test-aa2a-sine.sh` for the Production Host
integration checks. Build the Bundle alone with
`nix develop -c sh plugins/sine-instrument-v2/build.sh`.

AA2b adds `plugins/parameter-sine-v2`, a separate ABI v2 / Manifest v3
Instrument whose static `partial_count`, `brightness`, `include_second`, and
`style` values are validated by the Host and decoded once by the Guest at
Create. Its Project v3 example and reproducible schema, render, and acoustic
checks are in
[`docs/AA2B_COMPLETION.md`](docs/AA2B_COMPLETION.md):
`nix develop -c bash scripts/test-aa2b-parameter-sine.sh`.

AA2 packaging registers both forward Sine Bundles in the Nix Plugin Registry.
The Registry no longer advertises ABI v1-only bundles. Standard Nix builds enable the
Native Wasmtime Host; Tiny builds retain management and validation without
Plugin DSP execution. The current Linux musl CI artifact is built without the
`plugin-wasmtime` feature and therefore is not a Plugin-execution artifact.
See [`docs/AA2C_COMPLETION.md`](docs/AA2C_COMPLETION.md) for the audited
support matrix, AA3 removal gates, and the Registry integration command.

For AI-assisted composition, start with the [AI Quickstart](docs/AI_QUICKSTART.md), then use the [AI Authoring Guide](docs/AI_AUTHORING_GUIDE.md) and [AI workflow](docs/AI_WORKFLOW.md).
The generic [Functone Agent Skill](skills/functone/SKILL.md) packages these discovery, authoring, validation, and delivery practices for compatible agent tooling.
The [`ipa-vocalise-formant-arrangement` example](examples/authoring/ipa_vocalise_formant_arrangement.json) combines static IPA vowels, generated formant transitions, accompaniment, and a padded Stereo FDN tail.
M4.4's normative filter and dynamics equations are in [DSP_M4_4.md](docs/DSP_M4_4.md).
M4.5's analysis definitions and resource limits are in [DSP_M4_5.md](docs/DSP_M4_5.md).
AI4b.3 Loudness and True Peak scope and measurements are recorded in
[AI4B3_COMPLETION.md](docs/AI4B3_COMPLETION.md).
AI4c.1's bounded DAG Node Output Render contract and verification are recorded
in [AI4C1_COMPLETION.md](docs/AI4C1_COMPLETION.md).
AI4c.2's bounded multi-output Node Tap contract and verification are recorded
in [AI4C2_COMPLETION.md](docs/AI4C2_COMPLETION.md).
AI4c.3's Manifest-verified Stem Analysis and internal Q4.28 measurement
contract are recorded in [AI4C3_COMPLETION.md](docs/AI4C3_COMPLETION.md).
AI4d's integrated analysis-driven editing workflows and their limitations are
recorded in [AI4D_COMPLETION.md](docs/AI4D_COMPLETION.md).
AI5a's Release performance baseline, Runtime Cache survey and repeatable
measurement harness are recorded in [AI5A_COMPLETION.md](docs/AI5A_COMPLETION.md).
AI5b.1's opt-in internal phase profiler and reuse survey are recorded in
[AI5B1_COMPLETION.md](docs/AI5B1_COMPLETION.md), with raw results and
reproduction instructions under [benchmarks/ai5b1](benchmarks/ai5b1/README.md).
AI5b.2's uncached input-hash elimination and before/after benchmark are
recorded in [AI5B2_COMPLETION.md](docs/AI5B2_COMPLETION.md), with raw results
under [benchmarks/ai5b2](benchmarks/ai5b2/README.md).

License: MIT. Copyright (c) 2026 OHASHI Hideya.

## Use Functone

The native CLI can run from the pinned Nix flake without first setting up an
Engine development shell:

```sh
nix run github:ohac/functone -- --version
nix run github:ohac/functone -- capabilities --json
```

The first Linux x86_64 musl CLI release is available as
[Functone 0.1.0 on GitHub Releases](https://github.com/ohac/functone/releases/tag/v0.1.0).
Download the archive and matching SHA-256 sidecar, then follow the
[binary installation and first-render guide](docs/LINUX_BINARY_INSTALL.md).
The binary archive has been tested on Ubuntu 22.04 x86_64 and NixOS 27.05
x86_64; other distributions, kernels, and CPUs are not covered by those tests.

These Nix commands build the current repository source. Flake evaluation may
fetch the pinned Nix inputs on the first run. To build the package and keep
the executable locally:

```sh
nix build github:ohac/functone#functone
./result/bin/functone --version
```

On Linux with Cargo, install directly from the repository source:

```sh
cargo install --git https://github.com/ohac/functone functone-cli --locked
functone --version
```

The crate name is a positional argument to `cargo install`. For a
commit-pinned installation command, see the verified public-source procedure
in [AI6C1_COMPLETION.md](docs/AI6C1_COMPLETION.md).

For a local checkout, `nix run . -- --version` runs the flake app. Use
`nix develop` for Engine development and checks; a song repository only needs
the `functone` executable. Current Project v3 examples and the checked-in
ABI v2 Sine examples are the supported authoring entry points. The historical
MIDI import/export guides below describe retired commands; MIDI-to-Project
authoring is planned for the SDK boundary.
Use **--gm** to map MIDI Program Changes and Channel 10 percussion,
**--sustain** to apply CC64 Note duration extension, and **--expression** to
convert CC7/CC11 to Gate-relative Step Amplitude Curves. The guide documents the
supported ranges and unsupported MIDI events.
To export an Early CLI Project to Format 1 MIDI, see the
[MIDI export guide](docs/MIDI_EXPORT.md).
For local playback-cache handling and the `ft` alias, see the
[CLI UX1 completion record](docs/CLI_PLAY_COMPLETION.md).
Per-note Attack and Release overrides are supported when a Sequence Renderer
has an explicit paired Voice Envelope; discover the runnable example with
`functone examples show per-note-envelope` or read the
[AI Authoring Guide](docs/AI_AUTHORING_GUIDE.md).
The Early CLI also exposes the shared-network `stereo_fdn_reverb` Graph
Operation for Mono/Stereo input with Stereo output; inspect it with
`functone operations info stereo_fdn_reverb --json` or use the
[Stereo FDN example](examples/early_cli/stereo_fdn_reverb_project.json).
Native builds with the `plugin-wasmtime` feature execute ABI v2 Instruments,
Effects, and Resonators through Project v3. Install a local Bundle with
`functone plugin install PATH`; Project v3 resolves its declared identity and
verifies hashes. An explicit `--plugin-bundle ID=PATH` takes precedence for
development. Set `FUNCTONE_PLUGIN_DIR` to select a separate install directory.
The [Plugin Authoring Guide](docs/PLUGIN_AUTHORING_GUIDE.md) documents the
current execution contract. ABI v2 Process calls use the measured block-aware
default documented in
[CY7C7B_FUEL_POLICY.md](docs/CY7C7B_FUEL_POLICY.md); v2 lifecycle calls remain
10,000,000. To choose a fixed per-call budget explicitly within Host safety ceilings, use
`--plugin-fuel-per-call N` (and optionally `--plugin-fuel-per-note N` or
`--plugin-fuel-total N`) with Project Render, Node Output, or Stem Render.
Fuel is an instruction budget, not a wall-clock timeout. See the
[Plugin Resource Policy report](docs/PLUGIN_RESOURCE_POLICY_COMPLETION.md)
for SF2/Cymbalium measurements and the exact option limits.
Project Plugin renders reuse one Wasmtime Engine and a bounded compiled-Module
cache for the lifetime of that render. Each persistent Instrument or Audio
Instance gets an isolated Store, Memory and DSP State. JSON render reports include Engine/Module Cache hit,
miss, eviction, size and initialization measurements. A trapped Guest is not
called again for cleanup; the first failing stage is retained in its diagnostic.
See the [Plugin Runtime Optimization report](docs/PLUGIN_RUNTIME_OPTIMIZATION_COMPLETION.md).
See the [MP13c completion record](docs/MP13C_COMPLETION.md).
The [parameter-sine-v2 Project example](examples/aa2b/parameter-sine-project-v3.json)
and [Plugin Authoring Guide](docs/PLUGIN_AUTHORING_GUIDE.md) demonstrate
static `f64`, `i64`, `bool`, and `string` Plugin Parameters.
The Nix `functone`, `default`, and `functone-full` names select the standard
Plugin-enabled package. `functone-full` is retained as an alias of the same
package, not a second build. Use `functone-tiny` for the Plugin-disabled
configuration. Cargo's default features remain unchanged:

```sh
nix build .#functone
nix shell .#functone -c functone plugin inspect plugins/sine-instrument-v2/bundle --json
nix build .#functone-tiny
nix shell .#functone-tiny -c functone plugin inspect plugins/parameter-sine-v2/bundle --json
```

Both Nix package variants provide `ft` as a symlink to their `functone`
binary. The Plugin-enabled standard package has been verified on NixOS
x86_64-linux; other flake systems are not verified here.
Install, inspect, verify, locate, and remove local WASM bundles with
`functone plugin install|list|info|verify|path|remove`; see the
[Plugin Manager guide](docs/PLUGIN_MANAGER_COMPLETION.md). Installed bundles
are resolved by Project ID/version/hash when `--plugin-bundle ID=PATH` is not
provided. Set `FUNCTONE_PLUGIN_DIR` for an isolated or non-default store.
For a declarative Nix setup, `FUNCTONE_PLUGIN_REGISTRY` can point to a strict,
read-only JSON Registry whose Bundle paths are hash-checked under `/nix/store`.
The flake exposes `lib.mkPluginRegistry`; see
[`nix/plugin-registry-example.nix`](nix/plugin-registry-example.nix). A Home
Manager generation that references the Registry retains both it and the
referenced Bundles. Registry entries never trigger downloads or Store writes.
See [PM5's Registry, conflict, and GC-root contract](docs/PLUGIN_MANAGER_COMPLETION.md#pm5--declarative-plugin-registry--nix-store-integration).
MP8c adds an optional deterministic eight-tap early-reflection blend to that
Operation; see the [Early Reflections example](examples/early_cli/stereo_fdn_reverb_early_reflections_project.json)
and [MP8c record](docs/MP8C_COMPLETION.md).
The `modulated_delay` Operation exposes the existing Pure modulated-delay DSP
for Chorus-, Vibrato-, and Flanger-style settings. It preserves the input
channels and extent, has no automatic tail, and uses a bounded shared f64 ring
buffer. Inspect `functone operations info modulated_delay --json` or render the
[Dry/Chorus/Vibrato/Flanger example](examples/early_cli/modulated_delay_project.json).
The separate `stereo_chorus` operation accepts mono or stereo input and always
returns stereo. It independently modulates the left and right fractional
delays, with a cyclic right-channel phase offset and no crossfeed. Inspect
`functone operations info stereo_chorus --json` or render the
[Stereo Chorus phase comparison](examples/early_cli/stereo_chorus_project.json).
The comparison also includes the Phase Offset 0 identity case, a Mono
Modulated Delay reference, and a 0.5-cycle offset; its stereo output can feed
normal Mix Matrix, Node Output, Stem, and Exact Range paths.
Pure `tremolo` applies a shared non-boosting sine gain to every input channel.
Pure `auto_pan` maps Mono to Stereo with equal-power panning; Stereo input uses
attenuation-only Auto Balance. At depth zero Auto Pan's Mono center is about
−3.01 dB per side, while Stereo is unchanged. Its positive direction pans
Mono right and attenuates only the left channel for Stereo, opposite to
`stereo_balance`'s sign convention. See `operations info tremolo --json`,
`operations info auto_pan --json`, and the [Tremolo/Auto Pan comparison
Project](examples/early_cli/tremolo_auto_pan_project.json).
The modulation catalog also contains three Modulated Delay settings, two
Stereo Chorus settings, a classic Tremolo, and a slow Auto Pan. They have
fixed parameters; use the explicit Operation when editing values. See the
[MP11d modulation recipes](examples/authoring/instrument_effect_recipes/modulation/)
and [instrument effect recipe guide](docs/INSTRUMENT_EFFECT_RECIPES.md).
MP12a adds three Pure Wah filters: `wah` takes a normalized absolute-frame
Control Source for pedal-like automation, `auto_wah` maps a linked peak
envelope to the sweep, and `lfo_wah` uses a deterministic sine sweep. They
share bounded band-pass settings and 2 ms position smoothing, preserve input
extent/channels, and add no automatic tail. The [Wah comparison
Project](examples/early_cli/wah_comparison_project.json) exposes Dry, Manual,
Auto Up/Down, and LFO outputs.
MP12b exposes the existing Pure `waveshaper` and oversampled `distortion`
DSP through the Early CLI. Both preserve channel count and extent, accept
`tanh`, `cubic`, or `hard_clip`, and perform no automatic gain compensation.
The lightweight Waveshaper can alias; Distortion retains its windowed-sinc
oversampling and tone filter and is limited to 128 MiB of planned auxiliary
buffers per operation. See `functone operations info waveshaper --json`,
`functone operations info distortion --json`, and the
[drive comparison Project](examples/early_cli/drive_effects_project.json).
MP12c adds the Pure `guitar_amp` and `guitar_cabinet` Operations. Amp offers a
linear Clean path or Tanh/Cubic/Hard Clip through the existing oversampled
Distortion, followed by fixed Bass/Mid/Treble EQ and Master Gain. Cabinet uses
five static Biquad stages. Both preserve Mono/Stereo channel count, start, and
extent and add no automatic tail. Clean requires oversample factor 1; nonlinear
amp shares a 128 MiB auxiliary-buffer limit with Distortion. These are generic
algorithmic tone models, not recreations of specific equipment. See the
[five-way guitar comparison](examples/early_cli/guitar_amp_cabinet_project.json),
[`guitar_amp` Discovery](docs/OPERATION_CATALOG.md#guitar-amp-and-cabinet), and
[MP12c measurements](docs/MP12C_COMPLETION.md).
MP12d adds nine fixed guitar/Wah/saturation Effect Presets and six editable
guitar Project recipes. Query fixed values with `functone presets info
effect:guitar_amp_crunch --json`; replace `effect_preset` with `guitar_amp`,
`guitar_cabinet`, `auto_wah`, `lfo_wah`, or `waveshaper` when you need to edit
parameters. Preset values are shared typed DSP definitions. The guitar recipe
guide covers signal order, input-level measurement, Auto Wah/compressor
interaction, Mono drive before optional Stereo effects, and the 128 MiB
oversampling auxiliary-buffer planning limit. See
[Instrument Effect Recipes](docs/INSTRUMENT_EFFECT_RECIPES.md).
MP14a records the existing GM cymbal source construction and a deterministic
48 kHz / 44.1 kHz / 96 kHz velocity sweep for Closed/Open Hi-Hat, Ride Bow,
Ride Bell, and Crash. It also documents the current Source Plugin Gate/Release
limit that bounds any future cymbal tail. See the
[MP14a measurements and MP14b design input](docs/MP14A_COMPLETION.md) and
[re-runnable baseline harness](benchmarks/mp14a/README.md).
Gate-relative per-note Pitch Curves are available for Voice Graphs whose Sine,
basic Oscillator, or HarmonicStack frequency follows the Note Field; run
`functone examples show sine-pitch-curve` for bend/vibrato, Release, Instance,
Swing, and Transpose examples. Triangle, Square, Sawtooth, and Pulse
Oscillator curves are available with `functone examples show
oscillator-pitch-curves`. A fundamental pitch curve for a HarmonicStack Voice,
with its partial set selected from the maximum curve frequency, is shown by
`functone examples show harmonic-stack-pitch-curve`.
Pitch Curve points default to the existing linear interpolation and may opt
into `step` to hold each MIDI-style value until the next event. The
[MIDI import guide](docs/MIDI_IMPORT.md) documents `--pitch-bend`, its fixed
±2-semitone range, and the current GM Program 39 support boundary.
GM Program 39 (Synth Bass 1) also supports NoteField-frequency curves; try
`functone examples show gm-synth-bass-pitch-curve`. Other GM programs currently
report an unsupported-source diagnostic for Pitch Curve Notes. The five
`formant_vowel_a/i/u/e/o` Source Presets also support NoteField-frequency
curves on the Rosenberg glottal F0 while preserving their formant settings;
try `functone examples show formant-vowel-pitch-curves`.
To author resonator values and frame-positioned vowel-like transitions
directly, use `functone examples show configurable-formant-synth`.
The `formant-synth-pitch-curve-voice` example shows that formant transitions
and a Note Pitch Curve can be authored independently.
Per-note Gate-relative `formant_curve` snapshots can override the Voice-local
FormantSynth keyframes independently for each Note; see
`functone examples show formant-synth-note-formant-curves` for a single voice
graph singing several vowel-like phrases.
An additional static IPA vowel catalog is available through the same
`source_preset` operation: `ipa_vowel_i`, `ipa_vowel_small_i`, `ipa_vowel_e`,
`ipa_vowel_epsilon`, `ipa_vowel_ash`, `ipa_vowel_script_a`,
`ipa_vowel_open_o`, `ipa_vowel_o`, `ipa_vowel_upsilon`, `ipa_vowel_u`,
`ipa_vowel_wedge`, `ipa_vowel_schwa`, and `ipa_vowel_rhotic_schwa`.
`functone presets info source:ipa_vowel_i --json` reports the IPA symbol,
formant centers, shared bandwidth/gain estimates, and reference basis. These
are compact adult-male-oriented reference presets, not complete language or
dialect models; `/ə/` is explicitly an estimate. Existing Japanese vowel IDs
remain unchanged. Try the [IPA comparison example](examples/authoring/ipa_vowel_catalog_comparison.json).
Gate-relative per-note linear volume curves are available independently of
Note amplitude, Pitch/Formant Curves, and Attack/Release; see
`functone examples show per-note-amplitude-curve` for GM piano, FormantSynth,
an un-enveloped Sine, stereo Pan, and crescendo/diminuendo examples. Their
points default to linear interpolation and may opt into `step`. See the
[MP7 integrated contract](docs/MP7_COMPLETION.md) for the MIDI interchange
boundaries and verification summary.

## Development (M5.1 policy)

Historical note: the M5.1 Sequence Renderer and Persistent Sequence Renderer
Cache described below were retired by AA3c.2. These commands are not available
in the current Project v3 Engine. Reproduce them from the preserved legacy
Revision listed in the AA3c.2 completion record.

Before retirement, Native Sequence Renderer Projects could opt into the
bounded persistent Q4.28 cache with `functone render song.json --cache-dir .functone-cache`. Its
directory capacity defaults to 1 GiB and can be changed up to 64 GiB with
`--cache-max-bytes`. Full Render, Exact Range, Node Output, and Stem Render
share the same eligible renderer entries; Preview and unsupported external
asset-backed paths do not. Validation and Resource Preflight still run, and
stderr reports cache hits, misses, skips, I/O, and eviction separately from
Runtime memory-cache statistics. Manage entries with `functone cache info`,
`functone cache prune`, and `functone cache clear`. These commands only remove
verified cache entries. See the [AI8a record](docs/AI8A_COMPLETION.md) for the
original key and storage contract and the [AI8b record](docs/AI8B_COMPLETION.md)
for capacity management, output integration, and measurements.

Native builds also provide the finite, explicit `native_longform` Resource
Profile for selected longer-production workloads. Check its limits with
`functone limits --profile native_longform --json`, and use the same profile
for Validate and Render. Exact Range still evaluates full DSP history, but
encodes only the selected interval from Q4.28 audio.

The workspace uses Rust 1.85.1 (edition 2024). On NixOS, enter the pinned
development environment with `nix develop`; it provides Rust, Cargo, rustfmt,
Clippy, the `wasm32-unknown-unknown` target, Git and Git LFS. Outside Nix,
install the same toolchain with rustup using `rustup toolchain install 1.85.1
--component rustfmt --component clippy --target wasm32-unknown-unknown`.

Useful checks and the CLI smoke command:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo test --workspace --release
cargo run -p functone-cli -- --version
cargo check --target wasm32-unknown-unknown -p functone-core -p functone-dsp -p functone-seq -p functone-project -p functone-wasm
cargo build --target wasm32-unknown-unknown -p functone-wasm --release
cargo build --target wasm32-wasip1 -p functone-wasm --bin wasm-smoke --release
wasmtime target/wasm32-wasip1/release/wasm-smoke.wasm
```

Workspace layout: `crates/functone-core`, `crates/functone-dsp`,
`crates/functone-seq`, `crates/functone-math`, and
`crates/functone-project` are portable libraries,
`crates/functone-cli` is the native `functone` binary, and
`crates/functone-wasm` is the portable adapter.
`.github/workflows/ci.yml`
runs the Rust checks on pushes and pull requests.

The current milestones provide Q4.28 samples, planar buffers, frame
coordinates, PCM16/PCM24 WAV byte conversion, sine generation, and a native
CLI renderer. M2 adds Gain, Reverse, explicit Mix Matrix, and an Audio DAG.
Example: `cargo run -p functone-cli -- sine 440.5 0.8 48000 48000 out.wav`.
The CLI writes mono PCM24 WAV. Browser bindings and browser execution are not
implemented. `flake.lock`
pins nixpkgs unstable and rust-overlay. WASM cargo checks verify compilation
and linking only. The separate WASI smoke binary is executed with wasmtime;
this is a runtime test, not browser execution.

M2 API sketch: create `AudioGraph`, register `AudioOp::Source`, `Gain`,
`Reverse`, or `Mix`, connect node/port pairs, then call `render((node, port))`.
Direct DSP usage is also available, for example `gain(&buffer, Sample::ONE)`
or `reverse(&buffer)`. Mix matrix rows are output channels; columns flatten
input ports and their channels in input order.

M3 provides `content_hash`, `positioned_hash`, `audio_diff`, `null_audio`, and
`freeze` in core, plus `RenderKey` and `MemoryRenderCache` in DSP. M4.1 adds
distinct typed Control values, frame-based envelopes, controlled sine,
additive, FM/PM, and explicitly seeded white noise. Control-to-Audio conversion
is never implicit. Generate five one-second PCM24 examples (enveloped sine,
enveloped additive, enveloped FM, enveloped PM, and seeded white noise) with:

```sh
cargo run -p functone-cli --example m4_1_render -- ./m4_1_output
```

Each generated WAV is mono at 48 kHz. Musical time, tuning, sequencers,
sampling, filters, analysis and MIDI are not implemented in M4.1.
The example's generic envelope uses frame-positioned points for attack,
decay, sustain, and release; there is no ADSR-only envelope type.

M4.2 adds rational musical time, tempo maps, arbitrary-ratio tunings, and
polyphonic note sequencing in `functone-seq`; core still uses sample frames
only. Generate an example with an arpeggio, chord, triplets, septuplets,
tempo changes, alternate tunings, overlapping release tails, and M4.1
oscillators using:

```sh
cargo run -p functone-seq --example m4_2_music -- ./m4_2_music.wav
```

The example writes PCM24 WAV. CLI commands are unchanged; MIDI interchange is
provided by the M4.6 `functone-seq` API and example below.

M4.3 adds the in-memory multichannel sampler to the DSP graph. The sampler
supports explicit source/output sample rates, variable forward and reverse
playback, Nearest Neighbor or Linear interpolation, One Shot/Forward/Ping Pong
loops, and playback-rate/amplitude controls. Generate self-contained sampler
WAV examples (including a sequenced sample melody) with:

```sh
cargo run -p functone-seq --example m4_3_sampler -- ./m4_3_output
```

To use a supported PCM16/PCM24 WAV as the source instead of the built-in
generated sample, pass its path after the output directory:

```sh
cargo run -p functone-seq --example m4_3_sampler -- ./m4_3_output input.wav
```

The example emits PCM24 files for 1x/half/double/reverse playback, loops,
controlled playback rate, an envelope, and M4.2 note sequencing. Portable
libraries only decode WAV byte slices; the example owns file access. Linear
and nearest-neighbor playback are not band-limited and can alias when the
source is played faster.

M4.4 adds Biquad EQ/filter nodes, a linked peak Compressor with optional
sidechain and offline lookahead, and a Sample Peak Limiter. Generate before
and after PCM24 WAVs for noise filters, Peaking EQ, a filter sweep, compression,
sidechain ducking, and limiting with:

```sh
cargo run -p functone-dsp --example m4_4_dynamics -- ./m4_4_output
```

An optional supported PCM16/PCM24 WAV can be supplied as a source:

```sh
cargo run -p functone-dsp --example m4_4_dynamics -- ./m4_4_output input.wav
```

The example writes unnormalized before/after pairs. Filter and dynamics
processing is Pure and uses render-local floating-point state; no realtime
audio delay or True Peak guarantee is implied.

M4.5 adds typed Analysis outputs for statistics, waveform reductions, FFT
spectrum, STFT spectrogram, signal-level noise-floor/dynamic-range estimates,
and Mono/Stereo loudness measurements. Generate an annotated short melody and
chord, machine-readable analysis CSV tables, and PCM24 WAV with:

```sh
cargo run -p functone-dsp --example m4_5_analysis -- ./m4_5_output
```

The example requires no external audio. Analysis is offline and does not draw
waveforms or spectrograms. Loudness reports Integrated, Momentary,
Short-term, and Loudness Range separately; True Peak is explicitly marked as
not measured by that graph Analysis Node. The standalone WAV `analyze` CLI adds
opt-in Integrated/Momentary/Short-term loudness and an estimated True Peak in
AI4b.3; these measurements do not alter Project rendering. FFT and analysis
results are Pure and not promised bit-identical across execution environments.

M4.6 provides Standard MIDI File Format 0/1 import and export at the
`functone-seq` boundary. The Early CLI also provides Project import and
deterministic Format 1 Project export. MIDI remains an interchange format. Run the
self-contained MIDI round-trip and PCM24 render example with:

```sh
cargo run -p functone-seq --example m4_6_midi -- ./m4_6_output
cargo run -p functone-seq --example m4_6_midi -- ./m4_6_output input.mid
```

The second form imports a supplied file. Conversion and loss rules are in
[MIDI_M4_6.md](docs/MIDI_M4_6.md).

M5.1 establishes the project serialization policy: JSON is the sole standard
project format, shared by Native and WASM. The format is declarative; external
programs may generate project JSON but are not evaluated by Functone. H.1
added `functone-project` with the shared Diagnostic foundation; H.2 adds the
strict parser and validated base types. H.2d uses `functone-math` for the same
Rational type exposed by `functone-seq`. The Project Model is being
implemented incrementally; the complete aggregate Project, general-purpose
Reader, Serializer, JSON Schema file/generator, and WASM Project API remain
unimplemented. The historical CLI had a deliberately limited Project v1
Reader and Graph rendering path, documented below. The
Project Data Model and the Draft 2020-12 Schema generation/validation policy
are specified; the generated Schema remains future work. The graph policy
distinguishes reusable definitions, independent instances, typed ports and
static parameters; hierarchical definitions are intended to expand to the
existing flat runtime DAG. Sequence Definition, Note Event and Sequence Instance
structures, ordering, transform rules and hierarchy expansion semantics are
specified. H.3e.1 implements the Project-owned Note Event value, H.3e.2 adds
Project-owned Sequence Instances with fixed transform defaults, H.3e.3 adds
independent Sequence Defaults for optional musical-context references, and
H.3e.4 adds Project-owned Sequence Definitions with explicit length and
ordered Note/Instance vectors. Validation, resolution, and hierarchy
expansion remain future work. H.3e.5 reviews reference cycles, ownership,
ID namespaces and provenance sufficiency, and records Native/WASI workload
measurements; the Project Map and expansion implementation remain future work.
Tuning, Tempo Map, Ratio, Time Position,
default resolution and absolute-frame rounding policies are also specified.
Sequence Renderer and ordinary Voice Graph integration are now specified,
including per-note bindings, positioned tails, output extents, cache inputs and
reproducibility propagation. Project Control Definitions now specify
Constant, Curve and Samples signals, frame/seconds/beat coordinates,
conversion and hash semantics; implementation and render orchestration remain
open. Asset Definitions now specify Project-relative paths, optional raw-file
SHA-256 verification, the supported WAV PCM16/24 boundary, `asset_ref`,
`audio_source`, and Project-level `sampler`/`asset_sampler` interfaces;
resolution and file loading remain host-side work. Persistent named IDs,
per-kind namespaces, structured references, and separate definition/instance
provenance are documented policies. The generated Schema and Rust resolution
implementation remain future work.
Render Targets now define one top-level graph instance with selected typed
outputs and optional WAV, Control JSON or Analysis JSON export. Export range,
PCM/clipping/dither/metadata and filename rules are specified; multi-output
runtime sessions, file publication, metadata writing and artifact serializers
remain future implementation work.
Numeric policy distinguishes lossless Project values from explicit Runtime
quantization and keeps canonical JSON independent from Render Keys. The initial
twenty-operation Project catalog is in
[OPERATION_CATALOG.md](docs/OPERATION_CATALOG.md). See
[architecture](docs/ARCHITECTURE.md#project-data-and-serialization-policy-m51),
[decisions](docs/DECISIONS.md#m51--project-serialization-policy-policy-only),
the current root structure, Graph/Node/Port structure, and Parameter,
Argument, and Binding rules in [PROJECT_FORMAT.md](docs/PROJECT_FORMAT.md),
and [open questions](docs/OPEN_QUESTIONS.md). These are design decisions only:
Catalog implementation/lowering, Schema generation/publication, and Project
serialization remain future work. H.1 adds the portable `functone-project`
Diagnostic foundation. H.2a adds its private strict JSON Lexer and iterative
Parser, borrowed post-order Arena, duplicate-key Diagnostics and configurable
parse-time resource limits. H.2b adds validated number token types, strict
32-bit JSON Number and 64-bit decimal String conversions, and `LogicalId`.
H.2c adds finite binary64 values with signed-zero/subnormal preservation and
standard-library conversion. H.2d extracts shared Rational arithmetic into
`functone-math` and implements Project fraction-string conversion. H.2e adds
the owned, normalized RawLiteral arena for eligible unresolved literal values,
preserving number lexemes and decoded strings while sorting object keys by
UTF-8 bytes. At H.2e, the remaining Project Model/Reader, full validation,
canonical writer, CLI/WASM integration and rendering remained unimplemented.
H.2f sets shared Native/WASM defaults (64 MiB input, depth 128, 4,096-byte
Number, 8 MiB raw String token and 1,000,000 JSON Nodes), exposes `JsonLimits`,
and adds a transactional cumulative RawLiteral budget (1,000,000 Nodes and
64 MiB logical owned text). These are read-side processing limits, not
Project-format grammar constraints or heap-use guarantees. H.2 and its
cross-target/test evidence are complete as the JSON/base-type foundation;
the complete Project Reader and Writer remain future scope. H.3a adds the shared
model architecture contract and 14 typed ID newtypes under
`functone_project::model`; Project definitions, references, validation and
Reader integration remain future work. H.3b adds the fixed format-version
constant and owned metadata, settings and defaults types; the Project aggregate
and its definition maps remain for H.3i.
Project Format version compatibility, strict handling of unknown structures,
and explicit Migration policy are documented in
[PROJECT_FORMAT.md](docs/PROJECT_FORMAT.md); v1 is not yet frozen and no
version parser or Migration mechanism is implemented.
The Project Model is being implemented incrementally. H.3c.1–H.3c.5c now
provide the Parameter/value/port/reference/binding model, Graph Parameter
constraints and declarations, plus their integration review. Project
complete Project-root aggregation, general Reader, validation and canonical
writing remain future work. The E1 bounded reader is described in the Early
CLI section below and does not complete those general facilities.
H.3d.1 adds Project-owned Pitch and Ratio value types, H.3d.2 adds exact
numeric comparison, and H.3d.3 adds Project-owned Tuning definitions while
preserving the existing flat JSON tagged union. H.3d.4 adds Project-owned
Tempo Map definitions while preserving the JSON fields and ordered changes;
H.3d.5 reviews and confirms reuse of the existing absolute time-coordinate
types and Rational relative beat/duration representation, without adding a
generic Duration type or conversion API. H.3d.6 completes the integration
review; see [the time and duration review](docs/H3D5_TIME_AND_DURATION_REVIEW.md)
and [the consolidated layout measurements](docs/H3D_MODEL_LAYOUT.md). H.3e
is split into Note Event, Sequence Instance/transforms, Sequence Defaults,
Sequence Definition, hierarchy/layout review, and integration/completion.
H.3e.1 implements the Project-owned `NoteEvent`, H.3e.2 implements
`SequenceInstance`, H.3e.3 implements `SequenceDefaults`, and H.3e.4
implements `SequenceDefinition`; H.3e.5 completes the hierarchy/layout
review (see [H3E_HIERARCHY_REVIEW.md](docs/H3E_HIERARCHY_REVIEW.md) and
[H3E_MODEL_LAYOUT.md](docs/H3E_MODEL_LAYOUT.md)); H.3e.6 adds the public API
integration and final review (see [H3E_COMPLETION.md](docs/H3E_COMPLETION.md)).
H.3e is complete as a Project-owned value model; resolution, validation,
serialization, hierarchy expansion, and Runtime conversion remain future
work.
H.3f.1 adds the checked, platform-independent Project `AssetPath` value and
structural error types. H.3f.2 adds the fixed-size Project `FileHash` value
and strict SHA-256 text conversion; digest calculation, file verification,
host resolution, and file access remain future work. H.3f.3 adds the
Project-owned audio `AssetDefinition` and `AudioAssetFormat::Wav`; Asset Map
resolution and Runtime loading remain future work. H.3f.4 reviews the Control
and Asset Model boundaries against the existing Runtime and Project Format;
the review record is in [H3F4_BOUNDARY_REVIEW.md](docs/H3F4_BOUNDARY_REVIEW.md).
Control lowering, secure Asset resolution, and Runtime loading remain future
work. H.3f.5 records Asset/Control inline layout, owned-capacity estimates,
Native/WASI workload timings, and selected Native RSS measurements in
[H3F5_MODEL_LAYOUT.md](docs/H3F5_MODEL_LAYOUT.md); the existing ownership
structure is retained. H.3f.6 adds the public-API Asset/Control integration
test and completes the H.3f model review; see
[H3F_COMPLETION.md](docs/H3F_COMPLETION.md). Asset resolution, Control
lowering, Project I/O, validation, and Runtime integration remain future work.
H.3g.1 has completed the Graph Model specification and boundary investigation;
its design record is in [H3G_MODEL_DESIGN.md](docs/H3G_MODEL_DESIGN.md).
H.3g.1–H.3g.7 and H.3g.8a are complete; H.3g.8b.1 Measurement Architecture
is complete; H.3g.8b.2 Steps 1–2 (Safe Allocation Accounting and the
System-backed Global Allocator Adapter) are complete; Step 3 Allocation
Verification is paused under the E-series priority. H.3g.8b.3–8b.6,
H.3g.8c–H.3g.8e and H.3g.9 remain unstarted. The measurement-only package
under `tools/model-layout-measure` is a Workspace member excluded from normal
default-members; `measure-memory` registers the System-backed counting adapter
and checks an empty accounting interval, while detailed allocation counting
is deferred to Step 3. `measure-time` uses the ordinary allocator. The H.3g.8a
boundary and ownership review is recorded in
[H3G_BOUNDARY_REVIEW.md](docs/H3G_BOUNDARY_REVIEW.md), and measurement
architecture and handoff are recorded in
[H3G_MODEL_LAYOUT.md](docs/H3G_MODEL_LAYOUT.md). H.3g.1 clarifies
that an omitted Graph Output `source` is a saveable semantic incompleteness;
malformed or null sources are structural errors. H.3g.2 confirms reuse of the
existing Graph Parameter Definition Model and its Default/Constraint
contract. H.3g.3 adds public Graph Input/Output port definition values using
the existing `PortType` and `SignalBinding`. At that stage, Graph, Node, and
Project-root Definition aggregates remained future work. H.3g.4 adds Primitive-only
`PrimitiveInputBinding` with distinct Single/ordered Multiple forms and
resolves the wrong known JSON shape as Structural while semantic arity remains
Semantic. H.3g.5 adds public Primitive and Graph Instance Node Definition values
with external NodeId keys, existing typed references and context-specific
binding maps. H.3g.6a adds the Sequence Renderer-owned Voice reference,
selected Output, Arguments and Inputs. H.3g.6b adds the current `per_note`
Renderer Model and resolves U02: fixed-default settings are materialized,
sequence/output channel omissions remain semantic incompleteness, and tuning,
Tempo Map and Tempo Origin remain contextual. H.3g.6c integrates the three
Node kinds with shared Kind/Metadata APIs and consuming conversions. H.3g.7
adds `GraphDefinition`, aggregating the four typed maps without a Project Root;
layout evaluation and H.3g integration remain future work. H.3g.8 is split
into boundary review, harness design, comparative measurement, decision and
implementation stages. Project Root integration,
Reader, Serializer, validation, Schema generation and Runtime lowering remain
future work.
Recorded H.3c layouts are indexed in
[H3C_MODEL_LAYOUT.md](docs/H3C_MODEL_LAYOUT.md); H.3d.1 and H.3d.3 layout
measurements are recorded in [H3D1_MODEL_LAYOUT.md](docs/H3D1_MODEL_LAYOUT.md)
and [H3D3_MODEL_LAYOUT.md](docs/H3D3_MODEL_LAYOUT.md); H.3d.4 measurements
are recorded in [H3D4_MODEL_LAYOUT.md](docs/H3D4_MODEL_LAYOUT.md). H.3d.5
review findings are in
[H3D5_TIME_AND_DURATION_REVIEW.md](docs/H3D5_TIME_AND_DURATION_REVIEW.md).
H.3d.6 completion findings are in [H3D_COMPLETION.md](docs/H3D_COMPLETION.md).
The same document specifies validation and savability separately from
dependency-scoped rendering, export and publication. Semantic errors in known
Project structures are retained for editing. H.2a parses JSON documents but
does not yet read Project structures or validate those semantics, and Runtime
lowering remains future work in the complete H.5–H.9 pipeline. The bounded
E1 reader and Sine lowering described below are an early vertical slice, not
completion of that pipeline.

## Early CLI: render a Project Sine Graph

The approved E-series roadmap prioritizes an end-to-end native CLI over
completion of the earlier H.3/M5.1 layer sequence. E0–E3d, DSP Suite
Integration, E4, MP0–MP5, and AI0–AI3 are complete. AI4a adds standalone
time-domain WAV analysis, AI4b.1 adds opt-in FFT/band-power analysis, and
AI4b.2 adds spectral descriptors and bounded temporal summaries; AI4b.3 adds
opt-in Loudness and True Peak analysis. AI4c.1 through AI4c.3 add DAG Node Tap
rendering and Manifest-linked Stem analysis. AI4d validates their use with
semantic edits, repeatable Before/After comparisons, and safety checks. AI4 is
complete for this bounded CLI workflow; AI5a, AI5b (including b.1–b.3), and
AI5c Scaling & Cache Decision are complete. AI5d Persistent Render Cache is
Deferred and not implemented. AI5e Bounded WAV Range Decode is complete; it
decodes only selected PCM frames while retaining whole-file validation, hash,
and input-size limits. AI5f and AI5 are historical records for that bounded Early CLI
workflow; AI5d remains Deferred and unimplemented. AI6a baseline evaluation
is complete and AI6b usability/workflow work is in progress. See
[`docs/AI5E_COMPLETION.md`](docs/AI5E_COMPLETION.md) and
[`docs/AI5F_COMPLETION.md`](docs/AI5F_COMPLETION.md). E1 provides a
deliberately narrow Project Format v1 reader and renderer. Start a project
with the short commands:

```sh
nix run . -- init
nix run . -- validate
nix run . -- render --stats
nix run . -- info --stats --json
nix run . -- presets preview gm:027
nix run . -- analyze mix.wav --window 1s --json
```

For Project authoring sugar and operation discovery, see
[`docs/EARLY_CLI.md`](docs/EARLY_CLI.md) and run
`functone operations list --json`. MP4a supports 12-EDO note names,
`gain_db`, mono `pan_mono`, stereo `stereo_balance`, and opt-in
`render --stats`; these lower to the existing Pitch, Gain, and Mix meanings.

The defaults are `./functone.json`, Graph `main`, Output `audio`, and the
input path with its extension changed to `.wav` (the example writes
`functone.wav`). `functone render` aliases `functone project render`, and
`functone validate` aliases `functone project validate`. `functone info`
without a path inspects `./functone.wav`. `init` creates a renderable four-note
C major Sine Project and refuses to overwrite `functone.json`. Optional
`--template piano` and `--template jazz` select a short GM Piano melody or the
existing 16-bar P0 Jazz Demo. Defaults are resolved only in the current
directory; explicit values override them. The detailed form remains
available:

```sh
nix run . -- project render song.json --graph main --output audio -o mix.wav
nix run . -- project validate song.json --graph main --output audio --json
```

`functone play` renders through the same Project Render path to a unique WAV
in a user playback cache, then runs the selected local player. WAVs stay in the
cache after the player exits, including when an external player delegates
playback to another process. The default is `$XDG_CACHE_HOME/functone/play/`
on Linux, falling back to `~/.cache/functone/play/`; `--play-cache-dir DIR`
selects another directory. The player is selected by `--player`, then
`FUNCTONE_PLAYER`, then `pw-play` on Linux or `afplay` on macOS. Bare range
endpoints in `play --range START:END` mean seconds; suffixed seconds/frames use
the normal Render syntax. For example:

```sh
functone play song.json
functone play song.json --range 10:20 --profile large
functone play song.json --player pw-play --cache-dir .functone-cache
FUNCTONE_PLAYER=audacious functone play song.json
functone play song.json --plugin-bundle org.example.sine=plugins/sine/bundle
functone play --cache-info
functone play --cache-clear
```

Playback waits for the player to exit. The command does not use a shell to
launch it. `--json` and explicit `-o` are unsupported because playback owns its
cached output. Every render creates a new file; Play does not reuse WAVs because
it does not yet establish a complete safe Render Identity. `--cache-info`
reports retained entries and `--cache-clear` removes recognized entries only.
Clearing may interrupt a Player that still has a WAV open. No automatic
eviction is performed. Linux defaults to `pw-play`; install a compatible
player or set `FUNCTONE_PLAYER=audacious` (or pass `--player audacious`) to use
Audacious. The setting accepts an executable name/path only, without extra
player flags. The Nix Plugin-enabled
`functone`/`default`/`functone-full` package and Plugin-disabled
`functone-tiny` package each install `ft` as a symlink to their same
executable. Cargo builds provide `functone`; a shell alias such as
`alias ft=functone` can be used when desired. `functone` remains the documented
canonical command.

Project v1 inspection/edit/timeline commands are retired; Project v3 supports
render and validate. Current Project v3 validation checks its supported graph
and resource limits without running Guest DSP; it cannot guarantee that every
runtime operation will succeed. The selected-info/preflight behavior below is
historical. See
[E4a Help, info, validate and resource reports](docs/E4A.md) and
[E4b Resource Profiles and longer offline renders](docs/E4B.md), and
[E4c init, preset preview, audio stats, and PCM export](docs/E4C.md).

AI4a adds standalone, read-only PCM16/PCM24 WAV analysis. Start with a full
file or coarse windows, then analyze only a region that needs closer review:

```sh
functone analyze mix.wav --json
functone analyze mix.wav --window 1s --json
functone analyze mix.wav --range 8s:12s --window 0.1s --json
```

The report measures decoded sample-domain peak, RMS, DC offset, stereo
correlation/balance, envelope windows and silence regions. RMS is not LUFS,
Sample Peak is not True Peak, and full-scale sample count does not prove
clipping. WAV-local frames are not automatically Project frames. These
measurements support investigation; they do not substitute for listening or
establish musical quality. See [AI_QUICKSTART](docs/AI_QUICKSTART.md) and
[EARLY_CLI](docs/EARLY_CLI.md) for the complete contract.
Implementation boundaries, test results and baseline WAV measurements are in
[`docs/AI4A_COMPLETION.md`](docs/AI4A_COMPLETION.md).

Opt-in spectral analysis uses `--spectral`; add `--spectral-features` for
average-spectrum descriptors or `--spectral-window` for temporal band power
and Flux. For example:

```sh
functone analyze mix.wav --spectral --json
functone analyze mix.wav --range 8s:12s --spectral --fft-size 16384 --fft-hop 8192 --json
functone analyze mix.wav --spectral --spectrum-bins --json
functone analyze mix.wav --spectral --spectral-features --json
functone analyze mix.wav --spectral --spectral-window 1s --json
```

Bin spacing is not the same as frequency resolution; peaks are not pitch or
note detection, and band ratios are not loudness or quality judgments. Full
bin arrays are opt-in because they increase report size. Spectral Flux is the
normalized-power Total Variation between adjacent FFT windows, not onset
detection. Temporal windows are assigned by FFT center; observed coverage can
cross interval boundaries. See [`docs/AI4B2_COMPLETION.md`](docs/AI4B2_COMPLETION.md)
for its contract and measurements.

The default `standard` render budgets remain unchanged. For a longer
arrangement, choose a bounded profile explicitly:

```sh
nix run . -- validate song.json --profile large --json
nix run . -- render song.json --profile large -o song.wav
```

For a short iteration, request a half-open range in exact decimal seconds or
frames. `--range` alone guarantees the PCM slice of a full render but renders
the entire song first; `--preview` skips Notes outside the selected window and
cuts Samples to the window. Preview effect history starts empty at the window
boundary, so it is intended for quick listening rather than an exact full-song
excerpt:

```sh
nix run . -- render song.json --range 45s:60s --preview -o preview.wav
```

MP5 profiling and the current implementation limits are recorded in
[`docs/EARLY_CLI.md`](docs/EARLY_CLI.md#mp5-render-efficiency-and-range-render).

E1 accepts one Graph containing one `sine` Primitive, one Audio Graph Output
bound to that Node's `audio` output, and the Catalog-defined Sine Parameters.
`frequency_hz` and `frames` are required; `amplitude` and `phase_cycles` use
their existing fixed defaults when omitted. Other definition maps may be
omitted or empty. Unsupported nonempty maps, Nodes, Bindings, Parameters, and
unknown fields are reported as errors rather than discarded. The E1 renderer
limits a Sine to 8,000,000 frames. This is an implementation resource bound,
not a Project Format rule.

The E2 Project Reader reuses the existing bounded JSON parser and Project
Model. Its strict v1 subset supports one Graph with multiple `sine`, `gain`,
and `mix_matrix` Primitive Nodes, Audio Node Output connections (including
fan-out), and Audio Graph Outputs. Runtime IDs are assigned in sorted Project
ID order; the existing `AudioGraph` performs connection and cycle checks.
Mix matrix rows are output channels, columns follow ordered input bindings,
and coefficients are checked for Q4.28 representation. The CLI uses the
existing PCM24 WAV encoder. It is not the complete Project Reader, Validator,
Serializer, or Target implementation; WASI/browser WASM Project rendering is
not included.

Generate the additive and C-major examples with:

```sh
cargo run -p functone-cli -- project render \
  examples/early_cli/additive_project.json \
  --graph main --output audio -o additive.wav
cargo run -p functone-cli -- project render \
  examples/early_cli/chord_project.json \
  --graph main --output audio -o chord.wav
cargo run -p functone-cli -- info chord.wav --json
```

E2 temporarily limits a Graph to 256 Nodes, each Sine to 8,000,000 frames,
Mix to 16 output rows/256 input bindings/256 coefficients per row, the Graph
to 256 connections, and the Graph to 16,000,000 aggregate rendered
channel-frames. These guard this early
renderer and are not Project Format rules. The `sine_project.json` E1 fixture
and its CLI command remain supported. Allocation Verification remains paused
and F-H3G8A-01 remains Open.

E3a renders a narrow Project Format v1 Sequence subset through the existing
`functone-seq` timing and tuning runtime, a Sine Voice on the existing DSP
AudioGraph, and the PCM24 encoder. It supports one Sequence, fixed tempo,
12-division equal temperament, degree or direct-Hz pitches, rational beat
positions/durations/gates, authored amplitude, and one Sine Voice Graph.
The C-major scale fixture renders 192,000 frames and the opening four bars of
Beethoven's public-domain “Ode to Joy” melody renders 384,000 frames at 48 kHz
and 120 BPM. The Ode fixture is transposed to C major and authored from the
public-domain melody; it does not use a modern recording, MIDI, or arrangement.

```sh
nix run . -- project render examples/early_cli/scale_project.json \
  --graph main --output audio -o scale.wav
nix run . -- project render examples/early_cli/ode_to_joy_project.json \
  --graph main --output audio -o ode-to-joy.wav
nix run . -- info ode-to-joy.wav --json
```

For a locally built development CLI, replace `nix run . --` with
`cargo run -p functone-cli --`. E3b adds overlapping per-note Sine Voices,
rests, authored Note amplitudes, and explicit paired Voice arguments for
linear Attack/Release. It reuses the existing Sequence Runtime's Mix and DSP
`Envelope`/`control_gain`; a Release tail extends the output when required.
Projects without these arguments preserve E3a output. No implicit envelope,
normalization, compressor, or limiter is applied.

Render the eight-bar public-domain Twinkle melody with an original C/F/G chord
accompaniment:

```sh
nix run . -- project render \
  examples/early_cli/twinkle_star_project.json \
  --graph main --output audio -o /tmp/functone-twinkle.wav
nix run . -- info /tmp/functone-twinkle.wav --json
```

At 48 kHz and 120 BPM this example uses a 5 ms Attack and 50 ms Release. E3b
retains temporary limits of 1,024 Notes, 8,000,000 output frames, 16,000,000
cumulative rendered Voice frames, and 64 overlapping rendered voices;
Release frames count toward these checks. These are CLI safety bounds, not
Project Format constraints. Full Project reading, general Control, arbitrary
Voice Graphs, complete ADSR, Sequence composition, and WASI/browser Project
CLI execution remain follow-up work.

E3c lets a Sequence Renderer reuse a supported multi-Node Voice Graph for
each Note. This subset supports mono `sine`, `gain`, and one-row `mix_matrix`
nodes, Audio Node Output bindings and fan-out, `f64`/`frame_count` Graph
Parameters, and literal or NoteField arguments. For example, the layered
voice and Bach excerpt render with:

```sh
nix run . -- project render \
  examples/early_cli/additive_voice_project.json \
  --graph main --output audio -o /tmp/functone-additive-voice.wav
nix run . -- project render \
  examples/early_cli/bach_prelude_846_project.json \
  --graph main --output audio -o /tmp/functone-bach-prelude.wav
nix run . -- info /tmp/functone-bach-prelude.wav --json
```

The layered-voice fixture combines the Note's pitch-following Sine with a
second fixed-frequency Sine through Gain and Mix. The historical Project v1 had no
arithmetic expression for multiplying a Note frequency by a harmonic ratio,
so a transposing harmonic series remains deferred. The Bach fixture
transcribes the opening four bars of the public-domain upper-staff score of
Prelude 1 in C, BWV 846, and uses an original layered-Sine timbre and fixed
120 BPM. The CLI retains the E3b limits of 1,024 Notes, 8,000,000 output
frames, 16,000,000 cumulative Voice-Graph node-frames, and 64 simultaneous
Notes, plus 256 Voice-Graph Nodes and connections. These are implementation
safety limits, not Project Format constraints. Arbitrary Operations, Graph
Inputs/Instances, Control bindings, multichannel Voice output, and general
ADSR remain unsupported.

E3d composes multiple Sequences and Sequence Renderer Nodes in a selected
historical Project v1 Graph. Renderers can use separate Voice Graphs or share one; the
top Graph can connect them through Gain and Mix Matrix nodes. Existing Mix
supports unequal positioned extents and can produce Stereo from Mono parts.
The bounded reader expands finite Sequence Instances with checked time,
transpose, amplitude, and repeat transforms. It rejects missing references,
cycles, expansion depth over 32, and more than 1,024 expanded Notes. No
time-stretch, repeat-to-fit, crop, or normalization is implicit.

Render the included multi-part project (192,000-frame PCM24 Stereo at 48 kHz):

```sh
nix run . -- project render \
  examples/early_cli/multi_part_project.json \
  --graph main --output audio -o /tmp/functone-multi-part.wav
nix run . -- info /tmp/functone-multi-part.wav --json
```

The [Bach Invention BWV 772 fixture](examples/early_cli/bach_invention_772_project.json)
is a simplified four-bar two-part excerpt rendered at 96 BPM with independent
Sine Voice Graphs, explicit Attack/Release, and a Stereo Mix Matrix. The
composition is public domain; the project uses original tempo, timbre,
amplitudes, and balance. Its logical extent is 480,000 frames, extended to
480,301 frames by the final Release endpoint.

```sh
nix run . -- project render \
  examples/early_cli/bach_invention_772_project.json \
  --graph main --output audio -o /tmp/functone-bach-invention.wav
nix run . -- info /tmp/functone-bach-invention.wav --json
```

The remaining Reader is a restricted CLI projection. Multiple Tuning/Tempo
Maps, Graph Instances, Graph Inputs, arbitrary Operations/Bindings, complete
Target semantics, and WASI/browser Project CLI execution remain unsupported.
The D1–D2 DSP Suite Runtime merge and D3 preset integration are complete. The
Early CLI supports `harmonic_stack`, basic `oscillator` waveforms, seeded
`noise`, and the preset Operations documented below. Render the direct A440
source, the same Bach Prelude notes with a HarmonicStack Voice, or the MP2c
chip-tune example:

```sh
nix run . -- project render \
  examples/early_cli/harmonic_stack_project.json \
  --graph main --output audio -o /tmp/functone-harmonic-stack.wav
nix run . -- project render \
  examples/early_cli/harmonic_stack_voice_project.json \
  --graph main --output audio -o /tmp/functone-harmonic-stack-voice.wav
nix run . -- project render \
  examples/early_cli/mp2c_basic_oscillator_chiptune.json \
  --graph main --output audio -o /tmp/functone-mp2c-chiptune.wav
```

The Project-facing `oscillator` supports `triangle`, `square`, `sawtooth`, and
`pulse` (with `duty_cycle`). Its Sequence Voice can bind pitch, amplitude, and
frames through existing NoteFields. See [MP2c oscillator syntax and numeric
contract](docs/EARLY_CLI.md#mp2c-basic-oscillator).

MP2d adds Project-relative PCM16/PCM24 WAV one-shot placements through a
Sequence `samples` array and `sample_renderer` node. The sample plays at the
Project rate from its rational beat onset through its full file length; an
optional SHA-256 detects source changes. The example combines generated
cymbal-like WAV audio with repeated GM drums:

```sh
nix run . -- project validate examples/early_cli/one_shot/functone.json
nix run . -- project render examples/early_cli/one_shot/functone.json
nix run . -- info examples/early_cli/one_shot/functone.wav --stats
```

See [MP2d Asset and placement syntax](docs/EARLY_CLI.md#mp2d-one-shot-wav-samples)
and [the runnable Project](examples/early_cli/one_shot/functone.json). General
Asset Nodes, resampling, looping and sample envelopes remain unsupported by
this Early CLI subset.

MP3a adds piecewise-constant Tempo Map changes to the same Sequence and
one-shot Sample timeline. Notes and Samples share Rational beat expansion and
absolute `TempoMap::frame_at()` conversion; WAV playback rate and frame count
do not change with tempo. Render the GM-drum and generated-cymbal example with
a faster middle section and stepped ritardando:

```sh
nix run . -- project validate examples/early_cli/tempo_map_one_shot_project.json --json
nix run . -- project render examples/early_cli/tempo_map_one_shot_project.json
nix run . -- info examples/early_cli/tempo_map_one_shot_project.wav --stats --json
```

See [MP3a Tempo Map usage and constraints](docs/EARLY_CLI.md#mp3a-tempo-maps).
Continuous Tempo Ramp and multiple independently selected Tempo Maps remain
unsupported.

MP3b adds per-Sequence-Instance eighth/sixteenth-note Swing and a continuous
linear Note Amplitude Ramp across all repeats. Both transforms also apply to
one-shot Sample placement while preserving the source sample playback length.
The example combines a swung GM drum part, hashed cymbal samples, an amplitude
ramp and tempo changes:

```sh
nix run . -- project validate examples/early_cli/mp3b_swing_amplitude_ramp_project.json --json
nix run . -- project render examples/early_cli/mp3b_swing_amplitude_ramp_project.json
nix run . -- info examples/early_cli/mp3b_swing_amplitude_ramp_project.wav --stats --json
```

See [MP3b Swing and Amplitude Ramp syntax](docs/EARLY_CLI.md#mp3b-swing-and-note-amplitude-ramp).

### DSP preset catalog and Project support

The CLI catalog lists 128 Functone GM-named instrument syntheses, 47 GM
percussion syntheses, 26 typed source presets, and 30 typed effect presets
(231 entries total). Four Stereo FDN effect presets accept Mono or Stereo and
always output Stereo: `stereo_fdn_reverb_small_room`,
`stereo_fdn_reverb_chamber`, `stereo_fdn_reverb_hall`, and
`stereo_fdn_reverb_plate_style`. Plate Style is a bright FDN preset, not a
physical metal-plate simulation. Their typed internals cannot be overridden;
use the `stereo_fdn_reverb` Operation when explicit parameters are needed.
Seven additional modulation presets provide fixed Modulated Delay, Stereo
Chorus, Tremolo, and Auto Pan starting settings; use their explicit Operations
to edit values. MP12d adds nine fixed Wah/saturation/guitar amp/cabinet
presets; query `presets info effect:ID --json` or see
[Instrument Effect Recipes](docs/INSTRUMENT_EFFECT_RECIPES.md) for settings and
six editable guitar-chain Projects.
GM Program numbers are one-based (`gm:001`–`gm:128`); percussion uses note
numbers (`drum:035`–`drum:081`). These are Functone synthesis definitions,
not a promise of standard Sound Set compatibility.

```sh
nix run . -- presets list
nix run . -- presets list --json
nix run . -- presets info gm:025 --json
nix run . -- presets info effect:reverb_small_room --json
nix run . -- project render examples/early_cli/twinkle_gm_nylon_project.json \
  --graph main --output audio -o /tmp/functone-twinkle-gm.wav
nix run . -- project render examples/early_cli/gm_percussion_project.json \
  --graph main --output audio -o /tmp/functone-drum.wav
```

Project Operations are `gm_instrument`, `gm_percussion`, `source_preset`, and
`effect_preset`. GM program/note selections are literal IDs. GM instrument
`model_version` defaults to legacy version 1; alternate version 2 is explicitly
available for Programs 25–29 and 33–35. See the
[GM Instrument Guide](docs/GM_INSTRUMENT_GUIDE.md), the
[Jazz/Clean comparison Project](examples/authoring/gm_guitar_model_versions.json),
the [selected guitar/bass Project](examples/authoring/gm_selected_instrument_models.json),
and the [MP10c measurement harness](benchmarks/mp10c/README.md).
GM velocity uses
normalized [0,1] intensity; in a Voice, Note amplitude supplies it only when
velocity is omitted. Drum selection is a fixed note-number Parameter,
independent of Note pitch, and adds no implicit MIDI Channel handling.
Source/effect preset internals use typed Rust defaults
and are not independently overrideable in this bounded subset. Preset output
is reproducible for the same Git revision and environment; future revisions
are not promised to retain identical implementations or cross-revision cache
identity. Unrestricted DSP Operation Parameters and the other individual DSP
Suite Operations remain unsupported. E4c Preview supports all GM instruments,
GM percussion, source presets, and effect presets. Allocation Verification
remains paused and F-H3G8A-01 remains Open.

The 13 IPA-reference Formant Presets can seed per-note vowel transitions
without a new Project field. `functone presets formant-curve` prints an
existing `formant_curve` JSON array from two IPA preset IDs and exact rational
Gate fractions. See the [five-transition authoring example](examples/authoring/ipa_diphthong_formant_curves.json)
and [MP9b completion record](docs/MP9B_COMPLETION.md).

## Nix CLI package

The flake exposes the native CLI as `packages.<system>.functone` and the
default package/app. It builds the locked Cargo workspace package in Release
mode with the same pinned Rust/Cargo 1.85.1 toolchain used by the development
shell. `functone` is also available as `result/bin/functone` after `nix build`.

Build and run the installed result:

```sh
nix build .#functone
./result/bin/functone --version
nix flake check
```

Run directly from this checkout, including the E1 Sine and E2 additive and
chord Projects:

```sh
nix run . -- --version
nix run . -- project render \
  examples/early_cli/sine_project.json \
  --graph main --output audio -o /tmp/functone-sine.wav
nix run . -- project render \
  examples/early_cli/additive_project.json \
  --graph main --output audio -o /tmp/functone-additive.wav
nix run . -- project render \
  examples/early_cli/chord_project.json \
  --graph main --output audio -o /tmp/functone-chord.wav
```

Use the published GitHub flake without cloning, or install its default package
into the current user's Nix profile:

```sh
nix run github:ohac/functone -- --version
nix profile install github:ohac/functone
functone --version
```

For a NixOS flake, declare Functone in the flake `inputs` set:

```nix
inputs = {
  functone.url = "github:ohac/functone";
  # Other inputs, including nixpkgs, go here.
};
```

Pass the input to the NixOS module and add the package:

```nix
{ inputs, pkgs, ... }:
{
  environment.systemPackages = [
    inputs.functone.packages.${pkgs.system}.default
  ];
}
```

For Home Manager, pass `inputs` through `extraSpecialArgs` and use the package
in a module:

```nix
# In the Home Manager configuration:
home-manager.extraSpecialArgs = { inherit inputs; };

# In a Home Manager module:
{ inputs, pkgs, ... }:
{
  home.packages = [ inputs.functone.packages.${pkgs.system}.functone ];
}
```

The package/app/check outputs cover x86_64-linux, aarch64-linux, x86_64-darwin,
and aarch64-darwin. The existing development shells remain on their original
Linux systems. macOS outputs are declared but are not built in this Linux
verification run. `nix flake check` includes the package build and its CLI
tests. Project rendering remains a native CLI feature; packaging does not add
WASI/browser execution or run the deferred Allocation Verification.

### Practical music production example

More sample songs made with Functone are collected in the
[Functone music samples](https://huggingface.co/spaces/ohac/ftmusic) space.

The [`P0 jazz demo`](examples/early_cli/jazz_demo_project.json) is an original
16-bar AABA Project using GM piano, jazz guitar, acoustic bass, kick, snare,
closed hi-hat, stereo Mix, and small-room reverb. Render it with the packaged
CLI:

```sh
nix build .#functone
./result/bin/functone project render \
  examples/early_cli/jazz_demo_project.json \
  --graph main --output audio -o /tmp/functone-jazz-demo.wav
./result/bin/functone info /tmp/functone-jazz-demo.wav --json
```

The P0 trial record documents the composition, tested commands, WAV statistics,
current render limits, and suggested E4 improvements in
[`docs/P0_PRACTICAL_TRIAL.md`](docs/P0_PRACTICAL_TRIAL.md). The requested
32-bar version exceeded the current aggregate Voice Graph render limit; the
checked-in example is 16 bars. GM percussion selection is fixed per Voice
Graph, so each drum sound uses its own Sequence Renderer.

## MP2a effect Operations

The Early CLI Project subset exposes `biquad`, `compressor`, and `limiter` in
composition Graphs through their existing Runtime DSP and AudioGraph Ports.
Biquad and Compressor Control values use constant bindings. Compressor
sidechain is available with `external_sidechain: true` and a connected Audio
`sidechain`. These Operations preserve input frame extent and output position;
Limiter is sample-peak and does not guarantee True Peak. Curves, arbitrary
Control bindings, and use inside per-note Voice Graphs remain unsupported.
See [Early CLI MP2a details](docs/EARLY_CLI.md#mp2a-biquad-compressor-and-limiter),
the [Operation Catalog](docs/OPERATION_CATALOG.md), and the runnable
[`mp2a_effects_project.json`](examples/early_cli/mp2a_effects_project.json).
