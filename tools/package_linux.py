"""Collects an application built on Linux and the Qt it needs in one folder that can be moved.

Usage: package_linux.py BUILD_FOLDER QT_FOLDER OUTPUT_FOLDER
"""

import json
import re
import shutil
import subprocess
import sys
from pathlib import Path

from check_package import unwanted
from linux_folders import LOADED, add_system, missing, point_to_folders
from make_installer import PAGE, version
from package_credits import FOLDER, leave_out, put_credits
from package_windows import branding
from qt_parts import is_unused

ROOT = Path(__file__).resolve().parent.parent
# Of the ways to show something: the two that desktops have, and one for tests without a display.
PLUGINS = ["platforms/libqxcb.so", "platforms/libqwayland.so", "platforms/libqoffscreen.so", "platforminputcontexts/*", "platformthemes/*",
           "imageformats/libqjpeg.so", "xcbglintegrations/*", "wayland-shell-integration/libxdg-shell.so", "wayland-decoration-client/*",
           "wayland-graphics-integration-client/libqt-plugin-wayland-egl.so", "wayland-graphics-integration-client/libdmabuf-server.so"]


def libraries(binary, inside):
    """The libraries a file loads that come from the given folder."""
    listing = subprocess.run(["ldd", binary], check=True, capture_output=True, text=True).stdout
    found = (Path(path) for path in re.findall(r"=> (/\S+)", listing))
    return [path for path in found if path.resolve().is_relative_to(inside)]


def main():
    build, qt, output = (Path(argument).resolve() for argument in sys.argv[1:4])
    name, identifier = branding("APP_NAME"), branding("APP_ID")
    folder = output / name
    # Every library has a folder of its own. Those of Qt look for each other in `../../lib` and the like.
    (folder / "qt/lib").mkdir(parents=True)
    (folder / "ffmpeg").mkdir()
    program = folder / identifier
    shutil.copy2(build / identifier, program)
    # The program that reads documents needs nothing but the C library.
    reader = folder / "pdf" / f"{identifier}-pdf"
    reader.parent.mkdir()
    shutil.copy2(build / reader.name, reader)

    scan = subprocess.run(
        [qt / "libexec/qmlimportscanner", "-rootPath", ROOT / "app/ui", "-importPath", qt / "qml"],
        check=True, capture_output=True, text=True).stdout
    modules = {Path(entry["path"]) for entry in json.loads(scan) if entry.get("path")}
    for module in sorted(path for path in modules if path.is_relative_to(qt / "qml") and not is_unused(path)):
        shutil.copytree(module, folder / "qt/qml" / module.relative_to(qt / "qml"), dirs_exist_ok=True,
                        ignore=lambda path, names: [n for n in names if (Path(path) / n).is_dir()])
    for pattern in PLUGINS:
        found = list((qt / "plugins").glob(pattern))
        if not found:
            sys.exit(f"Qt has no {pattern}")
        for plugin in found:
            target = folder / "qt/plugins" / plugin.relative_to(qt / "plugins")
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(plugin, target)
    for loaded in LOADED:
        shutil.copytree(build / loaded, folder / loaded, ignore=leave_out)

    ffmpeg = {path for path in libraries(build / identifier, Path("/")) if "/ffmpeg/" in str(path)}
    for library in ffmpeg:
        shutil.copy2(library, folder / "ffmpeg" / library.name)
    put_credits(folder / FOLDER)
    binaries = [build / identifier, *(qt / part.relative_to(folder / "qt") for part in (folder / "qt").rglob("*.so"))]
    for library in {path for binary in binaries for path in libraries(binary, qt)}:
        shutil.copy2(library, folder / "qt/lib" / library.name)

    for data in (folder / "qt/lib").glob("libicudata.so.*"):
        subprocess.run([sys.executable, ROOT / "tools/trim_icu.py", data], check=True)

    (folder / "qt.conf").write_text("[Paths]\nPrefix = qt\nPlugins = plugins\nQmlImports = qml\n")
    known = dict(re.findall(r"^\s+(\S+) \(libc6,x86-64[^)]*\) => (\S+)$",
                            subprocess.run(["/sbin/ldconfig", "-p"], check=True, capture_output=True, text=True).stdout, re.MULTILINE))
    add_system(folder, known.get)
    for part in [program, reader, *folder.rglob("*.so*")]:
        subprocess.run(["strip", "--strip-unneeded", part], check=True)
    point_to_folders(folder)
    if found := missing(folder):
        sys.exit("The package lacks " + "; ".join(found))

    if found := unwanted(folder):
        sys.exit("The package has what must not be in it: " + ", ".join(found))
    size = sum(path.stat().st_size for path in folder.rglob("*") if path.is_file())
    print(f"{size / 1048576:.0f} MB in {folder}")
    # An archive keeps the permission to run, which a plain folder loses on its way through CI.
    shutil.make_archive(str(output / f"{name}-linux-x86_64"), "gztar", output, name)
    make_deb(folder, output, name, identifier)
    shutil.rmtree(folder)


