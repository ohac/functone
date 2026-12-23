#!/usr/bin/env python3
"""Generate the three independent MP11d modulation recipe projects."""

from __future__ import annotations

import json
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT / "examples/authoring/instrument_effect_recipes/modulation"

RECIPES = {
    "clean_chorus_guitar": {
        "program": 28, "version": 2, "velocity": 0.62, "tempo": 108,
        "notes": [52, 59, 64, 67, 64, 59, 55, 59],
        "mod": "stereo_chorus_subtle", "pad": 48_000,
        "reverb": "stereo_fdn_reverb_small_room",
        "eq": [("high_pass", 75.0, 0.7071067811865476, 0.0), ("peaking", 2800.0, 0.9, 1.0)],
        "comp": (2.2, -23.0, 18.0, 120.0, 0.5),
    },
    "vintage_electric_piano": {
        "program": 5, "version": 1, "velocity": 0.34, "tempo": 96,
        "notes": [60, 64, 67, 71, 69, 67, 64, 60],
        "mod": "stereo_chorus_deep", "pad": 48_000,
        "reverb": "stereo_fdn_reverb_chamber",
        "eq": [("high_pass", 48.0, 0.7071067811865476, 0.0), ("peaking", 1800.0, 0.8, 1.0)],
        "comp": (2.0, -26.0, 22.0, 150.0, 0.5),
        "tremolo": "tremolo_classic",
    },
    "floating_electric_piano": {
        "program": 6, "version": 1, "velocity": 0.32, "tempo": 100,
        "notes": [57, 60, 64, 69, 67, 64, 60, 57],
        "mod": "auto_pan_slow", "pad": 48_000,
        "reverb": "stereo_fdn_reverb_small_room",
        "eq": [("high_pass", 50.0, 0.7071067811865476, 0.0), ("high_shelf", 6000.0, 0.7071067811865476, -1.0)],
        "comp": (1.8, -25.0, 20.0, 140.0, 0.5),
    },
}


def lit(value):
    return {"kind": "literal", "value": value}


def ref(node):
    return {"kind": "node_output", "node": node, "port": "audio"}


def constant(value):
    return {"kind": "constant", "value": lit(value)}


def graph(recipe_id, recipe):
    voice = {
        "parameters": {
            "frequency_hz": {"type": {"kind": "f64"}},
            "velocity": {"type": {"kind": "f64"}},
            "frames": {"type": {"kind": "frame_count"}},
        },
        "inputs": {},
        "nodes": {"instrument": {
            "kind": "primitive", "op": "gm_instrument",
            "parameters": {
                "program_number": lit(recipe["program"]),
                "model_version": lit(recipe["version"]),
                "frequency_hz": {"kind": "parameter", "parameter": "frequency_hz"},
                "velocity": {"kind": "parameter", "parameter": "velocity"},
                "frames": {"kind": "parameter", "parameter": "frames"},
            }, "inputs": {},
        }},
        "outputs": {"audio": {"type": {"kind": "audio"}, "source": ref("instrument")}},
    }
    bindings = {
        "frequency_hz": {"kind": "note_field", "field": "frequency_hz"},
        "velocity": {"kind": "note_field", "field": "amplitude"},
        "frames": {"kind": "note_field", "field": "gate_frames"},
    }
    nodes = {"source": {
        "kind": "sequence_renderer", "mode": "per_note",
        "sequence": lit("phrase"), "tuning": lit("twelve_tet"), "tempo_map": lit("tempo"),
        "output_channels": lit(1),
        "voice": {"graph": f"{recipe_id}_voice", "output": "audio", "arguments": bindings, "inputs": {}},
    }}
    previous = "source"
    for i, (kind, frequency, q, gain_db) in enumerate(recipe["eq"], 1):
        node = f"eq_{i}"
        nodes[node] = {
            "kind": "primitive", "op": "biquad", "parameters": {"kind": lit(kind)},
            "inputs": {"audio": ref(previous), "frequency_hz": constant(frequency), "q": constant(q),
                       "gain_db": constant(gain_db), "slope": constant(0.7071067811865476)},
        }
        previous = node
    ratio, threshold, attack_ms, release_ms, makeup = recipe["comp"]
    nodes["compressor"] = {
        "kind": "primitive", "op": "compressor",
        "parameters": {"ratio": lit(ratio), "attack": lit(str(round(attack_ms * 48)),),
                       "release": lit(str(round(release_ms * 48))), "knee": lit({"kind": "hard"}),
                       "lookahead": lit("0"), "external_sidechain": lit(False)},
        "inputs": {"audio": ref(previous), "threshold_dbfs": constant(threshold), "makeup_db": constant(makeup)},
    }
    previous = "compressor"
    if recipe.get("tremolo"):
        nodes["tremolo"] = {"kind": "primitive", "op": "effect_preset",
                            "parameters": {"preset_id": lit(recipe["tremolo"])}, "inputs": {"audio": ref(previous)}}
        previous = "tremolo"
    nodes["modulation"] = {"kind": "primitive", "op": "effect_preset",
                           "parameters": {"preset_id": lit(recipe["mod"])}, "inputs": {"audio": ref(previous)}}
    previous = "modulation"
    nodes["tail_pad"] = {"kind": "primitive", "op": "audio_pad",
                         "parameters": {"tail_frames": lit(str(recipe["pad"]))}, "inputs": {"audio": ref(previous)}}
    nodes["room"] = {"kind": "primitive", "op": "effect_preset",
                     "parameters": {"preset_id": lit(recipe["reverb"])}, "inputs": {"audio": ref("tail_pad")}}
    main = {
        "parameters": {}, "inputs": {}, "nodes": nodes,
        "outputs": {
            "audio": {"type": {"kind": "audio"}, "source": ref("room")},
            "dry": {"type": {"kind": "audio"}, "source": ref("source")},
        },
    }
    notes = [{"id": f"note_{i + 1:02}", "start": f"{i}/1", "duration": "9/10", "gate": "4/5",
              "pitch": {"kind": "degree", "value": str(pitch)}, "amplitude": recipe["velocity"]}
             for i, pitch in enumerate(recipe["notes"])]
    return {
        "format_version": 1,
        "metadata": {"name": recipe_id.replace("_", " ").title() + " modulation recipe"},
        "settings": {"sample_rate": 48000},
        "tunings": {"twelve_tet": {"kind": "equal_divisions", "reference_hz": 440.0,
                                      "reference_degree": "69", "period_ratio": {"kind": "rational", "value": "2/1"},
                                      "divisions": 12}},
        "tempo_maps": {"tempo": {"base_bpm": f"{recipe['tempo']}/1", "changes": []}},
        "sequences": {"phrase": {"length": "8/1", "notes": notes, "instances": []}},
        "graphs": {"main": main, f"{recipe_id}_voice": voice},
    }


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    for name, recipe in RECIPES.items():
        (OUT / f"{name}.json").write_text(json.dumps(graph(name, recipe), indent=2) + "\n")


if __name__ == "__main__":
    main()
