use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};

use crate::model::{Install, Platform};

#[must_use]
pub fn helper() -> Option<PathBuf> {
    let directory = std::env::current_exe().ok()?.parent()?.to_path_buf();
    let name = if cfg!(windows) { "knox-steam.exe" } else { "knox-steam" };
    let path = directory.join(name);
    path.is_file().then_some(path)
}

#[must_use]
pub fn available() -> bool {
    helper().is_some()
}

#[must_use]
pub fn running() -> bool {
    #[cfg(target_os = "linux")]
    {
        let Some(home) = crate::model::home_dir() else {
            return false;
        };
        let pid_files = [
            home.join(".steam/steam.pid"),
            home.join(".steam/root/steam.pid"),
            home.join(".local/share/Steam/steam.pid"),
            home.join(".var/app/com.valvesoftware.Steam/.steam/steam.pid"),
        ];
        pid_files.into_iter().any(|path| {
            std::fs::read_to_string(path)
                .ok()
                .and_then(|text| text.trim().parse::<u32>().ok())
                .is_some_and(|pid| Path::new("/proc").join(pid.to_string()).exists())
        })
    }
    #[cfg(target_os = "windows")]
    {
        crate::platform::hidden_command("tasklist")
            .args(["/FI", "IMAGENAME eq steam.exe", "/NH"])
            .output()
            .is_ok_and(|output| {
                String::from_utf8_lossy(&output.stdout).to_ascii_lowercase().contains("steam.exe")
            })
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        false
    }
}

#[must_use]
pub fn native_lib_dir(install: &Install) -> Option<PathBuf> {
    let candidates = match install.platform {
        Platform::Linux => vec![
            install.game_dir.join("natives/libsteam_api.so"),
            install.game_dir.join("projectzomboid/natives/libsteam_api.so"),
        ],
        Platform::Windows => vec![
            install.game_dir.join("steam_api64.dll"),
            install.game_dir.join("natives/steam_api64.dll"),
            install.game_dir.join("projectzomboid/steam_api64.dll"),
        ],
    };
    candidates
        .into_iter()
        .find(|path| path.is_file())
        .and_then(|path| path.parent().map(PathBuf::from))
}

fn apply_library_path(command: &mut Command, lib_dir: Option<&std::path::Path>) {
    let Some(dir) = lib_dir else {
        return;
    };
    let key = if cfg!(windows) { "PATH" } else { "LD_LIBRARY_PATH" };
    let current = std::env::var_os(key).unwrap_or_default();
    let mut paths = vec![dir.to_path_buf()];
    paths.extend(std::env::split_paths(&current));
    if let Ok(joined) = std::env::join_paths(paths) {
        command.env(key, joined);
    }
}

pub fn install(
    id: &str,
    lib_dir: Option<&Path>,
    cancel_path: Option<&Path>,
    cancel: &AtomicBool,
    mut progress: impl FnMut(u64, u64),
) -> Result<PathBuf, String> {
    let helper = helper().ok_or_else(|| "Steam helper is not installed".to_owned())?;
    let mut command = crate::platform::hidden_command(helper);
    command.arg("install").arg(id);
    if let Some(path) = cancel_path {
        command.arg(path);
    }
    command.stdout(Stdio::piped()).stderr(Stdio::null());
    apply_library_path(&mut command, lib_dir);
    let mut child =
        command.spawn().map_err(|error| format!("Cannot start the Steam helper: {error}"))?;
    let stdout = child.stdout.take().ok_or_else(|| "Steam helper produced no output".to_owned())?;
    for line in BufReader::new(stdout).lines() {
        if cancel.load(Ordering::SeqCst) && cancel_path.is_none() {
            let _ = child.kill();
            let _ = child.wait();
            return Err("cancelled".to_owned());
        }
        let Ok(line) = line else { break };
        let Ok(value) = serde_json::from_str::<serde_json::Value>(&line) else {
            continue;
        };
        match value["phase"].as_str().unwrap_or_default() {
            "downloading" => {
                progress(value["done"].as_u64().unwrap_or(0), value["total"].as_u64().unwrap_or(0))
            }
            "installed" => {
                let path = value["path"].as_str().unwrap_or_default().to_owned();
                let _ = child.wait();
                return Ok(PathBuf::from(path));
            }
            "cancelled" => {
                let _ = child.wait();
                return Err("cancelled".to_owned());
            }
            "error" => {
                let message = value["message"]
                    .as_str()
                    .unwrap_or("Steam could not install the item")
                    .to_owned();
                let _ = child.wait();
                return Err(message);
            }
            _ => {}
        }
    }
    let status = child.wait().map_err(|error| format!("Steam helper failed: {error}"))?;
    Err(format!("Steam helper exited with {status}"))
}

pub fn uninstall(
    id: &str,
    lib_dir: Option<&std::path::Path>,
    cancel: &AtomicBool,
) -> Result<(), String> {
    let helper = helper().ok_or_else(|| "Steam helper is not installed".to_owned())?;
    let mut command = crate::platform::hidden_command(helper);
    command.arg("uninstall").arg(id).stdout(Stdio::piped()).stderr(Stdio::null());
    apply_library_path(&mut command, lib_dir);
    let mut child =
        command.spawn().map_err(|error| format!("Cannot start the Steam helper: {error}"))?;
    let stdout = child.stdout.take().ok_or_else(|| "Steam helper produced no output".to_owned())?;
    for line in BufReader::new(stdout).lines() {
        if cancel.load(Ordering::SeqCst) {
            let _ = child.kill();
            let _ = child.wait();
            return Err("cancelled".to_owned());
        }
        let Ok(line) = line else { break };
        let Ok(value) = serde_json::from_str::<serde_json::Value>(&line) else {
            continue;
        };
        match value["phase"].as_str().unwrap_or_default() {
            "removed" => {
                let _ = child.wait();
                return Ok(());
            }
            "error" => {
                let message = value["message"]
                    .as_str()
                    .unwrap_or("Steam could not remove the item")
                    .to_owned();
                let _ = child.wait();
                return Err(message);
            }
            _ => {}
        }
    }
    let status = child.wait().map_err(|error| format!("Steam helper failed: {error}"))?;
    Err(format!("Steam helper exited with {status}"))
}
