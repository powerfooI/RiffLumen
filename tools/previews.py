"""Render the site's previews from RiffLumen Lab's factory suite with --audio."""
import array
import json
import math
from pathlib import Path
import re
import subprocess
import sys

NAMES = ("dry", "clean", "crunch", "lead", "space", "strike", "bass-di", "glass", "heavy", "swell", "dual")
PROBES = ("plucks", "palm-mute", "bass", "strum")


def render(source, dest, number, name):
    prefix = f"{number:03d}" if number else "input"
    args = ["ffmpeg", "-hide_banner", "-nostdin", "-y"]
    for probe in PROBES:
        args.extend(["-i", str(source / f"{prefix}-{probe}.wav")])
    mix = "".join(
        f"[{i}:a]afade=t=out:st=3.9:d=0.1,adelay={i * 2000}:all=1[s{i}];"
        for i in range(len(PROBES))
    )
    mix += "[s0][s1][s2][s3]amix=inputs=4:normalize=0,atrim=end=9,afade=t=out:st=8.75:d=0.25"

    # Measure first, then apply a single constant gain to preserve dynamics.
    log = subprocess.check_output(
        args + ["-filter_complex", mix + ",loudnorm=print_format=json", "-f", "null", "-"],
        stderr=subprocess.STDOUT, text=True,
    )
    metrics = json.loads(re.search(r'\{\s*"input_i".*?\}', log, re.S).group())
    gain = min(-21 - float(metrics["input_i"]), -2 - float(metrics["input_tp"]))
    path = dest / f"{name}.mp3"
    subprocess.run(
        args + ["-loglevel", "error", "-filter_complex", mix + f",volume={gain}dB",
                "-c:a", "libmp3lame", "-b:a", "160k", "-map_metadata", "-1", str(path)],
        check=True,
    )
    return path


def waveform(path):
    samples = array.array("f", subprocess.check_output(
        ["ffmpeg", "-loglevel", "error", "-i", str(path), "-f", "f32le", "-"]
    ))
    step = len(samples) // 360
    bars = [
        math.sqrt(sum(s * s for s in samples[i:i + step]) / step)
        for i in range(0, len(samples), step)
    ]
    peak = max(bars)
    return [round((v / peak) ** .64 * 100) for v in bars]


if __name__ == "__main__":
    source, destination = map(Path, sys.argv[1:])
    destination.mkdir(parents=True, exist_ok=True)
    levels = {
        name: waveform(render(source, destination, number, name))
        for number, name in enumerate(NAMES)
    }
    (destination / "peaks.json").write_text(json.dumps(levels, sort_keys=True, separators=(",", ":")) + "\n")
