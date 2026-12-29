# CY7c.7b — ABI v2 Block-Aware Fuel Policy and Diagnostics

## Result

CY7c.7b is complete. ABI v2 Stateful Plugin Process calls now use a finite
default Fuel allowance based on the actual frame count of each call. ABI v1,
the ABI v2 binary contract, manifests, Guest DSP, and all existing hard
ceilings are unchanged. The policy changes the maximum work allowed in one
call; it is not a Guest optimization and does not promise lower Fuel use or
wall-clock time.

## Policy

The default is:

```text
min(1,000,000,000, 10,000,000 + actual_process_frames * 2,500,000)
```

The coefficient came from a measured external Piano Mono Ballad at 256 frames:
the maximum successful call used 569,940,711 Fuel (2,226,331 Fuel/frame). The
coefficient was rounded upward to 2,500,000. This is evidence from one Bundle
and workload, not a universal worst-case estimate. The default ceiling is
650M at 256 frames and reaches the unchanged 1B hard ceiling at 512 frames.
The actual final short block gets a budget based on its shorter actual frame
count, rather than the Manifest maximum.

ABI v2 lifecycle calls without a frame count remain fixed at 10M by default.
Reset Event is part of Process. Explicit `--plugin-fuel-per-call N` remains a
fixed budget for every call and is never automatically raised. ABI v1 keeps
its 10M fixed default and unchanged explicit option behavior. Per-Instance and
Per-Project defaults and ceilings remain 1T/10T and 10T/100T respectively.
There is no retry after Fuel Exhaustion or Trap; Reset and re-create do not
refill cumulative budgets.

## Measurements and output stability

Detailed per-Block Piano Mono and Cymbalium Plate 128 measurements are in
[CY7C7B_MEASUREMENTS.md](CY7C7B_MEASUREMENTS.md). The Piano Ballad succeeds at
256, 512, and 1024 frames with the new default, while 2048 and 4096 still
exhaust the 1B hard ceiling at frame 53,248. This demonstrates that the
policy improves several practical settings but does not remove hard-limit
failures. The smaller-block hint is not a success guarantee.

The external Piano one-second C4 output matched across all five Block Sizes
(PCM24 SHA-256
`87173c6361deba081c38e4e58bf7336f6bfe7e2cf1e443479f5eed41498a96dc`). The
four-note Ballad successful rows matched SHA-256
`f7e877d938ad8862c8e32a5a3c51dc5cd7fe5370d91f6bd2e5906f7ef2bbdc5c`; the
256/512/1024 runs also matched the previous explicit-1B result. Piano PCM16
and PCM24 each matched between block-aware default and explicit fixed 1B.
Explicit 10M failed as requested and published no WAV. Cymbalium Plate 128
matched PCM24 SHA-256
`81425a65c5e322d4f8132635851899c9404d3334418fe490f63d95f35d501ad1` at all
five Block Sizes.

The synthetic CY7c.2b Project smoke passed Full/Repeat, Node, Stem, Exact
Range, fan-out, independent-state, and expected error/output-protection
checks. The 960,000-frame 3-node repeated-Strike PCM24 hash remained
`d758983ba667ba99f5f8935f678e7ccd09dc9ee4b23bcd6626d121e878230945` at all
five Block Sizes. Synthetic Instrument, Stereo Instrument, Effect, and
Resonator runtime regressions also passed with the new default.

AI5f canonical regression passed all four canonical WAVs and all five Stem
WAVs, including expected SHA-256 and byte size. The W08 Stem Manifest bytes
and hash are informational because its new additive Fuel Policy fields alter
the report JSON; all five declared Stem WAV hashes and sizes match.

## Diagnostics and safety

ABI v2 summaries report policy mode, explicit/default status, base budget,
Fuel-per-frame coefficient, effective Block ceiling, effective Process
ceiling, and unchanged hard ceiling. Fuel Exhaustion adds effective per-call
limit and policy fields to the existing structured diagnostic. It continues
to identify per-call versus cumulative limits and reports the actual Process
block start and frame count. At the 1B hard ceiling the message does not
suggest raising the limit. Diagnostics cause no extra Guest calls.

The Host sets Fuel to the minimum of the applicable call allowance, remaining
Instance allowance, and remaining Project allowance. Actual Wasmtime Fuel
deltas are recorded once. Exhausted calls are not retried. Existing atomic
output protection remains in place.

## Verification

Passed on local `x86_64-linux`:

- `nix develop -c cargo fmt --all --check`
- `nix develop -c cargo test --workspace`
- `nix develop -c cargo test --workspace --features functone-cli/plugin-wasmtime`
- `nix develop -c cargo clippy --workspace --all-targets -- -D warnings`
- `nix develop -c cargo clippy --workspace --all-targets --features functone-cli/plugin-wasmtime -- -D warnings`
- Native Workspace Release, both plugin-disabled and `plugin-wasmtime` enabled
- Workspace Check and Release for `wasm32-unknown-unknown`
- Workspace Check and Release for `wasm32-wasip1`
- `nix flake check`
- `nix build .#functone .#functone-tiny --no-link`
- `nix develop -c bash scripts/test-cy7c2b-smoke.sh`
- AI5f canonical regression: `benchmarks/ai6b4a/run_canonical_regression.py`
- External read-only Piano Mono and Cymbalium Plate 128 measurements
- `git diff --check`

`nix flake check` reported that aarch64-linux and Darwin systems were omitted
as incompatible; those platforms are not claimed as tested. No external
Bundle was copied into or changed in this repository.

## Remaining limits

The 1B Fuel/call, cumulative Fuel, Guest Memory, and other resource ceilings
remain as before. Plugins whose single call consumes more than 1B Fuel still
fail. The empirical coefficient needs broader real-world workload evidence
before it can be considered representative. CY7c.7a remains Partial. No work
beyond CY7c.7b is included.
