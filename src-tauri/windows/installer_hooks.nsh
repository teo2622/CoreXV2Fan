; Core X V2 Fan - NSIS installer hooks (tauri.conf.json > bundle.windows.nsis.installerHooks)
;
; Written for Tauri's template: tauri-bundler 2.11.1 (tauri-cli 2.13.1),
; src/bundle/windows/nsis/installer.nsi. When Tauri is updated, check the assumptions below
; against the template again.
;
; What it does:
;  1. Default install folder: %LOCALAPPDATA%\Programs\CoreXV2Fan (the template's is
;     %LOCALAPPDATA%\CoreXV2Fan). A folder given with /D= or used by an earlier install stays.
;  2. Skips the template's "uninstall the old one first" page; a new version is always installed
;     over the old one. The page would run 1.1's "CoreXV2Fan.exe --kaldir" command and, with 2.x,
;     the uninstall.exe that deletes the Run entry.
;  3. If the installed version is 1.1: closes it and renames its exe to CoreXV2Fan_v1.exe.bak. If
;     the installation fails after that, the .bak is put back (.onInstFailed).
;  4. Points 1.1's shortcuts and its Run entry (if any) to 2.x.
;  5. A real uninstall also deletes the .bak file and the app's theme-colored icons.
;  6. Tells Windows that the exe has changed; otherwise the desktop and the taskbar keep showing
;     the previous version's icon from the cache.
;
; What it does not do: %APPDATA%\CoreXV2Fan (settings, log) is never deleted. In a real uninstall
; the template itself deletes the Run entry ("Section Uninstall", $UpdateMode <> 1).
;
; This file is read at the top of the template, before its "Var" and "!define" lines. So the
; template's variables (such as $CmdLineInstallDir) can only be used inside macros, which are
; expanded later.

; 1.1's fixed install folder and the default of 2.x
; (only test scripts pass another folder)
!ifndef COREX_DIR
  !define COREX_DIR "$LOCALAPPDATA\Programs\CoreXV2Fan"
!endif
!define COREX_EXE "${COREX_DIR}\CoreXV2Fan.exe"
!define COREX_BACKUP "CoreXV2Fan_v1.exe.bak"
!define COREX_BACKUP_PATH "${COREX_DIR}\${COREX_BACKUP}"
!define COREX_OLD_SHORTCUT "Core X V2 Fan.lnk"
!define COREX_UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\CoreXV2Fan"
!define COREX_RUN "Software\Microsoft\Windows\CurrentVersion\Run"

; Called at the end of .onGUIInit: after .onInit, before the first page
!define MUI_CUSTOMFUNCTION_GUIINIT CoreXOnWindowOpen

Var CoreXOldEntry       ; 1 if the uninstall entry is 1.1's
Var CoreXEntryKb        ; size in 1.1's entry (KB)
Var CoreXExeKind        ; COREX_EXE: 0 missing, 1 version 2 or later, 2 no version info or older
Var CoreXIsReal11       ; 1 if COREX_EXE is certainly an intact 1.1
Var CoreXBackupFailed   ; 1 if 1.1 could not be backed up
Var CoreXRestore        ; 1 if the .bak should be put back when the installation fails
Var CoreXRestoreResult  ; 1 put back, 2 could not, 0 nothing to do
Var CoreXPath
Var CoreXSize
Var CoreXSize2
Var CoreXVersionHigh
Var CoreXVersionLow
Var CoreXPid
Var CoreXFile
Var CoreXText
Var CoreXPos
Var CoreXPart
Var CoreXFound

; Writes the process id in oturum.json ({"url": "...", "pid": 1234}), 1.1's session file, to
; $CoreXPid; leaves it empty if the file is missing or the number cannot be read.
Function CoreXReadPid
  StrCpy $CoreXPid ""
  ClearErrors
  FileOpen $CoreXFile "$APPDATA\CoreXV2Fan\oturum.json" r
  IfErrors done
  FileRead $CoreXFile $CoreXText
  FileClose $CoreXFile

  StrCpy $CoreXPos 0
  search:
    StrCpy $CoreXPart $CoreXText 6 $CoreXPos
    StrCmp $CoreXPart "" done
    StrCmp $CoreXPart '"pid":' found
    IntOp $CoreXPos $CoreXPos + 1
    Goto search

  found:
  IntOp $CoreXPos $CoreXPos + 6
  digit:
    StrCpy $CoreXPart $CoreXText 1 $CoreXPos
    IntOp $CoreXPos $CoreXPos + 1
    StrCmp $CoreXPart " " digit
    StrCmp $CoreXPart "" done
    ${StrLoc} $CoreXFound "0123456789" $CoreXPart ">"
    StrCmp $CoreXFound "" done
    StrCpy $CoreXPid "$CoreXPid$CoreXPart"
    Goto digit

  done:
  ClearErrors
