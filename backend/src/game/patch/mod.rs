use anyhow::{Context, Result, bail, ensure};
use flate2::read::DeflateDecoder;
use sha1::{Digest, Sha1};
use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

const MAGIC: &[u8] = b"\x91ZIPATCH\r\n\x1a\n";
const BUFFER_SIZE: usize = 64 * 1024;

pub fn verify_patch(
    path: &Path,
    size: u64,
    hash_type: &str,
    block_size: u64,
    hashes: &[String],
    boot: bool,
) -> Result<()> {
    let file = File::open(path)?;
    ensure!(file.metadata()?.len() == size, "更新檔長度不符");
    match hash_type {
        "sha1" => {
            ensure!(
                block_size > 0 && size.div_ceil(block_size) == hashes.len() as u64,
                "更新清單的 SHA-1 區塊數不符"
            );
            let mut reader = BufReader::new(file);
            let mut buffer = vec![0; BUFFER_SIZE];
            let mut remaining = size;
            for (index, expected) in hashes.iter().enumerate() {
                let mut left = block_size.min(remaining);
                remaining -= left;
                let mut hash = Sha1::new();
                while left > 0 {
                    let count = left.min(BUFFER_SIZE as u64) as usize;
                    reader.read_exact(&mut buffer[..count])?;
                    hash.update(&buffer[..count]);
                    left -= count as u64;
                }
                ensure!(
                    format!("{:x}", hash.finalize()) == *expected,
                    "更新檔第 {} 個區塊的 SHA-1 不符",
                    index + 1
                );
            }
            Ok(())
        }
        _ if boot => walk(&mut BufReader::new(file), true, |_| Ok(())),
        "" => Ok(()),
        _ => bail!("不支援的更新檔雜湊格式"),
    }
}

pub fn install_patch(path: &Path, target: &Path) -> Result<()> {
    let mut reader = BufReader::new(File::open(path)?);
    // 先解析所有操作與壓縮區塊，避免在發現後段格式錯誤前改寫遊戲檔。
    walk(&mut reader, false, |operation| {
        match operation {
            Operation::AddFile { ref blocks, .. } => {
                for block in blocks {
                    block.write_to(&mut io::sink())?;
                }
            }
            Operation::RemoveAll(expansion) => {
                for folder in ["sqpack", "movie"] {
                    checked_path(target, &Path::new(folder).join(expansion_folder(expansion)))?;
                }
            }
            _ => {}
        }
        if let Some(path) = operation.path() {
            checked_path(target, path)?;
        }
        Ok(())
    })?;
    reader.rewind()?;
    checked_path(target, Path::new(""))?;
    fs::create_dir_all(target)?;
    let mut files = HashMap::new();
    walk(&mut reader, false, |operation| {
        apply(target, &mut files, operation)
    })?;
    for file in files.into_values() {
        file.sync_all()?;
    }
    Ok(())
}

fn walk(
    reader: &mut (impl Read + Seek),
    check_crc: bool,
    mut visit: impl FnMut(Operation<'_>) -> Result<()>,
) -> Result<()> {
    let length = reader.seek(SeekFrom::End(0))?;
    reader.rewind()?;
    let mut magic = [0; 12];
    reader.read_exact(&mut magic)?;
    ensure!(magic == MAGIC, "ZiPatch 檔頭錯誤");
    let mut offset = MAGIC.len() as u64;
    let mut body = Vec::new();
    let mut platform = "win32";
    loop {
        let mut frame = [0; 8];
        reader
            .read_exact(&mut frame)
            .context("ZiPatch 缺少完整的 chunk 或 EOF")?;
        let size = u32::from_be_bytes(frame[..4].try_into()?);
        ensure!(
            size <= i32::MAX as u32 && offset + 12 + u64::from(size) <= length,
            "ZiPatch chunk 長度錯誤"
        );
        let kind: [u8; 4] = frame[4..].try_into()?;
        body.try_reserve((size as usize).saturating_sub(body.len()))?;
        body.resize(size as usize, 0);
        reader.read_exact(&mut body)?;
        let mut crc = [0; 4];
        reader.read_exact(&mut crc)?;
        if check_crc {
            let mut hash = crc32fast::Hasher::new();
            hash.update(&kind);
            hash.update(&body);
            ensure!(
                hash.finalize() == u32::from_be_bytes(crc),
                "ZiPatch chunk CRC32 不符，位置 {offset}"
            );
        }
        let operation = parse(kind, &body, &mut platform)
            .with_context(|| format!("無法讀取 ZiPatch chunk，位置 {offset}"))?;
        visit(operation).with_context(|| format!("無法套用 ZiPatch chunk，位置 {offset}"))?;
        if &kind == b"EOF_" {
            return Ok(());
        }
        offset += 12 + u64::from(size);
    }
}

enum Operation<'a> {
    Skip,
    MakeDir(PathBuf),
    RemoveDir(PathBuf),
    DeleteFile(PathBuf),
    RemoveAll(u8),
    Write {
        file: PathBuf,
        offset: u64,
        bytes: &'a [u8],
        zeroes: u64,
    },
    Empty {
        file: PathBuf,
        offset: u64,
        blocks: u32,
    },
    AddFile {
        file: PathBuf,
        offset: u64,
        blocks: Vec<Block<'a>>,
    },
}

