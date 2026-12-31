; Alla disinstallazione toglie l'avvio automatico del server per iPhone.
; Durante un aggiornamento resta, altrimenti il telefono non troverebbe più il PC.
!macro NSIS_HOOK_PREUNINSTALL
  ${If} $UpdateMode <> 1
    DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "io.github.offluke.lumeteca"
  ${EndIf}
!macroend
