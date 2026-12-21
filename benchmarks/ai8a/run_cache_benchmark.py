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


def execute(binary: Path, project: Path, work: Path, cache: Path | None, label: str, index: int, cold: bool, extra_args: list[str] | None = None) -> dict:
    if cold:
        shutil.rmtree(cache, ignore_errors=True)
    wav = work / f"{label}.wav"
    args = ["render", str(project), "--profile", "large", "--json", "-o", str(wav)]
    if cache is not None:
        args.extend(["--cache-dir", str(cache)])
    args.extend(extra_args or [])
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


def warm_baseline(binary: Path, project: Path, work: Path, cache: Path, index: int) -> None:
    row = execute(binary, project, work, cache, f"seed-{index}.wav", index, True)
    if row["exit_status"] != 0:
        raise RuntimeError(f"cache seed failed: {row['stderr']}")


def execute_stems(binary: Path, project: Path, request: Path, work: Path, cache: Path, label: str, index: int) -> dict:
    output_dir = work / f"{label}-stems"
    row = child(binary, ["stems", "render", str(project), "--request", str(request), "--output-dir", str(output_dir), "--profile", "large", "--json", "--cache-dir", str(cache)], work, index)
    if row["exit_status"] != 0:
        raise RuntimeError(f"{label} failed: {row['stderr']} {row['report']}")
    manifest = json.loads((output_dir / "manifest.json").read_text())
    files = sorted(output_dir.glob("*.wav"))
    row.update({
        "label": label,
        "stem_manifest": manifest,
        "stem_hashes": {path.name: sha256(path) for path in files},
        "stem_bytes": {path.name: path.stat().st_size for path in files},
        "wav_sha256": hashlib.sha256("".join(sha256(path) for path in files).encode()).hexdigest(),
        "wav_bytes": sum(path.stat().st_size for path in files),
        "cache_directory_bytes": sum(path.stat().st_size for path in cache.glob("*.fsc")),
    })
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
        "resource_usage": [row["report"].get("resource_usage") if isinstance(row.get("report"), dict) else None for row in rows],
        "stem_hashes": [row.get("stem_hashes") for row in rows],
        "stem_bytes": [row.get("stem_bytes") for row in rows],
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
        "schema_version": 2,
        "host": {"system": platform.system(), "release": platform.release(), "machine": platform.machine(), "platform": platform.platform(), "cpu_model": cpu_model},
        "binary": str(binary),
        "binary_sha256": sha256(binary),
        "version": subprocess.check_output([binary, "--version"], text=True).strip(),
        "rustc": subprocess.check_output(["rustc", "--version"], text=True).strip(),
        "profile": "large",
        "runs_per_condition": args.runs,
        "fixture": {},
        "raw": {"uncached": [], "cold": [], "warm": [], "one_note_changed": [], "mix_gain_changed": [], "stem_warm": []},
        "warmup_raw": {},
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
        validation = subprocess.run(
            [binary, "project", "validate", str(project), "--profile", "large", "--json"],
            check=True,
            capture_output=True,
            text=True,
        )
        result["resource_preflight"] = json.loads(validation.stdout)
        original_json = json.loads(project.read_text())
        note_json = json.loads(json.dumps(original_json))
        first_sequence = next(iter(note_json["sequences"].values()))
        first_sequence["notes"][0]["amplitude"] = first_sequence["notes"][0]["amplitude"] - 0.001
        note_project = work / "jazz-note-changed.json"
        note_project.write_text(json.dumps(note_json, separators=(",", ":")) + "\n")
        mix_json = json.loads(json.dumps(original_json))
        matrix = mix_json["graphs"]["main"]["nodes"]["stereo"]["parameters"]["matrix"]["value"]
        matrix[0][0] = matrix[0][0] - 0.01
        mix_project = work / "jazz-mix-changed.json"
        mix_project.write_text(json.dumps(mix_json, separators=(",", ":")) + "\n")
        stem_request = work / "three-stems.json"
        stem_request.write_text(json.dumps({"stem_request_version": 1, "graph_id": "main", "stems": [
            {"id": name, "node_id": name, "port_id": "audio"} for name in ("piano", "guitar", "bass")
        ]}, separators=(",", ":")) + "\n")
        result["edits"] = {"one_note_changed": "first expanded-source Sequence note amplitude -0.001", "mix_gain_changed": "main/stereo matrix[0][0] -0.01", "stem_roots": ["piano", "guitar", "bass"]}
        cache = work / "cache"
        index = 0
        # One warm-up per condition, followed by alternating cold/warm/uncached
        # children. The warm-up populates a cache before warm measurements.
        execute(binary, project, work, None, "warmup-uncached.wav", index, False); index += 1
        execute(binary, project, work, cache, "warmup-cold.wav", index, True); index += 1
        execute(binary, project, work, cache, "warmup-warm.wav", index, False); index += 1
        for label, changed_project in (("one_note_changed", note_project), ("mix_gain_changed", mix_project)):
            warm_cache = work / f"warmup-{label}-cache"
            warm_baseline(binary, project, work, warm_cache, index); index += 1
            result["warmup_raw"][label] = execute(binary, changed_project, work, warm_cache, f"warmup-{label}.wav", index, False); index += 1
        stem_warm_cache = work / "warmup-stem-cache"
        warm_baseline(binary, project, work, stem_warm_cache, index); index += 1
        result["warmup_raw"]["stem_warm"] = execute_stems(binary, project, stem_request, work, stem_warm_cache, "warmup-stem", index); index += 1
        for trial in range(args.runs):
            result["raw"]["cold"].append(execute(binary, project, work, cache, f"cold-{trial}.wav", index, True)); index += 1
            result["raw"]["warm"].append(execute(binary, project, work, cache, f"warm-{trial}.wav", index, False)); index += 1
            result["raw"]["uncached"].append(execute(binary, project, work, None, f"uncached-{trial}.wav", index, False)); index += 1
            for label, changed_project in (("one_note_changed", note_project), ("mix_gain_changed", mix_project)):
                trial_cache = work / f"{label}-cache-{trial}"
                warm_baseline(binary, project, work, trial_cache, index); index += 1
                result["raw"][label].append(execute(binary, changed_project, work, trial_cache, f"{label}-{trial}.wav", index, False)); index += 1
            stem_cache = work / f"stem-cache-{trial}"
            warm_baseline(binary, project, work, stem_cache, index); index += 1
            result["raw"]["stem_warm"].append(execute_stems(binary, project, stem_request, work, stem_cache, f"stem-warm-{trial}", index)); index += 1
        result["summary"] = {condition: summarize(rows) for condition, rows in result["raw"].items()}
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(result, indent=2, sort_keys=True) + "\n")


def sys_is_linux() -> bool:
    return platform.system() == "Linux"


if __name__ == "__main__":
    main()
