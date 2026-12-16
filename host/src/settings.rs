use std::path::PathBuf;

pub const ASPECT_GAME: u8 = 0;
pub const ASPECT_FIT: u8 = 1;
pub const ASPECT_FILL: u8 = 2;

#[derive(Clone, Copy)]
pub struct HostSettings {
    pub scale_mode: u8,
    pub aspect: u8,
}

impl Default for HostSettings {
    fn default() -> Self {
        Self {
            scale_mode: 0,
            aspect: ASPECT_FILL,
        }
    }
}

fn path() -> Option<PathBuf> {
    crate::disc::files_dir().map(|dir| dir.join("host-settings.txt"))
}

pub fn load() -> HostSettings {
    let mut settings = HostSettings::default();
    let Some(path) = path() else {
        return settings;
    };
    let Ok(text) = std::fs::read_to_string(path) else {
        return settings;
    };
    for line in text.lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let Ok(value) = value.trim().parse::<u8>() else {
            continue;
        };
        match key.trim() {
            "scale" if value <= 3 => settings.scale_mode = value,
            "aspect" if value <= 2 => settings.aspect = value,
            _ => {}
        }
    }
    settings
}

pub fn save(settings: &HostSettings) {
    if let Some(path) = path() {
        let _ = std::fs::write(
            path,
            format!("scale={}\naspect={}\n", settings.scale_mode, settings.aspect),
        );
    }
}

pub fn desired_scale(mode: u8, screen_h: u32) -> u32 {
    match mode {
        1 => 1,
        2 => 2,
        3 => 3,
        _ => {
            if screen_h == 0 {
                1
            } else {
                ((screen_h as f32) / 1080.0).round().clamp(1.0, 4.0) as u32
            }
        }
    }
}
