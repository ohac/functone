#!/usr/bin/env bash
set -euo pipefail

repo_root=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d "${TMPDIR:-/tmp}/functone-cy7c6b2.XXXXXX")
trap 'rm -rf "$work"' EXIT

cargo build --locked --manifest-path "$repo_root/plugins/cy7c1-resonator/Cargo.toml" \
  --target wasm32-unknown-unknown --release --features pedal-probe \
  --target-dir "$work/guest-target"
cargo build --locked --manifest-path "$repo_root/Cargo.toml" \
  -p functone-cli --features plugin-wasmtime

module="$work/guest-target/wasm32-unknown-unknown/release/functone_cy7c1_resonator.wasm"
bundle="$work/bundle"
mkdir "$bundle"
cp "$module" "$bundle/module.wasm"
module_hash=$(sha256sum "$module" | cut -d ' ' -f 1)
cat > "$bundle/plugin.json" <<MANIFEST
{"manifest_version":2,"plugin_id":"org.functone.cy7c1.resonator","plugin_version":"0.1.0","abi_version":2,"module":"module.wasm","sha256":"$module_hash","kind":"instrument","events":["note_on","note_off","strike","choke","pedal","reset","all_notes_off"],"audio":{"inputs":[],"outputs":[{"id":"audio","channel_count":1,"channel_layout":"mono","sample_format":"q4_28_planar_i32_le"}]},"parameters":[],"queries":[],"resources":{"guest_memory_bytes":16777216,"max_block_frames":4096,"max_events_per_block":1024,"max_assets_bytes":0}}
MANIFEST
sed "s/@MODULE_SHA256@/$module_hash/g" \
  "$repo_root/examples/cy7c2b/stateful_resonator_project_v2.json" > "$work/project.json"
python3 - "$work/project.json" "$work/events.json" <<'PY'
import json
import sys
with open(sys.argv[1], encoding="utf-8") as source:
    project = json.load(source)
producer = next(node for node in project["nodes"] if node["type"] == "event_producer" and node["id"] == "strikes")
producer["events"].extend([
    {"absolute_frame": 30000, "sequence": 3, "event_type": "pedal", "position": 0.1},
    {"absolute_frame": 32000, "sequence": 4, "event_type": "pedal", "position": 0.9, "ramp_frames": 1200},
])
producer["events"].sort(key=lambda event: (event["absolute_frame"], event["sequence"]))
producer["events"][4]["sequence"] = 5
producer["events"][5]["sequence"] = 6
events = producer["events"]
with open(sys.argv[2], "w", encoding="utf-8") as output:
    json.dump({"events": events}, output, separators=(",", ":"))
with open(sys.argv[1], "w", encoding="utf-8") as output:
    json.dump(project, output, separators=(",", ":"))
PY

binary="$repo_root/target/debug/functone"
store="$work/plugin-store"
export FUNCTONE_PLUGIN_DIR="$store"
expected_calls=(375 188 94 47 24)
blocks=(256 512 1024 2048 4096)
for index in "${!blocks[@]}"; do
  block=${blocks[$index]}
  env FUNCTONE_PLUGIN_DIR="$store" "$binary" plugin test "$bundle" \
    --sample-rate 48000 --frames 96000 --events "$work/events.json" --seed 77 \
    --plugin-block-frames "$block" -o "$work/standalone-$block.wav" --json > "$work/standalone-$block.json"
  env FUNCTONE_PLUGIN_DIR="$store" "$binary" project render "$work/project.json" \
    --plugin-bundle "org.functone.cy7c1.resonator=$bundle" --plugin-block-frames "$block" \
    -o "$work/project-$block.wav" --json > "$work/project-$block.json"
  if ! cmp -s "$work/standalone-$block.wav" "$work/project-$block.wav"; then
    python3 - "$work/standalone-$block.wav" "$work/project-$block.wav" <<'PY'
import struct
import sys
left = open(sys.argv[1], "rb").read()
right = open(sys.argv[2], "rb").read()
offset = next(i for i, (a, b) in enumerate(zip(left, right)) if a != b)
frame = (offset - 44) // 3
print(f"PCM24 mismatch at frame {frame}: byte offset {offset}")
print("standalone/project reports:")
PY
    cat "$work/standalone-$block.json" "$work/project-$block.json"
    exit 1
  fi
  python3 - "$work/standalone-$block.json" "$work/project-$block.json" "${expected_calls[$index]}" <<'PY'
