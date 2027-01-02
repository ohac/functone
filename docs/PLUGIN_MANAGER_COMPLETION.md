# Plugin Manager Completion

PM1 and PM2 add versioned local WASM Bundle management and installed Source
resolution. MP14a/b remain complete; MP14c/d and MP14 overall remain
incomplete. MP13 remains complete. AI5d, M5.1, and H.3 retain their previous
status.

## Commands and store

The CLI provides:

```sh
functone plugin install PATH
functone plugin list [--json]
functone plugin info ID [--version VERSION] [--json]
functone plugin verify ID [--version VERSION] [--json]
functone plugin path ID [--version VERSION]
functone plugin remove ID --version VERSION
```

`inspect` and `test` remain available in a build with the `plugin-wasmtime`
feature. PM1 commands themselves work in the Plugin-disabled `functone-tiny`
build.

`FUNCTONE_PLUGIN_DIR` overrides the store. Linux defaults to
`$XDG_DATA_HOME/functone/plugins/`, or `~/.local/share/functone/plugins/` when
XDG_DATA_HOME is unset. macOS uses `~/Library/Application Support/functone/plugins/`;
Windows uses `%APPDATA%\functone\plugins\`. Each Bundle is stored under
`<root>/<plugin_id>/<plugin_version>/`.

Install validates the source Manifest and module digest, copies only
`plugin.json` and the declared module into a newly created staging directory,
validates the staged Bundle, then publishes it with a same-filesystem rename.
An ID/version already present is never replaced, including an invalid existing
entry. A per-version create-new lock excludes concurrent installs; a process
crash can leave a stale `.install-VERSION.lock`. Check that no installation is
running before manually removing such a lock and retrying. A failed normal
install removes its staging directory and lock.

List reports invalid entries without treating them as executable. `info`,
`verify`, and `path` validate the selected Bundle. When multiple versions of
one ID are present, these commands require an explicit `--version`. `remove`
removes only the selected ID/version directory, does not follow an ID/version
symlink, and does not prune empty parent directories.

## Project resolution

Project JSON identity remains unchanged: Plugin ID, package Version, and
Module SHA-256. Project commands resolve a Plugin as follows:

1. If `--plugin-bundle ID=PATH` is supplied for a referenced ID, use that
   explicit Bundle.
2. Otherwise resolve the exact ID/version from the local install store.

The explicit path takes precedence. If its Manifest or module hash differs
from the Project identity, the command fails and does not fall back to the
installed copy. Installed Bundle Manifest and Module hash validation runs on
each Project command. Opening a Project does not download or install anything.
`project validate` checks identity, Bundle integrity, Parameters, and Resource
Preflight without running Guest DSP. Actual execution still requires the
Native `plugin-wasmtime` feature. Plugins remain Impure and are excluded from
Persistent Sequence Renderer Cache entries.

Render, Play, Node Output, Stem, and Exact Range use the common resolution
path. Plugin Source remains limited to the existing MP13b contract: a mono
Source inside a Sequence Renderer Voice Graph, static Manifest Parameters,
and no Preview Range persistence, Plugin Effect, external asset, or automation.
The `functone-tiny` build can manage Bundles but rejects Plugin Project use
because it cannot execute Guest DSP.

No URL install, registry, automatic update, auto-discovery, or network access
was added. The selected install root and installed ID/version directories are
checked for symlinked path components. The implementation uses standard
library filesystem APIs; as with ordinary local file operations, a hostile
concurrent process with write access to the same store can still race path
checks. Install staging is verified before publication and installation
failures do not publish partial Bundles.

## Verification

## ABI v2 discovery

`plugin inspect`, `info`, `verify`, and `list` inspect Manifest v1 and v2 via
the bounded, no-symlink `plugin.json` read and dispatch once from its required
integer `manifest_version`. An unknown/missing/mistyped version is an explicit
error; a failed v1 or v2 parse is never retried as the other schema. Both
strict validators still enforce their own JSON fields, IDs, paths, sizes, and
Module SHA-256. Registry verification uses the same dispatch and continues to
pin both Module and raw Manifest hashes.

The existing JSON fields from v1 are retained. Listing adds `manifest_version`
and `abi_version`; v2 `kind` is `instrument`, `effect`, or `resonator`.
`plugin info --json` retains the complete matching Manifest and adds hashes,
origin, and bundle path. `plugin inspect --json` reports all v2 declared ports,
events, queries, static parameters, assets, and resource requirements. Its
`host_executability` object separately reports whether the declared Mono
Q4.28 port shape is supported; a declared Stereo port is not presented as
currently executable. Inspect validates WASM structure without calling Guest
Create, Process, Reset, Destroy, or Query.

`plugin verify` verifies identity and content integrity only, not DSP behavior
or runtime success. `plugin test` keeps the ABI v1 Source behavior and also
supports a bounded persistent ABI v2 Instrument test using the Production
Host. `--plugin-diagnostics --json` opts into the same bounded Process Fuel
histogram and Host-observed Linear Memory metrics as Project v2; it does not
issue additional Guest calls. JSON failures remain nonzero and carry a
structured stage/code report. ABI v2 Effect and Resonator Bundles are
recognized but explicitly refused by the Instrument-only standalone test.
Plugin-disabled/tiny builds can install, list, info, and verify v2 Bundles;
they cannot execute WASM because the Native Wasmtime feature is unavailable.

ABI v2 capability reports distinguish Manifest validity, structural Module
validation, current Host port support, standalone Instrument support, and
Project v2 Renderer support. Unsupported Events, Stereo declarations, and
external Asset requirements are visible without implying execution support.

## AA3a runtime retirement

Since this original manager completion, ABI v1 execution has been removed.
Manifest v1 inspection/management remains only until AA3b; `plugin test` and
Project render do not execute ABI v1. An old `plugin_source` Project fails
explicitly during strict reading. This historical document's earlier
description of v1 Source test execution no longer describes the current Host.
See [AA3a completion](AA3A_COMPLETION.md).
Verify validates Bundle identity and content hashes only; neither Verify nor
Inspect promises successful Guest DSP execution.

The PM implementation adds lifecycle, version ambiguity, duplicate install,
parallel install, module and Manifest tampering, symlink, traversal, and
incomplete Bundle tests. Feature-enabled CLI coverage exercises installed
resolution through Validate, Render, Play, Node Output, Stem, and Exact Range,
and checks explicit-path precedence and mismatch rejection. Existing MP13
Source tests remain part of the regression suite.

The final focused Manager run passed 7 unit tests and 2 Plugin-enabled CLI
integration tests. The full default-feature Workspace test run, full
Plugin-enabled CLI test run, and Wasmtime Host test run also passed.

On NixOS x86_64-linux, verification completed with:

- `nix develop -c cargo test --workspace` — passed.
- `nix develop -c cargo test -p functone-cli --features plugin-wasmtime` — passed.
- `nix develop -c cargo test -p functone-plugin-host --features wasmtime` — passed.
- `cargo fmt --all --check`; strict workspace Clippy and Plugin-enabled CLI
  Clippy — passed.
- Native workspace Release, Plugin-enabled CLI Release, and workspace
  `wasm32-unknown-unknown` / `wasm32-wasip1` check and Release builds — passed.
- Release `wasm-smoke.wasm` executed under Wasmtime — passed.
- `nix flake check`, `nix build .#functone .#functone-tiny --no-link`, and
  standard/tiny package command smoke tests — passed.
