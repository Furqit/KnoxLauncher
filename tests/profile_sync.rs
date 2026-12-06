use std::fs;
use std::path::{Path, PathBuf};

use tempfile::TempDir;

use knox_launcher::app::{AppError, Session};
use knox_launcher::install::DetectEnv;
use knox_launcher::model::{LoaderKind, Platform};
use knox_launcher::profiles::{self, ModProfile, ProfileStore};
use knox_launcher::settings::Settings;

fn env(root: &Path) -> DetectEnv {
    let game_dir = root.join("game");
    fs::create_dir_all(&game_dir).expect("create game directory");
    fs::write(game_dir.join("projectzomboid.jar"), b"jar").expect("write game jar");
    DetectEnv {
        home: root.to_path_buf(),
        platform: Platform::Linux,
        steam_roots: Vec::new(),
        manual: vec![game_dir],
        cache_dir: None,
    }
}

#[test]
fn active_profile_follows_enabled_and_forgotten_mods() {
    if std::env::var_os("KNOX_PROFILE_SYNC_CHILD").is_none() {
        let temp = TempDir::new().expect("tempdir");
        let status = std::process::Command::new(std::env::current_exe().expect("test binary"))
            .args(["--exact", "active_profile_follows_enabled_and_forgotten_mods", "--nocapture"])
            .env("XDG_CONFIG_HOME", temp.path().join("config"))
            .env("KNOX_PROFILE_SYNC_CHILD", "1")
            .status()
            .expect("run child test");
        assert!(status.success());
        return;
    }

    let temp = TempDir::new().expect("tempdir");
    let cache = temp.path().join("Zomboid");
    let mods = cache.join("mods");
    fs::create_dir_all(&mods).expect("create mods dir");
    fs::write(mods.join("default.txt"), "VERSION = 1,\n\nmods\n{\n    mod = Existing,\n}\n")
        .expect("write active list");

    let mut session = Session::with_env(env(temp.path()));
    session.profiles = vec![ModProfile {
        id: "active".to_owned(),
        name: "Active".to_owned(),
        loader: LoaderKind::Vanilla,
        mods: vec!["Existing".to_owned()],
        workshop_ids: Vec::new(),
        last_used: None,
        description: None,
    }];
    session.active_profile = Some("active".to_owned());

    session.toggle("Injected", true).expect("enable mod");
    assert_eq!(
        session.active_profile().map(|profile| profile.mods.clone()),
        Some(vec!["Existing".to_owned(), "Injected".to_owned()])
    );
    let stored = knox_launcher::profiles::load()
        .0
        .profiles
        .into_iter()
        .find(|profile| profile.id == "active")
        .map(|profile| profile.mods);
    assert_eq!(stored, Some(vec!["Existing".to_owned(), "Injected".to_owned()]));

    session.forget_mod("Injected").expect("forget mod");
    assert_eq!(
        session.list.as_ref().map(|list| list.mods.clone()),
        Some(vec!["Existing".to_owned()])
    );
    assert_eq!(
        session.active_profile().map(|profile| profile.mods.clone()),
        Some(vec!["Existing".to_owned()])
    );

    session.profiles.push(ModProfile {
        id: "other".to_owned(),
        name: "Other".to_owned(),
        loader: LoaderKind::Vanilla,
        mods: vec!["Injected".to_owned()],
        workshop_ids: Vec::new(),
        last_used: None,
        description: None,
    });
    session.activate_profile("other").expect("activate profile");
    let previous = session
        .profiles
        .iter()
        .find(|profile| profile.id == "active")
        .map(|profile| profile.mods.clone());
    assert_eq!(previous, Some(vec!["Existing".to_owned()]));
    assert_eq!(
        session.active_profile().map(|profile| profile.mods.clone()),
        Some(vec!["Injected".to_owned()])
    );
}

fn child_process(test: &str) -> bool {
    if std::env::var_os("KNOX_CORE_CHILD").is_some() {
        return true;
    }
    let temp = TempDir::new().expect("tempdir");
    let status = std::process::Command::new(std::env::current_exe().expect("test binary"))
        .args(["--exact", test, "--nocapture"])
        .env("XDG_CONFIG_HOME", temp.path().join("config"))
        .env("HOME", temp.path())
        .env("KNOX_CORE_CHILD", "1")
        .env("KNOX_CORE_ROOT", temp.path())
        .status()
        .expect("run child test");
    assert!(status.success(), "child case {test} failed");
    false
}

fn child_root() -> PathBuf {
    PathBuf::from(std::env::var_os("KNOX_CORE_ROOT").expect("child root"))
}

fn write_list(cache: &Path, mods: &[&str]) -> PathBuf {
    let path = cache.join("mods/default.txt");
    fs::create_dir_all(path.parent().expect("list parent")).expect("create mods directory");
    let mut text = String::from("VERSION = 1,\n\nmods\n{\n");
    for id in mods {
        text.push_str(&format!("    mod = {id},\n"));
    }
    text.push_str("}\n");
    fs::write(&path, text).expect("write default list");
    path
}

