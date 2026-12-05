use std::fs;
use std::path::PathBuf;

use knox_launcher::app::Session;
use knox_launcher::install::DetectEnv;
use knox_launcher::model::Platform;
use knox_launcher::targets::{ServerMods, read_server_ini, write_server_mods};
use tempfile::TempDir;

fn session(relative: &str, contents: &str) -> (TempDir, Session, PathBuf) {
    let temp = TempDir::new().expect("tempdir");
    let game_dir = temp.path().join("game");
    fs::create_dir_all(&game_dir).expect("create game directory");
    fs::write(game_dir.join("projectzomboid.jar"), b"jar").expect("write game jar");
    let cache = temp.path().join("Zomboid");
    let path = cache.join(relative);
    fs::create_dir_all(path.parent().expect("list parent")).expect("create list directory");
    fs::write(&path, contents).expect("write list");
    let env = DetectEnv {
        home: temp.path().to_path_buf(),
        platform: Platform::Linux,
        steam_roots: Vec::new(),
        manual: vec![game_dir],
        cache_dir: Some(cache),
    };
    (temp, Session::with_env(env), path)
}

#[test]
fn toggle_should_add_a_mod_once_and_preserve_maps_and_unknown_blocks() {
    let (_temp, mut session, path) =
        session("mods/default.txt", include_str!("fixtures/lists/unknown_blocks.txt"));

    session.toggle("NewMod", true).expect("enable mod");
    session.toggle("NewMod", true).expect("enable mod twice");

    let text = fs::read_to_string(&path).expect("read list");
    assert_eq!(
        text.matches("mod = NewMod,").count(),
        1,
        "enabling twice must not duplicate the id"
    );
    let list = knox_launcher::activefile::parse(&text).expect("parse rewritten list");
    assert_eq!(list.mods, ["Old", "NewMod"]);
    assert_eq!(list.maps, ["Muldraugh, KY", "West Point, KY"]);
    assert!(text.contains("// kept by hand"));
    assert!(text.contains("tweak = value,"));
    assert!(text.contains("footer = yes,"));
}

#[test]
fn toggle_should_remove_a_mod_without_touching_maps() {
    let (_temp, mut session, path) =
        session("mods/default.txt", include_str!("fixtures/lists/example.txt"));

    session.toggle("CVI", false).expect("disable mod");

    let text = fs::read_to_string(&path).expect("read list");
    let list = knox_launcher::activefile::parse(&text).expect("parse rewritten list");
    assert_eq!(list.mods, ["ZombieBuddy"]);
    assert_eq!(list.maps, ["Muldraugh, KY"]);
    assert!(!text.contains("mod = CVI,"));
}

#[test]
fn toggle_should_not_create_a_backup_of_the_original_list() {
    let (temp, mut session, _path) =
        session("mods/default.txt", include_str!("fixtures/lists/example.txt"));

    session.toggle("NewMod", true).expect("enable mod");

    assert!(!temp.path().join("Zomboid/knox-launcher/backups").exists());
    assert!(!temp.path().join("Zomboid/mods/.knox-launcher-backups").exists());
}

#[test]
fn toggle_should_add_and_remove_a_server_mod_without_losing_other_keys() {
    let (_temp, mut session, path) =
        session("Server/Bridge.ini", include_str!("fixtures/cache/Server/Bridge.ini"));

    session.toggle("Added", true).expect("enable server mod");

    let text = fs::read_to_string(&path).expect("read server ini");
    let mods = read_server_ini(&path).expect("parse server ini");
    assert_eq!(mods.mods, ["BridgeMod", "ZombieBuddy", "LeafBridge", "Added"]);
    assert_eq!(mods.workshop_items, ["12345", "67890"]);
    assert!(text.contains("ServerName=Bridge"));
    assert!(text.contains("Description=no equals sign here"));
    assert!(!text.contains("Added ;"));

    session.toggle("Added", false).expect("disable server mod");

    let mods = read_server_ini(&path).expect("parse server ini after disable");
    assert_eq!(mods.mods, ["BridgeMod", "ZombieBuddy", "LeafBridge"]);
    assert_eq!(mods.workshop_items, ["12345", "67890"]);
}

#[test]
fn toggle_should_append_missing_server_keys_in_canonical_form() {
    let (_temp, mut session, path) =
        session("Server/Bare.ini", include_str!("fixtures/cache/Server/Bare.ini"));

    session.toggle("Solo", true).expect("enable server mod");

    let text = fs::read_to_string(&path).expect("read server ini");
    assert!(text.contains("ServerName=Bare\n"));
    assert!(text.contains("\nMods=Solo\n"));
    assert!(text.ends_with("WorkshopItems=\n"));
    assert_eq!(read_server_ini(&path).expect("parse").mods, ["Solo"]);
}

#[test]
fn write_server_mods_should_replace_both_keys_and_join_without_spaces() {
    let original = "ServerName=Bridge\r\nMods = A ;  B ;\r\nWorkshopItems = 1 ; 2\r\n";
    let written = write_server_mods(
        original,
        &ServerMods {
            mods: vec!["X".to_owned(), "Y".to_owned()],
            workshop_items: vec!["9".to_owned(), "8".to_owned()],
        },
    );

    assert_eq!(written, "ServerName=Bridge\r\nMods=X;Y\r\nWorkshopItems=9;8\r\n");
    assert!(!written.contains('\n') || !written.replace("\r\n", "").contains('\n'));
}

#[test]
fn write_server_mods_should_preserve_comments_blank_lines_and_missing_keys() {
    let original = "# note\n\nMods=A\nPVP=true\n";
    let written = write_server_mods(original, &ServerMods::default());

    assert_eq!(written, "# note\n\nMods=\nPVP=true\nWorkshopItems=\n");
}

#[cfg(feature = "dev-cli")]
fn run_cli(args: &[&str]) -> std::process::Output {
    std::process::Command::new(env!("CARGO_BIN_EXE_knox-dev"))
        .args(args)
        .output()
        .expect("run knox-dev")
}

#[cfg(feature = "dev-cli")]
#[test]
fn cli_toggle_should_enable_a_mod_and_write_the_target() {
    let (temp, _session, path) =
        session("mods/default.txt", include_str!("fixtures/lists/example.txt"));
    let path_text = path.to_string_lossy().into_owned();

    let output = run_cli(&["toggle", &path_text, "Injected", "on", "--force"]);

    assert!(output.status.success(), "cli failed: {}", String::from_utf8_lossy(&output.stderr));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains(&path_text));
    assert!(!stdout.contains("backup"));
    let list = knox_launcher::activefile::parse(&fs::read_to_string(&path).expect("read list"))
        .expect("parse");
    assert_eq!(list.mods, ["ZombieBuddy", "CVI", "Injected"]);
    assert!(!temp.path().join("Zomboid/mods/.knox-launcher-backups").exists());
}
