# MP13b Completion — Project / Sequence Plugin Source Integration

## Scope

MP13b connects the MP13a Native WASM Source host to the bounded Early CLI
Sequence Renderer Voice Graph. It does not add Plugin Effects, a general
dynamic operation registry, Project paths or commands, or browser support.
Project Format remains version 1.

## Project and authorization contract

The `plugin_source` primitive records these required values: `plugin_id`,
`plugin_version`, `module_sha256`, `sample_rate`, `channel_count`, `seed`,
`frequency_hz`, `velocity`, and `frames`. Identity, sample rate, channel count,
and seed are literal values. The frequency, velocity, and frame values must
bind to the matching Note fields. The Project contains no Bundle path.

Every relevant Native command must be built with `plugin-wasmtime` and receive
an explicit `--plugin-bundle ID=PATH` mapping. The CLI validates the Manifest,
module hash, ABI, source ports, identity, sample rate, and supported shape
before rendering. An unrelated or unused mapping is rejected. Without the
feature, a Plugin Project is rejected. `project validate` checks and preflights
the bundle but never instantiates or processes Plugin DSP.

Example, using the bundled MP13a Sine fixture:

```sh
functone project validate examples/early_cli/plugin_source_project.json \
  --plugin-bundle org.functone.test-sine=plugins/test-sine/bundle
functone project render examples/early_cli/plugin_source_project.json \
  --plugin-bundle org.functone.test-sine=plugins/test-sine/bundle \
  -o plugin-source.wav
```

The plugin is instantiated per Note. Note frequency becomes the Voice
frequency, Note amplitude is passed exactly once as Plugin velocity, and the
literal seed is stable across renders. The Plugin source is mono; the existing
Voice graph can mix it with native sources and apply its usual envelope, gain,
and supported effects. Processing is sequential in blocks no larger than 4096
frames. Plugin output is always classified Impure regardless of Manifest
claims.

Full Render, Node Output, Stem Render, and Exact Range pass explicit bundle
authorization. Exact Range retains the full-render DSP history. Preview uses
the existing Preview boundary behavior. Plugin-dependent Sequence Renderer
results skip the Persistent Sequence Renderer Cache on both reads and writes.
Validation and normal Resource Preflight still run before rendering.

## Supported limits

- Source Plugins only; one mono output, no audio inputs.
- No Plugin parameters, Pitch Curve, Formant Curve, random access, MIDI event
  stream, external assets, or Plugin Effect.
- Frequency, amplitude/velocity, and gate-frame bindings must use their
  corresponding Note fields. `channel_count` is exactly 1 and sample rate
  must match Project settings.
- The current renderer uses the existing Note and Voice Envelope extent; the
  Plugin does not choose an unbounded tail.
- WASM sandbox and Fuel limits are those in
  [PLUGIN_ABI_V1.md](PLUGIN_ABI_V1.md). Plugin processes are trusted only for
  the explicitly supplied bundle during that command; Manifest reproducibility
  claims do not promote the result from Impure.

## Verification

The integration fixture contains four Notes, mixes the Plugin Source with a
native Sine, then applies the existing Voice Envelope and Gain. The automated
MP13b CLI test exercises feature-enabled and feature-disabled behavior,
missing authorization, identity/hash mismatch, deterministic repeat renders,
Exact Range PCM equality, Node Output, Stem Render, Resource rejection, and
Persistent Cache exclusion. The Host suite covers ABI failures and confirms
that a trapped/fuel-exhausted instance does not prevent a later independent
invocation.

Verification performed on NixOS x86_64-linux:

- `nix develop -c cargo test --workspace` — passed.
- `nix develop -c cargo test -p functone-cli --test mp13b_plugin_source` —
  passed with Plugin support disabled.
- `nix develop -c cargo test -p functone-cli --features plugin-wasmtime --test mp13b_plugin_source`
  and `nix develop -c cargo test -p functone-plugin-host --features wasmtime`
  — passed.
- `cargo fmt --all --check` — passed.
- Strict workspace Clippy passed both with no Plugin feature and with
  `functone-cli/plugin-wasmtime` enabled.
- Native workspace Release and Plugin-enabled CLI Release builds — passed.
- Workspace `check` and Release builds for `wasm32-unknown-unknown` and
  `wasm32-wasip1` — passed. `wasmtime run
  target/wasm32-wasip1/release/wasm-smoke.wasm` — passed.
- `nix build .#functone-full --no-link` and `nix build .#functone --no-link`
  — passed. The requested
  `nix shell .#functone-full -c functone plugin inspect
  plugins/test-sine/bundle --json` returned the expected compatible Manifest.
  The same inspect through `nix shell .#functone` was rejected with Plugin
  support disabled, as intended.
- `nix flake check` — passed for the active x86_64-linux system. The flake
  reports aarch64-linux and both Darwin systems as incompatible with the
  current check invocation; the Wasmtime-enabled package on those systems is
  unverified.
- `benchmarks/ai6b4a/run_canonical_regression.py` using the native Release
  binary — all nine AI5f WAV/Stem artifacts matched both canonical SHA-256 and
  byte size.
- `git diff --check` — passed.

MP13c, SDK ergonomics, Plugin Effects, and MP14 remain outside this milestone.
