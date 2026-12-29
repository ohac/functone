# Plugin Resource Policy — Fuel Configuration and Diagnostics

## Result

Project Plugin execution now has finite Host-controlled per-call, per-Note,
and per-Project Fuel budgets. The default remains the historical
10,000,000 Fuel for each Guest export call. `plugin test --fuel N` remains
available and uses the same per-call safety ceiling. Plugin ABI v1, Project
Format, Memory limits, Plugin Impure classification, and the rule that
validation does not execute Guest DSP are unchanged.

## Policy and CLI

| Budget | Default | Maximum | CLI option |
|---|---:|---:|---|
| Each Guest export call | 10,000,000 | 1,000,000,000 | `--plugin-fuel-per-call N` |
| One Plugin Note/Instance, cumulative | 1,000,000,000,000 | 10,000,000,000,000 | `--plugin-fuel-per-note N` |
| One Project render, cumulative | 10,000,000,000,000 | 100,000,000,000,000 | `--plugin-fuel-total N` |

Values must be positive and within the ceilings. The call budget is additionally
clamped to the remaining Note and Project budgets before every Guest export.
The cumulative budgets count ABI/version checks, instantiate-time allocation,
create, process, destroy, and related Guest exports. The Project ledger is
shared across Plugin Notes for Full Render, Exact Range, Node Output, and Stem
Render. A render stops when any applicable budget is exhausted. The separate
`ResourceProfile` limits and 64 MiB Guest Memory ceiling remain unchanged.

These are Wasmtime instruction budgets, not wall-clock deadlines. They do not
bound Module compilation or other host-side work. Plugin source is still
Impure and is not stored in the persistent Sequence Renderer cache.

Successful JSON render summaries include aggregate Fuel by export stage,
process/call/instance counts, and Engine/Module/Instance initialization wall
time. Fuel failures use diagnostic code `plugin_fuel_exhausted` and report
Plugin ID/version, stage, configured and available call budget, consumed Fuel,
Note and Project totals, Process block frame count, voice start frame,
frequency, and a CLI remediation. ABI v1 has no stable Project Note identifier;
the Voice Context is the available Note locator. The Fuel number is not an
exact instruction count for a call that traps: Wasmtime reports the exhausted
budget, so the diagnostic records the budget consumed up to exhaustion.

## Measurement findings

Measurements below use local bundles and are diagnostic evidence, not portable
performance guarantees. No external Sample or Bundle was added to this
repository.

### SF2 — TimGM6mb

The SoundFont preset table uses 0-based program values. The relevant actual
entries are Program 48 `Strings CLP` and Program 52 `Choir Aahs` (the common
1-based display labels would be 49 and 53). The local source used for this
investigation had SHA-256
`82475b91a76de15cb28a104707d3247ba932e228bada3f47bba63c6b31aaf7a1`.
No TimGM content was copied into the Functone repository.

| Test | Frames | Policy | Result and measured Fuel |
|---|---:|---:|---|
| Strings CLP, direct Plugin test | 6,000 | default 10M/call | Trapped in `process` on a 2,048-frame call. Create had used 3,004; the failing call exhausted 10,000,000. |
| Strings CLP, direct Plugin test | 6,000 | 100M/call | Success; total 40,338,297 (create 3,004; process 40,333,208; destroy 515; allocation 1,568; other 2), 3 process calls. |
| Choir Aahs, direct Plugin test | 96,000 | default 10M/call | Trapped in `process` on a 2,048-frame call; accumulated 312,919,977 Fuel before the failing call. |
| Choir Aahs, direct Plugin test | 96,000 | 100M/call | Success; total 454,997,483 (create 2,982; process 454,975,168; destroy 515; allocation 18,816; other 2), 47 process calls. |

Strings CLP contained 16 unique extracted samples (704,790 extracted PCM
bytes; WASM 725,192 bytes). Choir Aahs contained 15 samples (291,986 PCM
bytes; WASM 312,918 bytes). The small Create cost compared with the failing
Process call rules out PCM-size-proportional Create work as the cause for
these two observed traps. Inspection of the SF2 guest also shows its embedded
PCM is static module data; Create validates context and selects active zones,
while sample reads occur during Process. There is no per-Note PCM decode,
copy, or Sample SHA-256 in Guest Create. Bundle/Module hash verification is
Host-side and occurs before Guest execution.

