#!/bin/bash
# Copy the selected playback plugins and their native library dependencies.
set -euo pipefail

dependencies="$1"
runtime="$2"
lib_dir="$runtime/lib"
plugin_dir="$lib_dir/gstreamer-1.0"
unix_dir="$lib_dir/wine/aarch64-unix"
mkdir -p "$plugin_dir"

relocate() {
    local binary="$1" relative_lib="$2" dependency rpath
    local -a changes=()
    while IFS= read -r dependency; do
        bundle_library "$dependency"
        changes+=(-change "$dependency" "@loader_path/$relative_lib${dependency##*/}")
    done < <(otool -L "$binary" | awk '$1 ~ /^\/nix\/store\// && !seen[$1]++ {print $1}')
    while IFS= read -r rpath; do
        changes+=(-delete_rpath "$rpath")
    done < <(otool -l "$binary" | awk '$1 == "cmd" && $2 == "LC_RPATH" {getline; getline; if ($2 ~ /^\/nix\/store\// && !seen[$2]++) print $2}')
    if [ "${#changes[@]}" -gt 0 ]; then
        install_name_tool "${changes[@]}" "$binary"
    fi
}

copy_native() {
    cat "$1" > "$2"
    chmod 755 "$2"
    xcrun lipo "$2" -verify_arch arm64
}

bundle_library() {
    local source="$1" destination="$lib_dir/${1##*/}"
    if [ -f "$destination" ]; then
        return 0
    fi
    copy_native "$source" "$destination"
    install_name_tool -id "@rpath/${destination##*/}" "$destination"
    relocate "$destination" ""
}

bundle_library "$dependencies/libfreetype.6.dylib"
bundle_library "$dependencies/libgnutls.30.dylib"
for plugin in "$dependencies"/plugins/*.dylib; do
    destination="$plugin_dir/${plugin##*/}"
    copy_native "$plugin" "$destination"
    install_name_tool -id "@rpath/${destination##*/}" "$destination"
    relocate "$destination" "../"
done
copy_native "$dependencies/gst-inspect-1.0" "$runtime/bin/gst-inspect-1.0"
relocate "$runtime/bin/gst-inspect-1.0" "../lib/"
for binary in "$unix_dir"/*.so; do
    relocate "$binary" "../../"
done
