# CY7c.6a.3 — Stateful Fuel Distribution and Memory Diagnostics

## Scope

This milestone adds opt-in diagnostics to the existing Production Wasmtime
Host and Project v2 render path. It does not change ABI v1, Project v1, Fuel
defaults/hard ceilings, DSP, or WAV output. CY7c.6b and 6c were not started.

Use `--plugin-diagnostics` with Project v2 Full Render, Node Output, Exact
Range, or Stem Render. The flag is valueless and may appear once. It implies a
JSON summary. `project validate --plugin-diagnostics` validates the option and
reports `plugin_dsp_diagnostics_collected: false`; it does not call Guest DSP.
Without the flag, the bounded detail histogram and Memory sampling are off,
while existing Fuel totals and lifecycle categories remain available.

## Schema and Fuel statistics

`fuel.diagnostics` and each `instrument_fuel[].diagnostics` are present only
when enabled. Existing Fuel fields are retained. The detailed record includes
Process attempts, failed/successful calls, Frames known to have completed,
successful Process Fuel min/max/total/mean, median/P95/P99, histogram, Process
Host elapsed nanoseconds, Manifest Guest Memory reservation, initial/max/final
linear memory, Project simultaneous aggregate peak, and histogram counter
storage bytes. Per-Node entries also identify Plugin ID/version and Instance
count.

The histogram is a fixed 65-counter array: bucket 0 is exactly zero and bucket
`i` (1 through 64) is `[2^(i-1), 2^i-1]`, with bucket 64 ending at `u64::MAX`.
Percentiles use nearest rank `ceil(p*N)` for p=0.50/0.95/0.99. The estimate is
the selected bucket's upper bound and the JSON also reports lower and upper
bounds. Host-side min/max/total/count/mean are exact, while percentile
estimates have less than 2x bucket-width uncertainty for ordinary finite
buckets (the top bucket has its explicit `u64` range). No vector grows with
Process Call Count. Counter storage is 520 bytes per Project and per Node,
excluding Rust allocator, map, and JSON overhead. CY7c.6a.4 found that the
initial CLI delta conversion replaced exact min/max with bucket bounds; the
integrated CLI now retains exact extrema for a fresh render ledger and marks
slice extrema unavailable when prior calls prevent exact recovery.

Fuel distribution includes only successful Process calls. A trapped Process
increments attempts and failed calls, and its actually consumed Fuel is still
counted by the existing lifecycle ledger, but the failed call contributes no
completed Frames and is not inserted into the successful-call histogram.
Process Call Count in the existing Fuel summary still includes the failed
attempt. Fuel per Processed Frame divides Process Fuel by the sum of known
completed Frames across Nodes. Total Guest Fuel per Processed Frame uses the
same denominator, so Create/Destroy Fuel is visible but is not mislabeled as
Process Fuel. `render_frames` remains the Project output timeline extent; it
is distinct from the summed Node Processed Frames.

For 960,000 timeline Frames through the three-Node Instrument/Effect/Fan-out
fixture, the scheduler processed 2,880,000 Node Frames. The diagnostic matrix
recorded:

| Block | Process calls | Total Fuel | Process Fuel | Max Process Fuel bucket upper bound (historical report) | Median/P95/P99 bucket upper bounds | Diagnostic Process elapsed |
|---:|---:|---:|---:|---:|---:|---:|
| 256 | 11,250 | 882,304,882 | 830,147,350 | 262,143 | 65,535 / 262,143 / 262,143 | 110.92 ms |
| 512 | 5,625 | 852,923,682 | 826,811,775 | 524,287 | 131,071 / 524,287 / 524,287 | 98.10 ms |
| 1024 | 2,814 | 839,242,034 | 826,145,994 | 1,048,575 | 262,143 / 1,048,575 / 1,048,575 | 92.89 ms |
| 2048 | 1,407 | 833,865,218 | 827,284,057 | 2,097,151 | 524,287 / 2,097,151 / 2,097,151 | 89.72 ms |
| 4096 | 705 | 834,835,362 | 831,504,695 | 4,194,303 | 1,048,575 / 4,194,303 / 4,194,303 | 87.87 ms |

All five diagnostic-on WAVs had the same SHA-256 as their diagnostic-off
counterparts: `d758983ba667ba99f5f8935f678e7ccd09dc9ee4b23bcd6626d121e878230945`.
Fuel totals also matched exactly. Per-call Fuel rises with Block Size for this
synthetic effect graph, while the Process Call count falls as expected.
The table's historical maximum column is the upper bound of the highest
occupied histogram bucket, not the exact maximum. The closure regression now
checks exact min/max against Host-observed values and separately treats only
Median/P95/P99 as bucket estimates.
One paired verification pass measured Process export time at 110.92 / 98.10 /
92.89 / 89.72 / 87.87 ms, respectively, and paired overall elapsed deltas of
143.14 / 70.63 / 33.76 / 16.54 / 0.16 ms. These paired timings remain
single-run Host observations and are not stable performance guarantees.
The subsequent regression pass again matched PCM and Fuel exactly; its elapsed
deltas varied in either direction, confirming that the one-pass timing values
are noisy rather than a fixed diagnostics cost.

