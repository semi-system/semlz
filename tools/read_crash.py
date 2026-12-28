"""Tells functions and lines of the addresses in the notes about a crash.

Usage: read_crash.py NOTES SYMBOLS_FOLDER...

NOTES is crash.txt, or a saved log that ends with it. The folders hold what a release calls `symbols`, unpacked, and for Qt the
libraries with their .pdb files, from `aqt install-qt windows desktop VERSION win64_msvc2022_64 -m debug_info`. Needs
llvm-symbolizer.
"""

import re
import subprocess
import sys
from pathlib import Path

FRAME = re.compile(r"^  (\S+)\+0x([0-9a-f]+)$")


def frames(notes):
    """Each line of the notes, with the file and the address if it has them."""
    for line in notes.splitlines():
        found = FRAME.match(line)
        yield (line, found[1], int(found[2], 16)) if found else (line, None, 0)


def file_for(module, folders):
    """What knows the most about it: symbols that were put aside, or else the file itself with its .pdb beside it."""
    for name in (module + ".debug", module):
        for folder in folders:
            for path in sorted(folder.rglob("*")):
                if path.name.lower() == name.lower():
                    return path
    return None


def name_of(path, address):
    command = ["llvm-symbolizer", "--relative-address", "--demangle", "--inlining", "--basenames", f"--obj={path}", hex(address)]
    answer = subprocess.run(command, capture_output=True, text=True, check=True).stdout.split("\n")
    pairs = [(answer[n], answer[n + 1]) for n in range(0, len(answer) - 1, 2) if answer[n]]
    return [f"{function}  {place}" for function, place in pairs if function != "??"]


def main():
    notes, folders = Path(sys.argv[1]).read_text(encoding="utf-8", errors="replace"), [Path(folder) for folder in sys.argv[2:]]
    first = True
    for line, module, address in frames(notes):
        print(line)
        if not module:
            first = True
            continue
        if path := file_for(module, folders):
            # All but the first are where it goes on afterwards, which can be the next line already.
            for found in name_of(path, address if first else address - 1):
                print("      " + found)
        first = False


if __name__ == "__main__":
    main()
