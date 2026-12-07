#!/bin/bash
# Package Wine runtime for GitHub Release distribution.
# Packages a single runtime directory as a tar.xz archive.
#
# Usage:
#   ./scripts/package-wine-release.sh [version]
#
# Example:
#   ./scripts/package-wine-release.sh v2026.01.24
#   WINE_DIR="$PWD/wine/arm64ec" ./scripts/package-wine-release.sh v2026.01.24
#
# Prerequisites:
#   Build the runtime first. The default source is wine/x86_64.
#   Set CSC_NAME for x86_64 Developer ID signing.

set -e

PROJECT_ROOT="$(cd "$(dirname "$0")/.." && pwd)"
WINE_DIR="${WINE_DIR:-$PROJECT_ROOT/wine/x86_64}"
OUTPUT_DIR="$PROJECT_ROOT/Release"
OVERRIDES_DIR="$PROJECT_ROOT/wine-builder/overrides/lib/wine"
X86_DLLS=(d3d10core.dll d3d11.dll d3dcompiler_47.dll dxgi.dll nvapi64.dll nvngx.dll winemetal.dll)
X86_WINEMETAL="$OVERRIDES_DIR/x86_64-unix/winemetal.so"
ENTITLEMENTS_PATH="$PROJECT_ROOT/frontend/build/entitlements.mac.plist"

if [ ! -d "$WINE_DIR/bin" ] || [ ! -f "$WINE_DIR/bin/wine" ]; then
  echo "❌ Wine not found at $WINE_DIR"
  echo "   Please build Wine first with wine-builder/build.sh"
  exit 1
fi

# Determine version from argument or winecx submodule tag
if [ -n "$1" ]; then
  VERSION="$1"
else
  VERSION=$(cd "$PROJECT_ROOT/wine-builder/winecx" 2>/dev/null && git describe --tags --exact-match 2>/dev/null || echo "")
  if [ -z "$VERSION" ]; then
    echo "❌ No version specified and could not detect winecx tag."
    echo "   Usage: $0 <version>  (e.g. v2026.01.24)"
    exit 1
  fi
fi

# Detect architecture from wine binary
ARCH=$(file -bL "$WINE_DIR/bin/wine" | grep -o 'x86_64\|arm64' || true)
if [ "$ARCH" != x86_64 ] && [ "$ARCH" != arm64 ]; then
  echo "❌ Could not detect Wine architecture"
  exit 1
fi
if [ "$ARCH" = x86_64 ]; then
  if [ -z "${CSC_NAME:-}" ]; then
    echo "❌ CSC_NAME is required for Wine signing in package step."
    exit 1
  fi
  if [ ! -f "$ENTITLEMENTS_PATH" ]; then
    echo "❌ Entitlements not found at $ENTITLEMENTS_PATH"
    exit 1
  fi
  for dll in "${X86_DLLS[@]}"; do
    source="$OVERRIDES_DIR/x86_64-windows/$dll"
    if ! file -b "$source" | grep -Eq '^PE32\+.*DLL.*x86-64'; then
      echo "Expected an x86_64 PE DLL at $source" >&2
      exit 1
    fi
  done
  if ! xcrun lipo -verify_arch x86_64 "$X86_WINEMETAL"; then
    echo "Expected an x86_64 Mach-O library at $X86_WINEMETAL" >&2
    exit 1
  fi
fi

ARCHIVE_NAME="wine-macos-${ARCH}-${VERSION}.tar.xz"
TEMP_DIR=$(mktemp -d)
TEMP_WINE="$TEMP_DIR/wine"
trap 'rm -rf "$TEMP_DIR"' EXIT

echo "📦 Packaging Wine for GitHub Release"
echo "   Version:  $VERSION"
echo "   Arch:     $ARCH"
echo "   Source:   $WINE_DIR"
echo "   Output:   $OUTPUT_DIR/$ARCHIVE_NAME"
echo ""

# Step 1: Copy to temp directory
echo "📋 Copying Wine to temp directory..."
ditto "$WINE_DIR" "$TEMP_WINE"
chmod -R u+w "$TEMP_WINE"
# Remove macOS metadata
find "$TEMP_WINE" -name ".DS_Store" -delete 2>/dev/null || true
find "$TEMP_WINE" -name "._*" -delete 2>/dev/null || true

