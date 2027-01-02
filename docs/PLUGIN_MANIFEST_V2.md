# Plugin Manifest v2 — Historical Stateful Host Contract

> Historical design and implementation record. As of AA3b, current Plugin
> Bundles require Manifest v3 with ABI v2. Use
> [Plugin Manifest v3](PLUGIN_MANIFEST_V3.md) for current authoring and
> discovery. This document is retained to explain the original CY7 contract;
> its Manifest v2 Parser/Validator and dual-version behavior have been retired.

Manifest v2 selects ABI v2 explicitly. `validate_bundle` remains the strict v1
entry point; `validate_bundle_v2` is a separate parser and checks the exact
Manifest version, ABI version, required fields, duplicate JSON keys, IDs,
parameter schemas, module path, module SHA-256, file type, symlink status, and
the 64 KiB Manifest / 32 MiB Module limits. Unknown fields fail closed.

Manifest v3 also selects ABI v2, but uses a separate strict schema. It carries
the same v2 Plugin fields plus a required `data_assets` array for static
Create-time blobs. Versioned discovery dispatches v1, v2, and v3 exactly once;
unknown versions fail closed and no schema fallback occurs. Older Hosts do not
support v3 and must reject it. Manifest v1/v2 JSON and the ABI v2 Create wire
layout are unchanged. See the normative [PD1 static data contract](PD1_STATIC_DATA_CONTRACT.md).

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
The CY7c.6c.1 direct Production Host API executes Instruments with no Audio
Input and one explicitly negotiated Mono or Stereo Q4.28 output. Effects and
Resonators require exactly one input and one output with matching Mono or
Stereo L/R layout. There is no upmix, downmix, channel conversion, multiple
port, sidechain, or in-place processing. Existing Host methods continue to
request Mono; callers must use the new layout-aware methods to opt into
Stereo. Create receives the selected channel count/layout, and one persistent
Guest Instance processes all channels and blocks.

Buffers retain the 24-byte ABI descriptor and use planar signed i32 little
endian Q4.28. Channel 0 contains `frame_count` samples followed by channel 1;
the checked byte length is `frames * channels * 4`. Input and output spans are
separate Guest allocations, and input is copied into Guest Memory so Guest
writes cannot mutate Host-owned input. The Host checks the descriptor shape,
alignment, byte count, disjoint spans, and complete Guest Memory bounds before
and after Process. Stereo channel-frames are reported separately from timeline
frames in detailed diagnostics.

CY7c.6c.2 accepts these channel shapes in Project v2 graph validation and its
Scheduler. Audio edges require exact equality of channel count, layout, and
sample format. Stereo Instrument output can feed a Stereo Effect or Resonator,
with both channels handled by one persistent Instance; fan-out does not cause a
source Node to be Processed twice per block. CY7c.6c.3 exposes Stereo roots to
public Full, Node, Stem, and Exact Range rendering. All roots in one Output
must have the same layout; root mixing is per-channel, with i64 accumulation
and one final i32 saturation. PCM16/PCM24 output uses the existing WAV encoder.
Mixed Mono/Stereo Stem operations preserve each Stem's own channel count. The
CLI standalone Instrument test remains Mono-only. Capability JSON separates
direct Host Stereo support, Project v2 Renderer Stereo support, and Standalone
Stereo support. `events` and `queries` remain capability declarations. A Guest
export is not considered usable unless the Manifest declaration and required
typed export both validate.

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

### Parameter `allowed_values`

The shared Parameter Schema used by Manifest v1 and v2 accepts an optional
`allowed_values` array. When omitted, the existing type, range, default, and
string-length rules are unchanged and serialization omits the field. When
present, the array must contain 1–64 unique values of the exact declared
`value_type` (`string`, `i64`, `f64`, or `bool`). JSON `null`, mixed types,
non-finite `f64`, and duplicates are rejected. Each member must also satisfy
the schema's `minimum`, `maximum`, or `max_length`; a declared default must be
one of the allowed values. There is no string/number coercion or approximate
floating-point comparison. A value is valid only when its typed value equals
one of the listed values and satisfies the ordinary constraints.

