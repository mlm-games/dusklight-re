use super::*;
use crate::{FilePickKind, Host, disc, gameui::{Modal, Panel, PanelAction}};

#[derive(Clone, Copy, Debug)]
pub enum Format {
    Bundle,
    Gci,
    Card,
}

#[derive(Clone, Debug)]
pub enum Mutation {
    Delete(String),
    DeleteMod(String, String),
    Restore(String, PathBuf),
    RemoveBackup(String, PathBuf),
}

#[derive(Clone, Debug)]
pub enum Action {
    Pick,
    Toggle(usize),
    KeepMods,
    Import,
    Export(String),
    ExportCard,
    Refresh,
    Write(String, Format),
    Backup(String),
    Ask(Mutation),
    Confirm(Mutation),
}

struct Item {
    save: Gci,
    selected: bool,
}

pub struct Import {
    destination: PathBuf,
    disc: String,
    items: Vec<Item>,
    image: Option<Vec<u8>>,
    mods: Option<ModFiles>,
    pub keep_mods: bool,
    pub versions: Vec<String>,
    pub prompt: String,
    pub changing_version: bool,
}

impl Import {
    fn read(card: &Card, path: &Path) -> Result<Self> {
        let bytes = read(path, 160 * 1024 * 1024)?;
        let mut import = Self {
            destination: card.path.clone(),
            disc: card.id.clone(),
            items: Vec::new(),
            image: None,
            mods: None,
            keep_mods: false,
            versions: Vec::new(),
            prompt: String::new(),
            changing_version: false,
        };
        if bytes.starts_with(b"PK\x03\x04") {
            let bundle = archive::unpack(&bytes)?;
            import.mods = Some(bundle.mods);
            import.versions = bundle.versions;
            import.items.push(Item { save: bundle.save, selected: true });
        } else if gc_memcard::detect(&bytes) {
            let source = verified_card(&bytes)?;
            if card.raw {
                import.prompt = "Replace the entire memory card image? All saves on the current card will be replaced. Existing saves for the configured disc will be backed up first.".into();
                import.image = Some(bytes);
                return Ok(import);
            }
            let mut names = BTreeSet::new();
            for entry in source.saves() {
                if &entry.dirent[..6] != card.id.as_bytes() { continue; }
                let save = Gci::parse([entry.dirent.as_slice(), &entry.data].concat())?;
                ensure!(save.compatible(&card.id), "A save in this card image does not match the configured disc.");
                ensure!(names.insert(save.name.clone()), "The card contains duplicate saves.");
                import.items.push(Item { save, selected: true });
            }
            ensure!(!import.items.is_empty(), "The card image contains no saves for the configured disc.");
        } else {
            import.items.push(Item { save: Gci::parse(bytes)?, selected: true });
        }
        ensure!(import.items.iter().all(|item| item.save.compatible(&card.id)),
            "A save does not match the configured disc.");
        if let [item] = import.items.as_slice() {
            let save = &item.save;
            import.changing_version = !save.matches(&card.id);
            let exists = card.current(&save.name)?.is_some();
            import.prompt = format!("{} the {} save?{}{}",
                if exists { "Replace" } else { "Import" }, save.name,
                if import.changing_version { " This save is from a different region or platform and may not work correctly." } else { "" },
                if exists { " A backup will be made first." } else { "" });
        } else {
            import.prompt = "Choose the saves to import. Existing saves will be backed up first.".into();
        }
        Ok(import)
    }

    pub fn choices(&self) -> impl ExactSizeIterator<Item = (&str, bool)> {
        self.items.iter().map(|item| (item.save.name.as_str(), item.selected))
    }

    pub fn can_keep_mods(&self) -> bool { self.mods.is_none() }

    pub fn selected(&self) -> bool {
        self.image.is_some() || self.items.iter().any(|item| item.selected)
    }

