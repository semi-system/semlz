"""Every library of the Windows package has a folder of its own, as in `qt/Qt6Core.dll`.

Windows only looks beside a program for its libraries, unless the program names folders in its manifest and each of them says what it
holds ("private assemblies"). `packaging/windows.manifest.in` names them, and this writes what they hold.
"""

import re
import struct
from pathlib import Path

# The application loads these itself, from their folders: two for calls, and one that reads the text in pictures.
LOADED = ["opus", "webrtc", "ocr"]

ROOT = Path(__file__).resolve().parent.parent
# The first one that fits. What is left over is the runtime of the compiler.
FOLDERS = [("qt", re.compile(r"qt6", re.IGNORECASE)), ("ffmpeg", re.compile(r"(av|sw)[a-z]+-\d+", re.IGNORECASE)), ("runtime", re.compile(""))]
# What every Windows 10 has.
OF_WINDOWS = re.compile(
    r"(api-ms-win-|ext-ms-).*|(advapi32|authz|avrt|bcrypt|bcryptprimitives|combase|comctl32|comdlg32|crypt32|cryptbase|d3d1[12]|d3d9|dcomp|"
    r"dnsapi|dwmapi|dwrite|dxgi|gdi32|icuuc|imm32|iphlpapi|kernel32|mmdevapi|mpr|msvcrt|ncrypt|netapi32|ntdll|ole32|oleaut32|opengl32|powrprof|"
    r"mscms|propsys|rpcrt4|secur32|setupapi|shcore|shell32|shlwapi|synchronization|ucrtbase|user32|userenv|uxtheme|version|wer|wevtapi|winhttp|winmm|winspool|"
    r"ws2_32|wtsapi32|uiautomationcore|d2d1|normaliz)\.(dll|drv)", re.IGNORECASE)


def folder_of(name):
    return next(folder for folder, names in FOLDERS if names.match(name))


def imports(path):
    """The names of the libraries that a program or a library asks for when it is loaded."""
    data = Path(path).read_bytes()
    header, = struct.unpack_from("<I", data, 0x3C)
    if data[:2] != b"MZ" or data[header:header + 4] != b"PE\0\0":
        raise ValueError(f"{path} is no program for Windows")
    sections, = struct.unpack_from("<H", data, header + 6)
    optional, = struct.unpack_from("<H", data, header + 20)
    start = header + 24
    if struct.unpack_from("<H", data, start)[0] != 0x20B:
        raise ValueError(f"{path} is not for 64 bits")

    def place(address):
        for number in range(sections):
            size, base, stored, offset = struct.unpack_from("<4I", data, start + optional + 40 * number + 8)
            if base <= address < base + max(size, stored):
                return address - base + offset
        raise ValueError(f"{path} is damaged")

    table, = struct.unpack_from("<I", data, start + 112 + 8)
    names = []
    entry = place(table) if table else 0
    while table:
        name, = struct.unpack_from("<I", data, entry + 12)
        if not name:
            break
        at = place(name)
        names.append(data[at:data.index(b"\0", at)].decode("ascii"))
        entry += 20
    return names


def named_in_manifest():
    """The folders that the program will look for. If one is missing, it does not even start."""
    text = (ROOT / "packaging/windows.manifest.in").read_text(encoding="utf-8")
    return re.findall(r'name="([a-z]+)" version="1\.0\.0\.0"', text)


def describe(package):
    """Writes into each folder what it holds."""
    for folder in named_in_manifest():
        names = sorted(path.name for path in (package / folder).glob("*.dll"))
        if not names:
            raise ValueError(f"{package / folder} has no libraries")
        files = "".join(f'  <file name="{name}"/>\n' for name in names)
        (package / folder / f"{folder}.manifest").write_text(
            '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">\n'
            f'  <assemblyIdentity type="win32" name="{folder}" version="1.0.0.0" processorArchitecture="amd64"/>\n{files}</assembly>\n',
            encoding="utf-8")


def missing(package):
    """Libraries that something in the package asks for and that neither it nor Windows has."""
    here = {path.name.lower() for folder in named_in_manifest() for path in (package / folder).glob("*.dll")}
    asked = {}
    for path in package.rglob("*"):
        if path.suffix.lower() in {".dll", ".exe"}:
            for name in imports(path):
                if name.lower() not in here and not OF_WINDOWS.fullmatch(name):
                    asked.setdefault(name, path.relative_to(package))
    return [f"{name}, for {path}" for name, path in sorted(asked.items())]
