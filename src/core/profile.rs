use std::path::{Path, PathBuf};

use crate::model::LoaderKind;

pub const SCHEMA: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct JarHash {
    pub path: PathBuf,
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Profile {
    pub schema: u32,
    pub id: String,
    pub name: String,
    pub target: PathBuf,
    pub loader: LoaderKind,
    pub loader_version: Option<String>,
    pub jars: Vec<JarHash>,
}

#[derive(Debug, thiserror::Error)]
pub enum ProfileError {
    #[error("cannot read {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("invalid profile {path}: {source}")]
    Json {
        path: PathBuf,
        #[source]
        source: serde_json::Error,
    },
    #[error("profile schema {found} is newer than supported {supported}")]
    NewerSchema { found: u32, supported: u32 },
}

pub fn load(path: &Path) -> Result<Profile, ProfileError> {
    let bytes = std::fs::read(path)
        .map_err(|source| ProfileError::Io { path: path.to_path_buf(), source })?;
    let profile: Profile = serde_json::from_slice(&bytes)
        .map_err(|source| ProfileError::Json { path: path.to_path_buf(), source })?;
    if profile.schema > SCHEMA {
        return Err(ProfileError::NewerSchema { found: profile.schema, supported: SCHEMA });
    }
    Ok(profile)
}

pub fn save(path: &Path, profile: &Profile) -> Result<(), ProfileError> {
    let bytes = serde_json::to_string_pretty(profile)
        .map_err(|source| ProfileError::Json { path: path.to_path_buf(), source })?;
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)
            .map_err(|source| ProfileError::Io { path: path.to_path_buf(), source })?;
    }
    std::fs::write(path, bytes)
        .map_err(|source| ProfileError::Io { path: path.to_path_buf(), source })
}
