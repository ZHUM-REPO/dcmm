; Deadlock Custom Mod Manager (DCMM): Windows installer, plain NSIS 3.
;
; This is the installer that build-installer.sh produces from an already built
; dcmm.exe. It needs nothing beyond stock NSIS, so it also builds on Linux.
; (`npm run tauri build` on Windows produces Tauri's own installer instead.)
;
; It installs for the current user only: no administrator rights, nothing
; outside the user profile.
;
;   makensis -DVERSION=0.1.0 -DAPP_DIR=<folder with dcmm.exe> \
;            -DICON=<icon.ico> -DOUT_FILE=<setup.exe> installer.nsi
;
; Silent use:  DCMM-setup.exe /S          dcmm-uninstall.exe /S
; (a silent uninstall keeps the user's DCMM data)
;
; Update mode: DCMM-setup.exe /S /UPDATE
; This is how DCMM updates itself (src-tauri/src/services/updater.rs): the
; setup waits for the running DCMM to close, installs over it, adds no desktop
; shortcut that was not there before, and starts DCMM again, also when the
; installation failed, so the user is never left without a window.

Unicode true
Target amd64-unicode
ManifestDPIAware true
ManifestSupportedOS all
SetCompressor /SOLID lzma
RequestExecutionLevel user

!ifndef VERSION
  !error "pass -DVERSION=x.y.z"
!endif
; The same with all four numbers, as Windows wants it.
!ifndef FILE_VERSION
  !define FILE_VERSION "${VERSION}.0"
!endif
!ifndef APP_DIR
  !error "pass -DAPP_DIR=<folder that holds dcmm.exe>"
!endif
!ifndef OUT_FILE
  !define OUT_FILE "DCMM-${VERSION}-setup.exe"
!endif

!define PRODUCT      "Deadlock Custom Mod Manager"
!define SHORT_NAME   "DCMM"
!define EXE_NAME     "dcmm.exe"
!define UNINST_NAME  "dcmm-uninstall.exe"
; Tauri's app identifier: the name of the app's folders under %APPDATA% and
; %LOCALAPPDATA%.
!define IDENTIFIER   "com.dcmm.modmanager"
!define UNINST_KEY   "Software\Microsoft\Windows\CurrentVersion\Uninstall\${SHORT_NAME}"
!define APP_KEY      "Software\${SHORT_NAME}"
!define WEBVIEW2_ID  "{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"
!define WEBVIEW2_URL "https://go.microsoft.com/fwlink/p/?LinkId=2124703"

Name "${PRODUCT}"
OutFile "${OUT_FILE}"
InstallDir "$LOCALAPPDATA\Programs\${SHORT_NAME}"
InstallDirRegKey HKCU "${APP_KEY}" "InstallDir"
BrandingText "${SHORT_NAME} ${VERSION} · unofficial, not affiliated with Valve"
ShowInstDetails show
ShowUninstDetails show

VIProductVersion "${FILE_VERSION}"
VIAddVersionKey "ProductName"     "${PRODUCT}"
VIAddVersionKey "FileDescription" "${PRODUCT} setup"
VIAddVersionKey "FileVersion"     "${VERSION}"
VIAddVersionKey "ProductVersion"  "${VERSION}"
VIAddVersionKey "LegalCopyright"  "MIT licensed. Deadlock is a trademark of Valve Corporation."

!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "FileFunc.nsh"

!ifdef ICON
  !define MUI_ICON   "${ICON}"
  !define MUI_UNICON "${ICON}"
!endif
!define MUI_ABORTWARNING
!define MUI_WELCOMEPAGE_TEXT "This installs ${PRODUCT} ${VERSION} for your Windows account. No administrator rights are needed.$\r$\n$\r$\n${SHORT_NAME} is an unofficial, community tool and is not affiliated with Valve.$\r$\n$\r$\nClose ${SHORT_NAME} before you continue if it is running."
!define MUI_FINISHPAGE_RUN "$INSTDIR\${EXE_NAME}"
!define MUI_FINISHPAGE_RUN_TEXT "Start ${SHORT_NAME} now"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "English"

; "1" when started with /UPDATE.
Var Updating

; ---------------------------------------------------------------------------
; Waits until the program file can be written, i.e. DCMM is not running.
; In a silent run a locked file ends the run with exit code 2.
!macro WAIT_UNTIL_CLOSED
  StrCpy $1 0
  ${Do}
    ${IfNot} ${FileExists} "$INSTDIR\${EXE_NAME}"
      ${Break}
    ${EndIf}
    ClearErrors
    FileOpen $0 "$INSTDIR\${EXE_NAME}" a
    ${IfNot} ${Errors}
      FileClose $0
      ${Break}
    ${EndIf}
    ${If} ${Silent}
      ; DCMM starts the setup and then closes: give it half a minute.
      IntOp $1 $1 + 1
      ${If} $1 > 60
        SetErrorLevel 2
        Abort "${SHORT_NAME} is running."
      ${EndIf}
      Sleep 500
      ${Continue}
    ${EndIf}
    MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "${SHORT_NAME} is still running.$\r$\n$\r$\nClose it, then choose Retry." IDRETRY +2
    Abort "${SHORT_NAME} is running."
  ${Loop}
!macroend

; ---------------------------------------------------------------------------
Section "${SHORT_NAME} (required)" SecApp
  SectionIn RO
  SetShellVarContext current
  !insertmacro WAIT_UNTIL_CLOSED

  SetOutPath "$INSTDIR"
  SetOverwrite on
  File "${APP_DIR}\${EXE_NAME}"
  ; Builds made with the GNU toolchain load WebView2 through this DLL; MSVC
  ; builds have it linked in and ship without the file.
  File /nonfatal "${APP_DIR}\WebView2Loader.dll"

  WriteUninstaller "$INSTDIR\${UNINST_NAME}"

  CreateShortcut "$SMPROGRAMS\${SHORT_NAME}.lnk" "$INSTDIR\${EXE_NAME}" "" "$INSTDIR\${EXE_NAME}" 0 SW_SHOWNORMAL "" "${PRODUCT}"

  WriteRegStr HKCU "${APP_KEY}" "InstallDir" "$INSTDIR"
  WriteRegStr HKCU "${APP_KEY}" "Version" "${VERSION}"

  WriteRegStr   HKCU "${UNINST_KEY}" "DisplayName"          "${PRODUCT}"
  WriteRegStr   HKCU "${UNINST_KEY}" "DisplayVersion"       "${VERSION}"
  WriteRegStr   HKCU "${UNINST_KEY}" "Publisher"            "${SHORT_NAME} (community project)"
  WriteRegStr   HKCU "${UNINST_KEY}" "DisplayIcon"          "$INSTDIR\${EXE_NAME},0"
  WriteRegStr   HKCU "${UNINST_KEY}" "InstallLocation"      "$INSTDIR"
  WriteRegStr   HKCU "${UNINST_KEY}" "UninstallString"      '"$INSTDIR\${UNINST_NAME}"'
  WriteRegStr   HKCU "${UNINST_KEY}" "QuietUninstallString" '"$INSTDIR\${UNINST_NAME}" /S'
  WriteRegDWORD HKCU "${UNINST_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINST_KEY}" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  IntFmt $0 "0x%08X" $0
  WriteRegDWORD HKCU "${UNINST_KEY}" "EstimatedSize" "$0"
SectionEnd

Section "Desktop shortcut" SecDesktop
  SetShellVarContext current
  CreateShortcut "$DESKTOP\${SHORT_NAME}.lnk" "$INSTDIR\${EXE_NAME}" "" "$INSTDIR\${EXE_NAME}" 0 SW_SHOWNORMAL "" "${PRODUCT}"
SectionEnd

!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
  !insertmacro MUI_DESCRIPTION_TEXT ${SecApp}     "The program, a Start menu entry and an uninstaller."
  !insertmacro MUI_DESCRIPTION_TEXT ${SecDesktop} "A ${SHORT_NAME} icon on the desktop."
!insertmacro MUI_FUNCTION_DESCRIPTION_END

; DCMM's window is drawn by the WebView2 runtime. Windows 11 ships it and most
; Windows 10 machines have it; without it the program cannot start, so say so
; here instead of leaving the user with a window that never appears.
Function .onInit
  StrCpy $Updating 0
  ${GetParameters} $R0
  ClearErrors
  ${GetOptions} $R0 "/UPDATE" $R1
  ${IfNot} ${Errors}
    StrCpy $Updating 1
    ; Keep the desktop as the user left it.
    SetShellVarContext current
    ${IfNot} ${FileExists} "$DESKTOP\${SHORT_NAME}.lnk"
      SectionSetFlags ${SecDesktop} 0
    ${EndIf}
  ${EndIf}
  ClearErrors

  SetRegView 64
  ReadRegStr $0 HKLM "SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\${WEBVIEW2_ID}" "pv"
  ${If} $0 == ""
  ${OrIf} $0 == "0.0.0.0"
    ReadRegStr $0 HKLM "SOFTWARE\Microsoft\EdgeUpdate\Clients\${WEBVIEW2_ID}" "pv"
  ${EndIf}
  ${If} $0 == ""
  ${OrIf} $0 == "0.0.0.0"
    ReadRegStr $0 HKCU "Software\Microsoft\EdgeUpdate\Clients\${WEBVIEW2_ID}" "pv"
  ${EndIf}
  ${If} $0 == ""
  ${OrIf} $0 == "0.0.0.0"
    ${IfNot} ${Silent}
      MessageBox MB_YESNOCANCEL|MB_ICONEXCLAMATION "${SHORT_NAME} needs the Microsoft Edge WebView2 Runtime, which was not found on this PC.$\r$\n$\r$\nYes: open Microsoft's download page (install it, then run this setup again).$\r$\nNo: install ${SHORT_NAME} anyway.$\r$\nCancel: quit." IDNO continue IDCANCEL quit
      ExecShell "open" "${WEBVIEW2_URL}"
      quit:
      Abort
      continue:
    ${EndIf}
  ${EndIf}
FunctionEnd

; After an update DCMM is started again, whether the installation worked or
; not (after a failure the previous version is still in place).
Function .onInstSuccess
  ${If} $Updating == 1
    Exec '"$INSTDIR\${EXE_NAME}"'
  ${EndIf}
FunctionEnd

Function .onInstFailed
  ${If} $Updating == 1
  ${AndIf} ${FileExists} "$INSTDIR\${EXE_NAME}"
    Exec '"$INSTDIR\${EXE_NAME}"'
  ${EndIf}
FunctionEnd

; ---------------------------------------------------------------------------
Function un.onInit
  ${IfNot} ${Silent}
    MessageBox MB_OKCANCEL|MB_ICONINFORMATION "Uninstalling ${SHORT_NAME} does not change your Deadlock folder.$\r$\n$\r$\nTo put the game back exactly as it was, cancel now, open ${SHORT_NAME} and use:$\r$\n  1. Mods Library > Remove all mods$\r$\n  2. Crosshairs > Remove from game (if you applied one)$\r$\n  3. Settings > Game > Load mods (gameinfo.gi) > off$\r$\n$\r$\nContinue uninstalling?" IDOK +2
    Abort
  ${EndIf}
FunctionEnd

Section "Uninstall"
  SetShellVarContext current
  !insertmacro WAIT_UNTIL_CLOSED

  ; Places the Server Picker closed to Deadlock would stay closed for good, so
  ; the program takes its firewall rules away first. Windows asks for that;
  ; without any rules it does nothing and nobody is asked.
  ${IfNot} ${Silent}
    ExecWait '"$INSTDIR\${EXE_NAME}" --firewall-open-all' $0
    ${If} $0 != 0
      MessageBox MB_OK|MB_ICONEXCLAMATION "The places you blocked in ${SHORT_NAME}'s Server Picker stay blocked for Deadlock.$\r$\n$\r$\nTo open them, delete the rules named DCMM Server Picker in Windows Defender Firewall, under Outbound Rules."
    ${EndIf}
  ${EndIf}

  Delete "$INSTDIR\${EXE_NAME}"
  Delete "$INSTDIR\WebView2Loader.dll"
  Delete "$INSTDIR\${UNINST_NAME}"
  ; Only removed when empty: a "dcmm-data" folder someone placed next to the
  ; program (portable mode) is theirs and stays.
  RMDir "$INSTDIR"

  Delete "$SMPROGRAMS\${SHORT_NAME}.lnk"
  Delete "$DESKTOP\${SHORT_NAME}.lnk"

  DeleteRegKey HKCU "${UNINST_KEY}"
  DeleteRegKey HKCU "${APP_KEY}"
  ; Windows forgets this one by itself when somebody signs out (services/ending.rs).
  DeleteRegKey HKCU "Software\DCMM session"
  ; The "dcmm:" link scheme, which the program registers itself when it starts.
  ; Removed only if it still points at this installation.
  ; (The program writes exactly: "<path>\dcmm.exe" "%1". NSIS compares
  ; strings without regard to case.)
  ReadRegStr $0 HKCU "Software\Classes\dcmm\shell\open\command" ""
  ${If} $0 == '"$INSTDIR\${EXE_NAME}" "%1"'
    DeleteRegKey HKCU "Software\Classes\dcmm"
  ${EndIf}
  ; How Windows calls ${SHORT_NAME} above its notifications.
  DeleteRegKey HKCU "Software\Classes\AppUserModelId\${IDENTIFIER}"

  ${IfNot} ${Silent}
    MessageBox MB_YESNO|MB_ICONQUESTION|MB_DEFBUTTON2 "Also delete your ${SHORT_NAME} data?$\r$\n$\r$\nThat is your installed mods, profiles, settings, backups and logs in:$\r$\n  $APPDATA\${IDENTIFIER}$\r$\n  $LOCALAPPDATA\${IDENTIFIER}$\r$\n$\r$\nMod files you moved to another folder (Settings > Storage) stay there.$\r$\n$\r$\nChoose No to keep them for a later reinstall." IDNO keep_data
    RMDir /r "$APPDATA\${IDENTIFIER}"
    RMDir /r "$LOCALAPPDATA\${IDENTIFIER}"
    keep_data:
  ${EndIf}
SectionEnd
