mod archive;
mod transfer;

use crate::launcher::Launcher;
use anyhow::{Context, Result, bail, ensure};
use archive::{Gci, MAX_GCI, MAX_MODS, MOD_LIMIT};
use base64::{Engine, engine::general_purpose::STANDARD};
use chrono::{DateTime, Local, Utc};
use console_save_systems::raw::edit_image;
use gc_memcard::{BLOCK, CardBuilder, MemoryCard, RESERVED_BLOCKS};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use tempfile::{NamedTempFile, TempDir};

pub use transfer::{Action, Import, Mutation};

const RAW_LIMIT: usize = 16 * 1024 * 1024;
pub const BACKUP_RETENTION: usize = 10;
const VANILLA: &str = "gczelda2";
type ModFiles = BTreeMap<String, Vec<u8>>;

#[cfg(feature = "real-core")]
unsafe extern "C" {
    fn aurora_card_get_type(channel: i32) -> u32;
    fn aurora_card_remount(channel: i32) -> bool;
}

fn valid_name(name: &str) -> bool {
    !matches!(name, "" | "." | "..") && name.len() <= 31
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

pub(crate) fn valid_mod(id: &str) -> bool {
    !id.is_empty() && !id.starts_with('.') && !id.ends_with('.') && !id.contains("..")
        && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'.'))
}

fn mod_version(id: &str) -> String {
    crate::mods::version(id)
}

fn read(path: &Path, limit: usize) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    fs::File::open(path)?.take(limit as u64 + 1).read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= limit, "{} is too large.", path.display());
    Ok(bytes)
}

fn staged(path: &Path, bytes: &[u8]) -> Result<NamedTempFile> {
    let parent = path.parent().context("Missing save directory.")?;
    fs::create_dir_all(parent)?;
    let mut file = NamedTempFile::new_in(parent)?;
    file.write_all(bytes)?;
    file.as_file().sync_all()?;
    Ok(file)
}

