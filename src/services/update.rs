use std::fs;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use ed25519_dalek::{Signature, VerifyingKey};
use thiserror::Error;

pub const PUBLIC_KEY_HEX: &str = "cf3440044d876148a5e78af94e448a630b28dc6e0184eaa990899ba422c60531";
const FALLBACK_REPO: &str = "Furqit/KnoxLauncher";
const HELPER_FLAG: &str = "--knox-update-apply";
const MAX_MANIFEST_BYTES: u64 = 64 * 1024;
const MAX_UPDATE_LOG: u64 = 256 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateManifest {
    pub version: String,
    pub kind: String,
    pub url: String,
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedUpdate {
    pub manifest: UpdateManifest,
    pub current: String,
}

#[derive(Debug, Error)]
pub enum UpdateError {
    #[error("invalid update signature: {message}")]
    Signature { message: String },
    #[error("cannot parse update manifest: {source}")]
    Json {
        #[source]
        source: serde_json::Error,
    },
    #[error("invalid update manifest: {message}")]
    Schema { message: String },
    #[error("cannot access {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("hash mismatch: expected {expected}, found {actual}")]
    HashMismatch { expected: String, actual: String },
    #[error("version {version} is not newer than {current}")]
    NotNewer { current: String, version: String },
    #[error("download failed: {message}")]
    Download { message: String },
    #[error("update install failed: {message}")]
    Install { message: String },
    #[error("update artifact kind {found} does not match {expected}")]
    KindMismatch { expected: String, found: String },
    #[error("insecure update URL: {0}")]
    InsecureUrl(String),
    #[error("the update artifact has no safe file name")]
    InvalidArtifactName,
    #[error("the update request is not owned by this user")]
    UntrustedRequest,
}

pub fn verify_manifest(
    bytes: &[u8],
    signature_hex: &str,
    public_key_hex: &str,
) -> Result<UpdateManifest, UpdateError> {
    let key_bytes: [u8; 32] = hex::decode(public_key_hex)
        .map_err(|source| UpdateError::Signature {
            message: format!("invalid public key hex: {source}"),
        })?
        .try_into()
        .map_err(|_| UpdateError::Signature {
            message: "public key must be 32 bytes".to_owned(),
        })?;
    let key = VerifyingKey::from_bytes(&key_bytes).map_err(|source| UpdateError::Signature {
        message: format!("invalid public key: {source}"),
    })?;

    let signature_bytes: [u8; 64] = hex::decode(signature_hex)
        .map_err(|source| UpdateError::Signature {
            message: format!("invalid signature hex: {source}"),
        })?
        .try_into()
        .map_err(|_| UpdateError::Signature { message: "signature must be 64 bytes".to_owned() })?;
    let signature = Signature::from_bytes(&signature_bytes);
    key.verify_strict(bytes, &signature).map_err(|source| UpdateError::Signature {
        message: format!("verification failed: {source}"),
    })?;

    serde_json::from_slice(bytes).map_err(|source| UpdateError::Json { source })
}

#[must_use]
pub fn is_newer(current: &str, candidate: &str) -> bool {
    let mut current_parts = current.split('.').take(3).map(numeric_prefix);
    let mut candidate_parts = candidate.split('.').take(3).map(numeric_prefix);
    for _ in 0..3 {
        let current_part = current_parts.next().unwrap_or(0);
        let candidate_part = candidate_parts.next().unwrap_or(0);
        if candidate_part != current_part {
            return candidate_part > current_part;
        }
    }
    false
}

fn numeric_prefix(part: &str) -> u64 {
    part.bytes()
        .take_while(u8::is_ascii_digit)
        .fold(0u64, |value, digit| value.saturating_mul(10).saturating_add(u64::from(digit - b'0')))
}

pub fn check(
    bytes: &[u8],
    signature_hex: &str,
    public_key_hex: &str,
    current: &str,
) -> Result<VerifiedUpdate, UpdateError> {
    let manifest = verify_manifest(bytes, signature_hex, public_key_hex)?;
    if !is_newer(current, &manifest.version) {
        return Err(UpdateError::NotNewer {
            current: current.to_owned(),
            version: manifest.version,
        });
    }
    Ok(VerifiedUpdate { manifest, current: current.to_owned() })
}

pub fn apply(
    current_exe: &Path,
    downloaded: &Path,
    backup_dir: &Path,
) -> Result<PathBuf, UpdateError> {
    let name = current_exe.file_name().ok_or_else(|| UpdateError::Io {
        path: current_exe.to_path_buf(),
        source: io::Error::new(io::ErrorKind::InvalidInput, "executable has no file name"),
    })?;
    let directory = match current_exe.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    };
    let mut staged_name = name.to_os_string();
    staged_name.push(".new");
    let mut backup_name = name.to_os_string();
    backup_name.push("-backup");
    let staged = directory.join(staged_name);
    let backup = backup_dir.join(backup_name);

    fs::create_dir_all(backup_dir)
        .map_err(|source| UpdateError::Io { path: backup_dir.to_path_buf(), source })?;

    let result = swap_in(current_exe, downloaded, &staged, &backup);
    if result.is_err() {
        restore(current_exe, &staged, &backup);
    }
    result.map(|()| backup)
}

