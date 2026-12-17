use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use crate::preferences::{Changes, write_json};
use serde_json::{Value, json};

struct Location {
    active: PathBuf,
    default: PathBuf,
    descriptor: PathBuf,
    error: Option<String>,
}

static LOCATION: OnceLock<Option<Location>> = OnceLock::new();

fn migrate(from: &Path, to: &Path) -> io::Result<()> {
    console_host::storage::migrate(from, to, |path, directory| {
        let Some(name) = path.file_name().and_then(|s| s.to_str()) else { return false };
        if directory {
            matches!(name, "texture_replacements" | "USA" | "EUR" | "JAP" |
                "MemoryCardA.USA.raw.mods" | "MemoryCardA.EUR.raw.mods" | "MemoryCardA.JAP.raw.mods" |
                "MemoryCardB.USA.raw.mods" | "MemoryCardB.EUR.raw.mods" | "MemoryCardB.JAP.raw.mods")
        } else {
            matches!(name, "achievements.json" | "config.json" | "controller_ports.dat" |
                "gamecontrollerdb.txt" | "keyboard_bindings.dat" | "imgui.ini" | "states.json") ||
                name.ends_with(".controller") || name.ends_with(".gci") ||
                (name.starts_with("MemoryCard") && name.ends_with(".raw"))
        }
    })
}

fn locate() -> Option<Location> {
    #[cfg(target_os = "android")]
    let base = crate::disc::files_dir()?;
    #[cfg(not(target_os = "android"))]
    let base = std::env::current_exe().ok()?.parent()?.to_owned();
    #[cfg(target_os = "android")]
    let default = base.clone();
    #[cfg(not(target_os = "android"))]
    let default = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share")))?
        .join("TwilitRealm/Dusklight");
    let legacy = default.with_file_name("Dusk");
    let mut location = Location {
        active: default.clone(), default: default.clone(),
        descriptor: default.join("data_location.json"), error: None,
    };
    for dir in [&base, &default, &legacy] {
        let descriptor = dir.join("data_location.json");
        let Ok(bytes) = fs::read(&descriptor) else { continue };
        let Ok(mut desc) = serde_json::from_slice::<Value>(&bytes) else { continue };
        if desc["version"] != 1 { continue; }
        let target = match desc["mode"].as_str() {
            Some("default") => default.clone(),
            Some("portable") => base.join("data"),
            Some("custom") => {
                let Some(path) = desc["customPath"].as_str().filter(|p| Path::new(p).is_absolute()) else { continue };
                PathBuf::from(path)
            }
            _ => continue,
        };
        location.active = target;
        location.descriptor = descriptor;
        if let Some(previous) = desc["previousPath"].as_str().filter(|p| Path::new(p).is_absolute()) {
            let result = migrate(Path::new(previous), &location.active).and_then(|_| {
                let values = desc.as_object_mut().unwrap();
                values.remove("previousPath");
                write_json(&location.descriptor, values)
            });
            if let Err(err) = result { location.error = Some(err.to_string()); }
        }
        break;
    }
    #[cfg(not(target_os = "android"))]
    if let Err(err) = migrate(&legacy, &location.active) {
        location.error = Some(err.to_string());
    }
    Some(location)
}

fn location() -> Option<&'static Location> {
    LOCATION.get_or_init(locate).as_ref()
}

pub fn active() -> Option<&'static Path> {
    location().map(|loc| loc.active.as_path())
}

pub fn initialize(panel: &mut crate::gameui::PanelData) -> Option<String> {
    let loc = location()?;
    display(panel, &loc.active, loc);
    loc.error.clone()
}

fn display(panel: &mut crate::gameui::PanelData, path: &Path, loc: &Location) {
    panel.folder_pending = path != loc.active;
    panel.folder_default = path == loc.default;
    panel.folder_path = path.display().to_string();
    panel.folder_name = if panel.folder_default { "Default".into() } else {
        path.file_name().unwrap_or_default().to_string_lossy().into_owned()
    };
}

pub fn configure(panel: &mut crate::gameui::PanelData, directory: Option<PathBuf>) -> io::Result<()> {
    let loc = location().ok_or_else(|| io::Error::other("Data path unavailable"))?;
    if loc.error.is_some() { return Err(io::Error::other("Previous data migration is incomplete.")); }
    let mut descriptor = Changes::new();
    descriptor.insert("version".into(), json!(1));
    let target = match directory {
        Some(path) => {
            let path = path.canonicalize()?;
            if !path.is_dir() { return Err(io::Error::other("Select a directory.")); }
            tempfile::NamedTempFile::new_in(&path)?;
            descriptor.insert("mode".into(), json!("custom"));
            descriptor.insert("customPath".into(), json!(path));
            path
        }
        None => {
            descriptor.insert("mode".into(), json!("default"));
            loc.default.clone()
        }
    };
    if target != loc.active {
        fs::create_dir_all(&loc.active)?;
        fs::create_dir_all(&target)?;
        console_host::storage::validate_move(&loc.active.canonicalize()?, &target.canonicalize()?)?;
        descriptor.insert("previousPath".into(), json!(loc.active));
    }
    write_json(&loc.descriptor, &descriptor)?;
    display(panel, &target, loc);
    Ok(())
}

pub fn open() -> io::Result<()> {
    let path = active().ok_or_else(|| io::Error::other("Data path unavailable"))?;
    fs::create_dir_all(path)?;
    let program = if cfg!(target_os = "macos") { "open" } else if cfg!(target_os = "windows") { "explorer" } else { "xdg-open" };
    let mut process = std::process::Command::new(program).arg(path).spawn()?;
    std::thread::spawn(move || { let _ = process.wait(); });
    Ok(())
}
