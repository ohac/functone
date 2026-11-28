# functone (working name)

**Beyond real time.**

An offline audio rendering engine written in Rust.

The working name is functone, pending final user confirmation and namespace checks. The previous candidate offtone is not preferred because of an existing similarly named audio application. Do not publish packages or register names during M0.

The engine treats audio rendering as a reproducible build: compose modules, render outputs, and preserve source state in Git. No realtime constraints; recording is a separate tool. Native CLI/WebUI/API/MCP and a potential browser-only WASM subset share portable libraries.

See [architecture](docs/ARCHITECTURE.md), [decisions](docs/DECISIONS.md), [reproducibility](docs/REPRODUCIBILITY.md), [open questions](docs/OPEN_QUESTIONS.md), and [roadmap](docs/ROADMAP.md).

License intent: MIT. Copyright holder/year must be confirmed before public release.
