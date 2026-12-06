#!/bin/bash
# Build and sign the Apple Silicon Wine runtime with FEX and DXMT.
# Use LLVM_MINGW_BIN, the local temp/llvm-mingw/bin directory, or PATH.
# Use the Wine distribution profile in the home directory and sign with CSC_NAME.

set -euo pipefail

PROJECT_ROOT="$(cd "$(dirname "$0")/.." && pwd)"
WINE_SOURCE="$PROJECT_ROOT/wine-builder/winecx"
DEFAULT_BUILD_DIR="$PROJECT_ROOT/temp/wine-arm64ec"
BUILD_DIR="${WINE_ARM64EC_BUILD_DIR:-$DEFAULT_BUILD_DIR}"
FEX_BUILD_DIR="$PROJECT_ROOT/temp/fex"
WINE_DIR="$PROJECT_ROOT/wine/arm64ec"
DEPENDENCIES="$PROJECT_ROOT/temp/wine-arm64ec-dependencies"
CROSS_FLAGS="-O2 -g0"
# Match PE file offsets to the macOS page size while keeping Wine's section alignment.
CROSS_LINK_FLAGS="-s -Wl,--file-alignment,$(getconf PAGESIZE)"
DXMT_DIR="$PROJECT_ROOT/wine-builder/overrides/lib/wine"
DXMT_DLLS=(d3d10core.dll d3d11.dll dxgi.dll winemetal.dll nvapi64.dll nvngx.dll)
PROFILE_SOURCE="$HOME/XTC_Wine_ARM64_Distribution.provisionprofile"
WINE_BUNDLE_ID="com.xivthecalamity.winecx.loader"

if [ "$(uname -s)" != Darwin ] || [ "$(uname -m)" != arm64 ]; then
    echo "Run this script from a native arm64 shell on Apple Silicon macOS." >&2
    exit 1
fi
if [ ! -x "$WINE_SOURCE/configure" ]; then
    echo "WineCX configure is missing. Initialize the wine-builder/winecx submodule first." >&2
    exit 1
fi
if [ ! -f "$PROFILE_SOURCE" ]; then
    echo "Wine distribution provisioning profile not found at $PROFILE_SOURCE" >&2
    exit 1
fi
if [ -z "${CSC_NAME:-}" ] || [ "$CSC_NAME" = - ]; then
    echo "Set CSC_NAME to the signing identity for the distribution provisioning profile." >&2
    exit 1
fi

if [ -z "${LLVM_MINGW_BIN:-}" ] && [ -d "$PROJECT_ROOT/temp/llvm-mingw/bin" ]; then
    LLVM_MINGW_BIN="$PROJECT_ROOT/temp/llvm-mingw/bin"
fi
if [ -n "${LLVM_MINGW_BIN:-}" ]; then
    LLVM_MINGW_BIN="$(cd "$LLVM_MINGW_BIN" && pwd)"
    export PATH="$LLVM_MINGW_BIN:$PATH"
fi
for tool in aarch64-w64-mingw32-clang arm64ec-w64-mingw32-clang x86_64-w64-mingw32-clang llvm-readobj llvm-strip; do
    if ! command -v "$tool" >/dev/null; then
        echo "${tool} not found. Add LLVM-MinGW to PATH or set LLVM_MINGW_BIN to its bin directory." >&2
        exit 1
    fi
done
for dll in "${DXMT_DLLS[@]}"; do
    if ! llvm-readobj --file-headers "$DXMT_DIR/aarch64-windows/$dll" | grep -Fx 'Format: COFF-ARM64X' >/dev/null; then
        echo "Expected an ARM64X DXMT module at $DXMT_DIR/aarch64-windows/$dll" >&2
        exit 1
    fi
done
xcrun lipo "$DXMT_DIR/aarch64-unix/winemetal.so" -verify_arch arm64

# Use Homebrew Bison when the system version is too old for Wine.
if [ "$(command -v bison)" = /usr/bin/bison ] && [ -x /opt/homebrew/opt/bison/bin/bison ]; then
    export PATH="/opt/homebrew/opt/bison/bin:$PATH"
fi

NIX_BUILD="$(command -v nix-build || true)"
NIX_BUILD="${NIX_BUILD:-/nix/var/nix/profiles/default/bin/nix-build}"
if [ ! -x "$NIX_BUILD" ]; then
    echo "Nix is required to build the Apple Silicon font, TLS, and playback dependencies." >&2
    exit 1
fi
mkdir -p "$PROJECT_ROOT/temp"
"$NIX_BUILD" "$PROJECT_ROOT/wine-builder/arm64ec-dependencies.nix" --out-link "$DEPENDENCIES"
source "$DEPENDENCIES/configure.env"

SDKROOT="$(xcrun --sdk macosx --show-sdk-path)"
export SDKROOT
export MACOSX_DEPLOYMENT_TARGET=27.0
export CODESIGN_IDENTITY="$CSC_NAME"
# Use a relative profile path in the generated Wine Makefile.
export PROVISIONING_PROFILE=wine-arm64.provisionprofile
mkdir -p "$BUILD_DIR"
cp "$PROFILE_SOURCE" "$BUILD_DIR/$PROVISIONING_PROFILE"
cd "$BUILD_DIR"
BUILD_DIR="$PWD"

"$PROJECT_ROOT/scripts/build-fex-arm64ec.sh"

# Wine's make rules do not rebuild existing outputs when only flags change.
if [ -f Makefile ] && { ! grep -Fxq "arm64ec_CFLAGS = $CROSS_FLAGS" Makefile ||
    ! grep -Fq "arm64ec_LDFLAGS = $CROSS_LINK_FLAGS" Makefile; }; then
    make clean
