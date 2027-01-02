# Plugin Structured Data ABI — Preflight

## Status and recommendation

This is a design preflight only. No ABI, Manifest, Project Format, or
Production Host code changes are made here.

Recommend a staged **PD1/PD2** approach. Reuse the existing ABI v2 Create-time
Asset Descriptor and Host-side byte transfer rather than adding an upload
export or ABI v3 now. First define an explicit Manifest data declaration and a
strict Project/Host binding model. The current Create table already carries
an ID, digest, kind, and bounded bytes; what is missing is a complete
declaration and a Project path from authorized data to that table.

Because current Manifest v2 is strict (`deny_unknown_fields` behavior), do
not add new fields to v2 and imply old Host compatibility. Prefer a new
Manifest version for the declarations while keeping ABI version 2 and its
existing Create binary layout, or explicitly negotiate an additive schema
version before accepting such fields. Old hosts should reject the new
Manifest version clearly; existing v1/v2 Bundles remain unchanged.

## Existing mechanisms

- Static Create Parameters are typed `f64`, `i64`, `bool`, or UTF-8 string.
  The Host/SDK limit is 64 entries; strings are bounded to 4096 bytes. These
  are appropriate for scalar controls and small enumerations, not arbitrary
  patch/audio payloads.
- ABI v2 Create Request is a fixed 64-byte little-endian record. Its existing
  asset-table pointer/count fields are at offsets 48/52. The 32-byte Asset
  Descriptor contains ID pointer/length, SHA-256 pointer/length, data
  pointer/length, numeric `asset_kind`, and flags.
- The Host API accepts `InstrumentAssetV2 { id, kind, bytes }`, validates
  unique safe IDs, count and total bytes, computes SHA-256, and copies the
  table/data to bounded temporary Guest memory for Create. It frees temporary
  upload memory after the call. A Guest retaining data must copy or parse it
  during Create. There is no filesystem, network, WASI, or path access in the
  Guest.
- The shared Resource limit currently permits at most 16 MiB of Create Asset
  bytes, and the Host limits one Create request to at most 64 assets. The
  Manifest has `max_assets_bytes`; it does not currently enumerate names,
  media types, formats, requiredness, per-asset bounds, or expected hashes.
- The SDK `decode_create_request` returns memory-borrowed Asset views with ID,
  hash, and a range into the supplied Guest memory slice, and checks unique
  IDs and aggregate size.
- Project v2 currently builds Create with an empty Asset list. It has no
  static file binding or resolver. A Manifest's nonzero asset allowance is
  not a Project data-loading feature.
- The wire contract calls `asset_kind` a Manifest-defined closed enum, but the
  current Manifest does not define that enum. This is a schema/contract gap to
  resolve in PD1; numeric kinds must not be silently interpreted by the Host.

## Candidate comparison

| Candidate | Advantages | Risks / cost | Assessment |
|---|---|---|---|
| A. Reuse and declare current Asset ABI | No Create layout or export change; one-shot immutable data naturally matches Create; existing bounds/hash/SDK support. | Must define per-asset schema, Project binding, host resolution, identity and license policy. Current Manifest v2 cannot accept fields compatibly because it is strict. | Preferred foundation. Use a new Manifest schema version or explicit version negotiation for declarations. |
| B. Named Data Blob in Create | Clear author-facing names; could expose a typed SDK wrapper around current descriptor. | The binary ABI already does this in substance. New records without new semantics duplicate it. | Treat as the SDK/schema layer over A, not a separate ABI mechanism. |
| C. Separate Data Upload Export | Could support chunked/large uploads after Create and avoid a huge single Create request. | Adds partial initialization, upload ordering, ownership/lifetime, extra Guest calls/Fuel, poisoning and rollback semantics; more attack surface. | Defer until measured Create transfer limits require streaming. |
| D. ABI v3 | Can cleanly redesign data, ownership, and capabilities if v2 proves insufficient. | Breaks compatibility and adds another Host/SDK execution path while v2 already has an Asset table. | Not justified for the initial data use cases. |

## Data model to specify in PD1

Use opaque Host-to-Guest bytes; the Host must not parse FM graphs, envelopes,
wavetable formats, PCM, IRs, physical-model coefficients, or vocal patches.
Each declared entry should include stable ID, numeric kind, media type,
format identifier/version, Required/Optional, maximum bytes, and optional
expected SHA-256. A Project binding supplies content through an explicit
authorized resolver. Unknown kinds/formats may be passed only when the
Manifest declares them; Host validates structure and bytes, not sound-domain
meaning.

Static data is fixed before Create and participates in Plugin state identity.
It is distinct from time-varying Event records, which remain sample-timed and
bounded per Process block. Hash identity should be over raw bytes and stable
IDs/kinds in canonical order, alongside Module/Manifest hashes, Parameters,
sample rate, seed, and relevant Host contract. Do not use absolute build paths
or timestamps.

Inline JSON can be useful for small human-authored control graphs, but must
have a separate bounded size and canonicalization rule; it should not be a
general escape hatch around Parameter limits. Binary blobs are preferred for
audio/large structured data. External file paths are Host-side references
only: never pass a path as authority to the Guest. Resolve from a selected
Bundle or explicit user-authorized local binding, validate regular-file and
symlink/path boundaries, hash bytes, and keep network access out of render.

Requiredness, missing-data failure, empty-data semantics, versioned format
selection, duplicate IDs, total/count limits, allocation ownership, and
failure atomicity must be specified before implementation. Guest may retain
only data it copied into its own bounded memory before Create returns. Asset
transfer and Guest parsing consume lifecycle Fuel; the Host must meter Create
normally and must not replenish cumulative Instance/Project budgets. Data
hashes and declarations must affect render/cache identity; external mutable
paths alone are not deterministic identities.

## Stages and dependencies

- **PD1 — Plugin Static Data Contract:** choose Manifest versioning, schema,
  data IDs/kinds/formats, requiredness, byte/count limits, hashing, SDK views,
  and failure rules. No Project file loading yet.
- **PD2 — Project/Bundle Data Binding:** define explicit local/bundle data
  authorization, deterministic resolution and content identity; pass validated
  blobs through existing Create. PD2 depends on PD1.

Acceptance should include missing/extra/duplicate data, hash mismatch, size
and count boundaries, symlink/path escape, Guest Create failure, Fuel failure,
output atomicity, deterministic identity across distinct paths with equal
content, and a synthetic Plugin that consumes data without Host-specific
format knowledge.
