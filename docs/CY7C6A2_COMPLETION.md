# CY7c.6a.2 — Stateful Fuel Budget and Lifecycle Accounting

## Result

CY7c.6a.2 is complete. ABI v2 uses the existing Wasmtime Host, runtime, and
`PluginFuelLedger`. No new Host or Fuel implementation was introduced. Fuel
defaults, hard ceilings, Plugin ABI records, Project Format, and audio output
contract are unchanged. CY7c.6a overall remains In progress because 6a.3 is
not started; 6b and 6c remain untouched.

## Fuel contract

| Budget | Default | Hard maximum | CLI |
|---|---:|---:|---|
| One Guest call | 10,000,000 | 1,000,000,000 | `--plugin-fuel-per-call` |
| One v1 Note / v2 Instrument lifetime | 1,000,000,000,000 | 10,000,000,000,000 | `--plugin-fuel-per-note` |
| One Project render operation | 10,000,000,000,000 | 100,000,000,000,000 | `--plugin-fuel-total` |

Before every metered Guest call the Host gives Wasmtime the minimum of the
configured per-call value, remaining Instance budget, and remaining Project
budget. These counters are finite and checked for integer overflow. Reset,
Destroy, and reconstructing an Instance do not replenish the cumulative
budgets. For v2 the stable Project Node ID is the Instance budget key; two
different Nodes remain independent while the Project ledger is shared. The
v1 `per-note` meaning remains a Note lifetime budget.
The Host-side Node-key map is bounded to 1,024 distinct identities per ledger;
attempting to exceed it fails without partially updating Fuel counters.

When multiple budgets are equally limiting, diagnostics use the stable
priority `per_call`, then `per_instrument`, then `per_project`. If no Fuel is
available before entering Guest code, consumed Fuel for that attempted call
is zero. Fuel is an instruction budget, not a wall-clock timeout.

## Guest execution and accounting

| Work | Metered Guest operation | Usage category | Notes |
|---|---|---|---|
| Module compilation and export type lookup | No Guest call | Host work, not Fuel | Module hash and structure checks still happen before reuse. |
| Wasmtime instantiate, including any start section | Guest execution, if present | Other | Imports remain prohibited by the Plugin contract. |
| ABI/version check | Guest export | Other | This is a Guest call, not the Plugin `Create` export. |
| `functone_alloc` / `functone_dealloc` | Guest exports | Allocation | Host-side buffer preparation itself is not Guest Fuel. |
| v2 Instrument Create | `functone_v2_instrument_create` | Create | Accounting begins at the export call. |
| v2 Instrument or Audio Process | `functone_v2_process` | Process | A Reset Event is part of this call and remains Process Fuel. |
| v2 Reset Export | `functone_v2_reset` | Reset | Separate from a Reset Event. |
| v2 Destroy Export | `functone_v2_instrument_destroy` | Destroy | Not called after a poisoned Instance. |
| Query and remaining Guest exports | Guest exports | Other | Query remains bounded and metered. |
| Trap cleanup | No Guest cleanup after poisoning | No additional category | Preserve the first trap; do not risk replacing it with cleanup failure. |

The call's available budget is set immediately before that Guest operation.
After return or trap, Wasmtime's remaining Fuel is read and the delta is
recorded once before the error is propagated. A trapping call is therefore
included in its stage bucket. The additive usage fields are
`create_fuel`, `process_fuel`, `reset_fuel`, `destroy_fuel`,
`allocation_fuel`, `other_fuel`, `total_consumed`, `guest_call_count`, and
`process_call_count`. For successful execution, total equals the sum of the
six lifecycle buckets. Existing JSON fields remain; `reset_fuel` is additive.
v1 diagnostics omit v2-only optional fields to retain their previous shape.

Project v2 diagnostics preserve the existing `code`/`message` envelope and
add a parsed `fuel_diagnostic` object on Fuel exhaustion. It includes Plugin
ID/version, Node ID when available, stage, budget kind, configured and
effective call budget, Instance and Project consumed/limit values, frame count,
and failing Guest call location. For a failed Process call it reports the
block start frame and block size. It does not infer a sample position inside
the failed block. Create/other calls have no Process block position. No extra
Guest call is made to construct a diagnostic.

