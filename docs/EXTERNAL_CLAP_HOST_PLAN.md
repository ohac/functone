# External CLAP Host Plan

## Status and recommendation

No CLAP Host is implemented by this plan. CL1/CL2 are provisional names under
the existing EX1 umbrella; this plan recommends exploring a separate
`functone-external` process before any in-process native Plugin integration.
The initial trust boundary should be one worker process per Plugin job/instance
with a narrow, versioned IPC protocol. The parent Functone process remains
responsible for Project authorization, deterministic frame/event requests,
resource policy, and publishing output only after a successful worker result.

CLAP is native code loaded into the worker and is not sandboxed merely because
it runs in a child process. Unlike Wasmtime Fuel, CLAP has no portable
instruction-fuel contract. Any CPU/wall-time, memory, file, network, process,
and descriptor limits are OS-specific policy and need explicit support
matrices. Treat all such execution as Impure; do not put it in Persistent
Sequence Cache or claim bit-exact cross-host behavior.

## Rust host library versus direct ABI

The current Rust option, Clack, provides safe-oriented low-level Rust wrappers
for CLAP plugin and host APIs, including host-side crates. It still exposes
CLAP lifecycle and extension concepts rather than offering a high-level,
fully managed offline renderer. It is under active development and its API,
extension coverage, documentation, and platform behavior must be pinned and
validated before adoption. See [Clack](https://github.com/prokopyl/clack) and
its [`clack-host` API](https://docs.rs/clack-host/latest/clack_host/).

Calling the C ABI directly can reduce wrapper/API uncertainty and give exact
control over dynamic library loading and extension support, but requires
careful unsafe FFI, pointer lifetime, alignment, string, threading, callback,
and version handling. It creates a larger maintenance and audit burden. If
chosen, confine it to the isolated worker adapter; never spread raw CLAP
pointers into portable Functone crates.

CLAP itself defines extension areas relevant to this work, including audio
and note ports, parameters, state, render, latency, and tail. Their existence
does not establish identical semantics to Functone's frame/event/Q4.28
contracts. See the [CLAP project specification overview](https://github.com/free-audio/clap).

## Candidate stages

### CL1 — Discovery and offline Instrument worker

- Discover only in explicit user-configured search roots. Loading a native
  entry point executes third-party code; discovery belongs inside the worker.
- Report stable ID, name/vendor/version, descriptor, audio/note ports,
  parameter metadata, and extension support without asserting deterministic
  rendering.
- Start with one offline Instrument instance, explicit sample rate, bounded
  Note events, bounded frame blocks, Mono output first, and atomic WAV result.
- Worker crash, timeout, malformed IPC, or Plugin failure must not corrupt the
  parent or replace an existing output.
- Record Plugin binary hash, Host/adapter version, configuration, and output
  hash; do not use machine absolute paths as identity.

### CL2 — Effects, state and broader processing

- Add Effect Audio Input/Output and explicit channel negotiation.
- Evaluate save/restore of opaque Plugin state as bounded bytes with a hash;
  do not assume a state blob is portable between Plugin versions.
- Add latency/tail queries and a finite render policy before any project-wide
  scheduling integration.
- Add Stereo and fan-in only with explicit graph contracts and resource
  accounting. Keep CLAP-specific semantics in the worker adapter.

## Risks and non-goals

- Process isolation limits crash propagation but does not by itself prevent
  filesystem/network access or guarantee termination. Sandboxing differs by
  OS and should be opt-in until support and threat model are defined.
- Plugin behavior may depend on CPU features, host callbacks, threading,
  current time, random state, or external files. Report these as Impure.
- State, tail, latency, and parameter behavior are Plugin-specific; reject or
  surface unsupported extensions rather than fabricate defaults.
- WASM Fuel, Wasmtime memory accounting, and ABI v2 failure semantics do not
  automatically apply to CLAP.
- CL1 can be designed independently of PD1/PD2. Audio-file binding and broad
  Project graph integration should wait until the worker boundary and resource
  model are proven.
