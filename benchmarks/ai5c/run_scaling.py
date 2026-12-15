#!/usr/bin/env python3
"""Reproducible long-project and PCM WAV scaling survey (Linux, stdlib only).

Projects and WAVs are generated under a TemporaryDirectory. The harness uses
wait4 so RSS/CPU are per Functone child, and stores only compact reports plus
per-run timings, artifact hashes, resource plans and profiler counters.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import math
import os
import platform
import statistics
import subprocess
import sys
import tempfile
import time
import wave
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parents[2]
JAZZ32 = ROOT / "examples/early_cli/jazz_demo_32bars_project.json"
JAZZ16 = ROOT / "examples/early_cli/jazz_demo_project.json"


def sha256(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for block in iter(lambda: f.read(1024 * 1024), b""):
            h.update(block)
    return h.hexdigest()


def summary_report(stdout: bytes) -> dict[str, Any] | None:
    try:
        data = json.loads(stdout)
    except (json.JSONDecodeError, UnicodeDecodeError):
        return None
    if not isinstance(data, dict):
        return None
    keep = ("status", "valid", "completion", "stage", "analysis_report_version",
            "render_report_version", "stems_render_report_version",
            "resource_usage", "render_plan", "diagnostics", "analysis_domain")
    result = {k: data[k] for k in keep if k in data}
    if isinstance(data.get("diagnostics"), list):
        result["diagnostics"] = data["diagnostics"]
    if isinstance(data.get("source"), dict):
        source = data["source"]
        result["source"] = {k: source[k] for k in ("kind", "sha256", "sample_rate", "channel_count", "encoding", "total_frames") if k in source}
    if isinstance(data.get("summary"), dict) and isinstance(data["summary"].get("statistics"), dict):
        result["time_domain_summary"] = data["summary"]["statistics"]
        for key in ("lr_correlation_coefficient", "lr_rms_balance_db"):
            if key in data["summary"]:
                result[key] = data["summary"][key]
    if isinstance(data.get("spectral"), dict):
        spectral = data["spectral"]
        result["spectral_summary"] = spectral.get("summary")
        result["spectral_features"] = (spectral.get("features") or {}).get("summary")
    if isinstance(data.get("loudness"), dict):
        result["loudness_summary"] = data["loudness"].get("summary")
    if isinstance(data.get("true_peak"), dict):
        result["true_peak_summary"] = data["true_peak"].get("summary")
    return result


def profile_counters(path: Path) -> Any:
    try:
        data = json.loads(path.read_bytes())
    except (OSError, json.JSONDecodeError):
        return None
    return data


def run_child(binary: Path, args: list[str], cwd: Path, work: Path,
              profile: bool = False) -> dict[str, Any]:
    index = len(list(work.glob("child-*.json")))
    stdout_path = work / f"child-{index}.stdout"
    stderr_path = work / f"child-{index}.stderr"
    profile_path = work / f"child-{index}.json"
    out_fd = os.open(stdout_path, os.O_CREAT | os.O_TRUNC | os.O_WRONLY, 0o600)
    err_fd = os.open(stderr_path, os.O_CREAT | os.O_TRUNC | os.O_WRONLY, 0o600)
    started = time.monotonic_ns()
    pid = os.fork()
    if pid == 0:
        try:
            os.dup2(out_fd, 1)
            os.dup2(err_fd, 2)
            os.close(out_fd)
            os.close(err_fd)
            os.chdir(cwd)
            if profile:
                os.environ["FUNCTONE_PROFILE_PATH"] = str(profile_path)
            os.execv(str(binary), [str(binary), *args])
        except BaseException as e:
            os.write(2, f"harness child exec failed: {e}\n".encode())
            os._exit(127)
    os.close(out_fd)
    os.close(err_fd)
    _, status, usage = os.wait4(pid, 0)
    wall = (time.monotonic_ns() - started) / 1e9
    code = os.waitstatus_to_exitcode(status)
    stdout = stdout_path.read_bytes()
    stderr = stderr_path.read_bytes()
    row: dict[str, Any] = {
        "args": args,
        "exit_status": code,
        "wall_seconds": wall,
        "user_cpu_seconds": usage.ru_utime,
        "system_cpu_seconds": usage.ru_stime,
        "peak_rss_kib": usage.ru_maxrss,
        "stdout_bytes": len(stdout),
        "stdout_sha256": hashlib.sha256(stdout).hexdigest(),
        "stderr_bytes": len(stderr),
        "stderr_sha256": hashlib.sha256(stderr).hexdigest(),
        "report": summary_report(stdout),
    }
    if profile_path.exists():
        row["profile"] = profile_counters(profile_path)
    out = next((Path(args[i + 1]) for i, a in enumerate(args[:-1]) if a == "-o"), None)
    if out is not None and out.is_file():
        row["artifact"] = {"bytes": out.stat().st_size, "sha256": sha256(out)}
    print(f"child {args[0]}: exit={code} wall={wall:.3f}s rss={usage.ru_maxrss}KiB", file=sys.stderr, flush=True)
    return row


def make_project(base: Path, target: Path, blocks: int, varied: bool) -> str:
    p = json.loads(base.read_bytes())
    p["metadata"]["name"] = f"AI5c {blocks}x32bar {'varied' if varied else 'repetitive'}"
    lane_sources = {
        "piano_song_32": ("piano_song", True),
        "guitar_song_32": ("guitar_song", True),
        "bass_song_32": ("bass_song", True),
        "kick_song_32": ("kick_song", False),
        "snare_song_32": ("snare_song", False),
        "hat_song_32": ("hat_song", False),
    }
    for sid, (child, pitched) in lane_sources.items():
        seq = p["sequences"][sid]
        seq["length"] = f"{128 * blocks}/1"
        if not varied or not pitched:
            seq["instances"] = [{"id": "repeat", "sequence": child,
                                  "start": "0/1", "repeat": 2 * blocks}]
        else:
            transposes = (0, 2, -1, 3, -2, 1, 4, -3, 2, 0)
            seq["instances"] = [
                {"id": f"part-{i:02}", "sequence": child,
                 "start": f"{64 * i}/1", "repeat": 1,
                 "transpose": str(transposes[i % len(transposes)])}
                for i in range(2 * blocks)
            ]
    target.write_text(json.dumps(p, separators=(",", ":")) + "\n")
    return sha256(target)


def make_wav(path: Path, minutes: int) -> dict[str, Any]:
    """Create a deterministic, non-silent, changing stereo PCM16 signal."""
    rate = 48_000
    cycle = 4 * rate
    frames = minutes * 60 * rate
    # Use a four-second repeating block: 120 Hz modulation changes amplitude,
    # stereo channels have different tones/phase, and the file remains fully
    # deterministic without an external library or a giant in-memory buffer.
    left = bytearray()
    right = bytearray()
    for n in range(cycle):
        t = n / rate
        env = 0.48 + 0.22 * math.sin(2 * math.pi * 0.125 * t)
        lv = env * (0.36 * math.sin(2 * math.pi * 110 * t)
                    + 0.22 * math.sin(2 * math.pi * 440 * t + 0.2)
                    + 0.11 * math.sin(2 * math.pi * 1700 * t))
        rv = (0.52 - 0.18 * math.sin(2 * math.pi * 0.125 * t)
              ) * (0.31 * math.sin(2 * math.pi * 220 * t + 0.3)
                   + 0.20 * math.sin(2 * math.pi * 880 * t)
                   + 0.09 * math.sin(2 * math.pi * 3200 * t + 0.1))
        left.extend(int(round(max(-1.0, min(1.0, lv)) * 32767)).to_bytes(2, "little", signed=True))
        right.extend(int(round(max(-1.0, min(1.0, rv)) * 32767)).to_bytes(2, "little", signed=True))
    cycle_bytes = bytearray(cycle * 4)
    for i in range(cycle):
        cycle_bytes[i * 4:i * 4 + 2] = left[i * 2:i * 2 + 2]
        cycle_bytes[i * 4 + 2:i * 4 + 4] = right[i * 2:i * 2 + 2]
    with wave.open(str(path), "wb") as w:
        w.setnchannels(2)
        w.setsampwidth(2)
        w.setframerate(rate)
        remaining = frames
        block = bytes(cycle_bytes)
        while remaining:
            count = min(remaining, cycle)
            w.writeframesraw(block[:count * 4])
            remaining -= count
    return {"minutes": minutes, "sample_rate": rate, "channels": 2,
            "frames": frames, "bytes": path.stat().st_size, "sha256": sha256(path)}


def median_summary(rows: list[dict[str, Any]]) -> dict[str, Any]:
    ok = [r for r in rows if r["exit_status"] == 0]
    values = [r["wall_seconds"] for r in ok]
    return {
        "successful_runs": len(ok),
        "wall_median_min_max": ([statistics.median(values), min(values), max(values)] if values else None),
        "user_cpu_median_seconds": statistics.median([r["user_cpu_seconds"] for r in ok]) if ok else None,
        "system_cpu_median_seconds": statistics.median([r["system_cpu_seconds"] for r in ok]) if ok else None,
        "peak_rss_median_min_max_kib": ([statistics.median(r["peak_rss_kib"] for r in ok), min(r["peak_rss_kib"] for r in ok), max(r["peak_rss_kib"] for r in ok)] if ok else None),
        "report_stdout_bytes_median": statistics.median([r["stdout_bytes"] for r in ok]) if ok else None,
    }


def collect(binary: Path, args: list[str], cwd: Path, work: Path,
            trials: int, profiling: bool = False, resource_once: bool = False) -> dict[str, Any]:
    rows = []
    total = 1 if resource_once else trials + 1
    for i in range(total):
        run_args = list(args)
        out_index = next((j + 1 for j, value in enumerate(run_args[:-1]) if value == "-o"), None)
        if out_index is not None:
            artifact = Path(run_args[out_index])
            suffix = "resource-check" if resource_once else ("warmup" if i == 0 else f"run-{i}")
            run_args[out_index] = str(artifact.with_name(f"{artifact.stem}-{suffix}{artifact.suffix}"))
        row = run_child(binary, run_args, cwd, work, profiling)
        row["trial"] = "resource-check" if resource_once else ("warmup" if i == 0 else i)
        rows.append(row)
        if resource_once or row["exit_status"] != 0:
            break
    measured = [] if resource_once else rows[1:]
    return {"runs": rows, "summary": median_summary(measured)}


def metadata(binary: Path) -> dict[str, Any]:
    rust = subprocess.run(["rustc", "--version"], capture_output=True, text=True)
    return {
        "commit": subprocess.run(["git", "rev-parse", "HEAD"], capture_output=True, text=True).stdout.strip(),
        "binary": str(binary), "binary_sha256": sha256(binary),
        "rustc": rust.stdout.strip(), "os": platform.platform(),
        "kernel": platform.release(), "architecture": platform.machine(),
        "cpu_count": os.cpu_count(),
        "affinity_count": len(os.sched_getaffinity(0)) if hasattr(os, "sched_getaffinity") else None,
        "page_cache": "normal OS page cache; no flush; warmup then fresh child process",
        "measurement": "Python monotonic_ns + fork/wait4; per-child CPU and ru_maxrss KiB",
        "profile": "large for project workloads; analyzer options specified per workload",
    }


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--binary", type=Path, required=True)
    ap.add_argument("--profiled-binary", type=Path)
    ap.add_argument("--output", type=Path, required=True)
    ap.add_argument("--runs", type=int, default=3)
    ap.add_argument("--project-only", action="store_true")
    ap.add_argument("--wav-only", action="store_true")
    ap.add_argument("--validate-only", action="store_true")
    args = ap.parse_args()
    normal = args.binary.resolve()
    profiled = args.profiled_binary.resolve() if args.profiled_binary else None
    result: dict[str, Any] = {
        "harness": "AI5c scaling survey v1",
        "measurement_policy": {"warmups": 1, "measured_runs": args.runs,
                               "retain_all": True, "sequential_children": True},
        "environment": metadata(normal), "project_workloads": [], "wav_workloads": [],
    }
    with tempfile.TemporaryDirectory(prefix="functone-ai5c-") as root_text:
        root = Path(root_text)
        work = root / "work"
        work.mkdir()
        project_dir = root / "projects"
        project_dir.mkdir()

        if not args.wav_only:
            specs = [
                ("S1-32s", JAZZ16, 0, False, True),
                ("S2-64s", JAZZ32, 1, False, True),
                ("S3-192s-repetitive", JAZZ32, 3, False, True),
                ("S3-192s-varied", JAZZ32, 3, True, True),
                ("S4-320s-repetitive", JAZZ32, 5, False, False),
                ("S5-640s-repetitive", JAZZ32, 10, False, False),
            ]
            for label, base, blocks, varied, should_render in specs:
                proj = project_dir / f"{label}.json"
                if blocks == 0:
                    proj.write_bytes(base.read_bytes())
                    project_hash = sha256(proj)
                else:
                    project_hash = make_project(base, proj, blocks, varied)
                validate_args = ["project", "validate", str(proj), "--profile", "large", "--json"]
                row: dict[str, Any] = {"fixture": label, "source_project": str(base.relative_to(ROOT)),
                                       "project_sha256": project_hash, "variation": varied,
                                       "validate": collect(normal, validate_args, ROOT, work, args.runs)}
                report = row["validate"]["runs"][-1].get("report") or {}
                plan = report.get("render_plan") or {}
                frames = plan.get("output_frames")
                row["estimated_frames"] = frames
                row["estimated_duration_seconds"] = frames / plan["sample_rate"] if frames and plan.get("sample_rate") else None
                if should_render and not args.validate_only and row["validate"]["runs"][-1]["exit_status"] == 0:
                    duration = row["estimated_duration_seconds"]
                    if duration is None:
                        row["render_skipped"] = "preflight report omitted output shape"
                    else:
                        start = max(0.0, duration - 4.0)
                        end = duration
                        modes = [
                            ("full", []),
                            ("exact_late_4s", ["--range", f"{start:g}s:{end:g}s"]),
                            ("preview_late_4s", ["--range", f"{start:g}s:{end:g}s", "--preview"]),
                        ]
                        row["renders"] = {}
                        modes_to_measure = modes if label in ("S1-32s", "S2-64s", "S3-192s-repetitive", "S3-192s-varied") else modes[:1]
                        for mode, extra in modes_to_measure:
                            args_run = ["render", str(proj), "--profile", "large", "-o", str(root / f"{label}-{mode}.wav"), "--json", *extra]
                            row["renders"][mode] = collect(normal, args_run, ROOT, work, args.runs)
                            if profiled:
                                profile_args = ["render", str(proj), "--profile", "large", "-o", str(root / f"{label}-{mode}-profiled.wav"), "--json", *extra]
                                row.setdefault("profiled", {})[mode] = collect(profiled, profile_args, ROOT, work, args.runs, profiling=True)
                result["project_workloads"].append(row)

        if not args.project_only:
            wav_dir = root / "wav"
            wav_dir.mkdir()
            for minutes in (1, 3, 5, 10):
                wav = wav_dir / f"synthetic-{minutes}m-stereo-48k-pcm16.wav"
                info = make_wav(wav, minutes)
                entry: dict[str, Any] = {"fixture": info, "analyses": {}}
                late = max(0, minutes * 60 - 4)
                options = [
                    ("time_domain", ["--json"]),
                    ("spectral", ["--spectral", "--json"]),
                    ("loudness_true_peak", ["--loudness", "--true-peak", "--json"]),
                    ("composite", ["--spectral", "--spectral-features", "--loudness", "--true-peak", "--json"]),
                    ("composite_late_4s_range", ["--range", f"{late}s:{minutes*60}s", "--spectral", "--spectral-features", "--loudness", "--true-peak", "--json"]),
                ]
                for name, opts in options:
                    command = ["analyze", str(wav), *opts]
                    entry["analyses"][name] = collect(normal, command, ROOT, work, args.runs)
                result["wav_workloads"].append(entry)

    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(result, indent=2) + "\n")
    print(json.dumps({"output": str(args.output),
                      "project_count": len(result["project_workloads"]),
                      "wav_count": len(result["wav_workloads"]),
                      "binary_sha256": result["environment"]["binary_sha256"]}, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
