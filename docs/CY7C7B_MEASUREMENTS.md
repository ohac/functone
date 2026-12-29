# CY7c.7b — Fuel Policy Measurements

## Environment and limits

Measurements were run on the local `x86_64-linux` Host with the Production
Wasmtime Runtime. The existing Piano Mono development Bundle and Cymbalium
Plate 128 Bundle were read-only inputs; no external Bundle, project, or audio
was copied into the repository. Output WAV and JSON files were kept under
`/tmp/cy7c7b-*`. Wall-clock values are single-run observations on this Host.
Fuel is the Wasmtime consumed-Fuel delta and is reported separately.

The selected default is `10,000,000 + actual_frames * 2,500,000`, clamped to
the existing `1,000,000,000` per-call hard ceiling. Thus the effective ceiling
is 650,000,000 at 256 frames and 1,000,000,000 at 512, 1024, 2048, and 4096
frames. Lifecycle calls remain at 10,000,000. Explicit per-call overrides
remain fixed and are never raised.

## Public synthetic regressions

The tracked CY7c synthetic Instrument plus two Effect Instances remains the
3-Node Audio Graph workload. Its 960,000-frame repeated-Strike render had the
following prior exact totals at all five block sizes; the 6a.4 regression
also recorded that block partitions and diagnostics on/off produced byte-
identical WAV and equal Fuel. This task reran the CY7c.2b smoke, including the
synthetic Instrument, Effect Chain, fan-out, Full/Repeat, Node, Stem, Exact
Range, output protection, and Validate-without-Guest checks under the new
default. The policy does not alter consumed Fuel for successful calls.

| Block frames | Process calls | Total Fuel | Exact max Process Fuel known from this workload family | PCM24 SHA-256 |
|---:|---:|---:|---:|---|
| 256 | 11,250 | 882,304,882 | Earlier reports had only histogram bounds for this row | `d758983ba667ba99f5f8935f678e7ccd09dc9ee4b23bcd6626d121e878230945` |
| 512 | 5,625 | 852,923,682 | Earlier reports had only histogram bounds for this row | same |
| 1024 | 2,814 | 839,242,034 | Earlier reports had only histogram bounds for this row | same |
| 2048 | 1,407 | 833,865,218 | Earlier reports had only histogram bounds for this row | same |
| 4096 | 705 | 834,835,362 | 5,203,555 Fuel on a dense-event smoke | same |

CY7c.6c's tracked Stereo Instrument, Effect, and Resonator tests continue to
exercise all five block sizes and verify planar Q4.28 equality, persistent
state, channel order, and independent instances. Their direct Host fuel
budget is now computed from each actual Process frame count. The internal
Host tests cover default scaling, the fixed explicit mode, the zero-frame
base calculation, the 4096-frame clamp, and a `u32::MAX` calculation that
remains safely capped. These synthetic Guests are not a worst-case Plugin
cost bound.

The rerun's small-workload matrix matched the previously recorded consumed
Fuel totals and call counts:

| Workload | Frames | 256: calls / Fuel | 512: calls / Fuel | 1024: calls / Fuel | 2048: calls / Fuel | 4096: calls / Fuel | PCM24 SHA-256 |
|---|---:|---:|---:|---:|---:|---:|---|
| Silence, no Events | 96,000 | 1,125 / 87,442,025 | 564 / 84,453,017 | 282 / 82,950,521 | 141 / 82,199,273 | 72 / 81,831,641 | `10cd7a29c453b67f36e414ecad8cea64e940cd9ddbf71b794d8a4eda952bdfb9` |
| Repeated Strike | 96,000 | 1,125 / 88,112,807 | 564 / 85,297,623 | 282 / 83,907,255 | 141 / 83,389,479 | 72 / 84,412,439 | `19fe0071a1d7ebcb3e86b32b3e4ef667627b4db9dd6124e018c45671a1d98f30` |
| Dense Strike Events, 375 Strikes | 96,000 | 1,125 / 119,919,952 | 564 / 127,390,228 | 282 / 131,144,592 | 141 / 133,021,772 | 72 / 133,940,392 | `634b9f24098ac1c2876e1ff8e32fc9974908d0be35cae97e0d82b9085433ae02` |
| Instrument → Effect → Effect | 96,000 | 1,125 / 88,112,807 | 564 / 85,297,623 | 282 / 83,907,255 | 141 / 83,389,479 | 72 / 84,412,439 | `5d6e1d56c7a50a2fab7ebdc605c37c19eb6ecfa3eea45ac70986aa9d2cc6587a` |
| Long repeated-Strike render | 960,000 | 11,250 / 882,304,882 | 5,625 / 852,923,682 | 2,814 / 839,242,034 | 1,407 / 833,865,218 | 705 / 834,835,362 | `d758983ba667ba99f5f8935f678e7ccd09dc9ee4b23bcd6626d121e878230945` |

Elapsed times varied between runs and are intentionally not used as policy
inputs. The block-aware cap affects allowed Fuel, not actual consumed Fuel on
successful calls.

## External Piano Mono: C4, one-second Project

The existing Piano Mono Bundle was rendered at 48 kHz for 48,000 timeline
frames. The 48,000 frames do not divide evenly by 2048 or 4096, so the final
Process call was shorter; the policy still applies the actual call frame
count. All successful PCM24 outputs had SHA-256
`87173c6361deba081c38e4e58bf7336f6bfe7e2cf1e443479f5eed41498a96dc`.

