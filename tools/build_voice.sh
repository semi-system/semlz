#!/usr/bin/env bash
# Builds the two libraries that only calls need, once per system: `opus` from its official sources, and `webrtc`,
# which is `crates/im-webrtc`. Both are dynamic, have a plain interface for C, and need nothing but the system.
# Every build then uses the same ones. Prints the environment to use.
set -euo pipefail
cd "$(dirname "$0")/.."

version=1.6.1
# As https://opus-codec.org/downloads states it.
sum=6ffcb593207be92584df15b32466ed64bbec99109f007c82205f0194572411a1
# What only guards against faults of the compiler's own would need another library on Windows.
options=(
  -DCMAKE_BUILD_TYPE=Release -DBUILD_SHARED_LIBS=ON -DOPUS_BUILD_SHARED_LIBRARY=ON -DOPUS_BUILD_TESTING=OFF
  -DOPUS_BUILD_PROGRAMS=OFF -DOPUS_INSTALL_PKG_CONFIG_MODULE=OFF -DOPUS_INSTALL_CMAKE_CONFIG_MODULE=OFF
  -DOPUS_STACK_PROTECTOR=OFF -DOPUS_FORTIFY_SOURCE=OFF -DOPUS_STATIC_RUNTIME=ON
)
# Other sources are another build.
name=$version-$( (printf '%s\n' "$sum" "${options[@]}"; tr -d '\r' <"$0"; cat crates/im-webrtc/Cargo.toml crates/im-webrtc/src/*.rs;
  grep -A 2 -E '^name = "sonora' Cargo.lock) | cksum | cut -d' ' -f1)
base="${VOICE_BASE:-$HOME/build/semlz/tools/voice}/$name"

fetch() {
  [[ -d $base/opus-$version ]] && return
  mkdir -p "$base"
  curl -sSfL -o "$base/opus.tar.gz" "https://downloads.xiph.org/releases/opus/opus-$version.tar.gz"
  local found
  found=$(if command -v sha256sum >/dev/null; then sha256sum <"$base/opus.tar.gz"; else shasum -a 256 <"$base/opus.tar.gz"; fi)
  if [[ ${found%% *} != "$sum" ]]; then
    echo "$base/opus.tar.gz is not the official release" >&2
    return 1
  fi
  tar -xzf "$base/opus.tar.gz" -C "$base"
}

# build TARGET FILE_OF_OPUS OPUS WEBRTC FLAGS_FOR_RUST [OPTIONS_FOR_CMAKE...]
build() {
  local target=$1 built=$2 opus=$3 webrtc=$4 flags=$5
  shift 5
  local out="$base/$target"
  if [[ ! -f $out/done ]]; then
    fetch
    mkdir -p "$out/opus" "$out/webrtc"
    {
      cmake -S "$base/opus-$version" -B "$base/work-$target" -G Ninja "${options[@]}" "$@" &&
        cmake --build "$base/work-$target" &&
        cp "$base/work-$target/$built" "$out/opus/$opus" &&
        cp "$base/opus-$version/COPYING" "$out/opus/COPYING" &&
        env -u CARGO_ENCODED_RUSTFLAGS RUSTFLAGS="$flags" CARGO_TARGET_DIR="$base/cargo-$target" \
          cargo build --release --locked -p im-webrtc --target "$target" &&
        cp "$base/cargo-$target/$target/release/$webrtc" "$out/webrtc/$webrtc" &&
        cp crates/im-webrtc/COPYING "$out/webrtc/COPYING"
    } >"$base/$target.log" 2>&1 || {
      tail -n 30 "$base/$target.log" >&2
      return 1
    }
    rm -rf "$base/work-$target" "$base/cargo-$target"
    touch "$out/done"
    echo "built $target" >&2
  fi
  command -v cygpath >/dev/null && out=$(cygpath -m "$out")
  local variable=$(tr a-z A-Z <<<"$target")
  echo "export VOICE_DIR_${variable//-/_}=$out"
}

case "$(uname -s)" in
Linux)
  build x86_64-unknown-linux-gnu "libopus.so" libopus.so libwebrtc.so "-C link-arg=-Wl,--exclude-libs,ALL"
  if command -v x86_64-w64-mingw32-gcc-posix >/dev/null; then
    export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc-posix
    build x86_64-pc-windows-gnu "libopus.dll" opus.dll webrtc.dll "-C link-arg=-static-libgcc" \
      -DCMAKE_SYSTEM_NAME=Windows -DCMAKE_SYSTEM_PROCESSOR=x86_64 -DCMAKE_C_COMPILER=x86_64-w64-mingw32-gcc-posix \
      -DCMAKE_RC_COMPILER=x86_64-w64-mingw32-windres -DCMAKE_SHARED_LINKER_FLAGS=-static-libgcc
  fi
  ;;
Darwin) build aarch64-apple-darwin "libopus.dylib" libopus.dylib libwebrtc.dylib "" -DCMAKE_INSTALL_NAME_DIR=@rpath ;;
*) build x86_64-pc-windows-msvc "opus.dll" opus.dll webrtc.dll "-C target-feature=+crt-static" ;;
esac
