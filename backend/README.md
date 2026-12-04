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

## 發布與更新

「Rust 桌面版封裝」手動執行時只上傳建置產物。推送與程式版本一致的 Git tag 時，workflow 會簽署三平台更新套件並建立 GitHub Release。

| 標籤 | GitHub 發布方式 | 更新通道 |
| --- | --- | --- |
| `v3.0.0-beta.1` | Pre-release | 推進 `pre-release.json` |
| `v3.0.0` | 正式 Release，標籤須指向預設分支上的提交 | 推進 `release.json`，正式版較新時也推進 `pre-release.json` |

更新資訊會寫入 `update-manifests` 分支，首次發布時由 workflow 建立。兩份 JSON 各自保留可用的最高版本。

### 產生 Tauri 更新金鑰

在本機從儲存庫根目錄執行，並依提示設定私鑰密碼。

```sh
mkdir -p "$HOME/.tauri"
npm exec --yes --package=@tauri-apps/cli@2 -- tauri signer generate -w "$HOME/.tauri/xivthecalamity.key"
```

保管 `.key` 私鑰、密碼與備份。正式版與測試版使用同一把金鑰，已安裝的版本會使用內建的公鑰驗證更新套件。

### GitHub Actions 設定

在儲存庫的 **Settings → Secrets and variables → Actions** 填入以下值。

| 類型 | 名稱 | 值 |
| --- | --- | --- |
| Secret | `TAURI_SIGNING_PRIVATE_KEY` | `xivthecalamity.key` 檔案內容 |
| Secret | `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | 私鑰密碼。產生金鑰時若使用空密碼，此項可省略。 |
| Variable | `XIVTC_RUST_UPDATE_PUBKEY` | `xivthecalamity.key.pub` 檔案內容 |

正式與測試更新網址預設指向 `https://raw.githubusercontent.com/PlusoneChiang/XIVTheCalamity/update-manifests/release.json` 與同目錄下的 `pre-release.json`。若更新資訊另由其他站點提供，可透過 Repository Variables 的 `XIVTC_RUST_UPDATE_ENDPOINT` 和 `XIVTC_RUST_UPDATE_PRE_RELEASE_ENDPOINT` 覆寫網址。

tag 發布時 macOS 另外使用舊發布流程的 Apple Secrets，分別是 `MAC_CERTIFICATE`（Developer ID `.p12` 的 Base64 內容）、`MAC_CERTIFICATE_PASSWORD`、`APPLE_API_KEY`（`.p8` 的 Base64 內容）、`APPLE_API_KEY_ID` 和 `APPLE_API_ISSUER`。Tauri 更新金鑰則用來驗證下載的更新套件。

### 更新版號

從儲存庫根目錄執行，將範例版號換成要發布的版本。

```sh
./scripts/bumpVersion 3.0.0-beta.1
```

指令會同步更新 `backend/Cargo.toml`、`backend/Cargo.lock` 和 `backend/tauri.conf.json`，並顯示對應的發布 tag。準備發布時，再為包含這些變更的 commit 建立並推送該 tag。

啟動器依照「接收測試通道更新」選擇更新網址。測試通道公布正式版和測試版中版本較高的版本，Tauri 只提供比本機更新的版本。