fn is_file(path: &Path) -> Result<bool> {
    match path.symlink_metadata() {
        Ok(meta) if meta.is_file() => Ok(true),
        Ok(_) => bail!("Expected a regular file at {}.", path.display()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
    }
}

fn verified_card(bytes: &[u8]) -> Result<MemoryCard> {
    let card = MemoryCard::parse(bytes)?;
    let header = card.header_block();
    let word = |n| u16::from_be_bytes([header[n], header[n + 1]]);
    ensure!(word(0x22) as usize * 16 == card.blocks()
        && gc_memcard::checksum(&header[..0x1fc]) == (word(0x1fc), word(0x1fe)),
        "Invalid memory card header.");
    Ok(card)
}

struct Card {
    id: String,
    path: PathBuf,
    raw: bool,
    image: Option<MemoryCard>,
    mounted: bool,
}

impl Card {
    fn open(launcher: &Launcher) -> Result<Self> {
        ensure!(!launcher.restart_pending(), "Restart required before managing saves.");
        let id = launcher.image.as_ref().context("A disc must be configured before managing saves.")?.id.clone();
        let region = match id.as_bytes().get(3) {
            Some(b'J') => "JAP",
            Some(b'P') => "EUR",
            Some(b'E') => "USA",
            _ => bail!("Unknown memory card region."),
        };
        let base = crate::preferences::directory().context("Data folder unavailable.")?;
        #[cfg(feature = "real-core")]
        let mounted = if launcher.active.is_some() { unsafe { aurora_card_get_type(0) } } else { 0 };
        #[cfg(not(feature = "real-core"))]
        let mounted = 0;
        let raw = match mounted {
            1 => false,
            2 => true,
            _ => launcher.configured["backend.cardFileType"] == 0,
        };
        let path = if raw { base.join(format!("MemoryCardA.{region}.raw")) } else { base.join(region).join("Card A") };
        let mut card = Self { id, path, raw, image: None, mounted: mounted != 0 };
        card.check_idle()?;
        if raw && is_file(&card.path)? {
            card.image = Some(verified_card(&read(&card.path, RAW_LIMIT)?)?);
        }
        card.migrate_legacy(&base.join("mod_saves.json"))?;
        Ok(card)
    }

    fn stem(&self, name: &str) -> String {
        format!("{}-{}-{name}", &self.id[4..], &self.id[..4])
    }

    fn gci_path(&self, name: &str) -> PathBuf {
        self.path.join(format!("{}.gci", self.stem(name)))
    }

    fn sidecar_root(&self) -> PathBuf {
        if self.raw { self.path.with_added_extension("mods") } else { self.path.clone() }
    }

    fn sidecars(&self, name: &str) -> PathBuf {
        let path = self.sidecar_root().join(self.stem(name));
        if self.raw { path } else { path.with_added_extension("mods") }
    }

    fn backup_root(&self) -> PathBuf {
        let base = if self.raw { self.path.parent().unwrap() } else { &self.path };
        base.join("backups")
    }

    fn migrate_legacy(&self, path: &Path) -> Result<()> {
        if !is_file(path)? { return Ok(()); }
        let legacy: Value = serde_json::from_slice(&read(path, MAX_MODS * MOD_LIMIT)?)?;
        ensure!(legacy["version"] == 1, "Unsupported legacy mod save version.");
        let slots = legacy["slots"].as_array().context("Missing legacy mod save slots.")?;
        let mut files = BTreeMap::<String, Value>::new();
        for (slot, entry) in slots.iter().take(3).enumerate() {
            let Some(mods) = entry["mods"].as_object() else { continue };
            for (id, data) in mods {
                if !valid_mod(id) { continue; }
                let Some(blobs) = data.as_object() else { continue };
                for (name, encoded) in blobs {
                    if name.is_empty() || name.len() > 256 || name.contains('\0')
                        || !encoded.as_str().is_some_and(|s| STANDARD.decode(s).is_ok()) { continue; }
                    let value = files.entry(id.clone()).or_insert_with(|| json!({
                        "version": 1, "slots": [{"blobs": {}}, {"blobs": {}}, {"blobs": {}}]
                    }));
                    value["slots"][slot]["blobs"][name] = encoded.clone();
                }
            }
        }
        for (id, value) in files {
            let save = if id == "dev.twilitrealm.randomizer" { "randomizer" } else { VANILLA };
            let dest = self.sidecars(save).join(format!("{id}.json"));
            if !is_file(&dest)? {
                let bytes = serde_json::to_vec_pretty(&value)?;
                ensure!(bytes.len() <= MOD_LIMIT, "Legacy save for {id} is too large.");
                staged(&dest, &bytes)?.persist_noclobber(dest)?;
            }
        }
        let backup = path.with_added_extension("bak");
        if is_file(&backup)? {
            ensure!(read(&backup, MAX_MODS * MOD_LIMIT)? == read(path, MAX_MODS * MOD_LIMIT)?,
                "An earlier mod_saves.json.bak already exists. Move it before retrying migration.");
            fs::remove_file(path)?;
        } else {
            fs::rename(path, backup)?;
        }
        Ok(())
    }

    fn check_idle(&self) -> Result<()> {
        #[cfg(feature = "real-core")]
        ensure!(!self.mounted || crate::game_api::save_card_idle(), "The memory card is busy. Please try again.");
        Ok(())
    }

    fn refresh(&self, names: &[&str]) -> Result<()> {
        #[cfg(feature = "real-core")]
        if self.mounted {
            ensure!(unsafe { aurora_card_remount(0) }, "The save changed on disk, but the card could not be remounted.");
            for name in names { crate::game_api::invalidate_save(name); }
        }
        Ok(())
    }

    fn index(&self, name: &str) -> Option<usize> {
        self.image.as_ref()?.saves().iter().position(|save|
            save.filename == name && &save.dirent[..6] == self.id.as_bytes())
    }

    fn current(&self, name: &str) -> Result<Option<Gci>> {
        ensure!(valid_name(name), "Invalid save name.");
        let bytes = if self.raw {
            let Some(index) = self.index(name) else { return Ok(None) };
            let save = &self.image.as_ref().unwrap().saves()[index];
            [save.dirent.as_slice(), &save.data].concat()
        } else {
            let path = self.gci_path(name);
            if !is_file(&path)? { return Ok(None); }
            read(&path, MAX_GCI)?
        };
        let save = Gci::parse(bytes)?;
        ensure!(save.matches(&self.id) && save.name == name, "The filename does not match the save data.");
        Ok(Some(save))
    }

    fn mod_files(&self, name: &str) -> Result<ModFiles> {
        Self::read_mod_files(&self.sidecars(name))
    }

    fn read_mod_files(dir: &Path) -> Result<ModFiles> {
        let mut files = ModFiles::new();
        if !dir.try_exists()? { return Ok(files); }
        ensure!(dir.symlink_metadata()?.is_dir(), "Invalid mod save directory.");
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            let id = path.file_name().and_then(|s| s.to_str()).and_then(|s| s.strip_suffix(".json"))
                .filter(|id| valid_mod(id)).context("Unexpected file in mod save directory.")?;
            ensure!(entry.file_type()?.is_file(), "Invalid mod data file: {id}");
            ensure!(files.len() < MAX_MODS, "Too many mod save files.");
            files.insert(id.to_owned(), read(&path, MOD_LIMIT)?);
        }
        Ok(files)
    }

    fn names(&self) -> Result<BTreeSet<String>> {
        let mut names = BTreeSet::new();
        if let Some(card) = &self.image {
            for save in card.saves() {
                if &save.dirent[..6] == self.id.as_bytes() && valid_name(&save.filename) {
                    ensure!(names.insert(save.filename.clone()), "The card has duplicate saves.");
                }
            }
        }
        let prefix = self.stem("");
        let root = self.sidecar_root();
        if root.try_exists()? {
            for entry in fs::read_dir(root)? {
                let entry = entry?;
                let file = entry.file_name();
                let Some(tail) = file.to_str().and_then(|s| s.strip_prefix(&prefix)) else { continue };
                let kind = entry.file_type()?;
                let name = if kind.is_dir() {
                    if self.raw { Some(tail) } else { tail.strip_suffix(".mods") }
                } else if kind.is_file() && !self.raw { tail.strip_suffix(".gci") } else { None };
                if let Some(name) = name.filter(|s| valid_name(s)) { names.insert(name.into()); }
            }
        }
        Ok(names)
    }

    fn backups(&self) -> Result<BTreeMap<String, Vec<Backup>>> {
        let root = self.backup_root();
        let mut result = BTreeMap::<String, Vec<Backup>>::new();
        if !root.try_exists()? { return Ok(result); }
        let prefix = self.stem("");
        for entry in fs::read_dir(root)? {
            let entry = entry?;
            if !entry.file_type()?.is_file() { continue; }
            let filename = entry.file_name();
            let Some(rest) = filename.to_str().and_then(|s| s.strip_prefix(&prefix))
                .and_then(|s| s.strip_suffix(".dusksave")) else { continue };
            let rest = match rest.rsplit_once('-') {
                Some((base, suffix)) if suffix.parse::<u32>().is_ok() => base,
                _ => rest,
            };
            let Some((name, stamp)) = rest.rsplit_once('-') else { continue };
            if !valid_name(name) || chrono::NaiveDateTime::parse_from_str(stamp, "%Y%m%dT%H%M%SZ").is_err() { continue; }
            let modified = DateTime::<Local>::from(entry.metadata()?.modified()?);
            result.entry(name.into()).or_default().push(Backup { path: entry.path(), modified });
        }
        for backups in result.values_mut() {
            backups.sort_by(|a, b| b.modified.cmp(&a.modified).then_with(|| b.path.cmp(&a.path)));
        }
        Ok(result)
    }

    fn backup(&self, save: &Gci, mods: &ModFiles) -> Result<()> {
        let root = self.backup_root();
        let prefix = format!("{}-{}", self.stem(&save.name), Utc::now().format("%Y%m%dT%H%M%SZ"));
        let mut target = root.join(format!("{prefix}.dusksave"));
        for n in 1.. {
            if !target.try_exists()? { break; }
            target = root.join(format!("{prefix}-{n}.dusksave"));
        }
        staged(&target, &archive::pack(save, mods)?)?.persist_noclobber(&target)?;
        if let Some(backups) = self.backups()?.remove(&save.name) {
            let mut old: Vec<_> = backups.into_iter().filter(|b| b.path != target).collect();
            let keep = BACKUP_RETENTION.saturating_sub(1);
            if old.len() > keep {
                for entry in old.drain(keep..) {
                    fs::remove_file(entry.path)?;
                }
            }
        }
        Ok(())
    }

    fn write_image(&self, bytes: &[u8]) -> Result<()> {
        verified_card(bytes)?;
        let file = staged(&self.path, bytes)?;
        self.check_idle()?;
        if let Some(old) = &self.image {
            ensure!(read(&self.path, RAW_LIMIT)? == old.image(), "The memory card changed during the operation.");
            self.check_idle()?;
            file.persist(&self.path)?;
        } else {
            file.persist_noclobber(&self.path)?;
        }
        Ok(())
    }

    fn write_save(&self, name: &str, old: Option<&Gci>, next: Option<&Gci>) -> Result<()> {
        if self.raw {
            if old.is_none() && next.is_none() {
                return Ok(());
            }
            let empty;
            let card = if let Some(card) = &self.image { card } else {
                let mut builder = CardBuilder::new();
                builder.capacity(RAW_LIMIT - RESERVED_BLOCKS * BLOCK).shift_jis(self.id.as_bytes()[3] == b'J');
                empty = verified_card(&builder.build()?)?;
                &empty
            };
            let bytes = edit_image(card, self.index(name), next.map(|s| s.bytes.as_slice()))?;
            return self.write_image(&bytes);
        }
        let path = self.gci_path(name);
        let file = next.map(|save| staged(&path, &save.bytes)).transpose()?;
        self.check_idle()?;
        if let Some(previous) = old {
            ensure!(read(&path, MAX_GCI)? == previous.bytes, "The save changed during the operation.");
            if let Some(file) = file { file.persist(path)?; } else { fs::remove_file(path)?; }
        } else if let Some(file) = file {
            file.persist_noclobber(path)?;
        } else {
            bail!("There is no save file to delete.");
        }
        Ok(())
    }

    fn backup_before_change(&self, name: &str, old: Option<&Gci>, previous: &ModFiles, next: Option<&ModFiles>) -> Result<()> {
        if let Some(current) = old {
            self.backup(current, previous)?;
        } else if !previous.is_empty() && next.is_some_and(|files| files != previous) {
            bail!("Cannot back up mod data for {name} without its save. Keep existing mod data to continue.");
        }
        Ok(())
    }

    fn replace(&self, name: &str, save: Option<&Gci>, mods: Option<&ModFiles>) -> Result<()> {
        self.check_idle()?;
        let old = self.current(name)?;
        let previous = self.mod_files(name)?;
        if let Some(save) = save {
            ensure!(save.matches(&self.id) && save.name == name, "The save does not match the destination.");
        }
        self.backup_before_change(name, old.as_ref(), &previous, mods)?;
        let mut changes = Vec::new();
        if let Some(mods) = mods && mods != &previous {
            changes.push(SidecarChange::stage(self.sidecars(name), mods, previous)?);
        }
        with_sidecars(changes, || self.write_save(name, old.as_ref(), save))?;
        self.refresh(&[name])
    }
}

