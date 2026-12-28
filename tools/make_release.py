"""Puts a release together from what CI has built.

Usage: make_release.py BUILT_FOLDER OUTPUT_FOLDER, where the first has the artifacts `linux`, `windows` and `macos`; or
make_release.py --notes, for the text that goes with it.

The environment has CERTIFICATE (a PKCS #12 file in base64) and PASSWORD for programs, and UPDATE_KEY (PEM) for the list of checksums:
see make_signing_keys.py. A tag in GITHUB_REF_NAME has to name the version in CMakeLists.txt.
"""

import base64
import hashlib
import os
import re
import shutil
import subprocess
import sys
import tempfile
import urllib.request
from pathlib import Path

from make_installer import PAGE, version
from package_windows import branding

ROOT = Path(__file__).resolve().parent.parent
CLOCK = "http://timestamp.digicert.com"


def ffmpeg():
    """Version and checksum of the sources that go with every release, as the LGPL asks for."""
    script = (ROOT / "tools/build_ffmpeg.sh").read_text(encoding="utf-8")
    return re.search(r"^version=(\S+)", script, re.M)[1], re.search(r"^sum=(\w{64})", script, re.M)[1]


def notes(built):
    """Only names the systems that something was built for."""
    name, number = branding("APP_NAME"), version()
    mac = (built / "macos").is_dir()
    mac_file = f"| macOS 12 or later, Apple silicon | `{name}-{number}-macos-arm64.dmg` |\n" if mac else ""
    mac_help = "- macOS: open it once, then **Open Anyway** in the system settings under **Privacy & Security**.\n" if mac else ""
    return f"""{name} {number} is an unofficial client: not affiliated with or endorsed by VNG or Zalo. Try it with a spare account first.

| System | File |
|---|---|
| Windows 10 and 11 | `{name}-{number}-windows-x86_64-setup.exe`, or the `.zip` without installing |
| Debian, Ubuntu, Mint | `{branding("APP_ID")}_{number}_amd64.deb` |
| Other Linux systems | `{name}-{number}-linux-x86_64.tar.gz` |
{mac_file}
The programs are signed with a certificate of our own, so the systems warn about an unknown publisher the first time:

- Windows: **More info**, then **Run anyway**. It installs for you alone and needs no administrator.
{mac_help}
`SHA256SUMS.sig` is an Ed25519 signature of the
checksums with the key in [packaging/update.pub]({PAGE}/blob/v{number}/packaging/update.pub); the application checks it before it installs an update.

{name} uses FFmpeg {ffmpeg()[0]} under the LGPL 2.1, built without changes by `tools/build_ffmpeg.sh` from the sources attached here, and Qt under the LGPL 3.0,
whose sources are at https://download.qt.io/official_releases/qt/. Both are separate libraries that can be replaced.
"""


def sign(program, certificate, password):
    signed = program.with_suffix(".signed")
    command = ["osslsigncode", "sign", "-pkcs12", certificate, "-readpass", password, "-n", branding("APP_NAME"), "-i", PAGE,
               "-h", "sha256", "-in", program, "-out", signed]
    # Without the time the signature ends with the certificate, which is better than no release.
    if subprocess.run([*command, "-ts", CLOCK]).returncode:
        signed.unlink(missing_ok=True)
        subprocess.run(command, check=True)
    signed.replace(program)


def one(folder, pattern):
    found = list(folder.glob(pattern))
    if len(found) != 1:
        sys.exit(f"{folder} should have one {pattern}, but has {len(found)}")
    return found[0]


def sums_of(folder):
    lines = [f"{hashlib.sha256(path.read_bytes()).hexdigest()}  {path.name}" for path in sorted(folder.iterdir())]
    return "\n".join(lines) + "\n"


def main():
    if sys.argv[1] == "--notes":
        return print(notes(Path(sys.argv[2])))
    built, output = (Path(argument).resolve() for argument in sys.argv[1:3])
    name, number = branding("APP_NAME"), version()
    tag = os.environ.get("GITHUB_REF_NAME", "")
    if os.environ.get("GITHUB_REF_TYPE") == "tag" and tag != f"v{number}":
        sys.exit(f"The tag {tag} does not name version {number}")
    output.mkdir(parents=True)

    with tempfile.TemporaryDirectory() as folder:
        folder = Path(folder)
        certificate, password, key = folder / "certificate.p12", folder / "password", folder / "update.pem"
        certificate.write_bytes(base64.b64decode(os.environ["CERTIFICATE"]))
        password.write_text(os.environ["PASSWORD"].strip())
        key.write_text(os.environ["UPDATE_KEY"].strip() + "\n")

        package = folder / name
        shutil.copytree(built / "windows", package)
        sign(package / f"{name}.exe", certificate, password)
        subprocess.run([sys.executable, ROOT / "tools/make_installer.py", package, output], check=True)
        sign(one(output, "*-setup.exe"), certificate, password)
        shutil.make_archive(str(output / f"{name}-{number}-windows-x86_64"), "zip", folder, name)

        shutil.copy2(one(built / "linux", "*.deb"), output)
        shutil.copy2(one(built / "linux", "*.tar.gz"), output / f"{name}-{number}-linux-x86_64.tar.gz")
        # Whoever reads the notes about a crash needs those of the very same build.
        symbols = folder / "symbols"
        for part in sorted(built.glob("symbols-*")):
            shutil.copytree(part, symbols / part.name)
        if symbols.is_dir():
            shutil.make_archive(str(output / f"{name}-{number}-symbols"), "zip", symbols)
        if (built / "macos").is_dir():
            shutil.copy2(one(built / "macos", "*.dmg"), output / f"{name}-{number}-macos-arm64.dmg")

        release, checksum = ffmpeg()
        sources = output / f"ffmpeg-{release}.tar.xz"
        with urllib.request.urlopen(f"https://ffmpeg.org/releases/{sources.name}") as answer:
            sources.write_bytes(answer.read())
        if hashlib.sha256(sources.read_bytes()).hexdigest() != checksum:
            sys.exit("The sources of FFmpeg are not those that were built")

        sums, signature = output / "SHA256SUMS", output / "SHA256SUMS.sig"
        sums.write_text(sums_of(output))
        subprocess.run(["openssl", "pkeyutl", "-sign", "-rawin", "-inkey", key, "-in", sums, "-out", signature], check=True)
        # What is installed will ask the same question.
        public = subprocess.run(["openssl", "pkey", "-in", key, "-pubout", "-outform", "DER"], check=True, capture_output=True).stdout
        if public[-32:].hex() != (ROOT / "packaging/update.pub").read_text().strip():
            sys.exit("UPDATE_KEY does not belong to packaging/update.pub")
    for path in sorted(output.iterdir()):
        print(f"{path.stat().st_size / 1048576:6.1f} MB  {path.name}")


if __name__ == "__main__":
    main()
