use std::{
    fs,
    io::{ErrorKind, Read, Write},
    path::Path,
};

use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use serde_json::Value;

const MAX_SAMPLES: usize = 512;
const DAT_SIZE: usize = 8 + MAX_SAMPLES * 4;

struct Graph {
    score: u32,
    fps: Vec<u32>,
}

impl Graph {
    fn validate(&self) -> Result<()> {
        ensure!(
            self.score > 0
                && i32::try_from(self.score).is_ok()
                && (1..=MAX_SAMPLES).contains(&self.fps.len())
                && self.fps.iter().all(|&fps| i32::try_from(fps).is_ok()),
            "Benchmark 效能曲線資料無效。"
        );
        Ok(())
    }
}

fn read_file(path: &Path, limit: usize) -> Result<Option<Vec<u8>>> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => ensure!(metadata.is_file(), "Benchmark 資料必須是一般檔案。"),
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.into()),
    }
    let mut bytes = Vec::new();
    fs::File::open(path)?
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= limit, "Benchmark 資料超過大小上限。");
    Ok(Some(bytes))
}

fn data_dir(benchmark: &Path) -> Result<std::path::PathBuf> {
    let data = benchmark.join("data");
    match fs::symlink_metadata(&data) {
        Ok(metadata) => ensure!(metadata.is_dir(), "Benchmark data 必須是一般目錄。"),
        Err(error) if error.kind() == ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    Ok(data)
}

fn read_dat(path: &Path) -> Result<Option<Graph>> {
    let Some(bytes) = read_file(path, DAT_SIZE)? else {
        return Ok(None);
    };
    ensure!(bytes.len() == DAT_SIZE, "Benchmark DAT 長度無效。");
    let words: Vec<u32> = bytes
        .chunks_exact(4)
        .map(|word| u32::from_le_bytes(word.try_into().unwrap()))
        .collect();
    let count = words[1] as usize;
    ensure!(
        (1..=MAX_SAMPLES).contains(&count),
        "Benchmark DAT 取樣數量無效。"
    );
    let graph = Graph {
        score: words[0],
        fps: words[2..2 + count].to_vec(),
    };
    graph.validate()?;
    Ok(Some(graph))
}

fn write_dat(path: &Path, graph: &Graph) -> Result<()> {
    graph.validate()?;
    let parent = path.parent().context("找不到 Benchmark 資料目錄。")?;
    fs::create_dir_all(parent)?;
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    let mut bytes = [0; DAT_SIZE];
    for (chunk, value) in bytes.chunks_exact_mut(4).zip(
        [graph.score, graph.fps.len() as u32]
            .into_iter()
            .chain(graph.fps.iter().copied()),
    ) {
        chunk.copy_from_slice(&value.to_le_bytes());
    }
    temp.write_all(&bytes)?;
    temp.as_file().sync_all()?;
    temp.persist(path)?;
    Ok(())
}

const MAX_HISTORY_BYTES: usize = 64 * 1024;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Record {
    id: String,
    local_time: String,
    score: u32,
    average_fps: f64,
    width: u32,
    height: u32,
    preset: u32,
    rank: u32,
    fps: Vec<u32>,
    loading_ms: Vec<u32>,
    settings: serde_json::Map<String, Value>,
    environment: serde_json::Map<String, Value>,
}

impl Record {
    fn graph(&self) -> Graph {
        Graph {
            score: self.score,
            fps: self.fps.clone(),
        }
    }

    fn validate(&self) -> Result<()> {
        let _ = parse_id(&self.id)?;
        let stamp = self.local_time.as_bytes();
        ensure!(
            stamp.len() == 19
                && stamp.iter().enumerate().all(|(index, &byte)| match index {
                    4 | 7 => byte == b'-',
                    10 => byte == b'T',
                    13 | 16 => byte == b':',
                    _ => byte.is_ascii_digit(),
                }),
            "Benchmark 成績日期無效。"
        );
        ensure!(
            self.score > 0
                && i32::try_from(self.score).is_ok()
                && self.average_fps.is_finite()
                && self.average_fps > 0.0
                && self.width > 0
                && self.height > 0
                && self.preset <= 9
                && (1..=8).contains(&self.rank)
                && self.loading_ms.len() <= MAX_SAMPLES
                && self.settings.len() <= 128
                && self.settings.values().all(|value| {
                    value
                        .as_u64()
                        .is_some_and(|value| u32::try_from(value).is_ok())
                })
                && self.environment.len() <= 128
                && self
                    .environment
                    .values()
                    .all(|value| value.is_string() || value.is_number() || value.is_boolean()),
            "Benchmark 成績資料無效。"
        );
        if !self.fps.is_empty() {
            self.graph().validate()?;
        }
        Ok(())
    }
}

fn parse_id(id: &str) -> Result<u128> {
    let (pid, nanos) = id.split_once('-').context("Benchmark 成績識別碼無效。")?;
    ensure!(
        !pid.is_empty()
            && !nanos.is_empty()
            && pid
                .bytes()
                .chain(nanos.bytes())
                .all(|byte| byte.is_ascii_digit())
            && pid.parse::<u32>().is_ok(),
        "Benchmark 成績識別碼無效。"
    );
    Ok(nanos.parse()?)
}

fn history_dir(root: &Path) -> std::path::PathBuf {
    root.join("benchmark").join("history")
}

fn read_record(path: &Path, id: &str) -> Result<Option<(Record, Value)>> {
    let Some(bytes) = read_file(path, MAX_HISTORY_BYTES)? else {
        return Ok(None);
    };
    let value: Value = serde_json::from_slice(&bytes)?;
    let record: Record = serde_json::from_value(value.clone())?;
    record.validate()?;
    ensure!(record.id == id, "Benchmark 成績識別碼與檔名不符。");
    Ok(Some((record, value)))
}

pub fn list(root: &Path) -> Result<Vec<Value>> {
    let entries = match fs::read_dir(history_dir(root)) {
        Ok(entries) => entries,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error.into()),
    };
    let mut results = Vec::new();
    for entry in entries {
        let entry = entry?;
        let path = entry.path();
        if let Some(id) = path.file_stem().and_then(|name| name.to_str())
            && path.extension().is_some_and(|ext| ext == "json")
            && let Ok(nanos) = parse_id(id)
            && let Ok(Some((_, value))) = read_record(&path, id)
        {
            results.push((nanos, value));
        }
    }
    results.sort_unstable_by(|a, b| b.0.cmp(&a.0));
    Ok(results.into_iter().map(|(_, value)| value).collect())
}

