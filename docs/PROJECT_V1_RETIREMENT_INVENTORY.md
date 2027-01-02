# Project v1 Retirement Inventory

AA3c.2 completed Project v1 retirement. No current Engine Project v1 Reader or Runtime remains. This inventory records actual disposition and separates retired CLI coupling from reusable libraries.

| Area | AA3c.2 disposition | Reuse boundary |
|---|---|---|
| Legacy Project v1 JSON reader and semantic validation | Removed | Project v3 parses directly; malformed/retired input fails closed |
| Legacy `render` and sequence/voice graph dispatch | Removed from CLI Engine | DSP, math, and Sequence libraries remain in their crates |
| Beat/Tempo Map, Note, Track/Arrangement/MIDI authoring operations | Move to SDK or retire from Engine CLI | Engine lowering target remains integer-frame Project v3 |
| Built-in/GM/SF2 `plugin_source` path | Already removed in AA3a; remaining old Project uses are retirement candidates | External Plugin ownership; no ABI v1 runtime |
| Project `info`, `inspect`, `references`, `edit`, `timeline`, MIDI import/export | Legacy CLI commands removed | Current Project v3 render/validate remain; generic library assets retained |
| Sequence Renderer and Voice Graph runtime | Remove Project-v1-specific invocation | Retain generic sequence, math, MIDI, and DSP libraries only when independent users remain |
| Persistent Sequence Renderer cache | Remove old Project key/integration if no current v3 consumer | Keep generic cache/hash infrastructure only when still used |
| Examples, operation descriptors, presets, init flows, schema discovery | Reclassify; remove v1-only authoring promises | Preserve useful standalone utilities, not a hidden v1 Engine Project path |
| AI5f legacy canonical fixtures | Do not relabel as passing v3 coverage | Historical revision reproduces them; v3 suite is separate |
| `functone-project` M5.1 model/parser facilities | Retained | Public portable models and math/time/MIDI/DSP libraries remain; only Reader/runtime entry points were removed |

AA3c.2 inspected direct dependencies before removal. Old behavior is reproducible from historical Git revisions; preserved numeric
contracts for independently retained DSP continue to receive tests. The
accepted loss of built-in instruments, GM selection, beat-based Project
authoring, and legacy MIDI Project commands is not to be hidden by silence,
fallback audio, or a rewritten canonical baseline.
