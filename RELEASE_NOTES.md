# Release Notes

## v3.3.2

#### 🇹🇼 zh-TW

- 修正 Linux 無法直接編輯帳號與密碼的問題。

#### 🇺🇸 English

- Fixed an issue that prevented editing prefilled sign-in fields on Linux.

## v3.3.1

#### 🇹🇼 zh-TW

- 修正 Linux 分數縮放時的登入區偏移。
- 修正 OTP 倒數數字未置中的問題。

#### 🇺🇸 English

- Fixed sign-in panel alignment with fractional scaling on Linux.
- Centered the OTP countdown digits.

## v3.3.0

#### 🇹🇼 zh-TW

- 使用CPUI與wry取代tauri，改善程式回應效率。
- Windows 優化自動更新流程。
- 修正 Linux 啟動與顯示問題。

#### 🇺🇸 English

- Replaced Tauri with CPUI and Wry to improve launcher responsiveness.
- Improved automatic updates on Windows.
- Fixed startup and display issues on Linux.

## v3.3.0-beta.3

#### 🇹🇼 zh-TW

- 延續 Beta 2 的 Windows 自動更新、Linux 鍵盤函式庫相容性修正與介面調整。
- 移除阻擋 Beta 2 發布的 Linux 虛擬顯示環境啟動測試。
- Linux 使用者若更新至 Beta 1 後無法開啟啟動器，請手動下載新版 AppImage 並加上執行權限。

#### 🇺🇸 English

- Includes the Windows updater improvements, Linux keyboard library fix, and interface refinements from Beta 2.
- Removed the Linux virtual display startup test that blocked the Beta 2 release.
- If the launcher cannot start on Linux after updating to Beta 1, download the new AppImage manually and mark it as executable.

## v3.3.0-beta.2

#### 🇹🇼 zh-TW

- Windows 從啟動器更新時會沿用安裝路徑，只顯示安裝進度，完成後自動重新啟動。手動執行安裝程式仍會顯示完整精靈。
- Linux 修正鍵盤函式庫衝突，精簡 AppImage，並新增跨 Ubuntu 版本的啟動測試。
- 主視窗、公告與設定面板及登入卡片統一採用較柔和的雙層漸層高亮。

#### 🇺🇸 English

- Windows updates started from the launcher reuse the installation directory, show only installation progress, and restart the launcher on success. Running the installer manually still opens the full wizard.
- Fixed a keyboard library conflict on Linux, trimmed the AppImage, and added a launch test across Ubuntu versions.
- Applied a softer two-layer gradient highlight to the main window, news and settings panel, and sign-in card.

## v3.3.0-beta.1

#### 🇹🇼 zh-TW

- 啟動器從 Tauri 遷移至 CPUI 與 Wry。公告與設定頁面共用面板，介面動畫更新頻率提高至 60 FPS。
- 調整登入錯誤訊息與進度顯示，壓縮並共用內嵌字型。
- Linux 版修正登入卡片的透明度與登入後的視窗清理，AppImage 現已包含 WebKitGTK、GTK 3 與 WebKit 子程序。
- 本次測試請特別留意從 v3.2.2 自動升級、登入後的畫面切換與遊戲啟動。回報問題時請附上作業系統版本與重現步驟。

#### 🇺🇸 English

- Migrated the launcher from Tauri to CPUI and Wry. News and settings now share a panel, and interface animations update at 60 FPS.
- Improved sign-in errors and progress indicators, and reduced executable size by sharing a compressed embedded font.
- Fixed sign-in card transparency and window cleanup after sign-in on Linux. The AppImage now includes WebKitGTK, GTK 3, and WebKit helper processes.
- Please test automatic upgrades from v3.2.2, the transition after sign-in, and game launch. Include your OS version and steps to reproduce any issues you report.

## v3.2.2

#### 🇹🇼 zh-TW

- 修正 macOS 全螢幕模式下，遊戲畫面遮住輸入法候選字視窗的問題。

#### 🇺🇸 English

- Fixed an issue where the game could hide the input method candidate window in full-screen mode on macOS.

## v3.2.1

#### 🇹🇼 zh-TW

- macOS 版 Wine 升級至 12.0-rc3。

#### 🇺🇸 English

- Updated Wine on macOS to 12.0-rc3.

## v3.2.0

#### 🇹🇼 zh-TW

