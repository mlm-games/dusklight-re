mod catalog;
pub(crate) use catalog::incompatible;

use crate::{Host, gameui::Panel, preferences, saves::valid_mod};
use anyhow::{Context, Result, bail, ensure};
use console_host::transfer::Source;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tempfile::NamedTempFile;

static VERSIONS: Mutex<BTreeMap<String, String>> = Mutex::new(BTreeMap::new());

pub fn version(id: &str) -> String {
    VERSIONS.lock().unwrap().get(id).cloned().unwrap_or_default()
}

pub enum Command {
    Enable(String, bool),
    Remove(String),
    Reload(String),
    Install(String, NamedTempFile),
}

#[derive(Default)]
pub struct Manager {
    catalog: catalog::Requests,
    dirty: bool,
}

fn directory() -> Result<PathBuf> {
    Ok(preferences::directory().context("Data folder unavailable.")?.join("mods"))
}

fn setting(id: &str) -> String {
    format!("mod.{}.enabled", id.replace('_', "__").replace('.', "_"))
}

fn manifest(path: &Path) -> Result<Value> {
    const MAX: u64 = 1024 * 1024;
    let mut data = Vec::new();
    if path.is_dir() {
        fs::File::open(path.join("mod.json"))?.take(MAX + 1).read_to_end(&mut data)?;
    } else {
        let mut archive = zip::ZipArchive::new(fs::File::open(path)?)?;
        ensure!(!archive.has_overlapping_files()?, "Invalid package directory.");
        let file = archive.by_name("mod.json").context("Package has no mod.json.")?;
        ensure!(file.is_file() && file.size() <= MAX, "Invalid mod manifest.");
        file.take(MAX + 1).read_to_end(&mut data)?;
    }
    ensure!(data.len() as u64 <= MAX, "Mod manifest is too large.");
    let mut info: Value = serde_json::from_slice(&data)?;
    let id = info["id"].as_str().filter(|id| valid_mod(id)).context("Invalid mod ID.")?.to_owned();
    if info["name"].as_str().is_none_or(str::is_empty) { info["name"] = json!(id); }
    if info["version"].as_str().is_none_or(str::is_empty) { info["version"] = json!("?"); }
    info["canUninstall"] = json!(path.symlink_metadata()?.is_file());
    info["path"] = json!(path);
    Ok(info)
}

fn package(path: &Path) -> Result<Value> {
    let value = manifest(path)?;
    if path.is_dir() {
        ensure!(value["runtime"].is_null(), "A directory mod cannot use a runtime package.");
        return Ok(value);
    }
    let archive = zip::ZipArchive::new(fs::File::open(path)?)?;
    let mut native = false;
    let mut matching = false;
    for name in archive.file_names() {
        if !name.contains('/') {
            ensure!(![".so", ".dll", ".dylib"].iter().any(|ext| name.to_ascii_lowercase().ends_with(ext)),
                "Native libraries must be in a platform folder.");
        }
        if let Some((platform, file)) = name.strip_prefix("lib/").and_then(|s| s.split_once('/'))
            && matches!(file, "mod.so" | "mod.dll" | "mod.dylib")
        {
            native = true;
            matching |= Some(platform) == catalog::platform() && file == concat_mod_name();
        }
    }
    ensure!(!native || cfg!(native_mods), "Code mods are unavailable in this build.");
    ensure!(!native || matching, "This mod is unavailable on this platform.");
    ensure!(!native || value["runtime"].is_null(), "A mod cannot use both a runtime and native code.");
    Ok(value)
}

fn concat_mod_name() -> &'static str {
    if cfg!(windows) { "mod.dll" } else if cfg!(target_vendor = "apple") { "mod.dylib" } else { "mod.so" }
}

fn parsed_version(item: &Value) -> Option<semver::Version> {
    let version = item["version"].as_str()?;
    semver::Version::parse(version.strip_prefix('v').unwrap_or(version)).ok()
}

fn packages(dir: &Path, configured: &Value) -> Result<Vec<Value>> {
    let mut items = Vec::new();
    if dir.try_exists()? {
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            if !(path.is_dir() && path.join("mod.json").is_file()
                || path.is_file() && path.extension().is_some_and(|ext| ext == "dusk")) { continue; }
            match manifest(&path) {
                Ok(mut info) => {
                    let key = setting(info["id"].as_str().unwrap());
                    info["enabled"] = json!(configured[key].as_bool().unwrap_or(true));
                    items.push(info);
                }
                Err(err) => log::warn!("Invalid mod {}: {err:#}", path.display()),
            }
        }
    }
    items.sort_by(|a, b| a["id"].as_str().cmp(&b["id"].as_str())
        .then_with(|| parsed_version(b).cmp(&parsed_version(a)))
        .then_with(|| a["path"].as_str().cmp(&b["path"].as_str())));
    Ok(items)
}

