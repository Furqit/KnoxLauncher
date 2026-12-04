use std::fs;
use std::time::{SystemTime, UNIX_EPOCH};

use knox_launcher::store::{WriteError, atomic_write, backup, write_guarded};
use tempfile::TempDir;

fn seconds_now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).expect("time after epoch").as_secs()
}

#[test]
fn atomic_write_should_create_replace_and_leave_no_temp_files() {
    let temp = TempDir::new().expect("tempdir");
    let path = temp.path().join("mods.txt");

    atomic_write(&path, b"first").expect("create file");
    assert_eq!(fs::read(&path).expect("read created file"), b"first");

    atomic_write(&path, b"second version").expect("replace file");
    assert_eq!(fs::read(&path).expect("read replaced file"), b"second version");

    let entries = fs::read_dir(temp.path()).expect("read directory");
    let names = entries.map(|entry| entry.expect("entry").file_name()).collect::<Vec<_>>();
    assert_eq!(names, [std::ffi::OsString::from("mods.txt")]);
}

#[test]
fn atomic_write_should_create_missing_parent_directories() {
    let temp = TempDir::new().expect("tempdir");
    let path = temp.path().join("Saves/Sandbox/Alpine/mods.txt");

    atomic_write(&path, b"VERSION = 1,\n").expect("write with parents");

    assert_eq!(fs::read(&path).expect("read nested file"), b"VERSION = 1,\n");
}

#[test]
fn backup_should_copy_content_into_a_created_directory() {
    let temp = TempDir::new().expect("tempdir");
    let source = temp.path().join("Saves/Sandbox/Alpine/mods.txt");
    fs::create_dir_all(source.parent().expect("source parent")).expect("create save directory");
    fs::write(&source, b"VERSION = 1,\n").expect("write source");
    let root = temp.path().join("state/backups");

    let saved = backup(&source, &root).expect("back up source").expect("file existed");

    assert!(saved.is_file());
    assert!(saved.starts_with(&root));
    assert_eq!(fs::read(&saved).expect("read backup"), b"VERSION = 1,\n");
}

#[test]
fn backup_should_return_none_for_a_missing_source() {
    let temp = TempDir::new().expect("tempdir");
    let missing = temp.path().join("missing.txt");
    let root = temp.path().join("backups");

    assert_eq!(backup(&missing, &root).expect("missing source is not an error"), None);
    assert!(!root.exists());
}

#[test]
fn backup_should_keep_only_the_newest_ten_files() {
    let temp = TempDir::new().expect("tempdir");
    let source = temp.path().join("mods.txt");
    fs::write(&source, b"current").expect("write source");
    let root = temp.path().join("backups");
    let first = backup(&source, &root).expect("first backup").expect("file existed");
    let dir = first.parent().expect("backup directory");
    let now = seconds_now();
    for offset in 1..=12 {
        let name = format!("{}.txt", now + 100 + offset);
        fs::write(dir.join(name), b"newer").expect("write older-named backup");
    }

    backup(&source, &root).expect("second backup");

    let names = fs::read_dir(dir)
        .expect("read backup directory")
        .map(|entry| entry.expect("entry").file_name().to_string_lossy().into_owned())
        .collect::<Vec<_>>();
    assert_eq!(names.len(), 10, "only ten backups should remain: {names:?}");
    assert!(names.contains(&format!("{}.txt", now + 112)));
    let oldest = first.file_name().expect("first backup name").to_string_lossy();
    assert!(
        !names.iter().any(|name| name.as_str() == oldest.as_ref()),
        "oldest backup was removed"
    );
}

#[test]
fn backup_should_append_a_suffix_for_same_second_collisions() {
    let temp = TempDir::new().expect("tempdir");
    let source = temp.path().join("mods.txt");
    fs::write(&source, b"current").expect("write source");
    let root = temp.path().join("backups");
    let first = backup(&source, &root).expect("first backup").expect("file existed");
    let dir = first.parent().expect("backup directory");
    fs::remove_file(&first).expect("remove first backup to control collisions");

    let now = seconds_now();
    fs::write(dir.join(format!("{now}.txt")), b"existing").expect("create collision");
    for suffix in 1..=20 {
        let name = format!("{now}-{suffix}.txt");
        fs::write(dir.join(name), b"existing").expect("create suffixed collision");
    }

    let saved = backup(&source, &root).expect("backup").expect("file existed");
    let name = saved.file_name().expect("backup name").to_string_lossy();
    let later_second = name
        .strip_suffix(".txt")
        .and_then(|stem| stem.parse::<u64>().ok())
        .is_some_and(|second| second > now);
    assert!(name == format!("{now}-21.txt") || later_second, "unexpected backup name: {name}");
    assert_eq!(fs::read(&saved).expect("read backup"), b"current");
}

#[test]
fn write_guarded_should_refuse_when_the_game_is_running() {
    let temp = TempDir::new().expect("tempdir");
    let path = temp.path().join("mods.txt");

    let error = write_guarded(&path, b"content", true).expect_err("running game blocks writes");

    assert!(matches!(error, WriteError::GameRunning));
    assert!(!path.exists());
}

#[test]
fn write_guarded_should_write_when_the_game_is_not_running() {
    let temp = TempDir::new().expect("tempdir");
    let path = temp.path().join("mods.txt");

    write_guarded(&path, b"content", false).expect("write is allowed");

    assert_eq!(fs::read(&path).expect("read file"), b"content");
}

#[test]
fn write_guarded_should_map_io_errors_to_the_write_error() {
    let temp = TempDir::new().expect("tempdir");
    let parent = temp.path().join("not-a-directory");
    fs::write(&parent, b"file").expect("create file standing in for a directory");
    let path = parent.join("mods.txt");

    let error = write_guarded(&path, b"content", false).expect_err("parent is a file");

    match error {
        WriteError::Io { path: failed, .. } => assert_eq!(failed, path),
        other => panic!("expected Io, got {other:?}"),
    }
}
