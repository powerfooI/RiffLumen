"""Enable a shared compiler cache for this checkout only."""
import json
from pathlib import Path
import shutil
import subprocess
import sys


root = Path(__file__).resolve().parents[1]
wrapper = shutil.which("sccache")
if not wrapper:
    sys.exit("Install sccache first (on macOS, brew install sccache).")

# A separate server keeps the size limit local to RiffLumen.
cache = Path.home() / ".cache" / "rifflumen"
cache.mkdir(parents=True, exist_ok=True)
git_dir, common_dir = subprocess.check_output(
    ["git", "rev-parse", "--path-format=absolute", "--git-dir", "--git-common-dir"],
    cwd=root, text=True,
).splitlines()
settings = ["[build]", f"rustc-wrapper = {json.dumps(wrapper)}"]
if git_dir != common_dir:
    settings.append("incremental = false")
settings.extend([
    "",
    "[env]",
    f'SCCACHE_DIR = {json.dumps(str(cache / "objects"))}',
    f'SCCACHE_SERVER_UDS = {json.dumps(str(cache / "server.sock"))}',
    'SCCACHE_CACHE_SIZE = "2G"',
    'SCCACHE_ALLOW_INCREMENTAL = "1"',
])

config = root / ".cargo" / "sccache.toml"
contents = "\n".join(settings) + "\n"
try:
    with config.open("x") as file:
        file.write(contents)
except FileExistsError:
    if config.read_text() != contents:
        sys.exit(f"Keeping existing settings in {config}")
print(f"Enabled sccache in {config}")
