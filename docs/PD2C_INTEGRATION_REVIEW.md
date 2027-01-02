# PD2c — Static Data Integration Review & Architecture Readiness Gate

Status: **Complete** (review gate only)

Reviewed against Functone `bcf91fad3aaa03ee14e657fae48254918ee64e42` on
`main`. This review makes no ABI, Project, DSP, or external-repository
changes. PD1, PD2a, and PD2b completion records remain historical records of
their respective milestones; this document describes the integrated current
contract.

## Integrated data-binding contract

| Source | Authorization / declaration | Bytes delivered to Create |
|---|---|---|
| `utf8` | Project v3 names a Manifest v3 declaration; declaration owns ID, kind, media type, format and limits | UTF-8 payload bytes exactly as encoded in the JSON string |
| `base64` | Same declaration and bounds; decoder requires the accepted canonical Base64 form | Decoded bytes, with no Host parsing or rewriting |
| `local_file` | Operation-scoped `--plugin-data-root`; relative path opened beneath that root | Bounded, hash-checked bytes pinned for the operation |
| `bundle_file` | Selected Bundle's Manifest v3 declaration contains the exact relative file and mandatory raw SHA-256 | Bounded, hash-checked Bundle bytes pinned for the operation |

The Manifest is authoritative. A Project cannot supply undeclared data, change
an Asset's kind/format/media type, or raise its byte limits. Duplicate
Node/Asset bindings, unknown fields, malformed encodings, missing required
Assets, and extra Assets are rejected before Guest Create. `required` means
the Asset ID must be present; it does not mean the byte sequence must be
nonempty. A present zero-byte Asset is valid when the declaration permits
zero bytes and its SHA-256 is the hash of the empty byte sequence. The PD2a
completion record's empty-data rejection wording records the earlier PD2a
state; PD2b corrected that behavior and the current implementation/tests
accept a present empty Asset. The historical record is intentionally not
rewritten.

All sources converge on the same validated Create Asset set. The same raw
bytes therefore have the same Asset content hash regardless of whether they
came from inline UTF-8, Base64, a local file, or a Bundle file. Render
preflight resolves the bytes once and passes that pinned set to Create; it
does not reopen a source path during the render.

## Authorization, Plugin Manager, and pinning

- Local paths are relative to an explicitly authorized data root. Absolute
  paths, traversal, ambiguous components, URLs, and unsupported path forms
  are rejected.
- On Unix, resolution walks directory descriptors with no-follow opens,
  validates the final object as a regular file, applies bounded reads, and
  compares file metadata around the read. Tests cover final and intermediate
  symlinks, directories, FIFOs, and sockets.
- Non-Unix local-file resolution fails closed as unsupported. This is a
  portability limitation, not a weaker fallback policy.
- The descriptor-relative walk prevents component symlink substitution and
  avoids a canonicalize-then-open authorization gap. Metadata checks detect
  common concurrent mutation. They cannot prove a portable immutable
  snapshot against every same-size rewrite during a read. A supplied local
  expected hash detects content mismatch; local expected hashes are optional.
  Bundle data hashes are mandatory. Once resolution succeeds, the exact
  in-memory bytes are stable for that render operation.
- Manifest v3 Bundle data is checked during discovery/verification and
  installation. Installation copies declared files into a staging Bundle,
  validates the staged Bundle and hashes, then atomically publishes it. A
  missing or changed declared file is not silently replaced with empty data.
- Explicit Bundle, installed Bundle, and PM5 Registry resolution use the
  version-aware validators and identity checks. Explicit selection does not
  fall back after an identity mismatch; Local/Declarative disagreement is a
  conflict. Inspection and verification validate structure and content
  without invoking Guest DSP.

These guarantees authorize and pin bytes; they do not establish a data
license or redistribution right. Project-local data is not copied into a
public repository or release artifact by this contract.

## Limits and accounting

The reviewed limits remain finite and unchanged:

- at most 64 Create Assets;
- at most 16 MiB of aggregate ABI v2 Create Asset bytes, additionally bounded
  by Manifest per-Asset and aggregate declarations;
- at most 16 MiB Project JSON and 12 MiB aggregate encoded inline payload;
- at most 64 MiB estimated transient Host memory for encoded/decoded/retained
  Create data, with checked arithmetic and bounded decoding;
- existing per-instance Guest linear-memory reservation and aggregate
  reservation policies remain in force.

Inline Base64's encoded representation and decoded/retained copies are
included in transient-memory preflight. Files are size-checked before and
during bounded reads. Per-Node Create Assets are resolved before Guest Create;
Stem targets retain independent Guest state while sharing the operation's
Fuel ledger and pinned input bytes. Limits were not relaxed for PD2c.

## Identity vocabulary

These values answer different questions and must not be conflated:

