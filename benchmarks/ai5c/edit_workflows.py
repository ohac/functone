#!/usr/bin/env python3
"""Measure managed edits and re-render loops on the 32-bar Jazz fixture."""

from __future__ import annotations

import argparse
import hashlib
import json
import statistics
import tempfile
from pathlib import Path

from run_scaling import JAZZ32, run_child, metadata, sha256


def save_json(path: Path, obj: object) -> None:
    path.write_text(json.dumps(obj, separators=(",", ":")) + "\n")


def candidates(source: Path, root: Path) -> list[dict]:
    base = json.loads(source.read_bytes())
    cases = [
        ("note_amplitude_semantic", {"action": "scale_note_amplitude", "selection": {"sequence_id": "piano_a", "note_ids": ["a-m1-1"]}, "factor": 0.5}),
        ("pitch_semantic", {"action": "transpose_notes", "selection": {"sequence_id": "piano_a", "note_ids": ["a-m1-1"]}, "semitones": 1}),
        ("gm_drum_velocity_semantic", {"action": "scale_note_amplitude", "selection": {"sequence_id": "kick_bar", "note_ids": ["kick-1"]}, "factor": 0.5}),
    ]
    result = []
    for label, operation in cases:
        path = root / f"{label}.json"
        req = root / f"{label}.request.json"
        request = {"edit_version": 1, "input_sha256": sha256(source), "operations": [operation]}
        save_json(req, request)
        result.append({"label": label, "project": path, "request": req, "semantic": True})

    gain = json.loads(source.read_bytes())
    graph = gain["graphs"]["main"]
    graph["nodes"]["final_gain"] = {
        "kind": "primitive", "op": "gain",
        "parameters": {"gain": {"kind": "literal", "value": 0.8}},
        "inputs": {"audio": {"kind": "node_output", "node": "room", "port": "audio"}},
    }
    graph["outputs"]["audio"]["source"] = {"kind": "node_output", "node": "final_gain", "port": "audio"}
    gain_path = root / "final_gain_managed_json.json"
    save_json(gain_path, gain)
    result.append({"label": "final_gain_managed_json", "project": gain_path, "semantic": False})

    effect = json.loads(source.read_bytes())
    effect["graphs"]["main"]["nodes"]["room"]["parameters"]["preset_id"]["value"] = "reverb_hall"
    effect_path = root / "reverb_hall_managed_json.json"
    save_json(effect_path, effect)
    result.append({"label": "effect_preset_managed_json", "project": effect_path, "semantic": False})
    return result


def one_workflow(binary: Path, source: Path, case: dict, root: Path, work: Path, trial: str) -> dict:
    label = case["label"]
    candidate = (root / f"{label}-{trial}.json") if case["semantic"] else case["project"]
    stem = f"{label}-{trial}"
    before_wav = root / f"{stem}-before.wav"
    after_wav = root / f"{stem}-after.wav"
    commands = []

    def do(phase: str, argv: list[str], cwd: Path = root) -> None:
        r = run_child(binary, argv, cwd, work)
        r["phase"] = phase
        commands.append(r)

    do("inspect_before", ["project", "info", str(source), "--profile", "large", "--json"])
    do("validate_before", ["project", "validate", str(source), "--profile", "large", "--json"])
    do("render_before", ["render", str(source), "--profile", "large", "--stats", "--json", "-o", str(before_wav)])
    do("analyze_before", ["analyze", str(before_wav), "--spectral", "--spectral-features", "--loudness", "--true-peak", "--json"])
    if case["semantic"]:
        do("edit_dry_run", ["project", "edit", str(source), "--edits", str(case["request"]), "--output", str(candidate), "--profile", "large", "--dry-run", "--json"])
        do("edit_save", ["project", "edit", str(source), "--edits", str(case["request"]), "--output", str(candidate), "--profile", "large", "--json"])
    else:
        commands.append({"phase": "edit", "kind": "managed_json_copy", "elapsed_seconds": None,
                         "candidate_sha256": sha256(candidate),
                         "note": "Graph operation/preset is outside current Semantic Edit v1 actions"})
    do("validate_after", ["project", "validate", str(candidate), "--profile", "large", "--json"])
    do("render_after", ["render", str(candidate), "--profile", "large", "--stats", "--json", "-o", str(after_wav)])
    do("analyze_after", ["analyze", str(after_wav), "--spectral", "--spectral-features", "--loudness", "--true-peak", "--json"])
    failures = [r for r in commands if r.get("exit_status", 0) != 0]
    return {
        "trial": trial,
        "candidate_sha256": sha256(candidate) if candidate.is_file() else None,
        "commands": commands,
        "workflow_cli_wall_seconds": sum(r.get("wall_seconds", r.get("elapsed_seconds") or 0) for r in commands),
        "workflow_cli_cpu_seconds": sum(r.get("user_cpu_seconds", 0) + r.get("system_cpu_seconds", 0) for r in commands),
        "workflow_peak_child_rss_kib": max((r.get("peak_rss_kib", 0) for r in commands), default=0),
        "all_commands_succeeded": not failures,
    }


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--binary", type=Path, required=True)
    ap.add_argument("--output", type=Path, required=True)
    ap.add_argument("--runs", type=int, default=3)
    args = ap.parse_args()
    binary = args.binary.resolve()
    result = {"harness": "AI5c Jazz edit workflow v1", "environment": metadata(binary),
              "fixture": {"path": str(JAZZ32.relative_to(JAZZ32.parents[2])), "sha256": sha256(JAZZ32), "profile": "large"}, "workflows": []}
    with tempfile.TemporaryDirectory(prefix="functone-ai5c-edits-") as td:
        root = Path(td)
        work = root / "work"
        work.mkdir()
        source = root / "jazz-source.json"
        source.write_bytes(JAZZ32.read_bytes())
        for case in candidates(source, root):
            warmup = one_workflow(binary, source, case, root, work, "warmup")
            measured = [one_workflow(binary, source, case, root, work, f"run-{i}") for i in range(1, args.runs + 1)]
            walls = [r["workflow_cli_wall_seconds"] for r in measured]
            result["workflows"].append({
                "edit": case["label"], "edit_kind": "semantic" if case["semantic"] else "managed_json",
                "warmup": warmup, "trials": measured,
                "summary": {"wall_median_min_max_seconds": [statistics.median(walls), min(walls), max(walls)],
                            "workflow_user_plus_system_cpu_median_seconds": statistics.median([r["workflow_cli_cpu_seconds"] for r in measured]),
                            "peak_child_rss_median_kib": statistics.median([r["workflow_peak_child_rss_kib"] for r in measured])},
            })
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(result, indent=2) + "\n")
    print(json.dumps({"output": str(args.output), "workflows": len(result["workflows"])}, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
