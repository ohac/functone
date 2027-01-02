#!/usr/bin/env bash
set -euo pipefail

repo_root=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d "${TMPDIR:-/tmp}/functone-aa2a.XXXXXX")
trap 'rm -rf "$work"' EXIT

CARGO_TARGET_DIR="$work/guest-target" sh "$repo_root/plugins/sine-instrument-v2/build.sh"
cargo build --locked --manifest-path "$repo_root/Cargo.toml" \
  -p functone-cli --features plugin-wasmtime
binary="$repo_root/target/debug/functone"
bundle="$repo_root/plugins/sine-instrument-v2/bundle"
store="$work/plugin-store"
module_hash=$(sha256sum "$bundle/sine-instrument-v2.wasm" | cut -d ' ' -f 1)
sed "s/@MODULE_SHA256@/$module_hash/g" \
  "$repo_root/examples/aa2a/sine-instrument-project-v3.json" > "$work/project.json"

inspect=$("$binary" plugin inspect "$bundle" --json)
printf '%s\n' "$inspect" | python3 -c '
import json,sys
m=json.load(sys.stdin)
assert m["manifest_version"] == 3 and m["abi_version"] == 2
assert m["kind"] == "instrument" and m["asset_requirements"] == []
assert m["audio"]["outputs"][0]["channel_layout"] == "mono"
'
FUNCTONE_PLUGIN_DIR="$store" "$binary" plugin install "$bundle"
FUNCTONE_PLUGIN_DIR="$store" "$binary" plugin verify org.functone.sine-instrument-v2 --json
FUNCTONE_PLUGIN_DIR="$store" "$binary" project validate "$work/project.json" --json \
  > "$work/validate.json"
python3 - "$work/validate.json" <<'PY'
import json, sys
r=json.load(open(sys.argv[1], encoding="utf-8"))
assert r["guest_dsp_executed"] is False
PY

export FUNCTONE_PLUGIN_DIR="$store"
"$binary" project render "$work/project.json" -o "$work/full.wav" --format pcm24 --json \
  > "$work/full.json"
"$binary" project render "$work/project.json" -o "$work/repeat.wav" --format pcm24
cmp "$work/full.wav" "$work/repeat.wav"
"$binary" project render "$work/project.json" --node sine --port audio \
  -o "$work/node.wav" --format pcm24
cmp "$work/full.wav" "$work/node.wav"
"$binary" stems render "$work/project.json" --output-dir "$work/stems" --format pcm24
cmp "$work/full.wav" "$work/stems/sine.wav"
"$binary" project render "$work/project.json" --range 1000f:9000f \
  -o "$work/range.wav" --format pcm24
"$binary" project render "$work/project.json" -o "$work/pcm16.wav" --format pcm16

"$binary" project render "$work/project.json" -o "$work/diagnostics.wav" \
  --format pcm24 --plugin-diagnostics --json > "$work/diagnostics.json"
cmp "$work/full.wav" "$work/diagnostics.wav"
python3 - "$work/full.json" "$work/diagnostics.json" <<'PY'
import json, sys
plain=json.load(open(sys.argv[1], encoding="utf-8"))
diag=json.load(open(sys.argv[2], encoding="utf-8"))
assert plain["fuel"]["total_consumed"] == diag["fuel"]["total_consumed"]
assert plain["process_calls"] == diag["process_calls"]
assert diag["instrument_fuel"][0]["diagnostics"] is not None
PY

python3 - "$work/project.json" "$work/seed-78.json" <<'PY'
import json, sys
p=json.load(open(sys.argv[1], encoding="utf-8"))
next(n for n in p["nodes"] if n["type"] == "plugin_instrument")["seed"]=78
json.dump(p, open(sys.argv[2], "w", encoding="utf-8"), separators=(",", ":"))
PY
"$binary" project render "$work/seed-78.json" -o "$work/seed-78.wav" --format pcm24
if cmp -s "$work/full.wav" "$work/seed-78.wav"; then
  echo "changing the instance seed did not change initial phase" >&2
  exit 1
fi

for block in 256 512 1024 2048 4096; do
  "$binary" project render "$work/project.json" --plugin-block-frames "$block" \
    -o "$work/block-$block.wav" --format pcm24 --json > "$work/block-$block.json"
  cmp "$work/full.wav" "$work/block-$block.wav"
  python3 - "$work/block-$block.json" "$block" <<'PY'
