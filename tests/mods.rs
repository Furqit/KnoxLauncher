use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use knox_launcher::model::{Install, InstallSource, Platform};
use knox_launcher::mods::{InstalledMod, discover};
use tempfile::TempDir;
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

fn install(root: &Path, steamapps: bool) -> Install {
    let game_dir = if steamapps {
        root.join("steamapps/common/ProjectZomboid/projectzomboid")
    } else {
        root.join("game/ProjectZomboid")
    };
    Install {
        game_dir,
        cache_dir: root.join("cache"),
        platform: Platform::Linux,
        source: InstallSource::Manual,
    }
}

fn local_mod(cache: &Path, folder: &str, info: &str) -> PathBuf {
    let dir = cache.join("mods").join(folder);
    fs::create_dir_all(&dir).expect("create mod directory");
    fs::write(dir.join("mod.info"), info).expect("write mod.info");
    dir
}

fn write_file(path: &Path, text: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create parent directory");
    }
    fs::write(path, text).expect("write file");
}

fn write_jar(path: &Path, entries: &[&str]) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create jar directory");
    }
    let file = fs::File::create(path).expect("create jar");
    let mut archive = ZipWriter::new(file);
    for entry in entries {
        archive.start_file(*entry, SimpleFileOptions::default()).expect("start jar entry");
        archive.write_all(b"jar content").expect("write jar entry");
    }
    archive.finish().expect("finish jar");
}

fn find<'a>(mods: &'a [InstalledMod], id: &str) -> &'a InstalledMod {
    mods.iter().find(|installed| installed.id == id).unwrap_or_else(|| panic!("missing mod {id}"))
}

#[test]
fn discover_should_find_local_lua_mod() {
    let temp = TempDir::new().expect("tempdir");
    let install = install(temp.path(), false);
    let dir = local_mod(
        &install.cache_dir,
        "LuaFolder",
        "id = LuaMod\nname =  Lua Things  \nrequire = Base, , More\nversionMin = 42.1\nversionMax = 42.22\n",
    );

    let mods = discover(&install);

    assert_eq!(mods.len(), 1);
    let found = &mods[0];
    assert_eq!(found.id, "LuaMod");
    assert_eq!(found.name, "Lua Things");
    assert_eq!(found.dir, dir);
    assert_eq!(found.workshop_id, None);
    assert_eq!(found.loader, knox_launcher::model::LoaderKind::Vanilla);
    assert!(found.jars.is_empty());
    assert_eq!(found.requires, ["Base", "More"]);
    assert!(found.incompatible.is_empty());
    assert_eq!(found.version_min.as_deref(), Some("42.1"));
    assert_eq!(found.version_max.as_deref(), Some("42.22"));
}

#[test]
fn discover_should_detect_zombiebuddy_from_require() {
    let temp = TempDir::new().expect("tempdir");
    let install = install(temp.path(), false);
    let dir = local_mod(
        &install.cache_dir,
        "ZB",
        "id=MyJavaMod\nrequire=\\ZombieBuddy\njavaJarFile=media/java/zb.jar\njavaPkgName=com.example.zb\n",
    );
    let jar = dir.join("media/java/zb.jar");
    write_jar(&jar, &["com/example/zb/Mod.class"]);

    let mods = discover(&install);

    assert_eq!(mods.len(), 1);
    assert_eq!(mods[0].loader, knox_launcher::model::LoaderKind::ZombieBuddy);
    assert_eq!(mods[0].jars, [jar]);
}

#[test]
fn discover_should_treat_plain_java_jar_as_vanilla() {
    let temp = TempDir::new().expect("tempdir");
    let install = install(temp.path(), false);
    let dir = local_mod(
        &install.cache_dir,
        "Viewpoint",
        "name=Viewpoint\nid=Viewpoint\njavaJarFile=media/java/client/Viewpoint.jar\njavaPkgName=viewpoint\n",
    );

    let mods = discover(&install);

    assert_eq!(mods.len(), 1);
    assert_eq!(mods[0].loader, knox_launcher::model::LoaderKind::Vanilla);
    assert_eq!(mods[0].jars, [dir.join("media/java/client/Viewpoint.jar")]);
}