struct SidecarChange {
    destination: PathBuf,
    previous: ModFiles,
    work: TempDir,
    moved: bool,
    installed: bool,
}

impl SidecarChange {
    fn stage(destination: PathBuf, files: &ModFiles, previous: ModFiles) -> Result<Self> {
        let parent = destination.parent().unwrap();
        fs::create_dir_all(parent)?;
        let work = TempDir::new_in(parent)?;
        if !files.is_empty() {
            let next = work.path().join("next");
            fs::create_dir(&next)?;
            for (id, bytes) in files {
                ensure!(valid_mod(id), "Invalid mod ID.");
                let mut file = fs::File::create_new(next.join(format!("{id}.json")))?;
                file.write_all(bytes)?;
                file.sync_all()?;
            }
        }
        Ok(Self { destination, previous, work, moved: false, installed: false })
    }

    fn install(&mut self) -> Result<()> {
        let previous = self.work.path().join("previous");
        if self.destination.try_exists()? {
            ensure!(self.destination.symlink_metadata()?.is_dir(), "Invalid sidecar directory.");
            fs::rename(&self.destination, &previous)?;
            self.moved = true;
        }
        ensure!(Card::read_mod_files(&previous)? == self.previous, "Mod data changed during the operation.");
        let next = self.work.path().join("next");
        if next.try_exists()? {
            fs::rename(next, &self.destination)?;
            self.installed = true;
        }
        Ok(())
    }