For a four-Note Strings CLP Project render at 48 kHz / 96,000 frames with a
100M per-call override, render succeeded in about 128 ms. The four instances
used 139,734,509 total Fuel (create 12,394; process 139,713,775; destroy
2,060; allocation 6,272; other 8), 12 process calls, 79.17 ms aggregate Module
compile time and 0.95 ms aggregate instance initialization. Sampled peak RSS
was 16,964 KiB. WAV SHA-256 was
`d614f93eeb66c2c6fbcc44d3483bf39d47a46601be98b6a0b3d2b74ad7daa8a8`.
Node Output Exact Range and Stem Output produced the same PCM hash. Repeated
render with the same inputs also matched. Project validation completed without
Guest execution. The Choir result shows that its long duration drives repeated
Process cost; a 96,000-frame single Note crosses the default call limit even
though Create used only 2,982 Fuel.

### Cymbalium ABI v1 bundles

The local Cymbalium checkout was inspected read-only at a revision containing
the requested 9dad281 baseline. Its SIMD128 bundles were exercised using
Functone Host, without changing Cymbalium or Functone's ABI.

| Probe | Frames | Fuel policy | Result |
|---|---:|---:|---|
| Plate 32 | 128 | default | Success, total 1,291,381; create 807,825; process 462,941; destroy 15,037; allocation 5,576. Module compile about 514 ms. |
| Plate 128 | 128 | default | Success, total 3,468,650; create 1,931,255; process 1,515,389; destroy 16,182; allocation 5,822. Module compile about 531 ms. |
| Plate 128 P08 Project | 66,001, 3 Notes | default | Success, total 504,651,819; create 5,793,765; process 498,581,928; destroy 42,423; allocation 233,697; 81 process calls. About 2.18 s CLI render and 1.60 s aggregate Module compilation. |
| Natural Ride 512 Modes | 54,001, 1 Note | default | Trapped in `create`, exhausting 10M. |
| Natural Ride 512 Modes | 54,001, 1 Note | 60M/call | Success, total 681,727,057; create 14,879,550; process 666,752,446; destroy 17,301; allocation 77,758; 27 process calls. Module compile about 519 ms. |
| Natural Ride 512 Modes | 128 | 60M/call | Success, total 38,681,506; create 14,879,550; process 23,778,991; destroy 17,703; allocation 5,260. |
| Classic Ride 512 Modes | 128 | 100M/call | Success, total 27,224,428; create 14,806,772; process 12,394,179; destroy 17,639; allocation 5,836. |
| Crash 16 Thin | 128 | default 10M/call | Trapped in `create`; the call exhausted 10M Fuel after the 1,046-Fuel ABI/version work. |
| Crash 16 Thin | 128 | 500M/call | Success; total 25,407,684 (create 14,908,733; process 10,475,686; destroy 17,793; allocation 5,470), one process call. Module compile about 534 ms. |
| Crash 18 Medium | 128 | default 10M/call | Trapped in `create`; same 10M call exhaustion pattern. |
| Crash 18 Medium | 128 | 500M/call | Success; total 25,187,239 (create 14,902,361; process 10,261,495; destroy 17,898; allocation 5,483), one process call. Module compile about 522 ms. |
| Dual-Shell Hi-Hat | 128 | default 10M/call | Trapped in `create`; same 10M call exhaustion pattern. |
| Dual-Shell Hi-Hat | 128 | 500M/call | Direct Plugin test succeeded; total 51,571,573 (create 14,234,848; process 37,289,129; destroy 41,950; allocation 5,644), one process call. Module compile about 507 ms. |

