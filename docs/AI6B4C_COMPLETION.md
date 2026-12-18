# AI6b.4c — Native Authoring Profile Calibration

Status: **Complete; `native_authoring` adopted as an explicit finite Native
Profile.** AI6b.4 remains in progress. AI6b.5 has not started.

## Decision and implementation

The calibrated Profile is `native_authoring`; it is explicit and Native-only.
It inherits every `large` limit except `intermediate_channel_frames`, set to
512,000,000. The value is finite and is also the maximum configurable override
for this resource under the Profile. `standard` remains the default. The
existing `standard` and `large` values, defaults, and acceptance decisions are
unchanged. The extra budget does not bypass any other graph, work, input,
Asset, output, Stem, or Analysis protection.

It is available in Native validation, render, project render/info/validate,
timeline/edit preflight, Stem render, and `limits`. Native `capabilities`
advertises it. WASI/WASM capabilities list only `standard` and `large`; a WASI
request for `native_authoring` returns the explicit native-only error. No
Project format, audio algorithm, Render Key, Cache policy, or numeric contract
changed.

## Starting state and calibration setup

- Branch `main`; starting HEAD and local `origin/main` were
  `cb5cfb6fe8fd85cd72099d7ea616541826e39eba`; tracked worktree was clean.
- Existing remote fetch/push was `git@github.com:ohac/functone.git`.
- Existing four untracked submission ZIPs and
  `benchmarks/ai5c/__pycache__/` were preserved and excluded from the commit.
- Baseline source was exported from the requested commit with `git archive`
  because the repository's read-only `.git` mount prevented creating a
  worktree. Both baseline and candidate binaries used Rust 1.85.1, the pinned
  Nix environment and the same ordinary optimized Release profile.
- Host: NixOS x86_64, Linux 6.18.67, AMD Ryzen 9 5900X, 24 CPUs visible and 24
  allowed by affinity. `MemAvailable` at benchmark start was 55,238,264 kB;
  cgroup memory limit was `max` (no cgroup cap). This host result does not
  establish a minimum memory requirement for other machines.
- Baseline CLI SHA-256:
  `17e5790ccec583b151f277928dae716282f736418242307a4da980b4d0fc1c85`.
  Candidate Release CLI SHA-256:
  `c1f6f86e64ba10e00d698fed0a25e095f653233e5a24a0203f805e6fb253ffc2`.

The harness uses one warm-up then three independent child processes for each
successful measurement, ordinary Release output, Linux `fork/exec + wait4`,
monotonic wall time, child user/system CPU and `ru_maxrss`. Children run
sequentially with normal page cache. Ranges are medians and min–max. See
[`../benchmarks/ai6b4c/README.md`](../benchmarks/ai6b4c/README.md) and sanitized
raw JSON [`../benchmarks/ai6b4c/calibration.json`](../benchmarks/ai6b4c/calibration.json).
The T03 Project and Stem Request remain outside this repository.

## Profiles and tested project shapes

All fixtures used 48 kHz stereo. T03 repeat3 scales the submitted 388-note,
five-Sequence-renderer project to 1,164 Notes and a nominal ~187-second
duration estimate. Its actual rendered output was 9,367,648 frames or about
195.16 seconds because tempo and end/tail extent add length. The repeat5
fixture scales to 1,940 Notes and a nominal ~312-second estimate. T03 retains
its tempo changes, Effects and tails. Jazz repeats the existing 32-bar project
with six renderers: 2,496 Notes/192 seconds and 4,160 Notes/320 seconds.