fn swap_in(
    current_exe: &Path,
    downloaded: &Path,
    staged: &Path,
    backup: &Path,
) -> Result<(), UpdateError> {
    fs::copy(downloaded, staged)
        .map_err(|source| UpdateError::Io { path: staged.to_path_buf(), source })?;
    make_executable(staged)
        .map_err(|source| UpdateError::Io { path: staged.to_path_buf(), source })?;
    move_file(current_exe, backup)
        .map_err(|source| UpdateError::Io { path: current_exe.to_path_buf(), source })?;
    if let Err(source) = fs::rename(staged, current_exe) {
        let _ = move_file(backup, current_exe);
        return Err(UpdateError::Io { path: current_exe.to_path_buf(), source });
    }
    Ok(())
}

fn move_file(from: &Path, to: &Path) -> io::Result<()> {
    if fs::rename(from, to).is_ok() {
        return Ok(());
    }
    fs::copy(from, to)?;
    if let Err(error) = fs::remove_file(from) {
        let _ = fs::remove_file(to);
        return Err(error);
    }
    Ok(())
}

fn restore(current_exe: &Path, staged: &Path, backup: &Path) {
    let _ = fs::remove_file(staged);
    if !current_exe.exists() && backup.is_file() {
        let _ = move_file(backup, current_exe);
    }
}

#[cfg(unix)]
fn make_executable(path: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt as _;
    let mode = fs::metadata(path)?.permissions().mode();
    fs::set_permissions(path, fs::Permissions::from_mode(mode | 0o111))
}