- Benchmark 加入官方預設顯示設定。
- 優化 Benchmark 功能，增加測試結果快速分析功能。 
- 改善遊戲安裝流程。

#### 🇺🇸 English

- Added the official graphics presets to the benchmark.
- Improved the benchmark with a new results overview for quick analysis.
- Streamlined the game installation process.

## v3.1.1

#### 🇹🇼 zh-TW

- 新增「星芒祭」主題。可在「設定 → 一般 → 主題設定」切換。
- 統一跨平台視覺樣式。

#### 🇺🇸 English

- Added the Starlight Celebration theme. Select it under Settings → General → Theme.
- Unified the launcher's appearance across platforms.

## v3.1.0

#### 🇹🇼 zh-TW

- macOS 執行環境升級為 ffxiv-wine 11.23（`v2026.12.12`），並正式提供雙架構版本。
- 修正 wine 對於 Steam Controller 相容性問題。
- 修正 macOS 上 Wine 視窗觸發 Autofill 後造成的背景執行緒卡住問題。

#### 🇺🇸 English

- Updated the macOS runtime to ffxiv-wine 11.23 (`v2026.12.12`), with official builds for both x86_64 and ARM64EC.
- Fixed Steam Controller compatibility in Wine.
- Fixed an issue where the macOS AutoFill helper could linger in the background after being triggered by a Wine window.

## v3.0.8

#### 🇹🇼 zh-TW

- 修正 Evercold Benchmark 的角色設定無法套用的問題。

#### 🇺🇸 English

- Fixed an issue where character settings were not applied in the Evercold Benchmark.

## v3.0.7

#### 🇹🇼 zh-TW

- 新增 Evercold Benchmark 圖形設定視窗，可調整細部設定。

#### 🇺🇸 English

- Added a dedicated window to fine-tune graphics settings for the Evercold Benchmark.

## v3.0.6

#### 🇹🇼 zh-TW

- 全域設定新增 FFXIV Evercold 8.0 Benchmark 功能支援。

#### 🇺🇸 English

- Added support for the FFXIV Evercold 8.0 Benchmark in Global Settings.

## v3.0.5

#### 🇹🇼 zh-TW

- MacOS新增實驗性winecx 12.0 RC1 支援 (x86_64/ARM64EC+FEX)，啟用測試模式後可切換。
- ARM64EC 版需要 Apple 晶片與 macOS 27 以上，並內建 Game Mode 支援。

#### 🇺🇸 English

- Added experimental support for winecx 12.0 RC1 on macOS (x86_64 and ARM64EC + FEX). Enable Test Mode to switch to either build.
- The ARM64EC build requires a Mac with Apple silicon running macOS 27 or later and includes built-in Game Mode support.

## v3.0.1
#### 🇹🇼 zh-TW
- 修正遊戲程序監控邏輯。
- 視覺樣式微調。

#### 🇺🇸 English
- Fixed how the launcher tracks game processes.
- Made minor visual adjustments.

## v3.0.0
#### 🇹🇼 zh-TW
- 使用 Rust + Tauri 重新實作啟動器，改善效能。
- macOS 新增 Game Mode Loader。
- Linux 更新至 `GE-Proton11-16`，修復OptiScaler錯誤。
- Linux 一併封装相依套件到Appimage程式中。
- 修正 Windows / macOS 重啟行為。
- Windows 2.4.0 版本升級流程需要移除舊版本重裝新版本。

#### 🇺🇸 English
- Rebuilt the launcher with Rust + Tauri to improve performance.
- Added Game Mode Loader on macOS.
- Updated GE-Proton on Linux to `GE-Proton11-16` and fixed an OptiScaler issue.
- Bundled the Linux launcher dependencies in the AppImage.
- Fixed restart behavior on Windows and macOS.
- To upgrade from 2.4.0 on Windows, uninstall the old version first, then install the new version.

## v2.4.0
#### 🇹🇼 zh-TW
- 改用原生 IPC 橋接，移除本機連接埠並加入單一實例保護。
- Dalamud 改用 `Dalamud-TC-Patcher` 來源，分開管理正式版與 Pre-release。
- 移除官方公告版面，統一使用本機版面。
- 改善設定頁顯示與翻譯，修正開啟記錄資料夾功能。

