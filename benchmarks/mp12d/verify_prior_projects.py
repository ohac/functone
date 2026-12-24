#!/usr/bin/env python3
"""Re-render the fixed-hash MP8, MP9, and MP10b/c public projects."""

from __future__ import annotations

import argparse
import hashlib
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
PROJECTS = {
    "MP8b": ("examples/early_cli/stereo_fdn_reverb_project.json", "ad1989f4414922837751c6a287069570fe8f27aad3350d4ff36b5f63c8349667"),
    "MP8c": ("examples/early_cli/stereo_fdn_reverb_early_reflections_project.json", "7d0809761cc0cf4bcee68ebc6b685ea2a9395c897a7cd8d86769679671ff8f9c"),
    "MP9a": ("examples/authoring/ipa_vowel_catalog_comparison.json", "35204537ee9e43609a59f4775689eda4976f8cded6285e27c58aca196fd88efd"),
    "MP9b": ("examples/authoring/ipa_diphthong_formant_curves.json", "247cb5fe1507362786c90cdf749535e920eb0fd1fa53384f1bbd244f386821f1"),
    "MP9c": ("examples/authoring/ipa_vocalise_formant_arrangement.json", "5776766cc6e9054b918b48fc71c127eeb4eea3b25aa47f4bde59b917cc47d72a"),
    "MP10b": ("examples/authoring/gm_guitar_model_versions.json", "026a46750ad88fcee53dae8eb6c98d99558dd0dd8521932b75792343b4ee3ffc"),
    "MP10c": ("examples/authoring/gm_selected_instrument_models.json", "f9e4347589308357444a48262be220018cf2a0aa36c006dd794575bee6a2c884"),
}


def digest(path: Path) -> str:
    value = hashlib.sha256()
    with path.open("rb") as source:
        for block in iter(lambda: source.read(1 << 20), b""):
            value.update(block)
    return value.hexdigest()


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", type=Path, required=True)
    args = parser.parse_args()
    binary = args.binary.resolve()
    passed = True
    with tempfile.TemporaryDirectory(prefix="functone-mp12d-prior-") as directory:
        temp = Path(directory)
        for name, (relative, expected) in PROJECTS.items():
            output = temp / f"{name}.wav"
            subprocess.run(
                [str(binary), "project", "render", str(ROOT / relative), "--profile", "standard", "--stats", "--json", "-o", str(output)],
                check=True,
                capture_output=True,
            )
            actual = digest(output)
            status = "PASS" if actual == expected else "FAIL"
            print(f"{status} {name} {relative} {actual}")
            passed &= actual == expected
    if not passed:
        raise SystemExit(1)


if __name__ == "__main__":
    main()