    fn rollback(&self) -> Result<()> {
        if self.installed { fs::rename(&self.destination, self.work.path().join("next"))?; }
        if self.moved { fs::rename(self.work.path().join("previous"), &self.destination)?; }
        Ok(())
    }
}

fn with_sidecars(mut changes: Vec<SidecarChange>, commit: impl FnOnce() -> Result<()>) -> Result<()> {
    let result = changes.iter_mut().try_for_each(SidecarChange::install).and_then(|_| commit());
    if let Err(error) = result {
        let mut failures = Vec::new();
        for change in changes.into_iter().rev() {
            if let Err(e) = change.rollback() {
                failures.push(format!("{}: {e}", change.work.keep().display()));
            }
        }
        if !failures.is_empty() { bail!("{error}\nPrevious mod data retained at {}", failures.join(", ")); }
        return Err(error);
    }
    Ok(())
}

pub struct Backup {
    pub path: PathBuf,
    pub modified: DateTime<Local>,
}

pub struct Entry {
    pub name: String,
    pub label: String,
    pub registered: bool,
    pub summary: Option<String>,
    pub mods: Vec<(String, String, usize)>,
    pub backups: Vec<Backup>,
}

pub struct Library {
    pub entries: Vec<Entry>,
    pub has_image: bool,
}

