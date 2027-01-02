#!/usr/bin/env bash
set -euo pipefail

repo_root=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d "${TMPDIR:-/tmp}/functone-aa2b.XXXXXX")
trap 'rm -rf "$work"' EXIT

CARGO_TARGET_DIR="$work/guest-target" sh "$repo_root/plugins/parameter-sine-v2/build.sh"
cargo build --locked --manifest-path "$repo_root/Cargo.toml" \
  -p functone-cli --features plugin-wasmtime
binary="$repo_root/target/debug/functone"
bundle="$repo_root/plugins/parameter-sine-v2/bundle"
store="$work/plugin-store"
module_hash=$(sha256sum "$bundle/parameter-sine-v2.wasm" | cut -d ' ' -f 1)
sed "s/@MODULE_SHA256@/$module_hash/g" \
  "$repo_root/examples/aa2b/parameter-sine-project-v3.json" > "$work/project.json"

inspect=$("$binary" plugin inspect "$bundle" --json)
printf '%s\n' "$inspect" | python3 -c '
import json,sys
m=json.load(sys.stdin)
assert m["manifest_version"] == 3 and m["abi_version"] == 2
assert m["plugin_id"] == "org.functone.parameter-sine-v2"
assert m["kind"] == "instrument" and m["asset_requirements"] == []
assert m["audio"]["outputs"][0]["channel_layout"] == "mono"
p={v["id"]:v for v in m["parameters"]}
assert p["partial_count"]["required"] and (p["partial_count"]["minimum"],p["partial_count"]["maximum"]) == (1,2)
assert p["brightness"]["default"] == 0.5
assert p["include_second"]["default"] is True
assert p["style"]["allowed_values"] == ["bright","warm"]
'
FUNCTONE_PLUGIN_DIR="$store" "$binary" plugin install "$bundle"
FUNCTONE_PLUGIN_DIR="$store" "$binary" plugin verify org.functone.parameter-sine-v2 --json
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
"$binary" project render "$work/project.json" --node parameter-sine --port audio \
  -o "$work/node.wav" --format pcm24
cmp "$work/full.wav" "$work/node.wav"
"$binary" stems render "$work/project.json" --output-dir "$work/stems" --format pcm24
cmp "$work/full.wav" "$work/stems/parameter-sine.wav"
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
python3 "$repo_root/scripts/measure-aa2b-parameter-sine.py" \
  "$binary" "$store" "$work/project.json" "$work/spectrum" > "$work/acoustics.json"

# Reset clears active voices but keeps the Create-time parameter selection.
python3 - "$work/project.json" "$work/after-reset-only.json" <<'PY'
import json,sys
p=json.load(open(sys.argv[1],encoding="utf-8"))
next(n for n in p["nodes"] if n["type"]=="event_producer")["events"]=[
 {"absolute_frame":36000,"sequence":0,"event_type":"reset"},
 {"absolute_frame":36000,"sequence":1,"event_type":"note_on","note_id":203,"frequency_hz":375.0,"velocity":0.5},
 {"absolute_frame":47999,"sequence":0,"event_type":"note_off","note_id":203}]
json.dump(p,open(sys.argv[2],"w",encoding="utf-8"),separators=(",",":"))
PY
"$binary" project render "$work/after-reset-only.json" -o "$work/after-reset-only.wav" --format pcm24
python3 - "$work/full.wav" "$work/after-reset-only.wav" <<'PY'
import sys,wave
with wave.open(sys.argv[1],"rb") as a, wave.open(sys.argv[2],"rb") as b:
    a.setpos(36000); b.setpos(36000)
    assert a.readframes(12000) == b.readframes(12000)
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

# Defaults, explicit values and input field order are semantically identical.
python3 - "$work/project.json" "$work/explicit-defaults.json" "$work/reordered.json" <<'PY'
import json, sys
p=json.load(open(sys.argv[1],encoding="utf-8"))
n=next(n for n in p["nodes"] if n["type"]=="plugin_instrument")
n["parameters"]=[{"id":"partial_count","value":2},{"id":"brightness","value":0.5},
                  {"id":"include_second","value":True},{"id":"style","value":"bright"}]
json.dump(p,open(sys.argv[2],"w",encoding="utf-8"),separators=(",",":"))
q=json.loads(json.dumps(p)); q["nodes"][1]["parameters"].reverse()
json.dump(q,open(sys.argv[3],"w",encoding="utf-8"),separators=(",",":"))
PY
"$binary" project render "$work/explicit-defaults.json" -o "$work/explicit-defaults.wav" --format pcm24
"$binary" project render "$work/reordered.json" -o "$work/reordered.wav" --format pcm24
cmp "$work/full.wav" "$work/explicit-defaults.wav"
cmp "$work/explicit-defaults.wav" "$work/reordered.wav"

