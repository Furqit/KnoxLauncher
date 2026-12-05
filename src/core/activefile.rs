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

struct Block {
    body_start: usize,
    body_end: usize,
}

struct Scan {
    version: u32,
    mods: Vec<String>,
    maps: Vec<String>,
    mods_block: Option<Block>,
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

fn scan(input: &str) -> Result<Scan, ActiveListError> {
    let mut version = None;
    let mut mods = Vec::new();
    let mut maps = Vec::new();
    let mut mods_block = None;
    let mut maps_header_start = None;
    let mut pending: Option<(&str, usize)> = None;
    let mut open: Vec<Open<'_>> = Vec::new();
    let mut seen: Vec<&str> = Vec::new();

    for (index, line) in lines(input).enumerate() {
        let trimmed = line.text.trim();
        let current = open.last().map_or("", |block| block.name);

        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with("//") {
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
                    mods_block = Some(Block { body_start: block.body_start, body_end: line.start });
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
                "mods" if key.trim() == "mod" => {
                    if let Some((id, _)) = mod_entry(line.text) {
                        mods.push(id);
                    }
                }
                "maps" if key.trim() == "map" => maps.push(value.to_owned()),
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

fn mod_entry(text: &str) -> Option<(String, Option<String>)> {
    let (key, value) = text.trim().split_once('=')?;
    if key.trim() != "mod" {
        return None;
    }
    let comment_at = value.find("//").or_else(|| value.find('#'));
    let (raw_id, comment) = match comment_at {
        Some(at) => (&value[..at], Some(value[at..].trim_end().to_owned())),
        None => (value, None),
    };
    let id = raw_id.trim().trim_end_matches(',').trim();
    if id.is_empty() {
        return None;
    }
    Some((id.to_owned(), comment.filter(|comment| !comment.is_empty())))
}

fn dedupe(ids: &[String]) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    ids.iter().filter(|id| seen.insert(id.as_str())).cloned().collect()
}

pub fn parse(input: &str) -> Result<ActiveList, ActiveListError> {
    let scan = scan(input)?;
    Ok(ActiveList { version: scan.version, mods: dedupe(&scan.mods), maps: scan.maps })
}

pub fn replace_mods(original: &str, mods: &[String]) -> Result<String, ActiveListError> {
    let scan = scan(original)?;
    let eol = eol(original);
    let mods = dedupe(mods);
    let generated: Vec<String> = mods.iter().map(|id| format!("    mod = {id},")).collect();

    if let Some(block) = scan.mods_block {
        let mut entries: Vec<(String, Vec<&str>, Option<String>)> = Vec::new();
        let mut pending: Vec<&str> = Vec::new();
        for line in lines(&original[block.body_start..block.body_end]) {
            if let Some((id, comment)) = mod_entry(line.text) {
                if let Some(entry) = entries.iter_mut().find(|(existing, ..)| existing == &id) {
                    entry.1.append(&mut pending);
                    if entry.2.is_none() {
                        entry.2 = comment;
                    }
                } else {
                    entries.push((id, std::mem::take(&mut pending), comment));
                }
            } else {
                pending.push(line.text);
            }
        }
        let mut body = String::new();
        for id in &mods {
            if let Some((_, leading, comment)) =
                entries.iter().find(|(existing, ..)| existing == id)
            {
                for line in leading {
                    body.push_str(line);
                    body.push_str(eol);
                }
                body.push_str(&format!("    mod = {id},"));
                if let Some(comment) = comment {
                    body.push(' ');
                    body.push_str(comment);
                }
                body.push_str(eol);
            } else {
                body.push_str(&format!("    mod = {id},"));
                body.push_str(eol);
            }
        }
        for line in pending {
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
