# CY7c.6a — Stateful Runtime Controls and Diagnostics

Status: Complete. CY7c.6a.1 through 6a.4 are integrated and reviewed. This
closure does not implement CY7c.6b or CY7c.6c.

## Final policy decision

The established defaults and ceilings remain unchanged:

| Policy | Default | Hard ceiling |
|---|---:|---:|
| Stateful Host block ceiling | 4096 frames | ABI/Host 4096 frames |
| Per Guest call Fuel | 10,000,000 | 1,000,000,000 |
| Per Instance cumulative Fuel | 1,000,000,000,000 | 10,000,000,000,000 |
| Per Project cumulative Fuel | 10,000,000,000,000 | 100,000,000,000,000 |

4096 is an ABI/Host ceiling, not a universally safe Plugin recommendation.
The optional `--plugin-block-frames` setting accepts 256, 512, 1024, 2048,
or 4096 and is clamped to all selected Manifest limits in the target's
dependency closure. The same effective value is used in Instrument Create
Config and Process scheduling. 1024 frames remains an explicit candidate for
heavy Instruments, not a changed general default. Fuel remains finite and is
an instruction budget, not a wall-clock timeout. The 2B/5B per-call proposals
were not adopted or tested; changing the hard ceiling requires a separate
safety evaluation with higher-cost Guests.

## Integrated contract review

The existing Production Wasmtime Host and `PluginFuelLedger` remain the only
execution/accounting path. Project v2 Full, Node, Exact Range, and Stem use the
same scheduler and bounded block policy. Create and Process agree on the
effective maximum; Event offsets remain block-relative, a boundary Event goes
to offset zero in the next block, same-frame Events retain sequence order,
and Persistent DSP state continues across blocks. Pedal and Reset behavior,
Audio DAG topological order, Fan-out reuse, and render-target State isolation
remain covered by the existing synthetic tests.

The per-call budget is the minimum of the configured per-call value and the
remaining Instance and Project budgets. Reset and Destroy do not replenish
cumulative budgets; recreate uses the stable Node budget key. The Project
ledger is shared by the Plugin execution in a render operation. A failed
Guest call records consumed Fuel once, poisons that Instance, and does not
infer a completed frame count. Destroy is accounted before atomic publication.
Fuel/Resource failures do not publish partial audio or replace protected
outputs. Validate performs Bundle/Module and resource preflight without Guest
DSP.

The default detailed diagnostic histogram is exactly 65 log2 buckets, with
bounded counters rather than per-call samples. Review found that its public
Serde shape used a `Vec`, so malformed JSON could deserialize with another
length, and CLI delta aggregation used `zip`, which would silently truncate a
malformed vector. Deserialization now rejects any supplied histogram whose
length is not 65; absent histogram fields receive 65 zero counters. Default
construction also allocates the fixed shape. Delta aggregation refuses to
emit a malformed detailed histogram while retaining independently valid Fuel
totals. Regression tests cover short and long serialized histograms and the
merge boundary. No normal render path produces malformed data.

The review also found that the initial CLI delta conversion reported highest
and lowest occupied bucket bounds as `process_fuel_min`/`process_fuel_max`,
although the Host already had exact observed extrema. Fresh Project render
summaries now preserve the exact Host-observed values. A delta after earlier
calls reports extrema as unavailable because the bounded histogram cannot
recover exact extrema for only that slice. Percentiles remain explicitly
bucket estimates. Per-Instance records use exact local extrema.

Successful Process Fuel is measured from Wasmtime's consumed-Fuel delta.
Maximum/minimum/count/total are exact; nearest-rank Median/P95/P99 report the
log2 bucket upper bound plus bounds. Successful Process calls alone contribute
histogram samples and completed frame counts. Failed attempts contribute
attempt/failure count and consumed lifecycle Fuel, without a guessed sample
offset. Process Fuel per Frame uses the sum of successfully processed Frames
across Nodes; total Guest Fuel per Frame uses that same denominator and
includes lifecycle Fuel in the numerator. Project timeline output Frames
remain a separate field.

Node usage is the accumulated delta for each stable Project Node ID. Summing
Node lifecycle Fuel and histograms reconciles to the corresponding Project
ledger for a render target. Stem execution shares one operation ledger across
its target renders; per-`(stem_node_id, node_id)` records represent each
target's own execution delta, and their sums reconcile to the Stem operation
ledger. Node budget keys remain independently bounded at 1024; overflow is a
Resource failure before partial Fuel counter updates.

