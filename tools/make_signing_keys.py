"""Makes the two keys for releases, once: a certificate of our own for programs, and a key for updates.

Usage: make_signing_keys.py FOLDER, outside of the repository. Nothing in there may get into other hands, and nothing of it can be made
again: applications that are installed only accept updates signed with the same key. Keep a copy somewhere safe.

- `certificate.p12` and `password.txt`: signs the programs for Windows and macOS. Nobody vouches for it, so both systems warn all the same.
- `update.pem`: signs the list of checksums of a release.
- `packaging/update.pub` in the repository gets the public half of the latter.
"""

import secrets
import subprocess
import sys
from pathlib import Path

from package_windows import branding

ROOT = Path(__file__).resolve().parent.parent


def openssl(*arguments, **more):
    return subprocess.run(["openssl", *arguments], check=True, capture_output=True, **more).stdout


def main():
    folder = Path(sys.argv[1]).resolve()
    if folder.is_relative_to(ROOT):
        sys.exit("Not inside of the repository.")
    if folder.exists() and any(folder.iterdir()):
        sys.exit(f"{folder} is not empty. Existing keys are never replaced.")
    folder.mkdir(parents=True, exist_ok=True, mode=0o700)
    name = branding("APP_NAME")
    password = secrets.token_urlsafe(24)
    (folder / "password.txt").write_text(password)
    key, certificate = folder / "certificate.key", folder / "certificate.pem"
    openssl("req", "-x509", "-newkey", "rsa:3072", "-sha256", "-days", "3650", "-nodes", "-subj", f"/CN={name}",
            "-addext", "basicConstraints=critical,CA:FALSE", "-addext", "keyUsage=critical,digitalSignature",
            "-addext", "extendedKeyUsage=critical,codeSigning", "-keyout", key, "-out", certificate)
    # The older ciphers are what the tools of macOS read.
    openssl("pkcs12", "-export", "-legacy", "-name", name, "-inkey", key, "-in", certificate, "-out", folder / "certificate.p12",
            "-passout", f"file:{folder / 'password.txt'}")
    key.unlink()
    openssl("genpkey", "-algorithm", "ed25519", "-out", folder / "update.pem")
    public = openssl("pkey", "-in", folder / "update.pem", "-pubout", "-outform", "DER")[-32:]
    (ROOT / "packaging/update.pub").write_text(public.hex() + "\n")
    print(f"The keys are in {folder}. Keep a copy of the folder somewhere safe.")


if __name__ == "__main__":
    main()
