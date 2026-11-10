#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ActiveList {
    pub version: u32,
    pub mods: Vec<String>,
    pub maps: Vec<String>,
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ActiveListError {
    #[error("missing VERSION line")]
    MissingVersion,
    #[error("unsupported VERSION {0}")]
    UnsupportedVersion(u32),
    #[error("duplicate block `{0}`")]
    DuplicateBlock(String),
    #[error("unterminated block `{0}`")]
    UnterminatedBlock(String),
    #[error("malformed line {line}: {text}")]
    MalformedLine { line: usize, text: String },
}

struct Line<'a> {
    text: &'a str,
    start: usize,
    end: usize,
    eol: &'a str,
}

struct Open<'a> {
    name: &'a str,
    header_start: usize,
    body_start: usize,
}

struct Block<'a> {
    body_start: usize,
    body_end: usize,
    preserved: Vec<&'a str>,
}

struct Scan<'a> {
    version: u32,
    mods: Vec<String>,
    maps: Vec<String>,
    mods_block: Option<Block<'a>>,
    maps_header_start: Option<usize>,
}

fn lines(input: &str) -> impl Iterator<Item = Line<'_>> {
    input.split_inclusive('\n').scan(0usize, |offset, segment| {
        let start = *offset;
        *offset += segment.len();
        let eol = if segment.ends_with("\r\n") {
            "\r\n"
        } else if segment.ends_with('\n') {
            "\n"
        } else {
            ""
        };
        let text = &segment[..segment.len() - eol.len()];
        Some(Line { text, start, end: start + text.len(), eol })
    })
}

fn scan(input: &str) -> Result<Scan<'_>, ActiveListError> {
    let mut version = None;
    let mut mods = Vec::new();
    let mut maps = Vec::new();
    let mut mods_block = None;
    let mut maps_header_start = None;
    let mut pending: Option<(&str, usize)> = None;
    let mut open: Vec<Open<'_>> = Vec::new();
    let mut seen: Vec<&str> = Vec::new();
    let mut preserved: Vec<&str> = Vec::new();

    for (index, line) in lines(input).enumerate() {
        let trimmed = line.text.trim();
        let current = open.last().map_or("", |block| block.name);

        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with("//") {
            if current == "mods" {
                preserved.push(line.text);
            }
            continue;
        }

        if trimmed == "{" {
            let (name, header_start) = pending.take().unwrap_or(("", line.start));
            if !name.is_empty() {
                if seen.contains(&name) {
                    return Err(ActiveListError::DuplicateBlock(name.to_owned()));
                }
                seen.push(name);
            }
            open.push(Open { name, header_start, body_start: line.end + line.eol.len() });
            continue;
        }

        if trimmed == "}" {
            if let Some(block) = open.pop() {
                if block.name == "mods" {
                    mods_block = Some(Block {
                        body_start: block.body_start,
                        body_end: line.start,
                        preserved: std::mem::take(&mut preserved),
                    });
                } else if block.name == "maps" {
                    maps_header_start = Some(block.header_start);
                }
            }
            continue;
        }

        if let Some((key, value)) = trimmed.split_once('=') {
            if open.is_empty() && key.trim() == "VERSION" {
                let raw = value.trim().trim_end_matches(',').trim();
                version = Some(raw.parse::<u32>().map_err(|_| ActiveListError::MalformedLine {
                    line: index + 1,
                    text: line.text.to_owned(),
                })?);
                continue;
            }
            let value = value.trim();
            let value = value.strip_suffix(',').unwrap_or(value).trim();
            match current {
                "mods" if key.trim() == "mod" => mods.push(value.to_owned()),
                "maps" if key.trim() == "map" => maps.push(value.to_owned()),
                "mods" => preserved.push(line.text),
                _ => {}
            }
            continue;
        }

        let bare = !trimmed.contains([',', '=']) && trimmed.split_whitespace().count() == 1;
        pending = bare.then_some((trimmed, line.start));
    }

    let version = version.ok_or(ActiveListError::MissingVersion)?;
    if version != 1 {
        return Err(ActiveListError::UnsupportedVersion(version));
    }
    if let Some(block) = open.last() {
        return Err(ActiveListError::UnterminatedBlock(block.name.to_owned()));
    }

    Ok(Scan { version, mods, maps, mods_block, maps_header_start })
}

fn eol(input: &str) -> &'static str {
    if input.contains("\r\n") { "\r\n" } else { "\n" }
}

pub fn parse(input: &str) -> Result<ActiveList, ActiveListError> {
    let scan = scan(input)?;
    Ok(ActiveList { version: scan.version, mods: scan.mods, maps: scan.maps })
}

pub fn replace_mods(original: &str, mods: &[String]) -> Result<String, ActiveListError> {
    let scan = scan(original)?;
    let eol = eol(original);
    let generated: Vec<String> = mods.iter().map(|id| format!("    mod = {id},")).collect();

    if let Some(block) = scan.mods_block {
        let mut body = String::new();
        for line in &generated {
            body.push_str(line);
            body.push_str(eol);
        }
        for line in block.preserved {
            body.push_str(line);
            body.push_str(eol);
        }
        return Ok(format!(
            "{}{}{}",
            &original[..block.body_start],
            body,
            &original[block.body_end..]
        ));
    }

    let mut inserted = String::new();
    inserted.push_str("mods");
    inserted.push_str(eol);
    inserted.push('{');
    inserted.push_str(eol);
    for line in &generated {
        inserted.push_str(line);
        inserted.push_str(eol);
    }
    inserted.push('}');

    match scan.maps_header_start {
        Some(at) => {
            let prefix = &original[..at];
            inserted.insert_str(0, &separator(prefix, eol));
            inserted.push_str(eol);
            inserted.push_str(eol);
            Ok(format!("{prefix}{inserted}{}", &original[at..]))
        }
        None => {
            inserted.insert_str(0, &separator(original, eol));
            if original.ends_with(eol) {
                inserted.push_str(eol);
            }
            Ok(format!("{original}{inserted}"))
        }
    }
}

fn separator(prefix: &str, eol: &str) -> String {
    let twice = format!("{eol}{eol}");
    if prefix.is_empty() || prefix.ends_with(&twice) {
        String::new()
    } else if prefix.ends_with(eol) {
        eol.to_owned()
    } else {
        twice
    }
}

pub fn toggle_id(ids: &mut Vec<String>, id: &str, enabled: bool) {
    if enabled {
        if !ids.iter().any(|existing| existing.as_str() == id) {
            ids.push(id.to_owned());
        }
    } else {
        ids.retain(|existing| existing.as_str() != id);
    }
}
