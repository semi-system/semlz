#!/usr/bin/env bash
# Runs every automatic check, independent ones side by side. Exit status 0 means all passed.
set -uo pipefail
cd "$(dirname "$0")/.."
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$HOME/build/semlz/cargo}"
# Everything is built from scratch or from the cache here; the extra files would fill the disk.
export CARGO_INCREMENTAL=0
eval "$(bash tools/build_openssl.sh)"
eval "$(bash tools/build_ffmpeg.sh)"
eval "$(bash tools/build_voice.sh)"
eval "$(bash tools/build_ocr.sh)"
eval "$(python3 tools/fetch_openh264.py)"
logs=$(mktemp -d)
trap 'rm -rf "$logs"' EXIT

rust() {
  cargo fmt --check &&
    cargo clippy -q --workspace --all-targets --all-features --locked -- -D warnings &&
    cargo test -q --workspace --locked &&
    cargo test -q -p im-pdf --all-features --locked
}
rules() { python3 tools/check_deps.py && python3 tools/contract.py check && python3 tools/languages.py && python3 tools/check_interface.py && python3 tools/credits.py check && python3 -m unittest discover -s tools && python3 -m unittest discover -s bench; }
cpp() { cmake --preset "$1" && cmake --build --preset "$1" && ctest --preset "$1"; }

declare -A jobs
start() {
  local name=$1
  shift
  "$@" >"$logs/$name" 2>&1 &
  jobs[$name]=$!
}
start rust rust
start rules rules
start cpp-dev cpp dev
start cpp-asan cpp asan
# In WSL the Windows tests run as well. Elsewhere the code must at least keep compiling.
if compgen -G "$HOME/build/semlz/tools/qt-win/*/mingw_64" >/dev/null; then
  start cpp-windows eval "cmake --preset windows && cmake --build --preset windows && bash tools/test_windows_ui.sh"
fi

failed=0
for name in "${!jobs[@]}"; do
  if wait "${jobs[$name]}"; then
    echo "ok      $name"
  else
    echo "FAILED  $name"
    grep -hE -A3 "^(FAIL!|QFATAL)" "$logs/$name" | sed "s/^/        /"
    tail -n 40 "$logs/$name" | sed 's/^/        /'
    failed=1
  fi
done
exit "$failed"
