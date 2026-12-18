#!/usr/bin/env bash
set -euo pipefail

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
song_dir="${SONG_DIR:?Set SONG_DIR to a new empty Song Directory}"
functone_bin="${FUNCTONE_BIN:-$repo_root/target/release/functone}"

mkdir -p "$song_dir"
if [ -n "$(find "$song_dir" -mindepth 1 -maxdepth 1 -print -quit)" ]; then
  printf 'Song Directory must be empty: %s\n' "$song_dir" >&2
  exit 2
fi

cp "$repo_root/examples/authoring/gm_electric_piano_envelope.json" \
  "$song_dir/gm-electric-piano-example.json"
cp "$repo_root/examples/authoring/gm_percussion_envelope.json" \
  "$song_dir/gm-percussion-example.json"

python3 "$repo_root/benchmarks/ai6b6/create_song.py" create \
  --piano-example "$song_dir/gm-electric-piano-example.json" \
  --percussion-example "$song_dir/gm-percussion-example.json" \
  --output "$song_dir/song-v1.json"

"$functone_bin" capabilities --json > "$song_dir/capabilities.json"
"$functone_bin" project inspect "$song_dir/song-v1.json" --graph main --json \
  > "$song_dir/inspect-v1.json"
"$functone_bin" validate "$song_dir/song-v1.json" --json \
  > "$song_dir/validate-v1.json"
"$functone_bin" render "$song_dir/song-v1.json" --profile standard --stats --json \
  -o "$song_dir/song-v1.wav" > "$song_dir/render-v1.json"
"$functone_bin" info "$song_dir/song-v1.wav" --stats --json \
  > "$song_dir/info-v1.json"
"$functone_bin" analyze "$song_dir/song-v1.wav" --json \
  > "$song_dir/analyze-v1.json"
"$functone_bin" stems render "$song_dir/song-v1.json" \
  --request "$song_dir/stems-request.json" --output-dir "$song_dir/stems-v1" \
  --format pcm24 --profile standard --analyze --analysis-domain wav --json \
  > "$song_dir/stems-v1.json"

python3 "$repo_root/benchmarks/ai6b6/create_song.py" single-note \
  --input "$song_dir/song-v1.json" --output "$song_dir/matched-note.json"
"$functone_bin" validate "$song_dir/matched-note.json" --json \
  > "$song_dir/validate-matched-note.json"
"$functone_bin" stems render "$song_dir/matched-note.json" \
  --request "$song_dir/matched-note-request.json" --output-dir "$song_dir/matched-note-stems" \
  --range 0f:12857f --format pcm24 --profile standard --analyze --analysis-domain wav --json \
  > "$song_dir/matched-note-stems.json"

# This managed JSON edit changes only the part-level linear Gain after the
# Guitar Renderer; the source Notes, Pitch, Velocity, timing, and Envelope stay.
python3 "$repo_root/benchmarks/ai6b6/create_song.py" set-guitar-gain \
  --input "$song_dir/song-v1.json" --output "$song_dir/song-v2.json" --gain 7.5
"$functone_bin" validate "$song_dir/song-v2.json" --json \
  > "$song_dir/validate-v2.json"
"$functone_bin" render "$song_dir/song-v2.json" --profile standard --stats --json \
  -o "$song_dir/song-v2.wav" > "$song_dir/render-v2.json"
"$functone_bin" info "$song_dir/song-v2.wav" --stats --json \
  > "$song_dir/info-v2.json"
"$functone_bin" analyze "$song_dir/song-v2.wav" --json \
  > "$song_dir/analyze-v2.json"
"$functone_bin" stems render "$song_dir/song-v2.json" \
  --request "$song_dir/stems-request.json" --output-dir "$song_dir/stems-v2" \
  --format pcm24 --profile standard --analyze --analysis-domain wav --json \
  > "$song_dir/stems-v2.json"
"$functone_bin" render "$song_dir/song-v2.json" --profile standard --json \
  -o "$song_dir/song-v2-repeat.wav" > "$song_dir/render-v2-repeat.json"

sha256sum "$song_dir/song-v1.json" "$song_dir/song-v2.json" \
  "$song_dir/song-v1.wav" "$song_dir/song-v2.wav" "$song_dir/song-v2-repeat.wav"
