"""Collects an application built on Windows or macOS and the Qt it needs in one folder.

Usage: package_native.py BUILD_FOLDER QT_FOLDER OUTPUT_FOLDER
"""

import shutil
import subprocess
import sys
from pathlib import Path

from check_package import unwanted
from package_credits import FOLDER, put_credits
from package_windows import Native, branding, collect
from windows_folders import LOADED

ROOT = Path(__file__).resolve().parent.parent


def main():
    build, qt, output = (Path(argument).resolve() for argument in sys.argv[1:4])
    if sys.platform == "win32":
        return collect(Native(build, qt), output)
    output.mkdir(parents=True)
    name, identifier = branding("APP_NAME"), branding("APP_ID")
    bundle = output / f"{name}.app"
    shutil.copytree(build / f"{identifier}.app", bundle, symlinks=True)
    put_credits(bundle / "Contents/Resources" / FOLDER)
    shutil.copy2(build / f"{identifier}-pdf", bundle / "Contents/MacOS")  # The program that reads documents.
    # Those that are loaded when somebody needs them. Frameworks may only hold what can be signed.
    (bundle / "Contents/Frameworks").mkdir(exist_ok=True)
    for name_of in LOADED:
        shutil.copy2(build / name_of / f"lib{name_of}.dylib", bundle / "Contents/Frameworks")
    (bundle / "Contents/Resources/ocr").mkdir()
    for knowledge in (build / "ocr").glob("*.traineddata"):
        shutil.copy2(knowledge, bundle / "Contents/Resources/ocr")
    # Signs without an identity: enough to run on the machine it was built for testing on.
    subprocess.run(
        [qt / "bin/macdeployqt", bundle, f"-qmldir={ROOT / 'app/ui'}", "-codesign=-", "-dmg"],
        check=True)
    if not list(bundle.glob("Contents/Frameworks/libavcodec*")):
        sys.exit("FFmpeg is missing in the package")
    shutil.rmtree(bundle)  # The disk image contains it, with its links intact.

    if found := unwanted(output):
        sys.exit("The package has what must not be in it: " + ", ".join(found))
    size = sum(path.stat().st_size for path in output.rglob("*") if path.is_file())
    print(f"{size / 1048576:.0f} MB in {output}")


if __name__ == "__main__":
    main()
