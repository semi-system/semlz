"""Puts measurements together for the website: collect.py FOLDER OUTPUT

FOLDER has the results of `Semlz.exe --bench` as in-<display>-<run>.json, and those of outside.ps1 as <program>-<round>.json. Of every figure
the median is kept, with the lowest and the highest one, and all runs beside them.
"""

import json
import statistics
import sys
from pathlib import Path


def summed(runs):
    figures = {}
    for name in runs[0]:
        values = [run[name] for run in runs]
        if isinstance(values[0], dict):
            figures[name] = summed(values)
        else:
            figures[name] = {"median": round(statistics.median(values), 2), "lowest": round(min(values), 2), "highest": round(max(values), 2)}
    return figures


def read(file):
    return json.loads(file.read_text(encoding="utf-8-sig"))


def collect(folder):
    inside = {}
    for file in sorted(folder.glob("in-*-*.json")):
        inside.setdefault(file.stem.split("-")[1], []).append(read(file))
    outside = {}
    for file in sorted(folder.glob("*.json")):
        if not file.stem.startswith("in-"):
            measured = read(file)
            known = outside.setdefault(file.stem.split("-")[0].lower(), {**measured, "runs": []})
            known["runs"] += measured["runs"]
    for measured in outside.values():
        measured["figures"] = summed(measured["runs"])
    return {
        "inside": {f"hz{round(runs[0]['display_hz'])}": {"figures": summed(runs), "runs": runs} for runs in inside.values()},
        "outside": outside,
    }


if __name__ == "__main__":
    Path(sys.argv[2]).write_text(json.dumps(collect(Path(sys.argv[1])), indent=1) + "\n", encoding="utf-8")
