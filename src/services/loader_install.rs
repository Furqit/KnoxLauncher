use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

pub const LEAF_PROXY_NATIVE_REPO: &str = "LeafPZ/leaf-loader-proxy-native";
const LEAF_PROXY_API: &str =
    "https://maven.aoqia.dev/api/maven/latest/version/releases/dev/aoqia/leaf/loader-proxy";
const MAX_DOWNLOAD: u64 = 64 * 1024 * 1024;
const MAX_API_BYTES: u64 = 64 * 1024;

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
    #[error("the Leaf native download is not a dll")]
    NotADll,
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
    let version = latest_proxy_version()?;
    let name = format!("loader-proxy-{version}.jar");
    let bytes = download(&proxy_url(&version), &mut progress, cancel)?;
    if !is_jar(&bytes) {
        return Err(LoaderInstallError::NotAJar);
    }
    backup_existing(game_dir)
        .map_err(|source| LoaderInstallError::Io { path: game_dir.join(".leaf/backup"), source })?;
    let destination = game_dir.join(".leaf").join("lib").join(&name);
    crate::store::atomic_write(&destination, &bytes)
        .map_err(|source| LoaderInstallError::Io { path: destination.clone(), source })?;
    if let Some(lib) = destination.parent() {
        clear_old(lib, "loader-proxy", ".jar", &name);
    }
    if crate::loaders::leaf_proxy(game_dir).is_none() {
        restore_existing(game_dir);
        return Err(LoaderInstallError::Download(
            "the Leaf proxy was not detected after writing".to_owned(),
        ));
    }
    #[cfg(windows)]
    if let Err(error) = install_native(game_dir, &mut progress, cancel) {
        restore_existing(game_dir);
        return Err(error);
    }
    Ok(destination)
}

