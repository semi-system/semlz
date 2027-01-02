cmake_minimum_required(VERSION 3.28)
include(branding.cmake)
project(${APP_ID} VERSION 27.1.3 LANGUAGES C CXX)

option(TEST_HOOKS "Let tests trigger failures inside the engine" OFF)
option(SYMBOLS "Keep what tells the function and the line of an address, see tools/read_crash.py" OFF)
option(SANITIZE "Build the C++ side with AddressSanitizer and UBSan" OFF)

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_CXX_EXTENSIONS OFF)
set(CMAKE_AUTOMOC ON)
set(CMAKE_CXX_SCAN_FOR_MODULES OFF)

if(SYMBOLS AND MSVC)
  add_compile_options(/Z7)
  # The rest is what a release does without symbols as well.
  add_link_options(/DEBUG /OPT:REF /OPT:ICF /INCREMENTAL:NO)
elseif(SYMBOLS)
  add_compile_options(-g1)
endif()
if(UNIX AND NOT APPLE)
  # Only what is really used. CMake would add a library for OpenGL that some systems keep in a package of its own.
  set(OpenGL_GL_PREFERENCE LEGACY)
  add_link_options(-Wl,--as-needed)
endif()
find_package(Qt6 6.10 REQUIRED COMPONENTS Core Gui Network Qml Quick QuickControls2 Test)
# For the icon beside the clock. Belongs to this very version of Qt.
set(QT_NO_PRIVATE_MODULE_WARNING ON)
find_package(Qt6 REQUIRED COMPONENTS GuiPrivate)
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
# FFmpeg, as made by tools/build_ffmpeg.sh. Whoever has run that already has its variables.
if(WIN32 AND MSVC)
  set(ffmpeg_variable FFMPEG_DIR_X86_64_PC_WINDOWS_MSVC)
elseif(WIN32)
  set(ffmpeg_variable FFMPEG_DIR_X86_64_PC_WINDOWS_GNU)
elseif(APPLE)
  set(ffmpeg_variable FFMPEG_DIR_AARCH64_APPLE_DARWIN)
else()
  set(ffmpeg_variable FFMPEG_DIR_X86_64_UNKNOWN_LINUX_GNU)
endif()
if(NOT DEFINED ENV{${ffmpeg_variable}})
  execute_process(COMMAND bash tools/build_ffmpeg.sh WORKING_DIRECTORY "${CMAKE_SOURCE_DIR}"
                  OUTPUT_VARIABLE ffmpeg_exports COMMAND_ERROR_IS_FATAL ANY)
  if(NOT ffmpeg_exports MATCHES "${ffmpeg_variable}=([^\n]+)")
    message(FATAL_ERROR "tools/build_ffmpeg.sh did not make FFmpeg for this system")
  endif()
  set(ENV{${ffmpeg_variable}} "${CMAKE_MATCH_1}")
endif()
set(FFMPEG_DIR "$ENV{${ffmpeg_variable}}")
# The same for the libraries that calls need. They are loaded from folders beside the program.
string(REPLACE FFMPEG VOICE voice_variable ${ffmpeg_variable})
if(NOT DEFINED ENV{${voice_variable}})
  execute_process(COMMAND bash tools/build_voice.sh WORKING_DIRECTORY "${CMAKE_SOURCE_DIR}"
                  OUTPUT_VARIABLE voice_exports COMMAND_ERROR_IS_FATAL ANY)
  if(NOT voice_exports MATCHES "${voice_variable}=([^\n]+)")
    message(FATAL_ERROR "tools/build_voice.sh did not make the libraries for this system")
  endif()
  set(ENV{${voice_variable}} "${CMAKE_MATCH_1}")
endif()
set(VOICE_DIR "$ENV{${voice_variable}}")
file(COPY "${VOICE_DIR}/opus" "${VOICE_DIR}/webrtc" DESTINATION "${CMAKE_BINARY_DIR}")
# And for the one that reads pictures.
string(REPLACE FFMPEG OCR ocr_variable ${ffmpeg_variable})
if(NOT DEFINED ENV{${ocr_variable}})
  execute_process(COMMAND bash tools/build_ocr.sh WORKING_DIRECTORY "${CMAKE_SOURCE_DIR}"
                  OUTPUT_VARIABLE ocr_exports COMMAND_ERROR_IS_FATAL ANY)
  if(NOT ocr_exports MATCHES "${ocr_variable}=([^\n]+)")
    message(FATAL_ERROR "tools/build_ocr.sh did not make the library for this system")
  endif()
  set(ENV{${ocr_variable}} "${CMAKE_MATCH_1}")
