use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, thiserror::Error)]
pub enum ManualError {
    #[error("{0} is not a folder or a .zip file")]
    Unsupported(String),
    #[error("no mod.info was found in {0}")]
    NoMod(String),
    #[error("two mods would install into the same folder, {0}")]
    Duplicate(String),
    #[error("{0} was installed by Steam; update it from the Workshop instead")]
    SteamManaged(String),
    #[error("the folder {0} already exists and is not a mod")]
    Occupied(String),
    #[error("could not read {path}: {source}")]
    Io { path: PathBuf, source: io::Error },
    #[error("could not read {path}: {message}")]
    Zip { path: PathBuf, message: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallReport {
    pub names: Vec<String>,
}

struct Candidate {
    source: PathBuf,
    folder: String,
    name: String,
}

pub fn install(paths: &[PathBuf], mods_root: &Path) -> Result<InstallReport, ManualError> {
    if paths.is_empty() {
        return Ok(InstallReport { names: Vec::new() });
    }
    let staging = Staging::new()?;
    let mut candidates = Vec::new();
    for (index, path) in paths.iter().enumerate() {
        let archive = path.is_file()
            && path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("zip"));
        let extracted;
        let root = if path.is_dir() {
            path.as_path()
        } else if archive {
            let destination = staging.path.join(index.to_string());
            extract_zip(path, &destination)?;
            extracted = destination;
            extracted.as_path()
        } else {
            return Err(ManualError::Unsupported(path.display().to_string()));
        };
        let mut found = Vec::new();
        find_mods(root, 3, &mut found);
        if found.is_empty() {
            return Err(ManualError::NoMod(path.display().to_string()));
        }
        let archive_name = archive
            .then(|| path.file_stem().map(|stem| stem.to_string_lossy().into_owned()))
            .flatten();
        for source in found {
            let folder = if source == root {
                archive_name.clone().unwrap_or_else(|| file_name(&source))
            } else {
                file_name(&source)
            };
            let name = crate::mods::load(&source, None)
                .map(|item| item.name)
                .filter(|name| !name.trim().is_empty())
                .unwrap_or_else(|| folder.clone());
            candidates.push(Candidate { source, folder, name });
        }
    }
    let mut folders = std::collections::HashSet::new();
    for candidate in &candidates {
        if !folders.insert(candidate.folder.clone()) {
            return Err(ManualError::Duplicate(candidate.folder.clone()));
        }
    }
    for candidate in &candidates {
        let target = mods_root.join(&candidate.folder);
        if target.symlink_metadata().is_err() {
            continue;
        }
        if target.join(".knox-workshop-id").is_file() {
            return Err(ManualError::SteamManaged(candidate.folder.clone()));
        }
        if !target.is_dir() || !is_mod_dir(&target) {
            return Err(ManualError::Occupied(candidate.folder.clone()));
        }
    }
    std::fs::create_dir_all(mods_root)
        .map_err(|source| ManualError::Io { path: mods_root.to_path_buf(), source })?;
    let mut names = Vec::with_capacity(candidates.len());
    for candidate in candidates {
        let target = mods_root.join(&candidate.folder);
        crate::installer::replace_dir(&candidate.source, &target)
            .map_err(|source| ManualError::Io { path: target, source })?;
        names.push(candidate.name);
    }
    Ok(InstallReport { names })
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map_or_else(|| path.display().to_string(), |name| name.to_string_lossy().into_owned())
}

fn is_mod_dir(dir: &Path) -> bool {
    if dir.join("mod.info").is_file() || dir.join("common/mod.info").is_file() {
        return true;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    entries.filter_map(Result::ok).any(|entry| {
        let path = entry.path();
        if !path.is_dir() || !path.join("mod.info").is_file() {
            return false;
        }
        let name = entry.file_name();
        let name = name.to_string_lossy();
        name.split('.')
            .next()
            .is_some_and(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()))
    })
}

fn find_mods(dir: &Path, depth: u8, found: &mut Vec<PathBuf>) {
    if is_mod_dir(dir) {
        found.push(dir.to_path_buf());
        return;
    }
    if depth == 0 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut children: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| std::fs::symlink_metadata(path).is_ok_and(|metadata| metadata.is_dir()))
        .collect();
    children.sort();
    for child in children {
        find_mods(&child, depth - 1, found);
    }
}

fn extract_zip(path: &Path, destination: &Path) -> Result<(), ManualError> {
    let file = std::fs::File::open(path)
        .map_err(|source| ManualError::Io { path: path.to_path_buf(), source })?;
    let mut archive = zip::ZipArchive::new(file).map_err(|error| ManualError::Zip {
        path: path.to_path_buf(),
        message: error.to_string(),
    })?;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(|error| ManualError::Zip {
            path: path.to_path_buf(),
            message: error.to_string(),
        })?;
        let Some(relative) = entry.enclosed_name() else {
            return Err(ManualError::Zip {
                path: path.to_path_buf(),
                message: format!("unsafe path {}", entry.name()),
            });
        };
        let target = destination.join(relative);
        if entry.is_dir() {
            std::fs::create_dir_all(&target)
                .map_err(|source| ManualError::Io { path: target, source })?;
            continue;
        }
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|source| ManualError::Io { path: parent.to_path_buf(), source })?;
        }
        let mut output = std::fs::File::create(&target)
            .map_err(|source| ManualError::Io { path: target.clone(), source })?;
        std::io::copy(&mut entry, &mut output)
            .map_err(|source| ManualError::Io { path: target, source })?;
    }
    Ok(())
}

struct Staging {
    path: PathBuf,
}

impl Staging {
    fn new() -> Result<Self, ManualError> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let stamp =
            SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |elapsed| elapsed.as_nanos());
        let sequence = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir()
            .join(format!("knox-manual-{}-{stamp}-{sequence}", std::process::id()));
        std::fs::create_dir_all(&path)
            .map_err(|source| ManualError::Io { path: path.clone(), source })?;
        Ok(Self { path })
    }
}

impl Drop for Staging {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}
