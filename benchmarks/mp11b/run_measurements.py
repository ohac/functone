#!/usr/bin/env python3
"""Render and measure the deterministic public MP11b Stereo Chorus fixture."""

from __future__ import annotations

import argparse
import hashlib
import json
import math
import os
import subprocess
import time
import wave
from pathlib import Path


OUTPUTS = {
    "dry": {"node": "dry_stereo", "phase_offset_cycles": None},
    "mono_chorus": {"node": "mono_chorus_stereo", "phase_offset_cycles": None},
    "stereo_phase_0": {"node": "stereo_chorus_phase_0", "phase_offset_cycles": 0.0},
    "stereo_phase_025": {
        "node": "stereo_chorus_phase_025",
        "phase_offset_cycles": 0.25,
    },
    "stereo_phase_05": {"node": "stereo_chorus_phase_05", "phase_offset_cycles": 0.5},
}


def pcm24(path: Path) -> tuple[int, int, int, list[list[int]]]:
    with wave.open(os.fspath(path), "rb") as stream:
        rate = stream.getframerate()
        channels = stream.getnchannels()
        width = stream.getsampwidth()
        frames = stream.getnframes()
        raw = stream.readframes(frames)
    if width != 3 or len(raw) != frames * channels * 3:
        raise ValueError(f"{path}: expected interleaved PCM24 with complete frames")
    planar = [[] for _ in range(channels)]
    for index in range(0, len(raw), 3 * channels):
        for channel in range(channels):
            offset = index + channel * 3
            value = raw[offset] | (raw[offset + 1] << 8) | (raw[offset + 2] << 16)
            if value & 0x800000:
                value -= 1 << 24
            planar[channel].append(value)
    return rate, channels, frames, planar


def rms(values: list[float]) -> float:
    return math.sqrt(sum(value * value for value in values) / len(values)) if values else 0.0


def correlation(left: list[float], right: list[float]) -> float | None:
    if len(left) != len(right) or not left:
        return None
    left_mean = sum(left) / len(left)
    right_mean = sum(right) / len(right)
    lx = [value - left_mean for value in left]
    rx = [value - right_mean for value in right]
    denominator = math.sqrt(sum(value * value for value in lx) * sum(value * value for value in rx))
    return sum(a * b for a, b in zip(lx, rx, strict=True)) / denominator if denominator else None


def measure(path: Path) -> dict:
    rate, channels, frames, planar = pcm24(path)
    scale = float(1 << 23)
    float_channels = [[value / scale for value in row] for row in planar]
    flat = [value for row in planar for value in row]
    result = {
        "sample_rate": rate,
        "channels": channels,
        "frames": frames,
        "wav_bytes": path.stat().st_size,
        "peak": max((abs(value) for value in flat), default=0) / scale,
        "rms": rms([value / scale for value in flat]),
        "pcm24_full_scale_samples": sum(abs(value) >= (1 << 23) for value in flat),
        "sha256": hashlib.sha256(path.read_bytes()).hexdigest(),
    }
    if channels == 2:
        left, right = float_channels
        mid = [(l + r) * 0.5 for l, r in zip(left, right, strict=True)]
        side = [(l - r) * 0.5 for l, r in zip(left, right, strict=True)]
        mid_rms = rms(mid)
        side_rms = rms(side)
        result.update(
            {
                "lr_correlation": correlation(left, right),
                "mid_rms": mid_rms,
                "side_rms": side_rms,
                "side_mid_db": 20.0 * math.log10(side_rms / mid_rms)
                if side_rms and mid_rms
                else None,
                "mono_fold_down_rms": mid_rms,
            }
        )
    return result


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument(
        "--project",
        type=Path,
        default=Path("examples/early_cli/stereo_chorus_project.json"),
    )
    parser.add_argument("--output-dir", type=Path, required=True)
    parser.add_argument("--result", type=Path, required=True)
    args = parser.parse_args()
    binary = args.binary.resolve()
    project = args.project.resolve()
    output_dir = args.output_dir.resolve()
    output_dir.mkdir(parents=True, exist_ok=True)

    measurements = {}
    for name, declaration in OUTPUTS.items():
        wav_path = output_dir / f"{name}.wav"
        command = [
            os.fspath(binary),
            "project",
            "render",
            os.fspath(project),
            "--profile",
            "standard",
            "--output",
            name,
            "--format",
            "pcm24",
            "-o",
            os.fspath(wav_path),
        ]
        started = time.perf_counter()
        rendered = subprocess.run(command, capture_output=True, text=True, check=False)
        elapsed_ms = (time.perf_counter() - started) * 1000.0
        if rendered.returncode:
            raise RuntimeError(f"{name}: {rendered.stderr.strip()}")
        info = measure(wav_path)
        info["wall_ms_process_inclusive"] = elapsed_ms
        info["node_id"] = declaration["node"]
        info["phase_offset_cycles"] = declaration["phase_offset_cycles"]
        measurements[name] = info

    same_zero_phase_as_mono_delay = (
        measurements["stereo_phase_0"]["sha256"] == measurements["mono_chorus"]["sha256"]
    )
    report = {
        "measurement_version": 1,
        "host": subprocess.run(["uname", "-srmo"], capture_output=True, text=True, check=True).stdout.strip(),
        "profile": "standard",
        "project": os.fspath(project),
        "binary": os.fspath(binary),
        "binary_sha256": hashlib.sha256(binary.read_bytes()).hexdigest(),
        "timing_scope": "One independent CLI process per output; process startup through completed WAV write.",
        "fixture_parameters": {
            "sample_rate": 48_000,
            "base_delay_seconds": 0.020,
            "depth_seconds": 0.002,
            "rate_hz": 0.8,
            "phase_cycles": 0.0,
            "mix": 0.30,
            "phase_offsets_cycles": [0.0, 0.25, 0.5],
            "explicit_tail_pad_frames": 24_000,
        },
        "outputs": measurements,
        "checks": {"phase_offset_zero_matches_mono_modulated_delay_bytes": same_zero_phase_as_mono_delay},
        "limitations": [
            "One timing observation per output; timings are illustrative and include process startup.",
            "Peak/RMS and correlation are signal measurements, not a perceptual quality rating.",
            "PCM full-scale count is after PCM24 encoding and is not an internal Q4.28 saturation counter.",
        ],
    }
    args.result.parent.mkdir(parents=True, exist_ok=True)
    args.result.write_text(json.dumps(report, indent=2) + "\n")
    print(json.dumps({"result": os.fspath(args.result), "phase_zero_matches": same_zero_phase_as_mono_delay}, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
