import fcntl
from pathlib import Path
import tempfile
import unittest

from library_backup import inventory, transfer


class BackupTests(unittest.TestCase):
    def setUp(self):
        work = tempfile.TemporaryDirectory()
        self.addCleanup(work.cleanup)
        self.home, self.copy, self.restored = (
            Path(work.name) / folder for folder in ("library", "backup", "restore")
        )
        for file in ["session.json", "studio-v1.json", "recovery.json", "presets/song.json",
                     "takes/1-dry.wav", "takes/.journal", "models/song.nam", "irs/cab.wav"]:
            path = self.home / file
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(file.encode())
        (self.home / "tracks").mkdir()

    def test_round_trip_including_hidden_recovery_files(self):
        transfer(self.home, self.copy)
        transfer(self.copy, self.restored, restore=True)
        self.assertEqual(inventory(self.home), inventory(self.restored))
        with self.assertRaises(FileExistsError):
            transfer(self.copy, self.home, restore=True)

    def test_corrupt_backup_never_installs(self):
        transfer(self.home, self.copy)
        (self.copy / "library/takes/1-dry.wav").write_bytes(b"truncated")
        with self.assertRaisesRegex(ValueError, "incomplete"):
            transfer(self.copy, self.restored, restore=True)
        self.assertFalse(self.restored.exists())

    def test_live_nested_or_linked_library_is_rejected(self):
        with (self.home / ".session.lock").open("wb") as lock:
            fcntl.flock(lock, fcntl.LOCK_EX)
            with self.assertRaisesRegex(ValueError, "Quit"):
                transfer(self.home, self.copy)
        with self.assertRaisesRegex(ValueError, "outside"):
            transfer(self.home, self.home / "backup")
        (self.home / "tracks/song").symlink_to(self.home / "session.json")
        with self.assertRaisesRegex(ValueError, "symbolic link"):
            transfer(self.home, self.copy)
        self.assertFalse(self.copy.exists())
