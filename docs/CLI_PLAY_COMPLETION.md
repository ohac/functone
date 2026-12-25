# CLI UX1 — Playback WAV Cache and `ft` Command

## Behavior

`functone play [FILE]` delegates all Project parsing, Validation, Resource
Preflight, authorization, Render, Range, and cache behavior to the existing
Project Render command. It adds only player selection and an output location.
Defaults are the standard Project `functone.json`, Graph `main`, Output `audio`,
and Resource Profile `standard`. Bare `--range START:END` endpoints mean
seconds; explicit `s` and `f` suffixes follow the existing Render parser.
`--json`, `-o`, and `--output-file` are rejected.

Player precedence is `--player`, `FUNCTONE_PLAYER`, then `pw-play` on Linux or
`afplay` on macOS. The executable is launched with `std::process::Command`,
without a shell, and receives one WAV path argument. Player exit status is
checked. A failed Render does not start a Player and does not leave a published
WAV. A successful Render's WAV is retained even if Player startup fails or the
Player exits unsuccessfully, supporting applications that delegate playback
to another process.

## Playback cache

Linux defaults to `$XDG_CACHE_HOME/functone/play/`, or
`~/.cache/functone/play/` if `XDG_CACHE_HOME` is unset. macOS uses
`~/Library/Caches/functone/play/`; Windows uses `%LOCALAPPDATA%\\functone\\play`.
`--play-cache-dir DIR` selects another directory.

Each Render receives an atomically created `session-PID-counter` directory
and writes `render.wav` inside it. Unix entry directories use mode 0700.
Entries are never overwritten, reused, or automatically evicted. Reuse is
deferred because a complete safe Render Identity would need to account for
Project content, referenced Assets, Render selection and range, PCM format,
Functone Build Identity, and dependencies; Impure Plugin projects must always
render again.

`functone play --cache-info [--play-cache-dir DIR]` reports recognized entry
count and total WAV bytes. `functone play --cache-clear [--play-cache-dir DIR]`
removes only directories bearing the expected marker and containing only the
known Render output and atomic-write temporary file names. Unknown files,
symlinks, and unrelated directories are retained. Clearing can interrupt a
Player that still has a cached file open. There is no automatic LRU policy or
size limit in this milestone. Abrupt termination can leave a partial session;
cache clear only deletes entries that pass its marker/content checks.

## `ft` alias

Nix `functone`, `default`, and backward-compatible `functone-full` select one
shared Plugin-enabled package derivation. `functone-tiny` is the separate
Plugin-disabled package. Both package variants install `ft` as a relative
symlink to `functone`; they still build one binary each. Cargo Workspace builds
produce the canonical `functone` binary only; users can define
`alias ft=functone` if useful. The long name remains canonical because `ft` may
collide with another command. Cargo's default features are unchanged.

## Verification

The Mock Player integration coverage checks that the WAV is readable while
Player runs, persists after immediate Player exit, and is distinct after the
Project is edited and rendered again. It checks explicit cache info/clear,
parallel runs, nonzero Player status, failed Render behavior, `--json`
rejection, Exact Range, Resource Profile, persistent Renderer Cache, and
feature-enabled explicit Plugin authorization.

Executed verification:

- `nix develop -c cargo test --workspace` — passed.
- Default-feature Play integration tests — 5 passed.
- `nix develop -c cargo test -p functone-cli --features plugin-wasmtime --test play` — 6 passed, including explicit Bundle authorization.
- `nix develop -c cargo fmt --all --check` and
  `nix develop -c cargo clippy --workspace --all-targets -- -D warnings` — passed.
- `nix develop -c cargo build --release --workspace` — passed.
- Workspace checks for `wasm32-unknown-unknown` and `wasm32-wasip1` — passed.
- AI5f canonical 9-artifact harness — all WAV/Stem hashes and sizes matched.
- Final `nix flake check` — passed on x86_64-linux; aarch64-linux and Darwin
  checks were omitted by the current Nix system.
- `nix build .#functone --no-link`, `nix build .#functone-full --no-link`, and
  `nix build .#functone-tiny --no-link` — passed. `functone-full` evaluated to
  the same derivation as `functone`; `functone-tiny` had its own Plugin-disabled
  derivation.
- Nix shell `ft --version` for `functone`, `functone-full`, and
  `functone-tiny` — passed.
- Plugin Inspect passed in `functone`; the `functone-tiny` package returned the
  expected `plugin support is disabled` diagnostic.

The Mock Player tests require no audio device. Plugin Inspect succeeded in the
standard package and failed as expected in the tiny package.

## Limits

Playback needs a compatible installed Player. `FUNCTONE_PLAYER` and `--player`
accept one executable name/path, not additional Player flags. Play WAV reuse,
automatic eviction, cross-process active-playback detection, and cleanup after
forced process termination are not implemented. Cache clear can affect active
playback. The Windows default cache path is implemented but was not part of the
NixOS verification target.
