#!/usr/bin/env python3
"""Measure long Jazz render paths with bounded Native CLI Resource profiles."""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import platform
import statistics
import subprocess
import tempfile
import time
from pathlib import Path

import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "ai5c"))
from run_scaling import JAZZ32, make_project


def digest(path: Path) -> str:
    value = hashlib.sha256()
    with path.open("rb") as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b""):
            value.update(block)
    return value.hexdigest()


def child(binary: Path, argv: list[str], cwd: Path) -> dict:
    started = time.monotonic_ns()
    stdout_file = tempfile.TemporaryFile()
    stderr_file = tempfile.TemporaryFile()
    pid = os.fork()
    if pid == 0:
        try:
            os.dup2(stdout_file.fileno(), 1)
            os.dup2(stderr_file.fileno(), 2)
            os.chdir(cwd)
            os.execv(str(binary), [str(binary), *argv])
        except BaseException as error:
            os.write(2, f"exec failed: {error}\n".encode())
            os._exit(127)
    _, status, usage = os.wait4(pid, 0)
    stdout_file.seek(0)
    stderr_file.seek(0)
    stdout = stdout_file.read()
    stderr = stderr_file.read()
    row = {
        "argv": argv,
        "exit_status": os.waitstatus_to_exitcode(status),
        "wall_seconds": (time.monotonic_ns() - started) / 1e9,
        "user_cpu_seconds": usage.ru_utime,
        "system_cpu_seconds": usage.ru_stime,
        "peak_rss_kib": usage.ru_maxrss,
        "stderr": stderr.decode("utf-8", "replace")[-20_000:],
    }
    try:
        row["report"] = json.loads(stdout)
    except (json.JSONDecodeError, UnicodeDecodeError):
        row["report"] = None
    return row


def distribution(values: list[float]) -> dict:
    return {
        "median": statistics.median(values),
        "range": [min(values), max(values)],
    }


def cpu_model() -> str | None:
    try:
        for line in Path("/proc/cpuinfo").read_text().splitlines():
            if line.lower().startswith("model name"):
                return line.split(":", 1)[1].strip()
    except OSError:
        pass
    return None


