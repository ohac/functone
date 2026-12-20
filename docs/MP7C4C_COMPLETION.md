# MP7c.4c — Per-note Gate-relative Formant Curve

Status: **Complete**

Baseline: `7f3f4c0cc6be44f058fa4d26dfacd6bf07faf0c1`

## Delivered

Sequence Notes may now author an optional `formant_curve` containing 1–256
Gate-relative snapshots. Each snapshot has a rational `at_gate_fraction` and
1–32 existing Formant values. Fractions start at zero, increase strictly, and
must map to distinct frames. Mapping uses ties-to-even against the expanded
Gate frame count, including tempo and instance transforms. The final snapshot
is held by the existing FormantSynth interpolation through any Release.

When present, a Note curve replaces Voice-local keyframes for the unique
`formant_synth` in that Voice Graph. A graph with no such source or multiple
sources is rejected for Notes carrying the override. Notes without the field
continue to inherit the original Voice-local keyframes. Pitch Curve remains
independent and can be combined with Formant Curve. The existing logarithmic
Formant-frequency interpolation and linear bandwidth/amplitude interpolation
are used; DSP code and numerical contracts were not changed.

The same planned per-Note snapshots are used for validation and runtime
lowering. `formant_frames` is based on each expanded Voice extent and its
effective Formant count. A six-Note example validates with 463,218
formant-frames; reducing the Formant count on two expanded Notes lowers the
plan to 415,416. Timeline reports the effective Formant snapshots and their
frame offsets. MIDI Export reports that this information is not represented.

## Example

[`formant_synth_note_formant_curves.json`](../examples/authoring/formant_synth_note_formant_curves.json)
uses one Voice Graph for several vowel-like notes. It includes a separate
Pitch Curve, different Gate lengths, a Tempo Map change, a swung/transposed
Sequence Instance, and a Note that inherits the Voice-local default.
Discovery ID: `formant-synth-note-formant-curves`.

The Release CLI rendered mono PCM24 at 48 kHz for 162,000 frames (3.375 s).
Two identical Full Renders matched at SHA-256:

```text
313d9bc45c2053eaf95429fa11d1b91e0b3cee31f1ee498b009f32990ed65371
```

The exact-range regression verifies `[12000, 60000)` matches the Full Render
crop byte-for-byte. A ties-to-even half-frame probe maps to frame 2; distinct
fractions that collide after mapping, unequal Formant counts in one Note,
and a missing FormantSynth target are rejected. The release build and
canonical output checks are recorded with this milestone's final verification
summary.

## Verification

- `cargo fmt --all -- --check` — passed.
- `cargo test --workspace --locked` — passed.
- `cargo clippy --workspace --all-targets --locked -- -D warnings` — passed.
- Native Release build — passed.
- `wasm32-unknown-unknown` and `wasm32-wasip1` workspace checks — passed.
- `functone-wasm` Release builds for both targets and Release/debug Wasmtime
  smoke on `wasm32-wasip1` — passed.
- AI5f canonical regression — all four WAVs and five Frequency of Blue Stem
  WAVs matched their existing SHA-256 and byte sizes. Every Stem Manifest WAV
  hash and byte size matched its artifact. Manifest JSON itself differed
  informationally as generated metadata.
- MP7c.4a and MP7c.4b public Formant examples rerendered to their previously
  recorded hashes: `6aa6103d…ed841446`, `ea809272…79efee19`, and
  `bc09f5bf…407a75f`.
- `nix flake check` — passed; one check action ran on `x86_64-linux`.
  `aarch64-darwin`, `aarch64-linux`, and `x86_64-darwin` were omitted on this
  host.
- `nix build .#functone --no-link` — passed against the staged source tree,
  including the new embedded Example.
