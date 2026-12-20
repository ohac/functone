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

From the Engine Repository root, validate and render with:

```sh
functone validate examples/authoring/gm_electric_piano_envelope.json --json
functone render examples/authoring/gm_electric_piano_envelope.json \
  --stats --json -o /tmp/gm-electric-piano.wav
functone analyze /tmp/gm-electric-piano.wav --json
```