impl Operation<'_> {
    fn path(&self) -> Option<&Path> {
        match self {
            Self::MakeDir(path)
            | Self::RemoveDir(path)
            | Self::DeleteFile(path)
            | Self::Write { file: path, .. }
            | Self::Empty { file: path, .. }
            | Self::AddFile { file: path, .. } => Some(path),
            Self::Skip | Self::RemoveAll(_) => None,
        }
    }
}

fn parse<'a>(kind: [u8; 4], body: &'a [u8], platform: &mut &'static str) -> Result<Operation<'a>> {
    let mut data = Fields(body);
    match &kind {
        b"ADIR" | b"DELD" => {
            let length = data.u32()? as usize;
            let path = relative_path(data.take(length)?)?;
            Ok(if &kind == b"ADIR" {
                Operation::MakeDir(path)
            } else {
                Operation::RemoveDir(path)
            })
        }
        b"FHDR" => {
            let version = data.take(12)?[2];
            if version == 3 {
                data.take(44)?;
            }
            Ok(Operation::Skip)
        }
        b"APLY" | b"APFS" => {
            data.take(if &kind == b"APLY" { 12 } else { 16 })?;
            Ok(Operation::Skip)
        }
        b"XXXX" | b"EOF_" => Ok(Operation::Skip),
        b"SQPK" => {
            ensure!(data.u32()? as usize == body.len(), "SQPK 內外長度不相符");
            match data.byte()? {
                b'T' => {
                    data.take(3)?;
                    *platform = match data.u16()? {
                        0 => "win32",
                        1 => "ps3",
                        2 => "ps4",
                        3 => "unknown",
                        _ => bail!("未知的 SQPK 目標平台"),
                    };
                    data.take(22)?;
                    Ok(Operation::Skip)
                }
                command @ (b'X' | b'I') => {
                    data.take(if command == b'X' { 11 } else { 27 })?;
                    Ok(Operation::Skip)
                }
                b'A' => {
                    data.take(3)?;
                    let file = data.sqpack(platform, false)?;
                    let offset = u64::from(data.u32()?) << 7;
                    let length = u64::from(data.u32()?) << 7;
                    let zeroes = u64::from(data.u32()?) << 7;
                    let bytes = data.take(usize::try_from(length)?)?;
                    Ok(Operation::Write {
                        file,
                        offset,
                        bytes,
                        zeroes,
                    })
                }
                b'D' | b'E' => {
                    data.take(3)?;
                    let file = data.sqpack(platform, false)?;
                    let offset = u64::from(data.u32()?) << 7;
                    let blocks = data.u32()?;
                    data.take(4)?;
                    Ok(Operation::Empty {
                        file,
                        offset,
                        blocks,
                    })
                }
                b'H' => {
                    let is_index = match data.byte()? {
                        b'D' => false,
                        b'I' => true,
                        _ => bail!("未知的 SQPK 標頭檔案類型"),
                    };
                    let offset = match data.byte()? {
                        b'V' => 0,
                        b'I' | b'D' => 1024,
                        _ => bail!("未知的 SQPK 標頭類型"),
                    };
                    data.take(1)?;
                    let file = data.sqpack(platform, is_index)?;
                    let bytes = data.take(1024)?;
                    Ok(Operation::Write {
                        file,
                        offset,
                        bytes,
                        zeroes: 0,
                    })
                }
                b'F' => parse_file(data),
                _ => bail!("未知的 SQPK 子命令"),
            }
        }
        _ => bail!("未知的 ZiPatch chunk"),
    }
}

