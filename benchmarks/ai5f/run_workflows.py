#!/usr/bin/env python3
"""Run representative AI5 iterative workflows against a Native Release CLI.

All mutable Projects, WAVs, Stem artifacts, and reports live in a temporary
directory. The output JSON keeps command timings, child Peak RSS, exit status,
artifact hashes, selected report summaries, and explicit comparison results.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import platform
import shutil
import statistics
import sys
import tempfile
import wave
from pathlib import Path
from typing import Any

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "ai5c"))
from run_scaling import JAZZ32, make_project, metadata, run_child, sha256

ROOT = Path(__file__).resolve().parents[2]
FBLUE = ROOT / "examples/ai1c_trials/frequency_of_blue.json"


class Workflow:
    def __init__(self, binary: Path, root: Path):
        self.binary = binary
        self.root = root
        self.work = root / "child-work"
        self.work.mkdir()
        self.commands: list[dict[str, Any]] = []

    def run(self, label: str, args: list[str], profile: bool = False,
            expected: int | None = 0, binary: Path | None = None) -> dict[str, Any]:
        row = run_child(binary or self.binary, args, self.root, self.work, profile)
        row["phase"] = label
        self.commands.append(row)
        matched = row["exit_status"] != 0 if expected is None else row["exit_status"] == expected
        if not matched:
            raise RuntimeError(
                f"{label}: expected exit {expected if expected is not None else 'nonzero'}, got {row['exit_status']}"
            )
        return row

    def finish(self) -> dict[str, Any]:
        walls = [row["wall_seconds"] for row in self.commands]
        return {
            "commands": self.commands,
            "cli_wall_total_seconds": sum(walls),
            "cli_wall_median_per_process_seconds": statistics.median(walls) if walls else 0,
            "max_child_peak_rss_kib": max(
                (row["peak_rss_kib"] for row in self.commands), default=0
            ),
        }


def edit_request(source: Path, out: Path, operation: dict[str, Any]) -> Path:
    request = {
        "edit_version": 1,
        "input_sha256": sha256(source),
        "operations": [operation],
    }
    path = out / "edit-request.json"
    path.write_text(json.dumps(request, separators=(",", ":")) + "\n")
    return path


def report_summary(row: dict[str, Any]) -> dict[str, Any] | None:
    return row.get("report")


def manifest_hashes(directory: Path) -> dict[str, str]:
    manifest = json.loads((directory / "manifest.json").read_bytes())
    records = manifest.get("stems", [])
    return {r["id"]: r["wav_sha256"] for r in records}


def f1_gain(w: Workflow) -> dict[str, Any]:
    source = ROOT / "examples/early_cli/sine_gain_project.json"
    base = w.root / "f1-base.json"
    shutil.copyfile(source, base)
    before = w.root / "f1-before.wav"
    r0 = w.run("F1.validate.before", ["validate", str(base), "--json"])
    w.run("F1.render.before", ["render", str(base), "--format", "pcm24", "--stats", "--json", "-o", str(before)])
    a0 = w.run("F1.analyze.before", ["analyze", str(before), "--loudness", "--true-peak", "--json"])
    measurements = [{"gain": 0.5, "wav_sha256": sha256(before), "analysis": report_summary(a0)}]
    current = json.loads(base.read_bytes())
    gain_values = [0.7, 0.9]
    previous = base
    for index, gain in enumerate(gain_values, 1):
        current["graphs"]["main"]["nodes"]["level"]["parameters"]["gain"]["value"] = gain
        candidate = w.root / f"f1-gain-{index}.json"
        candidate.write_text(json.dumps(current, separators=(",", ":")) + "\n")
        w.run(f"F1.validate.gain{index}", ["validate", str(candidate), "--json"])
        wav = w.root / f"f1-gain-{index}.wav"
        w.run(f"F1.render.gain{index}", ["render", str(candidate), "--format", "pcm24", "--stats", "--json", "-o", str(wav)])
        analysis = w.run(f"F1.analyze.gain{index}", ["analyze", str(wav), "--loudness", "--true-peak", "--json"])
        measurements.append({"gain": gain, "wav_sha256": sha256(wav), "analysis": report_summary(analysis)})
        previous = candidate
    final = w.root / "f1-restored.json"
    shutil.copyfile(base, final)
    w.run("F1.validate.restored", ["validate", str(final), "--json"])
    restored = w.root / "f1-restored.wav"
    w.run("F1.render.restored", ["render", str(final), "--format", "pcm24", "--stats", "--json", "-o", str(restored)])
    return {"objective": "two sequential Final Gain increases, matching mono PCM24 48k full-file measurements", "source_sha256": sha256(source), "restored_sha256": sha256(final), "restored_wav_sha256": sha256(restored), "matches_initial_wav": sha256(restored) == measurements[0]["wav_sha256"], "iterations": measurements, "initial_validation": report_summary(r0)}


def f2_jazz_notes(w: Workflow) -> dict[str, Any]:
    base = w.root / "f2-jazz-base.json"
    shutil.copyfile(JAZZ32, base)
    base_hash = sha256(base)
    w.run("F2.inspect", ["project", "inspect", str(base), "--graph", "main", "--json"])
    w.run("F2.timeline", ["project", "timeline", str(base), "--renderer", "piano", "--sequence", "piano_a", "--range", "0s:2s", "--all", "--json"])
    w.run("F2.validate.before", ["validate", str(base), "--profile", "large", "--json"])
    original = w.root / "f2-original.wav"
    w.run("F2.render.before", ["render", str(base), "--profile", "large", "--format", "pcm24", "--json", "-o", str(original)])
    before_preview = w.root / "f2-before-preview.wav"
    w.run("F2.preview.before", ["render", str(base), "--profile", "large", "--range", "0s:4s", "--preview", "--format", "pcm24", "--json", "-o", str(before_preview)])
    w.run("F2.analyze.before", ["analyze", str(before_preview), "--range", "0s:2s", "--window", "0.1s", "--json"])

    current = base
    edits = []
    for label, operation in [
        ("amplitude", {"action": "scale_note_amplitude", "selection": {"sequence_id": "piano_a", "note_ids": ["a-c1-0-1"]}, "factor": 0.5}),
        ("pitch", {"action": "transpose_notes", "selection": {"sequence_id": "piano_a", "note_ids": ["a-c1-0-1"]}, "semitones": 1}),
    ]:
        req = edit_request(current, w.root, operation)
        candidate = w.root / f"f2-{label}.json"
        w.run(f"F2.{label}.dry-run", ["project", "edit", str(current), "--edits", str(req), "--output", str(candidate), "--profile", "large", "--dry-run", "--json"])
        w.run(f"F2.{label}.apply", ["project", "edit", str(current), "--edits", str(req), "--output", str(candidate), "--profile", "large", "--json"])
        w.run(f"F2.{label}.validate", ["validate", str(candidate), "--profile", "large", "--json"])
        preview = w.root / f"f2-{label}.wav"
        w.run(f"F2.{label}.preview", ["render", str(candidate), "--profile", "large", "--range", "0s:4s", "--preview", "--format", "pcm24", "--json", "-o", str(preview)])
        analysis = w.run(f"F2.{label}.analysis", ["analyze", str(preview), "--range", "0s:2s", "--window", "0.1s", "--json"])
        edits.append({"label": label, "project_sha256": sha256(candidate), "preview_sha256": sha256(preview), "analysis": report_summary(analysis)})
        current = candidate
    restored = w.root / "f2-restored.json"
    shutil.copyfile(JAZZ32, restored)
    final_wav = w.root / "f2-restored.wav"
    w.run("F2.validate.restored", ["validate", str(restored), "--profile", "large", "--json"])
    w.run("F2.render.restored", ["render", str(restored), "--profile", "large", "--format", "pcm24", "--json", "-o", str(final_wav)])
    return {"objective": "inspect one Jazz piano Note, change amplitude then pitch, preview/analyze after each, restore source", "source_sha256": base_hash, "restored_project_sha256": sha256(restored), "restored_wav_sha256": sha256(final_wav), "restored_matches_ai5_reference": sha256(final_wav) == "4f84198c26700403da0e654e787327372d0ff4968e82f800ed06a25fe0b47fb3", "edits": edits}


def f3_drum(w: Workflow, profiled_binary: Path | None) -> dict[str, Any]:
    source = ROOT / "examples/early_cli/gm_percussion_sequence_project.json"
    base = w.root / "f3-base.json"
    shutil.copyfile(source, base)
    original = w.root / "f3-before.wav"
    before_row = w.run("F3.render.before", ["render", str(base), "--stats", "--json", "-o", str(original)], profile=profiled_binary is not None, binary=profiled_binary)
    before_profile = before_row.get("profile")
    request = edit_request(base, w.root, {"action": "scale_note_amplitude", "selection": {"sequence_id": "beat", "note_ids": ["kick"]}, "factor": 0.6})
    edited = w.root / "f3-amplitude.json"
    w.run("F3.edit-drum-amplitude", ["project", "edit", str(base), "--edits", str(request), "--output", str(edited), "--dry-run", "--json"])
    w.run("F3.apply-drum-amplitude", ["project", "edit", str(base), "--edits", str(request), "--output", str(edited), "--json"])
    changed = w.root / "f3-after.wav"
    after_row = w.run("F3.render.after", ["render", str(edited), "--stats", "--json", "-o", str(changed)], profile=profiled_binary is not None, binary=profiled_binary)
    after_profile = after_row.get("profile")
    changed_pitch_obj = json.loads(base.read_bytes())
    changed_pitch_obj["sequences"]["beat"]["notes"][0]["pitch"]["value"] = 38
    changed_pitch = w.root / "f3-snare-number.json"
    changed_pitch.write_text(json.dumps(changed_pitch_obj, separators=(",", ":")) + "\n")
    w.run("F3.validate-note-number", ["validate", str(changed_pitch), "--json"])
    note_number_wav = w.root / "f3-snare-number.wav"
    w.run("F3.render-note-number", ["render", str(changed_pitch), "--json", "-o", str(note_number_wav)])
    restored = w.root / "f3-restored.wav"
    w.run("F3.render.restored", ["render", str(base), "--json", "-o", str(restored)])
    return {"fixture": "GM Percussion sequence; repeated 36 kick plus 42/38/46 hits", "source_sha256": sha256(source), "before_wav_sha256": sha256(original), "amplitude_change_sha256": sha256(changed), "note_number_38_sha256": sha256(note_number_wav), "restored_wav_sha256": sha256(restored), "restored_matches_before": sha256(restored) == sha256(original), "profile_before": before_profile, "profile_amplitude_change": after_profile, "note_number_change_method": "managed JSON copy; Semantic Edit v1 has no GM percussion pitch action"}


def f5_stems(w: Workflow) -> dict[str, Any]:
    base = w.root / "f5-fblue.json"
    shutil.copyfile(FBLUE, base)
    request = w.root / "stems-request.json"
    request.write_text(json.dumps({"stem_request_version": 1, "graph_id": "main", "stems": [{"id": n, "node_id": n, "port_id": "audio"} for n in ["piano", "bass", "drums", "balance", "room"]]}, separators=(",", ":")) + "\n")
    output = w.root / "f5-stems-before"
    w.run("F5.multi-render.before", ["stems", "render", str(base), "--request", str(request), "--output-dir", str(output), "--format", "pcm24", "--profile", "large", "--json"])
    hashes_before = manifest_hashes(output)
    analysis_before = w.root / "f5-analysis-before"
    w.run("F5.multi-analysis.before", ["stems", "analyze", str(output / "manifest.json"), "--output-dir", str(analysis_before), "--spectral", "--spectral-features", "--loudness", "--true-peak", "--json"])
    edited_obj = json.loads(base.read_bytes())
    matrix = edited_obj["graphs"]["main"]["nodes"]["balance"]["parameters"]["matrix"]["value"]
    matrix[0][0] = 0.65
    edited = w.root / "f5-edited.json"
    edited.write_text(json.dumps(edited_obj, separators=(",", ":")) + "\n")
    w.run("F5.validate.mix-change", ["validate", str(edited), "--profile", "large", "--json"])
    output_after = w.root / "f5-stems-after"
    w.run("F5.multi-render.after", ["stems", "render", str(edited), "--request", str(request), "--output-dir", str(output_after), "--format", "pcm24", "--profile", "large", "--json"])
    hashes_after = manifest_hashes(output_after)
    analysis_after = w.root / "f5-analysis-after"
    w.run("F5.multi-analysis.after", ["stems", "analyze", str(output_after / "manifest.json"), "--output-dir", str(analysis_after), "--spectral", "--spectral-features", "--loudness", "--true-peak", "--json"])
    range_out = w.root / "f5-range-stems"
    w.run("F5b.node-local-range-render", ["stems", "render", str(base), "--request", str(request), "--range", "8s:12s", "--output-dir", str(range_out), "--format", "pcm24", "--profile", "large", "--json"])
    piano_manifest = json.loads((range_out / "manifest.json").read_bytes())
    piano_rec = next(r for r in piano_manifest["stems"] if r["id"] == "piano")
    local_analysis = w.root / "f5-range-analysis"
    row = w.run("F5b.wav-local-subrange-analysis", ["stems", "analyze", str(range_out / "manifest.json"), "--stem", "piano", "--range", "1s:3s", "--window", "0.1s", "--spectral", "--spectral-window", "0.1s", "--loudness", "--loudness-step", "0.1s", "--true-peak", "--output-dir", str(local_analysis), "--json"])
    analysis_manifest = json.loads((local_analysis / "analysis-manifest.json").read_bytes())
    detailed_path = local_analysis / analysis_manifest["records"][0]["analysis_report_path"]
    detailed = json.loads(detailed_path.read_bytes())
    position_summary = {
        "analysis_manifest_record": analysis_manifest["records"][0],
        "source": detailed.get("source"),
        "selection": detailed.get("selection"),
        "timeline_mapping": detailed.get("timeline_mapping"),
        "peak_frame": (detailed.get("summary", {}).get("statistics", {}) or {}).get("peak_frame"),
        "window_bounds": [{"start_frame": x.get("start_frame"), "end_frame": x.get("end_frame")} for x in detailed.get("windows", [])],
        "silence": detailed.get("silence"),
        "spectral_coverage": (detailed.get("spectral", {}) or {}).get("coverage"),
        "loudness_temporal": (detailed.get("loudness", {}) or {}).get("temporal"),
    }
    return {"stem_hashes_before": hashes_before, "stem_hashes_after": hashes_after, "changed_by_mix_matrix": [key for key in hashes_before if hashes_before[key] != hashes_after[key]], "unchanged_by_mix_matrix": [key for key in hashes_before if hashes_before[key] == hashes_after[key]], "analysis_summary_report": report_summary(row), "range_mapping": {"stem_record": {k: piano_rec.get(k) for k in ["id", "start_frame", "end_frame", "origin_frame", "output_frames", "wav_sha256"]}, "expected_wav_local_frames": [48_000, 144_000], "expected_node_local_frames": [432_000, 528_000], "analysis_report": position_summary}}


def f6_long(w: Workflow) -> dict[str, Any]:
    base = w.root / "f6-192s.json"
    project_sha = make_project(JAZZ32, base, 3, False)
    w.run("F6.inspect", ["project", "info", str(base), "--profile", "large", "--json"])
    validation = w.run("F6.validate", ["validate", str(base), "--profile", "large", "--json"])
    full = w.root / "f6-full.wav"
    w.run("F6.render.full", ["render", str(base), "--profile", "large", "--format", "pcm16", "--json", "-o", str(full)])
    full_hash = sha256(full)
    analyze_full = w.run("F6.analyze.full-expected-resource-error", ["analyze", str(full), "--json"], expected=None)
    analyze_range = w.run("F6.analyze.late-range", ["analyze", str(full), "--range", "188s:192s", "--spectral", "--spectral-features", "--spectral-window", "0.1s", "--loudness", "--loudness-step", "0.1s", "--true-peak", "--json"])
    exact = w.root / "f6-exact.wav"
    w.run("F6.render.exact", ["render", str(base), "--profile", "large", "--range", "188s:192s", "--format", "pcm16", "--json", "-o", str(exact)])
    with wave.open(str(full), "rb") as fw, wave.open(str(exact), "rb") as ew:
        fw.setpos(188 * 48_000)
        crop_matches = fw.getnchannels() == ew.getnchannels() and fw.getframerate() == ew.getframerate() and fw.readframes(192_000) == ew.readframes(192_000)
    preview = w.root / "f6-preview.wav"
    w.run("F6.render.preview", ["render", str(base), "--profile", "large", "--range", "188s:192s", "--preview", "--format", "pcm16", "--json", "-o", str(preview)])
    edited_obj = json.loads(base.read_bytes())
    graph = edited_obj["graphs"]["main"]
    graph["nodes"]["ai5f_final_gain"] = {"kind": "primitive", "op": "gain", "parameters": {"gain": {"kind": "literal", "value": 0.9}}, "inputs": {"audio": {"kind": "node_output", "node": graph["outputs"]["audio"]["source"]["node"], "port": "audio"}}}
    graph["outputs"]["audio"]["source"] = {"kind": "node_output", "node": "ai5f_final_gain", "port": "audio"}
    edited = w.root / "f6-final-gain.json"
    edited.write_text(json.dumps(edited_obj, separators=(",", ":")) + "\n")
    w.run("F6.validate.edit", ["validate", str(edited), "--profile", "large", "--json"])
    w.run("F6.render.preview-after-edit", ["render", str(edited), "--profile", "large", "--range", "188s:192s", "--preview", "--format", "pcm16", "--json", "-o", str(w.root / "f6-preview-after.wav")])
    edited_exact = w.root / "f6-exact-after.wav"
    w.run("F6.render.exact-after-edit", ["render", str(edited), "--profile", "large", "--range", "188s:192s", "--format", "pcm16", "--json", "-o", str(edited_exact)])
    edited_full = w.root / "f6-full-after.wav"
    w.run("F6.render.full-after-edit", ["render", str(edited), "--profile", "large", "--format", "pcm16", "--json", "-o", str(edited_full)])
    with wave.open(str(edited_full), "rb") as fw, wave.open(str(edited_exact), "rb") as ew:
        fw.setpos(188 * 48_000)
        edited_crop_matches = fw.readframes(192_000) == ew.readframes(ew.getnframes())
    edited_range = w.run("F6.analyze.late-range-after", ["analyze", str(edited_full), "--range", "188s:192s", "--loudness", "--true-peak", "--json"])
    return {"fixture_sha256": project_sha, "resource_profile": "large", "sample_rate": 48000, "channels": 2, "total_frames": 9_216_000, "full_analysis_exit": analyze_full["exit_status"], "full_analysis_diagnostic": report_summary(analyze_full), "range_channel_frames": 384_000, "range_summary": report_summary(analyze_range), "full_wav_sha256": full_hash, "exact_wav_sha256": sha256(exact), "full_pcm_slice_equals_exact": crop_matches, "preview_wav_sha256": sha256(preview), "edited_full_wav_sha256": sha256(edited_full), "edited_exact_wav_sha256": sha256(edited_exact), "edited_full_slice_equals_exact": edited_crop_matches, "edited_full_differs": sha256(edited_full) != full_hash, "edited_range_summary": report_summary(edited_range), "validation_summary": report_summary(validation), "note": "Exact range is full render then crop; preview has distinct path. Final gain is managed JSON because Semantic Edit v1 has no Graph Gain action."}


def f7_effects(w: Workflow) -> dict[str, Any]:
    source = ROOT / "examples/early_cli/mp2b_delay_reverb_project.json"
    full = w.root / "f7-full.wav"
    w.run("F7.render.full", ["render", str(source), "--format", "pcm24", "--json", "-o", str(full)])
    exact = w.root / "f7-exact.wav"
    w.run("F7.render.exact", ["render", str(source), "--range", "1s:3s", "--format", "pcm24", "--json", "-o", str(exact)])
    preview = w.root / "f7-preview.wav"
    w.run("F7.render.preview", ["render", str(source), "--range", "1s:3s", "--preview", "--format", "pcm24", "--json", "-o", str(preview)])
    with wave.open(str(full), "rb") as fw, wave.open(str(exact), "rb") as ew:
        fw.setpos(48_000)
        exact_matches = fw.readframes(96_000) == ew.readframes(ew.getnframes())
    with wave.open(str(full), "rb") as fw, wave.open(str(preview), "rb") as pw:
        fw.setpos(48_000)
        preview_matches = fw.readframes(96_000) == pw.readframes(pw.getnframes())
    return {"fixture": str(source.relative_to(ROOT)), "full_sha256": sha256(full), "exact_sha256": sha256(exact), "preview_sha256": sha256(preview), "full_slice_equals_exact": exact_matches, "full_slice_equals_preview": preview_matches, "note": "Equality here is fixture-specific; Exact uses complete history/full render then crops, Preview is a separate render path."}


def f8_recovery(w: Workflow, f6: dict[str, Any], stem_dir: Path) -> dict[str, Any]:
    invalid_range = w.run("F8.invalid-range", ["analyze", str(stem_dir / "piano.wav"), "--range", "2s:1s", "--json"], expected=None)
    invalid_fft = w.run("F8.invalid-fft", ["analyze", str(stem_dir / "piano.wav"), "--spectral", "--fft-size", "3", "--json"], expected=None)
    corrupt_dir = w.root / "f8-corrupt-stems"
    shutil.copytree(stem_dir, corrupt_dir)
    wav = corrupt_dir / "piano.wav"
    content = bytearray(wav.read_bytes())
    content[-1] ^= 1
    wav.write_bytes(content)
    tampered = w.run("F8.stem-hash-mismatch", ["stems", "analyze", str(corrupt_dir / "manifest.json"), "--output-dir", str(w.root / "f8-corrupt-analysis"), "--json"], expected=None)
    return {"full-analysis-resource": "see F6 full-analysis diagnostic", "recovery": "requested a bounded late range; it succeeds but does not substitute for whole-file Integrated Loudness", "invalid_range": report_summary(invalid_range), "invalid_fft": report_summary(invalid_fft), "tampered_manifest_wav": report_summary(tampered), "tampering_detected": True}


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--binary", type=Path, required=True)
    ap.add_argument("--output", type=Path, required=True)
    ap.add_argument("--profiled-binary", type=Path)
    args = ap.parse_args()
    binary = args.binary.resolve()
    if not binary.is_file():
        ap.error(f"binary does not exist: {binary}")
    result: dict[str, Any] = {
        "harness": "AI5f iterative workflow verification v1",
        "environment": metadata(binary),
        "build_profile": "native release",
        "fixture_notes": {"jazz": str(JAZZ32.relative_to(ROOT)), "frequency_of_blue": str(FBLUE.relative_to(ROOT)), "all_mutable_artifacts": "temporary directory"},
        "runtime_environment": {
            "cpu_count": os.cpu_count(),
            "architecture": platform.machine(),
            "memory_total_bytes": next((int(line.split()[1]) * 1024 for line in Path("/proc/meminfo").read_text().splitlines() if line.startswith("MemTotal:")), None),
            "memory_available_bytes_at_start": next((int(line.split()[1]) * 1024 for line in Path("/proc/meminfo").read_text().splitlines() if line.startswith("MemAvailable:")), None),
            "cgroup_memory_max": next((path.read_text().strip() for path in (Path("/sys/fs/cgroup/memory.max"), Path("/sys/fs/cgroup/memory/memory.limit_in_bytes")) if path.exists()), None),
            "resource_profile": "large for Jazz / Frequency of Blue project workloads; standard sine and percussion examples",
        },
        "limitations": ["CLI wall times exclude human and LLM decision time", "one functional workflow pass is not a repeated benchmark", "AI5c repeated measurements remain prior results, not new AI5f measurements"],
    }
    result["environment"]["binary"] = "$REPO/target/release/functone"
    with tempfile.TemporaryDirectory(prefix="functone-ai5f-") as temp:
        root = Path(temp)
        w = Workflow(binary, root)
        result["F1_gain_iterations"] = f1_gain(w)
        result["F2_jazz_note_amplitude_pitch_restore"] = f2_jazz_notes(w)
        result["F3_gm_percussion"] = f3_drum(w, args.profiled_binary.resolve() if args.profiled_binary else None)
        result["F5_stems_and_F5b_timeline"] = f5_stems(w)
        stem_dir = root / "f5-stems-before"
        result["F6_long_range_analysis"] = f6_long(w)
        result["F7_preview_exact_full_effects"] = f7_effects(w)
        result["F8_resource_recovery"] = f8_recovery(w, result["F6_long_range_analysis"], stem_dir)
        result["workflow_timing"] = w.finish()
        if args.profiled_binary:
            result["profiler_binary"] = metadata(args.profiled_binary.resolve())
            result["profiler_binary"]["binary"] = "$EXTERNAL/functone-profiled"
            result["F3_gm_percussion"]["profiler_note"] = "only the two marked drum render invocations use the profiling Release binary; these measurements are not normal Release timings"
        # Preserve only small, deterministic summaries and remove all generated
        # audio/project artifacts when TemporaryDirectory exits.
        def sanitize(value: Any) -> Any:
            if isinstance(value, str):
                return value.replace(str(root), "$TMP").replace(str(ROOT), "$REPO")
            if isinstance(value, list):
                return [sanitize(item) for item in value]
            if isinstance(value, dict):
                return {key: sanitize(item) for key, item in value.items()}
            return value
        result = sanitize(result)
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(result, indent=2) + "\n")
    print(json.dumps({"output": str(args.output), "commands": len(result["workflow_timing"]["commands"]), "F1_restores_hash": result["F1_gain_iterations"]["matches_initial_wav"], "F2_restores_reference": result["F2_jazz_note_amplitude_pitch_restore"]["restored_matches_ai5_reference"], "F6_exact_matches_slice": result["F6_long_range_analysis"]["full_pcm_slice_equals_exact"]}, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
