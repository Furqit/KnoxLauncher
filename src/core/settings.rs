use std::io;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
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
    #[serde(default = "keep_loaders_default")]
    pub keep_loaders_updated: bool,
}

fn keep_loaders_default() -> bool {
    true
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            game_dir: None,
            cache_dir: None,
            steamcmd: None,
            jvm_heap: None,
            launch_args: None,
            debug: false,
            setup_done: false,
            minimize_on_launch: false,
            keep_loaders_updated: true,
        }
    }
}

impl Settings {
    #[must_use]
    pub fn load() -> (Self, Option<String>) {
        config_path().map_or_else(|| (Self::default(), None), |path| read_settings(&path))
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
    pub fn has_path_overrides(&self) -> bool {
        self.game_dir.is_some() || self.cache_dir.is_some()
    }
}

fn read_settings(path: &Path) -> (Settings, Option<String>) {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return (Settings::default(), None);
        }
        Err(error) => {
            return (
                Settings::default(),
                Some(format!("Could not read {}: {error}", path.display())),
            );
        }
    };
    match serde_json::from_str(&text) {
        Ok(settings) => (settings, None),
        Err(error) => {
            let note = format!("{} is damaged ({error})", path.display());
            (Settings::default(), Some(crate::store::keep_backup(path, "corrupt", note)))
        }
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