#[cfg(not(unix))]
fn make_executable(_path: &Path) -> io::Result<()> {
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssetKind {
    AppImage,
    Deb,
    Rpm,
    Pacman,
    Windows,
    Unknown,
}

impl AssetKind {
    #[must_use]
    pub fn slug(self) -> &'static str {
        match self {
            Self::AppImage => "linux-appimage",
            Self::Deb => "linux-deb",
            Self::Rpm => "linux-rpm",
            Self::Pacman => "linux-pacman",
            Self::Windows => "windows",
            Self::Unknown => "unsupported",
        }
    }

    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "linux-appimage" => Some(Self::AppImage),
            "linux-deb" => Some(Self::Deb),
            "linux-rpm" => Some(Self::Rpm),
            "linux-pacman" => Some(Self::Pacman),
            "windows" => Some(Self::Windows),
            _ => None,
        }
    }

    #[must_use]
    pub fn current() -> Self {
        #[cfg(windows)]
        {
            Self::Windows
        }
        #[cfg(not(windows))]
        {
            if std::env::var_os("APPIMAGE").is_some() {
                return Self::AppImage;
            }
            let (id, like) = os_release();
            let family =
                |name: &str| id == name || like.split_whitespace().any(|part| part == name);
            if family("arch") {
                return Self::Pacman;
            }
            if family("debian") || family("ubuntu") {
                return Self::Deb;
            }
            if family("fedora")
                || family("rhel")
                || family("centos")
                || family("rocky")
                || family("almalinux")
                || family("opensuse")
                || family("opensuse-leap")
                || family("opensuse-tumbleweed")
                || family("suse")
            {
                return Self::Rpm;
            }
            Self::Unknown
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AvailableUpdate {
    pub manifest: UpdateManifest,
    pub manifest_json: String,
    pub signature: String,
    pub kind: AssetKind,
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
struct UpdateRequest {
    manifest: String,
    signature: String,
    artifact: String,
}

#[must_use]
#[cfg(not(windows))]
fn os_release() -> (String, String) {
    let text = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
    let field = |key: &str| {
        text.lines()
            .find_map(|line| line.strip_prefix(&format!("{key}=")))
            .unwrap_or_default()
            .trim_matches('"')
            .to_ascii_lowercase()
    };
    (field("ID"), field("ID_LIKE"))
}

#[must_use]
pub fn manifest_url(kind: AssetKind) -> String {
    let repo = option_env!("KNOX_UPDATE_REPO").unwrap_or(FALLBACK_REPO);
    format!("https://github.com/{repo}/releases/latest/download/latest-{}.json", kind.slug())
}

fn validate_update_url(url: &str) -> Result<(), UpdateError> {
    if url.starts_with("https://") {
        return Ok(());
    }
    if cfg!(debug_assertions)
        && (url.starts_with("http://127.0.0.1") || url.starts_with("http://localhost"))
    {
        return Ok(());
    }
    Err(UpdateError::InsecureUrl(url.to_owned()))
}

fn update_dir() -> Result<PathBuf, UpdateError> {
    let home = crate::model::home_dir();
    let xdg = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from);
    let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    let base = crate::platform::local_data_dir(
        crate::platform::current(),
        home.as_deref(),
        xdg.as_deref(),
        local.as_deref(),
    )
    .ok_or_else(|| UpdateError::Install { message: "no per-user data directory".to_owned() })?;
    let directory = base.join("updates");
    fs::create_dir_all(&directory)
        .map_err(|source| UpdateError::Io { path: directory.clone(), source })?;
    let metadata = fs::symlink_metadata(&directory)
        .map_err(|source| UpdateError::Io { path: directory.clone(), source })?;
    if !metadata.file_type().is_dir() {
        return Err(UpdateError::UntrustedRequest);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};
        fs::set_permissions(&directory, fs::Permissions::from_mode(0o700))
            .map_err(|source| UpdateError::Io { path: directory.clone(), source })?;
        let mode = fs::metadata(&directory)
            .map_err(|source| UpdateError::Io { path: directory.clone(), source })?
            .permissions()
            .mode();
        if mode & 0o077 != 0 {
            return Err(UpdateError::UntrustedRequest);
        }
        #[cfg(target_os = "linux")]
        if current_uid().is_some_and(|uid| metadata.uid() != uid) {
            return Err(UpdateError::UntrustedRequest);
        }
    }
    Ok(directory)
}

#[cfg(target_os = "linux")]
fn current_uid() -> Option<u32> {
    let status = fs::read_to_string("/proc/self/status").ok()?;
    status
        .lines()
        .find_map(|line| line.strip_prefix("Uid:"))
        .and_then(|rest| rest.split_whitespace().next())
        .and_then(|value| value.parse().ok())
}

pub fn check_latest(current: &str) -> Result<Option<AvailableUpdate>, UpdateError> {
    let kind = AssetKind::current();
    if kind == AssetKind::Unknown {
        return Ok(None);
    }
    let url = manifest_url(kind);
    validate_update_url(&url)?;
    let bytes = fetch(&url, 30)?;
    let signature = fetch(&format!("{url}.sig"), 15)?;
    let signature = std::str::from_utf8(&signature).map_err(|source| UpdateError::Signature {
        message: format!("signature is not text: {source}"),
    })?;
    match check(&bytes, signature.trim(), PUBLIC_KEY_HEX, current) {
        Ok(verified) => {
            if verified.manifest.kind != kind.slug() {
                return Err(UpdateError::KindMismatch {
                    expected: kind.slug().to_owned(),
                    found: verified.manifest.kind,
                });
            }
            let manifest_json = String::from_utf8(bytes).map_err(|source| UpdateError::Schema {
                message: format!("manifest is not UTF-8: {source}"),
            })?;
            Ok(Some(AvailableUpdate {
                manifest: verified.manifest,
                manifest_json,
                signature: signature.trim().to_owned(),
                kind,
            }))
        }
        Err(UpdateError::NotNewer { .. }) => Ok(None),
        Err(error) => Err(error),
    }
}

pub fn download(update: &AvailableUpdate) -> Result<PathBuf, UpdateError> {
    validate_update_url(&update.manifest.url)?;
    let name = update
        .manifest
        .url
        .rsplit('/')
        .next()
        .filter(|name| !name.is_empty() && !name.contains("..") && !name.contains('\\'))
        .ok_or(UpdateError::InvalidArtifactName)?;
    let directory = update_dir()?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |value| value.as_nanos());
    let path = directory.join(format!("{stamp}-{name}"));
    let response = ureq::get(&update.manifest.url)
        .config()
        .https_only(true)
        .max_redirects(5)
        .timeout_global(Some(Duration::from_secs(900)))
        .build()
        .call()
        .map_err(|source| UpdateError::Download {
            message: format!("{}: {source}", update.manifest.url),
        })?;
    let mut reader = response.into_body().into_reader();
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    let mut file =
        options.open(&path).map_err(|source| UpdateError::Io { path: path.clone(), source })?;
    if let Err(source) = io::copy(&mut reader, &mut file) {
        let _ = fs::remove_file(&path);
        return Err(UpdateError::Download {
            message: format!("{}: {source}", update.manifest.url),
        });
    }
    if !verify_file(&path, &update.manifest.sha256) {
        let actual = hash_file(&path).unwrap_or_else(|| "unreadable".to_owned());
        let _ = fs::remove_file(&path);
        return Err(UpdateError::HashMismatch { expected: update.manifest.sha256.clone(), actual });
    }
    Ok(path)
}

