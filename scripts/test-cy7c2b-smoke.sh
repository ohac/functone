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
{"manifest_version":3,"plugin_id":"org.functone.cy7c1.resonator","plugin_version":"0.2.0","abi_version":2,"module":"module.wasm","sha256":"$module_hash","kind":"instrument","events":["note_on","note_off","strike","choke","reset","all_notes_off"],"audio":{"inputs":[],"outputs":[{"id":"audio","channel_count":1,"channel_layout":"mono","sample_format":"q4_28_planar_i32_le"}]},"parameters":[],"queries":[],"resources":{"guest_memory_bytes":16777216,"max_block_frames":4096,"max_events_per_block":1024,"max_assets_bytes":0},"data_assets":[]}
MANIFEST
sed "s/@MODULE_SHA256@/$module_hash/g" \
  "$repo_root/examples/cy7c2b/stateful_resonator_project_v3.json" > "$work/project.json"

binary="$repo_root/target/debug/functone"
store="$work/plugin-store"
validation_report=$(env FUNCTONE_PLUGIN_DIR="$store" "$binary" project validate "$work/project.json" \
  --plugin-bundle "org.functone.cy7c1.resonator=$bundle" --plugin-block-frames 1024 --json)
printf '%s\n' "$validation_report" | python3 -c 'import json,sys; r=json.load(sys.stdin); assert r["guest_dsp_executed"] is False; assert r["requested_plugin_block_frames"] == 1024; assert r["effective_plugin_block_frames"] == 1024; assert r["process_calls_estimate"] == 94'
diagnostic_validation_report=$(env FUNCTONE_PLUGIN_DIR="$store" "$binary" project validate "$work/project.json" \
  --plugin-bundle "org.functone.cy7c1.resonator=$bundle" --plugin-block-frames 1024 --plugin-diagnostics)
printf '%s\n' "$diagnostic_validation_report" | python3 -c 'import json,sys; r=json.load(sys.stdin); assert r["guest_dsp_executed"] is False; assert r["plugin_diagnostics_requested"] is True; assert r["plugin_dsp_diagnostics_collected"] is False, r'

env FUNCTONE_PLUGIN_DIR="$store" "$binary" project render "$work/project.json" \
  --plugin-bundle "org.functone.cy7c1.resonator=$bundle" -o "$work/full.wav" --json
env FUNCTONE_PLUGIN_DIR="$store" "$binary" project render "$work/project.json" \
  --plugin-bundle "org.functone.cy7c1.resonator=$bundle" -o "$work/repeat.wav" --json
cmp "$work/full.wav" "$work/repeat.wav"
diagnostics_report=$(env FUNCTONE_PLUGIN_DIR="$store" "$binary" project render "$work/project.json" \
  --plugin-bundle "org.functone.cy7c1.resonator=$bundle" --plugin-diagnostics \
  --plugin-block-frames 1024 -o "$work/diagnostics.wav")
printf '%s\n' "$diagnostics_report" | python3 -c 'import json,sys; r=json.load(sys.stdin); f=r["fuel"]; d=f["diagnostics"]; assert d["successful_process_calls"] == r["process_calls"], (d,r); assert d["process_attempts"] == d["successful_process_calls"] + d["failed_process_calls"], d; assert len(d["process_fuel_histogram"]) == 65, d; assert sum(d["process_fuel_histogram"]) == d["successful_process_calls"], d; assert d["process_fuel_total"] == f["process_fuel"], (d,f); assert sum(f[k] for k in ("create_fuel","process_fuel","reset_fuel","destroy_fuel","allocation_fuel","other_fuel")) == f["total_consumed"], f; nodes=r["instrument_fuel"]; assert sum(n["total_consumed"] for n in nodes) == f["total_consumed"], (nodes,f); assert sum(n["process_fuel"] for n in nodes) == f["process_fuel"], (nodes,f); assert sum(n["instance_count"] for n in nodes) == r["instance_count"], (nodes,r); assert sum(n["diagnostics"]["successful_process_calls"] for n in nodes) == d["successful_process_calls"], nodes; assert [sum(n["diagnostics"]["process_fuel_histogram"][i] for n in nodes) for i in range(65)] == d["process_fuel_histogram"], nodes; assert sum(n["diagnostics"]["processed_frames"] for n in nodes) == d["processed_frames"], nodes; assert all(sum(n["diagnostics"]["process_fuel_histogram"]) == n["process_call_count"] == n["diagnostics"]["successful_process_calls"] and n["diagnostics"]["process_fuel_total"] == n["process_fuel"] and n["diagnostics"]["process_attempts"] == n["diagnostics"]["successful_process_calls"] + n["diagnostics"]["failed_process_calls"] for n in nodes), nodes; assert d["processed_frames"] >= r["render_frames"], d; assert d["process_fuel_median"] is not None; assert d["process_fuel_p95"] is not None; assert d["process_fuel_p99"] is not None; assert d["project_peak_aggregate_linear_memory_bytes"] > 0, d'
printf '%s\n' "$diagnostics_report" | python3 -c 'import json,sys; d=json.load(sys.stdin)["fuel"]["diagnostics"]; assert isinstance(d["process_fuel_min"], int) and isinstance(d["process_fuel_max"], int); assert d["process_fuel_min"] <= d["process_fuel_max"]'
cmp "$work/full.wav" "$work/diagnostics.wav"
small_block_bundle="$work/small-block-bundle"
mkdir "$small_block_bundle"
cp "$bundle/module.wasm" "$small_block_bundle/module.wasm"
sed 's/"max_block_frames": *4096/"max_block_frames": 512/' \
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

