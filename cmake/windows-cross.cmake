# Builds the Windows application on Linux. See tools/setup-windows-cross.sh.
set(CMAKE_SYSTEM_NAME Windows)
set(CMAKE_SYSTEM_PROCESSOR x86_64)
# The posix variant: the win32 one has no std::thread and a different runtime than Qt's.
set(CMAKE_C_COMPILER x86_64-w64-mingw32-gcc-posix)
set(CMAKE_CXX_COMPILER x86_64-w64-mingw32-g++-posix)
set(CMAKE_RC_COMPILER x86_64-w64-mingw32-windres)
set(Rust_CARGO_TARGET x86_64-pc-windows-gnu CACHE STRING "")

file(GLOB _qt "$ENV{HOME}/build/semlz/tools/qt-win/*/mingw_64")
set(CMAKE_FIND_ROOT_PATH ${_qt} /usr/x86_64-w64-mingw32)
list(APPEND CMAKE_PREFIX_PATH ${_qt})
set(CMAKE_FIND_ROOT_PATH_MODE_PROGRAM NEVER)
set(CMAKE_FIND_ROOT_PATH_MODE_LIBRARY ONLY)
set(CMAKE_FIND_ROOT_PATH_MODE_INCLUDE ONLY)
set(CMAKE_FIND_ROOT_PATH_MODE_PACKAGE ONLY)
set(QT_HOST_PATH /usr CACHE PATH "")
set(QT_HOST_PATH_CMAKE_DIR /usr/lib/x86_64-linux-gnu/cmake CACHE PATH "")
