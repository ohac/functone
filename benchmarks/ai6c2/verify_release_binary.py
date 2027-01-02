#!/usr/bin/env python3
"""Smoke-test independent utilities and fail-closed Project handling."""
from __future__ import annotations
import argparse, json, pathlib, subprocess, tempfile

def run(binary: pathlib.Path, cwd: pathlib.Path, *args: str, expected: int = 0) -> subprocess.CompletedProcess[str]:
    command=[str(binary), *args]
    result=subprocess.run(command,cwd=cwd,text=True,capture_output=True)
    if result.returncode != expected:
        raise RuntimeError(f"unexpected exit {result.returncode} (wanted {expected}): {' '.join(command)}\n{result.stdout}\n{result.stderr}")
    print(f"PASS {' '.join(args)}")
    return result

def main() -> int:
    parser=argparse.ArgumentParser()
    parser.add_argument("--binary",type=pathlib.Path,required=True)
    parser.add_argument("--output",type=pathlib.Path,required=True)
    args=parser.parse_args(); binary=args.binary.resolve(); args.output.mkdir(parents=True,exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="functone-release-smoke-") as directory:
        work=pathlib.Path(directory)
        version=run(binary,work,"--version").stdout.strip()
        capabilities=json.loads(run(binary,work,"capabilities","--json").stdout)
        assert capabilities["project_format"]["supported_versions"] == [3]
        assert capabilities["plugin_runtime"]["abi_version"] == 2
        limits=json.loads(run(binary,work,"limits","--profile","standard","--json").stdout)
        assert limits
        wav=work/"standalone.wav"
        run(binary,work,"sine","440","0.25","4800","48000",str(wav))
        assert wav.is_file() and wav.stat().st_size > 44
        json.loads(run(binary,work,"info",str(wav),"--stats","--json").stdout)
        json.loads(run(binary,work,"analyze",str(wav),"--json").stdout)
        for version_number in (1,2,4):
            project=work/f"v{version_number}.json"
            project.write_text(json.dumps({"format_version":version_number,"settings":{"sample_rate":48000,"output_frames":64},"nodes":[],"connections":[],"outputs":[],"data_bindings":[]}))
            run(binary,work,"validate",str(project),expected=2)
        plugin_help = run(binary,work,"plugin","--help",expected=0 if capabilities["plugin_runtime"]["native_wasmtime"] else 2)
        if not capabilities["plugin_runtime"]["native_wasmtime"]:
            assert "plugin support is disabled" in plugin_help.stderr
        (args.output/"smoke-summary.json").write_text(json.dumps({"version":version,"project_versions_supported":[3],"plugin_execution":capabilities["plugin_runtime"]},indent=2)+"\n")
    return 0
if __name__ == "__main__": raise SystemExit(main())
