# MP14a — Existing Cymbal Baseline and Plugin Design Inputs

## Scope and starting state

MP14a is a measurement and design-input milestone. It changes no Production
DSP, preset, Project Format, or Plugin ABI. The work started on `main` at
`33cb93df5cef06a8d23f400912c3bb677e35e763`, matching the requested MP13c
baseline; `main` tracked `origin/main`. The initial tracked worktree was clean.
Existing untracked ZIP submissions, benchmark build output, and Plugin build
output were left in place.

MP13 remains Complete. MP14a is Complete; MP14b, MP14c, MP14d, and MP14 overall
remain incomplete. AI5d, M5.1, and H.3 keep their previous status.

## Existing generation paths

The public dispatcher `gm_percussion_note(note_number, velocity, frames,
sample_rate)` selects independent mono one-shot generators. The call has no
caller-supplied Seed. Seeds are fixed by each preset implementation, so a
repeated note is deterministic but repeated hits of one note are not varied
by a Project-level seed. Output extent is the requested `frames`; the source
does not append its own tail or interact with another strike.

The runnable [`mp4b_stereo_drum_kit.json`](../examples/early_cli/mp4b_stereo_drum_kit.json)
uses the Early CLI `gm_percussion` Voice primitive, which lowers through this
same dispatcher. Its `note_number` selects the sound, `velocity` may bind the
Note amplitude, and `frames` follows the planned Voice extent; the Sequence
Renderer can append a configured Voice Envelope Release extent before source
generation. The MP10e small-ensemble example also includes a percussion
renderer and downstream shared room. Neither path adds cymbal choke or an
automatic cymbal tail contract.

| GM note | Sound | Current construction | Relevant implementation facts |
|---:|---|---|---|
| 42 | Closed Hi-Hat | Seeded white noise, high-pass and shimmer EQ, exponential envelope, four damped inharmonic sine layers | Fixed noise Seed 2042; noise decay 78 s⁻¹; modes 2496, 3672, 5002, 6624 Hz with faster damping. |
| 46 | Open Hi-Hat | Seeded high-passed noise and EQ, five inharmonic partials, one band-limited noise ping | Fixed seeds 2046/3046; modal decay rates 3.4–5.2 s⁻¹; noise-band decay 55 s⁻¹. |
| 51 | Ride Cymbal 1 (bow) | `ModalPlate` (64 clustered modes), high-passed stick burst, impulse contact, ping band, light wash and nonlinear blend | Base 420 Hz; deterministic frequency/amplitude scatter; 3.6 kHz bow-tip ping; plate bloom 0.16. |
| 53 | Ride Bell | Shared ride plate foundation with six pitched cup partials and a reduced wash | Cup ratios 3.22, 4.35, 5.65, 7.15, 8.95, 11.55 times 420 Hz; partials distinguish the bell articulation in the model. |
| 49 | Crash Cymbal 1 | `ModalPlate` (96 clustered modes), stick impulse/noise, slow wash and 4x oversampled nonlinear stage | Base 320 Hz; bloom 0.80 with 0.30 s characteristic time; long frequency-dependent plate damping. |

`ModalPlate` generates a fixed number (maximum 128) of damped resonant modes.
Seeded jitter changes their frequencies and amplitudes deterministically;
frequency-dependent damping, band shaping, and optional bloom create a
time-varying spectrum. The cymbal recipes layer this with transient and noise
components. `NoiseBand` starts from seeded white noise, applies a static
band-pass Biquad and exponential damping. `exp_attack_decay_envelope` and
`control_gain` shape selected noisy components. These approaches provide
repeatable, inexpensive synthesis with explicit finite output lengths.

They are compact algorithmic approximations. The current modal frequencies
are preset-authored clusters rather than a per-hit physical plate solution;
some ride/cup partials are comparatively pitched, and the noise filters are
static after the strike. The code's comments refer to SoundFont/acoustic
profiles, but this milestone did not independently validate those references
against source recordings or measurements. No external listening or
instrument-quality conclusion is made here.

### Interactions and limits

- Ride bow and Ride Bell are separate GM notes and use different `ModalCymbalSpec`
  settings. Bell adds a stronger cluster of explicit cup partials and less
  wash; the shared plate foundation does not model a separately struck real
  cymbal geometry.
- Closed, pedal, and open Hi-Hat are independent note renderers. There is no
  shared pedal state or choke event: a later closed/pedal hit does not truncate
  an already-rendered open-hat buffer. Overlapping Sequence notes are simply
  rendered and mixed according to the existing voice path.
- There is no cross-hit phase/Seed variation. Repeated strikes of a GM note
  reuse the same fixed excitation pattern at the same Sample Rate and extent.
- Velocity is a common scalar in the percussion API. Particular nonlinear
  layers can alter spectrum with level, but the harness found nominally
  full-scale-or-higher Q4.28 values in strong Ride Bell cases. These are not
  Q4.28 integer-endpoint saturations.
