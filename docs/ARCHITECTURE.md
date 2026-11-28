# Architecture

## M0 workspace (proposed)

```text
Cargo.toml
Cargo.lock
rust-toolchain.toml
flake.nix
flake.lock
AGENTS.md
README.md
crates/
  functone-core/
  functone-dsp/
  functone-cli/
  functone-wasm/
docs/
.github/workflows/ci.yml
```

- core: portable audio types, graph and render interfaces (future).
- dsp: portable built-in processing (future); depends on core.
- cli: native binary named functone; depends on core/dsp as needed.
- wasm: thin bindings layer; depends on portable crates; no browser UI yet.

M0 creates only minimal compiling skeletons. Do not implement speculative interfaces or DSP. A simple version command and smoke tests are sufficient. WASM crate may use cdylib/rlib; introduce wasm-bindgen only if a minimal binding smoke test needs it, not a JS framework.

## Later separation (not required in M0)
- functone-seq: note representation, tuning, tempo, MIDI import/export.
- functone-project: versioned project model, validation and serialization, portable.
- functone-runtime: native filesystem/cache/process scheduling and render orchestration.
- functone-harness: external process protocol, VST3 adapter integration.
- functone-server: HTTP API and UI serving.
- functone-mcp: adapter over shared application operations.
- web/: UI; possible separate static browser-only app using WASM.

Portable dependency direction: DSP/seq/project -> core as needed; native runtime and WASM adapter consume portable libraries, never vice versa. Keep Git, LFS, filesystem, system clocks and process management outside portable crates. Do not require no_std; std is acceptable where supported on WASM.

## Audio model

Storage is signed i32 per sample, planar; conceptual indexing audio[channel][frame]. All channels in a buffer have equal frame counts. The storage choice is not a mandate that every DSP intermediate use integers. Numeric scale and arithmetic behavior must be specified before M1. Core frame coordinates refer to all channels at a given instant; sample rate is project metadata available to DSP. No implicit resampling or channel mapping.

Module protocol will support generation, transformation, multiple inputs/outputs and analysis. Do not commit to trait signatures, serialized project format, cache layout or buffering strategy in M0.
