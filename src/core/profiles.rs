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
            (ProfileStore::default(), Some(crate::store::keep_backup(path, "newer", note)))
        }
        Err(error) => {
            let note = format!("{} is damaged ({error})", path.display());
            (ProfileStore::default(), Some(crate::store::keep_backup(path, "corrupt", note)))
        }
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

pub use crate::core::share::{ShareEntry, SharedProfile};

pub fn encode_share(
    profile: &ModProfile,
    installed: &[crate::mods::InstalledMod],
) -> io::Result<String> {
    crate::core::share::encode(profile, installed)
}

pub fn resolve_share(
    shared: &SharedProfile,
    installed: &[crate::mods::InstalledMod],
) -> io::Result<Vec<String>> {
    crate::core::share::resolve(shared, installed)
}

#[derive(serde::Deserialize)]
struct ShareProfile {
    name: String,
    loader: LoaderKind,
    #[serde(default)]
    mods: Vec<String>,
    #[serde(default)]
    workshop_ids: Vec<String>,
}

pub fn decode_share(text: &str) -> io::Result<SharedProfile> {
    let text = text.trim();
    if text.starts_with('{') {
        let profile: ShareProfile = serde_json::from_str(text).map_err(io::Error::other)?;
        if let Some(bad) = profile.mods.iter().find(|id| !crate::core::share::valid_mod_id(id)) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("that profile contains an invalid mod id: {bad}"),
            ));
        }
        if let Some(bad) =
            profile.workshop_ids.iter().find(|id| !crate::core::share::valid_workshop_id(id))
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("that profile contains an invalid Workshop id: {bad}"),
            ));
        }
        return Ok(SharedProfile {
            name: profile.name,
            loader: profile.loader,
            workshop_ids: crate::core::share::dedupe(profile.workshop_ids),
            mods: crate::core::share::dedupe(profile.mods),
            order: None,
            counts: Vec::new(),
            hashes: Vec::new(),
        });
    }
    crate::core::share::decode(text)
}
