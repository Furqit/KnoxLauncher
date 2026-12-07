use std::collections::HashMap;
use std::path::{Path, PathBuf};

use walkdir::WalkDir;

use crate::model::{Install, LoaderKind};

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct InstalledMod {
    pub id: String,
    pub name: String,
    pub dir: PathBuf,
    pub workshop_id: Option<u64>,
    pub loader: LoaderKind,
    pub jars: Vec<PathBuf>,
    pub requires: Vec<String>,
    pub incompatible: Vec<String>,
    pub load_after: Vec<String>,
    pub load_before: Vec<String>,
    pub author: Option<String>,
    pub description: Option<String>,
    pub version: Option<String>,
}

impl InstalledMod {
    #[must_use]
    pub fn workshop_matches(&self, id: &str) -> bool {
        self.workshop_id.is_some_and(|workshop| workshop.to_string() == id)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatchSource {
    Direct,
    Title,
    Manual,
}

#[derive(Debug, Clone, Default)]
pub struct WorkshopIndex {
    by_mod: HashMap<String, u64>,
    by_workshop: HashMap<u64, Vec<String>>,
    by_source: HashMap<String, MatchSource>,
}

impl WorkshopIndex {
    #[must_use]
    pub fn build(mods: &[InstalledMod], matched: &HashMap<String, u64>) -> Self {
        let mut index = Self::default();
        for item in mods {
            let (workshop, source) = if let Some(workshop) = item.workshop_id {
                (workshop, MatchSource::Direct)
            } else if let Some(workshop) = matched.get(&item.id).copied() {
                (workshop, MatchSource::Title)
            } else {
                continue;
            };
            index.by_mod.insert(item.id.clone(), workshop);
            index.by_source.insert(item.id.clone(), source);
            index.by_workshop.entry(workshop).or_default().push(item.id.clone());
        }
        index
    }

    #[must_use]
    pub fn workshop_for(&self, mod_id: &str) -> Option<u64> {
        self.by_mod.get(mod_id).copied()
    }

    #[must_use]
    pub fn source_for(&self, mod_id: &str) -> Option<MatchSource> {
        self.by_source.get(mod_id).copied()
    }

    #[must_use]
    pub fn matches(&self, item: &InstalledMod, workshop_id: &str) -> bool {
        self.workshop_for(&item.id).is_some_and(|id| id.to_string() == workshop_id)
    }

    #[must_use]
    pub fn contains(&self, workshop_id: &str) -> bool {
        workshop_id.parse::<u64>().ok().is_some_and(|id| self.by_workshop.contains_key(&id))
    }

    #[must_use]
    pub fn mods_for(&self, workshop_id: &str) -> &[String] {
        workshop_id
            .parse::<u64>()
            .ok()
            .and_then(|id| self.by_workshop.get(&id))
            .map_or(&[], Vec::as_slice)
    }
}

#[must_use]
pub fn discover(install: &Install) -> Vec<InstalledMod> {
    let game_build = game_build_major(install);
    let mut mods = Vec::new();
    for (root, workshop_id) in mod_roots(install) {
        if let Some(found) = load_mod(&root, workshop_id, game_build) {
            mods.push(found);
        }
    }
    mods.sort_by(|a, b| a.id.cmp(&b.id));
    crate::installer::dedupe(mods)
}

pub(crate) fn load(root: &Path, workshop_id: Option<u64>) -> Option<InstalledMod> {
    load_mod(root, workshop_id, None)
}

fn game_build_major(install: &Install) -> Option<u64> {
    if let Some(version) =
        crate::loaders::jar_implementation_version(&install.game_dir.join("projectzomboid.jar"))
        && let Some(major) = major_from_text(&version)
    {
        return Some(major);
    }
    if let Ok(text) = std::fs::read_to_string(install.game_dir.join("version.txt"))
        && let Some(major) = major_from_text(&text)
    {
        return Some(major);
    }
    if let Ok(text) = std::fs::read_to_string(install.game_dir.join("ProjectZomboid64.json"))
        && let Ok(value) = serde_json::from_str::<serde_json::Value>(&text)
        && let Some(version) = value.get("version")
        && let Some(major) = version.as_str().and_then(major_from_text).or_else(|| version.as_u64())
    {
        return Some(major);
    }
    None
}

fn major_from_text(text: &str) -> Option<u64> {
    let text = text.trim();
    let text = text.split_once('=').map_or(text, |(_, value)| value.trim());
    let digits: String = text.chars().take_while(|ch| ch.is_ascii_digit()).collect();
    digits.parse().ok()
}

fn push_child_dirs(
    entries: std::fs::ReadDir,
    workshop_id: Option<u64>,
    roots: &mut Vec<(PathBuf, Option<u64>)>,
) {
    for entry in entries.filter_map(Result::ok) {
        if entry.path().is_dir() {
            roots.push((entry.path(), workshop_id));
        }
    }
}

fn mod_roots(install: &Install) -> Vec<(PathBuf, Option<u64>)> {
    let mut roots = Vec::new();
    let local = install.cache_dir.join("mods");
    if let Ok(entries) = std::fs::read_dir(local) {
        push_child_dirs(entries, None, &mut roots);
    }

    let Some(steamapps) = crate::install::steamapps_root(&install.game_dir) else {
        return roots;
    };
    let content = crate::steam::workshop_content(&steamapps);
    let Ok(items) = std::fs::read_dir(content) else {
        return roots;
    };
    for item in items.filter_map(Result::ok) {
        let item_dir = item.path();
        if !item_dir.is_dir() {
            continue;
        }
        let workshop_id = item_dir
            .file_name()
            .and_then(|name| name.to_str())
            .and_then(|name| name.parse::<u64>().ok())
            .or_else(|| read_workshop_txt(&item_dir.join("workshop.txt")));
        for container in ["mods", "Contents/mods"] {
            let Ok(entries) = std::fs::read_dir(item_dir.join(container)) else {
                continue;
            };
            push_child_dirs(entries, workshop_id, &mut roots);
        }
    }
    roots
}

fn read_workshop_txt(path: &Path) -> Option<u64> {
    let text = std::fs::read_to_string(path).ok()?;
    for line in text.lines() {
        if let Some((key, value)) = line.split_once('=')
            && key.trim() == "id"
            && let Ok(id) = value.trim().parse::<u64>()
        {
            return Some(id);
        }
    }
    None
}

fn choose_version_dir(root: &Path, game_build: Option<u64>) -> Option<PathBuf> {
    let mut candidates: Vec<(Vec<u64>, PathBuf)> = Vec::new();
    let entries = std::fs::read_dir(root).ok()?;
    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        let rank: Vec<u64> = name.split('.').filter_map(|part| part.parse().ok()).collect();
        let Some(major) = rank.first().copied() else {
            continue;
        };
        if let Some(build) = game_build {
            if major != build {
                continue;
            }
        } else if !name.starts_with("42") {
            continue;
        }
        candidates.push((rank, path));
    }
    candidates.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    candidates.pop().map(|(_, path)| path)
}

fn parse_info(text: &str) -> HashMap<String, String> {
    let mut fields = HashMap::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with("//") {
            continue;
        }
        if let Some((key, value)) = line.split_once('=') {
            fields.insert(key.trim().to_ascii_lowercase(), value.trim().to_owned());
        }
    }
    fields
}

