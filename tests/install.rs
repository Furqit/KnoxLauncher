use std::fs;
use std::path::{Path, PathBuf};

use knox_launcher::install::{DetectEnv, detect_all};
use knox_launcher::model::{InstallSource, Platform};
use tempfile::TempDir;

fn env(home: &Path, roots: &[PathBuf], manual: &[PathBuf]) -> DetectEnv {
    DetectEnv {
        home: home.to_path_buf(),
        platform: Platform::Linux,
        steam_roots: roots.to_vec(),
        manual: manual.to_vec(),
        cache_dir: None,
    }
}

fn write_jar(dir: &Path) {
    fs::create_dir_all(dir).expect("create game directory");
    fs::write(dir.join("projectzomboid.jar"), b"jar").expect("write game jar");
}

fn steam_install(library: &Path, nested: bool) -> PathBuf {
    let common = library.join("steamapps/common/ProjectZomboid");
    let game_dir = if nested { common.join("projectzomboid") } else { common };
    write_jar(&game_dir);
    game_dir
}

fn vdf_path(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "\\\\")
}

fn write_vdf(root: &Path, text: &str) {
    let steamapps = root.join("steamapps");
    fs::create_dir_all(&steamapps).expect("create steamapps directory");
    fs::write(steamapps.join("libraryfolders.vdf"), text).expect("write libraryfolders.vdf");
}

#[test]
fn detect_should_find_root_and_vdf_libraries() {
    let temp = TempDir::new().expect("create temp home");
    let home = temp.path();
    let root = home.join("steam");
    let other = home.join("other-library");
    let root_game = steam_install(&root, false);
    let other_game = steam_install(&other, true);
    let vdf = include_str!("fixtures/steam/libraryfolders.vdf")
        .replace("@ROOT@", &vdf_path(&root))
        .replace("@LIB@", &vdf_path(&other));
    write_vdf(&root, &vdf);

    let installs = detect_all(&env(home, std::slice::from_ref(&root), &[]));

    assert_eq!(installs.len(), 2);
    assert!(installs.iter().any(|install| {
        install.game_dir == root_game
            && install.source == InstallSource::Steam { library: root.clone() }
    }));
    assert!(installs.iter().any(|install| {
        install.game_dir == other_game
            && install.source == InstallSource::Steam { library: other.clone() }
    }));
    assert!(installs.iter().all(|install| install.cache_dir == home.join("Zomboid")));
    assert!(installs.iter().all(|install| install.platform == Platform::Linux));
}

#[test]
fn detect_should_parse_escaped_paths_and_nested_vdf_objects() {
    let temp = TempDir::new().expect("create temp home");
    let home = temp.path();
    let root = home.join("steam");
    let odd = home.join("odd\\library");
    let game_dir = steam_install(&odd, false);
    let vdf =
        include_str!("fixtures/steam/libraryfolders-escaped.vdf").replace("@LIB@", &vdf_path(&odd));
    write_vdf(&root, &vdf);

    let installs = detect_all(&env(home, &[root], &[]));

    assert_eq!(installs.len(), 1);
    assert_eq!(installs[0].game_dir, game_dir);
    assert_eq!(installs[0].source, InstallSource::Steam { library: odd });
}

#[test]
fn detect_should_deduplicate_root_and_vdf_library() {
    let temp = TempDir::new().expect("create temp home");
    let home = temp.path();
    let root = home.join("steam");
    let game_dir = steam_install(&root, true);
    write_vdf(
        &root,
        &format!(
            "\"libraryfolders\"\n{{\n\t\"0\"\n\t{{\n\t\t\"path\"\t\t\"{}\"\n\t}}\n}}\n",
            vdf_path(&root)
        ),
    );

    let installs = detect_all(&env(home, std::slice::from_ref(&root), &[]));

    assert_eq!(installs.len(), 1);
    assert_eq!(installs[0].game_dir, game_dir);
    assert_eq!(installs[0].source, InstallSource::Steam { library: root });
}

#[test]
fn detect_should_find_gog_game() {
    let temp = TempDir::new().expect("create temp home");
    let home = temp.path();
    let game_dir = home.join("GOG Games/Project Zomboid");
    write_jar(&game_dir);

    let installs = detect_all(&env(home, &[], &[]));

    assert_eq!(installs.len(), 1);
    assert_eq!(installs[0].game_dir, game_dir);
    assert_eq!(installs[0].source, InstallSource::Gog);
}

#[test]
fn detect_should_find_manual_path() {
    let temp = TempDir::new().expect("create temp home");
    let home = temp.path();
    let manual = home.join("manual/PZ");
    write_jar(&manual);
    let game_dir = manual.clone();

    let installs = detect_all(&env(home, &[], &[manual]));

    assert_eq!(installs.len(), 1);
    assert_eq!(installs[0].game_dir, game_dir);
    assert_eq!(installs[0].source, InstallSource::Manual);
}

#[test]
fn detect_should_keep_first_source_when_paths_overlap() {
    let temp = TempDir::new().expect("create temp home");
    let home = temp.path();
    let root = home.join("steam");
    let game_dir = steam_install(&root, false);

    let installs = detect_all(&env(home, std::slice::from_ref(&root), &[game_dir]));

    assert_eq!(installs.len(), 1);
    assert_eq!(installs[0].source, InstallSource::Steam { library: root });
}

#[test]
fn detect_should_return_empty_when_no_install_exists() {
    let temp = TempDir::new().expect("create temp home");
    let home = temp.path();
    let root = home.join("steam");
    fs::create_dir_all(root.join("steamapps")).expect("create steamapps directory");

    assert!(detect_all(&env(home, &[root], &[])).is_empty());
}

#[test]
fn detect_should_survive_malformed_vdf() {
    let temp = TempDir::new().expect("create temp home");
    let home = temp.path();
    let root = home.join("steam");
    let game_dir = steam_install(&root, false);
    let vdf = include_str!("fixtures/steam/libraryfolders-malformed.vdf")
        .replace("@ROOT@", &vdf_path(&root));
    write_vdf(&root, &vdf);

    let installs = detect_all(&env(home, &[root], &[]));

    assert_eq!(installs.len(), 1);
    assert_eq!(installs[0].game_dir, game_dir);
}