The 64-entry limit bounds validation and diagnostics. Manifest input remains
subject to the existing 64 KiB limit. `plugin inspect --json` and installed
`plugin info --json` include `allowed_values` only when present. Project
Validate, Project v2 render targets, ABI v1 Source Create, ABI v2 Instrument,
Effect, and Resonator Create, and ABI v2 standalone Instrument Test reject
invalid values before Guest DSP execution. Runtime diagnostics identify the
Parameter, supplied value, and allowed list.

For example, inspection of the string parameter above includes:

```json
{
  "id": "preset",
  "type": "string",
  "required": false,
  "minimum": null,
  "maximum": null,
  "max_length": 24,
  "default": "kit",
  "allowed_values": ["kit", "maple_14x5_5"]
}
```

The v1 `inspect` view calls the type field `type`; `info` and the v2 Manifest
view retain their existing `value_type` spelling. In all cases the new field
is additive and absent when the Manifest omits it.

## Manifest v3 static data declarations

Manifest v3 requires `data_assets`, including an empty array when the Plugin
needs no static data. A declaration has these fields:

```json
{
  "id": "patch",
  "name": "Balanced Patch",
  "kind": 1,
  "media_type": "application/octet-stream",
  "format": "fm_patch",
  "format_version": 1,
  "required": true,
  "max_bytes": 1048576,
  "bundle_file": "data/patch.bin",
  "sha256": "<optional 64-hex digest>"
}
```

IDs and format identifiers use the Host's bounded lowercase ASCII ID syntax.
Names are nonempty trimmed UTF-8, at most 128 bytes, with no control
characters. Media types are bounded ASCII `type/subtype` tokens. Format
versions and kinds are positive `u32`; duplicate IDs and duplicate names are
rejected. Repeated numeric kinds are allowed because kind is a category, not
an identity key. At most 64 declarations are accepted. The checked sum of
`max_bytes` must not exceed `resources.max_assets_bytes`, which remains capped
at 16 MiB. A zero-byte payload is legal when it satisfies the declaration.

`sha256`, when present, is the expected digest of the raw byte payload. When
`bundle_file` is present, `sha256` is mandatory and pins the raw file bytes.
The Bundle path must be a portable relative path with no traversal or symlink
components. The Host always computes the descriptor digest; it checks a
declared expected digest before Guest Create. The Host does not parse a payload
to determine its media type or format. The declaration associates those values
with an ID; the Guest owns format-specific validation. The ABI v2 32-byte
Asset Descriptor has only numeric kind, not media type or format fields.

The Create-time ABI table remains the same 64-byte ABI v2 request and
32-byte Asset Descriptor. `plugin inspect --json` reports `data_assets`;
`plugin info --json` reports the declarations from an installed/registered
v3 Bundle. Inspect, Info, List, and Verify also check every declared Bundle
data file for bounded regular-file access and raw SHA-256 integrity; they do
not run Guest DSP. Project v3 may bind inline data, explicitly authorized local
files, or declared Bundle files. Local files require `--plugin-data-root DIR`
on Validate, Render, or Stems Render. The Host reads each file once before
Create, checks the bounded size and applicable SHA-256, then passes those
pinned bytes through the unchanged ABI v2 Create Asset table. Standalone
`plugin test` still does not accept Project data bindings. Direct Host API
Create can validate and pass a caller-supplied Asset set.

## Discovery and inspection

The Native CLI's inspect, installed info/verify, and list paths read the
bounded regular `plugin.json` file, decode the required integer
`manifest_version`, and dispatch once to the matching strict v1, v2, or v3
validator. Unknown, missing, mistyped, or duplicate version fields fail
closed. A v2 parse or hash failure never retries as v1, and vice versa.
Validation checks Bundle and Module hashes; v3 CLI discovery also verifies
declared data files. None of these commands executes Guest DSP.

`plugin inspect --json` presents the Manifest's declared ports, event/query
capabilities, parameters, and resource requirements along with a separate
`host_executability` report. ABI v2 Production Host and Project v2 currently
support an Instrument with no input and one Mono or `stereo_lr` output, and an
Effect/Resonator with one input and one output whose Mono or `stereo_lr`
layouts match. Port shape, event capability, and runtime availability are
reported separately. Unsupported external audio input, sidechain, multi-port,
and fan-in shapes remain unavailable. ABI v2 standalone `plugin test` accepts
Mono Instrument Bundles only; Stereo standalone execution and Effect/Resonator
standalone execution are not supported. The ABI v1 Source test remains
unchanged.