For a same-input Plate 128 / 128-frame probe, scalar used 4,010,899 Fuel
(Create 1,933,610; Process 2,055,283) and SIMD128 used 3,412,866 (Create
1,931,255; Process 1,459,605). Both produced WAV SHA-256
`053986e574a0c7e7367ba2d71c33f5702408187759c6412744a4305b345997e3`.
The sampled process wall times were 1.07 s scalar and 1.09 s SIMD128; module
compilation dominated these short probes (519 ms / 537 ms). Sampled peak RSS
was 39,504 KiB / 40,540 KiB. This is one short, warmed/local measurement and
does not establish a general scalar/SIMD speed ranking. RSS was sampled from
Linux `/proc/<pid>/status`; it is not a Wasmtime Guest Memory high-water mark.

The 128-frame direct probes cover all seven named Cymbalium bundles. A longer
Hi-Hat Project render did not complete: the Guest trapped with a panic
backtrace ending in `functone_dealloc`, not a Fuel exhaustion. The configured
500M one-call allowance is therefore enough for the short direct test but is
not proof that the reported production arrangement runs successfully. The
reported >400M Hi-Hat figure is a passing/configuration report, not a measured
exact consumption. Fuel usage reported here is actual Wasmtime store Fuel
consumption where available, unlike a configured passing threshold.

### Conclusions and cost boundaries

The SF2 Strings CLP report's Create hypothesis was not borne out: measured
Create was ~3K Fuel, and Process exhausted its 10M per-call budget. Cymbalium
is Plugin-specific: Ride Natural needed about 14.9M Fuel in Create and also
used substantial Process Fuel. Plate Create costs were 0.8–1.9M in short
probes. No single raised default is appropriate across these Plugins.

Today a new Wasmtime Engine and Module are created for each Plugin Note. Local
measurements show roughly 20 ms Module compile per SF2 Note and about 0.5 s
per Cymbalium Note. This host-side work is not counted as Guest Fuel. Therefore
many Notes multiply Engine/Module setup cost even when PCM data is unchanged.
Future optimization candidates are a hash-keyed, immutable Module/Engine cache
and a validated immutable module artifact shared across Note Instances. These
must preserve explicit Bundle identity, isolation, deterministic behavior,
memory/resource bounds, and failure isolation; this change does not add them.

## Reproduction

With a locally available, legally usable SoundFont, the SF2 compiler can
extract the relevant preset and produce a bundle outside the repository. For
example, use its `extract --programs 48` and `compile` commands with explicit
`--all-zones --approximate --downmix-stereo` options as appropriate to the
source's zones. Then run:

```sh
functone plugin inspect /path/to/bundle --json
functone plugin test /path/to/bundle --sample-rate 48000 --frames 6000 \
  --frequency 440 --velocity 0.8 --seed 1 --json
functone plugin test /path/to/bundle --sample-rate 48000 --frames 6000 \
  --frequency 440 --velocity 0.8 --seed 1 --fuel 100000000 --json
functone project validate project.json --plugin-bundle PLUGIN_ID=/path/to/bundle
functone project render project.json --plugin-bundle PLUGIN_ID=/path/to/bundle \
  --plugin-fuel-per-call 100000000 --json -o /tmp/plugin-render.wav
```

The exact extraction selection and approximation flags depend on the
SoundFont; do not copy Bundles containing copyrighted Samples into a public
repository or cache without rights to do so.

## Verification and limitations

- `cargo test -p functone-plugin-host --features wasmtime`: passed, including
  cumulative Project Fuel, per-export usage, and trap isolation tests.
- `cargo test -p functone-cli --features plugin-wasmtime
  plugin_fuel_option_tests`: passed for default/override/duplicate/malformed
  render policy options.
- `cargo test --workspace` and `cargo test --workspace
  --features functone-cli/plugin-wasmtime`: passed. The Plugin-enabled
  integration run exercises Full Render, Node Output, Exact Range, Stem, Fuel
  failure output protection, and JSON/Manifest accounting. Tests use isolated
  Plugin stores; the repository's local user store is not modified.
- `cargo clippy --workspace --all-targets -- -D warnings` and the corresponding
  `--features functone-cli/plugin-wasmtime` run: passed. `cargo fmt --all
  --check`, Native Release, Plugin-enabled Native Release, and Release builds
  for `wasm32-unknown-unknown` / `wasm32-wasip1`: passed.
- `nix flake check`, `nix build .#functone .#functone-tiny --no-link`: passed
  on x86_64-linux. Flake check explicitly omits aarch64-linux and macOS
  systems; those remain unverified.
