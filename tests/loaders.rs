use std::fs;
use std::io::{Cursor, Write as _};
use std::path::Path;

use tempfile::TempDir;

use knox_launcher::loaders::{self, DetectSource};
use knox_launcher::model::{Install, InstallSource, LoaderKind, Platform};

struct Game {
    temp: TempDir,
    install: Install,
}

impl Game {
    fn new() -> Self {
        let temp = TempDir::new().expect("create tempdir");
        let library = temp.path().join("steamapps");
        let game_dir = library.join("common/ProjectZomboid");
        fs::create_dir_all(&game_dir).expect("create game dir");
        let install = Install {
            game_dir,
            cache_dir: temp.path().join("cache"),
            platform: Platform::Linux,
            source: InstallSource::Steam { library },
        };
        Self { temp, install }
    }

    fn workshop_item(&self, name: &str) -> std::path::PathBuf {
        let item = self.temp.path().join("steamapps/workshop/content/108600").join(name);
        fs::create_dir_all(&item).expect("create workshop item");
        item
    }
}

fn jar_bytes(version: &str) -> Vec<u8> {
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    writer.start_file("META-INF/MANIFEST.MF", options).expect("start jar manifest");
    writer
        .write_all(
            format!("Manifest-Version: 1.0\r\nImplementation-Version: {version}\r\n\r\n")
                .as_bytes(),
        )
        .expect("write jar manifest");
    writer.finish().expect("finish jar").into_inner()
}

fn write_jar(path: &Path, version: &str) {
    let bytes = jar_bytes(version);
    fs::create_dir_all(path.parent().expect("jar has a parent")).expect("create jar directory");
    fs::write(path, bytes).expect("write jar");
}

#[test]
fn detect_should_find_workshop_loaders_in_stable_order() {
    let game = Game::new();
    let buddy_item = game.workshop_item("buddy");
    let avrix_item = game.workshop_item("avrix");
    let buddy_jar = buddy_item.join("mods/ZombieBuddy/libs/ZombieBuddy.jar");
    let avrix_jar = avrix_item.join("Contents/mods/Avrix/libs/Avrix-Loader.jar");
    write_jar(&buddy_jar, "1.2.3");
    write_jar(&avrix_jar, "4.5.6");

    let detected = loaders::detect(&game.install);

    assert_eq!(detected.len(), 2);
    assert_eq!(detected[0].kind, LoaderKind::ZombieBuddy);
    assert_eq!(detected[0].version, "1.2.3");
    assert_eq!(detected[0].path, buddy_jar);
    assert_eq!(detected[0].source, DetectSource::Workshop);
    assert_eq!(detected[1].kind, LoaderKind::Avrix);
    assert_eq!(detected[1].version, "4.5.6");
    assert_eq!(detected[1].path, avrix_jar);
    assert_eq!(detected[1].source, DetectSource::Workshop);
}

#[test]
fn detect_should_find_a_versioned_manual_avrix_jar() {
    let game = Game::new();
    let jar = game.install.game_dir.join("Avrix-Loader-2.6.1.jar");
    write_jar(&jar, "2.6.1");

    let detected = loaders::detect(&game.install);

    assert_eq!(detected.len(), 1);
    assert_eq!(detected[0].kind, LoaderKind::Avrix);
    assert_eq!(detected[0].version, "2.6.1");
    assert_eq!(detected[0].path, jar);
    assert_eq!(detected[0].source, DetectSource::Local);
}

#[test]
fn detect_should_report_unknown_version_for_a_jar_without_a_manifest() {
    let game = Game::new();
    let item = game.workshop_item("buddy");
    let jar = item.join("mods/ZombieBuddy/libs/ZombieBuddy.jar");
    fs::create_dir_all(jar.parent().expect("jar parent")).expect("create libs");
    fs::write(&jar, b"not a jar").expect("write jar");

    let detected = loaders::detect(&game.install);

    assert_eq!(detected.len(), 1);
    assert_eq!(detected[0].version, "unknown");
}

#[test]
fn detect_should_find_leaf_in_the_game_directory() {
    let game = Game::new();
    let lib = game.install.game_dir.join(".leaf/lib");
    fs::create_dir_all(&lib).expect("create leaf lib");
    let proxy = lib.join("loader-proxy-3.4.jar");
    write_jar(&proxy, "9.9");

    let detected = loaders::detect(&game.install);

    assert_eq!(detected.len(), 1);
    assert_eq!(detected[0].kind, LoaderKind::Leaf);
    assert_eq!(detected[0].version, "loader-proxy-3.4");
    assert_eq!(detected[0].path, lib);
    assert_eq!(detected[0].source, DetectSource::Local);
}

#[test]
fn detect_should_find_leaf_in_the_parent_directory() {
    let game = Game::new();
    let lib = game.install.game_dir.parent().expect("parent").join(".leaf/lib");
    fs::create_dir_all(&lib).expect("create leaf lib");
    write_jar(&lib.join("loader-proxy.jar"), "1.0");

    let detected = loaders::detect(&game.install);

    assert_eq!(detected.len(), 1);
    assert_eq!(detected[0].kind, LoaderKind::Leaf);
    assert_eq!(detected[0].path, lib);
}
