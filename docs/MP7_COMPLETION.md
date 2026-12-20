# MP7 Per-note Expression and MIDI Interchange Completion

Status: **Complete** for the documented Early CLI subset. MP7 does not mean
complete GM instrument or Standard MIDI File support.

Final review baseline: `bc5d18ba2b4c5a1702d4a57f7f0f56ae50a8312a`.

## Implemented scope

MP7 adds Note-local Attack and Release overrides, Gate-relative Pitch,
Formant, and Amplitude Curves, and their integration with Sequence expansion,
Swing, Repeat, Instance, Transpose, Timeline, Semantic Edit, Resource
Preflight, Runtime Source Cache, and Exact Range rendering. Pitch Curve
supports Sine, Triangle/Square/Sawtooth/Pulse Oscillator, HarmonicStack,
GM Program 39 (Synth Bass 1), and the five `formant_vowel_a/i/u/e/o` presets.
Configurable FormantSynth supports Note-local Formant transitions. Amplitude
Curve points accept optional `linear` or `step` interpolation; omission is
linear and preserves existing output. Curves are Note-local, while source
generation/cache identity remains based on source inputs.

MIDI Import supports SMF Format 0/1 PPQ through `project import-midi`. The
default path retains MP6a behavior; `--gm`, `--sustain`, `--pitch-bend`, and
`--expression` are independent opt-ins and compose. Format 1 channel state
uses `(absolute tick, track index, track-local event order)`. CC64 extends the
stored Note duration/gate. Pitch Bend uses the documented fixed ±2-semitone
range and currently requires GM Program 39. CC7 and CC11 use a Functone linear
gain convention `(CC7/127) * (CC11/127)` and become Step Amplitude Curves.
Tempo Map frame conversion, same-frame final-event behavior, point limits,
diagnostics, deterministic Project generation, validation and Resource
Preflight remain part of the path.

MIDI Export writes deterministic Format 1 without rendering audio. It uses
the selected Graph Output and existing expansion, Tempo Map/Tuning conversion,
strict PPQ/pitch/velocity mapping, stable channel assignment, and FIFO
round-trip validation. Exact supported Note, Gate, Velocity, Program and Tempo
information is checked by re-import. Unsupported Project data requires the
existing explicit lossy opt-in; time quantization and pitch approximation
remain separate options.

## Integration boundaries and deferred items

- A Sustain-imported Project contains its extended Gate. Export can write
  that as ordinary Note On/Off timing, but cannot restore physical Note Off
  or original CC64 because those are not retained in Project Format v1.
- CC7/CC11 are combined into an effective Amplitude Curve; their individual
  event streams are not retained and are not restored by MIDI Export.
- Pitch, Formant, Amplitude, and per-note Attack/Release data are not MIDI
  events and require `--allow-lossy` for export. Both linear and step
  Amplitude Curves are reported as loss.
- MIDI Export does not emit controller automation. MPE and dynamic channel
  allocation are not implemented.
- Pitch Curve support for GM Programs other than 39, RPN-configured Bend
  Range, half-pedaling/damper resonance, nonzero MIDI Port routing, and
  Pitch Curve plus Vibrato LFO remain unsupported or deferred.
- Nonzero Port, unsupported state-changing controllers, unsupported voice
  mappings, FIFO-incompatible overlaps, resource excess, and lossy export
  are diagnosed or rejected according to the existing command contract.

These boundaries are not blockers for MP7 completion. They are explicit
future candidates, not implicit compatibility promises.

## Verification sources and results

Executed for the MP7e.4 review on the Native NixOS x86_64 development host:

- `nix develop -c cargo test --workspace --locked` — passed; this runs the
  MP6/MP7 public-example, MIDI import/export, Sequence curve, Timeline,
  Semantic Edit, Source Cache and Exact Range coverage.
- Focused `project_import_midi` and `project_export_midi` integration suites —
  passed, including all four Import options together, Sustain-exported Gate,
  Linear/Step Amplitude Curve loss, and deterministic Validate/Render paths.
- `nix develop -c cargo fmt --all -- --check` — passed.
- `nix develop -c cargo clippy --workspace --all-targets --locked -- -D warnings`
  — passed.
- `nix develop -c cargo build --workspace --release --locked` — passed.
- `wasm32-unknown-unknown` and `wasm32-wasip1` Workspace checks and Release
  builds — passed; Wasmtime smoke and WASI CLI version execution passed.
- `nix flake check` — passed with one `x86_64-linux` check action; the three
  Darwin/aarch64 systems incompatible with this host were excluded.
- `nix build .#functone --no-link` — passed.
- `benchmarks/ai6b4a/run_canonical_regression.py` — all four AI5f canonical
  WAVs and five Frequency of Blue Stem WAVs matched recorded SHA-256 and
  sizes; Stem Manifest entries matched the corresponding files.
- Workspace discovery/render tests validate and render each discovered public
  Example. MP7-specific integration tests cover Pitch/Formant/Amplitude,
  Attack/Release, repeat/swing, MIDI import/export, cache identity, timeline,
  and Exact Range. Historical MP7 completion records retain the earlier
  per-stage hashes and test details.
- As a direct recorded-hash rerun, the Release CLI rendered the Sine Pitch
  Curve (`4f1ca95c…53b553f`), HarmonicStack Pitch Curve
  (`991dc8ac…d4bb061`), GM Program 39 Pitch Curve
  (`94c53de8…02f958f`), five-vowel Pitch Curve
  (`6aa6103d…ed841446`), FormantSynth Voice Pitch Curve
  (`bc09f5bf…407a75f`), Note Formant Curve
  (`313d9bc4…ed65371`), and Per-note Amplitude Curve
  (`0ac375b0…c509f00`) examples. All seven matched the recorded full SHA-256.
- Markdown relative links, `git diff --check`, and staged diff checks passed.

No additional human listening or independent authoring trial was required by
MP7e.4. No Production change was needed in this integration review.