# CY7c5b connects an Instrument output to the tracked synthetic mono Effect.
# The Effect Bundle is explicit and its Manifest/Module identity is verified by
# the same Production Host path used for ordinary Project v3 rendering.
audio_bundle="$repo_root/plugins/cy7c5a-audio-probe/bundle"
audio_id=org.functone.cy7c5a.audio-probe
python3 - "$work/project.json" "$work/audio-project.json" <<'PY'
import json
import sys

with open(sys.argv[1], encoding="utf-8") as f:
    project = json.load(f)
project["nodes"].append({
    "type": "plugin_audio",
    "id": "feedback",
    "plugin_id": "org.functone.cy7c5a.audio-probe",
    "plugin_version": "0.2.0",
    "module_sha256": "9a27894ef6f7a83c43bfc54d92b3b724ea463a2fd5b6f98eda721bc4adc0fc1b",
    "seed": 17,
    "parameters": [],
})
project["nodes"].append({
    "type": "plugin_audio",
    "id": "feedback-2",
    "plugin_id": "org.functone.cy7c5a.audio-probe",
    "plugin_version": "0.2.0",
    "module_sha256": "9a27894ef6f7a83c43bfc54d92b3b724ea463a2fd5b6f98eda721bc4adc0fc1b",
    "seed": 18,
    "parameters": [],
})
project["audio_connections"] = [{
    "source_node": "resonator",
    "source_port": "audio",
    "target_node": "feedback",
    "target_port": "input",
}, {
    "source_node": "feedback",
    "source_port": "output",
    "target_node": "feedback-2",
    "target_port": "input",
}]
project["outputs"][0]["nodes"] = ["feedback-2"]
with open(sys.argv[2], "w", encoding="utf-8") as f:
    json.dump(project, f, separators=(",", ":"))
PY
env FUNCTONE_PLUGIN_DIR="$store" "$binary" project validate "$work/audio-project.json" \
  --plugin-bundle "org.functone.cy7c1.resonator=$bundle" \
  --plugin-bundle "$audio_id=$audio_bundle" --json
env FUNCTONE_PLUGIN_DIR="$store" "$binary" project render "$work/audio-project.json" \
  --plugin-bundle "org.functone.cy7c1.resonator=$bundle" \
  --plugin-bundle "$audio_id=$audio_bundle" -o "$work/audio-full.wav" --json
env FUNCTONE_PLUGIN_DIR="$store" "$binary" project render "$work/audio-project.json" \
  --plugin-bundle "org.functone.cy7c1.resonator=$bundle" \
  --plugin-bundle "$audio_id=$audio_bundle" -o "$work/audio-repeat.wav" --json
cmp "$work/audio-full.wav" "$work/audio-repeat.wav"
env FUNCTONE_PLUGIN_DIR="$store" "$binary" project render "$work/audio-project.json" \
  --plugin-bundle "org.functone.cy7c1.resonator=$bundle" \
  --plugin-bundle "$audio_id=$audio_bundle" --range 5000f:85000f -o "$work/audio-range.wav"
