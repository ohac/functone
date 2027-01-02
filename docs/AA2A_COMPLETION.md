# AA2a — Forward Architecture Contract & ABI v2 Sine Instrument

Status: **Complete**

## Forward contract

The adopted AA2 direction is recorded in
[AA2_FORWARD_ARCHITECTURE_CONTRACT.md](AA2_FORWARD_ARCHITECTURE_CONTRACT.md).
ABI v2, Manifest v3, and frame-based Project v3 are the forward standards;
legacy formats remain in this tree until AA3. Existing ABI v2 Binary Layout,
Resource Policy, and PD2 static-data semantics are unchanged. SDKs own
musical-time authoring and lower it to frame-based Engine inputs. `functone-
project` is the intended home for portable Project v3 validation, with public
API work deferred to AA4. `create_identity_sha256` retains its narrow
Manifest/Module/Asset meaning.

## Plugin

Added `plugins/sine-instrument-v2`, a direct ABI v2 Persistent Instrument,
not a wrapper around the ABI v1 Source. Its Manifest is v3, declares
`data_assets: []`, has no static Parameters, and declares exactly
`note_on`, `note_off`, and `reset`. It outputs one Mono planar Q4.28 port and
has finite Guest memory, event, and block limits. Its bounded 1 MiB Guest
exchange arena uses a 128-entry LIFO allocation table; the ABI-v2 DSP state is
a fixed 32-Voice table. Linear memory is capped by the Manifest at 4 MiB.

The Guest reuses ABI v2 request/Event/Buffer types, the SDK Event Batch
Decoder, the shared Q4.28 quantizer, and the SDK Q4.28 byte writer. Unsafe is
denied in the Guest; only the required C export name declarations have the
same narrow lint allowance used by existing Guest examples. The atomic
exchange arena means Host-provided byte spans are copied with checked bounds
without creating Rust slices from raw pointers.

### Voice and numeric contract

- There are exactly 32 voice slots. The first free slot is selected in slot
  order. There is no Voice Stealing; a 33rd active Note returns ABI
  `ResourceLimit`.
- A nonzero 64-bit Note ID identifies a Voice. Active duplicate IDs and
  unmatched Note Off are rejected. Host lifecycle validation may reject those
  events before Guest Process; the Guest also checks its own state.
- Note On stores finite frequency in `(0, sample_rate/2)` and velocity in
  `[0,1]`. Velocity zero is valid and occupies a slot while producing zero
  amplitude. Note Off stops only its matching Voice immediately.
- Each Voice starts with phase `2π × h(seed, note_id) / (2^64−1)`, where `h`
  is the fixed SplitMix64 finalizer after XOR with
  `note_id × 0x9e3779b97f4a7c15`. Thus Seed affects only deterministic initial
  phase; it does not change frequency, velocity, Voice order, or random
  consumption. There is no mutable PRNG.
- Per frame, active voices are visited in increasing slot order. Each adds
  `velocity × sine(phase)` to an f64 accumulator, then advances phase by
  `2π × frequency / sample_rate` modulo `2π`. The phase is folded by quadrant
  into `[0, π/2]`; the fixed Taylor polynomial through degree seven is signed
  by quadrant. This keeps the polynomial's zero crossings continuous at
  `π`, `2π`, and other quadrant boundaries.
- The mixed sum is quantized once to signed Q4.28 using the SDK ties-to-even
  quantizer with i32 saturation. Note On and Reset events at an offset are
  applied in Event sequence order before that frame's sample. Process blocks
  are contiguous by an explicit Guest frame clock; partitioning does not
  reseed or reinitialize Voice phases.
- Reset Event clears all voices while preserving the Process clock. Reset
  Export clears voices and sets the clock to frame zero. Destroy clears state
  and invalidates the handle.

## Project v3 Example and integration

`examples/aa2a/sine-instrument-project-v3.json` contains overlapping equal
pitches with distinct Note IDs, independent Note Offs, zero/intermediate/full
velocity, and ordered Reset + Note On at one frame. Build the Guest and then
use the module hash shown by its generated Manifest in place of
`@MODULE_SHA256@`; the tracked script
`scripts/test-aa2a-sine.sh` performs that substitution in a temporary Project,
builds the Native Host, installs into an isolated store, and runs the
integration matrix. The built Bundle is also available at
`plugins/sine-instrument-v2/bundle`.

The executable integration test in
`crates/functone-plugin-host/tests/aa2a_sine_instrument.rs` uses the
Production Wasmtime Host and the actual Guest module. It verifies two
independent Stores from the same runtime/compiled Module, overlapping voice
state, Reset Export repeatability, Reset Event ordering, continuous clock
after Reset Event, and destroy.

