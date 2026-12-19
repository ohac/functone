#!/usr/bin/env python3
"""Measure the T03-derived long Full Render and six-root Stem boundary."""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import pathlib
import platform
import shutil
import statistics
import subprocess
import sys
import time

ROOT = pathlib.Path(__file__).resolve().parents[2]
sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT))
from benchmarks.ai6b3b.run_benchmarks import child, make_t03_repeat, sha  # noqa: E402


def summarize(rows: list[dict]) -> dict:
    summary = {}
    for key in ("wall_seconds", "user_cpu_seconds", "system_cpu_seconds", "peak_rss_kib"):
        values = [float(row[key]) for row in rows]
        summary[key] = {"min": min(values), "median": statistics.median(values), "max": max(values)}
    return summary


def run(binary: pathlib.Path, arguments: list[str], output: pathlib.Path, label: str) -> dict:
    row = child(binary, arguments, output, label)
    (output / f"{label}.stdout.json").write_text(
        json.dumps(row.get("report"), indent=2, sort_keys=True) + "\n"
    )
    row.pop("report", None)
    return row


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", type=pathlib.Path, required=True)
    parser.add_argument("--source-project", type=pathlib.Path, required=True)
    parser.add_argument("--stems-request", type=pathlib.Path, required=True)
    parser.add_argument("--output-dir", type=pathlib.Path, required=True)
    parser.add_argument("--runs", type=int, default=3)
    args = parser.parse_args()
    if args.runs < 3:
        parser.error("--runs must be at least 3")
    binary = args.binary.resolve()
    source = args.source_project.resolve()
    stem_source = args.stems_request.resolve()
    if not binary.is_file() or not source.is_file() or not stem_source.is_file():
        parser.error("Binary, source Project, and Stem request must exist")
    out = args.output_dir.resolve()
    if out.exists() and any(out.iterdir()):
        parser.error("--output-dir must be absent or empty")
    out.mkdir(parents=True, exist_ok=True)

    project = out / "t03-repeat3.json"
    make_t03_repeat(source, project, 3)
    stem_request = json.loads(stem_source.read_text())
    stem_request.setdefault("stems", []).append(
        {"id": "final_master", "node_id": "master_limiter", "port_id": "audio"}
    )
    request_path = out / "t03-six-roots-request.json"
    request_path.write_text(json.dumps(stem_request, indent=2, sort_keys=True) + "\n")
    if len(stem_request["stems"]) != 6:
        parser.error(f"expected six requested roots, got {len(stem_request['stems'])}")

    limits = {}
    for profile in ("large", "native_authoring"):
        row = run(binary, ["limits", "--profile", profile, "--json"], out, f"limits-{profile}")
        limits[profile] = json.loads((out / f"limits-{profile}.stdout.json").read_text())

    validations = {}
    for profile in ("large", "native_authoring"):
        validations[profile] = run(
            binary,
            ["validate", str(project), "--profile", profile, "--json"],
            out,
            f"validate-{profile}",
        )

    large_wav = out / "full-large-rejected.wav"
    large_render = run(
        binary,
        ["render", str(project), "--profile", "large", "--format", "pcm24", "--json", "-o", str(large_wav)],
        out,
        "full-large-rejected",
    )
    large_render["artifact_created"] = large_wav.is_file()

    # Final Full Render: explicit Native profile. Retain the measured WAVs
    # outside the repository so their bytes and hashes can be inspected.
    render_runs = []
    for index in range(args.runs + 1):
        label = "full-warmup" if index == 0 else f"full-run{index}"
        wav = out / f"{label}.wav"
        row = run(
            binary,
            ["render", str(project), "--profile", "native_authoring", "--format", "pcm24", "--stats", "--json", "-o", str(wav)],
            out,
            label,
        )
        if wav.is_file():
            row["artifact"] = {"bytes": wav.stat().st_size, "sha256": sha(wav)}
        render_runs.append(row)

    # Six-root attempts are intentionally allowed to return the existing
    # Resource rejection. Each is a separate child process.
    stem_runs = []
    for index in range(args.runs):
        label = f"stems-native-run{index + 1}"
        stem_dir = out / f"{label}-output"
        row = run(
            binary,
            ["stems", "render", str(project), "--request", str(request_path), "--output-dir", str(stem_dir), "--profile", "native_authoring", "--format", "pcm24", "--json"],
            out,
            label,
        )
        row["output_dir_exists"] = stem_dir.exists()
        row["artifact_bytes"] = sum(p.stat().st_size for p in stem_dir.iterdir() if p.is_file()) if stem_dir.exists() else 0
        stem_runs.append(row)

    first_report = json.loads((out / "full-run1.stdout.json").read_text())
    final_stem_report = json.loads((out / "stems-native-run1.stdout.json").read_text())
    result = {
        "schema_version": 1,
        "task": "AI7b initial long-form multi-output measurement",
        "source_commit": subprocess.run(["git", "rev-parse", "HEAD"], cwd=ROOT, capture_output=True, text=True, check=True).stdout.strip(),
        "binary_sha256": sha(binary),
        "cli_version": subprocess.run([str(binary), "--version"], capture_output=True, text=True, check=True).stdout.strip(),
        "host": {"os": platform.platform(), "machine": platform.machine(), "cpu_count": os.cpu_count(), "python": platform.python_version()},
        "fixture": {"description": "T03 arrangement repeated 3 times with AI6b3b helper", "sample_rate": 48000,
                    "source_project_sha256": sha(source), "derived_project_sha256": sha(project),
                    "derived_project_bytes": project.stat().st_size, "stem_request_sha256": sha(request_path),
                    "repeat_count": 3, "root_count": 6,
                    "roots": [{k: s.get(k) for k in ("id", "node_id", "port_id")} for s in stem_request["stems"]]},
        "limits": limits,
        "validation": validations,
        "large_full_render_attempt": large_render,
        "full_render": {"warmup": render_runs[0], "runs": render_runs[1:],
                        "summary": summarize(render_runs[1:]), "cli_report": first_report,
                        "repeat_hashes": [r.get("artifact", {}).get("sha256") for r in render_runs[1:]]},
        "six_root_stems": {"runs": stem_runs, "summary": summarize(stem_runs), "cli_report": final_stem_report},
        "method": "One ordinary Release binary; Linux fork/exec+wait4 child timing/RSS; one Full Render warmup then independent measured children; six-root rejection measured in independent children; no profiler or resource override.",
        "limitations": ["Resource Usage is an admission estimate, not measured heap/RSS.", "One host and one fixture do not establish general long-form or RAM guarantees."],
    }
    (out / "results.json").write_text(json.dumps(result, indent=2, sort_keys=True) + "\n")
    print(json.dumps({"binary_sha256": result["binary_sha256"], "project_sha256": result["fixture"]["derived_project_sha256"],
                      "full_hashes": result["full_render"]["repeat_hashes"],
                      "stem_diagnostics": final_stem_report.get("diagnostics"), "results": str(out / "results.json")}, indent=2))
    large_report = json.loads((out / "full-large-rejected.stdout.json").read_text())
    large_has_resource_rejection = any(
        diagnostic.get("code") == "resource_limit_exceeded"
        for diagnostic in large_report.get("diagnostics", [])
    )
    return 0 if len(set(result["full_render"]["repeat_hashes"])) == 1 and all(r["exit_status"] != 0 for r in stem_runs) and large_render["exit_status"] != 0 and large_has_resource_rejection else 1


if __name__ == "__main__":
    raise SystemExit(main())