#### 🇺🇸 English
- Switched to native IPC, removed the local listening port, and added single-instance protection.
- Switched Dalamud to `Dalamud-TC-Patcher` with separate stable and Pre-release installations.
- Removed the official announcement page in favor of the local layout.
- Improved settings layout and translations, and fixed opening the log folder.

## v2.3.1
#### 🇹🇼 zh-TW
- 限制檔案存取與工具執行權限，外部網頁僅允許開啟官方 HTTPS 網域。
- macOS 最低系統需求提高至 15.6。

#### 🇺🇸 English
- Restricted file access and tool execution permissions, and limited external links to official HTTPS domains.
- Raised the minimum macOS requirement to 15.6.

## v2.3.0
#### 🇹🇼 zh-TW
- 新增本機公告模式，取代官方公告版面，降低外部JS注入風險。
- 新增全域設定，並自動遷移既有設定。
- 強化更新下載安全性。
- 優化操作與儲存安全性。
- 升級至 .NET 10，修復安全性警告與改善相容性。

#### 🇺🇸 English
- Added a local announcement mode to replace the official announcement page and reduce the risk of external JavaScript injection.
- Added global settings with automatic migration.
- Improved update download security.
- Improved operation and storage security.
- Upgraded to .NET 10, resolved security warnings, and improved compatibility.

## v2.2.3
#### 🇹🇼 zh-TW
- macOS Wine Runtime 更新至 `v2026.09.16`（Wine 11.17）。
- Linux 更新至 `GE-Proton11-7`，移除 GPLAsync 選項，統一使用 Proton 隨附的 DXVK。
- 修正 Linux 備援啟動、幀率限制與效能監控顯示。

#### 🇺🇸 English
- Updated the macOS Wine Runtime to `v2026.09.16` (Wine 11.17).
- Updated Linux to `GE-Proton11-7` and removed the GPLAsync option to use Proton's bundled DXVK.
- Fixed Linux fallback launching, frame rate limiting, and performance monitoring display.

## v2.2.2
#### 🇹🇼 zh-TW
- macOS 新增 Rosetta 2 檢查與安裝提示。
- 改善啟動器安全性與啟動流程。

#### 🇺🇸 English
- Added Rosetta 2 detection and an installation prompt on macOS.
- Improved launcher security and startup handling.

## v2.2.1
#### 🇹🇼 zh-TW
- macOS Wine Runtime 更新至 `v2026.09.10`。
- 修正視窗縮放的畫面顯示錯誤問題。

#### 🇺🇸 English
- Updated the macOS Wine Runtime to `v2026.09.10`.
- Fixed rendering issues when resizing the game window.

## v2.2.0
#### 🇹🇼 zh-TW
- macOS Wine Runtime 更新至 `v2026.09.07`。
- macOS 音訊裝置切換改由 Wine 自動處理，移除啟動器的音訊路由工具與設定選項。
- 修正 Wine 更新或首次初始化後，Retina 與鍵盤映射設定需重新儲存才會生效的問題。

#### 🇺🇸 English
- Updated the macOS Wine Runtime to `v2026.09.07`.
- Wine now handles macOS audio device changes automatically, replacing the launcher's audio routing tool and settings.
- Fixed Retina and keyboard mapping settings requiring a manual save to take effect after a Wine update or initial setup.

## v2.1.4
#### 🇹🇼 zh-TW
- 改善 Windows 更新與 macOS Wine 暫存清理。

#### 🇺🇸 English
- Improved Windows updates and macOS Wine temporary cleanup.

## v2.1.3
#### 🇹🇼 zh-TW
- 修正 macOS 過場動畫播放問題。
- 修正 Windows 更新權限問題。
- 修正更新說明無法顯示。
- Wine Runtime 更新至 `v2026.08.05`。

#### 🇺🇸 English
- Fixed cutscene playback on macOS.
- Fixed Windows update permissions.
- Fixed missing update notes.
- Updated the Wine Runtime to `v2026.08.05`.

## v2.1.2
#### 🇹🇼 zh-TW
### 🐛 錯誤修正
- **macOS**：修復 `d3dcompiler_47.dll` Not Found問題。
- **Dalamud**：新增多重預設主庫功能。 

#### 🇺🇸 English
### 🐛 Bug Fixes & Features
- **macOS**: Fixed `d3dcompiler_47.dll` Not Found issue.
- **Dalamud**: Added support for multiple default plugin repositories.

