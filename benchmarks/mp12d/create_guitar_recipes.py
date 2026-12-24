#!/usr/bin/env python3
"""Generate six editable MP12d guitar effect recipe Projects."""

from __future__ import annotations

import json
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
BASE = ROOT / "examples/early_cli/guitar_amp_cabinet_project.json"
OUTPUT = ROOT / "examples/authoring/instrument_effect_recipes/guitar"
PAD_FRAMES = 48_000


def lit(value):
    return {"kind": "literal", "value": value}


def ref(node):
    return {"kind": "node_output", "node": node, "port": "audio"}


def control_ref(node):
    return {"kind": "node_output", "node": node, "port": "control"}


def primitive(op, parameters, source):
    return {"kind": "primitive", "op": op, "parameters": parameters,
            "inputs": {"audio": ref(source)}}


def preset(name, source):
    return primitive("effect_preset", {"preset_id": lit(name)}, source)


def amp(kind, drive, bass, mid, treble, master, oversample, source):
    return primitive("guitar_amp", {
        "kind": lit(kind), "drive": lit(drive), "bass_db": lit(bass),
        "mid_db": lit(mid), "treble_db": lit(treble), "master_db": lit(master),
        "oversample_factor": lit(oversample),
    }, source)


def cabinet(name, source):
    settings = {
        "warm": (70.0, 120.0, 2.0, 1500.0, 1.0, 4000.0),
        "bright": (80.0, 120.0, 2.0, 2000.0, 2.0, 5000.0),
    }[name]
    keys = ("low_cut_hz", "resonance_hz", "resonance_gain_db", "mid_hz",
            "mid_gain_db", "high_cut_hz")
    return primitive("guitar_cabinet", dict(zip(keys, map(lit, settings))), source)


def compressor(source, threshold=-25.0, ratio=2.0, attack_ms=20, release_ms=120, makeup=0.0):
    return {
        "kind": "primitive", "op": "compressor",
        "parameters": {
            "ratio": lit(ratio), "attack": lit(str(attack_ms * 48)),
            "release": lit(str(release_ms * 48)), "knee": lit({"kind": "hard"}),
            "lookahead": lit("0"), "external_sidechain": lit(False),
        },
        "inputs": {
            "audio": ref(source),
            "threshold_dbfs": {"kind": "constant", "value": lit(threshold)},
            "makeup_db": {"kind": "constant", "value": lit(makeup)},
        },
    }


def add_room(nodes, source, prefix="room"):
    nodes[f"{prefix}_pad"] = primitive("audio_pad", {"tail_frames": lit(str(PAD_FRAMES))}, source)
    nodes[prefix] = preset("stereo_fdn_reverb_small_room", f"{prefix}_pad")
    return prefix


