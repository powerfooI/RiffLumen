"""Build and verify the Apple Silicon desktop release. Publishing is always manual."""
import argparse
from contextlib import contextmanager, nullcontext
import hashlib
import json
import os
from pathlib import Path
import platform
import plistlib
import re
import shutil
import subprocess
import tempfile

import bundle
import notices
import release
import signing


ROOT = Path(__file__).resolve().parent
FINDER_LAYOUT = ROOT / "dmg/FinderLayout"


def run(*args):
    subprocess.run(args, check=True)


def read(*args):
    return subprocess.check_output(args, text=True).strip()


def version_tag(version, ref):
    tag = "v" + version
    number = r"(?:0|[1-9][0-9]*)"
    if not re.fullmatch(rf"v{number}\.{number}\.{number}(?:-pre\.[1-9][0-9]*)?", tag):
        raise ValueError("Expected a release version such as 0.4.0 or 0.4.0-pre.1")
    if ref.startswith("refs/tags/") and ref != "refs/tags/" + tag:
        raise ValueError(f"Tag {ref} does not match desktop version {tag}")
    return tag


def distribution_env():
    """Keep local source paths out of panic locations in the shipped executable."""
    env = os.environ.copy()
    flags = env.get("CARGO_ENCODED_RUSTFLAGS")
    if flags is None:
        flags = "\x1f".join(env.get("RUSTFLAGS", "").split())
    remap = f"--remap-path-prefix={Path.home()}=/build"
    env["CARGO_ENCODED_RUSTFLAGS"] = "\x1f".join(filter(None, [flags, remap]))
    return env


def archive(app, path):
    run("ditto", "-c", "-k", "--keepParent", app, path)


def app_version(app):
    info = plistlib.loads((app / "Contents/Info.plist").read_bytes())
    exe = app / "Contents/MacOS" / info["CFBundleExecutable"]
    if read("lipo", "-archs", exe) != "arm64":
        raise RuntimeError("Expected an Apple Silicon executable")
    return info.get("RiffLumenVersion", info["CFBundleShortVersionString"])


def diskutil_images():
    # Earlier macOS runners only provide hdiutil for image creation.
    return subprocess.run(["diskutil", "image", "create", "from", "--help"],
                          stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL).returncode == 0


@contextmanager
def mounted_image(image, mount, *, modern, writable=False):
    mount.mkdir()
    if modern:
        flags = [] if writable else ["--readOnly"]
        run("diskutil", "image", "attach", *flags, "--nobrowse", "--mountPoint", mount, image)
    else:
        run("hdiutil", "attach", "-readwrite" if writable else "-readonly",
            "-nobrowse", "-noautoopen", "-mountpoint", mount, image)
    try:
        yield mount
    finally:
        if modern:
            run("diskutil", "eject", mount)
        else:
            run("hdiutil", "detach", mount)


def create_image(source, image):
    run("swift", ROOT / "dmg/background.swift", ROOT / "crates/rifflumen-ui/assets/RiffLumen.svg",
        source / ".background.tiff")
    shutil.copyfile(source / "RiffLumen.app/Contents/Resources/AppIcon.icns", source / ".VolumeIcon.icns")
    raw = source.parent / "staging.dmg"
    modern = diskutil_images()
    if modern:
        run("diskutil", "image", "create", "from", "--volumeName", "RiffLumen",
            "--format", "RAW", source, raw)
    else:
        run("hdiutil", "create", "-volname", "RiffLumen", "-srcfolder", source,
            "-fs", "HFS+", "-format", "UDRW", raw)

    # diskutil drops .DS_Store on folder import. Set the layout and custom volume
    # icon directly on the staged volume, without running Finder on release hosts.
    with mounted_image(raw, source.parent / "writable", modern=modern, writable=True) as mount:
        shutil.copyfile(FINDER_LAYOUT, mount / ".DS_Store")
        run("SetFile", "-a", "C", mount)

    if modern:
        run("diskutil", "image", "create", "from", "--format", "UDZO", raw, image)
    else:
        run("hdiutil", "convert", raw, "-format", "UDZO", "-o", image)


