use std::io;
use std::path::{Path, PathBuf};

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

pub fn remove_stale_cache_copies(install: &Install, game_running: bool) -> io::Result<usize> {
    if game_running {
        return Ok(0);
    }
    let Some(steamapps) = crate::install::steamapps_root(&install.game_dir) else {
        return Ok(0);
    };
    let content = crate::steam::workshop_content(&steamapps);
    let entries = match std::fs::read_dir(install.cache_dir.join("mods")) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(0),
        Err(error) => return Err(error),
    };
    let mut removed = 0;
    for entry in entries.filter_map(Result::ok) {
        let dir = entry.path();
        if !dir.is_dir() {
            continue;
        }
        let Some(item) = mods::load(&dir, None) else {
            continue;
        };
        let Some(workshop) = item.workshop_id else {
            continue;
        };
        let library = content.join(workshop.to_string());
        if !library.is_dir() || !library_has_mod(&library, &item.id, workshop) {
            continue;
        }
        if std::fs::remove_dir_all(&dir).is_ok() {
            removed += 1;
        }
    }
    Ok(removed)
}

fn library_has_mod(item: &Path, id: &str, workshop: u64) -> bool {
    ["mods", "Contents/mods"].iter().any(|container| {
        std::fs::read_dir(item.join(container)).is_ok_and(|entries| {
            entries.filter_map(Result::ok).any(|entry| {
                let dir = entry.path();
                dir.is_dir() && mods::load(&dir, Some(workshop)).is_some_and(|found| found.id == id)
            })
        })
    })
}
