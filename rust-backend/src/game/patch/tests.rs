use super::*;
use flate2::{Compression, write::DeflateEncoder};

fn frame(patch: &mut Vec<u8>, kind: &[u8; 4], body: &[u8]) {
    patch.extend_from_slice(&(body.len() as u32).to_be_bytes());
    patch.extend_from_slice(kind);
    patch.extend_from_slice(body);
    let mut crc = crc32fast::Hasher::new();
    crc.update(kind);
    crc.update(body);
    patch.extend_from_slice(&crc.finalize().to_be_bytes());
}

fn file_command(patch: &mut Vec<u8>, command: u8, path: &[u8], data: &[u8]) {
    let mut body = vec![0; 4];
    body.extend_from_slice(&[b'F', command, 0, 0]);
    body.extend_from_slice(&0u64.to_be_bytes());
    body.extend_from_slice(&0u64.to_be_bytes());
    body.extend_from_slice(&(path.len() as u32).to_be_bytes());
    body.extend_from_slice(&1u16.to_be_bytes());
    body.extend_from_slice(&[0, 0]);
    body.extend_from_slice(path);
    body.extend_from_slice(data);
    let len = (body.len() as u32).to_be_bytes();
    body[..4].copy_from_slice(&len);
    frame(patch, b"SQPK", &body);
}

#[test]
fn applies_remove_all_and_compressed_replacement() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let game = dir.path().join("game");
    let expansion = game.join("sqpack/ex1");
    let movies = game.join("movie/ex1");
    fs::create_dir_all(expansion.join("nested"))?;
    fs::create_dir_all(&movies)?;
    fs::write(expansion.join("remove.dat"), b"old")?;
    fs::write(expansion.join("keep.var"), b"preserved")?;
    fs::write(expansion.join("nested/keep.dat"), b"untouched")?;
    fs::write(movies.join("some00000.bk2"), b"preserved")?;
    fs::write(movies.join("other.bk2"), b"old")?;

    let mut patch = MAGIC.to_vec();
    file_command(&mut patch, b'R', b"", b"");
    let content = b"new expansion file";
    let mut encoder = DeflateEncoder::new(Vec::new(), Compression::fast());
    encoder.write_all(content)?;
    let compressed = encoder.finish()?;
    let mut block = vec![0; 8];
    block[..4].copy_from_slice(&16u32.to_le_bytes());
    block.extend_from_slice(&(compressed.len() as u32).to_le_bytes());
    block.extend_from_slice(&(content.len() as u32).to_le_bytes());
    block.extend_from_slice(&compressed);
    block.resize((block.len() + 127) & !127, 0);
    file_command(&mut patch, b'A', b"/sqpack/ex1/new.dat", &block);
    frame(&mut patch, b"EOF_", b"");
    let archive = dir.path().join("good.patch");
    fs::write(&archive, &patch)?;

    verify_patch(&archive, patch.len() as u64, "", 0, &[], true)?;
    install_patch(&archive, &game)?;
    assert!(!expansion.join("remove.dat").exists());
    assert!(!movies.join("other.bk2").exists());
    assert_eq!(fs::read(expansion.join("new.dat"))?, content);
    assert_eq!(fs::read(expansion.join("keep.var"))?, b"preserved");
    assert_eq!(fs::read(expansion.join("nested/keep.dat"))?, b"untouched");
    assert_eq!(fs::read(movies.join("some00000.bk2"))?, b"preserved");
    Ok(())
}

#[test]
fn rejects_unsafe_later_operation_before_writing() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let game = dir.path().join("game");
    let mut patch = MAGIC.to_vec();
    file_command(&mut patch, b'M', b"/sqpack/ex1", b"");
    file_command(&mut patch, b'D', b"/../elsewhere", b"");
    frame(&mut patch, b"EOF_", b"");
    let file = dir.path().join("bad.patch");
    fs::write(&file, &patch)?;
    assert!(install_patch(&file, &game).is_err());
    assert!(!game.exists());
    Ok(())
}

#[test]
fn verifies_partial_final_sha1_block() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let patch = dir.path().join("download.patch");
    fs::write(&patch, b"abcdef")?;
    let hashes = ["abcd", "ef"].map(|block| format!("{:x}", Sha1::digest(block.as_bytes())));
    verify_patch(&patch, 6, "sha1", 4, &hashes, false)?;
    assert!(verify_patch(&patch, 6, "sha1", 4, &hashes[..1], false).is_err());
    fs::write(&patch, b"abcdefg")?;
    assert!(verify_patch(&patch, 6, "sha1", 4, &hashes, false).is_err());
    Ok(())
}
