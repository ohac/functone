# PD2b Completion — Project Static Data File Binding

## Scope and schema

Project Format v3 was extended additively; no new Project version was needed.
Existing strict v3 inline bindings remain accepted. Each binding is either
`encoding` plus `payload`, or a strict tagged `source` with `type` equal to
`local_file` or `bundle_file` and one relative `path`. Unknown fields,
duplicate Node/Asset pairs, invalid paths, and source/inline-field mixtures
are rejected. PD2a's zero-byte rule is corrected: a Required declaration
requires presence, while a present empty Asset is allowed when its declared
and aggregate byte limits permit it.

## Authorization and pinning

Local files require an operation-scoped `--plugin-data-root DIR`. Unix reads
use directory-descriptor-relative no-follow opens for each component, a
nonblocking final open, regular-file validation, bounded reads, and before /
after metadata checks. Absolute paths, traversal, symlinks, and non-regular
files are rejected. Non-Unix file resolution fails closed as unsupported.
The read bytes are hashed and pinned in memory before Guest Create; every
render path uses those bytes without a second read. Bundle files must be
declared by the selected Manifest v3 with an expected SHA-256, and the Project
path must exactly match. Installation stages and verifies declared files
before atomic Bundle publication. Inspect, installed Info/Verify, and List
also reject missing or hash-mismatched declared Bundle files without Guest
DSP execution.

The no-follow descriptor walk prevents path-component symlink substitution.
Metadata length/mtime checks detect common concurrent mutation; a regular file
does not provide a portable immutable snapshot against every same-size rewrite
during the read. Expected hashes (mandatory for Bundle files, optional for
local Project data) detect content mismatch. Once resolved, the exact bytes
are immutable for the Render operation.

## Identity and resources

Create identity includes Manifest and Module SHA-256 plus sorted Asset IDs,
numeric kinds, and raw resolved content hashes. It excludes source kind, path,
and mtime. Tests prove identical inline, local, and Bundle bytes yield the
same Create identity and changed bytes yield a different identity.

The existing 64 Asset, 16 MiB ABI aggregate, Manifest per-asset/aggregate,
Project JSON, and Host transient-memory limits remain in place. File reads
are bounded before and during allocation. Project Validate resolves/pins data
and estimates aggregate Create/transient storage without running Guest DSP.
Full, Repeat, Node, Stem, and Exact Range share this resolution path and the
existing Project Fuel Ledger. Bundle data is copied only into the normal
Plugin Bundle staging directory on explicit install; no external sample data
is included in this repository's examples or release artifacts.

## Verification

Synthetic tests create an isolated Manifest v3 Bundle and WAT Guest. They
cover local and Bundle file resolution, matching/incorrect hashes, path
validation, no-follow symlink rejection, regular-file and size checks,
identity equivalence, and present-empty Asset acceptance at `max_bytes=0`.
Existing Project v3 inline scheduling tests continue to compare repeat, Node,
Exact Range, PCM16/PCM24 encoding, and Diagnostics on/off. Bundle manager paths
validate declared data on install and discovery. The full command/results are
recorded in the task completion report and must not be inferred from this
document alone.

Executed on `x86_64-linux` with the repository Nix development shell:

- `cargo test --locked --workspace` and the same command with
  `--features functone-cli/plugin-wasmtime`: passed.
- Strict Clippy (`--workspace --all-targets -- -D warnings`) with Plugin
  disabled and enabled: passed.
- `cargo fmt --all --check`, Native Release builds for both feature sets,
  and `cargo check` for `wasm32-unknown-unknown` and `wasm32-wasip1`: passed.
- `nix flake check` and Standard/Tiny package builds: passed on
  `x86_64-linux`; other flake systems were not built in this environment.
- CY7c.2b Synthetic smoke, CY7c.4a Pedal regression, and CY7c.6b.2
  standalone/Project regression scripts: passed.
- AI5f canonical W02-W08 render run: every WAV artifact record matched the
  checked-in expected SHA-256 and byte size. The W08 `manifest.json` metadata
  artifact differs from the older baseline (7,359 to 8,027 bytes); its five
  WAV artifacts match. This is a non-audio manifest difference, not a PCM
  regression.
- `git diff --check` and staged diff whitespace check: passed.

The Project v3 synthetic integration compared local-file Full, Repeat, Node,
Stem, Exact Range, and PCM16 output against the same inline data; it also
rendered a Manifest-pinned Bundle-file binding and compared its PCM24 WAV to
the inline result. Diagnostics ON/OFF and the existing Stereo synthetic
coverage remained in the Plugin-enabled workspace suite.

## Constraints and PD2c

No network, arbitrary absolute Project paths, Guest filesystem access, hot
reload, chunked upload, ABI v3, or new Guest export was added. Standalone
`plugin test` still does not consume Project data bindings. Secure file
resolution is currently supported on Unix only. The Host does not parse
plugin-specific data formats, and hashes do not prove redistribution rights.

PD2c remains a separate integration review for PD1 declaration semantics,
PD2a inline data, PD2b local/Bundle sources, Plugin Manager packaging, Create
identity, and cross-path resource accounting.
