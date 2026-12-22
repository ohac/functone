#!/usr/bin/env python3
"""Generate the MP10e original small-ensemble jazz Project and Stem request."""

from __future__ import annotations

import copy
import json
from pathlib import Path


ROOT = Path(__file__).resolve().parents[2]
RECIPE_DIR = ROOT / "examples/authoring/instrument_effect_recipes"
PROJECT_PATH = ROOT / "examples/authoring/small_ensemble_jazz_recipe_integration.json"
STEMS_PATH = ROOT / "examples/authoring/small_ensemble_jazz_recipe_stems.json"


def literal(value):
    return {"kind": "literal", "value": value}


def ref(node):
    return {"kind": "node_output", "node": node, "port": "audio"}


def notes():
    chords = [
        {"root": 48, "voicing": [48, 52, 55, 59]},  # Cmaj7
        {"root": 45, "voicing": [45, 48, 52, 55]},  # Am7
        {"root": 50, "voicing": [50, 53, 57, 60]},  # Dm7
        {"root": 43, "voicing": [43, 47, 50, 53]},  # G7
        {"root": 41, "voicing": [41, 45, 48, 52]},  # Fmaj7
        {"root": 40, "voicing": [40, 43, 47, 50]},  # Em7
        {"root": 50, "voicing": [50, 53, 57, 60]},  # Dm7
        {"root": 43, "voicing": [43, 47, 50, 53]},  # G7 turnaround
    ]
    guitar, piano, bass, drums = [], [], [], []
    for bar, chord in enumerate(chords):
        for hit, beat in enumerate((1, 3)):
            pitch_set = chord["voicing"][1:]
            for voice, pitch in enumerate(pitch_set):
                guitar.append({
                    "id": f"g_{bar + 1}_{hit + 1}_{voice + 1}",
                    "start": f"{bar * 4 + beat}/1", "duration": "1/2", "gate": "2/5",
                    "pitch": {"kind": "degree", "value": str(pitch)}, "amplitude": 0.24,
                })
        piano_pitches = chord["voicing"][:3]
        for voice, pitch in enumerate(piano_pitches):
            piano.append({
                "id": f"p_{bar + 1}_{voice + 1}", "start": f"{bar * 4}/1",
                "duration": "3/1", "gate": "14/5",
                "pitch": {"kind": "degree", "value": str(pitch)}, "amplitude": 0.18,
            })
        walk = [chord["root"], chord["root"] + 4, chord["root"] + 7,
                chords[(bar + 1) % len(chords)]["root"] - 1]
        for beat, pitch in enumerate(walk):
            is_last_beat = bar == len(chords) - 1 and beat == 3
            bass.append({
                "id": f"b_{bar + 1}_{beat + 1}", "start": f"{bar * 4 + beat}/1",
                "duration": "1/2" if is_last_beat else "1/1",
                "gate": "2/5" if is_last_beat else "9/10",
                "pitch": {"kind": "degree", "value": str(pitch)},
                "amplitude": 0.52 if beat != 3 else 0.44,
            })
        for eighth in range(7 if bar == len(chords) - 1 else 8):
            drums.append({
                "id": f"hat_{bar + 1}_{eighth + 1}", "start": f"{bar * 8 + eighth}/2",
                "duration": "1/4", "gate": "1/4",
                "pitch": {"kind": "gm_percussion", "value": 42},
                "amplitude": 0.10 if eighth % 2 else 0.13,
            })
        for beat in (0, 2):
            drums.append({
                "id": f"kick_{bar + 1}_{beat + 1}", "start": f"{bar * 4 + beat}/1",
                "duration": "1/4", "gate": "1/4",
                "pitch": {"kind": "gm_percussion", "value": 36}, "amplitude": 0.30,
            })
        for beat in (1, 3):
            drums.append({
                "id": f"snare_{bar + 1}_{beat + 1}", "start": f"{bar * 4 + beat}/1",
                "duration": "1/4", "gate": "1/4",
                "pitch": {"kind": "gm_percussion", "value": 38}, "amplitude": 0.20,
            })
    return guitar, piano, bass, drums


