"""Fails when a packaged application contains an embedded browser, or OpenH264.

Cisco pays for the patents on H.264 only if its file reaches the computer of the person by itself, so the application fetches
it when it is needed. See `packaging/openh264.json`.
"""

import re
import sys
from pathlib import Path

FORBIDDEN = re.compile(r"webengine|webkit|webview|libcef|chrome_elf|electron|openh264", re.IGNORECASE)


def unwanted(folder):
    files = [path.relative_to(folder) for path in Path(folder).rglob("*") if path.is_file()]
    if not files:
        raise ValueError(f"{folder} has no files, nothing was checked")
    # Its licence may be there, and has to.
    return [str(path) for path in files if path.suffix != ".txt" and FORBIDDEN.search(str(path))]


if __name__ == "__main__":
    found = unwanted(Path(sys.argv[1]))
    print("\n".join(found) or "nothing that must not be there")
    sys.exit(bool(found))
