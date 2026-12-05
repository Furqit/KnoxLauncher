use std::ffi::{OsStr, OsString};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

const BACKUP_LIMIT: usize = 10;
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
        #[cfg(windows)]
        Err(_) if path.exists() => {
            fs::remove_file(path)?;
            fs::rename(temp, path)
        }
        Err(error) => Err(error),
    }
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
fn sanitize(path: &Path) -> String {
    let mut out = String::new();
    for component in path.components() {
        let part = match component {
            Component::Prefix(prefix) => prefix.as_os_str().to_string_lossy(),
            Component::RootDir | Component::CurDir => continue,
            Component::ParentDir => "up".into(),
            Component::Normal(name) => name.to_string_lossy(),
        };
        let clean: String = part
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
            .collect();
        if clean.is_empty() {
            continue;
        }
        if !out.is_empty() {
            out.push('_');
        }
        out.push_str(&clean);
    }
    if out.is_empty() { "root".to_owned() } else { out }
}

fn backup_key(name: &str) -> Option<(u64, u64)> {
    let stem = name.strip_suffix(".txt")?;
    let (seconds, suffix) = match stem.split_once('-') {
        Some((seconds, suffix)) => (seconds, suffix.parse::<u64>().ok()?),
        None => (stem, 0),
    };
    Some((seconds.parse::<u64>().ok()?, suffix))
}

fn rotate(dir: &Path) -> io::Result<()> {
    let mut files = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        if let Some(key) = backup_key(name) {
            files.push((key, entry.path()));
        }
    }
    files.sort_by_key(|item| item.0);
    for (_, path) in files.into_iter().rev().skip(BACKUP_LIMIT) {
        fs::remove_file(path)?;
    }
    Ok(())
}

pub fn backup(path: &Path, backup_root: &Path) -> io::Result<Option<PathBuf>> {
    let metadata = match fs::metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    if !metadata.is_file() {
        return Ok(None);
    }

    let dir = backup_root.join(sanitize(directory_of(path)));
    fs::create_dir_all(&dir)?;
    let seconds =
        SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |elapsed| elapsed.as_secs());
    let mut destination = dir.join(format!("{seconds}.txt"));
    let mut suffix = 1u64;
    while destination.exists() {
        destination = dir.join(format!("{seconds}-{suffix}.txt"));
        suffix = suffix.saturating_add(1);
    }
    fs::copy(path, &destination)?;
    rotate(&dir)?;
    Ok(Some(destination))
}

pub fn write_guarded(path: &Path, bytes: &[u8], game_running: bool) -> Result<(), WriteError> {
    if game_running {
        return Err(WriteError::GameRunning);
    }
    atomic_write(path, bytes).map_err(|source| WriteError::Io { path: path.to_path_buf(), source })
}

#[cfg(target_os = "linux")]
fn proc_running() -> bool {
    let Ok(entries) = fs::read_dir("/proc") else {
        return false;
    };
    for entry in entries.filter_map(Result::ok) {
        let pid = entry.file_name();
        let Some(pid) = pid.to_str() else {
            continue;
        };
        if pid.parse::<u32>().is_err() {
            continue;
        }
        let path = entry.path();
        let comm = fs::read_to_string(path.join("comm")).unwrap_or_default();
        let cmdline = fs::read(path.join("cmdline")).unwrap_or_default();
        if is_game_process(comm.trim(), &cmdline) {
            return true;
        }
    }
    false
}

#[cfg(target_os = "linux")]
fn is_game_process(comm: &str, cmdline: &[u8]) -> bool {
    if matches!(comm, "ProjectZomboid64" | "ProjectZomboid32" | "ProjectZomboid6") {
        return true;
    }
    let text = String::from_utf8_lossy(cmdline).replace('\0', " ").to_ascii_lowercase();
    let main = text.contains("zombie/gamestates/mainscreenstate")
        || text.contains("zombie.gamestates.mainscreenstate");
    let game = text.contains("projectzomboid") || text.contains("zomboid.jar");
    main && game
}

#[cfg(windows)]
fn tasklist_running() -> bool {
    let Ok(output) = crate::platform::hidden_command("tasklist")
        .args(["/FI", "IMAGENAME eq ProjectZomboid64.exe"])
        .output()
    else {
        return false;
    };
    String::from_utf8_lossy(&output.stdout).contains("ProjectZomboid64.exe")
}

pub fn game_running() -> bool {
    #[cfg(target_os = "linux")]
    return proc_running();
    #[cfg(windows)]
    return tasklist_running();
    #[cfg(not(any(target_os = "linux", windows)))]
    return false;
}
