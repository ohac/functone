# PD2a Completion — Inline Static Data Binding

Status: **Complete**

## Implementation

- Added strict Project Format v3 parsing while retaining the Project v2 model
  and Scheduler. Version 1 remains routed to its existing reader.
- Added strict `utf8` and bounded canonical `base64` Inline Data bindings.
- Resolved only ABI v2 Manifest v2/v3 bundles for Project v3. Any supplied
  static Data requires Manifest v3 and is checked by `validate_create_assets_v3`.
- Added budget-key-preserving Manifest v3 Instrument and Audio Instance Host
  methods. Existing Create Asset ABI v2 records and Guest exports are unchanged.
- Validate performs Project/bundle/module/data checks without Guest Create or
  DSP execution. Rendering passes the same immutable decoded bytes to Create.
- Inline payload decoding is deferred until the authenticated Bundle and its
  Manifest have been resolved. Render preflight builds and validates each
  Node's decoded Asset set once, then reuses that exact set for Create.
- Render metadata for v3 Nodes includes `create_identity_sha256`, based on
  Manifest/Module identity and the sorted Asset ID, kind, and decoded content
  hashes. WAV hashes remain separate.

## Limits

Project JSON: 16 MiB; inline encoded payload aggregate: 12 MiB; binding count:
64; decoded assets: existing ABI v2 16 MiB aggregate; Create Asset count: 64.
Checked transient reservation accounts for encoded input plus three decoded
copies and is capped at 64 MiB. Manifest per-asset and `max_assets_bytes`
limits are additionally enforced by the Manifest v3 Host validator. These
limits are not increases to ABI v2 limits.

## Tests

The CLI synthetic Guest reads an Asset byte in Create and outputs it on every
Process frame. Tests cover exact UTF-8 bytes, Base64 decoding, stable repeated
render output, different output for different payload bytes, changed Create
identity, Exact Range PCM equality, PCM16/PCM24 encoder use, and a Project v3
Stem whose WAV equals the direct Full render. Parser tests cover Project v3
strict unknown fields, duplicate keys/bindings, unsupported Project versions,
bad hashes, invalid/noncanonical Base64, and size bounds. Existing Manifest v3
Host tests cover missing required, undeclared, duplicate, wrong-kind, size,
hash, and Create-failure paths.

## Render path status

| Path | Implementation | PD2a verification |
|---|---|---|
| Validate | Resolves Manifest v3 and validates complete Create Asset set without DSP | Existing validation path reviewed; parser/Host checks and synthetic render exercised |
| Full / repeat | Shared Project v2 Scheduler with Create assets | Synthetic PCM repeat equality |
| Node Output | Same target scheduler and dependency closure | Same Node target path exercised |
| Stem | Calls the shared target scheduler independently | Stem WAV compared byte-for-byte with direct render |
| Exact Range | Reconstructs from frame zero before capture | Synthetic PCM interval equality |
| PCM16 / PCM24 | Existing WAV encoder | Both encoders exercised; Stem comparison uses PCM24 |
| Mono / Stereo | Existing Manifest-derived layout path | Synthetic end-to-end fixture covers Mono and a Stereo Manifest variant; the Stereo Guest retains the same Asset/Create path and reports two output channels |
| Diagnostics ON/OFF | Existing shared runtime ledger | PCM and total Fuel equality checked for the synthetic Mono fixture |

## Failure and scope

Bindings are rejected before Guest Create for malformed encoding/hash,
duplicate or undeclared IDs, empty data, and limits. Manifest v3 enforces
required declarations and its asset contract. Failed rendering retains the
existing atomic output publication behavior. No Project-provided kind,
format, media type, resource limit, file path, or network reference is trusted.

PD2b remains responsible for authorized local/Bundle file bindings and their
path/symlink/license policy. No Hot Reload, ABI v3, new Guest export, Chunked
Upload, CLAP integration, or external Plugin changes were added.

## Validation record

Checks run in the Nix development shell on `x86_64-linux`:

- `cargo test --workspace --locked` — passed.
- `cargo test --workspace --locked --features functone-cli/plugin-wasmtime` —
  passed, including the PD1 Manifest v3 Host tests and CY7c Host/CLI tests.
- Focused Project v3 tests and the end-to-end synthetic static-data test —
  passed. The test reads the data in Create, confirms repeat equality, changed
  payload output and identity, Full/Node/Stem/Exact Range PCM equality,
  Diagnostics ON/OFF equality, missing-required-data rejection, and existing
  output protection on failed render.
- `cargo fmt --all -- --check` — passed.
- Strict Clippy (`cargo clippy --workspace --all-targets --locked -- -D
  warnings`, with and without `functone-cli/plugin-wasmtime`) — passed.
- Native workspace Release build, with and without the plugin feature — passed.
- `wasm32-unknown-unknown` and `wasm32-wasip1` workspace Check and Release —
  passed.
- `nix flake check` and Standard/Tiny Nix package builds — passed for
  `x86_64-linux`.
- `scripts/test-cy7c2b-smoke.sh` — passed, covering the existing stateful Host
  smoke cases, range/node/stem behavior, fuel diagnostics, and block clamp.
- `scripts/test-cy7c4a.py` — passed across 256/512/1024/2048/4096-frame
  Manifest clamps with identical Q4.28 output.
- AI5f canonical regression (`benchmarks/ai6b4a/run_canonical_regression.py`)
  — all four canonical WAVs and five W08 Stems matched SHA-256 and byte size.
- `git diff --check` — final result recorded at commit review.

Other operating systems were not evaluated. No external Bundle or Plugin
Repository was used or modified.
