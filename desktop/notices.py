"""Generate third-party notices for the locked Apple Silicon desktop build."""
import hashlib
import json
from pathlib import Path
import subprocess


ROOT = Path(__file__).resolve().parent
TARGET = "aarch64-apple-darwin"
VERSION = "0.9.3"
SHA256 = "45520df8680978a6e7c4023ace0e3f311c73efc208cd68e5a7f4ed4822fa0349"


def cargo_about(work):
    """Keep the verified tool local to this build, outside the app bundle."""
    name = f"cargo-about-{VERSION}-{TARGET}"
    url = f"https://github.com/EmbarkStudios/cargo-about/releases/download/{VERSION}/{name}.tar.gz"
    archive = work / "about.tar.gz"
    subprocess.run(["curl", "-fsSL", "--retry", "3", "-o", archive, url], check=True)
    if hashlib.sha256(archive.read_bytes()).hexdigest() != SHA256:
        raise RuntimeError("cargo-about download failed SHA-256 verification")
    tool = work / "cargo-about"
    with tool.open("wb") as output:
        subprocess.run(["tar", "-xOzf", archive, f"{name}/cargo-about"], stdout=output, check=True)
    tool.chmod(0o700)
    return tool


def render(report):
    # Cargo metadata includes absolute build paths. Emit only the public fields.
    sections = []
    packages = {}
    for license in report["licenses"]:
        users = set()
        for item in license["used_by"]:
            crate = item["crate"]
            if not crate["source"]:
                continue
            name, version = crate["name"], crate["version"]
            packages[name, version] = Path(crate["manifest_path"]).parent
            users.add(f"{name} {version}")
        if users:
            if not license["text"].strip():
                raise RuntimeError("Empty license text for " + ", ".join(sorted(users)))
            sections.extend([license["id"], ", ".join(sorted(users)), license["text"].strip()])
    if not packages:
        raise RuntimeError("No external dependencies in the license report")
    intro = [
        "RiffLumen third-party software",
        "The following packages are supplied under their respective licenses.",
        "Source archives, including the unmodified MPL-2.0 components, are available below.",
    ]
    for name, version in sorted(packages):
        intro.append(f"{name} {version}  https://crates.io/api/v1/crates/{name}/{version}/download")
    # Some distributions ship attribution files separately from the license.
    for (name, version), directory in sorted(packages.items()):
        for filename in ("NOTICE", "NOTICE.txt", "COPYRIGHT", "COPYRIGHT.txt"):
            path = directory / filename
            if path.is_file() and not path.is_symlink():
                sections.extend([f"{name} {version} {filename}", path.read_text(encoding="utf-8")])
    return "\n".join(intro) + "\n\n" + "\n\n".join(sections) + "\n"


def write(app, work):
    data = subprocess.check_output([
        cargo_about(work), "generate", "--locked", "--fail", "--format", "json",
        "--target", TARGET, "--manifest-path", ROOT / "Cargo.toml", "--config", ROOT / "about.toml",
    ], cwd=ROOT)
    path = app / "Contents/Resources/ThirdPartyNotices.txt"
    path.write_text(render(json.loads(data)), encoding="utf-8")
