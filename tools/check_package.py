"""Fails when a packaged application contains an embedded browser."""

import re
import sys
from pathlib import Path

BROWSER = re.compile(r"webengine|webkit|webview|libcef|chrome_elf|electron", re.IGNORECASE)


def embedded_browsers(folder):
    files = [path.relative_to(folder) for path in Path(folder).rglob("*") if path.is_file()]
    if not files:
        raise ValueError(f"{folder} has no files, nothing was checked")
    return [str(path) for path in files if BROWSER.search(str(path))]


if __name__ == "__main__":
    found = embedded_browsers(Path(sys.argv[1]))
    print("\n".join(found) or "no embedded browser")
    sys.exit(bool(found))
