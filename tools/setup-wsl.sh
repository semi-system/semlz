#!/usr/bin/env bash
# Installs the Linux build dependencies on Ubuntu 26.04. Safe to run repeatedly.
set -euo pipefail

packages=(
  cmake ninja-build pkg-config patchelf libasound2-dev
  qt6-base-dev qt6-base-private-dev qt6-declarative-dev qt6-declarative-dev-tools
  qml6-module-qtquick-dialogs qml6-module-qtquick-shapes
  qml6-module-qtquick qml6-module-qtquick-controls
  qml6-module-qtquick-layouts qml6-module-qtquick-window
  qml6-module-qtqml-workerscript qml6-module-qtquick-templates
  qt6-wayland fcitx5-frontend-qt6
  libxcb-shm0-dev libxcb-xfixes0-dev
  xvfb xauth fonts-noto-core fonts-noto-color-emoji
)

missing=()
for package in "${packages[@]}"; do
  dpkg-query -W -f='${Status}' "$package" 2>/dev/null | grep -q "install ok installed" || missing+=("$package")
done

if ((${#missing[@]})); then
  echo "Installing: ${missing[*]}"
  sudo apt-get update -qq
  sudo DEBIAN_FRONTEND=noninteractive apt-get install -y -qq --no-install-recommends "${missing[@]}"
fi

cmake --version | head -n 1
qmake6 -query QT_VERSION
df -h --output=avail "$HOME" | tail -n 1
