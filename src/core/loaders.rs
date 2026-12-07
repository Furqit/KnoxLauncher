use std::ffi::OsStr;
use std::io::{Read, Seek};
use std::path::{Path, PathBuf};

use crate::launch::LoaderFiles;
use crate::model::{Install, LoaderKind};

const UNKNOWN_VERSION: &str = "unknown";
#[must_use]
pub fn is_loader_requirement(id: &str) -> bool {
    matches!(
        id.trim_start_matches('\\').to_ascii_lowercase().as_str(),
        "zombiebuddy" | "avrix" | "leaf" | "leafloader"
    )
}

pub const ZOMBIEBUDDY_WORKSHOP_ID: &str = "3619862853";
pub const AVRIX_WORKSHOP_ID: &str = "3833849848";
pub const LEAF_WORKSHOP_ID: &str = "3776625738";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LoaderInstall {
    pub kind: LoaderKind,
    pub workshop_id: &'static str,
}

#[must_use]
pub fn install_spec(kind: LoaderKind) -> Option<LoaderInstall> {
    let workshop_id = match kind {
        LoaderKind::Vanilla => return None,
        LoaderKind::ZombieBuddy => ZOMBIEBUDDY_WORKSHOP_ID,
        LoaderKind::Avrix => AVRIX_WORKSHOP_ID,
        LoaderKind::Leaf => LEAF_WORKSHOP_ID,
    };
    Some(LoaderInstall { kind, workshop_id })
}

#[must_use]
pub fn workshop_id(kind: LoaderKind) -> Option<&'static str> {
    install_spec(kind).map(|spec| spec.workshop_id)
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct DetectedLoader {
    pub kind: LoaderKind,
    pub version: String,
    pub path: PathBuf,
    pub source: DetectSource,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum DetectSource {
    Workshop,
    Local,
}

fn steamapps_ancestor(game_dir: &Path) -> Option<PathBuf> {
    crate::install::steamapps_root(game_dir)
}

fn loader_jar(dir: &Path, kind: LoaderKind) -> Option<PathBuf> {
    match kind {
        LoaderKind::ZombieBuddy => {
            let path = dir.join("ZombieBuddy.jar");
            path.is_file().then_some(path)
        }
        LoaderKind::Avrix => {
            let mut jars: Vec<PathBuf> = std::fs::read_dir(dir)
                .ok()?
                .filter_map(Result::ok)
                .map(|entry| entry.path())
                .filter(|path| {
                    path.extension() == Some(OsStr::new("jar"))
                        && path
                            .file_name()
                            .and_then(OsStr::to_str)
                            .is_some_and(|name| name.starts_with("Avrix-Loader"))
                })
                .collect();
            jars.sort();
            jars.into_iter().next()
        }
        LoaderKind::Vanilla | LoaderKind::Leaf => None,
    }
}

fn workshop_jar(item: &Path, kind: LoaderKind) -> Option<PathBuf> {
    let folder = match kind {
        LoaderKind::ZombieBuddy => "ZombieBuddy",
        LoaderKind::Avrix => "Avrix",
        LoaderKind::Vanilla | LoaderKind::Leaf => return None,
    };
    ["mods", "Contents/mods"]
        .iter()
        .find_map(|prefix| loader_jar(&item.join(prefix).join(folder).join("libs"), kind))
}

fn manifest_version<R: Read + Seek>(reader: R) -> Option<String> {
    let mut archive = zip::ZipArchive::new(reader).ok()?;
    let mut manifest = archive.by_name("META-INF/MANIFEST.MF").ok()?;
    let mut text = String::new();
    manifest.read_to_string(&mut text).ok()?;

    let mut lines: Vec<String> = Vec::new();
    for line in text.lines() {
        if line.starts_with(' ') {
            if let Some(previous) = lines.last_mut() {
                previous.push_str(line.trim_start());
            }
        } else {
            lines.push(line.to_owned());
        }
    }
    lines.into_iter().find_map(|line| {
        line.strip_prefix("Implementation-Version:")
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
    })
}

pub(crate) fn jar_implementation_version(path: &Path) -> Option<String> {
    std::fs::File::open(path).ok().and_then(manifest_version)
}

fn jar_version(path: &Path) -> String {
    jar_implementation_version(path).unwrap_or_else(|| UNKNOWN_VERSION.to_owned())
}

fn proxy_in(dir: &Path) -> Option<PathBuf> {
    let mut proxies: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(OsStr::to_str)
                .is_some_and(|name| name.starts_with("loader-proxy"))
                && path.extension() == Some(OsStr::new("jar"))
        })
        .collect();
    proxies.sort();
    proxies.into_iter().next()
}