env FUNCTONE_PLUGIN_DIR="$store" "$binary" project render "$work/audio-project.json" \
  --plugin-bundle "org.functone.cy7c1.resonator=$bundle" \
  --plugin-bundle "$audio_id=$audio_bundle" --node feedback-2 --port output -o "$work/audio-node.wav"
cmp "$work/audio-full.wav" "$work/audio-node.wav"
env FUNCTONE_PLUGIN_DIR="$store" "$binary" stems render "$work/audio-project.json" \
  --plugin-bundle "org.functone.cy7c1.resonator=$bundle" \
  --plugin-bundle "$audio_id=$audio_bundle" --output-dir "$work/audio-stems" --json
cmp "$work/audio-full.wav" "$work/audio-stems/feedback-2.wav"
printf 'keep-audio-output' > "$work/audio-protected.wav"
if env FUNCTONE_PLUGIN_DIR="$store" "$binary" project render "$work/audio-project.json" \
  --plugin-bundle "org.functone.cy7c1.resonator=$bundle" \
  --plugin-bundle "$audio_id=$audio_bundle" --plugin-fuel-per-call 1 \
  -o "$work/audio-protected.wav"; then
  echo "unexpectedly rendered an Audio Plugin with exhausted Fuel" >&2
  exit 1
fi
test "$(cat "$work/audio-protected.wav")" = "keep-audio-output"
python3 - "$work/audio-full.wav" "$work/audio-range.wav" "$work/full.wav" "$work/audio-stems/resonator.wav" <<'PY'
import sys
import wave

with wave.open(sys.argv[1], "rb") as full, wave.open(sys.argv[2], "rb") as exact:
    full_bytes = full.readframes(full.getnframes())
    exact_bytes = exact.readframes(exact.getnframes())
    width = full.getsampwidth()
    assert exact_bytes == full_bytes[5000 * width:85000 * width]
with wave.open(sys.argv[3], "rb") as source, wave.open(sys.argv[4], "rb") as stem:
    assert source.readframes(source.getnframes()) == stem.readframes(stem.getnframes())
with wave.open(sys.argv[1], "rb") as effected, wave.open(sys.argv[3], "rb") as source:
    assert effected.readframes(effected.getnframes()) != source.readframes(source.getnframes())
print("Audio Effect Full/repeat, Exact Range, Node Output, and upstream Stem checks passed")
PY

env FUNCTONE_PLUGIN_DIR="$store" "$binary" plugin install "$bundle"
env FUNCTONE_PLUGIN_DIR="$store" "$binary" project render "$work/project.json" \
  -o "$work/installed.wav" --json
cmp "$work/full.wav" "$work/installed.wav"

# Authorization failure and Fuel exhaustion must not publish or overwrite WAVs.
sed 's/@MODULE_SHA256@/0000000000000000000000000000000000000000000000000000000000000000/g' \
  "$repo_root/examples/cy7c2b/stateful_resonator_project_v3.json" > "$work/bad-hash.json"
printf 'keep-this-output' > "$work/protected.wav"
if env FUNCTONE_PLUGIN_DIR="$store" "$binary" project render "$work/bad-hash.json" \
  --plugin-bundle "org.functone.cy7c1.resonator=$bundle" -o "$work/protected.wav"; then
  echo "unexpectedly accepted a mismatched Module hash" >&2
  exit 1
fi
test "$(cat "$work/protected.wav")" = "keep-this-output"
for budget_option in --plugin-fuel-per-note --plugin-fuel-total; do
  printf 'keep-this-output' > "$work/protected.wav"
  if budget_report=$(env FUNCTONE_PLUGIN_DIR="$store" "$binary" project render "$work/project.json" \
    --plugin-bundle "org.functone.cy7c1.resonator=$bundle" "$budget_option" 1 \
    -o "$work/protected.wav" --json); then
    echo "unexpectedly rendered with exhausted cumulative Fuel budget $budget_option" >&2
    exit 1
  fi
  expected_kind=per_instrument
  if [[ "$budget_option" == --plugin-fuel-total ]]; then expected_kind=per_project; fi
  printf '%s\n' "$budget_report" | python3 -c 'import json,sys; r=json.load(sys.stdin); d=r["fuel_diagnostic"]; assert r["code"] == "plugin_fuel_exhausted", r; assert d["budget_kind"] == sys.argv[1], d; assert d["node_id"] == "resonator", d' "$expected_kind"
  test "$(cat "$work/protected.wav")" = "keep-this-output"
