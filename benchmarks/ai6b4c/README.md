# AI6b.4c profile calibration

`run_profile_calibration.py` creates bounded derived fixtures from the T03
submission and the AI5c Jazz generator, runs `validate`, then compares Full
PCM24 renders and a multi-root T03 Stem request. It performs one warm-up and
three independent child-process measurements for each successful render.
`calibration.json` contains the sanitized raw child reports, Resource reports,
hashes and host summary. Paths to the private T03 files and machine-specific
cgroup details are redacted; the original submissions and WAVs are not stored
here.

## Re-run

Build a clean baseline and current candidate with the repository's pinned Nix
Release toolchain, then run:

```sh
python3 benchmarks/ai6b4c/run_profile_calibration.py \
  --baseline /path/to/baseline/release/functone \
  --candidate /path/to/candidate/release/functone \
  --t03 /path/to/private/T03/raindrop_afterimage.json \
  --t03-stems /path/to/private/T03/stems_request.json \
  --output /path/to/calibration.json \
  --runs 3
```

The output file and temporary WAVs are written outside the repository when
using `/tmp` paths. The harness imports fixture generators from
`benchmarks/ai5b3b` and `benchmarks/ai5c`; set `PYTHONDONTWRITEBYTECODE=1` if
you do not want Python bytecode beside those helpers.

The 187/312-second T03 labels are nominal fixture estimates. The 3-repeat
render's actual output length includes the original ending and tail and is
reported by the CLI. Failed preflights report the first crossed Resource; later
fields are deliberately left uncomputed and must not be inferred from those
partial reports.
