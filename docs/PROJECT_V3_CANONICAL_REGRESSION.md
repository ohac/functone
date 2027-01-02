# Project v3 Canonical Regression Suite

The Project v3 suite protects retained frame-based Engine behavior before
Project v1 retirement. It composes existing synthetic Guest and Project tests
instead of creating a second DSP or rendering harness. Run it with:

```sh
nix develop -c bash scripts/test-aa3c1-project-v3.sh
```

The harness rebuilds only public synthetic Guests, uses isolated temporary
Plugin Stores, and checks existing PCM equality/hash assertions. It does not
modify the legacy AI5f expected hashes.

| Case | Contract | Existing executable evidence |
|---|---|---|
| C01 | Polyphonic Sine, independent Note IDs, Seed, Reset, block invariance, Full/Repeat/Node/Stem/Exact | `test-aa2a-sine.sh` |
| C02 | Static Parameter schema/default/range/allowed_values, parameter-dependent PCM, Reset, block invariance, render paths | `test-aa2b-parameter-sine.sh` |
| C03 | Strike/Choke/Pedal/Reset scheduling, boundary ordering, standalone/project equality | `test-cy7c2b-smoke.sh`, `test-cy7c4a.py`, `test-cy7c6b2-standalone.sh` |
| C04 | Instrument/Effect graph, Mono/Stereo, Fan-out, Node and Stem | `test-cy7c2b-smoke.sh` and Project v3 CLI tests |
| C05 | Exact Range reconstruction and PCM16/PCM24 | AA2a/AA2b plus Project v3 CLI tests |
| C06 | Inline UTF-8/Base64, Local/Bundle File, pinned Asset bytes and Create identity | Project v3 static-data CLI tests and `functone-plugin-host` Asset tests |
| C07 | Invalid versions/JSON/Bundle/Parameter/Asset, Fuel/Resource limits, Validate without DSP, output protection | Project v3 CLI, Plugin Host, Plugin Manager and PD2 regression tests |

The AA2a and AA2b representative canonical renders remain:

| Case | Source | Plugin / Bundle inputs | Format | WAV SHA-256 | Bytes |
|---|---|---|---|---|---:|
| C01 | `examples/aa2a/sine-instrument-project-v3.json` | `org.functone.sine-instrument-v2` 0.1.0; Manifest `98b34bcb0d687bfff681875dbfea9801dcfd47b241085921d1dfcdf30c7e177b`; Module `380b34adcfe7c4f54f71053ba5eee3a2e03e286fe345a2944a2548a2fcc255e5` | PCM24, mono, 48 kHz, 48,000 frames | `83921e186692e554edbc7fb3338fd0672cec38057b586005a48e20caf5f94430` | 144,044 |
| C02 | `examples/aa2b/parameter-sine-project-v3.json` | `org.functone.parameter-sine-v2` 0.1.0; Manifest `ff872609b90dc08d6bf6240f02a49e9a6915e53ba7fa41a55ce6c2640a8c68c2`; Module `9e6fa336866aeefabdaa2ea2146e1bc7d7b594c77525e52f8ec3f34af90e5a62` | PCM24, mono, 48 kHz, 48,000 frames | `194203cc8ac86fd2ac3291e08cdb976b7202a098069f36fadc2ee525198ac544` | 144,044 |

For the decisive before/after comparison, both the AA3b baseline CLI and the
current Release CLI used the same checked-in Manifest and Module for each
case, the same Project bytes, explicit Bundle path, Sample Rate, Seed,
Parameters, block policy, and PCM24 settings. Source revision was respectively
`e4ebb8c486bee4867988b08afafe4eff2e56bf34` and the AA3c.1 working revision.
Both C01 and C02 produced the same hashes and byte counts shown above; direct
`cmp` of each before/after WAV pair passed. This proves Project-model
consolidation did not change the tested output with identical Plugin inputs.

The suite also rebuilds synthetic Guests in isolated temporary targets. Those
build-script outputs can have different Module/Manifest hashes from the
checked-in Bundles, so the harness pins their WAV hashes and reports the
generated identities separately instead of conflating toolchain/build-path
artifact identity with the direct same-Bundle comparison. Equality is
required; canonical expectations are not automatically rewritten after a
comparison failure.
