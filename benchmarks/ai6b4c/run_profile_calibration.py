#!/usr/bin/env python3
"""Calibrate an explicit Native authoring Resource Profile (Linux, stdlib)."""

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

ROOT = pathlib.Path(__file__).resolve().parents[2]


def sha(path: pathlib.Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b""):
            h.update(block)
    return h.hexdigest()


def child(binary: pathlib.Path, args: list[str], cwd: pathlib.Path, label: str) -> dict:
    out_path, err_path = cwd / f"{label}.out", cwd / f"{label}.err"
    out_fd = os.open(out_path, os.O_CREAT | os.O_TRUNC | os.O_WRONLY, 0o600)
    err_fd = os.open(err_path, os.O_CREAT | os.O_TRUNC | os.O_WRONLY, 0o600)
    began = time.monotonic_ns()
    pid = os.fork()
    if pid == 0:
        try:
            os.dup2(out_fd, 1); os.dup2(err_fd, 2)
            os.close(out_fd); os.close(err_fd)
            os.chdir(cwd)
            os.execv(str(binary), [str(binary), *args])
        except BaseException as exc:
            os.write(2, f"child failed: {exc}\n".encode())
            os._exit(127)
    os.close(out_fd); os.close(err_fd)
    _, status, usage = os.wait4(pid, 0)
    out, err = out_path.read_bytes(), err_path.read_bytes()
    try:
        report = json.loads(out)
    except (UnicodeDecodeError, json.JSONDecodeError):
        report = None
    return {
        "label": label, "args": args, "exit_status": os.waitstatus_to_exitcode(status),
        "wall_seconds": (time.monotonic_ns() - began) / 1e9,
        "user_cpu_seconds": usage.ru_utime, "system_cpu_seconds": usage.ru_stime,
        "peak_rss_kib": usage.ru_maxrss,
        "stdout_sha256": hashlib.sha256(out).hexdigest(),
        "stderr": err.decode("utf-8", "replace")[:4000], "report": report,
    }


def median_rows(rows: list[dict]) -> dict:
    return {
        field: {"min": min(row[field] for row in rows),
                "median": statistics.median(row[field] for row in rows),
                "max": max(row[field] for row in rows),
                "samples": [row[field] for row in rows]}
        for field in ("wall_seconds", "user_cpu_seconds", "system_cpu_seconds", "peak_rss_kib")
    }


