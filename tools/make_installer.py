"""Makes the installer for Windows with NSIS, on Linux or Windows.

Usage: make_installer.py PACKAGE_FOLDER OUTPUT_FOLDER, where the first holds the application as package_windows.py or
package_native.py leaves it.
"""

import re
import shutil
import subprocess
import sys
from pathlib import Path

from package_windows import branding

ROOT = Path(__file__).resolve().parent.parent
PAGE = "https://github.com/semi-system/semlz"


def version():
    text = (ROOT / "CMakeLists.txt").read_text(encoding="utf-8")
    return re.search(r"project\(\S+ VERSION (\d+\.\d+\.\d+)", text).group(1)


def main():
    source, output = (Path(argument).resolve() for argument in sys.argv[1:3])
    output.mkdir(parents=True, exist_ok=True)
    name = branding("APP_NAME")
    target = output / f"{name}-{version()}-windows-x86_64-setup.exe"
    size = sum(path.stat().st_size for path in source.rglob("*") if path.is_file())
    values = {
        "NAME": name, "ID": branding("APP_ID"), "PUBLISHER": branding("APP_PUBLISHER"), "VERSION": version(), "SOURCE": source, "TARGET": target,
        "ICON": ROOT / "packaging/icon.ico", "PAGE": PAGE, "SIZE_KB": size // 1024,
    }
    program = shutil.which("makensis") or r"C:\Program Files (x86)\NSIS\makensis.exe"
    subprocess.run([program, "-V2", "-WX", *(f"-D{key}={value}" for key, value in values.items()),
                    ROOT / "packaging/windows.nsi"], check=True)
    print(f"{target}: {target.stat().st_size / 1048576:.0f} MB")


if __name__ == "__main__":
    main()
