#!/bin/bash
# Re-sign and package the ARM64EC Wine runtime with FEX and DXMT.
# Run build-winecx-arm64ec.sh first and set CSC_NAME to its signing identity.
# Usage: ./scripts/package-wine-arm64ec-release.sh [version]

set -euo pipefail

PROJECT_ROOT="$(cd "$(dirname "$0")/.." && pwd)"
WINE_SOURCE="$PROJECT_ROOT/wine-builder/winecx"
WINE_DIR="$PROJECT_ROOT/wine/arm64ec"
OUTPUT_DIR="$PROJECT_ROOT/Release"
UNIX_DIR="$WINE_DIR/lib/wine/aarch64-unix"
WINDOWS_DIR="$WINE_DIR/lib/wine/aarch64-windows"
LOADER_APP="$UNIX_DIR/wine.app"
LOADER_PLIST="$LOADER_APP/Contents/Info.plist"
PROFILE="$LOADER_APP/Contents/embedded.provisionprofile"
ENTITLEMENTS="$WINE_SOURCE/loader/wine_arm64_entitlements.plist"

fail() {
    printf '%s\n' "$1" >&2
    exit 1
}

if [ "$(uname -s)" != Darwin ] || [ "$(uname -m)" != arm64 ]; then
    fail 'Run this script from a native arm64 shell on Apple Silicon macOS.'
fi
if [ -z "${CSC_NAME:-}" ] || [ "$CSC_NAME" = - ]; then
    fail 'Set CSC_NAME to the signing identity for the embedded provisioning profile.'
fi

VERSION="${1:-}"
if [ -z "$VERSION" ]; then
    VERSION="$(git -C "$WINE_SOURCE" describe --tags --exact-match 2>/dev/null || true)"
fi
if [ "$#" -gt 1 ] || [[ ! "$VERSION" =~ ^[[:alnum:]][[:alnum:]._-]*$ ]]; then
    fail "Usage: $0 [version] (e.g. v2026.12.07.12.0.rc.1)"
fi

NATIVE_FILES=("$WINE_DIR/bin/wine" "$WINE_DIR/bin/wineserver" "$WINE_DIR/bin/gst-inspect-1.0"
    "$UNIX_DIR"/*.so "$WINE_DIR"/lib/*.dylib "$WINE_DIR"/lib/gstreamer-1.0/*.dylib)
for file in "$LOADER_PLIST" "$PROFILE" "$ENTITLEMENTS" "$WINDOWS_DIR/ntdll.dll" \
    "$WINDOWS_DIR/libarm64ecfex.dll" "$WINDOWS_DIR/xtajit64.dll" "$UNIX_DIR/libarm64ecfex.so" \
    "$WINDOWS_DIR/dxgi.dll" "$WINDOWS_DIR/d3d11.dll" "$WINDOWS_DIR/d3d10core.dll" \
    "$WINDOWS_DIR/winemetal.dll" "$WINDOWS_DIR/nvapi64.dll" "$WINDOWS_DIR/nvngx.dll" \
    "$UNIX_DIR/winemetal.so"; do
    [ -s "$file" ] || fail "Missing $file. Build the runtime with scripts/build-winecx-arm64ec.sh first."
done
cmp -s "$WINDOWS_DIR/libarm64ecfex.dll" "$WINDOWS_DIR/xtajit64.dll" \
    || fail 'The two FEX DLL names must point to the same build.'

LIPO="$(xcrun --find lipo)"
for file in "${NATIVE_FILES[@]}" "$LOADER_APP/Contents/MacOS/wine"; do
    [ -f "$file" ] && "$LIPO" -verify_arch arm64 "$file" || fail "Expected an arm64 binary at $file."
done
[ "$(plutil -extract CFBundleIdentifier raw -o - "$LOADER_PLIST")" = com.xivthecalamity.winecx.loader ] \
    || fail 'Unexpected Wine loader bundle identifier.'
[ "$(plutil -extract LSSupportsGameMode raw -o - "$LOADER_PLIST")" = true ] \
    || fail 'Game Mode support is missing from the Wine loader.'
PROFILE_TEAM="$(security cms -D -i "$PROFILE" | plutil -extract TeamIdentifier.0 raw -o - -)"

ARCHIVE_NAME="wine-macos-arm64ec-${VERSION}.tar.xz"
ARCHIVE_PATH="$OUTPUT_DIR/$ARCHIVE_NAME"
mkdir -p "$OUTPUT_DIR"
TEMP_ARCHIVE="$(mktemp "$OUTPUT_DIR/.$ARCHIVE_NAME.XXXXXX")"
trap 'rm -f "$TEMP_ARCHIVE" "$TEMP_ARCHIVE.sha256"' EXIT

printf 'Re-signing the ARM64EC Wine runtime in %s\n' "$WINE_DIR"
codesign --force --timestamp=none --sign "$CSC_NAME" "${NATIVE_FILES[@]}"
codesign --force --timestamp=none --sign "$CSC_NAME" --entitlements "$ENTITLEMENTS" "$LOADER_APP"
codesign --verify --deep --strict -R '=anchor apple generic' "$LOADER_APP" "${NATIVE_FILES[@]}"
SIGNED_TEAM="$(codesign -dv "$LOADER_APP" 2>&1 | sed -n 's/^TeamIdentifier=//p')"
[ -n "$PROFILE_TEAM" ] && [ "$SIGNED_TEAM" = "$PROFILE_TEAM" ] \
    || fail 'The signing identity does not match the embedded provisioning profile.'

printf 'Creating %s\n' "$ARCHIVE_PATH"
# Rename the archive root while retaining hard links and relative symlink targets.
COPYFILE_DISABLE=1 /usr/bin/tar -cJf "$TEMP_ARCHIVE" --exclude .DS_Store --exclude '._*' \
    -s '|^arm64ec$|wine|S' -s '|^arm64ec/|wine/|S' -C "$PROJECT_ROOT/wine" arm64ec
CHECKSUM="$(shasum -a 256 "$TEMP_ARCHIVE" | awk '{print $1}')"
printf '%s  %s\n' "$CHECKSUM" "$ARCHIVE_NAME" > "$TEMP_ARCHIVE.sha256"
chmod 644 "$TEMP_ARCHIVE" "$TEMP_ARCHIVE.sha256"
mv -f "$TEMP_ARCHIVE" "$ARCHIVE_PATH"
mv -f "$TEMP_ARCHIVE.sha256" "$ARCHIVE_PATH.sha256"

printf 'Package: %s\nChecksum: %s\n' "$ARCHIVE_PATH" "$ARCHIVE_PATH.sha256"
