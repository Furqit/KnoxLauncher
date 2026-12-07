use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::loaders::{
    AVRIX_WORKSHOP_ID, DetectedLoader, LEAF_WORKSHOP_ID, ZOMBIEBUDDY_WORKSHOP_ID,
};
use crate::model::LoaderKind;

pub const CHECK_INTERVAL_SECS: u64 = 24 * 60 * 60;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoaderUpdate {
    pub kind: LoaderKind,
    pub installed: String,
    pub latest: String,
    pub available: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoaderUpdateCache {
    pub checked_at: u64,
    pub updates: Vec<LoaderUpdate>,
}

pub struct LoaderCheck {
    pub updates: Vec<LoaderUpdate>,
    pub complete: bool,
}

pub fn check(detected: &[DetectedLoader], leaf_workshop: Option<&Path>) -> LoaderCheck {
    let times = crate::workshop::installed_times();
    let ids: Vec<String> = [LoaderKind::ZombieBuddy, LoaderKind::Avrix, LoaderKind::Leaf]
        .into_iter()
        .filter(|kind| detected.iter().any(|loader| loader.kind == *kind))
        .filter(|kind| *kind != LoaderKind::Leaf || leaf_workshop.is_some())
        .filter_map(crate::loaders::workshop_id)
        .map(str::to_owned)
        .collect();
    let items = if ids.is_empty() {
        Vec::new()
    } else {
        crate::workshop::details(&ids).unwrap_or_default()
    };
    let complete = ids.iter().all(|id| items.iter().any(|item| &item.id == id));
    let time =
        |id: &str| items.iter().find(|item| item.id == id).map_or(0, |item| item.time_updated);
    LoaderCheck {
        updates: vec![
            workshop_update(
                detected,
                LoaderKind::ZombieBuddy,
                time(ZOMBIEBUDDY_WORKSHOP_ID),
                &times,
            ),
            workshop_update(detected, LoaderKind::Avrix, time(AVRIX_WORKSHOP_ID), &times),
            leaf_update(detected, time(LEAF_WORKSHOP_ID), leaf_workshop, &times),
        ],
        complete,
    }
}

fn workshop_update(
    detected: &[DetectedLoader],
    kind: LoaderKind,
    latest: u64,
    times: &std::collections::HashMap<String, u64>,
) -> LoaderUpdate {
    let Some(found) = detected.iter().find(|loader| loader.kind == kind) else {
        return LoaderUpdate {
            kind,
            installed: "Not installed".to_owned(),
            latest: "Not installed".to_owned(),
            available: false,
        };
    };
    let id = crate::loaders::workshop_id(kind).unwrap_or_default();
    let stamp = times.get(id).copied().or_else(|| modified_secs(&found.path)).unwrap_or(0);
    let available = workshop_available(latest, stamp);
    LoaderUpdate {
        kind,
        installed: found.version.clone(),
        latest: if latest == 0 {
            "Unknown".to_owned()
        } else if available {
            "Workshop update".to_owned()
        } else {
            "Up to date".to_owned()
        },
        available,
    }
}

fn leaf_update(
    detected: &[DetectedLoader],
    workshop_latest: u64,
    workshop_dir: Option<&Path>,
    times: &std::collections::HashMap<String, u64>,
) -> LoaderUpdate {
    let Some(found) = detected.iter().find(|loader| loader.kind == LoaderKind::Leaf) else {
        return LoaderUpdate {
            kind: LoaderKind::Leaf,
            installed: "Not installed".to_owned(),
            latest: "Not installed".to_owned(),
            available: false,
        };
    };
    let installed_proxy = found.version.trim_start_matches("loader-proxy-").to_owned();
    let latest_proxy = crate::loader_install::latest_proxy_version().ok();
    let proxy_newer = latest_proxy.as_ref().is_some_and(|latest| latest != &installed_proxy);
    let workshop_stamp = times
        .get(LEAF_WORKSHOP_ID)
        .copied()
        .or_else(|| workshop_dir.and_then(newest_modified_secs))
        .unwrap_or(0);
    let workshop_newer =
        workshop_dir.is_some() && workshop_available(workshop_latest, workshop_stamp);
    let available = proxy_newer || workshop_newer;
    let mut parts = Vec::new();
    if let Some(version) = &latest_proxy {
        parts.push(format!("proxy {version}"));
    } else {
        parts.push("Unknown".to_owned());
    }
    if workshop_newer {
        parts.push("Workshop update".to_owned());
    }
    #[cfg(windows)]
    let available = {
        let mut available = available;
        let native = native_installed(&found.path);
        let latest_native = crate::loader_install::latest_native_tag()
            .ok()
            .map(|tag| tag.trim_start_matches('v').to_owned());
        if latest_native.is_some() && native != latest_native {
            available = true;
        }
        if let Some(latest_native) = latest_native {
            parts.push(format!("native {latest_native}"));
        } else {
            parts.push("Unknown native".to_owned());
        }
        available
    };
    let latest = if parts.is_empty() { "Unknown".to_owned() } else { parts.join(", ") };
    LoaderUpdate {
        kind: LoaderKind::Leaf,
        installed: format!("proxy {installed_proxy}"),
        latest,
        available,
    }
}

#[cfg(windows)]
fn native_installed(dir: &Path) -> Option<String> {
    std::fs::read_dir(dir).ok()?.flatten().find_map(|entry| {
        let name = entry.file_name().to_string_lossy().into_owned();
        (name.starts_with("native-") && name.ends_with(".dll"))
            .then(|| name.trim_start_matches("native-").trim_end_matches(".dll").to_owned())
    })
}

fn modified_secs(path: &Path) -> Option<u64> {
    std::fs::metadata(path)
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|elapsed| elapsed.as_secs())
}

fn newest_modified_secs(path: &Path) -> Option<u64> {
    walkdir::WalkDir::new(path)
        .follow_links(false)
        .into_iter()
        .filter_map(Result::ok)
        .filter_map(|entry| {
            entry
                .metadata()
                .ok()
                .and_then(|meta| meta.modified().ok())
                .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|elapsed| elapsed.as_secs())
        })
        .max()
}

fn workshop_available(latest: u64, stamp: u64) -> bool {
    stamp > 0 && latest > stamp.saturating_add(60)
}

pub fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

pub fn cache_path() -> Option<PathBuf> {
    crate::settings::config_dir().map(|dir| dir.join("cache/loader-updates.json"))
}

pub fn load_cache() -> Option<LoaderUpdateCache> {
    let text = std::fs::read_to_string(cache_path()?).ok()?;
    serde_json::from_str(&text).ok()
}

pub fn save_cache(cache: &LoaderUpdateCache) {
    let Some(path) = cache_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(text) = serde_json::to_string(cache) {
        let _ = crate::store::atomic_write(&path, text.as_bytes());
    }
}
