# Project Format — M5.1

This document records the current Project Data Model and JSON format decisions.
It is extended as individual model areas are designed. It is not a JSON Schema
and does not define the internal structures of graph, sequence, tuning, tempo,
asset, or render-target definitions unless explicitly stated below.

## Root document

The root is a JSON object. The canonical field order is fixed:

1. `format_version`
2. `metadata`
3. `settings`
4. `defaults`
5. `tunings`
6. `tempo_maps`
7. `sequences`
8. `assets`
9. `graphs`
10. `targets`

Input object order is unrestricted. Canonical serialization applies the order
above, omitting empty optional `metadata` and `defaults` and emitting every
named-definition map (including empty maps). These rules build on the common
numeric/normalization policy in DECISIONS.md.

## Root fields

### `format_version`

Required JSON integer. The initial value is `1`; it is first in canonical
output. This is the Project Format version, independent from the Functone,
DSP, Runtime Identity, or Git versions. Compatibility and migration policy
remain undecided.

### `metadata`

Optional object containing only optional string fields `name` and
`description` in the initial format. It describes the Project and has no
rendering or Render Key effect. An empty metadata object is omitted on save.
There are no initial dedicated author, license, tag, or history fields.
Timestamps and saver identity are not generated, and no `project_id`/UUID is
introduced. Repository-level README and LICENSE files may carry project
documentation and license information.

### `settings`

Required object with required integer `sample_rate`, validated against the
existing SampleRate constraints. There is no implicit sample-rate default;
all audio in a Project shares the configured rate. There is no project-wide
channel count or fixed music/render duration. Output range and length belong
to the relevant processing and target semantics.

### `defaults`

Optional object with optional `tuning` and `tempo_map` fields. Each value is a
logical ID reference to the corresponding definition kind and must resolve
with the correct type. Defaults are overridable references, unlike execution
settings. Projects not requiring music time or tuning need not specify them;
missing required values are errors, with no implicit 12-TET or 120 BPM
fallback. An empty defaults object is omitted. Unspecified and explicitly
specified values remain distinct. Resolution precedence beyond the established
Project default / Definition / use-site candidates is future work.

### Named definition maps

`tunings`, `tempo_maps`, `sequences`, `assets`, `graphs`, and `targets` are
objects keyed by their persistent logical ID, with values holding the
corresponding definition. Each map has an independent namespace and follows
the established ID grammar. The key supplies identity; the value does not
repeat the same ID. Canonical output sorts each map by ASCII ID. Map order is
not evaluation order. Input may omit any of these maps; an omitted map means
empty and normalizes to `{}`. Empty maps are emitted in canonical output.

An empty or in-progress Project is valid, including one containing only
reusable definitions and no targets. The canonical empty Project is:

```json
{
  "format_version": 1,
  "settings": {
    "sample_rate": 48000
  },
  "tunings": {},
  "tempo_maps": {},
  "sequences": {},
  "assets": {},
  "graphs": {},
  "targets": {}
}
```

`null` is not interchangeable with an omitted definition map or an empty map.

## Render targets and output metadata

`targets` names render requests; the Project does not require a fixed `master`,
`main`, or Entry Point. A target may ultimately instantiate a graph with
arguments and select a public output, including Audio, Control, or Analysis
outputs. Target internals are not specified. Whether targets instantiate
definitions directly or refer to separate top-level instances, and how
multiple targets share an instance (especially with Impure processing),
remain open.

Project metadata and metadata embedded into an exported audio file are
different. A Project may describe multiple works, source assets, or a library;
its `name` is not automatically an output title. Future target/export settings
may hold Title, Artist, Album, Copyright, Comment, or Genre. Such metadata
must not change DSP Render Keys or AudioHash. Rendering PCM is conceptually
separate from file encoding and metadata chunk writing. WAV RIFF LIST/INFO,
BWF, field coverage, and encoding details are future work.

## Outside the Project root model

Initial Project data excludes rendered audio, persistent render caches,
Render Key inventories, Git history/LFS settings, machine/runtime and device
settings, file watching, Presentation and Workspace state, and external
authoring programs. Presentation, Workspace, Runtime, generated artifacts,
and Project remain distinct responsibilities.

The complete logical model is representable as one JSON document. Future
multi-file storage should distinguish an external manifest from the resolved
logical Project model; no complex external references or I/O mechanism is
introduced into this root. File layout and loading are M5.2 design work.

## JSON Schema policy

A JSON Schema will be provided for structural validation and editor completion
once component definitions are sufficiently specified. It is distinct from
Functone semantic validation, which checks such matters as reference
resolution, cycles, port compatibility, Rational meaning, duplicate keys, and
canonical bytes. The root has no `$schema` field; format selection uses
`format_version`. Editors may associate a schema through external settings.
The complete schema is deferred until component schemas are designed.

## Deferred details

Graph, Sequence, Tuning, Tempo Map, Asset and Render Target internals; defaults
resolution precedence; compatibility/migrations; external manifests; target
sharing; exported-file metadata; and semantic validation diagnostics remain
open. M5.1 is not complete.