pub(super) fn save(root: &Path, benchmark: &Path, result: &Value) -> Result<()> {
    let record: Record = serde_json::from_value(result.clone())?;
    record.validate()?;
    let history = history_dir(root);
    fs::create_dir_all(&history)?;
    let bytes = serde_json::to_vec_pretty(result)?;
    ensure!(
        bytes.len() <= MAX_HISTORY_BYTES,
        "Benchmark 資料超過大小上限。"
    );
    let mut temp = tempfile::NamedTempFile::new_in(&history)?;
    temp.write_all(&bytes)?;
    temp.as_file().sync_all()?;
    temp.persist_noclobber(history.join(format!("{}.json", record.id)))?;

    if !record.fps.is_empty() {
        let data = data_dir(benchmark)?;
        let graph = record.graph();
        write_dat(&data.join("ls.dat"), &graph)?;
        let best = data.join(format!("r{}x{}.dat", record.width, record.height));
        if read_dat(&best).is_ok_and(|old| old.is_none_or(|old| graph.score > old.score)) {
            write_dat(&best, &graph)?;
        }
        let stamp: String = record
            .local_time
            .chars()
            .filter(char::is_ascii_digit)
            .collect();
        let export = data.join(format!("s{stamp}.dat"));
        if !export.exists() {
            write_dat(&export, &graph)?;
        }
    }
    Ok(())
}