fi
CC="/usr/bin/clang -arch arm64" CXX="/usr/bin/clang++ -arch arm64" \
    CFLAGS="-O2 -g0" CXXFLAGS="-O2 -g0" CROSSCFLAGS="$CROSS_FLAGS" CROSSLDFLAGS="$CROSS_LINK_FLAGS" \
    ac_cv_lib_soname_freetype='@loader_path/../../libfreetype.6.dylib' \
    ac_cv_lib_soname_gnutls='@loader_path/../../libgnutls.30.dylib' \
    "$WINE_SOURCE/configure" \
    --prefix=/usr/local \
    --enable-archs=arm64ec,aarch64 \
    --enable-silent-rules \
    --with-mingw=llvm-mingw \
    --disable-tests \
    --disable-ir50_32 \
    --without-x \
    --with-freetype \
    --with-gnutls \
    --with-gstreamer

printf 'Installing into a clean ARM64EC output directory\n'
GST_REGISTRY_CACHE="$BUILD_DIR/gstreamer-registry.bin"
rm -rf "$WINE_DIR"
rm -f "$GST_REGISTRY_CACHE"
trap 'rm -rf "$WINE_DIR"; rm -f "$GST_REGISTRY_CACHE"' EXIT
make -j "${JOBS:-$(getconf _NPROCESSORS_ONLN 2>/dev/null || echo 4)}" install-lib prefix="$WINE_DIR" DESTDIR=
LOADER_APP="$WINE_DIR/lib/wine/aarch64-unix/wine.app"
xcrun lipo "$LOADER_APP/Contents/MacOS/wine" -verify_arch arm64
xcrun lipo "$WINE_DIR/bin/wineserver" -verify_arch arm64
WINDOWS_DIR="$WINE_DIR/lib/wine/aarch64-windows"
test -f "$WINDOWS_DIR/ntdll.dll"
test -f "$WINE_DIR/lib/wine/aarch64-unix/ntdll.so"
FEX_DLL="$FEX_BUILD_DIR/arm64ec/Bin/libarm64ecfex.dll"
llvm-strip --strip-all -o "$WINDOWS_DIR/libarm64ecfex.dll" "$FEX_DLL"
# Keep both emulator names with a single on-disk copy.
ln -f "$WINDOWS_DIR/libarm64ecfex.dll" "$WINDOWS_DIR/xtajit64.dll"
cp "$FEX_BUILD_DIR/unix/libarm64ecfex.so" "$WINE_DIR/lib/wine/aarch64-unix/"

printf 'Applying ARM64 DXMT overrides\n'
# Copy the file contents because macOS cp can propagate download quarantine metadata.
for dll in "${DXMT_DLLS[@]}"; do
    cat "$DXMT_DIR/aarch64-windows/$dll" > "$WINDOWS_DIR/$dll"
done
cat "$DXMT_DIR/aarch64-unix/winemetal.so" > "$WINE_DIR/lib/wine/aarch64-unix/winemetal.so"
chmod 755 "$WINE_DIR/lib/wine/aarch64-unix/winemetal.so"

printf 'Packaging font, TLS, and playback dependencies\n'
bash "$PROJECT_ROOT/wine-builder/package-arm64ec-dependencies.sh" "$DEPENDENCIES" "$WINE_DIR"

printf 'Signing the Wine runtime and loader bundle\n'
NATIVE_FILES=("$WINE_DIR/bin/wine" "$WINE_DIR/bin/wineserver" "$WINE_DIR/bin/gst-inspect-1.0"
    "$WINE_DIR"/lib/wine/aarch64-unix/*.so "$WINE_DIR"/lib/*.dylib "$WINE_DIR"/lib/gstreamer-1.0/*.dylib)
codesign --force --timestamp=none --sign "$CODESIGN_IDENTITY" "${NATIVE_FILES[@]}"
codesign --verify --strict "${NATIVE_FILES[@]}"
cmp "$PROFILE_SOURCE" "$LOADER_APP/Contents/embedded.provisionprofile"
INFO_PLIST="$LOADER_APP/Contents/Info.plist"
plutil -replace CFBundleIdentifier -string "$WINE_BUNDLE_ID" "$INFO_PLIST"
plutil -replace LSSupportsGameMode -bool true "$INFO_PLIST"
codesign --force --timestamp=none --sign "$CODESIGN_IDENTITY" \
    --entitlements "$WINE_SOURCE/loader/wine_arm64_entitlements.plist" "$LOADER_APP"
codesign --verify --strict "$LOADER_APP"
for element in asfdemux avdec_wmv3; do
    GST_PLUGIN_SYSTEM_PATH_1_0= GST_REGISTRY_FORK=no GST_REGISTRY="$GST_REGISTRY_CACHE" \
        GST_PLUGIN_PATH_1_0="$WINE_DIR/lib/gstreamer-1.0" \
        "$WINE_DIR/bin/gst-inspect-1.0" "$element" >/dev/null
done
"$WINE_DIR/bin/wine" --version
trap - EXIT
rm -f "$GST_REGISTRY_CACHE"

cd "$PROJECT_ROOT"
if [ "$BUILD_DIR" = "$DEFAULT_BUILD_DIR" ]; then
    rm -rf "$DEFAULT_BUILD_DIR"
fi
rm -rf "$FEX_BUILD_DIR"
rm -f "$DEPENDENCIES"

printf 'Wine ARM64EC installed in %s\n' "$WINE_DIR"