fn installed(dir: &Path, configured: &Value) -> Result<Value> {
    let mut items = packages(dir, configured)?;
    items.dedup_by(|a, b| a["id"] == b["id"]);
    Ok(json!({"mods":items}))
}

fn apply(dir: &Path, command: Command, config: &Value) -> Result<Vec<PathBuf>> {
    let entries = packages(dir, config)?;
    let mut leftovers = Vec::new();
    match command {
        Command::Install(id, file) => {
            let target = dir.join(format!("{id}.dusk"));
            let mut replaced = Vec::new();
            for entry in entries.iter().filter(|e| e["id"] == id) {
                ensure!(entry["canUninstall"] == true, "Cannot replace a development directory or linked package.");
                let path = PathBuf::from(entry["path"].as_str().unwrap());
                if path != target { replaced.push(path); }
            }
            if target.try_exists()? {
                ensure!(target.symlink_metadata()?.is_file() && manifest(&target)?["id"] == id,
                    "The destination is occupied by a different package.");
                file.persist(&target)?;
            } else {
                file.persist_noclobber(&target)?;
            }
            for old in replaced {
                if !manifest(&old).is_ok_and(|entry| entry["id"] == id) || fs::remove_file(&old).is_err() {
                    leftovers.push(old);
                }
            }
        }
        Command::Remove(id) => {
            let entry = entries.iter().find(|e| e["id"] == id).context("Mod not found.")?;
            ensure!(entry["canUninstall"] == true, "This package cannot be uninstalled.");
            fs::remove_file(entry["path"].as_str().unwrap())?;
        }
        Command::Reload(id) => {
            ensure!(entries.iter().any(|e| e["id"] == id), "This mod could not be reloaded.");
        }
        Command::Enable(..) => bail!("Cannot change a package while installing it."),
    }
    Ok(leftovers)
}

#[cfg(feature = "real-core")]
#[derive(Default)]
struct GameRequests {
    pending: std::collections::VecDeque<Command>,
    running: Option<(Command, Option<crate::ffi_mirror::SharedPtrRet>)>,
    done: Vec<(Command, Result<()>)>,
    snapshot: Option<Value>,
    last_refresh: Option<std::time::Instant>,
    generation: Option<u64>,
}

#[cfg(feature = "real-core")]
static GAME: std::sync::LazyLock<Mutex<GameRequests>> = std::sync::LazyLock::new(Default::default);

#[cfg(feature = "real-core")]
pub fn shutdown_game() {
    *GAME.lock().unwrap() = GameRequests::default();
    VERSIONS.lock().unwrap().clear();
}

#[cfg(feature = "real-core")]
fn check_result(command: &Command, snapshot: &Value) -> Result<()> {
    let id = match command {
        Command::Enable(id, _) | Command::Install(id, _) | Command::Reload(id) => id,
        Command::Remove(_) => return Ok(()),
    };
    let item = snapshot["mods"].as_array().and_then(|mods| mods.iter().find(|m| m["id"] == *id))
        .context("This mod is no longer installed.")?;
    if let Command::Enable(_, enabled) = command {
        ensure!(item["enabled"] == *enabled, "The mod's enabled state did not change.");
    }
    if item["enabled"] == true && item["active"] != true {
        bail!("{}", item["failureReason"].as_str().filter(|s| !s.is_empty())
            .unwrap_or(if item["suspended"] == true { "A required provider is unavailable." } else { "The mod could not be activated." }));
    }
    Ok(())
}

#[cfg(feature = "real-core")]
pub fn sync_game() {
    use crate::game_api as game;
    if !game::mods_initialized() { return; }
    let mut state = GAME.lock().unwrap();
    let completion = state.running.as_ref().and_then(|(_, handle)| match handle {
        Some(operation) => operation.result(),
        None => Some(Ok(())),
    });
    let generation = game::mods_generation();
    if completion.is_some() || state.generation != Some(generation)
        || state.last_refresh.is_none_or(|last| last.elapsed().as_secs() >= 1)
    {
        state.snapshot = game::mods_snapshot();
        state.generation = Some(generation);
        state.last_refresh = Some(std::time::Instant::now());
    }
    if let Some(result) = completion {
        let (request, _) = state.running.take().unwrap();
        let result = result.and_then(|_| check_result(&request, state.snapshot.as_ref().context("Mod loader stopped.")?));
        state.done.push((request, result));
    }
    if state.running.is_none() && let Some(request) = state.pending.pop_front() {
        match game::request_mod(&request) {
            Ok(operation) => state.running = Some((request, operation)),
            Err(error) => state.done.push((request, Err(error))),
        }
    }
}

impl Host {
    fn set_installed(&mut self, snapshot: Value) {
        let mut versions = VERSIONS.lock().unwrap();
        versions.clear();
        if let Some(entries) = snapshot["mods"].as_array() {
            for item in entries {
                if let (Some(id), Some(version)) = (item["id"].as_str(), item["version"].as_str()) {
                    versions.insert(id.into(), version.into());
                }
            }
        }
        self.panel_data.mods = Some(snapshot);
    }

