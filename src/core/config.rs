use std::io;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValueKind {
    Bool,
    Number,
    Text,
}

impl ValueKind {
    #[must_use]
    pub fn of(value: &str) -> Self {
        if value.eq_ignore_ascii_case("true") || value.eq_ignore_ascii_case("false") {
            Self::Bool
        } else if value.parse::<f64>().is_ok_and(f64::is_finite) {
            Self::Number
        } else {
            Self::Text
        }
    }
}

fn read_lines(path: &Path) -> io::Result<Vec<String>> {
    let text = std::fs::read_to_string(path)?;
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    if lines.is_empty() && !text.is_empty() {
        lines.push(String::new());
    }
    Ok(lines)
}

fn save_lines(path: &Path, lines: &[String]) -> io::Result<()> {
    let mut text = lines.join("\n");
    text.push('\n');
    save_guarded(path, text.as_bytes())
}

trait KeyedOption {
    fn key(&self) -> &str;
    fn value(&self) -> &str;
}

fn find_option<T: KeyedOption>(options: &[T], key: &str) -> Option<usize> {
    options.iter().position(|option| option.key() == key)
}

fn option_value<'a, T: KeyedOption>(options: &'a [T], key: &str) -> Option<&'a str> {
    find_option(options, key).and_then(|index| options.get(index)).map(KeyedOption::value)
}

#[derive(Debug, Clone)]
pub struct GameOption {
    pub key: String,
    pub value: String,
    pub kind: ValueKind,
    pub readonly: bool,
    pub(crate) line: usize,
}

impl KeyedOption for GameOption {
    fn key(&self) -> &str {
        &self.key
    }

    fn value(&self) -> &str {
        &self.value
    }
}

#[derive(Debug, Clone)]
pub struct GameSettings {
    path: PathBuf,
    lines: Vec<String>,
    pub options: Vec<GameOption>,
}

impl GameSettings {
    pub fn load(path: &Path) -> io::Result<Self> {
        let lines = read_lines(path)?;
        let mut options = Vec::new();
        for (index, line) in lines.iter().enumerate() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with("//") {
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let key = key.trim().to_owned();
            let value = value.trim().to_owned();
            options.push(GameOption {
                readonly: key.eq_ignore_ascii_case("version"),
                kind: ValueKind::of(&value),
                key,
                value,
                line: index,
            });
        }
        Ok(Self { path: path.to_path_buf(), lines, options })
    }

    #[must_use]
    pub fn find(&self, key: &str) -> Option<usize> {
        find_option(&self.options, key)
    }

    #[must_use]
    pub fn value(&self, key: &str) -> Option<&str> {
        option_value(&self.options, key)
    }

    pub fn set_key(&mut self, key: &str, value: &str) -> io::Result<()> {
        let index = self.find(key).ok_or_else(|| io::Error::other("unknown key"))?;
        self.set(index, value)
    }

    pub fn set(&mut self, index: usize, value: &str) -> io::Result<()> {
        let Some(option) = self.options.get_mut(index) else {
            return Err(io::Error::other("unknown option"));
        };
        if option.readonly {
            return Err(io::Error::other("read only option"));
        }
        option.value = value.to_owned();
        option.kind = ValueKind::of(value);
        if let Some(line) = self.lines.get_mut(option.line) {
            *line = format!("{}={}", option.key, option.value);
        }
        Ok(())
    }

    pub fn save(&self) -> io::Result<()> {
        save_lines(&self.path, &self.lines)
    }
}

fn save_guarded(path: &Path, bytes: &[u8]) -> io::Result<()> {
    crate::store::write_guarded(path, bytes, crate::store::game_running()).map_err(io::Error::other)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModOptionKind {
    Slider,
    Tickbox,
    TextEntry,
    Combobox,
    Keybind,
    Other,
}

impl ModOptionKind {
    #[must_use]
    pub fn parse(value: &str) -> Self {
        match value {
            "slider" => Self::Slider,
            "tickbox" => Self::Tickbox,
            "textentry" => Self::TextEntry,
            "combobox" => Self::Combobox,
            "keybind" => Self::Keybind,
            _ => Self::Other,
        }
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Slider => "slider",
            Self::Tickbox => "tickbox",
            Self::TextEntry => "text",
            Self::Combobox => "choice",
            Self::Keybind => "keybind",
            Self::Other => "value",
        }
    }

    const fn raw(self) -> &'static str {
        match self {
            Self::Slider => "slider",
            Self::Tickbox => "tickbox",
            Self::TextEntry => "textentry",
            Self::Combobox => "combobox",
            Self::Keybind => "keybind",
            Self::Other => "value",
        }
    }
}

