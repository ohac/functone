#!/usr/bin/env python3
"""Build/edit a tiny song project from the two public authoring Examples."""

from __future__ import annotations

import argparse
import copy
import json
from pathlib import Path


def load(path: Path):
    return json.loads(path.read_text())


def save(path: Path, value) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(value, indent=2) + "\n")


def create(piano_example: Path, percussion_example: Path, output: Path) -> None:
    piano = load(piano_example)
    percussion = load(percussion_example)
    piano["metadata"] = {
        "name": "AI6b.6 short two-timbre workflow",
        "description": "A two-bar comparison and mix exercise derived from public Envelope Examples.",
    }
    piano["tempo_maps"]["main_tempo"]["base_bpm"] = "112/1"

    graphs = piano["graphs"]
    guitar_voice = copy.deepcopy(graphs["gm_ep_voice"])
    guitar_voice["nodes"]["tone"]["parameters"]["program_number"]["value"] = 29
    graphs["gm_muted_guitar_voice"] = guitar_voice

    main = graphs["main"]
    guitar = copy.deepcopy(main["nodes"]["melody"])
    guitar["voice"]["graph"] = "gm_muted_guitar_voice"
    main["nodes"]["guitar"] = guitar
    main["nodes"]["guitar_level"] = {
        "kind": "primitive",
        "op": "gain",
        "parameters": {"gain": {"kind": "literal", "value": 1.0}},
        "inputs": {"audio": {"kind": "node_output", "node": "guitar", "port": "audio"}},
    }

    beat = copy.deepcopy(percussion["sequences"]["beat"])
    drum_song = copy.deepcopy(percussion["sequences"]["song"])
    drum_song["length"] = "8/1"
    drum_song["instances"][0]["repeat"] = 4
    piano["sequences"]["beat"] = beat
    piano["sequences"]["drum_song"] = drum_song

    drum_voice = copy.deepcopy(percussion["graphs"]["gm_drum_voice"])
    graphs["gm_drum_voice"] = drum_voice
    drums = copy.deepcopy(percussion["graphs"]["main"]["nodes"]["drums"])
    drums["sequence"]["value"] = "drum_song"
    drums["tempo_map"]["value"] = "main_tempo"
    main["nodes"]["drums"] = drums

    main["nodes"]["mix"] = {
        "kind": "primitive",
        "op": "mix_matrix",
        "parameters": {"matrix": {"kind": "literal", "value": [[0.6, 0.6, 0.6], [0.6, 0.6, 0.6]]}},
        "inputs": {
            "audio": [
                {"kind": "node_output", "node": "melody", "port": "audio"},
                {"kind": "node_output", "node": "guitar_level", "port": "audio"},
                {"kind": "node_output", "node": "drums", "port": "audio"},
            ]
        },
    }
    main["outputs"]["audio"]["source"] = {"kind": "node_output", "node": "mix", "port": "audio"}
    save(output, piano)
    save(
        output.parent / "stems-request.json",
        {
            "stem_request_version": 1,
            "graph_id": "main",
            "stems": [
                {"id": stem_id, "node_id": node_id, "port_id": "audio"}
                for stem_id, node_id in (
                    ("piano_raw", "melody"),
                    ("guitar_raw", "guitar"),
                    ("guitar_level", "guitar_level"),
                    ("percussion", "drums"),
                    ("mix", "mix"),
                )
            ],
        },
    )


def set_guitar_gain(source: Path, output: Path, gain: float) -> None:
    if not (gain > 0 and gain <= 7.5):
        raise SystemExit("guitar gain must be in (0, 7.5]")
    project = load(source)
    project["graphs"]["main"]["nodes"]["guitar_level"]["parameters"]["gain"]["value"] = gain
    save(output, project)


def single_note(source: Path, output: Path) -> None:
    project = load(source)
    project["sequences"]["twinkle"] = {
        "length": "1/1",
        "notes": [
            {
                "id": "matched_e4",
                "start": "0/1",
                "duration": "1/1",
                "gate": "1/2",
                "pitch": {"kind": "degree", "value": "64"},
                "amplitude": 0.3,
            }
        ],
        "instances": [],
    }
    save(output, project)
    save(
        output.parent / "matched-note-request.json",
        {
            "stem_request_version": 1,
            "graph_id": "main",
            "stems": [
                {"id": "piano_e4", "node_id": "melody", "port_id": "audio"},
                {"id": "muted_guitar_e4", "node_id": "guitar", "port_id": "audio"},
            ],
        },
    )


def main() -> None:
    parser = argparse.ArgumentParser()
    commands = parser.add_subparsers(dest="command", required=True)
    make = commands.add_parser("create")
    make.add_argument("--piano-example", type=Path, required=True)
    make.add_argument("--percussion-example", type=Path, required=True)
    make.add_argument("--output", type=Path, required=True)
    edit = commands.add_parser("set-guitar-gain")
    edit.add_argument("--input", type=Path, required=True)
    edit.add_argument("--output", type=Path, required=True)
    edit.add_argument("--gain", type=float, required=True)
    note = commands.add_parser("single-note")
    note.add_argument("--input", type=Path, required=True)
    note.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    if args.command == "create":
        create(args.piano_example, args.percussion_example, args.output)
    elif args.command == "set-guitar-gain":
        set_guitar_gain(args.input, args.output, args.gain)
    else:
        single_note(args.input, args.output)


if __name__ == "__main__":
    main()
