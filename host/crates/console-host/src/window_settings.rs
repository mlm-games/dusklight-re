use std::env;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone)]
pub struct WindowSettings {
    path: PathBuf,
}

impl WindowSettings {
    pub fn from_env() -> Self {
        let path = env::var_os("DUSK_WINDOW_SETTINGS")
            .map(PathBuf::from)
            .unwrap_or_else(default_path);
        Self { path }
    }

    pub fn load(&self) -> Option<(u32, u32)> {
        let text = fs::read_to_string(&self.path).ok()?;
        let mut fields = text.split_whitespace();
        let width = fields.next()?.parse().ok()?;
        let height = fields.next()?.parse().ok()?;
        if !(320..=16384).contains(&width) || !(240..=16384).contains(&height) {
            return None;
        }
        Some((width, height))
    }

    pub fn save(&self, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return;
        }
        let Some(parent) = self.path.parent() else { return };
        let _ = fs::create_dir_all(parent);
        let temp = self.path.with_extension("txt.tmp");
        if fs::write(&temp, format!("{width} {height}\n")).is_err() {
            return;
        }
        if let Ok(file) = fs::File::open(&temp) {
            let _ = file.sync_all();
        }
        if fs::rename(&temp, &self.path).is_ok()
            && let Ok(dir) = fs::File::open(parent)
        {
            let _ = dir.sync_all();
        }
    }

    pub fn enabled(fallback: bool) -> bool {
        if let Ok(value) = env::var("DUSK_REMEMBER_WINDOW_SIZE") {
            return value == "1";
        }
        fallback
    }
}

fn default_path() -> PathBuf {
    let base = env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|home| Path::new(&home).join(".local/share")))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("dusklight-repose/window.txt")
}
