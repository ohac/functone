#!/usr/bin/env python3
"""Measure full-project edit/re-render and five-Node-Tap edit workflows.

All edited Projects, WAVs and profiling sidecars are created in a TemporaryDirectory.
The source fixtures under examples/ are read only.
"""

from __future__ import annotations

import argparse
import hashlib
import importlib.util
import json
import statistics
import tempfile
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parents[2]
spec = importlib.util.spec_from_file_location("ai5a_harness", ROOT / "benchmarks/ai5a/run.py")
assert spec and spec.loader
ai5a = importlib.util.module_from_spec(spec)
spec.loader.exec_module(ai5a)

STEMS = ("piano", "bass", "drums", "balance", "room")


def digest(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def summarize(rows: list[dict[str, Any]]) -> dict[str, Any]:
    values = [float(row["wall_seconds"]) for row in rows]
    return {
        "runs": len(rows),
        "wall_seconds": {"median": statistics.median(values), "min": min(values), "max": max(values)},
        "peak_rss_kib_median": statistics.median(row["peak_rss_kib"] for row in rows),
        "artifacts_by_trial": [row.get("artifacts", []) for row in rows],
    }


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--runs", type=int, default=3)
    args = parser.parse_args()
    binary = args.binary.resolve()
    if args.runs < 1 or not binary.is_file():
        parser.error("--runs must be positive and --binary must exist")

    samples: list[dict[str, Any]] = []
    with tempfile.TemporaryDirectory(prefix="functone-ai5b1-workflows-") as temp_name:
        temp = Path(temp_name)
        outputs = temp / "out"
        outputs.mkdir()
        jazz_source = ROOT / "examples/early_cli/jazz_demo_32bars_project.json"
        blue_source = ROOT / "examples/ai1c_trials/frequency_of_blue.json"
        jazz = temp / "jazz.json"
        blue = temp / "frequency_of_blue.json"
        jazz.write_bytes(jazz_source.read_bytes())
        blue.write_bytes(blue_source.read_bytes())

        jazz_gain = json.loads(jazz.read_bytes())
        graph = jazz_gain["graphs"]["main"]
        graph["nodes"]["master_gain"] = {
            "kind": "primitive", "op": "gain",
            "parameters": {"gain": {"kind": "literal", "value": 0.9}},
            "inputs": {"audio": {"kind": "node_output", "node": "room", "port": "audio"}},
        }
        graph["outputs"]["audio"]["source"] = {
            "kind": "node_output", "node": "master_gain", "port": "audio"
        }
        jazz_gain_path = temp / "jazz-gain.json"
        jazz_gain_path.write_text(json.dumps(jazz_gain, indent=2) + "\n")

        jazz_note = json.loads(jazz.read_bytes())
        note = jazz_note["sequences"]["piano_a"]["notes"][0]
        before_amplitude = note["amplitude"]
        note["amplitude"] = before_amplitude * 0.9
        jazz_note_path = temp / "jazz-note.json"
        jazz_note_path.write_text(json.dumps(jazz_note, indent=2) + "\n")

        blue_changed = json.loads(blue.read_bytes())
        balance = blue_changed["graphs"]["main"]["nodes"]["balance"]["parameters"]["matrix"]["value"]
        # The third input (drums) occupies matrix columns 4 and 5 in the
        # interleaved stereo input vector. Row 0/column 4 is zero in the
        # fixture, so scale the active left/right drum coefficients.
        balance[0][5] *= 0.9
        balance[1][4] *= 0.9
        blue_changed_path = temp / "frequency-of-blue-mix.json"
        blue_changed_path.write_text(json.dumps(blue_changed, indent=2) + "\n")
        request = temp / "stems.json"
        request.write_text(json.dumps({
            "stem_request_version": 1, "graph_id": "main",
            "stems": [{"id": item, "node_id": item, "port_id": "audio"} for item in STEMS],
        }) + "\n")

        def call(label: str, argv: list[str], trial: int, warmup: bool) -> dict[str, Any]:
            row = ai5a.run_one(binary, argv, ROOT, temp, f"{label}-{trial}-{int(warmup)}", True)
            row.update({"workload": label, "trial": trial, "warmup": warmup})
            if "-o" in argv:
                output_path = Path(argv[argv.index("-o") + 1])
                if output_path.is_file():
                    row["single_output_artifact"] = ai5a.artifact_info(output_path)
            if row["exit_status"] != 0:
                raise RuntimeError(f"{label} failed: {row.get('stderr_tail')}")
            samples.append(row)
            return row

        for label, source, options in (
            ("B08_jazz_final_gain", jazz, []),
            ("B08_jazz_final_gain", jazz_gain_path, []),
            ("B09_jazz_note_amplitude", jazz, []),
            ("B09_jazz_note_amplitude", jazz_note_path, []),
        ):
            for trial in range(args.runs + 1):
                warmup = trial == 0
                out = outputs / f"{label}-{digest(source)[:8]}-{trial}.wav"
                row = call(label, ["render", str(source), "--profile", "large", "--stats", "--json", "-o", str(out), *options], trial, warmup)
                row["project_sha256"] = digest(source)
        for trial in range(args.runs + 1):
            warmup = trial == 0
            for label, source in (("B10_fblue_stems_before", blue), ("B10_fblue_stems_mix_changed", blue_changed_path)):
                out = outputs / f"{label}-{trial}"
                row = call(label, ["stems", "render", str(source), "--request", str(request), "--output-dir", str(out), "--json"], trial, warmup)
                row["project_sha256"] = digest(source)

        groups: dict[str, dict[str, list[dict[str, Any]]]] = {}
        for row in samples:
            if row["warmup"]:
                continue
            name = row["workload"]
            project_hash = row["project_sha256"]
            groups.setdefault(name, {}).setdefault(project_hash, []).append(row)
        summary = {
            name: {project_hash: summarize(rows) for project_hash, rows in project_rows.items()}
            for name, project_rows in groups.items()
        }
        result = {
            "schema_version": 1,
            "milestone": "AI5b.1 large-project edit workflow profiling",
            "runs": args.runs,
            "warmups": 1,
            "fixture_hashes": {"jazz_source": digest(jazz_source), "frequency_of_blue_source": digest(blue_source)},
            "edit_notes": {
                "B08": "Managed temporary project adds gain=0.9 after the existing room Node, rewiring only the selected Graph Output; this isolates an added downstream linear Gain stage.",
                "B09": f"Managed temporary project scales first piano_a Note amplitude from {before_amplitude} to {note['amplitude']}; this authored Sequence Definition may be shared by multiple renderer occurrences.",
                "B10": "Managed temporary project scales the active balance matrix coefficients for the drums input by 0.9 (row 0/column 5 and row 1/column 4); piano/bass/drums source taps should stay byte-identical; balance and room depend downstream.",
            },
            "summary": summary,
            "samples": samples,
        }
        args.output.parent.mkdir(parents=True, exist_ok=True)
        args.output.write_text(json.dumps(result, indent=2, sort_keys=True) + "\n")
    print(f"results: {args.output}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
