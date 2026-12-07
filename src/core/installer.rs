use std::io;
use std::path::PathBuf;

use crate::model::Install;
use crate::mods::{self, InstalledMod};

pub fn dedupe(mods: Vec<InstalledMod>) -> Vec<InstalledMod> {
    let mut kept: Vec<InstalledMod> = Vec::new();
    for item in mods {
        let Some(index) = kept.iter().position(|other| other.id == item.id) else {
            kept.push(item);
            continue;
        };
        match (kept[index].workshop_id.is_some(), item.workshop_id.is_some()) {
            (true, false) => {}
            (false, true) => kept[index] = item,
            _ => kept.push(item),
        }
    }
    kept
}

pub fn cache_dirs(install: &Install, id: &str) -> Vec<PathBuf> {
    let root = install.cache_dir.join("mods");
    let Ok(entries) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    entries
        .filter_map(Result::ok)
        .filter(|entry| entry.path().is_dir())
        .filter_map(|entry| mods::load(&entry.path(), None))
        .filter(|item| item.id == id)
        .map(|item| item.dir)
        .collect()
}

pub fn remove_cache_copies(install: &Install, id: &str) -> io::Result<usize> {
    let mut removed = 0;
    for dir in cache_dirs(install, id) {
        std::fs::remove_dir_all(dir)?;
        removed += 1;
    }
    Ok(removed)
}
