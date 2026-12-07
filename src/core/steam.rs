use std::path::{Path, PathBuf};

use crate::model::Platform;

pub const APP_ID: u32 = 108_600;
pub const APP_ID_STR: &str = "108600";

#[must_use]
pub fn default_roots(home: &Path, platform: Platform) -> Vec<PathBuf> {
    match platform {
        Platform::Windows => vec![
            PathBuf::from(r"C:\Program Files (x86)\Steam"),
            PathBuf::from(r"C:\Program Files\Steam"),
        ],
        Platform::Linux => {
            let mut roots = vec![PathBuf::from("/opt/steam"), PathBuf::from("/steam")];
            if !home.as_os_str().is_empty() {
                roots.extend([
                    home.join(".steam/steam"),
                    home.join(".steam/root"),
                    home.join(".local/share/Steam"),
                    home.join(".var/app/com.valvesoftware.Steam/.local/share/Steam"),
                    home.join("Steam"),
                ]);
            }
            roots
        }
    }
}

#[cfg(windows)]
#[must_use]
pub fn windows_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    for (key, name) in [
        (r"HKCU\Software\Valve\Steam", "SteamPath"),
        (r"HKLM\SOFTWARE\WOW6432Node\Valve\Steam", "InstallPath"),
        (r"HKLM\SOFTWARE\Valve\Steam", "InstallPath"),
    ] {
        if let Some(path) = registry_path(key, name) {
            roots.push(path);
        }
    }
    for key in ["ProgramFiles(x86)", "ProgramFiles", "ProgramW6432"] {
        if let Ok(dir) = std::env::var(key) {
            roots.push(PathBuf::from(dir).join("Steam"));
        }
    }
    roots
}

#[cfg(windows)]
fn registry_path(key: &str, name: &str) -> Option<PathBuf> {
    let output =
        std::process::Command::new("reg").args(["query", key, "/v", name]).output().ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    text.lines().find_map(|line| {
        let (_, value) = line.split_once("REG_SZ")?;
        let value = value.trim();
        (!value.is_empty()).then(|| PathBuf::from(value))
    })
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
pub fn workshop_content(steamapps: &Path) -> PathBuf {
    steamapps.join("workshop").join("content").join(APP_ID_STR)
}

#[must_use]
pub fn workshop_item(steamapps: &Path, id: &str) -> PathBuf {
    workshop_content(steamapps).join(id)
}

#[must_use]
pub fn appworkshop_acf(steamapps: &Path) -> PathBuf {
    steamapps.join("workshop").join(format!("appworkshop_{APP_ID_STR}.acf"))
}
