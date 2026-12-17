use std::path::PathBuf;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, atomic::{AtomicBool, AtomicU32, Ordering}};

pub const EXTENSIONS: [&str; 7] = ["iso", "gcz", "nkit", "wbfs", "rvz", "ciso", "wia"];

pub enum DiscMsg {
    Picked(String),
    Ready(PathBuf),
}

#[derive(Clone, Debug)]
pub struct Image {
    pub path: PathBuf,
    pub id: String,
    pub detail: String,
    revision: u8,
    hash: u128,
}

impl Image {
    fn open(path: PathBuf) -> Result<(Self, nod::Disc), String> {
        let disc = nod::Disc::new(&path).map_err(|err| format!("Could not open disc image: {err}"))?;
        let header = disc.header();
        let id = header.game_id_str();
        let revision = header.disc_version;
        let hash = match (id, revision) {
            ("GZ2E01", 0) => 0x14e886f08e548a000afde98a3195e788,
            ("GZ2J01", 0) => 0x5967dc7a6a553652f4d2050aeef6f368,
            ("GZ2P01", 0) => 0x9ef597588b0035ca9e91b333fa9a8a7e,
            ("RZDE01", 0) => 0xb3d91fbea59e5c66934d04c01566728e,
            ("RZDE01", 2) => 0xc3ec420921a1b36d6ae43f576491d25c,
            ("RZDJ01", 0) => 0xd3866821c7fc6999e6e8bbef8b6875aa,
            ("RZDP01", 0) => 0x6095a924a57e5fb4294ac96fb85a09a1,
            ("GZ2E01" | "GZ2J01" | "GZ2P01" | "RZDE01" | "RZDJ01" | "RZDP01" | "RZDK01", _) =>
                return Err(format!("Unsupported disc revision: {id} Rev. {revision}.")),
            _ => return Err("This disc is not a supported Twilight Princess image.".into()),
        };
        let platform = if header.is_wii() { "Wii" } else if header.is_gamecube() { "GameCube" }
            else { return Err("Invalid disc image.".into()); };
        let region = match id.as_bytes()[3] {
            b'P' => "EUR",
            b'J' => "JPN",
            _ => "USA",
        };
        let mut detail = format!("{platform} • {region}");
        if id == "RZDE01" {
            detail.push_str(&format!(" Rev. {revision}"));
        }
        Ok((Self { path, id: id.into(), detail, revision, hash }, disc))
    }

    pub fn inspect(path: PathBuf) -> Result<Self, String> {
        Self::open(path).map(|(image, _)| image)
    }

    pub fn languages(&self) -> &'static [usize] {
        match self.id.as_bytes()[3] {
            b'P' => &[0, 1, 2, 3, 4],
            b'J' => &[6],
            b'E' if self.id == "RZDE01" && self.revision == 2 => &[0, 2, 3],
            _ => &[0],
        }
    }
}

pub struct Verification {
    pub result: mpsc::Receiver<Result<(Image, bool), String>>,
    pub progress: Arc<AtomicU32>,
    cancelled: Arc<AtomicBool>,
}

impl Verification {
    pub fn start(path: PathBuf) -> Self {
        let (tx, result) = mpsc::channel();
        let progress = Arc::new(AtomicU32::new(0));
        let cancelled = Arc::new(AtomicBool::new(false));
        let job = Self { result, progress: progress.clone(), cancelled: cancelled.clone() };
        std::thread::spawn(move || {
            let verify = || -> Result<(Image, bool), String> {
                use std::io::Read;
                let (image, mut disc) = Image::open(path)?;
                let mut hash = twox_hash::XxHash3_128::new();
                let mut buffer = vec![0; 1024 * 1024];
                let mut bytes = 0_u64;
                let size = disc.disc_size().max(1);
                loop {
                    if cancelled.load(Ordering::Relaxed) {
                        return Err("Disc verification cancelled.".into());
                    }
                    let n = disc.read(&mut buffer).map_err(|err| err.to_string())?;
                    if n == 0 {
                        break;
                    }
                    hash.write(&buffer[..n]);
                    bytes += n as u64;
                    progress.store((bytes * 100 / size).min(100) as u32, Ordering::Relaxed);
                }
                let valid = hash.finish_128() == image.hash;
                Ok((image, valid))
            };
            let _ = tx.send(verify());
        });
        job
    }
}

impl Drop for Verification {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }
}

pub fn spawn_picker(tx: Sender<Result<DiscMsg, String>>) {
    std::thread::spawn(move || {
        let _ = tx.send(pick_disc(&tx));
    });
}

fn pick_disc(tx: &Sender<Result<DiscMsg, String>>) -> Result<DiscMsg, String> {
    let file = futures_lite::future::block_on(rlobkit_dialogs::RlobKit::open_single_file(
        rlobkit_dialogs::RlobKitType::Custom {
            extensions: EXTENSIONS.iter().map(|ext| ext.to_string()).collect(),
            mime_types: vec!["*/*".to_string()],
        },
    ))
    .map_err(|error| error.to_string())?;
    let Some(file) = file else {
        return Err("cancelled".to_string());
    };
    let name = file
        .name()
        .rsplit(['/', '\\'])
        .next()
        .filter(|name| !name.is_empty())
        .unwrap_or("disc.iso")
        .to_string();
    let _ = tx.send(Ok(DiscMsg::Picked(name.clone())));
    Ok(DiscMsg::Ready(resolve_picked_file(&file, &name)?))
}