FunctionEnd

; Writes the size in bytes of the path on the stack to $CoreXSize; empty if the file is missing or unreadable.
Function CoreXReadSize
  Pop $CoreXPath
  StrCpy $CoreXSize ""
  ClearErrors
  FileOpen $CoreXFile $CoreXPath r
  ${IfNot} ${Errors}
    FileSeek $CoreXFile 0 END $CoreXSize
    FileClose $CoreXFile
  ${EndIf}
  ClearErrors
FunctionEnd

; Does the uninstall entry belong to 1.1 ("CoreXV2Fan.exe" --kaldir), and which size did 1.1 write?
; (1.1's installer: EstimatedSize = exe size // 1024)
Function CoreXReadEntry
  StrCpy $CoreXOldEntry 0
  StrCpy $CoreXEntryKb ""
  ReadRegStr $CoreXText HKCU "${COREX_UNINSTALL_KEY}" "UninstallString"
  StrCpy $CoreXPart $CoreXText "" -8
  ${If} $CoreXPart == "--kaldir"
    StrCpy $CoreXOldEntry 1
    ReadRegDWORD $CoreXEntryKb HKCU "${COREX_UNINSTALL_KEY}" "EstimatedSize"
  ${EndIf}
  ClearErrors
FunctionEnd

; What is COREX_EXE? 1.1's (PyInstaller) has no version info, 2.x's is 2.0.0.0 or later.
; A half-written copy has no readable version info either; to tell it from 1.1, the size is
; compared with the one 1.1 recorded itself.
Function CoreXCheckExe
  StrCpy $CoreXExeKind 0
  StrCpy $CoreXIsReal11 0
  ${If} ${FileExists} "${COREX_EXE}"
    StrCpy $CoreXExeKind 2
    ClearErrors
    GetDLLVersion "${COREX_EXE}" $CoreXVersionHigh $CoreXVersionLow
    ${IfNot} ${Errors}
      IntOp $CoreXVersionHigh $CoreXVersionHigh >> 16
      ${If} $CoreXVersionHigh >= 2
        StrCpy $CoreXExeKind 1
      ${EndIf}
    ${EndIf}
    ClearErrors

    ${If} $CoreXExeKind = 2
    ${AndIf} $CoreXOldEntry = 1
      Push "${COREX_EXE}"
      Call CoreXReadSize
      ${If} $CoreXSize != ""
        IntOp $CoreXSize $CoreXSize / 1024
        ${If} $CoreXSize == $CoreXEntryKb
          StrCpy $CoreXIsReal11 1
        ${EndIf}
      ${EndIf}
    ${EndIf}
  ${EndIf}
FunctionEnd

; Renames 1.1 to .bak before the new exe is copied. An existing .bak is replaced only if the current
; exe is certainly an intact 1.1; if an earlier attempt was interrupted, the .bak is the intact one.
Function CoreXMakeBackup
  StrCpy $CoreXBackupFailed 0
  StrCpy $CoreXRestore 0

  ${If} $CoreXExeKind = 2
    ${If} $CoreXIsReal11 = 1
      Delete "${COREX_BACKUP_PATH}"
    ${EndIf}

    ${If} ${FileExists} "${COREX_BACKUP_PATH}"
      ${If} $CoreXIsReal11 = 1
        StrCpy $CoreXBackupFailed 1 ; the old .bak could not be deleted
      ${ElseIf} $CoreXOldEntry = 1
        StrCpy $CoreXRestore 1 ; the exe is incomplete, the .bak is intact
      ${EndIf}
      ClearErrors
      Return
    ${EndIf}

    ClearErrors
    Rename "${COREX_EXE}" "${COREX_BACKUP_PATH}"
    ${If} ${Errors}
      ; If it cannot be renamed, it is copied and the size of the copy is checked
      Push "${COREX_EXE}"
      Call CoreXReadSize
      StrCpy $CoreXSize2 $CoreXSize
      CopyFiles /SILENT "${COREX_EXE}" "${COREX_BACKUP_PATH}"
      Push "${COREX_BACKUP_PATH}"
      Call CoreXReadSize
      ${If} $CoreXSize == ""
      ${OrIf} $CoreXSize != $CoreXSize2
        Delete "${COREX_BACKUP_PATH}"
        StrCpy $CoreXBackupFailed 1
        ClearErrors
        Return
      ${EndIf}
    ${EndIf}
    StrCpy $CoreXRestore 1
  ${ElseIf} $CoreXExeKind = 0
  ${AndIf} $CoreXOldEntry = 1
  ${AndIf} ${FileExists} "${COREX_BACKUP_PATH}"
    StrCpy $CoreXRestore 1 ; an earlier attempt was interrupted
  ${EndIf}
  ClearErrors
FunctionEnd

; The installation failed: puts the .bak back. At this point the registry, the shortcuts and the Run
; entry still belong to 1.1; the template writes them after the exe is copied.
Function CoreXPutBack
  StrCpy $CoreXRestoreResult 0
  ${If} $CoreXRestore <> 1
    Return
  ${EndIf}
  StrCpy $CoreXRestore 0

  Push "${COREX_BACKUP_PATH}"
  Call CoreXReadSize
  StrCpy $CoreXSize2 $CoreXSize
  ${If} $CoreXSize2 == ""
    StrCpy $CoreXRestoreResult 2
    Return
  ${EndIf}

  ; If the backup was made by copying, 1.1 may still be in place
  Push "${COREX_EXE}"
  Call CoreXReadSize
  ${If} $CoreXSize != $CoreXSize2
    Delete "${COREX_EXE}"
    ClearErrors
    Rename "${COREX_BACKUP_PATH}" "${COREX_EXE}"
    ${If} ${Errors}
      CopyFiles /SILENT "${COREX_BACKUP_PATH}" "${COREX_EXE}"
    ${EndIf}
    Push "${COREX_EXE}"
    Call CoreXReadSize
  ${EndIf}

  ${If} $CoreXSize == $CoreXSize2
    StrCpy $CoreXRestoreResult 1
  ${Else}
    StrCpy $CoreXRestoreResult 2
  ${EndIf}
  ClearErrors
FunctionEnd

; LangString is not used because the language tables load after this file (1055 = Turkish)
!macro CoreXMessage tr en
  ${If} $LANGUAGE = 1055
    MessageBox MB_OK|MB_ICONEXCLAMATION "${tr}" /SD IDOK
  ${Else}
    MessageBox MB_OK|MB_ICONEXCLAMATION "${en}" /SD IDOK
  ${EndIf}
!macroend

; NSIS calls this after a failed installation while the window closes, or right away in a silent one.
; Cancel is disabled during the copy, so .onUserAbort has nothing to do. The WebView2 section runs
; before "Section Install": if it fails, nothing has changed yet.
Function .onInstFailed
  Call CoreXPutBack
  ${If} $CoreXRestoreResult = 1
    !insertmacro CoreXMessage \
      "Kurulum tamamlanamadı. Eski sürüm (1.1) geri konuldu.$\n$\nFanın yönetilmesi için Core X V2 Fan'ı Başlat menüsünden yeniden açın." \
      "The installation did not finish. The old version (1.1) was put back.$\n$\nOpen Core X V2 Fan from the Start menu so that the fan is controlled again."
  ${ElseIf} $CoreXRestoreResult = 2
    !insertmacro CoreXMessage \
      "Kurulum tamamlanamadı ve eski sürüm (1.1) geri konulamadı.$\n$\nKurulumu yeniden çalıştırın ya da şu dosyanın adını CoreXV2Fan.exe yapın:$\n${COREX_BACKUP_PATH}" \
      "The installation did not finish and the old version (1.1) could not be put back.$\n$\nRun the installer again, or rename this file to CoreXV2Fan.exe:$\n${COREX_BACKUP_PATH}"
  ${EndIf}
FunctionEnd

; The template expands this macro between the page definitions, outside functions; the .onGUIInit
; function is defined here because the template's variables exist at this point.
!macro NSIS_HOOK_PREFINISHPAGE
  Function CoreXOnWindowOpen
    ; Without an earlier install and /D=, use the default folder (the folder page shows it)
    ${If} $CmdLineInstallDir == ""
    ${AndIf} $PreviousInstallDir == ""
      StrCpy $INSTDIR "${COREX_DIR}"
    ${EndIf}

    ; The "previous version" page (pages\reinstall.nsh, PageReinstall) reads the uninstall entry from
    ; SHCTX and skips itself if it finds none. The entry is in HKCU; switching the context to HKLM skips
    ; the page without touching the registry (1.1 stays as it is if the user cancels).
    ; NSIS_HOOK_PREINSTALL switches the context back.
    SetShellVarContext all
  FunctionEnd
!macroend

!macro NSIS_HOOK_PREINSTALL
  SetShellVarContext current

  ; No "Ignore" choice when a file cannot be written: an install without the exe would count as
  ; successful. "Retry / Cancel" stay; cancel goes to .onInstFailed.
  AllowSkipFiles off

  ; In a silent install (/S) .onGUIInit does not run: the default folder is set here. The empty folder
  ; the template has just created is removed (RMDir does not delete a folder with files).
  ${If} ${Silent}
  ${AndIf} $CmdLineInstallDir == ""
  ${AndIf} $PreviousInstallDir == ""
    StrCpy $INSTDIR "${COREX_DIR}"
    SetOutPath $INSTDIR
    RMDir "$LOCALAPPDATA\CoreXV2Fan"
  ${EndIf}

  Call CoreXReadEntry
  Call CoreXCheckExe

  ${If} $CoreXExeKind = 2
    ; Close a running 1.1. Both filters apply together: if the number now belongs to another program
    ; (old oturum.json), nothing is closed. The main process of the one-file exe deletes its temporary
    ; folder and exits when its child ends; the short wait is for that.
    Call CoreXReadPid
    ${If} $CoreXPid != ""
      ExecShellWait "open" "$SYSDIR\taskkill.exe" '/F /FI "PID eq $CoreXPid" /FI "IMAGENAME eq CoreXV2Fan.exe"' SW_HIDE
      Sleep 1500
    ${EndIf}
    ; If one is still open, the template's own check asks, closes it or stops the installation.
    ; It has to run before the rename; after it, the running copy cannot be found this way.
    !insertmacro CheckIfAppIsRunning "${COREX_EXE}" "${PRODUCTNAME}"
  ${EndIf}

  Call CoreXMakeBackup
  ${If} $CoreXBackupFailed = 1
    !insertmacro CoreXMessage \
      "Eski sürüm (1.1) yedeklenemediği için kurulum durduruldu. 1.1 olduğu gibi duruyor.$\n$\nFanın yönetilmesi için 1.1'i yeniden açın. Sonra bilgisayarı yeniden başlatıp kurulumu tekrar deneyin." \
      "The installation was stopped because the old version (1.1) could not be backed up. Version 1.1 is unchanged.$\n$\nOpen 1.1 again so that the fan is controlled. Then restart the computer and try the installation again."
    Abort
  ${EndIf}
  ; The template checks for a running 2.x right after this hook (CheckIfAppIsRunning).
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ; The new exe is in place: no more putting back
  StrCpy $CoreXRestore 0
  AllowSkipFiles on

  ; The lines below look for traces of 1.1; they have no condition so that they also run after an
  ; interrupted attempt. If "Start with Windows" points to the exe in this folder, point it to the new one.
  ReadRegStr $CoreXText HKCU "${COREX_RUN}" "${PRODUCTNAME}"
  ${StrLoc} $CoreXFound $CoreXText "${COREX_EXE}" ">"
  ${If} $CoreXFound != ""
    WriteRegStr HKCU "${COREX_RUN}" "${PRODUCTNAME}" '"$INSTDIR\${MAINBINARYNAME}.exe" --tepsi'
  ${EndIf}

  ; 1.1's shortcuts have another name: do not leave a second one next to the new one
  !insertmacro IsShortcutTarget "$SMPROGRAMS\${COREX_OLD_SHORTCUT}" "${COREX_EXE}"
  Pop $CoreXFound
  ${If} $CoreXFound = 1
    Delete "$SMPROGRAMS\${COREX_OLD_SHORTCUT}"
  ${EndIf}
  !insertmacro IsShortcutTarget "$DESKTOP\${COREX_OLD_SHORTCUT}" "${COREX_EXE}"
  Pop $CoreXFound
  ${If} $CoreXFound = 1
    Delete "$DESKTOP\${COREX_OLD_SHORTCUT}"
    Call CreateOrUpdateDesktopShortcut
  ${EndIf}

  ; SHCNE_UPDATEITEM (SHCNF_PATHW | SHCNF_FLUSH), then SHCNE_ASSOCCHANGED (SHCNF_FLUSH)
  System::Call 'shell32::SHChangeNotify(i 0x2000, i 0x1005, w "$INSTDIR\${MAINBINARYNAME}.exe", p 0)'
  System::Call 'shell32::SHChangeNotify(i 0x2000, i 0x1005, w "$SMPROGRAMS\${PRODUCTNAME}.lnk", p 0)'
  System::Call 'shell32::SHChangeNotify(i 0x2000, i 0x1005, w "$DESKTOP\${PRODUCTNAME}.lnk", p 0)'
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0x1000, p 0, p 0)'
  ClearErrors
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ; Only in a real uninstall. RMDir deletes empty folders only.
  ${If} $UpdateMode <> 1
    Delete "$INSTDIR\${COREX_BACKUP}"
    Delete "$INSTDIR\simge_*.ico"
    RMDir "$INSTDIR"
    Delete "${COREX_BACKUP_PATH}"
    RMDir "${COREX_DIR}"
  ${EndIf}
!macroend
