#!/bin/bash
set -euo pipefail

usage() {
    printf '用法：%s [--build-only] [--appimage | --native]\n' "${0##*/}"
    printf '預設打包 AppImage。--native 只建置原生執行檔。--build-only 跳過啟動詢問。\n'
}

build_only=false
appimage=true
for arg in "$@"; do
    case "$arg" in
        --build-only) build_only=true ;;
        --appimage) appimage=true ;;
        --native) appimage=false ;;
        -h|--help) usage; exit 0 ;;
        *) printf '未知選項：%s\n' "$arg" >&2; usage >&2; exit 2 ;;
    esac
done

if [[ "$(uname -s)" != Linux || "$(uname -m)" != x86_64 ]]; then
    printf '此指令稿需要 x86_64 Linux。\n' >&2
    exit 1
fi

PROJECT_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$PROJECT_ROOT"

MANIFEST="$PROJECT_ROOT/rust-backend/Cargo.toml"
TARGET=x86_64-unknown-linux-gnu
TARGET_DIR="$PROJECT_ROOT/rust-backend/target"
BUILD_DIR="$TARGET_DIR/$TARGET/release"
OUTPUT_DIR="$PROJECT_ROOT/Release/linux-x64"
APP="$OUTPUT_DIR/XIVTheCalamity"

for tool in node npm cargo pkg-config; do
    if ! command -v "$tool" >/dev/null; then
        printf '找不到 %s，請先安裝並確認它在 PATH 中。\n' "$tool" >&2
        exit 1
    fi
done

if ! pkg-config --exists webkit2gtk-4.1; then
    printf '找不到 WebKitGTK 4.1 的開發套件，請先透過系統套件管理員安裝。\n' >&2
    exit 1
fi

echo '安裝鎖定的前端相依套件'
npm --prefix frontend ci

if "$appimage"; then
    echo '建置 Rust 桌面程式並打包 AppImage'
    # Tauri 的 beforeBuildCommand 會建置 Vite 前端。
    # linuxdeploy 的 AppImage 外掛可在沒有 FUSE 的環境中解壓執行。
    (
        cd rust-backend
        APPIMAGE_EXTRACT_AND_RUN=1 CARGO_TARGET_DIR="$TARGET_DIR" \
            npm exec --yes --package=@tauri-apps/cli@2 -- \
            tauri build --target "$TARGET" --bundles appimage -- --locked
    )
    VERSION="$(node -p 'require("./rust-backend/tauri.conf.json").version')"
    APPIMAGE_NAME="XIVTheCalamity_${VERSION}_amd64.AppImage"
    APP="$OUTPUT_DIR/$APPIMAGE_NAME"
    install -D -m 755 "$BUILD_DIR/bundle/appimage/$APPIMAGE_NAME" "$APP"
else
    echo '建置 Vite 前端'
    npm --prefix frontend run build:renderer

    echo '編譯 Linux Rust 桌面程式'
    cargo build --manifest-path "$MANIFEST" --release --locked --target "$TARGET" --target-dir "$TARGET_DIR"
    install -D -m 755 "$BUILD_DIR/xivthecalamity" "$APP"
fi

if [[ ! -x "$APP" ]]; then
    printf '找不到可執行的建置產物：%s\n' "$APP" >&2
    exit 1
fi
printf '建置完成 %s\n' "$APP"

if ! "$build_only" && [[ -t 0 ]]; then
    if IFS= read -r -p '是否啟動程式進行測試？[y/N] ' reply && [[ "$reply" == [Yy] ]]; then
        cd "$(dirname "$APP")"
        if "$appimage" && [[ ! -r /dev/fuse || ! -w /dev/fuse ]]; then
            exec "$APP" --appimage-extract-and-run
        fi
        exec "$APP"
    fi
fi
