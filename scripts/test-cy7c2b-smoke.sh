#!/usr/bin/env bash
set -euo pipefail

repo_root=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d "${TMPDIR:-/tmp}/functone-cy7c2b-smoke.XXXXXX")
trap 'rm -rf "$work"' EXIT

cargo build --locked --manifest-path "$repo_root/plugins/cy7c1-resonator/Cargo.toml" \
  --target wasm32-unknown-unknown --release --target-dir "$work/guest-target"
cargo build --locked --manifest-path "$repo_root/Cargo.toml" \
  -p functone-cli --features plugin-wasmtime

module="$work/guest-target/wasm32-unknown-unknown/release/functone_cy7c1_resonator.wasm"
bundle="$work/bundle"
mkdir "$bundle"
cp "$module" "$bundle/module.wasm"
module_hash=$(sha256sum "$module" | cut -d ' ' -f 1)
cat > "$bundle/plugin.json" <<MANIFEST
{"manifest_version":2,"plugin_id":"org.functone.cy7c1.resonator","plugin_version":"0.1.0","abi_version":2,"module":"module.wasm","sha256":"$module_hash","kind":"instrument","events":["note_on","note_off","strike","choke","reset","all_notes_off"],"audio":{"inputs":[],"outputs":[{"id":"audio","channel_count":1,"channel_layout":"mono","sample_format":"q4_28_planar_i32_le"}]},"parameters":[],"queries":[],"resources":{"guest_memory_bytes":16777216,"max_block_frames":4096,"max_events_per_block":1024,"max_assets_bytes":0}}
MANIFEST
sed "s/@MODULE_SHA256@/$module_hash/g" \
  "$repo_root/examples/cy7c2b/stateful_resonator_project_v2.json" > "$work/project.json"

binary="$repo_root/target/debug/functone"
store="$work/plugin-store"
env FUNCTONE_PLUGIN_DIR="$store" "$binary" project validate "$work/project.json" \
  --plugin-bundle "org.functone.cy7c1.resonator=$bundle" --json

env FUNCTONE_PLUGIN_DIR="$store" "$binary" project render "$work/project.json" \
  --plugin-bundle "org.functone.cy7c1.resonator=$bundle" -o "$work/full.wav" --json
env FUNCTONE_PLUGIN_DIR="$store" "$binary" project render "$work/project.json" \
  --plugin-bundle "org.functone.cy7c1.resonator=$bundle" -o "$work/repeat.wav" --json
cmp "$work/full.wav" "$work/repeat.wav"
small_block_bundle="$work/small-block-bundle"
mkdir "$small_block_bundle"
cp "$bundle/module.wasm" "$small_block_bundle/module.wasm"
sed 's/"max_block_frames":4096/"max_block_frames":512/' \
  "$bundle/plugin.json" > "$small_block_bundle/plugin.json"
env FUNCTONE_PLUGIN_DIR="$store" "$binary" project render "$work/project.json" \
  --plugin-bundle "org.functone.cy7c1.resonator=$small_block_bundle" \
  -o "$work/small-block.wav" --json
cmp "$work/full.wav" "$work/small-block.wav"
python3 - "$work/project.json" "$work/single-strike.json" <<'PY'
import json
import sys
with open(sys.argv[1], encoding="utf-8") as source:
    project = json.load(source)
project["nodes"][0]["events"] = [
    event for event in project["nodes"][0]["events"]
    if not (event["event_type"] == "strike" and event["absolute_frame"] == 16384)
]
with open(sys.argv[2], "w", encoding="utf-8") as output:
    json.dump(project, output, separators=(",", ":"))
PY
env FUNCTONE_PLUGIN_DIR="$store" "$binary" project render "$work/single-strike.json" \
  --plugin-bundle "org.functone.cy7c1.resonator=$bundle" -o "$work/single-strike.wav"
if cmp -s "$work/full.wav" "$work/single-strike.wav"; then
  echo "second Strike did not alter the persistent Instrument render" >&2
  exit 1
fi
env FUNCTONE_PLUGIN_DIR="$store" "$binary" project render "$work/project.json" \
  --plugin-bundle "org.functone.cy7c1.resonator=$bundle" --range 5000f:85000f \
  -o "$work/range.wav" --json