- `benchmarks/ai6b4a/run_canonical_regression.py` — all four canonical WAVs
  and five Stem WAVs matched their recorded hashes and sizes.
- `git diff --check` — passed.

The flake check reports only x86_64-linux as checked in this environment;
`aarch64-linux`, `x86_64-darwin`, and `aarch64-darwin` were not evaluated or
built.
# PM5 — Declarative Plugin Registry / Nix Store Integration

## Status and scope

PM5 adds an opt-in, read-only declarative source of locally authorized WASM
Bundles. It leaves PM1's mutable Install Store, Project JSON, the Plugin ABI,
the Native Host limits, and MP14a/b unchanged. It performs no download,
installation, update, Store write, or network access. `FUNCTONE_PLUGIN_REGISTRY`
is unset by default, preserving PM1/PM2 local-only resolution.

## Registry v1

The environment variable names one JSON file. Its v1 shape is:

```json
{
  "registry_version": 1,
  "plugins": [
    {
      "id": "org.functone.ride-cymbal",
      "version": "1.0.0",
      "bundle": "/nix/store/<derivation>/bundle",
      "module_sha256": "<64 lowercase or uppercase hexadecimal digits>",
      "manifest_sha256": "<64 lowercase or uppercase hexadecimal digits>"
    }
  ]
}
```

The parser rejects duplicate JSON fields, unknown fields, unsupported Registry
versions, malformed IDs/versions/hashes, duplicate ID/version identities,
more than 256 entries, paths longer than 4096 bytes, and files larger than
1 MiB. An empty variable or invalid configured Registry fails closed. The
Registry file may be reached through a profile symlink, but its resolved
target must be a regular file.

On Linux every Bundle path must be absolute and below `/nix/store`. The path
and all its components must be real directories without symlinks. Host Bundle
validation continues to reject symlinked Manifest/Module files, unsafe module
paths, invalid ABI/Manifest data, bad Module hashes, and invalid WASM module
structure before execution. The Host records the SHA-256 of the exact Manifest
bytes it parsed; PM5 compares that value and the validated Module hash to the
Registry on each lookup. Nix Store membership is not itself a trust decision.
On non-Linux systems, a configured Nix Store Registry is explicitly rejected;
an unset Registry retains the existing platform behavior.

## Resolution and management

Project resolution is shared by Validate, Render, Play, Node Output, Stem, and
Exact Range:

1. An explicit `--plugin-bundle ID=PATH` wins. It must match the Project's
   Plugin ID, Version, and Module hash; failure never falls back.
