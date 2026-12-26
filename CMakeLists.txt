cmake_minimum_required(VERSION 3.28)
include(branding.cmake)
project(${APP_ID} VERSION 0.1.0 LANGUAGES C CXX)

option(TEST_HOOKS "Let tests trigger failures inside the engine" OFF)
option(SANITIZE "Build the C++ side with AddressSanitizer and UBSan" OFF)

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_CXX_EXTENSIONS OFF)
set(CMAKE_AUTOMOC ON)
set(CMAKE_CXX_SCAN_FOR_MODULES OFF)

find_package(Qt6 6.10 REQUIRED COMPONENTS Core Gui Qml Quick QuickControls2 Test)
qt_standard_project_setup(REQUIRES 6.10)

include(FetchContent)
FetchContent_Declare(Corrosion
  GIT_REPOSITORY https://github.com/corrosion-rs/corrosion.git
  GIT_TAG v0.6.1
  GIT_SHALLOW TRUE)
FetchContent_MakeAvailable(Corrosion)

set(rust_features "")
if(TEST_HOOKS)
  list(APPEND rust_features test-hooks)
endif()
corrosion_import_crate(MANIFEST_PATH Cargo.toml CRATES im-bridge LOCKED FEATURES ${rust_features})

if(MSVC)
  add_compile_options(/W4 /utf-8)
else()
  add_compile_options(-Wall -Wextra)
endif()
if(SANITIZE)
  add_compile_options(-fsanitize=address,undefined -fno-omit-frame-pointer)
  add_link_options(-fsanitize=address,undefined)
endif()

corrosion_add_cxxbridge(im_bridge_cxx CRATE im_bridge FILES lib.rs)
target_include_directories(im_bridge_cxx PUBLIC app/core)
target_link_libraries(im_bridge_cxx PUBLIC Qt6::Core)

add_library(app_core STATIC app/core/CoreClient.cpp app/core/CoreClient.h app/core/UiWaker.cpp app/core/UiWaker.h)
target_include_directories(app_core PUBLIC app/core)
target_link_libraries(app_core PUBLIC Qt6::Core PRIVATE im_bridge_cxx)

enable_testing()
function(app_test name)
  add_executable(${name} app/tests/${name}.cpp)
  target_link_libraries(${name} PRIVATE Qt6::Test ${ARGN})
  add_test(NAME ${name} COMMAND ${name})
  set_tests_properties(${name} PROPERTIES ENVIRONMENT "QT_QPA_PLATFORM=offscreen" TIMEOUT 60)
endfunction()

if(TEST_HOOKS)
  app_test(tst_bridge app_core)
endif()