#[test]
fn discover_should_detect_avrix_from_jar_metadata() {
    let temp = TempDir::new().expect("tempdir");
    let install = install(temp.path(), false);
    let dir = local_mod(&install.cache_dir, "Avrix", "id=AvrixMod\n");
    let jar = dir.join("common/media/java/avrix.jar");
    write_jar(&jar, &["metadata.yml", "com/example/Mod.class"]);

    let mods = discover(&install);

    assert_eq!(mods.len(), 1);
    assert_eq!(mods[0].loader, knox_launcher::model::LoaderKind::Avrix);
    assert_eq!(mods[0].jars, [jar]);
}

#[test]
fn discover_should_detect_avrix_from_jar_plugins() {
    let temp = TempDir::new().expect("tempdir");
    let install = install(temp.path(), false);
    let dir =
        local_mod(&install.cache_dir, "Plugin", "id=PluginMod\njarPlugins=plugins/plugin.jar\n");
    let jar = dir.join("plugins/plugin.jar");
    write_jar(&jar, &["com/example/Plugin.class"]);

    let mods = discover(&install);

    assert_eq!(mods.len(), 1);
    assert_eq!(mods[0].loader, knox_launcher::model::LoaderKind::Avrix);
    assert_eq!(mods[0].jars, [jar]);
}

#[test]
fn discover_should_detect_leaf_from_leaf_mod_json() {
    let temp = TempDir::new().expect("tempdir");
    let install = install(temp.path(), false);
    let dir = local_mod(&install.cache_dir, "Leaf", "id=LeafMod\n");
    write_file(&dir.join("leaf.mod.json"), "{\"id\":\"LeafMod\"}\n");

    let mods = discover(&install);

    assert_eq!(mods.len(), 1);
    assert_eq!(mods[0].loader, knox_launcher::model::LoaderKind::Leaf);
    assert_eq!(mods[0].dir, dir);
}

#[test]
fn discover_should_take_workshop_id_from_folder_or_workshop_txt() {
    let temp = TempDir::new().expect("tempdir");
    let install = install(temp.path(), true);
    let content = temp.path().join("steamapps/workshop/content/108600");

    let numeric = content.join("555/mods/NumericMod");
    write_file(&numeric.join("mod.info"), "id=NumericMod\n");

    let named = content.join("custom-item/Contents/mods/TextMod");
    write_file(&named.join("mod.info"), "id=TextMod\n");
    write_file(&content.join("custom-item/workshop.txt"), "Mod ID: not a number\nid = 12345\n");

    let mods = discover(&install);

    assert_eq!(mods.len(), 2);
    assert_eq!(find(&mods, "NumericMod").workshop_id, Some(555));
    assert_eq!(find(&mods, "TextMod").workshop_id, Some(12345));
    assert_eq!(mods[0].id, "NumericMod");
    assert_eq!(mods[1].id, "TextMod");
}

#[test]
fn discover_should_merge_common_and_version_mod_info() {
    let temp = TempDir::new().expect("tempdir");
    let install = install(temp.path(), false);
    let dir = local_mod(&install.cache_dir, "Versioned", "id=Versioned\nname=Root\n");
    write_file(&dir.join("42/mod.info"), "id=Versioned\nname=FortyTwo\n");
    write_file(&dir.join("common/mod.info"), "id=Versioned\nauthor=CommonAuthor\n");

    let mods = discover(&install);

    assert_eq!(mods.len(), 1);
    assert_eq!(mods[0].name, "FortyTwo");
}