fn detect_workshop(steamapps: &Path) -> Vec<DetectedLoader> {
    let content = crate::steam::workshop_content(steamapps);
    let Ok(entries) = std::fs::read_dir(content) else {
        return Vec::new();
    };
    let mut items: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect();
    items.sort();

    let mut found = Vec::new();
    for kind in [LoaderKind::ZombieBuddy, LoaderKind::Avrix] {
        let Some(path) = items.iter().find_map(|item| workshop_jar(item, kind)) else {
            continue;
        };
        found.push(DetectedLoader {
            kind,
            version: jar_version(&path),
            path,
            source: DetectSource::Workshop,
        });
    }
    found
}

fn detect_leaf(install: &Install) -> Option<DetectedLoader> {
    let mut bases = vec![install.game_dir.clone()];
    if let Some(parent) = install.game_dir.parent() {
        bases.push(parent.to_path_buf());
    }
    for base in bases {
        let lib = base.join(".leaf/lib");
        let Some(proxy) = proxy_in(&lib) else {
            continue;
        };
        let version = proxy
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_else(|| UNKNOWN_VERSION.to_owned());
        return Some(DetectedLoader {
            kind: LoaderKind::Leaf,
            version,
            path: lib,
            source: DetectSource::Local,
        });
    }
    None
}

#[must_use]
pub fn detect(install: &Install) -> Vec<DetectedLoader> {
    let mut found = detect_local(install);
    for loader in steamapps_ancestor(&install.game_dir)
        .map(|steamapps| detect_workshop(&steamapps))
        .unwrap_or_default()
    {
        push_unique(&mut found, loader);
    }
    if let Some(leaf) = detect_leaf(install) {
        push_unique(&mut found, leaf);
    }
    found
}

fn push_unique(found: &mut Vec<DetectedLoader>, loader: DetectedLoader) {
    if !found.iter().any(|entry| entry.kind == loader.kind) {
        found.push(loader);
    }
}

fn detect_local(install: &Install) -> Vec<DetectedLoader> {
    let mut found: Vec<DetectedLoader> = Vec::new();
    for base in [Some(install.game_dir.as_path()), install.game_dir.parent()].into_iter().flatten()
    {
        for kind in [LoaderKind::ZombieBuddy, LoaderKind::Avrix] {
            if found.iter().any(|entry| entry.kind == kind) {
                continue;
            }
            let Some(path) = loader_jar(base, kind) else {
                continue;
            };
            found.push(DetectedLoader {
                kind,
                version: jar_version(&path),
                path,
                source: DetectSource::Local,
            });
        }
    }
    found
}

#[must_use]
pub fn files_for(kind: LoaderKind, detected: &[DetectedLoader]) -> LoaderFiles {
    let mut files = LoaderFiles::default();
    for loader in detected {
        match loader.kind {
            LoaderKind::ZombieBuddy => {
                if files.zombiebuddy.is_none() {
                    files.zombiebuddy = Some(loader.path.clone());
                }
            }
            LoaderKind::Avrix => {
                if files.avrix.is_none() {
                    files.avrix = Some(loader.path.clone());
                }
            }
            LoaderKind::Leaf => {
                let (proxy, lib) = if loader.path.is_dir() {
                    (proxy_in(&loader.path), Some(loader.path.clone()))
                } else {
                    (Some(loader.path.clone()), loader.path.parent().map(Path::to_path_buf))
                };
                if files.leaf_proxy.is_none() {
                    files.leaf_proxy = proxy;
                }
                if files.leaf_lib.is_none() {
                    files.leaf_lib = lib;
                }
            }
            LoaderKind::Vanilla => {}
        }
    }

    match kind {
        LoaderKind::Vanilla => LoaderFiles::default(),
        LoaderKind::ZombieBuddy => {
            LoaderFiles { zombiebuddy: files.zombiebuddy, ..LoaderFiles::default() }
        }
        LoaderKind::Avrix => LoaderFiles { avrix: files.avrix, ..LoaderFiles::default() },
        LoaderKind::Leaf => LoaderFiles {
            leaf_proxy: files.leaf_proxy,
            leaf_lib: files.leaf_lib,
            ..LoaderFiles::default()
        },
    }
}

