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
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "TradChinese"
!insertmacro MUI_LANGUAGE "English"

Section "Launcher"
  !insertmacro NSIS_HOOK_PREINSTALL
  SetOutPath "$INSTDIR"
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
