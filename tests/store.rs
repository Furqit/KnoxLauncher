use std::fs;

use knox_launcher::store::{WriteError, atomic_write, write_guarded};
use tempfile::TempDir;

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
