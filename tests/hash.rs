use std::fs;

use knox_launcher::hash::sha256_file;
use sha2::{Digest as _, Sha256};
use tempfile::TempDir;

fn write(path: &std::path::Path, bytes: &[u8]) {
    fs::write(path, bytes).expect("write file");
}

#[test]
fn sha256_file_should_match_known_digest() {
    let temp = TempDir::new().expect("tempdir");
    let path = temp.path().join("abc.bin");
    write(&path, b"abc");

    assert_eq!(
        sha256_file(&path).expect("hash abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
}

#[test]
fn sha256_file_should_hash_empty_file() {
    let temp = TempDir::new().expect("tempdir");
    let path = temp.path().join("empty.bin");
    write(&path, b"");

    assert_eq!(
        sha256_file(&path).expect("hash empty file"),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
}

#[test]
fn sha256_file_should_stream_past_the_buffer_boundary() {
    let temp = TempDir::new().expect("tempdir");
    let path = temp.path().join("large.bin");
    let bytes = vec![b'a'; 64 * 1024 + 17];
    write(&path, &bytes);
    let expected = format!("{:x}", Sha256::digest(&bytes));

    assert_eq!(sha256_file(&path).expect("hash large file"), expected);
}

#[test]
fn sha256_file_should_fail_for_missing_file() {
    let temp = TempDir::new().expect("tempdir");
    let path = temp.path().join("missing.bin");

    assert!(sha256_file(&path).is_err());
}
