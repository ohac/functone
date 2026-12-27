# CY7c.2a — Production Host ABI v2 Runtime Integration

## Scope and result

CY7c.2a adds a separately selected Manifest v2 parser and a Production
Wasmtime API for persistent ABI v2 Instrument Instances. Project Format v2,
CLI Project Render, Node Output, Stem, and Exact Range integration remain
CY7c.2b work. Manifest v1, ABI v1, its one-active-instance permit, and all v1
Project routes remain on their existing code path.

## Manifest and runtime boundary

See [PLUGIN_MANIFEST_V2.md](PLUGIN_MANIFEST_V2.md). Bundle verification checks
version, strict JSON, IDs, parameter declarations, module-relative path,
regular files, symlinks, limits, and the actual Module SHA-256. The v1 parser
does not accept v2 and vice versa.

`PluginRuntime::instantiate_instrument_v2` executes only `kind=instrument`,
with no input ports and exactly one mono planar Q4.28 output. Effect,
Resonator, external Audio Input, and executable stereo are rejected. Static
parameters and bounded content-addressed Asset bytes are prepared by the Host
and kept in Guest Memory only through Create; the Guest must copy retained
data. No external path or I/O capability is exposed.

Every Instance owns an independent Store, Memory and Guest DSP state. The
render-local `PluginRuntime` reuses one Engine and the existing finite Module
cache. Two separately created CY7c.1 Instances used the same compiled Module;
the cache reported one compile and subsequent hits. v1's one-active-instance
permit was not changed. ABI v2 has a separate 16-Instance cap.

## Event and memory checks

Before Guest Process, the Host uses the shared ABI v2 SDK decoder to check
record size/version, reserved fields, finite event payloads, block offsets,
strict `(sample_offset, sequence)` ordering, duplicate order, and event
count. It checks Manifest event declarations, Note ID lifecycle, Parameter
ordinal/type/range, unsupported controls/articulations (the Host currently
accepts Choke class 0 only), and its contiguous
frame clock. Invalid host-side input is rejected before Guest entry and does
not poison an otherwise healthy Instance.

Guest allocations are checked for alignment, checked end arithmetic and
linear-memory bounds. Request, parameter, asset, event, output-descriptor and
output spans are checked for overlap where applicable. The returned output
descriptor must retain the exact Host-provided shape and buffer. Invalid
status, trap, Fuel exhaustion, memory growth over the Manifest reservation,
bad descriptor, or bad PCM poisons that Instance. No Guest cleanup is called
after poisoning; dropping the Instance releases its Store and reservation.
Other Instances and the immutable Module cache remain usable.

## Resource accounting

- Module: at most 32 MiB; Manifest: at most 64 KiB.
- Guest Memory: at most 64 MiB per Store; aggregate reservation: 256 MiB.
- Active ABI v2 Instruments: at most 16 per render-local Runtime.
- Process: 1..=4096 frames and no more than the Manifest's declared limit.
- Event count: at most 1024 per block and 1,000,000 per Runtime/project.
- Process calls: at most 1,000,000 per Runtime/project.
- Asset bytes: at most 16 MiB total per Create and at most the Manifest limit;
  at most 64 descriptors.
- Fuel: finite per call, per Instrument, and per project via the existing
  `PluginFuelLedger` policy. The defaults and ceilings are unchanged from the
  Host Resource Policy. Reset does not reset cumulative Fuel or project
  counters. Fuel is an instruction budget, not a wall-clock timeout.

Aggregate Memory is accounted by explicit reservation: each Store reserves
its Manifest-declared `guest_memory_bytes`, and Wasmtime StoreLimits enforces
that same amount. This is conservative capacity accounting rather than a
measurement of committed physical pages. At most four Instances can reserve
64 MiB each; a manifest reserving 16 MiB can use the full 16 Instance cap.

Fuel diagnostics preserve the stage (`create`, `process`, `reset`, `query`,
or `destroy`) and existing Plugin identity, configured/available/consumed
fuel, and Process frame count. Allocation/deallocation calls are accounted
under their own stage. Reset does not replenish budgets.

## Real WASM verification

The CY7c.1 `wasm32-unknown-unknown` Resonator WASM was built and loaded through
the Production Host API (not substituted with Rust DSP). Its bytes were
15,336 with module SHA-256
`3a72b29535b7bdf788c83aabc528c758928f832c46adf806e364ff5444e6ce53`.
The Host harness verified two instances, state isolation, a Note Off that
preserves ring state, Choke, Reset Export, Reset Event clock continuity,
repeated Strike state, and render-local Module reuse. The same 4,096-frame
render was identical for Process partitions 1, 64, 512, 2048, and 4096 frames.
The Production Host's 4,096-frame PCM SHA-256 was
`b8568fc96a4f26eb0cc2a89f2d48a9310704be65728ce83416417fce8c9dfe0e`.
The harness recorded one Module Compile, 12 cache hits, 29,416 Guest calls,
and 49,570,137 total Fuel across its integration sequence. This is a measured
test-run total, not per-Process Fuel and not a wall-clock guarantee.

The direct CY7c.1 Wasmtime harness remains in place for malformed Guest
pointer, Fuel exhaustion and trap isolation probes. Host unit tests separately
cover v2 Fuel exhaustion stage classification, poisoned-instance rejection,
invalid output descriptors, overlapping allocations, invalid pre-call events,
memory overcommit, 16 active Instruments, and v1 regressions.

## CY7c.2b handoff

CY7c.2b must add a versioned Project/Graph representation and explicit v2
Plugin authorization without allowing a Project to execute arbitrary code.
It must define Instrument node lifetime, event conversion and ordering,
Resource preflight, cache exclusion/identity, exact-range reconstruction,
Node/Stem routing, output-file atomicity, and diagnostics. Validation and
preflight must not execute Guest DSP. The v1 Project format and rendering
contracts stay unchanged.

## Limitations

ABI v2 is not connected to Project Format v1 or normal CLI Project rendering.
Effects, Resonators, Audio Input and executable stereo remain unsupported.
Guest asset paths and persistent/shared asset storage do not exist. No
wall-clock execution guarantee is made. Memory accounting reserves declared
per-Store limits and does not measure physical residency. No Cymbalium
adapter is included in this milestone.
