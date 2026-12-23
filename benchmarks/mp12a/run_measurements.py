#!/usr/bin/env python3
"""Render and summarize the public MP12a Wah comparison Project."""

from __future__ import annotations

import argparse
import hashlib
import json
import subprocess
import tempfile
from pathlib import Path


ROOT = Path(__file__).resolve().parents[2]
PROJECT = ROOT / "examples/early_cli/wah_comparison_project.json"
OUTPUTS = ("dry", "manual_wah", "auto_wah_up", "auto_wah_down", "lfo_wah")


def run_json(binary: Path, *args: str) -> dict:
    result = subprocess.run([str(binary), *args], check=True, text=True, capture_output=True)
    return json.loads(result.stdout)


def digest(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=Path("/tmp/mp12a-measurements.json"))
    args = parser.parse_args()
    binary = args.binary.resolve()
    rows = []
    static_positions = []
    with tempfile.TemporaryDirectory(prefix="functone-mp12a-") as temporary:
        work = Path(temporary)
        for name in OUTPUTS:
            validate = run_json(binary, "project", "validate", str(PROJECT), "--profile", "standard", "--output", name, "--json")
            wav = work / f"{name}.wav"
            render = run_json(binary, "project", "render", str(PROJECT), "--profile", "standard", "--output", name, "--stats", "--json", "-o", str(wav))
            repeat = work / f"{name}-repeat.wav"
            subprocess.run(
                [str(binary), "project", "render", str(PROJECT), "--profile", "standard", "--output", name, "-o", str(repeat)],
                check=True,
                capture_output=True,
            )
            sha = digest(wav)
            if sha != digest(repeat):
                raise RuntimeError(f"{name} was not deterministic")
            analysis = run_json(binary, "analyze", str(wav), "--json")
            rows.append({
                "output": name,
                "validation_valid": validate.get("valid"),
                "render": render,
                "analysis": analysis,
                "wav_bytes": wav.stat().st_size,
                "sha256": sha,
                "repeat_matches": True,
            })
        template = json.loads(PROJECT.read_text())
        for position in (0.0, 0.5, 1.0):
            project = json.loads(json.dumps(template))
            points = project["graphs"]["main"]["nodes"]["pedal_position"]["parameters"]["definition"]["value"]["points"]
            for point in points:
                point["value"] = position
            fixed_project = work / f"position-{position:.1f}.json"
            fixed_project.write_text(json.dumps(project))
            wav = work / f"position-{position:.1f}.wav"
            run_json(binary, "project", "render", str(fixed_project), "--profile", "standard", "--output", "manual_wah", "--stats", "--json", "-o", str(wav))
            report = run_json(binary, "analyze", str(wav), "--json")
            stats = report["summary"]["statistics"]
            static_positions.append({
                "position": position,
                "center_frequency_hz": 350.0 * (2_000.0 / 350.0) ** position,
                "peak": stats["peak"],
                "rms": stats["rms"],
                "pcm_full_scale_count": stats["full_scale_count"],
                "sha256": digest(wav),
            })
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps({"project": str(PROJECT), "profile": "standard", "results": rows, "static_positions": static_positions}, indent=2) + "\n")
    print(args.output)


if __name__ == "__main__":
    main()