fn restore_existing(game_dir: &Path) {
    let backup = game_dir.join(".leaf").join("backup");
    let lib = game_dir.join(".leaf").join("lib");
    let Ok(entries) = std::fs::read_dir(&backup) else {
        return;
    };
    let _ = std::fs::create_dir_all(&lib);
    let mut restored = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name();
        if std::fs::copy(entry.path(), lib.join(&name)).is_ok() {
            restored.push(name);
        }
    }
    if let Ok(entries) = std::fs::read_dir(&lib) {
        for entry in entries.flatten() {
            let name = entry.file_name();
            let text = name.to_string_lossy();
            let ours = (text.starts_with("loader-proxy") && text.ends_with(".jar"))
                || (text.starts_with("native-") && text.ends_with(".dll"));
            if ours && !restored.iter().any(|kept| kept == &name) {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
}

fn backup_existing(game_dir: &Path) -> std::io::Result<()> {
    let backup = game_dir.join(".leaf").join("backup");
    if backup.exists() {
        std::fs::remove_dir_all(&backup)?;
    }
    std::fs::create_dir_all(&backup)?;
    if let Some(proxy) = crate::loaders::leaf_proxy(game_dir)
        && let Some(name) = proxy.file_name()
    {
        std::fs::copy(&proxy, backup.join(name))?;
    }
    #[cfg(windows)]
    if let Ok(entries) = std::fs::read_dir(game_dir.join(".leaf").join("lib")) {
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name.starts_with("native-") && name.ends_with(".dll") {
                std::fs::copy(entry.path(), backup.join(name.as_ref()))?;
            }
        }
    }
    Ok(())
}

#[cfg(windows)]
fn install_native(
    game_dir: &Path,
    progress: &mut dyn FnMut(u64, u64),
    cancel: &AtomicBool,
) -> Result<(), LoaderInstallError> {
    let tag = latest_github_tag(LEAF_PROXY_NATIVE_REPO)?;
    let name = native_name(&tag);
    let bytes = download(&native_url(&tag), progress, cancel)?;
    if !is_dll(&bytes) {
        return Err(LoaderInstallError::NotADll);
    }
    let destination = game_dir.join(".leaf").join("lib").join(&name);
    crate::store::atomic_write(&destination, &bytes)
        .map_err(|source| LoaderInstallError::Io { path: destination.clone(), source })?;
    if let Some(lib) = destination.parent() {
        clear_old(lib, "native-", ".dll", &name);
    }
    Ok(())
}

fn clear_old(dir: &Path, prefix: &str, suffix: &str, keep: &str) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with(prefix) && name.ends_with(suffix) && name != keep {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

pub(crate) fn latest_proxy_version() -> Result<String, LoaderInstallError> {
    let response = ureq::get(LEAF_PROXY_API)
        .config()
        .https_only(true)
        .max_redirects(5)
        .timeout_global(Some(Duration::from_secs(20)))
        .build()
        .call()
        .map_err(|error| LoaderInstallError::Download(error.to_string()))?;
    let text = response
        .into_body()
        .with_config()
        .limit(MAX_API_BYTES)
        .read_to_string()
        .map_err(|error| LoaderInstallError::Download(error.to_string()))?;
    let value: serde_json::Value = serde_json::from_str(&text)
        .map_err(|error| LoaderInstallError::Download(error.to_string()))?;
    value
        .get("version")
        .and_then(serde_json::Value::as_str)
        .filter(|version| !version.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| {
            LoaderInstallError::Download("the Leaf proxy API returned no version".to_owned())
        })
}

#[cfg(windows)]
pub(crate) fn latest_native_tag() -> Result<String, LoaderInstallError> {
    latest_github_tag(LEAF_PROXY_NATIVE_REPO)
}

#[cfg(windows)]
fn latest_github_tag(repo: &str) -> Result<String, LoaderInstallError> {
    let url = format!("https://github.com/{repo}/releases/latest");
    let response = ureq::get(&url)
        .config()
        .https_only(true)
        .max_redirects(0)
        .timeout_global(Some(Duration::from_secs(20)))
        .build()
        .call()
        .map_err(|error| LoaderInstallError::Download(error.to_string()))?;
    let location =
        response.headers().get("location").and_then(|value| value.to_str().ok()).ok_or_else(
            || LoaderInstallError::Download("the Leaf native release has no tag".to_owned()),
        )?;
    let tag = location.trim_end_matches('/').rsplit('/').next().unwrap_or_default();
    if !tag.starts_with('v') || tag.len() < 2 {
        return Err(LoaderInstallError::Download(format!("unexpected Leaf native tag {tag:?}")));
    }
    Ok(tag.to_owned())
}

fn proxy_url(version: &str) -> String {
    format!(
        "https://maven.aoqia.dev/releases/dev/aoqia/leaf/loader-proxy/{version}/loader-proxy-{version}.jar"
    )
}

#[cfg(any(windows, test))]
#[allow(dead_code)]
fn native_name(tag: &str) -> String {
    format!("native-{}.dll", tag.strip_prefix('v').unwrap_or(tag))
}

#[cfg(any(windows, test))]
#[allow(dead_code)]
fn native_url(tag: &str) -> String {
    format!(
        "https://github.com/{LEAF_PROXY_NATIVE_REPO}/releases/download/{tag}/{}",
        native_name(tag)
    )
}

fn download(
    url: &str,
    progress: &mut dyn FnMut(u64, u64),
    cancel: &AtomicBool,
) -> Result<Vec<u8>, LoaderInstallError> {
    let response = ureq::get(url)
        .config()
        .https_only(true)
        .max_redirects(5)
        .timeout_global(Some(Duration::from_secs(120)))
        .build()
        .call()
        .map_err(|error| LoaderInstallError::Download(error.to_string()))?;
    let total = response.body().content_length().unwrap_or(0);
    if total > MAX_DOWNLOAD {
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
        if bytes.len() as u64 > MAX_DOWNLOAD {
            return Err(LoaderInstallError::TooLarge);
        }
        progress(bytes.len() as u64, total);
    }
    Ok(bytes)
}

#[must_use]
pub fn is_jar(bytes: &[u8]) -> bool {
    bytes.starts_with(b"PK\x03\x04") || bytes.starts_with(b"PK\x05\x06")
}

#[cfg(any(windows, test))]
#[allow(dead_code)]
fn is_dll(bytes: &[u8]) -> bool {
    bytes.starts_with(b"MZ")
}
