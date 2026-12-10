; SM Craft NSIS installer/uninstaller hooks

!macro NSIS_HOOK_PREUNINSTALL
  ; Clean up cached and per-instance SM Craft Client mod jars before deleting app binaries
  IfFileExists "$INSTDIR\solocraft-launcher.exe" 0 +2
    nsExec::ExecToLog '"$INSTDIR\solocraft-launcher.exe" --uninstall-client'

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
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  RMDir /r "$LOCALAPPDATA\SoloCraft-installer"
!macroend
