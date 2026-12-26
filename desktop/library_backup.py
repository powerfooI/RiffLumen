"""Back up a closed RiffLumen library or restore a verified copy to a new path."""
import argparse
import fcntl
import hashlib
import json
import os
from pathlib import Path
import shutil
import tempfile


def inventory(root):
    """Only hash real regular files. Never interpret manifest entries as paths."""
    if root.is_symlink() or not root.is_dir():
        raise ValueError(f"Expected a library directory at {root}")
    entries = {}

    def visit(folder):
        for path in folder.iterdir():
            name = str(path.relative_to(root))
            if path.is_symlink():
                raise ValueError(f"Cannot copy a symbolic link: {name}")
            if path.is_dir():
                entries[name] = None
                visit(path)
            elif path.is_file():
                digest = hashlib.sha256()
                with path.open("rb") as stream:
                    for chunk in iter(lambda: stream.read(1024 * 1024), b""):
                        digest.update(chunk)
                entries[name] = digest.hexdigest()
            else:
                raise ValueError(f"Unsupported file: {name}")

    visit(root)
    return entries


def transfer(source, destination, restore=False):
    if source.is_symlink() or not source.is_dir():
        raise ValueError("Choose an existing directory, not a link")
    if os.path.lexists(destination):
        raise FileExistsError(f"Choose a new destination: {destination}")
    source = source.resolve()
    destination = destination.resolve()
    if source in destination.parents:
        raise ValueError("Choose a destination outside the source")
    library = source / "library" if restore else source
    if library.is_symlink() or not (library / "takes").is_dir() or not (library / "presets").is_dir():
        raise ValueError("Missing RiffLumen library")
    # Store::open uses flock on macOS. Keep the lock until publication.
    lock = library / ".session.lock"
    if lock.is_symlink() or (lock.exists() and not lock.is_file()):
        raise ValueError("Invalid library lock")
    with lock.open("rb" if restore else "a+b") as guard:
        try:
            fcntl.flock(guard, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError as exc:
            raise ValueError("Quit RiffLumen before copying its library") from exc
        expected = inventory(library)
        if restore:
            manifest = source / "manifest.json"
            if manifest.is_symlink() or not manifest.is_file():
                raise ValueError("Missing backup manifest")
            if json.loads(manifest.read_bytes()) != {"version": 1, "entries": expected}:
                raise ValueError("Backup is incomplete or changed")
        with tempfile.TemporaryDirectory(dir=destination.parent) as temp:
            staging = Path(temp) / "copy"
            target = staging if restore else staging / "library"
            shutil.copytree(library, target, symlinks=True)
            if inventory(target) != expected:
                raise ValueError("Library changed while copying")
            if not restore:
                (staging / "manifest.json").write_text(
                    json.dumps({"version": 1, "entries": expected}, sort_keys=True),
                    encoding="utf-8",
                )
            if os.path.lexists(destination):
                raise FileExistsError(destination)
            staging.rename(destination)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("command", choices=["backup", "restore"])
    parser.add_argument("source", type=Path)
    parser.add_argument("destination", type=Path)
    args = parser.parse_args()
    try:
        transfer(args.source, args.destination, args.command == "restore")
    except (OSError, ValueError) as exc:
        parser.error(str(exc))
    print(f"Verified {args.destination}")


if __name__ == "__main__":
    main()