- A source render is finite. Neither the GM percussion operation nor a Source
  Plugin automatically extends the Project output to a natural instrument
  tail.

## Measurement method

The standalone harness is in [`benchmarks/mp14a`](../benchmarks/mp14a/README.md).
It calls the existing public DSP dispatcher, not a CLI wrapper. The fixed grid
contains notes 42, 46, 51, 53, and 49 at 44.1/48/96 kHz and velocities
0.20/0.55/0.90, with 1.25 seconds per case. Five additional 48 kHz,
velocity-0.55 cases use 4 seconds. Each of 50 cases is rendered twice and
compared at the Sample level. PCM digests are SHA-256 over planar i32
Little-Endian Q4.28 samples; they are not WAV file hashes.

The summary measures peak, RMS, DC, crest factor, Q4.28 endpoint count,
samples with magnitude at least 1.0, attack-window peak and its first 90%
crossing, and the first 20 ms RMS window at or below -20 dB relative to the
first 20 ms. The last statistic is a finite-window threshold crossing, not a
fitted or guaranteed acoustic T20. Separate CSVs retain 20 ms RMS decay
windows and Hann-windowed 4096-frame spectral centroid/normalized energy at
available strike/tail offsets. Spectral windows are 85.3 ms at 48 kHz, so
their reported values average evolving content over that window.

Conditions were rendered on NixOS x86_64 with Rust 1.85.1. Across 50 cases
(100 Source calls including repeat checks), two release harness runs took
6.707 s and 6.198 s wall time; Bash reported user CPU 6.514 s and 6.058 s,
system CPU 0.245 s and 0.112 s. Harness Linux `VmHWM` was 21,424 KiB and
22,012 KiB. These figures include analysis and are host/build dependent.
The first-render median across cases was 51.25 ms (min 11.59 ms, max 209.03
ms); individual timing rows are informational. The repeat verification
matched every case's PCM hash across both harness runs.

The committed machine-readable files are under `benchmarks/mp14a/results/`.
Their SHA-256 digests are:

| File | SHA-256 |
|---|---|
| `measurements.csv` | `b61060c520a17b820913b55ed46b2b011597accd396429caad83d05b30b3f229` |
| `decay_windows.csv` | `54444129c1e0d7841b2e0efc785f12181292611814f4facf6bfc737ad7972123` |
| `render_hashes.csv` | `33e5f1547ac0500288db1ede56be7fab5bccde25fcfb2b60b4db5a369937da11` |
| `spectral_windows.csv` | `5c540c1257e3a2f3522b71e3c2b1199d4cfe6a8c7ac7afa2a57cf53a85ba161f` |

`render_times.csv` records the first-render wall time per case. It is
intentionally not part of the deterministic two-run comparison; its captured
SHA-256 is `6f46c408897b306f1a2a048e63e94bab9aeb6daf4a5030a6aebd4d4ffebc09a8`.

## Selected measured results

At 48 kHz, velocity 0.55, 1.25 seconds, the outputs had these Source-level
values. Attack time is the first 90% crossing of the peak found in the first
100 ms; RMS threshold time uses the first 20 ms RMS as reference.

| Sound | Peak | RMS | Crest | Attack 90% (ms) | First -20 dB RMS crossing (ms) |
|---|---:|---:|---:|---:|---:|
| Closed Hi-Hat | 0.47077 | 0.01645 | 51.20 | 1.25 | 40 |
| Open Hi-Hat | 0.57528 | 0.06974 | 14.75 | 12.33 | 740 |
| Ride Bow | 0.58436 | 0.07793 | 13.37 | 32.38 | 1180 |
| Ride Bell | 0.90159 | 0.11751 | 13.57 | 0.06 | not reached in 1.25 s |
| Crash 1 | 0.51923 | 0.10198 | 8.90 | 76.38 | not reached in 1.25 s |

On the longer 4-second clips, the first -20 dB RMS crossing was 40 ms for
Closed Hi-Hat, 740 ms for Open Hi-Hat, 1180 ms for Ride Bow, 1500 ms for Ride
Bell, and 2660 ms for Crash 1. These values depend on this exact finite
window, filter startup, quantization, and selected velocity.

For the 48 kHz, medium-velocity 4-second clips, spectral centroid changed
between the first 4096-frame window and the 2.5-second window: Ride Bow
4.010 to 4.386 kHz, Ride Bell 2.698 to 2.409 kHz, and Crash 3.968 to 4.569
kHz. Open Hi-Hat measured 13.500 kHz at onset and 13.902 kHz at 2.5 seconds;
its remaining high-band noise has low absolute energy by then. This
illustrates why a centroid without window RMS is not a tail-energy or quality
measure. In the 1.25-second grid the maximum peak was 1.4863 (Ride Bell,
96 kHz, velocity 0.90). No rendered case reached the signed i32 Q4.28
endpoints; 24 samples across the three strong Ride Bell grid cases had
magnitude >= 1.0 and may be limited by a PCM encoder. No other grid case
reached nominal full scale.

