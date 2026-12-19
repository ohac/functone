#!/usr/bin/env python3
"""Smoke-test an extracted release CLI from an empty Song Directory."""

from __future__ import annotations

import argparse
import json
import pathlib
import subprocess
import tempfile


def run(binary: pathlib.Path, cwd: pathlib.Path, *args: str) -> str:
    command = [str(binary), *args]
    completed = subprocess.run(command, cwd=cwd, text=True, capture_output=True)
    if completed.returncode:
        raise RuntimeError(
            f"command failed ({completed.returncode}): {' '.join(command)}\n"
            f"stdout:\n{completed.stdout}\nstderr:\n{completed.stderr}"
        )
    print(f"PASS {' '.join(args)}", flush=True)
    return completed.stdout


def json_command(binary: pathlib.Path, cwd: pathlib.Path, *args: str) -> dict:
    return json.loads(run(binary, cwd, *args))


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", type=pathlib.Path, required=True)
    parser.add_argument("--output", type=pathlib.Path, required=True)
    args = parser.parse_args()
    binary = args.binary.resolve()
    args.output.mkdir(parents=True, exist_ok=True)

    with tempfile.TemporaryDirectory(prefix="functone-release-smoke-") as directory:
        song = pathlib.Path(directory)
        version = run(binary, song, "--version").strip()
        if not version.startswith("functone "):
            raise RuntimeError(f"unexpected version output: {version!r}")
        capabilities = json_command(binary, song, "capabilities", "--json")
        examples = json_command(binary, song, "examples", "list", "--json")
        if not capabilities or not examples:
            raise RuntimeError("Discovery output was empty")

        project = song / "arrangement.json"
        project.write_text(run(binary, song, "examples", "show", "arrangement"))
        for profile in ("standard", "large", "native_authoring"):
            json_command(binary, song, "limits", "--profile", profile, "--json")
        validation = json_command(binary, song, "validate", str(project), "--json")
        if validation.get("valid") is not True:
            raise RuntimeError(f"public Example validation failed: {validation}")
        wav = song / "arrangement.wav"
        render = json_command(
            binary, song, "render", str(project), "--stats", "--json", "-o", str(wav)
        )
        if not wav.is_file() or wav.stat().st_size <= 44:
            raise RuntimeError("render did not create a non-empty WAV")
        info = json_command(binary, song, "info", str(wav), "--stats", "--json")
        analysis = json_command(binary, song, "analyze", str(wav), "--json")
        (args.output / "smoke-summary.json").write_text(
            json.dumps(
                {
                    "version": version,
                    "example": "arrangement",
                    "project_bytes": project.stat().st_size,
                    "wav_bytes": wav.stat().st_size,
                    "render": render,
                    "info": info,
                    "analysis": analysis,
                },
                indent=2,
                sort_keys=True,
            )
            + "\n"
        )
        print(f"PASS empty-song workflow {version}; WAV bytes={wav.stat().st_size}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