if [ "$ARCH" = arm64 ]; then
  # Preserve the loader's provisioning profile, entitlements, and bundle signature.
  ARM_UNIX_DIR="$TEMP_WINE/lib/wine/aarch64-unix"
  codesign --verify --strict "$ARM_UNIX_DIR/wine.app" "$TEMP_WINE/bin/wine" \
    "$TEMP_WINE/bin/wineserver" "$ARM_UNIX_DIR"/*.so
else
  echo "📋 Applying x86_64 DXMT overrides..."
  X86_WINDOWS_DIR="$TEMP_WINE/lib/wine/x86_64-windows"
  X86_UNIX_DIR="$TEMP_WINE/lib/wine/x86_64-unix"
  for dll in "${X86_DLLS[@]}"; do
    cat "$OVERRIDES_DIR/x86_64-windows/$dll" > "$X86_WINDOWS_DIR/$dll"
  done
  cat "$X86_WINEMETAL" > "$X86_UNIX_DIR/winemetal.so"
  chmod 755 "$X86_UNIX_DIR/winemetal.so"

  echo "🔐 Re-signing Wine binaries..."
  CPU_COUNT=$(sysctl -n hw.ncpu 2>/dev/null || echo 4)
  find "$TEMP_WINE" -type f \( -name "*.dylib" -o -name "*.so" -o -perm -111 \) -print0 \
    | xargs -0 -P "$CPU_COUNT" -n 1 codesign --force --timestamp=none --options runtime \
        --entitlements "$ENTITLEMENTS_PATH" --sign "$CSC_NAME"
  codesign --verify --strict "$X86_UNIX_DIR/winemetal.so"
fi

# Step 1.7: Verify Wine binaries are signed before packaging
echo "🔏 Verifying Wine code signatures..."
VERIFY_FAILED=0
for CHECK_FILE in "$TEMP_WINE/bin/wine" "$TEMP_WINE/bin/wineserver"; do
  if [ -f "$CHECK_FILE" ]; then
    CODESIGN_OUT=$(codesign -dv "$CHECK_FILE" 2>&1)
    # Accept any real certificate signature (TeamIdentifier present and not "not set")
    # Ad-hoc signatures show "TeamIdentifier=not set"; unsigned show "code object is not signed"
    if echo "$CODESIGN_OUT" | grep -q "TeamIdentifier=" && \
       ! echo "$CODESIGN_OUT" | grep -q "TeamIdentifier=not set"; then
      TEAM=$(echo "$CODESIGN_OUT" | grep "TeamIdentifier=" | head -1)
      echo "   ✅ Signed: $(basename "$CHECK_FILE") ($TEAM)"
    else
      echo "❌ Not signed with a Developer ID certificate: $CHECK_FILE"
      VERIFY_FAILED=1
    fi
  fi
done
if [ "$VERIFY_FAILED" -eq 1 ]; then
  echo ""
  echo "❌ One or more Wine binaries are not signed with a Developer ID."
  echo "   Please run scripts/build-winecx-and-signing.sh (with CSC_NAME set) first."
  exit 1
fi

# Report size after processing
PROCESSED_SIZE=$(du -sh "$TEMP_WINE" | cut -f1)
echo "   Processed size: $PROCESSED_SIZE"

# Step 4: Create tar.xz archive
echo "📦 Creating archive..."
mkdir -p "$OUTPUT_DIR"
tar -C "$TEMP_DIR" -cJf "$OUTPUT_DIR/$ARCHIVE_NAME" wine

ARCHIVE_SIZE=$(du -sh "$OUTPUT_DIR/$ARCHIVE_NAME" | cut -f1)
echo "   Archive size: $ARCHIVE_SIZE"

# Step 5: Generate SHA256 checksum
CHECKSUM=$(shasum -a 256 "$OUTPUT_DIR/$ARCHIVE_NAME" | awk '{print $1}')
echo "$CHECKSUM  $ARCHIVE_NAME" > "$OUTPUT_DIR/$ARCHIVE_NAME.sha256"
echo "   SHA256: $CHECKSUM"

echo ""
echo "✅ Package complete: $OUTPUT_DIR/$ARCHIVE_NAME"
echo "   Checksum file:   $OUTPUT_DIR/$ARCHIVE_NAME.sha256"
echo ""
echo "📤 To upload to GitHub Release:"
echo "   gh release create wine-$VERSION $OUTPUT_DIR/$ARCHIVE_NAME $OUTPUT_DIR/$ARCHIVE_NAME.sha256 \\"
echo "     --repo PlusoneChiang/XIVTheCalamity \\"
echo "     --title \"Wine $VERSION\" \\"
echo "     --notes \"Wine runtime for macOS ($ARCH)\""