def renderer(sequence: str, voice: str, voice_args: dict) -> dict:
    return {
        "kind": "sequence_renderer", "mode": "per_note",
        "sequence": literal(sequence), "tuning": literal("twelve_tet"),
        "tempo_map": literal("tempo"), "output_channels": literal(1),
        "voice": {"graph": voice, "output": "audio", "arguments": voice_args, "inputs": {}},
    }


def node_map(node: dict, prefix: str, remap: dict[str, str]) -> dict:
    if isinstance(node, list):
        return [node_map(value, prefix, remap) for value in node]
    if not isinstance(node, dict):
        return node
    result = {}
    for key, value in node.items():
        if key == "node" and isinstance(value, str):
            result[key] = remap.get(value, prefix + value)
        else:
            result[key] = node_map(value, prefix, remap)
    return result


def recipe_chain(recipe_id: str, source_node: str, prefix: str) -> tuple[dict, str]:
    source = json.loads((RECIPE_DIR / f"{recipe_id}.json").read_text())
    source_nodes = source["graphs"]["main"]["nodes"]
    selected = [node_id for node_id in source_nodes if node_id not in ("source", "pre_compressor", "tail_pad", "room")]
    remap = {"source": source_node}
    remap.update({node_id: prefix + node_id for node_id in selected})
    eq_nodes = [node_id for node_id in selected if node_id.startswith("eq_")]
    remap["pre_compressor"] = remap[eq_nodes[-1]] if eq_nodes else source_node
    nodes = {remap[node_id]: node_map(copy.deepcopy(source_nodes[node_id]), prefix, remap) for node_id in selected}
    return nodes, remap[selected[-1]]


def voice_graph(recipe_id: str, graph_id: str) -> dict:
    base = json.loads((RECIPE_DIR / f"{recipe_id}.json").read_text())
    old = f"{recipe_id}_voice"
    result = copy.deepcopy(base["graphs"][old])
    return graph_id, result