fn list_field(fields: &HashMap<String, String>, key: &str) -> Vec<String> {
    fields.get(key).map_or_else(Vec::new, |value| {
        value
            .split(',')
            .map(str::trim)
            .map(|entry| entry.trim_start_matches('\\').trim())
            .filter(|entry| !entry.is_empty())
            .map(str::to_owned)
            .collect()
    })
}

fn jar_plugins(fields: &HashMap<String, String>) -> Vec<String> {
    fields.get("jarplugins").map_or_else(Vec::new, |value| {
        value
            .split([',', ';'])
            .map(str::trim)
            .map(|entry| entry.trim_start_matches('\\').trim())
            .filter(|entry| !entry.is_empty())
            .map(str::to_owned)
            .collect()
    })
}

fn plain_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut depth = 0usize;
    for ch in text.chars() {
        match ch {
            '<' => depth += 1,
            '>' if depth > 0 => depth -= 1,
            _ if depth == 0 => out.push(ch),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn optional_field(fields: &HashMap<String, String>, key: &str) -> Option<String> {
    fields.get(key).cloned().filter(|value| !value.is_empty())
}

fn collect_jars(
    root: &Path,
    version_dir: Option<&Path>,
    javajarfile: Option<&str>,
    plugins: &[String],
) -> Vec<PathBuf> {
    let mut jars = Vec::new();
    if let Some(path) = javajarfile.filter(|path| !path.is_empty()) {
        jars.push(root.join(path));
    }
    for path in plugins {
        jars.push(root.join(path));
    }
    let common = root.join("common");
    for dir in [version_dir, Some(common.as_path()), Some(root)].into_iter().flatten() {
        let media = dir.join("media/java");
        if !media.is_dir() {
            continue;
        }
        for entry in WalkDir::new(media).into_iter().filter_map(Result::ok) {
            if !entry.file_type().is_file()
                || !entry.path().extension().is_some_and(|ext| ext.eq_ignore_ascii_case("jar"))
            {
                continue;
            }
            jars.push(entry.into_path());
        }
    }
    jars.sort();
    jars.dedup();
    jars
}

fn jar_has_metadata(path: &Path) -> bool {
    let Ok(file) = std::fs::File::open(path) else {
        return false;
    };
    let Ok(mut archive) = zip::ZipArchive::new(file) else {
        return false;
    };
    (0..archive.len())
        .any(|index| archive.by_index(index).is_ok_and(|entry| entry.name() == "metadata.yml"))
}

fn detect_loader(
    root: &Path,
    version_dir: Option<&Path>,
    fields: &HashMap<String, String>,
    jars: &[PathBuf],
    plugins: &[String],
) -> LoaderKind {
    if root.join("leaf.mod.json").is_file()
        || version_dir.is_some_and(|dir| dir.join("leaf.mod.json").is_file())
    {
        return LoaderKind::Leaf;
    }
    let requires = list_field(fields, "require");
    if requires.iter().any(|id| id.trim_start_matches('\\').eq_ignore_ascii_case("ZombieBuddy")) {
        return LoaderKind::ZombieBuddy;
    }
    if requires.iter().any(|id| id.trim_start_matches('\\').eq_ignore_ascii_case("Avrix"))
        || !plugins.is_empty()
        || jars.iter().any(|jar| jar_has_metadata(jar))
    {
        return LoaderKind::Avrix;
    }
    LoaderKind::Vanilla
}

fn load_mod(
    root: &Path,
    workshop_id: Option<u64>,
    game_build: Option<u64>,
) -> Option<InstalledMod> {
    let version_dir = choose_version_dir(root, game_build);
    let common = root.join("common");
    let mut fields = HashMap::new();
    let mut found = false;
    for dir in [Some(common.as_path()), version_dir.as_deref()].into_iter().flatten() {
        if let Ok(text) = std::fs::read_to_string(dir.join("mod.info")) {
            fields.extend(parse_info(&text));
            found = true;
        }
    }
    if !found {
        let text = std::fs::read_to_string(root.join("mod.info")).ok()?;
        fields.extend(parse_info(&text));
    }
    let id = optional_field(&fields, "id")?;
    let workshop_id = workshop_id.or_else(|| {
        std::fs::read_to_string(root.join(".knox-workshop-id"))
            .ok()
            .and_then(|text| text.trim().parse::<u64>().ok())
    });
    let plugins = jar_plugins(&fields);
    let jars = collect_jars(
        root,
        version_dir.as_deref(),
        fields.get("javajarfile").map(String::as_str),
        &plugins,
    );
    let loader = detect_loader(root, version_dir.as_deref(), &fields, &jars, &plugins);

    Some(InstalledMod {
        id,
        name: optional_field(&fields, "name").unwrap_or_default(),
        dir: root.to_path_buf(),
        workshop_id,
        loader,
        jars,
        requires: list_field(&fields, "require"),
        incompatible: list_field(&fields, "incompatible"),
        load_after: list_field(&fields, "loadmodafter"),
        load_before: list_field(&fields, "loadmodbefore"),
        author: optional_field(&fields, "author"),
        description: optional_field(&fields, "description").map(|text| plain_text(&text)),
        version: optional_field(&fields, "modversion")
            .or_else(|| optional_field(&fields, "version")),
    })
}
