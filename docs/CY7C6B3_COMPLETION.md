# CY7c.6b.3 — ABI v2 Plugin Test/Verify Diagnostics

Status: **Complete** for ABI v2 discovery, capability reporting, and standalone
Instrument test diagnostics. CY7c.6c remains planned.

## Standalone diagnostics

`functone plugin test BUNDLE ... --plugin-diagnostics --json` now enables the
existing Project v2 `PluginExecutionDiagnostics`, 65-bucket Process Fuel
histogram, Fuel Ledger accounting, and Host-observed Guest Linear Memory
sampling. The flag is opt-in and requires `--json`. Without it the standalone
path does not collect the detailed histogram or memory samples; ordinary Fuel
totals remain available.

The standalone v2 success JSON preserves the 6b.2 fields and adds common
aliases `requested_plugin_block_frames`, `effective_plugin_block_frames`, and
the Project v2 `fuel` object. With diagnostics enabled the object includes
attempted/successful/failed Process counts; exact total/min/max/mean; bounded
median/P95/P99 estimates with histogram bucket bounds; successful Process
frames and Fuel-per-frame values; lifecycle Fuel; configured instance/project
budgets; initial, maximum, and final Linear Memory; Manifest reservation; and
Project aggregate peak Linear Memory. Timing covers Host-observed execution
and initialization; it is diagnostic and not deterministic. Percentiles are
nearest-rank estimates represented by fixed histogram buckets, not exact
samples. Definitions and Memory limits are shared with
[Project Format v2](PROJECT_FORMAT_V2.md).

Diagnostics on/off tests produced byte-identical PCM24 WAV output and equal
total Guest Fuel. The existing block matrix 256/512/1024/2048/4096 retained
standalone/Project PCM24 equality and Process counts 375/188/94/47/24 for the
96,000-frame synthetic schedule.

## Structured failures

When ABI v2 standalone testing is requested with `--json`, failures print a
JSON report to stdout and still exit nonzero. The report has `status: "error"`,
`code`, `message`, Plugin/Manifest/ABI identity where known, `stage`, and
nullable `budget_kind`, `process_block_start_frame`, and `frame_count`. Fuel
failures additionally retain the existing `fuel_diagnostic` and, when enabled,
the observed execution diagnostics. No guessed in-call sample offset is
reported. Invalid input, invalid Bundle, unsupported capability, resource
limit, Guest trap, invalid output, and Fuel exhaustion are distinct codes.
Trap cleanup cannot replace the original error. Failed output is not
published and an existing destination is preserved.

Example Fuel failure (values are illustrative; actual usage is Host-measured):

```json
{
  "status": "error",
  "code": "plugin_fuel_exhausted",
  "plugin_id": "org.functone.cy7c1.resonator",
  "plugin_version": "0.1.0",
  "manifest_version": 2,
  "abi_version": 2,
  "stage": "process",
  "budget_kind": "per_call",
  "process_block_start_frame": 0,
  "frame_count": 256,
  "fuel_diagnostic": { "code": "plugin_fuel_exhausted" }
}
```

## Discovery capability semantics

Version-aware inspect/info/verify/list distinguish Manifest validity, Module
structure validation, declared capabilities, and executability by the current
Host, standalone Instrument test, and Project v2 renderer. Inspect validates
WASM structure but does not call Guest Create/Process/Reset/Destroy/Query.
Info and Verify validate Bundle integrity and hashes without Guest DSP or
claiming runtime success. Verify reports the scope as Manifest and Module hash
integrity; `module_structure_validated` is false there. A declared Stereo
port, external Asset requirement, unsupported Event, or unsupported Kind is
not reported as executable merely because it appears in a valid Manifest.
Tiny builds can verify Bundles but report runtime execution as disabled.

The bounded version probe is only a dispatch hint. The matching complete v1
or v2 validator is always run; there is no cross-version fallback. Malformed
Manifest v2 Bundles with an identifiable bounded v2 header produce structured
test errors. If the version itself is missing or malformed, the CLI preserves
the explicit version-validation error rather than guessing ABI v2.

## Verification

`scripts/test-cy7c6b2-standalone.sh` passed with the added diagnostics parity,
structured invalid Event/Manifest and capability refusal cases. It also covers
Fuel exhaustion, output protection, block clamp, all five block sizes, and
standalone/Project PCM24 equality. Additional full Workspace, strict Clippy,
Native/WASM/WASI and Nix regression checks completed as follows:

- `cargo fmt --all --check` passed.
- Workspace tests passed with Plugin support disabled and enabled.
- Strict Clippy passed in both Plugin configurations.
- Native release builds passed in both Plugin configurations.
- `wasm32-unknown-unknown` and `wasm32-wasip1` checks and release builds passed.
- `nix flake check` and standard/Tiny Nix package builds passed.
- CY7c.2b Project v2 smoke, CY7c.4a pedal, and CY7c.6b.2 standalone
  integration scripts passed.
- AI5f canonical regression passed: all 4 WAV and 5 Stem files matched their
  recorded SHA-256 and byte sizes.
- `git diff --check` passed.

The smoke scripts used synthetic public fixtures. No external Piano,
Cymbalium, or SF2 Bundle was imported. The full combined historical test
matrix was not independently rerun as one command; the checks above are the
commands executed for this change.

Known limits: standalone testing executes ABI v2 Instrument only. Effects and
Resonators are discoverable and their declared Project v2 support is reported,
but they are not standalone Instrument tests. Stereo execution remains
unsupported and CY7c.6c is not started.