import json, sys
r=json.load(open(sys.argv[1], encoding="utf-8"))
block=int(sys.argv[2])
assert r["effective_plugin_block_frames"] == block
assert r["process_calls"] == (r["render_frames"] + block - 1) // block
PY
done

# Note Off of the first same-pitch voice must leave the independently seeded
# second voice unchanged. Compare its tail to a project containing only that
# second voice.
python3 - "$work/project.json" "$work/second-only.json" <<'PY'
import json, sys
p=json.load(open(sys.argv[1], encoding="utf-8"))
events=p["nodes"][0]["events"]
p["nodes"][0]["events"]=[e for e in events if e.get("note_id") == 102]
json.dump(p, open(sys.argv[2], "w", encoding="utf-8"), separators=(",", ":"))
PY
"$binary" project render "$work/second-only.json" -o "$work/second-only.wav" --format pcm24
python3 - "$work/full.wav" "$work/second-only.wav" <<'PY'
import sys, wave
def pcm(path):
    with wave.open(path, "rb") as w:
        return w.readframes(w.getnframes())
with wave.open(sys.argv[1], "rb") as w:
    w.setpos(12000)
    tail=w.readframes(24000-12000)
with wave.open(sys.argv[2], "rb") as w:
    w.setpos(12000)
    expected=w.readframes(24000-12000)
assert tail == expected
assert pcm(sys.argv[1]) != pcm(sys.argv[2])
PY

# The Host permits 33 unique active IDs; the Guest owns and rejects its
# 32-voice ceiling. Atomic output publication must keep an existing file.
python3 - "$work/project.json" "$work/polyphony-overflow.json" <<'PY'
import json, sys
p=json.load(open(sys.argv[1], encoding="utf-8"))
p["settings"]["output_frames"]=4096
p["nodes"][0]["events"]=[{
  "absolute_frame":0,"sequence":i,"event_type":"note_on","note_id":i+1,
  "frequency_hz":220.0+i,"velocity":0.5
} for i in range(33)]
json.dump(p, open(sys.argv[2], "w", encoding="utf-8"), separators=(",", ":"))
PY
printf 'preserve-existing-output' > "$work/protected.wav"
if "$binary" project render "$work/polyphony-overflow.json" \
  -o "$work/protected.wav" --format pcm24; then
  echo "32-voice overflow unexpectedly rendered" >&2
  exit 1
fi
test "$(cat "$work/protected.wav")" = 'preserve-existing-output'

python3 - "$work/full.json" "$work/full.wav" "$work/range.wav" <<'PY'
import hashlib, json, sys, wave
summary=json.load(open(sys.argv[1], encoding="utf-8"))
with wave.open(sys.argv[2], "rb") as full, wave.open(sys.argv[3], "rb") as exact:
    assert full.getnchannels() == exact.getnchannels() == 1
    assert full.getsampwidth() == exact.getsampwidth() == 3
    full.setpos(1000)
    assert full.readframes(8000) == exact.readframes(8000)
with wave.open(sys.argv[2], "rb") as wav:
    assert wav.getnchannels() == 1 and wav.getsampwidth() == 3
    pcm=wav.readframes(wav.getnframes())
def decode24(data):
    values=[]
    for i in range(0,len(data),3):
        value=int.from_bytes(data[i:i+3],"little",signed=False)
        if value & 0x800000: value -= 1 << 24
        values.append(value / float(1 << 23))
    return values
samples=decode24(pcm)
assert all(value == 0 for value in samples[30000:36000])
assert max(abs(value) for value in samples[40000:44000]) > 0.99
crossings=sum(a < 0 <= b for a,b in zip(samples[:4799],samples[1:4800]))
measured_hz=crossings * 48000 / 4800
assert abs(measured_hz - 440.0) < 12.0, measured_hz
print("AA2a render SHA-256:", hashlib.sha256(open(sys.argv[2], "rb").read()).hexdigest())
print("AA2a process calls:", summary["process_calls"])
print("AA2a first-note zero-crossing frequency Hz:", measured_hz)
print("AA2a project Fuel total:", summary["fuel"]["total_consumed"])
print("AA2a instrument Fuel buckets:", {
    key: summary["instrument_fuel"][0][key]
    for key in ("total_consumed", "create_fuel", "process_fuel", "reset_fuel",
                "destroy_fuel", "allocation_fuel", "other_fuel")
})
print("AA2a Manifest Guest memory reservation bytes:", summary["guest_memory_reservation_bytes"])
PY