done
if fuel_report=$(env FUNCTONE_PLUGIN_DIR="$store" "$binary" project render "$work/project.json" \
  --plugin-bundle "org.functone.cy7c1.resonator=$bundle" \
  --plugin-fuel-per-call 1 -o "$work/protected.wav" --json); then
  echo "unexpectedly rendered with an exhausted Fuel budget" >&2
  exit 1
fi
printf '%s\n' "$fuel_report" | python3 -c 'import json,sys; r=json.load(sys.stdin); d=r["fuel_diagnostic"]; assert r["code"] == "plugin_fuel_exhausted", r; assert d["plugin_id"] == "org.functone.cy7c1.resonator", d; assert d["node_id"] == "resonator", d; assert d["stage"] == "abi_version", d; assert d["budget_kind"] == "per_call", d; assert d["configured_fuel_per_call"] == 1, d; assert "process_block_start_frame" not in d, d'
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

# Fan-out sends one source block to two independent Effect Instances. The
# selected Output explicitly sums both final Nodes; the shared Instrument must
# still be scheduled once per block rather than once per outgoing edge.
python3 - "$work/audio-project.json" "$work/fanout-project.json" <<'PY'
import json
import sys

with open(sys.argv[1], encoding="utf-8") as f:
    project = json.load(f)
project["nodes"] = [node for node in project["nodes"] if node.get("id") != "feedback-2"]
project["nodes"].append({
    "type": "plugin_audio",
    "id": "feedback-side",
    "plugin_id": "org.functone.cy7c5a.audio-probe",
    "plugin_version": "0.2.0",
    "module_sha256": "9a27894ef6f7a83c43bfc54d92b3b724ea463a2fd5b6f98eda721bc4adc0fc1b",
    "seed": 19,
    "parameters": [],
})
project["audio_connections"] = [
    {"source_node": "resonator", "source_port": "audio",
     "target_node": "feedback", "target_port": "input"},
    {"source_node": "resonator", "source_port": "audio",
     "target_node": "feedback-side", "target_port": "input"},
]
project["outputs"][0]["nodes"] = ["feedback", "feedback-side"]
with open(sys.argv[2], "w", encoding="utf-8") as f:
    json.dump(project, f, separators=(",", ":"))
PY
fanout_report=$(env FUNCTONE_PLUGIN_DIR="$store" "$binary" project render \
  "$work/fanout-project.json" \
  --plugin-bundle "org.functone.cy7c1.resonator=$bundle" \
  --plugin-bundle "$audio_id=$audio_bundle" -o "$work/fanout.wav" --json)
printf '%s\n' "$fanout_report" | python3 -c 'import json,sys; r=json.load(sys.stdin); assert r["process_calls"] == 72, r; assert r["instance_count"] == 3, r'
env FUNCTONE_PLUGIN_DIR="$store" "$binary" project render \
  "$work/fanout-project.json" \
  --plugin-bundle "org.functone.cy7c1.resonator=$bundle" \
  --plugin-bundle "$audio_id=$audio_bundle" -o "$work/fanout-repeat.wav" --json >/dev/null
cmp "$work/fanout.wav" "$work/fanout-repeat.wav"
env FUNCTONE_PLUGIN_DIR="$store" "$binary" project render \
  "$work/fanout-project.json" \
  --plugin-bundle "org.functone.cy7c1.resonator=$bundle" \
  --plugin-bundle "$audio_id=$audio_bundle" --range 5000f:85000f \
  -o "$work/fanout-range.wav"
env FUNCTONE_PLUGIN_DIR="$store" "$binary" project render \
  "$work/fanout-project.json" --plugin-bundle "org.functone.cy7c1.resonator=$bundle" \
  --plugin-bundle "$audio_id=$audio_bundle" --node feedback --port output \
  -o "$work/fanout-feedback-node.wav"
env FUNCTONE_PLUGIN_DIR="$store" "$binary" project render \
  "$work/fanout-project.json" --plugin-bundle "org.functone.cy7c1.resonator=$bundle" \
  --plugin-bundle "$audio_id=$audio_bundle" --node feedback-side --port output \
  -o "$work/fanout-side-node.wav"