## v2.1.0
#### 🇹🇼 zh-TW
### 🚀 核心架構
- **輕量化重構**：移除 Electron 依賴，全面遷移至 Photino.NET 架構，大幅降低記憶體佔用與啟動延遲。
- **資安防護**：前端靜態資源改為內建 Resource 檔案打包，防止檔案被意外修改或篡改。

### ✨ 新功能
- **多設定檔支援**：新增多設定檔（Profiles）管理功能。
- **帳號綁定**：支援遊戲帳號與特定設定檔綁定，方便多帳號快速切換。
- **Linux 升級**：Linux 環境升級支援 GE-Proton 11，並實現 AppImage 自動化打包發布。

### 🐛 錯誤修正
- **macOS**：修正 App Bundle 相對路徑讀取與執行錯誤。
- **Linux**：修正版本檢查、更新邏輯與執行相容性問題。
- **Windows**：修復部分環境下的遊戲路徑初始化及設定檔寫入問題。
- **介面修正**：修復前端彈出視窗與元件互動體驗問題。

#### 🇺🇸 English
### 🚀 Core Architecture
- **Lightweight Refactor**: Replaced Electron with Photino.NET, significantly reducing memory footprint and startup time.
- **Security & Integrity**: Embedded frontend assets directly as built-in resources to prevent tampering.

### ✨ New Features
- **Multi-Profile Support**: Added management for multiple user profiles.
- **Account Binding**: Added feature to bind game accounts to specific profiles for quick switching.
- **Linux Improvements**: Upgraded Linux runtime to GE-Proton 11 with automated AppImage build packaging.

### 🐛 Bug Fixes
- **macOS**: Fixed App Bundle relative path resolution issue.
- **Linux**: Fixed version check and update compatibility issues.
- **Windows**: Fixed game path initialization and configuration issues on certain environments.
- **UI**: Fixed modal dialog rendering and interactive frontend issues.

## v1.9.4
#### 🇹🇼 zh-TW
### 🐛 修復
- 設定頁面版面錯誤

#### 🇺🇸 English
### 🐛 Bug Fixes
- Setting page display error

## v1.9.3
#### 🇹🇼 zh-TW
### 🔧 調整與優化
- Mac版 - 升級 Winecx 到 Wine 11 版本
- Mac版 - 移除輸入法定位點設定功能 (Wine 11 已不支援)
- Mac版 - 移除 DXVK 並改為原生 DXMT，並升級 DXMT 到 v0.80
- Mac版 - 簡化音訊路由 (Audio Routing) 實作，提升相容性
- Linux版 - 調整沙盒環境檢測方式
- Linux版 - 修正環境變數注入、啟動參數注入方式
- 改善中國服 (陸服) Dalamud 套件相容性
- 修正前端，導入現代化架構加快載入速度
- 使用前端套件取代原先自行開發的模組，強化相容性與安全性
- 後端重構，強化可維護性

#### 🇺🇸 English
### 🔧 Changes & Optimizations
- Mac - Upgraded Winecx to Wine 11.
- Mac - Removed IME candidate window positioning settings (no longer supported in Wine 11).
- Mac - Removed DXVK and switched to native DXMT, and upgraded DXMT to v0.80.
- Mac - Simplified audio routing implementation for better compatibility.
- Linux - Adjusted sandbox environment detection method.
- Linux - Fixed environment variables and launch options injection methods.
- Improved compatibility for Chinese-server Dalamud plugins.
- Refactored frontend and introduced a modernized architecture to speed up load times.
- Replaced self-developed frontend features with external packages to enhance compatibility and security.
- Refactored the backend to improve maintainability.


## v1.8.8
#### 🇹🇼 zh-TW
### ✨ 新功能 (Mac版本)
- 新增 Wine 設定選項：`UseHomeAlias`（UI：**啟用Home目錄相容模式**）。
- 啟用後會在 `/tmp` 自動建立 Home alias，並於啟動時套用到 Wine 執行環境路徑。

### 🔧 調整 (Mac版本)
- 強化 Home 路徑一致性處理，降低特殊使用者目錄名稱（例如尾端 `.`）造成的路徑映射問題。

#### 🇺🇸 English
### ✨ New Features (Mac Version)
- Added a new Wine setting: `UseHomeAlias` (UI: **Enable Home directory compatibility mode**).
- When enabled, the launcher automatically creates a Home alias under `/tmp` and applies it to Wine runtime paths.

