# MP7e.3 MIDI Expression / Volume Import

Status: Complete. MP7e and MP7 remain in progress.

Baseline: `7b755c8c9b7d0c7e627d89ee87135abd6287b941`.

## Import contract

The opt-in `functone project import-midi INPUT.mid --expression` option
converts MIDI CC7 Channel Volume and CC11 Expression into existing per-Note
`amplitude_curve` data. It is independent of `--gm`, `--sustain`, and
`--pitch-bend`. Channel 10 percussion is included. Each channel begins at
CC7=127 and CC11=127, and the effective linear multiplier is
`(CC7 / 127) * (CC11 / 127)`. This is a Functone import convention, not an
emulation of device-specific MIDI volume response. Note amplitude, velocity,
and source parameters are not changed.

Format 1 shares controller state across tracks. The established event order
`(absolute tick, track index, track-local event order)` is retained. State
before Note On initializes each Note. Subsequent events are limited to its
effective duration, including Sustain extension when `--sustain` is enabled.
Tempo Map conversion maps controller ticks to frames; positions are then
stored as rational fractions of the expanded Gate. Same-frame events collapse
to the final ordered state and are reported in
`expression_collapsed_frame_events`. Redundant unchanged points are removed.
Non-unity curves use Step interpolation and are capped at 256 points per
Note; a Note whose gain remains unity has no curve. `--json` reports whether
expression was applied, the number of Notes with curves, and collapsed
frame-event count.

Amplitude Curve points now accept optional `interpolation` values `linear`
and `step`. Omission means linear, preserving previous Project rendering.
The point's mode applies until the following point, and the last gain remains
held through Release. This reuses existing ControlSignal and Q4.28 processing;
the curve is applied after the Voice Envelope and before Pan and Sequence Mix.
It is outside the Source Cache key and does not alter Resource accounting
beyond the existing Amplitude Curve contract. MIDI Export retains its
existing lossy diagnostic for Amplitude Curves.

CC39 and CC43 (the 14-bit LSBs associated with CC7 and CC11) are not applied.
Reset All Controllers and other unsupported stateful controllers remain
diagnostics. Nonzero MIDI Port metadata is rejected because channel state
cannot safely be shared across ports. The Project stores the resulting gain
curve, not the original separate controller streams. This import convention
does not reproduce a particular synthesizer's internal response.

## Public fixtures

- [`expression_format0.mid`](../examples/midi/expression_format0.mid)
- [`expression_format1.mid`](../examples/midi/expression_format1.mid)
- [`expression_sustain_format1.mid`](../examples/midi/expression_sustain_format1.mid)

The [MIDI import guide](MIDI_IMPORT.md) contains commands and event semantics.
The [Project Schema guide](PROJECT_SCHEMA.md) describes the point shape.

## Verification

Executed in the Nix development environment on the workspace Release CLI:

- `nix develop -c cargo fmt --all -- --check` — passed.
- `nix develop -c cargo test --workspace --locked` — passed. This includes
  Format 0/1 expression fixtures, CC7/CC11 composition, channel isolation,
  same-frame ordering, Sustain, Pitch Bend combination, percussion, point
  limit, deterministic import/render, Exact Range PCM comparison, prior MIDI
  import/export tests, interpolation validation, Timeline, and Semantic Edit
  preservation.
- `nix develop -c cargo clippy --workspace --all-targets --locked -- -D warnings`
  — passed.
- `nix develop -c cargo build --workspace --release --locked` — passed.
- `nix develop -c cargo check --workspace --target wasm32-unknown-unknown --locked`
  and Release build — passed.
- `nix develop -c cargo check --workspace --target wasm32-wasip1 --locked`
  and Release build — passed. `wasmtime target/wasm32-wasip1/release/wasm-smoke.wasm`
  exited successfully and the WASI CLI printed its version under Wasmtime.
- `nix flake check` — passed with one check action on `x86_64-linux`;
  `aarch64-darwin`, `aarch64-linux`, and `x86_64-darwin` were excluded as
  incompatible with the host.
- `nix build .#functone --no-link` — passed.
- `git diff --check` — passed before final staging review.
- `benchmarks/ai6b4a/run_canonical_regression.py` with the Release CLI — all
  four AI5f canonical WAVs and five Frequency of Blue Stem WAVs matched
  expected SHA-256 and byte sizes. Stem Manifest-declared WAV hashes and
  sizes matched their files; the generated Manifest JSON metadata differed
  informationally as expected.

The public MIDI fixtures are under `examples/midi/`. No private trial data or
generated WAVs are part of this change.