## Ledger scope and isolation

The Project v2 renderer passes one `PluginFuelLedger` through all Plugin
Nodes in a render target. Full Render, Node Output, and Exact Range each begin
their own render operation and ledger under the existing CLI contract; Exact
Range reconstructs required state from frame zero. A Stem Render operation
shares its Project ledger across the selected Stem renders. Guest Store and
DSP state remain Instance-local. The compiled Engine/Module cache is separate
and remains usable after a Guest Instance traps.

v2 `InstrumentInstanceV2::fuel_usage()` returns that Instance's local usage;
the shared ledger snapshot remains the aggregate for its render operation.
The Project v2 report accumulates each Node's deltas around its Create,
Process, and Destroy operations. Destroy is accounted before successful
publication; a failed render leaves an existing output untouched.

## Boundary and regression tests

Host tests cover:

- Create, Process, Reset Export, and Destroy exhaustion, including actual
  consumed Fuel on a trapping call.
- Reset Event being charged to Process, while Reset Export is charged to
  Reset.
- Per-call, per-Instrument, and per-Project exhaustion classification.
- Stable Node budget across destroy/recreate; Reset does not refill it.
- Process-block start and frame count on Process exhaustion, with poisoned
  Instance isolation and a subsequent independent Guest still running.
- The successful lifecycle sum identity, allocation/deallocation category,
  and Guest call/process counts.

The Project v2 smoke test additionally checks structured JSON Fuel errors for
all three CLI budgets, output protection on failure, and the same Project
ledger over an Instrument plus a two-Effect fan-out graph. The test uses only
tracked synthetic WASM Guests.

## Block Size × Fuel measurements

Measurement command: `nix develop -c bash scripts/test-cy7c2b-smoke.sh`.
The tracked synthetic graph uses one CY7c.1 Resonator and two CY7c.5a Audio
Probe Effect instances. Each successful workload is 48 kHz mono PCM24. Times
are local Host elapsed milliseconds from JSON and are observational, not a
performance guarantee. All five block sizes produced identical PCM hashes
within each workload. Reset Event Fuel is included in Process Fuel; this
matrix has no Reset Export, so its Reset Export Fuel is zero.

| Workload | Frames | 256: calls / Fuel / ms | 512: calls / Fuel / ms | 1024: calls / Fuel / ms | 2048: calls / Fuel / ms | 4096: calls / Fuel / ms | PCM24 SHA-256 (all sizes) |
|---|---:|---:|---:|---:|---:|---:|---|
| Silence (no Events) | 96,000 | 1,125 / 87,442,025 / 746 | 564 / 84,453,017 / 725 | 282 / 82,950,521 / 719 | 141 / 82,199,273 / 715 | 72 / 81,831,641 / 709 | `10cd7a29c453b67f36e414ecad8cea64e940cd9ddbf71b794d8a4eda952bdfb9` |
| Repeated Strike | 96,000 | 1,125 / 88,112,807 / 746 | 564 / 85,297,623 / 770 | 282 / 83,907,255 / 717 | 141 / 83,389,479 / 719 | 72 / 84,412,439 / 713 | `19fe0071a1d7ebcb3e86b32b3e4ef667627b4db9dd6124e018c45671a1d98f30` |
| Dense Strike Events (375 strikes) | 96,000 | 1,125 / 119,919,952 / 762 | 564 / 127,390,228 / 739 | 282 / 131,144,592 / 727 | 141 / 133,021,772 / 720 | 72 / 133,940,392 / 718 | `634b9f24098ac1c2876e1ff8e32fc9974908d0be35cae97e0d82b9085433ae02` |
| Instrument → Effect → Effect | 96,000 | 1,125 / 88,112,807 / 752 | 564 / 85,297,623 / 736 | 282 / 83,907,255 / 738 | 141 / 83,389,479 / 730 | 72 / 84,412,439 / 714 | `5d6e1d56c7a50a2fab7ebdc605c37c19eb6ecfa3eea45ac70986aa9d2cc6587a` |
| Long repeated-strike render | 960,000 | 11,250 / 882,304,882 / 1,667 | 5,625 / 852,923,682 / 1,494 | 2,814 / 839,242,034 / 1,407 | 1,407 / 833,865,218 / 1,339 | 705 / 834,835,362 / 1,310 | `d758983ba667ba99f5f8935f678e7ccd09dc9ee4b23bcd6626d121e878230945` |

