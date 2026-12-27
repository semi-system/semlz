#!/usr/bin/env bash
# Cross-builds the Rust tests into build/windows/rust-tests, to be run on Windows itself.
# Files of the same name are replaced; nothing is deleted.
set -euo pipefail
cd "$(dirname "$0")/.."
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$HOME/build/semlz/cargo}"
eval "$(bash tools/build_openssl.sh)"
eval "$(bash tools/build_ffmpeg.sh)"
eval "$(bash tools/build_voice.sh)"
eval "$(bash tools/build_ocr.sh)"
mkdir -p build/windows/rust-tests
cargo test --workspace --locked --no-run --target x86_64-pc-windows-gnu --message-format=json |
  python3 -c '
import json, shutil, sys
for line in sys.stdin:
    message = json.loads(line)
    if message.get("executable") and message["profile"]["test"] and "test" in message["target"]["kind"]:
        crate = message["package_id"].split("/")[-1].split("#")[0]
        name = message["target"]["name"]
        shutil.copy2(message["executable"], f"build/windows/rust-tests/{crate}-{name}.exe")
        print(f"{crate}-{name}.exe")
'
