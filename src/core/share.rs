use std::io::{self, Read, Write};

use crate::model::LoaderKind;
use crate::mods::InstalledMod;
use crate::profiles::ModProfile;

const MAGIC: &[u8; 4] = b"KNOX";
const VERSION: u8 = 1;
const LIMIT: u64 = 64 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShareEntry {
    Workshop { item: u32, submod: u32 },
    Explicit { index: u32 },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SharedProfile {
    pub name: String,
    pub loader: LoaderKind,
    pub workshop_ids: Vec<String>,
    pub mods: Vec<String>,
    pub order: Option<Vec<ShareEntry>>,
    pub counts: Vec<u32>,
    pub hashes: Vec<u32>,
}

impl SharedProfile {
    #[must_use]
    pub fn from_profile(profile: ModProfile) -> Self {
        Self {
            name: profile.name,
            loader: profile.loader,
            workshop_ids: profile.workshop_ids,
            mods: profile.mods,
            order: None,
            counts: Vec::new(),
            hashes: Vec::new(),
        }
    }

    #[must_use]
    pub fn to_profile(&self) -> ModProfile {
        ModProfile {
            id: String::new(),
            name: self.name.clone(),
            loader: self.loader,
            mods: self.mods.clone(),
            workshop_ids: self.workshop_ids.clone(),
            last_used: None,
            description: None,
        }
    }

    #[must_use]
    pub fn deferred(&self) -> bool {
        self.order.is_some()
    }
}

struct Built {
    workshop_ids: Vec<String>,
    counts: Vec<u32>,
    hashes: Vec<u32>,
    mods: Vec<String>,
    order: Vec<ShareEntry>,
}

pub fn encode(profile: &ModProfile, installed: &[InstalledMod]) -> io::Result<String> {
    let built = build(profile, installed)?;
    let mut payload = Vec::new();
    put_bytes(&mut payload, profile.name.as_bytes());
    payload.push(loader_byte(profile.loader));
    put_varint(&mut payload, built.workshop_ids.len() as u64);
    let mut previous = 0u64;
    for id in &built.workshop_ids {
        let value = id.parse::<u64>().map_err(|_| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("that profile contains an invalid Workshop id: {id}"),
            )
        })?;
        put_varint(&mut payload, value.saturating_sub(previous));
        previous = value;
    }
    for count in &built.counts {
        put_varint(&mut payload, u64::from(*count));
    }
    for hash in &built.hashes {
        payload.extend_from_slice(&hash.to_le_bytes());
    }
    put_varint(&mut payload, built.mods.len() as u64);
    for id in &built.mods {
        put_bytes(&mut payload, id.as_bytes());
    }
    put_varint(&mut payload, built.order.len() as u64);
    for entry in &built.order {
        match entry {
            ShareEntry::Workshop { item, submod } => {
                payload.push(0);
                put_varint(&mut payload, u64::from(*item));
                put_varint(&mut payload, u64::from(*submod));
            }
            ShareEntry::Explicit { index } => {
                payload.push(1);
                put_varint(&mut payload, u64::from(*index));
            }
        }
    }
    let mut writer = brotli::CompressorWriter::new(Vec::new(), 4096, 11, 22);
    writer.write_all(&payload)?;
    let compressed = writer.finish()?;
    let mut packed = Vec::with_capacity(compressed.len() + 5);
    packed.extend_from_slice(MAGIC);
    packed.push(VERSION);
    packed.extend_from_slice(&compressed);
    use base64::Engine as _;
    Ok(base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(packed))
}

fn item_hash(ids: &[&str]) -> u32 {
    let mut hash = 2_166_136_261u32;
    for id in ids {
        for byte in id.bytes() {
            hash ^= u32::from(byte);
            hash = hash.wrapping_mul(16_777_619);
        }
        hash ^= 0xff;
        hash = hash.wrapping_mul(16_777_619);
    }
    hash
}

