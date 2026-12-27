"""Keeps `contract/`, the record of what is exchanged with the service.

Usage: contract.py check                 is it complete, up to date and free of personal data
       contract.py index                 writes the list in contract/README.md
       contract.py take FOLDER [--ours]  takes over recordings, made with the feature `record`.
                                         With --ours only the requests, for recordings of tests.
"""

import datetime
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CONTRACT = ROOT / "contract"
BEGIN, END = "<!-- index -->", "<!-- end of index -->"
ORDER = ["what", "seen", "code", "request", "sent", "response", "received", "errors", "notes"]
URL_HOSTS = re.compile(r"(?:https?|wss?)://([^/\"\\ ]+)")
OWN_HOSTS = re.compile(r"example\.com$|x\.(zalo\.me|zaloapp\.com|zdn\.vn|zadn\.vn|dlfl\.vn)$")


def merged(first, second):
    """Both together. What the first one says wins, unless it says nothing."""
    if isinstance(first, dict) and isinstance(second, dict):
        return first | {key: merged(first.get(key), value) for key, value in second.items()}
    if first in (None, "", [], {}):
        return second
    return first


def ordered(entry):
    return {key: entry[key] for key in ORDER if key in entry}


def place_of(name, recording):
    """Where a recording belongs, and the names of its two parts there."""
    if match := re.fullmatch(r"socket\.(\d+)-(\d+)(\.sent)?", name):
        place = CONTRACT / "socket" / f"{int(match[1]):04}-{match[2]}.json"
        return place, ("sent", None) if match[3] else (None, "received")
    service = recording["request"].get("service", "auth")
    return CONTRACT / "http" / service / f"{name.removeprefix('api.')}.json", ("request", "response")


def take(folder, ours):
    for file in sorted(Path(folder).rglob("*.json")):
        recording = json.loads(file.read_text(encoding="utf-8"))
        place, (asked, answered) = place_of(file.stem, recording)
        # Some addresses are written without the first stroke.
        if "path" in recording["request"]:
            recording["request"]["path"] = "/" + recording["request"]["path"].lstrip("/")
        entry = json.loads(place.read_text(encoding="utf-8")) if place.exists() else {"what": "", "seen": None}
        # Real answers are never mixed with invented ones.
        if ours and entry["seen"]:
            continue
        if asked:
            entry[asked] = merged(entry.get(asked), recording["request"])
        else:
            entry["request"] = recording["request"]
        if not ours:
            if answered and "response" in recording:
                entry[answered] = merged(entry.get(answered), recording["response"])
                entry["seen"] = datetime.date.today().isoformat()
            known = {str(code): "" for code in recording.get("errors", [])}
            if known:
                entry["errors"] = known | entry.get("errors", {})
        write(place, entry)


def write(place, entry):
    place.parent.mkdir(parents=True, exist_ok=True)
    text = json.dumps(ordered(entry), ensure_ascii=False, indent=2)
    place.write_text(text + "\n", encoding="utf-8", newline="\n")


def paths_in_code(root=ROOT):
    """Every address in the core, with the files it is written in."""
    found = {}
    for file in sorted(root.glob("crates/*/src/**/*.rs")):
        if "im-testserver" in file.parts:
            continue
        for path in re.findall(r'"/?(api/[\w./-]+)"', file.read_text(encoding="utf-8")):
            name = file.relative_to(root).as_posix()
            if name not in found.setdefault("/" + path, []):
                found["/" + path].append(name)
    return found


def entries(contract=CONTRACT):
    return {file: json.loads(file.read_text(encoding="utf-8")) for file in sorted(contract.rglob("*.json"))}


def index(all_entries, code, contract=CONTRACT):
    lines = [BEGIN]
    group = None
    for file, entry in all_entries.items():
        place = file.relative_to(contract)
        if place.parent != group:
            group = place.parent
            title = "WebSocket frames" if group.name == "socket" else f"HTTP, service `{group.name}`"
            lines += ["", f"### {title}", "", "| Sample | What for | Seen for real | Code |", "|---|---|---|---|"]
        request = entry.get("request", {})
        name = place.stem if group.name == "socket" else f"{request['method']} {request['path']}"
        used = entry.get("code") or code.get(request.get("path"), [])
        used = ", ".join(f"[{Path(path).name}](../{path})" for path in used) or "not used yet"
        lines.append(f"| [{name}]({place.as_posix()}) | {entry['what']} | {entry['seen'] or 'no'} | {used} |")
    return "\n".join([*lines, "", END])


def personal(text):
    """Whatever does not look as if it came out of the recorder."""
    found = [n for n in re.findall(r"(?<![\w-])\d{5,}(?!\w)", text) if not re.fullmatch(r"1700000\d{3,}|10*\d{1,3}", n)]
    found += [host for host in URL_HOSTS.findall(text) if not OWN_HOSTS.search(host)]
    return found


def problems(all_entries, code, readme, contract=CONTRACT):
    known = {entry.get("request", {}).get("path") for entry in all_entries.values()}
    for path in sorted(set(code) - known):
        yield f"{path} is used in {code[path][0]} but not described"
    for file, entry in all_entries.items():
        name = file.relative_to(contract).as_posix()
        if not entry.get("what"):
            yield f"{name} does not say what it is for"
        if unknown := set(entry) - set(ORDER):
            yield f"{name} has unknown parts: {sorted(unknown)}"
        samples = {key: value for key, value in entry.items() if key not in ("seen", "notes", "what", "errors")}
        if found := personal(json.dumps(samples, ensure_ascii=False)):
            yield f"{name} may hold personal data: {found[:3]}"
    if index(all_entries, code, contract) not in readme:
        yield "the list in README.md is old: run tools/contract.py index"


def main(arguments):
    readme = CONTRACT / "README.md"
    if arguments[:1] == ["take"]:
        take(arguments[1], "--ours" in arguments)
    elif arguments == ["index"]:
        text = readme.read_text(encoding="utf-8")
        before, after = text.split(BEGIN)[0], text.split(END)[1]
        text = before + index(entries(), paths_in_code()) + after
        readme.write_text(text, encoding="utf-8", newline="\n")
    elif arguments == ["check"]:
        found = list(problems(entries(), paths_in_code(), readme.read_text(encoding="utf-8")))
        print("\n".join(found) or "contract: ok")
        return bool(found)
    else:
        print(__doc__)
        return True
    return False


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
