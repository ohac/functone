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
            expected_by_name = {
                pathlib.Path(artifact["path"]).name: artifact["sha256"]
                for artifact in expected_artifacts
            }
            artifacts = []
            for index, path in enumerate(output_paths):
                actual = sha(path)
                expected = expected_by_name.get(path.name)
                if workload != "W08" and index < len(expected_artifacts):
                    expected = expected_artifacts[index]["sha256"]
                artifacts.append({"path": path.name, "bytes": path.stat().st_size, "sha256": actual, "expected_sha256": expected, "match": actual == expected})
            record["artifacts"] = artifacts
            record["all_hashes_match"] = bool(artifacts) and all(item["match"] for item in artifacts)
            if workload == "W08":
                manifest_path = work / "stems/manifest.json"
                manifest = json.loads(manifest_path.read_text())
                record["manifest_sha256"] = sha(manifest_path)
                record["manifest_wav_consistency"] = all(
                    sha(work / "stems" / item["file"]) == item["wav_sha256"]
                    and (work / "stems" / item["file"]).stat().st_size == item["file_size_bytes"]
                    for item in manifest.get("stems", [])
                )
            result["outputs"].append(record)
    result["all_passed"] = all(row.get("exit_status") == 0 and row.get("all_hashes_match") is True and row.get("manifest_wav_consistency", True) for row in result["outputs"])
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(result, indent=2, sort_keys=True) + "\n")
    print(json.dumps({"all_passed": result["all_passed"], "outputs": [{"workload": row["workload"], "hashes_match": row.get("all_hashes_match"), "manifest_wav_consistency": row.get("manifest_wav_consistency")} for row in result["outputs"]]}, indent=2))
    return 0 if result["all_passed"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
