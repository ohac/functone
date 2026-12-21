# AI8b — Incremental Rendering Optimization

Status: **Complete**. AI8a and AI8b are Complete; AI8c and AI8d have not
started. AI8 overall remains in progress. AI5d is still Deferred, and M5.1 and
H.3 retain their existing incomplete/deferred status.

## Cache management and limits

`functone render PROJECT.json --cache-dir DIR` remains opt-in. The default
directory limit is 1 GiB; `--cache-max-bytes N` changes it from 0 through a
finite implementation ceiling of 64 GiB. The existing 512 MiB per-entry limit
is unchanged. The same options are accepted by Node Output and Stem Render.
Every request still performs Project validation and Resource Preflight before
looking up cached audio. Cache size is not part of Resource Usage and never
reduces a planned resource value.

When storing an entry would exceed the configured directory capacity, the
cache evicts only verified, regular, canonical `.fsc` entries, oldest modified
time first. A hit updates the file modification time. Equal timestamps are
ordered by ascending lowercase Render Key filename. If an entry alone exceeds
either entry limit, it is skipped without evicting existing entries. If
unrecognized files occupy too much of the `.fsc` budget, valid entries are
retained and the store is skipped. Lock, removal, or write failures never fail
the audio render.

`functone cache info --cache-dir DIR --json` reports entry-file count, total
regular `.fsc` bytes (including temporary `.fsc` files), capacity, lock
presence, and temporary-file count/bytes. It does not read or hash payloads.
`cache prune` evicts old verified entries to meet the requested/default
capacity; `cache clear` removes only entries whose name, header, dimensions,
and payload SHA-256 are valid. Neither command recursively removes the
directory, symlinks, subdirectories, or unrelated files. A leftover lock is
not automatically deleted. For recovery, first ensure no Functone process is
using the directory, inspect it with `cache info`, then manually remove the
stale `.functone-cache-lock` and any confirmed stale `.tmp-*` files inside that
cache directory before retrying. Never remove a lock while a renderer may be
active.

The same Sequence Renderer cache is used by Full Render, Exact Range (full DSP
history with direct selected-range PCM encoding), Node Output, and Stem Render. Node/Stem
selection does not change the renderer key. Preview does not use persistence.
Sample Renderer output and external/sample-dependent Voice Graph outputs are
not persisted. A missing Linux host identity or unreadable running executable
identity disables persistent reuse before the cache directory is opened or
pruned. MemoryRenderCache statistics remain separate.

## Key and file compatibility

The AI8a typed, resolved renderer dependencies remain the source of the key:
ordered expanded Note plans and curves, sequence extent, renderer settings,
Voice Graph and arguments, Tempo Map, Tuning, Sample Rate, and output extent.
The project file as a whole is not the key. The Build Fingerprint still hashes
all Rust source files under the participating workspace crates, their Cargo
manifests, workspace/Cargo.lock, and the CLI build script. It is extended with
the SHA-256 of the running Native executable, compiler/profile/feature data,
target properties, and the Linux CPU, OS release, and kernel identity. If any
identity needed for safe reuse is unavailable, reuse is skipped. The key domain
was advanced to v2; old entries are safe misses. The on-disk Q4.28 format is
unchanged: `FQ28SC01`, version 1, 100-byte header, planar little-endian `i32`
payload, and SHA-256 validation.

All loads, corruption cleanup, quota checks, eviction, clear, and publication
use the existing create-new lock. A damaged entry with the expected key and a
recognized current-format header can be removed while holding the lock;
unknown files are retained. Writes use a temporary file plus same-directory
hard-link publication. A lock collision disables caching or returns a
management diagnostic, while ordinary rendering continues.

Key review: the resolved renderer, scheduled Note plans, Voice Graph, Tempo
Map, and Tuning are typed values with ordered map fields and are length
prefixed as one dependency record before SHA-256. Their Rust `Debug` spelling
is not treated as a portable serialization contract. The v2 key domain and
the build fingerprint of each participating source/manifest make an
implementation or toolchain change a safe miss; the running executable's
content hash adds a final Native-build identity. `build.rs` watches each
participating `src` directory as well as every discovered file, so adding or
removing a Rust source file reruns fingerprint generation. Future changes to
key semantics must advance the key domain.

## Verification

Focused tests in `crates/functone-cli/src/persistent_sequence_cache.rs` cover
Q4.28 planar round-trip, corruption, capacity bounds, LRU hit refresh,
deterministic timestamp tie-breaking, oversized-entry skip without eviction,
unrelated-file retention, and lock conflict. The integration test
`crates/functone-cli/tests/persistent_sequence_cache.rs` uses the three-part
`multi_part_project.json` across processes. It verifies Full → Node, Full →
Stem, Stem → Full, Exact Range Node/Stem reuse, one-Note and Voice edit
invalidation, downstream Mix reuse, curve identity, warm-cache Resource
rejection, zero-capacity skip, lock fallback, manager CLI behavior, corruption
recovery, and byte-identical cached/uncached WAVs.

AI8b's 192-second Jazz S3 measurements are stored with raw child process data,
the complete non-rendering `large` Resource Preflight report, and reproduction
commands in `benchmarks/ai8b/`. The experiment reuses the
AI5c three-repeat fixture, one warm-up per target condition, and three
independent Release-binary child processes per measured condition. It reports
Wall/User/System time, child Peak RSS, Resource Usage, output hashes/sizes,
cache counters/bytes, and retained cache bytes. Benchmark data measures these
paths on this host; it does not identify the cost of a particular allocation or
promise a general speedup or memory reduction.

