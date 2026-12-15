# AI5c — Scaling & Cache Decision

## Scope and result

AI5c measured long Project rendering, bounded GM Source reuse, real editing
workflows, and standalone PCM WAV analysis. It adds native benchmark tools,
temporary deterministic fixtures, raw results and documentation only. No
Production DSP, Cache, Resource Profile, or CLI behavior changed. The former
AI5c title “Cache Identity & Invalidation” is replaced by this evidence-led
Scaling & Cache Decision stage; durable identity/invalidation remain open.

AI5c is complete for this decision study. AI5d Persistent Render Cache and
AI5e Selective Incremental Rendering are conditional/pending, not implemented
or complete. AI5f remains pending; AI5 overall is incomplete. AI4 remains
complete for the bounded Early CLI workflow, while its recorded limitations,
unperformed independent-AI/listening trials and formal EBU conformance work
remain open. H.3g.8b.2 Step 3 remains Not started; F-H3G8A-01 remains Open;
H.3g, H.3 and M5.1 remain incomplete/deferred.

## Starting state and environment

- Baseline/initial HEAD: `4bfb021ede935c8cbe0a397e2868426ab3d8c999`;
  branch `main`; local `origin/main` matched; worktree clean. No additional
  remote state lookup was made; no user changes were present.
- AMD Ryzen 9 5900X; Linux x86_64, kernel 6.18.67, glibc 2.44; 24 logical
  and affinity CPUs; 64 GiB host RAM. No readable cgroup CPU/memory ceiling;
  temporary filesystem had about 32 GiB free.
- rustc/Cargo 1.85.1. Plain Release SHA-256
  `831f7fb8cf3c925a6f053b48e03f8bd5dcfd88b6d438cdc6e55c7ab43952f560`;
  profiling Release SHA-256
  `7f64807a3cee12e0a9e685027ec08ab9eea2aeb21ea4170bc5cb01ec4d72c6f7`.
- Python stdlib `monotonic_ns`, `fork`/`wait4`, one warm-up and three samples
  for Project matrices. Workflow trials also include one warm-up and three
  measured samples. All samples are retained. Child wall, CPU, Peak RSS,
  status, report/output digests and aggregate results are recorded.
- Ordinary OS page cache; no privileged flush, governor change or system
  tuning. Peak RSS excludes the harness and is not allocation volume or exact
  live AudioBuffer payload. A one-run capacity stress probe is not a stable
  median.

Reproduction steps: [`benchmarks/ai5c/README.md`](../benchmarks/ai5c/README.md).
Raw data: [`project_scaling.json`](../benchmarks/ai5c/project_scaling.json),
[`wav_scaling.json`](../benchmarks/ai5c/wav_scaling.json),
[`cache_capacity.json`](../benchmarks/ai5c/cache_capacity.json),
[`edit_workflows.json`](../benchmarks/ai5c/edit_workflows.json). AI5a–AI5b.3
saved results were not modified.

## Long Project fixtures and Resource Profile

S1/S2 use the existing Jazz Project at 32/64 seconds. S3 repeats it three
times (192 seconds, 2,496 expanded Notes, six Sequence renderer instances).
The paired S3 cases have equal sample rate, stereo layout, renderer set, Note
density and total duration. The varied case transposes pitched piano/guitar/
bass instances across repeats; Drums stay repeated. Pitch variation also
changes source workload, so this is a controlled fixture comparison but not a
universal single-factor causal experiment. S4/S5 use five/ten repetitions
(320/640 seconds). Generation is deterministic and occurs in temporary
storage; fixture hashes are in the raw result.

The unchanged `large` Profile limits relevant here are:

| Resource | Large limit | S3 used | S4/S5 first rejection |
|---|---:|---:|---|
| Expanded Notes | 8,192 | 2,496 | not computed after early rejection |
| Output frames | 32,000,000 | 9,216,000 | not computed after early rejection |
| Renderer output frames sum | 128,000,000 | 55,296,000 | not computed after early rejection |
| Cumulative Voice Graph node frames | 128,000,000 | 70,502,400 | S5: 128,001,600, over by 1,600 |
| Intermediate channel frames | 128,000,000 | 92,160,000 | S4: 153,600,000, over by 25,600,000 (1.2×) |
| Harmonic stack partial frames | 256,000,000 | 0 | not computed after early rejection |
| Maximum gate polyphony | 128 | 10 | not computed after early rejection |

Preflight rejected S4 at `intermediate_channel_frames`, S5 at
`cumulative_voice_graph_node_frames`; both were not rendered. This is not an
OOM result and no Resource limit was bypassed. S1/S2/S3 passed validation.
S3 observed Peak RSS around 505–511 MiB; host memory availability was ample.

## Project rendering

Times and Peak RSS are medians of three measured CLI processes following one
warm-up. Exact Range is existing Full-render-then-crop. Preview is a distinct
path and does not promise Full/Exact effect-history equivalence.

| Fixture | Duration / Notes | Full wall / RSS | Exact late 4s wall / RSS | Preview late 4s wall / RSS | Full/Range output bytes |
|---|---:|---:|---:|---:|---:|
| S1 repetitive | 32 s / 416 | 0.776 s / 94.2 MiB | 0.779 s / 93.9 MiB | 0.297 s / 20.0 MiB | 9,216,044 / 1,152,044 |
| S2 repetitive | 64 s / 832 | 1.036 s / 176.3 MiB | 1.047 s / 176.1 MiB | 0.297 s / 20.3 MiB | 18,432,044 / 1,152,044 |
| S3 repetitive | 192 s / 2,496 | 2.170 s / 505.0 MiB | 2.209 s / 505.0 MiB | 0.300 s / 20.6 MiB | 55,296,044 / 1,152,044 |
| S3 varied | 192 s / 2,496 | 2.726 s / 510.9 MiB | 2.757 s / 511.1 MiB | 0.301 s / 21.0 MiB | 55,296,044 / 1,152,044 |
| S4 repetitive | 320 s | rejected by Preflight | not run | not run | — |
| S5 repetitive | 640 s | rejected by Preflight | not run | not run | — |

Duration divided by Full wall time gives about 41×/62×/89×/70× real time
for S1, S2, repetitive S3, varied S3. These do not support extrapolation
beyond Resource limits. S3 varied wall time is 0.556 s (25.6%) higher and RSS
about 6.1 MiB higher than repetitive S3. Full/Exact have near-identical time
and RSS; Exact saves artifact bytes but not full-render work. Preview was about
7.2× faster than S3 Full and used roughly 1/24 the observed RSS, but its signal
semantics differ.

## GM Source reuse and capacity

Profiled S3 repetitive made 2,496 GM Source requests (1,728 Melodic, 768
Percussion). It generated 48 unique sources (45 + 3), hit 2,448 (1,683 + 765)
and retained 48 entries / 5,184,000 logical bytes: 98.08% hits. Varied S3
generated 95 (92 + 3), hit 2,401 (1,636 + 765), retained 95 entries /
10,454,400 bytes: 96.19% hits.

A separate profiled duration-varied S3 capacity probe reached the 16 MiB
logical payload cap before the 256-entry cap: 216 entries / 16,722,720 bytes.
Melodic: 1,728 requests, 214 miss/insert, 1,086 hits, 428 capacity bypasses.
Percussion: 768 requests, 2 miss/insert, 574 hits, 192 bypasses. Total: 1,660
hits, 216 misses, 620 bypasses, 836 generated. Source-generation inclusive
time was about 11.3 s for this single stress run. Bypass is not synonymous
with a lost later hit; no unbounded skipped-key history was collected, so
retry-after-bypass was not measured. The 256-entry cap was not reached first.

