; Video Hub App 3 - NSIS installer (per-user, no admin)
;
; Wraps the release payload assembled by build-payload.ps1
; (apps/vha-desktop/dist/payload/): installs the exe and sidecars
; to %LOCALAPPDATA%\VideoHubApp3, registers the .vha2 file
; association (ProgID VideoHubApp3.vha2, icon from the installed
; exe), adds a Start-menu shortcut, and installs a quiet
; uninstaller that removes the files and the registration.
;
; Build (makensis must be on PATH):
;   pwsh -File apps\vha-desktop\packaging\build-payload.ps1
;   makensis apps\vha-desktop\packaging\VideoHubApp.nsi
; Output: apps\vha-desktop\dist\VideoHubApp3-Setup.exe
; Silent install:  VideoHubApp3-Setup.exe /S /D=C:\path\to\dir
; Silent uninstall: (install dir)\uninstall.exe /S

Unicode true

!include "MUI2.nsh"

!define APP_NAME "Video Hub App 3"
!define APP_EXE "vha-desktop.exe"
!define APP_VERSION "0.1.0"
!define PROGID "VideoHubApp3.vha2"
!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\VideoHubApp3"

; Paths are anchored to this script's directory so makensis works
; from any working directory.
!define PAYLOAD_DIR "${__FILEDIR__}\..\dist\payload"
!define APP_ICON "${__FILEDIR__}\..\..\..\src-tauri\icons\icon.ico"

Name "${APP_NAME}"
OutFile "${__FILEDIR__}\..\dist\VideoHubApp3-Setup.exe"
InstallDir "$LOCALAPPDATA\VideoHubApp3"
InstallDirRegKey HKCU "Software\VideoHubApp3" "InstallDir"
RequestExecutionLevel user
SetCompressor /SOLID lzma

VIProductVersion "0.1.0.0"
VIAddVersionKey "ProductName" "${APP_NAME}"
VIAddVersionKey "FileDescription" "${APP_NAME} setup"
VIAddVersionKey "FileVersion" "${APP_VERSION}"
VIAddVersionKey "ProductVersion" "${APP_VERSION}"
VIAddVersionKey "CompanyName" "Video Hub App 3"
VIAddVersionKey "LegalCopyright" ""

!define MUI_ICON "${APP_ICON}"
!define MUI_UNICON "${APP_ICON}"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

; Remember the installer language choice between runs (per-user).
!define MUI_LANGDLL_REGISTRY_ROOT "HKCU"
!define MUI_LANGDLL_REGISTRY_KEY "Software\VideoHubApp3"
!define MUI_LANGDLL_REGISTRY_VALUENAME "InstallerLanguage"

; Languages of the app UI (i18n/), mapped to NSIS MUI language files.
; English first. Bengali (bn) is skipped: NSIS ships no Bengali.nlf.
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "Arabic"
!insertmacro MUI_LANGUAGE "Czech"
!insertmacro MUI_LANGUAGE "German"
!insertmacro MUI_LANGUAGE "Spanish"
!insertmacro MUI_LANGUAGE "French"
!insertmacro MUI_LANGUAGE "Hebrew"
!insertmacro MUI_LANGUAGE "Hindi"
!insertmacro MUI_LANGUAGE "Italian"
!insertmacro MUI_LANGUAGE "Japanese"
!insertmacro MUI_LANGUAGE "Korean"
!insertmacro MUI_LANGUAGE "Malay"
!insertmacro MUI_LANGUAGE "Dutch"
!insertmacro MUI_LANGUAGE "Polish"
!insertmacro MUI_LANGUAGE "Portuguese"
!insertmacro MUI_LANGUAGE "Russian"
!insertmacro MUI_LANGUAGE "Turkish"
!insertmacro MUI_LANGUAGE "Ukrainian"
!insertmacro MUI_LANGUAGE "Vietnamese"
!insertmacro MUI_LANGUAGE "SimpChinese"
!insertmacro MUI_LANGUAGE "TradChinese"

