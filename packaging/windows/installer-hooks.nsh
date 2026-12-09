; SkillPort 2.0 NSIS installer hooks (ticket W3-01, spec §6.3 item 4).
;
; Not part of the vendored tauri-bundler template: installer.nsi includes this
; file through `installer_hooks` before it defines PRODUCTNAME, BUNDLEID and
; INSTALLMODE, so those defines are only used inside the macro bodies, which
; expand where the template inserts them.
;
; 1.x kept its WebView2 profile (localStorage, caches) in
; %LOCALAPPDATA%\<identifier>\EBWebView. GPUI never reads it (1.1.4 copies the
; preferences that matter into SQLite settings, spec §6.2), so install and
; upgrade delete it. The app data directory is never touched.

!macro SKILLPORT_DELETE_LEGACY_WEBVIEW_DATA
  !if "${INSTALLMODE}" != "currentUser"
    !error "SkillPort deletes $LOCALAPPDATA\${BUNDLEID}\EBWebView, which is the user's folder only in a currentUser install"
  !endif
  Push $0
  StrCpy $0 0
  ; CheckIfAppIsRunning has already closed the old skillport.exe; its WebView2
  ; child processes can hold files for a moment longer, so retry briefly.
  ${Do}
    RMDir /r "$LOCALAPPDATA\${BUNDLEID}\EBWebView"
    ${IfNot} ${FileExists} "$LOCALAPPDATA\${BUNDLEID}\EBWebView\*.*"
      ${Break}
    ${EndIf}
    IntOp $0 $0 + 1
    ${If} $0 >= 5
      DetailPrint "Could not delete $LOCALAPPDATA\${BUNDLEID}\EBWebView"
      ${Break}
    ${EndIf}
    Sleep 500
  ${Loop}
  ; Removes the parent only when nothing else is left in it.
  RMDir "$LOCALAPPDATA\${BUNDLEID}"
  Pop $0
!macroend

; 1.x installed release-signature-verifier.exe next to the app because it was a
; bin target of the Tauri package. It is a release tool, so 2.0 does not ship it.
; An /UPDATE or silent upgrade does not run the 1.x uninstaller, so delete the
; 1.x copy here; otherwise it would stay behind after the 2.0 uninstall.
!macro SKILLPORT_DELETE_LEGACY_BINARIES
  Delete "$INSTDIR\release-signature-verifier.exe"
!macroend

!macro NSIS_HOOK_POSTINSTALL
  !insertmacro SKILLPORT_DELETE_LEGACY_WEBVIEW_DATA
  !insertmacro SKILLPORT_DELETE_LEGACY_BINARIES
!macroend
