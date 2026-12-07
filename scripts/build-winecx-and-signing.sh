#!/bin/bash
# Build Wine, strip, and sign a reusable runtime bundle.

set -eo pipefail

PROJECT_ROOT="$(cd "$(dirname "$0")/.." && pwd)"
WINE_DIR="${WINE_DIR:-$PROJECT_ROOT/wine/x86_64}"
WINE_BUILDER_DIR="$PROJECT_ROOT/wine-builder"
ENTITLEMENTS_PATH="$PROJECT_ROOT/frontend/build/entitlements.mac.plist"
SIGNED_FLAG="$WINE_DIR/.signed"
OVERRIDES_DIR="$WINE_BUILDER_DIR/overrides/lib/wine"
X86_DLLS=(d3d10core.dll d3d11.dll d3dcompiler_47.dll dxgi.dll nvapi64.dll nvngx.dll winemetal.dll)
X86_WINEMETAL="$OVERRIDES_DIR/x86_64-unix/winemetal.so"
X86_WINDOWS_DIR="$WINE_DIR/lib/wine/x86_64-windows"
X86_UNIX_DIR="$WINE_DIR/lib/wine/x86_64-unix"

if [ -z "${CSC_NAME:-}" ]; then
  echo "❌ CSC_NAME is required to sign Wine."
  exit 1
fi

if [ ! -d "$WINE_BUILDER_DIR" ]; then
  echo "❌ wine-builder not found at $WINE_BUILDER_DIR"
  exit 1
fi

if [ ! -f "$ENTITLEMENTS_PATH" ]; then
  echo "❌ Entitlements not found at $ENTITLEMENTS_PATH"
  exit 1
fi

for dll in "${X86_DLLS[@]}"; do
  override="$OVERRIDES_DIR/x86_64-windows/$dll"
  if ! file -b "$override" | grep -Eq '^PE32\+.*DLL.*x86-64'; then
    echo "Expected an x86_64 PE DLL at $override" >&2
    exit 1
  fi
done
if ! xcrun lipo -verify_arch x86_64 "$X86_WINEMETAL"; then
  echo "Expected an x86_64 Mach-O library at $X86_WINEMETAL" >&2
  exit 1
fi

echo "🍷 Building Wine..."
cd "$WINE_BUILDER_DIR"
./build.sh
cd "$PROJECT_ROOT"

if [ ! -f "$WINE_DIR/lib/wine/x86_64-unix/ntdll.so" ]; then
  echo "❌ x86_64 Wine build output not found at $WINE_DIR"
  exit 1
fi

overrides_match_build() {
  local dll
  for dll in "${X86_DLLS[@]}"; do
    cmp -s "$OVERRIDES_DIR/x86_64-windows/$dll" "$X86_WINDOWS_DIR/$dll" || return 1
  done
  codesign --verify --strict "$X86_UNIX_DIR/winemetal.so" 2>/dev/null
}

# Nix can reuse the base runtime even when the DXMT overrides have changed.
OVERRIDE_FINGERPRINT="$(
  cd "$OVERRIDES_DIR" &&
    shasum -a 256 "${X86_DLLS[@]/#/x86_64-windows/}" x86_64-unix/winemetal.so | shasum -a 256 | awk '{print $1}'
)"
if [ -f "$SIGNED_FLAG" ] && [ "$(cat "$SIGNED_FLAG")" = "$OVERRIDE_FINGERPRINT" ] && \
    overrides_match_build; then
  echo "✅ Wine is already signed ($SIGNED_FLAG exists)."
  exit 0
fi
rm -f "$SIGNED_FLAG"

echo "✂️  Stripping Wine binaries..."
find "$WINE_DIR" -type f -name "*.dylib" -exec strip -x {} \; || true
find "$WINE_DIR" -type f -name "*.so" -exec strip -x {} \; || true

echo 'Applying x86_64 DXMT overrides...'
for dll in "${X86_DLLS[@]}"; do
  cat "$OVERRIDES_DIR/x86_64-windows/$dll" > "$X86_WINDOWS_DIR/$dll"
done
cat "$X86_WINEMETAL" > "$X86_UNIX_DIR/winemetal.so"
chmod 755 "$X86_UNIX_DIR/winemetal.so"

echo "🔐 Signing Wine binaries..."
CPU_COUNT=$(sysctl -n hw.ncpu 2>/dev/null || echo 4)
find "$WINE_DIR" -type f \( -name "*.dylib" -o -name "*.so" -o -perm -111 \) -print0 \
  | xargs -0 -P "$CPU_COUNT" -n 1 codesign --force --timestamp=none --options runtime \
      --entitlements "$ENTITLEMENTS_PATH" --sign "$CSC_NAME"
codesign --verify --strict "$X86_UNIX_DIR/winemetal.so"

printf '%s\n' "$OVERRIDE_FINGERPRINT" > "$SIGNED_FLAG"
echo "✅ Wine build + signing complete at $WINE_DIR."
