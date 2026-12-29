# CY7c.7b — ABI v2 Block-Aware Fuel Policy

## Decision

ABI v1 keeps its existing fixed 10,000,000 Fuel per Guest call. Its CLI
semantics and hard ceilings are unchanged.

ABI v2 uses a bounded block-aware default for the `functone_v2_process`
export:

```text
process_call_limit = min(1,000,000,000,
                         10,000,000 + actual_process_frames * 2,500,000)
```

`actual_process_frames` is the frame count passed to that particular Process
call, including a short final block. The Host does not use the Manifest's
maximum block size as a proxy. A zero-frame calculation has the 10,000,000
base; the scheduler does not issue zero-frame Process calls. Checked u64
arithmetic is used before applying the unchanged hard ceiling.

ABI v2 Create, Reset, Destroy, ABI checks, allocation, and deallocation have
no Process frame count and retain a fixed 10,000,000 per-call default. Event
Reset remains part of Process Fuel. The coefficient is validated as a finite
positive value no greater than the 1,000,000,000 per-call ceiling.

An explicit `--plugin-fuel-per-call N` selects a fixed `N` budget for every
Guest call, including ABI v2 Process. It is not raised to the automatic
budget. Existing `--plugin-fuel-per-note` and `--plugin-fuel-total` values
continue to bound per-Instance and per-Project cumulative use. Each call gets
the minimum of its applicable call ceiling and those remaining cumulative
budgets. Reset, Destroy, and re-create do not refill cumulative budgets.
There is no automatic retry after Fuel Exhaustion or Trap.

## Why this policy

Three approaches were compared:

1. Raising every call to a fixed 1,000,000,000 Fuel would waste the available
   budget on short Process blocks and lifecycle calls.
2. A dynamically estimated workload budget would need Guest-specific history
   or adaptation and could make limits depend on prior calls. That is not
   deterministic policy configuration and was rejected.
3. A fixed empirical Fuel-per-actual-Process-frame coefficient preserves
   deterministic, finite, block-aware limits. This is selected, with the
   existing 10,000,000 base and the existing 1,000,000,000 ceiling.

The measured external Piano Mono Ballad maximum at 256 frames was
569,940,711 Fuel, or 2,226,331 Fuel/frame. The coefficient was rounded up to
2,500,000 Fuel/frame; at 256 frames the resulting default ceiling is
650,000,000. At 512 frames and above it reaches the 1B cap. This evidence is
specific to one development Bundle and workload. It does not establish a
worst-case bound for other Plugins, Instruments, polyphony, or parameter
settings. Fuel remains an instruction budget, not a wall-clock timeout.

CY7c.6a's 10M decision remains the decision made with the evidence available
at that time. This task changes only ABI v2's default Process policy based on
the later Piano measurements. ABI v1 remains at 10M.

## Lifecycle and failure contract

| ABI v2 work | Default call ceiling | Fuel accounting |
|---|---:|---|
| Wasmtime instantiate / ABI check | 10,000,000 | `other_fuel` |
| `functone_alloc` / `functone_dealloc` | 10,000,000 each | `allocation_fuel` |
| Instrument Create | 10,000,000 | `create_fuel` |
| Instrument / Effect / Resonator Process | Formula above | `process_fuel` |
| Reset Export | 10,000,000 | `reset_fuel` |
| Reset Event | Part of Process formula | `process_fuel` |
| Destroy | 10,000,000 | `destroy_fuel` |
| Query / other metered Guest export | 10,000,000 | `other_fuel` |

The per-Instance and per-Project ceilings are unchanged:

| Budget | Default | Hard ceiling |
|---|---:|---:|
| Per call | Lifecycle: 10M; Process: frame formula | 1B |
| Per Instance | 1,000,000,000,000 | 10,000,000,000,000 |
| Per Project operation | 10,000,000,000,000 | 100,000,000,000,000 |

Before each Guest call the Host applies the lesser of the call allowance,
remaining Instance budget, and remaining Project budget. It records the
actual Wasmtime consumed-Fuel delta once after return or Trap. A failed
Process call is not counted as completed Frames in the histogram. Fuel
Exhaustion poisons the Instance and does not trigger a retry. Output remains
atomic: no partial WAV replaces or publishes over an existing output.

## Diagnostics and JSON

Successful ABI v2 Project, Node, Stem, Exact Range, and standalone summaries
retain their existing fields and add the effective policy under
`fuel_policy`:

```json
{
  "per_call": 10000000,
  "per_instrument": 1000000000000,
  "per_project": 10000000000000,
  "mode": "block_aware_default",
  "explicit_per_call_override": false,
  "base_per_call": 10000000,
  "process_fuel_per_frame": 2500000,
  "effective_max_process_call": 1000000000,
  "hard_per_call_ceiling": 1000000000
}
```

`effective_max_process_call` uses the effective block ceiling after Manifest
clamping. Each actual Process call uses its own actual frame count. With an
explicit per-call option, `mode` is `explicit_fixed`, the coefficient is
`null`, and the effective call ceiling is exactly the specified value.

Fuel Exhaustion retains `plugin_fuel_exhausted` and the existing structured
diagnostic. ABI v2 diagnostics add `effective_fuel_per_call`, `policy_mode`,
`explicit_per_call_override`, and `process_fuel_per_frame`. They distinguish
per-call from per-Instance and per-Project exhaustion. If the 1B per-call hard
ceiling caused the failure, diagnostics say that a larger per-call value is
not accepted. A smaller block may reduce work and, below the cap, the
block-aware allowance, but is not a success guarantee. Diagnostics issue no
additional Guest calls.

## Host and Guest costs

The new policy changes only the amount of Fuel Wasmtime may consume in one
call. It does not reduce Guest instructions, improve the Guest algorithm, or
promise lower wall-clock time. Module compilation, Instance initialization,
allocation cost, Process work, and total Fuel remain separately observable in
the existing diagnostics. A Plugin that uses more than 1B Fuel in one Process
call still fails; users can try a smaller configured block or reduce Guest
work, but the Host does not relax the hard ceiling.
