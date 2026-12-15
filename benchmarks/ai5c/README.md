# AI5c scaling survey

This directory contains Python-standard-library harnesses, temporary-fixture
generators, and retained raw measurements. No Production code or dependency
was changed. Generated Projects and WAV files are placed in a temporary
directory and removed when each run finishes.

Build plain and profiling binaries using separate target directories to avoid
Cargo feature reuse, then run from the repository root:

```sh
CARGO_TARGET_DIR=/tmp/functone-plain nix develop -c cargo build --release -p functone-cli --locked
CARGO_TARGET_DIR=/tmp/functone-profile nix develop -c cargo build --release -p functone-cli --locked --features render-profiling
nix develop -c python3 benchmarks/ai5c/run_scaling.py \
  --binary /tmp/functone-plain/release/functone \
  --profiled-binary /tmp/functone-profile/release/functone \
  --output /tmp/ai5c-results.json --runs 3
nix develop -c python3 benchmarks/ai5c/probe_cache_capacity.py \
  --binary /tmp/functone-profile/release/functone \
  --output /tmp/ai5c-capacity.json
nix develop -c python3 benchmarks/ai5c/edit_workflows.py \
  --binary /tmp/functone-plain/release/functone \
  --output /tmp/ai5c-edit-workflows.json --runs 3
```

`run_scaling.py --project-only`, `--wav-only`, and `--validate-only` select
subsets. The harness runs each CLI invocation in its own sequential child,
using Python monotonic time and Linux `wait4` for child wall/User/System CPU
and Peak RSS. One warm-up precedes measured runs. The OS page cache is not
flushed; a fresh process is not a cold-I/O run. Profiling phase measurements
are inclusive and should not be summed as disjoint wall time.

Recorded artifacts:

- `project_scaling.json`: S1–S5 Project sizing, Full/Exact/Preview, Preflight
  diagnostics and profiled S3/cache counters.
- `wav_scaling.json`: deterministic 48 kHz stereo PCM16 scaling and Range
  analysis.
- `cache_capacity.json`: duration-varied capacity stress and long-note
  single-entry candidate.
- `edit_workflows.json`: 32-bar Jazz Before/After semantic and managed Graph
  edits.

Synthetic WAVs contain repeating four-second non-silent multi-tone blocks,
amplitude variation and different left/right signals. Project fixtures derive
from the existing Jazz example with deterministic repeated Sequence
instances. The varied case transposes the pitched renderers per repeated
instance. Fixture hashes are stored in the raw JSON. Prior AI5a/b1/b2/b3 data
remains unchanged.

Timings are observations from one environment, not guarantees. Peak RSS is a
child process high-water mark, not allocation volume or exact live-buffer
size. See `docs/AI5C_COMPLETION.md` for measurement conditions, interpretation
and decisions.
