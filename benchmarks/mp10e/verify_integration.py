#!/usr/bin/env python3
"""Verify MP10e project rendering, persistent-cache reuse, taps and exact range."""

from __future__ import annotations

import argparse
import hashlib
import json
import re
import subprocess
import tempfile
import wave
from pathlib import Path


ROOT = Path(__file__).resolve().parents[2]
PROJECT = ROOT / "examples/authoring/small_ensemble_jazz_recipe_integration.json"
STEM_REQUEST = ROOT / "examples/authoring/small_ensemble_jazz_recipe_stems.json"


def run(binary: Path, args: list[str], *, expect_success: bool = True) -> tuple[dict, str]:
    result = subprocess.run([str(binary), *args], cwd=ROOT, text=True, capture_output=True)
    if expect_success and result.returncode:
        raise RuntimeError(f"command failed ({result.returncode}): {args}\n{result.stderr}\n{result.stdout}")
    if not expect_success and not result.returncode:
        raise RuntimeError(f"command unexpectedly succeeded: {args}")
    try:
        report = json.loads(result.stdout)
    except json.JSONDecodeError:
        report = {"stdout": result.stdout}
    return report, result.stderr


def cache_counts(stderr: str) -> dict[str, int] | None:
    match = re.search(r"persistent_sequence_cache hits=(\d+) misses=(\d+) skips=(\d+) bytes_read=(\d+) bytes_written=(\d+).*?evicted_entries=(\d+) evicted_bytes=(\d+)", stderr)
    if not match:
        return None
    values = [int(value) for value in match.groups()]
    return dict(zip(("hits", "misses", "skips", "bytes_read", "bytes_written", "evicted_entries", "evicted_bytes"), values))


