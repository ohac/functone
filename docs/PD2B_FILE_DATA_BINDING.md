# PD2b — Project v3 File Static Data Binding

Project v3 keeps the PD2a inline `utf8` and `base64` forms and adds two
explicit file sources. The Project, Manifest, and ABI versions remain
independent. No ABI v2 record or Guest export changed.

## Binding forms

Each Project binding selects one Manifest v3 `asset_id` for one Plugin Node.
Exactly one source representation is allowed:

```json
{"node_id":"fm","asset_id":"patch","encoding":"utf8","payload":"operators=4;ratio=2.0"}
```

```json
{"node_id":"fm","asset_id":"patch","source":{"type":"local_file","path":"patches/fm.bin"},"sha256":"<optional raw-byte SHA-256>"}
```

```json
{"node_id":"fm","asset_id":"patch","source":{"type":"bundle_file","path":"data/fm.bin"}}
```

`sha256` on a Project binding is optional for local/inline data and, when
present, is checked against the resolved bytes. Bundle-file declarations in
the Manifest require their own SHA-256 pin. A Bundle binding path must exactly
match that declaration. Manifest values remain authoritative for numeric kind,
media type, format, required status, and byte limits.

Empty content is supported. Required means a binding must be present. A
present zero-byte binding is valid when `max_bytes` and aggregate limits allow
zero and its optional hash matches the empty-byte digest.

## Authorization and file resolution

Local file access is granted only by explicitly passing
`--plugin-data-root DIR` to `project validate`, `project render`, or
`stems render`. The Project supplies a portable relative path under that root;
it cannot name an absolute path, traverse with `..`, use a network URL, or
select a device, directory, FIFO, or socket. On Unix, each component is opened
relative to a directory descriptor with no-follow semantics, and the final
descriptor must be a regular file. Non-Unix builds currently reject this file
resolution path rather than using a weaker fallback.

Declared Bundle data is rooted at the already selected and authenticated
Bundle. Manifest paths receive the same relative-path checks and no-follow
open. Plugin Manager install copies declared data into staging, verifies the
staged file hash, and only then publishes the Bundle. Explicit, installed, and
PM5-resolved Bundles share the same validation rules.

Files are bounded by declared `max_bytes`, remaining Manifest aggregate bytes,
the 16 MiB ABI v2 aggregate, and the Host transient-memory budget. The reader
uses a bounded read and checks metadata before/after reading. The exact bytes
that passed validation are then retained in Host memory and sent to Guest
Create; Render does not reopen the path. This pins the Create input for that
operation. Metadata checks can detect ordinary concurrent size/mtime changes,
but cannot provide a filesystem snapshot against every possible concurrent
same-size rewrite. A supplied Project hash or required Bundle hash detects a
content mismatch; the Host always computes the resolved content hash for
Create identity.

The content identity hashes Manifest SHA-256, Module SHA-256, and sorted Asset
IDs, numeric kinds, and decoded-byte SHA-256 values. It does not include path,
mtime, or source kind. Identical inline/local/Bundle bytes therefore produce
the same Create identity for the same Bundle; different bytes change it.
Content hashes are integrity identifiers, not license grants.

## Render and validation behavior

Validate resolves and checks files, Bundle declarations, hashes, and resource
reservations without calling Guest DSP. Full, Repeat, Node, Stem, and Exact
Range all use the same pre-resolved immutable Asset bytes. Exact Range still
reconstructs state from frame zero. Every Create gets its own normal ABI v2
Asset table and Guest-owned copy lifetime; no data upload or new ABI record was
added.

When resolution or Create fails, the render fails and does not publish a
partial WAV or replace an existing output. Diagnostics name the Node/Asset
and failure class but do not print file contents. File ownership and license
permissions remain the user's responsibility. Functone does not copy a
Project-local file into a public repository or cache.

## Synthetic example

`examples/pd2b/project_v3_local_file.json` and its small text patch demonstrate
the Project-side shape. The module digest is deliberately zero-filled and the
Plugin ID names a contract example, so supply a synthetic Manifest v3 Bundle
that declares the `patch` text asset and replace that digest with the Bundle's
Module hash. The regression test creates such a WAT Guest/Manifest Bundle in a
temporary directory and exercises the normal Project Validate/Render/Node/
Exact Range paths with `--plugin-data-root`; generated WASM is not committed.

Equivalent invocation shape:

```sh
functone project validate examples/pd2b/project_v3_local_file.json \
  --plugin-data-root examples/pd2b/data --plugin-bundle \
  org.functone.test.static-data=/tmp/static-data-bundle --json
functone project render examples/pd2b/project_v3_local_file.json \
  --plugin-data-root examples/pd2b/data --plugin-bundle \
  org.functone.test.static-data=/tmp/static-data-bundle -o /tmp/static-data.wav
```

The `/tmp` Bundle is generated by the synthetic integration test and is not a
release artifact. See `PD2B_COMPLETION.md` for the exact validation matrix.