### 🔧 Changes (Mac Version)
- Improved Home path consistency handling to reduce path mapping issues caused by special user directory names (e.g., trailing `.`).

## v1.8.7
#### 🇹🇼 zh-TW
### 🐛 修正 (Mac版本)
- 修正M5使用者啟動失敗問題。
- 修正錯誤訊息無法正確傳遞問題。
- 更新winecx版本為v2026.04.25，補上開發者簽章。

#### 🇺🇸 English
### 🐛 Bug Fixes (Mac Version)
- Fixed startup failure for M5 users.
- Fixed error messages not being passed correctly.
- Updated winecx to v2026.04.25 with Developer ID code signatures applied.

## v1.8.6
#### 🇹🇼 zh-TW
### 🔧 調整 (Mac版本)
- Discord Rich Presence功能，改為使用我自行開發的橋接器-xbridge
- 移除啟動器自帶的DC活動通知功能，改為遊戲內橋接器

#### 🇺🇸 English
### 🔧 Changes (Mac Version)
- Discord Rich Presence now uses a self-developed bridge — xbridge.
- Removed the launcher's built-in Discord activity notification; activity is now handled entirely by the in-game bridge.

## v1.8.5
#### 🇹🇼 zh-TW
### 🔧 調整 (Mac版本)
- 新增Discord Rich Presence IPC串接功能
- 啟動器DRP，無需任何套件與啟用遊戲內橋接設定
- 遊戲內如果要提供更豐富的DRP動態，需啟用遊戲內橋接，並啟用Dalamud，以及安裝Dalamud.RichPresence套件

#### 🇺🇸 English
### 🔧 Changes (Mac Version)
- Added Discord Rich Presence IPC integration.
- Launcher DRP now works without any extra package installation or enabling in-game bridge settings.
- For richer in-game DRP updates, enable the in-game bridge, enable Dalamud, and install the `Dalamud.RichPresence` plugin.

## v1.8.0
#### 🇹🇼 zh-TW
### ✨ 新功能
- 新增啟動器主題切換功能。
- 提供三種主題，深色(預設值)、淺色以及復刻戀人節主題配色。

#### 🇺🇸 English
### ✨ New Features
- Added launcher theme switching support.
- Three themes available: Dark (default), Light, and a recreated Valentine's Day theme.

## v1.7.5
#### 🇹🇼 zh-TW
### 🔧 調整 
- 免費試玩功能已啟用

### ✨ 重要調整
- 老公，我要去當兵了，再見！
- 愚人節快樂！

#### 🇺🇸 English
### 🔧 Changes
- Free trial feature enabled

### ✨ Important Changes
- Honey, I'm off to the military, goodbye!
- Happy April Fools' Day!

## v1.7.4
#### 🇹🇼 zh-TW
### 🐛 Mac修復
- WineCX版本更新至v2026.03.30
- 修正IME按鍵處理流程，避免IME功能被wine錯誤攔截而出現問題

#### 🇺🇸 English
### 🐛 Mac Bug Fixes
- Updated WineCX to v2026.03.30
- Fixed IME key handling to prevent Wine from incorrectly intercepting IME input


## v1.7.3
#### 🇹🇼 zh-TW
### 🐛 修復
- 修復Dalamud TC分支問題。
- 修復Dalamud在inject模式時，環境變數未正確設定問題。

#### 🇺🇸 English
### 🐛 Bug Fixes
- Fixed Dalamud TC branch issues.
- Fixed environment variables not being set correctly when using Dalamud inject mode.

## v1.7.2
### 🐛 修復
- 修復Dalamud國際服分支相容性問題，目前最新版本為12.0.1.5 TC build 13(12.0.1.5-tc.13)
- 修復本地化相容性問題

### ✨ 新功能
- Linux Proton-GE 新增啟動選項實驗性功能。

#### 🇺🇸 English
### 🐛 Bug Fixes
- Fixed Dalamud global server branch compatibility; latest version is now 12.0.1.5 TC build 13 (12.0.1.5-tc.13)
- Fixed localization compatibility issues

### ✨ New Features
- Added experimental Launch Options support for Linux Proton-GE

## v1.7.1
#### 🇹🇼 zh-TW
### 🐛 修復
- 改回Dalamud CN版API 12分支，暫緩國際服版本相容性問題。