def verify_image(image, work, notarized):
    run("hdiutil", "verify", image)
    with mounted_image(image, work / "mounted", modern=diskutil_images()) as mount:
        if (mount / ".DS_Store").read_bytes() != FINDER_LAYOUT.read_bytes():
            raise RuntimeError("Invalid Finder layout in disk image")
        if not (mount / ".background.tiff").stat().st_size:
            raise RuntimeError("Empty Finder background in disk image")
        if not (mount / ".VolumeIcon.icns").stat().st_size:
            raise RuntimeError("Empty volume icon in disk image")
        if os.readlink(mount / "Applications") != "/Applications":
            raise RuntimeError("Invalid Applications link in disk image")
        app = mount / "RiffLumen.app"
        release.verify(app, work, launch=False)
        if notarized:
            signing.validate_ticket(app)


def package(app, work, version, identity=None, auth=None, *, local_only=False, upgrade_from=None):
    """Sign the app first. A ZIP carries the stapled app but cannot itself be stapled."""
    if local_only and (not identity or auth is not None):
        raise ValueError("Local signing requires a local identity and no notary credentials")
    notarize = bool(identity) and not local_only
    suffix = "-signed-local" if local_only else ("" if identity else "-local")
    stem = f"RiffLumen-{version}-macOS-arm64" + suffix
    result = work / "artifacts"
    result.mkdir()
    zip_path, dmg = result / (stem + ".zip"), result / (stem + ".dmg")
    signing.sign(app, identity, timestamp=notarize)
    if notarize:
        submission = work / "submission.zip"
        archive(app, submission)
        signing.notarize(submission, app, auth)

    archive(app, zip_path)
    extracted = work / "extracted"
    run("ditto", "-x", "-k", zip_path, extracted)
    verified = extracted / app.name
    # Hosted runners may lack a Metal display. Run the two launches on local Macs.
    release.verify(verified, work, launch=os.environ.get("GITHUB_ACTIONS") != "true")
    if notarize:
        signing.validate_ticket(verified)
    if upgrade_from:
        release.verify_upgrade(upgrade_from, verified, work)
    if not (verified / "Contents/Resources/ThirdPartyNotices.txt").stat().st_size:
        raise RuntimeError("Missing third-party notices")

    (extracted / "Applications").symlink_to("/Applications")
    create_image(extracted, dmg)
    signing.sign(dmg, identity, timestamp=notarize)
    if notarize:
        signing.notarize(dmg, dmg, auth)
    verify_image(dmg, work, notarize)

    sums = result / "SHA256SUMS"
    sums.write_text("".join(
        f"{hashlib.sha256(path.read_bytes()).hexdigest()}  {path.name}\n"
        for path in (zip_path, dmg)
    ), encoding="utf-8")
    subprocess.run(["shasum", "-a", "256", "-c", sums.name], cwd=result, check=True)
    return result


def git_revision():
    if read("git", "status", "--porcelain"):
        raise RuntimeError("Create drafts from a clean checkout")
    return read("git", "rev-parse", "HEAD")


def draft(output, tag, revision, token):
    if git_revision() != revision:
        raise RuntimeError("The checkout changed during the build")
    env = os.environ.copy()
    if token:
        env["GH_TOKEN"] = token
    repo = os.environ.get("GITHUB_REPOSITORY") or subprocess.check_output(
        ["gh", "repo", "view", "--json", "nameWithOwner", "--jq", ".nameWithOwner"],
        env=env, text=True).strip()
    existing = subprocess.check_output([
        "gh", "api", "--paginate", f"repos/{repo}/releases?per_page=100", "--jq", ".[].tag_name",
    ], env=env, text=True).splitlines()
    if tag in existing:
        raise RuntimeError(f"A release or draft for {tag} already exists")
    refs = read("git", "ls-remote", "origin", f"refs/tags/{tag}", f"refs/tags/{tag}^{{}}")
    if refs and refs.splitlines()[-1].split()[0] != revision:
        raise RuntimeError(f"Remote tag {tag} points to a different commit")
    stem = f"RiffLumen-{tag[1:]}-macOS-arm64"
    assets = [output / f"{stem}.zip", output / f"{stem}.dmg", output / "SHA256SUMS"]
    preview = ["--prerelease", "--latest=false"] if "-pre." in tag else []
    subprocess.run([
        "gh", "release", "create", tag, "--draft", *preview, "--repo", repo, "--target", revision,
        "--title", f"RiffLumen {tag} for Apple Silicon", "--generate-notes", *assets,
    ], env=env, check=True)


