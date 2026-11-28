# Decisions and design direction

## Confirmed
- Rust implementation; MIT license intended.
- Offline-only rendering, no realtime processing requirements. Recording uses a separate tool.
- Project-wide fixed sample rate (e.g. 48 kHz); core positions use integer sample frames. Seconds and musical time are outside core. Explicit resampling modules.
- Internal samples: i32; planar (channel-separated) layout.
- Reproducibility levels named Exact, Pure, Impure. External VST3 processing is Impure.
- Git for project state; Git LFS for large source audio and frozen assets.

## Design direction
- Arbitrary channel counts in core; initially stereo-focused UI.
- Native runtime and portable WASM subset; CLI/CUI, WebUI, API, MCP share a model.
- Render automatically after changes; playback consumes rendered audio. Cache unchanged results. Recording stays separate.
- Core does not understand notes, tuning, microtones, MIDI, beats, tempo, meter or grid. Sequencers convert musical descriptions into module inputs; independent or shared tempo maps are possible.
- Support noncausal operations, lookahead, reverse sound and whole-input processing; no fixed realtime block size required.
- Built-in sine/additive synthesis, FM, sampler, EQ, compressor, mix, gain, reverse. Larger instruments and VST3 through external harnesses.
- Treat bus/send/return as ordinary routing, branching and mixing rather than special core entities.

## Proposed, not yet final
- Working name functone; tagline Beyond real time.; descriptor An offline audio rendering engine.
- DAG-only graph initially; feedback internal to a module.
- Signed frame positions and unsigned frame counts; exact ranges and negative-frame handling pending.
- Mix matrix for arbitrary channel mapping; explicit channel conversion.
- Freeze Impure results into immutable audio assets; no automatic rerun of frozen nodes.
- Initial crate layout and milestone criteria in accompanying documents.
