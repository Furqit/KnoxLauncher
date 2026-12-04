use std::fs;
use std::path::{Path, PathBuf};

use knox_launcher::model::{Target, TargetKind};
use knox_launcher::targets::{ServerMods, TargetError, discover, read_server_ini, sort_key};
use tempfile::TempDir;

fn fixture_cache() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/cache")
}

fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).expect("create destination directory");
    for entry in fs::read_dir(from).expect("read fixture directory") {
        let entry = entry.expect("read fixture entry");
        let destination = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_tree(&entry.path(), &destination);
        } else {
            fs::copy(entry.path(), &destination).expect("copy fixture file");
        }
    }
}

#[test]
fn discover_should_list_new_game_only_when_default_exists() {
    let temp = TempDir::new().expect("tempdir");
    let cache = temp.path();
    assert!(discover(cache).is_empty());

    fs::create_dir_all(cache.join("mods")).expect("create mods directory");
    fs::write(cache.join("mods/default.txt"), "VERSION = 1,\n").expect("write default");

    assert_eq!(
        discover(cache),
        vec![Target {
            path: cache.join("mods/default.txt"),
            kind: TargetKind::NewGame,
            inherits_default: false,
        }]
    );
}

#[test]
fn discover_should_report_inheritance_per_save() {
    let temp = TempDir::new().expect("tempdir");
    let cache = temp.path();
    let own = cache.join("Saves/Sandbox/Alpine");
    let inherited = cache.join("Saves/Survival/Basecamp");
    fs::create_dir_all(&own).expect("create save with mods.txt");
    fs::create_dir_all(&inherited).expect("create save without mods.txt");
    fs::write(own.join("mods.txt"), "VERSION = 1,\n").expect("write mods.txt");

    let targets = discover(cache);
    assert_eq!(targets.len(), 2);
    assert!(targets.contains(&Target {
        path: own.join("mods.txt"),
        kind: TargetKind::Save { mode: "Sandbox".to_owned(), name: "Alpine".to_owned() },
        inherits_default: false,
    }));
    assert!(targets.contains(&Target {
        path: inherited.join("mods.txt"),
        kind: TargetKind::Save { mode: "Survival".to_owned(), name: "Basecamp".to_owned() },
        inherits_default: true,
    }));
}

#[test]
fn discover_should_ignore_multiplayer_saves() {
    let temp = TempDir::new().expect("tempdir");
    let cache = temp.path();
    let online = cache.join("Saves/Multiplayer/Online");
    fs::create_dir_all(&online).expect("create multiplayer save");
    fs::write(online.join("mods.txt"), "VERSION = 1,\n").expect("write mods.txt");

    assert!(discover(cache).is_empty());
}

#[test]
fn discover_should_list_servers_by_utf8_stem() {
    let temp = TempDir::new().expect("tempdir");
    let cache = temp.path();
    let server_dir = cache.join("Server");
    fs::create_dir_all(&server_dir).expect("create server directory");
    fs::write(server_dir.join("Bridge.ini"), "Mods=BridgeMod\n").expect("write Bridge.ini");
    fs::write(server_dir.join("Plain.ini"), "PVP=true\n").expect("write Plain.ini");
    fs::write(server_dir.join("notes.txt"), "not a server\n").expect("write note");
    fs::create_dir_all(server_dir.join("folder.ini")).expect("create directory with ini suffix");

    assert_eq!(
        discover(cache),
        vec![
            Target {
                path: server_dir.join("Bridge.ini"),
                kind: TargetKind::Server { name: "Bridge".to_owned() },
                inherits_default: false,
            },
            Target {
                path: server_dir.join("Plain.ini"),
                kind: TargetKind::Server { name: "Plain".to_owned() },
                inherits_default: false,
            },
        ]
    );
}

#[test]
fn discover_should_sort_by_kind_then_name() {
    let temp = TempDir::new().expect("tempdir");
    let cache = temp.path();
    fs::create_dir_all(cache.join("mods")).expect("create mods directory");
    fs::write(cache.join("mods/default.txt"), "VERSION = 1,\n").expect("write default");
    fs::create_dir_all(cache.join("Saves/Survival/Alpha")).expect("create survival save");
    fs::create_dir_all(cache.join("Saves/Sandbox/Zed")).expect("create sandbox save");
    fs::create_dir_all(cache.join("Server")).expect("create server directory");
    fs::write(cache.join("Server/Zed.ini"), "Mods=A\n").expect("write Zed.ini");
    fs::write(cache.join("Server/Alpha.ini"), "Mods=B\n").expect("write Alpha.ini");

    let targets = discover(cache);
    assert_eq!(
        targets.iter().map(sort_key).collect::<Vec<_>>(),
        vec![
            (0, String::new(), String::new()),
            (1, "Sandbox".to_owned(), "Zed".to_owned()),
            (1, "Survival".to_owned(), "Alpha".to_owned()),
            (2, "Alpha".to_owned(), String::new()),
            (2, "Zed".to_owned(), String::new()),
        ]
    );
    assert_eq!(
        targets.iter().map(|target| &target.path).collect::<Vec<_>>(),
        vec![
            &cache.join("mods/default.txt"),
            &cache.join("Saves/Sandbox/Zed/mods.txt"),
            &cache.join("Saves/Survival/Alpha/mods.txt"),
            &cache.join("Server/Alpha.ini"),
            &cache.join("Server/Zed.ini"),
        ]
    );
}

