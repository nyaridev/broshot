; The Windows installer: installs Broshot, its Mirage helper, the engine and the model for this user only, and offers "Start
; Broshot with Windows" on its first page. It only hands that choice to the app, which saves it as its preference and owns
; the start entry (crates/broshot/src/system/start.rs).
;
; Build it with `build.bat`, or:
;   makensis /DVERSION=1.0.0 /DPROGRAM=<broshot.exe> /DHELPER=<broshot-mirage.exe> /DENGINE=<engine folder>
;     /DOUTPUT=<setup.exe> installer.nsi
; For a try beside an installed copy, also: /DNAME="BroshotTest" /DID=<id> /DENTRY=<id> /DMENU=<folder for the shortcut>,
; with a program built with BROSHOT_TEST_ID=<id>.
;
; /S installs without a window. /UPDATE is how the app updates itself: it waits for the running copy to quit, and opens
; the new one at the end.

Unicode true
SetCompressor /SOLID lzma
ManifestDPIAware true
RequestExecutionLevel user

!include MUI2.nsh
!include LogicLib.nsh
!include nsDialogs.nsh
!include FileFunc.nsh

!define /ifndef NAME "Broshot"
!define /ifndef ID "com.nyaridev.broshot"
!define /ifndef MENU "$SMPROGRAMS"
!define UNINSTALL "Software\Microsoft\Windows\CurrentVersion\Uninstall\${ID}"
; The app's data folder and the file where the choice waits, which the app takes once.
!define DATA "$APPDATA\${ID}"
!define CHOICE "start-with-system"
; Where Windows keeps what starts with it; the entry has the name the app gives it.
!define /ifndef ENTRY "${NAME}"
!define RUN "Software\Microsoft\Windows\CurrentVersion\Run"
!define RUN_APPROVED "Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run"

Name "${NAME}"
OutFile "${OUTPUT}"
InstallDir "$LOCALAPPDATA\Programs\${NAME}"
InstallDirRegKey HKCU "${UNINSTALL}" "InstallLocation"
BrandingText "${NAME} ${VERSION}"
VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "${NAME}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "FileDescription" "${NAME} setup"
VIAddVersionKey "LegalCopyright" "© 2026 nyaridev"

Var Updating
Var StartBox
; Empty until the page shows: updates and silent installs skip it, and hand nothing over.
Var Start

!define MUI_ICON "icon.ico"
!define MUI_UNICON "icon.ico"
!define MUI_WELCOMEPAGE_TEXT "This installs ${NAME} ${VERSION} for you, without asking for an administrator.$\r$\n$\r$\nOver an older version, your settings and screenshots stay as they are."
!define MUI_PAGE_CUSTOMFUNCTION_SHOW WelcomeShow
!define MUI_PAGE_CUSTOMFUNCTION_LEAVE WelcomeLeave
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\${NAME}.exe"
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

; Waits until a program can be replaced: while it runs, Windows keeps its file from being opened for writing. An update
; gives it time to quit; a person is asked to. The helper ends a moment after the app that started it.
!macro WaitForQuit PROGRAM_FILE
  StrCpy $1 0
  ${While} ${FileExists} "$INSTDIR\${PROGRAM_FILE}"
    ClearErrors
    FileOpen $0 "$INSTDIR\${PROGRAM_FILE}" a
    ${IfNot} ${Errors}
      FileClose $0
      ${Break}
    ${EndIf}
    ${If} $1 < 80
    ${AndIf} ${Silent}
      IntOp $1 $1 + 1
      Sleep 250
    ${ElseIf} ${Silent}
      SetErrorLevel 2
      Quit
    ${Else}
      MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "${NAME} is running. Quit it from its tray icon's menu, then click Retry." IDRETRY +2
      Quit
    ${EndIf}
  ${EndWhile}
!macroend

Function .onInit
  ClearErrors
  ${GetParameters} $0
  ${GetOptions} $0 "/UPDATE" $1
  ${IfNot} ${Errors}
    StrCpy $Updating "1"
  ${EndIf}
