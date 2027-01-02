Unicode true
!include "LogicLib.nsh"
!include "FileFunc.nsh"
!include "MUI2.nsh"
!define PRODUCTNAME "XIVTheCalamity"
!define UNINSTKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\XIVTheCalamity"
!include "installer-hooks.nsh"
Name "${PRODUCTNAME}"
OutFile "..\..\Release\win-x64\XIVTheCalamity_${VERSION}_x64-setup.exe"
InstallDir "$LOCALAPPDATA\${PRODUCTNAME}"
InstallDirRegKey HKCU "${UNINSTKEY}" "InstallLocation"
RequestExecutionLevel user
Icon "..\..\frontend\build\icon.ico"
!define MUI_FINISHPAGE_RUN "$INSTDIR\XIVTheCalamity.exe"
Var UpdateMode
!define MUI_PAGE_CUSTOMFUNCTION_PRE SkipDuringUpdate
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!define MUI_PAGE_CUSTOMFUNCTION_PRE SkipDuringUpdate
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "TradChinese"
!insertmacro MUI_LANGUAGE "English"

Function .onInit
  ${GetParameters} $0
  ${GetOptions} $0 "/UPDATE" $1
  ${IfNot} ${Errors}
    StrCpy $UpdateMode 1
    SetAutoClose true
  ${EndIf}
FunctionEnd

Function SkipDuringUpdate
  ${If} $UpdateMode == 1
    Abort
  ${EndIf}
FunctionEnd

Function .onInstSuccess
  ${If} $UpdateMode == 1
    Exec '"$INSTDIR\XIVTheCalamity.exe"'
    ${If} ${Errors}
      MessageBox MB_OK|MB_ICONEXCLAMATION "更新完成，請手動啟動 XIVTheCalamity。"
    ${EndIf}
  ${EndIf}
FunctionEnd

Section "Launcher"
  !insertmacro NSIS_HOOK_PREINSTALL
  SetOutPath "$INSTDIR"
  ; The launcher starts this installer before closing its window.
  ${If} $UpdateMode == 1
  ${AndIf} ${FileExists} "$INSTDIR\XIVTheCalamity.exe"
    StrCpy $0 100
    ${Do}
      ClearErrors
      FileOpen $1 "$INSTDIR\XIVTheCalamity.exe" a
      ${IfNot} ${Errors}
        FileClose $1
        ${ExitDo}
      ${EndIf}
      Sleep 100
      IntOp $0 $0 - 1
    ${LoopUntil} $0 == 0
    ${If} $0 == 0
      MessageBox MB_OK|MB_ICONSTOP "無法寫入啟動器，請關閉所有 XIVTheCalamity 視窗並確認安裝目錄的寫入權限後再試。"
      Abort
    ${EndIf}
  ${EndIf}
  AllowSkipFiles off
  File "..\..\Release\win-x64\XIVTheCalamity.exe"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  WriteRegStr HKCU "${UNINSTKEY}" "DisplayName" "${PRODUCTNAME}"
  WriteRegStr HKCU "${UNINSTKEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTKEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTKEY}" "DisplayIcon" "$INSTDIR\XIVTheCalamity.exe"
  WriteRegStr HKCU "${UNINSTKEY}" "UninstallString" '$\"$INSTDIR\uninstall.exe$\"'
  CreateShortcut "$SMPROGRAMS\XIVTheCalamity.lnk" "$INSTDIR\XIVTheCalamity.exe"
SectionEnd

Section "Uninstall"
  Delete "$SMPROGRAMS\XIVTheCalamity.lnk"
  Delete "$INSTDIR\XIVTheCalamity.exe"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  DeleteRegKey HKCU "${UNINSTKEY}"
SectionEnd
