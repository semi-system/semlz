#!/usr/bin/env bash
# Builds the few parts of FFmpeg that are needed, as shared libraries under the LGPL, once per system.
# Every build then uses the same ones. Prints the environment to use.
#
# For Windows on Windows, run it with the `bash` of MSYS2, in the environment of the Microsoft compiler.
set -euo pipefail
cd "$(dirname "$0")/.."

version=8.1.4
# Taken after its signature was checked against the release key FCF986EA15E6E293A5644F10B4322F04D67658D8.
sum=8155bdaf6640bfcec206d543a152832d1737a225eb64edf7d9e4f912f0f04bac
parts=(
  --disable-everything --disable-autodetect --disable-programs --disable-doc --disable-network
  --enable-avdevice --disable-avfilter --disable-debug
  --enable-shared --disable-static --enable-small
  --enable-demuxer=aac,mov,mp3,gif --enable-parser=aac,gif,h264,mpegaudio
  --enable-decoder=aac,bmp,h264,mp3,gif,mjpeg,rawvideo --enable-encoder=aac --enable-muxer=adts,ipod
)
# Where each system has its cameras, and what is on its screens. One part serves for both on macOS.
linux=(--enable-indev=v4l2,xcbgrab --enable-libxcb --enable-libxcb-shm --enable-libxcb-xfixes)
windows=(--enable-indev=dshow,gdigrab)
macos=(--enable-avfoundation --enable-indev=avfoundation)
# Another choice of parts is another build.
name=$version-$(printf '%s\n' "$sum" "${parts[@]}" "${linux[@]}" "${windows[@]}" "${macos[@]}" | cksum | cut -d' ' -f1)
base="${FFMPEG_BASE:-$HOME/build/semlz/tools/ffmpeg}/$name"
archive="$base/ffmpeg-$version.tar.xz"

fetch() {
  [[ -f $archive ]] && return
  mkdir -p "$base"
  curl -sSfL -o "$archive.part" "https://ffmpeg.org/releases/ffmpeg-$version.tar.xz"
  local found
  found=$(if command -v sha256sum >/dev/null; then sha256sum "$archive.part"; else shasum -a 256 "$archive.part"; fi)
  if [[ ${found%% *} != "$sum" ]]; then
    echo "$archive.part is not the release that was checked" >&2
    return 1
  fi
  mv "$archive.part" "$archive"
}

build() {
  local target=$1
  shift
  local out="$base/$target"
  if [[ ! -f $out/done ]]; then
    fetch
    local work="$base/work-$target"
    rm -rf "$work"
    mkdir -p "$work"
    tar -xJf "$archive" -C "$work" --strip-components=1
    (cd "$work" &&
      ./configure --prefix="$out" "${parts[@]}" "$@" &&
      make -s -j"$(getconf _NPROCESSORS_ONLN)" && make -s install) >"$base/$target.log" 2>&1 || {
      tail -n 30 "$base/$target.log" >&2
      return 1
    }
    cp "$work/COPYING.LGPLv2.1" "$out/"
    rm -rf "$work"
    touch "$out/done"
    echo "built $target" >&2
  fi
  command -v cygpath >/dev/null && out=$(cygpath -m "$out")
  local variable=$(tr a-z A-Z <<<"$target")
  echo "export FFMPEG_DIR_${variable//-/_}=$out"
}

case "$(uname -s)" in
Linux)
  build x86_64-unknown-linux-gnu "${linux[@]}"
  if command -v x86_64-w64-mingw32-gcc-posix >/dev/null; then
    build x86_64-pc-windows-gnu --enable-cross-compile --target-os=mingw32 --arch=x86_64 \
      --cross-prefix=x86_64-w64-mingw32- --cc=x86_64-w64-mingw32-gcc-posix --extra-ldflags=-static-libgcc \
      "${windows[@]}"
  fi
  ;;
Darwin) build aarch64-apple-darwin --install-name-dir=@rpath "${macos[@]}" ;;
*)
  # The compiler of Microsoft breaks down over tables with nothing in them. One small parser that nobody uses puts
  # something into that of libavformat/cbs.c, which writing MPEG-4 files brings along.
  build x86_64-pc-windows-msvc --toolchain=msvc --target-os=win64 --arch=x86_64 "${windows[@]}" --enable-parser=apv
  ;;
esac