## Memory definition

The Host reads Wasmtime `Memory::data_size()` after relevant Guest lifecycle
calls. This is currently committed Guest Linear Memory bytes, not live Guest
heap allocations, host RSS, or Wasmtime Engine/Module cache memory. Manifest
reservation is separate. Per-Instance initial, maximum-observed, and final
values are observed by the Host; Guest declarations are not trusted as
measurements. Project peak aggregate is the maximum sum of currently active
Instance Linear Memory sizes sampled after calls, not the sum of independent
Instance peaks. No diagnostic-only Guest call is made. Allocation/deallocation
calls are not individually sampled; their growth is seen at the following
Create/Process/Reset/Destroy/Query observation.

A synthetic Guest starting at 64 KiB and growing to 128 KiB during Process
reported 64 KiB initial and 128 KiB maximum/final. With a second simultaneous
64 KiB Instance, the observed Project peak was 192 KiB. After both Stores were
dropped the observed active final aggregate was zero. The fixture also
verified different Store state isolation and existing Memory limits.

## Diagnostics overhead and determinism

`scripts/test-cy7c2b-smoke.sh` now pairs diagnostics-off/on Project runs for
five workloads (silence, repeated Strike, dense Event, Effect chain, and
960,000-frame long render) at 256/512/1024/2048/4096 Frames. Every pair checks
PCM/WAV SHA-256 and total/Process Fuel equality. The one-pass short-run median
elapsed delta across five workloads was 12.04, 3.50, 2.32, 4.33, and 2.36 ms
for the five block sizes respectively. The 960,000-frame paired deltas were
148.34, 48.12, 46.35, 39.28, and 4.21 ms. These are single paired observations
on this host, not repeated-run confidence intervals; scheduler/OS noise is
visible (the short-run range included negative deltas). The fixed histogram
storage was 2,080 bytes for the Project plus three Nodes. More calls at small
blocks expose more Host bookkeeping, and timing should be reevaluated on other
Hosts. No deterministic output or Cache Key includes elapsed time.

The `process_guest_elapsed_nanoseconds` counter is Host wall time around the
Wasmtime Process export, including Host/Wasmtime call overhead, not pure Guest
CPU time. Overall `elapsed_ms` remains unchanged. Fuel is instruction budget,
not a time estimate.

## Validation and limits

- Histogram tests cover empty/single/equal/zero/outlier/top-bucket cases and
  nearest-rank boundaries.
- Synthetic Host tests cover Memory Grow, simultaneous Instance peak,
  successful and failed Process accounting, poisoning, and PCM/Fuel equality
  with diagnostics enabled/disabled.
- The Project v2 smoke covers Full/Repeat, Validate without Guest execution,
  Exact Range, Node, Stem, fan-out, all five block sizes, Fuel failure output
  protection, and paired diagnostics hashes/Fuel.
- Final commands passed: `nix develop -c cargo fmt --all --check`,
  `nix develop -c cargo test --workspace`,
  `nix develop -c cargo test --workspace --features functone-cli/plugin-wasmtime`,
  `nix develop -c cargo test -p functone-plugin-host --features wasmtime`,
  `nix develop -c cargo test -p functone-cli --features plugin-wasmtime project_v2::tests`,
  `nix develop -c cargo clippy --workspace --all-targets -- -D warnings`, and
  `nix develop -c cargo build --release -p functone-cli --features plugin-wasmtime`.
- `cargo check --workspace` passed for `wasm32-unknown-unknown` and
  `wasm32-wasip1`. `nix flake check` passed on x86_64-linux; the flake reports
  aarch64-linux and Darwin systems as not checked. Standard and tiny Nix
  package builds passed.
- `scripts/test-cy7c2b-smoke.sh` passed, including v2 Full/Repeat, Node, Stem,
  Exact Range, fan-out, failure output protection, and plugin-disabled CLI
  behavior. The AI5f canonical harness passed all four WAV and five Stem WAV
  Hash/Size checks; its W08 manifest WAV records also reconciled. The separate
  AI5f workflow harness completed 61 commands and its restore/range checks
  passed.
- `scripts/test-cy7c4a.py` passed with its self-built pedal-probe Guest:
  expected Q4.28 PCM matched at all five block sizes, along with Full/Node/
  Stem/Exact Range checks. This runs the pedal fixture skipped by the ordinary
  workspace test invocation.
- Render-local usage deltas retain Engine creation, Module compile, and
  Instance initialization elapsed nanoseconds; a focused test verifies each
  counter's before/after difference.
- Existing per-call/per-Instrument/per-Project Fuel defaults and ceilings are
  unchanged. Failed Process completion Frames are not inferred.
- `--plugin-diagnostics` is Project v2-only. ABI v1 render behavior and
  Project v1 parsing are unchanged.

Additional workspace, lint, WASM/WASI, Nix, and AI5f validation results are
recorded in the completion response for this commit. CY7c.6a.3 is Complete;
CY7c.6a overall remains In progress until integrated review and a
default/hard-ceiling decision. CY7c.6b and 6c remain unstarted.
