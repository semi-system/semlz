"""Collects who has made what the application consists of, for the page with credits.

    python3 tools/credits.py          writes app/credits/credits.json
    python3 tools/credits.py check    fails if that is old

`app/credits/parts.json` names the large parts by hand, with their licences beside it. The packages of Rust are found by
asking cargo: everything that gets into the application on any of the three systems, with the text of its licence as it
came with it.
"""

import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
FOLDER = ROOT / "app/credits"
TARGETS = ("x86_64-unknown-linux-gnu", "x86_64-pc-windows-msvc", "aarch64-apple-darwin")
# `im-webrtc` is a library of its own, which the application loads during calls, and `im-pdf` a program that it starts.
ROOTS = ("im-bridge", "im-webrtc", "im-pdf")
# Packages that belong to something whose licence is here already.
BELONG = {"sonora": "webrtc", "alloc": "alloc-stdlib"}
LICENCE = re.compile(r"^(licen[cs]e|copying|notice|unlicense|copyright)", re.IGNORECASE)


def packages(target):
    command = ["cargo", "metadata", "--locked", "--format-version", "1", "--filter-platform", target]
    data = json.loads(subprocess.run(command, cwd=ROOT, check=True, capture_output=True, encoding="utf-8").stdout)
    known = {package["id"]: package for package in data["packages"]}
    nodes = {node["id"]: node for node in data["resolve"]["nodes"]}
    waiting = [id for id, package in known.items() if package["name"] in ROOTS and package["source"] is None]
    found = set()
    while waiting:
        id = waiting.pop()
        if id in found:
            continue
        found.add(id)
        # What only builds or tests it does not get into it.
        waiting += [dep["pkg"] for dep in nodes[id]["deps"] if any(kind["kind"] is None for kind in dep["dep_kinds"])]
    return [known[id] for id in found if known[id]["source"]]


def text_of(package):
    folder = Path(package["manifest_path"]).parent
    files = sorted(path for path in folder.iterdir() if path.is_file() and LICENCE.match(path.name))
    # Where one may choose, the shorter one is enough.
    if re.search(r"\bOR\b|/", package["license"] or ""):
        for short in ("mit", "zlib", "isc"):
            chosen = [path for path in files if short in path.name.lower()]
            if chosen:
                files = chosen
                break
    # Fonts and tables that came from elsewhere have one of their own.
    files += sorted(path for path in (folder / "assets").glob("*") if LICENCE.match(path.name))
    texts = [path.read_text(encoding="utf-8", errors="replace").replace("\r\n", "\n").strip() for path in files]
    return "\n\n".join(text for text in texts if text)


def collect():
    texts, places = [], {}

    def place(text):
        if text not in places:
            places[text] = len(texts)
            texts.append(text)
        return places[text]

    libraries = []
    for part in json.loads((FOLDER / "parts.json").read_text(encoding="utf-8")):
        text = "\n\n".join((ROOT / name).read_text(encoding="utf-8").strip() for name in part.pop("texts"))
        libraries.append({**part, "text": place(text)})
    crates = {(package["name"], package["version"]): package for target in TARGETS for package in packages(target)}
    for (name, version), package in sorted(crates.items(), key=lambda entry: (entry[0][0].lower(), entry[0][1])):
        text = text_of(package)
        if not text:
            # Some only name their licence.
            authors = ", ".join(re.sub(r"\s*<[^>]*>", "", author) for author in package["authors"])
            usual = "mit" if "MIT" in (package["license"] or "") else "apache-2.0" if "Apache-2.0" in (package["license"] or "") else None
            whole = BELONG.get(name.split("-")[0])
            if not whole and not usual:
                sys.exit(f"{name} is under {package['license']}, but its text is nowhere")
            text = (FOLDER / f"texts/{whole or usual}.txt").read_text(encoding="utf-8").strip()
            if not whole:
                text = f"Copyright (c) {authors or 'the authors of ' + name}\n\n{text}"
        libraries.append({"name": name, "version": version, "licence": package["license"] or "", "text": place(text),
                          "url": package["repository"] or f"https://crates.io/crates/{name}"})
    return {"libraries": libraries, "texts": texts}


if __name__ == "__main__":
    made = json.dumps(collect(), ensure_ascii=False, indent=1) + "\n"
    file = FOLDER / "credits.json"
    if sys.argv[1:] == ["check"]:
        if not file.exists() or file.read_text(encoding="utf-8") != made:
            sys.exit("app/credits/credits.json is old: run tools/credits.py")
        print("credits: ok")
    else:
        file.write_text(made, encoding="utf-8", newline="\n")
        print(f"{made.count(chr(34) + 'name' + chr(34))} libraries, {len(made) // 1024} KB")
