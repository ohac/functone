"""Build the pedal probe and exercise Project v3 through production Wasmtime."""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile
import wave

ROOT = Path(__file__).resolve().parents[1]
PLUGIN = "org.functone.pedal-probe"
BLOCKS = (256, 512, 1024, 2048, 4096)


def build(work):
    target = "wasm32-unknown-unknown"
    subprocess.run(["cargo", "build", "--locked", "--release", "--manifest-path",
                    "plugins/cy7c1-resonator/Cargo.toml", "--features", "pedal-probe",
                    "--target", target, "--target-dir", work / "guest"], check=True)
    wasm = (work / "guest" / target / "release/functone_cy7c1_resonator.wasm").read_bytes()
    digest = hashlib.sha256(wasm).hexdigest()
    project = (ROOT / "examples/cy7c4a/pedal.json").read_text()
    (work / "project.json").write_text(project.replace("@MODULE_SHA256@", digest))
    for block in BLOCKS:
        manifest = {
            "manifest_version": 3, "abi_version": 2, "kind": "instrument",
            "plugin_id": PLUGIN, "plugin_version": "0.1.0",
            "module": "module.wasm", "sha256": digest,
            "events": ["pedal", "strike", "reset"], "queries": [], "parameters": [],
            "audio": {"inputs": [], "outputs": [
                {"id": "audio", "channel_count": 1, "channel_layout": "mono",
                 "sample_format": "q4_28_planar_i32_le"}]},
            "resources": {"guest_memory_bytes": 16777216, "max_block_frames": block,
                          "max_events_per_block": 1024, "max_assets_bytes": 0},
            "data_assets": [],
        }
        bundle = work / str(block)
        bundle.mkdir()
        (bundle / "module.wasm").write_bytes(wasm)
        (bundle / "plugin.json").write_text(json.dumps(manifest))
    subprocess.run(["cargo", "test", "--locked", "-p", "functone-cli", "--bin", "functone",
                    "--features", "plugin-wasmtime", "pedal_production_q4_28",
                    "--", "--ignored", "--nocapture"], check=True)
    subprocess.run(["cargo", "build", "--locked", "-p", "functone-cli",
                    "--features", "plugin-wasmtime"], check=True)


def check(work):
    binary = Path(os.environ.get("CARGO_TARGET_DIR", "target")) / "debug/functone"
    project = work / "project.json"

    def run(*args, block=4096, request=None, reject=False):
        command = [binary, *args, "--plugin-bundle", f"{PLUGIN}={work / str(block)}"]
        if request is not None:
            command.extend(["--plugin-block-frames", str(request)])
        command.append("--json")
        result = subprocess.run(command, text=True, capture_output=True)
        assert (result.returncode != 0) == reject, (args, result.stdout, result.stderr)
        if not reject:
            return json.loads(result.stdout)

    assert run("project", "validate", project)["guest_dsp_executed"] is False
    render = ("project", "render", project)
    full = work / "full.wav"
    baseline = run(*render, "-o", full)
    print(baseline)
    assert baseline["events_processed"] == 9 and baseline["render_frames"] == 8193
    assert baseline["requested_plugin_block_frames"] is None
    assert baseline["effective_plugin_block_frames"] == 4096
    assert baseline["manifest_limited_plugin_block_frames"] is False
    assert baseline["process_calls"] == 3
    for block in BLOCKS:
        other = work / f"{block}.wav"
        report = run(*render, "-o", other, block=4096, request=block)
        assert other.read_bytes() == full.read_bytes()
        assert report["requested_plugin_block_frames"] == block
        assert report["effective_plugin_block_frames"] == block
        assert report["manifest_limited_plugin_block_frames"] is False
        assert report["process_calls"] == (8193 + block - 1) // block
        print(block, report["process_calls"], report["fuel"]["total_consumed"])
    clamped = run(*render, "-o", work / "clamped.wav", block=512, request=4096)
    assert clamped["effective_plugin_block_frames"] == 512
    assert clamped["manifest_limited_plugin_block_frames"] is True
    assert (work / "clamped.wav").read_bytes() == full.read_bytes()
    node = work / "node.wav"
    run(*render, "--node", "probe", "--port", "audio", "-o", node)
    run("stems", "render", project, "--output-dir", work / "stems", request=1024)
    assert node.read_bytes() == full.read_bytes() == (work / "stems/probe.wav").read_bytes()
    exact = work / "range.wav"
    run(*render, "--range", "777f:7001f", "-o", exact)
    with wave.open(str(full)) as source, wave.open(str(exact)) as cropped:
        source.setpos(777)
        assert cropped.getnframes() == 6224
        assert source.readframes(6224) == cropped.readframes(6224)

    for bad in ("0", "255", "257", "-1", "4096x", "4294967296"):
        result = subprocess.run([binary, *render, "--plugin-block-frames", bad,
                                 "--plugin-bundle", f"{PLUGIN}={work / '4096'}"],
                                text=True, capture_output=True)
        assert result.returncode != 0, bad

    def invalid(data):
        bad = work / "bad.json"
        bad.write_text(json.dumps(data))
        run("project", "validate", bad, reject=True)
        dest = work / "protected.wav"
        run("project", "render", bad, "-o", dest, reject=True)
        assert not dest.exists()
        dest.write_bytes(b"keep")
        run("project", "render", bad, "-o", dest, reject=True)
        assert dest.read_bytes() == b"keep"
        dest.unlink()

    for changes in ({"position": -1}, {"position": 2}, {"position": float("nan")},
                    {"position": float("inf")}, {"ramp_frames": -1}, {"ramp_frames": 1.5},
                    {"ramp_frames": 2**64-1}, {"absolute_frame": 8193}, {"absolute_frame": 0}):
        data = json.loads(project.read_text())
        data["nodes"][0]["events"][1].update(changes)
        invalid(data)
    path = work / "4096/plugin.json"
    manifest = json.loads(path.read_text())
    manifest["resources"]["max_events_per_block"] = 2
    path.write_text(json.dumps(manifest))
    invalid(json.loads(project.read_text()))
    manifest["resources"]["max_events_per_block"] = 1024
    manifest["events"].remove("pedal")
    path.write_text(json.dumps(manifest))
    invalid(json.loads(project.read_text()))


if __name__ == "__main__":
    os.chdir(ROOT)
    with tempfile.TemporaryDirectory() as directory:
        folder = Path(directory)
        os.environ.update(PEDAL_FIXTURE=directory, FUNCTONE_PLUGIN_DIR=str(folder / "store"))
        build(folder)
        check(folder)
    print("CY7c.4a passed")
