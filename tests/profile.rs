use std::fs;
use std::path::PathBuf;

use knox_launcher::model::LoaderKind;
use knox_launcher::profile::{JarHash, Profile, ProfileError, SCHEMA, load, save};
use tempfile::TempDir;

fn sample() -> Profile {
    Profile {
        schema: SCHEMA,
        id: "alpine".to_owned(),
        name: "Alpine".to_owned(),
        target: PathBuf::from("Saves/Survival/Alpine/mods.txt"),
        loader: LoaderKind::ZombieBuddy,
        loader_version: Some("1.2.3".to_owned()),
        jars: vec![JarHash {
            path: PathBuf::from("mods/ZombieBuddy/media/java/zb.jar"),
            sha256: "abc123".to_owned(),
        }],
    }
}

#[test]
fn save_then_load_should_round_trip() {
    let temp = TempDir::new().expect("tempdir");
    let path = temp.path().join("profiles/alpine.json");

    save(&path, &sample()).expect("save profile");

    assert_eq!(load(&path).expect("load profile"), sample());
}

#[test]
fn save_should_write_pretty_json_and_create_parent() {
    let temp = TempDir::new().expect("tempdir");
    let path = temp.path().join("nested/profiles/alpine.json");

    save(&path, &sample()).expect("save profile");
    let text = fs::read_to_string(&path).expect("read profile json");

    assert!(text.contains("\"schema\": 1"));
    assert!(text.contains("\"loader\": \"ZombieBuddy\""));
    assert!(text.contains('\n'));
    assert!(text.contains("  \"id\":"));
}

#[test]
fn load_should_refuse_newer_schema() {
    let temp = TempDir::new().expect("tempdir");
    let path = temp.path().join("newer.json");
    fs::write(
        &path,
        r#"{"schema":2,"id":"p","name":"P","target":"t","loader":"Vanilla","loader_version":null,"jars":[]}"#,
    )
    .expect("write newer schema profile");

    let error = load(&path).expect_err("newer schema must fail");
    match error {
        ProfileError::NewerSchema { found, supported } => {
            assert_eq!(found, 2);
            assert_eq!(supported, SCHEMA);
        }
        other => panic!("expected NewerSchema, got {other:?}"),
    }
}

#[test]
fn load_should_report_invalid_json() {
    let temp = TempDir::new().expect("tempdir");
    let path = temp.path().join("invalid.json");
    fs::write(&path, "{not json").expect("write invalid json");

    let error = load(&path).expect_err("invalid json must fail");
    match error {
        ProfileError::Json { path: failed, .. } => assert_eq!(failed, path),
        other => panic!("expected Json, got {other:?}"),
    }
}

#[test]
fn load_should_report_io_error_for_missing_file() {
    let temp = TempDir::new().expect("tempdir");
    let path = temp.path().join("missing.json");

    let error = load(&path).expect_err("missing file must fail");
    match error {
        ProfileError::Io { path: failed, .. } => assert_eq!(failed, path),
        other => panic!("expected Io, got {other:?}"),
    }
}
