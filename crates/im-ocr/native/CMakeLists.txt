# The library `ocr`: see ../include/ocr.h. Built by tools/build_ocr.sh, which has made Tesseract and Leptonica before.
cmake_minimum_required(VERSION 3.25)
project(ocr LANGUAGES C CXX)

find_package(Tesseract REQUIRED CONFIG)

add_library(ocr SHARED ocr.cpp)
target_compile_features(ocr PRIVATE cxx_std_17)
target_include_directories(ocr PRIVATE ../include "${CMAKE_INSTALL_PREFIX}/include")
target_link_libraries(ocr PRIVATE Tesseract::libtesseract)
set_target_properties(ocr PROPERTIES CXX_VISIBILITY_PRESET hidden VISIBILITY_INLINES_HIDDEN ON)
if(WIN32)
  set_target_properties(ocr PROPERTIES PREFIX "")
endif()
if(MSVC)
  target_compile_options(ocr PRIVATE /W4)
  target_link_options(ocr PRIVATE /OPT:REF /OPT:ICF)
elseif(APPLE)
  target_link_options(ocr PRIVATE -Wl,-dead_strip -Wl,-x)
  set_target_properties(ocr PROPERTIES INSTALL_NAME_DIR "@rpath" BUILD_WITH_INSTALL_NAME_DIR ON)
elseif(MINGW)
  target_link_options(ocr PRIVATE -static -s -Wl,--gc-sections)
else()
  # Nothing of what is inside may meet the same things in the program.
  target_link_options(ocr PRIVATE -static-libstdc++ -static-libgcc -s -Wl,--gc-sections -Wl,-z,defs
    "-Wl,--version-script=${CMAKE_CURRENT_SOURCE_DIR}/exports.txt")
endif()
