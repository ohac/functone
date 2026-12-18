#!/usr/bin/env python3
"""Alternate baseline/candidate Node-output lifetime measurements."""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import pathlib
import platform
import statistics
import subprocess
import sys
import tempfile
import time

sys.dont_write_bytecode = True
ROOT = pathlib.Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT))
from benchmarks.ai6b3b.run_benchmarks import (  # noqa: E402
    branch_project,
    child,
    compact_render_run,
    host_info,
    sine_project,
    write_project,
)
from benchmarks.ai5c.run_scaling import JAZZ32, make_project  # noqa: E402


def sha(path: pathlib.Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(block)
    return digest.hexdigest()


def load(path: pathlib.Path):
    return json.loads(path.read_text())


def summarize(rows):
    fields = ("wall_seconds", "user_cpu_seconds", "system_cpu_seconds", "peak_rss_kib")
    summary = {}
    for field in fields:
        samples = [row[field] for row in rows]
        summary[field] = {
            "min": min(samples),
            "median": statistics.median(samples),
            "max": max(samples),
            "samples": samples,
        }
    hashes = [row.get("artifact", {}).get("sha256") or row.get("artifact_set_sha256") for row in rows]
    summary["output_hashes"] = hashes
    summary["hash_consistent"] = bool(hashes) and len(set(hashes)) == 1
    return summary


def command_for(binary, case, temp, label):
    project = case["project"]
    if case["kind"] == "stems":
        out_dir = temp / f"{label}-stems"
        cmd = [str(binary), "stems", "render", str(project), "--request", str(case["request"]),
               "--output-dir", str(out_dir), "--profile", "large", "--format", "pcm24", "--stats", "--json"]
        return cmd, None, out_dir
    output = temp / f"{label}.wav"
    cmd = [str(binary), "render", str(project), "--profile", "large", "--format", "pcm24", "--stats", "--json", "-o", str(output)]
    return cmd, output, None


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--baseline", type=pathlib.Path, required=True)
    parser.add_argument("--candidate", type=pathlib.Path, required=True)
    parser.add_argument("--t03-project", type=pathlib.Path, required=True)
    parser.add_argument("--t03-stems", type=pathlib.Path, required=True)
    parser.add_argument("--output", type=pathlib.Path, required=True)
    parser.add_argument("--runs", type=int, default=3)
    parser.add_argument("--only", action="append", help="measure only this named workload; may be repeated")
    parser.add_argument("--task", default="AI6b.4a")
    parser.add_argument(
        "--comparison",
        default="baseline vs last-consumer output release candidate",
    )
    args = parser.parse_args()
    if args.runs < 3:
        parser.error("--runs must be at least 3")
    binaries = {"baseline": args.baseline.resolve(), "candidate": args.candidate.resolve()}
    for binary in binaries.values():
        if not binary.is_file():
            parser.error(f"binary not found: {binary}")
    if not args.t03_project.is_file() or not args.t03_stems.is_file():
        parser.error("T03 Project or Stem request is missing")

    result = {
        "schema_version": 1,
        "task": args.task,
        "comparison": args.comparison,
        "profile": "Native Release, large Resource Profile, PCM24",
        "warmups_per_binary_and_workload": 1,
        "measured_runs_per_binary_and_workload": args.runs,
        "host": host_info(binaries["baseline"]),
        "binaries": {name: {"path": str(path), "sha256": sha(path)} for name, path in binaries.items()},
        "inputs": {
            "t03_project_sha256": sha(args.t03_project),
            "t03_stem_request_sha256": sha(args.t03_stems),
        },
        "method": "Linux fork/exec + wait4, one CLI process per measurement; workload runs alternate baseline/candidate; ordinary Release binary, no allocator instrumentation",
        "execution_order": [],
        "workloads": {},
    }

    with tempfile.TemporaryDirectory(prefix="functone-ai6b4a-") as temp_name:
        temp = pathlib.Path(temp_name)
        cases = {}
        cases["gain_chain_16_30s"] = {"kind": "render", "project": temp / "gain16.json"}
        write_project(cases["gain_chain_16_30s"]["project"], sine_project(30 * 48_000, 16))
        cases["gain_chain_3_300s"] = {"kind": "render", "project": temp / "gain300.json"}
        write_project(cases["gain_chain_3_300s"]["project"], sine_project(300 * 48_000, 3))
        cases["four_branch_mix_30s"] = {"kind": "render", "project": temp / "branch4.json"}
        write_project(cases["four_branch_mix_30s"]["project"], branch_project(30 * 48_000, 4))
        cases["T03_final"] = {"kind": "render", "project": args.t03_project.resolve()}
        stem_request = load(args.t03_stems)
        stem_request["stems"].append({"id": "final_master", "node_id": "master_limiter", "port_id": "audio"})
        six_roots_request = temp / "t03_six_roots.json"
        write_project(six_roots_request, stem_request)
        cases["T03_six_roots"] = {
            "kind": "stems", "project": args.t03_project.resolve(), "request": six_roots_request,
        }
        jazz = temp / "jazz192.json"
        make_project(JAZZ32, jazz, blocks=3, varied=False)
        cases["jazz_192s"] = {"kind": "render", "project": jazz}
        if args.only:
            unknown = set(args.only) - cases.keys()
            if unknown:
                parser.error(f"unknown workload name(s): {', '.join(sorted(unknown))}")
            cases = {name: case for name, case in cases.items() if name in args.only}

        for name, case in cases.items():
            input_path = case["request"] if case["kind"] == "stems" else case["project"]
            case["plan"] = {}
            for binary_name, binary in binaries.items():
                preflight = child(binary, ["validate", str(case["project"]), "--profile", "large", "--json"], temp, f"{name}-{binary_name}-preflight")
                report = preflight.get("report") if isinstance(preflight.get("report"), dict) else {}
                case["plan"][binary_name] = {
                    "exit_status": preflight["exit_status"],
                    "project_sha256": sha(case["project"]),
                    "resource_usage": report.get("resource_usage"),
                    "render_plan": report.get("render_plan"),
                    "diagnostics": report.get("diagnostics"),
                }
                if preflight["exit_status"] != 0 or report.get("valid") is not True:
                    raise SystemExit(f"preflight failed for {name}/{binary_name}")

            outputs = {binary_name: [] for binary_name in binaries}
            for binary_name in binaries:
                label = f"{name}-{binary_name}-warmup"
                cmd, wav, stem_dir = command_for(binaries[binary_name], case, temp, label)
                row = child(binaries[binary_name], cmd[1:], temp, label)
                row = compact_render_run(row, wav, stem_dir)
                result["execution_order"].append(label)
                outputs[binary_name].append({"warmup": True, **row})
                if row["exit_status"] != 0:
                    raise SystemExit(f"warmup render failed: {label}")
                if stem_dir:
                    import shutil
                    shutil.rmtree(stem_dir)
                if wav:
                    wav.unlink(missing_ok=True)

            for index in range(args.runs):
                order = ("baseline", "candidate") if index % 2 == 0 else ("candidate", "baseline")
                for binary_name in order:
                    label = f"{name}-{binary_name}-run{index + 1}"
                    cmd, wav, stem_dir = command_for(binaries[binary_name], case, temp, label)
                    row = child(binaries[binary_name], cmd[1:], temp, label)
                    row = compact_render_run(row, wav, stem_dir)
                    result["execution_order"].append(label)
                    outputs[binary_name].append(row)
                    if row["exit_status"] != 0:
                        raise SystemExit(f"render failed: {label}")
                    if stem_dir:
                        import shutil
                        shutil.rmtree(stem_dir)
                    if wav:
                        wav.unlink(missing_ok=True)

            workload = {
                "project_sha256": sha(case["project"]),
                "project_bytes": case["project"].stat().st_size,
                "kind": case["kind"],
                "resource_plan": case["plan"],
                "by_binary": {},
            }
            for binary_name, rows in outputs.items():
                warmup = rows[0]
                measured = rows[1:]
                summary = summarize(measured)
                if case["kind"] == "stems":
                    artifacts = measured[0].get("artifacts", [])
                    summary["output_count"] = measured[0].get("stem_count")
                    summary["output_bytes_median"] = statistics.median(
                        row.get("artifact_total_bytes", 0) for row in measured
                    )
                    summary["artifact_hashes"] = artifacts
                    summary["manifest_artifact_consistent"] = all(
                        row.get("manifest_artifact_consistency") is True for row in measured
                    )
                else:
                    summary["output_frames"] = measured[0].get("artifact", {}).get("frames")
                    summary["output_bytes"] = measured[0].get("artifact", {}).get("bytes")
                    summary["output_sha256"] = measured[0].get("artifact", {}).get("sha256")
                workload["by_binary"][binary_name] = {
                    "warmup": {key: warmup.get(key) for key in ("wall_seconds", "user_cpu_seconds", "system_cpu_seconds", "peak_rss_kib")},
                    "runs": measured,
                    "summary": summary,
                }
            result["workloads"][name] = workload

    result["harness_exit_status"] = 0
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(result, indent=2, sort_keys=True) + "\n")
    print(f"wrote {args.output}; workload_count={len(result['workloads'])}", file=sys.stderr)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
