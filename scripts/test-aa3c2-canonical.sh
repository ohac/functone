#!/usr/bin/env bash
set -euo pipefail

repo_root=$(cd "$(dirname "$0")/.." && pwd)
binary=${1:-"$repo_root/target/debug/functone"}
work=$(mktemp -d "${TMPDIR:-/tmp}/functone-aa3c2-canonical.XXXXXX")
trap 'rm -rf "$work"' EXIT

check_case() {
  local case_id=$1 plugin_id=$2 plugin_dir=$3 module_file=$4 template=$5 expected_manifest=$6 expected_module=$7 expected_wav=$8
  local manifest_sha module_sha project wav report
  manifest_sha=$(sha256sum "$plugin_dir/plugin.json" | cut -d ' ' -f1)
  module_sha=$(sha256sum "$plugin_dir/$module_file" | cut -d ' ' -f1)
  [[ "$manifest_sha" == "$expected_manifest" ]] || { echo "$case_id Manifest hash mismatch" >&2; return 1; }
  [[ "$module_sha" == "$expected_module" ]] || { echo "$case_id Module hash mismatch" >&2; return 1; }
  project="$work/$case_id.json"
  wav="$work/$case_id.wav"
  report="$work/$case_id-report.json"
  sed "s/@MODULE_SHA256@/$module_sha/g" "$repo_root/$template" > "$project"
  "$binary" project render "$project" --plugin-bundle "$plugin_id=$plugin_dir" -o "$wav" --format pcm24 --json > "$report"
  python3 - "$case_id" "$project" "$report" "$wav" "$expected_wav" <<'PY'
import hashlib, json, sys, wave
case, project_path, report_path, wav_path, expected = sys.argv[1:]
report=json.load(open(report_path, encoding="utf-8"))
project=json.load(open(project_path, encoding="utf-8"))
plugin=next(n for n in project["nodes"] if n["type"] == "plugin_instrument")
report_plugin=next(p for p in report["plugins"] if p["node_id"] == plugin["id"])
assert report["project_format_version"] == 3
assert report_plugin["plugin_id"] == plugin["plugin_id"]
assert report_plugin["plugin_version"] == plugin["plugin_version"]
assert report_plugin["module_sha256"] == plugin["module_sha256"]
actual=hashlib.sha256(open(wav_path,"rb").read()).hexdigest()
assert actual == expected, (case, actual, expected)
assert report["wav_sha256"] == expected
assert __import__("os").path.getsize(wav_path) == 144044
with wave.open(wav_path,"rb") as wav:
    assert wav.getframerate() == 48000
    assert wav.getnframes() == 48000
    assert wav.getnchannels() == 1
    assert wav.getsampwidth() == 3
print(f"{case}: {actual} ({__import__('os').path.getsize(wav_path)} bytes), 48000 Hz mono PCM24")
PY
  if [[ "$case_id" == "C01" ]]; then
    local player="$work/player.sh" cache="$work/play-cache"
    cat > "$player" <<'PLAYER'
#!/bin/sh
[ -f "$1" ]
PLAYER
    chmod +x "$player"
    "$binary" play "$project" --range 1000f:9000f --player "$player" \
      --play-cache-dir "$cache" --plugin-bundle "$plugin_id=$plugin_dir"
    python3 - "$wav" "$cache" <<'PYPLAY'
import pathlib,sys,wave
full_path=pathlib.Path(sys.argv[1]); cache=pathlib.Path(sys.argv[2])
rendered=list(cache.glob("session-*/render.wav"))
assert len(rendered)==1
with wave.open(str(full_path),"rb") as full, wave.open(str(rendered[0]),"rb") as exact:
    assert exact.getframerate() == full.getframerate()
    assert exact.getnchannels() == full.getnchannels()
    assert exact.getsampwidth() == full.getsampwidth()
    assert exact.getnframes() == 8000
    full.setpos(1000)
    assert exact.readframes(8000) == full.readframes(8000)
PYPLAY
  fi
}

check_case C01 org.functone.sine-instrument-v2 \
  "$repo_root/plugins/sine-instrument-v2/bundle" sine-instrument-v2.wasm \
  examples/aa2a/sine-instrument-project-v3.json \
  98b34bcb0d687bfff681875dbfea9801dcfd47b241085921d1dfcdf30c7e177b \
  380b34adcfe7c4f54f71053ba5eee3a2e03e286fe345a2944a2548a2fcc255e5 \
  83921e186692e554edbc7fb3338fd0672cec38057b586005a48e20caf5f94430
check_case C02 org.functone.parameter-sine-v2 \
  "$repo_root/plugins/parameter-sine-v2/bundle" parameter-sine-v2.wasm \
  examples/aa2b/parameter-sine-project-v3.json \
  ff872609b90dc08d6bf6240f02a49e9a6915e53ba7fa41a55ce6c2640a8c68c2 \
  9e6fa336866aeefabdaa2ea2146e1bc7d7b594c77525e52f8ec3f34af90e5a62 \
  194203cc8ac86fd2ac3291e08cdb976b7202a098069f36fadc2ee525198ac544
