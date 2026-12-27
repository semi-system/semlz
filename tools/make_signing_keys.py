"""Makes the keys for releases, once: a certificate for programs, which all applications of the publisher share, and a key for the updates of
this one.

Usage: make_signing_keys.py FOLDER, outside of the repository. Nothing in there may get into other hands, and nothing of it can be made
again: applications that are installed only accept updates signed with the same key. Keep a copy somewhere safe.

- `certificate.p12` and `password.txt`: signs the programs for Windows and macOS. Nobody vouches for it, so both systems warn all the same.
  If they are there already, from another application, they stay.
- `<id>/update.pem`: signs the list of checksums of a release.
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


def make_certificate(folder, name):
    # Without the end of a line, which would become a part of it on Windows.
    (folder / "password.txt").write_text(secrets.token_urlsafe(24), newline="")
    key, certificate = folder / "certificate.key", folder / "certificate.pem"
    openssl("req", "-x509", "-newkey", "rsa:3072", "-sha256", "-days", "3650", "-nodes", "-subj", f"/CN={name}",
            "-addext", "basicConstraints=critical,CA:FALSE", "-addext", "keyUsage=critical,digitalSignature",
            "-addext", "extendedKeyUsage=critical,codeSigning", "-keyout", key, "-out", certificate)
    # The older ciphers are what the tools of macOS read.
    openssl("pkcs12", "-export", "-legacy", "-name", name, "-inkey", key, "-in", certificate, "-out", folder / "certificate.p12",
            "-passout", f"file:{folder / 'password.txt'}")
    key.unlink()


def main():
    folder = Path(sys.argv[1]).resolve()
    if folder.is_relative_to(ROOT):
        sys.exit("Not inside of the repository.")
    update = folder / branding("APP_ID") / "update.pem"
    if update.exists():
        sys.exit(f"{update} is there already. Existing keys are never replaced.")
    folder.mkdir(parents=True, exist_ok=True, mode=0o700)
    if not (folder / "certificate.p12").exists():
        make_certificate(folder, branding("APP_PUBLISHER"))
    update.parent.mkdir(exist_ok=True, mode=0o700)
    openssl("genpkey", "-algorithm", "ed25519", "-out", update)
    public = openssl("pkey", "-in", update, "-pubout", "-outform", "DER")[-32:]
    (ROOT / "packaging/update.pub").write_text(public.hex() + "\n")
    print(f"The keys are in {folder}. Keep a copy of the folder somewhere safe.")


if __name__ == "__main__":
    main()
