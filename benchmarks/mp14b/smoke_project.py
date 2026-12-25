#!/usr/bin/env python3
"""Exercise a built Ride bundle through project, node, stem, range, and play paths."""
from __future__ import annotations

import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile
import wave

ROOT = Path(__file__).resolve().parents[2]
PROJECT = ROOT / "examples/early_cli/ride_cymbal_plugin_project.json"
BUNDLE_ID = "org.functone.ride-cymbal"
BUNDLE = ROOT / "plugins/ride-cymbal/bundle"


def call(binary: str, args: list[str], *, ok: bool = True, env=None) -> subprocess.CompletedProcess:
    result = subprocess.run([binary, *args], text=True, capture_output=True, env=env)
    if ok and result.returncode:
        raise RuntimeError(f"{binary} {' '.join(args)} failed:\n{result.stderr}")
    if not ok and result.returncode == 0:
        raise RuntimeError(f"expected command failure: {binary} {' '.join(args)}")
    return result


def read_wav(path: Path) -> tuple[int, int, int, bytes]:
    with wave.open(str(path), "rb") as stream:
        channels = stream.getnchannels()
        rate = stream.getframerate()
        frames = stream.getnframes()
        width = stream.getsampwidth()
        payload = stream.readframes(frames)
    if width != 3:
        raise AssertionError(f"expected PCM24 WAV, got {width * 8}-bit")
    return rate, channels, frames, payload


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", default="functone")
    args = parser.parse_args()
    authorization = f"{BUNDLE_ID}={BUNDLE}"
    with tempfile.TemporaryDirectory(prefix="functone-mp14b-") as temp:
        root = Path(temp)
        full = root / "full.wav"
        repeat = root / "repeat.wav"
        call(args.binary, ["plugin", "inspect", str(BUNDLE), "--json"])
        call(args.binary, ["project", "validate", str(PROJECT), "--plugin-bundle", authorization, "--json"])
        call(args.binary, ["project", "render", str(PROJECT), "--plugin-bundle", authorization, "-o", str(full)])
        call(args.binary, ["project", "render", str(PROJECT), "--plugin-bundle", authorization, "-o", str(repeat)])
        full_bytes = full.read_bytes()
        assert full_bytes == repeat.read_bytes(), "repeat Project render differs"
        rate, channels, frames, pcm = read_wav(full)
        assert (rate, channels, frames) == (48_000, 1, 396_001), (rate, channels, frames)

        exact = root / "range.wav"
        call(args.binary, ["project", "render", str(PROJECT), "--plugin-bundle", authorization, "--range", "1s:3s", "-o", str(exact)])
        exact_rate, exact_channels, exact_frames, exact_pcm = read_wav(exact)
        frame_bytes = channels * 3
        expected_pcm = pcm[48_000 * frame_bytes:144_000 * frame_bytes]
        assert (exact_rate, exact_channels, exact_frames) == (rate, channels, 96_000)
        assert exact_pcm == expected_pcm, "Exact Range differs from the corresponding Full Render crop"

        node = root / "node.wav"
        call(args.binary, ["project", "render", str(PROJECT), "--plugin-bundle", authorization, "--node", "ride", "--port", "audio", "-o", str(node)])
        assert node.read_bytes() == full_bytes, "Node Output differs from Graph Output"
        request = root / "stems.json"
        request.write_text(json.dumps({"stem_request_version": 1, "graph_id": "main", "stems": [{"id": "ride", "node_id": "ride", "port_id": "audio"}]}))
        stem_dir = root / "stems"
        call(args.binary, ["stems", "render", str(PROJECT), "--request", str(request), "--output-dir", str(stem_dir), "--plugin-bundle", authorization])
        assert (stem_dir / "ride.wav").read_bytes() == full_bytes, "Stem differs from Graph Output"

        short_project = json.loads(PROJECT.read_text())
        short_project["graphs"]["main"]["nodes"]["ride"]["voice"]["arguments"]["envelope_release_frames"]["value"] = "1"
        short_path = root / "short-release.json"
        short_path.write_text(json.dumps(short_project))
        short_wav = root / "short.wav"
        call(args.binary, ["project", "render", str(short_path), "--plugin-bundle", authorization, "-o", str(short_wav)])
        _, _, short_frames, short_pcm = read_wav(short_wav)
        assert short_frames < frames
        tail_start = 3 * rate + rate // 3
        tail_end = min(short_frames, 4 * rate - 1)
        assert not any(short_pcm[tail_start * frame_bytes:tail_end * frame_bytes]), "zero-release short Gate unexpectedly retained a Plugin tail"
        released_tail = pcm[tail_start * frame_bytes:tail_end * frame_bytes]
        assert any(released_tail), "planned Voice Release did not expose the Plugin's bounded tail"

        invalid = json.loads(PROJECT.read_text())
        invalid["graphs"]["ride_voice"]["nodes"]["ride_plugin"]["parameters"]["brightness"]["value"] = 1.1
        invalid_path = root / "invalid-parameter.json"
        invalid_path.write_text(json.dumps(invalid))
        call(args.binary, ["project", "validate", str(invalid_path), "--plugin-bundle", authorization], ok=False)

        player = root / "mock-player.py"
        sentinel = root / "player-arg.txt"
        player.write_text("#!/usr/bin/env python3\nimport pathlib, sys, wave\np=pathlib.Path(sys.argv[1])\nwith wave.open(str(p), 'rb') as w:\n assert w.getsampwidth()==3\npathlib.Path(__import__('os').environ['FUNCTONE_MP14B_PLAYER_ARG']).write_text(str(p))\n")
        player.chmod(0o755)
        play_cache = root / "play-cache"
        env = dict(os.environ, FUNCTONE_MP14B_PLAYER_ARG=str(sentinel))
        call(args.binary, ["play", str(PROJECT), "--plugin-bundle", authorization, "--player", str(player), "--play-cache-dir", str(play_cache)], env=env)
        retained = Path(sentinel.read_text())
        assert retained.is_file(), "ft play did not retain the rendered playback WAV"
        read_wav(retained)
        digest = hashlib.sha256(full_bytes).hexdigest()
        assert hashlib.sha256(retained.read_bytes()).hexdigest() == digest, "ft play rendered different PCM than project render"
        print(f"validated/rendered; exact range, node, stem, and mock ft play matched; wav_sha256={digest}; frames={frames}; short_release_frames={short_frames}")


if __name__ == "__main__":
    main()
