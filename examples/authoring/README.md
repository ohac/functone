# Authoring Examples

These complete Project v1 files are repository examples and are not
necessarily embedded in the CLI's `functone examples list` catalog.

- [`gm_electric_piano_envelope.json`](gm_electric_piano_envelope.json): a
  short 48 kHz GM Electric Piano example with an explicit paired Voice
  Attack/Release Envelope. See the [AI Authoring Guide](../../docs/AI_AUTHORING_GUIDE.md)
for setup notes and limits.
- [`gm_percussion_per_note_envelope.json`](gm_percussion_per_note_envelope.json):
  repeated GM percussion showing inherited values, Attack-only, Release-only,
  and combined per-Note overrides through Instance, Repeat, and Swing.
- [`gm_guitar_model_versions.json`](gm_guitar_model_versions.json): paired
  legacy/version 2 guitar rendering for explicit model selection.
- [`gm_selected_instrument_models.json`](gm_selected_instrument_models.json):
  a short stereo arrangement pairing nylon/steel/muted guitar and acoustic/
  finger/pick bass version 2 models. Compare a version 1 by editing one
  `model_version` value at a time; no instrument-wide level matching is
  implied. See the [MP10c measurements](../../benchmarks/mp10c/README.md).
- [`small_ensemble_jazz_recipe_integration.json`](small_ensemble_jazz_recipe_integration.json):
  an original small-ensemble jazz example using Program 27 v2, Program 5,
  Program 34 v2, and GM percussion. It separates four Sequence Renderers
  from editable downstream instrument chains and a shared Stereo FDN room.
  Its sibling Stem request lists four instrument taps plus pre/post-room taps.
  Recreate both files with
  [`create_integration_example.py`](../../benchmarks/mp10e/create_integration_example.py);
  the generator reads the seven MP10d recipe Projects, so editing and
  regenerating that source pair overwrites these two outputs. Render the
  Project with `large`: its `standard` Preflight stops at the
  `intermediate_channel_frames` limit. See the [MP10e completion record](../../docs/MP10E_COMPLETION.md)
  for validation, cache, exact-range, and output-hash checks.
- [MP11d modulation recipes](instrument_effect_recipes/modulation/): three
  generated, independent Project examples for Clean Chorus Guitar, Vintage
  Electric Piano, and Floating Electric Piano. Regenerate only these files
  with `benchmarks/mp11d/create_modulation_recipes.py`; details and measured
  settings are in the [Instrument Effect Recipes guide](../../docs/INSTRUMENT_EFFECT_RECIPES.md).

From the Engine Repository root, validate and render with:

```sh
functone validate examples/authoring/gm_electric_piano_envelope.json --json
functone render examples/authoring/gm_electric_piano_envelope.json \
  --stats --json -o /tmp/gm-electric-piano.wav
functone analyze /tmp/gm-electric-piano.wav --json
```
