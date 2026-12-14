#!/usr/bin/env python3
"""Reproducible Linux Release CLI benchmark runner for Functone AI5a.

Uses fork/wait4 so each CLI process has its own ru_maxrss and CPU accounting.
All mutable projects and generated artifacts live under one TemporaryDirectory.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import platform
import shutil
import statistics
import subprocess
import sys
import tempfile
import time
from pathlib import Path
from typing import Any, Callable


ROOT = Path(__file__).resolve().parents[2]
EXPECTED = {
    "jazz32": "4f84198c26700403da0e654e787327372d0ff4968e82f800ed06a25fe0b47fb3",
    "afterglow": "dfc3a6a3c0a58f2548eca11e4f2f06e4fcb2c1f3e47249a07fe5c061d01ca600",
    "frequency_of_blue": "e03cbc1d07f950cc5c2b0051e5c99770db058135f0d3cae2dda4b817c92ff7d6",
    "frequency_of_blue_preview": "9e1de783217769b12605f5aa9a3d613cba058924912ea28452e23d9753c65d59",
    "piano": "69c89833c3efb01e6f7dda311233b21fbbab8098c5249634d19b073441c4ffc3",
    "bass": "5772550fb2aab41566981e6c3d0ef3f64c9e9283df892a600bb56e2e3ec51938",
    "drums": "ff5b8cdc223f9ee95b4f162a8b2898775962205b8c6c92b14398d4397a88c8b3",
    "balance": "a0e5ab2cc37622250e486e2838bc3f2f4b4246f8ff62f544219ee50ff6dd1ddb",
    "room": "e03cbc1d07f950cc5c2b0051e5c99770db058135f0d3cae2dda4b817c92ff7d6",
}
STEMS = ("piano", "bass", "drums", "balance", "room")


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(block)
    return digest.hexdigest()


def cpu_limit() -> str | None:
    for path in (Path("/sys/fs/cgroup/cpu.max"), Path("/sys/fs/cgroup/cpu/cpu.cfs_quota_us")):
        try:
            return path.read_text().strip()
        except OSError:
            pass
    return None


def memory_limit() -> str | None:
    for path in (Path("/sys/fs/cgroup/memory.max"), Path("/sys/fs/cgroup/memory/memory.limit_in_bytes")):
        try:
            return path.read_text().strip()
        except OSError:
            pass
    return None


def metadata(binary: Path) -> dict[str, Any]:
    release = subprocess.run([str(binary), "--version"], check=True, capture_output=True, text=True)
    rustc = subprocess.run(["rustc", "--version"], check=True, capture_output=True, text=True)
    cargo = subprocess.run(["cargo", "--version"], check=True, capture_output=True, text=True)
    cpu_model = None
    try:
        for line in Path("/proc/cpuinfo").read_text().splitlines():
            if line.startswith("model name"):
                cpu_model = line.split(":", 1)[1].strip()
                break
    except OSError:
        pass
    return {
        "git_commit": subprocess.run(["git", "-C", str(ROOT), "rev-parse", "HEAD"], check=True, capture_output=True, text=True).stdout.strip(),
        "binary": str(binary.relative_to(ROOT)) if binary.is_relative_to(ROOT) else "external path omitted",
        "binary_sha256": sha256(binary),
        "binary_size_bytes": binary.stat().st_size,
        "binary_version": release.stdout.strip(),
        "build_profile": "release",
        "rustc": rustc.stdout.strip(),
        "cargo": cargo.stdout.strip(),
        "os": platform.platform(),
        "kernel": platform.release(),
        "architecture": platform.machine(),
        "cpu_model": cpu_model,
        "logical_cpu_count": os.cpu_count(),
        "affinity_cpu_count": len(os.sched_getaffinity(0)) if hasattr(os, "sched_getaffinity") else None,
        "cgroup_cpu_max": cpu_limit(),
        "memory_total_bytes": next((int(line.split()[1]) * 1024 for line in Path("/proc/meminfo").read_text().splitlines() if line.startswith("MemTotal:")), None),
        "memory_available_bytes": next((int(line.split()[1]) * 1024 for line in Path("/proc/meminfo").read_text().splitlines() if line.startswith("MemAvailable:")), None),
        "cgroup_memory_max": memory_limit(),
        "measurement": "Python os.fork + os.wait4 per CLI process; ru_maxrss is per process, Linux KiB",
        "page_cache_policy": "normal OS page cache; not flushed; warm-up then separate CLI processes",
        "concurrency": "one benchmark child at a time; no benchmark build during timing",
    }


def run_one(binary: Path, argv: list[str], cwd: Path, work_root: Path, label: str, profiling: bool = False) -> dict[str, Any]:
    stdout_path = work_root / f"{label}.stdout"
    stderr_path = work_root / f"{label}.stderr"
    profile_path = work_root / f"{label}.profile.json"
    stdout_fd = os.open(stdout_path, os.O_CREAT | os.O_TRUNC | os.O_WRONLY, 0o600)
    stderr_fd = os.open(stderr_path, os.O_CREAT | os.O_TRUNC | os.O_WRONLY, 0o600)
    command = [str(binary), *argv]
    start = time.monotonic_ns()
    pid = os.fork()
    if pid == 0:
        try:
            os.dup2(stdout_fd, 1)
            os.dup2(stderr_fd, 2)
            os.close(stdout_fd)
            os.close(stderr_fd)
            os.chdir(cwd)
            if profiling:
                os.environ["FUNCTONE_PROFILE_PATH"] = str(profile_path)
            os.execv(str(binary), command)
        except BaseException as error:  # child must report a failed exec to parent
            os.write(2, f"benchmark harness exec failed: {error}\n".encode())
            os._exit(127)
    os.close(stdout_fd)
    os.close(stderr_fd)
    _, wait_status, usage = os.wait4(pid, 0)
    wall = (time.monotonic_ns() - start) / 1_000_000_000
    exit_status = os.waitstatus_to_exitcode(wait_status)
    stdout = stdout_path.read_bytes()
    stderr = stderr_path.read_bytes()
    report: Any = None
    try:
        report = json.loads(stdout)
    except (json.JSONDecodeError, UnicodeDecodeError):
        pass

    normalized = [arg.replace(str(ROOT), "$REPO").replace(str(work_root), "$TMP") for arg in argv]
    result: dict[str, Any] = {
        "command": normalized,
        "exit_status": exit_status,
        "wall_seconds": wall,
        "user_cpu_seconds": usage.ru_utime,
        "system_cpu_seconds": usage.ru_stime,
        "peak_rss_kib": usage.ru_maxrss,
        "stdout_bytes": len(stdout),
        "stdout_sha256": hashlib.sha256(stdout).hexdigest(),
        "stderr_bytes": len(stderr),
        "stderr_sha256": hashlib.sha256(stderr).hexdigest(),
    }
    if profile_path.exists():
        try:
            result["internal_profile"] = json.loads(profile_path.read_bytes())
        except (json.JSONDecodeError, OSError):
            result["internal_profile_error"] = True
    if isinstance(report, dict):
        for key in ("status", "valid", "completion", "resource_usage", "evaluation", "analysis_report_version", "stems_render_report_version", "stems_analysis_report_version"):
            if key in report:
                result[key] = report[key]
        if isinstance(report.get("manifest"), dict):
            result["manifest_evaluation"] = report["manifest"].get("evaluation")
    output_dir_index = next((index + 1 for index, value in enumerate(argv) if value == "--output-dir"), None)
    if output_dir_index is not None and output_dir_index < len(argv):
        artifact_root = Path(argv[output_dir_index])
        if artifact_root.is_dir():
            result["artifacts"] = [
                {"path": str(path.relative_to(artifact_root)), "file_size_bytes": path.stat().st_size, "sha256": sha256(path)}
                for path in sorted(artifact_root.rglob("*"))
                if path.is_file()
            ]
            manifest_path = artifact_root / "manifest.json"
            if manifest_path.is_file():
                try:
                    manifest = json.loads(manifest_path.read_bytes())
                    result["manifest_evaluation"] = manifest.get("evaluation")
                    result["stem_hash_regressions"] = [
                        {"stem_id": stem.get("id"), "sha256": stem.get("wav_sha256"), "expected_sha256": EXPECTED.get(stem.get("id")), "hash_match": stem.get("wav_sha256") == EXPECTED.get(stem.get("id")) if stem.get("id") in EXPECTED else None}
                        for stem in manifest.get("stems", [])
                    ]
                except (json.JSONDecodeError, OSError):
                    result["manifest_parse_error"] = True
    if exit_status != 0:
        result["stderr_tail"] = stderr.decode("utf-8", "replace")[-3000:]
        result["stdout_tail"] = stdout.decode("utf-8", "replace")[-3000:]
    return result


def artifact_info(path: Path, expected: str | None = None) -> dict[str, Any]:
    record = {"path": path.name, "file_size_bytes": path.stat().st_size, "sha256": sha256(path)}
    if expected is not None:
        record["expected_sha256"] = expected
        record["hash_match"] = record["sha256"] == expected
    return record


class Bench:
    def __init__(self, binary: Path, scratch: Path, runs: int, warmups: int, profiling: bool = False):
        self.binary = binary
        self.scratch = scratch
        self.runs = runs
        self.warmups = warmups
        self.profiling = profiling
        self.samples: list[dict[str, Any]] = []
        self.counter = 0

    def call(self, workload: str, phase: str, trial: int, warmup: bool, argv: list[str], cwd: Path, artifacts: list[tuple[Path, str | None]] = ()) -> dict[str, Any]:
        self.counter += 1
        label = f"{self.counter:05d}"
        result = run_one(self.binary, argv, cwd, self.scratch, label, self.profiling)
        result.update({"workload": workload, "phase": phase, "trial": trial, "warmup": warmup})
        if artifacts:
            result.setdefault("artifacts", []).extend(
                artifact_info(path, expected) for path, expected in artifacts if path.exists()
            )
        self.samples.append(result)
        print(f"{workload} {phase} {'warmup' if warmup else 'run '+str(trial)}: {result['wall_seconds']:.3f}s / rss {result['peak_rss_kib']} KiB / exit {result['exit_status']}", flush=True)
        if result["exit_status"] != 0:
            raise RuntimeError(f"{workload}/{phase} failed, see sample #{self.counter}: {result.get('stderr_tail', '')}")
        return result

    def task(self, workload: str, phase: str, factory: Callable[[int, bool], tuple[list[str], Path, list[tuple[Path, str | None]]]]) -> list[dict[str, Any]]:
        output = []
        for warmup_index in range(self.warmups):
            argv, cwd, artifacts = factory(warmup_index, True)
            self.call(workload, phase, warmup_index + 1, True, argv, cwd, artifacts)
        for trial in range(1, self.runs + 1):
            argv, cwd, artifacts = factory(trial, False)
            output.append(self.call(workload, phase, trial, False, argv, cwd, artifacts))
        return output

    def sequence(self, workload: str, trial: int, warmup: bool, steps: Callable[[int], list[tuple[str, list[str], Path, list[tuple[Path, str | None]]]]]) -> list[dict[str, Any]]:
        results = []
        for phase, argv, cwd, artifacts in steps(trial):
            results.append(self.call(workload, phase, trial, warmup, argv, cwd, artifacts))
        return results


def summarize(samples: list[dict[str, Any]], runs: int) -> dict[str, Any]:
    def stats(values: list[float]) -> dict[str, float]:
        return {"median": statistics.median(values), "min": min(values), "max": max(values)}

    summaries = []
    groups: dict[tuple[str, str], list[dict[str, Any]]] = {}
    for sample in samples:
        if not sample["warmup"]:
            groups.setdefault((sample["workload"], sample["phase"]), []).append(sample)
    for (workload, phase), rows in sorted(groups.items()):
        summary = {
            "workload": workload,
            "phase": phase,
            "trial_count": len(rows),
            "wall_seconds": stats([row["wall_seconds"] for row in rows]),
            "user_cpu_seconds": stats([row["user_cpu_seconds"] for row in rows]),
            "system_cpu_seconds": stats([row["system_cpu_seconds"] for row in rows]),
            "peak_rss_kib": stats([row["peak_rss_kib"] for row in rows]),
        }
        sizes = [artifact["file_size_bytes"] for row in rows for artifact in row.get("artifacts", [])]
        if sizes:
            summary["artifact_files"] = len(sizes)
            summary["artifact_bytes_per_trial_median"] = statistics.median(
                sum(artifact["file_size_bytes"] for artifact in row.get("artifacts", [])) for row in rows
            )
        evaluations = [row.get("evaluation") or row.get("manifest_evaluation") for row in rows]
        evaluations = [value for value in evaluations if isinstance(value, dict)]
        if evaluations:
            summary["evaluation"] = {
                key: sorted({value.get(key) for value in evaluations if value.get(key) is not None})
                for key in ("graph_lowerings", "cache_hits", "cache_misses", "cache_renders")
                if any(key in value for value in evaluations)
            }
        summaries.append(summary)
    independent_stems = [sample for sample in samples if sample["workload"] == "W07" and not sample["warmup"]]
    combined_trials = []
    for trial in sorted({sample["trial"] for sample in independent_stems}):
        rows = [sample for sample in independent_stems if sample["trial"] == trial]
        combined_trials.append({
            "trial": trial,
            "process_count": len(rows),
            "wall_seconds_sum": sum(sample["wall_seconds"] for sample in rows),
            "user_cpu_seconds_sum": sum(sample["user_cpu_seconds"] for sample in rows),
            "system_cpu_seconds_sum": sum(sample["system_cpu_seconds"] for sample in rows),
            "peak_rss_kib_max": max((sample["peak_rss_kib"] for sample in rows), default=0),
        })
    derived = {}
    if combined_trials:
        derived["W07_independent_five_processes_sequential"] = {
            "trials": combined_trials,
            "wall_seconds_sum": stats([row["wall_seconds_sum"] for row in combined_trials]),
            "user_cpu_seconds_sum": stats([row["user_cpu_seconds_sum"] for row in combined_trials]),
            "system_cpu_seconds_sum": stats([row["system_cpu_seconds_sum"] for row in combined_trials]),
            "per_process_peak_rss_kib_max": stats([row["peak_rss_kib_max"] for row in combined_trials]),
            "rss_note": "maximum among sequential child processes; not their sum or simultaneous memory",
        }
    for workload in ("W13", "W14", "W15", "W16"):
        rows = [sample for sample in samples if sample["workload"] == workload and not sample["warmup"]]
        trials = sorted({sample["trial"] for sample in rows})
        if not trials:
            continue
        totals = []
        for trial in trials:
            group = [sample for sample in rows if sample["trial"] == trial]
            totals.append({
                "trial": trial,
                "process_count": len(group),
                "wall_seconds_sum": sum(sample["wall_seconds"] for sample in group),
                "user_cpu_seconds_sum": sum(sample["user_cpu_seconds"] for sample in group),
                "system_cpu_seconds_sum": sum(sample["system_cpu_seconds"] for sample in group),
                "peak_rss_kib_max": max((sample["peak_rss_kib"] for sample in group), default=0),
            })
        derived[f"{workload}_sequential_workflow"] = {
            "trials": totals,
            "wall_seconds_sum": stats([row["wall_seconds_sum"] for row in totals]),
            "user_cpu_seconds_sum": stats([row["user_cpu_seconds_sum"] for row in totals]),
            "system_cpu_seconds_sum": stats([row["system_cpu_seconds_sum"] for row in totals]),
            "per_process_peak_rss_kib_max": stats([row["peak_rss_kib_max"] for row in totals]),
        }
    return {"configured_runs_per_phase": runs, "phases": summaries, "derived_workloads": derived}


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--runs", type=int, default=5)
    parser.add_argument("--warmups", type=int, default=1)
    parser.add_argument("--profile", action="store_true", help="collect opt-in FUNCTONE_PROFILE_PATH JSON from each timed child")
    parser.add_argument("--workloads", default="W01-W16", help="Comma-separated W01..W16 or range such as W01-W04")
    args = parser.parse_args()
    binary = args.binary.resolve()
    if args.runs < 1 or args.warmups < 0 or not binary.is_file():
        parser.error("runs must be positive, warmups nonnegative, and --binary must exist")
    if not hasattr(os, "wait4"):
        parser.error("This harness requires POSIX wait4 for independent per-process Peak RSS")
    selected: set[str] = set()
    for part in args.workloads.split(","):
        if "-" in part:
            first, last = part.split("-", 1)
            selected.update(f"W{i:02d}" for i in range(int(first[1:]), int(last[1:]) + 1))
        else:
            selected.add(part)
    unknown = selected - {f"W{i:02d}" for i in range(1, 17)}
    if unknown:
        parser.error(f"unknown workload(s): {sorted(unknown)}")

    args.output.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="functone-ai5a-") as temp_name:
        temp = Path(temp_name)
        inputs = temp / "inputs"
        outputs = temp / "outputs"
        inputs.mkdir()
        outputs.mkdir()
        afterglow = inputs / "afterglow.json"
        shown = subprocess.run([str(binary), "examples", "show", "afterglow"], check=True, capture_output=True)
        afterglow.write_bytes(shown.stdout)
        minimal = inputs / "minimal.json"
        minimal.write_bytes(subprocess.run([str(binary), "examples", "show", "minimal"], check=True, capture_output=True).stdout)
        jazz = ROOT / "examples/early_cli/jazz_demo_32bars_project.json"
        fblue = ROOT / "examples/ai1c_trials/frequency_of_blue.json"
        gain_source = inputs / "gain-before.json"
        gain_source.write_bytes((ROOT / "examples/early_cli/sine_gain_project.json").read_bytes())
        gain_obj = json.loads(gain_source.read_bytes())
        gain_after_obj = json.loads(gain_source.read_bytes())
        gain_after_obj["graphs"]["main"]["nodes"]["level"]["parameters"]["gain"]["value"] = 0.8
        gain_after = inputs / "gain-after.json"
        gain_after.write_text(json.dumps(gain_after_obj, indent=2) + "\n")

        note_source = inputs / "note-before.json"
        note_source.write_bytes((ROOT / "examples/early_cli/tempo_map_discovery_project.json").read_bytes())
        note_sha = sha256(note_source)
        note_request = inputs / "note-edit.json"
        note_request.write_text(json.dumps({"edit_version": 1, "input_sha256": note_sha, "operations": [{"action": "scale_note_amplitude", "selection": {"sequence_id": "melody", "note_ids": ["c4"]}, "factor": 0.8}]}))

        stem_request = inputs / "stems.json"
        stem_request.write_text(json.dumps({"stem_request_version": 1, "graph_id": "main", "stems": [{"id": stem, "node_id": stem, "port_id": "audio"} for stem in STEMS]}))
        shared_source = inputs / "shared-before.json"
        shared_source.write_bytes((ROOT / "examples/early_cli/multi_part_project.json").read_bytes())

        one_shot_dir = inputs / "asset-before"
        shutil.copytree(ROOT / "examples/early_cli/one_shot", one_shot_dir)
        asset_before_project = one_shot_dir / "functone.json"
        asset_after_dir = inputs / "asset-after"
        shutil.copytree(one_shot_dir, asset_after_dir)
        asset_after_project = asset_after_dir / "functone.json"
        asset_path = asset_after_dir / "assets/generated_cymbal.wav"
        import wave
        with wave.open(str(asset_path), "rb") as reader:
            params = reader.getparams()
            frames = bytearray(reader.readframes(params.nframes))
        if params.sampwidth not in (2, 3):
            asset_variant_available = False
        else:
            # Change one payload sample while preserving the original PCM shape.
            frames[0] ^= 1
            with wave.open(str(asset_path), "wb") as writer:
                writer.setparams(params)
                writer.writeframes(frames)
            asset_obj = json.loads(asset_after_project.read_bytes())
            asset_obj["assets"]["cymbal"]["file_hash"] = "sha256:" + sha256(asset_path)
            asset_after_project.write_text(json.dumps(asset_obj, indent=2) + "\n")
            asset_variant_available = True

        bench = Bench(binary, temp, args.runs, args.warmups, args.profile)

        def simple(workload: str, phase: str, argv_factory: Callable[[int, bool], list[str]], cwd: Path, artifact_factory: Callable[[int, bool], list[tuple[Path, str | None]]] = lambda _n, _w: []) -> None:
            bench.task(workload, phase, lambda_trial_factory(argv_factory, cwd, artifact_factory))

        # W01 — minimum complete Project: validation and one-second full render.
        if "W01" in selected:
            simple("W01", "validate", lambda n, w: ["validate", str(minimal), "--json"], ROOT)
            simple("W01", "render", lambda n, w: ["render", str(minimal), "--json", "--stats", "-o", str(outputs / f"W01-{n}-{int(w)}.wav")], ROOT,
                   lambda n, w: [(outputs / f"W01-{n}-{int(w)}.wav", None)])

        project_cases = {
            "W02": (jazz, ["--profile", "large"], "jazz32"),
            "W03": (afterglow, [], "afterglow"),
            "W04": (fblue, [], "frequency_of_blue"),
            "W05": (fblue, ["--range", "8s:12s"], None),
            "W06": (fblue, ["--range", "8s:12s", "--preview"], "frequency_of_blue_preview"),
            "W12": (fblue, [], "frequency_of_blue"),
        }
        for workload, (project, extra, expected_key) in project_cases.items():
            if workload not in selected:
                continue
            def factory(n: int, w: bool, workload: str = workload, project: Path = project, extra: list[str] = extra, expected_key: str | None = expected_key):
                wav = outputs / f"{workload}-{n}-{int(w)}.wav"
                exp = EXPECTED.get(expected_key) if expected_key else None
                return ["render", str(project), *extra, "--json", "--stats", "-o", str(wav)], ROOT, [(wav, exp)]
            phase = "exact_range" if workload == "W05" else "preview" if workload == "W06" else "full_render"
            bench.task(workload, phase, factory)

        # W07 — five independent top-level Node Output processes, sequential.
        if "W07" in selected:
            for stem in STEMS:
                def factory(n: int, w: bool, stem: str = stem):
                    wav = outputs / f"W07-{stem}-{n}-{int(w)}.wav"
                    return ["render", str(fblue), "--graph", "main", "--node", stem, "--port", "audio", "--json", "--stats", "-o", str(wav)], ROOT, [(wav, EXPECTED[stem])]
                bench.task("W07", f"independent_{stem}", factory)

        # W08 — shared multi-root Runtime Cache; final Manifest remains for W10.
        w08_manifest: Path | None = None
        if "W08" in selected or "W10" in selected:
            def factory(n: int, w: bool):
                out_dir = outputs / f"W08-{n}-{int(w)}"
                return ["stems", "render", str(fblue), "--request", str(stem_request), "--output-dir", str(out_dir), "--stats", "--json"], ROOT, []
            if "W08" in selected:
                bench.task("W08", "multi_output_full", factory)
                final_dir = outputs / f"W08-{args.runs}-0"
                w08_manifest = final_dir / "manifest.json"
            else:
                seed_dir = outputs / "W08-seed"
                subprocess.run([str(binary), "stems", "render", str(fblue), "--request", str(stem_request), "--output-dir", str(seed_dir), "--stats", "--json"], cwd=ROOT, check=True, capture_output=True)
                w08_manifest = seed_dir / "manifest.json"

        # W09 — render+analysis: WAV full analysis and supported internal domain.
        if "W09" in selected:
            def factory(n: int, w: bool, domain: str, options: list[str]):
                out_dir = outputs / f"W09-{domain}-{n}-{int(w)}"
                return ["stems", "render", str(fblue), "--request", str(stem_request), "--output-dir", str(out_dir), "--analyze", "--analysis-domain", domain, *options, "--json"], ROOT, []
            bench.task("W09", "render_plus_wav_analysis", lambda n, w: factory(n, w, "wav", ["--spectral", "--spectral-features", "--loudness", "--true-peak"]))
            bench.task("W09", "render_plus_internal_time_spectral", lambda n, w: factory(n, w, "internal", ["--spectral", "--spectral-features"]))

        # W10 — analysis of the last successful W08 artifact set.
        if "W10" in selected:
            if w08_manifest is None or not w08_manifest.exists():
                raise RuntimeError("W10 requires W08 to have produced a final Manifest")
            def factory(n: int, w: bool):
                out_dir = outputs / f"W10-{n}-{int(w)}"
                return ["stems", "analyze", str(w08_manifest), "--output-dir", str(out_dir), "--spectral", "--spectral-features", "--loudness", "--true-peak", "--json"], ROOT, []
            bench.task("W10", "analyze_existing_five_stems", factory)

        # W11 — separate and combined WAV analysis modes on FBlue full render.
        if "W11" in selected:
            source_wav = outputs / f"W04-{args.runs}-0.wav"
            if not source_wav.exists():
                # W04 may be omitted by a selected subset; prepare a single untimed input.
                subprocess.run([str(binary), "render", str(fblue), "-o", str(source_wav)], check=True)
            options = {
                "time_domain": ["--json"],
                "spectral_features": ["--spectral", "--fft-size", "4096", "--fft-hop", "2048", "--spectral-features", "--json"],
                "loudness_true_peak": ["--loudness", "--true-peak", "--json"],
                "combined": ["--spectral", "--fft-size", "4096", "--fft-hop", "2048", "--spectral-features", "--loudness", "--true-peak", "--json"],
            }
            for phase, opts in options.items():
                bench.task("W11", phase, lambda n, w, opts=opts: (["analyze", str(source_wav), *opts], ROOT, []))

        # W13 — Graph Gain edit as a managed JSON copy; validate/render/analyze.
        if "W13" in selected:
            def w13_steps(trial: int):
                before = outputs / f"W13-before-{trial}.wav"
                after = outputs / f"W13-after-{trial}.wav"
                return [
                    ("validate_before", ["validate", str(gain_source), "--json"], ROOT, []),
                    ("render_before", ["render", str(gain_source), "--json", "--stats", "-o", str(before)], ROOT, [(before, None)]),
                    ("validate_gain_changed", ["validate", str(gain_after), "--json"], ROOT, []),
                    ("render_gain_changed", ["render", str(gain_after), "--json", "--stats", "-o", str(after)], ROOT, [(after, None)]),
                    ("analyze_after", ["analyze", str(after), "--spectral", "--spectral-features", "--loudness", "--true-peak", "--json"], ROOT, []),
                ]
            for warmup in (True, False):
                iterations = range(-args.warmups, 0) if warmup else range(1, args.runs + 1)
                for trial in iterations:
                    bench.sequence("W13", trial, warmup, w13_steps)

        # W14 — semantic Note edit, preconditioned dry-run, validate, render/analyze.
        if "W14" in selected:
            def w14_steps(trial: int):
                before = outputs / f"W14-before-{trial}.wav"
                candidate = outputs / f"W14-candidate-{trial}.json"
                after = outputs / f"W14-after-{trial}.wav"
                return [
                    ("render_before", ["render", str(note_source), "--json", "--stats", "-o", str(before)], ROOT, [(before, None)]),
                    ("edit_dry_run", ["project", "edit", str(note_source), "--edits", str(note_request), "--output", str(candidate), "--dry-run", "--json"], ROOT, []),
                    ("edit_save", ["project", "edit", str(note_source), "--edits", str(note_request), "--output", str(candidate), "--json"], ROOT, [(candidate, None)]),
                    ("validate_after", ["validate", str(candidate), "--json"], ROOT, []),
                    ("render_after", ["render", str(candidate), "--json", "--stats", "-o", str(after)], ROOT, [(after, None)]),
                    ("analyze_after", ["analyze", str(after), "--json"], ROOT, []),
                ]
            for warmup in (True, False):
                iterations = range(-args.warmups, 0) if warmup else range(1, args.runs + 1)
                for trial in iterations:
                    bench.sequence("W14", trial, warmup, w14_steps)

        # W15 — detach shared Sequence, then change one detached Definition.
        if "W15" in selected:
            def w15_steps(trial: int):
                source_sha = sha256(shared_source)
                detach_request = inputs / f"W15-detach-{trial}.json"
                detach_request.write_text(json.dumps({"edit_version": 1, "input_sha256": source_sha, "operations": [{"action": "detach_instance", "parent_sequence_id": "song", "instance_id": "phrase_a", "new_sequence_id": "phrase_a_detached"}]}))
                original_wav = outputs / f"W15-original-{trial}.wav"
                detached = outputs / f"W15-detached-{trial}.json"
                detach_only_wav = outputs / f"W15-detached-{trial}.wav"
                after_request = inputs / f"W15-note-{trial}.json"
                changed = outputs / f"W15-changed-{trial}.json"
                changed_wav = outputs / f"W15-changed-{trial}.wav"
                yield ("render_original", ["render", str(shared_source), "--json", "--stats", "-o", str(original_wav)], ROOT, [(original_wav, None)])
                yield ("detach_dry_run", ["project", "edit", str(shared_source), "--edits", str(detach_request), "--output", str(detached), "--dry-run", "--json"], ROOT, [])
                yield ("detach_save", ["project", "edit", str(shared_source), "--edits", str(detach_request), "--output", str(detached), "--json"], ROOT, [(detached, None)])
                yield ("validate_detached", ["validate", str(detached), "--json"], ROOT, [])
                yield ("render_detached", ["render", str(detached), "--json", "--stats", "-o", str(detach_only_wav)], ROOT, [(detach_only_wav, None)])
                after_request.write_text(json.dumps({"edit_version": 1, "input_sha256": sha256(detached), "operations": [{"action": "scale_note_amplitude", "selection": {"sequence_id": "phrase_a_detached", "note_ids": ["p1"]}, "factor": 0.5}]}))
                yield ("edit_detached_dry_run", ["project", "edit", str(detached), "--edits", str(after_request), "--output", str(changed), "--dry-run", "--json"], ROOT, [])
                yield ("edit_detached_save", ["project", "edit", str(detached), "--edits", str(after_request), "--output", str(changed), "--json"], ROOT, [(changed, None)])
                yield ("validate_changed", ["validate", str(changed), "--json"], ROOT, [])
                yield ("render_changed", ["render", str(changed), "--json", "--stats", "-o", str(changed_wav)], ROOT, [(changed_wav, None)])
            for warmup in (True, False):
                iterations = range(-args.warmups, 0) if warmup else range(1, args.runs + 1)
                for trial in iterations:
                    bench.sequence("W15", trial, warmup, w15_steps)

        # W16 — Asset content change is supported when the fixture has PCM16/24.
        if "W16" in selected:
            if asset_variant_available:
                for label, project in (("asset_original", asset_before_project), ("asset_changed", asset_after_project)):
                    def factory(n: int, w: bool, label: str = label, project: Path = project):
                        wav = outputs / f"W16-{label}-{n}-{int(w)}.wav"
                        return ["render", str(project), "--json", "--stats", "-o", str(wav)], project.parent, [(wav, None)]
                    bench.task("W16", label, factory)

        results = {
            "schema_version": 1,
            "profiling_enabled": args.profile,
            "milestone": "AI5a Performance Baseline & Profiling",
            "measurement_policy": {"warmups_per_phase": args.warmups, "measured_runs_per_phase": args.runs, "outlier_policy": "retain all samples", "order": "W01, W02-W06, W12, W07-W11, W13-W16; within each phase warm-up then sequential trials; stem order piano,bass,drums,balance,room", "cli_process_isolation": "one fresh process per phase sample", "artifacts": "all generated files live in TemporaryDirectory and are removed after results are written"},
            "environment": metadata(binary),
            "input_projects": {"minimal": sha256(minimal), "jazz32": sha256(jazz), "afterglow": sha256(afterglow), "frequency_of_blue": sha256(fblue), "gain_before": sha256(gain_source), "gain_changed": sha256(gain_after), "note_before": sha256(note_source), "shared_sequence": sha256(shared_source), "one_shot_asset_original": sha256(one_shot_dir / "assets/generated_cymbal.wav"), "one_shot_asset_changed": sha256(asset_after_dir / "assets/generated_cymbal.wav") if asset_variant_available else None, "one_shot_project_original": sha256(asset_before_project), "one_shot_project_changed": sha256(asset_after_project) if asset_variant_available else None},
            "workload_notes": {"W07": "five independent top-level Node Output Render processes per trial, sequential; each process has independent wait4 rusage", "W08": "one multi-output stems render; Runtime Cache is process-local", "W09": "WAV Domain includes spectral/features/loudness/true-peak; internal domain includes time-domain/spectral only because internal loudness/true-peak are explicitly unsupported", "W10": "analyzes W08's final full Manifest; same requested WAV analysis settings as W09", "W12": "separate process repeats of W04; no cross-process Runtime Cache reuse", "W13": "Graph gain changed in a managed temporary JSON copy before timed CLI steps", "W14": "SHA-preconditioned Semantic Edit dry-run/save to new candidate; measured with validate/render/analyze", "W15": "AI4d shared Sequence detach then detached Note edit; temporary copies only", "W16": "PCM sample asset is altered in a copy and declared hash updated; original project/asset are unchanged"},
            "samples": bench.samples,
            "summary": summarize(bench.samples, args.runs),
        }
        args.output.write_text(json.dumps(results, indent=2, sort_keys=True) + "\n")
        print(f"results: {args.output}")
    return 0


def lambda_trial_factory(argv_factory: Callable[[int, bool], list[str]], cwd: Path, artifact_factory: Callable[[int, bool], list[tuple[Path, str | None]]]):
    # Adapter kept separate to make the output Path explicitly per sample.
    return lambda n, w: (argv_factory(n, w), cwd, artifact_factory(n, w))


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except (OSError, RuntimeError, subprocess.CalledProcessError, json.JSONDecodeError) as error:
        print(f"ai5a harness failed: {error}", file=sys.stderr)
        raise SystemExit(1)