env FUNCTONE_PLUGIN_DIR="$store" "$binary" project render "$work/project.json" \
  --plugin-bundle "org.functone.cy7c1.resonator=$bundle" --node resonator --port audio \
  -o "$work/node.wav" --json
cmp "$work/full.wav" "$work/node.wav"
env FUNCTONE_PLUGIN_DIR="$store" "$binary" project render "$work/project.json" \
  --output both --plugin-bundle "org.functone.cy7c1.resonator=$bundle" \
  -o "$work/both.wav" --json
python3 - "$work/full.wav" "$work/both.wav" <<'PY'
import sys
import wave
with wave.open(sys.argv[1], "rb") as expected, wave.open(sys.argv[2], "rb") as actual:
    assert expected.readframes(expected.getnframes()) == actual.readframes(actual.getnframes())
PY
env FUNCTONE_PLUGIN_DIR="$store" "$binary" stems render "$work/project.json" \
  --plugin-bundle "org.functone.cy7c1.resonator=$bundle" --output-dir "$work/stems" --json
cmp "$work/full.wav" "$work/stems/resonator.wav"

env FUNCTONE_PLUGIN_DIR="$store" "$binary" plugin install "$bundle"
env FUNCTONE_PLUGIN_DIR="$store" "$binary" project render "$work/project.json" \
  -o "$work/installed.wav" --json
cmp "$work/full.wav" "$work/installed.wav"

# Authorization failure and Fuel exhaustion must not publish or overwrite WAVs.
sed 's/@MODULE_SHA256@/0000000000000000000000000000000000000000000000000000000000000000/g' \
  "$repo_root/examples/cy7c2b/stateful_resonator_project_v2.json" > "$work/bad-hash.json"
printf 'keep-this-output' > "$work/protected.wav"
if env FUNCTONE_PLUGIN_DIR="$store" "$binary" project render "$work/bad-hash.json" \
  --plugin-bundle "org.functone.cy7c1.resonator=$bundle" -o "$work/protected.wav"; then
  echo "unexpectedly accepted a mismatched Module hash" >&2
  exit 1
fi
test "$(cat "$work/protected.wav")" = "keep-this-output"
if env FUNCTONE_PLUGIN_DIR="$store" "$binary" project render "$work/project.json" \
  --plugin-bundle "org.functone.cy7c1.resonator=$bundle" \
  --plugin-fuel-per-call 1 -o "$work/protected.wav"; then
  echo "unexpectedly rendered with an exhausted Fuel budget" >&2
  exit 1
fi
test "$(cat "$work/protected.wav")" = "keep-this-output"

# A second Instrument Node with a distinct empty Event Producer remains silent.
env FUNCTONE_PLUGIN_DIR="$store" "$binary" project render "$work/project.json" \
  --plugin-bundle "org.functone.cy7c1.resonator=$bundle" --node isolated-quiet --port audio \
  -o "$work/quiet.wav" --json
python3 - "$work/full.wav" "$work/range.wav" "$work/quiet.wav" <<'PY'
import sys
import wave
with wave.open(sys.argv[1], "rb") as full, wave.open(sys.argv[2], "rb") as exact:
    full_bytes = full.readframes(full.getnframes())
    exact_bytes = exact.readframes(exact.getnframes())
    width = full.getsampwidth()
    assert exact_bytes == full_bytes[5000 * width:85000 * width]
with wave.open(sys.argv[3], "rb") as quiet:
    assert not any(quiet.readframes(quiet.getnframes()))
print("Full/repeat, full/node, full/stem, installed, Exact Range, and independent-state checks passed")
PY

# A tiny/default CLI must parse v2 but refuse Plugin DSP execution.
cargo build --locked --manifest-path "$repo_root/Cargo.toml" -p functone-cli
if env FUNCTONE_PLUGIN_DIR="$store" "$binary" project validate "$work/project.json" \
  --plugin-bundle "org.functone.cy7c1.resonator=$bundle"; then
  echo "Plugin-disabled CLI unexpectedly accepted ABI v2 execution" >&2
  exit 1
fi
