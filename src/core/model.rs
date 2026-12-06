use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Platform {
    Windows,
    Linux,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum LoaderKind {
    Vanilla,
    ZombieBuddy,
    Avrix,
    Leaf,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum InstallSource {
    Steam { library: PathBuf },
    Gog,
    Manual,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Install {
    pub game_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub platform: Platform,
    pub source: InstallSource,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum TargetKind {
    Save { mode: String, name: String },
    NewGame,
    Server { name: String },
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Target {
    pub path: PathBuf,
    pub kind: TargetKind,
    pub inherits_default: bool,
}

pub fn home_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    let key = "USERPROFILE";
    #[cfg(not(windows))]
    let key = "HOME";

    std::env::var_os(key).map(PathBuf::from)
}

pub fn cache_dir_for(home: &std::path::Path) -> PathBuf {
    home.join("Zomboid")
}

pub fn default_cache_dir() -> Option<PathBuf> {
    home_dir().map(|home| cache_dir_for(&home))
}

#[must_use]
pub fn is_workshop_id(id: &str) -> bool {
    !id.is_empty() && id.bytes().all(|byte| byte.is_ascii_digit())
}
