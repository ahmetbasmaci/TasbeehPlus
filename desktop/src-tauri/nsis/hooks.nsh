!macro NSIS_HOOK_POSTINSTALL
  ; Enable launch at Windows login once (fresh install or upgrading from before 2.2.0).
  ; Once configured, the app's own setting controls the Run entry so future updates
  ; preserve a user's decision to turn it off.
  Push $R0
  ClearErrors
  ReadRegStr $R0 HKCU "${MANUPRODUCTKEY}" "AutoStartConfigured"
  ${If} ${Errors}
  ${OrIf} $R0 == ""
    WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "${PRODUCTNAME}" "$\"$INSTDIR\${MAINBINARYNAME}.exe$\" --autostart"
    WriteRegStr HKCU "${MANUPRODUCTKEY}" "AutoStartConfigured" "1"
  ${EndIf}
  Pop $R0
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ; Tauri removes the HKCU Run entry when not updating; clear our marker too so a
  ; later fresh reinstall starts with launch-on-startup enabled again.
  ${If} $UpdateMode <> 1
    DeleteRegValue HKCU "${MANUPRODUCTKEY}" "AutoStartConfigured"
    DeleteRegKey /ifempty HKCU "${MANUPRODUCTKEY}"
    DeleteRegKey /ifempty HKCU "${MANUKEY}"
  ${EndIf}
!macroend
