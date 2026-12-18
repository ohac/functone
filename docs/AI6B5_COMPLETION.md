# AI6b.5 — GM Reference Measurements

Status: **Complete** for the requested representative preset survey. AI6b.6
is not started; AI6b and AI6 remain in progress.

## Scope and conditions

Reproduced the T02-derived matched single-note comparison and measured six
representative GM presets using the public DSP source renderer. Conditions,
one-factor variations, interpretation limits, CSV schema, and command are in
[`AI6B5_GM_REFERENCE.md`](AI6B5_GM_REFERENCE.md) and
[`benchmarks/ai6b5/README.md`](../benchmarks/ai6b5/README.md). No individual
Trial materials or audio artifacts were added.

The 48 kHz, E4, velocity 0.3, 12,857-frame matched source test measured
Program 5 RMS -17.360 dBFS and Program 29 RMS -40.795 dBFS, a 23.435 dB gap.
This matches the historical relative difference (23.435 dB) but not its
absolute levels: the prior private report records -23.380/-46.816 dBFS. That
single-note record does not preserve the precise Node Tap, RMS window, or
analysis domain, so its common 6.02 dB offset cannot be attributed or exactly
aligned. The approximately 38 dB full-song Keys/Guitar gap remains a
separate arrangement-dependent observation. No universal gain correction is
recommended.

The deterministic CSV was generated three times by one Release executable;
all files matched SHA-256
`0c1a0ac5506400bc5d6455f305f3692a41ef2fcdde061483eff83daedbd92366`.
The recorded toolchain is rustc/Cargo 1.85.1 and the harness executable hash
is `8e03d83a629f4024eeeb8ec5c65c6527574c38bf3ec14abc4a22471f703d9b89`.
The public table reports direct mono Q4.28 source samples, with no Effects,
Mix Gain, or peak normalization. No LUFS or listening conclusion is claimed.

## AI6b.4 closure

AI6b.4a last-consumer output release, AI6b.4b borrowed Graph Mix inputs, and
AI6b.4c finite Native `native_authoring` Profile have their separate evidence
and completion records. All three changes were adopted and their individual
completion conditions were met. Therefore AI6b.4 is **Complete**. This does
not remove the approximately 312-second T03 Voice Graph cap or the long
multi-root Stem selected-root cap. A simultaneous-live-audio budget, Freeze,
and Persistent Render Cache remain deferred; AI5d remains deferred.

## Verification

- New GM harness: run in Release through the pinned Nix development shell;
  three output repetitions were byte-identical.
- CSV values, IDs, and command/link targets were checked against the harness
  and `GmPresetId` 1-based identifiers.
- Production Rust and Build inputs were unchanged. The prior build/test,
  canonical WAV/Stem regression, Native/WASI/WASM, and Nix evidence from
  AI6b.4c is reusable for this documentation and standalone-harness-only
  change; no new production regression claim is made.
- Nix-shell startup required escalation because the sandbox's read-only Nix
  fetcher lock prevented evaluation on the first attempt. The approved rerun
  succeeded.

## State

- AI6a: Complete; AI6b.1–AI6b.5: Complete.
- AI6b.6: Not started; AI6b: In progress; AI6: In progress.
- AI6b.4: Complete; AI6b.5: Complete.
- AI6b.4 simultaneous-live-audio cap, Freeze, persistent Cache: deferred.
- AI5d: Deferred; M5.1: Incomplete / Deferred.
