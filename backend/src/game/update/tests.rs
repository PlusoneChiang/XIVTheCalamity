use super::*;

#[test]
fn taiwan_list_filters_and_orders_repositories() {
    let mut versions = std::array::from_fn(|_| None);
    versions[1] = Some("2026.01.02.0000.0000".to_owned());
    let row = |version, path| {
        format!("10\t-\t-\t-\t{version}\tsha1\t10\tdeadbeef\thttp://{PATCH_HOST}/{path}")
    };
    let ex1 = row("2026.01.04.0000.0000", "game/ex1/hash/ex1.patch");
    let game = row("2026.01.03.0000.0000", "game/hash/game.patch");
    let old = row("2026.01.01.0000.0000", "game/hash/old.patch");
    let boot = row("2026.01.04.0000.0000", "boot/hash/boot.patch");
    let text =
        format!("1\r\n2\r\n3\r\n4\r\n5\r\n{ex1}\r\n{old}\r\n{game}\r\n{game}\r\n{boot}\r\n--\r\n");
    let patches = parse_required(&text, &versions).unwrap();
    assert_eq!(
        patches.iter().map(|p| p.repository).collect::<Vec<_>>(),
        [1, 2]
    );
    assert!(patches[0].url.starts_with("https://"));
    assert_eq!(total_size(&patches).unwrap(), 20);
}

#[test]
fn cached_batch_commits_versions_and_cleans_up() {
    let root = tempfile::tempdir().unwrap();
    let patch_dir = root.path().join(".patches/Ex1");
    fs::create_dir_all(&patch_dir).unwrap();
    let mut bytes = b"\x91ZIPATCH\r\n\x1a\n\0\0\0\0EOF_".to_vec();
    bytes.extend_from_slice(&crc32fast::hash(b"EOF_").to_be_bytes());
    let patches: Vec<_> = ["2026.01.02.0000.0000", "2026.01.03.0000.0000"]
        .into_iter()
        .map(|version| {
            let file_name = format!("D{version}.patch");
            fs::write(patch_dir.join(&file_name), &bytes).unwrap();
            Patch {
                repository: 2,
                file_name,
                version: version.to_owned(),
                hash_type: String::new(),
                hash_block_size: 0,
                hashes: Vec::new(),
                url: String::new(),
                size: bytes.len() as u64,
            }
        })
        .collect();
    let mut installs = Vec::new();
    let mut checks = 0;
    install_batch(
        &Client::new(),
        root.path(),
        &patches,
        &AtomicBool::new(false),
        &mut |installation| {
            assert_eq!(installation, root.path());
            checks += 1;
            Ok(())
        },
        &mut |_, value| {
            if let Some(name) = value.get("installingFileName").and_then(Value::as_str) {
                installs.push(name.to_owned());
            }
        },
    )
    .unwrap();
    assert_eq!(checks, patches.len());
    backup_versions(root.path());
    assert_eq!(
        installs,
        patches
            .iter()
            .map(|patch| patch.file_name.as_str())
            .collect::<Vec<_>>()
    );
    let current = fs::read_to_string(root.path().join(version_file(2))).unwrap();
    let backup =
        fs::read_to_string(root.path().join(version_file(2).with_extension("bck"))).unwrap();
    assert_eq!(current, "2026.01.03.0000.0000");
    assert_eq!(backup, current);
    assert_eq!(fs::read_dir(patch_dir).unwrap().count(), 0);
}
