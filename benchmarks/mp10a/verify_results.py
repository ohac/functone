#!/usr/bin/env python3
"""Check MP10a measurement CSV coverage and basic row integrity."""

import csv
import math
import sys
from pathlib import Path


def read(path: Path) -> list[dict[str, str]]:
    with path.open(newline="", encoding="utf-8") as stream:
        return list(csv.DictReader(stream))


def finite(row: dict[str, str], fields: tuple[str, ...], path: Path, line: int) -> None:
    for field in fields:
        if not math.isfinite(float(row[field])):
            raise ValueError(f"{path}:{line}: non-finite {field}")


def main() -> int:
    root = Path(__file__).resolve().parent
    baseline_path = root / "gm_baseline.csv"
    guitar_path = root / "guitar_diagnostics.csv"
    baseline = read(baseline_path)
    guitar = read(guitar_path)
    if len(baseline) != 384:
        raise ValueError(f"baseline: expected 384 rows, got {len(baseline)}")
    expected_notes = {40, 64, 81}
    programs = {int(row["gm_program_1_based"]) for row in baseline}
    if programs != set(range(1, 129)):
        raise ValueError("baseline: Program coverage must be exactly 1–128")
    keys = {(int(row["gm_program_1_based"]), int(row["midi_note"])) for row in baseline}
    if keys != {(program, note) for program in range(1, 129) for note in expected_notes}:
        raise ValueError("baseline: each Program must have notes 40, 64, and 81")
    ids: dict[int, str] = {}
    for line, row in enumerate(baseline, 2):
        program = int(row["gm_program_1_based"])
        if program in ids and ids[program] != row["preset_id"]:
            raise ValueError(f"baseline:{line}: Program {program} has inconsistent IDs")
        ids[program] = row["preset_id"]
        if not row["preset_id"].startswith("gm_") or int(row["frames"]) != 24000:
            raise ValueError(f"baseline:{line}: unexpected ID or frame count")
        finite(row, ("frequency_hz", "velocity", "sample_peak_linear", "rms_linear", "dc_offset_linear", "crest_factor"), baseline_path, line)
        if float(row["frequency_hz"]) <= 0 or not 0 <= float(row["velocity"]) <= 1:
            raise ValueError(f"baseline:{line}: invalid frequency or velocity")

    if len(guitar) != 90 or {int(row["gm_program_1_based"]) for row in guitar} != set(range(25, 30)):
        raise ValueError("guitar sweep: expected 90 rows covering Programs 25–29")
    seen: set[tuple[int, str, int, int, float, int]] = set()
    for line, row in enumerate(guitar, 2):
        program = int(row["gm_program_1_based"])
        if ids.get(program) != row["preset_id"]:
            raise ValueError(f"guitar:{line}: preset ID does not match baseline Program {program}")
        rate = int(row["sample_rate"])
        note = int(row["midi_note"])
        velocity = round(float(row["velocity"]), 2)
        frames = int(row["frames"])
        variation = row["variation"]
        valid = (
            variation == "sample_rate_pitch" and rate in (44100, 48000, 96000)
            and note in (40, 52, 64, 76) and velocity == 0.3 and frames == rate // 2
        ) or (
            variation == "velocity" and rate == 48000 and note == 64
            and velocity in (0.15, 0.3, 0.6) and frames == 24000
        ) or (
            variation == "generated_duration" and rate == 48000 and note == 64
            and velocity == 0.3 and frames in (12000, 24000, 48000)
        )
        if not valid:
            raise ValueError(f"guitar:{line}: unexpected sweep condition")
        key = (program, variation, rate, note, velocity, frames)
        if key in seen:
            raise ValueError(f"guitar:{line}: duplicate sweep condition")
        seen.add(key)
        finite(row, ("frequency_hz", "sample_peak_linear", "rms_linear", "dc_offset_linear", "crest_factor"), guitar_path, line)
    if len(seen) != 90:
        raise ValueError("guitar sweep: missing condition")
    print("MP10a CSV integrity: 128 Programs × 3 baseline notes; 90 guitar rows; finite metrics; IDs and sweep grid consistent")
    return 0


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except (OSError, ValueError, KeyError, csv.Error) as error:
        print(f"MP10a CSV integrity failure: {error}", file=sys.stderr)
        raise SystemExit(1)
