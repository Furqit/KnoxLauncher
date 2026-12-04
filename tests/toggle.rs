use std::fs;
use std::path::{Path, PathBuf};

use knox_launcher::activefile;
use knox_launcher::store;
use knox_launcher::targets::{ServerMods, read_server_ini, write_server_mods};
use tempfile::TempDir;

fn toggle_id(ids: &mut Vec<String>, id: &str, on: bool) {
    if on {
        if !ids.iter().any(|existing| existing.as_str() == id) {
            ids.push(id.to_owned());
        }
    } else {
        ids.retain(|existing| existing.as_str() != id);
    }
}

fn is_ini(path: &Path) -> bool {
    path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("ini"))
}

fn toggle(path: &Path, id: &str, on: bool) -> Option<PathBuf> {
    let text = fs::read_to_string(path).expect("read target");
    let root = path.parent().expect("target parent").join(".knox-launcher-backups");
    let saved = store::backup(path, &root).expect("backup target");
    let written = if is_ini(path) {
        let mut mods = read_server_ini(path).expect("read server ini");
        toggle_id(&mut mods.mods, id, on);
        write_server_mods(&text, &mods)
    } else {
        let mut list = activefile::parse(&text).expect("parse active list");
        toggle_id(&mut list.mods, id, on);
        activefile::replace_mods(&text, &list.mods).expect("rewrite active list")
    };
    store::write_guarded(path, written.as_bytes(), false).expect("write target");
    saved
}

fn list_file(name: &str, contents: &str) -> (TempDir, PathBuf) {
    let temp = TempDir::new().expect("tempdir");
    let path = temp.path().join(name);
    fs::write(&path, contents).expect("write list");
    (temp, path)
}

#[test]
fn toggle_should_add_a_mod_once_and_preserve_maps_and_unknown_blocks() {
    let (_temp, path) = list_file("mods.txt", include_str!("fixtures/lists/unknown_blocks.txt"));

    toggle(&path, "NewMod", true);
    toggle(&path, "NewMod", true);

    let text = fs::read_to_string(&path).expect("read list");
    assert_eq!(
        text.matches("mod = NewMod,").count(),
        1,
        "enabling twice must not duplicate the id"
    );
    let list = activefile::parse(&text).expect("parse rewritten list");
    assert_eq!(list.mods, ["Old", "NewMod"]);
    assert_eq!(list.maps, ["Muldraugh, KY", "West Point, KY"]);
    assert!(text.contains("// kept by hand"));
    assert!(text.contains("tweak = value,"));
    assert!(text.contains("footer = yes,"));
}

#[test]
fn toggle_should_remove_a_mod_without_touching_maps() {
    let (_temp, path) = list_file("mods.txt", include_str!("fixtures/lists/example.txt"));

    toggle(&path, "CVI", false);

    let text = fs::read_to_string(&path).expect("read list");
    let list = activefile::parse(&text).expect("parse rewritten list");
    assert_eq!(list.mods, ["ZombieBuddy"]);
    assert_eq!(list.maps, ["Muldraugh, KY"]);
    assert!(!text.contains("mod = CVI,"));
}

#[test]
fn toggle_should_leave_a_backup_of_the_original_list() {
    let (_temp, path) = list_file("mods.txt", include_str!("fixtures/lists/example.txt"));
    let original = fs::read(&path).expect("read original");

    let saved = toggle(&path, "NewMod", true).expect("backup was created");

    assert_eq!(fs::read(&saved).expect("read backup"), original);
    assert!(saved.to_string_lossy().contains(".knox-launcher-backups"));
}

#[test]
fn toggle_should_add_and_remove_a_server_mod_without_losing_other_keys() {
    let (_temp, path) = list_file("Bridge.ini", include_str!("fixtures/cache/Server/Bridge.ini"));

    toggle(&path, "Added", true);

    let text = fs::read_to_string(&path).expect("read server ini");
    let mods = read_server_ini(&path).expect("parse server ini");
    assert_eq!(mods.mods, ["BridgeMod", "ZombieBuddy", "LeafBridge", "Added"]);
    assert_eq!(mods.workshop_items, ["12345", "67890"]);
    assert!(text.contains("ServerName=Bridge"));
    assert!(text.contains("Description=no equals sign here"));
    assert!(!text.contains("Added ;"));

    toggle(&path, "Added", false);

    let mods = read_server_ini(&path).expect("parse server ini after disable");
    assert_eq!(mods.mods, ["BridgeMod", "ZombieBuddy", "LeafBridge"]);
    assert_eq!(mods.workshop_items, ["12345", "67890"]);
}

#[test]
fn toggle_should_append_missing_server_keys_in_canonical_form() {
    let (_temp, path) = list_file("Bare.ini", include_str!("fixtures/cache/Server/Bare.ini"));

    toggle(&path, "Solo", true);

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
fn cli_toggle_should_enable_a_mod_and_print_the_backup() {
    let (_temp, path) = list_file("mods.txt", include_str!("fixtures/lists/example.txt"));
    let path_text = path.to_string_lossy().into_owned();

    let output = run_cli(&["toggle", &path_text, "Injected", "on", "--force"]);

    assert!(output.status.success(), "cli failed: {}", String::from_utf8_lossy(&output.stderr));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains(&path_text));
    assert!(stdout.contains(".knox-launcher-backups"));
    let list = activefile::parse(&fs::read_to_string(&path).expect("read list")).expect("parse");
    assert_eq!(list.mods, ["ZombieBuddy", "CVI", "Injected"]);
}
