use crate::{Host, disc, gameui::{Modal, PanelAction}, preferences};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::{atomic::Ordering, mpsc::TryRecvError};

#[derive(Default)]
pub struct Launcher {
    pub configured: Value,
    pub image: Option<disc::Image>,
    pub active: Option<PathBuf>,
    pub pending: Option<disc::Image>,
    pub verification: Option<disc::Verification>,
    pub card_type: Option<i64>,
    pub speedrun: bool,
}

impl Launcher {
    pub fn restart_pending(&self) -> bool {
        self.active.is_some()
            && (self
                .image
                .as_ref()
                .map(|image| &image.path)
                .is_some_and(|path| self.active.as_ref() != Some(path))
                || self
                    .card_type
                    .is_some_and(|kind| self.configured["backend.cardFileType"] != kind))
    }

    pub fn modes(&self) -> Vec<(&'static str, &'static str, &'static str)> {
        let mut modes = vec![("vanilla", "Vanilla", "gczelda2")];
        if self.speedrun {
            modes.push(("vanilla_speedrun", "Speedrun", "gczelda2-speedrun"));
        }
        modes
    }
}

impl Host {
    pub(crate) fn notice(&mut self, title: &str, body: impl Into<String>) {
        self.panel_data.show_modal(Modal {
            title: title.into(),
            body: body.into(),
            actions: vec![("OK".into(), PanelAction::ModalClose)],
        });
    }

    pub(crate) fn load_launch_state(&mut self) {
        let migration_error = crate::storage::initialize(&mut self.panel_data);
        self.input_mapper.reload();
        self.ui_state.mods_ready.set(preferences::directory().is_some());
        let config = preferences::snapshot();
        let configured = config["backend.isoPath"].as_str().unwrap_or_default();
        let selected = std::env::var_os("DUSK_DISC_PATH").filter(|s| !s.is_empty()).map(PathBuf::from)
            .or_else(|| (!configured.is_empty()).then(|| PathBuf::from(configured)))
            .or_else(disc::remembered);
        self.panel_data.initial = ["backend.isoPath", "backend.graphicsBackend", "game.language", "backend.cardFileType", "video.enableVsync"]
            .into_iter().map(|key| (key.into(), config[key].clone())).collect();
        self.launcher.configured = config;
        self.refresh_preferences();
        if let Some(path) = selected {
            match disc::Image::inspect(path) {
                Ok(image) => {
                    if self.launcher.configured["backend.isoPath"] != json!(image.path) {
                        self.launcher.configured["backend.isoPath"] = json!(image.path);
                        self.launcher.configured["backend.isoVerification"] = json!(0);
                        self.refresh_preferences();
                    }
                    self.launcher.image = Some(image);
                    self.refresh_image();
                }
                Err(error) => {
                    self.ui_state.disc_status.set(4);
                    self.ui_state.disc_detail.replace(error);
                }
            }
        }
        if let Some(error) = migration_error {
            self.notice("Data Migration", format!("Data migration is incomplete. It will be retried at the next launch.\n\n{error}"));
        }
        let explicit_disc = std::env::var_os("DUSK_DISC_PATH").is_some();
        self.prelaunch = self.panel_data.modal.is_some() || self.launcher.image.is_none() || (!explicit_disc && std::env::var("DUSK_SCREEN")
            .map_or(!self.setting_bool("backend.skipPreLaunchUI"), |value| value != "game"));
        log::info!("host: launch state prelaunch={} explicit_disc={explicit_disc} modal={} image={}",
            self.prelaunch, self.panel_data.modal.is_some(), self.launcher.image.is_some());
        if !self.prelaunch {
            self.play();
        }
    }

