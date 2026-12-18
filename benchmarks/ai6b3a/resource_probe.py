#!/usr/bin/env python3
"""Small, repeatable Resource-plan probes for AI6b.3a.

Uses checked-in early_cli examples without editing them. Reports the CLI's
preflight plan plus the logical Q4.28 payload implied by channel-frame counts;
this is not a heap or peak-live-memory measurement.
"""

from __future__ import annotations

import argparse
import copy
import hashlib
import json
import pathlib
import subprocess
import tempfile


ROOT = pathlib.Path(__file__).resolve().parents[2]
CASES = {
    "D1_gain": "examples/early_cli/sine_gain_project.json",
    "D7_multi_part": "examples/early_cli/multi_part_project.json",
    "D3_dynamics": "examples/early_cli/mp2a_effects_project.json",
    "D9_delay_reverb": "examples/early_cli/mp2b_delay_reverb_project.json",
    "D10_sample": "examples/early_cli/one_shot/functone.json",
}


def derived_project(base: dict[str, object], source: dict[str, object], branches: int) -> dict[str, object]:
    """Make a small shared-renderer -> parallel gains -> Mix fixture."""
    project = copy.deepcopy(base)
    graph = project["graphs"]["main"]
    nodes = {"tone": source}
    inputs = []
    for index in range(branches):
        node_id = f"branch_{index}"
        nodes[node_id] = {
            "kind": "primitive",
            "op": "gain",
            "parameters": {"gain": {"kind": "literal", "value": 0.5 + index * 0.1}},
            "inputs": {"audio": {"kind": "node_output", "node": "tone", "port": "audio"}},
        }
        inputs.append({"kind": "node_output", "node": node_id, "port": "audio"})
    nodes["sum"] = {
        "kind": "primitive",
        "op": "mix_matrix",
        "parameters": {"matrix": {"kind": "literal", "value": [
            [1.0 / branches] * branches, [1.0 / branches] * branches,
        ]}},
        "inputs": {"audio": inputs},
    }
    graph["nodes"] = nodes
    graph["outputs"]["audio"]["source"] = {
        "kind": "node_output", "node": "sum", "port": "audio",
    }
    project.setdefault("metadata", {})["name"] = f"AI6b.3a derived {branches}-branch probe"
    return project


def derived_chain(base: dict[str, object]) -> dict[str, object]:
    """Make a small source -> three serial Gain graph."""
    project = copy.deepcopy(base)
    graph = project["graphs"]["main"]
    nodes = {"tone": graph["nodes"]["tone"]}
    previous = "tone"
    for index in range(3):
        node_id = f"gain_{index}"
        nodes[node_id] = {
            "kind": "primitive", "op": "gain",
            "parameters": {"gain": {"kind": "literal", "value": 0.9}},
            "inputs": {"audio": {"kind": "node_output", "node": previous, "port": "audio"}},
        }
        previous = node_id
    graph["nodes"] = nodes
    graph["outputs"]["audio"]["source"] = {
        "kind": "node_output", "node": previous, "port": "audio",
    }
    project.setdefault("metadata", {})["name"] = "AI6b.3a derived three-Gain chain probe"
    return project


