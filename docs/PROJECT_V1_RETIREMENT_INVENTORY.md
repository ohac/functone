# Project v1 Retirement Inventory

Project v1 is retained temporarily through AA3c.1. AA3c.2 owns its removal;
this inventory distinguishes wire-format coupling from reusable libraries.

| Area | AA3c.2 disposition | Reuse boundary |
|---|---|---|
| Legacy Project v1 JSON reader and semantic validation | Remove | Do not use as fallback for v3 or malformed input |
| Legacy `render` and sequence/voice graph dispatch | Remove from current Engine CLI | Preserve independently useful DSP/math/sequence implementations where feasible |
| Beat/Tempo Map, Note, Track/Arrangement/MIDI authoring operations | Move to SDK or retire from Engine CLI | Engine lowering target remains integer-frame Project v3 |
| Built-in/GM/SF2 `plugin_source` path | Already removed in AA3a; remaining old Project uses are retirement candidates | External Plugin ownership; no ABI v1 runtime |
| Project `info`, `inspect`, `references`, `edit`, `timeline`, MIDI import/export | Audit and remove legacy Project coupling | AA3d may retain standalone library utilities or externalize CLI interfaces |
| Sequence Renderer and Voice Graph runtime | Remove Project-v1-specific invocation | Retain generic sequence, math, MIDI, and DSP libraries only when independent users remain |
| Persistent Sequence Renderer cache | Remove old Project key/integration if no current v3 consumer | Keep generic cache/hash infrastructure only when still used |
| Examples, operation descriptors, presets, init flows, schema discovery | Reclassify; remove v1-only authoring promises | Preserve useful standalone utilities, not a hidden v1 Engine Project path |
| AI5f legacy canonical fixtures | Do not relabel as passing v3 coverage | Historical revision reproduces them; v3 suite is separate |
| `functone-project` M5.1 model/parser facilities | Review public dependency and actual users | Portable library APIs are not removed solely because they are not the v3 CLI model |

AA3c.2 must inspect direct dependencies before deleting a crate or module.
Old behavior is reproducible from AA2c/AA3b history; preserved numeric
contracts for independently retained DSP continue to receive tests. The
accepted loss of built-in instruments, GM selection, beat-based Project
authoring, and legacy MIDI Project commands is not to be hidden by silence,
fallback audio, or a rewritten canonical baseline.