| Block frames | Calls | Process Fuel total | Max Process call | Process Fuel/frame | Total Guest Fuel | Elapsed ms | Default max/call |
|---:|---:|---:|---:|---:|---:|---:|---:|
| 256 | 188 | 3,600,589,423 | 238,806,324 | 75,012.280 | 3,607,325,820 | 314.804 | 650,000,000 |
| 512 | 94 | 3,600,482,357 | 256,932,996 | 75,010.049 | 3,607,061,539 | 315.981 | 1,000,000,000 |
| 1024 | 47 | 3,600,428,824 | 293,186,436 | 75,008.934 | 3,606,929,358 | 312.160 | 1,000,000,000 |
| 2048 | 24 | 3,600,402,627 | 365,693,660 | 75,008.388 | 3,606,867,525 | 311.506 | 1,000,000,000 |
| 4096 | 12 | 3,600,388,959 | 510,707,560 | 75,008.103 | 3,606,832,403 | 312.077 | 1,000,000,000 |

Both PCM24 and PCM16 were also rendered once with the block-aware default and
once with explicit fixed `--plugin-fuel-per-call 1000000000`. Each format's
WAV bytes matched. Explicit `--plugin-fuel-per-call 10000000` at 256 frames
failed in Process with a 10,000,000 effective budget and did not publish its
WAV. This confirms the explicit option is still absolute and not auto-raised.

## External Piano Mono: four-note Ballad

This is the existing 115,200-frame, 48 kHz Ballad project. All successful
PCM24 runs produced SHA-256
`f7e877d938ad8862c8e32a5a3c51dc5cd7fe5370d91f6bd2e5906f7ef2bbdc5c`.

| Block frames | Status | Calls / attempts | Total Process Fuel when successful | Max successful Process call | Effective default max/call | Result |
|---:|---|---:|---:|---:|---:|---|
| 256 | Success | 450 | 25,514,399,670 | 569,940,711 | 650,000,000 | Hash matches previous explicit-1B render |
| 512 | Success | 225 | 25,514,082,495 | 668,336,784 | 1,000,000,000 | Hash matches |
| 1024 | Success | 113 | 25,513,029,372 | 769,773,684 | 1,000,000,000 | Hash matches |
| 2048 | Fuel Exhaustion | 27 attempts | Not a successful total | 591,031,691 before failed call | 1,000,000,000 | Fails at frame 53,248; failed call consumes 1B |
| 4096 | Fuel Exhaustion | 14 attempts | Not a successful total | 782,210,254 before failed call | 1,000,000,000 | Fails at frame 53,248; failed call consumes 1B |

For the successful rows, total Guest Fuel was 25,521,569,447 / 25,520,888,635 /
25,519,661,320 respectively. Process elapsed was about 1.0 seconds and
overall elapsed about 1.19–1.20 seconds. In the two failed rows the structured
diagnostic classified `budget_kind=per_call`, reported the block start,
actual frame count, effective 1B ceiling and consumed 1B, and no WAV was
published. This is an improvement for 256/512/1024 over the fixed 10M
default, but it does not solve a Process call that exceeds the hard ceiling.
Trying a smaller block can help such a workload, but is not guaranteed.

The 256-frame observed maximum, 569,940,711 / 256 = 2,226,331 Fuel/frame,
is the empirical basis for rounding the default coefficient upward to
2,500,000. This is a single workload/Bundled Plugin observation, not a
universally safe bound. The 2048/4096 failure demonstrates the remaining
limit.

## External Cymbalium Plate 128

The read-only CY7c.3 Instrument Bundle rendered a 96,000-frame Mono project
at all five block sizes. Each PCM24 WAV had SHA-256
`81425a65c5e322d4f8132635851899c9404d3334418fe490f63d95f35d501ad1`.

| Block frames | Calls | Process Fuel total | Max Process call | Total Guest Fuel | Elapsed ms |
|---:|---:|---:|---:|---:|---:|
| 256 | 375 | 299,001,181 | 2,019,983 | 301,560,869 | 487.216 |
| 512 | 188 | 298,702,637 | 2,804,019 | 300,962,447 | 480.234 |
| 1024 | 94 | 298,570,886 | 4,372,160 | 300,659,096 | 493.984 |
| 2048 | 47 | 298,498,763 | 7,508,471 | 300,504,567 | 472.638 |
| 4096 | 24 | 298,463,657 | 13,780,779 | 300,427,212 | 473.774 |

The Plugin remained far below the new default allowance. This confirms the
new default does not change its actual Fuel use or PCM. The elapsed-time
variation is Host observation and not a policy performance claim.

## Diagnostics and accounting

The Host records the actual per-call Wasmtime Fuel delta. Successful Process
Fuel and total Guest Fuel remain separately accumulated; Instance and Project
budgets remain cumulative and are not refilled by Reset or re-create. An
exhausted Process is poisoned and does not get another Guest call for
diagnostics. The new diagnostic fields expose policy mode, explicit override,
frame coefficient, and effective call limit in addition to the existing
budget-kind, lifecycle stage, block start/frame count, and consumed Fuel.

Diagnostics remain observational. Existing tests compare diagnostics on/off
PCM and Fuel; policy selection itself does not depend on whether diagnostics
are enabled. Wall-clock measurements are not used to select Fuel or influence
output.
