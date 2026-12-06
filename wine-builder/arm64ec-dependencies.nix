{ pkgs ? import ./nixpkgs.nix "aarch64-darwin" }:

let
  inherit (pkgs) lib;
  gst = pkgs.gst_all_1;
  pluginSets = with gst; [
    gstreamer gst-plugins-base gst-plugins-good gst-plugins-bad gst-plugins-ugly
    (import ./gst-libav.nix pkgs)
  ];
in pkgs.runCommand "winecx-arm64ec-dependencies" {
  nativeBuildInputs = [ pkgs.pkg-config ];
  buildInputs = [ pkgs.freetype pkgs.gnutls gst.gstreamer gst.gst-plugins-base ];
} ''
  mkdir -p "$out/plugins"
  printf 'export PKG_CONFIG=%q\nexport PKG_CONFIG_PATH=%q\n' \
    ${pkgs.pkg-config}/bin/pkg-config "$PKG_CONFIG_PATH" > "$out/configure.env"
  ln -s ${lib.getLib pkgs.freetype}/lib/libfreetype.6.dylib "$out/libfreetype.6.dylib"
  ln -s ${lib.getLib pkgs.gnutls}/lib/libgnutls.30.dylib "$out/libgnutls.30.dylib"

  inspect=${lib.getBin gst.gstreamer}/bin/gst-inspect-1.0
  if [ -x "$(dirname "$inspect")/.gst-inspect-1.0-wrapped" ]; then
    inspect="$(dirname "$inspect")/.gst-inspect-1.0-wrapped"
  fi
  ln -s "$inspect" "$out/gst-inspect-1.0"

  # Use the same playback modules as the x86_64 runtime. Copy codec libraries through their dependencies.
  for name in coreelements playback asf avi isomp4 matroska libav videoparsersbad \
      deinterlace audioparsers audioconvert audioresample typefindfunctions videoconvertscale videofilter; do
    for root in ${lib.escapeShellArgs (map lib.getLib pluginSets)}; do
      plugin="$root/lib/gstreamer-1.0/libgst$name.dylib"
      if [ -f "$plugin" ]; then
        ln -s "$plugin" "$out/plugins/"
        break
      fi
    done
    test -f "$out/plugins/libgst$name.dylib" || { echo "Missing GStreamer plugin: $name" >&2; exit 1; }
  done
''