2. Otherwise Local and Declarative candidates for the exact ID/version are
   checked. If both exist, both Module and raw Manifest hashes must match.
   Any difference is a hard conflict. When equal, the Declarative path is
   selected. A single available candidate is selected after verification.

The Registry pins Manifest identity even though Project JSON continues to pin
only Plugin ID, Version, and Module SHA-256. `plugin list` displays both origins
when both are present and marks a hash conflict unusable. `path`, `info`, and
`verify` prefer the Declarative path when matching copies coexist. `info`
preserves all original top-level Manifest fields and adds `module_sha256`,
`manifest_sha256`, `origin`, and `bundle_path`. Removing an identity present in
the Registry is refused even if a matching Local copy also exists; edit the
declarative Nix configuration instead. Installing a different Local Manifest
or Module for an identity already declared is also refused.

The Plugin remains Impure. Project Validate performs Bundle and Resource checks
without Guest DSP execution. Plugin-dependent renderer output is not stored in
the Persistent Sequence Renderer Cache. A tiny build can list/info/verify/path
and manage Registry and Local entries, but still rejects Plugin execution.

## Nix generation and GC

`flake.nix` exports `lib.mkPluginRegistry { pkgs, bundles }`. Each Bundle is
represented by its Store path and the helper computes the raw Manifest and
declared Module SHA-256 at evaluation. `packages.plugin-registry` is a small
test/example Registry containing the checked-in Sine and Ride Bundles. A
Home Manager example is in [`../nix/plugin-registry-example.nix`](../nix/plugin-registry-example.nix).

The Registry text contains Store paths, so Nix's Store reference scan connects
the Registry derivation to its Bundle paths. The helper does not create a GC
root. An active Home Manager generation or other rooted derivation must retain
the Registry; if it is unrooted, its Bundle references can be collected too.
No `nix-store --gc` was run as part of this milestone.

## Verification

On NixOS x86_64-linux, the final checks passed:

- `nix develop -c cargo fmt --all --check`.
- `nix develop -c cargo test --workspace`.
- `nix develop -c cargo test -p functone-cli --features plugin-wasmtime`.
- `nix develop -c cargo test -p functone-plugin-host --features wasmtime`.
- `nix develop -c cargo clippy --workspace --all-targets -- -D warnings`.
- `nix develop -c cargo clippy -p functone-cli --all-targets --features plugin-wasmtime -- -D warnings`.
- Native workspace Release and Plugin-enabled CLI Release builds.
- Workspace check and Release builds for `wasm32-unknown-unknown` and
  `wasm32-wasip1`; `wasmtime target/wasm32-wasip1/release/wasm-smoke.wasm`.
- `nix flake check`; standard, tiny, and Registry Nix package builds.
- Standard Nix package Registry list/verify/Project validation succeeded.
  Tiny package Registry listing succeeded and its Project validation rejected
  Plugin DSP execution as required.
- Registry-backed Ride Project Render, Exact Range, Node Output, Stem, and
  `play --player true` were exercised with the Native Plugin Host; playback
  retained its published WAV.
- The generated Registry Store path’s reference query included the source
  derivation containing its Bundles.
- AI5f canonical regression passed for all four canonical WAVs and five Stems,
  matching the recorded SHA-256 values and byte sizes.
- `git diff --check`.

The first Nix package attempt failed because the untracked new Registry module
was excluded from Nix’s Git source snapshot. The task files were explicitly
staged and the package build and flake check were rerun successfully. The
manual Store reference query confirms closure edges only; it does not simulate
garbage collection or Home Manager generation activation. The flake check
covered x86_64-linux only; aarch64-linux and Darwin systems were not evaluated
or built.

## Remaining constraints

- Only one explicitly selected Registry JSON path is supported; no merge of
  registries, automatic discovery, URL source, remote install/update, or
  public Registry is provided.
- Nix Store Bundle paths are currently supported only on Linux.
- Project JSON does not include Manifest hash; the Registry is the additional
  declaration pin for that identity.
- Local and Declarative same-ID/version conflicts block implicit resolution;
  there is no override flag beyond supplying an explicit matching Bundle.
- No Home Manager module is included. The example provides the two attributes
  needed to keep the Registry and its Bundle references reachable.
- Plugin Effects, Persistent Plugin Cache, other Plugin formats, and changes
  to the Plugin ABI remain out of scope.

## PD2b Manifest v3 Bundle data files

Manifest v3 declarations may pin a relative `bundle_file` with a raw-byte
SHA-256. Current Plugin Manager Install copies declared files into the staged
Bundle and checks their digest before atomic publication. List, Info, Verify,
Inspect, and PM5 Registry resolution reject missing or mismatched declared
files without Guest DSP. Project v3 file bindings use the selected Bundle
root and bounded no-follow resolver; they do not cause arbitrary path lookup.
See [`PD2B_FILE_DATA_BINDING.md`](PD2B_FILE_DATA_BINDING.md).