#[test]
fn discover_should_tolerate_missing_and_malformed_cache_entries() {
    let temp = TempDir::new().expect("tempdir");
    let cache = temp.path();
    assert!(discover(&cache.join("missing")).is_empty());

    fs::write(cache.join("Saves"), "not a directory\n").expect("write file in place of Saves");
    fs::write(cache.join("Server"), "not a directory\n").expect("write file in place of Server");
    fs::create_dir_all(cache.join("mods/default.txt")).expect("create directory named default.txt");

    assert!(discover(cache).is_empty());
}

#[test]
fn discover_should_import_the_fixture_cache() {
    let temp = TempDir::new().expect("tempdir");
    let cache = temp.path().join("cache");
    copy_tree(&fixture_cache(), &cache);

    assert_eq!(
        discover(&cache),
        vec![
            Target {
                path: cache.join("mods/default.txt"),
                kind: TargetKind::NewGame,
                inherits_default: false,
            },
            Target {
                path: cache.join("Saves/Sandbox/Alpine/mods.txt"),
                kind: TargetKind::Save { mode: "Sandbox".to_owned(), name: "Alpine".to_owned() },
                inherits_default: false,
            },
            Target {
                path: cache.join("Saves/Survival/Basecamp/mods.txt"),
                kind: TargetKind::Save { mode: "Survival".to_owned(), name: "Basecamp".to_owned() },
                inherits_default: true,
            },
            Target {
                path: cache.join("Server/Bare.ini"),
                kind: TargetKind::Server { name: "Bare".to_owned() },
                inherits_default: false,
            },
            Target {
                path: cache.join("Server/Bridge.ini"),
                kind: TargetKind::Server { name: "Bridge".to_owned() },
                inherits_default: false,
            },
        ]
    );
}

#[test]
fn read_server_ini_should_split_spaces_semicolons_and_empty_entries() {
    let temp = TempDir::new().expect("tempdir");
    let path = temp.path().join("server.ini");
    fs::write(
        &path,
        "ServerName=Bridge\nMods = BridgeMod ;  ZombieBuddy ; ; LeafBridge\nWorkshopItems =  12345 ; ; 67890\ndescription=no equals sign here\n",
    )
    .expect("write ini");

    assert_eq!(
        read_server_ini(&path).expect("parse ini"),
        ServerMods {
            mods: vec!["BridgeMod".to_owned(), "ZombieBuddy".to_owned(), "LeafBridge".to_owned(),],
            workshop_items: vec!["12345".to_owned(), "67890".to_owned()],
        }
    );
}

#[test]
fn read_server_ini_should_return_empty_lists_when_keys_are_missing() {
    let mods = read_server_ini(&fixture_cache().join("Server/Bare.ini")).expect("parse ini");
    assert_eq!(mods, ServerMods::default());
}

#[test]
fn read_server_ini_should_match_keys_exactly() {
    let temp = TempDir::new().expect("tempdir");
    let path = temp.path().join("server.ini");
    fs::write(&path, "mods=lower\nModsExtra=wrong\nworkshopitems = lower\nWorkshopItems = 42\n")
        .expect("write ini");

    assert_eq!(
        read_server_ini(&path).expect("parse ini"),
        ServerMods { mods: Vec::new(), workshop_items: vec!["42".to_owned()] }
    );
}

#[test]
fn read_server_ini_should_fail_with_io_when_file_is_missing() {
    let temp = TempDir::new().expect("tempdir");
    let path = temp.path().join("missing.ini");

    let error = read_server_ini(&path).expect_err("missing file should fail");
    match error {
        TargetError::Io { path: failed, .. } => assert_eq!(failed, path),
        other => panic!("expected Io, got {other:?}"),
    }
}

#[test]
fn read_server_ini_should_fail_with_encoding_for_non_utf8_file() {
    let temp = TempDir::new().expect("tempdir");
    let path = temp.path().join("invalid.ini");
    fs::write(&path, [b'M', b'o', b'd', b's', b'=', 0xFF]).expect("write invalid ini");

    let error = read_server_ini(&path).expect_err("invalid UTF-8 should fail");
    match error {
        TargetError::Encoding { path: failed } => assert_eq!(failed, path),
        other => panic!("expected Encoding, got {other:?}"),
    }
}