Memory reports Manifest reservation separately from Host-observed Wasmtime
`Memory::data_size()` (committed Guest Linear Memory). Per-Instance initial,
maximum-observed, and final values are sampled after Guest calls. The Project
peak is the largest sum of simultaneously active Instance memories at those
observation points, not a sum of independent Instance peaks. This is not live
Guest heap allocation, host RSS, or Wasmtime Module/Engine cache memory. No
extra Guest call is used for measurement. A Memory Grow regression observes
64 KiB initial and 128 KiB maximum/final; with another live 64 KiB Instance,
the aggregate Project peak is 192 KiB.

## Existing measurements and evidence boundaries

The tracked synthetic Instrument plus two-Effect graph at 960,000 timeline
Frames processed 2,880,000 aggregate Node Frames. At 256/512/1024/2048/4096
block sizes it used 11,250/5,625/2,814/1,407/705 successful Process calls.
The recorded total Fuel values were 882,304,882 / 852,923,682 / 839,242,034 /
833,865,218 / 834,835,362, respectively. The old 4096-frame maximum shown in
the 6a.3 summary, 4,194,303 Fuel, was the upper bound of the highest occupied
histogram bucket, not the exact maximum. A final dense-event smoke observed an
exact 4096-frame maximum of 5,203,555 Fuel. The PCM24 SHA-256 was
`d758983ba667ba99f5f8935f678e7ccd09dc9ee4b23bcd6626d121e878230945` at all
five sizes. Detailed diagnostics on/off runs also matched WAV bytes and Fuel
totals. These measurements describe the tracked synthetic graph, not general
polyphony or a universal Plugin cost bound. Host elapsed-time deltas varied
with scheduler noise and are observational only.

The prior lifecycle accounting work separately verified Create, Process,
Reset Export, Destroy, Allocation/Deallocation, and Other Guest Fuel, with
Reset Event charged to Process. Fuel exhaustion coverage distinguishes
per-call, per-Instance, and per-Project limits, records the failing lifecycle
stage and Process block start/count where known, and does not make another
Guest call to build a diagnostic.

An independent piano-project report informed the review but was not treated
as a general Plugin bound or independently reproduced evidence. Its reported
high-polyphony exhaustion does not justify changing global defaults. The
tracked synthetic resonator has no polyphony. No external Piano, Cymbalium,
SF2 PCM, Bundle, or WASM was imported for this closure.

## Regression

Combined validation passed:

- `nix develop -c cargo test --workspace`
- `nix develop -c cargo test --workspace --features functone-cli/plugin-wasmtime`
- `nix develop -c cargo test -p functone-plugin-host --features wasmtime`
- `nix develop -c cargo clippy --workspace --all-targets -- -D warnings`
- `nix develop -c cargo clippy --workspace --all-targets --features functone-cli/plugin-wasmtime -- -D warnings`
- `nix develop -c cargo fmt --all --check`
- Native Release builds with Plugin support disabled and enabled
- `wasm32-unknown-unknown` and `wasm32-wasip1` workspace checks and Release builds
- `nix flake check`, `nix build .#functone --no-link`, and `nix build .#functone-tiny --no-link`
- `nix develop -c bash scripts/test-cy7c2b-smoke.sh`
- `nix develop -c python3 scripts/test-cy7c4a.py`
- `nix develop -c python3 benchmarks/ai6b4a/run_canonical_regression.py --binary target/release/functone --output /tmp/cy7c6a4-ai5f-results.json`
- `git diff --check`

These cover CY7c.2b/4a/5a/5b, CY7c.6a.1/2/3, ABI v1 and Project v1
regression, Full/Repeat, Node/Stem, Exact Range, Fan-out, diagnostics on/off
PCM and Fuel equality, exact lifecycle and Node/project Fuel identities,
65-bucket accounting, Memory Grow, Fuel exhaustion diagnostics, output
protection, and Validate's no-DSP contract. AI5f's four canonical WAVs and
five canonical Stem WAVs matched expected hashes and byte sizes; W08 manifest
WAV records reconciled. Nix ran on `x86_64-linux`; the flake omitted
`aarch64-linux` and both Darwin systems as incompatible/unverified.

## Remaining limits and handoff

- Diagnostic Memory is sampled committed Linear Memory, not RSS or live heap.
- Failed Process output is atomic, but its exact within-block completion Frame
  is unknown and is deliberately not inferred.
- Percentiles are bounded bucket estimates, not exact order statistics.
- Render elapsed and Process elapsed include Host/Wasmtime call overhead and
  are not deterministic performance guarantees.
- Existing synthetic measurements do not establish safe limits for arbitrary
  high-polyphony Instruments; current finite hard ceilings remain in force.
- CY7c.6b remains planned for version-aware Plugin CLI inspection/testing of
  Manifest v2. CY7c.6c remains planned for Stereo Stateful Project output.

CY7c.6a is closed without changing ABI v1, Project v1, DSP, PCM output
contracts, or Fuel defaults/ceilings.
