#!/bin/bash
set -euo pipefail

PROJECT_ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$PROJECT_ROOT"

if [[ "$(uname -s)" != Darwin || "$(uname -m)" != arm64 ]]; then
    echo "此指令稿需要 Apple Silicon macOS。" >&2
    exit 1
fi

TARGET=aarch64-apple-darwin
MANIFEST=backend/Cargo.toml
OUTPUT="$PROJECT_ROOT/Release/mac-arm64"
APP="$OUTPUT/XIVTheCalamity.app"

echo "編譯 Rust 桌面程式"
cargo build --manifest-path "$MANIFEST" --release --locked --target "$TARGET" --target-dir "$PROJECT_ROOT/backend/target"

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
install -m 755 "backend/target/$TARGET/release/xivthecalamity" "$CONTENTS/MacOS/XIVTheCalamity"
cp frontend/build/XIVTC.icns "$CONTENTS/Resources/"
ditto shared/resources/icon "$CONTENTS/Resources/resources/icon"

VERSION="$(awk -F'"' '/^version = / { print $2; exit }' "$MANIFEST")"
cp backend/macos-dev.Info.plist "$CONTENTS/Info.plist"
plutil -replace CFBundleShortVersionString -string "$VERSION" "$CONTENTS/Info.plist"
plutil -replace CFBundleVersion -string "$VERSION" "$CONTENTS/Info.plist"

echo "簽署並檢查本機測試用 App"
sign_args=(--force)
if [[ -n "${XIVTC_MAC_SIGNING_IDENTITY:-}" ]]; then
    sign_args+=(--options runtime --timestamp)
fi
codesign "${sign_args[@]}" --sign "${XIVTC_MAC_SIGNING_IDENTITY:--}" "$BUNDLE"
codesign --verify --strict "$BUNDLE"

if [[ -e "$APP" ]]; then
    mv "$APP" "$STAGE/previous.app"
fi
mv "$BUNDLE" "$APP"
printf '建置完成 %s\n' "$APP"

if [[ "${1:-}" == --build-only ]]; then exit 0; fi
printf '是否啟動程式進行測試？[y/N] '
if IFS= read -r -n 1 reply && [[ "$reply" == [Yy] ]]; then
    printf '\n'
    open "$APP"
else
    printf '\n'
fi