FunctionEnd

; The first page: the box under its text. Checked on a new PC; over an installed copy it shows what's set now.
Function WelcomeShow
  ${If} $Start == ""
    StrCpy $Start ${BST_CHECKED}
    ReadRegStr $0 HKCU "${UNINSTALL}" "UninstallString"
    ReadRegStr $1 HKCU "${RUN}" "${ENTRY}"
    ${If} $0 != ""
    ${AndIf} $1 == ""
      StrCpy $Start ${BST_UNCHECKED}
    ${EndIf}
  ${EndIf}
  ${NSD_CreateCheckbox} 120u 178u 195u 12u "Start ${NAME} with Windows"
  Pop $StartBox
  SetCtlColors $StartBox "" "FFFFFF"
  ${NSD_SetState} $StartBox $Start
FunctionEnd

Function WelcomeLeave
  ${NSD_GetState} $StartBox $Start
FunctionEnd

Section
  !insertmacro WaitForQuit "${NAME}.exe"
  !insertmacro WaitForQuit "broshot-mirage.exe"
  SetOutPath "$INSTDIR"
  File "/oname=${NAME}.exe" "${PROGRAM}"
  File "/oname=broshot-mirage.exe" "${HELPER}"
  File "/oname=LICENSE.txt" "..\LICENSE"
  SetOutPath "$INSTDIR\engine"
  File "${ENGINE}\cactus.dll"
  File "${ENGINE}\mirage.cact"
  File "${ENGINE}\README.txt"
  File "${ENGINE}\LICENSE-Cactus.txt"
  SetOutPath "$INSTDIR"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  ; Only in the Start menu. It gets no app id, as Rune gives the window none on Windows: both go by the program's path, so
  ; a pinned one and the running app are one taskbar button.
  CreateShortcut "${MENU}\${NAME}.lnk" "$INSTDIR\${NAME}.exe"
  WriteRegStr HKCU "${UNINSTALL}" "DisplayName" "${NAME}"
  WriteRegStr HKCU "${UNINSTALL}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTALL}" "DisplayIcon" "$INSTDIR\${NAME}.exe"
  WriteRegStr HKCU "${UNINSTALL}" "Publisher" "nyaridev"
  WriteRegStr HKCU "${UNINSTALL}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${UNINSTALL}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKCU "${UNINSTALL}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL}" "NoRepair" 1
  SectionGetSize 0 $0
  WriteRegDWORD HKCU "${UNINSTALL}" "EstimatedSize" $0

  ${If} $Start != ""
    CreateDirectory "${DATA}"
    FileOpen $R9 "${DATA}\${CHOICE}" w
    ${If} $Start == ${BST_CHECKED}
      FileWrite $R9 "1"
    ${Else}
      FileWrite $R9 "0"
    ${EndIf}
    FileClose $R9
  ${EndIf}

  ${If} $Updating == "1"
    Exec '"$INSTDIR\${NAME}.exe"'
  ${EndIf}
SectionEnd

; Leaves the settings, the catalog with the tags added by hand, and every screenshot.
Section Uninstall
  !insertmacro WaitForQuit "${NAME}.exe"
  !insertmacro WaitForQuit "broshot-mirage.exe"
  Delete "$INSTDIR\${NAME}.exe"
  Delete "$INSTDIR\broshot-mirage.exe"
  Delete "$INSTDIR\LICENSE.txt"
  Delete "$INSTDIR\engine\cactus.dll"
  Delete "$INSTDIR\engine\mirage.cact"
  Delete "$INSTDIR\engine\README.txt"
  Delete "$INSTDIR\engine\LICENSE-Cactus.txt"
  RMDir "$INSTDIR\engine"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  Delete "${MENU}\${NAME}.lnk"
  DeleteRegKey HKCU "${UNINSTALL}"
  DeleteRegValue HKCU "${RUN}" "${ENTRY}"
  DeleteRegValue HKCU "${RUN_APPROVED}" "${ENTRY}"
SectionEnd
