# MP13a — WASM Plugin ABI & Native Host

Status: Complete. MP13b, MP13c, and MP14 remain not started. This milestone
does not add Project or Sequence Renderer plugin execution.

## Implementation

The portable `functone-plugin-api` crate defines fixed little-endian ABI v1
records and checked 32-bit memory spans. The Native `functone-plugin-host`
validates explicit plugin bundle directories and, behind the opt-in
`plugin-wasmtime` feature, runs one Source instance in Wasmtime 31.0.0
(`Apache-2.0 WITH LLVM-exception`). The
default CLI has no plugin execution feature. Core, DSP, Project, and AudioGraph
do not depend on the Host.

ABI v1 uses `wasm32-unknown-unknown`, planar signed Q4.28 i32 samples, a 48-byte
Voice Context, 68-byte Create request, 100-byte Process request, 16-byte
Destroy request, and 24-byte Parameter table entries. The required exports
and their exact signatures, fields, status values, and semantics are in
[`PLUGIN_ABI_V1.md`](PLUGIN_ABI_V1.md).

Manifest v1 is strict JSON. It separates manifest, package, ABI, and request
versions; declares source/effect kind, reproducibility, ports, parameter
types, and capabilities; and pins module bytes by SHA-256. Unknown and
duplicate struct keys, invalid identifiers/versions, unsafe or out-of-bundle
paths, symlink module files, invalid ports, and hash mismatches are rejected.
Manifest declarations are not used as trust decisions.

The Host accepts no module imports, exposes no WASI, file, network, clock, or
OS entropy imports, limits linear memory to 64 MiB, allows one active instance
and one table of up to 10,000 elements per Host process, and caps each Process
block at 4096 frames. Every ABI export
call receives a fresh Fuel budget; the smoke CLI default is 10,000,000 Fuel
per call and `--fuel` can change it. Fuel is an instruction budget, not a
wall-clock deadline. Trapped/failed Process instances are poisoned. An
independent later invocation remains usable. The CLI limits a smoke render to
10,000,000 frames, performs validation and render before output publication,
and writes PCM24 through the existing WAV encoder and no-overwrite atomic
output helper.

## Independent test Source

[`plugins/test-sine`](../plugins/test-sine) is a small standalone Rust `no_std`
WASM source and explicit build script. Its built bundle is checked in so
workspace tests do not implicitly cross-compile a plugin. Rebuild it with:

```sh
nix develop -c plugins/test-sine/build.sh
```

The build targets `wasm32-unknown-unknown` and refreshes the bundle digest.
The fixture uses a deterministic polynomial sine approximation, voice-relative
frame position, Velocity, Q4.28 ties-to-even output, and a deterministic but
currently unused Seed.
The checked-in module SHA-256 is
`911bdb383bf0882b989e98713cf7a7931da38c3a52b8c09f1afa117de874c6eb`.

Example host commands:

```sh
cargo run -p functone-cli --features plugin-wasmtime -- plugin inspect plugins/test-sine/bundle --json
cargo run -p functone-cli --features plugin-wasmtime -- plugin test plugins/test-sine/bundle --sample-rate 48000 --frames 48000 --frequency 440 --velocity 1 --seed 1 --json -o /tmp/test-sine.wav
```

## Verification and limits

The Host integration tests exercise the actual checked-in WASM module, compare
one 4096-frame block with four 1024-frame blocks, verify non-silent output,
and cover strict Manifest fields, duplicate keys, module digest failure,
forbidden imports, missing exports, ABI mismatch, invalid guest allocation,
oversized initial memory, Fuel exhaustion, poisoned instance rejection, and
subsequent independent Host use. The feature-enabled CLI integration test
also checks inspect, deterministic render, and preservation of an existing
output file. Repeated Native CLI runs with the same fixture and settings
produced the same PCM24 WAV SHA-256:

`cb9981dedfc3f65ce14bb1aa642017c6b1d296fc10b9c64e31564a27f1e07d83`

The feature-enabled Native CLI rendered 10,000 mono frames at 48 kHz and
produced a 30,044-byte PCM24 WAV. The default release CLI was 7,559,176 bytes;
the `plugin-wasmtime` release CLI was 18,270,488 bytes (+10,711,312 bytes).
Wasmtime is pinned to 31.0.0. Its dependency graph includes Cranelift and is
enabled only by the opt-in CLI feature. The workspace pins `postcard` to
1.1.3 because the newer release requires a Rust version beyond the repository's
Rust 1.85.1 toolchain.

The AI5f canonical regression harness passed all nine audio artifacts. WAV
hashes and sizes matched the recorded baselines: W02
`4f84198c26700403da0e654e787327372d0ff4968e82f800ed06a25fe0b47fb3`
(18,432,044 bytes), W03
`dfc3a6a3c0a58f2548eca11e4f2f06e4fcb2c1f3e47249a07fe5c061d01ca600`
(9,372,248 bytes), W04
`e03cbc1d07f950cc5c2b0051e5c99770db058135f0d3cae2dda4b817c92ff7d6`
(9,216,044 bytes), W06
`9e1de783217769b12605f5aa9a3d613cba058924912ea28452e23d9753c65d59`
(1,152,044 bytes), and all five W08 stems (each 9,216,044 bytes).

The workspace test suite, strict Clippy, formatting, Native release, WASM and
WASI checks/builds, Wasmtime smoke, Nix flake check, and Nix package build
passed on NixOS x86_64-linux. The flake reported aarch64-darwin,
aarch64-linux, and x86_64-darwin as unsupported by this host; those systems
were not verified. The Host currently exposes
the ABI structures needed for Sources and Effects, but only standalone mono
Source smoke execution is implemented. Effect execution, parameter authoring,
Project references, random-access rendering, real-time scheduling, external
assets, and strict wall-clock interruption remain future work.