def wav_info(path: Path) -> dict:
    with wave.open(str(path), "rb") as wav:
        params = wav.getparams()
        pcm = wav.readframes(params.nframes)
    return {"channels": params.nchannels, "sample_rate": params.framerate,
            "frames": params.nframes, "sample_width_bytes": params.sampwidth,
            "bytes": path.stat().st_size,
            "sha256": hashlib.sha256(path.read_bytes()).hexdigest(), "pcm": pcm}


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", type=Path, default=ROOT / "target/release/functone")
    parser.add_argument("--output", type=Path, required=True)
    options = parser.parse_args()
    binary = options.binary.resolve()
    result: dict = {"binary": str(binary), "binary_sha256": hashlib.sha256(binary.read_bytes()).hexdigest()}

    standard, _ = run(binary, ["validate", str(PROJECT), "--profile", "standard", "--json"], expect_success=False)
    result["standard_validate"] = standard
    standard_failure = standard.get("diagnostics", [{}])[0].get("details", {})
    if standard_failure.get("resource") != "intermediate_channel_frames" or standard_failure.get("used") != 17_010_000 or standard_failure.get("limit") != 16_000_000:
        raise RuntimeError(f"standard Profile failed for a different reason: {standard.get('diagnostics')}")
    large, _ = run(binary, ["validate", str(PROJECT), "--profile", "large", "--json"])
    if not large.get("valid") or large.get("completion") != "complete":
        raise RuntimeError(f"large Profile did not complete Preflight: {large}")
    result["large_resource_usage"] = large.get("resource_usage")

    with tempfile.TemporaryDirectory(prefix="functone-mp10e-") as temporary:
        base = Path(temporary)
        cache = base / "cache"
        paths = {name: base / f"{name}.wav" for name in ("uncached", "cold", "warm")}
        reports: dict[str, dict] = {}
        reports["uncached"], _ = run(binary, ["render", str(PROJECT), "--profile", "large", "--stats", "--json", "-o", str(paths["uncached"])])
        reports["cold"], cold_log = run(binary, ["render", str(PROJECT), "--profile", "large", "--cache-dir", str(cache), "--stats", "--json", "-o", str(paths["cold"])])
        reports["warm"], warm_log = run(binary, ["render", str(PROJECT), "--profile", "large", "--cache-dir", str(cache), "--stats", "--json", "-o", str(paths["warm"])])
        wavs = {key: wav_info(path) for key, path in paths.items()}
        hashes = {key: item["sha256"] for key, item in wavs.items()}
        if len(set(hashes.values())) != 1:
            raise RuntimeError(f"uncached/cold/warm output differs: {hashes}")
        cold_counts, warm_counts = cache_counts(cold_log), cache_counts(warm_log)
        if cold_counts is not None and (cold_counts["hits"], cold_counts["misses"], cold_counts["skips"]) != (0, 4, 0):
            raise RuntimeError(f"cold cache had unexpected status: {cold_counts}")
        if warm_counts is not None and (warm_counts["hits"], warm_counts["misses"], warm_counts["skips"]) != (4, 0, 0):
            raise RuntimeError(f"warm cache had unexpected status: {warm_counts}")
        result["full_render"] = {
            "wav": {key: {k: v for k, v in item.items() if k != "pcm"} for key, item in wavs.items()},
            "cache_cold": cold_counts, "cache_warm": warm_counts,
            "timings_ms": {key: reports[key].get("timing", {}).get("elapsed_ms") for key in reports},
            "statistics": reports["uncached"].get("statistics"),
        }

        edited = json.loads(PROJECT.read_text())
        edited["graphs"]["main"]["nodes"]["guitar_eq_2"]["inputs"]["gain_db"]["value"]["value"] = -4.0
        edited_path = base / "downstream_eq_edit.json"
        edited_path.write_text(json.dumps(edited))
        edited_cached_path, edited_plain_path = base / "downstream_cached.wav", base / "downstream_uncached.wav"
        edited_cached, edit_log = run(binary, ["render", str(edited_path), "--profile", "large", "--cache-dir", str(cache), "--stats", "--json", "-o", str(edited_cached_path)])
        edited_plain, _ = run(binary, ["render", str(edited_path), "--profile", "large", "--stats", "--json", "-o", str(edited_plain_path)])
        edit_hashes = [wav_info(path)["sha256"] for path in (edited_cached_path, edited_plain_path)]
        if edit_hashes[0] != edit_hashes[1] or edit_hashes[0] == hashes["uncached"]:
            raise RuntimeError("downstream EQ edit did not match uncached output / change the mix")
        edit_counts = cache_counts(edit_log)
        if edit_counts is not None and (edit_counts["hits"], edit_counts["misses"], edit_counts["skips"]) != (4, 0, 0):
            raise RuntimeError(f"downstream edit did not reuse all renderers: {edit_counts}")

        model = json.loads(PROJECT.read_text())
        model["graphs"]["guitar_voice"]["nodes"]["instrument"]["parameters"]["model_version"]["value"] = 1
        model_path = base / "guitar_v1.json"
        model_path.write_text(json.dumps(model))
        model_cache_path, model_plain_path = base / "guitar_v1_cached.wav", base / "guitar_v1_uncached.wav"
        model_cached, model_log = run(binary, ["render", str(model_path), "--profile", "large", "--cache-dir", str(cache), "--stats", "--json", "-o", str(model_cache_path)])
        model_plain, _ = run(binary, ["render", str(model_path), "--profile", "large", "--stats", "--json", "-o", str(model_plain_path)])
        model_hashes = [wav_info(path)["sha256"] for path in (model_cache_path, model_plain_path)]
        if model_hashes[0] != model_hashes[1] or model_hashes[0] == hashes["uncached"]:
            raise RuntimeError("model_version change did not match uncached output / change the mix")
        model_counts = cache_counts(model_log)
        if model_counts is not None and (model_counts["hits"], model_counts["misses"], model_counts["skips"]) != (3, 1, 0):
            raise RuntimeError(f"model_version change did not isolate one renderer: {model_counts}")
        result["edits"] = {
            "downstream_eq_gain_db": {"cached_sha256": edit_hashes[0], "uncached_sha256": edit_hashes[1], "cache": edit_counts, "elapsed_ms": edited_cached.get("timing", {}).get("elapsed_ms")},
            "guitar_model_version_2_to_1": {"cached_sha256": model_hashes[0], "uncached_sha256": model_hashes[1], "cache": model_counts, "elapsed_ms": model_cached.get("timing", {}).get("elapsed_ms")},
        }

        range_path = base / "exact-range.wav"
        range_report, _ = run(binary, ["render", str(PROJECT), "--profile", "large", "--range", "6s:14s", "--stats", "--json", "-o", str(range_path)])
        full_pcm = wavs["uncached"]["pcm"]
        range_wav = wav_info(range_path)
        start, end = 6 * 48000 * 2 * 3, 14 * 48000 * 2 * 3
        if range_wav["pcm"] != full_pcm[start:end]:
            raise RuntimeError("Exact Range PCM does not match the full render slice")
        result["exact_range"] = {k: v for k, v in range_wav.items() if k != "pcm"} | {"source_range_seconds": "6:14", "timing_ms": range_report.get("timing", {}).get("elapsed_ms"), "matches_full_pcm_slice": True}

        stem_dir = base / "stems"
        stems, stem_log = run(binary, ["stems", "render", str(PROJECT), "--request", str(STEM_REQUEST), "--output-dir", str(stem_dir), "--profile", "large", "--cache-dir", str(cache), "--stats", "--analyze", "--json"])
        manifest_path = stem_dir / "manifest.json"
        manifest = json.loads(manifest_path.read_text())
        stem_files = sorted(path for path in stem_dir.glob("*.wav"))
        file_details = [{k: v for k, v in wav_info(path).items() if k != "pcm"} | {"name": path.name} for path in stem_files]
        by_name = {item["name"]: item for item in file_details}
        for declaration in manifest.get("stems", []):
            actual = by_name.get(declaration.get("file"))
            if actual is None or actual["sha256"] != declaration.get("wav_sha256") or actual["bytes"] != declaration.get("file_size_bytes"):
                raise RuntimeError(f"Stem manifest does not match file: {declaration}")
        stems_repeat_dir = base / "stems_repeat"
        stems_repeat, stems_repeat_log = run(binary, ["stems", "render", str(PROJECT), "--request", str(STEM_REQUEST), "--output-dir", str(stems_repeat_dir), "--profile", "large", "--cache-dir", str(cache), "--stats", "--analyze", "--json"])
        repeat_manifest = json.loads((stems_repeat_dir / "manifest.json").read_text())
        repeated_details = [{k: v for k, v in wav_info(path).items() if k != "pcm"} | {"name": path.name} for path in sorted(stems_repeat_dir.glob("*.wav"))]
        if {item["name"]: item["sha256"] for item in file_details} != {item["name"]: item["sha256"] for item in repeated_details}:
            raise RuntimeError("repeated Stem render hash mismatch")
        result["stems"] = {"report": stems, "cache": cache_counts(stem_log), "manifest": manifest, "files": file_details, "repeat_cache": cache_counts(stems_repeat_log), "repeat_manifest_equal": manifest == repeat_manifest, "repeat_files": repeated_details, "repeat_hashes_match": True}

        # Node Output uses the same taps listed in the Stem request. Hash and PCM
        # comparisons make sure these inspection paths observe the same signals.
        node_checks = []
        for stem in json.loads(STEM_REQUEST.read_text())["stems"]:
            node_wav = base / f"node-{stem['id']}.wav"
            node_report, node_log = run(binary, ["project", "render", str(PROJECT), "--graph", "main", "--node", stem["node_id"], "--port", stem["port_id"], "--profile", "large", "--cache-dir", str(cache), "--stats", "--json", "-o", str(node_wav)])
            info = wav_info(node_wav)
            matching = [item for item in result["stems"]["files"] if item["name"] == f"{stem['id']}.wav"]
            node_checks.append({"id": stem["id"], "node_id": stem["node_id"], "sha256": info["sha256"], "channels": info["channels"], "frames": info["frames"], "matches_stem": bool(matching and matching[0]["sha256"] == info["sha256"]), "cache": cache_counts(node_log), "elapsed_ms": node_report.get("timing", {}).get("elapsed_ms")})
        result["node_outputs"] = node_checks

        analyzed, _ = run(binary, ["analyze", str(paths["uncached"]), "--window", "1s", "--json"])
        result["analysis"] = analyzed
        info, _ = run(binary, ["cache", "info", "--cache-dir", str(cache), "--json"])
        result["persistent_cache_info"] = info

    if any(not item["matches_stem"] for item in result["node_outputs"]):
        raise RuntimeError("one or more Node Output WAVs differ from the matching Stem")
    options.output.parent.mkdir(parents=True, exist_ok=True)
    options.output.write_text(json.dumps(result, indent=2, sort_keys=True) + "\n")
    print(json.dumps({"status": "complete", "result": str(options.output), "binary_sha256": result["binary_sha256"], "uncached_wav_sha256": hashes["uncached"], "cold_cache": result["full_render"]["cache_cold"], "warm_cache": result["full_render"]["cache_warm"]}, indent=2))


if __name__ == "__main__":
    main()