env FUNCTONE_PLUGIN_DIR="$store" "$binary" stems render \
  "$work/fanout-project.json" --plugin-bundle "org.functone.cy7c1.resonator=$bundle" \
  --plugin-bundle "$audio_id=$audio_bundle" --output-dir "$work/fanout-stems" >/dev/null
cmp "$work/fanout-feedback-node.wav" "$work/fanout-stems/feedback.wav"
cmp "$work/fanout-side-node.wav" "$work/fanout-stems/feedback-side.wav"
for block in 256 512 1024 2048 4096; do
  report=$(env FUNCTONE_PLUGIN_DIR="$store" "$binary" project render \
    "$work/fanout-project.json" \
    --plugin-bundle "org.functone.cy7c1.resonator=$bundle" \
    --plugin-bundle "$audio_id=$audio_bundle" --plugin-block-frames "$block" \
    -o "$work/fanout-block-$block.wav" --json)
  printf '%s\n' "$report" | python3 -c 'import json,sys; r=json.load(sys.stdin); b=int(sys.argv[1]); assert r["requested_plugin_block_frames"] == b, r; assert r["effective_plugin_block_frames"] == b, r; assert r["manifest_limited_plugin_block_frames"] is False, r; assert r["process_calls"] == (r["render_frames"] + b - 1) // b * 3, r' "$block"
  cmp "$work/fanout.wav" "$work/fanout-block-$block.wav"
done

# Record an actual Fuel/host-time matrix for tracked synthetic workloads. The
# Instrument is a single stateful resonator, so dense strikes exercise event
# and state cost but are not mislabeled as polyphony.
python3 - "$work/fanout-project.json" "$work/fuel-workloads" <<'PY'
import copy
import json
import sys

with open(sys.argv[1], encoding="utf-8") as f:
    base = json.load(f)
out = sys.argv[2]
silence = copy.deepcopy(base)
for node in silence["nodes"]:
    if node["type"] == "event_producer":
        node["events"] = []
with open(f"{out}-silence.json", "w", encoding="utf-8") as f:
    json.dump(silence, f, separators=(",", ":"))

