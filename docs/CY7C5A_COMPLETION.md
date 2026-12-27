# CY7c.5a — ABI v2 Audio Input Host Integration

## Scope

The Production Wasmtime Host now runs ABI v2 `effect` and `resonator`
Manifests with exactly one Mono `q4_28_planar_i32_le` Audio Input and one
Mono output. Existing Instruments continue using the no-input API. Project v2
Audio Graph connections remain out of scope for CY7c.5b; Cymbalium external
excitation remains out of scope for CY7c.5c.

`PluginRuntime::instantiate_audio_v2` returns the existing persistent v2
instance type. `process_with_input(Some(&[i32]), events, frames)` accepts one
input sample for every output frame. `process` remains the no-input Instrument
entry point and rejects Audio Input plugins. The Host does no PCM conversion.

## Buffer and Failure Contract

The Host allocates input and output data independently in Guest Memory and
copies the caller's input as little-endian Q4.28 i32. At 4096 frames, the
input and output data each occupy 16 KiB. The returned `Vec<i32>` is another
16 KiB host-side output allocation. Descriptor tables, event records and the
request are separately allocated and checked.

Before the call, allocations are checked for overlap. After the call, the Host
rechecks Guest Memory limits and requires the input and output descriptors to
remain byte-for-byte equivalent in all declared fields. The SDK decoder also
checks descriptor ordinals, formats, lengths, pointer alignment, full Guest
spans and overlap among request, event, descriptor and audio spans. A Guest
that mutates the input data only changes its private copy. An invalid result
poisons the instance; the Host does not call Guest cleanup on it.

The supported Host shape is one input port and one output port, each Mono,
Q4.28 planar i32. Stereo, extra ports, sidechain and in-place processing are
rejected by the runtime. Manifest schema validation remains able to read
other existing v2 port declarations for compatibility.

## Synthetic Stateful Effect

The Host tests include a real no-import WebAssembly module and the standalone
Rust Guest at [`plugins/cy7c5a-audio-probe`](../plugins/cy7c5a-audio-probe).
The standalone Guest targets `wasm32-unknown-unknown`, has a finite 64 KiB
Host-call allocator arena and uses SDK `FeedbackDelay`. Its build is
reproducible: building from a fresh target directory produced the same Module
SHA-256 recorded below. It implements a one-sample feedback delay:

```text
output = saturating_add(input, trunc_toward_zero(previous_output / 2))
previous_output = output
```

The same rule is implemented independently by `functone_plugin_sdk::v2::FeedbackDelay`
for the native reference. Reset sets the previous output to zero. The test
Guest supports both `effect` and `resonator` Manifests, and a Reset Event clears
state at its sample offset while preserving the Host frame clock.

Both fixtures verify an impulse, a tail during silent input, reset, a Reset
Event, unchanged host input, and exact output against the native reference.
The 4096-frame fixture has an impulse at frame zero and silence afterward.
Its raw mono Q4.28 little-endian PCM SHA-256 is
`088f5aef63228a3f8749ad46b40c16182f6ce1a44c9bc08603072db847cf9680`.
The same input and seed render identically at block sizes 1, 64, 512, 2048
and 4096. The standalone Guest also matches the native reference over split
64 + 960-frame calls and under a Resonator Manifest. Project Audio Graph
rendering is not implied by these Host API tests.

## State and Resource Lifecycle

Each instance gets its own bounded Wasmtime Store, Guest Memory and DSP state.
Both audio kinds use the existing Engine, compiled Module cache, 16-instance
limit, 64 MiB per-instance reservation ceiling, 256 MiB aggregate reservation,
32 MiB Module ceiling, 64 KiB Manifest ceiling and shared Fuel/resource ledger.
Process is capped at 4096 frames and one call at 1B Fuel. The WAT partition
fixture reserves 4 MiB because its test allocator is deliberately
non-reclaiming. The standalone Rust Guest reserves 2 MiB and has a linear
memory minimum of 18 pages (1,179,648 bytes). Both are below the existing
64 MiB ceiling. The Host policy itself was not raised.

The test observes nonzero Process Fuel and reuses the same Effect Module for
several independent instances. Detailed timing and peak-memory profiling have
not been collected yet. The existing Host checks remain responsible for
Fuel exhaustion, Guest traps, invalid status/output and project resource
isolation.

## Verification

Completed in this change:

