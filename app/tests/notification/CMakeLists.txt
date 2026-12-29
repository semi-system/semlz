# Only for Windows and on its own, because it needs a desktop that nobody else uses: see .github/workflows/notification.yml.
cmake_minimum_required(VERSION 3.28)
project(notification CXX)
set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
find_package(Qt6 REQUIRED COMPONENTS Gui GuiPrivate)
add_executable(notification WIN32 notification.cpp ../../platform/Front.cpp ../../platform/Front.h)
target_include_directories(notification PRIVATE ../../platform)
target_link_libraries(notification PRIVATE Qt6::Gui Qt6::GuiPrivate user32)
