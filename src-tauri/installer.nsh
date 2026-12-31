; On uninstall, removes the automatic start of the iPhone server.
; It is kept during an update, or the phone would no longer find the PC.
!macro NSIS_HOOK_PREUNINSTALL
  ${If} $UpdateMode <> 1
    DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "io.github.offluke.lumeteca"
  ${EndIf}
!macroend
