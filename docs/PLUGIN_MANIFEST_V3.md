# Plugin Manifest v3

Manifest v3 is the only Manifest accepted by current Plugin discovery,
validation, installation, verification, standalone Instrument testing, and
Project v3 execution. It selects ABI v2 explicitly; Manifest and ABI versions
are independent fields. Manifest v1/v2 and unknown Manifest versions fail
closed. There is no conversion or fallback path.

## Minimal Bundle

A Bundle contains a strict UTF-8 `plugin.json`, the declared WASM module, and
any files explicitly declared by `data_assets`:

```json
{
  "manifest_version": 3,
  "plugin_id": "org.example.instrument",
  "plugin_version": "1.0.0",
  "abi_version": 2,
  "module": "module.wasm",
  "sha256": "<lowercase module SHA-256>",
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
    "guest_memory_bytes": 16777216,
    "max_block_frames": 4096,
    "max_events_per_block": 1024,
    "max_assets_bytes": 0
  },
  "data_assets": []
}
```

The schema is closed (`deny_unknown_fields`); duplicate JSON keys, missing
fields, incorrect types, unsupported ABI or Manifest versions, unsafe Bundle
paths, invalid IDs, invalid port shapes, invalid parameter schemas, and
resource values outside Host ceilings are rejected. The exact executable
shape depends on Plugin kind and declared ports. `plugin inspect` reports
declared features separately from current Host, standalone-test, and Project
v3 execution support; declarations do not grant an unsupported capability.

## Static Data

`data_assets` is required, including for Plugins with no Create data (use an
empty array). Each declaration has a stable `id`, `name`, numeric `kind`,
`media_type`, `format`, `format_version`, `required`, and bounded `max_bytes`;
an optional SHA-256 pins the expected bytes, and a `bundle_file` can identify
an authenticated file beneath the Bundle root. Declaration IDs/names must be
unique, aggregate limits must agree with `resources.max_assets_bytes`, and
all paths are checked without following symlinks.

Required means the Asset must be present, not non-empty. A zero-byte Asset is
valid when its declared limits and SHA-256 (including the SHA-256 of the empty
byte string) match. Missing and present-empty are distinct. Project v3 can
provide declared Assets through inline UTF-8, canonical Base64, authorized
local files, or declared Bundle files. Resolution is bounded and pinned before
Guest Create; the exact validated byte buffer is then used for Create.

## Migration from Manifest v2

Changing only `manifest_version` is not always sufficient: add `data_assets`
and keep all fields valid under the strict v3 schema. Bundles with no static
data use `"data_assets": []`. ABI v2 Guest binaries and their Binary Contract
do not change merely because the Manifest moves from v2 to v3. A Guest rebuild
is required only when its ABI exports, behavior, or code changes. Because the
Manifest hash changes, do not replace an already published Bundle under the
same Plugin ID and version; publish a new Plugin version or ID according to
the distribution policy.

`create_identity_sha256` retains its existing Bundle/Asset meaning. It does
not include all invocation parameters or define complete Render identity.
Those are separate future contracts.

## Validation and Execution Boundaries

- `plugin inspect`, `info`, `list`, and `verify` validate Manifest/Bundle
  integrity without running Guest DSP. `inspect` additionally validates WASM
  module structure when the native Plugin Host is available.
- `plugin test` runs a persistent ABI v2 Instrument only. It cannot resolve
  static data; a Bundle with required Assets is rejected explicitly.
- Project v3 resolves an authorized Bundle and its data, performs bounded
  preflight, then executes using the ABI v2 Production Host.
- Project v2 Plugin nodes are rejected. Project v1/v2 readers remain for
  unrelated legacy operations until AA3c.
- Tiny builds can manage and verify Bundles but cannot execute Guest DSP.

For full parameter, port, resource, and authoring details, see the
[Plugin Authoring Guide](PLUGIN_AUTHORING_GUIDE.md),
[Project v3 static data binding](PD2A_INLINE_DATA_BINDING.md),
and [ABI v2 Binary Contract](PLUGIN_ABI_V2_BINARY_CONTRACT.md). Project-level
wire and render rules are described by the [PD2a inline binding contract](PD2A_INLINE_DATA_BINDING.md),
the [PD2b file binding contract](PD2B_FILE_DATA_BINDING.md), and the current
Project v2 scheduler record retained pending AA3c.
