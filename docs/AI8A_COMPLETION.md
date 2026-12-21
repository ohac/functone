# AI8a — Persistent Sequence Renderer Cache

Status: **Complete** for explicit, Native CLI, full Sequence Renderer reuse.
AI8b–AI8d have not started. AI5d remains Deferred as an overall milestone;
M5.1 and H.3 remain in their prior incomplete/deferred states.

## Contract and boundary

Use `functone render PROJECT.json --cache-dir DIR`. Persistence is disabled by
default. The selected Project is still read, validated, and resource-preflighted
on every invocation. A hit replaces only the full `PositionedAudio` generated
by one Sequence Renderer before it becomes a Source for the Composition Graph.
The cache retains its frame-zero start, exact frame/channel dimensions, Sample
Rate, and planar Q4.28 `i32` samples. PCM16/PCM24 conversion remains downstream.

The renderer key hashes only relevant renderer-local inputs: ordered resolved
Note plans (start, Gate/extent, pitch/frequency, amplitude, Pan, effective
Attack/Release and all Note Curves), resolved Sequence length, Renderer
configuration and Voice arguments, the referenced Voice Graph definition,
Tempo Map, Tuning, Sample Rate, and planned output extent. This is not a hash
of the whole Project. The Composition Graph and unrelated Renderers are not in
the key, so downstream Gain/Mix edits preserve Sequence cache entries. Tests
observe this behavior with exact Hit/Miss counters.

The build fingerprint hashes Rust source and Cargo manifests/lockfile for the
CLI, Analysis, Core, DSP, Math, Project, and Sequence crates, together with the Rust compiler
version, target environment/features, Cargo profile/optimization/debug mode,
encoded rustflags, enabled CLI feature set, CLI version, and a cache-key domain
separator. The runtime identity includes Linux CPU model/vendor/family/stepping
and feature flags, `/etc/os-release`, and `/proc/version`. If this identity is
unavailable, cache entries are skipped. This deliberately fail-closed identity
is conservative; it does not claim that all Pure floating-point results are
portable across arbitrary systems.

Sequence Voice Graphs containing `sampler` are excluded because the current
path may depend on external Asset contents and placement decoding. Separate
Sample Sequence Renderers are also not persisted. Preview Range and selected
Node Output are not cached. Exact Range uses the existing full-render-then-crop
path and can reuse the same complete Sequence outputs. Other supported
Voice Graph operations are included through their typed definitions and
resolved arguments. A cache miss or storage skip always continues through the
ordinary render path.

## Binary format and safety

Each `.fsc` file has the 100-byte header `FQ28SC01`, format version 1, 32-byte
renderer key, Sample Rate, Channel count, signed Start Frame, Frame count, and
32-byte SHA-256 of the payload. The payload is channel-major planar signed
`i32` little-endian Q4.28 data. Header dimensions must match the already
validated renderer plan and exact on-disk length before audio buffers are
allocated; checked arithmetic and host `usize` conversion guard dimensions.
The payload digest is checked before returning a hit.

The directory limit is 1 GiB and the per-entry limit is 512 MiB. No eviction is
performed: writes skip at capacity while rendering succeeds. A create-new
directory lock serializes quota checks and writes across CLI processes. A
stale `.functone-cache-lock` after abrupt process termination safely prevents
new writes until removed; reads and normal rendering remain available. Writes
use a unique temporary file, flush and `sync_all`, then publish by a same-
directory hard link that does not replace a pre-existing entry. Failed writes
are skips, not render failures. Corrupt entries are reported as misses and
removed best-effort before regeneration. Do not treat the cache directory as
authoritative Project data; it can be deleted at any time.

The command reports `persistent_sequence_cache hits=… misses=… skips=…
bytes_read=… bytes_written=… reasons=…` on stderr. These counters are separate
from the in-process `MemoryRenderCache` and GM Source Runtime Reuse counters.
Cache state does not alter Resource Usage accounting: the same limits and
renderer/graph plans are checked before lookup, including on a hit.

## Verification fixture and invalidation

The integration test uses the public three-Renderer
[`multi_part_project.json`](../examples/early_cli/multi_part_project.json) and
separate CLI processes. It confirms uncached, cold, and warm final PCM24 WAV
bytes match; the first cold render reports three misses and the next process
reports three hits. Editing one part's Note or its Voice Graph reports one
miss and two hits. Editing a downstream Mix Gain reports three hits. Tempo or
Sample Rate changes report three misses. It also checks Exact Range cache
reuse, output equality for an Amplitude/Pitch/Formant Curve Project, curve
invalidation, corrupt payload recovery, and that a lower Resource override
still rejects a warm-cache request before publishing a WAV. Unit tests cover
Q4.28 planar round-trip, frame/channel/rate metadata, payload corruption, and
storage-capacity skip.

Re-run the focused tests:

```sh
nix develop -c cargo test -p functone-cli --locked --bin functone persistent_sequence_cache
nix develop -c cargo test -p functone-cli --locked --test persistent_sequence_cache
```

## Long-form measurement

