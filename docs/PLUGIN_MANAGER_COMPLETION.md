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
