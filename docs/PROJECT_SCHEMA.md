# Supported Project Schema Discovery

AI1b exposes three self-contained JSON Schema Draft 2020-12 documents from the
installed native CLI:

```sh
functone schema list --json
functone schema project > project.schema.json
functone schema graph > graph.schema.json
functone schema sequence > sequence.schema.json
```

The Project schema describes Project Format v1 structures currently accepted
by the Early CLI: metadata/settings, tunings, tempo maps, sequences, optional
audio assets, Graphs, primitive Nodes, Sequence Renderers, Sample Renderers,
Notes, bindings, and outputs. Operation IDs and Parameter names/types are
derived from the AI1a CLI Operation Descriptors. Descriptor annotations retain
binding forms and parameter constraints; the schema uses a shared binding
shape and does not express every context-specific constraint.

The Project crate Reader and native CLI acceptance paths remain explicit and
are the source of truth. Schema conformance means the document has a supported
structural shape; it does not prove that identifiers resolve, the Graph is
acyclic, a binding is valid in its context, a referenced WAV exists or matches
its hash, Preflight resources fit, or DSP rendering succeeds. Run
`functone validate` before rendering.

`effect_preset.preset_id` remains a string rather than a closed Schema enum;
the current catalog is obtained from `functone presets list --kind effect
--json`. It includes the MP11d fixed modulation presets
`modulated_delay_chorus`, `modulated_delay_vibrato`,
`modulated_delay_flanger`, `stereo_chorus_subtle`, `stereo_chorus_deep`,
`tremolo_classic`, and `auto_pan_slow`. Their parameter values are exposed by
`functone presets info effect:<id> --json`; to change those values, replace
the preset Operation with the corresponding explicit Processing Operation.

The explicit `wah`, `auto_wah`, and `lfo_wah` Processing Operations are also
available. Manual `wah.position` accepts a constant or node output from a
frame-domain `control_source` curve/sample in the current Early CLI subset;
the Control's values must stay in `[0, 1]`.

The current Early CLI also exposes the existing `waveshaper` and `distortion`
DSP as explicit Processing Operations. `waveshaper` uses `kind`, `drive`, and
`mix`; `distortion` adds `tone` and `oversample_factor`. Their closed value
ranges and resource checks are described by the current Operation Discovery
and `docs/OPERATION_CATALOG.md`.

The Schema is intentionally broader than some selected CLI paths. For example,
the Graph schema describes the composition Graph shape, while the Graph-only
Reader rejects non-empty Sequence/Asset sections; Sequence render paths require
their specific renderer/voice arrangement and shared single tuning/tempo map.
These semantic restrictions are checked by the selected Early CLI Reader and
Preflight, not represented as a complete Project Format Schema. JSON Schema
`default` annotations (where present in Operation Descriptor metadata) do not
insert omitted values.

The supported schema is an offline authoring aid, not the complete M5.1 Project
Format, a complete Serializer/Reader contract, or a guarantee of future
backward compatibility beyond its stated version.

MP7c.4b adds `formant_synth` to the currently discovered Operation set. Its
`keyframes` parameter schema is an array of typed keyframe objects: each
keyframe uses decimal-string `at_frame` and a bounded Formant array, whose
items have numeric `frequency_hz`, `bandwidth_hz`, and `amplitude`. The Schema
captures the object shape and structural array bounds; frame-zero ordering,
strict positions, shared Formant count, Nyquist, DSP ranges, and the
`formant_frames` budget remain semantic Preflight checks. Use the runnable
[`configurable_formant_synth.json` example](../examples/authoring/configurable_formant_synth.json)
and `functone schema project` from the current CLI to inspect the generated
shape.

MP7c.4c adds an optional Sequence Note `formant_curve`. Each point has a
rational `at_gate_fraction` in `[0,1]` and 1–32 Formant objects with the same
`frequency_hz`, `bandwidth_hz`, and `amplitude` fields used by FormantSynth
keyframes. The first fraction is zero; fractions increase strictly and must
remain distinct after ties-to-even conversion against the expanded Note Gate
in frames. All snapshots on one Note have the same Formant count. The Note
curve replaces the Voice Graph's keyframes for its unique `formant_synth`
source; without a Note curve, Voice-local keyframes are inherited. Validation
checks that the Voice Graph has exactly one such source, validates the
effective snapshots, and includes their Formant count in `formant_frames`.
The final snapshot is held through Release. See
[`formant_synth_note_formant_curves.json`](../examples/authoring/formant_synth_note_formant_curves.json)
and the [MP7c.4c completion record](MP7C4C_COMPLETION.md).

MP7e.2 extends Note `pitch_curve` points with optional `interpolation` values
`linear` and `step`. Omission retains the existing linear behavior. The value
on a point controls the interval up to the next point; the final ratio remains
held through Release. The Project Reader, timeline and generated Project
Schema expose the same enum. See the
[MIDI Pitch Bend import guide](MIDI_IMPORT.md) and
[MP7e.2 completion record](MP7E2_COMPLETION.md).

MP7d adds optional Note `amplitude_curve` points with the same rational
`at_gate_fraction` bounds and ordering, a nonnegative numeric `gain`, and a
1–256 point structural bound. MP7e.3 adds optional point `interpolation` with
`linear` and `step` values; omission is `linear`, and a point's choice applies
through the interval to the next point. The final gain remains held through
Release. Finite-number validation, strict fractions, ties-to-even frame
mapping, collisions, and render-resource accounting are checked by the
Project Reader and Preflight. See the
[`per_note_amplitude_curve.json` example](../examples/authoring/per_note_amplitude_curve.json)
and the [MP7d completion record](MP7D_COMPLETION.md), plus the
[MP7e.3 completion record](MP7E3_COMPLETION.md) for MIDI import.

AI1b verification used `check-jsonschema` 0.40.0 as an independent Draft
2020-12 validator. It checked all three schema documents against the
metaschema, the eight public examples, the three `init` templates, the Afterglow
trial, and the MP5 32-bar Jazz fixture. Negative documents with missing
required settings, an unsupported format version, an invalid Pitch discriminator,
out-of-range Pan, an unsupported Operation, or an invalid Binding shape were
rejected. Each public example was also passed through the actual CLI
`validate` and `render` paths. These tests establish the documented boundary;
they do not make Schema the semantic Validator.

The same verification render preserved the established WAV SHA-256 values:
the 32-bar Jazz fixture is
`4f84198c26700403da0e654e787327372d0ff4968e82f800ed06a25fe0b47fb3`, and the
Afterglow trial is
`dfc3a6a3c0a58f2548eca11e4f2f06e4fcb2c1f3e47249a07fe5c061d01ca600`.

AI1c reused the same independent Validator and unchanged Project Schema. It
accepted the new `examples/ai1c_trials/frequency_of_blue.json`, all eight
CLI-discovered complete Projects, Afterglow and the 32-bar Jazz fixture. It
also accepted 217 complete Project wrappers containing, one at a time, every
AI1a Operation example (19) and Preset example (198). Existing AI1a Rust tests
separately send those node fragments through actual Early CLI Preflight. This
adds structural coverage without treating a fragment as a complete Project
or conflating Schema with semantic validation. AI1b's existing negative tests
and metaschema checks were reused; AI1c did not alter the Schema or Reader.
