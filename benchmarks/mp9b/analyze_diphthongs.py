#!/usr/bin/env python3
"""Summarize before/transition/release windows of the public MP9b example."""

import csv
import json
import subprocess
import sys


CLI, WAV = sys.argv[1:3]
cases = [
    ("a-to-small-i", 0.05, 0.34, 0.44),
    ("a-to-upsilon", 0.55, 0.84, 0.94),
    ("open-o-to-small-i", 1.05, 1.34, 1.44),
    ("e-to-small-i", 1.55, 1.84, 1.94),
    ("o-to-upsilon", 2.05, 2.34, 2.44),
]
rows = []
for name, before_start, middle_start, after_start in cases:
    for stage, start, end in (
        ("before", before_start, before_start + 0.08),
        ("transition", middle_start, middle_start + 0.08),
        ("release-held-final", after_start, after_start + 0.05),
    ):
        result = subprocess.run(
            [
                CLI,
                "analyze",
                WAV,
                "--range",
                f"{start:.2f}s:{end:.2f}s",
                "--window",
                f"{end - start:.2f}s",
                "--spectral",
                "--spectral-features",
                "--fft-size",
                "2048",
                "--fft-hop",
                "1024",
                "--spectral-peaks",
                "4",
                "--json",
            ],
            check=True,
            capture_output=True,
            text=True,
        )
        report = json.loads(result.stdout)
        spectral = report["spectral"]
        peaks = spectral["summary"]["dominant_peaks"]
        rows.append(
            {
                "note": name,
                "stage": stage,
                "start_s": f"{start:.2f}",
                "end_s": f"{end:.2f}",
                "sample_peak_dbfs": report["summary"]["statistics"]["peak_dbfs"],
                "rms_dbfs": report["summary"]["statistics"]["rms_dbfs"],
                "spectral_centroid_hz": spectral["features"]["summary"]["centroid_hz"],
                "top_peak_hz": ";".join(f"{item['frequency_hz']:.2f}" for item in peaks),
                "full_scale_count": report["summary"]["statistics"]["full_scale_count"],
            }
        )

writer = csv.DictWriter(sys.stdout, fieldnames=rows[0].keys())
writer.writeheader()
writer.writerows(rows)
