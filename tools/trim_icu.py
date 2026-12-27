"""Replaces the data of ICU, 31 MB for all languages of the world, with the little that Qt asks for.

Usage: trim_icu.py LIBRARY, a libicudata.so.N.M, which is changed in place. Needs icupkg (icu-devtools), readelf and gcc.
Qt compares texts and names time zones with it. Dates, numbers and plurals come from Qt itself, and Qt reads and writes UTF-8 without
ICU; converters for other encodings are left out.
"""

import re
import subprocess
import sys
import tempfile
from pathlib import Path

LANGUAGES = "root|en|vi|pool|res_index"
KEPT = re.compile(rf"""
    ({LANGUAGES})\.res | coll/({LANGUAGES})\.res | coll/ucadata\.icu | zone/({LANGUAGES}|tzdbNames)\.res
    | (zoneinfo64|timezoneTypes|metaZones|windowsZones|supplementalData|keyTypeData|likelySubtags|numberingSystems)\.res
    | cnvalias\.icu | nfkc?(_cf)?\.nrm | uprops\.icu | ulayout\.icu
""", re.VERBOSE)


def names(listing):
    return [line.strip() for line in listing.splitlines() if line.strip()]


def unneeded(entries):
    return [entry for entry in entries if not KEPT.fullmatch(entry)]


def data_of(library):
    """The archive inside, with the name of its symbol."""
    sections = subprocess.run(["readelf", "-SW", library], check=True, capture_output=True, text=True).stdout
    place = re.search(r"\.rodata\s+PROGBITS\s+(\w+)\s+(\w+)\s+(\w+)", sections)
    offset, size = int(place[2], 16), int(place[3], 16)
    symbols = subprocess.run(["readelf", "-W", "--dyn-syms", library], check=True, capture_output=True, text=True).stdout
    return library.read_bytes()[offset:offset + size], re.search(r"icudt\d+_dat", symbols)[0]


def main():
    library = Path(sys.argv[1]).resolve()
    archive, symbol = data_of(library)
    soname = re.match(r"libicudata\.so\.\d+", library.name)[0]
    with tempfile.TemporaryDirectory() as folder:
        folder = Path(folder)
        data = folder / f"{symbol.removesuffix('_dat')}l.dat"
        data.write_bytes(archive)
        listing = subprocess.run(["icupkg", "-l", data], check=True, capture_output=True, text=True).stdout
        (folder / "remove.txt").write_text("\n".join(unneeded(names(listing))) + "\n")
        subprocess.run(["icupkg", "-r", folder / "remove.txt", data], check=True)
        source = folder / "data.S"
        source.write_text(f'.section .rodata\n.balign 16\n.globl {symbol}\n.type {symbol}, @object\n{symbol}:\n.incbin "{data}"\n'
                          f".size {symbol}, .-{symbol}\n.section .note.GNU-stack,\"\",@progbits\n")
        library.chmod(0o755)
        subprocess.run(["gcc", "-shared", "-nostdlib", f"-Wl,-soname,{soname}", "-o", library, source], check=True)


if __name__ == "__main__":
    main()
