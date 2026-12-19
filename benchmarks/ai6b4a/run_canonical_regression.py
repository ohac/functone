#!/usr/bin/env python3
"""Run AI5f's nine canonical WAV/Stem artifacts with a supplied CLI binary."""

from __future__ import annotations

import argparse
import hashlib
import json
import pathlib
import subprocess
import tempfile

ROOT = pathlib.Path(__file__).resolve().parents[2]
EXPECTED = ROOT / "benchmarks/ai5f/canonical_hashes.json"


def sha(path: pathlib.Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(block)
    return digest.hexdigest()


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", type=pathlib.Path, required=True)
    parser.add_argument("--output", type=pathlib.Path, required=True)
    args = parser.parse_args()
    binary = args.binary.resolve()
    canonical = json.loads(EXPECTED.read_text())
    samples = {row["workload"]: row for row in canonical["samples"] if row.get("workload") in {"W02", "W03", "W04", "W06", "W08"}}
    result = {
        "task": "AI6b.4a AI5f canonical regression",
        "binary": str(binary),
        "binary_sha256": sha(binary),
        "source_commit": subprocess.run(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True, capture_output=True, check=True).stdout.strip(),
        "canonical_source": "benchmarks/ai5f/canonical_hashes.json",
        "outputs": [],
    }
    with tempfile.TemporaryDirectory(prefix="functone-ai6b4a-canonical-") as temporary:
        work = pathlib.Path(temporary)
        fblue = ROOT / "examples/ai1c_trials/frequency_of_blue.json"
        afterglow = work / "afterglow.json"
        shown = subprocess.run([str(binary), "examples", "show", "afterglow"], cwd=ROOT, text=True, capture_output=True, check=True)
        afterglow.write_text(shown.stdout)
        stem_request = work / "stems.json"
        stem_request.write_text(json.dumps({
            "stem_request_version": 1,
            "graph_id": "main",
            "stems": [{"id": name, "node_id": name, "port_id": "audio"} for name in ("piano", "bass", "drums", "balance", "room")],
        }, separators=(",", ":")) + "\n")
        cases = (
            ("W02", ["render", str(ROOT / "examples/early_cli/jazz_demo_32bars_project.json"), "--profile", "large", "--json", "--stats", "-o", str(work / "jazz.wav")], [work / "jazz.wav"]),
            ("W03", ["render", str(afterglow), "--json", "--stats", "-o", str(work / "afterglow.wav")], [work / "afterglow.wav"]),
            ("W04", ["render", str(fblue), "--json", "--stats", "-o", str(work / "frequency.wav")], [work / "frequency.wav"]),
            ("W06", ["render", str(fblue), "--range", "8s:12s", "--preview", "--json", "--stats", "-o", str(work / "preview.wav")], [work / "preview.wav"]),
            ("W08", ["stems", "render", str(fblue), "--request", str(stem_request), "--output-dir", str(work / "stems"), "--stats", "--json"], []),
        )
        for workload, command, output_paths in cases:
            completed = subprocess.run([str(binary), *command], cwd=ROOT, text=True, capture_output=True)
            record = {"workload": workload, "exit_status": completed.returncode, "stderr": completed.stderr}
            if completed.returncode != 0:
                record["error"] = completed.stdout
                result["outputs"].append(record)
                continue
            record["report"] = json.loads(completed.stdout)
            if workload == "W08":
                output_paths = sorted(path for path in (work / "stems").glob("*.wav") if path.is_file())
            expected_artifacts = samples[workload].get("artifacts", [])
            artifacts = []
            if workload == "W08":
                expected_by_name = {
                    pathlib.Path(artifact["path"]).name: artifact
                    for artifact in expected_artifacts
                    if pathlib.Path(artifact["path"]).suffix == ".wav"
                }
                actual_by_name = {path.name: path for path in output_paths}
                record["artifact_set_match"] = set(actual_by_name) == set(expected_by_name)
                if not record["artifact_set_match"]:
                    print(
                        f"FAIL {workload} Stem set expected={sorted(expected_by_name)} "
                        f"observed={sorted(actual_by_name)}",
                        flush=True,
                    )
                comparisons = [
                    (name, actual_by_name.get(name), expected_by_name[name])
                    for name in sorted(expected_by_name)
                ]
            else:
                record["artifact_set_match"] = len(output_paths) == len(expected_artifacts)
                if not record["artifact_set_match"]:
                    print(
                        f"FAIL {workload} artifact count expected={len(expected_artifacts)} "
                        f"observed={len(output_paths)}",
                        flush=True,
                    )
                comparisons = [
                    (
                        expected_artifacts[index]["path"],
                        output_paths[index] if index < len(output_paths) else None,
                        expected_artifacts[index],
                    )
                    for index in range(len(expected_artifacts))
                ]
            for canonical_name, path, expected in comparisons:
                if path is None:
                    artifacts.append({"path": canonical_name, "match": False, "error": "expected artifact missing"})
                    print(f"FAIL {workload}/{canonical_name}: expected artifact missing", flush=True)
                    continue
                actual_hash = sha(path)
                actual_bytes = path.stat().st_size
                expected_hash = expected["sha256"]
                expected_bytes = expected["file_size_bytes"]
                matches = actual_hash == expected_hash and actual_bytes == expected_bytes
                artifacts.append({
                    "path": path.name,
                    "canonical_path": canonical_name,
                    "bytes": actual_bytes,
                    "sha256": actual_hash,
                    "expected_bytes": expected_bytes,
                    "expected_sha256": expected_hash,
                    "match": matches,
                })
                print(
                    f"{'PASS' if matches else 'FAIL'} {workload}/{canonical_name} "
                    f"(file={path.name}): "
                    f"sha256 expected={expected_hash} observed={actual_hash}; "
                    f"bytes expected={expected_bytes} observed={actual_bytes}",
                    flush=True,
                )
            record["artifacts"] = artifacts
            record["all_hashes_match"] = bool(artifacts) and all(item["match"] for item in artifacts)
            if workload == "W08":
                manifest_path = work / "stems/manifest.json"
                manifest = json.loads(manifest_path.read_text())
                declared = {item["file"]: item for item in manifest.get("stems", [])}
                expected_stem_names = {
                    name for name in expected_by_name
                }
                record["manifest_sha256"] = sha(manifest_path)
                expected_manifest = next(
                    (
                        artifact for artifact in expected_artifacts
                        if pathlib.Path(artifact["path"]).name == "manifest.json"
                    ),
                    None,
                )
                record["manifest_bytes"] = manifest_path.stat().st_size
                record["manifest_expected_bytes"] = expected_manifest["file_size_bytes"] if expected_manifest else None
                record["manifest_expected_sha256"] = expected_manifest["sha256"] if expected_manifest else None
                print(
                    f"INFO W08/manifest.json: expected_sha256={record['manifest_expected_sha256']} "
                    f"observed_sha256={record['manifest_sha256']} (informational); "
                    f"expected_bytes={record['manifest_expected_bytes']} "
                    f"observed_bytes={record['manifest_bytes']}",
                    flush=True,
                )
                record["manifest_wav_consistency"] = set(declared) == expected_stem_names
                for name in sorted(expected_stem_names):
                    path = work / "stems" / name
                    item = declared.get(name)
                    expected_artifact = expected_by_name[name]
                    actual_hash = sha(path) if path.is_file() else None
                    actual_bytes = path.stat().st_size if path.is_file() else None
                    declared_hash = item.get("wav_sha256") if item else None
                    declared_bytes = item.get("file_size_bytes") if item else None
                    consistent = (
                        item is not None
                        and actual_hash == declared_hash
                        and actual_bytes == declared_bytes
                        and declared_hash == expected_artifact["sha256"]
                        and declared_bytes == expected_artifact["file_size_bytes"]
                    )
                    record["manifest_wav_consistency"] &= consistent
                    print(
                        f"{'PASS' if consistent else 'FAIL'} W08 manifest/{name}: "
                        f"declared_sha256={declared_hash} actual_sha256={actual_hash} "
                        f"expected_sha256={expected_artifact['sha256']}; "
                        f"declared_bytes={declared_bytes} actual_bytes={actual_bytes} "
                        f"expected_bytes={expected_artifact['file_size_bytes']}",
                        flush=True,
                    )
                if set(declared) != expected_stem_names:
                    print(
                        f"FAIL W08 manifest stem set expected={sorted(expected_stem_names)} "
                        f"observed={sorted(declared)}",
                        flush=True,
                    )
            result["outputs"].append(record)
    result["all_passed"] = all(
        row.get("exit_status") == 0
        and row.get("artifact_set_match") is True
        and row.get("all_hashes_match") is True
        and row.get("manifest_wav_consistency", True)
        for row in result["outputs"]
    )
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(result, indent=2, sort_keys=True) + "\n")
    print(json.dumps({"all_passed": result["all_passed"], "outputs": [{"workload": row["workload"], "hashes_match": row.get("all_hashes_match"), "manifest_wav_consistency": row.get("manifest_wav_consistency")} for row in result["outputs"]]}, indent=2))
    return 0 if result["all_passed"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
