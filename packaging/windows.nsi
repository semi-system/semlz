; The installer for Windows, for one person and without rights of an administrator.
; Made by tools/make_installer.py, which defines NAME, ID, VERSION, SOURCE, TARGET and SIZE_KB.
; /S installs silently, /UPDATE starts the application again afterwards, /D=FOLDER (last) chooses the place.
Unicode true
ManifestDPIAware true
RequestExecutionLevel user
SetCompressor /SOLID lzma
!include MUI2.nsh
!include FileFunc.nsh
!include LogicLib.nsh

!define UNINSTALL "Software\Microsoft\Windows\CurrentVersion\Uninstall\${NAME}"

Name "${NAME}"
OutFile "${TARGET}"
InstallDir "$LOCALAPPDATA\Programs\${NAME}"
InstallDirRegKey HKCU "${UNINSTALL}" "InstallLocation"
VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "${NAME}"
VIAddVersionKey "FileDescription" "${NAME}"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "Apache License 2.0"

!define MUI_ICON "${ICON}"
!define MUI_UNICON "${ICON}"
!define MUI_ABORTWARNING
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\${NAME}.exe"
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "Vietnamese"

LangString StillRunning ${LANG_ENGLISH} "${NAME} is still running. Close it and try again."
LangString StillRunning ${LANG_VIETNAMESE} "${NAME} vẫn đang chạy. Hãy thoát rồi thử lại."
LangString NotOurs ${LANG_ENGLISH} "This folder already holds other files. Choose an empty one."
LangString NotOurs ${LANG_VIETNAMESE} "Thư mục này đang chứa tệp khác. Hãy chọn thư mục trống."
LangString EraseToo ${LANG_ENGLISH} "Delete the messages, pictures and sessions on this computer as well?$\n$\nThis cannot be undone."
LangString EraseToo ${LANG_VIETNAMESE} "Xóa luôn tin nhắn, ảnh và phiên đăng nhập trên máy này?$\n$\nKhông thể hoàn tác."

Var Update

; Everything the package consists of. The folder may have been chosen by hand, so nothing else is touched.
!macro RemoveProgram
  RMDir /r "$INSTDIR\qt"
  RMDir /r "$INSTDIR\ffmpeg"
  RMDir /r "$INSTDIR\runtime"
  RMDir /r "$INSTDIR\opus"
  RMDir /r "$INSTDIR\webrtc"
  RMDir /r "$INSTDIR\ocr"
  RMDir /r "$INSTDIR\credits"
  Delete "$INSTDIR\qt.conf"
  Delete "$INSTDIR\${NAME}.exe"
!macroend

; Asks the running application to end, and waits until its file is free.
!macro CloseProgram un
Function ${un}CloseProgram
  ${IfNot} ${FileExists} "$INSTDIR\${NAME}.exe"
    Return
  ${EndIf}
  again:
  nsExec::Exec '"$INSTDIR\${NAME}.exe" --quit'
  Pop $0
  StrCpy $1 0
  ${Do}
    ClearErrors
    FileOpen $0 "$INSTDIR\${NAME}.exe" a
    ${IfNot} ${Errors}
      FileClose $0
      Return
    ${EndIf}
    Sleep 250
    IntOp $1 $1 + 1
  ${LoopUntil} $1 > 60
  IfSilent 0 +3
    SetErrorLevel 3
    Quit
  MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "$(StillRunning)" IDRETRY again
  Abort
FunctionEnd
!macroend
!insertmacro CloseProgram ""
!insertmacro CloseProgram "un."

Function .onInit
  ${GetParameters} $0
  ClearErrors
  ${GetOptions} $0 "/UPDATE" $1
  ${IfNot} ${Errors}
    StrCpy $Update 1
  ${EndIf}
FunctionEnd

; A folder with something else in it would lose files to the next version.
Function .onVerifyInstDir
  ${IfNot} ${FileExists} "$INSTDIR\${NAME}.exe"
    ${If} ${FileExists} "$INSTDIR\qt\*"
    ${OrIf} ${FileExists} "$INSTDIR\ffmpeg\*"
    ${OrIf} ${FileExists} "$INSTDIR\runtime\*"
    ${OrIf} ${FileExists} "$INSTDIR\opus\*"
    ${OrIf} ${FileExists} "$INSTDIR\webrtc\*"
    ${OrIf} ${FileExists} "$INSTDIR\ocr\*"
    ${OrIf} ${FileExists} "$INSTDIR\credits\*"
    ${OrIf} ${FileExists} "$INSTDIR\qt.conf"
      Abort
    ${EndIf}
  ${EndIf}
FunctionEnd

Section
  Call CloseProgram
  !insertmacro RemoveProgram
  SetOutPath "$INSTDIR"
  File /r "${SOURCE}\*"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  CreateShortcut "$SMPROGRAMS\${NAME}.lnk" "$INSTDIR\${NAME}.exe"
  WriteRegStr HKCU "${UNINSTALL}" "DisplayName" "${NAME}"
  WriteRegStr HKCU "${UNINSTALL}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTALL}" "DisplayIcon" "$INSTDIR\${NAME}.exe"
  WriteRegStr HKCU "${UNINSTALL}" "Publisher" "${PUBLISHER}"
  WriteRegStr HKCU "${UNINSTALL}" "URLInfoAbout" "${PAGE}"
  WriteRegStr HKCU "${UNINSTALL}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${UNINSTALL}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKCU "${UNINSTALL}" "EstimatedSize" ${SIZE_KB}
  WriteRegDWORD HKCU "${UNINSTALL}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL}" "NoRepair" 1
  ${If} $Update == 1
    Exec '"$INSTDIR\${NAME}.exe"'
  ${EndIf}
SectionEnd

Section Uninstall
  Call un.CloseProgram
  ; The application knows best what belongs to it, also in the key store.
  MessageBox MB_YESNO|MB_ICONQUESTION|MB_DEFBUTTON2 "$(EraseToo)" /SD IDNO IDNO keep
  nsExec::Exec '"$INSTDIR\${NAME}.exe" --erase'
  Pop $0
  keep:
  !insertmacro RemoveProgram
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\${NAME}.lnk"
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "${NAME}"
  DeleteRegKey HKCU "${UNINSTALL}"
SectionEnd
