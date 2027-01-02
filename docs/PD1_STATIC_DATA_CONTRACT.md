# PD1 — Plugin Static Data Contract

## Status

PD1 is complete for Manifest, discovery, and direct Host Create validation.
It does not add Project file loading or bindings. Those belong to PD2.

Manifest v3 selects ABI v2 and adds `data_assets`. It is a strict schema with
`deny_unknown_fields`; existing Manifest v1 and v2 schemas are unchanged.
Versioned Bundle discovery reads the bounded version header and dispatches
once to v1, v2, or v3. Unknown versions and schema/hash errors fail closed.
An old Host does not support v3 and is expected to reject it. ABI v2 binary
records and exports remain unchanged.

## Manifest v3 shape

Manifest v3 has the Manifest v2 fields with `manifest_version: 3` and
`abi_version: 2`, plus a required `data_assets` array. `data_assets: []` means
the Plugin has no static data declarations. Example:

```json
{
  "manifest_version": 3,
  "plugin_id": "org.example.fm-instrument",
  "plugin_version": "1.0.0",
  "abi_version": 2,
  "module": "module.wasm",
  "sha256": "<64 lowercase module digest hex digits>",
  "kind": "instrument",
  "events": ["note_on", "note_off", "reset"],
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
    "max_block_frames": 1024,
    "max_events_per_block": 1024,
    "max_assets_bytes": 1048576
  },
  "data_assets": [{
    "id": "patch",
    "name": "Balanced Patch",
    "kind": 1,
    "media_type": "application/octet-stream",
    "format": "fm_patch",
    "format_version": 1,
    "required": true,
    "max_bytes": 1048576,
    "sha256": "<optional 64 hex digits for raw payload bytes>"
  }]
}
```

Each declaration has exactly these fields:

| Field | Contract |
|---|---|
| `id` | Stable lowercase ASCII ID, 1–64 bytes; unique in the Manifest and Create set. |
| `name` | Display name, 1–128 UTF-8 bytes, trimmed, no control characters; unique in the Manifest. |
| `kind` | Positive numeric `u32`, passed unchanged as ABI Asset kind. Equal kinds may appear on multiple declarations. |
| `media_type` | ASCII `type/subtype` token, at most 127 bytes. Descriptive only to Host. |
| `format` | Stable lowercase ASCII format ID, 1–64 bytes. Descriptive only to Host. |
| `format_version` | Positive `u32`; interpretation belongs to Guest. |
| `required` | Whether Create must receive this ID. |
| `max_bytes` | Per-asset byte ceiling, including zero. |
| `sha256` | Optional 64-hex expected digest of the exact payload bytes. |

At most 64 declarations are accepted. Checked sum of all declared `max_bytes`
must fit `resources.max_assets_bytes`. The existing Manifest/Host aggregate
limit remains at most 16 MiB. Manifest size remains at most 64 KiB. Duplicate
IDs/names, invalid identifiers, invalid digest text, zero kind/version,
unknown fields, and resource overflow fail validation. Duplicate numeric
kinds are intentionally allowed: `kind` is a category, while `id` identifies
the payload.

## Create Asset matching and validation

Before Guest Create, Host checks:

1. Asset count is at most 64 and IDs are unique valid IDs.
2. Every required declared ID exists; every supplied ID is declared.
3. Supplied numeric kind equals the declaration's kind.
4. Each payload is at most its declaration's `max_bytes`.
5. Checked aggregate payload bytes fit both `resources.max_assets_bytes` and
   the existing 16 MiB ABI limit.
6. If an expected digest exists, Host-computed SHA-256 matches it.

Empty payloads are permitted if the declaration permits zero bytes and the
optional expected digest matches. Missing Optional data is permitted. Extra
undeclared data is rejected. Invalid sets fail before any Guest Create call,
so Create Fuel is not consumed and no Guest Instance is created.

The Host cannot validate a payload's media type or format without interpreting
Plugin-specific data, and the existing `InstrumentAssetV2` direct API and ABI
Descriptor do not carry a second media/format value. The declaration binds a
format contract to the stable ID; Guest must parse/validate that format during
Create. PD2 must preserve that declared metadata when resolving a future
source/binding and must not infer a format from an extension alone.

## ABI v2 compatibility and lifetime

The wire is unchanged:

- Create Request: 64 bytes, `asset_table_ptr` offset 48, `asset_count` offset
  52.
- Asset Descriptor: 32 bytes, with ID span, raw SHA-256 span, data span,
  numeric kind, and zero flags.
- No new Guest export, no chunked upload, and no ABI v3.

Host computes the descriptor digest from bytes, writes a bounded temporary
Guest allocation, then calls the existing Create export under the existing
Create Fuel and cumulative budgets. Temporary upload memory can be reclaimed
after Create returns. The Guest may read bytes only during that call unless it
copies retained state into its own bounded memory. The SDK's existing v2
`decode_create_request` returns Create-lifetime Asset views into Guest Memory;
it does not require a new decoder. Guest must not retain a borrowed view after
Create. Changed bytes require a fresh Create/Instance.

Guest Create still uses the existing nonzero-handle/zero-failure contract.
Host validation errors are distinct from Guest Create failure or Trap. The
Host does not invent a Guest-side explanation. Existing poisoned-Instance,
Fuel, Memory, and failure-atomic output behavior is reused.

`PluginRuntime::instantiate_instrument_v3`, its layout-aware variant, and
`instantiate_audio_v3` variants validate the declarations before delegating
to the existing ABI v2 Runtime. Module bytes are not copied into a second
runtime representation. No Project renderer path calls these v3 methods yet.

## Discovery and executability

- `plugin inspect BUNDLE --json` includes the v3 declaration array and checks
  Module structure without Guest DSP.
- Installed/registered `plugin info ID --json` includes v3 declarations.
- `plugin verify` and `plugin list` recognize v3 and verify identity/hashes;
  verification is not an execution test.
- Plugin Manager install/list/info/verify accepts valid v3 Bundles.
- Direct ABI v2 Host API can validate and transfer a supplied Create Asset
  set.
- Project v2 and standalone `plugin test` have no v3 data resolver/binding and
  reject or report unsupported use. PD2 supplies that later binding contract.

## PD2 handoff

PD2 must define explicit, bounded Host-side data authorization and resolution;
no arbitrary Project path is passed to Guest. It must preserve ID, name,
kind, media type, format/version, requiredness, limits, and expected hash;
reject traversal/symlink escape; compute content identity independent of
absolute paths; include declarations and resolved content hashes in
deterministic identity; account for bytes and Fuel; and fail atomically before
or during Create. Project schema versioning must be explicit rather than
adding unknown fields to strict Project v2. License/redistribution policy is
user-owned and is not replaced by a content hash.