fn write_mod(cache: &Path, id: &str) {
    let root = cache.join("mods").join(id);
    fs::create_dir_all(&root).expect("create mod directory");
    fs::write(root.join("mod.info"), format!("id={id}\nname={id}\n")).expect("write mod.info");
}

fn profile(id: &str, name: &str, loader: LoaderKind, mods: &[&str]) -> ModProfile {
    ModProfile {
        id: id.to_owned(),
        name: name.to_owned(),
        loader,
        mods: mods.iter().map(|entry| (*entry).to_owned()).collect(),
        workshop_ids: Vec::new(),
        last_used: None,
        description: None,
    }
}

fn save_store(active: Option<&str>, profiles: Vec<ModProfile>) {
    profiles::save(&ProfileStore {
        schema: profiles::SCHEMA,
        active: active.map(str::to_owned),
        profiles,
    })
    .expect("save profile store");
}

#[test]
fn startup_should_apply_the_active_profile_to_default_txt() {
    if !child_process("startup_should_apply_the_active_profile_to_default_txt") {
        return;
    }
    let root = child_root();
    let cache = root.join("Zomboid");
    let path = write_list(&cache, &["Disk"]);
    write_mod(&cache, "Profile");
    save_store(
        Some("profile"),
        vec![profile("profile", "Profile", LoaderKind::Vanilla, &["Profile"])],
    );

    let session = Session::with_env_and_settings(env(&root), Settings::default());

    assert_eq!(
        session.list.as_ref().map(|list| list.mods.clone()),
        Some(vec!["Profile".to_owned()])
    );
    let text = fs::read_to_string(&path).expect("read default list");
    assert!(text.contains("mod = Profile,"));
    assert!(!text.contains("mod = Disk,"));
    let recovery =
        fs::read_to_string(knox_launcher::store::recovery_path(&path)).expect("read recovery copy");
    assert!(recovery.contains("mod = Disk,"));
}

#[test]
fn profile_switch_should_rewrite_default_txt_and_the_session() {
    if !child_process("profile_switch_should_rewrite_default_txt_and_the_session") {
        return;
    }
    let root = child_root();
    let cache = root.join("Zomboid");
    let path = write_list(&cache, &["Disk"]);
    write_mod(&cache, "A");
    write_mod(&cache, "B");
    save_store(
        None,
        vec![
            profile("one", "One", LoaderKind::Vanilla, &["A"]),
            profile("two", "Two", LoaderKind::Vanilla, &["B"]),
        ],
    );

    let mut session = Session::with_env_and_settings(env(&root), Settings::default());
    session.activate_profile("one").expect("activate first profile");
    assert_eq!(session.list.as_ref().map(|list| list.mods.clone()), Some(vec!["A".to_owned()]));
    assert!(fs::read_to_string(&path).expect("read list").contains("mod = A,"));

    session.activate_profile("two").expect("activate second profile");
    assert_eq!(session.list.as_ref().map(|list| list.mods.clone()), Some(vec!["B".to_owned()]));
    let text = fs::read_to_string(&path).expect("read list");
    assert!(text.contains("mod = B,"));
    assert!(!text.contains("mod = A,"));
}

#[test]
fn activating_a_profile_should_validate_with_the_profile_loader() {
    if !child_process("activating_a_profile_should_validate_with_the_profile_loader") {
        return;
    }
    let root = child_root();
    let cache = root.join("Zomboid");
    write_list(&cache, &["LoaderMod"]);
    write_mod(&cache, "LoaderMod");
    fs::create_dir_all(root.join("game")).expect("create game directory");
    fs::write(root.join("game/ZombieBuddy.jar"), b"jar").expect("write loader jar");
    let mut session = Session::with_env_and_settings(env(&root), Settings::default());
    session.mods[0].loader = LoaderKind::ZombieBuddy;
    session.profiles = vec![profile("loader", "Loader", LoaderKind::ZombieBuddy, &["LoaderMod"])];
    session.active_profile = None;
    session.loader = LoaderKind::Vanilla;

    session.activate_profile("loader").expect("activate profile");

    assert_eq!(session.loader, LoaderKind::ZombieBuddy);
    assert!(session.report.can_launch());
}

#[test]
fn external_edits_should_be_overwritten_and_recoverable() {
    if !child_process("external_edits_should_be_overwritten_and_recoverable") {
        return;
    }
    let root = child_root();
    let cache = root.join("Zomboid");
    let path = write_list(&cache, &["Profile"]);
    write_mod(&cache, "Profile");
    save_store(
        Some("profile"),
        vec![profile("profile", "Profile", LoaderKind::Vanilla, &["Profile"])],
    );

    let mut session = Session::with_env_and_settings(env(&root), Settings::default());
    fs::write(&path, "VERSION = 1,\n\nmods\n{\n    mod = External,\n}\n")
        .expect("write external edit");
    session.select_target(0).expect("reload the default target");

    assert_eq!(
        session.list.as_ref().map(|list| list.mods.clone()),
        Some(vec!["Profile".to_owned()])
    );
    let text = fs::read_to_string(&path).expect("read list");
    assert!(text.contains("mod = Profile,"));
    assert!(!text.contains("mod = External,"));
    let recovery =
        fs::read_to_string(knox_launcher::store::recovery_path(&path)).expect("read recovery copy");
    assert!(recovery.contains("mod = External,"));
}

