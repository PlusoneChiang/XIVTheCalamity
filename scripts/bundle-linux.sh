#!/bin/bash
set -euo pipefail
appdir=$1
deploy=$2
bin="$appdir/usr/bin"
lib="$appdir/usr/lib"
share="$appdir/usr/share"
libdir=$(pkg-config --variable=libdir webkit2gtk-4.1)
webkit="$libdir/webkit2gtk-4.1"
gio=$(pkg-config --variable=giomoduledir gio-2.0)
gio=${gio:-$libdir/gio/modules}

for helper in WebKitWebProcess WebKitNetworkProcess WebKitGPUProcess; do
    if [[ "$helper" == WebKitGPUProcess && ! -f "$webkit/$helper" ]]; then continue; fi
    install -m755 "$webkit/$helper" "$bin/"
done

# linuxdeploy writes relative RUNPATHs. Avoid exporting LD_LIBRARY_PATH to Wine.
# Winit loads the host libxkbcommon-x11 at runtime. Its context must come
# from the matching host libxkbcommon, including on newer XWayland desktops.
NO_STRIP=1 APPIMAGE_EXTRACT_AND_RUN=1 "$deploy" --verbosity=2 --appdir "$appdir" \
    --exclude-library 'libxkbcommon*.so*' \
    --deploy-deps-only "$bin" \
    --library "$webkit/injected-bundle/libwebkit2gtkinjectedbundle.so" \
    --library "$gio/libgiognutls.so"
if compgen -G "$lib/libxkbcommon*.so*" >/dev/null; then
    echo 'AppImage 不應混用內附與系統的 libxkbcommon。' >&2
    exit 1
fi
mkdir -p "$lib/gio/modules" "$share/glib-2.0/schemas" "$share/icons"
ln -s ../../libgiognutls.so "$lib/gio/modules/libgiognutls.so"
cp /usr/share/glib-2.0/schemas/org.gtk.Settings.*.gschema.xml "$share/glib-2.0/schemas/"
glib-compile-schemas --strict "$share/glib-2.0/schemas"
# Keep scalable GTK controls and small raster fallbacks, not desktop cursors
# or the host's cache (which also indexes files we do not ship).
icons="$share/icons/Adwaita"
mkdir -p "$icons"
for item in index.theme scalable symbolic 16x16 24x24 32x32; do
    if [[ -e "/usr/share/icons/Adwaita/$item" ]]; then
        cp -a "/usr/share/icons/Adwaita/$item" "$icons/"
    fi
done
gtk-update-icon-cache --force "$icons"

# linuxdeploy can copy dependencies of excluded system libraries. Only drop
# known extras when no bundled ELF object references them. Check parents
# first because libXdmcp can pull in libbsd, which can pull in libmd.
for soname in libxcb-randr.so.0 libXau.so.6 libXdmcp.so.6 libbsd.so.0 libmd.so.0 libgraphite2.so.3; do
    [[ -f "$lib/$soname" ]] || continue
    needed=$(LC_ALL=C readelf -d "$bin"/* "$lib"/*.so* | awk '/\(NEEDED\)/ {print $NF}')
    if ! grep -Fxq "[$soname]" <<<"$needed"; then
        rm -- "$lib/$soname"
    fi
done

# Release WebKitGTK ignores WEBKIT_EXEC_PATH. Relocate its compiled-in
# PKGLIBEXECDIR in the staged copy only, without moving other ELF data.
python3 - "$lib/libwebkit2gtk-4.1.so.0" "$webkit" <<'PY'
import mmap
import os
import sys

with open(sys.argv[1], "r+b") as file, mmap.mmap(file.fileno(), 0) as data:
    old = os.fsencode(sys.argv[2]) + b"\0"
    new = b"/proc/self/cwd/usr/bin\0"
    offset = data.find(old)
    if offset < 0 or len(old) < len(new) or data.find(old, offset + 1) >= 0:
        sys.exit("無法確認 WebKitGTK 子程序路徑，已停止封裝")
    data[offset:offset + len(old)] = new.ljust(len(old), b"\0")
PY

for executable in "$bin"/* "$lib/libgiognutls.so" "$lib/libwebkit2gtkinjectedbundle.so"; do
    # Resolve relocations for executables. Loadable modules also depend on
    # their host process, so only check shared library resolution for them.
    flags=()
    if [[ "$executable" == "$bin/"* ]]; then flags=(-r); fi
    if ! links=$(LC_ALL=C ldd "${flags[@]}" "$executable" 2>&1) ||
        grep -Eq 'not found|undefined symbol:' <<<"$links"; then
        printf '%s\n' "$links" >&2
        exit 1
    fi
    [[ "$executable" == "$bin/"* ]] || continue
    for dependency in libwebkit2gtk-4.1.so.0 libjavascriptcoregtk-4.1.so.0 libgtk-3.so.0 libsoup-3.0.so.0; do
        if ! grep -Fq "=> $bin/../lib/$dependency " <<<"$links" && ! grep -Fq "=> $lib/$dependency " <<<"$links"; then
            printf '%s 未載入封裝的 %s\n' "$executable" "$dependency" >&2
            exit 1
        fi
    done
done
