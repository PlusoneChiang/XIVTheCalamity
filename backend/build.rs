fn main() {
    #[cfg(windows)]
    if std::env::var_os("CARGO_FEATURE_NATIVE").is_some() {
        embed_resource::compile("windows/launcher.rc", embed_resource::NONE)
            .manifest_required()
            .expect("Windows launcher resources");
    }
}
