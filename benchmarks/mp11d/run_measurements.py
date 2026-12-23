#!/usr/bin/env python3
"""Measure MP11d preset previews and recipe outputs without keeping WAVs."""

from __future__ import annotations

import argparse
import hashlib
import json
import math
import subprocess
import tempfile
import wave
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
PRESETS = {
    "modulated_delay_chorus": ("modulated_delay", {"base_delay_seconds": .020, "depth_seconds": .002, "rate_hz": .8, "phase_cycles": 0., "feedback": 0., "mix": .3}, 24000),
    "modulated_delay_vibrato": ("modulated_delay", {"base_delay_seconds": .008, "depth_seconds": .002, "rate_hz": 4., "phase_cycles": 0., "feedback": 0., "mix": 1.}, 24000),
    "modulated_delay_flanger": ("modulated_delay", {"base_delay_seconds": .003, "depth_seconds": .0015, "rate_hz": .3, "phase_cycles": 0., "feedback": .65, "mix": .5}, 24000),
    "stereo_chorus_subtle": ("stereo_chorus", {"base_delay_seconds": .020, "depth_seconds": .002, "rate_hz": .8, "phase_cycles": 0., "phase_offset_cycles": .25, "mix": .3}, 24000),
    "stereo_chorus_deep": ("stereo_chorus", {"base_delay_seconds": .025, "depth_seconds": .004, "rate_hz": .9, "phase_cycles": 0., "phase_offset_cycles": .5, "mix": .45}, 24000),
    "tremolo_classic": ("tremolo", {"rate_hz": 4., "depth": .5, "phase_cycles": 0.}, 0),
    "auto_pan_slow": ("auto_pan", {"rate_hz": .5, "depth": .8, "phase_cycles": 0.}, 0),
}
RECIPES = ROOT / "examples/authoring/instrument_effect_recipes/modulation"


def run(binary: Path, *args: str) -> dict:
    result = subprocess.run([str(binary), *map(str, args)], cwd=ROOT, text=True, capture_output=True)
    if result.returncode:
        raise RuntimeError(f"{result.args} failed ({result.returncode})\n{result.stdout}\n{result.stderr}")
    try:
        return json.loads(result.stdout)
    except json.JSONDecodeError as exc:
        raise RuntimeError(f"expected JSON from {result.args}: {result.stdout}\n{result.stderr}") from exc


def pcm_metrics(path: Path, tail_start_frame: int | None = None) -> dict:
    with wave.open(str(path), "rb") as wav:
        channels, frames, width = wav.getnchannels(), wav.getnframes(), wav.getsampwidth()
        raw = wav.readframes(frames)
    if width != 3:
        raise RuntimeError(f"expected PCM24: {path} has {width * 8} bits")
    samples = []
    for offset in range(0, len(raw), width):
        value = int.from_bytes(raw[offset:offset + 3], "little", signed=False)
        if value & 0x800000:
            value -= 0x1000000
        samples.append(value / 8388608.0)
    peak = max((abs(x) for x in samples), default=0.0)
    rms = math.sqrt(sum(x * x for x in samples) / len(samples)) if samples else 0.0
    per = []
    for channel in range(channels):
        series = samples[channel::channels]
        per.append(math.sqrt(sum(x * x for x in series) / len(series)) if series else 0.0)
    correlation = None
    side_mid_db = None
    mono_rms = None
    if channels == 2 and frames:
        left, right = samples[0::2], samples[1::2]
        lm = sum(left) / frames
        rm = sum(right) / frames
        cov = sum((a - lm) * (b - rm) for a, b in zip(left, right))
        lv = sum((a - lm) ** 2 for a in left)
        rv = sum((b - rm) ** 2 for b in right)
        correlation = cov / math.sqrt(lv * rv) if lv > 0 and rv > 0 else None
        mid = [(a + b) * .5 for a, b in zip(left, right)]
        side = [(a - b) * .5 for a, b in zip(left, right)]
        mr = math.sqrt(sum(x*x for x in mid) / frames)
        sr = math.sqrt(sum(x*x for x in side) / frames)
        side_mid_db = 20 * math.log10(sr / mr) if mr and sr else (-math.inf if mr else None)
        mono_rms = math.sqrt(sum(((a + b) * .5) ** 2 for a, b in zip(left, right)) / frames)
    tail_first_rms = tail_last_rms = tail_change_db = None
    if tail_start_frame is not None:
        tail = [samples[frame * channels:(frame + 1) * channels] for frame in range(tail_start_frame, frames)]
        split = len(tail) // 2
        first = [value for frame_values in tail[:split] for value in frame_values]
        last = [value for frame_values in tail[split:] for value in frame_values]
        tail_first_rms = math.sqrt(sum(x*x for x in first) / len(first)) if first else 0.0
        tail_last_rms = math.sqrt(sum(x*x for x in last) / len(last)) if last else 0.0
        if tail_first_rms > 0 and tail_last_rms > 0:
            tail_change_db = 20 * math.log10(tail_last_rms / tail_first_rms)
    return {"channels": channels, "frames": frames, "sample_rate": 48000, "wav_bytes": path.stat().st_size,
            "peak": peak, "rms": rms, "channel_rms": per, "pcm24_full_scale_count": sum(abs(x) >= 1 for x in samples),
            "stereo_correlation": correlation, "side_mid_db": side_mid_db, "mono_fold_down_rms": mono_rms,
            "explicit_pad_start_frame": tail_start_frame, "explicit_pad_first_half_rms": tail_first_rms,
            "explicit_pad_last_half_rms": tail_last_rms, "explicit_pad_last_vs_first_db": tail_change_db,
            "sha256": hashlib.sha256(path.read_bytes()).hexdigest()}