def build(recipe_id, program):
    project = json.loads(BASE.read_text())
    project["metadata"]["name"] = f"MP12d {recipe_id.replace('_', ' ').title()}"
    voice_name = project["graphs"]["main"]["nodes"]["source"]["voice"]["graph"]
    voice = project["graphs"][voice_name]
    voice["nodes"]["instrument"]["parameters"]["program_number"] = lit(program)
    nodes = {"source": project["graphs"]["main"]["nodes"]["source"]}
    if recipe_id == "jazz_warm_clean":
        nodes["compressor"] = compressor("source", -24.0, 2.0, 20, 120, 0.0)
        nodes["clean_amp"] = preset("guitar_amp_clean", "compressor")
        nodes["warm_cabinet"] = preset("guitar_cabinet_warm", "clean_amp")
        last = add_room(nodes, "warm_cabinet")
    elif recipe_id == "funk_auto_wah":
        nodes["auto_wah"] = preset("auto_wah_funk", "source")
        nodes["compressor"] = compressor("auto_wah", -27.0, 2.0, 10, 90, 0.0)
        nodes["clean_amp"] = preset("guitar_amp_clean", "compressor")
        nodes["bright_cabinet"] = preset("guitar_cabinet_bright", "clean_amp")
        last = "bright_cabinet"
        curve = {
            "kind": "curve", "time": {"kind": "frame"},
            "points": [
                {"at": "0", "value": 0.1, "interpolation": "linear"},
                {"at": "48000", "value": 0.9, "interpolation": "linear"},
                {"at": "96000", "value": 0.2, "interpolation": "linear"},
                {"at": "144000", "value": 0.85, "interpolation": "linear"},
                {"at": "205714", "value": 0.4, "interpolation": "linear"},
            ],
        }
        nodes["pedal_position"] = {"kind": "primitive", "op": "control_source",
                                    "parameters": {"definition": lit(curve)}, "inputs": {}}
        nodes["manual_wah"] = {
            "kind": "primitive", "op": "wah",
            "parameters": {"min_frequency_hz": lit(350.0), "max_frequency_hz": lit(2000.0),
                           "q": lit(4.0), "mix": lit(0.85)},
            "inputs": {"audio": ref("source"), "position": control_ref("pedal_position")},
        }
    elif recipe_id == "clean_chorus":
        nodes["compressor"] = compressor("source", -25.0, 2.0, 15, 100, 0.0)
        nodes["clean_amp"] = preset("guitar_amp_clean", "compressor")
        nodes["bright_cabinet"] = preset("guitar_cabinet_bright", "clean_amp")
        nodes["chorus"] = preset("stereo_chorus_subtle", "bright_cabinet")
        last = add_room(nodes, "chorus")
    elif recipe_id == "blues_crunch":
        nodes["crunch_amp"] = preset("guitar_amp_crunch", "source")
        nodes["warm_cabinet"] = preset("guitar_cabinet_warm", "crunch_amp")
        last = add_room(nodes, "warm_cabinet")
    elif recipe_id == "rock_overdrive":
        nodes["overdrive"] = preset("distortion_light_drive", "source")
        nodes["clean_amp"] = preset("guitar_amp_clean", "overdrive")
        nodes["bright_cabinet"] = preset("guitar_cabinet_bright", "clean_amp")
        last = add_room(nodes, "bright_cabinet")
    elif recipe_id == "high_gain_lead":
        nodes["high_gain_amp"] = preset("guitar_amp_high_gain", "source")
        nodes["bright_cabinet"] = preset("guitar_cabinet_bright", "high_gain_amp")
        nodes["delay_pad"] = primitive("audio_pad", {"tail_frames": lit("96000")}, "bright_cabinet")
        nodes["delay"] = primitive("delay", {"delay_seconds": lit(0.28),
                                                "feedback": lit(0.28), "mix": lit(0.22)}, "delay_pad")
        last = add_room(nodes, "delay")
    else:
        raise ValueError(recipe_id)

    outputs = {"dry": {"type": {"kind": "audio"}, "source": ref("source")},
               "processed": {"type": {"kind": "audio"}, "source": ref(last)},
               "audio": {"type": {"kind": "audio"}, "source": ref(last)}}
    if recipe_id == "funk_auto_wah":
        outputs["manual_wah"] = {"type": {"kind": "audio"}, "source": ref("manual_wah")}
    project["graphs"]["main"]["nodes"] = nodes
    project["graphs"]["main"]["outputs"] = outputs
    return project


def main():
    OUTPUT.mkdir(parents=True, exist_ok=True)
    programs = {"jazz_warm_clean": 27, "funk_auto_wah": 29, "clean_chorus": 28,
                "blues_crunch": 28, "rock_overdrive": 28, "high_gain_lead": 28}
    for recipe_id, program in programs.items():
        path = OUTPUT / f"{recipe_id}.json"
        path.write_text(json.dumps(build(recipe_id, program), indent=2) + "\n")
        print(path.relative_to(ROOT))


if __name__ == "__main__":
    main()