- Real local TimGM SF2 Host tests: direct test, Project Validate/Render,
  re-render, Exact Range Node Output, and Stem were exercised as recorded
  above. MuseScore General was not locally available, so its reported preset
  behavior needs a rerun with the user's licensed local file.
- Cymbalium direct probes and P08 render were run; Crash and Hi-Hat full
  integration cases remain unverified.
- No claim is made about wall-clock guarantees, exact cross-machine timing,
  fuel behavior on other Wasmtime versions, or non-x86_64 targets.

The Plugin ABI remains stateless per Note: every Note gets a new Instance.
Long-running or strongly sample-heavy Sources may need higher explicit
per-call budgets and can accumulate substantial Module compile time. A
persistent/running Plugin ABI and shared runtime Assets remain separate future
design work and are not part of this policy change.

## CY7c.6a.2 ABI v2 lifecycle accounting addendum

ABI v2 now partitions actual Wasmtime call deltas into Create, Process, Reset
Export, Destroy, Allocation/Deallocation, and Other. Instantiate/start,
ABI/version checks, and Query are Other. A Reset Event remains part of Process.
Fuel from a call that traps is recorded before the failure is returned; a
poisoned Store is not called again for cleanup. Module compilation and
host-only checks are not Guest Fuel. The successful lifecycle invariant is
`total_consumed = create + process + reset + destroy + allocation + other`.

The existing finite budgets are unchanged. For ABI v2 each Guest Call is
limited to the minimum of the configured per-call budget and the remaining
per-Instrument and per-Project budgets. Project Node ID is the stable
per-Instrument key, preventing a destroy/recreate cycle from replenishing
budget. Project Fuel spans all Instances in one render operation. Reset and
Destroy consume the same counters as every other Guest call. ABI v1 keeps its
Note-lifetime `per-note` meaning.

Fuel exhaustion JSON includes a parsed `fuel_diagnostic` with code
`plugin_fuel_exhausted`, Plugin and Node identity, lifecycle stage, limiting
budget kind, configured/effective call allowance, Instance and Project usage,
and failing Guest call location. A failed Process includes its absolute block
start and frame count, not an inferred sample inside the block. If exhaustion
occurs before Process, those block fields are omitted. The Project v2 renderer
does not call Guest DSP during Validate/Preflight and preserves existing output
files on a failed render.

The synthetic Block × Fuel matrix, exact PCM hashes, elapsed observations, and
limitations are in [CY7c.6a.2 completion](CY7C6A2_COMPLETION.md). It covers a
tracked stateful Resonator plus Effect graphs, silence, repeated/dense Strike
events, and a 960,000-frame render. It is not a high-polyphony benchmark. The
1B per-call hard ceiling and 10M default remain; 2B/5B candidates were not
run because they exceed today's hard ceiling. Per-call distribution/maxima
and committed Guest Memory diagnostics were completed in CY7c.6a.3; see the
append-only addendum below. This historical note describes the status at the
time of CY7c.6a.2.

## CY7c.6a.3 Stateful diagnostics addendum

Project v2 can opt into a fixed 65-bucket Process Fuel histogram with
`--plugin-diagnostics`. Actual Wasmtime consumed-Fuel deltas are recorded per
successful Process call; failed calls retain their consumed Fuel and failure
count but are excluded from the successful-call distribution and completed
Frame denominator. Percentiles use nearest-rank and the selected log2 bucket's
upper bound; the reported lower/upper bounds make the approximation explicit.
Each Project and Node histogram uses 520 counter bytes, with no unbounded
per-call sample vector.

The Host samples Guest Linear Memory using Wasmtime `Memory::data_size()` after
Guest calls. It reports Manifest reservation separately from initial, maximum
observed and final committed bytes. Project peak aggregate is the maximum
simultaneous sum of active Instance Linear Memories, not a sum of independent
per-Instance peaks and not process RSS. No extra Guest call is made for
diagnostics. See [CY7c.6a.3 completion](CY7C6A3_COMPLETION.md) for measured
Block-size overhead and detailed regression results.
