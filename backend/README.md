# Rust 桌面後端

`frontend/` 的登入頁與設定頁直接使用 Tauri 2 的 `invoke` 和 `Channel` 呼叫 Rust。設定頁若透過 iframe 開啟，會沿用父頁的 IPC 通道。

| 目錄 | 職責 |
| --- | --- |
| `src/desktop/` | Tauri 視窗、IPC、命令與啟動器自動更新 |
| `src/config/` | 設定檔、全域設定、驗證與本機儲存 |
| `src/game/` | 帳號驗證、遊戲啟動與程序、版本更新和 ZiPatch |
| `src/platform/` | Wine／Proton 環境與平台專用實作，包括 macOS Game Mode Loader |
| `src/dalamud/` | Dalamud 路徑、版本查詢、安裝與注入 |

使用 Node.js 24、npm 與 Rust 工具鏈，從儲存庫根目錄執行：

```sh
npm --prefix frontend ci
npm --prefix frontend run build:renderer
cargo run --manifest-path backend/Cargo.toml
```

Apple Silicon macOS 也可從儲存庫根目錄執行：

```sh
./scripts/build-mac-dev.sh
```

指令稿沿用 `npm run build:renderer`，產出 `Release/mac-arm64/XIVTheCalamity.app`。預設使用 ad-hoc 簽署，也可透過 `XIVTC_MAC_SIGNING_IDENTITY` 指定本機簽署憑證。

`cargo test --manifest-path backend/Cargo.toml --no-default-features` 驗證純 Rust 核心。桌面建置另外需要 Tauri 各平台的 WebView 與系統開發套件。

Windows x64 可從儲存庫根目錄執行 `powershell ./scripts/build-windows.ps1`，建置 `Release/win-x64/XIVTheCalamity.exe`。只需建置時加上 `-BuildOnly`。

Rust 版預設使用現有的 `XIVTheCalamity` 資料目錄，macOS 位於 `~/Library/Application Support/XIVTheCalamity`。切換版本時先關閉另一個啟動器，避免同時寫入設定或更新檔。需要並行比對時，可透過 `XIVTC_RUST_DATA_DIR` 指定獨立的絕對路徑，並選擇個別的遊戲副本。

啟動器的後端日誌依本機日期寫入資料目錄下的 `logs/backend-YYYYMMDD.log`。

GitHub Actions 的「Rust 桌面版封裝」可手動產生 macOS DMG、Linux AppImage 和 Windows NSIS 安裝程式，並上傳至該次執行的 Artifacts。GitHub Release 發布與更新中繼資料部署另行處理。

調整應用程式版本時，同步更新 `Cargo.toml` 的套件版本與 `tauri.conf.json` 的封裝版本。

啟用 Rust 版的更新檢查時，將 `XIVTC_RUST_UPDATE_ENDPOINT` 與 `XIVTC_RUST_UPDATE_PUBKEY` 設為封裝時的儲存庫變數，並把對應的私鑰與密碼存為 `TAURI_SIGNING_PRIVATE_KEY` 和 `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` secrets。將簽署後的套件及 Tauri 更新資訊 JSON 部署到該端點所使用的位置。沒有設定更新端點和公鑰的本機版本會回報沒有可用的更新。
