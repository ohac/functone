#!/usr/bin/env python3
"""Render and measure the public MP11c comparison outputs."""

from __future__ import annotations

import argparse
import hashlib
import json
import math
import subprocess
import time
import wave
from pathlib import Path


ROOT = Path(__file__).resolve().parents[2]
PROJECT = ROOT / "examples/early_cli/tremolo_auto_pan_project.json"
OUTPUTS = ("dry", "tremolo", "auto_pan")


def read_wav(path: Path) -> tuple[int, int, int, list[list[float]]]:
    with wave.open(str(path), "rb") as source:
        channels = source.getnchannels()
        sample_rate = source.getframerate()
        frames = source.getnframes()
        width = source.getsampwidth()
        if width != 3:
            raise RuntimeError(f"expected PCM24, found {width * 8}-bit output")
        raw = source.readframes(frames)
    planar = [[] for _ in range(channels)]
    full_scale = 0
    for frame in range(frames):
        for channel in range(channels):
            offset = (frame * channels + channel) * 3
            value = int.from_bytes(raw[offset : offset + 3], "little", signed=False)
            if value & 0x800000:
                value -= 0x1000000
            if value in (-0x800000, 0x7FFFFF):
                full_scale += 1
            planar[channel].append(value / 8388608.0)
    return sample_rate, frames, full_scale, planar


def rms(values: list[float]) -> float:
    return math.sqrt(sum(value * value for value in values) / len(values)) if values else 0.0


def correlate(left: list[float], right: list[float]) -> float | None:
    if not left or len(left) != len(right):
        return None
    lmean = sum(left) / len(left)
    rmean = sum(right) / len(right)
    lcentered = [sample - lmean for sample in left]
    rcentered = [sample - rmean for sample in right]
    denom = math.sqrt(sum(sample * sample for sample in lcentered) * sum(sample * sample for sample in rcentered))
    return sum(a * b for a, b in zip(lcentered, rcentered)) / denom if denom else None


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", type=Path, default=ROOT / "target/release/functone")
    parser.add_argument("--output-dir", type=Path, required=True)
    parser.add_argument("--result", type=Path, required=True)
    args = parser.parse_args()
    binary = args.binary.resolve()
    args.output_dir.mkdir(parents=True, exist_ok=True)
    result: dict = {
        "measurement_version": 1,
        "project": str(PROJECT.relative_to(ROOT)),
        "binary_sha256": hashlib.sha256(binary.read_bytes()).hexdigest(),
        "timing_scope": "One independent CLI process from startup through completed WAV write; single observation, descriptive only.",
        "outputs": {},
    }
    for output in OUTPUTS:
        wav_path = args.output_dir / f"{output}.wav"
        command = [str(binary), "project", "render", str(PROJECT), "--output", output, "--stats", "--json", "-o", str(wav_path)]
        started = time.perf_counter()
        completed = subprocess.run(command, cwd=ROOT, text=True, capture_output=True)
        elapsed_ms = (time.perf_counter() - started) * 1000.0
        if completed.returncode:
            raise RuntimeError(f"render failed for {output}: {completed.stderr}\n{completed.stdout}")
        report = json.loads(completed.stdout)
        sample_rate, frames, full_scale, channels = read_wav(wav_path)
        window_frames = max(1, sample_rate // 4)
        channel_rms_windows = [
            [rms(channel[start : start + window_frames]) for start in range(0, frames, window_frames)]
            for channel in channels
        ]
        mono = [(left + right) * 0.5 for left, right in zip(channels[0], channels[1])] if len(channels) == 2 else channels[0]
        item = {
            "sample_rate": sample_rate,
            "channels": len(channels),
            "frames": frames,
            "wav_bytes": wav_path.stat().st_size,
            "sha256": hashlib.sha256(wav_path.read_bytes()).hexdigest(),
            "peak": max((abs(sample) for channel in channels for sample in channel), default=0.0),
            "rms": rms([sample for channel in channels for sample in channel]),
            "channel_rms_250ms": channel_rms_windows,
            "pcm24_full_scale_samples": full_scale,
            "lr_correlation": correlate(channels[0], channels[1]) if len(channels) == 2 else None,
            "mono_fold_down_rms": rms(mono),
            "wall_ms_process_inclusive": elapsed_ms,
            "cli_report_elapsed_ms": report.get("timing", {}).get("elapsed_ms"),
        }
        repeat = args.output_dir / f"{output}-repeat.wav"
        repeated = subprocess.run([str(binary), "project", "render", str(PROJECT), "--output", output, "-o", str(repeat)], cwd=ROOT, text=True, capture_output=True)
        if repeated.returncode or hashlib.sha256(repeat.read_bytes()).hexdigest() != item["sha256"]:
            raise RuntimeError(f"repeat render hash mismatch for {output}: {repeated.stderr}")
        item["repeat_hash_matches"] = True
        result["outputs"][output] = item

    auto = result["outputs"]["auto_pan"]
    result["checks"] = {
        "auto_pan_is_stereo": auto["channels"] == 2,
        "dry_and_tremolo_are_mono": result["outputs"]["dry"]["channels"] == result["outputs"]["tremolo"]["channels"] == 1,
        "all_rerenders_match": all(item["repeat_hash_matches"] for item in result["outputs"].values()),
    }
    if not all(result["checks"].values()):
        raise RuntimeError(f"output contract failed: {result['checks']}")
    args.result.parent.mkdir(parents=True, exist_ok=True)
    args.result.write_text(json.dumps(result, indent=2, sort_keys=True) + "\n")
    print(json.dumps({"status": "complete", "result": str(args.result), "outputs": {key: value["sha256"] for key, value in result["outputs"].items()}}, indent=2))


if __name__ == "__main__":
    main()