The long-note single-entry candidate retained 49 entries / 5,280,000 bytes
and showed zero `skipped_oversize`; it did not cross the 4 MiB per-entry gate.
That natural-project boundary remains covered by AI5b.3 small injected-limit
tests, not by this workload. Production limits (256 entries, 16 MiB total,
4 MiB single entry) remain unchanged. Logical payload does not include map,
Arc, allocator overhead or extra lifetime.

## WAV analysis scaling

Synthetic non-silent 48 kHz stereo PCM16 WAVs have 1/3/5/10 minutes and
11,520,044 / 34,560,044 / 57,600,044 / 115,200,044 bytes. The one-minute file
contains tonal variation and different L/R content and was measured with one
warm-up plus three samples.

| 1-minute analysis | Wall median | Peak RSS median | Result |
|---|---:|---:|---|
| Time-domain | 0.126 s | 36.6 MiB | pass |
| Spectral + features | 0.177 s | 37.1 MiB | pass |
| Loudness + True Peak | 0.367 s | 38.6 MiB | pass |
| Composite | 0.442 s | 39.2 MiB | pass |
| Composite, late 4s Range | 0.073 s | 39.6 MiB | pass |

The 3- and 5-minute files fit the WAV input-byte limit but fail the decoded
`analysis_channel_frames` limit: 17.28M/28.8M required vs 16M. A Range request
fails identically because the current reader loads and decodes the complete
WAV before applying the range. At 10 minutes, `wav_input_bytes` fails first:
115,200,044 vs 67,108,864. For 48 kHz stereo PCM16, the frame limit binds at
about 166.7 seconds, ahead of the 64 MiB byte limit (~5.83 minutes). These
are structured Pre-Analysis failures, not performance samples. Range reduced
analysis wall (0.442 to 0.073 s) but did not reduce memory (~39–40 MiB),
showing whole-file load/decode remains. Median JSON stdout was 2,629 bytes for
time-domain, 12,739 for spectral/features, 5,200 for Loudness/True Peak, and
17,120 for composite (17,123 for composite Range). Exact per-trial bytes are
retained in raw JSON. This study used PCM16;
PCM24 long-file analysis was not separately measured.

## Real-project edit workflow

The existing 64-second, 32-bar Jazz Project (`large`) was copied to temporary
storage. Each of five cases measured Project Info, Validate, Full Render and
composite Analysis before and after; Semantic Edit cases also dry-ran and
saved a hash-preconditioned request. One warm-up plus three trials were run.
Workflow total is the sum of sequential CLI wall times, excluding fixture
preparation and human/LLM decision time. Median workflow total is 3.25–3.28 s;
max child Peak RSS is about 176.3–176.7 MiB.

| Edit | Before → after SHA prefix | Peak | RMS | Observed result |
|---|---|---:|---:|---|
| Piano Note amplitude scale | `4f84198c` → `92863e68` | .0900246 → .0900246 | .0153864 → .0152571 | WAV changed; global Peak was elsewhere |
| Piano Note transpose +1 semitone | `4f84198c` → `c06d6578` | .0900246 → .0900246 | .0153864 → .0153672 | WAV changed; small full-mix RMS change |
| Kick amplitude / GM velocity proxy | `4f84198c` → `439c175b` | .0900246 → .0900270 | .0153864 → .0148141 | WAV changed; parameter is coupled, not a dedicated drum velocity action |
| Final Gain to 0.8 | `4f84198c` → `40cd14d4` | .0900246 → .0720197 | .0153864 → .0123091 | Project validated; full mix Peak/RMS decreased |
| Reverb preset change | `4f84198c` → `b03503e2` | .0900246 → .0719997 | .0153864 → .0124928 | Project validated; effect/tail and mix changed |

Hashes were stable within each before/after condition across trials. These are
Project-level observations, not proof of isolated node contribution. The
supplementary AI4d/AI5a evidence covers local amplitude/Peak, intentional
silence, Pan balance, low-frequency Stem measurements, Full/Exact time mapping,
nonlinear Effect taps, shared Sequence detach, external WAV, independent
Stem renders and WAV/internal analysis. Those earlier workflows used their
documented small fixtures or Frequency of Blue; they are not represented as
new Jazz measurements here.