#[test]
fn deleting_mod_files_should_keep_the_workshop_id_for_reinstall() {
    if !child_process("deleting_mod_files_should_keep_the_workshop_id_for_reinstall") {
        return;
    }
    let root = child_root();
    let game_dir = root.join("steamapps/common/ProjectZomboid");
    fs::create_dir_all(&game_dir).expect("create game directory");
    fs::write(game_dir.join("projectzomboid.jar"), b"jar").expect("write game jar");
    let workshop_mod = root.join("steamapps/workshop/content/108600/42/mods/Gone");
    fs::create_dir_all(&workshop_mod).expect("create workshop mod");
    fs::write(workshop_mod.join("mod.info"), "id=Gone\nname=Gone\n").expect("write mod.info");
    let cache = root.join("Zomboid");
    let path = write_list(&cache, &["Gone", "Keep"]);
    write_mod(&cache, "Keep");
    let detect = DetectEnv {
        home: root.clone(),
        platform: Platform::Linux,
        steam_roots: Vec::new(),
        manual: vec![game_dir],
        cache_dir: None,
    };
    let mut session = Session::with_env(detect);
    let mut active = profile("active", "Active", LoaderKind::Vanilla, &["Gone", "Keep"]);
    active.workshop_ids = vec!["42".to_owned()];
    let mut other = profile("other", "Other", LoaderKind::Vanilla, &["Gone"]);
    other.workshop_ids = vec!["42".to_owned()];
    session.profiles = vec![active, other];
    session.active_profile = Some("active".to_owned());

    session.forget_mod_everywhere("Gone").expect("forget the deleted mod");

    assert!(session.profiles.iter().all(|entry| !entry.mods.iter().any(|id| id == "Gone")));
    assert!(session.profiles.iter().all(|entry| entry.workshop_ids.iter().any(|id| id == "42")));
    let text = fs::read_to_string(&path).expect("read list");
    assert!(!text.contains("mod = Gone,"));
    assert!(text.contains("mod = Keep,"));
}

#[test]
fn activating_a_profile_without_default_txt_should_fail_and_keep_the_previous_one() {
    if !child_process(
        "activating_a_profile_without_default_txt_should_fail_and_keep_the_previous_one",
    ) {
        return;
    }
    let root = child_root();
    let cache = root.join("Zomboid");
    fs::create_dir_all(cache.join("mods")).expect("create mods directory");
    save_store(
        Some("one"),
        vec![
            profile("one", "One", LoaderKind::Vanilla, &["A"]),
            profile("two", "Two", LoaderKind::Vanilla, &["B"]),
        ],
    );

    let mut session = Session::with_env_and_settings(env(&root), Settings::default());

    assert!(session.target.is_none());
    assert!(!cache.join("mods/default.txt").exists());
    let error = session.activate_profile("two").expect_err("activation needs a target");
    assert!(matches!(error, AppError::NoTarget));
    assert_eq!(session.active_profile.as_deref(), Some("one"));
}

#[test]
fn sync_should_keep_imported_workshop_ids_for_missing_mods() {
    if !child_process("sync_should_keep_imported_workshop_ids_for_missing_mods") {
        return;
    }
    let root = child_root();
    let cache = root.join("Zomboid");
    write_list(&cache, &["A"]);
    write_mod(&cache, "A");
    write_mod(&cache, "B");
    let mut session = Session::with_env(env(&root));
    let mut active = profile("active", "Active", LoaderKind::Vanilla, &["A"]);
    active.workshop_ids = vec!["999".to_owned()];
    session.profiles = vec![active];
    session.active_profile = Some("active".to_owned());

    session.toggle("B", true).expect("enable a mod");

    let stored = session.active_profile().expect("active profile");
    assert!(stored.workshop_ids.iter().any(|id| id == "999"));
}

#[test]
fn share_import_should_require_numeric_workshop_ids_and_dedupe_mods() {
    let text =
        r#"{"id":"","name":"P","loader":"Vanilla","mods":["A","A"],"workshop_ids":["42","42"]}"#;
    let profile = profiles::decode_share(text).expect("decode profile");
    assert_eq!(profile.mods, ["A"]);
    assert_eq!(profile.workshop_ids, ["42"]);

    let bad = r#"{"id":"","name":"P","loader":"Vanilla","mods":["A"],"workshop_ids":["abc"]}"#;
    assert!(profiles::decode_share(bad).is_err());
}