The CLI smoke script checks inspect/install/verify, Validate without Guest
DSP, Full/Repeat, Node, Stem, Exact Range, PCM16/PCM24, diagnostics PCM/Fuel
equality, and the five explicit Project block sizes. It compares WAV bytes
across block sizes and protects an existing output when the Guest rejects a
33rd Voice. A MIDI/Project semantic test confirms that Note Off of the first
of two equal-pitch notes leaves the second Voice's PCM unchanged.

Final pinned-build identities:

| Artifact | SHA-256 |
|---|---|
| Guest Module | `380b34adcfe7c4f54f71053ba5eee3a2e03e286fe345a2944a2548a2fcc255e5` |
| Manifest | `98b34bcb0d687bfff681875dbfea9801dcfd47b241085921d1dfcdf30c7e177b` |
| 48,000-frame PCM24 mono WAV | `83921e186692e554edbc7fb3338fd0672cec38057b586005a48e20caf5f94430` |

The integration Project uses 48,000 Hz and 48,000 output Frames. All five
requested block sizes were effective (none were clamped), and each render
used `ceil(48000 / block)` Process calls. Every output was byte-equal to the
4096-frame reference:

| Effective block | Process calls | PCM24 WAV SHA-256 |
|---:|---:|---|
| 256 | 188 | `83921e186692e554edbc7fb3338fd0672cec38057b586005a48e20caf5f94430` |
| 512 | 94 | same |
| 1024 | 47 | same |
| 2048 | 24 | same |
| 4096 | 12 | same |

The first 4,800 Frames measured 440.0 Hz by positive-going zero crossings
(0.0 Hz error at the resolution of this measurement window). Frames
30,000–35,999, the active zero-velocity Note, were silent after PCM24
encoding. The full-velocity segment exceeded 0.99 absolute normalized PCM
peak. Diagnostics enabled and disabled produced byte-identical WAVs and
equal total Fuel. Full, Repeat, Node, and Stem were byte-identical; Exact
Range `[1000,9000)` matched the corresponding Full slice. Changing only the
Instance Seed changed the WAV.

For the 4096-frame Full render, the Host reported 80,736,581 total Fuel:
Create 1,476, Process 80,726,079, Reset Export 0, Destroy 1,158,
Allocation/Deallocation 7,866, and Other 2. The Manifest reservation reported
by the render summary was 4,194,304 bytes. These are measurements from this
Guest, pinned build, and Host run, not generic Plugin budgets.

The first frequency check caught a polynomial discontinuity at the sine
period boundary. The final Guest folds phase into one quadrant before using
the degree-seven polynomial; the final check measured 440.0 Hz. The module
hash is tied to the pinned Nix Rust toolchain and build settings, not a
cross-toolchain canonical binary claim.

The 33rd simultaneous Voice reached Guest `ResourceLimit` at Process block
start Frame 0. No partial WAV was published and a pre-existing destination
file remained unchanged. Project Validate reported that Guest DSP was not
executed. Manifest reservation is 4 MiB per Instance; the Guest's bounded
exchange arena is 1 MiB. Fuel totals matched with diagnostics enabled and
disabled. This completion does not claim a cross-Host Fuel number or a Host
RSS measurement.

## Verification performed

- `nix develop -c cargo fmt --all --check`
- `nix develop -c cargo fmt --manifest-path plugins/sine-instrument-v2/Cargo.toml --check`
- `nix develop -c cargo test --locked --workspace`
- `nix develop -c cargo test --locked --workspace --features functone-cli/plugin-wasmtime`
- `nix develop -c cargo clippy --locked --workspace --all-targets -- -D warnings`
- `nix develop -c cargo clippy --locked --workspace --all-targets --features functone-cli/plugin-wasmtime -- -D warnings`
- `nix develop -c cargo build --locked --workspace --release`
- `nix develop -c cargo build --locked --workspace --release --features functone-cli/plugin-wasmtime`
- `nix develop -c cargo check --locked --workspace --target wasm32-unknown-unknown`
- `nix develop -c cargo check --locked --workspace --target wasm32-wasip1`
- `nix develop -c sh plugins/sine-instrument-v2/build.sh`
- `nix develop -c bash scripts/test-aa2a-sine.sh`
- `nix flake check` (x86_64-linux; other flake systems were not checked)
- `nix build .#functone .#functone-tiny --no-link`
- `git diff --check`

The Guest is a Core WebAssembly module built for wasm32-unknown-unknown and
was executed by the Native Wasmtime Production Host. The WASI workspace
check is compile-only; this does not claim Browser or WASI Plugin execution.

## Not included

No ABI v1 code or test is removed. No `parameter-sine` migration, release,
tag, Project format change, static-data contract change, Envelope, Voice
Stealing, multi-channel output, or external Plugin repository change is part
of AA2a. AA2b and AA2c remain not started; AA3 and release remain not started.