#### 🇺🇸 English
### 🐛 Bug Fixes
- Reverted to Dalamud CN API branch 12 to temporarily defer global server compatibility issues.

## v1.7.0

#### 🇹🇼 zh-TW
### 🐛 修復
- Linux桌面環境輸入法無法使用問題
- Linux啟用輸入法時，頻繁出現吃鍵問題
- Steam虛擬鍵盤按鍵操作穿透問題

### 🔧 調整
- Dalamud改為自編譯版本
- Dalamud注入模式改為預設EntryPoint
- Linux執行環境換為Proton-GE

#### 🇺🇸 English
### 🐛 Bug Fixes
- Fixed IME input not working in Linux desktop environments
- Fixed frequent key input being swallowed when IME is enabled on Linux
- Fixed Steam virtual keyboard key presses passing through to the game

### 🔧 Changes
- Dalamud switched to a custom-built version
- Dalamud injection mode changed to EntryPoint by default
- Linux runtime switched to Proton-GE

## v1.6.14

#### 🇹🇼 zh-TW
### 🐛 修復
- 修正 macOS Wine 環境下輸入法確認文字後，方向鍵失效的問題
- 修正候選字視窗在未設定自訂座標時，定位異常的問題

### 🔧 調整
- Wine 更新至 v2026.03.14

#### 🇺🇸 English
### 🐛 Bug Fixes
- Fixed arrow keys not working after committing IME text in macOS Wine
- Fixed candidate window positioning when custom coordinates are not set

### 🔧 Changes
- Updated Wine to v2026.03.14

## v1.6.13

#### 🇹🇼 zh-TW
### 🐛 修復
- 修正 macOS Wine 環境下無法使用 Ctrl+V 貼上的問題
- 修正 macOS Wine 環境下輸入法按鍵卡住的問題
- 修正 Wine 版本升級時未自動重建 wineprefix 的問題

### ✨ 新功能
- 新增 Wine 輸入法候選字視窗自訂座標設定
- Wine 更新至 v2026.03.13，改善 CJK 輸入法相容性

### 🎨 介面調整
- 春季櫻花粉主題 🌸

#### 🇺🇸 English
### 🐛 Bug Fixes
- Fixed Ctrl+V paste not working in macOS Wine environment
- Fixed IME key input getting stuck in macOS Wine environment
- Fixed wineprefix not being rebuilt on Wine version upgrade

### ✨ New Features
- Added custom position settings for Wine IME candidate window
- Updated Wine to v2026.03.13 with improved CJK IME compatibility

### 🎨 UI Changes
- Spring sakura pink theme 🌸

## v1.6.12

#### 🇹🇼 zh-TW
### 🐛 修復
- 修正 Patch 安裝順序錯誤可能導致遊戲損壞的問題
- 新增 Patch 下載後 SHA1 雜湊驗證，失敗自動重試
- 新增安裝完成後版本檔案備份 (.ver → .bck)

### 🔧 調整
- Mac的wine字體改為更紗黑體，確保CJK字元相容性。

#### 🇺🇸 English
### 🐛 Bug Fixes
- Fixed patch install order causing potential game corruption
- Added SHA1 hash verification after patch download with auto-retry
- Added version file backup (.ver → .bck) after patching

### 🔧 Changes
- Switched Mac Wine font to Sarasa Gothic for better CJK character compatibility.

## v1.6.11

#### 🇹🇼 zh-TW
### 🐛 修復
- 修正 macOS/Linux Wine 下載進度條不正確的問題
- 修正初始化檢查同時執行導致進度混亂的問題
- 環境未就緒時禁止啟動遊戲

#### 🇺🇸 English
### 🐛 Bug Fixes
- Fixed incorrect Wine download progress on macOS/Linux
- Fixed initialization checks running concurrently causing progress issues
- Blocked game launch until environment setup is complete

## v1.6.10

#### 🇹🇼 zh-TW
### 🐛 修復
- 登入後啟動按鈕可能卡住的問題
- 無更新內容時顯示資訊不正確問題

### ✨ 新功能
- 每小時背景檢查程式更新

### 🎨 介面調整
- 關閉節慶遮罩，調整主體配色

#### 🇺🇸 English
### 🐛 Bug Fixes
- Fixed launch button getting stuck after login
- Fixed incorrect info displayed when no update notes available