dense = copy.deepcopy(base)
producer = next(n for n in dense["nodes"] if n["id"] == "strikes")
producer["events"] = [
    {"absolute_frame": frame, "sequence": frame // 256,
     "event_type": "strike", "intensity": 0.35 + (frame // 256 % 4) * 0.1}
    for frame in range(0, 96_000, 256)
]
with open(f"{out}-dense.json", "w", encoding="utf-8") as f:
    json.dump(dense, f, separators=(",", ":"))

long = copy.deepcopy(base)
long["settings"]["output_frames"] = 960_000
producer = next(n for n in long["nodes"] if n["id"] == "strikes")
producer["events"] = [
    {"absolute_frame": frame, "sequence": index,
     "event_type": "strike", "intensity": 0.6}
    for index, frame in enumerate(range(0, 960_000, 48_000))
]
with open(f"{out}-long.json", "w", encoding="utf-8") as f:
    json.dump(long, f, separators=(",", ":"))
PY
for workload in silence repeated-strike dense-event effect-chain long-duration; do
  case "$workload" in
    silence) workload_project="$work/fuel-workloads-silence.json" ;;
    repeated-strike) workload_project="$work/fanout-project.json" ;;
    dense-event) workload_project="$work/fuel-workloads-dense.json" ;;
    effect-chain) workload_project="$work/audio-project.json" ;;
    long-duration) workload_project="$work/fuel-workloads-long.json" ;;
  esac
  for block in 256 512 1024 2048 4096; do
    report=$(env FUNCTONE_PLUGIN_DIR="$store" "$binary" project render \
      "$workload_project" \
      --plugin-bundle "org.functone.cy7c1.resonator=$bundle" \
      --plugin-bundle "$audio_id=$audio_bundle" --plugin-block-frames "$block" \
      -o "$work/fuel-$workload-$block.wav" --json)
    sha=$(sha256sum "$work/fuel-$workload-$block.wav" | cut -d ' ' -f 1)
    printf '%s\n' "$report" | python3 -c 'import json,sys; r=json.load(sys.stdin); f=r["fuel"]; print(json.dumps({"workload":sys.argv[1],"block_frames":r["effective_plugin_block_frames"],"render_frames":r["render_frames"],"process_calls":r["process_calls"],"total_fuel":f["total_consumed"],"create_fuel":f["create_fuel"],"process_fuel":f["process_fuel"],"reset_export_fuel":f["reset_fuel"],"destroy_fuel":f["destroy_fuel"],"allocation_fuel":f["allocation_fuel"],"other_fuel":f["other_fuel"],"fuel_per_frame":f["total_consumed"]/r["render_frames"],"elapsed_ms":r["elapsed_ms"],"wav_sha256":sys.argv[2]},sort_keys=True))' "$workload" "$sha"
    diagnostic_report=$(env FUNCTONE_PLUGIN_DIR="$store" "$binary" project render \
      "$workload_project" --plugin-bundle "org.functone.cy7c1.resonator=$bundle" \
      --plugin-bundle "$audio_id=$audio_bundle" --plugin-block-frames "$block" \
      --plugin-diagnostics -o "$work/diagnostics-$workload-$block.wav")
    diagnostic_sha=$(sha256sum "$work/diagnostics-$workload-$block.wav" | cut -d ' ' -f 1)
    test "$sha" = "$diagnostic_sha"
    printf '%s\n' "$report" "$diagnostic_report" | python3 -c 'import json,sys; a,b=(json.loads(line) for line in sys.stdin); x=a["fuel"]; y=b["fuel"]; d=y["diagnostics"]; assert x["total_consumed"] == y["total_consumed"], (x,y); assert x["process_fuel"] == y["process_fuel"], (x,y); assert d["successful_process_calls"] == b["process_calls"], d; assert sum(d["process_fuel_histogram"]) == b["process_calls"], d; print(json.dumps({"workload":sys.argv[1],"block_frames":b["effective_plugin_block_frames"],"baseline_elapsed_ms":a["elapsed_ms"],"diagnostics_elapsed_ms":b["elapsed_ms"],"diagnostics_process_elapsed_ns":d["process_guest_elapsed_nanoseconds"],"diagnostics_overhead_ms":b["elapsed_ms"]-a["elapsed_ms"],"max_process_fuel":d["process_fuel_max"],"median_bucket_upper":d["process_fuel_median"]["estimate"],"p95_bucket_upper":d["process_fuel_p95"]["estimate"],"p99_bucket_upper":d["process_fuel_p99"]["estimate"],"processed_frames":d["processed_frames"],"histogram_storage_bytes":d["histogram_storage_bytes"],"wav_sha256":sys.argv[2]},sort_keys=True))' "$workload" "$diagnostic_sha"
  done
done
stem_report=$(env FUNCTONE_PLUGIN_DIR="$store" "$binary" stems render \
  "$work/fanout-project.json" --plugin-bundle "org.functone.cy7c1.resonator=$bundle" \
  --plugin-bundle "$audio_id=$audio_bundle" --plugin-block-frames 1024 \
  --plugin-diagnostics --output-dir "$work/fanout-block-stems" --json)
printf '%s\n' "$stem_report" | python3 -c 'import json,sys; r=json.load(sys.stdin); f=r["fuel"]; d=f["diagnostics"]; assert r["requested_plugin_block_frames"] == 1024, r; assert r["effective_plugin_block_frames"] == 1024, r; assert r["process_calls"] > 0, r; assert sum(f[k] for k in ("create_fuel","process_fuel","reset_fuel","destroy_fuel","allocation_fuel","other_fuel")) == f["total_consumed"], f; assert len(d["process_fuel_histogram"]) == 65, d; assert sum(d["process_fuel_histogram"]) == d["successful_process_calls"] == r["process_calls"], d; nodes=r["instrument_fuel"]; assert sum(n["total_consumed"] for n in nodes) == f["total_consumed"], (nodes,f); assert sum(n["process_fuel"] for n in nodes) == f["process_fuel"], (nodes,f); assert sum(n["diagnostics"]["successful_process_calls"] for n in nodes) == d["successful_process_calls"], nodes; assert [sum(n["diagnostics"]["process_fuel_histogram"][i] for n in nodes) for i in range(65)] == d["process_fuel_histogram"], nodes; assert sum(n["diagnostics"]["processed_frames"] for n in nodes) == d["processed_frames"], nodes; assert all(sum(n["diagnostics"]["process_fuel_histogram"]) == n["diagnostics"]["successful_process_calls"] and n["diagnostics"]["process_fuel_total"] == n["process_fuel"] and n["diagnostics"]["process_attempts"] == n["diagnostics"]["successful_process_calls"] + n["diagnostics"]["failed_process_calls"] for n in nodes), nodes'
printf '%s\n' "$stem_report" | python3 -c 'import json,sys; d=json.load(sys.stdin)["fuel"]["diagnostics"]; assert isinstance(d["process_fuel_min"], int) and isinstance(d["process_fuel_max"], int); assert d["process_fuel_min"] <= d["process_fuel_max"]'
cmp "$work/fanout-feedback-node.wav" "$work/fanout-block-stems/feedback.wav"
cmp "$work/fanout-side-node.wav" "$work/fanout-block-stems/feedback-side.wav"
small_audio_bundle="$work/small-audio-bundle"
mkdir "$small_audio_bundle"
cp "$audio_bundle/module.wasm" "$small_audio_bundle/module.wasm"
sed 's/"max_block_frames": *4096/"max_block_frames": 512/' \
  "$audio_bundle/plugin.json" > "$small_audio_bundle/plugin.json"
