"""Fails when a crate depends on something its layer must not know about."""

import json
import subprocess
import sys

LAYERS = {
    "im-model": 0, "im-crypto": 0, "im-webrtc": 0, "im-pdf": 0,
    "im-transport": 1, "im-store": 1, "im-codec": 1, "im-update": 1, "im-ocr": 1,
    "im-auth": 2, "im-chat": 2, "im-contacts": 2, "im-sync": 2, "im-media": 2, "im-call": 2,
    "im-engine": 3,
    "im-bridge": 4,
    "im-testserver": 4,
}
ALLOWED_WITHIN_LAYER = {("im-crypto", "im-model")}
# For tests. The bridge may have it as an option, which a build that ships leaves out.
TEST_ONLY = {"im-testserver"}
OPTIONAL_FOR_TESTS = {("im-bridge", "im-testserver")}
ONLY_FOR = {"cxx": "im-bridge", "cxx-qt": None, "cxx-qt-lib": None}


def violations(edges):
    problems = []
    for source, target in edges:
        edge = f"{source} -> {target}"
        if target in ONLY_FOR and source != ONLY_FOR[target]:
            problems.append(f"{edge}: {target} is not allowed here")
        if target in TEST_ONLY:
            problems.append(f"{edge}: {target} is only for tests")
        if source.startswith("im-") and source not in LAYERS:
            problems.append(f"{edge}: {source} has no layer in tools/check_deps.py")
        elif target.startswith("im-") and target not in LAYERS:
            problems.append(f"{edge}: {target} has no layer in tools/check_deps.py")
        elif target.startswith("im-") and (source, target) not in ALLOWED_WITHIN_LAYER:
            if LAYERS[target] >= LAYERS[source]:
                problems.append(f"{edge}: only lower layers may be used")
    return problems


def workspace_edges():
    output = subprocess.run(
        ["cargo", "metadata", "--format-version", "1", "--no-deps"],
        check=True, capture_output=True, text=True,
    ).stdout
    return [
        (package["name"], dependency["name"])
        for package in json.loads(output)["packages"]
        for dependency in package["dependencies"]
        if dependency["kind"] != "dev"
        and not (dependency["optional"]
                 and (package["name"], dependency["name"]) in OPTIONAL_FOR_TESTS)
    ]


if __name__ == "__main__":
    found = violations(workspace_edges())
    print("\n".join(found) or "dependency rules: ok")
    sys.exit(bool(found))
