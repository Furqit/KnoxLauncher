use std::io::{BufRead, BufReader, Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use crate::model::Platform;
use crate::platform;

#[derive(Debug, thiserror::Error)]
pub enum SteamcmdError {
    #[error("could not download SteamCMD: {0}")]
    Download(String),
    #[error("could not extract SteamCMD: {0}")]
    Extract(String),
    #[error("SteamCMD bootstrap failed: {0}")]
    Bootstrap(String),
    #[error("SteamCMD download failed: {0}")]
    Run(String),
    #[error("the launcher only installs Workshop items into a Steam library")]
    NoLibrary,
    #[error("Steam manages this mod; unsubscribe in Steam to remove it")]
    SteamManaged,
    #[error("download cancelled")]
    Cancelled,
    #[error("io {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallStage {
    Download,
    Extract,
    Bootstrap,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InstallProgress {
    pub stage: InstallStage,
    pub done: u64,
    pub total: u64,
}

impl InstallProgress {
    #[must_use]
    pub fn fraction(self) -> f32 {
        if self.stage == InstallStage::Download && self.total > 0 {
            (self.done as f32 / self.total as f32).clamp(0.0, 1.0)
        } else {
            0.0
        }
    }

    #[must_use]
    pub fn label(self) -> &'static str {
        match self.stage {
            InstallStage::Download => "Downloading SteamCMD",
            InstallStage::Extract => "Extracting SteamCMD",
            InstallStage::Bootstrap => "Starting SteamCMD",
        }
    }
}

#[must_use]
pub fn install_root() -> Option<PathBuf> {
    let home = crate::model::home_dir();
    let xdg = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from);
    let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    platform::steamcmd_root(platform::current(), home.as_deref(), xdg.as_deref(), local.as_deref())
}

