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
NO_STRIP=1 APPIMAGE_EXTRACT_AND_RUN=1 "$deploy" --verbosity=2 --appdir "$appdir" \
    --deploy-deps-only "$bin" \
    --library "$webkit/injected-bundle/libwebkit2gtkinjectedbundle.so" \
    --library "$gio/libgiognutls.so"
mkdir -p "$lib/gio/modules" "$share/glib-2.0/schemas" "$share/icons"
ln -s ../../libgiognutls.so "$lib/gio/modules/libgiognutls.so"
cp /usr/share/glib-2.0/schemas/org.gtk.Settings.*.gschema.xml "$share/glib-2.0/schemas/"
glib-compile-schemas --strict "$share/glib-2.0/schemas"
cp -a /usr/share/icons/Adwaita "$share/icons/"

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

for executable in "$bin"/*; do
    links=$(ldd "$executable")
    if grep -q 'not found' <<<"$links"; then
        printf '%s\n' "$links" >&2
        exit 1
    fi
    for dependency in libwebkit2gtk-4.1.so.0 libjavascriptcoregtk-4.1.so.0 libgtk-3.so.0 libsoup-3.0.so.0; do
        if ! grep -Fq "=> $bin/../lib/$dependency " <<<"$links" && ! grep -Fq "=> $lib/$dependency " <<<"$links"; then
            printf '%s 未載入封裝的 %s\n' "$executable" "$dependency" >&2
            exit 1
        fi
    done
done