    fn apply(self, card: &Card) -> Result<String> {
        ensure!(card.path == self.destination && card.id == self.disc, "The selected disc or memory card has changed.");
        ensure!(self.selected(), "Select at least one save.");
        card.check_idle()?;
        if let Some(bytes) = self.image {
            let mut names = card.names()?;
            let mut changes = Vec::new();
            let clear = ModFiles::new();
            for name in &names {
                let mods = card.mod_files(name)?;
                card.backup_before_change(name, card.current(name)?.as_ref(), &mods, (!self.keep_mods).then_some(&clear))?;
                if !self.keep_mods && !mods.is_empty() {
                    changes.push(SidecarChange::stage(card.sidecars(name), &clear, mods)?);
                }
            }
            for save in verified_card(&bytes)?.saves() {
                if &save.dirent[..6] == card.id.as_bytes() && valid_name(&save.filename) {
                    names.insert(save.filename.clone());
                }
            }
            with_sidecars(changes, || card.write_image(&bytes))?;
            card.refresh(&names.iter().map(String::as_str).collect::<Vec<_>>())?;
            return Ok("The memory card image was imported.".into());
        }
        let clear = ModFiles::new();
        let mods = self.mods.as_ref().or_else(|| (!self.keep_mods).then_some(&clear));
        let mut imported = 0;
        for mut item in self.items.into_iter().filter(|i| i.selected) {
            let save = &mut item.save;
            save.bytes[..6].copy_from_slice(card.id.as_bytes());
            card.replace(&save.name, Some(save), mods)
                .with_context(|| format!("{imported} imported. Failed to import {}.", save.name))?;
            imported += 1;
        }
        Ok(if imported == 1 { "The save was imported.".into() } else { format!("{imported} saves were imported.") })
    }
}

impl Card {
    fn export(&self, name: &str, format: Format) -> Result<(String, Vec<u8>)> {
        self.check_idle()?;
        if matches!(format, Format::Card) {
            let card = self.image.as_ref().context("There is no raw card image to export.")?;
            let filename = self.path.file_name().unwrap().to_string_lossy().into_owned();
            return Ok((filename, card.image().to_vec()));
        }
        let save = self.current(name)?.context("There is no save file to export.")?;
        let stem = self.stem(name);
        if matches!(format, Format::Bundle) {
            Ok((format!("{stem}.dusksave"), archive::pack(&save, &self.mod_files(name)?)?))
        } else {
            Ok((format!("{stem}.gci"), save.bytes))
        }
    }

    fn modify(&self, action: Mutation) -> Result<String> {
        self.check_idle()?;
        match action {
            Mutation::Delete(name) => {
                self.replace(&name, None, Some(&ModFiles::new()))?;
                Ok("The save was backed up and deleted.".into())
            }
            Mutation::DeleteMod(name, id) => {
                ensure!(valid_name(&name) && valid_mod(&id), "Invalid mod or save name.");
                let mods = self.mod_files(&name)?;
                ensure!(mods.contains_key(&id), "This mod has no save data.");
                let mut next = mods.clone();
                next.remove(&id);
                self.backup_before_change(&name, self.current(&name)?.as_ref(), &mods, Some(&next))?;
                let change = SidecarChange::stage(self.sidecars(&name), &next, mods)?;
                with_sidecars(vec![change], || self.check_idle())?;
                self.refresh(&[&name])?;
                Ok("The mod save data was deleted.".into())
            }
            Mutation::Restore(name, path) => {
                ensure!(self.backups()?.get(&name).is_some_and(|list| list.iter().any(|b| b.path == path)),
                    "The selected backup no longer exists.");
                let bundle = archive::unpack(&read(&path, 160 * 1024 * 1024)?)?;
                self.replace(&name, Some(&bundle.save), Some(&bundle.mods))?;
                Ok("Backup restored.".into())
            }
            Mutation::RemoveBackup(name, path) => {
                ensure!(self.backups()?.get(&name).is_some_and(|list| list.iter().any(|b| b.path == path)),
                    "The selected backup no longer exists.");
                fs::remove_file(path)?;
                Ok("Backup deleted.".into())
            }
        }
    }
}

