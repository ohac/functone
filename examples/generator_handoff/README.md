# Lantern Walk — Generator-driven handoff example

This self-contained package contains a deterministic Python generator and
its generated Functone Project v1 JSON. It is a four-bar, 48 kHz instrumental
sketch with GM Electric Piano, GM Fingered Bass, and GM percussion. The voice
envelopes are explicit, including a paired Gate-following envelope for the
percussion renderer.

## Canonical source and edits

`generate_project.py` is the source of truth in this example. It uses only the
Python standard library, has no random input, and reads no files outside this
directory. `project.json` is the generated handoff file. Running the generator
replaces `project.json` with its deterministic output. To change the song,
edit the generator and regenerate the JSON; direct edits to `project.json`
will be overwritten. If you choose to hand-edit the Project instead, treat
that edited JSON as canonical and do not regenerate it from the old script.

There are no external audio Assets, Python packages, engine checkout paths,
or absolute paths in the Project. The generated WAV is intentionally not
included; render it on the receiving machine.

## Requirements and provenance

- Functone CLI: public Release [`v0.1.0`](https://github.com/ohac/functone/releases/tag/v0.1.0), Linux x86_64 musl archive.
- Release archive SHA-256: `37c469be386eef14b1917bebaca059f37b10d8b070b1bd161c7a10d0b358cbf3`.
- Release binary SHA-256: `42e00d2882cb4af708eb67be1a71a9c878f7769d9dfdefd2021b2c2be40b6bc0`.
- Tested release source commit: `5726865007ab7161a1466a425f7dab14916602b2`.
- Binary install/checksum steps: [Linux install guide](https://github.com/ohac/functone/blob/main/docs/LINUX_BINARY_INSTALL.md).
- Tested with Python 3.13.18; standard library only. Other Python versions
  have not been verified for this package.
- Resource Profile: `standard`.
- Render: Full Graph Output, default PCM24 WAV, no overrides.
- Project sample rate: 48,000 Hz; tempo: 100 BPM; length: 16 quarter-note
  beats (four bars of 4/4).

Record the installed binary version and its `BUILD-INFO.txt`/binary SHA-256
alongside delivered outputs when handoff provenance matters. The Release
archive target is `x86_64-unknown-linux-musl`.

## Verify, render, and regenerate

Run these from a copy of this directory with the `functone` v0.1.0 binary on
`PATH`:

```sh
sha256sum -c SHA256SUMS
functone --version
functone limits --profile standard --json
functone validate project.json --profile standard --json
functone render project.json --profile standard --stats --json -o lantern-walk.wav
functone info lantern-walk.wav --stats --json
sha256sum project.json lantern-walk.wav
```

To reproduce the Project JSON before rendering:

```sh
python3 --version
python3 generate_project.py
sha256sum -c SHA256SUMS
functone validate project.json --profile standard --json
functone render project.json --profile standard --stats --json -o lantern-walk.wav
sha256sum project.json lantern-walk.wav
```

The original handoff JSON and regenerated JSON should have identical SHA-256;
the two WAVs should also match when rendered by the same v0.1.0 binary under
the same environment and command. The example does not claim cross-platform
bit identity.

## Verified handoff hashes

Verified with the v0.1.0 public Release binary (`x86_64-unknown-linux-musl`)
on NixOS 27.05 x86_64 and Python 3.13.18:

| Artifact | SHA-256 |
| --- | --- |
| `generate_project.py` | `241012b02ba60d23686ea06695af9337d8b9106daa8a56f1891a022449bda185` |
| `project.json` | `08fb93abd749300cc508e10fecab3b9ced78b27aacc7b050f0e2fb912eea1c22` |
| Rendered `lantern-walk.wav` (not included) | `e3a1659e5e9a42d7a979e02a323d6ae41fcecd99ee0d6dd12992bf310eaa7d50` |

The WAV hash is a verification result, not a checked-in audio file. Recompute
both hashes after editing either canonical source or render conditions.