#[must_use]
pub fn detect(settings: &crate::settings::Settings) -> Option<PathBuf> {
    if let Some(path) = &settings.steamcmd
        && path.is_file()
    {
        return Some(path.clone());
    }
    let current = platform::current();
    let names = platform::steamcmd_names(current);
    if let Some(root) = install_root() {
        for name in names {
            let candidate = root.join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    for directory in std::env::var_os("PATH")
        .map(|path| std::env::split_paths(&path).collect::<Vec<_>>())
        .unwrap_or_default()
    {
        for name in names {
            let candidate = directory.join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    platform::steamcmd_known_paths(current, crate::model::home_dir().as_deref())
        .into_iter()
        .find(|path| path.is_file())
}

pub fn install() -> Result<PathBuf, SteamcmdError> {
    install_with_progress(&mut |_| {})
}

pub fn install_with_progress(
    progress: &mut dyn FnMut(InstallProgress),
) -> Result<PathBuf, SteamcmdError> {
    let root = install_root().ok_or(SteamcmdError::NoLibrary)?;
    std::fs::create_dir_all(&root)
        .map_err(|source| SteamcmdError::Io { path: root.clone(), source })?;
    match platform::current() {
        Platform::Linux => install_linux(&root, progress),
        Platform::Windows => install_windows(&root, progress),
    }
}

fn install_linux(
    root: &Path,
    progress: &mut dyn FnMut(InstallProgress),
) -> Result<PathBuf, SteamcmdError> {
    let archive = root.join("steamcmd_linux.tar.gz");
    download_file(platform::LINUX_STEAMCMD_URL, &archive, progress)?;
    progress(InstallProgress { stage: InstallStage::Extract, done: 0, total: 0 });
    let staging = staging_dir(root);
    let _ = std::fs::remove_dir_all(&staging);
    std::fs::create_dir_all(&staging)
        .map_err(|source| SteamcmdError::Io { path: staging.clone(), source })?;
    let output = Command::new("tar")
        .arg("-xzf")
        .arg(&archive)
        .arg("-C")
        .arg(&staging)
        .args(["--no-same-owner", "--no-same-permissions"])
        .output()
        .map_err(|error| SteamcmdError::Extract(error.to_string()))?;
    if !output.status.success() {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(SteamcmdError::Extract(
            String::from_utf8_lossy(&output.stderr).trim().to_owned(),
        ));
    }
    let script = staging.join("steamcmd.sh");
    if !script.is_file()
        || std::fs::symlink_metadata(&script)
            .map(|meta| meta.file_type().is_symlink())
            .unwrap_or(true)
    {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(SteamcmdError::Extract(
            "the archive did not contain a safe steamcmd.sh".to_owned(),
        ));
    }
    replace_dir(root, &staging)?;
    let script = root.join("steamcmd.sh");
    progress(InstallProgress { stage: InstallStage::Bootstrap, done: 0, total: 0 });
    run_bootstrap(&script)?;
    Ok(script)
}

fn staging_dir(root: &Path) -> PathBuf {
    root.with_file_name("steamcmd-extract")
}

fn replace_dir(root: &Path, staging: &Path) -> Result<(), SteamcmdError> {
    let backup = root.with_file_name("steamcmd-old");
    let _ = std::fs::remove_dir_all(&backup);
    if root.exists() {
        std::fs::rename(root, &backup)
            .map_err(|source| SteamcmdError::Io { path: root.to_path_buf(), source })?;
    }
    if let Err(source) = std::fs::rename(staging, root) {
        let _ = std::fs::rename(&backup, root);
        return Err(SteamcmdError::Io { path: root.to_path_buf(), source });
    }
    let _ = std::fs::remove_dir_all(&backup);
    Ok(())
}

fn install_windows(
    root: &Path,
    progress: &mut dyn FnMut(InstallProgress),
) -> Result<PathBuf, SteamcmdError> {
    let archive = root.join("steamcmd.zip");
    download_file(platform::WINDOWS_STEAMCMD_URL, &archive, progress)?;
    progress(InstallProgress { stage: InstallStage::Extract, done: 0, total: 0 });
    let bytes = std::fs::read(&archive)
        .map_err(|source| SteamcmdError::Io { path: archive.clone(), source })?;
    let staging = staging_dir(root);
    let _ = std::fs::remove_dir_all(&staging);
    std::fs::create_dir_all(&staging)
        .map_err(|source| SteamcmdError::Io { path: staging.clone(), source })?;
    extract_zip(&bytes, &staging)?;
    let exe = staging.join("steamcmd.exe");
    if !exe.is_file()
        || std::fs::symlink_metadata(&exe).map(|meta| meta.file_type().is_symlink()).unwrap_or(true)
    {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(SteamcmdError::Extract(
            "the archive did not contain a safe steamcmd.exe".to_owned(),
        ));
    }
    replace_dir(root, &staging)?;
    let exe = root.join("steamcmd.exe");
    progress(InstallProgress { stage: InstallStage::Bootstrap, done: 0, total: 0 });
    run_bootstrap(&exe)?;
    Ok(exe)
}

const MAX_DOWNLOAD: u64 = 64 * 1024 * 1024;

fn download_file(
    url: &str,
    dest: &Path,
    progress: &mut dyn FnMut(InstallProgress),
) -> Result<(), SteamcmdError> {
    let _ = std::fs::remove_file(dest);
    let response = ureq::get(url)
        .config()
        .timeout_global(Some(Duration::from_secs(900)))
        .build()
        .call()
        .map_err(|error| SteamcmdError::Download(error.to_string()))?;
    let total = response.body().content_length().unwrap_or(0);
    if total > MAX_DOWNLOAD {
        return Err(SteamcmdError::Download(format!("archive is too large: {total} bytes")));
    }
    let mut reader = response.into_body().into_reader();
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(dest)
        .map_err(|source| SteamcmdError::Io { path: dest.to_path_buf(), source })?;
    let mut done = 0;
    let mut buffer = [0u8; 64 * 1024];
    progress(InstallProgress { stage: InstallStage::Download, done, total });
    loop {
        let read =
            reader.read(&mut buffer).map_err(|error| SteamcmdError::Download(error.to_string()))?;
        if read == 0 {
            break;
        }
        file.write_all(&buffer[..read])
            .map_err(|source| SteamcmdError::Io { path: dest.to_path_buf(), source })?;
        done += read as u64;
        if done > MAX_DOWNLOAD {
            let _ = std::fs::remove_file(dest);
            return Err(SteamcmdError::Download("archive is too large".to_owned()));
        }
        progress(InstallProgress { stage: InstallStage::Download, done, total });
    }
    Ok(())
}

fn run_bootstrap(program: &Path) -> Result<(), SteamcmdError> {
    let output = platform::hidden_command(program)
        .arg("+quit")
        .output()
        .map_err(|error| SteamcmdError::Bootstrap(error.to_string()))?;
    if !output.status.success() {
        return Err(SteamcmdError::Bootstrap(
            String::from_utf8_lossy(&output.stderr).trim().to_owned(),
        ));
    }
    Ok(())
}

fn extract_zip(bytes: &[u8], dest: &Path) -> Result<(), SteamcmdError> {
    let reader = std::io::Cursor::new(bytes);
    let mut archive =
        zip::ZipArchive::new(reader).map_err(|error| SteamcmdError::Extract(error.to_string()))?;
    for index in 0..archive.len() {
        let mut entry =
            archive.by_index(index).map_err(|error| SteamcmdError::Extract(error.to_string()))?;
        let Some(relative) = entry.enclosed_name() else {
            continue;
        };
        let target = dest.join(relative);
        if entry.is_dir() {
            std::fs::create_dir_all(&target)
                .map_err(|source| SteamcmdError::Io { path: target, source })?;
            continue;
        }
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|source| SteamcmdError::Io { path: parent.to_path_buf(), source })?;
        }
        let mut file = std::fs::File::create(&target)
            .map_err(|source| SteamcmdError::Io { path: target.clone(), source })?;
        std::io::copy(&mut entry, &mut file)
            .map_err(|source| SteamcmdError::Io { path: target, source })?;
    }
    Ok(())
}

#[must_use]
pub fn parse_progress(line: &str) -> Option<(u64, u64)> {
    let rest = line.split("progress:").nth(1)?;
    let open = rest.find('(')?;
    let close = rest[open..].find(')')? + open;
    let mut parts = rest[open + 1..close].split('/');
    let done = parts.next()?.trim().parse().ok()?;
    let total = parts.next()?.trim().parse().ok()?;
    Some((done, total))
}

pub fn download_item_with(
    steamcmd: &Path,
    id: &str,
    mods_root: &Path,
    mut progress: impl FnMut(u64, u64),
    cancel: &Arc<AtomicBool>,
    paused: &Arc<AtomicBool>,
    replace_existing: bool,
) -> Result<PathBuf, SteamcmdError> {
    if !crate::model::is_workshop_id(id) {
        return Err(SteamcmdError::Run("invalid id".to_owned()));
    }
    let mut child = platform::hidden_command(steamcmd)
        .args([
            "+login",
            "anonymous",
            "+workshop_download_item",
            crate::steam::APP_ID_STR,
            id,
            "+quit",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| SteamcmdError::Run(error.to_string()))?;
    let stderr = child.stderr.take().map(|stderr| {
        std::thread::spawn(move || {
            let mut text = String::new();
            let _ = BufReader::new(stderr).read_to_string(&mut text);
            text
        })
    });
    let mut text = String::new();
    let mut downloaded = None;
    let pid = child.id().to_string();
    let mut stopped = false;
    if let Some(stdout) = child.stdout.take() {
        for line in BufReader::new(stdout).lines() {
            while paused.load(Ordering::Relaxed) && !cancel.load(Ordering::Relaxed) {
                if !stopped {
                    if let Some(spec) = platform::pause_process(platform::current(), &pid) {
                        let _ = spec.output();
                    }
                    stopped = true;
                }
                std::thread::sleep(Duration::from_millis(120));
            }
            if stopped {
                if let Some(spec) = platform::resume_process(platform::current(), &pid) {
                    let _ = spec.output();
                }
                stopped = false;
            }
            let Ok(line) = line else { break };
            if cancel.load(Ordering::Relaxed) {
                let _ = child.kill();
                let _ = child.wait();
                return Err(SteamcmdError::Cancelled);
            }
            if let Some((done, total)) = parse_progress(&line) {
                progress(done, total);
            }
            if let Some(path) = parse_download_path(&line) {
                downloaded = Some(path);
            }
            text.push_str(&line);
            text.push('\n');
        }
    }
    let status = child.wait().map_err(|error| SteamcmdError::Run(error.to_string()))?;
    if let Some(handle) = stderr
        && let Ok(extra) = handle.join()
    {
        text.push_str(&extra);
    }
    if cancel.load(Ordering::Relaxed) {
        return Err(SteamcmdError::Cancelled);
    }
    if !status.success() || !text.contains("Success. Downloaded item") {
        let tail: String = text.lines().rev().take(6).collect::<Vec<_>>().join(" ");
        return Err(SteamcmdError::Run(tail));
    }

    let source = downloaded
        .or_else(|| {
            steamcmd
                .parent()
                .map(|parent| crate::steam::workshop_item(&parent.join("steamapps"), id))
        })
        .filter(|path| path.is_dir())
        .ok_or_else(|| {
            SteamcmdError::Run(
                "SteamCMD reported success but the item folder is missing".to_owned(),
            )
        })?;
    if cancel.load(Ordering::SeqCst) {
        return Err(SteamcmdError::Cancelled);
    }
    install_local(&source, mods_root, replace_existing, id)
}

fn install_local(
    source: &Path,
    mods_root: &Path,
    replace_existing: bool,
    workshop_id: &str,
) -> Result<PathBuf, SteamcmdError> {
    let mods = source.join("mods");
    let mut candidates: Vec<PathBuf> = Vec::new();
    if mods.is_dir() {
        for entry in std::fs::read_dir(&mods)
            .map_err(|error| SteamcmdError::Io { path: mods.clone(), source: error })?
        {
            let path = entry
                .map_err(|error| SteamcmdError::Io { path: mods.clone(), source: error })?
                .path();
            if path.is_dir() {
                candidates.push(path);
            }
        }
    } else {
        candidates.push(source.to_path_buf());
    }
    if candidates.is_empty() {
        return Err(SteamcmdError::Run("the Workshop item contains no mod folder".to_owned()));
    }
    std::fs::create_dir_all(mods_root)
        .map_err(|source| SteamcmdError::Io { path: mods_root.to_path_buf(), source })?;
    let mut installed = None;
    for from in candidates {
        let Some(name) = from.file_name() else {
            continue;
        };
        let target = mods_root.join(name);
        if target.is_dir() && !replace_existing {
            write_marker(&target, workshop_id);
            installed.get_or_insert(target);
            continue;
        }
        replace_mod_dir(&from, &target)?;
        write_marker(&target, workshop_id);
        installed.get_or_insert(target);
    }
    installed
        .ok_or_else(|| SteamcmdError::Run("the Workshop item contains no mod folder".to_owned()))
}

fn write_marker(dir: &Path, workshop_id: &str) {
    let _ = std::fs::write(dir.join(".knox-workshop-id"), format!("{workshop_id}\n"));
}

fn parse_download_path(line: &str) -> Option<PathBuf> {
    if !line.contains("Success. Downloaded item") {
        return None;
    }
    let start = line.find("to \"")? + 4;
    let end = line[start..].rfind('"')?;
    Some(PathBuf::from(&line[start..start + end]))
}

#[must_use]
pub fn steam_manages(library: &Path, id: &str) -> bool {
    let acf = crate::steam::appworkshop_acf(&library.join("steamapps"));
    std::fs::read_to_string(acf).map(|text| text.contains(&format!("\"{id}\""))).unwrap_or(false)
}

pub fn remove_item(library: &Path, id: &str) -> Result<(), SteamcmdError> {
    if !crate::model::is_workshop_id(id) {
        return Err(SteamcmdError::Run("invalid id".to_owned()));
    }
    if steam_manages(library, id) {
        return Err(SteamcmdError::SteamManaged);
    }
    let root = crate::steam::workshop_content(&library.join("steamapps"));
    let target = root.join(id);
    if !target.starts_with(&root) {
        return Err(SteamcmdError::Run("path is outside the Workshop folder".to_owned()));
    }
    if target.is_dir() {
        std::fs::remove_dir_all(&target)
            .map_err(|source| SteamcmdError::Io { path: target, source })?;
    }
    Ok(())
}

fn replace_mod_dir(source: &Path, target: &Path) -> Result<(), SteamcmdError> {
    let partial = target.with_extension("knox-partial");
    let backup = target.with_extension("knox-old");
    let _ = std::fs::remove_dir_all(&partial);
    let _ = std::fs::remove_dir_all(&backup);
    if let Err(error) = copy_dir(source, &partial) {
        let _ = std::fs::remove_dir_all(&partial);
        return Err(error);
    }
    if target.exists() {
        std::fs::rename(target, &backup)
            .map_err(|error| SteamcmdError::Io { path: target.to_path_buf(), source: error })?;
    }
    if let Err(error) = std::fs::rename(&partial, target) {
        let _ = std::fs::rename(&backup, target);
        let _ = std::fs::remove_dir_all(&partial);
        return Err(SteamcmdError::Io { path: target.to_path_buf(), source: error });
    }
    let _ = std::fs::remove_dir_all(&backup);
    Ok(())
}

fn copy_dir(source: &Path, target: &Path) -> Result<(), SteamcmdError> {
    std::fs::create_dir_all(target)
        .map_err(|source| SteamcmdError::Io { path: target.to_path_buf(), source })?;
    let entries = std::fs::read_dir(source)
        .map_err(|error| SteamcmdError::Io { path: source.to_path_buf(), source: error })?;
    for entry in entries.filter_map(Result::ok) {
        let from = entry.path();
        let to = target.join(entry.file_name());
        let metadata = std::fs::symlink_metadata(&from)
            .map_err(|source| SteamcmdError::Io { path: from.clone(), source })?;
        if metadata.file_type().is_symlink() {
            return Err(SteamcmdError::Run("the Workshop item contains a symlink".to_owned()));
        }
        if metadata.is_dir() {
            copy_dir(&from, &to)?;
        } else if metadata.is_file() {
            std::fs::copy(&from, &to).map_err(|source| SteamcmdError::Io { path: to, source })?;
        }
    }
    Ok(())
}
