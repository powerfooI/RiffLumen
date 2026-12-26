#!/usr/bin/env python3
"""Create and smoke-test a local macOS archive, without installing or publishing it."""
import argparse
import hashlib
import json
from pathlib import Path
import plistlib
import shutil
import subprocess
import tempfile
import time

import bundle
import library_backup


def smoke(executable, home, *options):
    """Quit only this instance through AppKit so its session is saved normally."""
    with subprocess.Popen([executable, "--home", home, *options], cwd=home) as app:
        try:
            deadline = time.monotonic() + 20
            while True:
                if app.poll() is not None:
                    raise RuntimeError(f"App exited during startup ({app.returncode})")
                script = (
                    'ObjC.import("AppKit"); '
                    f'const app = $.NSRunningApplication.runningApplicationWithProcessIdentifier({app.pid}); '
                    'Boolean(app && app.finishedLaunching && app.terminate)'
                )
                result = subprocess.check_output(
                    ["osascript", "-l", "JavaScript", "-e", script], text=True, timeout=5
                )
                if result.strip() == "true":
                    break
                if time.monotonic() >= deadline:
                    raise RuntimeError("Timed out waiting for the desktop app to launch")
                time.sleep(0.25)
            if app.wait(timeout=10) != 0:
                raise RuntimeError(f"App failed to shut down ({app.returncode})")
        finally:
            if app.poll() is None:
                app.kill()
    state = json.loads((home / "session.json").read_bytes())
    if state["language"] != "zh" or state["board"]["name"] != "CLEAN":
        raise RuntimeError("The test session did not preserve its language and preset")


def verify(app, work, *, launch=True):
    subprocess.run(["codesign", "--verify", "--strict", app], check=True)
    contents = app / "Contents"
    info = plistlib.loads((contents / "Info.plist").read_bytes())
    icon = contents / "Resources" / "AppIcon.icns"
    if info.get("CFBundleIconFile") != icon.name or not icon.is_file():
        raise RuntimeError("Missing application icon")
    strings = contents / "Resources" / "zh-Hans.lproj" / "InfoPlist.strings"
    key = "NSMicrophoneUsageDescription"
    if not info.get(key) or key not in strings.read_text(encoding="utf-8"):
        raise RuntimeError("Missing microphone permission text")
    subprocess.run(["plutil", "-lint", strings], check=True)
    exe = contents / "MacOS" / info["CFBundleExecutable"]
    if not exe.is_file():
        raise RuntimeError("Missing application executable")
    if not launch:
        return
    home = work / "library"
    home.mkdir()
    smoke(exe, home, "--lang", "zh", "--factory", "1")
    smoke(exe, home)


def verify_upgrade(previous, current, work):
    """Simulate replacing the bundle without touching /Applications or a user library."""
    staging = work / "upgrade"
    home = staging / "library"
    home.mkdir(parents=True)
    apps = staging / "Applications"
    apps.mkdir()
    installed = apps / "RiffLumen.app"

    def install(source):
        subprocess.run(["ditto", source, installed], check=True)
        verify(installed, staging, launch=False)
        contents = installed / "Contents"
        info = plistlib.loads((contents / "Info.plist").read_bytes())
        if info["CFBundleIdentifier"] != "org.rifflumen.desktop":
            raise RuntimeError("Expected a RiffLumen desktop bundle")
        return contents / "MacOS" / info["CFBundleExecutable"]

    smoke(install(previous), home, "--lang", "zh", "--factory", "1")
    saved = json.loads((home / "session.json").read_bytes())
    backup = staging / "backup"
    library_backup.transfer(home, backup)
    installed.rename(staging / "previous.app")
    smoke(install(current), home)
    restored = json.loads((home / "session.json").read_bytes())
    if restored["board"] != saved["board"]:
        raise RuntimeError("Upgrade changed the test board")
    home.rename(staging / "upgraded-library")
    library_backup.transfer(backup, home, restore=True)
    if json.loads((home / "session.json").read_bytes()) != saved:
        raise RuntimeError("Library rollback changed the original session")
    print("Verified upgrade and library rollback in an isolated directory", flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path, help="New directory for the verified local build")
    output = parser.parse_args().output.resolve()
    if output.exists():
        parser.error("Choose a new directory for this build")
    output.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=output.parent) as tmp:
        work = Path(tmp)
        app = bundle.build(destination=work / "stage")
        info = plistlib.loads((app / "Contents" / "Info.plist").read_bytes())
        version = info.get("RiffLumenVersion", info["CFBundleShortVersionString"])
        exe = app / "Contents" / "MacOS" / info["CFBundleExecutable"]
        arch = subprocess.check_output(["lipo", "-archs", exe], text=True).strip().replace(" ", "-")
        result = work / "verified"
        result.mkdir()
        archive = result / f"RiffLumen-{version}-macOS-{arch}-local.zip"
        subprocess.run(["ditto", "-c", "-k", "--keepParent", app, archive], check=True)
        subprocess.run(["ditto", "-x", "-k", archive, result], check=True)
        verify(result / app.name, work)
        digest = hashlib.sha256(archive.read_bytes()).hexdigest()
        archive.with_suffix(".zip.sha256").write_text(f"{digest}  {archive.name}\n", encoding="utf-8")
        output.mkdir()
        for artifact in result.iterdir():
            shutil.move(artifact, output)
        print(output / archive.name)


if __name__ == "__main__":
    main()
