use std::fs;

use knox_launcher::model::Target;
use knox_launcher::targets::discover;
use tempfile::TempDir;

#[test]
fn discover_should_find_the_default_list() {
    let temp = TempDir::new().expect("tempdir");
    let cache = temp.path().join("Zomboid");
    fs::create_dir_all(cache.join("mods")).expect("create mods directory");
    fs::write(cache.join("mods/default.txt"), "VERSION = 1,\n\nmods\n{\n}\n")
        .expect("write default list");

    assert_eq!(discover(&cache), vec![Target { path: cache.join("mods/default.txt") }]);
}

#[test]
fn discover_should_return_empty_without_the_default_list() {
    let temp = TempDir::new().expect("tempdir");

    assert!(discover(temp.path()).is_empty());
}
