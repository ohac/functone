# Plugin Manifest v2 — CY7c.2a Host Contract

Manifest v2 selects ABI v2 explicitly. `validate_bundle` remains the strict v1
entry point; `validate_bundle_v2` is a separate parser and checks the exact
Manifest version, ABI version, required fields, duplicate JSON keys, IDs,
parameter schemas, module path, module SHA-256, file type, symlink status, and
the 64 KiB Manifest / 32 MiB Module limits. Unknown fields fail closed.

```json
{
  "manifest_version": 2,
  "plugin_id": "org.example.stateful-resonator",
  "plugin_version": "1.0.0",
  "abi_version": 2,
  "module": "module.wasm",
  "sha256": "<64 lowercase hex digits>",
  "kind": "instrument",
  "events": ["note_on", "note_off", "strike", "choke", "reset"],
  "audio": {
    "inputs": [],
    "outputs": [{
      "id": "audio",
      "channel_count": 1,
      "channel_layout": "mono",
      "sample_format": "q4_28_planar_i32_le"
    }]
  },
  "parameters": [],
  "queries": [],
  "resources": {
    "guest_memory_bytes": 67108864,
    "max_block_frames": 4096,
    "max_events_per_block": 1024,
    "max_assets_bytes": 0
  }
}
```

`kind` accepts `instrument`, `effect`, or `resonator` in the schema. The
Production Host executes Instruments with no Audio Input and one Mono Q4.28
output, plus Effects and Resonators with exactly one Mono Q4.28 input and one
Mono Q4.28 output. Input and output use distinct planar i32 spans. Host input
is copied without PCM conversion, and input/output frame counts must match.
Stereo, multiple audio ports, sidechain and in-place processing remain
unsupported and are rejected by the runtime. `events` and `queries` are
capability declarations. A Guest export is not considered usable unless the
Manifest declaration and required typed export both validate.

For the first Audio Input Host integration and its bounded synthetic Guest,
see [CY7c.5a](CY7C5A_COMPLETION.md). Project v2 audio graph routing is not
part of this Manifest/Host capability milestone.

Static parameters are passed only during Create and are encoded with the
existing typed parameter-table contract. `InstrumentAssetV2` values are
copied into a bounded temporary Guest allocation for Create; IDs must be
unique safe ASCII identifiers, each asset's SHA-256 is computed by the Host,
and aggregate bytes must fit both the Manifest declaration and the ABI's
16 MiB ceiling. The Guest must copy any asset it retains before Create
returns. The Host offers no filesystem, path, network, WASI, clock, or random
service.

Module compilation is render-local and uses the existing bounded Engine /
Module cache. The key includes the verified Module and Manifest hashes, ABI
version, and Host Engine fingerprint; every Bundle is revalidated before
cache lookup. Each Instrument gets a separate Store, Memory, allocator state,
and DSP state. The v1 single-active-instance rule is unchanged.
