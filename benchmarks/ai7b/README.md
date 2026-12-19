# AI7b long-form multi-output probe

This targeted probe reproduces the T03-derived ~195-second Full Render and
six-root Stem boundary without changing Resource limits. The private T03 source
Project and Stem request are inputs and are not stored here. The script repeats
the arrangement three times using the same deterministic fixture helper used by
AI6b.4c, then records profile validation, one warm-up, three child-process Full
renders, and three six-root Stem attempts.

Run from the repository root with the current native Release CLI:

```sh
nix build .#functone
PYTHONDONTWRITEBYTECODE=1 python3 benchmarks/ai7b/run_longform_probe.py \
  --binary ./result/bin/functone \
  --source-project /path/to/private/T03/raindrop_afterimage.json \
  --stems-request /path/to/private/T03/stems_request.json \
  --output-dir /tmp/functone-ai7b-probe
```

The output directory must not exist or must be empty. It contains the derived
Project, six-root request, rendered Full WAVs, command stdout/stderr, and
`results.json`. Keep these files outside the Engine Repository when they
contain or derive from private trial material. The committed result is a
sanitized summary only. `wait4` records per-child wall/CPU time and Peak RSS;
the CLI report supplies Resource Usage, output frames/bytes, and content hash.
One warm-up precedes the measured runs. This is a single-host observation, not
a general memory requirement. Resource Usage values are estimates/plans, not
measured heap or RSS.

The key comparison is that `large` rejects the Full Render at its
`intermediate_channel_frames` cap while explicit `native_authoring` admits it;
the six-root Stem request still fails its independent
`selected_root_channel_frames` cap. No override or limit bypass is used.

## Six-root extent and split probe

`run_split_stem_probe.py` measures the six requested Roots individually in
request order, confirms the first aggregate boundary using the CLI diagnostic,
and renders the largest successful prefix plus the remaining Roots as two
separate requests. It checks each group's PCM WAV bytes, header, and manifest
timeline against the matching single-root output.

```sh
PYTHONDONTWRITEBYTECODE=1 python3 benchmarks/ai7b/run_split_stem_probe.py \
  --binary ./result/bin/functone \
  --project /tmp/functone-ai7b-probe/t03-repeat3.json \
  --request /tmp/functone-ai7b-probe/t03-six-roots-request.json \
  --output-dir /tmp/functone-ai7b-split-probe
```

The project, request, generated WAVs, and process logs are trial-derived and
belong in the external output directory, not in this repository. The committed
[`split_measurement.json`](split_measurement.json) is a path-free baseline
summary, and [`early_rejection_measurement.json`](early_rejection_measurement.json)
records the candidate early-rejection measurements. Each root and group in
the initial follow-up was measured once; those observations are not a repeated
performance benchmark. The command
rerenders the fixture, so allow several minutes and substantial temporary disk
space. The existing 64,000,000 selected-root channel-frame and 256 MiB WAV
limits are unchanged.

The supported non-range Sequence Composition path reuses its exact Preflight
node dimensions to reject an over-cap multi-root request before Runtime
rendering. The Runtime aggregate check remains as a guard. Generic Graph
fallbacks, ranged requests, and selections without exact frame-zero dimensions
retain the Runtime-time check.
