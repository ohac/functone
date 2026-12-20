#!/usr/bin/env python3
"""Measure the static IPA presets using only Functone's Native CLI and stdlib."""

from __future__ import annotations

import argparse
import csv
import hashlib
import json
import math
import pathlib
import subprocess
import tempfile

VOWELS = [
    ("i", "ipa_vowel_i"),
    ("ɪ", "ipa_vowel_small_i"),
    ("e", "ipa_vowel_e"),
    ("ɛ", "ipa_vowel_epsilon"),
    ("æ", "ipa_vowel_ash"),
    ("ɑ", "ipa_vowel_script_a"),
    ("ɔ", "ipa_vowel_open_o"),
    ("o", "ipa_vowel_o"),
    ("ʊ", "ipa_vowel_upsilon"),
    ("u", "ipa_vowel_u"),
    ("ʌ", "ipa_vowel_wedge"),
    ("ə", "ipa_vowel_schwa"),
    ("ɝ", "ipa_vowel_rhotic_schwa"),
]


def run_json(cli: pathlib.Path, *args: str) -> dict:
    result = subprocess.run([str(cli), *args], check=True, capture_output=True, text=True)
    return json.loads(result.stdout)


def project(preset: str, rate: int, frequency: float, frames: int) -> dict:
    return {
        "format_version": 1,
        "settings": {"sample_rate": rate},
        "graphs": {
            "main": {
                "parameters": {},
                "inputs": {},
                "nodes": {
                    "vowel": {
                        "kind": "primitive",
                        "op": "source_preset",
                        "parameters": {
                            "preset_id": {"kind": "literal", "value": preset},
                            "frequency_hz": {"kind": "literal", "value": frequency},
                            "frames": {"kind": "literal", "value": str(frames)},
                        },
                        "inputs": {},
                    }
                },
                "outputs": {
                    "audio": {
                        "type": {"kind": "audio"},
                        "source": {"kind": "node_output", "node": "vowel", "port": "audio"},
                    }
                },
            }
        },
    }


def write_csv(path: pathlib.Path, rows: list[dict]) -> None:
    fields = list(dict.fromkeys(key for row in rows for key in row))
    with path.open("w", newline="", encoding="utf-8") as handle:
        writer = csv.DictWriter(handle, fieldnames=fields, lineterminator="\n")
        writer.writeheader()
        writer.writerows(rows)


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", type=pathlib.Path, required=True, help="Native Release functone binary")
    parser.add_argument("--output", type=pathlib.Path, default=pathlib.Path("measurements.csv"))
    parser.add_argument("--spectral-output", type=pathlib.Path, default=pathlib.Path("spectral.csv"))
    args = parser.parse_args()
    cli = args.cli.resolve()
    rows: list[dict] = []
    spectral_rows: list[dict] = []

    with tempfile.TemporaryDirectory(prefix="functone-mp9a-") as temporary:
        directory = pathlib.Path(temporary)
        for rate in (44_100, 48_000, 96_000):
            for frequency in (80.0, 220.0, 880.0):
                frames = rate // 2
                for symbol, preset in VOWELS:
                    project_path = directory / "input.json"
                    output_path = directory / "output.wav"
                    project_path.write_text(
                        json.dumps(project(preset, rate, frequency, frames), separators=(",", ":")),
                        encoding="utf-8",
                    )
                    report = run_json(cli, "render", str(project_path), "--json", "--stats", "-o", str(output_path))
                    stats = report["statistics"]
                    digest = report["output"]["sha256"]
                    repeat_match = "not_applicable"
                    if rate == 48_000 and frequency == 220.0:
                        repeat_path = directory / "repeat.wav"
                        run_json(cli, "render", str(project_path), "--json", "-o", str(repeat_path))
                        repeat_match = hashlib.sha256(repeat_path.read_bytes()).hexdigest() == digest
                        if not repeat_match:
                            raise SystemExit(f"repeat WAV mismatch: {preset}")
                    rows.append(
                        {
                            "ipa": symbol,
                            "preset_id": preset,
                            "sample_rate_hz": rate,
                            "f0_hz": frequency,
                            "frames": frames,
                            "peak_dbfs": stats["sample_peak_dbfs"],
                            "rms_dbfs": stats["rms_dbfs"],
                            "full_scale_sample_count": stats["full_scale_sample_count"],
                            "wav_sha256": digest,
                            "repeat_match_48k_220hz": repeat_match,
                        }
                    )

        for symbol, preset in VOWELS:
            detail = run_json(cli, "presets", "info", f"source:{preset}", "--json")
            project_path = directory / "spectrum.json"
            output_path = directory / "spectrum.wav"
            project_path.write_text(
                json.dumps(project(preset, 48_000, 80.0, 48_000), separators=(",", ":")),
                encoding="utf-8",
            )
            run_json(cli, "render", str(project_path), "--json", "-o", str(output_path))
            analysis = run_json(
                cli,
                "analyze",
                str(output_path),
                "--spectral",
                "--fft-size",
                "16384",
                "--fft-hop",
                "8192",
                "--spectrum-bins",
                "--json",
            )["spectral"]["summary"]
            bins = analysis["bin_power"]
            bin_spacing = 48_000 / 16_384
            observed = []
            for center in detail["formant_hz"]:
                lower = max(1, int((center - 100) / bin_spacing))
                upper = min(len(bins), int((center + 100) / bin_spacing) + 1)
                peak_bin = max(range(lower, upper), key=lambda index: bins[index])
                power = max(bins[peak_bin], 1e-30)
                observed.append((center, peak_bin * bin_spacing, 10 * math.log10(power)))
            for order, (center, peak_hz, power_db) in enumerate(observed, start=1):
                spectral_rows.append(
                    {
                        "ipa": symbol,
                        "preset_id": preset,
                        "formant_order": order,
                        "configured_center_hz": center,
                        "strongest_bin_within_100hz_hz": round(peak_hz, 2),
                        "bin_power_db": round(power_db, 4),
                        "sample_rate_hz": 48_000,
                        "f0_hz": 80,
                        "fft_size": 16_384,
                        "fft_hop": 8_192,
                    }
                )

    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.spectral_output.parent.mkdir(parents=True, exist_ok=True)
    write_csv(args.output, rows)
    write_csv(args.spectral_output, spectral_rows)
    print(f"wrote {len(rows)} time-domain cases to {args.output}")
    print(f"wrote {len(spectral_rows)} local spectral-bin measurements to {args.spectral_output}")


if __name__ == "__main__":
    main()
