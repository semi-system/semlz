#!/usr/bin/env bash
# Prepares WSL to build the Windows application. Run tools/setup-wsl.sh first.
# Uses the official Qt build for MinGW; its version must equal the host's Qt.
set -euo pipefail

tools="$HOME/build/semlz/tools"
version=$(qmake6 -query QT_VERSION)

missing=()
for package in python3-venv g++-mingw-w64-x86-64-posix; do
  dpkg-query -W -f='${Status}' "$package" 2>/dev/null | grep -q "install ok installed" || missing+=("$package")
done
if ((${#missing[@]})); then
  sudo DEBIAN_FRONTEND=noninteractive apt-get install -y -qq --no-install-recommends "${missing[@]}"
fi
rustup target add x86_64-pc-windows-gnu

if [[ ! -x $tools/venv/bin/aqt ]]; then
  python3 -m venv --clear "$tools/venv"
  "$tools/venv/bin/pip" install -q aqtinstall==3.3.0
fi
if [[ ! -f $tools/qt-win/$version/mingw_64/bin/Qt6Quick.dll ]]; then
  "$tools/venv/bin/aqt" install-qt windows desktop "$version" win64_mingw \
    -O "$tools/qt-win" --archives qtbase qtdeclarative MinGW
fi
du -sh "$tools/qt-win"