For the I1–I10 workflow matrix: I1's separate-process boundary is documented
by AI5a's repeated render (there is no cross-process Runtime Cache); I2–I5 and
I7 were exercised on Jazz here; I6 uses AI4d's supported shared-Sequence
detach fixture; I8/I9 use long-fixture Preview and Exact late-Range
measurements; I10 uses the five-Stem independent/shared comparison and
analysis in AI5a/b3 plus this stage's hash regression. These references do
not claim one uniform Project/condition across all ten cases.

### AI5b.3 supplementary check

AI5b.3 code/docs/tests were reviewed. Existing tests cover exact typed GM
identity (including adjacent `f64::to_bits` cases), Melodic/Percussion
separation, Arc pointer sharing, capacity and overflow bypass, render-local
lifetime, no insertion after failed generation, Validation-only no generation,
and byte-exact borrowed/owned Q4.28 mixing. Existing render tests cover preset
determinism, mode, and reference hashes. AI5b.3's Jazz benchmark compared the
cached production route to the generated reference and retained canonical WAV
hashes; this stage added no cache bypass interface. The AI5c stress test
observed actual capacity bypass while retaining output. No issue was found
that invalidates the bounded AI5b.3 contract. The realistic >4 MiB source
case remains unobserved; its boundary is unit-tested with smaller test limits.

## Identity/invalidation prerequisites and candidate assessment

Runtime Graph Cache lifetime is within a render context; GM Source Cache
lifetime is within one render preparation. Separate CLI processes do not
share them. Sequence expansion, Voice Source generation and sequence mix
precede composition Root Runtime Cache evaluation. Runtime keys are not a
durable artifact identity. Any persistent cache needs complete content and
parameter identity; transitive Audio/Control/Sidechain dependencies; Pure/
Impure handling; Sequence/Note/Instance/automation/tempo dependencies;
external Asset content hashes; sample rate/channel/frame/range and
Full/Exact/Preview semantics; DSP/source implementation and binary
compatibility; Validation/Resource checks; versioned format, payload shape,
checksum and corruption fallback. Analysis additionally requires Domain,
range, FFT/window/hop, Loudness method and requested fields.

Logical payload examples: 64-second Jazz stereo output is 24.576 MB; 192-
second S3 stereo output is 73.728 MB; five 32-second stereo Stem outputs are
61.44 MB total. GM Source payload for repetitive Jazz is 5.184 MB. These
exclude index/metadata/checksum/temp space. Cache lookup, durable write/read,
verification and serialization costs were not measured.

| Candidate | Evidence / removable work upper bound | Cost and risk | Recommendation |
|---|---|---|---|
| C1 GM Source persistent | Render-local Jazz saved about 9.3 s source generation; no cross-process reuse measured | versioned source identity, disk verification and I/O unmeasured; ~5.2 MB Jazz logical payload | **Deferred** pending repeated cross-process use evidence |
| C2 Sequence/Source Buffer | Sequence voice mix about 0.40 s on S3 | placement, tempo, transpose, controls/effects and lifetime affect identity; payload can be large | **Deferred**; profile exact materialization boundary first |
| C3 Node Output persistent | FBlue root about 1 s; five shared Stems ~1.47 s | dependency closure, sidechain/impure/assets, shape/range/preview invalidation | **Deferred**; reuse frequency is unknown |
| C4 Final Output persistent | FBlue .95 s, S3 2.17–2.73 s | invalidation and payload, e.g. 73.7 MB for S3 | **Deferred**; worth revisit only with repeated identical project runs |
| C5 Full→Exact reuse | S3 exact 2.21 s vs Full 2.17 s (same full work) | requires a retained Full result; not a speed-up if absent | **Deferred**; reuse only when Full is already present |
| C6 Analysis persistence | 1m composite .442 s; AI4c.3 batches multiple stems | needs exact domain/range/method/settings identity | **Deferred** pending repeated-analysis demand |
| C7 WAV partial read | Late 4s Range cuts composite wall .442→.073 s, RSS remains ~39–40 MiB; 3m range is rejected | RIFF bounds, hashing, range decode and resource accounting; meaningful memory/long-file impact | **Implement now (narrow AI5e study)** for safe Range-limited WAV decode; preserve current caps |
| C8 Streaming Analysis | Full WAV analysis currently bounded and modest at 1m | temporal/spectral/loudness state and output bounds add complexity | **Deferred** behind C7 and a full-file need case |
| C9 other Source runtime reuse | Only GM generators benchmarked | each family has separate input/state/determinism contract | **Insufficient evidence**; measure a specific source family |

