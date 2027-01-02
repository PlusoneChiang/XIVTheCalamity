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

MANIFEST="$PROJECT_ROOT/backend/Cargo.toml"
TARGET=x86_64-unknown-linux-gnu
TARGET_DIR="$PROJECT_ROOT/backend/target"
BUILD_DIR="$TARGET_DIR/$TARGET/release"
OUTPUT_DIR="$PROJECT_ROOT/Release/linux-x64"
APP="$OUTPUT_DIR/XIVTheCalamity"

for tool in cargo pkg-config; do
    if ! command -v "$tool" >/dev/null; then
        printf '找不到 %s，請先安裝並確認它在 PATH 中。\n' "$tool" >&2
        exit 1
    fi
done

if ! pkg-config --exists webkit2gtk-4.1; then
    printf '找不到 WebKitGTK 4.1 的開發套件，請先透過系統套件管理員安裝。\n' >&2
    exit 1
fi

fetch_tool() {
    set -e  # command substitutions otherwise clear errexit
    local name=$1 url=$2 sha=$3
    local tool="$TARGET_DIR/tools/$name-$sha"
    if [[ ! -f "$tool" ]] || ! echo "$sha  $tool" | sha256sum --check --status; then
        printf '下載並驗證 %s…\n' "$name" >&2
        download="$(mktemp "$TARGET_DIR/tools/$name.XXXXXXXX")"
        trap 'rm -f "$download"' EXIT
        curl -fsSL --retry 3 "$url" -o "$download"
        echo "$sha  $download" | sha256sum --check >&2
        mv -f "$download" "$tool"
        trap - EXIT
    fi
    chmod +x "$tool"
    printf '%s' "$tool"
}

if "$appimage"; then
    mkdir -p "$TARGET_DIR/tools"
    tool=$(fetch_tool appimagetool \
        https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-x86_64.AppImage \
        e8c1169c4af66c3184d7ee110713d4be04befe671fa358e2c1591ee840553b03)
    deploy=$(fetch_tool linuxdeploy \
        https://github.com/linuxdeploy/linuxdeploy/releases/download/1-alpha-20251107-1/linuxdeploy-x86_64.AppImage \
        c20cd71e3a4e3b80c3483cef793cda3f4e990aca14014d23c544ca3ce1270b4d)
fi

cargo build --manifest-path "$MANIFEST" --release --locked --target "$TARGET" --target-dir "$TARGET_DIR"
if "$appimage"; then
    VERSION="$(awk -F'"' '/^version = / { print $2; exit }' "$MANIFEST")"
    APP="$OUTPUT_DIR/XIVTheCalamity_${VERSION}_amd64.AppImage"
    mkdir -p "$OUTPUT_DIR"
    appdir="$(mktemp -d "$BUILD_DIR/AppDir.XXXXXXXX")"
    trap 'rm -rf "$appdir"' EXIT
    install -Dm755 "$BUILD_DIR/xivthecalamity" "$appdir/usr/bin/XIVTheCalamity"
    bash scripts/bundle-linux.sh "$appdir" "$deploy"
    install -m755 scripts/linux-AppRun "$appdir/AppRun"
    cp frontend/build/icons/256x256.png "$appdir/xivthecalamity.png"
    cat > "$appdir/xivthecalamity.desktop" <<'DESKTOP'
[Desktop Entry]
Name=XIVTheCalamity
Exec=AppRun
Type=Application
Icon=xivthecalamity
Categories=Game;
DESKTOP
    chmod -R a+rX "$appdir"
    ARCH=x86_64 APPIMAGE_EXTRACT_AND_RUN=1 "$tool" "$appdir" "$APP"
    # An interactive launch uses exec, which would bypass the EXIT trap.
    rm -rf "$appdir"
    trap - EXIT
else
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