fn resolve_picked_file(
    file: &rlobkit_dialogs::PlatformFile,
    name: &str,
) -> Result<PathBuf, String> {
    if let Some(path) = file.path() {
        return Ok(path.to_path_buf());
    }
    let dir = files_dir().ok_or_else(|| "no files directory".to_string())?;
    let dir = dir.join("imports");
    std::fs::create_dir_all(&dir).map_err(|err| err.to_string())?;
    let name = match name {
        "" | "." | ".." => return Err("Invalid file name.".into()),
        _ => name,
    };
    let mut dest = dir.join(name);
    let temp = tempfile::NamedTempFile::new_in(&dir).map_err(|err| err.to_string())?;
    rlobkit_dialogs::RlobKit::read_file_to_path(file, temp.path()).map_err(|err| err.to_string())?;
    let mut temp = temp;
    let mut suffix = 0;
    loop {
        match temp.persist_noclobber(&dest) {
            Ok(_) => return Ok(dest),
            Err(err) if err.error.kind() == std::io::ErrorKind::AlreadyExists => {
                temp = err.file;
                suffix += 1;
                dest = dir.join(format!("{suffix}-{name}"));
            }
            Err(err) => return Err(err.to_string()),
        }
    }
}

pub type PickResult = Result<Option<PathBuf>, String>;

pub fn spawn_any_pick(tx: Sender<PickResult>, extensions: Vec<String>) {
    std::thread::spawn(move || {
        let _ = tx.send(pick_any_file(extensions));
    });
}

pub fn spawn_directory_pick(tx: Sender<PickResult>) {
    std::thread::spawn(move || {
        let result = futures_lite::future::block_on(rlobkit_dialogs::RlobKit::open_directory_picker(
            rlobkit_dialogs::OpenDirectoryOptions {
                title: Some("Change Data Folder".into()),
                initial_directory: crate::preferences::directory(),
            }
        ));
        let _ = tx.send(result.map_err(|e| e.to_string()).and_then(|dir| {
            dir.map(|dir| dir.path().map(ToOwned::to_owned).ok_or_else(||
                "This folder does not provide direct file access.".to_owned())).transpose()
        }));
    });
}

fn pick_any_file(extensions: Vec<String>) -> PickResult {
    let Some(file) = futures_lite::future::block_on(rlobkit_dialogs::RlobKit::open_single_file(
        rlobkit_dialogs::RlobKitType::Custom {
            extensions,
            mime_types: vec!["*/*".to_string()],
        },
    ))
    .map_err(|err| err.to_string())? else { return Ok(None) };
    let name = file
        .name()
        .rsplit(['/', '\\'])
        .next()
        .filter(|name| !name.is_empty())
        .unwrap_or("picked.bin")
        .to_string();
    resolve_picked_file(&file, &name).map(Some)
}

pub fn spawn_save_target(
    tx: Sender<Result<bool, String>>,
    suggested_name: String,
    data: Vec<u8>,
) {
    std::thread::spawn(move || {
        let result = futures_lite::future::block_on(rlobkit_dialogs::RlobKit::open_file_saver(
            rlobkit_dialogs::SaveFileOptions {
                suggested_name: Some(suggested_name),
                ..Default::default()
            },
        ));
        let ok = match result {
            Ok(Some(target)) => target.write_bytes(&data).map(|_| true).map_err(|e| e.to_string()),
            Ok(None) => Ok(false),
            Err(e) => Err(e.to_string()),
        };
        let _ = tx.send(ok);
    });
}

pub fn remembered() -> Option<PathBuf> {
    let dir = files_dir()?;
    if let Ok(text) = std::fs::read_to_string(dir.join("disc.txt")) {
        let path = PathBuf::from(text.trim());
        if path.is_file() {
            return Some(path);
        }
    }
    let mut entries: Vec<PathBuf> = std::fs::read_dir(&dir)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.is_file()
                && path
                    .extension()
                    .and_then(|ext| ext.to_str())
                    .is_some_and(|ext| EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str()))
        })
        .collect();
    entries.sort();
    entries.into_iter().next()
}

pub fn remember(path: &PathBuf) {
    if let Some(dir) = files_dir() {
        let _ = std::fs::write(dir.join("disc.txt"), format!("{}\n", path.display()));
    }
}

#[cfg(target_os = "android")]
pub(crate) fn files_dir() -> Option<PathBuf> {
    static DIR: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    DIR.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::Builder::new()
            .spawn(move || {
                let _ = tx.send(files_dir_jni());
            })
            .ok()?;
        rx.recv_timeout(std::time::Duration::from_secs(5)).ok().flatten()
    })
    .clone()
}

#[cfg(target_os = "android")]
fn files_dir_jni() -> Option<PathBuf> {
    use jni::objects::{JObject, JString};
    use jni::sys::jobject;

    let context = std::panic::catch_unwind(ndk_context::android_context).ok()?;
    let vm = unsafe { jni::JavaVM::from_raw(context.vm() as *mut jni::sys::JavaVM) };
    let dir = vm
        .attach_current_thread(|env| -> Result<PathBuf, jni::errors::Error> {
            let activity = unsafe { JObject::from_raw(env, context.context() as jobject) };
            let dir = env
                .call_method(
                    &activity,
                    jni::jni_str!("getFilesDir"),
                    jni::jni_sig!("()Ljava/io/File;"),
                    &[],
                )?
                .l()?;
            let path = env
                .call_method(
                    &dir,
                    jni::jni_str!("getAbsolutePath"),
                    jni::jni_sig!("()Ljava/lang/String;"),
                    &[],
                )?
                .l()?;
            let text = JString::cast_local(env, path)?;
            let text: String = env.get_string(&text)?.into();
            Ok(PathBuf::from(text))
        })
        .ok()?;
    std::fs::create_dir_all(&dir).ok()?;
    Some(dir)
}

#[cfg(not(target_os = "android"))]
pub(crate) fn files_dir() -> Option<PathBuf> {
    std::env::current_exe().ok()?.parent().map(|path| path.to_path_buf())
}