| Identity / digest | Meaning |
|---|---|
| Manifest SHA-256 | Exact Manifest bytes authenticated for a Bundle |
| Module SHA-256 | Exact WASM module bytes authenticated for a Bundle |
| Asset content SHA-256 | Exact resolved raw bytes for one declared Asset |
| `create_identity_sha256` | Current Project v3 reporting digest over Manifest SHA, Module SHA, and sorted Asset IDs, numeric kinds, and raw Asset content hashes |
| Static parameters / seed | Separate Create inputs; they are not currently inputs to `create_identity_sha256` |
| Project / Render identity | Not defined by `create_identity_sha256`; includes broader Project and scheduling semantics if/when formally specified |
| WAV SHA-256 | Digest of encoded render artifact bytes, not input-data identity |

The current Create digest intentionally does not claim to identify every
Create argument: static Parameter values, Instance Seed, sample rate,
channel/layout configuration, and event schedule are not included. The
source kind, path, and mtime are also excluded, so equivalent content from
different authorized sources has the same digest. Tests establish equal
digests for equal bytes and a changed digest for changed Asset bytes. PD2c
does not alter this algorithm or the ABI. AA2/AA4 must decide whether this
existing field remains a narrow Bundle-plus-static-Assets identity or whether
a separately versioned full invocation / Project / Render identity is
needed. Any expansion must be explicit and must not silently reinterpret
existing hashes.

## Validation and render evidence

Validation resolves and checks Project, Bundle, Manifest, Module structure,
Asset declarations, hashes, and resource bounds without calling Guest Create
or DSP. Render targets pass the pre-resolved immutable bytes into the normal
ABI v2 Create path. Existing tests cover failure atomicity and ensure failed
renders do not publish partial WAV output or replace a pre-existing output.

| Area | Evidence available at PD2c |
|---|---|
| Strict Project/Manifest parsing, declaration set, hash and resource checks | PD1/PD2a/PD2b tests and records; current source reviewed |
| Empty present Asset at zero-byte allowance | PD2b test and current implementation; distinguished from the historical PD2a rejection |
| Local/Bundle safe resolution, hashes, path traversal and symlink handling | PD2b synthetic tests and records; current resolver/manager source reviewed |
| Equal bytes across inline/local/Bundle sources have equal Create digest | PD2b synthetic test and record |
| Validate avoids Guest DSP; Create receives pinned data | PD2a/PD2b tests and records; current scheduler path reviewed |
| Full/Repeat, Node, Stem, Exact Range, PCM16/PCM24, data-dependent output | PD2a/PD2b synthetic integration evidence |
| Mono/Stereo data path and Diagnostics ON/OFF | PD2a/PD2b synthetic evidence; not rerun as a separate matrix in PD2c |
| AI5f WAV artifacts | PD2b record: all canonical WAV records matched expected hash and byte size |

AI5f W08 metadata must be treated separately from its audio: the PD2b record
notes `manifest.json` changed from 7,359 to 8,027 bytes, while all five W08
Stem WAV hashes and sizes matched. This is a metadata artifact difference,
not evidence of a PCM difference.

### Checks executed specifically for PD2c

- `nix develop -c cargo test --locked --workspace` — passed.
- `nix develop -c cargo test --locked --workspace --features functone-cli/plugin-wasmtime`
  — passed (full workspace suite, including Plugin-enabled CLI/Host and
  Project tests).
- `nix develop -c cargo fmt --all --check` — passed.
- `git diff --check` — passed before final review; rerun after any edits.
- Manual source/document cross-check — completed for the contracts in this
  review. No code change or new test fixture was needed because PD2b already
  supplies synthetic integrated coverage for the identified paths.

The PD2b record reports the broader strict Clippy, fmt, Native/WASM/WASI,
Nix, synthetic CY7c, and AI5f matrix. Those are historical evidence and are
not represented as newly rerun PD2c checks.

## AA2 readiness and handoff

PD1/PD2a/PD2b contracts are integrated without a blocking inconsistency, so
PD2c is complete and PD2 is complete. AA2 may start from the following
preserved contracts:

1. ABI v2 Create record layout and exports stay unchanged; Manifest v3
   declares static data and Project v3 binds it.
2. Host resolution/authorization is native and bounded; Manifest and Project
   structural parsing should remain reusable without filesystem access.
3. Declared Asset identity is content-based, not path-based. Data is fixed
   before Create and is not hot-reloaded during a render.
4. Guest Create must receive exactly the bytes validated by preflight, under
   the existing count, byte, transient-memory, Guest-memory, and Fuel rules.
5. Native Plugin execution, portable validation, and WASI CLI capability are
   distinct. A successful Manifest/Module verification is not a DSP execution
   guarantee.

AA2/AA4 must settle the supported Manifest/Project version boundary and the
public portable validator surface; the semantic scope and versioning of
Create/Project/Render identity; whether local-file expected hashes should
become a reproducibility requirement; the portable non-Unix file-resolution
policy; and how an immutable file snapshot can be guaranteed or honestly
described across platforms. These are design decisions, not reasons to
change the current PD2 contract in this review. AA2 through AA6 remain
unstarted.
