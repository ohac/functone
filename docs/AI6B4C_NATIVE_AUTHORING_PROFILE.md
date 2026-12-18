# AI6b.4c — Native Authoring Profile Calibration

Status: **Complete; `native_authoring` adopted as an explicit finite Native
profile.** AI6b.4 remains in progress. This calibration does not define a
minimum RAM requirement and does not promise that every project of a given
duration will render.

## Decision

Add the opt-in `native_authoring` profile. It changes exactly one of the seven
profile-controlled limits: `intermediate_channel_frames` is 512,000,000 rather
than `large`'s 128,000,000. The other six limits are inherited unchanged from
`large`. The normal default remains `standard`; `standard` and `large` values
and behavior remain unchanged. The profile is exposed only on Native targets;
WASI and WASM keep `standard` and `large` and reject the Native-only profile.

The selected finite ceiling admits the complete measured plan for the derived
T03 ~187-second case: 368,561,920 channel frames, leaving 143,438,080 frames
(about 39% of that workload's plan) before the profile limit. That is headroom
in this Resource dimension, not a general memory-safety margin. A separate
5.33-minute repetitive Jazz project also fits. The T03 ~312-second case still
fails at the unchanged `cumulative_voice_graph_node_frames` limit. Therefore
this profile is for the tested structures and budgets, not a duration-only
guarantee.

The profile raises no input, note, output, renderer-work, voice-graph-work,
harmonic-work, polyphony, Asset, Stem, WAV, or Analysis limit. The configurable
`intermediate_channel_frames` override cannot exceed 512,000,000 under this
profile; existing profiles retain their former ceiling. Resource plans remain
admission estimates and are not measurements of live memory.

## Calibration method

Harness: [`benchmarks/ai6b4c/run_profile_calibration.py`](../benchmarks/ai6b4c/run_profile_calibration.py).
Raw sanitized results: [`benchmarks/ai6b4c/calibration.json`](../benchmarks/ai6b4c/calibration.json).

The harness regenerates repeat fixtures from the T03 submission and the AI5c
Jazz fixture generator, validates each profile, then performs a warm-up and
three independent ordinary Release child-process renders for each accepted
case. It uses Linux `fork/exec`, `wait4`, monotonic wall time, child user/system
CPU and `ru_maxrss`. Runs are sequential with the normal page cache. The input
T03 project and Stem request remain external and are not included in this
repository. Fixture hashes are recorded in the raw result. Re-run using the
same arguments shown by `python3 benchmarks/ai6b4c/run_profile_calibration.py
--help` and supply the original T03 Project and Stem request paths.

Host: x86_64 NixOS, Linux 6.18.67, Ryzen 9 5900X, 24 logical CPUs visible and
24 in process affinity, Rust 1.85.1. At the start, `/proc/meminfo` reported
about 55.2 GB available; the process cgroup memory limit was `max` (unlimited).
This single large-memory host is not evidence for a universal minimum RAM
requirement. The ordinary Release baseline binary SHA-256 was
`17e5790ccec583b151f277928dae716282f736418242307a4da980b4d0fc1c85`; the
candidate binary SHA-256 was
`c1f6f86e64ba10e00d698fed0a25e095f653233e5a24a0203f805e6fb253ffc2`. Both used
Rust 1.85.1 and the repository's pinned Nix Release build.

### Fixtures and first refusal

All projects are 48 kHz stereo. T03 repeat fixtures preserve its five Sequence
renderers, tempo map, effects and tails; generated note count scales from 388
in the original to 1,164 (~187-second estimate) and 1,940 (~312-second
estimate). Jazz uses six renderers and the repeated 32-bar fixture: 2,496
Notes / 192 seconds and 4,160 Notes / 320 seconds. The T03-derived 3-repeat
full render actually ends at 9,367,648 frames, about 195.16 seconds, because
the final duration/tail is longer than the nominal estimate. The 5-repeat
fixture was only preflighted.

| Fixture | Profile | First refusal / complete plan |
|---|---|---|
| T03 ~187 s | standard | `output_frames` 9,151,648 > 8,000,000 at fail-fast; this is not the completed plan's final output extent; later fields not computed |
| T03 ~187 s | large | `intermediate_channel_frames` first crossed at 128,315,072 > 128,000,000; fail-fast value, not complete demand |
| T03 ~187 s | native_authoring | Complete: Notes 1,164; output 9,367,648; renderer sum 45,758,240; cumulative Voice Graph 81,396,806; intermediate channel frames 368,561,920; harmonic work 0; max gate polyphony 12; placements 0 |
| T03 ~312 s | standard | `output_frames` 15,527,033 > 8,000,000; other later fields not computed |
| T03 ~312 s | large and native_authoring | `cumulative_voice_graph_node_frames` 128,086,816 > unchanged 128,000,000. Intermediate channel-frame demand is unknown because preflight stopped here. No render. |
| Jazz 192 s | standard | `output_frames` 9,216,000 > 8,000,000; fail-fast |
| Jazz 192 s | large and native_authoring | Complete: Notes 2,496; output 9,216,000; renderer sum 55,296,000; Voice Graph 70,502,400; intermediate 92,160,000; max polyphony 10 |
| Jazz 320 s | standard | `output_frames` 15,360,000 > 8,000,000; fail-fast |
| Jazz 320 s | large | `intermediate_channel_frames` 153,600,000 > 128,000,000; fail-fast |
| Jazz 320 s | native_authoring | Complete: Notes 4,160; output 15,360,000; renderer sum 92,160,000; Voice Graph 117,504,000; intermediate 153,600,000; max polyphony 10 |

The T03 5-repeat preflight does not pass this Profile because its existing
128,000,000 Voice Graph work cap is reached first. No limit was relaxed to
make that fixture render.

## Render measurements

Times are medians with `[min, max]`; RSS is child Peak RSS in KiB, also median
with `[min, max]`. Every accepted render had three measured children after one
warm-up, and each repeat had the same output hash. PCM24 output hashes are
full-file SHA-256. Wall time includes CLI project read, preflight, render, WAV
write, hash and requested statistics; process launcher startup is excluded.

| Workload / profile | Plan: intermediate channel frames | Wall s | User s | System s | Peak RSS KiB | output frames / bytes | WAV SHA-256 |
|---|---:|---:|---:|---:|---:|---|---|
| T03 original / large (baseline) | 113,546,560 | 6.884 [6.883, 6.900] | 6.489 [6.468, 6.489] | 0.375 [0.357, 0.380] | 273,884 [273,740, 274,252] | 2,992,264 / 17,953,628 | `bc5fb2f9d4fa48d318e95c30541980821f5105b1590c1c754255c55aea70027f` |
| T03 original / candidate large | 113,546,560 | 6.868 [6.855, 6.900] | 6.444 [6.412, 6.456] | 0.408 [0.376, 0.419] | 274,024 [273,932, 274,240] | same | same |
| T03 original / native_authoring | 113,546,560 | 6.849 [6.840, 6.875] | 6.439 [6.414, 6.449] | 0.391 [0.364, 0.400] | 275,552 [275,276, 275,592] | same | same |
| T03 repeat3 (~195.16 s actual) / native_authoring | 368,561,920 | 22.276 [22.242, 22.287] | 20.625 [20.625, 20.662] | 1.544 [1.472, 1.549] | 826,856 [826,676, 827,028] | 9,367,648 / 56,205,932 | `77f6cd71f805d59f0ee1196f56365a8fa682790f8c2040e220e1eb5b6a9a20e4` |
| Jazz 192 s / large (baseline) | 92,160,000 | 2.280 [2.261, 2.291] | 1.904 [1.882, 1.909] | 0.366 [0.363, 0.368] | 373,048 [372,852, 373,304] | 9,216,000 / 55,296,044 | `488fbaa7fa7369965bef6cbc3afa9f621db6d8bb7aed5eb9441d731f2f743bf9` |
| Jazz 192 s / candidate large | 92,160,000 | 2.270 [2.266, 2.272] | 1.904 [1.902, 1.910] | 0.355 [0.343, 0.355] | 372,824 [372,468, 373,044] | same | same |
| Jazz 192 s / native_authoring | 92,160,000 | 2.285 [2.275, 2.323] | 1.927 [1.911, 1.929] | 0.361 [0.333, 0.380] | 372,468 [372,388, 372,652] | same | same |
| Jazz 320 s / native_authoring | 153,600,000 | 3.483 [3.466, 3.523] | 2.909 [2.900, 2.912] | 0.555 [0.547, 0.588] | 613,040 [612,408, 613,280] | 15,360,000 / 92,160,044 | `42f9b7c3e0129c4c6730d665f8dcb75bf42c648b5b4f8189c227ec200122900b` |

The 192-second Jazz wall-time differences are small relative to the sampled
variation and are not treated as a performance improvement or regression. The
new Profile is for admission of a bounded Resource plan, not faster rendering.
The profile's increase did not affect outputs on the short comparison case.

### Multi-root Stems

T03 original's request selected five Node Taps. Baseline large and candidate
native_authoring both succeeded, each produced 83,871,521 bytes across WAVs
and manifest, and all per-WAV hashes matched between them. The manifest-set
hash differs because the manifest records the selected Profile. Candidate
native_authoring median was 6.966 s [6.926, 6.981], user 6.601 s [6.583,
6.605], system 0.321 s [0.307, 0.341], Peak RSS 328,740 KiB [328,716,
328,884]. Baseline median was 6.962 s [6.960, 7.005], user 6.581 s [6.579,
6.594], system 0.347 s [0.342, 0.373], RSS 329,048 KiB [328,580, 329,048].
This is no material RSS change. Candidate `large` Stem attempts in the first
Harness run collided with reused output-directory names; those rows are
invalid and excluded. The corrected Harness isolates each arm's directory.

The T03 ~187-second five-Root request is rejected under native_authoring by
the unchanged `selected_root_channel_frames` limit: 73,405,184 > 64,000,000.
This differs from single-root Full Render and is retained as an independent
Stem protection. The large-profile attempt is blocked earlier by the Early
CLI's T03 tuning subset / intermediate limit. No multi-root 187-second render
is claimed.

## Interpretation and limits

- `intermediate_channel_frames` is cumulative logical channel-frame work; it
  is not a peak-live-buffer estimate. The limit selection must not be read as
  a RAM formula.
- Measured Peak RSS was about 807 MiB for the T03 repeat3 full render and
  599 MiB for the 320-second Jazz render on this one host. These observations
  do not establish minimum RAM on other machines, an OOM margin, or a duration
  guarantee.
- T03 repeat5 is not accepted: it exceeds unchanged `cumulative_voice_graph_node_frames`.
  The 320-second Jazz fixture is accepted, but it is highly repetitive and
  has six renderers; it does not represent arbitrary five-minute production.
- Multi-root Stem output has its own unchanged 64,000,000 selected-root
  channel-frame limit and 256 MiB output-WAV limit.
- Standard and large remain defaults/options. Use `functone limits
  --profile native_authoring --json` to inspect this finite Native-only budget.
- No simultaneous-live-audio budget, Native minimum-memory declaration,
  Freeze/intermediate files, persistent cache, or Profile auto-selection was
  introduced. AI5d remains Deferred; M5.1 and H.3g Allocation Verification
  remain deferred.

## Verification status

Candidate Resource values and output identity were compared against baseline
`cb5cfb6fe8fd85cd72099d7ea616541826e39eba`. The full final command/test/CI
matrix and measured raw children are recorded in the task completion note and
`calibration.json`; this document intentionally leaves platform claims scoped
to checks actually performed for this change.
