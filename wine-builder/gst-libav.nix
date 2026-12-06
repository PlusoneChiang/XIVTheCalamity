pkgs: pkgs.gst_all_1.gst-libav.override {
  # Disable the external video encoders for the playback runtime.
  ffmpeg-headless = pkgs.ffmpeg-headless.override {
    withX264 = false;
    withX265 = false;
    withAom = false;
    withSvtav1 = false;
  };
}