fn parse_file(mut data: Fields<'_>) -> Result<Operation<'_>> {
    let operation = data.byte()?;
    data.take(2)?;
    let offset = i64::from_be_bytes(data.take(8)?.try_into()?);
    data.take(8)?; // FileSize。C# 由實際區塊決定寫入長度。
    let path_length = data.u32()? as usize;
    let expansion = data.u16()?;
    data.take(2)?;
    let raw_path = data.take(path_length)?;
    if operation == b'R' {
        return Ok(Operation::RemoveAll(u8::try_from(expansion)?));
    }
    let file = relative_path(raw_path)?;
    match operation {
        b'A' => {
            let mut blocks = Vec::new();
            while !data.0.is_empty() {
                blocks.push(Block::read(&mut data)?);
            }
            Ok(Operation::AddFile {
                file,
                offset: u64::try_from(offset)?,
                blocks,
            })
        }
        b'M' => Ok(Operation::MakeDir(file)),
        b'D' => Ok(Operation::DeleteFile(file)),
        _ => bail!("未知的 SQPK 檔案操作"),
    }
}

struct Fields<'a>(&'a [u8]);
impl<'a> Fields<'a> {
    fn take(&mut self, length: usize) -> Result<&'a [u8]> {
        let (head, rest) = self
            .0
            .split_at_checked(length)
            .context("欄位超出 chunk 長度")?;
        self.0 = rest;
        Ok(head)
    }

    fn byte(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }
    fn u16(&mut self) -> Result<u16> {
        Ok(u16::from_be_bytes(self.take(2)?.try_into()?))
    }
    fn u32(&mut self) -> Result<u32> {
        Ok(u32::from_be_bytes(self.take(4)?.try_into()?))
    }
    fn i32_le(&mut self) -> Result<i32> {
        Ok(i32::from_le_bytes(self.take(4)?.try_into()?))
    }

    fn sqpack(&mut self, platform: &str, index: bool) -> Result<PathBuf> {
        let main = self.u16()?;
        let sub = self.u16()?;
        let file = self.u32()?;
        let suffix = match (index, file) {
            (true, 0) => "index".to_owned(),
            (true, n) => format!("index{n}"),
            (false, n) => format!("dat{n}"),
        };
        Ok(Path::new("sqpack")
            .join(expansion_folder((sub >> 8) as u8))
            .join(format!("{main:02x}{sub:04x}.{platform}.{suffix}")))
    }
}

struct Block<'a> {
    bytes: &'a [u8],
    expanded_len: u64,
    compressed: bool,
}

impl<'a> Block<'a> {
    fn read(data: &mut Fields<'a>) -> Result<Self> {
        let header = usize::try_from(data.i32_le()?)?;
        ensure!(header == 16, "SQPK 區塊標頭長度錯誤");
        data.take(4)?;
        let stored = usize::try_from(data.i32_le()?)?;
        let expanded = usize::try_from(data.i32_le()?)?;
        let compressed = stored != 0x7d00;
        let len = if compressed { stored } else { expanded };
        let aligned = (len + 143) & !127;
        let bytes = data.take(len)?;
        data.take(aligned - header - len)?;
        Ok(Self {
            bytes,
            expanded_len: expanded as u64,
            compressed,
        })
    }

    fn write_to(&self, output: &mut impl Write) -> Result<()> {
        if self.compressed {
            let decoder = DeflateDecoder::new(self.bytes);
            let length = io::copy(&mut decoder.take(self.expanded_len + 1), output)?;
            ensure!(length == self.expanded_len, "SQPK 解壓長度不符");
        } else {
            output.write_all(self.bytes)?;
        }
        Ok(())
    }
}

fn expansion_folder(id: u8) -> String {
    if id == 0 {
        "ffxiv".to_owned()
    } else {
        format!("ex{id}")
    }
}

fn relative_path(raw: &[u8]) -> Result<PathBuf> {
    let len = raw
        .iter()
        .rposition(|byte| *byte != 0)
        .map_or(0, |position| position + 1);
    let raw = std::str::from_utf8(&raw[..len])?;
    let mut path = PathBuf::new();
    for part in raw.trim_start_matches(['/', '\\']).split(['/', '\\']) {
        let stem = part
            .split('.')
            .next()
            .unwrap_or_default()
            .trim_end_matches(' ')
            .to_ascii_uppercase();
        let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
            || ["COM", "LPT"].iter().any(|prefix| {
                stem.strip_prefix(prefix).is_some_and(|n| {
                    matches!(
                        n,
                        "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
                    )
                })
            });
        ensure!(!part.is_empty() && !part.ends_with(['.', ' ']) && !reserved
            && !part.chars().any(|c| c.is_control() || matches!(c, ':' | '"' | '<' | '>' | '|' | '?' | '*')),
            "ZiPatch 包含不安全的輸出路徑");
        path.push(part);
    }
    Ok(path)
}

