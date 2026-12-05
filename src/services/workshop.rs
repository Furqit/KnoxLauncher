use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;
use sha2::{Digest as _, Sha256};

pub const APP_ID: u32 = 108_600;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WorkshopItem {
    pub id: String,
    pub title: String,
    pub description: String,
    pub creator: String,
    pub creator_name: Option<String>,
    pub preview_url: String,
    pub subscriptions: u64,
    pub favorited: u64,
    pub views: u64,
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
    #[error("curl is not available")]
    NoCurl,
    #[error("Steam returned no data")]
    Empty,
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
    let mut url = format!(
        "https://steamcommunity.com/workshop/browse/?appid={APP_ID}&section=readytouseitems&numperpage={PAGE_SIZE}&p={page}"
    );
    if !searching {
        url.push_str("&browsesort=");
        url.push_str(sort.value());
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
    parse_browse(&html)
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
    times.insert(id.to_owned(), now);
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(text) = serde_json::to_string(&times) {
        let _ = crate::store::atomic_write(&path, text.as_bytes());
    }
}

fn numeric_id(id: &str) -> bool {
    !id.is_empty() && id.bytes().all(|value| value.is_ascii_digit())
}

#[must_use]
pub fn preview_path(id: &str) -> Option<PathBuf> {
    if !numeric_id(id) {
        return None;
    }
    crate::settings::config_dir().map(|dir| dir.join("cache/thumbs").join(format!("{id}.jpg")))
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
    thumbnail_path(id)
        .filter(|path| path.is_file())
        .or_else(|| preview_path(id).filter(|path| path.is_file()))
}

#[must_use]
pub fn thumbnail_ready(id: &str) -> bool {
    thumbnail_path(id).is_some_and(|path| preview_ready(&path))
        || preview_path(id).is_some_and(|path| preview_ready(&path))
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

fn preview_url_allowed(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let host = rest
        .split('/')
        .next()
        .unwrap_or_default()
        .split(':')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    ["steamusercontent.com", "steamstatic.com", "akamaihd.net"]
        .iter()
        .any(|suffix| host == *suffix || host.ends_with(&format!(".{suffix}")))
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
    (len > 1024 || (svg && len > 64))
        && (svg
            || head.starts_with(&[0xff, 0xd8, 0xff])
            || head.starts_with(&[0x89, 0x50, 0x4e, 0x47])
            || (head.starts_with(b"RIFF") && head.get(8..12) == Some(b"WEBP"))
            || head.starts_with(b"GIF8"))
}

fn description_image_allowed(url: &str) -> bool {
    if url.len() > 2048 {
        return false;
    }
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let host = rest
        .split('/')
        .next()
        .unwrap_or_default()
        .split(':')
        .next()
        .unwrap_or_default()
        .trim_start_matches('[')
        .trim_end_matches(']')
        .to_ascii_lowercase();
    if host.is_empty()
        || host == "localhost"
        || host == "::1"
        || host.ends_with(".local")
        || host.starts_with("127.")
        || host.starts_with("10.")
        || host.starts_with("192.168.")
        || host.starts_with("169.254.")
    {
        return false;
    }
    if let Some(octet) = host
        .strip_prefix("172.")
        .and_then(|rest| rest.split('.').next())
        .and_then(|value| value.parse::<u8>().ok())
        && (16..=31).contains(&octet)
    {
        return false;
    }
    true
}

#[must_use]
pub fn description_image_path(url: &str) -> Option<PathBuf> {
    if !description_image_allowed(url) {
        return None;
    }
    let mut hasher = Sha256::new();
    hasher.update(url.as_bytes());
    let name = hasher.finalize().iter().map(|byte| format!("{byte:02x}")).collect::<String>();
    crate::settings::config_dir()
        .map(|dir| dir.join("cache/description").join(format!("{name}.img")))
}

pub fn download_description_images(urls: &[String]) {
    let mut seen = std::collections::HashSet::new();
    let mut queued: Vec<(PathBuf, PathBuf, String)> = Vec::new();
    for url in urls {
        if queued.len() >= 8 || !seen.insert(url.clone()) {
            continue;
        }
        let Some(path) = description_image_path(url) else {
            continue;
        };
        if preview_ready(&path) {
            continue;
        }
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let temp = path.with_extension("download");
        let _ = std::fs::remove_file(&temp);
        queued.push((path, temp, url.clone()));
    }
    for chunk in queued.chunks(8) {
        std::thread::scope(|scope| {
            for (path, temp, url) in chunk {
                scope.spawn(move || {
                    let ok = Command::new("curl")
                        .args([
                            "-sS",
                            "-f",
                            "--max-time",
                            "15",
                            "--max-filesize",
                            "20971520",
                            "--proto",
                            "=https",
                            "-o",
                        ])
                        .arg(temp)
                        .arg("--")
                        .arg(url)
                        .status()
                        .is_ok_and(|status| status.success());
                    if ok && preview_ready(temp) {
                        let _ = std::fs::rename(temp, path);
                    } else {
                        let _ = std::fs::remove_file(temp);
                    }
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

fn preview_job(item: &WorkshopItem) -> Option<(PathBuf, PathBuf, String)> {
    if item.preview_url.is_empty() || !preview_url_allowed(&item.preview_url) {
        return None;
    }
    let path = thumbnail_path(&item.id)?;
    if preview_ready(&path) {
        return None;
    }
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let temp = path.with_extension("download");
    let _ = std::fs::remove_file(&temp);
    Some((path, temp, thumbnail_url(&item.preview_url)))
}

fn fetch_preview(path: &Path, temp: &Path, url: &str) -> bool {
    let ok = Command::new("curl")
        .args([
            "-sS",
            "-f",
            "--max-time",
            "20",
            "--max-filesize",
            "20971520",
            "--proto",
            "=https",
            "-o",
        ])
        .arg(temp)
        .arg("--")
        .arg(url)
        .status()
        .is_ok_and(|status| status.success());
    if ok && preview_ready(temp) {
        let _ = std::fs::rename(temp, path);
        true
    } else {
        let _ = std::fs::remove_file(temp);
        false
    }
}

pub fn download_preview(item: &WorkshopItem) -> bool {
    preview_job(item).is_some_and(|(path, temp, url)| fetch_preview(&path, &temp, &url))
}

pub fn download_previews(items: &[WorkshopItem]) {
    let queued: Vec<(PathBuf, PathBuf, String)> = items.iter().filter_map(preview_job).collect();
    for chunk in queued.chunks(8) {
        std::thread::scope(|scope| {
            for (path, temp, url) in chunk {
                scope.spawn(move || {
                    fetch_preview(path, temp, url);
                });
            }
        });
    }
}

pub fn details(ids: &[String]) -> Result<Vec<WorkshopItem>, WorkshopError> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    if ids.iter().any(|id| !numeric_id(id)) {
        return Err(WorkshopError::Request("invalid Workshop item id".to_owned()));
    }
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
    let limit = rest.find("<!-- created by").unwrap_or(rest.len()).min(40_000);
    let end = rest[..limit].char_indices().last().map_or(0, |(index, ch)| index + ch.len_utf8());
    let block = &rest[..end];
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

pub fn cache_path() -> Option<PathBuf> {
    crate::settings::config_dir().map(|dir| dir.join("cache/browse.json"))
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct BrowseCache {
    pub key: String,
    pub items: Vec<WorkshopItem>,
    pub total: u64,
    pub saved_at: u64,
}

pub fn load_browse_cache() -> Option<BrowseCache> {
    let path = cache_path()?;
    let text = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&text).ok()
}

pub fn save_browse_cache(key: &str, items: &[WorkshopItem], total: u64) {
    let Some(path) = cache_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let saved_at = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs());
    let cache = BrowseCache { key: key.to_owned(), items: items.to_vec(), total, saved_at };
    if let Ok(text) = serde_json::to_string(&cache) {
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
    let spec = crate::platform::open_url(crate::platform::current(), url);
    let _ = spec.spawn();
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
    let url = format!("https://steamcommunity.com/profiles/{id}/?xml=1");
    let found = get(&url).ok().and_then(|body| {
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
    if let Ok(mut cache) = cache.lock() {
        cache.insert(id.to_owned(), found.clone());
    }
    found
}

fn get(url: &str) -> Result<String, WorkshopError> {
    let output = Command::new("curl")
        .args([
            "-sS",
            "-f",
            "--compressed",
            "--max-time",
            "20",
            "--connect-timeout",
            "5",
            "--retry",
            "2",
            "--retry-delay",
            "1",
            "--retry-all-errors",
            "-A",
            "Mozilla/5.0",
        ])
        .arg(url)
        .output()
        .map_err(|_| WorkshopError::NoCurl)?;
    if !output.status.success() {
        return Err(WorkshopError::Request(
            String::from_utf8_lossy(&output.stderr).trim().to_owned(),
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn parse_browse(html: &str) -> Result<(Vec<WorkshopItem>, u64), WorkshopError> {
    let text = html.replace("\\\"", "\"").replace("\\\\", "\\");
    let marker = "\"results\":[";
    let at = text.find(marker).ok_or(WorkshopError::Empty)?;
    let start = at + marker.len() - 1;
    let end = array_end(&text, start).ok_or(WorkshopError::Empty)?;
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
    let mut command = Command::new("curl");
    command.arg("-sS").arg("-f").arg("--max-time").arg("15").arg("-X").arg("POST");
    for (key, value) in form {
        command.arg("--data-urlencode").arg(format!("{key}={value}"));
    }
    command.arg(url);
    let output = command.output().map_err(|_| WorkshopError::NoCurl)?;
    if !output.status.success() {
        return Err(WorkshopError::Request(
            String::from_utf8_lossy(&output.stderr).trim().to_owned(),
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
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
        favorited: number("favorited"),
        views: number("views"),
        file_size: number("file_size"),
        time_updated: number("time_updated"),
        tags,
    })
}
