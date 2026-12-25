#!/usr/bin/env python3
"""Validate MP14a result files and compare two deterministic harness runs."""

import csv
import math
import pathlib
import sys


FILES = (
    "measurements.csv",
    "decay_windows.csv",
    "spectral_windows.csv",
    "render_hashes.csv",
)


def rows(path: pathlib.Path, name: str) -> list[dict[str, str]]:
    with (path / name).open(newline="", encoding="utf-8") as source:
        return list(csv.DictReader(source))


def validate(path: pathlib.Path) -> None:
    measurements = rows(path, "measurements.csv")
    hashes = rows(path, "render_hashes.csv")
    spectral = rows(path, "spectral_windows.csv")
    decay = rows(path, "decay_windows.csv")
    assert len(measurements) == 50, (path, "measurement case count", len(measurements))
    assert len(hashes) == 50, (path, "hash case count", len(hashes))
    assert spectral and decay, (path, "missing time/spectral data")
    assert all(row["repeat_match"] == "true" for row in hashes), (path, "non-deterministic render")
    assert len({row["sha256"] for row in hashes}) > 10, (path, "unexpectedly uniform hashes")
    for row in measurements:
        for field in (
            "peak",
            "rms",
            "dc_offset",
            "crest_factor",
            "duration_seconds",
            "attack_peak_ms",
        ):
            assert math.isfinite(float(row[field])), (path, field, row)
        assert 0.0 <= float(row["peak"]) < 8.0
        assert 0.0 <= float(row["rms"]) < 8.0
        assert int(row["frames"]) > 0
    for row in spectral:
        assert math.isfinite(float(row["centroid_hz"]))
        band_sum = sum(
            float(row[field])
            for field in (
                "energy_0_1khz",
                "energy_1_4khz",
                "energy_4_8khz",
                "energy_8khz_nyquist",
            )
        )
        assert band_sum == 0.0 or abs(band_sum - 1.0) < 1e-8, (path, row, band_sum)


def main() -> int:
    if len(sys.argv) not in (2, 3):
        print(f"usage: {sys.argv[0]} RUN_DIR [SECOND_RUN_DIR]", file=sys.stderr)
        return 2
    paths = [pathlib.Path(item) for item in sys.argv[1:]]
    for path in paths:
        validate(path)
    if len(paths) == 2:
        for filename in FILES:
            assert (paths[0] / filename).read_bytes() == (paths[1] / filename).read_bytes(), filename
    print(f"validated {len(paths)} run(s), 50 cases each, repeated PCM hashes stable")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
