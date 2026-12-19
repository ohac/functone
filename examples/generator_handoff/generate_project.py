#!/usr/bin/env python3
"""Generate the self-contained Lantern Walk Functone Project v1 JSON."""

from __future__ import annotations

import argparse
import json
from pathlib import Path


def literal(value: object) -> dict[str, object]:
    return {"kind": "literal", "value": value}


def parameter(name: str) -> dict[str, str]:
    return {"kind": "parameter", "parameter": name}


def note_field(field: str) -> dict[str, str]:
    return {"kind": "note_field", "field": field}


def sequence_renderer(sequence: str, voice: str, envelope_release: str) -> dict[str, object]:
    return {
        "kind": "sequence_renderer",
        "mode": "per_note",
        "sequence": literal(sequence),
        "tuning": literal("twelve_tet"),
        "tempo_map": literal("main_tempo"),
        "output_channels": literal(1),
        "voice": {
            "graph": voice,
            "output": "audio",
            "arguments": {
                "frequency_hz": note_field("frequency_hz"),
                "amplitude": note_field("amplitude"),
                "frames": note_field("gate_frames"),
                "envelope_attack_frames": literal("12"),
                "envelope_release_frames": literal(envelope_release),
            },
            "inputs": {},
        },
    }


def instrument_voice(program_number: int) -> dict[str, object]:
    frame_count = {"type": {"kind": "frame_count"}}
    return {
        "parameters": {
            "frequency_hz": {"type": {"kind": "f64"}},
            "amplitude": {"type": {"kind": "f64"}},
            "frames": frame_count,
            "envelope_attack_frames": frame_count,
            "envelope_release_frames": frame_count,
        },
        "inputs": {},
        "nodes": {
            "instrument": {
                "kind": "primitive",
                "op": "gm_instrument",
                "parameters": {
                    "program_number": literal(program_number),
                    "frequency_hz": parameter("frequency_hz"),
                    "velocity": parameter("amplitude"),
                    "frames": parameter("frames"),
                },
                "inputs": {},
            }
        },
        "outputs": {
            "audio": {
                "type": {"kind": "audio"},
                "source": {"kind": "node_output", "node": "instrument", "port": "audio"},
            }
        },
    }


def percussion_voice() -> dict[str, object]:
    frame_count = {"type": {"kind": "frame_count"}}
    return {
        "parameters": {
            "note_number": {"type": {"kind": "u32"}},
            "velocity": {"type": {"kind": "f64"}},
            "frames": frame_count,
            "envelope_attack_frames": frame_count,
            "envelope_release_frames": frame_count,
        },
        "inputs": {},
        "nodes": {
            "hit": {
                "kind": "primitive",
                "op": "gm_percussion",
                "parameters": {
                    "note_number": parameter("note_number"),
                    "velocity": parameter("velocity"),
                    "frames": parameter("frames"),
                },
                "inputs": {},
            }
        },
        "outputs": {
            "audio": {
                "type": {"kind": "audio"},
                "source": {"kind": "node_output", "node": "hit", "port": "audio"},
            }
        },
    }


