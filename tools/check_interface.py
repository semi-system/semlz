"""Checks app/ui for what works while it is interpreted, but not once it is compiled."""

import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
# Such as `contacts.revision;` alone on a line, to be told when it changes. The compiler leaves out what has no effect, and
# with it the reason to look again. It has to be part of an expression, such as `contacts.revision >= 0 && …`.
ONLY_NAMED = re.compile(r"^\s*(?!return\b|break\b|continue\b|debugger\b)[A-Za-z_][\w.?\[\]]*;\s*(//.*)?$")


def problems_in(name, source):
    return [f"{name}:{number}: `{line.strip()}` has no effect once it is compiled"
            for number, line in enumerate(source.splitlines(), 1) if ONLY_NAMED.match(line)]


def main():
    problems = []
    for file in sorted(ROOT.glob("app/ui/*.qml")):
        problems += problems_in(file.relative_to(ROOT).as_posix(), file.read_text(encoding="utf-8"))
    print("\n".join(problems) or "interface: ok")
    return bool(problems)


if __name__ == "__main__":
    sys.exit(main())
