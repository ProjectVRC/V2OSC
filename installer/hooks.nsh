; Tauri puts this at the top of its installer script (installerHooks in tauri.conf.json).
;
; Tauri installs into %LOCALAPPDATA%\V2OSC, after the name of the app. The older Python edition keeps its private
; settings there, and has its program in %LOCALAPPDATA%\Programs\V2OSC. Neither may get files of this edition or lose
; any, so this chooses another folder. There is no setting for it.

!define V2OSC_FOLDER "$LOCALAPPDATA\Programs\V2OSC-Rust"
; The settings of this edition, see folder() in src/store.rs.
!define V2OSC_SETTINGS "$LOCALAPPDATA\V2OSC-Rust"

Var V2oscPath
Var V2oscStart
Var V2oscTaken ; 1 when $INSTDIR is a folder that can't be used

!macro V2oscCheckFolder FOLDER
  StrLen $V2oscStart "${FOLDER}\"
  StrCpy $V2oscStart $V2oscPath $V2oscStart
  ${If} $V2oscStart == "${FOLDER}\" ; in any case of letters
    StrCpy $V2oscTaken 1
  ${EndIf}
!macroend

Function V2oscCheck
  StrCpy $V2oscTaken 0
  ; Without "..", forward slashes and dots or spaces at the end, which Windows leaves out. $0 is put back.
  Push $0
  System::Call 'kernel32::GetFullPathNameW(w "$INSTDIR", i ${NSIS_MAX_STRLEN}, w .r0, p 0)'
  StrCpy $V2oscPath "$0\"
  Pop $0
  !insertmacro V2oscCheckFolder "$LOCALAPPDATA\V2OSC"
  !insertmacro V2oscCheckFolder "$LOCALAPPDATA\Programs\V2OSC"
  !insertmacro V2oscCheckFolder "${V2OSC_SETTINGS}"
FunctionEnd

Function V2oscMoveFolder
  Call V2oscCheck
  ${If} $V2oscTaken = 1
    StrCpy $INSTDIR "${V2OSC_FOLDER}"
  ${EndIf}
FunctionEnd

; Before the first page, so the folder page starts with the right folder.
!define MUI_CUSTOMFUNCTION_GUIINIT V2oscMoveFolder

; Turns off the Install button while one of those folders is chosen.
Function .onVerifyInstDir
  Call V2oscCheck
  ${If} $V2oscTaken = 1
    Abort
  ${EndIf}
FunctionEnd
!define MUI_DIRECTORYPAGE_TEXT_TOP "Setup will install V2OSC in the following folder. To install in a different folder, click Browse. You can't choose the folders of the older Python edition, or the one with your settings."

; Silent installs have no pages. Sections run in the order they are written, so this one comes before Tauri's own, which
; opens the folder before its first hook.
Section
  Call V2oscMoveFolder
SectionEnd

; Both editions are called V2OSC, and a shortcut of the same name would replace the older one's. Uninstalling the Python
; edition would then remove ours. So startMenuFolder gives ours a folder. This remembers the one you choose, or
; uninstalling would only look in the usual one.
!define MUI_STARTMENUPAGE_REGISTRY_ROOT HKCU
!define MUI_STARTMENUPAGE_REGISTRY_KEY "Software\v2osc\V2OSC"
!define MUI_STARTMENUPAGE_REGISTRY_VALUENAME "Start Menu Folder"

; "Delete the application data" is off until you tick it. Tauri itself only knows the folder of the window's browser.
!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
    RMDir /r "${V2OSC_SETTINGS}"
  ${EndIf}
!macroend