| Condition | Wall median [range] | CPU user / system median (s) | Child peak RSS median (KiB) | Cache result | Output |
|---|---:|---:|---:|---|---|
| Cache disabled | 2.017 [2.017, 2.042] s | 1.756 / 0.248 | 373,992 | None | PCM24, 9,216,000 frames, 55,296,044 bytes; `488fbaa7…f743bf9` |
| Cold cache | 2.265 [2.257, 2.272] s | 1.915 / 0.337 | 374,068 | 6 misses; 221,184,600 bytes written | Same final WAV hash/size |
| Warm cache | 1.391 [1.378, 1.397] s | 1.123 / 0.260 | 367,296 | 6 hits; 221,184,600 bytes read | Same final WAV hash/size |
| One Note changed | 1.961 [1.955, 1.970] s | 1.695 / 0.258 | 372,064 | 5 hits, 1 miss; 184,320,500 read / 36,864,100 written | Edited WAV `3c93493b…98c02dac`, 55,296,044 bytes |
| Downstream Mix Gain changed | 1.385 [1.382, 1.390] s | 1.135 / 0.242 | 368,156 | 6 hits; 221,184,600 bytes read | Changed final WAV `2371259a…2b08a840`, 55,296,044 bytes |
| Warm Stem Render | 0.910 [0.909, 0.914] s | 0.732 / 0.175 | 224,516 | 6 hits; 221,184,600 bytes read | 3 PCM24 stems, 82,944,132 bytes total; individual hashes below |

The unchanged 192-second Full Render hash is identical across disabled, cold,
and warm conditions. The three Stem files are each 9,216,000 frames and
27,648,044 bytes: piano
`f1dcd451db352c1815236fa3dbb0812624160424eebe4f4dec4bc3fb3a1ffe28`, guitar
`c93f59aca177f84622dd9351e872013674af025c773182b7bd2c9053cb83f9d5`, and
bass `217f563ec3d4cffe39fe5ab5e6890483f90f86931f4fe52cd391bc9cee963009`.
All trials had zero evictions. The retained 1 GiB cache contained
221,184,600 bytes after six renderer outputs (the changed-Note case retained
258,048,700 bytes after replacing one renderer result). The wall-time warm
median was about 31.0% below the uncached median on this host; this is a
fixture-specific process-level observation, not an allocation attribution or
universal promise. Raw CPU/RSS ranges, resource reports, per-stem hashes, and
every trial are in `benchmarks/ai8b/cache_benchmark.json`.

The complete `large` preflight plan was 2,496 expanded Notes, 9,216,000 output
frames, 55,296,000 renderer output frames, 70,502,400 cumulative Voice Graph
node frames, 92,160,000 intermediate channel frames, and maximum gate
polyphony 10. The plan is explicitly
marked as estimated/exact per resource and says audio was not rendered during
preflight. These planned values are distinct from child Peak RSS. The benchmark
used the same final Release binary for all conditions (SHA-256
`6d41f7648d6f1241471ccd301daed6d394dd25a95381a54565e764c6c24286d6`, CLI
0.1.0, Rust 1.85.1). The raw JSON also retains CPU times, Resource Usage
reports, actual cache stats, and ranges for every trial.

## Verification

- `nix develop -c cargo fmt --all -- --check`, full
  `cargo test --workspace --locked`, and strict all-target Workspace Clippy
  passed. The 3 persistent-cache integration tests were rerun after adjusting
  their sandbox expectations; normal host tests observe reuse, while a Nix
  build sandbox without host identity observes safe Skip and still checks
  byte-identical output.
- Native CLI Release build passed. The Release binary hash above is the binary
  used for the final benchmark and WAV regressions.
- WASM `wasm32-unknown-unknown` workspace check and Release build passed.
  WASI `wasm32-wasip1` workspace check and Release `wasm-smoke` build passed;
  Wasmtime smoke exited 0.
- `nix flake check` passed with one executed `x86_64-linux` check action; it
  omitted `aarch64-darwin`, `aarch64-linux`, and `x86_64-darwin`.
  `nix build .#functone --no-link` passed.
- `benchmarks/ai6b4a/run_canonical_regression.py` passed all four canonical
  WAVs and five Stem WAVs, including Manifest-to-file hashes and sizes. The
  Manifest JSON hash was informational and differed as expected from the
  recorded metadata serialization.
- MP8b, MP8c, MP9a, MP9b, and MP9c public Projects were rendered with their
  existing recorded WAV SHA-256 values. The MP9c value is
  `5776766c…cc47d72a`, as documented in `docs/MP9C_COMPLETION.md`.
- JSON parsing, Markdown relative-link validation, and `git diff --check`
  passed. Existing Project format, DSP, Resource limits, and Render Key
  contracts are unchanged.

## Limits and deferred work

This milestone does not persist arbitrary DAG Node results, final WAVs,
Analysis, Sample Renderer outputs, or Preview state, and does not skip
unrequested Sequence Renderers during Node/Stem preparation. Resource limits
are unchanged. Persistent caching beyond this renderer-local scope remains
part of Deferred AI5d; long-form and peak-memory work is AI8c.