fn build(profile: &ModProfile, installed: &[InstalledMod]) -> io::Result<Built> {
    let mut workshop_ids = profile.workshop_ids.clone();
    for id in &profile.mods {
        if let Some(item) = installed.iter().find(|item| &item.id == id)
            && let Some(workshop) = item.workshop_id
        {
            workshop_ids.push(workshop.to_string());
        }
    }
    workshop_ids.sort_by_key(|id| id.parse::<u64>().unwrap_or(0));
    workshop_ids.dedup();
    for id in &workshop_ids {
        if !valid_workshop_id(id) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("that profile contains an invalid Workshop id: {id}"),
            ));
        }
    }
    let counts: Vec<u32> = workshop_ids
        .iter()
        .map(|workshop| {
            installed.iter().filter(|item| item.workshop_matches(workshop)).count() as u32
        })
        .collect();
    let hashes: Vec<u32> = workshop_ids
        .iter()
        .map(|workshop| {
            let mut ids: Vec<&str> = installed
                .iter()
                .filter(|item| item.workshop_matches(workshop))
                .map(|item| item.id.as_str())
                .collect();
            ids.sort_unstable();
            item_hash(&ids)
        })
        .collect();
    let mut mods = Vec::new();
    let mut order = Vec::new();
    for id in &profile.mods {
        let entry = installed.iter().find(|item| &item.id == id).and_then(|item| {
            let workshop = item.workshop_id?.to_string();
            let index = workshop_ids.iter().position(|known| known == &workshop)?;
            let mut ids: Vec<&str> = installed
                .iter()
                .filter(|other| other.workshop_matches(&workshop))
                .map(|other| other.id.as_str())
                .collect();
            ids.sort_unstable();
            let submod = ids.iter().position(|known| *known == id)?;
            Some(ShareEntry::Workshop { item: index as u32, submod: submod as u32 })
        });
        if let Some(entry) = entry {
            order.push(entry);
        } else {
            let index = mods.iter().position(|known| known == id).unwrap_or_else(|| {
                mods.push(id.clone());
                mods.len() - 1
            });
            order.push(ShareEntry::Explicit { index: index as u32 });
        }
    }
    Ok(Built { workshop_ids, counts, hashes, mods, order })
}

pub fn decode(text: &str) -> io::Result<SharedProfile> {
    use base64::Engine as _;
    let compact: String = text.chars().filter(|ch| !ch.is_whitespace()).collect();
    let packed = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(&compact)
        .map_err(io::Error::other)?;
    if !packed.starts_with(MAGIC) || packed.get(4) != Some(&VERSION) {
        return Err(invalid("that is not a Knox profile code"));
    }
    decode_payload(&packed[5..])
}

fn decode_payload(compressed: &[u8]) -> io::Result<SharedProfile> {
    let mut reader = io::Read::take(brotli::Decompressor::new(compressed, 4096), LIMIT);
    let mut payload = Vec::new();
    reader.read_to_end(&mut payload)?;
    if payload.len() as u64 >= LIMIT {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "that share code is too large"));
    }
    let mut at = 0usize;
    let name = get_bytes(&payload, &mut at)?;
    let loader = loader_from_byte(
        payload.get(at).copied().ok_or_else(|| invalid("that share code is truncated"))?,
    )?;
    at += 1;
    let workshop_count = get_varint(&payload, &mut at)? as usize;
    let mut workshop_ids = Vec::with_capacity(workshop_count);
    let mut value = 0u64;
    for _ in 0..workshop_count {
        value = value
            .checked_add(get_varint(&payload, &mut at)?)
            .ok_or_else(|| invalid("that share code has an invalid Workshop id"))?;
        workshop_ids.push(value.to_string());
    }
    let mut counts = Vec::with_capacity(workshop_count);
    for _ in 0..workshop_count {
        counts.push(
            u32::try_from(get_varint(&payload, &mut at)?)
                .map_err(|_| invalid("that share code has an invalid Workshop count"))?,
        );
    }
    let mut hashes = Vec::with_capacity(workshop_count);
    for _ in 0..workshop_count {
        let end = at
            .checked_add(4)
            .filter(|end| *end <= payload.len())
            .ok_or_else(|| invalid("that share code is truncated"))?;
        let bytes: [u8; 4] =
            payload[at..end].try_into().map_err(|_| invalid("that share code is truncated"))?;
        hashes.push(u32::from_le_bytes(bytes));
        at = end;
    }
    let mod_count = get_varint(&payload, &mut at)? as usize;
    let mut mods = Vec::with_capacity(mod_count);
    for _ in 0..mod_count {
        mods.push(get_bytes(&payload, &mut at)?);
    }
    let order_count = get_varint(&payload, &mut at)? as usize;
    let mut order = Vec::with_capacity(order_count);
    for _ in 0..order_count {
        let tag =
            payload.get(at).copied().ok_or_else(|| invalid("that share code is truncated"))?;
        at += 1;
        match tag {
            0 => {
                let item = get_varint(&payload, &mut at)? as usize;
                let submod = get_varint(&payload, &mut at)? as usize;
                if item >= workshop_ids.len() {
                    return Err(invalid("that share code references a missing Workshop item"));
                }
                order.push(ShareEntry::Workshop { item: item as u32, submod: submod as u32 });
            }
            1 => {
                let index = get_varint(&payload, &mut at)? as usize;
                if index >= mods.len() {
                    return Err(invalid("that share code references a missing mod"));
                }
                order.push(ShareEntry::Explicit { index: index as u32 });
            }
            _ => return Err(invalid("that share code has an unknown entry")),
        }
    }
    if at != payload.len() {
        return Err(invalid("that share code has trailing data"));
    }
    validate_mods(&mods)?;
    validate_workshop_ids(&workshop_ids)?;
    Ok(SharedProfile { name, loader, workshop_ids, mods, order: Some(order), counts, hashes })
}

