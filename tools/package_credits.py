"""Puts everything about who has made what into one folder of a package, so that the folders of the libraries hold only them.

It has the same as the page with credits in the application, see tools/credits.py.
"""

import json
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
FOLDER = "credits"
# Comes with the libraries from where they were built, and is here under a name of its own.
LEFT_OUT = re.compile(r"^(COPYING|LICEN[CS]E|NOTICE)", re.IGNORECASE)


def leave_out(_, names):
    """For `shutil.copytree`."""
    return [name for name in names if LEFT_OUT.match(name)]


def put_credits(folder):
    folder.mkdir(parents=True)
    (folder / "LICENSE.txt").write_text((ROOT / "LICENSE").read_text(encoding="utf-8"), encoding="utf-8")
    (folder / "NOTICE.txt").write_text((ROOT / "NOTICE").read_text(encoding="utf-8"), encoding="utf-8")
    credits = json.loads((ROOT / "app/credits/credits.json").read_text(encoding="utf-8"))
    large = len(json.loads((ROOT / "app/credits/parts.json").read_text(encoding="utf-8")))
    texts = credits["texts"]
    head = lambda one: f"{one['name']} {one['version']}\n{one['licence']}\n{one['url']}\n"
    for one in credits["libraries"][:large]:
        name = re.sub(r"[^\w.-]+", "-", one["name"]).strip("-")
        (folder / f"{name}.txt").write_text(f"{head(one)}\n\n{texts[one['text']]}\n", encoding="utf-8")
    # The small ones share their licences, so that each text stands there only once.
    by_text = {}
    for one in credits["libraries"][large:]:
        by_text.setdefault(one["text"], []).append(one)
    line = "\n" + "-" * 80 + "\n\n"
    parts = ["\n".join(map(head, ones)) + "\n" + texts[text] + "\n" for text, ones in by_text.items()]
    (folder / "Rust-packages.txt").write_text(line.join(parts), encoding="utf-8")
