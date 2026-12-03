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
- Avoid unrelated changes and premature implementation.
- For implementation tasks, complete all required checks, review the changes, and commit the task-related changes with a concise English commit message.
- After a successful commit, push to the current branch's configured upstream unless explicitly instructed otherwise.
- Do not commit or push unrelated changes. Never force-push or modify Git configuration or credentials without explicit approval.
- If required checks fail, the upstream is missing, or the push is rejected, report the issue without performing an unsolicited merge, rebase, or history rewrite.
- Report the commit hash, GitHub commit URL when available, push result, and final working tree status.
- For design-only, review-only, or investigation tasks, do not create commits or push changes unless explicitly requested.

## Autonomy and Task Completion

- Continue working autonomously until all acceptance criteria of the assigned task or milestone are satisfied.
- Do not end a turn with only a progress report, partial implementation, or a list of remaining tasks.
- A failed test is not a reason to stop. Investigate, fix, and rerun the tests.
- Do not weaken or remove valid tests merely to make them pass.
- Make reasonable and reversible implementation decisions within the approved specifications.
- Ask the user only when a significant unresolved design decision, destructive operation, or genuine blocker requires their intervention.
- Before finishing, review all acceptance criteria against actual implementation and verification results.
- Distinguish completed, failed, and unverified checks.
- Do not mark a milestone as complete without sufficient evidence.
- Do not proceed beyond the currently assigned milestone.

## Development environment

- Use the Nix flake development environment.
- Check that the required Rust toolchain is available
  before starting implementation.
- If necessary, run build and test commands via
  `nix develop -c`.
- Do not install missing development tools globally.
- Report environment problems explicitly.