pub fn restart_and_install(path: &Path, update: &AvailableUpdate) -> Result<(), UpdateError> {
    let directory = path.parent().ok_or(UpdateError::InvalidArtifactName)?;
    let artifact = path
        .file_name()
        .and_then(|value| value.to_str())
        .ok_or(UpdateError::InvalidArtifactName)?;
    let request = UpdateRequest {
        manifest: update.manifest_json.clone(),
        signature: update.signature.clone(),
        artifact: artifact.to_owned(),
    };
    let bytes = serde_json::to_vec(&request)
        .map_err(|source| UpdateError::Schema { message: source.to_string() })?;
    let request_path = directory.join(format!("{artifact}.request"));
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    let mut file = options
        .open(&request_path)
        .map_err(|source| UpdateError::Io { path: request_path.clone(), source })?;
    file.write_all(&bytes)
        .map_err(|source| UpdateError::Io { path: request_path.clone(), source })?;
    file.sync_all().map_err(|source| UpdateError::Io { path: request_path.clone(), source })?;

    let exe = std::env::current_exe()
        .map_err(|source| UpdateError::Io { path: PathBuf::from("current executable"), source })?;
    let helper = helper_program(&exe, directory)?;
    helper_command(&helper, &request_path, std::process::id(), &exe)
        .spawn()
        .map(|_| ())
        .map_err(|source| UpdateError::Io { path: helper, source })
}

fn helper_program(exe: &Path, directory: &Path) -> Result<PathBuf, UpdateError> {
    #[cfg(windows)]
    {
        let helper = directory.join("knox-update-helper.exe");
        fs::copy(exe, &helper)
            .map_err(|source| UpdateError::Io { path: helper.clone(), source })?;
        Ok(helper)
    }
    #[cfg(not(windows))]
    {
        let _ = directory;
        Ok(exe.to_path_buf())
    }
}

fn helper_command(program: &Path, request: &Path, parent: u32, target: &Path) -> Command {
    let mut command = Command::new(program);
    command
        .arg(HELPER_FLAG)
        .arg(request)
        .arg("--knox-update-parent")
        .arg(parent.to_string())
        .arg("--knox-update-target")
        .arg(target);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        command.creation_flags(0x0800_0000);
    }
    command
}

pub fn run_helper() -> bool {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if !args.iter().any(|arg| arg == HELPER_FLAG) {
        return false;
    }
    let Some((request, parent, target)) = helper_request(&args) else {
        log_update("update helper received incomplete arguments");
        return true;
    };
    wait_for_parent(parent);
    if let Err(error) = install_request(&request, target.as_deref()) {
        log_update(&format!("update failed: {error}"));
        record_failure(&error.to_string());
    }
    true
}

fn helper_request(args: &[String]) -> Option<(PathBuf, u32, Option<PathBuf>)> {
    let mut request = None;
    let mut parent = None;
    let mut target = None;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--knox-update-parent" => {
                parent = args.get(index + 1).and_then(|value| value.parse().ok());
                index += 2;
            }
            "--knox-update-target" => {
                target = args.get(index + 1).map(PathBuf::from);
                index += 2;
            }
            HELPER_FLAG => {
                request = args.get(index + 1).map(PathBuf::from);
                index += 2;
            }
            _ => index += 1,
        }
    }
    Some((request?, parent?, target))
}