#[test]
fn discover_should_read_version_info_when_common_has_no_info() {
    let temp = TempDir::new().expect("tempdir");
    let install = install(temp.path(), false);
    let dir = local_mod(&install.cache_dir, "Versioned", "id=Versioned\n");
    write_file(&dir.join("common/media/lua/shared/Thing.lua"), "return {}\n");
    write_file(&dir.join("42/mod.info"), "id=Versioned\nname=FromVersion\n");

    let mods = discover(&install);

    assert_eq!(mods.len(), 1);
    assert_eq!(mods[0].name, "FromVersion");
}

#[test]
fn discover_should_use_highest_42_version_dir() {
    let temp = TempDir::new().expect("tempdir");
    let install = install(temp.path(), false);
    let dir = local_mod(&install.cache_dir, "Versioned", "id=Versioned\nname=Root\n");
    write_file(&dir.join("42/mod.info"), "id=Versioned\nname=Old\n");
    write_file(&dir.join("42.22/mod.info"), "id=Versioned\nname=New\n");
    write_file(&dir.join("42.9/mod.info"), "id=Versioned\nname=Nine\n");
    write_file(&dir.join("42.22/leaf.mod.json"), "{}\n");
    write_jar(&dir.join("42.22/media/java/versioned.jar"), &[]);

    let mods = discover(&install);

    assert_eq!(mods.len(), 1);
    assert_eq!(mods[0].name, "New");
    assert_eq!(mods[0].loader, knox_launcher::model::LoaderKind::Leaf);
    assert_eq!(mods[0].jars, [dir.join("42.22/media/java/versioned.jar")]);
}

#[test]
fn discover_should_skip_directories_without_usable_mod_info() {
    let temp = TempDir::new().expect("tempdir");
    let install = install(temp.path(), false);
    fs::create_dir_all(install.cache_dir.join("mods/NoInfo")).expect("create mod without info");
    local_mod(&install.cache_dir, "EmptyId", "id =   \nname=Ignored\n");
    local_mod(&install.cache_dir, "CommentOnly", "# id = Hidden\n// id = Hidden\n");

    assert!(discover(&install).is_empty());
}

#[test]
fn discover_should_parse_comma_lists_with_spaces_and_empty_entries() {
    let temp = TempDir::new().expect("tempdir");
    let install = install(temp.path(), false);
    local_mod(
        &install.cache_dir,
        "Lists",
        "id=Lists\nrequire = First , , Second,\nincompatible = A,, B \nloadModAfter = X, , Y\nloadModBefore = Z,\n# ignored = yes\n// ignored = yes\n",
    );

    let mods = discover(&install);

    assert_eq!(mods.len(), 1);
    assert_eq!(mods[0].requires, ["First", "Second"]);
    assert_eq!(mods[0].incompatible, ["A", "B"]);
    assert_eq!(mods[0].load_after, ["X", "Y"]);
    assert_eq!(mods[0].load_before, ["Z"]);
}

#[test]
fn discover_should_read_author_description_and_version() {
    let temp = TempDir::new().expect("tempdir");
    let install = install(temp.path(), false);
    local_mod(
        &install.cache_dir,
        "Described",
        "id=Described\nname=Described\nauthor=Someone\ndescription=Adds things.\nmodversion=1.2.3\n",
    );

    let mods = discover(&install);

    assert_eq!(mods[0].author.as_deref(), Some("Someone"));
    assert_eq!(mods[0].description.as_deref(), Some("Adds things."));
    assert_eq!(mods[0].version.as_deref(), Some("1.2.3"));
}

#[test]
fn discover_should_strip_markup_from_descriptions() {
    let temp = TempDir::new().expect("tempdir");
    let install = install(temp.path(), false);
    local_mod(
        &install.cache_dir,
        "Marked",
        "id=Marked\nname=Marked\ndescription=<CENTRE> <SIZE:large> Adds   glass <LINE> and frames\n",
    );

    let mods = discover(&install);

    assert_eq!(mods[0].description.as_deref(), Some("Adds glass and frames"));
}