; Reserve LangDLL so the language dialog can run from .onInit.
!insertmacro MUI_RESERVEFILE_LANGDLL

; Language selection dialog, shown before any page.
Function .onInit
    !insertmacro MUI_LANGDLL_DISPLAY
FunctionEnd

Section "${APP_NAME}" SecMain
    SectionIn RO

    SetShellVarContext current
    SetOutPath "$INSTDIR"

    ; Payload: exe + sidecars core resolves beside the exe
    ; (ffmpeg/ffprobe) and every runtime DLL - ONNX Runtime for the
    ; face models and libtorch for the transcription engine. Windows
    ; resolves them from the exe folder, so one wildcard keeps the
    ; installer in sync with whatever build-payload.ps1 copied.
    ; Fails the build loudly if build-payload.ps1 has not been run.
    File "${PAYLOAD_DIR}\vha-desktop.exe"
    File "${PAYLOAD_DIR}\ffmpeg.exe"
    File "${PAYLOAD_DIR}\ffprobe.exe"
    File "${PAYLOAD_DIR}\*.dll"

    CreateShortcut "$SMPROGRAMS\${APP_NAME}.lnk" "$INSTDIR\${APP_EXE}" "" "$INSTDIR\${APP_EXE}" 0 SW_SHOWNORMAL "" "${APP_NAME}"

    ; .vha2 association (per-user, HKCU): extension -> ProgID,
    ; ProgID icon from the installed exe, open command passes the
    ; file as argv[1] (cold-open; see main.rs launch stash).
    WriteRegStr HKCU "Software\Classes\.vha2" "" "${PROGID}"
    WriteRegStr HKCU "Software\Classes\.vha2" "Content Type" "application/octet-stream"
    WriteRegStr HKCU "Software\Classes\${PROGID}" "" "${APP_NAME} (.vha2)"
    WriteRegStr HKCU "Software\Classes\${PROGID}\DefaultIcon" "" '"$INSTDIR\${APP_EXE}",0'
    WriteRegStr HKCU "Software\Classes\${PROGID}\shell\open\command" "" '"$INSTDIR\${APP_EXE}" "%1"'

    WriteRegStr HKCU "Software\VideoHubApp3" "InstallDir" "$INSTDIR"

    WriteUninstaller "$INSTDIR\uninstall.exe"

    WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayName" "${APP_NAME}"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayVersion" "${APP_VERSION}"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "Publisher" "${APP_NAME}"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayIcon" '"$INSTDIR\${APP_EXE}",0'
    WriteRegStr HKCU "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
    WriteRegStr HKCU "${UNINSTALL_KEY}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
    WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoModify" 1
    WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoRepair" 1
SectionEnd

Section "Uninstall"
    SetShellVarContext current

    Delete "$SMPROGRAMS\${APP_NAME}.lnk"

    DeleteRegKey HKCU "Software\Classes\.vha2"
    DeleteRegKey HKCU "Software\Classes\${PROGID}"
    DeleteRegKey HKCU "${UNINSTALL_KEY}"
    DeleteRegKey HKCU "Software\VideoHubApp3"

    Delete "$INSTDIR\vha-desktop.exe"
    Delete "$INSTDIR\ffmpeg.exe"
    Delete "$INSTDIR\ffprobe.exe"
    Delete "$INSTDIR\onnxruntime.dll"
    Delete "$INSTDIR\onnxruntime_providers_shared.dll"
    Delete "$INSTDIR\uninstall.exe"

    ; Removes uninstall.exe itself along with the installed
    ; payload. Settings/hubs live outside the install dir (core
    ; config dir, or beside the exe only in portable layout,
    ; which the installer never produces) and are left untouched.
    RMDir /r "$INSTDIR"
SectionEnd

Function un.onInit
    ; Uninstaller language: reuse the installer's saved choice.
    !insertmacro MUI_UNGETLANGUAGE
FunctionEnd
