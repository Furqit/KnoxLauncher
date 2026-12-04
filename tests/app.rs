use std::fs;
use std::path::{Path, PathBuf};

use knox_launcher::activefile::ActiveList;
use knox_launcher::app::{AppError, Session};
use knox_launcher::install::DetectEnv;
use knox_launcher::launch::LaunchError;
use knox_launcher::model::{LoaderKind, Platform, Target, TargetKind};
use knox_launcher::validate::Severity;
use tempfile::TempDir;

const GAME_CONFIG: &str = include_str!("fixtures/launch/ProjectZomboid64.json");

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

fn write_list(cache: &Path, relative: &str, text: &str) -> PathBuf {
    let path = cache.join(relative);
    fs::create_dir_all(path.parent().expect("list parent")).expect("create list directory");
    fs::write(&path, text).expect("write list");
    path
}

fn write_mod(cache: &Path, id: &str, jar: bool) {
    let root = cache.join("mods").join(id);
    fs::create_dir_all(root.join("media/java")).expect("create mod directories");
    fs::write(root.join("mod.info"), format!("id={id}\nname={id} mod\n")).expect("write mod.info");
    if jar {
        fs::write(root.join("media/java").join(format!("{id}.jar")), b"jar bytes")
            .expect("write jar");
    }
}

fn count_files(dir: &Path) -> usize {
    let mut count = 0;
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            if entry.path().is_dir() {
                count += count_files(&entry.path());
            } else {
                count += 1;
            }
        }
    }
    count
}

#[test]
fn discover_should_select_the_first_install_and_target() {
    let temp = TempDir::new().expect("tempdir");
    let cache = temp.path().join("Zomboid");
    write_list(&cache, "mods/default.txt", include_str!("fixtures/lists/example.txt"));

    let session = Session::with_env(env(temp.path()));

    assert_eq!(session.installs.len(), 1);
    assert_eq!(session.install.as_ref().map(|install| &install.cache_dir), Some(&cache));
    assert_eq!(
        session.targets,
        vec![Target {
            path: cache.join("mods/default.txt"),
            kind: TargetKind::NewGame,
            inherits_default: false,
        }]
    );
    assert_eq!(
        session.list.as_ref().map(|list| list.mods.clone()),
        Some(vec!["ZombieBuddy".to_owned(), "CVI".to_owned()])
    );
}

#[test]
fn select_target_should_use_an_empty_list_for_a_save_without_mods_txt() {
    let temp = TempDir::new().expect("tempdir");
    let cache = temp.path().join("Zomboid");
    fs::create_dir_all(cache.join("Saves/Survival/Basecamp")).expect("create save");

    let mut session = Session::with_env(env(temp.path()));
    session.select_target(0).expect("select save");

    assert!(session.target.as_ref().is_some_and(|target| target.inherits_default));
    assert_eq!(session.list, Some(ActiveList { version: 1, mods: Vec::new(), maps: Vec::new() }));
}

#[test]
fn toggle_should_enable_then_disable_a_save_mod_without_a_backup() {
    let temp = TempDir::new().expect("tempdir");
    let cache = temp.path().join("Zomboid");
    let path =
        write_list(&cache, "mods/default.txt", "VERSION = 1,\n\nmods\n{\n    mod = Existing,\n}\n");
    let mut session = Session::with_env(env(temp.path()));

    session.toggle("Injected", true).expect("enable mod");
    session.toggle("Injected", true).expect("enable mod twice");
    assert_eq!(
        session.list.as_ref().map(|list| list.mods.clone()),
        Some(vec!["Existing".to_owned(), "Injected".to_owned()])
    );
    assert_eq!(fs::read_to_string(&path).expect("read list").matches("mod = Injected,").count(), 1);
    assert_eq!(count_files(&cache.join("knox-launcher/backups")), 0);

    session.toggle("Injected", false).expect("disable mod");
    session.toggle("Injected", false).expect("disable mod twice");
    assert_eq!(
        session.list.as_ref().map(|list| list.mods.clone()),
        Some(vec!["Existing".to_owned()])
    );
}

#[test]
fn toggle_should_enable_then_disable_a_server_mod_without_a_backup() {
    let temp = TempDir::new().expect("tempdir");
    let cache = temp.path().join("Zomboid");
    let path =
        write_list(&cache, "Server/Local.ini", "ServerName=Local\nMods=One\nWorkshopItems=42\n");
    let mut session = Session::with_env(env(temp.path()));

    session.toggle("Two", true).expect("enable server mod");
    session.toggle("Two", true).expect("enable server mod twice");
    let text = fs::read_to_string(&path).expect("read server ini");
    assert!(text.contains("Mods=One;Two"));
    assert!(text.contains("WorkshopItems=42"));
    assert_eq!(
        session.list.as_ref().map(|list| list.mods.clone()),
        Some(vec!["One".to_owned(), "Two".to_owned()])
    );
    assert_eq!(count_files(&cache.join("knox-launcher/backups")), 0);

    session.toggle("Two", false).expect("disable server mod");
    session.toggle("Two", false).expect("disable server mod twice");
    assert_eq!(session.list.as_ref().map(|list| list.mods.clone()), Some(vec!["One".to_owned()]));
}