# What Debian and Ubuntu bring along. Both names of libraries that were renamed are fine.
DEPENDS = ("libstdc++6, libasound2t64 | libasound2, libdbus-1-3, libegl1, libfontconfig1, libfreetype6, libgl1, "
           "libglib2.0-0t64 | libglib2.0-0, libx11-xcb1, xkb-data")


def oldest_libc(folder):
    """The first version of the C library that has everything the files ask for."""
    asked = {(2, 28)}
    for path in [folder / branding("APP_ID"), folder / "pdf" / f"{branding('APP_ID')}-pdf", *folder.rglob("*.so*")]:
        symbols = subprocess.run(["objdump", "-T", path], check=True, capture_output=True, text=True).stdout
        asked |= {(int(major), int(minor)) for major, minor in re.findall(r"GLIBC_(\d+)\.(\d+)", symbols)}
    return "{}.{}".format(*max(asked))


def make_deb(folder, output, name, identifier):
    """A package for Debian, Ubuntu and what comes from them."""
    root = output / "deb"
    home = root / "opt" / identifier
    home.parent.mkdir(parents=True)
    shutil.copytree(folder, home, symlinks=True)
    (root / "usr/bin").mkdir(parents=True)
    (root / "usr/bin" / identifier).symlink_to(f"/opt/{identifier}/{identifier}")
    icons = root / "usr/share/icons/hicolor/256x256/apps"
    icons.mkdir(parents=True)
    shutil.copy2(ROOT / "packaging/icon.png", icons / f"{identifier}.png")
    entries = root / "usr/share/applications"
    entries.mkdir(parents=True)
    entry = (ROOT / "packaging/linux.desktop.in").read_text(encoding="utf-8")
    (entries / f"{identifier}.desktop").write_text(
        entry.replace("@NAME@", name).replace("@ID@", identifier), encoding="utf-8")
    about = root / "usr/share/doc" / identifier
    about.mkdir(parents=True)
    shutil.copy2(ROOT / "LICENSE", about / "copyright")
    size = sum(path.stat().st_size for path in root.rglob("*") if path.is_file() and not path.is_symlink())
    control = root / "DEBIAN"
    control.mkdir()
    (control / "control").write_text(
        f"Package: {identifier}\nVersion: {version()}\nArchitecture: amd64\nSection: net\nPriority: optional\n"
        f"Maintainer: {branding('APP_PUBLISHER')} <noreply@{identifier}.invalid>\nHomepage: {PAGE}\nInstalled-Size: {size // 1024}\nDepends: libc6 (>= {oldest_libc(home)}), {DEPENDS}\n"
        "Description: An unofficial messenger for Zalo accounts\n Not affiliated with or endorsed by VNG or Zalo.\n",
        encoding="utf-8")
    for path in root.rglob("*"):  # Folders on other systems' disks lose these.
        if not path.is_symlink():
            path.chmod(0o755 if path.is_dir() or path.name in (identifier, f"{identifier}-pdf") or ".so" in path.name else 0o644)
    target = output / f"{identifier}_{version()}_amd64.deb"
    subprocess.run(["dpkg-deb", "--root-owner-group", "-Zxz", "--build", root, target], check=True, stdout=subprocess.DEVNULL)
    shutil.rmtree(root)
    print(f"{target.stat().st_size / 1048576:.0f} MB in {target}")


if __name__ == "__main__":
    main()