### ✨ New Features
- Background update check every hour

### 🎨 UI Changes
- Disabled holiday mask overlay, adjusted main color scheme

## v1.6.9

#### 🇹🇼 zh-TW
### 🐛 修復
- SteamOS的DXVK錯誤

#### 🇺🇸 English
### 🐛 Bug Fixes
- Fixed DXVK error on SteamOS

## v1.6.8

#### 🇹🇼 zh-TW
### 🎨 改善
- 主題變更，新年快樂！
- i18n顯示同步問題。
- 隱藏reCAPTCHA浮動元件。

### 🐛 修復
- 修正開發模式行為錯誤問題。
- 修正Steam Gaming Mode自動更新卡死問題。
- 修正Release Note顯示錯誤問題。

#### 🇺🇸 English
### 🎨 Improvements
- Theme update, Happy New Year!
- Fixed i18n display sync issue.
- Hidden reCAPTCHA floating widget.

### 🐛 Bug Fixes
- Fixed development mode behavior error.
- Fixed auto-update freeze in Steam Gaming Mode.
- Fixed release notes display error.

## v1.6.2

#### 🇹🇼 zh-TW
### 🎨 改善
- 修正Release Note顯示方式
- 修正i18n顯示問題

#### 🇺🇸 English
### 🎨 Improvements
- Fixed release notes display
- Fixed i18n display issues

## v1.6.1

#### 🇹🇼 zh-TW
### 🎨 改善
- Linux執行檔圖示修正。

#### 🇺🇸 English
### 🎨 Improvements
- Fixed Linux executable icon.

## v1.6.0

#### 🇹🇼 zh-TW
### 🐛 修復
- 修正語系切換問題
- 修正i18n顯示問題
- 修正設定檔同步問題

### 🎨 改善
- 春節主題
- 新年快樂！

#### 🇺🇸 English
### 🐛 Bug Fixes
- Fixed language switching issue
- Fixed i18n display issue
- Fixed config sync issue

### 🎨 Improvements
- Spring Festival theme
- Happy New Year!

## v1.5.9

#### 🇹🇼 zh-TW
### 🐛 修復
- 修正 Windows 平台 Dalamud 載入錯誤

#### 🇺🇸 English
### 🐛 Bug Fixes
- Fixed Windows Dalamud loading error

## v1.5.8

#### 🇹🇼 zh-TW
### 🎨 改善
- 版本更新調整

#### 🇺🇸 English
### 🎨 Improvements
- Version update adjustments

## v1.5.7

#### 🇹🇼 zh-TW
### 🎨 改善
- 版本更新調整

#### 🇺🇸 English
### 🎨 Improvements
- Version update adjustments

## v1.5.6

#### 🇹🇼 zh-TW
### 🎨 改善
- 自動更新測試版本

#### 🇺🇸 English
### 🎨 Improvements
- Auto-update test release

## v1.5.5

#### 🇹🇼 zh-TW
### 🆕 新功能
- 新增應用程式自動更新功能
- 新增 Dalamud 插件框架支援

#### 🇺🇸 English
### 🆕 New Features
- Added application auto-update
- Added Dalamud plugin framework support

## v1.5.2

#### 🇹🇼 zh-TW
### 🐛 修復
- 修復更新問題
- 修復 Windows 平台沒正常檢查更新問題

### 🆕 新功能
- 新增登入後 Session 連接時間統計

#### 🇺🇸 English
### 🐛 Bug Fixes
- Fixed update issues
- Fixed Windows update check not working

### 🆕 New Features
- Added session connection time tracking after login

## v1.5.1

#### 🇹🇼 zh-TW
### 🆕 新功能
- 新增 Windows 環境支援

### 🐛 修復
- 修正顯示與部份已知問題

#### 🇺🇸 English
### 🆕 New Features
- Added Windows platform support

### 🐛 Bug Fixes
- Fixed display and known issues

## v1.2.1

#### 🇹🇼 zh-TW
### 🆕 新功能
- 完成 Linux 平台支援 (x86_64)

### 🐛 修復
- 修正部分問題，部份程式重構

#### 🇺🇸 English
### 🆕 New Features
- Added Linux platform support (x86_64)

### 🐛 Bug Fixes
- Fixed issues, partial codebase refactoring
