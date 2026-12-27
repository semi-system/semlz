"""Makes packaging/icon.{png,ico,icns} from the drawing in app/platform/AppIcon.cpp.

Usage: make_icons.py BUILD_FOLDER, after `cmake --build BUILD_FOLDER --target make_icons`. Only needed when the drawing changes.
"""

import os
import struct
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
# Kinds of entries that hold a PNG, by its size.
ICNS = {16: b"icp4", 32: b"icp5", 64: b"icp6", 128: b"ic07", 256: b"ic08", 512: b"ic09"}


def ico(pictures):
    """Every size as PNG, which Windows reads since Vista."""
    sizes = [size for size in sorted(pictures) if size <= 256]
    place = 6 + 16 * len(sizes)
    head, body = struct.pack("<HHH", 0, 1, len(sizes)), b""
    for size in sizes:
        data = pictures[size]
        head += struct.pack("<BBBBHHII", size % 256, size % 256, 0, 0, 1, 32, len(data), place + len(body))
        body += data
    return head + body


def icns(pictures):
    entries = b"".join(kind + struct.pack(">I", len(pictures[size]) + 8) + pictures[size] for size, kind in ICNS.items())
    return b"icns" + struct.pack(">I", len(entries) + 8) + entries


def main():
    program = Path(sys.argv[1]).resolve() / "make_icons"
    with tempfile.TemporaryDirectory() as folder:
        subprocess.run([program, folder], check=True, env={**os.environ, "QT_QPA_PLATFORM": "offscreen"})
        pictures = {int(file.stem): file.read_bytes() for file in Path(folder).glob("*.png")}
    target = ROOT / "packaging"
    (target / "icon.png").write_bytes(pictures[256])
    (target / "icon.ico").write_bytes(ico(pictures))
    (target / "icon.icns").write_bytes(icns(pictures))


if __name__ == "__main__":
    main()
