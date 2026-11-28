# Agent instructions

Read README.md and docs/ before making changes. Implement only the currently requested milestone in docs/ROADMAP.md. M0 is infrastructure, not DSP implementation.

- Rust, MIT, offline-only audio rendering engine. No realtime engine, device I/O or recording in the core.
- Core time coordinates are integer sample frames, never seconds, beats, bars or MIDI ticks. Project sample rate is fixed. Resampling is explicit.
- Internal sample storage is i32, planar, arbitrary positive channel count. Do not assume a PCM scaling, clipping, rounding or overflow policy until documented.
- Keep portable crates free of OS-dependent filesystem, networking, processes, device access, wall-clock and implicit entropy. Native runtime owns these responsibilities. Maintain wasm32-unknown-unknown compilation.
- Keep pitch, tuning, microtones, tempo, meter and MIDI outside core. UI may initially support stereo only.
- Preserve Exact / Pure / Impure terminology; external VST3 is Impure. Do not infer Exact merely from integer storage.
- Prefer explicit types, validated boundaries, minimal dependencies and simple composable modules. No unsafe code without documented justification and approval.
- Do not silently resolve open architectural questions. Record proposals and ask before implementing consequential unresolved decisions.
- Run formatting, linting, native tests and portable WASM checks. Report actual commands, results, blockers and changes. Never claim unexecuted checks passed.
- Avoid unrelated changes, premature implementation, Git commits or remote pushes unless requested.