pub(super) fn prepare(
    root: &Path,
    benchmark: &Path,
    lines: &mut Vec<String>,
    selection: &str,
    width: u32,
    height: u32,
) -> Result<()> {
    let comparison = match selection {
        "best" => data_dir(benchmark)
            .and_then(|data| read_dat(&data.join(format!("r{width}x{height}.dat"))))
            .ok()
            .flatten(),
        "last" => data_dir(benchmark)
            .and_then(|data| read_dat(&data.join("ls.dat")))
            .ok()
            .flatten(),
        "none" => None,
        id => {
            parse_id(id)?;
            let (record, _) = read_record(&history_dir(root).join(format!("{id}.json")), id)?
                .context("找不到指定的 Benchmark 歷史成績。")?;
            let graph = record.graph();
            graph.validate()?;
            Some(graph)
        }
    };
    if let Some(range) = super::section_range(lines, "GHOST") {
        lines.drain(range.start - 1..range.end);
    }
    super::update_section(
        lines,
        "GHOST",
        [(
            "KEYS_COUNT",
            comparison
                .as_ref()
                .map_or(0, |graph| graph.fps.len() as u32),
        )],
    );
    if let Some(graph) = comparison {
        for (index, fps) in graph.fps.iter().enumerate() {
            lines.push(format!("K{index}={fps}"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn stores_history_and_prepares_curves_without_stale_entries() {
        let root = tempfile::tempdir().unwrap();
        let benchmark = tempfile::tempdir().unwrap();
        let mut result = json!({
            "id": "1-100", "localTime": "2026-12-17T10:53:46",
            "score": 11389, "averageFps": 65.02, "width": 1600, "height": 900,
            "preset": 4, "rank": 2, "fps": [74, 35, 100], "loadingMs": [1804],
            "settings": {}, "environment": {}
        });
        save(root.path(), benchmark.path(), &result).unwrap();
        let data = benchmark.path().join("data");
        let bytes = fs::read(data.join("ls.dat")).unwrap();
        assert_eq!(
            &bytes[..20],
            &[
                125, 44, 0, 0, 3, 0, 0, 0, 74, 0, 0, 0, 35, 0, 0, 0, 100, 0, 0, 0
            ]
        );
        assert_eq!(bytes.len(), DAT_SIZE);
        assert!(bytes[20..].iter().all(|&byte| byte == 0));

        result["id"] = json!("1-101");
        result["score"] = json!(10000);
        result["fps"] = json!([45]);
        save(root.path(), benchmark.path(), &result).unwrap();
        assert_eq!(list(root.path()).unwrap()[0]["id"], "1-101");

        let mut lines = vec!["[GHOST]".into(), "K123=500".into(), "[OTHER]".into()];
        for (selection, first) in [("best", "K0=74"), ("last", "K0=45"), ("1-100", "K0=74")] {
            prepare(
                root.path(),
                benchmark.path(),
                &mut lines,
                selection,
                1600,
                900,
            )
            .unwrap();
            assert!(lines.iter().any(|line| line == first));
            assert!(!lines.iter().any(|line| line == "K123=500"));
            assert!(lines.iter().any(|line| line == "[OTHER]"));
        }
        prepare(root.path(), benchmark.path(), &mut lines, "none", 1600, 900).unwrap();
        assert!(!lines.iter().any(|line| line.starts_with("K0=")));
        assert!(
            prepare(
                root.path(),
                benchmark.path(),
                &mut lines,
                "../1-101",
                1600,
                900
            )
            .is_err()
        );

        let best = data.join("r1600x900.dat");
        fs::write(&best, b"invalid").unwrap();
        prepare(root.path(), benchmark.path(), &mut lines, "best", 1600, 900).unwrap();
        assert!(!lines.iter().any(|line| line.starts_with("K0=")));
        result["id"] = json!("1-102");
        save(root.path(), benchmark.path(), &result).unwrap();
        assert_eq!(fs::read(&best).unwrap(), b"invalid");

        #[cfg(unix)]
        {
            let linked = tempfile::tempdir().unwrap();
            let target = tempfile::tempdir().unwrap();
            std::os::unix::fs::symlink(target.path(), linked.path().join("data")).unwrap();
            result["id"] = json!("1-103");
            assert!(save(root.path(), linked.path(), &result).is_err());
            assert_eq!(list(root.path()).unwrap().len(), 4);
            assert!(!target.path().join("ls.dat").exists());
        }
        result["id"] = json!("1-104");
        result["settings"] = json!({"fps": "invalid"});
        assert!(save(root.path(), benchmark.path(), &result).is_err());
        result["settings"] = json!({});
        result["environment"] = json!({"dxmt": {}});
        assert!(save(root.path(), benchmark.path(), &result).is_err());
    }
}