endif()
set(OCR_DIR "$ENV{${ocr_variable}}")
file(COPY "${OCR_DIR}/ocr" DESTINATION "${CMAKE_BINARY_DIR}")

corrosion_import_crate(MANIFEST_PATH Cargo.toml CRATES im-bridge im-pdf LOCKED FEATURES ${rust_features})
# Reads documents from strangers, in a process of its own. It is called like the application, so that people know it.
set(pdf_reader "${CMAKE_BINARY_DIR}/${APP_ID}-pdf${CMAKE_EXECUTABLE_SUFFIX}")
add_custom_command(OUTPUT "${pdf_reader}" COMMAND ${CMAKE_COMMAND} -E copy "$<TARGET_FILE:im-pdf>" "${pdf_reader}"
                   DEPENDS "$<TARGET_FILE:im-pdf>" cargo-build_im-pdf VERBATIM)
add_custom_target(pdf_reader ALL DEPENDS "${pdf_reader}")
corrosion_set_env_vars(im_bridge "${ffmpeg_variable}=${FFMPEG_DIR}" "${voice_variable}=${VOICE_DIR}" "${ocr_variable}=${OCR_DIR}")
target_link_directories(im_bridge-static INTERFACE "${FFMPEG_DIR}/lib" "${FFMPEG_DIR}/bin")
# What the libraries of the core need beyond themselves. Corrosion only knows the standard ones.
target_link_libraries(im_bridge-static INTERFACE avdevice avformat avcodec swresample swscale avutil)
if(APPLE)
  target_link_libraries(im_bridge-static INTERFACE "-framework CoreAudio" "-framework AudioToolbox" "-framework AudioUnit")
elseif(NOT WIN32)
  target_link_libraries(im_bridge-static INTERFACE asound)
endif()
file(COPY "${FFMPEG_DIR}/COPYING.LGPLv2.1" DESTINATION "${CMAKE_BINARY_DIR}")
if(WIN32)
  # Beside the programs, where Windows looks for them.
  file(GLOB ffmpeg_libraries "${FFMPEG_DIR}/bin/*.dll")
  file(COPY ${ffmpeg_libraries} DESTINATION "${CMAKE_BINARY_DIR}")
else()
  list(APPEND CMAKE_BUILD_RPATH "${FFMPEG_DIR}/lib")
endif()

if(MSVC)
  add_compile_options(/W4 /utf-8)
else()
  add_compile_options(-Wall -Wextra -Wno-missing-field-initializers)
endif()
if(SANITIZE)
  add_compile_options(-fsanitize=address,undefined -fno-omit-frame-pointer)
  add_link_options(-fsanitize=address,undefined)
endif()

corrosion_add_cxxbridge(im_bridge_cxx CRATE im_bridge FILES lib.rs)
target_include_directories(im_bridge_cxx PUBLIC app/core)
target_link_libraries(im_bridge_cxx PUBLIC Qt6::Core)
if(WIN32)
  # OpenSSL, inside the Rust library, needs these but does not say so.
  target_link_libraries(im_bridge_cxx PUBLIC bcrypt crypt32)
elseif(APPLE)
  # The key store and the proxy settings, used from Rust.
  target_link_libraries(im_bridge_cxx PUBLIC "-framework Security" "-framework SystemConfiguration"
                                             "-framework CoreFoundation")
endif()

add_library(app_core STATIC app/core/CoreClient.cpp app/core/CoreClient.h app/core/UiWaker.cpp app/core/UiWaker.h)
target_include_directories(app_core PUBLIC app/core)
target_link_libraries(app_core PUBLIC Qt6::Core Qt6::Gui PRIVATE im_bridge_cxx)
target_compile_definitions(app_core PRIVATE APP_ID="${APP_ID}")