    pub(crate) fn refresh_preferences(&mut self) {
        self.panel_data.settings = Some(preferences::effective(&self.launcher.configured));
        let config = self.panel_data.settings.as_ref().unwrap();
        let scale = config["video.uiScale"].as_f64().unwrap_or(100.) as f32 / 100.;
        repose_core::locals::set_ui_scale_default(repose_core::locals::UiScale(scale));
        self.panel_data.binds = Some(preferences::bindings(config));
        self.launcher.speedrun = config["game.speedrunMode"] == true;
        self.controls.entries = crate::touch::layout(&config["game.touchControlsLayout"]);
        let scale = self.setting_i64("game.internalResolutionScale").clamp(0, 12) as u8;
        self.ui_state.render_scale.set(scale);
        self.ui_state.aspect.set(if config["video.lockAspectRatio"] == true {
            crate::settings::ASPECT_FIT
        } else {
            crate::settings::ASPECT_FILL
        });
        let modes = self.launcher.modes();
        let current = config["game.lastSelectedGameModeId"].as_str().unwrap_or("vanilla");
        let current = if modes.iter().any(|m| m.0 == current) { current } else { "vanilla" };
        self.ui_state.current_mode.replace(current.into());
        self.ui_state.can_cycle.set(self.launcher.image.is_some() && modes.len() > 1);
        self.ui_state.modes.replace(modes.into_iter().map(|(id, name, _)| (id.into(), name.into())).collect());
        self.panel_data.speedrun = current == "vanilla_speedrun";
        if self.launcher.image.is_some() && self.launcher.verification.is_none() && self.launcher.pending.is_none() {
            self.ui_state.disc_status.set(self.disc_status());
        }
    }

    fn disc_status(&self) -> i32 {
        if self.launcher.restart_pending() || self.panel_data.folder_pending
            || self.launcher.configured["backend.graphicsBackend"] != self.panel_data.initial["backend.graphicsBackend"] {
            6
        } else {
            match self.launcher.configured["backend.isoVerification"].as_i64() {
                Some(1) => 1,
                Some(2) => 3,
                _ => 5,
            }
        }
    }

    pub(crate) fn apply_changes(&mut self, mut changes: preferences::Changes) -> bool {
        if changes.get("game.speedrunMode") == Some(&Value::Bool(false))
            && self.launcher.configured["game.lastSelectedGameModeId"] == "vanilla_speedrun"
        {
            changes.insert("game.lastSelectedGameModeId".into(), json!("vanilla"));
        }
        changes.retain(|key, value| self.launcher.configured[key] != *value);
        if changes.is_empty() {
            return true;
        }
        if let Err(err) = preferences::commit(&changes) {
            self.notice("Settings", format!("Could not save settings: {err}"));
            return false;
        }
        self.launcher.configured.as_object_mut().unwrap().extend(changes);
        let old = self.panel_data.settings.take();
        self.refresh_preferences();
        if self.core_initialized && let Some(old) = old {
            let current = self.panel_data.settings.as_ref().unwrap().as_object().unwrap();
            let updates = current.iter().filter(|(key, value)| old[*key] != **value)
                .map(|(key, value)| (key.clone(), value.clone())).collect();
            self.core.settings_changed(&updates);
        }
        true
    }

    pub(crate) fn apply_setting(&mut self, key: &str, value: Value) {
        self.apply_changes([(key.to_owned(), value)].into_iter().collect());
    }

    fn refresh_image(&mut self) {
        if let Some(image) = &self.launcher.image {
            self.ui_state.disc_status.set(self.disc_status());
            self.ui_state.disc_detail.replace(image.detail.clone());
            self.panel_data.languages = image.languages();
            self.ui_state.can_cycle.set(self.launcher.speedrun);
            let language = self.setting_i64("game.language") as usize;
            if !image.languages().contains(&language) {
                let fallback = image.languages()[0];
                if self.apply_changes([("game.language".to_owned(), json!(fallback))].into_iter().collect()) {
                    self.notice("Language Notice", format!("{} is not available on this disc. Language has been reset to {}.",
                        crate::gameui::language(language), crate::gameui::language(fallback)));
                }
            }
        } else {
            self.panel_data.languages = &[];
            self.ui_state.can_cycle.set(false);
            self.ui_state.disc_status.set(0);
            self.ui_state.disc_detail.borrow_mut().clear();
        }
    }