impl Host {
    pub(crate) fn prepare_save_import(&mut self, path: PathBuf) {
        if !matches!(self.panel_data.panel, Some(Panel::Saves { .. })) { return; }
        match Card::open(&self.launcher).and_then(|card| Import::read(&card, &path)) {
            Ok(import) => {
                let actions = vec![
                    ((if import.changing_version { "Import Anyway" } else { "Import" }).into(), PanelAction::Save(Action::Import)),
                    ("Cancel".into(), PanelAction::ModalClose),
                ];
                self.panel_data.modal = Some(Modal { title: "Import Save".into(), body: import.prompt.clone(), actions });
                self.panel_data.save_import = Some(import);
            }
            Err(err) => self.notice("Import Failed", format!("{err:#}")),
        }
    }

    pub(crate) fn save_action(&mut self, action: Action) {
        if !matches!(self.panel_data.panel, Some(Panel::Saves { .. })) || self.panel_data.folder_pending { return; }
        let result = self.handle_save(action);
        match result {
            Ok(None) => return,
            Ok(Some(message)) => self.notice("Save Files", message),
            Err(err) => self.notice("Save Files", format!("{err:#}")),
        }
        self.panel_data.saves = None;
        self.panel_data.saves_error = None;
    }

    fn handle_save(&mut self, action: Action) -> Result<Option<String>> {
        use Action::*;
        let open = || Card::open(&self.launcher);
        match action {
            Pick => self.start_file_pick(FilePickKind::SaveImport),
            Refresh => {
                self.panel_data.saves = None;
                self.panel_data.saves_error = None;
            }
            Toggle(index) => {
                if let Some(item) = self.panel_data.save_import.as_mut().and_then(|i| i.items.get_mut(index)) {
                    item.selected = !item.selected;
                }
            }
            KeepMods => {
                if let Some(import) = &mut self.panel_data.save_import { import.keep_mods = !import.keep_mods; }
            }
            Import => {
                let import = self.panel_data.save_import.take().context("Choose a save to import.")?;
                return import.apply(&open()?).map(Some);
            }
            Ask(mutation) => {
                let (title, body) = match &mutation {
                    Mutation::Delete(_) => ("Delete Save", "Delete this save and its mod data? A backup will be made first."),
                    Mutation::DeleteMod(..) => ("Delete Mod Data", "Delete this mod’s save data?"),
                    Mutation::Restore(..) => ("Restore Backup", "Restore this backup? The current save and mod data will be overwritten."),
                    Mutation::RemoveBackup(..) => ("Delete Backup", "Delete this backup?"),
                };
                self.confirm_modal(title, body, PanelAction::Save(Confirm(mutation)));
            }
            Confirm(mutation) => {
                self.panel_data.modal = None;
                return open()?.modify(mutation).map(Some);
            }
            ExportCard => return self.handle_save(Write(String::new(), Format::Card)),
            Export(name) => {
                self.panel_data.modal = Some(Modal {
                    title: "Export Save".into(),
                    body: "Choose an export format.".into(),
                    actions: vec![
                        ("Save + mod data (.dusksave)".into(), PanelAction::Save(Write(name.clone(), Format::Bundle))),
                        ("Save only (.gci)".into(), PanelAction::Save(Write(name, Format::Gci))),
                        ("Cancel".into(), PanelAction::ModalClose),
                    ],
                });
            }
            Write(name, format) => {
                self.panel_data.modal = None;
                if self.save_export_rx.is_none() {
                    let (filename, data) = open()?.export(&name, format)?;
                    let (tx, rx) = std::sync::mpsc::channel();
                    self.save_export_rx = Some(rx);
                    disc::spawn_save_target(tx, filename, data);
                }
            }
            Backup(name) => {
                let card = open()?;
                card.check_idle()?;
                let save = card.current(&name)?.context("There is no save file to back up.")?;
                card.backup(&save, &card.mod_files(&name)?)?;
                return Ok(Some("Backup created.".into()));
            }
        }
        Ok(None)
    }
}
