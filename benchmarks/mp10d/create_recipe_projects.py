#!/usr/bin/env python3
"""Generate the seven checked-in MP10d Early CLI Project examples."""

from __future__ import annotations

import json
from pathlib import Path


ROOT = Path(__file__).resolve().parents[2]
OUTPUT = ROOT / "examples" / "authoring" / "instrument_effect_recipes"

RECIPES = {
    "warm_jazz_guitar": {
        "program": 27,
        "version": 2,
        "notes": "guitar",
        "velocity": 0.82,
        "stereo": True,
        "eq": [
            ("high_pass", 70.0, 0.7071067811865476, 0.0),
            ("peaking", 300.0, 0.8, -2.0),
            ("high_shelf", 4000.0, 0.7071067811865476, -2.0),
        ],
        "compressor": (2.5, -24.0, 20.0, 120.0, 1.0),
        "reverb": (0.9, 0.55, 0.25, 0.15, 0.65, 0.008, 0.35, 48000),
    },
    "clean_electric_guitar": {
        "program": 28,
        "version": 2,
        "notes": "guitar",
        "velocity": 0.76,
        "stereo": True,
        "eq": [
            ("high_pass", 80.0, 0.7071067811865476, 0.0),
            ("peaking", 3200.0, 0.9, 1.5),
        ],
        "compressor": (2.3, -24.0, 12.0, 90.0, 0.8),
        "reverb": (1.3, 0.42, 0.50, 0.18, 0.85, 0.012, 0.35, 48000),
    },
    "funk_guitar": {
        "program": 29,
        "version": 2,
        "notes": "funk",
        "velocity": 0.88,
        "stereo": True,
        "eq": [
            ("high_pass", 100.0, 0.7071067811865476, 0.0),
            ("peaking", 2500.0, 0.9, 1.5),
        ],
        "compressor": (3.0, -29.0, 5.0, 70.0, 1.0),
        "reverb": (0.7, 0.55, 0.25, 0.10, 0.55, 0.005, 0.45, 36000),
    },
    "acoustic_guitar": {
        "program": 25,
        "version": 2,
        "notes": "guitar",
        "velocity": 0.74,
        "stereo": True,
        "eq": [
            ("high_pass", 70.0, 0.7071067811865476, 0.0),
            ("low_shelf", 180.0, 0.7071067811865476, -1.5),
            ("peaking", 2500.0, 0.9, 1.0),
        ],
        "compressor": (1.6, -27.0, 30.0, 180.0, 0.5),
        "reverb": (0.7, 0.55, 0.25, 0.12, 0.70, 0.006, 0.45, 48000),
    },
    "jazz_bass": {
        "program": 34,
        "version": 2,
        "notes": "bass",
        "velocity": 0.9,
        "stereo": False,
        "eq": [
            ("high_pass", 32.0, 0.7071067811865476, 0.0),
            ("peaking", 100.0, 0.8, 1.5),
            ("low_pass", 5000.0, 0.7071067811865476, 0.0),
        ],
        "compressor": (2.5, -26.0, 25.0, 120.0, 0.8),
    },
    "electric_piano": {
        "program": 5,
        "version": 1,
        "notes": "piano",
        "velocity": 0.30,
        "stereo": True,
        "eq": [
            ("high_pass", 45.0, 0.7071067811865476, 0.0),
            ("peaking", 1800.0, 0.8, 1.5),
            ("high_shelf", 6000.0, 0.7071067811865476, -1.0),
        ],
        "compressor": (2.0, -24.0, 18.0, 150.0, 0.5),
        "reverb": (0.8, 0.50, 0.30, 0.16, 0.75, 0.010, 0.35, 48000),
    },
    "vocal": {
        "program": None,
        "version": None,
        "notes": "vocal",
        "velocity": 0.03,
        "stereo": True,
        "eq": [
            ("high_pass", 80.0, 0.7071067811865476, 0.0),
            ("peaking", 3000.0, 0.9, 1.0),
        ],
        "compressor": (2.5, -38.0, 12.0, 100.0, 1.0),
        "reverb": (1.3, 0.42, 0.50, 0.17, 0.75, 0.012, 0.35, 72000),
    },
}