The standard-library-only Linux harness
[`run_cache_benchmark.py`](../benchmarks/ai8a/run_cache_benchmark.py) reuses
AI5c's deterministic 192-second, 48 kHz Jazz S3 fixture (2,496 expanded Notes,
six Sequence Renderers), runs one warm-up per condition, then executes three
alternating cold-cache, warm-cache and uncached CLI processes. Generated
Project, cache, and WAV data live in a temporary directory; compact raw child
results and summaries are retained in
[`cache_benchmark.json`](../benchmarks/ai8a/cache_benchmark.json). It records
binary hash, compiler, host, Resource Profile, Wall/User/System CPU, child Peak
RSS, cache counters and bytes, output dimensions/size/hash. Linux `wait4`
Peak RSS is a process high-water mark, not live payload or allocation volume.

Release binary SHA-256: `fe7f43d528c89bd2f01b3fde579d5d7d6da3312346886b4ab7c224123ebb3f8b`.
The recorded Project SHA-256 matches AI5c's S3-repetitive Project exactly,
so its existing `large` preflight plan applies: 2,496 expanded Notes,
9,216,000 output frames, 55,296,000 renderer output frames, 70,502,400
cumulative Voice Graph node frames, 92,160,000 intermediate channel frames,
and maximum gate polyphony 10. These are planned metrics, not RSS.

| Condition | Wall s median [min, max] | User CPU s | System CPU s | Child Peak RSS KiB | Persistent I/O and disk | Output |
|---|---:|---:|---:|---:|---|---|
| Cache disabled | 2.0801 [2.0491, 2.1602] | 1.8096 [1.7770, 1.8320] | 0.2617 [0.2609, 0.3107] | 373,656 [373,540, 373,868] | 0 bytes | PCM24, 9,216,000 frames, 2 ch, 55,296,044 bytes |
| Cold (6 misses) | 2.2872 [2.2785, 2.8685] | 1.9251 [1.9161, 2.4213] | 0.3515 [0.3513, 0.3867] | 373,776 [373,552, 374,252] | 221,184,600 bytes written / retained | Same |
| Warm (6 hits) | 1.4104 [1.4038, 1.4264] | 1.1069 [1.1066, 1.1150] | 0.2926 [0.2816, 0.3123] | 367,120 [366,984, 367,192] | 221,184,600 bytes read / retained | Same |

All nine measured output hashes were
`488fbaa7fa7369965bef6cbc3afa9f621db6d8bb7aed5eb9441d731f2f743bf9`.
On this host, warm rendering was about 32.2% faster by wall median than the
uncached run; cold rendering was about 10.0% slower. One cold observation was
an outlier, visible in its wide Wall/User CPU range. Warm Peak RSS was
approximately 6.4 MiB lower in these process-level observations. This is not
proof of a particular allocation change or a general memory benefit.

The cache's warm path may reduce repeated computation while increasing disk
I/O and retained disk use. The observation above is specific to this fixture
and host and does not promise lower RSS or a universal speedup.

## Verification

- `cargo fmt --all -- --check`, `cargo test --workspace --locked`, and strict
  `cargo clippy --workspace --all-targets --locked -- -D warnings` passed in
  the pinned Nix development shell. The focused cache unit and integration
  tests also passed directly; independent CLI processes confirmed exact cold,
  warm, edit-invalidation, Exact Range, and corruption-recovery behavior.
- Native Release build, `wasm32-unknown-unknown` and `wasm32-wasip1` checks and
  Release builds passed. The Release WASI `wasm-smoke.wasm` completed under
  Wasmtime with exit status 0.
- `nix flake check` passed its one configured `x86_64-linux` check action;
  it omitted `aarch64-darwin`, `aarch64-linux`, and `x86_64-darwin`.
  `nix build .#functone --no-link` passed.
- The AI5f canonical regression harness passed all four WAVs and five Stem
  WAVs with exact recorded hashes and sizes. It also checked each Stem WAV
  against the generated Manifest. The Manifest JSON file's own hash is
  informational and differs because the generated metadata is versioned.
- The MP8b, MP8c, MP9a, MP9b, and MP9c public Project examples each rendered
  with their previously recorded WAV SHA-256. JSON and diff checks passed.
- In the Nix build sandbox, Linux host identity files are unavailable, so the
  integration test confirms that all renderer entries safely skip persistent
  caching with `host_runtime_identity_unavailable`; it does not assert Hits
  there. Host-side integration tests and the recorded benchmark ran with the
  native identity available and observed the expected Hits/Misses.

## Deferred work and limits

- The cache does not persist arbitrary Runtime DAG Node outputs, Final WAVs,
  Analysis, Sample Renderer outputs, or Preview state.
- No eviction, cache management command, remote cache, or persistent schema
  compatibility beyond format/build fingerprints is provided.
- Source fingerprinting is conservative across source/toolchain changes but
  still depends on the host identity fields available on Linux.
- AI8b incremental rendering, AI8c long-form/memory work, and AI8d integration
  review remain future milestones. Resource limits and the existing
  Exact/Pure/Impure, Q4.28, Render Key, and Memory Cache contracts are unchanged.
- AI5d remains Deferred; this bounded implementation does not complete its
  broader persistent-render-cache scope.
