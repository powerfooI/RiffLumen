#!/usr/bin/env python3
"""Build local DAW bundles. No installation, registration or network signing."""
import json
from pathlib import Path
import platform
import plistlib
import shutil
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
NAME = "RiffLumen"


def cargo(*args, **kwargs):
    return subprocess.run(["cargo", *args], cwd=ROOT, check=True, **kwargs)


def copy_licenses(destination):
    destination.mkdir(parents=True, exist_ok=True)
    for notice in (ROOT / "LICENSE", ROOT / "src/dsp/neural/LICENSE-nam-rs"):
        shutil.copyfile(notice, destination / notice.name)


def apple_bundle(folder, library, ext, version):
    # Cargo includes prerelease and build identifiers. Audio Units pack
    # three numeric components, and the bundle uses the same numeric core.
    version = version.partition("-")[0].partition("+")[0]
    bundle = folder / f"{NAME}.{ext}"
    executable = bundle / "Contents/MacOS" / NAME
    executable.parent.mkdir(parents=True, exist_ok=True)
    plist = {
        "CFBundlePackageType": "BNDL",
        "CFBundleExecutable": NAME,
        "CFBundleIdentifier": f"org.rifflumen.fx.{ext}",
        "CFBundleName": NAME,
        "CFBundleVersion": version,
        "CFBundleShortVersionString": version,
        "CFBundleInfoDictionaryVersion": "6.0",
        "CFBundleDevelopmentRegion": "en",
    }
    if ext == "component":
        major, minor, patch = map(int, version.split("."))
        plist["AudioComponents"] = [{
            "name": f"{NAME}: {NAME}",
            "description": "Guitar and bass multi-effects",
            "factoryFunction": "GetPluginFactoryAUV2",
            "manufacturer": "RfLm",
            "subtype": "RfFx",
            "type": "aufx",
            "version": major << 16 | minor << 8 | patch,
            "sandboxSafe": False,
        }]
    (bundle / "Contents/Info.plist").write_bytes(plistlib.dumps(plist))
    copy_licenses(bundle / "Contents/Resources")
    shutil.copy2(library, executable)
    subprocess.run(["codesign", "--force", "--sign", "-", str(bundle)], check=True)
    subprocess.run(["codesign", "--verify", "--strict", str(bundle)], check=True)


def main():
    metadata = json.loads(cargo("metadata", "--locked", "--no-deps", "--format-version", "1",
                                capture_output=True).stdout)
    version = next(p["version"] for p in metadata["packages"] if p["name"] == "rifflumen-plugin")
    target = Path(metadata["target_directory"])
    release = target / "release"
    folder = target / "bundles"
    folder.mkdir(parents=True, exist_ok=True)
    cargo("build", "--release", "--locked", "-p", "rifflumen-plugin")
    if sys.platform == "darwin":
        for ext in ("clap", "vst3", "component"):
            apple_bundle(folder, release / "librifflumen_plugin.dylib", ext, version)
    else:
        windows = sys.platform == "win32"
        library = release / ("rifflumen_plugin.dll" if windows else "librifflumen_plugin.so")
        arch = platform.machine().lower().replace("amd64", "x86_64")
        cpu = arch + ("-win" if windows else "-linux")
        vst = folder / f"{NAME}.vst3/Contents" / cpu
        vst.mkdir(parents=True, exist_ok=True)
        copy_licenses(folder)  # The CLAP plug-in is a single file on these platforms.
        copy_licenses(vst.parent / "Resources")
        shutil.copy2(library, folder / f"{NAME}.clap")
        shutil.copy2(library, vst / (NAME + (".vst3" if windows else ".so")))
    print(folder)


if __name__ == "__main__":
    main()
