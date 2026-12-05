use std::io;
use std::path::PathBuf;

use crate::model::LoaderKind;

pub const SCHEMA: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ModProfile {
    pub id: String,
    pub name: String,
    pub loader: LoaderKind,
    pub mods: Vec<String>,
    #[serde(default)]
    pub workshop_ids: Vec<String>,
    #[serde(default)]
    pub last_used: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ProfileStore {
    pub schema: u32,
    #[serde(default)]
    pub active: Option<String>,
    #[serde(default)]
    pub profiles: Vec<ModProfile>,
}

impl Default for ProfileStore {
    fn default() -> Self {
        Self { schema: SCHEMA, active: None, profiles: Vec::new() }
    }
}

#[must_use]
pub fn load() -> (ProfileStore, Option<String>) {
    path().map_or_else(|| (ProfileStore::default(), None), |path| read_store(&path))
}

fn read_store(path: &std::path::Path) -> (ProfileStore, Option<String>) {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return (ProfileStore::default(), None);
        }
        Err(error) => {
            return (
                ProfileStore::default(),
                Some(format!("Could not read {}: {error}", path.display())),
            );
        }
    };
    match serde_json::from_str::<ProfileStore>(&text) {
        Ok(store) if store.schema == SCHEMA => (store, None),
        Ok(store) => {
            let note = format!(
                "{} was saved by a newer Knox (schema {}); keeping it untouched",
                path.display(),
                store.schema
            );
            (ProfileStore::default(), Some(keep_backup(path, "newer", note)))
        }
        Err(error) => {
            let note = format!("{} is damaged ({error})", path.display());
            (ProfileStore::default(), Some(keep_backup(path, "corrupt", note)))
        }
    }
}

fn keep_backup(path: &std::path::Path, tag: &str, note: String) -> String {
    match crate::store::backup_copy(path, tag) {
        Ok(backup) => format!("{note}; a copy is at {}", backup.display()),
        Err(error) => format!("{note}; could not save a copy: {error}"),
    }
}

pub fn save(store: &ProfileStore) -> io::Result<()> {
    let Some(path) = path() else {
        return Err(io::Error::other("no config directory"));
    };
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let text = serde_json::to_string_pretty(store).map_err(io::Error::other)?;
    crate::store::atomic_write(&path, text.as_bytes())
}

#[must_use]
pub fn path() -> Option<PathBuf> {
    crate::settings::config_dir().map(|dir| dir.join("profiles.json"))
}

#[must_use]
pub fn new_id() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let millis = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis());
    let suffix = COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("p{millis}-{suffix}")
}

const SHARE_MAGIC: &[u8; 4] = b"KNOX";
const SHARE_VERSION: u8 = 1;

#[derive(serde::Serialize, serde::Deserialize)]
struct SharePayload {
    #[serde(rename = "n")]
    name: String,
    #[serde(rename = "l")]
    loader: LoaderKind,
    #[serde(rename = "m")]
    mods: Vec<String>,
    #[serde(default, rename = "w")]
    workshop_ids: Vec<String>,
}

pub fn encode_share(profile: &ModProfile) -> io::Result<String> {
    use std::io::Write as _;
    let payload = SharePayload {
        name: profile.name.clone(),
        loader: profile.loader,
        mods: profile.mods.clone(),
        workshop_ids: profile.workshop_ids.clone(),
    };
    let json = serde_json::to_vec(&payload).map_err(io::Error::other)?;
    let mut raw = Vec::with_capacity(SHARE_MAGIC.len() + 1 + json.len());
    raw.extend_from_slice(SHARE_MAGIC);
    raw.push(SHARE_VERSION);
    raw.extend_from_slice(&json);
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::best());
    encoder.write_all(&raw)?;
    let packed = encoder.finish()?;
    use base64::Engine as _;
    Ok(base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(packed))
}

fn valid_mod_id(id: &str) -> bool {
    !id.is_empty()
        && id.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.'))
}

fn valid_workshop_id(id: &str) -> bool {
    !id.is_empty() && id.bytes().all(|byte| byte.is_ascii_digit())
}

fn dedupe(ids: Vec<String>) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    ids.into_iter().filter(|id| seen.insert(id.clone())).collect()
}

fn decode_packed(code: &str) -> io::Result<ModProfile> {
    use base64::Engine as _;
    let compact: String = code.chars().filter(|ch| !ch.is_whitespace()).collect();
    let packed = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(&compact)
        .map_err(io::Error::other)?;
    let mut reader =
        std::io::Read::take(flate2::read::ZlibDecoder::new(packed.as_slice()), 64 * 1024);
    let mut raw = Vec::new();
    std::io::Read::read_to_end(&mut reader, &mut raw)?;
    if raw.len() >= 64 * 1024 {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "that share code is too large"));
    }
    if !raw.starts_with(SHARE_MAGIC) {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "that is not a Knox profile code"));
    }
    let at = SHARE_MAGIC.len();
    let Some(version) = raw.get(at).copied() else {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "that share code is truncated"));
    };
    if version > SHARE_VERSION {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "that share code is newer than this launcher",
        ));
    }
    let payload: SharePayload = serde_json::from_slice(&raw[at + 1..]).map_err(io::Error::other)?;
    if let Some(bad) = payload.mods.iter().find(|id| !valid_mod_id(id)) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("that share code contains an invalid mod id: {bad}"),
        ));
    }
    if let Some(bad) = payload.workshop_ids.iter().find(|id| !valid_workshop_id(id)) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("that share code contains an invalid Workshop id: {bad}"),
        ));
    }
    Ok(ModProfile {
        id: String::new(),
        name: payload.name,
        loader: payload.loader,
        mods: dedupe(payload.mods),
        workshop_ids: dedupe(payload.workshop_ids),
        last_used: None,
        description: None,
    })
}

pub fn decode_share(text: &str) -> io::Result<ModProfile> {
    let text = text.trim();
    if text.starts_with('{') {
        let mut profile: ModProfile = serde_json::from_str(text).map_err(io::Error::other)?;
        if let Some(bad) = profile.mods.iter().find(|id| !valid_mod_id(id)) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("that profile contains an invalid mod id: {bad}"),
            ));
        }
        if let Some(bad) = profile.workshop_ids.iter().find(|id| !valid_workshop_id(id)) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("that profile contains an invalid Workshop id: {bad}"),
            ));
        }
        profile.mods = dedupe(profile.mods);
        profile.workshop_ids = dedupe(profile.workshop_ids);
        return Ok(profile);
    }
    decode_packed(text)
}
