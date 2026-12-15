#!/usr/bin/env python3
"""Compare baseline and bounded-range WAV analysis phase profiles."""

from __future__ import annotations

import argparse
import hashlib
import importlib.util
import json
import tempfile
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parents[2]
SPEC = importlib.util.spec_from_file_location(
    "ai5c_scaling", ROOT / "benchmarks/ai5c/run_scaling.py"
)
assert SPEC and SPEC.loader
AI5C = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(AI5C)


def file_sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for block in iter(lambda: stream.read(1 << 20), b""):
            digest.update(block)
    return digest.hexdigest()


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--before", type=Path, required=True)
    parser.add_argument("--after", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--runs", type=int, default=5)
    args = parser.parse_args()

    binaries = {"baseline": args.before.resolve(), "bounded_range": args.after.resolve()}
    result: dict[str, Any] = {
        "harness": "AI5e WAV range phase profile v1",
        "measurement_policy": {
            "warmups": 1,
            "measured_runs": args.runs,
            "retain_all_trials": True,
            "sequential_child_processes": True,
            "profiled_release_binary": True,
        },
        "binaries": {
            name: {
                "path_label": name,
                "sha256": file_sha256(binary),
                "commit": "baseline 41c7489f972f8a04740a3438f55971addccf0348"
                if name == "baseline"
                else "AI5e working tree based on 41c7489f972f8a04740a3438f55971addccf0348",
            }
            for name, binary in binaries.items()
        },
        "environment": {
            **AI5C.metadata(next(iter(binaries.values()))),
            "binary": "profile binary SHA-256 is recorded under binaries",
            "source_revision_note": "baseline source commit plus the AI5e change for bounded_range",
        },
        "workloads": [],
    }

    with tempfile.TemporaryDirectory(prefix="functone-ai5e-profile-") as temp:
        root = Path(temp)
        wav_dir = root / "wav"
        wav_dir.mkdir()
        work = root / "children"
        work.mkdir()
        fixtures = {}
        for minutes in (1, 3, 5, 10):
            path = wav_dir / f"synthetic-{minutes}m-stereo-48k-pcm16.wav"
            fixtures[minutes] = {"path": path, **AI5C.make_wav(path, minutes)}

        for name, binary in binaries.items():
            for minutes in (1, 3, 5, 10):
                fixture = fixtures[minutes]
                late_start = minutes * 60 - 4
                for mode, range_args in (
                    ("full", []),
                    ("late_4s", ["--range", f"{late_start}s:{minutes * 60}s"]),
                ):
                    options = [
                        "--spectral",
                        "--spectral-features",
                        "--loudness",
                        "--true-peak",
                        "--json",
                        *range_args,
                    ]
                    workload = {
                        "binary_label": name,
                        "fixture_minutes": minutes,
                        "mode": mode,
                        "wav_bytes": fixture["bytes"],
                        "wav_frames": fixture["frames"],
                        "wav_sha256": fixture["sha256"],
                        "selected_frames": fixture["frames"]
                        if mode == "full"
                        else 4 * fixture["sample_rate"],
                        "command": ["analyze", "<generated-wav>", *options],
                        "measurements": AI5C.collect(
                            binary,
                            ["analyze", str(fixture["path"]), *options],
                            ROOT,
                            work,
                            args.runs,
                            profiling=True,
                        ),
                    }
                    result["workloads"].append(workload)

        for workload in result["workloads"]:
            for row in workload["measurements"]["runs"]:
                row["args"] = [
                    arg.replace(str(root), "$TMP") for arg in row["args"]
                ]

    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(result, indent=2) + "\n")
    print(json.dumps({"output": str(args.output), "workloads": len(result["workloads"])}))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
