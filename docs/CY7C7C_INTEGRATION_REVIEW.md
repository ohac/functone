# CY7c.7c — Production Integration Review

> **Historical status note:** This review records the state at CY7c.7c. The
> real Piano Stereo Bundle blocker below was subsequently resolved and tested
> by CY7c.7d. See [CY7c final review](CY7C_FINAL_REVIEW.md) for the closeout
> decision and the remaining unverified cases. The historical findings here
> are not rewritten as if the later Bundle had already been available.

## Scope and outcome

This review reconciles the current CLI, Project v2, Manifest v2, ABI v2 Fuel,
Stereo, and parameter-discovery descriptions. It makes no ABI or Project
Format change and does not alter any external Plugin repository. CY7c.7a
remains **Partial**: no externally supplied Stereo Bundle passed the current
Manifest schema. This review does not close CY7c as a whole.

## Current command and graph contract

- `project render` handles Project v1 under its existing contract. Project v2
  supports Full, Repeat, Exact Range, Node Output, and Stem Render through the
  persistent ABI v2 scheduler.
- Project v2 resolves audio channel layout from the validated Manifest. The
  accepted spellings are `mono` and `stereo_lr`. Instruments have no Audio
  input and one output; Effects and Resonators have one input and one output
  with matching layouts. Project v2 supports both Mono and Stereo graph
  execution.
- `stems render` emits each Project v2 target's Manifest-declared Mono or
  Stereo shape. Each target has its own persistent Guest state while using
  the shared operation ledger.
- Standalone ABI v2 `plugin test` remains limited to Mono Instrument output.
  Effect and Resonator standalone execution and Stereo standalone execution
  are not implemented. `inspect`/`verify` do not execute Guest DSP.
- Unsupported Project v2 cases remain explicit: Preview Range, external audio
  input, sidechain, multiple Audio ports, Audio fan-in, and implicit channel
  conversion. Audio fan-out is supported.

CLI Help and the current Project/Manifest/Authoring/README summaries now agree
on those boundaries. Older completion records remain historical snapshots.

## Fuel contract review

The Production Host and CLI agree with CY7c.7b:

| Call | Default per-call allowance |
|---|---:|
| ABI v1 Guest calls | Fixed 10,000,000 |
| ABI v2 Create, Reset Export, Destroy, allocation and other calls | Fixed 10,000,000 |
| ABI v2 Process | `min(1,000,000,000, 10,000,000 + 2,500,000 × actual_process_frames)` |

The Process formula uses the frame count of the individual call, including a
short final block, rather than the Manifest maximum. `--plugin-fuel-per-call`
is an explicit fixed allowance and is not automatically increased. The
per-Instance and per-Project cumulative budgets remain finite and unchanged.
Reset, Destroy, and re-create do not replenish them. There is no automatic
retry, hidden Block Size change, or Hard Ceiling expansion. Fuel Exhaustion is
a failed render and output publication remains atomic. `--plugin-diagnostics`
is opt-in; diagnostics are observational and tests cover unchanged PCM/Fuel.

The external Piano four-note Ballad limitation is retained from the measured
CY7c.7a/7b results: 2048 and 4096 frame blocks exhausted the 1,000,000,000
per-call ceiling at Project frame 53,248. Smaller blocks succeeded in that
particular workload; neither smaller blocks nor the block-aware policy are a
success guarantee for other Plugin workloads. No higher limit is suggested.

## Stereo Bundle compatibility

The Manifest spelling is strictly `stereo_lr`; Host validation is not relaxed.
Read-only inspection of the available external Piano Stereo development
Bundle still failed before Guest execution with `invalid v2 audio port
schema`, because it declares `stereo`. That Bundle was not changed or run.
Consequently, real external Stereo Bundle execution remains **Blocked / not
verified**. Existing Synthetic ABI v2 Stereo Host and Project Graph tests are
separate evidence and must not be represented as real-SoundFont validation.

## Parameter discovery

