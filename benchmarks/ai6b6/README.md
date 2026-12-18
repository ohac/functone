# AI6b.6 Workflow Verification

This harness is a development-team workflow check, not an independent
acceptance trial. It derives a small Project from the public GM Instrument
and GM Percussion Envelope Examples, compares matched GM Node Taps, changes
one part-level Mix Gain, and checks that the edited Project can be rendered
again byte-for-byte. Keep generated Projects, WAVs, Reports, and Song files
outside the Engine Repository.

## Empty Song Directory workflow

Build the current Native Release CLI using the repository's pinned Nix
environment, then use a fresh, empty directory outside the checkout:

```sh
nix build .#functone
SONG_DIR="$(mktemp -d /tmp/functone-song.XXXXXX)"
FUNCTONE_BIN="$(realpath result/bin/functone)" \
  SONG_DIR="$SONG_DIR" benchmarks/ai6b6/run_empty_song_workflow.sh
```

The script refuses a non-empty Song Directory. It copies
`examples/authoring/gm_electric_piano_envelope.json` and
`examples/authoring/gm_percussion_envelope.json`, derives `song-v1.json`,
then runs capabilities, inspection, validation, Full Render, WAV info and
analysis, plus one multi-output Stem render with PCM WAV analysis. It makes
an E4 / amplitude 0.3 / half-beat-Gate project and compares the Piano and
Muted Guitar Node Taps under the same 48 kHz, PCM24, mono, `pcm_wav`,
0..12,857-frame window. It then writes `song-v2.json` with a managed change
to the Guitar part Gain, validates and renders it, checks the changed and
unchanged Taps, and renders the same v2 Project again for hash comparison.

The project JSON is the saved source of truth for this small test. The
workflow intentionally uses a managed JSON edit because the selected part
Gain is not the target of this verification's Semantic Edit coverage. It
does not modify either public Example.

The harness uses linear Gain 7.5. A preliminary value of 16 was rejected by
the CLI because it is outside the representable Q4.28 parameter range; 7.5
is the largest value used here and validates. This is a parameter contract,
not a recommendation for musical balance.

## Long-form Native Profile check

The T03-derived check needs the private T03 source Project and Stem Request;
neither is stored in this repository. Point it at the read-only original and
an empty output directory outside the checkout:

```sh
OUT="$(mktemp -d /tmp/functone-ai6b6-t03.XXXXXX)"
FUNCTONE_BIN="$(realpath result/bin/functone)"
python3 benchmarks/ai6b6/native_profile_check.py \
  --binary "$FUNCTONE_BIN" \
  --source-project /path/to/private/T03/raindrop_afterimage.json \
  --stems-request /path/to/private/T03/stems_request.json \
  --output-dir "$OUT"
```

The check derives the repeat-3 fixture using the AI6b.3b generator, validates
it under `large` and `native_authoring`, renders the final output with
`native_authoring`, and separately requests six Node Taps. Validation is
fail-fast: values shown for the rejected `large` Project are partial up to
the first rejected Resource, not a complete plan. The six-root request also
has a separate Stem-selected-root budget. Do not infer 5-minute support or
minimum host RAM from this single workload/host.

## Recorded outputs

`workflow_results.json` is sanitized numerical metadata only. The generated
audio, Project files, private source path, and trial materials remain outside
the repository. The accompanying completion record links this result to the
AI6b.5 GM measurement table and states which broad regression evidence was
reused rather than rerun.