Create Fuel was 1,314 and Destroy Fuel 340 across the three-Instance graph
for each run; `other_fuel` was 6. Allocation Fuel fell from about 5.2M at 256
frames to 0.35M at 4096 because smaller blocks require more Guest buffer
alloc/dealloc calls. The 96k-frame runs took about 0.71–0.77 seconds and the
960k-frame runs about 1.31–1.67 seconds on this machine. The 960k test actually
rendered all frames, accumulated 0.83–0.88B Fuel, and stayed below the finite
Project budget. It is a long-duration test, not an exhaustion test.

The Resonator is stateful but not polyphonic; dense Events measure repeated
Strike handling, not high-polyphony cost. No claim is made about worst-case
Plugin cost. The fixture did not consume enough in one call to test a 1B
per-call operation, and 2B/5B candidates exceed the current hard ceiling and
were not run. Host timing variation is visible and must not be used to infer
Fuel. Fuel distribution/max-per-call and committed Guest memory remain 6a.3
work.

## Validation and constraints

- `nix develop -c cargo fmt --all --check`: passed.
- `nix develop -c cargo test --workspace`: passed.
- `nix develop -c cargo test --workspace --features functone-cli/plugin-wasmtime`:
  passed, including the Host fuel boundary tests and the complete CLI test set.
- `nix develop -c cargo test -p functone-plugin-host --features wasmtime v2_`:
  passed (11 tests).
- `nix develop -c cargo test -p functone-cli --features plugin-wasmtime
  project_v2::tests::fuel_failure_report_keeps_structured_v2_diagnostic`:
  passed.
- `nix develop -c bash scripts/test-cy7c2b-smoke.sh`: passed, including all
  block-size PCM comparisons, CLI budget failure diagnostics, Project v2
  Full/Repeat/Exact/Node/Stem, Effect, Fan-out, and disabled-Plugin behavior.
- `nix develop -c python3 scripts/test-cy7c4a.py`: passed; production pedal
  Guest output matched at 256, 512, 1024, 2048, and 4096 frames.
- AI5f canonical regression via
  `nix develop -c python3 benchmarks/ai6b4a/run_canonical_regression.py ...`:
  passed for four WAVs and five Stem WAVs, with SHA-256 and size equality;
  the generated Stem manifest references also matched the WAV files.
- Strict Clippy passed with and without
  `functone-cli/plugin-wasmtime` (`--workspace --all-targets -- -D warnings`).
- Native Release workspace builds passed with and without
  `functone-cli/plugin-wasmtime`.
- WASM `wasm32-unknown-unknown` check and Release build passed. WASI
  `wasm32-wasip1` Debug and Release smoke builds and both Wasmtime runs passed.
- `nix flake check` passed; it omitted `aarch64-darwin`, `aarch64-linux`, and
  `x86_64-darwin` as incompatible systems. Standard and tiny Nix package builds
  passed on the available `x86_64-linux` host.

The smoke run showed the same Full/Repeat PCM24 SHA-256
`5d6e1d56c7a50a2fab7ebdc605c37c19eb6ecfa3eea45ac70986aa9d2cc6587a` for the
two-Effect Project. It also verified that authorization/Fuel/Resource failures
do not replace protected output. The Project smoke's explicit per-call,
per-Instrument, and per-Project settings remained within the existing ceilings;
the expected limited-budget runs failed with structured diagnostics.

## Deferred

CY7c.6a.3 owns per-Process Fuel maxima/distribution and committed linear-memory
diagnostics. No defaults or hard ceilings changed. The current synthetic
fixture does not model polyphony, a private piano bundle was not imported, and
2B/5B per-call ceilings were not tested. CY7c.6b/6c were not started.