env FUNCTONE_PLUGIN_DIR="$store" "$binary" project render \
  "$work/fanout-project.json" \
  --plugin-bundle "org.functone.cy7c1.resonator=$bundle" \
  --plugin-bundle "$audio_id=$small_audio_bundle" -o "$work/fanout-small-block.wav"
cmp "$work/fanout.wav" "$work/fanout-small-block.wav"
clamp_report=$(env FUNCTONE_PLUGIN_DIR="$store" "$binary" project render \
  "$work/fanout-project.json" \
  --plugin-bundle "org.functone.cy7c1.resonator=$bundle" \
  --plugin-bundle "$audio_id=$small_audio_bundle" --plugin-block-frames 4096 \
  -o "$work/fanout-clamped.wav" --json)
printf '%s\n' "$clamp_report" | python3 -c 'import json,sys; r=json.load(sys.stdin); assert r["requested_plugin_block_frames"] == 4096, r; assert r["effective_plugin_block_frames"] == 512, r; assert r["manifest_limited_plugin_block_frames"] is True, r; assert r["process_calls"] == (r["render_frames"] + 511) // 512 * 3, r'
cmp "$work/fanout.wav" "$work/fanout-clamped.wav"
python3 - "$work/fanout.wav" "$work/fanout-range.wav" <<'PY'
import sys
import wave
with wave.open(sys.argv[1], "rb") as full, wave.open(sys.argv[2], "rb") as exact:
    full_bytes = full.readframes(full.getnframes())
    exact_bytes = exact.readframes(exact.getnframes())
    width = full.getsampwidth()
    assert exact_bytes == full_bytes[5000 * width:85000 * width]
PY
printf 'keep-profile-output' > "$work/profile-protected.wav"
if env FUNCTONE_PLUGIN_DIR="$store" "$binary" project validate \
  "$work/fanout-project.json" \
  --plugin-bundle "org.functone.cy7c1.resonator=$bundle" \
  --plugin-bundle "$audio_id=$audio_bundle" \
  --limit intermediate_channel_frames=100000; then
  echo "Project v3 preflight ignored the Host audio-buffer Resource Profile" >&2
  exit 1
fi
if env FUNCTONE_PLUGIN_DIR="$store" "$binary" project render \
  "$work/fanout-project.json" \
  --plugin-bundle "org.functone.cy7c1.resonator=$bundle" \
  --plugin-bundle "$audio_id=$audio_bundle" \
  --limit intermediate_channel_frames=100000 -o "$work/profile-protected.wav"; then
  echo "Project v3 render ignored the Host audio-buffer Resource Profile" >&2
  exit 1
fi
test "$(cat "$work/profile-protected.wav")" = "keep-profile-output"

# A tiny/default CLI must parse v2 but refuse Plugin DSP execution.
cargo build --locked --manifest-path "$repo_root/Cargo.toml" -p functone-cli
if env FUNCTONE_PLUGIN_DIR="$store" "$binary" project validate "$work/project.json" \
  --plugin-bundle "org.functone.cy7c1.resonator=$bundle"; then
  echo "Plugin-disabled CLI unexpectedly accepted ABI v2 execution" >&2
  exit 1
fi