def render_case(binary: pathlib.Path, project: pathlib.Path, profile: str,
                temp: pathlib.Path, label: str, runs: int, stems_request: pathlib.Path | None = None) -> dict:
    result = {"profile": profile, "warmup": None, "runs": []}
    for index in range(runs + 1):
        suffix = "warmup" if index == 0 else f"run{index}"
        if stems_request is None:
            wav = temp / f"{label}-{profile}-{suffix}.wav"
            args = ["render", str(project), "--profile", profile, "--format", "pcm24",
                    "--stats", "--json", "-o", str(wav)]
            row = child(binary, args, temp, f"{label}-{profile}-{suffix}")
            if wav.exists():
                row["artifact"] = {"bytes": wav.stat().st_size, "sha256": sha(wav)}
        else:
            outdir = temp / f"{label}-{profile}-{suffix}-stems"
            args = ["stems", "render", str(project), "--request", str(stems_request),
                    "--output-dir", str(outdir), "--profile", profile, "--format", "pcm24",
                    "--stats", "--json"]
            row = child(binary, args, temp, f"{label}-{profile}-{suffix}")
            files = sorted(p for p in outdir.iterdir() if p.is_file()) if outdir.exists() else []
            row["artifacts"] = [{"name": p.name, "bytes": p.stat().st_size, "sha256": sha(p)} for p in files]
            row["artifact_total_bytes"] = sum(p.stat().st_size for p in files)
            row["artifact_set_sha256"] = hashlib.sha256(json.dumps(
                [{"name": p.name, "sha256": sha(p)} for p in files],
                sort_keys=True, separators=(",", ":")).encode()).hexdigest()
            manifest = outdir / "manifest.json"
            if manifest.exists():
                data = json.loads(manifest.read_text())
                row["manifest_sha256"] = sha(manifest)
                row["manifest_consistent"] = all(
                    (outdir / item["file"]).is_file()
                    and sha(outdir / item["file"]) == item.get("wav_sha256")
                    and (outdir / item["file"]).stat().st_size == item.get("file_size_bytes")
                    for item in data.get("stems", []))
        row["trial"] = suffix
        result["warmup" if index == 0 else "runs"].append(row) if index else result.__setitem__("warmup", row)
    ok = [row for row in result["runs"] if row["exit_status"] == 0]
    result["summary"] = median_rows(ok) if ok else None
    result["output_hashes"] = [row.get("artifact", {}).get("sha256", row.get("artifact_set_sha256")) for row in ok]
    result["output_hash_consistent"] = bool(ok) and len(set(result["output_hashes"])) == 1
    return result


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--baseline", type=pathlib.Path, required=True)
    ap.add_argument("--candidate", type=pathlib.Path, required=True)
    ap.add_argument("--t03", type=pathlib.Path, required=True)
    ap.add_argument("--t03-stems", type=pathlib.Path, required=True)
    ap.add_argument("--output", type=pathlib.Path, required=True)
    ap.add_argument("--runs", type=int, default=3)
    args = ap.parse_args()
    if args.runs < 3:
        ap.error("--runs must be at least 3")
    sys.dont_write_bytecode = True
    sys.path.insert(0, str(ROOT))
    from benchmarks.ai6b3b.run_benchmarks import make_t03_repeat
    from benchmarks.ai5c.run_scaling import JAZZ32, make_project

    result = {
        "task": "AI6b.4c", "runs": args.runs, "warmups": 1,
        "method": "Linux fork/exec + wait4; monotonic wall, child user/system CPU and ru_maxrss; sequential ordinary Release children; normal page cache",
        "host": {"os": platform.platform(), "kernel": platform.release(),
                 "architecture": platform.machine(), "cpu_count": os.cpu_count(),
                 "affinity_count": len(os.sched_getaffinity(0)),
                 "memory_available_at_start": pathlib.Path("/proc/meminfo").read_text().split("MemAvailable:")[1].splitlines()[0].strip(),
                 "cgroup": pathlib.Path("/proc/self/cgroup").read_text().strip(),
                 "cgroup_memory_max": "max"},
        "binaries": {}, "fixture_hashes": {}, "validations": {}, "renders": {},
        "execution_order": [],
    }
    for label, binary in (("baseline", args.baseline.resolve()), ("candidate", args.candidate.resolve())):
        rust = subprocess.run(["rustc", "--version"], capture_output=True, text=True).stdout.strip()
        result["binaries"][label] = {"path": str(binary), "sha256": sha(binary), "rustc": rust}
    with tempfile.TemporaryDirectory(prefix="functone-ai6b4c-") as root_text:
        temp = pathlib.Path(root_text)
        fixtures = {}
        for label, repeat in (("t03_187s", 3), ("t03_312s", 5)):
            p = temp / f"{label}.json"; make_t03_repeat(args.t03, p, repeat); fixtures[label] = p
        for label, blocks in (("jazz_192s", 3), ("jazz_320s", 5)):
            p = temp / f"{label}.json"; make_project(JAZZ32, p, blocks=blocks, varied=False); fixtures[label] = p
        fixtures["t03_original"] = args.t03.resolve()
        result["fixture_hashes"] = {k: {"sha256": sha(p), "bytes": p.stat().st_size} for k, p in fixtures.items()}

        profiles = {"baseline_large": (args.baseline.resolve(), "large"),
                    "candidate_large": (args.candidate.resolve(), "large"),
                    "candidate_native_authoring": (args.candidate.resolve(), "native_authoring"),
                    "candidate_standard": (args.candidate.resolve(), "standard")}
        for name, project in fixtures.items():
            result["validations"][name] = {}
            for prof_name, (binary, profile) in profiles.items():
                row = child(binary, ["validate", str(project), "--profile", profile, "--json"], temp,
                            f"validate-{name}-{prof_name}")
                result["execution_order"].append(row["label"])
                result["validations"][name][prof_name] = {
                    "exit_status": row["exit_status"], "report": row["report"], "stderr": row["stderr"],
                    "stdout_sha256": row["stdout_sha256"]}

        # Interleave baseline large, candidate large, and candidate explicit profile.
        for name in ("t03_original", "t03_187s", "t03_312s", "jazz_192s", "jazz_320s"):
            project = fixtures[name]
            result["renders"][name] = {}
            choices = [("baseline_large", args.baseline.resolve(), "large"),
                       ("candidate_large", args.candidate.resolve(), "large"),
                       ("candidate_native_authoring", args.candidate.resolve(), "native_authoring")]
            for label, binary, profile in choices:
                validation = result["validations"][name][label]
                valid = (validation.get("report") or {}).get("valid") is True
                if not valid:
                    result["renders"][name][label] = {"not_run": "preflight did not pass"}
                    continue
                # Include the binary/profile arm in output paths. In particular,
                # baseline-large and candidate-large must not reuse a Stem
                # output directory when the same fixture is measured twice.
                result["renders"][name][label] = render_case(
                    binary, project, profile, temp, f"{name}-{label}", args.runs)
                result["execution_order"].extend([row["label"] for row in result["renders"][name][label]["runs"]])

        # Multi-root safety is separate: run the original and the ~187 s fixture.
        for name in ("t03_original", "t03_187s"):
            project = fixtures[name]
            result["renders"].setdefault(name, {})
            result["renders"][name]["stems"] = {}
            choices = [("baseline_large", args.baseline.resolve(), "large"),
                       ("candidate_large", args.candidate.resolve(), "large"),
                       ("candidate_native_authoring", args.candidate.resolve(), "native_authoring")]
            for label, binary, profile in choices:
                if name == "t03_187s":
                    row = child(binary, ["stems", "render", str(project), "--request",
                                         str(args.t03_stems.resolve()), "--output-dir",
                                         str(temp / f"{name}-{label}-stems-refusal"),
                                         "--profile", profile, "--format", "pcm24", "--stats", "--json"],
                                temp, f"{name}-{label}-stems-refusal")
                    result["execution_order"].append(row["label"])
                    result["renders"][name]["stems"][label] = {
                        "preflight_refusal": {"exit_status": row["exit_status"],
                                              "report": row["report"], "stderr": row["stderr"]}}
                    continue
                if (result["validations"][name][label].get("report") or {}).get("valid") is not True:
                    row = child(binary, ["stems", "render", str(project), "--request",
                                         str(args.t03_stems.resolve()), "--output-dir",
                                         str(temp / f"{name}-{label}-stems-refusal"),
                                         "--profile", profile, "--format", "pcm24", "--stats", "--json"],
                                temp, f"{name}-{label}-stems-refusal")
                    result["execution_order"].append(row["label"])
                    result["renders"][name]["stems"][label] = {
                        "preflight_refusal": {"exit_status": row["exit_status"],
                                              "report": row["report"], "stderr": row["stderr"]}}
                else:
                    result["renders"][name]["stems"][label] = render_case(
                        binary, project, profile, temp, f"{name}-stems-{label}", args.runs,
                        args.t03_stems.resolve())
                    result["execution_order"].extend(
                        [r["label"] for r in result["renders"][name]["stems"][label]["runs"]])

    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(result, indent=2, sort_keys=True) + "\n")
    print(f"wrote {args.output}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