qt_add_library(app_models STATIC
  app/models/AppLock.cpp app/models/AppLock.h
  app/models/AccountController.cpp app/models/AccountController.h
  app/models/BankNumbers.cpp app/models/BankNumbers.h
  app/models/Board.cpp app/models/Board.h
  app/models/CallController.cpp app/models/CallController.h
  app/models/CallPicture.cpp app/models/CallPicture.h
  app/models/Credits.cpp app/models/Credits.h app/models/Faces.cpp app/models/Faces.h
  app/models/FaceSheet.cpp app/models/FaceSheet.h
  app/models/ContactModel.cpp app/models/ContactModel.h
  app/models/ContentText.cpp app/models/ContentText.h
  app/models/ConversationModel.cpp app/models/ConversationModel.h
  app/models/FilmView.cpp app/models/FilmView.h
  app/models/Formatter.cpp app/models/Formatter.h
  app/models/Groups.cpp app/models/Groups.h
  app/models/History.cpp app/models/History.h
  app/models/GifPicker.cpp app/models/GifPicker.h
  app/models/HistoryFile.cpp app/models/HistoryFile.h
  app/models/Language.cpp app/models/Language.h
  app/models/LoginController.cpp app/models/LoginController.h
  app/models/LaterModel.cpp app/models/LaterModel.h
  app/models/ForeignText.cpp app/models/ForeignText.h
  app/models/LinkDoubt.cpp app/models/LinkDoubt.h
  app/models/LinkLook.cpp app/models/LinkLook.h app/models/Presence.cpp app/models/Presence.h
  app/models/Looks.cpp app/models/Looks.h
  app/models/MessageModel.cpp app/models/MessageModel.h
  app/models/Names.cpp app/models/Names.h
  app/models/Notifier.cpp app/models/Notifier.h
  app/models/OwnProfile.cpp app/models/OwnProfile.h
  app/models/PdfPage.cpp app/models/PdfPage.h
  app/models/PdfPages.cpp app/models/PdfPages.h
  app/models/PdfReader.cpp app/models/PdfReader.h
  app/models/People.cpp app/models/People.h
  app/models/PictureText.cpp app/models/PictureText.h
  app/models/PinModel.cpp app/models/PinModel.h
  app/models/Preferences.cpp app/models/Preferences.h
  app/models/QuickMessages.cpp app/models/QuickMessages.h
  app/models/RecipientModel.cpp app/models/RecipientModel.h
  app/models/ReminderModel.cpp app/models/ReminderModel.h
  app/models/ScreenGrab.cpp app/models/ScreenGrab.h
  app/models/ShotMarks.cpp app/models/ShotMarks.h
  app/models/SearchModel.cpp app/models/SearchModel.h
  app/models/PictureProvider.cpp app/models/PictureProvider.h
  app/models/StickerHints.cpp app/models/StickerHints.h
  app/models/StickerPicker.cpp app/models/StickerPicker.h
  app/models/VoicePlayer.cpp app/models/VoicePlayer.h
  app/models/VoiceRecorder.cpp app/models/VoiceRecorder.h
  app/models/SharedModel.cpp app/models/SharedModel.h
  app/models/SquareJpeg.cpp app/models/SquareJpeg.h
  app/models/Support.cpp app/models/Support.h
  app/models/Updater.cpp app/models/Updater.h
  app/models/TimeText.cpp app/models/TimeText.h
  app/models/RowModel.h app/models/RowSync.h)
# Where programs may not look at the screen by themselves, the desktop is asked.
if(UNIX AND NOT APPLE)
  find_package(Qt6 REQUIRED COMPONENTS DBus)
  target_sources(app_models PRIVATE app/models/PortalShot.cpp app/models/PortalShot.h)
  target_link_libraries(app_models PUBLIC Qt6::DBus)
  target_compile_definitions(app_models PRIVATE HAS_PORTAL)
endif()
target_include_directories(app_models PUBLIC app/models)
target_compile_definitions(app_models PRIVATE APP_PAGE="${APP_PAGE}")
target_link_libraries(app_models PUBLIC app_core Qt6::Gui Qt6::Qml Qt6::Quick)
add_dependencies(app_models pdf_reader)
target_compile_definitions(app_models PRIVATE APP_ID="${APP_ID}")

