#!/usr/bin/env python3
"""Validate, render, analyze, and hash-check MP10d recipe projects."""

from __future__ import annotations

import argparse
import csv
import hashlib
import json
import subprocess
import tempfile
from pathlib import Path


ROOT = Path(__file__).resolve().parents[2]
PROJECTS = ROOT / "examples" / "authoring" / "instrument_effect_recipes"


def run_json(binary: Path, *args: str) -> dict:
    result = subprocess.run([str(binary), *args], cwd=ROOT, text=True, capture_output=True)
    if result.returncode:
        raise RuntimeError(f"command failed ({result.returncode}): {result.args}\n{result.stderr}\n{result.stdout}")
    try:
        return json.loads(result.stdout)
    except json.JSONDecodeError as error:
        raise RuntimeError(f"expected JSON from {result.args}: {result.stdout}\n{result.stderr}") from error


def analyze(binary: Path, wav: Path, frame_range: str | None = None) -> dict:
    args = ["analyze", str(wav)]
    if frame_range is not None:
        args.extend(["--range", frame_range])
    args.append("--json")
    return run_json(binary, *args)


def db(value: float | None) -> float | None:
    if value is None or value <= 0:
        return None
    import math
    return 20.0 * math.log10(value)


def side_mid_db(path: Path) -> float | None:
    import math
    import wave

    with wave.open(str(path), "rb") as source:
        channels = source.getnchannels()
        width = source.getsampwidth()
        raw = source.readframes(source.getnframes())
    if channels != 2 or width != 3:
        return None
    values = []
    for offset in range(0, len(raw), 6):
        pair = []
        for index in (offset, offset + 3):
            value = int.from_bytes(raw[index:index + 3], "little", signed=False)
            if value & 0x800000:
                value -= 0x1000000
            pair.append(value / 8388608.0)
        values.append(pair)
    if not values:
        return None
    mid_power = sum(((left + right) * 0.5) ** 2 for left, right in values) / len(values)
    side_power = sum(((left - right) * 0.5) ** 2 for left, right in values) / len(values)
    if mid_power <= 0:
        return None
    if side_power <= 0:
        return float("-inf")
    return 10.0 * math.log10(side_power / mid_power)


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", type=Path, default=ROOT / "target/release/functone")
    parser.add_argument("--output", type=Path, default=ROOT / "benchmarks/mp10d/recipe_measurements.csv")
    options = parser.parse_args()
    binary = options.binary.resolve()
    if not binary.is_file():
        raise SystemExit(f"binary not found: {binary}")

    rows: list[dict] = []
    for project in sorted(PROJECTS.glob("*.json")):
        recipe = project.stem
        validation = run_json(binary, "validate", str(project), "--profile", "standard", "--json")
        if not validation.get("valid"):
            raise RuntimeError(f"validation failed: {recipe}: {validation.get('diagnostics')}")
        recipe_data = json.loads(project.read_text())
        main_nodes = recipe_data["graphs"]["main"]["nodes"]
        reverb_node = "room" if "room" in recipe_data["graphs"]["main"]["nodes"] else None
        stages = [("dry", "output", "dry"), ("processed", "output", "audio")]
        node_stage_names = {
            "source": "source_output",
            "pre_compressor": "compressor_input",
            "compressor": "compressor_output",
            "room": "reverb_output",
        }
        for node_id in main_nodes:
            stages.append((node_stage_names.get(node_id, f"node_{node_id}"), "node", node_id))

        with tempfile.TemporaryDirectory(prefix=f"functone-mp10d-{recipe}-") as temp_name:
            temp = Path(temp_name)
            for stage, selection, identifier in stages:
                first = temp / f"{stage}-1.wav"
                second = temp / f"{stage}-2.wav"
                if selection == "output":
                    args = ["project", "render", str(project), "--output", identifier]
                else:
                    args = ["project", "render", str(project), "--graph", "main", "--node", identifier, "--port", "audio"]
                args.extend(["--profile", "standard"])
                one = run_json(binary, *args, "-o", str(first), "--stats", "--json")
                two = run_json(binary, *args, "-o", str(second), "--stats", "--json")
                digest = one["output"]["sha256"]
                if digest != two["output"]["sha256"] or hashlib.sha256(first.read_bytes()).hexdigest() != hashlib.sha256(second.read_bytes()).hexdigest():
                    raise RuntimeError(f"non-deterministic render: {recipe}/{stage}")
                measured = analyze(binary, first)
                summary = measured["summary"]
                stats = summary["statistics"]
                node = one.get("node_output", {})
                q4_peak = node.get("internal_sample_peak")
                channels = measured["source"]["channel_count"]
                frames = measured["source"]["total_frames"]
                tail_first_rms = None
                tail_last_rms = None
                tail_change_db = None
                if stage == "processed" and reverb_node:
                    tail_frames = int(recipe_data["graphs"]["main"]["nodes"]["tail_pad"]["parameters"]["tail_frames"]["value"])
                    midpoint = frames - tail_frames // 2
                    tail_first_rms = analyze(binary, first, f"{frames - tail_frames}f:{midpoint}f")["summary"]["statistics"]["rms"]
                    tail_last_rms = analyze(binary, first, f"{midpoint}f:{frames}f")["summary"]["statistics"]["rms"]
                    if tail_first_rms > 0 and tail_last_rms > 0:
                        tail_change_db = db(tail_last_rms / tail_first_rms)
                rows.append({
                    "recipe_id": recipe,
                    "stage": stage,
                    "sample_rate": measured["source"]["sample_rate"],
                    "channels": channels,
                    "frames": frames,
                    "wav_bytes": first.stat().st_size,
                    "peak": stats["peak"],
                    "peak_dbfs": stats["peak_dbfs"],
                    "rms": stats["rms"],
                    "rms_dbfs": stats["rms_dbfs"],
                    "crest_factor": stats["crest_factor"],
                    "full_scale_count": stats["full_scale_count"],
                    "lr_correlation": summary.get("lr_correlation_coefficient"),
                    "side_mid_db": side_mid_db(first),
                    "tail_first_half_rms": tail_first_rms,
                    "tail_last_half_rms": tail_last_rms,
                    "tail_last_vs_first_db": tail_change_db,
                    "internal_sample_peak": q4_peak,
                    "pcm_out_of_range_count": node.get("pcm_out_of_range_count"),
                    "q4_28_endpoint_count": None,
                    "render_sha256": digest,
                    "repeat_sha256": two["output"]["sha256"],
                    "repeat_matches": digest == two["output"]["sha256"],
                })

    grouped: dict[str, dict[str, dict]] = {}
    for row in rows:
        grouped.setdefault(row["recipe_id"], {})[row["stage"]] = row
    for recipe_id, stages in grouped.items():
        for row in rows:
            if row["recipe_id"] != recipe_id:
                continue
            peak = row["internal_sample_peak"]
            if row["stage"] == "dry":
                peak = stages["source_output"]["internal_sample_peak"]
            elif row["stage"] == "processed":
                final_node = "reverb_output" if "reverb_output" in stages else "compressor_output"
                peak = stages[final_node]["internal_sample_peak"]
            # In Q4.28, i32 endpoints correspond to approximately +/-8. The
            # reported maximum magnitude proves an exact zero endpoint count
            # whenever it is finite and strictly below that rail.
            row["q4_28_endpoint_count"] = 0 if peak is not None and float(peak) < 8.0 else "unavailable"

    fields = list(rows[0])
    options.output.parent.mkdir(parents=True, exist_ok=True)
    with options.output.open("w", newline="") as output:
        writer = csv.DictWriter(output, fieldnames=fields, lineterminator="\n")
        writer.writeheader()
        writer.writerows(rows)
    print(json.dumps({"projects": len(list(PROJECTS.glob('*.json'))), "measured_outputs": len(rows), "csv": str(options.output), "all_repeat_hashes_match": all(row["repeat_matches"] for row in rows)}, indent=2))


if __name__ == "__main__":
    main()
