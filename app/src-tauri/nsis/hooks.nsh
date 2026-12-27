; Custom NSIS hooks for Chaos Link.

!macro NSIS_HOOK_PREFINISHPAGE
  ; Leave the optional "Create desktop shortcut" checkbox unticked by default.
  !define MUI_FINISHPAGE_SHOWREADME_NOTCHECKED
!macroend

!macro NSIS_HOOK_PREINSTALL
  ; On upgrades or reinstalls, close any running Chaos Link cleanly so it withdraws
  ; its active room from the shared website before files are replaced.
  IfFileExists "$INSTDIR\${MAINBINARYNAME}.exe" 0 +2
    ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --quit'
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  ; Ask a running Chaos Link instance to withdraw from the website, kill cloudflared,
  ; release hooks, close WebView2, and exit cleanly before files are removed.
  IfFileExists "$INSTDIR\${MAINBINARYNAME}.exe" 0 +2
    ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --quit'
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $UpdateMode <> 1
    ; Remove our per-user autostart registry entry.
    DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "ChaosLink"

    ; Always remove logs, non-secret status, and WebView2 user data.
    ; Retry briefly in case a WebView2 subprocess is still flushing on shutdown.
    RMDir /r "$LOCALAPPDATA\ChaosLink-data"
    IfFileExists "$LOCALAPPDATA\ChaosLink-data\*.*" 0 +3
      Sleep 1000
      RMDir /r "$LOCALAPPDATA\ChaosLink-data"

    ; Remove settings, DPAPI secrets, and user screamer files when checkbox is ticked (default).
    ${If} $DeleteAppDataCheckboxState = 1
      RMDir /r "$APPDATA\ChaosLink"
    ${EndIf}
  ${EndIf}
!macroend
