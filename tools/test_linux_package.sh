#!/usr/bin/env bash
# Starts the packed application on other systems than the one it was built on. They only have what every desktop
# has: a display, drivers for it, fonts and sound. Needs Docker.
# Usage: test_linux_package.sh ARCHIVE.tar.gz [IMAGE...]
set -euo pipefail
archive=$(realpath "$1")
shift
[[ $# -gt 0 ]] || set -- ubuntu:22.04 debian:12 fedora:latest archlinux:latest
folder=$(mktemp -d)
trap 'rm -rf "$folder"' EXIT
tar -xzf "$archive" -C "$folder"
chmod -R a+rX "$folder"

failed=0
for image in "$@"; do
  case $image in
  ubuntu* | debian*) install='apt-get update -qq && apt-get install -y -qq --no-install-recommends xvfb libgl1 libegl1 libx11-xcb1 libglib2.0-0 libfontconfig1 libdbus-1-3 "libasound2*" xkb-data fonts-dejavu-core' ;;
  fedora*) install='dnf install -y -q xorg-x11-server-Xvfb mesa-libGL mesa-libEGL libX11-xcb glib2 fontconfig dbus-libs alsa-lib xkeyboard-config dejavu-sans-fonts' ;;
  arch*) install='pacman -Syu --noconfirm --quiet xorg-server-xvfb mesa libglvnd libx11 glib2 fontconfig dbus alsa-lib xkeyboard-config ttf-dejavu' ;;
  *) echo "What does a desktop consist of in $image?" >&2 && exit 1 ;;
  esac
  # Nobody has added anything for us, and the package lies in a folder that it has never seen.
  if docker run --rm -v "$folder:/some where:ro" "$image" sh -c "($install) >/tmp/log 2>&1 || { tail -5 /tmp/log; exit 1; }
      Xvfb :7 -screen 0 1280x800x24 >/dev/null 2>&1 & sleep 2
      export DISPLAY=:7 QT_QPA_PLATFORM=xcb QT_FORCE_STDERR_LOGGING=1 HOME=/tmp/home LC_ALL=C.UTF-8
      mkdir -p /tmp/home && timeout 60 '/some where/'*/semlz --demo 50,200 --data /tmp/data --screenshot /tmp/started.png 2>&1 | tail -20
      test -s /tmp/started.png"; then
    echo "ok      $image"
  else
    echo "FAILED  $image"
    failed=1
  fi
done
exit $failed