    pub(crate) fn queue_local_mod(&mut self, path: &Path) {
        let result = package(path).and_then(|value| self.enqueue_package(&value, Source::Local(path.to_owned())));
        if let Err(error) = result { self.notice("Install Mod", format!("{error:#}")); }
    }

    fn enqueue_package(&mut self, info: &Value, source: Source) -> Result<()> {
        ensure!(!self.panel_data.folder_pending, "Restart before installing mods in the new folder.");
        let id = info["id"].as_str().filter(|s| valid_mod(s)).context("Invalid mod ID.")?;
        let name = info["name"].as_str().unwrap_or(id);
        let version = info["version"].as_str().context("Missing mod version.")?;
        self.panel_data.mod_queue.enqueue(id.into(), name.into(), version.into(), source)?;
        self.panel_data.catalog.detail = None;
        self.open_panel(Panel::Mods { online: false, selected: None });
        Ok(())
    }

    pub(crate) fn modify_mod(&mut self, command: Command) {
        #[cfg(feature = "real-core")]
        if self.core_initialized {
            if let Command::Enable(id, on) = &command {
                self.panel_data.mods.as_mut()
                    .and_then(|snapshot| snapshot["mods"].as_array_mut())
                    .and_then(|mods| mods.iter_mut().find(|entry| entry["id"] == id.as_str()))
                    .map(|entry| entry["enabled"] = json!(on));
            }
            GAME.lock().unwrap().pending.push_back(command);
            return;
        }
        if let Command::Enable(id, on) = &command && !self.save_mod_state(id, *on) { return; }
        let id = match &command { Command::Install(id, _) => Some(id.clone()), _ => None };
        let result = if matches!(command, Command::Enable(..)) { Ok(Vec::new()) }
            else { directory().and_then(|dir| apply(&dir, command, &self.launcher.configured)) };
        if let Ok(files) = &result && !files.is_empty() {
            let files = files.iter().map(|path| path.display().to_string()).collect::<Vec<_>>().join("\n");
            self.notice("Mod Installed", format!("The new package was installed. These older files could not be removed:\n{files}"));
        }
        self.finish_mod(id.as_deref(), result.map(|_| ()));
    }

    fn save_mod_state(&mut self, id: &str, on: bool) -> bool {
        if self.apply_changes([(setting(id), json!(on))].into_iter().collect()) {
            return true;
        }
        if self.core_initialized && let Some(modal) = &mut self.panel_data.modal {
            modal.body.push_str("\nThe change is active for this session only.");
        }
        false
    }

    fn finish_mod(&mut self, id: Option<&str>, result: Result<()>) {
        self.mods.dirty = true;
        if let Some(id) = id {
            self.panel_data.mod_queue.finish(id, result);
        } else if let Err(error) = result {
            self.notice("Mods", format!("{error:#}"));
        } else if let Some(Panel::Mods { selected, .. }) = &mut self.panel_data.panel {
            *selected = None;
        }
    }

    pub(crate) fn poll_mods(&mut self) {
        self.poll_catalog();
        #[cfg(feature = "real-core")]
        if self.core_initialized {
            let (snapshot, done) = {
                let mut state = GAME.lock().unwrap();
                (state.snapshot.take(), std::mem::take(&mut state.done))
            };
            if let Some(snapshot) = snapshot { self.set_installed(snapshot); }
            for (command, result) in done {
                if let Command::Enable(id, enabled) = &command && result.is_ok() && !self.save_mod_state(id, *enabled) {
                    continue;
                }
                let id = if let Command::Install(id, _) = &command { Some(id.as_str()) } else { None };
                self.finish_mod(id, result);
            }
        }
        let visible = matches!(self.panel_data.panel, Some(Panel::Mods { .. } | Panel::Saves { .. }));
        if !visible && self.panel_data.mod_queue.jobs().is_empty() { return; }
        let Ok(dir) = directory() else { return };
        if (!self.core_initialized || !cfg!(feature = "real-core")) && (self.panel_data.mods.is_none() || self.mods.dirty) {
            self.mods.dirty = false;
            match installed(&dir, &self.launcher.configured) {
                Ok(snapshot) => self.set_installed(snapshot),
                Err(err) => {
                    self.set_installed(json!({"mods":[]}));
                    self.notice("Mods", format!("{err:#}"));
                }
            }
        }
        if let Some((id, version, staged)) = self.panel_data.mod_queue.poll(&dir.join(".staging"), ".dusk.part") {
            match package(staged.path()).and_then(|meta| {
                ensure!(meta["id"] == id && meta["version"] == version, "Package identity changed.");
                Ok(())
            }) {
                Ok(()) => self.modify_mod(Command::Install(id, staged)),
                Err(error) => self.finish_mod(Some(&id), Err(error)),
            }
        }
    }
}
