#!/usr/bin/env bash
# Builds the part of OpenSSL that SQLCipher needs, once per system, from the sources that Cargo
# has already downloaded. Every build then shares it instead of compiling its own copy.
# Prints the environment to use.
set -euo pipefail
cd "$(dirname "$0")/.."

base="$HOME/build/semlz/tools/openssl"
source=$(cargo metadata --format-version 1 --locked | python3 -c '
import json, pathlib, sys
for package in json.load(sys.stdin)["packages"]:
    if package["name"] == "openssl-src":
        print(pathlib.Path(package["manifest_path"]).parent / "openssl", package["version"])')
read -r folder version <<<"$source"

build() {
  local target=$1 configure=$2 prefix=$3
  local out="$base/$version/$target"
  if [[ ! -f $out/lib/libcrypto.a ]]; then
    local work="$HOME/build/semlz/openssl-work/$target"
    mkdir -p "$work"
    cp -r "$folder/." "$work"  # It cannot be built outside its own folder.
    (cd "$work" &&
      ./Configure "$configure" ${prefix:+--cross-compile-prefix="$prefix"} --prefix="$out" --libdir=lib \
        no-shared no-module no-tests no-apps no-docs no-comp no-zlib no-legacy no-engine &&
      make -s -j"$(nproc)" build_libs && make -s install_dev && make -s clean) >"$base-$target.log" 2>&1
    echo "built $target" >&2
  fi
  local name=${target^^}
  echo "export ${name//-/_}_OPENSSL_DIR=$out"
}

mkdir -p "$base"
build x86_64-unknown-linux-gnu linux-x86_64 ""
if command -v x86_64-w64-mingw32-gcc-posix >/dev/null; then
  build x86_64-pc-windows-gnu mingw64 x86_64-w64-mingw32-
fi
echo "export OPENSSL_NO_VENDOR=1 OPENSSL_STATIC=1"
