"""Every library of the Linux package has a folder of its own, and the package needs nothing that a desktop may lack.

`qt/lib`, `ffmpeg`, `opus`, `webrtc` and `ocr` hold what their names say, and `system` holds small libraries that some systems have and others
do not. What stays outside belongs to the drivers and to the desktop, where another copy would do harm.
"""

import os
import re
import subprocess
from pathlib import Path

FOLDERS = ["qt/lib", "ffmpeg", "system"]  # Where files look for what they need. The others are loaded by the application itself.
LOADED = ["opus", "webrtc", "ocr"]
# On every desktop: the C library, drivers for graphics and sound, the display itself, and fonts. The runtime of C++ is among them because
# the drivers need the system's own, which may be newer.
OF_DESKTOP = re.compile(
    r"(ld-linux-x86-64|libc|libm|libdl|libpthread|librt|libresolv|libstdc\+\+|libgcc_s|"
    r"libGL|libEGL|libgbm|libdrm|libX11|libX11-xcb|libxcb|libxcb-glx|libwayland-(client|cursor|egl)|"
    r"libasound|libfontconfig|libfreetype|libz|libglib-2\.0|libgthread-2\.0|libdbus-1)\.so\.\d+")
# Parts of Qt that only work where GTK is, and are left alone where it is not.
OPTIONAL = re.compile(r"libqgtk3\.so")


def needed(path):
    """The names of the libraries that a file asks for when it is loaded."""
    listing = subprocess.run(["objdump", "-p", path], check=True, capture_output=True, text=True).stdout
    return re.findall(r"NEEDED\s+(\S+)", listing)


def binaries(package):
    for path in sorted(package.rglob("*")):
        if path.is_file() and not path.is_symlink():
            with path.open("rb") as file:
                if file.read(4) == b"\x7fELF":
                    yield path


def missing(package):
    """Libraries that something in the package asks for and that neither it nor a desktop has."""
    asked = {}
    for path in binaries(package):
        for name in needed(path):
            here = any((package / folder / name).exists() for folder in FOLDERS)
            if not here and not OF_DESKTOP.fullmatch(name) and not OPTIONAL.fullmatch(path.name):
                asked.setdefault(name, path.relative_to(package))
    return [f"{name}, for {path}" for name, path in sorted(asked.items())]


def point_to_folders(package):
    """Tells every file in which folders its libraries are, as seen from itself."""
    for path in binaries(package):
        folders = [folder for folder in FOLDERS if any((package / folder / name).exists() for name in needed(path))]
        places = ["$ORIGIN/" + os.path.relpath(package / folder, path.parent) for folder in folders]
        change = ["--set-rpath", ":".join(places)] if places else ["--remove-rpath"]
        subprocess.run(["patchelf", *change, path], check=True)


def add_system(package, find):
    """Takes along what is missing, and what that needs in turn. `find` tells where this computer has a library."""
    folder = package / "system"
    folder.mkdir(exist_ok=True)
    while names := {entry.split(",")[0] for entry in missing(package)}:
        sources = {name: find(name) for name in sorted(names)}
        if absent := [name for name, source in sources.items() if not source]:
            raise FileNotFoundError(f"This computer lacks what the package has to take along: {', '.join(absent)}")
        for name, source in sources.items():
            (folder / name).write_bytes(Path(source).read_bytes())
            (folder / name).chmod(0o755)