#[test]
fn export_profile_should_hash_only_enabled_mod_jars() {
    let temp = TempDir::new().expect("tempdir");
    let cache = temp.path().join("Zomboid");
    write_list(&cache, "mods/default.txt", "VERSION = 1,\n\nmods\n{\n    mod = Alpha,\n}\n");
    write_mod(&cache, "Alpha", true);
    write_mod(&cache, "Beta", true);
    let session = Session::with_env(env(temp.path()));

    let profile = session.export_profile().expect("export profile");
    let again = session.export_profile().expect("export again");

    assert_eq!(profile.schema, knox_launcher::profile::SCHEMA);
    assert_eq!(profile.id, again.id);
    assert_eq!(profile.name, "New game");
    assert_eq!(profile.target, cache.join("mods/default.txt"));
    assert_eq!(profile.loader, LoaderKind::Vanilla);
    assert_eq!(profile.loader_version, None);
    assert_eq!(profile.jars.len(), 1);
    assert_eq!(profile.jars[0].path, cache.join("mods/Alpha/media/java/Alpha.jar"));
    assert_eq!(profile.jars[0].sha256.len(), 64);
    assert!(profile.jars[0].sha256.bytes().all(|byte| byte.is_ascii_hexdigit()));
}

#[test]
fn select_target_should_report_a_missing_required_mod_as_a_block() {
    let temp = TempDir::new().expect("tempdir");
    let cache = temp.path().join("Zomboid");
    write_list(&cache, "mods/default.txt", "VERSION = 1,\n\nmods\n{\n    mod = Needy,\n}\n");
    write_mod(&cache, "Needy", false);
    fs::write(cache.join("mods/Needy/mod.info"), "id=Needy\nname=Needy\nrequire=Ghost\n")
        .expect("write mod.info");

    let session = Session::with_env(env(temp.path()));

    assert!(!session.report.can_launch());
    assert!(session.report.issues.iter().any(|issue| {
        issue.severity == Severity::Block
            && issue.message.contains("Ghost")
            && issue.fixes.iter().any(|fix| fix.contains("Ghost"))
    }));
}

#[test]
fn launch_should_fail_when_the_loader_files_are_missing() {
    let temp = TempDir::new().expect("tempdir");
    let env = env(temp.path());
    fs::write(env.manual[0].join("ProjectZomboid64.json"), GAME_CONFIG).expect("write game config");
    let mut session = Session::with_env(env);
    session.loader = LoaderKind::ZombieBuddy;

    let error =
        session.launch(&temp.path().join("store")).expect_err("launch needs the ZombieBuddy jar");

    assert!(matches!(
        error,
        AppError::Launch(LaunchError::MissingLoader { kind: LoaderKind::ZombieBuddy })
    ));
    assert!(error.to_string().contains("ZombieBuddy"));
}

#[test]
fn selection_should_fail_when_indices_are_out_of_range() {
    let temp = TempDir::new().expect("tempdir");
    let mut session = Session::with_env(env(temp.path()));

    assert!(matches!(session.select_install(9), Err(AppError::NoInstall)));
    session.select_install(0).expect("select the only install");
    assert!(matches!(session.select_target(9), Err(AppError::NoTarget)));
    assert!(matches!(session.reload(), Err(AppError::NoTarget)));
}

#[cfg(feature = "dev-cli")]
#[test]
fn cli_export_should_write_a_profile_for_the_selected_target() {
    let temp = TempDir::new().expect("tempdir");
    let detect = env(temp.path());
    fs::write(detect.manual[0].join("ProjectZomboid64.json"), GAME_CONFIG)
        .expect("write game config");
    let cache = temp.path().join("Zomboid");
    let target = write_list(&cache, "mods/default.txt", "VERSION = 1,\n\nmods\n{\n}\n");
    let out = temp.path().join("profile.json");

    let output = std::process::Command::new(env!("CARGO_BIN_EXE_knox-dev"))
        .env("HOME", temp.path())
        .env("USERPROFILE", temp.path())
        .args(["export"])
        .arg(&detect.manual[0])
        .arg(&target)
        .args(["--loader", "VANILLA", "--out"])
        .arg(&out)
        .output()
        .expect("run knox-dev export");

    assert!(output.status.success(), "cli failed: {}", String::from_utf8_lossy(&output.stderr));
    let profile = knox_launcher::profile::load(&out).expect("load exported profile");
    assert_eq!(profile.target, target);
    assert_eq!(profile.loader, LoaderKind::Vanilla);
}
