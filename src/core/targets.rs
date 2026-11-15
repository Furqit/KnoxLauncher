use std::path::{Path, PathBuf};

use crate::model::{Target, TargetKind};

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize)]
pub struct ServerMods {
    pub mods: Vec<String>,
    pub workshop_items: Vec<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum TargetError {
    #[error("cannot read {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("cannot decode {path} as UTF-8")]
    Encoding { path: PathBuf },
}

#[must_use]
pub fn discover(cache_dir: &Path) -> Vec<Target> {
    let mut targets = Vec::new();

    let default_txt = cache_dir.join("mods/default.txt");
    if default_txt.is_file() {
        targets.push(Target {
            path: default_txt,
            kind: TargetKind::NewGame,
            inherits_default: false,
        });
    }

    if let Ok(modes) = std::fs::read_dir(cache_dir.join("Saves")) {
        for mode in modes.filter_map(Result::ok) {
            let mode_dir = mode.path();
            if !mode_dir.is_dir() {
                continue;
            }
            let Some(mode_name) = mode_dir.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            if mode_name == "Multiplayer" {
                continue;
            }
            let Ok(saves) = std::fs::read_dir(&mode_dir) else {
                continue;
            };
            for save in saves.filter_map(Result::ok) {
                let save_dir = save.path();
                if !save_dir.is_dir() {
                    continue;
                }
                let Some(save_name) = save_dir.file_name().and_then(|name| name.to_str()) else {
                    continue;
                };
                let mods_txt = save_dir.join("mods.txt");
                targets.push(Target {
                    path: mods_txt.clone(),
                    kind: TargetKind::Save {
                        mode: mode_name.to_owned(),
                        name: save_name.to_owned(),
                    },
                    inherits_default: !mods_txt.is_file(),
                });
            }
        }
    }

    if let Ok(entries) = std::fs::read_dir(cache_dir.join("Server")) {
        for entry in entries.filter_map(Result::ok) {
            let path = entry.path();
            if !path.is_file()
                || !path
                    .extension()
                    .and_then(|ext| ext.to_str())
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("ini"))
            {
                continue;
            }
            let Some(name) = path.file_stem().and_then(|stem| stem.to_str()).map(str::to_owned)
            else {
                continue;
            };
            targets.push(Target {
                path,
                kind: TargetKind::Server { name },
                inherits_default: false,
            });
        }
    }

    targets.sort_by(|a, b| sort_key(a).cmp(&sort_key(b)).then_with(|| a.path.cmp(&b.path)));
    targets
}

pub fn read_server_ini(path: &Path) -> Result<ServerMods, TargetError> {
    let bytes = std::fs::read(path)
        .map_err(|source| TargetError::Io { path: path.to_path_buf(), source })?;
    let text =
        String::from_utf8(bytes).map_err(|_| TargetError::Encoding { path: path.to_path_buf() })?;

    let mut parsed = ServerMods::default();
    for line in text.lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let entries =
            value.split(';').map(str::trim).filter(|entry| !entry.is_empty()).map(str::to_owned);
        match key.trim() {
            "Mods" => parsed.mods.extend(entries),
            "WorkshopItems" => parsed.workshop_items.extend(entries),
            _ => {}
        }
    }
    Ok(parsed)
}

#[must_use]
pub fn write_server_mods(original: &str, mods: &ServerMods) -> String {
    let eol = if original.contains("\r\n") { "\r\n" } else { "\n" };
    let values = [("Mods", mods.mods.join(";")), ("WorkshopItems", mods.workshop_items.join(";"))];
    let mut seen = [false; 2];
    let mut out = String::with_capacity(original.len() + values[0].1.len() + values[1].1.len());

    for segment in original.split_inclusive('\n') {
        let (text, ending) = if let Some(text) = segment.strip_suffix("\r\n") {
            (text, "\r\n")
        } else if let Some(text) = segment.strip_suffix('\n') {
            (text, "\n")
        } else {
            (segment, "")
        };
        let replaced = text
            .split_once('=')
            .and_then(|(key, _)| values.iter().position(|(name, _)| key.trim() == *name));
        if let Some(index) = replaced {
            seen[index] = true;
            out.push_str(values[index].0);
            out.push('=');
            out.push_str(&values[index].1);
            out.push_str(ending);
        } else {
            out.push_str(segment);
        }
    }

    for (index, (key, value)) in values.iter().enumerate() {
        if seen[index] {
            continue;
        }
        if !out.is_empty() && !out.ends_with('\n') {
            out.push_str(eol);
        }
        out.push_str(key);
        out.push('=');
        out.push_str(value);
        out.push_str(eol);
    }
    out
}

#[must_use]
pub fn sort_key(target: &Target) -> (u8, String, String) {
    match &target.kind {
        TargetKind::NewGame => (0, String::new(), String::new()),
        TargetKind::Save { mode, name } => (1, mode.clone(), name.clone()),
        TargetKind::Server { name } => (2, name.clone(), String::new()),
    }
}
