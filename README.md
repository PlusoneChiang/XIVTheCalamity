# XIVTheCalamity

<div align="center">

**Final Fantasy XIV 跨平台登入器**

![Version](https://img.shields.io/badge/version-3.0.7-blue)
![Platform](https://img.shields.io/badge/platform-macOS%20%7C%20Linux%20%7C%20Windows-lightgrey)
![Status](https://img.shields.io/badge/status-Release-brightgreen)
![License](https://img.shields.io/badge/license-GPL--3.0-green)

[功能特色](#功能特色) • [技術架構](#技術架構) • [安裝與執行](#安裝與執行) • [開發指南](#開發指南) • [贊助支持](#-贊助支持) • [授權條款](#授權條款)

</div>

---

## 📖 專案簡介

**XIVTheCalamity** 是一個開源的《Final Fantasy XIV》跨平台遊戲登入器，靈感來自以下專案：

- **[XIV on Mac (XoM)](https://github.com/marzent/XIV-on-Mac)**
- **[XIVLauncher](https://github.com/goatcorp/FFXIVQuickLauncher)**
- **[XIVLauncher.Core](https://github.com/goatcorp/XIVLauncher.Core)**

啟動器使用 **Rust 與 CPUI** 繪製跨平台桌面視窗。只有登入卡片透過 **Wry** 載入內嵌網頁，以支援官方 reCAPTCHA。

### 🎯 設計目標

- ✅ **全平台支援**：macOS (Apple Silicon)、Linux (x86_64) 與 Windows (x64)
- ✅ **輕量高效**：擺脫傳統 Electron 的龐大記憶體開銷，開機即啟動
- ✅ **現代化介面**：使用 Web 技術打造流暢使用者體驗
- ✅ **開源透明**：所有程式碼公開，歡迎社群貢獻

**支援平台**：
- ✅ macOS (Apple Silicon) - 穩定運行 (Wine Crossover + DXMT)
- ✅ Linux (x86_64) - 穩定運行 (`GE-Proton11-16` + AppImage)
- ✅ Windows (x64) - 原生支援 (DirectX)

---

## ✨ 功能特色

### 已實作功能

- 🎮 **遊戲啟動與環境配置**
  - macOS: Wine Crossover + DXMT (DirectX → Metal)
  - Linux: `GE-Proton11-16` + DXVK (DirectX → Vulkan)
  - Windows: 原生 DirectX 執行
  - 自動化 Wine / Proton 環境配置與初始化

- 👥 **多帳號與多設定檔管理**
  - 新增多設定檔（Profiles）獨立配置功能
  - 支援遊戲帳號與特定設定檔關聯綁定
  - 快速切換多個遊戲帳號與獨立設定
  - 支援儲存登入資料與 OTP 設定
  - 支援 OTP 自動填入

- 🔄 **遊戲與程式自動更新**
  - 自動檢查與更新遊戲版本
  - 支援啟動器應用程式版本自動更新
  - 多執行緒並行下載與斷點續傳
  - 即時進度顯示（速度、剩餘時間、百分比）

- 🎨 **使用者體驗與主題**
  - 繁體中文 / 英文雙語介面
  - 多款視覺主題切換 (深色 / 淺色 / 節慶主題)
  - 詳細的日誌記錄與錯誤診斷訊息

- 🐧 **Linux 特性與自動化**
  - `GE-Proton11-16` 自動下載與配置
  - DXVK/VKD3D 整合
  - 支援掌機裝置的遊戲模式（Gaming Mode）
  - 提供 AppImage 自動化打包

---

## 🏗️ 技術架構

### 平台特定組件

| 平台 | Wine / 相容層版本 | 圖形層 | 音訊處理 |
|------|-------------------|--------|----------|
| **macOS** | Wine Crossover (Wine 11) | DXMT (DX→Metal) | Wine 內建 CoreAudio 裝置監聽 |
| **Linux** | `GE-Proton11-16` | DXVK (DX→Vulkan) | PulseAudio / PipeWire |
| **Windows** | 原生 (Native) | 原生 DirectX | 原生 |

### 主要組件

| 組件 | 技術 | 用途 |
|------|------|------|
| **UI 視窗** | CPUI + Wry | 輕量化跨平台桌面 UI 視窗 |
| **後端核心** | Rust | 遊戲邏輯、下載更新、平台與帳號管理 |
| **Wine (macOS)** | Wine Crossover (Fork) | macOS Wine 運行環境 |
| **Wine (Linux)** | `GE-Proton11-16` | Linux Wine 運行環境（自動下載 AppImage 包裝）|

主視窗先繪製公告區與登入等待畫面，再建立登入卡片。遊戲與環境更新由背景執行緒處理，設定頁及 Benchmark 直接使用 Rust 核心。

### 專案架構

```
XIVTheCalamity/
├── frontend/              # 封裝圖示與季節主題圖片
├── backend/               # Rust 桌面程式
│   └── src/
│       ├── native/        # CPUI 主視窗、Wry 登入、設定、Benchmark 及啟動器更新
│       ├── config/        # 設定檔、驗證與儲存
│       ├── game/          # 遊戲登入、啟動、下載與補丁
│       └── platform/      # Wine、Proton 與平台相容層
│
├── shared/                # 共用資源 (字型、圖標、預建二進位檔)
└── scripts/               # 跨平台自動化打包與建置腳本
```

macOS 的 Wine runtime 由獨立專案建置與發布。 [ffxiv-wine](https://github.com/PlusoneChiang/ffxiv-wine)

---

## 🚀 安裝與執行

### 系統需求

#### macOS 使用者
- **作業系統**：macOS 15.6+（Sequoia 或更新）
- **架構**：Apple Silicon (arm64)
- **儲存空間**：約 100 GB（遊戲 + Wine + 登入器）
- **網路**：初始化 Wine 時，啟動器會從 GitHub 下載尚未安裝的 Noto Sans TC／SC 字型。

#### Linux 使用者

Linux 版以 `x86_64`（AMD64）AppImage 發行，內含 GTK 3、WebKitGTK 4.1、JavaScriptCoreGTK、WebKit 子程序及 GIO TLS 模組。系統仍須提供相容的 glibc、X11 或 XWayland、配套的 libxkbcommon 與 libxkbcommon-x11、圖形驅動及 WebKit 沙箱所需的 bubblewrap 與 xdg-dbus-proxy。 [AppImage 封裝說明](https://docs.appimage.org/introduction/index.html)

- 系統無法使用 FUSE 時，可加上 `--appimage-extract-and-run` 啟動。
- 音訊與 Vulkan 驅動由 Linux 系統提供。

**開發者實測平台**

- Fedora
- Bazzite（基於 Fedora 的掌機系統）
- CachyOS（基於 Arch Linux，提供掌機版）
- SteamOS

若測試或使用時遇到相容性問題，歡迎附上發行版、版本與重現步驟回報。 [GitHub Issues](https://github.com/PlusoneChiang/XIVTheCalamity/issues)

#### Windows 使用者
- **作業系統**：Windows 10 / 11 64-bit
- **架構**：x64

---

## 👨‍💻 開發與建置指南

### 開發需求
- Node.js 24（僅升版與發佈中繼資料工具需要）
- Rust 工具鏈（macOS／Windows／Linux 開發版）
- WebKitGTK 4.1、GTK 3、X11 開發套件（Linux），封裝時需 curl、sha256sum、Python 3、readelf、glib-compile-schemas、glib-networking、gtk-update-icon-cache 與 Adwaita 圖示

### 快速建置開發版

#### macOS

需要 Apple Silicon、Rust 工具鏈及 Xcode Command Line Tools。

```bash
./scripts/build-mac-dev.sh
```

執行檔封裝在 `Release/mac-arm64/XIVTheCalamity.app`，預設使用 ad-hoc 簽署。

#### Linux
```bash
./scripts/build-linux.sh
```

預設打包 x86_64 AppImage，輸出到 `Release/linux-x64/`。本機與 CI 共用相同的封裝流程。腳本會自動下載 linuxdeploy 與 appimagetool，驗證 SHA-256 後快取到 `backend/target/tools/`，後續建置會重新驗證並重用快取。互動式終端機會詢問是否啟動 AppImage。加上 `--build-only` 可跳過啟動詢問，使用 `--native` 可只建置原生執行檔，輸出到同一目錄。原生執行檔使用系統安裝的 GTK 與 WebKitGTK。

CI 在 Ubuntu 22.04 封裝，再於 Ubuntu 24.04 啟動同一份 AppImage。登入卡片未能在 60 秒內載入或程式提早結束時，CI 會停止發布。在本機圖形桌面可執行 `bash scripts/test-linux-appimage.sh Release/linux-x64/XIVTheCalamity_3.3.0-beta.1_amd64.AppImage` 測試單一產物。測試使用暫存設定，不會提交登入資料。

#### Windows

請安裝 Rust、MSVC C++ Build Tools、Windows SDK 與 WebView2 Runtime，並執行 `rustup target add x86_64-pc-windows-msvc`。

```powershell
powershell ./scripts/build-windows.ps1
```

執行檔位於 `Release/win-x64/XIVTheCalamity.exe`。加上 `-BuildOnly` 可跳過啟動詢問。

GitHub Actions 的「Rust 桌面版封裝」可手動建置 macOS DMG、Linux AppImage 與 Windows NSIS，產物位於該次執行的 Artifacts。

---

## 💖 贊助支持

如果您覺得這個專案對您有幫助，歡迎請作者喝一杯珍奶，支持本專案的持續開發與維護！

👉 **[Give me a Boba! (請我喝杯珍奶)](https://plusone.bobaboba.me)**

---

## 📜 授權條款

本專案採用 **GNU General Public License v3.0** 授權。詳細條款請參閱 [LICENSE](LICENSE) 檔案。

---

## ⚠️ 免責聲明

**本專案為非官方遊戲登入器，使用風險自負。**

- 「FINAL FANTASY」與「FINAL FANTASY XIV」為 Square Enix Holdings Co., Ltd. 之註冊商標。
- 本專案與 Square Enix 無任何官方關聯或贊助關係。

---

<div align="center">

**Made with ❤️ for FFXIV Taiwan Community**

</div>