def make_project() -> dict:
    guitar_notes, piano_notes, bass_notes, drum_notes = notes()
    main_nodes = {
        "guitar_renderer": renderer("guitar_sequence", "guitar_voice", {
            "frequency_hz": {"kind": "note_field", "field": "frequency_hz"},
            "frames": {"kind": "note_field", "field": "gate_frames"},
            "velocity": {"kind": "note_field", "field": "amplitude"},
        }),
        "piano_renderer": renderer("piano_sequence", "piano_voice", {
            "frequency_hz": {"kind": "note_field", "field": "frequency_hz"},
            "frames": {"kind": "note_field", "field": "gate_frames"},
            "velocity": {"kind": "note_field", "field": "amplitude"},
        }),
        "bass_renderer": renderer("bass_sequence", "bass_voice", {
            "frequency_hz": {"kind": "note_field", "field": "frequency_hz"},
            "frames": {"kind": "note_field", "field": "gate_frames"},
            "velocity": {"kind": "note_field", "field": "amplitude"},
        }),
        "drums_renderer": renderer("drum_sequence", "drum_voice", {
            "note_number": {"kind": "note_field", "field": "gm_percussion_note_number"},
            "velocity": {"kind": "note_field", "field": "amplitude"},
            "frames": {"kind": "note_field", "field": "gate_frames"},
        }),
    }
    guitar_chain, guitar_out = recipe_chain("warm_jazz_guitar", "guitar_renderer", "guitar_")
    piano_chain, piano_out = recipe_chain("electric_piano", "piano_renderer", "piano_")
    bass_chain, bass_out = recipe_chain("jazz_bass", "bass_renderer", "bass_")
    main_nodes.update(guitar_chain)
    main_nodes.update(piano_chain)
    main_nodes.update(bass_chain)

    # The shared room uses the Warm Jazz Guitar recipe's FDN settings after the
    # instrument branches are mixed. This keeps the ensemble send explicit.
    warm = json.loads((RECIPE_DIR / "warm_jazz_guitar.json").read_text())
    warm_nodes = warm["graphs"]["main"]["nodes"]
    f = warm_nodes["room"]["parameters"]
    main_nodes["ensemble_mix"] = {
        "kind": "primitive", "op": "mix_matrix",
        "parameters": {"matrix": literal([
            [0.80, 0.34, 0.15, 0.22],
            [0.30, 0.52, 0.15, 0.22],
        ])},
        "inputs": {"audio": [ref(guitar_out), ref(piano_out), ref(bass_out), ref("drums_renderer")]},
    }
    main_nodes["ensemble_tail_pad"] = {
        "kind": "primitive", "op": "audio_pad",
        "parameters": {"tail_frames": literal("72000")},
        "inputs": {"audio": ref("ensemble_mix")},
    }
    main_nodes["shared_room"] = {
        "kind": "primitive", "op": "stereo_fdn_reverb",
        "parameters": copy.deepcopy(f),
        "inputs": {"audio": ref("ensemble_tail_pad")},
    }

    graph_names = [
        voice_graph("warm_jazz_guitar", "guitar_voice"),
        voice_graph("electric_piano", "piano_voice"),
        voice_graph("jazz_bass", "bass_voice"),
    ]
    drum_graph = {
        "parameters": {
            "note_number": {"type": {"kind": "u32"}},
            "velocity": {"type": {"kind": "f64"}},
            "frames": {"type": {"kind": "frame_count"}},
        },
        "inputs": {},
        "nodes": {"hit": {"kind": "primitive", "op": "gm_percussion", "parameters": {
            "note_number": {"kind": "parameter", "parameter": "note_number"},
            "velocity": {"kind": "parameter", "parameter": "velocity"},
            "frames": {"kind": "parameter", "parameter": "frames"},
        }, "inputs": {}}},
        "outputs": {"audio": {"type": {"kind": "audio"}, "source": ref("hit")}},
    }
    graph_names.append(("drum_voice", drum_graph))

    sequences = {
        "guitar_sequence": guitar_notes,
        "piano_sequence": piano_notes,
        "bass_sequence": bass_notes,
        "drum_sequence": drum_notes,
    }
    return {
        "format_version": 1,
        "metadata": {"name": "Late Blue — small ensemble recipe integration"},
        "settings": {"sample_rate": 48000},
        "tunings": {"twelve_tet": {"kind": "equal_divisions", "reference_hz": 440.0,
            "reference_degree": "69", "period_ratio": {"kind": "rational", "value": "2/1"}, "divisions": 12}},
        "tempo_maps": {"tempo": {"base_bpm": "80/1", "changes": []}},
        "sequences": {sequence_id: {"length": "63/2", "notes": sequence_notes, "instances": []}
            for sequence_id, sequence_notes in sequences.items()},
        "graphs": {
            "main": {"parameters": {}, "inputs": {}, "nodes": main_nodes,
                "outputs": {
                    "audio": {"type": {"kind": "audio"}, "source": ref("shared_room")},
                    "dry": {"type": {"kind": "audio"}, "source": ref("ensemble_mix")},
                }},
            **{graph_id: graph for graph_id, graph in graph_names},
        },
    }


def main() -> None:
    PROJECT_PATH.write_text(json.dumps(make_project(), indent=2) + "\n")
    STEMS_PATH.write_text(json.dumps({
        "stem_request_version": 1,
        "graph_id": "main",
        "stems": [
            {"id": "guitar", "node_id": "guitar_compressor", "port_id": "audio"},
            {"id": "piano", "node_id": "piano_compressor", "port_id": "audio"},
            {"id": "bass", "node_id": "bass_compressor", "port_id": "audio"},
            {"id": "drums", "node_id": "drums_renderer", "port_id": "audio"},
            {"id": "pre_room_mix", "node_id": "ensemble_mix", "port_id": "audio"},
            {"id": "final_room", "node_id": "shared_room", "port_id": "audio"},
        ],
    }, indent=2) + "\n")


if __name__ == "__main__":
    main()
