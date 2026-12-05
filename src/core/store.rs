use std::ffi::{OsStr, OsString};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static TEMP_SEQUENCE: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, thiserror::Error)]
pub enum WriteError {
    #[error("the game is running; refusing to write")]
    GameRunning,
    #[error("cannot write {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
}

fn directory_of(path: &Path) -> &Path {
    match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    }
}

fn temp_path(path: &Path, attempt: u64) -> PathBuf {
    let nanos =
        SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |elapsed| elapsed.as_nanos());
    let sequence = TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let mut name = OsString::from(".");
    name.push(path.file_name().unwrap_or_else(|| OsStr::new("knox-write")));
    name.push(format!(".knox-tmp-{nanos}-{}-{sequence}", std::process::id()));
    if attempt > 0 {
        name.push(format!("-{attempt}"));
    }
    directory_of(path).join(name)
}

fn finish_write(mut file: File, temp: &Path, path: &Path, bytes: &[u8]) -> io::Result<()> {
    file.write_all(bytes)?;
    file.flush()?;
    file.sync_all()?;
    drop(file);
    replace_file(temp, path)
}

fn replace_file(temp: &Path, path: &Path) -> io::Result<()> {
    match fs::rename(temp, path) {
        Ok(()) => Ok(()),
        Err(_) if path.is_file() => replace_via_backup(temp, path),
        Err(error) => Err(error),
    }
}

fn replace_via_backup(temp: &Path, path: &Path) -> io::Result<()> {
    let backup = temp_path(path, 0);
    fs::rename(path, &backup)?;
    match fs::rename(temp, path) {
        Ok(()) => {
            let _ = fs::remove_file(&backup);
            Ok(())
        }
        Err(error) => {
            let _ = fs::rename(&backup, path);
            Err(error)
        }
    }
}

pub fn backup_copy(path: &Path, tag: &str) -> io::Result<PathBuf> {
    let seconds =
        SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |elapsed| elapsed.as_secs());
    let base = {
        let mut name = path.file_name().unwrap_or_else(|| OsStr::new("knox")).to_os_string();
        name.push(format!(".{tag}-{seconds}"));
        name
    };
    let mut destination = directory_of(path).join(&base);
    let mut suffix = 1u32;
    while destination.exists() {
        let mut name = base.clone();
        name.push(format!("-{suffix}"));
        destination = directory_of(path).join(name);
        suffix = suffix.saturating_add(1);
    }
    fs::copy(path, &destination)?;
    Ok(destination)
}

pub fn atomic_write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    fs::create_dir_all(directory_of(path))?;
    for attempt in 0..8 {
        let temp = temp_path(path, attempt);
        let file = match OpenOptions::new().write(true).create_new(true).open(&temp) {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        };
        let result = finish_write(file, &temp, path, bytes);
        if result.is_err() {
            let _ = fs::remove_file(&temp);
        }
        return result;
    }
    Err(io::Error::other("cannot create a unique temporary file"))
}

#[must_use]
pub fn recovery_path(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_else(|| OsStr::new("knox-list")).to_os_string();
    name.push(".knox-recover");
    directory_of(path).join(name)
}

pub fn keep_recovery(path: &Path) -> io::Result<()> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    };
    atomic_write(&recovery_path(path), &bytes)
}

pub fn write_guarded(path: &Path, bytes: &[u8], game_running: bool) -> Result<(), WriteError> {
    if game_running {
        return Err(WriteError::GameRunning);
    }
    atomic_write(path, bytes).map_err(|source| WriteError::Io { path: path.to_path_buf(), source })
}

pub fn game_running() -> bool {
    crate::platform::game_pid().is_some()
}
