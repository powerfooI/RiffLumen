"""Use a local Developer ID identity or an isolated GitHub runner keychain."""
import base64
from contextlib import contextmanager
import json
import os
from pathlib import Path
import re
import secrets
import shlex
import subprocess
import tempfile


ENTITLEMENTS = Path(__file__).with_name("distribution.entitlements")
RUNNER_SECRETS = (
    "MACOS_P12_BASE64", "MACOS_P12_PASSWORD", "APPLE_NOTARY_KEY_BASE64",
    "APPLE_NOTARY_KEY_ID", "APPLE_NOTARY_ISSUER_ID",
)


def developer_id(keychain=None):
    command = ["security", "find-identity", "-v", "-p", "codesigning"]
    if keychain:
        command.append(keychain)
    identities = subprocess.check_output(command, text=True)
    matches = re.findall(r'^\s*\d+\)\s+([A-F0-9]{40}) "Developer ID Application: ', identities, re.M)
    requested = os.environ.get("DEVELOPER_ID_SHA1")
    if requested:
        matches = [digest for digest in matches if digest == requested.upper()]
    if len(matches) != 1:
        raise RuntimeError("Expected one Developer ID Application with private key. "
                           "Use DEVELOPER_ID_SHA1 to select a specific identity.")
    return matches[0]


def security(*args):
    # Do not include passwords or complete command lines in exception logs.
    if subprocess.run(["security", *args], stdout=subprocess.DEVNULL).returncode:
        raise RuntimeError(f"security {args[0]} failed")


def check_secrets(values):
    # Individual App Store Connect keys have no issuer ID.
    missing = [key for key in RUNNER_SECRETS[:-1] if not values.get(key)]
    if missing:
        raise RuntimeError("Missing macos-release secrets: " + ", ".join(missing))


@contextmanager
def credentials(values, profile):
    if not values:
        yield developer_id(), ["--keychain-profile", profile]
        return
    check_secrets(values)
    with tempfile.TemporaryDirectory() as folder:
        temp = Path(folder)
        keychain = str(temp / "signing.keychain-db")
        cert = temp / "signing.p12"
        key = temp / "AuthKey.p8"
        cert.write_bytes(base64.b64decode(values["MACOS_P12_BASE64"], validate=True))
        key.write_bytes(base64.b64decode(values["APPLE_NOTARY_KEY_BASE64"], validate=True))
        key.chmod(0o600)
        args = ["--key", str(key), "--key-id", values["APPLE_NOTARY_KEY_ID"]]
        if values.get("APPLE_NOTARY_ISSUER_ID"):
            args.extend(["--issuer", values["APPLE_NOTARY_ISSUER_ID"]])
        original = shlex.split(subprocess.check_output(
            ["security", "list-keychains", "-d", "user"], text=True))
        password = secrets.token_hex(32)
        security("create-keychain", "-p", password, keychain)
        try:
            security("set-keychain-settings", "-lut", "10800", keychain)
            security("unlock-keychain", "-p", password, keychain)
            security("import", str(cert), "-k", keychain, "-P", values["MACOS_P12_PASSWORD"],
                     "-T", "/usr/bin/codesign")
            cert.unlink()
            security("set-key-partition-list", "-S", "apple-tool:,apple:,codesign:",
                     "-s", "-k", password, keychain)
            security("list-keychains", "-d", "user", "-s", keychain, *original)
            yield developer_id(keychain), args
        finally:
            try:
                security("list-keychains", "-d", "user", "-s", *original)
            finally:
                security("delete-keychain", keychain)


def sign(path, identity, *, timestamp=True):
    args = ["codesign", "--force", "--sign", identity or "-"]
    if path.suffix == ".app":
        args.extend(["--options", "runtime", "--entitlements", ENTITLEMENTS])
    args.append("--timestamp" if identity and timestamp else "--timestamp=none")
    subprocess.run([*args, path], check=True)
    subprocess.run(["codesign", "--verify", "--strict", path], check=True)


def notarize(upload, target, auth):
    result = subprocess.run([
        "xcrun", "notarytool", "submit", upload, *auth, "--wait", "--timeout", "35m",
        "--output-format", "json",
    ], stdout=subprocess.PIPE, text=True)
    response = json.loads(result.stdout or "{}")
    identifier = response.get("id", "unknown")
    status = response.get("status", "unknown")
    print(f"Notarization {identifier} returned {status}", flush=True)
    if result.returncode or status != "Accepted":
        raise RuntimeError(f"Check notarytool log for submission {identifier}")
    subprocess.run(["xcrun", "stapler", "staple", target], check=True)
    validate_ticket(target)


def validate_ticket(path):
    subprocess.run(["xcrun", "stapler", "validate", path], check=True)
    kind = ["--type", "execute"] if path.suffix == ".app" else [
        "--type", "open", "--context", "context:primary-signature"]
    subprocess.run(["spctl", "--assess", *kind, "--verbose=2", path], check=True)