    pub(crate) fn accept_image(&mut self, image: disc::Image, verified: bool) {
        let changes = [
            ("backend.isoPath".into(), json!(image.path)),
            ("backend.isoVerification".into(), json!(if verified { 1 } else { 2 })),
        ].into_iter().collect();
        if self.apply_changes(changes) {
            disc::remember(&image.path);
            self.launcher.image = Some(image);
        }
        self.refresh_image();
    }

    pub(crate) fn cancel_verification(&mut self) {
        self.launcher.pending = None;
        self.launcher.verification = None;
        self.refresh_image();
    }

    pub(crate) fn poll_disc_pick(&mut self) {
        if let Some(rx) = &self.disc_pick_rx {
            match rx.try_recv() {
                Ok(Ok(disc::DiscMsg::Picked(name))) => {
                    self.ui_state.disc_status.set(2);
                    self.ui_state.disc_detail.replace(name);
                }
                Ok(Ok(disc::DiscMsg::Ready(path))) => {
                    self.disc_pick_rx = None;
                    self.launcher.verification = Some(disc::Verification::start(path));
                }
                Err(TryRecvError::Empty) => {}
                result => {
                    self.disc_pick_rx = None;
                    self.refresh_image();
                    if let Ok(Err(message)) = result && message != "cancelled" {
                        self.notice("Disc Error", message);
                    }
                }
            }
        }
        let Some(job) = &self.launcher.verification else { return };
        let result = match job.result.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => {
                self.ui_state.disc_detail.replace(format!("{}%", job.progress.load(Ordering::Relaxed)));
                return;
            }
            Err(TryRecvError::Disconnected) => Err("Disc verification stopped unexpectedly.".into()),
        };
        self.launcher.verification = None;
        match result {
            Ok((image, true)) => self.accept_image(image, true),
            Ok((image, false)) => {
                self.launcher.pending = Some(image);
                self.ui_state.disc_status.set(3);
                self.panel_data.show_modal(Modal {
                    title: "Disc Verification".into(),
                    body: "The selected disc image did not pass hash verification. It may be corrupt or modified.".into(),
                    actions: vec![
                        ("Use Anyway".into(), PanelAction::ConfirmMismatch),
                        ("Select Disc".into(), PanelAction::DiscPick),
                        ("Cancel".into(), PanelAction::ModalClose),
                    ],
                });
            }
            Err(error) => {
                self.refresh_image();
                self.notice("Disc Error", error);
            }
        }
    }

    pub(crate) fn cycle_mode(&mut self, step: i8) {
        if !self.ui_state.can_cycle.get() {
            return;
        }
        let modes = self.launcher.modes();
        let current = modes.iter().position(|m| m.0 == self.ui_state.current_mode.borrow().as_str()).unwrap_or(0);
        let index = (current as isize + step as isize).rem_euclid(modes.len() as isize) as usize;
        self.apply_setting("game.lastSelectedGameModeId", json!(modes[index].0));
    }

    pub(crate) fn play(&mut self) {
        log::info!("host: play() prelaunch={} image={} verification={} pending={}", self.prelaunch,
            self.launcher.image.is_some(), self.launcher.verification.is_some(), self.launcher.pending.is_some());
        if self.launcher.verification.is_some() || self.disc_pick_rx.is_some() || self.launcher.pending.is_some() {
            return;
        }
        let Some(image) = &self.launcher.image else {
            self.start_disc_pick();
            return;
        };
        if self.disc_status() == 6 {
            self.prelaunch = true;
            self.notice("Restart Required", "Close and reopen Dusklight to apply your changes.");
            return;
        }
        if !self.setting_bool("backend.wasPresetChosen") {
            self.prelaunch = true;
            self.panel_data.show_modal(Modal {
                title: "Welcome to Dusklight".into(),
                body: "Choose a preset to get started. You can change any setting later from the Settings menu.".into(),
                actions: vec![("Classic".into(), PanelAction::Preset(true)), ("Dusklight".into(), PanelAction::Preset(false))],
            });
            return;
        }
        self.launcher.active = Some(image.path.clone());
        self.launcher.card_type = Some(self.setting_i64("backend.cardFileType"));
        self.prelaunch = false;
        log::info!("host: play() starting core with {image:?}");
    }
}
