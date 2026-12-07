use std::fs;
use std::path::{Path, PathBuf};

use knox_launcher::app::{AppError, Session};
use knox_launcher::install::DetectEnv;
use knox_launcher::launch::LaunchError;
use knox_launcher::model::{LoaderKind, Platform, Target};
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

#[test]
fn discover_should_select_the_first_install_and_target() {
    let temp = TempDir::new().expect("tempdir");
    let cache = temp.path().join("Zomboid");
    write_list(&cache, "mods/default.txt", include_str!("fixtures/lists/example.txt"));

    let session = Session::with_env(env(temp.path()));

    assert_eq!(session.detection.installs.len(), 1);
    assert_eq!(session.detection.install.as_ref().map(|install| &install.cache_dir), Some(&cache));
    assert_eq!(session.targets, vec![Target { path: cache.join("mods/default.txt") }]);
    assert_eq!(
        session.list.as_ref().map(|list| list.mods.clone()),
        Some(vec!["ZombieBuddy".to_owned(), "CVI".to_owned()])
    );
}

#[test]
fn toggle_should_enable_then_disable_a_default_mod() {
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

    session.toggle("Injected", false).expect("disable mod");
    session.toggle("Injected", false).expect("disable mod twice");
    assert_eq!(
        session.list.as_ref().map(|list| list.mods.clone()),
        Some(vec!["Existing".to_owned()])
    );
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

#[test]
fn toggle_should_refuse_when_the_cached_game_state_is_running() {
    let temp = TempDir::new().expect("tempdir");
    let cache = temp.path().join("Zomboid");
    write_list(&cache, "mods/default.txt", "VERSION = 1,\n\nmods\n{\n}\n");
    let mut session = Session::with_env(env(temp.path()));
    session.game_running = true;

    let error = session.toggle("Injected", true).expect_err("refuse the write");

    assert!(matches!(error, AppError::Write(knox_launcher::store::WriteError::GameRunning)));
}

#[test]
fn enable_requirements_should_follow_transitive_requirements() {
    let temp = TempDir::new().expect("tempdir");
    let cache = temp.path().join("Zomboid");
    write_list(&cache, "mods/default.txt", "VERSION = 1,\n\nmods\n{\n    mod = Z,\n}\n");
    write_mod(&cache, "Z", false);
    write_mod(&cache, "M", false);
    write_mod(&cache, "A", false);
    fs::write(cache.join("mods/Z/mod.info"), "id=Z\nname=Z\nrequire=M\n").expect("write Z");
    fs::write(cache.join("mods/M/mod.info"), "id=M\nname=M\nrequire=A\n").expect("write M");
    let mut session = Session::with_env(env(temp.path()));

    let added = session.enable_requirements().expect("enable requirements");

    assert_eq!(added, 2);
    assert_eq!(
        session.list.as_ref().map(|list| list.mods.clone()),
        Some(vec!["A".to_owned(), "M".to_owned(), "Z".to_owned()])
    );
}

#[test]
fn saving_an_empty_profile_should_not_activate_it() {
    let temp = TempDir::new().expect("tempdir");
    let cache = temp.path().join("Zomboid");
    write_list(&cache, "mods/default.txt", "VERSION = 1,\n\nmods\n{\n    mod = Keep,\n}\n");
    let mut session = Session::with_env(env(temp.path()));

    session.save_current_profile("Empty", false).expect("save empty profile");

    assert!(session.profile.active_profile.is_none());
    assert_eq!(session.list.as_ref().map(|list| list.mods.clone()), Some(vec!["Keep".to_owned()]));
    assert_eq!(session.profile.profiles.len(), 1);
    assert!(session.profile.profiles[0].mods.is_empty());
}
