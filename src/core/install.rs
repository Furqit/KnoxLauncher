use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crate::model::{Install, InstallSource, Platform, home_dir};

#[derive(Debug, Clone)]
pub struct DetectEnv {
    pub home: PathBuf,
    pub platform: Platform,
    pub steam_roots: Vec<PathBuf>,
    pub manual: Vec<PathBuf>,
    pub cache_dir: Option<PathBuf>,
}

impl DetectEnv {
    #[must_use]
    pub fn from_system() -> Self {
        let home = home_dir().unwrap_or_default();
        let platform = crate::platform::current();
        let steam_roots = default_steam_roots(&home, platform);

        Self { home, platform, steam_roots, manual: Vec::new(), cache_dir: None }
    }

    pub fn add_platform_roots(&mut self) {
        #[cfg(windows)]
        {
            self.steam_roots.extend(windows_steam_roots());
            self.steam_roots.sort();
            self.steam_roots.dedup();
        }
    }
}

#[must_use]
pub fn default_steam_roots(home: &Path, platform: Platform) -> Vec<PathBuf> {
    match platform {
        Platform::Windows => vec![
            PathBuf::from(r"C:\Program Files (x86)\Steam"),
            PathBuf::from(r"C:\Program Files\Steam"),
        ],
        Platform::Linux => {
            let mut roots = vec![PathBuf::from("/opt/steam"), PathBuf::from("/steam")];
            if !home.as_os_str().is_empty() {
                roots.extend([
                    home.join(".steam/steam"),
                    home.join(".steam/root"),
                    home.join(".local/share/Steam"),
                    home.join(".var/app/com.valvesoftware.Steam/.local/share/Steam"),
                    home.join("Steam"),
                ]);
            }
            roots
        }
    }
}

#[cfg(windows)]
fn windows_steam_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    for (key, name) in [
        (r"HKCU\Software\Valve\Steam", "SteamPath"),
        (r"HKLM\SOFTWARE\WOW6432Node\Valve\Steam", "InstallPath"),
        (r"HKLM\SOFTWARE\Valve\Steam", "InstallPath"),
    ] {
        if let Some(path) = registry_path(key, name) {
            roots.push(path);
        }
    }
    for key in ["ProgramFiles(x86)", "ProgramFiles", "ProgramW6432"] {
        if let Ok(dir) = std::env::var(key) {
            roots.push(PathBuf::from(dir).join("Steam"));
        }
    }
    roots
}

#[cfg(windows)]
fn registry_path(key: &str, name: &str) -> Option<PathBuf> {
    let output =
        std::process::Command::new("reg").args(["query", key, "/v", name]).output().ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    text.lines().find_map(|line| {
        let (_, value) = line.split_once("REG_SZ")?;
        let value = value.trim();
        (!value.is_empty()).then(|| PathBuf::from(value))
    })
}

#[must_use]
pub fn detect_all(env: &DetectEnv) -> Vec<Install> {
    let mut seen = HashSet::new();
    let mut installs = Vec::new();

    for root in &env.steam_roots {
        let mut libraries = vec![root.clone()];
        let vdf = root.join("steamapps/libraryfolders.vdf");
        if let Ok(bytes) = std::fs::read(vdf) {
            let text = String::from_utf8_lossy(&bytes);
            libraries.extend(vdf_paths(&text).into_iter().map(PathBuf::from));
        }
        for library in libraries {
            let source = InstallSource::Steam { library: library.clone() };
            let common = library.join("steamapps/common/ProjectZomboid");
            push_install(&common, &source, env, &mut seen, &mut installs);
        }
    }

    if !env.home.as_os_str().is_empty() {
        for relative in ["GOG Games/Project Zomboid", "Games/Project Zomboid", "Project Zomboid"] {
            push_install(
                &env.home.join(relative),
                &InstallSource::Gog,
                env,
                &mut seen,
                &mut installs,
            );
        }
    }

    #[cfg(windows)]
    {
        if let Some(parent) = env.home.parent() {
            push_install(
                &parent.join("GOG Games/Project Zomboid"),
                &InstallSource::Gog,
                env,
                &mut seen,
                &mut installs,
            );
        }
        for key in ["ProgramFiles(x86)", "ProgramFiles"] {
            if let Ok(dir) = std::env::var(key) {
                push_install(
                    &PathBuf::from(dir).join("GOG Galaxy/Games/Project Zomboid"),
                    &InstallSource::Gog,
                    env,
                    &mut seen,
                    &mut installs,
                );
            }
        }
    }

    for candidate in &env.manual {
        push_install(candidate, &InstallSource::Manual, env, &mut seen, &mut installs);
    }

    installs.sort_by(|a, b| {
        a.game_dir
            .cmp(&b.game_dir)
            .then_with(|| source_rank(&a.source).cmp(&source_rank(&b.source)))
    });
    installs
}