“Implement now” means the recommended next study, not an implementation in
AI5c. The observed bottleneck favors a narrow AI5e Range-read investigation.
AI5d should remain Conditional/Pending until actual cross-process repeated
workloads justify the identity, invalidation, storage and verification
complexity. If Range decoding solves the long-file resource/use case, full
streaming analysis may be unnecessary. Then use AI5f for an end-to-end
iterative workflow with the selected bounded behavior. The order may change
from additional workload evidence.

## Verification and limits

All primary survey processes completed or returned documented Preflight
rejections; no data was treated as a successful render when refused. Plain
and profiling S3 measurements were close (about 0.02 s repetitive and
0.01–0.02 s varied); Project WAV hashes matched between binary modes. The
existing AI5a harness verified canonical hashes with one warm-up and one
measured run. All five Stem files agreed with the hashes in the generated
Manifest:

| Artifact | SHA-256 | Result |
|---|---|---|
| Jazz 32-bar Full | `4f84198c26700403da0e654e787327372d0ff4968e82f800ed06a25fe0b47fb3` | Match |
| Afterglow Full | `dfc3a6a3c0a58f2548eca11e4f2f06e4fcb2c1f3e47249a07fe5c061d01ca600` | Match |
| Frequency of Blue Full | `e03cbc1d07f950cc5c2b0051e5c99770db058135f0d3cae2dda4b817c92ff7d6` | Match |
| Frequency of Blue Preview 8s:12s | `9e1de783217769b12605f5aa9a3d613cba058924912ea28452e23d9753c65d59` | Match |
| piano Stem | `69c89833c3efb01e6f7dda311233b21fbbab8098c5249634d19b073441c4ffc3` | Match |
| bass Stem | `5772550fb2aab41566981e6c3d0ef3f64c9e9283df892a600bb56e2e3ec51938` | Match |
| drums Stem | `ff5b8cdc223f9ee95b4f162a8b2898775962205b8c6c92b14398d4397a88c8b3` | Match |
| balance Stem | `a0e5ab2cc37622250e486e2838bc3f2f4b4246f8ff62f544219ee50ff6dd1ddb` | Match |
| room Stem | `e03cbc1d07f950cc5c2b0051e5c99770db058135f0d3cae2dda4b817c92ff7d6` | Match |

The Exact Range artifact SHA-256 was
`d3d8f44651f2aca477a82714d24c3b01c827530fc33f5b96b98386546b852648` in
both runs; it has no canonical baseline. Analysis and fixture raw files retain
per-run hashes/statuses. No reference WAV/Stem was modified.

Limitations: S4/S5 timing is unavailable by design due Preflight; 3/5/10m WAV
analysis is unavailable due existing resource limits; natural-project probe
did not hit the 4 MiB single-entry threshold or 256 entries; retry-after
capacity-bypass was not measured; no cold I/O, allocation counter or cache
read/write benchmark was performed; fixture pitch variation is not universal
causal evidence. Resource caps were preserved.

AI5c completes only Scaling & Cache Decision. AI5d/e remain conditional and
pending; AI5f, AI5 and AI6 remain pending/incomplete.
