"""Collects an application built on Linux and the Qt it needs in one folder that can be moved.

Usage: package_linux.py BUILD_FOLDER QT_FOLDER OUTPUT_FOLDER
"""

import json
import re
import shutil
import subprocess
import sys
from pathlib import Path

from check_package import embedded_browsers
from package_windows import LICENCE, branding
from qt_parts import is_unused

ROOT = Path(__file__).resolve().parent.parent
PLUGINS = ["platforms", "platforminputcontexts", "platformthemes", "imageformats", "iconengines",
           "xcbglintegrations", "egldeviceintegrations", "wayland-shell-integration",
           "wayland-decoration-client", "wayland-graphics-integration-client"]


def libraries(binary, inside):
    """The libraries a file loads that come from the given folder."""
    listing = subprocess.run(["ldd", binary], check=True, capture_output=True, text=True).stdout
    found = (Path(path) for path in re.findall(r"=> (/\S+)", listing))
    return [path for path in found if path.resolve().is_relative_to(inside)]


def main():
    build, qt, output = (Path(argument).resolve() for argument in sys.argv[1:4])
    name, identifier = branding("APP_NAME"), branding("APP_ID")
    folder = output / name
    (folder / "lib").mkdir(parents=True)
    program = folder / identifier
    shutil.copy2(build / identifier, program)

    scan = subprocess.run(
        [qt / "libexec/qmlimportscanner", "-rootPath", ROOT / "app/ui", "-importPath", qt / "qml"],
        check=True, capture_output=True, text=True).stdout
    modules = {Path(entry["path"]) for entry in json.loads(scan) if entry.get("path")}
    for module in sorted(path for path in modules if path.is_relative_to(qt / "qml") and not is_unused(path)):
        shutil.copytree(module, folder / "qml" / module.relative_to(qt / "qml"), dirs_exist_ok=True,
                        ignore=lambda path, names: [n for n in names if (Path(path) / n).is_dir()])
    for plugin in PLUGINS:
        if (qt / "plugins" / plugin).is_dir():
            shutil.copytree(qt / "plugins" / plugin, folder / "plugins" / plugin)

    ffmpeg = {path for path in libraries(build / identifier, Path("/")) if "/ffmpeg/" in str(path)}
    for library in ffmpeg:
        shutil.copy2(library, folder / "lib" / library.name)
    shutil.copy2(build / LICENCE, folder)
    binaries = [build / identifier, *(qt / part.relative_to(folder) for part in folder.rglob("*.so"))]
    for library in {path for binary in binaries for path in libraries(binary, qt)}:
        shutil.copy2(library, folder / "lib" / library.name)

    (folder / "qt.conf").write_text("[Paths]\nPrefix = .\nPlugins = plugins\nQmlImports = qml\n")
    subprocess.run(["patchelf", "--set-rpath", "$ORIGIN/lib", program], check=True)
    for part in [program, *folder.rglob("*.so*")]:
        subprocess.run(["strip", "--strip-unneeded", part], check=True)

    if found := embedded_browsers(folder):
        sys.exit("The package contains an embedded browser: " + ", ".join(found))
    size = sum(path.stat().st_size for path in folder.rglob("*") if path.is_file())
    print(f"{size / 1048576:.0f} MB in {folder}")
    # An archive keeps the permission to run, which a plain folder loses on its way through CI.
    shutil.make_archive(str(output / f"{name}-linux-x86_64"), "gztar", output, name)
    shutil.rmtree(folder)


if __name__ == "__main__":
    main()