## MP14b design input: Ride Source Plugin

Build a mono ABI v1 Source, with static Parameters and one Note-scoped
Create/Process/Destroy lifecycle. Keep plugin code and any optional helper
crate outside portable Functone Production dependencies. Candidate controls
are `brightness`, `decay_seconds`, `strike_position`, `bell_mix`, and an
integer `mode_count`; clamp them to finite ranges in the Manifest and Guest.
Note `velocity` should control both amplitude and, if implemented, a modest
exciter-brightness transform; avoid silently multiplying Project Note
Amplitude twice. Use Node Seed to perturb bounded modal ratios/amplitudes and
noise streams deterministically. One Seed and configuration should produce
stable repeated output and be independent of block partitioning.

Recommended first model: 24–48 lightly damped, non-integer-ratio modal
oscillators with precomputed recurrence steps, plus two or three separately
seeded noise bands whose bandwidth and decay differ. A short transient/noise
exciter gives the strike; slower modes sustain bow shimmer. An optional
small set of inharmonic cup modes provides a future bell articulation, while
Ride itself should remain the MP14b priority. Precompute mode coefficients in
Create and keep only recurrence, envelope, and PRNG state between 4096-frame
blocks; do not evaluate trigonometric functions per sample. A smooth or
piecewise envelope may change over time, but block boundaries must not
restart it. Keep expected instructions well below the current default
10,000,000 Fuel per ABI call and test maximum supported mode/band counts under
that budget.

### Tail boundary that MP14b must respect

The current Host does not expose a plugin-declared tail or extend a Sequence
Renderer's extent. It requests exactly the planned Source frame count. With
no Voice Envelope, that count is the Note Gate extent. With a Voice Envelope,
the current renderer can request Gate plus its configured Release frames;
the Plugin receives `gate_frames` but cannot ask for more. The downstream
Voice Envelope also applies over that Release interval. The 4096-frame limit
is a per-Process block limit, not a maximum total Source length.

Therefore a multi-second cymbal tail after a short MIDI-style hit cannot be
returned as a post-Gate tail by the current plugin Source path unless the
Project gives the Voice a sufficiently long already-planned Release extent;
that tail is then subject to the Voice Envelope. A Source Plugin cannot
extend the root render, signal a variable tail, choke a different active
Note, or receive later strike events. MP14b should either explicitly accept
the bounded Gate/Release contract and author an adequate Release, or MP14b
must be blocked on a separately approved Host/Project tail design. Do not
claim a naturally decaying cymbal tail is preserved by a short Note Gate.

There is a second integration boundary to settle for MP14b: MP13b's current
`plugin_source` binds `frequency_hz` to a melodic Note Field and explicitly
rejects GM Percussion Notes. A Ride Plugin can be demonstrated as a melodic
Voice Source whose Guest ignores pitch, but mapping GM note 51 and the other
drum articulations to Plugins requires a separately specified Project/Host
contract. MP14a does not change that contract; MP14d's GM compatibility review
must not assume it already exists.

64 MiB linear memory, one active instance, 4096 frames per Process call, and
fresh per-call Fuel constrain this model but do not imply a fixed duration.
The 4-byte-per-sample PCM extent is still bounded by the Project's Resource
Preflight; Plugin DSP state should remain O(mode_count + band_count), not
O(total render frames). No Import, WASI, files, network, clock, OS randomness,
SFZ, IR, or sample Asset is needed. Any future Host-mediated assets or
separate CLAP/VST3 adapter require their own design and are not part of this
baseline.

## Verification

- The benchmark's two release runs passed `verify_results.py`: 50 cases in
  each, every direct preset render matched its repeat, and all deterministic
  CSVs were byte-identical between runs.
- Harness `cargo check`, `cargo fmt`, and strict Clippy passed under the
  Nix-pinned Rust toolchain.
- `nix develop -c cargo test --workspace` passed, including 430 DSP unit tests,
  65 Project Render tests, and the existing cymbal-specific deterministic,
  attack, decay, and spectral tests.
- `nix develop -c cargo fmt --all --check` and
  `nix develop -c cargo clippy --workspace --all-targets -- -D warnings`
  passed. The standalone MP14a harness also passed formatting and strict
  Clippy checks.
- `nix flake check` passed its `x86_64-linux` check, and
  `nix build .#functone --no-link` passed. The flake check omitted
  `aarch64-darwin`, `aarch64-linux`, and `x86_64-darwin` as incompatible with
  this host; those systems were not verified.
- The AI5f canonical regression harness passed all nine WAV artifacts with
  matching SHA-256 and byte sizes. W08's generated manifest JSON digest/size
  remains informational and differs from the historical manifest artifact;
  all five manifest-declared WAV digests and sizes matched.
- No Production DSP, ABI, Project, CLI, or build configuration changed. A
  separate WASM/WASI build matrix was not rerun because this milestone adds
  only a Native standalone measurement harness and documentation. MP13c's
  recorded Native/WASM/WASI matrix remains the latest Production build
  verification.