def main():
    parser = argparse.ArgumentParser(
        description=__doc__,
        epilog="For notarization import a Developer ID Application identity with its private "
               "key and run 'xcrun notarytool store-credentials RiffLumen'. Use a new output "
               "directory under desktop/target. Draft creation also needs gh with release access.",
    )
    parser.add_argument("output", type=Path, help="New directory for the DMG, ZIP and SHA256SUMS")
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--rehearse", action="store_true", help="Local ad hoc packages, no Apple or GitHub upload")
    mode.add_argument("--sign-local", action="store_true",
                      help="Local Developer ID verification only. No timestamp, Apple submission or draft")
    parser.add_argument("--upgrade-from", type=Path,
                        help="Previous trusted .app to launch in a throwaway library with --sign-local")
    mode.add_argument("--sign", action="store_true", help="Sign and notarize without creating a draft")
    mode.add_argument("--draft", action="store_true", help="Sign, notarize and create a GitHub draft")
    parser.add_argument("--profile", default="RiffLumen", help="Local notarytool keychain profile")
    args = parser.parse_args()
    if args.upgrade_from:
        if not args.sign_local or not args.upgrade_from.is_dir():
            parser.error("--upgrade-from needs --sign-local and a previous .app")
        args.upgrade_from = args.upgrade_from.resolve()
    if args.sign_local and os.environ.get("GITHUB_ACTIONS") == "true":
        parser.error("--sign-local requires a local Mac")
    output = args.output.resolve()
    if output.exists():
        parser.error("Choose a new directory for this build")
    if platform.system() != "Darwin" or platform.machine() != "arm64":
        parser.error("Run on an Apple Silicon Mac")

    # Never forward signing material or a release token to build tools and tests.
    token = os.environ.pop("GH_TOKEN", None)
    os.environ.pop("GITHUB_TOKEN", None)
    secrets = {key: os.environ.pop(key, "") for key in signing.RUNNER_SECRETS}
    if os.environ.get("GITHUB_ACTIONS") != "true":
        secrets = {}
    os.chdir(ROOT.parent)
    revision = git_revision() if args.draft else None
    metadata = json.loads(read("cargo", "metadata", "--locked", "--no-deps", "--format-version", "1",
                               "--manifest-path", ROOT / "Cargo.toml"))
    version = next(p["version"] for p in metadata["packages"] if p["name"] == "rifflumen-desktop")
    tag = version_tag(version, os.environ.get("GITHUB_REF", ""))
    if not args.rehearse:
        if secrets:
            signing.check_secrets(secrets)
        else:
            signing.developer_id()
    output.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=output.parent) as temp:
        work = Path(temp)
        run("bash", ROOT / "check-release.sh")
        app = bundle.build(destination=work / "stage", build_env=distribution_env())
        if app_version(app) != version:
            raise RuntimeError("Bundle version differs from the desktop manifest")
        notices.write(app, work)
        if args.sign_local:
            credentials = nullcontext((signing.developer_id(), None))
        elif args.rehearse:
            credentials = nullcontext((None, None))
        else:
            credentials = signing.credentials(secrets, args.profile)
        with credentials as (identity, auth):
            if not args.rehearse and not identity:
                raise RuntimeError("Distribution requires a Developer ID Application identity")
            result = package(app, work, version, identity, auth,
                             local_only=args.sign_local, upgrade_from=args.upgrade_from)
        output.mkdir()
        for file in result.iterdir():
            shutil.move(file, output)
    print(f"Verified {output}", flush=True)
    if args.draft:
        draft(output, tag, revision, token)


if __name__ == "__main__":
    main()
