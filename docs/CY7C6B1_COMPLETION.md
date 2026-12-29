# CY7c.6b.1 — ABI v2 Plugin Discovery Completion

## Scope and implementation

CY7c.6b.1 adds Manifest-version-aware discovery to the existing Plugin CLI.
It does not add ABI v2 DSP execution. The implementation reuses the strict
ABI v1/v2 Bundle validators and PM5 Registry resolver.

The Host checks that the Bundle is a real directory and `plugin.json` is a
regular non-symlink file within the existing 64 KiB limit. It reads only this
bounded file to decode the required integer `manifest_version`, then dispatches
exactly once:

| Manifest version | Validator |
|---|---|
| 1 | Existing strict v1 Bundle validator |
| 2 | Existing strict v2 Bundle validator |
| Other, missing, or wrong type | Explicit error |

The selected validator checks the complete schema, duplicate JSON keys,
identity, safe module path, symlink policy, and Module and Manifest hashes. A
failure never retries the other schema. Discovery and verification do not call
Guest Create, Process, or Query.

## CLI behavior

- `plugin inspect BUNDLE [--json]` recognizes v1 and v2. V1 output retains its
  established fields. V2 output includes ID/version, Manifest and ABI
  versions, kind, Module path and hashes, port configuration, declared
  capabilities, parameters, and resource requirements. It reports declared
  capabilities separately from current Host executability. Stereo declarations
  are not described as executable by the current Mono-only Project v2 Host.
  V2 inspection performs static WASM structure validation without Guest DSP.
- `plugin list`, `info`, and `verify` use version-aware validation for Local
  and PM5 declarative Bundles. Existing v1 JSON fields remain; new version,
  ABI, kind, origin, and status fields are additive. `info` preserves the full
  v2 Manifest and adds hashes, origin, Bundle path, and Host executability.
  `verify` confirms Bundle identity and file-hash consistency; it does not
  claim runtime execution.
- When Local and Declarative Bundles share an ID/version, both Module and
  Manifest hashes and the Manifest version must match. A match resolves to
  the Declarative path. A mismatch is a conflict and does not fall back.
  Explicit Bundle precedence for Project execution is unchanged.
- Tiny builds retain Bundle management and verification without enabling the
  DSP Host.
- `plugin test` remains ABI v1-only. For a valid ABI v2 Bundle, it reports that
  the Bundle was recognized and standalone ABI v2 testing is deferred to
  CY7c.6b.2.

## Verification

Synthetic WASM tests cover v1/v2 dispatch; unknown, missing, mistyped, and
duplicate version fields; Instrument, Effect, and Resonator discovery; Local
install/list/info/verify; declared Stereo versus current Host support; and the
explicit ABI v2 `plugin test` unsupported-stage message. An isolated manual
PM5 check exercised a v2 Effect Bundle: matching Local/Declarative hashes
resolved to Declarative, while a changed Local Manifest hash was reported as
a list conflict and rejected by `info`.

The Native Release CLI passed the AI5f canonical regression: all four WAVs and
five Stem WAVs matched the recorded SHA-256 and byte sizes. The report is at
`/tmp/cy7c6b1-ai5f-results.json` for this run and is not committed.

The following checks passed on `x86_64-linux`:

- `nix develop -c cargo fmt --all --check`
- `nix develop -c cargo test --workspace`
- `nix develop -c cargo test --workspace --features functone-cli/plugin-wasmtime`
- Strict Clippy for the workspace with Plugin support disabled and enabled
- Native Release builds with Plugin support disabled and enabled
- Release builds for `wasm32-unknown-unknown` and `wasm32-wasip1`
- `nix flake check`
- `nix build .#functone .#functone-tiny --no-link`
- CY7c.2b smoke and CY7c.4a pedal integration scripts
- `git diff --check`

The Nix flake check reported that `aarch64-darwin`, `aarch64-linux`, and
`x86_64-darwin` were incompatible with this host and were omitted. Those
platforms are not claimed as tested.

No external Plugin Bundle or audio asset was added. ABI v2 standalone test
execution, Stereo runtime support, and broader runtime capability checks remain
outside this milestone.
