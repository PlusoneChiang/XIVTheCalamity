#!/bin/bash
set -euo pipefail

PROJECT_ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$PROJECT_ROOT"

if [[ "$(uname -s)" != Darwin || "$(uname -m)" != arm64 ]]; then
    echo "此指令稿需要 Apple Silicon macOS。" >&2
    exit 1
fi

TARGET=aarch64-apple-darwin
MANIFEST=rust-backend/Cargo.toml
OUTPUT="$PROJECT_ROOT/Release/mac-arm64"
APP="$OUTPUT/XIVTheCalamity.app"

echo "安裝鎖定的前端相依套件"
npm --prefix frontend ci

echo "打包前端"
npm --prefix frontend run build:renderer

echo "編譯 Rust 桌面程式"
cargo build --manifest-path "$MANIFEST" --release --locked --target "$TARGET" --target-dir "$PROJECT_ROOT/rust-backend/target"

mkdir -p "$OUTPUT"
STAGE="$(mktemp -d "$OUTPUT/.package.XXXXXX")"
cleanup() {
    if [[ -d "$STAGE/previous.app" && ! -e "$APP" ]]; then
        mv "$STAGE/previous.app" "$APP"
    fi
    rm -rf "$STAGE"
}
trap cleanup EXIT

BUNDLE="$STAGE/XIVTheCalamity.app"
CONTENTS="$BUNDLE/Contents"
mkdir -p "$CONTENTS/MacOS" "$CONTENTS/Resources/resources"
install -m 755 "rust-backend/target/$TARGET/release/xivthecalamity" "$CONTENTS/MacOS/XIVTheCalamity"
cp frontend/build/XIVTC.icns "$CONTENTS/Resources/"
ditto shared/resources/icon "$CONTENTS/Resources/resources/icon"

CONFIG=rust-backend/tauri.conf.json
VERSION="$(plutil -extract version raw "$CONFIG")"
cp rust-backend/macos-dev.Info.plist "$CONTENTS/Info.plist"
plutil -replace CFBundleShortVersionString -string "$VERSION" "$CONTENTS/Info.plist"
plutil -replace CFBundleVersion -string "$VERSION" "$CONTENTS/Info.plist"

echo "簽署並檢查本機測試用 App"
codesign --force --sign "${XIVTC_MAC_SIGNING_IDENTITY:--}" "$BUNDLE"
codesign --verify --strict "$BUNDLE"

if [[ -e "$APP" ]]; then
    mv "$APP" "$STAGE/previous.app"
fi
mv "$BUNDLE" "$APP"
printf '建置完成 %s\n' "$APP"

printf '是否啟動程式進行測試？[y/N] '
if IFS= read -r -n 1 reply && [[ "$reply" == [Yy] ]]; then
    printf '\n'
    open "$APP"
else
    printf '\n'
fi