The shared optional `allowed_values` field remains in the strict Manifest v1
and v2 Parameter schema. The Host validates values before Guest Create;
Inspect and Info include the field only when it is declared. Existing tests
cover all Parameter types, malformed/empty/duplicate domains, default and
range consistency, runtime rejection, and additive JSON behavior.

Read-only `plugin inspect --json` against the available external development
Bundles returned the declared `preset` domains:

| External Bundle | Preset count | Preset IDs |
|---|---:|---|
| functone-drum | 13 | `kit`, `maple_14x5_5`, `brass_14x6_5`, `piccolo_14x3_5`, `vintage_dry`, `kick_22_studio`, `kick_18_jazz`, `kick_24_rock`, `tom_10`, `tom_12`, `tom_14`, `tom_16`, `brush_snare` |
| functone-bass | 6 | `p_bass_finger`, `j_bass_bridge`, `p_bass_pick`, `ebass_slap`, `upright_walking`, `upright_ballad` |
| functone-keys | 24 | `mki_classic`, `mki_suitcase_trem`, `mkii_bark`, `dyno_bell`, `wurli_200a_classic`, `wurli_200a_tremolo`, `wurli_200a_hot_bark`, `rhody_r1`, `pianet_n`, `pianet_t`, `electra_piano`, `clavinet_d6`, `vintage_reeds`, `toy_piano`, `celesta`, `cp80`, `vibraphone`, `marimba_concert`, `marimba_bass_soft`, `xylophone`, `kalimba_classic`, `kalimba_buzzy`, `harpsichord_8ft`, `harpsichord_full` |
| functone-guitar | 5 | `acoustic_steel`, `nylon_classical`, `electric_strat_clean`, `electric_jazz_archtop`, `electric_rock_drive` |

These were existing external development Bundles inspected read-only. No
Manifest or Bundle was edited, rebuilt, installed, copied, or committed here.

## Regression evidence

The following passed on the available x86_64-linux environment:

- `cargo fmt --all --check`.
- `cargo test --workspace` and
  `cargo test --workspace --features functone-cli/plugin-wasmtime`.
- Strict Clippy in both configurations (`--workspace --all-targets -- -D warnings`).
- Native Release builds with the Plugin Host disabled and enabled.
- `wasm32-unknown-unknown` and `wasm32-wasip1` workspace check and Release
  builds.
- `nix flake check` (the flake reports omitted incompatible
  `aarch64-linux`, `aarch64-darwin`, and `x86_64-darwin` systems).
- `nix build .#functone .#functone-tiny --no-link`.
- CY7c.2b synthetic Project v2 smoke, CY7c.4a pedal production test, and
  CY7c.6b.2 standalone / Project PCM24 comparison.
- AI5f canonical regression: 4 WAV files and 5 Stem WAV files matched their
  expected SHA-256 and byte sizes. The W08 JSON manifest itself is
  informational and differs because it includes runtime report fields; all
  five declared Stem WAV hashes and sizes matched.
- `project render`, `stems render`, and `plugin test` Help were checked against
  the rebuilt Plugin-enabled Release CLI.

CY7c.6c synthetic coverage is included in the passing Plugin-enabled
workspace suite, including Stereo channel mismatch rejection, Stereo Effect
processing, Stereo Stem shapes, root mixing, fan-out, and block invariance.
No real external Stereo Bundle was available under the accepted `stereo_lr`
schema. Cross-architecture behavior was not measured.

## Remaining limitations

- CY7c.7a remains Partial until an external Stereo Bundle declares and passes
  the Host's `stereo_lr` contract and is exercised end-to-end.
- The external Piano Ballad may still exhaust Fuel at 2048/4096 frames; the
  1B ceiling is intentional and unchanged.
- Standalone ABI v2 Plugin Test remains Mono Instrument only.
- Project v2 has no external audio input, sidechain, multiple Audio ports,
  Audio fan-in, or implicit channel conversion.
- Host Fuel is a deterministic instruction budget, not a wall-clock timeout.
- CY7c remains In Progress; this documentation/consistency review does not
  change that status.