fn install_request(request_path: &Path, target: Option<&Path>) -> Result<(), UpdateError> {
    let directory = fs::canonicalize(update_dir()?)
        .map_err(|source| UpdateError::Io { path: request_path.to_path_buf(), source })?;
    let request_path = fs::canonicalize(request_path)
        .map_err(|source| UpdateError::Io { path: request_path.to_path_buf(), source })?;
    if request_path.parent() != Some(directory.as_path()) {
        return Err(UpdateError::UntrustedRequest);
    }
    let metadata = fs::symlink_metadata(&request_path)
        .map_err(|source| UpdateError::Io { path: request_path.clone(), source })?;
    if !metadata.file_type().is_file() {
        return Err(UpdateError::UntrustedRequest);
    }
    let bytes = fs::read(&request_path)
        .map_err(|source| UpdateError::Io { path: request_path.clone(), source })?;
    let request: UpdateRequest = serde_json::from_slice(&bytes).map_err(|source| {
        UpdateError::Schema { message: format!("invalid update request: {source}") }
    })?;
    let manifest =
        verify_manifest(request.manifest.as_bytes(), &request.signature, PUBLIC_KEY_HEX)?;
    if !is_newer(env!("CARGO_PKG_VERSION"), &manifest.version) {
        return Err(UpdateError::NotNewer {
            current: env!("CARGO_PKG_VERSION").to_owned(),
            version: manifest.version,
        });
    }
    let kind = AssetKind::parse(&manifest.kind).ok_or(UpdateError::KindMismatch {
        expected: "known artifact kind".to_owned(),
        found: manifest.kind.clone(),
    })?;
    let artifact_name = Path::new(&request.artifact)
        .file_name()
        .and_then(|value| value.to_str())
        .ok_or(UpdateError::InvalidArtifactName)?;
    if artifact_name != request.artifact
        || request.artifact.contains('/')
        || request.artifact.contains('\\')
    {
        return Err(UpdateError::InvalidArtifactName);
    }
    let artifact = fs::canonicalize(directory.join(artifact_name))
        .map_err(|source| UpdateError::Io { path: directory.join(artifact_name), source })?;
    if artifact.parent() != Some(directory.as_path()) {
        return Err(UpdateError::UntrustedRequest);
    }
    if !fs::symlink_metadata(&artifact).map(|meta| meta.file_type().is_file()).unwrap_or(false) {
        return Err(UpdateError::UntrustedRequest);
    }
    let staged = staging_path(&directory);
    let mut source = fs::File::open(&artifact)
        .map_err(|source| UpdateError::Io { path: artifact.clone(), source })?;
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    let mut staged_file =
        options.open(&staged).map_err(|source| UpdateError::Io { path: staged.clone(), source })?;
    let copied = io::copy(&mut source, &mut staged_file)
        .and_then(|_| staged_file.sync_all())
        .map_err(|source| UpdateError::Io { path: staged.clone(), source });
    drop(staged_file);
    if let Err(error) = copied {
        let _ = fs::remove_file(&staged);
        return Err(error);
    }
    let actual = hash_file(&staged).ok_or_else(|| UpdateError::Io {
        path: staged.clone(),
        source: io::Error::new(io::ErrorKind::InvalidData, "cannot read the update artifact"),
    })?;
    if !actual.eq_ignore_ascii_case(&manifest.sha256) {
        let _ = fs::remove_file(&staged);
        return Err(UpdateError::HashMismatch { expected: manifest.sha256, actual });
    }
    if kind == AssetKind::AppImage && std::env::var_os("APPIMAGE").is_none() {
        let _ = fs::remove_file(&staged);
        return Err(UpdateError::Install {
            message: "cannot locate the running AppImage".to_owned(),
        });
    }
    let target = install_target(kind, target);
    if let Err(error) = apply_update(&staged, kind, &target) {
        let _ = fs::remove_file(&staged);
        return Err(error);
    }
    let _ = fs::remove_file(request_path);
    let _ = fs::remove_file(&artifact);
    clear_failure();
    Ok(())
}

static STAGING_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn staging_path(directory: &Path) -> PathBuf {
    let seq = STAGING_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    directory.join(format!(".artifact-{}-{seq}.staged", std::process::id()))
}

fn fetch(url: &str, seconds: u64) -> Result<Vec<u8>, UpdateError> {
    let response = ureq::get(url)
        .config()
        .https_only(true)
        .max_redirects(5)
        .timeout_global(Some(Duration::from_secs(seconds)))
        .build()
        .call()
        .map_err(|source| UpdateError::Download { message: format!("{url}: {source}") })?;
    response
        .into_body()
        .with_config()
        .limit(MAX_MANIFEST_BYTES)
        .read_to_vec()
        .map_err(|source| UpdateError::Download { message: format!("{url}: {source}") })
}

