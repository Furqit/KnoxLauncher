use std::io;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Settings {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub game_dir: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_dir: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub steamcmd: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub jvm_heap: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub launch_args: Option<String>,
    pub debug: bool,
    pub setup_done: bool,
    pub minimize_on_launch: bool,
}

impl Settings {
    #[must_use]
    pub fn load() -> Self {
        let Some(path) = config_path() else {
            return Self::default();
        };
        let Ok(text) = std::fs::read_to_string(&path) else {
            return Self::default();
        };
        match serde_json::from_str(&text) {
            Ok(settings) => settings,
            Err(_) => {
                let backup = path.with_extension("json.corrupt");
                let _ = std::fs::rename(&path, backup);
                Self::default()
            }
        }
    }

    pub fn save(&self) -> io::Result<()> {
        let Some(path) = config_path() else {
            return Err(io::Error::other("no config directory"));
        };
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let text = serde_json::to_string_pretty(self).map_err(io::Error::other)?;
        crate::store::atomic_write(&path, text.as_bytes())
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.game_dir.is_none()
            && self.cache_dir.is_none()
            && self.steamcmd.is_none()
            && self.jvm_heap.is_none()
            && self.launch_args.is_none()
            && !self.debug
            && !self.setup_done
            && !self.minimize_on_launch
    }
}

#[must_use]
pub fn config_dir() -> Option<PathBuf> {
    let home = crate::model::home_dir();
    let xdg = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from);
    let appdata = std::env::var_os("APPDATA").map(PathBuf::from);
    crate::platform::config_dir(
        crate::platform::current(),
        home.as_deref(),
        xdg.as_deref(),
        appdata.as_deref(),
    )
}

#[must_use]
pub fn config_path() -> Option<PathBuf> {
    config_dir().map(|dir| dir.join("config.json"))
}

#[must_use]
pub fn resolve_dir(value: &Path) -> PathBuf {
    let expanded = if let Ok(rest) = value.strip_prefix("~/") {
        crate::model::home_dir().map_or_else(|| value.to_path_buf(), |home| home.join(rest))
    } else {
        value.to_path_buf()
    };
    std::fs::canonicalize(&expanded).unwrap_or(expanded)
}
