#!/usr/bin/env python3
"""Render and summarize the public MP12b drive comparison Project."""

from __future__ import annotations

import argparse
import hashlib
import json
import subprocess
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
PROJECT = ROOT / "examples/early_cli/drive_effects_project.json"
OUTPUTS = (
    "dry",
    "saturation",
    "overdrive",
    "distortion",
    "explicit_preset_settings",
    "distortion_preset",
)


def run_json(binary: Path, *args: str) -> dict:
    result = subprocess.run([str(binary), *args], check=True, text=True, capture_output=True)
    return json.loads(result.stdout)


def digest(path: Path) -> str:
    hasher = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1 << 20), b""):
            hasher.update(chunk)
    return hasher.hexdigest()


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=Path("/tmp/mp12b-measurements.json"))
    args = parser.parse_args()
    binary = args.binary.resolve()
    results = []
    with tempfile.TemporaryDirectory(prefix="functone-mp12b-") as temporary:
        work = Path(temporary)
        for name in OUTPUTS:
            validation = run_json(
                binary,
                "project",
                "validate",
                str(PROJECT),
                "--profile",
                "standard",
                "--output",
                name,
                "--json",
            )
            wav = work / f"{name}.wav"
            started = time.perf_counter()
            render = run_json(
                binary,
                "project",
                "render",
                str(PROJECT),
                "--profile",
                "standard",
                "--output",
                name,
                "--stats",
                "--json",
                "-o",
                str(wav),
            )
            elapsed_ms = (time.perf_counter() - started) * 1000.0
            repeat = work / f"{name}-repeat.wav"
            subprocess.run(
                [str(binary), "project", "render", str(PROJECT), "--profile", "standard", "--output", name, "-o", str(repeat)],
                check=True,
                capture_output=True,
            )
            if digest(wav) != digest(repeat):
                raise RuntimeError(f"{name} repeat output differs")
            analysis = run_json(binary, "analyze", str(wav), "--json")
            results.append({
                "output": name,
                "valid": validation.get("valid"),
                "render_report": render,
                "analysis": analysis,
                "wav_bytes": wav.stat().st_size,
                "sha256": digest(wav),
                "process_wall_ms": elapsed_ms,
                "repeat_matches": True,
            })
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(
        json.dumps({"project": str(PROJECT), "profile": "standard", "results": results}, indent=2) + "\n"
    )
    print(args.output)


if __name__ == "__main__":
    main()