| Fixture | standard first refusal | large first refusal / result | native_authoring result |
|---|---|---|---|
| T03 submitted, 388 Notes, 62.34 s | cumulative_voice_graph_node_frames 16,048,221 > 16,000,000; fail-fast | Complete plan; 113,546,560 intermediate channel frames (88.7% of large) | Accepted; identical plan |
| T03 repeat3, 1,164 Notes, ~187 s estimate | output_frames 9,151,648 > 8,000,000; fail-fast plan value, not final complete output extent | intermediate_channel_frames first crossed at 128,315,072 > 128,000,000; partial fail-fast value | Complete plan and render; intermediate 368,561,920/512,000,000 (71.98%), output 9,367,648, renderer sum 45,758,240, cumulative Voice Graph 81,396,806, max polyphony 12 |
| T03 repeat5, 1,940 Notes, ~312 s estimate | output_frames 15,527,033 > 8,000,000; fail-fast | cumulative_voice_graph_node_frames 128,086,816 > 128,000,000 | Same Voice Graph rejection; other quantities not computed |
| Jazz repeat3, 2,496 Notes, 192 s | output_frames 9,216,000 > 8,000,000; fail-fast | Complete plan and render; intermediate 92,160,000 | Complete plan; same output |
| Jazz repeat5, 4,160 Notes, 320 s | output_frames 15,360,000 > 8,000,000; fail-fast | intermediate_channel_frames 153,600,000 > 128,000,000; partial fail-fast value | Complete plan and render; intermediate 153,600,000/512,000,000 (30%), renderer sum 92,160,000, Voice Graph 117,504,000, max polyphony 10 |

Profile headroom for the complete T03 repeat3 plan is 143,438,080 channel
frames, about 39% of that plan. This is headroom only in the cumulative
channel-frame admission metric, not a safety guarantee for live memory. The
T03 repeat5 failure is useful evidence that increasing one budget does not
remove the independent cumulative Voice Graph cap. No missing plan values
were inferred after fail-fast rejection.

To calibrate the boundary, development-only limits of 192,000,000,
256,000,000, and 320,000,000 were tried against T03 repeat3. Each rejected at
the first crossing (201,528,256; 256,630,144; and 331,091,328 respectively).
These are fail-fast accounted values, not complete project requirements. A
temporary diagnostic-only 1,000,000,000 limit allowed Preflight to finish and
report the complete 368,561,920 value. That diagnostic limit is not shipped;
512,000,000 was selected as the finite profile ceiling, leaving the measured
143,438,080-channel-frame margin for this workload.

## Render measurements

| Workload / Profile | Wall seconds median [min, max] | User CPU median [min, max] | System CPU median [min, max] | Child Peak RSS KiB median [min, max] | Output frames / bytes | SHA-256 |
|---|---:|---:|---:|---:|---|---|
| T03 original, baseline large | 6.884 [6.883, 6.900] | 6.489 [6.468, 6.489] | 0.375 [0.357, 0.380] | 273,884 [273,740, 274,252] | 2,992,264 / 17,953,628 | `bc5fb2f9d4fa48d318e95c30541980821f5105b1590c1c754255c55aea70027f` |
| T03 original, candidate large | 6.868 [6.855, 6.900] | 6.444 [6.412, 6.456] | 0.408 [0.376, 0.419] | 274,024 [273,932, 274,240] | same | same |
| T03 original, candidate native_authoring | 6.849 [6.840, 6.875] | 6.439 [6.414, 6.449] | 0.391 [0.364, 0.400] | 275,552 [275,276, 275,592] | same | same |
| T03 repeat3 actual ~195.16 s, native_authoring | 22.276 [22.242, 22.287] | 20.625 [20.625, 20.662] | 1.544 [1.472, 1.549] | 826,856 [826,676, 827,028] | 9,367,648 / 56,205,932 | `77f6cd71f805d59f0ee1196f56365a8fa682790f8c2040e220e1eb5b6a9a20e4` |
| Jazz 192 s, baseline large | 2.280 [2.261, 2.291] | 1.904 [1.882, 1.909] | 0.366 [0.363, 0.368] | 373,048 [372,852, 373,304] | 9,216,000 / 55,296,044 | `488fbaa7fa7369965bef6cbc3afa9f621db6d8bb7aed5eb9441d731f2f743bf9` |
| Jazz 192 s, candidate large | 2.270 [2.266, 2.272] | 1.904 [1.902, 1.910] | 0.355 [0.343, 0.355] | 372,824 [372,468, 373,044] | same | same |
| Jazz 192 s, native_authoring | 2.285 [2.275, 2.323] | 1.927 [1.911, 1.929] | 0.361 [0.333, 0.380] | 372,468 [372,388, 372,652] | same | same |
| Jazz 320 s, native_authoring | 3.483 [3.466, 3.523] | 2.909 [2.900, 2.912] | 0.555 [0.547, 0.588] | 613,040 [612,408, 613,280] | 15,360,000 / 92,160,044 | `42f9b7c3e0129c4c6730d665f8dcb75bf42c648b5b4f8189c227ec200122900b` |