NOTE_PITCHES = {
    "guitar": [52, 59, 64, 59, 55, 60, 64, 59, 52, 59, 64, 67, 64, 59, 55, 52],
    "funk": [52, 52, 55, 52, 59, 52, 55, 52, 52, 55, 52, 59, 55, 52, 55, 52],
    "bass": [28, 35, 40, 35, 33, 40, 35, 28],
    "vocal": [60, 62, 64, 67, 64, 62, 60, 60],
}
CHORDS = [(60, 64, 67), (57, 60, 64), (55, 59, 62), (60, 64, 67)]


def lit(value):
    return {"kind": "literal", "value": value}


def node_ref(node):
    return {"kind": "node_output", "node": node, "port": "audio"}


def constant(value):
    return {"kind": "constant", "value": lit(value)}


def notes_for(kind, velocity):
    if kind == "piano":
        notes = []
        for chord_index, chord in enumerate(CHORDS):
            start = chord_index * 2
            for note_index, pitch in enumerate(chord):
                notes.append({
                    "id": f"chord_{chord_index + 1}_{note_index + 1}",
                    "start": f"{start}/1",
                    "duration": "3/2",
                    "gate": "7/5",
                    "pitch": {"kind": "degree", "value": str(pitch)},
                    "amplitude": velocity,
                })
        return notes

    pitches = NOTE_PITCHES[kind]
    notes = []
    for index, pitch in enumerate(pitches):
        if kind == "bass":
            start, duration, gate = f"{index}/1", "1/1", "9/10"
        elif kind == "vocal":
            start, duration, gate = f"{index}/1", "3/4", "2/3"
        else:
            start, duration, gate = f"{index}/2", "1/2", "9/20"
        notes.append({
            "id": f"note_{index + 1:02}",
            "start": start,
            "duration": duration,
            "gate": gate,
            "pitch": {"kind": "degree", "value": str(pitch)},
            "amplitude": velocity,
        })
    return notes


def voice_graph(recipe_id, recipe):
    args = {
        "frequency_hz": {"type": {"kind": "f64"}},
        "frames": {"type": {"kind": "frame_count"}},
    }
    bindings = {
        "frequency_hz": {"kind": "note_field", "field": "frequency_hz"},
        "frames": {"kind": "note_field", "field": "gate_frames"},
    }
    if recipe["program"] is not None:
        args["velocity"] = {"type": {"kind": "f64"}}
        bindings["velocity"] = {"kind": "note_field", "field": "amplitude"}
        params = {
            "program_number": lit(recipe["program"]),
            "frequency_hz": {"kind": "parameter", "parameter": "frequency_hz"},
            "velocity": {"kind": "parameter", "parameter": "velocity"},
            "frames": {"kind": "parameter", "parameter": "frames"},
        }
        if recipe["version"] == 2:
            params["model_version"] = lit(2)
        op = "gm_instrument"
    else:
        args["amplitude"] = {"type": {"kind": "f64"}}
        bindings["amplitude"] = {"kind": "note_field", "field": "amplitude"}
        params = {
            "frequency_hz": {"kind": "parameter", "parameter": "frequency_hz"},
            "amplitude": {"kind": "parameter", "parameter": "amplitude"},
            "open_quotient": lit(0.60),
            "skew": lit(0.70),
            "frames": {"kind": "parameter", "parameter": "frames"},
            "keyframes": lit([{
                "at_frame": "0",
                "formants": [
                    {"frequency_hz": 754.0, "bandwidth_hz": 80.0, "amplitude": 1.0},
                    {"frequency_hz": 1214.0, "bandwidth_hz": 120.0, "amplitude": 0.55},
                    {"frequency_hz": 2468.0, "bandwidth_hz": 180.0, "amplitude": 0.25},
                ],
            }]),
            "vibrato_rate_hz": lit(0.0),
            "vibrato_depth": lit(0.0),
        }
        op = "formant_synth"
    return {
        "parameters": args,
        "inputs": {},
        "nodes": {"instrument": {"kind": "primitive", "op": op, "parameters": params, "inputs": {}}},
        "outputs": {"audio": {"type": {"kind": "audio"}, "source": node_ref("instrument")}},
    }, bindings


