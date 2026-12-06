#!/bin/bash
# Build the pinned macOS FEX ARM64EC emulator and its Wine Unix library.

set -euo pipefail

PROJECT_ROOT="$(cd "$(dirname "$0")/.." && pwd)"
FEX_SOURCE="$PROJECT_ROOT/wine-builder/fex"
BUILD_DIR="$PROJECT_ROOT/temp/fex"
JOBS="${JOBS:-$(getconf _NPROCESSORS_ONLN 2>/dev/null || echo 4)}"

if [ "$(uname -s)" != Darwin ] || [ "$(uname -m)" != arm64 ]; then
    echo "Run this script from a native arm64 shell on Apple Silicon macOS." >&2
    exit 1
fi
if [ ! -f "$FEX_SOURCE/CMakeLists.txt" ] || [ ! -f "$FEX_SOURCE/External/fmt/CMakeLists.txt" ]; then
    echo "Initialize FEX and its dependencies with git submodule update --init --recursive wine-builder/fex." >&2
    exit 1
fi
if [ -n "${LLVM_MINGW_BIN:-}" ]; then
    LLVM_MINGW_BIN="$(cd "$LLVM_MINGW_BIN" && pwd)"
    export PATH="$LLVM_MINGW_BIN:$PATH"
elif [ -d "$PROJECT_ROOT/temp/llvm-mingw/bin" ]; then
    export PATH="$PROJECT_ROOT/temp/llvm-mingw/bin:$PATH"
fi
for tool in cmake arm64ec-w64-mingw32-clang++; do
    if ! command -v "$tool" >/dev/null; then
        echo "${tool} not found. Install CMake and make LLVM-MinGW available to this script." >&2
        exit 1
    fi
done

cmake -S "$FEX_SOURCE" -B "$BUILD_DIR/arm64ec" \
    -DCMAKE_TOOLCHAIN_FILE="$FEX_SOURCE/Data/CMake/toolchain_mingw.cmake" \
    -DMINGW_TRIPLE=arm64ec-w64-mingw32 -DCMAKE_BUILD_TYPE=Release \
    -DENABLE_LTO=OFF -DBUILD_TESTING=OFF -DENABLE_FEXCORE_PROFILER=ON \
    -DTUNE_CPU=none -DRANGES_NATIVE=OFF
cmake --build "$BUILD_DIR/arm64ec" --parallel "$JOBS" --target arm64ecfex

cmake -S "$FEX_SOURCE/Source/Windows/UnixLib" -B "$BUILD_DIR/unix" \
    -DCMAKE_CXX_COMPILER=/usr/bin/clang++ -DCMAKE_CXX_STANDARD=17 \
    -DCMAKE_BUILD_TYPE=Release -DCMAKE_OSX_ARCHITECTURES=arm64 -DCMAKE_OSX_DEPLOYMENT_TARGET=27.0
cmake --build "$BUILD_DIR/unix" --parallel "$JOBS" --target arm64ecfex_unixlib

test -f "$BUILD_DIR/arm64ec/Bin/libarm64ecfex.dll"
xcrun lipo "$BUILD_DIR/unix/libarm64ecfex.so" -verify_arch arm64
printf 'FEX ARM64EC built in %s\n' "$BUILD_DIR"
