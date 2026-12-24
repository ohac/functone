#!/usr/bin/env python3
"""Re-run deterministic amp/cabinet frequency-response spot measurements.

Usage: python3 benchmarks/mp12c/measure_response.py target/release/functone

The script builds short sine Projects in a temporary directory, renders them
through the public CLI, then estimates the steady-state fundamental by direct
sin/cos projection of the final 0.5 seconds of PCM24. No audio is retained.
"""

import csv
import hashlib
import json
import math
import struct
import subprocess
import sys
import tempfile
from pathlib import Path


RATES = (44_100, 48_000, 96_000)
FREQUENCIES = (100.0, 750.0, 3_000.0, 6_000.0)
MODES = {
    "clean_amp": {
        "op": "guitar_amp",
        "parameters": {
            "kind": "clean", "drive": 1.0, "bass_db": 0.0,
            "mid_db": 0.0, "treble_db": 0.0, "master_db": 0.0,
            "oversample_factor": 1,
        },
    },
    "crunch_amp": {
        "op": "guitar_amp",
        "parameters": {
            "kind": "tanh", "drive": 3.0, "bass_db": 0.0,
            "mid_db": 0.0, "treble_db": 0.0, "master_db": -6.0,
            "oversample_factor": 4,
        },
    },
    "cabinet": {
        "op": "guitar_cabinet",
        "parameters": {
            "low_cut_hz": 80.0, "resonance_hz": 120.0,
            "resonance_gain_db": 2.0, "mid_hz": 2_000.0,
            "mid_gain_db": 2.0, "high_cut_hz": 5_000.0,
        },
    },
}


def literal(value):
    return {"kind": "literal", "value": value}


def decode_pcm24(path):
    raw = path.read_bytes()
    pos = 12
    data = None
    while pos + 8 <= len(raw):
        chunk_id = raw[pos:pos + 4]
        size = struct.unpack_from("<I", raw, pos + 4)[0]
        body = pos + 8
        if chunk_id == b"data":
            data = raw[body:body + size]
            break
        pos = body + size + (size & 1)
    if data is None or len(data) % 3:
        raise RuntimeError(f"invalid PCM24 WAV: {path}")
    values = []
    for i in range(0, len(data), 3):
        value = data[i] | data[i + 1] << 8 | data[i + 2] << 16
        if value & 0x800000:
            value -= 1 << 24
        values.append(value / 8_388_608.0)
    return values


def projected_amplitude(samples, rate, frequency):
    window = samples[max(0, len(samples) - rate // 2):]
    n = len(window)
    real = imag = 0.0
    for index, sample in enumerate(window):
        phase = 2.0 * math.pi * frequency * (len(samples) - n + index) / rate
        real += sample * math.cos(phase)
        imag -= sample * math.sin(phase)
    return 2.0 * math.hypot(real, imag) / n


def render(binary, project, wav):
    path = wav.with_suffix(".json")
    path.write_text(json.dumps(project, separators=(",", ":")))
    result = subprocess.run(
        [binary, "project", "render", str(path), "--output", "audio", "--format", "pcm24", "--stats", "--json", "-o", str(wav)],
        check=True, capture_output=True, text=True,
    )
    report = json.loads(result.stdout)
    return report


def main():
    if len(sys.argv) != 2:
        raise SystemExit(__doc__)
    binary = str(Path(sys.argv[1]).resolve())
    rows = []
    with tempfile.TemporaryDirectory(prefix="functone-mp12c-") as directory:
        root = Path(directory)
        for rate in RATES:
            for frequency in FREQUENCIES:
                for mode, definition in MODES.items():
                    source = {
                        "kind": "primitive", "op": "sine",
                        "parameters": {
                            "frequency_hz": literal(frequency),
                            "amplitude": literal(0.25),
                            "frames": literal(str(rate)),
                            "phase_cycles": literal(0.0),
                        }, "inputs": {},
                    }
                    params = {name: literal(value) for name, value in definition["parameters"].items()}
                    node = {
                        "kind": "primitive", "op": definition["op"],
                        "parameters": params,
                        "inputs": {"audio": {"kind": "node_output", "node": "source", "port": "audio"}},
                    }
                    project = {
                        "format_version": 1,
                        "settings": {"sample_rate": rate},
                        "graphs": {"main": {
                            "nodes": {"source": source, mode: node},
                            "outputs": {"audio": {"type": {"kind": "audio"}, "source": {"kind": "node_output", "node": mode, "port": "audio"}}},
                        }},
                    }
                    wav = root / f"{rate}-{int(frequency)}-{mode}.wav"
                    report = render(binary, project, wav)
                    output_amplitude = projected_amplitude(decode_pcm24(wav), rate, frequency)
                    rows.append({
                        "sample_rate": rate,
                        "frequency_hz": int(frequency),
                        "mode": mode,
                        "fundamental_gain_db": f"{20 * math.log10(max(output_amplitude / 0.25, 1e-12)):.4f}",
                        "peak_dbfs": report["statistics"]["sample_peak_dbfs"],
                        "rms_dbfs": report["statistics"]["rms_dbfs"],
                        "q4_28_endpoint_count": "not_reported_by_public_wav_stats",
                        "sha256": hashlib.sha256(wav.read_bytes()).hexdigest(),
                    })
    writer = csv.DictWriter(sys.stdout, fieldnames=list(rows[0]))
    writer.writeheader()
    writer.writerows(rows)


if __name__ == "__main__":
    main()