def run(binary: pathlib.Path, *args: str) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        [str(binary), *args], cwd=ROOT, text=True, capture_output=True, check=False
    )


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", type=pathlib.Path, required=True)
    parser.add_argument("--profile", choices=("standard", "large"), default="standard")
    parser.add_argument("--output", type=pathlib.Path)
    args = parser.parse_args()
    binary = args.binary.resolve()
    if not binary.is_file():
        parser.error(f"CLI binary does not exist: {binary}")
    cases: dict[str, object] = {}
    with tempfile.TemporaryDirectory(prefix="functone-ai6b3a-") as temporary:
        temp = pathlib.Path(temporary)
        for name, relative in CASES.items():
            project = ROOT / relative
            validation = run(binary, "validate", str(project), "--profile", args.profile, "--json")
            try:
                report = json.loads(validation.stdout)
            except json.JSONDecodeError as error:
                raise SystemExit(f"{name}: validate did not return JSON: {validation.stderr}") from error
            plan = report.get("render_plan") or {}
            usage = plan.get("resources") or []
            channel_frames = plan.get("intermediate_channel_frames")
            item: dict[str, object] = {
                "project": relative,
                "project_sha256": hashlib.sha256(project.read_bytes()).hexdigest(),
                "validate_exit": validation.returncode,
                "valid": report.get("valid"),
                "stage": report.get("stage"),
                "resource_profile": plan.get("resource_profile"),
                "render_plan": plan,
                "logical_intermediate_q4_28_payload_bytes": (
                    channel_frames * 4 if isinstance(channel_frames, int) else None
                ),
                "payload_note": "derived as channel_frames * sizeof(i32); excludes capacities, allocator overhead, scratch, and concurrent-liveness effects",
            }
            if validation.returncode == 0 and report.get("valid") is True:
                wav = temp / f"{name}.wav"
                rendered = run(
                    binary, "render", str(project), "--profile", args.profile,
                    "-o", str(wav), "--json",
                )
                item["render_exit"] = rendered.returncode
                try:
                    item["render_report"] = json.loads(rendered.stdout)
                except json.JSONDecodeError:
                    item["render_report"] = {"stdout": rendered.stdout[-4000:], "stderr": rendered.stderr[-4000:]}
                if wav.exists():
                    item["wav_bytes"] = wav.stat().st_size
                    item["wav_sha256"] = hashlib.sha256(wav.read_bytes()).hexdigest()
            else:
                item["diagnostics"] = report.get("diagnostics")
            cases[name] = item
        base = json.loads((ROOT / "examples/early_cli/sine_gain_project.json").read_text())
        source = copy.deepcopy(base["graphs"]["main"]["nodes"]["tone"])
        generated = {
            "D2_gain_chain": derived_chain(base),
            "D4_two_way_shared_branch_mix": derived_project(base, source, 2),
            "D5_four_way_shared_branch_mix": derived_project(base, source, 4),
        }
        for name, project_data in generated.items():
            project = temp / f"{name}.json"
            project.write_text(json.dumps(project_data, indent=2) + "\n")
            validation = run(binary, "validate", str(project), "--profile", args.profile, "--json")
            try:
                report = json.loads(validation.stdout)
            except json.JSONDecodeError as error:
                raise SystemExit(f"{name}: validate did not return JSON: {validation.stderr}") from error
            plan = report.get("render_plan") or {}
            channel_frames = plan.get("intermediate_channel_frames")
            item = {
                "project": "generated from examples/early_cli/multi_part_project.json in temporary directory",
                "project_sha256": hashlib.sha256(project.read_bytes()).hexdigest(),
                "validate_exit": validation.returncode,
                "valid": report.get("valid"),
                "stage": report.get("stage"),
                "resource_profile": plan.get("resource_profile"),
                "render_plan": plan,
                "logical_intermediate_q4_28_payload_bytes": channel_frames * 4 if isinstance(channel_frames, int) else None,
                "payload_note": "derived as channel_frames * sizeof(i32); excludes capacities, allocator overhead, scratch, and concurrent-liveness effects",
            }
            if validation.returncode == 0 and report.get("valid") is True:
                wav = temp / f"{name}.wav"
                rendered = run(binary, "render", str(project), "--profile", args.profile, "-o", str(wav), "--json")
                item["render_exit"] = rendered.returncode
                try:
                    item["render_report"] = json.loads(rendered.stdout)
                except json.JSONDecodeError:
                    item["render_report"] = {"stdout": rendered.stdout[-4000:], "stderr": rendered.stderr[-4000:]}
                if wav.exists():
                    item["wav_bytes"] = wav.stat().st_size
                    item["wav_sha256"] = hashlib.sha256(wav.read_bytes()).hexdigest()
            else:
                item["diagnostics"] = report.get("diagnostics")
            cases[name] = item
    result = {
        "harness_version": 1,
        "binary": binary.name,
        "binary_sha256": hashlib.sha256(binary.read_bytes()).hexdigest(),
        "profile": args.profile,
        "resource_usage_is_estimated_not_measured": True,
        "cases": cases,
    }
    encoded = json.dumps(result, indent=2, sort_keys=True) + "\n"
    if args.output:
        args.output.write_text(encoded)
    else:
        print(encoded, end="")
    return 0 if all(
        isinstance(case, dict)
        and case.get("valid") is True
        and case.get("render_exit") == 0
        for case in cases.values()
    ) else 1


if __name__ == "__main__":
    raise SystemExit(main())