fn hash_file(path: &Path) -> Option<String> {
    crate::hash::sha256_file(path).ok()
}

fn verify_file(path: &Path, expected: &str) -> bool {
    hash_file(path).is_some_and(|actual| actual.eq_ignore_ascii_case(expected))
}

fn install_target(kind: AssetKind, requested: Option<&Path>) -> PathBuf {
    if kind == AssetKind::AppImage
        && let Some(path) = std::env::var_os("APPIMAGE")
    {
        return PathBuf::from(path);
    }
    if let Some(path) = requested {
        return path.to_path_buf();
    }
    std::env::current_exe().unwrap_or_else(|_| PathBuf::from("knox-launcher"))
}

fn wait_for_parent(pid: u32) {
    for _ in 0..1200 {
        if !process_alive(pid) {
            return;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

#[cfg(windows)]
fn process_alive(pid: u32) -> bool {
    Command::new("tasklist")
        .args(["/FI", &format!("PID eq {pid}"), "/NH"])
        .output()
        .is_ok_and(|output| String::from_utf8_lossy(&output.stdout).contains(&pid.to_string()))
}

#[cfg(not(windows))]
fn process_alive(pid: u32) -> bool {
    Path::new("/proc").join(pid.to_string()).exists()
}

fn apply_update(path: &Path, kind: AssetKind, target: &Path) -> Result<(), UpdateError> {
    match kind {
        AssetKind::Windows => {
            let status = Command::new(path).arg("/S").status().map_err(|source| {
                UpdateError::Install { message: format!("cannot run the installer: {source}") }
            })?;
            if !status.success() {
                return Err(UpdateError::Install {
                    message: format!("installer exited with {status}"),
                });
            }
            let _ = fs::remove_file(path);
        }
        AssetKind::AppImage => {
            let backup = update_dir()?.join("backup");
            apply(target, path, &backup)?;
            let _ = fs::remove_file(path);
        }
        AssetKind::Deb => {
            if !install_package("dpkg", &["-i"], path)? {
                return Ok(());
            }
        }
        AssetKind::Rpm => {
            if !install_package("rpm", &["-U"], path)? {
                return Ok(());
            }
        }
        AssetKind::Pacman => {
            if !install_package("pacman", &["-U", "--noconfirm"], path)? {
                return Ok(());
            }
        }
        AssetKind::Unknown => return Ok(()),
    }
    if target.is_file() {
        Command::new(target).spawn().map_err(|source| UpdateError::Install {
            message: format!("cannot restart the launcher: {source}"),
        })?;
    }
    Ok(())
}

fn install_package(program: &str, flags: &[&str], path: &Path) -> Result<bool, UpdateError> {
    if Command::new("pkexec").arg("--version").output().is_err() {
        Command::new("xdg-open").arg(path).spawn().map_err(|source| UpdateError::Install {
            message: format!("cannot open the package: {source}"),
        })?;
        return Ok(false);
    }
    let status =
        Command::new("pkexec").arg(program).args(flags).arg(path).status().map_err(|source| {
            UpdateError::Install { message: format!("cannot run pkexec {program}: {source}") }
        })?;
    if !status.success() {
        return Err(UpdateError::Install { message: format!("{program} exited with {status}") });
    }
    let _ = fs::remove_file(path);
    Ok(true)
}

fn failure_path() -> Option<PathBuf> {
    update_dir().ok().map(|directory| directory.join("update.failed"))
}

fn record_failure(message: &str) {
    let Some(path) = failure_path() else {
        return;
    };
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    if let Ok(mut file) = options.open(path) {
        let _ = writeln!(file, "{message}");
    }
}

#[must_use]
pub fn take_failure() -> Option<String> {
    let path = failure_path()?;
    let message = fs::read_to_string(&path).ok()?;
    let _ = fs::remove_file(path);
    let message = message.trim().to_owned();
    (!message.is_empty()).then_some(message)
}

fn clear_failure() {
    if let Some(path) = failure_path() {
        let _ = fs::remove_file(path);
    }
}

fn log_update(message: &str) {
    let Ok(directory) = update_dir() else {
        return;
    };
    let path = directory.join("update.log");
    if std::fs::metadata(&path).is_ok_and(|meta| meta.len() > MAX_UPDATE_LOG) {
        let _ = std::fs::remove_file(&path);
    }
    let mut options = fs::OpenOptions::new();
    options.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    if let Ok(mut file) = options.open(path) {
        let _ = writeln!(file, "{message}");
    }
}