#[derive(Debug, Clone)]
pub struct ModOption {
    pub kind: ModOptionKind,
    pub mod_id: String,
    pub key: String,
    pub value: String,
    pub(crate) line: usize,
}

impl KeyedOption for ModOption {
    fn key(&self) -> &str {
        &self.key
    }

    fn value(&self) -> &str {
        &self.value
    }
}

impl ModOption {
    #[must_use]
    pub fn value_kind(&self) -> ValueKind {
        match self.kind {
            ModOptionKind::Tickbox => ValueKind::Bool,
            ModOptionKind::Slider => ValueKind::Number,
            ModOptionKind::TextEntry | ModOptionKind::Keybind | ModOptionKind::Combobox => {
                ValueKind::Text
            }
            ModOptionKind::Other => ValueKind::of(&self.value),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ModSettings {
    path: PathBuf,
    lines: Vec<String>,
    pub options: Vec<ModOption>,
}

impl ModSettings {
    pub fn load(path: &Path) -> io::Result<Self> {
        let lines = read_lines(path)?;
        let mut options = Vec::new();
        for (index, line) in lines.iter().enumerate() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with("//") {
                continue;
            }
            let mut parts = line.splitn(4, '|');
            let (Some(kind), Some(mod_id), Some(key), Some(value)) =
                (parts.next(), parts.next(), parts.next(), parts.next())
            else {
                continue;
            };
            options.push(ModOption {
                kind: ModOptionKind::parse(kind.trim()),
                mod_id: mod_id.trim().to_owned(),
                key: key.trim().to_owned(),
                value: value.trim().to_owned(),
                line: index,
            });
        }
        Ok(Self { path: path.to_path_buf(), lines, options })
    }

    #[must_use]
    pub fn find(&self, key: &str) -> Option<usize> {
        find_option(&self.options, key)
    }

    #[must_use]
    pub fn value(&self, key: &str) -> Option<&str> {
        option_value(&self.options, key)
    }

    pub fn set_key(&mut self, key: &str, value: &str) -> io::Result<()> {
        let index = self.find(key).ok_or_else(|| io::Error::other("unknown key"))?;
        self.set(index, value)
    }

    pub fn set(&mut self, index: usize, value: &str) -> io::Result<()> {
        let Some(option) = self.options.get_mut(index) else {
            return Err(io::Error::other("unknown option"));
        };
        option.value = value.to_owned();
        if let Some(line) = self.lines.get_mut(option.line) {
            *line =
                format!("{}|{}|{}|{}", option.kind.raw(), option.mod_id, option.key, option.value);
        }
        Ok(())
    }

    pub fn save(&self) -> io::Result<()> {
        save_lines(&self.path, &self.lines)
    }

    #[must_use]
    pub fn mods(&self) -> Vec<&str> {
        let mut mods: Vec<&str> = self.options.iter().map(|entry| entry.mod_id.as_str()).collect();
        mods.sort_unstable();
        mods.dedup();
        mods
    }
}

#[must_use]
pub fn game_path(cache_dir: &Path) -> PathBuf {
    cache_dir.join("options.ini")
}

#[must_use]
pub fn mods_path(cache_dir: &Path) -> PathBuf {
    cache_dir.join("Lua/ModOptions.ini")
}

#[must_use]
pub fn pretty_label(key: &str) -> String {
    let mut out = String::with_capacity(key.len() + 8);
    let mut previous_lower = false;
    for ch in key.chars() {
        if ch == '_' || ch == '.' {
            if !out.ends_with(' ') {
                out.push(' ');
            }
            previous_lower = false;
            continue;
        }
        if ch.is_ascii_uppercase() && previous_lower && !out.ends_with(' ') {
            out.push(' ');
        }
        out.push(ch);
        previous_lower = ch.is_ascii_lowercase() || ch.is_ascii_digit();
    }
    let mut chars = out.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => out,
    }
}
