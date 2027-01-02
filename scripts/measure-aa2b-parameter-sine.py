#!/usr/bin/env python3
"""Objective DFT checks for the AA2b synthetic Parameter Instrument."""
import json
import math
import os
import subprocess
import sys
import wave

binary, store, template_path, output_dir = sys.argv[1:]
os.makedirs(output_dir, exist_ok=True)
base = json.load(open(template_path, encoding="utf-8"))
base["settings"]["output_frames"] = 12289
events = next(n for n in base["nodes"] if n["type"] == "event_producer")
events["events"] = [
    {"absolute_frame": 0, "sequence": 0, "event_type": "note_on", "note_id": 601,
     "frequency_hz": 375.0, "velocity": 1.0},
    {"absolute_frame": 12288, "sequence": 0, "event_type": "note_off", "note_id": 601},
]


def render(name, params, freq=375.0, velocity=1.0):
    project = json.loads(json.dumps(base))
    node = next(n for n in project["nodes"] if n["type"] == "event_producer")
    node["events"][0]["frequency_hz"] = freq
    node["events"][0]["velocity"] = velocity
    instrument = next(n for n in project["nodes"] if n["type"] == "plugin_instrument")
    instrument["parameters"] = [{"id": key, "value": value} for key, value in params.items()]
    project_path = os.path.join(output_dir, name + ".json")
    wav_path = os.path.join(output_dir, name + ".wav")
    with open(project_path, "w", encoding="utf-8") as stream:
        json.dump(project, stream, separators=(",", ":"))
    env = dict(os.environ, FUNCTONE_PLUGIN_DIR=store)
    subprocess.run([binary, "project", "render", project_path, "-o", wav_path,
                    "--format", "pcm24"], env=env, check=True, stdout=subprocess.DEVNULL)
    with wave.open(wav_path, "rb") as wav:
        assert wav.getnchannels() == 1 and wav.getsampwidth() == 3
        data = wav.readframes(12288)
    samples = []
    for offset in range(0, len(data), 3):
        value = int.from_bytes(data[offset:offset + 3], "little", signed=False)
        if value & (1 << 23):
            value -= 1 << 24
        samples.append(value / float(1 << 23))

    def amplitude(bin_index):
        real = imag = 0.0
        for index, value in enumerate(samples):
            phase = 2 * math.pi * bin_index * index / len(samples)
            real += value * math.cos(phase)
            imag -= value * math.sin(phase)
        return 2 * math.hypot(real, imag) / len(samples)

    fundamental_bin = round(freq * len(samples) / 48000)
    second_bin = round(2 * freq * len(samples) / 48000)
    return amplitude(fundamental_bin), amplitude(second_bin), max(map(abs, samples)), \
        math.sqrt(sum(value * value for value in samples) / len(samples))


default = render("default", {"partial_count": 2})
partial_one = render("partial-one", {"partial_count": 1})
brightness_zero = render("brightness-zero", {"partial_count": 2, "brightness": 0.0})
brightness_full = render("brightness-full", {"partial_count": 2, "brightness": 1.0})
include_off = render("include-off", {"partial_count": 2, "include_second": False})
warm = render("warm", {"partial_count": 2, "style": "warm"})
nyquist = render("nyquist", {"partial_count": 2}, freq=12000.0)
velocity_zero = render("velocity-zero", {"partial_count": 2}, velocity=0.0)
ratios = {
    "default_bright_half": default[1] / default[0],
    "brightness_zero": brightness_zero[1] / brightness_zero[0],
    "brightness_one": brightness_full[1] / brightness_full[0],
    "style_warm_half": warm[1] / warm[0],
}
assert abs(default[0] - 0.45) < 0.015, default[0]
assert abs(ratios["default_bright_half"] - 0.25) < 0.025, ratios
assert abs(ratios["brightness_zero"]) < 0.005, ratios
assert abs(ratios["brightness_one"] - 0.5) < 0.025, ratios
assert abs(ratios["style_warm_half"] - 0.175) < 0.025, ratios
assert partial_one[1] < 1e-4 and include_off[1] < 1e-4, (partial_one, include_off)
assert nyquist[1] < 1e-4, nyquist
assert velocity_zero[2] == 0.0 and velocity_zero[3] == 0.0
assert default[2] < 0.57
print(json.dumps({
    "window_frames": 12288,
    "sample_rate_hz": 48000,
    "frequency_hz": 375,
    "fundamental_amplitude": default[0],
    "peak": default[2],
    "rms": default[3],
    "second_to_fundamental_ratios": ratios,
    "partial_count_one_second_amplitude": partial_one[1],
    "include_second_false_amplitude": include_off[1],
    "nyquist_boundary_second_amplitude": nyquist[1],
    "velocity_zero_peak_rms": [velocity_zero[2], velocity_zero[3]],
    "saturation": False,
}, sort_keys=True))
