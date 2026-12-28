"""Checks the files in app/languages and that every text of the interface comes from them."""

import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
FILES = "app/languages"
SOURCES = ("app/ui/*.qml", "app/ui/*.js", "app/models/*.cpp", "app/models/*.h", "app/platform/*.cpp", "app/main.cpp")
KEY = re.compile(r"[a-z][A-Za-z]*(\.[A-Za-z]+)+")
LITERAL = re.compile(r'"((?:[^"\\\n]|\\.)*)"')
VIETNAMESE = re.compile("[À-ỹĐđ]")
# Properties that show a text. Names of keys, units and formats are the same everywhere.
SHOWN = re.compile(r"\b(?:text|title|detail|message|hint|placeholder|placeholderText|ToolTip\.text|Accessible\.name): *(.*)")
SAME = {"Enter", "Ctrl + Enter", "A", "HH:mm"}


def values(text):
    return set(re.findall(r"\{(\w+)\}", text))


def check_files(languages):
    """`languages` maps codes to what their files hold."""
    problems = []
    base = languages["en"]["texts"]
    for code, language in languages.items():
        if language.get("code") != code or not language.get("name"):
            problems.append(f"{code}: `code` has to be the name of the file, and `name` is needed")
        texts = language["texts"]
        problems += [f"{code}: {key} is missing" for key in base if key not in texts]
        problems += [f"{code}: {key} is not in en" for key in texts if key not in base]
        for key in base.keys() & texts.keys():
            if not texts[key].strip() or "<" in texts[key]:
                problems.append(f"{code}: {key} is empty or has marks in it")
            if values(texts[key]) != values(base[key]):
                problems.append(f"{code}: {key} has other values in braces than en")
    problems += [f"en: {key} has no `.other`" for key in base if key.endswith(".one") and key[:-3] + "other" not in base]
    return problems


def check_sources(sources, keys):
    """`sources` maps names to texts of files."""
    problems = []
    used = set()
    known = keys | {re.sub(r"\.(one|other)$", "", key) for key in keys}
    roots = {key.split(".")[0] for key in keys}
    for name, source in sources.items():
        for number, line in enumerate(source.splitlines(), 1):
            code = re.sub(r"(^|\s)//.*", "", line)
            literals = LITERAL.findall(code)
            for literal in literals:
                if literal in known:
                    used.add(literal)
                elif literal.endswith(".") and any(key.startswith(literal) for key in keys):
                    used |= {key for key in keys if key.startswith(literal)}
                elif KEY.fullmatch(literal) and literal.split(".")[0] in roots and re.search(r"\b(Words\.of|words)\(", code):
                    problems.append(f"{name}:{number}: there is no text {literal}")
                if len(VIETNAMESE.findall(literal)) > 0 and literal != "đ":
                    problems.append(f"{name}:{number}: a text that is not in {FILES}: {literal}")
            shown = SHOWN.search(code) if name.endswith(".qml") else None
            if shown and "Words.of" not in shown[1]:
                for literal in LITERAL.findall(shown[1]):
                    if re.search("^[^#]*[A-Za-z]{2}", literal) and literal not in SAME and not KEY.fullmatch(literal):
                        problems.append(f"{name}:{number}: a text that is not in {FILES}: {literal}")
    for key in sorted(keys):
        if key not in used and re.sub(r"\.(one|other)$", "", key) not in used:
            problems.append(f"en: nothing uses {key}")
    return problems


def main():
    languages = {}
    for file in sorted((ROOT / FILES).glob("*.json")):
        languages[file.stem] = json.loads(file.read_text(encoding="utf-8"))
    sources = {}
    for pattern in SOURCES:
        for file in sorted(ROOT.glob(pattern)):
            sources[file.relative_to(ROOT).as_posix()] = file.read_text(encoding="utf-8")
    problems = check_files(languages) + check_sources(sources, set(languages["en"]["texts"]))
    print("\n".join(problems) or "languages: ok")
    return bool(problems)


if __name__ == "__main__":
    sys.exit(main())
