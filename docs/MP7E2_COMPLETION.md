# MP7e.2 MIDI Pitch Bend Import

Status: **Complete**. MP7e and MP7 remain in progress.

## Behavior

`functone project import-midi INPUT.mid --pitch-bend` opts into converting SMF
Format 0/1 Pitch Bend events to per-Note `pitch_curve` points. It composes with
`--gm` and `--sustain`. Without the option, MP6a/MP6b import output and
Pitch-Bend diagnostics are preserved.

The detailed `functone-seq::midi` API is additive and exposes raw 14-bit bend
value, channel, absolute tick, track and track-local event index while
preserving existing import API return types. Format 1 channel state is shared
across tracks in `(tick, track, event index)` order, including the state active
before Note On. Overlapping Notes each receive the channel events in their
Gate. With Sustain enabled, the effective pedal-off endpoint extends the bend
window.

Raw values 0..=16383 use center 8192. The lower side is normalized by 8192 and
the upper side by 8191, giving exact -1 and +1 endpoints. The normalized value
is scaled to a fixed ±2 semitones and converted to a frequency multiplier by
`2^(semitones/12)`. RPN 0,0 Data Entry/Increment/Decrement that changes Pitch
Bend Sensitivity is rejected; a file-specific range is not interpreted.

The imported points use `interpolation: "step"`. An omitted point
`interpolation` remains `linear`, preserving existing Project output. Bend
Tick positions are converted through the imported Tempo Map to absolute
frames, then frame offsets are represented as exact rational fractions of the
Note's converted Gate Frame count. Distinct events quantized to one frame are
reported; the last event in MIDI ordering wins. Unchanged values are removed,
center-only Notes get no curve, and the existing 256 point, Gate-frame
collision, Nyquist, Validation and Resource Preflight checks remain active.
The final bend value is held through Release.

Only GM Program 39 (Synth Bass 1) currently supports variable-frequency
Notes. A bent Note on another Program, including default GM Program 1 when
`--gm` is omitted, is rejected before output with Program and Note context.
Channel 10 GM percussion bends are diagnosed and ignored. Nonzero MIDI Port
metadata is rejected for stateful bend import. Other unsupported controllers
remain explicit diagnostics.

## Public Fixtures

- [`pitch_bend_format0_gm39.mid`](../examples/midi/pitch_bend_format0_gm39.mid)
- [`pitch_bend_format1_gm39.mid`](../examples/midi/pitch_bend_format1_gm39.mid)
- [`pitch_bend_sustain_format1_gm39.mid`](../examples/midi/pitch_bend_sustain_format1_gm39.mid)

`docs/MIDI_IMPORT.md` gives reproducible import, validation and render
commands. `docs/PROJECT_SCHEMA.md`, the Project and Sequence schema discovery,
Capabilities, Timeline and CLI help document interpolation and bend support.
Semantic edits that leave a Note untouched preserve its curve interpolation.
The interpolation mode participates in the existing ControlSignal canonical
hash and therefore in controlled-source Cache identity.

## Verification

The focused MIDI import tests cover Format 0/1, Program 39, a bend state set
before Note On on another Format 1 track, a Tempo Map change inside a Note,
Sustain extension, same-frame event collapse, RPN sensitivity rejection,
unsupported Programs, Channel 10 exclusion, validation, render, deterministic
Project regeneration, deterministic WAV rerender, Timeline reporting and
Exact Range PCM comparison. Existing no-option Format 1 Import test retains
the MP6a Project SHA-256 contract.

## Verification

Executed from the Nix development environment:

- `cargo fmt --all -- --check` — passed.
- `cargo test --workspace --locked` — passed, including MP6 MIDI import/export,
  MP7 curve examples, and the new Format 0/1/Sustain/Pitch Bend fixtures.
- `cargo clippy --workspace --all-targets --locked -- -D warnings` — passed.
- `cargo build --workspace --release --locked` — passed.
- WASM `cargo check` and release build for `wasm32-unknown-unknown` — passed.
- WASI `cargo check`, release and debug smoke builds for `wasm32-wasip1`, plus
  both `wasmtime` smoke executions — passed.
- `nix flake check` — passed; Nix reported one flake check. It omitted
  `aarch64-darwin`, `aarch64-linux`, and `x86_64-darwin` as incompatible with
  this host.
- `nix build .#functone --no-link` — passed.
- `git diff --check` — passed.
- `benchmarks/ai6b4a/run_canonical_regression.py` with the new Native Release
  CLI — passed all four canonical WAVs and five Frequency of Blue Stems,
  including Manifest-declared SHA-256 and byte-size checks.

The public MP6 and MP7 fixtures are also exercised by the passing Workspace
integration tests; there are no generated private trial artifacts in this
change. The command transcript and current commit details are reported with
the task completion response.
