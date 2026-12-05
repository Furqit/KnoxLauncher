use std::ffi::OsStr;
use std::io::{Cursor, Read as _};
use std::path::{Path, PathBuf};

use crate::launch::LoaderFiles;
use crate::model::{Install, LoaderKind};

const UNKNOWN_VERSION: &str = "unknown";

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

fn manifest_version(bytes: &[u8]) -> Option<String> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).ok()?;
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

fn jar_version(path: &Path) -> String {
    std::fs::read(path)
        .ok()
        .and_then(|bytes| manifest_version(&bytes))
        .unwrap_or_else(|| UNKNOWN_VERSION.to_owned())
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
    let content = steamapps.join("workshop/content/108600");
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