set_source_files_properties(app/ui/Theme.qml app/ui/Words.qml PROPERTIES QT_QML_SINGLETON_TYPE TRUE)
set(qml_files)
foreach(file AccountDialog ActionButton Attached Avatar Badge BannerCard BankCard BlockedBar BlockedList CallCard CallPanel CallWindow Letters LicenceText LinkCard ChatView ChoosingBar Composer ContactList CutTools CutView ConversationList ConversationMenu FaceMark FileCard FilePasswordDialog FilmViewer FormatBar GifPage GroupCard HereDot Glide DetailsPanel DoubtStrip HiddenDoor HiddenPinDialog HistoryCard HistoryFileCard Icon LabelsDialog LanguageButton LaterDialog LaterStrip ListTabs LockScreen OwnProfileDialog PasscodeDialog NoteDialog PersonCard PhoneBackupCard PollCard PollDialog IconButton Login Main MentionList MenuList
             MessageList MessageMenu MovingCard MovingSticker Notice PdfViewer PictureGrid PictureViewer PinStrip PopupMenu PullEdge Question QuickDialog QuickList Rail RecipientDialog ReactionPill ReminderCard ReminderDialog ReminderStrip RequestList RowBar Root SafetyDialog ScreenCutter SearchResults SeenList Segmented SendingRing SettingRow SettingsView Skeleton SmoothBar StatusBanner SureButton StickerPanel StickerStrip TextInputField
             RecordingBar OverlayButton Theme TickBox Toast ToggleSwitch Turn UpdateCard VoiceCard Words)
  set_source_files_properties(app/ui/${file}.qml PROPERTIES QT_RESOURCE_ALIAS ${file}.qml)
  list(APPEND qml_files app/ui/${file}.qml)
endforeach()
set_source_files_properties(app/ui/Emoji.js PROPERTIES QT_RESOURCE_ALIAS Emoji.js)
list(APPEND qml_files app/ui/Emoji.js)

qt_add_qml_module(app_models URI App NO_PLUGIN OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/App"
  QML_FILES ${qml_files})
# What Cisco wants people to be able to read.
qt_add_resources(app_models terms PREFIX /terms BASE crates/im-codec/openh264 FILES crates/im-codec/openh264/BINARY_LICENSE.txt)
# Which face is where on the sheet that the service offers.
qt_add_resources(app_models faces PREFIX /faces BASE app/faces FILES app/faces/faces.txt)
qt_add_resources(app_models icon PREFIX /icon BASE packaging FILES packaging/icon.png)
qt_add_resources(app_models credits PREFIX /credits BASE app/credits FILES app/credits/credits.json)
qt_add_resources(app_models languages PREFIX /languages BASE app/languages
  FILES app/languages/en.json app/languages/vi.json)
target_link_libraries(app_models PUBLIC Qt6::Quick Qt6::QuickControls2)

qt_add_executable(${APP_ID} WIN32 MACOSX_BUNDLE app/main.cpp app/Bench.cpp app/Bench.h
  app/platform/AppIcon.cpp app/platform/AppIcon.h app/platform/AutoStart.cpp app/platform/AutoStart.h
  app/platform/CrashNotes.cpp app/platform/CrashNotes.h app/platform/Steps.cpp app/platform/Steps.h
  app/platform/FramePacing.cpp app/platform/FramePacing.h app/platform/Front.cpp app/platform/Front.h
  app/platform/Tray.cpp app/platform/Tray.h app/platform/WindowPlace.cpp app/platform/WindowPlace.h)
target_include_directories(${APP_ID} PRIVATE app/platform)
target_link_libraries(${APP_ID} PRIVATE app_models Qt6::GuiPrivate Qt6::Network)
# Qt is linked dynamically, so there are no static QML plugins to look for.
set_target_properties(${APP_ID} PROPERTIES QT_QML_MODULE_NO_IMPORT_SCAN TRUE
  MACOSX_BUNDLE_INFO_PLIST "${CMAKE_SOURCE_DIR}/cmake/Info.plist.in" MACOSX_BUNDLE_BUNDLE_NAME "${APP_NAME}"
  MACOSX_BUNDLE_GUI_IDENTIFIER "io.github.semi-system.${APP_ID}"
  MACOSX_BUNDLE_BUNDLE_VERSION "${PROJECT_VERSION}" MACOSX_BUNDLE_SHORT_VERSION_STRING "${PROJECT_VERSION}")
