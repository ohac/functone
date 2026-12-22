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

From the Engine Repository root, validate and render with:

```sh
functone validate examples/authoring/gm_electric_piano_envelope.json --json
functone render examples/authoring/gm_electric_piano_envelope.json \
  --stats --json -o /tmp/gm-electric-piano.wav
functone analyze /tmp/gm-electric-piano.wav --json
```
