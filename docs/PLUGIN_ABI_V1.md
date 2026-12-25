# Functone WASM Plugin ABI v1

MP13a defines an opt-in Native host for Core WebAssembly modules compiled for
`wasm32-unknown-unknown`. This ABI is a block-based offline interface. It is
not a real-time callback, Project node, MIDI event stream, WASI interface, or
native shared-library ABI.

## Versions and scalar rules

The Host ABI version is `1`, returned by `functone_abi_version()`. Every
request starts with three little-endian `u32` fields: ABI version, request
version (`1`), and exact request byte length. Plugin package version,
Manifest version, ABI version, and request version are separate values.
Pointers and lengths are unsigned 32-bit byte offsets into the exported
linear memory. `u64`, `i32`, and `f64` are little-endian; `f64` is its IEEE
754 bit pattern. Audio is planar signed Q4.28 `i32`. The Host passes one
channel for the v1 Source smoke path. Effects can declare one input and one
output in the Manifest, but the MP13a CLI does not run Effects.

All structures are packed byte records; no C alignment or implicit padding is
used.

### Voice context (48 bytes)

| Offset | Width | Field |
|---:|---:|---|
| 0 | 4 | Sample Rate, `u32` |
| 4 | 4 | Channel Count, `u32` |
| 8 | 8 | Voice Start Frame, `u64` |
| 16 | 8 | Seed, `u64` |
| 24 | 8 | Frequency Hz, `f64` bits |
| 32 | 8 | Velocity, `f64` bits in `[0,1]` |
| 40 | 8 | Gate Frames, `u64` |

### Requests

`functone_create(ptr:u32, len:u32) -> handle:u32` receives a 68-byte record:
header (12), Voice Context (48), Parameter Table pointer (4), Parameter Count
(4). A zero handle is failure. A Parameter Table entry is 24 bytes: ID
pointer/length, type tag, value pointer/length, and a reserved `u32` which
must be zero. Parameter type tags are defined by each Manifest schema; v1
uses `1=f64` (8-byte LE IEEE bits), `2=i64` (8-byte LE), `3=bool` (one byte,
only 0 or 1), and `4=string` (UTF-8 bytes). The table and all referenced IDs
and values remain allocated by the Host for the duration of the Create or
Process call. The Host frees the table after the Guest export returns. Numeric
values are naturally aligned to 8 bytes; IDs and strings are byte-aligned.
IDs are unique in a table. A zero count requires a zero table pointer. Every
span is checked against Guest linear memory and all table arithmetic is
overflow-checked. Strings are UTF-8 and limited to 4096 bytes; a table has at
most 64 entries. `f64` values must be finite and bool bytes must be 0 or 1.

Manifest v1 Parameter entries can optionally declare `minimum`, `maximum`,
`max_length`, and `default`. Numeric bounds are inclusive. Defaults are
validated against the declared type and bounds. A required value without a
default must be supplied by the Project; a non-required parameter without a
value or default is omitted from the table. Existing Manifests using only
`id`, `value_type`, and `required` remain valid. The Host checks Project
literal values against the Manifest before audio execution.

The Host resolves one static Parameter set per Voice Graph node. It sends the
same resolved set during Create and every Process call. Parameter automation
is not part of ABI v1. A Guest must not use block boundaries as automation
events; results must be equivalent for any contiguous partition of the same
voice-relative frame range. No Parameter table is retained after an export
returns.

`functone_process(ptr:u32, len:u32) -> status:u32` receives 100 bytes:
header (12), handle (4), Voice Context (48), block start relative to voice
(8), block frame count (4), input pointer/byte length (8), output pointer/
byte length (8), Parameter Table pointer/count (8). Source input length is
zero. Output bytes must equal `frame_count * channel_count * 4`; each channel
is a contiguous planar region. Blocks are sequential; v1 does not promise
random access or state rewind.

