"""Collects the application for Windows and what it needs in one folder: the program, and every library in a folder of its own.

Usage: package_windows.py [FOLDER]                         what was cross-built here, into another place than build/windows
       package_windows.py BUILD_FOLDER QT_FOLDER FOLDER     on Windows, what the Microsoft compiler has built
"""

import json
import os
import re
import shutil
import subprocess
import sys
from pathlib import Path

from check_package import unwanted
from package_credits import FOLDER, leave_out, put_credits
from qt_parts import is_unused
from windows_folders import LOADED, OF_WINDOWS, describe, folder_of, imports, missing

ROOT = Path(__file__).resolve().parent.parent
HOME = Path.home() / "build/semlz"
# JPEG is for pictures of people and groups. All others are read without Qt.
PLUGINS = ["platforms/qwindows.dll", "imageformats/qjpeg.dll"]
SKIPPED = {".qmltypes", ".debug", ".prl", ".pdb"}


def branding(name):
    text = (ROOT / "branding.cmake").read_text()
    return re.search(rf'set\({name} "(.+?)"\)', text).group(1)


class CrossBuilt:
    """By the GNU compiler, on Linux."""

    build = HOME / "cmake/windows"
    scanner = "/usr/lib/qt6/libexec/qmlimportscanner"

    def __init__(self):
        self.qt = next((HOME / "tools/qt-win").glob("*/mingw_64"))

    def runtime(self, name):
        """The compiler's own copy, or None. Newer than the one shipped with Qt, which lacks symbols."""
        if not name.startswith("lib"):
            return None
        found = subprocess.run(["x86_64-w64-mingw32-g++-posix", f"-print-file-name={name}"],
                               check=True, capture_output=True, text=True).stdout.strip()
        return Path(found) if Path(found).is_absolute() else None

    def strip(self, path):
        only_names = [] if path.suffix == ".exe" else ["--strip-unneeded"]
        subprocess.run(["x86_64-w64-mingw32-strip", *only_names, path], check=True)


class Native:
    """By the Microsoft compiler, whose environment is set."""

    def __init__(self, build, qt):
        self.build, self.qt = build, qt
        self.scanner = qt / "bin/qmlimportscanner.exe"
        self.redist = next(Path(os.environ["VCToolsRedistDir"]).glob("x64/Microsoft.VC*.CRT"))

    def runtime(self, name):
        found = self.redist / name.lower()
        return found if found.exists() else None

    def strip(self, path):
        pass  # What is for finding errors is in files of its own.


def qml_modules(tools):
    output = subprocess.run([tools.scanner, "-rootPath", ROOT / "app/ui", "-importPath", tools.qt / "qml"],
                            check=True, capture_output=True, text=True).stdout
    # Scripts of our own are listed as well.
    return {Path(entry["path"]) for entry in json.loads(output) if entry.get("path") and entry["type"] == "module"}


def is_for_debugging(file):
    """Qt for the Microsoft compiler has some libraries twice, as in `Qt6Core.dll` and `Qt6Cored.dll`."""
    return file.name.endswith("d.dll") and file.with_name(file.name.removesuffix("d.dll") + ".dll").exists()


def copy_module(source, target):
    """One module only: folders below it are separate modules, listed on their own."""
    target.mkdir(parents=True, exist_ok=True)
    for file in source.iterdir():
        if file.is_file() and file.suffix not in SKIPPED and not is_for_debugging(file):
            shutil.copy2(file, target / file.name)


def collect(tools, package):
    if package.exists():
        shutil.rmtree(package)
    package.mkdir(parents=True)
    program = package / f"{branding('APP_NAME')}.exe"
    shutil.copy2(tools.build / f"{branding('APP_ID')}.exe", program)
    tools.strip(program)
    # The program that reads documents. It finds what it needs beside it, and must not find anything else.
    reader = package / "pdf" / f"{branding('APP_ID')}-pdf.exe"
    reader.parent.mkdir()
    shutil.copy2(tools.build / reader.name, reader)
    tools.strip(reader)
    for name in imports(reader):
        if not OF_WINDOWS.fullmatch(name):
            shutil.copy2(tools.runtime(name) or tools.build / name, reader.parent / name)
    for plugin in PLUGINS:
        target = package / "qt/plugins" / plugin
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(tools.qt / "plugins" / plugin, target)
    for module in qml_modules(tools):
        if not is_unused(module):
            copy_module(module, package / "qt/qml" / module.relative_to(tools.qt / "qml"))
    (package / "qt.conf").write_text("[Paths]\nPrefix = qt\nPlugins = plugins\nQmlImports = qml\n")

    for folder in LOADED:
        shutil.copytree(tools.build / folder, package / folder, ignore=leave_out)
        for library in (package / folder).glob("*.dll"):
            tools.strip(library)

    waiting = [path for path in package.rglob("*") if path.suffix in {".dll", ".exe"}]
    while waiting:
        for name in imports(waiting.pop()):
            if OF_WINDOWS.fullmatch(name):
                continue
            target = package / folder_of(name) / name
            # FFmpeg is where the build has put it.
            places = [tools.runtime(name), tools.qt / "bin" / name, tools.build / name]
            source = next((place for place in places if place and place.exists()), None)
            if source and not target.exists():
                target.parent.mkdir(exist_ok=True)
                shutil.copy2(source, target)
                tools.strip(target)
                waiting.append(target)
    put_credits(package / FOLDER)
    describe(package)

    if found := missing(package):
        sys.exit("The package lacks " + "; ".join(found))
    if found := unwanted(package):
        sys.exit("The package has what must not be in it: " + ", ".join(found))
    size = sum(path.stat().st_size for path in package.rglob("*") if path.is_file())
    print(f"{package}: {size / 1048576:.0f} MB")


def main():
    if len(sys.argv) == 4:
        build, qt, package = (Path(argument).resolve() for argument in sys.argv[1:])
        collect(Native(build, qt), package)
    else:
        place = Path(sys.argv[1]).resolve() if len(sys.argv) > 1 else ROOT / "build/windows"
        collect(CrossBuilt(), place / branding("APP_NAME"))


if __name__ == "__main__":
    sys.exit(main())