def explicit_project(operation: str, params: dict, pad: int) -> dict:
    def lit(value): return {"kind": "literal", "value": value}
    def ref(node): return {"kind": "node_output", "node": node, "port": "audio"}
    nodes = {"source": {"kind": "primitive", "op": "sine", "parameters": {
        "frequency_hz": lit(440.0), "amplitude": lit(.6), "frames": lit("12000")}, "inputs": {}}}
    last = "source"
    if pad:
        nodes["pad"] = {"kind": "primitive", "op": "audio_pad", "parameters": {"tail_frames": lit(str(pad))}, "inputs": {"audio": ref(last)}}
        last = "pad"
    nodes["effect"] = {"kind": "primitive", "op": operation, "parameters": {k: lit(v) for k, v in params.items()}, "inputs": {"audio": ref(last)}}
    return {"format_version": 1, "settings": {"sample_rate": 48000}, "graphs": {"main": {
        "parameters": {}, "inputs": {}, "nodes": nodes,
        "outputs": {"audio": {"type": {"kind": "audio"}, "source": ref("effect")}}}}}


def render(binary: Path, project: Path, output: Path, *args: str) -> dict:
    command = [str(binary), "project", "render", str(project), "--profile", "standard", "--stats", "--json",
               "-o", str(output), *map(str, args)]
    process = subprocess.run(command, cwd=ROOT, text=True, capture_output=True)
    if process.returncode:
        raise RuntimeError(f"{command} failed ({process.returncode})\n{process.stdout}\n{process.stderr}")
    try:
        result = json.loads(process.stdout)
    except json.JSONDecodeError as exc:
        raise RuntimeError(f"expected JSON from {command}: {process.stdout}\n{process.stderr}") from exc
    result["_stderr"] = process.stderr
    return result