- `cargo check -p functone-plugin-host --features wasmtime`
- Production Host synthetic Effect and Resonator test, including exact native
  reference comparison, Reset Event, Reset Export and all five block sizes
- Existing SDK ABI v2 buffer validation and new fixed-point delay semantics
- Standalone SDK Guest wasm32 release build, import/export validation, Manifest
  hash validation, and Effect / Resonator execution through Wasmtime

The standalone Bundle measured 13,992 Module bytes and 830 Manifest bytes.
The checked-in Module SHA-256 is
`9a27894ef6f7a83c43bfc54d92b3b724ea463a2fd5b6f98eda721bc4adc0fc1b`.
Across its test renders, Host diagnostics recorded 572 Create Fuel, 301,324
cumulative Process Fuel, 228 Destroy Fuel, one Module-cache hit and two Module
compiles (the cache key includes the different Manifest hashes). The observed
two-compilation sum was about 627 ms. Wall-clock render time was not recorded. At
4096 frames, Guest input and output buffers each occupy 16 KiB; caller input
and returned output each occupy a separate 16 KiB Host buffer.

The full release matrix is tracked in the final verification record below.
No Project v2 Audio Graph or external Cymbalium audio input was implemented.

## Regression Matrix

- `cargo test --workspace` — passed. Explicit Plugin Host tests also passed
  with Wasmtime enabled (22 tests) and disabled (build succeeds, 0 gated Host
  runtime tests). ABI v1 Host behavior remains covered by the workspace suite.
- `cargo fmt --all -- --check`, `git diff --check`, strict workspace Clippy,
  strict Wasmtime Host Clippy and strict Guest wasm32 Clippy — passed.
- Plugin-disabled and Plugin-enabled CLI checks, and Native workspace Release
  build — passed.
- `wasm32-unknown-unknown`: portable API/SDK checks and the synthetic Guest
  release build passed. `wasm32-wasip1`: API/SDK check and release build passed.
- `nix flake check` passed on x86_64-linux; the flake omits aarch64-linux,
  aarch64-darwin and x86_64-darwin. Standard and tiny package builds passed.
- `scripts/test-cy7c2b-smoke.sh` passed: Full/repeat/Node/Stem/Exact Range,
  512/4096 partition equivalence, installed Bundle, isolated Instrument state,
  hash rejection, Fuel exhaustion and protected output.
- `scripts/test-cy7c4a.py` passed. The Probe raw Q4.28 hash remained
  `d478aace92a68966350462bb318bbe019b18a98e4b8233d52ab4cfc24aba6a7f`.
- Cymbalium CY7c.3 Plate/Ride and CY7c.4b Hi-Hat integration smoke tests
  passed from an isolated archive at CY7c.4b commit `cbca5bf`. Plate and Ride
  WAV hashes remained
  `81425a65c5e322d4f8132635851899c9404d3334418fe490f63d95f35d501ad1` and
  `8ec4d2cd1b29bc4faaced623713329abd3e82a90ee059c750885041a975f2469`.
  Hi-Hat, partition and Chick hashes remained
  `2c2cf3c05ddae4c7cdeba5af16cc4ce792e8ae6ce696fbc48331ded5158fe29f`,
  `2403d1618d9951aac65b7b91841663441b71b681a16b2c64cc1ebdce7ee1a4c7` and
  `dcaf3ef53523d11311a132ee42b4bcbc176b9c1c9be4a9e68366b6d6dd095e03`.
- AI5 canonical workloads W02–W08 passed with a Native Release CLI; the run
  wrote its transient result to `/tmp/cy7c5a-ai5f-canonical-hashes.json`.

The Cymbalium smoke tests ran from a `git archive` copy in `/tmp`; the
Cymbalium worktree and Functone plugin stores were not changed. Project v2
graph-level Effect/Resonator routing, Stereo, and CY7c.5c remain unverified
because they are intentionally outside CY7c.5a.

## CY7c.5b Handoff

CY7c.5b can connect Project Audio Graph input nodes to
`instantiate_audio_v2` / `process_with_input`. It must retain the current
Q4.28 planar copy, equal frame counts, absolute frame clock, separate input
and output spans, capability checks, shared project budgets and poison-on-
uncertain-state behavior. CY7c.5b should add graph-level Full/Range/Node/Stem
comparisons without changing this ABI v2 wire layout.
