# PD2a — Project v3 Inline Static Data

Project Format v3 binds small, immutable Create-time data to Plugin Nodes. It
reuses the Manifest v3 declarations and unchanged ABI v2 Create Asset Table.
Project v1/v2 remain strict and unchanged; Manifest, Project, and ABI version
numbers are independent.

## Binding schema

Project v3 contains the Project v2 graph fields and an optional top-level
`data_bindings` array. A binding is strict and accepts no unknown fields:

```json
{
  "node_id": "fm",
  "asset_id": "patch",
  "encoding": "utf8",
  "payload": "operators=4;ratio=2.0",
  "sha256": "optional SHA-256 of the decoded bytes"
}
```

`encoding` is `utf8` or `base64`. UTF-8 payloads are passed as their exact
UTF-8 bytes. Base64 uses strict canonical RFC 4648 alphabet and padding. JSON
objects are not accepted as payloads: the Host never canonicalizes, parses, or
serializes plugin-specific data. For binary data use Base64. The optional hash
is lowercase or uppercase hexadecimal SHA-256 over the decoded bytes. Empty
UTF-8 and Base64 payloads are valid when their Manifest declaration allows
zero bytes. Required means that the binding exists; a present empty Asset is
distinct from a missing Asset.

The Plugin Node and `asset_id` must match a Manifest v3 `data_assets` entry.
Numeric kind, media type, format, format version, required status and byte
limits come only from the Manifest. A Project cannot override them. Duplicate
Node/asset pairs, undeclared IDs, hash mismatch, and missing required
declarations are rejected before Guest Create. See the
[PD2b file binding contract](PD2B_FILE_DATA_BINDING.md) for file sources.

## Bounds and resolution order

The Project JSON remains limited to 16 MiB. Inline encoded payloads are capped
at 12 MiB, binding count at 64, and decoded aggregate bytes at the existing
ABI v2 16 MiB maximum. A conservative checked reservation accounts for the
encoded input plus three decoded-data copies used by the parsed Project,
Create asset table, and Host transfer path; this transient total may not exceed
64 MiB.
Manifest `max_assets_bytes`, per-asset `max_bytes`, and the ABI v2 Asset count
limit (64) also apply. Base64 decoded size is checked before allocation.

The Host validates Project JSON, resolves and authenticates the bundle,
validates Manifest v3 declarations, decodes bounded data, checks the complete
required/extra/duplicate/kind/size/hash set, and performs Resource Preflight
before Guest Create. Project Validate checks module structure and data
declarations but never executes Guest DSP.

The same validated Project model and Scheduler serve Full Render, Node Output,
Stem Render, and Exact Range. Exact Range reconstructs state from frame zero.
Data is fixed for an Instance and cannot be hot-reloaded. Stereo and
Effect/Resonator Nodes use the same binding path and retain their existing
Manifest port negotiation and Graph rules.

## Identity

For a Manifest v3 Node, render metadata reports `create_identity_sha256`. It
hashes Manifest SHA-256, Module SHA-256, and the sorted supplied Asset IDs,
numeric kinds, and decoded-byte SHA-256 values. It is distinct from the WAV
SHA-256. There is no persistent render cache for this Impure Plugin path.

## Example migration

To migrate a v2 project, preserve its graph and settings, change only
`format_version` from `2` to `3`, then add `data_bindings`. The complete
synthetic FM example is `examples/pd2a/fm-inline-data.json`. Its all-zero
Module hash is a deliberate placeholder: replace it with the verified Module
SHA-256 from the installed ABI v2 bundle. That bundle must declare a required
`patch` Data entry with a compatible `text/plain` / `fm_patch` contract. The
example uses a small UTF-8 FM Patch string, passed to Guest Create byte-for-byte.

The short binding-only form is:

```json
{
  "format_version": 3,
  "data_bindings": [
    {"node_id":"fm", "asset_id":"patch", "encoding":"utf8",
     "payload":"operators=4;ratio=2.0"},
    {"node_id":"sampler", "asset_id":"pcm", "encoding":"base64",
     "payload":"AAECAwQ="}
  ]
}
```

PD2a inline source forms remain valid in PD2b. File sources are additive and
do not change inline payload bytes or the ABI v2 Create Asset layout.
