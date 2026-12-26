#!/usr/bin/env python3
"""Build a locally signed macOS app without installing it."""
import argparse
import json
from pathlib import Path
import plistlib
import shutil
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parent


def build_icon(destination):
    """Compile the shared GPUI mark into the macOS icon family."""
    mark = (ROOT / "crates/rifflumen-ui/assets/RiffLumen.svg").read_text(encoding="utf-8")
    template = (ROOT / "AppIcon.svg.in").read_text(encoding="utf-8")
    with tempfile.TemporaryDirectory() as directory:
        source = Path(directory) / "AppIcon.svg"
        source.write_text(template.format(mark=mark), encoding="utf-8")
        iconset = Path(directory) / "AppIcon.iconset"
        iconset.mkdir()
        for size in (16, 32, 128, 256, 512):
            for scale in (1, 2):
                suffix = "@2x" if scale == 2 else ""
                png = iconset / f"icon_{size}x{size}{suffix}.png"
                subprocess.run(
                    ["sips", "-s", "format", "png", "-Z", str(size * scale), source, "--out", png],
                    check=True, stdout=subprocess.DEVNULL,
                )
        subprocess.run(["iconutil", "-c", "icns", iconset, "-o", destination], check=True)


def build(gallery=False, destination=None, *, build_env=None):
    if sys.platform != "darwin":
        sys.exit("Build the app on macOS.")
    metadata = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--locked", "--no-deps", "--format-version", "1"], cwd=ROOT
    ))
    name = "RiffLumen UI" if gallery else "RiffLumen"
    package = "rifflumen-ui" if gallery else "rifflumen-desktop"
    version = next(p["version"] for p in metadata["packages"] if p["name"] == package)
    numeric_version = version.partition("-")[0].partition("+")[0]
    target = Path(metadata["target_directory"])
    command = ["cargo", "build", "--locked", "--release", "-p", package]
    if gallery:
        command.extend(["--example", "gallery"])
    subprocess.run(command, cwd=ROOT, env=build_env, check=True)

    bundle = (destination or target / "bundles") / f"{name}.app"
    contents = bundle / "Contents"
    executable = contents / "MacOS" / name
    executable.parent.mkdir(parents=True, exist_ok=True)
    shutil.copy2(target / "release" / ("examples/gallery" if gallery else package), executable)
    plist = {
        "CFBundleName": name,
        "CFBundleIdentifier": "org.rifflumen.gallery" if gallery else "org.rifflumen.desktop",
        "CFBundleExecutable": executable.name,
        "CFBundleVersion": numeric_version,
        "CFBundleShortVersionString": numeric_version,
        "RiffLumenVersion": version,
        "CFBundlePackageType": "APPL",
        "CFBundleDevelopmentRegion": "en",
        "NSHighResolutionCapable": True,
    }
    if not gallery:
        plist["NSMicrophoneUsageDescription"] = (
            "RiffLumen uses the selected audio input for effects and tuning."
        )
        zh = contents / "Resources" / "zh-Hans.lproj"
        zh.mkdir(parents=True, exist_ok=True)
        (zh / "InfoPlist.strings").write_text(
            '"NSMicrophoneUsageDescription" = "RiffLumen 需要使用所选音频输入来处理效果和调音。";\n',
            encoding="utf-8",
        )
    resources = contents / "Resources"
    resources.mkdir(exist_ok=True)
    shutil.copyfile(ROOT.parent / "LICENSE", resources / "LICENSE")
    if not gallery:
        plist["CFBundleIconFile"] = "AppIcon.icns"
        build_icon(resources / plist["CFBundleIconFile"])
        shutil.copyfile(ROOT.parent / "src/dsp/neural/LICENSE-nam-rs", resources / "LICENSE-nam-rs")
    (contents / "Info.plist").write_bytes(plistlib.dumps(plist))
    subprocess.run(["codesign", "--force", "--sign", "-", bundle], check=True)
    subprocess.run(["codesign", "--verify", "--strict", bundle], check=True)
    return bundle


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--gallery", action="store_true", help="Build the standalone UI gallery")
    gallery = parser.parse_args().gallery
    print(build(gallery))


if __name__ == "__main__":
    main()