#[must_use]
pub fn leaf_proxy(game_dir: &Path) -> Option<PathBuf> {
    proxy_in(&game_dir.join(".leaf/lib"))
}

fn downloaded_loader_jars(kind: LoaderKind, source: &Path) -> Vec<PathBuf> {
    let matches = |path: &Path| -> bool {
        let name = path.file_name().and_then(OsStr::to_str).unwrap_or_default();
        let is_jar = path.extension() == Some(OsStr::new("jar"));
        match kind {
            LoaderKind::ZombieBuddy => name == "ZombieBuddy.jar",
            LoaderKind::Avrix => is_jar && name.starts_with("Avrix-Loader"),
            LoaderKind::Leaf | LoaderKind::Vanilla => false,
        }
    };
    let mut jars: Vec<PathBuf> = walkdir::WalkDir::new(source)
        .follow_links(false)
        .into_iter()
        .filter_map(Result::ok)
        .map(|entry| entry.into_path())
        .filter(|path| path.is_file() && matches(path))
        .collect();
    jars.sort();
    jars.dedup();
    jars
}

pub fn install_downloaded_files(
    install: &Install,
    kind: LoaderKind,
    source: &Path,
) -> std::io::Result<Vec<PathBuf>> {
    if matches!(kind, LoaderKind::Vanilla | LoaderKind::Leaf) {
        return Ok(Vec::new());
    }
    let existing = detect(install).into_iter().find(|found| found.kind == kind);
    let backup_dir = install.cache_dir.join("loader-backup").join(format!("{kind:?}"));
    let mut backup = None;
    if let Some(found) = &existing {
        if backup_dir.exists() {
            let _ = std::fs::remove_dir_all(&backup_dir);
        }
        std::fs::create_dir_all(&backup_dir)?;
        let name = found
            .path
            .file_name()
            .ok_or_else(|| std::io::Error::other("loader file has no name"))?;
        let path = backup_dir.join(name);
        std::fs::copy(&found.path, &path)?;
        backup = Some((path, found.path.clone()));
    }
    let mut written = Vec::new();
    for from in downloaded_loader_jars(kind, source) {
        let Some(name) = from.file_name() else {
            continue;
        };
        let destination = match kind {
            LoaderKind::ZombieBuddy => install.game_dir.join("ZombieBuddy.jar"),
            LoaderKind::Avrix => install.game_dir.join(name),
            LoaderKind::Leaf | LoaderKind::Vanilla => continue,
        };
        let bytes = std::fs::read(&from)?;
        crate::store::atomic_write(&destination, &bytes)?;
        written.push(destination);
    }
    if kind == LoaderKind::Avrix
        && let Ok(entries) = std::fs::read_dir(&install.game_dir)
    {
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name.starts_with("Avrix-Loader")
                && path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("jar"))
                && !written.iter().any(|written| written == &path)
            {
                let _ = std::fs::remove_file(path);
            }
        }
    }
    if !written.is_empty() && !detect(install).iter().any(|found| found.kind == kind) {
        for path in &written {
            let _ = std::fs::remove_file(path);
        }
        if let Some((backup, original)) = backup {
            let _ = std::fs::copy(&backup, &original);
        }
        return Err(std::io::Error::other(format!(
            "the {kind:?} loader was not detected after copying"
        )));
    }
    Ok(written)
}
