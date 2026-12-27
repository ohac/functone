# CY7c.4a — Project v2 Pedal delivery

Baseline `f1b7ce8f5259845efbf1686ce32763989dfd99e6`, x86_64 Linux, Rust 1.85.1.
[Project v2](PROJECT_FORMAT_V2.md#pedal-events-cy7c4a) defines the JSON,
sample order, ramp interruption, end-of-render and Reset rules.

## Implementation

The CLI decodes and validates position and duration, checks the absolute
endpoint with u64 addition and emits one existing ABI v2 Pedal record.
Full, Exact Range, Node and Stem use the same event conversion. The ordinary
Manifest capability checks require every receiving Instrument to declare
`pedal`. The event carries no Note ID. The Host keeps the existing Store,
clock, block splitting, event budgets and Fuel policy. Project v1, ABI layouts,
Plugin Manager, production DSP and persistent cache are unchanged.

## Reproduction and observations

```sh
nix develop -c python3 scripts/test-cy7c4a.py
nix develop -c bash scripts/test-cy7c2b-smoke.sh
```

The first command builds the opt-in `pedal-probe` feature of the synthetic
Guest, creates five temporary Manifest v2 Bundles with identical WASM and
different block caps, fills the Project hash and uses an isolated Store.
It explicitly runs the fixture-dependent Rust test `pedal_production_q4_28`.
The default Guest build continues to use the CY7c.1 resonator.

The [fixture](../examples/cy7c4a/pedal.json) has 8,193 frames at 48 kHz,
seed 77 and nine events. Its probe outputs (position + latch)/4. Strike
latches the current position times intensity. The ramp starting at frame 64
is redirected at 2048 and reaches zero at 3072. At 4096 the input array is
deliberately reversed. The sorted steps surround a Strike, so the latch is
0.5, the final position is 0.75 and the sample is 0.3125. Reset at 6144
clears both the active ramp and latch. The last ramp starts at 6200 and
continues beyond the render. The probe is a measurement signal.

All five partitions matched an independent piecewise formula sample for
sample in production Full and Stem Q4.28 buffers. Exact Range [777,7001)
matched the corresponding raw slice. CLI Full WAVs matched across partitions
and matched Node and Stem files. The cropped WAV also matched the full slice.

- Q4.28 mono i32 LE SHA-256 `d478aace92a68966350462bb318bbe019b18a98e4b8233d52ab4cfc24aba6a7f`
- PCM24 WAV SHA-256 `673a1db9d5382ed715a8d34f97edbb344c5daade03989a667c58bb17dd07c79c`

| Block frames | Process calls | Total Fuel |
|---:|---:|---:|
| 1 | 8193 | 69,020,976 |
| 64 | 129 | 2,548,969 |
| 512 | 17 | 1,637,861 |
| 2048 | 5 | 1,538,933 |
| 4096 | 3 | 2,461,649 |

One Store reserved 16 MiB with 1024 events per block permitted. The default
10M per-call, 1T per-Instrument and 10T per-Project budgets sufficed.
Fuel counts instructions and varies with block size. Validation reported
`guest_dsp_executed:false`. Invalid numbers, overflow, out-of-project frames,
duplicate keys, an undeclared capability and a reduced event budget were
rejected. Failed renders neither created a missing WAV nor replaced a sentinel.

## Compatibility and handoff

The CY7c.2b project preserves the full WAV digest
`04af49af7d86ee33d2a9ef02a1771e2291c15155166af13782b1e700bccb55f3`.
The external CY7c.3 Plate and Ride projects rendered byte-identically to
their saved WAVs with 100M Fuel per call (SHA-256 prefixes `81425a65` and
`8ec4d2cd`). Those Bundles do not declare Pedal.

For CY7c.4b, the Hi-Hat Guest will need to define its initial position and
endpoint mapping, retain interpolation state between calls, apply ordered
events before each sample and restore initial state on Reset. Advertise
`pedal` only after that Guest implements the contract and passes equivalent
partition, range and resource checks. Physical Hi-Hat DSP and CY7c.5 audio
input are outside this milestone.