Repeated output hashes matched within each case and between baseline/large/
Native for 192-second Jazz and submitted T03. The measured timing differences
for those same-profile short comparison runs are within or close to observed
run variation; they are not claimed as speedups or slowdowns. The Profile's
benefit is controlled admission of tested long-form plans, not faster DSP.

### Final versus multi-root Stems

The submitted T03 Stem Request selects five Roots. Baseline large and candidate
large each produced the same 83,871,521-byte file set with the same five WAV
hashes and a manifest consistent with those files. Candidate
`native_authoring` produced the same five WAV hashes; its file set was
83,871,544 bytes because the Manifest records the selected Profile. Its
manifest-set digest differs accordingly. Three-run candidate Native median:
wall 6.966 s [6.926, 6.981], user 6.601 s [6.583, 6.605], system 0.321 s
[0.307, 0.341], Peak RSS 328,740 KiB [328,716, 328,884]. Baseline large:
wall 6.962 s [6.960, 7.005], user 6.581 s [6.579, 6.594], system 0.347 s
[0.342, 0.373], Peak RSS 329,048 KiB [328,580, 329,048]. The RSS results
overlap and indicate no material benefit from choosing a different Profile.

The T03 repeat3 five-root request remains rejected under native_authoring by
the independent `selected_root_channel_frames` cap: 73,405,184 > 64,000,000.
The large-profile attempt is blocked at the existing unsupported T03 tuning
subset / intermediate-work reader path. No long multi-root Stem render is
claimed.

## Discovery and compatibility checks

- Candidate `limits --json`: default is still `standard`; the Native profile
  shows only 512,000,000 intermediate channel frames, with `large`'s other
  profile values and all non-profile fixed limits retained.
- Candidate `capabilities --json` lists `standard`, `large`,
  `native_authoring` and default `standard`. WASI capabilities list only
  `standard`, `large`; attempting the Native-only profile exits 2 with the
  native-target diagnostic. `wasm32-unknown-unknown` and WASI Release builds
  pass.
- AI5f canonical regression harness: 4 WAVs and 5 Stems matched the hashes in
  `benchmarks/ai5f/canonical_hashes.json`; Stem Manifest hashes/sizes matched
  the generated files.
- The new profile unit tests confirm it changes only the designated limit,
  remains finite under `--limit`, and does not parse on wasm32. Native Profile
  validation/render and profile-selectable Stem render were exercised by the
  calibration matrix.

## Verification

Executed for this Production change:

- `nix develop -c cargo fmt --all -- --check` — passed.
- `nix develop -c cargo test --workspace --locked` — passed.
- `nix develop -c cargo clippy --workspace --all-targets --locked -- -D warnings` — passed.
- CLI `render-profiling` tests and strict Clippy — passed. One first parallel
  test attempt reported a missing profile artifact; the targeted test and full
  feature suite passed on rerun. The transient cause was not isolated.
- Native Release build and `wasm32-unknown-unknown` check/Release build —
  passed.
- `wasm32-wasip1` CLI Release build and `wasm-smoke` Release build — passed.
  Wasmtime 51.0.0 smoke passed; CLI capabilities/limits and Native-only
  rejection were run under Wasmtime.
- `nix build .#functone --no-link` — passed.
- `nix flake check` — passed; one runnable `x86_64-linux.functone` check
  action ran. Incompatible systems `aarch64-darwin`, `aarch64-linux`, and
  `x86_64-darwin` were omitted.
- `benchmarks/ai6b4a/run_canonical_regression.py` against the candidate
  Release — all nine canonical audio files matched.
- Profile calibration and repeated output-hash checks — passed for all
  accepted Full and Stem cases. Fail-fast rejection cases are recorded with
  their partial reports.

## Scope carried forward

This does not add a simultaneous-live-audio budget, profile auto-selection,
minimum host-memory requirement, Freeze, or persistent cache. AI5d remains
Deferred. M5.1 and H.3g allocation verification remain in their prior deferred
states. AI6b.4 remains in progress; AI6b.5 has not started.
