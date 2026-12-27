"""Exercise Cargo's wrapper without depending on an installed cache server."""
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest


class CompilerWrapper(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.home = Path(temporary.name)
        self.main = self.home / "main checkout"
        self.linked = self.home / "linked checkout"
        self.bin = self.home / "bin"
        self.bin.mkdir()
        for command in ("git", "mkdir"):
            (self.bin / command).symlink_to(shutil.which(command))
        self.env = {"PATH": str(self.bin), "HOME": str(self.home)}
        wrapper = Path(__file__).with_name("rustc-wrapper.sh")
        (self.main / "tools").mkdir(parents=True)
        shutil.copy(wrapper, self.main / "tools")

        def git(*args):
            subprocess.run(["git", "-c", "user.name=Test", "-c", "user.email=test@example.invalid",
                            *args], cwd=self.main, env=self.env, check=True)

        git("init", "-q")
        git("add", "tools")
        git("commit", "-qm", "Add wrapper")
        git("worktree", "add", "-q", "--detach", self.linked)

    def compile(self, root, *args, **env):
        return subprocess.check_output(
            [root / "tools/rustc-wrapper.sh", sys.executable, "-c",
             "import sys; print(*sys.argv[1:], sep=chr(10))", *args],
            cwd=self.home, env={**self.env, **env}, text=True,
        ).splitlines()

    def test_no_cache_binary(self):
        flags = ["input file.rs", "-C", "opt-level=2", "--cfg", "feature=\"a b\""]
        for option in (["-C", "incremental=some path"], ["-Cincremental=some path"]):
            args = flags[:1] + option + flags[1:]
            self.assertEqual(self.compile(self.main, *args), args)
            self.assertEqual(self.compile(self.linked, *args), flags)
            self.assertEqual(self.compile(self.linked, *args, CARGO_INCREMENTAL="1"), args)

    def test_shared_server(self):
        cache = self.home / ".cache/rifflumen"
        server = self.bin / "sccache"
        server.write_text(
            '#!/bin/sh\necho "$SCCACHE_DIR"\necho "$SCCACHE_SERVER_UDS"\n'
            'echo "$SCCACHE_CACHE_SIZE"\nexec "$@"\n'
        )
        server.chmod(0o755)
        for root in (self.main, self.linked):
            self.assertEqual(self.compile(root, "lib.rs"), [
                str(cache / "objects"), str(cache / "server.sock"), "2G", "lib.rs",
            ])


if __name__ == "__main__":
    unittest.main()