# Name, version and icon, as Windows shows them.
if(WIN32)
  target_link_libraries(${APP_ID} PRIVATE wevtapi)
  enable_language(RC)
  # Its manifest names the folders that tools/package_windows.py makes, so it only starts from a package.
  configure_file(packaging/windows.manifest.in windows.manifest @ONLY)
  configure_file(packaging/windows.rc.in windows.rc @ONLY)
  if(MSVC)
    target_link_options(${APP_ID} PRIVATE /MANIFEST:NO)
  endif()
  # Qt adds a manifest of its own if it sees none. This one is seen, and only windows.rc puts it into the program.
  set_source_files_properties("${CMAKE_BINARY_DIR}/windows.manifest" PROPERTIES HEADER_FILE_ONLY TRUE)
  target_sources(${APP_ID} PRIVATE "${CMAKE_BINARY_DIR}/windows.rc" "${CMAKE_BINARY_DIR}/windows.manifest")
elseif(APPLE)
  target_sources(${APP_ID} PRIVATE packaging/icon.icns)
  set_source_files_properties(packaging/icon.icns PROPERTIES MACOSX_PACKAGE_LOCATION Resources)
endif()
# For tools/make_icons.py.
add_executable(make_icons EXCLUDE_FROM_ALL packaging/make_icons.cpp app/platform/AppIcon.cpp)
target_include_directories(make_icons PRIVATE app/platform)
target_link_libraries(make_icons PRIVATE Qt6::Gui)
target_compile_definitions(${APP_ID} PRIVATE
  APP_ID="${APP_ID}" APP_NAME="${APP_NAME}" APP_VERSION="${PROJECT_VERSION}")

enable_testing()
function(app_test name)
  add_executable(${name} app/tests/${name}.cpp)
  target_link_libraries(${name} PRIVATE Qt6::Test ${ARGN})
  target_compile_definitions(${name} PRIVATE TEST_DATA="${CMAKE_SOURCE_DIR}/crates/im-codec/tests/data")
  add_test(NAME ${name} COMMAND ${name})
  set_tests_properties(${name} PROPERTIES 
    # Without the second one Windows shows nothing of a failed test.
    ENVIRONMENT "QT_QPA_PLATFORM=offscreen;QT_FORCE_STDERR_LOGGING=1" TIMEOUT 180)
endfunction()

if(TEST_HOOKS)
  app_test(tst_bridge app_core)
  app_test(tst_live app_models)
  app_test(tst_screens app_models)
  target_sources(tst_screens PRIVATE app/platform/Steps.cpp app/platform/Steps.h)
  target_include_directories(tst_screens PRIVATE app/platform)
endif()
add_executable(crasher app/tests/crasher.cpp app/platform/CrashNotes.cpp app/platform/CrashNotes.h)
target_include_directories(crasher PRIVATE app/platform)
target_link_libraries(crasher PRIVATE Qt6::Core ${CMAKE_DL_LIBS} $<$<BOOL:${WIN32}>:wevtapi>)
app_test(tst_crash app_models)
target_sources(tst_crash PRIVATE app/platform/CrashNotes.cpp app/platform/CrashNotes.h)
target_include_directories(tst_crash PRIVATE app/platform)
target_compile_definitions(tst_crash PRIVATE CRASHER="$<TARGET_FILE:crasher>")
target_link_libraries(tst_crash PRIVATE $<$<BOOL:${WIN32}>:wevtapi>)
add_dependencies(tst_crash crasher)
app_test(tst_pdf app_models)
app_test(tst_models app_models)
app_test(tst_ui app_models)
target_sources(tst_ui PRIVATE app/platform/Front.cpp app/platform/Front.h app/platform/WindowPlace.cpp app/platform/WindowPlace.h)
target_include_directories(tst_ui PRIVATE app/platform)
target_link_libraries(tst_ui PRIVATE Qt6::GuiPrivate)
# The application itself, from the command line to the first picture of its window.
if(NOT WIN32 AND NOT APPLE)
  app_test(tst_portal app_models)
  add_test(NAME starts COMMAND ${APP_ID} --demo 50,200 --screenshot "${CMAKE_BINARY_DIR}/started.png")
  set_tests_properties(starts PROPERTIES ENVIRONMENT "QT_QPA_PLATFORM=offscreen;QT_FORCE_STDERR_LOGGING=1" TIMEOUT 30)
  add_test(NAME ends COMMAND bash "${CMAKE_SOURCE_DIR}/app/tests/ends.sh" "$<TARGET_FILE:${APP_ID}>")
  set_tests_properties(ends PROPERTIES ENVIRONMENT "QT_QPA_PLATFORM=offscreen;QT_FORCE_STDERR_LOGGING=1" TIMEOUT 60)
endif()
