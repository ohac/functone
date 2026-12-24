#!/usr/bin/env python3
"""Validate and measure MP12d presets and six guitar recipe Projects."""

from __future__ import annotations

import argparse
import hashlib
import json
import subprocess
import tempfile
import wave
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
RECIPE_DIR = ROOT / "examples/authoring/instrument_effect_recipes/guitar"
PRESETS = (
    "auto_wah_funk", "auto_wah_reverse", "lfo_wah_classic",
    "waveshaper_soft_saturation", "guitar_amp_clean", "guitar_amp_crunch",
    "guitar_amp_high_gain", "guitar_cabinet_warm", "guitar_cabinet_bright",
)


def run(binary: Path, *args: str) -> tuple[dict, str]:
    result = subprocess.run([str(binary), *args], check=True, text=True, capture_output=True)
    try:
        payload = json.loads(result.stdout) if result.stdout.strip() else {}
    except json.JSONDecodeError as error:
        raise RuntimeError(f"expected JSON from {args}: {result.stdout[:500]}") from error
    return payload, result.stderr


def sha(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for block in iter(lambda: stream.read(1 << 20), b""):
            digest.update(block)
    return digest.hexdigest()


def wav_metrics(path: Path) -> dict:
    with wave.open(str(path), "rb") as stream:
        channels, frames, width, rate = stream.getnchannels(), stream.getnframes(), stream.getsampwidth(), stream.getframerate()
        raw = stream.readframes(frames)
    if width != 3:
        raise RuntimeError(f"expected PCM24: {path}")
    values = []
    for index in range(0, len(raw), 3):
        value = int.from_bytes(raw[index:index + 3], "little", signed=True)
        values.append(value / 8_388_608.0)
    peak = max((abs(value) for value in values), default=0.0)
    rms = (sum(value * value for value in values) / max(1, len(values))) ** 0.5
    full_scale = sum(1 for value in values if abs(value) >= 1.0)
    return {
        "sample_rate": rate, "channels": channels, "frames": frames,
        "wav_bytes": path.stat().st_size, "sha256": sha(path),
        "sample_peak_dbfs": 20 * __import__("math").log10(max(peak, 1e-15)),
        "rms_dbfs": 20 * __import__("math").log10(max(rms, 1e-15)),
        "pcm_full_scale_samples": full_scale,
    }


def pcm_slice(path: Path, start_frame: int, end_frame: int) -> bytes:
    with wave.open(str(path), "rb") as stream:
        channels, width = stream.getnchannels(), stream.getsampwidth()
        stream.setpos(start_frame)
        return stream.readframes(end_frame - start_frame)


def summary_report(report: dict) -> dict:
    """Keep useful CLI measurements but discard per-run file paths."""
    return {key: value for key, value in report.items() if key not in ("input", "output", "path", "directory")}


def run_recipe(binary: Path, project: Path, temp: Path) -> dict:
    name = project.stem
    base = temp / name
    base.mkdir()
    validations, renders, analyses = {}, {}, {}
    with project.open() as stream:
        data = json.load(stream)
    outputs = list(data["graphs"]["main"]["outputs"])
    output_nodes = {key: value["source"]["node"] for key, value in data["graphs"]["main"]["outputs"].items()}
    for output in outputs:
        validation, _ = run(binary, "project", "validate", str(project), "--profile", "standard", "--output", output, "--json")
        validations[output] = validation
        wav = base / f"{output}.wav"
        render, _ = run(binary, "project", "render", str(project), "--profile", "standard", "--output", output, "--stats", "--json", "-o", str(wav))
        repeat = base / f"{output}-repeat.wav"
        run(binary, "project", "render", str(project), "--profile", "standard", "--output", output, "-o", str(repeat))
        details = wav_metrics(wav)
        if details["sha256"] != sha(repeat):
            raise RuntimeError(f"repeat hash mismatch: {name}/{output}")
        analysis, _ = run(binary, "analyze", str(wav), "--json")
        renders[output] = {"report": render, "wav": details, "repeat_matches": True}
        analyses[output] = analysis

    final = "processed" if "processed" in outputs else "audio"
    full_path = base / f"{final}.wav"
    final_node = output_nodes[final]
    node_path = base / "node-output.wav"
    node_report, _ = run(binary, "project", "render", str(project), "--profile", "standard", "--graph", "main", "--node", final_node, "--port", "audio", "--stats", "--json", "-o", str(node_path))
    if sha(node_path) != renders[final]["wav"]["sha256"]:
        raise RuntimeError(f"Node Output differs from selected output: {name}")

    start, end = 12_000, 48_000
    exact_path = base / "exact-range.wav"
    exact, _ = run(binary, "project", "render", str(project), "--profile", "standard", "--output", final, "--range", "0.25s:1s", "--stats", "--json", "-o", str(exact_path))
    with wave.open(str(exact_path), "rb") as stream:
        exact_pcm = stream.readframes(stream.getnframes())
    if exact_pcm != pcm_slice(full_path, start, end):
        raise RuntimeError(f"Exact Range PCM differs from full render slice: {name}")

    request = base / "stems.json"
    stems = [{"id": key, "node_id": output_nodes[key], "port_id": "audio"} for key in outputs if key in ("dry", final)]
    request.write_text(json.dumps({"stem_request_version": 1, "graph_id": "main", "stems": stems}))
    stem_dir = base / "stems"
    stem_report, _ = run(binary, "stems", "render", str(project), "--request", str(request), "--output-dir", str(stem_dir), "--profile", "standard", "--stats", "--analyze", "--json")
    stem_matches = {item["id"]: sha(stem_dir / f"{item['id']}.wav") == renders[item["id"]]["wav"]["sha256"] for item in stems}
    if not all(stem_matches.values()):
        raise RuntimeError(f"Stem hash differs from corresponding output: {name}: {stem_matches}")

    processing_taps = {}
    for node_id, definition in data["graphs"]["main"]["nodes"].items():
        op = definition.get("op")
        if definition.get("kind") != "primitive" or op not in ("compressor", "guitar_amp", "guitar_cabinet", "auto_wah", "effect_preset"):
            continue
        inputs = definition.get("inputs", {})
        audio_binding = inputs.get("audio")
        if not audio_binding or audio_binding.get("kind") != "node_output":
            continue
        input_node = audio_binding["node"]
        pair = {}
        preset_id = definition.get("parameters", {}).get("preset_id", {}).get("value", "")
        is_cabinet = op == "guitar_cabinet" or str(preset_id).startswith("guitar_cabinet_")
        for label, target in (("input", input_node), ("output", node_id)):
            tap = base / f"tap-{node_id}-{label}.wav"
            tap_report, _ = run(binary, "project", "render", str(project), "--profile", "standard", "--graph", "main", "--node", target, "--port", "audio", "--stats", "--json", "-o", str(tap))
            item = {"wav": wav_metrics(tap), "report": summary_report(tap_report)}
            if is_cabinet:
                spectrum, _ = run(binary, "analyze", str(tap), "--spectral", "--fft-size", "4096", "--json")
                summary = spectrum.get("spectral", {}).get("summary", {})
                item["spectral_bands_dbfs"] = {
                    band["id"]: band["power_dbfs"]
                    for band in summary.get("bands", [])
                    if band["id"] in ("upper_mid", "presence", "brilliance")
                }
            pair[label] = item
        pair["rms_change_db"] = pair["output"]["wav"]["rms_dbfs"] - pair["input"]["wav"]["rms_dbfs"]
        processing_taps[node_id] = pair

    return {"project": str(project.relative_to(ROOT)), "profile": "standard", "outputs": outputs,
            "validation": {key: summary_report(value) for key, value in validations.items()},
            "render": {key: {"report": summary_report(value["report"]), "wav": value["wav"], "repeat_matches": value["repeat_matches"]} for key, value in renders.items()},
            "analysis": {key: {"status": value.get("status"), "summary": value.get("summary"), "channels": value.get("channels")} for key, value in analyses.items()},
            "processing_taps": processing_taps,
            "node_output": {"report": summary_report(node_report), "matches": True},
            "exact_range": {"report": summary_report(exact), "pcm_matches_full_slice": True},
            "stems": {"report": summary_report(stem_report), "hash_matches": stem_matches}}


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=Path("/tmp/mp12d-measurements.json"))
    args = parser.parse_args()
    binary = args.binary.resolve()
    with tempfile.TemporaryDirectory(prefix="functone-mp12d-") as directory:
        temp = Path(directory)
        presets = {}
        for preset in PRESETS:
            wav = temp / f"preset-{preset}.wav"
            report, _ = run(binary, "presets", "preview", f"effect:{preset}", "--profile", "standard", "-o", str(wav))
            analysis, _ = run(binary, "analyze", str(wav), "--json")
            presets[preset] = {"preview": summary_report(report), "wav": wav_metrics(wav),
                               "analysis": {"status": analysis.get("status"), "summary": analysis.get("summary"), "channels": analysis.get("channels")}}
        recipes = [run_recipe(binary, path, temp) for path in sorted(RECIPE_DIR.glob("*.json"))]
        # A downstream-only change must preserve renderer cache reuse and output equivalence.
        source = RECIPE_DIR / "jazz_warm_clean.json"
        edited = json.loads(source.read_text())
        edited["graphs"]["main"]["nodes"]["clean_amp"]["parameters"]["preset_id"]["value"] = "guitar_amp_crunch"
        edited_path = temp / "jazz-downstream-edited.json"
        edited_path.write_text(json.dumps(edited))
        cache = temp / "cache"
        cold_wav, warm_wav, plain_wav = temp / "cold.wav", temp / "warm.wav", temp / "plain.wav"
        _, cold_log = run(binary, "render", str(source), "--profile", "standard", "--cache-dir", str(cache), "--stats", "--json", "-o", str(cold_wav))
        _, warm_log = run(binary, "render", str(source), "--profile", "standard", "--cache-dir", str(cache), "--stats", "--json", "-o", str(warm_wav))
        cold_hash, warm_hash = sha(cold_wav), sha(warm_wav)
        _, edit_log = run(binary, "render", str(edited_path), "--profile", "standard", "--cache-dir", str(cache), "--stats", "--json", "-o", str(warm_wav))
        run(binary, "render", str(edited_path), "--profile", "standard", "--stats", "--json", "-o", str(plain_wav))
        def cache_counts(log: str) -> dict:
            line = next((item for item in log.splitlines() if item.startswith("persistent_sequence_cache ")), "")
            fields = dict(part.split("=", 1) for part in line.split()[1:] if "=" in part)
            return {key: int(fields.get(key, "0")) for key in ("hits", "misses", "skips", "bytes_read", "bytes_written", "evicted_entries")}

        cache_result = {"cold": cache_counts(cold_log), "warm": cache_counts(warm_log), "downstream_edit": cache_counts(edit_log),
                        "cold_hash": cold_hash, "warm_hash": warm_hash,
                        "edited_cache_hash": sha(warm_wav), "edited_uncached_hash": sha(plain_wav),
                        "warm_matches_cold": cold_hash == warm_hash,
                        "edited_cache_matches_uncached": sha(warm_wav) == sha(plain_wav)}
        if not cache_result["warm_matches_cold"] or not cache_result["edited_cache_matches_uncached"]:
            raise RuntimeError("MP12d persistent cache output mismatch")
        all_catalog, _ = run(binary, "presets", "list", "--json")
        effect_catalog, _ = run(binary, "presets", "list", "--kind", "effect", "--json")
        result = {"catalog": {"effect_presets": len(effect_catalog), "all_presets": len(all_catalog)},
                  "presets": presets, "recipes": recipes, "cache": cache_result,
                  "q4_28_internal_endpoint_counts": "not inferred from PCM24 outputs; see MP12c DSP endpoint test"}
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(result, indent=2, sort_keys=True) + "\n")
    print(args.output)


if __name__ == "__main__":
    main()
