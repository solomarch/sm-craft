Unicode true
!include "MUI2.nsh"
!include "LogicLib.nsh"

!ifndef APP_VERSION
  !define APP_VERSION "1.8.15"
!endif
!ifndef BINARY_PATH
  !define BINARY_PATH "..\..\target\release\smcraft-ui.exe"
!endif
!ifndef ICON_PATH
  !define ICON_PATH "..\assets\icon.ico"
!endif
!ifndef OUT_FILE
  !define OUT_FILE "..\..\SM.Craft_${APP_VERSION}_x64-setup.exe"
!endif

Name "SM Craft"
OutFile "${OUT_FILE}"
InstallDir "$LOCALAPPDATA\SM Craft"
InstallDirRegKey HKCU "Software\SM Craft" "InstallDir"
RequestExecutionLevel user
SetCompressor /SOLID lzma

!define MUI_ICON "${ICON_PATH}"
!define MUI_UNICON "${ICON_PATH}"

!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

Section "SM Craft"
  ; Ask any running launcher to close gracefully and wait up to 4s before replacing the binary
  nsExec::ExecToLog 'taskkill /IM smcraft-ui.exe'
  StrCpy $0 0
  ${DoWhile} $0 < 16
    nsExec::ExecToStack 'cmd /C tasklist /FI "IMAGENAME eq smcraft-ui.exe" /NH | find /I "smcraft-ui.exe"'
    Pop $1
    Pop $2
    ${If} $1 != 0
      ${ExitDo}
    ${EndIf}
    Sleep 250
    IntOp $0 $0 + 1
  ${Loop}
  ${If} $0 >= 16
    nsExec::ExecToLog 'taskkill /F /IM smcraft-ui.exe'
    Sleep 300
  ${EndIf}

  SetOutPath "$INSTDIR"
  File "/oname=smcraft-ui.exe" "${BINARY_PATH}"
  File "/oname=icon.ico" "${ICON_PATH}"

  WriteRegStr HKCU "Software\SM Craft" "InstallDir" "$INSTDIR"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\SM Craft" "DisplayName" "SM Craft"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\SM Craft" "DisplayVersion" "${APP_VERSION}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\SM Craft" "Publisher" "SoLoMarch"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\SM Craft" "DisplayIcon" "$INSTDIR\icon.ico"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\SM Craft" "UninstallString" '"$INSTDIR\uninstall.exe"'

  CreateShortcut "$SMPROGRAMS\SM Craft.lnk" "$INSTDIR\smcraft-ui.exe" "" "$INSTDIR\icon.ico" 0
  WriteUninstaller "$INSTDIR\uninstall.exe"
SectionEnd

Section "Uninstall"
  IfFileExists "$INSTDIR\smcraft-ui.exe" 0 +2
    nsExec::ExecToLog '"$INSTDIR\smcraft-ui.exe" --uninstall-client'

  Delete "$APPDATA\SoloCraft\client\solocraft-client-*.jar"
  Delete "$APPDATA\SoloCraft\client\solocraft-client-*.jar.part"

  ClearErrors
  FindFirst $0 $1 "$APPDATA\SoloCraft\instances\*"
  ${If} $1 != ""
    ${Do}
      ${If} $1 != "."
      ${AndIf} $1 != ".."
        Delete "$APPDATA\SoloCraft\instances\$1\.minecraft\mods\solocraft-client.jar"
        Delete "$APPDATA\SoloCraft\instances\$1\.minecraft\mods\solocraft-client.jar.disabled"
      ${EndIf}
      FindNext $0 $1
    ${LoopUntil} ${Errors}
    FindClose $0
  ${EndIf}

  Delete "$SMPROGRAMS\SM Craft.lnk"
  Delete "$INSTDIR\smcraft-ui.exe"
  Delete "$INSTDIR\icon.ico"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  RMDir /r "$LOCALAPPDATA\SoloCraft-installer"

  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\SM Craft"
  DeleteRegKey HKCU "Software\SM Craft"
SectionEnd