import json
import sys
standalone = json.load(open(sys.argv[1], encoding="utf-8"))
project = json.load(open(sys.argv[2], encoding="utf-8"))
assert standalone["effective_block_frames"] == int(standalone["requested_block_frames"])
assert standalone["process_call_count"] == int(sys.argv[3]), standalone
assert project["process_calls"] == int(sys.argv[3]), project
assert standalone["wav_sha256"] == project["wav_sha256"], (standalone, project)
PY
done
cmp "$work/standalone-256.wav" "$work/standalone-4096.wav"
printf '{"events":[]}' > "$work/empty-events.json"
python3 - "$work/project.json" "$work/empty-project.json" <<'PY'
import json
import sys
project = json.load(open(sys.argv[1], encoding="utf-8"))
next(node for node in project["nodes"] if node["type"] == "event_producer" and node["id"] == "strikes")["events"] = []
with open(sys.argv[2], "w", encoding="utf-8") as output:
    json.dump(project, output, separators=(",", ":"))
PY
env FUNCTONE_PLUGIN_DIR="$store" "$binary" plugin test "$bundle" \
  --sample-rate 48000 --frames 96000 --events "$work/empty-events.json" --seed 77 \
  --plugin-block-frames 1024 -o "$work/empty-standalone.wav" --json > "$work/empty-standalone.json"
env FUNCTONE_PLUGIN_DIR="$store" "$binary" project render "$work/empty-project.json" \
  --plugin-bundle "org.functone.cy7c1.resonator=$bundle" --plugin-block-frames 1024 \
  -o "$work/empty-project.wav" --json > "$work/empty-project.json.report"
cmp "$work/empty-standalone.wav" "$work/empty-project.wav"

small_bundle="$work/small-block-bundle"
mkdir "$small_bundle"
cp "$module" "$small_bundle/module.wasm"
sed 's/"max_block_frames":4096/"max_block_frames":512/' \
  "$bundle/plugin.json" > "$small_bundle/plugin.json"
env FUNCTONE_PLUGIN_DIR="$store" "$binary" plugin test "$small_bundle" \
  --sample-rate 48000 --frames 96000 --events "$work/events.json" --seed 77 \
  --plugin-block-frames 4096 -o "$work/clamped.wav" --json > "$work/clamped.json"
cmp "$work/standalone-512.wav" "$work/clamped.wav"
python3 - "$work/clamped.json" <<'PY'
import json
import sys
report = json.load(open(sys.argv[1], encoding="utf-8"))
assert report["requested_block_frames"] == 4096
assert report["effective_block_frames"] == 512
assert report["manifest_limited_block_frames"] is True
assert report["process_call_count"] == 188
PY

reject_test() {
  local event_json=$1
  local label=$2
  printf '%s' "$event_json" > "$work/$label.json"
  if env FUNCTONE_PLUGIN_DIR="$store" "$binary" plugin test "$bundle" \
    --sample-rate 48000 --frames 96000 --events "$work/$label.json" \
    -o "$work/$label.wav" >"$work/$label.out" 2>"$work/$label.err"; then
    echo "invalid Event File unexpectedly succeeded: $label" >&2
    exit 1
  fi
  test ! -e "$work/$label.wav"
}
reject_test '{"events":[],"events":[]}' duplicate-root-key
reject_test '{"events":[{"absolute_frame":0,"absolute_frame":1,"sequence":0,"event_type":"strike","intensity":0.5}]}' duplicate-event-key
reject_test '{"events":[{"absolute_frame":0,"sequence":0,"event_type":"parameter_change"}]}' unsupported-event
reject_test '{"events":[{"absolute_frame":0,"sequence":0,"event_type":"strike","intensity":0.5,"other":1}]}' unknown-field
reject_test '{"events":[{"absolute_frame":0,"sequence":0,"event_type":"strike","intensity":null}]}' null-payload
reject_test '{"events":[{"absolute_frame":96000,"sequence":0,"event_type":"strike","intensity":0.5}]}' frame-outside-render

printf 'existing-output' > "$work/protected.wav"
if env FUNCTONE_PLUGIN_DIR="$store" "$binary" plugin test "$bundle" \
  --sample-rate 48000 --frames 96000 --plugin-fuel-per-call 1 \
  -o "$work/protected.wav" >"$work/protected.out" 2>"$work/protected.err"; then
  echo "Fuel-limited render unexpectedly succeeded" >&2
  exit 1
fi
test "$(cat "$work/protected.wav")" = existing-output
for budget_option in --plugin-fuel-per-note --plugin-fuel-total; do
  budget_output="$work/$(printf '%s' "$budget_option" | tr -cd 'a-z').wav"
  if env FUNCTONE_PLUGIN_DIR="$store" "$binary" plugin test "$bundle" \
    --sample-rate 48000 --frames 96000 --events "$work/events.json" \
    "$budget_option" 1 -o "$budget_output" >"$budget_output.out" 2>"$budget_output.err"; then
    echo "Fuel budget unexpectedly succeeded: $budget_option" >&2
    exit 1
  fi
  test ! -e "$budget_output"
