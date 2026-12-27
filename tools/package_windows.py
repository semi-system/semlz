"""Collects the cross-built Windows application and the parts of Qt it needs in one folder.

Usage: package_windows.py [FOLDER], where FOLDER is another place than build/windows, for example
because the application there is running.
"""

import json
import re
import shutil
import subprocess
import sys
from pathlib import Path

from check_package import embedded_browsers
from qt_parts import is_unused

ROOT = Path(__file__).resolve().parent.parent
HOME = Path.home() / "build/semlz"
PLUGINS = ["platforms/qwindows.dll"]
LICENCE = "COPYING.LGPLv2.1"  # Of FFmpeg.
SKIPPED = {".qmltypes", ".debug", ".prl"}


def branding(name):
    text = (ROOT / "branding.cmake").read_text()
    return re.search(rf'set\({name} "(.+?)"\)', text).group(1)


def imported_dlls(path):
    output = subprocess.run(["x86_64-w64-mingw32-objdump", "-p", path],
                            check=True, capture_output=True, text=True).stdout
    return re.findall(r"DLL Name: (\S+)", output)


def compiler_runtime(name):
    """The compiler's own copy, or None. Newer than the one shipped with Qt, which lacks symbols."""
    found = subprocess.run(["x86_64-w64-mingw32-g++-posix", f"-print-file-name={name}"],
                           check=True, capture_output=True, text=True).stdout.strip()
    return Path(found) if Path(found).is_absolute() else None


def qml_modules(qt):
    output = subprocess.run(
        ["/usr/lib/qt6/libexec/qmlimportscanner", "-rootPath", ROOT / "app/ui",
         "-importPath", qt / "qml"],
        check=True, capture_output=True, text=True).stdout
    # Scripts of our own are listed as well.
    return {Path(entry["path"]) for entry in json.loads(output)
            if entry.get("path") and entry["type"] == "module"}


def copy_module(source, target):
    """One module only: folders below it are separate modules, listed on their own."""
    target.mkdir(parents=True, exist_ok=True)
    for file in source.iterdir():
        if file.is_file() and file.suffix not in SKIPPED:
            shutil.copy2(file, target / file.name)


def main():
    qt = next((HOME / "tools/qt-win").glob("*/mingw_64"))
    place = Path(sys.argv[1]).resolve() if len(sys.argv) > 1 else ROOT / "build/windows"
    package = place / branding("APP_NAME")
    if package.exists():
        shutil.rmtree(package)
    package.mkdir(parents=True)

    program = package / f"{branding('APP_NAME')}.exe"
    shutil.copy2(HOME / "cmake/windows" / f"{branding('APP_ID')}.exe", program)
    subprocess.run(["x86_64-w64-mingw32-strip", program], check=True)
    for plugin in PLUGINS:
        target = package / "plugins" / plugin
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(qt / "plugins" / plugin, target)
    for module in qml_modules(qt):
        if is_unused(module):
            continue
        copy_module(module, package / "qml" / module.relative_to(qt / "qml"))
    shutil.copy2(HOME / "cmake/windows" / LICENCE, package)
    (package / "qt.conf").write_text("[Paths]\nPrefix = .\nPlugins = plugins\nQmlImports = qml\n")

    waiting = [path for path in package.rglob("*") if path.suffix in {".dll", ".exe"}]
    while waiting:
        for name in imported_dlls(waiting.pop()):
            target = package / name
            source = compiler_runtime(name) if name.startswith("lib") else qt / "bin" / name
            if not source or not source.exists():
                source = HOME / "cmake/windows" / name  # FFmpeg, which the build has put there.
            if source and source.exists() and not target.exists():  # The rest belongs to Windows.
                shutil.copy2(source, target)
                subprocess.run(["x86_64-w64-mingw32-strip", "--strip-unneeded", target], check=True)
                waiting.append(target)

    if found := embedded_browsers(package):
        sys.exit("The package contains an embedded browser: " + ", ".join(found))
    size = sum(path.stat().st_size for path in package.rglob("*") if path.is_file())
    print(f"{package}: {size / 1048576:.0f} MB")


if __name__ == "__main__":
    sys.exit(main())
