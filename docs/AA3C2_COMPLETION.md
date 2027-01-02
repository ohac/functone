# AA3c.2 — Project v1 Reader & Legacy Runtime Retirement

Status: **Complete**. AA3c remains In progress; AA3c.3 and AA3d have not started.

## Cutover

Project v3 is the sole Engine Project input. The CLI now acquires each Project
under the 16 MiB cap, checks duplicate keys, and deserializes directly into the
strict Project v3 model. `format_version` is validated by that model's field
deserializer. Project v1, Project v2, missing/malformed versions, and unknown
versions fail before Plugin DSP. There is no version probe dispatch, fallback,
or implicit conversion. Failure does not replace an existing WAV.

The v3 Wire Format, ABI v2 records, Manifest v3 validation, PD2 asset
resolution, Project v3 scheduler, Fuel/Memory ledger, Exact Range, Stereo,
Node, Stem, and Plugin Host contracts are unchanged.

## Removed Engine and CLI paths

- Removed `functone-project`'s Project v1 Early Reader, Project inspection
  projection, semantic edit implementation, and their public Reader exports.
- Removed the CLI's Legacy Graph/Sequence renderers, Voice Graph runtime,
  sample placement renderer, old parameter binding/preflight, MIDI Project
  import/export, Project inspect/references/edit/timeline, examples/init/schema
  catalogs, operation discovery, Project preset preview/catalog, and persistent
  Sequence Renderer cache command and integration.
- Removed old ABI v1/Project v1 CLI integration suites, including the old
  `plugin_source` path. Legacy-only tests were deleted because they tested
  removed behavior; DSP, math, MIDI, Sequence, analysis, core, Plugin Manager,
  Host, and v3 scheduler library tests remain.
- Project `info`, `inspect`, `references`, `edit`, `timeline`, `import-midi`,
  and `export-midi` now fail explicitly as retired. Project render/validate,
  Node, Stem, Exact Range, `play`, Plugin management/standalone test, WAV info,
  WAV analysis, and standalone sine remain.
- Capability discovery now reports Project v3 and ABI v2 / Manifest v3 only.

## Retained independent assets

`functone-core`, `functone-dsp`, `functone-seq`, `functone-math` and MIDI
libraries retain their reusable numerical/audio algorithms and tests. The
public `functone-project::model`, `types`, and diagnostic foundations remain;
removing the old Reader does not remove the portable model library.

Stem Manifest v1 is an independent artifact, not a Project format. Its strict
parser moved to `functone_project::stem_artifact::{StemManifest,
StemManifestRecord,parse_stem_manifest}` and remains available to the standalone
Stem analysis command. The old Stem Request used only for v1 rendering was
removed. Project v3's current Stem Manifest v2 remains separate; its analysis
compatibility is a later integration item if the standalone analyzer must
consume it.

## Regression baseline

Added `scripts/test-aa3c2-canonical.sh`. It reads the checked-in C01/C02 WASM
Bundles directly (no Guest rebuild), verifies each Manifest and Module SHA-256,
substitutes the pinned Module hash into the Project input, renders with an
explicit Bundle, and checks report identity plus WAV metadata and SHA-256.

| Case | Manifest SHA-256 | Module SHA-256 | WAV SHA-256 | Bytes / format |
|---|---|---|---|---|
| C01 | `98b34bcb0d687bfff681875dbfea9801dcfd47b241085921d1dfcdf30c7e177b` | `380b34adcfe7c4f54f71053ba5eee3a2e03e286fe345a2944a2548a2fcc255e5` | `83921e186692e554edbc7fb3338fd0672cec38057b586005a48e20caf5f94430` | 144044; 48 kHz mono PCM24, 48000 frames |
| C02 | `ff872609b90dc08d6bf6240f02a49e9a6915e53ba7fa41a55ce6c2640a8c68c2` | `9e6fa336866aeefabdaa2ea2146e1bc7d7b594c77525e52f8ec3f34af90e5a62` | `194203cc8ac86fd2ac3291e08cdb976b7202a098069f36fadc2ee525198ac544` | 144044; 48 kHz mono PCM24, 48000 frames |

The checked-in C01/C02 fixed-hash harness passed. The pre-existing C01–C07
suite and AA2/CY7c/PD2 scripts remain the broader Project v3 coverage and are
run separately. The old AI5f canonical WAV/Stem set is historical and is not a
pass/fail condition for the Project v3 Engine; its hashes and source history
were not overwritten.

