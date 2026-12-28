"""Fetches Cisco's own builds of OpenH264, for tests only, and checks them against `packaging/openh264.json`.

They must never get into a package: Cisco pays for the patents on H.264 only if its file reaches the computer of the
person by itself. The application does the same as this when somebody switches the camera on.

    python3 tools/fetch_openh264.py          prints the environment to use, for this system (and Windows, in WSL)
    python3 tools/fetch_openh264.py --all    looks whether all of them are still there and unchanged
"""

import bz2
import hashlib
import json
import os
import platform
import shutil
import sys
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
LIST = json.loads((ROOT / "packaging/openh264.json").read_text(encoding="utf-8"))
BASE = Path(os.environ.get("OPENH264_BASE") or Path.home() / "build/semlz/tools/openh264")


def wanted():
    system = {"Linux": "x86_64-linux", "Darwin": "aarch64-macos", "Windows": "x86_64-windows"}[platform.system()]
    crosses = system == "x86_64-linux" and shutil.which("x86_64-w64-mingw32-gcc-posix")
    return [system, "x86_64-windows"] if crosses else [system]


def is_right(path, entry):
    return path.is_file() and hashlib.sha256(path.read_bytes()).hexdigest() == entry["sha256"]


def fetch(target):
    entry = LIST["files"][target]
    path = BASE / LIST["version"] / entry["name"]
    if not is_right(path, entry):
        with urllib.request.urlopen(LIST["from"] + entry["name"] + ".bz2", timeout=60) as answer:
            data = bz2.decompress(answer.read(8 << 20))
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)
        if len(data) != entry["size"] or not is_right(path, entry):
            path.unlink()
            sys.exit(f"{entry['name']} is not the file that was checked")
        print(f"fetched {entry['name']}", file=sys.stderr)
    return path


if __name__ == "__main__":
    if sys.argv[1:] == ["--all"]:
        for target in LIST["files"]:
            fetch(target)
        print("OpenH264: ok")
    else:
        for target in wanted():
            print(f"export OPENH264_{target.upper().replace('-', '_')}={fetch(target).as_posix()}")
