# functone (working name)

**Beyond real time.**

An offline audio rendering engine written in Rust.

The project name is functone. GitHub and crates.io name availability have been checked. Do not publish packages or register names during M0.

The engine treats audio rendering as a reproducible build: compose modules, render outputs, and preserve source state in Git. No realtime constraints; recording is a separate tool. Native CLI/WebUI/API/MCP and a potential browser-only WASM subset share portable libraries.

See [architecture](docs/ARCHITECTURE.md), [decisions](docs/DECISIONS.md), [reproducibility](docs/REPRODUCIBILITY.md), [open questions](docs/OPEN_QUESTIONS.md), and [roadmap](docs/ROADMAP.md).

License intent: MIT. Copyright holder/year must be confirmed before public release.

## Development (M1 in progress)

The workspace uses Rust 1.85.1 (edition 2024). On NixOS, enter the pinned
development environment with `nix develop`; it provides Rust, Cargo, rustfmt,
Clippy, the `wasm32-unknown-unknown` target, Git and Git LFS. Outside Nix,
install the same toolchain with rustup using `rustup toolchain install 1.85.1
--component rustfmt --component clippy --target wasm32-unknown-unknown`.

Useful checks and the CLI smoke command:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo run -p functone-cli -- --version
cargo check --target wasm32-unknown-unknown -p functone-core -p functone-dsp -p functone-wasm
cargo build --target wasm32-unknown-unknown -p functone-wasm --release
```

Workspace layout: `crates/functone-core` and `crates/functone-dsp` are
portable libraries, `crates/functone-cli` is the native `functone` binary, and
`crates/functone-wasm` is the portable adapter library. `.github/workflows/ci.yml`
runs the Rust checks on pushes and pull requests. M1 is in development. Planned
scope is documented in the roadmap; do not assume features are complete until
the implementation and tests are present. A graph, mixing, browser UI, and
browser execution are outside M1. `flake.lock` pins nixpkgs unstable and rust-overlay;
`Cargo.lock` records the dependency-free Rust workspace. The WASM checks above
verify compilation and linking only, not execution in a browser or WASM
runtime.
