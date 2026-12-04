# Rust 桌面後端

Rust／Tauri 2 和既有 C#／Photino 共用 `frontend/` 的登入頁與設定頁。`backend/src/XIVTheCalamity` 是桌面行為基準。舊的 `XIVTheCalamity.Api.NativeAOT` 獨立 HTTP 主機不在目前方案與發版流程內，Rust 版使用 Tauri IPC。

從儲存庫根目錄執行：

```sh
npm --prefix frontend ci
npm --prefix frontend run build:renderer
cargo run --manifest-path rust-backend/Cargo.toml
```

Apple Silicon macOS 也可從儲存庫根目錄執行：

```sh
./scripts/rust-build-mac-dev.sh
```

指令稿沿用 `npm run build:renderer`，產出 `Release/mac-arm64/XIVTheCalamity.app`。預設使用 ad-hoc 簽署，也可透過 `XIVTC_MAC_SIGNING_IDENTITY` 指定本機簽署憑證。

`cargo test --manifest-path rust-backend/Cargo.toml --no-default-features` 驗證純 Rust 核心。桌面建置另外需要 Tauri 各平台的 WebView 與系統開發套件。

Rust 版預設使用現有的 `XIVTheCalamity` 資料目錄，macOS 位於 `~/Library/Application Support/XIVTheCalamity`。切換版本時先關閉另一個啟動器，避免同時寫入設定或更新檔。需要並行比對時，可透過 `XIVTC_RUST_DATA_DIR` 指定獨立的絕對路徑，並選擇個別的遊戲副本。

Rust 專案目前位於實驗分支。台服 reCAPTCHA 登入、遊戲啟動與 Dalamud 的 EntryPoint／傳統注入仍需要各平台實機驗證。啟動器的後端日誌依本機日期寫入資料目錄下的 `logs/backend-YYYYMMDD.log`。

GitHub Actions 的「Rust 桌面版封裝」可手動產生 macOS DMG、Linux AppImage 和 Windows NSIS 安裝程式。現行正式版與預先發布流程使用 C#。

啟用 Rust 版的更新檢查時，將 `XIVTC_RUST_UPDATE_ENDPOINT` 與 `XIVTC_RUST_UPDATE_PUBKEY` 設為封裝時的儲存庫變數，並把對應的私鑰與密碼存為 `TAURI_SIGNING_PRIVATE_KEY` 和 `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` secrets。將簽署後的套件及 Tauri 更新資訊 JSON 部署到該端點所使用的位置。沒有設定更新端點和公鑰的本機版本會回報沒有可用的更新。
