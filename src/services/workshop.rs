use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use serde_json::Value;
use sha2::{Digest as _, Sha256};

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WorkshopItem {
    pub id: String,
    pub title: String,
    pub description: String,
    pub creator: String,
    pub creator_name: Option<String>,
    pub preview_url: String,
    pub subscriptions: u64,
    pub file_size: u64,
    pub time_updated: u64,
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sort {
    Popular,
    Recent,
    Trending,
}

impl Sort {
    const fn value(self) -> &'static str {
        match self {
            Self::Popular => "toprated",
            Self::Recent => "mostrecent",
            Self::Trending => "trend",
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum WorkshopError {
    #[error("Steam returned no data")]
    Empty,
    #[error("Steam changed the Workshop page; the list could not be read")]
    LayoutChanged,
    #[error("Steam request failed: {0}")]
    Request(String),
    #[error("could not read the response: {0}")]
    Json(String),
}

pub const PAGE_SIZE: usize = 30;

pub fn browse(
    search: &str,
    sort: Sort,
    page: u32,
    tags: &[&str],
    days: Option<u64>,
) -> Result<(Vec<WorkshopItem>, u64), WorkshopError> {
    let searching = !search.trim().is_empty();
    let app_id = crate::steam::APP_ID;
    let mut url = format!(
        "https://steamcommunity.com/workshop/browse/?appid={app_id}&section=readytouseitems&numperpage={PAGE_SIZE}&p={page}"
    );
    if !searching {
        url.push_str("&browsesort=");
        url.push_str(sort.value());
    } else {
        url.push_str("&browsesort=textsearch");
    }
    if searching {
        url.push_str("&searchtext=");
        url.push_str(&encode(search.trim()));
        url.push_str("&search_text_target=1");
    }
    if let Some(days) = days {
        url.push_str("&days=");
        url.push_str(&days.to_string());
    }
    for tag in tags {
        url.push_str("&requiredtags%5B%5D=");
        url.push_str(&encode(tag));
    }
    let html = get(&url)?;
    match parse_browse(&html) {
        Ok(result) => Ok(result),
        Err(WorkshopError::LayoutChanged) => {
            let ids = scan_item_ids(&html);
            if ids.is_empty() {
                return Err(WorkshopError::LayoutChanged);
            }
            let items = details(&ids)?;
            let total = items.len() as u64;
            Ok((items, total))
        }
        Err(error) => Err(error),
    }
}

fn scan_item_ids(html: &str) -> Vec<String> {
    let mut ids = Vec::new();
    let mut cursor = 0;
    while cursor < html.len() {
        let Some(offset) = html[cursor..].find("filedetails/?id=") else {
            break;
        };
        let index = cursor + offset + "filedetails/?id=".len();
        if index >= html.len() {
            break;
        }
        let digits: String = html[index..].chars().take_while(char::is_ascii_digit).collect();
        let step = digits.len().max(1);
        if !digits.is_empty() && !ids.contains(&digits) {
            ids.push(digits);
            if ids.len() >= PAGE_SIZE {
                break;
            }
        }
        cursor = index + step;
    }
    ids
}

fn installed_times_path() -> Option<PathBuf> {
    crate::settings::config_dir().map(|dir| dir.join("cache/installed.json"))
}

pub fn installed_times() -> HashMap<String, u64> {
    installed_times_path()
        .and_then(|path| std::fs::read_to_string(path).ok())
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

const INSTALLED_MAX_AGE: u64 = 180 * 24 * 60 * 60;

pub fn mark_installed(id: &str) {
    let Some(path) = installed_times_path() else {
        return;
    };
    let mut times: std::collections::HashMap<String, u64> = std::fs::read_to_string(&path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs());
    times.retain(|_, stamp| now.saturating_sub(*stamp) <= INSTALLED_MAX_AGE);
    times.insert(id.to_owned(), now);
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(text) = serde_json::to_string(&times) {
        let _ = crate::store::atomic_write(&path, text.as_bytes());
    }
}

fn numeric_id(id: &str) -> bool {
    crate::model::is_workshop_id(id)
}

#[must_use]
pub fn thumbnail_path(id: &str) -> Option<PathBuf> {
    if !numeric_id(id) {
        return None;
    }
    crate::settings::config_dir().map(|dir| dir.join("cache/thumbs").join(format!("{id}-512.jpg")))
}

#[must_use]
pub fn display_thumbnail(id: &str) -> Option<PathBuf> {
    thumbnail_path(id).filter(|path| path.is_file())
}

#[must_use]
pub fn thumbnail_ready(id: &str) -> bool {
    thumbnail_path(id).is_some_and(|path| preview_ready(&path))
}

fn thumbnail_url(url: &str) -> String {
    let separator = if url.contains('?') { '&' } else { '?' };
    format!(
        "{url}{separator}imw=512&imh=288&ima=fit&impolicy=Letterbox\
         &imcolor=%23000000&letterbox=true"
    )
}

#[must_use]
pub fn display_title(item: &WorkshopItem) -> String {
    let title = item.title.trim();
    if title.is_empty() || title.bytes().all(|byte| byte.is_ascii_digit()) {
        "Untitled Workshop item".to_owned()
    } else {
        title.to_owned()
    }
}

#[must_use]
pub fn display_creator(item: &WorkshopItem) -> String {
    item.creator_name
        .as_deref()
        .map(str::trim)
        .filter(|name| !name.is_empty() && !name.bytes().all(|byte| byte.is_ascii_digit()))
        .unwrap_or("Unknown creator")
        .to_owned()
}

const IMAGE_HOSTS: [&str; 3] = ["steamusercontent.com", "steamstatic.com", "akamaihd.net"];

fn url_host(url: &str) -> Option<String> {
    let rest = url.strip_prefix("https://")?;
    let authority = rest.split('/').next().unwrap_or_default();
    let authority = authority.rsplit('@').next().unwrap_or(authority);
    let host = authority
        .split(':')
        .next()
        .unwrap_or_default()
        .trim_start_matches('[')
        .trim_end_matches(']')
        .to_ascii_lowercase();
    (!host.is_empty()).then_some(host)
}

fn image_host_allowed(host: &str) -> bool {
    if host.parse::<std::net::IpAddr>().is_ok() {
        return false;
    }
    IMAGE_HOSTS.iter().any(|suffix| host == *suffix || host.ends_with(&format!(".{suffix}")))
}

fn preview_url_allowed(url: &str) -> bool {
    url_host(url).is_some_and(|host| image_host_allowed(&host))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ImagePolicy {
    Preview,
    Description,
}

fn image_allowed(policy: ImagePolicy, url: &str) -> bool {
    match policy {
        ImagePolicy::Preview => preview_url_allowed(url),
        ImagePolicy::Description => description_image_allowed(url),
    }
}

#[must_use]
pub fn preview_ready(path: &std::path::Path) -> bool {
    use std::io::Read as _;
    let Ok(mut file) = std::fs::File::open(path) else {
        return false;
    };
    let mut head = [0u8; 64];
    let Ok(read) = file.read(&mut head) else {
        return false;
    };
    let len = std::fs::metadata(path).map(|meta| meta.len()).unwrap_or(0);
    let head = &head[..read];
    let svg = head.starts_with(b"<svg") || head.starts_with(b"<?xml");
    let avif = head.get(4..8) == Some(b"ftyp")
        && head.get(8..12).is_some_and(|brand| brand == b"avif" || brand == b"avis");
    let image = head.starts_with(&[0xff, 0xd8, 0xff])
        || head.starts_with(&[0x89, 0x50, 0x4e, 0x47])
        || (head.starts_with(b"RIFF") && head.get(8..12) == Some(b"WEBP"))
        || head.starts_with(b"GIF8")
        || avif;
    (svg && len > 64) || (image && len >= 8)
}

fn description_image_allowed(url: &str) -> bool {
    if url.len() > 2048 {
        return false;
    }
    let Some(host) = url_host(url) else {
        return false;
    };
    let host = host.trim_end_matches('.');
    if host.parse::<std::net::IpAddr>().is_ok()
        || host == "localhost"
        || host.ends_with(".localhost")
        || host.ends_with(".local")
        || host.ends_with(".internal")
    {
        return false;
    }
    const WILDCARD_PRIVATE: [&str; 4] = ["nip.io", "sslip.io", "localtest.me", "traefik.me"];
    !WILDCARD_PRIVATE.iter().any(|suffix| host == *suffix || host.ends_with(&format!(".{suffix}")))
}

fn description_hash(url: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(url.as_bytes());
    hasher.finalize().iter().map(|byte| format!("{byte:02x}")).collect()
}

#[must_use]
pub fn description_image_path(url: &str) -> Option<PathBuf> {
    if !description_image_allowed(url) {
        return None;
    }
    crate::settings::config_dir()
        .map(|dir| dir.join("cache/description").join(format!("{}.img", description_hash(url))))
}

static DOWNLOAD_SEQ: AtomicU64 = AtomicU64::new(0);

fn unique_temp(path: &Path) -> PathBuf {
    let seq = DOWNLOAD_SEQ.fetch_add(1, Ordering::Relaxed);
    let name =
        path.file_name().map_or_else(|| "image".into(), |name| name.to_string_lossy().into_owned());
    path.with_file_name(format!(".{name}.{}.{seq}.download", std::process::id()))
}

fn in_flight() -> &'static Mutex<HashSet<PathBuf>> {
    static IN_FLIGHT: std::sync::OnceLock<Mutex<HashSet<PathBuf>>> = std::sync::OnceLock::new();
    IN_FLIGHT.get_or_init(|| Mutex::new(HashSet::new()))
}

fn claim(path: &Path) -> bool {
    in_flight().lock().is_ok_and(|mut set| set.insert(path.to_path_buf()))
}

fn release(path: &Path) {
    if let Ok(mut set) = in_flight().lock() {
        set.remove(path);
    }
}

const MAX_IMAGE_BYTES: u64 = 20 * 1024 * 1024;

fn redirect_target(current: &str, location: &str) -> Option<String> {
    if location.starts_with("https://") {
        return Some(location.to_owned());
    }
    if let Some(rest) = location.strip_prefix("//") {
        return Some(format!("https://{rest}"));
    }
    if location.starts_with('/') {
        let authority = current.strip_prefix("https://")?.split('/').next()?;
        return Some(format!("https://{authority}{location}"));
    }
    None
}

fn fetch_image(url: &str, policy: ImagePolicy) -> Result<Vec<u8>, WorkshopError> {
    let mut current = url.to_owned();
    for _ in 0..6 {
        if !image_allowed(policy, &current) {
            return Err(WorkshopError::Request("blocked image host".to_owned()));
        }
        let response = ureq::get(&current)
            .config()
            .https_only(true)
            .max_redirects(0)
            .timeout_global(Some(Duration::from_secs(30)))
            .user_agent("Mozilla/5.0")
            .build()
            .call()
            .map_err(|error| WorkshopError::Request(error.to_string()))?;
        if response.status().is_redirection() {
            let location = response.headers().get("location").and_then(|value| value.to_str().ok());
            current =
                location.and_then(|value| redirect_target(&current, value)).ok_or_else(|| {
                    WorkshopError::Request("image redirect is not allowed".to_owned())
                })?;
            continue;
        }
        let mut body = response.into_body();
        return body
            .with_config()
            .limit(MAX_IMAGE_BYTES)
            .read_to_vec()
            .map_err(|error| WorkshopError::Request(error.to_string()));
    }
    Err(WorkshopError::Request("too many image redirects".to_owned()))
}

fn write_image(temp: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write as _;
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    let mut file = options.open(temp)?;
    file.write_all(bytes)?;
    file.sync_all()
}

fn fetch_image_to(path: &Path, temp: &Path, url: &str, policy: ImagePolicy) -> bool {
    let ok = fetch_image(url, policy).is_ok_and(|bytes| write_image(temp, &bytes).is_ok());
    if ok && preview_ready(temp) {
        std::fs::rename(temp, path).is_ok()
    } else {
        let _ = std::fs::remove_file(temp);
        false
    }
}

pub fn download_description_images(urls: &[String]) {
    let mut seen = HashSet::new();
    let mut queued: Vec<(PathBuf, String)> = Vec::new();
    for url in urls {
        if !seen.insert(url.clone()) {
            continue;
        }
        let Some(path) = description_image_path(url) else {
            continue;
        };
        if preview_ready(&path) {
            continue;
        }
        if !claim(&path) {
            continue;
        }
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        queued.push((path, url.clone()));
    }
    if queued.is_empty() {
        return;
    }
    for chunk in queued.chunks(8) {
        std::thread::scope(|scope| {
            for (path, url) in chunk {
                scope.spawn(move || {
                    let temp = unique_temp(path);
                    fetch_image_to(path, &temp, url, ImagePolicy::Description);
                    release(path);
                });
            }
        });
    }
    prune_image_cache();
}

const IMAGE_CACHE_LIMIT: u64 = 64 * 1024 * 1024;
const IMAGE_CACHE_TARGET: u64 = 48 * 1024 * 1024;
const TEMP_MAX_AGE: std::time::Duration = std::time::Duration::from_secs(3600);

fn prune_image_cache_at(root: &Path, limit: u64, target: u64) {
    use std::time::SystemTime;
    let now = SystemTime::now();
    let mut files: Vec<(SystemTime, u64, PathBuf)> = Vec::new();
    let mut total = 0u64;
    for folder in ["thumbs", "description"] {
        let Ok(entries) = std::fs::read_dir(root.join(folder)) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if !meta.is_file() {
                continue;
            }
            let modified = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
            if entry.path().extension().is_some_and(|ext| ext == "download") {
                if now.duration_since(modified).is_ok_and(|age| age > TEMP_MAX_AGE) {
                    let _ = std::fs::remove_file(entry.path());
                }
                continue;
            }
            total = total.saturating_add(meta.len());
            files.push((modified, meta.len(), entry.path()));
        }
    }
    if total <= limit {
        return;
    }
    files.sort_by_key(|(modified, _, _)| *modified);
    for (_, len, path) in files {
        if total <= target {
            break;
        }
        if std::fs::remove_file(&path).is_ok() {
            total = total.saturating_sub(len);
        }
    }
}

pub fn prune_image_cache() {
    if let Some(root) = crate::settings::config_dir() {
        prune_image_cache_at(&root.join("cache"), IMAGE_CACHE_LIMIT, IMAGE_CACHE_TARGET);
    }
}

fn preview_job(item: &WorkshopItem) -> Option<(PathBuf, String)> {
    if item.preview_url.is_empty() || !preview_url_allowed(&item.preview_url) {
        return None;
    }
    let path = thumbnail_path(&item.id)?;
    if preview_ready(&path) || !claim(&path) {
        return None;
    }
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    Some((path, thumbnail_url(&item.preview_url)))
}

fn fetch_preview(path: &Path, url: &str) -> bool {
    let temp = unique_temp(path);
    let ok = fetch_image_to(path, &temp, url, ImagePolicy::Preview);
    release(path);
    ok
}

pub fn download_previews(items: &[WorkshopItem]) {
    let queued: Vec<(PathBuf, String)> = items.iter().filter_map(preview_job).collect();
    if queued.is_empty() {
        return;
    }
    for chunk in queued.chunks(8) {
        std::thread::scope(|scope| {
            for (path, url) in chunk {
                scope.spawn(move || {
                    fetch_preview(path, url);
                });
            }
        });
    }
    prune_image_cache();
}

pub const DETAILS_BATCH: usize = 50;

pub fn details(ids: &[String]) -> Result<Vec<WorkshopItem>, WorkshopError> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    if ids.iter().any(|id| !numeric_id(id)) {
        return Err(WorkshopError::Request("invalid Workshop item id".to_owned()));
    }
    let mut items = Vec::with_capacity(ids.len());
    for chunk in ids.chunks(DETAILS_BATCH) {
        items.extend(details_batch(chunk)?);
    }
    Ok(items)
}

fn details_batch(ids: &[String]) -> Result<Vec<WorkshopItem>, WorkshopError> {
    let url = "https://api.steampowered.com/ISteamRemoteStorage/GetPublishedFileDetails/v1/";
    let mut form: Vec<(String, String)> = vec![("itemcount".to_owned(), ids.len().to_string())];
    for (index, id) in ids.iter().enumerate() {
        form.push((format!("publishedfileids[{index}]"), id.clone()));
    }
    let body = post(url, &form)?;
    let value: Value =
        serde_json::from_str(&body).map_err(|error| WorkshopError::Json(error.to_string()))?;
    let details = value
        .get("response")
        .and_then(|response| response.get("publishedfiledetails"))
        .and_then(Value::as_array)
        .ok_or(WorkshopError::Empty)?;
    Ok(details.iter().filter_map(item_from).collect())
}

pub fn required_items(id: &str) -> Result<Vec<String>, WorkshopError> {
    if !numeric_id(id) {
        return Err(WorkshopError::Request("invalid Workshop item id".to_owned()));
    }
    let html = get(&page_url(id))?;
    Ok(parse_required_items(&html))
}

fn parse_required_items(html: &str) -> Vec<String> {
    let Some(start) = html.find("id=\"RequiredItems\"") else {
        return Vec::new();
    };
    let rest = &html[start..];
    let mut limit = rest.find("<!-- created by").unwrap_or(rest.len()).min(40_000);
    while !rest.is_char_boundary(limit) {
        limit -= 1;
    }
    let block = &rest[..limit];
    let mut ids = Vec::new();
    let mut cursor = 0;
    while cursor < block.len() {
        let Some(offset) = block[cursor..].find("filedetails/?id=") else {
            break;
        };
        let index = cursor + offset + "filedetails/?id=".len();
        if index >= block.len() {
            break;
        }
        let digits: String = block[index..].chars().take_while(char::is_ascii_digit).collect();
        let step = digits.len().max(1);
        if !digits.is_empty() && !ids.contains(&digits) {
            ids.push(digits);
        }
        cursor = index + step;
    }
    ids
}

#[must_use]
pub fn parse_id(input: &str) -> Option<String> {
    let trimmed = input.trim();
    if !trimmed.is_empty() && trimmed.chars().all(|c| c.is_ascii_digit()) {
        return Some(trimmed.to_owned());
    }
    let marker = trimmed.find("id=")?;
    let digits: String = trimmed[marker + 3..].chars().take_while(char::is_ascii_digit).collect();
    if digits.is_empty() { None } else { Some(digits) }
}

const BROWSE_PAGE_TTL: u64 = 3600;
const BROWSE_PAGE_MAX_AGE: Duration = Duration::from_secs(24 * 3600);
const BROWSE_PAGE_MAX_FILES: usize = 240;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct BrowsePage {
    pub key: String,
    pub page: u32,
    pub items: Vec<WorkshopItem>,
    pub total: u64,
    pub saved_at: u64,
}

fn browse_page_dir() -> Option<PathBuf> {
    crate::settings::config_dir().map(|dir| dir.join("cache/browse-pages"))
}

fn browse_page_path(key: &str, page: u32) -> Option<PathBuf> {
    Some(browse_page_dir()?.join(format!("{}-{page}.json", description_hash(key))))
}

pub fn page_cache_path(key: &str, page: u32) -> Option<PathBuf> {
    browse_page_path(key, page)
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

pub fn load_browse_page(key: &str, page: u32) -> Option<BrowsePage> {
    let path = browse_page_path(key, page)?;
    let text = std::fs::read_to_string(&path).ok()?;
    let cached: BrowsePage = serde_json::from_str(&text).ok()?;
    if cached.key != key || cached.page != page {
        return None;
    }
    if cached.items.is_empty() {
        let _ = std::fs::remove_file(path);
        return None;
    }
    if now_secs().saturating_sub(cached.saved_at) > BROWSE_PAGE_TTL {
        let _ = std::fs::remove_file(path);
        return None;
    }
    Some(cached)
}

pub fn save_browse_page(key: &str, page: u32, items: &[WorkshopItem], total: u64) {
    if items.is_empty() {
        return;
    }
    let Some(path) = browse_page_path(key, page) else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let cache = BrowsePage {
        key: key.to_owned(),
        page,
        items: items.to_vec(),
        total,
        saved_at: now_secs(),
    };
    if let Ok(text) = serde_json::to_string(&cache) {
        let _ = crate::store::atomic_write(&path, text.as_bytes());
    }
    prune_browse_pages();
}

pub fn prune_browse_pages() {
    let Some(dir) = browse_page_dir() else {
        return;
    };
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return;
    };
    let now = std::time::SystemTime::now();
    let mut files: Vec<(std::time::SystemTime, PathBuf)> = Vec::new();
    for entry in entries.flatten() {
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if !meta.is_file() || entry.path().extension().is_none_or(|ext| ext != "json") {
            continue;
        }
        let modified = meta.modified().unwrap_or(std::time::SystemTime::UNIX_EPOCH);
        if now.duration_since(modified).is_ok_and(|age| age > BROWSE_PAGE_MAX_AGE) {
            let _ = std::fs::remove_file(entry.path());
            continue;
        }
        files.push((modified, entry.path()));
    }
    if files.len() <= BROWSE_PAGE_MAX_FILES {
        return;
    }
    files.sort_by_key(|(modified, _)| *modified);
    let remove = files.len() - BROWSE_PAGE_MAX_FILES;
    for (_, path) in files.into_iter().take(remove) {
        let _ = std::fs::remove_file(path);
    }
}

fn mod_matches_path() -> Option<PathBuf> {
    crate::settings::config_dir().map(|dir| dir.join("cache/mod-matches.json"))
}

#[must_use]
pub fn load_mod_matches() -> HashMap<String, u64> {
    let Some(path) = mod_matches_path() else {
        return HashMap::new();
    };
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

pub fn save_mod_matches(matches: &HashMap<String, u64>) {
    let Some(path) = mod_matches_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(text) = serde_json::to_string(matches) {
        let _ = crate::store::atomic_write(&path, text.as_bytes());
    }
}

#[must_use]
pub fn steam_url(id: &str) -> String {
    format!("steam://url/CommunityFilePage/{id}")
}

#[must_use]
pub fn page_url(id: &str) -> String {
    format!("https://steamcommunity.com/sharedfiles/filedetails/?id={id}")
}

pub fn open_external(url: &str) {
    crate::platform::open_url_now(url);
}

#[must_use]
pub fn creator_name(id: &str) -> Option<String> {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    static CACHE: OnceLock<Mutex<HashMap<String, Option<String>>>> = OnceLock::new();
    if !id.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(cache) = cache.lock()
        && let Some(found) = cache.get(id)
    {
        return found.clone();
    }
    static LAST: OnceLock<Mutex<Option<std::time::Instant>>> = OnceLock::new();
    let gate = LAST.get_or_init(|| Mutex::new(None));
    if let Ok(mut last) = gate.lock() {
        let wait = Duration::from_millis(350);
        if let Some(previous) = *last {
            let elapsed = previous.elapsed();
            if elapsed < wait {
                std::thread::sleep(wait - elapsed);
            }
        }
        *last = Some(std::time::Instant::now());
    }
    let url = format!("https://steamcommunity.com/profiles/{id}/?xml=1");
    let body = get(&url).or_else(|error| {
        if error.to_string().contains("429") {
            std::thread::sleep(Duration::from_secs(1));
            get(&url)
        } else {
            Err(error)
        }
    });
    let found = body.ok().and_then(|body| {
        let open = "<steamID><![CDATA[";
        let close = "]]></steamID>";
        if let Some(start) = body.find(open) {
            let start = start + open.len();
            let end = body[start..].find(close)?;
            let name = body[start..start + end].trim();
            return (!name.is_empty()).then(|| name.to_owned());
        }
        let start = body.find("<steamID>")? + "<steamID>".len();
        let end = body[start..].find("</steamID>")?;
        let name = body[start..start + end].trim();
        (!name.is_empty()).then(|| name.to_owned())
    });
    if let Ok(mut cache) = cache.lock()
        && found.is_some()
    {
        cache.insert(id.to_owned(), found.clone());
    }
    found
}

fn get(url: &str) -> Result<String, WorkshopError> {
    for attempt in 0..2 {
        let result = ureq::get(url)
            .config()
            .https_only(true)
            .max_redirects(5)
            .timeout_global(Some(Duration::from_secs(20)))
            .user_agent(
                "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 \
                 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36",
            )
            .build()
            .header(
                "Accept",
                "text/html,application/xhtml+xml,application/xml;q=0.9,image/avif,image/webp,*/*;q=0.8",
            )
            .header("Accept-Language", "en-US,en;q=0.9")
            .call();
        match result {
            Ok(response) => {
                return response
                    .into_body()
                    .read_to_string()
                    .map_err(|error| WorkshopError::Request(error.to_string()));
            }
            Err(error) if attempt == 0 && error.to_string().contains("429") => {
                std::thread::sleep(Duration::from_millis(500));
            }
            Err(error) => return Err(WorkshopError::Request(error.to_string())),
        }
    }
    Err(WorkshopError::Request("request failed".to_owned()))
}

fn next_payload(html: &str) -> Option<String> {
    let marker = "self.__next_f.push([1,\"";
    let mut cursor = 0;
    while let Some(offset) = html[cursor..].find(marker) {
        let start = cursor + offset + marker.len() - 1;
        let Some(end) = quoted_end(html, start) else {
            break;
        };
        if let Ok(payload) = serde_json::from_str::<String>(&html[start..end])
            && payload.contains("\"results\":[")
        {
            return Some(payload);
        }
        cursor = end;
    }
    None
}

fn quoted_end(text: &str, start: usize) -> Option<usize> {
    let mut escaped = false;
    for (offset, ch) in text[start..].char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if ch == '\\' {
            escaped = true;
            continue;
        }
        if ch == '"' {
            return Some(start + offset + ch.len_utf8());
        }
    }
    None
}

fn parse_browse(html: &str) -> Result<(Vec<WorkshopItem>, u64), WorkshopError> {
    let text =
        next_payload(html).unwrap_or_else(|| html.replace("\\\"", "\"").replace("\\\\", "\\"));
    let marker = "\"results\":[";
    let at = text.find(marker).ok_or(WorkshopError::LayoutChanged)?;
    let start = at + marker.len() - 1;
    let end = array_end(&text, start).ok_or(WorkshopError::LayoutChanged)?;
    let raw: Vec<serde_json::Value> = serde_json::from_str(&text[start..end])
        .map_err(|error| WorkshopError::Json(error.to_string()))?;
    let total = text[..at]
        .rfind("\"total_count\":")
        .and_then(|index| {
            let rest = &text[index + "\"total_count\":".len()..];
            let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
            digits.parse().ok()
        })
        .unwrap_or(raw.len() as u64);
    let names: HashMap<String, String> = text
        .find("\"creator_player_link_details\":[")
        .and_then(|at| {
            let start = at + "\"creator_player_link_details\":".len();
            let end = array_end(&text, start)?;
            serde_json::from_str::<Vec<Value>>(&text[start..end]).ok()
        })
        .unwrap_or_default()
        .into_iter()
        .filter_map(|entry| {
            let public = entry.get("public_data")?;
            let id = public.get("steamid")?.as_str()?.to_owned();
            let name = public.get("persona_name")?.as_str()?.to_owned();
            (!name.is_empty()).then_some((id, name))
        })
        .collect();
    let mut items: Vec<WorkshopItem> = raw.iter().filter_map(item_from).collect();
    for item in &mut items {
        if item.creator_name.is_none() {
            item.creator_name = names.get(&item.creator).cloned();
        }
    }
    Ok((items, total))
}

fn array_end(text: &str, start: usize) -> Option<usize> {
    let mut depth = 0usize;
    let mut in_string = false;
    let mut escaped = false;
    for (offset, ch) in text[start..].char_indices() {
        let index = start + offset;
        if in_string {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
            continue;
        }
        match ch {
            '"' => in_string = true,
            '[' => depth += 1,
            ']' => {
                depth -= 1;
                if depth == 0 {
                    return Some(index + 1);
                }
            }
            _ => {}
        }
    }
    None
}

fn encode(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char);
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

fn post(url: &str, form: &[(String, String)]) -> Result<String, WorkshopError> {
    let response = ureq::post(url)
        .config()
        .https_only(true)
        .max_redirects(5)
        .timeout_global(Some(Duration::from_secs(15)))
        .build()
        .send_form(form.iter().map(|(key, value)| (key.as_str(), value.as_str())))
        .map_err(|error| WorkshopError::Request(error.to_string()))?;
    response.into_body().read_to_string().map_err(|error| WorkshopError::Request(error.to_string()))
}

fn item_from(value: &Value) -> Option<WorkshopItem> {
    let id = value.get("publishedfileid")?.as_str()?.to_owned();
    if id.is_empty() {
        return None;
    }
    let text = |name: &str| value.get(name).and_then(Value::as_str).unwrap_or_default().to_owned();
    let number = |name: &str| {
        value.get(name).map_or(0, |field| {
            field
                .as_u64()
                .or_else(|| field.as_str().and_then(|text| text.parse().ok()))
                .unwrap_or(0)
        })
    };
    let short = text("short_description");
    let description = if short.is_empty() { text("description") } else { short };
    let tags = value
        .get("tags")
        .and_then(Value::as_array)
        .map(|tags| {
            tags.iter()
                .filter_map(|tag| {
                    tag.get("display_name")
                        .and_then(Value::as_str)
                        .or_else(|| tag.get("tag").and_then(Value::as_str))
                        .map(str::to_owned)
                })
                .collect()
        })
        .unwrap_or_default();

    Some(WorkshopItem {
        id,
        title: text("title"),
        description,
        creator: text("creator"),
        creator_name: None,
        preview_url: text("preview_url"),
        subscriptions: number("subscriptions"),
        file_size: number("file_size"),
        time_updated: number("time_updated"),
        tags,
    })
}