def node_internal(binary: Path, project: Path, node: str, output: Path) -> dict:
    summary = run(binary, "project", "render", str(project), "--graph", "main", "--node", node,
                  "--port", "audio", "--profile", "standard", "--stats", "--json", "-o", str(output))
    detail = summary.get("node_output", {})
    peak = detail.get("internal_sample_peak")
    return {"internal_q4_28_peak_magnitude": peak,
            "q4_28_endpoint_count": 0 if peak is not None and float(peak) < 8.0 else "unavailable",
            "pcm_out_of_range_count": detail.get("pcm_out_of_range_count")}


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", type=Path, default=ROOT / "target/release/functone")
    parser.add_argument("--output", type=Path, default=ROOT / "benchmarks/mp11d/measurements.json")
    args = parser.parse_args()
    binary = args.binary.resolve()
    if not binary.is_file():
        raise SystemExit(f"binary not found: {binary}")
    version = subprocess.run([str(binary), "--version"], cwd=ROOT, text=True, capture_output=True, check=True).stdout.strip()
    result = {"binary": str(binary), "binary_sha256": hashlib.sha256(binary.read_bytes()).hexdigest(),
              "version": version, "preset_catalog": [], "preset_previews": [],
              "explicit_operation_matches": [], "recipes": [], "persistent_cache": {}}
    with tempfile.TemporaryDirectory(prefix="functone-mp11d-") as temp_name:
        temp = Path(temp_name)
        for name, (op, params, pad) in PRESETS.items():
            info = run(binary, "presets", "info", f"effect:{name}", "--json")
            if info.get("fixed_parameters") != params or info.get("fixed_parameters_available") is not True:
                raise RuntimeError(f"catalog parameter mismatch for {name}: {info.get('fixed_parameters')}")
            expected_channels = 2 if op in ("stereo_chorus", "auto_pan") else 1
            if info.get("channels") != ("accepts Mono or Stereo; always outputs Stereo" if expected_channels == 2 else "preserves input channels"):
                raise RuntimeError(f"catalog channel contract mismatch for {name}: {info.get('channels')}")
            result["preset_catalog"].append({"id": name, "fixed_parameters_match": True,
                                               "channels": info["channels"], "preset_values_overridable": False})
            preview = temp / f"{name}-preview.wav"
            preview_command = subprocess.run([str(binary), "presets", "preview", f"effect:{name}",
                                               "--format", "pcm24", "-o", str(preview)],
                                              cwd=ROOT, text=True, capture_output=True)
            if preview_command.returncode:
                raise RuntimeError(f"preview failed for {name}: {preview_command.stderr}\n{preview_command.stdout}")
            explicit = temp / f"{name}-explicit-project.json"
            explicit.write_text(json.dumps(explicit_project(op, params, pad), separators=(",", ":")))
            explicit_wav = temp / f"{name}-explicit.wav"
            render(binary, explicit, explicit_wav)
            preview_hash = hashlib.sha256(preview.read_bytes()).hexdigest()
            explicit_hash = hashlib.sha256(explicit_wav.read_bytes()).hexdigest()
            if preview_hash != explicit_hash:
                raise RuntimeError(f"preset and explicit Operation differ for {name}: {preview_hash} != {explicit_hash}")
            internal = node_internal(binary, explicit, "effect", temp / f"{name}-internal.wav")
            result["preset_previews"].append({"id": name, **pcm_metrics(preview), **internal})
            result["explicit_operation_matches"].append({"id": name, "preset_sha256": preview_hash,
                                                            "explicit_sha256": explicit_hash, "matches": True})

        for project in sorted(RECIPES.glob("*.json")):
            validation = run(binary, "validate", str(project), "--profile", "standard", "--json")
            if not validation.get("valid"):
                raise RuntimeError(f"invalid recipe {project.name}: {validation}")
            one = temp / f"{project.stem}-1.wav"
            two = temp / f"{project.stem}-2.wav"
            first = render(binary, project, one, "--output", "audio")
            second = render(binary, project, two, "--output", "audio")
            if hashlib.sha256(one.read_bytes()).digest() != hashlib.sha256(two.read_bytes()).digest():
                raise RuntimeError(f"repeat WAV mismatch: {project.name}")
            run(binary, "analyze", str(one), "--json")
            recipe_data = json.loads(project.read_text())
            final_node = recipe_data["graphs"]["main"]["outputs"]["audio"]["source"]["node"]
            internal = node_internal(binary, project, final_node, temp / f"{project.stem}-internal.wav")
            pad_frames = int(recipe_data["graphs"]["main"]["nodes"]["tail_pad"]["parameters"]["tail_frames"]["value"])
            compressor_node = recipe_data["graphs"]["main"]["nodes"]["compressor"]
            compressor_input_node = compressor_node["inputs"]["audio"]["node"]
            compressor_levels = {}
            for label, node_id in (("input", compressor_input_node), ("output", "compressor")):
                tap = temp / f"{project.stem}-compressor-{label}.wav"
                run(binary, "project", "render", str(project), "--graph", "main", "--node", node_id,
                    "--port", "audio", "--profile", "standard", "--stats", "--json", "-o", str(tap))
                tap_analysis = run(binary, "analyze", str(tap), "--json")
                tap_stats = tap_analysis["summary"]["statistics"]
                compressor_levels[f"{label}_peak"] = tap_stats["peak"]
                compressor_levels[f"{label}_rms"] = tap_stats["rms"]
                compressor_levels[f"{label}_peak_dbfs"] = tap_stats["peak_dbfs"]
                compressor_levels[f"{label}_rms_dbfs"] = tap_stats["rms_dbfs"]
            compressor_levels["threshold_dbfs"] = compressor_node["inputs"]["threshold_dbfs"]["value"]["value"]
            compressor_levels["makeup_db"] = compressor_node["inputs"]["makeup_db"]["value"]["value"]
            exact = temp / f"{project.stem}-exact-range.wav"
            run(binary, "project", "render", str(project), "--profile", "standard", "--range", "1s:2s",
                "--stats", "--json", "-o", str(exact))
            with wave.open(str(one), "rb") as full_wav, wave.open(str(exact), "rb") as range_wav:
                full_wav.setpos(48_000)
                expected_pcm = full_wav.readframes(48_000)
                range_pcm = range_wav.readframes(range_wav.getnframes())
                exact_range_match = expected_pcm == range_pcm
            if not exact_range_match:
                raise RuntimeError(f"Exact Range PCM mismatch: {project.name}")
            request_path = temp / f"{project.stem}-stems.json"
            request_path.write_text(json.dumps({"stem_request_version": 1, "graph_id": "main", "stems": [
                {"id": "dry", "node_id": "source", "port_id": "audio"},
                {"id": "processed", "node_id": final_node, "port_id": "audio"},
            ]}))
            stem_dir = temp / f"{project.stem}-stems"
            run(binary, "stems", "render", str(project), "--request", str(request_path),
                "--output-dir", str(stem_dir), "--profile", "standard", "--stats", "--json")
            with wave.open(str(stem_dir / "processed.wav"), "rb") as processed_stem, wave.open(str(one), "rb") as full_wav:
                stem_matches = (processed_stem.getnchannels(), processed_stem.getnframes()) == (full_wav.getnchannels(), full_wav.getnframes())
            if not stem_matches:
                raise RuntimeError(f"Stem dimensions differ from processed output: {project.name}")
            recipe_metrics = pcm_metrics(one)
            recipe_metrics = pcm_metrics(one, recipe_metrics["frames"] - pad_frames)
            result["recipes"].append({"id": project.stem, "validation": "pass",
                                      "render": {**recipe_metrics, **internal},
                                      "repeat_sha256": second["output"]["sha256"], "repeat_matches": True,
                                      "compressor_input_output": compressor_levels,
                                      "exact_range_pcm_matches_full_crop": exact_range_match,
                                      "stem_dimensions_match": stem_matches})

        # A downstream-only modulation preset change must reuse the same renderer.
        cache_project = json.loads((RECIPES / "clean_chorus_guitar.json").read_text())
        original = temp / "cache-original.json"
        original.write_text(json.dumps(cache_project))
        cache_dir = temp / "cache"
        cold = render(binary, original, temp / "cache-cold.wav", "--cache-dir", str(cache_dir), "--output", "audio")
        warm = render(binary, original, temp / "cache-warm.wav", "--cache-dir", str(cache_dir), "--output", "audio")
        changed = json.loads(json.dumps(cache_project))
        changed["graphs"]["main"]["nodes"]["modulation"]["parameters"]["preset_id"]["value"] = "stereo_chorus_deep"
        changed_path = temp / "cache-changed.json"
        changed_path.write_text(json.dumps(changed))
        changed_cache = render(binary, changed_path, temp / "cache-changed-cached.wav", "--cache-dir", str(cache_dir), "--output", "audio")
        changed_plain = render(binary, changed_path, temp / "cache-changed-plain.wav", "--output", "audio")
        cached_hash = hashlib.sha256((temp / "cache-changed-cached.wav").read_bytes()).hexdigest()
        plain_hash = hashlib.sha256((temp / "cache-changed-plain.wav").read_bytes()).hexdigest()
        if cached_hash != plain_hash:
            raise RuntimeError("cache-enabled changed recipe differs from cache-disabled render")
        if "hits=1" not in warm.get("_stderr", "") or "hits=1" not in changed_cache.get("_stderr", ""):
            raise RuntimeError("warm or downstream-only edit did not report a Sequence Renderer cache hit")
        result["persistent_cache"] = {
            "cold_wav_sha256": cold["output"]["sha256"], "warm_wav_sha256": warm["output"]["sha256"],
            "changed_cached_sha256": cached_hash, "changed_uncached_sha256": plain_hash,
            "changed_output_matches": True, "cold_cache_stats": cold.get("persistent_cache"),
            "warm_cache_stats": warm.get("persistent_cache"), "changed_cache_stats": changed_cache.get("persistent_cache"),
            "cold_cache_stderr": cold.get("_stderr"), "warm_cache_stderr": warm.get("_stderr"),
            "changed_cache_stderr": changed_cache.get("_stderr"),
        }
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(result, indent=2, allow_nan=False) + "\n")
    print(json.dumps({"presets": len(result["preset_previews"]), "recipes": len(result["recipes"]),
                      "all_equivalent": all(x["matches"] for x in result["explicit_operation_matches"]),
                      "all_repeated": all(x["repeat_matches"] for x in result["recipes"]),
                      "cache_changed_output_matches": result["persistent_cache"]["changed_output_matches"],
                      "output": str(args.output)}, indent=2))


if __name__ == "__main__":
    main()
