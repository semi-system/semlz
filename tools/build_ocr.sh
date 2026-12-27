#!/usr/bin/env bash
# Builds the library `ocr`, which reads the text in pictures, once per system: Tesseract and Leptonica as small as
# possible, and `crates/im-ocr/native` around them. It is dynamic, has a plain interface for C, and needs nothing but
# the system. Beside it is what Tesseract knows about Vietnamese, which reads English almost as well. Every build then
# uses the same one. Prints the environment to use.
set -euo pipefail
cd "$(dirname "$0")/.."

leptonica=1.87.0
tesseract=5.5.6
data=4.1.0
# As GitHub states the first one. The others are those of the first download.
leptonica_sum=c73363397f96eb1295602bf44d708a994ad42046c791bf03ea0505d829bdb6a7
tesseract_sum=0344a7f4dee60cb59aa3898537db71e704657e7ed5d1ab3d4abf21f15c8a6cdd
data_sum=79df64caf7bcfb2a27df5042ecb6121e196eada34da774956995747636d5bfa1

common=(-DCMAKE_BUILD_TYPE=Release -DBUILD_SHARED_LIBS=OFF -DCMAKE_POSITION_INDEPENDENT_CODE=ON -DSW_BUILD=OFF
  -DCMAKE_POLICY_DEFAULT_CMP0091=NEW -DCMAKE_MSVC_RUNTIME_LIBRARY=MultiThreaded)
# Pictures come decoded.
leptonica_options=(-DBUILD_PROG=OFF -DENABLE_ZLIB=OFF -DENABLE_PNG=OFF -DENABLE_GIF=OFF -DENABLE_JPEG=OFF -DENABLE_TIFF=OFF
  -DENABLE_WEBP=OFF -DENABLE_OPENJPEG=OFF)
tesseract_options=(-DOPENMP_BUILD=OFF -DDISABLED_LEGACY_ENGINE=ON -DGRAPHICS_DISABLED=ON -DDISABLE_TIFF=ON
  -DDISABLE_ARCHIVE=ON -DDISABLE_CURL=ON -DBUILD_TRAINING_TOOLS=OFF -DBUILD_TESTS=OFF -DENABLE_NATIVE=OFF
  -DINSTALL_CONFIGS=OFF -DWIN32_MT_BUILD=ON
  # It would run a program to ask Leptonica for TIFF, which cannot be done for another system.
  -DLEPT_TIFF_RESULT=1 -DLEPT_TIFF_RESULT__TRYRUN_OUTPUT=)

# Other sources are another build.
name=$tesseract-$( (printf '%s\n' "$leptonica_sum" "$data_sum" "${common[@]}" "${leptonica_options[@]}" "${tesseract_options[@]}"
  tr -d '\r' <"$0"; cat crates/im-ocr/native/* crates/im-ocr/include/* | tr -d '\r') | cksum | cut -d' ' -f1)
base="${OCR_BASE:-$HOME/build/semlz/tools/ocr}/$name"

# fetch FILE URL SUM
fetch() {
  [[ -f $base/$1 ]] || curl -sSfL --retry 3 -o "$base/$1.part" "$2"
  [[ -f $base/$1 ]] || mv "$base/$1.part" "$base/$1"
  local found
  found=$(if command -v sha256sum >/dev/null; then sha256sum <"$base/$1"; else shasum -a 256 <"$base/$1"; fi)
  if [[ ${found%% *} != "$3" ]]; then
    echo "$base/$1 is not the file that was expected" >&2
    return 1
  fi
}

# unpack NAME
unpack() {
  [[ -d $base/$1 ]] && return
  mkdir -p "$base/$1.part"
  tar -xzf "$base/$1.tar.gz" -C "$base/$1.part" --strip-components=1
  mv "$base/$1.part" "$base/$1"
}

# build TARGET LIBRARY [OPTIONS_FOR_CMAKE...]
build() {
  local target=$1 library=$2
  shift 2
  local out="$base/$target" work="$base/work-$target"
  if [[ ! -f $out/done ]]; then
    mkdir -p "$base" "$out/ocr"
    fetch leptonica.tar.gz "https://github.com/DanBloomberg/leptonica/releases/download/$leptonica/leptonica-$leptonica.tar.gz" "$leptonica_sum"
    fetch tesseract.tar.gz "https://github.com/tesseract-ocr/tesseract/archive/refs/tags/$tesseract.tar.gz" "$tesseract_sum"
    fetch vie.traineddata "https://github.com/tesseract-ocr/tessdata_fast/raw/$data/vie.traineddata" "$data_sum"
    unpack leptonica
    unpack tesseract
    local prefix=("-DCMAKE_INSTALL_PREFIX=$work/done" "-DCMAKE_PREFIX_PATH=$work/done" "-DCMAKE_FIND_ROOT_PATH=$work/done")
    {
      cmake -S "$base/leptonica" -B "$work/leptonica" -G Ninja "${common[@]}" "${leptonica_options[@]}" "${prefix[@]}" "$@" &&
        cmake --build "$work/leptonica" --target install &&
        cmake -S "$base/tesseract" -B "$work/tesseract" -G Ninja "${common[@]}" "${tesseract_options[@]}" "${prefix[@]}" "$@" &&
        cmake --build "$work/tesseract" --target install &&
        cmake -S crates/im-ocr/native -B "$work/ocr" -G Ninja "${common[@]}" "${prefix[@]}" "$@" &&
        cmake --build "$work/ocr" &&
        cp "$work/ocr/$library" "$base/vie.traineddata" "$out/ocr/" &&
        { cat crates/im-ocr/native/COPYING.txt "$base/leptonica/leptonica-license.txt"; } >"$out/ocr/COPYING"
    } >"$base/$target.log" 2>&1 || {
      tail -n 40 "$base/$target.log" >&2
      return 1
    }
    rm -rf "$work"
    touch "$out/done"
    echo "built $target" >&2
  fi
  command -v cygpath >/dev/null && out=$(cygpath -m "$out")
  local variable=$(tr a-z A-Z <<<"$target")
  echo "export OCR_DIR_${variable//-/_}=$out"
}

case "$(uname -s)" in
Linux)
  build x86_64-unknown-linux-gnu libocr.so
  if command -v x86_64-w64-mingw32-g++-posix >/dev/null; then
    # Tesseract asks for `Ws2_32`, which only Windows takes for the same as `ws2_32`.
    mkdir -p "$base/names"
    ln -sf "$(x86_64-w64-mingw32-gcc-posix -print-file-name=libws2_32.a)" "$base/names/libWs2_32.a"
    build x86_64-pc-windows-gnu ocr.dll "-DCMAKE_EXE_LINKER_FLAGS=-L$base/names" "-DCMAKE_SHARED_LINKER_FLAGS=-L$base/names" \
      -DCMAKE_SYSTEM_NAME=Windows -DCMAKE_SYSTEM_PROCESSOR=x86_64 \
      -DCMAKE_C_COMPILER=x86_64-w64-mingw32-gcc-posix -DCMAKE_CXX_COMPILER=x86_64-w64-mingw32-g++-posix \
      -DCMAKE_RC_COMPILER=x86_64-w64-mingw32-windres
  fi
  ;;
Darwin) build aarch64-apple-darwin libocr.dylib ;;
*) build x86_64-pc-windows-msvc ocr.dll ;;
esac
