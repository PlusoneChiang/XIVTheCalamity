use std::{fs, io::Write, path::PathBuf};

fn main() -> std::io::Result<()> {
    if std::env::var_os("CARGO_FEATURE_NATIVE").is_none() {
        return Ok(());
    }
    let font = "../shared/resources/fonts/NotoSansTC-Regular.ttf";
    println!("cargo:rerun-if-changed={font}");
    let out = PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::best());
    encoder.write_all(&fs::read(font)?)?;
    fs::write(out.join("NotoSansTC.ttf.zlib"), encoder.finish()?)?;

    #[cfg(windows)]
    {
        println!("cargo:rerun-if-changed=windows/launcher.rc");
        println!("cargo:rerun-if-changed=../frontend/build/icon.ico");
        embed_resource::compile("windows/launcher.rc", embed_resource::NONE)
            .manifest_required()
            .expect("Windows launcher resources");
    }
    Ok(())
}
