#!/usr/bin/env python3
"""Recheck a T03-derived ~195 s Project under Large and Native profiles."""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import pathlib
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parents[2]


def sha(path: pathlib.Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(block)
    return digest.hexdigest()


def run(binary: pathlib.Path, args: list[str], label: str, output: pathlib.Path) -> dict:
    result = subprocess.run([str(binary), *args], capture_output=True, text=True, check=False)
    (output / f"{label}.stdout.json").write_text(result.stdout)
    (output / f"{label}.stderr.txt").write_text(result.stderr)
    try:
        report = json.loads(result.stdout)
    except json.JSONDecodeError:
        report = None
    return {"exit_code": result.returncode, "report": report, "stderr": result.stderr[:4000]}


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", type=pathlib.Path, required=True)
    parser.add_argument("--source-project", type=pathlib.Path, required=True)
    parser.add_argument("--stems-request", type=pathlib.Path, required=True)
    parser.add_argument("--output-dir", type=pathlib.Path, required=True)
    args = parser.parse_args()
    args.output_dir.mkdir(parents=True, exist_ok=True)
    if any(args.output_dir.iterdir()):
        parser.error("--output-dir must be empty")

    sys.dont_write_bytecode = True
    sys.path.insert(0, str(ROOT))
    from benchmarks.ai6b3b.run_benchmarks import make_t03_repeat

    project = args.output_dir / "t03-repeat3.json"
    make_t03_repeat(args.source_project, project, 3)
    project_data = json.loads(project.read_text())

    large = run(
        args.binary,
        ["validate", str(project), "--profile", "large", "--json"],
        "validate-large",
        args.output_dir,
    )
    native = run(
        args.binary,
        ["validate", str(project), "--profile", "native_authoring", "--json"],
        "validate-native",
        args.output_dir,
    )
    wav = args.output_dir / "t03-repeat3-native.wav"
    render = run(
        args.binary,
        ["render", str(project), "--profile", "native_authoring", "--format", "pcm24", "--stats", "--json", "-o", str(wav)],
        "render-native",
        args.output_dir,
    )

    request = json.loads(args.stems_request.read_text())
    request["stems"].append({"id": "final_master", "node_id": "master_limiter", "port_id": "audio"})
    request_path = args.output_dir / "t03-six-roots-request.json"
    request_path.write_text(json.dumps(request, indent=2) + "\n")
    stem_output = args.output_dir / "t03-native-six-roots"
    stems = run(
        args.binary,
        ["stems", "render", str(project), "--request", str(request_path), "--output-dir", str(stem_output), "--profile", "native_authoring", "--format", "pcm24", "--json"],
        "stems-native-six-roots",
        args.output_dir,
    )

    summary = {
        "source_commit": "0afa7279392a269ffc427b410f310ef382debc30",
        "binary_sha256": sha(args.binary),
        "fixture": "AI6b.3b make_t03_repeat(source, repeat=3)",
        "project_sha256": sha(project),
        "source_rate": project_data["settings"]["sample_rate"],
        "repeat_count": 3,
        "validation_large": large,
        "validation_native_authoring": native,
        "full_render_native_authoring": render,
        "full_wav_sha256": sha(wav) if wav.is_file() else None,
        "stem_root_count": len(request["stems"]),
        "stem_roots": [{"id": item["id"], "node_id": item["node_id"], "port_id": item["port_id"]} for item in request["stems"]],
        "stems_native_authoring": stems,
        "note": "Resource failures preserve fail-fast partial reports; only successful Native preflight is a complete project plan.",
    }
    (args.output_dir / "summary.json").write_text(json.dumps(summary, indent=2) + "\n")
    print(json.dumps({
        "project_sha256": summary["project_sha256"],
        "binary_sha256": summary["binary_sha256"],
        "large_valid": (large["report"] or {}).get("valid"),
        "native_valid": (native["report"] or {}).get("valid"),
        "native_render_status": (render["report"] or {}).get("status"),
        "native_stem_exit_code": stems["exit_code"],
        "summary_path": str(args.output_dir / "summary.json"),
    }, indent=2))
    return 0 if (native["report"] or {}).get("valid") and (render["report"] or {}).get("status") == "success" else 1


if __name__ == "__main__":
    raise SystemExit(main())
