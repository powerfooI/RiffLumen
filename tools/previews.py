"""Build four matched sets of previews from CC0 direct recordings."""
import array
from concurrent.futures import ThreadPoolExecutor
import json
import math
from pathlib import Path
import re
import subprocess
import sys
from tempfile import TemporaryDirectory

# Order matches the one-based --factory indices in RiffLumen 0.3.1.
PRESETS = ("clean", "crunch", "lead", "space", "strike", "bass-di", "glass", "heavy", "swell", "dual")
# Source file, fixed trim before the effects chain (dB), playback length with tail (s).
TAKES = {
    "rhythm": ("rhythm.mp3", -9, 11),
    "lead": ("101.wav", 4, 13),
    "riff": ("415.wav", 7, 14),
    "bass": ("bass.mp3", -10, 18),
}
FFMPEG = ["ffmpeg", "-hide_banner", "-nostdin", "-y"]


def encode(source, path, seconds, dry):
    # Duplicate the mono input for the same channel layout as the stereo renders.
    filters = "pan=stereo|c0=c0|c1=c0," if dry else ""
    filters += f"apad,atrim=end={seconds},afade=t=out:st={seconds - .4}:d=0.4"
    args = FFMPEG + ["-i", str(source), "-af"]
    # Measure first, then apply one constant gain. Leave room for codec peaks.
    log = subprocess.check_output(
        args + [filters + ",loudnorm=print_format=json", "-f", "null", "-"],
        stderr=subprocess.STDOUT, text=True,
    )
    metrics = json.loads(re.search(r'\{\s*"input_i".*?\}', log, re.S).group())
    gain = min(-21 - float(metrics["input_i"]), -2 - float(metrics["input_tp"]))
    subprocess.run(
        args + [filters + f",volume={gain}dB", "-loglevel", "error",
                "-c:a", "libmp3lame", "-b:a", "192k", "-map_metadata", "-1", str(path)],
        check=True,
    )


def waveform(path, seconds):
    samples = array.array("f", subprocess.check_output(
        ["ffmpeg", "-loglevel", "error", "-i", str(path), "-f", "f32le", "-"]
    ))
    step = 48000 * 2 // 40  # 25 ms of interleaved stereo
    if len(samples) != seconds * 40 * step:
        raise ValueError(f"Unexpected decoded length for {path}")
    bars = [
        math.sqrt(sum(s * s for s in samples[i:i + step]) / step)
        for i in range(0, len(samples), step)
    ]
    peak = max(bars)
    return [round((v / peak) ** .64 * 100) for v in bars]


def render(cli, source, dest, take):
    filename, trim, seconds = TAKES[take]
    directory = dest / take
    directory.mkdir(parents=True, exist_ok=True)
    levels = {}
    with TemporaryDirectory() as temp:
        work = Path(temp)
        raw = work / "input.wav"
        # Short fades at the cut points avoid clicks, including at the end of the bass loop.
        filters = f"volume={trim}dB,afade=t=in:d=0.002,areverse,afade=t=in:d=0.025,areverse"
        subprocess.run(FFMPEG + [
            "-loglevel", "error", "-i", str(source / filename), "-af", filters,
            "-ar", "48000", "-ac", "1", "-c:a", "pcm_f32le", str(raw),
        ], check=True)
        for number, name in enumerate(("dry", *PRESETS)):
            audio = raw
            if number:
                audio = work / f"{name}.wav"
                subprocess.run([
                    str(cli), "--lang", "en", "--home", str(work / "library"),
                    "--factory", str(number), "--gain", "-6", "--stereo",
                    "--render", str(raw), str(audio),
                ], check=True)
            path = directory / f"{name}.mp3"
            encode(audio, path, seconds, not number)
            levels[name] = waveform(path, seconds)
    return levels


if __name__ == "__main__":
    binary, sources, destination = (Path(p).resolve() for p in sys.argv[1:])
    with ThreadPoolExecutor(max_workers=3) as pool:
        jobs = {key: pool.submit(render, binary, sources, destination, key) for key in TAKES}
        data = {key: job.result() for key, job in jobs.items()}
    (destination / "waveforms.json").write_text(json.dumps(data, separators=(",", ":")) + "\n")