def memory_snapshot() -> dict | None:
    try:
        values = {}
        for line in Path("/proc/meminfo").read_text().splitlines():
            key, value = line.split(":", 1)
            if key in ("MemTotal", "MemAvailable"):
                values[key.lower()] = int(value.strip().split()[0]) * 1024
        return values
    except (OSError, ValueError):
        return None


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--runs", type=int, default=1)
    parser.add_argument("--stats-probe", action="store_true",
                        help="measure the 640-second --stats path once")
    args = parser.parse_args()
    binary = args.binary.resolve()
    if args.runs < 1:
        parser.error("--runs must be positive")
    results = {
        "schema_version": 2,
        "binary": str(binary),
        "binary_sha256": digest(binary),
        "binary_version": subprocess.run([str(binary), "--version"], check=True,
                                          capture_output=True, text=True).stdout.strip(),
        "build": {
            "command": "nix develop -c cargo build --release -p functone-cli --locked",
            "profile": "release",
            "rustc": subprocess.run(["rustc", "--version"], check=True,
                                     capture_output=True, text=True).stdout.strip(),
        },
        "host": {
            "system": platform.platform(),
            "machine": platform.machine(),
            "processor": platform.processor(),
            "cpu_model": cpu_model(),
            "python": platform.python_version(),
            "memory_max_cgroup": (Path("/sys/fs/cgroup/memory.max").read_text().strip()
                                  if Path("/sys/fs/cgroup/memory.max").exists() else None),
            "memory_snapshot_bytes": memory_snapshot(),
            "root_disk_available_bytes": os.statvfs("/").f_bavail * os.statvfs("/").f_frsize,
        },
        "runs_per_condition": args.runs,
        "workloads": [],
    }
    with tempfile.TemporaryDirectory(prefix="functone-ai8c-") as temporary:
        root = Path(temporary)
        for seconds in (192, 320, 640):
            project = root / f"jazz-{seconds}s.json"
            blocks = seconds // 64
            source_hash = make_project(JAZZ32, project, blocks, False)
            workload = {"seconds_nominal": seconds, "blocks": blocks,
                        "project_sha256": source_hash, "validations": [], "renders": []}
            for profile in ("large", "native_longform"):
                report = child(binary, ["validate", str(project), "--profile", profile, "--json"], root)
                report["profile"] = profile
                workload["validations"].append(report)
            for mode in ("uncached", "cold_cache", "warm_cache"):
                rows = []
                for trial in range(args.runs):
                    cache = root / f"cache-{seconds}-{trial}"
                    output = root / f"{seconds}-{mode}-{trial}.wav"
                    if mode == "cold_cache":
                        cache.mkdir()
                    if mode == "warm_cache":
                        seed = child(binary, ["render", str(project), "--profile", "native_longform",
                                              "--cache-dir", str(cache), "-o", str(output)], root)
                        if seed["exit_status"] != 0:
                            raise RuntimeError(f"warm-cache seed failed: {seed}")
                        output.unlink()
                    argv = ["render", str(project), "--profile", "native_longform", "--json", "-o", str(output)]
                    if mode != "uncached":
                        argv += ["--cache-dir", str(cache)]
                    row = child(binary, argv, root)
                    row["mode"] = mode
                    if output.exists():
                        row["artifact"] = {"bytes": output.stat().st_size, "sha256": digest(output)}
                    row["cache_stats_stderr"] = row["stderr"]
                    rows.append(row)
                workload["renders"].extend(rows)
            hashes = [row.get("artifact", {}).get("sha256") for row in workload["renders"]]
            workload["render_hashes_match"] = len(set(hashes)) == 1 and hashes[0] is not None
            workload["render_hashes"] = hashes
            full = root / f"{seconds}-uncached-0.wav"
            if full.exists():
                range_wav = root / f"{seconds}-range.wav"
                start = min(200 * 48_000, seconds * 48_000 - 48_000)
                end = start + 48_000
                range_report = child(binary, ["render", str(project), "--profile", "native_longform",
                                              "--range", f"{start}f:{end}f", "--json", "-o", str(range_wav)], root)
                range_report["artifact"] = {"bytes": range_wav.stat().st_size,
                                             "sha256": digest(range_wav)} if range_wav.exists() else None
                if range_wav.exists():
                    begin = 44 + start * 6
                    finish = 44 + end * 6
                    with full.open("rb") as source, range_wav.open("rb") as partial:
                        source.seek(begin)
                        range_report["matches_full_pcm_slice"] = source.read(finish - begin) == partial.read()[44:]
                workload["exact_range"] = range_report
            workload["wall_medians_seconds"] = {
                mode: statistics.median(row["wall_seconds"] for row in workload["renders"] if row["mode"] == mode)
                for mode in ("uncached", "cold_cache", "warm_cache")
            }
            workload["measurements"] = {}
            for mode in ("uncached", "cold_cache", "warm_cache"):
                rows = [row for row in workload["renders"] if row["mode"] == mode]
                workload["measurements"][mode] = {
                    "wall_seconds": distribution([row["wall_seconds"] for row in rows]),
                    "user_cpu_seconds": distribution([row["user_cpu_seconds"] for row in rows]),
                    "system_cpu_seconds": distribution([row["system_cpu_seconds"] for row in rows]),
                    "peak_rss_kib": distribution([row["peak_rss_kib"] for row in rows]),
                }
            workload["cache_bytes_per_trial"] = {
                mode: [sum(path.stat().st_size for path in (root / f"cache-{seconds}-{trial}").rglob("*")
                           if path.is_file()) for trial in range(args.runs)]
                for mode in ("cold_cache", "warm_cache")
            }
            workload["retained_cache_bytes"] = {
                mode: sum(workload["cache_bytes_per_trial"][mode])
                for mode in ("cold_cache", "warm_cache")
            }
            if args.stats_probe and seconds == 640:
                stats_output = root / "640-stats.wav"
                stats = child(binary, ["render", str(project), "--profile", "native_longform",
                                       "--stats", "--json", "-o", str(stats_output)], root)
                stats["artifact"] = {"bytes": stats_output.stat().st_size,
                                      "sha256": digest(stats_output)} if stats_output.exists() else None
                workload["stats_probe"] = stats
            results["workloads"].append(workload)
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(results, indent=2, sort_keys=True) + "\n")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