pub fn snapshot(launcher: &Launcher) -> Result<Library> {
    let card = Card::open(launcher)?;
    let mut backups = card.backups()?;
    let mut names = card.names()?;
    names.extend(backups.keys().cloned());
    let mut modes: Vec<(String, String, bool)> = Vec::new();
    for (_, label, name) in launcher.modes() {
        if modes.iter().any(|(existing, _, _)| existing == name) { continue; }
        names.remove(name);
        modes.push((name.to_owned(), label.to_owned(), true));
    }
    modes.extend(names.into_iter().map(|name| (name.clone(), name, false)));
    let mut entries = Vec::new();
    for (name, label, registered) in modes {
        let summary = card.current(&name)?.map(|save| {
            let date = DateTime::from_timestamp(946_684_800 + i64::from(save.modified), 0).unwrap().with_timezone(&Local);
            format!("{} KiB · Modified {}", save.bytes.len().div_ceil(1024), date.format("%Y-%m-%d %H:%M"))
        });
        let mods = card.mod_files(&name)?.into_iter().map(|(id, data)| {
            let version = mod_version(&id);
            (id, version, data.len())
        }).collect();
        let backups = backups.remove(&name).unwrap_or_default();
        entries.push(Entry { name, label, registered, summary, mods, backups });
    }
    Ok(Library { entries, has_image: card.image.is_some() })
}
