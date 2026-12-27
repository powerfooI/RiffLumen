"""Offline guardrails for the release workflow. No keys, network or publication."""
import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import distribute
import notices
import signing


class DistributionTests(unittest.TestCase):
    def test_distribution_remaps_home_and_preserves_compiler_flags(self):
        with patch.dict(os.environ, {"RUSTFLAGS": "-C opt-level=3"}, clear=True), \
                patch.object(Path, "home", return_value=Path("/Users/Example Builder")):
            flags = distribute.distribution_env()["CARGO_ENCODED_RUSTFLAGS"]
            self.assertEqual(flags.split("\x1f"), [
                "-C", "opt-level=3", "--remap-path-prefix=/Users/Example Builder=/build",
            ])
            self.assertNotIn("CARGO_ENCODED_RUSTFLAGS", os.environ)
            os.environ["CARGO_ENCODED_RUSTFLAGS"] = "-C\x1fstrip=symbols"
            self.assertTrue(distribute.distribution_env()["CARGO_ENCODED_RUSTFLAGS"].startswith(
                "-C\x1fstrip=symbols\x1f--remap-path-prefix="))

    def test_tag_matches_the_bundle(self):
        self.assertEqual(distribute.version_tag("0.2.0", "refs/heads/main"), "v0.2.0")
        self.assertEqual(distribute.version_tag("0.2.0", "refs/tags/v0.2.0"), "v0.2.0")
        with self.assertRaises(ValueError):
            distribute.version_tag("0.2.0", "refs/tags/v0.2.1")

    def test_preview_versions_are_explicit_and_match_the_tag(self):
        for version in ("0.4.0-pre.1", "0.4.0-pre.12"):
            self.assertEqual(distribute.version_tag(version, "refs/tags/v" + version), "v" + version)
        for version in ("0.7.0-dev", "0.4.0-pre", "0.4.0-pre.0", "0.4.0-pre.01",
                        "0.4.0-pre.1+dev", "0.4.0-pre.1/other"):
            with self.subTest(version=version), self.assertRaises(ValueError):
                distribute.version_tag(version, "refs/heads/main")
        with self.assertRaises(ValueError):
            distribute.version_tag("0.4.0-pre.1", "refs/tags/v0.4.0")

    def test_development_certificate_cannot_sign_distribution(self):
        line = '  1) ' + 'A' * 40 + ' "Apple Development: Example"'
        with patch("subprocess.check_output", return_value=line):
            with self.assertRaises(RuntimeError):
                signing.developer_id()

    def test_missing_credentials_never_use_the_runner_login_keychain(self):
        with self.assertRaisesRegex(RuntimeError, "MACOS_P12_BASE64"):
            with signing.credentials({"MACOS_P12_BASE64": ""}, "RiffLumen"):
                self.fail("unexpected signing identity")

    def test_runner_cleans_up_after_a_signing_failure(self):
        values = {name: "dGVzdA==" for name in signing.RUNNER_SECRETS}
        with patch("subprocess.check_output", return_value='"original login"'), \
                patch.object(signing, "security") as security, \
                patch.object(signing, "developer_id", return_value="identity"):
            with self.assertRaisesRegex(RuntimeError, "test interruption"):
                with signing.credentials(values, "unused") as (_, auth):
                    key = Path(auth[1])
                    self.assertTrue(key.is_file())
                    self.assertIn("--issuer", auth)
                    raise RuntimeError("test interruption")
            self.assertFalse(key.parent.exists())
            restore, delete = security.call_args_list[-2:]
            self.assertEqual(restore.args, ("list-keychains", "-d", "user", "-s", "original login"))
            self.assertEqual(delete.args, ("delete-keychain", str(key.parent / "signing.keychain-db")))

    def test_notarization_rejection_and_timeout_do_not_staple(self):
        for code, status in [(0, "Invalid"), (1, "In Progress"), (1, "Accepted")]:
            result = subprocess.CompletedProcess([], code, stdout=json.dumps({"status": status}))
            with patch("subprocess.run", return_value=result) as run:
                with self.assertRaises(RuntimeError):
                    signing.notarize("app.zip", "app", [])
                self.assertEqual(run.call_count, 1)

    def test_staple_the_application_not_the_submission_zip(self):
        result = subprocess.CompletedProcess([], 0, stdout='{"status":"Accepted"}')
        with patch("subprocess.run", return_value=result) as run:
            app = Path("RiffLumen.app")
            signing.notarize("submission.zip", app, ["--keychain-profile", "test"])
            self.assertEqual(run.call_args_list[1].args[0], ["xcrun", "stapler", "staple", app])
            self.assertEqual(run.call_args_list[2].args[0], ["xcrun", "stapler", "validate", app])
            self.assertIn("execute", run.call_args_list[3].args[0])

    def test_rehearsal_never_notarizes_and_signed_archive_uses_stapled_app(self):
        for identity, local in [(None, False), ("identity", False), ("identity", True)]:
            with tempfile.TemporaryDirectory() as tmp:
                root = Path(tmp)
                app = root / "RiffLumen.app"
                audit = []

                def archive(source, path):
                    audit.append(path.suffix)
                    path.write_bytes(b"archive")

                def notarize(upload, target, auth):
                    audit.append("staple " + target.suffix)

                def run(tool, *args):
                    if tool == "ditto":
                        resources = args[-1] / app.name / "Contents/Resources"
                        resources.mkdir(parents=True)
                        (resources / "ThirdPartyNotices.txt").write_text("notice")
                        (resources / "AppIcon.icns").write_bytes(b"icon")
                    elif tool == "hdiutil" and args[0] == "convert":
                        self.assertTrue((root / "writable/.DS_Store").is_file())
                        args[-1].write_bytes(b"dmg")
                        audit.append(".dmg")

                with patch.object(distribute, "run", run), patch.object(distribute, "archive", archive), \
                        patch.object(distribute, "diskutil_images", return_value=False), \
                        patch.object(signing, "sign") as sign, patch.object(signing, "notarize", notarize), \
                        patch.object(signing, "validate_ticket") as ticket, patch.object(distribute, "verify_image") as image, \
                        patch.object(distribute.release, "verify"):
                    result = distribute.package(app, root, "0.2.0", identity,
                                                None if local else [], local_only=local)
                if local:
                    ticket.assert_not_called()
                    self.assertFalse(image.call_args.args[-1])
                    self.assertEqual(len(sign.call_args_list), 2)
                    for call in sign.call_args_list:
                        self.assertFalse(call.kwargs["timestamp"])
                        self.assertEqual(call.args[1], identity)
                if identity and not local:
                    self.assertEqual(audit, [".zip", "staple .app", ".zip", ".dmg", "staple .dmg"])
                else:
                    self.assertEqual(audit, [".zip", ".dmg"])
                self.assertEqual("-local" in (result / "SHA256SUMS").read_text(), identity is None or local)

    @patch.object(distribute, "diskutil_images", return_value=True)
    @patch.object(distribute, "run")
    def test_diskutil_adds_finder_layout_to_volume_before_compression(self, run, modern):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            source = root / "extracted"
            resources = source / "RiffLumen.app/Contents/Resources"
            resources.mkdir(parents=True)
            (resources / "AppIcon.icns").write_bytes(b"icon")
            image = root / "RiffLumen.dmg"
            distribute.create_image(source, image)
            render, create, attach, icon, eject, compress = [call.args for call in run.call_args_list]
            self.assertEqual(render[-1], source / ".background.tiff")
            self.assertIn("RAW", create)
            self.assertEqual(create[-1], attach[-1])
            self.assertNotIn("--readOnly", attach)
            mount = attach[-2]
            self.assertEqual(icon, ("SetFile", "-a", "C", mount))
            self.assertEqual((source / ".VolumeIcon.icns").read_bytes(), b"icon")
            self.assertEqual((mount / ".DS_Store").read_bytes(), distribute.FINDER_LAYOUT.read_bytes())
            self.assertEqual(eject, ("diskutil", "eject", mount))
            self.assertEqual(compress[-3:], ("UDZO", create[-1], image))

    @patch.object(distribute, "diskutil_images", return_value=True)
    @patch.object(distribute, "run")
    def test_missing_artwork_fails_verification_and_ejects(self, run, modern):
        with tempfile.TemporaryDirectory() as tmp:
            work = Path(tmp)
            mount = work / "mounted"

            def attach(*args):
                if "attach" in args:
                    self.assertIn("--readOnly", args)
                    (mount / ".DS_Store").write_bytes(distribute.FINDER_LAYOUT.read_bytes())
                    (mount / ".background.tiff").touch()

            run.side_effect = attach
            with self.assertRaisesRegex(RuntimeError, "background"):
                distribute.verify_image(work / "RiffLumen.dmg", work, False)
            self.assertEqual(run.call_args.args, ("diskutil", "eject", mount))

    @patch.object(subprocess, "run")
    def test_no_secure_timestamp_for_local_only(self, run):
        signing.sign(Path("RiffLumen.app"), "identity", timestamp=False)
        self.assertIn("--timestamp=none", run.call_args_list[0].args[0])
        with self.assertRaises(ValueError):
            distribute.package(None, None, "0.3.2", "identity", ["--profile"], local_only=True)

    def test_notice_contains_source_and_excludes_local_paths(self):
        package = {"name": "example", "version": "1.2.3", "source": "registry",
                   "manifest_path": "/Users/private/Cargo.toml"}
        text = notices.render({"licenses": [{"text": "Example license", "id": "MIT",
                                              "used_by": [{"crate": package}]}]})
        self.assertIn("Example license", text)
        self.assertIn("/crates/example/1.2.3/download", text)
        self.assertNotIn("/Users/", text)

    @patch.dict(os.environ, {"GITHUB_REPOSITORY": "test/repo"})
    @patch.object(distribute, "git_revision", return_value="abc")
    @patch.object(distribute, "read", return_value="")
    @patch("subprocess.check_output", return_value="")
    @patch("subprocess.run")
    def test_only_drafts_for_the_tested_commit_and_never_overwrite(self, run, query, refs, revision):
        def draft():
            distribute.draft(Path("output"), "v0.2.0", "abc", "test-token")

        draft()
        args = run.call_args.args[0]
        self.assertIn("--draft", args)
        self.assertNotIn("--prerelease", args)
        self.assertEqual(args[args.index("--target") + 1], "abc")
        self.assertEqual([p.suffix for p in args[-3:]], [".zip", ".dmg", ""])
        distribute.draft(Path("output"), "v0.4.0-pre.1", "abc", "test-token")
        args = run.call_args.args[0]
        for flag in ("--draft", "--prerelease", "--latest=false"):
            self.assertIn(flag, args)
        self.assertEqual([p.name for p in args[-3:]], [
            "RiffLumen-0.4.0-pre.1-macOS-arm64.zip", "RiffLumen-0.4.0-pre.1-macOS-arm64.dmg", "SHA256SUMS",
        ])
        run.reset_mock()
        query.return_value = "v0.2.0\n"
        with self.assertRaisesRegex(RuntimeError, "already exists"):
            draft()
        query.return_value = ""
        refs.return_value = "different\trefs/tags/v0.2.0"
        with self.assertRaisesRegex(RuntimeError, "different commit"):
            draft()
        revision.return_value = "new"
        with self.assertRaisesRegex(RuntimeError, "checkout changed"):
            draft()
        run.assert_not_called()
