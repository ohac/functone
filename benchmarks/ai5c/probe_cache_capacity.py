#!/usr/bin/env python3
"""Bounded profiling probes for the AI5b.3 GM Source cache limits."""

from __future__ import annotations

import argparse
import json
import tempfile
from pathlib import Path

from run_scaling import JAZZ32, collect, make_project, metadata, sha256


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--binary", type=Path, required=True)
    ap.add_argument("--output", type=Path, required=True)
    args = ap.parse_args()
    binary = args.binary.resolve()
    result = {"harness": "AI5c bounded GM cache probes v1", "environment": metadata(binary), "probes": []}
    with tempfile.TemporaryDirectory(prefix="functone-ai5c-cap-") as td:
        root = Path(td)
        work = root / "work"
        work.mkdir()

        varied = root / "capacity-duration-variant.json"
        project_sha = make_project(JAZZ32, varied, 3, True)
        project = json.loads(varied.read_bytes())
        scales = ("1/1", "1/2", "2/3", "3/4", "4/5", "5/6")
        for name in ("piano_song_32", "guitar_song_32", "bass_song_32"):
            for i, instance in enumerate(project["sequences"][name]["instances"]):
                instance["time_scale"] = scales[i % len(scales)]
        varied.write_text(json.dumps(project, separators=(",", ":")) + "\n")
        project_sha = sha256(varied)
        result["probes"].append(run_probe("many-duration-keys", binary, varied, project_sha, root, work))

        oversize = root / "single-oversize-source.json"
        make_project(JAZZ32, oversize, 1, False)
        project = json.loads(oversize.read_bytes())
        note = project["sequences"]["piano_a"]["notes"][0]
        note["duration"] = "48/1"
        note["gate"] = "1/1"
        oversize.write_text(json.dumps(project, separators=(",", ":")) + "\n")
        result["probes"].append(run_probe("long-note-single-entry-candidate", binary, oversize, sha256(oversize), root, work))

    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(result, indent=2) + "\n")
    print(json.dumps({"output": str(args.output), "probes": len(result["probes"])}, indent=2))
    return 0


def run_probe(label: str, binary: Path, project: Path, project_sha: str,
              root: Path, work: Path) -> dict:
    validate = collect(binary, ["project", "validate", str(project), "--profile", "large", "--json"], root, work, 1)
    row = {"fixture": label, "project_sha256": project_sha, "validate": validate}
    if validate["runs"][-1]["exit_status"] == 0:
        output = root / f"{label}.wav"
        row["render"] = collect(binary, ["render", str(project), "--profile", "large", "-o", str(output), "--json"], root, work, 1, profiling=True)
    return row


if __name__ == "__main__":
    raise SystemExit(main())