## CI / package boundary

CI's native release CLI is built with `plugin-wasmtime` for current Project v3
Bundle tests. The current canonical invocation now uses the fixed C01/C02
harness and C01–C07 Project v3 suite instead of AI5f. The Linux musl artifact
remains Plugin-disabled; its smoke test now covers version/capability/limits,
standalone sine/WAV analysis, and explicit rejection of Project v1/v2/unknown
versions. Standard/Tiny Nix and WASM/WASI boundaries remain distinct.

## Verification status

Executed during this task:

- `nix develop -c cargo fmt --all -- --check` — passed after formatting the touched Rust files.
- `nix develop -c cargo test --workspace` — passed.
- `nix develop -c cargo test --workspace --features plugin-wasmtime` — passed, including Production Host, AA2a and AA2b integration tests.
- `nix develop -c cargo clippy --workspace --all-targets -- -D warnings` — passed.
- `nix develop -c cargo clippy --workspace --all-targets --features plugin-wasmtime -- -D warnings` — passed.
- Native CLI release builds with `--no-default-features` and `--features plugin-wasmtime` — passed.
- Workspace checks for `wasm32-unknown-unknown` and `wasm32-wasip1` — passed. These are compile checks, not browser Plugin execution.
- `nix flake check` — passed for the available `x86_64-linux` outputs; Nix reported aarch64 and Darwin systems as omitted.
- `nix build .#functone .#functone-tiny --no-link` — passed.
- `scripts/test-aa3c2-canonical.sh` — passed against checked-in, hash-pinned C01/C02 Bundles. Exact Range through `play` also matched the full WAV slice for C01.
- `scripts/test-aa3c1-project-v3.sh` — passed, including AA2a, AA2b, AA2c Registry, CY7c.2b, CY7c.4a, CY7c.6b.2, C01–C07 CLI/Host regression coverage, and PD2/CY7c Host tests.
- `cargo test -p functone-cli --test project_version_retirement` — 2 passed: retired versions are rejected at render/validate/stem/play entry points, output sentinel bytes remain intact, and legacy authoring commands fail explicitly.
- `benchmarks/ai6c2/verify_release_binary.py` against the Plugin-enabled release CLI — passed version, capabilities, limits, standalone sine/WAV info/analyze, retired-version rejection, and Plugin help checks.
- `benchmarks/ai6c2/verify_release_binary.py` against the Plugin-disabled release CLI — passed the same independent-tool/version checks and confirmed that Plugin support reports an explicit disabled error.

The touched CLI and Project source changed by 489 added and 30,606 removed
lines (net -30,117), including moved independent Stem artifact parsing and
new retirement coverage. This is a source-file diff count, not a semantic
measure of removed functionality.

The initial Nix flake check, before staging the newly added independent Stem artifact parser and retirement test, could not see those new files because Nix's source snapshot includes Git-tracked files only. The files were staged and the full check then passed. One release smoke exposed that `capabilities --json` received the command token as an option; the dispatcher helper now strips that token and the release smoke was rerun successfully. AA2 smoke scripts rebuild their Bundle artifacts; the checked-in C01/C02 Bundle files were restored and their original Manifest/Module hashes were rechecked afterward.

The old AI5f Canonical 4 WAV + 5 Stem suite was not run as a current-engine gate. It is retained as historical evidence and is not silently treated as passing on the Project v3 Engine. No non-Linux Nix build or browser Plugin execution was performed.

## Function losses and handoff

Accepted losses include Project v1 rendering/editing, GM and built-in Engine
sources, beat/tempo Project rendering, old MIDI Project commands, the Sequence
Renderer runtime/cache, and old Project operation/preset discovery. No DSP
algorithm was removed from its reusable library crate. External Plugins and
ftsdk were not changed.

AA3c.3 should integrate the v3-only command/support matrix, reconcile standalone
Stem Manifest versions, run the full supported matrix, and close the AA3c
cutover. AA3d owns broader CLI/package/CI cleanup and release-artifact policy;
AA4 owns stable public validation/resolution APIs; AA5 owns Engine Mix/Gain/Pan
and explicit channel utility operations.

Historical compatibility points remain `eeef7e39dfb8a1c876282e4d43bde3eeba9b532d`
and `607aaf951457121e52c3cc3e097166b9526ce110`.