def biquad(node_id, source, kind, frequency, q, gain_db):
    return {
        "kind": "primitive",
        "op": "biquad",
        "parameters": {"kind": lit(kind)},
        "inputs": {
            "audio": node_ref(source),
            "frequency_hz": constant(frequency),
            "q": constant(q),
            "gain_db": constant(gain_db),
            "slope": constant(0.7071067811865476),
        },
    }


def compressor(source, ratio, threshold, attack_ms, release_ms, makeup):
    return {
        "kind": "primitive",
        "op": "compressor",
        "parameters": {
            "ratio": lit(ratio),
            "attack": lit(str(round(attack_ms * 48))),
            "release": lit(str(round(release_ms * 48))),
            "knee": lit({"kind": "hard"}),
            "lookahead": lit("0"),
            "external_sidechain": lit(False),
        },
        "inputs": {
            "audio": node_ref(source),
            "threshold_dbfs": constant(threshold),
            "makeup_db": constant(makeup),
        },
    }


def project(recipe_id, recipe):
    voice, arguments = voice_graph(recipe_id, recipe)
    sequence_id = "phrase"
    main_nodes = {
        "source": {
            "kind": "sequence_renderer",
            "mode": "per_note",
            "sequence": lit(sequence_id),
            "tuning": lit("twelve_tet"),
            "tempo_map": lit("tempo"),
            "output_channels": lit(1),
            "voice": {"graph": f"{recipe_id}_voice", "output": "audio", "arguments": arguments, "inputs": {}},
        }
    }
    previous = "source"
    for index, (kind, frequency, q, gain_db) in enumerate(recipe["eq"]):
        node_id = f"eq_{index + 1}"
        main_nodes[node_id] = biquad(node_id, previous, kind, frequency, q, gain_db)
        previous = node_id

    if "compressor" in recipe:
        main_nodes["pre_compressor"] = {"kind": "primitive", "op": "gain", "parameters": {"gain": lit(1.0)}, "inputs": {"audio": node_ref(previous)}}
        comp = recipe["compressor"]
        main_nodes["compressor"] = compressor("pre_compressor", *comp)
        previous = "compressor"

    if "reverb" in recipe:
        decay, damping, size, mix, width, predelay, early_mix, tail_frames = recipe["reverb"]
        main_nodes["tail_pad"] = {
            "kind": "primitive",
            "op": "audio_pad",
            "parameters": {"tail_frames": lit(str(tail_frames))},
            "inputs": {"audio": node_ref(previous)},
        }
        main_nodes["room"] = {
            "kind": "primitive",
            "op": "stereo_fdn_reverb",
            "parameters": {
                "decay_seconds": lit(decay), "damping": lit(damping), "size": lit(size),
                "mix": lit(mix), "width": lit(width), "predelay_seconds": lit(predelay),
                "early_reflections_mix": lit(early_mix),
            },
            "inputs": {"audio": node_ref("tail_pad")},
        }
        previous = "room"

    sample_rate = 48_000
    sequence_length = "8/1"
    data = {
        "format_version": 1,
        "metadata": {"name": f"{recipe_id.replace('_', ' ').title()} effect recipe"},
        "settings": {"sample_rate": sample_rate},
        "tunings": {"twelve_tet": {
            "kind": "equal_divisions", "reference_hz": 440.0, "reference_degree": "69",
            "period_ratio": {"kind": "rational", "value": "2/1"}, "divisions": 12,
        }},
        "tempo_maps": {"tempo": {"base_bpm": "112/1", "changes": []}},
        "sequences": {sequence_id: {"length": sequence_length, "notes": notes_for(recipe["notes"], recipe["velocity"]), "instances": []}},
        "graphs": {
            "main": {
                "parameters": {}, "inputs": {}, "nodes": main_nodes,
                "outputs": {
                    "audio": {"type": {"kind": "audio"}, "source": node_ref(previous)},
                    "dry": {"type": {"kind": "audio"}, "source": node_ref("source")},
                },
            },
            f"{recipe_id}_voice": voice,
        },
    }
    return data


def main():
    OUTPUT.mkdir(parents=True, exist_ok=True)
    for recipe_id, recipe in RECIPES.items():
        path = OUTPUT / f"{recipe_id}.json"
        path.write_text(json.dumps(project(recipe_id, recipe), indent=2) + "\n")


if __name__ == "__main__":
    main()
