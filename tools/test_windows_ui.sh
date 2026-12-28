#!/usr/bin/env bash
# Runs the cross-built interface tests on Windows itself. Needs WSL; elsewhere it does nothing.
# Fonts and timing differ there, which has already uncovered faults that Linux did not show.
set -euo pipefail
cd "$(dirname "$0")/.."
command -v cmd.exe >/dev/null || { echo "not in WSL, skipped"; exit 0; }
built="$HOME/build/semlz/cmake/windows"
qt=$(compgen -G "$HOME/build/semlz/tools/qt-win/*/mingw_64" | head -n 1)
folder=build/windows/ui-tests
mkdir -p "$folder/platforms" "$folder/qml"
cp -u "$qt"/bin/*.dll "$folder/"
for runtime in libgcc_s_seh-1.dll libstdc++-6.dll libwinpthread-1.dll; do
  cp "$(x86_64-w64-mingw32-g++-posix -print-file-name=$runtime)" "$folder/"
done
cp -u "$qt/plugins/platforms/qoffscreen.dll" "$folder/platforms/"
cp -ru "$qt"/qml/{QtQuick,QtQml} "$folder/qml/"
cp "$built"/tst_{models,ui,pdf}.exe "$built"/*-pdf.exe "$built"/*.dll "$folder/"

export QT_QPA_PLATFORM=offscreen QT_FORCE_STDERR_LOGGING=1 QML_IMPORT_PATH="$PWD/$folder/qml"
export WSLENV="QT_QPA_PLATFORM:QT_FORCE_STDERR_LOGGING:QML_IMPORT_PATH/p"
cd "$folder"
for test in tst_models tst_ui tst_pdf; do
  "./$test.exe" >"$test.txt" 2>&1 || { grep -v '^PASS' "$test.txt"; exit 1; }
  grep '^Totals' "$test.txt"
done
