mod auth;
pub mod benchmark;
mod launch;
pub mod patch;
pub mod process;
pub mod update;

pub use auth::{LoginError, login, login_client};
pub use launch::launch;

pub fn validate_game_directory(path: &std::path::Path) -> Result<(), &'static str> {
    fn directory(path: &std::path::Path) -> Result<bool, &'static str> {
        match std::fs::metadata(path) {
            Ok(metadata) if metadata.is_dir() => Ok(true),
            Ok(_) => Err("invalid"),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(_) => Err("inaccessible"),
        }
    }

    if !path.is_absolute() {
        return Err("invalid");
    }
    if !directory(path)? {
        return Err("not_found");
    }
    match (
        directory(&path.join("boot"))?,
        directory(&path.join("game"))?,
    ) {
        (true, true) => Ok(()),
        (false, false) => Err("missing_subdirs"),
        _ => Err("partial"),
    }
}

#[test]
fn game_directory_distinguishes_incomplete_and_invalid_installations() {
    use std::{fs, path::Path};
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    assert_eq!(
        validate_game_directory(Path::new("relative")),
        Err("invalid")
    );
    assert_eq!(
        validate_game_directory(&root.join("absent")),
        Err("not_found")
    );
    assert_eq!(validate_game_directory(root), Err("missing_subdirs"));
    fs::create_dir(root.join("boot")).unwrap();
    assert_eq!(validate_game_directory(root), Err("partial"));
    fs::write(root.join("game"), "").unwrap();
    assert_eq!(validate_game_directory(root), Err("invalid"));
    fs::remove_file(root.join("game")).unwrap();
    fs::create_dir(root.join("game")).unwrap();
    assert_eq!(validate_game_directory(root), Ok(()));
}