#[must_use]
pub fn find_game_dir(candidate: &Path) -> Option<PathBuf> {
    [
        candidate.to_path_buf(),
        candidate.join("projectzomboid"),
        candidate.join("steamapps/common/ProjectZomboid"),
        candidate.join("steamapps/common/ProjectZomboid/projectzomboid"),
    ]
    .into_iter()
    .find(|dir| dir.join("projectzomboid.jar").is_file())
}

#[must_use]
pub fn steamapps_root(game_dir: &Path) -> Option<PathBuf> {
    game_dir
        .ancestors()
        .find(|dir| {
            dir.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.eq_ignore_ascii_case("steamapps"))
        })
        .map(Path::to_path_buf)
}

fn push_install(
    candidate: &Path,
    source: &InstallSource,
    env: &DetectEnv,
    seen: &mut HashSet<PathBuf>,
    installs: &mut Vec<Install>,
) {
    let Some(game_dir) = find_game_dir(candidate) else {
        return;
    };
    let key = std::fs::canonicalize(&game_dir).unwrap_or_else(|_| game_dir.clone());
    if !seen.insert(key) {
        return;
    }
    let mut source = source.clone();
    if matches!(source, InstallSource::Manual)
        && let Some(steamapps) = steamapps_root(&game_dir)
        && let Some(library) = steamapps.parent()
    {
        source = InstallSource::Steam { library: library.to_path_buf() };
    }
    installs.push(Install {
        game_dir,
        cache_dir: env.cache_dir.clone().unwrap_or_else(|| crate::model::cache_dir_for(&env.home)),
        platform: env.platform,
        source,
    });
}

fn source_rank(source: &InstallSource) -> u8 {
    match source {
        InstallSource::Steam { .. } => 0,
        InstallSource::Gog => 1,
        InstallSource::Manual => 2,
    }
}

fn vdf_paths(text: &str) -> Vec<String> {
    let mut paths = Vec::new();
    let mut chars = text.chars().peekable();
    let mut expect_key = true;
    let mut path_key = false;
    let mut numeric_key = false;

    while let Some(c) = chars.next() {
        match c {
            '"' => {
                let Some(value) = read_quoted(&mut chars) else {
                    break;
                };
                if expect_key {
                    path_key = value.eq_ignore_ascii_case("path");
                    numeric_key = value.parse::<u32>().is_ok();
                    expect_key = false;
                } else {
                    if path_key || (numeric_key && absolute_path(&value)) {
                        paths.push(value);
                    }
                    path_key = false;
                    numeric_key = false;
                    expect_key = true;
                }
            }
            '{' | '}' => expect_key = true,
            '/' if chars.peek().is_some_and(|next| *next == '/') => {
                for c in chars.by_ref() {
                    if c == '\n' {
                        break;
                    }
                }
            }
            _ => {}
        }
    }
    paths
}

fn absolute_path(value: &str) -> bool {
    if value.starts_with('/') {
        return true;
    }
    let bytes = value.as_bytes();
    bytes.len() > 1 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
}

fn read_quoted(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) -> Option<String> {
    let mut value = String::new();
    while let Some(c) = chars.next() {
        match c {
            '"' => return Some(value),
            '\\' => {
                let next = chars.next()?;
                match next {
                    '\\' | '"' | '/' => value.push(next),
                    'n' => value.push('\n'),
                    't' => value.push('\t'),
                    _ => {
                        value.push('\\');
                        value.push(next);
                    }
                }
            }
            _ => value.push(c),
        }
    }
    None
}
