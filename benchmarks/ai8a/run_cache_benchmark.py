#!/usr/bin/env python3
"""Measure uncached, cold and warm Sequence Renderer cache runs on Linux."""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import platform
import shutil
import statistics
import subprocess
import tempfile
import time
import wave
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(block)
    return digest.hexdigest()


def child(binary: Path, argv: list[str], work: Path, sequence: int) -> dict:
    stdout_path = work / f"child-{sequence}.stdout"
    stderr_path = work / f"child-{sequence}.stderr"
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
            os.chdir(work)
            os.execv(str(binary), [str(binary), *argv])
        except BaseException as error:
            os.write(2, f"exec failed: {error}\n".encode())
            os._exit(127)
    os.close(out_fd)
    os.close(err_fd)
    _, status, usage = os.wait4(pid, 0)
    wall = (time.monotonic_ns() - started) / 1e9
    code = os.waitstatus_to_exitcode(status)
    stdout = stdout_path.read_bytes()
    stderr = stderr_path.read_text(errors="replace")
    report = None
    try:
        report = json.loads(stdout)
    except (json.JSONDecodeError, UnicodeDecodeError):
        pass
    cache_line = next((line for line in stderr.splitlines() if line.startswith("persistent_sequence_cache ")), None)
    return {
        "exit_status": code,
        "wall_seconds": wall,
        "user_cpu_seconds": usage.ru_utime,
        "system_cpu_seconds": usage.ru_stime,
        "child_peak_rss_kib": usage.ru_maxrss,
        "report": report,
        "cache_stats": cache_line,
        "stderr": stderr,
    }


def execute(binary: Path, project: Path, work: Path, cache: Path | None, label: str, index: int, cold: bool) -> dict:
    if cold:
        shutil.rmtree(cache, ignore_errors=True)
    wav = work / f"{label}.wav"
    args = ["render", str(project), "--profile", "large", "--json", "-o", str(wav)]
    if cache is not None:
        args.extend(["--cache-dir", str(cache)])
    row = child(binary, args, work, index)
    if row["exit_status"] != 0:
        raise RuntimeError(f"{label} failed: {row['stderr']}")
    row.update({"label": label, "wav_sha256": sha256(wav), "wav_bytes": wav.stat().st_size})
    with wave.open(str(wav), "rb") as audio:
        row["wav_frames"] = audio.getnframes()
        row["wav_channels"] = audio.getnchannels()
        row["wav_rate"] = audio.getframerate()
    row["cache_directory_bytes"] = sum(path.stat().st_size for path in cache.glob("*.fsc")) if cache and cache.exists() else 0
    return row


def summarize(rows: list[dict]) -> dict:
    def median_range(field: str) -> dict:
        values = [row[field] for row in rows]
        return {"median": statistics.median(values), "min": min(values), "max": max(values)}
    return {
        "runs": len(rows),
        "wall_seconds": median_range("wall_seconds"),
        "user_cpu_seconds": median_range("user_cpu_seconds"),
        "system_cpu_seconds": median_range("system_cpu_seconds"),
        "child_peak_rss_kib": median_range("child_peak_rss_kib"),
        "wav_sha256": sorted({row["wav_sha256"] for row in rows}),
        "wav_bytes": sorted({row["wav_bytes"] for row in rows}),
        "cache_directory_bytes": [row["cache_directory_bytes"] for row in rows],
        "cache_stats": [row["cache_stats"] for row in rows],
    }


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--runs", type=int, default=3)
    args = parser.parse_args()
    if args.runs < 1:
        parser.error("--runs must be positive")
    binary = args.binary.resolve()
    if not sys_is_linux():
        parser.error("this harness uses Linux wait4 child Peak RSS")
    cpu_model = "unknown"
    try:
        cpu_model = next(line.split(":", 1)[1].strip() for line in Path("/proc/cpuinfo").read_text().splitlines() if line.startswith("model name"))
    except (OSError, StopIteration, IndexError):
        pass
    result = {
        "schema_version": 1,
        "host": {"system": platform.system(), "release": platform.release(), "machine": platform.machine(), "platform": platform.platform(), "cpu_model": cpu_model},
        "binary": str(binary),
        "binary_sha256": sha256(binary),
        "version": subprocess.check_output([binary, "--version"], text=True).strip(),
        "rustc": subprocess.check_output(["rustc", "--version"], text=True).strip(),
        "profile": "large",
        "runs_per_condition": args.runs,
        "fixture": {},
        "raw": {"uncached": [], "cold": [], "warm": []},
    }
    with tempfile.TemporaryDirectory(prefix="functone-ai8a-bench-") as temporary:
        work = Path(temporary)
        base = ROOT / "examples/early_cli/jazz_demo_32bars_project.json"
        # Reuse the AI5c deterministic repeated-Jazz generator (3 x 32 bars).
        from importlib.util import module_from_spec, spec_from_file_location
        spec = spec_from_file_location("ai5c_scaling", ROOT / "benchmarks/ai5c/run_scaling.py")
        module = module_from_spec(spec)
        assert spec and spec.loader
        spec.loader.exec_module(module)
        project = work / "jazz-192s.json"
        fixture_hash = module.make_project(base, project, 3, False)
        result["fixture"] = {"source": str(base.relative_to(ROOT)), "project_sha256": fixture_hash, "generation": "AI5c repeated Jazz S3, 3 repeats, 192 seconds"}
        cache = work / "cache"
        index = 0
        # One warm-up per condition, followed by alternating cold/warm/uncached
        # children. The warm-up populates a cache before warm measurements.
        execute(binary, project, work, None, "warmup-uncached.wav", index, False); index += 1
        execute(binary, project, work, cache, "warmup-cold.wav", index, True); index += 1
        execute(binary, project, work, cache, "warmup-warm.wav", index, False); index += 1
        for trial in range(args.runs):
            result["raw"]["cold"].append(execute(binary, project, work, cache, f"cold-{trial}.wav", index, True)); index += 1
            result["raw"]["warm"].append(execute(binary, project, work, cache, f"warm-{trial}.wav", index, False)); index += 1
            result["raw"]["uncached"].append(execute(binary, project, work, None, f"uncached-{trial}.wav", index, False)); index += 1
        result["summary"] = {condition: summarize(rows) for condition, rows in result["raw"].items()}
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(result, indent=2, sort_keys=True) + "\n")


def sys_is_linux() -> bool:
    return platform.system() == "Linux"


if __name__ == "__main__":
    main()
