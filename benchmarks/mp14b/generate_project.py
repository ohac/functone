#!/usr/bin/env python3
"""Generate the public Ride Plugin Project with the current bundle identity."""
import json
import argparse
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
BUNDLE = ROOT / "plugins/ride-cymbal/bundle/plugin.json"
parser = argparse.ArgumentParser()
parser.add_argument("--output", type=Path, default=ROOT / "examples/early_cli/ride_cymbal_plugin_project.json")
parser.add_argument("--release-frames", default="240000")
args = parser.parse_args()
OUTPUT = args.output.resolve()
manifest = json.loads(BUNDLE.read_text(encoding="utf-8"))
plugin_id = manifest["plugin_id"]
plugin_version = manifest["plugin_version"]
module_sha256 = manifest["sha256"]
notes = [
    {"id": "ride_1", "start": "0/1", "duration": "1/4", "gate": "1/4", "pitch": {"kind": "degree", "value": "69"}, "amplitude": 0.30},
    {"id": "ride_2", "start": "1/1", "duration": "1/4", "gate": "1/4", "pitch": {"kind": "degree", "value": "72"}, "amplitude": 0.55},
    {"id": "ride_3", "start": "2/1", "duration": "1/4", "gate": "1/4", "pitch": {"kind": "degree", "value": "76"}, "amplitude": 0.90},
    {"id": "ride_4", "start": "3/1", "duration": "1/4", "gate": "1/4", "pitch": {"kind": "degree", "value": "79"}, "amplitude": 0.55},
]
project = {
    "format_version": 1,
    "metadata": {
        "name": "Standalone WASM Ride Cymbal Source",
        "description": "Four seeded Ride strikes from a Source Plugin; the planned five-second Voice Release bounds each note tail.",
    },
    "settings": {"sample_rate": 48000},
    "tunings": {
        "twelve_tet": {
            "kind": "equal_divisions", "name": "12-TET A440", "reference_hz": 440.0,
            "reference_degree": "69", "period_ratio": {"kind": "rational", "value": "2/1"}, "divisions": 12,
        }
    },
    "tempo_maps": {"ride_tempo": {"base_bpm": "60/1", "changes": []}},
    "sequences": {"ride_hits": {"length": "4/1", "notes": notes}},
    "graphs": {
        "main": {
            "parameters": {}, "inputs": {},
            "nodes": {
                "ride": {
                    "kind": "sequence_renderer", "mode": "per_note",
                    "sequence": {"kind": "literal", "value": "ride_hits"},
                    "tuning": {"kind": "literal", "value": "twelve_tet"},
                    "tempo_map": {"kind": "literal", "value": "ride_tempo"},
                    "output_channels": {"kind": "literal", "value": 1},
                    "voice": {
                        "graph": "ride_voice", "output": "audio", "arguments": {
                            "envelope_attack_frames": {"kind": "literal", "value": "48"},
                            "envelope_release_frames": {"kind": "literal", "value": args.release_frames},
                        }, "inputs": {},
                    },
                }
            },
            "outputs": {"audio": {"type": {"kind": "audio"}, "source": {"kind": "node_output", "node": "ride", "port": "audio"}}},
        },
        "ride_voice": {
            "parameters": {
                "envelope_attack_frames": {"type": {"kind": "frame_count"}},
                "envelope_release_frames": {"type": {"kind": "frame_count"}},
            },
            "inputs": {},
            "nodes": {
                "ride_plugin": {
                    "kind": "primitive", "op": "plugin_source",
                    "parameters": {
                        "plugin_id": {"kind": "literal", "value": plugin_id},
                        "plugin_version": {"kind": "literal", "value": plugin_version},
                        "module_sha256": {"kind": "literal", "value": module_sha256},
                        "sample_rate": {"kind": "literal", "value": 48000},
                        "channel_count": {"kind": "literal", "value": 1},
                        "seed": {"kind": "literal", "value": "1402"},
                        "frequency_hz": {"kind": "note_field", "field": "frequency_hz"},
                        "velocity": {"kind": "note_field", "field": "amplitude"},
                        "frames": {"kind": "note_field", "field": "gate_frames"},
                        "brightness": {"kind": "literal", "value": 0.68},
                        "decay_seconds": {"kind": "literal", "value": 5.0},
                        "strike_position": {"kind": "literal", "value": 0.28},
                        "bell_mix": {"kind": "literal", "value": 0.25},
                        "mode_count": {"kind": "literal", "value": 36},
                    }, "inputs": {},
                }
            },
            "outputs": {"audio": {"type": {"kind": "audio"}, "source": {"kind": "node_output", "node": "ride_plugin", "port": "audio"}}},
        },
    },
}
OUTPUT.write_text(json.dumps(project, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
print(f"wrote {OUTPUT.relative_to(ROOT)} for {plugin_id}@{plugin_version} {module_sha256}")
