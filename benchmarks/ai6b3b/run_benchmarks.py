#!/usr/bin/env python3
"""Bounded AI6b.3b Release scaling benchmark (Linux, Python stdlib only).

All render children are independent processes measured with wait4. Generated
projects and rendered artifacts live under a temporary directory; only compact
reports and measurements are written to the requested output JSON.
"""

from __future__ import annotations

import argparse
import copy
import hashlib
import json
import os
import pathlib
import platform
import re
import statistics
import subprocess
import sys
import tempfile
import time
from typing import Any

ROOT = pathlib.Path(__file__).resolve().parents[2]
SINE = ROOT / "examples/early_cli/sine_gain_project.json"
EFFECTS = ROOT / "examples/early_cli/mp2a_effects_project.json"
SAMPLE = ROOT / "examples/early_cli/one_shot/functone.json"
JAZZ32 = ROOT / "examples/early_cli/jazz_demo_32bars_project.json"


def sha(path: pathlib.Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for block in iter(lambda: f.read(1024 * 1024), b""):
            h.update(block)
    return h.hexdigest()


def file_sha(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def ref(node: str) -> dict[str, str]:
    return {"kind": "node_output", "node": node, "port": "audio"}


def literal(value: Any) -> dict[str, Any]:
    return {"kind": "literal", "value": value}


def sine_project(frames: int, gains: int = 3) -> dict[str, Any]:
    p = json.loads(SINE.read_text())
    graph = p["graphs"]["main"]
    nodes: dict[str, Any] = {"tone": copy.deepcopy(graph["nodes"]["tone"])}
    nodes["tone"]["parameters"]["frames"] = literal(str(frames))
    previous = "tone"
    for i in range(gains):
        node = f"gain_{i}"
        nodes[node] = {
            "kind": "primitive", "op": "gain",
            "parameters": {"gain": literal(0.97)},
            "inputs": {"audio": ref(previous)},
        }
        previous = node
    graph["nodes"] = nodes
    graph["outputs"]["audio"]["source"] = ref(previous)
    p.setdefault("metadata", {})["name"] = f"AI6b3b Sine {frames}f Gain x{gains}"
    return p


def branch_project(frames: int, branches: int) -> dict[str, Any]:
    p = sine_project(frames, 0)
    graph = p["graphs"]["main"]
    nodes = {"tone": copy.deepcopy(graph["nodes"]["tone"])}
    inputs = []
    for i in range(branches):
        node = f"branch_{i}"
        nodes[node] = {
            "kind": "primitive", "op": "gain",
            "parameters": {"gain": literal(0.97)},
            "inputs": {"audio": ref("tone")},
        }
        inputs.append(ref(node))
    nodes["sum"] = {
        "kind": "primitive", "op": "mix_matrix",
        "parameters": {"matrix": literal([[1.0 / branches] * branches])},
        "inputs": {"audio": inputs},
    }
    graph["nodes"] = nodes
    graph["outputs"]["audio"]["source"] = ref("sum")
    p["metadata"]["name"] = f"AI6b3b shared source {branches} branches"
    return p


def effect_project() -> dict[str, Any]:
    p = json.loads(SINE.read_text())
    old = json.loads(EFFECTS.read_text())["graphs"]["main"]["nodes"]
    graph = p["graphs"]["main"]
    tone = copy.deepcopy(json.loads(SINE.read_text())["graphs"]["main"]["nodes"]["tone"])
    tone["parameters"]["frames"] = literal("96000")
    eq = copy.deepcopy(old["eq"])
    eq["inputs"]["audio"] = ref("tone")
    compress = copy.deepcopy(old["compress"])
    compress["inputs"]["audio"] = ref("eq")
    limit = copy.deepcopy(old["limit"])
    limit["inputs"]["audio"] = ref("compress")
    graph["nodes"] = {"tone": tone, "eq": eq, "compress": compress, "limit": limit}
    graph["outputs"]["audio"]["source"] = ref("limit")
    p.setdefault("metadata", {})["name"] = "AI6b3b 2 second Biquad Compressor Limiter"
    return p


def pad_zero_project() -> dict[str, Any]:
    p = sine_project(96000, 0)
    g = p["graphs"]["main"]
    g["nodes"]["pad"] = {
        "kind": "primitive", "op": "audio_pad",
        "parameters": {"tail_frames": literal("0")},
        "inputs": {"audio": ref("tone")},
    }
    g["outputs"]["audio"]["source"] = ref("pad")
    p["metadata"]["name"] = "AI6b3b zero tail Audio Pad control"
    return p


def sample_project(directory: pathlib.Path, duplicate_asset_id: bool) -> pathlib.Path:
    src = json.loads(SAMPLE.read_text())
    assets = pathlib.Path(SAMPLE.parent / "assets")
    (directory / "assets").mkdir(parents=True)
    (directory / "assets/generated_cymbal.wav").write_bytes((assets / "generated_cymbal.wav").read_bytes())
    if duplicate_asset_id:
        src["assets"]["cymbal_copy"] = copy.deepcopy(src["assets"]["cymbal"])
        src["assets"]["cymbal_copy"]["name"] = "Same bytes under separate Asset ID"
        src["sequences"]["pattern"]["samples"][1]["asset"] = "cymbal_copy"
    path = directory / "sample_reuse.json"
    path.write_text(json.dumps(src, indent=2) + "\n")
    return path


def write_project(path: pathlib.Path, project: dict[str, Any]) -> None:
    path.write_text(json.dumps(project, separators=(",", ":"), sort_keys=True) + "\n")


def child(binary: pathlib.Path, args: list[str], work: pathlib.Path, label: str) -> dict[str, Any]:
    stdout_path, stderr_path = work / f"{label}.stdout", work / f"{label}.stderr"
    out_fd = os.open(stdout_path, os.O_CREAT | os.O_TRUNC | os.O_WRONLY, 0o600)
    err_fd = os.open(stderr_path, os.O_CREAT | os.O_TRUNC | os.O_WRONLY, 0o600)
    began = time.monotonic_ns()
    pid = os.fork()
    if pid == 0:
        try:
            os.dup2(out_fd, 1); os.dup2(err_fd, 2)
            os.close(out_fd); os.close(err_fd)
            os.chdir(ROOT)
            os.execv(str(binary), [str(binary), *args])
        except BaseException as exc:
            os.write(2, f"benchmark child failed: {exc}\n".encode())
            os._exit(127)
    os.close(out_fd); os.close(err_fd)
    _, status, usage = os.wait4(pid, 0)
    wall = (time.monotonic_ns() - began) / 1e9
    stdout, stderr = stdout_path.read_bytes(), stderr_path.read_bytes()
    try:
        report: Any = json.loads(stdout)
    except (json.JSONDecodeError, UnicodeDecodeError):
        report = None
    return {
        "label": label, "exit_status": os.waitstatus_to_exitcode(status),
        "wall_seconds": wall, "user_cpu_seconds": usage.ru_utime,
        "system_cpu_seconds": usage.ru_stime, "peak_rss_kib": usage.ru_maxrss,
        "stdout_sha256": file_sha(stdout), "stderr_sha256": file_sha(stderr),
        "report": report,
    }


def summarize(runs: list[dict[str, Any]], warmup: dict[str, Any] | None) -> dict[str, Any]:
    keys = ("wall_seconds", "user_cpu_seconds", "system_cpu_seconds", "peak_rss_kib")
    summary: dict[str, Any] = {}
    for key in keys:
        values = [float(row[key]) for row in runs]
        summary[key] = {"min": min(values), "median": statistics.median(values), "max": max(values), "samples": values}
    hashes = [row.get("artifact", {}).get("sha256") for row in runs]
    if any(value is None for value in hashes):
        hashes = [row.get("artifact_set_sha256") for row in runs]
    summary["output_hashes"] = hashes
    summary["output_hash_consistent"] = bool(hashes) and len(set(hashes)) == 1
    if warmup:
        summary["warmup"] = {key: warmup.get(key) for key in keys}
    return summary


def compact_render_run(row: dict[str, Any], output: pathlib.Path | None, stem_dir: pathlib.Path | None) -> dict[str, Any]:
    report = row.get("report") if isinstance(row.get("report"), dict) else {}
    if output and output.is_file():
        row["artifact"] = {"bytes": output.stat().st_size, "sha256": sha(output)}
        selection = report.get("output", {})
        row["artifact"].update({k: selection[k] for k in ("sample_rate", "channels", "frames", "encoding") if k in selection})
    if stem_dir and stem_dir.is_dir():
        artifacts = []
        for f in sorted(stem_dir.iterdir()):
            if f.is_file():
                artifacts.append({"name": f.name, "bytes": f.stat().st_size, "sha256": sha(f)})
        row["artifacts"] = artifacts
        row["artifact_total_bytes"] = sum(a["bytes"] for a in artifacts)
        row["artifact_count_including_manifest"] = len(artifacts)
        row["stem_count"] = report.get("stem_count")
        row["artifact_set_sha256"] = file_sha(json.dumps(
            [{"name": a["name"], "sha256": a["sha256"]} for a in artifacts],
            sort_keys=True, separators=(",", ":")).encode())
        manifest_path = stem_dir / "manifest.json"
        if manifest_path.is_file():
            manifest = json.loads(manifest_path.read_text())
            records = []
            consistent = True
            for stem in manifest.get("stems", []):
                wav_path = stem_dir / stem["file"]
                actual_hash = sha(wav_path) if wav_path.is_file() else None
                consistent = consistent and actual_hash == stem.get("wav_sha256") and wav_path.stat().st_size == stem.get("file_size_bytes")
                records.append({k: stem.get(k) for k in ("id", "node_id", "port_id", "file", "wav_sha256", "file_size_bytes", "sample_rate", "channels", "native_frames", "start_frame", "end_frame", "output_frames")})
            row["manifest_sha256"] = sha(manifest_path)
            row["manifest_artifact_consistency"] = consistent
            row["stem_records"] = records
    row["resource_usage"] = report.get("resource_usage")
    row["render_plan"] = report.get("render_plan")
    row["evaluation"] = report.get("evaluation")
    row.pop("report", None)
    return row


def read_json(path: pathlib.Path) -> dict[str, Any]:
    return json.loads(path.read_text())


def make_t03_repeat(source: pathlib.Path, path: pathlib.Path, repeat: int) -> None:
    p = read_json(source)
    for base_id in ("epiano_song", "pad_song", "bell_song", "bass_song", "perc_song"):
        sid = f"{base_id}_repeat_{repeat}"
        p["sequences"][sid] = {
            "length": f"{80 * repeat}/1", "notes": [],
            "instances": [{"id": f"part_{i}", "sequence": base_id, "start": f"{80 * i}/1", "repeat": 1} for i in range(repeat)],
        }
        p["graphs"]["main"]["nodes"][base_id.replace("_song", "")]["sequence"]["value"] = sid
    # Repeat the tempo contour at each original 80-beat boundary.
    tempo = p["tempo_maps"]["tempo"]
    initial = copy.deepcopy(tempo.get("changes", []))
    changes = []
    for i in range(repeat):
        for change in initial:
            item = copy.deepcopy(change)
            item["at"] = f"{int(str(change['at']).split('/')[0]) + 80 * i}/1"
            changes.append(item)
    tempo["changes"] = changes
    p.setdefault("metadata", {})["name"] = f"AI6b.3b T03 repeated arrangement x{repeat} (preflight only)"
    write_project(path, p)


def host_info(binary: pathlib.Path) -> dict[str, Any]:
    try:
        rustc = subprocess.run(["rustc", "--version"], capture_output=True, text=True, check=False).stdout.strip()
    except OSError:
        rustc = None
    try:
        cargo = subprocess.run(["cargo", "--version"], capture_output=True, text=True, check=False).stdout.strip()
    except OSError:
        cargo = None
    cpu = None
    try:
        for line in pathlib.Path("/proc/cpuinfo").read_text().splitlines():
            if line.lower().startswith("model name"):
                cpu = line.split(":", 1)[1].strip(); break
    except OSError:
        pass
    def read(path: str) -> str | None:
        try: return pathlib.Path(path).read_text().strip()
        except OSError: return None
    meminfo = read("/proc/meminfo")
    mem_total = None
    if meminfo:
        for line in meminfo.splitlines():
            match = re.match(r"MemTotal:\s+(\d+)", line)
            if match:
                mem_total = int(match.group(1))
                break
    return {
        "host": platform.uname()._asdict(), "python": platform.python_version(),
        "rustc": rustc, "cargo": cargo, "cpu_model": cpu,
        "cpu_affinity_count": len(os.sched_getaffinity(0)) if hasattr(os, "sched_getaffinity") else None,
        "meminfo_mem_total_kib": mem_total,
        "cgroup_memory_max": read("/sys/fs/cgroup/memory.max"),
        "cgroup_cpu_max": read("/sys/fs/cgroup/cpu.max"),
        "binary_path": str(binary), "binary_sha256": sha(binary),
    }


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", type=pathlib.Path, required=True)
    parser.add_argument("--t03-project", type=pathlib.Path, required=True)
    parser.add_argument("--t03-stems", type=pathlib.Path, required=True)
    parser.add_argument("--t02-original", type=pathlib.Path, required=True)
    parser.add_argument("--t02-revision", type=pathlib.Path, required=True)
    parser.add_argument("--output", type=pathlib.Path, required=True)
    parser.add_argument("--runs", type=int, default=3)
    args = parser.parse_args()
    if args.runs < 3: parser.error("--runs must be at least 3")
    binary = args.binary.resolve()
    for f in (binary, args.t03_project, args.t03_stems, args.t02_original, args.t02_revision):
        if not f.is_file(): parser.error(f"file not found: {f}")
    result: dict[str, Any] = {
        "harness_version": 1, "task": "AI6b.3b", "measurement_profile": "native release, large Resource Profile, PCM24",
        "warmups": 1, "measured_runs": args.runs, "execution_order": [],
        "host": host_info(binary), "inputs": {}, "workloads": {},
        "method": "Linux fork/exec + wait4 per child; wall monotonic clock; ru_utime/ru_stime/ru_maxrss; sequential; ordinary Release binary; no allocator instrumentation",
        "payload_definition": "intermediate_channel_frames * 4 is a derived cumulative logical Q4.28 payload proxy only; it is neither peak-live payload nor RSS",
    }
    input_paths = {"t03": args.t03_project, "t03_stems": args.t03_stems, "t02_original": args.t02_original, "t02_revision": args.t02_revision}
    for name, path in input_paths.items(): result["inputs"][name] = {"sha256": sha(path), "bytes": path.stat().st_size}
    errors = 0
    with tempfile.TemporaryDirectory(prefix="functone-ai6b3b-") as temp_name:
        temp = pathlib.Path(temp_name)
        projects: dict[str, pathlib.Path] = {}
        cases: dict[str, pathlib.Path] = {}
        for seconds in (5, 15, 30, 60, 120, 180, 300):
            path = temp / f"gain_duration_{seconds}s.json"; write_project(path, sine_project(seconds * 48000, 3)); cases[f"gain_duration_{seconds}s"] = path
        for depth in (1, 2, 4, 8, 16):
            path = temp / f"gain_depth_{depth}.json"; write_project(path, sine_project(30 * 48000, depth)); cases[f"gain_depth_{depth}"] = path
        for branches, depth in ((2, 3), (4, 5)):
            chain = temp / f"serial_match_{branches}.json"; write_project(chain, sine_project(30 * 48000, depth)); cases[f"serial_match_{branches}"] = chain
            branch = temp / f"shared_branch_{branches}.json"; write_project(branch, branch_project(30 * 48000, branches)); cases[f"shared_branch_{branches}"] = branch
        effect = temp / "effect_chain.json"; write_project(effect, effect_project()); cases["gain_depth_3_2s_control"] = temp / "gain_3_2s.json"; write_project(cases["gain_depth_3_2s_control"], sine_project(96000, 3)); cases["dsp_effect_chain_2s"] = effect
        pad = temp / "pad_zero.json"; write_project(pad, pad_zero_project()); cases["audio_pad_tail_zero_control"] = pad
        sample_dir = temp / "sample_reuse"; sample_dir.mkdir(); cases["sample_same_bytes_distinct_asset_ids"] = sample_project(sample_dir, True)
        sample_base = temp / "sample_base"; sample_base.mkdir(); cases["sample_single_asset_baseline"] = sample_project(sample_base, False)
        cases["audio_pad_tail_zero_direct"] = temp / "pad_zero_direct.json"; write_project(cases["audio_pad_tail_zero_direct"], sine_project(96000, 0))
        for name, path in (("T03_original", args.t03_project), ("T02_original", args.t02_original), ("T02_revision", args.t02_revision)):
            cases[name] = path.resolve()
        # Historical 192 second repetitive Jazz project from the AI5c generator.
        sys.dont_write_bytecode = True
        sys.path.insert(0, str(ROOT))
        from benchmarks.ai5c.run_scaling import make_project as make_jazz, JAZZ32
        jazz = temp / "ai5c_jazz_192s.json"; make_jazz(JAZZ32, jazz, blocks=3, varied=False); cases["AI5c_jazz_192s"] = jazz
        t03ext = {}
        for repeat in (3, 5):
            path = temp / f"T03_repeat_{repeat}.json"; make_t03_repeat(args.t03_project, path, repeat)
            t03ext[f"T03_repeat_{repeat}_preflight_only"] = path

        # Add a sixth tap of the final root so Final vs multi-root bytes are explicit.
        stem_req = read_json(args.t03_stems)
        stem_req["stems"].append({"id": "final_master", "node_id": "master_limiter", "port_id": "audio"})
        request = temp / "t03_six_taps.json"; write_project(request, stem_req)
        result["t03_stem_request"] = {"project_taps": [{"id": s["id"], "node_id": s["node_id"], "port_id": s["port_id"]} for s in stem_req["stems"]], "requested_root_count": len(stem_req["stems"]), "note": "Node taps are not solo renders or additive stems"}
        graph_nodes = read_json(args.t03_project)["graphs"]["main"]["nodes"]
        root_ids = [tap["node_id"] for tap in stem_req["stems"]]
        reached = set()
        pending = list(root_ids)
        while pending:
            node_id = pending.pop()
            if node_id in reached or node_id not in graph_nodes:
                continue
            reached.add(node_id)
            def collect_refs(value: Any) -> None:
                if isinstance(value, dict):
                    if value.get("kind") == "node_output" and isinstance(value.get("node"), str):
                        pending.append(value["node"])
                    else:
                        for nested in value.values(): collect_refs(nested)
                elif isinstance(value, list):
                    for nested in value: collect_refs(nested)
            collect_refs(graph_nodes[node_id].get("inputs", {}))
        result["t03_stem_request"]["reached_node_ids"] = sorted(reached)
        result["t03_stem_request"]["reached_node_count"] = len(reached)

        def validate(name: str, project: pathlib.Path, render: bool, stems: bool = False, expected_resource_rejection: bool = False) -> dict[str, Any]:
            nonlocal errors
            v = child(binary, ["validate", str(project), "--profile", "large", "--json"], temp, f"{name}-validate")
            report = v.get("report") if isinstance(v.get("report"), dict) else {}
            plan = report.get("render_plan") or {}
            item: dict[str, Any] = {
                "project_sha256": sha(project), "project_bytes": project.stat().st_size,
                "validate_exit": v["exit_status"], "valid": report.get("valid"),
                "stage": report.get("stage"), "diagnostics": report.get("diagnostics"),
                "resource_usage": report.get("resource_usage"), "render_plan": plan,
                "intermediate_logical_payload_proxy_bytes": (plan.get("intermediate_channel_frames") * 4 if isinstance(plan.get("intermediate_channel_frames"), int) else None),
            }
            if v["exit_status"] != 0 or report.get("valid") is not True:
                item["expected_resource_rejection"] = expected_resource_rejection
                if expected_resource_rejection:
                    item["rejection_is_resource_diagnostic"] = any(
                        "resource" in str(d.get("code", "")).lower()
                        or "resource limit" in str(d.get("message", "")).lower()
                        for d in (report.get("diagnostics") or []) if isinstance(d, dict)
                    )
                    if not item["rejection_is_resource_diagnostic"]:
                        errors += 1
                else:
                    errors += 1
                return item
            if not render: return item
            measured: list[dict[str, Any]] = []
            warm_row = None
            count = args.runs + 1
            for i in range(count):
                label = f"{name}-{'warmup' if i == 0 else 'run'+str(i)}"
                if stems:
                    outdir = temp / f"{name}-out-{i}"; command = ["stems", "render", str(project), "--request", str(request), "--output-dir", str(outdir), "--profile", "large", "--format", "pcm24", "--stats", "--json"]
                    row = child(binary, command, temp, label)
                    row = compact_render_run(row, None, outdir)
                else:
                    outwav = temp / f"{name}-{i}.wav"; command = ["render", str(project), "--profile", "large", "--format", "pcm24", "--stats", "--json", "-o", str(outwav)]
                    row = child(binary, command, temp, label)
                    row = compact_render_run(row, outwav, None)
                result["execution_order"].append(label)
                if row["exit_status"] != 0:
                    errors += 1
                if stems and row.get("manifest_artifact_consistency") is not True:
                    errors += 1
                if i == 0: warm_row = row
                else: measured.append(row)
            item["measured_runs"] = measured
            item["summary"] = summarize(measured, warm_row)
            item["output_frames"] = [r.get("artifact", {}).get("frames") for r in measured] if not stems else None
            item["output_bytes"] = [r.get("artifact", {}).get("bytes") for r in measured] if not stems else [r.get("artifact_total_bytes") for r in measured]
            if stems:
                item["output_count"] = [r.get("stem_count") for r in measured]
                item["requested_root_count"] = len(stem_req["stems"])
            if not item["summary"]["output_hash_consistent"]: errors += 1
            return item

        for name, project in cases.items():
            render = True
            is_stems = name == "T03_original"
            if is_stems:
                # The Final Render is collected separately; this case validates and renders the 6 requested Node Taps.
                result["workloads"][name + "_six_root_stems"] = validate(name + "_stems", project, True, True)
                # Also record the one-root Final Output as its own repeated workload.
                result["workloads"][name + "_final"] = validate(name + "_final", project, True, False)
            elif name == "gain_depth_3_2s_control":
                result["workloads"][name] = validate(name, project, True)
            else:
                result["workloads"][name] = validate(name, project, render)
        # Pair control reports after all runs so equality is explicit rather than inferred from timings.
        for pair_name, left, right in (
            ("zero_pad_vs_direct", "audio_pad_tail_zero_control", "audio_pad_tail_zero_direct"),
            ("sample_reused_asset_id_vs_single_id", "sample_same_bytes_distinct_asset_ids", "sample_single_asset_baseline"),
        ):
            a = result["workloads"].get(left, {}).get("summary", {}).get("output_hashes")
            b = result["workloads"].get(right, {}).get("summary", {}).get("output_hashes")
            result["workloads"][pair_name] = {"compared_workloads": [left, right], "hashes_equal": bool(a and b and len(set(a + b)) == 1), "hashes_left": a, "hashes_right": b}
        # Resource-safe T03 extensions are Preflight only. Never bypass a rejection.
        for name, project in t03ext.items(): result["workloads"][name] = validate(name, project, False, expected_resource_rejection=True)
        base_frames = 2_992_264
        for repeat in (3, 5):
            name = f"T03_repeat_{repeat}_preflight_only"
            result["workloads"][name]["fixture_repeat_count"] = repeat
            result["workloads"][name]["estimated_duration_seconds_from_base_output_frames"] = base_frames * repeat / 48000

    output = {
        "schema_version": 1, "harness_version": result["harness_version"],
        "task": result["task"], "measurement_profile": result["measurement_profile"],
        "warmups": result["warmups"], "measured_runs": result["measured_runs"],
        "host": result["host"], "inputs": result["inputs"], "method": result["method"],
        "payload_definition": result["payload_definition"], "t03_stem_request": result.get("t03_stem_request"),
        "execution_order": result["execution_order"], "workloads": result["workloads"],
        "harness_exit_status": 0 if errors == 0 else 1,
    }
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(output, indent=2, sort_keys=True) + "\n")
    print(f"wrote {args.output}; workload_count={len(output['workloads'])}; harness_errors={errors}", file=sys.stderr)
    return 0 if errors == 0 else 1


if __name__ == "__main__":
    raise SystemExit(main())