# Every bad value must fail validation before any Guest DSP or output publish.
python3 - "$work/project.json" "$work/invalids" <<'PY'
import copy,json,os,sys
p=json.load(open(sys.argv[1],encoding="utf-8")); os.mkdir(sys.argv[2])
cases={"missing_required":[],"range":[{"id":"partial_count","value":3}],
       "wrong_type":[{"id":"partial_count","value":2.0}],
       "unknown":[{"id":"partial_count","value":2},{"id":"nope","value":1}],
       "allowed_values":[{"id":"partial_count","value":2},{"id":"style","value":"dark"}],
       "string_length":[{"id":"partial_count","value":2},{"id":"style","value":"x"*17}]}
for name,params in cases.items():
    q=copy.deepcopy(p); next(n for n in q["nodes"] if n["type"]=="plugin_instrument")["parameters"]=params
    json.dump(q,open(os.path.join(sys.argv[2],name+".json"),"w",encoding="utf-8"),separators=(",",":"))
PY
for project in "$work"/invalids/*.json; do
  if "$binary" project validate "$project" --json > "$work/invalid.json"; then
    echo "invalid parameter Project was accepted: $project" >&2; exit 1
  fi
  python3 - "$work/invalid.json" <<'PY'
import json,sys
r=json.load(open(sys.argv[1],encoding="utf-8")); assert r.get("status") == "error"
assert r.get("guest_dsp_executed") in (None,False)
PY
done
python3 - "$work/project.json" "$work/invalids/nonfinite.json" <<'PY'
import json,sys
p=json.load(open(sys.argv[1],encoding="utf-8")); n=next(n for n in p["nodes"] if n["type"]=="plugin_instrument")
n["parameters"]=[{"id":"partial_count","value":2},{"id":"brightness","value":float("nan")}]
json.dump(p,open(sys.argv[2],"w",encoding="utf-8"),allow_nan=True,separators=(",",":"))
PY
if "$binary" project validate "$work/invalids/nonfinite.json" --json > "$work/nonfinite.json"; then
  echo "non-finite Project parameter was accepted" >&2; exit 1
fi

cp -R "$bundle" "$work/invalid-manifest"
python3 - "$work/invalid-manifest/plugin.json" <<'PY'
import json,sys
p=json.load(open(sys.argv[1],encoding="utf-8")); style=next(x for x in p["parameters"] if x["id"]=="style")
style["allowed_values"]=["warm"]
json.dump(p,open(sys.argv[1],"w",encoding="utf-8"),separators=(",",":"))
PY
if "$binary" plugin inspect "$work/invalid-manifest" --json > "$work/invalid-manifest.json"; then
  echo "Manifest default outside allowed_values was accepted" >&2; exit 1
fi

# Note Off of the first same-pitch voice must leave the independently seeded
# second voice unchanged. Compare its tail to a project containing only that
# second voice.
python3 - "$work/project.json" "$work/second-only.json" <<'PY'
import json, sys
p=json.load(open(sys.argv[1], encoding="utf-8"))
events=p["nodes"][0]["events"]
p["nodes"][0]["events"]=[e for e in events if e.get("note_id") == 202]
json.dump(p, open(sys.argv[2], "w", encoding="utf-8"), separators=(",", ":"))
PY
"$binary" project render "$work/second-only.json" -o "$work/second-only.wav" --format pcm24
python3 - "$work/full.wav" "$work/second-only.wav" <<'PY'
import sys, wave
def pcm(path):
    with wave.open(path, "rb") as w:
        return w.readframes(w.getnframes())
with wave.open(sys.argv[1], "rb") as w:
    w.setpos(24000)
    tail=w.readframes(30000-24000)
with wave.open(sys.argv[2], "rb") as w:
    w.setpos(24000)
    expected=w.readframes(30000-24000)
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
assert max(abs(value) for value in samples[40000:44000]) < 0.46
crossings=sum(a < 0 <= b for a,b in zip(samples[:4799],samples[1:4800]))
measured_hz=crossings * 48000 / 4800
assert abs(measured_hz - 375.0) < 12.0, measured_hz
print("AA2b render SHA-256:", hashlib.sha256(open(sys.argv[2], "rb").read()).hexdigest())
print("AA2b process calls:", summary["process_calls"])
print("AA2b first-note zero-crossing frequency Hz:", measured_hz)
print("AA2b project Fuel total:", summary["fuel"]["total_consumed"])
print("AA2b instrument Fuel buckets:", {
    key: summary["instrument_fuel"][0][key]
    for key in ("total_consumed", "create_fuel", "process_fuel", "reset_fuel",
                "destroy_fuel", "allocation_fuel", "other_fuel")
})
print("AA2b Manifest Guest memory reservation bytes:", summary["guest_memory_reservation_bytes"])
PY
cat "$work/acoustics.json"
python3 - "$work/full.json" "$work" <<'PY'
import glob,json,os,sys
for path in sorted(glob.glob(os.path.join(sys.argv[2],"block-*.json")),key=lambda p:int(os.path.basename(p).split("-")[1].split(".")[0])):
    r=json.load(open(path,encoding="utf-8"))
    print("AA2b block:",r["effective_plugin_block_frames"],"calls:",r["process_calls"],"WAV:",r["wav_sha256"])
PY
printf 'AA2b Bundle Manifest file SHA-256: '
sha256sum "$bundle/plugin.json" | cut -d ' ' -f 1
echo "AA2b parameter-sine integration passed"