`functone_destroy(ptr:u32, len:u32) -> status:u32` receives 16 bytes:
header and handle. `functone_alloc(size:u32, align:u32) -> ptr:u32` returns
zero on failure. `functone_dealloc(ptr:u32, size:u32, align:u32) -> status`
must accept only guest-owned allocation descriptors. Host calls each export
with a fresh Fuel budget. Status values are 0 success, 1 invalid request, 2
unsupported, 3 invalid handle, 4 invalid buffer, 5 resource limit, 6 plugin
error. Unknown status values are host errors.

## Manifest v1

Bundles are explicit directories containing `plugin.json` and the declared
module. The Host does not scan directories or execute plugins automatically.
The JSON object rejects unknown fields and duplicate struct keys.

```json
{
  "manifest_version": 1,
  "plugin_id": "org.example.sine",
  "plugin_version": "1.0.0",
  "abi_version": 1,
  "module": "plugin.wasm",
  "sha256": "<64 hexadecimal digits of plugin.wasm>",
  "kind": "source",
  "reproducibility": "pure",
  "audio": { "inputs": [], "outputs": [{ "id": "audio", "channels": [1] }] },
  "parameters": [],
  "capabilities": ["source"]
}
```

IDs are 1–64 lowercase ASCII letters, digits, dot, underscore, or hyphen;
versions are three numeric dot-separated components. `module` must be a
bundle-relative path made only of normal path components. Absolute paths,
parent traversal, symlink files, and canonical paths outside the bundle are
rejected. Manifest size is at most 64 KiB; module size at most 32 MiB. SHA-256
is checked over the exact module bytes used to compile the Wasmtime Module.
Source manifests have no audio inputs and exactly one output; effect
manifests have one input and one output. Port channel choices are 1 or 2.
Parameter types currently name `f64`, `i64`, `bool`, or `string`.

The Manifest's reproducibility and capabilities are declarations, not Host
trust decisions. Plugin code is untrusted input.

## Native sandbox and failure handling

The optional `plugin-wasmtime` Cargo feature uses Wasmtime 31.0.0 with only
Cranelift, runtime, and standard-library features. It installs no imports,
WASI, filesystem, network, clock, or entropy services. Linear memory is capped
at 64 MiB, one memory and one instance are allowed, and at most one table of
10,000 elements is allowed. Process blocks are limited to 4096 frames. Each
export and Host-requested guest allocation uses
the configured per-call Fuel budget (the smoke CLI default is 10,000,000
Fuel; `--fuel` overrides it). This bounds executed Wasm instructions, not
wall-clock time. Epoch interruption or OS process isolation is future work
for a strict adversarial wall-clock deadline.

An ABI request may still contain up to 4096 frames. The Host may subdivide a
request internally into smaller, sequential ABI Process exports to keep a
Guest's per-export Fuel cost bounded. MP14b currently uses a 2048-frame
internal dispatch size; this does not change the ABI maximum, Guest continuity
requirements, or Fuel budget. A Plugin must therefore be invariant to any
contiguous block partition.

Module compile, start, ABI, allocation, create, process, and destroy errors
become Host errors. A process trap poisons that instance; it is never resumed.
The process remains usable for subsequent independent Host invocations.
Output is written only after validation and rendering complete, through the
existing no-overwrite atomic output path. PCM24 uses the existing WAV encoder.

The MP13b/MP13c Native CLI can use a Source plugin in a Sequence Renderer Voice
Graph when the caller explicitly supplies and authorizes the matching bundle.
The Project records Plugin ID, package Version, module SHA-256, Node seed, and
static Parameter literals, but never a path or command. Bundle identity is
separate from Node configuration; one bundle may be used with different Seeds
and static Parameter values in different Voice Graphs. Plugin Instances are created per Note and processed in
continuous blocks of at most 4096 frames. Project integration remains opt-in
through the Native `plugin-wasmtime` feature. Plugins are treated as Impure
and excluded from the Persistent Sequence Renderer Cache. Plugin Effects,
Parameter automation, random access, MIDI event streams, external assets, and
realtime scheduling remain unsupported. The portable `functone-plugin-sdk`
crate supplies safe byte decoders, Q4.28 conversion, and a Source lifecycle
trait; it does not own the Guest allocator or provide an export macro. The
bundled parameterized harmonic Sine example is a small ABI fixture, not a
production instrument.