pub fn resolve(shared: &SharedProfile, installed: &[InstalledMod]) -> io::Result<Vec<String>> {
    let Some(order) = shared.order.as_ref() else {
        return Ok(dedupe(shared.mods.clone()));
    };
    let mut mods = Vec::new();
    for entry in order {
        let id = match entry {
            ShareEntry::Workshop { item, submod } => {
                let workshop = shared
                    .workshop_ids
                    .get(*item as usize)
                    .ok_or_else(|| invalid("that share code references a missing Workshop item"))?;
                let mut ids: Vec<&str> = installed
                    .iter()
                    .filter(|installed| installed.workshop_matches(workshop))
                    .map(|installed| installed.id.as_str())
                    .collect();
                ids.sort_unstable();
                let expected = shared.counts.get(*item as usize).copied().unwrap_or(0) as usize;
                if expected == 0 || expected != ids.len() {
                    return Err(invalid(
                        "that share code was built for a different version of a Workshop item",
                    ));
                }
                let expected_hash = shared.hashes.get(*item as usize).copied().unwrap_or(0);
                if expected_hash != 0 && expected_hash != item_hash(&ids) {
                    return Err(invalid(
                        "that share code was built for a different version of a Workshop item",
                    ));
                }
                *ids.get(*submod as usize)
                    .ok_or_else(|| invalid("that share code references a missing mod"))?
            }
            ShareEntry::Explicit { index } => shared
                .mods
                .get(*index as usize)
                .ok_or_else(|| invalid("that share code references a missing mod"))?
                .as_str(),
        };
        if !mods.iter().any(|known| known == id) {
            mods.push(id.to_owned());
        }
    }
    Ok(mods)
}

fn loader_byte(loader: LoaderKind) -> u8 {
    match loader {
        LoaderKind::Vanilla => 0,
        LoaderKind::ZombieBuddy => 1,
        LoaderKind::Avrix => 2,
        LoaderKind::Leaf => 3,
    }
}

fn loader_from_byte(byte: u8) -> io::Result<LoaderKind> {
    match byte {
        0 => Ok(LoaderKind::Vanilla),
        1 => Ok(LoaderKind::ZombieBuddy),
        2 => Ok(LoaderKind::Avrix),
        3 => Ok(LoaderKind::Leaf),
        _ => Err(invalid("that share code has an unknown loader")),
    }
}

fn put_varint(out: &mut Vec<u8>, mut value: u64) {
    loop {
        let byte = (value & 0x7f) as u8;
        value >>= 7;
        if value == 0 {
            out.push(byte);
            return;
        }
        out.push(byte | 0x80);
    }
}

fn get_varint(input: &[u8], at: &mut usize) -> io::Result<u64> {
    let mut value = 0u64;
    for shift in (0..64).step_by(7) {
        let byte =
            input.get(*at).copied().ok_or_else(|| invalid("that share code is truncated"))?;
        *at += 1;
        value |= u64::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            return Ok(value);
        }
    }
    Err(invalid("that share code contains an oversized number"))
}

fn put_bytes(out: &mut Vec<u8>, bytes: &[u8]) {
    put_varint(out, bytes.len() as u64);
    out.extend_from_slice(bytes);
}

fn get_bytes(input: &[u8], at: &mut usize) -> io::Result<String> {
    let len = get_varint(input, at)? as usize;
    let end = at
        .checked_add(len)
        .filter(|end| *end <= input.len())
        .ok_or_else(|| invalid("that share code is truncated"))?;
    let text = std::str::from_utf8(&input[*at..end])
        .map_err(|_| invalid("that share code contains invalid text"))?
        .to_owned();
    *at = end;
    Ok(text)
}

fn validate_mods(mods: &[String]) -> io::Result<()> {
    if let Some(bad) = mods.iter().find(|id| !valid_mod_id(id)) {
        return Err(invalid(&format!("that share code contains an invalid mod id: {bad}")));
    }
    Ok(())
}

fn validate_workshop_ids(ids: &[String]) -> io::Result<()> {
    if let Some(bad) = ids.iter().find(|id| !valid_workshop_id(id)) {
        return Err(invalid(&format!("that share code contains an invalid Workshop id: {bad}")));
    }
    Ok(())
}

pub(crate) fn valid_mod_id(id: &str) -> bool {
    !id.is_empty()
        && id.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.'))
}

pub(crate) fn valid_workshop_id(id: &str) -> bool {
    crate::model::is_workshop_id(id)
}

pub(crate) fn dedupe(ids: Vec<String>) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    ids.into_iter().filter(|id| seen.insert(id.clone())).collect()
}

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}