fn checked_path(root: &Path, relative: &Path) -> Result<PathBuf> {
    // 也檢查套用根目錄，避免 boot/game 本身為連結。
    check_link(root)?;
    let mut path = root.to_path_buf();
    for component in relative.components() {
        ensure!(
            matches!(component, std::path::Component::Normal(_)),
            "ZiPatch 包含不安全的輸出路徑"
        );
        path.push(component);
        check_link(&path)?;
    }
    Ok(path)
}

fn check_link(path: &Path) -> Result<()> {
    match fs::symlink_metadata(path) {
        Ok(meta) => ensure!(
            !meta.file_type().is_symlink(),
            "ZiPatch 目標路徑經過符號連結"
        ),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    Ok(())
}

fn apply(root: &Path, files: &mut HashMap<String, File>, operation: Operation<'_>) -> Result<()> {
    match operation {
        Operation::Skip => {}
        Operation::MakeDir(path) => fs::create_dir_all(checked_path(root, &path)?)?,
        Operation::RemoveDir(path) => fs::remove_dir(checked_path(root, &path)?)?,
        Operation::DeleteFile(path) => remove_file(files, &checked_path(root, &path)?)?,
        Operation::RemoveAll(expansion) => {
            for folder in ["sqpack", "movie"] {
                let directory =
                    checked_path(root, &Path::new(folder).join(expansion_folder(expansion)))?;
                let entries = match fs::read_dir(directory) {
                    Ok(entries) => entries,
                    Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                    Err(error) => return Err(error.into()),
                };
                for entry in entries {
                    let entry = entry?;
                    if !entry.file_type()?.is_file() {
                        continue;
                    }
                    let name = entry.file_name();
                    if ![".var", "00000.bk2", "00001.bk2", "00002.bk2", "00003.bk2"]
                        .iter()
                        .any(|suffix| name.to_string_lossy().ends_with(suffix))
                    {
                        remove_file(files, &entry.path())?;
                    }
                }
            }
        }
        Operation::Write {
            file,
            offset,
            bytes,
            zeroes,
        } => {
            let output = open_file(root, files, &file, offset, false)?;
            output.write_all(bytes)?;
            write_zeroes(output, zeroes)?;
        }
        Operation::Empty {
            file,
            offset,
            blocks,
        } => {
            let output = open_file(root, files, &file, offset, false)?;
            write_zeroes(output, u64::from(blocks) << 7)?;
            output.seek(SeekFrom::Start(offset))?;
            let mut header = [0; 24];
            header[..4].copy_from_slice(&128u32.to_le_bytes());
            header[12..20].copy_from_slice(&(i64::from(blocks) - 1).to_le_bytes());
            output.write_all(&header)?;
        }
        Operation::AddFile {
            file,
            offset,
            blocks,
        } => {
            let output = open_file(root, files, &file, offset, true)?;
            for block in blocks {
                block.write_to(output)?;
            }
        }
    }
    Ok(())
}

fn file_key(path: &Path) -> String {
    path.to_string_lossy().to_lowercase()
}

fn remove_file(files: &mut HashMap<String, File>, path: &Path) -> Result<()> {
    files.remove(&file_key(path));
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
    }
}

fn open_file<'a>(
    root: &Path,
    files: &'a mut HashMap<String, File>,
    path: &Path,
    offset: u64,
    add: bool,
) -> Result<&'a mut File> {
    let path = checked_path(root, path)?;
    if add && let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }

    let file = match files.entry(file_key(&path)) {
        std::collections::hash_map::Entry::Occupied(entry) => entry.into_mut(),
        std::collections::hash_map::Entry::Vacant(entry) => {
            let mut options = OpenOptions::new();
            options.write(true).create(true).truncate(false);
            #[cfg(windows)]
            {
                use std::os::windows::fs::OpenOptionsExt;
                options.share_mode(1); // 比照 C# FileShare.Read，避免更新期間內容被其他程序改寫。
            }
            entry.insert(options.open(path)?)
        }
    };
    if add && offset == 0 {
        file.set_len(0)?;
    }
    file.seek(SeekFrom::Start(offset))?;
    Ok(file)
}

fn write_zeroes(output: &mut File, mut length: u64) -> Result<()> {
    let buffer = [0u8; BUFFER_SIZE];
    while length > 0 {
        let count = length.min(BUFFER_SIZE as u64) as usize;
        output.write_all(&buffer[..count])?;
        length -= count as u64;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
