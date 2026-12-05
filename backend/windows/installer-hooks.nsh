!define XIVTC_INNO_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\XIVTheCalamity_is1"

Var LegacyInstallDir
Var LegacyUninstaller

!macro NSIS_HOOK_PREINSTALL
  ReadRegStr $LegacyInstallDir HKCU "${XIVTC_INNO_KEY}" "Inno Setup: App Path"
  ${If} $LegacyInstallDir != ""
    ReadRegStr $R0 HKCU "${XIVTC_INNO_KEY}" "UninstallString"
    StrCpy $LegacyUninstaller $R0 -1 1
    ${GetParent} "$LegacyUninstaller" $R1
    ${GetFileName} "$LegacyUninstaller" $R2
    StrCpy $R3 $R2 5
    StrCpy $R4 $R2 4 -4
    StrCpy $R5 $LegacyUninstaller -4
    ${If} $R0 != '$\"$LegacyUninstaller$\"'
    ${OrIf} $R1 != $LegacyInstallDir
    ${OrIf} $R3 != "unins"
    ${OrIf} $R4 != ".exe"
    ${OrIfNot} ${FileExists} "$LegacyUninstaller"
    ${OrIfNot} ${FileExists} "$R5.dat"
      Goto xivtc_inno_migration_failed
    ${EndIf}

    SetOutPath "$TEMP"
    ClearErrors
    ExecWait '$\"$LegacyUninstaller$\" /VERYSILENT /SUPPRESSMSGBOXES /NORESTART' $R0
    ${If} ${Errors}
    ${OrIf} $R0 != 0
      Goto xivtc_inno_migration_failed
    ${EndIf}
    ReadRegStr $R0 HKCU "${XIVTC_INNO_KEY}" "UninstallString"
    ${If} $R0 != ""
    ${OrIf} ${FileExists} "$LegacyInstallDir\XIVTheCalamity.exe"
      Goto xivtc_inno_migration_failed
    ${EndIf}

    ; 已完成 NSIS 安裝的使用者應繼續使用該次選擇的路徑。
    ReadRegStr $R0 HKCU "${UNINSTKEY}" "UninstallString"
    ${If} $R0 == ""
    ${AndIf} $INSTDIR == "$LOCALAPPDATA\${PRODUCTNAME}"
      StrCpy $INSTDIR $LegacyInstallDir
    ${EndIf}
    SetOutPath "$INSTDIR"
  ${EndIf}
  ClearErrors
  Goto xivtc_inno_migration_done

  xivtc_inno_migration_failed:
    MessageBox MB_OK|MB_ICONSTOP "無法移除舊版 XIVTheCalamity。請先關閉舊版啟動器，或從 Windows 的「已安裝的應用程式」移除舊版後再試。"
    Abort

  xivtc_inno_migration_done:
!macroend