def make_project() -> dict[str, object]:
    melody_pitches = [72, 76, 79, 76, 74, 77, 81, 77, 72, 76, 79, 84, 81, 79, 76, 72]
    melody = [
        {
            "id": f"lead_{index + 1:02d}",
            "start": f"{index}/1",
            "duration": "1/1",
            "gate": "9/10",
            "pitch": {"kind": "degree", "value": str(pitch)},
            "amplitude": 0.22 if index % 4 == 0 else 0.16,
        }
        for index, pitch in enumerate(melody_pitches)
    ]
    bass = [
        {
            "id": f"bass_{index + 1:02d}",
            "start": f"{index * 4}/1",
            "duration": "4/1",
            "gate": "19/5",
            "pitch": {"kind": "degree", "value": str(pitch)},
            "amplitude": 0.30,
        }
        for index, pitch in enumerate([48, 43, 45, 40])
    ]
    drum_notes = [
        ("kick_1", "0/1", "1/2", 36, 0.56),
        ("hat_1", "1/2", "1/4", 42, 0.22),
        ("snare_1", "1/1", "1/2", 38, 0.42),
        ("hat_2", "3/2", "1/4", 42, 0.24),
    ]
    beat_notes = [
        {
            "id": note_id,
            "start": start,
            "duration": duration,
            "gate": duration,
            "pitch": {"kind": "gm_percussion", "value": note_number},
            "amplitude": amplitude,
        }
        for note_id, start, duration, note_number, amplitude in drum_notes
    ]

    main_nodes: dict[str, object] = {
        "keys": sequence_renderer("melody", "gm_ep_voice", "4800"),
        "bass": sequence_renderer("bass_line", "gm_bass_voice", "720"),
        "drums": {
            "kind": "sequence_renderer",
            "mode": "per_note",
            "sequence": literal("drum_song"),
            "tuning": literal("twelve_tet"),
            "tempo_map": literal("main_tempo"),
            "output_channels": literal(1),
            "voice": {
                "graph": "gm_drum_voice",
                "output": "audio",
                "arguments": {
                    "note_number": note_field("gm_percussion_note_number"),
                    "velocity": note_field("amplitude"),
                    "frames": note_field("gate_frames"),
                    "envelope_attack_frames": literal("12"),
                    "envelope_release_frames": literal("1200"),
                },
                "inputs": {},
            },
        },
        "stereo_mix": {
            "kind": "primitive",
            "op": "mix_matrix",
            "parameters": {
                "matrix": literal([[0.55, 0.42, 0.24], [0.50, 0.46, 0.24]])
            },
            "inputs": {
                "audio": [
                    {"kind": "node_output", "node": node, "port": "audio"}
                    for node in ("keys", "bass", "drums")
                ]
            },
        },
    }

    return {
        "format_version": 1,
        "metadata": {
            "name": "Lantern Walk",
            "description": "A deterministic four-bar instrumental sketch for Generator handoff.",
        },
        "settings": {"sample_rate": 48000},
        "tunings": {
            "twelve_tet": {
                "kind": "equal_divisions",
                "name": "12-TET A440",
                "reference_hz": 440.0,
                "reference_degree": "69",
                "period_ratio": {"kind": "rational", "value": "2/1"},
                "divisions": 12,
            }
        },
        "tempo_maps": {"main_tempo": {"base_bpm": "100/1", "changes": []}},
        "sequences": {
            "melody": {"length": "16/1", "notes": melody, "instances": []},
            "bass_line": {"length": "16/1", "notes": bass, "instances": []},
            "drum_beat": {"length": "2/1", "notes": beat_notes, "instances": []},
            "drum_song": {
                "length": "16/1",
                "notes": [],
                "instances": [
                    {"id": "beat_repeat", "sequence": "drum_beat", "start": "0/1", "repeat": 8}
                ],
            },
        },
        "graphs": {
            "main": {
                "parameters": {},
                "inputs": {},
                "nodes": main_nodes,
                "outputs": {
                    "audio": {
                        "type": {"kind": "audio"},
                        "source": {"kind": "node_output", "node": "stereo_mix", "port": "audio"},
                    }
                },
            },
            "gm_ep_voice": instrument_voice(5),
            "gm_bass_voice": instrument_voice(34),
            "gm_drum_voice": percussion_voice(),
        },
    }


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--output",
        type=Path,
        help="destination Project JSON (default: project.json next to this script)",
    )
    args = parser.parse_args()
    output = args.output or Path(__file__).resolve().with_name("project.json")
    output.parent.mkdir(parents=True, exist_ok=True)
    output.write_text(json.dumps(make_project(), indent=2, sort_keys=True) + "\n", encoding="utf-8")
    print(f"wrote {output}")


if __name__ == "__main__":
    main()