done

for option in --frequency --velocity --fuel; do
  if env FUNCTONE_PLUGIN_DIR="$store" "$binary" plugin test "$bundle" \
    "$option" 440 --sample-rate 48000 --frames 256 -o "$work/wrong-v2-option.wav" \
    >"$work/wrong-v2-option.out" 2>"$work/wrong-v2-option.err"; then
    echo "v1-only option unexpectedly accepted for ABI v2: $option" >&2
    exit 1
  fi
done

effect_bundle="$repo_root/plugins/cy7c5a-audio-probe/bundle"
if env FUNCTONE_PLUGIN_DIR="$store" "$binary" plugin test "$effect_bundle" \
  --sample-rate 48000 --frames 256 -o "$work/effect.wav" \
  >"$work/effect.out" 2>"$work/effect.err"; then
  echo "ABI v2 Effect unexpectedly accepted by standalone Instrument test" >&2
  exit 1
fi
grep -q 'standalone test supports Instrument only' "$work/effect.err"

resonator_bundle="$work/resonator-bundle"
mkdir "$resonator_bundle"
cp "$module" "$resonator_bundle/module.wasm"
python3 - "$bundle/plugin.json" "$resonator_bundle/plugin.json" <<'PY'
import json
import sys
manifest = json.load(open(sys.argv[1], encoding="utf-8"))
manifest["kind"] = "resonator"
manifest["audio"]["inputs"] = [{
    "id": "input",
    "channel_count": 1,
    "channel_layout": "mono",
    "sample_format": "q4_28_planar_i32_le",
}]
with open(sys.argv[2], "w", encoding="utf-8") as output:
    json.dump(manifest, output, separators=(",", ":"))
PY
if env FUNCTONE_PLUGIN_DIR="$store" "$binary" plugin test "$resonator_bundle" \
  --sample-rate 48000 --frames 256 -o "$work/resonator.wav" \
  >"$work/resonator.out" 2>"$work/resonator.err"; then
  echo "ABI v2 Resonator unexpectedly accepted by standalone Instrument test" >&2
  exit 1
fi
grep -q 'standalone test supports Instrument only' "$work/resonator.err"

stereo_bundle="$work/stereo-bundle"
mkdir "$stereo_bundle"
cp "$module" "$stereo_bundle/module.wasm"
python3 - "$bundle/plugin.json" "$stereo_bundle/plugin.json" <<'PY'
import json
import sys
manifest = json.load(open(sys.argv[1], encoding="utf-8"))
manifest["audio"]["outputs"][0]["channel_count"] = 2
manifest["audio"]["outputs"][0]["channel_count"] = 2
manifest["audio"]["outputs"][0]["channel_layout"] = "stereo_lr"
with open(sys.argv[2], "w", encoding="utf-8") as output:
    json.dump(manifest, output, separators=(",", ":"))
PY
if env FUNCTONE_PLUGIN_DIR="$store" "$binary" plugin test "$stereo_bundle" \
  --sample-rate 48000 --frames 256 -o "$work/stereo.wav" \
  >"$work/stereo.out" 2>"$work/stereo.err"; then
  echo "Stereo ABI v2 Instrument unexpectedly accepted by the Mono standalone test" >&2
  exit 1
fi
grep -q 'requires an inputless mono Q4.28 Instrument' "$work/stereo.err"
test ! -e "$work/stereo.wav"

v1_bundle="$repo_root/plugins/test-sine/bundle"
if test -d "$v1_bundle"; then
  env FUNCTONE_PLUGIN_DIR="$store" "$binary" plugin test "$v1_bundle" \
    --sample-rate 48000 --frames 256 --frequency 440 --velocity 1 \
    --seed 4 -o "$work/v1.wav" --json > "$work/v1.json"
  python3 - "$work/v1.json" <<'PY'
import json
import sys
assert json.load(open(sys.argv[1], encoding="utf-8"))["frames"] == 256
PY
  if env FUNCTONE_PLUGIN_DIR="$store" "$binary" plugin test "$v1_bundle" \
    --sample-rate 48000 --frames 256 --frequency 440 --velocity 1 \
    --events "$work/events.json" -o "$work/v1-wrong-option.wav" \
    >"$work/v1-wrong-option.out" 2>"$work/v1-wrong-option.err"; then
    echo "ABI v2-only option unexpectedly accepted for ABI v1" >&2
    exit 1
  fi
  grep -q 'ABI v2-only plugin test option' "$work/v1-wrong-option.err"
fi

echo "CY7c.6b.2 standalone / Project v2 PCM24 equality, block scheduling, clamping, strict Events, Fuel and output protection passed"
