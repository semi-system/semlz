"""Collects an application built on Windows or macOS and the Qt it needs in one folder.

Usage: package_native.py BUILD_FOLDER QT_FOLDER OUTPUT_FOLDER
"""

import shutil
import subprocess
import sys
from pathlib import Path

from check_package import embedded_browsers
from package_windows import branding
from qt_parts import is_unused

ROOT = Path(__file__).resolve().parent.parent


def main():
    build, qt, output = (Path(argument).resolve() for argument in sys.argv[1:4])
    output.mkdir(parents=True)
    name, identifier = branding("APP_NAME"), branding("APP_ID")
    if sys.platform == "win32":
        program = output / f"{name}.exe"
        shutil.copy2(build / f"{identifier}.exe", program)
        subprocess.run(
            [qt / "bin/windeployqt.exe", "--release", "--no-translations", "--no-system-d3d-compiler",
             "--no-opengl-sw", "--compiler-runtime", "--qmldir", ROOT / "app/ui", program],
            check=True)
        for part in sorted(output.rglob("*"), reverse=True):
            if is_unused(part.relative_to(output)):
                shutil.rmtree(part) if part.is_dir() else part.unlink()
    else:
        bundle = output / f"{name}.app"
        shutil.copytree(build / f"{identifier}.app", bundle, symlinks=True)
        # Signs without an identity: enough to run on the machine it was built for testing on.
        subprocess.run(
            [qt / "bin/macdeployqt", bundle, f"-qmldir={ROOT / 'app/ui'}", "-codesign=-", "-dmg"],
            check=True)
        shutil.rmtree(bundle)  # The disk image contains it, with its links intact.

    if found := embedded_browsers(output):
        sys.exit("The package contains an embedded browser: " + ", ".join(found))
    size = sum(path.stat().st_size for path in output.rglob("*") if path.is_file())
    print(f"{size / 1048576:.0f} MB in {output}")


if __name__ == "__main__":
    main()
