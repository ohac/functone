#!/usr/bin/env python3
"""Generate and validate isolated A/B/C Voice Envelope cases using stdlib only."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import wave

RESOURCE_IDS = {
    "expanded_notes", "output_frames", "renderer_output_frames_sum",
    "cumulative_voice_graph_node_frames", "intermediate_channel_frames",
    "maximum_gate_polyphony", "expanded_sample_placements",
}

def read_json(path):
    return json.loads(path.read_text())

def write_json(path, value):
    path.write_text(json.dumps(value, indent=2) + "\n")

def make_cases(repo, fixture_dir):
    ep = read_json(repo / "examples/authoring/gm_electric_piano_envelope.json")
    for label, release in (("A1", None), ("A2", 280), ("A3", 4800)):
        p = json.loads(json.dumps(ep))
        args = p["graphs"]["main"]["nodes"]["melody"]["voice"]["arguments"]
        params = p["graphs"]["gm_ep_voice"]["parameters"]
        if release is None:
            args.pop("envelope_attack_frames"); args.pop("envelope_release_frames")
            params.pop("envelope_attack_frames"); params.pop("envelope_release_frames")
        else:
            args["envelope_attack_frames"]["value"] = "12"
            args["envelope_release_frames"]["value"] = str(release)
        write_json(fixture_dir / f"{label}.json", p)

    drum = read_json(repo / "examples/early_cli/gm_percussion_sequence_project.json")
    for label, release in (("B1", None), ("B2", 280), ("B3", 4800)):
        p = json.loads(json.dumps(drum))
        args = p["graphs"]["main"]["nodes"]["drums"]["voice"]["arguments"]
        params = p["graphs"]["gm_drum_voice"]["parameters"]
        if release is not None:
            args["envelope_attack_frames"] = {"kind": "literal", "value": "12"}
            args["envelope_release_frames"] = {"kind": "literal", "value": str(release)}
            params["envelope_attack_frames"] = {"type": {"kind": "frame_count"}}
            params["envelope_release_frames"] = {"type": {"kind": "frame_count"}}
        write_json(fixture_dir / f"{label}.json", p)

    sine = read_json(repo / "examples/early_cli/additive_voice_project.json")
    for label, keep in (("C1", False), ("C2", True)):
        p = json.loads(json.dumps(sine))
        if not keep:
            for node in p["graphs"]["main"]["nodes"].values():
                if node.get("kind") == "sequence_renderer":
                    node["voice"]["arguments"].pop("envelope_attack_frames", None)
                    node["voice"]["arguments"].pop("envelope_release_frames", None)
            p["graphs"]["sine_voice"]["parameters"].pop("envelope_attack_frames", None)
            p["graphs"]["sine_voice"]["parameters"].pop("envelope_release_frames", None)
        write_json(fixture_dir / f"{label}.json", p)

    # Negative contract probes. These are observations, not permanent tests
    # that freeze the current GM Percussion limitation.
    for label, mutation in (
        ("X1_one_sided", "one_sided"),
        ("X2_zero_release", "zero_release"),
        ("X3_attack_exceeds_gate", "attack_exceeds_gate"),
        ("X4_release_overflow", "release_overflow"),
        ("X5_unrelated_frames", "unrelated_frames"),
    ):
        p = json.loads(json.dumps(ep))
        args = p["graphs"]["main"]["nodes"]["melody"]["voice"]["arguments"]
        if mutation == "one_sided":
            args.pop("envelope_release_frames", None)
        elif mutation == "zero_release":
            args["envelope_release_frames"]["value"] = "0"
        elif mutation == "attack_exceeds_gate":
            args["envelope_attack_frames"]["value"] = "1000000"
        elif mutation == "release_overflow":
            args["envelope_release_frames"]["value"] = str(2**64 - 1)
        else:
            p["graphs"]["gm_ep_voice"]["nodes"]["tone"]["parameters"]["frames"] = {
                "kind": "literal", "value": "10000"
            }
        write_json(fixture_dir / f"{label}.json", p)

def run(binary, args):
    p = subprocess.run([binary, *map(str, args)], capture_output=True, text=True)
    try: data = json.loads(p.stdout)
    except json.JSONDecodeError: data = None
    return p, data

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--binary", required=True, help="Existing functone Release binary")
    ap.add_argument("--output-dir", required=True, help="New empty directory for derived JSON/WAV/results")
    ap.add_argument(
        "--expected-mode",
        choices=("observe", "pre-b2b", "post-b2b"),
        default="observe",
        help="Optional contract assertion; historical result files remain untouched.",
    )
    ns = ap.parse_args()
    repo = Path(__file__).resolve().parents[2]
    binary = Path(ns.binary).resolve()
    out = Path(ns.output_dir).resolve()
    if out.exists() and any(out.iterdir()): raise SystemExit("output-dir must be new or empty")
    out.mkdir(parents=True, exist_ok=True)
    fixtures = out / "fixtures"; fixtures.mkdir()
    wavs = out / "wavs"; wavs.mkdir()
    make_cases(repo, fixtures)
    version = subprocess.run([str(binary), "--version"], check=True, capture_output=True, text=True).stdout.strip()
    items = []
    for label in ("A1", "A2", "A3", "B1", "B2", "B3", "C1", "C2",
                  "X1_one_sided", "X2_zero_release", "X3_attack_exceeds_gate",
                  "X4_release_overflow", "X5_unrelated_frames"):
        project = fixtures / f"{label}.json"
        validation, vdata = run(str(binary), ["validate", project, "--profile", "large", "--json"])
        if vdata is None: raise SystemExit(f"{label}: validate did not produce JSON")
        resources = {x["id"]: {k: x.get(k) for k in ("used", "limit", "basis", "availability", "exceeded")}
                     for x in vdata.get("resource_usage", {}).get("resources", []) if x["id"] in RESOURCE_IDS}
        item = {"case": label, "project_sha256": hashlib.sha256(project.read_bytes()).hexdigest(),
                "validate_exit": validation.returncode, "valid": vdata.get("valid"),
                "stage": vdata.get("stage"), "diagnostics": vdata.get("diagnostics", []),
                "resource_usage_status": vdata.get("resource_usage", {}).get("status"),
                "resources": resources}
        if ns.expected_mode == "pre-b2b" and label in ("B2", "B3"):
            item["expected_valid"] = False
            if item["valid"] is not False:
                raise SystemExit(f"{label}: expected pre-AI6b.2b rejection")
        elif ns.expected_mode == "post-b2b" and label in ("B2", "B3"):
            item["expected_valid"] = True
            if item["valid"] is not True:
                raise SystemExit(f"{label}: expected post-AI6b.2b acceptance")
            expected_node_frames = 74_248 if label == "B2" else 110_408
            actual = resources.get("cumulative_voice_graph_node_frames", {}).get("used")
            if actual != expected_node_frames:
                raise SystemExit(f"{label}: expected {expected_node_frames} voice node-frames, got {actual}")
        if vdata.get("valid"):
            wav = wavs / f"{label}.wav"
            rendered, rdata = run(str(binary), ["render", project, "--profile", "large", "--json", "--stats", "-o", wav])
            item["render_exit"] = rendered.returncode
            # Keep machine-readable counters while excluding temporary paths.
            item["render_report"] = rdata
            if isinstance(item["render_report"], dict):
                item["render_report"].pop("output", None)
                if isinstance(item["render_report"].get("input"), dict):
                    item["render_report"]["input"].pop("project", None)
            item["wav_sha256"] = hashlib.sha256(wav.read_bytes()).hexdigest() if wav.exists() else None
            if wav.exists():
                with wave.open(str(wav), "rb") as w:
                    item["wav_header"] = {"sample_rate":w.getframerate(),"channels":w.getnchannels(),
                                          "frames":w.getnframes(),"sample_width_bytes":w.getsampwidth()}
        items.append(item)
    results = {"schema_version":1,"source_commit":subprocess.run(["git","-C",str(repo),"rev-parse","HEAD"],check=True,capture_output=True,text=True).stdout.strip(),
               "binary_version":version,"binary_sha256":hashlib.sha256(binary.read_bytes()).hexdigest(),
               "production_source_patch_sha256":hashlib.sha256(subprocess.run(["git","-C",str(repo),"diff","HEAD","--","crates/functone-cli/src/sequence_render.rs"],check=True,capture_output=True).stdout).hexdigest(),
               "profile":"large","cases":items}
    (out/"results.json").write_text(json.dumps(results,indent=2)+"\n")
    print(out/"results.json")

if __name__ == "__main__": main()
