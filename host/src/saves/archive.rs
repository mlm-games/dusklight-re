use super::{ModFiles, RAW_LIMIT, mod_version, valid_mod, valid_name};
use anyhow::{Context, Result, ensure};
use chrono::Utc;
use gc_memcard::{BLOCK, ENTRY_LEN};
use serde_json::{Value, json};
use std::io::{Cursor, Read, Write};
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

pub const MOD_LIMIT: usize = 1024 * 1024;
pub const MAX_MODS: usize = 128;
pub const MAX_GCI: usize = RAW_LIMIT + ENTRY_LEN;

pub struct Gci {
    pub name: String,
    pub modified: u32,
    pub bytes: Vec<u8>,
}

impl Gci {
    pub fn parse(bytes: Vec<u8>) -> Result<Self> {
        ensure!((ENTRY_LEN + BLOCK..=MAX_GCI).contains(&bytes.len()), "Invalid GCI length.");
        let blocks = u16::from_be_bytes([bytes[0x38], bytes[0x39]]) as usize;
        ensure!(blocks * BLOCK + ENTRY_LEN == bytes.len(), "Invalid GCI block count.");
        ensure!(bytes[..6].iter().all(u8::is_ascii_graphic), "Invalid GCI disc ID.");
        let name = std::str::from_utf8(bytes[8..40].split(|b| *b == 0).next().unwrap())?;
        ensure!(valid_name(name), "The save contains an unsupported filename.");
        Ok(Self {
            name: name.to_owned(),
            modified: u32::from_be_bytes(bytes[0x28..0x2c].try_into().unwrap()),
            bytes,
        })
    }

    pub fn matches(&self, id: &str) -> bool {
        &self.bytes[..6] == id.as_bytes()
    }

    pub fn compatible(&self, id: &str) -> bool {
        &self.bytes[4..6] == &id.as_bytes()[4..6]
            && matches!(&self.bytes[..3], b"GZ2" | b"RZD")
            && matches!(&id.as_bytes()[..3], b"GZ2" | b"RZD")
    }
}

pub struct Bundle {
    pub save: Gci,
    pub mods: ModFiles,
    pub versions: Vec<String>,
}

pub fn pack(save: &Gci, mods: &ModFiles) -> Result<Vec<u8>> {
    let metadata = json!({
        "version": 1,
        "dusklight": option_env!("DUSK_VERSION").unwrap_or(env!("CARGO_PKG_VERSION")),
        "created": Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string(),
        "mods": mods.keys().map(|id| json!({"id": id, "version": mod_version(id)})).collect::<Vec<_>>(),
    });
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    writer.start_file("save.json", options)?;
    serde_json::to_writer_pretty(&mut writer, &metadata)?;
    writer.start_file("save.gci", options)?;
    writer.write_all(&save.bytes)?;
    for (id, data) in mods {
        writer.start_file(format!("mods/{id}.json"), options)?;
        writer.write_all(data)?;
    }
    Ok(writer.finish()?.into_inner())
}

pub fn unpack(bytes: &[u8]) -> Result<Bundle> {
    let mut zip = ZipArchive::new(Cursor::new(bytes)).context("Invalid save archive.")?;
    let end = bytes.len().checked_sub(22 + zip.comment().len()).context("Missing ZIP directory.")?;
    let count = u16::from_le_bytes([bytes[end + 10], bytes[end + 11]]) as usize;
    ensure!(&bytes[end..end + 4] == b"PK\x05\x06" && count == zip.len() && (2..=MAX_MODS + 2).contains(&count),
        "Invalid or duplicate save archive entries.");
    ensure!(!zip.has_overlapping_files()?, "Overlapping save archive entries.");
    let mut files = ModFiles::new();
    let mut count = 0usize;
    for index in 0..zip.len() {
        let file = zip.by_index(index)?;
        if file.is_dir() { continue; }
        count += 1;
        let name = std::str::from_utf8(file.name_raw())?.to_owned();
        let limit = match name.as_str() {
            "save.gci" => MAX_GCI,
            "save.json" => MOD_LIMIT,
            other => {
                let id = other.strip_prefix("mods/").and_then(|s| s.strip_suffix(".json"));
                ensure!(id.is_some_and(valid_mod), "Invalid mod data path in the save.");
                MOD_LIMIT
            }
        };
        let size = file.size();
        ensure!(file.is_file() && size <= limit as u64, "Invalid or oversized entry: {name}");
        let mut data = Vec::with_capacity(size as usize);
        file.take(size + 1).read_to_end(&mut data)?;
        ensure!(data.len() as u64 == size, "Invalid length for {name}.");
        ensure!(files.insert(name.clone(), data).is_none(), "Duplicate entry: {name}");
    }
    ensure!(count == zip.len(), "Unexpected directory entries in the save archive.");
    let save = Gci::parse(files.remove("save.gci").context("Missing save.gci.")?)?;
    let metadata: Value = serde_json::from_slice(&files.remove("save.json").context("Missing save.json.")?)?;
    ensure!(metadata["version"] == 1 && metadata["dusklight"].is_string() && metadata["created"].is_string(),
        "Unsupported Dusklight save format.");
    let declared = metadata["mods"].as_array().context("Missing mod list.")?;
    ensure!(declared.len() == files.len(), "The mod list does not match the archive.");
    let mut mods = ModFiles::new();
    let mut versions = Vec::new();
    for item in declared {
        let id = item["id"].as_str().filter(|id| valid_mod(id)).context("Invalid mod ID.")?;
        let version = item["version"].as_str().context("Missing mod version.")?;
        ensure!(!mods.contains_key(id), "Duplicate mod entry.");
        let data = files.remove(&format!("mods/{id}.json")).context("Missing or duplicate mod data.")?;
        versions.push(format!("{id} {version}"));
        mods.insert(id.to_owned(), data);
    }
    ensure!(files.is_empty(), "Unexpected entries in the save archive.");
    Ok(Bundle { save, mods, versions })
}
