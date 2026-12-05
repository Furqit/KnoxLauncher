use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

pub const LEAF_PROXY_URL: &str =
    "https://github.com/LeafPZ/leaf-loader-proxy/releases/download/v1.0.0/loader-proxy-1.0.0.jar";
pub const LEAF_PROXY_NAME: &str = "loader-proxy-1.0.0.jar";

const MAX_PROXY: u64 = 64 * 1024 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum LoaderInstallError {
    #[error("the Leaf proxy download was cancelled")]
    Cancelled,
    #[error("the Leaf proxy download failed: {0}")]
    Download(String),
    #[error("the Leaf proxy is too large")]
    TooLarge,
    #[error("the Leaf proxy download is not a jar")]
    NotAJar,
    #[error("cannot write {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
}

pub fn install_leaf_proxy(
    game_dir: &Path,
    mut progress: impl FnMut(u64, u64),
    cancel: &AtomicBool,
) -> Result<PathBuf, LoaderInstallError> {
    if let Some(existing) = crate::loaders::leaf_proxy(game_dir) {
        return Ok(existing);
    }
    let response = ureq::get(LEAF_PROXY_URL)
        .config()
        .https_only(true)
        .max_redirects(3)
        .timeout_global(Some(Duration::from_secs(120)))
        .build()
        .call()
        .map_err(|error| LoaderInstallError::Download(error.to_string()))?;
    let total = response.body().content_length().unwrap_or(0);
    if total > MAX_PROXY {
        return Err(LoaderInstallError::TooLarge);
    }
    let mut reader = response.into_body().into_reader();
    let mut bytes = Vec::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        if cancel.load(Ordering::SeqCst) {
            return Err(LoaderInstallError::Cancelled);
        }
        let read = reader
            .read(&mut buffer)
            .map_err(|error| LoaderInstallError::Download(error.to_string()))?;
        if read == 0 {
            break;
        }
        bytes.extend_from_slice(&buffer[..read]);
        if bytes.len() as u64 > MAX_PROXY {
            return Err(LoaderInstallError::TooLarge);
        }
        progress(bytes.len() as u64, total);
    }
    if !is_jar(&bytes) {
        return Err(LoaderInstallError::NotAJar);
    }
    let destination = game_dir.join(".leaf/lib").join(LEAF_PROXY_NAME);
    crate::store::atomic_write(&destination, &bytes)
        .map_err(|source| LoaderInstallError::Io { path: destination.clone(), source })?;
    Ok(destination)
}

#[must_use]
pub fn is_jar(bytes: &[u8]) -> bool {
    bytes.starts_with(b"PK\x03\x04") || bytes.starts_with(b"PK\x05\x06")
}
